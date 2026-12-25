package dev.trek.mobile

import dev.trek.mobile.model.*
import dev.trek.mobile.proto.*
import org.junit.Assert.*
import org.junit.Test

class LinkedStateTest {
    private val link = Item("l", kind = "thread_link", state = "finished")
    private val t = ThreadSummary("thread")
    @Test fun dismissingDoesNotFinish() {
        assertEquals(LinkedState.Interrupted, LinkedState.of(link, t.copy(cut_short = CutShort())))
        val left = wireJson.decodeFromString<ThreadSummary>("""{"id":"t","cut_left":true}""")
        assertEquals(LinkedState.Interrupted, LinkedState.of(link, left))
        assertEquals(LinkedState.Working, LinkedState.of(link, left.copy(run_state = "working")))
        assertEquals(LinkedState.Paused, LinkedState.of(link, t.copy(needs = Needs("limit"))))
        assertEquals(LinkedState.Interrupted, LinkedState.of(link.copy(interrupted = true), null))
        assertEquals(LinkedState.Finished, LinkedState.of(link.copy(interrupted = true), t))
    }
    @Test fun stoppedToolIsNeitherFailedNorRunning() {
        val tool = Item("a", kind = "tool", interrupted = true, status = "failed")
        val block = Block.Steps(listOf(tool, tool.copy(status = "running")))
        assertFalse(block.running)
        assertEquals(0, block.failed)
    }
    @Test fun reportsAndActions() {
        val prefix = "[Trek] Thread “Example” (t) "
        assertEquals("Thread “Example” was interrupted", wakeSummary(prefix + "was interrupted before it finished"))
        assertEquals("Thread “Example” paused at its usage limit", wakeSummary(prefix + "is paused at its usage limit"))
        assertEquals("Thread “Example” can't be followed any more", wakeSummary(prefix + "can't be followed any more"))
        assertEquals("resume_interrupted", ThreadAction.ResumeInterrupted.kind)
        assertTrue(ThreadAction.ContinueOnAccount("work").json().toString().contains("\"account\":\"work\""))
        assertFalse(ThreadAction.ContinueOnAccount(null).json().containsKey("account"))
    }
}
