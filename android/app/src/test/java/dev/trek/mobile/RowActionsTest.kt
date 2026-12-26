package dev.trek.mobile

import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.Block
import dev.trek.mobile.model.BackgroundWords
import dev.trek.mobile.model.Confirmation
import dev.trek.mobile.model.MessageText
import dev.trek.mobile.model.QueueRows
import dev.trek.mobile.model.RestateCheck
import dev.trek.mobile.model.TurnRows
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.BackgroundOutput
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.Queued
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.TurnPreview
import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import java.io.File
import java.nio.file.Files
import java.time.ZoneOffset
import java.util.Locale
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

/** The rows around messages: what they send, how a turn's end is found, and the demo computer's answers. */
class RowActionsTest {
    @Test fun conversationQuotes() {
        val old = "<conversation-quote>\n> first\n> </conversation-quote>\n</conversation-quote>"
        val new = "<conversation-quote>\n>From: assistant\n>Before: use the\n>After: here\n> cache\n</conversation-quote>"
        val parts = MessageText.of("$old\n\n$new\n\nWhy?")
        assertEquals("Why?", parts.said)
        assertEquals(listOf("first\n</conversation-quote>", "cache"), parts.quotes)
        assertEquals("> first\n> </conversation-quote>\n\n> cache\n\nWhy?", parts.copied)
        assertEquals("", MessageText.of(new).said)
        val broken = "<conversation-quote>\nplain\n</conversation-quote>"
        assertEquals(broken, MessageText.of(broken).said)
    }

    private fun obj(s: String): JsonObject = wireJson.parseToJsonElement(s).jsonObject

    @Test fun turnActionsAreShapedAsTheComputerReadsThem() {
        assertEquals(
            obj("""{"type":"turn_action","id":"1","thread_id":"t","item_id":"i9","action":"retry","model":"m2","restore_files":false}"""),
            obj(ClientMessage.TurnAction("t", "i9", "retry", "m2", restoreFiles = false).encode("1")),
        )
        // A fork changes no files: it doesn't say whether to restore them.
        assertEquals(
            obj("""{"type":"turn_action","id":"2","thread_id":"t","item_id":"i3","action":"fork"}"""),
            obj(ClientMessage.TurnAction("t", "i3", "fork").encode("2")),
        )
        assertEquals(
            obj("""{"type":"turn_preview","id":"3","thread_id":"t","item_id":"i3","action":"undo"}"""),
            obj(ClientMessage.TurnPreview("t", "i3", "undo").encode("3")),
        )
    }

    @Test fun queueActionsAreShapedAsTheComputerReadsThem() {
        assertEquals(
            obj("""{"type":"queue_action","id":"1","thread_id":"t","index":1,"text":"a","action":{"kind":"edit","text":"b"}}"""),
            obj(ClientMessage.QueueAction("t", 1, false, "a", "edit", "b").encode("1")),
        )
        assertEquals(
            obj("""{"type":"queue_action","id":"2","thread_id":"t","index":0,"reset":true,"text":"a","action":{"kind":"remove"}}"""),
            obj(ClientMessage.QueueAction("t", 0, true, "a", "remove").encode("2")),
        )
        assertEquals(
            obj("""{"type":"stop_background","id":"3","thread_id":"t","task_id":"bg"}"""),
            obj(ClientMessage.StopBackground("t", "bg").encode("3")),
        )
        assertEquals(
            obj("""{"type":"background_output","id":"4","thread_id":"t","task_id":"bg"}"""),
            obj(ClientMessage.BackgroundOutput("t", "bg").encode("4")),
        )
    }

    @Test fun aWaitingMessageIsReadByItsFullTextAndNeverItsQueuePosition() {
        val thread = (ServerMessage.decode(
            """{"type":"thread","thread":{"id":"t","steers":[
                {"text":"First line\nSecond line","says":"Waiting for tests to finish","send_now":true},
                {"text":"","images":2,"says":"Read at its next step"},
                {"text":"Earlier","says":"Read","read":true}
            ]}}""",
        ) as ServerMessage.Thread).thread
        val (waiting, images, read) = thread.steers
        assertTrue(waiting.send_now)
        assertFalse(waiting.read)
        assertEquals("Waiting for tests to finish", waiting.says)
        assertEquals("First line", QueueRows.preview(waiting.text, waiting.images))
        assertEquals("2 images", QueueRows.preview(images.text, images.images))
        assertTrue(read.read)
        assertFalse(read.send_now)
        assertEquals(
            obj("""{"type":"queue_action","id":"1","thread_id":"t","index":0,"text":"First line\nSecond line","action":{"kind":"read_now"}}"""),
            obj(waiting.readNow(thread.id).encode("1")),
        )
        val next = ServerMessage.decode("""{"type":"thread","thread":{"id":"t"}}""") as ServerMessage.Thread
        assertTrue(next.thread.steers.isEmpty())
    }

    @Test fun previewsTasksAndAsidesDecode() {
        val preview = ServerMessage.decode(
            """{"type":"turn_preview","re":"5","thread_id":"t","item_id":"i","recap":true,"files":[{"path":"a.rs","change":"bring_back"},{"path":"b.rs","change":"new_kind"}]}""",
        ) as ServerMessage.Reply
        val p = preview.read<TurnPreview>()
        assertTrue(p.recap)
        assertEquals(listOf("bring back", "left as is"), p.files!!.map { it.verb })
        val none = (ServerMessage.decode("""{"type":"turn_preview","re":"6","thread_id":"t","item_id":"i","unavailable":"No checkpoint"}""") as ServerMessage.Reply).read<TurnPreview>()
        assertNull(none.files)
        val out = (ServerMessage.decode("""{"type":"background_output","re":"7","thread_id":"t","task_id":"bg"}""") as ServerMessage.Reply).read<BackgroundOutput>()
        assertNull(out.output)

        val thread = (ServerMessage.decode(
            """{"type":"thread","thread":{"id":"t","background":["npm run dev"],"background_tasks":[{"id":"b1","kind":"shell","title":"npm run dev","since":5,"stoppable":true,"later":1}]}}""",
        ) as ServerMessage.Thread).thread
        assertEquals("b1", thread.backgroundWork.single().id)
        assertTrue(thread.backgroundWork.single().stoppable)
        // An older computer names them only: tasks that can't be opened or stopped.
        val old = (ServerMessage.decode("""{"type":"thread","thread":{"id":"t","background":["npm run dev"]}}""") as ServerMessage.Thread).thread
        assertTrue(old.backgroundWork.single().titleOnly)
        assertFalse(old.backgroundWork.single().stoppable)

        val item = wireJson.decodeFromString(Item.serializer(), """{"id":"i","kind":"user","text":"/model","aside":true}""")
        assertEquals(true, item.aside)
    }

    private fun one(id: String, kind: String, aside: Boolean? = null, text: String? = null) = Block.One(Item(id, kind = kind, aside = aside, text = text))
    private fun steps(id: String) = Block.Steps(listOf(Item(id, kind = "reasoning")))

    @Test fun aTurnEndsWithItsEndOrWhatItStoppedWith() {
        val blocks = listOf(
            one("u1", "user"), steps("s1"), one("a1", "assistant"), one("e1", "turn_end"),
            // Failed: its error ends it.
            one("u2", "user"), steps("s2"), one("x2", "error"), one("c2", "changes"),
            // An aside doesn't start a turn.
            one("u3", "user"), one("n3", "notice"), one("u4", "user", aside = true), steps("s4"), one("l4", "limit"),
            // Still running.
            one("u5", "user"), steps("s5"), one("x5", "error"),
        )
        assertEquals(listOf("e1", "x2", "l4"), TurnRows.ends(blocks, open = true))
        assertEquals(listOf("e1", "x2", "l4", "x5"), TurnRows.ends(blocks, open = false))
        assertTrue(TurnRows.isPrompt(blocks[0]))
        assertTrue(TurnRows.isPrompt(blocks[10]))
        assertFalse(TurnRows.isPrompt(Block.One(Item("w", kind = "user", text = "[Trek] Sub-agent “x” (y, task z) finished:\n\nok"))))
    }

    @Test fun retryOffersTheOtherModels() {
        val models = listOf(ModelOption("claude-opus-5-5"), ModelOption("claude-sonnet-5-5"), ModelOption("claude-haiku-4-5"))
        assertEquals(listOf("claude-opus-5-5", "claude-haiku-4-5"), TurnRows.retryModels(models, "claude-sonnet-5-5").map { it.id })
        // A dated snapshot is the same model.
        assertEquals(listOf("claude-opus-5-5", "claude-sonnet-5-5"), TurnRows.retryModels(models, "claude-haiku-4-5-20251001").map { it.id })
        // No model picked: the agent's default runs, so it isn't offered.
        assertEquals(listOf("claude-sonnet-5-5", "claude-haiku-4-5"), TurnRows.retryModels(models, null).map { it.id })
        val other = listOf(ModelOption("gpt-5.6"), ModelOption("gpt-5.6-sol"))
        assertEquals(listOf("gpt-5.6"), TurnRows.retryModels(other, null, "gpt-5.6-sol").map { it.id })
        // OpenCode with no model named runs none of them, so all are offered.
        assertEquals(listOf("gpt-5.6", "gpt-5.6-sol"), TurnRows.retryModels(other, null, null, "opencode").map { it.id })
    }

    @Test fun aMessageIsWhatWasWritten() {
        val asked = "Then make the cache survive a restart.\n\n<trek-restate>\nRestate it first.\n</trek-restate>"
        assertEquals(MessageText("Then make the cache survive a restart.", restate = true), MessageText.of(asked))
        val consulted = "Fix it.\n\n<trek-consult style=\"advise\" with=\"codex/gpt-5.6-sol/high\">\nAsk first.\n</trek-consult>"
        val sol = MessageText.Consultant("codex", "gpt-5.6-sol", "high")
        assertEquals(MessageText("Fix it.", consult = MessageText.Consult(listOf(sol), MessageText.Style.ADVISE, implement = true)), MessageText.of(consulted))
        assertEquals(MessageText("Plain <trek-restate> mention"), MessageText.of("Plain <trek-restate> mention"))
    }

    @Test fun whatTrekAddedIsALineUnderTheMessage() {
        val arena = "Pick one.\n\n<trek-consult style=\"arena\" with=\"codex/gpt-5.6-sol/high,claude-code/claude-opus-5-6/max\" judge=\"claude-code/claude-opus-5-6/xhigh\" then=\"report\">\nDesign it.\n</trek-consult>"
        val parts = MessageText.of(arena)
        assertEquals("Pick one.", parts.said)
        assertEquals(listOf("codex", "claude-code", "claude-code"), parts.consult?.agents)
        assertEquals(
            "Design arena: gpt-5.6-sol · High, claude-opus-5-6 · Max · judged by claude-opus-5-6 · Extra high · then report",
            parts.consult?.line { it.model },
        )
        val advice = MessageText.of("Fix it.\n\n<trek-consult style=\"advise\" with=\"codex/gpt-5.6-sol/high\" then=\"report\">\nAsk.\n</trek-consult>")
        assertEquals("Consulting Sol · High · advice only", advice.consult?.line { "Sol" })
        // A consult with nobody to ask is no consult.
        assertEquals(null, MessageText.of("Fix it.\n\n<trek-consult with=\"nobody\">\nAsk.\n</trek-consult>").consult)

        val context = "Why?\n\n<trek-context>\n@src/lib/main.rs\nsrc/app.rs:10-20\n```\nfn main() {}\nnot:1-2\n```\nsrc/one.rs:7-7\nTerminal (zsh)\n</trek-context>"
        val sent = MessageText.of(context)
        assertEquals("Why?", sent.said)
        assertEquals(false, sent.ask)
        assertEquals(listOf("main.rs", "app.rs:10–20", "one.rs:7", "Terminal"), sent.context)
        val asked = MessageText.of("Why?\n\n<trek-context>\n@a/b.rs\n</trek-context>\n\n<trek-ask>\nAnswer only.\n</trek-ask>")
        assertEquals(MessageText("Why?", ask = true, context = listOf("b.rs")), asked)
        assertTrue(MessageText.of("Then.\n\n<trek-restate>\nRestate.\n</trek-restate>").hasNotes)
    }

    @Test fun aRestatedTurnAsksToGoAhead() {
        val asked = "Cache it.\n\n<trek-restate>\nRestate it first.\n</trek-restate>"
        val blocks = listOf(one("u1", "user", text = asked), one("a1", "assistant"), one("e1", "turn_end"))
        assertEquals(RestateCheck.GO_AHEAD, RestateCheck.goAhead(blocks, "e1"))
        // A message that didn't ask, or a turn after the go-ahead, has no check.
        val plain = listOf(one("u1", "user", text = "Cache it."), one("e1", "turn_end"))
        assertNull(RestateCheck.goAhead(plain, "e1"))
        // A consult held back goes ahead with it.
        val consult = "\n\n<trek-consult style=\"advise\" with=\"codex/gpt-5.6-sol/high\">\nAsk first.\n</trek-consult>"
        val both = listOf(one("u1", "user", text = "Cache it.\n\n<trek-restate>\nR\n</trek-restate>$consult"), one("e1", "turn_end"))
        assertEquals(RestateCheck.GO_AHEAD + consult, RestateCheck.goAhead(both, "e1"))
    }

    @Test fun aTaskIsNamedByItsKind() {
        assertEquals(listOf("Command", "Watching", "Task", "Task"), listOf("shell", "monitor", "other", null).map(BackgroundWords::kind))
    }

    @Test fun copyResponseTakesTheTurnsAnswerOnly() {
        val items = listOf(
            Item("u1", kind = "user", text = "old"), Item("a0", kind = "assistant", text = "before"), Item("e0", kind = "turn_end"),
            Item("u2", kind = "user", text = "go"), Item("a1", kind = "assistant", text = "One"), Item("r", kind = "reasoning", text = "hm"),
            Item("a2", kind = "assistant", text = "Two"), Item("e1", kind = "turn_end"),
        )
        assertEquals("One\n\nTwo", TurnRows.responseText(items, "e1"))
        assertEquals("", TurnRows.responseText(items, "missing"))
    }

    @Test fun rowWords() {
        assertEquals("Retry with Sonnet 5.5?", Confirmation("retry", "e", ModelOption("s", "Sonnet 5.5")).title)
        assertEquals("Edit", Confirmation("rewind", "u", edit = true).verb)
        assertEquals("Sends after this turn", QueueRows.caption(Queued("a")))
        assertEquals("From Plan the release", QueueRows.caption(Queued("a", from = "Plan the release")))
        assertEquals("From Docs · Sends when your limit resets", QueueRows.caption(Queued("a", from = "Docs", reset = true)))
        assertEquals("2 images", QueueRows.preview("", 2))
        assertEquals("first", QueueRows.preview("\nfirst\nsecond", 0))
        assertEquals(listOf(0, 0, 1), QueueRows.places(listOf(Queued("a"), Queued("b", reset = true), Queued("c"))).map { it.first })
        assertEquals("cargo watch -x test", BackgroundWords.oneLine("cargo  watch -x   test\nmore"))
        val zone = ZoneOffset.UTC
        val noon = 1_760_000_000_000L - 1_760_000_000_000L % 86_400_000L + 12 * 3_600_000L
        assertEquals("12:10 PM", TurnRows.clock(noon + 600_000, now = noon + 3_600_000, zone = zone, locale = Locale.US).replace('\u202F', ' '))
        assertTrue(TurnRows.clock(noon - 2 * 86_400_000L, now = noon, zone = zone, locale = Locale.US).matches(Regex("\\w{3} 12:00.PM")))
        assertTrue(TurnRows.clock(noon - 20 * 86_400_000L, now = noon, zone = zone, locale = Locale.US).matches(Regex("\\w{3} \\d+, 12:00.PM")))
    }

    // Against the demo computer, which does them as a real one does.

    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val model = AppModel(
        PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), Plain),
        OkHttpClient(), scope, "test", { "Phone" },
    ).also { it.startDemo() }

    @After fun stop() = scope.cancel()

    private suspend fun ready() {
        while (model.ui.value.threads.isEmpty()) delay(20)
    }

    private fun thread(id: String) = model.row("${DemoHost.ID}:$id")!!.thread

    @Test fun rewindTakesTheMessageBack() = runBlocking {
        withTimeout(10_000) {
            ready()
            val conn = model.connection(DemoHost.ID)!!
            val ack = conn.request(ClientMessage.TurnAction("t-vite", firstUser("t-vite"), "rewind"), 5_000) as ServerMessage.Ack
            assertEquals("Upgrade to Vite 7 and fix whatever breaks.", ack.text)
            val preview = model.turnPreview("${DemoHost.ID}:t-vite", "x", "undo")
            assertEquals(3, preview.files!!.size)
        }
    }

    private suspend fun firstUser(tid: String): String {
        val conn = model.connection(DemoHost.ID)!!
        val t = conn.request(ClientMessage.Subscribe(tid), 5_000) as ServerMessage.Transcript
        return t.items.first { it.kind == "user" }.id
    }

    @Test fun forkingFromATurnMakesAThread() = runBlocking {
        withTimeout(10_000) {
            ready()
            val conn = model.connection(DemoHost.ID)!!
            val end = (conn.request(ClientMessage.Subscribe("t-markdown"), 5_000) as ServerMessage.Transcript).items.last { it.kind == "turn_end" }.id
            val ack = conn.request(ClientMessage.TurnAction("t-markdown", end, "fork"), 5_000) as ServerMessage.Ack
            val forked = ack.threadId!!
            while (model.row("${DemoHost.ID}:$forked") == null) delay(20)
            assertTrue(thread(forked).title.startsWith("Fork of"))
        }
    }

    @Test fun aQueuedMessageIsChangedDroppedOrRefused() = runBlocking {
        withTimeout(10_000) {
            ready()
            val conn = model.connection(DemoHost.ID)!!
            val first = thread("t-inbox").queued.first()
            conn.request(ClientMessage.QueueAction("t-inbox", 0, false, first.text, "edit", "Changed words"), 5_000)
            while (thread("t-inbox").queued.first().text != "Changed words") delay(20)
            // The old words aren't queued any more: refused, as the computer refuses it.
            try {
                conn.request(ClientMessage.QueueAction("t-inbox", 0, false, first.text, "remove"), 5_000)
                fail("A message that changed meanwhile is refused")
            } catch (e: RequestFailed) {
                assertEquals("conflict", e.code)
            }
            val taken = conn.request(ClientMessage.QueueAction("t-inbox", 0, false, "Changed words", "remove"), 5_000) as ServerMessage.Ack
            assertEquals("Changed words", taken.text)
            // Another thread's message (first now) goes without coming back.
            val other = conn.request(ClientMessage.QueueAction("t-inbox", 0, false, "Leave the release script as it is.", "remove"), 5_000)
            assertNull((other as ServerMessage.Ack).text)
            while (thread("t-inbox").queued.isNotEmpty()) delay(20)
        }
    }

    @Test fun aBackgroundTaskStops() = runBlocking {
        withTimeout(10_000) {
            ready()
            assertEquals("bg-dev", thread("t-background").backgroundWork.single().id)
            val out = model.backgroundOutput("${DemoHost.ID}:t-background", "bg-dev")
            assertTrue(out!!.output!!.contains("vite"))
            model.stopBackground("${DemoHost.ID}:t-background", "bg-dev")
            while (thread("t-background").background_tasks?.single()?.stopping != true) delay(20)
            while (thread("t-background").background_tasks != null) delay(20)
            assertTrue(thread("t-background").backgroundWork.isEmpty())
        }
    }
}
