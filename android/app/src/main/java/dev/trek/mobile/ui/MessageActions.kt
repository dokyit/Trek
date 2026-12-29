package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.trek.mobile.model.Clock
import dev.trek.mobile.R
import dev.trek.mobile.model.Confirmation
import dev.trek.mobile.model.RowAction
import dev.trek.mobile.model.TurnRows
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.TurnPreview
import dev.trek.mobile.ui.cards.CardInk
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlin.math.roundToInt

/** "2:10 AM" and "2:36 AM · 5m 18s": the rows' times, in tabular figures. */
private val RowTime = TrekType.caption.copy(fontFeatureSettings = TrekType.tabular)

/** The icons' drawing factor: the copy symbol is wider than the rest. */
private fun factor(icon: Int) = if (icon == R.drawable.ic_doc_on_doc) 1.26f else 1.2f

/**
 * A small, muted icon button with a full-size tap target (48 by 48), for the rows under messages
 * and turns.
 */
@Composable
fun RowIconButton(
    icon: Int, label: String, disabled: Boolean = false, tag: String? = null, other: Pair<String, () -> Unit>? = null, onClick: () -> Unit,
) {
    Box(
        // Drawn at 36 by 32, as the iPhone's; a tap anywhere in 48 by 48 still reaches it.
        Modifier.minimumInteractiveComponentSize().width(36.dp).height(32.dp).alpha(if (disabled) 0.35f else 1f)
            .clickable(enabled = !disabled, role = Role.Button, onClick = onClick)
            .semantics {
                contentDescription = label
                // What a screen reader offers beside the tap.
                other?.let { (words, act) -> customActions = listOf(CustomAccessibilityAction(words) { act(); true }) }
            }
            .then(if (tag != null) Modifier.testTag(tag) else Modifier),
        contentAlignment = Alignment.Center,
    ) { RowIcon(icon) }
}

@Composable
private fun RowIcon(icon: Int) {
    Icon(painterResource(icon), null, tint = Trek.colors.muted, modifier = Modifier.size(sym(13f, factor(icon))))
}

/** One line of a row's menu. One with [lines] opens a menu of those, as an iPhone's does. */
data class MenuLine(val label: String, val icon: Int, val enabled: Boolean = true, val lines: List<Pair<String, () -> Unit>> = emptyList(), val action: () -> Unit = {})

/** A row icon that opens a menu, as the iPhone's `Menu` under a message. */
@Composable
fun RowMenu(icon: Int, label: String, lines: List<MenuLine>, disabled: Boolean = false, tag: String? = null) {
    val c = Trek.colors
    var open by remember { mutableStateOf(false) }
    // The line whose own menu is open, and where in this one it stands.
    var within by remember { mutableStateOf<MenuLine?>(null) }
    val from = remember { intArrayOf(0) }
    Box {
        RowIconButton(icon, label, disabled, tag) { within = null; open = true }
        AnchoredMenu(open, { open = false }) {
            NestedMenu(within != null, { from[0] }, onBack = { within = null }, sub = {
                // Kept while it folds away.
                val shown = remember { within } ?: return@NestedMenu
                MenuHeading(shown.label, shown.icon) { within = null }
                // As the line is now: a turn that starts meanwhile closes these too.
                val enabled = lines.firstOrNull { it.label == shown.label }?.enabled == true
                for ((words, run) in shown.lines) MenuRow(words, enabled = enabled) { open = false; run() }
            }) {
                for (l in lines) MenuRow(
                    l.label, l.icon, ahead = l.lines.isNotEmpty(), enabled = l.enabled,
                    modifier = if (l.lines.isEmpty()) Modifier else Modifier.testTag("menu-models").onPlaced { from[0] = it.positionInParent().y.roundToInt() },
                ) { if (l.lines.isEmpty()) { open = false; l.action() } else within = l }
            }
        }
    }
}

/**
 * Under each turn: copy the response, quote words of it, when it finished and how long it took,
 * then retry, and a menu with undo, fork and retry with another model. An earlier turn keeps retry
 * in the menu too, so the transcript stays quiet.
 */
@Composable
fun TurnActions(
    end: String, secs: Int?, at: Long?, latest: Boolean, busy: Boolean, models: List<ModelOption>,
    act: (RowAction) -> Unit, modifier: Modifier = Modifier,
) {
    val c = Trek.colors
    val finished: @Composable (Modifier) -> Unit = { m ->
        if (at != null || secs != null) {
            val words = listOfNotNull(at?.let { TurnRows.clock(it) }, secs?.let { Clock.duration(it.toLong()) }).joinToString(" · ")
            Text(
                words, style = RowTime, color = c.muted.copy(alpha = 0.85f), maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = m.semantics {
                    contentDescription = "Finished" + (at?.let { " at ${TurnRows.clock(it)}" } ?: "") + (secs?.let { ", worked for ${Clock.duration(it.toLong())}" } ?: "")
                },
            )
        }
    }
    val copy: @Composable () -> Unit = {
        RowIconButton(
            R.drawable.ic_doc_on_doc, "Copy response", tag = "copy-response",
            other = "Select text" to { act(RowAction.SelectResponse(end)) },
        ) { act(RowAction.CopyResponse(end)) }
        RowIconButton(TrekSymbol.quote, "Quote part of the response", tag = "quote") { act(RowAction.QuoteResponse(end)) }
    }
    // At large type, when it finished goes on a line of its own: beside the buttons, it pushed them off the side.
    if (TrekType.scale >= 1.3f) {
        Column(modifier.fillMaxWidth().testTag("turn-actions")) {
            finished(Modifier.padding(start = 8.dp))
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                copy()
                Spacer(Modifier.weight(1f))
                TurnButtons(end, latest, busy, models, act)
            }
        }
    } else {
        Row(modifier.fillMaxWidth().testTag("turn-actions"), verticalAlignment = Alignment.CenterVertically) {
            // The first and last icons stand near the text's edges, their targets past them. The
            // buttons have their room first: a long date is cut short, never one of them.
            Row(Modifier.weight(1f).offset(x = -EDGE), verticalAlignment = Alignment.CenterVertically) {
                copy()
                finished(Modifier)
                Box(Modifier.weight(1f).padding(horizontal = 8.dp).height(0.5.dp).background(c.border))
            }
            Row(Modifier.offset(x = EDGE)) { TurnButtons(end, latest, busy, models, act) }
        }
    }
}

/** How far past the text a row's outer targets reach. */
private val EDGE = 6.dp

/** Retry under the latest turn; the rest, and all of an earlier turn's, in a menu. */
@Composable
private fun TurnButtons(end: String, latest: Boolean, busy: Boolean, models: List<ModelOption>, act: (RowAction) -> Unit) {
    val undo = MenuLine("Undo this turn", TrekSymbol.undo, !busy) { act(RowAction.Undo(end)) }
    val retry = MenuLine("Retry", TrekSymbol.retry, !busy) { act(RowAction.Retry(end, null)) }
    val fork = MenuLine("Fork from here", TrekSymbol.fork) { act(RowAction.Fork(end)) }
    val retryWith = MenuLine("Retry with", TrekSymbol.models, !busy, models.map { m -> m.label.ifEmpty { m.id } to { act(RowAction.Retry(end, m)) } })
    if (latest) RowIconButton(TrekSymbol.retry, "Retry", busy, tag = "retry") { act(RowAction.Retry(end, null)) }
    RowMenu(R.drawable.ic_ellipsis, "Turn actions", listOfNotNull(undo, retry.takeUnless { latest }, fork, retryWith.takeIf { models.isNotEmpty() }), tag = "turn-menu")
}

/** Under a turn that restated what it was asked: "Is that what you meant?" with its two answers. */
@Composable
fun RestateCheckRow(yes: () -> Unit, no: () -> Unit) {
    val c = Trek.colors
    Row(
        Modifier.fillMaxWidth().padding(top = 2.dp).testTag("restate-check"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            "Is that what you meant?", style = TrekType.footnote, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        Box(
            Modifier.minimumInteractiveComponentSize().heightIn(min = 32.dp).clip(CircleShape).background(c.text.copy(alpha = 0.06f))
                .clickable(role = Role.Button, onClick = no).padding(horizontal = 10.dp).testTag("restate-no"),
            contentAlignment = Alignment.Center,
        ) { Text("Not quite…", style = TrekType.footnote.copy(fontWeight = FontWeight.Medium), color = c.text, maxLines = 1) }
        Box(
            Modifier.minimumInteractiveComponentSize().heightIn(min = 32.dp).clip(CircleShape).background(CardInk.button)
                .clickable(role = Role.Button, onClick = yes).padding(horizontal = 12.dp)
                .semantics { contentDescription = "That's right, go ahead" }.testTag("restate-yes"),
            contentAlignment = Alignment.Center,
        ) { Text("Go ahead", style = TrekType.footnote.copy(fontWeight = FontWeight.SemiBold), color = CardInk.onButton, maxLines = 1) }
    }
}

/**
 * Under each of the user's messages, as on the computer: when it was sent, edit (rewind, then
 * change it in the composer), rewind, fork, and copy. The latest message's are out; earlier ones
 * keep theirs in a menu beside copy. An aside (a command Trek answered) has only copy.
 */
@Composable
fun MessageActions(item: String, text: String, at: Long?, latest: Boolean, busy: Boolean, aside: Boolean, act: (RowAction) -> Unit) {
    val c = Trek.colors
    // Out to the bubble's edge: the last icon's glyph lines up with it, its tap target past it.
    Row(Modifier.offset(x = 14.dp).testTag("message-actions"), verticalAlignment = Alignment.CenterVertically) {
        if (at != null) {
            val clock = TurnRows.clock(at)
            Text(
                clock, style = RowTime, color = c.muted.copy(alpha = 0.85f), maxLines = 1,
                modifier = Modifier.padding(end = 4.dp).semantics { contentDescription = "Sent at $clock" },
            )
        }
        val edit = MenuLine("Edit", TrekSymbol.rename, !busy) { act(RowAction.Rewind(item, edit = true)) }
        val rewind = MenuLine("Rewind to here", TrekSymbol.rewind, !busy) { act(RowAction.Rewind(item, edit = false)) }
        val fork = MenuLine("Fork from here", TrekSymbol.fork) { act(RowAction.Fork(item)) }
        when {
            aside -> Unit
            latest -> {
                RowIconButton(TrekSymbol.rename, "Edit", busy, tag = "edit") { edit.action() }
                RowIconButton(TrekSymbol.rewind, "Rewind to here", busy, tag = "rewind") { rewind.action() }
                RowIconButton(TrekSymbol.fork, "Fork from here", tag = "fork-message") { fork.action() }
            }
            else -> RowMenu(R.drawable.ic_ellipsis, "Message actions", listOf(edit, rewind, fork), tag = "message-menu")
        }
        RowIconButton(R.drawable.ic_doc_on_doc, "Copy message", tag = "copy-message") { act(RowAction.Copy(text)) }
    }
}

/**
 * Undo, retry or rewind, asked first. A computer that lists what restoring puts back
 * (`turn_preview`) gets the confirmation card: what leaves the conversation, and the files with
 * what happens to each, under "Also restore files". Otherwise a plain question with both ways.
 */
@Composable
fun ConfirmTurn(
    c: Confirmation, previews: Boolean, agentName: String,
    preview: suspend () -> TurnPreview, run: (restoreFiles: Boolean) -> Unit, onDismiss: () -> Unit,
) {
    if (previews) ConfirmSheet(c, agentName, preview, run, onDismiss) else {
        val k = Trek.colors
        AlertDialog(
            onDismissRequest = onDismiss, containerColor = k.raised,
            title = { Text(c.title, style = TrekType.headline, color = k.text) },
            text = { Text(c.message, style = TrekType.subheadline, color = k.muted) },
            confirmButton = {
                Column(horizontalAlignment = Alignment.End) {
                    TextButton({ onDismiss(); run(true) }, Modifier.testTag("confirm-restore")) { Text("${c.verb} and restore files", color = k.danger, style = TrekType.body) }
                    TextButton({ onDismiss(); run(false) }, Modifier.testTag("confirm-keep")) { Text("${c.verb}, keep files", color = k.text, style = TrekType.body) }
                    TextButton(onDismiss) { Text("Cancel", color = k.text, style = TrekType.inter(17f, FontWeight.SemiBold)) }
                }
            },
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ConfirmSheet(
    c: Confirmation, agentName: String, load: suspend () -> TurnPreview, run: (Boolean) -> Unit, onDismiss: () -> Unit,
) {
    val k = Trek.colors
    var preview by remember(c) { mutableStateOf<TurnPreview?>(null) }
    var failed by remember(c) { mutableStateOf<String?>(null) }
    var restore by remember(c) { mutableStateOf(true) }
    LaunchedEffect(c) {
        try {
            val p = load()
            preview = p
            restore = !p.files.isNullOrEmpty()
        } catch (e: RequestFailed) {
            failed = e.message ?: "The computer didn't say which files changed."
        }
    }
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = k.raised) {
        Column(
            Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 24.dp).testTag("confirm-sheet"),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Text(c.title, style = TrekType.title3, color = k.text)
            val body = c.message + if (preview?.recap == true) " $agentName can't take its own session back to this point, so it continues in a new one with a recap." else ""
            Text(body, style = TrekType.subheadline, color = k.muted)
            val p = preview
            when {
                p != null && p.files == null -> Note(p.unavailable ?: "Trek has no checkpoint for this point: the files stay as they are.")
                p != null && p.files.isNullOrEmpty() -> Note("Nothing to put back: the files these turns changed are as they were.")
                p != null -> Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    val list = p.files.orEmpty()
                    Row(
                        Modifier.toggleable(restore, role = Role.Checkbox) { restore = it }.testTag("restore-files"),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Icon(
                            painterResource(if (restore) R.drawable.ic_checkmark_square_fill else R.drawable.ic_square), null,
                            tint = if (restore) k.accent else k.muted, modifier = Modifier.size(sym(18f)),
                        )
                        Text("Also restore files", style = TrekType.inter(15f, FontWeight.Medium), color = k.text)
                    }
                    Column(Modifier.padding(start = 28.dp).alpha(if (restore) 1f else 0.5f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        for (f in list.take(SHOWN)) Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(f.path, style = TrekType.mono(12f), color = k.text, maxLines = 1, overflow = TextOverflow.StartEllipsis, modifier = Modifier.weight(1f))
                            Spacer(Modifier.width(6.dp))
                            Text(f.verb, style = TrekType.caption, color = k.muted, maxLines = 1)
                        }
                        if (list.size > SHOWN) Text("and ${list.size - SHOWN} more", style = TrekType.caption, color = k.muted)
                    }
                }
                failed != null -> Note(failed!!)
                else -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Spinner(14.dp, k.muted)
                    Text("Checking which files changed…", style = TrekType.footnote, color = k.muted)
                }
            }
            Row(Modifier.padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                val shape = RoundedCornerShape(12.dp)
                Box(
                    Modifier.weight(1f).height(46.dp).clip(shape).background(k.text.copy(alpha = 0.08f))
                        .clickable(role = Role.Button, onClick = onDismiss).testTag("confirm-cancel"),
                    contentAlignment = Alignment.Center,
                ) { Text("Cancel", style = TrekType.inter(17f, FontWeight.Medium), color = k.text) }
                val ready = preview != null || failed != null
                Box(
                    Modifier.weight(1f).height(46.dp).clip(shape).background(if (ready) k.danger else k.danger.copy(alpha = 0.4f))
                        .clickable(enabled = ready, role = Role.Button) {
                            val keep = restore && !preview?.files.isNullOrEmpty()
                            onDismiss()
                            run(keep)
                        }.testTag("confirm-run"),
                    contentAlignment = Alignment.Center,
                ) { Text(c.verb, style = TrekType.inter(17f, FontWeight.SemiBold), color = androidx.compose.ui.graphics.Color.White) }
            }
        }
    }
}

@Composable
private fun Note(text: String) = Text(text, style = TrekType.footnote, color = Trek.colors.muted)

/** The most files the confirmation lists; the rest are counted. */
private const val SHOWN = 8
