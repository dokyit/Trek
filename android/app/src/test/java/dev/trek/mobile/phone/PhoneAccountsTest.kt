package dev.trek.mobile.phone

import dev.trek.mobile.model.MapPrefs
import dev.trek.mobile.model.NewThreadStart
import dev.trek.mobile.model.SharingRecipient
import dev.trek.mobile.model.SharingWords
import dev.trek.mobile.net.SignInBrowser
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.HomeMessage
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.AgentGroup
import dev.trek.mobile.ui.AgentLogos
import java.io.File
import java.io.IOException
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.toList
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.jsonObject
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.mockwebserver.SocketPolicy
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Signing in to services and having several accounts of one, as the iPhone's PhoneAccountsTests:
 * which account is which, the tokens renewed once at a time, limits and usage. Every token and key
 * is made here as the test runs, and nothing but this machine is ever asked.
 */
class PhoneAccountsTest {
    @Test fun replacingAKeyCannotBringBackARemovedAccount() = timed {
        val kit = Kit()
        val provider = PhoneCatalog.provider("groq")!!
        val target = "groq#first"
        assertTrue(kit.keys.save(made("key"), target))
        val a = kit.book.all().single()
        kit.book.remove(a)
        assertNull(kit.book.save(made("replacement"), provider, into = target))
        assertFalse(kit.keys.has(target))
        assertTrue(kit.book.all().isEmpty())
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    @After fun stop() = scope.cancel()

    /** Reaches this machine only: a service's real address is never asked, whatever a test forgets. */
    private val http = OkHttpClient.Builder().addInterceptor { chain ->
        if (chain.request().url.host != "127.0.0.1") throw IOException("not from a test")
        chain.proceed(chain.request())
    }.build().forProviders()

    /** A phone's accounts, whose services are all at `web`. */
    private inner class Kit(base: String = "http://127.0.0.1:1", pause: suspend (Double) -> Unit = {}, val box: SealedBox = box()) {
        val prefs = MapPrefs()
        val keys = PhoneKeys(box) {}
        val lists = PhoneModelLists(prefs)
        val kilo = KiloSignIn(base, base, pause = pause)
        val nano = NanoGPTSignIn(base)
        val signIns = SignIns(box, keys, services = listOf(HuggingFaceSignIn(base), kilo, nano))
        val tokens = SignInTokens(signIns, keys, http, scope)
        val labels = AccountLabels(prefs)
        val defaults = AccountDefaults(prefs)
        val limits = PhoneLimits(prefs)
        val book = PhoneAccountBook(keys, signIns, tokens, lists, labels, defaults, limits, PhoneTally(prefs), http, scope) {}

        fun put(r: SignInRecord, name: String) {
            assertTrue(signIns.write(r, name) && keys.save(r.token, name))
        }
    }

    private fun phone(prefs: MapPrefs = MapPrefs()) = PhoneModels(prefs, box(), http, scope, PhoneStore(folder()))

    /** `expires`: seconds from now. */
    private fun record(token: String, expires: Int) =
        SignInRecord("ada", token, "r1", System.currentTimeMillis() + expires * 1000L, subject = "1", profile = "p")

    private fun issued(run: String, refresh: String?, profile: String = "p", expires: Int = 600): String = json(
        "issued_tokens" to listOf(
            json("scope" to KiloSignIn.RUN, "access_token" to run, "expires_in" to expires),
            json("scope" to KiloSignIn.READ, "access_token" to profile, "expires_in" to expires),
        ),
        "refresh_token" to refresh,
    ).toString()

    private suspend fun until(ok: () -> Boolean) {
        repeat(400) { if (ok()) return; delay(10) }
        assertTrue("it never came", ok())
    }

    // Which is which

    /** Never the plain name, free or not: an account removed before had it, and its threads do. */
    @Test fun everyNewAccountGetsANameNobodyHad() {
        val now = System.currentTimeMillis()
        assertNotEquals("openrouter", AccountKey.next("openrouter", emptySet(), now))
        val second = AccountKey.next("openrouter", setOf("openrouter"), now)
        assertTrue(second.startsWith("openrouter#") && AccountKey.base(second) == "openrouter" && !AccountKey.slot(second).isNullOrEmpty())
        assertTrue("oldest first", second < AccountKey.next("openrouter", setOf("openrouter", second), now + 60_000))
        assertEquals("openrouter", PhoneCatalog.ofAgent("direct:$second")?.id)
        assertEquals(AgentLogos.of("direct:openrouter"), AgentLogos.of("direct:$second"))
    }

    @Test fun anAccountIsCalledWhatTheUserSaysThenWhoItIs() {
        val a = PhoneAccount("kilo", "kilo")
        val b = PhoneAccount("kilo#a", "kilo", who = "ada@example.com", signedIn = true)
        assertEquals(listOf("Kilo", "Kilo 1", "ada@example.com"), listOf(a.title(listOf(a)), a.title(listOf(b, a)), b.title(listOf(a, b))))
        assertEquals("Kilo 2", b.copy(who = null).title(listOf(a, b)))
        assertEquals("Work", a.copy(label = "Work").title(listOf(a, b)))
        val c = ChatGPTAccount("c1", "s")
        val d = ChatGPTAccount("c2", "t")
        assertEquals("ChatGPT" to "ChatGPT 2", c.label(listOf(c)) to d.label(listOf(d, c)))
        val same = listOf(c, d).map { it.copy(email = "ada@example.com") }
        assertEquals("ada@example.com · c1", same[0].label(same))

        val labels = AccountLabels(MapPrefs())
        labels.set("  ${"x".repeat(40)} ", "kilo")
        assertEquals(AccountLabels.LONGEST, labels.label("kilo")?.length)
        labels.set("  ", "kilo")
        assertNull(labels.label("kilo"))
        assertEquals("ada" to "A very long a…", AccountLabels.short("ada@example.com") to AccountLabels.short("A very long account name"))
    }

    @Test fun eachAccountIsAnAgentWithItsOwnKeyAndTheChosenOneIsFirst() {
        val phone = phone()
        for (n in listOf("groq", "groq#z")) {
            phone.keys.save(made("key"), n)
            phone.lists.store(listOf(ModelOption("llama", "Llama")), n)
        }
        phone.book.rename("groq#z", "Second")
        phone.book.setDefault(phone.book.all().first { it.name == "groq#z" })
        assertEquals(listOf("groq#z", "groq"), phone.book.all().map { it.name })
        assertEquals(listOf("direct:groq#z" to "Second", "direct:groq" to "Groq 1"), phone.available().map { it.key to it.account })
        assertNotNull(phone.provider("direct:groq#z"))
        phone.keys.remove("groq#z")
        assertNull("nothing of the other's is used for it", phone.provider("direct:groq#z"))
        assertNotNull(phone.provider("direct:groq"))
        assertEquals("the only one isn't told apart", listOf("direct:groq" to null), phone.available().map { it.key to it.account })
    }

    @Test fun theMenuShowsAServiceOnceHoweverManyAccounts() {
        fun agent(key: String, account: String?) = AgentOption(key, "S", account = account)
        val groups = AgentGroup.of(listOf(agent("phone:chatgpt#a", "Work"), agent("direct:groq", null), agent("phone:chatgpt#b", "Own")))
        assertEquals(listOf("phone:chatgpt" to listOf("phone:chatgpt#a", "phone:chatgpt#b"), "direct:groq" to listOf("direct:groq")), groups.map { g -> g.id to g.agents.map { it.key } })
    }

    @Test fun aYesIsToTheCompanyWhicheverAccountItsOn() {
        fun to(key: String, name: String) = SharingRecipient.onPhone(key, name, null)
        val one = to("direct:kilo", "Kilo")
        assertTrue(one.id == to("direct:kilo#a", "Kilo").id && one.company == "Kilo")
        val words = SharingWords.of(one, "")
        assertTrue(words.computer, words.computer.contains("on your Kilo account"))
        assertTrue(words.agent, words.agent.contains("the company that runs the model"))
        assertTrue(to("phone:chatgpt#a", "ChatGPT").chatGPT)
        val router = to("direct:openrouter", "OpenRouter").id
        assertNotEquals("asked again, now that it says who it's passed to", "phone:openrouter", router)
        assertEquals(SharingRecipient.label("phone:openrouter"), SharingRecipient.label(router))
        for (p in PhoneCatalog.providers) assertNotNull("${p.id} says whose it is", to(p.agentKey, p.name).company)
    }

    // The list

    @Test fun everyServiceHasItsLogoAndAWayIn() {
        assertEquals(
            setOf("openrouter", "mistral", "huggingface", "kimi-code", "minimax", "opencode-go", "ollama-cloud", "kilo", "nanogpt"),
            PhoneCatalog.subscriptions.map { it.id }.toSet(),
        )
        for (p in PhoneCatalog.providers) {
            assertNotNull(p.id, AgentLogos.of(p.agentKey))
            assertTrue(p.id, p.signsIn || p.takesKey)
            assertNotNull(p.id, PhoneUsage.page(p.id))
            assertTrue(p.id, p.baseURL.startsWith("https://"))
        }
        assertTrue(PhoneCatalog.userAgent.startsWith("Trek/"))
        for (plan in ComputerPlan.all) assertNotNull(plan.id, AgentLogos.of(plan.id))
    }

    @Test fun aComputersSignInIsAskedForByTheAgentsKeyAlone() {
        val o = wireJson.parseToJsonElement(HomeMessage.AgentSignIn("claude-code").encode("7")).jsonObject
        assertEquals(json("type" to "agent_sign_in", "agent" to "claude-code", "id" to "7"), o)
        assertEquals("agent_sign_in", Feature.AGENT_SIGN_IN)
    }

    @Test fun eachPlansListIsReadAsItComes() {
        fun read(provider: String, body: String) = PhoneCatalog.models(body, provider)
        val go = read("opencode-go", """{"data":[{"id":"glm-5","name":"GLM 5","type":"chat","capabilities":{"reasoning":{"effort":["none","low","high"]}}},{"id":"embed","name":"E","type":"embedding"}]}""")
        assertEquals(listOf("GLM 5" to listOf("low", "high")), go.map { it.label to it.efforts })
        val kilo = read("kilo", """{"data":[{"id":"a/b","name":"A: B","supported_parameters":["reasoning"],"opencode":{"reasoning_options":[{"type":"effort","values":["high","low"]}]}},{"id":"a/c","name":"A: C","supported_parameters":["tools"]}]}""")
        assertEquals(listOf("a/b" to listOf("low", "high"), "a/c" to emptyList()), kilo.map { it.id to it.efforts })
        assertEquals(listOf("MiniMax M4"), read("minimax", """{"data":[{"id":"MiniMax-M4"},{"id":"speech-3"}]}""").map { it.label })
        assertEquals(listOf("high"), read("nanogpt", """{"data":[{"id":"x","name":"X","reasoning":{"supported_efforts":["high"]}}]}""").first().efforts)
    }

    // Signing in

    @Test fun kilosSignInAsksForWhatItsDocsSayAndTakesNoOthersAnswer() {
        val a = SignInAttempt(KiloSignIn())
        val page = a.url(50_000)
        val url = page.toHttpUrl()
        fun q(name: String) = url.queryParameter(name)
        assertTrue(url.host == "uts.kiloapps.io" && q("client_id") == "https://trekdesktop.com/.well-known/oauth-cimd" && q("client_secret") == null)
        assertTrue(q("resource") == "https://ai-gateway.kilo.ai" && q("code_challenge") == Pkce.challenge(a.verifier) && q("code_challenge_method") == "S256")
        assertTrue(q("redirect_uri") == "http://127.0.0.1:50000/callback" && a.verifier !in page)
        val back = "${a.redirect}?code=c&state=${a.state}"
        assertEquals("c", a.code("$back&iss=https://uts.kiloapps.io".toHttpUrl()))
        for (other in listOf(back, "$back&iss=https://evil.example", "${a.redirect}?code=c&state=x&iss=https://uts.kiloapps.io")) {
            fails<PhoneProviderError> { a.code(other.toHttpUrl()) }
        }
    }

    /** The user in a browser: reads what the page was asked for, and goes back to where it says. */
    private inner class Visitor(private val answers: (Map<String, String>) -> Map<String, String>?) : SignInBrowser {
        val fresh = CopyOnWriteArrayList<Boolean>()
        var closed = 0
        override suspend fun show(page: String) = error("asked without saying whether it's fresh")
        override suspend fun show(page: String, fresh: Boolean) {
            this.fresh += fresh
            val url = page.toHttpUrl()
            val asked = url.queryParameterNames.associateWith { url.queryParameter(it).orEmpty() }
            // Closed: nothing comes back.
            val back = answers(asked) ?: return
            val to = asked.getValue("redirect_uri").toHttpUrl().newBuilder().apply { back.forEach { (k, v) -> addQueryParameter(k, v) } }.build()
            http.newCall(Request.Builder().url(to).build()).await().use { assertEquals(302, it.code) }
            awaitCancellation()
        }
        override fun close() { closed++ }
    }

    /** The way back on Android, from a page made up here: out to the browser, back at 127.0.0.1, and the account is there. */
    @Test fun theWayBackFromAMadeUpPageEndsInAnAccount() = timed {
        val run = made("run")
        val kilo = PhoneCatalog.provider("kilo")!!
        Web { if (it.path == "/token") says(issued(run, "r1")) else says("""{"account":{"id":"1","email":"ada@example.com"}}""") }.use { web ->
            val kit = Kit(web.base)
            val user = Visitor { mapOf("code" to "c", "state" to it.getValue("state"), "iss" to KiloSignIn.ISSUER) }
            val name = kit.book.signIn(kilo, user)!!
            assertTrue(kit.keys.key(name) == run && user.closed == 1)
            assertEquals("ada@example.com", kit.book.state.value.of("kilo").single().who)
            assertTrue("nothing went wrong, and it's over", kit.book.state.value.run { notes.isEmpty() && signingIn == null })
            val token = web.asked.first { it.path == "/token" }.form
            assertTrue(token["code"] == "c" && token["redirect_uri"]!!.startsWith("http://127.0.0.1:") && "client_secret" !in token)

            // One more account: a page with nobody signed in to it. Closed by the user, nothing is said.
            val leaves = Visitor { null }
            assertNull(kit.book.signIn(kilo, leaves))
            assertEquals(listOf(false) to listOf(true), user.fresh.toList() to leaves.fresh.toList())
            assertTrue(kit.book.state.value.run { notes.isEmpty() && signingIn == null && of("kilo").size == 1 })

            // An answer that isn't Kilo's ends in words, and in no account.
            assertNull(kit.book.signIn(kilo, Visitor { mapOf("code" to "c", "state" to it.getValue("state"), "iss" to "https://evil.example") }))
            assertTrue(kit.book.state.value.notes["kilo"]!!.contains("didn't come from Kilo"))
            assertEquals(1, kit.book.state.value.of("kilo").size)
        }
    }

    @Test fun signingInAgainIsTheSameAccountAndSomebodyElseIsAnother() = timed {
        var who = "ada"
        var run = made("run")
        Web { if (it.path == "/token") says(issued(run, "r")) else says(json("account" to json("id" to who, "email" to "$who@example.com"), "organization" to JsonNull).toString()) }.use { web ->
            val kit = Kit(web.base)
            suspend fun signIn(again: String? = null): String {
                val a = SignInAttempt(kit.kilo)
                a.url(9)
                return kit.signIns.finish(a, "${a.redirect}?code=c&state=${a.state}&iss=${KiloSignIn.ISSUER}".toHttpUrl(), http, again).name
            }
            val ada = signIn()
            assertTrue(AccountKey.base(ada) == "kilo" && kit.keys.key(ada) == run && kit.signIns.record(ada)?.name == "ada@example.com")
            run = made("run")
            val second = run
            assertEquals("the same account isn't there twice", ada, signIn())
            assertEquals(second, kit.keys.key(ada))
            who = "grace"
            run = made("run")
            val grace = signIn(again = ada)
            assertTrue("somebody else: that's another account", grace != ada && AccountKey.base(grace) == "kilo")
            assertEquals(second to run, kit.keys.key(ada) to kit.keys.key(grace))
            assertEquals(setOf("ada@example.com", "grace@example.com"), kit.book.all().map { it.who }.toSet())
        }
    }

    @Test fun aLateSignInCannotBringBackARemovedAccount() = timed {
        val key = made("new")
        Web { if (it.path == "/oauth/revoke") says("{}") else says(json("key" to key, "client_id" to "issued").toString()) }.use { web ->
            val kit = Kit(web.base)
            val name = "nanogpt#first"
            assertTrue(kit.keys.save(made("old"), name))
            val attempt = SignInAttempt(kit.nano)
            attempt.url(9)
            kit.book.remove(kit.book.all().single())
            val callback = "${attempt.redirect}?code=c&state=${attempt.state}".toHttpUrl()
            val error = fails<PhoneProviderError> { kit.signIns.finish(attempt, callback, http, name) }
            assertTrue(error.message.contains("removed"))
            assertTrue(kit.book.all().isEmpty())
            assertEquals(key, web.asked.single { it.path == "/oauth/revoke" }.form["token"])
        }
    }

    @Test fun aLateSignInTheServiceCouldntBeToldOfSaysWhereToEndIt() = timed {
        Web { if (it.path == "/oauth/revoke") says("", 400) else says(json("key" to made("new"), "client_id" to "issued").toString()) }.use { web ->
            val kit = Kit(web.base)
            assertTrue(kit.keys.save(made("old"), "nanogpt#first"))
            val attempt = SignInAttempt(kit.nano)
            attempt.url(9)
            kit.book.remove(kit.book.all().single())
            val callback = "${attempt.redirect}?code=c&state=${attempt.state}".toHttpUrl()
            val error = fails<PhoneProviderError> { kit.signIns.finish(attempt, callback, http, "nanogpt#first") }
            assertEquals("That account was removed, so nothing was changed. To end the sign-in at NanoGPT too, remove Trek in your account there.", error.message)
        }
    }

    /** A removal the phone can't write leaves the key and the record, so the next try still ends the sign-in. */
    @Test fun aRemovalThePhoneDidntKeepCanBeTriedAgain() = timed {
        val sealer = Balky()
        Web { says("{}") }.use { web ->
            val kit = Kit(web.base, box = SealedBox(File(folder(), "box"), sealer))
            val token = made("key")
            kit.put(SignInRecord("ada", token), "nanogpt#first")
            kit.book.rename("nanogpt#first", "Mine")
            val a = kit.book.all().single()
            sealer.failing = true
            kit.book.remove(a)
            assertEquals("This phone kept Mine. Try again.", kit.book.state.value.notes["nanogpt"])
            assertTrue(kit.keys.key(a.name) == token && kit.signIns.record(a.name)?.token == token && web.asked.isEmpty())
            sealer.failing = false
            kit.book.remove(a)
            assertTrue(kit.book.all().isEmpty() && kit.signIns.record(a.name) == null && !kit.keys.has(a.name))
            assertEquals(token, web.asked.single { it.path == "/oauth/revoke" }.form["token"])
        }
    }

    /** One write, not two: there's no moment when only one of them is gone. */
    @Test fun aRemovalIsOneWrite() = timed {
        var writes = 0
        val counts = object : Sealer {
            override fun seal(plain: ByteArray) = plain.also { writes++ }
            override fun open(sealed: ByteArray) = sealed
        }
        val kit = Kit(box = SealedBox(File(folder(), "box"), counts))
        kit.put(SignInRecord("ada", made("key")), "groq#first")
        writes = 0
        kit.book.remove(kit.book.all().single())
        assertEquals(1, writes)
        assertTrue(kit.book.all().isEmpty())
    }

    @Test fun aLateOpenRouterSignInExplainsWhereTheKeyStays() = timed {
        val kit = Kit()
        val name = kit.signIns.keep(SignInRecord(token = made("old")), "openrouter").name
        kit.book.remove(kit.book.all().single())
        val error = fails<PhoneProviderError> {
            kit.signIns.keep(SignInRecord(token = made("new")), "openrouter", name)
        }
        assertTrue(error.message.contains("removed"))
        assertTrue(error.message.contains("stays in your OpenRouter account until you delete it there"))
        assertTrue(kit.book.all().isEmpty())
    }

    @Test fun nanoGPTsKeyIsTreksOwnAndEndedAtNanoGPT() = timed {
        val key = made("key")
        Web { if (it.path == "/oauth/revoke") says("{}") else says(json("key" to key, "client_id" to "issued").toString()) }.use { web ->
            val kit = Kit(web.base)
            val a = SignInAttempt(kit.nano)
            a.url(9)
            val name = kit.signIns.finish(a, "${a.redirect}?code=c&state=${a.state}".toHttpUrl(), http).name
            assertEquals(key, kit.keys.key(name))
            val sent = parseObject(web.asked.single().body)!!
            assertTrue(web.asked[0].path == "/api/v1/auth/keys" && sent.text("code") == "c" && sent.text("code_verifier") == a.verifier)
            assertTrue(kit.nano.revoke(kit.signIns.record(name)!!, http))
            assertTrue(web.asked[1].form.run { get("token") == key && get("client_id") == "issued" })
        }
    }

    /** Signing in to a second account again mustn't come back with whichever the browser knows. */
    @Test fun aPageOpensWithNobodySignedInWhereItCouldBeTheWrongAccount() {
        assertEquals(listOf(false, true), listOf(0, 1).map { PhoneAccountBook.fresh(it, again = false) })
        assertEquals(listOf(false, true), listOf(1, 2).map { PhoneAccountBook.fresh(it, again = true) })
    }

    /** Kilo's profile couldn't be read: the sign-in may be somebody else's. */
    @Test fun aSignInThatDoesntSayWhoseItIsReplacesNobodys() = timed {
        val old = made("run")
        Web { when (it.path) { "/revoke" -> says(""); "/token" -> says(issued("run", "theirs")); else -> says("{}", 503) } }.use { web ->
            val kit = Kit(web.base)
            kit.put(record(old, 600), "kilo#a")
            val a = SignInAttempt(kit.kilo)
            a.url(9)
            val said = fails<PhoneProviderError> { kit.signIns.finish(a, "${a.redirect}?code=c&state=${a.state}&iss=${KiloSignIn.ISSUER}".toHttpUrl(), http, "kilo#a") }
            assertTrue(said.message, said.message.contains("didn't say whose"))
            assertTrue(kit.keys.key("kilo#a") == old && kit.signIns.record("kilo#a")?.refresh == "r1")
            assertEquals("and what came isn't left open", listOf("theirs"), web.asked.filter { it.path == "/revoke" }.map { it.form["token"] })
        }
    }

    @Test fun anotherAccountThanTheOneAskedForIsSaidAndAReplacedSignInIsEnded() = timed {
        val kilo = PhoneCatalog.provider("kilo")!!
        Web { says("") }.use { web ->
            val kit = Kit(web.base)
            fun ended() = web.asked.filter { it.path == "/revoke" }.map { it.form["token"] }
            kit.put(record(made("run"), 600), "kilo#a")
            val r = SignInRecord("grace", made("run"), "g1", subject = "2")
            val first = kit.signIns.keep(r, "kilo", "kilo#a")
            assertTrue(first.other && first.name != "kilo#a" && first.old == null)
            kit.book.kept(first, kilo, "kilo#a", setOf("kilo#a"))
            val said = kit.book.state.value
            assertEquals("You signed in to grace, so that account was added. ada is as it was.", said.notes["kilo"])
            assertEquals(said.notes["kilo"], said.advice["kilo"])
            assertEquals("ada", kit.signIns.record("kilo#a")?.name)

            val again = kit.signIns.keep(r.copy(token = made("run"), refresh = "g2"), "kilo", first.name)
            assertTrue(!again.other && again.name == first.name && again.old?.refresh == "g1")
            kit.book.clearNote("kilo")
            kit.book.kept(again, kilo, first.name, setOf("kilo#a", first.name))
            assertNull(kit.book.state.value.notes["kilo"])
            until { ended() == listOf("g1") }
        }
    }

    @Test fun aKeyPastedOverASignInEndsIt() = timed {
        val was = made("key")
        val key = made("key")
        Web { says("{}") }.use { web ->
            val kit = Kit(web.base)
            kit.put(SignInRecord(token = was, client = "issued"), "nanogpt#a")
            assertEquals("nanogpt#a", kit.book.save(key, PhoneCatalog.provider("nanogpt")!!, into = "nanogpt#a"))
            assertTrue(kit.keys.key("nanogpt#a") == key && kit.signIns.record("nanogpt#a") == null)
            until { web.asked.any { it.path == "/oauth/revoke" && it.form["token"] == was && it.form["client_id"] == "issued" } }
        }
    }

    @Test fun theSameKeyPastedTwiceIsOneAccountAndAnotherIsTwo() {
        val kit = Kit()
        val groq = PhoneCatalog.provider("groq")!!
        val key = made("key")
        val first = kit.book.save(key, groq)
        assertEquals(first, kit.book.save(" $key\n", groq))
        assertNotEquals(first, kit.book.save(made("key"), groq))
        assertEquals(2, kit.book.all().size)
    }

    /** OpenRouter's sign-in gives a key: the account is one signed in to all the same. */
    @Test fun anOpenRouterAccountCanBeSignedInToAgain() = timed {
        var key = made("key")
        var who = made("user")
        Web { says(json("key" to key, "user_id" to who).toString()) }.use { web ->
            val kit = Kit(web.base)
            suspend fun signIn(again: String? = null) = kit.signIns.keep(OpenRouterSignIn.key("c", "v", http, web.base), "openrouter", again)
            val name = signIn().name
            val first = key
            assertTrue(kit.book.all().single().run { signedIn && !ended } && kit.keys.key(name) == first)
            assertEquals(first, kit.tokens.token(name))
            key = made("key")
            val second = key
            val again = signIn(name)
            assertTrue(again.name == name && !again.other && again.old?.token == first && kit.keys.key(name) == second)
            key = made("key")
            who = made("user")
            val other = signIn(name)
            assertTrue("somebody else's key isn't put there", other.other && other.name != name && kit.keys.key(name) == second)
            assertNull(kit.tokens.token(name, refused = second))
        }
    }

    @Test fun aPastedKeyASignInReplacesIsSaidToBeLeftAtTheService() {
        val kit = Kit()
        val router = PhoneCatalog.provider("openrouter")!!
        kit.keys.save(made("key"), "openrouter#a")
        val kept = kit.signIns.keep(SignInRecord(token = made("key"), subject = made("user")), "openrouter", "openrouter#a")
        assertTrue(kept.pasted && kept.name == "openrouter#a" && kept.old == null)
        kit.book.kept(kept, router, "openrouter#a", setOf("openrouter#a"))
        assertEquals("The earlier key stays in your OpenRouter account until you delete it there.", kit.book.state.value.notes["openrouter"])
    }

    // Tokens

    @Test fun aTokenIsRenewedOnceHoweverManyAskAndItsNextRenewalTokenKept() = timed {
        val fresh = made("run")
        val marked = CopyOnWriteArrayList<Boolean?>()
        var kit: Kit? = null
        Web { marked += kit!!.signIns.record("kilo")?.spent; says(issued(fresh, "r2")) }.use { web ->
            val k = Kit(web.base).also { kit = it }
            k.put(record(made("run"), 30), "kilo")
            assertEquals(setOf<String?>(fresh), List(8) { async(Dispatchers.Default) { k.tokens.token("kilo") } }.awaitAll().toSet())
            assertEquals("marked before it's sent: closed now, the app doesn't send it twice", listOf<Boolean?>(true), marked.toList())
            val form = web.asked.single().form
            assertTrue(form["grant_type"] == "refresh_token" && form["refresh_token"] == "r1" && "client_secret" !in form)
            assertTrue(k.keys.key("kilo") == fresh && k.signIns.record("kilo")!!.run { refresh == "r2" && name == "ada" && !spent })
            assertEquals(fresh, k.tokens.token("kilo"))
            assertEquals(fresh, k.tokens.token("kilo", refused = "an older one"))
            assertEquals(1, web.asked.size)
        }
    }

    @Test fun aServicesBadMomentSignsNobodyOut() = timed {
        var status = 0
        Web { says("{}", status) }.use { web ->
            val hub = HuggingFaceSignIn(web.base)
            for (passing in listOf(408, 429, 503)) {
                // 408 is asked again by itself only where that's allowed: a form is sent once.
                status = passing
                web.asked.clear()
                fails<PhoneProviderError> { hub.renew(record("old", 60), http) }
                assertEquals("$passing", 1, web.asked.size)
            }
            status = 400
            fails<SignInFailure.Ended> { hub.renew(record("old", 60), http) }
        }
    }

    @Test fun aSignInTheServiceEndedStaysToSignInToAgain() = timed {
        Web { says("""{"error":"invalid_grant"}""", 400) }.use { web ->
            val kit = Kit(web.base)
            kit.put(record(made("run"), 1), "kilo#a")
            fails<PhoneProviderError> { kit.tokens.token("kilo#a") }
            assertTrue(kit.signIns.record("kilo#a")!!.run { ended && name == "ada" && token.isEmpty() && refresh == null } && !kit.keys.has("kilo#a"))
            assertTrue(kit.book.all().single().ended)
            val fresh = record(made("new"), 600)
            assertEquals("kilo#a", kit.signIns.keep(fresh, "kilo", "kilo#a").name)
            assertEquals(fresh.token, kit.keys.key("kilo#a"))
            assertFalse(kit.book.all().single().ended)
        }
    }

    /** The user signs in again as a renewal is under way: the new sign-in stays, and what the renewal brought is ended. */
    @Test fun aRenewalThatEndsLateDoesntReplaceANewSignIn() = timed {
        for (status in listOf(200, 502, 400)) {
            val new = made("run")
            var kit: Kit? = null
            Web {
                if (it.path == "/revoke") return@Web says("")
                kit!!.signIns.keep(SignInRecord("ada", new, "n1", System.currentTimeMillis() + 600_000, subject = "1"), "kilo", "kilo")
                says(if (status == 200) issued(made("late"), "r2") else "{}", status)
            }.use { web ->
                val k = Kit(web.base).also { kit = it }
                k.put(record(made("run"), 1), "kilo")
                assertEquals("$status", new, k.tokens.token("kilo"))
                assertTrue("$status", k.keys.key("kilo") == new && k.signIns.record("kilo")?.refresh == "n1")
                assertEquals("$status", if (status == 200) listOf("r2") else emptyList(), web.asked.filter { it.path == "/revoke" }.map { it.form["token"] })
            }
        }
    }

    /**
     * Kilo ends a sign-in whose renewal token is used twice, so one that may have been used isn't. It's
     * kept for one thing: ending the sign-in at Kilo when the account is removed.
     */
    @Test fun aRenewalWhoseAnswerWasLostIsntAskedForTwiceButStillEndsTheSignIn() = timed {
        // An answer that never comes, too: the network layer would send it again by itself.
        for (lost in listOf(says("", 502), says("").setSocketPolicy(SocketPolicy.DISCONNECT_AFTER_REQUEST))) {
            val old = made("run")
            Web { if (it.path == "/revoke") says("") else lost }.use { web ->
                val kit = Kit(web.base)
                fun asked() = web.asked.count { it.path == "/token" }
                kit.put(record(old, 60), "kilo#a")
                assertEquals("used while it lasts", old, kit.tokens.token("kilo#a"))
                assertEquals(old, kit.tokens.token("kilo#a"))
                assertEquals(1, asked())
                fails<PhoneProviderError> { kit.tokens.token("kilo#a", refused = old) }
                assertTrue(asked() == 1 && kit.signIns.record("kilo#a")?.ended == true && !kit.keys.has("kilo#a"))
                kit.book.remove(kit.book.all().single())
                assertEquals(listOf("r1"), web.asked.filter { it.path == "/revoke" }.map { it.form["token"] })
                assertNull(kit.signIns.record("kilo#a"))
            }
        }
    }

    @Test fun aRenewalAskedForTooSoonWaitsAndOneThatNeverLeftEndsNothing() = timed {
        val fresh = made("run")
        val waited = AtomicInteger()
        val asked = AtomicInteger()
        val web = Web { if (asked.incrementAndGet() == 1) says("{}", 429) else says(issued(fresh, "r2")) }
        val kit = Kit(web.base, pause = { waited.incrementAndGet() })
        val r = record("old", 1)
        web.use { assertEquals(fresh, kit.kilo.renew(r, http).token) }
        assertEquals(1, waited.get())
        // Nothing answers there any more.
        kit.put(r, "kilo")
        fails<PhoneProviderError> { kit.tokens.token("kilo") }
        assertTrue("it can be asked again", kit.signIns.record("kilo")!!.run { refresh == "r1" && !ended && !spent })
    }

    private suspend fun say(p: PhoneProvider): String =
        p.answer(PhoneAsk("m", null, "", listOf(PhoneMessage(PhoneMessage.Role.USER, "q")), thread = "thread-1")).toList()
            .filterIsInstance<PhoneEvent.Text>().joinToString("") { it.text }

    @Test fun aRefusedSignInsTurnIsSentAgainOnceWithANewToken() = timed {
        val answer = "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n"
        Web { if (it.auth == "Bearer old") says("{}", 401) else says(answer) }.use { web ->
            val go = PhoneCatalog.provider("opencode-go")!!.copy(baseURL = "${web.base}/v1")
            fun chat(renewed: suspend (String?) -> String?) = OpenAIChatProvider(go, "k", http, renewed = renewed)
            assertEquals("ok", say(chat { if (it == null) "old" else "new" }))
            assertEquals(listOf("Bearer old", "Bearer new"), web.asked.map { it.auth })
            for (r in web.asked) assertTrue(r.header("User-Agent")!!.startsWith("Trek/") && r.header("x-opencode-session") == "thread-1")
            web.asked.clear()
            assertTrue(fails<PhoneProviderError> { say(chat { "old" }) }.message.contains("refused the sign-in"))
            assertEquals("the same token isn't sent twice", 1, web.asked.size)
            web.asked.clear()
            assertTrue(fails<PhoneProviderError> { say(chat { null }) }.message.contains("sign-in has ended"))
            assertTrue("signed out since the turn began: not the key it began with", web.asked.isEmpty())
        }
    }

    // Limits and usage

    @Test fun goingTooFastIsntTheLimitUnlessTheAccountSaysItsOut() = timed {
        val resets = System.currentTimeMillis() + 1_800_000
        var status = 429
        var out = false
        Web { says("""{"error":{"message":"slow down"}}""", status) }.use { web ->
            val chat = OpenAIChatProvider(PhoneCatalog.provider("minimax")!!.copy(baseURL = "${web.base}/v1"), "k", http, usage = { AccountUsage(lines = listOf("x"), out = out, resets = resets) })
            assertFalse(fails<PhoneProviderError> { say(chat) } is PhoneLimitReached)
            out = true
            assertEquals(resets, fails<PhoneLimitReached> { say(chat) }.resets)
            out = false
            status = 402
            val limit = fails<PhoneLimitReached> { say(chat) }
            assertTrue(limit.resets == null && limit.message.startsWith("Your MiniMax plan's usage limit was reached."))
        }
    }

    @Test fun anthropicsCreditRunningOutIsALimitAndItsRateLimitIsnt() {
        assertTrue(AnthropicProvider.ranOut(400, """{"error":{"type":"invalid_request_error","message":"Your credit balance is too low to access the Anthropic API."}}"""))
        assertFalse(AnthropicProvider.ranOut(429, "{}"))
        assertFalse(AnthropicProvider.ranOut(400, """{"error":{"message":"max_tokens is too large"}}"""))
    }

    @Test fun anAccountIsOutUntilItsResetOrForAnHour() {
        var now = 1_000_000_000L
        val limits = PhoneLimits(MapPrefs(), { now })
        limits.mark("a", null)
        now += 3_500_000
        assertTrue(limits.isOut("a"))
        now += 200_000
        assertFalse(limits.isOut("a"))
        limits.mark("a", now + 9_000_000)
        now += 8_000_000
        assertTrue(limits.isOut("a"))
        limits.clear("a")
        assertFalse(limits.isOut("a"))
    }

    @Test fun theLastSevenDaysAreCountedPerAccount() {
        val day = 86_400_000L
        var now = 20_000 * day + 1000
        val tally = PhoneTally(MapPrefs()) { now }
        now -= 9 * day
        tally.add("a", 900)
        now += 6 * day
        tally.add("a", 1000)
        now += 3 * day
        tally.add("a", 500)
        assertEquals(PhoneTally.Week(2, 1500), tally.week("a"))
        assertTrue(tally.week("ax").words == null && tally.week("a").words!!.startsWith("2 answers"))
    }

    @Test fun eachServicesUsageIsReadAsItSaysIt() {
        fun read(provider: String, body: String) = PhoneUsage.parse(body, provider)
        val at = 1_798_020_000_000
        val mini = read("minimax", """{"base_resp":{"status_code":0},"model_remains":[{"current_interval_status":2,"current_interval_used_percent":100,"end_time":$at,"current_weekly_status":3,"current_weekly_used_percent":4}]}""")!!
        assertTrue(mini.limits.map { it.label } == listOf("5-hour limit") && mini.out && mini.limits[0].resets_at == at && mini.resets == at)
        val go = read("opencode-go", """{"usage":{"rolling":{"percent":24,"resetsAt":"2026-12-22T10:00:00.000Z","status":"ok"},"monthly":{"percent":41,"status":"ok"}}}""")!!
        assertTrue(go.limits.map { it.percent } == listOf(24.0, 41.0) && go.limits[0].resets_at != null && !go.out)
        val ollama = read("ollama-cloud", """{"included":{"balance_usd":0,"allowance_usd":20},"purchased":{"balance_usd":"5"}}""")!!
        assertEquals("bought credits carry on", Triple(100.0, false, listOf("$5.00 of bought credits left")), Triple(ollama.limits.first().percent, ollama.out, ollama.lines))
        assertEquals(true, read("kilo", """{"balance":{"credits":0,"isDepleted":true}}""")?.out)
        assertEquals(listOf("$7.50 left"), read("nanogpt", """{"usd_spendable_balance":7.5}""")?.lines)
        assertTrue(read("deepseek", """{"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":"110.00"}]}""")!!.lines.first().endsWith("110.00 left"))
        val router = read("openrouter", """{"data":{"usage_monthly":3.2,"limit":10,"limit_remaining":2.5}}""")!!
        assertTrue(router.lines == listOf("$3.20 used this month") && router.limits.first().percent == 75.0)
        for (p in PhoneUsage.TOLD) {
            assertTrue(p, read(p, "{}") == null && read(p, """{"error":"x"}""") == null)
            assertEquals(p, "https", PhoneUsage.request(p, "t")?.url?.scheme)
        }
    }

    // ChatGPT

    @Test fun aChatGPTThreadStaysOnItsAccountWhenAnotherIsChosen() {
        val prefs = MapPrefs()
        val vault = ChatGPTVault(box(), prefs)
        val lists = PhoneModelLists(prefs)
        val labels = AccountLabels(prefs)
        val accounts = ChatGPTAccounts(ChatGPTService(vault, http, scope), prefs, lists, labels, PhoneLimits(prefs), PhoneTally(prefs)) {}
        fun account(name: String) = ChatGPTAccount(
            name, name, "$name@example.com", idToken = made("id"), accessToken = made("access"), refreshToken = made("refresh"),
            expires = System.currentTimeMillis() + 3_600_000, scopes = ChatGPTSignIn.SCOPES,
        )
        val work = account("work")
        val own = account("own")
        for (a in listOf(work, own)) {
            vault.save(a)
            lists.store(listOf(ModelOption("gpt-6", "GPT-6")), ChatGPTAccounts.list(a.id))
        }
        vault.setActive(work.id)
        val was = accounts.pinned(PhoneAgents.CHATGPT)
        assertEquals(PhoneAgents.chatGPT(work.id), was)
        // The one it's on has to be signed in to again: nothing goes to the other meanwhile.
        vault.save(work.withoutTokens())
        assertEquals(was, accounts.pinned(PhoneAgents.CHATGPT))
        val left = accounts.agents()
        assertEquals(listOf("own@example.com"), left.map { it.account })
        assertNull("and new threads don't start on it unasked", NewThreadStart.choice(left, null, null, null).agent)
        vault.save(work)
        vault.setActive(own.id)
        assertEquals(was, accounts.pinned(was))
        labels.set("Home", ChatGPTAccounts.list(own.id))
        assertEquals(listOf(PhoneAgents.chatGPT(own.id) to "Home", was to "work@example.com"), accounts.agents().map { it.key to it.account })
        assertTrue(PhoneAgents.isChatGPT(was) && !PhoneAgents.isChatGPT("direct:openai"))
    }

    /** The Hugging Face sign-in as it was kept before there could be several accounts. */
    @Test fun anEarlierHuggingFaceSignInIsStillRead() {
        val file = File(folder(), "box")
        val token = made("token")
        val box = box(file)
        box.write(HuggingFace.RECORD, json("name" to "ada", "token" to token, "refresh" to "r1", "expires" to 1_800_000_000_000).toString())
        val keys = PhoneKeys(box) {}
        keys.save(token, HuggingFace.ID)
        val r = SignIns(box, keys).record(HuggingFace.ID)!!
        assertTrue(r.name == "ada" && r.token == token && r.refresh == "r1" && r.expires != null && !r.ended)
        assertEquals("SignInRecord", r.toString())
    }
}
