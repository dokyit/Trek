package dev.trek.mobile.phone

import java.io.IOException
import java.net.ConnectException
import java.net.NoRouteToHostException
import java.net.SocketException
import java.net.SocketTimeoutException
import java.net.UnknownHostException
import java.util.concurrent.TimeUnit
import javax.net.ssl.SSLException
import javax.net.ssl.SSLHandshakeException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.intOrNull
import okhttp3.Call
import okhttp3.Callback
import okhttp3.FormBody
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody
import okhttp3.Response
import okio.BufferedSink
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

// What the phone's own calls to a provider share: reading JSON nobody promised a shape for, and
// asking without following a redirect to somewhere else.

/** What the words call this device, as `ThisDevice` does on the iPhone. */
object ThisDevice {
    const val NOUN = "phone"
    const val NAME = "This phone"
    /** What asks whether it's its owner: a fingerprint, a face or a code, as they set it up. */
    const val OWNER_CHECK = "screen lock"
}

internal fun parseObject(text: String): JsonObject? = parseJson(text) as? JsonObject
internal fun parseJson(text: String): JsonElement? =
    runCatching { kotlinx.serialization.json.Json.parseToJsonElement(text) }.getOrNull()

internal fun JsonElement?.text(): String? = (this as? JsonPrimitive)?.takeIf { it.isString }?.contentOrNull
internal fun JsonObject.text(key: String): String? = this[key].text()
internal fun JsonObject.int(key: String): Int? = (this[key] as? JsonPrimitive)?.takeIf { !it.isString }?.let { it.intOrNull ?: it.doubleOrNull?.toInt() }
internal fun JsonObject.number(key: String): Double? = (this[key] as? JsonPrimitive)?.takeIf { !it.isString }?.doubleOrNull
internal fun JsonObject.obj(key: String): JsonObject? = this[key] as? JsonObject
/** The objects in a list; null when there's no list. */
internal fun JsonObject.objects(key: String): List<JsonObject>? = (this[key] as? JsonArray)?.filterIsInstance<JsonObject>()
internal fun JsonObject.texts(key: String): List<String>? = (this[key] as? JsonArray)?.mapNotNull { it.text() }

/** A provider's failure, in words for the transcript. */
open class PhoneProviderError(message: String) : Exception(message) {
    override val message: String get() = super.message!!
}

/** An answer as it came: its status, its words, and how long it asks to be left alone (seconds). */
internal class Heard(val status: Int, val body: String, val retryAfter: Double? = null)

/** Waits for a call's answer; one that's no longer wanted is stopped. */
internal suspend fun Call.await(): Response = suspendCancellableCoroutine { c ->
    c.invokeOnCancellation { cancel() }
    enqueue(object : Callback {
        override fun onFailure(call: Call, e: IOException) = c.resumeWithException(e)
        override fun onResponse(call: Call, response: Response) = c.resume(response) { _, r, _ -> r.close() }
    })
}

internal suspend fun OkHttpClient.ask(request: Request): Heard = newCall(request).await().use { r ->
    Heard(r.code, withContext(Dispatchers.IO) { r.body?.string().orEmpty() }, r.header("Retry-After")?.toDoubleOrNull())
}

/** A form as OAuth's endpoints take it. */
internal fun form(url: HttpUrl, fields: List<Pair<String, String>>): Request = Request.Builder().url(url)
    .header("Accept", "application/json")
    .post(FormBody.Builder().apply { fields.forEach { (k, v) -> add(k, v) } }.build().once()).build()

/**
 * Sent once: OkHttp would send a request again by itself when the connection breaks after it went
 * out. A code or a renewal token shown twice ends the sign-in it's for, and an answer asked for
 * twice is paid for twice.
 */
internal fun RequestBody.once(): RequestBody = object : RequestBody() {
    override fun contentType() = this@once.contentType()
    override fun contentLength() = this@once.contentLength()
    override fun writeTo(sink: BufferedSink) = this@once.writeTo(sink)
    override fun isOneShot() = true
}

/**
 * The client the phone calls providers with. Nothing of an account stays in a cache or a cookie,
 * and no redirect is followed to another server: what's sent carries a key, and it's for this one.
 */
internal fun OkHttpClient.forProviders(): OkHttpClient = newBuilder()
    .cache(null).cookieJar(okhttp3.CookieJar.NO_COOKIES)
    .followRedirects(false).followSslRedirects(false)
    .connectTimeout(30, TimeUnit.SECONDS).writeTimeout(120, TimeUnit.SECONDS).readTimeout(600, TimeUnit.SECONDS)
    .addInterceptor(StayPut).build()

/** The same client, giving up sooner: for a list or a sign-in, which answer at once or not at all. */
internal fun OkHttpClient.within(seconds: Long): OkHttpClient = newBuilder().callTimeout(seconds, TimeUnit.SECONDS).build()

/**
 * The same client on connections of its own. One kept from before may be closed at the other end
 * already, which looks the same as a request that went out and got no answer.
 */
internal fun OkHttpClient.afresh(): OkHttpClient = newBuilder().connectionPool(okhttp3.ConnectionPool(0, 1, TimeUnit.SECONDS)).build()

private object StayPut : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        var request = chain.request()
        var response = chain.proceed(request)
        repeat(5) {
            val to = response.header("Location")?.let(request.url::resolve)
            val same = to != null && to.scheme == request.url.scheme && to.host == request.url.host && to.port == request.url.port
            if (response.code !in REDIRECTS || !same || (request.method != "GET" && response.code !in KEEPS)) return response
            response.close()
            request = request.newBuilder().url(to!!).build()
            response = chain.proceed(request)
        }
        return response
    }

    private val REDIRECTS = listOf(301, 302, 303, 307, 308)
    private val KEEPS = listOf(307, 308)
}

/** There's no way there from here: no network, or none that reaches it. OkHttp keeps the system's words in the cause. */
internal val IOException.noRoute: Boolean
    get() = generateSequence<Throwable>(this) { it.cause }.take(8).any { e ->
        e is NoRouteToHostException || e.message.orEmpty().let { "ENETUNREACH" in it || "EHOSTUNREACH" in it }
    }

/** It never left this phone, so nothing was spent and it can be asked again. */
internal val IOException.neverSent: Boolean
    get() = noRoute || this is UnknownHostException || this is ConnectException || this is SSLHandshakeException

/** Why the network didn't do it. */
internal fun IOException.words(): String = if (noRoute) "This phone couldn't get there." else when (this) {
    is UnknownHostException -> "A server with that name couldn't be found. Is this phone online?"
    is ConnectException -> "Could not connect to the server."
    is SocketTimeoutException -> "The request timed out."
    is SSLException -> "A secure connection to the server couldn't be made."
    is SocketException -> "The network connection was lost."
    else -> if (message == "timeout") "The request timed out." else "The network connection was lost."
}

internal fun String.asUrl(): HttpUrl = toHttpUrl()
