package dev.trek.mobile

import dev.trek.mobile.demo.DemoIntegrations
import dev.trek.mobile.model.*
import dev.trek.mobile.proto.*
import dev.trek.mobile.ui.integrations.botSchedule
import kotlinx.serialization.json.*
import org.junit.Assert.*
import org.junit.Test
import java.io.File

class BotChatsTest {
    @Test fun sharedReplies() {
        val path = "ios/TrekTests/Fixtures/integrations-wire.jsonl"
        val replies = generateSequence(File("").absoluteFile) { it.parentFile }.map { File(it, path) }
            .first { it.exists() }.readLines().map { ServerMessage.decode(it) as ServerMessage.Reply }
        val chat = replies.first { it.type == "bot_chat" }.read<BotChat>()
        assertEquals("Ana", chat.messages.last().name)
        assertEquals(listOf("notes.pdf"), chat.messages[1].files)
        assertTrue(chat.more && chat.working && chat.conversations.single().waits)
        assertEquals("u1", chat.unsent.single().id)
        val page = replies.first { it.type == "bot_page" }.read<BotDetails>()
        assertTrue(page.memory.first().pinned && page.threads.first().failed)
        assertEquals(listOf("Browser"), page.may?.uses)
    }

    @Test fun chatWireAndConsent() {
        val text = "**Hello** <a> https://example.com"
        val send = BotSend("b", "c", text)
        val json = wireJson.parseToJsonElement(send.encode("7")).jsonObject
        assertEquals(text, json["text"]?.jsonPrimitive?.content)
        assertEquals("c", json["conversation"]?.jsonPrimitive?.content)
        assertNotNull(send.sharedWith)
        assertFalse(send.toString().contains(text))
        assertFalse(BotSeen("b", null).encode(null).contains("taken"))
        assertTrue(BotSeen("b", "c", listOf("u")).encode(null).contains("\"taken\":[\"u\"]"))
        assertTrue(ReadBotChat("b", "c", "older").encode(null).contains("\"before\":\"older\""))
        assertNotEquals(BotTarget("b", "a"), BotTarget("b", "c"))
    }

    @Test fun demoChatsAppearOnlyOnceAndEveryJobOpensItsOwnThread() {
        val data = dev.trek.mobile.demo.DemoData(1_800_000_000_000)
        assertFalse(data.threads.any { it.id == "t-hazel" || it.id == "t-fern" })
        val rows = data.seedBotChats().associateBy { it.id }
        assertTrue(rows.getValue("t-fern").atWork)
        assertEquals("approval", rows.getValue("t-hazel").needs?.kind)
        val host = DemoIntegrations(data.now)
        val page = (host.answer(ReadBotPage("bot-fern")) as ServerMessage.Reply).read<BotDetails>()
        assertEquals(4, page.threads.size)
        assertTrue(page.threads.last().failed)
        for (job in page.threads) {
            assertEquals(job.title, rows.getValue(job.thread_id).title)
            assertTrue(data.items.getValue(job.thread_id).isNotEmpty())
        }
        assertTrue(data.seedBotChats().isEmpty())
    }

    @Test fun orderAndWords() {
        val list = DemoIntegrations(36000000).botsList().bots.chatOrder()
        assertEquals(listOf("Lead", "Hazel", "Market notes", "Trek on Telegram", "Fern", "Dawn"), list.take(6).map { it.name })
        assertEquals("Needs its key" to null, list[2].line(36000000))
        assertEquals("Working 1m" to "Ana: Is the invoice out yet?", list[3].line(36000000))
        assertEquals("Stopped" to "the address didn’t answer", list.last().line(36000000))
        assertEquals("Working 4m" to "Reading the third page", list[4].line(36000000))
        assertEquals("mondays 09:00", botSchedule(3, 0, "09:00", 1))
        assertEquals("every 24h", botSchedule(4, 0, "09:00", 30))
    }

    @Test fun firstBotMessageKeepsTheQuoteWithoutItsSurroundingWords() {
        val quote = "<conversation-quote>\n>From: assistant\n>Before: the\n>After: ahead\n> ridge trail\n</conversation-quote>"
        val parts = MessageText.of("You are Fern, a bot the user set up in Trek.\n\nNow: $quote\n\nHow far?")
        assertEquals("Fern", parts.bot)
        assertEquals(listOf("ridge trail"), parts.quotes)
        assertEquals("How far?", parts.said)
        assertEquals("> ridge trail\n\nHow far?", parts.copied)
    }

    @Test fun firstMessage() {
        val text = "You are Fern, a bot the user set up in Trek.\n\nNow: earlier\nTrek keeps it on this computer and gives it to you next time.\n\nNow: the ask\n\nNow: later"
        val parts = MessageText.of(text)
        assertEquals("Fern", parts.bot)
        assertEquals("the ask\n\nNow: later", parts.said)
        assertEquals("You are here\n\nNow: keep this", MessageText.of("You are here\n\nNow: keep this").said)
    }
}
