package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.trek.mobile.proto.CommandInfo
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * The `/` picker above the composer, as the iPhone's: the thread's slash commands that match
 * what's typed after the slash (see [dev.trek.mobile.model.CommandRules]). Tapping one puts it in
 * the message, ready for its arguments.
 */
@Composable
fun CommandPicker(commands: List<CommandInfo>, onPick: (CommandInfo) -> Unit, modifier: Modifier = Modifier) {
    if (commands.isEmpty()) return
    LazyColumn(
        modifier.fillMaxWidth().heightIn(max = minOf(commands.size * 54 + 12, 236).dp).glass(RoundedCornerShape(22.dp))
            .semantics { contentDescription = "Commands" }.testTag("commands"),
        contentPadding = PaddingValues(6.dp),
    ) {
        items(commands, key = { it.name }) { c -> CommandRow(c) { onPick(c) } }
    }
}

@Composable
private fun CommandRow(c: CommandInfo, onClick: () -> Unit) {
    val t = Trek.colors
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 8.dp).testTag("command-${c.name}"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(
            Modifier.size(26.dp).clip(RoundedCornerShape(7.dp)).background(t.text.copy(alpha = 0.06f)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                painterResource(commandIcon(c)), null, tint = if (c.trek) t.accent else t.muted,
                modifier = Modifier.requiredSize(sym(13f)),
            )
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(1.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    "/${c.name}", style = TrekType.mono(15f, FontWeight.Medium), color = t.text,
                    maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false),
                )
                if (c.kind == "skill" || c.kind == "agent") Text(
                    c.kind, style = TrekType.inter(11f, FontWeight.SemiBold), color = t.muted,
                    modifier = Modifier.clip(CircleShape).background(t.text.copy(alpha = 0.07f)).padding(horizontal = 5.dp, vertical = 1.dp),
                )
            }
            if (c.description.isNotEmpty()) Text(
                c.description, style = TrekType.caption, color = t.muted, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/** A command's mark, as the iPhone's `TrekSymbol`: the skills and agents marks, a terminal for the rest. */
private fun commandIcon(c: CommandInfo): Int = when (c.kind) {
    "skill" -> TrekSymbol.skills
    "agent" -> TrekSymbol.agents
    else -> TrekSymbol.command
}
