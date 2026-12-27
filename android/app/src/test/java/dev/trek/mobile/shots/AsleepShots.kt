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
import dev.trek.mobile.model.HostPower
import dev.trek.mobile.model.HostUi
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

/** The banner of a computer that Windows pauses while it sleeps on battery. Pictures as in [QuoteShots]. */
@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w412dp-h240dp-480dpi")
class AsleepShots(private val name: String, private val mode: String) {
    companion object {
        private val pc = HostUi(
            "pc", "Studio PC", ConnectionState.Searching("Studio PC isn't answering. Is it awake, with Trek open and on this network or Tailscale?", waiting = true),
            Transport.Tls(CertificatePin.Full("ab".repeat(32))), "192.168.1.20:7420", platform = "windows",
            power = HostPower(pauses = true, on_battery = true),
        )
        private val slept = pc.copy(sleptAt = java.time.ZonedDateTime.now().withHour(15).withMinute(19).toInstant().toEpochMilli())
        private val states = mapOf("slept" to slept, "slept-largest" to slept, "quiet" to pc)

        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}-{1}")
        fun cases() = states.keys.flatMap { listOf(arrayOf<Any>(it, "light"), arrayOf<Any>(it, "dark")) }
    }

    @get:Rule val compose = createComposeRule()

    @Test fun banner() {
        if (mode == "dark") RuntimeEnvironment.setQualifiers("+night")
        if (name.endsWith("-largest")) {
            RuntimeEnvironment.setQualifiers("+w360dp-h640dp")
            RuntimeEnvironment.setFontScale(2f)
        }
        val h = states.getValue(name)
        compose.mainClock.autoAdvance = false
        compose.setContent {
            TrekTheme {
                Column(Modifier.fillMaxSize().background(Trek.colors.window)) {
                    LargeTitle("Threads")
                    Column(Modifier.padding(horizontal = 16.dp, vertical = 4.dp)) { ConnectionBanner(h, onRetry = {}, onPairAgain = {}) }
                }
            }
        }
        compose.mainClock.advanceTimeBy(500)
        compose.onNodeWithText("Press a key on it", substring = true, ignoreCase = true).assertIsDisplayed()
        compose.onRoot().captureRoboImage("build/outputs/roborazzi/asleep-$name-$mode.png")
    }
}
