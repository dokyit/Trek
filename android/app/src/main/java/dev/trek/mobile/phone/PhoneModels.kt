package dev.trek.mobile.phone

import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.model.Prefs
import dev.trek.mobile.proto.AgentOption
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import okhttp3.OkHttpClient

/**
 * The models this phone calls itself, with the user's own keys and sign-ins: what's set up, and the
 * agents that come of it. Apple's on-device model has no counterpart here, and models downloaded to
 * the phone aren't built.
 */
class PhoneModels(prefs: Prefs, box: SealedBox, http: OkHttpClient, scope: CoroutineScope, /** The threads kept on this phone. */ val threads: PhoneStore) {
    private val _version = MutableStateFlow(0)
    /** Goes up when a key, a sign-in, a server or a list of models changes. */
    val version: StateFlow<Int> = _version.asStateFlow()
    private var made = false
    private fun changed() {
        if (made) book.reload()
        _version.update { it + 1 }
    }

    val http = http.forProviders()
    val keys = PhoneKeys(box) { changed() }
    val lists = PhoneModelLists(prefs)
    val tools = PhoneTools(http)
    val servers = CustomServers(prefs, keys, lists) { changed() }
    private val labels = AccountLabels(prefs)
    private val limits = PhoneLimits(prefs) { changed() }
    private val tally = PhoneTally(prefs)
    private val signIns = SignIns(box, keys)
    private val tokens = SignInTokens(signIns, keys, this.http, scope)
    /** Every account but ChatGPT's. */
    val book = PhoneAccountBook(keys, signIns, tokens, lists, labels, AccountDefaults(prefs), limits, tally, this.http, scope) { changed() }
    private val chatGPT = ChatGPTService(ChatGPTVault(box, prefs), this.http, scope, changed = ::planChanged)
    val accounts: ChatGPTAccounts = ChatGPTAccounts(chatGPT, prefs, lists, labels, limits, tally) { changed() }

    private fun planChanged() {
        accounts.reload()
        changed()
    }

    /** What an account answered here in the last seven days, in words. */
    fun week(agent: String): String? = tally.week(agent).words

    /**
     * A provider called with the user's key or sign-in, offering the models its list names. For
     * `account`, called `label` where there's more than one.
     */
    fun agent(p: PhoneProviderInfo, account: PhoneAccount? = null, label: String? = null): AgentOption? {
        val agent = if (p.id == "anthropic") PhoneAgents.anthropicAgent() else {
            val models = lists.models(p, account?.name ?: p.id).ifEmpty { return null }
            AgentOption(p.agentKey, p.name, models.first().id, models, p.id)
        }
        return agent.copy(key = account?.agentKey ?: agent.key, account = label)
    }

    /** A server the user added, once it has a model to offer. */
    fun agent(s: CustomServer): AgentOption? {
        val models = servers.models(s).ifEmpty { return null }
        return AgentOption(s.agentKey, s.name, models.first().id, models, s.logo)
    }

    /**
     * Those set up now: the user's ChatGPT plan once they've signed in (they chose it, so it's the
     * default), then each account of each provider, in the desktop's order, and their own servers. An
     * agent for every account.
     */
    fun available(): List<AgentOption> {
        val chatGPT = accounts.agents()
        // While none is in use, another account's plan isn't what a new thread starts on.
        val first = chatGPT.any { !it.unchosen }
        val keyed = book.all().groupBy { it.provider }.flatMap { (provider, mine) ->
            mine.filter { !it.ended }.mapNotNull { a ->
                agent(PhoneCatalog.provider(provider)!!, a, if (mine.size > 1) a.title(mine) else null)?.copy(unchosen = mine[0].ended)
            }
        }
        val others = keyed + servers.all().mapNotNull(::agent)
        return if (first) chatGPT + others else others + chatGPT
    }

    fun pinned(agent: String): String = accounts.pinned(agent)

    /** Whether `agent`'s account is on this phone and has to be signed in to again. */
    fun signedOut(agent: String): Boolean {
        if (PhoneAgents.isChatGPT(agent)) return AccountKey.slot(agent)?.let { chatGPT.vault.account(it) != null } ?: true
        return PhoneCatalog.ofAgent(agent) != null && signIns.record(agent.removePrefix("direct:"))?.ended == true
    }

    /** The agents at their limit now. */
    fun out(): Set<String> = limits.out()
    fun ranOut(agent: String, until: Long?) = limits.mark(agent, until)
    fun answered(agent: String) = limits.clear(agent)
    fun used(agent: String, tokens: Int) = tally.add(agent, tokens)

    /** What a server listed just now, kept: the model menu changes. */
    fun listed(s: CustomServer, models: List<ModelOption>) { lists.store(models, s.keyName); changed() }

    fun provider(agent: String): PhoneProvider? {
        if (PhoneAgents.isChatGPT(agent)) {
            val id = AccountKey.slot(agent) ?: chatGPT.vault.active()?.id ?: return null
            if (chatGPT.vault.account(id)?.ready != true) return null
            return ResponsesProvider(id, chatGPT.endpoints.api + "/responses", http) { chatGPT.token(id, it) }
        }
        // Many of the user's own have no key.
        servers.ofAgent(agent)?.let { return OpenAIChatProvider(it.info, keys.key(it.keyName).orEmpty(), http) }
        val p = PhoneCatalog.ofAgent(agent) ?: return null
        val account = agent.removePrefix("direct:")
        val key = keys.key(account) ?: return null
        if (p.wire == PhoneProviderInfo.Wire.ANTHROPIC) return AnthropicProvider(key, http)
        val usage: (suspend () -> AccountUsage?)? = if (p.id in PhoneUsage.TOLD) ({ PhoneUsage.read(account, tokens, http) }) else null
        val renewed: (suspend (String?) -> String?)? = if (signIns.record(account) != null) ({ tokens.token(account, it) }) else null
        return OpenAIChatProvider(p, key, http, usage, renewed)
    }

    /** Reads the lists that were never read or are hours old: true when one changed. */
    suspend fun refreshLists(): Boolean = coroutineScope {
        val plan = async { accounts.refreshModels() }
        val keyed = async { refreshMissing() }
        plan.await() or keyed.await()
    }

    private suspend fun refreshMissing(): Boolean {
        var read = false
        for (a in book.all()) {
            val p = PhoneCatalog.provider(a.provider) ?: continue
            if (a.ended || p.wire != PhoneProviderInfo.Wire.OPENAI_CHAT || lists.cached(a.name).isNotEmpty()) continue
            val key = try { tokens.token(a.name) } catch (_: PhoneProviderError) { null } ?: continue
            // A list that comes for a key replaced meanwhile isn't kept.
            val found = PhoneKeyCheck.run(p, key, http, lists, a.name) { keys.key(a.name) == key }
            if (found is PhoneKeyCheck.Works && found.models > 0) read = true
        }
        // The user's own servers: what they serve changes as models are loaded there.
        for (id in servers.all().filter { lists.stale(it.keyName) }.map { it.id }) {
            // As it is now: its address and key may have changed while another was asked.
            val s = servers.server(id) ?: continue
            val found = CustomServerCheck.run(s.baseURL, keys.key(s.keyName).orEmpty(), http) as? CustomServerCheck.Works ?: continue
            if (servers.server(id) != s) continue
            if (found.models != lists.cached(s.keyName)) read = true
            lists.store(found.models, s.keyName)
        }
        return read
    }

    init {
        accounts.reload()
        book.reload()
        made = true
    }
}
