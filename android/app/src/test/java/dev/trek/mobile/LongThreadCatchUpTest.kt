package dev.trek.mobile

import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.ThreadUi
import dev.trek.mobile.net.CertificatePin
import dev.trek.mobile.net.Fingerprint
import dev.trek.mobile.net.Timings
import dev.trek.mobile.net.Transport
import dev.trek.mobile.net.TrekConnection
import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.store.Pairing
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import java.io.File
import java.nio.file.Files
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.StateFlow
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import okhttp3.OkHttpClient
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import okhttp3.tls.HandshakeCertificates
import okhttp3.tls.HeldCertificate
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * A very long thread and a computer whose answers have no bound: the phone gets the thread's newest
 * messages and stays connected.
 */
class LongThreadCatchUpTest {
    private val cert = HeldCertificate.Builder().commonName("Trek").build()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val server = MockWebServer()
    private val connections = AtomicInteger()
    /** The `after_seq` of each `subscribe`. */
    private val asked = CopyOnWriteArrayList<Long?>()

    @After fun tearDown() {
        scope.cancel()
        runCatching { server.shutdown() }
    }

    private fun item(n: Int, seq: Long, call: Int = n) =
        """{"id":"i$n","seq":$seq,"at":null,"kind":"tool","call_id":"call-$call","tool":"command","title":"Run command","detail":"cargo test","status":"done","output":"ok"}"""

    private fun page(items: IntRange, seq: Long, re: String?) =
        """{"type":"transcript","re":"$re","thread_id":"days","reset":true,"seq":$seq,"more":true,"items":[${items.joinToString(",") { item(it, seq) }}]}"""

    /** `answer`: what the computer does with a request (its type, id and `after_seq`). */
    private fun serve(answer: (WebSocket, String, String?, Long?) -> Unit) {
        server.useHttps(HandshakeCertificates.Builder().heldCertificate(cert).build().sslSocketFactory(), false)
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest) = MockResponse().withWebSocketUpgrade(object : WebSocketListener() {
                override fun onMessage(webSocket: WebSocket, text: String) {
                    val o = wireJson.parseToJsonElement(text).jsonObject
                    val id = o["id"]?.jsonPrimitive?.content
                    val type = o["type"]!!.jsonPrimitive.content
                    if (type == "hello") {
                        connections.incrementAndGet()
                        webSocket.send("""{"type":"welcome","re":"$id","protocol":1,"host":{"id":"desk","name":"W-Desk","version":"0"},"features":[]}""")
                    }
                    answer(webSocket, type, id, o["after_seq"]?.jsonPrimitive?.longOrNull)
                }
            })
        }
        server.start()
    }

    private val pin get() = Transport.Tls(CertificatePin.Full(Fingerprint.of(cert.certificate.encoded)))

    private fun until(what: String, test: () -> Boolean) {
        val end = System.currentTimeMillis() + 15_000
        while (!test()) {
            check(System.currentTimeMillis() < end) { "Never $what: $connections connections, asked after $asked" }
            Thread.sleep(20)
        }
    }

    /** The thread, open on a paired phone that has read it. */
    private fun opened(gapTimeoutMs: Long = 20_000): StateFlow<ThreadUi> {
        val store = PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), object : Sealer {
            override fun seal(plain: ByteArray) = plain
            override fun open(sealed: ByteArray) = sealed
        })
        store.save(Pairing("desk", "W-Desk", "127.0.0.1:${server.port}", transport = pin, token = "one"))
        val model = AppModel(store, OkHttpClient(), scope, "test", { "Phone" })
        model.gapTimeoutMs = gapTimeoutMs
        model.start()
        until("connected") { model.ui.value.hosts.any { it.hostId == "desk" && it.connected } }
        model.openThread("desk:days")
        val thread = model.thread("desk:days")
        until("read") { thread.value.store.loaded }
        return thread
    }

    @Test fun aCatchUpThatEndsTheConnectionIsAskedForAsTheLastPageNext() {
        val firstRead = 12_700..12_899
        val end = 12_800..12_999
        serve { socket, type, id, after ->
            if (type != "subscribe") return@serve
            asked.add(after)
            when {
                // The first read; then the connection goes, as any may.
                asked.size == 1 -> { socket.send(page(firstRead, 40_000, id)); socket.close(1001, null) }
                // Everything newer: it never gets through.
                after != null -> socket.close(1001, null)
                else -> socket.send(page(end, 50_000, id))
            }
        }
        val thread = opened()
        until("caught up") {
            assertTrue("what was there stays", thread.value.store.items.size >= 200)
            thread.value.store.items.last().id == "i12999"
        }
        println("$connections connections, asked after $asked")
        assertEquals(listOf(null, 40_000L, null), asked.toList())
        assertEquals("what it had is above it", "i12700", thread.value.store.items.first().id)
        Thread.sleep(1_500)
        assertEquals("and it stays connected", 3, connections.get())
    }

    @Test fun aConnectionThatGoesWhileAMovedCardIsPutRightLeavesItToTheNext() {
        val pages = AtomicInteger()
        // A card far up moved to the end: each item here is one place further up than it was.
        fun moved(items: IntRange) = items.joinToString(",") { item(it, 50_000, call = it + 1) }
        serve { socket, type, id, after ->
            if (type == "subscribe") {
                asked.add(after)
                when (asked.size) {
                    1 -> { socket.send(page(12_700..12_899, 40_000, id)); socket.close(1001, null) }
                    2 -> socket.send("""{"type":"transcript","re":"$id","thread_id":"days","reset":true,"seq":50000,"more":true,"items":[${moved(12_800..12_999)}]}""")
                    else -> socket.send("""{"type":"transcript","re":"$id","thread_id":"days","reset":false,"seq":50000,"items":[]}""")
                }
            } else if (type == "transcript_before") {
                if (pages.incrementAndGet() == 1) socket.close(1001, null)
                else socket.send("""{"type":"transcript_page","re":"$id","thread_id":"days","more":true,"items":[${moved(12_700..12_799)}]}""")
            }
        }
        val thread = opened()
        until("put right") { thread.value.store.let { it.gap == null && it.items.last().id == "i12999" } }
        assertEquals((12_700..12_999).map { "i$it" to "call-${it + 1}" }, thread.value.store.items.map { it.id to it.call_id })
        assertEquals(2, pages.get())
    }

    @Test fun aMissingPageThatGetsNoAnswerIsAskedForOnceMore() {
        val pages = AtomicInteger()
        serve { socket, type, id, _ ->
            if (type == "subscribe") {
                asked.add(null)
                if (asked.size == 1) { socket.send(page(12_500..12_699, 40_000, id)); socket.close(1001, null) }
                else socket.send(page(12_800..12_999, 50_000, id))
            } else if (type == "transcript_before" && pages.incrementAndGet() > 1) {
                // The first is never answered, on a connection that stands.
                socket.send("""{"type":"transcript_page","re":"$id","thread_id":"days","more":true,"items":[${(12_600..12_799).joinToString(",") { item(it, 50_000) }}]}""")
            }
        }
        val thread = opened(gapTimeoutMs = 300)
        until("filled") { thread.value.store.let { it.gap == null && it.items.last().id == "i12999" } }
        assertEquals((12_500..12_999).map { "i$it" }, thread.value.store.items.map { it.id })
        assertEquals("on the same connection", 2, connections.get())
    }

    @Test fun aConnectionThatKeepsEndingRightAfterTheWelcomeIsMadeLessAndLessOften() {
        serve { socket, type, _, _ -> if (type == "hello") socket.close(1001, null) }
        val conn = connection(Timings(redialAfterDropMs = 50, backoffMs = listOf(200, 400, 800, 1_600, 3_200)))
        conn.start()
        Thread.sleep(4_000)
        conn.stop()
        println("$connections connections in 4 s")
        assertTrue("$connections connections in 4 s", connections.get() in 3..7)
    }

    @Test fun aComputerBeingWokenIsDialledAtOnceHoweverShortItsConnectionsWere() {
        serve { socket, type, _, _ -> if (type == "hello") socket.close(1001, null) }
        val conn = connection(Timings(redialAfterDropMs = 50, backoffMs = listOf(30_000)))
        conn.start()
        until("back once") { connections.get() == 2 }
        Thread.sleep(500)
        assertEquals("it waits now", 2, connections.get())
        // What Wake does every few seconds (`Waking`).
        conn.rouse(90_000)
        until("dialled") { connections.get() == 4 }
        Thread.sleep(500)
        assertEquals("and waits again", 4, connections.get())
        conn.stop()
    }

    @Test fun aConnectionThatWorkedIsMadeAgainAtOnce() {
        serve { socket, type, _, _ -> if (type == "hello") scopeClose(socket, 150) }
        val conn = connection(Timings(redialAfterDropMs = 50, backoffMs = listOf(5_000), worksAfterMs = 100))
        conn.start()
        until("back four times") { connections.get() >= 4 }
        conn.stop()
    }

    private fun scopeClose(socket: WebSocket, afterMs: Long) {
        Thread { Thread.sleep(afterMs); socket.close(1001, null) }.start()
    }

    private fun connection(timings: Timings) = TrekConnection(
        base = OkHttpClient(), parent = scope, auth = TrekConnection.Auth.Hello("DEV1", "tok"), transport = pin,
        candidates = { listOf("127.0.0.1:${server.port}") }, appVersion = "test", listener = object : TrekConnection.Listener {}, timings = timings,
    )
}
