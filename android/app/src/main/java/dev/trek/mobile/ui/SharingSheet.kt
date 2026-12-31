package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.SharingConsent
import dev.trek.mobile.model.SharingWords
import dev.trek.mobile.ui.form.openUrl
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.launch

/**
 * "Send to Claude Code?": before the first message leaves this phone (and before the first to an
 * agent whose provider hasn't been named yet), where it goes, in a few plain lines. Allow sends what
 * waited; Not now, or swiping it away, sends nothing and leaves it where it was typed.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SharingSheet(model: AppModel) {
    val asked by model.sharing.waiting.collectAsStateWithLifecycle()
    val waiting = asked ?: return
    // Another question is another sheet: it opens from the start.
    key(waiting) {
        val c = Trek.colors
        val context = LocalContext.current
        val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
        val scope = rememberCoroutineScope()
        val r = waiting.ask.recipient
        val words = SharingWords.of(r, waiting.ask.machine)
        // The screen that asked is being made anew (the phone turned): nothing went, and its words are in its draft.
        DisposableEffect(waiting) { onDispose { model.sharing.answer(waiting, false) } }
        // The sheet slides away, then what waited goes.
        fun answer(allow: Boolean) { scope.launch { try { sheet.hide() } finally { model.sharing.answer(waiting, allow) } } }
        ModalBottomSheet({ model.sharing.answer(waiting, false) }, sheetState = sheet, containerColor = c.window) {
            Column(
                Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 24.dp, end = 24.dp, bottom = 12.dp).testTag("sharing-sheet"),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(18.dp),
            ) {
                Icon(painterResource(TrekSymbol.send), null, tint = c.text, modifier = Modifier.size(38.4.dp))
                Text(words.title, style = TrekType.inter(22f, FontWeight.SemiBold), color = c.text, textAlign = TextAlign.Center, modifier = Modifier.semantics { heading() })
                Column(
                    Modifier.fillMaxWidth().background(c.text.copy(alpha = 0.05f), RoundedCornerShape(16.dp)).padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(14.dp),
                ) {
                    Line(TrekSymbol.computer, 18.dp, words.computer)
                    if (r.local) Line(TrekSymbol.models, 18.dp, words.agent) else Line(R.drawable.ic_cloud, 18.3.dp, words.agent)
                    Line(TrekSymbol.supervised, 18.dp, words.trek)
                }
                Column(Modifier.fillMaxWidth().padding(top = 4.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    InkButton("Allow", { answer(true) }, Modifier.fillMaxWidth().testTag("sharing-allow"))
                    QuietButton("Not now", { answer(false) }, Modifier.fillMaxWidth().testTag("sharing-not-now"))
                }
                Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text("Not now sends nothing. You can change this in Settings › Privacy.", style = TrekType.footnote, color = c.muted, textAlign = TextAlign.Center)
                    Row(
                        Modifier.heightIn(min = 32.dp).clickable(role = Role.Button) { openUrl(context, SharingConsent.POLICY) },
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Text("Privacy policy", style = TrekType.footnote, color = c.link)
                        Icon(painterResource(R.drawable.ic_arrow_up_right), null, tint = c.link, modifier = Modifier.size(14.4.dp))
                    }
                }
            }
        }
    }
}

@Composable
private fun Line(icon: Int, size: Dp, text: String) {
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Box(Modifier.width(24.dp).heightIn(min = 20.dp), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), null, tint = Trek.colors.muted, modifier = Modifier.requiredSize(size))
        }
        Text(text, style = TrekType.subheadline, color = Trek.colors.text)
    }
}
