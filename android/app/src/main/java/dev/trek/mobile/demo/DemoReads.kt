package dev.trek.mobile.demo

import dev.trek.mobile.model.NoteEditing
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.AccountUsage
import dev.trek.mobile.proto.AddNoteImage
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.Bar
import dev.trek.mobile.proto.BasecampReply
import dev.trek.mobile.proto.BasecampWaits
import dev.trek.mobile.proto.Chart
import dev.trek.mobile.proto.Limit
import dev.trek.mobile.proto.Note
import dev.trek.mobile.proto.NoteAsset
import dev.trek.mobile.proto.NoteAssetRequest
import dev.trek.mobile.proto.NoteImage
import dev.trek.mobile.proto.NoteReply
import dev.trek.mobile.proto.NoteSummary
import dev.trek.mobile.proto.NotesReply
import dev.trek.mobile.proto.ProjectRef
import dev.trek.mobile.proto.Provider
import dev.trek.mobile.proto.ReviewRow
import dev.trek.mobile.proto.RunState
import dev.trek.mobile.proto.SearchHit
import dev.trek.mobile.proto.SearchReply
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.Tick
import dev.trek.mobile.proto.Totals
import dev.trek.mobile.proto.ResetCredit
import dev.trek.mobile.proto.UsageReply
import dev.trek.mobile.proto.UseRow
import dev.trek.mobile.proto.WaitedThread
import dev.trek.mobile.proto.wireJson
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.util.Base64
import java.util.Locale
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.jsonObject

/** The demo computer's Usage card, Basecamp, notes and search: made up, and kept on the phone. */
internal class DemoReads(private val data: DemoData) {
    private val notes = listOf(
        Triple("n-sketch", 12L, "# Sync flow\n\nFrom the whiteboard after standup:\n\n![Whiteboard](${DemoNoteImages.WHITEBOARD})\n\n- [ ] Queue sends while offline\n- [x] Retry with backoff"),
        Triple("n-release", 35L, "# 0.3.5 release\n\n- [x] Phone: usage and Basecamp\n- [ ] Changelog\n- [ ] Tag and publish\n\nAsk **Mara** about the <mark>pricing page</mark> copy."),
        Triple("n-ideas", 20 * 60L, "Ideas\n\n- Rate limit per account *and* per IP\n- Cache the dashboard query for 30 s\n- <span style=\"color: #ef4444\">Drop</span> the Docker image"),
        Triple("n-groceries", 3 * 24 * 60L, "Groceries\n\n- [ ] Oat milk\n- [ ] Coffee beans\n- [x] Bread"),
    ).map { (id, minutes, body) -> Note(id, NoteEditing.title(body), body, data.now - minutes * 60_000) }.toMutableList()
    private val noteImages = DemoNoteImages()
    private var made = 0

    inline fun <reified T> reply(type: String, value: T): ServerMessage.Reply {
        val o = wireJson.encodeToJsonElement(value).jsonObject
        return ServerMessage.Reply(type, null, JsonObject(o + ("type" to JsonPrimitive(type))))
    }

    /** Codex's granted resets, until they're used. */
    private val resets = mutableListOf(ResetCredit("rc-1", "Full reset (Weekly + 5 hr)", expires_at = data.now + 9 * 86_400_000L))

    /** Spends one: it goes, and the plan's limits start again. */
    fun useReset(id: String) {
        if (!resets.removeAll { it.id == id }) throw RequestFailed("That reset isn't available any more", "not_found")
    }

    fun usage(): ServerMessage.Reply {
        val hour = 3_600_000L
        return reply(
            "usage",
            UsageReply(
                listOf(
                    Provider(
                        AgentRef("claude-code", "Claude Code", "claude-code"), "Claude Max",
                        listOf(
                            Limit("5-hour limit", 42.0, data.now + 2 * hour, "5h"),
                            Limit("Weekly limit", 18.0, data.now + 96 * hour, "7d"),
                            Limit("Weekly · Opus", 64.0, data.now + 96 * hour, "7d"),
                        ),
                        account = "Default",
                        accounts = listOf(
                            AccountUsage("Work", "Claude Team", listOf(
                                Limit("5-hour limit", 12.0, data.now + 3 * hour, "5h"),
                                Limit("Weekly limit", 47.0, data.now + 70 * hour, "7d"),
                            )),
                            AccountUsage("Side projects", error = "Not signed in"),
                        ),
                    ),
                    Provider(
                        AgentRef("codex", "Codex", "codex"), "ChatGPT Pro",
                        listOf(
                            Limit("5-hour limit", 91.0, data.now + hour, "5h"),
                            Limit("Weekly limit", 33.0, data.now + 130 * hour, "7d"),
                        ),
                        resets = resets.toList(),
                    ),
                    Provider(
                        AgentRef("acp:devin", "Devin", "devin"), "Devin Core",
                        note = "$18.40 of on-demand credit left", as_of = data.now - 40 * 60_000, no_limits = false,
                    ),
                ),
                picked = false,
            ),
        )
    }

    fun search(query: String): ServerMessage.Reply {
        val q = query.trim()
        val (titled, rest) = data.threads.partition { it.title.contains(q, true) }
        val said = rest.mapNotNull { t ->
            val text = data.items[t.id].orEmpty()
                .firstNotNullOfOrNull { i -> i.text?.takeIf { (i.kind == "user" || i.kind == "assistant") && it.contains(q, true) } } ?: return@mapNotNull null
            val at = text.indexOf(q, ignoreCase = true)
            val from = (at - 40).coerceAtLeast(0)
            val to = (at + q.length + 60).coerceAtMost(text.length)
            val lead = (if (from > 0) "…" else "") + text.substring(from, at)
            val snippet = (lead + text.substring(at, to) + if (to < text.length) "…" else "").replace('\n', ' ')
            // Ranges count characters, not UTF-16 units.
            val start = lead.codePointCount(0, lead.length)
            SearchHit(t, snippet, listOf(listOf(start, start + q.codePointCount(0, q.length))))
        }
        return reply("search_results", SearchReply(q, (titled.map { SearchHit(it) } + said).take(50)))
    }

    /** The range in numbers, and what waits: as the iPhone's demo tells it. */
    /** How long the demo's agents waited, in threads it has. */
    private fun waits(): BasecampWaits? {
        val times = listOf("38m" to "21m", "17m" to "9m", "12m" to "12m", "6m" to "4m", "3m" to "2m", "48s" to "48s", "12s" to "12s")
        val waited = data.threads.filter { it.project?.isNone == false }.zip(times).map { (t, time) ->
            WaitedThread(t.id, t.title, t.agent, t.project, waited = time.first, longest = time.second)
        }
        return if (waited.isEmpty()) null else BasecampWaits(14, "1m", "5m", "21m", waited)
    }

    fun basecamp(range: String): ServerMessage.Reply {
        val review = data.threads.filter { it.parent_id == null && (it.needs != null || it.unseen || it.runState == RunState.FAILED) }.map { t ->
            val kind = t.needs?.kind
            val (status, words) = when {
                kind == "limit" -> "paused" to "Paused at its limit"
                t.runState == RunState.FAILED -> "failed" to "Failed"
                kind == "failed" -> "failed" to t.needs.text
                kind == "question" -> "needs_you" to "Question"
                kind == "plan" -> "needs_you" to "Plan to review"
                kind == "approval" -> "needs_you" to "Approval"
                else -> "done" to null
            }
            ReviewRow(
                t.id, t.title, status, words, t.agent, t.project, t.additions, t.deletions, t.updated_at, t.unseen,
                // As a real computer's: a failure settled is history, and raises no hand.
                needs_you = status == "needs_you" || (status == "failed" && t.section != "settled"),
            )
        }
        val today = LocalDate.now()
        val monday = today.minusDays((today.dayOfWeek.value - 1).toLong())
        fun day(d: LocalDate) = d.format(DateTimeFormatter.ofPattern("MMM d", Locale.US))
        fun weekday(d: LocalDate) = d.format(DateTimeFormatter.ofPattern("EEE", Locale.US))
        fun bar(label: String, turns: Int) =
            Bar(label, turns, "$label · $turns ${if (turns == 1) "turn" else "turns"}" + if (turns > 0) " · ${tokensLabel(turns * 41_300L)} tokens" else "")
        val step: String
        val bars: List<Bar>
        val ticks: List<Tick>
        when (range) {
            "week" -> {
                step = "day"
                bars = listOf(34, 52, 41, 63, 47, 12, 8).mapIndexed { i, n ->
                    val d = monday.plusDays(i.toLong())
                    bar("${weekday(d)}, ${day(d)}", if (d > today) 0 else n)
                }
                ticks = (0 until 7).map { Tick(it, weekday(monday.plusDays(it.toLong()))) }
            }
            "all" -> {
                step = "week"
                val weeks = 19
                fun week(i: Int) = monday.minusDays(7L * (weeks - 1 - i))
                bars = (0 until weeks).map { bar("Week of ${day(week(it))}", (110 + 90 * sin(it * 0.55) + it * 9).toInt()) }
                ticks = (0 until 6).map { (it * (weeks - 1) + 2) / 5 }.map { Tick(it, day(week(it))) }
            }
            else -> {
                step = "hour"
                fun hour(h: Int) = "${if (h % 12 == 0) 12 else h % 12} ${if (h % 24 < 12) "AM" else "PM"}"
                bars = listOf(0, 0, 0, 0, 0, 0, 0, 1, 3, 7, 9, 6, 2, 5, 11, 8, 6, 9, 4, 2, 3, 1, 0, 0).mapIndexed { h, n -> bar("${hour(h)}–${hour(h + 1)}", n) }
                ticks = listOf(Tick(0, "12 AM"), Tick(6, "6 AM"), Tick(12, "Noon"), Tick(18, "6 PM"))
            }
        }
        val turns = bars.sumOf { it.turns }
        val tokens = turns * 41_300L
        val (threads, failed) = when (range) { "week" -> 17 to 3; "all" -> 142 to 21; else -> 6 to 1 }
        val secs = turns * 74
        fun cost(t: Long) = String.format(Locale.US, "$%.2f", t / 1e6 * 4.6)
        // Each row's share of the range: threads, turns, tokens and failures alike.
        fun row(label: String, share: Double, project: ProjectRef? = null, agent: AgentRef? = null, f: Int = 0, priced: Boolean = true): UseRow {
            val t = (tokens * share).toLong()
            return UseRow(label, project, agent, max(1, (threads * share).roundToInt()), (turns * share).toInt(), tokensLabel(t), if (priced) cost(t) else "—", min(f, failed))
        }
        val named = data.projects.take(3).mapNotNull { data.ref(it.id) }
        val claude = AgentRef("claude-code", "Claude Code", "claude-code")
        return reply(
            "basecamp",
            BasecampReply(
                range = range, greeting = if (range == "all") "Good evening — on the trail since 3 June" else "Good evening, Monday 5 October",
                title = when (range) { "week" -> "This week's trek"; "all" -> "Your trek so far"; else -> "Today's trek" },
                updated_at = System.currentTimeMillis(), review = review,
                totals = Totals(threads, turns, tokensLabel(tokens), cost(tokens), failed, if (secs < 3600) "${secs / 60}m" else "${secs / 3600}h ${secs % 3600 / 60}m"),
                chart = Chart(step, bars, ticks, "$turns ${if (turns == 1) "turn" else "turns"}"),
                projects = named.zip(listOf(0.48, 0.27, 0.17)).mapIndexed { i, (p, share) -> row(p.name, share, p, f = if (i == 0) failed else 0) } + row("No project", 0.08),
                models = listOf(
                    row("Claude Opus 5.5", 0.55, agent = claude, f = 1), row("GPT-6 Astra", 0.28, agent = AgentRef("codex", "Codex", "codex"), f = failed - 1),
                    row("Claude Sonnet 5.5", 0.11, agent = claude), row("Kimi K3", 0.06, agent = AgentRef("opencode", "OpenCode", "opencode"), priced = false),
                ),
                waits = waits(),
            ),
        )
    }

    /** "12K", "1.4M", as the computer words tokens. */
    private fun tokensLabel(n: Long): String = when {
        n < 1_000 -> "$n"
        n < 1_000_000 -> "${(n / 1e3).roundToInt()}K"
        else -> (n / 1e6).let { if (it % 1 < 0.05) "${it.toInt()}M" else String.format(Locale.US, "%.1fM", it) }
    }

    fun notes(): ServerMessage.Reply =
        reply("notes", NotesReply(notes.sortedByDescending { it.modified }.map { NoteSummary(it.id, it.title, preview(it.body), it.modified) }))

    fun note(id: String): ServerMessage.Reply = reply("note", NoteReply(find(id)))

    fun create(body: String): ServerMessage.Reply {
        val n = Note("n-new-${++made}", NoteEditing.title(body), body, System.currentTimeMillis())
        notes.add(n)
        return reply("note", NoteReply(n))
    }

    fun save(id: String, body: String, modified: Long?): ServerMessage.Reply {
        val n = find(id)
        if (modified != null && modified != n.modified) {
            throw RequestFailed("This note changed on ${DemoHost.NAME} since you opened it. Open it again to see the change.", "conflict")
        }
        val saved = n.copy(title = NoteEditing.title(body), body = body, modified = if (body == n.body) n.modified else System.currentTimeMillis())
        notes[notes.indexOf(n)] = saved
        return reply("note", NoteReply(saved))
    }

    fun delete(id: String) {
        notes.remove(find(id))
    }

    private fun find(id: String) = notes.firstOrNull { it.id == id } ?: throw RequestFailed("No such note", "not_found")

    fun noteAsset(m: NoteAssetRequest): ServerMessage.Reply {
        val (bytes, w, h) = noteImages.picture(m.path, m.maxPx ?: 2048) ?: throw RequestFailed("That picture isn't on the computer any more", "not_found")
        return reply("note_asset", NoteAsset(m.noteId, m.path, "image/jpeg", Base64.getEncoder().encodeToString(bytes), w, h))
    }

    fun addNoteImage(m: AddNoteImage): ServerMessage.Reply {
        val path = noteImages.add(Base64.getDecoder().decode(m.data))
        return reply("note_image", NoteImage(m.noteId, path, "![]($path)"))
    }

    /** A line without its markdown, as the computer's list shows it. */
    private fun plain(line: String) = line
        .replace(Regex("""^\s*(#+\s*|>\s?|[-*+]\s+\[[ xX]]\s+|[-*+]\s+|\d+\.\s+)"""), "")
        .replace(Regex("<[^>]*>"), "").replace(Regex("""!\[([^\]]*)]\([^)]*\)"""), "$1").replace(Regex("[*_~`]"), "").trim()

    private fun preview(body: String) = body.lineSequence().map(::plain).filter { it.isNotEmpty() }.drop(1).take(3).joinToString(" ")
}
