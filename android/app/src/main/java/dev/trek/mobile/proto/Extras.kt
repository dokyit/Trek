package dev.trek.mobile.proto

import kotlin.math.max
import kotlin.math.roundToInt
import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonDecoder

/** A list read entry by entry: one that doesn't decode is left out, not the whole reply. */
internal open class Each<T>(private val entry: KSerializer<T>) : KSerializer<List<T>> {
    private val whole = ListSerializer(entry)
    override val descriptor = whole.descriptor
    override fun serialize(encoder: Encoder, value: List<T>) = whole.serialize(encoder, value)
    override fun deserialize(decoder: Decoder): List<T> {
        val json = decoder as? JsonDecoder ?: return whole.deserialize(decoder)
        return (json.decodeJsonElement() as? JsonArray).orEmpty()
            .mapNotNull { runCatching { json.json.decodeFromJsonElement(entry, it) }.getOrNull() }
    }
}

internal object EachProvider : Each<Provider>(Provider.serializer())
internal object EachHit : Each<SearchHit>(SearchHit.serializer())
internal object EachReview : Each<ReviewRow>(ReviewRow.serializer())
internal object EachAccount : Each<AccountUsage>(AccountUsage.serializer())
internal object EachWaited : Each<WaitedThread>(WaitedThread.serializer())
internal object EachNote : Each<NoteSummary>(NoteSummary.serializer())

/** What a computer is ("macos", "windows", "linux"). */
@Serializable
data class MachineInfoReply(val name: String = "", val platform: String = "")

/** The computer's Usage card: up to three providers, in its order. */
@Serializable
data class UsageReply(
    @Serializable(with = EachProvider::class) val providers: List<Provider> = emptyList(),
    val picked: Boolean = false,
    /** An agent was still being asked: ask again shortly for the rest. */
    val loading: Boolean = false,
)

@Serializable
data class Provider(
    val agent: AgentRef = AgentRef(),
    val plan: String? = null,
    val limits: List<Limit> = emptyList(),
    val note: String? = null,
    val today: String? = null,
    val as_of: Long? = null,
    /** It said it has no plan limits; null from a computer that doesn't say. */
    val no_limits: Boolean? = null,
    /** Why its plan couldn't be read. */
    val error: String? = null,
    /** Resets the agent granted and the user hasn't spent. */
    val resets: List<ResetCredit> = emptyList(),
    /** What the agent's own login is called beside its other accounts ("Default"). */
    val account: String? = null,
    /** The agent's other accounts, in the computer's order (feature `usage_accounts`). */
    @Serializable(with = EachAccount::class) val accounts: List<AccountUsage> = emptyList(),
) {
    /** The limit closest to running out. */
    val tightest: Limit? get() = limits.maxByOrNull { it.percent }

    /** "79% left · 5-hour limit", for a line under the agent's name. */
    val summary: String? get() = tightest?.let { "${it.left}% left · ${it.label}" }

    val saysNoLimits: Boolean get() = no_limits ?: (limits.isEmpty() && error == null && note == null)
}

/** Another account of an agent's, with a plan and limits of its own. */
@Serializable
data class AccountUsage(
    val label: String = "",
    val plan: String? = null,
    val limits: List<Limit> = emptyList(),
    val note: String? = null,
    val error: String? = null,
    val no_limits: Boolean? = null,
    val as_of: Long? = null,
) {
    /** The computer says so only when it's so. */
    val saysNoLimits: Boolean get() = no_limits == true

    /** It has something to show; one that says nothing hasn't been read yet. */
    val read: Boolean get() = saysNoLimits || limits.isNotEmpty() || note != null || error != null
}

@Serializable
data class ResetCredit(val id: String, val title: String = "", val description: String? = null, val expires_at: Long? = null)

/** `percent` is how much is used. */
@Serializable
data class Limit(
    val label: String = "", val percent: Double = 0.0, val resets_at: Long? = null, val window: String? = null,
    /** When this one was read, where that is well before the others. An older computer doesn't say. */
    val as_of: Long? = null,
) {
    /** How much is left, in whole percent. */
    val left: Int get() = max(0.0, 100 - percent).roundToInt()

    /**
     * How far through its window it is at `now` (0 to 1): where its use would stand at an even
     * pace, so a bar past this is running ahead. Null without a reset ahead or a window to go by.
     */
    fun pace(now: Long): Double? {
        val whole = length(window) ?: return null
        val left = (resets_at ?: return null) - now
        return if (left in 1..whole) 1 - left.toDouble() / whole else null
    }

    companion object {
        /** "5h", "7d" or "90m", in milliseconds. */
        fun length(window: String?): Long? {
            if (window.isNullOrEmpty()) return null
            val n = window.dropLast(1).toLongOrNull()?.takeIf { it in 1 until 100_000 } ?: return null
            return when (window.last()) {
                'm' -> n * 60_000
                'h' -> n * 3_600_000
                'd' -> n * 86_400_000
                else -> null
            }
        }
    }
}

@Serializable
data class SearchReply(val query: String = "", @Serializable(with = EachHit::class) val results: List<SearchHit> = emptyList())

/** `ranges`: the matched words in `snippet`, [start, end) in characters. */
@Serializable
data class SearchHit(val thread: ThreadSummary, val snippet: String? = null, val ranges: List<List<Int>> = emptyList())

@Serializable
data class BasecampReply(
    val range: String = "today",
    val greeting: String? = null,
    val title: String? = null,
    val updated_at: Long = 0,
    @Serializable(with = EachReview::class) val review: List<ReviewRow> = emptyList(),
    val empty: Boolean = false,
    val invitation: String? = null,
    /** The recap's sentences, in pieces, and the range drawn as a mountain. */
    val narrative: List<RecapSpan> = emptyList(),
    val profile: ElevationProfile? = null,
    val totals: Totals? = null,
    val chart: Chart? = null,
    val projects: List<UseRow> = emptyList(),
    val models: List<UseRow> = emptyList(),
    val tiles: List<Tile> = emptyList(),
    /** How long agents waited for the user; null when none asked (feature `basecamp_waits`). */
    val waits: BasecampWaits? = null,
)

/** From an agent asking to the user's answer. The times are the computer's own words ("4m"). */
@Serializable
data class BasecampWaits(
    val asks: Int = 0,
    val median: String = "",
    val average: String = "",
    val longest: String = "",
    /** The threads that waited longest, first. */
    @Serializable(with = EachWaited::class) val threads: List<WaitedThread> = emptyList(),
    /** Threads the computer has besides these. */
    val more: Int = 0,
)

@Serializable
data class WaitedThread(
    val thread_id: String,
    val title: String = "",
    val agent: AgentRef? = null,
    val project: ProjectRef? = null,
    val sub_agent: Boolean = false,
    /** All of its waits, and the longest one. */
    val waited: String = "",
    val longest: String = "",
)

@Serializable
data class ReviewRow(
    val thread_id: String,
    val title: String = "",
    val status: String = "",
    val label: String? = null,
    val agent: AgentRef? = null,
    val project: ProjectRef? = null,
    val additions: Int? = null,
    val deletions: Int? = null,
    val updated_at: Long = 0,
    val unseen: Boolean = false,
    val needs_you: Boolean = false,
)

@Serializable
data class Totals(
    val threads: Int = 0,
    val turns: Int = 0,
    val tokens_label: String = "",
    val cost: String = "",
    val failed: Int = 0,
    val agent_time: String = "",
)

@Serializable
data class Chart(val step: String = "hour", val bars: List<Bar> = emptyList(), val ticks: List<Tick> = emptyList(), val total: String = "")

@Serializable
data class Bar(val label: String = "", val turns: Int = 0, val line: String = "")

@Serializable
data class Tick(val bar: Int = 0, val label: String = "")

/** A row of the by-project or by-model table. */
@Serializable
data class UseRow(
    val label: String = "",
    val project: ProjectRef? = null,
    val agent: AgentRef? = null,
    val threads: Int = 0,
    val turns: Int = 0,
    val tokens_label: String = "",
    val cost: String = "",
    val failed: Int = 0,
)

/** Basecamp's tiles, from a computer without `basecamp_v2`. */
@Serializable
data class Tile(
    /** best_model, worked_most_on, tokens, agent_time or plan_left. */
    val kind: String = "",
    val label: String = "",
    val figure: String = "",
    val note: String? = null,
    val agent: AgentRef? = null,
    val project: ProjectRef? = null,
    /** Tokens used so far through the range, 0 to 1 a stretch. */
    val sparkline: List<Double>? = null,
    /** How much is left, 0 to 100. */
    val percent: Double? = null,
    val resets_at: Long? = null,
)

/** A piece of the recap's sentences: `text`, `strong`, `project` (its badge) or `model` (its logo). */
@Serializable
data class RecapSpan(val kind: String = "text", val text: String = "", val project: ProjectRef? = null, val agent: AgentRef? = null)

/** Activity drawn as a mountain, the summit flagged, the hiker at "now". */
@Serializable
data class ElevationProfile(
    val buckets: List<ProfileBucket> = emptyList(),
    val summit: Int? = null,
    /** The stretch "now" is in, while the range is current. */
    val now: Int? = null,
    /** Where "now" is across the range, 0 to 1. */
    val now_at: Double? = null,
    /** "Peak at 2 PM". */
    val line: String = "",
    /** "18 prompts". */
    val total: String = "",
    val ticks: List<ProfileTick> = emptyList(),
)

@Serializable
data class ProfileBucket(
    /** Height: agent minutes when turns were timed, else prompts. */
    val value: Double = 0.0,
    val label: String = "",
    val line: String = "",
    val prompts: Int? = null,
    val agent_secs: Int? = null,
    val tokens: Long? = null,
)

@Serializable
data class ProfileTick(val at: Double = 0.0, val label: String = "")

@Serializable
data class NotesReply(@Serializable(with = EachNote::class) val notes: List<NoteSummary> = emptyList())

@Serializable
data class NoteSummary(val id: String, val title: String = "", val preview: String = "", val modified: Long = 0)

@Serializable
data class NoteReply(val note: Note)

@Serializable
data class Note(val id: String, val title: String = "", val body: String = "", val modified: Long = 0)

/**
 * The reply to `sub_agent` and `sub_agent_action`: what one of the agent's own sub-agents (Claude
 * Code's Task, Codex's agents) has done. What a computer leaves out reads as nothing; an item that
 * doesn't decode is left out.
 */
@Serializable
data class SubAgentView(
    val thread_id: String = "",
    val call_id: String = "",
    val link: SubAgentLink = SubAgentLink(),
    /** What it was told to do, when its agent said. */
    val prompt: String? = null,
    /** What it said and called, oldest first (ids `s0`, `s1`… stay put while it works). */
    val items: List<kotlinx.serialization.json.JsonElement> = emptyList(),
    /** Earlier ones the computer let go. */
    val earlier: Int = 0,
    /** Its answer, once it's done. */
    val answer: String? = null,
    val can_stop: Boolean = false,
    val can_message: Boolean = false,
    /** Why there's no message to send it, in the computer's words. */
    val no_message: String? = null,
    /** Its parent's thread waits on the user (maybe for this one): answered there. */
    val asking: Boolean = false,
    /** The computer no longer has its steps (its session ended, or Trek restarted). */
    val gone: Boolean = false,
) {
    val steps: List<Item> by lazy { items.mapNotNull { runCatching { wireJson.decodeFromJsonElement(Item.serializer(), it) }.getOrNull() } }

    /** Still at work, and the computer still has it: worth asking again. */
    val keepsChanging: Boolean get() = (link.state == "running" || link.state == "needs_you") && !gone
}

/** The reply to `turn_preview`: what confirming an undo, retry or rewind would take back. */
@Serializable
data class TurnPreview(
    val thread_id: String? = null,
    val item_id: String? = null,
    /** The agent can't take its own session back: it carries on in a new one, with a recap. */
    val recap: Boolean = false,
    /** What "Also restore files" would do, file by file; null when there's no checkpoint (`unavailable` says why). */
    val files: List<PreviewFile>? = null,
    val unavailable: String? = null,
)

@Serializable
data class PreviewFile(val path: String = "", val change: String = "") {
    /** What restoring does to it, as the computer's confirmation says it. */
    val verb: String
        get() = when (change) {
            "revert" -> "revert"
            "delete" -> "delete"
            "bring_back" -> "bring back"
            "kept" -> "left as is (newer)"
            else -> "left as is"
        }
}

/** The reply to `background_output`: the end of a task's output, or none when it can't be read yet. */
@Serializable
data class BackgroundOutput(val thread_id: String? = null, val task_id: String? = null, val output: String? = null)
