package dev.trek.mobile.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationSpec
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.zIndex
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp
import androidx.compose.ui.unit.sp
import dev.trek.mobile.R
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.MachineNames
import dev.trek.mobile.model.StatusLook
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** How far the floating tab bar reaches up from the bottom edge, past the navigation bar. */
val TabBarRoom = 62.dp + 12.dp

/** The room the "New thread" pill takes above the tab bar. */
val NewThreadRoom = 50.dp + 7.dp

/** How tall the fade above the bars is, and the solid ground it ends on above their top edge. */
val BottomFadeHeight = 32.dp
val BottomFadeLift = 10.dp

/** Folded: how tall the one row is, how far its middle is from the navigation bar (the tab bar's own), its ends from the screen's sides, and the gaps in it. */
private val FoldedHeight = 49.dp
private val FoldedMiddle = 12.dp + 31.dp
private val FoldedSide = 27.5.dp
private val FoldedGap = 13.dp

/** How far one scroll takes the page down before the bars fold (measured on the iPhone: 50 leaves them, 70 folds them). */
private val FoldAfter = 60.dp

/**
 * The bars at a tab's foot, and how far they're folded: as on the iPhone, scrolling down folds the
 * tab bar into a circle with the tab's symbol and one with Search's, New thread between them, and
 * reaching the top, or a tap on the circle, unfolds them.
 */
@Stable
class BottomBars {
    var folded by mutableStateOf(false)
        private set
    /** 0 open, 1 folded: the tab bar, closing to its circles. */
    internal val fold = Animatable(0f)
    /** The same for how wide New thread is, and for its way down between them, which comes last. */
    internal val pill = Animatable(0f)
    internal val drop = Animatable(0f)
    /** New thread stands over the tab bar: this phone can start one somewhere. */
    var starts by mutableStateOf(true)
    /** Off where the page keeps its bars whatever scrolls (a note, over its format bar). */
    var follows = true

    private var way = 0f

    fun open() {
        way = 0f
        folded = false
    }

    /**
     * The page scrolled by [by] dp (down is positive); [atTop]: it came to its top, the one place
     * a scroll brings the bars back (as on the iPhone, where any other way up leaves them folded).
     */
    fun scrolled(by: Float, atTop: Boolean = false) {
        if (!follows) return
        if (atTop) return open()
        way = if (by < 0) 0f else way + by
        if (way > FoldAfter.value) folded = true
    }

    /** The finger is off and the page at rest: the next scroll counts from here. */
    fun settled() { way = 0f }

    /** How far the open bars reach up from the navigation bar. */
    val openRoom: Dp get() = if (starts) TabBarRoom + NewThreadRoom else TabBarRoom

    /** How far the bars reach up now. */
    val room: Dp get() = lerp(openRoom, FoldedMiddle + FoldedHeight / 2, drop.value.coerceIn(0f, 1f))
}

/** The bars over the page being drawn; outside the tabs, open ones. */
val LocalBottomBars = staticCompositionLocalOf { BottomBars() }

@Composable
fun rememberBottomBars(): BottomBars {
    val bars = remember { BottomBars() }
    val still = reduceMotion()
    // As measured on the iPhone: New thread is most of the way in before it's down beside the count.
    LaunchedEffect(bars.folded) {
        val to = if (bars.folded) 1f else 0f
        fun way(seconds: Double): AnimationSpec<Float> = if (still) tween(1) else Fling.spring(seconds, threshold = 0.001f)
        launch { bars.fold.animateTo(to, way(0.23)) }
        launch { bars.pill.animateTo(to, way(0.27)) }
        // The wait keeps to the phone's own animation speed, as the springs do.
        if (bars.folded && !still) delay((65 * (coroutineContext[MotionDurationScale]?.scaleFactor ?: 1f)).toLong())
        bars.drop.animateTo(to, way(0.27))
    }
    return bars
}

/** Folds [bars] as what's in it scrolls. */
@Composable
fun Modifier.foldsBars(bars: BottomBars): Modifier {
    val density = LocalDensity.current.density
    val connection = remember(bars, density) {
        object : NestedScrollConnection {
            override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
                bars.scrolled(-consumed.y / density, atTop = available.y > 0)
                return Offset.Zero
            }

            override suspend fun onPostFling(consumed: Velocity, available: Velocity): Velocity {
                bars.settled()
                return Velocity.Zero
            }
        }
    }
    return nestedScroll(connection)
}

/**
 * A page's room at its ends: [top], and at its foot [more] over the open bars. Folding leaves it
 * as it is, as on the iPhone: nothing moves under who's reading, and a short page stays put.
 */
@Composable
fun aboveBars(top: Dp, more: Dp, start: Dp = 0.dp, end: Dp = 0.dp): PaddingValues {
    // A sheet covers the bars.
    val bars = LocalBottomBars.current.takeUnless { LocalInSheet.current }
    return remember(bars, top, more, start, end) {
        object : PaddingValues {
            override fun calculateTopPadding() = top
            override fun calculateBottomPadding() = more + (bars?.openRoom ?: 0.dp)
            override fun calculateLeftPadding(layoutDirection: LayoutDirection) = if (layoutDirection == LayoutDirection.Ltr) start else end
            override fun calculateRightPadding(layoutDirection: LayoutDirection) = if (layoutDirection == LayoutDirection.Ltr) end else start
        }
    }
}

/**
 * Rows fade out above the "New thread" pill and the tab bar, as on the iPhone (`BottomBarsFade`):
 * a fade eased most of the way to solid by its middle, then solid ground from [BottomFadeLift]
 * above the bars' top edge ([height] over the gesture bar) down to the screen's foot, so nothing
 * reads between the pill and the tab bar. It follows the bars as they fold.
 */
@Composable
fun BoxScope.BottomFade(ground: Color = Trek.colors.window, height: () -> Dp) {
    val nav = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    Box(
        Modifier.align(Alignment.BottomCenter).fillMaxWidth()
            .layout { measurable, constraints ->
                val h = (nav + height() + BottomFadeLift + BottomFadeHeight).roundToPx()
                val placed = measurable.measure(Constraints.fixed(constraints.maxWidth, h))
                layout(constraints.maxWidth, h) { placed.place(0, 0) }
            }
            .drawBehind {
                val f = BottomFadeHeight.toPx() / size.height
                drawRect(Brush.verticalGradient(0f to ground.copy(alpha = 0f), 0.55f * f to ground.copy(alpha = 0.75f), f to ground, 1f to ground))
            },
    )
}

/** Set at [points], whatever the text size: a tab bar's words don't grow on the iPhone. */
@Composable
private fun TextStyle.fixedAt(points: Float): TextStyle = with(LocalDensity.current) { copy(fontSize = points.dp.toSp(), lineHeight = (points * 1.21f).dp.toSp()) }

/** A tab's symbol, in the iPhone's points. */
private const val TabSymbol = 22.5f

/** Each tab with the iPhone's symbol, filled as iOS fills it in the tab bar, and its drawing's factor. */
enum class Tab(val label: String, val icon: Int, val factor: Float = 1.2f) {
    Threads("Threads", R.drawable.ic_bubble_left_and_text_bubble_right_fill, 1.45f),
    Basecamp("Basecamp", R.drawable.ic_mountain_2_fill, 1.77f),
    Notes("Notes", R.drawable.ic_note_text),
    Settings("Settings", R.drawable.ic_gearshape_fill),
    Search("Search", R.drawable.ic_magnifyingglass),
}

/** What goes with the bars' fold leaves in its first half, and is back in the last of the way open. */
private fun leaving(fold: Float) = (1 - 2 * fold).coerceIn(0f, 1f)

/** Lays its content out in a box between two, [across] and [down] of the way: each its left, its width, its height and how far its middle is over the foot. */
private fun Modifier.between(across: Animatable<Float, *>, down: Animatable<Float, *>, open: (Dp) -> Frame, folded: (Dp) -> Frame): Modifier = layout { measurable, constraints ->
    val whole = constraints.maxWidth.toDp()
    val (a, b, f) = Triple(open(whole), folded(whole), across.value)
    val w = lerp(a.width, b.width, f).roundToPx().coerceAtLeast(0)
    val h = lerp(a.height, b.height, f).roundToPx().coerceAtLeast(0)
    val middle = lerp(a.middle, b.middle, down.value)
    val placed = measurable.measure(Constraints.fixed(w, h))
    layout(constraints.maxWidth, (middle.roundToPx() + h / 2).coerceAtLeast(h)) { placed.placeRelative(lerp(a.left, b.left, f).roundToPx(), 0) }
}

private class Frame(val left: Dp, val width: Dp, val height: Dp, val middle: Dp)

private val OpenSide = 20.dp
private val TabsInset = 12.dp

/**
 * The floating glass tab bar of Trek on iPhone: every tab in the system's label colour, the chosen one on a soft
 * pill, and a red count on Threads for what waits on the user. Folded, [kept] (the tab, or the one
 * Search was opened from) and Search are left, each in a circle.
 */
@Composable
fun BoxScope.TabBar(bars: BottomBars, tabs: List<Tab>, tab: Tab, kept: Tab, needsYou: Int, onTab: (Tab) -> Unit) {
    val c = Trek.colors
    val view = LocalView.current
    val folded = bars.folded
    fun words(t: Tab) = if (t == Tab.Threads && needsYou > 0) "${t.label}, $needsYou need you" else t.label
    val foot = Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(WindowInsets.navigationBars.asPaddingValues())
    // Search's circle parts from the bar's end; the bar itself closes to the other.
    Box(foot) {
        Box(
            Modifier.between(bars.fold, bars.fold, { Frame(it - OpenSide - 62.dp, 62.dp, 62.dp, FoldedMiddle) }, { Frame(it - FoldedSide - FoldedHeight, FoldedHeight, FoldedHeight, FoldedMiddle) })
                .graphicsLayer { alpha = (bars.fold.value * 3).coerceIn(0f, 1f) }.toolbarGlass(),
        )
    }
    Box(foot) {
        Box(Modifier.between(bars.fold, bars.fold, { Frame(OpenSide, it - OpenSide * 2, 62.dp, FoldedMiddle) }, { Frame(FoldedSide, FoldedHeight, FoldedHeight, FoldedMiddle) }).toolbarGlass())
    }
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    BoxWithConstraints(foot.padding(bottom = 12.dp).height(62.dp).testTag("tab-bar")) {
        val whole = maxWidth
        val slot = (whole - (OpenSide + TabsInset) * 2) / tabs.size
        Row(Modifier.fillMaxSize().padding(horizontal = OpenSide + TabsInset, vertical = 4.dp)) {
            tabs.forEachIndexed { i, t ->
                val source = remember { MutableInteractionSource() }
                val chosen = t == tab
                // The two that stay go to the middle of their circles; the rest go with the bar.
                val middle = OpenSide + TabsInset + slot * (i + 0.5f)
                val to = when (t) {
                    Tab.Search -> whole - FoldedSide - FoldedHeight / 2
                    kept -> FoldedSide + FoldedHeight / 2
                    else -> null
                }
                Box(
                    // The pill is wider than its tab, reaching under the ones beside it, as on the iPhone,
                    // and stops short of the bar's ends. The longest name's is wider yet.
                    Modifier.weight(1f).fillMaxHeight()
                        // Threads' badge extends into the next slot. Paint it above every selection pill.
                        .zIndex(if (t == Tab.Threads && needsYou > 0) 1f else 0f)
                        .drawBehind {
                            val shown = leaving(bars.fold.value)
                            if (!chosen || shown == 0f) return@drawBehind
                            val beside = if (t == Tab.Basecamp) 12.5.dp else 7.dp
                            val first = (if (i == 0) 8.dp else beside).toPx()
                            val last = (if (i == tabs.lastIndex) 8.dp else beside).toPx()
                            val (left, right) = if (rtl) last to first else first to last
                            drawRoundRect(
                                if (c.dark) c.window.copy(alpha = 0.85f) else c.text.copy(alpha = 0.08f), Offset(-left, 0f),
                                Size(size.width + left + right, size.height), CornerRadius(size.height / 2), alpha = shown,
                            )
                        }
                        .then(
                            if (folded) Modifier.clearAndSetSemantics {}
                            else Modifier.pressable(source, small = true)
                                .clickable(source, indication = null, role = Role.Tab) {
                                    if (!chosen) Haptics.tick(view)
                                    onTab(t)
                                }
                                .semantics {
                                    selected = chosen
                                    contentDescription = words(t)
                                }
                                .testTag("tab-${t.name}"),
                        ),
                    contentAlignment = Alignment.Center,
                ) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        // One height for every tab, so the labels line up: the wide drawings spill sideways.
                        Box(
                            Modifier.height(26.dp).graphicsLayer {
                                val f = bars.fold.value
                                if (to == null) alpha = leaving(f)
                                else {
                                    val way = (to - middle).toPx() * f
                                    translationX = if (rtl) -way else way
                                    // Up here by half the label under it.
                                    translationY = LabelRise.toPx() * f
                                }
                            },
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(painterResource(t.icon), null, tint = c.label, modifier = Modifier.requiredSize(sym(TabSymbol, t.factor)))
                            if (t == Tab.Threads && needsYou > 0) {
                                // The badge does grow, from its top left corner, and never shrinks.
                                val more = (TrekType.grown(12f) - 12f).coerceAtLeast(0f)
                                val high = 18.dp + (more * 1.3f).dp
                                Text(
                                    if (needsYou > 999) "999+" else "$needsYou",
                                    style = TrekType.inter(12f, FontWeight.Medium).fixedAt(12f + more * 0.9f), color = Color.White,
                                    textAlign = TextAlign.Center,
                                    // The tab's own description says the count: the badge isn't read twice.
                                    modifier = Modifier.clearAndSetSemantics {}.align(Alignment.TopStart).offset(x = sym(TabSymbol, t.factor) - 7.dp, y = (-4).dp)
                                        // Closer over the symbol in its circle.
                                        .graphicsLayer {
                                            translationX = (if (rtl) 6.5.dp else (-6.5).dp).toPx() * bars.fold.value
                                            translationY = (-1.5).dp.toPx() * bars.fold.value
                                        }
                                        .width(18.dp).wrapContentWidth(Alignment.Start, unbounded = true)
                                        .clip(CircleShape).background(Badge).height(high).widthIn(min = high).padding(horizontal = 5.dp).wrapContentHeight(),
                                )
                            }
                        }
                        Spacer(Modifier.height(2.dp))
                        Text(
                            t.label, style = TrekType.inter(10f, if (chosen) FontWeight.SemiBold else FontWeight.Medium).copy(letterSpacing = 0.2.sp).fixedAt(10f * Trek.drawn.look.uiScale.toFloat()),
                            color = c.label, maxLines = 1,
                            modifier = Modifier.clearAndSetSemantics {}.graphicsLayer { alpha = leaving(bars.fold.value) },
                        )
                    }
                }
            }
        }
        if (folded) {
            val circle = Modifier.padding(horizontal = FoldedSide).size(FoldedHeight).clip(CircleShape)
            Box(
                circle.align(Alignment.CenterStart)
                    .clickable(remember { MutableInteractionSource() }, null, onClickLabel = "Shows the tabs", role = Role.Tab) { Haptics.tick(view); bars.open() }
                    .semantics { selected = kept == tab; contentDescription = words(kept) }.testTag("folded-tab"),
            )
            Box(
                circle.align(Alignment.CenterEnd)
                    .clickable(remember { MutableInteractionSource() }, null, role = Role.Tab) {
                        Haptics.tick(view)
                        if (tab == Tab.Search) bars.open() else onTab(Tab.Search)
                    }
                    .semantics { selected = tab == Tab.Search; contentDescription = Tab.Search.label }.testTag("folded-search"),
            )
        }
    }
}

/** How far over its tab's middle a symbol sits, for the label under it. */
private val LabelRise = 7.dp

/**
 * The glass pill over the tab bar on every tab, as on the iPhone: start a new thread, a hand
 * with how many threads wait on the user (one opens it; more, a list to pick from), and how many
 * agents are at work, or which computer can't be reached: beacons for work the phone can no longer
 * see would claim more than it knows. Folded, between the two circles, it only starts a thread.
 */
@Composable
fun BoxScope.NewThreadPill(bars: BottomBars, working: Int, waiting: List<HostThread>, away: Away?, onClick: () -> Unit, onOpen: (String) -> Unit) {
    val c = Trek.colors
    val source = remember { MutableInteractionSource() }
    var choosing by remember { mutableStateOf(false) }
    val side = FoldedSide + FoldedHeight + FoldedGap
    Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(WindowInsets.navigationBars.asPaddingValues())) {
        Row(
            Modifier.between(bars.pill, bars.drop, { Frame(OpenSide, it - OpenSide * 2, 50.dp, TabBarRoom + 7.dp + 25.dp) }, { Frame(side, it - side * 2, FoldedHeight, FoldedMiddle) })
                .toolbarGlass()
                .testTag("new-thread-pill"),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Row(
                Modifier.weight(1f).fillMaxHeight().pressable(source)
                    .clickable(source, indication = null, role = Role.Button, onClick = onClick)
                    .semantics(mergeDescendants = true) { contentDescription = "New thread" }
                    .padding(start = 18.dp, end = 8.dp)
                    .testTag("new-thread"),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Icon(painterResource(R.drawable.ic_plus), null, tint = c.text, modifier = Modifier.size(sym(15f)))
                Text("New thread", style = TrekType.inter(17f, FontWeight.Medium), color = c.text, maxLines = 1, softWrap = false)
            }
            AnimatedVisibility(!bars.folded, enter = fadeIn(tween(200, delayMillis = 100)), exit = fadeOut(tween(80))) {
                PillWords(working, waiting, away, onOpen) { choosing = true }
            }
        }
        Box(Modifier.align(Alignment.TopEnd)) {
            DropdownMenu(choosing, onDismissRequest = { choosing = false }, containerColor = c.raised) {
                Text(
                    "Waiting on you", style = TrekType.footnote, color = c.muted,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp).semantics { heading() },
                )
                waiting.take(8).forEach { t ->
                    DropdownMenuItem(
                        text = {
                            Text(
                                "${t.thread.title} · ${StatusLook.of(t.thread)?.label ?: "Needs you"}",
                                style = TrekType.subheadline, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis,
                            )
                        },
                        onClick = { choosing = false; onOpen(t.key) },
                    )
                }
            }
        }
    }
}

/** The pill's far end: who waits, and who's at work or can't be reached. */
@Composable
private fun PillWords(working: Int, waiting: List<HostThread>, away: Away?, onOpen: (String) -> Unit, onChoose: () -> Unit) {
    val c = Trek.colors
    Row(Modifier.fillMaxHeight(), verticalAlignment = Alignment.CenterVertically) {
        if (waiting.isNotEmpty()) Box {
            Row(
                Modifier.fillMaxHeight().clip(CircleShape)
                    .clickable(role = Role.Button, onClickLabel = if (waiting.size == 1) "Opens it" else "Lists them") {
                        if (waiting.size == 1) onOpen(waiting.first().key) else onChoose()
                    }
                    .semantics(mergeDescendants = true) { contentDescription = "${waiting.size} waiting on you" }
                    .padding(horizontal = 8.dp)
                    .testTag("waiting"),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Icon(painterResource(R.drawable.ic_hand_raised_fill), null, tint = c.emberInk, modifier = Modifier.size(sym(TrekType.grown(13f))))
                Text("${waiting.size}", style = TrekType.inter(13f, FontWeight.SemiBold), color = c.emberInk, modifier = Modifier.clearAndSetSemantics {})
            }
        }
        if (away != null) {
            Row(
                horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.widthIn(max = 170.dp).padding(start = 6.dp, end = 16.dp).semantics(mergeDescendants = true) {}.testTag("away"),
            ) {
                Symbol(if (away.notLetIn) R.drawable.ic_exclamationmark_bubble else R.drawable.ic_wifi_exclamationmark, 13f, c.caution)
                Text(away.words, style = TrekType.inter(13f, FontWeight.Medium), color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        } else if (working > 0) {
            Row(
                horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.padding(start = 6.dp, end = 16.dp).semantics(mergeDescendants = true) { contentDescription = "$working working" },
            ) {
                Breathing(c.working, Modifier.size(6.dp))
                Text("$working working", style = TrekType.inter(13f, FontWeight.Medium), color = c.muted, modifier = Modifier.clearAndSetSemantics {})
            }
        } else Spacer(Modifier.width(10.dp))
    }
}

/** The computers that can't be reached, in the pill's words. */
data class Away(val words: String, val notLetIn: Boolean)

/** "Can't reach MacBook Pro", "Not let in yet" by one that answers, or how many are offline. */
fun awayWords(hosts: List<HostUi>): Away? {
    val away = hosts.filter { it.isAway }
    val one = away.singleOrNull()
    return when {
        away.isEmpty() -> null
        one == null -> Away("${away.size} machines offline", away.all { it.notLetIn })
        one.notLetIn -> Away("Not let in yet", true)
        else -> Away("Can't reach ${MachineNames.short(one.name)}", false)
    }
}

/** The system's badge red, as on the iPhone's tab bar. */
private val Badge = Color(0xFFFF3B30)
