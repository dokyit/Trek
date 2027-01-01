package dev.trek.mobile.ui

import androidx.compose.animation.core.tween
import android.content.Context
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.PullToRefreshDefaults
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import kotlin.math.roundToInt
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toSize
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.ArtSurface
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.MachineKind
import dev.trek.mobile.model.MachineNames
import dev.trek.mobile.model.NewThreadIn
import dev.trek.mobile.model.ProjectGroup
import dev.trek.mobile.model.ThreadGrouping
import dev.trek.mobile.model.ThreadGroups
import dev.trek.mobile.model.ThreadSections
import dev.trek.mobile.model.UiState
import dev.trek.mobile.model.offersWake
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.sectionName
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** From this text size a card's one button goes under its words too. */
private const val LARGE_TEXT = 1.6f
/** Quiet threads a project shows before "Show more", and settled ones. */
private const val QUIET_SHOWN = 3
private const val SETTLED_SHOWN = 5

/** Threads the Needs you block shows before "Show more": the rest of the list stays in reach. */
private const val NEEDS_SHOWN = 4
private const val NEEDS = "needs"

/** How the list is arranged, kept across launches. */
private const val GROUPING = "threadGrouping"

/**
 * Every thread on the paired computers, laid out as Trek on iPhone does. What waits on the user
 * first, in the one tinted block; then Pinned; then what's at work, across projects (Active); then
 * each project with its quiet threads, one line each; Snoozed; and Settled folded away. Or by
 * status, under the same block. Colour only where something wants action, is moving or broke.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalFoundationApi::class)
@Composable
fun HomeScreen(ui: UiState, model: AppModel, onOpen: (String) -> Unit, onNewThread: () -> Unit, onPairAgain: () -> Unit, onDemo: () -> Unit = {}, onNewThreadIn: (NewThreadIn) -> Unit = {}) {
    val c = Trek.colors
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("trek", Context.MODE_PRIVATE) }
    var grouping by remember { mutableStateOf(ThreadGrouping.entries.firstOrNull { it.name == prefs.getString(GROUPING, null) } ?: ThreadGrouping.PROJECT) }
    var folded by rememberSaveable { mutableStateOf(listOf<String>()) }
    // Groups showing all their threads, not just the first few.
    var showingAll by rememberSaveable { mutableStateOf(listOf<String>()) }
    var settledOpen by rememberSaveable { mutableStateOf(false) }
    var projectFilter by rememberSaveable { mutableStateOf<String?>(null) }
    var pickedMachine by rememberSaveable { mutableStateOf<String?>(null) }
    // Only while it's still paired and its chips are on offer: a computer unpaired meanwhile
    // mustn't leave the list filtered to nothing.
    val machine = pickedMachine?.takeIf { id -> ui.hosts.size > 1 && ui.hosts.any { it.hostId == id } }
    val filtering = machine != null || projectFilter != null

    val swiped = remember { mutableStateOf<String?>(null) }
    var menu by remember { mutableStateOf<String?>(null) }
    // By their keys, so turning the phone keeps what was open.
    var snoozing by rememberSaveable { mutableStateOf<String?>(null) }
    var pickingTime by rememberSaveable { mutableStateOf<String?>(null) }
    var deleting by rememberSaveable { mutableStateOf<String?>(null) }
    var deletes by rememberSaveable { mutableStateOf("") }

    val scope = rememberCoroutineScope()
    // Every computer's plan usage, for its threads' menus.
    val answering = ui.hosts.filter { it.connected }.map { it.hostId }
    LaunchedEffect(answering) { for (id in answering) model.usages.load(id, quiet = true) }
    var refreshing by remember { mutableStateOf(false) }
    val list = rememberLazyListState()
    val density = LocalDensity.current
    val under by remember { derivedStateOf { list.canScrollBackward } }
    val smallTitle by remember {
        derivedStateOf { list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > with(density) { 36.dp.toPx() } }
    }
    LaunchedEffect(list.isScrollInProgress) { if (list.isScrollInProgress) swiped.value = null }

    val all = remember(ui.threads) { ThreadSections.listed(ui.threads) }
    val shown = remember(all, machine, projectFilter) {
        all.filter { (machine == null || it.hostId == machine) && (projectFilter == null || "${it.hostId}:${it.thread.project?.id}" == projectFilter) }
    }
    val sections = remember(shown) { ThreadSections.of(shown) }
    val hosts = remember(ui.hosts) { ui.hosts.associateBy { it.hostId } }
    val unsent by model.unsent.threads.collectAsStateWithLifecycle(model.unsent.now)

    fun toggle(name: String, on: List<String>, set: (List<String>) -> Unit) = set(if (name in on) on - name else on + name)
    fun fold(key: String) = toggle(key, folded) { folded = it }
    fun more(key: String) = toggle(key, showingAll) { showingAll = it }

    @Composable
    fun LazyItemScope.Row(row: HostThread, showsProject: Boolean, wash: Wash? = null) {
        val (leading, trailing) = rowSwipes(row, model.actions) { snoozing = row.key }
        // The computer's name on a row only when the list shows several.
        val host = if (ui.hosts.size > 1 && machine == null) hosts[row.hostId] else null
        val place = remember { arrayOfNulls<LayoutCoordinates>(1) }
        Box(Modifier.animateItem().onPlaced { place[0] = it }) {
            // The wash slides with its row, off the edge of the page.
            SwipeRow(row.key, swiped, leading, trailing) {
                Box(Modifier.needsWash(wash)) {
                    @OptIn(ExperimentalFoundationApi::class)
                    ThreadRow(
                        row, showsProject = showsProject, machine = host?.name, kind = host?.kind ?: MachineKind.UNKNOWN, unsent = row.key in unsent,
                        modifier = Modifier.combinedClickable(
                            onLongClickLabel = "Thread actions",
                            onLongClick = { menu = row.key },
                        ) { if (swiped.value != null) swiped.value = null else onOpen(row.key) }.swipesByName(leading, trailing),
                    )
                }
            }
            RowMenu(
                row, menu == row.key, model.actions, onDismiss = { menu = null }, onPickTime = { pickingTime = row.key },
                onDelete = { model.actions.delete(row, confirm = { deletes = it; deleting = row.key }) },
                bounds = { place[0]?.takeIf { it.isAttached }?.let { Rect(it.positionInWindow(), it.size.toSize()) } },
            ) {
                Box(Modifier.needsWash(wash)) { ThreadRow(row, showsProject = showsProject, machine = host?.name, kind = host?.kind ?: MachineKind.UNKNOWN, unsent = row.key in unsent) }
            }
        }
    }

    fun LazyListScope.section(title: String, rows: List<HostThread>) {
        if (rows.isEmpty()) return
        val shut = title in folded
        // Held at the top while its rows pass under it, as on the iPhone.
        stickyHeader(key = "section:$title") { HeaderGround { SectionHeader(title, rows.size, shut) { fold(title) } } }
        if (!shut) items(rows, key = { it.key }) { Row(it, showsProject = true) }
    }

    fun LazyListScope.project(g: ProjectGroup) {
        val key = "project:${g.id}"
        val shut = key in folded
        stickyHeader(key = key) { HeaderGround { ProjectHeader(g, shut, NewThreadIn.of(g, ui.projects)?.let { at -> { onNewThreadIn(at) } }) { fold(key) } } }
        if (shut) return
        val everything = key in showingAll
        items(if (everything) g.rows else g.rows.take(QUIET_SHOWN), key = { it.key }) { Row(it, showsProject = false) }
        if (g.count > QUIET_SHOWN) item(key = "more:$key") { MoreRow(if (everything) 0 else g.count - QUIET_SHOWN) { more(key) } }
    }

    fun LazyListScope.settled(groups: List<ProjectGroup>) {
        val total = groups.sumOf { it.count }
        if (total == 0) return
        stickyHeader(key = "section:Settled") { HeaderGround { SectionHeader("Settled", total, !settledOpen) { settledOpen = !settledOpen } } }
        if (settledOpen) for (g in groups) {
            val key = "settled:${g.id}"
            val everything = key in showingAll
            item(key = key) { SettledLabel(g) }
            items(if (everything) g.rows else g.rows.take(SETTLED_SHOWN), key = { it.key }) { Row(it, showsProject = false) }
            if (g.count > SETTLED_SHOWN) item(key = "more:$key") { MoreRow(if (everything) 0 else g.count - SETTLED_SHOWN) { more(key) } }
        }
    }

    // A refusal that came after its thread was left shows here.
    val toasts = remember { ToastState() }
    var usage by rememberSaveable { mutableStateOf(false) }
    // Said in the sheet while it's up.
    if (!usage) CollectToasts(model.notices, toasts)
    var settingUp by rememberSaveable { mutableStateOf(false) }
    val pull = rememberPullToRefreshState()
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding() + BarHeight
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()

    Box(Modifier.fillMaxSize().background(c.window)) {
        ArtBackdrop(ArtSurface.THREAD_LIST, 300.dp)
        PullToRefreshBox(
            isRefreshing = refreshing,
            onRefresh = {
                refreshing = true
                model.wake()
                scope.launch { delay(800); refreshing = false }
            },
            state = pull,
            indicator = {
                PullToRefreshDefaults.Indicator(
                    pull, refreshing, Modifier.align(Alignment.TopCenter).statusBarsPadding(),
                    containerColor = c.raised, color = c.text,
                )
            },
            modifier = Modifier.fillMaxSize(),
        ) {
            KeptColumn(
                // The list starts under the bar, so a section's header is held there and not behind it.
                Modifier.fillMaxSize().padding(top = top).testTag("thread-list"),
                state = list,
                contentPadding = aboveBars(4.dp, bottom + 42.dp),
            ) {
                item(key = "title") { LargeTitle("Threads") }
                if (ui.hosts.size > 1) item(key = "machines") {
                    MachineChips(ui.hosts, machine, Modifier.padding(horizontal = 16.dp)) { pickedMachine = it }
                }
                model.offeredUpdate(ui)?.let { update ->
                    // Fades where it stands: sliding, it would pass over the title and the chips.
                    item(key = "update") { UpdateCard(model, update, ui.phoneUpdate, Modifier.animateItem(fadeOutSpec = tween(120)).padding(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 8.dp)) }
                }
                items(ui.hosts.filter { it.isAway }, key = { "host:" + it.hostId }) { h ->
                    Box(Modifier.animateItem().padding(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 8.dp)) {
                        val state = h.state
                        if (state is ConnectionState.IdentityChanged) IdentityChangedCard(h.name, state, onPairAgain)
                        else ConnectionBanner(h, onRetry = { model.tryNow(h.hostId) }, onPairAgain = onPairAgain, onWake = { model.wake(h.hostId) }.takeIf { ui.offersWake(h) })
                    }
                }

                val needs = sections.needsYou
                if (needs.isNotEmpty()) {
                    val everything = NEEDS in showingAll
                    val some = if (everything) needs else needs.take(NEEDS_SHOWN)
                    val hasMore = needs.size > NEEDS_SHOWN
                    item(key = NEEDS) { NeedsHeader(needs.size) }
                    items(some, key = { it.key }) {
                        Row(it, showsProject = true, wash = if (!hasMore && it.key == some.last().key) Wash.BOTTOM else Wash.MIDDLE)
                    }
                    if (hasMore) item(key = "more:$NEEDS") { MoreRow(needs.size - some.size, Wash.BOTTOM) { more(NEEDS) } }
                }

                when (grouping) {
                    ThreadGrouping.PROJECT -> {
                        val active = ThreadGroups.active(shown)
                        val groups = ThreadGroups.quietGroups(shown)
                        section("Pinned", sections.pinned)
                        section("Active", active)
                        if (groups.isNotEmpty()) {
                            item(key = "projects") { ProjectsLabel(groups.size) }
                            for (g in groups) project(g)
                        }
                        if (groups.isEmpty() && active.isEmpty() && sections.pinned.isEmpty() && needs.isEmpty() && all.isNotEmpty() &&
                            shown.isNotEmpty() && ui.hosts.any { it.connected }
                        ) item(key = "zero") {
                            Empty(TrekSymbol.done, "Inbox zero", "Running agents and anything that needs you will show up here.")
                        }
                        section("Snoozed", sections.snoozed)
                        settled(ThreadGroups.settledGroups(shown))
                    }
                    ThreadGrouping.STATUS -> {
                        section("Pinned", sections.pinned)
                        section("Working", sections.working)
                        section("In the background", sections.inBackground)
                        section("Snoozed", sections.snoozed)
                        section("Recent", sections.recent)
                    }
                }
                // The filter, not the inbox, is why nothing shows.
                if (filtering && shown.isEmpty() && all.isNotEmpty()) item(key = "filtered") {
                    Empty(R.drawable.ic_line_3_horizontal_decrease, "No threads here", "Nothing matches the project or machine you picked.") {
                        QuietButton("Show every thread", { projectFilter = null; pickedMachine = null }, Modifier.testTag("show-every"))
                    }
                }
                if (all.isEmpty() && ui.hosts.any { it.connected }) item(key = "none") {
                    // A first launch: only this phone is a machine.
                    if (!ui.demo && ui.computers.isEmpty()) FirstLaunchEmpty(onPairAgain, { settingUp = true }, onDemo)
                    else Empty(TrekSymbol.threads, "No threads yet", "Start one here or on your computer.")
                }
            }
        }
        TopGround(
            under = under, title = "Threads", showTitle = smallTitle, art = ArtSurface.THREAD_LIST,
            trailing = {
                UsageButton(model) { usage = true }
                ListMenu(
                    ui, grouping, machine, projectFilter, filtering,
                    onGrouping = {
                        grouping = it
                        prefs.edit().putString(GROUPING, it.name).apply()
                    },
                    onMachine = { pickedMachine = it }, onProject = { projectFilter = it },
                    onAllRead = { all.filter { it.thread.unseen }.forEach(model.actions::markRead) },
                    onNewThread = onNewThread,
                )
            },
        )
        Toasts(toasts)
    }

    if (usage) UsageSheet(model) { usage = false }
    if (settingUp) PhoneSetupSheet(model) { settingUp = false }
    snoozing?.let(model::row)?.let { row -> SnoozeChoice(row, model.actions, onPickTime = { pickingTime = row.key }, onDismiss = { snoozing = null }) }
    pickingTime?.let(model::row)?.let { row -> SnoozePicker(row, model.actions) { pickingTime = null } }
    deleting?.let(model::row)?.let { row -> DeleteConfirmation(DeleteAsk(row, deletes), onDelete = { model.actions.delete(row, confirmed = true) }, onDismiss = { deleting = null }) }
}

/** Which slice of the Needs you block's wash a row stands on. */
private enum class Wash { TOP, MIDDLE, BOTTOM }

/** The one tinted block on the page, drawn row by row so its rows move like any others: 8 % ember, inset 12, corners of 18. */
@Composable
private fun Modifier.needsWash(part: Wash?): Modifier {
    if (part == null) return this
    val top = if (part == Wash.TOP) Trek.corner(18f) else 0.dp
    val foot = if (part == Wash.BOTTOM) Trek.corner(18f) else 0.dp
    return padding(horizontal = 12.dp).padding(top = if (part == Wash.TOP) 12.dp else 0.dp)
        .clip(RoundedCornerShape(top, top, foot, foot)).background(Trek.colors.emberWash)
        .layoutOutset()
}

/** Lets a washed row keep the list's own insets: its content reaches 12 dp past the wash each side. */
private fun Modifier.layoutOutset(): Modifier = this.then(
    Modifier.layout { measurable, constraints ->
        val out = 12.dp.roundToPx()
        val placed = measurable.measure(constraints.copy(minWidth = constraints.maxWidth + 2 * out, maxWidth = constraints.maxWidth + 2 * out))
        layout(constraints.maxWidth, placed.height) { placed.place(-out, 0) }
    },
)

/** A count that rolls to its new number, as a row comes in or goes. */
@Composable
private fun RollingCount(count: Int, color: androidx.compose.ui.graphics.Color, weight: FontWeight = FontWeight.Normal, size: Float = 15f) {
    AnimatedContent(
        count, label = "count",
        transitionSpec = {
            val up = if (targetState > initialState) 1 else -1
            (slideInVertically { it * up } + fadeIn()) togetherWith (slideOutVertically { -it * up } + fadeOut())
        },
    ) { Text("$it", style = TrekType.inter(size, weight).copy(fontFeatureSettings = TrekType.tabular), color = color) }
}

@Composable
private fun NeedsHeader(count: Int) {
    val c = Trek.colors
    Row(
        Modifier.needsWash(Wash.TOP).fillMaxWidth().padding(start = 20.dp, end = 18.dp, top = 14.dp, bottom = 5.dp).testTag("section-Needs you")
            .semantics(mergeDescendants = true) { heading(); contentDescription = "Needs you, $count" },
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text("Needs you", style = TrekType.inter(15f, FontWeight.SemiBold), color = c.emberInk)
        Box(Modifier.clip(CircleShape).background(c.ember.copy(alpha = 0.16f)).padding(horizontal = 7.dp, vertical = 1.dp)) {
            RollingCount(count, c.emberInk, FontWeight.SemiBold, 13f)
        }
    }
}

/** "Show 5 more", under a group's first few. */
@Composable
private fun LazyItemScope.MoreRow(hidden: Int, wash: Wash? = null, onClick: () -> Unit) {
    Text(
        if (hidden > 0) "Show $hidden more" else "Show less", style = TrekType.inter(15f, FontWeight.Medium), color = Trek.colors.muted,
        modifier = Modifier.animateItem().needsWash(wash).fillMaxWidth().clickable(role = Role.Button, onClick = onClick).heightIn(min = 44.dp)
            .padding(start = 20.dp + TitleInset, end = 18.dp, top = 11.dp, bottom = if (wash == null) 11.dp else 15.dp).testTag("more"),
    )
}

@Composable
private fun Chevron(folded: Boolean) {
    val turn by animateFloatAsState(if (folded) -90f else 0f, label = "fold")
    Symbol(R.drawable.ic_chevron_down, TrekType.grown(12f), Trek.colors.muted.copy(alpha = 0.8f), Modifier.graphicsLayer { rotationZ = turn })
}

/**
 * A section header held at the top of the list stands on the list's own ground, edge to edge, so
 * the rows passing under it don't show through its words. Over art across the list, the ground is
 * that art, in its place on the screen and under the same scrim: a plain band would cut across the
 * picture.
 */
@Composable
private fun HeaderGround(content: @Composable () -> Unit) {
    var at by remember { mutableStateOf(Offset.Zero) }
    val root = LocalView.current.rootView
    Box(Modifier.fillMaxWidth()) {
        Box(Modifier.matchParentSize().background(Trek.colors.window).onGloballyPositioned { at = it.positionInWindow() }.clipToBounds()) {
            ArtBackdrop(
                ArtSurface.THREAD_LIST, fullOnly = true,
                // Laid out as the list's own art is, across the window, and moved up by where this header is.
                modifier = Modifier.layout { measurable, room ->
                    val whole = measurable.measure(Constraints.fixed(maxOf(root.width, room.maxWidth), maxOf(root.height, room.maxHeight)))
                    layout(room.maxWidth, room.maxHeight) { whole.place(-at.x.roundToInt(), -at.y.roundToInt()) }
                },
            )
        }
        content()
    }
}

/** A section's title, how many it holds, and its fold chevron. */
@Composable
private fun SectionHeader(title: String, count: Int, folded: Boolean, onFold: () -> Unit) {
    val c = Trek.colors
    Row(
        Modifier.fillMaxWidth().clickable(onClickLabel = if (folded) "Shows them" else "Folds them away", onClick = onFold)
            .padding(start = 20.dp, end = 17.dp, top = 26.dp, bottom = 10.dp)
            .semantics(mergeDescendants = true) { heading(); contentDescription = "$title, $count" }
            .testTag("section-$title"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp),
    ) {
        Text(title, style = TrekType.inter(15f, FontWeight.SemiBold), color = c.muted)
        RollingCount(count, c.muted.copy(alpha = 0.7f))
        Spacer(Modifier.weight(1f))
        Chevron(folded)
    }
}

/** What the groups under it are, as a section's title is drawn, without a fold: "Projects 4". */
@Composable
private fun ProjectsLabel(count: Int) {
    val c = Trek.colors
    Row(
        Modifier.fillMaxWidth().padding(start = 20.dp, end = 18.dp, top = 26.dp, bottom = 10.dp).semantics(mergeDescendants = true) { heading() }.testTag("section-Projects"),
        horizontalArrangement = Arrangement.spacedBy(7.dp),
    ) {
        Text("Projects", style = TrekType.inter(15f, FontWeight.SemiBold), color = c.muted)
        Text("$count", style = TrekType.inter(15f).copy(fontFeatureSettings = TrekType.tabular), color = c.muted.copy(alpha = 0.7f))
    }
}

/** A project's header: its badge and name, what's new in it, how many, the fold chevron, and a + that starts a thread in it (`onNew`). */
@Composable
private fun ProjectHeader(g: ProjectGroup, folded: Boolean, onNew: (() -> Unit)?, onFold: () -> Unit) = Box(Modifier.fillMaxWidth()) {
    val c = Trek.colors
    val small = TrekType.inter(13f, FontWeight.Medium).copy(fontFeatureSettings = TrekType.tabular)
    Row(
        Modifier.fillMaxWidth()
            .clickable(onClickLabel = if (folded) "Shows its threads" else "Folds its threads away", onClick = onFold)
            .padding(start = 20.dp, end = if (onNew != null) 52.dp else 17.dp, top = 29.dp, bottom = 11.dp)
            .semantics(mergeDescendants = true) { heading() }.testTag("project-${g.name}"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        val p = g.project
        if (p != null) ProjectBadge(p, 18.dp, hostId = g.iconHost)
        else Box(
            Modifier.size(22.dp, 18.dp).clip(RoundedCornerShape(Trek.corner(4.5f))).background(c.text.copy(alpha = 0.08f)), contentAlignment = Alignment.Center,
        ) { Symbol(TrekSymbol.threads, 11f, c.muted) }
        Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(
                g.name, style = TrekType.inter(15f, FontWeight.SemiBold), color = c.text.copy(alpha = 0.88f), maxLines = 1,
                overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false),
            )
            if (g.unread > 0) Text("${g.unread} new", style = small, color = c.done, maxLines = 1)
        }
        Text("${g.count}", style = small, color = c.muted.copy(alpha = 0.7f))
        Chevron(folded)
    }
    // A finger's width and height, over the header's own: the header is no taller for it.
    if (onNew != null) Box(
        Modifier.align(Alignment.CenterEnd).offset(y = 6.dp).padding(end = 4.dp).size(48.dp).clip(CircleShape)
            .clickable(role = Role.Button, onClick = onNew).semantics { contentDescription = "New thread in ${g.name}" }.testTag("new-in-${g.name}"),
        contentAlignment = Alignment.Center,
    ) { Symbol(R.drawable.ic_plus, 14f, c.muted, Modifier.offset(y = 3.dp)) }
}

/** Inside Settled: the project the threads under it are in. */
@Composable
private fun LazyItemScope.SettledLabel(g: ProjectGroup) {
    val c = Trek.colors
    Row(
        Modifier.animateItem().fillMaxWidth().padding(start = 20.dp, end = 18.dp, top = 10.dp, bottom = 2.dp).semantics(mergeDescendants = true) {},
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp),
    ) {
        g.project?.takeIf { !it.isNone }?.let { ProjectBadge(it, 15.dp, hostId = g.iconHost) }
        Text(g.name, style = TrekType.inter(13f, FontWeight.SemiBold), color = c.muted)
        Text("${g.count}", style = TrekType.footnote.copy(fontFeatureSettings = TrekType.tabular), color = c.muted.copy(alpha = 0.7f))
    }
}

/** What an empty page says, at the size of iOS's own: its system font's 20 points in Inter, which runs wider. */
internal val EmptyTitle get() = TrekType.inter(19f, FontWeight.Bold)
internal val EmptyWords get() = TrekType.inter(18f).copy(lineHeight = TrekType.fit(24.5f))

/** How wide those words run before they wrap. */
internal val EmptyWidth = 334.dp

/** Nothing to show, and why: a symbol, a title, a line, and perhaps a way on. */
@Composable
private fun Empty(icon: Int, title: String, text: String, action: @Composable () -> Unit = {}) {
    val c = Trek.colors
    Column(
        Modifier.fillMaxWidth().padding(top = 30.dp, bottom = 62.dp, start = 32.dp, end = 32.dp).testTag("empty"),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        Symbol(icon, 38f, c.sectionName, Modifier.padding(bottom = 18.dp))
        Text(title, style = EmptyTitle, color = c.label, textAlign = TextAlign.Center)
        Text(text, style = EmptyWords, color = c.sectionName, textAlign = TextAlign.Center, modifier = Modifier.widthIn(max = EmptyWidth))
        action()
    }
}

/** Which computers' threads the list shows: all, or one, each by its mark and colour. A red dot: it can't be reached. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun MachineChips(hosts: List<HostUi>, picked: String?, modifier: Modifier = Modifier, onPick: (String?) -> Unit) {
    val c = Trek.colors
    FlowRow(modifier.testTag("machines"), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Box(Modifier.clickable(remember { MutableInteractionSource() }, null, role = Role.Tab) { onPick(null) }.padding(vertical = 6.dp).semantics { selected = picked == null }) {
            Box(
                Modifier.height(32.dp).clip(CircleShape).background(c.text.copy(alpha = if (picked == null) 0.14f else 0.06f)).padding(horizontal = 14.dp),
                contentAlignment = Alignment.Center,
            ) { Text("All", style = TrekType.inter(15f, FontWeight.Medium), color = if (picked == null) c.text else c.text.copy(alpha = 0.75f)) }
        }
        for (h in hosts) Box(
            Modifier.clickable(remember { MutableInteractionSource() }, null, role = Role.Tab) { onPick(if (picked == h.hostId) null else h.hostId) }
                .padding(vertical = 6.dp)
                .semantics(mergeDescendants = true) {
                    selected = picked == h.hostId
                    contentDescription = h.name + (h.kind.word?.let { ", $it" } ?: "")
                },
        ) {
            MachineTag(MachineNames.short(h.name), h.kind, selected = picked == h.hostId)
            if (!h.connected) Box(Modifier.align(Alignment.TopEnd).offset(1.dp, (-1).dp).size(7.dp).clip(CircleShape).background(c.failed))
        }
    }
}

/**
 * What a connection is doing, above the list, with the threads it last sent still under it. While
 * it waits to look again, "Try now" (or a tap on it) looks at once; a computer that refused this
 * phone offers to pair again. "Wake" is beside it when another computer can wake this one.
 */
@Composable
internal fun ConnectionBanner(h: HostUi, onRetry: () -> Unit, onPairAgain: () -> Unit, onWake: (() -> Unit)? = null) {
    val c = Trek.colors
    val waiting = h.unreachable || h.notLetIn
    val both = waiting && onWake != null
    // Two buttons go under the words where the three don't fit on one line; one stays beside them till large text.
    @OptIn(ExperimentalLayoutApi::class)
    val buttons: (@Composable () -> Unit)? = if (!waiting && h.state !is ConnectionState.Unauthorized) null else ({
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (h.state is ConnectionState.Unauthorized) GlassWords("Pair again", onPairAgain)
            else {
                onWake?.let { GlassWords("Wake", it) }
                GlassWords("Try now", onRetry)
            }
        }
    })
    LineOrUnder(
        mark = {
            if (h.state is ConnectionState.Searching && !waiting) Spinner(c.muted)
            // Body size and the words' own colour: what the iPhone's glass makes of its caution.
            else Symbol(if (h.notLetIn) TrekSymbol.alert else R.drawable.ic_wifi_exclamationmark, 18.5f, c.text)
        },
        words = {
            Column(verticalArrangement = Arrangement.spacedBy(1.dp)) {
                Text(h.name, style = TrekType.inter(15f, FontWeight.SemiBold), color = c.text)
                Text(h.stateWords(), style = TrekType.caption, color = c.muted)
            }
        },
        rest = buttons,
        Modifier.glass(RoundedCornerShape(Trek.corner(16f))).then(if (waiting) Modifier.clickable(onClick = onRetry) else Modifier)
            .padding(12.dp).testTag("connection-${h.hostId}"),
        beside = !both && LocalDensity.current.fontScale < LARGE_TEXT, under = 10.dp,
    )
}

/** A small glass button of words, for a card. */
@Composable
private fun GlassWords(text: String, onClick: () -> Unit) {
    Box(
        Modifier.glass(CircleShape, onCard = true).clickable(role = Role.Button, onClick = onClick).padding(horizontal = 12.dp, vertical = 7.dp),
    ) { Text(text, style = TrekType.inter(15f, FontWeight.SemiBold), color = Trek.colors.text, maxLines = 1, softWrap = false) }
}

/**
 * The computer answered with a certificate other than the pinned one. Nothing reconnects until the
 * user pairs again: that's the only way a new certificate becomes trusted.
 */
@Composable
internal fun IdentityChangedCard(name: String, state: ConnectionState.IdentityChanged, onPairAgain: () -> Unit) {
    val c = Trek.colors
    val shape = RoundedCornerShape(Trek.corner(20f))
    Column(
        Modifier.fillMaxWidth().clip(shape).background(c.failed.copy(alpha = 0.08f)).border(1.dp, c.failed.copy(alpha = 0.4f), shape).padding(16.dp)
            .testTag("identity-changed"),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            Symbol(R.drawable.ic_exclamationmark_shield_fill, 20.5f, c.failed)
            Text("This computer's identity changed", style = TrekType.headline, color = c.text)
        }
        Text(
            "$name answered with a different certificate than the one this phone paired with. Trek may have been reinstalled on it, or something else on the network is posing as it. Trek won't connect until you pair again.",
            style = TrekType.subheadline, color = c.text.copy(alpha = 0.85f),
        )
        @OptIn(ExperimentalLayoutApi::class)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            for ((label, print, ink) in listOf(Triple("Paired", state.paired, c.text), Triple("Now", state.presented, c.failed))) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(label, style = TrekType.footnote, color = c.muted)
                    Text(print, style = TrekType.mono(13f), color = ink)
                }
            }
        }
        InkButton("Pair again", onPairAgain, Modifier.fillMaxWidth().padding(top = 2.dp))
    }
}

/** The list's menu: how it's grouped, which computer and project it shows, Mark all read, New thread. */
@Composable
private fun ListMenu(
    ui: UiState, grouping: ThreadGrouping, machine: String?, project: String?, filtering: Boolean,
    onGrouping: (ThreadGrouping) -> Unit, onMachine: (String?) -> Unit, onProject: (String?) -> Unit,
    onAllRead: () -> Unit, onNewThread: () -> Unit,
) {
    val c = Trek.colors
    var open by remember { mutableStateOf(false) }
    fun pick(run: () -> Unit) {
        open = false
        run()
    }
    Box {
        GlassCircle(
            if (filtering) R.drawable.ic_line_3_horizontal_decrease else R.drawable.ic_ellipsis,
            if (filtering) "Group and filter, filtered" else "Group and filter", { open = true }, Modifier.testTag("list-menu"),
        )
        TrekMenu(open, { open = false }) {
            for (g in ThreadGrouping.entries) {
                CheckRow(g.label, g == grouping, if (g == ThreadGrouping.PROJECT) TrekSymbol.folder else R.drawable.ic_circle_grid_2x1) { pick { onGrouping(g) } }
            }
            MenuDivider()
            if (ui.hosts.size > 1) {
                CheckRow("All machines", machine == null) { pick { onMachine(null) } }
                for (h in ui.hosts) CheckRow(h.name, machine == h.hostId) { pick { onMachine(h.hostId) } }
                MenuDivider()
            }
            CheckRow("All projects", project == null) { pick { onProject(null) } }
            for (h in ui.hosts) for (p in ui.projects[h.hostId].orEmpty()) {
                val id = "${h.hostId}:${p.id}"
                CheckRow(if (ui.hosts.size > 1) "${p.name} · ${h.name}" else p.name, project == id) { pick { onProject(id) } }
            }
            MenuDivider()
            CheckRow("Mark all read", null, TrekSymbol.done) { pick(onAllRead) }
            CheckRow("New thread", null, TrekSymbol.newThread) { pick(onNewThread) }
        }
    }
}
