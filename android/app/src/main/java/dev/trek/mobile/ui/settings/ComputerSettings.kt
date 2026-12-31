package dev.trek.mobile.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.ModelNaming
import dev.trek.mobile.model.connected
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.Access
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.ComputerSettings
import dev.trek.mobile.proto.ComputerTheme
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.NotifyMode
import dev.trek.mobile.proto.ProjectSummary
import dev.trek.mobile.proto.ProjectSwitch
import dev.trek.mobile.proto.SendMode
import dev.trek.mobile.proto.SettingsChange
import dev.trek.mobile.proto.effortLabel
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.Places
import dev.trek.mobile.ui.form.Prose
import dev.trek.mobile.ui.form.Checkmark
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.FormScope
import dev.trek.mobile.ui.form.Pick
import dev.trek.mobile.ui.form.Segments
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.link
import dev.trek.mobile.ui.form.picker
import dev.trek.mobile.ui.form.toggle
import dev.trek.mobile.ui.integrations.WhileShown
import dev.trek.mobile.ui.integrations.hostOf
import dev.trek.mobile.ui.integrations.machineAsk
import dev.trek.mobile.ui.place
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.launch

/** Trek's tries before it stops sending failing checks by itself (the computer's `AUTO_TRIES`). */
private const val AUTO_TRIES = 2

private val SETTLE = listOf(0 to "Never", 1 to "1 day", 3 to "3 days", 7 to "1 week")

/**
 * The computer's settings the phone may change, grouped as its own Settings pages group them. Each
 * change shows at once and goes to the computer, which puts it back (saying why) if it refuses.
 * The iPhone's `MacSettingsView`.
 */
@Composable
fun ComputerSettingsPage(model: AppModel, nav: Nav, hostId: String) {
    val host = hostOf(model, hostId)
    val ui by model.ui.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var failure by remember(hostId) { mutableStateOf<String?>(null) }
    if (host == null) return FormPage("Trek settings", nav::pop, inset = true) {}
    suspend fun load() {
        failure = null
        try { model.askSettings(hostId) } catch (e: RequestFailed) { failure = e.message }
    }
    WhileShown(hostId, host.connected) { if (host.connected) load() }
    // Named as the machine's row names it: a PC has these too.
    FormPage("Trek settings", nav::pop, inset = true, subtitle = host.name, large = true) {
        val s = host.settings
            ?: return@FormPage section { machineAsk(host, "Asking your Mac…", failure) { scope.launch { load() } } }
        settings(
            s, ui.agents[hostId].orEmpty(), ui.projects[hostId].orEmpty(), features = host.features,
            open = { nav.push(place(it, hostId)) },
        ) { model.changeSettings(hostId, it) }
    }
}

private fun FormScope.settings(
    s: ComputerSettings, agents: List<AgentOption>, projects: List<ProjectSummary>, features: List<String>, open: (String) -> Unit, set: (SettingsChange) -> Unit,
) {
    val agent = agents.firstOrNull { it.key == s.default_agent }
    val models = agent?.models.orEmpty()
    val efforts = models.firstOrNull { it.id == (s.default_model ?: agent?.default_model) }?.efforts.orEmpty()
    val offersLast = s.last_selected != null && Feature.LAST_SELECTED in features
    val last = offersLast && s.last_selected == true
    section(
        "New threads",
        if (last) "New threads start with the agent, account, model and effort last selected in the composer."
        else "New threads on the Mac and here start with this agent and model. Leave the model on the agent's default to follow whatever it recommends.",
        key = "new",
    ) {
        val named = agents.map { it.key to it.name }.orHaving(s.default_agent, s.default_agent)
        picker(
            "Agent", if (offersLast) listOf(LAST_SELECTED to "Last selected") + named else named, if (last) LAST_SELECTED else s.default_agent,
            key = "agent", tag = "default-agent",
        ) { set(pickedAgent(it)) }
        if (last) return@section
        val offered = listOf("" to "Agent's default") + models.map { it.id to it.label }
        picker("Model", s.default_model?.let { offered.orHaving(it, ModelNaming.display(it)) } ?: offered, s.default_model.orEmpty(), key = "model", tag = "default-model") {
            set(SettingsChange(defaultModel = it))
        }
        if (efforts.isNotEmpty()) picker(
            "Reasoning effort", efforts.map { it to effortLabel(it) }.orHaving(s.default_effort, effortLabel(s.default_effort)), s.default_effort, key = "effort", tag = "default-effort",
        ) { set(SettingsChange(defaultEffort = it)) }
    }
    section(
        "Composer",
        "Steer slips your message in at the agent's next step. Queue holds it until the turn ends. For messages sent on the Mac; this phone has its own in Settings › Threads.", key = "composer",
    ) {
        row("follow-up") {
            Column(Modifier.fillMaxWidth().padding(vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text("Messages sent while an agent works", style = TrekType.body, color = Trek.colors.label)
                Segments(SendMode.entries.map { it to it.label }, s.follow_up, label = null) { set(SettingsChange(followUp = it)) }
            }
        }
    }
    section("Inbox", "Read threads leave the inbox after this long. Threads waiting on you never settle on their own.", key = "inbox") {
        picker("Settle finished threads", SETTLE.orHaving(s.auto_settle_days, "${s.auto_settle_days} days"), s.auto_settle_days, key = "settle", tag = "settle") {
            set(SettingsChange(autoSettleDays = it))
        }
    }
    if (s.resume_interrupted != null || s.continue_on_other_account != null) section("Interruptions", "Off, the Mac offers these and waits for you.", key = "interruptions") {
        s.resume_interrupted?.let { on ->
            toggle("Resume interrupted threads", on, "When Trek opens, threads a quit or crash cut off carry on by themselves", tint = { Trek.colors.done }, key = "resume", tag = "resume") {
                set(SettingsChange(resumeInterrupted = it))
            }
        }
        s.continue_on_other_account?.let { on ->
            toggle("Continue on another account", on, "At a usage limit, carry on with another account of the same agent that has room", tint = { Trek.colors.done }, key = "other", tag = "other-account") {
                set(SettingsChange(continueOnOtherAccount = it))
            }
        }
    }
    s.stay_reachable?.takeIf { Feature.STAY_REACHABLE in features }?.let { on ->
        section(
            "Staying reachable",
            if (on && s.stay_refused) "It doesn't let Trek keep it awake. Trek asks again every few minutes."
            else "It doesn't go to sleep by itself while it's plugged in. The screen still turns off, and choosing Sleep or closing the lid still works.",
            key = "reachable",
        ) {
            toggle("Stay reachable while plugged in", on, tint = { Trek.colors.done }, key = "stay", tag = "stay-reachable") {
                set(SettingsChange(stayReachable = it))
            }
        }
    }
    section(
        "Permissions",
        if (s.full_access == true) "What new threads start with. Change it for any thread from its settings bar."
        else "What new threads start with. Full access is locked: only your Mac can unlock it, in Settings › Permissions.",
        key = "permissions",
    ) {
        link("Hand-holding", key = "access", tag = "default-access", value = s.access.label) { open(Places.HAND_HOLDING) }
        // The rules on top of the level: read and tried from here, written where the computer lets it.
        if ("rules" in features) link("Permission rules", key = "rules", tag = "rules", value = if (s.phone_rules == true) "" else "Read only") { open(Places.RULES) }
    }
    val repos = projects.filter { it.is_repo }
    if (s.send_failed_checks != null && repos.isNotEmpty()) section(
        "Send failing checks to the agent",
        "When a pull request a thread opened fails CI, its checks and the end of their logs go back to that thread without asking, up to $AUTO_TRIES tries a pull request. Off, the thread's bar offers Send to agent.",
        key = "checks",
    ) {
        repos.forEach { p ->
            toggle(p.name, p.id in s.send_failed_checks, tint = { Trek.colors.done }, key = "checks-${p.id}", tag = "checks-${p.id}") {
                set(SettingsChange(sendFailedChecks = ProjectSwitch(p.id, it)))
            }
        }
    }
    section("Notifications on the Mac", "When a turn finishes or an agent is waiting for your approval.", key = "alerts") {
        picker("Alerts", listOf(NotifyMode.banner_and_sound, NotifyMode.banner, NotifyMode.sound, NotifyMode.off).map { it to it.label }, s.notifications, key = "alerts", tag = "alerts") { set(SettingsChange(notifications = it)) }
    }
    section("Appearance on the Mac", "This phone's own theme is under Appearance.", key = "theme") {
        row("theme") {
            Segments(ComputerTheme.entries.map { it to it.label }, s.theme, "Theme", Modifier.padding(vertical = 2.dp)) { set(SettingsChange(theme = it)) }
        }
    }
}

/** The Agent picker's own choice, which no agent's key is. */
internal const val LAST_SELECTED = "last selected"

/** What a pick in it changes: one or the other, never both in one request. */
internal fun pickedAgent(key: String) = if (key == LAST_SELECTED) SettingsChange(lastSelected = true) else SettingsChange(defaultAgent = key)

/** What's set is always there to be shown, also when the list doesn't have it. */
private fun <T> List<Pair<T, String>>.orHaving(value: T, words: String) = if (any { it.first == value }) this else this + (value to words)

/**
 * The computer's hand-holding levels, each with what it means, the current one ticked. Full access
 * shows only once the computer has unlocked it.
 */
@Composable
fun HandHoldingPage(model: AppModel, nav: Nav, hostId: String) {
    val s = hostOf(model, hostId)?.settings
    FormPage("Hand-holding", nav::pop, inset = true) {
        if (s == null) return@FormPage
        section(footer = "Change it for any thread from its settings bar.") {
            Access.entries.filter { it != Access.Full || s.full_access == true || s.access == Access.Full }.forEach { a ->
                val on = a == s.access
                row(a.wire, onClick = { model.changeSettings(hostId, SettingsChange(defaultAccess = a)); nav.pop() }, tag = "access-${a.wire}", pick = if (on) Pick.One else Pick.NotThisOne) {
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                        Text(a.label, style = TrekType.body, color = Trek.colors.text)
                        Prose(a.help, style = TrekType.footnote, color = Trek.colors.muted)
                    }
                    if (on) Checkmark(null, Trek.colors.text, 20.dp)
                }
            }
        }
    }
}
