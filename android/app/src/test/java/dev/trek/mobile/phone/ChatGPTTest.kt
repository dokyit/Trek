package dev.trek.mobile.phone

import dev.trek.mobile.model.MapPrefs
import dev.trek.mobile.net.LoopbackListener
import dev.trek.mobile.net.LoopbackSignIn
import dev.trek.mobile.net.OAuthCallback
import java.math.BigInteger
import java.security.KeyPairGenerator
import java.security.Signature
import java.security.interfaces.RSAPublicKey
import java.util.Base64
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.toList
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The user's ChatGPT plan on the phone, as the iPhone's ChatGPTTests: the sign-in's address and
 * answer, the ID token's checks, tokens renewed once at a time, signing out, and the Responses
 * wire. Every token and key is made here as the test runs.
 */
class ChatGPTTest {
    @Test fun signOutCanBeRetriedAfterAVaultWriteFails() = timed {
        val prefs = MapPrefs()
        val file = java.io.File(folder(), "vault")
        val vault = ChatGPTVault(box(file), prefs)
        val a = account()
        assertTrue(vault.save(a))
        val blocked = java.io.File(file.parentFile, "vault.tmp")
        assertTrue(blocked.mkdir())
        Web { says("") }.use { web ->
            val accounts = ChatGPTAccounts(service(web, vault), prefs, PhoneModelLists(prefs), AccountLabels(prefs),
                PhoneLimits(prefs), PhoneTally(prefs)) {}
            accounts.reload()
            accounts.signOut(a)
            assertTrue(accounts.state.value.note.orEmpty().contains("Try again"))
            assertTrue(accounts.state.value.leaving.isEmpty())
            assertTrue(accounts.state.value.signedIn.single().id == a.id)
            assertTrue(web.asked.isEmpty())
            assertTrue(blocked.delete())
            accounts.signOut(a)
            assertNull(accounts.state.value.note)
            assertTrue(accounts.state.value.signedIn.isEmpty())
            assertEquals(1, web.asked.size)
            assertFalse(ChatGPTVault(box(file), prefs).account(a.id)!!.signedIn)
        }
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    @After fun stop() = scope.cancel()
    private val http = OkHttpClient().forProviders()

    private fun endpoints(base: String) = ChatGPTEndpoints(base, "$base/authorize", "$base/token", "$base/revoke", "$base/jwks", "$base/v1")
    private fun vault() = ChatGPTVault(box(), MapPrefs())
    private fun service(web: Web, vault: ChatGPTVault) = ChatGPTService(vault, http, scope, endpoints(web.base), pause = {})

    /** `expires`: seconds from now. */
    private fun account(expires: Int = 3600, plan: Boolean = true, id: String = made("client")) = ChatGPTAccount(
        id, "user-1", "ada@example.com", idToken = made("id"), accessToken = made("access"), refreshToken = made("refresh"),
        expires = System.currentTimeMillis() + expires * 1000L, scopes = if (plan) ChatGPTSignIn.SCOPES else listOf("openid"),
    )

    // The address

    @Test fun theFirstSignInRegistersThisPhonesTrekAndCarriesWhatOpenAIAsks() {
        val a = ChatGPTSignIn(null, null, "urn:uuid:test")
        val page = a.url(ChatGPTEndpoints.OPENAI, 49_152)
        assertTrue(page.startsWith("https://auth.openai.com/api/accounts/authorize?"))
        val url = page.toHttpUrl()
        fun q(name: String) = url.queryParameter(name)
        assertTrue(q("client_id") == "dynamic_agent_client" && q("agent_name_hint") == "Trek" && q("ext_agent_host_id") == "urn:uuid:test")
        assertEquals("only the port may change", "http://127.0.0.1:49152/auth/callback", q("redirect_uri"))
        assertEquals("openid profile email offline_access resource.invoke chatgpt.tokens.use.direct", q("scope"))
        assertTrue(q("resource") == "https://api.openai.com/v1" && q("response_type") == "code")
        assertTrue(q("code_challenge_method") == "S256" && q("code_challenge") == Pkce.challenge(a.verifier))
        assertTrue(q("state") == a.state && q("nonce") == a.nonce && a.state != a.nonce)
        assertNull("consent is asked for again only when the user turns plan use on", q("prompt"))
        assertFalse("the verifier never goes in an address", page.contains(a.verifier))
    }

    @Test fun signingInAgainIsTheSameClientAndSaysWhichAccount() {
        val account = account().copy(email = "ada+trek@example.com")
        val page = ChatGPTSignIn(account, "ignored", "urn:uuid:test", consent = true).url(ChatGPTEndpoints.OPENAI, 1)
        assertTrue(page.contains("client_id=${account.clientID}") && !page.contains("agent_name_hint"))
        assertTrue("a plus isn't a space", page.contains("login_hint=ada%2Btrek@example.com") || page.contains("login_hint=ada%2Btrek%40example.com"))
        assertTrue(page.contains("id_token_hint=") && page.contains("prompt=consent"))
        // A registration that didn't finish is used again rather than made twice.
        assertEquals("issued-before", ChatGPTSignIn(null, "issued-before", "x").clientID)
    }

    @Test fun theCallbackCountsOnlyForThisAttempt() {
        val a = ChatGPTSignIn(null, null, "x")
        fun back(q: String) = "http://127.0.0.1:1/auth/callback?$q".toHttpUrl()
        assertEquals("c" to "issued", a.read(back("code=c&state=${a.state}&client_id=issued")))
        fails<PhoneProviderError> { a.read(back("code=c&state=other&client_id=issued")) }
        fails<PhoneProviderError> { a.read(back("code=c&state=${a.state}")) }
        fails<PhoneProviderError> { a.read(back("code=c&state=${a.state}&client_id=dynamic_agent_client")) }
        fails<ChatGPTSignIn.Declined> { a.read(back("error=access_denied&state=${a.state}")) }
        val again = ChatGPTSignIn(account(id = "mine"), null, "x")
        fails<PhoneProviderError> { again.read(back("code=c&state=${again.state}&client_id=someone-elses")) }
    }

    @Test fun thePhonesIdIsMadeOnceAndKept() {
        val v = vault()
        val id = v.hostID()
        assertTrue(id!!.startsWith("urn:uuid:"))
        assertEquals(id, v.hostID())
        assertNotEquals(id, vault().hostID())
    }

    // The ID token

    /** An issuer made for one test: its key, and tokens it signs. */
    private class Issuer {
        private val pair = KeyPairGenerator.getInstance("RSA").apply { initialize(2048) }.generateKeyPair()
        val keys: String = (pair.public as RSAPublicKey).let { k ->
            json("keys" to listOf(json("kty" to "RSA", "kid" to "k1", "n" to base64url(k.modulus), "e" to base64url(k.publicExponent)))).toString()
        }

        fun token(claims: JsonObject, header: JsonObject = json("alg" to "RS256", "kid" to "k1")): String {
            val head = "${base64url(header)}.${base64url(claims)}"
            val signed = Signature.getInstance("SHA256withRSA").run {
                initSign(pair.private)
                update(head.toByteArray())
                sign()
            }
            return "$head.${base64url(signed)}"
        }
    }

    private fun claims(change: Map<String, Any?> = emptyMap(), issuer: String = ISSUER): JsonObject {
        val now = System.currentTimeMillis() / 1000
        val all = mapOf(
            "iss" to issuer, "aud" to "client", "sub" to "user-1", "nonce" to "n", "email" to "ada@example.com", "iat" to now, "exp" to now + 600,
        ) + change
        return json(*all.filterValues { it != null }.toList().toTypedArray())
    }

    @Test fun anIdTokenIsReadOnlyWhenEverythingAboutItChecksOut() {
        val issuer = Issuer()
        fun read(token: String, keys: String = issuer.keys) = IdToken.verify(token, keys, ISSUER, "client", "n")
        fun refused(why: String, token: String, keys: String = issuer.keys) = assertEquals(why, fails<IdToken.Refused> { read(token, keys) }.why)
        val good = issuer.token(claims())
        assertEquals(IdToken("user-1", "ada@example.com", null), read(good))
        assertEquals("user-1", read(issuer.token(claims(mapOf("aud" to listOf("client", "other"), "azp" to "client")))).subject)

        val now = System.currentTimeMillis() / 1000
        val wrong: List<Pair<String, Map<String, Any?>>> = listOf(
            "issuer" to mapOf("iss" to "https://elsewhere.example"), "audience" to mapOf("aud" to "another"),
            "audience" to mapOf("aud" to listOf("client", "other")), "audience" to mapOf("azp" to "another"),
            "expired" to mapOf("exp" to now - 120), "not yet valid" to mapOf("iat" to now + 600),
            "nonce" to mapOf("nonce" to "another"), "nonce" to mapOf("nonce" to null), "subject" to mapOf("sub" to ""),
        )
        for ((why, change) in wrong) refused(why, issuer.token(claims(change)))
        // Another's key, words changed after signing, and the algorithms that sign nothing.
        refused("signature", good, Issuer().keys)
        val parts = good.split('.')
        refused("signature", "${parts[0]}.${base64url(claims(mapOf("sub" to "someone-else")))}.${parts[2]}")
        for (alg in listOf("none", "HS256")) refused("algorithm", issuer.token(claims(), json("alg" to alg, "kid" to "k1")))
        refused("unknown key", issuer.token(claims(), json("alg" to "RS256", "kid" to "k2")))
    }

    // Signing in

    @Test fun aSignInIsKeptOnlyOnceItsChecked() = timed {
        val vault = vault()
        val issuer = Issuer()
        val access = made("access")
        val attempt = ChatGPTSignIn(null, null, "x")
        Web { says("", 500) }.use { web ->
            attempt.url(endpoints(web.base), 9)
            val good = issuer.token(claims(mapOf("aud" to "issued", "nonce" to attempt.nonce), web.base))
            val forged = issuer.token(claims(mapOf("aud" to "issued", "nonce" to "another"), web.base))
            fun serve(idToken: String) {
                val tokens = json("access_token" to access, "refresh_token" to "r1", "id_token" to idToken, "expires_in" to 3600, "scope" to ChatGPTSignIn.SCOPES.joinToString(" "))
                web.answer = { if (it.path == "/jwks") says(issuer.keys) else says(tokens.toString()) }
            }
            val callback = "${attempt.redirect}?code=c&state=${attempt.state}&client_id=issued".toHttpUrl()
            val service = service(web, vault)
            serve(forged)
            fails<PhoneProviderError> { service.finish(attempt, callback) }
            assertTrue("nothing kept but the client to try again as", vault.accounts().isEmpty() && vault.pending == "issued")
            serve(good)
            val a = service.finish(attempt, callback)
            assertTrue(a.ready && a.email == "ada@example.com" && vault.active()?.id == "issued" && vault.pending == null)
            val posted = web.asked.filter { it.path == "/token" }.map { it.form }
            assertEquals(2, posted.size)
            for (form in posted) {
                assertTrue(form["client_id"] == "issued" && form["code"] == "c" && form["code_verifier"] == attempt.verifier)
                assertTrue(form["redirect_uri"] == attempt.redirect && form["resource"] == ChatGPTEndpoints.RESOURCE && "client_secret" !in form)
            }

            // Signing in again as somebody else changes nothing.
            val again = ChatGPTSignIn(a, null, "x")
            again.url(endpoints(web.base), 9)
            val other = issuer.token(claims(mapOf("aud" to "issued", "nonce" to again.nonce, "sub" to "user-2"), web.base))
            web.answer = { if (it.path == "/jwks") says(issuer.keys) else says(json("access_token" to "another", "id_token" to other, "expires_in" to 60).toString()) }
            fails<PhoneProviderError> { service.finish(again, "${again.redirect}?code=c&state=${again.state}".toHttpUrl()) }
            assertEquals(access, vault.account("issued")?.accessToken)
        }
    }

    @Test fun aLateSignInCannotBringBackARemovedChatGPTAccount() = timed {
        val vault = vault()
        val issuer = Issuer()
        val prefs = MapPrefs()
        Web { says("", 500) }.use { web ->
            val service = service(web, vault)
            val accounts = ChatGPTAccounts(service, prefs, PhoneModelLists(prefs), AccountLabels(prefs), PhoneLimits(prefs), PhoneTally(prefs)) {}
            for (remove in listOf(false, true)) {
                val a = account().withoutTokens()
                assertTrue(vault.save(a))
                val attempt = ChatGPTSignIn(a, null, "x")
                attempt.url(endpoints(web.base), 9)
                val id = issuer.token(claims(mapOf("aud" to a.id, "nonce" to attempt.nonce), web.base))
                val refresh = made("refresh")
                val tokens = json("access_token" to made("access"), "refresh_token" to refresh, "id_token" to id, "expires_in" to 3600)
                web.answer = { when (it.path) {
                    "/jwks" -> says(issuer.keys)
                    "/revoke" -> says("")
                    else -> says(tokens.toString())
                } }
                val callback = "${attempt.redirect}?code=c&state=${attempt.state}".toHttpUrl()
                if (!remove) {
                    assertTrue(service.finish(attempt, callback).signedIn)
                    assertEquals(refresh, vault.account(a.id)?.refreshToken)
                    continue
                }
                accounts.forget(a)
                val error = fails<PhoneProviderError> { service.finish(attempt, callback) }
                assertTrue(error.message.contains("removed"))
                assertNull(vault.account(a.id))
                val revoke = web.asked.single { it.path == "/revoke" }.form
                assertEquals(refresh, revoke["token"])
                assertEquals(a.id, revoke["client_id"])
            }
        }
    }

    /** Signed out of while a sign-in to the same account ends: it stays out, and what came is ended. */
    @Test fun aSignOutWhileASignInEndsHolds() = timed {
        for (told in listOf(true, false)) {
            val vault = vault()
            val issuer = Issuer()
            val a = account()
            assertTrue(vault.save(a))
            val refresh = made("refresh")
            val asked = CompletableDeferred<Unit>()
            val goOn = CountDownLatch(1)
            Web { says("", 500) }.use { web ->
                val service = service(web, vault)
                val attempt = ChatGPTSignIn(a, null, "x")
                attempt.url(endpoints(web.base), 9)
                val id = issuer.token(claims(mapOf("aud" to a.id, "nonce" to attempt.nonce), web.base))
                val tokens = json("access_token" to made("access"), "refresh_token" to refresh, "id_token" to id, "expires_in" to 3600)
                web.answer = { when (it.path) {
                    "/jwks" -> says(issuer.keys)
                    "/revoke" -> says("", if (told || it.form["token"] != refresh) 200 else 400)
                    else -> {
                        asked.complete(Unit)
                        goOn.await(10, TimeUnit.SECONDS)
                        says(tokens.toString())
                    }
                } }
                val ending = async(Dispatchers.IO) {
                    fails<PhoneProviderError> { service.finish(attempt, "${attempt.redirect}?code=c&state=${attempt.state}".toHttpUrl()) }
                }
                asked.await()
                assertTrue(service.signOut(a.id))
                goOn.countDown()
                val said = "You signed out of that account, so it stays signed out."
                assertEquals(if (told) said else "$said ChatGPT couldn't be told, so also disconnect Trek in ChatGPT's settings.", ending.await().message)
                assertFalse(vault.account(a.id)!!.signedIn)
                assertEquals(listOf(a.refreshToken, refresh), web.asked.filter { it.path == "/revoke" }.map { it.form["token"] })
                // Signing in once more is the user's own doing: that one holds.
                val again = ChatGPTSignIn(vault.account(a.id), null, "x")
                again.url(endpoints(web.base), 9)
                val fresh = issuer.token(claims(mapOf("aud" to a.id, "nonce" to again.nonce), web.base))
                web.answer = { if (it.path == "/jwks") says(issuer.keys) else says(json("access_token" to made("access"), "id_token" to fresh, "expires_in" to 60).toString()) }
                assertTrue(service.finish(again, "${again.redirect}?code=c&state=${again.state}".toHttpUrl()).signedIn)
            }
        }
    }

    @Test fun anAccountThePhoneDidntLetGoOfKeepsItsName() {
        val prefs = MapPrefs()
        val sealer = Balky()
        val vault = ChatGPTVault(SealedBox(java.io.File(folder(), "vault"), sealer), prefs)
        val a = account().withoutTokens()
        assertTrue(vault.save(a))
        Web { says("") }.use { web ->
            val accounts = ChatGPTAccounts(service(web, vault), prefs, PhoneModelLists(prefs), AccountLabels(prefs), PhoneLimits(prefs), PhoneTally(prefs)) {}
            accounts.rename(a, "Work")
            sealer.failing = true
            accounts.forget(a)
            assertEquals("This phone kept Work. Try again.", accounts.state.value.note)
            assertEquals("Work", accounts.state.value.label(accounts.state.value.all.single()))
            sealer.failing = false
            accounts.forget(a)
            assertNull(accounts.state.value.note)
            assertTrue(accounts.state.value.all.isEmpty() && accounts.state.value.labels.isEmpty())
        }
    }

    /** One login, two workspaces: OpenAI's answer doesn't say which one an account is. */
    @Test fun aRemovedAccountsThreadsGoToNoOtherAccountOfTheSameLogin() = timed {
        val vault = vault()
        val issuer = Issuer()
        val prefs = MapPrefs()
        val own = account(id = "own")
        for (a in listOf(account(id = "work"), own)) vault.save(a)
        vault.setActive("work")
        Web { says("", 500) }.use { web ->
            val service = service(web, vault)
            val accounts = ChatGPTAccounts(service, prefs, PhoneModelLists(prefs), AccountLabels(prefs), PhoneLimits(prefs), PhoneTally(prefs)) {}
            val thread = accounts.pinned(PhoneAgents.CHATGPT)
            assertEquals(PhoneAgents.chatGPT("work"), thread)
            vault.forget("work")
            // The one that stayed, signed in to again; then one more of that login.
            for ((known, client) in listOf(own to "own", null to "third")) {
                val attempt = ChatGPTSignIn(known, null, "x")
                attempt.url(endpoints(web.base), 9)
                val token = issuer.token(claims(mapOf("aud" to client, "nonce" to attempt.nonce), web.base))
                val tokens = json("access_token" to made("access"), "id_token" to token, "expires_in" to 3600, "scope" to ChatGPTSignIn.SCOPES.joinToString(" "))
                web.answer = { if (it.path == "/jwks") says(issuer.keys) else says(tokens.toString()) }
                val a = service.finish(attempt, "${attempt.redirect}?code=c&state=${attempt.state}&client_id=$client".toHttpUrl())
                assertTrue(a.id == client && a.subject == own.subject && a.ready)
                assertEquals(client, thread, accounts.pinned(thread))
            }
        }
    }

    @Test fun aSignInWithoutPlanUseRunsNothing() {
        val v = vault()
        val a = account(plan = false)
        v.save(a)
        assertTrue(a.signedIn && !a.ready)
        assertNull(v.active())
    }

    /** Signed in to a work and a personal account, one ending never moves turns to the other. */
    @Test fun anotherAccountsPlanIsNeverSpentUnasked() {
        val v = vault()
        val work = account(id = "work")
        val own = account(id = "own")
        v.save(work)
        v.save(own)
        v.setActive(work.id)
        v.settle(own.id)
        assertEquals("one more account doesn't take new threads over", work.id, v.active()?.id)
        v.save(work.withoutTokens())
        assertNull("not the other one", v.active())
        assertEquals("it's the one to sign in to again", work.id, v.last()?.id)
        v.forget(work.id)
        assertNull(v.active())
        v.settle(own.id)
        assertEquals("signing in to it when none can run is choosing it", own.id, v.active()?.id)
    }

    // Tokens

    @Test fun aTokenIsRenewedOnceHoweverManyAsk() = timed {
        val vault = vault()
        val a = account(expires = 30)
        vault.save(a)
        val fresh = made("access")
        Web { says(json("access_token" to fresh, "refresh_token" to "next", "expires_in" to 3600).toString()) }.use { web ->
            val service = service(web, vault)
            val got = List(8) { async(Dispatchers.Default) { service.token(a.id) } }.awaitAll()
            assertEquals(setOf(fresh), got.toSet())
            assertEquals("a refresh token is good once", 1, web.asked.size)
            val form = web.asked[0].form
            assertTrue(form["grant_type"] == "refresh_token" && form["refresh_token"] == a.refreshToken && form["resource"] == ChatGPTEndpoints.RESOURCE)
            val kept = vault.account(a.id)
            assertTrue("the scopes stay when they aren't named", kept?.refreshToken == "next" && kept.ready)
            // Refused by the API though its date is good: renewed. An old refusal isn't.
            assertEquals(fresh, service.token(a.id, refused = "an older one"))
            assertEquals(1, web.asked.size)
        }
    }

    @Test fun openAIsNotYetIsHeededWhileTheTokenStillWorks() = timed {
        val vault = vault()
        val a = account(expires = 60).copy(refreshAfter = System.currentTimeMillis() + 30_000)
        vault.save(a)
        Web { says("", 500) }.use { web ->
            assertEquals(a.accessToken, service(web, vault).token(a.id))
            assertTrue(web.asked.isEmpty())
        }
    }

    @Test fun aFinishedSignInEndsHereAndAPassingFaultDoesnt() = timed {
        val vault = vault()
        val a = account(expires = 1)
        vault.save(a)
        Web { says("{}", 500) }.use { web ->
            val service = service(web, vault)
            fails<PhoneProviderError> { service.token(a.id) }
            assertEquals("a server's bad moment signs nobody out", true, vault.account(a.id)?.signedIn)
            web.answer = { says("""{"error":{"code":"refresh_token_reused"}}""", 400) }
            fails<PhoneProviderError> { service.token(a.id) }
            val kept = vault.account(a.id)
            assertNotNull("kept to sign in to again", kept)
            assertTrue(!kept!!.signedIn && kept.email == a.email)
        }
    }

    @Test fun signingOutTellsOpenAIAndClearsTheTokensWhateverItSays() = timed {
        for ((status, confirmed, tries) in listOf(Triple(200, true, 1), Triple(503, false, 3), Triple(400, false, 1))) {
            val vault = vault()
            val a = account()
            vault.save(a)
            Web { says("", status) }.use { web ->
                assertEquals("$status", confirmed, service(web, vault).signOut(a.id))
                assertEquals("$status", tries, web.asked.size)
                for (r in web.asked) assertTrue(r.path == "/revoke" && r.form["token"] == a.refreshToken && r.form["token_type_hint"] == "refresh_token")
                val kept = vault.account(a.id)!!
                assertTrue(!kept.signedIn && kept.refreshToken == null && kept.idToken == null)
            }
        }
    }

    /** Nothing runs on a token being given up, and a sign-in that comes back meanwhile stays. */
    @Test fun signingOutStopsItsUseAtOnceAndLeavesANewSignInAlone() = timed {
        val vault = vault()
        val a = account()
        vault.save(a)
        val signedIn = CopyOnWriteArrayList<Boolean?>()
        val answers = Web {
            signedIn.add(vault.account(a.id)?.signedIn)
            vault.save(a.copy(refreshToken = "new"))
            says("")
        }
        answers.use { web ->
            assertTrue(service(web, vault).signOut(a.id))
            assertEquals("cleared before OpenAI is told", listOf(false), signedIn.toList())
            assertEquals("new", vault.account(a.id)?.refreshToken)
        }
    }

    @Test fun aRenewalAheadOfTimeThatFailsLeavesTheTokenInUse() = timed {
        val vault = vault()
        val a = account(expires = 90)
        vault.save(a)
        Web { says("{}", 500) }.use { web ->
            val service = service(web, vault)
            assertEquals(a.accessToken, service.token(a.id))
            // But not once it was refused.
            fails<PhoneProviderError> { service.token(a.id, refused = a.accessToken) }
        }
    }

    @Test fun aClientOpenAIForgotIsntAskedWithAgain() = timed {
        val vault = vault()
        val a = account(expires = 1)
        vault.save(a)
        Web { says("""{"error":"invalid_client"}""", 401) }.use { web ->
            fails<PhoneProviderError> { service(web, vault).token(a.id) }
            assertTrue(vault.accounts().isEmpty())
        }
    }

    @Test fun onlyModelsMeantToBeShownAreListed() {
        val models = ChatGPTService.models(
            """{"models":[{"slug":"gpt-6","display_name":"GPT-6","visibility":"list","supported_reasoning_levels":[{"effort":"high"},{"effort":"low"}]},{"slug":"x","visibility":"hide"},{"slug":"gpt-6-mini","visibility":"list"}]}""",
        )
        assertEquals(listOf("gpt-6", "gpt-6-mini"), models.map { it.id })
        assertEquals("GPT-6", models[0].label)
        assertEquals(listOf("low", "high"), models[0].efforts)
        assertTrue(models[1].efforts.isEmpty())
    }

    // The wire

    private fun types(items: List<JsonObject>?) = items?.map { it.text("type") }

    @Test fun aRequestCarriesTheConversationAndNothingThePlanRefuses() {
        val call = PhoneToolCall("c1", "web_fetch", "{}")
        val kept = ResponsesProvider.Kept("me", "gpt-6", listOf(
            json("type" to "reasoning", "encrypted_content" to "sealed"), json("type" to "function_call", "call_id" to "c1", "name" to "web_fetch", "arguments" to "{}"),
        ))
        val messages = listOf(
            PhoneMessage(PhoneMessage.Role.USER, "look", pictures = listOf(Picture(byteArrayOf(1, 2), "image/png"))),
            PhoneMessage(PhoneMessage.Role.ASSISTANT, "", raw = kept.raw, calls = listOf(call)),
            PhoneMessage.toolResult(call, "page"),
        )
        fun body(account: String, model: String) = ResponsesProvider.body(account, PhoneAsk(model, "high", "Be brief.", messages, PhoneTools.ALL))
        val b = body("me", "gpt-6")
        assertEquals("no field the route refuses", setOf("model", "instructions", "input", "store", "stream", "include", "reasoning", "tools"), b.keys)
        assertTrue(b["store"] == JsonPrimitive(false) && b["stream"] == JsonPrimitive(true) && b.text("instructions") == "Be brief.")
        val tools = b.objects("tools")!!
        assertTrue(tools.size == 1 && tools[0].text("type") == "namespace" && tools[0].objects("tools")?.size == PhoneTools.ALL.size)
        val input = b.objects("input")!!
        assertEquals(listOf("message", "reasoning", "function_call", "function_call_output"), types(input))
        assertTrue(input.none { it.text("role") in listOf("system", "developer") })
        assertEquals("data:image/png;base64,AQI=", input[0].objects("content")!![1].text("image_url"))
        // Sealed reasoning is for the account and model that wrote it.
        for ((account, model) in listOf("another" to "gpt-6", "me" to "gpt-6-mini")) {
            assertEquals(listOf("message", "function_call", "function_call_output"), types(body(account, model).objects("input")))
        }
        // An answer from another provider: its words and calls, in this wire's shape.
        val foreign = ResponsesProvider.input(PhoneMessage(PhoneMessage.Role.ASSISTANT, "hm", calls = listOf(call)), "me", "gpt-6")
        assertEquals(listOf("message", "function_call"), types(foreign))
        assertEquals("trek", foreign[1].text("namespace"))
    }

    @Test fun theStreamGivesWordsCallsAndTheWholeAnswer() {
        val s = ResponsesStream("me", "gpt-6")
        val out = listOf(
            """{"type":"response.reasoning_summary_text.delta","delta":"Hm"}""", """{"type":"response.output_text.delta","delta":"Hi"}""",
            """{"type":"response.output_item.done","output_index":0,"item":{"type":"message","content":[{"type":"output_text","text":"Hi"}]}}""",
            """{"type":"response.output_item.done","output_index":1,"item":{"type":"function_call","call_id":"c1","namespace":"trek","name":"web_fetch","arguments":"{\"url\":\"u\"}"}}""",
            """{"type":"response.completed","response":{"usage":{"input_tokens":7,"output_tokens":3}}}""",
        ).flatMap { s.take(it) }
        assertEquals("Hi", out.filterIsInstance<PhoneEvent.Text>().joinToString("") { it.text })
        assertEquals("Hm", out.filterIsInstance<PhoneEvent.Reasoning>().joinToString("") { it.text })
        assertEquals(listOf("c1" to "web_fetch"), out.filterIsInstance<PhoneEvent.Call>().map { it.call.id to it.call.name })
        val done = out.filterIsInstance<PhoneEvent.Done>().single()
        assertTrue(done.input == 7 && done.output == 3 && s.completed)
        assertEquals(2, ResponsesProvider.Kept.of(done.raw!!)?.items?.size)
        val cut = ResponsesStream("me", "gpt-6")
        fails<PhoneProviderError> { cut.take("""{"type":"response.incomplete","response":{"incomplete_details":{"reason":"max_output_tokens"}}}""") }
        fails<PhoneProviderError> { cut.take("""{"type":"response.failed","response":{"error":{"code":"server_error","message":"no"}}}""") }
    }

    private suspend fun collect(p: ResponsesProvider): String =
        p.answer(PhoneAsk("gpt-6", null, "", listOf(PhoneMessage(PhoneMessage.Role.USER, "q")))).toList().filterIsInstance<PhoneEvent.Text>().joinToString("") { it.text }

    @Test fun aRefusedTokenIsRenewedOnceAndTheLimitIsSaid() = timed {
        val half = "data: {\"type\":\"response.output_text.delta\",\"delta\":\"ok\"}\n\n"
        val whole = "${half}data: {\"type\":\"response.completed\",\"response\":{}}\n\n"
        Web { if (it.auth == "Bearer old") says("{}", 401) else says(whole) }.use { web ->
            val p = ResponsesProvider("me", "${web.base}/v1/responses", http, pause = {}) { refused -> if (refused == null) "old" else "new" }
            assertEquals("ok", collect(p))
            assertEquals(2, web.asked.size)
            web.answer = { says("""{"error":{"code":"subscription_sharing_usage_limit_exceeded","message":"x"}}""", 429) }
            assertTrue(fails<PhoneLimitReached> { collect(p) }.message.startsWith("Usage limit reached"))
            // Busy: tried again, then said. A stream that stops half way isn't an answer.
            web.asked.clear()
            web.answer = { says("{}", 503) }
            fails<PhoneProviderError> { collect(p) }
            assertEquals(3, web.asked.size)
            web.answer = { says(half) }
            fails<PhoneProviderError> { collect(p) }
        }
    }

    // The way back

    /** What a browser gets from the listener: the status, and where it's sent. */
    private suspend fun visit(url: String): Pair<Int, String?> =
        http.newCall(Request.Builder().url(url).build()).await().use { it.code to it.header("Location") }

    @Test fun theListenerTakesThisSignInsAnswerAndNoOther() = timed {
        val l = LoopbackListener(ChatGPTSignIn.CALLBACK_PATH) { OAuthCallback(it)["state"] == "mine" }
        val port = l.start()
        try {
            val base = "http://127.0.0.1:$port"
            assertEquals(404, visit("$base/auth/callback?code=c&state=theirs").first)
            assertEquals(404, visit("$base/elsewhere?code=c&state=mine").first)
            assertNull(
                "a page elsewhere that points its name here",
                LoopbackListener.request("GET /auth/callback?state=mine HTTP/1.1\r\nHost: evil.example\r\n\r\n", port),
            )
            assertNull(LoopbackListener.request("POST /auth/callback?state=mine HTTP/1.1\r\nHost: 127.0.0.1:$port\r\n\r\n", port))
            assertFalse(l.callback.isCompleted)
            assertEquals("and the code isn't in where it goes", 302 to LoopbackSignIn.CLOSING, visit("$base/auth/callback?code=c&state=mine"))
            assertEquals("c", OAuthCallback(l.callback.await())["code"])
        } finally {
            l.stop()
        }
    }

    @Test fun aListenerThatStopsEndsTheWait() = timed {
        val l = LoopbackListener("/cb") { true }
        l.start()
        val waiting = async(start = CoroutineStart.UNDISPATCHED) { l.callback.await() }
        l.stop()
        waiting.join()
        assertTrue(waiting.isCancelled)
    }

    private companion object {
        const val ISSUER = "https://issuer.example"
    }
}

private fun base64url(data: ByteArray): String = Base64.getUrlEncoder().withoutPadding().encodeToString(data)
private fun base64url(o: JsonObject): String = base64url(o.toString().toByteArray())
/** Without the zero that says it isn't negative. */
private fun base64url(n: BigInteger): String = base64url(n.toByteArray().dropWhile { it == 0.toByte() }.toByteArray())
