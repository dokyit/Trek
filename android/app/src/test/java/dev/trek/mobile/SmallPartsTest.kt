package dev.trek.mobile

import android.os.Looper
import androidx.compose.ui.text.SpanStyle
import dev.trek.mobile.demo.DemoCards
import dev.trek.mobile.demo.DemoComposer
import dev.trek.mobile.demo.DemoData
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.demo.DemoSwitches
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.DraftStore
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.LongText
import dev.trek.mobile.model.MapPrefs
import dev.trek.mobile.model.NewThreadIn
import dev.trek.mobile.model.ProjectGroup
import dev.trek.mobile.model.StatusLook
import dev.trek.mobile.model.ThreadBarWords
import dev.trek.mobile.model.Unsent
import dev.trek.mobile.model.cancelledDetail
import dev.trek.mobile.model.checksCancelled
import dev.trek.mobile.model.chipParts
import dev.trek.mobile.proto.AskContextCard
import dev.trek.mobile.proto.CardAction
import dev.trek.mobile.proto.CardKind
import dev.trek.mobile.proto.CardPhase
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ContextCard
import dev.trek.mobile.proto.FailingChecks
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.HomeMessage
import dev.trek.mobile.proto.Limit
import dev.trek.mobile.proto.OfflineWait
import dev.trek.mobile.proto.ProjectRef
import dev.trek.mobile.proto.ProjectSummary
import dev.trek.mobile.proto.PushSettings
import dev.trek.mobile.proto.RemoteCard
import dev.trek.mobile.proto.RunState
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.SetSettings
import dev.trek.mobile.proto.SettingsChange
import dev.trek.mobile.proto.ThreadAction
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.AnswerText
import dev.trek.mobile.ui.CHIP_ROOM
import dev.trek.mobile.ui.settings.NtfyWords
import java.io.File
import java.nio.file.Files
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** Small parts the iPhone and the computer's own screens have, with the iPhone's rules (its SmallPartsTests, ComposerBarsTests). */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class SmallPartsTest {
    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @After fun stop() {
        scope.cancel()
        DemoSwitches.reset()
        DemoComposer.held = false
    }

    private fun demo() = AppModel(PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), Plain), OkHttpClient(), scope, "tests", { "Phone" })
        .also { m -> m.startDemo(); until { m.ui.value.threads.isNotEmpty() && m.ui.value.hosts.any { Feature.FAILED_CHECKS in it.features } } }

    private fun until(done: () -> Boolean) {
        val end = System.currentTimeMillis() + 10_000
        while (!done()) {
            check(System.currentTimeMillis() < end) { "It took too long" }
            // The main thread's clock stands still by itself: what waits on it would never come.
            shadowOf(Looper.getMainLooper()).idleFor(java.time.Duration.ofMillis(10))
            Thread.sleep(10)
        }
    }

    private fun key(thread: String) = "${DemoHost.ID}:$thread"

    private fun json(m: ClientMessage): JsonObject = wireJson.parseToJsonElement(m.encode(null)).jsonObject

    private fun thread(extra: String): ThreadSummary = wireJson.decodeFromString("""{"id":"t","title":"t"$extra}""")

    // Run again

    @Test fun cancelledChecksOfferToRunAgain() {
        val card = DemoCards.card("pr-cancelled", 0)
        assertTrue(card.checksCancelled)
        assertEquals(listOf(CardAction.RERUN), card.actions)
        assertEquals("1 passed", card.cancelledDetail)
        assertEquals("pr-checking", DemoCards.after(CardAction.RERUN, "pr-cancelled"))
    }

    @Test fun theChipSaysChecksWereCancelled() {
        fun pr(step: String) = RemoteCard(kind = CardKind.PR, phase = CardPhase.OPEN, number = 128, step = step)
        assertEquals("Checks cancelled", pr("5 checks were cancelled").chipParts.second)
        assertEquals("Checks cancelled", pr("1 check was cancelled").chipParts.second)
        assertEquals("Open", pr("1 of 5 checks failing: test").chipParts.second)
        assertFalse(pr("Merge failed: 2 checks were cancelled").checksCancelled)
    }

    // + on a project's header

    @Test fun aProjectsPlusStartsOnTheComputerThatHasIt() {
        fun group(ref: ProjectRef?, vararg on: String) =
            ProjectGroup("name:x", ref, emptyList(), on.map { HostThread(it, thread("").copy(project = ref)) })
        val trek = ProjectRef("p-trek", "Trek")
        val both = mapOf("mac" to listOf(ProjectSummary("p-trek")), "pc" to listOf(ProjectSummary("p-trek")))
        assertEquals(NewThreadIn("pc", "p-trek"), NewThreadIn.of(group(trek, "pc", "mac"), both))
        assertNull("the computer no longer has it", NewThreadIn.of(group(trek, "pc"), mapOf("mac" to both.getValue("mac"))))
        assertNull("in no project", NewThreadIn.of(group(null, "mac"), both))
        assertNull(NewThreadIn.of(group(ProjectRef(""), "mac"), both))
    }

    // The pencil

    @Test fun aThreadWithAnUnsentMessageIsMarked() {
        val kept = MutableStateFlow(emptySet<String>())
        val unsent = Unsent(kept)
        assertTrue(unsent.now.isEmpty())
        kept.value = setOf("mac:t1")
        assertEquals(setOf("mac:t1"), unsent.now)
        // On its way, it isn't left unsent, however many are; refused, it is again.
        unsent.began("mac:t1")
        unsent.began("mac:t1")
        unsent.ended("mac:t1")
        assertTrue(unsent.now.isEmpty())
        unsent.ended("mac:t1")
        assertEquals(setOf("mac:t1"), unsent.now)
    }

    @Test fun typingOnDoesntChangeWhoseDraftsThereAre() {
        val store = DraftStore(MapPrefs(), now = { 1_000 })
        store.set("a", "one")
        val before = store.kept.value
        store.set("a", "one more letter")
        assertEquals(setOf("a"), before)
        assertEquals(before, store.kept.value)
        store.clear("a")
        assertTrue(store.kept.value.isEmpty())
    }

    // The even-pace mark

    @Test fun anEvenPaceIsHowFarThroughItsWindowALimitIs() {
        val h = 3_600_000L
        val now = 1_000_000_000_000L
        fun pace(window: String?, left: Long?) = Limit("Limit", 40.0, left?.let { now + it }, window).pace(now)
        assertEquals(0.6, pace("5h", 2 * h)!!, 0.0001)
        assertEquals(0.5, pace("7d", 84 * h)!!, 0.0001)
        assertEquals(1.0 / 3, pace("90m", h)!!, 0.0001)
        assertEquals(0.0, pace("5h", 5 * h)!!, 0.0)
        // Nothing to go by: no reset, one gone by or further off than its window.
        for ((window, left) in listOf(
            "5h" to null, null to h, "5h" to 0L, "5h" to -h, "5h" to 6 * h, "" to h, "h" to h, "0h" to h, "5w" to h, "99999999999999999d" to h,
        )) assertNull("$window $left", pace(window, left))
    }

    // Failing checks

    @Test fun aFailingPullRequestRidesOnItsRow() {
        val t = thread(
            ""","needs":{"kind":"failed","text":"CI failed: clippy and 1 more"},"checks":{"url":"https://github.com/acme/web/pull/128","number":128,"failing":["clippy","test (macos)"],"bar":true,"newer_field":1}""",
        )
        val checks = t.checks!!
        assertTrue(checks.bar && !checks.stopped && !checks.sending && !checks.auto)
        assertEquals("CI failed", ThreadBarWords.checksTitle(checks))
        assertEquals("#128: clippy, test (macos)", ThreadBarWords.checksDetail(checks))
        assertEquals("CI failed", StatusLook.of(t)?.label)
        assertEquals("Failed", StatusLook.of(t.copy(run_state = "failed"))?.label)
        val stopped = FailingChecks("u", 3, listOf("lint"), stopped = true)
        assertEquals("CI still failing", ThreadBarWords.checksTitle(stopped))
        assertEquals("#3: lint. Trek stopped sending it after 2 tries.", ThreadBarWords.checksDetail(stopped))
    }

    @Test fun theBarsButtonsGoToTheComputer() {
        fun kind(a: ThreadAction) = json(HomeMessage.Act("t", a))["action"]!!.jsonObject["kind"]!!.jsonPrimitive.content
        assertEquals("send_failed_checks", kind(ThreadAction.SendFailedChecks))
        assertEquals("dismiss_failed_checks", kind(ThreadAction.DismissFailedChecks))
        assertEquals("end_muse_hour", kind(ThreadAction.EndMuseHour))
    }

    @Test fun failingChecksAreSentAndDismissed() {
        val model = demo()
        val at = key("t-tailscale")
        fun checks() = model.row(at)!!.thread.checks
        assertTrue(checks()!!.bar)
        model.actions.sendFailedChecks(model.row(at)!!)
        until { checks()?.sending == true }
        until { checks() == null && model.row(at)!!.thread.runState == RunState.WORKING }
    }

    @Test fun dismissedChecksAreGoneAtOnce() {
        val model = demo()
        val at = key("t-tailscale")
        model.actions.dismissFailedChecks(model.row(at)!!)
        assertNull(model.row(at)!!.thread.checks)
        assertNull(model.row(at)!!.thread.needs)
    }

    @Test fun aProjectSendsItsChecksByItself() {
        val model = demo()
        val at = key("t-tailscale")
        model.actions.sendChecksByItself(DemoHost.ID, "p-trek", true)
        assertTrue(model.row(at)!!.thread.checks!!.auto)
        until { model.ui.value.hosts.first { it.hostId == DemoHost.ID }.settings?.send_failed_checks == listOf("p-trek") }
    }

    /** Refused, each is as it was: the row, what the project does by itself, the move that waits, and Compact. */
    @Test fun whatTheComputerRefusesIsPutBack() {
        DemoSwitches.bar = "muse"
        DemoComposer.held = true
        val model = demo()
        val checks = key("t-tailscale")
        val muse = key("t-wrap")
        val row = model.row(checks)!!
        val hour = model.row(muse)!!
        DemoSwitches.refuses = true
        model.actions.dismissFailedChecks(row)
        assertNull(model.row(checks)!!.thread.checks)
        until { model.row(checks)!!.thread.checks != null }
        assertEquals(row.thread.needs, model.row(checks)!!.thread.needs)
        model.actions.endMuseHour(hour)
        assertNull(model.row(muse)!!.thread.muse_until)
        until { model.row(muse)!!.thread.muse_until == hour.thread.muse_until }
        model.actions.sendChecksByItself(DemoHost.ID, "p-trek", true)
        assertTrue(model.row(checks)!!.thread.checks!!.auto)
        until { !model.row(checks)!!.thread.checks!!.auto }
        val moving = key("t-release")
        val switch = model.row(moving)!!.thread.pending_switch!!
        model.stayOnAgent(moving)
        assertNull(model.row(moving)!!.thread.pending_switch)
        until { model.row(moving)!!.thread.pending_switch == switch }
        val refused = AtomicBoolean()
        model.actions.compact(row) { refused.set(true) }
        until { refused.get() }
    }

    // The network, a shared folder, Muse

    @Test fun offlineSaysWhenItTriesAgain() {
        val now = 1_000_000_000_000L
        fun said(seconds: Long) = ThreadBarWords.offline(OfflineWait(now + seconds * 1_000), now)
        assertEquals("Trying again in 15 s", said(15))
        assertEquals("Trying again in 1 min", said(60))
        assertEquals("Trying again in 2 min", said(119))
        assertEquals("Trying again now", said(0))
        assertEquals("Trying again now", said(-5))
        assertEquals("Trying again now", ThreadBarWords.offline(OfflineWait(), now))
        // Part of a second is still a second.
        assertEquals("Trying again in 1 s", ThreadBarWords.offline(OfflineWait(now + 200), now))
    }

    @Test fun aRowSaysWhatStandsInItsWay() {
        val t = thread(""","shares_folder":true,"offline_wait":{"retries_at":5},"muse_until":7""")
        assertTrue(t.shares_folder)
        assertEquals(5L, t.offline_wait?.retries_at)
        assertEquals(7L, t.muse_until)
        val plain = thread("")
        assertFalse(plain.shares_folder)
        assertNull(plain.offline_wait)
        assertNull(plain.muse_until)
        assertNotNull("trying now", thread(""","offline_wait":{}""").offline_wait)
    }

    @Test fun museSaysHowLongItMayStillMessage() {
        assertEquals("Muse can message for 50 min", ThreadBarWords.muse(3_000_000, 0))
        assertEquals("Muse can message for 1 min", ThreadBarWords.muse(1_000, 0))
        assertNull(ThreadBarWords.muse(1_000, 1_000))
        DemoSwitches.bar = "muse"
        val model = demo()
        val at = key("t-wrap")
        assertNotNull(model.row(at)!!.thread.muse_until)
        model.actions.endMuseHour(model.row(at)!!)
        assertNull(model.row(at)!!.thread.muse_until)
    }

    // Long messages

    @Test fun aLongMessageFolds() {
        fun lines(n: Int) = (1..n).joinToString("\n") { "line $it" }
        assertNull(LongText.preview(""))
        assertNull(LongText.preview(lines(24)))
        assertEquals(lines(24) + " …", LongText.preview(lines(25)))
        assertNull(LongText.preview("x".repeat(1_500)))
        assertEquals("x".repeat(1_500) + " …", LongText.preview("x".repeat(1_501)))
        // A character past the limit isn't cut in two.
        assertEquals("x".repeat(1_498) + " …", LongText.preview("x".repeat(1_498) + "\uD83D\uDE00 and more"))
        // Back to a line's end where one is close by, and not where it's far.
        assertEquals("a".repeat(1_400) + " …", LongText.preview("a".repeat(1_400) + "\n" + "b".repeat(300)))
        assertTrue(LongText.preview("a\n" + "b".repeat(3_000))!!.length > 1_400)
    }

    @Test fun aLongMessageSaysHowMuchThereIs() {
        assertEquals("640 bytes", LongText.size("x".repeat(640)))
        assertEquals("12 KB", LongText.size("x".repeat(12_000)))
        assertEquals("2.1 MB", LongText.size("x".repeat(2_100_000)))
        assertEquals("2 MB", LongText.size("x".repeat(2_000_000)))
        assertEquals("4 bytes", LongText.size("\uD83D\uDE00"))
    }

    @Test fun aLongMessageIsLaidOutInPieces() {
        val text = (1..45).joinToString("\n") { "line $it" }
        val pieces = LongText.chunks(text)
        assertEquals(3, pieces.size)
        assertEquals(text, pieces.joinToString("\n"))
        // One enormous line is cut mid-line.
        val line = "y".repeat(9_000)
        assertEquals(listOf(4_000, 4_000, 1_000), LongText.chunks(line).map { it.length })
        assertEquals(line, LongText.chunks(line).joinToString(""))
        assertFalse(LongText.chunks("a\r\n".repeat(30)).any { it.endsWith("\r") })
    }

    @Test fun theDemosCrashReportFolds() {
        val report = DemoData(1_766_000_000_000L).items.getValue("t-crash").first { it.kind == "user" }.text!!
        assertTrue(LongText.preview(report)!!.length <= LongText.FOLD_BYTES + 2)
        assertTrue(LongText.size(report).endsWith(" MB"))
    }

    // Selecting from an answer

    @Test fun anAnswerIsOneTextToSelectFrom() {
        val said = "# Title\n\nRun `git push` **now**.\n\n- one\n- two\n\n1. first\n2. second\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```sh\nls -l\n```"
        val pieces = AnswerText.pieces(said, SpanStyle(), SpanStyle())
        assertEquals(1, pieces.size)
        assertEquals(
            "Title\n\nRun git push now.\n\n• one\n• two\n\n1. first\n2. second\n\na  \tb\n1  \t2\n\nls -l", pieces[0].text.trimEnd(),
        )
    }

    @Test fun nothingTheChipsAreDrawnWithIsCopied() {
        val said = "Edit `src/auth/session.rs` and run `./migrate --all`."
        val text = AnswerText.pieces(said, SpanStyle(), SpanStyle()).single().text
        assertEquals("Edit src/auth/session.rs and run ./migrate --all.", text)
        assertFalse(CHIP_ROOM in text)
    }

    @Test fun aVeryLongAnswerIsAFewTexts() {
        val said = (1..60).joinToString("\n\n") { "Paragraph $it. " + "word ".repeat(200).trim() }
        val pieces = AnswerText.pieces(said, SpanStyle(), SpanStyle())
        assertTrue(pieces.size in 2..5)
        assertTrue(pieces.last().text.contains("Paragraph 60."))
    }

    // What fills the context

    @Test fun theContextCardIsReadPartByPart() {
        assertEquals("context_card", json(AskContextCard("t"))["type"]!!.jsonPrimitive.content)
        val said = ServerMessage.decode(
            """{"type":"context_card","re":"1","thread_id":"t","used":120000,"window":200000,"reserved":6666,"parts":[
            {"kind":"system","label":"System","tokens":21000,"detail":[{"label":"Its own prompt","value":null}],"note":"Estimated."},
            {"kind":"messages","label":"Messages","tokens":99000,"detail":[],"note":null},
            {"kind":"free","label":"Free","tokens":73334},{"kind":"reserved","label":"Reserved","tokens":6666}],"compact":"ready"}""",
        )
        val card = (said as ServerMessage.Reply).read<ContextCard>()
        assertEquals(listOf("system", "messages"), card.filled.map { it.kind })
        assertEquals(73_334L, card.free)
        assertEquals(6_666L, card.held)
        assertEquals("ready", card.compact)
        // A computer that lists neither: worked out from the rest.
        val bare = ContextCard(used = 120_000, window = 200_000, reserved = 10_000)
        assertEquals(70_000L, bare.free)
        assertEquals(10_000L, bare.held)
        assertEquals("none", bare.compact)
    }

    @Test fun theDemosContextAddsUp() {
        val model = demo()
        val row = model.row(key("t-parity"))!!
        var card: ContextCard? = null
        scope.launch { card = model.contextCard(row) }
        until { card != null }
        assertEquals(card!!.window, card!!.parts.sumOf { it.tokens })
        assertEquals(row.thread.context!!.used, card!!.filled.sumOf { it.tokens })
    }

    // ntfy

    @Test fun theStepsNameAServerOfOnesOwn() {
        for (server in listOf("https://ntfy.sh", "https://ntfy.sh/", " HTTPS://ntfy.sh ", "ntfy.sh")) {
            assertTrue(server, NtfyWords.isDefault(server))
            assertEquals(3, NtfyWords.steps(PushSettings(server = server)).size)
        }
        assertEquals(
            "Turn on “Use another server” and enter https://ntfy.example.com.",
            NtfyWords.steps(PushSettings(server = "https://ntfy.example.com")).last(),
        )
    }

    @Test fun aPushChangeGoesAloneAndTheTopicStaysOutOfLogs() {
        assertEquals(setOf("type", "push_test"), json(SetSettings(SettingsChange(pushTest = true))).keys)
        assertEquals("https://ntfy.example.com", json(SetSettings(SettingsChange(pushServer = "https://ntfy.example.com")))["push_server"]!!.jsonPrimitive.content)
        assertFalse("made-up-topic" in PushSettings(enabled = true, topic = "made-up-topic").toString())
    }
}
