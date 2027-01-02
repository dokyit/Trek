package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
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
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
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
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.ArtSurface
import dev.trek.mobile.model.Clock
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.offersWake
import dev.trek.mobile.model.waitingWords
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.ProjectRef
import dev.trek.mobile.proto.Pull
import dev.trek.mobile.proto.PullState
import dev.trek.mobile.ui.form.SmallSpinner
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.form.sectionName
import dev.trek.mobile.ui.integrations.GlassWord
import dev.trek.mobile.ui.integrations.WhileShown
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay

// The pull requests of a computer's projects that need the user (feature `pull_requests`): ready to
// merge, failing, sent back or waiting for their review, and nothing else. A row opens its thread,
// where its card is, or its page on GitHub where no thread here is about it. The computer reads
// them and says what changes while this is open (`PullsFeed`). The iPhone's PullRequestsView.

/** From this text size a row's words run on. */
private const val LARGE_TEXT = 1.6f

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
            Quiet(
                when {
                    host == null -> "Pair with your computer in Settings to see them."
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
        (ui.unlisted.values + ui.threads).filter { it.hostId == host.hostId }.mapTo(HashSet()) { it.thread.id }
    }
    // Open only while it's on screen and the computer is there: coming back to the app, or the
    // connection to the computer, asks again.
    WhileShown(host.hostId, host.connected) { if (host.connected) feed.run() }

    val pulls = held.shown
    val computer = ui.nameAmong(host)
    fun name(project: String) = projects.firstOrNull { it.id == project }?.name
    val problems = held.problems(computer, { Clock.day(it) }, ::name)
    val blocked = pulls.isEmpty() && held.blocked
    // The last ask had no answer, and the list is the one from before it.
    val missed = held.failed?.takeIf { host.connected && !held.waits }

    val scroll = rememberLazyListState()
    // At the top it stays there: a line from the computer, or the first row's heading, comes in above
    // what was the first, which the list would hold on to.
    val first = listOf(host.connected, missed, held.list?.status?.problems, pulls.isNotEmpty())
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

    /** Its thread is one of this phone's. */
    fun here(p: Pull) = p.thread_id != null && p.thread_id in threads
    fun open(p: Pull) {
        if (here(p)) nav.openThread("${host.hostId}:${p.thread_id}")
        else p.page?.let { runCatching { browser.openUri(it) } }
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
                items(listOfNotNull(missed) + if (blocked) emptyList() else problems) {
                    Text(it, style = TrekType.subheadline, color = c.muted, modifier = Modifier.padding(vertical = 6.dp))
                }
                if (pulls.isEmpty() && !host.connected) {
                    // The banner says it: what there is now isn't known.
                } else if (held.waits) {
                    item("asking") { Asked(held.failed) { feed.load() } }
                } else if (pulls.isEmpty()) {
                    item("none") {
                        Quiet(
                            when {
                                blocked -> problems.joinToString("\n")
                                // (Of a project with very many, only the newest are read.)
                                (held.list?.status?.left_out ?: 0) > 0 -> "Nothing needs you in the newest pull requests"
                                else -> "Nothing needs you"
                            },
                            Modifier.padding(top = 120.dp),
                        )
                    }
                } else {
                    item("needs") { Head("Needs you", pulls.size) }
                    itemsIndexed(pulls, key = { _, p -> p.key }) { i, p ->
                        PullRow(p, name(p.project_id), here(p), last = i == pulls.lastIndex) { open(p) }
                    }
                }
            }
        }
        val from = held.from(host.connected, System.currentTimeMillis())
        TopGround(
            under = under, title = null, showTitle = false, art = ArtSurface.PANE, middleTitle = "Pull requests",
            middleSubtitle = listOfNotNull(computer, from?.let { "From ${Clock.day(it)}" }).joinToString(" · ").ifEmpty { null },
            leading = { GlassCircle(R.drawable.ic_chevron_left, "Back", nav::pop) },
            trailing = {
                if (held.projects.size > 1) ProjectFilter(projects.filter { it.id in held.projects }.map { it.ref }.sortedBy { it.name.lowercase() }, held.picked, feed::pick)
            },
        )
    }
}

/** Which project's. */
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

/** The page with nothing to list: one line says why. */
@Composable
private fun Quiet(line: String, modifier: Modifier = Modifier) {
    val c = Trek.colors
    Column(
        modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 30.dp).testTag("pulls-none"),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        Symbol(TrekSymbol.pullRequest, 38f, c.sectionName)
        Text(line, style = EmptyWords, color = c.sectionName, textAlign = TextAlign.Center, modifier = Modifier.widthIn(max = EmptyWidth))
    }
}

@Composable
private fun Head(text: String, count: Int) = Row(
    Modifier.padding(top = 8.dp, bottom = 2.dp).semantics(mergeDescendants = true) { heading() },
    horizontalArrangement = Arrangement.spacedBy(8.dp),
) {
    Text(text, style = TrekType.inter(20f, FontWeight.SemiBold), color = Trek.colors.text)
    Text("$count", style = TrekType.inter(20f).copy(fontFeatureSettings = TrekType.tabular), color = Trek.colors.muted)
}

/** A pull request: its title, then what it waits for and its project. [here]: its thread is one of this phone's. */
@Composable
private fun PullRow(pull: Pull, project: String?, here: Boolean, last: Boolean, onOpen: () -> Unit) {
    val c = Trek.colors
    val large = TrekType.scale >= LARGE_TEXT
    val hair = c.text.copy(alpha = 0.08f)
    Column(
        Modifier.fillMaxWidth().clickable(onClick = onOpen).testTag("pull-${pull.key}")
            .clearAndSetSemantics {
                contentDescription = listOfNotNull(pull.title, pull.words, project).joinToString(", ")
                role = Role.Button
                onClick(if (here) "Opens its thread" else "Opens it on GitHub") { onOpen(); true }
            }
            .drawBehind {
                val thin = 0.75.dp.toPx()
                if (!last) drawRect(hair, Offset(0f, size.height - thin), Size(size.width, thin))
            }
            .padding(vertical = 13.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text(pull.title, style = TrekType.body, color = c.text, maxLines = if (large) 5 else 1, overflow = TextOverflow.Ellipsis)
        Text(
            buildAnnotatedString {
                withStyle(SpanStyle(color = if (pull.state == PullState.FAILING) c.failed else c.emberInk, fontWeight = FontWeight.Medium)) { append(pull.words) }
                if (project != null) append(" · $project")
            },
            style = TrekType.subheadline, color = c.muted, maxLines = if (large) 3 else 1, overflow = TextOverflow.Ellipsis,
        )
    }
}
