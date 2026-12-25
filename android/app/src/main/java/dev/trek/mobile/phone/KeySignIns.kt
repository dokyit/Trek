package dev.trek.mobile.phone

import dev.trek.mobile.net.OAuthCallback
import dev.trek.mobile.net.SignInBrowser
import java.io.IOException
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.selects.select
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okhttp3.OkHttpClient

/** The one-time secrets of a sign-in (RFC 7636's S256). */
internal object Pkce {
    private val source = SecureRandom()
    fun random(bytes: Int): String = base64url(ByteArray(bytes).also(source::nextBytes))
    /** The verifier's SHA-256, base64url without padding. */
    fun challenge(verifier: String): String = base64url(MessageDigest.getInstance("SHA-256").digest(verifier.toByteArray()))
    private fun base64url(data: ByteArray): String = Base64.getUrlEncoder().withoutPadding().encodeToString(data)
}

/**
 * "Sign in with OpenRouter": OpenRouter's OAuth PKCE flow, documented for third-party apps. The user
 * approves in OpenRouter's page. It goes back only to an https address, so that's Trek's own
 * (trekdesktop.com/auth/openrouter), which hands the one-time code to this app
 * (`trek-openrouter://callback`); the app trades it, with the secret only it holds, for a key on the
 * user's own account, kept like a pasted one.
 */
object OpenRouterSignIn {
    const val CALLBACK = "trek-openrouter://callback"
    const val CALLBACK_PAGE = "https://trekdesktop.com/auth/openrouter"

    /** The links OpenRouter's page came back with (`LinkActivity`). Nobody waiting: nothing is kept. */
    private val links = MutableSharedFlow<String>(extraBufferCapacity = 4)

    /** Takes a link opened from outside; false when it isn't this sign-in's. */
    fun arrived(link: String): Boolean = link.startsWith(CALLBACK).also { if (it) links.tryEmit(link) }

    class Request(val verifier: String = Pkce.random(48), val state: String = Pkce.random(16)) {
        val url: String get() = "https://openrouter.ai/auth".asUrl().newBuilder()
            .addQueryParameter("callback_url", CALLBACK_PAGE)
            .addQueryParameter("code_challenge", Pkce.challenge(verifier))
            .addQueryParameter("code_challenge_method", "S256")
            .addQueryParameter("state", state)
            .build().toString()

        /** Whether a link is this sign-in's: another app's, or an old page's, isn't. */
        fun answers(callback: String): Boolean {
            val values = values(callback) ?: return false
            return callback.substringBefore('?') == CALLBACK && values["state"] == state
        }

        private fun values(callback: String) = runCatching { OAuthCallback("https://callback.invalid/?${callback.substringAfter('?', "")}".asUrl()) }.getOrNull()

        /** The code in the callback, when it answers this sign-in. */
        fun code(callback: String): String {
            if (!callback.startsWith(CALLBACK)) throw PhoneProviderError("OpenRouter answered at an unexpected address.")
            val values = values(callback)
            val code = values?.get("code") ?: throw PhoneProviderError("OpenRouter didn't sign you in (it was cancelled or refused).")
            if (values["state"] != state) throw PhoneProviderError("That answer was for another sign-in. Try again.")
            return code
        }
    }

    /** Signs in over the app: a key on the user's account, or null when the page was closed first. */
    suspend fun run(browser: SignInBrowser, http: OkHttpClient, fresh: Boolean = false): SignInRecord? {
        val request = Request()
        val callback = coroutineScope {
            val answer = async(start = CoroutineStart.UNDISPATCHED) { links.first(request::answers) }
            val sheet = async { browser.show(request.url, fresh) }
            try {
                select<String?> {
                    answer.onAwait { it }
                    sheet.onAwait { null }
                }?.also { browser.close() } ?: withTimeoutOrNull(700) { answer.await() }
            } finally {
                answer.cancel()
                sheet.cancel()
            }
        } ?: return null
        return key(request.code(callback), request.verifier, http)
    }

    /** Trades the code for the user's key, and OpenRouter's id for whose it is. */
    suspend fun key(code: String, verifier: String, http: OkHttpClient, base: String = "https://openrouter.ai"): SignInRecord {
        val request = okhttp3.Request.Builder().url("$base/api/v1/auth/keys")
            .post(buildJsonObject { put("code", code); put("code_verifier", verifier); put("code_challenge_method", "S256") }.body().once()).build()
        val heard = try { http.within(30).ask(request) } catch (e: IOException) { throw PhoneProviderError("OpenRouter couldn't be reached: ${e.words()}") }
        val o = parseObject(heard.body)
        val key = o?.text("key")
        if (heard.status != 200 || key.isNullOrEmpty()) throw PhoneProviderError("OpenRouter didn't give a key (${heard.status}). ${o?.obj("error")?.text("message").orEmpty()}".trim())
        return SignInRecord(token = key, subject = o.text("user_id")?.ifEmpty { null })
    }
}

/**
 * Asking a provider about a key by reading its model list, which spends nothing (`check_api_key`):
 * it works, it was refused, or the provider couldn't be asked.
 */
sealed interface PhoneKeyCheck {
    data class Works(val models: Int) : PhoneKeyCheck
    data class Refused(val why: String) : PhoneKeyCheck
    data class Unchecked(val why: String) : PhoneKeyCheck

    companion object {
        /**
         * The list is kept for the account `name`. `keep` says, when the answer comes, whether it still
         * matters (the key wasn't replaced meanwhile): if not, the list isn't kept. `hub` and `usage`:
         * where Hugging Face says whose a token is, and where a service tells of its use (tests' own).
         */
        suspend fun run(
            p: PhoneProviderInfo, key: String, http: OkHttpClient, lists: PhoneModelLists, name: String = p.id,
            hub: String = HuggingFace.SITE, usage: String? = null, keep: () -> Boolean = { true },
        ): PhoneKeyCheck {
            // OkHttp refuses such a header, and names what's in it: it never gets that far.
            if (!PhoneKeys.sendable(key)) return Refused(PhoneKeys.notWhole(p.noun))
            val anthropic = p.wire == PhoneProviderInfo.Wire.ANTHROPIC
            fun bearer(url: String) = okhttp3.Request.Builder().url(url).header("Authorization", "Bearer $key").header("User-Agent", PhoneCatalog.userAgent).build()
            val request = if (anthropic) okhttp3.Request.Builder().url(p.baseURL + "/v1/models").header("x-api-key", key)
                .header("anthropic-version", "2023-06-01").header("User-Agent", PhoneCatalog.userAgent).build()
            else bearer(p.baseURL + if (p.id == "nanogpt") "/models?detailed=true" else "/models")
            return try {
                val list = http.within(if (anthropic) 15 else 30).ask(request)
                if (list.status in listOf(400, 401, 403)) return Refused("${p.name} refused this key.")
                // A plan's own list needn't be there: its models are known.
                if (list.status == 404 && p.starters.isNotEmpty()) return Works(p.starters.size)
                if (list.status != 200) return Unchecked("${p.name} answered ${list.status}; the key is saved and will be tried when you send.")
                // Anthropic's own list doesn't say which efforts a model takes: its models stay the named ones.
                if (anthropic) return Works(p.starters.size)
                // OpenRouter's list answers anyone: its key endpoint says whether the key is good. So does Hugging Face's.
                if (p.id == "openrouter") {
                    val s = http.within(15).ask(bearer(p.baseURL + "/auth/key")).status
                    if (s == 401 || s == 403) return Refused("OpenRouter refused this key.")
                    if (s != 200) return Unchecked("OpenRouter answered $s about the key; it's saved and will be tried when you send.")
                }
                if (p.id == HuggingFace.ID) {
                    val s = http.within(15).ask(bearer("$hub/api/whoami-v2")).status
                    if (s == 401 || s == 403) return Refused("Hugging Face refused this token.")
                    if (s != 200) return Unchecked("Hugging Face answered $s about the token; it's saved and will be tried when you send.")
                }
                // And these, whose usage only a good key may read.
                if (p.id in listOf("opencode-go", "ollama-cloud", "nanogpt")) PhoneUsage.request(p.id, key, usage)?.let { ask ->
                    val s = http.within(15).ask(ask).status
                    if (s == 403 && p.id == "opencode-go") return Refused("This key's workspace has no Go subscription.")
                    if (s == 401 || s == 403) return Refused("${p.name} refused this key.")
                    if (s != 200 && s != 429) return Unchecked("${p.name} answered $s about the key; it's saved and will be tried when you send.")
                }
                val models = PhoneCatalog.models(list.body, p.id)
                if (models.isNotEmpty() && keep()) lists.store(models, name)
                Works(models.size.takeIf { it > 0 } ?: p.starters.size)
            } catch (_: IOException) {
                Unchecked("${p.name} couldn't be reached; the key is saved and will be tried when you send.")
            }
        }
    }
}
