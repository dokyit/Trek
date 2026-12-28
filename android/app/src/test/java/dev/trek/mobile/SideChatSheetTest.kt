package dev.trek.mobile

import android.os.Looper
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.junit4.createComposeRule
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.demo.DemoSwitches
import dev.trek.mobile.model.AppModel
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

    @Test fun withNoSideChatYetItWaitsInTheThread() {
        val thread = "${DemoHost.ID}:t-release"
        askAndClose(thread)
        waitsInTheThread(thread)
        assertEquals("/side Why this one?", model.draft(thread))
    }
}
