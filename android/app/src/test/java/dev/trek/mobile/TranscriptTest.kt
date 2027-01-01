package dev.trek.mobile

import dev.trek.mobile.model.Block
import dev.trek.mobile.model.StepWords
import dev.trek.mobile.model.TurnRows
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.SubAgentLink
import dev.trek.mobile.ui.MarkdownParser
import dev.trek.mobile.ui.MdBlock
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TranscriptTest {
    private fun tool(id: String, tool: String, detail: String = "", status: String = "done") =
        Item(id = id, kind = "tool", tool = tool, detail = detail, status = status)
    private fun thought(id: String) = Item(id = id, kind = "reasoning", text = "Hm.")
    private fun said(id: String, kind: String = "assistant") = Item(id = id, kind = kind, text = id)

    @Test fun stepsFoldIntoOneRunUntilSomethingElseIsSaid() {
        val blocks = Block.build(
            listOf(
                said("u1", "user"), thought("r1"), tool("t1", "read", "a.kt"), tool("t2", "edit", "a.kt"),
                said("a1"), tool("t3", "command", "ls"),
            ),
        )
        assertEquals(listOf("u1", "g-r1", "a1", "g-t3"), blocks.map { it.id })
        assertEquals(3, (blocks[1] as Block.Steps).items.size)
    }

    @Test fun aWaitingRequestNeitherJoinsNorBreaksARun() {
        val ask = Item(id = "q", kind = "approval", state = "pending")
        val blocks = Block.build(listOf(tool("t1", "read", "a"), ask, tool("t2", "read", "b")))
        assertEquals(1, blocks.size)
        assertEquals(2, (blocks[0] as Block.Steps).items.size)
    }

    @Test fun aSubAgentCallStandsOnItsOwn() {
        val sent = Item(id = "s", kind = "tool", tool = "agent", sub_agent = SubAgentLink(AgentRef("codex"), "Check the tests"))
        val blocks = Block.build(listOf(tool("t1", "read", "a"), sent, tool("t2", "read", "b")))
        assertEquals(listOf("g-t1", "s", "g-t2"), blocks.map { it.id })
    }

    /** What the computer sends for a run GitHub hasn't named yet: no step, and no turn's end. */
    @Test fun aListOfNoChangedFilesIsNoStep() {
        val none = Item(id = "i2", kind = "changes", files = emptyList())
        val blocks = Block.build(listOf(tool("i1", "command", "ls"), none, tool("i3", "command", "ls")))
        assertEquals(listOf("g-i1", "i2", "g-i3"), blocks.map { it.id })
        assertEquals("Ran 1 command", (blocks[0] as Block.Steps).summary)
        assertEquals("Ran 1 command", (blocks[2] as Block.Steps).summary)
        assertEquals(emptyList<String>(), TurnRows.ends(Block.build(listOf(none)), open = false))
    }

    @Test fun aRunIsSummedUpInTheIphonesWordsAndOrder() {
        val items = listOf(
            tool("1", "edit", "a.kt"), thought("2"), tool("3", "edit", "a.kt"), tool("4", "edit", "b.kt"),
            tool("5", "command", "ls"), tool("6", "read", "c"), tool("7", "mystery"),
        )
        assertEquals("Thought once · ran 1 command · read 1 file · edited 2 files · used 1 tool", StepWords.summary(items))
        assertEquals("Worked", StepWords.summary(emptyList()))
        assertEquals("Searched 2 times", StepWords.summary(listOf(tool("1", "search"), tool("2", "search"))))
    }

    @Test fun onlyFailedStepsCountAsFailedAndARunningOneMarksTheRun() {
        val run = Block.Steps(listOf(tool("1", "command", status = "failed"), tool("2", "command", status = "denied"), tool("3", "read", status = "running")))
        assertEquals(1, run.failed)
        assertTrue(run.running)
    }

    @Test fun tokensAreShort() {
        assertEquals("999", StepWords.tokens(999))
        assertEquals("1.2K", StepWords.tokens(1_234))
        assertEquals("2K", StepWords.tokens(2_000))
        assertEquals("171K", StepWords.tokens(171_400))
        assertEquals("1M", StepWords.tokens(1_000_000))
    }

    @Test fun aTableNeedsItsSeparatorAndKeepsTheHeadersWidth() {
        val t = MarkdownParser.blocks(
            """
            | Name | Size | Note |
            |:-----|-----:|:----:|
            | `a|b` | 3 |
            | x \| y | 4 | z | extra |
            """.trimIndent(),
        ).single() as MdBlock.Table
        assertEquals(listOf("Name", "Size", "Note"), t.header)
        assertEquals(listOf(MdBlock.Align.Leading, MdBlock.Align.Trailing, MdBlock.Align.Center), t.align)
        assertEquals(listOf("`a|b`", "3", ""), t.rows[0])
        assertEquals(listOf("x | y", "4", "z"), t.rows[1])

        val notATable = MarkdownParser.blocks("| just | pipes |\n| more |").single()
        assertTrue(notATable is MdBlock.Paragraph)
        assertNull(MarkdownParser.table(listOf("| one |")))
    }

    @Test fun aCodeBlocksLabelIsItsBareLanguage() {
        assertEquals("kotlin", MarkdownParser.codeLabel("Kotlin"))
        assertEquals("ts", MarkdownParser.codeLabel("{.ts} title=x"))
        assertEquals("rust", MarkdownParser.codeLabel("rust,ignore"))
        assertEquals("code", MarkdownParser.codeLabel(""))
    }
}
