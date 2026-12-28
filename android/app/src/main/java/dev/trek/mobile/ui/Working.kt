package dev.trek.mobile.ui

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.trek.mobile.model.Clock
import dev.trek.mobile.R
import dev.trek.mobile.proto.SubAgent
import dev.trek.mobile.proto.SubAgentLink
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay

/** The clock, a tick a second, for what counts up while it's on screen. */
@Composable
fun rememberNow(): Long {
    val now by produceState(System.currentTimeMillis()) {
        while (true) { delay(1000); value = System.currentTimeMillis() }
    }
    return now
}

/**
 * Under the transcript while the agent works, or its sub-agents do (the iPhone's
 * `WorkingFooter`): the sub-agents card, then the hiker, the model at work and what it's on.
 */
@Composable
fun WorkingFooter(
    t: ThreadSummary, working: Boolean, onOpen: ((SubAgent) -> Unit)?, onStop: ((SubAgent) -> Unit)?,
    opens: (SubAgent) -> Boolean = { it.thread_id != null },
) {
    val agents = t.sub_agents.orEmpty()
    val out = t.runningSubAgents.isNotEmpty()
    if (agents.isEmpty() && !working) return
    Column(Modifier.fillMaxWidth().testTag("working-footer"), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        if (agents.isNotEmpty() && (working || out)) SubAgentsCard(agents, onOpen, onStop, opens)
        if (working) WorkingLine(
            t.id, t.agent.logo ?: t.agent.key, t.working_since, t.activity, t.model_label,
            running = t.runningSubAgents.size, total = agents.size,
            modifier = Modifier.padding(top = 2.dp),
        )
    }
}

/**
 * The turn under way: the hiker on its trail, then who's at it (the model, and the sub-agents
 * out of how many), then the trail's word, how long, and what it's doing now.
 */
@Composable
fun WorkingLine(
    threadId: String, agentKey: String, since: Long?, activity: String?, model: String?,
    running: Int = 0, total: Int = 0, modifier: Modifier = Modifier,
) {
    val c = Trek.colors
    val now = rememberNow()
    val word = TrailWord.line(threadId, since, now)
    val took = since?.let { Clock.duration(((now - it) / 1000).coerceAtLeast(0)) }
    val spoken = listOfNotNull(
        model, if (total > 0) "$running of $total sub-agents working" else null, word.removeSuffix("…"), took, activity,
    ).joinToString(", ")
    Column(modifier.fillMaxWidth().clearAndSetSemantics { contentDescription = spoken }.testTag("working-line"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        TrailView(threadId)
        if (model != null || total > 0) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            val style = TrekType.footnote.copy(fontWeight = FontWeight.Medium, fontFeatureSettings = TrekType.tabular)
            if (model != null) {
                AgentLogo(agentKey, 13.dp)
                Text(model, style = style, color = c.text.copy(alpha = 0.8f), maxLines = 1, testTag = "working-model")
            }
            if (total > 0) {
                if (model != null) Text("·", style = style, color = c.muted.copy(alpha = 0.6f))
                Icon(painterResource(TrekSymbol.subAgents), null, tint = c.muted, modifier = Modifier.size(sym(10f)))
                Text("$running/$total sub-agents", style = style, color = c.muted, maxLines = 1)
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
            AgentLogo(agentKey, 15.dp)
            Text(word, style = TrekType.subheadline, color = c.text.copy(alpha = 0.88f), maxLines = 1, modifier = Modifier.shimmering())
            if (took != null) Text(took, style = TrekType.subheadline.copy(fontFeatureSettings = TrekType.tabular), color = c.muted, maxLines = 1)
            if (!activity.isNullOrEmpty()) {
                Text("·", style = TrekType.subheadline, color = c.muted.copy(alpha = 0.6f))
                Text(
                    MarkdownParser.inline(
                        activity,
                        androidx.compose.ui.text.SpanStyle(fontFamily = dev.trek.mobile.ui.theme.JetBrainsMono, fontSize = androidx.compose.ui.unit.TextUnit(13f, androidx.compose.ui.unit.TextUnitType.Sp)),
                        androidx.compose.ui.text.SpanStyle(color = c.emberInk),
                    ),
                    style = TrekType.subheadline, color = c.muted,
                    maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false),
                )
            }
        }
    }
}

@Composable
private fun Text(text: String, style: androidx.compose.ui.text.TextStyle, color: androidx.compose.ui.graphics.Color, maxLines: Int = Int.MAX_VALUE, testTag: String) =
    Text(text, style = style, color = color, maxLines = maxLines, overflow = TextOverflow.Ellipsis, modifier = Modifier.testTag(testTag))

/** A sweep across work under way: motion says it's live, not a hue. Still when animations are off. */
@Composable
fun Modifier.shimmering(): Modifier {
    if (reduceMotion()) return this
    val t = rememberInfiniteTransition(label = "shimmer")
    val a by t.animateFloat(0.55f, 1f, infiniteRepeatable(tween(900, easing = LinearEasing), RepeatMode.Reverse), label = "alpha")
    return graphicsLayer { alpha = a }
}

/**
 * At the foot of the transcript while a thread has sub-agents out: who they are, what each is on,
 * on which agent and model, and for how long. A row opens the sub-agent's thread, or for one of the
 * agent's own shows what it's doing, where the computer lets it ([opens]); a long press stops one
 * with a thread still at it; the header folds the list.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun SubAgentsCard(
    agents: List<SubAgent>, onOpen: ((SubAgent) -> Unit)?, onStop: ((SubAgent) -> Unit)?,
    opens: (SubAgent) -> Boolean = { it.thread_id != null },
) {
    val c = Trek.colors
    var open by rememberSaveable { mutableStateOf(true) }
    val now = rememberNow()
    val running = agents.count { it.state == "running" }
    val waiting = agents.count { it.state == "needs_you" }
    val failed = agents.count { it.state == "failed" }
    val since = agents.filter { it.state == "running" || it.state == "needs_you" }.mapNotNull { it.since }.minOrNull()
    val turn by animateFloatAsState(if (open) 180f else 0f, tween(220), label = "fold")
    val shape = RoundedCornerShape(16.dp)
    Column(Modifier.fillMaxWidth().clip(shape).background(c.surface).border(0.5.dp, c.border, shape).testTag("subagents-card")) {
        Row(
            Modifier.fillMaxWidth().clickable(role = Role.Button) { open = !open }
                .semantics {
                    contentDescription = atWork(agents)
                    stateDescription = if (open) "Expanded" else "Collapsed"
                }
                .padding(horizontal = 12.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            StackedLogos(agents, 20.dp)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(1.dp)) {
                Text(
                    "${agents.size} sub-agent${if (agents.size == 1) "" else "s"}",
                    style = TrekType.subheadline.copy(fontWeight = FontWeight.SemiBold), color = c.text,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                    val f = TrekType.footnote.copy(fontWeight = FontWeight.Medium)
                    if (running > 0) Text("$running working", style = f, color = c.working)
                    if (waiting > 0) Text("$waiting need${if (waiting == 1) "s" else ""} you", style = f, color = c.emberInk)
                    if (failed > 0) Text("$failed failed", style = f, color = c.failed)
                    if (running + waiting + failed == 0) Text("All done", style = f, color = c.done)
                }
            }
            if (since != null) Text(
                Clock.duration(((now - since) / 1000).coerceAtLeast(0)),
                style = TrekType.footnote.copy(fontFeatureSettings = TrekType.tabular), color = c.muted,
            )
            Icon(
                painterResource(R.drawable.ic_chevron_down), null, tint = c.muted.copy(alpha = 0.8f),
                modifier = Modifier.size(sym(12f)).rotate(turn),
            )
        }
        if (open) {
            Box(Modifier.padding(horizontal = 12.dp).fillMaxWidth().height(0.5.dp).background(c.border))
            Column(Modifier.padding(vertical = 4.dp)) {
                agents.forEachIndexed { i, s ->
                    if (i > 0) Box(Modifier.padding(start = 34.dp).fillMaxWidth().height(0.5.dp).background(c.border.copy(alpha = 0.6f)))
                    SubAgentLine(s, now, onOpen.takeIf { opens(s) }, onStop.takeIf { s.thread_id != null && (s.state == "running" || s.state == "needs_you") })
                }
            }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun SubAgentLine(s: SubAgent, now: Long, onOpen: ((SubAgent) -> Unit)?, onStop: ((SubAgent) -> Unit)?) {
    val c = Trek.colors
    var menu by remember { mutableStateOf(false) }
    val tint = subAgentColor(s.state)
    val agentName = s.agent?.name?.ifEmpty { null } ?: "Agent"
    Box {
        Row(
            Modifier.fillMaxWidth()
                .then(
                    if (onOpen != null || onStop != null) Modifier.combinedClickable(
                        role = Role.Button,
                        onClickLabel = if (onOpen == null) null else if (s.thread_id != null) "Open its thread" else "Show what it's doing",
                        onLongClickLabel = if (onStop != null) "Stop sub-agent" else null,
                        onLongClick = onStop?.let { { menu = true } },
                        onClick = { onOpen?.invoke(s) },
                    ) else Modifier,
                )
                .padding(horizontal = 12.dp, vertical = 8.dp)
                .testTag("subagent-${s.thread_id ?: s.call_id ?: s.title}"),
            verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Box(Modifier.width(12.dp).height(18.dp), contentAlignment = Alignment.Center) {
                if (s.state == "running") Breathing(tint, Modifier.size(7.dp))
                else Box(Modifier.size(7.dp).clip(CircleShape).background(tint))
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(
                        s.title, style = TrekType.subheadline.copy(fontWeight = FontWeight.Medium), color = c.text,
                        maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f),
                    )
                    Text(subAgentLabel(s.state), style = TrekType.footnote.copy(fontWeight = FontWeight.Medium), color = tint, maxLines = 1)
                    val since = s.since
                    if (since != null && (s.state == "running" || s.state == "needs_you")) Text(
                        Clock.duration(((now - since) / 1000).coerceAtLeast(0)),
                        style = TrekType.footnote.copy(fontFeatureSettings = TrekType.tabular), color = c.muted, maxLines = 1,
                    )
                }
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                    AgentLogo(s.agent?.logo ?: s.agent?.key.orEmpty(), 13.dp)
                    Text(
                        s.model?.let { "$agentName · $it" } ?: agentName, style = TrekType.footnote, color = c.muted,
                        maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            Box(Modifier.height(18.dp), contentAlignment = Alignment.Center) {
                Icon(
                    painterResource(R.drawable.ic_chevron_right), null,
                    tint = c.muted.copy(alpha = if (onOpen != null) 0.7f else 0f), modifier = Modifier.size(sym(12f)),
                )
            }
        }
        DropdownMenu(menu, { menu = false }) {
            DropdownMenuItem(
                text = { Text("Stop sub-agent", color = c.failed) },
                leadingIcon = { Icon(painterResource(TrekSymbol.stop), null, tint = c.failed, modifier = Modifier.size(sym(15f))) },
                onClick = { menu = false; onStop?.invoke(s) },
            )
        }
    }
}

/** Up to three agents' logos, overlapping, then "+N" for the rest. */
@Composable
fun StackedLogos(agents: List<SubAgent>, size: Dp = 18.dp) {
    val c = Trek.colors
    val shown = agents.take(3)
    Row(Modifier.clearAndSetSemantics {}, horizontalArrangement = Arrangement.spacedBy(-size * 0.32f), verticalAlignment = Alignment.CenterVertically) {
        shown.forEach { s ->
            Box(
                Modifier.clip(CircleShape).background(c.surface).border(0.5.dp, c.border, CircleShape).padding(2.dp),
                contentAlignment = Alignment.Center,
            ) { AgentLogo(s.agent?.logo ?: s.agent?.key.orEmpty(), size) }
        }
        if (agents.size > shown.size) Box(
            Modifier.size(size + 4.dp).clip(CircleShape).background(c.surface).border(0.5.dp, c.border, CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                "+${agents.size - shown.size}",
                style = TrekType.inter(size.value * 0.55f, FontWeight.SemiBold).copy(fontFeatureSettings = TrekType.tabular), color = c.muted,
            )
        }
    }
}

fun subAgentLabel(state: String) = when (state) {
    "running" -> "Working"
    "needs_you" -> "Needs you"
    "failed" -> "Failed"
    "stopped" -> "Stopped"
    else -> "Done"
}

@Composable
fun subAgentColor(state: String) = with(Trek.colors) {
    when (state) {
        "running" -> working
        "needs_you" -> emberInk
        "failed" -> failed
        "stopped" -> muted
        else -> done
    }
}

/** "3 sub-agents: 2 working, 1 needs you", for screen readers. */
fun atWork(agents: List<SubAgent>): String {
    val running = agents.count { it.state == "running" }
    val waiting = agents.count { it.state == "needs_you" }
    val failed = agents.count { it.state == "failed" }
    val parts = listOfNotNull(
        if (running > 0) "$running working" else null,
        if (waiting > 0) "$waiting need${if (waiting == 1) "s" else ""} you" else null,
        if (failed > 0) "$failed failed" else null,
    ).ifEmpty { listOf("all done") }
    return "${agents.size} sub-agent${if (agents.size == 1) "" else "s"}: ${parts.joinToString(", ")}"
}

/** A card row as the row its sheet starts from, before the computer answers. */
fun SubAgent.asLink() = SubAgentLink(agent, title, null, state, thread_id, since)
