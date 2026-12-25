package dev.trek.mobile.phone

import dev.trek.mobile.net.LoopbackSignIn
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.net.SignInBrowser
import dev.trek.mobile.proto.ModelOption
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import okhttp3.OkHttpClient

/** The accounts on this phone as the screens show them. */
data class AccountsState(
    /** By service in the catalog's order; the one new threads use first, then oldest first. */
    val all: List<PhoneAccount> = emptyList(),
    /** The agents at their limit now, by key: ChatGPT's accounts too. */
    val out: Set<String> = emptySet(),
    /** By account name: what its service says of its use, and how its last check went. */
    val usage: Map<String, AccountUsage> = emptyMap(),
    val checks: Map<String, PhoneKeyCheck> = emptyMap(),
    val checking: Set<String> = emptySet(),
    /** By account name: the models it offers. */
    val models: Map<String, List<ModelOption>> = emptyMap(),
    /** The service being signed in to. */
    val signingIn: String? = null,
    /** What went wrong last at a service, by its id. */
    val notes: Map<String, String> = emptyMap(),
    /** Those of `notes` that say what else can be done, not that something went wrong. */
    val advice: Map<String, String> = emptyMap(),
) {
    fun of(provider: String): List<PhoneAccount> = all.filter { it.provider == provider }
    fun title(a: PhoneAccount): String = a.title(of(a.provider))
    /** Its service said no to it when it was last asked. */
    fun refused(a: PhoneAccount): Boolean = checks[a.name] is PhoneKeyCheck.Refused

    /** Whether a thread could run on one of the accounts at `p` now. */
    fun ready(p: PhoneProviderInfo): Boolean =
        of(p.id).any { !it.ended && !refused(it) && it.agentKey !in out && !models[it.name].isNullOrEmpty() }
}

/**
 * What the user does with the accounts on this phone: add, name, use for new threads, sign in
 * again, remove. ChatGPT's are in [ChatGPTAccounts]; which accounts are at their limit is here for
 * all of them.
 */
class PhoneAccountBook(
    private val keys: PhoneKeys, private val signIns: SignIns, private val tokens: SignInTokens, private val lists: PhoneModelLists,
    val labels: AccountLabels, private val defaults: AccountDefaults, private val limits: PhoneLimits, private val tally: PhoneTally,
    private val http: OkHttpClient, private val scope: CoroutineScope, private val now: () -> Long = System::currentTimeMillis,
    /** Where an account's usage is asked (tests' own), by service. */
    private val usageAt: (String) -> String? = { null },
    /** The phone's agents changed: its host lists them again. */
    private val changed: () -> Unit,
) {
    private val _state = MutableStateFlow(AccountsState())
    val state: StateFlow<AccountsState> = _state.asStateFlow()

    /** Every account on this phone. */
    fun all(): List<PhoneAccount> {
        val keyed = keys.names()
        val signed = signIns.names()
        return PhoneCatalog.providers.flatMap { p ->
            val first = defaults.name(p.id)
            (keyed + signed).filter { AccountKey.base(it) == p.id }.sortedWith(compareBy({ it != first }, { it })).map { name ->
                val record = if (name in signed) signIns.record(name) else null
                PhoneAccount(name, p.id, labels.label(name), record?.name, record != null, name !in keyed || record?.ended == true)
            }
        }
    }

    fun reload() {
        val all = all()
        val models = all.associate { it.name to lists.models(PhoneCatalog.provider(it.provider)!!, it.name) }
        val out = limits.out()
        _state.update { it.copy(all = all, models = models, out = out) }
    }

    private fun announce() { reload(); changed() }
    private fun title(name: String?) = _state.value.let { s -> s.all.firstOrNull { it.name == name }?.let(s::title) }

    /** What the page said is said once: another visit starts clean. */
    fun clearNote(provider: String) = _state.update { it.copy(notes = it.notes - provider) }
    private fun fail(provider: String, words: String) = _state.update { it.copy(notes = it.notes + (provider to words)) }

    /** What else the user can do or should know, after anything said already. */
    private fun say(provider: String, words: String) = _state.update { s ->
        val all = listOfNotNull(s.advice[provider]?.takeIf { it == s.notes[provider] }, words).joinToString(" ")
        s.copy(notes = s.notes + (provider to all), advice = s.advice + (provider to all))
    }

    // Adding

    /**
     * Signs in to `p` in its own page, on the account `again` or (null) on one more. Answers with the
     * account signed in to; null when none was.
     */
    suspend fun signIn(p: PhoneProviderInfo, browser: SignInBrowser, again: String? = null, label: String = ""): String? {
        while (true) {
            val was = _state.value
            if (was.signingIn != null) return null
            if (_state.compareAndSet(was, was.copy(signingIn = p.id, notes = was.notes - p.id))) break
        }
        val before = all().map { it.name }.toSet()
        val fresh = fresh(_state.value.of(p.id).size, again != null)
        try {
            val service = signIns.service(p.id)
            val done = if (service != null) {
                val attempt = SignInAttempt(service)
                // Closed by the user: nothing to say.
                val callback = LoopbackSignIn.run(browser, SignInAttempt.CALLBACK_PATH, attempt.state, fresh = fresh) { attempt.url(it) } ?: return null
                signIns.finish(attempt, callback, http, again)
            } else {
                signIns.keep(OpenRouterSignIn.run(browser, http, fresh) ?: return null, p.id, again)
            }
            kept(done, p, again, before)
            // Its models and usage are read on the page it's shown on.
            scope.launch { added(done.name, label) }
            return done.name
        } catch (e: PhoneProviderError) {
            fail(p.id, e.message)
        } catch (e: RequestFailed) {
            fail(p.id, e.message ?: "The sign-in couldn't start. Try again.")
        } finally {
            _state.update { it.copy(signingIn = null) }
        }
        return null
    }

    /**
     * Says it when the account that came back isn't the one asked for, and ends the sign-in that was
     * there before. `before`: the accounts there were.
     */
    fun kept(k: SignIns.Kept, p: PhoneProviderInfo, again: String?, before: Set<String>) {
        announce()
        val now = title(k.name)
        if (k.other && now != null) {
            say(p.id, "You signed in to $now, so that account was ${if (k.name in before) "signed in to again" else "added"}. ${title(again) ?: p.name} is as it was.")
        }
        if (again == null && k.name in before && now != null) say(p.id, "$now was here already, so it was signed in to again.")
        if (k.pasted) say(p.id, "The earlier ${p.noun} stays in your ${p.name} account until you delete it there.")
        if (k.old != null) scope.launch {
            if (signIns.revoke(k.old, p.id, http) != true && p.id in KEYS_STAY) say(p.id, "The earlier key stays in your ${p.name} account until you delete it there.")
        }
    }

    /**
     * Keeps a pasted key: on the account `into`, on the one that already has that very key, or as one
     * more. Answers with the account's name; null when the phone didn't keep it.
     */
    fun save(typed: String, p: PhoneProviderInfo, into: String? = null, label: String = ""): String? {
        val key = typed.trim().ifEmpty { return null }
        // Check the destination under the same lock as removal, before writing anything.
        var old: SignInRecord? = null
        val place = signIns.whole {
            val mine = all().filter { it.provider == p.id }.map { it.name }
            if (into != null && into !in mine) return@whole null
            val target = into ?: mine.firstOrNull { keys.key(it) == key } ?: AccountKey.next(p.id, mine.toSet(), now())
            // The very key a sign-in gave is still that sign-in.
            old = signIns.record(target)?.takeIf { it.token != key }
            if (!keys.save(key, target)) return@whole null
            if (old != null) signIns.forget(target)
            target
        } ?: return null
        clearNote(p.id)
        old?.takeIf { it.live }?.let { was ->
            scope.launch {
                if (signIns.revoke(was, p.id, http) == true) return@launch
                say(p.id, if (p.id in KEYS_STAY) "The earlier key stays in your ${p.name} account until you delete it there."
                    else "To end the earlier sign-in at ${p.name} too, remove Trek in your account there.")
            }
        }
        reload()
        scope.launch { added(place, label) }
        return place
    }

    private suspend fun added(name: String, label: String) {
        if (label.isNotBlank()) labels.set(label, name)
        limits.clear("direct:$name")
        announce()
        check(name)
        readUsage(name)
    }

    // Looking

    /** Reads the account's models with its key: that it works, and what it offers. */
    suspend fun check(name: String): PhoneKeyCheck? {
        val p = PhoneCatalog.provider(AccountKey.base(name)) ?: return null
        while (true) {
            val was = _state.value
            if (name in was.checking) return null
            if (_state.compareAndSet(was, was.copy(checking = was.checking + name, checks = was.checks - name))) break
        }
        fun found(check: PhoneKeyCheck) = check.also { _state.update { s -> s.copy(checks = s.checks + (name to check)) } }
        try {
            val key = try { tokens.token(name) } catch (e: PhoneProviderError) {
                announce()
                return if (_state.value.all.any { it.name == name && it.ended }) null else found(PhoneKeyCheck.Unchecked(e.message))
            } ?: return null
            // The answer counts only while this is still the saved key: one about a key removed or
            // replaced meanwhile is dropped, its list with it.
            val result = PhoneKeyCheck.run(p, key, http, lists, name) { keys.key(name) == key }
            if (keys.key(name) != key) return null
            found(result)
            // A new model list: the model menu changes.
            announce()
            return result
        } finally {
            _state.update { it.copy(checking = it.checking - name) }
        }
    }

    /** Asks the service how much is used, where it says. */
    suspend fun readUsage(name: String) {
        val provider = AccountKey.base(name)
        val now = PhoneUsage.read(name, tokens, http, usageAt(provider)) ?: return
        _state.update { it.copy(usage = it.usage + (name to now)) }
        if (now.out) limits.mark("direct:$name", now.resets)
        // (OpenRouter tells of the key's own limit, not of the account's credits.)
        else if (provider != "openrouter") limits.clear("direct:$name")
    }

    // Changing

    fun rename(name: String, label: String?) {
        labels.set(label, name)
        announce()
    }

    /** New threads on this service start on this account. Those that are there stay on theirs. */
    fun setDefault(a: PhoneAccount) {
        defaults.set(a.name, a.provider)
        announce()
    }

    /**
     * Off this phone: its key or tokens, its name, its models. A sign-in is ended at the service too,
     * after it's gone from here.
     */
    suspend fun remove(a: PhoneAccount) {
        tokens.settled(a.name)
        var record: SignInRecord? = null
        val gone = signIns.whole {
            record = signIns.record(a.name)
            signIns.forget(a.name) && keys.remove(a.name)
        }
        if (!gone) return fail(a.provider, "This phone kept ${_state.value.title(a)}. Try again.")
        lists.forget(a.name)
        labels.set(null, a.name)
        limits.clear(a.agentKey)
        tally.forget(a.agentKey)
        if (defaults.name(a.provider) == a.name) defaults.set(null, a.provider)
        _state.update { it.copy(usage = it.usage - a.name, checks = it.checks - a.name, notes = it.notes - a.provider) }
        announce()
        val service = signIns.service(a.provider) ?: return
        if (signIns.revoke(record, a.provider, http) == false) {
            say(a.provider, "Signed out on this ${ThisDevice.NOUN}. To end it at ${service.name} too, remove Trek in your account there.")
        }
    }

    companion object {
        /** A sign-in there gives an ordinary key of the user's, which outlives it. */
        private val KEYS_STAY = listOf("openrouter", "nanogpt")

        /**
         * Whether a service's page opens with nobody signed in: for one more account, so it isn't the
         * first one again, and where there are several, so it isn't whichever the browser knows.
         */
        fun fresh(accounts: Int, again: Boolean): Boolean = accounts > (if (again) 1 else 0)
    }
}
