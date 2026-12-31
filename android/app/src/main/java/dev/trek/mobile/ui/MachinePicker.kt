package dev.trek.mobile.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import dev.trek.mobile.R
import dev.trek.mobile.model.UiState
import dev.trek.mobile.ui.theme.Trek

/**
 * Which paired machine the screen shows, in its bar, for screens one machine at a time. Hidden with
 * a single one. [computersOnly]: this phone is left out, where only a computer has what it shows.
 */
@Composable
internal fun MachinePicker(ui: UiState, onPick: (String) -> Unit, onGlass: Boolean = false, computersOnly: Boolean = false) {
    val hosts = if (computersOnly) ui.computers else ui.hosts
    val current = if (computersOnly) ui.computer else ui.selected
    if (hosts.size < 2) return
    var open by remember { mutableStateOf(false) }
    Box {
        GlassCircle("Machine", { open = true }, Modifier.testTag("machine-picker"), onGlass = onGlass) {
            Symbol(TrekSymbol.computer, BarSymbol, Trek.colors.muted)
        }
        TrekMenu(open, { open = false }) {
            for (h in hosts) CheckRow(
                h.name, h.hostId == current?.hostId, if (h.connected) TrekSymbol.computer else R.drawable.ic_wifi_exclamationmark,
            ) {
                open = false
                onPick(h.hostId)
            }
        }
    }
}
