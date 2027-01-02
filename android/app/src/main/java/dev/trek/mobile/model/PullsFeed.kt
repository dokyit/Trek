package dev.trek.mobile.model

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ClosePullRequests
import dev.trek.mobile.proto.GetPullRequests
import dev.trek.mobile.proto.Pull
import dev.trek.mobile.proto.PullChange
import dev.trek.mobile.proto.PullList
import dev.trek.mobile.proto.PullProblem
import dev.trek.mobile.proto.ServerMessage
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** What the page of a computer's pull requests shows now. */
data class HeldPulls(
    val list: PullList? = null,
    /** Why the last ask failed, while it stands. */
    val failed: String? = null,
    /** An ask is on its way, or the computer is asking GitHub. */
    val asking: Boolean = false,
    /** The project picked in the page's menu (the computer's own id for it). Null: all. */
    val project: String? = null,
) {
    val reading: Boolean get() = asking || list?.status?.reading == true

    /** Those that need the user, in the computer's order: each for its own state, whatever it's stacked with. */
    val needs: List<Pull> = list?.pulls.orEmpty().filter { it.needs_you }

    /** The projects these are from. */
    val projects: Set<String> = needs.mapTo(LinkedHashSet()) { it.project_id }

    /** The picked project, while there's more than one to pick from and it's one of them. */
    val picked: String? = project?.takeIf { projects.size > 1 && it in projects }

    /** What the page lists: those that need the user, or the picked project's. */
    val shown: List<Pull> = if (picked == null) needs else needs.filter { it.project_id == picked }

    /** Nothing has been read yet, and nothing says it can't be. */
    val waits: Boolean get() {
        val status = list?.status ?: return true
        return needs.isEmpty() && status.read_at == null && !status.no_projects && status.problems.isEmpty()
    }

    /** Nothing is known of what there is, so an empty page says why ([problems]), not that nothing needs the user. */
    val blocked: Boolean get() {
        val status = list?.status ?: return false
        return status.no_projects || status.read_at == null || status.problems.any { it.project_ids.isEmpty() }
    }

    /**
     * When the list is from, where that isn't now: the computer is away, GitHub couldn't be read for
     * some of it, or it's been a while.
     */
    fun from(connected: Boolean, now: Long): Long? {
        val read = list?.status?.read_at ?: return null
        // (What there's no access to is gone from the list.)
        val held = list.status.problems.any { p ->
            p.why != "no_access" && p.why != "not_asked" && (p.project_ids.isEmpty() || p.project_ids.any(projects::contains))
        }
        return read.takeIf { !connected || held || now - read > FRESH_MS }
    }

    /** A line for each thing that couldn't be read. [computer]: its name, where there are several. [name]: a project's. */
    fun problems(computer: String?, clock: (Long) -> String, name: (String) -> String?): List<String> {
        val status = list?.status ?: return emptyList()
        if (status.no_projects) return listOf("None of your projects is on GitHub.")
        return status.problems.map { it.said(computer, clock, name) }
    }

    private fun PullProblem.said(computer: String?, clock: (Long) -> String, name: (String) -> String?): String {
        val names = project_ids.mapNotNull(name)
        val of = when (names.size) {
            0 -> "your projects"
            1 -> names[0]
            2 -> "${names[0]} and ${names[1]}"
            else -> "${names[0]} and ${names.size - 1} more"
        }
        return when (why) {
            "signed_out" -> if (names.isNotEmpty()) "GitHub isn't signed in for $of." else "GitHub isn't signed in on ${computer ?: "your computer"}. Run gh auth login there."
            "no_gh" -> "Trek needs the GitHub CLI on ${computer ?: "your computer"}: cli.github.com."
            "no_access" -> "Your GitHub account can't see $of."
            "offline" -> "${computer ?: "Your computer"} can't reach GitHub."
            "limited" -> until?.let { "GitHub asked Trek to wait until ${clock(it)}." } ?: "GitHub asked Trek to wait a while."
            "not_asked" -> "Not read, too many projects: $of."
            else -> "Couldn't read everything in $of from GitHub."
        }
    }

    companion object {
        /** How long a list stands for now: past this it says from when it is. */
        const val FRESH_MS = 10 * 60_000L
    }
}

/**
 * A computer's pull requests, one list for the app's run. Asked for when the page comes up; from
 * then on the computer sends what changes, until the page closes (or the connection goes: then it's
 * asked for again). The iPhone's `PullsFeed`.
 */
class PullsFeed(private val scope: CoroutineScope, private val ask: suspend (ClientMessage) -> ServerMessage) {
    private val _held = MutableStateFlow(HeldPulls())
    val held: StateFlow<HeldPulls> = _held.asStateFlow()

    private val lock = Any()
    private var showing = 0
    private var asking = 0
    /** The asks sent, and the last of them whose answer is the list: answers may come in any order. */
    private var sent = 0
    private var answered = 0
    /** The last ask sent before a list came without one: its answer may be older than that list. */
    private var before = 0
    /** What changed while the whole list was on its way: the answer and it come by different ways, so either may be first. */
    private val waiting = mutableListOf<PullChange>()

    fun pick(project: String?) = _held.update { it.copy(project = project) }

    /** The page is up and the computer is there: asks, and lets go as this ends. */
    suspend fun run() {
        synchronized(lock) { showing++ }
        // Also when an answer is on its way: the page may have been closed on the computer since.
        load(opens = true)
        try {
            awaitCancellation()
        } finally {
            // (Gone with the connection, there's nobody to tell, and nothing to.)
            if (synchronized(lock) { --showing } == 0) send { runCatching { ask(ClosePullRequests) } }
        }
    }

    /**
     * Goes out at once, as far as the connection's own queue, which keeps the order: a page that's
     * closed and opened again is open on the computer too.
     */
    private fun send(what: suspend CoroutineScope.() -> Unit) = scope.launch(start = CoroutineStart.UNDISPATCHED, block = what)

    /** The whole list. [again]: GitHub is looked at again too. [opens]: the page comes up. */
    fun load(again: Boolean = false, opens: Boolean = false) {
        val mine = synchronized(lock) {
            if (asking > 0 && !again && !opens) return
            asking++
            ++sent
        }
        _held.update { it.copy(asking = true, failed = null) }
        send {
            var list: PullList? = null
            var failed: String? = null
            try {
                list = (ask(GetPullRequests(again)) as? ServerMessage.Reply)?.let { PullList.of(it.raw) }
                if (list == null) failed = "The computer answered in a way this app can't read. Update Trek on both."
            } catch (e: RequestFailed) {
                failed = e.message
            } finally {
                synchronized(lock) {
                    asking--
                    val held = waiting.toList().also { waiting.clear() }
                    val newest = mine > answered
                    if (newest && list != null) answered = mine
                    val older = mine <= before
                    _held.update {
                        if (newest) it.copy(list = list?.takeUnless { l -> older && l.rev < (it.list?.rev ?: 0) } ?: it.list, failed = failed, asking = asking > 0) else it.copy(asking = asking > 0)
                    }
                    held.forEach(::take)
                }
            }
        }
    }

    /** What the computer sends by itself: a change, or the whole list in place of too many. */
    fun heard(m: ServerMessage.Reply) {
        when (m.type) {
            "pull_requests" -> PullList.of(m.raw)?.let { list ->
                synchronized(lock) {
                    before = sent
                    _held.update { it.copy(list = list, failed = null) }
                }
            }
            "pull_requests_changed" -> PullChange.of(m.raw)?.let(::take)
        }
    }

    private fun take(change: PullChange) {
        synchronized(lock) {
            if (asking > 0) {
                waiting += change
                return
            }
            when (val taken = _held.value.list?.take(change)) {
                is PullList.Taken.Applied -> _held.update { it.copy(list = taken.list, failed = null) }
                PullList.Taken.Known -> Unit
                // Nobody looks at it any more: the next opening asks for the whole.
                PullList.Taken.Lost, null -> if (showing > 0) load()
            }
        }
    }
}
