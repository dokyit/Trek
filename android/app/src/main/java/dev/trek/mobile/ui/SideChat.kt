package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.ComposerDraft
import dev.trek.mobile.model.SideChatPhase
import dev.trek.mobile.model.SideChatWords
import dev.trek.mobile.model.SideCommand
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** What a thread's screen does differently in a side chat's sheet: its bar closes the sheet and starts another side chat. */
class SideChatHost(val close: () -> Unit, val startNew: () -> Unit)

/**
 * A side chat as a sheet over its thread, as the iPhone's: a quick question in a session of its
 * own that the thread's agent doesn't hear. The thread's newest side chat is found again; with
 * none, the first message starts one. [question] (what followed `/side`, after what was quoted in
 * the thread) goes at once, into the side chat there is or as the first message of a new one.
 * Under the sheet the thread stays as it was, and closing the sheet is all it takes to be back
 * there.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SideChatSheet(model: AppModel, parent: String, question: String, onDismiss: () -> Unit) {
    val c = Trek.colors
    val ui by model.ui.collectAsStateWithLifecycle()
    // The side chat this thread was last found with shows at once; the computer says whether it's still the one.
    var phase by remember(parent) { mutableStateOf(model.sideChats[parent]?.let { SideChatPhase.Chat(it) } ?: SideChatPhase.Finding) }
    // A draft the user asked for ("New side chat"), not for want of a chat.
    var fresh by remember(parent) { mutableStateOf(false) }
    // The chat left for a new one: the draft offers the way back.
    var previous by remember(parent) { mutableStateOf<String?>(null) }
    var draft by remember(parent) { mutableStateOf(ComposerDraft()) }
    var starting by remember(parent) { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val close: () -> Unit = { scope.launch { sheet.hide() }.invokeOnCompletion { onDismiss() } }

    // What's asked here goes on in the app's own scope: closing the sheet doesn't lose the words that
    // came with it. Closed by the time they turn out to have nowhere to go, they wait in the thread.
    val up = remember(parent) { booleanArrayOf(true) }
    // The draft was asked and didn't go: closed with it, the sheet leaves it in the thread too.
    val owed = remember(parent) { booleanArrayOf(false) }
    // What came with `/side`, when a new side chat was already starting: it goes after its first
    // message, or comes back with it.
    val held = remember(parent) { arrayOfNulls<String>(1) }
    DisposableEffect(parent) {
        onDispose {
            up[0] = false
            val left = draft.unsent.trim()
            if (owed[0] && left.isNotEmpty()) model.putBackAside(parent, left)
            owed[0] = false
        }
    }
    fun later(work: suspend () -> Unit) = model.inBackground { withContext(Dispatchers.Main.immediate) { work() } }

    // The first message starts the side chat; the sheet turns into it. What was typed stays if it doesn't.
    fun start() {
        val text = draft.unsent.trim()
        if (starting || text.isEmpty()) return
        starting = true
        owed[0] = false
        fun failed(why: String?) {
            model.notice(why ?: "The side chat didn't start.")
            val waited = held[0]
            held[0] = null
            if (up[0]) {
                if (waited != null) draft = draft.restoring(waited)
                owed[0] = true
            } else {
                val both = if (waited == null) text else ComposerDraft.of(text).restoring(waited).unsent
                model.putBackAside(parent, both)
            }
        }
        later {
            try {
                val key = model.startSideChat(parent, text)
                if (key == null) failed(null) else {
                    draft = ComposerDraft()
                    fresh = false
                    phase = SideChatPhase.Chat(key)
                    held[0]?.let { model.sendLater(key, it, null) {} }
                    held[0] = null
                }
            } catch (e: RequestFailed) {
                failed(e.message)
            } finally {
                starting = false
            }
        }
    }

    suspend fun find() {
        val waiting = question.trim().ifEmpty { null }
        try {
            val found = model.findSideChat(parent)
            if (!up[0]) {
                if (waiting == null) return
                // The new side chat asked for before it closed is still on its way: there.
                if (starting) return held.set(0, waiting)
                if (found != null) return model.sendLater(found, waiting, null) {}
                model.putBackAside(parent, waiting)
                return model.notice("The side chat didn't start.")
            }
            phase = SideChatPhase.found(phase, found, fresh)
            if (waiting != null) when (val p = phase) {
                is SideChatPhase.Chat -> model.sendLater(p.key, waiting, null) {}
                // The draft is on its way: put in it, this would be cleared with it.
                SideChatPhase.Draft -> if (starting) held[0] = waiting else {
                    // Ahead of what was typed here meanwhile; then it waits, as that may not be finished.
                    val typed = draft.unsent.isNotBlank()
                    draft = draft.restoring(waiting)
                    owed[0] = true
                    if (!typed) start()
                }
                else -> Unit
            }
        } catch (e: RequestFailed) {
            val why = e.message ?: "The computer couldn't say."
            if (!up[0]) {
                if (waiting == null) return
                if (starting) return held.set(0, waiting)
                model.putBackAside(parent, waiting)
                return model.notice(why)
            }
            val was = phase
            phase = SideChatPhase.failed(phase, why)
            // On a chat or a draft there's somewhere to say it.
            if (was != SideChatPhase.Finding) model.notice(why)
            // The question waits in the composer there is: the side chat's, a new one's, or the thread's, as it was typed there.
            if (waiting != null) when (val p = phase) {
                is SideChatPhase.Chat -> model.putBack(p.key, waiting)
                SideChatPhase.Draft -> if (starting) held[0] = waiting else {
                    draft = draft.restoring(waiting)
                    owed[0] = true
                }
                else -> model.putBackAside(parent, waiting)
            }
        }
    }
    LaunchedEffect(parent) { later { find() } }

    // As on the iPhone, the sheet stops below the status bar, which stays in sight above it.
    val statusTop = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    ModalBottomSheet(
        onDismissRequest = onDismiss, sheetState = sheet, containerColor = c.window,
        modifier = Modifier.padding(top = statusTop + 10.dp),
        contentWindowInsets = { BottomSheetDefaults.windowInsets.only(WindowInsetsSides.Bottom) },
        dragHandle = { Grabber() },
    ) {
        Box(Modifier.fillMaxSize().testTag("side-chat-sheet")) {
            val parentRow = model.row(parent)?.thread
            when (val p = phase) {
                is SideChatPhase.Chat -> ThreadScreen(
                    model, p.key, onBack = close,
                    side = SideChatHost(close = close, startNew = {
                        previous = p.key
                        fresh = true
                        phase = SideChatPhase.Draft
                    }),
                )
                SideChatPhase.Draft -> SideChatDraft(
                    agent = parentRow?.agent?.name?.ifEmpty { null },
                    project = parentRow?.project?.takeIf { !it.isNone }?.name,
                    beside = parentRow?.title,
                    previous = previous?.let { ui.unlisted[it]?.thread?.title },
                    draft = draft, onDraft = { draft = it }, starting = starting,
                    onBack = { previous?.let { phase = SideChatPhase.Chat(it); fresh = false } },
                    onClose = close, onSend = ::start,
                )
                SideChatPhase.Finding -> Column(Modifier.fillMaxSize()) {
                    SideChatBar(parentRow?.title, close)
                    Box(
                        Modifier.weight(1f).fillMaxWidth().semantics { contentDescription = "Looking for this thread's side chat" },
                        contentAlignment = Alignment.Center,
                    ) { CircularProgressIndicator(Modifier.size(22.dp), color = c.muted, strokeWidth = 2.dp) }
                }
                is SideChatPhase.Unavailable -> Column(Modifier.fillMaxSize()) {
                    SideChatBar(parentRow?.title, close)
                    Column(
                        Modifier.weight(1f).fillMaxWidth().padding(horizontal = 32.dp),
                        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterVertically),
                    ) {
                        Icon(painterResource(TrekSymbol.sideChat), null, tint = c.muted, modifier = Modifier.size(sym(30f)))
                        Text("No side chat", style = TrekType.title3, color = c.text)
                        Text(p.why, style = TrekType.subheadline, color = c.muted, textAlign = TextAlign.Center)
                    }
                }
            }
        }
    }
}

/** The sheet's grabber, as iOS draws it over a sheet that can be dragged down. */
@Composable
private fun Grabber() {
    Box(Modifier.padding(top = 6.dp, bottom = 2.dp).width(58.dp).height(5.dp).clip(CircleShape).background(Trek.colors.text.copy(alpha = 0.16f)))
}

/** The sheet's bar while there's no thread to draw one: Done, the title, and the thread it's beside. */
@Composable
private fun SideChatBar(beside: String?, onClose: () -> Unit) {
    val c = Trek.colors
    Box(Modifier.fillMaxWidth().height(BarHeight).padding(horizontal = 16.dp)) {
        GlassCircle(R.drawable.ic_xmark, "Done", onClose, Modifier.align(Alignment.CenterStart).testTag("side-close"))
        Column(
            Modifier.align(Alignment.Center).padding(horizontal = 56.dp).semantics(mergeDescendants = true) { heading() },
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text("Side chat", style = TrekType.headline, color = c.text, maxLines = 1)
            if (!beside.isNullOrEmpty()) Text(
                "Beside “$beside”", style = TrekType.footnote, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/** A side chat not started yet: what it is, and the composer whose first message starts it. */
@Composable
private fun SideChatDraft(
    agent: String?, project: String?, beside: String?, previous: String?,
    draft: ComposerDraft, onDraft: (ComposerDraft) -> Unit, starting: Boolean,
    onBack: () -> Unit, onClose: () -> Unit, onSend: () -> Unit,
) {
    val c = Trek.colors
    Column(Modifier.fillMaxSize().imePadding().testTag("side-chat-draft")) {
        SideChatBar(beside, onClose)
        Column(
            Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 32.dp, end = 32.dp, top = 56.dp),
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Icon(
                painterResource(TrekSymbol.sideChat), null, tint = c.muted,
                modifier = Modifier.padding(bottom = 2.dp).size(sym(30f)),
            )
            Text("Ask beside the thread", style = TrekType.title3, color = c.text)
            Text(
                SideChatWords.blurb(agent ?: "The agent", project), style = TrekType.subheadline, color = c.muted, textAlign = TextAlign.Center,
            )
            if (previous != null) {
                val source = remember { MutableInteractionSource() }
                Row(
                    Modifier.padding(top = 6.dp).heightIn(min = 40.dp).pressable(source).clip(CircleShape)
                        .background(c.text.copy(alpha = 0.07f))
                        .clickable(source, indication = null, role = Role.Button, onClick = onBack)
                        .semantics(mergeDescendants = true) { contentDescription = "Back to $previous" }
                        .padding(horizontal = 14.dp).testTag("side-back"),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        painterResource(TrekSymbol.undo), null, tint = c.text,
                        modifier = Modifier.padding(end = 8.dp).requiredSize(sym(13f)),
                    )
                    // A long title gives way at its end, and keeps its closing quote.
                    Text(
                        "Back to “$previous", style = TrekType.inter(15f, FontWeight.Medium), color = c.text,
                        maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false),
                    )
                    Text("”", style = TrekType.inter(15f, FontWeight.Medium), color = c.text)
                }
            }
        }
        Column(
            Modifier.navigationBarsPadding().padding(start = 14.dp, end = 14.dp, top = 8.dp, bottom = 6.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            QuoteStrip(draft.quotes) { i -> if (!starting) onDraft(draft.copy(quotes = draft.quotes.filterIndexed { at, _ -> at != i })) }
            Composer(
                text = draft.words, onText = { onDraft(draft.copy(words = it)) }, placeholder = "Ask ${agent ?: "the agent"}",
                working = false, mode = "steer", onMode = {},
                busy = starting, onSend = onSend, onStop = {}, quoted = draft.quotes.isNotEmpty(), locked = starting,
            )
        }
    }
}
