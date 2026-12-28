package dev.trek.mobile.ui.integrations

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.proto.BotLook
import dev.trek.mobile.proto.BotRow
import dev.trek.mobile.ui.Symbol
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * Which of Trek's characters a bot is, as the computer's own form of it has it: the bot as it
 * will stand, the eight under it, and each plain or in its own thing. Another character keeps the
 * outfit of the one before. `pal` null: it has a picture of the user's own, picked
 * on the computer, or it's a new one (`bot` null) and none was picked.
 */
@Composable
internal fun BotLookPicker(model: AppModel, host: String, bot: BotRow?, pal: Int?, pick: (Int) -> Unit) {
    val look = pal?.let(BotLook::forRole)
    val dressed = look?.dressed ?: true
    fun row(id: String, look: BotLook?) = BotRow(id, bot?.name.orEmpty(), "trek", on = true, look = look)
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Box(Modifier.then(if (look != null) Modifier.botGround(106f) else Modifier).clearAndSetSemantics {}) {
            if (look == null && bot == null) BotOutline(96)
            else Character(model, host, if (look == null) bot!!.copy(look = null) else row("look", look), 96, true)
        }
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            // All eight in a line where there's room, else in two.
            val across = if (maxWidth >= 600.dp) 8 else 4
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                for (line in BotLook.characters.chunked(across)) Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    for (character in line) {
                        val choice = BotLook(character, dressed)
                        Choice(look?.character == character, Modifier.weight(1f).testTag("pick-$character").semantics { contentDescription = character.replaceFirstChar { it.uppercase() } },
                            { choice.number?.let(pick) }) {
                            Box(Modifier.fillMaxWidth().padding(vertical = 6.dp).clearAndSetSemantics {}, contentAlignment = Alignment.Center) { Character(model, host, row("pick-$character", choice), 52) }
                        }
                    }
                }
            }
        }
        if (look != null) Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            for (on in listOf(false, true)) {
                val choice = look.copy(dressed = on)
                Choice(look.dressed == on, Modifier.testTag("wear-$on"), { choice.number?.let(pick) }) {
                    Row(Modifier.heightIn(min = 48.dp).padding(start = 8.dp, end = 14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        Box(Modifier.clearAndSetSemantics {}) { Character(model, host, row("wear-$on", choice), 32) }
                        Text(if (on) look.wears else "Plain", style = TrekType.subheadline, color = Trek.colors.text)
                    }
                }
            }
        }
    }
}

@Composable
private fun Choice(on: Boolean, modifier: Modifier, pick: () -> Unit, content: @Composable () -> Unit) {
    val shape = RoundedCornerShape(Trek.corner(10f))
    Box(modifier.clip(shape).then(if (on) Modifier.border(1.5.dp, Trek.colors.text, shape) else Modifier)
        .selectable(on, role = Role.RadioButton, onClick = pick), contentAlignment = Alignment.Center) { content() }
}

/** Where a character will stand and none does yet: Your own. `plus`: it's a row to start one from. */
@Composable
internal fun BotOutline(size: Int, plus: Boolean = false) {
    val c = Trek.colors
    val big = size > 60
    Box(Modifier.size(size.dp).padding((size * .07f).dp).drawBehind {
        val width = (if (big) 1.5f else 1.2f).dp.toPx()
        val dash = if (big) floatArrayOf(6.dp.toPx(), 5.dp.toPx()) else floatArrayOf(4.dp.toPx(), 3.5.dp.toPx())
        drawCircle(c.muted.copy(alpha = .6f), (this.size.minDimension - width) / 2, Offset(this.size.width / 2, this.size.height / 2),
            style = Stroke(width, pathEffect = PathEffect.dashPathEffect(dash)))
    }.clearAndSetSemantics {}, contentAlignment = Alignment.Center) { if (plus) Symbol(R.drawable.ic_plus, size * .32f, c.muted) }
}
