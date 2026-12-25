package dev.trek.mobile

import dev.trek.mobile.model.Doing
import dev.trek.mobile.ui.Places
import dev.trek.mobile.ui.closing
import dev.trek.mobile.ui.place
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.demo.DemoIntegrations
import dev.trek.mobile.model.Integrations
import dev.trek.mobile.model.shortMachine
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.AddBots
import dev.trek.mobile.proto.BotAction
import dev.trek.mobile.proto.BotCheckReply
import dev.trek.mobile.proto.BotHire
import dev.trek.mobile.proto.BotState
import dev.trek.mobile.proto.BotsList
import dev.trek.mobile.proto.CheckBot
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ConnectionAction
import dev.trek.mobile.proto.ConnectionCatalog
import dev.trek.mobile.proto.ConnectionStep
import dev.trek.mobile.proto.ConnectionsList
import dev.trek.mobile.proto.DoBotAction
import dev.trek.mobile.proto.DoConnectionAction
import dev.trek.mobile.proto.GetBots
import dev.trek.mobile.proto.GetConnectionCatalog
import dev.trek.mobile.proto.GetConnections
import dev.trek.mobile.proto.HireBot
import dev.trek.mobile.proto.IntegrationIcon
import dev.trek.mobile.proto.MuseProject
import dev.trek.mobile.proto.MuseRow
import dev.trek.mobile.proto.MuseState
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.ServerState
import dev.trek.mobile.proto.carriesSecret
import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.ui.arg
import dev.trek.mobile.ui.integrations.ago
import dev.trek.mobile.ui.integrations.from
import java.io.File
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.async
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Bots and Connections over the link, as the iPhone's IntegrationsTests: the computer's replies
 * decode (from the fixture its own test writes), requests encode as it reads them, and what's
 * typed for a key never goes over a link that isn't encrypted.
 */
class IntegrationsTest {
    private fun fixture(): List<ServerMessage.Reply> {
        val path = "ios/TrekTests/Fixtures/integrations-wire.jsonl"
        val file = generateSequence(File("").absoluteFile) { it.parentFile }.map { File(it, path) }.first { it.exists() }
        return file.readLines().filter { it.isNotBlank() }.map { ServerMessage.decode(it) as ServerMessage.Reply }
    }

    private fun json(m: ClientMessage, id: String? = null): JsonObject = wireJson.parseToJsonElement(m.encode(id)).jsonObject
    private fun JsonObject.text(key: String): String? = this[key]?.jsonPrimitive?.content
    private fun JsonObject.texts(key: String): List<String>? = this[key]?.jsonArray?.map { it.jsonPrimitive.content }
    private fun bots(json: String): BotsList = (ServerMessage.decode(json) as ServerMessage.Reply).read()
    private fun connections(json: String): ConnectionsList = (ServerMessage.decode(json) as ServerMessage.Reply).read()

    @Test fun botRepliesDecode() {
        val replies = fixture()
        assertEquals(listOf("bots", "bot_check", "connections", "connection_catalog", "bot_chat", "bot_page"), replies.map { it.type })
        assertEquals("b2", replies[4].raw.text("bot_id"))
        assertEquals("5f1c", replies[4].raw.text("conversation"))
        assertEquals("b1", replies[5].raw.text("bot_id"))
        assertEquals("Plan the week.", replies[5].raw.text("instructions"))
        assertEquals("1", replies[0].re)
        val list = replies[0].read<BotsList>()
        assertEquals(listOf("b1", "b2"), list.bots.map { it.id })
        assertTrue(list.bots[0].state == BotState.working && list.bots[0].busy == true && list.bots[0].avatar == "a1b2" && list.moving)
        assertTrue(list.bots[1].state == BotState.needs_key && list.bots[1].can_take_over == true)
        assertEquals("Bot token", list.platform("telegram")?.credential)
        val api = list.platform("openai-compatible")!!
        assertTrue(api.credential_optional == true && api.picks_model == true && api.endpoint == "Address" && api.names_bot == true)
        assertTrue(list.roles.first().isStudyPartner)
        assertEquals("p3", list.pal(3))
        assertNull(list.pal(4))
        val muse = list.muse!!
        assertTrue(muse.id == "m1" && muse.avatar == "c3d4" && muse.state == MuseState.connected)
        assertEquals("Ask me first", muse.mayHere)
        assertEquals(listOf(MuseProject("trek"), MuseProject("site")), muse.projects)
        assertEquals(listOf(null, true), muse.activity.map { it.failed })
        assertEquals(1_765_600_000_000, muse.activity[0].at)

        val check = replies[1].read<BotCheckReply>()
        assertTrue(check.check_id == "c1" && check.code == null && check.error == null)
        assertEquals(true, check.account?.bots?.first()?.added)
        assertEquals(listOf("m1"), check.account?.models)
    }

    @Test fun connectionRepliesDecode() {
        val replies = fixture()
        val c = replies[2].read<ConnectionsList>()
        val outlook = c.servers[0]
        assertTrue(outlook.state == ServerState.signing_in && outlook.state.moving)
        assertEquals("cancel", outlook.next.kind)
        assertEquals("K7QF2XMB", outlook.sign_in?.code)
        val brave = c.servers[1]
        assertTrue(brave.state == ServerState.needs_key && brave.next == ConnectionStep("add_key", "brave.com"))
        assertTrue(brave.entry == null && brave.detail == "401 from brave.com")
        assertTrue(outlook.another == "microsoft365" && brave.another == null)
        val google = c.group("google")!!
        assertTrue(google.can_add && google.finding && c.moving)
        val maya = google.accounts.first()
        assertTrue(maya.title == "maya@example.com" && maya.state == ServerState.needs_sign_in && maya.next.kind == "sign_in")
        assertTrue(maya.apps?.map { it.on } == listOf(true, false) && maya.apps?.last()?.refused == true)
        assertEquals(listOf("gmail", "googledrive"), maya.connections)
        assertTrue(google.adding.first().key == "google+7" && google.adding.first().failed == null)

        val catalog = replies[3].read<ConnectionCatalog>()
        assertEquals(listOf("sign_in", "open", "token", "own_client", "device_code", "cli"), catalog.entries.map { it.access.kind })
        assertTrue(catalog.entry("gmail")?.access?.needsClient == true && catalog.entry("gmail")?.group == "google")
        assertNull(catalog.entry("linear")?.group)
        assertEquals(true, catalog.entry("brave")?.asks?.first()?.secret)
        assertEquals(true, catalog.entry("brave")?.added)
        assertEquals(listOf("linear"), catalog.featured)
    }

    /** A newer computer's state or bot this app doesn't know doesn't lose the rest of the list. */
    @Test fun unknownStatesDegrade() {
        val list = bots("""{"type":"bots","bots":[{"id":"x","name":"X","platform":"new","state":"dreaming","words":"Dreaming","on":true},{"broken":true}]}""")
        assertEquals(1, list.bots.size)
        assertEquals(BotState.unknown, list.bots[0].state)
        val c = connections("""{"type":"connections","servers":[{"name":"n","title":"N","on":true,"state":"warp","words":"?","next":{"kind":"teleport"}}]}""")
        assertEquals(ServerState.unknown, c.servers.first().state)
    }

    /** One from before accounts sends none: its servers are listed as they always were. */
    @Test fun anOlderComputersConnectionsAreAllListed() {
        fun row(n: String) = """{"name":"$n","title":"Gmail","on":true,"state":"connected","words":"Connected","next":{"kind":"sign_out"}}"""
        val c = connections("""{"type":"connections","servers":[${row("gmail")},${row("gmail-2")}]}""")
        assertTrue(c.groups.isEmpty() && c.single.map { it.name } == listOf("gmail", "gmail-2") && !c.moving)
        assertTrue(c.servers.all { it.another == null })
    }

    @Test fun anAccountsServersAreListedOnce() {
        fun row(n: String) = """{"name":"$n","title":"T","on":true,"state":"connected","words":"Connected","next":{"kind":"none"}}"""
        val c = connections(
            """{"type":"connections","servers":[${row("gmail")},${row("linear")},${row("googledrive")}],"groups":[{"id":"google","name":"Google","can_add":true,"accounts":[{"name":"gmail","title":"maya@example.com","on":true,"state":"connected","next":{"kind":"none"},"connections":["gmail","googledrive"]},{"broken":1}]}]}""",
        )
        assertEquals(listOf("linear"), c.single.map { it.name })
        assertEquals(1, c.group("google")?.accounts?.size)
        assertEquals("maya@example.com", c.account("googledrive")?.title)
        assertNull(c.account("linear"))
    }

    @Test fun accountActionsEncodeAsTheComputerReadsThem() {
        fun action(a: ConnectionAction) = json(DoConnectionAction(a))
        val add = action(ConnectionAction.AddAccount("google", listOf("gmail")))
        assertTrue(add.text("action") == "add_account" && add.text("group") == "google" && add.texts("apps") == listOf("gmail"))
        val app = action(ConnectionAction.AppOn("gmail-4", "gmail", true))
        assertTrue(app.text("action") == "app_on" && app.text("name") == "gmail-4" && app.text("entry_id") == "gmail" && app.text("on") == "true")
        assertEquals("google+1", action(ConnectionAction.CancelAccount("google+1")).text("key"))
        assertEquals("remove_account", action(ConnectionAction.RemoveAccount("gmail")).text("action"))
        assertEquals("false", action(ConnectionAction.AccountOn("gmail", false)).text("on"))
    }

    @Test fun museIsThereOnlyWhenTheComputerSaysSo() {
        val bot = """{"id":"b","name":"B","platform":"trek","state":"connected","words":"Ready","on":true}"""
        assertNull(bots("""{"type":"bots","bots":[$bot]}""").muse)
        val strange = bots("""{"type":"bots","bots":[$bot],"muse":{"who":"knows"}}""")
        assertTrue(strange.muse == null && strange.bots.size == 1)
        val newer = bots("""{"type":"bots","muse":{"id":"m","name":"Muse","state":"napping","words":"Napping","may":"Read only","projects":[{"name":"trek"},{}]}}""")
        assertTrue(newer.muse?.state == MuseState.unknown && newer.muse?.words == "Napping")
        assertEquals(listOf("trek"), newer.muse?.projects?.map { it.name })
    }

    @Test fun musesPageSaysWhatItMayDoAndWhereThatsChanged() {
        val off = bots("""{"type":"bots","muse":{"id":"m","name":"Muse","state":"off","words":"Off"}}""").muse!!
        assertTrue(off.mayHere == "Nothing in Trek" && off.projects.isEmpty() && off.activity.isEmpty())
        assertEquals("Turn it on in Trek on Studio.", off.changedOn("Studio"))
        assertEquals("To let it do more, use Trek on Studio.", DemoIntegrations(0).botsList().muse!!.changedOn("Studio"))
        val turnOff = json(DoBotAction(BotAction.TurnOff("m")), "3")
        assertTrue(turnOff.text("type") == "bot_action" && turnOff.text("action") == "turn_off" && turnOff.text("bot_id") == "m")
        assertEquals("https://muse.ai/chat", MuseRow.PAGE)
    }

    @Test fun botAnswersAreOptionalPlainStrings() {
        val list = bots("""{"type":"bots","bots":[{"id":"b","name":"Routine","platform":"grok-bot","state":"connected","words":"Ready","on":true,"answer":"**plain** <script>"}]}""")
        assertEquals("**plain** <script>", list.bots.first().answer)
    }

    @Test fun requestsEncodeAsTheComputerReadsThem() {
        val poll = json(CheckBot(null, null, null, "c1"), "7")
        assertTrue(poll.text("type") == "bot_check" && poll.text("platform") == "" && poll.text("check_id") == "c1" && "secret" !in poll)
        val setKey = json(DoBotAction(BotAction.SetKey("b1", "typed")))
        assertTrue(setKey.text("type") == "bot_action" && setKey.text("action") == "set_key" && setKey.text("bot_id") == "b1" && setKey.text("secret") == "typed")
        val hire = json(HireBot(BotHire(roleKey = "study", name = "Sage", pal = 3)))
        assertTrue(hire.text("type") == "bot_hire" && hire.text("role_key") == "study" && hire.text("pal") == "3")
        val add = json(DoConnectionAction(ConnectionAction.Add("brave", listOf("k"))))
        assertTrue(add.text("type") == "connection_action" && add.text("action") == "add" && add.text("entry_id") == "brave" && add.texts("values") == listOf("k"))
        val icon = json(IntegrationIcon(integration = "linear"), "2")
        assertTrue(icon.text("type") == "icon" && icon.text("integration") == "linear")
    }

    private val typed = listOf<ClientMessage>(
        CheckBot("telegram", "typed-here", null),
        DoBotAction(BotAction.SetKey("b", "typed-here")),
        DoConnectionAction(ConnectionAction.Add("brave", listOf("typed-here"))),
        DoConnectionAction(ConnectionAction.SetClient("google", "gmail", "i", "typed-here")),
        DoConnectionAction(ConnectionAction.SetValues("brave", listOf("typed-here"))),
    )

    @Test fun whatIsTypedForAKeyIsKnownAndNeverPrinted() {
        for (m in typed) {
            assertTrue(m.carriesSecret)
            assertFalse(m.toString().contains("typed-here"))
        }
        for (m in listOf(GetBots, GetConnections, GetConnectionCatalog, DoBotAction(BotAction.Pause("b")), CheckBot(null, null, null, "c"), AddBots("c", emptyList(), "n", null, null))) {
            assertFalse(m.carriesSecret)
        }
    }

    @Test fun aKeyStaysHereWhenTheLinkIsNotEncrypted() = runTest {
        var sent = 0
        val state = Integrations("h", { _, _ -> sent += 1; ServerMessage.decode("""{"type":"bots","bots":[]}""") as ServerMessage.Reply }, { false }, backgroundScope)
        val refused = runCatching { state.act(BotAction.SetKey("b", "typed-here")) }.exceptionOrNull()
        assertTrue(refused is RequestFailed)
        assertTrue(state.check("telegram", "typed-here", null).error!!.contains("isn't encrypted"))
        assertEquals(0, sent)
        state.act(BotAction.Pause("b"))
        assertEquals(1, sent)
    }

    /** A list asked for before something was done doesn't undo what the computer said after. */
    @Test fun aLateListDoesNotUndoAnAction() = runTest {
        fun reply(on: Boolean) = ServerMessage.decode(
            """{"type":"bots","bots":[{"id":"b","name":"B","platform":"trek","state":"connected","words":"","on":$on}]}""",
        ) as ServerMessage.Reply
        val slow = CompletableDeferred<ServerMessage.Reply>()
        val state = Integrations("h", { m, _ -> if (m is GetBots) slow.await() else reply(false) }, { true }, backgroundScope)
        val load = async { state.loadBots() }
        runCurrent()
        state.act(BotAction.Pause("b"))
        slow.complete(reply(true))
        load.await()
        assertEquals(false, state.bots.value.value!!.bots[0].on)
    }

    /** What a page started goes on when the page has gone, and isn't started twice. */
    @Test fun anActionOutlivesItsPage() = runTest {
        val answer = CompletableDeferred<ServerMessage.Reply>()
        var sent = 0
        val state = Integrations("h", { _, _ -> sent += 1; answer.await() }, { true }, backgroundScope)
        repeat(2) { state.start("page") { state.act(BotAction.Pause("b")) } }
        runCurrent()
        assertEquals(1, sent)
        assertTrue(state.doing.value["page"]!!.busy)
        answer.complete(ServerMessage.decode("""{"type":"bots","bots":[]}""") as ServerMessage.Reply)
        runCurrent()
        assertNull(state.doing.value["page"])
        assertNotNull(state.bots.value.value)
        state.start("page") { throw RequestFailed("No.") }
        runCurrent()
        assertEquals(Doing(error = "No."), state.doing.value["page"])
        state.forget("page")
        assertNull(state.doing.value["page"])
    }

    /** A dropped connection doesn't end the wait for Allow; the computer's own refusal does. */
    @Test fun waitingForAllowOutlastsADroppedConnection() = runTest {
        var why = RequestFailed("Studio isn't connected.")
        val state = Integrations("h", { _, _ -> throw why }, { true }, backgroundScope)
        assertNull(state.poll("c"))
        why = RequestFailed("Studio didn't answer.", RequestFailed.UNSURE)
        assertNull(state.poll("c"))
        why = RequestFailed("That check is over.", "bad_request")
        assertEquals("That check is over.", state.poll("c")?.error)
        // An answer it can't read would be the same next time.
        val odd = Integrations("h", { _, _ -> ServerMessage.decode("""{"type":"bot_check","check_id":[]}""") as ServerMessage.Reply }, { true }, backgroundScope)
        assertNotNull(odd.poll("c")?.error)
    }

    @Test fun aPageClosesWithTheOneItWasOpenedFrom() {
        val bots = place(Places.BOTS)
        val add = place(Places.ADD_BOT, "h")
        val bot = place(Places.BOT, "h", "b")
        val connect = place(Places.CONNECT_BOT, "h", "manus")
        assertEquals(listOf(bots), listOf(bots, add, connect).closing(connect, Places.ADD_BOT))
        assertEquals("opened from a bot's page, back there", listOf(bots, bot), listOf(bots, bot, connect).closing(connect, Places.ADD_BOT))
        assertEquals("gone already: nothing closes", listOf(bots, bot), listOf(bots, bot).closing(connect, Places.ADD_BOT))
    }

    @Test fun demoAnswersBots() {
        assertTrue("bots" in DemoHost.FEATURES)
        val demo = DemoIntegrations(0)
        assertEquals(MuseState.connected, demo.botsList().muse?.state)
        fun list(m: ClientMessage) = (demo.answer(m) as ServerMessage.Reply).read<BotsList>()
        assertEquals(8, list(GetBots).bots.size)
        assertEquals(BotState.paused, list(DoBotAction(BotAction.Pause("bot-lead"))).bots.first { it.id == "bot-lead" }.state)
        assertEquals("Sage", list(HireBot(BotHire(name = "Sage"))).bots.first().name)
        assertEquals(MuseState.off, list(DoBotAction(BotAction.TurnOff("bot-muse"))).muse?.state)
        fun check(m: CheckBot) = (demo.answer(m) as ServerMessage.Reply).read<BotCheckReply>()
        val asked = check(CheckBot("mausbot", null, null))
        assertEquals("4821", asked.code)
        assertNull(check(CheckBot(null, null, null, asked.check_id)).account)
        assertEquals("maus-main", check(CheckBot(null, null, null, asked.check_id)).account?.bots?.first()?.id)
    }

    @Test fun aRoleFillsInTheNewBot() {
        val roles = DemoIntegrations(0).botsList().roles
        val lead = BotHire().from(roles.first { it.key == "lead" }, "claude")
        assertTrue(lead.name == "Alder" && lead.role == "Lead" && lead.agent == "claude" && lead.pal == 6)
        val own = lead.copy(agent = "codex").from(roles.first { it.key == "own" }, "claude")
        assertTrue(own.name.isEmpty() && own.role.isEmpty() && own.agent == "codex")
    }

    @Test fun wordsAndPlaces() {
        assertEquals("MacBook Pro", shortMachine("Sam’s MacBook Pro"))
        assertEquals("Studio", shortMachine("Studio"))
        assertEquals("Sam's ", shortMachine("Sam's "))
        assertEquals(listOf("just now", "4m ago", "3h ago", "2d ago"), listOf(5L, 250, 3 * 3600 + 9, 2 * 86400 + 9).map { ago(0, it * 1000) })
        val p = place("bot", "host/1 & co", "b&1")
        assertEquals("host/1 & co", p.arg(0))
        assertEquals("b&1", p.arg(1))
        assertNull(place("bots").arg(0))
    }
}
