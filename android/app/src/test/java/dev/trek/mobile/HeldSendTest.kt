package dev.trek.mobile

import dev.trek.mobile.model.Clock
import dev.trek.mobile.model.HeldSend
import dev.trek.mobile.model.HeldSend.Stage
import dev.trek.mobile.model.HeldSends
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.UiState
import dev.trek.mobile.model.Waking
import dev.trek.mobile.model.canWakeHeld
import dev.trek.mobile.net.CertificatePin
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.net.Transport
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ServerMessage
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** A message whose computer didn't answer: when it goes by itself, once, and when it stays. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class HeldSendTest {
    private val waiting = ConnectionState.Searching("Studio isn't answering.", waiting = true)
    private val key = "studio:t"

    /** Studio gone after it was connected, Laptop awake and able to wake it, and words typed in a thread of Studio's. */
    private inner class World(val test: TestScope, sleeping: Boolean = false) {
        private val pin = Transport.Tls(CertificatePin.Full("ab".repeat(32)))
        var ui = UiState(
            hosts = listOf(
                HostUi("studio", "Studio", ConnectionState.Stopped, pin, "192.168.1.20:7420"),
                HostUi("laptop", "Laptop", ConnectionState.Connected("192.168.1.21:7420"), pin, "192.168.1.21:7420", canWake = setOf("studio")),
            ),
        )
        var box = HeldSend.Box("Run the tests again", emptyList())
        var open = true
        var watched = true
        var sent = 0
        val wakes = mutableListOf<CompletableDeferred<ServerMessage>>()
        val now get() = START + test.testScheduler.currentTime
        private fun change(id: String, f: (HostUi) -> HostUi) { ui = ui.copy(hosts = ui.hosts.map { if (it.hostId == id) f(it) else it }) }
        val held: HeldSends = HeldSends(test.backgroundScope, { id -> ui.hosts.firstOrNull { it.hostId == id } }, { box }, { open }, { it() }, { now })
        val waking = Waking(
            test.backgroundScope, { ui.hosts }, ::change, { emptyList() },
            { _, m, _ -> CompletableDeferred<ServerMessage>().also { if (m is ClientMessage.Wake) wakes.add(it) }.await() },
            { _, _ -> }, {}, { held.waking(it) }, { id, why -> held.failed(id, why) }, { watched }, { now },
        )
        val studio get() = ui.hosts.first { it.hostId == "studio" }
        val stage get() = held.all.value[key]?.stage
        val words get() = held.all.value.getValue(key).words(studio)

        fun state(state: ConnectionState) {
            val was = studio.state
            change("studio") { it.copy(state = state) }
            waking.moved("studio", was, state)
            held.moved("studio", was, state)
        }
        fun connect(lists: Boolean = true) {
            state(ConnectionState.Connected("192.168.1.20:7420"))
            if (lists) held.listed("studio")
        }
        fun gone() { state(ConnectionState.Searching("Reconnecting to Studio…")); state(waiting) }
        fun hold() = held.hold(key) { sent++; box = HeldSend.Box("", emptyList()) }
        fun type(text: String, attached: List<String> = emptyList()) { box = HeldSend.Box(text, attached); held.edited(key) }
        fun wake() { waking.wake("studio"); test.runCurrent() }
        fun run(seconds: Int) = test.advanceTimeBy(seconds * 1000L + 1)

        init {
            connect()
            if (sleeping) waking.heard("studio", ServerMessage.GoingToSleep())
            gone()
        }
    }

    @Test fun aMessageWaitsForItsComputerAndGoesOnce() = runTest {
        val w = World(this)
        w.hold()
        assertEquals(Stage.Asked, w.stage)
        assertEquals(HeldSend.Words("Studio isn't answering", "Offline since ${Clock.day(START)}. Your message hasn't been sent. It's still in the box."), w.words)
        assertTrue(w.ui.canWakeHeld(w.studio))
        w.wake()
        assertEquals(1, w.wakes.size)
        assertEquals(Stage.Waking(START), w.stage)
        assertEquals("Waking Studio", w.words.title)
        assertFalse(w.ui.canWakeHeld(w.studio))
        w.run(24)
        w.connect(lists = false)
        assertEquals("not before its list has come", 0, w.sent)
        assertEquals(Stage.Waking(START), w.stage)
        w.held.listed("studio")
        assertEquals(1, w.sent)
        assertNull(w.stage)
        // Its list again, and another connection: never twice.
        w.held.listed("studio")
        w.gone()
        w.connect()
        w.run(120)
        assertEquals(1, w.sent)
    }

    @Test fun aConnectionThatGoesBeforeItsListComesIsNotTheOne() = runTest {
        val w = World(this)
        w.hold()
        w.wake()
        w.connect(lists = false)
        w.gone()
        assertEquals(Stage.Waking(START), w.stage)
        w.connect(lists = false)
        assertEquals("the list of the connection before doesn't count", 0, w.sent)
        w.held.listed("studio")
        assertEquals(1, w.sent)
    }

    @Test fun itIsOnlySaidToSleepWhenItSaidSo() = runTest {
        val w = World(this, sleeping = true)
        w.hold()
        assertEquals(HeldSend.Words("Studio is asleep", "It went to sleep ${Clock.at(START)}. Your message hasn't been sent. It's still in the box."), w.words)
        // Found gone as the app came back: when it went isn't known, so it isn't said.
        w.connect()
        w.watched = false
        w.gone()
        w.hold()
        assertEquals(HeldSend.Words("Studio isn't answering", "Your message hasn't been sent. It's still in the box."), w.words)
    }

    /** It's back, and its list never comes. */
    @Test fun theNinetySecondsEndAlsoOnceItsConnected() = runTest {
        val w = World(this)
        w.hold()
        w.wake()
        w.run(20)
        w.connect(lists = false)
        w.run(69)
        assertTrue(w.stage is Stage.Waking)
        w.run(2)
        assertEquals(Stage.Failed(), w.stage)
        w.held.listed("studio")
        assertEquals(0, w.sent)
    }

    @Test fun editedItStays() = runTest {
        val w = World(this)
        w.hold()
        w.type("Run the tests again, please")
        assertEquals("nothing is on its way yet, so it still says so", Stage.Asked, w.stage)
        w.wake()
        w.type("Run the tests")
        assertNull(w.stage)
        // Sent again while it's being woken, it waits as it is now; something attached is a change too.
        w.hold()
        assertTrue(w.stage is Stage.Waking)
        w.type("Run the tests", listOf("photo"))
        assertNull(w.stage)
        w.connect()
        assertEquals(0, w.sent)
        assertEquals("Run the tests", w.box.text)
        // Changed without a word of it: looked at once more as it would go.
        w.gone()
        w.hold()
        w.wake()
        w.box = HeldSend.Box("Something else", emptyList())
        w.connect()
        assertEquals(0, w.sent)
        // Emptied, there's nothing to say.
        w.gone()
        w.hold()
        w.type("")
        assertNull(w.stage)
    }

    @Test fun cancelledLeftOrForgottenItStays() = runTest {
        for (way in listOf("cancelled", "left", "gone from its list", "refused")) {
            val w = World(this)
            w.hold()
            w.wake()
            when (way) {
                "cancelled", "left" -> w.held.drop(key)
                "refused" -> w.state(ConnectionState.Refused("Choose Review there."))
                else -> w.open = false
            }
            if (way == "cancelled") assertTrue("it may still wake", w.studio.waking != null)
            w.connect()
            assertNull(way, w.stage)
            assertEquals(way, 0, w.sent)
            assertEquals(way, "Run the tests again", w.box.text)
        }
    }

    @Test fun onceItDidntAnswerNothingGoesByItself() = runTest {
        val w = World(this)
        w.hold()
        w.wake()
        w.run(91)
        assertEquals(Stage.Failed(), w.stage)
        assertEquals(HeldSend.Words("Studio didn't answer", "Studio may be off or not set to wake, or Trek may be closed there.", "Nothing was sent."), w.words)
        assertTrue("Try again", w.ui.canWakeHeld(w.studio))
        // Tomorrow.
        w.run(86_400)
        w.connect()
        assertNull(w.stage)
        assertEquals(0, w.sent)
        // Refused, it says why at once; Try again wakes it and sends.
        w.gone()
        w.hold()
        w.wake()
        w.wakes.last().completeExceptionally(RequestFailed("not on its network now", "conflict"))
        runCurrent()
        assertEquals(HeldSend.Words("Couldn't wake Studio", "Not on its network now.", "Nothing was sent."), w.words)
        w.wake()
        w.run(10)
        w.connect()
        assertEquals(1, w.sent)
    }

    @Test fun withNoComputerToWakeItItOnlySaysSo() = runTest {
        val w = World(this)
        w.ui = w.ui.copy(hosts = w.ui.hosts.map { it.copy(canWake = emptySet()) })
        w.hold()
        assertEquals(Stage.Asked, w.stage)
        assertFalse(w.ui.canWakeHeld(w.studio))
        w.connect()
        assertNull("it was never woken", w.stage)
        assertEquals(0, w.sent)
        // Not the notice's to say: still looking for the first time, or it refuses this phone.
        w.state(ConnectionState.Searching("Reconnecting to Studio…"))
        assertFalse(w.held.canHold(key))
        w.state(ConnectionState.Unauthorized("Pair again."))
        assertFalse(w.held.canHold(key))
    }

    private companion object {
        const val START = 1_791_020_000_000L
    }
}
