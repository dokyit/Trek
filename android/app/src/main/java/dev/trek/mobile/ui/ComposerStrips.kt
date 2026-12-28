package dev.trek.mobile.ui

import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.trek.mobile.model.Clock
import dev.trek.mobile.R
import dev.trek.mobile.model.BackgroundWords
import dev.trek.mobile.model.QueueRows
import dev.trek.mobile.model.Quote
import dev.trek.mobile.proto.BackgroundOutput
import dev.trek.mobile.proto.BackgroundTask
import dev.trek.mobile.proto.Queued
import dev.trek.mobile.proto.Steer
import dev.trek.mobile.ui.integrations.WhileShown
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay

/** Messages already sent into this turn. Leave room for the prompt even during a long wait. */
@Composable
fun SteersStrip(steers: List<Steer>, onReadNow: (Steer) -> Unit) {
    if (steers.isEmpty()) return
    Column(
        Modifier.fillMaxWidth().heightIn(max = 156.dp).glass(RoundedCornerShape(22.dp))
            .testTag("steers-strip").verticalScroll(rememberScrollState()).padding(vertical = 4.dp),
    ) {
        steers.forEachIndexed { n, s ->
            FollowUpRow(n, QueueRows.preview(s.text, s.images), s.says, lines = 2, read = s.read, tag = "steer") {
                if (s.send_now) {
                    Box(
                        Modifier.heightIn(min = 44.dp)
                            .clickable(role = Role.Button, onClickLabel = "Stop what it's waiting for and have this read") { onReadNow(s) }
                            .padding(horizontal = 10.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text("Send now", style = TrekType.subheadline, fontWeight = FontWeight.Medium, color = Trek.colors.text)
                    }
                }
            }
        }
    }
}

@Composable
private fun FollowUpRow(
    index: Int, preview: String, caption: String, lines: Int, read: Boolean, tag: String,
    action: @Composable () -> Unit,
) {
    val c = Trek.colors
    if (index > 0) Box(Modifier.padding(start = 40.dp, end = 14.dp).fillMaxWidth().height(0.5.dp).background(c.text.copy(alpha = 0.12f)))
    Row(
        Modifier.heightIn(min = 44.dp).padding(start = 12.dp, end = 4.dp, top = 4.dp, bottom = 4.dp).testTag(tag),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(Modifier.width(18.dp), contentAlignment = Alignment.Center) {
            Icon(painterResource(if (read) R.drawable.ic_checkmark else TrekSymbol.paused), null, tint = c.muted, modifier = Modifier.size(sym(13f)))
        }
        Column(Modifier.weight(1f).semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(1.dp)) {
            Text(preview, style = TrekType.subheadline, color = c.text.copy(alpha = 0.9f), maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(caption, style = TrekType.caption, color = c.muted, maxLines = lines, overflow = TextOverflow.Ellipsis)
        }
        action()
    }
}

/**
 * Above the composer: the follow-ups the computer holds for this thread, after the running turn
 * or for its usage limit's reset. Each can be sent now, changed, or taken back to the composer;
 * one another thread's agent sent says whose it is, and isn't theirs to change.
 */
@Composable
fun QueuedStrip(
    queued: List<Queued>,
    canSendNow: Boolean,
    onSendNow: (Int, Queued) -> Unit,
    onEdit: (Int, Queued, String) -> Unit,
    onDontSend: (Int, Queued) -> Unit,
) {
    if (queued.isEmpty()) return
    var editing by remember { mutableStateOf<Pair<Int, Queued>?>(null) }
    Column(Modifier.fillMaxWidth().glass(RoundedCornerShape(22.dp)).padding(vertical = 4.dp).testTag("queued-strip")) {
        QueueRows.places(queued).forEachIndexed { n, (index, q) ->
            FollowUpRow(n, QueueRows.preview(q.text, q.images), QueueRows.caption(q), lines = 1, read = false, tag = "queued") {
                QueuedMenu(
                    q, canSendNow,
                    sendNow = { onSendNow(index, q) },
                    edit = { editing = index to q },
                    dontSend = { onDontSend(index, q) },
                )
            }
        }
    }
    editing?.let { (index, q) ->
        EditQueued(q, onDismiss = { editing = null }) { text -> onEdit(index, q, text) }
    }
}

/** A queued message's "…": as the iPhone's menu reads opening upward from the composer, Don't send first. */
@Composable
private fun QueuedMenu(q: Queued, canSendNow: Boolean, sendNow: () -> Unit, edit: () -> Unit, dontSend: () -> Unit) {
    val c = Trek.colors
    var open by remember { mutableStateOf(false) }
    Box {
        Box(
            Modifier.size(36.dp).clickable(role = Role.Button) { open = true }
                .semantics { contentDescription = "Actions for “${QueueRows.preview(q.text, q.images)}”" }.testTag("queued-menu"),
            contentAlignment = Alignment.Center,
        ) { Icon(painterResource(R.drawable.ic_ellipsis), null, tint = c.muted, modifier = Modifier.size(sym(14f))) }
        DropdownMenu(open, { open = false }, shape = RoundedCornerShape(16.dp), containerColor = c.raised) {
            QueuedLine("Don't send", R.drawable.ic_xmark, "queued-dont-send") { open = false; dontSend() }
            if (q.from == null) QueuedLine("Edit", TrekSymbol.rename, "queued-edit") { open = false; edit() }
            if (!q.reset && canSendNow) QueuedLine("Send now", TrekSymbol.send, "queued-send-now") { open = false; sendNow() }
        }
    }
}

@Composable
private fun QueuedLine(label: String, icon: Int, tag: String, onClick: () -> Unit) {
    val c = Trek.colors
    DropdownMenuItem(
        text = { Text(label, style = TrekType.body, color = c.text) },
        leadingIcon = { Icon(painterResource(icon), null, tint = c.text, modifier = Modifier.size(sym(17f))) },
        onClick = onClick,
        modifier = Modifier.testTag(tag),
    )
}

/** A queued message's words, changed before it goes. What it quotes stays ahead of them. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun EditQueued(q: Queued, onDismiss: () -> Unit, save: (String) -> Unit) {
    val c = Trek.colors
    val (quotes, words) = remember { Quote.split(q.text) }
    var text by remember { mutableStateOf(words) }
    val savable = text.isNotBlank() || quotes.isNotEmpty()
    val focus = remember { FocusRequester() }
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = c.raised) {
        Column(Modifier.fillMaxWidth().padding(bottom = 24.dp).testTag("edit-queued")) {
            Box(Modifier.fillMaxWidth().padding(horizontal = 8.dp).heightIn(min = 48.dp)) {
                TextButton(onDismiss, Modifier.align(Alignment.CenterStart)) { Text("Cancel", style = TrekType.body, color = c.text) }
                Column(Modifier.align(Alignment.Center), horizontalAlignment = Alignment.CenterHorizontally) {
                    Text("Queued message", style = TrekType.headline, color = c.text)
                    Text(if (q.reset) "Sends when your limit resets" else "Sends after this turn", style = TrekType.footnote, color = c.muted)
                }
                TextButton(
                    { save(Quote.prepend(quotes, text)); onDismiss() }, Modifier.align(Alignment.CenterEnd).testTag("edit-queued-save"),
                    enabled = savable,
                ) { Text("Save", style = TrekType.inter(17f, FontWeight.SemiBold), color = if (savable) c.text else c.muted) }
            }
            BasicTextField(
                text, { text = it },
                Modifier.fillMaxWidth().heightIn(min = 160.dp).padding(horizontal = 20.dp, vertical = 12.dp).focusRequester(focus).testTag("edit-queued-field"),
                textStyle = TrekType.body.copy(color = c.text), cursorBrush = SolidColor(c.text),
            )
            // Inside the sheet, so the field is there when the keyboard is asked for.
            val keyboard = LocalSoftwareKeyboardController.current
            LaunchedEffect(Unit) { runCatching { focus.requestFocus() }; keyboard?.show() }
        }
    }
}

/**
 * Above the composer, as the computer's strip: what the agent left running in the background,
 * whether a turn runs or not. One row, a row per task once opened: a spinner, the command,
 * "Running" and for how long, the last line it printed, and Stop. Tapping a row opens the end of
 * its output. It goes when the task does.
 */
@Composable
fun BackgroundStrip(
    tasks: List<BackgroundTask>,
    /** The computer reads tasks' output and stops them for the phone; an older one only names them. */
    served: Boolean,
    agentName: String,
    onStop: (BackgroundTask) -> Unit,
    readOutput: suspend (BackgroundTask) -> BackgroundOutput?,
    /** Lists what's at work, for a task with no output to show here. */
    onList: () -> Unit,
) {
    if (tasks.isEmpty()) return
    val c = Trek.colors
    var expanded by remember { mutableStateOf(false) }
    LaunchedEffect(tasks.size) { if (tasks.size < 2) expanded = false }
    var confirming by remember { mutableStateOf<BackgroundTask?>(null) }
    var open by remember { mutableStateOf<String?>(null) }
    val now = rememberNow()
    val shape = RoundedCornerShape(22.dp)
    val rim = c.text.copy(alpha = if (c.dark) 0.12f else 0.085f)
    val shown = if (expanded) tasks else tasks.take(1)
    Column(
        Modifier.fillMaxWidth().glass(shape)
            .animateContentSize().testTag("background-strip"),
    ) {
        shown.forEachIndexed { n, task ->
            if (n > 0) Box(Modifier.padding(start = 38.dp).fillMaxWidth().height(0.5.dp).background(rim))
            BackgroundRow(
                task, more = if (n == 0) tasks.size - 1 else 0, expanded = expanded, now = now,
                stops = served && task.stoppable,
                outputs = served && !task.titleOnly,
                onOpen = { if (served && !task.titleOnly) open = task.id else onList() },
                onMore = { expanded = !expanded },
                onStop = { confirming = task },
            )
        }
    }
    confirming?.let { task ->
        AlertDialog(
            onDismissRequest = { confirming = null }, containerColor = c.raised,
            title = { Text("Stop this task?", style = TrekType.headline, color = c.text) },
            text = { Text("$agentName stops it on the computer.", style = TrekType.subheadline, color = c.muted) },
            confirmButton = {
                TextButton({ confirming = null; onStop(task) }, Modifier.testTag("background-stop-confirm")) {
                    Text("Stop", color = c.danger, style = TrekType.inter(17f, FontWeight.SemiBold))
                }
            },
            dismissButton = { TextButton({ confirming = null }) { Text("Cancel", color = c.text, style = TrekType.body) } },
        )
    }
    open?.let { id ->
        val task = tasks.firstOrNull { it.id == id }
        BackgroundOutputSheet(task, agentName, onDismiss = { open = null }, onStop = { task?.let { confirming = it } }, read = { task?.let { t -> readOutput(t) } })
    }
}

@Composable
private fun BackgroundRow(
    task: BackgroundTask, more: Int, expanded: Boolean, now: Long, stops: Boolean,
    outputs: Boolean, onOpen: () -> Unit, onMore: () -> Unit, onStop: () -> Unit,
) {
    val c = Trek.colors
    val stopping = task.stopping
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(start = 12.dp, end = if (stops) 6.dp else 12.dp).testTag("background-task"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            Modifier.weight(1f)
                .clickable(role = Role.Button, onClickLabel = if (outputs) "Show output" else "List what runs in the background", onClick = onOpen)
                .semantics(mergeDescendants = true) {},
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Box(Modifier.width(16.dp), contentAlignment = Alignment.Center) { RingSpinner(13.dp) }
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    BackgroundWords.oneLine(task.title), style = TrekType.mono(13f), color = c.text.copy(alpha = 0.9f),
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                    val muted = TrekType.caption.copy(color = c.muted)
                    Text(if (stopping) "Stopping…" else "Running", style = muted, maxLines = 1)
                    if (task.since != null && !stopping) {
                        Text(Clock.duration(((now - task.since) / 1000).coerceAtLeast(0)), style = muted.copy(fontFeatureSettings = TrekType.tabular), maxLines = 1)
                    }
                    val line = task.line?.trim().orEmpty()
                    if (line.isNotEmpty()) {
                        Text("·", style = muted)
                        Text(line, style = TrekType.mono(11f).copy(color = c.muted), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
        if (more > 0) {
            Row(
                Modifier.minimumInteractiveComponentSize().height(26.dp).clip(CircleShape).background(c.text.copy(alpha = 0.06f))
                    .clickable(role = Role.Button, onClick = onMore).padding(horizontal = 8.dp)
                    .clearAndSetSemantics { contentDescription = if (expanded) "Show one" else "Show all ${more + 1}"; role = Role.Button; onClick { onMore(); true } }
                    .testTag("background-more"),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(3.dp),
            ) {
                if (!expanded) Text("+$more", style = TrekType.inter(12f, FontWeight.Medium).copy(fontFeatureSettings = TrekType.tabular), color = c.muted)
                Icon(painterResource(if (expanded) R.drawable.ic_chevron_down else R.drawable.ic_chevron_up), null, tint = c.muted, modifier = Modifier.size(sym(10f)))
            }
        }
        if (stops) {
            Box(
                Modifier.size(36.dp).clickable(enabled = !stopping, role = Role.Button, onClick = onStop)
                    .semantics { contentDescription = if (stopping) "Stopping" else "Stop ${BackgroundWords.oneLine(task.title)}" }
                    .testTag("background-stop"),
                contentAlignment = Alignment.Center,
            ) {
                Box(Modifier.size(28.dp).clip(CircleShape).background(c.text.copy(alpha = 0.06f)), contentAlignment = Alignment.Center) {
                    Icon(
                        painterResource(TrekSymbol.stop), null,
                        tint = if (stopping) c.muted.copy(alpha = 0.5f) else c.text.copy(alpha = 0.75f), modifier = Modifier.size(sym(10f)),
                    )
                }
            }
        }
    }
}

/** One background task: the end of its output, read every couple of seconds while it's open, and Stop. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun BackgroundOutputSheet(task: BackgroundTask?, agentName: String, onDismiss: () -> Unit, onStop: () -> Unit, read: suspend () -> BackgroundOutput?) {
    val c = Trek.colors
    var output by remember { mutableStateOf<String?>(null) }
    var wasRead by remember { mutableStateOf(false) }
    val alive = task != null
    // Read while it's open and the app is in front.
    WhileShown(alive) {
        while (alive) {
            // Only an answer counts as read: a read that failed keeps what was there.
            read()?.let { output = it.output; wasRead = true }
            delay(2_000)
        }
    }
    val now = rememberNow()
    val scroll = rememberScrollState()
    LaunchedEffect(output) { scroll.animateScrollTo(scroll.maxValue) }
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(), containerColor = c.window) {
        Column(Modifier.fillMaxWidth().testTag("background-output")) {
            // Done and Stop round, either side of the task's kind, as the iPhone's toolbar.
            Box(Modifier.fillMaxWidth().padding(horizontal = 16.dp).heightIn(min = 48.dp)) {
                GlassCircle(R.drawable.ic_checkmark, "Done", onDismiss, Modifier.align(Alignment.CenterStart))
                Text(
                    task?.let { BackgroundWords.kind(it.kind) } ?: "Background", style = TrekType.headline, color = c.text,
                    modifier = Modifier.align(Alignment.Center),
                )
                if (task?.stoppable == true) GlassCircle(
                    TrekSymbol.stop, if (task.stopping) "Stopping" else "Stop", onStop,
                    Modifier.align(Alignment.CenterEnd).testTag("background-output-stop"), enabled = !task.stopping,
                )
            }
            Column(Modifier.verticalScroll(scroll).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (task != null) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Icon(painterResource(kindIcon(task.kind)), null, tint = c.muted, modifier = Modifier.size(sym(13f)))
                        Text(
                            listOfNotNull(BackgroundWords.kind(task.kind), task.since?.let { Clock.duration(((now - it) / 1000).coerceAtLeast(0)) }).joinToString(" · "),
                            style = TrekType.footnote.copy(fontFeatureSettings = TrekType.tabular), color = c.muted,
                        )
                    }
                    Text(task.title, style = TrekType.mono(16f, FontWeight.Medium), color = c.text)
                }
                val out = output?.takeIf { it.isNotBlank() }
                if (out != null) {
                    Text(
                        out, style = TrekType.mono(12f), color = c.text,
                        modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(c.text.copy(alpha = 0.045f)).padding(12.dp),
                    )
                }
                val note = when {
                    task == null -> "It isn't running any more."
                    !task.readable -> "$agentName doesn't share this task's output while it runs."
                    out != null -> "The end of its output, read every few seconds."
                    wasRead -> "Nothing printed yet."
                    else -> "Reading its output…"
                }
                Text(note, style = TrekType.footnote, color = c.muted)
                Spacer(Modifier.height(24.dp))
            }
        }
    }
}

/** A background task's symbol by its kind, as the iPhone's. */
private fun kindIcon(kind: String?) = when (kind) {
    "shell" -> TrekSymbol.shell
    "monitor" -> TrekSymbol.monitor
    else -> TrekSymbol.background
}

/** A thin ring turning, as the iPhone's `RingSpinner`: three quarters of a circle over a faint whole one. */
@Composable
fun RingSpinner(size: Dp, color: Color = Trek.colors.muted) {
    val turn = if (reduceMotion()) 0f else {
        val t = rememberInfiniteTransition(label = "ring")
        val v by t.animateFloat(0f, 360f, infiniteRepeatable(tween(900, easing = LinearEasing)), label = "turn")
        v
    }
    Canvas(Modifier.size(size).padding(0.7.dp).rotate(turn)) {
        val w = 1.4.dp.toPx()
        val inset = w / 2
        val arc = Size(this.size.width - w, this.size.height - w)
        drawArc(color.copy(alpha = 0.15f), 0f, 360f, false, Offset(inset, inset), arc, style = Stroke(w))
        drawArc(color, 0f, 270f, false, Offset(inset, inset), arc, style = Stroke(w, cap = StrokeCap.Round))
    }
}
