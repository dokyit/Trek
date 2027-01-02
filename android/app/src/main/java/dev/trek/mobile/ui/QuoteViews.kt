package dev.trek.mobile.ui

import android.view.ActionMode
import android.view.Menu
import android.view.MenuItem
import android.view.View
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.BringIntoViewSpec
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalTextToolbar
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.TextToolbar
import androidx.compose.ui.platform.TextToolbarStatus
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toSize
import dev.trek.mobile.R
import dev.trek.mobile.model.Quote
import dev.trek.mobile.model.RowAction
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/** The quotes going with the next message, over the field: each on a line, and taken off with ×. */
@Composable
fun QuoteStrip(quotes: List<Quote>, onRemove: (Int) -> Unit) {
    if (quotes.isEmpty()) return
    val c = Trek.colors
    Column(
        // However many there are, the field and the conversation keep their room.
        Modifier.fillMaxWidth().heightIn(max = 156.dp).glass(RoundedCornerShape(22.dp))
            .semantics { contentDescription = if (quotes.size == 1) "Quoted words" else "${quotes.size} quotes" }
            .testTag("quote-strip").verticalScroll(rememberScrollState()),
    ) {
        quotes.forEachIndexed { i, quote ->
            Row(
                Modifier.fillMaxWidth().padding(start = 14.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Symbol(TrekSymbol.quote, 13f, c.muted)
                Text(quote.line, style = TrekType.subheadline, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                Box(
                    Modifier.size(48.dp).clickable(role = Role.Button) { onRemove(i) }
                        .semantics { contentDescription = "Remove quote: ${quote.line}" }.testTag("quote-remove"),
                    contentAlignment = Alignment.Center,
                ) { Symbol(R.drawable.ic_xmark, 12f, c.muted) }
            }
        }
    }
}

/** What's selected in an answer to pick from: in one of its pieces at a time. */
@Stable
internal class PickedWords {
    var piece by mutableIntStateOf(0)
        private set
    var range by mutableStateOf(TextRange.Zero)
        private set
    val any: Boolean get() = !range.collapsed

    fun within(piece: Int): TextRange = if (piece == this.piece) range else TextRange.Zero

    /** A piece's selection moved. One left for another says it has none, before or after the other has its own. */
    fun moved(piece: Int, to: TextRange) {
        if (!to.collapsed) {
            this.piece = piece
            range = to
        } else if (piece == this.piece) range = TextRange.Zero
    }
}

/**
 * Text to select in, read only, that says what's selected: a `SelectionContainer` keeps that to
 * itself. It's a field nothing can be typed in, so no keyboard comes up.
 */
@Composable
internal fun PickableText(text: AnnotatedString, style: TextStyle, range: TextRange, onRange: (TextRange) -> Unit) =
    BasicTextField(TextFieldValue(text, range), { onRange(it.selection) }, Modifier.fillMaxWidth(), readOnly = true, textStyle = style)

/**
 * Around [PickableText]s: Quote and Consult are first in the menu over a selection, as on the iPhone,
 * and starting one leaves the page where it is. [onConsult] is null where the words can't go to other models.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun PicksToQuote(onQuote: () -> Unit, onConsult: (() -> Unit)? = null, content: @Composable () -> Unit) {
    val view = LocalView.current
    val quote by rememberUpdatedState(onQuote)
    val consult by rememberUpdatedState(onConsult)
    val toolbar = remember(view) { QuoteToolbar(view, { quote() }, { consult }) }
    CompositionLocalProvider(LocalTextToolbar provides toolbar, LocalBringIntoViewSpec provides StaysPut, content = content)
}

/** A field brings its caret into view as it takes the focus: from a selection far down a long answer, that's back to its top. */
@OptIn(ExperimentalFoundationApi::class)
private object StaysPut : BringIntoViewSpec {
    override fun calculateScrollDistance(offset: Float, size: Float, containerSize: Float): Float = 0f
}

/** The system's menu over a selection, with Quote and Consult ahead of Copy and Select all. [onConsult] is asked as the menu fills: null leaves it out. */
internal class QuoteToolbar(private val view: View, private val onQuote: () -> Unit, private val onConsult: () -> (() -> Unit)?) : TextToolbar {
    private var shown: ActionMode? = null
    private var over = Rect.Zero
    private var onCopy: (() -> Unit)? = null
    private var onSelectAll: (() -> Unit)? = null

    override var status: TextToolbarStatus = TextToolbarStatus.Hidden
        private set

    private val callback = object : ActionMode.Callback2() {
        override fun onCreateActionMode(mode: ActionMode, menu: Menu): Boolean {
            fill(menu)
            return true
        }

        override fun onPrepareActionMode(mode: ActionMode, menu: Menu): Boolean {
            menu.clear()
            fill(menu)
            return true
        }

        override fun onActionItemClicked(mode: ActionMode, item: MenuItem): Boolean {
            val act = when (item.itemId) {
                QUOTE -> onQuote
                CONSULT -> onConsult()
                COPY -> onCopy
                SELECT_ALL -> onSelectAll
                else -> null
            }
            // Closed first: Select all opens it again over what it selected.
            mode.finish()
            act?.invoke()
            return true
        }

        override fun onDestroyActionMode(mode: ActionMode) {
            shown = null
            status = TextToolbarStatus.Hidden
        }

        override fun onGetContentRect(mode: ActionMode, view: View, outRect: android.graphics.Rect) =
            outRect.set(over.left.toInt(), over.top.toInt(), over.right.toInt(), over.bottom.toInt())
    }

    private fun fill(menu: Menu) {
        // With nothing selected there's nothing to copy, or to quote.
        if (onCopy != null) {
            menu.add(Menu.NONE, QUOTE, 0, "Quote").setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM)
            if (onConsult() != null) menu.add(Menu.NONE, CONSULT, 1, "Consult").setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM)
            menu.add(Menu.NONE, COPY, 2, android.R.string.copy).setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM)
        }
        if (onSelectAll != null) menu.add(Menu.NONE, SELECT_ALL, 3, android.R.string.selectAll).setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM)
    }

    override fun showMenu(
        rect: Rect, onCopyRequested: (() -> Unit)?, onPasteRequested: (() -> Unit)?, onCutRequested: (() -> Unit)?, onSelectAllRequested: (() -> Unit)?,
    ) {
        over = rect
        onCopy = onCopyRequested
        onSelectAll = onSelectAllRequested
        status = TextToolbarStatus.Shown
        val open = shown
        if (open == null) shown = view.startActionMode(callback, ActionMode.TYPE_FLOATING) else {
            open.invalidate()
            open.invalidateContentRect()
        }
    }

    override fun hide() {
        status = TextToolbarStatus.Hidden
        shown?.finish()
        shown = null
    }

    private companion object {
        const val QUOTE = 1
        const val COPY = 2
        const val SELECT_ALL = 3
        const val CONSULT = 4
    }
}

/**
 * A bot's answer, held for a menu: its chat has no rows of buttons under its messages. TalkBack
 * reads it part by part, and has the same under it, at the time ([BotAnswered]).
 */
@Composable
internal fun BotAnswer(text: String, act: (RowAction) -> Unit, answer: @Composable () -> Unit) {
    var open by remember { mutableStateOf(false) }
    val place = remember { arrayOfNulls<LayoutCoordinates>(1) }
    Box(
        Modifier.fillMaxWidth().onPlaced { place[0] = it }.holdToSelect { open = true }.testTag("bot-answer"),
    ) {
        answer()
        LiftedMenu(
            open, { place[0]?.takeIf { it.isAttached }?.let { Rect(it.positionInWindow(), it.size.toSize()) } }, { open = false },
            row = answer,
        ) {
            MenuCard {
                MenuRow("Copy", R.drawable.ic_doc_on_doc) { open = false; act(RowAction.Copy(text)) }
                MenuRow("Quote", TrekSymbol.quote) { open = false; act(RowAction.Quote(text)) }
            }
        }
    }
}

/** When a bot answered, which offers TalkBack what's done with the answer. */
@Composable
internal fun BotAnswered(time: String, end: String, act: (RowAction) -> Unit) = Text(
    time, color = Trek.colors.muted, style = TrekType.caption,
    modifier = Modifier.semantics {
        customActions = listOf(
            CustomAccessibilityAction("Copy response") { act(RowAction.CopyResponse(end)); true },
            CustomAccessibilityAction("Quote part of the response") { act(RowAction.QuoteResponse(end)); true },
        )
    },
)
