package dev.trek.mobile.phone

import dev.trek.mobile.model.Prefs
import dev.trek.mobile.net.LoopbackSignIn
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.net.SignInBrowser
import dev.trek.mobile.proto.AgentOption
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

/** The ChatGPT accounts on this phone as the screens show them. */
data class ChatGPTState(
    val all: List<ChatGPTAccount> = emptyList(),
    val active: ChatGPTAccount? = null,
    /** The one Continue with ChatGPT signs in to again. */
    val last: ChatGPTAccount? = null,
    val signingIn: Boolean = false,
    /** Account ids whose sign-out is under way. */
    val leaving: Set<String> = emptySet(),
    /** Account ids whose models are being read. */
    val reading: Set<String> = emptySet(),
    /** The user's own names, by account id. */
    val labels: Map<String, String> = emptyMap(),
    /** What went wrong last, or what the user should know (a sign-out OpenAI didn't confirm). */
    val note: String? = null,
    /** The first sign-in with plan use on: said once, ever. */
    val welcoming: Boolean = false,
) {
    fun label(a: ChatGPTAccount): String = labels[a.id] ?: a.label(all)

    /** The account `agent` runs on: the one in its key, else the one in use. */
    fun of(agent: String?): ChatGPTAccount? {
        if (!PhoneAgents.isChatGPT(agent)) return null
        val id = AccountKey.slot(agent!!) ?: return active
        return all.firstOrNull { it.id == id }
    }
    /** Accounts with a session, then those kept to sign in to again. */
    val signedIn: List<ChatGPTAccount> get() = all.filter { it.signedIn }
    /** The one new threads use, then the others signed in, then those kept to sign in to again. */
    val listed: List<ChatGPTAccount> get() = signedIn.sortedByDescending { it.id == active?.id } + all.filter { !it.signedIn }
}

/** What the user does with their ChatGPT accounts. The tokens stay in [ChatGPTService]. */
class ChatGPTAccounts(
    private val service: ChatGPTService, private val prefs: Prefs, private val lists: PhoneModelLists,
    private val names: AccountLabels, private val limits: PhoneLimits, private val tally: PhoneTally,
    /** The phone's agents changed: its host lists them again. */
    private val changed: () -> Unit,
) {
    private val vault get() = service.vault
    private val _state = MutableStateFlow(ChatGPTState())
    val state: StateFlow<ChatGPTState> = _state.asStateFlow()

    fun reload() {
        val all = vault.accounts()
        val active = vault.active()
        val last = vault.last()
        val labels = all.mapNotNull { a -> names.label(list(a.id))?.let { a.id to it } }.toMap()
        _state.update { it.copy(all = all, active = active, last = last, labels = labels) }
    }

    private fun announce() { reload(); changed() }
    fun clearNote() = _state.update { it.copy(note = null) }
    fun welcomed() = _state.update { it.copy(welcoming = false) }

    /**
     * Signs in to `account` again, or (null) adds one. `consent`: the user is turning plan use on.
     * Another one is signed in to in a browser with nobody in it, so it isn't the same one again.
     */
    suspend fun signIn(account: ChatGPTAccount?, browser: SignInBrowser, consent: Boolean = false) {
        if (!claim { it.copy(signingIn = true, note = null).takeIf { _ -> !it.signingIn } }) return
        // A client id kept from a sign-in that didn't finish gets one more try. If that one ends without
        // a sign-in too, the next registers anew rather than hold the user to it.
        val held = if (account == null) vault.pending else null
        var signedIn = false
        try {
            val host = vault.hostID() ?: throw PhoneProviderError("This phone didn't keep the sign-in. Try again.")
            val attempt = ChatGPTSignIn(account, vault.pending, host, consent)
            // Closed by the user: nothing to say.
            val callback = LoopbackSignIn.run(browser, ChatGPTSignIn.CALLBACK_PATH, attempt.state, fresh = account == null && _state.value.all.isNotEmpty()) { attempt.url(service.endpoints, it) } ?: return
            val done = service.finish(attempt, callback)
            signedIn = true
            limits.clear(PhoneAgents.chatGPT(done.id))
            reload()
            readModels(done)
            announce()
            if (done.usesPlan && prefs.string(WELCOMED) == null) {
                prefs.set(WELCOMED, "true")
                _state.update { it.copy(welcoming = true) }
            }
        } catch (_: ChatGPTSignIn.Declined) {
            say("ChatGPT wasn't connected: the request was declined.")
        } catch (e: PhoneProviderError) {
            say(e.message)
        } catch (e: RequestFailed) {
            say(e.message)
        } finally {
            if (held != null && !signedIn && vault.pending == held) vault.pending = null
            _state.update { it.copy(signingIn = false) }
        }
    }

    private fun say(words: String?) = _state.update { it.copy(note = words) }

    /** Changes the state in one step, when `change` allows it (null: not now). */
    private fun claim(change: (ChatGPTState) -> ChatGPTState?): Boolean {
        while (true) {
            val was = _state.value
            if (_state.compareAndSet(was, change(was) ?: return false)) return true
        }
    }

    /** New threads start on this account from now on. A thread that's there stays on its own. */
    suspend fun use(a: ChatGPTAccount) {
        if (!a.ready) return
        vault.setActive(a.id)
        announce()
        readModels(a)
    }

    suspend fun signOut(a: ChatGPTAccount) {
        if (!claim { if (a.id in it.leaving) null else it.copy(leaving = it.leaving + a.id, note = null) }) return
        try {
            val confirmed = service.signOut(a.id)
            lists.forget(list(a.id))
            limits.clear(PhoneAgents.chatGPT(a.id))
            announce()
            if (!confirmed) say("Signed out on this ${ThisDevice.NOUN}. ChatGPT couldn't be told, so also disconnect Trek in ChatGPT's settings.")
        } catch (e: PhoneProviderError) {
            say(e.message)
        } finally {
            _state.update { it.copy(leaving = it.leaving - a.id) }
        }
    }

    /** A signed-out account off the list. Its client id goes with it. */
    fun forget(a: ChatGPTAccount) {
        if (a.signedIn) return
        clearNote()
        if (!vault.forget(a.id)) return say("This phone kept ${_state.value.label(a)}. Try again.")
        names.set(null, list(a.id))
        tally.forget(PhoneAgents.chatGPT(a.id))
        announce()
    }

    /** The user's own name for it; null or empty is its email again. */
    fun rename(a: ChatGPTAccount, label: String?) {
        names.set(label, list(a.id))
        announce()
    }

    suspend fun readModels(a: ChatGPTAccount) {
        if (!a.ready || !claim { if (a.id in it.reading) null else it.copy(reading = it.reading + a.id) }) return
        try {
            val models = service.models(a.id)
            if (models.isEmpty()) say("ChatGPT listed no models for this account.")
            else { lists.store(models, list(a.id)); announce() }
        } catch (e: PhoneProviderError) {
            reload()
            // Said on ChatGPT's own page, where signing in again is right there.
            val ended = _state.value.all.any { it.id == a.id && !it.signedIn }
            say(if (ended) "The sign-in to ${_state.value.label(a)} has ended. Sign in to it again." else e.message)
        } finally {
            _state.update { it.copy(reading = it.reading - a.id) }
        }
    }

    /** Each account's models, read again when they were never read or are hours old: true when any changed. */
    suspend fun refreshModels(): Boolean {
        var changed = false
        for (a in vault.accounts()) {
            if (!a.ready || !lists.stale(list(a.id))) continue
            val models = try { service.models(a.id) } catch (_: PhoneProviderError) { continue }
            if (models.isEmpty()) continue
            if (models != lists.cached(list(a.id))) changed = true
            lists.store(models, list(a.id))
        }
        return changed
    }

    /** An agent for each account that can run, the one in use first. */
    fun agents(): List<AgentOption> {
        val all = vault.accounts()
        val active = vault.active()?.id
        return all.filter { it.ready }.sortedByDescending { it.id == active }.mapNotNull { a ->
            val models = lists.cached(list(a.id)).ifEmpty { return@mapNotNull null }
            AgentOption(
                PhoneAgents.chatGPT(a.id), "ChatGPT", models.first().id, models, "openai", unchosen = active == null,
                account = if (all.size > 1) names.label(list(a.id)) ?: a.label(all) else null,
            )
        }
    }

    /**
     * `agent` with its account said, where it isn't: a thread doesn't change plans because another
     * account was chosen for new ones, nor because the one it's on has to be signed in to again.
     */
    fun pinned(agent: String): String =
        if (!PhoneAgents.isChatGPT(agent) || AccountKey.slot(agent) != null) agent else vault.chosen()?.let(PhoneAgents::chatGPT) ?: agent

    companion object {
        private const val WELCOMED = "chatgpt.welcomed"
        /** The name an account's model list is kept under. */
        fun list(id: String) = "chatgpt:$id"
    }
}
