package dev.trek.mobile.demo

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.*
import dev.trek.mobile.proto.BotAccount
import dev.trek.mobile.proto.BotAction
import dev.trek.mobile.proto.BotAgent
import dev.trek.mobile.proto.BotCheckReply
import dev.trek.mobile.proto.BotPlatform
import dev.trek.mobile.proto.BotRemote
import dev.trek.mobile.proto.BotRole
import dev.trek.mobile.proto.BotRow
import dev.trek.mobile.proto.BotState
import dev.trek.mobile.proto.BotsList
import dev.trek.mobile.proto.CheckBot
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.DoBotAction
import dev.trek.mobile.proto.DoConnectionAction
import dev.trek.mobile.proto.GetBots
import dev.trek.mobile.proto.GetConnectionCatalog
import dev.trek.mobile.proto.GetConnections
import dev.trek.mobile.proto.HireBot
import dev.trek.mobile.proto.IntegrationIcon
import dev.trek.mobile.proto.MuseNote
import dev.trek.mobile.proto.MuseProject
import dev.trek.mobile.proto.MuseRow
import dev.trek.mobile.proto.MuseState
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.jsonObject

/**
 * The demo computer's bots: a few in every state, and answers to adding, pausing and removing, as
 * a real one gives them. Nothing typed for a key is kept: the demo only checks that something was.
 */
class DemoIntegrations(private val now: Long) {
    private var counter = 0
    private fun nextId() = ++counter
    private var allowAsks = 0
    val connections = DemoConnections()
    private val setup = DemoBotSetup()

    private val minute = 60_000L
    private val bots = mutableListOf(
        BotRow("bot-lead", "Lead", "trek", "Plans the week", BotState.connected, "Next run: weekdays 08:30", true, true,
            last = BotLast("Three ran this morning. Hazel has a question for you, and Dawn’s brief is ready.", now - 70 * minute),
            look = BotLook("bear", true), lead = true, schedule = "Weekdays at 08:30"),
        BotRow("bot-moss", "Moss", "trek", "Tidies the Downloads folder", BotState.paused, "Paused", false, true,
            last = BotLast("Cleared 14 old downloads", now - 5760 * minute), look = BotLook("bunny", true, "resting")),
        BotRow("bot-routine", "Dawn", "grok-bot", "Morning brief", BotState.connected, "Finished", true, true,
            answer = "Three things today. **This is plain text**, including <script> and https://example.com.",
            last = BotLast("Three things today. The printer’s invoice is due on Friday.", now - 71 * minute),
            unread = 1, look = BotLook("axolotl", true)),
        BotRow("bot-tg", "Trek on Telegram", "telegram", "@trek_home_bot", BotState.working, "Working", true, true,
            last = BotLast("Is the invoice out yet?", now - minute, name = "Ana"), unread = 1,
            look = BotLook("yeti", true, "thinking"), since = now - minute),
        BotRow("bot-manus", "Market notes", "manus", state = BotState.needs_key, words = "Needs its key again", on = true, can_pause = true),
        BotRow("bot-hazel", "Hazel", "trek", "Watches the issue tracker", BotState.needs_you, "Needs you", true, true,
            last = BotLast("May I close the two reports that say the same thing?", now - 5 * minute), unread = 1,
            thread_id = "t-hazel", look = BotLook("fox", true, "alert"), schedule = "Every day at 09:30"),
        BotRow("bot-fern", "Fern", "trek", "Research", BotState.working, "Working", true, true,
            last = BotLast("I’ll read all three and line them up by seats, storage and price.", now - 4 * minute),
            thread_id = "t-fern", look = BotLook("frog", true, "working"), doing = "Reading the third page", since = now - 4 * minute),
        BotRow("bot-numbers", "The shop’s weekly numbers, with last year’s beside them", "api", "numbers.example",
            BotState.error, "Stopped: the address didn’t answer", true, true,
            last = BotLast("Week 50 is in: 412 orders, 6% over last year.", now - 11520 * minute), look = BotLook("dragon", true, "sad")),
    )

    private val variant = DemoSwitches.bots
    val showsBotChats get() = variant != "old" && variant != "empty"
    init {
        when (variant) {
            "empty" -> bots.clear()
            "only" -> bots.removeAll { it.id != "bot-fern" }
            "many" -> {
                val names = "Ivy Reed Sage Wren Olive Jasper Pearl Cedar Flint Maple Lark Heath Juniper Birch Clover Robin".split(" ")
                val animals = BotLook.characters
                val jobs = listOf("Sorts the receipts", "Reads the release notes", "Keeps the reading list", "Checks the calendar")
                val said = listOf("Nothing new since Monday.", "Filed 9 receipts under December.", "Two meetings moved to Thursday.",
                    "The notes for version 3.2 are ready to read.")
                names.forEachIndexed { i, name ->
                    val paused = i % 5 == 4
                    bots += BotRow("bot-more-$i", name, "trek", jobs[i % jobs.size],
                        if (paused) BotState.paused else BotState.connected, if (paused) "Paused" else "Finished", !paused, true,
                        last = BotLast(said[i % said.size], now - (i + 2) * 420 * minute),
                        look = BotLook(animals[i % animals.size], i % 3 == 0, if (paused) "resting" else "idle"))
                }
            }
        }
    }

    private val chat = mutableMapOf("bot-tg" to mutableListOf(
        BotMessage("1", "person", "Can we move the fitting to Thursday?", now - 1500 * minute, "Ana"),
        BotMessage("2", "bot", "Thursday is free from ten. I’ve held ten o’clock for you.", now - 1499 * minute, files = listOf("thursday.ics")),
        BotMessage("3", "you", "I’ll bring the fabric samples.", now - 1480 * minute),
        BotMessage("4", "person", "Is the invoice out yet?", now - minute, "Ana"),
    ))
    fun started(bot: String, thread: String, ask: String) = set(bot) {
        it.copy(thread_id = thread, last = BotLast(ask, System.currentTimeMillis(), mine = true))
    }

    fun finished(thread: String, text: String) {
        val bot = bots.firstOrNull { it.thread_id == thread } ?: return
        set(bot.id) { it.copy(last = BotLast(text, System.currentTimeMillis())) }
    }

    fun send(m: BotSend): ServerMessage {
        if (m.bot == "bot-tg" && m.conversation != "ana") throw RequestFailed("Choose a chat first.", "not_found")
        val at = System.currentTimeMillis()
        chat.getOrPut(m.bot) { mutableListOf() }.add(BotMessage("sent-$at", "you", m.text, at))
        set(m.bot) { it.copy(last = BotLast(m.text, at, mine = true), state = BotState.connected, words = "Connected") }
        return ServerMessage.Ack(null, null, null, kotlinx.serialization.json.JsonObject(emptyMap()))
    }

    private fun page(id: String) = setup.page(bots.first { it.id == id }, details(id))

    private fun details(id: String): BotDetails {
        val b = bots.first { it.id == id }
        val fern = id == "bot-fern"
        if (b.platform != "trek") {
            val last = b.last?.at ?: now - 180 * minute
            return BotDetails(id, did = listOf(BotDid(last, "A message came in"),
                BotDid(last - 1020 * minute, "Answered in a chat"),
                BotDid(last - 12960 * minute, "It took too long to answer", failed = true)))
        }
        return BotDetails(id, "Look up the sources and say where you found them.",
            threads = listOfNotNull(b.thread_id?.let {
                BotThread(it, if (fern) "Compare three plans" else b.detail ?: b.name, b.last?.at ?: now, b.words)
            }) + botJobs.filter { it.bot == id }.map {
                BotThread(it.id, it.title, now - it.minutes * minute, it.words, it.failed)
            },
            schedule = if (fern) "Mondays at 09:00" else b.schedule, next_run = if (fern) now + 7200 * minute else null,
            may = BotMay("before every edit and command", listOf("Browser", "Drive")),
            memory = listOf(BotMemory("Keep the list short.", now, true, "n1"), BotMemory("Include links.", now, id = "n2"), BotMemory("Check the date.", now, id = "n3")))
    }

    private var muse = MuseRow(
        id = "bot-muse", name = "Muse", state = MuseState.connected, words = "Connected", may = "Ask me first",
        projects = listOf(MuseProject("trek"), MuseProject("website")),
        activity = listOf(
            MuseNote(now - 4 * 60_000, "List what needs you: allowed"),
            MuseNote(now - 3 * 3_600_000, "Start a thread “Fix the footer links”: you allowed it"),
            MuseNote(now - 26 * 3_600_000, "Start a thread “Rename the repo”: you said no"),
        ),
    )

    private val platforms = listOf(
        BotPlatform("grok-bot", "Grok Bot", "A routine with replies on."),
        BotPlatform("trek", "Trek", "A bot of Trek's own, on the agents on this Mac."),
        BotPlatform("telegram", "Telegram", "Message your agents from Telegram.", credential = "Bot token", credential_page = "https://t.me/BotFather"),
        BotPlatform("mausbot", "MausBot", "The MausBot app on this Mac.", signs_in = true),
        BotPlatform("manus", "Manus", "Your Manus agents.", credential = "API key", credential_page = "https://manus.im"),
        BotPlatform("api", "An API", "Any OpenAI-compatible API.", credential = "API key", credential_optional = true, endpoint = "Address", picks_model = true),
    )

    private val roles = listOf(
        BotRole("lead", "Lead", "Plans the work and hands it out", "Alder", 6, "Keep a plan for the week and say each morning what's next."),
        BotRole("writer", "Writer", "Drafts posts, notes and replies", "Linden", 2, "Draft in my voice: short sentences, no jargon."),
        BotRole("study", "Study partner", "Quizzes you and keeps your notes", "Laurel", 3),
        BotRole("own", "Your own", "Start from nothing", "", 4),
    )

    /** An approval or a finished turn changes the preview as well as the open thread. */
    fun followThreads(thread: (String) -> ThreadSummary?) {
        bots.replaceAll { b ->
            val t = b.thread_id?.let(thread)
            if (!b.on || t == null) b else when (t.runState) {
                RunState.WORKING -> b.copy(state = BotState.working, words = "Working", doing = t.activity,
                    since = t.working_since, look = b.look?.copy(mood = "working"))
                RunState.NEEDS_YOU -> b.copy(state = BotState.needs_you, words = "Needs you",
                    doing = t.needs?.text, look = b.look?.copy(mood = "alert"))
                else -> if (b.state == BotState.working || b.state == BotState.needs_you) {
                    b.copy(state = BotState.connected, words = "Finished", doing = null, since = null,
                        look = b.look?.copy(mood = "idle"))
                } else b
            }
        }
    }

    fun botsList() = BotsList(
        bots.toList(), platforms, roles, listOf(BotAgent("claude", "Claude Code"), BotAgent("codex", "Codex")),
        museJson = if (variant in setOf("only", "empty")) null else wireJson.encodeToJsonElement(muse),
    )

    /** The answer to a message about bots, or null for any other. */
    fun answer(m: ClientMessage): ServerMessage? = when (m) {
        is GetBots -> reply("bots", botsList())
        is ReadBotPage -> reply("bot_page", page(m.bot))
        is GetBotKinds -> reply("bot_kinds", BotKinds(DemoBotSetup.kinds))
        is EditBot -> {
            val row = bots.firstOrNull { it.id == m.edit.botId } ?: throw RequestFailed("That bot isn't here any more", "not_found")
            if (row.platform != "trek") throw RequestFailed("Only Trek's own bots can be changed from a phone. Change ${row.name} on this Mac.", "bad_request")
            val (changed, after) = setup.take(m.edit, row, page(row.id))
            set(row.id) { after }
            reply("bot_page", changed)
        }
        is ReadBotChat -> {
            val b = bots.first { it.id == m.bot }
            val conversations = if (b.id == "bot-tg") listOf(BotConversation("ana", "Ana", now)) else emptyList()
            reply("bot_chat", BotChat(b.id, conversations.firstOrNull()?.id,
                chat[b.id]?.toList() ?: listOfNotNull(b.last?.let { BotMessage("1", "bot", it.text, it.at) }),
                working = b.state == BotState.working, conversations = conversations,
                cant_send = if (!b.on) "This bot is paused: resume it to send." else null))
        }
        is BotSeen -> {
            set(m.bot) { it.copy(unread = 0) }
            ServerMessage.Ack(null, null, null, kotlinx.serialization.json.JsonObject(emptyMap()))
        }
        is DoBotAction -> {
            act(m.action)
            reply("bots", botsList())
        }
        is CheckBot -> reply("bot_check", check(m))
        is AddBots -> {
            val names = if (m.remoteIds.isEmpty()) listOf(m.name) else m.remoteIds.map { mapOf("maus-main" to "MausBot", "tg-1" to "Trek demo bot")[it] ?: it }
            val platform = when (m.remoteIds.firstOrNull()) { "maus-main" -> "mausbot"; "tg-1" -> "telegram"; else -> "api" }
            names.forEach { bots += BotRow("bot-${nextId()}", it, platform, state = BotState.connected, words = "Connected", on = true, can_pause = true) }
            reply("bots", botsList())
        }
        is HireBot -> {
            val h = m.hire
            DemoBotSetup.refuses(h)?.let { throw RequestFailed(it, "bad_request") }
            bots.add(0, BotRow("bot-${nextId()}", h.name, "trek", h.role.ifEmpty { null }, BotState.connected,
                if (h.schedule.isEmpty()) "Ready" else "Next run: ${h.schedule}", on = true, can_pause = true,
                look = h.pal?.let { BotLook.forRole(it) }, schedule = h.schedule.ifBlank { null }))
            reply("bots", botsList())
        }
        is GetConnections, is GetConnectionCatalog, is DoConnectionAction -> connections.answer(m)
        is IntegrationIcon -> m.project?.let { DemoIcons.of(it)?.let { ServerMessage.Reply("icon", null, it) } } ?: throw RequestFailed("No icon for that", "not_found")
        else -> null
    }

    private fun act(a: BotAction) = when (a) {
        is BotAction.Pause -> set(a.botId) { it.copy(on = false, state = BotState.paused, words = "Paused") }
        is BotAction.Resume -> set(a.botId) { it.copy(on = true, state = BotState.connected, words = "Connected") }
        is BotAction.TakeOver -> set(a.botId) { it.copy(state = BotState.connected, words = "Connected") }
        is BotAction.Remove -> { bots.removeAll { it.id == a.botId }; Unit }
        is BotAction.TurnOff -> muse = MuseRow(muse.id, muse.name, state = MuseState.off, words = "Off", activity = muse.activity)
        is BotAction.SetKey -> {
            if (a.secret.isBlank()) throw RequestFailed("Type its key first", "bad_request")
            set(a.botId) { it.copy(state = BotState.connected, words = "Connected", detail = null) }
        }
    }

    private fun check(m: CheckBot): BotCheckReply {
        val waiting = m.checkId
        if (waiting != null && m.platform.isNullOrEmpty()) {
            // MausBot's Allow: pressed on the second ask.
            if (++allowAsks < 2) return BotCheckReply(waiting, code = "4821")
            return BotCheckReply(waiting, account = BotAccount("MausBot on this Mac", listOf(BotRemote("maus-main", "MausBot", "Local"))))
        }
        val id = "demo-check-${nextId()}"
        return when (m.platform) {
            "mausbot" -> { allowAsks = 0; BotCheckReply(id, code = "4821") }
            "telegram" -> if (m.secret?.contains(":") != true) BotCheckReply(id, error = "Telegram didn't know that token. Copy it again from BotFather.")
                else BotCheckReply(id, account = BotAccount("@trek_demo_bot", listOf(BotRemote("tg-1", "Trek demo bot", "@trek_demo_bot"))))
            else -> if (m.secret.isNullOrBlank()) BotCheckReply(id, error = "Type its key first.")
                else BotCheckReply(id, account = BotAccount("Your account", emptyList(), models = listOf("claude-sonnet-5-5", "claude-opus-5-5")))
        }
    }

    private fun set(id: String, change: (BotRow) -> BotRow) {
        val i = bots.indexOfFirst { it.id == id }
        if (i >= 0) bots[i] = change(bots[i])
    }

    private inline fun <reified T> reply(type: String, value: T) = ServerMessage.Reply(type, null, wireJson.encodeToJsonElement(value).jsonObject)
}

/** The page and the thread it opens describe the same job. */
internal data class BotJob(
    val bot: String, val id: String, val title: String, val minutes: Long,
    val ask: String, val answer: String, val words: String, val failed: Boolean = false,
)

internal val botJobs = listOf(
    BotJob("bot-fern", "t-fern-list", "Weekly reading list", 1440, "Put together this week's reading list.",
        "Eight links this week. Two are worth your time: both are about what a small team pays for its tools.", "8 links, 2 worth your time"),
    BotJob("bot-fern", "t-fern-draft", "Summed up the standards draft", 5760, "Sum up the standards draft in one page.",
        "The draft's twelve pages come down to one: three rules change, and the rest is wording.", "12 pages into one"),
    BotJob("bot-fern", "t-fern-trains", "Looked up train times for Thursday", 7200, "When do trains leave on Thursday morning?",
        "The site asked for a sign-in, and this bot has none for it.", "the site asked for a sign-in", failed = true),
    BotJob("bot-lead", "t-lead-week", "This week's plan", 1560, "What's on this week?",
        "Three things this week: the quote on Monday, the fitting on Thursday, and the numbers on Friday.", "3 things, the quote first"),
)
