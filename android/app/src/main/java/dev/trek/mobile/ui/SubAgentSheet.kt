package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.trek.mobile.model.Clock
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.SubAgentLink
import dev.trek.mobile.proto.SubAgentView
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Which of the agent's own sub-agents to show: the one call [callId] started in thread [key]
 * (host-qualified), with what its row said, to show before the computer answers.
 */
data class SubAgentTarget(val key: String, val callId: String, val link: SubAgentLink? = null)

private fun SubAgentLink.live() = state == "running" || state == "needs_you"

/** How often the sheet asks again while the sub-agent works, as on the iPhone. */
private const val EVERY_MS = 1_500L

/**
 * One of the agent's own sub-agents (Claude Code's Task, Codex's agents), opened from its row
 * (the iPhone's `SubAgentView`): what it was told, what it said and called, live while it runs,
 * its answer once it's done. Stop where its agent can stop it, a message where it takes one, and
 * where it doesn't, the computer's words for why. What it asks for waits on its parent's thread,
 * under this sheet, and is answered there.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SubAgentSheet(model: AppModel, target: SubAgentTarget, onDismiss: () -> Unit) {
    var log by remember(target) { mutableStateOf<SubAgentView?>(null) }
    var failure by remember(target) { mutableStateOf<String?>(null) }
    var sending by remember { mutableStateOf(false) }
    // Asked again from the start after a stop or a message, which may bring it back to life.
    var round by remember { mutableIntStateOf(0) }
    val scope = rememberCoroutineScope()
    LaunchedEffect(target, round) {
        // Until a first answer comes, it keeps asking too, as the iPhone does: a computer that's
        // reconnecting answers in a moment.
        while (true) {
            try {
                val answer = model.subAgent(target.key, target.callId)
                // A read sent before a stop or a message mustn't undo what that brought back.
                if (!sending) {
                    log = answer
                    failure = null
                }
            } catch (e: RequestFailed) {
                if (log == null) failure = e.message
            }
            if (log?.keepsChanging == false) break
            delay(EVERY_MS)
        }
    }
    fun steer(action: String, text: String? = null, failed: () -> Unit = {}) {
        sending = true
        scope.launch {
            try {
                log = model.steerSubAgent(target.key, target.callId, action, text)
                round++
            } catch (e: RequestFailed) {
                failed()
                model.notice(e.message ?: "That didn't reach the sub-agent.")
            } finally {
                sending = false
            }
        }
    }
    ModalBottomSheet(
        onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        // A sheet's ground, as iOS's: the page in light, a step up from it in dark.
        containerColor = with(Trek.colors) { if (dark) raised else window }, dragHandle = null,
    ) {
        SubAgentPage(
            target.link, log, failure, sending, onDone = onDismiss, output = { ToolOutputRest(model, target.key, it) },
            onStop = { steer("stop") },
            onSend = { text, failed -> steer("message", text, failed) },
        )
    }
}

/** The sheet's page, apart from where its words come from: what the screen pictures draw. */
@Composable
fun SubAgentPage(
    first: SubAgentLink?,
    log: SubAgentView?,
    failure: String?,
    sending: Boolean,
    onDone: () -> Unit,
    onStop: () -> Unit,
    onSend: (String, failed: () -> Unit) -> Unit,
    output: @Composable (Item) -> Unit = {},
) {
    val c = Trek.colors
    val link = log?.link ?: first
    var confirming by remember { mutableStateOf(false) }
    // Only a reader at the end is kept there as the sub-agent works.
    val scroll = rememberFollowingScroll()
    Column(Modifier.fillMaxWidth().fillMaxHeight(0.94f).imePadding().testTag("subagent-sheet")) {
        // The bar: Done, its title, and Stop where its agent can stop it.
        Box(Modifier.fillMaxWidth().heightIn(min = 60.dp).padding(horizontal = 16.dp, vertical = 8.dp)) {
            // iOS's bar buttons on a sheet: Done in a glass capsule, Stop a glass circle in the ink.
            val source = remember { MutableInteractionSource() }
            Box(
                Modifier.align(Alignment.CenterStart).height(44.dp).pressable(source, small = true).glass(RoundedCornerShape(50))
                    .clickable(source, indication = null, role = Role.Button, onClick = onDone)
                    .padding(horizontal = 16.dp).testTag("sub-agent-done"),
                contentAlignment = Alignment.Center,
            ) { Text("Done", style = TrekType.body, color = c.text) }
            Text("Sub-agent", style = TrekType.headline, color = c.text, modifier = Modifier.align(Alignment.Center).semantics { heading() })
            if (log?.can_stop == true) GlassCircle(
                R.drawable.ic_stop_fill, "Stop", { confirming = true },
                Modifier.align(Alignment.CenterEnd).testTag("sub-agent-stop"), enabled = !sending,
            )
        }
        Column(
            Modifier.weight(1f).fillMaxWidth().verticalScroll(scroll).padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Header(link)
            when {
                log != null -> Content(log, onDone, output)
                failure != null -> Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Icon(painterResource(R.drawable.ic_exclamationmark_triangle), null, tint = c.muted, modifier = Modifier.size(sym(15f)))
                    Text(failure, style = TrekType.subheadline, color = c.muted)
                }
                else -> Box(Modifier.fillMaxWidth().padding(top = 40.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(Modifier.size(20.dp), color = c.muted, strokeWidth = 2.dp)
                }
            }
        }
        if (log != null && log.link.live() && !log.gone) Steering(log, sending, onSend)
    }
    if (confirming) AlertDialog(
        onDismissRequest = { confirming = false },
        containerColor = c.raised,
        title = { Text("Stop this sub-agent?", style = TrekType.headline, color = c.text) },
        text = {
            Text(
                "${link?.agent?.name?.ifEmpty { null } ?: "The agent"} stops it on the computer. The thread it works for carries on.",
                style = TrekType.subheadline, color = c.muted,
            )
        },
        confirmButton = {
            TextButton(onClick = { confirming = false; onStop() }, modifier = Modifier.testTag("confirm-stop-sub-agent")) {
                Text("Stop", style = TrekType.headline, color = c.failed)
            }
        },
        dismissButton = { TextButton(onClick = { confirming = false }) { Text("Cancel", style = TrekType.body, color = c.text) } },
    )
}

/** Its agent's logo with a state dot, what it was sent to do, and where it stands. */
@Composable
private fun Header(link: SubAgentLink?) {
    val c = Trek.colors
    val now = if (link?.live() == true && link.since != null) rememberNow() else 0L
    val time = when {
        link == null -> null
        link.live() && link.since != null -> Clock.duration(((now - link.since) / 1000).coerceAtLeast(0))
        else -> link.took_secs?.let { Clock.duration(it.toLong()) }
    }
    Row(Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Box {
            AgentLogo(link?.agent?.logo ?: link?.agent?.key.orEmpty(), 32.dp)
            if (link != null) Box(
                Modifier.align(Alignment.BottomEnd).offset(4.dp, 4.dp).clip(CircleShape).background(c.window).padding(2.dp),
            ) {
                val tint = subAgentColor(link.state)
                if (link.state == "running") Breathing(tint, Modifier.size(10.dp))
                else Box(Modifier.size(10.dp).clip(CircleShape).background(tint))
            }
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(link?.label?.ifEmpty { null } ?: "Sub-agent", style = TrekType.headline, color = c.text)
            if (link != null) Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                val f = TrekType.footnote
                Text(subAgentLabel(link.state), style = f, color = subAgentColor(link.state))
                Text("·", style = f, color = c.muted)
                Text(link.agent?.name.orEmpty(), style = f, color = c.muted, maxLines = 1)
                if (time != null) {
                    Text("·", style = f, color = c.muted)
                    Text(time, style = f.copy(fontFeatureSettings = TrekType.tabular), color = c.muted)
                }
            }
        }
    }
}

/** What it was told, where it stands, its steps, and its answer once it's done. */
@Composable
private fun Content(log: SubAgentView, onDone: () -> Unit, output: @Composable (Item) -> Unit) {
    val c = Trek.colors
    log.prompt?.takeIf { it.isNotEmpty() }?.let { prompt ->
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Caption("Told to")
            val shape = RoundedCornerShape(14.dp)
            Text(
                prompt, style = TrekType.subheadline, color = c.text,
                modifier = Modifier.fillMaxWidth().clip(shape).background(c.surface).border(0.5.dp, c.border, shape).padding(12.dp)
                    .testTag("sub-agent-prompt"),
            )
        }
    }
    if (log.asking) Asking(onDone)
    if (log.earlier > 0) Text(
        "${log.earlier} earlier step${if (log.earlier == 1) "" else "s"} aren't kept on the computer.",
        style = TrekType.footnote, color = c.muted,
    )
    if (log.gone) Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Icon(painterResource(R.drawable.ic_clock_arrow_circlepath), null, tint = c.muted, modifier = Modifier.padding(top = 1.dp).size(sym(13f)))
        Text("The computer no longer has its steps: its session ended, or Trek restarted since.", style = TrekType.footnote, color = c.muted)
    } else if (log.steps.isEmpty() && log.link.live()) {
        Text("Nothing yet: its steps show here as it takes them.", style = TrekType.footnote, color = c.muted)
    }
    if (log.steps.isNotEmpty()) Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        for (item in log.steps) Step(item, output)
    }
    val answer = log.answer
    if (!answer.isNullOrEmpty() && !log.link.live()) Column(Modifier.padding(top = 4.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Caption("Its answer")
        Markdown(answer, size = 15f, modifier = Modifier.testTag("sub-agent-answer"))
    }
}

@Composable
private fun Step(item: Item, output: @Composable (Item) -> Unit) {
    when (item.kind) {
        "assistant" -> Markdown(item.text.orEmpty(), size = 15f)
        // A message it was sent, from here or from the computer.
        "user" -> TranscriptItem(item)
        "tool" -> StepRow(item, output)
        else -> Unit
    }
}

@Composable
private fun Caption(text: String) {
    Text(text.uppercase(), style = TrekType.caption.copy(fontWeight = FontWeight.SemiBold), color = Trek.colors.muted, modifier = Modifier.semantics { heading() })
}

/** Its parent's thread waits on the user: the request is there, under this sheet. */
@Composable
private fun Asking(onDone: () -> Unit) {
    val c = Trek.colors
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(c.ember.copy(alpha = 0.1f)).padding(12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(painterResource(R.drawable.ic_hand_raised_fill), null, tint = c.ember, modifier = Modifier.size(sym(13f)))
        Text("A request waits on the thread it works for. Answer it there.", style = TrekType.footnote, color = c.text, modifier = Modifier.weight(1f))
        Text(
            "Go to thread", style = TrekType.footnote.copy(fontWeight = FontWeight.SemiBold), color = c.text,
            modifier = Modifier.clip(RoundedCornerShape(10.dp)).background(c.text.copy(alpha = 0.08f))
                .clickable(role = Role.Button, onClick = onDone).padding(horizontal = 10.dp, vertical = 6.dp)
                .testTag("sub-agent-to-thread"),
        )
    }
}

/** At the foot: a message for it, where it takes one; else why not, plainly. */
@Composable
private fun Steering(log: SubAgentView, sending: Boolean, onSend: (String, failed: () -> Unit) -> Unit) {
    val c = Trek.colors
    HorizontalDivider(thickness = 0.5.dp, color = c.border)
    Box(Modifier.fillMaxWidth().background(c.raised).padding(horizontal = 16.dp, vertical = 10.dp)) {
        if (log.can_message) {
            var draft by remember { mutableStateOf("") }
            val empty = draft.isBlank()
            Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                val shape = RoundedCornerShape(20.dp)
                BasicTextField(
                    draft, { draft = it },
                    Modifier.weight(1f).clip(shape).background(c.surface).border(0.5.dp, c.border, shape)
                        .padding(horizontal = 14.dp, vertical = 9.dp)
                        .semantics { if (draft.isEmpty()) contentDescription = "Message the sub-agent" }
                        .testTag("sub-agent-message"),
                    textStyle = TrekType.body.copy(color = c.text), cursorBrush = SolidColor(c.text), maxLines = 4,
                    decorationBox = { inner ->
                        Box {
                            if (draft.isEmpty()) Text("Message the sub-agent", style = TrekType.body, color = c.muted, maxLines = 1)
                            inner()
                        }
                    },
                )
                Box(
                    Modifier.size(34.dp).alpha(if (empty) 0.4f else 1f).clip(CircleShape).background(c.ember)
                        .clickable(enabled = !empty && !sending, role = Role.Button) {
                            val text = draft.trim()
                            draft = ""
                            onSend(text) { draft = text }
                        }
                        .semantics { contentDescription = "Send to the sub-agent" }
                        .testTag("sub-agent-send"),
                    contentAlignment = Alignment.Center,
                ) { Icon(painterResource(R.drawable.ic_arrow_up), null, tint = c.onEmber, modifier = Modifier.size(sym(15f))) }
            }
        } else log.no_message?.let { why ->
            Row(Modifier.fillMaxWidth().testTag("sub-agent-no-message"), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Icon(
                    painterResource(R.drawable.ic_bubble_left_and_exclamationmark_bubble_right), null, tint = c.muted,
                    modifier = Modifier.padding(top = 1.dp).requiredSize(sym(13f, 1.45f)),
                )
                Text(why, style = TrekType.footnote, color = c.muted)
            }
        }
    }
}
