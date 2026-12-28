package dev.trek.mobile

import dev.trek.mobile.demo.DemoBotSetup
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.demo.DemoIntegrations
import dev.trek.mobile.model.Clock
import dev.trek.mobile.model.Integrations
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.*
import dev.trek.mobile.ui.integrations.lacks
import dev.trek.mobile.ui.integrations.start
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.*
import org.junit.Assert.*
import org.junit.Test
import java.io.File

/**
 * A bot set up from here (feature `bot_setup`): the lines crates/trek-remote writes to
 * bot-setup-wire.jsonl decode, requests encode as it reads them, a schedule reads back as it's
 * written, what a kind lacks is said, and only what was changed is sent.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class BotSetupTest {
    private fun fixture(): List<String> {
        val path = "ios/TrekTests/Fixtures/bot-setup-wire.jsonl"
        return generateSequence(File("").absoluteFile) { it.parentFile }.map { File(it, path) }
            .first { it.exists() }.readLines().filter { it.isNotBlank() }
    }

    private fun json(text: String): JsonObject = wireJson.parseToJsonElement(text).jsonObject
    private fun JsonObject.text(key: String): String? = this[key]?.jsonPrimitive?.content
    private fun reply(line: String) = ServerMessage.decode(line) as ServerMessage.Reply
    /** The last line of a type: the requests come first, some under the reply's own name. */
    private fun reply(type: String, lines: List<String>) = reply(lines.last { json(it).text("type") == type })
    private fun project(id: String, repo: Boolean) = ProjectSummary(id, id, is_repo = repo)
    private fun kind(key: String) = DemoBotSetup.kinds.first { it.key == key }

    @Test fun theComputersKindsDecode() {
        val reply = reply("bot_kinds", fixture())
        assertNotNull(reply.re)
        val kinds = reply.read<BotKinds>().kinds
        assertTrue(kinds.isNotEmpty() && kinds.all { it.title.isNotEmpty() })
        assertTrue(kinds.any { it.needs == BotNeeds.PROJECT && it.ends != null })
        assertTrue(kinds.flatMap { it.gives }.any { it.on })
        assertTrue(kinds.any { it.may?.level?.isNotEmpty() == true })
        for (kind in kinds) assertEquals(kind.schedule, BotRuns.of(kind.schedule)?.text)
    }

    @Test fun thePageSaysWhatAFormStartsWith() {
        val page = reply("bot_page", fixture()).read<BotDetails>()
        assertTrue(page.edit!!.name.isNotEmpty())
        assertTrue(page.memory.any { it.id != null })
    }

    /** Every request in the fixture is one this app can say, field for field. */
    @Test fun requestsEncodeAsTheComputerReadsThem() {
        var seen = 0
        for (line in fixture()) {
            val theirs = json(line)
            val message = when (theirs.text("type")) {
                "bot_kinds" -> if ("kinds" in theirs) continue else GetBotKinds
                "bot_hire" -> HireBot(BotHire(
                    theirs.text("role_key").orEmpty(), theirs.text("name").orEmpty(), theirs.text("role").orEmpty(), theirs.text("instructions").orEmpty(),
                    theirs.text("agent"), theirs.text("schedule").orEmpty(), theirs.text("routine").orEmpty(), theirs["pal"]?.jsonPrimitive?.int,
                    theirs.text("project_id"), theirs["gives"]?.jsonArray?.map { it.jsonPrimitive.content }.orEmpty(),
                    theirs.text("people").orEmpty(), theirs.text("about").orEmpty(), theirs["picked"]?.jsonPrimitive?.boolean == true,
                ))
                "bot_edit" -> EditBot(BotEdit(
                    theirs.text("bot_id")!!, theirs.text("name"), theirs.text("role"), theirs.text("instructions"),
                    theirs.text("agent"), theirs.text("schedule"), theirs.text("routine"),
                    theirs["memory"]?.jsonObject?.let { m ->
                        val id = m.text("note_id").orEmpty()
                        when (m.text("kind")) {
                            "add" -> NoteEdit.Add(m.text("text")!!)
                            "change" -> NoteEdit.Change(id, m.text("text")!!)
                            "pin" -> NoteEdit.Pin(id, m["pinned"]!!.jsonPrimitive.boolean)
                            else -> NoteEdit.Forget(id)
                        }
                    },
                    theirs["pal"]?.jsonPrimitive?.int,
                ))
                else -> continue
            }
            // A phone sends every text field of a hire, empty or not.
            val ours = json(message.encode(theirs.text("id"))).filter { (key, value) -> key in theirs || value != JsonPrimitive("") }
            assertEquals(line, theirs.toMap(), ours)
            seen += 1
        }
        assertTrue("$seen", seen >= 8)
    }

    /** A form shows the character the bot will be, and Your own none until one is picked. */
    @Test fun aNewBotStartsAsTheOneItWillBe() {
        val kinds = reply("bot_kinds", fixture()).read<BotKinds>().kinds
        assertEquals("the second kind's own is another bot's already", listOf(6, 7, 5, null), kinds.map { it.stands })
        assertEquals(kinds.map { it.stands }, kinds.map { it.start(emptyList()).pal })
        assertFalse("picked" in json(HireBot(kinds[0].start(emptyList())).encode("1")))
    }

    @Test fun aHireSaysOnlyWhatItsKindNeeds() {
        val plain = json(HireBot(BotHire("researcher", "Wren")).encode("1"))
        assertTrue(listOf("project_id", "gives", "people", "about").none { it in plain })
    }

    @Test fun aScheduleReadsBackAsItsWritten() {
        for (text in listOf("", "daily 09:00", "weekdays 08:30", "mondays 09:00", "sundays 23:59", "every 1h", "every 4h", "every 24h"))
            assertEquals(text, BotRuns.of(text)?.text)
        for (text in listOf("whenever", "every 0h", "every 25h", "every 4", "every", "daily 24:00", "daily 09:60", "daily 9", "daily 9:00", "daily  09:00",
            "daily 09:00 ", "daily 09:00:00", "daily x:09:00", "someday 09:00", "Mondays 09:00", "daily", " "))
            assertNull(text, BotRuns.of(text))
        assertEquals("Mondays at 09:00", BotRuns.of("mondays 09:00")!!.said)
        assertEquals("On weekdays at 08:30", BotRuns.of("weekdays 08:30")!!.said)
        assertEquals("Every hour", BotRuns.of("every 1h")!!.said)
        assertEquals("When you ask", BotRuns().said)
        // On a form, the time is as the phone tells it.
        val was = Clock.hours24
        try {
            Clock.hours24 = false
            assertEquals("Mondays at 9:05 AM", BotRuns.of("mondays 09:05")!!.said(Clock.time(9, 5)))
            assertEquals("12:00 AM", Clock.time(0, 0))
            Clock.hours24 = true
            assertEquals("09:05", Clock.time(9, 5))
        } finally {
            Clock.hours24 = was
        }
    }

    @Test fun aKindThisAppDoesntKnowLosesOnlyItself() {
        val kinds = reply("""{"type":"bot_kinds","re":"1","kinds":[{"key":"a","title":"A","blurb":"b","name":"N","pal":1,"needs":"moon"},{"nonsense":1},{"key":"b","title":"B","blurb":"b","name":"N","pal":2,"may":7}]}""")
            .read<BotKinds>().kinds
        assertEquals(listOf("a", "b"), kinds.map { it.key })
        // Something it needs that this app can't ask for: said, and not made.
        assertEquals(BotNeeds.UNKNOWN, kinds[0].needs)
        assertEquals("Make this one on Studio.", kinds[0].lacks(BotHire(), emptyList(), "Studio"))
        assertNull(kinds[1].lacks(BotHire(), emptyList(), "Studio"))
        assertNull(kinds[1].may)
    }

    @Test fun aFormStartsWithWhatItsKindIsGiven() {
        val flaky = kind("flaky")
        val notes = project("notes", repo = false)
        val app = project("app", repo = true)
        val none = flaky.start(listOf(notes))
        assertNull(none.projectId)
        assertEquals("It works in a project that’s a git repository, and Studio has none in Trek.", flaky.lacks(none, listOf(notes), "Studio"))
        assertEquals("Choose the project it works in.", flaky.lacks(none, listOf(app), "Studio"))
        val picked = flaky.start(listOf(notes, app))
        assertEquals("app", picked.projectId)
        assertNull(flaky.lacks(picked, listOf(notes, app), "Studio"))
        // One inbox, however many start on.
        val inbox = kind("inbox").let { it.copy(gives = it.gives + BotGive("gmail-2", "Second", on = true)) }
        assertEquals(listOf("gmail"), inbox.start(listOf(app)).gives)
        assertNull(inbox.start(listOf(app)).projectId)
        val missing = "It needs a Gmail account you've added to Trek."
        assertEquals(missing, inbox.copy(missing = missing).lacks(inbox.start(emptyList()), emptyList(), "Studio"))
        assertEquals(listOf("cv", "jobs"), kind("career").start(emptyList()).gives)
        assertEquals("", kind("own").start(emptyList()).role)
    }

    /** The demo's New bot offers what a computer's does (`trek_core::bots::ROLES`), in its order. */
    @Test fun theDemoHasEveryKind() = assertEquals(
        listOf("brief", "weekly", "release", "flaky", "dead-code", "stale-docs", "inbox", "researcher", "docs", "reviewer", "issues", "study", "career", "own"),
        DemoBotSetup.kinds.map { it.key },
    )

    @Test fun kindsStandUnderTheirHeadingsWithYourOwnLast() {
        val groups = BotKinds(DemoBotSetup.kinds).groups
        assertEquals(listOf("On a schedule", "When an email comes in", "When you ask", null), groups.map { it.first })
        assertEquals(listOf("own"), groups.last().second.map { it.key })
    }

    @Test fun onlyWhatWasChangedIsSent() {
        val form = BotEditable("Fern", "Research", "claude", "mondays 09:00")
        val page = BotDetails("b1", instructions = "Look it up.", routine = "Read the news")
        fun edit(of: BotEditable = form, name: String = "Fern", role: String = "Research", instructions: String = "Look it up.",
            routine: String = "Read the news", agent: String = "claude", runs: BotRuns? = BotRuns.of("mondays 09:00")) =
            BotEdit.of(page, of, name, role, instructions, routine, agent, runs)
        assertTrue(edit().isEmpty)
        assertTrue("spaces around it change nothing", edit(name = " Fern ").isEmpty)
        assertEquals(BotEdit("b1", name = "Ivy"), edit(name = "Ivy"))
        assertEquals("the default agent", BotEdit("b1", agent = ""), edit(agent = ""))
        assertEquals("another character", BotEdit("b1", pal = 14), BotEdit.of(page, form, form.name, form.role, page.instructions, page.routine, form.agent.orEmpty(), BotRuns.of(form.schedule), pal = 14))
        for (pal in 1..16) assertEquals(pal, BotLook.forRole(pal).number)
        assertEquals("no schedule", BotEdit("b1", schedule = ""), edit(runs = BotRuns()))
        assertFalse(BotEdit("b1", schedule = "").isEmpty)
        val cut = form.copy(cut = listOf("instructions", "routine"))
        assertTrue(edit(cut, instructions = "Other", routine = "Other").isEmpty)
        // One this app can't read stays, until another is picked.
        val odd = form.copy(schedule = "at full moon")
        assertTrue(edit(odd, runs = BotRuns.of(odd.schedule)).isEmpty)
        assertEquals(BotEdit("b1", schedule = "every 4h"), edit(odd, runs = BotRuns(BotRuns.Kind.HOURS)))
        assertFalse(EditBot(BotEdit("b1", memory = NoteEdit.Add("Likes tea"))).toString().contains("tea"))
    }

    @Test fun anEditComesBackAsThePageAndARefusalInItsWords() = runTest {
        val asked = mutableListOf<ClientMessage>()
        var refuse = false
        val state = Integrations("h", { m, _ ->
            asked += m
            if (refuse) throw RequestFailed("Give the bot a name.", "bad_request")
            reply(if (m is EditBot) """{"type":"bot_page","bot_id":"b1","edit":{"name":"Ivy"}}""" else """{"type":"bots","bots":[]}""")
        }, { true }, backgroundScope)
        assertEquals("Ivy", state.edit(BotEdit("b1", name = "Ivy")).edit?.name)
        runCurrent()
        assertTrue("the list is asked again", asked.last() is GetBots)
        refuse = true
        assertEquals("Give the bot a name.", runCatching { state.edit(BotEdit("b1", name = "")) }.exceptionOrNull()?.message)
        assertTrue(GetBotKinds.onlyReads && !EditBot(BotEdit("b1")).onlyReads)
    }

    @Test fun theDemoTakesAndRefusesAsAComputerDoes() {
        assertTrue(Feature.BOT_SETUP in DemoHost.FEATURES)
        val demo = DemoIntegrations(0)
        fun page(m: ClientMessage) = (demo.answer(m) as ServerMessage.Reply).read<BotDetails>()
        fun refused(m: ClientMessage) = (runCatching { demo.answer(m) }.exceptionOrNull() as RequestFailed).message
        assertEquals(DemoBotSetup.kinds.map { it.key }, (demo.answer(GetBotKinds) as ServerMessage.Reply).read<BotKinds>().kinds.map { it.key })
        assertEquals("mondays 09:00", page(ReadBotPage("bot-fern")).edit?.schedule)
        assertNull("another app's bot", page(ReadBotPage("bot-tg")).edit)

        val changed = page(EditBot(BotEdit("bot-fern", name = "Ivy", schedule = "every 4h")))
        assertEquals("Every 4 hours", changed.schedule)
        assertEquals("Ivy", demo.botsList().bots.first { it.id == "bot-fern" }.name)
        assertNull(page(EditBot(BotEdit("bot-fern", schedule = ""))).schedule)
        val added = page(EditBot(BotEdit("bot-fern", memory = NoteEdit.Add("Likes tables")))).memory
        assertEquals("pinned first, then the newest", listOf("Keep the list short.", "Likes tables"), added.take(2).map { it.text })
        val note = added[1].id!!
        assertTrue(page(EditBot(BotEdit("bot-fern", memory = NoteEdit.Pin(note, true)))).memory.first { it.id == note }.pinned)
        assertTrue(page(EditBot(BotEdit("bot-fern", memory = NoteEdit.Forget(note)))).memory.none { it.id == note })
        assertEquals("Ivy", page(ReadBotPage("bot-fern")).edit?.name)

        assertEquals("That bot isn't here any more", refused(EditBot(BotEdit("gone", name = "A"))))
        assertEquals("Only Trek's own bots can be changed from a phone. Change Trek on Telegram on this Mac.", refused(EditBot(BotEdit("bot-tg", name = "A"))))
        assertEquals("Choose the project it works in.", refused(HireBot(BotHire("flaky", "Cedar"))))
        assertEquals("Pick the inbox it looks in, or leave out whose emails start it.", refused(HireBot(BotHire("inbox", "Briar", people = "Sam"))))
    }
}
