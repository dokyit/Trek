package dev.trek.mobile.ui.settings

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Build
import android.os.PersistableBundle
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.proto.PushSettings
import dev.trek.mobile.proto.PushWhen
import dev.trek.mobile.proto.SettingsChange
import dev.trek.mobile.ui.ShrinkText
import dev.trek.mobile.ui.TrekSymbol
import dev.trek.mobile.ui.form.FormField
import dev.trek.mobile.ui.form.FormScope
import dev.trek.mobile.ui.form.action
import dev.trek.mobile.ui.form.picker
import dev.trek.mobile.ui.form.toggle
import dev.trek.mobile.ui.integrations.machineAsk
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * On a computer's page: it tells the phone when a thread needs the user, through the ntfy app. The
 * iPhone's `PhoneNotificationsSection`, without what goes through iCloud. The topic is a secret of
 * sorts (anyone who has it can read what's sent): it is shown here and copied, nothing else.
 */
internal fun FormScope.pushSections(model: AppModel, context: Context, h: HostUi, failure: String?, retry: () -> Unit, onNewTopic: () -> Unit) {
    val push = h.settings?.push
        ?: return section("Notifications", key = "push") { machineAsk(h, "Asking your Mac…", failure, retry) }
    fun set(change: SettingsChange, done: () -> Unit = {}) = model.changeSettings(h.hostId, change, done)

    section(
        "Notifications",
        if (push.enabled) "Away means no keyboard or mouse on your Mac for two minutes, or its screen locked." else null,
        key = "push",
    ) {
        toggle(
            "Tell my phone when a thread needs me", push.enabled,
            "Also when one finishes or fails: on the Home Screen web remote once its Notifications are on, and through the ntfy app if you use it",
            tint = { Trek.colors.done }, key = "push-on", tag = "push-on",
        ) { set(SettingsChange(push = it)) }
        if (push.enabled) picker("Send them", PushWhen.entries.map { it to it.label }, push.`when`, key = "push-when", tag = "push-when") {
            set(SettingsChange(pushWhen = it))
        }
    }
    if (!push.enabled || push.topic.isEmpty()) return

    section("Also through the ntfy app (optional)", "Keep the topic to yourself: anyone who has it can read what's sent.", key = "ntfy") {
        row("topic") { Topic(push.topic) }
        action("Copy topic", key = "copy-topic", tag = "copy-topic", icon = R.drawable.ic_doc_on_doc) {
            copyPrivately(context, push.topic)
            // Android 13 on shows its own notice for what was copied.
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) model.show("Topic copied")
        }
        action("Send a test", key = "push-test", tag = "push-test", icon = TrekSymbol.notifications) {
            set(SettingsChange(pushTest = true)) { model.show("Sent. It should arrive through ntfy in a moment.") }
        }
        row("steps") { Steps(NtfyWords.steps(push)) }
    }
    section("ntfy server", "The free ntfy.sh, or your own server.", key = "ntfy-server") {
        row("server") {
            // It follows the computer's: what's typed is kept only once the computer takes it.
            var server by remember(h.hostId, push.server) { mutableStateOf(push.server) }
            FormField("https://ntfy.sh", server, { server = it }, Modifier.weight(1f), url = true, tag = "ntfy-server", onDone = {
                val value = server.trim()
                if (value.isNotEmpty() && value != push.server) { set(SettingsChange(pushServer = value)) } else { server = push.server }
            })
        }
        action("New topic", destructive = true, key = "new-topic", tag = "new-topic", icon = TrekSymbol.retry, onClick = onNewTopic)
    }
}

/** The words that depend on the server. */
internal object NtfyWords {
    fun steps(push: PushSettings): List<String> = listOfNotNull(
        "Copy the topic.", "Open ntfy and tap +.", "Paste the topic and tap Subscribe.",
        if (isDefault(push.server)) null else "Turn on “Use another server” and enter ${push.server}.",
    )

    fun isDefault(server: String): Boolean = server.lowercase().trim('/', ' ').let { it == "https://ntfy.sh" || it == "ntfy.sh" }
}

/** The topic, in code on a soft ground, to select or copy. */
@Composable
private fun RowScope.Topic(topic: String) {
    val c = Trek.colors
    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text("Topic", style = TrekType.footnote, color = c.muted)
        Box(
            Modifier.fillMaxWidth().background(c.text.copy(alpha = 0.06f), RoundedCornerShape(10.dp)).padding(horizontal = 10.dp, vertical = 7.dp)
                .testTag("push-topic"),
        ) { SelectionContainer { ShrinkText(topic, TrekType.mono(15f), c.text, 0.6f) } }
    }
}

/** What to do in ntfy, one numbered line each. */
@Composable
private fun RowScope.Steps(steps: List<String>) {
    val c = Trek.colors
    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        steps.forEachIndexed { i, step ->
            Row(Modifier.semantics(mergeDescendants = true) {}, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Box(
                    Modifier.defaultMinSize(minWidth = 20.dp, minHeight = 20.dp).background(c.text.copy(alpha = 0.08f), RoundedCornerShape(6.dp)),
                    contentAlignment = Alignment.Center,
                ) { Text("${i + 1}", style = TrekType.inter(12f, FontWeight.Bold).copy(fontFeatureSettings = TrekType.tabular), color = c.text) }
                Text(step, style = TrekType.subheadline, color = c.text, modifier = Modifier.weight(1f))
            }
        }
    }
}

/** Copied without the keyboard and Android's notice showing what it says. */
private fun copyPrivately(context: Context, text: String) {
    val clip = ClipData.newPlainText("", text)
    clip.description.extras = PersistableBundle().apply { putBoolean("android.content.extra.IS_SENSITIVE", true) }
    (context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager)?.setPrimaryClip(clip)
}
