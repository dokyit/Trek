package dev.trek.mobile.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.add
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheetProperties
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.findRootCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.Clock
import dev.trek.mobile.model.NoteEditing
import dev.trek.mobile.model.Picking
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.Note
import dev.trek.mobile.ui.form.Confirm
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.sectionName
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import dev.trek.mobile.ui.theme.activity
import java.time.Instant
import java.time.ZoneId
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private fun clock(ms: Long) = Clock.time(Instant.ofEpochMilli(ms).atZone(ZoneId.systemDefault()))

/** The format bar's height with what's under it, for the words to end above. */
private val FormatRoom = 58.dp

/**
 * A note, to read (as the computer's preview draws it, boxes tickable) or to write (its markdown,
 * with the computer's formatting on a bar over the keyboard). Saved a moment after typing stops.
 * Colour, underline and anything else the bar doesn't offer stays in the text as it was.
 *
 * If the note changed on the computer since it was opened, the computer refuses the save: the user
 * then keeps their version (saved over the computer's) or takes the computer's.
 *
 * [isOpen]: the note leaves the screen while it's still open when another tab is picked.
 */
@Composable
fun NoteScreen(model: AppModel, hostId: String, noteId: String, onBack: () -> Unit, isOpen: () -> Boolean = { false }) {
    val c = Trek.colors
    val context = LocalContext.current
    val view = LocalView.current
    val clipboard = LocalClipboardManager.current
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val scope = rememberCoroutineScope()
    val notes = model.notes
    val ui by model.ui.collectAsStateWithLifecycle()
    val host = ui.hosts.firstOrNull { it.hostId == hostId }
    val connected = host?.connected == true
    val features = host?.features.orEmpty()

    // What's on screen, and what the computer has as far as the phone knows: kept through a turn of the phone.
    val draft = rememberSaveable(noteId, saver = Draft.Keeper) { Draft() }
    var field by draft::field
    var saved by draft::saved
    var base by draft::base
    var loaded by draft::loaded
    var writing by draft::writing
    var confirming by rememberSaveable(noteId) { mutableStateOf(false) }
    var saving by remember { mutableStateOf(false) }
    val photosComing by notes.photos.collectAsStateWithLifecycle()
    val photoKey = notes.key(hostId, noteId)
    val adding = photoKey in photosComing
    /** The words a save failed with: the next change, or the connection coming back, tries again. */
    var stuck by remember { mutableStateOf<String?>(null) }
    /** The computer's version, when it refused a save because it had changed. */
    var theirs by remember { mutableStateOf<Note?>(null) }
    var deleted by remember { mutableStateOf(false) }
    val text = field.text
    val made = remember(noteId) { notes.isMade(hostId, noteId) }

    fun startWriting() {
        field = field.copy(selection = TextRange(field.text.length))
        writing = true
    }

    fun load(n: Note) {
        notes.adopt(hostId, n)
        if (n.body != field.text) field = TextFieldValue(n.body, TextRange(n.body.length))
        saved = n.body
        base = n.modified
        if (!loaded) {
            loaded = true
            if (made || n.body.isEmpty()) startWriting()
        }
    }

    /** One save at a time: each carries the version it was made from. Offline, it waits (as "Edited"). */
    fun save() {
        val body = field.text
        if (!loaded || deleted || saving || theirs != null || body == saved || !connected) return
        saving = true
        scope.launch {
            try {
                val n = notes.saveThrough(hostId, noteId, body)
                saved = body
                base = n.modified
            } catch (e: RequestFailed) {
                stuck = body
                if (e.code == "conflict") theirs = try {
                    notes.read(hostId, noteId)
                } catch (e: RequestFailed) {
                    model.notice(e.message ?: "Couldn't open the note.")
                    null
                }
                else model.notice(e.message ?: "Couldn't save the note.")
            } finally {
                saving = false
            }
        }
    }

    LaunchedEffect(noteId) {
        if (loaded) {
            // Back after the app was closed: the words were made on this version.
            base?.let { notes.adoptIfNone(hostId, Note(noteId, "", saved, it)) }
            // Back from another tab: the words were saved meanwhile.
            notes.held(hostId, noteId)?.takeIf { it.body == field.text }?.let { saved = it.body; base = it.modified }
        } else notes.held(hostId, noteId)?.let(::load)
        // Closed with changes not yet saved: carry on from them, and save them from here.
        notes.takeLeft(hostId, noteId)?.let { if (it != field.text) { field = TextFieldValue(it, TextRange(it.length)); loaded = true } }
    }
    LaunchedEffect(noteId, connected) {
        stuck = null
        if (!connected) return@LaunchedEffect
        try {
            val n = notes.read(hostId, noteId)
            // Only while nothing's been typed (the words on screen are the user's), and never an answer a save has overtaken.
            if (!loaded || (field.text == saved && !saving && n.modified >= (base ?: 0))) load(n)
        } catch (e: RequestFailed) {
            model.notice(e.message ?: "Couldn't open the note.")
        }
    }
    LaunchedEffect(text, saving, connected, loaded, theirs == null) {
        if (!loaded || saving || !connected || text == saved || text == stuck) return@LaunchedEffect
        delay(1_000)
        save()
    }
    DisposableEffect(noteId) {
        onDispose {
            val activity = context.activity()
            if (deleted || (activity?.isChangingConfigurations == true && !draft.isLong)) return@onDispose
            // Android may take the screen away behind another app and bring it back: the note isn't left then.
            val returns = activity?.isFinishing != true && (isOpen() || lifecycle.currentState == Lifecycle.State.DESTROYED)
            // A photo on its way is something to keep: its line goes in when the note is opened again.
            if (made && loaded && field.text.isBlank()) { if (!returns && photoKey !in notes.photos.value) notes.delete(hostId, noteId) }
            // Saved by the app, after a save still out or once the computer is back.
            else if (loaded && theirs == null && field.text != saved) notes.leave(hostId, noteId, field.text)
        }
    }

    fun apply(e: NoteEditing.Edit) { field = TextFieldValue(e.text, TextRange(e.start.coerceIn(0, e.text.length), e.end.coerceIn(0, e.text.length))) }
    fun typed(new: TextFieldValue) {
        // Return after a list item carries the list on (or ends it, after an empty one).
        val carried = NoteEditing.insertedNewline(field.text, new.text, new.selection.start)?.let { NoteEditing.newline(new.text, it) }
        if (carried != null) apply(carried) else field = new
    }
    fun format(action: FormatAction) {
        val lo = field.selection.min
        val hi = field.selection.max
        apply(
            when (action) {
                is FormatAction.Wrap -> NoteEditing.wrap(field.text, lo, hi, action.open, action.close)
                is FormatAction.Lines -> NoteEditing.toggle(field.text, lo, hi, action.block)
                is FormatAction.Ink -> NoteEditing.color(field.text, lo, hi, action.css, action.highlight)
            },
        )
    }

    // The picked photo goes to the computer, to keep with the notes; then the line that shows it goes where the cursor was.
    var photoAt by rememberSaveable(noteId) { mutableStateOf<List<Int>?>(null) }
    val photos = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        val app = context.applicationContext
        photoAt = arrayListOf(field.selection.min, field.selection.max)
        notes.addPhoto(hostId, noteId) {
            val picked = Picking.media(app, listOf(uri)) {}.first.firstOrNull()
            withContext(Dispatchers.Default) { picked?.upload()?.data }
        }
    }
    val photoLine = photosComing[photoKey]
    LaunchedEffect(photoLine, loaded) {
        if (photoLine == null || !loaded) return@LaunchedEffect
        val end = field.text.length
        apply(NoteEditing.insertLines(field.text, (photoAt?.get(0) ?: end).coerceAtMost(end), (photoAt?.get(1) ?: end).coerceAtMost(end), photoLine))
        photoAt = null
        notes.photoPlaced(hostId, noteId)
    }

    val status = when {
        adding -> "Adding photo…"
        saving -> "Saving…"
        text != saved -> "Edited"
        else -> base?.let { "Saved · ${clock(it)}" }.orEmpty()
    }
    val toasts = remember { ToastState() }
    if (theirs == null) CollectToasts(model.notices, toasts)
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding() + BarHeight
    val scroll = rememberScrollState()
    val under by remember { derivedStateOf { writing || scroll.value > 0 } }
    val pictures = remember(hostId, noteId, features) { notePictures(model, hostId, noteId, features) }
    val files = remember(hostId, features) { noteFiles(model, hostId, features) }

    // The keyboard covers the tab bar.
    val foot = WindowInsets.ime.union(WindowInsets.navigationBars.add(WindowInsets(bottom = TabBarRoom)))

    Box(Modifier.fillMaxSize().background(c.window)) {
        when {
            !loaded -> Spinner(c.muted, Modifier.align(Alignment.Center).size(20.dp))
            writing -> {
                val focus = remember { FocusRequester() }
                LaunchedEffect(Unit) { focus.requestFocus() }
                BasicTextField(
                    field, ::typed, textStyle = TrekType.inter(17f).copy(color = c.label), cursorBrush = SolidColor(c.text),
                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                    modifier = Modifier.fillMaxSize().padding(top = top).windowInsetsPadding(foot).padding(bottom = FormatRoom).padding(start = 19.dp, end = 19.dp, top = 12.5.dp)
                        .focusRequester(focus).semantics { contentDescription = "Note" }.testTag("note-body"),
                )
            }
            else -> Box(
                Modifier.fillMaxSize().clickable(remember { MutableInteractionSource() }, null, onClickLabel = "Edit", onClick = ::startWriting).testTag("note-read"),
            ) {
                Column(
                    Modifier.fillMaxSize().verticalScroll(scroll).padding(top = top + 15.dp, start = 20.dp, end = 20.dp).windowInsetsPadding(foot).padding(bottom = 12.dp),
                ) {
                    if (text.isBlank()) Text("Empty note. Tap to write.", style = TrekType.body, color = c.muted)
                    else NoteMarkdown(text, pictures, files) { line ->
                        NoteEditing.toggleCheck(field.text, line)?.let {
                            field = TextFieldValue(it, TextRange(it.length))
                            Haptics.tick(view)
                        }
                    }
                }
            }
        }
        BottomFade { TabBarRoom }
        AnimatedVisibility(
            loaded && writing, Modifier.align(Alignment.BottomCenter), enter = slideInVertically { it } + fadeIn(), exit = slideOutVertically { it } + fadeOut(),
        ) {
            FormatBar(
                ::format,
                photo = if (Feature.NOTE_IMAGES !in features) null
                else ({ photos.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }),
                Modifier.windowInsetsPadding(foot).padding(start = 12.dp, end = 12.dp, bottom = 8.dp),
            )
        }
        TopGround(
            under = under, title = null, showTitle = false,
            leading = { GlassCircle(R.drawable.ic_chevron_left, "Back", onBack, Modifier.testTag("back")) },
            trailing = {
                var more by remember { mutableStateOf(false) }
                val menu: @Composable (Boolean) -> Unit = { onGlass ->
                    Box {
                        GlassCircle("More", { more = true }, Modifier.testTag("note-more"), onGlass = onGlass) { Symbol(R.drawable.ic_ellipsis, BarSymbol, c.text) }
                        TrekMenu(more, { more = false }) {
                            MenuRow("Copy text", R.drawable.ic_doc_on_doc) {
                                more = false
                                clipboard.setText(AnnotatedString(field.text))
                                model.notice("Copied", isError = false)
                            }
                            MenuRow("Delete note", R.drawable.ic_trash, danger = true, modifier = Modifier.testTag("delete-note")) { more = false; confirming = true }
                        }
                    }
                }
                if (writing) Row(horizontalArrangement = Arrangement.spacedBy(11.dp)) {
                    InkCircle("Done") { writing = false; save() }
                    menu(false)
                } else Row(Modifier.glass().padding(horizontal = 3.dp)) {
                    GlassCircle("Edit", ::startWriting, Modifier.testTag("note-edit"), enabled = loaded, onGlass = true) { Symbol(TrekSymbol.rename, BarSymbol, c.text) }
                    menu(true)
                }
            },
            middle = {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Text(
                        NoteEditing.title(text), style = TrekType.headline, color = c.label, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.semantics { heading() },
                    )
                    if (status.isNotEmpty()) Text(
                        status, style = TrekType.caption.copy(fontFeatureSettings = TrekType.tabular), color = c.sectionName, maxLines = 1, modifier = Modifier.testTag("note-status"),
                    )
                }
            },
        )
        Toasts(toasts)
    }
    if (confirming) Confirm("Delete this note?", "Your computer keeps it in the notes folder's Deleted.", "Delete", onDismiss = { confirming = false }) {
        confirming = false
        deleted = true
        notes.delete(hostId, noteId)
        onBack()
    }
    theirs?.let { n ->
        ConflictSheet(
            n, pictures, files,
            keepMine = {
                // The computer's version is the one opened now, so this save goes over it.
                notes.adopt(hostId, n)
                saved = n.body
                base = n.modified
                stuck = null
                theirs = null
                save()
            },
            takeTheirs = {
                stuck = null
                theirs = null
                load(n)
            },
        )
    }
}

/** A note's words while it's open, and what the computer has as far as the phone knows. */
private class Draft {
    var field by mutableStateOf(TextFieldValue())
    var saved by mutableStateOf("")
    var base by mutableStateOf<Long?>(null)
    var loaded by mutableStateOf(false)
    var writing by mutableStateOf(false)

    /** More than Android keeps for a screen it takes away: such a note is read again, its unsaved words left with [AppModel.notes]. */
    val isLong get() = field.text.length + saved.length > 100_000

    companion object {
        val Keeper: Saver<Draft, ArrayList<Any?>> = Saver(
            save = { d -> if (d.isLong) null else arrayListOf(d.field.text, d.field.selection.start, d.field.selection.end, d.saved, d.base, d.loaded, d.writing) },
            restore = { s ->
                Draft().apply {
                    field = TextFieldValue(s[0] as String, TextRange(s[1] as Int, s[2] as Int))
                    saved = s[3] as String
                    base = s[4] as Long?
                    loaded = s[5] as Boolean
                    writing = s[6] as Boolean
                }
            },
        )
    }
}

/** The bar's one filled button: the ink, its symbol in the ground's colour. */
@Composable
private fun InkCircle(label: String, onClick: () -> Unit) {
    val c = Trek.colors
    val source = remember { MutableInteractionSource() }
    Box(
        Modifier.size(44.dp).pressable(source, small = true)
            .shadow(5.dp, CircleShape, ambientColor = Color.Black.copy(alpha = 0.10f), spotColor = Color.Black.copy(alpha = 0.14f)).clip(CircleShape).background(c.text)
            .clickable(source, null, role = Role.Button, onClick = onClick).semantics { contentDescription = label }.testTag("note-done"),
        contentAlignment = Alignment.Center,
    ) { Symbol(R.drawable.ic_checkmark, BarSymbol, c.window) }
}

/** What the format bar's tools do to the words. */
internal sealed interface FormatAction {
    data class Wrap(val open: String, val close: String) : FormatAction
    data class Lines(val block: NoteEditing.Block) : FormatAction
    data class Ink(val css: String, val highlight: Boolean) : FormatAction
}

/**
 * The computer's formatting, on a glass bar over the keyboard: a photo (where the computer keeps
 * notes' pictures; [photo] null where it can't), bold, italics, underline, strikethrough, headings,
 * lists, quote, code, and text colour and highlights.
 */
@Composable
private fun FormatBar(apply: (FormatAction) -> Unit, photo: (() -> Unit)?, modifier: Modifier = Modifier) {
    val scroll = rememberScrollState()
    var menu by remember { mutableStateOf<String?>(null) }
    fun pick(action: FormatAction) { menu = null; apply(action) }
    // The glass is behind the tools, not faded with them.
    Box(modifier.fillMaxWidth().glass().padding(vertical = 4.dp).testTag("format-bar")) {
        Row(
            // The tools run on past the bar's edge: they fade out there while there's more to scroll to.
            Modifier.fillMaxWidth().graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
                drawContent()
                if (scroll.canScrollForward) drawRect(Brush.horizontalGradient(0.88f to Color.Black, 1f to Color.Transparent), blendMode = BlendMode.DstIn)
            }.clip(CircleShape).horizontalScroll(scroll).padding(horizontal = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            if (photo != null) {
                Tool(R.drawable.ic_photo_badge_plus, "Add a photo", photo)
                ToolDivider()
            }
            Tool(R.drawable.ic_bold, "Bold") { apply(FormatAction.Wrap("**", "**")) }
            Tool(R.drawable.ic_italic, "Italic") { apply(FormatAction.Wrap("*", "*")) }
            Tool(R.drawable.ic_underline, "Underline") { apply(FormatAction.Wrap("<u>", "</u>")) }
            Tool(R.drawable.ic_strikethrough, "Strikethrough") { apply(FormatAction.Wrap("~~", "~~")) }
            ToolDivider()
            Box {
                Tool(R.drawable.ic_textformat_size, "Heading") { menu = "heading" }
                TrekMenu(menu == "heading", { menu = null }, keepsKeyboard = true) {
                    MenuRow("Heading") { pick(FormatAction.Lines(NoteEditing.Block.Heading(1))) }
                    MenuRow("Subheading") { pick(FormatAction.Lines(NoteEditing.Block.Heading(2))) }
                }
            }
            Tool(R.drawable.ic_list_bullet, "Bullet list") { apply(FormatAction.Lines(NoteEditing.Block.Bullets)) }
            Tool(R.drawable.ic_list_number, "Numbered list") { apply(FormatAction.Lines(NoteEditing.Block.Numbers)) }
            Tool(R.drawable.ic_checklist, "Checklist") { apply(FormatAction.Lines(NoteEditing.Block.Checklist)) }
            Tool(R.drawable.ic_text_quote, "Quote") { apply(FormatAction.Lines(NoteEditing.Block.Quote)) }
            Tool(R.drawable.ic_chevron_left_forwardslash_chevron_right, "Code") { apply(FormatAction.Wrap("`", "`")) }
            ToolDivider()
            Box {
                Tool(R.drawable.ic_paintpalette, "Colour and highlight") { menu = "colour" }
                TrekMenu(menu == "colour", { menu = null }, keepsKeyboard = true) {
                    MenuSection("Text colour")
                    for (i in NoteEditing.colors) MenuRow(i.name, R.drawable.ic_textformat, tint = NoteInline.color(i.text)) { pick(FormatAction.Ink(i.text, false)) }
                    MenuDivider()
                    MenuSection("Highlight")
                    for (i in NoteEditing.colors) MenuRow(i.name, R.drawable.ic_highlighter, tint = NoteInline.color(i.text)) { pick(FormatAction.Ink(i.mark, true)) }
                }
            }
        }
    }
}

@Composable
private fun Tool(icon: Int, label: String, onClick: () -> Unit) = Box(
    Modifier.size(38.dp, 34.dp).clickable(remember { MutableInteractionSource() }, null, role = Role.Button, onClick = onClick)
        .semantics { contentDescription = label }.testTag("tool-$label"),
    contentAlignment = Alignment.Center,
) { Symbol(icon, 16f, Trek.colors.label) }

@Composable
private fun ToolDivider() = Box(Modifier.padding(horizontal = 4.dp).width(1.dp).height(20.dp).background(Trek.colors.text.copy(alpha = 0.12f)))

/**
 * The note changed on the computer since the phone opened it: keep this version (saved over the
 * computer's) or take the computer's. Half the screen, or dragged up to all of it; it stays until
 * one is picked.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ConflictSheet(theirs: Note, pictures: ThreadMedia, files: ThreadMedia, keepMine: () -> Unit, takeTheirs: () -> Unit) {
    val c = Trek.colors
    val density = LocalDensity.current
    val state = rememberModalBottomSheetState(confirmValueChange = { it != SheetValue.Hidden })
    var showing by remember { mutableIntStateOf(0) }
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    FullSheet(
        state, onDismiss = {}, color = c.sheet, modifier = Modifier.testTag("note-conflict"),
        properties = ModalBottomSheetProperties(shouldDismissOnBackPress = false),
    ) {
        // As tall as what's up of the sheet, so the two buttons are in reach at half height too.
        Box(Modifier.fillMaxSize().onGloballyPositioned { at ->
            val window = at.findRootCoordinates().size.height
            showing = (window - at.positionInRoot().y.toInt()).coerceIn(window / 2, maxOf(window / 2, at.size.height))
        }) {
            Box(Modifier.align(Alignment.TopCenter).padding(top = 5.dp).size(36.dp, 5.dp).clip(CircleShape).background(c.label.copy(alpha = 0.25f)))
            Column(
                Modifier.fillMaxWidth().height(with(density) { showing.toDp() }).padding(start = 20.dp, end = 20.dp, top = 20.dp, bottom = maxOf(bottom, 20.dp)),
                verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Symbol(R.drawable.ic_exclamationmark_arrow_trianglehead_2_clockwise_rotate_90, 20f, c.label)
                        Text("Changed on your computer", style = TrekType.inter(20f, FontWeight.SemiBold), color = c.label, modifier = Modifier.semantics { heading() })
                    }
                    Text(
                        "This note was edited on your computer after you opened it here. Here's the computer's version, ${clock(theirs.modified)}:",
                        style = TrekType.subheadline, color = c.muted,
                    )
                }
                Box(Modifier.weight(1f).fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(c.text.copy(alpha = 0.04f)).verticalScroll(rememberScrollState())) {
                    NoteMarkdown(theirs.body, pictures, files, Modifier.padding(14.dp), size = 15f)
                }
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    InkButton("Keep mine", keepMine, Modifier.fillMaxWidth().testTag("keep-mine"))
                    QuietButton("Use the computer's version", takeTheirs, Modifier.fillMaxWidth().testTag("take-theirs"))
                }
                Text(
                    "Keep mine saves this phone's version over the computer's.", style = TrekType.footnote, color = c.muted,
                    textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth(),
                )
            }
        }
    }
}
