package dev.trek.mobile.viz

import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.layout.height
import androidx.compose.ui.layout.layout
import dev.trek.mobile.ui.MenuRow
import dev.trek.mobile.ui.TrekMenu
import kotlin.math.max
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.draw.drawBehind
import android.graphics.BlurMaskFilter
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.PlatformTextStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.trek.mobile.ui.theme.Inter
import dev.trek.mobile.ui.theme.JetBrainsMono
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekColors
import kotlin.math.pow
import kotlin.math.roundToInt

/** The colours every part of a visualization draws with (the computer's `Look`). */
class VizLook(private val c: TrekColors) {
    val dark = c.dark
    val fg = c.text
    val muted = c.muted
    /** Hairline edges and rules. */
    val hairline = c.text.copy(alpha = if (dark) 0.10f else 0.11f)
    /** Gridlines: a step quieter than the hairline. */
    val grid = c.text.copy(alpha = if (dark) 0.06f else 0.07f)
    /** The card, over the window: a step lighter than the column at night, the paper itself by day. */
    val card = if (dark) c.text.copy(alpha = 0.022f) else c.window
    /** The inset surface marks sit on. */
    val inset = if (dark) c.window.copy(alpha = 0.6f) else c.border.copy(alpha = 0.42f)
    /** What separates touching marks: opaque. */
    val gap = c.window
    val popover = c.raised
    val surface = c.surface
    val accent = c.accent
    val onAccent = c.onAccent
    val failed = c.failed
    val sky = if (dark) Color(0xFF5AA9FF) else Color(0xFF2B6CC4)
    private val indigo = c.plan
    private val teal = if (dark) Color(0xFF2DD4BF) else Color(0xFF0F766E)
    private val pink = if (dark) Color(0xFFF472B6) else Color(0xFFDB2777)
    private val violet = if (dark) Color(0xFFA78BFA) else Color(0xFF7C3AED)
    private val done = c.done
    private val caution = c.caution

    /** A mark's colour for its tone; no tone is the accent. */
    fun tone(tone: VizTone?): Color = when (tone ?: VizTone.Accent) {
        VizTone.Neutral -> muted
        VizTone.Accent -> accent
        VizTone.Positive -> done
        // A warning that can wait: ink, its words say what (red is for what broke).
        VizTone.Warning -> caution
        VizTone.Negative -> failed
        VizTone.Info -> sky
    }

    /**
     * Series [i]'s colour: its tone when it has one, else the next categorical hue (by its place in
     * the data, so switching others off never repaints it). No series takes ember: ember is for
     * what needs you.
     */
    fun series(i: Int, tone: VizTone? = null): Color =
        if (tone != null) tone(tone) else listOf(sky, pink, done, indigo, teal, violet)[i % 6]
}

@Composable
fun vizLook(): VizLook {
    val c = Trek.colors
    return remember(c) { VizLook(c) }
}

/** What a kind's view is drawn with: the look, how far the entrance is, and what the reader picked. */
class VizContext(
    val look: VizLook,
    /** The entrance, 0 to 1. */
    val enter: Float,
    val selected: Int?,
    /** Series or parts switched off from the legend. */
    val hidden: Set<Int>,
    private val setSelected: (Int?) -> Unit,
    private val setHidden: (Set<Int>) -> Unit,
) {
    /** Picks mark [i], or lets go of it when it's already picked. */
    fun pick(i: Int?) = setSelected(if (selected == i) null else i)

    /** How present mark [i] is while another is picked: the rest step back. */
    fun presence(i: Int): Float = if (selected != null && selected != i) 0.38f else 1f

    /** Switches series [i] on or off from the legend; never all of them off. */
    fun toggle(i: Int, count: Int) {
        if (i in hidden) setHidden(hidden - i) else if (hidden.size + 1 < count) setHidden(hidden + i)
    }
}

/**
 * Mark [i] of [n]'s share of an entrance [enter] of the way through, eased: they arrive one after
 * another, the last starting a third of the way in.
 */
fun vizArrive(enter: Float, i: Int, n: Int): Float {
    if (enter >= 1) return 1f
    val delay = if (n > 1) i.toFloat() / (n - 1) * 0.35f else 0f
    val t = ((enter - delay) / 0.65f).coerceIn(0f, 1f)
    return 1 - (1 - t).pow(3)
}

/**
 * Text inside a picture: a fixed size, like the marks it sits beside (titles and notes follow the
 * system's font size; what is inside a chart doesn't).
 */
@Composable
fun vizStyle(size: Float, color: Color, weight: FontWeight = FontWeight.Normal, mono: Boolean = false): TextStyle {
    val density = LocalDensity.current
    return with(density) {
        TextStyle(
            fontFamily = if (mono) JetBrainsMono else Inter,
            // A slashed zero, as the iPhone's monospaced digits have.
            fontFeatureSettings = if (mono) "zero" else null,
            fontWeight = weight,
            color = color,
            fontSize = size.dp.toSp(),
            lineHeight = (size * 1.2f).dp.toSp(),
            lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None),
            platformStyle = PlatformTextStyle(includeFontPadding = false),
        )
    }
}

/** Text of this picture that was cut to fit, with the whole of it. */
val LocalVizWhole = compositionLocalOf<Map<String, String>> { emptyMap() }

/** A line (or a few) of a picture's text. A long press on text cut to fit shows the whole of it. */
/** Opens the card's menu: a long press on a mark does it, as one anywhere on the card does. */
val LocalVizMenu = compositionLocalOf<() -> Unit> { {} }

/** A mark that is picked by a tap; a long press on it is the card's. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Modifier.vizTap(quiet: Boolean = false, onTap: () -> Unit): Modifier {
    val menu = LocalVizMenu.current
    return if (quiet) {
        combinedClickable(interactionSource = null, indication = null, onLongClick = menu, onClick = onTap)
    } else {
        combinedClickable(onLongClick = menu, onClick = onTap)
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun VizText(
    text: String,
    style: TextStyle,
    modifier: Modifier = Modifier,
    maxLines: Int = 1,
    overflow: TextOverflow = TextOverflow.Ellipsis,
    align: TextAlign? = null,
    onTap: (() -> Unit)? = null,
) {
    val all = LocalVizWhole.current[text]
    var open by remember { mutableStateOf(false) }
    val press = when {
        all != null -> Modifier.combinedClickable(interactionSource = null, indication = null, onLongClick = { open = true }) { onTap?.invoke() }
        onTap != null -> Modifier.combinedClickable(interactionSource = null, indication = null) { onTap() }
        else -> Modifier
    }
    // A last line of one word takes the word before it along, as the iPhone sets it.
    var held by remember(text) { mutableStateOf(false) }
    val shown = if (held) text.lastIndexOf(' ').let { text.replaceRange(it, it + 1, "\u00A0") } else text
    Box(modifier.then(press), propagateMinConstraints = true) {
        Text(
            shown, style = style, maxLines = maxLines, overflow = overflow, textAlign = align,
            onTextLayout = { l ->
                if (!held && l.lineCount > 1 && text.count { it == ' ' } >= 2) {
                    held = ' ' !in text.substring(l.getLineStart(l.lineCount - 1)).trim()
                }
            },
            softWrap = maxLines > 1,
        )
        if (all != null) WholeText(all, open) { open = false }
    }
}

@Composable
private fun WholeText(all: String, open: Boolean, close: () -> Unit) {
    val clipboard = LocalClipboardManager.current
    TrekMenu(open, close) {
        Text(all, style = vizStyle(14f, Trek.colors.text), modifier = Modifier.width(300.dp).padding(horizontal = 28.dp, vertical = 8.dp))
        MenuRow("Copy", VizIcons.COPY.drawable) { clipboard.setText(AnnotatedString(all)); close() }
    }
}

/** The inset surface marks sit on. */
@Composable
fun VizInset(
    look: VizLook,
    modifier: Modifier = Modifier,
    padding: PaddingValues = PaddingValues(12.dp),
    content: @Composable ColumnScope.() -> Unit,
) {
    val shape = RoundedCornerShape(10.dp)
    Column(
        modifier.fillMaxWidth().background(look.inset, shape)
            .border(0.75.dp, look.fg.copy(alpha = if (look.dark) 0.05f else 0.06f), shape)
            .padding(padding),
        content = content,
    )
}

/** SwiftUI's `shadow(color:radius:y:)` under a rounded box that is painted over it. */
fun Modifier.vizShadow(alpha: Float, radius: Dp, y: Dp, corner: Dp, color: Color = Color.Black): Modifier = drawBehind {
    val paint = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG)
    paint.color = color.copy(alpha = alpha).toArgb()
    // The mask's radius for a blur as wide (in standard deviations) as SwiftUI's radius.
    paint.maskFilter = BlurMaskFilter(max((radius.toPx() - 0.5f) / 0.57735f, 0.1f), BlurMaskFilter.Blur.NORMAL)
    drawIntoCanvas {
        it.nativeCanvas.drawRoundRect(0f, y.toPx(), size.width, size.height + y.toPx(), corner.toPx(), corner.toPx(), paint)
    }
}

/** [extra] room per line goes between lines, as on the iPhone, not also under the last. */
fun Modifier.betweenLines(extra: Dp): Modifier = layout { measurable, constraints ->
    val placed = measurable.measure(constraints)
    val room = extra.roundToPx()
    layout(placed.width, max(placed.height - room, 0)) { placed.place(0, -room / 2) }
}

/**
 * One line of monospaced digits, only as tall as the iPhone's: the bundled face's own line is
 * taller, and a line height smaller than it doesn't bring it down.
 */
fun Modifier.monoLine(size: Float): Modifier = height((size * 1.2f).dp).wrapContentHeight(unbounded = true)

/** A floating readout: the top layer, over the marks. */
@Composable
fun VizReadout(look: VizLook, modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    val shape = RoundedCornerShape(9.dp)
    Column(
        modifier.vizShadow(if (look.dark) 0.45f else 0.10f, 9.dp, 5.dp, 9.dp).background(look.popover, shape)
            .border(0.75.dp, look.fg.copy(alpha = if (look.dark) 0.14f else 0.10f), shape)
            .padding(horizontal = 10.dp, vertical = 7.dp),
        verticalArrangement = Arrangement.spacedBy(3.dp),
        content = content,
    )
}

/**
 * Words set at [at] along an axis as wide as this is, each centred on its place. Never wider than
 * [widest].
 */
@Composable
fun AxisLabels(
    at: List<Float>,
    height: Dp,
    modifier: Modifier = Modifier,
    widest: Dp = Dp.Infinity,
    label: @Composable (Int) -> Unit,
) {
    Layout(content = { for (i in at.indices) Box { label(i) } }, modifier = modifier) { parts, constraints ->
        val max = if (widest == Dp.Infinity) Constraints.Infinity else widest.roundToPx()
        val placed = parts.map { it.measure(Constraints(maxWidth = max)) }
        val h = height.roundToPx()
        layout(constraints.maxWidth, h) {
            placed.forEachIndexed { i, p -> p.place((at[i] * constraints.maxWidth - p.width / 2f).roundToInt(), (h - p.height) / 2) }
        }
    }
}
