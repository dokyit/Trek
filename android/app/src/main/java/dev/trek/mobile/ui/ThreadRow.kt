package dev.trek.mobile.ui

import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.remember
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.Clock
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.MachineKind
import dev.trek.mobile.model.MachineNames
import dev.trek.mobile.model.RowState
import dev.trek.mobile.model.RowWords
import dev.trek.mobile.model.Tone
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.SubAgent
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.ui.theme.JetBrainsMono
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekColors
import dev.trek.mobile.ui.theme.TrekType
import kotlin.math.ceil
import kotlinx.coroutines.delay

/** Where a row's title starts, from its leading edge: past the state column. */
val TitleInset = 30.dp

/** From this text size on, a row gives each thing a line of its own. */
private const val LARGE_TEXT = 1.6f

/** Words in a tone: ember's is deeper than its mark, so it reads at this size. */
internal fun TrekColors.words(tone: Tone): Color = when (tone) {
    Tone.WORKING -> working
    Tone.NEEDS_YOU -> emberInk
    Tone.FAILED -> failed
    Tone.CAUTION -> caution
    Tone.DONE -> done
    Tone.MUTED -> muted
}

/** A row's state column (20 dp): where every row starts, so how each stands reads down one edge. */
@Composable
internal fun StateColumn(state: RowState, modifier: Modifier = Modifier) {
    val c = Trek.colors
    val mark = if (state.tone == Tone.NEEDS_YOU) c.ember else c.words(state.tone)
    Box(
        modifier.width(20.dp).then(state.spoken?.let { s -> Modifier.semantics { contentDescription = s } } ?: Modifier),
        contentAlignment = Alignment.Center,
    ) {
        when (state.mark) {
            RowState.Mark.BEACON -> Breathing(mark, Modifier.size(8.dp))
            RowState.Mark.DOT -> Box(Modifier.size(8.dp).clip(CircleShape).background(mark))
            RowState.Mark.RING -> Box(Modifier.size(8.dp).border(2.dp, mark, CircleShape))
            RowState.Mark.PIN -> Symbol(TrekSymbol.pin, 10f, c.muted.copy(alpha = 0.8f))
            RowState.Mark.SNOOZED -> Symbol(TrekSymbol.snooze, 11f, c.muted)
            RowState.Mark.NONE -> Spacer(Modifier.size(8.dp))
        }
    }
}

/**
 * A thread's row, as Trek on iPhone draws it. Its state column, then: a quiet thread is one line,
 * its title and how long ago; a thread with something to say is two, its title with its agent's
 * logo at the end, then where it stands in its state's colour, why, its project and its computer,
 * muted, the reason giving way first.
 *
 * `showsProject`: left out under the project's own header. `machine` and `kind`: which computer
 * it's on, when several are paired and the list shows them all. `insets`: the room round it, where
 * a list spaces its rows otherwise. `unsent`: a message typed here was left unsent: a pencil after
 * its title.
 */
@Composable
fun ThreadRow(
    row: HostThread,
    modifier: Modifier = Modifier,
    showsProject: Boolean = true,
    machine: String? = null,
    kind: MachineKind = MachineKind.UNKNOWN,
    insets: PaddingValues? = null,
    unsent: Boolean = false,
) {
    val t = row.thread
    val state = RowState.of(t)
    val compact = Trek.compact
    val pad = if (compact) 7.dp else if (state.says) 8.dp else 10.dp
    Box(
        modifier.fillMaxWidth().heightIn(min = if (insets == null) 44.dp else 0.dp)
            .padding(insets ?: PaddingValues(start = 20.dp, end = 18.dp, top = pad, bottom = pad))
            .testTag("row-${t.id}").semantics(mergeDescendants = true) {},
        contentAlignment = Alignment.CenterStart,
    ) {
        CompositionLocalProvider(LocalIconHost provides row.hostId) {
            when {
                TrekType.scale >= LARGE_TEXT -> LargeRow(t, state, unsent, showsProject, machine, kind)
                compact -> CompactRow(t, state, unsent, showsProject, machine, kind)
                state.says -> TwoLines(t, state, unsent, showsProject, machine)
                else -> OneLine(t, state, unsent, showsProject, machine, kind)
            }
        }
    }
}

@Composable
private fun Title(t: ThreadSummary, state: RowState, unsent: Boolean, modifier: Modifier = Modifier, lines: Int = 1) {
    val c = Trek.colors
    Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(
            t.title.ifEmpty { "New thread" },
            style = TrekType.rowTitle(if (t.unseen) FontWeight.SemiBold else FontWeight.Normal),
            // Read, idle, nothing to say: its title steps back.
            color = if (!state.says && !t.unseen) c.text.copy(alpha = 0.72f) else c.text,
            maxLines = lines, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false),
        )
        if (unsent) Symbol(TrekSymbol.edit, 12f, c.muted, label = "Message not sent")
    }
}

@Composable
private fun TwoLines(t: ThreadSummary, state: RowState, unsent: Boolean, showsProject: Boolean, machine: String?) {
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            StateColumn(state)
            Title(t, state, unsent, Modifier.weight(1f).padding(end = 14.dp))
            SubAgentsPill(t.runningSubAgents)
            AgentLogo(t.agent.logo ?: t.agent.key, 18.dp, label = t.agent.name.ifEmpty { null })
        }
        Standing(t, state, showsProject, machine, Modifier.padding(start = TitleInset))
    }
}

@Composable
private fun OneLine(t: ThreadSummary, state: RowState, unsent: Boolean, showsProject: Boolean, machine: String?, kind: MachineKind) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        StateColumn(state)
        Title(t, state, unsent, Modifier.weight(1f).padding(end = 14.dp))
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            if (showsProject) Badge(t)
            machine?.let { MachineMark(kind, 10.dp, "On $it") }
            When(t)
        }
    }
}

/** The setting for one line a row: the state column, the title, the state's words or the time. */
@Composable
private fun CompactRow(t: ThreadSummary, state: RowState, unsent: Boolean, showsProject: Boolean, machine: String?, kind: MachineKind) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        StateColumn(state)
        if (showsProject) Badge(t)
        Title(t, state, unsent, Modifier.weight(1f).padding(end = 14.dp))
        SubAgentsPill(t.runningSubAgents)
        if (state.says) {
            Text(
                standingWords(t, state, clock = state.words == "Working"), maxLines = 1, color = Trek.colors.words(state.tone),
                style = TrekType.inter(13f, FontWeight.Medium).copy(fontFeatureSettings = TrekType.tabular),
            )
        } else {
            machine?.let { MachineMark(kind, 10.dp, "On $it") }
            When(t)
        }
    }
}

/** At the largest text sizes, a line for each: beside the status, the title was squeezed to nothing. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun LargeRow(t: ThreadSummary, state: RowState, unsent: Boolean, showsProject: Boolean, machine: String?, kind: MachineKind) {
    val c = Trek.colors
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        StateColumn(state, Modifier.padding(top = 8.dp))
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Title(t, state, unsent, lines = 3)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                if (state.says) Text(standingWords(t, state), style = TrekType.subheadline, color = c.words(state.tone))
                SubAgentsPill(t.runningSubAgents)
                if (!state.says) Text(RowWords.whenShort(t), style = TrekType.subheadline, color = c.muted)
            }
            RowWords.reason(t)?.let { Text(it, style = TrekType.subheadline, color = c.muted, maxLines = 2, overflow = TextOverflow.Ellipsis) }
            if (showsProject) t.project?.let { p ->
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    if (!p.isNone) ProjectBadge(p, 16.dp)
                    Text(p.name, style = TrekType.subheadline, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            machine?.let { MachineTag(it, kind, compact = true) }
        }
    }
}

@Composable
private fun Badge(t: ThreadSummary) {
    t.project?.takeIf { !it.isNone }?.let { ProjectBadge(it, 15.dp, label = it.name) }
}

@Composable
private fun When(t: ThreadSummary) {
    Text(
        RowWords.whenShort(t), style = TrekType.inter(15f).copy(fontFeatureSettings = TrekType.tabular),
        color = Trek.colors.muted.copy(alpha = 0.8f), maxLines = 1,
    )
}

/** "Working 3m 5s" and "Running 1h 2m" (ticking), "Approval", "Waiting"… */
@Composable
private fun standingWords(t: ThreadSummary, state: RowState, clock: Boolean = true): String {
    val words = state.words.orEmpty()
    val since = if (clock) RowWords.since(t) else null
    if (since == null) return words
    val now by produceState(System.currentTimeMillis(), since) {
        while (true) {
            // On the second of its own clock, so every row's ticks once a second.
            delay(1000 - ((System.currentTimeMillis() - since) % 1000 + 1000) % 1000)
            value = System.currentTimeMillis()
        }
    }
    return "$words ${Clock.duration(((now - since) / 1000).coerceAtLeast(0))}"
}

/**
 * The second line: the state's words (and its clock), why, then the project and computer. The
 * words and where keep their width; why takes what's left, cut short, and goes when that would
 * say nothing ([RowWords.widths]).
 */
@Composable
private fun Standing(t: ThreadSummary, state: RowState, showsProject: Boolean, machine: String?, modifier: Modifier = Modifier) {
    val c = Trek.colors
    val reason = RowWords.reason(t)
    val where = listOfNotNull(if (showsProject) t.project?.name else null, machine?.let(MachineNames::short)).joinToString(" · ")
    // How far the words of why reach once they're cut short: less than the room they were given.
    val cut = remember { arrayOfNulls<TextLayoutResult>(1) }
    Layout(
        modifier = modifier.fillMaxWidth(),
        content = {
            Text(
                standingWords(t, state), color = c.words(state.tone), maxLines = 1, overflow = TextOverflow.Ellipsis,
                style = TrekType.inter(15f, FontWeight.Medium).copy(fontFeatureSettings = TrekType.tabular),
            )
            Text(
                buildAnnotatedString {
                    if (reason != null) {
                        append(" · ")
                        // A command still running in the background, in code's face.
                        if (state.words == "Running") withStyle(SpanStyle(fontFamily = JetBrainsMono, fontSize = TrekType.mono(13f).fontSize)) { append(reason) } else append(reason)
                    }
                },
                style = TrekType.subheadline, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.clipToBounds().testTag("reason-${t.id}"), onTextLayout = { cut[0] = it },
            )
            Text(
                if (where.isEmpty()) "" else " · $where", style = TrekType.subheadline, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        },
    ) { parts, constraints ->
        val ideal = parts.map { it.maxIntrinsicWidth(Constraints.Infinity) }
        val (w, r, p) = RowWords.widths(constraints.maxWidth, ideal[0], ideal[1], ideal[2], 56.dp.roundToPx())
        val placed = listOf(w, r, p).mapIndexed { i, width -> parts[i].measure(Constraints(maxWidth = width)) }
        val height = placed.maxOf { it.height }
        layout(constraints.maxWidth, height) {
            var x = 0
            placed.forEachIndexed { i, part ->
                part.placeRelative(x, (height - part.height) / 2)
                val words = cut[0]?.takeIf { i == 1 && it.lineCount > 0 && it.isLineEllipsized(0) }
                x += if (words != null) minOf(part.width, ceil(words.getLineRight(0) - words.getLineLeft(0)).toInt()) else part.width
            }
        }
    }
}

/** The sub-agents at work for a thread: their agents' logos, overlapping (three at most), and how many. */
@Composable
internal fun SubAgentsPill(running: List<SubAgent>) {
    if (running.isEmpty()) return
    val c = Trek.colors
    val logos = running.map { it.agent ?: AgentRef() }.distinctBy { it.logo ?: it.key }.take(3)
    Row(
        Modifier.clip(CircleShape).background(c.working.copy(alpha = 0.12f))
            .border(0.5.dp, c.working.copy(alpha = 0.28f), CircleShape)
            .clearAndSetSemantics { contentDescription = "${running.size} sub-agent${if (running.size == 1) "" else "s"} at work" }
            .padding(start = 3.dp, end = 7.dp, top = 2.dp, bottom = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy((-4.5).dp)) {
            for (a in logos) Box(Modifier.clip(RoundedCornerShape(Trek.corner(4.5f))).background(c.window).padding(1.dp)) {
                AgentLogo(a.logo ?: a.key, 15.dp)
            }
        }
        Spacer(Modifier.width(4.dp))
        Text(
            "${running.size}", style = TrekType.inter(12f, FontWeight.SemiBold).copy(fontFeatureSettings = TrekType.tabular),
            color = c.text.copy(alpha = 0.85f),
        )
    }
}

/** A computer's colour: Windows blue for a PC, the ink for a Mac. */
@Composable
internal fun MachineKind.tint(): Color = when (this) {
    MachineKind.WINDOWS -> Color(0xFF3B8EEA)
    MachineKind.LINUX -> Color(0xFFE0A030)
    MachineKind.MAC, MachineKind.UNKNOWN -> Trek.colors.text.copy(alpha = 0.85f)
}

/** What a computer is, as a mark: a laptop for a Mac or one that hasn't said, Windows' four panes, a terminal for Linux. */
@Composable
internal fun MachineMark(kind: MachineKind, size: Dp = 12.dp, label: String? = kind.word ?: "Computer") {
    val tint = kind.tint()
    Box(
        Modifier.size(size + 2.dp).then(if (label != null) Modifier.semantics { contentDescription = label } else Modifier),
        contentAlignment = Alignment.Center,
    ) {
        when (kind) {
            MachineKind.WINDOWS -> Box(
                Modifier.size(size * 0.92f).drawBehind {
                    val gap = this.size.width * 0.1f
                    val side = (this.size.width - gap) / 2
                    for (i in 0 until 4) drawRoundRect(
                        tint, Offset((i % 2) * (side + gap), (i / 2) * (side + gap)), Size(side, side), CornerRadius(side * 0.12f),
                    )
                },
            )
            MachineKind.LINUX -> Symbol(R.drawable.ic_terminal, size.value * 0.9f, tint)
            MachineKind.MAC, MachineKind.UNKNOWN -> Symbol(TrekSymbol.computer, size.value * 0.9f, tint, Modifier.wrapContentSize(unbounded = true))
        }
    }
}

/** A computer named with its mark, in a capsule washed with its colour. */
@Composable
internal fun MachineTag(name: String, kind: MachineKind, modifier: Modifier = Modifier, selected: Boolean = false, compact: Boolean = false) {
    val c = Trek.colors
    val tint = kind.tint()
    Row(
        modifier.heightIn(min = if (compact) 20.dp else 32.dp).clip(CircleShape)
            .background(tint.copy(alpha = if (selected) 0.24f else if (compact) 0.12f else 0.1f))
            .then(if (selected) Modifier.border(1.dp, tint.copy(alpha = 0.55f), CircleShape) else Modifier)
            .padding(horizontal = if (compact) 7.dp else 11.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        MachineMark(kind, if (compact) 10.dp else 12.dp, label = null)
        Text(
            if (compact) MachineNames.short(name) else name, maxLines = 1, overflow = TextOverflow.Ellipsis,
            style = TrekType.inter(if (compact) 12f else 15f, FontWeight.Medium), color = if (selected) c.text else c.text.copy(alpha = 0.85f),
        )
    }
}
