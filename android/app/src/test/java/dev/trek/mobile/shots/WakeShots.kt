package dev.trek.mobile.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.unit.dp
import com.github.takahirom.roborazzi.captureRoboImage
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.UiState
import dev.trek.mobile.model.offersWake
import dev.trek.mobile.net.CertificatePin
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.Transport
import dev.trek.mobile.ui.ConnectionBanner
import dev.trek.mobile.ui.LargeTitle
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekTheme
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** A computer's banner from when it can be woken until it hasn't answered. Pictures as in [QuoteShots]. */
@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w412dp-h240dp-480dpi")
class WakeShots(private val name: String, private val mode: String) {
    companion object {
        private const val NO_ANSWER = "Studio didn't answer in 90 seconds. It may be off, not set to wake, or Trek may be closed there."
        private val pin = Transport.Tls(CertificatePin.Full("ab".repeat(32)))
        private val studio = HostUi(
            "studio", "Studio", ConnectionState.Searching("Studio isn't answering. Is it awake, with Trek open and on this network or Tailscale?", waiting = true),
            pin, "192.168.1.20:7420", platform = "macos",
        )
        private val laptop = HostUi("laptop", "Laptop", ConnectionState.Connected("192.168.1.21:7420"), pin, "192.168.1.21:7420", canWake = setOf("studio"))
        private val states = mapOf(
            "wake" to studio,
            "wake-large" to studio,
            "long-name-largest" to studio.copy(name = "Studio in the garden office"),
            "wake-largest" to studio,
            "only-try-now" to studio,
            "no-answer-largest" to studio.copy(wakeFailed = NO_ANSWER),
            "waking" to studio.copy(waking = 1),
            "no-answer" to studio.copy(wakeFailed = NO_ANSWER),
            "slept" to studio.copy(sleptAt = java.time.ZonedDateTime.now().withHour(15).withMinute(19).toInstant().toEpochMilli()),
        )

        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}-{1}")
        fun cases() = states.keys.flatMap { listOf(arrayOf<Any>(it, "light"), arrayOf<Any>(it, "dark")) }
    }

    @get:Rule val compose = createComposeRule()

    @Test fun banner() {
        if (mode == "dark") RuntimeEnvironment.setQualifiers("+night")
        val scale = when { name.endsWith("-largest") -> 2f; name.endsWith("-large") -> 1.5f; else -> 1f }
        if (scale > 1f) {
            RuntimeEnvironment.setQualifiers("+w360dp-h480dp")
            RuntimeEnvironment.setFontScale(scale)
        }
        val h = states.getValue(name)
        val offers = UiState(hosts = if (name == "only-try-now") listOf(h) else listOf(h, laptop)).offersWake(h)
        compose.mainClock.autoAdvance = false
        compose.setContent {
            TrekTheme {
                Column(Modifier.fillMaxSize().background(Trek.colors.window)) {
                    LargeTitle("Threads")
                    Column(Modifier.padding(horizontal = 16.dp, vertical = 4.dp)) {
                        ConnectionBanner(h, onRetry = {}, onPairAgain = {}, onWake = {}.takeIf { offers })
                    }
                }
            }
        }
        compose.mainClock.advanceTimeBy(500)
        if (name == "waking") for (gone in listOf("Wake", "Try now")) compose.onNodeWithText(gone).assertDoesNotExist()
        else for (there in listOfNotNull("Wake".takeIf { offers }, "Try now")) compose.onNodeWithText(there).assertIsDisplayed()
        compose.onNodeWithText(h.name).assertIsDisplayed()
        compose.onRoot().captureRoboImage("build/outputs/roborazzi/wake-$name-$mode.png")
    }
}
