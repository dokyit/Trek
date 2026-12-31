package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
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
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.MachineKind
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.SearchHit
import dev.trek.mobile.proto.SearchReply
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.sectionName
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay

/** What a search shows: the computer's finds first, then the list's own matches it didn't send. */
object SearchMerge {
    /** Threads whose title, project, agent or branch holds the words, newest first. */
    fun local(threads: List<HostThread>, query: String): List<HostThread> {
        val q = query.trim().lowercase()
        return threads.filter { r ->
            val t = r.thread
            q.isEmpty() || listOfNotNull(t.title, t.project?.name, t.agent.name, t.branch)
                .any { it.lowercase().contains(q) }
        }.sortedByDescending { it.thread.updated_at }
    }

    /**
     * The computer's results while they still fit what's typed (one a prefix of the other), then
     * the local matches not among them.
     */
    fun merge(hostId: String?, found: SearchReply?, typed: String, local: List<HostThread>): List<Pair<HostThread, SearchHit?>> {
        val fits = found != null && hostId != null && found.query.isNotEmpty() &&
            (typed.trim().startsWith(found.query.trim(), true) || found.query.trim().startsWith(typed.trim(), true))
        val remote = if (fits) found!!.results.map { HostThread(hostId!!, it.thread) to it } else emptyList()
        val seen = remote.map { it.first.key }.toSet()
        return remote + local.filter { it.key !in seen }.map { it to null }
    }

    /** The snippet with its matched words in bold. Ranges count characters (code points). */
    fun snippet(text: String, ranges: List<List<Int>>, strong: SpanStyle): AnnotatedString = buildAnnotatedString {
        val points = text.codePoints().toArray()
        var at = 0
        for (r in ranges.mapNotNull { if (it.size == 2 && it[0] < it[1]) it[0] to it[1] else null }.sortedBy { it.first }) {
            val s = r.first.coerceIn(at, points.size)
            val e = r.second.coerceIn(s, points.size)
            append(String(points, at, s - at))
            withStyle(strong) { append(String(points, s, e - s)) }
            at = e
        }
        append(String(points, at, points.size - at))
    }
}

/** The search field's height, and the room under it before the rows. */
internal val FieldHeight = 44.dp
internal val FieldRoom = 10.dp

/**
 * Search, as on the iPhone: the threads on the phone filter as you type; where the picked machine
 * searches, what it finds follows once the typing pauses: titles, then messages with the words that
 * matched, every thread it has, settled long ago or a sub-agent's. The field stays under the bar.
 */
@Composable
fun SearchScreen(model: AppModel, onOpen: (String) -> Unit) {
    val c = Trek.colors
    val density = LocalDensity.current
    val ui by model.ui.collectAsStateWithLifecycle()
    var typed by rememberSaveable { mutableStateOf("") }
    val host = ui.selected
    val asks = host != null && "search" in host.features
    // The machine's answer, with the machine it's from: it stays while it still fits what's typed, and while a thread is open over it.
    val found by model.searched.collectAsStateWithLifecycle()
    var asking by remember { mutableStateOf(false) }
    val q = typed.trim()
    LaunchedEffect(q, host?.hostId, asks) {
        asking = false
        if (host == null || !asks || q.length < 2) {
            if (q.isEmpty()) model.searched.value = null
            return@LaunchedEffect
        }
        if (found?.let { it.first == host.hostId && it.second.query == q } == true) return@LaunchedEffect
        delay(300)
        asking = true
        try {
            model.searched.value = host.hostId to model.ask(host.hostId, ClientMessage.Search(q)).read<SearchReply>().copy(query = q)
        } catch (_: RequestFailed) {
            // What the phone matched stays.
        }
        asking = false
    }
    val local = remember(ui.threads, q) { SearchMerge.local(ui.threads.filter { it.thread.parent_id == null }, q) }
    val rows = remember(local, found, q, asks) { SearchMerge.merge(host?.hostId, found?.takeIf { asks && q.isNotEmpty() && it.first == host?.hostId }?.second, q, local) }
    val listed = remember(ui.threads) { ui.threads.associateBy { it.key } }
    val machines = if (ui.hosts.size > 1) ui.hosts.associate { it.hostId to it.name } else emptyMap()
    val list = rememberLazyListState()
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding() + BarHeight
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val pad = if (Trek.compact) 7.dp else 9.dp
    // The title scrolls away under the bar, and the field stops there.
    val gone by remember { derivedStateOf { list.firstVisibleItemIndex > 0 } }
    val under by remember { derivedStateOf { list.canScrollBackward } }
    Box(Modifier.fillMaxSize().background(c.window)) {
        KeptColumn(
            Modifier.fillMaxSize().testTag("search-list"), list,
            contentPadding = aboveBars(top + 4.dp, bottom + 42.dp),
        ) {
            item(key = "title") { LargeTitle("Search") }
            item(key = "field") { Spacer(Modifier.height(FieldHeight + FieldRoom)) }
            if (asking && host != null) item(key = "asking") {
                Row(
                    Modifier.padding(horizontal = 20.dp, vertical = 11.dp), verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Spinner(c.muted)
                    Text("Searching messages on ${host.name}…", style = TrekType.footnote, color = c.muted)
                }
            }
            items(rows, key = { it.first.key }) { (result, hit) ->
                // The list's own row where it has one: it's newer than the answer.
                val row = listed[result.key] ?: result
                val says = hit?.snippet != null || row.thread.parent_id != null
                val from = ui.hosts.firstOrNull { it.hostId == row.hostId }
                Column(
                    Modifier.fillMaxWidth().clickable(role = Role.Button) {
                        model.keepRow(row.hostId, row.thread)
                        onOpen(row.key)
                    }.heightIn(min = if (says) 0.dp else 53.dp),
                    verticalArrangement = Arrangement.Center,
                ) {
                    ThreadRow(
                        row, machine = machines[row.hostId], kind = from?.kind ?: MachineKind.UNKNOWN,
                        insets = PaddingValues(start = 20.dp, end = 18.dp, top = pad, bottom = if (says) 0.dp else pad),
                    )
                    if (says) HitLine(row, hit, ui.threads, Modifier.padding(start = 20.dp + TitleInset, end = 18.dp, top = 5.dp, bottom = pad))
                }
            }
        }
        if (rows.isEmpty() && !asking) NoResults(q, Modifier.align(Alignment.Center))
        TopGround(
            under = under, title = "Search", showTitle = gone, below = if (under) FieldHeight + FieldRoom else 0.dp, titleColor = c.label,
            trailing = { MachinePicker(ui, model::pickMachine) },
        )
        SearchField(
            typed, { typed = it }, if (asks) "Threads and messages" else "Threads, projects, agents, branches",
            Modifier.offset {
                val room = with(density) { top.roundToPx() }
                val at = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == "field" }?.let { it.offset - list.layoutInfo.viewportStartOffset }
                IntOffset(0, maxOf(room, at ?: room))
            },
        )
    }
}

/** The search field: a grey capsule, with a way to empty it once something is typed. */
@Composable
internal fun SearchField(typed: String, onTyped: (String) -> Unit, prompt: String, modifier: Modifier = Modifier, tag: String = "search-field") {
    val c = Trek.colors
    val focus = LocalFocusManager.current
    Row(
        modifier.padding(horizontal = 16.dp).fillMaxWidth().height(FieldHeight).clip(CircleShape)
            .background(Color(0xFF767680).copy(alpha = if (c.dark) 0.24f else 0.12f)).padding(start = 13.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Symbol(R.drawable.ic_magnifyingglass, 16f, c.label)
        Box(Modifier.weight(1f)) {
            if (typed.isEmpty()) Text(prompt, style = TrekType.body, color = c.sectionName, maxLines = 1, overflow = TextOverflow.Ellipsis)
            BasicTextField(
                typed, onTyped, singleLine = true, textStyle = TrekType.body.copy(color = c.label), cursorBrush = SolidColor(c.accent),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search), keyboardActions = KeyboardActions(onSearch = { focus.clearFocus() }),
                modifier = Modifier.fillMaxWidth().semantics { contentDescription = prompt }.testTag(tag),
            )
        }
        if (typed.isNotEmpty()) Box(
            Modifier.size(44.dp).clickable(remember { MutableInteractionSource() }, null, role = Role.Button) { onTyped("") }.testTag("search-clear"),
            contentAlignment = Alignment.Center,
        ) { Symbol(R.drawable.ic_xmark_circle_fill, 15f, c.label, label = "Clear text") }
    }
}

/** Nothing matches, in the iPhone's own words for it. */
@Composable
internal fun NoResults(query: String, modifier: Modifier = Modifier) {
    val c = Trek.colors
    Column(modifier.fillMaxWidth().padding(horizontal = 24.dp).testTag("no-results"), horizontalAlignment = Alignment.CenterHorizontally) {
        Symbol(R.drawable.ic_magnifyingglass, 38f, c.sectionName)
        Text(
            if (query.isEmpty()) "No Results" else "No Results for “$query”", style = EmptyTitle, color = c.label,
            textAlign = TextAlign.Center, modifier = Modifier.padding(top = 19.dp),
        )
        Text("Check the spelling or try a new search.", style = EmptyWords, color = c.sectionName, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 3.dp))
    }
}

/** Under a result: whose sub-agent it is, and the message that matched, its words in bold. */
@Composable
private fun HitLine(row: HostThread, hit: SearchHit?, all: List<HostThread>, modifier: Modifier = Modifier) {
    val c = Trek.colors
    val parent = row.thread.parent_id
    Column(modifier, verticalArrangement = Arrangement.spacedBy(2.dp)) {
        if (parent != null) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
            Symbol(TrekSymbol.subAgents, 12f, c.muted)
            val of = all.firstOrNull { it.hostId == row.hostId && it.thread.id == parent }?.thread?.title
            Text(if (of != null) "Sub-agent of $of" else "Sub-agent", style = TrekType.caption, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        hit?.snippet?.let {
            Text(
                SearchMerge.snippet(it, hit.ranges, SpanStyle(color = c.text, fontWeight = FontWeight.Bold)),
                style = TrekType.footnote.copy(lineHeight = TrekType.fit(16f)), color = c.muted, maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
