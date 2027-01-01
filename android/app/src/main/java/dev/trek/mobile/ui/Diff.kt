package dev.trek.mobile.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.Diff
import dev.trek.mobile.model.DiffComment
import dev.trek.mobile.model.DiffLine
import dev.trek.mobile.model.GitModel
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.proto.ChangedFile
import dev.trek.mobile.proto.GitDiff
import dev.trek.mobile.proto.GitStatus
import dev.trek.mobile.proto.RunState
import dev.trek.mobile.proto.name
import dev.trek.mobile.ui.form.Chevron
import dev.trek.mobile.ui.form.formGround
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.placeholder
import dev.trek.mobile.ui.form.rowGround
import dev.trek.mobile.ui.form.sectionName
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

// Changed files and their diffs (DiffSheet.swift and DiffComments.swift on the iPhone): the files
// listed, each opening its diff; a diff a row per line, with what changed in a line standing out;
// and comments written on its lines, sent to the thread's agent in one message.

/**
 * A turn's changed files, from its card: the files listed, each opening its diff. Opened on a
 * file, it starts at that file's diff (back goes to the list).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DiffSheet(model: AppModel, key: String, files: List<ChangedFile>, opening: String? = null, turn: String? = null, onDismiss: () -> Unit) {
    DisposableEffect(key) {
        model.git.sheet(key, true)
        onDispose { model.git.sheet(key, false) }
    }
    ModalBottomSheet(
        onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = Trek.colors.formGround, dragHandle = null,
        shape = RoundedCornerShape(topStart = 36.dp, topEnd = 36.dp),
    ) {
        Box(Modifier.fillMaxWidth().fillMaxHeight(0.93f).imePadding().testTag("diff-sheet")) {
            DiffCommenting(model, key, onSent = onDismiss) {
                var open by rememberSaveable(key) { mutableStateOf(opening) }
                LaunchedEffect(key, turn) { if (turn == null) model.git.loadStatus(key) }
                BackHandler(enabled = open != null) { open = null }
                val git by model.git.ui.collectAsStateWithLifecycle()
                SheetPages(open) { path ->
                    if (path == null) ChangedFiles(model, key, files, git.status[key].takeIf { turn == null }, turn, onOpen = { open = it }, onDone = onDismiss)
                    else DiffPage(
                        model, key, files.firstOrNull { it.path == path } ?: ChangedFile(path), files,
                        onGo = { open = it }, onBack = { open = null }, turn = turn,
                    )
                }
            }
            ShownToasts(remember(key) { model.git.shown(key) })
        }
    }
}

/** "Changed files": each file, ticked viewed (and faded) as on the computer's Git panel. */
@Composable
private fun ChangedFiles(model: AppModel, key: String, files: List<ChangedFile>, status: GitStatus?, turn: String?, onOpen: (String) -> Unit, onDone: () -> Unit) {
    val c = Trek.colors
    val ui by model.ui.collectAsStateWithLifecycle()
    val marks = turn == null && GitModel.serves(ui, key, "diff_viewed")
    val list = rememberLazyListState()
    val under by remember { derivedStateOf { list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > 0 } }
    Box(Modifier.fillMaxSize()) {
        LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = PaddingValues(top = SheetBarRoom, bottom = 32.dp)) {
            val said = if (marks && status != null) GitStatus.viewedLabel(files.count { status.isViewed(it.path) }, files.size) else null
            item("top") {
                if (said == null) Spacer(Modifier.height(39.dp))
                else Box(Modifier.padding(start = 32.dp, end = 36.dp, top = 16.dp, bottom = 10.dp)) {
                    Text(said, style = TrekType.footnote, color = c.sectionName)
                }
            }
            // A row each on the one card, drawn as it comes on screen.
            itemsIndexed(files, key = { i, _ -> "file-$i" }) { i, f ->
                val viewed = marks && status?.isViewed(f.path) == true
                val canMark = marks && status?.files?.any { it.path == f.path } == true
                val (top, foot) = (if (i == 0) 26.dp else 0.dp) to (if (i == files.lastIndex) 26.dp else 0.dp)
                Box(Modifier.padding(horizontal = 16.dp).fillMaxWidth().clip(RoundedCornerShape(top, top, foot, foot)).background(c.rowGround)) {
                    LeadingSwipe(
                        if (canMark) ViewedSwipe(if (viewed) "Not viewed" else "Viewed", if (viewed) c.muted else c.done) {
                            model.git.setViewed(key, f.path, !viewed)
                        } else null,
                    ) {
                        SheetRow(
                            textStart = FileRowTextStart, last = i == files.lastIndex, onClick = { onOpen(f.path) },
                            padding = PaddingValues(horizontal = 16.dp, vertical = 14.5.dp), tag = "file-${f.path}",
                        ) {
                            ChangedFileRow(f, Modifier.weight(1f).alpha(if (viewed) 0.6f else 1f))
                            if (viewed) {
                                Spacer(Modifier.width(8.dp))
                                Icon(
                                    painterResource(R.drawable.ic_checkmark_circle_fill), "Viewed", tint = c.done,
                                    modifier = Modifier.requiredSize(sym(14f)),
                                )
                            }
                            Chevron()
                        }
                    }
                }
            }
            if (status != null && status.files.size != files.size) item("foot") {
                SectionFooter("Diffs come from the folder's git status as it is now: a file committed or changed back since has none.")
            }
        }
        SheetBar("Changed files", under = under, trailing = { GlassCircle(R.drawable.ic_checkmark, "Done", onDone, Modifier.testTag("diff-done")) })
    }
}

/** A row that offers one action when swiped to the right, as the iPhone's leading swipe does. */
@Composable
private fun LeadingSwipe(action: ViewedSwipe?, content: @Composable () -> Unit) {
    if (action == null) return content()
    val scope = rememberCoroutineScope()
    val x = remember { Animatable(0f) }
    var width by remember { mutableStateOf(0) }
    val view = LocalView.current
    Box(
        Modifier.fillMaxWidth().clipToBounds()
            .semantics { customActions = listOf(CustomAccessibilityAction(action.title) { action.onClick(); true }) },
    ) {
        if (x.value > 0f) Box(
            Modifier.matchParentSize().background(action.color).padding(start = 20.dp),
            contentAlignment = Alignment.CenterStart,
        ) { Text(action.title, style = TrekType.inter(15f, FontWeight.Medium), color = Color.White, maxLines = 1, softWrap = false) }
        Box(
            Modifier.fillMaxWidth().offset { IntOffset(x.value.roundToInt(), 0) }.background(Trek.colors.rowGround)
                .draggable(
                    rememberDraggableState { d -> scope.launch { x.snapTo((x.value + d).coerceIn(0f, width.toFloat())) } },
                    Orientation.Horizontal,
                    onDragStopped = { v ->
                        if (width > 0 && (x.value > width * 0.35f || v > 1200)) {
                            Haptics.tick(view)
                            action.onClick()
                        }
                        x.animateTo(0f, spring(dampingRatio = 0.9f, stiffness = 500f))
                    },
                )
                .onSizeChanged { width = it.width },
        ) { content() }
    }
}

/** What a swipe on a row offers. */
private class ViewedSwipe(val title: String, val color: Color, val onClick: () -> Unit)

/**
 * One file's diff, as git has it in the folder now, pushed over the list in the sheet: ticked
 * viewed from its bar, and the files around it a tap away.
 */
@Composable
fun DiffPage(
    model: AppModel,
    key: String,
    file: ChangedFile,
    files: List<ChangedFile>,
    onGo: (String) -> Unit,
    onBack: () -> Unit,
    turn: String? = null,
) {
    val ui by model.ui.collectAsStateWithLifecycle()
    val git by model.git.ui.collectAsStateWithLifecycle()
    val status = git.status[key].takeIf { turn == null }
    var why by remember(key, turn, file.path) { mutableStateOf<String?>(null) }
    var diff by remember(key, turn, file.path) { mutableStateOf<GitDiff?>(null) }
    var gaveUp by remember(file.path) { mutableStateOf(false) }
    // The computer serves a diff only for one of the folder's changed files.
    val inStatus = status?.files?.any { it.path == file.path } == true
    val scope = rememberCoroutineScope()
    LaunchedEffect(key, turn, file.path, status != null, inStatus) {
        if (turn != null) {
            if (!file.binary && diff == null) try {
                val request = dev.trek.mobile.proto.TurnDiff(key.substringAfter(':'), turn, file.path)
                val result = model.ask(key.substringBefore(':'), request).read<GitDiff>()
                if (result.path != file.path) why = "The computer returned a different file." else diff = result
            } catch (e: dev.trek.mobile.net.RequestFailed) {
                why = e.message ?: "Couldn't load the diff."
            }
            return@LaunchedEffect
        }
        if (status == null || !inStatus || file.binary || diff != null) return@LaunchedEffect
        scope.launch { model.git.diff(key, file.path)?.let { diff = it } }
        // An error comes as a toast; stop waiting after a while.
        delay(8_000)
        if (diff == null) gaveUp = true
    }
    DiffScreen(
        file, files, status, diff, gaveUp, why = why, turn = turn, marks = turn == null && GitModel.serves(ui, key, "diff_viewed"),
        onViewed = { model.git.setViewed(key, file.path, it) }, onGo = onGo, onBack = onBack,
    )
}

/** The diff page apart from where its words come from: what the screen pictures draw. */
@Composable
fun DiffScreen(
    file: ChangedFile,
    files: List<ChangedFile>,
    status: GitStatus?,
    diff: GitDiff?,
    gaveUp: Boolean,
    marks: Boolean,
    onViewed: (Boolean) -> Unit,
    onGo: (String) -> Unit,
    onBack: () -> Unit,
    why: String? = null,
    turn: String? = null,
) {
    val c = Trek.colors
    val inStatus = status?.files?.any { it.path == file.path } == true
    val list = rememberLazyListState()
    val under by remember { derivedStateOf { list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > 0 } }
    val lines = remember(diff?.diff) { diff?.let { Diff.parse(it.diff) } }
    Box(Modifier.fillMaxSize().background(c.window).testTag("diff-page")) {
        LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = PaddingValues(top = SheetBarRoom + 20.dp, bottom = 32.dp)) {
            item("file") { ChangedFileRow(file, Modifier.padding(horizontal = 16.dp).padding(bottom = 14.dp)) }
            when {
                file.binary -> item("note") { Note("A binary file: there are no lines to compare.", R.drawable.ic_doc_zipper) }
                lines != null -> {
                    diffLines(lines, file.path)
                    if (diff?.truncated == true) item("cut") {
                        Box(Modifier.padding(top = 14.dp)) { Note("The diff is cut short here: it's longer than the computer sends.", R.drawable.ic_scissors, 1.3f) }
                    }
                }
                why != null -> item("note") { Note(why, TrekSymbol.warning) }
                status != null && !inStatus -> item("note") {
                    Note("Git has no change to this file now: it was committed or changed back since.", TrekSymbol.done)
                }
                gaveUp -> item("note") { Note("Couldn't load the diff.", TrekSymbol.warning) }
                else -> item("loading") {
                    Box(Modifier.fillMaxWidth().padding(top = 40.dp), contentAlignment = Alignment.Center) { dev.trek.mobile.ui.form.Spinner() }
                }
            }
        }
        val at = files.indexOfFirst { it.path == file.path }
        SheetBar(
            file.name, under = under,
            leading = { GlassCircle(R.drawable.ic_chevron_left, "Back", onBack, Modifier.testTag("diff-back")) },
            titleAtStart = turn == null,
            trailing = {
                // Ticked viewed, as on the computer: it comes back unviewed if the file changes again.
                val mark = marks && inStatus
                val moves = files.size > 1 && at >= 0
                if (mark || moves) Row(Modifier.height(44.dp).toolbarGlass().padding(horizontal = 2.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (mark) {
                        val viewed = status?.isViewed(file.path) == true
                        BarIcon(
                            if (viewed) R.drawable.ic_checkmark_circle_fill else R.drawable.ic_circle, if (viewed) "Viewed" else "Mark viewed", true,
                            tint = if (viewed) c.done else null, tag = "mark-viewed",
                        ) { onViewed(!viewed) }
                    }
                    if (moves) {
                        BarIcon(R.drawable.ic_chevron_up, "Previous file", at > 0) { onGo(files[at - 1].path) }
                        BarIcon(R.drawable.ic_chevron_down, "Next file", at < files.lastIndex) { onGo(files[at + 1].path) }
                    }
                }
            },
        )
    }
}

/** One of the buttons on the bar's glass capsule. */
@Composable
private fun BarIcon(icon: Int, label: String, enabled: Boolean, tint: Color? = null, tag: String? = null, onClick: () -> Unit) {
    val c = Trek.colors
    Box(
        Modifier.size(width = 48.dp, height = 44.dp).clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .semantics { contentDescription = label }.then(if (tag != null) Modifier.testTag(tag) else Modifier),
        contentAlignment = Alignment.Center,
    ) {
        val arrow = icon == R.drawable.ic_chevron_up || icon == R.drawable.ic_chevron_down
        Icon(
            painterResource(if (arrow) R.drawable.ic_file_chevron else icon), null,
            tint = tint ?: if (enabled) c.text else c.muted.copy(alpha = 0.5f),
            modifier = Modifier.requiredSize(sym(BarSymbol)).rotate(if (icon == R.drawable.ic_chevron_down) 180f else 0f),
        )
    }
}

@Composable
private fun Note(text: String, icon: Int, factor: Float = 1.2f) {
    val c = Trek.colors
    Row(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Icon(painterResource(icon), null, tint = c.muted, modifier = Modifier.padding(top = 1.dp).requiredSize(sym(15f, factor)))
        Text(text, style = TrekType.subheadline, color = c.muted)
    }
}

// The diff itself.

/** The width of one digit of the diff's face, and of the +/− mark's column. */
private const val DIGIT = 7.5f
private val Sign = 16.dp
/** How much of a column's width each column of indent takes: nesting reads without using up the line. */
private const val COLUMN_WIDTH = 0.5f

/**
 * A unified diff, a row per line: additions on green, removals on red, each hunk under a quiet
 * band, the line's number in a gutter. Long lines wrap. In a line changed rather than added, what
 * changed stands out. Where there's an agent to tell, tapping a line writes a comment on it.
 */
fun LazyListScope.diffLines(lines: List<DiffLine>, path: String) {
    val gutter = ((lines.mapNotNull { it.number }.maxOrNull() ?: 0).toString().length * DIGIT + 10).dp
    item("top") { HorizontalDivider(thickness = 0.5.dp, color = Trek.colors.border) }
    if (lines.isEmpty()) item("empty") {
        Text(
            "No lines changed.", style = TrekType.subheadline, color = Trek.colors.muted,
            modifier = Modifier.fillMaxWidth().background(Trek.colors.surface).padding(horizontal = 16.dp),
        )
    }
    items(lines, key = { "l${it.id}" }) { line -> DiffRow(line, gutter, path) }
    item("bottom") { HorizontalDivider(thickness = 0.5.dp, color = Trek.colors.border) }
}

@Composable
private fun DiffRow(line: DiffLine, gutter: Dp, path: String) {
    val c = Trek.colors
    val face = TrekType.mono(12f)
    Box(Modifier.fillMaxWidth().background(c.surface)) {
        when (line.kind) {
            DiffLine.Kind.Hunk -> Text(
                line.text, style = face, color = c.plan, maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.fillMaxWidth().background(c.plan.copy(alpha = 0.08f)).padding(horizontal = 12.dp, vertical = 5.dp),
            )
            DiffLine.Kind.Note -> Text(
                line.text, style = face.copy(fontStyle = FontStyle.Italic), color = c.muted,
                modifier = Modifier.padding(horizontal = 12.dp, vertical = 2.dp),
            )
            else -> {
                val comments = LocalDiffComments.current
                val tint = when (line.kind) { DiffLine.Kind.Added -> c.additions; DiffLine.Kind.Removed -> c.deletions; else -> null }
                Column {
                    Row(
                        Modifier.fillMaxWidth()
                            .background(tint?.copy(alpha = 0.11f) ?: Color.Transparent)
                            .then(
                                if (comments != null) Modifier.clickable(onClickLabel = "Write a comment on this line") { comments.compose(path, line) }
                                else Modifier,
                            )
                            .clearAndSetSemantics {
                                contentDescription = line.spoken
                                if (comments != null) onClick("Write a comment on this line") { comments.compose(path, line); true }
                            }
                            .then(if (tint != null) Modifier.leadingBar(tint.copy(alpha = 0.7f)) else Modifier)
                            .padding(end = 10.dp, top = 2.dp, bottom = 2.dp),
                    ) {
                        Text(
                            line.number?.toString().orEmpty(), style = face, color = c.muted.copy(alpha = 0.7f), textAlign = TextAlign.End,
                            modifier = Modifier.width(gutter),
                        )
                        Text(
                            when (line.kind) { DiffLine.Kind.Added -> "+"; DiffLine.Kind.Removed -> "−"; else -> " " }, style = face,
                            color = tint ?: c.muted, textAlign = TextAlign.Center, modifier = Modifier.width(Sign),
                        )
                        val (_, columns) = Diff.indent(line.text)
                        Text(
                            code(line, tint), style = face,
                            color = c.text.copy(alpha = if (line.kind == DiffLine.Kind.Context) 0.78f else 0.95f),
                            modifier = Modifier.weight(1f).padding(start = (columns * DIGIT * COLUMN_WIDTH).dp),
                        )
                    }
                    comments?.comment(path, line.id)?.let { comment ->
                        Row(
                            Modifier.fillMaxWidth().background(c.accent.copy(alpha = 0.1f)).leadingBar(c.accent)
                                .clickable(onClickLabel = "Change it") { comments.compose(path, line) }
                                .clearAndSetSemantics { contentDescription = "Your comment: ${comment.text}" }
                                .padding(horizontal = 12.dp, vertical = 8.dp),
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Icon(painterResource(TrekSymbol.threads), null, tint = c.text, modifier = Modifier.padding(top = 1.dp).requiredSize(sym(13f)))
                            Text(comment.text, style = TrekType.footnote, color = c.text)
                        }
                    }
                }
            }
        }
    }
}

/** A thin bar down a row's left edge. */
private fun Modifier.leadingBar(color: Color) = drawBehind {
    drawRect(color, size = Size(2.dp.toPx(), size.height))
}

/** The line without its indent, with what changed in it standing out. */
private fun code(line: DiffLine, tint: Color?): AnnotatedString {
    val (skip, _) = Diff.indent(line.text)
    val body = line.text.drop(skip)
    return buildAnnotatedString {
        append(body.ifEmpty { " " })
        val range = line.changed
        if (range != null && tint != null && body.isNotEmpty()) {
            // What changed may start inside the indent: only what's drawn can stand out.
            val lower = (range.first - skip).coerceAtLeast(0)
            val upper = (range.last + 1 - skip).coerceIn(0, body.length)
            if (lower < upper) addStyle(SpanStyle(background = tint.copy(alpha = 0.32f)), lower, upper)
        }
    }
}

// Comments on a diff's lines.

/**
 * Comments on a diff's lines, gathered while reading, then sent to the thread's agent in one
 * message: a plain follow-up, so it steers or queues as the composer's would.
 */
@Stable
class DiffComments {
    var list by mutableStateOf(listOf<DiffComment>())
        private set
    /** The line being commented on (its sheet is up). */
    var composing by mutableStateOf<DiffComment?>(null)

    fun comment(path: String, row: Int): DiffComment? = list.firstOrNull { it.path == path && it.row == row }

    /** Starts a comment on a line, or takes up the one it has. */
    fun compose(path: String, line: DiffLine) {
        composing = comment(path, line.id)
            ?: DiffComment(path, line.id, line.number, line.kind == DiffLine.Kind.Removed, line.text, "")
    }

    /** Keeps what was written, in the order of the file; nothing written takes the comment away. */
    fun save(comment: DiffComment) {
        val rest = list.filter { it.id != comment.id }
        list = if (comment.text.isBlank()) rest else (rest + comment).sortedWith(compareBy({ it.path }, { it.row }))
    }

    fun clear() {
        list = emptyList()
    }
}

/** Where a diff's lines take comments: null where there's no agent to send them to. */
val LocalDiffComments = compositionLocalOf<DiffComments?> { null }

/** Lets the diffs under it take comments: the sheet to write one, and the bar that sends them. */
@Composable
fun DiffCommenting(model: AppModel, key: String, onSent: () -> Unit, content: @Composable () -> Unit) {
    val comments = remember(key) { DiffComments() }
    val ui by model.ui.collectAsStateWithLifecycle()
    Column(Modifier.fillMaxSize()) {
        Box(Modifier.weight(1f)) {
            CompositionLocalProvider(LocalDiffComments provides comments) { content() }
        }
        AnimatedVisibility(
            comments.list.isNotEmpty(),
            enter = slideInVertically(tween(200)) { it } + fadeIn(tween(200)),
            exit = slideOutVertically(tween(200)) { it } + fadeOut(tween(200)),
        ) {
            val c = Trek.colors
            val hostId = key.substringBefore(':')
            val host = ui.hosts.firstOrNull { it.hostId == hostId }
            val thread = (ui.threads.firstOrNull { it.key == key } ?: ui.unlisted[key])?.thread
            val connected = host?.state is ConnectionState.Connected
            val agent = thread?.agent?.name?.ifEmpty { null } ?: "the agent"
            val notConnected = "${host?.name ?: "Your computer"} isn't connected."
            val n = comments.list.size
            var sending by remember { mutableStateOf(false) }
            Row(
                Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).testTag("comments-bar"),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                GlassCircle(R.drawable.ic_xmark, "Discard the comments", { comments.clear() }, factor = 13f / BarSymbol * 1.2f)
                val source = remember { MutableInteractionSource() }
                Box(
                    Modifier.weight(1f).height(48.dp).pressable(source).clip(CircleShape)
                        .background(if (connected) c.ember else c.muted.copy(alpha = 0.2f))
                        .clickable(source, null, enabled = connected && !sending, role = Role.Button) {
                            DiffComment.heldBack(thread)?.let { why ->
                                model.git.show(key, why, error = true)
                                return@clickable
                            }
                            val working = thread?.runState == RunState.WORKING
                            sending = true
                            // Kept until the computer takes them: a refusal leaves them here to send again.
                            model.git.sendComments(key, DiffComment.message(comments.list), if (working) host?.followUp else null, agent) { failed ->
                                sending = false
                                if (failed == null) {
                                    comments.clear()
                                    onSent()
                                }
                            }
                        }
                        .testTag("send-comments"),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        if (connected) "Send $n comment${if (n == 1) "" else "s"} to $agent" else notConnected,
                        style = TrekType.subheadline.copy(fontWeight = FontWeight.SemiBold), color = if (connected) c.onEmber else c.muted,
                        maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(horizontal = 14.dp),
                    )
                }
            }
        }
    }
    comments.composing?.let { start ->
        LineCommentSheet(start, onDone = { comments.save(it) }, onDismiss = { comments.composing = null })
    }
}

/** Writing a comment on one line: the line, and the field. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun LineCommentSheet(start: DiffComment, onDone: (DiffComment) -> Unit, onDismiss: () -> Unit) {
    val c = Trek.colors
    var text by remember(start.id) { mutableStateOf(start.text) }
    val file = start.path.substringAfterLast('/')
    val title = start.number?.let { "$file:$it" } ?: file
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
    ModalBottomSheet(
        onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = c.window,
    ) {
        Box(Modifier.fillMaxWidth().heightIn(min = 260.dp).imePadding().testTag("line-comment")) {
            Column(
                Modifier.fillMaxWidth().padding(top = SheetBarRoom - 10.dp, start = 16.dp, end = 16.dp, bottom = 16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                val quote = start.quote.trim(' ', '\t')
                Text(
                    quote.ifEmpty { " " }, style = TrekType.mono(13f), color = c.text.copy(alpha = 0.85f), maxLines = 4, overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp))
                        .background((if (start.removed) c.deletions else c.text).copy(alpha = 0.08f)).padding(10.dp),
                )
                BasicTextField(
                    text, { text = it },
                    Modifier.fillMaxWidth().focusRequester(focus).semantics { contentDescription = "Your comment on $title" }.testTag("comment-field"),
                    textStyle = TrekType.body.copy(color = c.label), cursorBrush = SolidColor(c.text), minLines = 2, maxLines = 6,
                    decorationBox = { inner ->
                        Box {
                            if (text.isEmpty()) Text("What should change here?", style = TrekType.body, color = c.placeholder)
                            inner()
                        }
                    },
                )
            }
            SheetBar(
                title, under = false,
                leading = { GlassCircle(R.drawable.ic_xmark, "Cancel", onDismiss) },
                trailing = {
                    GlassCircle(R.drawable.ic_checkmark, "Keep the comment", {
                        onDone(start.copy(text = text))
                        onDismiss()
                    }, Modifier.testTag("keep-comment"))
                },
            )
        }
    }
}
