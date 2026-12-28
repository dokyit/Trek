package dev.trek.mobile.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.ThreadActions
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.Provider
import dev.trek.mobile.proto.RunState
import dev.trek.mobile.proto.Section
import dev.trek.mobile.proto.SnoozePreset
import dev.trek.mobile.ui.form.Choices
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/** What swiping a row one way uncovers. */
class SwipeAction(val label: String, val icon: Int, val color: Color, val run: () -> Unit)

/** The swipes' colours that aren't a state: the iPhone's `Trek.sky`, `Trek.teal` and indigo. */
@Composable private fun sky() = if (Trek.colors.dark) Color(0xFF5AA9FF) else Color(0xFF2B6CC4)
@Composable private fun teal() = if (Trek.colors.dark) Color(0xFF2DD4BF) else Color(0xFF0F766E)
@Composable private fun indigo() = if (Trek.colors.dark) Color(0xFF6D7CFF) else Color(0xFF6155F5)

/** A row's swipes: read or unread from the leading edge; snooze or wake from the trailing one. */
@Composable
fun rowSwipes(row: HostThread, actions: ThreadActions, onSnooze: () -> Unit): Pair<SwipeAction?, SwipeAction?> {
    val t = row.thread
    val leading = when {
        t.unseen -> SwipeAction("Read", R.drawable.ic_checkmark, Trek.colors.done) { actions.markRead(row) }
        actions.serves(row, Feature.MARK_UNREAD) -> SwipeAction("Unread", TrekSymbol.unread, sky()) { actions.markUnread(row) }
        else -> null
    }
    val trailing = when {
        !actions.serves(row, Feature.SNOOZE) -> null
        t.sectionKind == Section.SNOOZED -> SwipeAction("Wake", R.drawable.ic_sun_max_fill, teal()) { actions.wake(row) }
        else -> SwipeAction("Snooze", TrekSymbol.snooze, indigo(), onSnooze)
    }
    return leading to trailing
}

private enum class Side { LEADING, TRAILING }

/**
 * A row that slides under the finger to uncover its action, as a list's rows do on the iPhone: let
 * go part way and the button stays out to tap; carry on across and it's done. One row at a time
 * (`open`, by key). A screen reader gets the same actions by name ([swipesByName]).
 */
@Composable
fun SwipeRow(key: String, open: MutableState<String?>, leading: SwipeAction?, trailing: SwipeAction?, content: @Composable () -> Unit) {
    val scope = rememberCoroutineScope()
    val view = LocalView.current
    val density = LocalDensity.current
    // Room for the button whole: its symbol, its words, and what's around them.
    val measurer = rememberTextMeasurer()
    fun rest(a: SwipeAction?) = if (a == null) 0f else with(density) { measurer.measure(a.label, SwipeWords).size.width + symbolSize(a.icon, 13f).toPx() + (4 + 2 * 15 + 2 * 10).dp.toPx() }
    val (out, back) = remember(leading?.label, trailing?.label, density) { rest(leading) to rest(trailing) }
    val offset = remember(key) { Animatable(0f) }
    var width by remember { mutableIntStateOf(1) }
    var armed by remember { mutableStateOf(false) }
    fun settle(to: Float, speed: Float = 0f) = scope.launch { offset.animateTo(to, spring(dampingRatio = 0.9f, stiffness = 500f), speed) }
    fun run(a: SwipeAction) {
        open.value = null
        settle(0f)
        a.run()
    }
    // Another row opened, or the list scrolled: this one closes.
    LaunchedEffect(open.value) { if (open.value != key && offset.value != 0f) settle(0f) }
    // Gone from the list while open, it would swallow the next tap. An update to it leaves it open.
    DisposableEffect(key) { onDispose { if (open.value == key) open.value = null } }
    // Where the finger has it, added up here: the drawn offset follows a moment later.
    val finger = remember(key) { floatArrayOf(0f) }
    val drag = rememberDraggableState { d ->
        val to = (finger[0] + d).coerceIn(if (trailing != null) -width.toFloat() else 0f, if (leading != null) width.toFloat() else 0f)
        finger[0] = to
        // Past here, letting go does it: felt once each way.
        val now = abs(to) > width * FULL
        if (now != armed) {
            armed = now
            Haptics.tick(view)
        }
        scope.launch { offset.snapTo(to) }
    }
    Box(
        Modifier.fillMaxWidth().onSizeChanged { width = it.width.coerceAtLeast(1) }
            .draggable(
                drag, Orientation.Horizontal, enabled = leading != null || trailing != null,
                reverseDirection = LocalLayoutDirection.current == LayoutDirection.Rtl,
                onDragStarted = {
                    finger[0] = offset.value
                    open.value = key
                },
                onDragStopped = { speed ->
                    val x = finger[0]
                    val action = if (x > 0) leading else trailing
                    armed = false
                    when {
                        action != null && abs(x) > width * FULL -> run(action)
                        action != null && (abs(x) > (if (x > 0) out else back) / 2 || abs(speed) > 900 && speed * x > 0) -> settle(if (x > 0) out else -back, speed)
                        else -> {
                            open.value = null
                            settle(0f, speed)
                        }
                    }
                },
            ),
    ) {
        val x = offset.value
        if (x != 0f) (if (x > 0) leading else trailing)?.let { a ->
            Uncovered(a, with(density) { abs(x).toDp() }, if (x > 0) Side.LEADING else Side.TRAILING) {
                // Once: it can still be touched while the row springs shut.
                if (open.value == key) run(a)
            }
        }
        Box(Modifier.offset { IntOffset(offset.value.roundToInt(), 0) }) { content() }
    }
}

/** The swipes, by name, for a screen reader: on the row itself, which is what it lands on. */
fun Modifier.swipesByName(leading: SwipeAction?, trailing: SwipeAction?): Modifier {
    val named = listOfNotNull(leading, trailing).map { a -> CustomAccessibilityAction(a.label) { a.run(); true } }
    return if (named.isEmpty()) this else semantics { customActions = named }
}

/** A swipe button's words. */
private val SwipeWords = TrekType.inter(13f)

/** How far across a row the finger goes for the action to run by itself. */
private const val FULL = 0.55f

@Composable
private fun androidx.compose.foundation.layout.BoxScope.Uncovered(a: SwipeAction, room: androidx.compose.ui.unit.Dp, side: Side, onClick: () -> Unit) {
    Box(
        Modifier.matchParentSize().clearAndSetSemantics {},
        contentAlignment = if (side == Side.LEADING) Alignment.CenterStart else Alignment.CenterEnd,
    ) {
        Row(
            Modifier.width(room).padding(horizontal = 10.dp, vertical = 4.dp).fillMaxHeight().clip(CircleShape).background(a.color)
                .clickable(role = Role.Button, onClick = onClick).wrapContentWidth(unbounded = true),
            horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            Symbol(a.icon, 13f, Color.White)
            Text(a.label, style = SwipeWords, color = Color.White, maxLines = 1)
        }
    }
}

/** A thread's long-press menu: what its computer serves of Trek's own thread menu. [bounds] and [preview]: the row it lifts. */
@Composable
fun RowMenu(
    row: HostThread, open: Boolean, actions: ThreadActions, onDismiss: () -> Unit,
    onPickTime: () -> Unit, onDelete: () -> Unit, bounds: () -> Rect?, preview: @Composable () -> Unit,
) {
    val t = row.thread
    val clipboard = LocalClipboardManager.current
    var snoozing by remember { mutableStateOf(false) }
    val from = remember { intArrayOf(0) }
    // Back to the first menu as it opens, not as it closes: it would show for the fade out.
    LaunchedEffect(open) { if (open) snoozing = false }
    fun pick(run: () -> Unit) {
        onDismiss()
        run()
    }
    val snoozed = t.sectionKind == Section.SNOOZED
    val snooze = if (snoozed) "Snoozed" else "Snooze"
    LiftedMenu(open, bounds, onDismiss, preview) {
        NestedMenu(snoozing, { from[0] }, onBack = { snoozing = false }, sub = {
            SnoozeRows(row, actions, onBack = { snoozing = false }, ::pick, onPickTime)
        }) {
            MenuRow("Copy title", R.drawable.ic_doc_on_doc) { pick { clipboard.setText(AnnotatedString(t.title)) } }
            if (t.runState == RunState.WORKING) MenuRow("Stop", TrekSymbol.stop, danger = true) { pick { actions.stop(row) } }
            if (t.sectionKind == Section.SETTLED) MenuRow("Back to the inbox", TrekSymbol.inbox) { pick { actions.unsettle(row) } }
            else if (t.sectionKind != Section.PINNED) MenuRow("Settle", TrekSymbol.settle) { pick { actions.settle(row) } }
            if (actions.serves(row, Feature.SNOOZE)) MenuRow(
                snooze, TrekSymbol.snooze, ahead = true,
                modifier = Modifier.onPlaced { from[0] = it.positionInParent().y.roundToInt() },
            ) { snoozing = true }
            if (t.unseen) MenuRow("Mark read", TrekSymbol.done) { pick { actions.markRead(row) } }
            else if (actions.serves(row, Feature.MARK_UNREAD)) MenuRow("Mark unread", TrekSymbol.unread) { pick { actions.markUnread(row) } }
            if (actions.serves(row, Feature.REGENERATE_TITLE)) MenuRow("Regenerate title", TrekSymbol.retry) { pick { actions.regenerateTitle(row) } }
            if (actions.serves(row, Feature.DELETE)) {
                MenuDivider()
                MenuRow("Delete…", R.drawable.ic_trash, danger = true) { pick(onDelete) }
            }
        }
    }
}

/** The snooze menu inside a thread's: the computer's presets, a time of one's own, and waking a snoozed one. */
@Composable
private fun SnoozeRows(row: HostThread, actions: ThreadActions, onBack: () -> Unit, pick: (() -> Unit) -> Unit, onPickTime: () -> Unit) {
    val snoozed = row.thread.sectionKind == Section.SNOOZED
    MenuHeading(if (snoozed) "Snoozed" else "Snooze", TrekSymbol.snooze, onBack)
    for (p in SnoozePreset.entries) MenuRow(p.label) { pick { actions.snooze(row, p) } }
    MenuRow("Pick a time…", R.drawable.ic_calendar) { pick(onPickTime) }
    if (snoozed) {
        MenuDivider()
        MenuRow("Wake now", R.drawable.ic_sun_max) { pick { actions.wake(row) } }
    }
}

/**
 * The ⋯ over an open thread: its agent, then what Trek's own thread menu does with it, as far as
 * its computer serves it. A sub-agent isn't in the list, so what moves rows around isn't offered.
 * [plan]: its agent's, where the computer shows one: its usage is behind the first row.
 * [onSide]: opens the side chat beside it, where there is one. [onGone]: the thread was deleted.
 */
@Composable
fun ThreadMenuButton(row: HostThread, actions: ThreadActions, plan: Provider?, onUsage: () -> Unit, onSide: (() -> Unit)?, onGone: () -> Unit) {
    val t = row.thread
    val clipboard = LocalClipboardManager.current
    var open by remember(row.key) { mutableStateOf(false) }
    var snoozing by remember(row.key) { mutableStateOf(false) }
    var asking by rememberSaveable(row.key) { mutableStateOf<String?>(null) }
    var deletes by rememberSaveable(row.key) { mutableStateOf("") }
    val from = remember { intArrayOf(0) }
    LaunchedEffect(open) { if (open) snoozing = false }
    fun pick(run: () -> Unit) {
        open = false
        run()
    }
    val sub = t.parent_id != null
    val copy = { pick { clipboard.setText(AnnotatedString(t.title)) } }
    Box {
        GlassCircle(R.drawable.ic_ellipsis, if (sub) "Sub-agent actions" else "Thread actions", { open = true }, Modifier.testTag("thread-actions"))
        AnchoredMenu(open, { open = false }) {
            NestedMenu(snoozing, { from[0] }, onBack = { snoozing = false }, card = Modifier.width(250.dp), sub = {
                SnoozeRows(row, actions, onBack = { snoozing = false }, ::pick) { asking = "snooze" }
            }) {
                val name = t.agent.name.ifEmpty { "Agent" }
                MenuTitle(
                    name + (t.model_label?.ifEmpty { null }?.let { " · $it" } ?: ""), plan?.summary, if (plan != null) ({ pick(onUsage) }) else null,
                ) {
                    val key = t.agent.logo ?: t.agent.key
                    AgentLogos.glyph(key)?.let { Icon(painterResource(it), null, tint = Trek.colors.label, modifier = Modifier.size(21.dp)) } ?: AgentLogo(key, 21.dp)
                }
                MenuDivider()
                if (onSide != null) MenuRow("Side chat", TrekSymbol.sideChat, modifier = Modifier.testTag("side-chat")) { pick(onSide) }
                if (sub) MenuRow("Copy title", R.drawable.ic_doc_on_doc, onClick = copy)
                else {
                    MenuGroup(
                        if (t.pinned) Triple("Unpin", TrekSymbol.unpin) { pick { actions.unpin(row) } }
                        else Triple("Pin", TrekSymbol.pin) { pick { actions.pin(row) } },
                        if (t.sectionKind == Section.SETTLED) Triple("Back to the inbox", TrekSymbol.inbox) { pick { actions.unsettle(row) } }
                        else Triple("Settle", TrekSymbol.settle) { pick { actions.settle(row) } },
                        Triple("Copy title", R.drawable.ic_doc_on_doc, copy),
                    )
                    MenuDivider()
                    if (actions.serves(row, Feature.SNOOZE)) MenuRow(
                        if (t.sectionKind == Section.SNOOZED) "Snoozed" else "Snooze", TrekSymbol.snooze, ahead = true,
                        modifier = Modifier.onPlaced { from[0] = it.positionInParent().y.roundToInt() },
                    ) { snoozing = true }
                    MenuRow("Rename…", TrekSymbol.rename) { pick { asking = "rename" } }
                    if (actions.serves(row, Feature.REGENERATE_TITLE)) MenuRow("Regenerate title", TrekSymbol.retry) { pick { actions.regenerateTitle(row) } }
                    if (actions.serves(row, Feature.MARK_UNREAD)) MenuRow("Mark unread", TrekSymbol.unread) { pick { actions.markUnread(row) } }
                    MenuDivider()
                }
                if (t.runState == RunState.WORKING) MenuRow(if (sub) "Stop sub-agent" else "Stop", TrekSymbol.stop, danger = true) { pick { actions.stop(row) } }
                if (!sub) {
                    MenuRow("Archive", TrekSymbol.archive, danger = true) { pick { asking = "archive" } }
                    if (actions.serves(row, Feature.DELETE)) MenuRow("Delete…", R.drawable.ic_trash, danger = true) {
                        pick { actions.delete(row, confirm = { deletes = it; asking = "delete" }) }
                    }
                }
            }
        }
    }
    val done = { asking = null }
    when (asking) {
        "snooze" -> SnoozePicker(row, actions, done)
        "rename" -> RenameAlert(t.title, onRename = { actions.rename(row, it) }, onDismiss = done)
        "archive" -> Choices(
            "Archive this thread?", "It leaves your threads on the computer too.", listOf("Archive" to { actions.archive(row) }), done,
            destructive = true, tag = "archive-ask",
        )
        "delete" -> DeleteConfirmation(DeleteAsk(row, deletes), onDelete = { actions.delete(row, confirmed = true, gone = onGone) }, onDismiss = done)
    }
}

/** A thread's title, to change. */
@Composable
private fun RenameAlert(title: String, onRename: (String) -> Unit, onDismiss: () -> Unit) {
    val c = Trek.colors
    var words by rememberSaveable(stateSaver = TextFieldValue.Saver) { mutableStateOf(TextFieldValue(title, TextRange(title.length))) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
    fun rename() = words.text.trim().let { if (it.isNotEmpty()) onRename(it) }
    TrekAlert("Rename thread", null, "Rename", ::rename, onDismiss, Modifier.testTag("rename-ask")) {
        BasicTextField(
            words, { words = it },
            Modifier.padding(start = 6.dp, end = 6.dp, top = 14.dp).fillMaxWidth().clip(CircleShape).background(c.label.copy(alpha = 0.08f))
                .padding(horizontal = 16.dp, vertical = 12.dp).focusRequester(focus).testTag("rename-title").semantics { contentDescription = "Title" },
            textStyle = TrekType.body.copy(color = c.label), cursorBrush = SolidColor(c.accent), singleLine = true,
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions { onDismiss(); rename() },
        )
    }
}

/** The snooze choices a swipe asks for: the computer's presets, or a time of one's own. */
@Composable
fun SnoozeChoice(row: HostThread, actions: ThreadActions, onPickTime: () -> Unit, onDismiss: () -> Unit) = Choices(
    "Snooze", row.thread.title, SnoozePreset.entries.map { p -> p.label to { actions.snooze(row, p) } } + ("Pick a time…" to onPickTime),
    onDismiss, tag = "snooze-choice",
)

/** The computer's words before a thread is deleted, waiting for the user. */
data class DeleteAsk(val row: HostThread, val message: String)

@Composable
fun DeleteConfirmation(ask: DeleteAsk, onDelete: () -> Unit, onDismiss: () -> Unit) = TrekAlert(
    "Delete “${ask.row.thread.title}”?", ask.message, "Delete", onDelete, onDismiss, Modifier.testTag("delete-ask"), destructive = true,
)
