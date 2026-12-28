package dev.trek.mobile.ui.integrations

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.*
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.*
import dev.trek.mobile.ui.*
import dev.trek.mobile.ui.form.Confirm
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import dev.trek.mobile.ui.TrekSymbol
import kotlinx.coroutines.launch

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun BotSheet(model: AppModel, nav: Nav, host: HostUi, bot: BotRow, close: () -> Unit, removed: () -> Unit = {}) {
    val id = host.hostId
    val state = model.integrations(id)
    val c = Trek.colors
    var details by remember(id, bot.id) { mutableStateOf<BotDetails?>(null) }
    var failure by remember { mutableStateOf<String?>(null) }
    var retry by remember { mutableIntStateOf(0) }
    var more by rememberSaveable { mutableStateOf(false) }
    // What's open over its page, the last one in front: "edit", "memory", "note" (a new one) or
    // "note:<id>". Each has a number of its own, so one opened again starts afresh.
    var steps by rememberSaveable { mutableStateOf(emptyList<String>()) }
    var opened by rememberSaveable { mutableIntStateOf(0) }
    fun go(step: String) { opened += 1; steps = steps + "$opened $step" }
    fun back(from: String) { if (steps.lastOrNull() == from) steps = steps.dropLast(1) }
    // Counts the changes made here, so a page asked for before one doesn't undo it.
    var changes by remember { mutableIntStateOf(0) }
    fun changed(page: BotDetails) { changes += 1; details = page }
    var told by rememberSaveable { mutableStateOf(false) }
    var removing by remember { mutableStateOf(false) }
    val list by state.bots.collectAsStateWithLifecycle()
    val platform = list.value?.platform(bot.platform)
    val now = System.currentTimeMillis()
    LaunchedEffect(id, bot.id, host.connected, bot.state, retry) {
        failure = null
        val before = changes
        try {
            val reply = model.ask(id, ReadBotPage(bot.id)).read<BotDetails>()
            if (reply.bot_id != bot.id) throw RequestFailed("The computer answered for another bot.")
            if (before == changes) details = reply
        } catch (e: RequestFailed) { failure = e.message }
    }
    val large = TrekType.scale >= 1.35f
    val portrait = when {
        large -> 84
        bot.platform == "trek" -> 100
        else -> 116
    }
    // A form isn't swiped away with what was typed in it: Back leaves it first.
    val mayHide = remember { { value: SheetValue -> value != SheetValue.Hidden || steps.isEmpty() || steps.last().endsWith(" memory") } }
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true, confirmValueChange = mayHide)
    val scope = rememberCoroutineScope()
    ModalBottomSheet(onDismissRequest = close, sheetState = sheet,
        containerColor = c.window, contentColor = c.text, dragHandle = null,
        // Back is taken below: a step back in the sheet, before it closes.
        properties = ModalBottomSheetProperties(shouldDismissOnBackPress = false),
        shape = RoundedCornerShape(topStart = 36.dp, topEnd = 36.dp)) {
        BackHandler {
            if (steps.isNotEmpty()) steps = steps.dropLast(1)
            else scope.launch { sheet.hide() }.invokeOnCompletion { if (!sheet.isVisible) close() }
        }
        Box(Modifier.fillMaxWidth().fillMaxHeight(.93f).imePadding()) { SheetPages(steps.lastOrNull()) { step ->
        if (step != null) {
            BotSheetStep(model, host, bot, step.substringAfter(' '), details, failure, { retry++ }, { go(it) }, { back(step) }, { changed(it) })
        } else Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = 12.dp),
            horizontalAlignment = Alignment.CenterHorizontally) {
            Box(Modifier.fillMaxWidth()) {
                Box(Modifier.align(Alignment.TopCenter).padding(top = 6.dp).size(36.dp, 4.dp)
                    .background(c.text.copy(alpha = .26f), CircleShape))
                GlassCircle(R.drawable.ic_xmark, "Close", close, Modifier.padding(top = 15.dp))
                if (details?.edit?.let { it.fixed == null } == true)
                    BotWord("Edit", { go("edit") }, Modifier.align(Alignment.TopEnd).padding(top = 13.dp).testTag("edit-bot"))
                Box(Modifier.align(Alignment.TopCenter).padding(top = if (large || bot.platform != "trek") 64.dp else 26.dp)
                    .botGround(portrait * 1.1f).alpha(if (bot.on) 1f else .5f)) {
                    Character(model, id, bot, portrait, true)
                }
            }
            Text(bot.name, Modifier.padding(horizontal = 12.dp).padding(top = 7.dp, bottom = 3.dp),
                style = TrekType.inter(28f, FontWeight.Bold), textAlign = TextAlign.Center)
            BotLine(bot, now, center = true, standing = true)
            Text(listOfNotNull(if (bot.platform == "trek") bot.detail else "On ${platform?.name ?: bot.platform}",
                if (bot.platform == "trek") "one of Trek’s own" else bot.detail).joinToString(" · "),
                modifier = Modifier.padding(top = 3.dp), style = TrekType.footnote, color = c.muted, textAlign = TextAlign.Center)
            Spacer(Modifier.height(26.dp))
            failure?.let {
                Text(it, color = c.danger)
                GlassWord("Try again", { retry++ })
            }
            val page = details
            if (page == null && failure == null) Text("Asking ${host.name}…", color = c.muted)
            if (bot.state == BotState.needs_key && platform != null) {
                var secret by remember(bot.id) { mutableStateOf("") }
                val takes = model.takesSecrets(id)
                val doing by state.doing.collectAsStateWithLifecycle()
                val context = androidx.compose.ui.platform.LocalContext.current
                Column(Modifier.fillMaxWidth().background(c.surface, RoundedCornerShape(16.dp)).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    val label = platform.credential ?: "Key"
                    Text(label, style = TrekType.inter(15f, FontWeight.SemiBold))
                    dev.trek.mobile.ui.form.FormField(label, secret, { secret = it },
                        Modifier.background(c.border, RoundedCornerShape(12.dp)).heightIn(min = 44.dp).padding(12.dp),
                        secret = true, tag = "bot-key")
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Button({
                            val value = secret.trim()
                            secret = ""
                            state.startOrSay(model, "bot-${bot.id}") {
                                state.act(BotAction.SetKey(bot.id, value))
                                model.show("Saved on ${host.name}")
                            }
                        }, Modifier.weight(1f), contentPadding = PaddingValues(horizontal = 12.dp),
                            colors = ButtonDefaults.buttonColors(containerColor = c.text, contentColor = c.window),
                            enabled = takes && secret.isNotBlank() && doing["bot-${bot.id}"]?.busy != true) {
                            Text("Save to ${host.name}", style = TrekType.subheadline)
                        }
                        platform.credential_page?.let { url ->
                            TextButton({ dev.trek.mobile.ui.form.openUrl(context, url) }, contentPadding = PaddingValues(0.dp)) {
                                Text("Get one", style = TrekType.inter(15f, FontWeight.Medium), color = c.text)
                            }
                        }
                    }
                    Text(secretsLine(host, takes), color = c.muted, style = TrekType.footnote)
                    if (!takes) TextButton({ close(); nav.push(Screen.ScanAgain(host.name)) }) { Text("Pair again") }
                }
                Spacer(Modifier.height(20.dp))
            }
            if (page != null) {
                if (page.threads.isNotEmpty() || page.did.isNotEmpty()) {
                    Column(Modifier.padding(horizontal = 4.dp)) {
                        Text("What it did", Modifier.fillMaxWidth().padding(bottom = 4.dp), style = TrekType.inter(13f, FontWeight.SemiBold), color = c.muted)
                        for (t in page.threads.take(if (more) Int.MAX_VALUE else 3)) {
                            val working = bot.state == BotState.working && t.thread_id == (bot.about_thread_id ?: bot.thread_id)
                            Row(Modifier.fillMaxWidth().clickable {
                                close()
                                nav.push(Screen.Thread("$id:${t.thread_id}", plain = true))
                            }.padding(vertical = 7.dp).heightIn(min = 44.dp), verticalAlignment = Alignment.CenterVertically) {
                                Column(Modifier.weight(1f).padding(end = 6.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                    Text(t.title, style = TrekType.inter(15f, FontWeight.Medium))
                                    val word = if (working) "Working" else if (t.failed) "Stopped" else "Finished"
                                    Text(buildAnnotatedString {
                                        withStyle(SpanStyle(color = if (working) c.working else if (t.failed) c.failed else c.muted)) { append(word) }
                                        (if (working) bot.doing else t.words)?.let { append(" · $it") }
                                    }, style = TrekType.footnote, color = c.muted)
                                }
                                Text(botTime(t.at, now), style = TrekType.footnote, color = c.muted)
                                Icon(painterResource(R.drawable.ic_chevron_right), null, Modifier.padding(start = 8.dp).size(14.dp), tint = c.muted)
                            }
                            HorizontalDivider(thickness = .5.dp, color = c.border.copy(alpha = .6f))
                        }
                        if (page.threads.isEmpty()) for (did in page.did.take(if (more) Int.MAX_VALUE else 3)) {
                            Row(Modifier.fillMaxWidth().padding(vertical = 11.dp)) {
                                Text(did.text, Modifier.weight(1f), style = TrekType.subheadline, color = if (did.failed) c.failed else c.text)
                                Text(botTime(did.at, now), style = TrekType.footnote, color = c.muted)
                            }
                            HorizontalDivider(thickness = .5.dp, color = c.border.copy(alpha = .6f))
                        }
                        val count = maxOf(page.threads.size, page.did.size)
                        if (!more && count > 3) Text("See all $count", Modifier.fillMaxWidth().clickable { more = true }.padding(vertical = 13.dp), style = TrekType.inter(15f, FontWeight.Medium))
                    }
                }
                if (bot.platform == "trek") Column(Modifier.fillMaxWidth().padding(top = 22.dp).background(c.surface, RoundedCornerShape(16.dp)).border(.5.dp, c.border, RoundedCornerShape(16.dp)).padding(horizontal = 16.dp, vertical = 8.dp)) {
                    @Composable fun info(label: String, value: String, opens: Boolean = false) {
                        Row(Modifier.fillMaxWidth().heightIn(min = if (opens) 48.dp else 0.dp).padding(vertical = 7.dp), verticalAlignment = Alignment.CenterVertically) {
                            if (large) Column(Modifier.weight(1f)) {
                                Text(label, style = TrekType.subheadline, color = c.muted)
                                Text(value, style = TrekType.subheadline)
                            } else {
                                Text(label, Modifier.width(104.dp), style = TrekType.subheadline, color = c.muted)
                                Text(value, Modifier.weight(1f), style = TrekType.subheadline)
                            }
                            if (opens) Icon(painterResource(R.drawable.ic_chevron_right), null, Modifier.size(14.dp), tint = c.muted.copy(alpha = .7f))
                        }
                    }
                    val schedule = page.schedule?.ifBlank { null } ?: bot.schedule
                    info("Runs", schedule?.replaceFirstChar { it.uppercase() }?.plus(
                        if (!bot.on) " · not while paused" else (page.next_run ?: bot.next_run)?.let {
                            val date = java.time.Instant.ofEpochMilli(it).atZone(java.time.ZoneId.systemDefault())
                            val pattern = if (schedule.startsWith(date.dayOfWeek.name.take(3), true)) "MMM d" else "EEE h:mm a"
                            " · next " + date.format(java.time.format.DateTimeFormatter.ofPattern(pattern, java.util.Locale.US))
                        }.orEmpty()) ?: "When you ask")
                    page.may?.let { may ->
                        if (may.starts.isNotEmpty()) info("Starts on", may.starts.joinToString(", "))
                        info("Asks", may.words.ifBlank { may.level })
                        info("Uses", may.uses.joinToString(" and ").ifBlank { "Nothing but the computer" })
                    }
                    val remembers = page.memory.isNotEmpty() || page.edit != null
                    Box(if (remembers) Modifier.testTag("remembers").clickable { go("memory") } else Modifier) {
                        info("Remembers", when (page.memory.size) { 0 -> "Nothing yet"; 1 -> "1 thing"; else -> "${page.memory.size} things" }, opens = remembers)
                    }
                }
                page.edit?.fixed?.let { Text(it, Modifier.fillMaxWidth().padding(horizontal = 16.dp).padding(top = 10.dp), style = TrekType.footnote, color = c.muted) }
                if (bot.platform == "trek") Text(if (page.edit == null) "Changed on ${host.name}." else "What it asks and uses is changed on ${host.name}.", Modifier.fillMaxWidth().padding(horizontal = 16.dp).padding(top = 10.dp), style = TrekType.footnote, color = c.muted)
                if (page.routine.isNotBlank() || page.instructions.isNotBlank()) {
                    Row(Modifier.fillMaxWidth().clickable { told = !told }.padding(horizontal = 16.dp).padding(top = 4.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        Text("What it was told", style = TrekType.inter(13f, FontWeight.Medium))
                        Icon(painterResource(if (told) R.drawable.ic_chevron_down else R.drawable.ic_chevron_right),
                            null, Modifier.padding(start = 3.dp).size(11.dp), tint = c.muted)
                    }
                    if (told) Text(listOf(page.routine, page.instructions).filter(String::isNotBlank).joinToString("\n\n"), style = TrekType.body)
                }
            }
            Spacer(Modifier.height(18.dp))
            if (bot.state == BotState.signed_out || bot.can_take_over == true) {
                QuietButton(when (bot.state) {
                    BotState.signed_out -> "Sign in"
                    else -> "Take over"
                }, {
                    close()
                    if (bot.state == BotState.signed_out) nav.push(place(Places.CONNECT_BOT, id, bot.platform))
                    else state.startOrSay(model, "bot-${bot.id}") { state.act(BotAction.TakeOver(bot.id)) }
                })
            }
            if (bot.can_pause == true) Row(Modifier.fillMaxWidth().clip(CircleShape).background(if (c.dark) c.glassTint else c.text.copy(alpha = .06f)).border(.5.dp, c.glassRim, CircleShape).clickable {
                state.startOrSay(model, "bot-${bot.id}") { state.act(if (bot.on) BotAction.Pause(bot.id) else BotAction.Resume(bot.id)) }
            }.padding(14.dp), horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
                if (bot.on) Row(horizontalArrangement = Arrangement.spacedBy(3.dp)) {
                    repeat(2) { Box(Modifier.size(5.dp, 15.dp).background(c.text, RoundedCornerShape(1.dp))) }
                } else Icon(painterResource(TrekSymbol.play), null, Modifier.size(15.dp), tint = c.text)
                Text(if (bot.on) "  Pause" else "  Resume", style = TrekType.body, color = c.text)
            }
            TextButton({ removing = true }, Modifier.testTag("remove-bot")) {
                Text("Remove bot", style = TrekType.inter(15f, FontWeight.Medium), color = c.failed)
            }
            if (list.value?.bots?.size == 1 && list.value?.muse == null) TextButton({ close(); nav.push(place(Places.BOT_NEW, id)) }) {
                Text("+ New bot", color = c.text)
            }
            if (removing) Confirm("Remove ${bot.name}?", "Its threads stay, as any thread.", "Remove", { removing = false }) {
                removing = false
                state.startOrSay(model, "remove-${bot.id}") { state.act(BotAction.Remove(bot.id)); close(); removed() }
            }
        } } }
    }
}
