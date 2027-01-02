package dev.trek.mobile

import dev.trek.mobile.model.Usages
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.Limit
import dev.trek.mobile.proto.Provider
import dev.trek.mobile.proto.ResetCredit
import dev.trek.mobile.proto.UsageReply
import dev.trek.mobile.ui.ageLine
import dev.trek.mobile.ui.underLimit
import dev.trek.mobile.ui.untilReset
import java.time.ZoneOffset
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** A computer's plan usage: what's kept of it, and what its screen says. */
@OptIn(ExperimentalCoroutinesApi::class)
class UsageTest {
    private val full = UsageReply(listOf(Provider(AgentRef("codex", "Codex"), limits = listOf(Limit("5-hour limit", 91.0), Limit("Weekly limit", 33.0)))))
    private val notices = mutableListOf<Pair<String, Boolean>>()

    private fun TestScope.usages(ask: suspend (String) -> UsageReply, spend: suspend (String, String) -> Unit = { _, _ -> }) =
        Usages(ask, spend, { work -> launch { work() } }, { text, error -> notices += text to error })

    @Test fun whenItResetsReadsAsTheComputerSaysIt() {
        val now = 1_766_400_000_000L // Mon 22 Dec 2025, 10:40 UTC
        fun at(s: Long) = untilReset(now + s * 1000, now, ZoneOffset.UTC)
        assertEquals("in under a minute", at(-5))
        assertEquals("in under a minute", at(59))
        assertEquals("in 42m", at(42 * 60 + 10))
        assertEquals("in 2h 10m", at(2 * 3600 + 10 * 60))
        assertTrue(at(4 * 86_400), at(4 * 86_400).endsWith("(in 4d)"))
    }

    @Test fun aLimitOlderThanTheOthersSaysSoItself() {
        val now = System.currentTimeMillis()
        val old = now - 3 * 3_600_000 - 5000
        val plain = Limit("5-hour limit", 42.0)
        val kept = Limit("Weekly · Fable", 12.0, as_of = old)
        // All read together: one line under the plan, as an older computer has it too.
        assertEquals("As of 3h ago", ageLine(old, listOf(plain)))
        assertEquals("As of just now", ageLine(now, listOf(plain)))
        assertEquals(null, ageLine(null, listOf(plain)))
        assertEquals(null, underLimit(plain))
        // One left out of the last answer: it says its own time, and the plan says none.
        assertEquals(null, ageLine(old, listOf(plain, kept)))
        assertEquals("As of 3h ago", underLimit(kept))
        val both = underLimit(kept.copy(resets_at = now + 7_230_000))!!
        assertTrue(both, both.startsWith("Resets in 2h") && both.endsWith(" · As of 3h ago"))
    }

    @Test fun itAsksAgainWhileAnAgentIsStillAnswering() = runTest {
        var asked = 0
        val u = usages({ asked++; if (asked < 3) full.copy(loading = true) else full })
        u.load("a")
        runCurrent()
        assertTrue(u.held.value.getValue("a").asking)
        advanceUntilIdle()
        assertEquals(3, asked)
        assertFalse(u.held.value.getValue("a").asking)
        assertEquals(91.0, u.held.value.getValue("a").peak!!, 0.0)
    }

    @Test fun aRefusalKeepsWhatWasShown() = runTest {
        var fails = false
        val u = usages({ if (fails) throw RequestFailed("No answer from the computer") else full })
        u.load("a")
        advanceUntilIdle()
        fails = true
        u.load("a")
        advanceUntilIdle()
        val held = u.held.value.getValue("a")
        assertEquals(full, held.reply)
        assertEquals("No answer from the computer", held.failed)
        assertEquals(listOf("No answer from the computer" to true), notices)
        // Not pressed for: not said.
        u.load("a", quiet = true)
        advanceUntilIdle()
        assertEquals(1, notices.size)
    }

    @Test fun aResetIsSpentOnceHoweverOftenItsPressed() = runTest {
        val spent = mutableListOf<String>()
        val u = usages({ full }, { _, id -> spent += id })
        val credit = ResetCredit("rc-1", "Full reset")
        u.use("a", credit)
        u.use("a", credit)
        advanceUntilIdle()
        assertEquals(listOf("rc-1"), spent)
        assertEquals(listOf("Usage limits reset" to false), notices)
        assertTrue(u.held.value.getValue("a").spending.isEmpty())
        assertEquals(full, u.held.value.getValue("a").reply)
    }
}
