package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.ui.form.formGround
import dev.trek.mobile.ui.phone.PhoneModelsPage
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.launch

/**
 * The list with nothing in it and no computer paired: start a thread on this phone (the "New
 * thread" button) or choose what runs it, pair with Trek on a computer, or look around the demo.
 */
@Composable
internal fun FirstLaunchEmpty(onPair: () -> Unit, onSetUp: () -> Unit, onDemo: () -> Unit) {
    val c = Trek.colors
    Column(
        Modifier.fillMaxWidth().wrapContentWidth().widthIn(max = 420.dp + 80.dp).fillMaxWidth().padding(horizontal = 40.dp, vertical = 48.dp).testTag("first-launch"),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Symbol(TrekSymbol.threads, 44f, c.muted, Modifier.padding(bottom = 4.dp))
        Text("No threads yet", style = TrekType.inter(20f, FontWeight.SemiBold), color = c.text, modifier = Modifier.semantics { heading() })
        Text(
            "Start one here: it runs on this ${ThisDevice.NOUN}. Or pair with Trek on your Mac to see its agents’ threads.",
            style = TrekType.subheadline, color = c.muted, textAlign = TextAlign.Center,
        )
        BigButton("Pair with your Mac", onPair, Modifier.padding(top = 10.dp).testTag("pair"), icon = R.drawable.ic_qrcode_viewfinder)
        BigButton("Set up this ${ThisDevice.NOUN}", onSetUp, Modifier.testTag("set-up-this-device"))
        BigButton("Explore the demo", onDemo, Modifier.testTag("demo"))
    }
}

/** One of the page's large buttons, 54dp tall and as wide as it gets: the ink with an [icon], else flat grey glass. */
@Composable
private fun BigButton(text: String, onClick: () -> Unit, modifier: Modifier, icon: Int? = null) {
    val c = Trek.colors
    val source = remember { MutableInteractionSource() }
    val filled = icon != null
    Row(
        modifier.fillMaxWidth().pressable(source).clip(CircleShape).background(if (filled) c.text else if (c.dark) Color(0xFF282E3A) else Color(0xFFF2F2F3))
            .then(if (filled) Modifier else Modifier.border(0.67.dp, if (c.dark) Color(0xFF373D48) else Color(0xFFE0E1E2), CircleShape))
            .clickable(source, null, role = Role.Button, onClick = onClick).heightIn(min = 54.dp).padding(horizontal = 20.dp),
        horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically,
    ) {
        val ink = if (filled) c.window else c.text
        icon?.let {
            Symbol(it, 19f, ink)
            Spacer(Modifier.width(17.dp))
        }
        Text(text, style = TrekType.inter(17f, if (filled) FontWeight.SemiBold else FontWeight.Normal), color = ink)
    }
}

/** What runs this phone's own threads, chosen in a sheet over the empty list, with the pages it opens in it. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun PhoneSetupSheet(model: AppModel, onClosed: () -> Unit) {
    val pages = rememberSaveable(saver = TabPages.Saver) { TabPages(emptyList()) }
    val scope = rememberCoroutineScope()
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    fun done() { scope.launch { state.hide() }.invokeOnCompletion { if (!state.isVisible) onClosed() } }
    val nav = remember {
        object : Nav {
            override fun push(screen: Screen) { if (screen is Screen.Place) pages.push(screen) }
            override fun pop() = pages.pop()
            override fun close(page: Screen.Place, through: String?) = pages.close(page, through)
            override fun isOpen(page: Screen.Place) = page in pages.stack
            override fun tab(to: Tab) = done()
        }
    }
    FullSheet(state, onClosed, Trek.colors.formGround, Modifier.testTag("setup-sheet")) {
        CompositionLocalProvider(LocalInSheet provides true) {
            PlaceStack(model, pages, nav, inFront = true) { PhoneModelsPage(model, nav, onDone = ::done) }
        }
    }
}
