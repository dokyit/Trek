package dev.trek.mobile.phone

import dev.trek.mobile.store.Sealer
import java.io.Closeable
import java.io.File
import java.net.InetAddress
import java.nio.file.Files
import java.util.UUID
import java.util.concurrent.CopyOnWriteArrayList
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest

// What the tests of the phone's own models share. Every token and key is made up as a test runs.

/** A token or key of no provider's shape. */
internal fun made(what: String): String = "made-$what-${UUID.randomUUID()}"

internal fun folder(): File = Files.createTempDirectory("trek").toFile()

/** Seals nothing: the Keystore isn't here. */
internal object Unsealed : Sealer {
    override fun seal(plain: ByteArray) = plain
    override fun open(sealed: ByteArray) = sealed
}

/** Seals nothing either, and can't while it's `failing`: nothing is written then. */
internal class Balky : Sealer {
    @Volatile var failing = false
    override fun seal(plain: ByteArray) = if (failing) error("not now") else plain
    override fun open(sealed: ByteArray) = sealed
}

internal fun box(file: File = File(folder(), "box")) = SealedBox(file, Unsealed)

/** A file of the repository's, from its top. */
internal fun repoFile(path: String): File =
    generateSequence(File("").absoluteFile) { it.parentFile }.map { File(it, path) }.first { it.exists() }

/** A test that waits, but not for ever. */
internal fun timed(block: suspend CoroutineScope.() -> Unit): Unit = runBlocking { withTimeout(20_000) { block() } }

/** What `block` fails with, which must be a [T]. */
internal inline fun <reified T : Throwable> fails(block: () -> Unit): T {
    try {
        block()
    } catch (e: Throwable) {
        if (e is T) return e
        throw e
    }
    throw AssertionError("expected ${T::class.simpleName}")
}

private fun element(v: Any?): JsonElement = when (v) {
    null -> JsonNull
    is JsonElement -> v
    is String -> JsonPrimitive(v)
    is Number -> JsonPrimitive(v)
    is Boolean -> JsonPrimitive(v)
    is List<*> -> JsonArray(v.map { element(it) })
    else -> error("not JSON: $v")
}

internal fun json(vararg fields: Pair<String, Any?>): JsonObject = JsonObject(fields.associate { (k, v) -> k to element(v) })

/** A request as the stand-in heard it. */
internal class Asked(request: RecordedRequest) {
    val path: String = request.path.orEmpty()
    val host: String = request.getHeader("Host").orEmpty()
    val auth: String? = request.getHeader("Authorization")
    private val headers = request.headers
    fun header(name: String): String? = headers[name]
    val body: String = request.body.readUtf8()
    /** What was posted, as a form. */
    val form: Map<String, String>
        get() = "http://form.invalid/?$body".toHttpUrl().let { u -> u.queryParameterNames.associateWith { u.queryParameter(it).orEmpty() } }
}

internal fun says(body: String, status: Int = 200): MockResponse = MockResponse().setResponseCode(status).setBody(body)

/** A stand-in for a provider, on this machine: answers as it's told to, and keeps what it was asked. */
internal class Web(first: (Asked) -> MockResponse) : Closeable {
    @Volatile var answer: (Asked) -> MockResponse = first
    val asked: MutableList<Asked> = CopyOnWriteArrayList()
    private val server = MockWebServer()
    val port: Int get() = server.port
    val base: String get() = "http://127.0.0.1:$port"

    init {
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                val a = Asked(request)
                asked.add(a)
                return answer(a)
            }
        }
        server.start(InetAddress.getByName("127.0.0.1"), 0)
    }

    override fun close() = server.shutdown()
}
