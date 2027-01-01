package dev.trek.mobile.model

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ClosePullRequests
import dev.trek.mobile.proto.GetPullRequests
import dev.trek.mobile.proto.PullChange
import dev.trek.mobile.proto.PullList
import dev.trek.mobile.proto.PullProblem
import dev.trek.mobile.proto.ServerMessage
import kotlinx.coroutines.CoroutineScope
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

    /** Nothing has been read yet, and nothing says it can't be. */
    val waits: Boolean get() {
        val l = list ?: return true
        return l.pulls.isEmpty() && l.status.read_at == null && !l.status.no_projects && l.status.problems.isEmpty()
    }

    /**
     * When the list is from, where that isn't now: the computer is away, GitHub couldn't be asked,
     * or it's been a while.
     */
    fun from(connected: Boolean, now: Long): Long? {
        val read = list?.status?.read_at ?: return null
        val held = list.status.problems.any { it.why == "offline" || it.why == "limited" }
        return read.takeIf { !connected || held || now - read > FRESH_MS }
    }

    /** Nothing can be read at all: the GitHub CLI isn't there (`no_gh`) or has no login (`signed_out`). */
    val closedDoor: String? get() = list?.takeIf { it.pulls.isEmpty() }?.status?.problems?.firstOrNull { it.why == "no_gh" || it.why == "signed_out" && it.project_ids.isEmpty() }?.why

    /** A line for each thing that couldn't be read, over the list. [name]: a project's. */
    fun problems(host: String, clock: (Long) -> String, name: (String) -> String?): List<String> =
        if (closedDoor != null) emptyList() else list?.status?.problems.orEmpty().map { it.said(host, clock, name) }

    private fun PullProblem.said(host: String, clock: (Long) -> String, name: (String) -> String?): String {
        val names = project_ids.mapNotNull(name)
        val of = when (names.size) {
            0 -> "your projects"
            1 -> names[0]
            2 -> "${names[0]} and ${names[1]}"
            else -> "${names[0]} and ${names.size - 1} more"
        }
        return when (why) {
            "signed_out" -> if (names.isNotEmpty()) "The GitHub CLI on $host isn't signed in for $of." else "The GitHub CLI isn't signed in on $host. Run gh auth login in a terminal there."
            "no_gh" -> "Trek needs the GitHub CLI on $host to read pull requests."
            "no_access" -> "The GitHub account on $host can't see $of."
            "offline" -> "$host can't reach GitHub."
            "limited" -> until?.let { "GitHub asked Trek to wait until ${clock(it)}." } ?: "GitHub asked Trek to wait a while."
            "not_asked" -> "Not read, as there are too many projects: $of."
            else -> "Couldn't read $of from GitHub."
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
            if (synchronized(lock) { --showing } == 0) scope.launch { runCatching { ask(ClosePullRequests) } }
        }
    }

    /** The whole list. [again]: GitHub is looked at again too. [opens]: the page comes up. */
    fun load(again: Boolean = false, opens: Boolean = false) {
        synchronized(lock) {
            if (asking > 0 && !again && !opens) return
            asking++
        }
        _held.update { it.copy(asking = true, failed = null) }
        scope.launch {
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
                    _held.update { it.copy(list = list ?: it.list, failed = failed, asking = asking > 0) }
                    held.forEach(::take)
                }
            }
        }
    }

    /** What the computer sends by itself: a change, or the whole list in place of too many. */
    fun heard(m: ServerMessage.Reply) {
        when (m.type) {
            "pull_requests" -> PullList.of(m.raw)?.let { list -> _held.update { it.copy(list = list) } }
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
                is PullList.Taken.Applied -> _held.update { it.copy(list = taken.list) }
                PullList.Taken.Known -> Unit
                // Nobody looks at it any more: the next opening asks for the whole.
                PullList.Taken.Lost, null -> if (showing > 0) load()
            }
        }
    }
}
