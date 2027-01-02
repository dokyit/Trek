package dev.trek.mobile.ui

import android.content.Context
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.PullToRefreshDefaults
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.ArtSurface
import dev.trek.mobile.model.Clock
import dev.trek.mobile.model.HeldBasecamp
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.waitingWords
import dev.trek.mobile.proto.BasecampReply
import dev.trek.mobile.proto.BasecampWaits
import dev.trek.mobile.proto.Chart
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.ReviewRow
import dev.trek.mobile.proto.Totals
import dev.trek.mobile.proto.UseRow
import dev.trek.mobile.proto.WaitedThread
import dev.trek.mobile.ui.form.SmallSpinner
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.integrations.GlassWord
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

private val RANGES = listOf("today" to "Today", "week" to "This week", "all" to "All time")

/** Where the range last picked is kept (the iPhone's `basecampRange`). */
private const val RANGE = "basecampRange"

/** "Needs review" rows shown before "Show more", as on the computer. */
private const val REVIEW_SHOWN = 8

/** Threads of "Waited on you" shown before "Show more". */
private const val WAITED_SHOWN = 5

/** From this text size a row's state goes on a line of its own. */
private const val LARGE_TEXT = 1.6f

/**
 * Basecamp, the computer's activity page, for today, this week or all time: what needs you and
 * what's ready for review, then the range's totals, its turns over time and the tables by project
 * and by model. From a computer before `basecamp_v2`, the older recap ([OlderRecap]).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BasecampScreen(model: AppModel, onOpen: (String) -> Unit, onNewThread: () -> Unit, nav: Nav? = null) {
    val c = Trek.colors
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("trek", Context.MODE_PRIVATE) }
    val ui by model.ui.collectAsStateWithLifecycle()
    val host = ui.computer
    val hostId = host?.hostId
    var range by remember { mutableStateOf(prefs.getString(RANGE, null)?.takeIf { r -> RANGES.any { it.first == r } } ?: "today") }
    val all by model.basecamps.held.collectAsStateWithLifecycle()
    fun held(of: String) = hostId?.let { all[it to of] } ?: HeldBasecamp()
    val recap = held(range).reply
    // Asked when it comes up, and again once the computer is back.
    LaunchedEffect(hostId, range, host?.connected) {
        if (hostId != null && (host.connected || recap == null)) model.basecamps.load(hostId, range)
    }
    val usage = { nav?.place(Places.USAGE); Unit }
    val scroll = rememberScrollState()
    val density = LocalDensity.current
    val under by remember { derivedStateOf { scroll.value > 0 } }
    val small by remember { derivedStateOf { scroll.value > with(density) { 36.dp.toPx() } } }
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val toasts = remember { ToastState() }
    CollectToasts(model.notices, toasts)
    var pulled by rememberPulled(held(range).loading)
    val pull = rememberPullToRefreshState()
    val unread = recap?.review.orEmpty().filter { it.unseen }

    Box(Modifier.fillMaxSize().background(c.window)) {
        ArtBackdrop(ArtSurface.PANE, 300.dp)
        PullToRefreshBox(
            isRefreshing = pulled,
            onRefresh = { pulled = true; if (hostId != null) model.basecamps.load(hostId, range) },
            state = pull,
            indicator = {
                PullToRefreshDefaults.Indicator(
                    pull, pulled, Modifier.align(Alignment.TopCenter).statusBarsPadding(), containerColor = c.raised, color = c.text,
                )
            },
            modifier = Modifier.fillMaxSize(),
        ) {
            Column(
                Modifier.fillMaxSize().verticalScroll(scroll)
                    .padding(aboveBars(top + BarHeight + 4.dp, bottom + BottomFadeLift + BottomFadeHeight)).testTag("basecamp"),
            ) {
                LargeTitle("Basecamp")
                if (host?.features?.contains(Feature.BASECAMP_V2) == false) recap?.greeting?.ifEmpty { null }?.let {
                    Text(it, style = TrekType.subheadline, color = c.muted, modifier = Modifier.padding(start = 20.dp, end = 16.dp, bottom = 10.dp))
                }
                Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                    // On a phone the tab bar has no room for them: they open from here.
                    if (nav != null) BasecampPlaceRows(pulls = host?.listsPulls == true, onOpen = { nav.place(it) })
                    Box(Modifier.padding(bottom = 2.dp)) {
                        Segmented(RANGES, range) {
                            range = it
                            prefs.edit().putString(RANGE, it).apply()
                        }
                    }
                    // Another range, or the answer to what was asked, fades in over what was there.
                    AnimatedContent(range to (held(range).reply == null), transitionSpec = { fadeIn(tween(200)) togetherWith fadeOut(tween(200)) }, label = "range") { (shown, asks) ->
                        val now = held(shown)
                        CompositionLocalProvider(LocalIconHost provides hostId) { Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
                            val r = now.reply
                            val open = { id: String -> hostId?.let { onOpen("$it:$id") }; Unit }
                            when {
                                r == null || asks -> Asking(host, now.failed) { hostId?.let { model.basecamps.load(it, shown) } }
                                host?.features?.contains(Feature.BASECAMP_V2) == true -> Sections(host.hostId, r, r.waits.takeIf { Feature.BASECAMP_WAITS in host.features }, open, onNewThread)
                                else -> OlderRecap(r, now.loading, open, onNewThread, usage)
                            }
                        } }
                    }
                }
            }
        }
        TopGround(
            under = under, title = "Basecamp", showTitle = small, art = ArtSurface.PANE, titleColor = c.label, titleAtStart = unread.isNotEmpty(),
            trailing = {
                // One piece of glass for all of them, as the iPhone's bar groups its buttons.
                if (unread.isNotEmpty() && hostId != null) Row(Modifier.height(44.dp).glass(), verticalAlignment = Alignment.CenterVertically) {
                    val source = remember { MutableInteractionSource() }
                    // Spelled out, and only while there's something unread: a lone checkmark reads as Settle.
                    Box(
                        Modifier.fillMaxHeight().pressable(source).clickable(source, null, role = Role.Button) {
                            for (row in unread) model.markSeen("$hostId:${row.thread_id}")
                            model.basecamps.load(hostId, range)
                        }.padding(start = 13.dp, end = 5.dp).testTag("mark-all-read"),
                        contentAlignment = Alignment.Center,
                    ) { Text("Mark all read", style = TrekType.body, color = c.label, maxLines = 1) }
                    MachinePicker(ui, model::pickMachine, onGlass = true, computersOnly = true)
                    UsageButton(model, onGlass = true, onClick = usage)
                } else {
                    MachinePicker(ui, model::pickMachine, computersOnly = true)
                    UsageButton(model, onClick = usage)
                }
            },
        )
        Toasts(toasts)
    }
}

/** In place of what was asked for: that it's being asked, why it failed (with Try again), or when it will show. */
@Composable
private fun Asking(host: HostUi?, failed: String?, retry: () -> Unit) {
    val c = Trek.colors
    Row(
        Modifier.fillMaxWidth().padding(top = 60.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
    ) {
        if (failed != null && host?.connected == true) {
            Symbol(R.drawable.ic_wifi_exclamationmark, 15f, c.caution)
            Text(failed, style = TrekType.subheadline, color = c.muted, modifier = Modifier.weight(1f))
            GlassWord("Try again", retry, Modifier.testTag("try-again"), style = TrekType.inter(15f, FontWeight.SemiBold))
        } else {
            val up = host == null || host.connected
            if (up) Spinner(SmallSpinner)
            Text(if (up) "Reading the trail…" else host.waitingWords, style = TrekType.subheadline, color = c.muted)
        }
    }
}

/** What the computer's Basecamp shows now, top to bottom under the ranges. */
@Composable
private fun Sections(hostId: String, r: BasecampReply, waits: BasecampWaits?, onOpen: (String) -> Unit, onNewThread: () -> Unit) {
    val c = Trek.colors
    val (needs, review) = r.review.partition { it.needs_you }
    var all by rememberSaveable { mutableStateOf(false) }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Title("Needs you", needs.size)
        if (needs.isEmpty()) Text("Nothing is waiting on you.", style = TrekType.subheadline, color = c.muted, modifier = Modifier.padding(horizontal = 4.dp))
        else ReviewList(needs, onOpen)
    }
    if (review.isNotEmpty()) Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Title("Needs review", review.size)
        ReviewList(if (all) review else review.take(REVIEW_SHOWN), onOpen)
        if (review.size > REVIEW_SHOWN) Text(
            if (all) "Show less" else "Show ${review.size - REVIEW_SHOWN} more", style = TrekType.footnote, color = c.muted,
            modifier = Modifier.clip(CircleShape).clickable(role = Role.Button) { all = !all }.padding(horizontal = 4.dp).testTag("review-more"),
        )
    }
    if (r.empty) {
        NoActivity(r.range, onNewThread)
        return
    }
    r.totals?.let { TotalsGrid(it) }
    r.chart?.takeIf { it.bars.isNotEmpty() }?.let { TurnsCard(hostId, it) }
    waits?.let { WaitedSection(it, onOpen) }
    if (r.projects.isNotEmpty()) UseTable("Projects", r.projects)
    if (r.models.isNotEmpty()) UseTable("Models", r.models)
}

/** A section's title, with a count beside it (none at zero). */
@Composable
private fun Title(text: String, count: Int? = null) {
    val c = Trek.colors
    Row(
        Modifier.padding(horizontal = 4.dp).semantics(mergeDescendants = true) { heading() },
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text(text, style = TrekType.inter(15f, FontWeight.SemiBold), color = c.label)
        if (count != null && count > 0) Text("$count", style = TrekType.subheadline.copy(fontFeatureSettings = TrekType.tabular), color = c.muted)
    }
}

/** The iPhone's card on these pages: the surface with a hair of a border. */
@Composable
internal fun Panel(padding: Dp, modifier: Modifier = Modifier, radius: Dp = 16.dp, gap: Dp = 0.dp, content: @Composable ColumnScope.() -> Unit) {
    val c = Trek.colors
    val shape = RoundedCornerShape(radius)
    Column(
        modifier.fillMaxWidth().clip(shape).background(c.surface).border(0.75.dp, c.border, shape).padding(padding),
        verticalArrangement = Arrangement.spacedBy(gap), content = content,
    )
}

/** The line between a card's rows. */
@Composable
internal fun CardLine(modifier: Modifier = Modifier) = HorizontalDivider(modifier, thickness = 0.5.dp, color = Trek.colors.text.copy(alpha = 0.18f))

/** A segmented control, as iOS draws it: one choice of a few, its capsule sliding to the one picked. */
@Composable
fun Segmented(options: List<Pair<String, String>>, chosen: String, onPick: (String) -> Unit) {
    val c = Trek.colors
    val view = LocalView.current
    BoxWithConstraints(Modifier.fillMaxWidth().height(32.dp).clip(CircleShape).background(Color(0xFF767680).copy(alpha = if (c.dark) 0.24f else 0.12f)).padding(2.dp)) {
        val each = maxWidth / options.size
        val at by animateDpAsState(each * options.indexOfFirst { it.first == chosen }.coerceAtLeast(0), tween(if (reduceMotion()) 0 else 220), label = "chosen")
        Box(
            Modifier.offset(x = at).width(each).fillMaxHeight()
                .then(if (c.dark) Modifier else Modifier.shadow(2.dp, CircleShape, ambientColor = Color.Black.copy(alpha = 0.12f), spotColor = Color.Black.copy(alpha = 0.12f)))
                .clip(CircleShape).background(if (c.dark) Color.White.copy(alpha = 0.275f) else Color.White),
        )
        Row {
            for ((wire, label) in options) Box(
                Modifier.weight(1f).fillMaxHeight()
                    .clickable(remember { MutableInteractionSource() }, null, role = Role.Tab) {
                        if (wire != chosen) Haptics.tick(view)
                        onPick(wire)
                    }
                    .semantics { selected = wire == chosen }.testTag("range-$wire"),
                contentAlignment = Alignment.Center,
            ) { Text(label, style = TrekType.inter(13f, FontWeight.Medium), color = c.label, maxLines = 1, overflow = TextOverflow.Ellipsis) }
        }
    }
}

// MARK: Needs you, Needs review

/** Rows between hairlines, in a card. */
@Composable
private fun ReviewList(rows: List<ReviewRow>, onOpen: (String) -> Unit) = Panel(14.dp, Modifier.animateContentSize()) {
    rows.forEachIndexed { i, row ->
        if (i > 0) CardLine()
        ReviewLine(row, showsAgent = false) { onOpen(row.thread_id) }
    }
}

/** A thread for review: its state's mark, title, project and diff, and what it waits on or when it changed. */
@Composable
internal fun ReviewLine(row: ReviewRow, showsAgent: Boolean, onClick: () -> Unit) {
    val c = Trek.colors
    val (icon, tint) = when (row.status) {
        "needs_you" -> when (row.label) {
            "Question" -> TrekSymbol.threads
            "Plan to review" -> TrekSymbol.plan
            "Approval", "Sub-agent needs you" -> TrekSymbol.permissions
            else -> TrekSymbol.alert
        } to c.emberInk
        "failed" -> TrekSymbol.failed to c.failed
        "paused" -> TrekSymbol.paused to c.caution
        else -> TrekSymbol.done to c.done
    }
    val large = TrekType.scale >= LARGE_TEXT
    val state = @Composable { modifier: Modifier ->
        if (row.label != null) Text(row.label, style = TrekType.inter(13f, FontWeight.Medium), color = tint, maxLines = 1, modifier = modifier)
        else Text(Clock.short(row.updated_at), style = TrekType.footnote.copy(fontFeatureSettings = TrekType.tabular), color = c.muted, maxLines = 1, modifier = modifier)
    }
    Row(
        Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onClick).semantics(mergeDescendants = true) {}.padding(vertical = 9.dp).testTag("review-${row.thread_id}"),
        horizontalArrangement = Arrangement.spacedBy(11.dp),
    ) {
        Box(Modifier.width(20.dp).padding(top = 1.dp), contentAlignment = Alignment.TopCenter) {
            Symbol(icon, 16f, if (row.status == "needs_you") c.ember else tint)
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(
                row.title, style = TrekType.inter(17f, if (row.unseen) FontWeight.SemiBold else FontWeight.Normal), color = c.label,
                maxLines = if (large) 3 else 1, overflow = TextOverflow.Ellipsis,
            )
            if (large) state(Modifier)
            val project = row.project?.takeIf { !it.isNone }
            val added = row.additions ?: 0
            val removed = row.deletions ?: 0
            if (showsAgent || project != null || added + removed > 0) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                if (showsAgent) row.agent?.let { AgentLogo(it.logo ?: it.key, 14.dp) }
                project?.let {
                    ProjectBadge(it, 14.dp)
                    Text(it.name, style = TrekType.footnote, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                }
                if (added + removed > 0) Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    val figures = TrekType.caption.copy(fontFeatureSettings = TrekType.tabular)
                    Text("+$added", style = figures, color = c.additions, maxLines = 1)
                    Text("−$removed", style = figures, color = c.deletions, maxLines = 1)
                }
            }
        }
        if (!large) state(Modifier.padding(top = 2.dp))
    }
}

// MARK: Totals

/** The range's totals: the computer's row of figures, three to a row between hairlines. */
@Composable
private fun TotalsGrid(t: Totals) {
    val c = Trek.colors
    val line = c.text.copy(alpha = 0.07f)
    val figures = listOf(
        Triple("Threads", "${t.threads}", false), Triple("Turns", "${t.turns}", false), Triple("Tokens", t.tokens_label, false),
        Triple("Cost", t.cost, false), Triple("Failures", "${t.failed}", t.failed > 0), Triple("Agent time", t.agent_time, false),
    )
    val shape = RoundedCornerShape(16.dp)
    Column(Modifier.fillMaxWidth().clip(shape).background(c.surface).border(0.75.dp, c.border, shape).padding(horizontal = 14.dp, vertical = 2.dp).testTag("totals")) {
        figures.chunked(3).forEachIndexed { r, row ->
            if (r > 0) HorizontalDivider(thickness = 0.75.dp, color = line)
            Row(Modifier.fillMaxWidth()) {
                row.forEachIndexed { i, (label, value, alert) -> Figure(label, value, first = i == 0, above = 12.dp, alert = alert) }
            }
        }
    }
}

/** A figure under its name, one of a few beside each other with a line between. */
@Composable
private fun RowScope.Figure(label: String, value: String, first: Boolean, above: Dp, alert: Boolean = false) {
    val c = Trek.colors
    val line = c.text.copy(alpha = 0.07f)
    Column(
        Modifier.weight(1f).drawBehind { if (!first) drawRect(line, size = Size(0.75.dp.toPx(), size.height)) }
            .semantics(mergeDescendants = true) {}.padding(vertical = above).padding(start = if (first) 0.dp else 14.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text(label, style = TrekType.caption, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        ShrinkText(value, TrekType.inter(19f, FontWeight.Medium).copy(fontFeatureSettings = TrekType.tabular), if (alert) c.failed else c.label, 0.6f)
    }
}

/** One line that gets smaller, down to [least] of its size, before it's cut short. */
@Composable
internal fun ShrinkText(text: String, style: TextStyle, color: Color, least: Float, modifier: Modifier = Modifier) {
    var scale by remember(text, style) { mutableFloatStateOf(1f) }
    Text(
        text, modifier, style = style.copy(fontSize = style.fontSize * scale), color = color, maxLines = 1, overflow = TextOverflow.Ellipsis,
        onTextLayout = { if (it.hasVisualOverflow && scale > least) scale = max(scale * 0.92f, least) },
    )
}

// MARK: Turns

/** How far a card's drawing has grown in, from 0 to 1, as it comes up; whole at once where motion is off. */
@Composable
internal fun grownIn(millis: Int, delay: Int): Float {
    val still = reduceMotion()
    val grown = remember { Animatable(if (still) 1f else 0f) }
    LaunchedEffect(Unit) { grown.animateTo(1f, tween(millis, delay, FastOutSlowInEasing)) }
    return grown.value
}

/** Turns over the range, a bar a stretch; tap a bar to read it ("2–3 PM · 4 turns · 12K tokens"). */
@Composable
private fun TurnsCard(hostId: String, chart: Chart) {
    val c = Trek.colors
    // The bar being read is one computer's, and gone when the chart no longer reaches it.
    var pick by remember(hostId) { mutableStateOf<Int?>(null) }
    val picked = pick?.takeIf { it in chart.bars.indices }
    val read = picked?.let(chart.bars::get)
    Panel(16.dp, gap = 10.dp) {
        val ink = if (read == null) c.muted else c.text
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            AnimatedContent(
                read?.line ?: "Turns per ${chart.step}", Modifier.weight(1f).testTag("turns-line"),
                transitionSpec = { fadeIn(tween(150)) togetherWith fadeOut(tween(150)) }, label = "line",
            ) { Text(it, style = TrekType.footnote, color = ink, maxLines = 1, overflow = TextOverflow.Ellipsis) }
            Text(chart.total, style = TrekType.footnote.copy(fontFeatureSettings = TrekType.tabular), color = ink, maxLines = 1)
        }
        TurnsChart(chart, grownIn(800, 50), picked) { pick = it }
    }
}

/** The bar under [x] of a chart [width] wide with [count] bars. */
internal fun barAt(x: Float, width: Float, count: Int): Int = (x / max(width, 1f) * count).toInt().coerceIn(0, max(count - 1, 0))

/** The bar a step to [to] reads, from bar [at] (-1: none) of [count]: always at least the next one that way. Null: it stays. */
internal fun stepped(at: Int, to: Float, count: Int): Int? = when {
    to > at -> max(at + 1, to.roundToInt())
    to < at -> min(at - 1, to.roundToInt())
    else -> at
}.coerceIn(0, count - 1).takeIf { it != at }

/** How tall bar [i] of [count] stands, 0 to 1 of its height, while they grow in one after another. */
internal fun grownBar(progress: Float, i: Int, count: Int): Float {
    val spread = 0.6f
    return (progress * (1 + spread) - i.toFloat() / count * spread).coerceIn(0f, 1f)
}

/** The bars, as the computer draws them: muted, at most 28 wide, the one being read darker, the labels under their bars. */
@Composable
private fun TurnsChart(chart: Chart, progress: Float, picked: Int?, onPick: (Int?) -> Unit) {
    val c = Trek.colors
    val view = LocalView.current
    val measurer = rememberTextMeasurer()
    val words = TrekType.inter(11f)
    val n = chart.bars.size
    val most = chart.bars.maxOf { it.turns }
    fun pick(i: Int?) {
        if (i != null) Haptics.tick(view)
        onPick(i)
    }
    Canvas(
        Modifier.fillMaxWidth().height(96.dp + 20.dp * TrekType.scale.coerceAtLeast(1f)).testTag("turns-chart")
            .pointerInput(chart, picked) { detectTapGestures { at -> barAt(at.x, size.width.toFloat(), n).let { pick(if (it == picked) null else it) } } }
            .semantics {
                contentDescription = "Turns per ${chart.step}"
                stateDescription = picked?.let { chart.bars[it].line } ?: chart.total
                // Before the first bar stands nothing picked: a step from there reads the first.
                val at = picked ?: -1
                progressBarRangeInfo = ProgressBarRangeInfo(at.toFloat(), -1f..(n - 1).toFloat(), n - 1)
                setProgress { to -> stepped(at, to, n)?.let { pick(it) } != null }
            },
    ) {
        val base = 96.dp.toPx()
        val gap = (if (n > 40) 1.dp else 3.dp).toPx()
        val slot = (size.width - gap * (n - 1)) / n
        fun x0(i: Int) = i * (slot + gap)
        // The stretch being read.
        picked?.let { drawRect(c.text.copy(alpha = 0.05f), Offset(x0(it) - gap / 2, 0f), Size(slot + gap, base)) }
        chart.bars.forEachIndexed { i, b ->
            if (b.turns <= 0) return@forEachIndexed
            val t = grownBar(progress, i, n)
            val h = max(b.turns.toFloat() / most * t * (base - 2.dp.toPx()), 2.dp.toPx() * t)
            val w = min(slot, 28.dp.toPx())
            drawRoundRect(
                c.text.copy(alpha = if (picked == i) 0.8f else 0.42f), Offset(x0(i) + (slot - w) / 2, base - h), Size(w, h),
                CornerRadius(min(1.5.dp.toPx(), w / 2)),
            )
        }
        drawRect(c.text.copy(alpha = 0.12f), Offset(0f, base), Size(size.width, 0.75.dp.toPx()))
        // Each label centred under its bar and kept inside the edges; one that would run into the
        // one before (large text, a narrow phone) is left out.
        var taken = Float.NEGATIVE_INFINITY
        for (tick in chart.ticks) if (tick.bar in 0 until n) {
            val label = measurer.measure(tick.label, words, maxLines = 1)
            val w = label.size.width.toFloat()
            val x = min(max(x0(tick.bar) + slot / 2, w / 2), size.width - w / 2)
            if (x - w / 2 < taken + 6.dp.toPx()) continue
            taken = x + w / 2
            drawText(label, c.muted, Offset(x - w / 2, base + 5.dp.toPx()))
        }
    }
}

// MARK: Waited on you

/** How long agents waited for the user's answers, and in which threads, longest first. */
@Composable
private fun WaitedSection(w: BasecampWaits, onOpen: (String) -> Unit) {
    val c = Trek.colors
    var all by rememberSaveable { mutableStateOf(false) }
    val rows = if (all) w.threads else w.threads.take(WAITED_SHOWN)
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Title("Waited on you")
        Panel(14.dp, Modifier.testTag("waited").animateContentSize()) {
            Row(Modifier.fillMaxWidth()) {
                Figure("Median", w.median, first = true, above = 0.dp)
                Figure("Average", w.average, first = false, above = 0.dp)
                Figure("Longest", w.longest, first = false, above = 0.dp)
            }
            Text(
                WaitedWords.asks(w.asks), style = TrekType.footnote, color = c.muted,
                modifier = Modifier.padding(top = 10.dp, bottom = if (rows.isEmpty()) 0.dp else 6.dp),
            )
            for (t in rows) {
                CardLine()
                WaitedRow(t) { onOpen(t.thread_id) }
            }
        }
        if (w.threads.size > WAITED_SHOWN) Box(
            Modifier.clickable(role = Role.Button) { all = !all }.defaultMinSize(48.dp, 48.dp).padding(horizontal = 4.dp).testTag("waited-more"),
            contentAlignment = Alignment.CenterStart,
        ) { Text(if (all) "Show less" else "Show ${w.threads.size - WAITED_SHOWN} more", style = TrekType.footnote, color = c.muted) }
        if (w.more > 0 && (all || w.threads.size <= WAITED_SHOWN)) Text(
            "and ${w.more} more on the computer", style = TrekType.footnote, color = c.muted, modifier = Modifier.padding(horizontal = 4.dp),
        )
    }
}

/** What "Waited on you" says, apart from how it's drawn. */
internal object WaitedWords {
    fun asks(n: Int) = "From an agent asking to your answer · $n ${if (n == 1) "ask" else "asks"}"

    /** Under a thread's title: its project, and that it's a sub-agent's. */
    fun under(t: WaitedThread): String =
        listOfNotNull(t.project?.takeIf { !it.isNone }?.name ?: "No project", "sub-agent".takeIf { t.sub_agent }).joinToString(" · ")
}

/** A thread that waited: its agent, title and project, and how long in all and at most. */
@Composable
private fun WaitedRow(t: WaitedThread, onClick: () -> Unit) {
    val c = Trek.colors
    val large = TrekType.scale >= LARGE_TEXT
    val under = WaitedWords.under(t)
    val times = @Composable {
        Column(horizontalAlignment = if (large) Alignment.Start else Alignment.End, verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(t.waited, style = TrekType.inter(15f, FontWeight.Medium).copy(fontFeatureSettings = TrekType.tabular), color = c.label, maxLines = 1)
            Text("longest ${t.longest}", style = TrekType.footnote.copy(fontFeatureSettings = TrekType.tabular), color = c.muted, maxLines = 1)
        }
    }
    Row(
        Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onClick)
            .semantics(mergeDescendants = true) { contentDescription = "${t.title}, $under. Waited ${t.waited}, longest ${t.longest}" }
            .defaultMinSize(minHeight = 48.dp).padding(vertical = 9.dp).testTag("waited-${t.thread_id}"),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(Modifier.defaultMinSize(22.dp, 20.dp), contentAlignment = Alignment.Center) { t.agent?.let { AgentLogo(it.logo ?: it.key, 18.dp) } }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(t.title, style = TrekType.body, color = c.label, maxLines = if (large) 3 else 1, overflow = TextOverflow.Ellipsis)
            Text(under, style = TrekType.footnote, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            // Large text leaves them no room beside the title.
            if (large) times()
        }
        if (!large) times()
    }
}

// MARK: Tables

/** A table by project or by model: name and tokens, then threads, turns and failures with the cost. */
@Composable
private fun UseTable(title: String, rows: List<UseRow>) {
    val c = Trek.colors
    val figures = TrekType.footnote.copy(fontFeatureSettings = TrekType.tabular)
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Title(title)
        Panel(14.dp, Modifier.testTag("table-$title")) {
            rows.forEachIndexed { i, row ->
                if (i > 0) CardLine()
                Row(Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}.padding(vertical = 9.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Box(Modifier.defaultMinSize(22.dp, 20.dp), contentAlignment = Alignment.Center) {
                        when {
                            row.agent != null -> AgentLogo(row.agent.logo ?: row.agent.key, 18.dp)
                            row.project != null && !row.project.isNone -> ProjectBadge(row.project, 18.dp)
                            else -> Symbol(TrekSymbol.threads, 13f, c.muted)
                        }
                    }
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Text(row.label, style = TrekType.body, color = c.label, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).alignByBaseline())
                            Text(
                                "${row.tokens_label} tokens", style = TrekType.inter(15f, FontWeight.Medium).copy(fontFeatureSettings = TrekType.tabular),
                                color = c.label, maxLines = 1, modifier = Modifier.alignByBaseline(),
                            )
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Text(
                                buildAnnotatedString {
                                    append("${row.threads} ${if (row.threads == 1) "thread" else "threads"} · ${row.turns} ${if (row.turns == 1) "turn" else "turns"}")
                                    if (row.failed > 0) {
                                        append(" · ")
                                        withStyle(SpanStyle(color = c.failed)) { append("${row.failed} failed") }
                                    }
                                },
                                style = figures, color = c.muted, maxLines = 2, modifier = Modifier.weight(1f).alignByBaseline(),
                            )
                            Text(row.cost, style = figures, color = c.muted, maxLines = 1, modifier = Modifier.alignByBaseline())
                        }
                    }
                }
            }
        }
    }
}

/** Nothing done in this range yet, and New thread. */
@Composable
private fun NoActivity(range: String, onNewThread: () -> Unit) {
    val c = Trek.colors
    Panel(14.dp) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(
                when (range) { "week" -> "No activity this week."; "all" -> "No activity yet."; else -> "No activity today." },
                style = TrekType.subheadline, color = c.muted, modifier = Modifier.weight(1f),
            )
            val source = remember { MutableInteractionSource() }
            Row(
                Modifier.pressable(source).glass(CircleShape, onCard = true).clickable(source, null, role = Role.Button, onClick = onNewThread)
                    .padding(horizontal = 12.dp, vertical = 7.dp).testTag("basecamp-new-thread"),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Symbol(TrekSymbol.newThread, 17f, c.label)
                Text("New thread", style = TrekType.inter(17f, FontWeight.SemiBold), color = c.label, maxLines = 1)
            }
        }
    }
}
