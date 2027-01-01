package dev.trek.mobile.ui

import androidx.compose.ui.draw.drawBehind
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.ui.layout.Layout
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.trek.mobile.model.Clock
import dev.trek.mobile.R
import dev.trek.mobile.model.Block
import dev.trek.mobile.model.StepWords
import dev.trek.mobile.proto.ChangedFile
import dev.trek.mobile.proto.ContextUse
import dev.trek.mobile.proto.Cost
import dev.trek.mobile.proto.Item
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/** How many of a run's newest steps show when it opens; "Show earlier" adds 200 at a time. */
private const val SHOWN_AT_FIRST = 40

/**
 * A run of the agent's steps, folded to one line ("Thought once · edited 2 files") that opens to
 * the steps themselves, as on the iPhone. `open` is the reader's choice, or null for the default.
 */
@Composable
fun StepsRow(block: Block.Steps, open: Boolean, output: @Composable (Item) -> Unit = {}, onToggle: () -> Unit) {
    val c = Trek.colors
    val turn by animateFloatAsState(if (open) 90f else 0f, tween(220), label = "chevron")
    Column(Modifier.fillMaxWidth().testTag("steps")) {
        Row(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).testTag("toggle-steps").clickable(role = Role.Button, onClick = onToggle)
                .semantics { stateDescription = if (open) "Expanded" else "Collapsed" }.padding(vertical = 2.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Icon(
                painterResource(R.drawable.ic_chevron_right), null, tint = c.muted,
                modifier = Modifier.size(sym(11f)).rotate(turn),
            )
            val words = buildAnnotatedString {
                append(block.summary)
                if (block.failed > 0) {
                    append(" · ")
                    withStyle(SpanStyle(color = c.failed)) { append("${block.failed} failed") }
                }
            }
            val shimmer = if (block.running && !reduceMotion()) {
                val t = rememberInfiniteTransition(label = "shimmer")
                t.animateFloat(1f, 0.45f, infiniteRepeatable(tween(900, easing = LinearEasing), RepeatMode.Reverse), label = "a").value
            } else 1f
            Text(words, style = TrekType.subheadline, color = c.muted, modifier = Modifier.graphicsLayer { alpha = shimmer })
        }
        if (open) {
            var shown by remember(block.id) { mutableStateOf(SHOWN_AT_FIRST) }
            val hidden = (block.items.size - shown).coerceAtLeast(0)
            // The line down the side is drawn, not measured: a chart in a step can't say its height ahead.
            Box(Modifier.padding(start = 6.dp, top = 8.dp)) {
                Column(
                    Modifier.drawBehind {
                        val inset = 6.dp.toPx()
                        drawRect(c.border, Offset(0f, inset), Size(1.dp.toPx(), (size.height - 2 * inset).coerceAtLeast(0f)))
                    },
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    if (hidden > 0) {
                        Text(
                            if (hidden > 200) "Show 200 earlier · $hidden in all" else "Show $hidden earlier",
                            style = TrekType.footnote, color = c.emberInk,
                            modifier = Modifier.padding(start = 19.dp).clickable(role = Role.Button) { shown += 200 }.padding(vertical = 5.dp),
                        )
                    }
                    for (item in block.items.takeLast(shown)) StepRow(item, output)
                }
            }
        }
    }
}

/** One step in an open run: its mark, what it did, and how it went; a tap opens its detail. */
@Composable
internal fun StepRow(item: Item, output: @Composable (Item) -> Unit = {}) {
    val c = Trek.colors
    val more = StepWords.hasMore(item)
    var open by remember(item.id) { mutableStateOf(false) }
    val failed = !item.interrupted && (item.status == "failed" || item.status == "denied")
    val running = item.kind == "tool" && !item.interrupted && item.status == "running"
    val tint = when {
        failed -> c.failed
        running -> c.working
        else -> c.muted
    }
    Column {
        Row(
            Modifier.fillMaxWidth().then(if (more) Modifier.testTag("step-${item.id}").clickable(role = Role.Button) { open = !open } else Modifier).padding(vertical = 5.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.width(10.dp).height(1.dp).background(c.border))
            Spacer(Modifier.width(9.dp))
            Box(Modifier.size(22.dp), contentAlignment = Alignment.Center) {
                Icon(painterResource(stepIcon(item)), null, tint = tint, modifier = Modifier.requiredSize(sym(13f)))
            }
            Spacer(Modifier.width(6.dp))
            Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                if (item.kind == "reasoning") {
                    Text("Thought process", style = TrekType.subheadline, color = c.muted)
                } else {
                    Text(StepWords.verb(item), style = TrekType.subheadline, color = c.muted)
                    val detail = item.detail.orEmpty()
                    if (StepWords.isFile(item)) FileChip(detail, item.added ?: 0, item.removed ?: 0)
                    else if (detail.isNotEmpty()) Text(
                        detail, style = TrekType.mono(13.5f), color = c.text.copy(alpha = 0.85f), maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            Box(Modifier.size(18.dp), contentAlignment = Alignment.Center) {
                when {
                    item.interrupted -> Icon(painterResource(TrekSymbol.failed), "Interrupted", tint = c.muted, modifier = Modifier.size(sym(11f)))
                    running -> Spinner(c.working, Modifier.size(15.dp))
                    failed -> Icon(painterResource(TrekSymbol.failed), "Failed", tint = c.failed, modifier = Modifier.size(sym(11f)))
                    item.kind == "tool" -> Icon(painterResource(R.drawable.ic_checkmark), "Done", tint = c.muted.copy(alpha = 0.7f), modifier = Modifier.size(sym(11f)))
                }
            }
        }
        if (open) Column(Modifier.padding(start = 41.dp, bottom = 6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            if (item.kind == "reasoning") {
                Markdown(item.text.orEmpty(), color = c.muted, size = 15f, live = item.streaming == true)
            } else {
                val detail = item.detail.orEmpty()
                if (detail.length > 38 || item.tool == "command") Text(detail, style = TrekType.mono(12f), color = c.text.copy(alpha = 0.85f))
                item.output?.takeIf { it.isNotEmpty() }?.let { out ->
                    val shape = RoundedCornerShape(Trek.corner(10f))
                    Box(Modifier.fillMaxWidth().clip(shape).background(c.surface).border(0.5.dp, c.border, shape)) {
                        Text(
                            out, style = TrekType.mono(11.5f), color = if (failed) c.failed else c.muted, softWrap = false,
                            modifier = Modifier.horizontalScroll(rememberScrollState()).padding(10.dp),
                        )
                    }
                }
                output(item)
            }
        }
    }
}

/** A step's symbol, as the iPhone's `StepRow.symbol` picks it. */
private fun stepIcon(item: Item): Int = if (item.kind == "reasoning") TrekSymbol.thought else when (item.tool) {
    "command" -> TrekSymbol.command
    "read" -> TrekSymbol.read
    "edit" -> TrekSymbol.edit
    "search" -> TrekSymbol.search
    "web" -> TrekSymbol.web
    "agent" -> TrekSymbol.subAgents
    else -> TrekSymbol.tool
}


/**
 * A sub-agent the agent sent out (the iPhone's `SubAgentCallRow`): its agent's logo with a state
 * dot on its corner, what it was asked, the computer's words for where it stands, and how long it
 * has worked. With [onOpen], a tap opens it: its thread, or what it's doing.
 */
@Composable
fun SubAgentRow(item: Item, onOpen: (() -> Unit)? = null) {
    val c = Trek.colors
    val link = item.sub_agent ?: return
    val live = link.state == "running" || link.state == "needs_you"
    val now = if (live && link.since != null) rememberNow() else 0L
    val time = when {
        live && link.since != null -> Clock.duration(((now - link.since) / 1000).coerceAtLeast(0))
        else -> link.took_secs?.let { Clock.duration(it.toLong()) }
    }
    val detail = link.detail?.trim()?.ifEmpty { null } ?: subAgentLabel(link.state)
    val label = link.label.ifEmpty { "Sub-agent" }
    val opens = onOpen != null
    val shape = RoundedCornerShape(14.dp)
    Row(
        Modifier.fillMaxWidth().clip(shape).background(c.text.copy(alpha = 0.04f)).border(0.75.dp, c.border, shape)
            .then(
                if (opens) Modifier.clickable(role = Role.Button, onClickLabel = if (link.thread_id != null) "Open its thread" else "Show what it's doing") { onOpen?.invoke() }
                else Modifier,
            )
            .clearAndSetSemantics {
                contentDescription = "Sub-agent $label. $detail"
                if (opens) role = Role.Button
            }
            .padding(horizontal = 12.dp, vertical = 10.dp)
            .testTag("subagent-row"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(11.dp),
    ) {
        Box {
            AgentLogo(link.agent?.logo ?: link.agent?.key.orEmpty(), 26.dp)
            Box(
                Modifier.align(Alignment.BottomEnd).offset(4.dp, 4.dp).clip(CircleShape).background(c.window).padding(2.dp),
                contentAlignment = Alignment.Center,
            ) {
                val tint = subAgentColor(link.state)
                if (link.state == "running") Breathing(tint, Modifier.size(9.dp))
                else Box(Modifier.size(9.dp).clip(CircleShape).background(tint))
            }
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(label, style = TrekType.subheadline.copy(fontWeight = FontWeight.Medium), color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                detail, style = TrekType.footnote, color = if (link.state == "failed") c.failed else c.muted,
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
        if (time != null) Text(time, style = TrekType.footnote.copy(fontFeatureSettings = TrekType.tabular), color = c.muted, maxLines = 1)
        if (opens) Icon(painterResource(R.drawable.ic_chevron_right), null, tint = c.muted, modifier = Modifier.size(sym(12f)))
    }
}

/**
 * A file in a chip of its type's colour (`file_icon::chip`): its icon, then its name in a shade of
 * the colour, on a wash of it with a rim, and the lines it added and removed. What tool rows show
 * for the files they touched.
 */
@Composable
fun FileChip(path: String, added: Int, removed: Int, modifier: Modifier = Modifier, size: Float = 12.5f) {
    val tint = fileTint(path)
    val name = path.trimEnd('/').substringAfterLast('/') + if (path.endsWith("/")) "/" else ""
    val shape = RoundedCornerShape((size * 0.48f).dp)
    Row(
        modifier.heightIn(min = (size * 1.85f).dp).clip(shape).background(tint.fill).border(0.75.dp, tint.edge, shape)
            .padding(start = (size * 0.38f).dp, end = (size * 0.6f).dp)
            .semantics(mergeDescendants = true) { contentDescription = "$path, $added added, $removed removed" },
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy((size * 0.4f).dp),
    ) {
        FileBadge(path, (size * 1.1f).dp)
        Text(
            name, style = TrekType.mono(size, FontWeight.Medium), color = tint.ink,
            maxLines = 1, overflow = TextOverflow.MiddleEllipsis, modifier = Modifier.weight(1f, fill = false),
        )
        if (added + removed > 0) Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            Text("+$added", style = TrekType.mono(size * 0.88f, FontWeight.Medium), color = Trek.colors.additions)
            Text("−$removed", style = TrekType.mono(size * 0.88f, FontWeight.Medium), color = Trek.colors.deletions)
        }
    }
}

/**
 * The card under a finished turn when it changed files (the iPhone's `ChangesCard`): "CHANGED
 * FILES (3) · +54 / −5" with Collapse all and View diff, then the files grouped by folder, each
 * with its type's icon and the lines it gained and lost. With [onOpen], a file's row opens its
 * diff, and View diff the list of them (null).
 *
 * Past the first few comes "Show 12 more". The card is one row of the transcript, so it keeps to a
 * few rows of its own: with more files than [CHANGES_IN_CARD], the rest are in the list.
 */
@Composable
fun ChangesCard(files: List<ChangedFile>, project: String? = null, onOpen: ((String?) -> Unit)? = null) {
    if (files.isEmpty()) return
    val c = Trek.colors
    val shape = RoundedCornerShape(14.dp)
    val added = files.sumOf { it.added }
    val removed = files.sumOf { it.removed }
    val groups = remember(files) { changeFolders(files) }
    val rootName = project ?: "Project"
    var folded by remember { mutableStateOf(setOf<String>()) }
    val allFolded = groups.all { it.first in folded }
    var showsAll by rememberSaveable { mutableStateOf(false) }
    val fits = files.size <= CHANGES_IN_CARD
    val shown = if (showsAll && fits) groups.map { ListedFolder(it.first, it.second.size, if (it.first in folded) emptyList() else it.second) }
        else firstChanges(groups, folded)
    val hidden = files.size - shown.sumOf { if (it.dir in folded) it.count else it.files.size }
    Column(
        Modifier.fillMaxWidth().clip(shape).background(c.text.copy(alpha = 0.025f)).border(0.75.dp, c.text.copy(alpha = 0.10f), shape).testTag("changes"),
    ) {
        Row(Modifier.fillMaxWidth().heightIn(min = 40.dp).padding(start = 12.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                Text(
                    "CHANGED FILES (${files.size})", style = TrekType.inter(12f, FontWeight.Medium).copy(letterSpacing = 0.3.sp),
                    color = c.muted, maxLines = 1,
                )
                if (added + removed > 0) {
                    Text("·", style = TrekType.inter(12f, FontWeight.Medium), color = c.muted)
                    LineCounts(added, removed, quiet = false)
                }
            }
            Spacer(Modifier.weight(1f).widthIn(min = 4.dp))
            val onViewDiff = onOpen?.let { open -> { open(null) } }
            // The buttons keep their words when there's room for them, and are icons when not.
            WideOrNarrow(
                wide = { HeaderButtons(allFolded, labelled = true, onFold = { folded = if (allFolded) emptySet() else groups.map { it.first }.toSet() }, onViewDiff) },
                narrow = { HeaderButtons(allFolded, labelled = false, onFold = { folded = if (allFolded) emptySet() else groups.map { it.first }.toSet() }, onViewDiff) },
            )
        }
        HorizontalDivider(thickness = 0.5.dp, color = c.text.copy(alpha = 0.07f))
        Column(Modifier.padding(4.dp)) {
            for ((dir, count, list) in shown) {
                val open = dir !in folded
                val label = dir.ifEmpty { rootName }
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 32.dp)
                        .clickable(role = Role.Button) { folded = if (open) folded + dir else folded - dir }
                        .clearAndSetSemantics {
                            contentDescription = "$label, $count file${if (count == 1) "" else "s"}, ${if (open) "open" else "folded"}"
                            role = Role.Button
                        }
                        .padding(horizontal = 8.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Box(Modifier.width(12.dp), contentAlignment = Alignment.Center) {
                        Icon(
                            painterResource(R.drawable.ic_chevron_right), null, tint = c.muted,
                            modifier = Modifier.size(sym(9f)).rotate(if (open) 90f else 0f),
                        )
                    }
                    FolderIcon(label, open, 15.dp)
                    Text(
                        label, style = TrekType.footnote, color = c.muted, maxLines = 1, overflow = TextOverflow.MiddleEllipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    if (!open) Text("$count", style = TrekType.footnote, color = c.muted.copy(alpha = 0.7f))
                }
                for (f in list) ChangedRow(f, onOpen)
            }
            if (hidden > 0 || (showsAll && fits && files.size > CHANGES_SHOWN)) Text(
                if (hidden > 0) "Show $hidden more" else "Show less", style = TrekType.footnote, color = c.muted, maxLines = 1,
                modifier = Modifier.fillMaxWidth().testTag("changes-more")
                    .then(
                        when {
                            fits -> Modifier.clickable(role = Role.Button) { showsAll = !showsAll }
                            onOpen != null -> Modifier.clickable(onClickLabel = "View diff", role = Role.Button) { onOpen(null) }
                            else -> Modifier
                        },
                    )
                    .heightIn(min = 32.dp).wrapContentHeight().padding(horizontal = 8.dp),
            )
        }
    }
}

/** Files, and folders, a changes card lists before "Show N more" (the Mac's `changes_card::SHOWN`). */
internal const val CHANGES_SHOWN = 8

/** The most files a changes card draws when asked for the rest. */
internal const val CHANGES_IN_CARD = 60

/** A folder as a changes card lists it: how many files it holds, and the ones drawn under it. */
internal data class ListedFolder(val dir: String, val count: Int, val files: List<ChangedFile>)

/** The first few files in the card's order, under their folders, and no more folders than that either. */
internal fun firstChanges(groups: List<Pair<String, List<ChangedFile>>>, folded: Set<String>): List<ListedFolder> {
    val out = mutableListOf<ListedFolder>()
    var room = CHANGES_SHOWN
    for ((dir, files) in groups.take(CHANGES_SHOWN)) {
        if (room == 0) break
        val drawn = if (dir in folded) emptyList() else files.take(room)
        room -= drawn.size
        out.add(ListedFolder(dir, files.size, drawn))
    }
    return out
}

/** The top folder's own files first, then the folders by path (`changes_card::folders`). */
internal fun changeFolders(files: List<ChangedFile>): List<Pair<String, List<ChangedFile>>> =
    files.groupBy { it.path.substringBeforeLast('/', "") }.toList()
        .sortedWith(compareBy<Pair<String, List<ChangedFile>>> { it.first.isNotEmpty() }.thenBy { it.first })

/** Collapse all (or Expand all) and View diff: with their words, or as icons where there's no room. */
@Composable
private fun HeaderButtons(allFolded: Boolean, labelled: Boolean, onFold: () -> Unit, onViewDiff: (() -> Unit)?) {
    Row(horizontalArrangement = Arrangement.spacedBy(if (labelled) 2.dp else 0.dp)) {
        HeaderButton(
            if (allFolded) "Expand all" else "Collapse all",
            if (allFolded) TrekSymbol.expand else TrekSymbol.compact,
            labelled, onFold,
        )
        onViewDiff?.let { HeaderButton("View diff", TrekSymbol.diff, labelled, it, Modifier.testTag("view-diff")) }
    }
}

@Composable
private fun HeaderButton(title: String, icon: Int, labelled: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val ink = Trek.colors.text.copy(alpha = 0.85f)
    Row(
        modifier.heightIn(min = 34.dp).widthIn(min = 34.dp).clickable(role = Role.Button, onClick = onClick)
            .clearAndSetSemantics { contentDescription = title; role = Role.Button }
            .padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally),
    ) {
        Icon(painterResource(icon), null, tint = ink, modifier = Modifier.size(sym(11f)))
        if (labelled) Text(title, style = TrekType.inter(12f, FontWeight.SemiBold), color = ink, maxLines = 1)
    }
}

/** `wide` when it fits in the width there is, else `narrow` (SwiftUI's `ViewThatFits`). */
@Composable
private fun WideOrNarrow(wide: @Composable () -> Unit, narrow: @Composable () -> Unit) {
    // Both are laid out, but a screen reader must only find the one that shows.
    var wideShows by remember { mutableStateOf(true) }
    val silent = Modifier.clearAndSetSemantics {}
    Layout(contents = listOf({ Box(if (wideShows) Modifier else silent) { wide() } }, { Box(if (wideShows) silent else Modifier) { narrow() } })) { (w, n), constraints ->
        val loose = constraints.copy(minWidth = 0)
        val fits = w.first().maxIntrinsicWidth(androidx.compose.ui.unit.Constraints.Infinity) <= constraints.maxWidth
        wideShows = fits
        val p = (if (fits) w else n).first().measure(loose)
        layout(p.width, p.height) { p.place(0, 0) }
    }
}

@Composable
private fun ChangedRow(f: ChangedFile, onOpen: ((String?) -> Unit)?) {
    val c = Trek.colors
    val gone = f.status == "deleted"
    Row(
        Modifier.fillMaxWidth().heightIn(min = 34.dp)
            .then(if (onOpen != null) Modifier.testTag("changed-${f.path}").clickable(onClickLabel = "View diff") { onOpen(f.path) } else Modifier)
            .clearAndSetSemantics {
                contentDescription = spokenChange(f)
                if (onOpen != null) onClick("View diff") { onOpen(f.path); true }
            }
            .padding(start = 30.dp, end = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        FileBadge(f.path, 16.dp)
        // The name and its tag take what's left, so the counts line up at the right edge.
        Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(
                f.path.substringAfterLast('/'), style = TrekType.subheadline.copy(
                    textDecoration = if (gone) androidx.compose.ui.text.style.TextDecoration.LineThrough else null,
                ),
                color = if (gone) c.muted else c.text.copy(alpha = 0.92f), maxLines = 1, overflow = TextOverflow.MiddleEllipsis,
                modifier = Modifier.weight(1f, fill = false),
            )
            val tag: Pair<String, Color>? = when {
                f.status == "added" || f.status == "untracked" -> "new" to c.additions
                gone -> "deleted" to c.deletions
                f.status == "renamed" && f.from != null -> "from ${f.from.substringAfterLast('/')}" to c.muted
                else -> null
            }
            tag?.let { (words, color) ->
                Text(
                    words, style = TrekType.inter(11f, FontWeight.Medium), color = color, maxLines = 1, overflow = TextOverflow.MiddleEllipsis,
                    modifier = Modifier.clip(RoundedCornerShape(4.dp)).background(color.copy(alpha = 0.12f)).padding(horizontal = 5.dp, vertical = 1.5.dp),
                )
            }
        }
        if (f.binary) Text("binary", style = TrekType.mono(12f), color = c.muted, maxLines = 1) else LineCounts(f.added, f.removed)
    }
}

/** The row for TalkBack: "pairing.rs, new, 13 added, 0 removed". */
private fun spokenChange(f: ChangedFile): String {
    val parts = mutableListOf(f.path.substringAfterLast('/'))
    when (f.status) {
        "added", "untracked" -> parts.add("new")
        "deleted" -> parts.add("deleted")
        "renamed" -> f.from?.let { parts.add("renamed from ${it.substringAfterLast('/')}") }
    }
    parts.add(if (f.binary) "binary" else "${f.added} added, ${f.removed} removed")
    return parts.joinToString(", ")
}

/** How full the context is, as a ring: ink, then caution past 75%, red past 90%. */
@Composable
fun ContextRing(percent: Int, size: androidx.compose.ui.unit.Dp, line: androidx.compose.ui.unit.Dp) {
    val c = Trek.colors
    val color = when {
        percent >= 90 -> c.failed
        percent >= 75 -> c.caution
        else -> c.text.copy(alpha = 0.75f)
    }
    Canvas(Modifier.size(size)) {
        val w = line.toPx()
        val inset = w / 2
        val arc = Size(this.size.width - w, this.size.height - w)
        drawArc(c.text.copy(alpha = 0.14f), 0f, 360f, false, Offset(inset, inset), arc, style = Stroke(w))
        drawArc(color, -90f, 360f * percent.coerceIn(0, 100) / 100f, false, Offset(inset, inset), arc, style = Stroke(w, cap = StrokeCap.Round))
    }
}

/** Under the thread's title: how full its context is and what it costs; a tap says more. */
@Composable
fun ContextPill(context: ContextUse?, cost: Cost?, onClick: () -> Unit, modifier: Modifier = Modifier) {
    if (context == null && cost == null) return
    val c = Trek.colors
    Row(
        modifier.height(30.dp).glass(RoundedCornerShape(50)).clickable(role = Role.Button, onClick = onClick).padding(horizontal = 11.dp)
            .testTag("context-pill")
            .clearAndSetSemantics {
                contentDescription = listOfNotNull(
                    context?.let { "Context ${it.percent}% used" }, cost?.label?.ifEmpty { null }, cost?.cached,
                ).joinToString(", ")
                role = Role.Button
            },
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (context != null) {
            ContextRing(context.percent, 14.dp, 2.dp)
            Text(
                "${context.percent}%", style = TrekType.inter(13f, FontWeight.Medium),
                color = if (context.percent >= 90) c.failed else c.text,
            )
        }
        val label = cost?.label.orEmpty()
        val cached = cost?.cached
        val style = TrekType.inter(13f, FontWeight.Medium)
        if (context != null && label.isNotEmpty()) Text("·", style = style, color = c.muted.copy(alpha = 0.7f))
        val price: @Composable () -> Unit = {
            if (label.isNotEmpty()) Text(label, style = style, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (cached.isNullOrEmpty()) price() else WideOrNarrow(
            wide = {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    price()
                    if (label.isNotEmpty() || context != null) Text("·", style = style, color = c.muted.copy(alpha = 0.7f))
                    Text(cached, style = style, color = c.muted, maxLines = 1)
                }
            },
            narrow = price,
        )
    }
}

/** What the context pill opens: the tokens used of the window, what fills it ([parts]), then what the thread costs. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ContextSheet(context: ContextUse?, cost: Cost?, parts: (@Composable () -> Unit)? = null, onDismiss: () -> Unit) {
    val c = Trek.colors
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = c.raised) {
        Column(
            Modifier.verticalScroll(rememberScrollState()).padding(start = 22.dp, end = 22.dp, bottom = 28.dp).testTag("context-sheet"),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            if (context != null) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                ContextRing(context.percent, 34.dp, 3.dp)
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text("${context.percent}% context used", style = TrekType.headline, color = c.text)
                    Text(
                        "${StepWords.tokens(context.used)} of ${StepWords.tokens(context.window)} tokens",
                        style = TrekType.subheadline, color = c.muted,
                    )
                }
            }
            if (context != null) parts?.invoke()
            if (context != null && cost != null) HorizontalDivider(thickness = 0.5.dp, color = c.border)
            if (cost != null) Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(cost.label, style = TrekType.headline, color = c.text)
                val billing = when (cost.billing) {
                    "plan" -> "Covered by a plan" to R.drawable.ic_checkmark_seal
                    "metered" -> "Billed per token" to R.drawable.ic_creditcard
                    "local" -> "Runs on the computer: not billed" to TrekSymbol.computer
                    else -> null
                }
                billing?.let { (words, icon) ->
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Icon(painterResource(icon), null, tint = c.muted, modifier = Modifier.size(sym(15f)))
                        Text(words + (cost.plan?.let { " · $it" } ?: ""), style = TrekType.subheadline, color = c.text)
                    }
                }
                cost.detail?.let { Text(it, style = TrekType.footnote, color = c.muted) }
                cost.cached?.let { Text(it, style = TrekType.subheadline, color = c.text) }
                cost.cached_detail?.let { Text(it, style = TrekType.footnote, color = c.muted) }
            }
        }
    }
}
