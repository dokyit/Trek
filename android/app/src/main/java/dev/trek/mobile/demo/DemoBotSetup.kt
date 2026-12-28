package dev.trek.mobile.demo

import dev.trek.mobile.proto.*
import kotlinx.serialization.json.encodeToJsonElement

/**
 * The demo computer's side of a bot set up from here: the kinds New bot offers, and a change to one
 * of its own bots.
 */
internal class DemoBotSetup {
    private var counter = 0
    /** The pages changed here, by bot. */
    private val changed = mutableMapOf<String, BotDetails>()

    /** `row`'s page, with what a form starts with; `plain`: the page as it was before any change. */
    fun page(row: BotRow, plain: BotDetails): BotDetails {
        changed[row.id]?.let { return it.copy(threads = plain.threads) }
        if (row.platform != "trek") return plain
        // One made here has its schedule as New bot wrote it.
        val runs = BotRuns.of(schedules[row.id] ?: row.schedule.orEmpty()) ?: BotRuns()
        return plain.copy(
            schedule = plain.schedule ?: runs.said.takeIf { runs.text.isNotEmpty() },
            editJson = asJson(BotEditable(row.name, row.detail.orEmpty(), "claude", runs.text)),
        )
    }

    /** `page` with `edit` made, and `row` as the list has it after. */
    fun take(edit: BotEdit, row: BotRow, page: BotDetails): Pair<BotDetails, BotRow> {
        val was = page.edit ?: return page to row
        val now = System.currentTimeMillis()
        val form = was.copy(
            name = edit.name ?: was.name, role = edit.role ?: was.role,
            agent = if (edit.agent == null) was.agent else edit.agent.ifEmpty { null },
        )
        var next = page.copy(
            instructions = edit.instructions ?: page.instructions, routine = edit.routine ?: page.routine,
            memory = remember(page.memory, edit.memory, now), editJson = asJson(form),
        )
        edit.schedule?.let { BotRuns.of(it) }?.let { runs ->
            val runsByItself = runs.text.isNotEmpty()
            next = next.copy(
                schedule = runs.said.takeIf { runsByItself }, next_run = (now + 14 * 3_600_000L).takeIf { runsByItself },
                editJson = asJson(form.copy(schedule = runs.text)),
            )
        }
        changed[row.id] = next
        return next to row.copy(name = form.name, detail = form.role.ifEmpty { null }, schedule = next.schedule, next_run = next.next_run)
    }

    private fun remember(notes: List<BotMemory>, edit: NoteEdit?, now: Long): List<BotMemory> = when (edit) {
        null -> notes
        is NoteEdit.Add -> notes + BotMemory(edit.text, now, id = "n-${++counter}")
        is NoteEdit.Change -> notes.map { if (it.id == edit.id) it.copy(text = edit.text) else it }
        is NoteEdit.Pin -> notes.map { if (it.id == edit.id) it.copy(pinned = edit.pinned) else it }
        is NoteEdit.Forget -> notes.filter { it.id != edit.id }
        // Pinned first, then newest first, as a computer orders them.
    }.sortedWith(compareByDescending<BotMemory> { it.pinned }.thenByDescending { it.at })

    companion object {
        private val schedules = mapOf("bot-fern" to "mondays 09:00", "bot-lead" to "weekdays 08:30", "bot-moss" to "fridays 17:00", "bot-hazel" to "daily 09:30")

        private fun asJson(editable: BotEditable) = wireJson.encodeToJsonElement(editable)

        /** Why a computer makes no such bot. */
        fun refuses(hire: BotHire): String? {
            val kind = kinds.firstOrNull { it.key == hire.roleKey } ?: return null
            return when {
                kind.needs == BotNeeds.PROJECT && hire.projectId == null -> "Choose the project it works in."
                kind.needs == BotNeeds.MAIL && hire.gives.isEmpty() && (hire.people.isNotEmpty() || hire.about.isNotEmpty()) ->
                    "Pick the inbox it looks in, or leave out whose emails start it."
                else -> null
            }
        }

        private val supervised = wireJson.encodeToJsonElement(BotMay("Asks before every edit and command.", level = "Supervised"))
        private val auto = wireJson.encodeToJsonElement(BotMay("Works by itself, and asks before anything that reaches outside its project.", level = "Auto"))
        private const val UPKEEP = "Has its own copy of the project, and opens one draft pull request at most. Never merges, releases or comments."

        val kinds = listOf(
            BotKind("brief", "Morning check", "Each morning, lists what needs you across your projects.", "Maple", 8,
                "Look across my projects and say what needs me.",
                group = "On a schedule", runs = "every day at 08:30", schedule = "daily 08:30", routine = "List what needs me today, most urgent first.",
                mayJson = supervised),
            BotKind("weekly", "Weekly summary", "Every Friday, says what got done and what's still open.", "Linden", 2,
                "Keep it to one screen.",
                group = "On a schedule", runs = "Fridays at 16:00", schedule = "fridays 16:00",
                routine = "Sum up my week: what got done, what's still open, and what to start with on Monday.", mayJson = supervised),
            BotKind("flaky", "Fix flaky tests", "Each week, finds a test that fails now and then, and fixes the cause.", "Cedar", 6,
                "One test a run. Fix the cause, never the symptom.",
                group = "On a schedule", runs = "Mondays at 09:00", schedule = "mondays 09:00", routine = "Find one flaky test and fix its cause.",
                needs = BotNeeds.PROJECT, mayJson = auto, ends = UPKEEP),
            BotKind("stale-docs", "Update docs", "Each week, corrects docs the code no longer matches.", "Sedge", 8,
                "Small, exact corrections.",
                group = "On a schedule", runs = "Mondays at 09:00", schedule = "mondays 09:00", routine = "Find docs the code no longer matches and correct them.",
                needs = BotNeeds.PROJECT, mayJson = auto, ends = UPKEEP),
            BotKind("inbox", "Inbox helper", "Starts when an email you're waiting for comes in, and drafts your reply.", "Briar", 4,
                "Draft in my voice. Never send.",
                group = "When an email comes in", needs = BotNeeds.MAIL,
                gives = listOf(BotGive("gmail", "sam@example.com", "Reads mail and writes drafts, never sends", on = true)), mayJson = supervised),
            BotKind("researcher", "Sources and facts", "Looks things up and answers with its sources.", "Wren", 5,
                "Answer first, then the sources.", group = "When you ask", mayJson = supervised),
            BotKind("study", "Study partner", "Tutors you as Study does, from your phone too.", "Sage", 1, group = "When you ask", mayJson = supervised),
            BotKind("career", "Career", "Drafts from your CV, keeps your profiles current and looks for jobs. You send and apply.", "Rowan", 5,
                "Use only what my CV says.",
                group = "When you ask", needs = BotNeeds.CAREER,
                gives = listOf(BotGive("cv", "Your CV", "Reads it and suggests changes", on = true),
                    BotGive("jobs", "Job search", "Looks for openings, never applies", on = true)), mayJson = supervised),
            BotKind("own", "Your own", "Start from nothing", pal = 4, mayJson = supervised),
        )
    }
}
