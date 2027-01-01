package dev.trek.mobile

import dev.trek.mobile.model.ThreadStore
import dev.trek.mobile.proto.RemoteCard
import dev.trek.mobile.proto.Item
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A page sent whole keeps what the phone had loaded when it can, by what the items say. */
class TranscriptResetTest {
    private fun loaded(items: List<dev.trek.mobile.proto.Item>, n: Int) =
        ThreadStore().transcript(reset = true, items = Transcripts.last(items, n), seq = items.size.toLong(), more = items.size > n)

    private fun ThreadStore.says() = items.map(ThreadStore::mark)

    @Test fun aTurnEndingKeepsWhatWasLoadedBeforeThePage() {
        val working = Transcripts.of(60)
        val ended = Transcripts.of(60, ended = true)
        val store = loaded(working, 200)
        val page = Transcripts.last(ended, 60)
        // The two dropped thoughts moved every later id: the page doesn't line up by id.
        assertEquals(ThreadStore.Fit.Rewritten, ThreadStore.fit(page, store.items))
        val after = store.transcript(reset = true, items = page, seq = 10_000, more = true)
        // Everything before the page is still there, as it was; the page follows it, with no hole and no twice.
        assertEquals(ended.map(ThreadStore::mark).takeLast(after.items.size), after.says())
        assertEquals(after.items.size, after.items.map { it.id }.toSet().size)
        assertTrue(after.more)
        assertNull(after.gap)
    }

    @Test fun comingBackWithManyNewItemsFillsTheHole() {
        val before = Transcripts.of(60)
        val now = Transcripts.of(100, ended = true)
        val store = loaded(before, 200)
        val page = Transcripts.last(now, 60)
        val after = store.transcript(reset = true, items = page, seq = 10_000, more = true)
        val gap = after.gap!!
        assertEquals(page.first().id, gap.before)
        assertEquals(page.first().seq.toInt() - 1 - 300 - 1, gap.missing)
        val filled = after.fill(Transcripts.before(now, gap.before, gap.limit), after.generation)
        assertNull(filled.gap)
        // What was loaded stays, and runs on into the page with nothing missing.
        val first = filled.items.first().id
        assertEquals(now.dropWhile { it.id != first }.map(ThreadStore::mark), filled.says())
    }

    @Test fun theSamePageOnceMoreLeavesTheHoleToBeFilled() {
        val before = Transcripts.of(60)
        val now = Transcripts.of(300, ended = true)
        val page = Transcripts.last(now, 60)
        val after = loaded(before, 200).transcript(reset = true, items = page, seq = 10_000, more = true)
        val gap = after.gap!!
        // Told to read it again while the missing ones are on their way: they still go in.
        val again = after.transcript(reset = true, items = page, seq = 10_000, more = true)
        assertEquals(gap, again.gap)
        val filled = again.fill(Transcripts.before(now, gap.before, gap.limit + gap.missing), after.generation)
        val first = filled.items.first().id
        assertNull(filled.gap)
        assertEquals(now.dropWhile { it.id != first }.map(ThreadStore::mark), filled.says())
    }

    @Test fun aCardIsntTakenForAnotherWhereThePageStarts() {
        fun card(key: String) = Item(id = "", kind = "card", card = RemoteCard(key = key))
        // Two cards stand where the page starts; one far above them moves to the end.
        val turns = Transcripts.of(100, ended = true)
        val was = (turns.take(50) + card("x") + turns.subList(50, 299) + card("y") + card("z") + turns.drop(299))
            .mapIndexed { i, item -> item.copy(id = "i$i", seq = i + 1L) }
        val now = (was.take(50) + was.drop(51) + was[50]).mapIndexed { i, item -> item.copy(id = "i$i", seq = i + 1L) }
        val page = now.drop(300)
        assertEquals("z", page.first().card?.key)
        var store = loaded(was, was.size).transcript(reset = true, items = page, seq = 10_000, more = true)
        while (store.gap != null) store = store.fill(Transcripts.before(now, store.gap!!.before, store.gap!!.limit), store.generation)
        assertEquals(now.map { it.id to ThreadStore.mark(it) }, store.items.map { it.id to ThreadStore.mark(it) })
    }

    @Test fun aCardThatMovesWhileAHoleIsBeingFilledLeavesNoneBehind() {
        val was = Transcripts.of(300, ended = true)
        val holed = loaded(Transcripts.of(60), 200).transcript(reset = true, items = Transcripts.last(was, 200), seq = 10_000, more = true)
        assertTrue(holed.gap!!.missing > 0)
        val old = 100
        val now = (was.take(old) + was.drop(old + 1) + was[old]).mapIndexed { i, item -> item.copy(id = "i$i", seq = i + 1L) }
        var store = holed.transcript(reset = true, items = Transcripts.last(now, 60), seq = 20_000, more = true)
        while (store.gap != null) store = store.fill(Transcripts.before(now, store.gap!!.before, store.gap!!.limit), store.generation)
        val first = store.items.first().id
        assertEquals(now.dropWhile { it.id != first }.map { it.id to ThreadStore.mark(it) }, store.items.map { it.id to ThreadStore.mark(it) })
    }

    @Test fun aCardMovedDownALongThreadIsThereOnceWithEveryItemUnderItsOwnId() {
        // The reader went back past the card's old place, far above the page and its first check.
        val was = Transcripts.of(400, ended = true)
        val old = was.size - 1_200
        val now = (was.take(old) + was.drop(old + 1) + was[old]).mapIndexed { i, item -> item.copy(id = "i$i", seq = i + 1L) }
        var store = loaded(was, 1_500).transcript(reset = true, items = Transcripts.last(now, 200), seq = 10_000, more = true)
        var asked = 0
        while (store.gap != null) {
            val gap = store.gap!!
            store = store.fill(Transcripts.before(now, gap.before, gap.limit), store.generation)
            assertTrue("asked $asked times", ++asked < 10)
        }
        val first = store.items.first().id
        assertEquals(now.dropWhile { it.id != first }.map { it.id to ThreadStore.mark(it) }, store.items.map { it.id to ThreadStore.mark(it) })
        assertEquals("i${was.size - 1_500}", first)
    }

    @Test fun thoughtsDroppedAboveThePageAreCheckedAndPutRight() {
        // A long last turn: its empty thoughts are far above the 60 items sent.
        val working = Transcripts.of(10, lastTools = 100)
        val ended = Transcripts.of(10, ended = true, lastTools = 100)
        val store = loaded(working, 200)
        val page = Transcripts.last(ended, 60)
        val after = store.transcript(reset = true, items = page, seq = 10_000, more = true)
        val gap = after.gap!!
        assertEquals(0, gap.missing)
        val filled = after.fill(Transcripts.before(ended, gap.before, gap.limit), after.generation)
        assertEquals(ended.map(ThreadStore::mark), filled.says())
        assertEquals(ended.map { it.id }, filled.items.map { it.id })
    }

    @Test fun beforeTheCheckNothingIsThereTwice() {
        // What the app does when the check can't be asked: nothing is missing, so what was kept stays.
        val working = Transcripts.of(10, lastTools = 100)
        val ended = Transcripts.of(10, ended = true, lastTools = 100)
        val after = loaded(working, 200).transcript(reset = true, items = Transcripts.last(ended, 60), seq = 10_000, more = true)
        assertTrue(after.items.size > 60)
        assertEquals(after.items.size, after.items.map { it.id }.toSet().size)
    }

    @Test fun aHoleTooBigToFillDropsWhatWasKept() {
        val store = loaded(Transcripts.of(40), 200)
        val now = Transcripts.of(2600, ended = true)
        val after = store.transcript(reset = true, items = Transcripts.last(now, 60), seq = 10_000, more = true)
        assertEquals(Transcripts.last(now, 60).map(ThreadStore::mark), after.says())
        assertNull(after.gap)
    }

    @Test fun aPageThatLinesUpContinuesIt() {
        val items = Transcripts.of(60)
        val store = loaded(items, 200)
        val more = items + items.last().copy(id = "i${items.size}", kind = "turn_end", text = null, at = 9_999_999, seq = items.size + 1L)
        val page = Transcripts.last(more, 60)
        assertTrue(ThreadStore.fit(page, store.items) is ThreadStore.Fit.Continues)
        val after = store.transcript(reset = true, items = page, seq = 10_000, more = true)
        assertEquals(Transcripts.last(more, 201).map(ThreadStore::mark), after.says())
        assertEquals(store.generation, after.generation)
    }

    @Test fun aRewindReplacesFromWhereItWasRewound() {
        val items = Transcripts.of(60)
        val store = loaded(items, 200)
        // Rewound to item 250: what follows is new.
        val rewound = items.take(250) + Transcripts.of(3).map { it.copy(text = "New: " + it.text.orEmpty(), at = (it.at ?: 0) + 5_000_000) }
            .mapIndexed { i, it -> it.copy(id = "i${250 + i}", seq = 400L + i) }
        val page = Transcripts.last(rewound, 60)
        val after = store.transcript(reset = true, items = page, seq = 500, more = true)
        assertEquals(Transcripts.last(rewound, after.items.size).map(ThreadStore::mark), after.says())
        assertFalse(after.says().any { it.contains("Answer 59") })
    }

    @Test fun theWholeTranscriptSentAgainReplacesIt() {
        val store = loaded(Transcripts.of(10), 200)
        val now = Transcripts.of(8, ended = true)
        val after = store.transcript(reset = true, items = now, seq = 100, more = false)
        assertEquals(now.map(ThreadStore::mark), after.says())
    }

    @Test fun aMarkStaysWhenTheIdMoves() {
        val a = Transcripts.of(5)
        val b = Transcripts.of(5, ended = true)
        // Question 2 is at the same place; turn 4's answer moved up two places but says the same.
        assertEquals(ThreadStore.mark(a[10]), ThreadStore.mark(b[10]))
        val answer = a.last { it.kind == "assistant" }
        val moved = b.last { it.kind == "assistant" }
        assertFalse(answer.id == moved.id)
        assertEquals(ThreadStore.mark(answer), ThreadStore.mark(moved))
    }
}
