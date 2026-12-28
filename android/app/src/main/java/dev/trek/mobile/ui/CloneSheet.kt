package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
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
import dev.trek.mobile.ui.form.FooterText
import dev.trek.mobile.ui.form.FormField
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.Prose
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.form.formGround
import dev.trek.mobile.ui.form.label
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
    val into = CloneSource.folder(folder ?: source?.folder.orEmpty())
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

    FullSheet(state, onDismiss, Trek.colors.formGround, Modifier.testTag("clone-sheet")) {
        CompositionLocalProvider(LocalInSheet provides true) {
            FormPage(
                "Clone a project", inset = true, tabs = false, onClose = ::close,
                trailing = { BarWords("Clone", FontWeight.SemiBold, !running && typed.isNotEmpty(), Modifier.testTag("clone"), ::start) },
            ) {
                sectionOver(
                    "Repository",
                    footer = {
                        if (asked && source == null) Prose("Type the repository as owner/repo, or paste its URL.", TrekType.footnote, Trek.colors.failed)
                        else FooterText("${host.name} clones it with its own git, signed in as it is there.")
                    },
                    key = "repository",
                ) {
                    row {
                        FormField(
                            "owner/repo or URL", typed, { typed = it; asked = false }, Modifier.weight(1f).focusRequester(focus),
                            url = true, tag = "clone-repository", onDone = ::start, enabled = !running, said = "Repository",
                        )
                    }
                }
                section("Folder on ${host.name}", key = "folder") {
                    row {
                        FormField(
                            source?.folder ?: "~/repo", folder ?: source?.folder.orEmpty(), { folder = it }, Modifier.weight(1f),
                            plain = true, style = TrekType.mono(15f), tag = "clone-folder", enabled = !running, said = "Folder on ${host.name}",
                        )
                    }
                }
                if (run != null) section(key = "run") {
                    if (run.error != null) row(tag = "clone-error") { CloneFailed(run.error) }
                    else row(oneStop = true, tag = "clone-progress") { CloneProgress(run) }
                }
            }
        }
    }
}

@Composable
private fun CloneFailed(why: String) {
    val c = Trek.colors
    Symbol(TrekSymbol.warning, 17f, c.failed, Modifier.padding(end = 12.dp))
    SelectionContainer { Text(why, style = TrekType.body, color = c.failed) }
}

/** How far it has come: git's own last line, and a bar where that says a percentage. */
@Composable
private fun CloneProgress(run: CloneRun) {
    val c = Trek.colors
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(if (run.project == null) "Cloning ${run.name} into ${run.folder}" else "Adding ${run.name}", style = TrekType.body, color = c.label)
        val fraction = run.fraction
        if (fraction == null) Spinner() else Box(
            Modifier.fillMaxWidth().height(4.dp).clip(RoundedCornerShape(2.dp)).background(c.text.copy(alpha = 0.12f))
                .semantics { progressBarRangeInfo = ProgressBarRangeInfo(fraction, 0f..1f) },
        ) { Box(Modifier.fillMaxWidth(fraction).fillMaxHeight().background(c.text)) }
        if (run.line.isNotEmpty()) Text(run.line, style = TrekType.mono(12f), color = c.muted, maxLines = 2, overflow = TextOverflow.Ellipsis)
        Text("You can close this. It goes on there.", style = TrekType.footnote, color = c.muted)
    }
}
