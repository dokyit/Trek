package dev.trek.mobile.phone

import dev.trek.mobile.model.MapPrefs
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.ui.AgentLogos
import dev.trek.mobile.model.ModelNaming
import java.io.File
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Socket
import java.net.SocketAddress
import java.util.concurrent.atomic.AtomicInteger
import javax.net.SocketFactory
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import okhttp3.Dns
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Models on the phone, as the iPhone's PhoneModelsTests: the providers the desktop calls with a
 * key, their wires and model lists, OpenRouter's sign-in, and the tools a turn can call.
 */
class PhoneModelsTest {
    @Test fun onlyAMatchingCallbackEndsOpenRouterSignIn() {
        val request = OpenRouterSignIn.Request()
        val back = OpenRouterSignIn.CALLBACK
        assertFalse(request.answers(back))
        assertFalse(request.answers("$back?error=cancelled"))
        assertFalse(request.answers("$back?code=old&state=other"))
        assertTrue(request.answers("$back?error=cancelled&state=${request.state}"))
        assertTrue(request.answers("$back?code=ok&state=${request.state}"))
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    @After fun stop() = scope.cancel()

    private fun user(text: String, vararg pictures: Picture) = PhoneMessage(PhoneMessage.Role.USER, text, pictures.toList())
    private fun assistant(text: String, vararg calls: PhoneToolCall, reasoning: String? = null) =
        PhoneMessage(PhoneMessage.Role.ASSISTANT, text, calls = calls.toList(), reasoning = reasoning)
    private fun provider(id: String) = PhoneCatalog.provider(id)!!

    // Providers

    @Test fun theProvidersAreTheDesktopsCloudProvidersWithTheSameIdsAndAddresses() {
        val source = repoFile("crates/trek-core/src/catalog.rs").readText()
        val chunks = source.substringAfter("pub const DIRECT_PROVIDERS").substringBefore("\n];").split("DirectProvider {").drop(1)
        fun String.field(name: String) = substringAfter("$name: \"").substringBefore('"')
        val cloud = chunks.filter { "local: true" !in it }.map { it.field("id") to it.field("base_url") }
        assertEquals(8, cloud.size)
        assertEquals("same providers, same order, same addresses", cloud, PhoneCatalog.desktop.map { it.id to it.baseURL })
        assertEquals("and the ones only the phone offers", cloud.map { it.first } + "huggingface" + PhoneCatalog.plans.map { it.id }, PhoneCatalog.providers.map { it.id })
        for (p in PhoneCatalog.providers) assertNotNull("${p.id} has its logo", AgentLogos.of(p.agentKey))
    }

    @Test fun aModelListKeepsChatModelsNamedAsTheProviderNamesThem() {
        val openai = """{"data":[{"id":"gpt-5.5","created":20},{"id":"text-embedding-3-large","created":30},{"id":"gpt-5.5-mini","created":25},{"id":"whisper-1"},{"id":"o4-mini","created":10},{"id":"gpt-image-1"},{"id":"dall-e-3"}]}"""
        val models = PhoneCatalog.models(openai, "openai")
        assertEquals("newest first, no embeddings, speech or images", listOf("gpt-5.5-mini", "gpt-5.5", "o4-mini"), models.map { it.id })
        assertEquals("GPT-5.5 Mini", models.first().label)
        assertTrue(models.all { it.efforts == PhoneCatalog.REASONING_EFFORTS })

        val google = """{"data":[{"id":"models/gemini-3-pro","display_name":"Gemini 3 Pro"},{"id":"models/text-embedding-004"},{"id":"models/imagen-4"}]}"""
        assertEquals("Google's `models/` prefix goes", listOf("gemini-3-pro" to "Gemini 3 Pro"), PhoneCatalog.models(google, "google").map { it.id to it.label })

        val router = """{"data":[{"id":"anthropic/claude-opus-5-5","name":"Anthropic: Claude Opus 5.5","created":2,"supported_parameters":["tools","reasoning"],"reasoning":{"supported_efforts":["high","max","low"]}},{"id":"meta/llama","name":"Llama","created":1,"supported_parameters":["tools"]}]}"""
        val r = PhoneCatalog.models(router, "openrouter")
        assertEquals(listOf("Anthropic: Claude Opus 5.5", "Llama"), r.map { it.label })
        assertEquals("efforts as its list says, ones the wire takes", listOf(listOf("low", "high"), emptyList()), r.map { it.efforts })
        val makers = """{"data":[{"id":"google/nano-picture","architecture":{"output_modalities":["image","text"]}},{"id":"google/song","architecture":{"output_modalities":["text","audio"]}},{"id":"x/chat:batch","architecture":{"output_modalities":["text"]}},{"id":"openrouter/auto","architecture":{"output_modalities":["text","image"]}},{"id":"x/chat","architecture":{"output_modalities":["text"]}}]}"""
        assertEquals(
            "picture, song and batch models aren't chats; OpenRouter's own router is",
            listOf("openrouter/auto", "x/chat"), PhoneCatalog.models(makers, "openrouter").map { it.id },
        )
        assertTrue(PhoneCatalog.models("nonsense", "groq").isEmpty())
    }

    @Test fun aProviderIsOfferedOnceItHasAKeyAndItsModels() {
        val phone = PhoneModels(MapPrefs(), box(), OkHttpClient(), scope, PhoneStore(folder()))
        val p = provider("groq")
        assertNull("no list read yet: nothing to pick", phone.agent(p))
        phone.lists.store(listOf(ModelOption("llama-3.3-70b-versatile", "Llama 3.3 70B")), p.id)
        val a = phone.agent(p)
        assertTrue(a?.key == "direct:groq" && a.default_model == "llama-3.3-70b-versatile" && a.logo == "groq")
        assertNull("no key, no provider", phone.provider("direct:groq"))
        assertTrue(phone.available().isEmpty())
        phone.keys.save(made("key"), p.id)
        assertNotNull(phone.provider("direct:groq"))
        assertEquals(listOf("direct:groq"), phone.available().map { it.key })
        assertEquals(
            "Anthropic's newest, the default first", listOf("claude-opus-5-6", "claude-sonnet-5-6", "claude-haiku-5-5", "claude-fable-5-2"),
            phone.agent(provider("anthropic"))?.models?.take(4)?.map { it.id },
        )
    }

    @Test fun theChatWireSendsPicturesToolCallsAndTheirResults() {
        val call = PhoneToolCall("call_1", "web_fetch", """{"url":"https://example.com"}""", """{"google":{"thought_signature":"sig"}}""")
        val messages = listOf(
            user("look", Picture(byteArrayOf(1, 2), "image/png")), assistant("", call), PhoneMessage.toolResult(call, "page text"), user("thanks"),
        )
        val p = provider("openai")
        val body = OpenAIChatProvider.body(p, PhoneAsk("gpt-5.5", "high", "Be brief.", messages, PhoneTools.ALL))
        val msgs = body.objects("messages")!!
        assertEquals(listOf("system", "user", "assistant", "tool", "user"), msgs.map { it.text("role") })
        assertEquals("data:image/png;base64,AQI=", msgs[1].objects("content")!![1].obj("image_url")?.text("url"))
        val sent = msgs[2].objects("tool_calls")!![0]
        assertEquals(call.arguments, sent.obj("function")?.text("arguments"))
        assertEquals("Gemini's signature goes back", "sig", sent.obj("extra_content")?.obj("google")?.text("thought_signature"))
        assertEquals(JsonNull, msgs[2]["content"])
        assertTrue(msgs[3].text("tool_call_id") == "call_1" && msgs[3].text("content") == "page text")
        assertEquals("high", body.text("reasoning_effort"))
        assertEquals(1, body.objects("tools")?.size)
        assertEquals(JsonPrimitive(true), body.obj("stream_options")?.get("include_usage"))

        val router = OpenAIChatProvider.body(provider("openrouter"), PhoneAsk("x", "low", "", emptyList()))
        assertEquals("low", router.obj("reasoning")?.text("effort"))
        assertFalse("tools" in router)
        val mistral = OpenAIChatProvider.body(provider("mistral"), PhoneAsk("x", null, "", emptyList()))
        assertFalse("Mistral is sent no stream_options", "stream_options" in mistral)
        assertFalse("tool_choice" in body)
        val last = OpenAIChatProvider.body(p, PhoneAsk("gpt-5.5", null, "", messages, PhoneTools.ALL, final = true))
        assertTrue("the last answer may call nothing", last.text("tool_choice") == "none" && "tools" in last)
    }

    @Test fun deepSeekGetsItsReasoningBackWithItsToolCalls() {
        val call = PhoneToolCall("call_1", "web_fetch", "{}")
        fun reasoning(m: PhoneMessage, id: String = "deepseek"): String? {
            val ask = PhoneAsk("deepseek-reasoner", null, "", listOf(user("q"), m, PhoneMessage.toolResult(call, "r")), PhoneTools.ALL)
            return OpenAIChatProvider.body(provider(id), ask).objects("messages")!![2].text("reasoning_content")
        }
        assertEquals("I should look.", reasoning(assistant("", call, reasoning = "I should look.")))
        assertEquals("any text where none was kept", " ", reasoning(assistant("", call)))
        assertNull("only DeepSeek", reasoning(assistant("", call, reasoning = "x"), "openai"))
        assertNull("only with tool calls", reasoning(assistant("plain")))
    }

    @Test fun theChatStreamPutsToolCallsBackTogether() {
        val s = OpenAIChatStream()
        val events = listOf(
            """{"choices":[{"delta":{"reasoning_content":"hmm"}}]}""",
            """{"choices":[{"delta":{"content":"Let me look."}}]}""",
            """{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c9","function":{"name":"web_fetch","arguments":"{\"url\":"}}]}}]}""",
            """{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"https://a.b\"}"}}]}}]}""",
            """{"choices":[{"delta":{},"finish_reason":"tool_calls"}]}""",
            """{"choices":[],"usage":{"prompt_tokens":12,"completion_tokens":7}}""", "[DONE]",
        ).flatMap { s.take(it, "OpenAI API") } + s.finish("OpenAI API")
        assertTrue(s.sawFinish)
        val call = PhoneToolCall("c9", "web_fetch", """{"url":"https://a.b"}""")
        assertEquals(listOf(PhoneEvent.Reasoning("hmm"), PhoneEvent.Text("Let me look."), PhoneEvent.Call(call), PhoneEvent.Done(null, 12, 7)), events)
        assertEquals("https://a.b", call.input.text("url"))

        fails<PhoneProviderError> { OpenAIChatStream().take("""{"error":{"message":"bad"}}""", "Groq") }
        val p = provider("deepseek")
        assertTrue(OpenAIChatProvider.explain(p, 401, "").contains("DeepSeek refused the API key"))
        assertEquals("Google's array of errors", "no such model", OpenAIChatProvider.explain(p, 400, """[{"error":{"message":"no such model"}}]"""))
        assertEquals("no such model", OpenAIChatProvider.explain(p, 400, """{"error":{"message":"no such model"}}"""))
        assertTrue(OpenAIChatProvider.explain(p, 402, "").contains("out of credit"))
    }

    @Test fun aToolCallFromACutOffOrNamelessAnswerIsNeverRun() {
        val cut = OpenAIChatStream()
        cut.take("""{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"web_fetch","arguments":"{\"url\":\"https://a"}}]}}]}""", "Groq")
        cut.take("""{"choices":[{"delta":{},"finish_reason":"length"}]}""", "Groq")
        fails<PhoneProviderError> { cut.finish("Groq") }

        val nameless = OpenAIChatStream()
        nameless.take("""{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"arguments":"{}"}}]},"finish_reason":"tool_calls"}]}""", "xAI")
        fails<PhoneProviderError> { nameless.finish("xAI") }

        val short = OpenAIChatStream()
        short.take("""{"choices":[{"delta":{"content":"Long answ"},"finish_reason":"length"}]}""", "Groq")
        assertEquals("a cut-off answer without calls just ends", 1, short.finish("Groq").size)
    }

    @Test fun anthropicsLastAnswerMayCallNoTool() {
        val ask = PhoneAsk("claude-sonnet-5-5", null, "", listOf(user("q")), PhoneTools.ALL)
        val body = AnthropicProvider.body(ask.copy(final = true))
        assertTrue(body.obj("tool_choice")?.text("type") == "none" && "tools" in body)
        assertFalse("tool_choice" in AnthropicProvider.body(ask))
    }

    @Test fun anthropicsStreamGivesToolCallsAndKeepsThemInTheAnswer() {
        val s = AnthropicStream()
        fun feed(json: String) = s.take("", json)
        feed("""{"type":"message_start","message":{"usage":{"input_tokens":5}}}""")
        feed("""{"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"toolu_1","name":"web_fetch","input":{}}}""")
        feed("""{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"url\": \"https://"}}""")
        feed("""{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"x.org\"}"}}""")
        assertTrue("not before the answer is known to stand", feed("""{"type":"content_block_stop","index":0}""").isEmpty())
        feed("""{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":9}}""")
        val end = feed("""{"type":"message_stop"}""")
        val call = (end.first() as PhoneEvent.Call).call
        assertTrue(call.id == "toolu_1" && call.input.text("url") == "https://x.org")
        val done = end.last() as PhoneEvent.Done
        assertTrue(done.input == 5 && done.output == 9 && !done.refused)
        val blocks = json("blocks" to parseJson(done.raw!!)).objects("blocks")!!
        assertEquals("the call goes back whole", "https://x.org", blocks[0].obj("input")?.text("url"))
    }

    @Test fun anthropicsBodyPutsToolResultsFirstInOneUserMessage() {
        val call = PhoneToolCall("toolu_1", "web_fetch", """{"url":"https://x.org"}""")
        // An answer from another provider (no Anthropic blocks), its tool's result, then the user.
        val messages = listOf(user("read it"), assistant("Reading.", call), PhoneMessage.toolResult(call, "nope", failed = true), user("and?"))
        val body = AnthropicProvider.body(PhoneAsk("claude-opus-5-5", null, "s", messages, PhoneTools.ALL))
        val msgs = body.objects("messages")!!
        assertEquals(listOf("user", "assistant", "user"), msgs.map { it.text("role") })
        assertEquals(listOf("text", "tool_use"), msgs[1].objects("content")!!.map { it.text("type") })
        val last = msgs[2].objects("content")!!
        assertEquals(listOf("tool_result", "text"), last.map { it.text("type") })
        assertTrue(last[0].text("tool_use_id") == "toolu_1" && last[0]["is_error"] == JsonPrimitive(true))
        val tool = body.objects("tools")!!.first()
        assertTrue(tool.text("name") == "web_fetch" && tool["input_schema"] is JsonObject)
    }

    // Keys

    @Test fun aKeyIsKeptUntilItsRemoved() {
        val file = File(folder(), "box")
        val key = made("key")
        val changed = mutableListOf<String>()
        val keys = PhoneKeys(box(file)) { changed.add(it) }
        assertTrue(keys.save(" $key\n", "groq"))
        assertEquals(key, keys.key("groq"))
        assertEquals("and the next time Trek opens", key, PhoneKeys(box(file)) {}.key("groq"))
        assertNull(keys.key("openai"))
        assertTrue(keys.remove("groq"))
        assertNull(keys.key("groq"))
        assertNull(PhoneKeys(box(file)) {}.key("groq"))
        assertEquals(listOf("groq", "groq"), changed)
    }

    // OpenRouter sign-in

    @Test fun openRoutersSignInUsesPkceAndChecksItsState() {
        // Worked out by Python's hashlib, not by the code under test.
        assertEquals("f0tVSCl_69o9vkeUz_0267ae45M5O6coMzP_7es4YCs", Pkce.challenge("trek-pkce-check-0123456789-abcdefghijklmnopqrstuvwxyz"))
        val r = OpenRouterSignIn.Request()
        assertTrue(r.verifier.length >= 43 && r.verifier.all { it.isLetterOrDigit() || it == '-' || it == '_' })
        val url = r.url.toHttpUrl()
        assertTrue(url.host == "openrouter.ai" && url.encodedPath == "/auth")
        assertEquals("https://trekdesktop.com/auth/openrouter", url.queryParameter("callback_url"))
        assertEquals(Pkce.challenge(r.verifier), url.queryParameter("code_challenge"))
        assertEquals("S256", url.queryParameter("code_challenge_method"))
        assertEquals(r.state, url.queryParameter("state"))
        assertFalse("the verifier never goes in a URL", r.url.contains(r.verifier))
        assertEquals("abc", r.code("trek-openrouter://callback?code=abc&state=${r.state}"))
        // Another sign-in's answer is refused, and so is one with no code.
        fails<PhoneProviderError> { r.code("trek-openrouter://callback?code=abc&state=else") }
        fails<PhoneProviderError> { r.code("trek-openrouter://callback") }
    }

    // Tools

    /** Names as a test has them, by the addresses they point to. */
    private class Names(private val of: (String) -> List<String>) : Dns {
        override fun lookup(hostname: String): List<InetAddress> = of(hostname).map { InetAddress.getByAddress(hostname, InetAddress.getByName(it).address) }
    }

    /** Whatever address is connected to, the stand-in is what answers there. */
    private class Everywhere(private val standIn: Int) : SocketFactory() {
        override fun createSocket(): Socket = object : Socket() {
            override fun connect(endpoint: SocketAddress?, timeout: Int) = super.connect(InetSocketAddress(InetAddress.getByName("127.0.0.1"), standIn), timeout)
        }
        override fun createSocket(host: String?, port: Int): Socket = createSocket()
        override fun createSocket(host: String?, port: Int, localHost: InetAddress?, localPort: Int): Socket = createSocket()
        override fun createSocket(host: InetAddress?, port: Int): Socket = createSocket()
        override fun createSocket(address: InetAddress?, port: Int, localAddress: InetAddress?, localPort: Int): Socket = createSocket()
    }

    private fun tools(web: Web, deadlineMs: Long = 10_000, names: (String) -> List<String>) =
        PhoneTools(OkHttpClient.Builder().socketFactory(Everywhere(web.port)).build(), Names(names), deadlineMs)

    @Test fun webFetchReadsPublicPagesOnly() = timed {
        for (host in listOf("127.1", "010.0.0.1", "0x7f.1", "localhost", "router.local", "10.0.0.1", "192.168.1.1", "172.20.3.4", "127.0.0.1", "169.254.1.1", "[::1]", "fd00::1", "fe80::1", "fe80::1%en0", "printer", "100.100.1.1")) {
            assertTrue(host, PhoneTools.isPrivate(host))
        }
        for (host in listOf("example.com", "8.8.8.8", "172.32.0.1", "trekdesktop.com", "2606:4700::1111")) assertFalse(host, PhoneTools.isPrivate(host))
        Web { says("the page") }.use { web ->
            val tools = tools(web) { listOf("93.184.215.14") }
            suspend fun run(name: String, arguments: String) = tools.run(PhoneToolCall("c", name, arguments), 1000)
            val local = run("web_fetch", """{"url":"http://192.168.0.1/admin"}""")
            assertTrue(local.output, local.failed && local.output.contains("private or local"))
            assertTrue(run("web_fetch", """{"url":"file:///etc/hosts"}""").failed)
            val unknown = run("bash", "{}")
            assertTrue(unknown.failed && unknown.output.contains("web_fetch"))
            assertTrue("nothing was asked for", web.asked.isEmpty())
            assertEquals(ToolAnswer("the page", false), run("web_fetch", """{"url":"http://public.example/"}"""))
        }
    }

    @Test fun aPublicNameThatPointsInsideIsntFetched() = timed {
        Web { says("secret") }.use { web ->
            // One address inside among public ones is enough.
            for (addresses in listOf(listOf("10.20.30.40"), listOf("93.184.215.14", "10.20.30.40"))) {
                val out = tools(web) { addresses }.fetch("http://inside.example/wiki", 1000)
                assertTrue(out.output, out.failed && out.output.contains("10.20.30.40") && out.output.contains("private or local"))
            }
            assertTrue("the page was requested", web.asked.isEmpty())
        }
    }

    /** A name that was public when it was first looked up and points inside the next time (rebinding). */
    @Test fun aNameThatMovesInsideIsntFollowedThere() = timed {
        Web { says("the page").setHeader("Connection", "close") }.use { web ->
            val looked = AtomicInteger()
            val tools = tools(web) { listOf(if (looked.getAndIncrement() == 0) "93.184.215.14" else "192.168.1.1") }
            assertEquals(ToolAnswer("the page", false), tools.fetch("http://rebind.example/", 1000))
            val out = tools.fetch("http://rebind.example/", 1000)
            assertTrue(out.output, out.failed && out.output.contains("192.168.1.1") && out.output.contains("private or local"))
            assertEquals(1, web.asked.size)
        }
    }

    @Test fun aRedirectInsideIsRefusedBeforeItsFollowed() = timed {
        Web { if (it.host == "outside.example") says("", 302).setHeader("Location", "http://inside.example/admin") else says("secret") }.use { web ->
            val out = tools(web) { listOf(if (it == "inside.example") "192.168.1.1" else "93.184.215.14") }.fetch("http://outside.example/", 1000)
            assertTrue(out.output, out.failed && out.output.contains("redirected") && out.output.contains("192.168.1.1"))
            assertEquals("the private address wasn't asked", listOf("outside.example"), web.asked.map { it.host })
        }
    }

    @Test fun aPageThatNeverEndsIsStoppedAtTheDeadline() = timed {
        // It says there's more, and sends no more.
        Web { says("a little").setHeader("Content-Length", 1000) }.use { web ->
            val started = System.nanoTime()
            val out = tools(web, deadlineMs = 300) { listOf("93.184.215.14") }.fetch("http://slow.example/", 1000)
            assertTrue(out.output, out.failed && out.output.contains("took longer"))
            // By the deadline, not by the client's own 10 s of silence.
            assertTrue((System.nanoTime() - started) / 1_000_000 < 9_000)
        }
    }

    @Test fun aPageIsReadAsText() {
        val html = "<html><head><title>T</title><style>p{}</style></head><body><script>alert(1)</script><h1>Title</h1><p>One &amp; two</p><ul><li>a</li><li>b</li></ul></body></html>"
        assertEquals("Title\nOne & two\n- a\n- b", PhoneTools.text(html))
        val page = "https://www.swift.org/blog"
        assertEquals(Triple("web", "Read www.swift.org", page), PhoneTools.title(PhoneToolCall("c", "web_fetch", """{"url":"$page"}""")))
    }

    @Test fun modelsAreFoundByEveryWordInAnyOrder() {
        val models = listOf(ModelOption("anthropic/claude-opus-5-5", "Claude Opus 5.5"), ModelOption("openai/gpt-5", "GPT-5"))
        assertEquals(listOf("anthropic/claude-opus-5-5"), ModelNaming.filter(models, "opus claude").map { it.id })
        assertEquals(listOf("openai/gpt-5"), ModelNaming.filter(models, "OPENAI").map { it.id })
        assertEquals(models, ModelNaming.filter(models, "  "))
        assertEquals(emptyList<ModelOption>(), ModelNaming.filter(models, "opus gpt"))
    }
}
