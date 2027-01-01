package dev.trek.mobile.shots

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.RobolectricDeviceQualifiers
import com.github.takahirom.roborazzi.captureScreenRoboImage
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.HeldSend
import dev.trek.mobile.model.canWakeHeld
import dev.trek.mobile.net.CertificatePin
import dev.trek.mobile.net.Fingerprint
import dev.trek.mobile.net.Transport
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.store.Pairing
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.Screen
import dev.trek.mobile.ui.Tab
import dev.trek.mobile.ui.TrekRoot
import dev.trek.mobile.ui.theme.TrekTheme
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
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import okhttp3.mockwebserver.SocketPolicy
import okhttp3.tls.HandshakeCertificates
import okhttp3.tls.HeldCertificate
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * A message sent in a thread whose computer doesn't answer, in the thread's own screen with two
 * computers over real connections: every state of the notice as a picture, and `goes`, the whole
 * way from Send to the message arriving once the computer is back.
 */
@RunWith(ParameterizedRobolectricTestRunner::class)
@OptIn(ExperimentalRoborazziApi::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = RobolectricDeviceQualifiers.Pixel7)
class HeldShots(private val name: String, private val mode: String) {
    companion object {
        private val pictures = listOf("asleep", "not-answering", "no-waker", "waking", "no-answer", "largest", "waking-largest", "no-answer-largest", "long-name", "long-name-largest")

        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}-{1}")
        fun cases() = pictures.flatMap { listOf(arrayOf<Any>(it, "light"), arrayOf<Any>(it, "dark")) } + listOf(arrayOf<Any>("goes", "light"))

        private const val THREAD = """{"id":"t","title":"Fix the checkout timeout","agent":{"key":"claude-code","name":"Claude Code"},"run_state":"idle","section":"inbox","unseen":false,"pinned":false,"worktree":false,"updated_at":1,"additions":0,"deletions":0}"""
        private const val ITEMS = """[{"id":"1","seq":1,"at":null,"kind":"user","text":"Checkout times out when the bank asks for a code. Find out why and fix it.","images":0},{"id":"2","seq":2,"at":null,"kind":"assistant","text":"Checkout gave up after 10 seconds, and the bank's check often takes longer. It now waits 60 seconds, and a retry can't charge the card twice.\n\nBoth failed tests still expected the old 10 second limit. I've updated them, but haven't run the tests since.","streaming":false}]"""
    }

    @get:Rule val compose = createComposeRule()

    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val servers = mutableListOf<MockWebServer>()
    private val cert = HeldCertificate.Builder().commonName("Trek").build()

    @After fun stop() {
        scope.cancel()
        servers.forEach { runCatching { it.shutdown() } }
    }

    /** A computer: what it heard, and its live connection. */
    private inner class Computer(val id: String, val title: String) {
        val heard = CopyOnWriteArrayList<String>()
        val sockets = CopyOnWriteArrayList<WebSocket>()
        /**
         * It doesn't answer: every connection ends before it's made. It keeps its port meanwhile,
         * since Linux can hold one given up for a minute after its last connection.
         */
        @Volatile var away = false
        val server = MockWebServer().also { s ->
            servers.add(s)
            s.useHttps(HandshakeCertificates.Builder().heldCertificate(cert).build().sslSocketFactory(), false)
            s.dispatcher = object : Dispatcher() {
                override fun peek() = MockResponse().apply { if (away) socketPolicy = SocketPolicy.DISCONNECT_AT_START }
                override fun dispatch(request: RecordedRequest) = MockResponse().withWebSocketUpgrade(object : WebSocketListener() {
                    override fun onMessage(webSocket: WebSocket, text: String) {
                        val o = wireJson.parseToJsonElement(text).jsonObject
                        val re = o["id"]?.jsonPrimitive?.content
                        val type = o["type"]?.jsonPrimitive?.content.orEmpty()
                        heard.add(type)
                        when (type) {
                            "hello" -> {
                                sockets.add(webSocket)
                                webSocket.send("""{"type":"welcome","re":"$re","protocol":1,"host":{"id":"$id","name":"$title"},"features":["wake"]}""")
                                webSocket.send("""{"type":"snapshot","threads":[${if (id == "studio") THREAD else ""}],"projects":[],"agents":[]}""")
                            }
                            "subscribe" -> webSocket.send("""{"type":"transcript","re":"$re","thread_id":"t","reset":true,"seq":2,"items":$ITEMS}""")
                            "wake_peers" -> webSocket.send("""{"type":"wake_peers","re":"$re","can":${if (id == "laptop") """["studio"]""" else "[]"}}""")
                            "wake", "send" -> webSocket.send("""{"type":"ack","re":"$re"}""")
                        }
                    }
                    override fun onClosing(webSocket: WebSocket, code: Int, reason: String) { webSocket.close(code, reason) }
                })
            }
            s.start()
        }
        fun pairing() = Pairing(id, title, "127.0.0.1:${server.port}", transport = Transport.Tls(CertificatePin.Full(Fingerprint.of(cert.certificate.encoded))), token = "token-$id")
    }

    @Test fun shot() {
        if (mode == "dark") RuntimeEnvironment.setQualifiers("+night")
        if (name.endsWith("largest")) RuntimeEnvironment.setFontScale(2f)
        val studio = Computer("studio", if (name.startsWith("long-name")) "Studio in the garden office" else "Studio")
        val laptop = if (name == "no-waker") null else Computer("laptop", "Laptop")
        val store = PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), Plain)
        store.save(studio.pairing())
        laptop?.let { store.save(it.pairing()) }
        val model = AppModel(store, OkHttpClient(), scope, "shots", { "Phone" })
        model.sharing.ask(model.recipient("studio", AgentRef("claude-code", "Claude Code")), "Studio") {}
        model.sharing.waiting.value?.let { model.sharing.answer(it, allow = true) }
        fun host() = model.ui.value.hosts.first { it.hostId == "studio" }
        val key = "studio:t"
        model.start()
        until("connected") { host().connected && model.row(key) != null }
        model.keepDraft(key, "Run the tests again")
        compose.setContent { TrekTheme { TrekRoot(model, startTab = Tab.Threads, start = listOf(Screen.Thread(key))) } }
        until("read") { model.thread(key).value.store.loaded }
        settle(4)
        if (name != "not-answering") studio.sockets.last().send("""{"type":"going_to_sleep"}""")
        Thread.sleep(200)
        studio.away = true
        studio.sockets.last().close(1001, "Bye")
        until("gone") { host().lost && (laptop == null || model.ui.value.canWakeHeld(host())) }
        settle(4)
        compose.onNodeWithTag("send").performClick()
        settle(4)
        compose.onNodeWithTag("held-notice").assertIsDisplayed()
        compose.onNodeWithTag("send").assertIsNotEnabled()
        assertEquals("Run the tests again", model.draft(key))
        when {
            name == "goes" -> {
                compose.onNodeWithTag("held-wake").performClick()
                settle(2)
                compose.onNodeWithTag("held-cancel").assertIsDisplayed()
                until("asked to wake it") { "wake" in laptop!!.heard }
                // It wakes.
                studio.away = false
                until("sent") { "send" in studio.heard }
                settle(8)
                assertEquals(1, studio.heard.count { it == "send" })
                assertEquals("", model.draft(key))
                assertTrue(compose.onAllNodesWithTag("held-notice").fetchSemanticsNodes().isEmpty())
                return
            }
            name.startsWith("waking") -> model.held.put(key, HeldSend.Stage.Waking(System.currentTimeMillis() - 23_000))
            name.startsWith("no-answer") -> model.held.put(key, HeldSend.Stage.Failed())
        }
        settle(4)
        captureScreenRoboImage("build/outputs/roborazzi/composer-$name-$mode.png")
    }

    private fun until(what: String, test: () -> Boolean) {
        val end = System.currentTimeMillis() + 45_000
        while (!test()) {
            check(System.currentTimeMillis() < end) { "Never $what" }
            Thread.sleep(50)
            org.robolectric.shadows.ShadowLooper.idleMainLooper()
            compose.mainClock.advanceTimeBy(50)
        }
    }

    private fun settle(times: Int) {
        repeat(times) {
            Thread.sleep(150)
            compose.mainClock.advanceTimeBy(250)
        }
        compose.waitForIdle()
    }
}
