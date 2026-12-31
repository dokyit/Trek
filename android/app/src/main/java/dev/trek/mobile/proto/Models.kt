package dev.trek.mobile.proto

import kotlinx.serialization.Serializable

// The shapes of protocol v1 (docs/MOBILE.md, "Wire protocol"). Enumerations stay strings, so a value
// this app doesn't know reads as "other" where it's shown rather than failing the message.

@Serializable
data class HostInfo(val id: String, val name: String, val version: String? = null)

@Serializable
data class ProjectRef(
    val id: String = "",
    val name: String = "No project",
    val hue: Int = 212,
    val monogram: String = "",
    /** The icon chosen for it on the computer, by hash; null: the monogram. */
    val icon: String? = null,
) {
    /** No project: the computer's "none" (an empty id, or one ending in ":"). Shows nothing. */
    val isNone: Boolean get() = id.isEmpty() || id.endsWith(":")
}

@Serializable
data class AgentRef(
    val key: String = "",
    val name: String = "",
    val logo: String? = null,
    /** An added agent's own icon, by hash. */
    val icon: String? = null,
)

@Serializable
data class Needs(val kind: String = "approval", val text: String = "")

@Serializable
data class SubAgent(
    val agent: AgentRef? = null,
    val model: String? = null,
    val title: String = "",
    val state: String = "running",
    val since: Long? = null,
    val thread_id: String? = null,
    /** For one of the agent's own: the call that started it, which `sub_agent` opens. */
    val call_id: String? = null,
) {
    val running: Boolean get() = state == "running" || state == "needs_you"
}

@Serializable
data class OtherAccount(val account: String? = null, val label: String)

@Serializable
data class LimitPause(
    val resets_at: Long? = null, val resume: Boolean = false, val wrapped: Boolean = false,
    val cleared: Boolean? = null, val other_account: OtherAccount? = null,
)

/** A turn cut off when Trek closed, as the computer's offer to resume it has it. */
@Serializable
data class CutShort(
    /** offered, resuming or failed. */
    val state: String = "offered",
    /** How its agent comes back: "Reopens its Claude Code session". */
    val how: String = "",
    /** It was waiting on the user, not working: it comes back waiting. */
    val waiting: Boolean = false,
    val asked: String? = null,
    /** Why the last resume failed. */
    val why: String? = null,
)

/** A pull request a thread opened is failing, not dealt with yet (`failed_checks`). */
@Serializable
data class FailingChecks(
    val url: String = "",
    val number: Int? = null,
    val failing: List<String> = emptyList(),
    val bar: Boolean = false,
    val stopped: Boolean = false,
    val sending: Boolean = false,
    val auto: Boolean = false,
)

/** When the computer tries a turn the network failed again (ms); null: it is trying now. */
@Serializable
data class OfflineWait(val retries_at: Long? = null)

/** A folder's git state in a row: files not committed, commits not pushed and not pulled, its default branch. */
@Serializable
data class GitSummary(
    val changed: Int = 0,
    val ahead: Int = 0,
    val behind: Int = 0,
    val default_branch: String? = null,
)

@Serializable
data class ThreadSummary(
    val id: String,
    val title: String = "",
    val project: ProjectRef? = null,
    val agent: AgentRef = AgentRef(),
    val model: String? = null,
    val model_label: String? = null,
    val run_state: String = "idle",
    val needs: Needs? = null,
    val needs_thread: String? = null,
    val section: String = "inbox",
    val unseen: Boolean = false,
    val pinned: Boolean = false,
    val branch: String? = null,
    val worktree: Boolean = false,
    /** In a worktree: the branch it started from and merges into ([branch] is the worktree's). */
    val base: String? = null,
    val activity: String? = null,
    val step: String? = null,
    val working_since: Long? = null,
    val updated_at: Long = 0,
    val additions: Int? = null,
    val deletions: Int? = null,
    val snoozed_until: Long? = null,
    val sub_agents: List<SubAgent>? = null,
    val busy_in_background: Boolean? = null,
    val background: List<String>? = null,
    /** Its folder's git state, as last read. */
    val git: GitSummary? = null,
    val parent_id: String? = null,
    val effort: String? = null,
    val effort_label: String? = null,
    /** `background` in full: each task's last line, and what can be read and stopped (feature `background`). */
    val background_tasks: List<BackgroundTask>? = null,
    /** Its last turn was cut off when Trek closed, and that isn't dealt with yet. */
    val cut_short: CutShort? = null,
    val cut_left: Boolean = false,
    val pause: LimitPause? = null,
    val started_by: String? = null,
    val continued_from: String? = null,
    /** A pull request it opened is failing. */
    val checks: FailingChecks? = null,
    /** Follow-ups held for after the running turn, in order (feature `queue_action`). */
    val queued: List<Queued> = emptyList(),
    /** Messages waiting to be read within this turn, in the computer's order. */
    val steers: List<Steer> = emptyList(),
    /** How full its context window is, and what it costs: sent once the thread has been opened. */
    val context: ContextUse? = null,
    val cost: Cost? = null,
    /** supervised · auto-accept-edits · auto · full-access; null reads as auto-accept-edits. */
    val access: String? = null,
    /** Plan mode: the agent plans before it changes anything. */
    val plan: Boolean = false,
    /** It waits for a secret its agent asked for (feature `secret_answer`). */
    val secret: SecretAsk? = null,
    /** A server its agent called asks the person something first (feature `server_answer`). */
    val server: ServerAsk? = null,
    /** A move to another agent waits for its next message (feature `switch_preview`). */
    val pending_switch: PendingSwitch? = null,
    /** Large and idle: compacting would help once its prompt cache has gone (feature `compact_offer`). */
    val compact_offer: CompactOffer? = null,
    /** It works in its model's fast mode (feature `fast`). */
    val fast: Boolean = false,
    /** Its last turn failed because its agent's login is gone (feature `turn_sign_in`). */
    val sign_in: TurnSignIn? = null,
    /** Another thread edits its folder too. */
    val shares_folder: Boolean = false,
    /** The network failed its turn, and the computer tries again by itself. */
    val offline_wait: OfflineWait? = null,
    /** Until when Muse messages it without asking (ms). */
    val muse_until: Long? = null,
) {
    val runState: RunState get() = RunState.of(run_state)

    /** The sign-in its last error asks for, where its computer ([features]) opens one when asked. Not while it works. */
    fun offeredSignIn(features: Collection<String>): TurnSignIn? =
        sign_in?.takeIf { Feature.TURN_SIGN_IN in features && Feature.AGENT_SIGN_IN in features && runState != RunState.WORKING }

    val sectionKind: Section get() = Section.of(section)

    /**
     * It waits on the user: an approval, a question, a plan, a limit, or it failed. A settled
     * failure is history, as in the computer's own count.
     */
    val waitsOnYou: Boolean
        get() = sectionKind != Section.SETTLED && (needs != null || runState == RunState.NEEDS_YOU || runState == RunState.FAILED)

    /** Sub-agents of its own at work right now (the row's pill counts these). */
    val runningSubAgents: List<SubAgent> get() = sub_agents.orEmpty().filter { it.running }

    /** Its turn is over but it still waits on what it started (the Mac's "Waiting"). */
    val waitsInBackground: Boolean
        get() = busy_in_background ?: (runState == RunState.IDLE && needs == null && runningSubAgents.isNotEmpty())

    /** Working, or waiting on what it started: the Mac counts both as at work. */
    val atWork: Boolean get() = runState == RunState.WORKING || waitsInBackground

    /**
     * What its agent left running in the background (a command, a dev server, a watcher), turn or
     * no turn. From a computer that sends only their titles, tasks that can't be opened or stopped.
     */
    val backgroundWork: List<BackgroundTask>
        get() = background_tasks?.takeIf { it.isNotEmpty() }
            ?: background.orEmpty().mapIndexed { n, title -> BackgroundTask("${BackgroundTask.TITLE_ONLY}$n", "shell", title) }

    /** Something of its own still runs in the background. */
    val runsInBackground: Boolean get() = !background_tasks.isNullOrEmpty() || !background.isNullOrEmpty()

    /** Its turn is over and nothing waits on the user, but a command it started runs on. */
    val onlyRunsInBackground: Boolean get() = runsInBackground && !atWork && !waitsOnYou

    /** Kept out of the quiet threads: it waits, works, has something running, or was cut short. */
    val isActive: Boolean
        get() = waitsOnYou || atWork || runningSubAgents.isNotEmpty() || runsInBackground || cut_short != null
}

/** Something a thread's agent runs in the background: a dev server, a watcher. */
@Serializable
data class BackgroundTask(
    val id: String,
    /** shell · monitor · other. */
    val kind: String = "other",
    /** The command, or what it is. */
    val title: String = "",
    /** The last line it printed, as last read. */
    val line: String? = null,
    /** When Trek first heard of it (ms). */
    val since: Long? = null,
    /** Its output can be read while it runs (`background_output`). */
    val readable: Boolean = false,
    /** The agent can stop it (`stop_background`). */
    val stoppable: Boolean = false,
    /** Asked to stop, not gone yet. */
    val stopping: Boolean = false,
) {
    /** Known only by its title (an older computer's row): nothing to open or stop. */
    val titleOnly: Boolean get() = id.startsWith(TITLE_ONLY)

    companion object {
        /** The id of a task known only by its title. */
        const val TITLE_ONLY = "title:"
    }
}

@Serializable
data class ContextUse(val used: Long = 0, val window: Long = 0, val percent: Int = 0)

/** The sign-in to offer under a thread's last error: `label` on its button, `hint` the end of the error's text that says the same. */
@Serializable
data class TurnSignIn(val agent: String = "", val label: String = "", val hint: String = "") {
    /** [error] without its hint, unless nothing else would be left of it. */
    fun without(error: String): String =
        if (hint.isEmpty() || !error.endsWith(hint)) error else error.dropLast(hint.length).trim().ifEmpty { error }
}

/** A large idle thread compacting would help once its prompt cache has gone: the Compact chip. */
@Serializable
data class CompactOffer(
    val used: Long = 0,
    val window: Long = 0,
    /** When the thread last did anything (ms): a dismissal holds until it's active again. */
    val last_active: Long = 0,
    /** When its prompt cache goes (ms): the chip shows from then on. */
    val lapses_at: Long = 0,
    /** Why, in the computer's words. */
    val why: String = "",
) {
    /** The chip is up at [now]: the cache has gone, and it wasn't dismissed since the thread was last active. */
    fun shows(now: Long, dismissed: Long?): Boolean = now >= lapses_at && dismissed != last_active
}

/** What a thread costs: `billing` plan · metered · local; `label` is the figure ("≈ $1.84 at API prices"). */
@Serializable
data class Cost(
    val label: String = "",
    val billing: String? = null,
    val plan: String? = null,
    val detail: String? = null,
    val cached: String? = null,
    val cached_detail: String? = null,
)

enum class RunState {
    IDLE, WORKING, NEEDS_YOU, FAILED;

    companion object {
        fun of(s: String) = when (s) {
            "working" -> WORKING
            "needs-you" -> NEEDS_YOU
            "failed" -> FAILED
            else -> IDLE
        }
    }
}

enum class Section {
    PINNED, INBOX, WORKING, SNOOZED, SETTLED;

    companion object {
        fun of(s: String) = when (s) {
            "pinned" -> PINNED
            "working" -> WORKING
            "snoozed" -> SNOOZED
            "settled" -> SETTLED
            else -> INBOX
        }
    }
}

/** A follow-up the computer holds for after the running turn. */
@Serializable
data class Queued(val text: String = "", val images: Int = 0, val from: String? = null, val reset: Boolean = false)

/** Older computers also show a message briefly after it's been read. */
@Serializable
data class Steer(
    val text: String,
    val says: String,
    val images: Int = 0,
    val read: Boolean = false,
    val send_now: Boolean = false,
) {
    /** The computer matches the full text it sent, even when only the first line is visible. */
    fun readNow(threadId: String) = ClientMessage.QueueAction(threadId, 0, false, text, "read_now")
}

@Serializable
data class ProjectSummary(
    val id: String,
    val name: String = "",
    val hue: Int = 212,
    val monogram: String = "",
    val branch: String? = null,
    val is_repo: Boolean = false,
    val icon: String? = null,
) {
    val ref: ProjectRef get() = ProjectRef(id, name, hue, monogram, icon)
}

@Serializable
data class ModelOption(
    val id: String,
    val label: String = "",
    val efforts: List<String> = emptyList(),
    /** It has a fast mode (feature `fast`). */
    val fast: Boolean = false,
)

@Serializable
data class AgentOption(
    val key: String,
    val name: String = "",
    val default_model: String? = null,
    val models: List<ModelOption> = emptyList(),
    val logo: String? = null,
    /** As [AgentRef.icon]. */
    val icon: String? = null,
    /** Which account runs this agent when the service has several. */
    val account: String? = null,
    /** Require a choice before starting a new thread. */
    val unchosen: Boolean = false,
)

@Serializable
data class QuestionOption(val label: String, val description: String? = null)

@Serializable
data class Question(
    val header: String? = null,
    val question: String = "",
    val options: List<QuestionOption> = emptyList(),
    val multi: Boolean = false,
    val secret: Boolean = false,
)

@Serializable
data class QA(val question: String = "", val answer: String = "")

@Serializable
data class ChangedFile(
    val path: String = "",
    val status: String = "modified",
    val from: String? = null,
    val added: Int = 0,
    val removed: Int = 0,
    val binary: Boolean = false,
)

/**
 * One transcript item. Kinds share one flat shape (each kind uses its own fields), so an item of a
 * kind this app doesn't draw still decodes and shows as "Update Trek on this phone to see this".
 */
@Serializable
data class Item(
    val id: String,
    val seq: Long = 0,
    val at: Long? = null,
    val kind: String,
    val text: String? = null,
    val images: Int? = null,
    val streaming: Boolean? = null,
    /** A user item that isn't a prompt (a command Trek answered, a typed answer). */
    val aside: Boolean? = null,
    // tool
    val call_id: String? = null,
    val tool: String? = null,
    val title: String? = null,
    val detail: String? = null,
    val status: String? = null,
    val output: String? = null,
    val output_len: Long? = null,
    val added: Int? = null,
    val removed: Int? = null,
    // requests
    val request_id: String? = null,
    val state: String? = null,
    val questions: List<Question>? = null,
    val answers: List<QA>? = null,
    val markdown: String? = null,
    val session_label: String? = null,
    /** An approval asked about every time: by a rule of the user's ("…"), or by Trek itself. */
    val asked_by: String? = null,
    val asked_by_trek: Boolean? = null,
    /** The rule an approval's "Always allow…" would add (feature `rules`). */
    val always_allow: RuleDraft? = null,
    // turn_end, limit, handoff
    val took_secs: Int? = null,
    val resets_at: Long? = null,
    val from: String? = null,
    val to: String? = null,
    // A tool or a linked turn can be interrupted even with a legacy "done" status.
    val interrupted: Boolean = false,
    // thread_link
    val open: Boolean = true,
    val agent: AgentRef? = null,
    val link: String? = null,
    val thread_id: String? = null,
    // changes
    val files: List<ChangedFile>? = null,
    // card: a pull request, workflow run or release the agent follows
    @Serializable(with = RemoteCardSerializer::class) val card: RemoteCard? = null,
    /** A tool call that sent out a sub-agent: shown as a row of its own, never folded with steps. */
    val sub_agent: SubAgentLink? = null,
    /** What an approval's agent says the command is for (feature `approval_about`). */
    val about: String? = null,
) {
    val isPendingRequest: Boolean
        get() = (kind == "approval" || kind == "question" || kind == "plan") && state == "pending"
}

@Serializable
data class SubAgentLink(
    val agent: AgentRef? = null,
    val label: String = "",
    val detail: String? = null,
    val state: String = "running",
    val thread_id: String? = null,
    /** When it started, while it runs; how long it took, once done. */
    val since: Long? = null,
    val took_secs: Int? = null,
)

/** What the Mac knows how to answer: approval, questions or plan. */
sealed interface AnswerResponse {
    /** `decision`: allow · allow_for_session · deny. `read`: the whole request was there to read. */
    data class Approval(val decision: String, val read: Boolean) : AnswerResponse
    data class Questions(val answers: List<QA>) : AnswerResponse
    data class Plan(val approve: Boolean, val feedback: String?) : AnswerResponse
    /** A secret the agent asked for; null declines. It goes only over an encrypted link. */
    class Secret(val value: String?) : AnswerResponse {
        // Never in a log line or a test's failure.
        override fun toString() = "Secret(…)"
    }
    /** What was picked or filled in on a server's card, by the server's names; null closes it. */
    data class Server(val answer: kotlinx.serialization.json.JsonObject?) : AnswerResponse
}

/**
 * Other models to ask before the agent answers: `with` as "agent/model/effort", `style` advise,
 * discuss or arena, then the agent implements or reports. Kept on the phone until the next send.
 */
data class Consult(val with: List<String> = emptyList(), val style: String = "advise", val implement: Boolean = true)

/** The four ways a thread may act on its own, quietest first. */
enum class Access(val wire: String, val label: String, val short: String, val help: String) {
    Supervised("supervised", "Supervised", "Supervised", "Asks before every edit and command"),
    AcceptEdits("auto-accept-edits", "Auto-accept edits", "Accept edits", "Applies file edits; asks before commands"),
    Auto("auto", "Auto", "Auto", "Works on its own; checks before risky actions"),
    Full("full-access", "Full access", "Full access", "No prompts and no sandbox");

    companion object {
        /** No value reads as auto-accept edits, as on the computer. */
        fun of(wire: String?): Access = entries.firstOrNull { it.wire == wire } ?: AcceptEdits
    }
}

/** An effort in words: "Low", "Medium", "High", "Extra high". */
fun effortLabel(effort: String): String = when (effort) {
    "xhigh" -> "Extra high"
    else -> effort.replaceFirstChar { it.uppercase() }
}
