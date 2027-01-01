package dev.trek.mobile.shots

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.RobolectricDeviceQualifiers
import com.github.takahirom.roborazzi.captureScreenRoboImage
import dev.trek.mobile.demo.DemoStage
import dev.trek.mobile.demo.DemoSwitches
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.AppearanceKey
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.Breath
import dev.trek.mobile.ui.Places
import dev.trek.mobile.ui.Screen
import dev.trek.mobile.ui.Tab
import dev.trek.mobile.ui.TrekRoot
import dev.trek.mobile.ui.theme.TrekTheme
import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.serialization.json.jsonObject
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The pull requests' page over the demo computer in each of its states, light, dark and with art,
 * at the largest text too; its door on Basecamp; and what a row says to TalkBack and opens.
 */
@RunWith(ParameterizedRobolectricTestRunner::class)
@OptIn(ExperimentalRoborazziApi::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = RobolectricDeviceQualifiers.Pixel7)
class PullShots(private val name: String, private val state: String?) {
    companion object {
        @JvmStatic @ParameterizedRobolectricTestRunner.Parameters(name = "{0}")
        fun cases() = listOf(
            "night" to null, "paper" to null, "console-aosta" to null, "air-paper" to null, "basecamp-night" to null, "basecamp-paper" to null, "largest-night" to null, "largest-paper" to null,
            "long-night" to "long", "long-paper" to "long", "closed-night" to null, "empty-night" to "empty", "signed-out-night" to "signed-out",
            "no-gh-paper" to "no-gh", "no-projects-paper" to "no-projects", "limited-paper" to "limited",
        ).map { arrayOf(it.first, it.second) }
    }

    @get:Rule val compose = createComposeRule()
    private object Plain : Sealer { override fun seal(plain: ByteArray) = plain; override fun open(sealed: ByteArray) = sealed }
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    @After fun stop() {
        scope.cancel()
        DemoSwitches.pulls = null
    }

    @Test fun screen() {
        DemoSwitches.pulls = state
        Breath.now = { Breath.PERIOD_MS / 2 }
        if (name.startsWith("largest")) RuntimeEnvironment.setFontScale(2f)
        if (!name.endsWith("paper")) RuntimeEnvironment.setQualifiers("+night")
        val dir = Files.createTempDirectory("trek").toFile()
        val model = AppModel(PairingStore(File(dir, "p.bin"), Plain), OkHttpClient(), scope, "shots", { "Phone" }).also { it.startDemo(DemoStage.BUSY) }
        model.looks.set(AppearanceKey.TREK_THEME, name.substringBefore('-').takeIf { it == "console" || it == "air" } ?: "trek")
        if (name.endsWith("aosta")) {
            model.looks.set(AppearanceKey.BACKGROUND, "builtin:paintings/aosta")
            model.looks.set(AppearanceKey.PLACEMENT, "chat")
        }
        val basecamp = name.startsWith("basecamp")
        val start = if (basecamp) emptyList() else listOf(Screen.Place(Places.PULL_REQUESTS))
        compose.setContent { TrekTheme(model.looks) { TrekRoot(model, startTab = Tab.Basecamp, start = start) } }
        compose.waitUntil(10_000) { model.ui.value.hosts.all { it.connected } && model.ui.value.threads.isNotEmpty() }
        settle()
        if (name.startsWith("closed")) {
            compose.onNodeWithTag("pull-requests").performScrollToNode(hasTestTag("pulls-closed"))
            compose.onNodeWithTag("pulls-closed").performClick()
            settle()
            compose.onNodeWithTag("pull-requests").performScrollToNode(hasTestTag("pull-405"))
        }
        compose.waitForIdle()
        captureScreenRoboImage("build/outputs/roborazzi/pulls-$name.png")
        when (name) {
            "night" -> opensItsThread()
            "paper" -> showsWhatComesInAbove(model)
            "basecamp-night" -> {
                compose.onNodeWithTag("place-${Places.PULL_REQUESTS}").performClick()
                settle()
                compose.onNodeWithTag("pull-128").assertIsDisplayed()
            }
            "signed-out-night" -> compose.onNodeWithText("No pull requests to show").assertIsDisplayed()
            "empty-night" -> compose.onNodeWithText("No open pull requests").assertIsDisplayed()
        }
    }

    private fun settle() {
        repeat(8) { Thread.sleep(150); compose.mainClock.advanceTimeBy(250) }
        compose.waitForIdle()
    }

    /** What the computer says later stands above the rows: it's seen without a scroll. */
    private fun showsWhatComesInAbove(model: AppModel) {
        val feed = model.pulls(model.ui.value.hosts.first { it.connected }.hostId)
        val rev = feed.held.value.list!!.rev
        val change = """{"from":$rev,"rev":${rev + 1},"status":{"read_at":1,"problems":[{"why":"offline"}]}}"""
        compose.runOnIdle { feed.heard(ServerMessage.Reply("pull_requests_changed", null, wireJson.parseToJsonElement(change).jsonObject)) }
        settle()
        // (Under the bar counts as displayed.)
        fun at(text: String) = compose.onNodeWithText(text, substring = true).fetchSemanticsNode().boundsInRoot
        val (line, bar) = at("reach GitHub") to at(" · from ")
        assertTrue("$line under $bar", line.top >= bar.bottom)
    }

    private fun opensItsThread() {
        val row = compose.onNodeWithTag("pull-128").fetchSemanticsNode().config
        val said = row.getOrNull(SemanticsProperties.ContentDescription)?.single().orEmpty()
        assertTrue(said, said.startsWith("Refresh sessions in the auth middleware, Ready to merge, 14 passed, Approved, pull request 128 in atlas-web, 1 of 3 in a stack, thread "))
        assertEquals("Opens its thread", row.getOrNull(SemanticsActions.OnClick)?.label)
        assertEquals("Opens it on GitHub", compose.onNodeWithTag("pull-412").fetchSemanticsNode().config.getOrNull(SemanticsActions.OnClick)?.label)
        compose.onNodeWithTag("pull-128").performClick()
        settle()
        compose.onNodeWithTag("pull-requests").assertDoesNotExist()
    }
}
