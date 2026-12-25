package dev.trek.mobile.net

import java.io.IOException
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.Collections
import kotlin.concurrent.thread
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.selects.select
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

/** Shows a sign-in's page over the app. */
interface SignInBrowser {
    /** Opens `page` and returns once the user has closed it. A [RequestFailed] when it can't be shown. */
    suspend fun show(page: String)

    /** `fresh`: with nobody signed in to it yet, where the browser can. */
    suspend fun show(page: String, fresh: Boolean) = show(page)

    /** Its answer has come: takes the page away, if it's still there. */
    fun close() {}
}

/** The port the page comes back to belongs to something else on this phone. */
class PortTaken : Exception()

/** The parameters of an OAuth callback, each name's first value; null when it isn't there or is empty. */
class OAuthCallback(private val url: HttpUrl) {
    operator fun get(name: String): String? = url.queryParameter(name)?.ifEmpty { null }
}

/**
 * A sign-in in the browser whose answer comes back to this app at 127.0.0.1, as ChatGPT's and
 * Hugging Face's do.
 */
object LoopbackSignIn {
    /** Where the listener's answer sends the browser, which brings Trek back over it. Nothing is in it but that. */
    const val CLOSING = "trek-signed-in://done"

    /** A page closed as its answer came in still counts: how long that's waited for. */
    private const val GRACE_MS = 700L

    /**
     * Opens the page `url` makes for the listener's port, and waits for the callback at `path` whose
     * `state` is this attempt's: its address, or null when the page was closed first. [PortTaken]
     * when it has to be `port` and that can't be had.
     */
    suspend fun run(browser: SignInBrowser, path: String, state: String, port: Int? = null, fresh: Boolean = false, url: (Int) -> String): HttpUrl? {
        val listener = LoopbackListener(path) { OAuthCallback(it)["state"] == state }
        val got = try {
            listener.start(port)
        } catch (e: IOException) {
            throw if (port == null) RequestFailed("The sign-in couldn't start. Try again.") else PortTaken()
        }
        try {
            return coroutineScope {
                val sheet = async { browser.show(url(got), fresh) }
                try {
                    select<HttpUrl?> {
                        listener.callback.onAwait { it }
                        sheet.onAwait { null }
                    }?.also { browser.close() } ?: withTimeoutOrNull(GRACE_MS) { listener.callback.await() }
                } finally {
                    sheet.cancel()
                }
            }
        } finally {
            listener.stop()
        }
    }
}

/**
 * Where a sign-in page hands its one-time code back to the app: `http://127.0.0.1:<port>/<path>`,
 * the callback native apps use (RFC 8252 §7.3). It listens on this phone alone (127.0.0.1, never
 * the network), from just before the browser opens until the sign-in ends, and takes one request:
 * the one `accepts` says is this sign-in's (its `state`). Anything else gets a 404 and changes
 * nothing. The answer sends the browser on to [LoopbackSignIn.CLOSING]; the code never goes there.
 */
class LoopbackListener(private val path: String, private val accepts: (HttpUrl) -> Boolean) {
    /** The callback's address, once it has come. */
    val callback = CompletableDeferred<HttpUrl>()

    private val server = ServerSocket()
    private val open: MutableSet<Socket> = Collections.synchronizedSet(HashSet())

    /** Listens on a free port and says which; or on `wanted`, with an [IOException] when that one is taken. */
    suspend fun start(wanted: Int? = null): Int = withContext(Dispatchers.IO) {
        try {
            server.bind(InetSocketAddress(LOCAL, wanted ?: 0), 16)
        } catch (e: IOException) {
            server.close()
            throw e
        }
        val port = server.localPort
        thread(name = "loopback", isDaemon = true) {
            while (true) {
                val s = try { server.accept() } catch (_: IOException) { break }
                if (open.size >= MAX_OPEN) { s.quietly(); continue }
                open += s
                thread(name = "loopback-request", isDaemon = true) {
                    try {
                        answer(s, port)
                    } catch (_: IOException) {
                    } finally {
                        s.quietly()
                        open -= s
                    }
                }
            }
        }
        port
    }

    /** Stops listening. An answer on its way out is let finish. */
    fun stop() {
        callback.cancel()
        try { server.close() } catch (_: IOException) {}
    }

    private fun answer(s: Socket, port: Int) {
        val until = System.nanoTime() + REQUEST_MS * 1_000_000
        val head = StringBuilder()
        val input = s.getInputStream()
        val buffer = ByteArray(4096)
        while (!head.contains("\r\n\r\n")) {
            // One that says nothing, or says it a byte at a time, doesn't stay.
            val left = (until - System.nanoTime()) / 1_000_000
            if (left <= 0 || head.length >= MAX_HEAD) return
            s.soTimeout = left.toInt()
            val n = input.read(buffer)
            if (n < 0) return
            head.append(String(buffer, 0, n, Charsets.ISO_8859_1))
        }
        val url = request(head.toString(), port)
        val mine = url != null && url.encodedPath == path && accepts(url) && !callback.isCompleted
        val out = StringBuilder("HTTP/1.1 ${if (mine) "302 Found" else "404 Not Found"}\r\n")
            .append("Content-Length: 0\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n")
        if (mine) out.append("Location: ${LoopbackSignIn.CLOSING}\r\n")
        // Sent before it's said: what waits for it may close everything.
        try {
            s.getOutputStream().apply { write(out.append("\r\n").toString().toByteArray()); flush() }
        } finally {
            if (mine) callback.complete(url!!)
        }
    }

    private fun Socket.quietly() = try { close() } catch (_: IOException) {}

    companion object {
        private val LOCAL: InetAddress = InetAddress.getByAddress(byteArrayOf(127, 0, 0, 1))
        /** The longest request head read: an authorization code and its neighbours are far shorter. */
        const val MAX_HEAD = 16_384
        private const val MAX_OPEN = 16
        private const val REQUEST_MS = 15_000L

        /**
         * The address a request asked for, when it's a GET to this listener by its own name (a page
         * elsewhere that points its own name at 127.0.0.1 doesn't get in).
         */
        internal fun request(head: String, port: Int): HttpUrl? {
            val lines = head.split("\r\n")
            val words = lines.first().split(' ').filter { it.isNotEmpty() }
            if (words.size != 3 || words[0] != "GET" || !words[1].startsWith("/") || !words[2].startsWith("HTTP/1.")) return null
            val host = lines.drop(1).firstOrNull { it.startsWith("host:", ignoreCase = true) }?.drop(5)?.trim()
            if (host != "127.0.0.1:$port") return null
            return "http://127.0.0.1:$port${words[1]}".toHttpUrlOrNull()
        }
    }
}
