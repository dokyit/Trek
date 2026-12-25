package dev.trek.mobile.phone

import dev.trek.mobile.model.MapPrefs
import dev.trek.mobile.model.SharingRecipient
import dev.trek.mobile.model.SharingWords
import dev.trek.mobile.store.Sealer
import java.io.File
import java.net.ConnectException
import java.net.NoRouteToHostException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * A server of the user's own, and Hugging Face, as the iPhone's OwnModelsTests: addresses and
 * what's said when one doesn't answer, and the account.
 */
class OwnModelsTest {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    @After fun stop() = scope.cancel()
    private val http = OkHttpClient().forProviders()

    // Addresses

    @Test fun anAddressIsReadAsItsTyped() {
        val good = mapOf(
            "192.168.1.20:11434" to "http://192.168.1.20:11434/v1", "studio.local:1234" to "http://studio.local:1234/v1",
            "mac-studio:8080/" to "http://mac-studio:8080/v1", "llm.example.com" to "https://llm.example.com/v1",
            " https://llm.example.com/api/v2/ " to "https://llm.example.com/api/v2",
            "http://100.101.1.2:11434/v1/chat/completions" to "http://100.101.1.2:11434/v1",
            "HTTPS://LLM.Example.com/v1/models?x=1#y" to "https://llm.example.com/v1", "http://[fd00::2]:8080" to "http://[fd00::2]:8080/v1",
            "box.tail1234.ts.net" to "http://box.tail1234.ts.net/v1",
        )
        for ((typed, base) in good) assertEquals(typed, base, CustomServers.address(typed))
        for (typed in listOf(
            "", "  ", "my server", "ftp://192.168.1.2", "http://llm.example.com", "http://8.8.8.8:11434", "http://100.128.0.1", "http://172.32.0.1",
            "https://ada:word@llm.example.com", "http://192.168.1.20.example.com", "http://localhost.example.com", "http://",
        )) {
            val read = try { CustomServers.address(typed) } catch (_: CustomServers.BadAddress) { null }
            assertNull(typed, read)
        }
    }

    @Test fun plainHttpIsForTheUsersOwnNetworkOnly() {
        for (h in listOf(
            "localhost", "127.0.0.1", "10.1.2.3", "172.16.0.1", "172.31.255.1", "192.168.0.9", "169.254.3.4", "100.64.0.1", "100.127.255.254", "::1",
            "fd7a:115c:a1e0::1", "fe80::1", "printer", "a.local", "a.lan", "a.home.arpa", "a.internal", "a.b.ts.net",
        )) assertTrue(h, CustomServers.isLocal(h))
        for (h in listOf(
            "example.com", "100.63.0.1", "100.128.0.1", "172.15.0.1", "172.32.0.1", "192.169.0.1", "11.0.0.1", "2606:4700::1", "3232235777", "0x08080808",
            "010.8.8.8", "10.1", "0xa.0.0.1", "evil-ts.net", "a.local.example.com",
        )) assertFalse(h, CustomServers.isLocal(h))
    }

    /** An address Trek takes must not then be stopped by Android, which refuses plain http unless told. */
    @Test fun theAppMayReachEveryAddressItTakes() {
        val config = repoFile("android/app/src/main/res/xml/network_security_config.xml").readText()
        assertTrue(config.contains("""<base-config cleartextTrafficPermitted="true">"""))
        assertFalse(config.contains("""cleartextTrafficPermitted="false""""))
    }

    @Test fun aKeyIsForTheAddressItWasGivenWith() {
        val a = "https://llm.example.com/v1"
        assertEquals(CustomServers.origin(a), CustomServers.origin("https://llm.example.com/other"))
        for (b in listOf("http://llm.example.com/v1", "https://llm.example.com:8443/v1", "https://llm.example.org/v1")) {
            assertNotEquals(CustomServers.origin(a), CustomServers.origin(b))
        }
    }

    // The check

    private suspend fun check(status: Int, body: String, key: String = ""): CustomServerCheck = Web { says(body, status) }.use { web ->
        CustomServerCheck.run("${web.base}/v1", key, http).also {
            val asked = web.asked.single()
            assertEquals("/v1/models", asked.path)
            assertEquals(if (key.isEmpty()) null else "Bearer $key", asked.auth)
        }
    }

    private fun words(c: CustomServerCheck) = (c as CustomServerCheck.Failed).why

    @Test fun aTestSaysWhatItFound() = timed {
        val works = check(200, """{"data":[{"id":"qwen3:8b"},{"id":"lab/models/gemma-4.gguf"},{"id":"nomic-embed-text"}]}""") as CustomServerCheck.Works
        assertTrue(works.models.any { it.id == "qwen3:8b" })
        assertTrue("named as the server names them", works.models.any { it.label == "gemma-4" })
        assertEquals(CustomServerCheck.NoList, check(200, """{"data":[]}"""))
        assertEquals(CustomServerCheck.NoList, check(404, "404 page not found"))
        assertTrue(words(check(200, "<html>")).contains("web page"))
        assertTrue(words(check(401, "")).contains("wants a key"))
        val key = made("key")
        val refused = words(check(401, "", key))
        assertTrue(refused.contains("refused this key") && !refused.contains(key))
        assertTrue(words(check(502, "")).contains("502"))
        assertTrue(CustomServerCheck.words(ConnectException("Failed to connect to /192.168.1.2:11434"), "192.168.1.2:11434", "192.168.1.2").contains("other devices"))
        assertTrue(CustomServerCheck.words(NoRouteToHostException("Host unreachable"), "192.168.1.2:11434", "192.168.1.2").contains("same Wi-Fi"))
    }

    /** With no network Android says ENETUNREACH, which OkHttp keeps as the cause of an exception of its own. */
    @Test fun aPhoneWithNoNetworkIsntToldTheServerIsOff() {
        val offline = ConnectException("Failed to connect to /192.168.1.2:11434")
        offline.initCause(ConnectException("failed to connect to /192.168.1.2 (port 11434): connect failed: ENETUNREACH (Network is unreachable)"))
        val said = CustomServerCheck.words(offline, "192.168.1.2:11434", "192.168.1.2")
        assertTrue(said, said.contains("couldn't get to 192.168.1.2:11434"))
    }

    @Test fun aServerIsAnAgentOfItsOwnAndItsKeyGoesWithIt() {
        val phone = PhoneModels(MapPrefs(), box(), OkHttpClient(), scope, PhoneStore(folder()))
        val s = CustomServer("Lab", "http://192.168.7.7:11434/v1", typed = listOf("typed:1"))
        phone.servers.save(s)
        assertEquals(s, phone.servers.ofAgent(s.agentKey))
        assertEquals(listOf("typed:1"), phone.servers.models(s).map { it.id })
        assertEquals("ollama", s.logo)
        assertEquals("Lab", phone.agent(s)?.name)
        assertNotNull("no key needed", phone.provider(s.agentKey))
        // Its own yes, for that address, said as what it is.
        val r = SharingRecipient.onPhone(s.agentKey, s.name, s)
        assertTrue(r.id == "phone:server:192.168.7.7:11434" && r.nearby)
        assertTrue(SharingWords.of(r, "").computer.contains("a server on your own network"))
        assertTrue(phone.keys.save(made("key"), s.keyName) && phone.keys.has(s.keyName))
        assertTrue(phone.servers.remove(s))
        assertFalse(phone.keys.has(s.keyName))
        assertNull(phone.servers.server(s.id))
        assertNull(phone.provider(s.agentKey))
    }

    @Test fun aKeyFieldSaysWhatGoesInItOnce() {
        for (p in PhoneCatalog.providers) {
            val words = p.keyPrompt.lowercase()
            for (w in listOf("api key", "access token")) assertTrue("${p.name}: ${p.keyPrompt}", words.split(w).size <= 2)
        }
        assertEquals("Access token (hf_…)", PhoneCatalog.huggingFace.keyPrompt)
        assertEquals("API key", PhoneCatalog.provider("mistral")?.keyPrompt)
        assertEquals("API key (sk-…)", PhoneCatalog.provider("openai")?.keyPrompt)
    }

    @Test fun huggingFacesModelsAreACloudService() {
        val hub = SharingRecipient.onPhone(PhoneCatalog.huggingFace.agentKey, "Hugging Face", null)
        assertEquals("phone:hugging face", hub.id)
        assertTrue(SharingWords.of(hub, "").agent.contains("the company that runs the model"))
    }

    // The account

    @Test fun huggingFacesSignInIsTreksOwnClientWithNoSecret() {
        val a = SignInAttempt(HuggingFaceSignIn())
        val page = a.url(50_000)
        val url = page.toHttpUrl()
        fun q(name: String) = url.queryParameter(name)
        assertTrue(page.startsWith("https://huggingface.co/oauth/authorize?"))
        assertEquals("https://trekdesktop.com/.well-known/oauth-cimd", q("client_id"))
        assertNull(q("client_secret"))
        assertTrue(a.redirect == "http://127.0.0.1:50000/callback" && q("redirect_uri") == a.redirect)
        assertTrue(q("scope")!!.contains("inference-api"))
        assertTrue(q("code_challenge") == Pkce.challenge(a.verifier) && q("code_challenge_method") == "S256")
        assertEquals("c", a.code("${a.redirect}?code=c&state=${a.state}".toHttpUrl()))
        fails<PhoneProviderError> { a.code("${a.redirect}?code=c&state=other".toHttpUrl()) }
        fails<PhoneProviderError> { a.code("${a.redirect}?error=access_denied&state=${a.state}".toHttpUrl()) }
    }

    // A key that can't be one

    @Test fun aKeyCutShortIsRefusedInWordsAndNeverSent() = timed {
        val phone = PhoneModels(MapPrefs(), box(), OkHttpClient(), scope, PhoneStore(folder()))
        val groq = PhoneCatalog.provider("groq")!!
        for (bad in listOf(made("key") + "\u2026", made("a") + "\n" + made("b"), "\u201c" + made("key") + "\u201d", "two words")) {
            assertFalse(phone.keys.save(bad, groq.id))
            assertFalse(phone.keys.has(groq.id))
            // One kept some other way is said to be bad, and isn't in the words.
            for (p in listOf(groq, PhoneCatalog.provider("anthropic")!!)) {
                val said = PhoneKeyCheck.run(p, bad, http, phone.lists) as PhoneKeyCheck.Refused
                assertFalse(said.why.contains(bad))
            }
            Web { says("{}") }.use { web ->
                assertFalse(words(CustomServerCheck.run("${web.base}/v1", bad, http)).contains(bad))
                assertTrue(web.asked.isEmpty())
            }
        }
        assertTrue("a pasted key's own spaces go", phone.keys.save(" ${made("key")}\n", groq.id))
    }

    @Test fun aFileThatCantBeOpenedIsntTriedAtEveryRead() {
        var tries = 0
        var clock = 0L
        val broken = object : Sealer {
            override fun seal(plain: ByteArray) = plain
            override fun open(sealed: ByteArray): ByteArray { tries++; error("not now") }
        }
        val file = File(folder(), "box").apply { writeText("sealed") }
        val box = SealedBox(file, broken) { clock }
        repeat(5) { assertNull(box.read("key:groq")) }
        assertEquals(3, tries)
        clock = 6_000
        assertNull(box.read("key:groq"))
        assertEquals("a while later it is", 6, tries)
    }
}
