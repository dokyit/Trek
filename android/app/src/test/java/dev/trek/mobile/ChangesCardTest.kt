package dev.trek.mobile

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.requiredHeight
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertHeightIsEqualTo
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.unit.dp
import dev.trek.mobile.proto.ChangedFile
import dev.trek.mobile.ui.ChangesCard
import dev.trek.mobile.ui.changeFolders
import dev.trek.mobile.ui.firstChanges
import dev.trek.mobile.ui.theme.TrekTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The card under a finished turn lists the first files, then "Show N more" (the iPhone's `ChangesCardTests`). */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class ChangesCardTest {
    @get:Rule val compose = createComposeRule()

    private fun files(n: Int, perFolder: Int = 10) = (0 until n).map { ChangedFile("area${it / 70}/part${it / perFolder}/File$it.kt", "modified", added = it) }

    private fun rows() = compose.onAllNodes(SemanticsMatcher("a file's row") { it.config.getOrNull(SemanticsProperties.TestTag)?.startsWith("changed-") == true })
        .fetchSemanticsNodes().size

    private fun show(files: List<ChangedFile>, opened: (String?) -> Unit = {}) = compose.setContent {
        TrekTheme { Box(Modifier.requiredHeight(800.dp).verticalScroll(rememberScrollState())) { ChangesCard(files, "trek", opened) } }
    }

    /** What the computer sends for a run GitHub hasn't named yet. */
    @Test fun aListOfNoFilesDrawsNothing() {
        compose.setContent { TrekTheme { Box(Modifier.testTag("row")) { ChangesCard(emptyList(), "trek") } } }
        compose.onNodeWithTag("changes").assertDoesNotExist()
        compose.onNodeWithTag("row").assertHeightIsEqualTo(0.dp)
    }

    @Test fun aLongListDrawsItsFirstFilesAndTheRestAreInTheList() {
        var opened = 0
        show(files(400)) { if (it == null) opened += 1 }
        assertEquals(8, rows())
        compose.onNodeWithTag("changes-more").performScrollTo().performClick()
        compose.runOnIdle { assertEquals(1, opened) }
        assertEquals(8, rows())
    }

    @Test fun theRestComeInTheCardWhenTheyFit() {
        show(files(30))
        assertEquals(8, rows())
        compose.onNodeWithTag("changes-more").performScrollTo().performClick()
        assertEquals(30, rows())
        compose.onNodeWithTag("changes-more").performScrollTo().performClick()
        assertEquals(8, rows())
    }

    @Test fun aFoldedFolderGivesItsPlaceToTheNextOnesFiles() {
        val groups = changeFolders(files(30, perFolder = 6))
        assertEquals(listOf(6, 2), firstChanges(groups, emptySet()).map { it.files.size })
        assertEquals(listOf(0, 6, 2), firstChanges(groups, setOf(groups[0].first)).map { it.files.size })
        val many = changeFolders(files(400))
        assertEquals(8, firstChanges(many, many.map { it.first }.toSet()).size)
    }
}
