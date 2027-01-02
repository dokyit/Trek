package dev.trek.mobile

import android.content.Context
import android.os.Looper
import android.view.ActionMode
import android.view.Menu
import android.view.View
import android.view.ViewGroup
import android.widget.PopupMenu
import android.widget.TextView
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.geometry.Offset
import androidx.test.core.app.ApplicationProvider
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.demo.DemoSwitches
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.ComposerDraft
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.Transport
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.QuoteToolbar
import dev.trek.mobile.ui.Screen
import dev.trek.mobile.ui.Tab
import dev.trek.mobile.ui.TrekRoot
import dev.trek.mobile.ui.theme.TrekTheme
import java.io.File
import java.nio.file.Files
import java.time.Duration
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The menu over words selected in an answer: Quote and Consult ahead of the system's own, as on the iPhone. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w411dp-h915dp-420dpi")
class QuoteMenuTest {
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

    /** A view that keeps the menu it's asked to put up. */
    private class Under(context: Context) : View(context) {
        var callback: ActionMode.Callback? = null
        override fun startActionMode(callback: ActionMode.Callback, type: Int): ActionMode? {
            this.callback = callback
            return null
        }
    }

    private fun menu(copies: Boolean, consult: (() -> Unit)?): Menu {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val view = Under(context)
        QuoteToolbar(view, {}, { consult }).showMenu(Rect.Zero, if (copies) ({}) else null, null, null) {}
        return PopupMenu(context, view).menu.also { view.callback!!.onCreateActionMode(NoMode, it) }
    }

    private object NoMode : ActionMode() {
        override fun setTitle(title: CharSequence?) {}
        override fun setTitle(resId: Int) {}
        override fun setSubtitle(subtitle: CharSequence?) {}
        override fun setSubtitle(resId: Int) {}
        override fun setCustomView(view: View?) {}
        override fun invalidate() {}
        override fun finish() {}
        override fun getMenu(): Menu? = null
        override fun getTitle(): CharSequence? = null
        override fun getSubtitle(): CharSequence? = null
        override fun getCustomView(): View? = null
        override fun getMenuInflater() = null
    }

    private fun Menu.titles() = (0 until size()).map { getItem(it).title.toString() }

    @Test fun quoteAndConsultComeFirst() {
        assertEquals(listOf("Quote", "Consult", "Copy", "Select all"), menu(copies = true) {}.titles())
        assertEquals(listOf("Quote", "Copy", "Select all"), menu(copies = true, null).titles())
        // Nothing selected yet: nothing to quote or ask about.
        assertEquals(listOf("Select all"), menu(copies = false) {}.titles())
    }

    @Test fun consultOnlyWhereItCanGo() {
        val agents = listOf(AgentOption(key = "codex"))
        val host = HostUi("h", "Desk", ConnectionState.Connected("10.0.0.2"), Transport.Plain, "10.0.0.2", features = listOf("consult"))
        assertTrue(host.consults(agents))
        assertFalse(host.consults(emptyList()))
        assertFalse(host.copy(features = emptyList()).consults(agents))
        assertFalse(host.copy(state = ConnectionState.Stopped).consults(agents))
    }

    // On the screen.

    /** Words of every window up, the menu's own among them. */
    private fun item(title: String): View? {
        fun find(v: View): View? = when {
            v is TextView && v.text?.toString() == title && v.isShown -> v
            v is ViewGroup -> (0 until v.childCount).firstNotNullOfOrNull { find(v.getChildAt(it)) }
            else -> null
        }
        val windows = Class.forName("android.view.WindowManagerGlobal")
        val all = windows.getMethod("getInstance").invoke(null)
        @Suppress("UNCHECKED_CAST")
        val views = windows.getDeclaredField("mViews").apply { isAccessible = true }.get(all) as List<View>
        return views.firstNotNullOfOrNull { find(it) }
    }

    private fun idle() {
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(100))
        compose.mainClock.advanceTimeBy(200)
        compose.waitForIdle()
    }

    @Test fun consultQuotesTheWordsAndKeepsWhoIsPicked() {
        val model = AppModel(
            PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), Plain), OkHttpClient(), scope, "test", { "Phone" },
        ).also { it.startDemo() }
        val key = "${DemoHost.ID}:t-wrap"
        compose.setContent { TrekTheme { TrekRoot(model, startTab = Tab.Threads, start = listOf(Screen.Thread(key))) } }
        compose.waitUntil(10_000) { idle(); compose.onAllNodesWithTag("quote").fetchSemanticsNodes().isNotEmpty() }
        // One consultant picked before.
        val agent = model.ui.value.agents[DemoHost.ID]!!.first { it.models.isNotEmpty() }
        val picked = "consult-model-${agent.key}-${agent.models.first().id}"
        compose.onNodeWithTag("chip-consult").performClick()
        idle()
        compose.onNodeWithTag(picked).performClick()
        idle()
        compose.onNodeWithTag("sheet-done").performClick()
        compose.waitUntil(5_000) { idle(); compose.onAllNodesWithTag("consult-sheet").fetchSemanticsNodes().isEmpty() }
        compose.onNodeWithTag("consult-line").assertExists()

        compose.onAllNodesWithTag("quote").onFirst().performClick()
        compose.waitUntil(5_000) { idle(); compose.onAllNodesWithTag("select-text").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("select-text").performTouchInput { longClick(Offset(80f, 60f)) }
        compose.waitUntil(5_000) { idle(); item("Consult") != null }
        compose.runOnIdle { (item("Consult")!!.parent as View).performClick() }
        compose.waitUntil(5_000) { idle(); compose.onAllNodesWithTag("consult-sheet").fetchSemanticsNodes().isNotEmpty() }
        assertEquals(1, ComposerDraft.of(model.draft(key)).quotes.size)
        compose.onNodeWithTag("consult-line").assertExists()
    }
}
