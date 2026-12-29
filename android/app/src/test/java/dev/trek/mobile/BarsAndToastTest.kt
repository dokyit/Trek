package dev.trek.mobile

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.swipeUp
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.Toast
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.BottomBars
import dev.trek.mobile.ui.Fling
import dev.trek.mobile.ui.ToastDrag
import dev.trek.mobile.ui.ToastState
import dev.trek.mobile.ui.Toasts
import dev.trek.mobile.ui.TrekRoot
import dev.trek.mobile.ui.theme.TrekTheme
import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The bars that fold as a page scrolls, and the toast a finger can hold, pull and flick away. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w411dp-h914dp-420dpi")
class BarsAndToastTest {
    @get:Rule val compose = createComposeRule()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    @After fun stop() = scope.cancel()

    @Test fun theBarsFollowTheWayThePageGoes() {
        val bars = BottomBars()
        bars.scrolled(50f)
        bars.settled()
        bars.scrolled(50f)
        assertFalse("each scroll counts by itself", bars.folded)
        bars.scrolled(-5f)
        bars.scrolled(50f)
        assertFalse("back and forth is no way", bars.folded)
        bars.scrolled(11f)
        assertTrue(bars.folded)
        bars.scrolled(-400f)
        assertTrue("up the page they stay folded", bars.folded)
        bars.scrolled(0f, atTop = true)
        assertFalse("open at the top", bars.folded)
        bars.follows = false
        bars.scrolled(90f)
        assertFalse("a note keeps its own", bars.folded)
    }

    @Test fun whereALetGoToastGoes() {
        assertEquals(-40f, ToastDrag.offset(-40f), 0f)
        assertEquals(80 * 0.55f * 80 / (80 + 0.55f * 80), ToastDrag.offset(80f), 0.01f)
        assertTrue(ToastDrag.leaves(-29f, 0f))
        assertFalse(ToastDrag.leaves(-20f, 0f))
        assertTrue("a flick", ToastDrag.leaves(-10f, -200f))
        assertFalse("on its way back down", ToastDrag.leaves(-60f, 100f))
        assertFalse(ToastDrag.leaves(30f, 0f))
        assertEquals(499f, Fling.carry(1000f), 0.5f)
        assertEquals(10f, Fling.relative(5000f, 80f), 0f)
    }

    /** [then]: a second one, a second and a half after the first. */
    private fun toast(then: Toast? = null): ToastState {
        val state = ToastState()
        compose.mainClock.autoAdvance = false
        compose.setContent {
            val here = androidx.compose.runtime.rememberCoroutineScope()
            androidx.compose.runtime.LaunchedEffect(Unit) {
                val first = here.launch { state.show(Toast("Settled", isError = false)) }
                if (then != null) {
                    kotlinx.coroutines.delay(1_500)
                    first.cancel()
                    state.show(then)
                }
            }
            TrekTheme { Box(Modifier.fillMaxSize()) { Toasts(state) } }
        }
        compose.mainClock.advanceTimeBy(900)
        compose.onNodeWithTag("toast").assertIsDisplayed()
        return state
    }

    private fun drag(dp: Float, ms: Long, steps: Int = 8, up: Boolean = true) = compose.onNodeWithTag("toast").performTouchInput {
        down(center)
        repeat(steps) { moveBy(Offset(0f, dp * density / steps), ms / steps) }
        if (up) up()
    }

    @Test fun flickedUpItGoes() {
        val state = toast()
        drag(-40f, 80)
        assertFalse(state.up)
        repeat(5) { compose.waitForIdle(); compose.mainClock.advanceTimeBy(200) }
        compose.onAllNodesWithTag("toast").assertCountEquals(0)
    }

    @Test fun heldItStaysAndLetGoItStaysTwoSecondsMore() {
        val state = toast()
        drag(30f, 200, up = false)
        compose.mainClock.advanceTimeBy(6_000)
        assertTrue("a finger is on it", state.up)
        compose.onNodeWithTag("toast").performTouchInput { up() }
        compose.mainClock.advanceTimeBy(1_500)
        assertTrue(state.up)
        compose.mainClock.advanceTimeBy(1_000)
        assertFalse(state.up)
    }

    @Test fun aSecondToastUnderTheFingerStaysToo() {
        val state = toast(then = Toast("Pinned", isError = false))
        drag(20f, 200, up = false)
        compose.mainClock.advanceTimeBy(8_000)
        assertEquals("Pinned", state.toast?.text)
        assertTrue("the finger is on this one now", state.up)
        compose.onNodeWithTag("toast").performTouchInput { up() }
        compose.mainClock.advanceTimeBy(2_500)
        assertFalse(state.up)
    }

    @Test fun byItselfItGoesAfterItsTime() {
        val state = toast()
        compose.mainClock.advanceTimeBy(1_800)
        assertTrue(state.up)
        compose.mainClock.advanceTimeBy(600)
        assertFalse(state.up)
    }

    /** A window of its own opens over the app's while a toast is up: it goes on there, and back here. */
    @Test fun aToastStaysUpAsNewThreadOpensAndCloses() {
        val file = File(Files.createTempDirectory("trek").toFile(), "p.bin")
        val model = AppModel(PairingStore(file, Plain), OkHttpClient(), scope, "toast", { "Phone" }).also { it.startDemo() }
        compose.setContent { TrekTheme { TrekRoot(model) } }
        compose.waitUntil(10_000) { model.ui.value.threads.isNotEmpty() }
        compose.mainClock.autoAdvance = false
        fun wait(ms: Long) = repeat((ms / 100).toInt()) { compose.mainClock.advanceTimeBy(100); compose.waitForIdle() }
        model.show("Cloned trail", error = false)
        wait(500)
        compose.onNodeWithTag("shown").assertIsDisplayed()
        compose.onNodeWithTag("new-thread").performClick()
        wait(500)
        compose.onAllNodesWithTag("shown").assertCountEquals(1)
        compose.onNodeWithTag("back").performClick()
        wait(600)
        compose.onAllNodesWithTag("shown").assertCountEquals(1)
        // Its time is what it was.
        wait(4_000)
        compose.onAllNodesWithTag("shown").assertCountEquals(0)
    }

    @Test fun scrollingTheListFoldsTheTabsAndATapUnfoldsThem() {
        val file = File(Files.createTempDirectory("trek").toFile(), "p.bin")
        val model = AppModel(PairingStore(file, Plain), OkHttpClient(), scope, "bars", { "Phone" }).also { it.startDemo() }
        compose.setContent { TrekTheme { TrekRoot(model) } }
        compose.waitUntil(10_000) { model.ui.value.threads.isNotEmpty() }
        fun settle() = repeat(5) { compose.mainClock.advanceTimeBy(250); compose.waitForIdle() }
        settle()
        compose.onNodeWithTag("tab-Settings").assertIsDisplayed()
        compose.onNodeWithTag("waiting").assertIsDisplayed()
        compose.onNodeWithTag("thread-list").performTouchInput { swipeUp() }
        settle()
        compose.onNodeWithTag("folded-tab").assertIsDisplayed()
        compose.onNodeWithTag("folded-search").assertIsDisplayed()
        compose.onNodeWithTag("new-thread").assertIsDisplayed()
        compose.onAllNodesWithTag("tab-Settings").assertCountEquals(0)
        compose.onAllNodesWithTag("waiting").assertCountEquals(0)
        compose.onNodeWithTag("folded-tab").performClick()
        settle()
        compose.onNodeWithTag("tab-Settings").assertIsDisplayed()
        compose.onNodeWithTag("thread-list").performTouchInput { swipeUp() }
        settle()
        compose.onNodeWithTag("thread-list").performTouchInput { swipeDown() }
        settle()
        compose.onNodeWithTag("tab-Settings").assertIsDisplayed()
        // Search takes the bar's other end, open again.
        compose.onNodeWithTag("thread-list").performTouchInput { swipeUp() }
        settle()
        compose.onNodeWithTag("folded-search").performClick()
        settle()
        compose.onNodeWithTag("search-field").assertIsDisplayed()
        compose.onNodeWithTag("tab-Settings").assertIsDisplayed()
    }

    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }
}
