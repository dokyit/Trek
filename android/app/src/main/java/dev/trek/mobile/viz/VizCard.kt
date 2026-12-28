package dev.trek.mobile.viz

import dev.trek.mobile.ui.MenuRow
import dev.trek.mobile.ui.TrekMenu
import kotlinx.coroutines.withContext
import kotlinx.coroutines.Dispatchers
import androidx.compose.runtime.produceState
import android.os.Build
import android.widget.Toast
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

// A ```trek-viz block in an answer, drawn natively as the computer draws it: a card with a hairline
// edge and a sheen along its top, an inset surface the marks sit on, and readouts over both. Marks
// wear Trek's status and series colours; text always wears text colours. A block still being written
// draws as far as it's written; a finished one always draws (`VizRead`), with what had to be left
// out in one quiet line under it. Trek on iPhone's VizCard.swift.

/** Which visualizations have made their entrance, so scrolling back doesn't replay it. */
private val entered = HashSet<Int>()

/** A ```trek-viz block's body as a picture. [closed]: its fence has closed. [live]: the answer is still being written. */
@Composable
fun VizFence(payload: String, closed: Boolean, live: Boolean = false, modifier: Modifier = Modifier) {
    val block = vizBlock(payload, closed)
    if (block != null) VizBlockView(block, live, modifier) else Box(modifier.padding(vertical = 4.dp)) { VizPending(null, null) }
}

/** The longest block read while the screen waits; the forgiving reader takes a while over a long one. */
private const val READ_AT_ONCE = 4_000

/** [payload] read, or null while a long one is being read off the main thread. */
@Composable
private fun vizBlock(payload: String, closed: Boolean): VizBlock? =
    if (!closed || payload.length <= READ_AT_ONCE) {
        remember(payload, closed) { VizBlock.make(payload, closed) }
    } else {
        produceState<VizBlock?>(null, payload, closed) {
            value = withContext(Dispatchers.Default) { VizBlock.make(payload, closed) }
        }.value
    }

/** One `trek-viz` block: drawn, or still arriving. */
@Composable
fun VizBlockView(block: VizBlock, live: Boolean, modifier: Modifier = Modifier) {
    Box(modifier.padding(vertical = 4.dp)) {
        when (block) {
            is VizBlock.Drawn -> VizCard(block.drawn, drawing = false)
            is VizBlock.Arriving -> if (live) {
                val viz = block.partial.drawable
                if (viz != null) {
                    VizCard(VizDrawn(viz, source = block.source), drawing = !block.partial.complete)
                } else {
                    VizPending(block.partial.kind, block.partial.title)
                }
            } else {
                // The answer ended with its fence still open: what there is of it is finished.
                val done = vizBlock(block.source, closed = true)
                if (done is VizBlock.Drawn) VizCard(done.drawn, drawing = false)
            }
        }
    }
}

/** The card. [showData] and [picked] start it on its Data view or with a mark picked. */
@Composable
fun VizCard(drawn: VizDrawn, drawing: Boolean, showData: Boolean = false, picked: Int? = null) {
    val viz = drawn.viz
    val look = vizLook()
    val data = remember(viz) { VizDataTable.of(viz) }
    val isTable = viz.content is VizContent.Table
    var dataShown by remember(viz.ident) { mutableStateOf(showData) }
    var selected by remember(viz.ident) { mutableStateOf(picked) }
    var hidden by remember(viz.ident) { mutableStateOf(setOf<Int>()) }
    var menu by remember { mutableStateOf(false) }
    // Marks arrive the first time a visualization is drawn, and only then.
    val enter = remember(viz.ident) { Animatable(if (viz.ident in entered) 1f else 0f) }
    LaunchedEffect(viz.ident) {
        if (enter.value < 1f) {
            entered.add(viz.ident)
            enter.animateTo(1f, tween(720, easing = CubicBezierEasing(0f, 0f, 0.58f, 1f)))
        }
    }

    val clipboard = LocalClipboardManager.current
    val context = LocalContext.current
    fun copy(text: String, done: String) {
        clipboard.setText(AnnotatedString(text))
        // Android 13 and later say so themselves.
        if (Build.VERSION.SDK_INT < 33) Toast.makeText(context, done, Toast.LENGTH_SHORT).show()
    }

    val openMenu = remember(drawing) { { if (!drawing) menu = true } }
    CompositionLocalProvider(LocalVizWhole provides drawn.whole, LocalVizMenu provides openMenu) {
        VizShell(
            look,
            Modifier.pointerInput(openMenu) { detectTapGestures(onLongPress = { openMenu() }) }
                .semantics { contentDescription = viz.accessibleDescription },
        ) {
            VizHeader(
                viz.kind, look,
                title = {
                    // Its block gave no title: the picture's kind, quietly.
                    if (viz.title.isEmpty()) {
                        Text(viz.content.typeName, style = TrekType.inter(15f, FontWeight.Medium), color = look.muted)
                    } else {
                        VizText(viz.title, TrekType.inter(15f, FontWeight.SemiBold).copy(color = look.fg), maxLines = 2)
                    }
                },
                summary = if (viz.summary.isEmpty() || viz.summary == viz.title) {
                    null
                } else {
                    { VizText(viz.summary, TrekType.inter(13f, extraLine = 2f).copy(color = look.muted), Modifier.betweenLines(2.dp), maxLines = Int.MAX_VALUE) }
                },
                actions = {
                    if (drawing) {
                        DrawingLabel(look)
                    } else {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                            if (data != null && !isTable) ChartDataSwitch(dataShown, look) { dataShown = it; selected = null }
                            Box {
                                Box(
                                    Modifier.size(30.dp, 28.dp).clip(RoundedCornerShape(8.dp))
                                        .clickable(role = Role.Button) { menu = true }
                                        .semantics { contentDescription = "Copy" },
                                    contentAlignment = Alignment.Center,
                                ) { VizIcon(VizIcons.MORE, look.muted, 14f) }
                                TrekMenu(menu, { menu = false }) {
                                    @Composable
                                    fun item(label: String, icon: VizSymbol, act: () -> Unit) = MenuRow(label, icon.drawable) { menu = false; act() }
                                    if (data != null && !isTable) {
                                        item(if (dataShown) "Show chart" else "Show data", if (dataShown) VizIcons.BAR else VizIcons.TABLE) {
                                            dataShown = !dataShown
                                            selected = null
                                        }
                                    }
                                    if (data != null) {
                                        item("Copy as Markdown table", VizIcons.TABLE) { copy(data.markdown, "Table copied") }
                                        item("Copy as CSV", VizIcons.COPY) { copy(data.csv, "CSV copied") }
                                    }
                                    item("Copy data as JSON", VizIcons.JSON) {
                                        copy(if (drawn.notes.isEmpty()) viz.json.pretty() else drawn.source, "Visualization data copied")
                                    }
                                }
                            }
                        }
                    }
                },
            )
            Column(
                Modifier.fillMaxWidth().padding(start = 14.dp, end = 14.dp, bottom = if (drawn.notes.isEmpty()) 14.dp else 10.dp),
                horizontalAlignment = Alignment.End,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                if (dataShown && data != null) {
                    VizTable(data.columns, remember(data) { data.rows.map { VizRow(it) } }, look)
                    if (!drawing) {
                        Row(
                            Modifier.clip(RoundedCornerShape(6.dp)).clickable(role = Role.Button) { copy(data.csv, "CSV copied") },
                            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            VizIcon(VizIcons.COPY, look.muted, 12f)
                            Text("CSV", style = vizStyle(12f, look.muted))
                        }
                    }
                } else {
                    val ctx = VizContext(look, enter.value, selected, hidden, { selected = it }, { hidden = it })
                    Box(Modifier.fillMaxWidth().heightIn(max = 3600.dp).verticalScroll(rememberScrollState())) { Chart(viz.content, ctx) }
                }
            }
            if (drawn.notes.isNotEmpty()) {
                Text(
                    drawn.notes.joinToString(" · "), style = TrekType.caption, color = look.muted,
                    modifier = Modifier.padding(start = 14.dp, end = 14.dp, bottom = 12.dp),
                )
            }
        }
    }
}

@Composable
private fun Chart(content: VizContent, ctx: VizContext) {
    when (content) {
        is VizContent.Bar -> VizBars(content, ctx)
        is VizContent.Line -> VizLine(content, ctx)
        is VizContent.Donut -> VizDonut(content, ctx)
        is VizContent.Stats -> VizStats(content.tiles, ctx)
        is VizContent.Table -> VizTable(content.columns, content.rows, ctx.look)
        is VizContent.Heatmap -> VizHeatmap(content, ctx)
        is VizContent.Treemap -> VizTreemap(content, ctx)
        is VizContent.Timeline -> VizTimeline(content, ctx)
        is VizContent.Flow -> VizFlowChart(content, ctx)
        is VizContent.Layers -> VizLayers(content.layers, ctx)
        is VizContent.Mockup -> VizMockup(content.nodes, ctx.look, ctx.enter)
        is VizContent.Plain -> if (content.text.isNotEmpty()) VizPlain(content.text, ctx.look)
    }
}

/** One of [VizIcons], in the place of the iPhone's symbol at [points]. */
@Composable
fun VizIcon(icon: VizSymbol, tint: Color, points: Float, modifier: Modifier = Modifier) {
    Icon(painterResource(icon.drawable), null, tint = tint, modifier = modifier.size((points * icon.factor).dp))
}

/** The card every visualization sits in: a hairline edge, raised a step off the column, and the light a pane catches along its top. */
@Composable
private fun VizShell(look: VizLook, modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    val shape = RoundedCornerShape(14.dp)
    Column(
        modifier.fillMaxWidth()
            .drawBehind {
                if (!look.dark) {
                    drawRoundRect(Color.Black.copy(alpha = 0.04f), Offset(0f, 1.dp.toPx()), size, CornerRadius(14.dp.toPx()))
                }
            }
            .clip(shape).background(look.gap).background(look.card)
            .drawBehind {
                if (look.dark) {
                    drawRect(
                        Brush.verticalGradient(listOf(Color.White.copy(alpha = 0.022f), Color.Transparent), endY = 64.dp.toPx()),
                        size = Size(size.width, 64.dp.toPx()),
                    )
                }
                drawRect(Color.White.copy(alpha = if (look.dark) 0.07f else 0.85f), size = Size(size.width, 1.dp.toPx()))
            }
            .border(0.75.dp, look.hairline, shape),
        content = content,
    )
}

/**
 * The title row (its kind, its name, what can be done with it), with the summary the full width
 * beneath so a narrow column doesn't squeeze it beside the actions.
 */
@Composable
private fun VizHeader(
    kind: String?,
    look: VizLook,
    title: @Composable () -> Unit,
    summary: (@Composable () -> Unit)?,
    actions: @Composable () -> Unit,
) {
    Column(
        Modifier.fillMaxWidth().padding(start = 14.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            val shape = RoundedCornerShape(6.5.dp)
            Box(
                Modifier.size(24.dp).background(look.inset, shape).border(0.75.dp, look.hairline, shape),
                contentAlignment = Alignment.Center,
            ) { VizIcon(VizIcons.kind(kind), look.muted, 11f) }
            Box(Modifier.weight(1f)) { title() }
            actions()
        }
        if (summary != null) Box(Modifier.padding(start = 34.dp, end = 6.dp)) { summary() }
    }
}

/** Chart | Data: the two views of the same values, as a segmented control. */
@Composable
private fun ChartDataSwitch(showData: Boolean, look: VizLook, set: (Boolean) -> Unit) {
    Row(
        Modifier.background(look.fg.copy(alpha = 0.055f), RoundedCornerShape(8.dp)).padding(2.dp),
        horizontalArrangement = Arrangement.spacedBy(1.dp),
    ) {
        for ((label, data) in listOf("Chart" to false, "Data" to true)) {
            val active = showData == data
            val shape = RoundedCornerShape(6.dp)
            Box(
                Modifier.height(24.dp)
                    .then(if (active) Modifier.vizShadow(if (look.dark) 0.4f else 0.08f, 1.dp, 1.dp, 6.dp) else Modifier)
                    .clip(shape)
                    .background(if (!active) Color.Transparent else if (look.dark) look.popover else look.surface)
                    .clickable(role = Role.Tab) { set(data) }
                    .semantics { selected = active }
                    .padding(horizontal = 9.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(label, style = vizStyle(12f, if (active) look.fg else look.muted, if (active) FontWeight.Medium else FontWeight.Normal))
            }
        }
    }
}

/** "Drawing…", breathing, in a card's corner while its marks are arriving. */
@Composable
private fun DrawingLabel(look: VizLook) {
    val breath = rememberInfiniteTransition(label = "drawing")
    val alpha by breath.animateFloat(1f, 0.55f, infiniteRepeatable(tween(900), RepeatMode.Reverse), label = "alpha")
    Box(Modifier.height(28.dp).padding(end = 6.dp), contentAlignment = Alignment.Center) {
        Text("Drawing…", style = vizStyle(12f, look.muted), modifier = Modifier.alpha(alpha))
    }
}

/**
 * A visualization still being written with nothing whole to draw yet: its card, with its type and
 * title as soon as they're written, and a quiet skeleton of its marks where they will go.
 */
@Composable
fun VizPending(kind: String?, title: String?) {
    val look = vizLook()
    val stub = look.fg.copy(alpha = if (look.dark) 0.07f else 0.06f)
    val sweep = rememberInfiniteTransition(label = "sweep")
    val at by sweep.animateFloat(0f, 1f, infiniteRepeatable(tween(1600, easing = LinearEasing)), label = "at")

    @Composable
    fun bar(width: Float, height: Float) = Box(Modifier.size(width.dp, height.dp).background(stub, CircleShape))

    VizShell(
        look,
        Modifier.semantics(mergeDescendants = true) {
            contentDescription = if (title == null) "Visualization being drawn" else "Visualization being drawn: $title"
        },
    ) {
        VizHeader(
            kind, look,
            title = {
                if (title != null) {
                    Text(title, style = TrekType.inter(15f, FontWeight.SemiBold), color = look.fg, maxLines = 2)
                } else {
                    Box(Modifier.height(19.dp), contentAlignment = Alignment.CenterStart) { bar(140f, 10f) }
                }
            },
            summary = { Box(Modifier.height(17.dp), contentAlignment = Alignment.CenterStart) { bar(190f, 8f) } },
            actions = { DrawingLabel(look) },
        )
        val shape = RoundedCornerShape(10.dp)
        Box(
            Modifier.fillMaxWidth().padding(start = 14.dp, end = 14.dp, bottom = 14.dp).height(pendingHeight(kind).dp)
                .clip(shape).background(look.inset)
                .drawWithContent {
                    drawContent()
                    val w = size.width * 0.4f
                    val x = (at * 1.6f - 0.4f) * size.width
                    drawRect(
                        Brush.horizontalGradient(
                            listOf(Color.Transparent, look.fg.copy(alpha = if (look.dark) 0.05f else 0.055f), Color.Transparent),
                            startX = x, endX = x + w,
                        ),
                        Offset(x, 0f), Size(w, size.height),
                    )
                }
                .border(0.75.dp, look.fg.copy(alpha = if (look.dark) 0.05f else 0.06f), shape),
        ) {
            // A hint of the marks to come, in the type's own shape.
            when (kind) {
                "bar", "timeline", "layers", "table" -> Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    for (w in listOf(0.82f, 0.58f, 0.7f, 0.36f, 0.5f)) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            bar(56f, 8f)
                            BoxWithConstraints(Modifier.weight(1f)) { bar(maxWidth.value * w, 12f) }
                        }
                    }
                }
                "stats" -> Row(Modifier.padding(12.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    repeat(2) {
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            bar(60f, 8f)
                            bar(90f, 16f)
                            bar(44f, 8f)
                        }
                    }
                }
            }
            Spacer(Modifier.width(1.dp))
        }
    }
}

/** Roughly how tall a type's marks draw, so the card doesn't jump when they replace this. */
private fun pendingHeight(kind: String?): Int = when (kind) {
    "stats" -> 104
    "bar", "heatmap", "timeline" -> 170
    "donut" -> 300
    "table" -> 200
    "line", "treemap", "flow" -> 230
    "layers" -> 250
    "mockup" -> 320
    else -> 180
}

/** A block nothing could be read from, as it was written. */
@Composable
private fun VizPlain(text: String, look: VizLook) {
    VizInset(look, padding = androidx.compose.foundation.layout.PaddingValues(0.dp)) {
        SelectionContainer(Modifier.heightIn(max = 340.dp).verticalScroll(rememberScrollState())) {
            Text(text, style = TrekType.mono(12f), color = look.fg, modifier = Modifier.padding(12.dp))
        }
    }
}
