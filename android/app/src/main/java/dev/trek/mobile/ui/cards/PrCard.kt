package dev.trek.mobile.ui.cards

import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.CardWords
import dev.trek.mobile.model.baseOrMain
import dev.trek.mobile.model.cancelledDetail
import dev.trek.mobile.model.checksCancelled
import dev.trek.mobile.model.checksCounted
import dev.trek.mobile.model.checksState
import dev.trek.mobile.model.conflictsTitle
import dev.trek.mobile.model.earlierCommits
import dev.trek.mobile.model.mergeMessage
import dev.trek.mobile.model.mergeQuestion
import dev.trek.mobile.model.mergedDetail
import dev.trek.mobile.model.openFailure
import dev.trek.mobile.model.readyDetail
import dev.trek.mobile.model.showsChecks
import dev.trek.mobile.proto.CardAction
import dev.trek.mobile.proto.CardCommit
import dev.trek.mobile.proto.CardPhase
import dev.trek.mobile.proto.RemoteCard
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * A pull request the agent opened, watches or merges, as the computer's card follows it: being made
 * (the step it's on), its checks ticking while they run, its commits once there's nothing to wait
 * for, and the outcome: conflicts (Resolve conflicts, then the files clearing), ready to merge
 * (Merge), merging, merged.
 */
@Composable
fun PrCard(card: RemoteCard, act: CardAct?) {
    // A button pressed here: busy until the computer's next update of the card says how it went.
    var pressed by remember(card) { mutableStateOf<CardAction?>(null) }
    var confirming by remember { mutableStateOf(false) }
    fun press(a: CardAction) {
        pressed = a
        // Refused: the button comes back (the notice says why).
        act?.invoke(a) { refused -> if (refused != null && pressed == a) pressed = null }
    }
    CardFrame(card, prHeader(card), content = { PrMiddle(card) }, footer = {
        PrOutcome(card, act, pressed, onResolve = { press(CardAction.RESOLVE) }, onMerge = { confirming = true }, onRerun = { press(CardAction.RERUN) })
    })
    if (confirming) {
        val c = Trek.colors
        AlertDialog(
            onDismissRequest = { confirming = false },
            containerColor = c.raised,
            title = { Text(card.mergeQuestion, style = TrekType.headline, color = c.text) },
            text = { Text(card.mergeMessage, style = TrekType.subheadline, color = c.muted) },
            confirmButton = {
                TextButton(onClick = { confirming = false; press(CardAction.MERGE) }, modifier = Modifier.testTag("confirm-merge")) {
                    Text("Merge", style = TrekType.headline, color = c.text)
                }
            },
            dismissButton = { TextButton(onClick = { confirming = false }) { Text("Cancel", style = TrekType.body, color = c.text) } },
        )
    }
}

private fun prHeader(card: RemoteCard): HeaderSpec {
    val (icon, hue) = when (card.phase) {
        CardPhase.MERGED -> R.drawable.card_git_merge to CardHue.PURPLE
        CardPhase.CREATING, CardPhase.CLOSED -> R.drawable.card_git_pull_request to null
        CardPhase.FAILED -> R.drawable.card_git_pull_request to CardHue.RED
        else -> R.drawable.card_git_pull_request to CardHue.GREEN
    }
    val badge = when (card.phase) {
        CardPhase.MERGED -> Badge("Merged", CardHue.PURPLE, R.drawable.card_git_merge)
        CardPhase.CLOSED -> Badge("Closed")
        CardPhase.CREATING, CardPhase.FAILED -> null
        else -> card.number?.let { Badge("Open", CardHue.GREEN, R.drawable.card_git_pull_request) }
    }
    val meta = buildList {
        if (card.head.isNotEmpty()) { add(Meta.Pill(card.head)); add(Meta.Arrow) }
        if (card.base.isNotEmpty()) add(Meta.Pill(card.base))
        card.commits?.takeIf { it > 0 }?.let { add(Meta.Words("$it commit${if (it == 1) "" else "s"}")) }
        val a = card.added ?: 0
        val r = card.removed ?: 0
        if (a > 0 || r > 0) add(Meta.Lines(a, r))
    }
    return HeaderSpec(icon, hue, card.title.ifEmpty { "Pull request" }, card.number?.let { "#$it" }, restMuted = true, badge = badge, meta = meta)
}

@Composable
private fun PrMiddle(card: RemoteCard) {
    when {
        card.phase == CardPhase.CREATING -> {
            CardDivider()
            CardStep(card.step.ifEmpty { "Opening the pull request" })
        }
        card.showsChecks -> {
            CardDivider()
            Column(Modifier.padding(bottom = 6.dp)) {
                CardSectionLabel("CHECKS (${card.checksCounted})", card.checksState)
                for (c in card.checks) CardJobRow(c.state, c.name)
            }
        }
        card.history.isNotEmpty() -> {
            CardDivider()
            Column(Modifier.padding(bottom = 6.dp)) {
                CardSectionLabel("COMMITS (${card.commits ?: card.history.size})", null)
                val now = cardNow(false)
                for (c in card.history.take(3)) CommitRow(c, merged = card.phase == CardPhase.MERGED, now = now)
                val more = card.earlierCommits
                if (more > 0) {
                    Box(Modifier.fillMaxWidth().heightIn(min = 24.dp).padding(start = 39.dp), contentAlignment = Alignment.CenterStart) {
                        Text("$more earlier", style = TrekType.inter(12f), color = Trek.colors.muted)
                    }
                }
            }
        }
    }
}

@Composable
private fun CommitRow(c: CardCommit, merged: Boolean, now: Long) {
    val muted = Trek.colors.muted
    Row(
        Modifier.fillMaxWidth().heightIn(min = 32.dp).padding(start = 18.dp, end = 14.dp).semantics(mergeDescendants = true) {},
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(13.dp),
    ) {
        Box(Modifier.size(8.dp).clip(CircleShape).background(if (merged) CardHue.PURPLE.mark() else CardHue.BLUE.mark()))
        Text(c.title, style = TrekType.inter(14f), color = Trek.colors.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(c.oid.take(6), style = TrekType.mono(12f), color = muted, maxLines = 1)
            c.committedMs?.takeIf { it > 0 }?.let {
                Text("· " + CardWords.shortAgo(it, now), style = TrekType.inter(12f), color = muted, maxLines = 1)
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PrOutcome(card: RemoteCard, act: CardAct?, pressed: CardAction?, onResolve: () -> Unit, onMerge: () -> Unit, onRerun: () -> Unit) {
    val base = card.baseOrMain
    val uri = LocalUriHandler.current
    val failure = card.openFailure
    when {
        card.phase == CardPhase.CONFLICTED -> {
            CardDivider()
            CardOutcome(
                R.drawable.card_triangle_alert, CardHue.CAUTION, card.conflictsTitle, "The same lines changed on $base",
                files = {
                    FlowRow(
                        Modifier.padding(start = 39.dp), horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp), itemVerticalAlignment = Alignment.CenterVertically,
                    ) {
                        for (p in card.resolved.take(4)) ConflictChip(p, resolved = true)
                        for (p in card.conflicts.take(4)) ConflictChip(p, resolved = false)
                        val more = card.resolved.size + card.conflicts.size - minOf(4, card.resolved.size) - minOf(4, card.conflicts.size)
                        if (more > 0) Box(Modifier.heightIn(min = 26.dp), contentAlignment = Alignment.Center) {
                            Text("+$more more", style = TrekType.inter(12f), color = Trek.colors.muted)
                        }
                    }
                },
                actions = {
                    if (card.resolving || pressed == CardAction.RESOLVE) {
                        CardActions { CardButton(CardButtonSpec("Resolving", ButtonLook.Busy)) }
                    } else if (CardAction.RESOLVE in card.actions && act != null) {
                        CardActions { CardButton(CardButtonSpec("Resolve conflicts", ButtonLook.Dark, onClick = onResolve)) }
                    }
                },
            )
        }
        card.phase == CardPhase.READY || card.phase == CardPhase.MERGING -> {
            CardDivider()
            // Merge, or Merging once pressed (here or on the computer).
            val merge = when {
                card.phase == CardPhase.MERGING || card.merging || pressed == CardAction.MERGE -> CardButtonSpec("Merging", ButtonLook.Busy)
                CardAction.MERGE in card.actions && act != null -> CardButtonSpec("Merge", ButtonLook.Dark, R.drawable.card_git_merge, onMerge)
                else -> null
            }
            CardOutcome(R.drawable.card_check, CardHue.GREEN, "Ready to merge", card.readyDetail, inline = merge)
        }
        card.phase == CardPhase.MERGED -> {
            CardDivider()
            CardOutcome(R.drawable.card_git_merge, CardHue.PURPLE, "Merged into $base", card.mergedDetail(cardNow(false)))
        }
        card.phase == CardPhase.CLOSED -> {
            CardDivider()
            CardOutcome(R.drawable.card_circle_x, null, "Closed unmerged", CardWords.ago(maxOf(card.phaseAtMs, card.createdMs), cardNow(false)))
        }
        card.phase == CardPhase.FAILED -> {
            CardDivider()
            CardOutcome(R.drawable.card_triangle_alert, CardHue.RED, "Couldn't open the pull request", card.step)
        }
        failure != null -> {
            // A merge that failed, or checks that are red: what went wrong, and where to look.
            CardDivider()
            CardOutcome(
                R.drawable.card_triangle_alert, CardHue.RED, failure.first, failure.second,
                inline = card.url?.let { url -> CardButtonSpec("View", ButtonLook.Link(CardHue.RED)) { runCatching { uri.openUri(url) } } },
            )
        }
        card.checksCancelled -> {
            CardDivider()
            CardOutcome(
                R.drawable.card_circle_x, null, card.step, card.cancelledDetail,
                actions = {
                    if (pressed == CardAction.RERUN) {
                        CardActions { CardButton(CardButtonSpec("Running again", ButtonLook.Busy)) }
                    } else if (CardAction.RERUN in card.actions && act != null) {
                        CardActions { CardButton(CardButtonSpec("Run again", ButtonLook.Dark, onClick = onRerun)) }
                    }
                },
            )
        }
    }
}

/** A conflicting file: its language's tag and name, with a green tick once resolved. */
@Composable
private fun ConflictChip(path: String, resolved: Boolean) {
    val c = Trek.colors
    val name = path.substringAfterLast('/')
    val dot = name.lastIndexOf('.')
    val ext = if (dot > 0) name.substring(dot + 1).uppercase() else ""
    val hairline = CardInk.hairline
    Row(
        Modifier.heightIn(min = 26.dp).clip(CircleShape).background(c.window)
            .border(1.dp, hairline.copy(alpha = hairline.alpha * 0.8f), CircleShape)
            .padding(horizontal = 10.dp)
            .semantics(mergeDescendants = true) { stateDescription = if (resolved) "resolved" else "conflicting" },
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (ext.isNotEmpty() && ext.length <= 4) {
            val blue = CardHue.BLUE.text()
            Text(ext, style = TrekType.mono(10f, FontWeight.Bold), color = blue.copy(alpha = 0.8f))
        }
        Text(name, style = TrekType.inter(13f), color = c.text.copy(alpha = 0.72f), maxLines = 1)
        if (resolved) CardIcon(R.drawable.card_check, 11.dp, CardHue.GREEN.text())
    }
}
