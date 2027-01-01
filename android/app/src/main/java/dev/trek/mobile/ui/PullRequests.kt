package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.PullToRefreshDefaults
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.ArtSurface
import dev.trek.mobile.model.Clock
import dev.trek.mobile.model.HeldPulls
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.offersWake
import dev.trek.mobile.model.waitingWords
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.ProjectRef
import dev.trek.mobile.proto.Pull
import dev.trek.mobile.proto.PullPlace
import dev.trek.mobile.proto.PullSection
import dev.trek.mobile.proto.PullState
import dev.trek.mobile.proto.PullTone
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.failingNames
import dev.trek.mobile.proto.passedWords
import dev.trek.mobile.proto.reviewWords
import dev.trek.mobile.proto.tone
import dev.trek.mobile.proto.words
import dev.trek.mobile.ui.cards.CardHue
import dev.trek.mobile.ui.form.SmallSpinner
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.sectionName
import dev.trek.mobile.ui.integrations.GlassWord
import dev.trek.mobile.ui.integrations.WhileShown
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay

// The pull requests of a computer's projects (feature `pull_requests`), to look at and to open:
// what needs the user, the open ones, and the closed ones folded at the foot. A row opens its
// thread, where its card is, or its page on GitHub where no thread here is about it. The computer
// reads them and says what changes while this is open (`PullsFeed`). The iPhone's PullRequestsView.

/** From this text size a row's parts go under each other, and its words run on. */
private const val LARGE_TEXT = 1.6f

/** The column a row's mark stands in, and the room after it. */
private val MarkWidth = 20.dp
private val MarkGap = 10.dp
private val RowPad = 12.dp

/** This computer's pull requests can be looked at. */
val HostUi.listsPulls: Boolean get() = Feature.PULL_REQUESTS in features

/** The page, about the computer Basecamp shows. */
@Composable
fun PullRequestsPlace(model: AppModel, nav: Nav) {
    val ui by model.ui.collectAsStateWithLifecycle()
    val host = ui.computer
    if (host?.listsPulls == true) return CompositionLocalProvider(LocalIconHost provides host.hostId) { PullRequestsScreen(model, nav, host) }
    // The computer doesn't list them: it went, or runs an older Trek.
    PushedScreen("Pull requests", onBack = nav::pop) {
        item {
            Nothing(
                "No pull requests to show",
                when {
                    host == null -> "They come from Trek on your computer: pair with it in Settings."
                    !host.connected -> host.waitingWords
                    else -> "Update Trek on ${host.name} to see them here."
                },
            )
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PullRequestsScreen(model: AppModel, nav: Nav, host: HostUi) {
    val c = Trek.colors
    val ui by model.ui.collectAsStateWithLifecycle()
    val feed = remember(host.hostId) { model.pulls(host.hostId) }
    val held by feed.held.collectAsStateWithLifecycle()
    val browser = LocalUriHandler.current
    val projects = ui.projects[host.hostId].orEmpty()
    val threads = remember(ui.threads, ui.unlisted, host.hostId) {
        (ui.unlisted.values + ui.threads).filter { it.hostId == host.hostId }.associate { it.thread.id to it.thread }
    }
    // Closed is unfolded.
    var unfolded by rememberSaveable { mutableStateOf(false) }

    // Open only while it's on screen and the computer is there: coming back to the app, or the
    // connection to the computer, asks again.
    WhileShown(host.hostId, host.connected) { if (host.connected) feed.run() }

    val pulls = held.list?.pulls.orEmpty()
    // The project picked in the menu, while the computer still shows it.
    val project = held.project?.takeIf { id -> projects.any { it.id == id } }
    fun rows(section: PullSection) = PullPlace.of(pulls, section, project)
    val needs = remember(pulls, project) { rows(PullSection.NEEDS_YOU) }
    val others = remember(pulls, project) { rows(PullSection.OPEN) }
    val closed = remember(pulls, project) { rows(PullSection.CLOSED) }
    val leftOut = held.list?.status?.left_out ?: 0

    val scroll = rememberLazyListState()
    // At the top it stays there: a line from the computer, or the first that needs the user, comes in
    // above what was the first row, which the list would hold on to.
    val first = Triple(host.connected, held.list?.status?.problems, needs.isNotEmpty())
    remember(first) {
        Snapshot.withoutReadObservation {
            if (scroll.firstVisibleItemIndex == 0 && scroll.firstVisibleItemScrollOffset == 0 && !scroll.isScrollInProgress) scroll.requestScrollToItem(0)
        }
        first
    }
    val under by remember { derivedStateOf { scroll.firstVisibleItemIndex > 0 || scroll.firstVisibleItemScrollOffset > 0 } }
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    // Until the computer has looked, or for as long as a hand would wait.
    var pulled by rememberPulled(held.reading)
    LaunchedEffect(pulled) { if (pulled) { delay(10_000); pulled = false } }
    val pull = rememberPullToRefreshState()

    fun open(p: Pull) {
        if (p.thread_id != null && p.thread_id in threads) nav.openThread("${host.hostId}:${p.thread_id}")
        else p.page?.let { runCatching { browser.openUri(it) } }
    }
    // The list stays as it is for minutes on end: its ages go on.
    val minute by produceState(0) { while (true) { delay(60_000 - System.currentTimeMillis() % 60_000); value++ } }
    val now = remember(minute, held.list) { System.currentTimeMillis() }
    fun LazyListScope.list(places: List<PullPlace>) = items(places, key = { it.pull.key }) { place ->
        PullRow(
            place, projects.firstOrNull { it.id == place.pull.project_id }?.ref, place.pull.thread_id?.let(threads::get),
            now, still = !host.connected, onOpen = { open(place.pull) },
        )
    }

    Box(Modifier.fillMaxSize().background(c.window)) {
        ArtBackdrop(ArtSurface.PANE, 300.dp)
        PullToRefreshBox(
            isRefreshing = pulled,
            onRefresh = { if (host.connected) { pulled = true; feed.load(again = true) } },
            state = pull,
            indicator = {
                PullToRefreshDefaults.Indicator(
                    pull, pulled, Modifier.align(Alignment.TopCenter).statusBarsPadding(), containerColor = c.raised, color = c.text,
                )
            },
            modifier = Modifier.fillMaxSize(),
        ) {
            LazyColumn(
                Modifier.fillMaxSize().testTag("pull-requests"), scroll,
                contentPadding = aboveBars(top + BarHeight + (if (TrekType.scale >= LARGE_TEXT) 22.dp else 4.dp), bottom + BottomFadeLift + BottomFadeHeight, 16.dp, 16.dp),
            ) {
                if (!host.connected) item("away") {
                    Box(Modifier.padding(top = 4.dp, bottom = 8.dp)) {
                        ConnectionBanner(
                            host, onRetry = { model.tryNow(host.hostId) }, onPairAgain = { nav.push(Screen.ScanAgain(host.name)) },
                            onWake = { model.wake(host.hostId) }.takeIf { ui.offersWake(host) },
                        )
                    }
                }
                items(held.problems(host.name, { Clock.day(it) }) { id -> projects.firstOrNull { it.id == id }?.name }) {
                    Text(it, style = TrekType.subheadline, color = c.muted, modifier = Modifier.padding(vertical = 6.dp))
                }
                if (held.waits) {
                    // (Away, the banner says it: there is nothing to ask.)
                    if (host.connected) item("asking") { Asked(held.failed) { feed.load() } }
                } else if (needs.isEmpty() && others.isEmpty()) {
                    item("none") { NoneOpen(held, host.name, unsure = project != null && leftOut > 0, alone = closed.isEmpty()) }
                }
                if (needs.isNotEmpty()) {
                    item("needs") { Head("Needs you", needs.count { it.pull.needs_you }, 8.dp) }
                    list(needs)
                }
                if (others.isNotEmpty()) {
                    item("open") { Head("Open", others.size, if (needs.isEmpty()) 8.dp else 26.dp) }
                    list(others)
                }
                if (leftOut > 0) item("more") {
                    Text(
                        "And $leftOut more open on GitHub" + if (project == null) "" else ", in all projects", style = TrekType.subheadline, color = c.muted,
                        modifier = Modifier.padding(start = MarkWidth + MarkGap, top = 12.dp),
                    )
                }
                if (closed.isNotEmpty()) {
                    item("closed") { Fold(closed.size, unfolded) { unfolded = !unfolded } }
                    if (unfolded) list(closed)
                }
            }
        }
        val from = held.from(host.connected, System.currentTimeMillis())
        val open = needs.size + others.size + if (project == null) leftOut else 0
        TopGround(
            under = under, title = null, showTitle = false, art = ArtSurface.PANE, middleTitle = "Pull requests",
            middleSubtitle = when {
                from != null -> "${host.name} · from ${Clock.day(from)}"
                open == 0 -> host.name
                else -> "$open open · ${host.name}"
            },
            leading = { GlassCircle(R.drawable.ic_chevron_left, "Back", nav::pop) },
            trailing = {
                val here = pulls.mapTo(HashSet()) { it.project_id }
                ProjectFilter(projects.filter { it.id in here || it.id == project }.map { it.ref }.sortedBy { it.name.lowercase() }, project, feed::pick)
            },
        )
    }
}

/** Which project's: those that have one here, and the picked one. */
@Composable
private fun ProjectFilter(projects: List<ProjectRef>, picked: String?, onPick: (String?) -> Unit) {
    var open by remember { mutableStateOf(false) }
    val name = projects.firstOrNull { it.id == picked }?.name ?: "All projects"
    Box {
        Box(
            Modifier.size(44.dp).clickable(role = Role.Button) { open = true }
                .semantics { contentDescription = "Project"; stateDescription = name }.testTag("pulls-project"),
            contentAlignment = Alignment.Center,
        ) {
            Symbol(if (picked == null) R.drawable.ic_line_3_horizontal_decrease else R.drawable.ic_line_3_horizontal_decrease_circle_fill, 19f, Trek.colors.text)
        }
        TrekMenu(open, { open = false }) {
            CheckRow("All projects", picked == null) { open = false; onPick(null) }
            for (p in projects) CheckRow(p.name, p.id == picked) { open = false; onPick(p.id) }
        }
    }
}

/** In place of the list while it's read for the first time, or why it couldn't be. */
@Composable
private fun Asked(failed: String?, retry: () -> Unit) {
    val c = Trek.colors
    Row(
        Modifier.fillMaxWidth().padding(top = 90.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
    ) {
        if (failed != null) {
            Symbol(R.drawable.ic_wifi_exclamationmark, 15f, c.caution)
            Text(failed, style = TrekType.subheadline, color = c.muted, modifier = Modifier.weight(1f))
            GlassWord("Try again", retry, Modifier.testTag("try-again"), style = TrekType.inter(15f, FontWeight.SemiBold))
        } else {
            Spinner(SmallSpinner)
            Text("Reading pull requests…", style = TrekType.subheadline, color = c.muted)
        }
    }
}

/**
 * Nothing is open, or why nothing can be shown. Never "none" on a guess. [unsure]: some of the
 * picked project's may be among those left out.
 */
@Composable
private fun NoneOpen(held: HeldPulls, host: String, unsure: Boolean, alone: Boolean) {
    val status = held.list?.status
    val none = "No pull requests to show"
    val (title, text) = when {
        held.closedDoor == "signed_out" -> none to "The GitHub CLI isn't signed in on $host. Run gh auth login in a terminal there."
        held.closedDoor == "no_gh" -> none to "Trek reads them with the GitHub CLI, which isn't on $host. Get it at cli.github.com."
        status?.no_projects == true -> none to "Trek found no project on $host that is on GitHub."
        // What couldn't be read is said over it.
        status?.read_at == null || unsure -> none to null
        else -> "No open pull requests" to "One shows here as soon as it's opened, by an agent or by hand."
    }
    Nothing(title, text, Modifier.padding(top = if (alone) 120.dp else 80.dp, bottom = if (alone) 0.dp else 40.dp))
}

@Composable
private fun Nothing(title: String, text: String?, modifier: Modifier = Modifier) {
    val c = Trek.colors
    Column(
        modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 30.dp).testTag("pulls-none"),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        Symbol(TrekSymbol.pullRequest, 38f, c.sectionName, Modifier.padding(bottom = 18.dp))
        Text(title, style = EmptyTitle, color = c.label, textAlign = TextAlign.Center)
        if (text != null) Text(text, style = EmptyWords, color = c.sectionName, textAlign = TextAlign.Center, modifier = Modifier.widthIn(max = EmptyWidth))
    }
}

@Composable
private fun Head(text: String, count: Int, above: Dp, modifier: Modifier = Modifier) = Row(
    modifier.padding(top = above, bottom = 2.dp).semantics(mergeDescendants = true) { heading() },
    horizontalArrangement = Arrangement.spacedBy(8.dp),
) { HeadWords(text, count) }

@Composable
private fun HeadWords(text: String, count: Int) {
    Text(text, style = TrekType.inter(20f, FontWeight.SemiBold), color = Trek.colors.text)
    if (count > 0) Text("$count", style = TrekType.inter(20f).copy(fontFeatureSettings = TrekType.tabular), color = Trek.colors.muted)
}

@Composable
private fun Fold(count: Int, open: Boolean, onToggle: () -> Unit) = Row(
    Modifier.padding(top = 18.dp).fillMaxWidth().heightIn(min = 44.dp).clickable(onClick = onToggle).testTag("pulls-closed")
        .clearAndSetSemantics {
            contentDescription = "Closed, $count"
            stateDescription = if (open) "Expanded" else "Collapsed"
            heading()
            role = Role.Button
            onClick { onToggle(); true }
        },
    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
) {
    HeadWords("Closed", count)
    Symbol(if (open) R.drawable.ic_chevron_up else R.drawable.ic_chevron_down, 11f, Trek.colors.muted)
}

/**
 * One pull request: its mark, its title and how long ago, how it stands, and where it's from.
 * [still]: the computer is away, so nothing is known to move.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PullRow(place: PullPlace, project: ProjectRef?, thread: ThreadSummary?, now: Long, still: Boolean, onOpen: () -> Unit) {
    val c = Trek.colors
    val pull = place.pull
    val large = TrekType.scale >= LARGE_TEXT
    val ago = Clock.short(pull.at, now)
    val spoken = place.spoken(project?.name, thread?.title, if (ago == "now") "just now" else "$ago ago")
    val ink = when (pull.tone) {
        PullTone.NEEDS_YOU -> c.emberInk
        PullTone.FAILED -> c.failed
        PullTone.WORKING -> if (still) c.muted else c.working
        PullTone.MERGED -> CardHue.PURPLE.text()
        PullTone.PLAIN -> c.text
        PullTone.QUIET -> c.muted
    }
    val small = TrekType.subheadline
    // The first line's height: the mark stands in its middle.
    val first = 22.dp * TrekType.scale
    val trail = c.text.copy(alpha = 0.22f)
    val hair = c.text.copy(alpha = 0.08f)
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onOpen).testTag("pull-${pull.number}")
            .clearAndSetSemantics {
                contentDescription = spoken
                role = Role.Button
                onClick(if (thread == null) "Opens it on GitHub" else "Opens its thread") { onOpen(); true }
            }
            .drawBehind {
                // The line of a stack, through the marks: it stops short of each.
                val x = MarkWidth.toPx() / 2
                val mid = (RowPad + first / 2).toPx()
                val gap = 8.dp.toPx()
                val w = 1.5.dp.toPx()
                if (place.n > 1) drawRect(trail, Offset(x - w / 2, 0f), Size(w, mid - gap))
                if (place.n < place.of) drawRect(trail, Offset(x - w / 2, mid + gap), Size(w, size.height - mid - gap))
                val start = (MarkWidth + MarkGap).toPx()
                val thin = 0.75.dp.toPx()
                if (!place.last) drawRect(hair, Offset(start, size.height - thin), Size(size.width - start, thin))
            }
            .padding(vertical = RowPad),
        horizontalArrangement = Arrangement.spacedBy(MarkGap),
    ) {
        Box(Modifier.width(MarkWidth).height(first), contentAlignment = Alignment.Center) { Mark(pull, still) }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            val title = @Composable { m: Modifier ->
                Text(pull.title, style = TrekType.body, color = c.text, maxLines = if (large) 5 else 2, overflow = TextOverflow.Ellipsis, modifier = m)
            }
            val time = @Composable { m: Modifier ->
                Text(ago, style = TrekType.footnote.copy(fontFeatureSettings = TrekType.tabular), color = c.muted, maxLines = 1, modifier = m)
            }
            if (large) {
                title(Modifier)
                time(Modifier)
            } else Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                title(Modifier.weight(1f))
                time(Modifier.padding(top = 3.dp))
            }
            val lines = if (large) 3 else 1
            // The names of failed checks give way at the line's end; the rest wraps.
            if (large || pull.failingNames == null) FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(2.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                Standing(pull, ink, lines)
            } else Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Standing(pull, ink, lines, Modifier.weight(1f, fill = false))
            }
            // Under the first of a stack the project is said already.
            if (large) FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(2.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                Origin(pull, project.takeIf { place.n == 1 }, thread, lines)
            } else Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Origin(pull, project.takeIf { place.n == 1 }, thread, lines, Modifier.weight(1f, fill = false))
            }
        }
    }
}

/** How it stands: the state, what fails, how many checks passed, and the review. */
@Composable
private fun Standing(pull: Pull, ink: Color, lines: Int, gives: Modifier = Modifier) {
    val c = Trek.colors
    val small = TrekType.subheadline
    Text(pull.words, style = TrekType.inter(15f, FontWeight.Medium), color = ink, maxLines = lines, overflow = TextOverflow.Ellipsis)
    pull.failingNames?.let {
        Text("·", style = small, color = c.muted)
        Text(it, style = small, color = c.muted, maxLines = lines, overflow = TextOverflow.Ellipsis, modifier = gives)
    }
    pull.passedWords?.let {
        Text("·", style = small, color = c.muted)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            Symbol(R.drawable.card_check, 12f, CardHue.GREEN.text())
            Text(it, style = small, color = c.muted)
        }
    }
    pull.reviewWords?.let {
        Text("·", style = small, color = c.muted)
        Text(it, style = small, color = c.muted, maxLines = 1)
    }
}

/** Its project and number, then the thread it's from, or who opened it and the way out. */
@Composable
private fun Origin(pull: Pull, project: ProjectRef?, thread: ThreadSummary?, lines: Int, gives: Modifier = Modifier) {
    val c = Trek.colors
    val small = TrekType.subheadline
    // The thread's name gives way first, then a project's beyond this.
    if (project != null) Row(Modifier.widthIn(max = if (lines > 1) Dp.Unspecified else 160.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        ProjectBadge(project, 14.dp)
        Text(project.name, style = small, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
    Text("#${pull.number}", style = small, color = c.muted, maxLines = 1)
    if (thread != null) {
        Text("·", style = small, color = c.muted)
        Row(gives, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            AgentLogo(thread.agent.key, 14.dp)
            Text(thread.title, style = small, color = c.muted, maxLines = lines, overflow = TextOverflow.Ellipsis)
        }
    } else {
        pull.author?.let {
            Text("·", style = small, color = c.muted)
            Text("by $it", style = small, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = gives)
        }
        Symbol(R.drawable.card_arrow_up_right, 12f, c.muted)
    }
}

@Composable
private fun Mark(pull: Pull, still: Boolean) {
    val c = Trek.colors
    val dot = @Composable { Dot(7.dp, c.muted.copy(alpha = 0.6f)) }
    when (pull.state) {
        PullState.READY, PullState.NEEDS_REVIEW, PullState.CHANGES_REQUESTED -> if (pull.needs_you) Dot(8.dp, c.ember) else dot()
        PullState.FAILING -> Box(Modifier.size(8.dp).border(2.dp, c.failed, CircleShape))
        PullState.RUNNING -> if (still) dot() else Breathing(c.working, Modifier.size(8.dp))
        PullState.CONFLICTS, PullState.BASE_MERGED -> Symbol(R.drawable.card_triangle_alert, 14f, c.text)
        PullState.MERGED -> Symbol(R.drawable.card_git_merge, 14f, CardHue.PURPLE.text())
        PullState.CLOSED -> Symbol(R.drawable.card_git_pull_request, 14f, c.muted)
        PullState.DRAFT -> Box(Modifier.size(7.dp).border(1.25.dp, c.muted.copy(alpha = 0.7f), CircleShape))
        PullState.WAITING, PullState.APPROVED, PullState.AFTER, PullState.CANCELLED, PullState.OPEN -> dot()
    }
}

@Composable
private fun Dot(size: Dp, color: Color) = Box(Modifier.size(size).clip(CircleShape).background(color))
