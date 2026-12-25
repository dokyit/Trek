package dev.trek.mobile.phone

import dev.trek.mobile.model.ModelNaming
import dev.trek.mobile.model.Prefs
import dev.trek.mobile.net.OAuthCallback
import dev.trek.mobile.proto.ModelOption
import java.io.IOException
import java.time.Instant
import java.util.UUID
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import okhttp3.HttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request

// ChatGPT plan usage for open-source apps (docs/PHONE_STANDALONE.md, "ChatGPT plans"). The user
// signs in with their own ChatGPT account in the browser, OpenAI registers this phone's Trek as a
// client of that account (no partner key, no secret), and turns run on the user's own plan.

/** Where OpenAI's sign-in and API are. Tests point it at a stand-in. */
data class ChatGPTEndpoints(val issuer: String, val authorize: String, val token: String, val revoke: String, val keys: String, val api: String) {
    companion object {
        val OPENAI = ChatGPTEndpoints(
            issuer = "https://auth.openai.com",
            authorize = "https://auth.openai.com/api/accounts/authorize",
            token = "https://auth.openai.com/api/accounts/oauth/token",
            revoke = "https://auth.openai.com/api/accounts/oauth/revoke",
            keys = "https://auth.openai.com/.well-known/jwks.json",
            api = "https://api.openai.com/v1",
        )
        /** ChatGPT settings › Usage: what's left, and this app's own limit. */
        const val USAGE = "https://chatgpt.com/settings/usage"
        /** The API every token is for, whatever server the calls go to. */
        const val RESOURCE = "https://api.openai.com/v1"
    }
}

/**
 * One ChatGPT account signed in here: the client OpenAI issued for it, who it is, its tokens.
 * Signed out, its tokens are gone and the rest stays, so signing in again is the same client.
 */
@Serializable
data class ChatGPTAccount(
    /** The client id OpenAI issued: this registration's identity. */
    val clientID: String,
    /** The ID token's `sub`. */
    val subject: String,
    val email: String? = null,
    val name: String? = null,
    /** Kept to tell OpenAI which account a later sign-in is for. */
    val idToken: String? = null,
    val accessToken: String? = null,
    val refreshToken: String? = null,
    /** In milliseconds, as every time here. */
    val expires: Long? = null,
    /** OpenAI doesn't renew before this. */
    val refreshAfter: Long? = null,
    val scopes: List<String> = emptyList(),
) {
    val id: String get() = clientID
    val signedIn: Boolean get() = accessToken != null
    /** The user let Trek use their plan (a sign-in alone doesn't). */
    val usesPlan: Boolean get() = PLAN_SCOPE in scopes
    /** Turns can run on it. */
    val ready: Boolean get() = signedIn && usesPlan

    fun withoutTokens() = copy(idToken = null, accessToken = null, refreshToken = null, expires = null, refreshAfter = null, scopes = emptyList())

    /**
     * The account as lists show it: its email or name, and the end of its client id where another
     * account here has the same (one person's account in two workspaces).
     */
    fun label(all: List<ChatGPTAccount>): String {
        // As the other services' unnamed ones: "ChatGPT", or "ChatGPT 2" where there are several.
        val plain = email ?: name ?: return all.map { it.id }.sorted().indexOf(id).let { if (all.size > 1 && it >= 0) "ChatGPT ${it + 1}" else "ChatGPT" }
        return if (all.any { it.id != id && (it.email ?: it.name) == plain }) "$plain · ${clientID.takeLast(4)}" else plain
    }

    // Never in a log by accident.
    override fun toString() = "ChatGPTAccount"

    companion object { const val PLAN_SCOPE = "chatgpt.tokens.use.direct" }
}

/** The accounts kept on this phone, sealed; which one is in use; and this phone's id. */
class ChatGPTVault(private val box: SealedBox, private val prefs: Prefs) {
    fun accounts(): List<ChatGPTAccount> = box.names(ACCOUNT).mapNotNull { box.readAs<ChatGPTAccount>(it) }
    fun account(id: String): ChatGPTAccount? = box.readAs(ACCOUNT + id)
    fun save(a: ChatGPTAccount): Boolean = box.writeAs(ACCOUNT + a.id, a)
    @Synchronized
    fun forget(id: String): Boolean = box.remove(ACCOUNT + id)

    /** Which account is in use isn't a secret. */
    private val picked: String? get() = prefs.string(ACTIVE)

    /**
     * The id of the account chosen, whether or not it can run now; before any was, the one there is.
     * Null when the one chosen is gone: nothing is put on another in its place.
     */
    fun chosen(): String? {
        val id = picked ?: return active()?.id ?: last()?.id
        return id.takeIf { account(it) != null }
    }

    /** `id` was signed in to: new threads use it only when nothing else can take them. */
    fun settle(id: String) {
        // Said from the first on: which one is used never hangs on the order they're listed in.
        if (picked == null) setActive(accounts().firstOrNull { it.ready && it.id != id }?.id ?: id)
        else if (active() == null) setActive(id)
    }

    fun setActive(id: String) = prefs.set(ACTIVE, id)

    /**
     * The account turns run on: the one last signed in to or chosen, while it can. When it can't,
     * none: another account's plan is never spent without the user saying so.
     */
    fun active(): ChatGPTAccount? {
        val able = accounts().filter { it.ready }
        val id = picked ?: return able.firstOrNull()
        return able.firstOrNull { it.id == id }
    }

    /** The account Continue with ChatGPT signs in to again: the last one used, else any kept. */
    fun last(): ChatGPTAccount? = accounts().let { all -> all.firstOrNull { it.id == picked } ?: all.firstOrNull() }

    /**
     * This phone's `ext_agent_host_id`: made once, before the first sign-in, then the same for every
     * account and sign-in. It says nothing about the user. Null when it couldn't be kept: nothing is
     * registered under an id that wouldn't be there next time.
     */
    @Synchronized
    fun hostID(): String? = box.read(HOST) ?: "urn:uuid:${UUID.randomUUID()}".takeIf { box.write(HOST, it) }

    /**
     * A client id OpenAI issued in a sign-in that didn't finish: the next try uses it rather than
     * registering Trek once more.
     */
    var pending: String?
        get() = box.read(PENDING)
        set(value) { box.write(PENDING, value) }

    private companion object {
        const val ACCOUNT = "chatgpt.account:"
        const val HOST = "chatgpt.host"
        const val PENDING = "chatgpt.pending"
        const val ACTIVE = "chatgpt.active"
    }
}

/** The sign-in itself (OAuth with PKCE, a public client), one attempt at a time. */
class ChatGPTSignIn(
    /** The account it must come back as (signing in to one again). */
    val account: ChatGPTAccount?, pending: String?, private val hostID: String,
    /** Ask OpenAI to show the permission screen: only when the user turns plan use on. */
    private val consent: Boolean = false,
) {
    /** The client id this attempt asks with: [FIRST_TIME], or one OpenAI issued before. */
    val clientID: String = account?.clientID ?: pending ?: FIRST_TIME
    val verifier = Pkce.random(48)
    val state = Pkce.random(24)
    val nonce = Pkce.random(24)
    /** Set once the listener has its port. */
    var redirect = ""
        private set

    fun url(endpoints: ChatGPTEndpoints, port: Int): String {
        redirect = "http://127.0.0.1:$port$CALLBACK_PATH"
        val fields = listOfNotNull(
            "client_id" to clientID, "ext_agent_host_id" to hostID, "response_type" to "code", "redirect_uri" to redirect,
            "scope" to SCOPES.joinToString(" "), "resource" to ChatGPTEndpoints.RESOURCE, "state" to state, "nonce" to nonce,
            "code_challenge_method" to "S256", "code_challenge" to Pkce.challenge(verifier),
            if (clientID == FIRST_TIME) "agent_name_hint" to "Trek" else null,
            account?.idToken?.let { "id_token_hint" to it }, account?.email?.let { "login_hint" to it }, if (consent) "prompt" to "consent" else null,
        )
        return endpoints.authorize.asUrl().newBuilder().apply { fields.forEach { (k, v) -> addQueryParameter(k, v) } }.build().toString()
    }

    /** What the callback brought: the code, and the client id it's for. */
    fun read(callback: HttpUrl): Pair<String, String> {
        val values = OAuthCallback(callback)
        if (values["state"] != state) throw PhoneProviderError("That answer was for another sign-in. Try again.")
        values["error"]?.let {
            if (it == "access_denied") throw Declined()
            throw PhoneProviderError("ChatGPT didn't finish the sign-in. ${values["error_description"] ?: "Try again."}")
        }
        val issued = values["client_id"]
        if (clientID == FIRST_TIME) {
            if (issued == null || issued == FIRST_TIME) throw PhoneProviderError("ChatGPT didn't finish setting Trek up. Try again.")
        } else if (issued != null && issued != clientID) {
            throw PhoneProviderError("ChatGPT answered for another account. Nothing was changed.")
        }
        val code = values["code"] ?: throw PhoneProviderError("ChatGPT didn't finish the sign-in. Try again.")
        return code to (issued ?: clientID)
    }

    /** The user said no on OpenAI's page: nothing to report but that. */
    class Declined : Exception()

    companion object {
        const val CALLBACK_PATH = "/auth/callback"
        const val FIRST_TIME = "dynamic_agent_client"
        val SCOPES = listOf("openid", "profile", "email", "offline_access", "resource.invoke", ChatGPTAccount.PLAN_SCOPE)
    }
}

/** What OpenAI's token endpoint answers. */
internal class ChatGPTTokens(
    val access: String, val refresh: String?, val id: String?, val expires: Long, val refreshAfter: Long?,
    /** Null: not said, so as granted before. */
    val scopes: List<String>?,
) {
    companion object {
        fun of(body: String, now: Long): ChatGPTTokens? {
            val o = parseObject(body) ?: return null
            val access = o.text("access_token")?.ifEmpty { null } ?: return null
            return ChatGPTTokens(
                access, o.text("refresh_token")?.ifEmpty { null }, o.text("id_token")?.ifEmpty { null },
                expires = now + ((o.number("expires_in") ?: 3600.0) * 1000).toLong(),
                refreshAfter = o.number("earliest_refresh_at")?.let { (it * 1000).toLong() }
                    ?: o.text("earliest_refresh_at")?.let { runCatching { Instant.parse(it).toEpochMilli() }.getOrNull() },
                scopes = o.text("scope")?.split(' ')?.filter { it.isNotEmpty() },
            )
        }
    }
}

/**
 * Signing in, keeping the token fresh, and signing out. One at a time for each account: a refresh
 * token is good once, so two refreshes at once would sign the user out.
 */
class ChatGPTService(
    val vault: ChatGPTVault, private val http: OkHttpClient, private val scope: CoroutineScope,
    val endpoints: ChatGPTEndpoints = ChatGPTEndpoints.OPENAI,
    private val now: () -> Long = System::currentTimeMillis,
    /** Waits, in seconds (tests don't). */
    private val pause: suspend (Int) -> Unit = { delay(it * 1000L) },
    /** An account ended by itself: the lists of them, and of the phone's agents, change. */
    private val changed: () -> Unit = {},
) {
    private val refreshing = mutableMapOf<String, Deferred<String>>()
    /** How often each account was signed out of (under the vault's lock): a sign-in that was ending meanwhile stays out. */
    private val signOuts = mutableMapOf<String, Int>()

    /**
     * Ends `attempt` with the callback it got: the code for tokens, the ID token checked, the account
     * saved. An account already here changes only once everything has been checked.
     */
    suspend fun finish(attempt: ChatGPTSignIn, callback: HttpUrl): ChatGPTAccount {
        val (code, clientID) = attempt.read(callback)
        val outs = synchronized(vault) { signOuts[clientID] }
        // Kept before the exchange: if that fails, the next try is the same client.
        if (attempt.account == null) vault.pending = clientID
        val heard = post(
            endpoints.token, "grant_type" to "authorization_code", "client_id" to clientID, "code" to code,
            "code_verifier" to attempt.verifier, "redirect_uri" to attempt.redirect, "resource" to ChatGPTEndpoints.RESOURCE,
        )
        val tokens = if (heard.status == 200) ChatGPTTokens.of(heard.body, now()) else null
        if (tokens == null) {
            if (errorCode(heard.body) == "invalid_client") {
                vault.pending = null
                attempt.account?.let { unknown(it.id) }
            }
            throw PhoneProviderError("ChatGPT didn't accept the sign-in (${heard.status}). Try again.")
        }
        val idToken = tokens.id ?: throw PhoneProviderError("ChatGPT didn't say whose account this is. Try again.")
        val who = try {
            val keys = http.within(30).ask(Request.Builder().url(endpoints.keys).build())
            if (keys.status != 200) throw PhoneProviderError("ChatGPT's sign-in couldn't be checked. Try again in a moment.")
            IdToken.verify(idToken, keys.body, endpoints.issuer, clientID, attempt.nonce, now())
        } catch (e: IOException) {
            throw PhoneProviderError("ChatGPT's sign-in couldn't be checked: ${e.words()}")
        } catch (_: IdToken.Refused) {
            throw PhoneProviderError("ChatGPT's answer didn't check out, so Trek didn't use it. Check this ${ThisDevice.NOUN}'s date and time, then try again.")
        }
        if (attempt.account != null && attempt.account.subject != who.subject) {
            throw PhoneProviderError("You signed in to another ChatGPT account. To use that one, choose Use a different account.")
        }
        val account = ChatGPTAccount(
            clientID, who.subject, who.email ?: attempt.account?.email, who.name ?: attempt.account?.name,
            idToken, tokens.access, tokens.refresh, tokens.expires, tokens.refreshAfter, tokens.scopes.orEmpty(),
        )
        val refused = synchronized(vault) {
            when {
                attempt.account != null && vault.account(account.id) == null -> "That account was removed, so nothing was changed."
                signOuts[clientID] != outs -> "You signed out of that account, so it stays signed out."
                else -> {
                    if (!vault.save(account)) throw PhoneProviderError("This phone didn't keep the sign-in. Try again.")
                    vault.pending = null
                    vault.settle(account.id)
                    return account
                }
            }
        }
        // Removed while its page was open, or signed out of since: it isn't brought back, and what
        // came is ended, outside the vault's lock.
        val told = tokens.refresh?.let { revoke(it, clientID) } ?: true
        throw PhoneProviderError(if (told) refused else "$refused ChatGPT couldn't be told, so also disconnect Trek in ChatGPT's settings.")
    }

    /**
     * A token for `id` that's good now, renewed first when it's about to run out. `refused`: the one
     * OpenAI just said no to, so it's renewed whatever its date says.
     */
    suspend fun token(id: String, refused: String? = null): String {
        val task = synchronized(refreshing) {
            refreshing[id] ?: run {
                val a = vault.account(id)
                val access = a?.accessToken ?: throw signedOut()
                val left = (a.expires ?: 0) - now()
                if (access != refused) {
                    if (left > 120_000) return access
                    // Not yet, says OpenAI, and it still works.
                    if (left > 5_000 && a.refreshAfter != null && a.refreshAfter > now()) return access
                }
                val refresh = a.refreshToken
                if (refresh == null) {
                    if (left > 5_000 && access != refused) return access
                    expire(a)
                    throw signedOut()
                }
                // Its own task: a turn that's stopped doesn't stop a renewal half way, which would lose
                // the new refresh token and sign the user out.
                scope.async(start = CoroutineStart.LAZY) {
                    try {
                        renew(a, refresh)
                    } catch (e: PhoneProviderError) {
                        // Renewed ahead of time, and that failed: the one in hand is good for a little yet.
                        if (access == refused || left <= 5_000 || vault.account(id)?.accessToken != access) throw e
                        access
                    } finally {
                        synchronized(refreshing) { refreshing.remove(id) }
                    }
                }.also { refreshing[id] = it }
            }
        }
        return task.await()
    }

    private suspend fun renew(a: ChatGPTAccount, refresh: String): String {
        val heard = post(endpoints.token, "grant_type" to "refresh_token", "client_id" to a.clientID, "refresh_token" to refresh, "resource" to ChatGPTEndpoints.RESOURCE)
        val t = if (heard.status == 200) ChatGPTTokens.of(heard.body, now()) else null
        // The account as it is now: it may have been signed out meanwhile.
        val current = vault.account(a.id)
        if (current?.refreshToken != refresh) {
            // Signed out: the token that came too late to be ended with the rest is ended here.
            if (current?.signedIn != true) t?.refresh?.let { revoke(it, a.clientID) }
            throw signedOut()
        }
        if (t == null) {
            when (errorCode(heard.body)) {
                in UNUSABLE -> { expire(current); throw signedOut() }
                "invalid_client" -> { unknown(a.id); throw signedOut() }
            }
            throw PhoneProviderError("ChatGPT couldn't renew your sign-in just now (${heard.status}). Try again in a moment.")
        }
        // A new ID token here has no nonce to check, so the one checked at sign-in stays.
        val fresh = current.copy(
            accessToken = t.access, expires = t.expires, refreshAfter = t.refreshAfter, refreshToken = t.refresh ?: current.refreshToken, scopes = t.scopes ?: current.scopes,
        )
        // Only over the sign-in it renewed: another may have been finished this moment.
        if (!synchronized(vault) { if (vault.account(a.id)?.refreshToken != refresh) throw signedOut() else vault.save(fresh) }) throw PhoneProviderError("This phone didn't keep the renewed ChatGPT sign-in. Try again.")
        return t.access
    }

    /** The tokens don't work any more: gone, the account kept to sign in to again. */
    private fun expire(a: ChatGPTAccount) {
        vault.save(a.withoutTokens())
        changed()
    }

    /**
     * OpenAI doesn't know the client id any more, so no sign-in with it can work: the account goes, and
     * the next sign-in registers Trek anew.
     */
    private fun unknown(id: String) {
        vault.forget(id)
        changed()
    }

    /**
     * Clears the tokens here, so nothing more is asked with them, then ends the session at OpenAI.
     * False when OpenAI couldn't be told.
     */
    suspend fun signOut(id: String): Boolean = scope.async {
        synchronized(refreshing) { refreshing[id] }?.let { runCatching { it.await() } }
        val a = synchronized(vault) {
            val current = vault.account(id) ?: return@async true
            if (!vault.save(current.withoutTokens()))
                throw PhoneProviderError("This phone couldn't sign out of ChatGPT. Try again.")
            signOuts[id] = (signOuts[id] ?: 0) + 1
            current
        }
        a.refreshToken?.let { revoke(it, a.clientID) } ?: true
    }.await()

    private suspend fun revoke(refresh: String, clientID: String): Boolean {
        for (wait in listOf(0, 1, 3)) {
            if (wait > 0) pause(wait)
            val heard = try {
                post(endpoints.revoke, "token" to refresh, "token_type_hint" to "refresh_token", "client_id" to clientID)
            } catch (_: PhoneProviderError) { continue }
            // A 5xx may pass; anything else is its answer.
            if (heard.status < 500) return heard.status == 200
        }
        return false
    }

    /** The models the account may use, as OpenAI lists them. */
    suspend fun models(id: String): List<ModelOption> {
        suspend fun ask(token: String) = try {
            http.within(30).ask(Request.Builder().url("${endpoints.api}/models").header("Authorization", "Bearer $token").build())
        } catch (e: IOException) {
            throw PhoneProviderError("ChatGPT couldn't be reached: ${e.words()}")
        }
        val token = token(id)
        var heard = ask(token)
        if (heard.status == 401) heard = ask(token(id, refused = token))
        if (heard.status != 200) throw ResponsesProvider.failure(heard.status, heard.body)
        return models(heard.body)
    }

    private suspend fun post(url: String, vararg fields: Pair<String, String>): Heard = try {
        http.within(30).ask(form(url.asUrl(), fields.toList()))
    } catch (e: IOException) {
        throw PhoneProviderError("ChatGPT couldn't be reached: ${e.words()}")
    }

    companion object {
        /** The codes that mean the refresh token is finished. */
        private val UNUSABLE = setOf(
            "invalid_grant", "invalid_refresh_token", "token_expired", "refresh_token_expired", "refresh_token_invalidated", "refresh_token_reused",
        )

        fun signedOut() = PhoneProviderError("Your ChatGPT sign-in has ended. Sign in again in Settings › ${ThisDevice.NAME} › ChatGPT.")

        /** Those meant to be shown, in OpenAI's order, by the names it gives them. */
        fun models(body: String): List<ModelOption> = parseObject(body)?.objects("models").orEmpty()
            .filter { it.text("visibility") == "list" && !it.text("slug").isNullOrEmpty() }.distinctBy { it.text("slug") }
            .map { m ->
                val slug = m.text("slug").orEmpty()
                ModelOption(slug, m.text("display_name")?.ifEmpty { null } ?: ModelNaming.display(slug), efforts(m))
            }

        /** The efforts a model takes, where its entry says; none (and none sent) where it doesn't. */
        private fun efforts(m: JsonObject): List<String> {
            val raw = (m["supported_reasoning_levels"] ?: m["supported_reasoning_efforts"]) as? JsonArray ?: return emptyList()
            val said = raw.mapNotNull { it.text() ?: (it as? JsonObject)?.text("effort") }
            return PhoneCatalog.ALL_EFFORTS.filter { it in said }
        }

        /** `{"error":"invalid_grant"}` or `{"error":{"code":…}}`. */
        internal fun errorCode(body: String): String? = parseObject(body)?.let { it.text("error") ?: it.obj("error")?.text("code") ?: it.text("code") }
    }
}
