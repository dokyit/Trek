package dev.trek.mobile

import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.assertHeightIsEqualTo
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.unit.dp
import dev.trek.mobile.proto.Steer
import dev.trek.mobile.ui.SteersStrip
import dev.trek.mobile.ui.theme.TrekTheme
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w360dp-h640dp-480dpi")
class SteersStripTest {
    @get:Rule val compose = createComposeRule()

    @Test fun waitingMessagesLeaveRoomForTheComposer() {
        val waiting = Steer("", "Read at its next step", images = 1)
        val read = Steer("Earlier message", "Read", read = true)
        val rows = mutableStateOf(listOf(waiting))
        compose.setContent { TrekTheme { SteersStrip(rows.value) { error("No action offered") } } }
        val strip = compose.onNodeWithTag("steers-strip")
        fun height() = strip.getUnclippedBoundsInRoot().run { bottom - top }
        val one = height()
        assertTrue(one >= 44.dp && one < 70.dp)
        compose.onNodeWithText("1 image").assertIsDisplayed()
        compose.runOnIdle { rows.value = listOf(waiting, read) }
        compose.onNodeWithText("Read").assertIsDisplayed()
        compose.onNodeWithText("Send now").assertDoesNotExist()
        assertTrue(height() > one)
        compose.runOnIdle { rows.value = List(12) { waiting.copy(text = "Message $it") } }
        strip.assertHeightIsEqualTo(156.dp)
        compose.onNodeWithText("Message 11").performScrollTo().assertIsDisplayed()
        compose.runOnIdle { rows.value = emptyList() }
        strip.assertDoesNotExist()
    }
}
