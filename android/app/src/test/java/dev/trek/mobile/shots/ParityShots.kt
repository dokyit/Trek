package dev.trek.mobile.shots

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.junit4.ComposeContentTestRule
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.RobolectricDeviceQualifiers
import com.github.takahirom.roborazzi.captureScreenRoboImage
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.demo.DemoSwitches
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.MapPrefs
import dev.trek.mobile.phone.PhoneModels
import dev.trek.mobile.phone.PhoneStore
import dev.trek.mobile.phone.SealedBox
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.Places
import dev.trek.mobile.ui.Screen
import dev.trek.mobile.ui.Tab
import dev.trek.mobile.ui.TrekRoot
import dev.trek.mobile.ui.place
import dev.trek.mobile.ui.theme.TrekTheme
import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Rule
import dev.trek.mobile.ui.Breath
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * What the demo shows only once something happens to it: a toast, a first launch, an update, a
 * computer that doesn't answer, and the bars folded on each tab. Pictures as in [ScreenShots].
 */
@OptIn(ExperimentalRoborazziApi::class)
@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = RobolectricDeviceQualifiers.Pixel7)
class ParityShots(private val name: String, private val mode: String) {
    /** Working dots drawn halfway through their breath, lit, as a picture of the iPhone catches them. */
    @Before fun holdBreath() { Breath.now = { Breath.PERIOD_MS / 2 } }

    private class State(
        val tab: Tab = Tab.Threads, val start: List<Screen> = emptyList(), val fresh: Boolean = false,
        /** What the picture must have on it. */
        val shows: String? = null, val before: () -> Unit = {}, val meanwhile: (AppModel) -> Unit = {}, val act: ComposeContentTestRule.() -> Unit = {},
    )

    companion object {
        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}-{1}")
        fun cases() = states.keys.flatMap { listOf(arrayOf<Any>(it, "light"), arrayOf<Any>(it, "dark")) }

        private val sub = listOf(Screen.Thread("${DemoHost.ID}:t-profile-bench"))

        private val states: Map<String, State> = mapOf(
            "bars-basecamp" to State(Tab.Basecamp, shows = "folded-tab", act = { onNodeWithTag("basecamp").performTouchInput { swipeUp() } }),
            "bars-settings" to State(Tab.Settings, shows = "folded-tab", act = { onNodeWithTag("form-list").performTouchInput { swipeUp() } }),
            "bars-search" to State(Tab.Search, shows = "folded-tab", act = {
                onNodeWithTag("search-field").performTextInput("the")
                repeat(4) { Thread.sleep(150); mainClock.advanceTimeBy(250) }
                onAllNodesWithTag("search-list")[0].performTouchInput { swipeUp() }
            }),
            "toast" to State(shows = "shown", start = listOf(Screen.Thread("${DemoHost.ID}:t-chat")), meanwhile = { it.show("Settled") }),
            "toast-error" to State(shows = "shown", meanwhile = { it.show("${DemoHost.NAME} didn't answer. Check that it went through before trying again.", error = true) }),
            "toast-pulled" to State(shows = "shown", meanwhile = { it.show("Paired with Studio") }, act = {
                onNodeWithTag("shown").performTouchInput {
                    down(center)
                    repeat(8) { moveBy(Offset(0f, 8 * density), 30) }
                }
            }),
            "first-launch" to State(shows = "first-launch", fresh = true),
            "first-launch-setup" to State(shows = "setup-sheet", fresh = true, act = { onNodeWithTag("set-up-this-device").performClick() }),
            "update-available" to State(shows = "update-now", before = { DemoSwitches.release = "0.4.83" }),
            "update-building" to State(shows = "update-card", before = { DemoSwitches.release = "0.4.83" }, act = { onNodeWithTag("update-now").performClick() }),
            "settings-update" to State(Tab.Settings, shows = "update-card", before = { DemoSwitches.release = "0.4.83" }),
            "ask-failed-bots" to State(Tab.Basecamp, listOf(place(Places.BOTS)), shows = "try-again", before = { DemoSwitches.asksFail = true }),
            "ask-failed-basecamp" to State(Tab.Basecamp, shows = "try-again", before = { DemoSwitches.asksFail = true }),
            "ask-waiting-basecamp" to State(Tab.Basecamp, before = { DemoSwitches.asksWait = true }),
            "sub-agent-menu" to State(shows = "side-chat", start = sub, act = { onNodeWithContentDescription("Sub-agent actions").performClick() }),
            "sub-agent-side" to State(start = sub, act = {
                onNodeWithContentDescription("Sub-agent actions").performClick()
                waitForIdle()
                onNodeWithTag("side-chat").performClick()
            }),
        )
    }

    @get:Rule val compose = createComposeRule()

    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @After fun stop() {
        DemoSwitches.reset()
        scope.cancel()
    }

    private fun settle(times: Int) {
        repeat(times) {
            Thread.sleep(120)
            compose.mainClock.advanceTimeBy(250)
        }
        compose.waitForIdle()
    }

    @Test fun state() {
        RuntimeEnvironment.setQualifiers(if (mode == "dark") "+night" else "+notnight")
        val s = states.getValue(name)
        s.before()
        val dir = Files.createTempDirectory("trek").toFile()
        val http = OkHttpClient()
        val phone = if (s.fresh) PhoneModels(MapPrefs(), SealedBox(File(dir, "phone.bin"), Plain), http, scope, PhoneStore(File(dir, "PhoneThreads"))) else null
        val model = AppModel(PairingStore(File(dir, "p.bin"), Plain), http, scope, "0.4.82", { "Phone" }, phone = phone)
        if (s.fresh) model.start() else model.startDemo()
        compose.setContent { TrekTheme { TrekRoot(model, startTab = s.tab, start = s.start) } }
        compose.waitUntil(10_000) { model.ui.value.run { hosts.isNotEmpty() && hosts.all { it.connected } && (s.fresh || threads.isNotEmpty()) } }
        settle(6)
        s.meanwhile(model)
        settle(3)
        s.act(compose)
        settle(4)
        s.shows?.let { compose.onAllNodesWithTag(it, useUnmergedTree = true).fetchSemanticsNodes().ifEmpty { throw AssertionError("$name: no $it on the screen") } }
        captureScreenRoboImage("build/outputs/roborazzi/$name-$mode.png")
    }
}
