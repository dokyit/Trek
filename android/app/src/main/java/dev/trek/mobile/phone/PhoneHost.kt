package dev.trek.mobile.phone

import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.HostLink
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.net.TrekConnection
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.HomeMessage
import dev.trek.mobile.proto.HostInfo
import dev.trek.mobile.proto.ImageUpload
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.LimitPause
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.Needs
import dev.trek.mobile.proto.OtherAccount
import dev.trek.mobile.proto.RunState
import dev.trek.mobile.proto.Section
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.ThreadAction
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.effortLabel
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.DelicateCoroutinesApi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject

/** Where a [PhoneHost] gets its models, and who they may be sent to. Tests give their own. */
interface PhoneAnswers {
    fun agents(): List<AgentOption>
    fun provider(agent: String): PhoneProvider?
    /** Who an agent sends to, as a yes names them: a server of the user's own is its address, which can change while the agent stays. */
    fun recipient(agent: String): String
    /** Whether the user has agreed to send to an agent. */
    fun mayShare(agent: String): Boolean
    /** `agent` with its account said, where it isn't: a thread doesn't change plans because another account was chosen for new ones. */
    fun pinned(agent: String): String = agent
    /** Whether an agent's account is on this phone and has to be signed in to again. */
    fun signedOut(agent: String): Boolean = false
    /** The agents at their limit now. */
    fun out(): Set<String> = emptySet()
    /** An agent's account ran out, until then (ms) where its service said. */
    fun ranOut(agent: String, until: Long?) {}
    /** An agent answered in whole: it has room. */
    fun answered(agent: String) {}
    /** What a turn used, for the week's count. */
    fun used(agent: String, tokens: Int) {}
    /** The tools a turn may call, asked as each turn starts, and how a call is run. */
    fun tools(): List<PhoneToolSpec> = PhoneTools.ALL
    suspend fun run(call: PhoneToolCall, limit: Int): ToolAnswer
    /** Reads the model lists of providers that have a key but no list yet: true when one was read. */
    suspend fun refreshLists(): Boolean = false
    /** A key, a sign-in or a list changed: what's offered is asked for again. */
    val changes: Flow<*> get() = emptyFlow<Unit>()
}

/**
 * This phone as a machine (docs/PHONE_STANDALONE.md): its threads are kept here and its agents run
 * here, calling providers with the user's own keys. It answers the same [ClientMessage]s with the
 * same [ServerMessage]s a computer does, so every screen works on it unchanged, and it lists only the
 * optional features it serves, so nothing it can't do is drawn.
 */
class PhoneHost(
    private val store: PhoneStore, private val scope: CoroutineScope, private val listener: TrekConnection.Listener,
    private val answers: PhoneAnswers, private val version: String = "",
    /** How often a streaming answer is sent on to the screen, in milliseconds. */
    private val streamInterval: Long = 80,
    private val now: () -> Long = System::currentTimeMillis,
) : HostLink {
    // Everything below is read and changed holding this, turns included.
    private val lock = Any()
    private val threads = LinkedHashMap<String, PhoneThread>()
    /** Its own lock: a screen that closes doesn't wait for a thread being written. */
    private val subscribed: MutableSet<String> = ConcurrentHashMap.newKeySet()
    private lateinit var notes: PhoneNotes
    /** Each thread's turn under way: at most one a thread. */
    private val running = HashMap<String, Job>()

    /**
     * Messages waiting for a thread's turn to end, in order (queued, or steering one that's stopping),
     * each with the agent the thread had when it was sent: the one the user agreed to send it to.
     */
    private val pending = HashMap<String, List<Pending>>()
    private class Pending(val text: String, val pictures: List<Picture>, val recipient: String)

    private var refreshing: Job? = null
    private var watching: Job? = null
    private val ready = CompletableDeferred<Unit>()
    /** Stopped: turns still wind down, but nothing more is written (a new host may own the store). */
    private var retired = false

    // The link

    override fun start() {
        scope.launch(Dispatchers.IO) {
            synchronized(lock) {
                if (retired || ready.isCompleted) return@launch
                for (t in store.loadAll()) threads[t.summary.id] = t
                notes = PhoneNotes(store, now)
                pinAccounts()
                threads.values.filter { it.summary.runState == RunState.WORKING }.forEach { cutShort(it.summary.id) }
                ready.complete(Unit)
                listener.onState(ConnectionState.Connected(HOST_ID))
                listener.onWelcome(HostInfo(HOST_ID, ThisDevice.NAME, version), HOST_ID, emptyList(), FEATURES)
                sendSnapshot()
                watching = scope.launch { answers.changes.collect { synchronized(lock) { pinAccounts(); sendSnapshot() } } }
            }
            readMissingLists()
        }
    }

    /** Threads from before ChatGPT could have several accounts stay on the one they've been on. */
    private fun pinAccounts() {
        val now = HashMap<String, String>()
        for ((tid, t) in threads.toList()) {
            val was = t.summary.agent.key.takeIf(PhoneAgents::isChatGPT) ?: continue
            val key = now.getOrPut(was) { answers.pinned(was) }
            if (key != was) edit(tid, push = false) { it.with { copy(agent = agent.copy(key = key)) } }
        }
    }

    /** A turn the app was ended in the middle of: it ended there. */
    private fun cutShort(tid: String) {
        edit(tid, push = false) { t -> t.copy(items = t.items.map { if (it.streaming == true) it.copy(streaming = false) else it }) }
        append(tid, error("Stopped when Trek closed."))
        edit(tid, push = false) { it.with { copy(run_state = "idle", activity = null, working_since = null, section = resting(this)) } }
    }

    /** Back in front: what's available may have changed meanwhile. */
    override fun wake() {
        if (!ready.isCompleted) return
        scope.launch(Dispatchers.IO) {
            synchronized(lock) { sendSnapshot() }
            readMissingLists()
        }
    }

    private fun readMissingLists() {
        synchronized(lock) {
            if (refreshing?.isActive == true || retired) return
            refreshing = scope.launch { if (answers.refreshLists()) synchronized(lock) { sendSnapshot() } }
        }
    }

    override fun stop() = synchronized(lock) {
        retired = true
        pending.clear()
        running.values.forEach { it.cancel() }
        refreshing?.cancel()
        watching?.cancel()
        Unit
    }

    override fun send(message: ClientMessage): Boolean {
        when (message) {
            // In step with the screens: one that opens the thread again subscribes after this.
            is ClientMessage.Unsubscribe -> subscribed.remove(message.threadId)
            is ClientMessage.MarkSeen -> scope.launch(Dispatchers.IO) {
                synchronized(lock) { if (threads[message.threadId]?.summary?.unseen == true) edit(message.threadId) { it.with { copy(unseen = false) } } }
            }
            else -> return false
        }
        return true
    }

    override suspend fun request(message: ClientMessage, timeoutMs: Long): ServerMessage {
        ready.await()
        return withContext(Dispatchers.IO) { synchronized(lock) { answer(message) } }
    }

    // Requests

    private fun answer(m: ClientMessage): ServerMessage = when (m) {
        is ClientMessage.Ping -> ServerMessage.Pong(null)
        is ClientMessage.Subscribe -> {
            val t = thread(m.threadId)
            subscribed.add(m.threadId)
            val after = m.afterSeq
            val limit = m.limit ?: Int.MAX_VALUE
            // Shown in the order everything comes, as a computer's reply is.
            if (after != null && after <= t.seq && after >= t.rewritten) {
                ServerMessage.Transcript(null, m.threadId, false, t.seq, t.items.filter { it.seq > after }, false)
            } else {
                ServerMessage.Transcript(null, m.threadId, true, t.seq, t.items.takeLast(limit), t.items.size > limit)
            }.also(::deliver)
        }
        is ClientMessage.TranscriptBefore -> {
            val all = threads[m.threadId]?.items.orEmpty()
            val i = all.indexOfFirst { it.id == m.before }
            if (i < 0) throw RequestFailed("That item isn't in this thread any more.", "not_found")
            val start = maxOf(0, i - minOf(m.limit, 500))
            ServerMessage.TranscriptPage(null, m.threadId, all.subList(start, i), start > 0)
        }
        is ClientMessage.NewThread -> newThread(m)
        is ClientMessage.Send -> {
            val t = thread(m.threadId)
            val turn = running[m.threadId]
            val pictures = m.images.mapNotNull(::picture)
            if (turn == null) begin(m.threadId, m.text, pictures)
            else {
                // Sent while it answers: it waits for the answer to end. Steering stops the answer where
                // it is, so the message is answered next with it in view.
                pending[m.threadId] = pending[m.threadId].orEmpty() + Pending(m.text, pictures, answers.recipient(t.summary.agent.key))
                if (m.mode != "queue") turn.cancel()
            }
            ack()
        }
        is ClientMessage.Interrupt -> {
            pending.remove(m.threadId)
            running[m.threadId]?.cancel()
            ack()
        }
        is ClientMessage.SetPrefs -> {
            thread(m.threadId)
            edit(m.threadId) { t ->
                val now = t.copy(summary = prefs(t.summary, m))
                val same = now.summary.agent.key == t.summary.agent.key && now.summary.model == t.summary.model
                if (same) now else forgetDeclined(now)
            }
            ack()
        }
        is ClientMessage.Notes -> notes.list()
        is ClientMessage.GetNote -> notes.note(m.noteId)
        is ClientMessage.CreateNote -> notes.create(m.body)
        is ClientMessage.SaveNote -> notes.save(m.noteId, m.body, m.modified)
        is ClientMessage.DeleteNote -> { notes.delete(m.noteId); ack() }
        is HomeMessage.Act -> threadAction(m.threadId, m.action)
        else -> throw RequestFailed("${ThisDevice.NAME} doesn't serve that.", "not_found")
    }

    private fun prefs(was: ThreadSummary, m: ClientMessage.SetPrefs): ThreadSummary {
        val agents = answers.agents()
        var t = was
        agents.firstOrNull { it.key == m.agent }?.let { a ->
            if (a.key != t.agent.key) t = t.unpaused()
            t = t.copy(agent = a.ref, model = a.default_model, model_label = a.models.firstOrNull { it.id == a.default_model }?.label)
        }
        m.model?.let { id -> t = t.copy(model = id, model_label = agents.model(t.agent.key, id)?.label) }
        m.effort?.let { t = t.withEffort(it) }
        // Another model may not take the effort the last one had.
        return if (m.agent != null || m.model != null) t.withEffort(effort(t)) else t
    }

    // The thread's menu

    private fun threadAction(tid: String, action: ThreadAction): ServerMessage {
        thread(tid)
        fun row(change: ThreadSummary.() -> ThreadSummary) = edit(tid) { it.with(change) }
        when (action) {
            ThreadAction.Pin -> row { copy(pinned = true, section = "pinned") }
            ThreadAction.Unpin, ThreadAction.Unsettle -> row { copy(pinned = false, section = "inbox") }
            ThreadAction.Settle, ThreadAction.Archive -> row { copy(pinned = false, section = "settled") }
            is ThreadAction.Rename -> row { copy(title = action.title) }
            is ThreadAction.Delete -> {
                if (!action.confirmed) throw RequestFailed("The thread and its transcript are deleted from this ${ThisDevice.NOUN}. This can't be undone.", "conflict")
                running.remove(tid)?.cancel()
                pending.remove(tid)
                threads.remove(tid)
                subscribed.remove(tid)
                if (!retired) store.delete(tid)
                deliver(ServerMessage.ThreadRemoved(tid))
            }
            ThreadAction.TryAgain -> carryOn(tid, null)
            is ThreadAction.ContinueOnAccount ->
                carryOn(tid, action.account ?: throw RequestFailed("That account isn't on this ${ThisDevice.NOUN}.", "bad_request"))
            ThreadAction.ResumeAtReset, ThreadAction.CancelResume, ThreadAction.SnoozeUntilReset ->
                throw RequestFailed("${ThisDevice.NAME} doesn't serve that.", "not_found")
            // What this phone doesn't offer (`FEATURES`) changes nothing.
            else -> Unit
        }
        return ack(tid)
    }

    // At a limit

    /**
     * Runs the turn that stopped at a limit again: on the thread's account, or on `account`, another of
     * the same service, which the thread is on from then. Only ever asked for by the user: a thread
     * never moves to another plan by itself.
     */
    private fun carryOn(tid: String, account: String?) {
        fun refuse(words: String): Nothing = throw RequestFailed(words, "conflict")
        if (tid in running) refuse("It's answering already.")
        val now = thread(tid).summary.agent.key
        if (account != null && account != now) {
            val agent = answers.agents().firstOrNull { it.key == account && AccountKey.base(account) == AccountKey.base(now) }
                ?: refuse("That account isn't set up on this ${ThisDevice.NOUN} any more.")
            if (!answers.mayShare(account)) refuse("Send a message to be asked about sending there first.")
            edit(tid) { t ->
                // The same model where that account has it.
                val model = agent.models.firstOrNull { it.id == t.summary.model } ?: agent.models.firstOrNull { it.id == agent.default_model }
                t.with { copy(agent = agent.ref, model = model?.id, model_label = model?.label).withEffort(effort(effort, model)) }
            }
            append(tid, notice("Continued on ${agent.account ?: agent.name}"))
        }
        work(tid)
    }

    /** Another account of `agent`'s service that hasn't run out, for "Continue on …". */
    private fun other(agent: String, agents: List<AgentOption>): OtherAccount? {
        val out = answers.out()
        return agents.firstOrNull { it.key != agent && AccountKey.base(it.key) == AccountKey.base(agent) && it.key !in out }
            ?.let { OtherAccount(it.key, it.account ?: it.name) }
    }

    // A computer's `turn_action`, by name.

    /**
     * A copy of the thread: from an answer, everything up to its end; from a message, what came before
     * it. Its id, and that message's words.
     */
    suspend fun fork(tid: String, itemId: String): Pair<String, String?> = act(tid) {
        val (t, i) = found(tid, itemId)
        val message = t.items[i].takeIf { it.kind == "user" }
        var end = if (message != null) i else i + 1
        while (message == null && end < t.items.size && t.items[end].kind == "turn_end") end++
        val id = "p-${shortId()}"
        // An answer still streaming in the original is finished as it stands in the copy.
        val items = t.items.take(end).map { if (it.streaming == true) it.copy(streaming = false) else it }
        val copy = t.copy(
            summary = t.summary.copy(
                id = id, title = "Fork of ${t.summary.title}", run_state = "idle", section = "inbox", pinned = false, unseen = false,
                activity = null, working_since = null, updated_at = now(),
            ).unpaused(),
            items = items,
            // Its pictures go with it, copied into its own folder.
            pictures = items.mapNotNull { item ->
                val names = t.pictures[item.id].orEmpty().mapNotNull { n -> store.picture(n, tid)?.let { store.keepPicture(it, id) } }
                if (names.isEmpty()) null else item.id to names
            }.toMap(),
        )
        threads[id] = copy
        save(id)
        deliver(ServerMessage.Thread(copy.summary))
        id to message?.text
    }

    /** Takes the thread back to before one of the user's messages, and gives its words back. */
    suspend fun rewind(tid: String, itemId: String): String = act(tid) {
        val (t, i) = found(tid, itemId)
        resting(tid)
        if (t.items[i].kind != "user") throw RequestFailed("Rewind from one of your messages.", "bad_request")
        cut(tid, i)
        t.items[i].text.orEmpty()
    }

    /** Takes back the turn an item belongs to, and gives its message's words back. */
    suspend fun undo(tid: String, itemId: String): String = act(tid) { takeBack(tid, itemId).text.orEmpty() }

    /** Asks the turn an item belongs to again, of `model` where one is given. */
    suspend fun retry(tid: String, itemId: String, model: String? = null) = act(tid) {
        val pictures = found(tid, itemId).first.pictures
        val message = takeBack(tid, itemId)
        if (model != null) edit(tid) { t ->
            val now = t.with { copy(model = model, model_label = answers.agents().model(agent.key, model)?.label) }
            // Another model reads an earlier question as it was asked.
            if (model == t.summary.model) now else forgetDeclined(now)
        }
        begin(tid, message.text.orEmpty(), kept = pictures[message.id].orEmpty())
    }

    private suspend fun <T> act(tid: String, work: () -> T): T {
        ready.await()
        return withContext(Dispatchers.IO) { synchronized(lock) { thread(tid); work() } }
    }

    private fun thread(tid: String): PhoneThread =
        threads[tid] ?: throw RequestFailed("That thread isn't on this ${ThisDevice.NOUN} any more.", "not_found")

    private fun found(tid: String, itemId: String): Pair<PhoneThread, Int> {
        val t = threads[tid]
        val i = t?.items?.indexOfFirst { it.id == itemId } ?: -1
        if (t == null || i < 0) throw RequestFailed("That message isn't in this thread any more.", "not_found")
        return t to i
    }

    private fun resting(tid: String) { if (tid in running) throw RequestFailed("Stop the answer first.", "bad_request") }

    private fun takeBack(tid: String, itemId: String): Item {
        val (t, i) = found(tid, itemId)
        resting(tid)
        val start = t.items.subList(0, i + 1).indexOfLast { it.kind == "user" }
        if (start < 0) throw RequestFailed("This turn didn't start from a message of yours.", "bad_request")
        cut(tid, start)
        return t.items[start]
    }

    /** Everything from item `at` on goes; the screen gets the transcript afresh. */
    private fun cut(tid: String, at: Int) {
        edit(tid) { t ->
            val gone = t.items.drop(at).mapTo(HashSet()) { it.id }
            val rounds = t.rounds - gone
            // A round's answer kept under the round goes with its last item.
            val goneRounds = gone.mapNotNull { t.rounds[it] }.toSet() - rounds.values.toSet()
            t.copy(
                items = t.items.take(at), seq = t.seq + 1, rewritten = t.seq + 1, raw = t.raw - gone - goneRounds,
                pictures = t.pictures - gone, calls = t.calls - gone, rounds = rounds,
                declined = t.declined - gone, leftOut = t.leftOut - gone,
                summary = t.summary.unpaused().copy(run_state = "idle", updated_at = now()),
            )
        }
        if (tid in subscribed) deliver(ServerMessage.TranscriptReset(tid))
    }

    // Turns

    private fun newThread(m: ClientMessage.NewThread): ServerMessage {
        // Only the agent asked for: another would get the words without its own consent.
        val key = answers.pinned(m.agent)
        val agent = answers.agents().firstOrNull { it.key == key }
            ?: throw RequestFailed("That model isn't available on this ${ThisDevice.NOUN} right now. Pick another in the model menu.", "bad_request")
        val model = agent.models.firstOrNull { it.id == m.model } ?: agent.models.firstOrNull { it.id == agent.default_model } ?: agent.models.firstOrNull()
        val tid = "p-${shortId()}"
        val summary = ThreadSummary(
            id = tid, title = title(m.text), agent = agent.ref, model = model?.id ?: agent.default_model, model_label = model?.label, updated_at = now(),
        ).withEffort(effort(m.effort, model))
        threads[tid] = PhoneThread(summary)
        if (!save(tid)) {
            threads.remove(tid)
            throw RequestFailed("This ${ThisDevice.NOUN} couldn't save the thread. Is its storage full?", "host_error")
        }
        deliver(ServerMessage.Thread(summary))
        begin(tid, m.text, m.images.mapNotNull(::picture))
        return ack(tid)
    }

    private fun picture(sent: ImageUpload): Picture? =
        runCatching { Picture(java.util.Base64.getDecoder().decode(sent.data), sent.mime) }.getOrNull()

    /** Starts a turn: `pictures` sent with the message, or `kept` ones already in the thread's folder. */
    private fun begin(tid: String, text: String, pictures: List<Picture> = emptyList(), kept: List<String> = emptyList()) {
        say(tid, text, pictures, kept)
        work(tid)
    }

    /** The user's message in the thread, its pictures kept. */
    private fun say(tid: String, text: String, pictures: List<Picture>, kept: List<String> = emptyList()) {
        val names = kept + pictures.mapNotNull { store.keepPicture(it, tid) }
        val message = append(tid, Item("", kind = "user", text = text, images = names.size))
        if (names.isNotEmpty()) edit(tid, push = false) { it.copy(pictures = it.pictures + (message to names)) }
    }

    /** Answers the thread as it stands. */
    @OptIn(DelicateCoroutinesApi::class, ExperimentalCoroutinesApi::class)
    private fun work(tid: String) {
        edit(tid) {
            it.with { copy(agent = agent.copy(key = answers.pinned(agent.key)), run_state = "working", pause = null, needs = null, working_since = now(), activity = "Thinking", section = if (pinned) "pinned" else "working") }
        }
        val t = threads[tid] ?: return
        val key = t.summary.agent.key
        val provider = answers.provider(key)
        if (provider == null) {
            append(tid, error(gone(key, t.summary.agent.name)))
            settled(tid, failed = true)
            return next(tid)
        }
        val tools = answers.tools()
        var messages = conversation(t)
        // An answer that stopped part way, carried on with: no provider takes a conversation that ends
        // with its own words.
        if (messages.lastOrNull()?.role == PhoneMessage.Role.ASSISTANT) messages = messages + PhoneMessage(PhoneMessage.Role.USER, "Carry on from where you stopped.")
        val ask = PhoneAsk(t.summary.model.orEmpty(), effort(t.summary), system(tools, day(began(t))), messages, tools, thread = tid)
        // Started even when it's stopped before it began: a turn always says how it ended.
        running[tid] = scope.launch(start = CoroutineStart.ATOMIC) { turn(tid, key, provider, ask) }
    }

    /**
     * Why a thread's account answers nothing: signed out, or not here any more. Another one of the same
     * service is never used in its place: the user picks it.
     */
    private fun gone(agent: String, name: String): String {
        val base = AccountKey.base(agent)
        return when {
            answers.signedOut(agent) -> if (PhoneAgents.isChatGPT(agent)) ChatGPTService.signedOut().message else SignIns.ended(base.removePrefix("direct:")).message
            answers.agents().none { AccountKey.base(it.key) == base } -> "$name isn't set up on this ${ThisDevice.NOUN} any more. Add it again in Settings › ${ThisDevice.NAME}."
            else -> "The $name account this thread was on isn't on this ${ThisDevice.NOUN} any more. Pick another in the model menu to carry on."
        }
    }

    /**
     * A turn: the provider answers; when it calls tools they run and it answers again with what they
     * said, until it answers without calling any (or [MAX_ROUNDS]).
     */
    private suspend fun CoroutineScope.turn(tid: String, agent: String, provider: PhoneProvider, first: PhoneAsk) {
        val started = System.nanoTime()
        val me = coroutineContext[Job]
        var conversation = first.messages
        var failure: String? = null
        var limit: PhoneLimitReached? = null
        var tokens = 0
        var refused: String? = null
        // Stopped by the provider's safety check, which the model is told of afterwards.
        var stopped = false
        var capped = false
        var rounds = 0
        while (true) {
            // After the last round of tools, one more answer with none to call: it reads what they said.
            val final = ++rounds > MAX_ROUNDS
            // Its account was signed out or removed as tools ran: nothing more is asked with it.
            if (rounds > 1 && answers.provider(agent) == null) {
                failure = synchronized(lock) { gone(agent, threads[tid]?.summary?.agent?.name ?: "This model") }
                break
            }
            val round = Round(tid, "r-${shortId()}")
            try {
                provider.answer(first.copy(messages = conversation, final = final)).collect { e -> synchronized(lock) { if (mine(tid, me)) round.take(e) } }
            } catch (_: CancellationException) {
                failure = INTERRUPTED
            } catch (e: Exception) {
                failure = e.message ?: "The answer stopped before it was finished."
                limit = e as? PhoneLimitReached
            }
            if (!isActive && failure == null) failure = INTERRUPTED
            tokens += round.tokens
            if (round.declined != null) stopped = true
            refused = round.declined ?: if (round.refused) "The model declined to answer this." else null
            val calls = round.calls
            synchronized(lock) {
                if (!mine(tid, me)) return
                round.finish(keep = failure == null)
                // A call the answer was cut off in the middle of never runs.
                if (failure != null) calls.forEach { (c, item) -> finishTool(tid, item, c, "Not run: the answer stopped.", failed = true) }
                else if (refused != null) calls.forEach { (c, item) -> finishTool(tid, item, c, "Not run: the answer was stopped.", failed = true) }
                else if (final) calls.forEach { (c, item) -> finishTool(tid, item, c, "Not run: the turn's tool rounds were used up.", failed = true) }
                else if (calls.isNotEmpty()) edit(tid) { it.with { copy(activity = if (calls.size == 1) PhoneTools.title(calls[0].first).second else "Using ${calls.size} tools") } }
            }
            if (failure == null && refused != null) {
                // An earlier stopped turn can be what had this one stopped: leave it out, and ask once more.
                // There's none left the next time. Work done in it stays.
                val again = stopped && synchronized(lock) {
                    if (!mine(tid, me)) return
                    leaveOutDeclined(tid, round.id).also { left ->
                        if (left) {
                            append(tid, notice("This answer was stopped by the safety check too, so Trek is asking again without the earlier message it stopped. That message is out of the conversation from here on."))
                            conversation = conversation(threads.getValue(tid))
                        } else if (stoppedSinceAnswer(threads.getValue(tid)).isNotEmpty()) refused += AnthropicProvider.DECLINED_AGAIN
                    }
                }
                if (!again) break
                refused = null
                stopped = false
                continue
            }
            if (failure != null || calls.isEmpty()) break
            if (final) { capped = true; break }
            val results = calls.map { (call, item) ->
                val out = when {
                    !isActive -> null
                    // Only what this turn was given: a conversation that used a tool before can have the model ask for it again.
                    first.tools.none { it.name == call.name } -> ToolAnswer("There is no tool called ${call.name} in this thread.", true)
                    else -> try { answers.run(call, provider.toolOutputLimit) } catch (_: CancellationException) { null }
                }
                synchronized(lock) {
                    if (!mine(tid, me)) return
                    finishTool(tid, item, call, out?.output ?: "Not run: stopped.", out?.failed ?: true)
                }
                PhoneMessage.toolResult(call, out?.output ?: "Not run: the user stopped the turn.", out?.failed ?: true)
            }
            conversation = conversation + PhoneMessage(
                PhoneMessage.Role.ASSISTANT, round.text.toString(), raw = round.raw, calls = calls.map { it.first }, reasoning = round.thinking.toString().ifEmpty { null },
            ) + results
            if (!isActive) { failure = INTERRUPTED; break }
            synchronized(lock) { if (mine(tid, me)) edit(tid) { it.with { copy(activity = "Thinking") } } }
        }
        synchronized(lock) {
            if (!mine(tid, me)) return
            refused?.let { words ->
                val item = append(tid, notice(words))
                if (stopped) edit(tid, push = false) { it.copy(declined = it.declined + item) }
            }
            if (capped) append(tid, notice("Stopped after $MAX_ROUNDS rounds of tool calls. Send a message to carry on."))
            if (tokens > 0) answers.used(agent, tokens)
            // The user moved the thread to another account or model as it answered: that one has room.
            val moved = threads.getValue(tid).summary.agent.key != agent
            val why = failure
            val ranOut = limit
            if (ranOut != null) {
                answers.ranOut(agent, ranOut.resets)
                append(tid, Item("", kind = "limit", text = ranOut.message, resets_at = ranOut.resets))
                if (!moved) edit(tid, push = false) {
                    it.with { copy(pause = LimitPause(ranOut.resets, other_account = other(agent, answers.agents())), needs = Needs("limit", "Usage limit reached")) }
                }
            } else if (why != null) append(tid, error(why))
            else append(tid, Item("", kind = "turn_end", took_secs = maxOf(1, Math.round((System.nanoTime() - started) / 1e9).toInt())))
            if (why == null) answers.answered(agent)
            settled(tid, failed = ranOut == null && why != null && why != INTERRUPTED)
            if (ranOut == null || moved) next(tid)
            // At a limit what waits is put in the thread, not sent: it would only stop there too. It's
            // answered with the rest once the user carries on.
            else pending.remove(tid).orEmpty().forEach { say(tid, it.text, it.pictures) }
        }
    }

    /** The thread is still here and this is still its turn. */
    private fun mine(tid: String, turn: Job?) = tid in threads && running[tid] === turn

    /** One answer from the provider, as it's put in the transcript. Used holding the lock. */
    private inner class Round(private val tid: String, val id: String) {
        val text = StringBuilder()
        val thinking = StringBuilder()
        val calls = mutableListOf<Pair<PhoneToolCall, String>>()
        var raw: String? = null
        var refused = false
        /** Why the provider's safety check stopped it. */
        var declined: String? = null
        var tokens = 0
        private var answer: String? = null
        private var thought: String? = null
        private var sent = 0L

        fun take(e: PhoneEvent) {
            when (e) {
                is PhoneEvent.Reasoning -> {
                    thinking.append(e.text)
                    val item = thought ?: add(Item("", kind = "reasoning", text = thinking.toString())).also { thought = it }
                    paced { showThought(item) }
                }
                is PhoneEvent.Text -> {
                    text.append(e.text)
                    val item = answer
                    if (item != null) return paced { showAnswer(item, streaming = true) }
                    thought?.let(::showThought)
                    answer = add(Item("", kind = "assistant", text = text.toString(), streaming = true))
                    edit(tid) { it.with { copy(activity = "Writing") } }
                }
                is PhoneEvent.Call -> {
                    val item = add(tool(e.call, "running", ""))
                    edit(tid, push = false) { it.copy(calls = it.calls + (item to e.call)) }
                    calls += e.call to item
                }
                is PhoneEvent.Notice -> {
                    // What came before it is finished; what follows is an item of its own.
                    show()
                    thought = null
                    answer = null
                    thinking.clear()
                    text.clear()
                    append(tid, notice(e.words))
                }
                is PhoneEvent.Declined -> declined = e.words
                is PhoneEvent.Done -> {
                    raw = e.raw
                    tokens += e.input + e.output
                    refused = refused || e.refused
                }
            }
        }

        /** The answer is over: its last words, and (`keep`) its content to send back unchanged. */
        fun finish(keep: Boolean) {
            show()
            val content = raw ?: return
            if (keep) edit(tid, push = false) { it.copy(raw = it.raw + (id to content)) }
        }

        private fun show() {
            thought?.let(::showThought)
            answer?.let { showAnswer(it, streaming = false) }
        }

        private fun add(item: Item): String = append(tid, item).also { added -> edit(tid, push = false) { it.copy(rounds = it.rounds + (added to id)) } }
        private fun showThought(item: String) = replace(tid, item) { it.copy(text = thinking.toString()) }
        private fun showAnswer(item: String, streaming: Boolean) = replace(tid, item) { it.copy(text = text.toString(), streaming = streaming) }

        private inline fun paced(show: () -> Unit) {
            val at = System.nanoTime() / 1_000_000
            if (sent != 0L && at - sent < streamInterval) return
            show()
            sent = at
        }
    }

    /**
     * What was sent while the thread answered, next. One written for another recipient than the thread
     * has now goes only if the user agreed to send there too; else it's handed back.
     */
    private fun next(tid: String) {
        while (tid !in running && !retired) {
            val waiting = pending[tid].orEmpty()
            val message = waiting.firstOrNull() ?: return
            if (waiting.size == 1) pending.remove(tid) else pending[tid] = waiting.drop(1)
            val now = threads[tid]?.summary?.agent ?: return
            if (answers.recipient(now.key) == message.recipient || answers.mayShare(now.key)) return begin(tid, message.text, message.pictures)
            val words = if (message.text.isEmpty()) "" else "\n\n${message.text}"
            append(tid, error("Not sent: this thread changed to ${now.name} after you wrote this, and you haven't agreed to send messages there. Send it again to be asked.$words"))
        }
    }

    // Stopped by the safety check

    /**
     * Leaves the turns stopped before this one, and what this one's stopped `round` wrote, out of what
     * the model gets. False when there's none that got nowhere: work done stays.
     */
    private fun leaveOutDeclined(tid: String, round: String): Boolean {
        val t = threads[tid] ?: return false
        val before = stoppedSinceAnswer(t).filter { turn -> turn.none { t.finished(it) } }.flatten()
        if (before.isEmpty()) return false
        val gone = before + t.items.map { it.id }.filter { t.rounds[it] == round }
        edit(tid, push = false) { it.copy(leftOut = it.leftOut + gone, declined = it.declined - gone.toSet()) }
        return true
    }

    private fun tool(call: PhoneToolCall, status: String, output: String): Item {
        val (kind, title, detail) = PhoneTools.title(call)
        return Item("", kind = "tool", call_id = call.id, tool = kind, title = title, detail = detail, status = status, output = output)
    }

    private fun finishTool(tid: String, item: String, call: PhoneToolCall, output: String, failed: Boolean) =
        replace(tid, item) { tool(call, if (failed) "failed" else "done", output) }

    private fun error(text: String) = Item("", kind = "error", text = text)
    private fun notice(text: String) = Item("", kind = "notice", text = text)

    /** The turn is over: the row rests, unread unless it's open. */
    private fun settled(tid: String, failed: Boolean) {
        running.remove(tid)
        edit(tid) {
            it.with { copy(run_state = if (failed) "failed" else "idle", activity = null, working_since = null, unseen = tid !in subscribed, section = resting(this)) }
        }
    }

    /**
     * The conversation so far, for the provider: messages, answers and the tools they called with what
     * each said, in order. An answer's round ([PhoneThread.rounds]) keeps its words and calls together.
     * Nothing sent before changes later on: Claude refuses its own thinking after an edit.
     */
    internal fun conversation(t: PhoneThread): List<PhoneMessage> {
        val out = mutableListOf<PhoneMessage>()
        val leftOut = t.leftOut.toSet()
        /** The day the model was last told of (`system`, then a later day's messages). */
        var day = day(began(t))
        /** The round the last assistant message came from, and the tool answers owed after it. */
        var open: String? = null
        val owed = mutableListOf<PhoneMessage>()
        // What each round's answer reasoned (sent back to DeepSeek with its calls).
        val reasoned = t.items.filter { it.kind == "reasoning" && it.id in t.rounds }.groupBy({ t.rounds.getValue(it.id) }, { it.text.orEmpty() }).mapValues { it.value.joinToString("") }
        fun assistant(round: String?, text: String, raw: String?) {
            out += owed
            owed.clear()
            open = round
            out += PhoneMessage(PhoneMessage.Role.ASSISTANT, text, raw = raw, reasoning = round?.let { reasoned[it] })
        }
        for (item in t.items) {
            if (item.id in leftOut) continue
            val round = t.rounds[item.id]
            val last = out.indexOfLast { it.role == PhoneMessage.Role.ASSISTANT }
            when (item.kind) {
                "user" -> {
                    out += owed
                    owed.clear()
                    open = null
                    var text = item.text.orEmpty()
                    val sent = item.at?.let(::day)
                    if (sent != null && sent != day) {
                        day = sent
                        text = "(Sent on $sent.)" + if (text.isEmpty()) "" else "\n\n$text"
                    }
                    out += PhoneMessage(PhoneMessage.Role.USER, text, t.pictures[item.id].orEmpty().mapNotNull { store.picture(it, t.summary.id) })
                }
                "assistant" -> {
                    val text = item.text.orEmpty()
                    if (round != null && round == open && last >= 0) out[last] = out[last].let { it.copy(text = if (it.text.isEmpty()) text else it.text + "\n\n" + text) }
                    else assistant(round, text, t.raw[round ?: item.id])
                }
                "tool" -> {
                    val call = t.calls[item.id] ?: continue
                    if (round == null || round != open) assistant(round, "", round?.let { t.raw[it] })
                    val answer = out.indexOfLast { it.role == PhoneMessage.Role.ASSISTANT }
                    out[answer] = out[answer].let { it.copy(calls = it.calls + call) }
                    owed += PhoneMessage.toolResult(call, if (item.status == "running") "Not run: the turn stopped." else item.output.orEmpty(), item.status != "done")
                }
                "notice" -> if (item.id in t.declined) {
                    out += owed
                    owed.clear()
                    open = null
                    out += PhoneMessage(PhoneMessage.Role.USER, AnthropicProvider.DECLINED_NOTE)
                }
            }
        }
        out += owed
        // Two messages in a row from the user (an answer that failed between them): one message.
        return out.fold(mutableListOf()) { merged, m ->
            val last = merged.lastOrNull()
            if (last?.role == PhoneMessage.Role.USER && m.role == PhoneMessage.Role.USER) {
                merged[merged.lastIndex] = last.copy(text = last.text + "\n\n" + m.text, pictures = last.pictures + m.pictures)
            } else merged += m
            merged
        }
    }

    // What's kept

    /** Adds an item, and gives its id. */
    private fun append(tid: String, item: Item): String {
        val t = threads[tid] ?: return ""
        val id = "i${t.counter + 1}"
        threads[tid] = t.copy(counter = t.counter + 1)
        put(tid, item.copy(id = id, at = now()))
        return id
    }

    private fun replace(tid: String, id: String, change: (Item) -> Item) {
        val old = threads[tid]?.items?.firstOrNull { it.id == id } ?: return
        put(tid, change(old).copy(id = id, at = old.at))
    }

    /** Adds or replaces an item, with a fresh seq, and tells the screen if it's open. */
    private fun put(tid: String, item: Item) {
        val t = threads[tid] ?: return
        val placed = item.copy(seq = t.seq + 1)
        val i = t.items.indexOfLast { it.id == item.id }
        threads[tid] = t.copy(
            items = if (i >= 0) t.items.toMutableList().also { it[i] = placed } else t.items + placed,
            seq = placed.seq, summary = t.summary.copy(updated_at = now()),
        )
        // A streaming answer is saved when it ends, not at every word.
        if (item.streaming != true && item.kind != "reasoning") save(tid)
        if (tid in subscribed) deliver(ServerMessage.ItemUpdate(tid, placed))
    }

    private fun edit(tid: String, push: Boolean = true, change: (PhoneThread) -> PhoneThread) {
        val changed = change(threads[tid] ?: return)
        threads[tid] = changed
        save(tid)
        if (push) deliver(ServerMessage.Thread(changed.summary))
    }

    private fun save(tid: String): Boolean = !retired && threads[tid]?.let(store::save) == true

    private fun sendSnapshot() {
        if (retired) return
        val agents = answers.agents()
        // Which other account has room changes as accounts come, go and run out.
        for ((tid, t) in threads.toList()) {
            val pause = t.summary.pause ?: continue
            val other = other(t.summary.agent.key, agents)
            if (pause.other_account != other) edit(tid, push = false) { it.with { copy(pause = pause.copy(other_account = other)) } }
        }
        deliver(ServerMessage.Snapshot(threads.values.map { it.summary }.sortedByDescending { it.updated_at }, emptyList(), agents, emptyList()))
    }

    private fun deliver(m: ServerMessage) = listener.onMessage(m)
    private fun ack(tid: String? = null) = ServerMessage.Ack(null, tid, null, JsonObject(emptyMap()))

    /** When the thread's first message was sent. */
    private fun began(t: PhoneThread): Long = t.items.firstNotNullOfOrNull { it.at } ?: now()

    /** The thread's effort as its model takes it; as it is while the model's facts aren't known. */
    private fun effort(t: ThreadSummary): String? {
        val model = answers.agents().model(t.agent.key, t.model) ?: return t.effort
        return effort(t.effort, model)
    }

    companion object {
        const val HOST_ID = "phone"
        /** The optional requests it serves. */
        val FEATURES = listOf(Feature.DELETE, Feature.LIMIT_ACTIONS, Feature.CONTINUE_ON_ACCOUNT)
        /** The rounds of tools a turn takes; then one more answer, without tools, reads what the last said. */
        const val MAX_ROUNDS = 12
        private const val INTERRUPTED = "Interrupted"

        private val AgentOption.ref get() = AgentRef(key, name, logo)
        private fun List<AgentOption>.model(agent: String, id: String?): ModelOption? = firstOrNull { it.key == agent }?.models?.firstOrNull { it.id == id }
        private inline fun PhoneThread.with(change: ThreadSummary.() -> ThreadSummary) = copy(summary = summary.change())
        private fun ThreadSummary.withEffort(e: String?) = copy(effort = e, effort_label = e?.let(::effortLabel))

        private fun ThreadSummary.unpaused() = copy(pause = null, needs = needs?.takeIf { it.kind != "limit" })

        /** "Tuesday, December 22, 2026". */
        internal fun day(ms: Long): String =
            Instant.ofEpochMilli(ms).atZone(ZoneId.systemDefault()).format(DateTimeFormatter.ofLocalizedDate(FormatStyle.FULL))

        /** The model finished the round `item` is part of: it kept its blocks, or its calls (a stopped answer has neither). */
        private fun PhoneThread.finished(item: String): Boolean = item in calls || rounds[item]?.let { it in raw } == true

        /**
         * The turns stopped by the safety check with no answer since, each its items' ids up to the notice
         * saying so. One answered since, if only a round, didn't stop what came after it.
         */
        private fun stoppedSinceAnswer(t: PhoneThread): List<List<String>> {
            val turns = mutableListOf<List<String>>()
            var turn = listOf<String>()
            var stopped = false
            for (item in t.items) {
                if (item.kind == "user") { turn = emptyList(); stopped = false }
                turn = turn + item.id
                if (t.finished(item.id)) turns.clear()
                if (item.id in t.declined) { turns += turn; stopped = true }
                else if (item.kind == "turn_end" && !stopped) turns.clear()
            }
            return turns
        }

        /**
         * Another model answers from here on: it gets the question that was stopped as it was asked, without
         * the note telling the first one to leave it alone.
         */
        private fun forgetDeclined(t: PhoneThread): PhoneThread = stoppedSinceAnswer(t).fold(t) { now, turn ->
            // What there was of the answer. A round that finished kept its blocks, or its calls.
            val round = turn.lastOrNull { it in now.rounds }?.let { now.rounds[it] }
            val said = if (round == null || round in now.raw) emptyList() else turn.filter { now.rounds[it] == round }
            now.copy(leftOut = if (said.any { it in now.calls }) now.leftOut else now.leftOut + said, declined = now.declined - turn.toSet())
        }

        /** The effort asked for, where the model takes it; else medium for Claude and high for the rest, where it takes efforts at all. */
        fun effort(asked: String?, model: ModelOption?): String? {
            val efforts = model?.efforts.orEmpty()
            return asked?.takeIf { it in efforts } ?: PhoneAgents.claudeEffort(model?.id)?.takeIf { it in efforts } ?: "high".takeIf { it in efforts } ?: efforts.lastOrNull()
        }

        private fun resting(t: ThreadSummary): String = if (t.pinned) "pinned" else if (t.sectionKind == Section.SETTLED) "settled" else "inbox"

        /** A thread's first title: the start of its first message. */
        fun title(text: String): String {
            val words = text.split(Regex("\\s+")).filter { it.isNotEmpty() }.take(7).joinToString(" ")
            if (words.isEmpty()) return "New thread"
            return (if (words.length > 60) words.take(60) + "…" else words).replaceFirstChar { it.uppercase() }
        }

        /**
         * What the model is told, with the tools it has this turn. Without any it's told so, so it says it
         * can't open a link rather than guess at the page. The date is the day the thread began, so these
         * words stay as they are; messages from a later day say so themselves.
         */
        fun system(tools: List<PhoneToolSpec>, since: String): String {
            val links = if (tools.any { it.name == PhoneTools.WEB_FETCH.name }) {
                "Where you have a web_fetch tool, use it to read links the user gives or to check current facts."
            } else {
                "You can't open links or look anything up on the web in this thread. When the user gives you a link, say plainly that you can't open it here, never describe or guess at what the page says, and offer to work from any text they paste."
            }
            return "You are Trek, a helpful assistant running in the Trek app on the user's ${ThisDevice.NOUN}. " +
                "Answer clearly and concisely; use Markdown where it helps (lists, code blocks, tables). $links " +
                "This conversation began on $since; a message sent on a later day says so."
        }
    }
}
