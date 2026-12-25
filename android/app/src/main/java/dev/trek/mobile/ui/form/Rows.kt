package dev.trek.mobile.ui.form

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.view.WindowManager
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.text
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.ui.Haptics
import dev.trek.mobile.ui.reduceMotion
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import dev.trek.mobile.ui.theme.activity
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/** Where a row's words start after its 30dp tile. */
val AfterTile = 16.dp + 30.dp + 12.dp

/** Where the words start after a plain symbol (`Label` in a list on the iPhone). */
val AfterSymbol = 16.dp + 24.dp + 16.dp

/** That symbol, with the room before the words. */
@Composable
fun LabelSymbol(icon: Int, tint: Color) {
    // Drawn over its box's edges, so it makes no row higher than its words do.
    Box(Modifier.padding(end = 16.dp).size(width = 24.dp, height = 22.dp), contentAlignment = Alignment.Center) {
        Icon(painterResource(icon), null, tint = tint, modifier = Modifier.requiredSize(25.dp))
    }
}

/** Drawn wider than the others: a little smaller, to look as they do on the iPhone. */
private val WideInTile = setOf(R.drawable.lucide_graduation_cap, R.drawable.trek_bots)

/** A row's symbol on a neutral tile: colour is kept for status, never for decoration. */
@Composable
fun SettingsTile(icon: Int, tint: Color? = null) {
    val c = Trek.colors
    Box(Modifier.size(30.dp).clip(RoundedCornerShape(8.dp)).background(c.text.copy(alpha = 0.07f)), contentAlignment = Alignment.Center) {
        Icon(painterResource(icon), null, tint = tint ?: c.text, modifier = Modifier.size(if (icon in WideInTile) 16.5.dp else 18.dp))
    }
}

/**
 * Help under a row or a section. On two lines its last word doesn't stand alone on the second, as on
 * the iPhone; longer help is left as it falls. What's read out and found is [text] itself.
 */
@Composable
fun Prose(text: String, style: TextStyle, color: Color, modifier: Modifier = Modifier) {
    var together by remember(text) { mutableStateOf(false) }
    Text(
        if (together) text.lastTwoTogether() else text, style = style, color = color,
        onTextLayout = { if (it.lineCount == 2 && ' ' !in text.substring(it.getLineStart(1)).trim()) together = true },
        modifier = modifier.semantics { this.text = AnnotatedString(text) },
    )
}

/** A hard space before the last word. */
internal fun String.lastTwoTogether(): String {
    val at = trimEnd().lastIndexOf(' ')
    return if (at <= 0) this else replaceRange(at, at + 1, "\u00A0")
}

/** A row's label: its tile, what the row is, and a line under it saying more when that helps. */
@Composable
fun RowScope.SettingsLabel(title: String, subtitle: String? = null, icon: Int? = null, tint: Color? = null, enabled: Boolean = true, ink: Color? = null) {
    val c = Trek.colors
    icon?.let {
        Box(Modifier.alpha(if (enabled) 1f else 0.4f)) { SettingsTile(it, tint) }
        Spacer(Modifier.width(12.dp))
    }
    Column(Modifier.weight(1f).alpha(if (enabled) 1f else 0.4f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(title, style = TrekType.body, color = ink ?: c.text)
        subtitle?.let { Prose(it, style = TrekType.footnote, color = c.muted) }
    }
}

/** A row's words and its value: at the end, or under the words where the text is large, as the iPhone's `SettingsValueRow`. */
@Composable
fun RowScope.WithValue(value: @Composable () -> Unit, indent: Dp = 0.dp, label: @Composable RowScope.() -> Unit) {
    if (TrekType.scale >= LARGE_TEXT) Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, content = label)
        Box(Modifier.padding(start = indent)) { value() }
    } else {
        label()
        Spacer(Modifier.width(10.dp))
        value()
    }
}

/** From here the iPhone's text is `.xxLarge`. */
private const val LARGE_TEXT = 1.2f

/** Where a row's words start, after its tile. */
val AfterTileIndent = 42.dp

/** The mark of a row that opens a page. */
@Composable
fun Chevron() = Icon(
    painterResource(R.drawable.ic_chevron_right), null, tint = Trek.colors.disclosure,
    // Its drawing has room at both sides: this puts the mark itself 2dp from the row's end.
    modifier = Modifier.padding(start = 4.2.dp).size(16.8.dp).offset(x = 2.dp),
)

/** The mark of what's chosen among rows. */
@Composable
fun Checkmark(label: String?, tint: Color, size: Dp = 18.dp) = Icon(painterResource(R.drawable.ic_checkmark), label, tint = tint, modifier = Modifier.size(size))

/** A row that opens a page; with a `value` ("" too), as SwiftUI's LabeledContent, in the system's own words. */
fun RowsScope.link(title: String, subtitle: String? = null, icon: Int? = null, key: Any? = null, tag: String? = null, value: String? = null, onClick: () -> Unit) =
    row(key, if (icon != null) AfterTile else 16.dp, onClick, tag = tag, closesAtText = true) {
        SettingsLabel(title, subtitle, icon, ink = if (value != null) Trek.colors.label else null)
        value?.let { Text(it, style = TrekType.body, color = Trek.colors.sectionName, maxLines = 1, modifier = Modifier.padding(start = 10.dp)) }
        Chevron()
    }

/** Words on a row. */
fun RowsScope.words(text: String, key: Any? = null, color: @Composable () -> Color = { Trek.colors.muted }, style: TextStyle = TrekType.body, tag: String? = null) =
    row(key, tag = tag) { Prose(text, style = style, color = color()) }

/** A row that does something, in the ink (or in red, when it removes something). `busy` spins at its end; `opens`: it opens a page. */
fun RowsScope.action(
    title: String, destructive: Boolean = false, enabled: Boolean = true, busy: Boolean = false, opens: Boolean = false,
    key: Any? = null, tag: String? = null, icon: Int? = null, label: String? = null, onClick: () -> Unit,
) = row(key, if (icon != null) AfterSymbol else 16.dp, onClick, enabled && !busy, tag, closesAtText = icon != null) {
    val c = Trek.colors
    val ink = when {
        !enabled || busy -> c.placeholder
        destructive -> c.destructive
        else -> c.text
    }
    icon?.let {
        LabelSymbol(it, ink)
    }
    Text(title, style = TrekType.body, color = ink, modifier = Modifier.weight(1f).then(if (label != null) Modifier.semantics { contentDescription = label } else Modifier))
    if (busy) Spinner() else if (opens) Chevron()
}

/** A page of the web, opened in the browser. */
fun RowsScope.webLink(title: String, url: String, key: Any? = null) = row(key, onClick = null, padding = NoPadding) {
    val context = LocalContext.current
    RowBody({ openUrl(context, url) }, true, "link-$title", RowInsets) { Text(title, style = TrekType.body, color = Trek.colors.text) }
}

private val NoPadding = androidx.compose.foundation.layout.PaddingValues(0.dp)
val RowInsets = androidx.compose.foundation.layout.PaddingValues(horizontal = 16.dp, vertical = 15.dp)

/** A switch with its words; the whole row turns it. `tint`: the track when on (the ink, unless said). */
fun RowsScope.toggle(
    title: String, on: Boolean, subtitle: String? = null, icon: Int? = null, enabled: Boolean = true,
    tint: (@Composable () -> Color)? = null, key: Any? = null, tag: String? = null, onChange: (Boolean) -> Unit,
) = raw(key, if (icon != null) AfterTile else 16.dp, closesAtText = icon != null) {
    val c = Trek.colors
    val view = LocalView.current
    val source = remember { MutableInteractionSource() }
    val tall = icon != null || subtitle != null
    Row(
        Modifier.fillMaxWidth()
            .toggleable(on, source, null, enabled, Role.Switch) { Haptics.tick(view); onChange(it) }
            .then(if (tag != null) Modifier.testTag(tag) else Modifier)
            // The switch doesn't make a row of one line any higher.
            .padding(start = 16.dp, end = 14.dp, top = if (tall) 15.dp else 12.dp, bottom = if (tall) 15.dp else 12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(0.dp),
    ) {
        SettingsLabel(title, subtitle, icon, enabled = enabled, ink = if (icon == null) c.label else null)
        Spacer(Modifier.width(12.dp))
        TrekSwitch(on, enabled, tint?.invoke())
    }
}

/** The iPhone's switch: a long capsule with a capsule knob. Drawn only; its row turns it. */
@Composable
fun TrekSwitch(on: Boolean, enabled: Boolean = true, tint: Color? = null) {
    val c = Trek.colors
    val off = if (c.dark) Color(0xFF5A5A5E) else Color(0xFFC5C5C7)
    val track by animateColorAsState(if (on) tint ?: c.text else off, tween(220), label = "track")
    val x by animateDpAsState(if (on) 24.dp else 2.dp, spring(dampingRatio = 0.8f, stiffness = 700f), label = "knob")
    Box(Modifier.size(width = 63.dp, height = 28.dp).alpha(if (enabled) 1f else 0.5f).clip(CircleShape).background(track), contentAlignment = Alignment.CenterStart) {
        Box(Modifier.offset { IntOffset(x.roundToPx(), 0) }.size(width = 37.dp, height = 24.dp).background(Color.White, CircleShape))
    }
}

/** The iPhone's small spinner (`controlSize(.small)`): 14 points across its spokes. */
val SmallSpinner = 15.5.dp

/** The system's spinner on the iPhone: eight spokes, turning a step at a time. Still when animations are off. */
@Composable
fun Spinner(size: Dp = 20.dp, color: Color? = null) {
    val ink = color ?: Trek.colors.text.copy(alpha = 0.85f)
    val turn = if (reduceMotion()) 0f else {
        val t = rememberInfiniteTransition(label = "spin")
        val v by t.animateFloat(0f, 8f, infiniteRepeatable(tween(850, easing = LinearEasing)), label = "spoke")
        v
    }
    Canvas(Modifier.size(size).semantics { contentDescription = "In progress" }) {
        val r = this.size.minDimension / 2
        for (i in 0 until 8) rotate(45f * (i + turn.toInt())) {
            drawLine(ink.copy(alpha = ink.alpha * (0.2f + 0.8f * i / 7f)), Offset(center.x, center.y - r * 0.48f), Offset(center.x, center.y - r * 0.9f), r * 0.2f, StrokeCap.Round)
        }
    }
}

/**
 * A field on a row, as a form's: the words themselves, no box. A secret one shows dots, asks for a
 * keyboard that learns nothing, and keeps its screen out of screenshots and Recents.
 */
@Composable
fun FormField(
    label: String, value: String, onValue: (String) -> Unit, modifier: Modifier = Modifier,
    secret: Boolean = false, plain: Boolean = secret, url: Boolean = false, minLines: Int = 1, maxLines: Int = 1,
    style: TextStyle = TrekType.body, tag: String? = null, email: Boolean = false, onDone: (() -> Unit)? = null,
) {
    val c = Trek.colors
    if (secret) SecureScreen()
    BasicTextField(
        value, onValue,
        modifier.fillMaxWidth().semantics { contentDescription = label }.then(if (tag != null) Modifier.testTag(tag) else Modifier),
        textStyle = style.copy(color = c.label), cursorBrush = SolidColor(c.text),
        singleLine = maxLines == 1, minLines = minLines, maxLines = maxLines,
        visualTransformation = if (secret) PasswordVisualTransformation() else VisualTransformation.None,
        keyboardOptions = when {
            secret -> KeyboardOptions(KeyboardCapitalization.None, autoCorrectEnabled = false, keyboardType = KeyboardType.Password)
            url -> KeyboardOptions(KeyboardCapitalization.None, autoCorrectEnabled = false, keyboardType = KeyboardType.Uri)
            email -> KeyboardOptions(KeyboardCapitalization.None, autoCorrectEnabled = false, keyboardType = KeyboardType.Email)
            plain -> KeyboardOptions(KeyboardCapitalization.None, autoCorrectEnabled = false)
            else -> KeyboardOptions(KeyboardCapitalization.Sentences)
        }.let { if (onDone != null) it.copy(imeAction = ImeAction.Done) else it },
        keyboardActions = KeyboardActions(onDone = onDone?.let { done -> { done() } }),
        decorationBox = { inner ->
            Box(Modifier.fillMaxWidth()) {
                if (value.isEmpty()) Text(label, style = style, color = c.placeholder, maxLines = if (maxLines == 1) 1 else Int.MAX_VALUE, overflow = TextOverflow.Ellipsis, modifier = Modifier.clearAndSetSemantics {})
                inner()
            }
        },
    )
}

/** A field as a whole row. */
fun RowsScope.field(
    label: String, value: String, key: Any? = null, secret: Boolean = false, plain: Boolean = secret, url: Boolean = false,
    minLines: Int = 1, maxLines: Int = 1, tag: String? = null, onValue: (String) -> Unit,
) = row(key) { FormField(label, value, onValue, Modifier.weight(1f), secret, plain, url, minLines, maxLines, tag = tag) }

/** A row whose value is picked from a menu, as SwiftUI's Picker in a form. */
fun <T> RowsScope.picker(
    title: String, options: List<Pair<T, String>>, selected: T, subtitle: String? = null, icon: Int? = null, enabled: Boolean = true,
    key: Any? = null, tag: String? = null, onPick: (T) -> Unit,
) = raw(key, if (icon != null) AfterTile else 16.dp, closesAtText = icon != null) {
    var open by remember { mutableStateOf(false) }
    val c = Trek.colors
    RowBody({ open = true }, enabled, tag, RowInsets) {
        SettingsLabel(title, subtitle, icon, enabled = enabled, ink = if (icon == null) c.label else null)
        Box(Modifier.padding(start = 10.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(
                    options.firstOrNull { it.first == selected }?.second.orEmpty(), style = TrekType.body, color = c.text,
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
                Icon(painterResource(R.drawable.ic_chevron_up_chevron_down), null, tint = c.text, modifier = Modifier.size(15.dp))
            }
            DropdownMenu(open, { open = false }, containerColor = c.raised, shape = RoundedCornerShape(20.dp)) {
                options.forEach { (value, words) ->
                    DropdownMenuItem(
                        text = { Text(words, style = TrekType.body, color = c.text) },
                        leadingIcon = {
                            if (value == selected) Icon(painterResource(R.drawable.ic_checkmark), "Chosen", tint = c.text, modifier = Modifier.size(18.dp))
                            else Spacer(Modifier.size(18.dp))
                        },
                        onClick = { open = false; onPick(value) },
                    )
                }
            }
        }
    }
}

/** The one thing to do on a page: a filled button as a section's only row. */
fun RowsScope.mainButton(title: String, busy: Boolean = false, enabled: Boolean = true, key: Any? = null, tag: String? = null, onClick: () -> Unit) =
    raw(key, bare = true) {
        val c = Trek.colors
        val source = remember { MutableInteractionSource() }
        Box(
            Modifier.padding(horizontal = 16.dp, vertical = 4.dp).fillMaxWidth()
                .clip(CircleShape).background(if (enabled) c.text else c.text.copy(alpha = 0.4f))
                .then(if (enabled) Modifier else Modifier.border(0.5.dp, c.glassRim, CircleShape))
                .clickable(source, null, enabled && !busy, role = Role.Button, onClick = onClick)
                .then(if (tag != null) Modifier.testTag(tag) else Modifier).heightIn(min = 52.dp).padding(horizontal = 20.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(title, style = TrekType.headline, color = if (enabled) c.window else c.muted, modifier = Modifier.alpha(if (busy) 0f else 1f))
            if (busy) Spinner(color = c.window)
        }
    }

/** What a swipe on this row offers, for the part of it a screen reader stops at. */
internal val LocalRowActions = compositionLocalOf<List<CustomAccessibilityAction>> { emptyList() }

/** What a swipe to the left on a row offers. */
class SwipeAction(val title: String, val color: Color, val onClick: () -> Unit)

/**
 * A row that shows its actions when swiped to the left, as the iPhone's lists do: let go past
 * halfway they stay, swiped all the way the first one is done. TalkBack has them as
 * actions of the row, which takes them from [LocalRowActions]: [RowBody] does.
 */
@Composable
fun Swipeable(actions: List<SwipeAction>, fullSwipe: Boolean = true, content: @Composable () -> Unit) {
    if (actions.isEmpty()) return content()
    val scope = rememberCoroutineScope()
    val x = remember { Animatable(0f) }
    val density = LocalDensity.current
    val each = 92.dp
    val open = with(density) { each.toPx() } * actions.size
    var width by remember { mutableStateOf(0) }
    val view = LocalView.current
    fun close() = scope.launch { x.animateTo(0f, spring(dampingRatio = 0.9f, stiffness = 500f)) }
    Box(
        Modifier.fillMaxWidth().clipToBounds(),
    ) {
        if (x.value < 0f) Row(Modifier.matchParentSize(), horizontalArrangement = Arrangement.End) {
            actions.reversed().forEach { a ->
                val w = with(density) { (-x.value / actions.size).toDp() }
                Box(
                    Modifier.width(w).fillMaxHeight().background(a.color).clickable { close(); a.onClick() },
                    contentAlignment = Alignment.Center,
                ) { Text(a.title, style = TrekType.inter(15f, FontWeight.Medium), color = Color.White, maxLines = 1, softWrap = false) }
            }
        }
        Box(
            Modifier.fillMaxWidth().offset { IntOffset(x.value.roundToInt(), 0) }.background(Trek.colors.rowGround)
                .draggable(
                    rememberDraggableState { d -> scope.launch { x.snapTo((x.value + d).coerceIn(-width.toFloat(), 0f)) } },
                    Orientation.Horizontal,
                    onDragStopped = { v ->
                        when {
                            fullSwipe && width > 0 && -x.value > width * 0.62f -> { Haptics.tick(view); close(); actions.first().onClick() }
                            v < -600 || (v < 600 && -x.value > open / 2) -> x.animateTo(-open, spring(dampingRatio = 0.9f, stiffness = 500f))
                            else -> x.animateTo(0f, spring(dampingRatio = 0.9f, stiffness = 500f))
                        }
                    },
                )
                .onSizeChanged { width = it.width },
        ) {
            CompositionLocalProvider(LocalRowActions provides actions.map { a -> CustomAccessibilityAction(a.title) { a.onClick(); true } }, content)
            // Open, a tap on the row closes it rather than opening the row.
            if (x.value < -1f) Box(Modifier.matchParentSize().clickable(remember { MutableInteractionSource() }, null) { close() })
        }
    }
}

fun openUrl(context: Context, url: String) {
    val uri = Uri.parse(url)
    if (uri.scheme != "https" && uri.scheme != "http") return
    try {
        context.startActivity(Intent(Intent.ACTION_VIEW, uri).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    } catch (_: ActivityNotFoundException) {
    }
}

/**
 * No screenshots, and a blank preview in Recents, while what called this is on screen. Several at
 * once count, so one that goes doesn't lift it from another.
 */
@Composable
fun SecureScreen() {
    val activity = LocalContext.current.activity() ?: return
    DisposableEffect(activity) {
        SecureScreens.add(activity)
        onDispose { SecureScreens.remove(activity) }
    }
}

private object SecureScreens {
    private val held = java.util.WeakHashMap<Activity, Int>()
    fun add(a: Activity) {
        held[a] = (held[a] ?: 0) + 1
        a.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
    }
    fun remove(a: Activity) {
        val left = (held[a] ?: 1) - 1
        if (left > 0) held[a] = left else {
            held.remove(a)
            a.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
        }
    }
}
