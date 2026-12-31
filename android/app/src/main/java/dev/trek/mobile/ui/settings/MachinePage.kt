package dev.trek.mobile.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.LinkState
import dev.trek.mobile.model.MachineKind
import dev.trek.mobile.model.ModelNaming
import dev.trek.mobile.model.ThreadGroups
import dev.trek.mobile.model.ThreadSections
import dev.trek.mobile.model.isDemo
import dev.trek.mobile.model.link
import dev.trek.mobile.model.offersWake
import dev.trek.mobile.model.waitingWords
import dev.trek.mobile.net.Address
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.Provider
import dev.trek.mobile.proto.SettingsChange
import dev.trek.mobile.ui.AgentLogo
import dev.trek.mobile.ui.HostMark
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.Places
import dev.trek.mobile.ui.Screen
import dev.trek.mobile.ui.SmallLine
import dev.trek.mobile.ui.StatusLine
import dev.trek.mobile.ui.defaultModel
import dev.trek.mobile.ui.fact
import dev.trek.mobile.ui.form.AfterTile
import dev.trek.mobile.ui.form.Confirm
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.FormScope
import dev.trek.mobile.ui.form.WithValue
import dev.trek.mobile.ui.form.action
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.link
import dev.trek.mobile.ui.form.rowGround
import dev.trek.mobile.ui.integrations.IntegrationKind
import dev.trek.mobile.ui.integrations.integrationRows
import dev.trek.mobile.ui.integrations.serves
import dev.trek.mobile.ui.place
import dev.trek.mobile.ui.sym
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import dev.trek.mobile.ui.words
import dev.trek.mobile.ui.TrekSymbol
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/**
 * One machine, the iPhone's `MachineView`: what it is and how it's doing, its agents and their
 * plans, how this phone reaches it, its Trek settings, its bots and connections, and Unpair.
 */
@Composable
fun MachinePage(model: AppModel, nav: Nav, hostId: String) {
    val ui by model.ui.collectAsStateWithLifecycle()
    val h = ui.hosts.firstOrNull { it.hostId == hostId } ?: return FormPage("Machine", nav::pop, inset = true) {}
    var unpairing by rememberSaveable { mutableStateOf(false) }
    val used by model.usages.held.collectAsStateWithLifecycle()
    // Plans and what's left of them, for the agents' rows, and its settings: read when it's there.
    var unheard by remember(hostId) { mutableStateOf<String?>(null) }
    suspend fun askSettings() {
        unheard = null
        try { model.askSettings(hostId) } catch (e: RequestFailed) { unheard = e.message }
    }
    LaunchedEffect(hostId, h.connected) {
        if (!h.connected) return@LaunchedEffect
        model.usages.load(hostId, quiet = true)
        askSettings()
    }
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var newTopic by rememberSaveable { mutableStateOf(false) }
    val agents = ui.agents[hostId].orEmpty()
    val threads = remember(ui.threads, hostId) { ThreadSections.listed(ui.threads).filter { it.hostId == hostId } }
    // "Mac", "PC": how its own words name it.
    val word = if (h.kind == MachineKind.MAC || h.kind == MachineKind.UNKNOWN) "Mac" else "PC"

    FormPage(h.name, nav::pop, inset = true) {
        section(key = "summary") {
            raw("summary", bare = true) { Summary(h, threads, ui.projects[hostId].orEmpty().size) }
        }
        if (agents.isNotEmpty()) section(
            "Agents", "The agents set up on ${h.name}, with the plan each is signed in with. Sign-ins stay on the $word.", key = "agents",
        ) {
            val plans = used[hostId]?.reply?.providers.orEmpty()
            agents.forEach { a ->
                row(a.key, AfterTile, tag = "agent-${a.key}", oneStop = true) { Agent(a, plans.firstOrNull { it.agent.key == a.key }, isDefault = h.settings?.default_agent == a.key) }
            }
            link("Plan usage", "Each plan's limits, and when they reset", TrekSymbol.usage, key = "usage", tag = "plan-usage") { nav.push(place(Places.USAGE, hostId)) }
        }
        if (!h.isDemo) connection(h, model.routes(hostId), word, retry = { model.retry(hostId) }, wake = { model.wake(hostId) }.takeIf { ui.offersWake(h) }) { nav.push(Screen.ScanAgain(h.name)) }
        section(
            footer = "New threads, the composer, the inbox, hand-holding, and the $word's own alerts and theme. Each change goes to the $word at once.", key = "settings",
        ) {
            val s = h.settings
            val line = if (s == null) h.waitingWords else listOfNotNull(
                agents.firstOrNull { it.key == s.default_agent }?.name ?: s.default_agent, defaultModel(h, agents), s.access.label,
            ).joinToString(" · ")
            link("Trek settings", line, TrekSymbol.general, tag = "computer-settings") { nav.push(place(Places.COMPUTER, hostId)) }
        }
        if (IntegrationKind.entries.any { h.serves(it.feature) }) section("Bots and connections", key = "integrations") { integrationRows(h, open = nav::push) }
        pushSections(model, context, h, unheard, retry = { scope.launch { askSettings() } }, onNewTopic = { newTopic = true })
        section(key = "leave") {
            if (h.isDemo) action("Pair with a Mac", tag = "leave-demo") { nav.pop(); model.endDemo() }
            else action("Unpair this ${ThisDevice.NOUN}", destructive = true, tag = "unpair") { unpairing = true }
        }
    }
    if (newTopic) Confirm(
        "Make a new topic?", "The old topic stops getting notifications. Subscribe to the new one in ntfy.",
        "New topic", onDismiss = { newTopic = false },
    ) { newTopic = false; model.changeSettings(hostId, SettingsChange(newPushTopic = true)) }
    if (unpairing) Confirm(
        "Unpair this ${ThisDevice.NOUN}?",
        "You'll need a new code from ${h.name} to connect again. Revoke the device on it too to be sure. Other machines stay paired.",
        "Unpair", onDismiss = { unpairing = false },
    ) { nav.pop(); model.unpair(hostId) }
}

/** Each way to it, the one in use ticked, and how the link is protected. */
private fun FormScope.connection(h: HostUi, routes: List<String>, word: String, retry: () -> Unit, wake: (() -> Unit)?, pairAgain: () -> Unit) {
    val changed = h.state as? ConnectionState.IdentityChanged
    section(
        "Connection",
        if (changed != null) "It answered with fingerprint ${changed.presented}, not ${changed.paired}. If you reinstalled Trek or reset its phone settings, pair again. Otherwise something else may be answering in its place."
        else "The phone tries each way to the $word at once; the one in use is ticked.",
        key = "connection",
    ) {
        when (h.link) {
            LinkState.OFFLINE -> {
                wake?.let { action("Wake", key = "wake", tag = "wake", onClick = it) }
                action("Try now", key = "retry", tag = "retry", onClick = retry)
            }
            LinkState.REFUSED, LinkState.IDENTITY_CHANGED -> action("Pair again", key = "pair-again", tag = "pair-again", onClick = pairAgain)
            else -> {}
        }
        // Wi-Fi at home, the tailnet anywhere Tailscale is on.
        routes.forEach { r ->
            fact(if (Address.isTailnet(r)) "Tailscale" else if (Address.isLocal(r)) "Wi-Fi" else "Address", r, { TrekType.mono(15f) }) {
                if (h.connected && r == h.address) Icon(painterResource(R.drawable.ic_checkmark), "In use", tint = Trek.colors.done, modifier = Modifier.padding(start = 6.dp).size(sym(12f)))
            }
        }
        row("security", oneStop = true) {
            WithValue({
                if (h.encrypted) SmallLine(TrekSymbol.supervised, "Encrypted · pinned", Trek.colors.done, body = true)
                else SmallLine(TrekSymbol.fullAccess, "Unencrypted", Trek.colors.caution, body = true)
            }) { Text("Connection", style = TrekType.body, color = Trek.colors.label, modifier = Modifier.weight(1f)) }
        }
        h.fingerprintShort?.let { fact("Fingerprint", it, { TrekType.mono(17f) }) }
    }
}

/** Its mark, name, connection and Trek version, then its threads in four figures. */
@Composable
private fun Summary(h: HostUi, threads: List<HostThread>, projects: Int) {
    val c = Trek.colors
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp).testTag("machine-summary"), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Column(
            Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}, horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Box(Modifier.padding(bottom = 4.dp).size(72.dp).clip(RoundedCornerShape(18.dp)).background(c.rowGround), contentAlignment = Alignment.Center) { HostMark(h, 32.dp) }
            Text(h.name, style = TrekType.inter(22f, FontWeight.SemiBold), color = c.label, textAlign = TextAlign.Center)
            StatusLine(h, h.words)
            val runs = listOfNotNull(h.version?.ifEmpty { null }?.let { "Trek $it" }, if (h.kind == MachineKind.MAC) "macOS" else h.kind.word)
            if (runs.isNotEmpty()) Text(runs.joinToString(" · "), style = TrekType.footnote, color = c.muted)
        }
        Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(22.dp)).background(c.rowGround).padding(vertical = 12.dp)) {
            Figure(threads.size, if (threads.size == 1) "thread" else "threads")
            Figure(ThreadGroups.workingCount(threads), "working")
            Figure(ThreadGroups.waitingOnYou(threads).size, "need you")
            Figure(projects, if (projects == 1) "project" else "projects")
        }
    }
}

@Composable
private fun RowScope.Figure(n: Int, words: String) = Column(
    Modifier.weight(1f).semantics(mergeDescendants = true) {}, horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(2.dp),
) {
    Text("$n", style = TrekType.title3.copy(fontFeatureSettings = TrekType.tabular), color = Trek.colors.text)
    Text(words, style = TrekType.inter(12f, FontWeight.Medium), color = Trek.colors.muted, maxLines = 1)
}

/** An agent: its logo and name ("Default" for the one new threads start with), its plan and model, and what's left of its tightest limit. */
@Composable
private fun RowScope.Agent(a: AgentOption, plan: Provider?, isDefault: Boolean) {
    val c = Trek.colors
    AgentLogo(a.logo ?: a.key, 30.dp)
    Spacer(Modifier.width(12.dp))
    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(a.name, style = TrekType.body, color = c.text)
            if (isDefault) Text(
                "Default", style = TrekType.inter(11f, FontWeight.SemiBold), color = c.muted,
                modifier = Modifier.background(c.text.copy(alpha = 0.07f), CircleShape).padding(horizontal = 6.dp, vertical = 2.dp),
            )
        }
        val line = listOfNotNull(plan?.plan, ModelNaming.defaultModel(a)?.label).joinToString(" · ")
        if (line.isNotEmpty()) Text(line, style = TrekType.footnote, color = c.muted)
    }
    plan?.tightest?.percent?.let { used ->
        // Full ink from 80% used, red from 95%, as the Mac's Usage button.
        Text(
            "${(100 - used).coerceAtLeast(0.0).roundToInt()}% left", style = TrekType.body, modifier = Modifier.padding(start = 10.dp),
            color = if (used >= 95) c.failed else if (used >= 80) c.caution else c.muted,
        )
    }
}
