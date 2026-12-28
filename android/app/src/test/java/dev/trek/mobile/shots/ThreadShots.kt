package dev.trek.mobile.shots

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.ComposeContentTestRule
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.swipeUp
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.RobolectricDeviceQualifiers
import com.github.takahirom.roborazzi.captureScreenRoboImage
import dev.trek.mobile.demo.DemoCards
import dev.trek.mobile.demo.DemoComposer
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.demo.DemoSwitches
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.proto.Steer
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.Screen
import dev.trek.mobile.ui.Tab
import dev.trek.mobile.ui.TrekRoot
import dev.trek.mobile.ui.theme.TrekTheme
import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Rule
import dev.trek.mobile.ui.Breath
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * One thread's every state, light and dark, under the names the iPhone's reference pictures use:
 * the transcript, sub-agents, the model, the composer and its menus, and every card. Pictures go to
 * app/build/outputs/roborazzi/thread-NAME-light.png and -dark.png.
 *
 * A step that finds nothing to tap is left out and the thread is drawn as it is, so a missing
 * control shows in the picture rather than failing the run.
 */
@RunWith(ParameterizedRobolectricTestRunner::class)
@OptIn(ExperimentalRoborazziApi::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = RobolectricDeviceQualifiers.Pixel7)
class ThreadShots(private val name: String, private val mode: String) {
    /** Working dots drawn halfway through their breath, lit, as a picture of the iPhone catches them. */
    @Before fun holdBreath() { Breath.now = { Breath.PERIOD_MS / 2 } }

    /** [git]: the thread's git is read before [act], as a sheet's own reading waits for input in a test. */
    private class Shot(
        val name: String, val thread: String, val act: (ComposeContentTestRule.() -> Unit)? = null,
        /** The demo's switches for it, set before it starts ([DemoSwitches]). */
        val switches: DemoSwitches.() -> Unit = {},
        val git: Boolean = false,
    )

    companion object {
        private const val PAIRING = "crates/trek-remote/src/pairing.rs"

        private val shots: List<Shot> = buildList {
            fun shot(name: String, thread: String, act: (ComposeContentTestRule.() -> Unit)? = null) = add(Shot(name, thread, act))
            fun gitShot(name: String, act: ComposeContentTestRule.() -> Unit) = add(Shot(name, "t-tailscale", act, git = true))
            fun switched(name: String, thread: String, switches: DemoSwitches.() -> Unit, act: (ComposeContentTestRule.() -> Unit)? = null) =
                add(Shot(name, thread, act, switches))

            // The transcript.
            shot("transcript-working", "t-inbox")
            switched("waiting", "t-inbox", {
                steers = listOf(Steer("Check the pinned rows too.\nInclude snoozed threads.", "Waiting for cargo test -p trek-core to finish", send_now = true))
            })
            shot("transcript-top", "t-inbox") { back(4) }
            shot("jump-to-latest", "t-inbox") { back(3) }
            shot("subagents-collapsed", "t-inbox")
            shot("parity-transcript", "t-parity")
            shot("chat-no-project", "t-chat")
            switched("streaming-answer", "t-chat", { stream = "t-chat"; still = true })
            switched("could-not-load", "t-chat", { noAnswer = "t-chat" })
            shot("crash-failed", "t-crash")
            shot("long-message", "t-crash") { tap("show-all") }
            switched("offline-bar", "t-wrap", { bar = "offline" })
            switched("muse-bar", "t-wrap", { bar = "muse" })
            shot("docs-working", "t-docs")
            shot("failed", "t-vite")
            shot("limit", "t-limit")
            shot("offline-working", "t-offline")
            shot("other-agent-worktree", "t-worktree")
            shot("release-thread", "t-release")
            shot("settled-onboarding", "t-onboarding")
            shot("settled-tokio", "t-tokio")
            shot("snoozed-glass", "t-glass")
            shot("changes-and-pr-bar", "t-tailscale")
            shot("side-chat-existing", "t-tailscale-side")
            // `/side` with a question: the sheet finds the thread's side chat and asks it there.
            shot("side-chat", "t-tailscale") {
                tap("composer")
                onNodeWithTag("composer").performTextInput("/side Where does the QR code get drawn?")
                tap("send")
                runFor(4_200)
            }
            // A move to Claude Code held for `t-release`'s next message ([DemoComposer.held]).
            shot("switch-preview", "t-release") { tap("switch-preview") }

            // Rows around messages.
            shot("message-edit", "t-release") { first("edit") }
            shot("message-rewind", "t-release") { first("rewind") }
            shot("turn-retry-model", "t-release") { first("retry") }
            shot("retry-models-menu", "t-release") { onAllNodesWithTag("turn-menu").onLast().performClick() }
            shot("queued-message-menu", "t-inbox") { first("queued-menu") }
            shot("actions-menu", "t-inbox") { said("Thread actions") }
            shot("snooze-sheet", "t-tailscale") { said("Thread actions"); settle(); words("Snooze"); settle(); words("Pick a time") }
            shot("delete-confirm", "t-worktree") { said("Thread actions"); settle(); words("Delete") }
            shot("background-strip", "t-background")
            shot("background-output", "t-background") { tap("background-task") }
            // One task: the strip as it is (a tap on it would open the task's output).
            shot("background-strip-open", "t-inbox")

            // Sub-agents.
            shot("sub-agents-profile", "t-profile")
            switched("subagent-needs-you", "t-profile", { subAsk = "secret" })
            shot("subagent-thread-profile-bench", "t-profile") { row("Benchmark the scroll") }
            shot("subagent-opens-thread", "t-inbox") { row("Review the inbox section rules") }
            shot("subagent-waiting", "t-waiting")
            shot("at-work-sheet", "t-inbox") { tap("at-work-pill") }

            // The model and the composer.
            shot("model-picker", "t-inbox") { tap("chip-model") }
            shot("model-picker-end", "t-inbox") { tap("chip-model"); settle(); onNodeWithTag("model-sheet").performTouchInput { swipeUp() } }
            shot("access-menu", "t-inbox") { tap("chip-access") }
            shot("plan-mode-on", "t-inbox") { tap("chip-plan") }
            shot("consult-picker", "t-inbox") { tap("chip-consult") }
            shot("followup-menu", "t-inbox") { tap("follow-up-mode") }
            shot("attach-menu", "t-inbox") { said("Attach") }
            shot("commands-picker", "t-inbox") { tap("composer"); onNodeWithTag("composer").performTextInput("/") }
            shot("composer-focused", "t-ratelimit") { tap("composer") }
            shot("composer-draft", "t-ratelimit") { tap("composer"); onNodeWithTag("composer").performTextInput("Please use Postgres") }
            shot("context-sheet", "t-inbox") { tap("context-pill") }
            shot("context-sheet-ready", "t-parity") { tap("context-pill") }

            // Cards that ask.
            shot("approval-destructive", "t-flaky")
            // At the largest text (font scale 1.5): the card's title wraps, its code block runs wide.
            shot("approval-destructive-large", "t-flaky")
            shot("approval-menu", "t-flaky") { tap("approval-more") }
            shot("always-allow-rule", "t-flaky") { tap("approval-more"); settle(); tap("always-allow") }
            shot("question", "t-ratelimit")
            shot("question-several", "t-quiz")
            shot("plan", "t-settings")
            shot("secret-request", "t-weather")
            shot("server-ask-choices", "t-huts")
            switched("server-ask-always", "t-huts", { serverAsk = "always" })
            switched("server-ask-form", "t-huts", { serverAsk = "form" })

            // Answers.
            shot("markdown", "t-markdown")
            shot("markdown-end", "t-markdown") { back(2) }
            shot("images", "t-markdown") { scrollTo("answer-image") }
            shot("image-viewer", "t-markdown") { scrollTo("answer-image"); first("answer-image") }
            shot("wrap-lists", "t-wrap")
            shot("select-answer", "t-wrap") { onAllNodesWithTag("answer").onFirst().performTouchInput { longClick() } }
            shot("quote-picker", "t-wrap") { first("quote") }
            shot("math", "t-math")
            shot("viz", "t-viz")

            // Git and the diff.
            gitShot("git-sheet") { tap("git") }
            gitShot("git-sheet-end") { tap("git"); settle(); repeat(4) { onNodeWithTag("git-list").performTouchInput { swipeUp() } } }
            gitShot("diff-sheet") { scrollTo("view-diff"); tap("view-diff") }
            gitShot("diff-file") { scrollTo("view-diff"); tap("view-diff"); settle(); tap("file-$PAIRING") }

            // The live cards, each held in one state on the `t-card` thread.
            DemoCards.states.forEach { shot("card-$it", DemoCards.THREAD) }
        }

        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}-{1}")
        fun cases() = shots.flatMap { listOf(arrayOf<Any>(it.name, "light"), arrayOf<Any>(it.name, "dark")) }

        private fun ComposeContentTestRule.settle() = waitForIdle()

        /** Lets the demo computer's turn run on for [ms], drawing as it goes. */
        private fun ComposeContentTestRule.runFor(ms: Long) {
            repeat((ms / 150).toInt()) {
                Thread.sleep(150)
                mainClock.advanceTimeBy(250)
            }
            waitForIdle()
        }
        private fun ComposeContentTestRule.tap(tag: String) = onNodeWithTag(tag, useUnmergedTree = false).performClick()
        private fun ComposeContentTestRule.first(tag: String) = onAllNodesWithTag(tag).onFirst().performClick()
        private fun ComposeContentTestRule.said(description: String) = onNodeWithContentDescription(description, substring = true).performClick()
        private fun ComposeContentTestRule.words(text: String) = onNodeWithText(text, substring = true).performClick()
        private fun ComposeContentTestRule.scrollTo(tag: String) = onNodeWithTag("transcript").performScrollToNode(hasTestTag(tag))
        private fun ComposeContentTestRule.row(text: String) {
            onNodeWithTag("transcript").performScrollToNode(hasText(text, substring = true))
            onNodeWithText(text, substring = true).performClick()
        }

        /** Scrolls back up the transcript, a screen at a time. */
        private fun ComposeContentTestRule.back(times: Int) = repeat(times) {
            onNodeWithTag("transcript").performTouchInput { swipeDown() }
            waitForIdle()
        }
    }

    @get:Rule val compose = createComposeRule()

    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @After fun stop() {
        DemoCards.held = null
        DemoSwitches.reset()
        DemoComposer.held = false
        scope.cancel()
    }

    @Test fun shot() {
        val shot = shots.first { it.name == name }
        DemoCards.held = name.removePrefix("card-").takeIf { name.startsWith("card-") }
        DemoSwitches.reset()
        shot.switches(DemoSwitches)
        DemoComposer.held = name == "switch-preview"
        val model = AppModel(
            PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), Plain),
            OkHttpClient(), scope, "shots", { "Phone" },
        ).also { it.startDemo() }
        if (mode == "dark") RuntimeEnvironment.setQualifiers("+night")
        if (name.endsWith("-large")) RuntimeEnvironment.setFontScale(1.5f)
        val start = listOf(Screen.Thread("${DemoHost.ID}:${shot.thread}"))
        compose.setContent { TrekTheme { TrekRoot(model, startTab = Tab.Threads, start = start) } }
        compose.waitUntil(10_000) { model.ui.value.threads.isNotEmpty() }
        settle(8)
        if (shot.git) {
            // A sheet's own effects wait for input to run in a test: its git is read before it opens.
            val key = "${DemoHost.ID}:${shot.thread}"
            model.git.load(key)
            compose.waitUntil(10_000) { model.git.ui.value.run { key in status && key in branches } }
        }
        shot.act?.let { act ->
            // A control this build doesn't have yet: the thread as it is.
            runCatching { compose.act() }.onFailure { println("thread-$name: ${it.message?.lineSequence()?.firstOrNull()}") }
            settle(4)
        }
        captureScreenRoboImage("build/outputs/roborazzi/thread-$name-$mode.png")
        if (name == "waiting") {
            compose.onNodeWithText("Check the pinned rows too.").assertIsDisplayed()
            compose.onNodeWithText("Waiting for cargo test -p trek-core to finish").assertIsDisplayed()
            val key = "${DemoHost.ID}:${shot.thread}"
            val queued = model.row(key)!!.thread.queued
            compose.onNodeWithText("Send now").performClick()
            compose.waitUntil(5_000) { model.row(key)?.thread?.steers?.isEmpty() == true }
            settle(2)
            compose.onNodeWithTag("steers-strip").assertDoesNotExist()
            compose.onNodeWithTag("queued-strip").assertIsDisplayed()
            assertEquals(queued, model.row(key)!!.thread.queued)
            captureScreenRoboImage("build/outputs/roborazzi/thread-read-$mode.png")
        }
    }

    private fun settle(times: Int) {
        repeat(times) {
            Thread.sleep(150)
            compose.mainClock.advanceTimeBy(250)
        }
        compose.waitForIdle()
    }
}
