package dev.trek.mobile

import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.Asleep
import dev.trek.mobile.model.HostPower
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.asleepWords
import dev.trek.mobile.model.hears
import dev.trek.mobile.model.saysItSleeps
import dev.trek.mobile.net.CertificatePin
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.Fingerprint
import dev.trek.mobile.net.Transport
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.store.Pairing
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.stateWords
import java.io.File
import java.nio.file.Files
import java.util.concurrent.CopyOnWriteArrayList
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.OkHttpClient
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.tls.HandshakeCertificates
import okhttp3.tls.HeldCertificate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A computer that Windows pauses while it sleeps: the phone says so, and what to do. */
class AsleepTest {
    private val looking = ConnectionState.Searching("Looking for Studio PC on this Wi-Fi…")
    private val waiting = ConnectionState.Searching("Nothing answered", waiting = true)
    private val onBattery = HostPower(pauses = true, on_battery = true)

    private fun host(power: HostPower?) =
        HostUi("pc", "Studio PC", ConnectionState.Connected("10.0.0.5:7420"), Transport.Plain, "10.0.0.5:7420").hears(power)

    @Test fun theComputerSaysWhatItsSleepDoes() {
        fun power(json: String) = (ServerMessage.decode(json) as ServerMessage.Snapshot).power
        assertEquals(onBattery, power("""{"type":"snapshot","threads":[],"projects":[],"agents":[],"power":{"pauses":true,"on_battery":true}}"""))
        assertNull(power("""{"type":"snapshot","threads":[],"projects":[],"agents":[]}"""))
        assertEquals(ServerMessage.GoingToSleep(), ServerMessage.decode("""{"type":"going_to_sleep"}"""))
        assertEquals(ServerMessage.GoingToSleep(onBattery), ServerMessage.decode("""{"type":"going_to_sleep","power":{"pauses":true,"on_battery":true}}"""))
    }

    @Test fun oneAsleepOnBatterySaysToPressAKeyOnIt() {
        val asleep = host(onBattery).saysItSleeps(1_798_250_040_000)
        assertNull("still connected", asleep.asleepWords())
        for (state in listOf(looking, waiting)) {
            val words = asleep.copy(state = state).stateWords()
            assertTrue(words, words.startsWith("Went to sleep at "))
            assertTrue(words, words.endsWith("Windows pauses Trek while it sleeps on battery. Press a key on it to go on."))
        }
    }

    @Test fun oneThatWentQuietIsntSaidToBeAsleep() {
        val h = host(onBattery)
        assertEquals("Looking for Studio PC on this Wi-Fi…", h.copy(state = looking).stateWords())
        assertTrue(h.copy(state = waiting).stateWords().startsWith("No answer. If it's asleep, press a key on it"))
    }

    @Test fun pluggedInItSaysNothingOfABattery() {
        val pluggedIn = host(HostPower(pauses = true))
        val words = pluggedIn.saysItSleeps(1_798_250_040_000).copy(state = waiting).stateWords()
        assertTrue(words, words.startsWith("Went to sleep at "))
        assertTrue(words, words.endsWith(". Windows pauses Trek while it sleeps. Press a key on it to go on."))
        assertEquals("No answer. If it's asleep, press a key on it: Windows pauses Trek while it sleeps.", pluggedIn.copy(state = waiting).stateWords())
    }

    @Test fun oneThatSaysNothingOfItsSleepIsAsItWas() {
        assertEquals("Nothing answered", host(null).saysItSleeps(1).copy(state = waiting).stateWords())
    }

    /** The app and a computer over the real connection: asleep, a moment awake in the middle, then awake for good. */
    @Test fun aMomentAwakeInTheMiddleOfASleepIsNotBack() {
        val cert = HeldCertificate.Builder().commonName("Trek").build()
        val sockets = CopyOnWriteArrayList<WebSocket>()
        val server = MockWebServer()
        server.useHttps(HandshakeCertificates.Builder().heldCertificate(cert).build().sslSocketFactory(), false)
        repeat(3) {
            server.enqueue(MockResponse().withWebSocketUpgrade(object : WebSocketListener() {
                override fun onMessage(webSocket: WebSocket, text: String) {
                    val o = wireJson.parseToJsonElement(text).jsonObject
                    val id = o["id"]?.jsonPrimitive?.content
                    when (o["type"]?.jsonPrimitive?.content) {
                        "hello" -> {
                            webSocket.send("""{"type":"welcome","re":"$id","protocol":1,"host":{"id":"pc","name":"Studio PC"},"features":[]}""")
                            sockets.add(webSocket)
                        }
                        "ping" -> webSocket.send("""{"type":"pong","re":"$id"}""")
                    }
                }
            }))
        }
        server.start()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        val store = PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), object : Sealer {
            override fun seal(plain: ByteArray) = plain
            override fun open(sealed: ByteArray) = sealed
        })
        store.save(Pairing("pc", "Studio PC", "127.0.0.1:${server.port}", transport = Transport.Tls(CertificatePin.Full(Fingerprint.of(cert.certificate.encoded))), token = "one"))
        val model = AppModel(store, OkHttpClient(), scope, "test", { "Phone" })
        fun pc() = model.ui.value.hosts.first { it.hostId == "pc" }
        fun until(what: String, test: () -> Boolean) {
            val end = System.currentTimeMillis() + 15_000
            while (!test()) {
                check(System.currentTimeMillis() < end) { "Never $what: ${pc()}" }
                Thread.sleep(20)
            }
        }
        fun connected(times: Int) = until("connected $times times") { sockets.size == times && pc().connected }
        val times = listOf(Asleep.settledMs, Asleep.answersMs)
        try {
            Asleep.answersMs = 200
            model.start()
            connected(1)
            sockets[0].send("""{"type":"going_to_sleep","power":{"pauses":true,"on_battery":true}}""")
            sockets[0].close(1001, null)
            until("asleep") { pc().sleptAt != null }
            assertEquals("kept for the next launch", onBattery, store.all().single().power)
            connected(2)
            // Gone again before it counts as awake.
            sockets[1].close(1001, null)
            Asleep.settledMs = 200
            connected(3)
            assertNotNull("a moment awake isn't back", pc().sleptAt)
            until("awake") { pc().sleptAt == null }
            assertTrue(pc().connected)
        } finally {
            Asleep.settledMs = times[0]
            Asleep.answersMs = times[1]
            scope.cancel()
            server.shutdown()
        }
    }
}
