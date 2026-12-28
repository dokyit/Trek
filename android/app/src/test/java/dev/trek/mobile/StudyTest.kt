package dev.trek.mobile

import androidx.compose.runtime.saveable.SaverScope
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.demo.DemoStudy
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.StudyKind
import dev.trek.mobile.model.StudySessions
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ProjectRef
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.ui.Screen
import dev.trek.mobile.ui.ScreenStackSaver
import dev.trek.mobile.ui.namedAgo
import java.io.File
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Study from the phone: StudyTests on the iPhone. */
class StudyTest {
    private fun sent(m: ClientMessage) = Json.parseToJsonElement(m.encode("3")).jsonObject

    @Test fun aStudySessionIsAskedForAsTheComputerReadsIt() {
        val started = sent(ClientMessage.NewThread("", "claude-code", null, "Ratios", false, StudyKind.Learn.key))
        assertEquals("new_thread", started["type"]!!.jsonPrimitive.content)
        assertEquals("learn", started["study"]!!.jsonPrimitive.content)
        assertNull("an ordinary thread, and an older computer, never see it", sent(ClientMessage.NewThread("p", "codex", null, "x", true))["study"])
        // The kinds the computer knows (`trek_core::study::Kind::key`).
        assertEquals(listOf("learn", "practice", "quiz", "solve"), StudyKind.entries.map { it.key })
        assertTrue("study" in DemoHost.FEATURES)
    }

    private fun thread(id: String, title: String, project: String? = null, parent: String? = null, at: Long = 0) = ThreadSummary(
        id = id, title = title, project = project?.let { ProjectRef(it, "trek", 0, "") }, parent_id = parent, updated_at = at,
    )

    @Test fun aSessionIsKnownByItsTitleInNoProject() {
        assertEquals(StudySessions.Session("Learn", "Ratios and rates"), StudySessions.session(thread("a", "Learn · Ratios and rates")))
        assertEquals("no project, with the machine's prefix", "Quiz", StudySessions.session(thread("b", "Quiz · Verbs", project = "mac-1:"))?.kind)
        assertEquals("a kind the phone can't start is still listed", "Research", StudySessions.session(thread("c", "Research · Tides", project = ""))?.kind)
    }

    @Test fun otherThreadsAreNotSessions() {
        for (t in listOf(
            thread("a", "Learn · Ratios", project = "mac-1:p-trek"), thread("b", "Learn · Ratios", parent = "a"),
            thread("c", "Learn the codebase"), thread("d", "Migrate the schema"),
        )) assertNull(t.title, StudySessions.session(t))
    }

    @Test fun theLatestComesFirst() {
        val list = StudySessions.of(
            listOf(thread("old", "Learn · A", at = 1), thread("x", "Fix it", at = 9), thread("new", "Quiz · B", at = 5)).map { HostThread("h", it) },
        )
        assertEquals(listOf("new", "old"), list.map { it.thread.id })
    }

    /** The demo's cards are the iPhone demo's, which trek-core's test keeps as the computer sends them. */
    @Test fun theDemosCardsAreTheIPhones() {
        val root = generateSequence(File("").absoluteFile) { it.parentFile }.first { File(it, "ios/Trek").isDirectory }
        val swift = File(root, "ios/Trek/Demo/StudyDemo.swift").readText()
        for (name in listOf("first", "second")) {
            val card = DemoStudy.card(name)
            assertTrue(name, card.contains("```trek-html") && swift.contains(card))
            assertFalse("the question is filled in", card.contains("__DATA__"))
        }
    }

    /** The composer opens on the computer the Study page named, also after Android restarts the app. */
    @Test fun aNewSessionKeepsItsComputer() {
        val stack = listOf(Screen.Home, Screen.NewStudy("learn", "mac-2"), Screen.NewThreadInProject("mac-2", "p-trek"))
        val kept = with(ScreenStackSaver) { SaverScope { true }.save(stack) }!!
        assertEquals(stack, ScreenStackSaver.restore(kept))
    }

    @Test fun agoInWords() {
        val now = 1_000_000_000_000L
        val hour = 3_600_000L
        assertEquals("5 hours ago", namedAgo(now - 5 * hour, now))
        assertEquals("1 minute ago", namedAgo(now - 60_000, now))
        assertEquals("yesterday", namedAgo(now - 30 * hour, now))
        assertEquals("2 days ago", namedAgo(now - 48 * hour, now))
        assertEquals("last week", namedAgo(now - 8 * 24 * hour, now))
        assertEquals("11 months ago", namedAgo(now - 359 * 24 * hour, now))
        for (days in listOf(360, 364, 365, 400)) assertEquals("$days days", "last year", namedAgo(now - days * 24 * hour, now))
    }
}
