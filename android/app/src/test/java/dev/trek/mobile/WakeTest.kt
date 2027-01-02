package dev.trek.mobile

import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.Clock
import dev.trek.mobile.model.HostPower
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.LinkState
import dev.trek.mobile.model.UiState
import dev.trek.mobile.model.Waking
import dev.trek.mobile.model.hears
import dev.trek.mobile.model.introduction
import dev.trek.mobile.model.link
import dev.trek.mobile.model.offersWake
import dev.trek.mobile.model.saysItSleeps
import dev.trek.mobile.model.sleeps
import dev.trek.mobile.model.ticket
import dev.trek.mobile.model.ticketOfHash
import dev.trek.mobile.model.wakeRoutes
import dev.trek.mobile.net.CertificatePin
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.Fingerprint
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.net.Transport
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.WakePeer
import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.store.Pairing
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.stateWords
import java.io.File
import java.nio.file.Files
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.OkHttpClient
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import okhttp3.tls.HandshakeCertificates
import okhttp3.tls.HeldCertificate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * Waking a computer that's asleep: who is introduced to whom, when Wake shows, and what's said from
 * the tap until it answers or doesn't.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class WakeTest {
    private val pin = Transport.Tls(CertificatePin.Full("ab".repeat(32)))
    private val waiting = ConnectionState.Searching("Studio isn't answering.", waiting = true)

    private fun pairing(id: String, transport: Transport = pin) = Pairing(
        id, id.replaceFirstChar(Char::uppercase), "192.168.1.20:7420", listOf("100.90.1.2:7420", "10.0.0.9:7420", "studio.local:7420"),
        transport = transport, token = "token-$id",
    )

    /** The phone's computers, with what each was asked, answered when the test says. */
    private inner class World(val test: TestScope, vararg ids: String, plain: String? = null) {
        val pairings = ids.map { pairing(it, if (it == plain) Transport.Plain else pin) }.toMutableList()
        var ui = UiState(hosts = pairings.map { HostUi(it.hostId, it.name, ConnectionState.Stopped, it.transport, it.address) })
        val asked = mutableListOf<Triple<String, ClientMessage, CompletableDeferred<ServerMessage>>>()
        val dials = mutableListOf<String>()
        val failures = mutableListOf<String>()
        /** Those left alone. */
        val rests = mutableListOf<String>()
        /** How long this phone slept itself: its clock goes on, its timers don't. */
        var away = 0L
        val waking = Waking(
            test.backgroundScope, { ui.hosts },
            { id, change -> ui = ui.copy(hosts = ui.hosts.map { if (it.hostId == id) change(it) else it }) },
            { pairings.toList() },
            { id, message, _ -> CompletableDeferred<ServerMessage>().also { asked.add(Triple(id, message, it)) }.await() },
            { id, _ -> dials.add(id) },
            { rests.add(it); state(it, waiting) },
            notWoken = { id, _ -> failures.add(id) },
            now = { START + test.testScheduler.currentTime + away },
        )

        fun host(id: String) = ui.hosts.first { it.hostId == id }
        fun words(id: String) = host(id).stateWords()
        fun offers(id: String) = ui.offersWake(host(id))

        fun set(id: String, change: (HostUi) -> HostUi) {
            ui = ui.copy(hosts = ui.hosts.map { if (it.hostId == id) change(it) else it })
        }
        fun state(id: String, state: ConnectionState) {
            val was = host(id).state
            ui = ui.copy(hosts = ui.hosts.map { if (it.hostId == id) it.copy(state = state) else it })
            waking.moved(id, was, state)
        }
        fun connect(id: String, wakes: Boolean = true) {
            ui = ui.copy(hosts = ui.hosts.map { if (it.hostId == id) it.copy(features = if (wakes) listOf("wake") else emptyList()) else it })
            state(id, ConnectionState.Connected("192.168.1.20:7420"))
        }
        fun forget(id: String) {
            pairings.removeAll { it.hostId == id }
            ui = ui.copy(hosts = ui.hosts.filter { it.hostId != id })
            waking.introduceSoon()
        }

        fun introductions(id: String) = asked.filter { it.first == id && it.second is ClientMessage.WakePeers }.map { (it.second as ClientMessage.WakePeers).peers }
        fun says(id: String, vararg can: String) {
            asked.last { it.first == id && it.second is ClientMessage.WakePeers }.third.complete(ServerMessage.WakePeers(null, can.toList()))
            test.runCurrent()
        }
        private fun answer(id: String) = asked.last { it.first == id && it.second is ClientMessage.Wake }.third
        fun acks(id: String) { answer(id).complete(ServerMessage.Ack(null, null, null, wireJson.parseToJsonElement("{}").jsonObject)); test.runCurrent() }
        fun refuses(id: String, text: String, code: String = "conflict") { answer(id).completeExceptionally(RequestFailed(text, code)); test.runCurrent() }
        fun run(seconds: Double) = test.advanceTimeBy((seconds * 1000).toLong())
    }

    /** Studio can't be reached, and Laptop, connected, can wake it. */
    private fun TestScope.asleep(vararg more: String) = World(this, "studio", "laptop", *more).apply {
        state("studio", waiting)
        connect("laptop")
        more.forEach { connect(it) }
        run(1.5)
        says("laptop", "studio")
        more.forEach { says(it, "studio") }
    }

    /** As `asleep`, by Studio's own word: it's left alone. */
    private fun TestScope.sleeping() = asleep().apply {
        connect("studio")
        run(1.5)
        says("laptop", "studio")
        sleeps("studio")
    }

    private fun World.sleeps(id: String) {
        waking.heard(id, ServerMessage.GoingToSleep())
        run(2.5)
    }

    private val World.uses get() = asked.count { it.second == ClientMessage.InUse }

    // The wire

    @Test fun theTicketIsTheOneTheComputerWorksOut() {
        assertEquals("b2a1207a7e699dc2a1a8720b52792cdf6035d4b31997be6dd3b67df36e45c7fc", WakePeer.ticketOfHash("0".repeat(64)))
        // From the token: its hash first, as the computer keeps it.
        assertEquals(WakePeer.ticketOfHash(Fingerprint.of("token".encodeToByteArray())), WakePeer.ticket("token"))
    }

    @Test fun theMessagesReadAndWriteAsTheProtocolHasThem() {
        val peer = WakePeer("studio-id", "Studio", "ab", listOf("192.168.1.20:7420"), "cd")
        fun same(expected: String, m: ClientMessage, id: String) = assertEquals(wireJson.parseToJsonElement(expected), wireJson.parseToJsonElement(m.encode(id)))
        same(
            """{"type":"wake_peers","id":"1","peers":[{"id":"studio-id","name":"Studio","fingerprint":"ab","routes":["192.168.1.20:7420"],"ticket":"cd"}]}""",
            ClientMessage.WakePeers(listOf(peer)), "1",
        )
        same("""{"type":"wake","id":"3","host_id":"studio-id"}""", ClientMessage.Wake("studio-id"), "3")
        same("{\"type\":\"in_use\",\"id\":\"4\"}", ClientMessage.InUse, "4")
        assertTrue("\"asleep\":true" in ClientMessage.WakePeers(listOf(peer.copy(asleep = true))).encode("5"))
        assertFalse("the ticket is never logged", "cd" in ClientMessage.WakePeers(listOf(peer)).toString())
        assertEquals(ServerMessage.WakePeers("1", listOf("studio-id")), ServerMessage.decode("""{"type":"wake_peers","re":"1","can":["studio-id"]}"""))
        assertEquals(ServerMessage.GoingToSleep(), ServerMessage.decode("""{"type":"going_to_sleep"}"""))
        assertEquals(ServerMessage.Awake, ServerMessage.decode("""{"type":"awake"}"""))
        assertTrue(ServerMessage.decode("""{"type":"wake_info","re":"2","can":"plugged_in"}""") is ServerMessage.Unknown)
    }

    @Test fun onlyAddressesAnotherComputerCanDialAreGivenTheLocalOnesFirst() {
        val many = listOf("100.90.1.2:7420", "studio.local:7420", "[fe80::1]:7420", "300.1.1.1:7420", "192.168.1.20:7420", "192.168.1.20:7420") +
            (1..12).map { "10.0.0.$it:7420" }
        assertEquals(listOf("192.168.1.20:7420") + (1..7).map { "10.0.0.$it:7420" }, wakeRoutes(many))
        assertEquals(listOf("10.0.0.1:7420", "100.90.1.2:7420"), wakeRoutes(listOf("100.90.1.2:7420", "10.0.0.1:7420")))
    }

    // Introducing

    @Test fun aComputerHearsOfTheOthersOnceItConnects() = runTest {
        val w = World(this, "studio", "laptop", "plain", "old", plain = "plain")
        w.connect("laptop")
        w.connect("old", wakes = false)
        w.run(0.9)
        assertTrue("a moment later, not at once", w.asked.isEmpty())
        w.run(0.6)
        val peers = w.introductions("laptop").single()
        // Not itself, nor one paired without encryption: it has no certificate to know it by.
        assertEquals(listOf("studio", "old"), peers.map { it.id })
        assertEquals(
            WakePeer("studio", "Studio", "ab".repeat(32), listOf("192.168.1.20:7420", "10.0.0.9:7420", "100.90.1.2:7420"), WakePeer.ticket("token-studio")),
            peers[0],
        )
        assertNull(pairing("plain", Transport.Plain).introduction())
        // One that doesn't serve it, isn't connected, or that anyone could overhear, is sent none.
        w.connect("plain")
        w.run(1.5)
        assertEquals(setOf("laptop"), w.asked.map { it.first }.toSet())
        assertEquals("again, as another connected", 2, w.introductions("laptop").size)
    }

    @Test fun itHearsAgainWhenAnotherConnectsOrIsForgotten() = runTest {
        val w = asleep("desk")
        w.says("desk", "studio")
        assertEquals(setOf("studio"), w.host("laptop").canWake)
        val before = w.asked.first { it.first == "laptop" }
        w.connect("studio")
        w.run(1.5)
        val second = w.asked.last { it.first == "laptop" }.third
        assertEquals(2, w.introductions("laptop").size)
        assertEquals(1, w.introductions("studio").size)
        w.forget("desk")
        w.run(1.5)
        assertEquals(listOf("studio"), w.introductions("laptop").last().map { it.id })
        // An answer to the one before no longer counts.
        assertTrue(before.third.isCompleted)
        second.complete(ServerMessage.WakePeers(null, emptyList()))
        runCurrent()
        assertEquals(setOf("studio"), w.host("laptop").canWake)
        w.says("laptop", "studio")
        // What it said goes with its connection.
        w.state("laptop", ConnectionState.Searching("Reconnecting to Laptop…"))
        assertEquals(emptySet<String>(), w.host("laptop").canWake)
    }

    @Test fun theLastOneLeftHearsThatTheOthersAreForgotten() = runTest {
        val w = asleep()
        w.forget("studio")
        w.run(1.5)
        assertEquals(2, w.introductions("laptop").size)
        assertEquals("it may not wake it for this phone any more", emptyList<WakePeer>(), w.introductions("laptop").last())
        w.says("laptop")
        assertEquals(emptySet<String>(), w.host("laptop").canWake)
    }

    // When Wake shows

    @Test fun wakeShowsOnlyWhereItCanBeDone() = runTest {
        val w = asleep()
        assertTrue(w.offers("studio"))
        assertEquals("never said to be asleep", "Studio isn't answering.", w.words("studio"))
        assertFalse("it's connected", w.offers("laptop"))
        // Still looking, refused, not let in, or not the computer it was: no.
        for (state in listOf(
            ConnectionState.Searching("Looking for Studio…"), ConnectionState.Refused("Choose Review there."), ConnectionState.Unauthorized("Pair again."),
            ConnectionState.IdentityChanged("a", "b"), ConnectionState.Stopped, ConnectionState.Connected("10.0.0.9:7420"),
        )) {
            w.state("studio", state)
            assertFalse("$state", w.offers("studio"))
        }
        w.state("studio", waiting)
        assertTrue(w.offers("studio"))
        // The one that can isn't there any more.
        w.state("laptop", ConnectionState.Searching("Reconnecting to Laptop…"))
        assertFalse(w.offers("studio"))
        w.connect("laptop")
        assertFalse("not till it says so again", w.offers("studio"))
        w.run(1.5)
        w.says("laptop")
        assertFalse("it can't now", w.offers("studio"))
    }

    // Waking

    @Test fun itIsLookedForUntilItAnswers() = runTest {
        val w = asleep()
        w.waking.wake("studio")
        runCurrent()
        assertEquals(listOf("laptop"), w.asked.filter { it.second == ClientMessage.Wake("studio") }.map { it.first })
        assertEquals("Waking Studio…", w.words("studio"))
        assertEquals(LinkState.CONNECTING, w.host("studio").link)
        assertFalse("no second Wake meanwhile", w.offers("studio"))
        assertEquals("dialled at once", listOf("studio"), w.dials)
        w.acks("laptop")
        w.run(8.5)
        assertEquals(2, w.dials.size)
        // The search itself looks and gives up in between: it's still being woken.
        w.state("studio", ConnectionState.Searching("Looking for Studio…"))
        w.state("studio", waiting)
        assertEquals("Waking Studio…", w.words("studio"))
        assertFalse(w.host("studio").unreachable)
        w.connect("studio")
        runCurrent()
        assertEquals("it stays up for whoever woke it", listOf("studio"), w.asked.filter { it.second == ClientMessage.InUse }.map { it.first })
        assertNull(w.host("studio").waking)
        w.run(120.0)
        assertEquals("nothing more once it's there", 2, w.dials.size)
        assertNull(w.host("studio").wakeFailed)
    }

    @Test fun afterNinetySecondsItSaysItDidntAnswer() = runTest {
        val w = asleep()
        w.waking.wake("studio")
        runCurrent()
        w.acks("laptop")
        w.run(89.0)
        assertEquals("Waking Studio…", w.words("studio"))
        assertEquals("at once, then every 8 s", 12, w.dials.size)
        w.run(2.0)
        val words = "Studio didn't answer in 90 seconds. It may be off, not set to wake, or Trek may be closed there."
        assertEquals(words, w.words("studio"))
        w.run(30.0)
        // The search goes on underneath, without taking the words or the buttons.
        w.state("studio", ConnectionState.Searching("Looking for Studio…"))
        assertEquals(12, w.dials.size)
        assertEquals(words, w.words("studio"))
        assertEquals(LinkState.OFFLINE, w.host("studio").link)
        assertTrue(w.offers("studio"))
        // Try now goes back to the usual words.
        w.waking.tryingAgain("studio")
        assertEquals("Looking for Studio…", w.words("studio"))
        // The first tap's 90 seconds don't end a second one's.
        w.state("studio", waiting)
        w.waking.wake("studio")
        w.run(5.0)
        assertEquals("Waking Studio…", w.words("studio"))
    }

    @Test fun itSaysAtOnceWhenEveryComputerRefuses() = runTest {
        val w = asleep("desk")
        w.waking.wake("studio")
        runCurrent()
        w.refuses("desk", "not on its network now")
        assertEquals("the other may still do it", "Waking Studio…", w.words("studio"))
        w.refuses("laptop", "Something else.", "host_error")
        assertEquals("Couldn't wake Studio: not on its network now.", w.words("studio"))
        assertTrue(w.offers("studio"))
        val dials = w.dials.size
        w.run(100.0)
        assertEquals(dials, w.dials.size)
        assertEquals("Couldn't wake Studio: not on its network now.", w.words("studio"))
    }

    @Test fun aComputerThatNeverAnswersIsNotOneThatRefused() = runTest {
        val w = asleep()
        w.waking.wake("studio")
        runCurrent()
        // Its connection went before it answered: the packet may have left.
        w.refuses("laptop", "Lost the connection.", RequestFailed.UNSURE)
        assertEquals("Waking Studio…", w.words("studio"))
        w.run(91.0)
        assertTrue(w.words("studio").contains("90 seconds"))
    }

    // Going to sleep

    @Test fun itSaysWhenItWentToSleepUntilItsHeardFrom() = runTest {
        val w = asleep()
        w.connect("studio")
        val at = Clock.at(START + testScheduler.currentTime)
        w.waking.heard("studio", ServerMessage.GoingToSleep())
        // On its way out it may still answer a ping.
        w.run(1.0)
        w.waking.heard("studio", ServerMessage.Pong(null))
        assertNull("it's still there", w.host("studio").sleptAt)
        assertTrue(w.rests.isEmpty())
        w.run(1.5)
        w.says("laptop", "studio")
        assertEquals("it's left alone", listOf("studio"), w.rests)
        assertEquals("Went to sleep $at", w.words("studio"))
        assertTrue(w.offers("studio"))
        // Looked for now and then, it's no less asleep.
        w.state("studio", ConnectionState.Searching("Looking for Studio…"))
        assertEquals("Went to sleep $at", w.words("studio"))
        assertTrue(w.host("studio").unreachable && w.offers("studio"))
        w.state("studio", waiting)
        assertEquals("Went to sleep $at", w.words("studio"))
        assertEquals(1, w.rests.size)
        assertTrue(w.dials.isEmpty())
        // Whoever is asked to wake it is told, and doesn't dial it meanwhile.
        w.connect("laptop")
        w.run(1.5)
        assertTrue(w.introductions("laptop").last().single { it.id == "studio" }.asleep)
        w.connect("studio")
        w.run(1.5)
        assertFalse(w.introductions("laptop").last().single { it.id == "studio" }.asleep)
        assertTrue("connecting by itself isn't use", w.asked.none { it.second == ClientMessage.InUse })
        assertNull(w.host("studio").sleptAt)
        // The next time it goes without a word: the usual ones.
        w.state("studio", waiting)
        assertEquals("Studio isn't answering.", w.words("studio"))
    }

    @Test fun oneThatTakesItBackIsntLeftAlone() = runTest {
        val w = asleep()
        w.connect("studio")
        w.waking.heard("studio", ServerMessage.GoingToSleep())
        w.run(1.0)
        w.waking.heard("studio", ServerMessage.Awake)
        w.run(5.0)
        assertTrue(w.rests.isEmpty() && w.host("studio").connected)
        w.state("studio", waiting)
        assertNull(w.host("studio").sleptAt)
    }

    /** Nor does one that pauses, which no connection wakes, or an older one, which never says it's awake. */
    @Test fun oneThatCantSayItsAwakeIsntLeftAlone() = runTest {
        for (pauses in listOf(true, false)) {
            val w = asleep()
            w.connect("studio", wakes = pauses)
            if (pauses) w.set("studio") { it.hears(HostPower(pauses = true, on_battery = true)).saysItSleeps(START) }
            w.sleeps("studio")
            w.state("studio", ConnectionState.Searching("Reconnecting to Studio…"))
            assertTrue(w.rests.isEmpty())
            assertTrue(w.host("studio").sleptAt != null)
            assertFalse("it's looked for as ever", w.host("studio").unreachable)
            w.waking.ask("studio")
            assertTrue(w.dials.isEmpty())
        }
    }

    /** Its connection may go before it's left alone: then it's being looked for again. */
    @Test fun oneThatWentFirstIsLeftAloneToo() = runTest {
        val w = asleep()
        w.connect("studio")
        w.waking.heard("studio", ServerMessage.GoingToSleep())
        w.run(1.0)
        w.state("studio", ConnectionState.Searching("Reconnecting to Studio…"))
        w.run(1.5)
        assertEquals(listOf("studio"), w.rests)
        assertTrue(w.dials.isEmpty())
        // Asked for meanwhile, it's looked for, which ends by itself only in one that was left alone.
        w.connect("studio")
        w.waking.heard("studio", ServerMessage.GoingToSleep())
        w.run(1.0)
        w.state("studio", ConnectionState.Searching("Reconnecting to Studio…"))
        w.waking.ask("studio", trying = true)
        assertEquals(1, w.rests.size)
        assertEquals(1, w.dials.size)
        w.run(1.5)
        assertEquals(2, w.rests.size)
        assertEquals(2, w.dials.size)
    }

    /**
     * The phone slept in between, and its timers with it: once its connection proves gone, the
     * computer is looked for a last time and left alone.
     */
    @Test fun heardJustBeforeThisPhoneSleptItIsLeftAloneToo() = runTest {
        val w = asleep()
        w.connect("studio")
        w.waking.heard("studio", ServerMessage.GoingToSleep())
        w.away = 600_000
        w.run(3.0)
        assertTrue("it may be there still", w.rests.isEmpty())
        w.state("studio", ConnectionState.Searching("Reconnecting to Studio…"))
        w.run(1.0)
        assertEquals(1, w.rests.size)
        assertEquals(1, w.dials.size)
        assertTrue(w.words("studio").startsWith("Went to sleep"))
        // Or its connection ends first.
        w.connect("studio")
        w.waking.heard("studio", ServerMessage.GoingToSleep())
        w.away += 600_000
        w.state("studio", ConnectionState.Searching("Reconnecting to Studio…"))
        w.run(5.0)
        assertEquals("once", 2, w.rests.size)
        assertEquals(2, w.dials.size)
    }

    /** Opening a thread of it is asking for it; it's told that it's in use, so it stays up. */
    @Test fun openingAThreadLooksForIt() = runTest {
        val w = sleeping()
        w.waking.ask("studio")
        assertEquals(listOf("studio"), w.dials)
        w.connect("studio")
        runCurrent()
        assertEquals(1, w.uses)
        // Back by itself much later, nobody here is using it.
        w.sleeps("studio")
        w.waking.ask("studio")
        w.run(40.0)
        w.connect("studio")
        runCurrent()
        assertEquals(1, w.uses)
    }

    @Test fun tryNowIsSeenToTry() = runTest {
        val w = sleeping()
        w.waking.ask("studio", trying = true)
        w.state("studio", ConnectionState.Searching("Looking for Studio…"))
        assertEquals(LinkState.CONNECTING, w.host("studio").link)
        w.state("studio", waiting)
        assertEquals(LinkState.OFFLINE, w.host("studio").link)
        assertTrue(w.words("studio").startsWith("Went to sleep"))
        w.state("studio", ConnectionState.Searching("Looking for Studio…"))
        assertEquals("the next look is its own", LinkState.OFFLINE, w.host("studio").link)
    }

    /** The packet wakes it, not a dial, which may do it halfway. */
    @Test fun wokenItIsDialledOnceThePacketIsOnItsWay() = runTest {
        val w = sleeping()
        w.waking.wake("studio")
        w.run(5.0)
        assertTrue(w.dials.isEmpty())
        assertEquals("Waking Studio…", w.words("studio"))
        w.refuses("laptop", "not on its network now")
        w.run(30.0)
        assertTrue(w.dials.isEmpty())
        assertTrue(w.words("studio").startsWith("Couldn't wake Studio"))
        w.waking.wake("studio")
        runCurrent()
        w.acks("laptop")
        assertEquals(1, w.dials.size)
        w.run(8.5)
        assertEquals(2, w.dials.size)
        w.connect("studio")
        runCurrent()
        assertEquals(1, w.uses)
        // One whose word is lost may have sent it.
        w.sleeps("studio")
        w.waking.wake("studio")
        runCurrent()
        w.refuses("laptop", "Lost the connection.", RequestFailed.UNSURE)
        assertEquals(3, w.dials.size)
    }

    /** Laptop came to its network since, and its connection here never dropped. */
    @Test fun oneThatNobodyCanWakeIsIntroducedAgainFromTheFront() = runTest {
        val w = asleep()
        w.set("laptop") { it.copy(canWake = emptySet()) }
        w.waking.introduceAgain()
        w.run(1.5)
        assertEquals("not every time", 1, w.introductions("laptop").size)
        w.run(300.0)
        w.waking.introduceAgain()
        w.run(1.5)
        assertEquals(2, w.introductions("laptop").size)
        w.says("laptop", "studio")
        assertTrue(w.offers("studio"))
        w.run(300.0)
        w.waking.introduceAgain()
        w.run(1.5)
        assertEquals("somebody can", 2, w.introductions("laptop").size)
    }

    /** Its connection is up, and what's said of that comes a moment later: a refusal in between is too late. */
    @Test fun aRefusalAsItConnectsTakesNothingBack() = runTest {
        val w = sleeping()
        w.state("studio", waiting)
        w.waking.wake("studio")
        runCurrent()
        w.set("studio") { it.copy(state = ConnectionState.Connected("192.168.1.20:7420")) }
        w.refuses("laptop", "not on its network now")
        assertNull(w.host("studio").wakeFailed)
        assertTrue(w.failures.isEmpty())
        w.waking.moved("studio", waiting, w.host("studio").state)
        runCurrent()
        assertEquals("it stays up for whoever woke it", 1, w.uses)
    }

    @Test fun aSleepThatWasCalledOffIsNotSaid() = runTest {
        val w = asleep()
        w.connect("studio", wakes = false)
        w.waking.heard("studio", ServerMessage.GoingToSleep())
        w.run(60.0)
        w.waking.heard("studio", ServerMessage.Pong(null))
        w.state("studio", waiting)
        assertEquals("Studio isn't answering.", w.words("studio"))
    }

    /** Windows pauses Trek there until somebody is at it: whoever says it could wake it, Wake isn't offered. */
    @Test fun oneThatPausesIsNeverOfferedWake() = runTest {
        val w = asleep()
        assertTrue(w.offers("studio"))
        w.set("studio") { it.hears(HostPower(pauses = true, on_battery = true)) }
        assertFalse(w.offers("studio"))
        w.waking.wake("studio")
        runCurrent()
        assertTrue(w.asked.none { it.second is ClientMessage.Wake })
        // Its own word for when it slept stays through a moment awake.
        w.connect("studio")
        w.set("studio") { it.saysItSleeps(START) }
        w.state("studio", waiting)
        w.connect("studio")
        w.state("studio", waiting)
        assertEquals(START, w.host("studio").sleptAt)
        assertTrue(w.words("studio").endsWith("Press a key on it to go on."))
    }

    /** Its connection may look up for a while after Windows paused it: it would send nothing. */
    @Test fun oneThatIsPausedWakesNobody() = runTest {
        val w = asleep()
        w.set("laptop") { it.hears(HostPower(pauses = true, on_battery = true)) }
        assertTrue(w.offers("studio"))
        w.set("laptop") { it.saysItSleeps(START) }
        assertFalse(w.offers("studio"))
        w.set("laptop") { it.copy(sleptAt = null) }
        assertTrue(w.offers("studio"))
    }

    // Over a real connection

    /**
     * The app with two computers paired, one of them answering: it's introduced to the other over the
     * encrypted link, a message it doesn't know changes nothing, and its own sleep is told.
     */
    @Test fun theAppIntroducesItsComputersAndSkipsWhatItDoesntKnow() {
        val cert = HeldCertificate.Builder().commonName("Trek").build()
        val heard = CopyOnWriteArrayList<String>()
        val sockets = CopyOnWriteArrayList<WebSocket>()
        val server = MockWebServer()
        server.useHttps(HandshakeCertificates.Builder().heldCertificate(cert).build().sslSocketFactory(), false)
        server.enqueue(MockResponse().withWebSocketUpgrade(object : WebSocketListener() {
            override fun onMessage(webSocket: WebSocket, text: String) {
                heard.add(text)
                val o = wireJson.parseToJsonElement(text).jsonObject
                val id = o["id"]?.jsonPrimitive?.content
                when (o["type"]?.jsonPrimitive?.content) {
                    "hello" -> {
                        sockets.add(webSocket)
                        webSocket.send("""{"type":"welcome","re":"$id","protocol":1,"host":{"id":"laptop","name":"Laptop"},"features":["wake","from_the_future"]}""")
                    }
                    "wake_peers" -> {
                        webSocket.send("""{"type":"from_the_future","of":["a"]}""")
                        webSocket.send("""{"type":"wake_peers","re":"$id","can":["studio"]}""")
                    }
                    "wake" -> webSocket.send("""{"type":"error","re":"$id","code":"conflict","message":"Not on its network now."}""")
                }
            }
        }))
        server.start()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        val store = PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), object : Sealer {
            override fun seal(plain: ByteArray) = plain
            override fun open(sealed: ByteArray) = sealed
        })
        store.save(Pairing("laptop", "Laptop", "127.0.0.1:${server.port}", transport = Transport.Tls(CertificatePin.Full(Fingerprint.of(cert.certificate.encoded))), token = "one"))
        // Nothing listens there.
        store.save(Pairing("studio", "Studio", "127.0.0.1:1", transport = pin, token = "two"))
        val model = AppModel(store, OkHttpClient(), scope, "test", { "Phone" })
        fun host(id: String) = model.ui.value.hosts.first { it.hostId == id }
        fun until(what: String, test: () -> Boolean) {
            val end = System.currentTimeMillis() + 15_000
            while (!test()) {
                check(System.currentTimeMillis() < end) { "Never $what: ${model.ui.value.hosts}" }
                Thread.sleep(20)
            }
        }
        try {
            model.start()
            until("offered") { model.ui.value.run { offersWake(hosts.first { it.hostId == "studio" }) } }
            assertTrue(host("laptop").connected)
            assertEquals("the unknown message didn't cost the connection", 1, sockets.size)
            assertTrue(heard.single { "wake_peers" in it }.contains(WakePeer.ticket("two")))
            model.wake("studio")
            until("refused") { host("studio").stateWords() == "Couldn't wake Studio: Not on its network now." }
            sockets[0].send("""{"type":"going_to_sleep"}""")
            sockets[0].close(1001, "Sleeping")
            until("slept") { host("laptop").stateWords().startsWith("Went to sleep at ") }
        } finally {
            scope.cancel()
            server.shutdown()
        }
    }

    /** A computer that answers over an encrypted link, can wake `other`, and counts how often it was dialled. */
    private class Machine(val id: String, other: String) {
        private val cert = HeldCertificate.Builder().commonName("Trek").build()
        private val server = MockWebServer()
        @Volatile var up = true
        val dials = AtomicInteger()
        val sockets = CopyOnWriteArrayList<WebSocket>()
        /** The id of each `wake` it was sent. */
        val wakes = CopyOnWriteArrayList<String>()
        val name = id.replaceFirstChar(Char::uppercase)
        val pairing get() = Pairing(id, name, "127.0.0.1:${server.port}", transport = Transport.Tls(CertificatePin.Full(Fingerprint.of(cert.certificate.encoded))), token = "token-$id")

        init {
            server.useHttps(HandshakeCertificates.Builder().heldCertificate(cert).build().sslSocketFactory(), false)
            server.dispatcher = object : Dispatcher() {
                override fun dispatch(request: RecordedRequest): MockResponse {
                    dials.incrementAndGet()
                    if (!up) return MockResponse().setResponseCode(503)
                    return MockResponse().withWebSocketUpgrade(object : WebSocketListener() {
                        override fun onMessage(webSocket: WebSocket, text: String) {
                            val o = wireJson.parseToJsonElement(text).jsonObject
                            val re = o["id"]?.jsonPrimitive?.content.orEmpty()
                            when (o["type"]?.jsonPrimitive?.content) {
                                "hello" -> {
                                    sockets.add(webSocket)
                                    webSocket.send("""{"type":"welcome","re":"$re","protocol":1,"host":{"id":"$id","name":"$name"},"features":["wake"]}""")
                                }
                                "wake_peers" -> webSocket.send("""{"type":"wake_peers","re":"$re","can":["$other"]}""")
                                "wake" -> wakes.add(re)
                            }
                        }
                    })
                }
            }
            server.start()
        }

        fun stop() = server.shutdown()
    }

    /** The app with Studio, which sleeps and is still listened to, and Laptop, which can wake it. */
    private fun sleepingOverALink(test: (model: AppModel, studio: Machine, laptop: Machine, until: (String, () -> Boolean) -> Unit) -> Unit) {
        val studio = Machine("studio", "laptop")
        val laptop = Machine("laptop", "studio")
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        val store = PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), object : Sealer {
            override fun seal(plain: ByteArray) = plain
            override fun open(sealed: ByteArray) = sealed
        })
        store.save(studio.pairing)
        store.save(laptop.pairing)
        val model = AppModel(store, OkHttpClient(), scope, "test", { "Phone" })
        fun host(id: String) = model.ui.value.hosts.first { it.hostId == id }
        fun until(what: String, test: () -> Boolean) {
            val end = System.currentTimeMillis() + 15_000
            while (!test()) {
                check(System.currentTimeMillis() < end) { "Never $what: ${model.ui.value.hosts}" }
                Thread.sleep(20)
            }
        }
        try {
            model.start()
            until("introduced") { host("studio").connected && "studio" in host("laptop").canWake }
            studio.sockets[0].send("""{"type":"going_to_sleep"}""")
            until("left alone") { host("studio").sleeps }
            test(model, studio, laptop, ::until)
        } finally {
            scope.cancel()
            studio.stop()
            laptop.stop()
        }
    }

    /** It says so on the connection it had. Gone again before it's reached, it isn't said to sleep. */
    @Test fun oneThatSaysItsAwakeIsntSaidToSleep() = sleepingOverALink { model, studio, _, until ->
        fun host() = model.ui.value.hosts.first { it.hostId == "studio" }
        assertTrue(host().stateWords().startsWith("Went to sleep"))
        studio.up = false
        studio.sockets[0].send("""{"type":"awake"}""")
        until("looked for") { studio.dials.get() > 1 }
        assertNull(host().sleptAt)
        until("given up on") { host().unreachable }
        assertFalse(host().stateWords(), host().stateWords().startsWith("Went to sleep"))
    }

    /** Nothing that looks for it by itself comes before the packet: here the end of the connection it had. */
    @Test fun nothingDialsItBeforeThePacketIsOnItsWay() {
        for (reply in listOf("""{"type":"ack","re":"ID"}""", """{"type":"error","re":"ID","code":"conflict","message":"not on its network now"}""")) {
            sleepingOverALink { model, studio, laptop, until ->
                model.wake("studio")
                until("asked") { laptop.wakes.isNotEmpty() }
                studio.sockets[0].close(1001, null)
                Thread.sleep(500)
                // As the app does when it comes to the front.
                model.wake()
                Thread.sleep(500)
                assertEquals("its connection ended", 1, studio.dials.get())
                // Then it's dialled. Refused, it still gets the look it missed: it may be up.
                laptop.sockets[0].send(reply.replace("ID", laptop.wakes[0]))
                until("back") { model.ui.value.hosts.first { it.hostId == "studio" }.connected }
                assertEquals(2, studio.dials.get())
            }
        }
    }

    private companion object {
        const val START = 1_791_020_000_000L
    }
}
