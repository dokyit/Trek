package dev.trek.mobile

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import dev.trek.mobile.model.RowAction
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.ui.TurnActions
import dev.trek.mobile.ui.theme.TrekTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** A turn's "…" menu: "Retry with" is one row, and the models are a menu of its own, as on the iPhone. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class RowMenuTest {
    @get:Rule val compose = createComposeRule()
    private val asked = mutableListOf<RowAction>()
    private val models = listOf(ModelOption("a", "Model A"), ModelOption("b", "Model B"))

    private fun menu(busy: Boolean = false, models: List<ModelOption> = this.models) {
        compose.setContent { TrekTheme { TurnActions("e", 4, null, latest = true, busy = busy, models = models, act = { asked += it }) } }
        compose.onNodeWithTag("turn-menu").performClick()
    }

    @Test fun retryWithOpensTheModels() {
        menu()
        compose.onAllNodesWithText("Model A").assertCountEquals(0)
        compose.onNodeWithText("Retry with").performClick()
        compose.onNodeWithText("Model B").performClick()
        compose.runOnIdle { assertEquals(listOf<RowAction>(RowAction.Retry("e", models[1])), asked) }
    }

    @Test fun itWaitsForTheTurnUnderWay() {
        menu(busy = true)
        compose.onNodeWithText("Retry with").performClick()
        compose.onAllNodesWithText("Model A").assertCountEquals(0)
        compose.onNodeWithText("Undo this turn").performClick()
        compose.runOnIdle { assertEquals(emptyList<RowAction>(), asked) }
    }

    /** A turn starts while the models are up: none of them does anything any more. */
    @Test fun theModelsWaitForItToo() {
        var busy by mutableStateOf(false)
        compose.setContent { TrekTheme { TurnActions("e", 4, null, latest = true, busy = busy, models = models, act = { asked += it }) } }
        compose.onNodeWithTag("turn-menu").performClick()
        compose.onNodeWithText("Retry with").performClick()
        compose.runOnIdle { busy = true }
        compose.onNodeWithText("Model B").performClick()
        compose.runOnIdle { assertEquals(emptyList<RowAction>(), asked) }
        compose.runOnIdle { busy = false }
        compose.onNodeWithText("Model B").performClick()
        compose.runOnIdle { assertEquals(listOf<RowAction>(RowAction.Retry("e", models[1])), asked) }
    }

    @Test fun withoutModelsThereIsNoSuchRow() {
        menu(models = emptyList())
        compose.onAllNodesWithText("Retry with").assertCountEquals(0)
    }
}
