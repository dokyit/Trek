package dev.trek.mobile.ui.integrations

import android.os.SystemClock
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.Checked
import dev.trek.mobile.model.connected
import dev.trek.mobile.proto.BotCheckReply
import dev.trek.mobile.proto.BotHire
import dev.trek.mobile.proto.BotRole
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.Places
import dev.trek.mobile.ui.Screen
import dev.trek.mobile.ui.form.Prose
import dev.trek.mobile.ui.form.Checkmark
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.Pick
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.form.action
import dev.trek.mobile.ui.form.field
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.link
import dev.trek.mobile.ui.form.picker
import dev.trek.mobile.ui.form.webLink
import dev.trek.mobile.ui.form.words
import dev.trek.mobile.ui.place
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import dev.trek.mobile.ui.TrekSymbol
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Add a bot: one of Trek's own (New bot), or one connected from another platform (Connect). */
@Composable
fun AddBotPage(model: AppModel, nav: Nav, hostId: String) {
    val host = hostOf(model, hostId)
    val state = remember(hostId) { model.integrations(hostId) }
    val asked by state.bots.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    if (host == null) return FormPage("Add a bot", nav::pop) {}
    LaunchedEffect(host.connected) { if (host.connected && asked.value == null) state.loadBots() }
    FormPage("Add a bot", nav::pop) {
        val list = asked.value ?: return@FormPage section { machineAsk(host, "Asking your Mac…", asked.failure) { scope.launch { state.loadBots() } } }
        list.platforms.firstOrNull { it.isTrek }?.let { trek ->
            section("Trek's own") {
                link("New bot", trek.blurb, TrekSymbol.bots, tag = "hire-bot") { nav.push(place(Places.HIRE_BOT, hostId)) }
            }
        }
        section("Connect one", secretsLine(host, model.takesSecrets(hostId))) {
            list.platforms.filter { !it.isTrek }.forEach { p ->
                link(p.name, p.blurb, key = "platform-${p.key}", tag = "connect-${p.key}") { nav.push(place(Places.CONNECT_BOT, hostId, p.key)) }
            }
        }
    }
}

/** What picking a role fills in: its name, its words under it, its instructions and its character. */
internal fun BotHire.from(role: BotRole, agent: String?): BotHire = copy(
    roleKey = role.key, name = role.name, role = if (role.key == "own") "" else role.title,
    instructions = role.instructions.orEmpty(), pal = role.pal, agent = this.agent ?: agent,
)

/**
 * New bot: a role to start from (its name, character and instructions), the agent it runs on, and
 * a schedule if it should run by itself, as the computer's New bot has them.
 */
@Composable
fun HireBotPage(model: AppModel, nav: Nav, hostId: String) {
    val host = hostOf(model, hostId)
    val state = remember(hostId) { model.integrations(hostId) }
    val asked by state.bots.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    val doing by state.doing.collectAsStateWithLifecycle()
    val page = pageId()
    var hire by rememberSaveable(stateSaver = HireSaver) { mutableStateOf(BotHire()) }
    val busy = doing[page]?.busy == true
    val error = doing[page]?.error
    val list = asked.value
    val role = list?.roles?.firstOrNull { it.key == hire.roleKey }
    if (host == null) return FormPage("New bot", nav::pop) {}
    LaunchedEffect(host.connected) { if (host.connected && asked.value == null) state.loadBots() }
    FormPage("New bot", nav::pop) {
        if (list == null) return@FormPage section { machineAsk(host, "Asking your Mac…", asked.failure) { scope.launch { state.loadBots() } } }
        section("Role") {
            list.roles.forEach { r ->
                val on = role?.key == r.key
                row(r.key, 30.dp, { hire = hire.from(r, list.agents.firstOrNull()?.key); state.forget(page) }, tag = "role-${r.key}", pick = if (on) Pick.One else Pick.NotThisOne) {
                    val c = Trek.colors
                    BotAvatar(model, hostId, list.pal(r.pal), pal = r.pal, name = r.title, size = 38.dp)
                    Spacer(Modifier.width(12.dp))
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(r.title, style = TrekType.body, color = c.text)
                        Prose(r.blurb, style = TrekType.footnote, color = c.muted)
                    }
                    if (on) Checkmark(null, c.done, 20.dp)
                }
            }
        }
        val picked = role ?: return@FormPage
        section("Bot") {
            field("Name", hire.name, "name", tag = "bot-name") { hire = hire.copy(name = it) }
            field("Its role, under its name", hire.role, "role") { hire = hire.copy(role = it) }
            if (list.agents.isNotEmpty()) picker(
                "Runs on", list.agents.map { it.key to it.name }, hire.agent ?: list.agents[0].key, key = "agent",
            ) { hire = hire.copy(agent = it) }
        }
        if (!picked.isStudyPartner) section("Standing instructions") {
            field("What it should do, and how", hire.instructions, "instructions", minLines = 3, maxLines = 10) { hire = hire.copy(instructions = it) }
        }
        section(
            "Schedule",
            if (picked.isStudyPartner) "Its guide and the study folder are set up on ${host.name}, with its daily review on the schedule unless you write another."
            else "Leave it empty and it works when you message it.",
        ) {
            field("daily 09:00, weekdays 8:30, every 4h", hire.schedule, "schedule", plain = true) { hire = hire.copy(schedule = it) }
            if (hire.schedule.isNotBlank()) {
                field("What to do when it runs", hire.routine, "routine", minLines = 2, maxLines = 6) { hire = hire.copy(routine = it) }
            }
        }
        section {
            action("Make ${hire.name.ifEmpty { "bot" }}", enabled = hire.name.isNotBlank(), busy = busy, tag = "make-bot") {
                val made = hire
                state.start(page) {
                    state.hire(made)
                    model.show("Made ${made.name}")
                    nav.close(place(Places.HIRE_BOT, hostId), through = Places.ADD_BOT)
                }
            }
            error?.let { words(it, "error", { Trek.colors.failed }, TrekType.footnote) }
        }
    }
}

private val HireSaver = listSaver<BotHire, Any?>(
    save = { listOf(it.roleKey, it.name, it.role, it.instructions, it.agent, it.schedule, it.routine, it.pal) },
    restore = { v ->
        BotHire(v[0] as String, v[1] as String, v[2] as String, v[3] as String, v[4] as String?, v[5] as String, v[6] as String, v[7] as Int?)
    },
)

/** MausBot's Allow, waited for here at most this long (the computer gives up a little before). */
private const val ALLOW_WAIT_MS = 330_000L

/**
 * Connect a bot from another platform: its credential checked on the computer (MausBot: Allow
 * pressed in MausBot), then the account's bots to import, or one made by hand where it lists none.
 */
@Composable
fun ConnectBotPage(model: AppModel, nav: Nav, hostId: String, platformKey: String) {
    val host = hostOf(model, hostId)
    val state = remember(hostId) { model.integrations(hostId) }
    val asked by state.bots.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var secret by remember { mutableStateOf("") }
    val page = pageId()
    val doing by state.doing.collectAsStateWithLifecycle()
    val checks by state.checks.collectAsStateWithLifecycle()
    val waiting = checks[page]
    val check = waiting?.reply
    val checking = doing["$page-check"]?.busy == true
    val adding = doing["$page-add"]?.busy == true
    val addError = doing["$page-add"]?.error
    var endpoint by rememberSaveable { mutableStateOf("") }
    // Null until something is picked or typed: every bot not added yet, and the account's first model.
    var chosen by rememberSaveable { mutableStateOf<List<String>?>(null) }
    var name by rememberSaveable { mutableStateOf("") }
    var typedModel by rememberSaveable { mutableStateOf<String?>(null) }
    var remoteId by rememberSaveable { mutableStateOf("") }
    val picked = (chosen ?: check?.account?.bots.orEmpty().filter { it.added != true }.map { it.id }).toSet()
    val modelName = typedModel ?: check?.account?.models?.firstOrNull().orEmpty()
    LaunchedEffect(host?.connected) { if (host?.connected == true && asked.value == null) state.loadBots() }
    val platform = asked.value?.platform(platformKey)
    if (host == null || platform == null) return FormPage("Connect", nav::pop) {
        if (host != null) section { machineAsk(host, "Asking your Mac…", asked.failure) { scope.launch { state.loadBots() } } }
    }
    val takes = model.takesSecrets(hostId)

    // MausBot: ask how its Allow stands until it's pressed, it's refused, or the wait ends. A
    // computer that can't be reached for a moment is asked again.
    val allowing = check != null && check.code != null && check.account == null && check.error == null
    WhileShown(check?.check_id, allowing) {
        while (allowing && waiting != null) {
            delay(2_000)
            val now = if (SystemClock.elapsedRealtime() < waiting.until) state.poll(waiting.reply.check_id)
            else BotCheckReply(waiting.reply.check_id, error = "${platform.name} wasn't allowed in time. Connect again, then press Allow there.")
            if (now != null && (now.account != null || now.error != null)) return@WhileShown state.checked(page, waiting.copy(reply = now))
        }
    }

    val canCheck = platform.signs_in == true || (
        (secret.isNotBlank() || platform.credential_optional == true) && (platform.endpoint == null || endpoint.isNotBlank()) && takes
    )
    FormPage(platform.name, nav::pop) {
        section(platform.name, if (platform.signs_in == true) "${platform.blurb} Chat only." else "${platform.blurb} ${secretsLine(host, takes)}") {
            platform.credential?.let { field(it, secret, "secret", secret = true, tag = "bot-secret") { v -> secret = v } }
            platform.endpoint?.let { field(it, endpoint, "endpoint", url = true, plain = true) { v -> endpoint = v } }
            action(
                if (platform.signs_in == true) "Connect" else "Check", enabled = canCheck && !allowing, busy = checking, key = "check", tag = "check",
            ) {
                state.checked(page, null)
                state.forget("$page-add")
                chosen = null
                // Sent once; the computer keeps it under the check until the bot is added.
                val typed = secret.trim()
                secret = ""
                val at = endpoint.trim()
                state.start("$page-check") {
                    val reply = state.check(platform.key, if (platform.credential == null) null else typed, at)
                    state.checked(page, Checked(reply, SystemClock.elapsedRealtime() + ALLOW_WAIT_MS))
                }
            }
            pairAgain(takes) { nav.push(Screen.ScanAgain(host.name)) }
            platform.credential_page?.let { webLink(if (platform.signs_in == true) "Get ${platform.name}" else "Get one", it) }
        }
        val account = check?.account
        val code = check?.code
        if (allowing && code != null) section(
            "Allow Trek in ${platform.name}",
            "On ${host.name}, ${platform.name} shows this code beside Allow. Check it matches, then press Allow.", key = "allow",
        ) {
            row("code") {
                SelectionContainer(Modifier.weight(1f)) {
                    Text(
                        code, style = TrekType.mono(22f, FontWeight.SemiBold), color = Trek.colors.label, textAlign = TextAlign.Center,
                        modifier = Modifier.fillMaxWidth().padding(vertical = 6.dp).testTag("allow-code"),
                    )
                }
            }
            row("waiting") {
                Spinner()
                Text("Waiting for Allow…", style = TrekType.body, color = Trek.colors.muted, modifier = Modifier.padding(start = 10.dp))
            }
        }
        check?.error?.let { why ->
            section(key = "error") {
                row("error") {
                    Icon(painterResource(TrekSymbol.warning), null, tint = Trek.colors.failed, modifier = Modifier.size(18.dp))
                    Text(why, style = TrekType.subheadline, color = Trek.colors.failed, modifier = Modifier.padding(start = 12.dp))
                }
            }
        }
        if (account != null) section(account.name, account.note, key = "account") {
            val remotes = account.bots.orEmpty()
            remotes.forEach { r ->
                val added = r.added == true
                val on = r.id in picked
                row("bot-${r.id}", onClick = { chosen = (if (on) picked - r.id else picked + r.id).toList() }, enabled = !added, pick = if (on) Pick.On else Pick.Off) {
                    val c = Trek.colors
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(r.name, style = TrekType.body, color = c.text)
                        if (!r.detail.isNullOrEmpty()) Text(r.detail, style = TrekType.footnote, color = c.muted)
                    }
                    if (added) Text("Added", style = TrekType.footnote, color = c.muted)
                    else Icon(
                        painterResource(if (on) R.drawable.ic_checkmark_circle_fill else R.drawable.ic_circle), null,
                        tint = if (on) c.done else c.muted, modifier = Modifier.size(20.4.dp),
                    )
                }
            }
            if (remotes.isEmpty() && platform.names_bot != false) {
                field("Name", name, "name", tag = "bot-name") { name = it }
                if (platform.picks_model == true) {
                    field("Model", modelName, "model", plain = true) { typedModel = it }
                    val models = account.models.orEmpty()
                    if (models.isNotEmpty()) words(
                        "It can use: ${models.take(8).joinToString(", ")}${if (models.size > 8) "…" else ""}", "models", style = TrekType.footnote,
                    )
                }
                platform.remote_id?.let { field(it, remoteId, "remote", plain = true) { v -> remoteId = v } }
            }
            if (remotes.isNotEmpty() || platform.names_bot != false) action(
                when {
                    remotes.isEmpty() -> "Add bot"
                    picked.size == 1 -> "Add 1 bot"
                    else -> "Add ${picked.size} bots"
                },
                enabled = if (remotes.isEmpty()) name.isNotBlank() else picked.isNotEmpty(), busy = adding, key = "add", tag = "add",
            ) {
                val id = check?.check_id ?: return@action
                val done = if (remotes.isEmpty()) "Added $name" else if (picked.size == 1) "Added 1 bot" else "Added ${picked.size} bots"
                val sent = listOf(name, modelName, remoteId)
                state.start("$page-add") {
                    state.add(id, picked.toList(), sent[0], sent[1], sent[2])
                    model.show(done)
                    nav.close(place(Places.CONNECT_BOT, hostId, platformKey), through = Places.ADD_BOT)
                }
            }
            addError?.let { words(it, "add-error", { Trek.colors.failed }, TrekType.footnote) }
        }
    }
}
