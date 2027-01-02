package dev.trek.mobile.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.unit.dp
import com.github.takahirom.roborazzi.captureRoboImage
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.Limit
import dev.trek.mobile.proto.Provider
import dev.trek.mobile.ui.ProviderCard
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekTheme
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** A plan as a computer sends it: just read, a while ago, long ago, and with one limit older than the other. Pictures as in [QuoteShots]. */
@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w412dp-h320dp-480dpi")
class UsageShots(private val name: String, private val mode: String) {
    companion object {
        private const val MINUTE = 60_000L
        private const val WARNING = "These numbers are 3h old. Trek couldn't get newer ones."

        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}-{1}")
        fun cases() = listOf("fresh", "aging", "old", "kept").flatMap { listOf(arrayOf<Any>(it, "light"), arrayOf<Any>(it, "dark")) }
    }

    @get:Rule val compose = createComposeRule()

    @Test fun plan() {
        if (mode == "dark") RuntimeEnvironment.setQualifiers("+night")
        val now = System.currentTimeMillis()
        val ago = { minutes: Int -> now - minutes * MINUTE - 5000 }
        val resets = now + 133 * 60 * MINUTE
        val week = Limit("Weekly limit", 22.0, resets, "7d")
        val fable = Limit("Weekly · Fable", 12.0, resets, "7d")
        val plan = Provider(AgentRef("claude-code", "Claude Code", "claude-code"), plan = "Claude Max", limits = listOf(week, fable))
        val shown = when (name) {
            "aging" -> plan.copy(as_of = ago(12))
            "old" -> plan.copy(error = WARNING)
            "kept" -> plan.copy(limits = listOf(week.copy(percent = 25.0), fable.copy(as_of = ago(180))), as_of = ago(180))
            else -> plan
        }
        compose.setContent {
            TrekTheme { Box(Modifier.fillMaxSize().background(Trek.colors.window).padding(16.dp)) { ProviderCard(shown, emptyList(), null) {} } }
        }
        compose.onNodeWithText("Weekly · Fable").assertIsDisplayed()
        val says = mapOf("aging" to "As of 12m ago", "old" to WARNING, "kept" to "As of 3h ago")
        says[name]?.let { compose.onNodeWithText(it, substring = true).assertIsDisplayed() }
        compose.onAllNodesWithText("As of", substring = true).assertCountEquals(if (name == "aging" || name == "kept") 1 else 0)
        compose.onRoot().captureRoboImage("build/outputs/roborazzi/usage-$name-$mode.png")
    }
}
