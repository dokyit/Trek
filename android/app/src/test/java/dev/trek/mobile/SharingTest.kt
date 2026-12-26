package dev.trek.mobile

import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.MapPrefs
import dev.trek.mobile.model.PickedFile
import dev.trek.mobile.model.Sharing
import dev.trek.mobile.model.SharedWith
import dev.trek.mobile.model.SharingConsent
import dev.trek.mobile.model.SharingRecipient
import dev.trek.mobile.model.SharingWords
import dev.trek.mobile.model.sharedWith
import dev.trek.mobile.phone.CustomServer
import dev.trek.mobile.phone.PhoneAgents
import dev.trek.mobile.phone.PhoneHost
import dev.trek.mobile.phone.PhoneModels
import dev.trek.mobile.phone.PhoneStore
import dev.trek.mobile.phone.SealedBox
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.proto.AnswerResponse
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.OpenSideChat
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.QA
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The question before the user's words first leave the phone: the iPhone's SharingTests. */
class SharingTest {
    private val claude = SharingRecipient.of("claude-code", "Claude Code")
    private val codex = SharingRecipient.of("codex", "Codex")
    private val prefs = MapPrefs()

    @Test fun theFirstSendAsksAndANoIsNotRemembered() {
        val sharing = Sharing(prefs)
        var answer: Boolean? = null
        sharing.ask(claude, "Studio") { answer = it }
        assertNull("nothing goes before a yes", answer)
        val waiting = sharing.waiting.value!!
        assertEquals(claude to "Studio", waiting.ask.recipient to waiting.ask.machine)
        sharing.answer(waiting, allow = false)
        assertEquals(false, answer)
        assertNull(sharing.waiting.value)
        assertNull(SharingConsent.load(prefs))
    }

    @Test fun aYesIsRememberedForThatProviderOnly() {
        val sharing = Sharing(prefs)
        sharing.ask(claude, "Studio") {}
        sharing.answer(sharing.waiting.value!!, allow = true)
        var again: Boolean? = null
        Sharing(prefs).ask(claude, "Studio") { again = it }
        assertEquals("a new launch doesn't ask again", true, again)

        // Codex sends to OpenAI, which the first sheet never named.
        assertFalse(sharing.allows(codex))
        sharing.ask(codex, "Studio") {}
        sharing.answer(sharing.waiting.value!!, allow = true)
        assertEquals(listOf("anthropic", "openai"), sharing.consent.value?.recipients)
    }

    @Test fun aNewWordingAsksAgain() {
        val old = SharingConsent(SharingConsent.CURRENT - 1, listOf("anthropic", "openai"), 1)
        SharingConsent.save(old, prefs)
        val sharing = Sharing(prefs)
        assertFalse(old.stands || sharing.allows(claude))
        sharing.ask(claude, "Studio") {}
        sharing.answer(sharing.waiting.value!!, allow = true)
        // The yes to the old wording isn't carried over.
        assertEquals(listOf("anthropic"), sharing.consent.value?.recipients)
    }

    @Test fun withdrawingAsksAgain() {
        val sharing = Sharing(prefs)
        sharing.ask(claude, "Studio") {}
        sharing.answer(sharing.waiting.value!!, allow = true)
        val line = sharing.consent.value!!.line()
        assertTrue(line, line.startsWith("Allowed ") && line.endsWith(": Anthropic"))
        sharing.withdraw()
        assertNull(SharingConsent.load(prefs))
        assertFalse(sharing.allows(claude))
    }

    /** One question at a time: what waited on an earlier one didn't go, and an old sheet's answer does nothing. */
    @Test fun aSecondQuestionEndsTheFirst() {
        val sharing = Sharing(prefs)
        var first: Boolean? = null
        var second: Boolean? = null
        sharing.ask(claude, "Studio") { first = it }
        val old = sharing.waiting.value!!
        sharing.ask(codex, "Studio") { second = it }
        assertEquals(false, first)
        sharing.answer(old, allow = true)
        assertNull(second)
        assertNull(sharing.consent.value)
    }

    @Test fun onlyWhatCarriesTheUsersWordsIsHeld() {
        assertEquals(SharedWith.Thread("t"), ClientMessage.Send("t", "hi", null).sharedWith)
        assertEquals(SharedWith.Agent("codex"), ClientMessage.NewThread("p", "codex", null, "hi", false).sharedWith)
        assertEquals(SharedWith.Thread("t"), ClientMessage.Answer("t", "q", AnswerResponse.Questions(listOf(QA("Which branch?", "main")))).sharedWith)
        assertEquals(SharedWith.Thread("t"), ClientMessage.Answer("t", "q", AnswerResponse.Plan(false, "Shorter")).sharedWith)
        assertEquals(SharedWith.Thread("t"), ClientMessage.SubAgentAction("t", "c", "message", "Try again").sharedWith)
        // What the rows and the side chat send: asked again, a queued message changed or sent, a side chat's first words.
        for (words in listOf(
            ClientMessage.TurnAction("t", "i", "retry"), ClientMessage.QueueAction("t", 0, false, "old", "edit", "new"),
            ClientMessage.QueueAction("t", 0, false, "old", "send"), ClientMessage.QueueAction("t", 0, false, "old", "read_now"),
            OpenSideChat("t", "Why?"),
            ClientMessage.Answer("t", "q", AnswerResponse.Secret("x")),
        )) assertEquals(words::class.simpleName, SharedWith.Thread("t"), words.sharedWith)
        for (tap in listOf(
            ClientMessage.TurnAction("t", "i", "undo"), ClientMessage.TurnAction("t", "i", "fork"), OpenSideChat("t"),
            ClientMessage.QueueAction("t", 0, false, "old", "remove"), ClientMessage.Answer("t", "q", AnswerResponse.Secret(null)),
            ClientMessage.Answer("t", "q", AnswerResponse.Plan(true, null)), ClientMessage.SubAgentAction("t", "c", "stop"),
            ClientMessage.Interrupt("t"), ClientMessage.Subscribe("t"),
        )) assertNull(tap.toString(), tap.sharedWith)
    }

    // The words

    @Test fun aKnownProviderIsNamed() {
        val words = SharingWords.of(claude, "Studio")
        assertEquals("Send to Claude Code?", words.title)
        assertEquals("What you type, dictate or attach here goes to Studio, your paired computer.", words.computer)
        assertEquals("From there Claude Code sends it to Anthropic, a cloud AI service, under the account you use on that computer.", words.agent)
        assertEquals("Trek has no servers in between and keeps no copy on servers of its own.", words.trek)
        assertTrue("sends it to OpenAI" in SharingWords.of(codex, "Studio").agent)
    }

    @Test fun anAgentThePhoneCantPlaceGetsTheGeneralWords() {
        val open = SharingRecipient.of("opencode", "OpenCode")
        assertNull(open.company)
        assertEquals(SharingRecipient.OTHER, open.id)
        assertEquals("From there it goes to OpenCode, which may send it to a cloud AI service, depending on how it's set up on that computer.", SharingWords.of(open, "Studio").agent)
        val unknown = SharingWords.of(SharingRecipient(), "Studio")
        assertEquals("Send to your agent?", unknown.title)
        assertTrue(unknown.agent.startsWith("From there it goes to the agent you chose there, which may send it to a cloud AI service"))
    }

    @Test fun aModelServerOnTheComputerIsSaidToRunThere() {
        val ollama = SharingRecipient.of("direct:ollama", "Ollama")
        assertEquals(SharingRecipient.LOCAL, ollama.id)
        assertEquals("From there it goes to Ollama, which runs on that computer. It stays there unless you set it up otherwise.", SharingWords.of(ollama, "Studio").agent)
        assertEquals("anthropic", SharingRecipient.of("direct:anthropic", "Anthropic API").id)
    }

    @Test fun aYesForTheComputersAgentIsntOneForThePhonesOwnCalls() {
        val direct = SharingRecipient.onPhone("direct:anthropic", "Anthropic API", null)
        assertEquals("phone:anthropic", direct.id)
        assertFalse(SharingConsent(SharingConsent.CURRENT, listOf("anthropic"), 1).covers(direct))
        assertTrue(SharingRecipient.label("phone:anthropic").startsWith("Anthropic from this "))
        val words = SharingWords.of(direct, ThisDevice.NAME)
        assertEquals("Send to Anthropic?", words.title)
        assertTrue("straight to Anthropic" in words.computer && "your own API key" in words.computer)
        assertFalse("paired computer" in words.computer)
        assertEquals("phone:chatgpt", SharingRecipient.onPhone(PhoneAgents.CHATGPT, "ChatGPT", null).id)
    }

    @Test fun aYesForAServerIsForItsAddress() {
        val server = CustomServer("Home", "http://192.168.1.20:11434/v1")
        val r = SharingRecipient.onPhone(server.agentKey, server.name, server)
        assertEquals("phone:server:192.168.1.20:11434", r.id)
        assertTrue(r.nearby)
        assertFalse(r.id == SharingRecipient.onPhone(server.agentKey, server.name, server.copy(baseURL = "http://192.168.1.21:11434/v1")).id)
    }

    // The app lets nothing go without it

    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private class Rig(val model: AppModel, val phone: PhoneModels, val web: MockWebServer, val server: CustomServer)

    private fun rig(work: suspend CoroutineScope.(Rig) -> Unit) {
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        val web = MockWebServer()
        try {
            web.start(java.net.InetAddress.getByName("127.0.0.1"), 0)
            val dir = Files.createTempDirectory("trek").toFile()
            val http = OkHttpClient()
            val phone = PhoneModels(MapPrefs(), SealedBox(File(dir, "phone.bin"), Plain), http, scope, PhoneStore(File(dir, "PhoneThreads")))
            val server = CustomServer("Home", "http://127.0.0.1:${web.port}/v1")
            phone.servers.save(server)
            phone.listed(server, listOf(ModelOption("small", "small")))
            val model = AppModel(PairingStore(File(dir, "p.bin"), Plain), http, scope, "test", { "Phone" }, phone = phone, sharing = Sharing(prefs))
            runBlocking { withTimeout(20_000) { work(Rig(model, phone, web, server)) } }
        } finally {
            scope.cancel()
            web.shutdown()
        }
    }

    private fun MockWebServer.answers(words: String) = enqueue(
        MockResponse().setHeader("Content-Type", "text/event-stream").setBody(
            "data: {\"choices\":[{\"delta\":{\"content\":\"$words\"}}]}\n\ndata: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
        ),
    )

    @Test fun notNowSendsNothingAndAllowSendsIt() = rig { r ->
        r.model.start()
        r.model.ui.first { ui -> ui.agents[PhoneHost.HOST_ID].orEmpty().isNotEmpty() }
        val before = r.web.requestCount
        suspend fun start(allow: Boolean): Result<String> {
            val going = async { r.model.newThread(PhoneHost.HOST_ID, ClientMessage.NewThread("", r.server.agentKey, null, "Start here", false)) }
            val waiting = r.model.sharing.waiting.filterNotNull().first()
            assertEquals(r.server.place, waiting.ask.recipient.server)
            assertEquals("nothing leaves before a yes", before, r.web.requestCount)
            r.model.sharing.answer(waiting, allow)
            return going.await()
        }
        assertEquals(SharingConsent.NOT_SENT, start(allow = false).exceptionOrNull()?.message)
        assertEquals(before, r.web.requestCount)
        assertNull(r.model.sharing.consent.value)

        r.web.answers("Hello")
        val key = start(allow = true).getOrThrow()
        r.model.ui.first { r.model.row(key)?.thread?.run_state == "idle" }
        assertEquals(before + 1, r.web.requestCount)
        // The next one goes without a question.
        r.web.answers("Again")
        assertNull(r.model.send(key, "And the other one", null))
        r.model.ui.first { r.web.requestCount == before + 2 && r.model.row(key)?.thread?.run_state == "idle" }
        assertNull(r.model.sharing.waiting.value)
    }

    @Test fun filesDontGoUpWithoutAYes() = rig { r ->
        r.model.start()
        r.model.ui.first { ui -> ui.agents[PhoneHost.HOST_ID].orEmpty().isNotEmpty() }
        val bytes = File.createTempFile("notes", ".txt").apply { writeText("words") }
        var started = 0
        suspend fun up(): RequestFailed? = try {
            r.model.upload("${PhoneHost.HOST_ID}:t", listOf(PickedFile(bytes, "notes.txt", bytes.length(), video = false))) { _, _ -> started++ }
            null
        } catch (e: RequestFailed) {
            e
        }
        assertEquals(SharingConsent.NOT_SENT, up()?.message)
        assertEquals("not a piece of it", 0, started)
        // After a yes it gets as far as the machine, which on this phone takes no files.
        r.model.sharing.ask(SharingRecipient.of(null), "Studio") {}
        r.model.sharing.answer(r.model.sharing.waiting.value!!, allow = true)
        assertFalse(up()?.message == SharingConsent.NOT_SENT)
        assertTrue(started > 0)
    }

    @Test fun theDemoIsNeverAsked() = rig { r ->
        r.model.startDemo()
        val key = r.model.ui.first { it.threads.isNotEmpty() }.threads.first { it.hostId == DemoHost.ID && it.thread.run_state == "idle" }.key
        assertNull(r.model.send(key, "Hello", null))
        assertNull(r.model.sharing.waiting.value)
        assertNull("and nothing is recorded for it", r.model.sharing.consent.value)
    }
}
