package dev.trek.mobile.ui.integrations

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.*
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.*
import dev.trek.mobile.proto.*
import dev.trek.mobile.ui.*
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

internal fun botSchedule(kind: Int, day: Int, time: String, hours: Int): String = when (kind) {
    1 -> "daily $time"
    2 -> "weekdays $time"
    3 -> listOf("mondays","tuesdays","wednesdays","thursdays","fridays","saturdays","sundays")[day] + " $time"
    4 -> "every ${hours.coerceIn(1,24)}h"
    else -> ""
}

@Composable
internal fun NewBot(model: AppModel, nav: Nav, id: String) {
    val state = model.integrations(id)
    val asked by state.bots.collectAsStateWithLifecycle()
    val host = hostOf(model, id) ?: return
    LaunchedEffect(id, host.connected) { if (asked.value == null) state.loadBots() }
    val c = Trek.colors
    val ctx = LocalContext.current
    Column(Modifier.fillMaxSize().background(c.window).statusBarsPadding().navigationBarsPadding().imePadding()) {
        Box(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp)) {
            GlassCircle(R.drawable.ic_chevron_left, "Back", nav::pop)
            Text("New bot", Modifier.align(Alignment.Center), style = TrekType.headline, color = c.text)
        }
        val list = asked.value
        if (list == null || list.roles.isEmpty()) {
            Text(asked.failure ?: if (list == null) "Asking ${host.name}…" else "No starting roles are available on ${host.name}.", color = c.muted)
            return@Column
        }
        var roleKey by rememberSaveable { mutableStateOf(list.roles.first().key) }
        val role = list.roles.firstOrNull { it.key == roleKey } ?: list.roles.first()
        var name by rememberSaveable(roleKey) { mutableStateOf(role.name) }
        var about by rememberSaveable(roleKey) { mutableStateOf(if (role.key == "own") "" else role.blurb) }
        var instructions by rememberSaveable(roleKey) { mutableStateOf(role.instructions.orEmpty()) }
        var agent by rememberSaveable { mutableStateOf(list.agents.firstOrNull()?.key) }
        var routine by rememberSaveable { mutableStateOf("") }
        var kind by rememberSaveable { mutableIntStateOf(0) }
        var day by rememberSaveable { mutableIntStateOf(0) }
        var time by rememberSaveable { mutableStateOf("09:00") }
        var hours by rememberSaveable { mutableIntStateOf(4) }
        val schedule = botSchedule(kind, day, time, hours)
        val doing by state.doing.collectAsStateWithLifecycle()
        val task = "make-bot-$id"
        val shape = RoundedCornerShape(14.dp)
        val heading = TrekType.inter(13f, FontWeight.SemiBold)
        @Composable fun field(value: String, label: String, big: Boolean = false, subtitle: Boolean = false, set: (String) -> Unit) {
            val style = if (big) TrekType.inter(22f, FontWeight.Bold) else TrekType.subheadline
            val frame = if (big || subtitle) Modifier.padding(horizontal = 24.dp)
                else Modifier.background(c.surface, shape).border(.5.dp, c.border, shape).padding(14.dp)
            BasicTextField(value, set, Modifier.fillMaxWidth().then(frame), minLines = if (big || subtitle) 1 else 3,
                textStyle = style.copy(color = if (subtitle) c.muted else c.text, textAlign = if (big || subtitle) TextAlign.Center else TextAlign.Start),
                cursorBrush = SolidColor(c.text), singleLine = big, decorationBox = { field ->
                    if (value.isEmpty()) Text(label, color = c.muted, style = style)
                    field()
                })
        }
        @Composable fun choose(title: String, options: List<String>, label: String? = null, pick: (Int) -> Unit) {
            var open by remember { mutableStateOf(false) }
            Box {
                Row(Modifier.fillMaxWidth().clip(shape).background(c.surface).border(.5.dp, c.border, shape)
                    .clickable { open = true }.heightIn(min = if (label == null) 44.dp else 48.dp).padding(horizontal = 16.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    if (label != null) Text(label, Modifier.weight(1f), style = TrekType.subheadline, color = c.text)
                    Text(title, Modifier.weight(2f, fill = label != null), style = TrekType.subheadline, color = c.text,
                        textAlign = if (label != null) TextAlign.End else TextAlign.Start)
                    Icon(painterResource(R.drawable.ic_chevron_up_chevron_down), null, Modifier.size(14.dp), tint = c.text)
                }
                DropdownMenu(open, { open = false }) {
                    options.forEachIndexed { i, option -> DropdownMenuItem({ Text(option) }, { open = false; pick(i) }) }
                }
            }
        }
        Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(top = 8.dp, bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(24.dp)) {
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Box(Modifier.padding(bottom = 6.dp).botGround(114f)) {
                    Character(model, id, BotRow(role.key, role.title, "trek", on = true, look = BotLook.forRole(role.pal)), 104, true)
                }
                field(name, "Name", true) { name = it }
                field(about, "What it’s for", subtitle = true) { about = it }
            }
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Start from", color = c.muted, style = heading)
                list.roles.chunked(if (TrekType.scale > 1.3f) 1 else 2).forEach { pair ->
                    Row(Modifier.height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        for (r in pair) Column(Modifier.weight(1f).fillMaxHeight().background(c.surface, shape)
                            .border(if (r == role) 1.5.dp else .5.dp, if (r == role) c.text else c.border, shape)
                            .clip(shape).clickable { roleKey = r.key }.heightIn(min = 64.dp).padding(horizontal = 14.dp, vertical = 12.dp),
                            verticalArrangement = Arrangement.spacedBy(3.dp)) {
                            Text(r.title, style = TrekType.inter(15f, FontWeight.SemiBold), color = c.text)
                            Text(r.blurb, style = TrekType.footnote, color = c.muted)
                        }
                    }
                }
            }
            if (!role.isStudyPartner) Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("What it should do", color = c.muted, style = heading)
                field(instructions, "Instructions") { instructions = it }
            }
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Runs", color = c.muted, style = heading)
                val kinds = listOf("When I ask", "Every day", "On weekdays", "Once a week", "Every few hours")
                choose(kinds[kind], kinds) { kind = it }
                if (kind == 3) {
                    val days = listOf("Monday","Tuesday","Wednesday","Thursday","Friday","Saturday","Sunday")
                    choose(days[day], days) { day = it }
                }
                if (kind in 1..3) QuietButton(time, {
                    android.app.TimePickerDialog(ctx, { _, h, m -> time = "%02d:%02d".format(java.util.Locale.US, h, m) },
                        time.take(2).toInt(), time.takeLast(2).toInt(), true).show()
                })
                if (kind != 0) field(routine, "What to do when it runs") { routine = it }
                if (kind == 4) choose("Every ${hours}h", (1..24).map { "Every ${it}h" }) { hours = it + 1 }
                Text(if (kind == 0 && role.isStudyPartner) "Its guide and the study folder are set up on ${host.name}, with its daily review on a schedule unless you pick one."
                    else if (kind == 0) "It works when you message it. A schedule can be added on ${host.name} later."
                    else "${schedule.replaceFirstChar { it.uppercase() }}, by ${host.name}’s clock.", Modifier.padding(horizontal = 16.dp), color = c.muted, style = TrekType.footnote)
            }
            if (list.agents.isNotEmpty()) choose(list.agents.firstOrNull { it.key == agent }?.name.orEmpty(),
                list.agents.map { it.name }, label = "Runs on") { agent = list.agents[it].key }
            InkButton("Make ${name.ifBlank { "bot" }}", {
                val hire = BotHire(role.key, name.trim(), if (about == role.blurb && role.key != "own") role.title else about.trim(), instructions, agent, schedule,
                    if (schedule.isEmpty()) "" else routine, role.pal)
                state.start(task) {
                    val result = state.hire(hire)
                    val made = result.bots.singleOrNull { b -> list.bots.none { it.id == b.id } && b.name == hire.name }
                    if (nav.isOpen(place(Places.BOT_NEW, id))) {
                        nav.pop()
                        if (made != null) nav.push(place(Places.BOT_CHAT, id, made.id))
                    }
                }
            }, Modifier.fillMaxWidth(), enabled = name.isNotBlank() && doing[task]?.busy != true && host.connected)
            doing[task]?.error?.let { Text(it, color = c.failed) }
            QuietButton("Add one you already have", { nav.push(place(Places.ADD_BOT, id)) })
        }
    }
}
