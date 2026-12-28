package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.CloneRun
import dev.trek.mobile.model.CloneSource
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.ui.form.FormField
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.integrations.BotFormCard
import dev.trek.mobile.ui.integrations.BotFormError
import dev.trek.mobile.ui.integrations.BotFormPage
import dev.trek.mobile.ui.integrations.BotFormPart
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/**
 * Clone a repository onto a computer, as its own Clone from GitHub does: what, and the folder
 * there. Closing it leaves the clone running. [onCloned]: the project it became, once it's in the
 * computer's list.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun CloneSheet(model: AppModel, host: HostUi, onCloned: (String) -> Unit, onDismiss: () -> Unit) {
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    val focus = remember { FocusRequester() }
    val focused = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    val ui by model.ui.collectAsStateWithLifecycle()
    val runs by model.clones.runs.collectAsStateWithLifecycle()

    var typed by rememberSaveable { mutableStateOf("") }
    // The folder typed; null while it follows the repository's name.
    var folder by rememberSaveable { mutableStateOf<String?>(null) }
    // Clone was pressed with something that isn't a repository.
    var asked by rememberSaveable { mutableStateOf(false) }
    // This sheet's clone, not how the one before it ended. One already running when it opened is its too.
    var started by rememberSaveable { mutableStateOf(model.clones.runs.value[host.hostId]?.running == true) }

    val source = CloneSource.of(typed)
    val into = CloneSource.folder(folder?.takeIf { it.isNotBlank() } ?: source?.folder.orEmpty())
    val run = runs[host.hostId]?.takeIf { it.running || started }
    val running = run?.running == true
    // Cloned, and in the list: the sheet has done what it's for.
    val ready = run?.project?.takeIf { id -> ui.projects[host.hostId].orEmpty().any { it.id == id } }

    fun close() {
        // Whatever cuts the slide short (a finger on the sheet), it closes.
        scope.launch { try { state.hide() } finally { onDismiss() } }
    }
    fun start() {
        asked = true
        if (running || source == null || into.isEmpty()) return
        focused.clearFocus()
        keyboard?.hide()
        started = true
        model.clones.start(host.hostId, source, into)
    }

    // While it's up it says how the clone goes; closed, a toast says how it ended.
    DisposableEffect(host.hostId) {
        model.clones.shown(host.hostId, true)
        onDispose { model.clones.shown(host.hostId, false) }
    }
    LaunchedEffect(ready) {
        if (ready != null) {
            onCloned(ready)
            close()
        }
    }
    LaunchedEffect(Unit) {
        // Typed into at once, as soon as the sheet is up.
        snapshotFlow { state.currentValue }.first { it == SheetValue.Expanded }
        if (!started && runCatching { focus.requestFocus() }.isSuccess) keyboard?.show()
    }

    FullSheet(state, onDismiss, Trek.colors.window, Modifier.testTag("clone-sheet")) {
        CompositionLocalProvider(LocalInSheet provides true) {
            BotFormPage("Clone a project", ::close, Modifier.padding(top = 10.dp).imePadding(), closes = true, action = {
                BarWords("Clone", FontWeight.SemiBold, !running && typed.isNotEmpty(), Modifier.testTag("clone"), ::start)
            }) {
                val wrong = asked && source == null
                BotFormPart("Repository", if (wrong) null else "${host.name} clones it with its own git, signed in as it is there.") {
                    BotFormCard {
                        FormField(
                            "owner/repo or URL", typed, { typed = it; asked = false }, Modifier.focusRequester(focus).padding(horizontal = 14.dp, vertical = 15.dp),
                            url = true, style = TrekType.subheadline, tag = "clone-repository", onDone = ::start, enabled = !running, said = "Repository",
                        )
                    }
                    if (wrong) BotFormError("Type the repository as owner/repo, or paste its URL.")
                }
                BotFormPart("Folder on ${host.name}") {
                    BotFormCard {
                        FormField(
                            source?.folder ?: "~/repo", folder ?: source?.folder.orEmpty(), { folder = it }, Modifier.padding(horizontal = 14.dp, vertical = 15.dp),
                            plain = true, style = TrekType.mono(14f), tag = "clone-folder", enabled = !running, said = "Folder on ${host.name}",
                        )
                    }
                }
                if (run?.error != null) SelectionContainer(Modifier.testTag("clone-error")) { BotFormError(run.error) }
                else if (run != null) CloneProgress(run)
            }
        }
    }
}

/** How far it has come: git's own last line, and a bar where that says a percentage. */
@Composable
private fun CloneProgress(run: CloneRun) {
    val c = Trek.colors
    Column(
        Modifier.fillMaxWidth().testTag("clone-progress").semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(if (run.project == null) "Cloning ${run.name} into ${run.folder}" else "Adding ${run.name}", style = TrekType.subheadline, color = c.text)
        val fraction = run.fraction
        if (fraction == null) Spinner() else Box(
            Modifier.fillMaxWidth().height(4.dp).clip(RoundedCornerShape(2.dp)).background(c.text.copy(alpha = 0.12f))
                .semantics { progressBarRangeInfo = ProgressBarRangeInfo(fraction, 0f..1f) },
        ) { Box(Modifier.fillMaxWidth(fraction).fillMaxHeight().background(c.text)) }
        if (run.line.isNotEmpty()) Text(run.line, style = TrekType.mono(12f), color = c.muted, maxLines = 2, overflow = TextOverflow.Ellipsis)
        Text("You can close this. It goes on there.", style = TrekType.footnote, color = c.muted)
    }
}
