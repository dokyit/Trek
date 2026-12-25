package dev.trek.mobile.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import kotlinx.coroutines.launch
import kotlinx.coroutines.delay
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.material3.pulltorefresh.PullToRefreshDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.GitUi
import dev.trek.mobile.proto.ChangedFile
import dev.trek.mobile.proto.GitBranches
import dev.trek.mobile.proto.GitStatus
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.name
import dev.trek.mobile.ui.form.Chevron
import dev.trek.mobile.ui.form.FormField
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.form.destructive
import dev.trek.mobile.ui.form.formGround
import dev.trek.mobile.ui.form.hairline
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.sectionName
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekColors
import dev.trek.mobile.ui.theme.TrekType

// The thread's Git button and sheet, as Trek on iPhone draws them (GitSheet.swift): the branch
// and how far it is from its upstream or base, the changed files with their diffs, Commit and
// Push, a worktree's Merge and Remove, and the branches to switch to.

/** The thread bar's Git button: a branch, and how many files are changed (`GitButtonLabel`). */
@Composable
fun GitButton(changed: Int, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val source = remember { MutableInteractionSource() }
    Row(
        modifier.testTag("git").height(44.dp).widthIn(min = 44.dp).pressable(source, small = true).glass(CircleShape)
            .clickable(source, indication = null, role = Role.Button, onClick = onClick)
            .clearAndSetSemantics { contentDescription = if (changed > 0) "Git, $changed changed" else "Git" }
            .padding(horizontal = if (changed > 0) 13.dp else 0.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally), verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(R.drawable.ic_arrow_triangle_branch), null, tint = Trek.colors.text, modifier = Modifier.requiredSize(sym(BarSymbol)))
        if (changed > 0) Text(
            "$changed", style = TrekType.subheadline.copy(fontWeight = FontWeight.SemiBold, fontFeatureSettings = TrekType.tabular),
            color = Trek.colors.text,
        )
    }
}

/** A row's own fill in a sheet: white, or the system's raised grey in the dark, as the iPhone's sheets have it. */
internal val TrekColors.sheetRow: Color get() = if (dark) Color(0xFF2C2C2E) else Color.White

/**
 * The thread's Git sheet. A diff opens over it, in the sheet; what's written on a diff's lines
 * stays while going from file to file, and goes to the agent from the bar at the foot.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun GitSheet(model: AppModel, key: String, onDismiss: () -> Unit) {
    DisposableEffect(key) {
        model.git.sheet(key, true)
        onDispose { model.git.sheet(key, false) }
    }
    ModalBottomSheet(
        onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = Trek.colors.formGround, dragHandle = null,
    ) {
        Box(Modifier.fillMaxWidth().fillMaxHeight(0.93f).imePadding().testTag("git-sheet")) {
            DiffCommenting(model, key, onSent = onDismiss) {
                GitSheetBody(model, key, onDone = onDismiss)
            }
            ShownToasts(model, remember(key) { model.git.shown(key) })
        }
    }
}

/** The sheet's pages: the panel, and over it the diff of the file opened. */
@Composable
private fun GitSheetBody(model: AppModel, key: String, onDone: () -> Unit) {
    val git by model.git.ui.collectAsStateWithLifecycle()
    val ui by model.ui.collectAsStateWithLifecycle()
    val thread = (ui.threads.firstOrNull { it.key == key } ?: ui.unlisted[key])?.thread
    var open by rememberSaveable(key) { mutableStateOf<String?>(null) }
    // What removing the worktree would lose, as the computer said: asked here, whichever page is up.
    var lose by remember(key) { mutableStateOf<Pair<String, Boolean>?>(null) }
    LaunchedEffect(key) { model.git.load(key) }
    BackHandler(enabled = open != null) { open = null }
    val status = git.status[key]
    SheetPages(open) { path ->
        if (path == null) {
            GitPanel(
                key, thread, git, onDone = onDone, onOpen = { open = it },
                onCommit = { msg, done -> model.git.commit(key, msg, done) },
                onPush = { model.git.push(key) },
                onMerge = { model.git.merge(key) },
                onRemove = { branch -> model.git.removeWorktree(key, branch, false) { lose = it to branch } },
                onSwitch = { model.git.switchBranch(key, it) },
                onRefresh = { model.git.load(key) },
            )
        } else {
            val files = status?.files.orEmpty()
            DiffPage(
                model, key, files.firstOrNull { it.path == path } ?: ChangedFile(path), files,
                onGo = { open = it }, onBack = { open = null },
            )
        }
    }
    lose?.let { (text, deleteBranch) ->
        val c = Trek.colors
        AlertDialog(
            onDismissRequest = { lose = null },
            containerColor = c.raised,
            title = { Text("Lose this work?", style = TrekType.headline, color = c.text) },
            text = { Text(text, style = TrekType.subheadline, color = c.muted) },
            confirmButton = {
                TextButton(onClick = { lose = null; model.git.removeWorktree(key, deleteBranch, true) {} }, modifier = Modifier.testTag("remove-anyway")) {
                    Text("Remove anyway", style = TrekType.headline, color = c.destructive)
                }
            },
            dismissButton = { TextButton(onClick = { lose = null }) { Text("Cancel", style = TrekType.body, color = c.text) } },
        )
    }
}

/** A stack of two pages in a sheet: the list, and a page pushed over it from the right. */
@Composable
internal fun SheetPages(open: String?, page: @Composable (String?) -> Unit) {
    val pages = rememberSaveableStateHolder()
    AnimatedContent(
        open,
        transitionSpec = {
            val forward = targetState != null && (initialState == null)
            if (initialState != null && targetState != null) fadeIn(tween(160)) togetherWith fadeOut(tween(120))
            else if (forward) slideInHorizontally(tween(280)) { it } togetherWith slideOutHorizontally(tween(280)) { -it / 3 }
            else slideInHorizontally(tween(280)) { -it / 3 } togetherWith slideOutHorizontally(tween(280)) { it }
        },
        label = "sheet-page",
    ) {
        // Each page keeps what was typed and how far it was scrolled while the other is up.
        pages.SaveableStateProvider(it ?: "") { page(it) }
    }
}

/**
 * The Git panel itself, apart from where its state comes from: what the screen pictures draw too.
 * `onRemove(deleteBranch)`: what would be lost is confirmed by the sheet.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun GitPanel(
    key: String,
    thread: ThreadSummary?,
    git: GitUi,
    onDone: () -> Unit,
    onOpen: (String) -> Unit,
    onCommit: (String, (Boolean) -> Unit) -> Unit,
    onPush: () -> Unit,
    onMerge: () -> Unit,
    onRemove: (Boolean) -> Unit,
    onSwitch: (String) -> Unit,
    onRefresh: () -> Unit = {},
) {
    val c = Trek.colors
    val status = git.status[key]
    val branches = git.branches[key]
    val busy = key in git.busy
    val worktree = status?.worktree
    val base = worktree?.base ?: thread?.base
    var message by rememberSaveable(key) { mutableStateOf("") }
    var removing by remember { mutableStateOf(false) }
    val scroll = rememberScrollState()
    val pull = rememberPullToRefreshState()
    var refreshing by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    Box(Modifier.fillMaxSize()) {
        val why = git.unavailable[key]
        if (status == null && why != null) {
            // Nothing to show, and the computer said why (a thread with no folder of its own).
            Unavailable(why.text)
        } else PullToRefreshBox(
            isRefreshing = refreshing,
            onRefresh = {
                refreshing = true
                onRefresh()
                scope.launch { delay(800); refreshing = false }
            },
            state = pull,
            indicator = {
                PullToRefreshDefaults.Indicator(
                    pull, refreshing, Modifier.align(Alignment.TopCenter).padding(top = SheetBarRoom),
                    containerColor = c.raised, color = c.text,
                )
            },
        ) { Column(Modifier.fillMaxSize().testTag("git-list").verticalScroll(scroll).padding(top = SheetBarRoom, bottom = 32.dp)) {
            BranchSection(status, thread, base)
            if (status?.is_repo == false) {
                Section(first = false, footerBefore = false) {
                    SheetRow(last = true) { Text("This folder isn't a git repository.", style = TrekType.body, color = c.muted) }
                }
            } else {
                ChangesSection(status, base, onOpen)
                val canCommit = !busy && message.isNotBlank() && status?.files?.isEmpty() == false
                Section(first = false, footerBefore = base != null) {
                    SheetRow(last = true) {
                        FormField("Commit message", message, { message = it }, maxLines = 5, tag = "commit-message")
                    }
                }
                Section(first = false, footerBefore = false, bare = true, footer = "Commit takes every change, as the computer's Git panel does.") {
                    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        SheetButton(
                            "Commit", R.drawable.ic_checkmark_circle, enabled = canCommit, filled = true, modifier = Modifier.weight(1f).testTag("commit"),
                        ) {
                            onCommit(message.trim()) { ok -> if (ok) message = "" }
                        }
                        SheetButton("Push", R.drawable.ic_arrow_up_circle, enabled = !busy, filled = false, modifier = Modifier.weight(1f).testTag("push"), onClick = onPush)
                    }
                }
                if (base != null) {
                    val blocked = worktree?.merge_blocked
                    val unmerged = worktree?.unmerged ?: 0
                    Section(
                        header = { Header("Worktree") }, first = false, footerBefore = true,
                        footer = blocked ?: if (unmerged > 0) "$unmerged commit${if (unmerged == 1) "" else "s"} $base doesn't have yet." else null,
                    ) {
                        val canMerge = !busy && blocked == null
                        SheetRow(textStart = 16.dp + 24.dp + 15.dp, onClick = onMerge, enabled = canMerge, tag = "merge") {
                            LabelIcon(R.drawable.ic_arrow_triangle_merge, if (canMerge) c.text else c.muted)
                            Text("Merge into $base", style = TrekType.body, color = if (canMerge) c.text else c.muted)
                        }
                        SheetRow(last = true, onClick = { removing = true }, enabled = !busy, tag = "remove-worktree") {
                            LabelIcon(R.drawable.ic_trash, if (busy) c.muted else c.text)
                            Text("Remove worktree…", style = TrekType.body, color = if (busy) c.muted else c.destructive)
                        }
                    }
                }
                BranchesSection(status, branches, busy, footerBefore = true, onSwitch)
            }
        }
        }
        SheetBar(
            "Git", under = scroll.value > 0,
            leading = { if (busy) Box(Modifier.size(44.dp), contentAlignment = Alignment.Center) { Spinner() } },
            trailing = { GlassCircle(R.drawable.ic_checkmark, "Done", onDone, Modifier.testTag("git-done")) },
        )
    }
    if (removing) AlertDialog(
        onDismissRequest = { removing = false },
        containerColor = c.raised,
        title = { Text("Remove this thread's worktree?", style = TrekType.headline, color = c.text) },
        text = {
            Text(
                "The thread carries on in the project folder${base?.let { " on $it" }.orEmpty()}.",
                style = TrekType.subheadline, color = c.muted,
            )
        },
        confirmButton = {
            Column(horizontalAlignment = Alignment.End) {
                TextButton(onClick = { removing = false; onRemove(false) }, modifier = Modifier.testTag("remove-keep")) {
                    Text("Remove, keep the branch", style = TrekType.body, color = c.destructive)
                }
                TextButton(onClick = { removing = false; onRemove(true) }, modifier = Modifier.testTag("remove-delete")) {
                    Text("Remove and delete the branch", style = TrekType.body, color = c.destructive)
                }
                TextButton(onClick = { removing = false }) { Text("Cancel", style = TrekType.headline, color = c.text) }
            }
        },
    )
}

/** "No Git here", and the computer's words for why, where the panel would be. */
@Composable
private fun BoxScope.Unavailable(why: String) {
    val c = Trek.colors
    Column(
        Modifier.align(Alignment.Center).padding(horizontal = 40.dp).testTag("no-git"),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Icon(painterResource(R.drawable.ic_folder_badge_questionmark), null, tint = c.muted, modifier = Modifier.padding(bottom = 6.dp).requiredSize(sym(40f, 1.38f)))
        Text("No Git here", style = TrekType.inter(22f, FontWeight.Bold), color = c.label, textAlign = TextAlign.Center)
        Text(why, style = TrekType.body, color = c.muted, textAlign = TextAlign.Center)
    }
}

@Composable
private fun BranchSection(status: GitStatus?, thread: ThreadSummary?, base: String?) {
    val c = Trek.colors
    Section(first = true, footerBefore = false) {
        SheetRow(last = true, padding = PaddingValues(horizontal = 16.dp, vertical = 17.dp)) {
            Box(
                Modifier.size(38.dp).clip(RoundedCornerShape(10.dp)).background(c.text.copy(alpha = 0.07f)),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    painterResource(if (base != null) R.drawable.ic_arrow_triangle_branch else R.drawable.ic_point_topleft_down_to_point_bottomright_curvepath),
                    null, tint = c.text, modifier = Modifier.requiredSize(sym(17f)),
                )
            }
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f).semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(
                        status?.branch ?: thread?.branch ?: "—", style = TrekType.mono(17f, FontWeight.SemiBold), color = c.label,
                        maxLines = 1, overflow = TextOverflow.MiddleEllipsis, modifier = Modifier.weight(1f, fill = false),
                    )
                    val b = status?.branch
                    if (b != null && b == (status?.default_branch ?: thread?.git?.default_branch)) {
                        Text(
                            "default", style = TrekType.inter(11f, FontWeight.SemiBold), color = c.muted,
                            modifier = Modifier.clip(CircleShape).background(c.text.copy(alpha = 0.07f)).padding(horizontal = 6.dp, vertical = 1.5.dp),
                        )
                    }
                }
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text(base?.let { "Worktree from $it" } ?: "In the project folder", style = TrekType.footnote, color = c.muted, maxLines = 1)
                    AheadBehind(status, thread, base)
                }
            }
        }
    }
}

@Composable
private fun AheadBehind(status: GitStatus?, thread: ThreadSummary?, base: String?) {
    val c = Trek.colors
    val ahead = status?.ahead ?: thread?.git?.ahead ?: 0
    val behind = status?.behind ?: thread?.git?.behind ?: 0
    if (status?.has_upstream == false && base == null) {
        Text("· not pushed yet", style = TrekType.footnote, color = c.muted)
        return
    }
    Row(
        Modifier.clearAndSetSemantics { contentDescription = "$ahead ahead, $behind behind ${base ?: "upstream"}" },
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Tight(R.drawable.ic_arrow_up, ahead, if (ahead > 0) c.text else c.muted)
        Tight(R.drawable.ic_arrow_down, behind, if (behind > 0) c.caution else c.muted)
    }
}

/** An icon and its number close together ("↑2"). */
@Composable
private fun Tight(icon: Int, n: Int, color: Color) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(1.dp)) {
        Icon(painterResource(icon), null, tint = color, modifier = Modifier.requiredSize(sym(10f)))
        Text("$n", style = TrekType.footnote.copy(fontFeatureSettings = TrekType.tabular), color = color)
    }
}

@Composable
private fun ChangesSection(status: GitStatus?, base: String?, onOpen: (String) -> Unit) {
    val c = Trek.colors
    Section(
        header = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Header("Changes${status?.let { " (${it.files.size})" }.orEmpty()}", Modifier.weight(1f))
                if (status != null && status.files.isNotEmpty()) {
                    LineCounts(status.files.sumOf { it.added }, status.files.sumOf { it.removed }, quiet = false)
                }
            }
        },
        first = false, footerBefore = false,
        footer = base?.let { "Against $it: its commits, and what isn't committed yet." },
    ) {
        when {
            status == null -> SheetRow(last = true) { Loading() }
            else -> {
                if (status.files.isEmpty()) SheetRow(last = true) {
                    LabelIcon(R.drawable.ic_checkmark_circle, c.muted)
                    Text("Nothing to commit", style = TrekType.body, color = c.muted)
                }
                status.files.forEachIndexed { i, f ->
                    SheetRow(
                        textStart = FileRowTextStart, last = i == status.files.lastIndex, onClick = { onOpen(f.path) },
                        padding = PaddingValues(horizontal = 16.dp, vertical = 14.5.dp), tag = "file-${f.path}",
                    ) {
                        ChangedFileRow(f, Modifier.weight(1f))
                        Chevron()
                    }
                }
            }
        }
    }
}

@Composable
private fun BranchesSection(status: GitStatus?, branches: GitBranches?, busy: Boolean, footerBefore: Boolean, onSwitch: (String) -> Unit) {
    val c = Trek.colors
    Section(header = { Header("Branches") }, first = false, footerBefore = footerBefore, footer = status?.switch_blocked) {
        if (branches == null) SheetRow(last = true) { Loading() }
        else branches.branches.forEachIndexed { i, b ->
            val current = b == (status?.branch ?: branches.current)
            val can = !current && !busy && status?.can_switch != false
            val ink = if (current || (!busy && status?.can_switch != false)) c.text else c.muted
            SheetRow(
                last = i == branches.branches.lastIndex, onClick = { onSwitch(b) }, enabled = can, tag = "branch-$b",
                padding = PaddingValues(horizontal = 16.dp, vertical = 16.dp),
                modifier = Modifier.semantics { selected = current },
            ) {
                Text(b, style = TrekType.mono(15f), color = ink, maxLines = 1, overflow = TextOverflow.MiddleEllipsis, modifier = Modifier.weight(1f, fill = false))
                if (b == branches.default_branch) {
                    Spacer(Modifier.width(8.dp))
                    Text("default", style = TrekType.inter(11f, FontWeight.SemiBold), color = c.muted)
                }
                Spacer(Modifier.weight(1f))
                if (current) Icon(painterResource(R.drawable.ic_checkmark), "Current", tint = ink, modifier = Modifier.requiredSize(sym(15f)))
            }
        }
    }
}

// Parts the diff sheet shares.

/** Where a changed file's name starts on its row: after its badge. */
internal val FileRowTextStart = 16.dp + 20.dp + 10.dp

/**
 * A changed file in a list: its badge, its name (struck through when deleted), its tag, its
 * folder under it, and its lines on the right.
 */
@Composable
fun ChangedFileRow(file: ChangedFile, modifier: Modifier = Modifier) {
    val c = Trek.colors
    val gone = file.status == "deleted"
    Row(
        modifier.clearAndSetSemantics { contentDescription = spoken(file) },
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        FileMark(file.path, 20.dp)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    file.name, style = TrekType.inter(15f, FontWeight.Medium).copy(textDecoration = if (gone) TextDecoration.LineThrough else null),
                    color = if (gone) c.muted else c.text, maxLines = 1, overflow = TextOverflow.MiddleEllipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                FileTag(file)
            }
            val dir = file.path.substringBeforeLast('/', "")
            if (dir.isNotEmpty()) Text(dir, style = TrekType.caption, color = c.muted, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
        }
        FileLines(file)
    }
}

/** Use the same file type icon in the turn, the file list and its diff. */
@Composable
internal fun FileMark(path: String, size: Dp) {
    FileBadge(path, size)
}

/** The tag after a file's name: "new", "deleted", or "from <old name>" for a renamed one. */
@Composable
fun FileTag(file: ChangedFile) {
    val c = Trek.colors
    val (words, color) = when {
        file.status == "added" || file.status == "untracked" -> "new" to c.additions
        file.status == "deleted" -> "deleted" to c.deletions
        file.status == "renamed" && file.from != null -> "from ${file.from.substringAfterLast('/')}" to c.muted
        else -> return
    }
    Text(
        words, style = TrekType.inter(11f, FontWeight.Medium), color = color, maxLines = 1, overflow = TextOverflow.MiddleEllipsis,
        modifier = Modifier.clip(RoundedCornerShape(4.dp)).background(color.copy(alpha = 0.12f)).padding(horizontal = 5.dp, vertical = 1.5.dp),
    )
}

/** A file's lines on the right of its row: "+12 / −3", or "binary". */
@Composable
fun FileLines(file: ChangedFile) {
    if (file.binary) Text("binary", style = TrekType.mono(12f), color = Trek.colors.muted, maxLines = 1)
    else LineCounts(file.added, file.removed)
}

/** "+6 / −5" in green and red, monospaced; zeros muted when [quiet]. */
@Composable
fun LineCounts(added: Int, removed: Int, quiet: Boolean = true) {
    val c = Trek.colors
    val faint = c.muted.copy(alpha = 0.6f)
    val f = TrekType.mono(12f).copy(fontFeatureSettings = TrekType.tabular)
    Row(horizontalArrangement = Arrangement.spacedBy(3.dp)) {
        Text("+$added", style = f, color = if (quiet && added == 0) faint else c.additions, maxLines = 1)
        Text("/", style = f, color = faint, maxLines = 1)
        Text("−$removed", style = f, color = if (quiet && removed == 0) faint else c.deletions, maxLines = 1)
    }
}

/** The row for a screen reader: "pairing.rs, new, 13 added, 0 removed". */
fun spoken(f: ChangedFile): String {
    val parts = mutableListOf(f.name)
    when (f.status) {
        "added", "untracked" -> parts += "new"
        "deleted" -> parts += "deleted"
        "renamed" -> f.from?.let { parts += "renamed from ${it.substringAfterLast('/')}" }
    }
    parts += if (f.binary) "binary" else "${f.added} added, ${f.removed} removed"
    return parts.joinToString(", ")
}

// A sheet's grouped sections and bar, as an iPhone Form in a sheet draws them.

/** How far a sheet's content starts below its top: under its bar. */
internal val SheetBarRoom = 64.dp

/** A sheet's bar: its title in the middle, a button or two at each side; a ground once the page runs under it. */
@Composable
internal fun BoxScope.SheetBar(
    title: String,
    under: Boolean,
    leading: @Composable RowScope.() -> Unit = {},
    trailing: @Composable RowScope.() -> Unit = {},
    /** The title after the leading button, as a pushed page's with wide buttons on the right has it. */
    titleAtStart: Boolean = false,
) {
    val c = Trek.colors
    Box(
        Modifier.align(Alignment.TopCenter).fillMaxWidth().height(74.dp)
            .then(
                if (under) Modifier.background(if (c.dark) Color(0xF5171C27) else Color(0xF5FFFFFF)).drawWithContent {
                    drawContent()
                    drawLine(c.text.copy(alpha = 0.12f), Offset(0f, size.height), Offset(size.width, size.height), 0.5.dp.toPx())
                } else Modifier,
            ),
    ) {
        Row(
            Modifier.align(Alignment.TopStart).padding(start = 16.dp, top = 15.dp).height(44.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp), content = leading,
        )
        Box(
            if (titleAtStart) Modifier.align(Alignment.TopStart).padding(top = 15.dp, start = 16.dp + 44.dp + 13.dp, end = 180.dp).height(44.dp)
            else Modifier.align(Alignment.TopCenter).padding(top = 15.dp, start = 120.dp, end = 120.dp).height(44.dp),
            contentAlignment = if (titleAtStart) Alignment.CenterStart else Alignment.Center,
        ) {
            Text(
                title, style = TrekType.headline, color = c.label, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center,
                modifier = Modifier.semantics { heading() },
            )
        }
        Row(
            Modifier.align(Alignment.TopEnd).padding(end = 16.dp, top = 15.dp).height(44.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp), content = trailing,
        )
    }
}

/** A section's name over it. */
@Composable
internal fun Header(text: String, modifier: Modifier = Modifier) {
    Text(text, style = TrekType.body, color = Trek.colors.sectionName, modifier = modifier.semantics { heading() })
}

/**
 * A section: its header, its rows on one rounded card (or, `bare`, on nothing), and a line of help
 * under it. The space over it as the iPhone's: more under a header, less after a footer.
 */
@Composable
internal fun Section(
    first: Boolean,
    footerBefore: Boolean,
    header: (@Composable () -> Unit)? = null,
    footer: String? = null,
    bare: Boolean = false,
    rows: @Composable ColumnScope.() -> Unit,
) {
    val top = when {
        first -> if (header != null) 16.dp else 39.dp
        footerBefore -> if (header != null) 15.dp else 22.dp
        else -> if (header != null) 28.dp else 35.dp
    }
    Column(Modifier.fillMaxWidth().padding(top = top)) {
        header?.let { Box(Modifier.padding(start = 32.dp, end = 36.dp, bottom = 10.dp)) { it() } }
        if (bare) Column(content = rows)
        else Column(Modifier.padding(horizontal = 16.dp).fillMaxWidth().clip(RoundedCornerShape(26.dp)).background(Trek.colors.sheetRow), content = rows)
        footer?.let {
            // Lines broken as the iPhone's are: no word left alone on the last.
            Text(
                it, style = TrekType.footnote.copy(lineBreak = LineBreak.Paragraph), color = Trek.colors.sectionName,
                modifier = Modifier.padding(start = 32.dp, end = 32.dp, top = 9.dp),
            )
        }
    }
}

/** A row of a section: grey under the finger, and a hairline under it from [textStart] unless it's the last. */
@Composable
internal fun SheetRow(
    textStart: Dp = 16.dp,
    last: Boolean = false,
    onClick: (() -> Unit)? = null,
    enabled: Boolean = true,
    tag: String? = null,
    padding: PaddingValues = PaddingValues(horizontal = 16.dp, vertical = 15.dp),
    modifier: Modifier = Modifier,
    content: @Composable RowScope.() -> Unit,
) {
    val c = Trek.colors
    val line = c.hairline
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    Row(
        modifier.fillMaxWidth().heightIn(min = 50.dp)
            .background(if (pressed) c.text.copy(alpha = if (c.dark) 0.12f else 0.09f) else Color.Transparent)
            .then(if (onClick != null) Modifier.clickable(source, null, enabled, role = Role.Button, onClick = onClick) else Modifier)
            .drawWithContent {
                drawContent()
                if (!last) {
                    val w = 1.dp.toPx()
                    drawLine(line, Offset(textStart.toPx(), size.height - w / 2), Offset(size.width - 16.dp.toPx(), size.height - w / 2), w)
                }
            }
            .then(if (tag != null) Modifier.testTag(tag) else Modifier)
            .padding(padding),
        verticalAlignment = Alignment.CenterVertically, content = content,
    )
}

/** A Label's icon on a row: in a box of its own, so the words line up under each other. */
@Composable
internal fun LabelIcon(icon: Int, tint: Color) {
    Box(Modifier.width(24.dp), contentAlignment = Alignment.Center) {
        Icon(painterResource(icon), null, tint = tint, modifier = Modifier.requiredSize(sym(17f)))
    }
    Spacer(Modifier.width(15.dp))
}

@Composable
private fun RowScope.Loading() {
    Box(Modifier.weight(1f), contentAlignment = Alignment.Center) { Spinner() }
}

/** A large button under a section: the ink filled (Commit), or glass (Push). */
@Composable
private fun SheetButton(text: String, icon: Int, enabled: Boolean, filled: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val c = Trek.colors
    val source = remember { MutableInteractionSource() }
    val ink = when {
        !enabled -> c.muted
        filled -> c.window
        else -> c.text
    }
    Row(
        modifier.height(50.dp).pressable(source)
            .then(if (filled) Modifier.clip(CircleShape).background(if (enabled) c.text else c.text.copy(alpha = 0.42f)) else Modifier.glass(CircleShape))
            .clickable(source, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
            .alpha(if (!filled && !enabled) 0.6f else 1f),
        horizontalArrangement = Arrangement.spacedBy(14.dp, Alignment.CenterHorizontally), verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(icon), null, tint = ink, modifier = Modifier.requiredSize(sym(17.5f)))
        Text(text, style = TrekType.inter(17f), color = ink, maxLines = 1)
    }
}
