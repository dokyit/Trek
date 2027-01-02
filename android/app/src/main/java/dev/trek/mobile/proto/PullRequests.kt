package dev.trek.mobile.proto

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.put

// The pull requests of the projects this phone is shown (feature `pull_requests`;
// `crates/trek-remote/src/protocol/pull_requests.rs`), to look at and to open. Nothing here acts on
// one: the card in its thread does. The iPhone's PullRequestsProtocol.swift.
//
// The computer decides what needs the user and the order, so every device says the same. It sends
// more of a pull request than is read here: this app lists those that need the user, each for its
// own state. Titles are someone else's words: shown as plain text, never as markup.

/**
 * What a pull request that needs the user waits for. The states of the others read as [OTHER], as
 * does a word this app doesn't know.
 */
@Serializable enum class PullState {
    @SerialName("ready") READY,
    @SerialName("failing") FAILING,
    @SerialName("needs_review") NEEDS_REVIEW,
    @SerialName("changes_requested") CHANGES_REQUESTED,
    OTHER,
}

/** One pull request (`PullRow` there). */
@Serializable data class Pull(
    /** Its own for as long as it's listed (`acme/atlas-web#128`). */
    val key: String,
    val title: String,
    val url: String = "",
    val project_id: String,
    /** It waits for this user. */
    val needs_you: Boolean = false,
    val state: PullState = PullState.OTHER,
    /** How many checks failed. */
    val failed: Int = 0,
    /** The thread it's from, one of those in this phone's list (the computer's own id for it). */
    val thread_id: String? = null,
) {
    /** Its page, only where it's a web page over a secure link. */
    val page: String? get() = url.takeIf { u ->
        runCatching { java.net.URI(u) }.getOrNull()?.let { it.scheme == "https" && !it.host.isNullOrEmpty() } == true
    }

    /** Its state in words, as the list says it. */
    val words: String get() = when (state) {
        PullState.READY -> "Ready to merge"
        PullState.NEEDS_REVIEW -> "Needs your review"
        PullState.CHANGES_REQUESTED -> "Changes requested"
        PullState.FAILING -> if (failed > 0) "$failed check${if (failed == 1) "" else "s"} failing" else "Checks failing"
        PullState.OTHER -> "Needs you"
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
