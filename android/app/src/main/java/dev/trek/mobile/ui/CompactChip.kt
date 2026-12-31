package dev.trek.mobile.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.proto.CompactOffer
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * "Compact", once a large thread's prompt cache has gone: the next message would re-read the whole
 * context at full price. Why is a tap on the info mark away; ✕ dismisses it until the thread is
 * next active. As the iPhone's `CompactChip` and the computer's own.
 */
@Composable
fun CompactChip(offer: CompactOffer, onCompact: () -> Unit, onDismiss: () -> Unit) {
    val c = Trek.colors
    var why by remember { mutableStateOf(false) }
    Row(
        Modifier.heightIn(min = 32.dp).glass(CircleShape).padding(start = 12.dp, end = 6.dp).testTag("compact-chip"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(
            Modifier.clip(CircleShape).clickable(role = Role.Button, onClickLabel = offer.why.ifEmpty { null }) { onCompact(); onDismiss() }
                .semantics(mergeDescendants = true) { contentDescription = "Compact the conversation" }.testTag("compact"),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Icon(painterResource(TrekSymbol.compactSemibold), null, tint = c.muted, modifier = Modifier.size(sym(11f)))
            Text("Compact", style = TrekType.inter(13f), color = c.text, maxLines = 1)
        }
        Box {
            Icon(
                painterResource(TrekSymbol.about), "Why compact", tint = c.muted,
                modifier = Modifier.clip(CircleShape).clickable(role = Role.Button) { why = true }.size(sym(12f)).testTag("compact-why"),
            )
            AnchoredMenu(why, { why = false }) {
                Box(Modifier.glass(RoundedCornerShape(Trek.corner(14f)), solid = true).widthIn(max = 300.dp).padding(14.dp)) {
                    Text(offer.why, style = TrekType.footnote, color = c.text)
                }
            }
        }
        Box(
            Modifier.size(18.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onDismiss)
                .semantics { contentDescription = "Dismiss" }.testTag("compact-dismiss"),
            contentAlignment = Alignment.Center,
        ) {
            Icon(painterResource(R.drawable.ic_xmark), null, tint = c.muted.copy(alpha = 0.8f), modifier = Modifier.size(sym(9f)))
        }
    }
}
