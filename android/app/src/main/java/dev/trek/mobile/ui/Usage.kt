package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.SheetState
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.PullToRefreshDefaults
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.Clock
import dev.trek.mobile.model.HeldUsage
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.waitingWords
import dev.trek.mobile.proto.AccountUsage
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.Limit
import dev.trek.mobile.proto.Provider
import dev.trek.mobile.proto.ResetCredit
import dev.trek.mobile.ui.form.Confirm
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.sectionName
import dev.trek.mobile.ui.integrations.GlassWord
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import java.time.Instant
import java.time.ZoneId
import kotlin.math.max
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/** From this text size what sits side by side goes one under the other. */
private const val LARGE_TEXT = 1.6f

/** The bars' Usage button: a gauge whose needle and tint follow the limit closest to running out. */
@Composable
fun UsageButton(model: AppModel, onGlass: Boolean = false, onClick: () -> Unit) {
    val c = Trek.colors
    val ui by model.ui.collectAsStateWithLifecycle()
    val host = ui.computer ?: return
    val held by model.usages.held.collectAsStateWithLifecycle()
    // Read quietly when it comes up, and again once the computer is back.
    LaunchedEffect(host.hostId, host.connected) { if (host.connected) model.usages.load(host.hostId, quiet = true) }
    val peak = held[host.hostId]?.peak
    val used = peak ?: 0.0
    GlassCircle(
        if (peak != null) "Usage, ${left(peak)} percent left on the tightest limit" else "Usage",
        onClick, Modifier.testTag("usage"), onGlass = onGlass,
    ) { Symbol(TrekSymbol.usage, BarSymbol, if (used >= 95) c.failed else if (used >= 80) c.caution else c.text) }
}

/** What's left of a limit [percent] used, in whole percent. */
internal fun left(percent: Double): Int = max(0.0, 100 - percent).roundToInt()

/** Usage as a page of its own (from Basecamp, or a computer's own page): [hostId]'s, else the picked computer's. */
@Composable
fun UsagePage(model: AppModel, nav: Nav, hostId: String?) = UsageBody(model, hostId, sheet = false, onClose = nav::pop)

/** Usage over the list or a thread ([hostId]: that thread's computer): half the screen, or dragged up to all of it. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun UsageSheet(model: AppModel, hostId: String? = null, onDismiss: () -> Unit) {
    val state = rememberModalBottomSheetState()
    val scope = rememberCoroutineScope()
    FullSheet(state, onDismiss, Trek.colors.window, Modifier.testTag("usage-sheet")) {
        UsageBody(model, hostId, sheet = true, inView = Modifier.inView(state)) { scope.launch { state.hide(); onDismiss() } }
    }
}

/** As tall as the part of a [FullSheet] that's in view, which grows as it's dragged up: what's centred in it is centred there. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Modifier.inView(state: SheetState): Modifier {
    val over = WindowInsets.statusBars.asPaddingValues().calculateTopPadding() + SheetGap
    return layout { measurable, room ->
        // Before the sheet has its place there's nothing to read.
        val top = runCatching { state.requireOffset() }.getOrNull()?.roundToInt() ?: over.roundToPx()
        val height = (room.maxHeight + over.roundToPx() - top).coerceIn(0, room.maxHeight)
        val placed = measurable.measure(room.copy(minHeight = height, maxHeight = height))
        layout(placed.width, placed.height) { placed.place(0, 0) }
    }
}

/**
 * Plan usage as the computer's Usage card shows it: the providers it shows (picked there, three at
 * most), each limit's window, how much of it is left and when it resets, and the resets Codex
 * granted, which can be spent here.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun UsageBody(model: AppModel, hostId: String?, sheet: Boolean, inView: Modifier = Modifier, onClose: () -> Unit) {
    val c = Trek.colors
    val ui by model.ui.collectAsStateWithLifecycle()
    val host = if (hostId != null) ui.hosts.firstOrNull { it.hostId == hostId } else ui.computer
    val all by model.usages.held.collectAsStateWithLifecycle()
    val now = host?.let { all[it.hostId] } ?: HeldUsage()
    val providers = now.reply?.providers.orEmpty()
    // Nothing is asked until the computer is there to answer, and again once it's back.
    LaunchedEffect(host?.hostId, host?.connected) { if (host?.connected == true) model.usages.load(host.hostId, quiet = now.reply == null) }
    val toasts = remember { ToastState() }
    CollectToasts(model.notices, toasts)
    val density = LocalDensity.current
    val scroll = rememberScrollState()
    val under by remember { derivedStateOf { scroll.value > 0 } }
    val small by remember { derivedStateOf { scroll.value > with(density) { 36.dp.toPx() } } }
    val top = if (sheet) 0.dp else WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val room = if (sheet) PaddingValues(top = top + BarHeight + 4.dp, bottom = bottom + 24.dp) else aboveBars(top + BarHeight + 4.dp, bottom + BottomFadeLift + BottomFadeHeight)
    var pulled by rememberPulled(now.loading)
    val pull = rememberPullToRefreshState()
    val asking = now.asking && providers.isNotEmpty()

    Box(Modifier.fillMaxSize().background(c.window)) {
        PullToRefreshBox(
            isRefreshing = pulled, onRefresh = { pulled = true; host?.let { model.usages.load(it.hostId) } }, state = pull,
            indicator = {
                PullToRefreshDefaults.Indicator(pull, pulled, Modifier.align(Alignment.TopCenter).padding(top = top), containerColor = c.raised, color = c.text)
            },
            modifier = Modifier.fillMaxSize(),
        ) {
            Column(
                Modifier.fillMaxSize().verticalScroll(scroll).padding(room).testTag("usage-list"),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                if (!sheet) Column {
                    LargeTitle("Usage")
                    if (asking) Text(
                        "Asking your agents…", style = TrekType.inter(11f, FontWeight.Medium).copy(letterSpacing = 0.25.sp), color = c.sectionName,
                        modifier = Modifier.padding(start = 20.dp).offset(y = (-6).dp),
                    )
                }
                Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    if (host != null) for (p in providers) key(host.hostId, p.agent.key) {
                        ProviderCard(p, if (Feature.USAGE_ACCOUNTS in host.features) p.accounts else emptyList(), if (Feature.USE_RESET in host.features) now.spending else null) { model.usages.use(host.hostId, it) }
                    }
                    val shown = providers.flatMap { p -> p.limits + if (host != null && Feature.USAGE_ACCOUNTS in host.features) p.accounts.flatMap { it.limits } else emptyList<Limit>() }
                    if (shown.any { it.pace(System.currentTimeMillis()) != null }) Text(
                        "The mark on a bar is an even pace: where you'd be if you used that limit steadily.",
                        style = TrekType.footnote, color = c.muted, modifier = Modifier.padding(horizontal = 6.dp).testTag("usage-pace"),
                    )
                    if (providers.isNotEmpty()) Text(
                        if (now.reply?.picked == true) "The providers you picked for the Usage card on your computer. Change them there."
                        else "The providers on your computer's Usage card, picked by Trek. Choose others there.",
                        style = TrekType.footnote, color = c.muted, modifier = Modifier.padding(horizontal = 6.dp),
                    )
                }
            }
        }
        if (providers.isEmpty()) Box(inView.fillMaxSize().padding(room).padding(horizontal = 32.dp), contentAlignment = Alignment.Center) {
            Nothing(host, now) { host?.let { model.usages.load(it.hostId) } }
        }
        TopGround(
            under = under, title = null, showTitle = false,
            leading = {
                if (sheet) GlassCircle(R.drawable.ic_xmark, "Done", onClose, Modifier.testTag("usage-done"))
                else GlassCircle(R.drawable.ic_chevron_left, "Back", onClose, Modifier.testTag("back"))
            },
            trailing = {
                if (hostId == null) MachinePicker(ui, model::pickMachine, computersOnly = true)
                if (now.asking) Box(Modifier.size(44.dp).glass(), contentAlignment = Alignment.Center) { Spinner() }
            },
            middle = {
                if (sheet || small) Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Text("Usage", style = TrekType.headline, color = c.label, maxLines = 1)
                    if (asking) Text("Asking your agents…", style = TrekType.caption, color = c.sectionName, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            },
        )
        Toasts(toasts)
    }
}

/** In place of the cards: that it's being asked, when it will show, why no answer came, or that there's nothing to show. */
@Composable
private fun Nothing(host: HostUi?, now: HeldUsage, retry: () -> Unit) {
    val c = Trek.colors
    when {
        now.reply != null && !now.asking -> Unavailable(
            TrekSymbol.usage, "No plan usage",
            if (now.reply.picked) "No providers picked. Choose some on your computer's Usage card." else "None of the agents on your computer reported a plan.",
        )
        now.reply == null && host != null && !host.connected -> Text(host.waitingWords, style = TrekType.body, color = c.muted, textAlign = TextAlign.Center)
        now.reply == null && !now.asking && now.failed != null -> Unavailable(R.drawable.ic_wifi_exclamationmark, "No answer", now.failed) {
            GlassWord("Try again", retry, Modifier.testTag("usage-retry"))
        }
        else -> Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Spinner()
            Text("Asking your agents…", style = TrekType.body, color = c.muted)
        }
    }
}

/** The iPhone's page with nothing on it: a large symbol, a title and why. */
@Composable
internal fun Unavailable(icon: Int, title: String, why: String?, action: (@Composable () -> Unit)? = null) {
    val c = Trek.colors
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Symbol(icon, 38f, c.sectionName, Modifier.padding(bottom = 21.dp))
        Text(title, style = EmptyTitle, color = c.label, textAlign = TextAlign.Center)
        if (!why.isNullOrEmpty()) Text(
            why, style = EmptyWords, color = c.sectionName, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 3.dp).widthIn(max = EmptyWidth),
        )
        if (action != null) Box(Modifier.padding(top = 30.dp)) { action() }
    }
}

/** Two things beside each other, the second at the end; one under the other with large text. */
@Composable
private fun BesideOrOver(gap: Dp, baseline: Boolean = false, end: (@Composable () -> Unit)?, start: @Composable () -> Unit) {
    if (TrekType.scale >= LARGE_TEXT) Column(verticalArrangement = Arrangement.spacedBy(gap)) {
        start()
        end?.invoke()
    } else Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(gap)) {
        Box(Modifier.weight(1f).then(if (baseline) Modifier.alignByBaseline() else Modifier)) { start() }
        if (end != null) Box(if (baseline) Modifier.alignByBaseline() else Modifier) { end() }
    }
}

/**
 * One agent's plan: its logo and name, the plan, then each limit as a bar, and its resets; its other
 * [accounts] under it. [spending]: null where resets can't be used.
 */
@Composable
internal fun ProviderCard(p: Provider, accounts: List<AccountUsage>, spending: Set<String>?, onUse: (ResetCredit) -> Unit) {
    val c = Trek.colors
    val figures = TrekType.tabular
    Panel(18.dp, Modifier.testTag("usage-${p.agent.key}"), gap = 14.dp) {
        val worst = p.tightest?.percent
        BesideOrOver(10.dp, end = worst?.let {
            {
                Text(
                    "${left(worst)}% left", style = TrekType.inter(20f, FontWeight.SemiBold).copy(fontFeatureSettings = figures), maxLines = 1,
                    color = if (worst >= 90) c.failed else if (worst >= 70) c.caution else c.text,
                    modifier = Modifier.semantics { contentDescription = "${left(worst)} percent left on the tightest limit" },
                )
            }
        }) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                AgentLogo(p.agent.logo ?: p.agent.key, 26.dp)
                Column(verticalArrangement = Arrangement.spacedBy(1.dp)) {
                    Text(p.agent.name, style = TrekType.headline, color = c.label)
                    p.plan?.let { Text(it, style = TrekType.subheadline, color = c.muted) }
                }
            }
        }
        // With other accounts under it, whose limits these are.
        if (accounts.isNotEmpty()) p.account?.let { AccountHeading(it, null) }
        PlanSays(p.error, p.note, p.saysNoLimits, p.limits, p.today, p.as_of)
        if (spending != null && p.resets.isNotEmpty()) ResetCredits(p.resets, spending, onUse)
        for (a in accounts) {
            HorizontalDivider(thickness = 0.75.dp, color = c.border)
            AccountHeading(a.label, a.plan)
            PlanSays(a.error, a.note, a.saysNoLimits, a.limits, if (a.read) null else "Not read yet.", a.as_of)
        }
    }
}

/** An account's name in its agent's card, and its plan. */
@Composable
private fun AccountHeading(name: String, plan: String?) {
    val c = Trek.colors
    Row(Modifier.semantics(mergeDescendants = true) { heading() }, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(name, style = TrekType.inter(15f, FontWeight.SemiBold), color = c.label, modifier = Modifier.weight(1f, fill = false).alignByBaseline())
        if (plan != null) Text(plan, style = TrekType.subheadline, color = c.muted, modifier = Modifier.weight(1f, fill = false).alignByBaseline())
    }
}

/** What a plan says of itself: why it couldn't, its limits, and when that was read. */
@Composable
private fun PlanSays(error: String?, note: String?, noLimits: Boolean, limits: List<Limit>, today: String?, asOf: Long?) {
    val c = Trek.colors
    error?.let {
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Symbol(TrekSymbol.warning, 13f, c.caution, Modifier.padding(top = 1.dp))
            Text(it, style = TrekType.footnote, color = c.caution)
        }
    }
    note?.let { Text(it, style = TrekType.subheadline, color = c.muted) }
    if (noLimits) Text("No usage limits on this plan.", style = TrekType.subheadline, color = c.muted)
    for (l in limits) LimitRow(l)
    if (limits.isEmpty()) today?.let { Text(it, style = TrekType.subheadline, color = c.muted) }
    ageLine(asOf, limits)?.let { Text(it, style = TrekType.caption, color = c.muted) }
}

/** When numbers were read, in words. */
private fun asOfWords(at: Long): String {
    val ago = Clock.short(at)
    return if (ago == "now") "As of just now" else "As of $ago ago"
}

/** The line under a plan. None where only some of its limits are older: those say so themselves. */
internal fun ageLine(asOf: Long?, limits: List<Limit>): String? = if (limits.any { it.as_of != null }) null else asOf?.let(::asOfWords)

/** "Resets in 2h 10m · As of 3h ago", what there is of it. */
internal fun underLimit(l: Limit): String? =
    listOfNotNull(l.resets_at?.let { "Resets ${untilReset(it)}" }, l.as_of?.let(::asOfWords)).joinToString(" · ").ifEmpty { null }

/** "5-hour limit", its window, "58% left", the bar, "Resets in 2h 10m". */
@Composable
private fun LimitRow(l: Limit) {
    val c = Trek.colors
    val pace = l.pace(System.currentTimeMillis())
    Column(
        Modifier.semantics(mergeDescendants = true) { if (pace != null) stateDescription = "At an even pace, ${(100 - pace * 100).roundToInt()} percent would be left" },
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        BesideOrOver(8.dp, baseline = true, end = {
            Text("${l.left}% left", style = TrekType.subheadline.copy(fontFeatureSettings = TrekType.tabular), color = c.muted, maxLines = 1)
        }) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(l.label, style = TrekType.inter(15f, FontWeight.Medium), color = c.label, modifier = Modifier.weight(1f, fill = false).alignByBaseline())
                l.window?.let {
                    Text(
                        it, style = TrekType.inter(11f, FontWeight.SemiBold), color = c.muted, maxLines = 1,
                        modifier = Modifier.alignByBaseline().clip(CircleShape).background(c.text.copy(alpha = 0.07f)).padding(horizontal = 5.dp, vertical = 1.dp),
                    )
                }
            }
        }
        UsageBar(l.percent, height = 6.dp, pace = pace)
        underLimit(l)?.let { Text(it, style = TrekType.caption, color = c.muted) }
    }
}

/** "Usage limit resets · 2 available": Codex's granted resets, each with when it lapses, and "Use reset" behind a question. */
@Composable
private fun ResetCredits(resets: List<ResetCredit>, spending: Set<String>, onUse: (ResetCredit) -> Unit) {
    val c = Trek.colors
    // By its id: the question is still there after a turn of the phone, and gone once the credit is.
    var confirming by rememberSaveable { mutableStateOf<String?>(null) }
    Column(
        Modifier.fillMaxWidth().border(0.75.dp, c.border, RoundedCornerShape(14.dp)).padding(12.dp).testTag("resets"),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        val heading = TrekType.inter(15f, FontWeight.Medium)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Usage limit resets", style = heading, color = c.label, modifier = Modifier.weight(1f))
            Text("${resets.size} available", style = heading, color = c.done)
        }
        for (r in resets) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(r.title, style = TrekType.subheadline, color = c.label, maxLines = 2, overflow = TextOverflow.Ellipsis)
                r.expires_at?.let { Text("Expires ${untilReset(it)}", style = TrekType.caption, color = c.muted) }
            }
            val busy = r.id in spending
            val source = remember { MutableInteractionSource() }
            Box(
                Modifier.heightIn(min = 30.dp).widthIn(min = 60.dp).pressable(source).clip(CircleShape).background(c.text.copy(alpha = 0.07f))
                    .clickable(source, null, enabled = !busy, role = Role.Button) { confirming = r.id }
                    .padding(horizontal = 12.dp, vertical = 4.dp).testTag("use-reset"),
                contentAlignment = Alignment.Center,
            ) { if (busy) Spinner(16.dp) else Text("Use reset", style = TrekType.body, color = c.text, maxLines = 1) }
        }
    }
    resets.firstOrNull { it.id == confirming }?.let { r ->
        Confirm(
            "Use “${r.title}”?", "Your rate limits reset right away. The credit is spent and can't be returned.", "Use reset",
            onDismiss = { confirming = null },
        ) {
            confirming = null
            onUse(r)
        }
    }
}

/** When a limit resets, as the computer says it: "in 42m", "in 2h 10m", "Fri 9:41 AM (in 4d)". */
internal fun untilReset(at: Long, now: Long = System.currentTimeMillis(), zone: ZoneId = ZoneId.systemDefault()): String {
    val s = max(0.0, (at - now) / 1000.0).roundToInt()
    return when {
        s < 60 -> "in under a minute"
        s < 3600 -> "in ${s / 60}m"
        s < 86_400 -> "in ${s / 3600}h ${s % 3600 / 60}m"
        else -> "${Clock.weekday(Instant.ofEpochMilli(at).atZone(zone))} (in ${s / 86_400}d)"
    }
}
