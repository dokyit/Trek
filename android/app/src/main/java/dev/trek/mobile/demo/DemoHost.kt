package dev.trek.mobile.demo

import dev.trek.mobile.proto.GetRules
import dev.trek.mobile.proto.GetBots
import dev.trek.mobile.proto.UpdatePhone
import dev.trek.mobile.model.TrekRelease
import dev.trek.mobile.model.PhoneUpdate
import dev.trek.mobile.model.AppUpdate
import dev.trek.mobile.model.Look
import dev.trek.mobile.model.MacLook
import dev.trek.mobile.model.ModelNaming
import dev.trek.mobile.model.Quote
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.HostLink
import dev.trek.mobile.phone.ComputerPlan
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.net.TrekConnection
import dev.trek.mobile.proto.AddNoteImage
import dev.trek.mobile.proto.NoteAssetRequest
import dev.trek.mobile.proto.NoteFileRequest
import dev.trek.mobile.proto.AnswerResponse
import dev.trek.mobile.proto.AskContextCard
import dev.trek.mobile.proto.BackgroundOutput
import dev.trek.mobile.proto.PreviewFile
import dev.trek.mobile.proto.TurnPreview
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ClosePullRequests
import dev.trek.mobile.proto.GetPullRequests
import dev.trek.mobile.proto.HomeMessage
import dev.trek.mobile.proto.HostInfo
import dev.trek.mobile.proto.AskSwitchPreview
import dev.trek.mobile.proto.CommandsReply
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.ListCommands
import dev.trek.mobile.proto.OpenSideChat
import dev.trek.mobile.proto.SideChatReply
import dev.trek.mobile.proto.StayOnAgent
import dev.trek.mobile.proto.Queued
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.SetSettings
import dev.trek.mobile.proto.SnoozePreset
import dev.trek.mobile.proto.ThreadAction
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.effortLabel
import java.time.LocalTime
import java.time.ZonedDateTime
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

/** What the demo's computer has on it: its threads as they are, all of them settled, or none (`-TrekDemoEmpty` on the iPhone). */
enum class DemoStage {
    BUSY, QUIET, EMPTY;

    internal fun set(data: DemoData) = when (this) {
        BUSY -> Unit
        QUIET -> data.threads.replaceAll {
            it.copy(
                section = "settled", run_state = "idle", needs = null, needs_thread = null, unseen = false, pinned = false, activity = null,
                working_since = null, sub_agents = null, background = null, background_tasks = null, busy_in_background = false,
            )
        }
        EMPTY -> data.threads.clear()
    }
}

/**
 * The demo's pretend computer, answering as Trek on a computer does: its threads, transcripts and
 * requests, a turn that runs when a message is sent, and answers that carry a thread on. Nothing
 * leaves the phone.
 */
class DemoHost(
    private val scope: CoroutineScope,
    private val listener: TrekConnection.Listener,
    private val id: String = ID,
    private val name: String = NAME,
    stage: DemoStage = DemoStage.BUSY,
) : HostLink {
    private val lock = Any()
    private var data = DemoData(System.currentTimeMillis())
    private var reads = DemoReads(data)
    private var subAgents = DemoSubAgents(data.now)
    /** The page of its pull requests is open: what changes is sent. */
    private var pullsOpen = false
    /** What changes a moment after it opens did. */
    private var pullsChanged = false
    private val study = DemoStudy(data)

    // Once every thread is there, study's too.
    init { stage.set(data) }

    private val integrations = DemoIntegrations(System.currentTimeMillis())
    private val git = DemoGit(data, ::update, ::append)
    private val settings = DemoSettings()
    private val turns = mutableMapOf<String, MutableList<Job>>()
    private var started = false
    private var made = 0
    private val cards = DemoCardPlay(::append, ::replace) { tid, ms, step -> later(tid, ms, step) }
    private var vizRunning = false
    private var backgroundReads = 0
    private val uploads = DemoUploads()
    /** Threads already left unanswered once ([DemoSwitches.noAnswer]). */
    private val unanswered = mutableSetOf<String>()

    override fun start() {
        synchronized(lock) {
            if (started) return
            started = true
        }
        scope.launch {
            listener.onState(ConnectionState.Searching("Connecting…"))
            delay(150)
            listener.onState(ConnectionState.Connected(ADDRESS))
            listener.onWelcome(HostInfo(id, name, VERSION), ADDRESS, emptyList(), if (DemoSwitches.bots == "old") FEATURES - setOf("bot_chats", "bot_setup") else FEATURES)
            synchronized(lock) {
                snapshot()
                cards.start()
                // The answer being written goes on, unless a picture holds it still.
                data.streaming?.let { (tid, _, _) -> if (!DemoSwitches.still) later(tid, 1_000) { streamAnswer() } }
            }
        }
    }

    private fun snapshot() {
        // Sub-agents' threads aren't listed: they come as unlisted rows, as a computer sends them.
        // Side chats are in neither: their thread's sheet finds them.
        val (unlisted, listed) = data.threads.filter { it.id !in data.sideOf }.partition { it.parent_id != null }
        deliver(ServerMessage.Snapshot(listed, data.projects, data.agents, unlisted, look = MacLook.of(Look.Trek, null), release = release()))
    }

    override fun stop() {
        synchronized(lock) {
            started = false
            turns.values.flatten().forEach { it.cancel() }
            turns.clear()
        }
        listener.onState(ConnectionState.Stopped)
    }

    override fun wake() = Unit

    override fun send(message: ClientMessage): Boolean {
        synchronized(lock) {
            if (!started) return false
            when (message) {
                is ClientMessage.MarkSeen -> update(message.threadId) { it.copy(unseen = false) }
                else -> Unit
            }
        }
        return true
    }

    override suspend fun request(message: ClientMessage, timeoutMs: Long): ServerMessage {
        // A computer takes a moment: so does this one. A piece of a file takes longer, as over Wi-Fi.
        delay((if (message is ClientMessage.UploadPart) 370 else 120) + git.extraDelay(message))
        if (DemoSwitches.asksWait && message is ClientMessage.Basecamp) delay(20_000)
        if (message is HomeMessage.CloneProject) return clone(message)
        if (message is OpenSideChat) DemoSwitches.sideChatAfter?.await()
        return synchronized(lock) {
            if (!started) throw RequestFailed("$name isn't connected.")
            if (DemoSwitches.asksFail && (message is GetBots || message is GetRules || message is ClientMessage.Basecamp || message is ClientMessage.Settings)) {
                throw RequestFailed("$name didn't answer.", "timed_out")
            }
            if (DemoSwitches.startsNoSideChat && message is OpenSideChat && message.text != null) throw RequestFailed("$name is busy.", "conflict")
            if (DemoSwitches.refuses && (message is HomeMessage.Act || message is SetSettings || message is StayOnAgent || message is OpenSideChat)) throw RequestFailed("$name is busy.", "conflict")
            if (message is GetBots && integrations.showsBotChats) {
                data.seedBotChats().forEach { deliver(ServerMessage.Thread(it)) }
                integrations.followThreads(::thread)
            }
            answer(message)
        }
    }

    /**
     * A clone, as git tells it: some seconds of progress, then a project. One named "private"
     * fails, as a repository does that the computer isn't signed in to.
     */
    private suspend fun clone(m: HomeMessage.CloneProject): ServerMessage {
        fun <T> there(run: () -> T): T = synchronized(lock) {
            if (!started) throw RequestFailed("$name isn't connected.")
            run()
        }
        val lines = listOf(
            "Cloning into '${m.name}'...", "Receiving objects:  18% (412/2290)", "Receiving objects:  56% (1283/2290), 3.10 MiB | 2.06 MiB/s",
            "Receiving objects: 100% (2290/2290), 5.62 MiB | 2.21 MiB/s, done.", "Resolving deltas:  71% (902/1270)",
        )
        delay(200)
        lines.forEachIndexed { i, line ->
            if (i == 2 && m.name == "private") throw RequestFailed("Repository not found.", "clone_failed")
            there { deliver(ServerMessage.CloneProgress(m.folder, line)) }
            delay(700)
        }
        return there {
            val project = data.cloned(m.name)
            snapshot()
            ServerMessage.Ack(null, null, null, JsonObject(mapOf("project_id" to JsonPrimitive(project.id))))
        }
    }

    /** The Trek it runs, or one its updater found, with a line of notes. */
    private fun release() = DemoSwitches.release?.let {
        TrekRelease(it, "Update the phone app from the phone: the Mac builds and installs it when you tap Update now.")
    } ?: TrekRelease(VERSION)

    /** `update_phone`: how the build and the install go, minutes squeezed into seconds. */
    private fun updatePhone(version: String?) {
        fun says(state: PhoneUpdate.State, ms: Long, message: String? = null) =
            later("update", ms) { deliver(ServerMessage.PhoneUpdated(PhoneUpdate(state, version ?: VERSION, message))) }
        says(PhoneUpdate.State.BUILDING, 100)
        if (DemoSwitches.updateFails) return says(PhoneUpdate.State.FAILED, 6_000, "Your Mac couldn't reach the phone: plug it in or join the same Wi-Fi.")
        says(PhoneUpdate.State.INSTALLING, 25_000)
        // A real install closes the app here; the demo keeps running, so it hears the rest.
        says(PhoneUpdate.State.INSTALLED, 33_000)
    }

    private fun answer(m: ClientMessage): ServerMessage = when (m) {
        is UpdatePhone -> {
            updatePhone(m.version)
            ack("")
        }
        is ClientMessage.Subscribe -> {
            // A computer whose host call hangs: the first ask for this thread gets no answer.
            if (m.threadId == DemoSwitches.noAnswer && unanswered.add(m.threadId)) throw RequestFailed("Demo didn't answer.", "timed_out")
            val all = data.items[m.threadId].orEmpty()
            val after = m.afterSeq
            val reply = if (after != null) {
                ServerMessage.Transcript(null, m.threadId, false, seqOf(m.threadId), all.filter { it.seq > after }, false)
            } else {
                ServerMessage.Transcript(null, m.threadId, true, seqOf(m.threadId), all, false)
            }
            deliver(reply)
            // The chart still being written goes on once someone looks.
            val viz = data.vizStream?.first
            if (viz != null && !vizRunning && data.items[m.threadId].orEmpty().any { it.id == viz }) {
                vizRunning = true
                later(m.threadId, 800) { streamViz(m.threadId) }
            }
            reply
        }
        is GetPullRequests -> {
            pullsOpen = true
            if (DemoSwitches.pulls == null && !m.again && !pullsChanged && !DemoSwitches.still) later("", 20_000) {
                if (pullsOpen && !pullsChanged) {
                    pullsChanged = true
                    deliver(DemoPulls.later(System.currentTimeMillis()))
                }
            }
            DemoPulls.list(DemoSwitches.pulls, System.currentTimeMillis(), pullsChanged)
        }
        ClosePullRequests -> {
            pullsOpen = false
            ack(null)
        }
        is ClientMessage.TranscriptBefore -> ServerMessage.TranscriptPage(null, m.threadId, emptyList(), false)
        is dev.trek.mobile.proto.BotSend -> {
            val bot = integrations.botsList().bots.firstOrNull { it.id == m.bot }
                ?: throw RequestFailed("No such bot", "not_found")
            if (!bot.on) throw RequestFailed("Resume this bot to send.", "conflict")
            if (bot.platform == "trek") {
                val reply = newThread(ClientMessage.NewThread("", "claude-code", null, m.text, false))
                integrations.started(m.bot, (reply as ServerMessage.Ack).threadId!!, m.text)
                reply
            } else integrations.send(m)
        }
        is ClientMessage.Send -> {
            val t = thread(m.threadId) ?: throw RequestFailed("That thread isn't here any more.", "not_found")
            // Files that went up first: mentioned after the words, as a computer does.
            val text = uploads.mentioning(m.text, m.files)
            // A move held for this message is made now.
            t.pending_switch?.let { p ->
                update(t.id) { it.copy(agent = p.agent, model = p.model ?: it.model, model_label = p.model_label ?: it.model_label, pending_switch = null) }
            }
            if (t.runState == dev.trek.mobile.proto.RunState.WORKING && m.mode == "queue") {
                update(t.id) { it.copy(queued = it.queued + Queued(text, images = m.images.size)) }
            } else {
                val sent = data.user(text, System.currentTimeMillis(), images = m.images.size)
                uploads.keep(sent.id, m.images)
                append(t.id, sent)
                if (t.runState != dev.trek.mobile.proto.RunState.WORKING) {
                    working(t.id, "Thinking")
                    if (t.id in data.sideOf) answerAside(t.id) else respond(t.id, text)
                }
            }
            ack(t.id)
        }
        is ListCommands -> reads.reply("commands", CommandsReply(m.threadId, DemoComposer.commands()))
        is OpenSideChat -> sideChat(m)
        is AskSwitchPreview -> {
            val t = thread(m.threadId) ?: throw RequestFailed("No such thread", "not_found")
            val p = t.pending_switch ?: throw RequestFailed("No switch waits for its next message", "not_found")
            reads.reply("switch_preview", DemoComposer.preview(t, p))
        }
        is AskContextCard -> {
            val t = thread(m.threadId) ?: throw RequestFailed("No such thread", "not_found")
            val c = t.context ?: throw RequestFailed("No context reported yet", "not_found")
            reads.reply("context_card", demoContextCard(c, busy = t.runState == dev.trek.mobile.proto.RunState.WORKING || t.pause != null))
        }
        is StayOnAgent -> {
            val t = thread(m.threadId) ?: throw RequestFailed("No such thread", "not_found")
            if (t.pending_switch == null) throw RequestFailed("No switch waits for its next message", "conflict")
            update(t.id) { it.copy(pending_switch = null) }
            ack(t.id)
        }
        is ClientMessage.Interrupt -> {
            turns.remove(m.threadId)?.forEach { it.cancel() }
            vizRunning = false
            append(m.threadId, data.notice("Interrupted"))
            update(m.threadId) { it.copy(run_state = "idle", activity = null, working_since = null, offline_wait = null) }
            ack(m.threadId)
        }
        is ClientMessage.NewThread -> newThread(m)
        is ClientMessage.CardActionRequest -> {
            cards.act(m)
            ack(m.threadId)
        }
        is ClientMessage.Answer -> when (m.response) {
            is AnswerResponse.Secret, is AnswerResponse.Server -> answerAsk(m)
            else -> answerRequest(m)
        }
        is ClientMessage.AlwaysAllow -> {
            // The rule is kept, and the request allowed with it.
            answerRequest(ClientMessage.Answer(m.threadId, m.requestId, AnswerResponse.Approval("allow", read = true)))
        }
        is ClientMessage.UploadPart -> uploads.take(m)
        is ClientMessage.Attachment -> uploads.attachment(m)
        is ClientMessage.Usage -> reads.usage()
        is ClientMessage.Search -> reads.search(m.query)
        is ClientMessage.SubAgent ->
            reads.reply("sub_agent", subAgents.log(m.threadId, m.callId) ?: throw RequestFailed("No such sub-agent", "not_found"))
        is ClientMessage.SubAgentAction -> {
            val log = subAgents.act(m.threadId, m.callId, m.action, m.text)
            if (m.action == "stop") subAgentStopped(m.threadId, m.callId, log.link)
            reads.reply("sub_agent", log)
        }
        is ClientMessage.Basecamp -> reads.basecamp(m.range)
        is ClientMessage.Notes -> reads.notes()
        is ClientMessage.GetNote -> reads.note(m.noteId)
        is ClientMessage.CreateNote -> reads.create(m.body)
        is ClientMessage.SaveNote -> reads.save(m.noteId, m.body, m.modified)
        is ClientMessage.DeleteNote -> {
            reads.delete(m.noteId)
            ack(null)
        }
        is ClientMessage.SetPrefs -> {
            val t = thread(m.threadId) ?: throw RequestFailed("That thread isn't here any more.", "not_found")
            if (m.access == "full-access") throw RequestFailed("Full access is locked on $name.", "bad_request")
            val agent = data.agents.firstOrNull { it.key == (m.agent ?: t.agent.key) }
            val model = agent?.models?.firstOrNull { it.id == m.model }
            val hasFast = ModelNaming.current(m.model ?: t.model, agent)?.fast == true
            if (m.fast == true && !hasFast) throw RequestFailed("That model has no fast mode.", "bad_request")
            update(t.id) {
                it.copy(
                    agent = agent?.let { a -> dev.trek.mobile.proto.AgentRef(a.key, a.name, a.logo) } ?: it.agent,
                    model = m.model ?: it.model,
                    model_label = model?.label ?: it.model_label,
                    effort = m.effort ?: it.effort,
                    effort_label = m.effort?.let { e -> dev.trek.mobile.proto.effortLabel(e) } ?: it.effort_label,
                    access = m.access ?: it.access,
                    plan = m.plan ?: it.plan,
                    fast = (m.fast ?: it.fast) && hasFast,
                )
            }
            ack(t.id)
        }
        is HomeMessage.Act -> act(m.threadId, m.action)
        is HomeMessage.AgentSignIn -> {
            val plan = ComputerPlan.all.firstOrNull { m.agent in it.agents }
            if (plan != null) later("sign-in", 4_000) {
                if (data.agents.none { it.key == m.agent }) {
                    data.agents += AgentOption(m.agent, plan.name, "default", listOf(ModelOption("default", plan.name)), plan.id)
                    snapshot()
                }
            }
            ack(null)
        }
        is HomeMessage.UseReset -> {
            reads.useReset(m.creditId)
            ack(null)
        }
        is NoteAssetRequest -> reads.noteAsset(m)
        is AddNoteImage -> reads.addNoteImage(m)
        is NoteFileRequest -> throw RequestFailed("That file isn't on the computer any more", "not_found")
        is ClientMessage.TurnAction -> turnAction(m)
        is ClientMessage.TurnPreview -> {
            if (m.action == "fork") throw RequestFailed("A fork asks nothing first.", "bad_request")
            reads.reply("turn_preview", TurnPreview(m.threadId, m.itemId, files = listOf(
                PreviewFile("crates/trek-auth/src/session.rs", "revert"),
                PreviewFile("crates/trek-auth/tests/session_cache.rs", "delete"),
                PreviewFile("crates/trek-auth/src/cache.rs", "bring_back"),
            )))
        }
        is ClientMessage.QueueAction -> queueAction(m)
        is ClientMessage.BackgroundOutput -> {
            backgroundReads++
            reads.reply("background_output", BackgroundOutput(m.threadId, m.taskId, DemoTexts.backgroundOutput(m.taskId, backgroundReads)))
        }
        is ClientMessage.StopBackground -> {
            update(m.threadId) { t -> t.copy(background_tasks = t.background_tasks?.map { if (it.id == m.taskId) it.copy(stopping = true) else it }) }
            later(m.threadId, 1_200) {
                update(m.threadId) { t ->
                    val left = t.background_tasks.orEmpty().filter { it.id != m.taskId }
                    t.copy(background_tasks = left.ifEmpty { null }, background = left.map { it.title }.ifEmpty { null })
                }
            }
            ack(m.threadId)
        }
        is dev.trek.mobile.proto.MediaRequest -> DemoMedia.answer(m)
        else -> git.answer(m) ?: settings.answer(m) ?: integrations.answer(m) ?: throw RequestFailed("The demo doesn't do that. Pair with a computer to try it.", "bad_request")
    }

    /**
     * `side_chat`: the newest side chat beside the thread, or a new one started with `text`, as the
     * computer starts one: on the thread's agent and model, asking first, in no list.
     */
    private fun sideChat(m: OpenSideChat): ServerMessage {
        val parent = thread(m.threadId) ?: throw RequestFailed("No such thread", "not_found")
        if (parent.id in data.sideOf) throw RequestFailed("A side chat has no side chat of its own", "bad_request")
        val text = m.text ?: return reads.reply(
            "side_chat", SideChatReply(parent.id, data.threads.lastOrNull { data.sideOf[it.id] == parent.id }),
        )
        val words = Quote.split(text).words.split(' ').take(7).joinToString(" ")
        val now = System.currentTimeMillis()
        val side = parent.copy(
            id = "t-side-${data.sideOf.size + 1}", title = words.ifEmpty { "Side chat" }, run_state = "working", needs = null,
            needs_thread = null, section = "settled", unseen = false, pinned = false, activity = "Thinking", working_since = now,
            updated_at = now, additions = 0, deletions = 0, context = null, cost = null, sub_agents = null, queued = emptyList(),
            access = "supervised", pending_switch = null, parent_id = null,
        )
        data.threads.add(side)
        data.sideOf[side.id] = parent.id
        append(side.id, data.user(text, now))
        answerAside(side.id)
        return reads.reply("side_chat", SideChatReply(parent.id, side))
    }

    /** A side chat's answer: short, as a quick question's is. */
    private fun answerAside(tid: String) {
        later(tid, 1_200) {
            append(tid, data.tool("search", "Search", "\"prune\" in src/"))
            update(tid) { it.copy(activity = "Reading src/worktrees.rs") }
        }
        later(tid, 2_600) { finish(tid, DemoComposer.ASIDE, 3) }
    }

    /**
     * A queued follow-up dropped, changed or sent now, as the computer does it: one that isn't
     * where the phone saw it any more (sent meanwhile) is refused.
     */
    private fun queueAction(m: ClientMessage.QueueAction): ServerMessage {
        val t = thread(m.threadId) ?: throw RequestFailed("That thread isn't here any more.", "not_found")
        if (m.kind == "read_now") {
            val at = t.steers.indexOfFirst { it.send_now && it.text == m.text }
            if (at < 0) throw RequestFailed("It's been read already.", "conflict")
            val s = t.steers[at]
            update(t.id) { it.copy(steers = t.steers.filterIndexed { i, _ -> i != at }) }
            append(t.id, data.user(s.text, System.currentTimeMillis(), images = s.images))
            return ServerMessage.Ack(null, null, null, JsonObject(emptyMap()))
        }
        val queued = t.queued.toMutableList()
        val places = queued.indices.filter { queued[it].reset == (m.reset && m.kind != "send") }
        val at = places.getOrNull(m.index)?.takeIf { queued[it].text == m.text }
            ?: throw RequestFailed("That message isn't queued any more", "conflict")
        var taken: String? = null
        when (m.kind) {
            "edit" -> queued[at] = queued[at].copy(text = m.edit.orEmpty())
            "send" -> {
                val q = queued.removeAt(at)
                append(t.id, data.user(q.text, System.currentTimeMillis()))
            }
            else -> queued.removeAt(at).let { if (it.from == null) taken = it.text }
        }
        update(t.id) { it.copy(queued = queued) }
        return ServerMessage.Ack(null, null, taken, JsonObject(emptyMap()))
    }

    /**
     * Undo, retry, rewind or fork, as the computer does them: undo, retry and rewind cut the
     * transcript back (to before the turn's message) and tell subscribers to load it again.
     */
    private fun turnAction(m: ClientMessage.TurnAction): ServerMessage {
        val tid = m.threadId
        val all = data.items[tid].orEmpty()
        val i = all.indexOfFirst { it.id == m.itemId }
        if (i < 0) throw RequestFailed("That message isn't in this thread any more.", "not_found")
        val t = thread(tid) ?: throw RequestFailed("That thread isn't here any more.", "not_found")
        if (m.action != "fork" && t.runState == dev.trek.mobile.proto.RunState.WORKING) {
            throw RequestFailed("Stop the running turn to ${m.action}.", "bad_request")
        }
        val message = all[i].takeIf { it.kind == "user" }
        when (m.action) {
            "fork" -> {
                // From a turn: everything up to its end (and what it changed). From a message: what came before it.
                var end = if (message != null) i else i + 1
                if (message == null && end < all.size && all[end].kind == "changes") end++
                val id = "t-fork-${++made}"
                val now = System.currentTimeMillis()
                val forked = t.copy(
                    id = id, title = "Fork of ${t.title}", run_state = "idle", needs = null, needs_thread = null, activity = null,
                    working_since = null, section = "inbox", pinned = false, unseen = false, updated_at = now, queued = emptyList(),
                    background = null, background_tasks = null, sub_agents = null,
                )
                data.threads.add(0, forked)
                data.items[id] = all.take(end).filter { !it.isPendingRequest }.toMutableList()
                deliver(ServerMessage.Thread(forked))
                return ServerMessage.Ack(null, id, message?.text, JsonObject(emptyMap()))
            }
            "rewind" -> {
                message ?: throw RequestFailed("Rewind from one of your messages.", "bad_request")
                cut(tid, i)
                rewound(tid, m.restoreFiles)
                return ServerMessage.Ack(null, null, message.text, JsonObject(emptyMap()))
            }
            else -> {
                val start = all.subList(0, i + 1).indexOfLast { it.kind == "user" }
                if (start < 0) throw RequestFailed("This turn didn't start from a message of yours.", "bad_request")
                val text = all[start].text.orEmpty()
                cut(tid, start)
                rewound(tid, m.restoreFiles)
                if (m.action == "retry") {
                    m.model?.let { id ->
                        val label = data.agents.flatMap { it.models }.firstOrNull { it.id == id }?.label
                        update(tid) { it.copy(model = id, model_label = label ?: it.model_label) }
                    }
                    later(tid, 300) {
                        append(tid, data.user(text, System.currentTimeMillis()))
                        working(tid, "Thinking")
                        respond(tid, text)
                    }
                    return ack(tid)
                }
                return ServerMessage.Ack(null, null, text, JsonObject(emptyMap()))
            }
        }
    }

    /** Drops item `at` and everything after it. */
    private fun cut(tid: String, at: Int) {
        data.items[tid]?.let { list -> while (list.size > at) list.removeAt(list.size - 1) }
        update(tid) { it.copy(run_state = "idle", needs = null, activity = null, working_since = null, updated_at = System.currentTimeMillis()) }
    }

    private fun rewound(tid: String, restoreFiles: Boolean) {
        if (restoreFiles) update(tid) { it.copy(additions = it.additions?.let { n -> maxOf(0, n - 12) }, deletions = it.deletions?.let { n -> maxOf(0, n - 3) }) }
        scope.launch {
            delay(50)
            synchronized(lock) { if (started) deliver(ServerMessage.TranscriptReset(tid)) }
        }
    }

    /** One of an agent's own sub-agents was stopped: its row and its parent's at-work card say so. */
    private fun subAgentStopped(tid: String, call: String, link: dev.trek.mobile.proto.SubAgentLink) {
        data.items[tid]?.firstOrNull { it.kind == "tool" && it.call_id == call }?.let {
            replace(tid, it.copy(status = "failed", sub_agent = link, output = "Stopped by the user."))
        }
        update(tid) { t -> t.copy(sub_agents = t.sub_agents?.map { if (it.call_id == call) it.copy(state = "stopped") else it }) }
    }

    private fun act(tid: String, action: ThreadAction): ServerMessage {
        val t = thread(tid) ?: throw RequestFailed("That thread isn't here any more.", "not_found")
        when (action) {
            is ThreadAction.Rename -> update(tid) { it.copy(title = action.title) }
            is ThreadAction.Snooze -> {
                val now = ZonedDateTime.now()
                fun morning(days: Long) = now.plusDays(days).with(LocalTime.of(9, 0)).toInstant().toEpochMilli()
                val at = when (action.preset) {
                    SnoozePreset.HOUR -> now.plusHours(1).toInstant().toEpochMilli()
                    SnoozePreset.THREE_HOURS -> now.plusHours(3).toInstant().toEpochMilli()
                    SnoozePreset.TOMORROW -> morning(1)
                    SnoozePreset.NEXT_WEEK -> morning(7)
                    null -> action.until ?: 0
                }
                if (at <= System.currentTimeMillis()) throw RequestFailed("That time has passed", "bad_request")
                update(tid) { it.copy(snoozed_until = at, section = "snoozed", pinned = false) }
            }
            is ThreadAction.Delete -> {
                val kids = data.threads.filter { it.parent_id == tid }
                if (!action.confirmed) throw RequestFailed(deleteWords(t, kids.size), "conflict")
                for (gone in listOf(tid) + kids.map { it.id }) {
                    turns.remove(gone)?.forEach { it.cancel() }
                    data.threads.removeAll { it.id == gone }
                    data.items.remove(gone)
                    deliver(ServerMessage.ThreadRemoved(gone))
                }
            }
            ThreadAction.DismissInterrupted -> update(tid) { it.copy(cut_short = null, cut_left = it.cut_short != null || it.cut_left) }
            ThreadAction.ResumeInterrupted -> {
                val cut = t.cut_short ?: throw RequestFailed("Nothing to resume.", "conflict")
                update(tid) { it.copy(cut_short = cut.copy(state = "resuming")) }
                later(tid, 900) { working(tid, "Reopening its session") }
            }
            ThreadAction.ResumeAtReset, ThreadAction.CancelResume ->
                update(tid) { it.copy(pause = it.pause?.copy(resume = action == ThreadAction.ResumeAtReset)) }
            ThreadAction.SnoozeUntilReset -> update(tid) { it.copy(snoozed_until = it.pause?.resets_at, section = "snoozed") }
            ThreadAction.TryAgain -> working(tid, "Continuing")
            // Its log is read, then it goes as a message, after the running turn if there is one.
            ThreadAction.SendFailedChecks -> {
                val checks = t.checks ?: throw RequestFailed("Nothing is failing now", "conflict")
                update(tid) { it.copy(checks = checks.copy(sending = true)) }
                later(tid, 1_200) {
                    update(tid) { it.copy(checks = null, needs = null) }
                    val names = checks.failing.joinToString(", ") { "**$it**" }
                    answer(ClientMessage.Send(tid, "CI failed on #${checks.number ?: 0}: $names. Fix it, and push again.", "queue"))
                }
            }
            ThreadAction.DismissFailedChecks -> update(tid) { it.copy(checks = null, needs = null) }
            ThreadAction.EndMuseHour -> update(tid) { it.copy(muse_until = null) }
            is ThreadAction.ContinueOnAccount -> {
                val other = t.pause?.other_account ?: throw RequestFailed("No other account is available.", "conflict")
                if (action.account != other.account) throw RequestFailed("That account is unavailable.", "conflict")
                val waiting = t.queued.firstOrNull()?.text ?: "Carry on."
                update(tid) { it.copy(pause = null, queued = it.queued.drop(1), needs = null) }
                answer(ClientMessage.Send(tid, waiting, null))
            }
            ThreadAction.Pin -> update(tid) { it.copy(pinned = true, section = "pinned") }
            ThreadAction.Unpin, ThreadAction.Unsettle -> update(tid) { it.copy(pinned = false, section = "inbox") }
            ThreadAction.Settle, ThreadAction.Archive -> update(tid) { it.copy(pinned = false, section = "settled") }
            ThreadAction.Wake -> update(tid) { it.copy(snoozed_until = null, section = if (it.section == "snoozed") "inbox" else it.section) }
            ThreadAction.MarkUnread -> update(tid) { it.copy(unseen = true) }
            ThreadAction.RegenerateTitle -> BETTER_TITLES[tid]?.let { title -> later(tid, 1_200) { update(tid) { it.copy(title = title) } } }
            // A quarter of what it held, as a summary.
            ThreadAction.Compact -> update(tid) { t ->
                val c = t.context ?: return@update t
                val used = c.used / 4
                t.copy(context = c.copy(used = used, percent = (used * 100 / maxOf(1, c.window)).toInt()))
            }
            else -> Unit
        }
        return ack(tid)
    }

    /** What a computer says goes with a thread, before it's deleted. */
    private fun deleteWords(t: ThreadSummary, kids: Int): String = listOfNotNull(
        if (t.worktree) "The thread and its transcript are deleted from Trek, and its worktree with them. This can't be undone."
        else "The thread and its transcript are deleted from Trek. This can't be undone.",
        when (kids) { 0 -> null; 1 -> "Its sub-agent is deleted with it."; else -> "Its $kids sub-agents are deleted with it." },
        if (t.worktree) "2 uncommitted changes in the worktree would be lost." else null,
        if (t.worktree) "${t.branch ?: "Its branch"} keeps its 2 commits that main doesn't have." else null,
    ).joinToString(" ")

    private fun ack(threadId: String?) = ServerMessage.Ack(null, threadId, null, JsonObject(emptyMap()))

    private fun newThread(m: ClientMessage.NewThread): ServerMessage {
        val text = uploads.mentioning(m.text, m.files)
        fun said(at: Long) = data.user(text, at, images = m.images.size).also { uploads.keep(it.id, m.images) }
        if (m.study != null) {
            val t = study.start("t-study-${++made}", m, System.currentTimeMillis())
            data.threads.add(0, t)
            deliver(ServerMessage.Thread(t))
            append(t.id, said(t.updated_at))
            respond(t.id, text)
            return ack(t.id)
        }
        val id = "t-new-${++made}"
        val agent = data.agents.firstOrNull { it.key == m.agent } ?: data.agents[0]
        val model = m.model ?: agent.default_model
        if (m.fast && ModelNaming.current(model, agent)?.fast != true) throw RequestFailed("That model has no fast mode.", "bad_request")
        val now = System.currentTimeMillis()
        val title = m.text.lineSequence().first().trim().let { if (it.length > 60) it.take(57).trimEnd() + "…" else it }
        val t = ThreadSummary(
            id = id, title = title, project = data.ref(m.projectId), agent = data.agentRef(agent.key), model = model,
            model_label = data.modelLabel(agent.key, model), run_state = "working", section = "working",
            branch = data.projects.firstOrNull { it.id == m.projectId }?.branch, worktree = m.worktree,
            activity = "Thinking", working_since = now, updated_at = now, effort = m.effort ?: "high", effort_label = effortLabel(m.effort ?: "high"),
            access = m.access ?: "auto-accept-edits", plan = m.plan, fast = m.fast,
        )
        data.threads.add(0, t)
        deliver(ServerMessage.Thread(t))
        append(id, said(now))
        respond(id, text)
        return ack(id)
    }

    private fun answerRequest(m: ClientMessage.Answer): ServerMessage {
        val list = data.items[m.threadId] ?: throw RequestFailed("That thread isn't here any more.", "not_found")
        val item = list.firstOrNull { it.isPendingRequest && it.request_id == m.requestId }
            ?: throw RequestFailed("That request was already answered.", "conflict")
        var allowed = true
        val answered = when (val r = m.response) {
            is AnswerResponse.Approval -> {
                allowed = r.decision != "deny"
                item.copy(state = when (r.decision) { "allow_for_session" -> "allowed_for_session"; "deny" -> "denied"; else -> "allowed" })
            }
            is AnswerResponse.Questions -> item.copy(state = "answered", answers = r.answers)
            is AnswerResponse.Plan -> {
                allowed = r.approve
                item.copy(state = if (r.approve) "approved" else "rejected")
            }
            is AnswerResponse.Secret, is AnswerResponse.Server -> return answerAsk(m)
        }
        replace(m.threadId, answered)
        val tid = m.threadId
        // A sub-agent answered: its parent no longer waits on the user.
        data.threads.firstOrNull { it.id == tid }?.parent_id?.let { parent ->
            update(parent) { p ->
                p.copy(
                    needs = null, needs_thread = null, section = "working",
                    sub_agents = p.sub_agents?.map { if (it.thread_id == tid) it.copy(state = "running") else it },
                )
            }
            data.items[parent].orEmpty().firstOrNull { it.sub_agent?.thread_id == tid }?.let { row ->
                replace(parent, row.copy(status = "running", sub_agent = row.sub_agent?.copy(state = "running", detail = "Running cargo bench")))
            }
        }
        working(tid, if (allowed) "Running" else "Thinking")
        when {
            item.kind == "approval" && allowed -> {
                val run = data.tool("command", "Run", item.detail.orEmpty(), "running")
                append(tid, run)
                if (tid == "t-hazel") later(tid, 2_200) {
                    replace(tid, run.copy(status = "done", output = "Closed #219 and #221."))
                    finish(tid, "I closed both duplicate reports and left the original open.", 3)
                } else if (tid == "t-profile-bench") later(tid, 2_200) {
                    replace(tid, run.copy(status = "done", output = "transcript_scroll/3000  time: [11.8 ms 12.1 ms 12.5 ms]"))
                    finish(tid, "Scrolling 3,000 items takes **12.1 ms** a frame, over the 8.3 ms a 120 Hz screen allows. Most of it is text layout in `thread_view.rs`.", 41)
                } else later(tid, 2_200) {
                    replace(tid, run.copy(status = "done", output = "Applying 0042_add_streak_days… done\n42 applied\n0 pending"))
                    finish(tid, "Migration **0042** is applied. `streak_days` is filled for all 18,204 users, and the user model reads it:\n\n- `User::streak_days` is an `i32`, 0 for a user with no activity\n- 3 new tests cover a gap, a first day and today\n\nNothing else in the database changed.", 214)
                }
            }
            item.kind == "question" -> {
                val picked = (m.response as AnswerResponse.Questions).answers.firstOrNull()?.answer.orEmpty()
                respond(tid, picked.ifEmpty { "your answer" }, after = "Going with **$picked**.")
            }
            item.kind == "plan" && allowed -> respond(tid, "the plan", after = "Starting on step 1: `SettingsV2` with its two groups.")
            else -> later(tid, 1_200) {
                finish(tid, "Understood — I won't do that. I'll stop here; tell me how you'd like to go on.", 4)
            }
        }
        return ack(tid)
    }

    /** A secret given or not, or what a server asked picked or closed, as the computer does it. */
    private fun answerAsk(m: ClientMessage.Answer): ServerMessage {
        val tid = m.threadId
        val t = thread(tid) ?: throw RequestFailed("That thread isn't here any more.", "not_found")
        when (val r = m.response) {
            is AnswerResponse.Secret -> {
                val ask = t.secret?.takeIf { it.request_id == m.requestId } ?: throw RequestFailed("Already answered", "conflict")
                replace(tid, data.notice(DemoSecret.closed(ask.name), id = "r${ask.request_id}"))
                if (r.value != null) append(tid, data.notice(DemoSecret.saved(ask.name)))
                update(tid) { it.copy(secret = null, needs = null) }
                working(tid, "Thinking")
                freeParent(tid)
                later(tid, 1_600) {
                    finish(tid, if (r.value != null) "The key works: all 14 huts have tomorrow's high, low and wind under their pins."
                        else "I'll carry on without it. The pins show “No forecast” until a key is set, and nothing else changes.", 96)
                }
            }
            is AnswerResponse.Server -> {
                val ask = t.server?.takeIf { it.request_id == m.requestId } ?: throw RequestFailed("Already answered", "conflict")
                val picked = ask.form.fields.flatMap { it.choices }.firstOrNull { c ->
                    r.answer?.values?.any { (it as? kotlinx.serialization.json.JsonPrimitive)?.content == c.value } == true
                }
                val no = r.answer == null || picked?.no == true
                replace(tid, data.notice(DemoServerAsk.closed(ask), id = "r${ask.request_id}"))
                append(tid, data.notice(DemoServerAsk.said(ask, if (r.answer == null) "not answered, nothing done" else picked?.shown ?: "answered")))
                update(tid) { it.copy(server = null, needs = null) }
                working(tid, "Thinking")
                later(tid, 2_000) {
                    finish(tid, if (no) "It wasn't sent. The draft is still there if you want to change it." else "Sent. I'll watch for the hut's answer.", 41)
                }
            }
            else -> Unit
        }
        return ack(tid)
    }

    /** A sub-agent answered: its parent no longer waits on the user. */
    private fun freeParent(tid: String) {
        val parent = thread(tid)?.parent_id ?: return
        update(parent) { p ->
            p.copy(needs = null, needs_thread = null, section = "working",
                sub_agents = p.sub_agents?.map { if (it.thread_id == tid) it.copy(state = "running") else it })
        }
    }

    /** The answer [DemoSwitches.stream] puts in, a few words at a time; then the next step, as the iPhone's demo does. */
    private var step = 1
    private fun streamAnswer() {
        val (tid, iid, rest) = data.streaming ?: return
        val item = data.items[tid]?.firstOrNull { it.id == iid } ?: return
        val text = item.text.orEmpty() + (0 until minOf(4, rest.size)).joinToString("") { rest.removeAt(0) }
        val done = rest.isEmpty()
        replace(tid, item.copy(text = text, streaming = !done))
        if (!done) return later(tid, 50) { streamAnswer() }
        data.streaming = null
        finish(tid, "That's step $step done.", 30)
        later(tid, 2_000) {
            step++
            append(tid, data.user("Step $step: carry on", System.currentTimeMillis()))
            working(tid, "Writing the answer")
            val next = data.assistant("", streaming = true)
            append(tid, next)
            data.streaming = Triple(tid, data.items[tid]!!.last().id, DemoStream.tokens(DemoStream.answer(step)))
            streamAnswer()
        }
    }

    /** The visualizations thread's last answer arrives a few characters at a time, its chart drawing in as it comes. */
    private fun streamViz(tid: String) {
        val (iid, rest) = data.vizStream ?: return
        val item = data.items[tid]?.firstOrNull { it.id == iid } ?: return
        if (rest.isEmpty()) return
        val text = item.text.orEmpty() + rest.removeAt(0)
        val done = rest.isEmpty()
        replace(tid, item.copy(text = text, streaming = !done))
        if (done) {
            data.vizStream = null
            append(tid, data.turnEnd(9, System.currentTimeMillis()))
            turns.remove(tid)
            update(tid) { it.copy(run_state = "idle", activity = null, working_since = null) }
        } else {
            later(tid, 90) { streamViz(tid) }
        }
    }

    /** A short turn: a thought, a look around, then an answer. */
    private fun respond(tid: String, text: String, after: String? = null) {
        study.reply(tid)?.let { tutor -> return later(tid, 1_600) { finish(tid, tutor, 3) } }
        val said = Quote.split(text).words
        later(tid, 1_000) {
            append(tid, data.reasoning("The user wants: ${said.take(80)}. Let me look at the relevant code first."))
            update(tid) { it.copy(activity = "Reading files") }
        }
        later(tid, 2_000) {
            val word = said.split(' ').firstOrNull { it.length > 3 }?.trim('.', ',', '?', '!') ?: "todo"
            append(tid, data.tool("search", "Search", "\"$word\" in src/"))
            append(tid, data.tool("read", "Read", "src/lib.rs"))
        }
        later(tid, 3_600) {
            val reply = (after?.let { "$it\n\n" } ?: "") +
                "I've read through `src/lib.rs` and the change is small:\n\n- Keep the public API as it is\n- Move the check into the helper\n- Add a test for the edge case\n\nI'll make the edit now and run the tests."
            finish(tid, reply, 4)
        }
    }

    private fun finish(tid: String, text: String, took: Int) {
        integrations.finished(tid, text)
        append(tid, data.assistant(text))
        append(tid, data.turnEnd(took, System.currentTimeMillis()))
        turns.remove(tid)
        update(tid) {
            it.copy(
                run_state = "idle", activity = null, working_since = null, needs = null, unseen = true,
                section = if (it.section == "working") "inbox" else it.section,
            )
        }
    }

    private fun working(tid: String, activity: String) {
        update(tid) {
            it.copy(
                run_state = "working", needs = null, cut_short = null, cut_left = false, pause = null, offline_wait = null, activity = activity, working_since = System.currentTimeMillis(),
                section = if (it.pinned) "pinned" else "working",
            )
        }
    }

    /** Runs `step` on the demo's lock after `ms`, unless the thread's turn is stopped first. */
    private fun later(tid: String, ms: Long, step: () -> Unit) {
        val job = scope.launch {
            delay(ms)
            synchronized(lock) { if (started) step() }
        }
        turns.getOrPut(tid) { mutableListOf() }.add(job)
    }

    private fun thread(id: String): ThreadSummary? = data.threads.firstOrNull { it.id == id }

    private fun seqOf(tid: String): Long = data.items[tid].orEmpty().maxOfOrNull { it.seq } ?: 0

    private fun append(tid: String, item: Item) {
        val placed = item.copy(seq = data.nextSeq())
        data.items.getOrPut(tid) { mutableListOf() }.add(placed)
        deliver(ServerMessage.ItemUpdate(tid, placed))
        update(tid) { it.copy(updated_at = System.currentTimeMillis()) }
    }

    /** A changed item keeps its place and id, with a newer seq. */
    private fun replace(tid: String, item: Item) {
        val list = data.items[tid] ?: return
        val i = list.indexOfFirst { it.id == item.id }
        if (i < 0) return
        val placed = item.copy(seq = data.nextSeq())
        list[i] = placed
        deliver(ServerMessage.ItemUpdate(tid, placed))
    }

    private fun update(tid: String, change: (ThreadSummary) -> ThreadSummary) {
        val i = data.threads.indexOfFirst { it.id == tid }
        if (i < 0) return
        data.threads[i] = change(data.threads[i])
        // A sub-agent's row is no list's: it goes as an unlisted row.
        val t = data.threads[i]
        deliver(if (t.parent_id == null && t.id !in data.sideOf) ServerMessage.Thread(t) else ServerMessage.Unlisted(t))
    }

    private fun deliver(m: ServerMessage) = listener.onMessage(m)

    companion object {
        const val ID = "demo-mac"
        const val NAME = "Sam’s MacBook Pro"
        const val ADDRESS = "demo"
        const val VERSION = "0.3.2"

        /** A second demo computer, on Windows, with the same threads (`-TrekDemoPC` on the iPhone). */
        const val PC = "demo-pc"
        const val PC_NAME = "Studio PC"
        val FEATURES = listOf(
            "bot_chats", "turn_diff", "tool_output", "resume_interrupted", "limit_actions", "continue_on_account", "agent_sign_in",
            "queue_action", "consult", "search", "sub_agents", "sub_agent_view", "snooze", "mark_unread", "delete", "regenerate_title", "bots", "study",
            "card_actions", "uploads", "attachment", "basecamp_v2", "use_reset", "media", "note_images", "note_files",
            "diff_viewed", "secret_answer", "server_answer", "connections", "rules", "side_chat", "switch_preview",
            "queue_send", "turn_preview", "background", "compact_offer", AppUpdate.FEATURE,
            "approval_about", "usage_accounts", "stay_reachable", "turn_sign_in", "fast", "basecamp_waits", "last_selected",
            Feature.FAILED_CHECKS, Feature.CONTEXT_CARD, Feature.BOT_SETUP, Feature.MACHINES, Feature.PULL_REQUESTS,
        )

        private val BETTER_TITLES = mapOf(
            "t-flaky" to "Add streak days to users", "t-ratelimit" to "Rate-limit logins per IP and account",
            "t-worktree" to "What the worktree cleanup deletes", "t-glass" to "Liquid Glass tab bar over the map",
        )
    }
}
