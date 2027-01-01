package dev.trek.mobile.proto

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.put

// The pull requests of the projects this phone is shown (feature `pull_requests`;
// `crates/trek-remote/src/protocol/pull_requests.rs`), to look at and to open. Nothing here acts on
// one: the card in its thread does. The iPhone's PullRequestsProtocol.swift.
//
// The computer decides what needs the user, the order and the stacks, so every device says the
// same. Titles, branches, names of people and of checks are someone else's words: shown as plain
// text, never as markup.

/** Where a pull request stands. A word this app doesn't know reads as open, and nothing more. */
@Serializable enum class PullState {
    @SerialName("merged") MERGED,
    @SerialName("closed") CLOSED,
    @SerialName("draft") DRAFT,
    @SerialName("needs_review") NEEDS_REVIEW,
    @SerialName("conflicts") CONFLICTS,
    @SerialName("failing") FAILING,
    @SerialName("changes_requested") CHANGES_REQUESTED,
    @SerialName("running") RUNNING,
    @SerialName("after") AFTER,
    /** The one it stood on is merged, and it still goes into that one's branch. */
    @SerialName("base_merged") BASE_MERGED,
    @SerialName("ready") READY,
    @SerialName("waiting") WAITING,
    @SerialName("approved") APPROVED,
    @SerialName("cancelled") CANCELLED,
    @SerialName("open") OPEN,
}

@Serializable enum class PullSection {
    @SerialName("needs_you") NEEDS_YOU,
    @SerialName("open") OPEN,
    @SerialName("closed") CLOSED,
}

/** One pull request (`PullRow` there). */
@Serializable data class Pull(
    /** Its own for as long as it's listed (`acme/atlas-web#128`). */
    val key: String,
    val number: Long,
    val title: String,
    val url: String = "",
    val project_id: String,
    val section: PullSection = PullSection.OPEN,
    /** It waits for this user. */
    val needs_you: Boolean = false,
    val state: PullState = PullState.OPEN,
    /** The stack it's in, by the key of its first. */
    val stack: String? = null,
    /** The number of the one it stands on. */
    val after: Long? = null,
    /** The branch it goes into. */
    val base: String = "",
    val passed: Int = 0,
    val left: Int = 0,
    val failed: Int = 0,
    /** The first of the failed checks' names. */
    val failing: List<String> = emptyList(),
    val approved: Boolean = false,
    val author: String? = null,
    /** When it last changed, or closed (ms). */
    val at: Long = 0,
    /** The thread it's from, one of those in this phone's list (the computer's own id for it). */
    val thread_id: String? = null,
) {
    /** Its page, only where it's a web page over a secure link. */
    val page: String? get() = url.takeIf { u ->
        runCatching { java.net.URI(u) }.getOrNull()?.let { it.scheme == "https" && !it.host.isNullOrEmpty() } == true
    }
}

/** What couldn't be read, and why: `signed_out`, `no_gh`, `no_access`, `offline`, `limited`, `failed` or `not_asked`. */
@Serializable data class PullProblem(
    val why: String,
    /** The projects it's about. None: all of them. */
    val project_ids: List<String> = emptyList(),
    val until: Long? = null,
)

/** How the reading of the list goes. */
@Serializable data class PullStatus(
    /** When GitHub last answered (ms), the longest ago of the projects'. None: not yet. */
    val read_at: Long? = null,
    val reading: Boolean = false,
    /** Open ones there are beyond those listed. */
    val left_out: Int = 0,
    /** None of the projects is on GitHub. */
    val no_projects: Boolean = false,
    val problems: List<PullProblem> = emptyList(),
)

/** `pull_requests`: the whole list. [rev] stands for it as it is here: a change says which one it goes on from. */
data class PullList(val rev: Long, val pulls: List<Pull>, val status: PullStatus = PullStatus()) {
    /** What a change did to the list. */
    sealed interface Taken {
        data class Applied(val list: PullList) : Taken
        /** An earlier one, already in here. */
        data object Known : Taken
        /** It goes on from a list this phone doesn't have: the whole one is asked for. */
        data object Lost : Taken
    }

    fun take(change: PullChange): Taken {
        if (change.from != rev) return if (change.rev <= rev) Taken.Known else Taken.Lost
        val rows = pulls.associateByTo(LinkedHashMap()) { it.key }
        change.gone.forEach(rows::remove)
        // A row that's there already keeps its place; a new one goes last, where no order is said.
        change.pulls.forEach { rows[it.key] = it }
        val now = change.order?.distinct()?.mapNotNull(rows::get) ?: rows.values.toList()
        return Taken.Applied(PullList(change.rev, now, change.status ?: status))
    }

    companion object {
        /** Null when it isn't one. A row that can't be read is left out, not the list. */
        fun of(o: JsonObject): PullList? = o.decodeOrNull<Long>("rev")?.let { rev ->
            PullList(rev, o.each("pulls"), o.decodeOrNull<PullStatus>("status") ?: PullStatus())
        }
    }
}

/** `pull_requests_changed`: what's new since [from]. [order]: every key, when the order isn't what it was. */
data class PullChange(
    val from: Long, val rev: Long, val pulls: List<Pull> = emptyList(), val gone: List<String> = emptyList(),
    val order: List<String>? = null, val status: PullStatus? = null,
) {
    companion object {
        fun of(o: JsonObject): PullChange? {
            val from = o.decodeOrNull<Long>("from") ?: return null
            val rev = o.decodeOrNull<Long>("rev") ?: return null
            return PullChange(from, rev, o.each("pulls"), o.each("gone"), o.decodeOrNull<List<String>>("order"), o.decodeOrNull<PullStatus>("status"))
        }
    }
}

private inline fun <reified T> JsonObject.decodeOrNull(key: String): T? = runCatching { decode<T>(key) }.getOrNull()

/** The pull requests' page is open, or is looked at again ([again]: GitHub too). */
data class GetPullRequests(val again: Boolean = false) : ClientMessage {
    override fun encode(id: String?) = obj("pull_requests", id) { if (again) put("again", true) }
}

/** The page is closed: nothing more is sent about them. */
data object ClosePullRequests : ClientMessage {
    override fun encode(id: String?) = obj("pull_requests_close", id) {}
}

// As the list shows them

/** What colours a pull request's state. */
enum class PullTone { NEEDS_YOU, FAILED, WORKING, MERGED, PLAIN, QUIET }

/** Its state in words, as the list says it. */
val Pull.words: String get() = when (state) {
    PullState.READY -> "Ready to merge"
    PullState.NEEDS_REVIEW -> "Needs your review"
    PullState.CHANGES_REQUESTED -> "Changes requested"
    PullState.FAILING -> if (failed > 0) "$failed check${if (failed == 1) "" else "s"} failing" else "Checks failing"
    PullState.RUNNING -> if (left > 0) "$left check${if (left == 1) "" else "s"} left" else "Checks running"
    PullState.CONFLICTS -> if (base.isEmpty()) "Conflicts" else "Conflicts with $base"
    PullState.WAITING -> "Waiting for review"
    PullState.APPROVED -> "Approved"
    PullState.AFTER -> after?.let { "After #$it" } ?: "Waiting for the one under it"
    PullState.BASE_MERGED -> after?.let { "Base #$it merged" } ?: "Base merged"
    PullState.CANCELLED -> "Checks cancelled"
    PullState.DRAFT -> "Draft"
    PullState.MERGED -> "Merged"
    PullState.CLOSED -> "Closed unmerged"
    PullState.OPEN -> "Open"
}

/** Ember only where it waits for the user: someone else's that's ready is quiet. */
val Pull.tone: PullTone get() = when (state) {
    PullState.FAILING -> PullTone.FAILED
    PullState.RUNNING -> PullTone.WORKING
    PullState.MERGED -> PullTone.MERGED
    PullState.CONFLICTS, PullState.BASE_MERGED -> PullTone.PLAIN
    PullState.READY, PullState.NEEDS_REVIEW, PullState.CHANGES_REQUESTED -> if (needs_you) PullTone.NEEDS_YOU else PullTone.PLAIN
    PullState.WAITING, PullState.APPROVED, PullState.AFTER, PullState.CANCELLED, PullState.DRAFT, PullState.CLOSED, PullState.OPEN -> PullTone.QUIET
}

/** What's said after the state: the failed checks' names, how many passed, and the review. */
val Pull.failingNames: String? get() = failing.takeIf { state == PullState.FAILING && it.isNotEmpty() }?.joinToString(", ")
/** (Not beside those that fail or run: these are what there is to know.) */
val Pull.passedWords: String? get() =
    if (passed > 0 && section != PullSection.CLOSED && state != PullState.FAILING && state != PullState.RUNNING) "$passed passed" else null
val Pull.reviewWords: String? get() = if (approved && state != PullState.APPROVED && section != PullSection.CLOSED) "Approved" else null

/** A row, and where it stands in its stack: [n], counted from 1, of [of]. 1 of 1 stands alone. */
data class PullPlace(
    val pull: Pull, val n: Int = 1, val of: Int = 1,
    /** The last before the next heading, or inside a stack: no line under it. */
    val last: Boolean = false,
) {
    /** The row read out: what it is, how it stands, then where it's from. */
    fun spoken(project: String?, thread: String?, ago: String): String = listOfNotNull(
        pull.title, pull.words, pull.failingNames, pull.passedWords, pull.reviewWords,
        "pull request ${pull.number}" + (project?.let { " in $it" } ?: ""),
        if (of > 1) "$n of $of in a stack" else null,
        thread?.let { "thread $it" } ?: pull.author?.let { "by $it" },
        ago,
    ).joinToString(", ")

    companion object {
        /** The rows of one section, in the computer's order, a stack's together. */
        fun of(pulls: List<Pull>, section: PullSection, project: String? = null): List<PullPlace> {
            val groups = mutableListOf<MutableList<Pull>>()
            for (p in pulls) {
                if (p.section != section || (project != null && p.project_id != project)) continue
                if (p.stack != null && groups.lastOrNull()?.first()?.stack == p.stack) groups.last() += p else groups += mutableListOf(p)
            }
            return groups.flatMapIndexed { g, group ->
                group.mapIndexed { i, p -> PullPlace(p, i + 1, group.size, last = i < group.lastIndex || g == groups.lastIndex) }
            }
        }
    }
}
