package dev.trek.mobile.ui.form

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.trek.mobile.R
import dev.trek.mobile.ui.BarHeight
import dev.trek.mobile.ui.GlassCircle
import dev.trek.mobile.ui.LocalGlassGround
import dev.trek.mobile.ui.LocalInSheet
import dev.trek.mobile.ui.SheetBarGap
import dev.trek.mobile.ui.aboveBars
import dev.trek.mobile.ui.TopGround
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekColors
import dev.trek.mobile.ui.theme.TrekType

// The pages Trek on iPhone builds as a SwiftUI Form: Settings and everything it opens. Sections of
// rows, edge to edge as `readableMargins` leaves them there (or on inset cards), with the section's
// name over them, a line of help under them and a hairline between rows that starts at the words.

/** Behind a form. */
val TrekColors.formGround: Color get() = sidebar

/**
 * A row's own fill, as on the iPhone: in the dark what Usage's and a bot's cards are drawn in, in
 * light what stands out from the sidebar's colour behind it.
 */
val TrekColors.rowGround: Color get() = if (dark) surface else raised

/** The hairline on that fill. */
val TrekColors.hairline: Color get() = border

/** The system's own words, darker than the look's ink: a page's title, what's typed in a field. */
val TrekColors.label: Color get() = if (dark) Color.White else Color.Black

/** The arrow of a row that opens a page. */
val TrekColors.disclosure: Color get() = if (dark) Color(0xFF5A5A5E) else Color(0xFFC5C5C7)

/** A section's name: the system's secondary label. */
val TrekColors.sectionName: Color get() = if (dark) Color(0xFF91939E) else Color(0xFF85858B)

/** Words under a title: the system's secondary label (a thread's project and branch under its name). */
val TrekColors.secondaryLabel: Color get() = if (dark) Color(0x99EBEBF5) else Color(0x993C3C43)

/** What removes something: the system's red. */
val TrekColors.destructive: Color get() = if (dark) Color(0xFFFF4245) else Color(0xFFFF383C)

/** Words in an empty field: the system's placeholder. */
val TrekColors.placeholder: Color get() = if (dark) Color(0x4DEBEBF5) else Color(0x4D3C3C43)

/**
 * A row. `textStart`: where the line under it starts. Under a section's last row the line goes from
 * edge to edge, unless `closesAtText`: the rows with a tile, and those that open a page.
 */
class FormRow internal constructor(val key: Any?, val textStart: Dp, val bare: Boolean, val closesAtText: Boolean, val content: @Composable () -> Unit)

/** The rows of one section, in order. */
class RowsScope internal constructor() {
    internal val rows = mutableListOf<FormRow>()

    /** Any content on a row, with the row's own insets around it. `textStart`: where the hairline under it starts. */
    fun row(
        key: Any? = null, textStart: Dp = 16.dp, onClick: (() -> Unit)? = null, enabled: Boolean = true, tag: String? = null,
        padding: PaddingValues = PaddingValues(horizontal = 16.dp, vertical = 15.dp), closesAtText: Boolean = false,
        pick: Pick? = null,
        /** What a tap does, for a screen reader, where the row's words don't say it. */
        clickLabel: String? = null,
        /** A row that does nothing, read as one: its name with its value. */
        oneStop: Boolean = false,
        content: @Composable RowScope.() -> Unit,
    ) {
        rows += FormRow(key, textStart, false, closesAtText) { RowBody(onClick, enabled, tag, padding, pick, clickLabel, oneStop, content) }
    }

    /** A row drawn by itself: no insets, no press, no fill (`listRowBackground(.clear)`) when `bare`. */
    fun raw(key: Any? = null, textStart: Dp = 16.dp, bare: Boolean = false, closesAtText: Boolean = false, content: @Composable () -> Unit) {
        rows += FormRow(key, textStart, bare, closesAtText, content)
    }
}

/** What a row that's chosen says it is: one of several, or any of them. */
enum class Pick { One, NotThisOne, On, Off }

@Composable
internal fun RowBody(
    onClick: (() -> Unit)?, enabled: Boolean, tag: String?, padding: PaddingValues, pick: Pick? = null, clickLabel: String? = null,
    oneStop: Boolean = false, content: @Composable RowScope.() -> Unit,
) {
    val c = Trek.colors
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val swipes = LocalRowActions.current
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp)
            // The iPhone's rows go grey under the finger, with no ripple.
            .background(if (pressed) c.text.copy(alpha = if (c.dark) 0.12f else 0.09f) else Color.Transparent)
            .then(
                when {
                    onClick == null -> Modifier
                    pick == Pick.One || pick == Pick.NotThisOne -> Modifier.selectable(pick == Pick.One, source, null, enabled, Role.RadioButton, onClick)
                    pick != null -> Modifier.toggleable(pick == Pick.On, source, null, enabled, Role.Checkbox) { onClick() }
                    else -> Modifier.clickable(source, null, enabled, clickLabel, Role.Button, onClick = onClick)
                },
            )
            .then(if (swipes.isEmpty() && !oneStop) Modifier else Modifier.semantics(mergeDescendants = true) { if (swipes.isNotEmpty()) customActions = swipes })
            .then(if (tag != null) Modifier.testTag(tag) else Modifier)
            .padding(padding),
        verticalAlignment = Alignment.CenterVertically, content = content,
    )
}

class FormScope internal constructor(private val list: LazyListScope, private val inset: Boolean, private val large: Boolean, private val subtitled: Boolean) {
    private var sections = 0
    private var footerBefore = false

    /**
     * A section: `header` over it, `footer` under it, and its rows. Nothing at all when it has no
     * rows and no words.
     */
    fun section(header: String? = null, footer: String? = null, key: Any? = null, rows: RowsScope.() -> Unit) {
        val under: (@Composable () -> Unit)? = if (footer == null) null else { { FooterText(footer) } }
        sectionOver(header, under, key, rows)
    }

    /** A section whose footer is more than words. */
    fun sectionOver(header: String?, footer: (@Composable () -> Unit)?, key: Any? = null, rows: RowsScope.() -> Unit) {
        val made = RowsScope().apply(rows).rows
        if (made.isEmpty() && header == null && footer == null) return
        val id = key ?: "section-${sections}"
        val first = sections == 0
        // The space over a section: more under a page's title than none, less after a footer.
        val top = when {
            // With no line under the page's title, the first header is nearer to it.
            first -> if (header != null) (if (large && !subtitled) 10.dp else 16.dp) else if (large) (if (subtitled) 8.dp else 0.dp) else 39.5.dp
            footerBefore -> if (header != null) 15.dp else 22.dp
            else -> if (header != null) 28.dp else 35.dp
        }
        sections += 1
        footerBefore = footer != null
        list.item("$id-top", "top") {
            if (header == null) Spacer(Modifier.height(top)) else Text(
                header, style = TrekType.body, color = Trek.colors.sectionName,
                modifier = Modifier.padding(start = if (inset) 32.dp else 16.dp, end = 16.dp, top = top, bottom = 10.dp).semantics { heading() },
            )
        }
        // Keys come from what a computer sent, too: two alike mustn't take the page down.
        val used = HashSet<Any>()
        made.forEachIndexed { i, row ->
            val named = row.key ?: i
            list.item("$id/${if (used.add(named)) named else "$named#$i"}", "row") { Ground(row, i == 0, i == made.lastIndex) }
        }
        if (footer != null) list.item("$id-footer", "footer") {
            Box(Modifier.padding(start = if (inset) 32.dp else 16.dp, end = if (inset) 32.dp else 16.dp, top = 9.dp)) { footer() }
        }
    }

    /** Anything between sections, as wide as the page. */
    fun free(key: Any, content: @Composable () -> Unit) {
        // What follows is no longer the page's first section.
        sections += 1
        footerBefore = false
        list.item(key, "free") { content() }
    }

    @Composable
    private fun Ground(row: FormRow, first: Boolean, last: Boolean) {
        val c = Trek.colors
        if (row.bare) return Box(Modifier.fillMaxWidth()) { row.content() }
        val line = c.hairline
        val shape = RoundedCornerShape(
            topStart = if (inset && first) 26.dp else 0.dp, topEnd = if (inset && first) 26.dp else 0.dp,
            bottomStart = if (inset && last) 26.dp else 0.dp, bottomEnd = if (inset && last) 26.dp else 0.dp,
        )
        Box(
            Modifier.fillMaxWidth().then(if (inset) Modifier.padding(horizontal = 16.dp) else Modifier).clip(shape).background(c.rowGround)
                .drawWithContent {
                    drawContent()
                    val w = 1.dp.toPx()
                    val start = row.textStart.toPx()
                    // Edge to edge, a section is closed off by a line above it and one under it.
                    if (!inset && first) drawLine(line, Offset(0f, w / 2), Offset(size.width, w / 2), w)
                    if (!last) drawLine(line, Offset(start, size.height - w / 2), Offset(size.width - 16.dp.toPx(), size.height - w / 2), w)
                    else if (!inset) drawLine(line, Offset(if (row.closesAtText) start else 0f, size.height - w / 2), Offset(size.width, size.height - w / 2), w)
                },
        ) { row.content() }
    }
}

@Composable
fun FooterText(text: String) = Prose(text, style = TrekType.footnote, color = Trek.colors.sectionName)

/**
 * A page of a form: its title (large, or small in the bar with the machine under it), back, and
 * its sections. `tabs`: it's shown over the tab bar, so it leaves room for it.
 */
@Composable
fun FormPage(
    title: String,
    onBack: (() -> Unit)? = null,
    subtitle: String? = null,
    large: Boolean = false,
    inset: Boolean = false,
    tabs: Boolean = true,
    list: LazyListState = rememberLazyListState(),
    trailing: @Composable RowScope.() -> Unit = {},
    below: (@Composable () -> Unit)? = null,
    belowHeight: Dp = 0.dp,
    overlay: @Composable BoxScope.() -> Unit = {},
    /** On a sheet of its own: closes it, in place of [onBack]. */
    onClose: (() -> Unit)? = null,
    content: FormScope.() -> Unit,
) {
    val c = Trek.colors
    val density = LocalDensity.current
    val under by remember(list) { derivedStateOf { list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > 0 } }
    val past by remember(list) {
        derivedStateOf { list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > with(density) { 36.dp.toPx() } }
    }
    val top = if (LocalInSheet.current) SheetBarGap else WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    CompositionLocalProvider(LocalGlassGround provides c.formGround) { Box(Modifier.fillMaxSize().background(c.formGround).imePadding().testTag("form-$title")) {
        LazyColumn(
            Modifier.fillMaxSize().testTag("form-list"), state = list,
            contentPadding = if (tabs) aboveBars(top + BarHeight + belowHeight, bottom + 20.dp) else PaddingValues(top = top + BarHeight + belowHeight, bottom = bottom + 20.dp),
        ) {
            if (large) item("form-title") {
                Column(Modifier.padding(top = 10.dp, bottom = 2.dp)) {
                    Text(
                        title, style = TrekType.largeTitle, color = c.label,
                        modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = if (subtitle.isNullOrEmpty()) 6.dp else 0.dp).semantics { heading() },
                    )
                    if (!subtitle.isNullOrEmpty()) {
                        // Tight under the title, small and grey, as the iPhone's bar has it.
                        Text(
                            subtitle, style = TrekType.inter(11f, FontWeight.Medium).copy(letterSpacing = 0.25.sp), color = c.sectionName,
                            modifier = Modifier.padding(start = 16.dp, bottom = 2.5.dp).offset(y = (-2.5).dp),
                        )
                    }
                }
            }
            FormScope(this, inset, large, !subtitle.isNullOrEmpty()).content()
        }
        TopGround(
            under = under, title = null, showTitle = false, below = belowHeight, ground = c.formGround, bar = true,
            leading = {
                onBack?.let { GlassCircle(R.drawable.ic_chevron_left, "Back", it, Modifier.testTag("back")) }
                onClose?.let { GlassCircle(R.drawable.ic_xmark, "Close", it, Modifier.testTag("close")) }
            },
            trailing = trailing, above = if (LocalInSheet.current) SheetBarGap else 0.dp,
        )
        if (!large || past) Column(
            Modifier.align(Alignment.TopCenter).padding(top = top).height(BarHeight).padding(horizontal = 72.dp),
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center,
        ) {
            Text(
                title, style = TrekType.headline, color = c.label, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center,
                modifier = if (large) Modifier else Modifier.semantics { heading() },
            )
            if (!subtitle.isNullOrEmpty()) Text(subtitle, style = TrekType.caption, color = c.sectionName, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        below?.let { Box(Modifier.align(Alignment.TopCenter).padding(top = top + BarHeight).fillMaxWidth().height(belowHeight)) { it() } }
        overlay()
    } }
}
