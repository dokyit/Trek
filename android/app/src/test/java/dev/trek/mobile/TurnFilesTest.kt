package dev.trek.mobile

import dev.trek.mobile.model.ThreadStore
import dev.trek.mobile.model.bridge
import dev.trek.mobile.proto.*
import dev.trek.mobile.ui.outputNote
import kotlinx.serialization.json.*
import org.junit.Assert.*
import org.junit.Test

class TurnFilesTest {
    @Test fun turnAndCallHaveIndependentIds() {
        val diff = wireJson.parseToJsonElement(TurnDiff("t", "c12", "src/a.rs").encode("8")).jsonObject
        assertEquals("turn_diff", diff["type"]?.jsonPrimitive?.content)
        assertEquals("c12", diff["item_id"]?.jsonPrimitive?.content)
        assertEquals("src/a.rs", diff["path"]?.jsonPrimitive?.content)
        assertTrue(GetToolOutput("t", "call_7").encode("9").contains("\"call_id\":\"call_7\""))
        val reply = ServerMessage.decode("""{"type":"tool_output","re":"9","thread_id":"t","call_id":"call_7","output":"…","total":7812}""")
        assertEquals(7812L, (reply as ServerMessage.Reply).read<ToolOutput>().total)
    }

    @Test fun sizesCountBytesAndOldHostsOnlyHaveTheTail() {
        val tool = Item("i1", kind = "tool", status = "running", output = "é".repeat(2048), output_len = 22528)
        assertEquals("The last 4 KB of 22 KB so far.", tool.outputNote(true, "Mac"))
        assertNull(tool.copy(output_len = 4096).outputNote(true, "Mac"))
        assertTrue(tool.copy(output_len = null).outputNote(false, "Mac")!!.contains("Update Trek on Mac"))
        assertNull(tool.copy(output_len = null, output = "a".repeat(4092)).outputNote(false, "Mac"))
    }

    @Test fun severalPagesCatchUpEvenWhenTheComputerReturnsShortPages() = kotlinx.coroutines.runBlocking {
        val all = Transcripts.of(300, ended = true)
        val store = ThreadStore(items = all.take(100), loaded = true)
        val after = store.transcript(true, all.takeLast(60), 2000, true)
        var reads = 0
        val pages = after.gap!!.bridge { cursor, limit ->
            reads++
            assertTrue(limit <= 500)
            val page = Transcripts.before(all, cursor, minOf(175, limit))
            ServerMessage.TranscriptPage(null, "t", page, page.firstOrNull()?.id != "i0")
        }
        assertTrue(reads > 1)
        assertEquals(all, after.fill(pages, after.generation).items)
    }

    @Test fun answeredRequestsStayBetweenTheSameMessages() {
        val a = Item("i1", kind = "user", text = "ask")
        val b = Item("i2", kind = "assistant", text = "reply")
        val yes = Item("r1", kind = "approval", state = "allowed")
        val answer = Item("r2", kind = "question", state = "answered")
        val waiting = Item("r3", kind = "plan", state = "pending")
        val old = ThreadStore(items = listOf(a, yes, answer, waiting, b), loaded = true)
        fun refresh(vararg items: Item) = old.transcript(true, items.toList(), 9, false).items
        assertEquals(listOf(a, yes, answer, b), refresh(a, b))
        assertEquals(listOf(a, answer, yes, b), refresh(a, yes, b))
        assertEquals(listOf(a.copy(text = "new"), b), refresh(a.copy(text = "new"), b))
    }
}
