package dev.trek.mobile.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.DropdownMenu
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.trek.mobile.model.Clock
import dev.trek.mobile.R
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.SubAgent
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * Under the thread's title: how full its context is and what it cost, and who's at work for it
 * (sub-agents and background tasks). Glass capsules from the left, each opening its details;
 * nothing when the computer hasn't said yet (the iPhone's `ThreadStatusStrip`).
 */
@Composable
fun StatusStrip(
    thread: ThreadSummary,
    earlier: Int,
    onCost: () -> Unit,
    onWork: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val agents = thread.sub_agents.orEmpty()
    val background = thread.background.orEmpty().size
    val waiting = thread.waitsInBackground
    val work = agents.isNotEmpty() || background > 0 || earlier > 0 || waiting
    if (thread.context == null && thread.cost == null && !work) return
    Row(modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        // The cost gives way first: the at-work capsule keeps its counts whole.
        if (thread.context != null || thread.cost != null) {
            ContextPill(thread.context, thread.cost, onCost, Modifier.weight(1f, fill = false))
        }
        if (work) AtWorkPill(agents, background, earlier, waiting, onWork)
    }
}

/** The at-work capsule: one logo per agent with how many it runs, then the background tasks. */
@Composable
fun AtWorkPill(agents: List<SubAgent>, background: Int, earlier: Int, waiting: Boolean, onClick: () -> Unit) {
    val c = Trek.colors
    val style = TrekType.footnote.copy(fontWeight = FontWeight.SemiBold, fontFeatureSettings = TrekType.tabular)
    Row(
        Modifier.height(30.dp).glass(RoundedCornerShape(50)).clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 11.dp).testTag("at-work-pill")
            .clearAndSetSemantics {
                contentDescription = atWorkSpoken(agents, background, earlier, waiting)
                role = Role.Button
            },
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        if (waiting) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
            Breathing(c.working, Modifier.size(6.dp))
            Text("Waiting", style = style, color = c.working)
        }
        for ((agent, count) in byAgent(agents)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(3.dp)) {
                AgentLogo(agent.logo ?: agent.key, 15.dp)
                Text("$count", style = style, color = c.text)
            }
        }
        if (background > 0) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(3.dp)) {
            Icon(painterResource(TrekSymbol.background), null, tint = c.muted, modifier = Modifier.size(sym(12f)))
            Text("$background", style = style, color = c.text)
        }
        if (agents.isEmpty() && background == 0 && earlier > 0) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            Icon(painterResource(TrekSymbol.subAgents), null, tint = c.muted, modifier = Modifier.size(sym(12f)))
            Text("$earlier", style = style, color = c.text)
        }
    }
}

/** The agents at work, in order of first appearance, with how many each runs. */
internal fun byAgent(agents: List<SubAgent>): List<Pair<AgentRef, Int>> {
    val out = mutableListOf<Pair<AgentRef, Int>>()
    for (s in agents) {
        val a = s.agent ?: AgentRef()
        val key = a.logo ?: a.key
        val i = out.indexOfFirst { (it.first.logo ?: it.first.key) == key }
        if (i >= 0) out[i] = out[i].first to out[i].second + 1 else out += a to 1
    }
    return out
}

internal fun atWorkSpoken(agents: List<SubAgent>, background: Int, earlier: Int, waiting: Boolean): String {
    val parts = mutableListOf<String>()
    if (waiting) parts += "Waiting on what it started"
    if (agents.isEmpty() && background == 0 && earlier > 0) parts += "$earlier sub-agent${if (earlier == 1) "" else "s"} done"
    if (agents.isNotEmpty()) parts += "${agents.size} sub-agent${if (agents.size == 1) "" else "s"} at work"
    if (background > 0) parts += "$background background task${if (background == 1) "" else "s"}"
    return parts.joinToString(", ")
}

/**
 * Who's at work for the thread: its sub-agents (logo, title, model, state, how long), the ones
 * done whose threads still open, then what its agent runs in the background.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AtWorkSheet(
    thread: ThreadSummary,
    earlier: List<ThreadSummary>,
    opens: (SubAgent) -> Boolean,
    onOpen: (SubAgent) -> Unit,
    onDismiss: () -> Unit,
    /** Stops one at work, where its computer lets it (from its own thread). */
    onStop: ((SubAgent) -> Unit)? = null,
) {
    val c = Trek.colors
    val now = rememberNow()
    val agents = thread.sub_agents.orEmpty()
    val background = thread.background.orEmpty()
    ModalBottomSheet(
        onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = false),
        containerColor = c.window,
    ) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(bottom = 28.dp).testTag("at-work-sheet")) {
            Box(Modifier.fillMaxWidth().padding(horizontal = 16.dp).height(44.dp)) {
                Text(
                    "At work", style = TrekType.headline, color = c.text,
                    modifier = Modifier.align(Alignment.Center).semantics { heading() },
                )
                GlassCircle(R.drawable.ic_checkmark, "Done", onDismiss, Modifier.align(Alignment.CenterEnd))
            }
            if (agents.isNotEmpty()) GroupSection("Sub-agents") {
                agents.forEach { s ->
                    AtWorkRow(
                        s, now, if (opens(s)) { { onDismiss(); onOpen(s) } } else null,
                        onStop = if (onStop != null && s.thread_id != null) { { onStop(s) } } else null,
                    )
                }
            }
            if (earlier.isNotEmpty()) GroupSection(if (agents.isEmpty()) "Sub-agents" else "Done") {
                earlier.forEach { t ->
                    val s = SubAgent(t.agent, t.model_label, t.title, doneState(t), thread_id = t.id)
                    AtWorkRow(s, now, onOpen = { onDismiss(); onOpen(s) })
                }
            }
            if (background.isNotEmpty()) GroupSection(
                "In the background",
                footer = "Dev servers, watchers and other work ${thread.agent.name.ifEmpty { "the agent" }} left running. Stop them on the computer.",
            ) {
                background.forEach { title ->
                    Row(
                        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 11.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Icon(painterResource(TrekSymbol.background), null, tint = c.muted, modifier = Modifier.size(sym(15f)))
                        Text(title, style = TrekType.mono(15f), color = c.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
            if (agents.isEmpty() && background.isEmpty() && earlier.isEmpty()) {
                Text("Nothing at work now.", style = TrekType.body, color = c.muted, modifier = Modifier.padding(20.dp))
            }
        }
    }
}

/** A sub-agent's thread that's over, in the state its row has. */
private fun doneState(t: ThreadSummary) = when (t.runState) {
    dev.trek.mobile.proto.RunState.FAILED -> "failed"
    dev.trek.mobile.proto.RunState.WORKING -> "running"
    dev.trek.mobile.proto.RunState.NEEDS_YOU -> "needs_you"
    else -> "done"
}

/** A sub-agent: its logo, what it's on, its model and how long it's been at it, and its state. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun AtWorkRow(s: SubAgent, now: Long, onOpen: (() -> Unit)?, onStop: (() -> Unit)? = null) {
    val c = Trek.colors
    var menu by remember { mutableStateOf(false) }
    val stops = onStop != null && (s.state == "running" || s.state == "needs_you")
    Box {
    Row(
        Modifier.fillMaxWidth()
            .then(
                if (onOpen != null || stops) Modifier.combinedClickable(
                    role = Role.Button, onClickLabel = if (onOpen != null) "Open its thread" else null,
                    onLongClickLabel = if (stops) "Stop sub-agent" else null,
                    onLongClick = if (stops) { { menu = true } } else null,
                    onClick = { onOpen?.invoke() },
                ) else Modifier.semantics(mergeDescendants = true) {},
            )
            .padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        val agent = s.agent ?: AgentRef()
        AgentLogo(agent.logo ?: agent.key, 24.dp)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(s.title, style = TrekType.subheadline.copy(fontWeight = FontWeight.Medium), color = c.text, maxLines = 3, overflow = TextOverflow.Ellipsis)
            val name = agent.name.ifEmpty { "Agent" }
            val since = s.since
            val line = listOfNotNull(
                s.model?.let { "$name · $it" } ?: name,
                if (since != null && (s.state == "running" || s.state == "needs_you")) Clock.duration(((now - since) / 1000).coerceAtLeast(0)) else null,
            ).joinToString(" · ")
            Text(line, style = TrekType.footnote.copy(fontFeatureSettings = TrekType.tabular), color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        StatePill(s.state)
        Icon(
            painterResource(R.drawable.ic_chevron_right), null,
            tint = c.muted.copy(alpha = if (onOpen != null) 0.7f else 0f),
            modifier = Modifier.align(Alignment.CenterVertically).size(sym(12f)),
        )
    }
    DropdownMenu(expanded = menu, onDismissRequest = { menu = false }, containerColor = c.raised, shape = RoundedCornerShape(14.dp)) {
        DropdownMenuItem(
            text = { Text("Stop sub-agent", style = TrekType.body, color = c.failed) },
            leadingIcon = { Icon(painterResource(TrekSymbol.stop), null, tint = c.failed, modifier = Modifier.size(sym(15f))) },
            onClick = { menu = false; onStop?.invoke() },
        )
    }
    }
}

/** A sub-agent's state: its dot (a ring when it failed) and its word, in its colour (the iPhone's `StatusPill`). */
@Composable
private fun StatePill(state: String) {
    val c = Trek.colors
    val tint = subAgentColor(state)
    // What needs you is marked in plain ember; its word takes ember's ink.
    val mark = if (state == "needs_you") c.ember else tint
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        when (state) {
            "running" -> Breathing(mark, Modifier.size(7.dp))
            "failed" -> Box(Modifier.size(7.dp).border(1.5.dp, mark, CircleShape))
            else -> Box(Modifier.size(7.dp).clip(CircleShape).background(mark))
        }
        Text(subAgentLabel(state), style = TrekType.footnote.copy(fontWeight = FontWeight.Medium), color = tint, maxLines = 1)
    }
}

/**
 * Over a sub-agent's request pinned in its parent's thread: whose request it is, and the way into
 * its thread (the computer's "Sub-agent “…” is asking" with "Open it"). The request under it is
 * answered here, and the answer goes to the sub-agent.
 */
@Composable
fun SubAgentAskLine(kid: ThreadSummary?, onOpen: (() -> Unit)?) {
    val c = Trek.colors
    val name = kid?.title.orEmpty()
    val f = TrekType.footnote.copy(fontWeight = FontWeight.Medium)
    Row(
        Modifier.fillMaxWidth().padding(start = 6.dp, end = 2.dp).testTag("sub-agent-asks"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            Modifier.weight(1f).clearAndSetSemantics { contentDescription = if (name.isEmpty()) "A sub-agent is asking" else "Sub-agent $name is asking" },
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            AgentLogo(kid?.agent?.let { it.logo ?: it.key }.orEmpty(), 16.dp)
            // A long title gives way, not the words after it: "Sub-agent “Benchmark the scr…” is asking".
            // The words after it sit right after its last letter, the ellipsis's included.
            var end by remember { mutableStateOf<Int?>(null) }
            Layout(
                content = {
                    Text(
                        if (name.isEmpty()) "A sub-agent" else "Sub-agent “$name", style = f, color = c.muted,
                        maxLines = 1, overflow = TextOverflow.Ellipsis,
                        // Where its last letter ends: the line's right edge, or its left in a
                        // right-to-left language (the width from there).
                        onTextLayout = {
                            end = if (it.layoutInput.layoutDirection == androidx.compose.ui.unit.LayoutDirection.Rtl)
                                kotlin.math.ceil(it.size.width - it.getLineLeft(0)).toInt()
                            else kotlin.math.ceil(it.getLineRight(0)).toInt()
                        },
                    )
                    Text(if (name.isEmpty()) " is asking" else "” is asking", style = f, color = c.muted, maxLines = 1, softWrap = false)
                },
                modifier = Modifier.weight(1f, fill = false),
            ) { parts, box ->
                val tail = parts[1].measure(box.copy(minWidth = 0))
                val head = parts[0].measure(box.copy(minWidth = 0, maxWidth = (box.maxWidth - tail.width).coerceAtLeast(0)))
                val x = (end ?: head.width).coerceAtMost(head.width)
                layout(x + tail.width, maxOf(head.height, tail.height)) {
                    head.placeRelative(0, 0)
                    tail.placeRelative(x, 0)
                }
            }
        }
        // A small capsule with a finger's worth of room around it.
        if (onOpen != null) Box(
            Modifier.minimumInteractiveComponentSize()
                .clickable(role = Role.Button, onClick = onOpen, indication = null, interactionSource = remember { MutableInteractionSource() })
                .clearAndSetSemantics {
                    contentDescription = "Open the sub-agent's thread. Its request can be answered here too"
                    role = Role.Button
                }
                .testTag("sub-agent-open"),
            contentAlignment = Alignment.Center,
        ) {
            Box(
                Modifier.clip(RoundedCornerShape(50)).background(c.text.copy(alpha = 0.08f)).height(30.dp).padding(horizontal = 12.dp),
                contentAlignment = Alignment.Center,
            ) { Text("Open it", style = TrekType.footnote.copy(fontWeight = FontWeight.SemiBold), color = c.text) }
        }
    }
}
