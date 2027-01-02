package dev.trek.mobile.ui

import androidx.activity.compose.BackHandler
import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.SeekableTransitionState
import androidx.compose.animation.core.rememberTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.runtime.CompositionLocalProvider
import dev.trek.mobile.model.AgentIcons
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.distinctUntilChanged
import androidx.compose.runtime.LaunchedEffect
import dev.trek.mobile.phone.PhoneHost
import dev.trek.mobile.ui.theme.Trek
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.withContext
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.StudyKind
import dev.trek.mobile.model.ThreadGroups
import dev.trek.mobile.model.ThreadSections

/**
 * The app's screens: a stack over the five tabs, as on the iPhone. A screen that isn't one of
 * these is a [Place], named in Places.kt, so a new screen needs no change here.
 */
sealed interface Screen {
    data object Home : Screen
    data object Scan : Screen
    /** The new-thread screen, starting a study session of a kind (`StudyKind.key`) on a computer. */
    data class NewStudy(val kind: String, val hostId: String) : Screen
    /** The scanner for a computer that's paired already, by its name. */
    data class ScanAgain(val name: String) : Screen
    data object EnterCode : Screen
    data object NewThread : Screen
    /** The same, on one of a computer's agents (a plan picked in Settings). */
    data class NewThreadOn(val hostId: String, val agent: String) : Screen
    /** The same, in one of a computer's projects (its + in the list). */
    data class NewThreadInProject(val hostId: String, val project: String) : Screen
    data class Thread(val key: String, val plain: Boolean = false) : Screen
    /** A screen pushed by name ([Places]), with an optional argument (an id). */
    data class Place(val route: String, val arg: String? = null) : Screen
}

/** What a screen can do to move around. Every screen gets one; none needs Root for it. */
interface Nav {
    fun push(screen: Screen)
    fun pop()
    fun openThread(key: String) = push(Screen.Thread(key))
    fun newThread() = push(Screen.NewThread)
    fun place(route: String, arg: String? = null) = push(Screen.Place(route, arg))
    /**
     * Closes `page`, wherever it is by now, and the page it was opened from too when that's a
     * `through`: what it was for is done. Nothing when it has gone already.
     */
    fun close(page: Screen.Place, through: String? = null)
    /** Whether `page` is open still, though another tab or screen may be over it. */
    fun isOpen(page: Screen.Place): Boolean
    /** Switches tab and goes back to it (as from a result that belongs to another tab). */
    fun tab(to: Tab)
}

/** The app. [startTab] and [start] open it somewhere other than the list (the screen pictures). */
@Composable
fun TrekRoot(model: AppModel, startTab: Tab = Tab.Threads, start: List<Screen> = emptyList()) {
    val ui by model.ui.collectAsStateWithLifecycle()
    var stack by rememberSaveable(stateSaver = ScreenStackSaver) { mutableStateOf(listOf<Screen>(Screen.Home) + start.drop(start.places().size)) }
    // Each screen and tab keeps its own state (folded sections, scroll) while another is up.
    val screenStates = rememberSaveableStateHolder()
    val tabStates = rememberSaveableStateHolder()
    // A screen that leaves the stack leaves its state too: opened again, it starts afresh.
    fun leave(gone: List<Screen>) = gone.filter { it !in stack }.forEach { screenStates.removeState(screenKey(it)) }
    fun go(next: List<Screen>) {
        val before = stack
        stack = next
        leave(before)
    }
    // A second tap on the way out mustn't open the same screen twice.
    fun pushScreen(s: Screen) { if (stack.last() != s) stack = stack + s }
    fun popScreen() { if (stack.size > 1) go(stack.dropLast(1)) }
    fun home() { go(listOf(Screen.Home)) }

    var tab by rememberSaveable { mutableStateOf(startTab) }
    // The tab Search was opened from: folded, the bar keeps it beside Search.
    var kept by rememberSaveable { mutableStateOf(if (startTab == Tab.Search) Tab.Threads else startTab) }
    // Each tab keeps the pages opened in it, under the tab bar, as the iPhone's do. A place opened
    // from a screen over the tabs (a thread) goes over them too.
    val pages = Tab.entries.associateWith {
        rememberSaveable(saver = TabPages.Saver, key = "pages-${it.name}") { TabPages(if (it == startTab) start.places() else emptyList()) }
    }
    val nav = remember {
        object : Nav {
            override fun push(screen: Screen) {
                if (screen is Screen.Place && stack.size == 1) pages.getValue(tab).push(screen) else pushScreen(screen)
            }
            override fun pop() { if (stack.size > 1) popScreen() else pages.getValue(tab).pop() }
            override fun isOpen(page: Screen.Place) = page in stack || pages.values.any { page in it.stack }
            override fun close(page: Screen.Place, through: String?) = model.closing(page, through)
            override fun tab(to: Tab) { home(); tab = to }
        }
    }

    // What a page started may end after the phone was turned, which made these pages anew: so the
    // app is asked, and whichever pages are up now close it.
    LaunchedEffect(Unit) {
        model.closed.collect { (page, through) ->
            val left = stack.closing(page, through)
            if (left.size < stack.size) go(left) else pages.values.forEach { it.close(page, through) }
        }
    }

    // Screens slide, and Android's predictive back drags the screen under into view while the
    // finger moves: let go past the line and the top one goes, or back out and it stays.
    // New thread is a sheet: the screen it was opened from stays, under it.
    val sheet = stack.last().takeIf { it.isSheet }
    val page = stack.last { !it.isSheet }
    val screens = remember { SeekableTransitionState(page) }
    LaunchedEffect(page) { screens.animateTo(page) }
    PredictiveBackHandler(enabled = stack.size > 1 && sheet == null) { events ->
        // `enabled` lands a frame late: a second Back right after a pop finds nothing under.
        val under = stack.dropLast(1).lastOrNull { !it.isSheet } ?: return@PredictiveBackHandler events.collect {}
        try {
            events.collect { screens.seekTo(it.progress, targetState = under) }
            popScreen()
        } catch (e: CancellationException) {
            // The gesture was backed out of: this coroutine is cancelled, so settle back unbound.
            withContext(NonCancellable) { screens.animateTo(stack.last { !it.isSheet }) }
            throw e
        }
    }
    // Back from Settings goes to Threads, then leaves the app, as Android's tabbed apps do.
    // No machine at all, not even this phone: the app opens on pairing. Else on the threads, as on
    // the iPhone, which say what to do first when there are none.
    val welcome = ui.loaded && ui.hosts.isEmpty() && ui.threads.isEmpty()
    BackHandler(enabled = stack.size == 1 && tab != Tab.Threads && !welcome && pages.getValue(tab).stack.isEmpty()) { tab = Tab.Threads }

    @Composable
    fun ScreenBody(screen: Screen) = when (screen) {
        is Screen.Thread -> dev.trek.mobile.ui.integrations.LinkedThread(model, nav, screen)
        is Screen.Place -> PlaceBody(model, screen, nav)
        Screen.Home -> if (welcome) {
            WelcomeScreen(onScan = { pushScreen(Screen.Scan) }, onType = { pushScreen(Screen.EnterCode) }, onDemo = { model.startDemo(); tab = Tab.Threads })
        } else {
            val listed = remember(ui.threads) { ThreadSections.listed(ui.threads) }
            val waiting = remember(listed) { ThreadGroups.waitingOnYou(listed) }
            val needsYou = waiting.size
            val working = remember(listed) { ThreadGroups.workingCount(listed) }
            val open = pages.getValue(tab).stack
            // A note draws its own fade, under its format bar; New thread stays out of its way too.
            val note = open.lastOrNull()?.route == Places.NOTE
            val bars = rememberBottomBars()
            // The pull requests have nothing of their own to start.
            bars.starts = ui.hosts.any { it.canStart } && open.lastOrNull()?.route != Places.PULL_REQUESTS
            bars.follows = !note
            // Another page starts at its top, with the bars open.
            LaunchedEffect(tab, open.size) { bars.open() }
            // A computer's dashboard: there with one paired (or the demo's).
            val tabs = Tab.entries.filter { it != Tab.Basecamp || ui.computers.isNotEmpty() || !ui.loaded }
            LaunchedEffect(tabs) { if (tab !in tabs) tab = Tab.Threads }
            if (tab != Tab.Search) kept = tab
            CompositionLocalProvider(LocalBottomBars provides bars) { Box(Modifier.fillMaxSize()) {
                // Under a key: without one the next tab's page takes over the last one's nodes, and
                // Compose 1.8 then leaves the last page's picture on the screen.
                key(tab) { Box(Modifier.fillMaxSize().foldsBars(bars)) { tabStates.SaveableStateProvider(tab.name) {
                    PlaceStack(model, pages.getValue(tab), nav, inFront = stack.size == 1) {
                        when (tab) {
                            Tab.Threads -> HomeScreen(
                                ui, model, onOpen = { pushScreen(Screen.Thread(it)) }, onNewThread = { pushScreen(Screen.NewThread) },
                                onPairAgain = { pushScreen(Screen.Scan) },
                                onDemo = { model.startDemo() },
                                onNewThreadIn = { pushScreen(Screen.NewThreadInProject(it.hostId, it.projectId)) },
                            )
                            Tab.Basecamp -> BasecampScreen(model, onOpen = { pushScreen(Screen.Thread(it)) }, onNewThread = { pushScreen(Screen.NewThread) }, nav = nav)
                            Tab.Notes -> NotesScreen(model, onOpen = { h, n -> nav.push(place(Places.NOTE, h, n)) })
                            Tab.Search -> SearchScreen(model, onOpen = { pushScreen(Screen.Thread(it)) })
                            Tab.Settings -> SettingsScreen(ui, model, onScan = { pushScreen(Screen.Scan) }, nav = nav)
                        }
                    }
                } } }
                // The tabs' own lists fade out under the bars, over art too, and so do Usage and Send
                // feedback; the other pages opened over a tab go on under them. Usage and a note stand
                // on the window's ground, the grouped pages on the lists'.
                val over = open.lastOrNull()?.route
                val grouped = if (over == null) tab == Tab.Settings else over !in setOf(Places.USAGE, Places.NOTE, Places.BOTS, Places.PULL_REQUESTS)
                val ground = if (grouped) Trek.colors.sidebar else Trek.colors.window
                if (over == null || over == Places.USAGE || over == Places.FEEDBACK || over == Places.BOTS || over == Places.PULL_REQUESTS) BottomFade(ground) { bars.room }
                if (over !in setOf(Places.BOT_CHAT, Places.BOT_NEW)) CompositionLocalProvider(LocalGlassGround provides ground) {
                    TabBar(bars, tabs, tab, kept.takeIf { it in tabs } ?: Tab.Threads, needsYou, onTab = { if (it == tab) pages.getValue(tab).clear() else tab = it })
                    // A note's format bar is there: New thread stays out of its way.
                    if (bars.starts && !note) NewThreadPill(bars, working, waiting, awayWords(ui.hosts), onClick = { pushScreen(Screen.NewThread) }, onOpen = { pushScreen(Screen.Thread(it)) })
                }
            } }
        }
        Screen.Scan -> ScanScreen(
            onLink = { model.offer(it); popScreen() },
            onBack = ::popScreen,
            onType = { popScreen(); pushScreen(Screen.EnterCode) },
        )
        is Screen.ScanAgain -> ScanScreen(
            onLink = { model.offer(it); popScreen() },
            onBack = ::popScreen,
            onType = { popScreen(); pushScreen(Screen.EnterCode) },
            title = "Pair ${screen.name} again",
        )
        Screen.EnterCode -> EnterCodeScreen(model, onBack = ::popScreen)
        // Drawn over the rest, below.
        is Screen.NewStudy, is Screen.NewThreadOn, is Screen.NewThreadInProject, Screen.NewThread -> Unit
    }

    val still = reduceMotion()
    val screenTransition = rememberTransition(screens, label = "screen")
    // Which agents have icons of their own: learned from the computers' agents and threads.
    val agentIcons by remember(model) { model.ui.map(AgentIcons::of).distinctUntilChanged() }.collectAsStateWithLifecycle(emptyMap())
    CompositionLocalProvider(LocalIcons provides model, LocalAgentIcons provides agentIcons) {
    Box(Modifier.fillMaxSize()) {
    screenTransition.AnimatedContent(
        transitionSpec = {
            // Deeper in the stack slides in from the right; a screen that left the stack slides back.
            val inward = if (initialState !in stack) -1 else stack.indexOf(targetState) - stack.indexOf(initialState)
            when {
                still || inward == 0 -> fadeIn(tween(160)) togetherWith fadeOut(tween(120))
                // A screen opens from the right over the one it came from, as on the iPhone.
                inward > 0 -> (slideInHorizontally(tween(320)) { it } + fadeIn(tween(200))) togetherWith
                    (slideOutHorizontally(tween(320)) { -it / 4 } + fadeOut(tween(320)))
                else -> (slideInHorizontally(tween(320)) { -it / 4 } + fadeIn(tween(320))) togetherWith
                    (slideOutHorizontally(tween(320)) { it } + fadeOut(tween(240)))
            }
        },
    ) { screen ->
        // While screens slide, only the one arriving takes touches: a tap meant for the one
        // leaving (a second tap on a row, an Allow under the finger) goes nowhere.
        val arriving = screen == screenTransition.targetState
        Box(Modifier.fillMaxSize().then(if (arriving) Modifier else Modifier.pointerInput(Unit) {
            awaitPointerEventScope { while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() } }
        })) {
            screenStates.SaveableStateProvider(screenKey(screen)) {
                CompositionLocalProvider(LocalCovered provides (sheet != null)) { ScreenBody(screen) }
            }
        }
    }
    // Over a new thread's sheet, the sheet draws them: one that's up goes along, and comes back.
    val toasts = remember { ToastState() }
    CollectShown(model.shown, toasts)
    if (sheet == null) Toasts(toasts, "shown")
    if (sheet != null) screenStates.SaveableStateProvider(screenKey(sheet)) {
        // Started: the thread takes the sheet's place, if that's still up (closed meanwhile, the
        // thread is just in the list).
        NewThreadSheet(
            model, toasts, onClosed = { if (stack.last() == sheet) popScreen() },
            onStarted = { if (stack.last() == sheet) go(stack.dropLast(1) + Screen.Thread(it)) },
            onSetUp = { pushScreen(place(Places.PHONE_MODELS)) },
            startStudy = (sheet as? Screen.NewStudy)?.let { StudyKind.of(it.kind) },
            startOn = (sheet as? Screen.NewStudy)?.hostId ?: (sheet as? Screen.NewThreadOn)?.hostId ?: (sheet as? Screen.NewThreadInProject)?.hostId,
            startAgent = (sheet as? Screen.NewThreadOn)?.agent,
            startProject = (sheet as? Screen.NewThreadInProject)?.project,
        )
    }
    }
    }
    SharingSheet(model)
    PairingDialogs(model, ui.pairing, onPaired = { home(); tab = Tab.Threads })
}

/** The places at the front of what the app opens on: pages of the tab, under its bar. */
private fun List<Screen>.places() = takeWhile { it is Screen.Place }.filterIsInstance<Screen.Place>()

/** New thread comes up from the bottom, over the screen it was opened from. */
private val Screen.isSheet get() = this is Screen.NewThread || this is Screen.NewStudy || this is Screen.NewThreadOn || this is Screen.NewThreadInProject

/** A screen's name for its saved state. */
private fun screenKey(s: Screen) = when (s) {
    is Screen.Thread -> (if (s.plain) "PlainThread:" else "Thread:") + s.key
    is Screen.ScanAgain -> "ScanAgain:" + s.name
    is Screen.NewThreadOn -> "NewThreadOn:" + s.hostId + "/" + s.agent
    is Screen.NewThreadInProject -> "NewThreadInProject:" + s.hostId + "/" + s.project
    is Screen.NewStudy -> "NewStudy:" + s.kind + "/" + s.hostId
    is Screen.Place -> "Place:" + s.route + (s.arg?.let { "/$it" } ?: "")
    else -> s.javaClass.simpleName
}

/** How deep a screen sits: the tabs at the bottom, everything else one step in. */
internal val ScreenStackSaver = androidx.compose.runtime.saveable.Saver<List<Screen>, List<String>>(
    save = { list -> list.map(::screenKey) },
    restore = { names ->
        names.mapNotNull {
            when (it) {
                "Home" -> Screen.Home
                "Scan" -> Screen.Scan
                "EnterCode" -> Screen.EnterCode
                "NewThread" -> Screen.NewThread
                else -> when {
                    it.startsWith("Thread:") -> Screen.Thread(it.removePrefix("Thread:"))
                    it.startsWith("PlainThread:") -> Screen.Thread(it.removePrefix("PlainThread:"))
                    it.startsWith("ScanAgain:") -> Screen.ScanAgain(it.removePrefix("ScanAgain:"))
                    it.startsWith("NewThreadOn:") -> it.removePrefix("NewThreadOn:").split('/', limit = 2).takeIf { p -> p.size == 2 }?.let { (h, a) -> Screen.NewThreadOn(h, a) }
                    it.startsWith("NewThreadInProject:") -> it.removePrefix("NewThreadInProject:").split('/', limit = 2).takeIf { p -> p.size == 2 }?.let { (h, p) -> Screen.NewThreadInProject(h, p) }
                    it.startsWith("NewStudy:") -> it.removePrefix("NewStudy:").split('/', limit = 2).takeIf { p -> p.size == 2 }?.let { (k, h) -> Screen.NewStudy(k, h) }
                    it.startsWith("Place:") -> it.removePrefix("Place:").split('/', limit = 2).let { p -> Screen.Place(p[0], p.getOrNull(1)) }
                    else -> null
                }
            }
        }.ifEmpty { listOf(Screen.Home) }
    },
)
