package dev.trek.mobile.ui

import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.LongText
import dev.trek.mobile.model.Quote
import dev.trek.mobile.model.Toast
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.theme.JetBrainsMono
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

// Text opened on a sheet of its own to select from: a long message whole, and an answer.

/** The whole of a long message, plain and selectable, laid out as it scrolls into view. */
@Composable
fun LongTextSheet(title: String, text: String, onDismiss: () -> Unit) {
    val c = Trek.colors
    val pieces by produceState<List<AnnotatedString>?>(null, text) {
        value = withContext(Dispatchers.Default) { LongText.chunks(text).map { AnnotatedString(it) } }
    }
    val size = remember(text) { LongText.size(text) }
    SelectSheet(title, size, text, pieces, TrekType.mono(13f).copy(color = c.text.copy(alpha = 0.92f)), "long-text", onDismiss)
}

/**
 * An answer to select part of. The transcript sets it in many texts, and Android copies a
 * selection over several run together, with the marks its chips stand on: here it's one text,
 * its paragraphs, lists and tables apart. What's selected can go with the next message: [onQuote]
 * says whether it still fits. [onConsult] is the same with other models asked too, null where they
 * can't be. [quotes]: it was opened to quote from, and its bar has only that.
 */
@Composable
fun SelectAnswerSheet(text: String, quotes: Boolean = false, onQuote: (Quote) -> Boolean, onConsult: ((Quote) -> Boolean)? = null, onDismiss: () -> Unit) {
    val c = Trek.colors
    val body = TrekType.conversation(16f, extraLine = 3f).copy(color = c.text)
    val code = SpanStyle(fontFamily = JetBrainsMono, fontWeight = FontWeight.Medium, fontSize = body.fontSize * 0.86f)
    val link = SpanStyle(color = c.link)
    val pieces by produceState<List<AnnotatedString>?>(null, text, link) {
        value = withContext(Dispatchers.Default) { AnswerText.pieces(text, code, link) }
    }
    SelectSheet(if (quotes) "Quote" else "Select text", if (quotes) "Pick the words to ask about" else null, text, pieces, body, "select-answer", onDismiss, quotes, onQuote, onConsult)
}

/** Held, an answer opens to select from. Its links, buttons and sideways scrolling take their own touches first. */
@Composable
fun Modifier.holdToSelect(onSelect: () -> Unit): Modifier {
    val haptics = LocalHapticFeedback.current
    val select by rememberUpdatedState(onSelect)
    return pointerInput(Unit) {
        detectTapGestures(onLongPress = {
            haptics.performHapticFeedback(HapticFeedbackType.LongPress)
            select()
        })
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SelectSheet(title: String, detail: String?, copied: String, pieces: List<AnnotatedString>?, style: TextStyle, tag: String, onDismiss: () -> Unit, quotes: Boolean = false, onQuote: ((Quote) -> Boolean)? = null, onConsult: ((Quote) -> Boolean)? = null) {
    val c = Trek.colors
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    val clipboard = LocalClipboardManager.current
    var done by remember { mutableStateOf(false) }
    LaunchedEffect(done) { if (done) { delay(1600); done = false } }
    val view = LocalView.current
    val snack = remember { ToastState() }
    val picked = remember { PickedWords() }
    var quoted by remember { mutableStateOf(false) }
    fun take(into: ((Quote) -> Boolean)?) {
        val piece = pieces?.getOrNull(picked.piece)?.text ?: return
        if (quoted || into == null) return
        val words = Quote.picked(piece, picked.range.min, picked.range.max) ?: return
        if (into(words)) {
            // The sheet has done what it's for.
            quoted = true
            scope.launch { try { state.hide() } finally { onDismiss() } }
        } else {
            Haptics.reject(view)
            scope.launch { snack.show(Toast("That's too long to quote. Pick a shorter part.")) }
        }
    }
    fun quote() = take(onQuote)
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    FullSheet(state, onDismiss, c.window, Modifier.testTag(tag)) {
        Column(Modifier.fillMaxSize()) {
            Box(Modifier.fillMaxWidth().heightIn(min = 44.dp).padding(start = 16.dp, end = 16.dp).padding(top = 16.dp, bottom = 8.dp)) {
                fun close() { scope.launch { try { state.hide() } finally { onDismiss() } } }
                if (quotes) GlassCircle(R.drawable.ic_xmark, "Close", ::close, Modifier.align(Alignment.CenterStart).testTag("close"))
                else GlassCircle(
                    if (done) R.drawable.ic_checkmark else R.drawable.ic_doc_on_doc, if (done) "Copied" else "Copy",
                    { clipboard.setText(AnnotatedString(copied)); done = true }, Modifier.align(Alignment.CenterStart).testTag("copy-all"),
                )
                if (onQuote != null && !quotes) GlassCircle(
                    TrekSymbol.quote, "Quote", ::quote, Modifier.align(Alignment.CenterStart).padding(start = 52.dp).testTag("quote-selection"),
                    enabled = picked.any,
                )
                Column(Modifier.align(Alignment.Center).padding(horizontal = if (onQuote != null) 104.dp else 52.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    Text(title, style = TrekType.headline, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.semantics { heading() })
                    detail?.let { Text(it, style = TrekType.caption, color = c.muted, maxLines = 1) }
                }
                if (quotes) BarWords("Quote", FontWeight.SemiBold, picked.any, Modifier.align(Alignment.CenterEnd).testTag("quote-selection"), ::quote)
                else GlassCircle(R.drawable.ic_checkmark, "Done", ::close, Modifier.align(Alignment.CenterEnd).testTag("done"))
            }
            if (pieces == null) Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { Spinner() }
            else {
                val room = PaddingValues(start = 16.dp, end = 16.dp, top = 8.dp, bottom = bottom + 24.dp)
                // Each piece is selected within: a selection can't run on into one that isn't laid out.
                if (onQuote == null) LazyColumn(Modifier.fillMaxSize().testTag("select-text"), contentPadding = room) {
                    items(pieces) { piece -> SelectionContainer { Text(piece, style = style, modifier = Modifier.fillMaxWidth()) } }
                } else PicksToQuote(::quote, onConsult?.let { { take(it) } }) {
                    LazyColumn(Modifier.fillMaxSize().testTag("select-text"), contentPadding = room) {
                        itemsIndexed(pieces) { i, piece -> PickableText(piece, style, picked.within(i)) { picked.moved(i, it) } }
                    }
                }
            }
        }
        Toasts(snack)
    }
}
