package dev.trek.mobile.ui.cards

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.trek.mobile.R
import dev.trek.mobile.proto.CardAction
import dev.trek.mobile.proto.CardKind
import dev.trek.mobile.proto.CheckState
import dev.trek.mobile.proto.RemoteCard
import dev.trek.mobile.model.summary
import dev.trek.mobile.ui.pressable
import dev.trek.mobile.ui.reduceMotion
import dev.trek.mobile.ui.sym
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import dev.trek.mobile.ui.TrekSymbol
import kotlinx.coroutines.delay

// What the live cards (PrCard, RunCard, ReleaseCard) and the composer's chip are made of, as Trek
// on iPhone has them (ios/Trek/Views/Cards/CardParts.swift): the computer card's verdict colours and
// neutrals, its tile, badge, branch pill, state marks and buttons, at the phone's sizes. Colour only
// for verdicts; the rest is the page's own ink. Light or dark as Trek is set (Trek.colors.dark).
//
// Glyphs are the iPhone's card set (card_* drawables: lucide's, at a heavier stroke), and its
// SF Symbols (ic_* drawables) in the menu and the plain card, sized as icons.md says (points x 1.2).

/**
 * Presses a card's button on the computer. `done` gets the computer's refusal, or null once it
 * took it: a refused press lets its button go back from busy.
 */
typealias CardAct = (CardAction, done: (String?) -> Unit) -> Unit

// MARK: Colour

/**
 * A verdict colour, as the computer's cards have it: a mark for dots and glyphs, a text shade for
 * words, and the washes behind tiles, badges and links. `CAUTION` (conflicts) is the page's ink,
 * not a hue: its glyph and words say it, and red stays for what failed.
 */
enum class CardHue(private val mark: Long, private val text: Long, private val darkMark: Long, private val darkText: Long) {
    GREEN(0x2FC261, 0x1E8A4C, 0x34C77B, 0x63D9A0),
    CAUTION(0x1A1A1C, 0x1A1A1C, 0xE4E4E7, 0xE4E4E7),
    RED(0xE5484D, 0xC6283D, 0xFF5A5F, 0xFF8A8D),
    BLUE(0x4A8CF0, 0x3B5BAB, 0x5AA9FF, 0x8CC2FF),
    PURPLE(0x8B5CF6, 0x6227AD, 0xA27BF7, 0xC4B0FF);

    @Composable fun mark(): Color = rgb(if (Trek.colors.dark) darkMark else mark)
    @Composable fun text(): Color = rgb(if (Trek.colors.dark) darkText else text)
    /** Behind a tile or a badge: pale on Paper, stronger on Night, where a pale wash disappears. */
    @Composable fun wash(): Color = cardColor(mark, 0.075f, darkMark, 0.13f)
    /** Behind a finished card's link. */
    @Composable fun tint(): Color = cardColor(mark, 0.09f, darkMark, 0.14f)
}

private fun rgb(hex: Long): Color = Color(0xFF000000 or hex)

/** `light` at `la` on Paper, `dark` at `da` on Night. */
@Composable
internal fun cardColor(light: Long, la: Float, dark: Long, da: Float): Color =
    if (Trek.colors.dark) rgb(dark).copy(alpha = da) else rgb(light).copy(alpha = la)

/** The cards' neutrals: the page's foreground at low strength, so they sit right on Paper and Night. */
object CardInk {
    private const val FG = 0x1A1A1CL
    private const val FG_DARK = 0xE4E4E7L
    val fill: Color @Composable get() = cardColor(FG, 0.025f, FG_DARK, 0.025f)
    val hairline: Color @Composable get() = cardColor(FG, 0.1f, FG_DARK, 0.1f)
    val divider: Color @Composable get() = cardColor(FG, 0.07f, FG_DARK, 0.07f)
    val pill: Color @Composable get() = cardColor(FG, 0.045f, FG_DARK, 0.075f)
    val mono: Color @Composable get() = cardColor(FG, 0.52f, FG_DARK, 0.58f)
    val dot: Color @Composable get() = cardColor(FG, 0.32f, FG_DARK, 0.36f)
    val button: Color @Composable get() = cardColor(FG, 0.92f, FG_DARK, 0.92f)
    val onButton: Color @Composable get() = Trek.colors.window
    /** The chip: the page's own colour, a touch lifted on Night so the pill reads. */
    val chipFill: Color @Composable get() = cardColor(0xFFFFFF, 1f, 0x131314, 1f)
    val chipBorder: Color @Composable get() = cardColor(FG, 0.085f, FG_DARK, 0.12f)
}

/** One of the cards' lucide glyphs. */
@Composable
fun CardIcon(icon: Int, size: Dp, tint: Color, modifier: Modifier = Modifier) {
    Icon(painterResource(icon), null, modifier.size(size), tint = tint)
}

// MARK: Pieces

/** A 28dp round tile with a 14dp glyph: the header's and the outcome's lead. */
@Composable
fun CardTile(icon: Int, hue: CardHue?) {
    Box(Modifier.size(28.dp).clip(CircleShape).background(hue?.wash() ?: CardInk.pill), contentAlignment = Alignment.Center) {
        CardIcon(icon, 14.dp, hue?.text() ?: Trek.colors.muted)
    }
}

/** The header's badge: a pull request's state, a release's channel, a run's trigger. */
data class Badge(val label: String, val hue: CardHue? = null, val icon: Int? = null)

@Composable
fun CardBadge(badge: Badge) {
    val ink = badge.hue?.text() ?: Trek.colors.muted
    Row(
        Modifier.clip(CircleShape).background(badge.hue?.wash() ?: CardInk.pill).padding(horizontal = 9.dp, vertical = 3.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        badge.icon?.let { CardIcon(it, 11.dp, ink) }
        Text(badge.label, style = TrekType.inter(12f, FontWeight.Medium), color = ink, maxLines = 1, softWrap = false)
    }
}

/** A branch or commit: mono on a soft square pill. */
@Composable
fun MonoPill(text: String) {
    Text(
        text, style = TrekType.mono(11f), color = CardInk.mono, maxLines = 1, overflow = TextOverflow.MiddleEllipsis,
        modifier = Modifier.clip(RoundedCornerShape(4.dp)).background(CardInk.pill).padding(horizontal = 5.dp, vertical = 1.dp),
    )
}

/**
 * The busy mark: three quarters of a ring running round a faint track; still when animations are
 * off.
 */
@Composable
fun RingSpinner(size: Dp, color: Color = Trek.colors.muted, modifier: Modifier = Modifier) {
    val still = reduceMotion()
    val turn = if (still) 0f else {
        val t = rememberInfiniteTransition(label = "ring")
        t.animateFloat(0f, 1f, infiniteRepeatable(tween(900, easing = LinearEasing), RepeatMode.Restart), label = "turn").value
    }
    Canvas(modifier.size(size).padding(0.7.dp).clearAndSetSemantics { }) {
        val w = 1.4.dp.toPx()
        val inset = w / 2
        val arc = androidx.compose.ui.geometry.Size(this.size.width - w, this.size.height - w)
        drawCircle(color.copy(alpha = color.alpha * 0.15f), radius = (this.size.minDimension - w) / 2, style = Stroke(w))
        rotate(360f * turn) {
            drawArc(color, -90f, 270f, false, topLeft = Offset(inset, inset), size = arc, style = Stroke(w, cap = StrokeCap.Round))
        }
    }
}

/** A check's or job's state: a green tick, a red cross, a spinner, a dotted ring (queued) or a ring with a dash (skipped). */
@Composable
fun StateMark(state: CheckState) {
    val window = Trek.colors.window
    Box(Modifier.size(16.dp), contentAlignment = Alignment.Center) {
        when (state) {
            CheckState.PASS -> Glyph(CardHue.GREEN.mark(), window, cross = false)
            CheckState.FAIL -> Glyph(CardHue.RED.mark(), window, cross = true)
            CheckState.RUNNING -> RingSpinner(15.dp, CardHue.BLUE.mark())
            CheckState.QUEUED -> {
                val dot = CardInk.dot
                Canvas(Modifier.size(16.dp).padding(1.5.dp)) {
                    val w = 1.4.dp.toPx()
                    val d = 2.dp.toPx()
                    drawCircle(dot, radius = (size.minDimension - w) / 2, style = Stroke(w, pathEffect = PathEffect.dashPathEffect(floatArrayOf(d, d))))
                }
            }
            CheckState.SKIPPED -> {
                val dot = CardInk.dot
                val muted = Trek.colors.muted
                Canvas(Modifier.size(16.dp).padding(1.5.dp)) {
                    val w = 1.4.dp.toPx()
                    drawCircle(dot, radius = (size.minDimension - w) / 2, style = Stroke(w))
                    val half = 3.dp.toPx()
                    drawLine(muted, Offset(center.x - half, center.y), Offset(center.x + half, center.y), w, StrokeCap.Round)
                }
            }
        }
    }
}

/** A filled circle with the iPhone's mark-check or mark-x, 10 of its 16, in the page's colour. */
@Composable
private fun Glyph(fill: Color, ink: Color, cross: Boolean) {
    Box(Modifier.size(16.dp).background(fill, CircleShape), contentAlignment = Alignment.Center) {
        CardIcon(if (cross) R.drawable.card_mark_x else R.drawable.card_mark_check, 10.dp, ink)
    }
}

/** The section's label: "JOBS (3) · 2 of 3 passed". */
@Composable
fun CardSectionLabel(head: String, state: String?) {
    val style = TrekType.inter(12f, FontWeight.Medium)
    Row(
        Modifier.fillMaxWidth().padding(start = 14.dp, end = 14.dp, top = 11.dp, bottom = 3.dp),
        horizontalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        val muted = Trek.colors.muted
        Text(head, style = style.copy(letterSpacing = 0.3.sp), color = muted, maxLines = 1)
        if (!state.isNullOrEmpty()) {
            Text("·", style = style, color = muted)
            Text(state, style = style, color = muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** A check or job: its mark, its name, and (jobs) how long it took. */
@Composable
fun CardJobRow(state: CheckState, label: String, time: String = "") {
    val c = Trek.colors
    val tone = when (state) {
        CheckState.RUNNING -> CardHue.BLUE.text()
        CheckState.FAIL -> CardHue.RED.text()
        CheckState.QUEUED, CheckState.SKIPPED -> c.muted
        CheckState.PASS -> c.text
    }
    Row(
        Modifier.fillMaxWidth().heightIn(min = 34.dp).padding(horizontal = 14.dp)
            .semantics(mergeDescendants = true) { stateDescription = spoken(state) },
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        StateMark(state)
        Text(label, style = TrekType.inter(14f), color = tone, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        if (time.isNotEmpty()) {
            Text(
                time, style = TrekType.mono(12f).copy(fontFeatureSettings = TrekType.tabular),
                color = if (state == CheckState.FAIL) CardHue.RED.text() else c.muted,
            )
        }
    }
}

private fun spoken(s: CheckState) = when (s) {
    CheckState.PASS -> "passed"
    CheckState.FAIL -> "failed"
    CheckState.RUNNING -> "running"
    CheckState.QUEUED -> "queued"
    CheckState.SKIPPED -> "skipped"
}

/** The card's hairline between its parts. */
@Composable
fun CardDivider() {
    Box(Modifier.fillMaxWidth().heightIn(min = 0.5.dp, max = 0.5.dp).background(CardInk.divider))
}

// MARK: Buttons

/** How a card's button looks: dark while it asks for a tap, light beside it, busy once pressed, a tinted link once there's only looking left. */
sealed interface ButtonLook {
    data object Dark : ButtonLook
    data object Light : ButtonLook
    data object Busy : ButtonLook
    data class Link(val hue: CardHue) : ButtonLook
}

/** A card's button. */
data class CardButtonSpec(val label: String, val look: ButtonLook, val icon: Int? = null, val onClick: () -> Unit = {})

@Composable
fun CardButton(spec: CardButtonSpec) {
    val c = Trek.colors
    val link = spec.look as? ButtonLook.Link
    val busy = spec.look == ButtonLook.Busy
    val ink = when (spec.look) {
        ButtonLook.Dark -> CardInk.onButton
        ButtonLook.Light -> c.text.copy(alpha = 0.85f)
        ButtonLook.Busy -> c.muted
        is ButtonLook.Link -> spec.look.hue.text()
    }
    val fill = when (spec.look) {
        ButtonLook.Dark -> CardInk.button
        ButtonLook.Light, ButtonLook.Busy -> CardInk.pill
        is ButtonLook.Link -> spec.look.hue.tint()
    }
    val source = remember { MutableInteractionSource() }
    Row(
        // 34dp to see and to lay out, as the iPhone's; 48dp to touch, which Compose widens a small
        // button's touch to at the input, outside its shape and without taking room in its row.
        Modifier.heightIn(min = 34.dp).cardPress(source)
            .clickable(source, indication = null, enabled = !busy, role = Role.Button, onClick = spec.onClick)
            .clip(CircleShape).background(fill)
            .padding(horizontal = if (link != null) 12.dp else 16.dp)
            .testTag("card-button-${spec.label}"),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(if (link != null) 3.dp else 6.dp),
    ) {
        when {
            busy -> RingSpinner(13.dp)
            spec.look == ButtonLook.Dark && spec.icon != null -> CardIcon(spec.icon, 13.dp, ink)
        }
        Text(spec.label, style = TrekType.inter(14f, FontWeight.Medium), color = ink, maxLines = 1, softWrap = false)
        if (link != null) CardIcon(R.drawable.card_arrow_up_right, 12.dp, ink)
    }
}

/** A press that dims a little and sinks a touch. */
private fun Modifier.cardPress(source: MutableInteractionSource): Modifier = pressable(source)

// MARK: Layout

/**
 * The card's frame: the header, what's under it, the outcome, on the soft fill with a hairline. A
 * tap on the header opens it on GitHub; a long press on it offers the links (TalkBack: its actions).
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun CardFrame(card: RemoteCard, header: HeaderSpec, content: @Composable ColumnScope.() -> Unit, footer: @Composable ColumnScope.() -> Unit) {
    val shape = RoundedCornerShape(Trek.corner(14f))
    val uri = LocalUriHandler.current
    val context = LocalContext.current
    var menu by remember { mutableStateOf(false) }
    val url = card.url
    val notes = card.notesUrl
    val hasMenu = url != null || notes != null
    Column(
        Modifier.fillMaxWidth().clip(shape).background(CardInk.fill).border(0.75.dp, CardInk.hairline, shape)
            .testTag("card-${card.kind.wire}"),
    ) {
        Box {
            val open = { u: String -> runCatching { uri.openUri(u) }; Unit }
            Box(
                Modifier.fillMaxWidth()
                    .then(
                        if (hasMenu) Modifier.combinedClickable(onLongClick = { menu = true }) {
                            if (url != null) open(url) else menu = true
                        } else Modifier,
                    )
                    // One element for TalkBack: what the header says, opening it, and the menu's links as actions.
                    .clearAndSetSemantics {
                        contentDescription = header.spoken
                        if (url != null) {
                            role = Role.Button
                            onClick("Open it on GitHub") { open(url); true }
                        }
                        customActions = buildList {
                            if (url != null) add(CustomAccessibilityAction("Copy link") { copyLink(context, url); true })
                            if (notes != null) add(CustomAccessibilityAction("Release notes") { open(notes); true })
                        }
                    },
            ) { CardHeader(header) }
            if (hasMenu) CardMenu(card, menu) { menu = false }
        }
        content()
        footer()
    }
}

private fun copyLink(context: Context, url: String) {
    (context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager)?.setPrimaryClip(ClipData.newPlainText("Link", url))
}

/** Open and copy, for the card's long press. */
@Composable
private fun CardMenu(card: RemoteCard, open: Boolean, onDismiss: () -> Unit) {
    val c = Trek.colors
    val uri = LocalUriHandler.current
    val context = LocalContext.current
    DropdownMenu(open, onDismiss, shape = RoundedCornerShape(16.dp), containerColor = c.raised) {
        card.url?.let { url ->
            MenuRow("Open on GitHub", R.drawable.ic_safari) { onDismiss(); runCatching { uri.openUri(url) } }
            MenuRow("Copy link", R.drawable.ic_link) { onDismiss(); copyLink(context, url) }
        }
        card.notesUrl?.let { notes ->
            MenuRow("Release notes", TrekSymbol.read) { onDismiss(); runCatching { uri.openUri(notes) } }
        }
    }
}

@Composable
private fun MenuRow(label: String, icon: Int, onClick: () -> Unit) {
    val c = Trek.colors
    DropdownMenuItem(
        text = { Text(label, style = TrekType.body, color = c.text) },
        // SF Symbols at the size of the row's text (17 points x 1.2).
        leadingIcon = { Icon(painterResource(icon), null, tint = c.text, modifier = Modifier.size(sym(17f))) },
        onClick = onClick,
    )
}

/** What a header's meta line holds. */
sealed interface Meta {
    data class Pill(val text: String) : Meta
    data object Arrow : Meta
    data class Words(val text: String) : Meta
    data class Lines(val added: Int, val removed: Int) : Meta
}

/** Title, meta line and badge: what every card starts with. */
data class HeaderSpec(
    val icon: Int,
    val hue: CardHue?,
    /** The strong name, then what it's about (muted for a pull request's number). */
    val name: String,
    val rest: String? = null,
    val restMuted: Boolean = false,
    val badge: Badge? = null,
    val meta: List<Meta> = emptyList(),
) {
    /** What TalkBack reads for the header: its title, badge and meta line, in words. */
    val spoken: String get() = buildList {
        add(listOfNotNull(name, rest?.takeIf { it.isNotEmpty() }).joinToString(" "))
        badge?.let { add(it.label) }
        val line = meta.joinToString(" ") { m ->
            when (m) {
                is Meta.Pill -> m.text
                Meta.Arrow -> "into"
                is Meta.Words -> m.text
                is Meta.Lines -> "${m.added} added, ${m.removed} removed"
            }
        }
        if (line.isNotEmpty()) add(line)
    }.joinToString(", ")
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun CardHeader(h: HeaderSpec) {
    val c = Trek.colors
    Row(
        Modifier.fillMaxWidth().padding(start = 14.dp, end = 14.dp, top = 14.dp, bottom = 12.dp),
        verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(11.dp),
    ) {
        CardTile(h.icon, h.hue)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Row(verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                val title = buildAnnotatedString {
                    withStyle(SpanStyle(fontWeight = FontWeight.SemiBold, color = c.text)) { append(h.name) }
                    if (!h.rest.isNullOrEmpty()) {
                        withStyle(SpanStyle(color = if (h.restMuted) c.muted else c.text.copy(alpha = 0.82f))) { append(" " + h.rest) }
                    }
                }
                // 20dp lines, as the design sets Inter 15.
                Text(
                    // Up to six lines at the largest text sizes, as the iPhone's accessibility sizes.
                    title, style = TrekType.inter(15f, extraLine = 1.85f), overflow = TextOverflow.Ellipsis,
                    maxLines = if (TrekType.scale >= 1.5f) 6 else 2,
                    modifier = Modifier.weight(1f).padding(vertical = 1.dp),
                )
                h.badge?.let { CardBadge(it) }
            }
            if (h.meta.isNotEmpty()) FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(4.dp),
                itemVerticalAlignment = Alignment.CenterVertically,
            ) {
                for (m in h.meta) when (m) {
                    is Meta.Pill -> MonoPill(m.text)
                    Meta.Arrow -> Text("→", style = TrekType.inter(11f), color = c.muted.copy(alpha = 0.85f))
                    is Meta.Words -> Text(m.text, style = TrekType.inter(13f).copy(fontFeatureSettings = TrekType.tabular), color = c.muted, maxLines = 1)
                    is Meta.Lines -> Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                        Text("+${m.added}", style = TrekType.inter(13f), color = CardHue.GREEN.text())
                        Text("−${m.removed}", style = TrekType.inter(13f), color = CardHue.RED.text())
                    }
                }
            }
        }
    }
}

/**
 * The outcome under a card: a tile, what happened and a line about it, an action beside it, and
 * any files it names and buttons under it.
 */
@Composable
fun CardOutcome(
    icon: Int,
    hue: CardHue?,
    title: String,
    detail: String,
    inline: CardButtonSpec? = null,
    files: (@Composable () -> Unit)? = null,
    actions: (@Composable () -> Unit)? = null,
) {
    val c = Trek.colors
    Column(
        Modifier.fillMaxWidth().padding(start = 14.dp, end = 14.dp, top = 13.dp, bottom = 14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(11.dp)) {
            CardTile(icon, hue)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(1.dp)) {
                Text(title, style = TrekType.inter(15f, FontWeight.Medium), color = c.text)
                if (detail.isNotEmpty()) Text(detail, style = TrekType.inter(13f), color = c.muted, maxLines = 3, overflow = TextOverflow.Ellipsis)
            }
            inline?.let { CardButton(it) }
        }
        files?.invoke()
        actions?.invoke()
    }
}

/** The buttons row under an outcome, to the right. */
@Composable
fun CardActions(content: @Composable () -> Unit) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End), verticalAlignment = Alignment.CenterVertically) {
        content()
    }
}

/** A spinner and what's happening, under a header: "Pushing 3 commits to origin". */
@Composable
fun CardStep(text: String) {
    Row(
        Modifier.fillMaxWidth().padding(start = 14.dp, end = 14.dp, top = 12.dp, bottom = 13.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        RingSpinner(14.dp)
        Text(text, style = TrekType.inter(14f), color = Trek.colors.muted)
    }
}

// MARK: The card for an item

/**
 * The card a `card` item stands for: a pull request's, a run's or a release's. `act` presses one
 * of its buttons on the computer (null: this computer doesn't take them from the phone).
 */
@Composable
fun LiveCard(card: RemoteCard, act: CardAct?) {
    when (card.kind) {
        CardKind.PR -> PrCard(card, act)
        CardKind.RUN -> RunCard(card, act)
        CardKind.RELEASE -> ReleaseCard(card, act)
        CardKind.OTHER -> Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Icon(painterResource(TrekSymbol.about), null, tint = Trek.colors.muted, modifier = Modifier.padding(top = 1.dp).size(sym(15f)))
            Text(card.summary, style = TrekType.subheadline, color = Trek.colors.muted)
        }
    }
}

/** The clock a card's times are told by: ticking each second while something's under way, still once it's done. */
@Composable
fun cardNow(live: Boolean): Long {
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(live) {
        now = System.currentTimeMillis()
        while (live) {
            delay(1_000)
            now = System.currentTimeMillis()
        }
    }
    return now
}
