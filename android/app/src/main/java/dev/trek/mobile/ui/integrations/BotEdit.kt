package dev.trek.mobile.ui.integrations

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.Clock
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.proto.*
import dev.trek.mobile.ui.MenuRow
import dev.trek.mobile.ui.Symbol
import dev.trek.mobile.ui.TrekMenu
import dev.trek.mobile.ui.TrekSymbol
import dev.trek.mobile.ui.form.SmallSpinner
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

// What opens in a bot's sheet over its page: changing it, what it remembers, and one note.

/**
 * What's open over a bot's page: "edit", "memory", "note" (a new one) or "note:<id>". Each stays
 * until the computer has taken what was changed, so a refusal loses nothing.
 */
@Composable
internal fun BotSheetStep(
    model: AppModel, host: HostUi, bot: BotRow, step: String, page: BotDetails?, failure: String?,
    retry: () -> Unit, go: (String) -> Unit, back: () -> Unit, changed: (BotDetails) -> Unit,
) = Box(Modifier.fillMaxSize().padding(top = 9.dp)) {
    if (page == null) {
        BotFormPage(bot.name, back) { BotAsking(host, failure, retry) }
        return@Box
    }
    val done = { after: BotDetails -> changed(after); back() }
    val form = page.edit
    val note = remember { page.memory.firstOrNull { it.id != null && step == "note:${it.id}" } }
    when {
        step == "memory" -> BotMemoryPage(model, host, bot, page, back, { go(if (it == null) "note" else "note:${it.id}") }, changed)
        step == "edit" && form != null -> BotEditPage(model, host, bot, page, form, back, done)
        step == "note" || note != null -> BotNotePage(model, host, bot, note, back, done)
        // Gone on the computer meanwhile: there's nothing to change.
        else -> LaunchedEffect(Unit) { back() }
    }
}

/** The bar's word, or a spinner while the computer is asked. */
@Composable
private fun BarSave(busy: Boolean, enabled: Boolean, tag: String, save: () -> Unit) {
    if (busy) Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) { Spinner(SmallSpinner) }
    else BotWord("Save", save, Modifier.testTag(tag), enabled)
}

/** The part of a bot's page its form starts from, kept with what was typed over it. */
private val StartSaver = Saver<BotDetails, String>(
    save = { wireJson.encodeToString(BotDetails.serializer(), it) },
    restore = { runCatching { wireJson.decodeFromString(BotDetails.serializer(), it) }.getOrNull() },
)

/**
 * Changing one of Trek's own bots: its character, its name, what it's for, what it should do, when it runs and on
 * which agent. Only what was changed is sent. What it may do isn't here: that's changed on the
 * computer.
 */
@Composable
internal fun BotEditPage(model: AppModel, host: HostUi, bot: BotRow, page: BotDetails, form: BotEditable, back: () -> Unit, saved: (BotDetails) -> Unit) {
    val state = model.integrations(host.hostId)
    val bots by state.bots.collectAsStateWithLifecycle()
    val doing by state.doing.collectAsStateWithLifecycle()
    val agents = bots.value?.agents.orEmpty()
    val task = pageId()
    // What it was when the form opened: that's what the user changes, though the page is read again
    // under it, or the app comes back from the background with a newer one.
    val was = rememberSaveable(saver = StartSaver) { page.copy(threads = emptyList(), did = emptyList(), memory = emptyList()) }
    val began = remember { was.edit ?: form }
    var name by rememberSaveable { mutableStateOf(began.name) }
    var role by rememberSaveable { mutableStateOf(began.role) }
    var instructions by rememberSaveable { mutableStateOf(was.instructions) }
    var routine by rememberSaveable { mutableStateOf(was.routine) }
    var agent by rememberSaveable { mutableStateOf(began.agent.orEmpty()) }
    var pal by rememberSaveable { mutableStateOf(began.pal) }
    var runs by rememberSaveable(stateSaver = RunsSaver) { mutableStateOf(BotRuns.of(began.schedule)) }
    val edit = BotEdit.of(was, began, name, role, instructions, routine, agent, runs, pal)
    val busy = doing[task]?.busy == true
    // One written some way this app doesn't know, in the computer's words.
    val other = was.schedule?.ifBlank { null } ?: began.schedule
    val asks = runs?.kind == BotRuns.Kind.ASKED

    BotFormPage("Edit ${began.name}", back, busy = busy, action = {
        BarSave(busy, !edit.isEmpty && name.isNotBlank(), "save-bot") {
            state.start(task) {
                val after = state.edit(edit)
                model.show("Saved on ${host.name}")
                saved(after)
            }
        }
    }) {
        BotLookPicker(model, host.hostId, bot, pal) { pal = it }
        BotFormPart("Name") { BotFormCard { BotCardField("Name", name) { name = it } } }
        BotFormPart("What it’s for") { BotFormCard { BotCardField("In a few words", role, 1..4) { role = it } } }
        if ("instructions" in began.cut) TooLong("What it should do", host)
        else BotFormPart("What it should do") {
            BotFormCard { BotCardField("What it should do, and how", instructions, 3..12) { instructions = it } }
        }
        BotFormPart("Runs", if (asks) "It works when you message it." else "${runs?.let { it.said(Clock.time(it.hour, it.minute)) } ?: other}, by ${host.name}’s clock.") {
            BotRunsFields(runs, other, { runs = it }, if ("routine" in began.cut) null else routine) { routine = it }
        }
        if ("routine" in began.cut && !asks) TooLong("What to do when it runs", host)
        if (agents.isNotEmpty()) {
            // It stays on the one it's on, ready or not.
            val options = listOf("" to "Your default") + agents.map { it.key to it.name } +
                (if (agent.isEmpty() || agents.any { it.key == agent }) emptyList() else listOf(agent to agent))
            BotChoice(options.first { it.first == agent }.second, options.map { it.second }, label = "Runs on") { agent = options[it].first }
        }
        // Nothing was changed: what was written stays.
        doing[task]?.error?.let { BotFormError(it) }
    }
}

@Composable
private fun TooLong(title: String, host: HostUi) = Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
    BotHeading(title)
    Text("Too long to change here. Change it on ${host.name}.", style = TrekType.footnote, color = Trek.colors.muted)
}

/**
 * What a bot remembers, pinned first, as the computer orders them. Where the computer takes changes
 * a note opens to be changed, pinned or forgotten, and another can be added (`write` with null).
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun BotMemoryPage(model: AppModel, host: HostUi, bot: BotRow, page: BotDetails, back: () -> Unit, write: (BotMemory?) -> Unit, changed: (BotDetails) -> Unit) {
    val state = model.integrations(host.hostId)
    val doing by state.doing.collectAsStateWithLifecycle()
    val task = pageId()
    val busy = doing[task]?.busy == true
    val edits = page.edit != null
    val now = System.currentTimeMillis()
    val c = Trek.colors
    fun send(note: NoteEdit) = state.start(task) { changed(state.edit(BotEdit(bot.id, memory = note))) }
    BotFormPage("${bot.name} remembers", back, gap = 0.dp, busy = busy, action = {
        if (edits) IconButton({ write(null) }, Modifier.size(48.dp).testTag("add-note"), enabled = !busy) {
            Symbol(R.drawable.ic_plus, 17f, if (busy) c.muted else c.text, label = "Add a note")
        } else Spacer(Modifier.size(44.dp))
    }) {
        if (page.memory.isEmpty()) Text("Nothing yet. What it learns about you is listed here.", Modifier.padding(horizontal = 4.dp, vertical = 12.dp),
            style = TrekType.subheadline, color = c.muted)
        doing[task]?.error?.let { Box(Modifier.padding(horizontal = 4.dp, vertical = 10.dp)) { BotFormError(it) } }
        for (note in page.memory) {
            var menu by remember(note.id) { mutableStateOf(false) }
            val noteId = note.id?.takeIf { edits }
            Box {
                Row(Modifier.fillMaxWidth().then(
                    if (noteId == null) Modifier.semantics(mergeDescendants = true) {}
                    else Modifier.combinedClickable(enabled = !busy, onClickLabel = "Change it", onLongClickLabel = "Note actions", onLongClick = { menu = true }) { write(note) },
                ).heightIn(min = 48.dp).padding(horizontal = 4.dp, vertical = 11.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                        Text(note.text, style = TrekType.subheadline, color = c.text)
                        Text(botTime(note.at, now), style = TrekType.footnote, color = c.muted)
                    }
                    if (note.pinned) Symbol(TrekSymbol.pin, 11f, c.muted, Modifier.padding(top = 3.dp), label = "Pinned")
                }
                if (noteId != null) TrekMenu(menu, { menu = false }) {
                    MenuRow(if (note.pinned) "Unpin" else "Pin", TrekSymbol.pin) { menu = false; send(NoteEdit.Pin(noteId, !note.pinned)) }
                    MenuRow("Forget", R.drawable.ic_trash, danger = true) { menu = false; send(NoteEdit.Forget(noteId)) }
                }
            }
            BotDivider()
        }
    }
}

/** One note of a bot's memory, to write (`note` null) or change. It stays until the computer has taken it. */
@Composable
internal fun BotNotePage(model: AppModel, host: HostUi, bot: BotRow, note: BotMemory?, back: () -> Unit, changed: (BotDetails) -> Unit) {
    val state = model.integrations(host.hostId)
    val doing by state.doing.collectAsStateWithLifecycle()
    val task = pageId()
    val busy = doing[task]?.busy == true
    val was = remember { note }
    val noteId = was?.id
    var text by rememberSaveable { mutableStateOf(was?.text.orEmpty()) }
    val words = text.trim()
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { if (was == null) runCatching { focus.requestFocus() } }
    fun send(change: NoteEdit) = state.start(task) { changed(state.edit(BotEdit(bot.id, memory = change))) }
    BotFormPage(if (was == null) "New note" else "Note", back, gap = 18.dp, busy = busy, action = {
        BarSave(busy, words.isNotEmpty() && words != was?.text, "save-note") {
            send(if (noteId == null) NoteEdit.Add(words) else NoteEdit.Change(noteId, words))
        }
    }) {
        BotFormCard {
            BotCardField("What ${bot.name} should remember", text, 3..12, modifier = Modifier.focusRequester(focus)) { text = it }
        }
        if (was != null && noteId != null) Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            // Pinning closes the note: not over words that aren't saved.
            BotWord(if (was.pinned) "Unpin" else "Pin", { send(NoteEdit.Pin(noteId, !was.pinned)) }, enabled = !busy && words == was.text.trim(), weight = FontWeight.Medium)
            BotWord("Forget", { send(NoteEdit.Forget(noteId)) }, enabled = !busy, color = Trek.colors.failed, weight = FontWeight.Medium)
        }
        doing[task]?.error?.let { BotFormError(it) }
    }
}
