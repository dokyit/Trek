package dev.trek.mobile.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toSize
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.ArtSurface
import dev.trek.mobile.model.Clock
import dev.trek.mobile.model.HeldNotes
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.NoteSummary
import dev.trek.mobile.ui.form.destructive
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.launch

/**
 * The computer's notes, newest first: open one to read or write it, swipe to delete it (the
 * computer keeps it in the notes folder's Deleted), and a button for a new one.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalFoundationApi::class)
@Composable
fun NotesScreen(model: AppModel, onOpen: (hostId: String, noteId: String) -> Unit) {
    val c = Trek.colors
    val density = LocalDensity.current
    val ui by model.ui.collectAsStateWithLifecycle()
    val host = ui.selected
    val all by model.notes.held.collectAsStateWithLifecycle()
    val held = host?.let { all[it.hostId] } ?: HeldNotes()
    var query by rememberSaveable { mutableStateOf("") }
    val q = query.trim()
    val shown = remember(held.list, q) { held.list.filter { q.isEmpty() || it.title.contains(q, true) || it.preview.contains(q, true) } }
    val scope = rememberCoroutineScope()
    val toasts = remember { ToastState() }
    CollectToasts(model.notices, toasts)
    // As it comes up, and once the computer is back.
    LaunchedEffect(host?.hostId, host?.connected) { if (host?.connected == true) model.notes.load(host.hostId) }

    var making by remember { mutableStateOf(false) }
    fun newNote() {
        val h = host ?: return
        if (making) return
        making = true
        scope.launch {
            try {
                onOpen(h.hostId, model.notes.create(h.hostId).id)
            } catch (e: RequestFailed) {
                model.notice(e.message ?: "Couldn't start a note.")
            } finally {
                making = false
            }
        }
    }

    val list = rememberLazyListState()
    val swiped = remember { mutableStateOf<String?>(null) }
    var menu by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(list.isScrollInProgress) { if (list.isScrollInProgress) swiped.value = null }
    val under by remember { derivedStateOf { list.canScrollBackward } }
    val small by remember { derivedStateOf { list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > with(density) { 36.dp.toPx() } } }
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    var pulled by rememberPulled(held.loading)
    val pull = rememberPullToRefreshState()

    Box(Modifier.fillMaxSize().background(c.window)) {
        ArtBackdrop(ArtSurface.PANE, 300.dp)
        PullToRefreshBox(
            isRefreshing = pulled, onRefresh = { pulled = true; host?.let { model.notes.load(it.hostId) } }, state = pull,
            indicator = {
                PullToRefreshDefaults.Indicator(pull, pulled, Modifier.align(Alignment.TopCenter).padding(top = top), containerColor = c.raised, color = c.text)
            },
            modifier = Modifier.fillMaxSize(),
        ) {
            KeptColumn(
                Modifier.fillMaxSize().testTag("notes"), state = list,
                contentPadding = aboveBars(top + BarHeight + 4.dp, bottom + 42.dp),
            ) {
                item(key = "title") { LargeTitle("Notes") }
                item(key = "field") { SearchField(query, { query = it }, "Search notes", Modifier.padding(bottom = FieldRoom), tag = "note-search") }
                items(shown, key = { "note:" + it.id }) { n ->
                    val h = host?.hostId ?: return@items
                    val delete = SwipeAction("Delete", R.drawable.ic_trash_fill, c.destructive) { model.notes.delete(h, n.id) }
                    val place = remember { arrayOfNulls<LayoutCoordinates>(1) }
                    Box(Modifier.animateItem().onPlaced { place[0] = it }) {
                        SwipeRow(n.id, swiped, null, delete) {
                            NoteRow(
                                n,
                                Modifier.combinedClickable(onLongClickLabel = "Note actions", onLongClick = { menu = n.id }) {
                                    if (swiped.value != null) swiped.value = null else onOpen(h, n.id)
                                }.swipesByName(null, delete).testTag("note-${n.id}"),
                            )
                        }
                        LiftedMenu(
                            menu == n.id, { place[0]?.takeIf { it.isAttached }?.let { Rect(it.positionInWindow(), it.size.toSize()) } }, { menu = null },
                            row = { NoteRow(n) },
                        ) {
                            MenuCard { MenuRow("Delete", R.drawable.ic_trash, danger = true) { menu = null; model.notes.delete(h, n.id) } }
                        }
                    }
                }
            }
        }
        if (shown.isEmpty()) Box(
            // The room left between the search field and the tab bar.
            Modifier.fillMaxSize().padding(top = top + BarHeight + 100.dp, bottom = bottom + TabBarRoom + NewThreadRoom, start = 32.dp, end = 32.dp),
            contentAlignment = Alignment.Center,
        ) {
            when {
                q.isNotEmpty() -> NoResults(q)
                host == null -> Unit
                held.loaded -> Unavailable(TrekSymbol.notes, "No notes yet", "Jot something down here or in Notes on your computer.") {
                    SmallGlass("New note", R.drawable.ic_plus, Modifier.testTag("first-note"), ::newNote)
                }
                // Not the computer's word yet: still asking, or it can't be reached.
                held.failed || !host.connected -> Unavailable(R.drawable.ic_wifi_exclamationmark, "Can't load your notes", "${host.name} isn't answering. Your notes are on it.") {
                    SmallGlass("Try again") { model.connection(host.hostId)?.wake(); model.notes.load(host.hostId) }
                }
                else -> Spinner(c.muted, Modifier.size(20.dp))
            }
        }
        TopGround(
            under = under, title = "Notes", showTitle = small, art = ArtSurface.PANE, titleColor = c.label,
            trailing = {
                // Two buttons share one piece of glass, as the iPhone's bar groups them.
                val several = ui.hosts.size > 1
                Row(if (several) Modifier.glass() else Modifier) {
                    MachinePicker(ui, model::pickMachine, onGlass = true)
                    GlassCircle("New note", ::newNote, Modifier.testTag("new-note"), enabled = host?.connected == true, onGlass = several) {
                        Symbol(R.drawable.ic_plus, BarSymbol, c.text)
                    }
                }
            },
        )
        Toasts(toasts)
    }
}

@Composable
private fun NoteRow(n: NoteSummary, modifier: Modifier = Modifier) {
    val c = Trek.colors
    val large = TrekType.scale >= 1.6f
    Column(
        modifier.fillMaxWidth().padding(start = 20.dp, end = 18.dp, top = 10.dp, bottom = 10.dp), verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(
                n.title, style = TrekType.inter(17f, FontWeight.SemiBold), color = c.label, maxLines = if (large) 3 else 1, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).alignByBaseline(),
            )
            Text(
                Clock.short(n.modified), style = TrekType.subheadline.copy(fontFeatureSettings = TrekType.tabular), color = c.muted.copy(alpha = 0.8f),
                modifier = Modifier.alignByBaseline(),
            )
        }
        Text(n.preview.ifEmpty { "No more text" }, style = TrekType.subheadline, color = c.muted, maxLines = 2, overflow = TextOverflow.Ellipsis)
    }
}

/** iOS's glass button at its usual size: a symbol and its words. */
@Composable
internal fun SmallGlass(text: String, icon: Int? = null, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val c = Trek.colors
    val source = remember { MutableInteractionSource() }
    Row(
        modifier.pressable(source).glass(CircleShape, onCard = true).clickable(source, null, role = Role.Button, onClick = onClick)
            .heightIn(min = 34.dp).padding(horizontal = 12.dp, vertical = 5.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp),
    ) {
        if (icon != null) Symbol(icon, 15f, c.text)
        Text(text, style = TrekType.body, color = c.text, maxLines = 1)
    }
}
