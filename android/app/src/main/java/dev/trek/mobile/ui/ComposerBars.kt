package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.StepWords
import dev.trek.mobile.model.SwitchWords
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.PendingSwitch
import dev.trek.mobile.proto.RunState
import dev.trek.mobile.proto.SwitchPreview
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.ui.cards.CardInk
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * Over the composer while a move to another agent waits for the next message, as the computer's
 * `switch_bar`: what happens, what goes with it (a tap away), and the way to stay.
 */
@Composable
fun SwitchBar(thread: ThreadSummary, pending: PendingSwitch, onStay: () -> Unit, onPreview: () -> Unit) {
    val c = Trek.colors
    val shape = RoundedCornerShape(16.dp)
    val (lead, rest) = SwitchWords.sentence(pending.to, thread.runState == RunState.WORKING)
    Column(
        Modifier.fillMaxWidth().clip(shape).background(c.surface).border(0.75.dp, c.text.copy(alpha = 0.12f), shape).padding(12.dp)
            .testTag("switch-bar"),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(Modifier.semantics(mergeDescendants = true) {}, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Icon(
                painterResource(TrekSymbol.handoff), null, tint = c.muted,
                modifier = Modifier.padding(top = 2.dp).size(sym(15f)),
            )
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(lead, style = TrekType.inter(15f, FontWeight.SemiBold), color = c.text)
                Text(rest, style = TrekType.footnote, color = c.muted)
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            BarButton("Stay on ${pending.from}", strong = true, onClick = onStay, modifier = Modifier.testTag("stay-on-agent"))
            BarButton("What goes with it", strong = false, onClick = onPreview, modifier = Modifier.testTag("switch-preview"))
        }
    }
}

/** A bar's button, as the limit bar's: the strong one on the cards' button colour, the rest quiet. */
@Composable
fun BarButton(title: String, strong: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier, shape: Shape = CircleShape) {
    val source = remember { MutableInteractionSource() }
    Box(
        modifier.heightIn(min = 32.dp).pressable(source, small = true).clip(shape)
            .background(if (strong) CardInk.button else Trek.colors.text.copy(alpha = 0.06f))
            .clickable(source, indication = null, role = Role.Button, onClick = onClick)
            .padding(horizontal = 12.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            title, style = TrekType.inter(13f, if (strong) FontWeight.SemiBold else FontWeight.Medium),
            color = if (strong) CardInk.onButton else Trek.colors.text, maxLines = 1,
        )
    }
}

/** What the next message carries to the new agent, as the computer's preview card shows it. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SwitchPreviewSheet(model: AppModel, key: String, onDismiss: () -> Unit) {
    val c = Trek.colors
    var preview by remember(key) { mutableStateOf<SwitchPreview?>(null) }
    LaunchedEffect(key) {
        try {
            preview = model.switchPreview(key)
        } catch (e: RequestFailed) {
            model.notice(e.message ?: "The computer didn't say what goes with it.")
        }
    }
    ModalBottomSheet(
        onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = false),
        containerColor = c.window,
    ) {
        Column(Modifier.fillMaxWidth().fillMaxHeight(0.94f).testTag("switch-preview-sheet")) {
            Box(Modifier.fillMaxWidth().padding(horizontal = 16.dp).height(44.dp)) {
                Text(
                    "Goes with your next message", style = TrekType.headline, color = c.text,
                    modifier = Modifier.align(Alignment.Center).semantics { heading() },
                )
                GlassCircle(R.drawable.ic_checkmark, "Done", onDismiss, Modifier.align(Alignment.CenterEnd))
            }
            Column(
                Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                val p = preview
                if (p == null) {
                    Box(Modifier.fillMaxWidth().padding(top = 40.dp), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator(Modifier.size(20.dp), color = c.muted, strokeWidth = 2.dp)
                    }
                } else {
                    Text("${StepWords.tokens(p.tokens)} of ${StepWords.tokens(p.budget)} tokens", style = TrekType.footnote, color = c.muted)
                    SelectionContainer {
                        Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                            p.text.split("\n\n").forEach { para ->
                                Text(para, style = TrekType.subheadline, color = c.text.copy(alpha = 0.85f), modifier = Modifier.fillMaxWidth())
                            }
                        }
                    }
                    p.left_out?.let { leftOut ->
                        HorizontalDivider(color = c.text.copy(alpha = 0.1f), thickness = 0.5.dp)
                        Text(leftOut, style = TrekType.footnote, color = c.muted)
                    }
                }
            }
        }
    }
}
