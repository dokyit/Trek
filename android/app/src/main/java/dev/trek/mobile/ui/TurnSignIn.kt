package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.TurnSignIn
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/** How asking the computer to open a sign-in goes. */
internal class TurnSignInAsk {
    var asking by mutableStateOf(false)
        private set
    /** It opened there, where it's finished. */
    var opened by mutableStateOf(false)
        private set
    /** Why the computer didn't open it. */
    var refused by mutableStateOf<String?>(null)
        private set

    suspend fun ask(send: suspend () -> Unit) {
        if (asking) return
        asking = true
        refused = null
        try {
            send()
            opened = true
        } catch (e: RequestFailed) {
            refused = e.message ?: "The computer didn't take that."
        } finally {
            asking = false
        }
    }
}

/**
 * Under a turn that failed because its agent isn't signed in: the computer's own button for it.
 * The sign-in opens there, where it's finished.
 */
@Composable
internal fun TurnSignInRow(offer: TurnSignIn, computer: String, ask: TurnSignInAsk, onAsk: () -> Unit) {
    val c = Trek.colors
    val shape = RoundedCornerShape(10.dp)
    Column(Modifier.fillMaxWidth().padding(top = 2.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Box(
            Modifier.alpha(if (ask.asking) 0.5f else 1f).clip(shape).background(c.surface).border(1.dp, c.text.copy(alpha = 0.18f), shape)
                .clickable(enabled = !ask.asking, role = Role.Button, onClick = onAsk).testTag("turn-sign-in")
                .heightIn(min = 48.dp).padding(horizontal = 16.dp, vertical = 8.dp),
            contentAlignment = Alignment.Center,
        ) { Text(if (ask.opened) "Open again" else offer.label, style = TrekType.inter(15f, FontWeight.SemiBold), color = c.text) }
        val refused = ask.refused
        if (refused != null) Text(refused, style = TrekType.footnote, color = c.failed)
        else if (ask.opened) Text("Finish signing in on $computer.", style = TrekType.footnote, color = c.muted)
    }
}
