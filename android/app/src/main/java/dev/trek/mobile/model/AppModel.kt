package dev.trek.mobile.model

import dev.trek.mobile.proto.UpdatePhone
import dev.trek.mobile.net.Address
import dev.trek.mobile.net.CertificatePin
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.Fingerprint
import dev.trek.mobile.net.PairingLink
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.demo.DemoStage
import dev.trek.mobile.net.HostLink
import dev.trek.mobile.phone.PhoneAnswers
import dev.trek.mobile.phone.PhoneHost
import dev.trek.mobile.phone.PhoneModels
import dev.trek.mobile.phone.PhoneToolCall
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.net.TrekConnection
import dev.trek.mobile.net.Transport
import dev.trek.mobile.proto.Access
import dev.trek.mobile.proto.CardAction
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.ComputerSettings
import dev.trek.mobile.proto.ConnectionsList
import dev.trek.mobile.proto.SetSettings
import dev.trek.mobile.proto.SettingsChange
import dev.trek.mobile.proto.Consult
import dev.trek.mobile.proto.ImageUpload
import dev.trek.mobile.proto.Uploads
import dev.trek.mobile.proto.effortLabel
import dev.trek.mobile.proto.HostInfo
import dev.trek.mobile.proto.ProjectSummary
import dev.trek.mobile.proto.RunState
import dev.trek.mobile.proto.SendMode
import dev.trek.mobile.proto.SearchReply
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.SecretAsk
import dev.trek.mobile.proto.ServerAsk
import dev.trek.mobile.proto.ServerValue
import dev.trek.mobile.store.Pairing
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.answeredAt
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.AnswerResponse
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.HomeMessage
import dev.trek.mobile.proto.MachineInfoReply
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import dev.trek.mobile.ui.Screen
import kotlinx.coroutines.withContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import okhttp3.OkHttpClient

/** A thread and the computer it's on. Its key is qualified, `host:id`, so two computers never collide. */
data class HostThread(val hostId: String, val thread: ThreadSummary) {
    val key: String get() = "$hostId:${thread.id}"
}

/** What a paired computer looks like on screen. */
data class HostUi(
    val hostId: String,
    val name: String,
    val state: ConnectionState,
    val transport: Transport,
    val address: String,
    val version: String? = null,
    val features: List<String> = emptyList(),
    /** The computer lets a phone allow a request for the rest of a session (null: not heard yet). */
    val sessionApprovals: Boolean? = null,
    /** The computer's "New thread" defaults and its follow-up setting (steer or queue), once heard. */
    val defaultAgent: String? = null,
    val defaultModel: String? = null,
    val defaultEffort: String? = null,
    val followUp: String? = null,
    /** What it is ("macos", "windows", "linux"), once it has said. */
    val platform: String? = null,
    /** The computer lets this phone write permission rules ("Always allow…"; null: not heard yet). */
    val phoneRules: Boolean? = null,
    /** The computer's settings this phone may see and change, once heard. */
    val settings: ComputerSettings? = null,
    /** How the computer looks, and whether it has said (its snapshot has come). */
    val look: MacLook? = null,
    val lookHeard: Boolean = false,
    /** The newest Trek it knows of, once its snapshot has come. */
    val release: TrekRelease? = null,
    /** What its sleep does to Trek there, as it last said. */
    val power: HostPower? = null,
    /**
     * When it said it was going to sleep (ms): one that pauses from then on, until it's known to be
     * awake again (`askWhetherAwake`); another once its connection went, until it's back.
     */
    val sleptAt: Long? = null,
    /** The computers it said it could wake now, while it's connected ([Waking]). */
    val canWake: Set<String> = emptySet(),
    /** It's being woken: which tap of Wake this is. */
    val waking: Int? = null,
    /** Since when (ms). */
    val wakingSince: Long? = null,
    /** Why waking it didn't work, until it's tried again or answers. */
    val wakeFailed: String? = null,
    /** It was looked for and didn't answer, and hasn't since. */
    val lost: Boolean = false,
    /** When its connection went (ms), as long as it's gone; null when this phone wasn't there to see it. */
    val offlineSince: Long? = null,
    /** Try now was tapped while it slept: it's seen to be looked for, until that's over. */
    val trying: Boolean = false,
) {
    val kind: MachineKind get() = MachineKind.of(platform)
    val connected: Boolean get() = state is ConnectionState.Connected
    /**
     * Words of an answer can go to other models too: it answers, takes consultants (the composer's
     * consult chip goes by the same) and has models to pick from. The iPhone's `wordsActions`.
     */
    fun consults(agents: List<AgentOption>): Boolean = connected && "consult" in features && agents.isNotEmpty()
    /** It should be there and isn't. The demo coming up is neither. */
    val isAway: Boolean get() = !connected && state != ConnectionState.Stopped && !(hostId == DemoHost.ID && version == null)
    /** No "New thread" while the computer can't be trusted or has refused this phone. */
    val canStart: Boolean get() = state !is ConnectionState.IdentityChanged && state !is ConnectionState.Unauthorized
    /**
     * Nothing answers where it was, and it isn't being woken. Not one that answered and refused. One
     * that sleeps is, also as it's looked for now and then.
     */
    val unreachable: Boolean
        get() = waking == null && state is ConnectionState.Searching && (state.waiting || wakeFailed != null || (sleeps && !trying))
    /** It answers, but its owner hasn't let this phone in yet. */
    val notLetIn: Boolean get() = state is ConnectionState.Refused
    /** This phone itself, its models' own machine ([PhoneHost]), and not a computer. */
    val isPhone: Boolean get() = hostId == PhoneHost.HOST_ID
    val encrypted: Boolean get() = transport.isEncrypted
    val fingerprintShort: String? get() = (transport as? Transport.Tls)?.pin?.short
}

/** A pairing under way, as the pairing screen shows it. */
sealed interface PairingUi {
    /** "Pair with <name>?": nothing has been sent; the user compares the fingerprint first. */
    data class Confirm(val link: PairingLink, val typedPin: String? = null) : PairingUi {
        val shortFingerprint: String? get() = link.fingerprint?.let { Fingerprint.short(it) } ?: typedPin?.let { Fingerprint.short(it) }
        val encrypted: Boolean get() = link.fingerprint != null || typedPin != null
    }
    data class Working(val name: String, val detail: String) : PairingUi
    data class Failed(val text: String) : PairingUi
    data class Done(val name: String) : PairingUi
    /** It paired, but this phone knew that computer with another certificate: replace it? */
    data class Replace(val pairing: Pairing, val before: String, val now: String) : PairingUi
}

/** One open thread: its transcript, and why it couldn't load, if it couldn't. */
data class ThreadUi(
    val store: ThreadStore = ThreadStore(),
    val error: String? = null,
    /** A page of earlier items is on its way. */
    val loadingEarlier: Boolean = false,
    /**
     * The seq a `subscribe` for what's newer went out with, while it has no answer: after a
     * connection that ended first, the last page is asked for instead.
     */
    val askedAfter: Long? = null,
)

/** A short message over the screen in front. */
data class Shown(
    val text: String, val error: Boolean,
    /** Only spoken, by a screen reader: the page shows it already. */
    val spoken: Boolean = false,
)

data class UiState(
    val hosts: List<HostUi> = emptyList(),
    val threads: List<HostThread> = emptyList(),
    val projects: Map<String, List<ProjectSummary>> = emptyMap(),
    val agents: Map<String, List<AgentOption>> = emptyMap(),
    /** Computers that let a thread run with full access. */
    val fullAccess: Set<String> = emptySet(),
    val pairing: PairingUi? = null,
    val loaded: Boolean = false,
    /** The demo's pretend computer is the one shown: no computer is paired. */
    val demo: Boolean = false,
    /** Rows the list leaves out, by key: sub-agents' threads, threads opened from elsewhere. */
    val unlisted: Map<String, HostThread> = emptyMap(),
    /** The machine picked for the tabs that show one at a time, by its id. */
    val pickedHost: String? = null,
    /** The update of this app a computer is running, or how the last one ended until it's closed. */
    val phoneUpdate: PhoneUpdate? = null,
    /** The update put off, "Later". */
    val updateLater: AppUpdate.Dismissal? = null,
) {
    /** The machines that are computers: this phone left out. */
    val computers: List<HostUi> get() = hosts.filter { !it.isPhone }

    /** [host]'s name, where it isn't the only computer. */
    fun nameAmong(host: HostUi): String? = host.name.takeIf { computers.size > 1 }

    /**
     * The machine Search and Notes read from: the one picked, else the first computer connected,
     * else this phone (always connected), else the first paired.
     */
    val selected: HostUi?
        get() = hosts.firstOrNull { it.hostId == pickedHost } ?: computers.firstOrNull { it.connected } ?: hosts.firstOrNull { it.isPhone } ?: hosts.firstOrNull()

    /** The one for what only a computer has (Basecamp, plan usage): [selected] when it's a computer, else the first. */
    val computer: HostUi? get() = selected?.takeIf { !it.isPhone } ?: computers.firstOrNull()
}

/** A thread asked for, in the words typed: null until the computer answers, then its key or why not. */
data class Starting(val id: Long, val typed: String, val result: Result<String>? = null) {
    val pending: Boolean get() = result == null
}

/**
 * Every paired computer, each with a connection of its own, and their threads merged in one list.
 * A pairing that fails, or a link that drops, leaves the others running.
 */
class AppModel(
    private val store: PairingStore,
    private val http: OkHttpClient,
    private val scope: CoroutineScope,
    private val appVersion: String,
    private val deviceName: () -> String,
    /** Whether the demo was left on when the app last ran. */
    private val demoFlag: DemoFlag = DemoFlag.InMemory(),
    /** Services' logos and bots' pictures, as the computers draw them. */
    val icons: IconStore = IconStore(null),
    /** Settings › Appearance, and the look and art it comes to. */
    val looks: LookStore = LookStore(MapPrefs()) { it == DemoHost.ID },
    /** What's remembered between launches besides the look: the machine picked. */
    private val kept: Prefs = MapPrefs(),
    /** The models this phone calls itself; none in tests about computers. */
    val phone: PhoneModels? = null,
    /** The yes asked for before the user's words go to an agent. */
    val sharing: Sharing = Sharing(MapPrefs()),
    private val prefs: Prefs = MapPrefs(),
    /** What was typed and not sent, kept on this phone between launches. */
    private val draftStore: DraftStore = DraftStore(MapPrefs()),
) {
    private val _followUp = MutableStateFlow(SendMode.entries.firstOrNull { it.name == prefs.string(FOLLOW_UP) } ?: SendMode.steer)
    /** What a message sent while an agent works does, unless its composer says otherwise (Settings › Threads). */
    val followUp: StateFlow<SendMode> = _followUp.asStateFlow()
    fun setFollowUp(mode: SendMode) {
        prefs.set(FOLLOW_UP, mode.name)
        _followUp.value = mode
    }

    private val _ui = MutableStateFlow(UiState(pickedHost = kept.string(PICKED_HOST)))
    val ui: StateFlow<UiState> = _ui.asStateFlow()

    private val connections = java.util.concurrent.ConcurrentHashMap<String, HostLink>()
    private var pairingConnection: TrekConnection? = null

    /** Hooks other parts of the app (notifications, the thread screen) listen on. */
    val messageListeners = java.util.concurrent.CopyOnWriteArrayList<(hostId: String, ServerMessage) -> Unit>()

    /** Short messages for the screen in front ("Settled", "Not sent", the computer's refusal). */
    // Held until a screen shows them: one that comes while no screen listens isn't lost.
    private val _starting = MutableStateFlow<Starting?>(null)
    /** The thread last asked for from the new-thread sheet, and how it went. */
    val starting: StateFlow<Starting?> = _starting.asStateFlow()

    private val _notices = Channel<Toast>(16, BufferOverflow.DROP_OLDEST)
    val notices: Flow<Toast> = _notices.receiveAsFlow()

    private val open = java.util.concurrent.ConcurrentHashMap<String, MutableStateFlow<ThreadUi>>()

    /** The threads' git: status, branches, diffs and what's done with them (the Git sheet). */
    val git = GitModel(this, scope)

    /** The thread a qualified key names, on whichever computer has it. */
    fun row(key: String): HostThread? = _ui.value.threads.firstOrNull { it.key == key } ?: _ui.value.unlisted[key]

    /** A thread's transcript as a flow; [openThread] fills it. */
    fun thread(key: String): StateFlow<ThreadUi> = open.getOrPut(key) { MutableStateFlow(ThreadUi()) }

    /** The thread's screen came up: subscribe to its transcript (the last 200 items). */
    fun openThread(key: String) {
        val flow = open.getOrPut(key) { MutableStateFlow(ThreadUi()) }
        split(key)?.let { (hostId) -> waking.ask(hostId) }
        subscribe(key, flow, afterSeq = null)
    }

    /** "Try again" on a thread that couldn't be loaded: asked for once more. */
    fun retryLoad(key: String) {
        val flow = open[key] ?: return
        if (flow.value.store.loaded) return
        flow.update { it.copy(error = null) }
        subscribe(key, flow, afterSeq = null)
    }

    /** The thread's screen went: the computer can stop sending it. */
    fun closeThread(key: String) {
        val (hostId, threadId) = split(key) ?: return
        open.remove(key)
        // Left, nothing goes from it by itself: what was typed waits as its draft.
        held.drop(key)
        connections[hostId]?.send(ClientMessage.Unsubscribe(threadId))
    }

    fun markSeen(key: String) {
        val (hostId, threadId) = split(key) ?: return
        connections[hostId]?.send(ClientMessage.MarkSeen(threadId))
    }

    private val seen = SeenPolicy()
    @Volatile private var showing: String? = null
    private val _front = MutableStateFlow(true)
    @Volatile private var frontSince = 0L
    /** The app is in front of the user. */
    val front: StateFlow<Boolean> = _front.asStateFlow()
    private val active get() = _front.value

    /** The thread whose screen is in view (null: none), for telling the computer it's being read. */
    fun showing(key: String?) {
        val was = showing
        showing = key
        if (was != null && was != key) seen.forget(was)
        key?.let(::noteSeen)
    }

    /** A thread's screen went: forget it, unless another thread's screen has come since. */
    fun stopShowing(key: String) {
        if (showing == key) showing(null)
    }

    /** The app came to the front or went away. */
    fun active(front: Boolean) {
        if (front && !_front.value) {
            frontSince = System.currentTimeMillis()
            waking.introduceAgain()
        }
        _front.value = front
        // What's typed and not sent, written before Android can end the app.
        if (!front) draftStore.flush()
        if (front) showing?.let(::noteSeen)
    }

    /** Something happened in `key` that the computer may count as unread: see [SeenPolicy]. */
    private fun noteSeen(key: String) {
        val now = System.currentTimeMillis()
        when (val v = seen.note(key, showing == key, active, now)) {
            SeenPolicy.Verdict.Send -> markSeen(key)
            is SeenPolicy.Verdict.Wait -> scope.launch {
                delay(v.ms)
                if (seen.due(key, showing == key, active, System.currentTimeMillis()) == SeenPolicy.Verdict.Send) markSeen(key)
            }
            SeenPolicy.Verdict.No -> Unit
        }
    }

    private fun subscribe(key: String, flow: MutableStateFlow<ThreadUi>, afterSeq: Long?) {
        val (hostId, threadId) = split(key) ?: return
        val conn = connections[hostId] ?: return
        if (afterSeq != null) flow.update { it.copy(askedAfter = afterSeq) }
        scope.launch {
            try {
                // The reply is applied where every message is, in arrival order (`received`).
                conn.request(ClientMessage.Subscribe(threadId, afterSeq = afterSeq, limit = 200), timeoutMs = 20_000)
            } catch (e: RequestFailed) {
                if (e.code != RequestFailed.UNSURE && e.code != RequestFailed.UNREADABLE) {
                    flow.update { if (it.askedAfter == afterSeq) it.copy(askedAfter = null) else it }
                }
                if (!flow.value.store.loaded) flow.update { it.copy(error = e.message) }
            }
        }
    }

    /**
     * The page of items before the first one held, when the computer has more: asked for when the
     * reader reaches the top. A page for a transcript rewritten meanwhile is dropped. True when a
     * page was asked for: `loadingEarlier` then goes back to false once it's in, dropped or refused.
     */
    fun loadEarlier(key: String): Boolean {
        val flow = open[key] ?: return false
        val now = flow.value
        val before = now.store.pageBefore
        if (!now.store.more || now.loadingEarlier || before == null) return false
        val (hostId, threadId) = split(key) ?: return false
        val conn = connections[hostId] ?: return false
        flow.update { it.copy(loadingEarlier = true) }
        val generation = now.store.generation
        scope.launch {
            try {
                val reply = conn.request(ClientMessage.TranscriptBefore(threadId, before, limit = 200), timeoutMs = 20_000)
                if (reply is ServerMessage.TranscriptPage) flow.update {
                    if (it.store.generation != generation) it.copy(loadingEarlier = false)
                    else it.copy(store = it.store.page(reply.items, reply.more), loadingEarlier = false)
                } else flow.update { it.copy(loadingEarlier = false) }
            } catch (e: RequestFailed) {
                flow.update { it.copy(loadingEarlier = false) }
                // Rewound meanwhile: the next scroll to the top asks afresh.
                if (e.code != "not_found") notice(e.message ?: "Couldn't load earlier messages.")
            }
        }
        return true
    }

    /** How long a page that fills a gap may take. */
    internal var gapTimeoutMs = 20_000L

    /**
     * A page sent whole kept what the reader had loaded, with items missing between it and the
     * page (many came while the phone was away): they're asked for and put in where they stand.
     * [again]: asked once more, after no answer came.
     */
    private fun fillGap(key: String, flow: MutableStateFlow<ThreadUi>, again: Boolean = false) {
        val store = flow.value.store
        val gap = store.gap ?: return
        val (hostId, threadId) = split(key) ?: return
        val conn = connections[hostId] ?: return
        val generation = store.generation
        scope.launch {
            try {
                val pages = gap.bridge { before, limit ->
                    val current = flow.value.store
                    if (current.generation != generation || current.gap != gap) return@launch
                    val reply = conn.request(ClientMessage.TranscriptBefore(threadId, before, limit), timeoutMs = gapTimeoutMs)
                    if (reply !is ServerMessage.TranscriptPage || reply.threadId != threadId) throw RequestFailed("Couldn't read earlier messages.")
                    reply
                }
                flow.update { if (it.store.gap == gap) it.copy(store = it.store.fill(pages, generation)) else it }
                // What was kept is another place along than the computer has it: further back.
                if (flow.value.store.gap.let { it != null && it != gap }) fillGap(key, flow)
            } catch (e: RequestFailed) {
                // No connection: the gap stands, and the next one's transcript asks again.
                if (e.code == RequestFailed.NOT_SENT) return@launch
                // The connection went, or it stands and no answer came: asking again tells which.
                if (e.code == RequestFailed.UNSURE && !again) {
                    fillGap(key, flow, again = true)
                    return@launch
                }
                // Not checked: what was kept stays, unless it would sit across a hole.
                flow.update { ui ->
                    val s = ui.store
                    val g = s.gap
                    if (s.generation != generation || g == null) ui
                    else if (g.missing == 0 && !g.moved) ui.copy(store = s.copy(gap = null))
                    else ui.copy(store = s.copy(items = s.items.dropWhile { it.id != g.before }, gap = null, more = true))
                }
            }
        }
    }

    /**
     * What was typed in a thread's composer and not sent, as its composer holds it; also kept on
     * this phone ([draftStore]), so it's there after Android ended the app.
     */
    private val drafts = java.util.concurrent.ConcurrentHashMap<String, String>(draftStore.all())

    /**
     * Threads whose words were typed under a secret's card: they may be the secret, typed in the
     * wrong place, so they're kept in the composer and not on the phone, till the box is emptied.
     */
    private val offDisk = java.util.Collections.newSetFromMap(java.util.concurrent.ConcurrentHashMap<String, Boolean>())
    /** Of those, ones emptied by a send that hasn't settled: words that come back stay off the phone too. */
    private val offDiskSending = java.util.Collections.newSetFromMap(java.util.concurrent.ConcurrentHashMap<String, Boolean>())

    /** The threads with a message typed here and not sent, for the list. */
    val unsent = Unsent(draftStore.kept)

    /** What a thread's composer holds besides its words: one per thread while the app runs, as its draft. */
    private val attached = java.util.concurrent.ConcurrentHashMap<String, ComposerAttachments>()
    fun attachments(key: String): ComposerAttachments = attached.getOrPut(key) { ComposerAttachments() }

    /** Questions that came back to a thread with something in its composer, as `/side` typed there: see [ComposerDraft.aside]. */
    val asides = java.util.concurrent.ConcurrentHashMap<String, ComposerDraft>()

    private val _draftResets = kotlinx.coroutines.flow.MutableSharedFlow<String>(extraBufferCapacity = 16)
    /** A thread's draft changed behind its screen (by its key): a composer showing it reads it again. */
    val draftResets: kotlinx.coroutines.flow.SharedFlow<String> = _draftResets
    fun draft(key: String): String = drafts[key].orEmpty()
    /** `secret`: typed while a secret's card is up over the thread. */
    fun keepDraft(key: String, text: String, secret: Boolean = false) {
        // The question that came back was deleted, or went: typed again, it's a new one.
        if (asides[key] != null && SideCommand.question(ComposerDraft.of(text).words) == null) asides.remove(key)
        if (text.isEmpty()) drafts.remove(key) else drafts[key] = text
        if (text.isEmpty()) {
            if (offDisk.remove(key)) offDiskSending.add(key)
        } else if (secret) offDisk.add(key)
        if (key !in offDisk) draftStore.set(key, text)
        held.edited(key)
    }

    private fun forgetDraft(key: String) {
        asides.remove(key)
        drafts.remove(key)
        offDisk.remove(key)
        offDiskSending.remove(key)
        draftStore.clear(key)
        held.drop(key)
    }

    /**
     * Sends a message to a thread: `mode` steer (into the running turn) or queue (after it), null
     * on an idle thread. Null when the computer took it, else its words.
     */
    suspend fun send(
        key: String, text: String, mode: String?, consult: Consult? = null,
        images: List<ImageUpload> = emptyList(), files: List<String> = emptyList(),
    ): String? = sendFor(key, text, mode, consult, images, files)?.let {
        if (it.code == NOT_SENT) it.message else "${it.message} What you typed stays here."
    }

    /** As [send], with the refusal itself (its code says whether a file it names was gone). */
    private suspend fun sendFor(
        key: String, text: String, mode: String?, consult: Consult?, images: List<ImageUpload>, files: List<String>,
    ): RequestFailed? {
        val (hostId, threadId) = split(key) ?: return RequestFailed("That thread isn't here any more.")
        val conn = connections[hostId] ?: return RequestFailed("That computer isn't paired any more.")
        return try {
            // Photos make a message bigger and slower to take.
            carry(hostId, conn, ClientMessage.Send(threadId, text, mode, consult, images, files), if (images.isEmpty() && files.isEmpty()) 60_000 else 120_000)
            null
        } catch (e: RequestFailed) {
            e
        }
    }

    /**
     * Sends a message whose videos and files go up first (feature `uploads`), in the app's own
     * scope, with the thread's composer locked meanwhile: each file that isn't on the thread's
     * computer yet goes a piece at a time, its tile showing how far it got; then the message names
     * them. Once it's gone the composer empties (its words too, if they're still those typed);
     * if it didn't, all stays, and a refusal is said. `done` gets the refusal, or null.
     */
    fun sendWithFiles(
        key: String, text: String, typed: String, mode: String?, consult: Consult?, photos: List<PickedPhoto>, files: List<PickedFile>,
        done: (String?) -> Unit,
    ) {
        val composer = attachments(key)
        composer.uploading = true
        unsent.began(key)
        scope.launch {
            var failed: Pair<String, Boolean>? = "The message didn't go." to false
            try {
                failed = try {
                    val images = withContext(Dispatchers.Default) { photos.mapNotNull { it.upload() } }
                    val ids = upload(key, files) { id, f -> withContext(Dispatchers.Main) { composer.change(id, f) } }
                    sendFor(key, text, mode, consult, images, ids)?.let { (it.message ?: "The computer didn't take that.") to (it.code == "bad_request") }
                } catch (e: RequestFailed) {
                    (e.message ?: "A file didn't go.") to false
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Throwable) {
                    // Out of memory or anything else: said, and the composer is the user's again.
                    "The message didn't go: ${e.message ?: e.javaClass.simpleName}" to false
                }
            } finally {
                // Whatever happened, the composer doesn't stay locked.
                withContext(kotlinx.coroutines.NonCancellable + Dispatchers.Main) {
                    composer.uploading = false
                    val result = failed
                    if (result == null) {
                        asides.remove(key)
                        keepDraft(key, ComposerDraft.of(draft(key)).without(typed).unsent)
                        _draftResets.tryEmit(key)
                        // Photos that came back meanwhile stay.
                        composer.sent(photos, files)
                    } else {
                        // The computer didn't take the message: a file it names may be gone from it, so
                        // they go again next time.
                        if (result.second) files.forEach { f -> composer.change(f.id) { it.copy(sent = null) } }
                        notice(result.first)
                    }
                    unsent.ended(key)
                    done(result?.first)
                }
            }
        }
    }

    /** Sends each of `files` that isn't on `key`'s computer yet, one after another. Their upload ids, in order. */
    internal suspend fun upload(key: String, files: List<PickedFile>, change: suspend (String, (PickedFile) -> PickedFile) -> Unit): List<String> {
        val (hostId, _) = split(key) ?: throw RequestFailed("That thread isn't here any more.")
        return uploadTo(hostId, files, change)
    }

    /** As [upload], to a computer. */
    private suspend fun uploadTo(hostId: String, files: List<PickedFile>, change: suspend (String, (PickedFile) -> PickedFile) -> Unit): List<String> {
        if (files.isEmpty()) return emptyList()
        val conn = connections[hostId] ?: throw RequestFailed("That computer isn't paired any more.")
        // Files are the user's own too: the composers have asked by now, and without a yes nothing goes up.
        if (hostId != DemoHost.ID && hostId != DemoHost.PC && sharing.consent.value?.stands != true) throw RequestFailed(SharingConsent.NOT_SENT, NOT_SENT)
        val ids = mutableListOf<String>()
        for (file in files) {
            val sent = file.sent
            if (sent != null && sent.first == hostId) {
                ids.add(sent.second)
                continue
            }
            change(file.id) { it.copy(progress = 0.0) }
            try {
                val id = uploadOne(conn, file) { fraction -> change(file.id) { it.copy(progress = fraction) } }
                change(file.id) { it.copy(progress = null, sent = hostId to id) }
                ids.add(id)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                change(file.id) { it.copy(progress = null) }
                throw e as? RequestFailed ?: RequestFailed("Couldn't read ${file.name}")
            }
        }
        return ids
    }

    /** One file, a piece at a time: each waits for the computer to have the one before, so a refusal stops it there. */
    private suspend fun uploadOne(conn: HostLink, file: PickedFile, progress: suspend (Double) -> Unit): String {
        val id = java.util.UUID.randomUUID().toString()
        val total = file.file.length()
        Uploads.tooBig(file.name, total)?.let { throw RequestFailed(it) }
        for ((offset, length) in Uploads.pieces(total)) {
            val data = withContext(Dispatchers.IO) { file.piece(offset, length) }
            when (val reply = conn.request(ClientMessage.UploadPart(id, file.name, total, offset, data, from = Uploads.FROM), timeoutMs = 120_000)) {
                is ServerMessage.UploadProgress -> {
                    progress(reply.received.toDouble() / maxOf(1L, reply.total))
                    if (reply.done) return id
                }
                else -> throw RequestFailed("The computer answered something else while ${file.name} was going up")
            }
        }
        throw RequestFailed("The computer didn't say it had all of ${file.name}")
    }

    /** Image `index` of message `itemId` in thread `key`, as the computer sends it, kept while the app runs. */
    suspend fun attachment(key: String, itemId: String, index: Int, maxPx: Int, long: String): android.graphics.Bitmap? {
        val cacheKey = "$key/$itemId/$index@$maxPx/$long"
        pictures.get(cacheKey)?.let { return it }
        val (hostId, threadId) = split(key) ?: return null
        val conn = connections[hostId] ?: return null
        val reply = runCatching { conn.request(ClientMessage.Attachment(threadId, itemId, index, maxPx, long), timeoutMs = 60_000) }.getOrNull()
        val image = (reply as? ServerMessage.AttachmentImage)?.let { withContext(Dispatchers.Default) { Picking.decode(it.data) } } ?: return null
        pictures.put(cacheKey, image)
        return image
    }

    /** Messages' pictures, by thread, item, index and size. */
    // 64 MB of pixels, as on the iPhone; each picture is under 24 MB as decoded (Picking.decode).
    private val pictures = object : android.util.LruCache<String, android.graphics.Bitmap>(64 shl 20) {
        override fun sizeOf(key: String, value: android.graphics.Bitmap) = value.byteCount
    }

    /** [text], which didn't go, waits in the thread's composer again, ahead of anything typed since. */
    fun putBack(key: String, text: String) {
        asides.remove(key)
        keepDraft(key, ComposerDraft.of(draft(key)).restoring(text).unsent)
        _draftResets.tryEmit(key)
    }

    /** [question] was for the thread's side chat and went nowhere: it waits in the thread, as it was typed there. */
    fun putBackAside(key: String, question: String) {
        val here = ComposerDraft.of(draft(key))
        val back = ComposerDraft.of(SideCommand.typed(question))
        val alone = here.words.isBlank() && here.quotes.isEmpty() && attachments(key).run { photos.isEmpty() && files.isEmpty() }
        if (alone) asides.remove(key) else asides[key] = back
        keepDraft(key, here.restoring(back.unsent, between = "\n\n").unsent)
        _draftResets.tryEmit(key)
    }

    /**
     * Sends in the app's own scope, so a message that doesn't go is never lost with its screen: its
     * words and quotes go back in the draft, ahead of anything typed since (as on the iPhone), and
     * the notice says why. `done` gets the refusal, or null.
     */
    fun sendLater(key: String, text: String, mode: String?, consult: Consult? = null, photos: List<PickedPhoto> = emptyList(), done: (String?) -> Unit) {
        unsent.began(key)
        scope.launch {
            val failed = try {
                // Photos as they go: smaller JPEGs, made off the main thread.
                val images = withContext(Dispatchers.Default) { photos.mapNotNull { it.upload() } }
                send(key, text, mode, consult, images)
            } finally {
                unsent.ended(key)
            }
            // On the main thread, in step with the typing it merges with.
            withContext(Dispatchers.Main) {
                val wasOffDisk = offDiskSending.remove(key)
                if (failed != null) {
                    if (wasOffDisk) offDisk.add(key)
                    // Its photos too, ahead of any picked since.
                    attachments(key).photos.addAll(0, photos)
                    putBack(key, text)
                    notice(failed)
                }
                done(failed)
            }
        }
    }

    /**
     * Changes a thread's agent, model, effort, access, plan or fast mode. The row shows it at once; if
     * the computer refuses, it goes back as it was and the notice says why.
     */
    fun setPrefs(key: String, prefs: ClientMessage.SetPrefs) {
        val (hostId, threadId) = split(key) ?: return
        val conn = connections[hostId] ?: return
        val before = row(key)?.thread ?: return
        val agents = _ui.value.agents[hostId].orEmpty()
        val agent = agents.firstOrNull { it.key == (prefs.agent ?: before.agent.key) }
        val model = prefs.model?.let { id -> agent?.models?.firstOrNull { it.id == id } }
        val after = before.copy(
            agent = agent?.let { AgentRef(it.key, it.name, it.logo) } ?: before.agent,
            model = prefs.model ?: before.model,
            model_label = if (prefs.model != null) model?.label?.ifEmpty { null } ?: prefs.model else before.model_label,
            effort = prefs.effort ?: before.effort,
            effort_label = prefs.effort?.let(::effortLabel) ?: before.effort_label,
            access = prefs.access ?: before.access,
            plan = prefs.plan ?: before.plan,
            // A model without it leaves nothing on.
            fast = (prefs.fast ?: before.fast) && (prefs.agent == null && prefs.model == null || hasFast(hostId, agent, prefs.model ?: before.model)),
        )
        patchRow(key) { after }
        scope.launch {
            try {
                conn.request(prefs.copy(threadId = threadId), timeoutMs = 30_000)
            } catch (e: RequestFailed) {
                // Back as it was, unless the computer has sent a newer row since.
                patchRow(key) { if (it == after) before else it }
                notice(e.message ?: "The computer didn't take that.")
            }
        }
    }

    private fun hasFast(hostId: String, agent: AgentOption?, model: String?): Boolean =
        FastMode.has(_ui.value.hosts.firstOrNull { it.hostId == hostId }?.features.orEmpty(), agent, model)

    internal fun patchRow(key: String, change: (ThreadSummary) -> ThreadSummary) = _ui.update { s ->
        s.copy(
            threads = s.threads.map { if (it.key == key) it.copy(thread = change(it.thread)) else it },
            unlisted = s.unlisted[key]?.let { s.unlisted + (key to it.copy(thread = change(it.thread))) } ?: s.unlisted,
        )
    }

    /**
     * The machine Search and Notes read from: [UiState.selected].
     */
    fun mainHost(): String? = _ui.value.selected?.hostId

    /** The one for what only a computer has (Basecamp, plan usage): [UiState.computer]. */
    fun mainComputer(): String? = _ui.value.computer?.hostId

    /** Picks the machine those tabs read from. */
    fun pickMachine(hostId: String) {
        kept.set(PICKED_HOST, hostId)
        _ui.update { it.copy(pickedHost = hostId) }
    }

    /** Asks a computer for something a screen reads itself. Throws [RequestFailed] with its words. */
    suspend fun ask(hostId: String, message: ClientMessage, timeoutMs: Long = 30_000): ServerMessage.Reply {
        val conn = connections[hostId] ?: throw RequestFailed("That computer isn't paired any more.")
        return carry(hostId, conn, message, timeoutMs) as? ServerMessage.Reply
            ?: throw RequestFailed("The computer answered something else. Update Trek on it.", RequestFailed.UNREADABLE)
    }

    /**
     * A request answered with a plain `ack` (a deleted note, say): nothing comes back, only
     * whether it went. Any other answer that isn't an error counts too.
     */
    suspend fun tell(hostId: String, message: ClientMessage, timeoutMs: Long = 30_000) {
        val conn = connections[hostId] ?: throw RequestFailed("That computer isn't paired any more.")
        carry(hostId, conn, message, timeoutMs)
    }

    suspend fun sendToBot(hostId: String, message: dev.trek.mobile.proto.BotSend): String? {
        val conn = connections[hostId] ?: throw RequestFailed("That computer isn't paired any more.")
        val ack = carry(hostId, conn, message, 60_000) as? ServerMessage.Ack
            ?: throw RequestFailed("The computer didn't confirm the message.", RequestFailed.UNSURE)
        return ack.threadId
    }

    private val integrations = java.util.concurrent.ConcurrentHashMap<String, Integrations>()

    /** A computer's Bots and Connections, shared by the pages about them. */
    fun integrations(hostId: String): Integrations = integrations.getOrPut(hostId) {
        Integrations(
            hostId, { message, timeout -> ask(hostId, message, timeout) }, { takesSecrets(hostId) }, scope, { Dispatchers.Main.immediate },
            name = { hostNow(hostId)?.name ?: "Your computer" }, state = { hostNow(hostId)?.state }, serves = { it in hostNow(hostId)?.features.orEmpty() },
        )
    }

    private val pulls = java.util.concurrent.ConcurrentHashMap<String, PullsFeed>()

    /** A computer's pull requests, kept while the app runs. */
    fun pulls(hostId: String): PullsFeed = pulls.getOrPut(hostId) { PullsFeed(scope) { ask(hostId, it, 20_000) } }

    private fun hostNow(hostId: String): HostUi? = _ui.value.hosts.firstOrNull { it.hostId == hostId }

    /** A key typed here may go to this computer: over an encrypted link, or to the demo, on this phone. */
    fun takesSecrets(hostId: String): Boolean =
        hostId == DemoHost.ID || hostId == DemoHost.PC || _ui.value.hosts.firstOrNull { it.hostId == hostId }?.encrypted == true

    // Said over whatever is in front: something done, or (error) something that went wrong.
    private val _closed = Channel<Pair<Screen.Place, String?>>(8, BufferOverflow.DROP_OLDEST)
    /** The pages whose work is done, to close wherever they are by now (`Nav.close`). */
    val closed: Flow<Pair<Screen.Place, String?>> = _closed.receiveAsFlow()

    fun closing(page: Screen.Place, through: String?) { _closed.trySend(page to through) }

    private val _shown = Channel<Shown>(8, BufferOverflow.DROP_OLDEST)
    val shown: Flow<Shown> = _shown.receiveAsFlow()

    fun show(text: String, error: Boolean = false) {
        _shown.trySend(Shown(text, error))
    }

    /** Says how an action on a connection went: to a screen reader always, on screen where the page doesn't already. */
    fun say(outcome: ConnectionOutcome, before: ConnectionsList?, said: String? = null) =
        outcome.said(said, before)?.let { say(it, wait = outcome.signIn != ConnectionOutcome.SignIn.None || outcome.why != null) }

    /** `wait`: a page over the app has just closed, and what's said meanwhile is lost. */
    fun say(it: ConnectionSaid, wait: Boolean) {
        scope.launch {
            if (wait) delay(1_000)
            _shown.trySend(Shown(it.text, it.error, spoken = !it.shown))
        }
    }

    /** A thread found outside the list (a search hit): its row is kept so its screen can open. */
    fun keepRow(hostId: String, thread: ThreadSummary) {
        val row = HostThread(hostId, thread)
        if (_ui.value.threads.none { it.key == row.key }) _ui.update { it.copy(unlisted = it.unlisted + (row.key to row)) }
    }

    /** Who an agent of `hostId`'s sends to: from this phone straight there, or on from a computer. */
    fun recipient(hostId: String, agent: AgentRef?): SharingRecipient =
        if (hostId == PhoneHost.HOST_ID) SharingRecipient.onPhone(agent?.key, agent?.name, agent?.key?.let { phone?.servers?.ofAgent(it) }) else SharingRecipient.of(agent)

    /**
     * Runs `go` once what's about to be sent to `agent` may go: at once, or when the sheet asking
     * says so. The composers ask before they clear, so "Not now" leaves everything as it was.
     */
    fun beforeSharing(hostId: String, agent: AgentRef?, go: () -> Unit) {
        if (hostId == DemoHost.ID || hostId == DemoHost.PC) return go()
        sharing.ask(recipient(hostId, agent), hostNow(hostId)?.name ?: "your computer") { if (it) go() }
    }

    /**
     * Sends something that may carry the user's own words: never before they've been told where those
     * go and said yes. The screens ask first; this holds every other way in.
     */
    private suspend fun carry(hostId: String, conn: HostLink, message: ClientMessage, timeoutMs: Long): ServerMessage {
        val agent = when (val w = message.sharedWith) {
            is SharedWith.Thread -> row("$hostId:${w.threadId}")?.thread?.agent
            is SharedWith.Agent -> _ui.value.agents[hostId].orEmpty().firstOrNull { it.key == w.key }?.let { AgentRef(it.key, it.name, it.logo) } ?: AgentRef(w.key)
            null -> null
        }
        if (message.sharedWith != null && hostId != DemoHost.ID && hostId != DemoHost.PC && !sharing.agreed(recipient(hostId, agent), hostNow(hostId)?.name ?: "your computer")) {
            throw RequestFailed(SharingConsent.NOT_SENT, NOT_SENT)
        }
        return conn.request(message, timeoutMs)
    }

    /** What the agent's own sub-agent started by [callId] in thread [key] has done so far. */
    suspend fun subAgent(key: String, callId: String): dev.trek.mobile.proto.SubAgentView {
        val (hostId, threadId) = split(key) ?: throw RequestFailed("That thread isn't here any more.")
        return ask(hostId, ClientMessage.SubAgent(threadId, callId)).read()
    }

    /** Stops it (`stop`) or sends it [text] (`message`): where it stands after, or the computer's words. */
    suspend fun steerSubAgent(key: String, callId: String, action: String, text: String? = null): dev.trek.mobile.proto.SubAgentView {
        val (hostId, threadId) = split(key) ?: throw RequestFailed("That thread isn't here any more.")
        val conn = connections[hostId] ?: throw RequestFailed("That computer isn't paired any more.")
        val answer = carry(hostId, conn, ClientMessage.SubAgentAction(threadId, callId, action, text), 30_000)
        return (answer as? ServerMessage.Reply
            ?: throw RequestFailed("The computer answered something else. Update Trek on it.", RequestFailed.UNREADABLE)).read()
    }

    // The composer's commands, side chats and a switch waiting for the next message.

    private val _commands = MutableStateFlow<Map<String, List<dev.trek.mobile.proto.CommandInfo>>>(emptyMap())
    /** Each thread's slash commands, by key, as its computer last listed them. */
    val commands: StateFlow<Map<String, List<dev.trek.mobile.proto.CommandInfo>>> = _commands.asStateFlow()

    /** Asks for a thread's slash commands again: the agent's may have changed. A refusal leaves the list as it was. */
    fun loadCommands(key: String) {
        val (hostId, threadId) = split(key) ?: return
        scope.launch {
            try {
                val list = ask(hostId, dev.trek.mobile.proto.ListCommands(threadId)).read<dev.trek.mobile.proto.CommandsReply>().commands
                _commands.update { it + (key to list) }
            } catch (_: RequestFailed) {
            }
        }
    }

    /** Whether the computer that has thread [key] serves [feature]. */
    fun serves(key: String, feature: String): Boolean {
        val hostId = split(key)?.first ?: return false
        return _ui.value.hosts.firstOrNull { it.hostId == hostId }?.features?.contains(feature) == true
    }

    /** The side chat each thread was last found with (qualified keys): its sheet opens on it at once. */
    val sideChats = java.util.concurrent.ConcurrentHashMap<String, String>()

    /** The newest side chat beside [parent]: its key, or null for none yet. Throws [RequestFailed] with the computer's words. */
    suspend fun findSideChat(parent: String): String? = sideChat(parent, null)

    /** Starts a side chat beside [parent] with its first message: its key. */
    suspend fun startSideChat(parent: String, text: String): String? = sideChat(parent, text)

    private suspend fun sideChat(parent: String, text: String?): String? {
        val (hostId, threadId) = split(parent) ?: throw RequestFailed("That thread isn't here any more.")
        val side = ask(hostId, dev.trek.mobile.proto.OpenSideChat(threadId, text)).read<dev.trek.mobile.proto.SideChatReply>().side
        if (side == null) {
            sideChats.remove(parent)
            return null
        }
        // Its row joins the ones no list holds: the sheet's thread reads it from there, and the
        // computer sends it again as it changes.
        val row = HostThread(hostId, side)
        _ui.update { it.copy(unlisted = it.unlisted + (row.key to row)) }
        sideChats[parent] = row.key
        return row.key
    }

    /** "Stay on …": the move waiting for the next message goes, at once here and then on the computer; refused, it waits as before. */
    fun stayOnAgent(key: String) {
        val (hostId, threadId) = split(key) ?: return
        val before = row(key)?.thread ?: return
        val after = before.copy(pending_switch = null)
        patchRow(key) { after }
        scope.launch {
            try {
                tell(hostId, dev.trek.mobile.proto.StayOnAgent(threadId))
            } catch (e: RequestFailed) {
                // Unless the computer has sent a newer row since.
                patchRow(key) { if (it == after) before else it }
                notice(e.message ?: "The computer didn't take that.")
            }
        }
    }

    /** What the next message carries to the agent it moves to. */
    suspend fun switchPreview(key: String): dev.trek.mobile.proto.SwitchPreview {
        val (hostId, threadId) = split(key) ?: throw RequestFailed("That thread isn't here any more.")
        return ask(hostId, dev.trek.mobile.proto.AskSwitchPreview(threadId)).read()
    }

    /** What fills the thread's context window, as its computer estimates it now. */
    suspend fun contextCard(row: HostThread): dev.trek.mobile.proto.ContextCard =
        ask(row.hostId, dev.trek.mobile.proto.AskContextCard(row.thread.id)).read()

    /** Stops the thread's running turn. Null when the computer took it, else its words. */
    suspend fun interrupt(key: String): String? {
        val (hostId, threadId) = split(key) ?: return "That thread isn't here any more."
        val conn = connections[hostId] ?: return "That computer isn't paired any more."
        return try {
            conn.request(ClientMessage.Interrupt(threadId), timeoutMs = 60_000)
            null
        } catch (e: RequestFailed) {
            e.message
        }
    }

    /**
     * Starts a thread in the app's own scope, with what the new-thread sheet holds besides its
     * words ([attachments] of [NEW_THREAD_DRAFT]): videos and files go up first. Once the computer
     * has it, what was typed and attached goes, even if the sheet went meanwhile (so it can't be
     * started twice). How it goes is in [starting], under the id this gives back.
     */
    fun startThread(
        hostId: String, projectId: String, agent: String, model: String?, typed: String, worktree: Boolean, study: StudyKind? = null,
        effort: String? = null, access: Access? = null, plan: Boolean = false,
        /** Sent only where the model has it. */
        fast: Boolean = false,
    ): Long {
        val quick = fast && hasFast(hostId, _ui.value.agents[hostId]?.firstOrNull { it.key == agent }, model)
        val id = java.util.UUID.randomUUID().mostSignificantBits
        val held = attachments(NEW_THREAD_DRAFT)
        val photos = held.photos.toList()
        val files = held.files.toList()
        val words = typed.ifEmpty { Uploads.caption(photos.size, files.count { it.video }, files.count { !it.video }) }
        if (files.isNotEmpty()) held.uploading = true
        _starting.value = Starting(id, typed)
        scope.launch {
            var result = Result.failure<String>(RequestFailed("Couldn't start the thread."))
            try {
                result = try {
                    val images = withContext(Dispatchers.Default) { photos.mapNotNull { it.upload() } }
                    val ids = uploadTo(hostId, files) { file, f -> withContext(Dispatchers.Main) { held.change(file, f) } }
                    newThread(hostId, ClientMessage.NewThread(projectId, agent, model, words, worktree, study?.key, effort, access?.wire, plan, images, ids, quick))
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Throwable) {
                    // A file that didn't go, or no memory for a photo: said, and the sheet is the user's again.
                    Result.failure(e)
                }
            } finally {
                withContext(kotlinx.coroutines.NonCancellable + Dispatchers.Main) {
                    held.uploading = false
                    result.onSuccess {
                        if (draft(NEW_THREAD_DRAFT).trim() == typed) {
                            keepDraft(NEW_THREAD_DRAFT, "")
                            _draftResets.tryEmit(NEW_THREAD_DRAFT)
                        }
                        held.sent(photos, files)
                    }.onFailure { e ->
                        // It didn't take the message: a file it names may be gone from it, so they go again.
                        if ((e as? RequestFailed)?.code == "bad_request") files.forEach { f -> held.change(f.id) { it.copy(sent = null) } }
                        notice(e.message ?: "Couldn't start the thread.")
                    }
                    _starting.update { if (it?.id == id) it.copy(result = result) else it }
                }
            }
        }
        return id
    }

    /** Asks a computer to start a thread: its key, or the computer's words. */
    internal suspend fun newThread(hostId: String, ask: ClientMessage.NewThread): Result<String> {
        val conn = connections[hostId] ?: return Result.failure(RequestFailed("That computer isn't paired any more."))
        return try {
            val id = (carry(hostId, conn, ask, 180_000) as? ServerMessage.Ack)?.threadId
                ?: return Result.failure(RequestFailed("The computer started it but didn't say where. Look for it in the list."))
            Result.success("$hostId:$id")
        } catch (e: RequestFailed) {
            Result.failure(e)
        }
    }

    /**
     * Answers an approval, question or plan. Null when the computer took it, else its words. The
     * card stays until the computer says the request is resolved: Trek never answers by itself.
     */
    suspend fun answer(key: String, requestId: String, response: AnswerResponse): String? {
        val (hostId, threadId) = split(key) ?: return "That thread isn't here any more."
        val conn = connections[hostId] ?: return "That computer isn't paired any more."
        return try {
            carry(hostId, conn, ClientMessage.Answer(threadId, requestId, response), 60_000)
            null
        } catch (e: RequestFailed) {
            if (e.code == "conflict") "It was already answered." else e.message
        }
    }

    /**
     * Answers in the app's own scope, so a refusal still shows when the screen has gone meanwhile.
     * `done` gets the refusal, or null.
     */
    fun answerLater(key: String, requestId: String, response: AnswerResponse, done: (String?) -> Unit) {
        scope.launch {
            val refused = answer(key, requestId, response)
            refused?.let(::notice)
            done(refused)
        }
    }

    /**
     * What a server asked, picked or filled in (`answer` null closes the card, and nothing is
     * done). It goes now or not at all. `done` gets the refusal, or null.
     */
    fun answerServer(key: String, ask: ServerAsk, given: Map<String, ServerValue>?, done: (String?) -> Unit) {
        scope.launch {
            val refused = answer(key, ask.request_id, AnswerResponse.Server(given?.let(ask.form::answer)))
            withContext(Dispatchers.Main) { done(refused) }
        }
    }

    /**
     * A secret, or none to decline. It goes now or not at all: what couldn't go stays in the
     * card's field, and nothing waits to be sent later. `done` gets the refusal, or null.
     */
    fun answerSecret(key: String, ask: SecretAsk, value: String?, done: (String?) -> Unit) {
        scope.launch {
            val hostId = split(key)?.first
            if (value != null && (hostId == null || !takesSecrets(hostId))) {
                return@launch withContext(Dispatchers.Main) { done("The link isn't encrypted, so a secret can't go over it. Pair again to encrypt it.") }
            }
            val refused = answer(key, ask.request_id, AnswerResponse.Secret(value))
            withContext(Dispatchers.Main) { done(refused) }
        }
    }

    /** "Add rule and allow": `done(true)` once the request is allowed and the rule kept. */
    fun alwaysAllow(key: String, requestId: String, pattern: String, done: (Boolean) -> Unit) {
        scope.launch {
            val ok = run {
                val (hostId, threadId) = split(key) ?: return@run false
                val conn = connections[hostId] ?: return@run false
                try {
                    conn.request(ClientMessage.AlwaysAllow(threadId, requestId, pattern), timeoutMs = 60_000)
                    true
                } catch (e: RequestFailed) {
                    show(e.message ?: "The rule wasn't added.", error = true)
                    false
                }
            }
            if (ok) show("Rule added. It runs without asking from now on.")
            withContext(Dispatchers.Main) { done(ok) }
        }
    }

    /**
     * Presses one of a card's buttons on the computer, in the app's own scope. The card's next
     * update shows how it goes; a refusal shows as a notice. `done` gets the refusal, or null.
     */
    fun cardAction(key: String, cardKey: String, action: CardAction, done: (String?) -> Unit = {}) {
        scope.launch {
            val refused = run {
                val (hostId, threadId) = split(key) ?: return@run "That thread isn't here any more."
                val conn = connections[hostId] ?: return@run "That computer isn't paired any more."
                try {
                    conn.request(ClientMessage.CardActionRequest(threadId, cardKey, action), timeoutMs = 60_000)
                    null
                } catch (e: RequestFailed) {
                    CardWords.refusal(e.message)
                }
            }
            refused?.let(::notice)
            done(refused)
        }
    }

    fun notice(text: String, isError: Boolean = true) {
        _notices.trySend(Toast(text, isError))
    }

    /** Each computer's Basecamp, as last told. */
    val basecamps = Basecamps({ id, range -> ask(id, ClientMessage.Basecamp(range)).read() }, ::inBackground, ::notice)

    /** Each computer's plan usage, as last told. */
    val usages = Usages(
        { id -> ask(id, ClientMessage.Usage).read() },
        { id, credit -> (connections[id] ?: throw RequestFailed("That computer isn't paired any more.")).request(HomeMessage.UseReset(credit), timeoutMs = 60_000) },
        ::inBackground, ::notice,
    )

    /** Each computer's notes. */
    val notes = Notes(
        { id, m -> ask(id, m) }, { id, m -> tell(id, m) },
        { id -> _ui.value.hosts.firstOrNull { it.hostId == id }?.name ?: "your computer" },
        reached = { id -> _ui.first { s -> s.hosts.none { it.hostId == id } || s.hosts.any { it.hostId == id && it.connected } }.hosts.any { it.hostId == id } },
        isConnected = { id -> _ui.value.hosts.any { it.hostId == id && it.connected } },
        lost = { id -> _ui.first { s -> s.hosts.none { it.hostId == id && it.connected } } },
        later = ::inBackground, notice = ::notice,
    )

    /** The clones asked for here, one a computer. */
    val clones = Clones(
        { id, m -> (connections[id] ?: throw RequestFailed("That computer isn't paired any more.")).request(m, timeoutMs = CloneRun.WAIT_MS) },
        { id -> hostNow(id)?.name ?: "Your computer" }, ::inBackground, ::show,
    )

    /** What the thread list's rows can do. */
    val actions = ThreadActions(this)

    /** Runs `work` off the main thread, in the app's own scope: what the stores read, write and wait for. */
    internal fun inBackground(work: suspend () -> Unit) {
        scope.launch { work() }
    }

    /**
     * Undo, retry, rewind or fork, in the app's own scope; a refusal is a notice. `done` gets, once
     * the computer has done it, the message taken back (for the composer) and, for a fork, the new
     * thread's key, with the message forked from waiting in its draft.
     */
    fun turnAction(
        key: String, itemId: String, action: String, model: String? = null, restoreFiles: Boolean = true,
        done: (text: String?, forked: String?) -> Unit = { _, _ -> },
    ) {
        val (hostId, threadId) = split(key) ?: return
        scope.launch {
            val reply = try {
                val conn = connections[hostId] ?: throw RequestFailed("That computer isn't paired any more.")
                carry(hostId, conn, ClientMessage.TurnAction(threadId, itemId, action, model, restoreFiles), 60_000)
            } catch (e: RequestFailed) {
                notice(e.message ?: "The computer didn't take that.")
                return@launch
            }
            val ack = reply as? ServerMessage.Ack
            withContext(Dispatchers.Main) {
                if (action == "fork") {
                    val forked = ack?.threadId?.let { "$hostId:$it" }
                    if (forked == null) notice("Forked") else ack?.text?.let { keepDraft(forked, it) }
                    done(null, forked)
                } else {
                    done(ack?.text, null)
                }
            }
        }
    }

    /** What the confirmation before an undo, retry or rewind lists. Throws [RequestFailed] with the computer's words. */
    suspend fun turnPreview(key: String, itemId: String, action: String): dev.trek.mobile.proto.TurnPreview {
        val (hostId, threadId) = split(key) ?: throw RequestFailed("That thread isn't here any more.")
        return ask(hostId, ClientMessage.TurnPreview(threadId, itemId, action)).read()
    }

    /**
     * Drop a queued follow-up (`edit` null; its words come back to [taken], for the composer) or
     * change it. A refusal is a notice.
     */
    fun queueAction(key: String, index: Int, q: dev.trek.mobile.proto.Queued, edit: String? = null, taken: (String) -> Unit = {}) {
        val (hostId, threadId) = split(key) ?: return
        val message = ClientMessage.QueueAction(threadId, index, q.reset, q.text, if (edit != null) "edit" else "remove", edit)
        scope.launch {
            try {
                val conn = connections[hostId] ?: throw RequestFailed("That computer isn't paired any more.")
                val ack = carry(hostId, conn, message, 30_000) as? ServerMessage.Ack
                withContext(Dispatchers.Main) {
                    val text = ack?.text
                    if (text != null) taken(text) else if (edit != null) notice("Changed")
                }
            } catch (e: RequestFailed) {
                notice(e.message ?: "The computer didn't take that.")
            }
        }
    }

    /** Send a queued message now, rather than when its turn comes. */
    fun queueSend(key: String, index: Int, q: dev.trek.mobile.proto.Queued) =
        fire(key) { ClientMessage.QueueAction(it, index, false, q.text, "send") }

    fun readNow(key: String, message: dev.trek.mobile.proto.Steer) = fire(key, message::readNow)

    /** Stop a background task its agent can stop. */
    fun stopBackground(key: String, taskId: String) = fire(key) { ClientMessage.StopBackground(it, taskId) }

    /** The end of a background task's output; null when it couldn't be read. */
    suspend fun backgroundOutput(key: String, taskId: String): dev.trek.mobile.proto.BackgroundOutput? {
        val (hostId, threadId) = split(key) ?: return null
        return try {
            ask(hostId, ClientMessage.BackgroundOutput(threadId, taskId)).read()
        } catch (e: RequestFailed) {
            null
        }
    }

    /** A request whose answer is only whether it went: a refusal is a notice. */
    private fun fire(key: String, message: (threadId: String) -> ClientMessage) {
        val (hostId, threadId) = split(key) ?: return
        scope.launch {
            try {
                val conn = connections[hostId] ?: throw RequestFailed("That computer isn't paired any more.")
                carry(hostId, conn, message(threadId), 30_000)
            } catch (e: RequestFailed) {
                notice(e.message ?: "The computer didn't take that.")
            }
        }
    }

    private fun split(key: String): Pair<String, String>? {
        val i = key.indexOf(':')
        return if (i > 0) key.substring(0, i) to key.substring(i + 1) else null
    }

    /**
     * After a reconnect, every open thread of that computer picks up where it was. Where the last
     * ask for what's newer from there was never answered, its last page is asked for: a computer
     * can have more to say than gets through in one message, and the connection ends. What's here
     * stays on the screen, with the reader's place (`ThreadStore.transcript`).
     */
    private fun resubscribe(hostId: String) {
        for ((key, flow) in open) {
            if (!key.startsWith("$hostId:")) continue
            val now = flow.value
            val seq = now.store.seq.takeIf { now.store.loaded && now.askedAfter != it }
            subscribe(key, flow, seq)
        }
    }

    /** The paired computers "Match your Mac" can follow. */
    fun lookComputers(ui: UiState = _ui.value): List<LookComputer> = ui.computers.map { LookComputer(it.hostId, it.name, it.lookHeard, it.look) }

    /** The computer "Match your Mac" follows; null forgets the pick. */
    fun followLookOf(hostId: String?) {
        looks.set(AppearanceKey.LOOK_HOST, hostId)
        looks.follow(lookComputers().followedLook(hostId))
    }

    init {
        scope.launch {
            // Not before the pairings are read: with none to follow the kept look would be judged on nothing.
            _ui.map { s -> if (s.loaded || s.demo) lookComputers(s) else null }.distinctUntilChanged()
                .collect { all -> all?.let { looks.follow(it.followedLook(looks.appearance.value.lookHost)) } }
        }
    }

    fun start() {
        val pairings = store.all()
        _ui.update { s -> s.copy(hosts = pairings.map { it.toUi(ConnectionState.Stopped) }, loaded = true) }
        for (p in pairings) connect(p)
        if (pairings.isEmpty() && demoFlag.on) return startDemo()
        demoFlag.on = false
        attachPhone()
    }

    fun connection(hostId: String): HostLink? = connections[hostId]

    private val waking = Waking(
        scope, { _ui.value.hosts }, ::setHost, store::all,
        ask = { id, message, timeout -> (connections[id] ?: throw RequestFailed("That computer isn't paired any more.")).request(message, timeout) },
        rouse = { id, long -> connections[id]?.rouse(long) },
        rest = { connections[it]?.rest() },
        lookOnce = { connections[it]?.wake() },
        woken = { held.waking(it) },
        notWoken = { id, why -> held.failed(id, why) },
        // Found gone as the app came back to the front, it may have gone long before.
        watched = { active && System.currentTimeMillis() - frontSince > 10_000 },
    )

    /** Messages whose computer didn't answer, and what became of them. */
    val held: HeldSends = HeldSends(
        scope, ::hostNow,
        box = { key -> attachments(key).let { a -> HeldSend.Box(draft(key).trim(), a.photos.map { it.id } + a.files.map { it.id }) } },
        // Nor while a secret is asked for there: the words may be the secret, typed in the wrong place.
        open = { key -> open.containsKey(key) && row(key)?.thread?.let { it.secret == null } == true && !attachments(key).uploading },
        main = { work -> later { work() } },
    )

    /** "Wake": the computers that can wake it are asked to, and it's looked for until it answers. */
    fun wake(hostId: String) = waking.wake(hostId)

    /** "Try now" on a computer's banner: it's looked for at once. */
    fun tryNow(hostId: String) {
        waking.tryingAgain(hostId)
        if (hostNow(hostId)?.sleeps == true) waking.ask(hostId, trying = true) else connections[hostId]?.wake()
    }

    /** What Search was last told, and by which computer: it's there again after a thread, or a turn of the phone. */
    val searched = MutableStateFlow<Pair<String, SearchReply>?>(null)

    // The demo

    /**
     * Shows the demo: a pretend computer with invented threads, as on the iPhone. It stays on
     * across launches until a computer is paired or the user leaves it. For pictures and tests it
     * can be quiet or empty, or have a Windows computer beside it.
     */
    fun startDemo(stage: DemoStage = DemoStage.BUSY, second: Boolean = false) {
        if (connections.containsKey(DemoHost.ID)) return
        demoFlag.on = true
        // The demo's own threads and nothing else, as on the iPhone.
        forget(PhoneHost.HOST_ID)
        _ui.update { it.copy(demo = true) }
        attachDemo(DemoHost.ID, DemoHost.NAME, "macos", stage)
        if (second) attachDemo(DemoHost.PC, DemoHost.PC_NAME, "windows", stage)
    }

    /** For pictures and tests: how the demo's connection stands, once it has come up. */
    internal fun setDemoState(state: ConnectionState) = setHost(DemoHost.ID) { it.copy(state = state) }

    private fun attachDemo(hostId: String, name: String, platform: String, stage: DemoStage) =
        attach(HostUi(hostId, name, ConnectionState.Searching("Connecting…"), Transport.Plain, DemoHost.ADDRESS, platform = platform)) { DemoHost(scope, it, hostId, name, stage) }

    /** This phone's own machine: always there outside the demo, once the app has its models. */
    private fun attachPhone() {
        val models = phone ?: return
        if (connections.containsKey(PhoneHost.HOST_ID)) return
        attach(HostUi(PhoneHost.HOST_ID, ThisDevice.NAME, ConnectionState.Connected(PhoneHost.HOST_ID), Transport.Plain, PhoneHost.HOST_ID)) { listener ->
            PhoneHost(models.threads, scope, listener, object : PhoneAnswers {
                override fun agents() = models.available()
                override fun provider(agent: String) = models.provider(agent)
                override fun pinned(agent: String) = models.pinned(agent)
                override fun signedOut(agent: String) = models.signedOut(agent)
                override fun out() = models.out()
                override fun ranOut(agent: String, until: Long?) = models.ranOut(agent, until)
                override fun answered(agent: String) = models.answered(agent)
                override fun used(agent: String, tokens: Int) = models.used(agent, tokens)
                override fun recipient(agent: String): String = recipient(PhoneHost.HOST_ID, AgentRef(agent)).id
                override fun mayShare(agent: String): Boolean = sharing.allows(recipient(PhoneHost.HOST_ID, AgentRef(agent)))
                override suspend fun run(call: PhoneToolCall, limit: Int) = models.tools.run(call, limit)
                override suspend fun refreshLists() = models.refreshLists()
                override val changes = models.version
            }, appVersion)
        }
    }

    /** A machine that lives in the app: the demo's, or this phone. */
    private fun attach(host: HostUi, make: (TrekConnection.Listener) -> HostLink) {
        val hostId = host.hostId
        lateinit var link: HostLink
        fun current() = connections[hostId] === link
        link = make(object : TrekConnection.Listener {
            override fun onState(state: ConnectionState) {
                if (current()) setHost(hostId) { it.copy(state = state) }
            }
            override fun onWelcome(host: HostInfo, address: String, routes: List<String>, features: List<String>) {
                if (!current()) return
                setHost(hostId) { it.copy(name = host.name, address = address, version = host.version, features = features) }
                resubscribe(hostId)
                if (hostId != PhoneHost.HOST_ID) {
                    loadSettings(hostId)
                    loadPlatform(hostId)
                }
            }
            override fun onMessage(message: ServerMessage) {
                if (current()) received(hostId, message)
            }
        })
        connections[hostId] = link
        _ui.update { s -> s.copy(hosts = s.hosts.filter { it.hostId != hostId } + host) }
        link.start()
    }

    /** Leaves the demo: its computer and threads go. */
    fun endDemo() {
        demoFlag.on = false
        if (connections[DemoHost.ID] == null && !_ui.value.demo) return
        forget(DemoHost.ID)
        forget(DemoHost.PC)
        _ui.update { it.copy(demo = false, phoneUpdate = null) }
        attachPhone()
    }

    // Updating this app from a computer

    /** A newer Trek than this app, whether or not the user put it off. */
    fun appUpdate(s: UiState = _ui.value): AppUpdate.Available? = AppUpdate.available(s.hosts, appVersion)

    /** The offer to show above the threads: one not put off, or any while an update runs. */
    fun offeredUpdate(s: UiState = _ui.value): AppUpdate.Available? = appUpdate(s)?.takeIf { s.phoneUpdate != null || s.updateLater?.hides(it.version) != true }

    /** "Later": out of sight for this version until the next launch or a day. */
    fun later(update: AppUpdate.Available) = _ui.update { it.copy(updateLater = AppUpdate.Dismissal(update.version, System.currentTimeMillis()), phoneUpdate = null) }

    /** Done with a finished or failed update's card. */
    fun closeUpdate() = _ui.update { it.copy(phoneUpdate = null) }

    /** "Update now": the computer builds the app and installs it on this phone. */
    fun updatePhone(update: AppUpdate.Available) {
        val host = _ui.value.hosts.firstOrNull { it.hostId == update.hostId } ?: return
        if (!AppUpdate.offers(host) || AppUpdate.FEATURE !in host.features) return
        val link = connections[update.hostId] ?: return
        _ui.update { it.copy(phoneUpdate = PhoneUpdate(PhoneUpdate.State.ASKING, update.version)) }
        later {
            try {
                link.request(UpdatePhone(update.version))
                // Started: the pushes say how it goes, unless one already has.
                _ui.update { if (it.phoneUpdate?.state == PhoneUpdate.State.ASKING) it.copy(phoneUpdate = PhoneUpdate(PhoneUpdate.State.BUILDING, update.version)) else it }
            } catch (e: RequestFailed) {
                _ui.update { it.copy(phoneUpdate = PhoneUpdate(PhoneUpdate.State.FAILED, update.version, e.message)) }
            }
        }
    }

    /** Back in front or the network changed: every connection checks itself. */
    fun wake() {
        connections.values.forEach { it.wake() }
    }

    private fun connect(p: Pairing) {
        connections.remove(p.hostId)?.stop()
        // The one that asked is gone: a clone's answer has nobody to come to.
        clones.forget(p.hostId)
        val hostId = p.hostId
        lateinit var conn: TrekConnection
        // A connection that was replaced or unpaired may still deliver what it had queued: drop that.
        fun current() = connections[hostId] === conn
        conn = TrekConnection(
            base = http,
            parent = scope,
            auth = TrekConnection.Auth.Hello(store.deviceId, p.token),
            transport = p.transport,
            candidates = { store.all().firstOrNull { it.hostId == hostId }?.candidates ?: emptyList() },
            appVersion = appVersion,
            name = { _ui.value.hosts.firstOrNull { it.hostId == hostId }?.name ?: p.name },
            // Once the packet is on its way, waking it dials by itself.
            mayLook = { hostNow(hostId)?.waking == null },
            listener = object : TrekConnection.Listener {
                override fun onState(state: ConnectionState) {
                    if (!current()) return
                    val was = _ui.value.hosts.firstOrNull { it.hostId == hostId }?.state ?: return
                    setHost(hostId) { it.copy(state = state) }
                    waking.moved(hostId, was, state)
                    held.moved(hostId, was, state)
                    askWhetherAwake(hostId, Asleep.settledMs)
                }
                override fun onWelcome(host: HostInfo, address: String, routes: List<String>, features: List<String>) {
                    if (!current()) return
                    // Remembering the address that answered is a nicety: a failed write mustn't stop the connection.
                    runCatching { store.update(hostId) { it.answeredAt(address, dialable(routes, it.transport)).copy(name = host.name) } }
                    setHost(hostId) { it.copy(name = host.name, address = address, version = host.version, features = features) }
                    resubscribe(hostId)
                    loadSettings(hostId)
                    loadPlatform(hostId)
                }
                override fun onMessage(message: ServerMessage) {
                    if (!current()) return
                    waking.heard(hostId, message)
                    received(hostId, message)
                    if (message is ServerMessage.Snapshot) held.listed(hostId)
                }
            },
        )
        connections[hostId] = conn
        conn.start()
    }

    /** The computer's settings a phone needs to know: for now, whether it may allow for a session. */
    private fun loadSettings(hostId: String) {
        val conn = connections[hostId] ?: return
        scope.launch {
            val reply = runCatching { conn.request(ClientMessage.Settings, 20_000) }.getOrNull()
            if (reply is ServerMessage.Settings && connections[hostId] === conn) heard(hostId, reply)
        }
    }

    private fun heard(hostId: String, s: ServerMessage.Settings) = setHost(hostId) {
        it.copy(
            sessionApprovals = s.sessionApprovals,
            defaultAgent = s.defaultAgent,
            defaultModel = s.defaultModel?.ifEmpty { null },
            defaultEffort = s.defaultEffort?.ifEmpty { null },
            followUp = s.followUp,
            phoneRules = s.phoneRules ?: s.all?.phone_rules,
            settings = s.all,
        )
    }

    private suspend fun settings(hostId: String, message: ClientMessage) {
        val conn = connections[hostId] ?: throw RequestFailed("That computer isn't paired any more.")
        val reply = conn.request(message, 20_000) as? ServerMessage.Settings
        if (reply?.all == null) throw RequestFailed("The computer answered something else. Update Trek on it.", RequestFailed.UNREADABLE)
        if (connections[hostId] === conn) heard(hostId, reply)
    }

    /** Asks for a computer's settings, for the page about them. Throws [RequestFailed] with its words. */
    suspend fun askSettings(hostId: String) = settings(hostId, ClientMessage.Settings)

    /** Changes a computer's settings: shown at once, then as it answers, or put back, saying why, when it refuses. */
    fun changeSettings(hostId: String, change: SettingsChange, done: () -> Unit = {}, refused: () -> Unit = {}) = later {
        val before = _ui.value.hosts.firstOrNull { it.hostId == hostId }?.settings
        setHost(hostId) { h -> h.copy(settings = h.settings?.let(change::appliedTo)) }
        try {
            settings(hostId, SetSettings(change))
            done()
        } catch (e: RequestFailed) {
            show(e.message.orEmpty(), error = true)
            // It may have gone through: ask, rather than show the old one as if it hadn't.
            if (e.code == RequestFailed.UNSURE) loadSettings(hostId)
            else {
                setHost(hostId) { it.copy(settings = before) }
                refused()
            }
        }
    }

    /** What the computer is: its threads are marked with it when several are paired. */
    private fun loadPlatform(hostId: String) {
        val conn = connections[hostId] ?: return
        if (_ui.value.hosts.firstOrNull { it.hostId == hostId }?.features?.contains(Feature.MACHINES) != true) return
        scope.launch {
            val reply = runCatching { conn.request(HomeMessage.MachineInfo, 20_000) }.getOrNull() as? ServerMessage.Reply ?: return@launch
            val platform = runCatching { reply.read<MachineInfoReply>().platform }.getOrNull()?.ifEmpty { null } ?: return@launch
            if (connections[hostId] !== conn) return@launch
            setHost(hostId) { it.copy(platform = platform) }
            // Kept with the pairing: its mark holds while it's away. A failed write only loses that.
            runCatching { if (store.all().any { it.hostId == hostId && it.platform != platform }) store.update(hostId) { it.copy(platform = platform) } }
        }
    }

    /** Runs `work` on the main thread in the app's own scope: it goes on when the page that began it has gone. */
    fun later(work: suspend () -> Unit) {
        scope.launch(Dispatchers.Main.immediate) { work() }
    }

    private fun setHost(hostId: String, change: (HostUi) -> HostUi) {
        _ui.update { s -> s.copy(hosts = s.hosts.map { if (it.hostId == hostId) change(it) else it }) }
    }

    /** Kept with the pairing: asleep, the computer can't say it. A failed write only loses that. */
    private fun keepPower(hostId: String, power: HostPower?) {
        runCatching { if (store.all().any { it.hostId == hostId && it.power != power }) store.update(hostId) { it.copy(power = power) } }
    }

    /**
     * Whether a computer that said it was going to sleep is awake: it is once its connection has
     * held for [wait] and it then still answers. A drop or another return in between ends this.
     */
    private fun askWhetherAwake(hostId: String, wait: Long) {
        fun host() = _ui.value.hosts.firstOrNull { it.hostId == hostId }
        val state = host()?.takeIf { it.sleptAt != null && it.connected }?.state ?: return
        scope.launch {
            delay(wait)
            if (host()?.state !== state) return@launch
            connections[hostId]?.wake()
            delay(Asleep.answersMs)
            if (host()?.state === state) setHost(hostId) { it.copy(sleptAt = null) }
        }
    }

    private fun received(hostId: String, m: ServerMessage) {
        if (m is ServerMessage.Snapshot) keepPower(hostId, m.power)
        when (m) {
            // Its connection was told too (`Waking.heard`).
            ServerMessage.Awake -> Unit
            is ServerMessage.GoingToSleep -> {
                keepPower(hostId, m.power)
                setHost(hostId) { it.hears(m.power).saysItSleeps(System.currentTimeMillis()) }
                askWhetherAwake(hostId, Asleep.stillHereMs)
            }
            is ServerMessage.Snapshot -> _ui.update { s ->
                s.copy(
                    hosts = s.hosts.map { if (it.hostId == hostId) it.copy(look = m.look, lookHeard = true, release = m.release).hears(m.power) else it },
                    threads = s.threads.filter { it.hostId != hostId } + rows(hostId, m.threads),
                    projects = s.projects + (hostId to m.projects),
                    agents = s.agents + (hostId to m.agents),
                    fullAccess = if (m.fullAccess) s.fullAccess + hostId else s.fullAccess - hostId,
                    unlisted = s.unlisted.filterKeys { !it.startsWith("$hostId:") } +
                        m.unlisted.map { HostThread(hostId, it.tidied()) }.associateBy { it.key },
                )
            }
            is ServerMessage.Thread -> {
                val row = HostThread(hostId, m.thread.tidied())
                val before = _ui.value.threads.firstOrNull { it.key == row.key }?.thread
                _ui.update { s ->
                    val i = s.threads.indexOfFirst { it.key == row.key }
                    s.copy(threads = if (i >= 0) s.threads.toMutableList().also { it[i] = row } else s.threads + row)
                }
                val turnEnded = before?.runState == RunState.WORKING && m.thread.runState != RunState.WORKING
                if (m.thread.unseen || turnEnded) noteSeen(row.key)
            }
            is ServerMessage.ThreadRemoved -> {
                _ui.update { s -> s.copy(threads = s.threads.filterNot { it.hostId == hostId && it.thread.id == m.threadId }) }
                // Nothing can be sent to it any more: what was typed for it goes with it.
                forgetDraft("$hostId:${m.threadId}")
            }
            // A row the list leaves out (a sub-agent's, a thread opened from elsewhere): kept apart.
            is ServerMessage.Unlisted -> _ui.update { s ->
                val row = HostThread(hostId, m.thread.tidied())
                s.copy(unlisted = s.unlisted + (row.key to row))
            }
            is ServerMessage.ItemUpdate -> {
                val key = "$hostId:${m.threadId}"
                open[key]?.update { it.copy(store = it.store.upsert(m.item)) }
                // Outside a running turn, an item is news the computer may count as unread.
                if (row(key)?.thread?.runState != RunState.WORKING) noteSeen(key)
            }
            // Rewound, or this phone fell behind: subscribe afresh, whole.
            is ServerMessage.TranscriptReset -> open["$hostId:${m.threadId}"]?.let { subscribe("$hostId:${m.threadId}", it, afterSeq = null) }
            // What a list goes on with by itself; one that answers a question went to whoever asked.
            is ServerMessage.Reply -> if (m.re == null) pulls[hostId]?.heard(m)
            is ServerMessage.CloneProgress -> clones.progress(hostId, m.folder, m.line)
            // Only from one that can install this app: another may be updating someone's iPhone.
            is ServerMessage.PhoneUpdated -> if (m.update.state != PhoneUpdate.State.UNKNOWN && _ui.value.hosts.any { it.hostId == hostId && AppUpdate.offers(it) }) {
                _ui.update { it.copy(phoneUpdate = m.update) }
            }
            // A `subscribe` reply, in the order it came.
            is ServerMessage.Transcript -> open["$hostId:${m.threadId}"]?.let { flow ->
                flow.update { it.copy(store = it.store.transcript(m.reset, m.items, m.seq, m.more), error = null, askedAfter = null) }
                fillGap("$hostId:${m.threadId}", flow)
            }
            else -> Unit
        }
        messageListeners.toList().forEach { it(hostId, m) }
    }

    // Pairing

    /** A link scanned or opened: show the confirmation. Nothing is sent yet. */
    fun offer(link: PairingLink) {
        if (link.fingerprint == null && !Address.isLocal(link.address)) {
            _ui.update { it.copy(pairing = PairingUi.Failed(PLAIN_FAR)) }
            return
        }
        _ui.update { it.copy(pairing = PairingUi.Confirm(link)) }
    }

    /**
     * Typed pairing: `host:port`, the code, and the short fingerprint the computer shows beside it
     * (empty only for a computer that doesn't serve TLS, which the confirmation warns about).
     * Returns what's wrong, or null when the confirmation is up.
     */
    fun offerTyped(address: String, code: String, fingerprint: String): String? {
        val a = address.trim()
        if (a.isEmpty() || !a.contains(':')) return "Enter the address with its port, as the computer shows it: 192.168.1.20:7420."
        val c = code.trim().uppercase()
        if (c.isEmpty()) return "Enter the pairing code."
        val fp = fingerprint.trim()
        val prefix = if (fp.isEmpty()) null else Fingerprint.typedPrefix(fp) ?: return "The fingerprint is 16 letters and digits, like ABCD-1234-EF56-7890."
        if (prefix == null && !Address.isLocal(a)) return PLAIN_FAR
        _ui.update { it.copy(pairing = PairingUi.Confirm(PairingLink(address = a, code = c, fingerprint = null), typedPin = prefix)) }
        return null
    }

    fun cancelPairing() {
        pairingConnection?.stop()
        pairingConnection = null
        _ui.update { it.copy(pairing = null) }
    }

    /** The user confirmed (and, for plain `ws://`, chose "Pair without encryption"). */
    fun pair(confirm: PairingUi.Confirm) {
        pairingConnection?.stop()
        val link = confirm.link
        val transport: Transport = when {
            link.fingerprint != null -> Transport.Tls(CertificatePin.Full(link.fingerprint))
            confirm.typedPin != null -> Transport.Tls(CertificatePin.Prefix(confirm.typedPin))
            else -> Transport.Plain
        }
        val label = link.name ?: link.address
        _ui.update { it.copy(pairing = PairingUi.Working(label, "Connecting to $label…")) }
        val addresses = listOf(link.address) + link.alternates
        lateinit var conn: TrekConnection
        // Cancelled, dismissed or replaced: whatever this attempt still had queued no longer counts.
        fun current() = pairingConnection === conn
        conn = TrekConnection(
            base = http,
            parent = scope,
            auth = TrekConnection.Auth.Pair(link.code, store.deviceId, deviceName()),
            transport = transport,
            candidates = { addresses },
            appVersion = appVersion,
            name = { label },
            listener = object : TrekConnection.Listener {
                override fun onState(state: ConnectionState) {
                    val now = _ui.value.pairing
                    if (!current() || now !is PairingUi.Working) return
                    when (state) {
                        is ConnectionState.Searching -> _ui.update { it.copy(pairing = PairingUi.Working(label, state.detail)) }
                        is ConnectionState.Unauthorized -> _ui.update { it.copy(pairing = PairingUi.Failed(state.text)) }
                        is ConnectionState.Refused -> _ui.update { it.copy(pairing = PairingUi.Failed(state.text)) }
                        else -> Unit
                    }
                }

                override fun onPaired(token: String, host: HostInfo, transport: Transport, address: String, routes: List<String>) {
                    if (!current()) return
                    val pairing = Pairing(
                        hostId = host.id,
                        name = host.name,
                        address = address,
                        routes = dialable(routes, transport).ifEmpty { addresses },
                        transport = transport,
                        token = token,
                    )
                    // The pairing link is done with either way: the computer's own connection says `hello`.
                    pairingConnection?.stop()
                    pairingConnection = null
                    val known = runCatching { store.all().firstOrNull { it.hostId == host.id } }.getOrNull()
                    when (val v = PairingCheck.judge(link, host, transport, known)) {
                        is PairingCheck.Verdict.Refuse -> _ui.update { it.copy(pairing = PairingUi.Failed(v.text)) }
                        is PairingCheck.Verdict.Ask -> _ui.update {
                            it.copy(pairing = PairingUi.Replace(pairing, v.before.transport.shortPin(), transport.shortPin()))
                        }
                        PairingCheck.Verdict.Keep -> keep(pairing)
                    }
                }
            },
        )
        pairingConnection = conn
        conn.start()
    }

    /** The user chose to replace a known computer whose certificate changed. */
    fun replace(confirm: PairingUi.Replace) {
        if (_ui.value.pairing == confirm) keep(confirm.pairing)
    }

    private fun keep(pairing: Pairing) {
        val saved = runCatching { store.save(pairing) }.isSuccess
        if (!saved) {
            _ui.update { it.copy(pairing = PairingUi.Failed("This phone couldn't save the pairing. Try again.")) }
            return
        }
        _ui.update { s ->
            s.copy(
                hosts = s.hosts.filter { it.hostId != pairing.hostId } + pairing.toUi(ConnectionState.Searching("Connecting…")),
                pairing = PairingUi.Done(pairing.name),
            )
        }
        connect(pairing)
        // A real computer replaces the demo's pretend one.
        endDemo()
    }

    /** Every address a computer said it answers on, the one in use first. */
    fun routes(hostId: String): List<String> =
        store.all().firstOrNull { it.hostId == hostId }?.let { (listOf(it.address) + it.routes).filter(String::isNotEmpty).distinct() }.orEmpty()

    /** Look for a computer afresh, after "Identity changed" (which waking doesn't retry). */
    fun retry(hostId: String) {
        // A connection made afresh wouldn't know that it sleeps.
        if (hostNow(hostId)?.sleeps == true) return tryNow(hostId)
        waking.tryingAgain(hostId)
        store.all().firstOrNull { it.hostId == hostId }?.let(::connect)
    }

    private fun Transport.shortPin(): String = (this as? Transport.Tls)?.pin?.short ?: "none (unencrypted)"

    /** Only the routes that could be dialled over this transport. */
    private fun dialable(routes: List<String>, transport: Transport): List<String> =
        routes.filter { Address.url(it, transport.isEncrypted) != null }

    fun dismissPairing() {
        pairingConnection?.stop()
        pairingConnection = null
        _ui.update { it.copy(pairing = null) }
    }

    /** Forget a computer: its pairing, its connection and its threads. The others keep running. */
    fun unpair(hostId: String) {
        if (hostId == DemoHost.ID) return endDemo()
        forget(hostId)
    }

    private fun forget(hostId: String) {
        // The Keystore can refuse a write: the pairing stays then, here as on disk.
        if (runCatching { store.remove(hostId) }.isFailure) return show("This ${ThisDevice.NOUN} couldn't save that. Try again.", error = true)
        integrations.remove(hostId)
        pulls.remove(hostId)
        git.forget(hostId)
        clones.forget(hostId)
        if (looks.appearance.value.lookHost == hostId) looks.set(AppearanceKey.LOOK_HOST, null)
        connections.remove(hostId)?.stop()
        // What was typed for its threads and never sent goes with the pairing.
        drafts.keys.removeAll { it.startsWith("$hostId:") }
        held.all.value.keys.filter { it.startsWith("$hostId:") }.forEach(held::drop)
        draftStore.forget(hostId)
        searched.update { it?.takeIf { (from) -> from != hostId } }
        _ui.update { s ->
            s.copy(
                unlisted = s.unlisted.filterKeys { !it.startsWith("$hostId:") },
                fullAccess = s.fullAccess - hostId,
                hosts = s.hosts.filter { it.hostId != hostId },
                threads = s.threads.filter { it.hostId != hostId },
                projects = s.projects - hostId,
                agents = s.agents - hostId,
            )
        }
        waking.introduceSoon()
    }

    private fun Pairing.toUi(state: ConnectionState) = HostUi(hostId, name, state, transport, address, platform = platform, power = power)

    companion object {
        private const val PICKED_HOST = "selectedHost"
        /** The new-thread screen's draft, beside the threads' own. */
        const val NEW_THREAD_DRAFT = "new-thread"
        /** The code of a refusal of the user's own: they said "Not now" to where a message goes. */
        const val NOT_SENT = "not_sent"
        private const val PLAIN_FAR = "Without the fingerprint, this phone pairs only with a computer on this network or your tailnet. " +
            "Enter the fingerprint your computer shows beside the code."
    }
}

/** A computer's threads as rows: one per id, whatever it sent, as the list keys its rows by them. */
internal fun rows(hostId: String, threads: List<ThreadSummary>): List<HostThread> =
    threads.distinctBy { it.id }.map { HostThread(hostId, it.tidied()) }

/** Where the phone keeps its own follow-up mode. */
private const val FOLLOW_UP = "followUpMode"
