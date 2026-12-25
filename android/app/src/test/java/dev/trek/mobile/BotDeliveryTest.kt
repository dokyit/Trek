package dev.trek.mobile

import dev.trek.mobile.model.*
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.*
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.yield
import org.junit.Assert.*
import org.junit.Test

class BotDeliveryTest {
    private val ana = BotTarget("bot", "ana")
    private val chat = BotChat("bot", "ana", messages = listOf(BotMessage("before", "you", "Hello", 1)))
    private val request = ReadBotChat("bot", "ana")
    private fun CoroutineScope.state() = Integrations("host", { _, _ -> error("Unexpected request") }, { false }, this)

    @Test fun aNewPersonCannotTakeOverAnOpenChat() = runTest {
        val state = state()
        val first = state.receiveChat(null.poll("bot", null), null, chat)
        state.keep(ana, TalkDraft("for Ana"))
        val next = first.poll("bot", null)
        assertEquals("ana", next.conversation)
        val other = chat.copy(conversation = "bo")
        assertThrows(RequestFailed::class.java) { state.receiveChat(next, first, other) }
        assertEquals("bo", first.poll("bot", "bo").conversation)
        assertNull(state.talk.value[BotTarget("bot", "bo")])
        state.sendReply(ana, other, "for Ana", null, { error("Wrong chat") }, {}, {})
        assertEquals("for Ana", state.talk.value[ana]?.text)
        assertFalse(next.gone(RequestFailed("Not connected", RequestFailed.UNSURE)))
        assertTrue(next.gone(RequestFailed("No such conversation", "not_found")))
        val fallback = state.receiveChat(null.poll("bot", null), null, other)
        assertEquals("bo", fallback.conversation)
        assertNull(state.talk.value[BotTarget("bot", "bo")])
        assertEquals("for Ana", state.talk.value[ana]?.text)
    }

    @Test fun nextSendWhileRetryReceiptIsPending() = runTest {
        val state = state()
        val seen = CompletableDeferred<Unit>()
        val sent = mutableListOf<String>()
        val deliver: suspend (BotSend) -> String? = {
            assertEquals("ana", it.conversation)
            sent.add(it.text)
            null
        }
        state.keep(ana, TalkDraft("next"))
        val failed = BotUnsent("retry", "first", "Refused", 0)
        state.sendReply(ana, chat.copy(unsent = listOf(failed)), "first", "retry", deliver, { seen.await() }, {})
        yield()
        assertEquals("next", state.talk.value[ana]?.text)
        state.sendReply(ana, chat, "next", null, deliver, {}, {})
        yield()
        seen.complete(Unit)
        yield()
        assertEquals(listOf("first", "next"), sent)
        assertFalse(state.talk.value[ana]?.busy == true)
    }

    @Test fun pollBeforeTimeoutDoesNotOfferADuplicateSend() = runTest {
        val state = state()
        val timeout = CompletableDeferred<Unit>()
        state.keep(ana, TalkDraft("Hello"))
        state.sendReply(ana, chat, "Hello", null, {
            timeout.await()
            throw RequestFailed("Timed out", RequestFailed.UNSURE)
        }, {}, {})
        yield()
        state.receiveChat(request, chat, chat.copy(messages = chat.messages + BotMessage("new", "you", " Hello ", 2)))
        timeout.complete(Unit)
        yield()
        assertNull(state.talk.value[ana]?.failed)
        assertFalse(state.talk.value[ana]?.busy == true)
    }

    @Test fun droppedConnectionWaitsForTheRightEcho() = runTest {
        val state = state()
        state.keep(ana, TalkDraft("Hello"))
        state.sendReply(ana, chat, "Hello", null, { throw RequestFailed("Lost connection", RequestFailed.UNSURE) }, {}, {})
        yield()
        assertNull(state.talk.value[ana]?.failed)
        state.receiveChat(request, chat, chat.copy(messages = chat.messages + BotMessage("p", "person", "Hello", 2)))
        state.receiveChat(ReadBotChat("bot", "bo"), null, chat.copy(conversation = "bo"))
        assertEquals(Delivery.Unconfirmed, state.talk.value.getValue(ana).pending.single().delivery)
        state.receiveChat(request, chat, chat.copy(messages = chat.messages + BotMessage("new", "you", "Hello", 3)))
        assertNull(state.talk.value[ana])
    }

    @Test fun lateTimeoutCannotUndoTheNextDraft() = runTest {
        val state = state()
        val timeout = CompletableDeferred<Unit>()
        state.keep(ana, TalkDraft("First"))
        state.sendReply(ana, chat, "First", null, {
            timeout.await()
            throw RequestFailed("Lost connection", RequestFailed.UNSURE)
        }, {}, {})
        yield()
        state.receiveChat(request, chat, chat.copy(messages = chat.messages + BotMessage("new", "you", "First", 2)))
        state.keep(ana, TalkDraft("next"))
        timeout.complete(Unit)
        yield()
        assertEquals(TalkDraft("next"), state.talk.value[ana])
    }

    @Test fun repeatedWordsNeedSeparateReceipts() = runTest {
        val state = state()
        val text = "x".repeat(500)
        repeat(2) {
            state.keep(ana, (state.talk.value[ana] ?: TalkDraft()).copy(text = text))
            state.sendReply(ana, chat, text, null, { null }, {}, {})
            yield()
        }
        val first = chat.copy(messages = chat.messages + BotMessage("1", "you", text.take(300), 2, cut = true))
        repeat(2) { state.receiveChat(request, chat, first) }
        assertEquals(1, state.talk.value.getValue(ana).pending.size)
        state.receiveChat(request, first, first.copy(messages = first.messages + BotMessage("2", "you", text, 3)))
        assertNull(state.talk.value[ana])
    }

    @Test fun onlyANewFailureCanSettleAnUnconfirmedRetry() = runTest {
        val state = state()
        val original = BotUnsent("old", "Hello", "Refused", 1)
        val page = chat.copy(unsent = listOf(original))
        state.keep(ana, TalkDraft("other words"))
        state.sendReply(ana, page, original.text, original.id, { throw RequestFailed("Timed out", RequestFailed.UNSURE) }, {}, {})
        yield()
        state.receiveChat(request, page, page)
        val waiting = state.talk.value.getValue(ana)
        assertEquals(Delivery.Unconfirmed, waiting.pending.single().delivery)
        assertFalse(waiting.available(original))
        val newer = original.copy(id = "new")
        state.receiveChat(request, page, page.copy(unsent = listOf(original, newer)))
        val settled = state.talk.value.getValue(ana)
        assertTrue(settled.pending.isEmpty())
        assertFalse(settled.available(original))
        assertTrue(settled.available(newer))
        assertEquals("other words", settled.text)
    }

    @Test fun aDefiniteRefusalCanStillBeRetried() = runTest {
        val state = state()
        state.keep(ana, TalkDraft("Hello"))
        state.sendReply(ana, chat, "Hello", null, { throw RequestFailed("Paused", "conflict") }, {}, {})
        yield()
        val failed = state.talk.value.getValue(ana)
        assertEquals("Hello", failed.failed?.text)
        assertTrue(failed.pending.isEmpty())
        state.keep(ana, failed.copy(text = "later"))
        state.sendReply(ana, chat, "Hello", null, { null }, {}, {})
        yield()
        assertEquals("later", state.talk.value[ana]?.text)
        assertNull(state.talk.value[ana]?.failed)
    }
}
