package dev.trek.mobile.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.StudyKind
import dev.trek.mobile.model.StudySessions
import dev.trek.mobile.model.connected
import dev.trek.mobile.model.needsUpdateLine
import dev.trek.mobile.proto.RunState
import dev.trek.mobile.ui.form.AfterTile
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.SettingsLabel
import dev.trek.mobile.ui.form.words
import dev.trek.mobile.ui.integrations.PlaceMissing
import dev.trek.mobile.ui.integrations.serves
import dev.trek.mobile.ui.theme.TrekType

/**
 * Study as a place of its own (Basecamp's row), as the computer's Study screen is: start a session
 * of a kind, or go back to one. Sessions run in Trek on a computer, in its study folder; the tutor
 * asks on cards answered here.
 */
@Composable
fun StudyScreen(model: AppModel, nav: Nav) {
    val ui by model.ui.collectAsStateWithLifecycle()
    val serving = ui.hosts.filter { it.serves("study") }
    val sessions = remember(ui.threads) { StudySessions.of(ui.threads) }
    val kind = PlaceKind.Study
    if (serving.isEmpty() && sessions.isEmpty()) {
        return PlaceMissing(nav, kind.title, kind.icon, StudySessions.ABOUT, "It runs", ui.computers) { it.needsUpdateLine(kind.title) }
    }
    val machine = serving.firstOrNull { it.connected } ?: serving.firstOrNull()
    FormPage(kind.title, nav::pop, large = true) {
        val connected = ui.computers.firstOrNull { it.connected }
        section(
            "Start a session",
            when {
                machine != null -> "The tutor asks on cards you answer here. Sessions run on ${machine.name}, in its study folder."
                connected != null -> connected.needsUpdateLine(kind.title)
                else -> "Sessions start once ${ui.computers.firstOrNull()?.name ?: "your computer"} is connected."
            },
        ) {
            StudyKind.entries.forEach { k ->
                row(
                    k.key, AfterTile, { machine?.let { nav.push(Screen.NewStudy(k.key, it.hostId)) } }, enabled = machine != null,
                    tag = "study-${k.key}", closesAtText = true, clickLabel = "Start a ${k.label} session",
                ) {
                    SettingsLabel(k.label, k.blurb, studySymbol(k.label), enabled = machine != null)
                }
            }
        }
        section("Sessions") {
            if (sessions.isEmpty()) words("No sessions yet. Each one you start is kept here, to come back to.", style = TrekType.subheadline)
            sessions.forEach { t ->
                val s = StudySessions.session(t.thread)
                val status = when (t.thread.runState) {
                    RunState.WORKING -> "Working"
                    RunState.NEEDS_YOU -> "Needs you"
                    else -> namedAgo(t.thread.updated_at)
                }
                val where = if (ui.hosts.size > 1) ui.hosts.firstOrNull { it.hostId == t.hostId }?.name else null
                row(t.key, AfterTile, { nav.openThread(t.key) }, tag = "session-${t.thread.id}", closesAtText = true) {
                    SettingsLabel(s?.topic ?: t.thread.title, listOfNotNull(s?.kind, status, where).joinToString(" · "), s?.let { studySymbol(it.kind) } ?: kind.icon)
                }
            }
        }
    }
}

/** What the desktop draws for a kind of session, by its label (its `kind_icon`). */
internal fun studySymbol(kind: String): Int = when (kind) {
    "Practice" -> TrekSymbol.practice
    "Quiz" -> TrekSymbol.quiz
    "Solve" -> TrekSymbol.solve
    "Research" -> TrekSymbol.research
    "Read" -> TrekSymbol.studyRead
    "Book" -> TrekSymbol.book
    "Lesson" -> TrekSymbol.lesson
    else -> TrekSymbol.study
}

/** "5 hours ago", "yesterday", "2 days ago", "last week": the iPhone's named relative time. */
fun namedAgo(ms: Long, now: Long = System.currentTimeMillis()): String {
    val s = maxOf(0, (now - ms) / 1000)
    fun some(n: Long, unit: String) = if (n == 1L) "1 $unit ago" else "$n ${unit}s ago"
    fun named(n: Long, unit: String, last: String) = if (n == 1L) last else "$n ${unit}s ago"
    val days = s / 86_400
    return when {
        s < 1 -> "now"
        s < 60 -> some(s, "second")
        s < 3_600 -> some(s / 60, "minute")
        s < 86_400 -> some(s / 3_600, "hour")
        days < 7 -> named(days, "day", "yesterday")
        days < 30 -> named(days / 7, "week", "last week")
        days < 360 -> named(days / 30, "month", "last month")
        else -> named(maxOf(1, days / 365), "year", "last year")
    }
}
