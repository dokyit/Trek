package dev.trek.mobile.ui.settings

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.collapse
import androidx.compose.ui.semantics.expand
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.Feedback
import dev.trek.mobile.model.FeedbackDiagnostics
import dev.trek.mobile.model.FeedbackFailed
import dev.trek.mobile.model.FeedbackKind
import dev.trek.mobile.model.FeedbackSender
import dev.trek.mobile.model.HttpFeedback
import dev.trek.mobile.model.PostHogProject
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.form.FormField
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.Segments
import dev.trek.mobile.ui.form.action
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.openUrl
import dev.trek.mobile.ui.form.toggle
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import dev.trek.mobile.ui.TrekSymbol
import kotlinx.coroutines.launch

/**
 * Settings › Send feedback…: the computer's form, on the phone. What it sends is said in a line,
 * and shown whole on request, before it goes; without a key the button copies the report instead.
 * The iPhone's `FeedbackView`.
 */
@Composable
fun FeedbackPage(model: AppModel, nav: Nav, sender: FeedbackSender = HttpFeedback) {
    val ui by model.ui.collectAsStateWithLifecycle()
    // The demo sends nothing.
    val project = if (ui.demo) null else PostHogProject.compiled
    var kind by rememberSaveable { mutableStateOf(FeedbackKind.bug) }
    var message by rememberSaveable { mutableStateOf("") }
    var email by rememberSaveable { mutableStateOf("") }
    var diagnostics by rememberSaveable { mutableStateOf(true) }
    var open by rememberSaveable { mutableStateOf(false) }
    var sent by rememberSaveable { mutableStateOf(false) }
    var sending by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    var failure by remember { mutableStateOf<String?>(null) }
    var copied by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val clipboard = LocalClipboardManager.current
    val context = LocalContext.current
    val shown = Feedback(kind, message, email, if (diagnostics) FeedbackDiagnostics.here else null)

    fun check(): Boolean {
        problem = shown.problem
        return problem == null
    }
    fun copy() {
        if (!check()) return
        clipboard.setText(AnnotatedString(shown.report))
        copied = true
    }
    fun submit() {
        if (!check()) return
        if (project == null) return copy()
        sending = true
        scope.launch {
            try {
                shown.send(project, sender)
                failure = null
                sent = true
            } catch (e: FeedbackFailed) {
                failure = e.message
            } finally {
                sending = false
            }
        }
    }

    FormPage("Send feedback", nav::pop, inset = true) {
        if (sent) return@FormPage section(
            footer = if (shown.trimmedEmail.isEmpty()) "It went to Trek's developer." else "It went to Trek's developer, who may write back to the email you gave.",
            key = "sent",
        ) {
            row("sent", tag = "feedback-sent") {
                Icon(painterResource(TrekSymbol.done), null, tint = Trek.colors.done, modifier = Modifier.padding(horizontal = 5.dp).size(20.4.dp))
                Text("Thanks, it's sent", style = TrekType.body, color = Trek.colors.done, modifier = Modifier.padding(start = 12.dp).semantics { liveRegion = LiveRegionMode.Polite })
            }
        }
        section(key = "kind") {
            raw("kind", bare = true) {
                Box(Modifier.heightIn(min = 52.dp).padding(horizontal = 16.dp), contentAlignment = Alignment.Center) { Segments(FeedbackKind.entries.map { it to it.label }, kind, "Kind") { kind = it; problem = null } }
            }
        }
        sectionOver(null, problem?.let { words -> { Said(words, bad = true) } }, key = "what") {
            row("message") {
                FormField(kind.placeholder, message, { message = it; problem = null }, Modifier.weight(1f), minLines = 4, maxLines = 10, tag = "feedback-message")
            }
            row("email") {
                FormField("Email, if you'd like a reply (optional)", email, { email = it; problem = null }, Modifier.weight(1f), email = true, tag = "feedback-email")
            }
        }
        section(footer = "Diagnostics are the app's version, the Android version and the architecture.", key = "diagnostics") {
            toggle("Include diagnostics", diagnostics, tag = "feedback-diagnostics") { diagnostics = it }
            row("summary", onClick = { open = !open }, tag = "feedback-summary") {
                val turn by animateFloatAsState(if (open) 90f else 0f, label = "disclosure")
                Text(
                    shown.summary, style = TrekType.footnote, color = Trek.colors.label,
                    modifier = Modifier.weight(1f).semantics {
                        if (open) collapse { open = false; true } else expand { open = true; true }
                    },
                )
                Icon(painterResource(R.drawable.ic_chevron_right), null, tint = Trek.colors.text, modifier = Modifier.padding(start = 10.dp).size(16.8.dp).rotate(turn))
            }
            if (open) row("report") { SelectionContainer { Text(shown.report, style = TrekType.mono(12f), color = Trek.colors.muted) } }
        }
        sectionOver(null, {
            Said(
                failure ?: when {
                    copied -> if (project == null) "Report copied: email it, or report it on GitHub." else "Report copied."
                    project == null -> FeedbackFailed.NO_KEY
                    else -> "Goes to Trek's developer through PostHog (${project.hostName})."
                },
                bad = failure != null,
            )
        }, key = "send") {
            action(if (project == null) "Copy report" else if (failure == null) "Send" else "Try again", enabled = !sending, key = "send", tag = "feedback-send", onClick = ::submit)
            if (project != null) action("Copy report", key = "copy", onClick = ::copy)
            action("Report a bug on GitHub", key = "github", icon = R.drawable.ic_arrow_up_right_square) { if (check()) openUrl(context, shown.githubIssueUrl.toString()) }
        }
    }
}

/** What would go, in a line. */
internal val Feedback.summary: String
    get() {
        val you = if (trimmedEmail.isEmpty()) "your message" else "your message and email"
        return diagnostics?.let { "Sends $you, Trek ${it.appVersion} on ${it.os} ${it.osVersion} (${it.arch})." } ?: "Sends $you, and nothing else."
    }

@Composable
private fun Said(words: String, bad: Boolean) = Text(
    words, style = TrekType.footnote, color = if (bad) Trek.colors.failed else Trek.colors.muted,
    modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
)
