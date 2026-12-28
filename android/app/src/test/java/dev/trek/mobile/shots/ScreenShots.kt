package dev.trek.mobile.shots

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.ExperimentalTestApi
import kotlinx.coroutines.test.StandardTestDispatcher
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.click
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.junit4.ComposeContentTestRule
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToKey
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.RobolectricDeviceQualifiers
import com.github.takahirom.roborazzi.captureScreenRoboImage
import dev.trek.mobile.demo.DemoCards
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.demo.DemoStage
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.AppearanceKey
import dev.trek.mobile.model.ArtPiece
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.model.MapPrefs
import dev.trek.mobile.model.SharingRecipient
import dev.trek.mobile.phone.PhoneModels
import dev.trek.mobile.phone.PhoneStore
import dev.trek.mobile.phone.SealedBox
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.Places
import dev.trek.mobile.ui.Screen
import dev.trek.mobile.ui.Tab
import dev.trek.mobile.ui.TrekRoot
import dev.trek.mobile.ui.place
import dev.trek.mobile.ui.theme.TrekTheme
import java.io.File
import java.nio.file.Files
import java.util.UUID
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Response
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.After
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
 * Every screen drawn from the demo, light and dark, with no emulator. Pictures are made by
 * `./gradlew recordRoborazziDebug` into app/build/outputs/roborazzi/NAME-light.png and
 * NAME-dark.png. A plain test run draws nothing; it only checks each screen comes up.
 *
 * A screen of yours: add one line to [screens]. It opens in the app as it is, tab bar included.
 */
@RunWith(ParameterizedRobolectricTestRunner::class)
@OptIn(ExperimentalRoborazziApi::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = RobolectricDeviceQualifiers.Pixel7)
class ScreenShots(private val name: String, private val mode: String) {
    /** Working dots drawn halfway through their breath, lit, as a picture of the iPhone catches them. */
    @Before fun holdBreath() { Breath.now = { Breath.PERIOD_MS / 2 } }

    companion object {
        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}-{1}")
        fun cases() = screens.flatMap { (name) -> listOf(arrayOf<Any>(name, "light"), arrayOf<Any>(name, "dark")) }

        private fun thread(id: String) = listOf(Screen.Thread("${DemoHost.ID}:$id"))

        /**
         * The themes, and (only with `TREK_SHOTS=all`: they're many) each text size and piece of art,
         * on the screens the iPhone's pictures of them show. By name, what Settings › Appearance has.
         */
        private val drawn: Map<String, Map<String, String>> = buildMap {
            for (look in listOf("console", "journal", "alpenglow")) for (on in listOf("page", "thread", "threads")) {
                // Alpenglow's own art comes with it from a Mac that has it on, as in the iPhone's pictures.
                val art = if (look == "alpenglow") mapOf(AppearanceKey.BACKGROUND to "builtin:paintings/matterhorn", AppearanceKey.DIM to "0") else emptyMap()
                put("appearance-look-$look-$on", mapOf(AppearanceKey.TREK_THEME to look) + art)
            }
            if (System.getenv("TREK_SHOTS") == "all") {
                for (size in listOf("small", "medium", "xLarge", "xxLarge")) for (on in listOf("thread", "threads")) {
                    put("appearance-text-$size-$on", mapOf(AppearanceKey.TEXT_SIZE to size))
                }
                for (art in ArtPiece.all) put("appearance-art-${art.spec.substringAfterLast(':').substringAfterLast('/')}", mapOf(AppearanceKey.BACKGROUND to art.spec, AppearanceKey.DIM to "0"))
            }
        }

        /** Name, tab, and the screens pushed over it. */
        val screens: List<Triple<String, Tab, List<Screen>>> = listOf(
            Triple("list", Tab.Threads, emptyList()),
            Triple("basecamp", Tab.Basecamp, emptyList()),
            Triple("basecamp-no-threads", Tab.Basecamp, emptyList()),
            Triple("basecamp-end", Tab.Basecamp, emptyList()),
            Triple("basecamp-bar", Tab.Basecamp, emptyList()),
            Triple("basecamp-week", Tab.Basecamp, emptyList()),
            Triple("basecamp-week-end", Tab.Basecamp, emptyList()),
            Triple("basecamp-all", Tab.Basecamp, emptyList()),
            Triple("basecamp-all-end", Tab.Basecamp, emptyList()),
            Triple("notes", Tab.Notes, emptyList()),
            settingsTab("settings-top"), settingsTab("settings-2"), settingsTab("settings-3"), settingsTab("settings-end"),
            settingsTab("machine-top", place(Places.MACHINE, DemoHost.ID)), settingsTab("machine-end", place(Places.MACHINE, DemoHost.ID)),
            settingsTab("machine-ntfy", place(Places.MACHINE, DemoHost.ID)),
            Triple("notes-empty", Tab.Notes, emptyList()),
            Triple("notes-menu", Tab.Notes, emptyList()),
            Triple("notes-none", Tab.Notes, emptyList()),
            Triple("usage", Tab.Basecamp, listOf(Screen.Place(Places.USAGE))),
            Triple("usage-end", Tab.Basecamp, listOf(Screen.Place(Places.USAGE))),
            Triple("usage-confirm", Tab.Basecamp, listOf(Screen.Place(Places.USAGE))),
            Triple("usage-sheet", Tab.Threads, emptyList()),
            Triple("search", Tab.Search, emptyList()),
            Triple("search-two-machines", Tab.Search, emptyList()),
            Triple("search-hits", Tab.Search, emptyList()),
            Triple("search-scrolled", Tab.Search, emptyList()),
            Triple("search-sub-agent", Tab.Search, emptyList()),
            Triple("search-none", Tab.Search, emptyList()),
            Triple("newthread", Tab.Threads, listOf(Screen.NewThread)),
            Triple("newthread-two-machines", Tab.Threads, listOf(Screen.NewThread)),
            Triple("newthread-model", Tab.Threads, listOf(Screen.NewThread)),
            Triple("newthread-access", Tab.Threads, listOf(Screen.NewThread)),
            Triple("newthread-project-menu", Tab.Threads, listOf(Screen.NewThread)),
            Triple("newthread-clone", Tab.Threads, listOf(Screen.NewThread)),
            Triple("newthread-study-menu", Tab.Threads, listOf(Screen.NewThread)),
            Triple("newthread-study", Tab.Threads, listOf(Screen.NewStudy("learn", DemoHost.ID))),
            note("note"), note("note-edit"), note("note-colours"), note("note-menu"), note("note-delete"), note("note-conflict"),
            note("note-images", "n-sketch"),
            Triple("note-new", Tab.Notes, emptyList()),
            Triple("approval", Tab.Threads, thread("t-flaky")),
            Triple("question", Tab.Threads, thread("t-ratelimit")),
            Triple("plan", Tab.Threads, thread("t-settings")),
            Triple("steps", Tab.Threads, thread("t-inbox")),
            Triple("subagent", Tab.Threads, thread("t-profile")),
            Triple("markdown", Tab.Threads, thread("t-markdown")),
            Triple("math", Tab.Threads, thread("t-math")),
            Triple("viz", Tab.Threads, thread("t-viz")),
            Triple("turn-files", Tab.Threads, thread("t-tailscale")),
            Triple("turn-diff", Tab.Threads, thread("t-tailscale")),
            Triple("tool-output", Tab.Threads, thread("t-tailscale")),
            Triple("changes", Tab.Threads, thread("t-wrap")),
            Triple("paused", Tab.Threads, thread("t-limit")),
            Triple("interrupted", Tab.Threads, thread("t-worktree")),
            Triple("failed-resume", Tab.Threads, thread("t-worktree")),
            Triple("signed-out", Tab.Threads, thread("t-worktree")),
            Triple("linked", Tab.Threads, thread("t-split")),
            Triple("started-by", Tab.Threads, thread("t-split-docs")),
            Triple("failed", Tab.Threads, thread("t-vite")),
            // The rows around messages: confirming an undo, a queued message's menu, what runs in the background.
            Triple("turn-confirm", Tab.Threads, thread("t-vite")),
            Triple("queued-menu", Tab.Threads, thread("t-inbox")),
            Triple("background", Tab.Threads, thread("t-background")),
            Triple("background-output", Tab.Threads, thread("t-background")),
            // A turn that restated what it was asked, and a turn's row at large type.
            Triple("restate", Tab.Threads, thread("t-parity")),
            Triple("failed-large", Tab.Threads, thread("t-vite")),
            // The live cards, each held in one state on the `t-card` thread ("card-" and the state).
            Triple("card-pr-creating", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-pr-checking", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-pr-conflicted", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-pr-ready", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-pr-merged", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-run-running", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-run-failed", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-release-building", Tab.Threads, thread(DemoCards.THREAD)),
            Triple("card-release-published", Tab.Threads, thread(DemoCards.THREAD)),
            bots("bots-list"), bots("bots-larger"),
            bots("bots-only"), bots("bots-empty"), bots("bots-many"), bots("bots-old"), bots("bots-large"), bots("bots-key-page", place(Places.BOT_CHAT, DemoHost.ID, "bot-manus", "page")),
            bots("bots-long-page", place(Places.BOT_CHAT, DemoHost.ID, "bot-numbers", "page")),
            bots("bots-chat", place(Places.BOT_CHAT, DemoHost.ID, "bot-fern")),
            bots("bots-page", place(Places.BOT_CHAT, DemoHost.ID, "bot-fern", "page")),
            bots("bots-outside", place(Places.BOT_CHAT, DemoHost.ID, "bot-tg")),
            bots("bots-hazel", place(Places.BOT_CHAT, DemoHost.ID, "bot-hazel")),
            bots("bots-first", place(Places.BOT_CHAT, DemoHost.ID, "bot-lead")),
            bots("bots-new", place(Places.BOT_NEW, DemoHost.ID)),
            bots("bots-form", place(Places.BOT_NEW, DemoHost.ID, "flaky")), bots("bots-form-end", place(Places.BOT_NEW, DemoHost.ID, "flaky")),
            bots("bots-edit", place(Places.BOT_CHAT, DemoHost.ID, "bot-fern", "page")), bots("bots-edit-end", place(Places.BOT_CHAT, DemoHost.ID, "bot-fern", "page")),
            bots("bots-list-end"),
            bots("bots-detail", bot("bot-lead")),
            bots("bots-detail-paused", bot("bot-moss")),
            bots("bots-detail-key", bot("bot-manus")),
            bots("bots-detail-answer", bot("bot-routine")),
            bots("bots-remove", bot("bot-lead")),
            bots("bots-muse", place(Places.MUSE, DemoHost.ID)),
            bots("bots-muse-end", place(Places.MUSE, DemoHost.ID)),
            bots("bots-add", addBot),
            bots("bots-hire", addBot, place(Places.HIRE_BOT, DemoHost.ID)),
            bots("bots-hire-end", addBot, place(Places.HIRE_BOT, DemoHost.ID)),
            bots("bots-connect", addBot, place(Places.CONNECT_BOT, DemoHost.ID, "telegram")),
            bots("bots-connect-code", addBot, place(Places.CONNECT_BOT, DemoHost.ID, "mausbot")),
            Triple("study-start", Tab.Basecamp, listOf(place(Places.STUDY))),
            Triple("study-start-end", Tab.Basecamp, listOf(place(Places.STUDY))),
            Triple("study-new", Tab.Basecamp, listOf(place(Places.STUDY), Screen.NewStudy("learn", DemoHost.ID))),
            Triple("study-session", Tab.Basecamp, listOf(place(Places.STUDY)) + thread("t-study-ratios")),
            connections("connections-list"),
            connections("connections-list-end"),
            connections("connections-server", place(Places.CONNECTION, DemoHost.ID, "github")),
            connections("connections-code", place(Places.CONNECTION, DemoHost.ID, "microsoft-365")),
            connections("connections-key", place(Places.CONNECTION, DemoHost.ID, "brave-search")),
            connections("connections-account", place(Places.ACCOUNT, DemoHost.ID, "gmail")),
            connections("connections-account-end", place(Places.ACCOUNT, DemoHost.ID, "gmail")),
            connections("connections-catalog", place(Places.CATALOG, DemoHost.ID)),
            connections("connections-entry", place(Places.CATALOG, DemoHost.ID), place(Places.CATALOG_ENTRY, DemoHost.ID, "supabase")),
            connections("connections-client", place(Places.CATALOG, DemoHost.ID), place(Places.CATALOG_ENTRY, DemoHost.ID, "google-workspace")),
            appearance("appearance-top"), appearance("appearance-2"), appearance("appearance-3"), appearance("appearance-end"),
            appearance("appearance-own"),
            computer("computer-top"), computer("computer-2"), computer("computer-end"),
            computer("computer-hand-holding", place(Places.HAND_HOLDING, DemoHost.ID)),
            computer("computer-rules", place(Places.RULES, DemoHost.ID)),
            computer("computer-rules-end", place(Places.RULES, DemoHost.ID)),
            Triple("feedback-form", Tab.Settings, listOf(place(Places.FEEDBACK))),
            Triple("feedback-report", Tab.Settings, listOf(place(Places.FEEDBACK))),
            phone("phone-models"), phone("phone-models-end"),
            phone("phone-providers", place(Places.PROVIDERS)),
            phone("phone-provider", place(Places.PROVIDERS), place(Places.PROVIDER, "anthropic")),
            phone("phone-server", place(Places.SERVER)),
            phone("phone-subscriptions", place(Places.SUBSCRIPTIONS)),
            phone("phone-subscriptions-end", place(Places.SUBSCRIPTIONS)),
            phone("phone-kilo", place(Places.PROVIDER, "kilo")),
            phone("phone-nanogpt", place(Places.PROVIDER, "nanogpt")),
            phone("phone-huggingface", place(Places.PROVIDER, "huggingface")),
            phone("phone-accounts", place(Places.PROVIDER, "minimax")),
            phone("phone-chatgpt", place(Places.CHATGPT)),
            Triple("sharing", Tab.Threads, thread("t-wrap")),
            Triple("sharing-phone", Tab.Threads, emptyList()),
        ) + drawn.map { (name, _) ->
            Triple(name, if (name.endsWith("-page")) Tab.Settings else Tab.Threads, when { name.endsWith("-page") -> listOf(place(Places.APPEARANCE)); name.endsWith("-thread") -> thread("t-flaky"); else -> emptyList() })
        }

        private fun note(name: String, id: String = "n-release") = Triple(name, Tab.Notes, listOf(place(Places.NOTE, DemoHost.ID, id)))
        private fun connections(name: String, vararg pages: Screen.Place) =
            Triple(name, Tab.Settings, listOf(place(Places.CONNECTIONS)) + pages)
        private fun computer(name: String, vararg pages: Screen.Place) =
            Triple(name, Tab.Settings, listOf(place(Places.COMPUTER, DemoHost.ID)) + pages)
        private fun phone(name: String, vararg pages: Screen.Place) =
            Triple(name, Tab.Settings, listOf(place(Places.PHONE_MODELS)) + pages)
        private fun settingsTab(name: String, vararg pages: Screen) = Triple(name, Tab.Settings, pages.toList())
        private fun appearance(name: String) = Triple(name, Tab.Settings, listOf(place(Places.APPEARANCE)))
        private val addBot get() = place(Places.ADD_BOT, DemoHost.ID)
        private fun bot(id: String) = place(Places.BOT, DemoHost.ID, id)
        private fun bots(name: String, vararg pages: Screen.Place) =
            Triple(name, Tab.Basecamp, listOf(place(Places.BOTS)) + pages)

        /** What's done on a screen once it's up, before its picture: by name, for those that need it. */
        private val acts: Map<String, ComposeContentTestRule.() -> Unit> = mapOf(
            // As the iPhone's picture has it: opened before the demo's projects came, in "No project".
            "newthread" to { onNodeWithTag("pick-project").performClick(); waitForIdle(); onNodeWithText("No project").performClick() },
            "newthread-model" to { onNodeWithTag("pick-agent").performScrollTo().performClick(); waitForIdle(); onNodeWithTag("model-sheet").assertIsDisplayed() },
            "newthread-access" to { onNodeWithTag("pick-access").performScrollTo().performClick() },
            "newthread-project-menu" to { onNodeWithTag("pick-project").performClick() },
            "newthread-clone" to {
                onNodeWithTag("pick-project").performClick()
                waitForIdle()
                onNodeWithTag("clone-project").performScrollTo().performClick()
                waitForIdle()
                onNodeWithTag("clone-repository").performTextInput("octo/trail")
            },
            "newthread-study-menu" to { onNodeWithTag("pick-study").performClick() },
            "search-hits" to { onNodeWithTag("search-field").performTextInput("rate") },
            "search-scrolled" to { onNodeWithTag("search-field").performTextInput("rate")
                // The computer's finds come after the typing pauses, and make the list long enough to scroll.
                waitUntil(5_000) { mainClock.advanceTimeBy(100); onAllNodesWithText("sitivity", substring = true).fetchSemanticsNodes().isNotEmpty() }
                onNodeWithTag("search-list").performTouchInput { swipeUp() } },
            "search-sub-agent" to { onNodeWithTag("search-field").performTextInput("scroll") },
            "search-none" to { onNodeWithTag("search-field").performTextInput("zzqqx") },
            "notes-menu" to { onNodeWithTag("note-n-ideas").performTouchInput { longClick() } },
            "notes-none" to { onNodeWithTag("note-search").performTextInput("zzqqx") },
            "note-edit" to { onNodeWithTag("note-edit").performClick() },
            "note-colours" to { onNodeWithTag("note-edit").performClick(); waitForIdle(); onNodeWithTag("tool-Colour and highlight").performScrollTo().performClick() },
            "note-menu" to { onNodeWithTag("note-more").performClick() },
            "note-delete" to { onNodeWithTag("note-more").performClick(); waitForIdle(); onNodeWithTag("delete-note").performClick() },
            "note-new" to { onNodeWithTag("new-note").performClick() },
            "note-conflict" to {
                onNodeWithTag("note-edit").performClick()
                waitForIdle()
                onNodeWithTag("note-body").performTextInput(" Mine.")
                repeat(20) { Thread.sleep(50); mainClock.advanceTimeBy(250) }
                onNodeWithTag("note-conflict").assertExists()
            },
            "basecamp-end" to { foot() },
            // The hour read: 9 to 10 in the morning.
            "basecamp-bar" to { onNodeWithTag("turns-chart").performScrollTo().performTouchInput { click(Offset(width * 9.5f / 24, height * 0.4f)) } },
            "basecamp-week" to { range("week") },
            "basecamp-week-end" to { range("week"); foot() },
            "basecamp-all" to { range("all") },
            "basecamp-all-end" to { range("all"); foot() },
            "usage-end" to { onNodeWithTag("usage-list").performTouchInput { swipeUp() } },
            "usage-confirm" to { onNodeWithTag("use-reset").performScrollTo().performClick() },
            "usage-sheet" to { onNodeWithTag("usage").performClick() },
            "turn-diff" to { onNodeWithTag("changed-crates/trek-remote/src/pairing.rs").performClick() },
            "tool-output" to { onNodeWithTag("toggle-steps").performClick() },
            "bots-list-end" to { repeat(3) { onNodeWithTag("bot-list").performTouchInput { swipeUp() } } },
            "settings-2" to { onNodeWithTag("form-list").performScrollToKey("integrations-top") },
            "settings-3" to { onNodeWithTag("form-list").performScrollToKey("approvals-top") },
            "settings-end" to { end() },
            "machine-end" to { end() },
            "machine-ntfy" to { onNodeWithTag("form-list").performScrollToKey("push-top") },
            "appearance-2" to { onNodeWithTag("form-list").performScrollToKey("icon-top") },
            "appearance-3" to { onNodeWithTag("form-list").performScrollToKey("art-classic-top") },
            "appearance-end" to { onNodeWithTag("form-list").performScrollToKey("motion-top") },
            "appearance-own" to { onNodeWithTag("form-list").performScrollToKey("own-top") },
            "study-start-end" to { end() },
            "phone-models-end" to { end() },
            "phone-subscriptions-end" to { end() },
            "computer-2" to { onNodeWithTag("form-list").performScrollToKey("interruptions-top") },
            "computer-end" to { end() },
            "computer-rules-end" to { end() },
            "feedback-report" to { onNodeWithTag("feedback-summary").performClick(); end() },
            "connections-list-end" to { end() },
            "connections-account-end" to { end() },
            "connections-code" to {
                onNodeWithTag("sign-in").performClick()
                waitUntil(5_000) { onAllNodesWithTag("sign-in-code").fetchSemanticsNodes().isNotEmpty() }
            },
            "bots-remove" to { onNodeWithTag("remove-bot").performClick() },
            "bots-form-end" to { onAllNodes(isRoot()).onLast().performTouchInput { swipeUp() } },
            "bots-edit" to { onNodeWithTag("edit-bot").performClick() },
            "bots-edit-end" to { onNodeWithTag("edit-bot").performClick(); waitForIdle(); onAllNodes(isRoot()).onLast().performTouchInput { swipeUp() } },
            "bots-muse-end" to { end() },
            "bots-hire" to { onNodeWithTag("role-lead").performClick() },
            "bots-hire-end" to { onNodeWithTag("role-lead").performClick(); end() },
            "bots-connect-code" to {
                onNodeWithTag("check").performClick()
                // The computer answers with the code in its own time.
                waitUntil(5_000) { onAllNodesWithTag("allow-code").fetchSemanticsNodes().isNotEmpty() }
            },
            "turn-confirm" to {
                onAllNodesWithTag("turn-menu").onLast().performClick()
                onNodeWithText("Undo this turn").performClick()
            },
            "queued-menu" to { onAllNodesWithTag("queued-menu")[0].performClick() },
            "background-output" to { onNodeWithTag("background-task").performClick() },
        )

        /** What happens on the computer while a screen is up, before what's done on it. */
        private val meanwhile: Map<String, suspend (AppModel) -> Unit> = mapOf(
            "notes-empty" to { m -> m.notes.held.value[DemoHost.ID]?.list.orEmpty().forEach { m.notes.delete(DemoHost.ID, it.id) } },
            "note-conflict" to { m -> m.ask(DemoHost.ID, ClientMessage.SaveNote("n-release", "# 0.3.5 release\n\n- [x] Phone: usage and Basecamp\n- [x] Changelog\n- [ ] Tag and publish", null)) },
        )

        /** What Settings › Appearance has, for the screens that show it. */
        private val settings: Map<String, Map<String, String>> = mapOf(
            "bots-larger" to mapOf(AppearanceKey.TEXT_SIZE to "xxLarge"),
            "appearance-own" to mapOf(AppearanceKey.BACKGROUND to "builtin:dawn", AppearanceKey.TEXT_SIZE to "xLarge"),
        ) + drawn

        /** Basecamp over another range, once the computer has answered. */
        private fun ComposeContentTestRule.range(wire: String) {
            onNodeWithTag("range-$wire").performClick()
            repeat(6) { Thread.sleep(100); mainClock.advanceTimeBy(250) }
            waitUntil(10_000) { onAllNodesWithText("Reading the trail", substring = true).fetchSemanticsNodes().isEmpty() }
        }

        private fun ComposeContentTestRule.foot() {
            waitForIdle()
            repeat(4) { onNodeWithTag("basecamp").performTouchInput { swipeUp() } }
        }

        private fun ComposeContentTestRule.end() {
            waitForIdle()
            repeat(4) { onNodeWithTag("form-list").performTouchInput { swipeUp() } }
        }
    }

    // Basecamp's ranges are answered while the page is being drawn. By default what a page collects
    // comes to it on whatever thread answered, and a page being drawn just then can miss it: it
    // stayed on "Reading the trail…" with the answer there. On this clock it comes on the test's own
    // thread, as on the main thread in the app. Not for the others: `performScrollTo` never ends on it.
    private val clock = if (name.startsWith("basecamp-week") || name.startsWith("basecamp-all")) StandardTestDispatcher() else null
    @OptIn(ExperimentalTestApi::class)
    @get:Rule val compose = if (clock != null) createComposeRule(clock) else createComposeRule()

    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @After fun stop() { scope.cancel(); dev.trek.mobile.demo.DemoSwitches.bots = null; dev.trek.mobile.demo.DemoSwitches.cut = null; dev.trek.mobile.demo.DemoSwitches.signedOut = false }

    /** The services themselves are never asked: this answers for them, the second account at its limit. */
    private val services = OkHttpClient.Builder().addInterceptor { chain ->
        val r = chain.request()
        val out = "#b" in r.header("Authorization").orEmpty()
        val resets = System.currentTimeMillis() + 130 * 60_000
        val body = if (r.url.encodedPath.endsWith("/models")) """{"data":[{"id":"MiniMax-M4"}]}"""
        else """{"base_resp":{"status_code":0},"model_remains":[{"current_interval_status":${if (out) 2 else 1},"current_interval_used_percent":${if (out) 100 else 38},"end_time":$resets,"current_weekly_status":1,"current_weekly_used_percent":61,"weekly_end_time":${resets + 3 * 86_400_000}}]}"""
        Response.Builder().request(r).protocol(Protocol.HTTP_1_1).code(200).message("OK").body(body.toResponseBody()).build()
    }.build()

    private fun demo(): AppModel {
        val dir = Files.createTempDirectory("trek").toFile()
        val http = OkHttpClient()
        val phone = if (!name.startsWith("phone-")) null
        else PhoneModels(MapPrefs(), SealedBox(File(dir, "phone.bin"), Plain), services, scope, PhoneStore(File(dir, "PhoneThreads"))).also {
            if (name != "phone-accounts") return@also
            for ((account, label) in listOf("minimax" to "Default", "minimax#b" to "Work")) {
                it.keys.save("made-$account-${UUID.randomUUID()}", account)
                it.book.rename(account, label)
            }
        }
        return AppModel(PairingStore(File(dir, "p.bin"), Plain), http, scope, "shots", { "Phone" }, phone = phone)
            .also { it.startDemo(if (name.endsWith("-no-threads")) DemoStage.EMPTY else DemoStage.BUSY, second = name.endsWith("-two-machines")) }
    }

    /** Who a sheet asks about, for the pictures of it: the demo itself is never asked. */
    private val asked = mapOf(
        "sharing" to (SharingRecipient.of("claude-code", "Claude Code") to DemoHost.NAME),
        "sharing-phone" to (SharingRecipient.onPhone("direct:anthropic", "Anthropic API", null) to ThisDevice.NAME),
    )

    @Test fun screen() {
        val (_, tab, start) = screens.first { it.first == name }
        DemoCards.held = name.removePrefix("card-").takeIf { name.startsWith("card-") }
        dev.trek.mobile.demo.DemoSwitches.bots = name.removePrefix("bots-").takeIf { name.startsWith("bots-") }
        dev.trek.mobile.demo.DemoSwitches.cut = when (name) {
            "interrupted" -> "waiting"
            "failed-resume" -> "failed"
            else -> null
        }
        dev.trek.mobile.demo.DemoSwitches.signedOut = name == "signed-out"
        val model = demo()
        // `TREK_SHOTS_LOOK=alpenglow`: every screen in that look, with its art.
        System.getenv("TREK_SHOTS_LOOK")?.let { look -> settings["appearance-look-$look-thread"]?.forEach { (key, value) -> model.looks.set(key, value) } }
        settings[name]?.forEach { (key, value) -> model.looks.set(key, value) }
        // Dark as the phone is set dark: the logos and backdrops have night versions too.
        if (mode == "dark") RuntimeEnvironment.setQualifiers("+night")
        if (name.endsWith("-large")) RuntimeEnvironment.setFontScale(1.5f)
        compose.setContent { TrekTheme(model.looks) { TrekRoot(model, startTab = tab, start = start) } }
        // The demo answers after a moment, as a computer would; then the screen asks for its own.
        compose.waitUntil(10_000) { model.ui.value.run { hosts.all { h -> h.connected && (name.endsWith("-no-threads") || threads.any { it.hostId == h.hostId }) } } }
        settle(8)
        meanwhile[name]?.let { runBlocking { it(model) }; settle(2) }
        asked[name]?.let { (who, machine) -> model.sharing.ask(who, machine) {}; settle(4) }
        acts[name]?.let { act -> compose.act(); settle(4) }
        // The whole screen, so a dialog over the app is in it too.
        captureScreenRoboImage("build/outputs/roborazzi/$name-$mode.png")
    }

    private fun settle(times: Int) {
        repeat(times) {
            Thread.sleep(150)
            compose.mainClock.advanceTimeBy(250)
        }
        compose.waitForIdle()
    }
}
