package dev.trek.mobile

import android.os.Looper
import dev.trek.mobile.demo.DemoData
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.demo.DemoReads
import dev.trek.mobile.demo.DemoSettings
import dev.trek.mobile.demo.DemoSwitches
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.FastMode
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.BasecampReply
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ComputerTheme
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.SetSettings
import dev.trek.mobile.proto.SettingsChange
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.TurnSignIn
import dev.trek.mobile.proto.UsageReply
import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.TurnSignInAsk
import dev.trek.mobile.ui.WaitedWords
import dev.trek.mobile.ui.settings.LAST_SELECTED
import dev.trek.mobile.ui.settings.pickedAgent
import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/**
 * What the phone shows of what computers tell it since 0.4.84, as the iPhone's CatchUpTests: read
 * from the fixture their own test writes (crates/trek-remote/src/protocol/catch_up.rs).
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class CatchUpTest {
    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @After fun stop() {
        scope.cancel()
        DemoSwitches.reset()
    }

    private fun fixture(): List<ServerMessage> {
        val path = "ios/TrekTests/Fixtures/catch-up-wire.jsonl"
        val file = generateSequence(File("").absoluteFile) { it.parentFile }.map { File(it, path) }.first { it.exists() }
        return file.readLines().filter { it.isNotBlank() }.map { ServerMessage.decode(it)!! }
    }

    private fun settings() = (fixture()[4] as ServerMessage.Settings).all!!

    private fun json(m: ClientMessage): JsonObject = wireJson.parseToJsonElement(m.encode(null)).jsonObject

    private fun demo() = AppModel(PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), Plain), OkHttpClient(), scope, "tests", { "Phone" })
        .also { m -> m.startDemo(); until { m.ui.value.threads.isNotEmpty() && m.ui.value.hosts.any { Feature.FAST in it.features } } }

    private fun until(done: () -> Boolean) {
        val end = System.currentTimeMillis() + 10_000
        while (!done()) {
            check(System.currentTimeMillis() < end) { "It took too long" }
            shadowOf(Looper.getMainLooper()).idle()
            Thread.sleep(10)
        }
    }

    private fun AppModel.fast(key: String) = row(key)!!.thread.fast

    @Test fun whatAComputerSendsIsRead() {
        val messages = fixture()
        assertEquals(5, messages.size)

        val snapshot = messages[0] as ServerMessage.Snapshot
        assertEquals(listOf(true, false), snapshot.threads.map { it.fast })
        assertNull(snapshot.threads[0].sign_in)
        assertEquals("claude-code" to "Sign in to Claude Code", snapshot.threads[1].sign_in!!.let { it.agent to it.label })
        assertEquals(listOf(true, false), snapshot.agents[0].models.map { it.fast })

        val ask = (messages[1] as ServerMessage.ItemUpdate).item
        assertEquals("Claude Code says: Run the auth tests", ask.about)
        assertEquals("cargo test -p auth", ask.detail)

        val claude = (messages[2] as ServerMessage.Reply).read<UsageReply>().providers.single()
        assertEquals("Default", claude.account)
        assertEquals(listOf("Work", "Side projects"), claude.accounts.map { it.label })
        assertEquals(listOf(91.0, 33.0), claude.accounts[0].limits.map { it.percent })
        assertEquals("Not signed in", claude.accounts[1].error)
        assertFalse(claude.accounts[1].saysNoLimits)
        assertTrue("not read yet isn't a plan without limits", dev.trek.mobile.proto.AccountUsage("New").let { !it.read && !it.saysNoLimits })
        assertEquals(listOf(null, 1798360000000L), claude.limits.map { it.as_of })
        assertEquals(1798360000000L, claude.as_of)
        assertEquals("the card's figure stays its own login's", 42.0, claude.tightest!!.percent, 0.0)

        val waits = (messages[3] as ServerMessage.Reply).read<BasecampReply>().waits!!
        assertEquals(listOf("14", "40s", "4m", "1h 5m", "2"), listOf("${waits.asks}", waits.median, waits.average, waits.longest, "${waits.more}"))
        assertEquals(listOf("t1", "t3"), waits.threads.map { it.thread_id })
        assertEquals(listOf("trek-api", "No project · sub-agent"), waits.threads.map(WaitedWords::under))

        val s = settings()
        assertTrue(s.stay_reachable == true && s.stay_refused && s.last_selected == true)
    }

    @Test fun aComputerFromBeforeSaysNothingOfIt() {
        val snapshot = ServerMessage.decode("""{"type":"snapshot","threads":[{"id":"t"}],"projects":[],"agents":[{"key":"a","models":[{"id":"m"}]}]}""") as ServerMessage.Snapshot
        assertFalse(snapshot.agents[0].models[0].fast)
        assertTrue(snapshot.threads.none { it.fast || it.sign_in != null })
        val usage = (ServerMessage.decode("""{"type":"usage","providers":[{"agent":{"key":"a"}}]}""") as ServerMessage.Reply).read<UsageReply>()
        assertTrue(usage.providers[0].account == null && usage.providers[0].accounts.isEmpty())
        assertNull((ServerMessage.decode("""{"type":"basecamp","range":"week"}""") as ServerMessage.Reply).read<BasecampReply>().waits)
        val old = (ServerMessage.decode("""{"type":"settings","default_agent":"a"}""") as ServerMessage.Settings).all!!
        assertTrue(old.stay_reachable == null && old.last_selected == null && !old.stay_refused)
        assertNull("it isn't given one", pickedAgent("codex").appliedTo(old).last_selected)
    }

    @Test fun oneAskOrMore() {
        assertEquals("From an agent asking to your answer · 1 ask", WaitedWords.asks(1))
        assertEquals("From an agent asking to your answer · 14 asks", WaitedWords.asks(14))
    }

    // Fast mode

    @Test fun fastIsSaidOnlyWhenItsOnOrChanged() {
        assertEquals(setOf("type", "thread_id", "fast"), json(ClientMessage.SetPrefs("t", fast = false)).keys)
        assertFalse("fast" in json(ClientMessage.SetPrefs("t", model = "m")))
        assertEquals("true", json(ClientMessage.NewThread("p", "a", null, "x", false, fast = true))["fast"].toString())
        assertFalse("fast" in json(ClientMessage.NewThread("p", "a", null, "x", false)))
    }

    @Test fun onlyAModelThatHasItOnAComputerThatServesIt() {
        val agent = AgentOption("claude-code", "Claude Code", "claude-opus-5-5", listOf(
            ModelOption("claude-opus-5-5", "Opus 5.5", fast = true), ModelOption("claude-sonnet-5-5", "Sonnet 5.5"),
        ))
        val serves = listOf(Feature.FAST)
        assertTrue(FastMode.has(serves, agent, "claude-opus-5-5"))
        assertTrue("its default", FastMode.has(serves, agent, null))
        assertFalse(FastMode.has(serves, agent, "claude-sonnet-5-5"))
        assertFalse(FastMode.has(emptyList(), agent, "claude-opus-5-5"))
        assertFalse(FastMode.has(serves, null, null))
    }

    @Test fun aThreadShowsItAtOnceAndARefusalPutsItBack() {
        val model = demo()
        // On Opus 5.5, which has it.
        val key = "${DemoHost.ID}:t-flaky"
        model.setPrefs(key, ClientMessage.SetPrefs("", fast = true))
        assertTrue("shown at once", model.fast(key))
        // A model without it leaves nothing on.
        model.setPrefs(key, ClientMessage.SetPrefs("", model = "claude-sonnet-5-5"))
        assertFalse(model.fast(key))
        // On one that hasn't: the computer refuses.
        val without = "${DemoHost.ID}:t-docs"
        model.setPrefs(without, ClientMessage.SetPrefs("", fast = true))
        assertTrue(model.fast(without))
        until { !model.fast(without) }
    }

    @Test fun aNewThreadStartsFastOnlyWhereItsModelHasIt() {
        val model = demo()
        fun started(id: String?): Boolean {
            model.startThread(DemoHost.ID, "p-trek", "claude-code", id, "Tidy these", worktree = false, fast = true)
            until { model.starting.value?.pending == false }
            // The demo refuses it for a model without it, as a computer does.
            val key = model.starting.value!!.result!!.getOrThrow()
            until { model.row(key) != null }
            return model.fast(key)
        }
        assertTrue(started("claude-opus-5-5"))
        assertFalse(started("claude-sonnet-5-5"))
    }

    // The sign-in under a failed turn

    @Test fun theHintGoesOnlyWhileItsButtonIsThere() {
        DemoSwitches.signedOut = true
        val data = DemoData(1_000_000_000L)
        val row = data.threads.single { it.id == "t-worktree" }
        val error = data.items.getValue("t-worktree").last().text!!
        val offer = row.offeredSignIn(DemoHost.FEATURES)!!
        assertEquals("Sign in to Codex", offer.label)
        assertTrue(error.endsWith(offer.hint))
        assertEquals("Unauthorized (401): the sign-in has ended.", offer.without(error))
        assertNull("nothing there would open it", row.offeredSignIn(DemoHost.FEATURES - Feature.AGENT_SIGN_IN))
        assertNull(row.offeredSignIn(DemoHost.FEATURES - Feature.TURN_SIGN_IN))
        assertNull("it goes on", row.copy(run_state = "working").offeredSignIn(DemoHost.FEATURES))
        assertNull(ThreadSummary("t").offeredSignIn(DemoHost.FEATURES))
    }

    @Test fun anErrorIsNeverLeftEmpty() {
        val offer = TurnSignIn("codex", "Sign in to Codex", "Sign in again.")
        assertEquals("Something else", offer.without("Something else"))
        assertEquals("Sign in again.", offer.without("Sign in again."))
        assertEquals("Out.", offer.copy(hint = "").without("Out."))
    }

    @Test fun aSignInOpensAndCanBeOpenedAgain() = runTest {
        val ask = TurnSignInAsk()
        ask.ask { throw RequestFailed("Codex isn't installed.") }
        assertTrue(ask.refused == "Codex isn't installed." && !ask.opened && !ask.asking)
        ask.ask { assertTrue(ask.asking) }
        assertTrue(ask.refused == null && ask.opened && !ask.asking)
    }

    // The settings

    @Test fun aDefaultPickedEndsLastSelected() {
        val s = settings()
        assertEquals(setOf("type", "default_agent"), json(SetSettings(pickedAgent("codex"))).keys)
        assertEquals(setOf("type", "last_selected"), json(SetSettings(pickedAgent(LAST_SELECTED))).keys)
        assertEquals(false, pickedAgent("codex").appliedTo(s).last_selected)
        assertEquals("the agent it stands at too", false, pickedAgent(s.default_agent).appliedTo(s).last_selected)
        assertEquals(true, SettingsChange(theme = ComputerTheme.paper).appliedTo(s).last_selected)
        val back = pickedAgent(LAST_SELECTED).appliedTo(pickedAgent("codex").appliedTo(s))
        assertTrue(back.last_selected == true && back.default_agent == "codex")
        assertThrows(RequestFailed::class.java) { DemoSettings().answer(SetSettings(SettingsChange(defaultAgent = "codex", lastSelected = true))) }
    }

    @Test fun whetherTheComputerStaysAwakeIsForItToSay() {
        val change = SettingsChange(stayReachable = false)
        assertEquals(setOf("type", "stay_reachable"), json(SetSettings(change)).keys)
        val off = change.appliedTo(settings())
        assertTrue(off.stay_reachable == false && !off.stay_refused)
        assertTrue(SettingsChange(theme = ComputerTheme.paper).appliedTo(settings()).stay_refused)
    }

    // The demo has each of them

    @Test fun theDemoShowsThem() {
        val data = DemoData(System.currentTimeMillis())
        assertEquals(setOf("claude-opus-5-5", "gpt-6-astra"), data.agents.flatMap { it.models }.filter { it.fast }.map { it.id }.toSet())
        assertNotNull(data.items.getValue("t-flaky").single { it.isPendingRequest }.about)
        assertTrue("only when asked for", data.threads.none { it.sign_in != null })
        val reads = DemoReads(data)
        assertEquals(listOf("Work", "Side projects"), reads.usage().read<UsageReply>().providers[0].accounts.map { it.label })
        val waits = reads.basecamp("week").read<BasecampReply>().waits!!
        assertEquals(7, waits.threads.size)
        assertTrue(waits.threads.all { w -> data.threads.any { it.id == w.thread_id } })
    }
}
