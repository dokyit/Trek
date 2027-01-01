package dev.trek.mobile.model

import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.net.SignInBrowser
import dev.trek.mobile.proto.AddBots
import dev.trek.mobile.proto.BotAction
import dev.trek.mobile.proto.BotChat
import dev.trek.mobile.proto.BotDetails
import dev.trek.mobile.proto.BotEdit
import dev.trek.mobile.proto.BotKinds
import dev.trek.mobile.proto.BotSend
import dev.trek.mobile.proto.BotUnsent
import dev.trek.mobile.proto.BotCheckReply
import dev.trek.mobile.proto.BotHire
import dev.trek.mobile.proto.BotsList
import dev.trek.mobile.proto.CheckBot
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ConnectionAction
import dev.trek.mobile.proto.ConnectionCatalog
import dev.trek.mobile.proto.ConnectionsList
import dev.trek.mobile.proto.DoBotAction
import dev.trek.mobile.proto.DoConnectionAction
import dev.trek.mobile.proto.EditBot
import dev.trek.mobile.proto.GetBotKinds
import dev.trek.mobile.proto.GetBots
import dev.trek.mobile.proto.GetConnectionCatalog
import dev.trek.mobile.proto.GetConnections
import dev.trek.mobile.proto.HireBot
import dev.trek.mobile.proto.PhoneSignInReply
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.carriesSecret
import kotlin.coroutines.CoroutineContext
import kotlin.coroutines.EmptyCoroutineContext
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** What a page asked a computer for: nothing yet, what came, and why it didn't. */
data class Asked<T>(val value: T? = null, val failure: String? = null)

/** Something a page started: under way (`action`: what, on a connection), or the words for why it didn't work. */
data class Doing(val busy: Boolean = false, val error: String? = null, val action: ConnectionAction? = null)

/** A credential being checked: what the computer said last, and until when an Allow is waited for. */
data class Checked(val reply: BotCheckReply, val until: Long)

/**
 * One computer's Bots and Connections, shared by the pages about them: a bot's page and the list
 * show the same rows. Nothing typed for a credential is kept here: it goes in the request, and the
 * page that asked for it clears its field.
 */
class Integrations(
    val hostId: String,
    private val send: suspend (ClientMessage, Long) -> ServerMessage.Reply,
    /** A key may go to this computer: over an encrypted link, or to the demo on this phone. */
    private val takesSecrets: () -> Boolean,
    /** The app's own: what a page started goes on, and is heard, when the page has gone. */
    private val scope: CoroutineScope,
    /** Where a page's work runs: the app's main thread, as what follows an answer closes pages. */
    private val main: () -> CoroutineContext = { EmptyCoroutineContext },
    private val name: () -> String = { "Your computer" },
    private val state: () -> ConnectionState? = { null },
    private val serves: (String) -> Boolean = { false },
) {
    // A first send may be acknowledged before the list has caught up.
    private val _started = MutableStateFlow(emptyMap<String, String>())
    val started = _started.asStateFlow()
    fun rememberThread(bot: String, thread: String) = _started.update { it + (bot to thread) }
    fun forgetThread(bot: String) = _started.update { it - bot }

    private val _talk = MutableStateFlow(emptyMap<BotTarget, TalkDraft>())
    internal val talk = _talk.asStateFlow()
    internal fun keep(target: BotTarget, draft: TalkDraft) = _talk.update {
        if (draft == TalkDraft()) it - target else it + (target to draft)
    }

    /** Each reply owns its completion. A slow read receipt must never gate the next send. */
    internal fun sendReply(
        target: BotTarget, chat: BotChat?, text: String, retry: String?,
        deliver: suspend (BotSend) -> String?, accepted: suspend (String?) -> Unit, notice: (String) -> Unit,
    ) {
        if (chat != null && (chat.bot_id != target.bot || chat.conversation != target.conversation)) return
        val draft = talk.value[target] ?: TalkDraft()
        if (draft.busy || text.isBlank()) return
        if (retry == null) {
            if (text != (draft.failed?.text ?: draft.text)) return
        } else {
            val entry = chat?.unsent?.firstOrNull { it.id == retry } ?: return
            if (draft.failed != null || !draft.available(entry) || text != entry.text) return
        }
        val reply = PendingReply(text, chat?.messages?.lastOrNull()?.id, chat?.unsent.orEmpty().map { it.id }.toSet(), retry)
        keep(target, draft.copy(text = if (retry == null && draft.failed == null) "" else draft.text,
            failed = null, pending = draft.pending + reply))
        scope.launch(main()) {
            val thread = try {
                deliver(BotSend(target.bot, target.conversation, text))
            } catch (e: RequestFailed) {
                val current = talk.value[target] ?: return@launch
                // Polling can confirm delivery before the request itself times out.
                if (current.pending.none { it === reply }) return@launch
                if (e.code == RequestFailed.UNSURE) {
                    keep(target, current.finish(reply, Delivery.Unconfirmed))
                } else {
                    val failed = if (retry == null) BotUnsent("local", text, e.message.orEmpty(), System.currentTimeMillis()) else null
                    keep(target, current.finish(reply, null).copy(failed = failed))
                    if (retry != null) notice(e.message.orEmpty())
                }
                return@launch
            }
            talk.value[target]?.let { current ->
                // A bot on this computer opens a thread. Only external chats echo sent messages.
                val next = current.finish(reply, if (chat == null) null else Delivery.Accepted)
                keep(target, if (retry == null) next else next.copy(taken = next.taken + retry))
            }
            try { accepted(thread) } catch (e: RequestFailed) { notice(e.message.orEmpty()) }
        }
    }

    private val _bots = MutableStateFlow(Asked<BotsList>())
    val bots: StateFlow<Asked<BotsList>> = _bots.asStateFlow()
    private val _kinds = MutableStateFlow(Asked<BotKinds>())
    /** Every kind New bot offers there, with what each can be given now. */
    val kinds: StateFlow<Asked<BotKinds>> = _kinds.asStateFlow()
    private val _connections = MutableStateFlow(Asked<ConnectionsList>())
    val connections: StateFlow<Asked<ConnectionsList>> = _connections.asStateFlow()
    private val _catalog = MutableStateFlow(Asked<ConnectionCatalog>())
    val catalog: StateFlow<Asked<ConnectionCatalog>> = _catalog.asStateFlow()

    /** Counts what was done, so a list asked for before it doesn't undo what the computer said after. */
    private val did = java.util.concurrent.atomic.AtomicInteger()

    private val _doing = MutableStateFlow(emptyMap<String, Doing>())
    /** What pages started, by the name each gave it. */
    val doing: StateFlow<Map<String, Doing>> = _doing.asStateFlow()
    private val _checks = MutableStateFlow(emptyMap<String, Checked>())
    /** The checks of Connect pages, by page. */
    val checks: StateFlow<Map<String, Checked>> = _checks.asStateFlow()

    /** Runs `work` in the app's own scope and on its main thread, once at a time under `name`; what it refuses is `doing`'s error. */
    fun start(name: String, action: ConnectionAction? = null, work: suspend () -> Unit) {
        if (_doing.value[name]?.busy == true) return
        _doing.update { it + (name to Doing(busy = true, action = action)) }
        scope.launch(main()) {
            val error = try { work(); null } catch (e: RequestFailed) { e.message.orEmpty() }
            _doing.update { if (error == null) it - name else it + (name to Doing(error = error)) }
        }
    }

    /** Forgets why `name` didn't work: it's about to be tried differently. */
    fun forget(name: String) = _doing.update { if (it[name]?.busy == true) it else it - name }

    fun checked(page: String, check: Checked?) = _checks.update { if (check == null) it - page else it + (page to check) }

    suspend fun loadBots() = load(_bots, GetBots)
    suspend fun loadConnections() = load(_connections, GetConnections)
    suspend fun loadCatalog() = load(_catalog, GetConnectionCatalog)

    private suspend inline fun <reified T : Any> load(into: MutableStateFlow<Asked<T>>, message: ClientMessage) {
        val before = did.get()
        // Trying again spins again.
        into.update { it.copy(failure = null) }
        try {
            val reply = read<T>(ask(message, READ_MS))
            if (before == did.get()) into.value = Asked(reply)
        } catch (e: RequestFailed) {
            // What was shown stays: the page asks again.
            if (before == did.get()) into.value = into.value.copy(failure = e.message)
        }
    }

    /** Nothing done here changes the kinds, so an answer always counts; one that doesn't come leaves those read before. */
    suspend fun loadKinds() {
        _kinds.update { it.copy(failure = null) }
        try {
            _kinds.value = Asked(read<BotKinds>(ask(GetBotKinds, READ_MS)))
        } catch (e: RequestFailed) {
            _kinds.update { it.copy(failure = e.message) }
        }
    }

    /** The list after, or the computer's words as [RequestFailed]. */
    suspend fun act(action: BotAction): BotsList = botsAfter(DoBotAction(action))
    suspend fun hire(hire: BotHire): BotsList = botsAfter(HireBot(hire))
    suspend fun add(checkId: String, remoteIds: List<String>, name: String, model: String?, remoteId: String?): BotsList =
        botsAfter(AddBots(checkId, remoteIds, name, model, remoteId))

    /** Changes one of Trek's own bots: its page after, or the computer's words as [RequestFailed], with nothing changed. */
    suspend fun edit(edit: BotEdit): BotDetails {
        did.incrementAndGet()
        val page = try {
            read<BotDetails>(ask(EditBot(edit)))
        } finally {
            did.incrementAndGet()
        }
        // Its row says its name, what it's for and when it runs.
        scope.launch(main()) { loadBots() }
        if (page.bot_id != edit.botId) throw RequestFailed("${name()} answered for another bot.")
        return page
    }

    private suspend fun botsAfter(message: ClientMessage): BotsList {
        did.incrementAndGet()
        try {
            return read<BotsList>(ask(message)).also { _bots.value = Asked(it) }
        } finally {
            // A list asked for while this was under way may be from before it.
            did.incrementAndGet()
        }
    }

    /** Checks a credential. A refusal is the reply's `error`. */
    suspend fun check(platform: String, secret: String?, endpoint: String?): BotCheckReply = try {
        read(ask(CheckBot(platform, secret, endpoint, null)))
    } catch (e: RequestFailed) {
        BotCheckReply("", error = e.message)
    }

    /** How a check that waits for Allow stands; null when the computer couldn't be asked just now. */
    suspend fun poll(checkId: String): BotCheckReply? = try {
        read(ask(CheckBot(null, null, null, checkId), READ_MS))
    } catch (e: RequestFailed) {
        if (e.code == null || e.code == RequestFailed.NOT_SENT || e.code == RequestFailed.UNSURE) null else BotCheckReply(checkId, error = e.message)
    }

    suspend fun act(action: ConnectionAction): ConnectionsList {
        did.incrementAndGet()
        try {
            return read<ConnectionsList>(ask(DoConnectionAction(action))).also { _connections.value = Asked(it) }
        } finally {
            did.incrementAndGet()
        }
    }

    /** A connection's sign-in on this computer can be finished here. */
    val signsInHere: Boolean get() = serves("phone_sign_in") && takesSecrets()

    /**
     * Does `action`, with the sign-in it leads to, if any, in a browser here where the computer can
     * do that; in the computer's own browser where it can't.
     */
    suspend fun connect(action: ConnectionAction, browser: SignInBrowser): ConnectionOutcome =
        if (action.signsIn(signsInHere)) signInHere(action, browser)
        else try { ConnectionOutcome(act(action)) } catch (e: RequestFailed) { ConnectionOutcome(why = e.message.orEmpty()) }

    // The pages keep what they show until it has ended, as they show it's under way themselves.
    suspend fun signInHere(action: ConnectionAction, browser: SignInBrowser, limitMs: Long = SIGN_IN_LIMIT_MS): ConnectionOutcome =
        ConnectionSignIn(
            name(), state,
            send = { message, timeout ->
                did.incrementAndGet()
                try {
                    read<PhoneSignInReply>(ask(message, timeout))
                } finally {
                    did.incrementAndGet()
                }
            },
            connections = { loadConnections(); connections.value.takeIf { it.failure == null }?.value },
        ).run(action, browser, limitMs).also { went -> went.list?.let { _connections.value = Asked(it) } }

    private suspend fun ask(message: ClientMessage, timeoutMs: Long = ACTION_MS): ServerMessage.Reply {
        // The pages don't offer it; nothing gets past here either.
        if (message.carriesSecret && !takesSecrets()) throw RequestFailed("The link isn't encrypted, so a key can't go over it. Pair again to encrypt it.")
        return send(message, timeoutMs)
    }

    private inline fun <reified T> read(reply: ServerMessage.Reply): T = reply.read()
}

/** How long the computer's answer is waited for, as the iPhone does: something read, something done. */
private const val READ_MS = 20_000L
private const val ACTION_MS = 60_000L

/** What to do when a computer's Trek is too old to serve `what`: update it there. */
fun HostUi.needsUpdateLine(what: String): String {
    val now = if (version.isNullOrEmpty()) "" else " (it has Trek $version)"
    return "To use $what from this phone, update Trek on $name$now. On $name, choose Trek › Check for Updates; this fills in as soon as it's back."
}

val HostUi.connected: Boolean get() = state is ConnectionState.Connected

/** The name without its owner's: "Sam's MacBook Pro" is "MacBook Pro". */
fun shortMachine(name: String): String {
    for (mark in listOf("’s ", "'s ")) {
        val i = name.indexOf(mark)
        if (i > 0) name.substring(i + mark.length).trim().let { if (it.isNotEmpty()) return it }
    }
    return name
}

/** What a row says while this computer's answer hasn't come: asked for, or waiting for it to be reachable. */
val HostUi.waitingWords: String get() = if (connected) "Asking $name…" else "Shown once ${shortMachine(name)} is connected"
