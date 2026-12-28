package dev.trek.mobile.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.trek.mobile.model.LongText
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/** Under a folded message: "Show all · 2.1 MB", which opens the whole of it. */
@Composable
internal fun ShowAll(text: String) {
    val c = Trek.colors
    var open by remember { mutableStateOf(false) }
    val size = remember(text) { LongText.size(text) }
    val source = remember { MutableInteractionSource() }
    Row(
        Modifier.pressable(source, small = true).clickable(source, indication = null, role = Role.Button) { open = true }
            .heightIn(min = 28.dp).testTag("show-all"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Symbol(TrekSymbol.text, 13f, c.link)
        Text("Show all · $size", style = TrekType.inter(13f, FontWeight.Medium), color = c.link)
    }
    if (open) LongTextSheet("Your message", text, onDismiss = { open = false })
}
