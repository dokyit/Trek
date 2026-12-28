package dev.trek.mobile

import android.os.Looper
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.demo.DemoSwitches
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.ComposerDraft
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.SideChatSheet
import dev.trek.mobile.ui.theme.TrekTheme
import java.io.File
import java.nio.file.Files
import java.time.Duration
import java.util.concurrent.CopyOnWriteArrayList
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** What followed `/side` isn't lost with the sheet, closed before the computer answered. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class SideChatSheetTest {
    @get:Rule val compose = createComposeRule()

    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val model = AppModel(
        PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), Plain), OkHttpClient(), scope, "test", { "Phone" },
    ).also { it.startDemo() }
    private var shown by mutableStateOf(true)

    @After fun stop() {
        DemoSwitches.reset()
        scope.cancel()
    }

    /** The sheet opened with a question and closed while the computer still looks for a side chat. */
    private fun askAndClose(thread: String) {
        val answer = CompletableDeferred<Unit>()
        DemoSwitches.sideChatAfter = answer
        compose.setContent { TrekTheme { if (shown) SideChatSheet(model, thread, "Why this one?", onDismiss = {}) } }
        compose.runOnIdle { shown = false }
        compose.waitForIdle()
        assertEquals("", model.draft(thread))
        answer.complete(Unit)
    }

    /** The main thread's clock stands still by itself: the answer waits on it. */
    private fun waitsInTheThread(thread: String) = compose.waitUntil(10_000) {
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(10))
        model.draft(thread).isNotEmpty()
    }

    @Test fun refusedAfterItClosedTheQuestionWaitsInTheThread() {
        DemoSwitches.refuses = true
        val thread = "${DemoHost.ID}:t-tailscale"
        askAndClose(thread)
        waitsInTheThread(thread)
        assertEquals("/side Why this one?", model.draft(thread))
    }

    /** Refused with the sheet still up, the question shows there; closing it then leaves it in the thread. */
    @Test fun refusedThenClosedTheQuestionWaitsInTheThread() {
        DemoSwitches.startsNoSideChat = true
        val thread = "${DemoHost.ID}:t-release"
        val said = CopyOnWriteArrayList<String>()
        scope.launch { model.notices.collect { said += it.text } }
        compose.setContent { TrekTheme { if (shown) SideChatSheet(model, thread, "Why this one?", onDismiss = {}) } }
        compose.waitUntil(10_000) {
            shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(10))
            said.isNotEmpty()
        }
        assertEquals(listOf("${DemoHost.NAME} is busy."), said)
        assertEquals("", model.draft(thread))
        compose.runOnIdle { shown = false }
        compose.waitForIdle()
        assertEquals("/side Why this one?", model.draft(thread))
    }

    /**
     * A new side chat is on its way when the computer says where the question goes: the question goes
     * after the new one's first message, not away with the draft.
     */
    @Test fun aQuestionThatWaitedForANewSideChatGoesThere() = waitsForANewOne(closing = false)

    /** The same with the sheet closed by then: not to the side chat that was left. */
    @Test fun closedItGoesThereToo() = waitsForANewOne(closing = true)

    private fun waitsForANewOne(closing: Boolean) {
        var question by mutableStateOf("Why this one?")
        val thread = "${DemoHost.ID}:t-tailscale"
        fun until(what: () -> Boolean) = compose.waitUntil(10_000) {
            shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(10))
            what()
        }
        scope.launch { model.startSideChat(thread, "An earlier one") }
        until { model.sideChats[thread] != null }
        val earlier = model.sideChats.getValue(thread)
        val (finding, starting) = CompletableDeferred<Unit>() to CompletableDeferred<Unit>()
        DemoSwitches.sideChatAfter = finding
        compose.setContent { TrekTheme { if (shown) SideChatSheet(model, thread, question, onDismiss = {}) } }
        compose.onNodeWithTag("side-new").performClick()
        compose.onNodeWithTag("composer").performTextInput("And this?")
        Thread.sleep(400) // (the demo computer's own delay: it waits for `finding` now)
        DemoSwitches.sideChatAfter = starting
        compose.onNodeWithTag("send").performClick()
        if (closing) {
            compose.runOnIdle { shown = false }
            compose.waitForIdle()
        }
        model.sideChats.remove(thread)
        finding.complete(Unit)
        until { model.sideChats[thread] == earlier }
        repeat(20) { shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(10)); Thread.sleep(5) }
        starting.complete(Unit)
        until { model.sideChats[thread] != earlier }
        // Opened again with nothing to ask: what's in the new one is what went there.
        if (closing) compose.runOnIdle { question = ""; shown = true }
        until { compose.onAllNodesWithText("Why this one?", substring = true).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithText("And this?", substring = true).assertExists()
    }

    @Test fun withNoSideChatYetItWaitsInTheThread() {
        val thread = "${DemoHost.ID}:t-release"
        askAndClose(thread)
        waitsInTheThread(thread)
        assertEquals("/side Why this one?", model.draft(thread))
    }

    /** With words typed there meanwhile, they stay apart: sent, the question goes without them. */
    @Test fun wordsTypedInTheThreadMeanwhileAreNotTheQuestions() {
        val thread = "${DemoHost.ID}:t-release"
        val answer = CompletableDeferred<Unit>()
        DemoSwitches.sideChatAfter = answer
        compose.setContent { TrekTheme { if (shown) SideChatSheet(model, thread, "Why this one?", onDismiss = {}) } }
        compose.runOnIdle { shown = false }
        compose.waitForIdle()
        model.keepDraft(thread, "Run the tests")
        answer.complete(Unit)
        compose.waitUntil(10_000) {
            shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(10))
            model.draft(thread) != "Run the tests"
        }
        assertEquals("/side Why this one?\n\nRun the tests", model.draft(thread))
        val aside = ComposerDraft.of(model.draft(thread)).aside(model.asides[thread])!!
        assertEquals("Why this one?" to "Run the tests", aside.question to aside.left.unsent)
    }
}
