package dev.trek.mobile.ui

import dev.trek.mobile.ui.form.SmallSpinner
import dev.trek.mobile.ui.form.Spinner
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.draw.clip
import androidx.compose.runtime.remember
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.clickable
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.AppUpdate
import dev.trek.mobile.model.PhoneUpdate
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * A newer Trek for this phone, above the threads (and in Settings): what's new in a line, "Update
 * now" where the computer builds and installs on request, "Later"; then how the update goes, and
 * why it didn't in the computer's words. [offersLater]: Settings shows it for as long as there's
 * an update, with nothing to put off there.
 */
@Composable
internal fun UpdateCard(model: AppModel, update: AppUpdate.Available, progress: PhoneUpdate?, modifier: Modifier = Modifier, offersLater: Boolean = true) {
    val c = Trek.colors
    val state = progress?.state
    Column(
        modifier.fillMaxWidth().glass(RoundedCornerShape(Trek.corner(16f))).padding(14.dp).testTag("update-card"),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Box(Modifier.width(20.dp), contentAlignment = Alignment.Center) {
                when (state) {
                    null -> Symbol(TrekSymbol.update, 17f, c.link)
                    PhoneUpdate.State.INSTALLED -> Symbol(TrekSymbol.done, 17f, c.done)
                    PhoneUpdate.State.FAILED -> Symbol(TrekSymbol.alert, 17f, c.failed)
                    else -> Spinner(SmallSpinner)
                }
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(UpdateWords.title(update, progress), style = TrekType.inter(15f, FontWeight.SemiBold), color = c.text)
                Text(UpdateWords.detail(update, progress), style = TrekType.footnote, color = if (state == PhoneUpdate.State.FAILED) c.failed else c.muted)
            }
        }
        // Above the threads, closing puts the offer off too (as "Later"): it was just tried.
        val close = { if (offersLater) model.later(update) else model.closeUpdate() }
        val asks = update.canUpdate && (state == null || state == PhoneUpdate.State.FAILED)
        val leaves = when (state) {
            null -> if (offersLater) "Later" else null
            PhoneUpdate.State.FAILED, PhoneUpdate.State.INSTALLED -> "Close"
            else -> null
        }
        if (asks || leaves != null) Row(Modifier.padding(start = 30.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            if (asks) CardWord(if (state == null) "Update now" else "Try again", { model.updatePhone(update) }, filled = true, Modifier.testTag("update-now"))
            leaves?.let { CardWord(it, close, filled = false, Modifier.testTag("update-later")) }
        }
    }
}

/** The card's words, as its state has them. */
internal object UpdateWords {
    fun title(update: AppUpdate.Available, progress: PhoneUpdate?): String {
        val version = progress?.version ?: update.version
        return when (progress?.state) {
            null, PhoneUpdate.State.FAILED -> "Trek $version is available"
            PhoneUpdate.State.INSTALLED -> "Trek $version is installed"
            else -> "Updating to Trek $version"
        }
    }

    /** What's new, else how it gets here; while it runs, where it is. */
    fun detail(update: AppUpdate.Available, progress: PhoneUpdate?): String {
        if (progress != null) return progress.text
        if (update.canUpdate) return update.note ?: "${update.mac} builds it and installs it on this ${ThisDevice.NOUN}. Trek closes while it installs."
        val note = update.note?.let { "$it " } ?: ""
        return "${note}Update available — your Mac will install it over Wi-Fi. Keep the ${ThisDevice.NOUN} on the same Wi-Fi as ${update.mac}, or plugged in."
    }
}

/** A button of a word on the card: the ink filled, or glass. */
@Composable
private fun CardWord(text: String, onClick: () -> Unit, filled: Boolean, modifier: Modifier) {
    val c = Trek.colors
    val source = remember { MutableInteractionSource() }
    Box(
        modifier.pressable(source).then(if (filled) Modifier.clip(CircleShape).background(Brush.verticalGradient(listOf(c.text.lit(0.10f), c.text))) else Modifier.glass(CircleShape, onCard = true))
            .clickable(source, null, role = Role.Button, onClick = onClick).heightIn(min = 33.dp).padding(horizontal = 12.5.dp),
        contentAlignment = Alignment.Center,
    ) { Text(text, style = TrekType.inter(15f, if (filled) FontWeight.SemiBold else FontWeight.Normal), color = if (filled) c.window else c.text, maxLines = 1) }
}
