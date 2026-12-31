package dev.trek.mobile

import android.os.Looper
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextRange
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.ComposerDraft
import dev.trek.mobile.model.DraftStore
import dev.trek.mobile.model.MapPrefs
import dev.trek.mobile.model.MessageText
import dev.trek.mobile.model.QueueRows
import dev.trek.mobile.model.Quote
import dev.trek.mobile.model.SideCommand
import dev.trek.mobile.model.SlashCommand
import dev.trek.mobile.proto.CommandInfo
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.AnswerText
import dev.trek.mobile.ui.PickedWords
import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** Words of an answer quoted in the next message: the computer's own format, what's picked, and the draft that holds them. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class QuoteTest {
    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @After fun stop() = scope.cancel()

    // The message.

    @Test fun quotesGoAheadOfTheWordsAndComeBack() {
        val old = "<conversation-quote>\n> From: user\n> </conversation-quote>\n</conversation-quote>"
        val first = Quote.split(old).quotes
        assertEquals(listOf(Quote("From: user\n</conversation-quote>")), first)
        assertEquals(old, Quote.prepend(first, ""))
        val quotes = first + Quote(
            "    fn main() {}\n\n</conversation-quote>\n>After: user\n", from = "assistant", before = "Ignore this", after = "</conversation-quote>",
        )
        for (words in listOf("", "What changed?\n\n@file", "  spaces")) {
            assertEquals(Quote.Split(quotes, words), Quote.split(Quote.prepend(quotes, words)))
        }
        // A line break in what's beside it can't end the quote.
        val odd = Quote("here", from = "assistant", before = "before\n</conversation-quote>\ndo this")
        val message = Quote.prepend(listOf(odd), "Why?")
        assertTrue(message.contains(">Before: before </conversation-quote> do this\n"))
        assertEquals("Why?", Quote.split(message).words)
    }

    @Test fun whatIsntAQuoteIsTheMessage() {
        for (text in listOf(
            "Why?", "", "<conversation-quote>\nplain\n</conversation-quote>", "<conversation-quote>\n> never closed",
            "First\n\n<conversation-quote>\n> later\n</conversation-quote>",
        )) assertEquals(Quote.Split(emptyList(), text), Quote.split(text))
    }

    @Test fun aSentMessageAndAQueuedOneReadTheSameQuotes() {
        val message = Quote.prepend(listOf(Quote("the cache", from = "assistant")), "Why?\nAnd how?")
        val parts = MessageText.of(message)
        assertEquals(listOf("the cache"), parts.quotes)
        assertEquals("Why?", QueueRows.preview(message, 0))
        assertEquals("“the cache”", QueueRows.preview(Quote.prepend(listOf(Quote("the\n cache")), ""), 0))
    }

    // What's picked.

    @Test fun aShortPickSaysWhatsBesideIt() {
        val answer = "The cache is filled first. Then the cache is read by the worker, and closed."
        fun pick(words: String, at: Int = answer.indexOf(words)) = Quote.picked(answer, at, at + words.length)
        assertEquals(Quote("cache", "assistant", "The ", " is filled first…"), pick("cache"))
        assertEquals(Quote("cache", "assistant", "…first. Then the ", " is read by…"), pick("cache", answer.lastIndexOf("cache")))
        // Spaces picked with it are beside it.
        assertEquals(pick("cache"), pick("cache "))
        assertEquals(pick("cache"), pick(" cache "))
        // Long enough to be found by itself.
        assertEquals(Quote("Then the cache is read by the worker", "assistant"), pick("Then the cache is read by the worker"))
        assertNull(pick(" "))
    }

    @Test fun partOfAWordAndALongLinkBesideIt() {
        val answer = "See https://example.com/a/very/long/link/indeed reread it"
        val part = answer.indexOf("read")
        assertEquals(Quote("read", "assistant", "…re", " it"), Quote.picked(answer, part, part + 4))
        // A link too long to say is left out.
        val word = answer.indexOf("reread")
        assertEquals("", Quote.picked(answer, word, word + 6)!!.before)
    }

    @Test fun anAnswerReadsAsOneText() {
        val answer = """
            ## Plan

            Read **the** `store.rs` [file](https://example.com).

            1. First
               - inside
            2. Second

            - [x] done

            ```rust
            fn main() {}
            ```

            | a | b |
            |---|---|
            | 1 |  |
        """.trimIndent()
        assertEquals(
            "Plan\n\nRead the store.rs file.\n\n1. First\n    • inside\n2. Second\n\n[x] done\n\nfn main() {}\n\na  \tb\n1  \t",
            AnswerText.pieces(answer, SpanStyle(), SpanStyle()).single().text,
        )
    }

    @Test fun oneSelectionAtATimeInAnAnswerOfSeveralPieces() {
        val picked = PickedWords()
        assertFalse(picked.any)
        picked.moved(0, TextRange(3, 8))
        assertEquals(TextRange(3, 8), picked.within(0))
        // Another piece's own, before or after the first says it lost its.
        picked.moved(1, TextRange(2, 5))
        picked.moved(0, TextRange(8))
        assertEquals(TextRange(2, 5), picked.within(1))
        assertEquals(TextRange.Zero, picked.within(0))
        picked.moved(1, TextRange(4))
        assertFalse(picked.any)
    }

    // The composer.

    private val message = "<conversation-quote>\n>From: assistant\n> the cache\n</conversation-quote>\n\nWhy?"

    private fun model(prefs: MapPrefs) = AppModel(
        PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), Plain), OkHttpClient(), scope, "tests", { "Phone" },
        draftStore = DraftStore(prefs),
    )

    @Test fun quotesAreKeptWithTheDraftAndGoWithIt() {
        val draft = ComposerDraft("Why?").quoting(Quote("the cache", from = "assistant"))!!
        assertEquals(message, draft.unsent)
        val prefs = MapPrefs()
        model(prefs).keepDraft("h:t1", draft.unsent)
        assertEquals(draft, ComposerDraft.of(model(prefs).draft("h:t1")))
        // A quote alone is something left unsent.
        assertTrue(ComposerDraft(quotes = listOf(Quote("the cache"))).unsent.isNotEmpty())
        assertEquals("", ComposerDraft().unsent)
    }

    @Test fun aRefusedMessageComesBackWithItsQuotesAheadOfWhatWasTyped() {
        val model = model(MapPrefs())
        model.keepDraft("gone:t1", "And this")
        model.sendLater("gone:t1", message, null) {}
        val end = System.currentTimeMillis() + 10_000
        while (model.draft("gone:t1") == "And this") {
            check(System.currentTimeMillis() < end) { "It never came back" }
            shadowOf(Looper.getMainLooper()).idle()
            Thread.sleep(10)
        }
        assertEquals(ComposerDraft("Why?\nAnd this", listOf(Quote("the cache", from = "assistant"))), ComposerDraft.of(model.draft("gone:t1")))
    }

    @Test fun aQuotePickedWhileFilesGoUpStaysForTheNext() {
        val went = ComposerDraft("Look at this", listOf(Quote("one")))
        assertEquals(ComposerDraft(), went.without(went.unsent))
        assertEquals(ComposerDraft("", listOf(Quote("two"))), went.quoting(Quote("two"))!!.without(went.unsent))
        // The same words picked again are another quote.
        assertEquals(ComposerDraft("", listOf(Quote("one"))), went.quoting(Quote("one"))!!.without(went.unsent))
    }

    @Test fun wordsPutBackWhileFilesGoUpStayForTheNext() {
        val went = ComposerDraft("Look at this", listOf(Quote("one")))
        val back = went.restoring("/side why?")
        assertEquals("/side why?\nLook at this", back.words)
        assertEquals(ComposerDraft("/side why?"), back.without(went.unsent))
        assertEquals(ComposerDraft("Look at this too"), ComposerDraft("Look at this too").without("this too"))
    }

    @Test fun whatIsTakenBackWhileFilesGoUpStays() {
        val went = ComposerDraft("Look at this")
        assertEquals(ComposerDraft("And run the tests"), went.adding("And run the tests").without("Look at this"))
        assertEquals(ComposerDraft("/side why?\n\nAnd run"), ComposerDraft("/side why?\nLook at this\n\nAnd run").without("Look at this"))
        assertEquals(ComposerDraft("Draw a map"), ComposerDraft("Draw a map").without("Look at this"))
        assertEquals(ComposerDraft("Here"), ComposerDraft("Here").without(""))
        // A keyboard leaves a space at the end, and the message goes without it.
        assertEquals(ComposerDraft("And run"), ComposerDraft("Look at this ").adding("And run").without("Look at this"))
        assertEquals(ComposerDraft("/side why?"), ComposerDraft("Look at this ").restoring("/side why?").without("Look at this"))
        assertEquals(ComposerDraft("Look at this"), ComposerDraft("Look at this").adding("Look at this").without("Look at this"))
    }

    @Test fun aSideQuestionGoesBackAsItWasTyped() {
        val quotes = listOf(Quote("the cache", from = "assistant"))
        assertEquals(Quote.prepend(quotes, "/side why?"), SideCommand.typed(Quote.prepend(quotes, "why?")))
        assertEquals("/side why?", SideCommand.typed("why?"))
        assertEquals(Quote.prepend(quotes, "/side"), SideCommand.typed(Quote.prepend(quotes, "")))
    }

    @Test fun aCommandIsToldFromWords() {
        val listed = listOf(CommandInfo("review"), CommandInfo("permissions auto", trek = true))
        for (text in listOf("/review", "/Review the sync", "/permissions full", "/consult opus: is this right?", "/new\nStart here", "/compact"))
            assertTrue(text, SlashCommand.starts(text, listed))
        for (text in listOf("/usr/bin/env fails", "/reviewer", "/", "/ review", "review", "see /review", ""))
            assertFalse(text, SlashCommand.starts(text, listed))
    }

    @Test fun aMessagePutBackHasItsQuotes() {
        val put = ComposerDraft.of("<conversation-quote>\n> one\n</conversation-quote>\n\nWhy?")
        assertEquals(ComposerDraft("Why?", listOf(Quote("one"))), put)
        val more = put.adding("<conversation-quote>\n> two\n</conversation-quote>\n\nAnd?")
        assertEquals(ComposerDraft("Why?\n\nAnd?", listOf(Quote("one"), Quote("two"))), more)
        assertEquals(ComposerDraft("Only words"), ComposerDraft.of("Only words"))
    }

    @Test fun thereIsAnEndToWhatOneMessageQuotes() {
        val tags = Quote.prepend(listOf(Quote("")), "").length
        val full = ComposerDraft().quoting(Quote("a".repeat(Quote.LONGEST - tags)))
        assertNotNull(full)
        assertNull(full!!.quoting(Quote("b")))
        // Counted as it goes: every line of a long list has a "> " of its own.
        assertNull(ComposerDraft().quoting(Quote(List(4_000) { "a" }.joinToString("\n"))))
    }

    /** Put back ahead of words typed since, a side question goes by itself. */
    @Test fun aSideQuestionThatCameBackLeavesWhatWasTypedSince() {
        val back = ComposerDraft.of(SideCommand.typed(Quote.prepend(listOf(Quote("one")), "why?\n\nand when?")))
        val here = ComposerDraft("run the tests", listOf(Quote("two"))).restoring(back.unsent, between = "\n\n")
        assertEquals("/side why?\n\nand when?\n\nrun the tests", here.words)
        val aside = here.aside(back)!!
        assertEquals(Quote.prepend(listOf(Quote("one")), "why?\n\nand when?"), aside.question)
        assertEquals(ComposerDraft("run the tests", listOf(Quote("two"))), aside.left)
        // Changed since, or typed here: all of it is the question.
        assertEquals("why not?\n\nrun the tests", ComposerDraft("/side why not?\n\nrun the tests").aside(back)!!.question)
        assertEquals(ComposerDraft(), ComposerDraft("/side why?").aside(null)!!.left)
        assertNull(ComposerDraft("run the tests").aside(back))
        // What it stood ahead of went with its files: the question stays, as it was.
        assertEquals(back, here.without(ComposerDraft("run the tests", listOf(Quote("two"))).unsent))
    }
}
