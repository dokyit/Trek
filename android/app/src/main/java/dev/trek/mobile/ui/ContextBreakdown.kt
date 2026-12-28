package dev.trek.mobile.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.StepWords
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.ContextCard
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * What fills the context window, as the computer's context card shows it: a bar in segments, a row
 * for each with its tokens, and Compact now, which sends the agent its own `/compact`. The split is
 * the computer's estimate, and says so. Nothing where the computer doesn't answer.
 */
@Composable
fun ContextBreakdown(model: AppModel, row: HostThread) {
    val c = Trek.colors
    var card by remember(row.key) { mutableStateOf<ContextCard?>(null) }
    var failed by remember(row.key) { mutableStateOf(false) }
    var compacting by remember(row.key) { mutableStateOf(false) }
    LaunchedEffect(row.key) {
        try { card = model.contextCard(row) } catch (_: RequestFailed) { failed = true }
    }
    if (failed) return
    val known = card
    if (known == null) {
        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) { Spinner(16.dp) }
        return
    }
    Column(Modifier.testTag("context-breakdown"), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        SegmentBar(known)
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            for (part in known.filled) PartRow(part.label, part.tokens, segmentColor(part.kind))
            PartRow(known.parts.firstOrNull { it.kind == "free" }?.label ?: "Free until auto-compact", known.free, null)
        }
        Text("Estimated from what Trek sends the agent; the total is the agent's own.", style = TrekType.caption, color = c.muted)
        if (known.compact != "none") CompactNow(
            busy = known.compact == "busy", running = compacting || known.compact == "running",
        ) {
            compacting = true
            model.actions.compact(row) { compacting = false }
        }
    }
}

/** A segment a part, as wide as its share of the window, then what's free and what the agent keeps back. */
@Composable
private fun SegmentBar(card: ContextCard) {
    val text = Trek.colors.text
    Canvas(Modifier.fillMaxWidth().height(8.dp).clip(RoundedCornerShape(6.dp))) {
        val gap = 1.5.dp.toPx()
        val least = 2.dp.toPx()
        fun share(tokens: Long) = maxOf(least, size.width * tokens / maxOf(1L, card.window))
        var x = 0f
        for (part in card.filled) {
            val wide = share(part.tokens)
            drawRect(segmentColor(part.kind), Offset(x, 0f), Size(wide, size.height))
            x += wide + gap
        }
        val held = if (card.held > 0) share(card.held) else 0f
        val end = if (held > 0) size.width - held - gap else size.width
        if (end > x) drawRect(text.copy(alpha = 0.08f), Offset(x, 0f), Size(end - x, size.height))
        if (held > 0) drawRect(text.copy(alpha = 0.18f), Offset(size.width - held, 0f), Size(held, size.height))
    }
}

/** A part's swatch, name and tokens; an outlined swatch for what's free. */
@Composable
private fun PartRow(label: String, tokens: Long, color: Color?) {
    val c = Trek.colors
    val swatch = RoundedCornerShape(2.dp)
    Row(
        Modifier.fillMaxWidth().semantics(mergeDescendants = true) {},
        horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(8.dp).then(if (color != null) Modifier.background(color, swatch) else Modifier.border(1.dp, c.border, swatch)))
        Text(label, style = TrekType.footnote, color = c.text.copy(alpha = 0.9f), modifier = Modifier.weight(1f))
        Text(StepWords.tokens(tokens), style = TrekType.footnote.copy(fontFeatureSettings = TrekType.tabular), color = c.muted)
    }
}

/** "Compact now", which waits for a running turn to finish. */
@Composable
private fun CompactNow(busy: Boolean, running: Boolean, onClick: () -> Unit) {
    val c = Trek.colors
    val source = remember { MutableInteractionSource() }
    val on = !busy && !running
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).alpha(if (on) 1f else 0.5f).pressable(source).clip(RoundedCornerShape(10.dp))
            .background(c.text.copy(alpha = 0.06f))
            .clickable(source, indication = null, enabled = on, onClickLabel = "Ask the agent to summarise the conversation so far", role = Role.Button, onClick = onClick)
            .padding(horizontal = 12.dp).testTag("compact-now"),
        horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally), verticalAlignment = Alignment.CenterVertically,
    ) {
        if (running) Spinner(14.dp) else Symbol(TrekSymbol.compact, 15f, c.text)
        Text(if (running) "Compacting…" else "Compact now", style = TrekType.inter(15f, FontWeight.Medium), color = c.text)
    }
    if (busy) Text("Compacting waits for the turn to finish.", style = TrekType.caption, color = c.muted)
}

/** The computer's segment colours. */
private fun segmentColor(kind: String): Color = when (kind) {
    "system" -> Color(0xFF9A9AA2)
    "mcp" -> Color(0xFFA77BF0)
    "skills" -> Color(0xFFF472B6) // pink: no segment takes ember or amber
    "messages" -> Color(0xFF5B92F2)
    else -> Color(0xFF6BC4A6)
}
