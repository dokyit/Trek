package dev.trek.mobile.ui.phone

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.phone.AccountUsage
import dev.trek.mobile.proto.Limit
import dev.trek.mobile.ui.Symbol
import dev.trek.mobile.ui.TrekAlert
import dev.trek.mobile.ui.TrekMenu
import dev.trek.mobile.ui.UsageBar
import dev.trek.mobile.ui.form.FormField
import dev.trek.mobile.ui.form.RowsScope
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.openUrl
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import dev.trek.mobile.ui.untilReset
import kotlin.math.roundToInt

/** Where an account stands, in one line. */
sealed interface AccountState {
    val words: String
    val symbol: Int

    data class Ready(override val words: String) : AccountState { override val symbol get() = R.drawable.ic_checkmark_circle_fill }
    data class Busy(override val words: String) : AccountState { override val symbol get() = R.drawable.ic_arrow_triangle_2_circlepath }
    data class AtLimit(val resets: Long?) : AccountState {
        override val words get() = "Usage limit reached" + (resets?.let { " · Resets ${untilReset(it)}" } ?: "")
        override val symbol get() = R.drawable.ic_clock_badge_exclamationmark_fill
    }
    /** It has to be signed in to again, or turned on. */
    data class Off(override val words: String) : AccountState { override val symbol get() = R.drawable.ic_person_crop_circle_badge_xmark }
    data class Refused(override val words: String) : AccountState { override val symbol get() = R.drawable.ic_xmark_octagon_fill }
    data class Unknown(override val words: String) : AccountState { override val symbol get() = R.drawable.ic_wifi_exclamationmark }

    val tint: Color
        @Composable get() = when (this) {
            is Ready -> Trek.colors.done
            is AtLimit -> Trek.colors.caution
            is Refused -> Trek.colors.failed
            is Busy, is Off, is Unknown -> Trek.colors.muted
        }
}

/**
 * One account in Settings, ChatGPT's and every other service's alike: whose it is, how it stands,
 * what's used of it, and what can be done with it.
 */
internal fun RowsScope.accountCard(
    key: String, title: String, state: AccountState,
    /** New threads use it, where there's a choice. */
    isDefault: Boolean = false,
    usage: AccountUsage? = null,
    /** What it answered from this phone this week. */
    week: String? = null,
    /** Where its service shows the rest. */
    page: String? = null, pageWords: String = "See usage",
    /** What it needs before it runs again ("Sign in again"). */
    fix: String? = null, fixing: Boolean = false, onFix: () -> Unit = {},
    actions: @Composable ColumnScope.(close: () -> Unit) -> Unit,
) = row(key) {
    val c = Trek.colors
    val context = LocalContext.current
    // At its limit, the bars say when each starts again.
    val standing = if (state is AccountState.AtLimit && usage?.limits.orEmpty().any { it.resets_at != null }) AccountState.AtLimit(null).words else state.words
    Column(Modifier.weight(1f).padding(vertical = 8.dp).testTag("account-card"), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Column(Modifier.weight(1f).semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(5.dp)) {
                BesideOrOver(8.dp, fills = false, { Text(title, it, style = TrekType.headline, color = c.label, maxLines = 2, overflow = TextOverflow.Ellipsis) }) {
                    if (isDefault) Text(
                        "New threads", style = TrekType.inter(11f, FontWeight.SemiBold), color = c.muted, maxLines = 1,
                        modifier = Modifier.clip(CircleShape).background(c.text.copy(alpha = 0.07f)).padding(horizontal = 7.dp, vertical = 3.dp)
                            .semantics { contentDescription = "Used for new threads" },
                    )
                }
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Symbol(state.symbol, TrekType.grown(13f), state.tint, Modifier.padding(top = 2.dp))
                    Text(standing, style = TrekType.subheadline, color = c.muted)
                }
            }
            More(title, actions)
        }
        val limits = usage?.limits.orEmpty()
        if (limits.isNotEmpty()) Column(verticalArrangement = Arrangement.spacedBy(12.dp)) { limits.forEach { LimitLine(it) } }
        val lines = usage?.lines.orEmpty() + listOfNotNull(week)
        if (lines.isNotEmpty()) Column(Modifier.semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(4.dp)) {
            lines.forEach { Text(it, style = TrekType.footnote, color = c.muted) }
        }
        if (fix != null || page != null) {
            val strong = TrekType.inter(15f, FontWeight.SemiBold)
            // Only what the account needs is in the colour that asks for the user.
            val see: @Composable (Modifier) -> Unit = { m ->
                if (page != null) Text(pageWords, m.clickable(role = Role.Button) { openUrl(context, page) }.testTag("account-usage"), style = strong, color = c.text)
            }
            if (fix == null) see(Modifier) else BesideOrOver(18.dp, fills = false, { m ->
                Row(
                    m.clickable(enabled = !fixing, role = Role.Button, onClick = onFix).testTag("account-fix"),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(fix, style = strong, color = if (fixing) c.link.copy(alpha = 0.5f) else c.link)
                    if (fixing) Spinner(16.dp)
                }
            }) { see(Modifier) }
        }
    }
}

/** The card's menu: 44 to a side for the finger, less for the words beside it. */
@Composable
private fun More(title: String, actions: @Composable ColumnScope.(close: () -> Unit) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box(Modifier.size(32.dp, 34.dp)) {
        Box(
            Modifier.offset(6.dp, (-5).dp).requiredSize(44.dp).clip(CircleShape).clickable(role = Role.Button) { open = true }
                .semantics { contentDescription = "More for $title" }.testTag("account-menu"),
            contentAlignment = Alignment.Center,
        ) { Symbol(R.drawable.ic_ellipsis, TrekType.grown(16f), Trek.colors.muted) }
        TrekMenu(open, { open = false }) { actions { open = false } }
    }
}

@Composable
private fun LimitLine(limit: Limit) {
    val c = Trek.colors
    val style = TrekType.inter(13f, FontWeight.Medium)
    Column(Modifier.semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(5.dp)) {
        BesideOrOver(8.dp, fills = true, { Text(limit.label, it, style = style, color = c.text) }) {
            Text("${limit.percent.roundToInt()}% used", style = style.copy(fontFeatureSettings = TrekType.tabular), color = c.muted)
        }
        UsageBar(limit.percent)
        limit.resets_at?.let { Text("Resets ${untilReset(it)}", style = TrekType.caption, color = c.muted) }
    }
}

/** The alert that names an account. */
@Composable
internal fun AccountRename(now: String, onDismiss: () -> Unit, onSave: (String) -> Unit) {
    var text by remember { mutableStateOf(now) }
    val c = Trek.colors
    TrekAlert(
        "Rename", "What this account is called in Trek. Leave it empty for its own name.", "Save", { onSave(text) }, onDismiss,
        Modifier.testTag("rename-account"),
    ) {
        val focus = remember { FocusRequester() }
        LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
        Box(Modifier.padding(start = 6.dp, end = 6.dp, top = 14.dp).fillMaxWidth().clip(CircleShape).background(c.label.copy(alpha = 0.08f)).padding(horizontal = 16.dp, vertical = 12.dp)) {
            FormField("Work, Personal…", text, { text = it }, Modifier.focusRequester(focus), tag = "account-label", onDone = { onDismiss(); onSave(text) })
        }
    }
}
