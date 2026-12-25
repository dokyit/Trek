package dev.trek.mobile.phone

import dev.trek.mobile.net.OAuthCallback
import java.io.IOException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okhttp3.HttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request

// Signing in to a service with the browser (OAuth with PKCE, a public client, no secret): Hugging
// Face, Kilo and NanoGPT. OpenRouter's (`OpenRouterSignIn`) and ChatGPT's (`ChatGPT.kt`) are their
// own. Each is the service's documented way in for any app; Trek asks as itself.

/**
 * A sign-in kept on this phone: whose it is, and what renews it. Its token is also where every key
 * is ([PhoneKeys], the same name), which is what a turn sends.
 */
@Serializable
data class SignInRecord(
    /** Who it is, as the service says; null where it doesn't. */
    val name: String? = null,
    val token: String,
    val refresh: String? = null,
    /** In milliseconds, as every time here. */
    val expires: Long? = null,
    /** The service's own id for the account: signing in to the same one again is that one. */
    val subject: String? = null,
    /** A second token, for reading the account (Kilo's). */
    val profile: String? = null,
    /** The client the service made for this sign-in (NanoGPT's), to end it with. */
    val client: String? = null,
    /** It ended: no token, and the row stays to sign in to again. */
    val ended: Boolean = false,
    /**
     * Its renewal token was sent and no answer has come ([SignInService.renewsOnce]): it isn't
     * renewed with again, and is kept only to end the sign-in with.
     */
    val spent: Boolean = false,
) {
    /** The service said whose it is. */
    val known: Boolean get() = subject != null || name != null
    /** There's something of it left at the service to end. */
    val live: Boolean get() = token.isNotEmpty() || refresh != null

    // Never in a log by accident.
    override fun toString() = "SignInRecord"
}

/** What a renewal can end in besides a token. */
sealed class SignInFailure : Exception() {
    /** The service won't have this sign-in any more. */
    class Ended : SignInFailure()
    /**
     * The request may have been taken and its answer lost: asking with the same renewal token again
     * could end the whole sign-in, so it isn't.
     */
    class Lost : SignInFailure()
}

/** A service signed in to with the browser at a page that comes back to this app at 127.0.0.1. */
interface SignInService {
    val id: String
    val name: String
    fun page(attempt: SignInAttempt): String

    /** Trades the code for a token and asks whose it is. */
    suspend fun finish(attempt: SignInAttempt, code: String, http: OkHttpClient): SignInRecord
    suspend fun renew(record: SignInRecord, http: OkHttpClient): SignInRecord = throw SignInFailure.Ended()

    /** Whether showing a renewal token a second time ends the sign-in. */
    val renewsOnce: Boolean get() = false

    /**
     * Ends the sign-in at the service. False when it couldn't be, or it takes no such request
     * (Hugging Face): then the user is told where to.
     */
    suspend fun revoke(record: SignInRecord, http: OkHttpClient): Boolean = false

    /** What the callback must say besides the state. */
    fun checks(callback: OAuthCallback): Boolean = true

    fun refused() = PhoneProviderError("$name didn't accept the sign-in. Try again.")
    fun unanswered(status: Int) = PhoneProviderError("$name didn't answer the sign-in ($status). Try again in a moment.")
    fun unreached(e: IOException) = PhoneProviderError("$name couldn't be reached: ${e.words()}")
}

/** One try at signing in. */
class SignInAttempt(val service: SignInService, val verifier: String = Pkce.random(48), val state: String = Pkce.random(24)) {
    /** Set once the listener has its port. */
    var redirect = ""
        private set

    fun url(port: Int): String {
        redirect = "http://127.0.0.1:$port$CALLBACK_PATH"
        return service.page(this)
    }

    /** The code in the callback, when it answers this sign-in. */
    fun code(callback: HttpUrl): String {
        val values = OAuthCallback(callback)
        val name = service.name
        if (values["state"] != state) throw PhoneProviderError("That answer was for another sign-in. Try again.")
        values["error"]?.let {
            throw PhoneProviderError(
                if (it == "access_denied") "$name wasn't connected: the request was declined."
                else "$name didn't finish the sign-in. ${values["error_description"] ?: "Try again."}",
            )
        }
        if (!service.checks(values)) throw PhoneProviderError("That answer didn't come from $name, so Trek didn't use it.")
        return values["code"] ?: throw PhoneProviderError("$name didn't finish the sign-in. Try again.")
    }

    companion object { const val CALLBACK_PATH = "/callback" }
}

/** The sign-ins kept on this phone, each beside its key. */
class SignIns(
    private val box: SealedBox, private val keys: PhoneKeys, private val now: () -> Long = System::currentTimeMillis,
    private val services: List<SignInService> = listOf(HuggingFaceSignIn(), KiloSignIn(), NanoGPTSignIn()),
) {
    fun service(provider: String): SignInService? = services.firstOrNull { it.id == provider }

    /** The first Hugging Face account is where it was before there could be several. */
    private fun place(name: String) = if (name == HuggingFace.ID) HuggingFace.RECORD else PREFIX + name

    fun record(name: String): SignInRecord? {
        val r = box.readAs<SignInRecord>(place(name)) ?: return null
        // Before a pasted token took its record away, one could be left behind here.
        return r.takeIf { name != HuggingFace.ID || r.ended || keys.key(name) == r.token }
    }

    fun names(): Set<String> =
        box.names(PREFIX).map { it.removePrefix(PREFIX) }.toSet() + setOfNotNull(HuggingFace.ID.takeIf { record(it) != null })

    fun write(r: SignInRecord, name: String): Boolean = box.writeAs(place(name), r)
    fun forget(name: String): Boolean = box.remove(place(name))

    /** Takes the account's key and record away in one write: if that fails both stay, to try again and end it with. */
    fun remove(name: String): Boolean = keys.remove(name, with = place(name))

    /**
     * A record and its key are looked at and changed in one go: a renewal that ends as the user
     * signs in again or out can't write over it.
     */
    @Synchronized
    fun <T> whole(body: () -> T): T = body()

    /** Puts `new` where `old` still is. False when something else is there by now. */
    fun replace(old: SignInRecord, new: SignInRecord, name: String): Boolean = whole {
        if (record(name) != old) return@whole false
        val kept = write(new, name) && (new.token == old.token || keys.renew(new.token, name))
        if (!kept) throw PhoneProviderError("This phone didn't keep the renewed sign-in. Try again.")
        true
    }

    /** Where a sign-in went. */
    data class Kept(
        /** The account's name. */
        val name: String,
        /** Another account than the one that was to be signed in to again. */
        val other: Boolean = false,
        /** The sign-in that was there before, to end at the service. */
        val old: SignInRecord? = null,
        /** A key the user had pasted was there before. */
        val pasted: Boolean = false,
    )

    /**
     * Ends `attempt` with the callback it got and keeps the sign-in: on the account already here
     * that it turned out to be, on `again` (the account being signed in to again), or as a new one.
     */
    suspend fun finish(attempt: SignInAttempt, callback: HttpUrl, http: OkHttpClient, again: String? = null): Kept {
        val r = attempt.service.finish(attempt, attempt.code(callback), http)
        return try {
            keep(r, attempt.service.id, again)
        } catch (e: PhoneProviderError) {
            // A key of the user's own (OpenRouter's) isn't a sign-in: its refusal says where it stays.
            if (attempt.service.revoke(r, http) || service(attempt.service.id) == null) throw e
            throw PhoneProviderError("${e.message} To end the sign-in at ${attempt.service.name} too, remove Trek in your account there.")
        }
    }

    fun keep(r: SignInRecord, provider: String, again: String? = null): Kept = whole {
        val taken = (keys.names() + names()).filterTo(mutableSetOf()) { AccountKey.base(it) == provider }
        if (again != null && again !in taken) {
            val note = if (provider == "openrouter") " The new key stays in your OpenRouter account until you delete it there." else ""
            throw PhoneProviderError("That account was removed, so nothing was changed.$note")
        }
        // An account whose owner is known isn't given a sign-in that may be somebody else's.
        if (again != null && record(again)?.known == true && !r.known) {
            val name = PhoneCatalog.provider(provider)?.name ?: "The service"
            throw PhoneProviderError("$name didn't say whose account that is, so nothing was changed. Try again.")
        }
        val same = taken.sorted().firstOrNull { name ->
            val old = record(name) ?: return@firstOrNull false
            if (old.subject != null && r.subject != null) old.subject == r.subject else old.name != null && old.name == r.name
        }
        // Signed in to another account than the one asked for: that one is left as it is.
        val another = again?.let(::record)?.let { old ->
            if (old.subject != null && r.subject != null) old.subject != r.subject
            else old.name != null && r.name != null && old.name != r.name
        } ?: false
        val name = same ?: again.takeIf { !another } ?: AccountKey.next(provider, taken, now())
        val old = record(name)
        val key = keys.key(name)
        if (!write(r, name) || !keys.save(r.token, name)) {
            // As it was: what came is ended by whoever asked.
            if (old != null) write(old, name) else forget(name)
            if (key != null && keys.key(name) != key) keys.save(key, name)
            throw PhoneProviderError("This phone didn't keep the sign-in. Try again.")
        }
        Kept(name, again != null && name != again, old?.takeIf { it.live && it.token != r.token }, old == null && key != null && key != r.token)
    }

    /**
     * Ends `old`, which isn't used here any more, at its service. Null when there's nothing to end
     * or no way to ask; false when it couldn't be.
     */
    suspend fun revoke(old: SignInRecord?, provider: String, http: OkHttpClient): Boolean? {
        if (old == null || !old.live) return null
        return service(provider)?.revoke(old, http)
    }

    /**
     * The sign-in is over: its tokens go, the account stays to sign in to again. A renewal token that
     * may still be good at the service stays, to end it there with; not one it `refused`.
     */
    fun end(name: String, refused: Boolean = false) {
        record(name)?.let { r ->
            val keeps = r.spent && !refused
            write(r.copy(token = "", refresh = r.refresh.takeIf { keeps }, spent = keeps, profile = null, expires = null, ended = true), name)
        }
        keys.remove(name)
    }

    companion object {
        private const val PREFIX = "sign-in:"

        fun ended(provider: String): PhoneProviderError {
            val name = PhoneCatalog.provider(provider)?.name ?: "This service"
            return PhoneProviderError("Your $name sign-in has ended. Sign in again in Settings › ${ThisDevice.NAME} › $name.")
        }
    }
}

/**
 * The tokens of the sign-ins that renew, each renewed once at a time: a renewal token is good once,
 * so two at once could end the sign-in.
 */
class SignInTokens(
    private val signIns: SignIns, private val keys: PhoneKeys, private val http: OkHttpClient, private val scope: CoroutineScope,
    private val now: () -> Long = System::currentTimeMillis,
) {
    private val under = mutableMapOf<String, Deferred<String>>()

    /**
     * The token to send for the account `name`, renewed first when it's about to run out; null when
     * there's none. `refused`: the one the service just said no to.
     */
    suspend fun token(name: String, refused: String? = null): String? {
        val provider = AccountKey.base(name)
        val task = synchronized(under) {
            under[name] ?: run {
                val r = signIns.record(name)
                val service = signIns.service(provider)
                // A pasted key, or OpenRouter's: there's nothing to renew it with.
                if (r == null || service == null) return keys.key(name)?.takeIf { it != refused }
                if (r.ended) throw SignIns.ended(provider)
                val left = r.expires?.let { it - now() } ?: Long.MAX_VALUE
                if (r.token != refused && left > 120_000) return r.token
                val good = r.token != refused && left > 5_000
                if (r.refresh == null || r.spent) {
                    if (good) return r.token
                    signIns.end(name)
                    throw SignIns.ended(provider)
                }
                // Its own task: a turn that's stopped doesn't stop a renewal half way.
                scope.async(start = CoroutineStart.LAZY) {
                    try { renew(name, r, service, good) } finally { synchronized(under) { under.remove(name) } }
                }.also { under[name] = it }
            }
        }
        return task.await()
    }

    private suspend fun renew(name: String, r: SignInRecord, service: SignInService, good: Boolean): String {
        // Marked before it's sent: closed before the answer comes, the app doesn't send the same one
        // again when it's next opened.
        val sent = if (service.renewsOnce) r.copy(spent = true) else r
        // Signed out, or signed in to again, meanwhile.
        fun current(): String = signIns.record(name)?.takeIf { !it.ended }?.token ?: throw SignIns.ended(service.id)
        fun end(refused: Boolean) = signIns.whole { if (signIns.record(name) == sent) signIns.end(name, refused) }
        try {
            if (sent != r && !signIns.replace(r, sent, name)) return current()
            val new = service.renew(r, http)
            val kept = try { signIns.replace(sent, new, name) } catch (_: PhoneProviderError) { throw SignInFailure.Lost() }
            if (kept) return new.token
            // What came too late is ended too.
            service.revoke(new, http)
            return current()
        } catch (_: SignInFailure.Lost) {
            // The token in hand is used while it lasts.
            if (good && signIns.record(name) == sent) return r.token
            end(refused = false)
            return current()
        } catch (_: SignInFailure.Ended) {
            end(refused = true)
            return current()
        } catch (e: PhoneProviderError) {
            // Not taken: it can be sent again.
            if (sent != r) runCatching { signIns.replace(sent, r, name) }
            if (!good) throw e
            return r.token
        }
    }

    /** Waits for a renewal under way, so what's ended next is the sign-in as it is after it. */
    suspend fun settled(name: String) {
        val task = synchronized(under) { under[name] } ?: return
        try { task.await() } catch (_: PhoneProviderError) {}
    }

    /** The token Kilo reads an account with, as fresh as the one it runs on. */
    suspend fun profile(name: String): String? {
        token(name)
        return signIns.record(name)?.profile
    }
}

/** What a service says of the account a token is for; null when it says nothing. */
private suspend fun OkHttpClient.about(url: String, token: String): JsonObject? = try {
    parseObject(within(30).ask(Request.Builder().url(url).header("Authorization", "Bearer $token").build()).body)
} catch (_: IOException) { null }

// Hugging Face

class HuggingFaceSignIn(private val site: String = HuggingFace.SITE, private val now: () -> Long = System::currentTimeMillis) : SignInService {
    override val id = HuggingFace.ID
    override val name = "Hugging Face"

    override fun page(attempt: SignInAttempt): String = "$site/oauth/authorize".asUrl().newBuilder()
        .addQueryParameter("client_id", HuggingFace.CLIENT_ID)
        .addQueryParameter("redirect_uri", attempt.redirect)
        .addQueryParameter("response_type", "code")
        .addQueryParameter("scope", HuggingFace.SCOPES.joinToString(" "))
        .addQueryParameter("state", attempt.state)
        .addQueryParameter("code_challenge", Pkce.challenge(attempt.verifier))
        .addQueryParameter("code_challenge_method", "S256")
        .build().toString()

    override suspend fun finish(attempt: SignInAttempt, code: String, http: OkHttpClient): SignInRecord {
        val r = try {
            granted(http, "grant_type" to "authorization_code", "client_id" to HuggingFace.CLIENT_ID, "code" to code,
                "redirect_uri" to attempt.redirect, "code_verifier" to attempt.verifier)
        } catch (_: SignInFailure) {
            throw refused()
        }
        val who = http.about("$site/oauth/userinfo", r.token)
        return r.copy(name = who?.text("preferred_username") ?: who?.text("name"), subject = who?.text("sub"))
    }

    override suspend fun renew(record: SignInRecord, http: OkHttpClient): SignInRecord {
        val refresh = record.refresh ?: throw SignInFailure.Ended()
        val new = granted(http, "grant_type" to "refresh_token", "client_id" to HuggingFace.CLIENT_ID, "refresh_token" to refresh)
        return new.copy(refresh = new.refresh ?: refresh, name = record.name, subject = record.subject)
    }

    private suspend fun granted(http: OkHttpClient, vararg fields: Pair<String, String>): SignInRecord {
        val heard = try { http.within(30).ask(form("$site/oauth/token".asUrl(), fields.toList())) } catch (e: IOException) { throw unreached(e) }
        val o = parseObject(heard.body)
        val token = o?.text("access_token")
        if (heard.status != 200 || token.isNullOrEmpty()) {
            if (heard.status in listOf(400, 401, 403)) throw SignInFailure.Ended()
            throw unanswered(heard.status)
        }
        return SignInRecord(token = token, refresh = o.text("refresh_token"), expires = o.number("expires_in")?.let { now() + (it * 1000).toLong() })
    }
}

// Kilo

/**
 * Kilo's gateway (kilo.ai/docs/gateway/oauth): "no client secret and no app review step". Trek's
 * client is the metadata document on its site. A token lasts ten minutes; the renewal token changes
 * at each use. "Never retry a /token request after a lost response": showing one twice ends every
 * token of the sign-in.
 */
class KiloSignIn(
    /** Where its sign-in and its gateway are asked. Tests give their own. */
    private val issuer: String = ISSUER, private val gateway: String = GATEWAY, private val now: () -> Long = System::currentTimeMillis,
    /** Waits out the short pause Kilo asks for between two renewals, in seconds (tests don't). */
    private val pause: suspend (Double) -> Unit = { delay((it * 1000).toLong()) },
) : SignInService {
    override val id = "kilo"
    override val name = "Kilo"
    override val renewsOnce = true

    override fun page(attempt: SignInAttempt): String = "$issuer/authorize".asUrl().newBuilder()
        .addQueryParameter("response_type", "code")
        .addQueryParameter("client_id", HuggingFace.CLIENT_ID)
        .addQueryParameter("redirect_uri", attempt.redirect)
        .addQueryParameter("scope", "$RUN $READ")
        .addQueryParameter("resource", GATEWAY)
        .addQueryParameter("state", attempt.state)
        .addQueryParameter("code_challenge", Pkce.challenge(attempt.verifier))
        .addQueryParameter("code_challenge_method", "S256")
        .build().toString()

    override fun checks(callback: OAuthCallback): Boolean = callback["error"] != null || callback["iss"] == ISSUER

    override suspend fun finish(attempt: SignInAttempt, code: String, http: OkHttpClient): SignInRecord {
        val heard = try {
            http.within(30).ask(form("$issuer/token".asUrl(), listOf(
                "grant_type" to "authorization_code", "client_id" to HuggingFace.CLIENT_ID, "code" to code,
                "redirect_uri" to attempt.redirect, "code_verifier" to attempt.verifier,
            )))
        } catch (e: IOException) {
            // Never asked again with the same code: that would end the sign-in it may have made.
            throw unreached(e)
        }
        val r = record(heard.body).takeIf { heard.status == 200 } ?: throw if (heard.status in 400..499) refused() else unanswered(heard.status)
        // Whose account it is, and the organization it bills where one was chosen.
        val o = r.profile?.let { http.about("$gateway/api/v1/profile", it) }
        val a = o?.obj("account")
        val org = o?.obj("organization")
        val who = listOfNotNull(a?.text("email") ?: a?.text("name"), org?.text("name")).joinToString(" · ")
        val ids = listOfNotNull(a?.text("id"), org?.text("id")).joinToString("/")
        return r.copy(name = who.ifEmpty { null }, subject = ids.ifEmpty { null })
    }

    /** The tokens in an answer: one for each scope, told apart by it. */
    internal fun record(body: String): SignInRecord? {
        val o = parseObject(body) ?: return null
        val issued = o.objects("issued_tokens") ?: listOf(o)
        fun token(scope: String) = issued.firstOrNull { it.text("scope") == scope }
        val run = token(RUN)
        val access = run?.text("access_token")?.ifEmpty { null } ?: return null
        return SignInRecord(
            token = access, refresh = o.text("refresh_token"), expires = now() + ((run.number("expires_in") ?: 600.0) * 1000).toLong(),
            profile = token(READ)?.text("access_token"),
        )
    }

    override suspend fun renew(record: SignInRecord, http: OkHttpClient): SignInRecord {
        val refresh = record.refresh ?: throw SignInFailure.Ended()
        for (again in listOf(true, false)) {
            // A slow answer is waited for: one given up on can't be asked for again.
            val heard = try {
                http.within(60).afresh().ask(form("$issuer/token".asUrl(), listOf(
                    "grant_type" to "refresh_token", "client_id" to HuggingFace.CLIENT_ID, "refresh_token" to refresh,
                )))
            } catch (e: IOException) {
                throw if (e.neverSent) unreached(e) else SignInFailure.Lost()
            }
            when (heard.status) {
                200 -> {
                    val new = record(heard.body) ?: throw SignInFailure.Lost()
                    return new.copy(refresh = new.refresh ?: refresh, name = record.name, subject = record.subject, profile = new.profile ?: record.profile)
                }
                // Too soon after the last: the renewal token is still good, says Kilo.
                429 -> if (again) pause((heard.retryAfter ?: 30.0).coerceIn(0.0, 60.0))
                408, in 500..599 -> throw SignInFailure.Lost()
                400, 401, 403 -> throw SignInFailure.Ended()
                else -> throw unanswered(heard.status)
            }
        }
        throw PhoneProviderError("Kilo couldn't renew your sign-in just now. Try again in a minute.")
    }

    override suspend fun revoke(record: SignInRecord, http: OkHttpClient): Boolean {
        val refresh = record.refresh ?: return false
        return ends(http, "$issuer/revoke", "token" to refresh, "token_type_hint" to "refresh_token", "client_id" to HuggingFace.CLIENT_ID)
    }

    companion object {
        const val ISSUER = "https://uts.kiloapps.io"
        const val GATEWAY = "https://ai-gateway.kilo.ai"
        const val RUN = "kilo-gateway:inference"
        const val READ = "kilo-gateway:profile.read"
    }
}

// NanoGPT

/**
 * NanoGPT's sign-in for local apps (docs.nano-gpt.com, "OAuth PKCE"): the user approves on its page,
 * with a spending cap if they like, and Trek gets a key of its own.
 */
class NanoGPTSignIn(private val site: String = SITE) : SignInService {
    override val id = "nanogpt"
    override val name = "NanoGPT"

    override fun page(attempt: SignInAttempt): String = "$site/auth".asUrl().newBuilder()
        .addQueryParameter("callback_url", attempt.redirect)
        .addQueryParameter("code_challenge", Pkce.challenge(attempt.verifier))
        .addQueryParameter("code_challenge_method", "S256")
        .addQueryParameter("scope", "api.use models.read balance.read")
        .addQueryParameter("state", attempt.state)
        .addQueryParameter("client_name", "Trek")
        .build().toString()

    override suspend fun finish(attempt: SignInAttempt, code: String, http: OkHttpClient): SignInRecord {
        val fields = buildJsonObject { put("grant_type", "authorization_code"); put("code", code); put("code_verifier", attempt.verifier) }
        val heard = try { http.within(30).ask(Request.Builder().url("$site/api/v1/auth/keys").post(fields.body().once()).build()) } catch (e: IOException) {
            throw unreached(e)
        }
        val o = parseObject(heard.body)
        val key = o?.text("key")
        if (heard.status != 200 || key.isNullOrEmpty()) throw if (heard.status in 400..499) refused() else unanswered(heard.status)
        return SignInRecord(token = key, client = o.text("client_id"))
    }

    override suspend fun revoke(record: SignInRecord, http: OkHttpClient): Boolean = ends(
        http, "$site/oauth/revoke",
        *listOfNotNull("token" to record.token, "token_type_hint" to "access_token", record.client?.let { "client_id" to it }).toTypedArray(),
    )

    companion object { const val SITE = "https://nano-gpt.com" }
}

private suspend fun ends(http: OkHttpClient, url: String, vararg fields: Pair<String, String>): Boolean =
    try { http.within(30).ask(form(url.asUrl(), fields.toList())).status == 200 } catch (_: IOException) { false }
