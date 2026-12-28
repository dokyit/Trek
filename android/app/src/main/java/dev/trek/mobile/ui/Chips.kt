package dev.trek.mobile.ui

import androidx.compose.ui.res.painterResource
import androidx.compose.material3.Icon
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.layout.SubcomposeLayout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.offset
import androidx.fragment.app.FragmentActivity
import dev.trek.mobile.R
import dev.trek.mobile.proto.Access
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.Consult
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.effortLabel
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import dev.trek.mobile.ui.theme.activity
import kotlinx.coroutines.launch

/**
 * Over the composer, as on the iPhone and the computer: the model, how freely the agent acts, Plan
 * mode and Consult. Each change goes to the computer at once; Consult rides with the next message.
 */
@Composable
fun ThreadChips(
    thread: ThreadSummary,
    agents: List<AgentOption>,
    fullAccessAllowed: Boolean,
    canConsult: Boolean,
    consult: Consult,
    onConsult: (Consult) -> Unit,
    onPrefs: (ClientMessage.SetPrefs) -> Unit,
    onNotice: (String) -> Unit,
    /** Threads on this phone have no folder, tools or plan mode of their own. */
    onPhone: Boolean = false,
    /** The computer serves fast mode. */
    servesFast: Boolean = false,
) {
    val c = Trek.colors
    var modelOpen by remember { mutableStateOf(false) }
    var consultOpen by remember { mutableStateOf(false) }
    val agent = agents.firstOrNull { it.key == thread.agent.key }
    val modelName = thread.model_label?.ifEmpty { null }
        ?: agent?.models?.firstOrNull { it.id == thread.model }?.label?.ifEmpty { null }
        ?: thread.agent.name.ifEmpty { "Model" }
    // The effort in muted words, as the iPhone's chip has it whenever the thread has one.
    val effort = thread.effort?.let(::effortLabel)
    val access = Access.of(thread.access)
    /** The chips at [words], as the iPhone's `ThreadSettingsBar.row(words:)`: 4 all labelled, 3 Plan an
     *  icon, 2 access's short name too ("Accept edits"), 1 the effort left out too, 0 access an icon
     *  (the effort back). */
    @Composable
    fun row(words: Int) {
        Chip("Model: $modelName${effort?.let { ", $it effort" } ?: ""}", "chip-model", onClick = { modelOpen = true }) {
            AgentLogo(thread.agent.logo ?: thread.agent.key, 15.dp)
            ChipWords(modelName)
            if (effort != null && words != 1) Text(effort, style = ChipStyle, color = c.muted, maxLines = 1)
            Icon(painterResource(R.drawable.ic_chevron_down), null, tint = c.muted, modifier = Modifier.size(sym(9f)))
        }
        if (!onPhone) AccessChip(
            access, if (words >= 3) access.label else if (words >= 1) access.short else null,
            fullAccessAllowed, thread.agent.name.ifEmpty { "The agent" }, onNotice,
        ) {
            onPrefs(ClientMessage.SetPrefs("", access = it.wire))
        }
        if (!onPhone) Chip(
            if (thread.plan) "Plan mode on" else "Plan mode off", "chip-plan", selected = thread.plan,
            onClick = { onPrefs(ClientMessage.SetPrefs("", plan = !thread.plan)) },
        ) {
            Icon(painterResource(TrekSymbol.planSemibold), null, tint = if (thread.plan) c.plan else c.muted, modifier = Modifier.requiredSize(sym(12f)))
            if (words >= 4) ChipWords("Plan")
        }
        if (canConsult) {
            val on = consult.with.isNotEmpty()
            Chip(if (on) "Consult: on" else "Consult", "chip-consult", selected = on, onClick = { consultOpen = true }) {
                Icon(painterResource(TrekSymbol.consultSemibold), null, tint = if (on) c.accent else c.muted, modifier = Modifier.requiredSize(sym(12f)))
            }
        }
    }
    // The row scrolls, and a scroll clips: it reaches past its room so the chips' shadows aren't cut.
    BoxWithConstraints(Modifier.bleed(ChipBleedX, ChipBleedY).fillMaxWidth()) {
        // All of them in the width, never cut off at the screen's edge: the words go from the plan
        // chip, then the access chip, then the effort, before the row has to scroll.
        val room = maxWidth - (ChipBleedX + 2.dp) * 2
        FirstThatFits(
            levels = 5, room = room,
            modifier = Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = ChipBleedX + 2.dp, vertical = ChipBleedY),
        ) { level ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) { row(4 - level) }
        }
    }
    if (modelOpen) ModelPickerSheet(
        agents, thread.agent.key, thread.model, thread.effort,
        onModel = { a, m -> onPrefs(ClientMessage.SetPrefs("", agent = a.takeIf { it != thread.agent.key }, model = m)) },
        onEffort = { onPrefs(ClientMessage.SetPrefs("", effort = it)) }, onDismiss = { modelOpen = false },
        // With a move to another agent waiting, the next message is that agent's.
        fast = thread.fast, onFast = if (servesFast && thread.pending_switch == null) { on -> onPrefs(ClientMessage.SetPrefs("", fast = on)) } else null,
    )
    if (consultOpen) ConsultSheet(agents, consult, onConsult, onDismiss = { consultOpen = false })
}

/**
 * The first of [levels] contents that fits in [room] (as SwiftUI's `ViewThatFits`), else the last.
 * Each is tried unseen; only the one picked is drawn, and read by TalkBack.
 */
@Composable
private fun FirstThatFits(levels: Int, room: Dp, modifier: Modifier = Modifier, content: @Composable (Int) -> Unit) {
    SubcomposeLayout(modifier) { cons ->
        val loose = Constraints(maxHeight = cons.maxHeight)
        val fits = room.roundToPx()
        val pick = (0 until levels - 1).firstOrNull { level ->
            subcompose("try-$level") { Box(Modifier.clearAndSetSemantics {}) { content(level) } }
                .maxOfOrNull { it.measure(loose).width }.let { it == null || it <= fits }
        } ?: (levels - 1)
        val shown = subcompose("shown") { content(pick) }.map { it.measure(cons.copy(minWidth = 0)) }
        val w = shown.maxOfOrNull { it.width } ?: 0
        val h = shown.maxOfOrNull { it.height } ?: 0
        layout(w.coerceAtLeast(cons.minWidth), h) { shown.forEach { it.place(0, 0) } }
    }
}

/** Asked for each time: a theme changes the font. */
private val ChipStyle get() = TrekType.inter(13f, FontWeight.Medium)

@Composable
private fun ChipWords(text: String) =
    Text(text, style = ChipStyle, color = Trek.colors.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 150.dp))

private val ChipBleedX = 14.dp
private val ChipBleedY = 10.dp

/** Draws [x] and [y] past the room the layout gives, without taking more. */
private fun Modifier.bleed(x: Dp, y: Dp) = layout { m, cons ->
    val bx = x.roundToPx()
    val by = y.roundToPx()
    val p = m.measure(cons.offset(2 * bx, 2 * by))
    layout((p.width - 2 * bx).coerceAtLeast(0), (p.height - 2 * by).coerceAtLeast(0)) { p.place(-bx, -by) }
}

/** A glass capsule, 30 high, a shade darker when on. */
@Composable
private fun Chip(description: String, tag: String, selected: Boolean = false, onClick: () -> Unit, content: @Composable RowScope.() -> Unit) {
    val source = remember { MutableInteractionSource() }
    Row(
        Modifier.height(30.dp).pressable(source, small = true).glass(CircleShape)
            .then(if (selected) Modifier.background(Trek.colors.text.copy(alpha = 0.12f), CircleShape) else Modifier)
            .clickable(source, indication = null, role = Role.Button, onClick = onClick)
            .semantics { contentDescription = description; this.selected = selected }
            .padding(horizontal = 10.dp).testTag(tag),
        horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically, content = content,
    )
}

/** The access levels' Lucide icons, as the desktop's `hand_icon` has them: [semibold] in a chip. */
internal fun accessIcon(a: Access, semibold: Boolean = false) = when (a) {
    Access.Supervised -> if (semibold) TrekSymbol.supervisedSemibold else TrekSymbol.supervised
    Access.AcceptEdits -> if (semibold) TrekSymbol.editsSemibold else TrekSymbol.edits
    Access.Auto -> if (semibold) TrekSymbol.autoSemibold else TrekSymbol.auto
    Access.Full -> if (semibold) TrekSymbol.fullAccessSemibold else TrekSymbol.fullAccess
}

/** How freely the agent acts. Full access asks the phone's owner first, and only where the computer allows it. */
@Composable
private fun AccessChip(
    access: Access, label: String?, allowed: Boolean, agentName: String, onNotice: (String) -> Unit, onPick: (Access) -> Unit,
) {
    val c = Trek.colors
    var open by remember { mutableStateOf(false) }
    val activity = LocalContext.current.activity() as? FragmentActivity
    val scope = rememberCoroutineScope()
    Box {
        Chip("Access: ${access.label}", "chip-access", onClick = { open = true }) {
            Icon(painterResource(accessIcon(access, semibold = true)), null, tint = if (access == Access.Full) c.caution else c.muted, modifier = Modifier.requiredSize(sym(12f)))
            if (label != null) ChipWords(label)
            Icon(painterResource(R.drawable.ic_chevron_down), null, tint = c.muted, modifier = Modifier.size(sym(9f)))
        }
        DropdownMenu(open, { open = false }, shape = RoundedCornerShape(16.dp), containerColor = c.raised) {
            for (a in Access.entries) {
                val locked = a == Access.Full && !allowed
                DropdownMenuItem(
                    text = {
                        Column(Modifier.padding(vertical = 2.dp)) {
                            Text(a.label, style = TrekType.body, color = if (locked) c.muted else c.text)
                            Text(if (locked) "Locked on your computer" else a.help, style = TrekType.footnote, color = c.muted)
                        }
                    },
                    leadingIcon = {
                        Icon(
                            painterResource(if (a == access) R.drawable.ic_checkmark else accessIcon(a)), null,
                            tint = if (locked) c.muted else c.text, modifier = Modifier.requiredSize(sym(15f)),
                        )
                    },
                    enabled = !locked,
                    onClick = {
                        open = false
                        if (a == access) return@DropdownMenuItem
                        if (a != Access.Full) return@DropdownMenuItem onPick(a)
                        val act = activity ?: return@DropdownMenuItem
                        scope.launch {
                            when (val r = DeviceOwner.confirm(act, "Let $agentName run with no prompts and no sandbox")) {
                                DeviceOwner.Result.Confirmed -> onPick(a)
                                DeviceOwner.Result.Cancelled -> Unit
                                is DeviceOwner.Result.Refused -> onNotice(r.message)
                            }
                        }
                    },
                    modifier = Modifier.testTag("access-${a.wire}"),
                )
            }
        }
    }
}

/** A sheet's top: a title, what's chosen under it, and Done. */
@Composable
private fun SheetTop(title: String, subtitle: String?, onDone: () -> Unit, leading: (@Composable () -> Unit)? = null) {
    val c = Trek.colors
    Box(Modifier.fillMaxWidth().padding(horizontal = 16.dp).heightIn(min = 48.dp)) {
        leading?.let { Box(Modifier.align(Alignment.CenterStart)) { it() } }
        Column(Modifier.align(Alignment.Center), horizontalAlignment = Alignment.CenterHorizontally) {
            Text(title, style = TrekType.headline, color = c.text)
            subtitle?.let { Text(it, style = TrekType.footnote, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis) }
        }
        Box(
            Modifier.align(Alignment.CenterEnd).size(36.dp).clip(CircleShape).background(c.text)
                .clickable(role = Role.Button, onClick = onDone).semantics { contentDescription = "Done" }.testTag("sheet-done"),
            contentAlignment = Alignment.Center,
        ) { Icon(painterResource(R.drawable.ic_checkmark), null, tint = c.window, modifier = Modifier.size(sym(15f))) }
    }
}

private val STYLES = listOf("advise" to "Advise", "discuss" to "Discuss", "arena" to "Arena")

private fun styleHelp(style: String) = when (style) {
    "discuss" -> "The agent and its consultants go back and forth until they agree."
    "arena" -> "Each drafts a design; a judge on another model scores them blind; the agent builds on the best."
    else -> "They review and suggest; the agent decides."
}

/**
 * The effort a model starts at when picked to consult: high if it has it, else its highest. A model
 * with no levels still says high: the computer reads every consultant's key with an effort.
 */
internal fun consultEffort(m: ModelOption): String = if ("high" in m.efforts) "high" else m.efforts.lastOrNull() ?: "high"

/** "agent/model/effort", as the computer reads a consultant. */
internal fun consultKey(agent: String, model: String, effort: String) = listOf(agent, model, effort).joinToString("/")

/** Which models to ask before the agent answers, how, and what happens then. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ConsultSheet(agents: List<AgentOption>, consult: Consult, onConsult: (Consult) -> Unit, onDismiss: () -> Unit) {
    val c = Trek.colors
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = c.raised) {
        Column(Modifier.fillMaxWidth().padding(bottom = 24.dp).testTag("consult-sheet")) {
            SheetTop("Consult", null, onDismiss, leading = {
                Text(
                    "Clear", style = TrekType.body, color = if (consult.with.isEmpty()) c.muted else c.text,
                    modifier = Modifier.clip(RoundedCornerShape(8.dp)).clickable(role = Role.Button, enabled = consult.with.isNotEmpty()) {
                        onConsult(Consult(style = consult.style, implement = consult.implement))
                    }.padding(6.dp),
                )
            })
            Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Spacer(Modifier.height(4.dp))
                Row(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(c.text.copy(alpha = 0.05f)).padding(3.dp),
                    horizontalArrangement = Arrangement.spacedBy(3.dp),
                ) {
                    for ((wire, label) in STYLES) {
                        val on = consult.style == wire
                        Box(
                            Modifier.weight(1f).height(34.dp).clip(RoundedCornerShape(9.dp))
                                .background(if (on) c.raised else androidx.compose.ui.graphics.Color.Transparent)
                                .then(if (on) Modifier.border(0.75.dp, c.border, RoundedCornerShape(9.dp)) else Modifier)
                                .clickable(role = Role.Tab) { onConsult(consult.copy(style = wire)) }
                                .semantics { selected = on }.testTag("consult-$wire"),
                            contentAlignment = Alignment.Center,
                        ) { Text(label, style = TrekType.inter(14f, if (on) FontWeight.SemiBold else FontWeight.Medium), color = if (on) c.text else c.muted) }
                    }
                }
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text("Then implement", style = TrekType.body, color = c.text, modifier = Modifier.weight(1f))
                    Switch(
                        consult.implement, { onConsult(consult.copy(implement = it)) },
                        colors = SwitchDefaults.colors(checkedTrackColor = c.text, checkedThumbColor = c.window),
                        modifier = Modifier.testTag("consult-implement"),
                    )
                }
                Text(styleHelp(consult.style), style = TrekType.footnote, color = c.muted)
                for (a in agents.filter { it.models.isNotEmpty() }) {
                    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(c.text.copy(alpha = 0.035f))) {
                        Row(Modifier.padding(horizontal = 14.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            AgentLogo(a.logo ?: a.key, 18.dp)
                            Text(a.name, style = TrekType.inter(14f, FontWeight.SemiBold), color = c.text)
                        }
                        for (m in a.models) {
                            val picked = consult.with.firstOrNull { it.startsWith("${a.key}/${m.id}/") }
                            ConsultRow(a, m, picked, onToggle = {
                                val with = if (picked != null) consult.with - picked else consult.with + consultKey(a.key, m.id, consultEffort(m))
                                // In the list's order, as the computer expects.
                                val order = agents.flatMap { ag -> ag.models.map { "${ag.key}/${it.id}/" } }
                                onConsult(consult.copy(with = with.sortedBy { k -> order.indexOfFirst { k.startsWith(it) } }))
                            }, onEffort = { e ->
                                onConsult(consult.copy(with = consult.with.map { if (it == picked) consultKey(a.key, m.id, e) else it }))
                            })
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ConsultRow(a: AgentOption, m: ModelOption, picked: String?, onToggle: () -> Unit, onEffort: (String) -> Unit) {
    val c = Trek.colors
    var open by remember { mutableStateOf(false) }
    Row(
        Modifier.fillMaxWidth().heightIn(min = 44.dp).toggleable(value = picked != null, role = Role.Checkbox, onValueChange = { onToggle() })
            .padding(horizontal = 14.dp).testTag("consult-model-${a.key}-${m.id}"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(
            painterResource(if (picked != null) R.drawable.ic_checkmark_circle_fill else R.drawable.ic_circle), null,
            tint = if (picked != null) c.text else c.muted, modifier = Modifier.size(sym(17f)),
        )
        Text(m.label.ifEmpty { m.id }, style = TrekType.body, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        if (picked != null && m.efforts.size > 1) Box {
            val effort = picked.substringAfterLast('/')
            Row(
                Modifier.clip(CircleShape).background(c.text.copy(alpha = 0.06f)).clickable(role = Role.DropdownList) { open = true }
                    .padding(horizontal = 9.dp, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Text(effortLabel(effort), style = TrekType.inter(13f, FontWeight.Medium), color = c.text)
                Icon(painterResource(R.drawable.ic_chevron_up_chevron_down), null, tint = c.muted, modifier = Modifier.size(sym(9f)))
            }
            DropdownMenu(open, { open = false }, shape = RoundedCornerShape(16.dp), containerColor = c.raised) {
                for (e in m.efforts) DropdownMenuItem(
                    text = { Text(effortLabel(e), style = TrekType.body, color = c.text) },
                    trailingIcon = if (e == effort) { { Icon(painterResource(R.drawable.ic_checkmark), null, tint = c.text, modifier = Modifier.size(sym(15f))) } } else null,
                    onClick = { open = false; onEffort(e) },
                )
            }
        }
    }
}

/** Over the chips while Consult is on: who's asked, how, and a way to stop. */
@Composable
fun ConsultLine(agents: List<AgentOption>, consult: Consult, onClear: () -> Unit) {
    if (consult.with.isEmpty()) return
    val c = Trek.colors
    val picked = consult.with.mapNotNull { k ->
        val (agent, model, effort) = k.split('/').let { Triple(it.getOrNull(0), it.getOrNull(1), it.getOrNull(2)) }
        val a = agents.firstOrNull { it.key == agent } ?: return@mapNotNull null
        Triple(a, a.models.firstOrNull { it.id == model }?.label ?: model.orEmpty(), effort.orEmpty())
    }
    val how = when (consult.style) {
        "discuss" -> "discussion"
        "arena" -> "arena"
        else -> "advice"
    } + if (consult.implement) ", then implement" else ", then report"
    val who = if (picked.size == 1) picked[0].let { (_, m, e) -> listOf(m, effortLabel(e)).filter { it.isNotEmpty() }.joinToString(" · ") }
    else "${picked.size} models"
    Row(
        Modifier.fillMaxWidth().height(34.dp).glass(CircleShape).padding(start = 10.dp, end = 4.dp).testTag("consult-line"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(Modifier.width((14 + (picked.take(4).size - 1).coerceAtLeast(0) * 9).dp)) {
            picked.take(4).forEachIndexed { i, (a, _, _) ->
                Box(Modifier.offset((i * 9).dp).clip(RoundedCornerShape(4.dp)).background(c.raised)) { AgentLogo(a.logo ?: a.key, 14.dp) }
            }
        }
        Text("Consulting $who · $how", style = TrekType.footnote, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        Box(
            Modifier.size(28.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onClear)
                .semantics { contentDescription = "Don't consult" }.testTag("consult-clear"),
            contentAlignment = Alignment.Center,
        ) { Icon(painterResource(R.drawable.ic_xmark), null, tint = c.muted, modifier = Modifier.size(sym(11f))) }
    }
}
