package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.ThreadBarWords
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.RunState
import dev.trek.mobile.proto.ThreadAction
import dev.trek.mobile.ui.form.openUrl
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay

// The bars over the composer that say what stands in the thread's way, as the iPhone's
// ComposerBars.swift and ComposerNotes.swift.

/**
 * A pull request the thread opened is failing: what fails, and the way to hand it to the agent.
 * In its menu, whether the project sends failing checks by itself.
 */
@Composable
fun ChecksBar(model: AppModel, row: HostThread) {
    val c = Trek.colors
    val checks = row.thread.checks?.takeIf { it.bar } ?: return
    BarPanel("checks-bar", rim = c.failed.copy(alpha = 0.4f)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(Modifier.weight(1f).semantics(mergeDescendants = true) {}, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Box(Modifier.padding(top = 2.dp)) {
                    if (checks.sending) RingSpinner(13.dp) else Symbol(TrekSymbol.failed, 15f, c.failed)
                }
                BarText(ThreadBarWords.checksTitle(checks), if (checks.sending) "Reading the log…" else ThreadBarWords.checksDetail(checks), lines = 3)
            }
            if (row.thread.project?.isNone == false) ChecksMenu(model, row, auto = checks.auto)
        }
        if (!checks.sending) ChecksButtons(
            url = checks.url,
            onSend = { model.actions.sendFailedChecks(row) },
            onDismiss = { model.actions.dismissFailedChecks(row) },
        )
    }
}

/** Side by side with "View on GitHub" cut to "GitHub" where that's what fits, and wrapped at the largest text. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ChecksButtons(url: String, onSend: () -> Unit, onDismiss: () -> Unit) {
    val context = LocalContext.current
    val measurer = rememberTextMeasurer()
    val style = TrekType.inter(13f, FontWeight.SemiBold)
    val web = url.startsWith("https://") || url.startsWith("http://")
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        // Each button's words, its padding, and the space between two.
        val wide = with(LocalDensity.current) {
            listOf("Send to agent", "View on GitHub", "Dismiss").sumOf { measurer.measure(it, style, maxLines = 1).size.width }.toDp()
        } + 24.dp * 3 + 8.dp * 2
        val whole = wide <= maxWidth
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            PlainButton("Send to agent", strong = true, onSend, Modifier.testTag("checks-send"))
            if (web) PlainButton(if (whole) "View on GitHub" else "GitHub", strong = false, { openUrl(context, url) }, Modifier.testTag("checks-github"))
            PlainButton("Dismiss", strong = false, onDismiss, Modifier.testTag("checks-dismiss"))
        }
    }
}

/** Whether the project sends them by itself: the computer's project setting, off unless turned on (each go is a turn someone pays for). */
@Composable
private fun ChecksMenu(model: AppModel, row: HostThread, auto: Boolean) {
    val c = Trek.colors
    var open by remember { mutableStateOf(false) }
    val project = row.thread.project ?: return
    // The switch shows the settings page's own list, so that is asked for once.
    LaunchedEffect(row.hostId) {
        if (model.ui.value.hosts.firstOrNull { it.hostId == row.hostId }?.settings == null) {
            try { model.askSettings(row.hostId) } catch (_: RequestFailed) { }
        }
    }
    Box {
        // Drawn 28 dp, as the iPhone's; 48 dp to touch.
        Box(
            Modifier.size(28.dp).wrapContentSize(unbounded = true).size(48.dp)
                .clickable(remember { MutableInteractionSource() }, indication = null, role = Role.Button) { open = true }
                .semantics { contentDescription = "More for the failing checks" }.testTag("checks-menu"),
            contentAlignment = Alignment.Center,
        ) { Symbol(R.drawable.ic_ellipsis, 13f, c.muted) }
        DropdownMenu(open, { open = false }, shape = RoundedCornerShape(16.dp), containerColor = c.raised) {
            DropdownMenuItem(
                text = {
                    Column(Modifier.padding(vertical = 2.dp)) {
                        Text("Send by itself in ${project.name}", style = TrekType.body, color = c.text)
                        Text("Up to ${ThreadBarWords.AUTO_TRIES} tries a pull request", style = TrekType.footnote, color = c.muted)
                    }
                },
                leadingIcon = { Symbol(TrekSymbol.send, 15f, c.text) },
                trailingIcon = { if (auto) Symbol(R.drawable.ic_checkmark, 15f, c.text) },
                onClick = {
                    open = false
                    model.actions.sendChecksByItself(row.hostId, project.id, !auto)
                },
                modifier = Modifier.semantics { toggleableState = ToggleableState(auto) }.testTag("checks-auto"),
            )
        }
    }
}

/** The network failed the thread's turn: when the computer tries again, and Try now and Stop. */
@Composable
fun OfflineBar(model: AppModel, row: HostThread) {
    val wait = row.thread.offline_wait ?: return
    if (row.thread.runState == RunState.WORKING) return
    BarPanel("offline-bar") {
        Row(Modifier.semantics(mergeDescendants = true) {}, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Symbol(R.drawable.ic_wifi_slash, 15f, Trek.colors.caution, Modifier.padding(top = 2.dp))
            BarText("Offline", ThreadBarWords.offline(wait, rememberNow()))
        }
        if (model.actions.serves(row, Feature.LIMIT_ACTIONS)) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            PlainButton("Try now", strong = true, { model.actions.act(row, ThreadAction.TryAgain) }, Modifier.testTag("offline-try"))
            // A Stop, as the composer's: it still stops the turn if a try has just started.
            PlainButton("Stop", strong = false, { model.actions.stop(row) }, Modifier.testTag("offline-stop"))
        }
    }
}

/** While Muse may message the thread without asking: how long still, and the way to end it. */
@Composable
fun MuseHourBar(model: AppModel, row: HostThread) {
    val until = row.thread.muse_until ?: return
    val now by produceState(System.currentTimeMillis(), until) {
        while (true) { value = System.currentTimeMillis(); delay(15_000) }
    }
    val said = ThreadBarWords.muse(until, now) ?: return
    BarPanel("muse-hour") {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(said, style = TrekType.inter(15f, FontWeight.Medium), color = Trek.colors.text, modifier = Modifier.weight(1f))
            PlainButton(
                "End", strong = false, { model.actions.endMuseHour(row) },
                Modifier.semantics { contentDescription = "Have Muse ask again" }.testTag("muse-hour-end"),
            )
        }
    }
}

/** Under the bars, as the computer's status strip says it: another thread edits this folder. */
@Composable
fun FolderSharedLine() {
    val c = Trek.colors
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp).semantics(mergeDescendants = true) {}.testTag("folder-shared"),
        horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        Symbol(TrekSymbol.warning, 11f, c.caution)
        Text("Another thread is also editing this folder", style = TrekType.caption, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** A bar over the composer: a quiet panel, as [SwitchBar]'s. */
@Composable
private fun BarPanel(tag: String, rim: Color = Trek.colors.text.copy(alpha = 0.12f), content: @Composable ColumnScope.() -> Unit) {
    val shape = RoundedCornerShape(16.dp)
    Column(
        Modifier.fillMaxWidth().clip(shape).background(Trek.colors.surface).border(0.75.dp, rim, shape).padding(12.dp).testTag(tag),
        verticalArrangement = Arrangement.spacedBy(10.dp), content = content,
    )
}

/** A bar's title and the line under it. */
@Composable
private fun BarText(title: String, detail: String, lines: Int = Int.MAX_VALUE) {
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(title, style = TrekType.inter(15f, FontWeight.SemiBold), color = Trek.colors.text)
        Text(detail, style = TrekType.footnote, color = Trek.colors.muted, maxLines = lines, overflow = TextOverflow.Ellipsis)
    }
}

/** [BarButton] with a plain corner. */
@Composable
private fun PlainButton(title: String, strong: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) =
    BarButton(title, strong, onClick, modifier, RoundedCornerShape(10.dp))
