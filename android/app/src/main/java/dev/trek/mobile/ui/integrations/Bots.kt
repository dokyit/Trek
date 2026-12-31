package dev.trek.mobile.ui.integrations

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.connected
import dev.trek.mobile.proto.BotAction
import dev.trek.mobile.proto.BotPlatform
import dev.trek.mobile.proto.BotRow
import dev.trek.mobile.proto.BotState
import dev.trek.mobile.proto.MuseRow
import dev.trek.mobile.proto.MuseState
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.Places
import dev.trek.mobile.ui.Screen
import dev.trek.mobile.ui.form.Prose
import dev.trek.mobile.ui.form.AfterTile
import dev.trek.mobile.ui.form.Chevron
import dev.trek.mobile.ui.form.Confirm
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.RowBody
import dev.trek.mobile.ui.form.RowInsets
import dev.trek.mobile.ui.form.SettingsLabel
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.form.SwipeAction
import dev.trek.mobile.ui.form.Swipeable
import dev.trek.mobile.ui.form.action
import dev.trek.mobile.ui.form.field
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.link
import dev.trek.mobile.ui.form.openUrl
import dev.trek.mobile.ui.form.toggle
import dev.trek.mobile.ui.form.webLink
import dev.trek.mobile.ui.form.words
import dev.trek.mobile.ui.place
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import dev.trek.mobile.ui.TrekSymbol
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * The computer's sidebar › Bots: every bot with how it stands, each one's page, and Add: one of
 * Trek's own, or one connected from another platform. Asked again while something is under way.
 */
@Composable
fun BotsPage(model: AppModel, nav: Nav, hostId: String) {
    val host = hostOf(model, hostId)
    val state = remember(hostId) { model.integrations(hostId) }
    val asked by state.bots.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var removing by remember { mutableStateOf<BotRow?>(null) }
    if (host == null) return FormPage("Bots", nav::pop) {}
    val list = asked.value
    WhileShown(hostId, host.connected) { if (host.connected) state.loadBots() }
    WhileShown(list?.moving) {
        while (list?.moving == true) {
            delay(2_000)
            state.loadBots()
        }
    }
    if ("bot_chats" in host.features && list != null) return BotHome(model, nav, host, list)
    FormPage("Bots", nav::pop, subtitle = host.name, large = true) {
        section(
            "Bots",
            // Not under Muse alone, which is none of these and has no pause.
            if (list?.muse == null || list.bots.isNotEmpty()) {
                "They work on ${host.name}: Trek's own on its agents, the others where they live. Pause one to stop it reading and running."
            } else null,
        ) {
            if (list == null) machineAsk(host, "Asking your Mac…", asked.failure) { scope.launch { state.loadBots() } }
            else {
                if (list.bots.isEmpty() && list.muse == null) words("No bots on ${host.name} yet.")
                list.muse?.let { m ->
                    row("muse", 62.dp, { nav.push(place(Places.MUSE, hostId)) }, tag = "bot-muse", closesAtText = true) {
                        BotAvatar(model, hostId, m.avatar, bot = m.id, name = m.name)
                        RowWords(m.name, m.may, m.words, m.state.tint(Trek.colors))
                        Chevron()
                    }
                }
                list.bots.forEach { b ->
                    raw("bot-${b.id}", 62.dp, closesAtText = true) {
                        Swipeable(listOf(SwipeAction("Remove", Trek.colors.danger) { removing = b })) {
                            RowBody({ nav.push(place(Places.BOT, hostId, b.id)) }, true, "bot-${b.id}", RowInsets) {
                                val p = list.platform(b.platform)
                                BotAvatar(model, hostId, b.avatar, bot = b.id, name = b.name)
                                RowWords(b.name, whereItLives(b, p), b.words, b.state.tint(Trek.colors))
                                Chevron()
                            }
                        }
                    }
                }
            }
        }
        if (list != null) section {
            link("Add a bot…", "One of Trek's own, or from Telegram, MausBot, Manus, an API", R.drawable.ic_plus, tag = "add-bot") {
                nav.push(place(Places.ADD_BOT, hostId))
            }
        }
    }
    removing?.let { b ->
        Confirm(
            "Remove ${b.name}?",
            if (b.platform == "trek") "Its threads stay, as any thread." else "Trek forgets it and its key. It stays where it lives.",
            "Remove", { removing = null },
        ) {
            state.startOrSay(model, "remove-${b.id}") {
                state.act(BotAction.Remove(b.id))
                model.show("Removed ${b.name}")
            }
        }
    }
}

/** "Telegram · @trek_home_bot"; one of Trek's own says only what it does. */
internal fun whereItLives(bot: BotRow, platform: BotPlatform?): String =
    listOf(platform?.takeIf { !it.isTrek }?.name, bot.detail).filter { !it.isNullOrEmpty() }.joinToString(" · ")

@Composable
private fun androidx.compose.foundation.layout.RowScope.RowWords(name: String, line: String?, words: String, tint: androidx.compose.ui.graphics.Color) {
    val c = Trek.colors
    Spacer(Modifier.width(12.dp))
    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
        Text(name, style = TrekType.body, color = c.text)
        if (!line.isNullOrEmpty()) Text(line, style = TrekType.footnote, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (words.isNotEmpty()) StateLine(words, tint)
    }
}

/** One bot's page: how it stands, on or off, its key again, take over, remove. */
@Composable
fun BotPage(model: AppModel, nav: Nav, hostId: String, botId: String) {
    val host = hostOf(model, hostId)
    val state = remember(hostId) { model.integrations(hostId) }
    val asked by state.bots.collectAsStateWithLifecycle()
    val doing by state.doing.collectAsStateWithLifecycle()
    var key by remember { mutableStateOf("") }
    val busy = doing["bot-$botId"]?.busy == true || doing["remove-$botId"]?.busy == true
    var removing by remember { mutableStateOf(false) }
    val list = asked.value
    val bot = list?.bots?.firstOrNull { it.id == botId }
    if (host == null) return FormPage("Bot", nav::pop) {}
    val takes = model.takesSecrets(hostId)
    // Answers keep arriving while the page is open.
    WhileShown(hostId) {
        while (true) {
            if (state.doing.value["bot-$botId"]?.busy != true && state.doing.value["remove-$botId"]?.busy != true) state.loadBots()
            delay(5_000)
        }
    }
    DisposableEffect(Unit) { onDispose { key = "" } }

    /** `name`: Remove has its own, so one confirmed while another is under way still goes. */
    fun act(action: BotAction, name: String = "bot-$botId", then: () -> Unit = {}) = state.startOrSay(model, name) {
        state.act(action)
        then()
    }

    FormPage(bot?.name ?: "Bot", nav::pop) {
        if (bot == null) {
            if (list != null) section { words("This bot isn't on ${host.name} any more.") }
            return@FormPage
        }
        val platform = list.platform(bot.platform)
        section {
            row("who", 82.dp) {
                BotAvatar(model, hostId, bot.avatar, bot = bot.id, name = bot.name, size = 52.dp, modifier = Modifier.padding(vertical = 3.5.dp))
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f).padding(vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    val c = Trek.colors
                    Text(bot.name, style = TrekType.title3, color = c.label)
                    Text(if (platform?.isTrek == true) "One of Trek's own" else "On ${platform?.name ?: bot.platform}", style = TrekType.footnote, color = c.muted)
                    if (!bot.detail.isNullOrEmpty()) Prose(bot.detail, style = TrekType.footnote, color = c.muted)
                }
            }
        }
        section("Status", key = "status") {
            row("state", 29.dp) {
                StateLine(bot.words.ifEmpty { "Ready" }, bot.state.tint(Trek.colors), modifier = Modifier.weight(1f))
                if (bot.busy == true || busy) Spinner()
            }
            if (bot.can_pause == true) toggle(
                "On", bot.on, if (bot.on) null else "Paused: Trek doesn't read it or run its schedule", R.drawable.ic_power,
                enabled = !busy && bot.busy != true, tint = { Trek.colors.done }, key = "on", tag = "bot-on",
            ) { act(if (it) BotAction.Resume(bot.id) else BotAction.Pause(bot.id)) }
            if (bot.can_take_over == true) row("take-over", AfterTile, { act(BotAction.TakeOver(bot.id)) }, enabled = !busy, tag = "take-over", closesAtText = true) {
                SettingsLabel("Take over", "Make Trek the one that reads its messages", TrekSymbol.retry, enabled = !busy)
            }
        }
        if (!bot.answer.isNullOrEmpty()) section("Latest answer", key = "latest") {
            row("answer") {
                SelectionContainer { Text(bot.answer, style = TrekType.body, color = Trek.colors.label, modifier = Modifier.testTag("bot-latest-answer")) }
            }
        }
        if (bot.state == BotState.needs_key && platform != null) section("Its key", secretsLine(host, takes), key = "its-key") {
            field(platform.credential ?: "Key", key, "key", secret = true, tag = "bot-key") { key = it }
            action("Save to ${host.name}", enabled = key.isNotBlank() && !busy && takes, tag = "save-key") {
                val secret = key.trim()
                key = ""
                act(BotAction.SetKey(bot.id, secret)) { model.show("Saved on ${host.name}") }
            }
            pairAgain(takes) { nav.push(Screen.ScanAgain(host.name)) }
            platform.credential_page?.let { webLink("Get one", it) }
        }
        if (bot.state == BotState.signed_out && platform != null) section(footer = "Its chats stay; the bots take the new sign-in.", key = "sign-in") {
            link("Connect ${platform.name} again", icon = R.drawable.ic_link) { nav.push(place(Places.CONNECT_BOT, hostId, platform.key)) }
        }
        section(key = "remove") { action("Remove bot", destructive = true, tag = "remove-bot") { removing = true } }
    }
    if (removing && bot != null) Confirm("Remove ${bot.name}?", null, "Remove", { removing = false }) { act(BotAction.Remove(bot.id), "remove-$botId") { nav.close(place(Places.BOT, hostId, botId)) } }
}

private const val TURN_OFF = "turn-off-muse"

/**
 * Muse's page in Bots: how its use of Trek stands on the computer, what it may do there and what
 * it did lately, a way to Muse itself, and Turn off. Muse's chat isn't shown here: Open Muse
 * leaves Trek. Turning it on and letting it do more are done on the computer.
 */
@Composable
fun MusePage(model: AppModel, nav: Nav, hostId: String) {
    val host = hostOf(model, hostId)
    val state = remember(hostId) { model.integrations(hostId) }
    val asked by state.bots.collectAsStateWithLifecycle()
    val doing by state.doing.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val turningOff = doing[TURN_OFF]?.busy == true
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    val muse = asked.value?.muse
    if (host == null) return FormPage("Muse", nav::pop) {}
    // What it does shows as it does it.
    WhileShown(hostId, muse?.state == MuseState.connecting) {
        while (true) {
            if (state.doing.value[TURN_OFF]?.busy != true) state.loadBots()
            now = System.currentTimeMillis()
            delay(if (muse?.state == MuseState.connecting) 2_000 else 5_000)
        }
    }
    FormPage(muse?.name ?: "Muse", nav::pop) {
        if (muse == null) {
            if (asked.value != null) section { words("Muse isn't on ${host.name} any more.") }
            return@FormPage
        }
        section {
            row("who", 33.dp) {
                BotAvatar(model, hostId, muse.avatar, bot = muse.id, name = muse.name, size = 52.dp, modifier = Modifier.padding(vertical = 3.5.dp))
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f).padding(vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(5.dp)) {
                    Text(muse.name, style = TrekType.title3, color = Trek.colors.label)
                    StateLine(muse.words, muse.state.tint(Trek.colors))
                }
            }
            row("open", AfterTile, { openUrl(context, MuseRow.PAGE) }, tag = "muse-open", closesAtText = true) { SettingsLabel("Open Muse", icon = R.drawable.ic_arrow_up_forward_app) }
        }
        section("Muse may", muse.changedOn(host.name)) {
            words(muse.mayHere, color = { Trek.colors.label }, tag = "muse-may")
            if (muse.state != MuseState.off) action("Turn off", destructive = true, busy = turningOff, tag = "muse-turn-off") {
                state.startOrSay(model, TURN_OFF) { state.act(BotAction.TurnOff(muse.id)) }
            }
        }
        if (muse.state != MuseState.off) section("In these projects") {
            if (muse.projects.isEmpty()) words("None yet")
            muse.projects.forEachIndexed { i, p -> row("project-$i", AfterTile, closesAtText = true) { SettingsLabel(p.name, icon = TrekSymbol.folder) } }
        }
        if (muse.activity.isNotEmpty()) section("Activity") {
            muse.activity.forEachIndexed { i, note ->
                row("note-$i") {
                    Column(Modifier.weight(1f).semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(3.dp)) {
                        // As it is: a thread's title in it may be Muse's words, or someone's it read.
                        Text(note.text, style = TrekType.subheadline, color = if (note.failed == true) Trek.colors.failed else Trek.colors.text)
                        Text(ago(note.at, now), style = TrekType.footnote, color = Trek.colors.muted)
                    }
                }
            }
        }
    }
}

/** "just now", "4m ago", "3h ago", "2d ago". */
internal fun ago(ms: Long, now: Long): String {
    val s = maxOf(0, (now - ms) / 1000)
    return when {
        s < 60 -> "just now"
        s < 3600 -> "${s / 60}m ago"
        s < 86400 -> "${s / 3600}h ago"
        else -> "${s / 86400}d ago"
    }
}
