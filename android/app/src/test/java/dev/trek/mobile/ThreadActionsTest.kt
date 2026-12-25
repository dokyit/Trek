package dev.trek.mobile

import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.SharedWith
import dev.trek.mobile.model.ThreadActions
import dev.trek.mobile.model.sharedWith
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.net.Transport
import dev.trek.mobile.net.TrekConnection
import dev.trek.mobile.phone.ComputerPlan
import dev.trek.mobile.proto.AnswerResponse
import dev.trek.mobile.proto.BotState
import dev.trek.mobile.proto.BotsList
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.GetBots
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.HomeMessage
import dev.trek.mobile.proto.HostInfo
import dev.trek.mobile.proto.OpenSideChat
import dev.trek.mobile.proto.LimitPause
import dev.trek.mobile.proto.Section
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.SideChatReply
import dev.trek.mobile.proto.SnoozePreset
import dev.trek.mobile.proto.ThreadAction
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.ui.LimitWords
import dev.trek.mobile.ui.awayWords
import dev.trek.mobile.ui.phone.computerNote
import dev.trek.mobile.ui.phone.planVerb
import dev.trek.mobile.ui.phone.planWords
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

/** What a row can do, as the demo's computer answers it, and what the list says about it. */
@OptIn(ExperimentalCoroutinesApi::class)
class ThreadActionsTest {
    private class Heard : TrekConnection.Listener {
        val rows = linkedMapOf<String, ThreadSummary>()
        override fun onState(state: ConnectionState) = Unit
        override fun onWelcome(host: HostInfo, address: String, routes: List<String>, features: List<String>) = Unit
        override fun onMessage(message: ServerMessage) {
            when (message) {
                is ServerMessage.Snapshot -> message.threads.forEach { rows[it.id] = it }
                is ServerMessage.Thread -> rows[message.thread.id] = message.thread
                is ServerMessage.ThreadRemoved -> rows.remove(message.threadId)
                else -> Unit
            }
        }
    }

    private fun TestScope.demo(heard: Heard) = DemoHost(backgroundScope, heard).also { it.start(); advanceTimeBy(1_000); runCurrent() }

    @Test fun theDemoBotFollowsItsApprovalAndTheWorkItStarts() = runTest {
        val heard = Heard()
        val host = demo(heard)
        suspend fun hazel() = (host.request(GetBots, 1_000) as ServerMessage.Reply).read<BotsList>()
            .bots.single { it.id == "bot-hazel" }
        assertNull(heard.rows["t-hazel"])
        assertEquals(BotState.needs_you, hazel().state)
        assertEquals("approval", heard.rows.getValue("t-hazel").needs?.kind)
        host.request(ClientMessage.Answer("t-hazel", "r-hazel", AnswerResponse.Approval("allow", true)), 1_000)
        assertEquals(BotState.working, hazel().state)
        advanceTimeBy(3_000)
        val finished = hazel()
        assertEquals("Finished", finished.words)
        assertTrue(finished.last!!.text.contains("closed both duplicate reports"))
    }

    @Test fun snoozingMovesTheRowAndWakingBringsItBack() = runTest {
        val heard = Heard()
        val host = demo(heard)
        host.request(HomeMessage.Act("t-worktree", ThreadAction.Snooze(preset = SnoozePreset.HOUR)), 1_000)
        assertEquals(Section.SNOOZED, heard.rows.getValue("t-worktree").sectionKind)
        assertTrue(heard.rows.getValue("t-worktree").snoozed_until!! > System.currentTimeMillis())
        host.request(HomeMessage.Act("t-worktree", ThreadAction.Wake), 1_000)
        assertEquals(Section.INBOX, heard.rows.getValue("t-worktree").sectionKind)
        assertNull(heard.rows.getValue("t-worktree").snoozed_until)
    }

    @Test fun deletingAsksFirstAndTakesTheSubAgentsToo() = runTest {
        val heard = Heard()
        val host = demo(heard)
        try {
            host.request(HomeMessage.Act("t-profile", ThreadAction.Delete(confirmed = false)), 1_000)
            fail("it must ask first")
        } catch (e: RequestFailed) {
            assertEquals("conflict", e.code)
            assertTrue(e.message!!.contains("Its sub-agent is deleted with it."))
        }
        assertTrue("t-profile" in heard.rows)
        host.request(HomeMessage.Act("t-profile", ThreadAction.Delete(confirmed = true)), 1_000)
        assertTrue("t-profile" !in heard.rows && "t-profile-bench" !in heard.rows)
    }

    // At a usage limit

    @Test fun theDemosLimitCanBeWaitedForOrCarriedOnElsewhere() = runTest {
        val heard = Heard()
        val host = demo(heard)
        fun row() = heard.rows.getValue("t-limit")
        suspend fun act(action: ThreadAction) = host.request(HomeMessage.Act("t-limit", action), 1_000)
        act(ThreadAction.ResumeAtReset)
        assertEquals(true, row().pause?.resume)
        act(ThreadAction.CancelResume)
        assertEquals(false, row().pause?.resume)
        act(ThreadAction.SnoozeUntilReset)
        assertEquals(row().pause?.resets_at, row().snoozed_until)
        act(ThreadAction.ContinueOnAccount(row().pause!!.other_account!!.account))
        assertNull(row().pause)
        assertTrue(row().queued.isEmpty())
    }

    /** Both send the conversation once more, so they're asked about like a message; waiting isn't. */
    @Test fun carryingOnAsksBeforeItSends() {
        fun shared(action: ThreadAction) = HomeMessage.Act("t", action).sharedWith
        for (action in listOf(ThreadAction.TryAgain, ThreadAction.ContinueOnAccount("b"))) assertEquals(SharedWith.Thread("t"), shared(action))
        for (action in listOf(ThreadAction.ResumeAtReset, ThreadAction.CancelResume, ThreadAction.SnoozeUntilReset, ThreadAction.Pin)) assertNull(shared(action))
    }

    @Test fun theLimitBarSaysWhenItLetsGo() {
        val now = System.currentTimeMillis()
        val pause = LimitPause(resets_at = now + 134 * 60_000)
        assertEquals("Usage limit reached", LimitWords.title(pause))
        assertEquals("Wrapped up before the limit", LimitWords.title(pause.copy(wrapped = true)))
        assertEquals("Usage limit reset", LimitWords.title(pause.copy(cleared = true)))
        val detail = LimitWords.detail(pause, now)
        assertTrue(detail, detail.startsWith("Resets ") && detail.endsWith("(in 2h 14m)"))
        assertTrue(LimitWords.detail(pause.copy(resume = true), now).startsWith("Resumes at "))
        assertEquals("Reset time unknown", LimitWords.detail(LimitPause(), now))
        assertEquals("Work · It should be ready again", LimitWords.onPhone(pause.copy(resets_at = now - 1), "Work", now))
    }

    // Plans that run on a computer

    @Test fun aPlanSaysWhereItRunsAndWhatToPress() {
        fun mac(signs: Boolean, on: Boolean = true) = HostUi(
            "m", "Studio", if (on) ConnectionState.Connected("a:1") else ConnectionState.Stopped, Transport.Plain, "a:1",
            features = if (signs) listOf(Feature.AGENT_SIGN_IN) else emptyList(),
        )
        val claude = ComputerPlan.all.first()
        assertEquals("Ready" to "New thread", planWords(claude, mac(true), mac(true), false, true) to planVerb(mac(true), mac(true), false))
        assertEquals("Pro, Max or Team" to "Pair", planWords(claude, null, null, false, false) to planVerb(null, null, false))
        assertEquals("Finish signing in on Studio" to "Open again", planWords(claude, null, mac(true), true, true) to planVerb(null, mac(true), true))
        assertNull("an older Trek there can't be asked", planVerb(null, mac(false), false))
        assertNull(planVerb(null, mac(true, on = false), false))
        assertTrue(computerNote(listOf(mac(false))).contains("sign in on Studio"))
    }

    @Test fun theToastSaysHowLong() {
        assertEquals(
            listOf("Snoozed for 1 hour", "Snoozed for 3 hours", "Snoozed until tomorrow morning", "Snoozed until next week"),
            SnoozePreset.entries.map(ThreadActions::snoozed),
        )
    }

    @Test fun thePillSaysWhichComputerIsAway() {
        fun host(name: String, state: ConnectionState) = HostUi(name, name, state, Transport.Plain, "a:1")
        val here = host("PC", ConnectionState.Connected("a:1"))
        val away = host("Sam’s MacBook Pro", ConnectionState.Searching("Looking"))
        assertNull(awayWords(listOf(here)))
        assertNull("not started yet isn't out of reach", awayWords(listOf(host("Mini", ConnectionState.Stopped))))
        assertEquals("Can't reach MacBook Pro", awayWords(listOf(here, away))?.words)
        assertEquals("2 machines offline", awayWords(listOf(away, host("Mini", ConnectionState.Unauthorized("No"))))?.words)
        assertEquals("Not let in yet", awayWords(listOf(host("Mini", ConnectionState.Refused("Wait"))))?.words)
    }

    /** A side chat beside a sub-agent is nobody's sub-agent: the thread above lists it with none of its own. */
    @Test fun aSideChatBesideASubAgentHasNoParent() = runTest {
        val demo = demo(Heard())
        val reply = demo.request(OpenSideChat("t-profile-bench", "Which run is the baseline?"), 5_000) as ServerMessage.Reply
        val side = reply.read<SideChatReply>().side!!
        assertNull(side.parent_id)
        assertEquals("Which run is the baseline?", side.title)
    }
}
