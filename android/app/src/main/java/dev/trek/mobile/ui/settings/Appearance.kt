package dev.trek.mobile.ui.settings

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppIconChoice
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.Appearance
import dev.trek.mobile.model.AppearanceKey
import dev.trek.mobile.model.AppearanceWords
import dev.trek.mobile.model.ArtCollection
import dev.trek.mobile.model.ArtPiece
import dev.trek.mobile.model.ArtPlacement
import dev.trek.mobile.model.ColorPair
import dev.trek.mobile.model.Drawn
import dev.trek.mobile.model.Look
import dev.trek.mobile.model.LookColors
import dev.trek.mobile.model.TextSizeChoice
import dev.trek.mobile.model.ThemeChoice
import dev.trek.mobile.model.followed
import dev.trek.mobile.ui.Markdown
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.Segmented
import dev.trek.mobile.ui.form.Checkmark
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.FormScope
import dev.trek.mobile.ui.form.RowsScope
import dev.trek.mobile.ui.form.TrekSlider
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.toggle
import dev.trek.mobile.ui.small
import dev.trek.mobile.ui.systemReduceMotion
import dev.trek.mobile.ui.picture
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import dev.trek.mobile.ui.theme.family
import dev.trek.mobile.ui.theme.line
import dev.trek.mobile.ui.TrekSymbol
import kotlin.math.roundToInt

/**
 * Settings › Appearance, kept on this phone: the Trek theme (or the computer's), light or dark,
 * app icon, text size, background art (or the computer's), motion and row density. The iPhone's
 * `AppearanceView`.
 */
@Composable
fun AppearancePage(model: AppModel, nav: Nav) {
    val ui by model.ui.collectAsStateWithLifecycle()
    val set by model.looks.appearance.collectAsStateWithLifecycle()
    val drawn by model.looks.drawn.collectAsStateWithLifecycle()
    val computers = model.lookComputers(ui)
    val followed = computers.followed(set.lookHost)
    val words = AppearanceWords(drawn, followed)
    val still = systemReduceMotion()
    fun put(key: String, value: String?) = model.looks.set(key, value)
    // A theme that's dark or light puts the phone in it too, as on the computer: Light or dark can
    // change it back.
    fun pick(look: Look) {
        put(AppearanceKey.TREK_THEME, look.id)
        when (look.mode) {
            Look.Mode.DARK -> put(AppearanceKey.THEME, ThemeChoice.DARK.key)
            Look.Mode.LIGHT -> put(AppearanceKey.THEME, ThemeChoice.LIGHT.key)
            Look.Mode.ANY -> Unit
        }
    }
    FormPage("Appearance", onBack = nav::pop, inset = true) {
        section(
            "Theme", key = "theme",
            footer = "The Mac's themes, drawn here: colours, fonts, corners and density. Match your Mac follows the one it has on, its own and its agents' themes too.",
        ) {
            lookRow(drawn.mac?.look ?: Look.Trek, "Match your Mac", words.theme, set.trekTheme == AppearanceKey.MATCH_MAC, mac = true) {
                put(AppearanceKey.TREK_THEME, null)
            }
            for (look in Look.builtIn) lookRow(look, look.name, look.description, set.trekTheme == look.id) { pick(look) }
        }
        if (computers.size > 1) section("Match your Mac follows", key = "follows") {
            for (one in computers) choice(one.name, words.lookOf(one), one.id == followed?.id, tag = "look-of-${one.id}") { model.followLookOf(one.id) }
        }
        section("Light or dark", key = "mode") {
            row("cards", padding = CardInsets) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    for (one in ThemeChoice.entries) ThemeCard(one, drawn.colors, set.theme == one, Modifier.weight(1f)) { put(AppearanceKey.THEME, one.key) }
                }
            }
        }
        section("App icon", key = "icon", footer = "Shown on the Home Screen. Night is Trek's own; Lavender and Glass are the Mac's alternatives.") {
            row("icons", padding = CardInsets) {
                for (one in AppIconChoice.entries) IconCard(one, set.icon == one, Modifier.weight(1f)) { put(AppearanceKey.ICON, one.key) }
            }
        }
        textSize(set, ::put)
        background(set, drawn, words, ::put)
        section("Motion and density", key = "motion") {
            toggle("Reduce motion", set.calm, words.motion(still), tint = { Trek.colors.done }, tag = "calm") { put(AppearanceKey.CALM, "$it") }
            toggle("Compact threads", set.compact, words.compact, tint = { Trek.colors.done }, tag = "compact") { put(AppearanceKey.COMPACT, "$it") }
        }
    }
}

private val CardInsets = PaddingValues(14.dp)

/** Nothing under the finger but the thing itself: the iPhone's plain buttons. */
@Composable
private fun Modifier.plain(name: String, on: Boolean, tag: String, onClick: () -> Unit): Modifier =
    clickable(androidx.compose.runtime.remember { MutableInteractionSource() }, null, role = Role.RadioButton, onClick = onClick)
        .semantics(mergeDescendants = true) { contentDescription = name; selected = on }.testTag(tag)

// MARK: Themes

/**
 * A theme to pick: a little picture of a thread in its colours, corners and faces, its name in its
 * own interface face, and what it is.
 */
private fun RowsScope.lookRow(look: Look, title: String, detail: String, on: Boolean, mac: Boolean = false, onClick: () -> Unit) {
    val id = if (mac) AppearanceKey.MATCH_MAC else look.id
    row(id, 22.dp, padding = PaddingValues(0.dp)) {
        val c = Trek.colors
        Row(
            Modifier.fillMaxWidth().plain("$title. $detail", on, "theme-$id", onClick).padding(horizontal = 16.dp, vertical = 11.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            LookMini(look, mac)
            Column(Modifier.weight(1f).padding(vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    title, color = c.text,
                    // Each theme's own face, at the size it has whatever theme is on.
                    style = TrekType.mono(17f, FontWeight.SemiBold).let { it.copy(fontFamily = look.uiFont.family, lineHeight = it.fontSize * look.uiFont.line) },
                )
                Text(detail, style = TrekType.footnote, color = c.muted)
            }
            Box(Modifier.size(18.dp), contentAlignment = Alignment.Center) { if (on) Checkmark(null, c.text) }
        }
    }
}

private fun colour(p: ColorPair, dark: Boolean) = Color(0xFF000000.toInt() or p.rgb(dark))

/**
 * A theme's picture: a row of a thread list and a line of an answer on its window, the composer
 * with its accent, in its corners. Match your Mac's has a laptop.
 */
@Composable
private fun LookMini(look: Look, mac: Boolean) {
    val dark = Trek.colors.dark
    val k = LookColors.of(look)
    val shape = RoundedCornerShape((10 * look.corners).dp)
    Box(
        Modifier.size(width = 66.dp, height = 58.dp).clip(shape).background(colour(k.background, dark))
            .border(1.dp, colour(k.border, dark), shape).clearAndSetSemantics {},
    ) {
        Column(Modifier.fillMaxSize().padding(6.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                Box(Modifier.size(5.dp).background(colour(k.accent, dark), CircleShape))
                Box(Modifier.size(width = 26.dp, height = 3.dp).background(colour(k.foreground, dark).copy(alpha = 0.75f), CircleShape))
            }
            Spacer(Modifier.height(5.dp))
            val fixed = with(LocalDensity.current) { 13.dp.toSp() }
            Text(
                "Aa", color = colour(k.foreground, dark),
                style = TrekType.footnote.copy(fontFamily = look.conversationFont.family, fontSize = fixed, lineHeight = fixed * look.conversationFont.line),
            )
            Spacer(Modifier.weight(1f))
            Row(
                Modifier.fillMaxWidth().height(10.dp)
                    .background(colour(k.surface, dark), RoundedCornerShape(minOf(5.0, 4 * look.corners).dp)).padding(horizontal = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.size(width = 18.dp, height = 2.5.dp).background(colour(k.muted, dark).copy(alpha = 0.6f), CircleShape))
                Spacer(Modifier.weight(1f))
                Box(Modifier.size(5.dp).background(colour(k.ember, dark), CircleShape))
            }
        }
        if (mac) Icon(
            painterResource(TrekSymbol.computer), null, tint = colour(k.muted, dark),
            modifier = Modifier.align(Alignment.TopEnd).padding(top = 3.dp, end = 5.dp).size(12.dp),
        )
    }
}

/** Light or dark with a little picture of it: a thread list in the look's colours. */
@Composable
private fun ThemeCard(choice: ThemeChoice, look: LookColors, on: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val c = Trek.colors
    val shape = RoundedCornerShape(Trek.corner(12f))
    Column(
        modifier.plain(choice.label, on, "mode-${choice.key}", onClick), horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(Modifier.fillMaxWidth().height(70.dp).clip(shape).border(if (on) 2.dp else 0.75.dp, if (on) c.text else c.border, shape)) {
            when (choice) {
                ThemeChoice.DARK -> Mini(look, true)
                ThemeChoice.LIGHT -> Mini(look, false)
                ThemeChoice.SYSTEM -> {
                    Mini(look, false)
                    Mini(look, true, Modifier.drawWithContent { clipRect(left = size.width / 2) { this@drawWithContent.drawContent() } })
                }
            }
            // Over the pictures: they'd cover the edge.
            Box(Modifier.fillMaxSize().border(if (on) 2.dp else 0.75.dp, if (on) c.text else c.border, shape))
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            if (on) SmallCheck(c.text)
            Text(choice.label, style = TrekType.inter(13f, if (on) FontWeight.SemiBold else FontWeight.Medium), color = if (on) c.text else c.muted, maxLines = 1)
        }
    }
}

@Composable
private fun SmallCheck(ink: Color) = Box(Modifier.size(13.dp), contentAlignment = Alignment.Center) {
    Icon(painterResource(R.drawable.ic_checkmark), null, tint = ink, modifier = Modifier.size(13.dp))
}

/** A sidebar, two lines of an answer, and the composer with its send dot. */
@Composable
private fun Mini(k: LookColors, dark: Boolean, modifier: Modifier = Modifier) {
    val muted = colour(k.muted, dark)
    Row(modifier.fillMaxSize()) {
        Column(
            Modifier.fillMaxHeight().background(colour(if (dark) k.surface else k.grouped, dark)).padding(start = 5.dp, end = 5.dp, top = 8.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) { repeat(3) { Box(Modifier.size(width = 11.dp, height = 2.5.dp).background(muted.copy(alpha = 0.45f), CircleShape)) } }
        Column(
            Modifier.weight(1f).fillMaxHeight().background(colour(k.background, dark)).padding(start = 8.dp, end = 8.dp, bottom = 12.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp, Alignment.Bottom),
        ) {
            Box(Modifier.size(width = 34.dp, height = 3.dp).background(muted.copy(alpha = 0.6f), CircleShape))
            Box(Modifier.size(width = 24.dp, height = 3.dp).background(muted.copy(alpha = 0.45f), CircleShape))
            Row(
                Modifier.padding(top = 4.dp).fillMaxWidth().height(10.dp).border(0.75.dp, colour(k.border, dark), RoundedCornerShape(3.dp)).padding(horizontal = 4.dp),
                horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically,
            ) { Box(Modifier.size(4.dp).background(colour(k.ember, dark), CircleShape)) }
        }
    }
}

// MARK: App icon

/** An app icon to pick: the icon, its name under it, a ring round the chosen one. */
@Composable
private fun IconCard(choice: AppIconChoice, on: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val c = Trek.colors
    Box(modifier, contentAlignment = Alignment.Center) {
        Column(
            Modifier.plain("${choice.label} icon", on, "icon-${choice.key}", onClick), horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Image(
                painterResource(choice.picture), null,
                modifier = Modifier.then(if (on) Modifier.border(2.dp, c.text, RoundedCornerShape(17.dp)) else Modifier)
                    .padding(4.dp).size(58.dp).clip(RoundedCornerShape(13.5.dp)),
            )
            Text(choice.label, style = TrekType.inter(13f, if (on) FontWeight.SemiBold else FontWeight.Medium), color = if (on) c.text else c.muted)
        }
    }
}

// MARK: Text size

private fun FormScope.textSize(set: Appearance, put: (String, String?) -> Unit) = section("Text size", key = "text") {
    val size = set.textSize
    toggle("Match phone", size == TextSizeChoice.SYSTEM, tint = { Trek.colors.done }, tag = "text-system") {
        put(AppearanceKey.TEXT_SIZE, (if (it) TextSizeChoice.SYSTEM else TextSizeChoice.LARGE).key)
    }
    if (size != TextSizeChoice.SYSTEM) row("size") {
        val c = Trek.colors
        val steps = TextSizeChoice.steps
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                SizeMark(R.drawable.ic_textformat_size_smaller)
                TrekSlider(
                    steps.indexOf(size).coerceAtLeast(0).toFloat(), { put(AppearanceKey.TEXT_SIZE, steps[it.roundToInt()].key) },
                    "Text size", size.label, Modifier.weight(1f).testTag("text-size"), 0f..(steps.size - 1).toFloat(), steps.size,
                )
                SizeMark(R.drawable.ic_textformat_size_larger)
            }
            Text(size.label, style = TrekType.inter(13f, FontWeight.Medium), color = c.muted, modifier = Modifier.clearAndSetSemantics {})
        }
    }
    row("sample") { TextSample() }
}

/** The letters at a text slider's ends. */
@Composable
private fun SizeMark(icon: Int) = Icon(painterResource(icon), null, tint = Trek.colors.muted, modifier = Modifier.size(20.dp))

/** How an answer reads at this size and in this theme, file chips included. */
@Composable
private fun TextSample() {
    val c = Trek.colors
    Column(Modifier.padding(vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Markdown("Moved the expiry check under the lock in `session.rs` and added a test to `Cargo.toml`.", color = c.label)
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Pill("Working", c.working)
            Pill("Approval", c.emberInk)
        }
    }
}

@Composable
private fun Pill(words: String, ink: Color) = Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
    Box(Modifier.size(7.dp).background(ink, CircleShape))
    Text(words, style = TrekType.inter(13f, FontWeight.Medium), color = ink)
}

// MARK: Background

/**
 * Background art: the computer's, none, or a piece of one of the four collections, and for the
 * phone's own Classic art where it shows; Dim for the phone's own.
 */
private fun FormScope.background(set: Appearance, drawn: Drawn, words: AppearanceWords, put: (String, String?) -> Unit) {
    val own = ArtPiece.named(set.background)
    section("Background", key = "art", footer = "Art lies under a veil of the theme's ground, just enough that text keeps 4.5:1 against it.") {
        choice("Match your Mac", words.art, set.background == AppearanceKey.MATCH_MAC, tag = "art-mac") { put(AppearanceKey.BACKGROUND, null) }
        choice("None", "The plain ground", set.background == "none", tag = "art-none") { put(AppearanceKey.BACKGROUND, "none") }
    }
    for (collection in ArtCollection.entries) {
        val credit = own?.takeIf { it.collection == collection }?.credit.orEmpty()
        section(collection.title, key = "art-${collection.key}", footer = listOf(collection.note, credit).filter { it.isNotEmpty() }.joinToString(" ")) {
            raw("pieces") {
                Row(
                    Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 14.dp, vertical = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    for (piece in ArtPiece.all.filter { it.collection == collection }) PieceTile(piece, own == piece) { put(AppearanceKey.BACKGROUND, piece.spec) }
                }
            }
        }
    }
    if (own != null) section(own.name, key = "own", footer = AppearanceWords.placement(own, set.placement)) {
        if (own.collection.placement == null) row("where", padding = PaddingValues(horizontal = 16.dp, vertical = 10.dp)) {
            Segmented(ArtPlacement.entries.map { it.key to it.label }, set.placement.key) { put(AppearanceKey.PLACEMENT, it) }
        }
        row("dim") {
            val c = Trek.colors
            val percent = "${(set.dim * 100).roundToInt()}%"
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Row(Modifier.clearAndSetSemantics {}) {
                    Text("Dim", style = TrekType.body, color = c.label, modifier = Modifier.weight(1f))
                    Text(percent, style = TrekType.body.copy(fontFeatureSettings = TrekType.tabular), color = c.muted)
                }
                TrekSlider(set.dim.toFloat(), { put(AppearanceKey.DIM, "$it") }, "Dim", percent, Modifier.testTag("dim"), 0f..0.9f)
            }
        }
    }
}

/** What it is, a line about it, and a tick on the one picked. */
private fun RowsScope.choice(title: String, detail: String, on: Boolean, tag: String, onClick: () -> Unit) = row(tag, padding = PaddingValues(0.dp)) {
    val c = Trek.colors
    Row(
        Modifier.fillMaxWidth().plain("$title. $detail", on, tag, onClick).padding(horizontal = 16.dp, vertical = 15.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = TrekType.body, color = c.text)
            Text(detail, style = TrekType.footnote, color = c.muted)
        }
        Box(Modifier.size(18.dp), contentAlignment = Alignment.Center) { if (on) Checkmark(null, c.text) }
    }
}

/** A piece to pick: its phone-shaped picture (Night or Paper, as the phone is), its name under. */
@Composable
private fun PieceTile(piece: ArtPiece, on: Boolean, onClick: () -> Unit) {
    val c = Trek.colors
    Column(
        Modifier.width(66.dp).plain(piece.name, on, "piece-${piece.key}", onClick), horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Image(
            painterResource(piece.small), null, contentScale = ContentScale.Crop,
            modifier = Modifier.then(if (on) Modifier.border(2.dp, c.text, RoundedCornerShape(Trek.corner(11f))) else Modifier)
                .padding(3.dp).size(width = 52.dp, height = 104.dp).clip(RoundedCornerShape(Trek.corner(9f))),
        )
        Text(
            piece.name, style = TrekType.inter(12f, if (on) FontWeight.SemiBold else FontWeight.Medium), color = if (on) c.text else c.muted,
            maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center,
        )
    }
}
