package dev.trek.mobile.ui

import android.view.WindowManager
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import androidx.core.view.WindowCompat
import dev.trek.mobile.R
import dev.trek.mobile.ui.form.destructive
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.sectionName
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlin.math.max
import kotlin.math.roundToInt

private val MenuShape = RoundedCornerShape(32.dp)
private val MenuWidth = 250.dp

/** How dark the page goes behind a menu, a sheet or an alert, as the iPhone dims it. */
@Composable
internal fun dimming(): Float = if (Trek.colors.dark) 0.48f else 0.2f

/** The menu is open: its rows take no more taps while it fades away. */
private val LocalOpen = compositionLocalOf { true }

/** 0 to 1 as [open] turns true, and back. Still when animations are off. */
@Composable
private fun rememberShown(open: Boolean): Animatable<Float, *> {
    val still = reduceMotion()
    val shown = remember { Animatable(0f) }
    LaunchedEffect(open) {
        when {
            still -> shown.snapTo(if (open) 1f else 0f)
            open -> shown.animateTo(1f, spring(dampingRatio = 0.82f, stiffness = 420f))
            else -> shown.animateTo(0f, tween(140))
        }
    }
    return shown
}

/** The glass card a menu's rows stand on. */
@Composable
internal fun MenuCard(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) = Column(
    // A tap between the rows does nothing.
    modifier.glass(MenuShape, solid = true).pointerInput(Unit) { detectTapGestures {} }
        .width(IntrinsicSize.Max).widthIn(min = MenuWidth, max = 320.dp).verticalScroll(rememberScrollState()).padding(vertical = 10.dp),
    content = content,
)

/** Over the button it grows from, by its corner, or beside it when it is at the foot of the page. */
private class FromButton(private val margin: Int) : PopupPositionProvider {
    /** Where on the menu the button is, for it to grow from. */
    var origin by mutableStateOf(TransformOrigin(0f, 0f))

    override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize, layoutDirection: LayoutDirection, popupContentSize: IntSize): IntOffset {
        val toRight = anchorBounds.left + popupContentSize.width <= windowSize.width - margin
        val x = if (toRight) anchorBounds.left else anchorBounds.right - popupContentSize.width
        val down = anchorBounds.top + popupContentSize.height <= windowSize.height - margin
        val y = if (down) anchorBounds.top else anchorBounds.bottom - popupContentSize.height
        origin = TransformOrigin(if (toRight) 0f else 1f, if (down) 0f else 1f)
        return IntOffset(
            x.coerceIn(margin, max(margin, windowSize.width - popupContentSize.width - margin)),
            y.coerceIn(margin, max(margin, windowSize.height - popupContentSize.height - margin)),
        )
    }
}

/** Trek's menus: a glass card with round corners that grows out of the button that opened it. */
@Composable
internal fun TrekMenu(open: Boolean, onDismiss: () -> Unit, keepsKeyboard: Boolean = false, content: @Composable ColumnScope.() -> Unit) =
    AnchoredMenu(open, onDismiss, keepsKeyboard) { MenuCard(content = content) }

/**
 * What [TrekMenu] stands in, for a menu that brings its own cards ([NestedMenu]). [keepsKeyboard]: it
 * leaves the focus, and so the keyboard, with what's being written.
 */
@Composable
internal fun AnchoredMenu(open: Boolean, onDismiss: () -> Unit, keepsKeyboard: Boolean = false, menu: @Composable () -> Unit) {
    val shown = rememberShown(open)
    if (!open && shown.value == 0f) return
    val margin = with(LocalDensity.current) { 4.dp.roundToPx() }
    val place = remember { FromButton(margin) }
    // Without the focus the menu hears no Back of its own.
    if (keepsKeyboard) BackHandler(open, onDismiss)
    Popup(place, onDismiss, PopupProperties(focusable = open && !keepsKeyboard)) {
        Box(
            Modifier.graphicsLayer {
                val s = 0.4f + 0.6f * shown.value
                scaleX = s
                scaleY = s
                alpha = shown.value.coerceIn(0f, 1f)
                transformOrigin = place.origin
            },
        ) { CompositionLocalProvider(LocalOpen provides open, menu) }
    }
}

/**
 * A row's long-press menu, as the iPhone shows one: the page dims, the row lifts off it a little
 * smaller, and the menu opens under it (or over it, near the foot). [bounds]: the row's place in
 * the window; [row] draws it again. A dialog, not a popup: Android keeps a popup's window clear of
 * the system bars, and the row has to stand exactly over itself.
 */
@Composable
internal fun LiftedMenu(open: Boolean, bounds: () -> Rect?, onDismiss: () -> Unit, row: @Composable () -> Unit, menu: @Composable () -> Unit) {
    val shown = rememberShown(open)
    if (!open && shown.value == 0f) return
    val at = remember { bounds() } ?: return
    val window = LocalView.current.rootView
    val density = LocalDensity.current
    val head = WindowInsets.statusBars.getTop(density)
    val foot = WindowInsets.navigationBars.getBottom(density)
    val dim = dimming()
    val c = Trek.colors
    Dialog(onDismiss, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        val own = (LocalView.current.parent as? DialogWindowProvider)?.window
        SideEffect {
            own ?: return@SideEffect
            // The menu dims and moves by itself.
            own.setDimAmount(0f)
            own.setWindowAnimations(0)
            WindowCompat.getInsetsController(own, own.decorView).run {
                isAppearanceLightStatusBars = !c.dark
                isAppearanceLightNavigationBars = !c.dark
            }
            // While it fades away, the page under it takes the taps again.
            if (!open) own.addFlags(WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE or WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE)
            else own.clearFlags(WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE or WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE)
        }
        var under by remember { mutableStateOf(true) }
        Layout({
            Box(
                Modifier.fillMaxSize().graphicsLayer { alpha = shown.value.coerceIn(0f, 1f) }.background(Color.Black.copy(alpha = dim))
                    .clickable(remember { MutableInteractionSource() }, null, onClickLabel = "Close", onClick = onDismiss),
            )
            Box(
                Modifier.graphicsLayer {
                    val s = 1f - (1f - LIFTED) * shown.value
                    scaleX = s
                    scaleY = s
                    alpha = if (open) 1f else (shown.value * 4).coerceIn(0f, 1f)
                }.shadow(16.dp, RoundedCornerShape(14.dp)).background(c.window).clearAndSetSemantics {},
            ) { row() }
            Box(
                Modifier.graphicsLayer {
                    val s = 0.4f + 0.6f * shown.value
                    scaleX = s
                    scaleY = s
                    alpha = shown.value.coerceIn(0f, 1f)
                    transformOrigin = TransformOrigin(0.2f, if (under) 0f else 1f)
                },
            ) { CompositionLocalProvider(LocalOpen provides open, menu) }
        }) { parts, _ ->
            val w = window.width
            val h = window.height
            val scrim = parts[0].measure(Constraints.fixed(w, h))
            val lifted = parts[1].measure(Constraints.fixed(at.width.roundToInt(), at.height.roundToInt()))
            val gap = 17.dp.roundToPx()
            val top = head + 8.dp.roundToPx()
            val bottom = h - foot - 16.dp.roundToPx()
            val card = parts[2].measure(Constraints(maxWidth = w, maxHeight = bottom - top))
            val shrunk = at.height * (1 - LIFTED) / 2
            val below = at.bottom - shrunk + gap
            val above = at.top + shrunk - gap - card.height
            under = below + card.height <= bottom || above < top
            // No room either way: the row moves up out of the menu's way.
            val shift = if (under) max(0f, below + card.height - bottom) else 0f
            layout(w, h) {
                scrim.place(0, 0)
                lifted.place(at.left.roundToInt(), (at.top - shift * shown.value).roundToInt())
                card.place(16.dp.roundToPx(), (if (under) below - shift else above).roundToInt())
            }
        }
    }
}

/** How large a lifted row is, beside itself in the list. */
private const val LIFTED = 0.92f

/**
 * A menu's rows with a second menu that opens over them from one of its own, as the iPhone's nest:
 * the first shows behind it, stepped back. [subTop]: where in the first the row that opened it is.
 */
@Composable
internal fun NestedMenu(nested: Boolean, subTop: () -> Int, onBack: () -> Unit, card: Modifier = Modifier, sub: @Composable ColumnScope.() -> Unit, menu: @Composable ColumnScope.() -> Unit) {
    val shown = rememberShown(nested)
    val top = with(LocalDensity.current) { 10.dp.roundToPx() }
    Box {
        Box(
            Modifier.graphicsLayer {
                val s = 1f - 0.03f * shown.value
                scaleX = s
                scaleY = s
                transformOrigin = TransformOrigin(0.5f, 0f)
            },
        ) {
            MenuCard(card) { Column(Modifier.graphicsLayer { alpha = 1f - 0.5f * shown.value.coerceIn(0f, 1f) }) { menu() } }
            if (nested) Box(Modifier.matchParentSize().clip(MenuShape).clickable(remember { MutableInteractionSource() }, null, onClickLabel = "Back", onClick = onBack))
        }
        if (nested || shown.value > 0f) MenuCard(
            card.layoutAt { subTop() - top }.graphicsLayer {
                val v = shown.value.coerceIn(0f, 1f)
                alpha = v
                scaleY = 0.6f + 0.4f * shown.value
                transformOrigin = TransformOrigin(0.5f, 0f)
            },
            sub,
        )
    }
}

/** Placed [y] pixels down, taking that room too: the menu around it grows to hold it. */
private fun Modifier.layoutAt(y: () -> Int) = layout { measurable, constraints ->
    val down = max(0, y())
    val card = measurable.measure(if (constraints.hasBoundedHeight) constraints.copy(maxHeight = max(0, constraints.maxHeight - down)) else constraints)
    layout(card.width, card.height + down) { card.place(0, down) }
}

/** A row of a menu: its symbol, then its words; the words red for what stops or deletes. [ahead]: it opens a menu of its own. Not [enabled]: it's there, and can't be used now. */
@Composable
internal fun MenuRow(text: String, icon: Int? = null, danger: Boolean = false, ahead: Boolean = false, modifier: Modifier = Modifier, tint: Color? = null, enabled: Boolean = true, onClick: () -> Unit) {
    val c = Trek.colors
    Line(modifier.alpha(if (enabled) 1f else 0.35f), onClick, enabled) {
        if (icon != null) Glyph(icon, 27.dp, tint ?: c.label)
        Text(
            text, style = TrekType.body, color = if (danger) c.destructive else c.label, maxLines = 1, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(start = if (icon != null) 13.dp else 28.dp, end = if (ahead) 8.dp else 28.dp).weight(1f),
        )
        if (ahead) Symbol(R.drawable.ic_chevron_right, 14f, c.label, Modifier.padding(end = 22.dp).wrapContentSize(unbounded = true))
    }
}

/** The top of a menu opened from another's row: that row's symbol and words, and a chevron that says it folds back. */
@Composable
internal fun MenuHeading(text: String, icon: Int, onClick: () -> Unit) {
    val c = Trek.colors
    Line(Modifier.semantics { contentDescription = "Back, $text" }, onClick) {
        Glyph(icon, 27.dp)
        Text(text, style = TrekType.inter(17f, FontWeight.SemiBold), color = c.label, maxLines = 1, modifier = Modifier.padding(start = 13.dp, end = 8.dp).weight(1f))
        Symbol(R.drawable.ic_chevron_down, 14f, c.label, Modifier.padding(end = 22.dp).wrapContentSize(unbounded = true))
    }
    MenuDivider()
}

/**
 * A row to pick, or one beside those: a tick's place, a symbol if it has one, its words, and under
 * them what it means ([about]). [on] null: it isn't a choice.
 */
@Composable
internal fun CheckRow(text: String, on: Boolean?, icon: Int? = null, modifier: Modifier = Modifier, about: String? = null, enabled: Boolean = true, onClick: () -> Unit) {
    val c = Trek.colors
    Line(modifier.alpha(if (enabled) 1f else 0.35f).then(if (on != null) Modifier.semantics { selected = on } else Modifier), onClick, enabled) {
        Box(Modifier.padding(start = 18.dp).width(20.dp), contentAlignment = Alignment.Center) {
            if (on == true) Symbol(R.drawable.ic_checkmark, 15f, c.label)
        }
        if (icon != null) Glyph(icon, 5.dp)
        val words = Modifier.padding(start = if (icon != null) 12.dp else 6.dp, end = 24.dp).weight(1f)
        if (about == null) Text(text, style = TrekType.body, color = c.label, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = words)
        else Column(words.padding(vertical = 6.dp)) {
            Text(text, style = TrekType.body, color = c.label)
            Text(about, style = TrekType.footnote, color = c.sectionName)
        }
    }
}

@Composable
private fun Line(modifier: Modifier, onClick: () -> Unit, enabled: Boolean = true, content: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit) =
    Row(modifier.fillMaxWidth().heightIn(min = 42.dp).clickable(enabled = enabled && LocalOpen.current, role = Role.Button, onClick = onClick), verticalAlignment = Alignment.CenterVertically, content = content)

@Composable
private fun Glyph(icon: Int, start: androidx.compose.ui.unit.Dp, tint: Color = Trek.colors.label) = Box(Modifier.padding(start = start).width(24.dp), contentAlignment = Alignment.Center) {
    Symbol(icon, 17f, tint, Modifier.wrapContentSize(unbounded = true))
}

/** The small grey words over a group of a menu's rows. */
@Composable
internal fun MenuSection(text: String) = Text(
    text, style = TrekType.footnote, color = Trek.colors.sectionName, maxLines = 1,
    modifier = Modifier.padding(start = 28.dp, end = 28.dp, top = 6.dp, bottom = 4.dp).semantics { heading() },
)

/** The top of a menu: what it's about, with a mark of its own, its words on as many lines as they need. */
@Composable
internal fun MenuTitle(title: String, subtitle: String?, onClick: (() -> Unit)?, mark: @Composable () -> Unit) {
    val c = Trek.colors
    Row(
        Modifier.fillMaxWidth().heightIn(min = 42.dp).then(if (onClick != null) Modifier.clickable(enabled = LocalOpen.current, role = Role.Button, onClick = onClick) else Modifier)
            .semantics(mergeDescendants = true) {}.padding(start = 27.dp, end = 24.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(13.dp),
    ) {
        Box(Modifier.width(24.dp), contentAlignment = Alignment.Center) { mark() }
        Column(Modifier.weight(1f)) {
            Text(title, style = TrekType.body, color = c.label)
            if (subtitle != null) Text(subtitle, style = TrekType.footnote, color = c.sectionName)
        }
    }
}

/** A menu's everyday few, side by side: a symbol over its words. */
@Composable
internal fun MenuGroup(vararg items: Triple<String, Int, () -> Unit>) = Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp)) {
    for ((words, icon, run) in items) Column(
        Modifier.weight(1f).heightIn(min = 57.dp).clip(RoundedCornerShape(12.dp)).clickable(enabled = LocalOpen.current, role = Role.Button, onClick = run)
            .semantics(mergeDescendants = true) {}.padding(horizontal = 2.dp, vertical = 4.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(5.dp, Alignment.CenterVertically),
    ) {
        Box(Modifier.height(24.dp), contentAlignment = Alignment.Center) { Symbol(icon, 17f, Trek.colors.label) }
        Text(words, style = TrekType.inter(12f, FontWeight.Medium), color = Trek.colors.label, textAlign = TextAlign.Center)
    }
}

/** Between a menu's groups. */
@Composable
internal fun MenuDivider() = Spacer(
    Modifier.padding(horizontal = 24.dp, vertical = 10.dp).fillMaxWidth().height(1.dp).background(Trek.colors.label.copy(alpha = 0.1f)),
)
