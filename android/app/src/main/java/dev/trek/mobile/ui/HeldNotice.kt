package dev.trek.mobile.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.HeldSend
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay

/**
 * Over what's typed, on the composer's own card: its computer didn't answer, and what can be done.
 * [room]: what its words may take; at the largest text they scroll rather than push the box away.
 * [onWake] wakes it and sends; null while no computer can wake it.
 */
@Composable
fun HeldNotice(held: HeldSend, h: HostUi, room: Dp, onWake: (() -> Unit)?, onTryNow: () -> Unit, onKeep: () -> Unit) {
    val c = Trek.colors
    val words = held.words(h)
    Column(Modifier.fillMaxWidth().padding(16.dp).testTag("held-notice"), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Column(
            Modifier.fillMaxWidth().heightIn(max = room).verticalScroll(rememberScrollState())
                // Said as it comes up and as it changes, not every second it counts.
                .semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
            verticalArrangement = Arrangement.spacedBy(5.dp),
        ) {
            val waking = held.stage as? HeldSend.Stage.Waking
            LineOrUnder(
                mark = {
                    if (waking != null) Spinner(c.muted, Modifier.size(16.dp).clearAndSetSemantics {})
                    else Symbol(if (held.stage == HeldSend.Stage.Asked && h.sleptAt != null) R.drawable.ic_moon_zzz else R.drawable.ic_wifi_exclamationmark, 16f, c.muted)
                },
                words = { Text(words.title, style = TrekType.inter(16f, FontWeight.SemiBold), color = c.text) },
                rest = waking?.let { { SoFar(it.since) } }, gap = 9.dp,
            )
            Text(
                buildAnnotatedString {
                    words.strong?.let { withStyle(SpanStyle(color = c.text)) { append(it) }; append(" ") }
                    append(words.text)
                },
                style = TrekType.subheadline, color = c.muted,
            )
        }
        val keep = "Keep as a draft" to listOf("Keep as\na draft")
        when (held.stage) {
            HeldSend.Stage.Asked ->
                if (onWake != null) InkButton("Wake ${h.name} and send", onWake, Modifier.fillMaxWidth().testTag("held-wake"), shorter = listOf("Wake and send", "Wake\nand send"))
                else QuietButton("Try now", onTryNow, Modifier.fillMaxWidth().testTag("held-try"), weight = FontWeight.SemiBold)
            is HeldSend.Stage.Waking -> QuietButton("Cancel", onKeep, Modifier.fillMaxWidth().testTag("held-cancel"), weight = FontWeight.SemiBold)
            is HeldSend.Stage.Failed ->
                if (onWake == null) QuietButton(keep.first, onKeep, Modifier.fillMaxWidth().testTag("held-keep"), weight = FontWeight.SemiBold, shorter = keep.second)
                else BoxWithConstraints {
                    // Side by side where each half holds its label whole; else the main one over the other.
                    val style = TrekType.inter(17f, FontWeight.SemiBold)
                    val measurer = rememberTextMeasurer()
                    val widest = listOf(keep.first, "Try again").maxOf { measurer.measure(it, style, maxLines = 1, softWrap = false).size.width }
                    val beside = constraints.maxWidth >= with(androidx.compose.ui.platform.LocalDensity.current) { 2 * widest + (2 * 40 + 8).dp.roundToPx() }
                    if (beside) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        QuietButton(keep.first, onKeep, Modifier.weight(1f).testTag("held-keep"), weight = FontWeight.SemiBold)
                        InkButton("Try again", onWake, Modifier.weight(1f).testTag("held-wake"))
                    } else Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        InkButton("Try again", onWake, Modifier.fillMaxWidth().testTag("held-wake"))
                        QuietButton(keep.first, onKeep, Modifier.fillMaxWidth().testTag("held-keep"), weight = FontWeight.SemiBold, shorter = keep.second)
                    }
                }
        }
    }
}

/** How long it's been, counting up. */
@Composable
private fun SoFar(since: Long) {
    val now by produceState(System.currentTimeMillis(), since) {
        while (true) {
            delay(1000 - (System.currentTimeMillis() - since).mod(1000L))
            value = System.currentTimeMillis()
        }
    }
    Text(
        HeldSend.soFar(now - since), style = TrekType.subheadline.copy(fontFeatureSettings = "tnum"), color = Trek.colors.muted,
        maxLines = 1, softWrap = false, modifier = Modifier.clearAndSetSemantics {},
    )
}

/**
 * A mark, words, and what goes at the end of their line ([rest]); under the words where the three
 * don't fit on one line. [beside]: at the end of the line all the same, the words wrapping beside it.
 */
@Composable
internal fun LineOrUnder(
    mark: @Composable () -> Unit, words: @Composable () -> Unit, rest: (@Composable () -> Unit)?, modifier: Modifier = Modifier,
    beside: Boolean = false, gap: Dp = 10.dp, under: Dp = 2.dp,
) = Layout(contents = listOf(mark, words, rest ?: {}), modifier.fillMaxWidth()) { (marks, said, rests), constraints ->
    val space = gap.roundToPx()
    val m = marks.map { it.measure(Constraints()) }
    val from = (m.maxOfOrNull { it.width } ?: 0) + space
    val room = (constraints.maxWidth - from).coerceAtLeast(0)
    val restWidth = rests.maxOfOrNull { it.maxIntrinsicWidth(Constraints.Infinity) } ?: 0
    val inLine = rests.isEmpty() || beside || said.maxOf { it.maxIntrinsicWidth(Constraints.Infinity) } + space + restWidth <= room
    val r = rests.map { it.measure(Constraints(maxWidth = room)) }
    val w = said.map { it.measure(Constraints(maxWidth = if (inLine && r.isNotEmpty()) (room - space - restWidth).coerceAtLeast(0) else room)) }
    val wordsHeight = w.maxOf { it.height }
    val restHeight = r.maxOfOrNull { it.height } ?: 0
    // Beside a line or two the mark stands in the middle; beside more, or what's under, with the first.
    val middle = inLine && r.isNotEmpty()
    val height = if (inLine) maxOf(wordsHeight, restHeight, m.maxOfOrNull { it.height } ?: 0) else wordsHeight + under.roundToPx() + restHeight
    layout(constraints.maxWidth, height) {
        val first = w.first()[FirstBaseline].takeIf { it != androidx.compose.ui.layout.AlignmentLine.Unspecified } ?: 0
        m.forEach { it.place(0, if (middle) (height - it.height) / 2 else (first - (it.height * 0.82f).toInt()).coerceAtLeast(0)) }
        w.forEach { it.place(from, if (inLine) (height - it.height) / 2 else 0) }
        r.forEach { if (inLine) it.place(constraints.maxWidth - it.width, (height - it.height) / 2) else it.place(from, wordsHeight + under.roundToPx()) }
    }
}
