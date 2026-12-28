package dev.trek.mobile.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import dev.trek.mobile.model.Clock
import dev.trek.mobile.proto.BasecampReply
import dev.trek.mobile.proto.RecapSpan
import dev.trek.mobile.proto.Tile
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale

/** Basecamp from a computer before `basecamp_v2`: its recap in sentences, the elevation profile and the stat tiles. */
@Composable
internal fun OlderRecap(r: BasecampReply, loading: Boolean, onOpen: (String) -> Unit, onNewThread: () -> Unit, onUsage: () -> Unit) {
    val c = Trek.colors
    if (r.review.isNotEmpty()) Panel(14.dp) {
        Row(Modifier.padding(bottom = 6.dp), horizontalArrangement = Arrangement.spacedBy(7.dp)) {
            Text("Ready for review", style = TrekType.inter(15f, FontWeight.SemiBold), color = c.label)
            Text("${r.review.size}", style = TrekType.subheadline.copy(fontFeatureSettings = TrekType.tabular), color = c.muted)
        }
        r.review.forEachIndexed { i, row ->
            if (i > 0) CardLine()
            ReviewLine(row, showsAgent = true) { onOpen(row.thread_id) }
        }
    }
    if (r.empty) {
        EmptyTrekCard(r, onNewThread)
        return
    }
    TrekCard(r, loading)
    TileGrid(r.tiles, onUsage)
    if (r.review.isEmpty()) Row(
        Modifier.padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Symbol(TrekSymbol.done, 15f, c.muted)
        Text("Nothing waiting on you. Every thread is read.", style = TrekType.subheadline, color = c.muted)
    }
}

/** "2:03 PM" today, else "Oct 5, 2:03 PM". */
internal fun recapClock(ms: Long, now: Long = System.currentTimeMillis(), zone: ZoneId = ZoneId.systemDefault()): String {
    val at = Instant.ofEpochMilli(ms).atZone(zone)
    val today = at.toLocalDate() == Instant.ofEpochMilli(now).atZone(zone).toLocalDate()
    return if (today) Clock.time(at) else at.format(DateTimeFormatter.ofPattern("MMM d", Locale.getDefault())) + ", " + Clock.time(at)
}

/** The recap: what the trek came to in sentences, then the elevation profile. */
@Composable
private fun TrekCard(r: BasecampReply, loading: Boolean) {
    val c = Trek.colors
    var picked by remember { mutableStateOf<Int?>(null) }
    Panel(18.dp, Modifier.testTag("trek-card"), gap = 14.dp) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(r.title.orEmpty(), style = TrekType.inter(15f, FontWeight.SemiBold), color = c.label, modifier = Modifier.weight(1f).alignByBaseline())
            Text(if (loading) "Updating…" else "Updated ${recapClock(r.updated_at)}", style = TrekType.caption, color = c.muted, modifier = Modifier.alignByBaseline())
        }
        Narrative(r.narrative)
        r.profile?.let { p ->
            CardLine(Modifier.padding(top = 4.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                AnimatedContent(
                    picked?.let(p.buckets::getOrNull)?.line ?: p.line, Modifier.weight(1f),
                    transitionSpec = { fadeIn(tween(150)) togetherWith fadeOut(tween(150)) }, label = "line",
                ) { Text(it, style = TrekType.footnote, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                Text(p.total, style = TrekType.footnote.copy(fontFeatureSettings = TrekType.tabular), color = c.muted, maxLines = 1)
            }
            ElevationChart(p, Modifier.fillMaxWidth().height(150.dp), grownIn(1_100, 100), picked) { picked = it }
        }
    }
}

/** One piece of a sentence: a word, or a project or model by its badge. */
internal data class Piece(val kind: String, val text: String, val span: RecapSpan? = null)

/** The recap's pieces in groups that wrap as one: a word, or a badge and the punctuation after it. */
internal fun narrativeGroups(spans: List<RecapSpan>): List<List<Piece>> {
    val groups = mutableListOf<MutableList<Piece>>()
    var spaceBefore = true
    fun push(p: Piece, newWord: Boolean) {
        if (newWord || groups.isEmpty()) groups.add(mutableListOf(p)) else groups.last().add(p)
    }
    for (s in spans) when (s.kind) {
        "strong", "project", "model" -> {
            push(Piece(s.kind, s.text, s), spaceBefore)
            spaceBefore = false
        }
        else -> {
            s.text.split(Regex("\\s+")).filter { it.isNotEmpty() }.forEachIndexed { i, w ->
                push(Piece("text", w), i > 0 || spaceBefore || s.text.first().isWhitespace())
            }
            spaceBefore = s.text.lastOrNull()?.isWhitespace() ?: spaceBefore
        }
    }
    return groups
}

/** The recap's sentences: quiet words, numbers in bold, projects and models as badges. */
@Composable
private fun Narrative(spans: List<RecapSpan>) {
    val c = Trek.colors
    val groups = remember(spans) { narrativeGroups(spans) }
    val strong = TrekType.inter(17f, FontWeight.SemiBold)
    FlowRow(
        Modifier.clearAndSetSemantics { contentDescription = spans.joinToString("") { it.text } },
        horizontalArrangement = Arrangement.spacedBy(5.dp), verticalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        for (group in groups) Row(Modifier.align(Alignment.CenterVertically), verticalAlignment = Alignment.CenterVertically) {
            for (p in group) when (p.kind) {
                "text" -> Text(p.text, style = TrekType.body, color = c.text.copy(alpha = 0.62f))
                "strong" -> Text(p.text, style = strong, color = c.text)
                else -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                    if (p.kind == "project") p.span?.project?.let { ProjectBadge(it, 18.dp) }
                    else p.span?.agent?.let { AgentLogo(it.logo ?: it.key, 17.dp) }
                    Text(p.text, style = strong, color = c.text)
                }
            }
        }
    }
}

/** Nothing on the trail in this range yet: a flat trail, the invitation and New thread. */
@Composable
private fun EmptyTrekCard(r: BasecampReply, onNewThread: () -> Unit) {
    val c = Trek.colors
    Panel(18.dp, Modifier.testTag("trek-empty"), gap = 16.dp) {
        ElevationChart(r.profile?.copy(buckets = emptyList(), summit = null), Modifier.fillMaxWidth().height(70.dp))
        Text(r.invitation ?: "Nothing on the trail yet — start a thread.", style = TrekType.body, color = c.text.copy(alpha = 0.85f))
        InkButton("New thread", onNewThread, icon = TrekSymbol.newThread)
    }
}

/** The stat tiles, two to a row, each as tall as its neighbour. */
@Composable
private fun TileGrid(tiles: List<Tile>, onUsage: () -> Unit) {
    if (tiles.isNotEmpty()) Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        for (pair in tiles.chunked(2)) Row(Modifier.fillMaxWidth().height(IntrinsicSize.Max), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            for (t in pair) TileView(t, onUsage, Modifier.weight(1f).fillMaxHeight())
            if (pair.size == 1) Spacer(Modifier.weight(1f))
        }
    }
}

/** A stat tile: a quiet label, the figure, a note under it. What's left on a plan opens Usage. */
@Composable
private fun TileView(t: Tile, onUsage: () -> Unit, modifier: Modifier) {
    val c = Trek.colors
    val source = remember { MutableInteractionSource() }
    val opens = if (t.kind == "plan_left") Modifier.pressable(source).clickable(source, null, role = Role.Button, onClick = onUsage) else Modifier
    Panel(14.dp, modifier.then(opens).semantics(mergeDescendants = true) {}.testTag("tile-${t.kind}"), radius = 14.dp) {
        Column(Modifier.heightIn(min = 104.dp).weight(1f)) {
            Text(t.label, style = TrekType.footnote, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Spacer(Modifier.height(8.dp))
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                when (t.kind) {
                    "best_model", "plan_left" -> t.agent?.let { AgentLogo(it.logo ?: it.key, 18.dp) }
                    "worked_most_on" -> t.project?.let { ProjectBadge(it, 19.dp) }
                }
                ShrinkText(t.figure, TrekType.inter(21f).copy(fontFeatureSettings = TrekType.tabular), c.label, 0.7f)
            }
            if (t.kind == "tokens") t.sparkline?.takeIf { it.size > 1 }?.let {
                Sparkline(it, Modifier.padding(top = 6.dp).fillMaxWidth().height(18.dp))
            }
            if (t.kind == "plan_left") UsageBar(t.percent ?: 0.0, Modifier.padding(top = 8.dp), left = true, height = 4.dp)
            Spacer(Modifier.weight(1f).heightIn(min = 8.dp))
            Text(t.note.orEmpty(), style = TrekType.caption, color = c.muted, minLines = 2, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
    }
}

/**
 * A thin bar, [percent] of it full; its colour by what's used, or by what's [left]. [pace]: where an
 * even pace would have it by now, 0 to 1: a mark over the bar.
 */
@Composable
internal fun UsageBar(percent: Double, modifier: Modifier = Modifier, left: Boolean = false, height: Dp = 5.dp, pace: Double? = null) {
    val c = Trek.colors
    val color = when {
        if (left) percent <= 10 else percent >= 90 -> c.failed
        if (left) percent <= 30 else percent >= 70 -> c.caution
        else -> c.text.copy(alpha = 0.85f)
    }
    val mark = if (pace == null) Modifier else Modifier.drawWithContent {
        drawContent()
        // A line in the text's colour inside a halo of the page's, so it shows over the track and
        // over a fill of any colour.
        val at = pace.toFloat().coerceIn(0f, 1f) * size.width
        val x = if (layoutDirection == LayoutDirection.Rtl) size.width - at else at
        val tall = size.height + 6.dp.toPx()
        fun line(width: Float, color: Color) = drawRect(color, Offset(x - width / 2, (size.height - tall) / 2), Size(width, tall))
        line(3.5.dp.toPx(), c.window.copy(alpha = 0.9f))
        line(1.5.dp.toPx(), c.text)
    }
    Box(modifier.fillMaxWidth().then(mark).height(height).clip(CircleShape).background(c.text.copy(alpha = 0.09f)).clearAndSetSemantics {}) {
        if (percent > 0) Box(Modifier.fillMaxWidth((percent / 100).toFloat().coerceIn(0f, 1f)).widthIn(min = height).fillMaxHeight().clip(CircleShape).background(color))
    }
}
