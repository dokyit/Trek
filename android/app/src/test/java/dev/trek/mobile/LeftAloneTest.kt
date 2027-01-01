package dev.trek.mobile

import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.Timings
import dev.trek.mobile.net.Transport
import dev.trek.mobile.net.TrekConnection
import dev.trek.mobile.proto.wireJson
import java.util.concurrent.CopyOnWriteArrayList
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.OkHttpClient
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * A computer that said it's going to sleep isn't dialled: on some networks that alone wakes it
 * halfway, and then it can't be woken for good. As the computer app does (crates/trek-remote/src/client.rs).
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class LeftAloneTest {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val server = MockWebServer()
    private val welcome = """{"type":"welcome","re":"hello","protocol":1,"host":{"id":"studio","name":"Studio"},"features":["wake"]}"""
    private val refusal = """{"type":"error","re":"hello","code":"host_error","message":"Choose Review there."}"""
    @Volatile private var up = true
    /** What it answers `hello` with; null when it never does. */
    @Volatile private var says: String? = welcome
    /** When it was dialled. */
    private val dials = CopyOnWriteArrayList<Long>()
    private val sockets = CopyOnWriteArrayList<WebSocket>()
    private val heard = CopyOnWriteArrayList<String>()
    private lateinit var conn: TrekConnection

    @Before fun start() {
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                dials.add(System.currentTimeMillis())
                if (!up) return MockResponse().setResponseCode(503)
                return MockResponse().withWebSocketUpgrade(object : WebSocketListener() {
                    override fun onOpen(webSocket: WebSocket, response: Response) { sockets.add(webSocket) }
                    override fun onMessage(webSocket: WebSocket, text: String) {
                        heard.add(text)
                        if (wireJson.parseToJsonElement(text).jsonObject["type"]?.jsonPrimitive?.content != "hello") return
                        says?.let(webSocket::send)
                        if (says == refusal) webSocket.close(1000, null)
                    }
                })
            }
        }
        server.start()
        conn = TrekConnection(
            base = OkHttpClient(), parent = scope, auth = TrekConnection.Auth.Hello("DEV1", "tok"), transport = Transport.Plain,
            candidates = { listOf("127.0.0.1:${server.port}") }, appVersion = "test", listener = object : TrekConnection.Listener {},
            timings = Timings(redialAfterDropMs = 50, backoffMs = listOf(100), authTimeoutMs = 600, pingEveryMs = 100, lookMs = LOOK, lookAgainMs = AGAIN),
        )
        conn.start()
        until("connected") { conn.isConnected }
    }

    @After fun stop() {
        scope.cancel()
        server.shutdown()
    }

    private fun until(what: String, test: () -> Boolean) {
        val end = System.currentTimeMillis() + 15_000
        while (!test()) {
            check(System.currentTimeMillis() < end) { "Never $what: ${conn.state}, ${dials.size} dials" }
            Thread.sleep(10)
        }
    }

    private val resting get() = (conn.state as? ConnectionState.Searching)?.waiting == true

    /** It's dialled no more from some time on. */
    private fun assertLeftAlone(dialled: Int) {
        Thread.sleep(600)
        assertEquals(dialled, dials.size)
        assertTrue("${conn.state}", resting)
    }

    /** It rests, its connection is gone, and the one look that brings is over. */
    private fun restsUnconnected() {
        up = false
        conn.rest()
        until("at rest") { resting }
        sockets.last().close(1001, null)
        until("looked for") { dials.size > 1 }
        Thread.sleep(LOOK + 300)
        assertLeftAlone(dials.size)
    }

    @Test fun itIsntDialledWhateverThePhoneDoes() {
        conn.rest()
        until("at rest") { resting }
        val sent = heard.size
        for (i in 1..20) {
            // What it says in a half-wake isn't its word that it's awake.
            sockets[0].send("""{"type":"pong"}""")
            sockets[0].send("""{"type":"going_to_sleep"}""")
            conn.wake()
            Thread.sleep(50)
        }
        assertLeftAlone(1)
        assertEquals("nothing is sent there either", sent, heard.size)
        sockets[0].send("""{"type":"awake"}""")
        until("back") { conn.isConnected }
        assertEquals(2, dials.size)
    }

    @Test fun whenItCantSayItIsLookedForOnceNowAndThen() {
        restsUnconnected()
        val looked = dials.size
        conn.wake()
        assertLeftAlone(looked)
        Thread.sleep(AGAIN)
        conn.wake()
        until("looked for again") { dials.size > looked }
        Thread.sleep(LOOK + 300)
        assertLeftAlone(dials.size)
    }

    @Test fun aConnectionThatHasSaidNothingForLongIsNotTrusted() {
        conn.rest()
        until("at rest") { resting }
        conn.wake()
        assertLeftAlone(1)
        Thread.sleep(AGAIN)
        conn.wake()
        until("back") { conn.isConnected && dials.size == 2 }
    }

    @Test fun wantedItIsLookedForAndThenLeftAloneAgain() {
        restsUnconnected()
        val before = dials.size
        val at = System.currentTimeMillis()
        conn.rouse(500)
        until("looked for") { dials.size > before + 1 }
        Thread.sleep(700)
        assertLeftAlone(dials.size)
        assertTrue("dialled ${dials.last() - at} ms later", dials.last() - at < 700)
        // Up, it's there at once, and the end of the look isn't its end.
        up = true
        conn.rouse(500)
        until("back") { conn.isConnected }
        Thread.sleep(800)
        assertTrue(conn.isConnected)
    }

    /** One that never says who it is is left alone once it has had its time for that. */
    @Test fun oneThatOpensAndSaysNothingIsLeftAlone() {
        restsUnconnected()
        up = true
        says = null
        val before = dials.size
        conn.rouse(200)
        until("dialled") { dials.size > before }
        Thread.sleep(900)
        assertLeftAlone(before + 1)
    }

    @Test fun oneThatWontLetThePhoneInIsAwake() {
        restsUnconnected()
        up = true
        says = refusal
        conn.rouse(300)
        until("refused") { conn.state is ConnectionState.Refused }
        Thread.sleep(600)
        says = welcome
        until("let in, as it goes on asking") { conn.isConnected }
    }

    /** The wait to leave it alone and its word that it's awake can cross. */
    @Test fun oneThatTookItBackIsntLeftAlone() {
        sockets[0].send("""{"type":"going_to_sleep"}""")
        sockets[0].send("""{"type":"awake"}""")
        // Both have been read once this has been answered.
        val pings = heard.size
        until("heard") { heard.size > pings + 2 }
        conn.rest()
        Thread.sleep(300)
        assertTrue(conn.isConnected)
        sockets[0].send("""{"type":"going_to_sleep"}""")
        val more = heard.size
        until("heard") { heard.size > more + 2 }
        conn.rest()
        until("at rest") { resting }
    }

    private companion object {
        const val LOOK = 400L
        const val AGAIN = 2_500L
    }
}
