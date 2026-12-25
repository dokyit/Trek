package dev.trek.mobile.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.BuildConfig
import dev.trek.mobile.R
import dev.trek.mobile.model.AppIconChoice
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.AppearanceWords
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.LinkState
import dev.trek.mobile.model.MachineNames
import dev.trek.mobile.model.ModelNaming
import dev.trek.mobile.model.SettingsGlance
import dev.trek.mobile.model.SharingConsent
import dev.trek.mobile.model.ThreadGroups
import dev.trek.mobile.model.ThreadSections
import dev.trek.mobile.model.UiState
import dev.trek.mobile.model.glance
import dev.trek.mobile.model.isDemo
import dev.trek.mobile.model.link
import dev.trek.mobile.model.waitingWords
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.PROTOCOL
import dev.trek.mobile.proto.SendMode
import dev.trek.mobile.ui.form.AfterTile
import dev.trek.mobile.ui.form.AfterTileIndent
import dev.trek.mobile.ui.form.Chevron
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.FormScope
import dev.trek.mobile.ui.form.RowBody
import dev.trek.mobile.ui.form.RowInsets
import dev.trek.mobile.ui.form.RowsScope
import dev.trek.mobile.ui.form.SettingsLabel
import dev.trek.mobile.ui.form.WithValue
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.link
import dev.trek.mobile.ui.form.openUrl
import dev.trek.mobile.ui.form.picker
import dev.trek.mobile.ui.form.sectionName
import dev.trek.mobile.ui.integrations.IntegrationKind
import dev.trek.mobile.ui.integrations.integrationRows
import dev.trek.mobile.ui.integrations.serves
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * The Settings tab, the iPhone's `SettingsView`. At the top, what this phone is connected to and
 * how; then the machines, how threads and the composer behave, approvals and security, this phone,
 * privacy and feedback, and about the app. Settings that live on a machine are on its own page.
 */
@Composable
fun SettingsScreen(ui: UiState, model: AppModel, onScan: () -> Unit, nav: Nav) {
    val set by model.looks.appearance.collectAsStateWithLifecycle()
    val consent by model.sharing.consent.collectAsStateWithLifecycle()
    val followUp by model.followUp.collectAsStateWithLifecycle()
    val look = Trek.drawn.look.name
    val listed = remember(ui.threads) { ThreadSections.listed(ui.threads) }
    val working = remember(listed) { ThreadGroups.workingCount(listed) }
    val waiting = remember(listed) { ThreadGroups.waitingOnYou(listed).size }
    val computers = ui.computers

    FormPage("Settings", large = true) {
        section(key = "header") {
            raw("header") { Header(ui, set.icon, SettingsGlance.activity(working, waiting), onPair = model::endDemo) }
        }
        // Only the demo offers one yet: a real computer builds the iPhone's app.
        model.appUpdate(ui)?.let { update ->
            section(key = "update") {
                raw("update") { UpdateCard(model, update, ui.phoneUpdate, Modifier.padding(horizontal = 16.dp, vertical = 10.dp), offersLater = false) }
            }
        }
        section(
            if (ui.hosts.size > 1) "Machines" else "Machine",
            if (ui.hosts.isEmpty()) null
            else "Every machine stays connected at once; their threads share one list. Tap one for its agents, its connection and its own settings.",
            key = "machines",
        ) {
            ui.hosts.forEach { h ->
                machine(h, ui) { if (h.isPhone) nav.place(Places.PHONE_MODELS) else nav.push(place(Places.MACHINE, h.hostId)) }
            }
            tile("Add a machine…", R.drawable.ic_plus, tag = "add-machine", onClick = onScan)
            if (!ui.demo && computers.isEmpty()) {
                tile("Explore the demo", R.drawable.ic_play_circle, "A sample Mac with threads at work", tag = "explore-demo", onClick = model::startDemo)
            }
        }
        section(
            "Bots and connections",
            "Bots that work for you from other apps, and the services your agents can use. They run on the machine; what you type for a key is kept only there.",
            key = "integrations",
        ) {
            val serving = computers.filter { h -> IntegrationKind.entries.any { h.serves(it.feature) } }
            // No computer serves them (none paired, or its Trek is older): their pages say how to get them.
            if (serving.isEmpty()) IntegrationKind.entries.forEach { k ->
                link(k.title, k.summary, k.icon, key = k.page, tag = "place-${k.page}") { nav.place(k.page) }
            }
            serving.forEach { h -> integrationRows(h, onMachine = serving.size > 1, open = nav::push) }
        }
        section(
            "Threads",
            "Steer adds your message to the running turn at its next step; Queue holds it until the turn ends. You can switch per message from the composer.",
            key = "threads",
        ) {
            picker("While an agent works", SendMode.entries.map { it to it.label }, followUp, icon = R.drawable.ic_paperplane, key = "follow-up", tag = "follow-up", onPick = model::setFollowUp)
            computers.firstOrNull { it.hostId == model.mainComputer() }?.let { h ->
                val agents = ui.agents[h.hostId].orEmpty()
                valueLink("New threads", newThreads(h, agents, several = ui.hosts.size > 1), R.drawable.ic_square_and_pencil, defaultModel(h, agents).orEmpty(), "new-threads") {
                    nav.push(place(Places.COMPUTER, h.hostId))
                }
            }
        }
        // About computers' approvals and connections: there with one paired (or the demo).
        if (computers.isNotEmpty()) approvals(ui)
        section("This ${ThisDevice.NOUN}", "Kept on this ${ThisDevice.NOUN} only. Your threads and notes stay on your machines.", key = "phone") {
            valueLink("Appearance", AppearanceWords.summary(set), R.drawable.ic_circle_lefthalf_filled, look, "place-appearance") { nav.place(Places.APPEARANCE) }
        }
        privacy(consent, open = nav::place) { model.sharing.withdraw(); model.show("Trek will ask before your next message") }
        about()
    }
}

// Machines

/** A machine's row: its mark, its name, whether it's connected, and what it runs. */
private fun RowsScope.machine(h: HostUi, ui: UiState, onClick: () -> Unit) =
    row("machine-${h.hostId}", 72.dp, onClick, tag = "machine-${h.hostId}", closesAtText = true) {
        val c = Trek.colors
        val agents = ui.agents[h.hostId].orEmpty()
        val ink = if (h.isPhone) c.text.copy(alpha = 0.85f) else h.kind.tint()
        Box(Modifier.size(42.dp).clip(RoundedCornerShape(11.dp)).background(ink.copy(alpha = ink.alpha * 0.12f)), contentAlignment = Alignment.Center) {
            HostMark(h, 20.dp)
        }
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(h.name, style = TrekType.headline, color = c.label)
            StatusLine(h, if (h.isPhone) "Models that run without a computer" else h.words)
            val runs = if (h.isPhone) agents.map { it.name }.distinct().joinToString(" · ").ifEmpty { "No model set up yet" }
            else SettingsGlance.runs(h.version, agents.size, ui.projects[h.hostId].orEmpty().size)
            runs?.let { Text(it, style = TrekType.footnote, color = c.muted) }
        }
        Chevron()
    }

/** What it is, as a mark: a computer's kind, or this phone. */
@Composable
internal fun HostMark(h: HostUi, size: Dp) =
    if (h.isPhone) Icon(painterResource(R.drawable.ic_iphone), null, Modifier.size(sym(size.value * 0.9f)), tint = Trek.colors.text.copy(alpha = 0.85f))
    else MachineMark(h.kind, size)

/** "Demo · sample data", or how the connection stands. */
internal val HostUi.words: String get() = if (isDemo) "Demo · sample data" else stateWords()

/** A connection as a colour: green when it's up, amber on the way, red when it can't be used; the demo's in indigo. */
@Composable
internal fun HostUi.statusColor(): Color = with(Trek.colors) {
    if (isDemo) plan else when (this@statusColor.link) {
        LinkState.CONNECTED -> done
        LinkState.CONNECTING -> caution
        else -> failed
    }
}

/** A dot in the connection's colour, and its words. */
@Composable
internal fun StatusLine(h: HostUi, words: String) = Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
    Box(Modifier.padding(top = 6.5.dp).size(7.dp).background(h.statusColor(), CircleShape))
    Text(words, style = TrekType.subheadline, color = Trek.colors.muted)
}

// The header

/** The app's icon, what this phone is connected to and how safely, and a chip for each machine with the way it's reached. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Header(ui: UiState, icon: AppIconChoice, activity: String, onPair: () -> Unit) {
    val c = Trek.colors
    val machines = ui.computers
    val glances = machines.map { it.glance }
    // No computer paired: this phone is the only machine.
    val onlyPhone = !ui.demo && machines.isEmpty()
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 21.dp).testTag("settings-header"), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            Image(painterResource(icon.picture), null, Modifier.size(58.dp).clip(RoundedCornerShape(13.5.dp)))
            Column(Modifier.semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(if (onlyPhone) "Trek on this ${ThisDevice.NOUN}" else SettingsGlance.headline(glances, ui.demo), style = TrekType.title3, color = c.text)
                val plain = SettingsGlance.unencrypted(glances)
                when {
                    ui.demo -> SmallLine(R.drawable.ic_play_circle_fill, "Sample threads, on this ${ThisDevice.NOUN}", c.plan)
                    onlyPhone -> SmallLine(R.drawable.ic_iphone, "Threads run here; add a computer for coding agents", c.muted)
                    plain == 0 -> SmallLine(R.drawable.ic_lock_fill, "Encrypted and pinned", c.done)
                    else -> SmallLine(R.drawable.ic_lock_open_fill, if (glances.size == 1) "Unencrypted connection" else "$plain of ${glances.size} unencrypted", c.caution)
                }
                Text(activity, style = TrekType.subheadline, color = c.muted)
            }
        }
        if (machines.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            machines.forEach { MachineChip(it) }
        }
        if (ui.demo) {
            val source = remember { MutableInteractionSource() }
            Box(
                Modifier.fillMaxWidth().height(50.dp).pressable(source).clip(CircleShape).background(if (c.dark) Color.White.copy(alpha = 0.125f) else c.text.copy(alpha = 0.055f))
                    .border(0.5.dp, c.glassRim, CircleShape).clickable(source, null, role = Role.Button, onClick = onPair).testTag("leave-demo"),
                contentAlignment = Alignment.Center,
            ) { Text("Pair with a Mac", style = TrekType.body, color = c.text) }
        }
    }
}

val AppIconChoice.picture: Int
    get() = when (this) {
        AppIconChoice.NIGHT -> R.drawable.icon_night
        AppIconChoice.PAPER -> R.drawable.icon_paper
        AppIconChoice.GLASS -> R.drawable.icon_glass
    }

/** A small symbol close to its words, both in one colour. */
@Composable
internal fun SmallLine(icon: Int, words: String, color: Color, body: Boolean = false) =
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        Icon(painterResource(icon), null, tint = color, modifier = Modifier.size(sym(if (body) 13f else 12f)))
        Text(words, style = TrekType.inter(if (body) 17f else 15f, FontWeight.Medium), color = color)
    }

/** A machine in the header: its mark, its name without the owner's, the way it's reached, and a dot in its connection's colour. */
@Composable
private fun MachineChip(h: HostUi) {
    val c = Trek.colors
    Row(
        Modifier.clip(CircleShape).background(c.text.copy(alpha = 0.06f)).semantics(mergeDescendants = true) {}
            .padding(start = 9.dp, end = 11.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        MachineMark(h.kind, 12.dp)
        Text(MachineNames.short(h.name), style = TrekType.inter(13f, FontWeight.Medium), color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
        Text(if (h.isDemo) "Demo" else SettingsGlance.way(h.glance), style = TrekType.footnote, color = c.muted, maxLines = 1)
        Box(Modifier.size(6.dp).background(h.statusColor(), CircleShape))
    }
}

// Rows

/** A row that does something, with its tile. */
private fun RowsScope.tile(title: String, icon: Int, subtitle: String? = null, tag: String, tint: (@Composable () -> Color)? = null, onClick: (() -> Unit)?) =
    row(tag, AfterTile, onClick, tag = tag, closesAtText = true, oneStop = onClick == null) { SettingsLabel(title, subtitle, icon, tint = tint?.invoke()) }

/** A row with its value at the end, in Trek's own grey, and a page behind it. */
private fun RowsScope.valueLink(title: String, subtitle: String?, icon: Int, value: String, tag: String, onClick: () -> Unit) =
    row(tag, AfterTile, onClick, tag = tag, closesAtText = true) {
        WithValue({ Text(value, style = TrekType.body, color = Trek.colors.muted, maxLines = 1) }, AfterTileIndent) { SettingsLabel(title, subtitle, icon) }
        Chevron()
    }

// Threads

/** The model new threads start with there: its pick, else its agent's default. */
internal fun defaultModel(h: HostUi, agents: List<AgentOption>): String? =
    h.settings?.let { s -> ModelNaming.current(s.default_model, agents.firstOrNull { it.key == s.default_agent })?.label }

/** "Claude Code · Auto-accept edits", with the machine's name when there are several. */
private fun newThreads(h: HostUi, agents: List<AgentOption>, several: Boolean): String {
    val s = h.settings ?: return h.waitingWords
    val agent = agents.firstOrNull { it.key == s.default_agent }?.name ?: s.default_agent
    return "$agent · ${s.access.label}" + if (several) " · on ${MachineNames.short(h.name)}" else ""
}

// Approvals and security

private fun FormScope.approvals(ui: UiState) = section(
    "Approvals and security",
    "Trek never answers for you: an approval or question waits on the Mac and here, with no time limit, until someone decides. Your Mac decides whether this ${ThisDevice.NOUN} may allow a request for a whole session.",
    key = "approvals",
) {
    // A computer that doesn't say takes them, as the approval card has it.
    val allowed = ui.computers.any { it.sessionApprovals != false }
    row("session", AfterTile, tag = "session-approvals", closesAtText = true, oneStop = true) {
        WithValue({ Text(if (allowed) "Needs ${ThisDevice.OWNER_CHECK}" else "Off on your Mac", style = TrekType.body, color = Trek.colors.muted) }, AfterTileIndent) {
            SettingsLabel("Allow for a session", icon = R.drawable.ic_faceid)
        }
    }
    row("connection", AfterTile, tag = "connection-security", closesAtText = true, oneStop = true) {
        val c = Trek.colors
        val plain = ui.computers.count { !it.encrypted }
        WithValue({
            when {
                ui.demo -> Text("Demo, on this ${ThisDevice.NOUN}", style = TrekType.body, color = c.muted)
                plain == 0 -> SmallLine(R.drawable.ic_lock_fill, "Encrypted · pinned", c.done, body = true)
                else -> SmallLine(R.drawable.ic_lock_open_fill, if (ui.computers.size == 1) "Unencrypted" else "$plain unencrypted", c.caution, body = true)
            }
        }, AfterTileIndent) { SettingsLabel("Connection", icon = R.drawable.ic_lock) }
    }
}

// Privacy and feedback

private fun FormScope.privacy(consent: SharingConsent?, open: (String) -> Unit, withdraw: () -> Unit) = section(
    "Privacy and feedback",
    "What you send in a computer's thread goes to that computer and on to the agent you chose there, which may be a cloud AI service. In a thread on this ${ThisDevice.NOUN} it goes straight to the service you chose, under your own account with it. Trek has no servers in between. The Android app sends no usage data or crash reports. Feedback goes only when you send it.",
    key = "privacy",
) {
    link("Send feedback…", "A bug, an idea or anything else, to Trek's developer", R.drawable.ic_bubble_left, key = "feedback", tag = "place-feedback") { open(Places.FEEDBACK) }
    raw("policy", AfterTile, closesAtText = true) {
        val context = LocalContext.current
        ArrowRow({ openUrl(context, SharingConsent.POLICY) }, "privacy-policy") {
            SettingsLabel("Privacy policy", "What Trek sends, and what it never does", R.drawable.ic_hand_raised)
        }
    }
    // The yes asked for before the first message (SharingSheet), and taking it back.
    val stands = consent?.takeIf { it.stands }
    tile("Messages to AI agents", R.drawable.ic_paperplane, stands?.line() ?: SharingConsent.ASKS, "sharing-line", onClick = null)
    if (stands != null) {
        tile("Withdraw permission", R.drawable.ic_arrow_uturn_backward, "Nothing more is sent until you allow it again", "sharing-withdraw", tint = { Trek.colors.failed }, onClick = withdraw)
    }
}

/** A row that opens a page of the web: an arrow up and out at its end. */
@Composable
private fun ArrowRow(onClick: () -> Unit, tag: String, content: @Composable RowScope.() -> Unit) =
    RowBody(onClick, true, tag, RowInsets) {
        content()
        Icon(painterResource(R.drawable.ic_arrow_up_right), null, tint = Trek.colors.muted, modifier = Modifier.padding(start = 10.dp).size(sym(13f)))
    }

// About

private fun FormScope.about() = section(
    "About",
    "Trek is not affiliated with or endorsed by the makers of the agents it connects. Agent and provider names and logos are trademarks of their respective owners, shown only to identify the agent a thread uses.\n\nInter and JetBrains Mono are under the SIL Open Font License; Lucide's icons under the ISC License.",
    key = "about",
) {
    fact("Version", "${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE})")
    fact("Protocol", "v$PROTOCOL")
    raw("github") {
        val context = LocalContext.current
        ArrowRow({ openUrl(context, "https://github.com/dokyit/Trek") }, "github") {
            Text("Trek on GitHub", style = TrekType.body, color = Trek.colors.text, modifier = Modifier.weight(1f))
        }
    }
}

/** A name and its value, as SwiftUI's LabeledContent has them. */
internal fun RowsScope.fact(name: String, value: String, style: @Composable () -> TextStyle = { TrekType.body }, after: @Composable () -> Unit = {}) =
    row(name + value, oneStop = true) {
        WithValue({
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(value, style = style(), color = Trek.colors.sectionName)
                after()
            }
        }) { Text(name, style = TrekType.body, color = Trek.colors.label, modifier = Modifier.weight(1f)) }
    }
