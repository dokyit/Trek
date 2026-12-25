package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.MessageText
import dev.trek.mobile.model.ModelNaming
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * Under a message, what Trek added to it for the agent, as the computer's transcript says it: who
 * it consults ("Consulting Sol · High · advice, then implement", with their logos), that it asked
 * for a restatement first, and the editor context it carried. As the iPhone's `MessageNotes`.
 */
@Composable
fun MessageNotes(parts: MessageText, agents: List<AgentOption>) {
    if (!parts.hasNotes) return
    val c = Trek.colors
    val style = TrekType.caption
    Column(
        Modifier.fillMaxWidth().padding(start = 48.dp).testTag("message-notes"),
        horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        parts.bot?.let { Text("Sent with $it’s instructions", style = style, color = c.muted) }
        if (parts.context.isNotEmpty() || parts.ask) {
            Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                if (parts.ask) Note("Ask", R.drawable.ic_questionmark_bubble)
                parts.context.take(4).forEach { Note(it, if (it == "Terminal") R.drawable.ic_apple_terminal else R.drawable.ic_doc_text) }
                if (parts.context.size > 4) Note("+${parts.context.size - 4}", null)
            }
        }
        parts.consult?.let { consult ->
            Row(Modifier.semantics(mergeDescendants = true) {}, horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                Row(horizontalArrangement = Arrangement.spacedBy((-4).dp)) {
                    consult.agents.take(4).forEach { key -> AgentLogo(agents.firstOrNull { it.key == key }?.logo ?: key, size = 13.dp) }
                }
                Text(
                    consult.line { who -> name(who, agents) }, style = style, color = c.muted,
                    maxLines = 2, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.End,
                )
            }
        }
        if (parts.restate) {
            Row(Modifier.semantics(mergeDescendants = true) {}.testTag("restate-note"), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                Icon(painterResource(R.drawable.lucide_message_square_quote), null, tint = c.muted, modifier = Modifier.size(lucide(10f)))
                Text("Asked to restate it first", style = style, color = c.muted)
            }
        }
    }
}

/** A chip for what the editor's side bar sent along ("main.rs", "Terminal", "Ask"). */
@Composable
private fun Note(text: String, icon: Int?) {
    val c = Trek.colors
    Row(
        Modifier.height(20.dp).background(c.surface, CircleShape).border(0.5.dp, c.border, CircleShape).padding(horizontal = 7.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) Icon(painterResource(icon), null, tint = c.muted, modifier = Modifier.size(sym(10f)))
        Text(text, style = TrekType.caption, color = c.muted, maxLines = 1)
    }
}

/** A consultant's model by the name its agent gives it ("Sol"), else its id. */
private fun name(c: MessageText.Consultant, agents: List<AgentOption>): String {
    val models = agents.firstOrNull { it.key == c.agent }?.models.orEmpty()
    return models.firstOrNull { ModelNaming.same(c.model, it.id) || ModelNaming.same(it.id, c.model) }?.label?.ifEmpty { null } ?: c.model
}
