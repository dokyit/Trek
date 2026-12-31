package dev.trek.mobile.ui.integrations

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.*
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.Clock
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.connected
import dev.trek.mobile.model.waitingWords
import dev.trek.mobile.proto.BotRuns
import dev.trek.mobile.ui.CheckRow
import dev.trek.mobile.ui.GlassCircle
import dev.trek.mobile.ui.Haptics
import dev.trek.mobile.ui.Symbol
import dev.trek.mobile.ui.TrekMenu
import dev.trek.mobile.ui.TrekSymbol
import dev.trek.mobile.ui.form.FormField
import dev.trek.mobile.ui.form.SmallSpinner
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.form.TrekSwitch
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

// The parts New bot, a bot's Edit and memory pages and Clone a project share: the page with its bar, a labelled
// part of the form, what's picked from a menu, when it runs, and the text fields.

/** As wide as a form or a list gets on a tablet, as the iPad's. */
private val ReadableWidth = 760.dp

@Composable
internal fun formShape(): Shape = RoundedCornerShape(Trek.corner(14f))

/**
 * A page of a bot's: Back, its title, what the bar does (`action`), and what's under it. While the
 * computer is asked (`busy`) there's no way back: a refusal would find the words gone.
 * `closes`: it's a sheet's only page, which Back closes.
 */
@Composable
internal fun BotFormPage(
    title: String, back: () -> Unit, modifier: Modifier = Modifier, gap: Dp = 24.dp, busy: Boolean = false, closes: Boolean = false,
    action: @Composable () -> Unit = { Spacer(Modifier.size(44.dp)) }, content: @Composable ColumnScope.() -> Unit,
) {
    val c = Trek.colors
    BackHandler(enabled = busy) {}
    Column(modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            if (closes) GlassCircle(R.drawable.ic_xmark, "Close", back, Modifier.testTag("close"), enabled = !busy)
            else GlassCircle(R.drawable.ic_chevron_left, "Back", back, enabled = !busy)
            Text(title, Modifier.weight(1f).padding(horizontal = 8.dp).semantics { heading() }, style = TrekType.headline, color = c.text,
                textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis)
            action()
        }
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), horizontalAlignment = Alignment.CenterHorizontally) {
            Column(Modifier.widthIn(max = ReadableWidth).fillMaxWidth().padding(horizontal = 16.dp).padding(top = 8.dp, bottom = 28.dp),
                verticalArrangement = Arrangement.spacedBy(gap), content = content)
        }
    }
}

/** A plain word that does something: in a bar, or under a form. */
@Composable
internal fun BotWord(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, color: Color = Trek.colors.text, weight: FontWeight = FontWeight.SemiBold) {
    Box(modifier.heightIn(min = 48.dp).clip(RoundedCornerShape(8.dp)).clickable(enabled = enabled, role = Role.Button, onClick = onClick).padding(horizontal = 8.dp),
        contentAlignment = Alignment.Center) {
        Text(text, style = TrekType.inter(15f, weight), color = if (enabled) color else Trek.colors.muted.copy(alpha = .6f))
    }
}

@Composable
internal fun BotHeading(title: String, modifier: Modifier = Modifier) =
    Text(title, modifier.semantics { heading() }, color = Trek.colors.muted, style = TrekType.inter(13f, FontWeight.SemiBold))

/** Said under a part of the form. */
@Composable
internal fun BotNote(text: String) = Text(text, Modifier.padding(horizontal = 16.dp), color = Trek.colors.muted, style = TrekType.footnote)

/** A heading over a part of a bot's form, and what's said under it. */
@Composable
internal fun BotFormPart(title: String, note: String? = null, content: @Composable ColumnScope.() -> Unit) =
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        BotHeading(title)
        content()
        note?.let { BotNote(it) }
    }

/** The card a form's fields and switches stand on. */
@Composable
internal fun BotFormCard(content: @Composable ColumnScope.() -> Unit) {
    val c = Trek.colors
    val shape = formShape()
    Column(Modifier.fillMaxWidth().clip(shape).background(c.surface).border(.5.dp, c.border, shape), content = content)
}

@Composable
internal fun BotDivider() = HorizontalDivider(thickness = .5.dp, color = Trek.colors.border)

/** A field on a form's card. `plain`: names and addresses, which no keyboard should change. */
@Composable
internal fun BotCardField(label: String, value: String, lines: IntRange = 1..1, plain: Boolean = false, modifier: Modifier = Modifier, set: (String) -> Unit) =
    FormField(label, value, set, modifier.padding(horizontal = 14.dp, vertical = 15.dp), plain = plain, minLines = lines.first, maxLines = lines.last, style = TrekType.subheadline)

/** The bot's name, or what it's for, under its character. */
@Composable
internal fun BotWhoField(label: String, value: String, name: Boolean, set: (String) -> Unit) {
    val c = Trek.colors
    val style = (if (name) TrekType.inter(22f, FontWeight.Bold) else TrekType.subheadline).copy(textAlign = TextAlign.Center)
    BasicTextField(value, set, Modifier.fillMaxWidth().padding(horizontal = 24.dp).semantics { contentDescription = label },
        textStyle = style.copy(color = if (name) c.text else c.muted), cursorBrush = SolidColor(c.text), singleLine = name,
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences),
        decorationBox = { field ->
            Box(Modifier.fillMaxWidth().heightIn(min = if (name) 0.dp else 32.dp), contentAlignment = Alignment.Center) {
                if (value.isEmpty()) Text(label, Modifier.fillMaxWidth().clearAndSetSemantics {}, color = c.muted, style = style)
                field()
            }
        })
}

/** What's picked from a menu, on a card of its own (`bare`: a line of the card it's in): with its `label` at the start, or by itself. */
@Composable
internal fun BotChoice(title: String, options: List<String>, label: String? = null, high: Dp = 48.dp, shape: Shape = formShape(), bare: Boolean = false, on: Int = options.indexOf(title), pick: (Int) -> Unit) {
    val c = Trek.colors
    var open by remember { mutableStateOf(false) }
    Box {
        Row((if (bare) Modifier.fillMaxWidth() else Modifier.fillMaxWidth().clip(shape).background(c.surface).border(.5.dp, c.border, shape))
            .clickable { open = true }.heightIn(min = high).padding(horizontal = 16.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            if (label != null) Text(label, Modifier.weight(1f), style = TrekType.subheadline, color = c.text)
            Text(title, Modifier.weight(2f, fill = label != null), style = TrekType.subheadline, color = c.text,
                textAlign = if (label != null) TextAlign.End else TextAlign.Start)
            Icon(painterResource(R.drawable.ic_chevron_up_chevron_down), null, Modifier.size(14.dp), tint = c.text)
        }
        TrekMenu(open, { open = false }) {
            options.forEachIndexed { i, option -> CheckRow(option, i == on) { open = false; pick(i) } }
        }
    }
}

/** A switch with its words; the whole row turns it. */
@Composable
internal fun BotSwitchRow(title: String, note: String, on: Boolean, set: (Boolean) -> Unit) {
    val c = Trek.colors
    val view = LocalView.current
    Row(Modifier.fillMaxWidth().toggleable(value = on, role = Role.Switch) { Haptics.tick(view); set(it) }
        .heightIn(min = 48.dp).padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = TrekType.subheadline, color = c.text)
            if (note.isNotBlank()) Text(note, style = TrekType.footnote, color = c.muted)
        }
        TrekSwitch(on)
    }
}

/**
 * When it runs by itself, picked, and what to do each time. `runs` is null for a schedule this app
 * can't read, shown in the computer's words (`other`) until another is picked. `routine` is null
 * where its words are too long to change here.
 */
@Composable
internal fun BotRunsFields(runs: BotRuns?, other: String, set: (BotRuns) -> Unit, routine: String?, setRoutine: (String) -> Unit) {
    val c = Trek.colors
    val context = LocalContext.current
    val kinds = BotRuns.Kind.entries
    BotFormCard {
        BotChoice(runs?.kind?.title ?: other, kinds.map { it.title }, bare = true) { set((runs ?: BotRuns()).copy(kind = kinds[it])) }
        if (runs != null && runs.kind == BotRuns.Kind.WEEKLY) {
            BotDivider()
            BotChoice(BotRuns.days[runs.day], BotRuns.days, label = "On", bare = true) { set(runs.copy(day = it)) }
        }
        if (runs != null && runs.kind.timed) {
            BotDivider()
            Row(Modifier.fillMaxWidth().clickable(role = Role.Button) {
                android.app.TimePickerDialog(context, { _, hour, minute -> set(runs.copy(hour = hour, minute = minute)) }, runs.hour, runs.minute, Clock.hours24).show()
            }.heightIn(min = 48.dp).padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("At", Modifier.weight(1f), style = TrekType.subheadline, color = c.text)
                Text(Clock.time(runs.hour, runs.minute), style = TrekType.subheadline, color = c.text)
            }
        }
        if (runs != null && runs.kind == BotRuns.Kind.HOURS) {
            BotDivider()
            BotChoice(BotRuns.hours(runs.every), (1..24).map { BotRuns.hours(it) }, bare = true) { set(runs.copy(every = it + 1)) }
        }
        if (routine != null && runs?.kind != BotRuns.Kind.ASKED) {
            BotDivider()
            BotCardField("What to do when it runs", routine, 2..6, set = setRoutine)
        }
    }
}

/** What's picked in [BotRunsFields], kept as the form's other fields are. */
internal val RunsSaver = listSaver<BotRuns?, Int>(
    save = { runs -> if (runs == null) emptyList() else listOf(runs.kind.ordinal, runs.hour, runs.minute, runs.day, runs.every) },
    restore = { v -> if (v.size < 5) null else BotRuns(BotRuns.Kind.entries[v[0]], v[1], v[2], v[3], v[4]) },
)

/** The one thing a form does: filled, in the ink. */
@Composable
internal fun BotFormButton(text: String, busy: Boolean, enabled: Boolean, onClick: () -> Unit) {
    val c = Trek.colors
    Row(Modifier.fillMaxWidth().clip(formShape()).background(if (enabled) c.text else c.text.copy(alpha = .08f))
        .clickable(enabled = enabled, role = Role.Button, onClick = onClick).heightIn(min = 50.dp).padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally)) {
        if (busy) Spinner(SmallSpinner)
        Text(text, style = TrekType.inter(17f, FontWeight.SemiBold), color = if (enabled) c.window else c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** Why the computer said no. What was typed stays. */
@Composable
internal fun BotFormError(text: String) {
    val c = Trek.colors
    Row(Modifier.semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite }, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Symbol(TrekSymbol.alert, 13f, c.failed)
        Text(text, style = TrekType.footnote, color = c.failed)
    }
}

/** In place of what a page asked for: asking, why it didn't come with Try again, or when it will. */
@Composable
internal fun BotAsking(host: HostUi, failure: String?, retry: () -> Unit) {
    val c = Trek.colors
    Column(Modifier.fillMaxWidth().padding(vertical = 60.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        if (failure != null && host.connected) {
            Text(failure, style = TrekType.subheadline, color = c.muted, textAlign = TextAlign.Center)
            BotWord("Try again", retry)
        } else {
            if (host.connected) Spinner(SmallSpinner)
            Text(host.waitingWords, style = TrekType.subheadline, color = c.muted, textAlign = TextAlign.Center)
        }
    }
}
