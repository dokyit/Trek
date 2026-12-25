package dev.trek.mobile.ui.phone

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.ui.AgentLogo
import dev.trek.mobile.ui.form.AfterSymbol
import dev.trek.mobile.ui.form.Chevron
import dev.trek.mobile.ui.form.RowsScope
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/** Where a row's words start after its 30dp logo. */
internal val AfterLogo = 16.dp + 30.dp + 14.dp

/** "3 models", "1 model". */
internal fun models(n: Int) = "$n model${if (n == 1) "" else "s"}"

/** A place models come from: its logo, name, how it stands, and a tick when it's ready. */
internal fun RowsScope.source(logo: String, name: String, words: String, ready: Boolean, tag: String, onClick: () -> Unit) =
    row(tag, AfterLogo, onClick, tag = tag) {
        AgentLogo(logo, 30.dp)
        Spacer(Modifier.width(14.dp))
        TwoLines(name, words, Modifier.weight(1f), 3)
        if (ready) {
            Spacer(Modifier.width(8.dp))
            Icon(
                painterResource(R.drawable.ic_checkmark_circle_fill), null, tint = Trek.colors.done,
                modifier = Modifier.size(20.4.dp).then(if (words == "Ready") Modifier else Modifier.semantics { contentDescription = "Ready" }),
            )
        }
        Chevron()
    }

/** A way to add one: its symbol where a logo would be. */
internal fun RowsScope.addRow(icon: Int, size: Dp, name: String, words: String, tag: String, onClick: () -> Unit) =
    row(tag, AfterLogo, onClick, tag = tag) {
        Box(Modifier.size(30.dp), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), null, tint = Trek.colors.muted, modifier = Modifier.size(size))
        }
        Spacer(Modifier.width(14.dp))
        TwoLines(name, words, Modifier.weight(1f))
        Chevron()
    }

@Composable
private fun TwoLines(name: String, words: String, modifier: Modifier, lines: Int = Int.MAX_VALUE) =
    Column(modifier, verticalArrangement = Arrangement.spacedBy(3.dp)) {
        Text(name, style = TrekType.headline, color = Trek.colors.label)
        Text(words, style = TrekType.subheadline, color = Trek.colors.muted, maxLines = lines, overflow = TextOverflow.Ellipsis)
    }

/** Words with a symbol before them, saying how something went. `points`: the size of its text on the iPhone. */
internal fun RowsScope.said(text: String, icon: Int, points: Float, style: TextStyle, tag: String, tint: @Composable () -> Color) =
    row(tag, AfterSymbol, tag = tag) { Said(text, icon, points, style, tint(), Modifier.weight(1f)) }

@Composable
internal fun Said(text: String, icon: Int, points: Float, style: TextStyle, tint: Color, modifier: Modifier = Modifier, column: Dp = 24.dp, gap: Dp = 16.dp) {
    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.widthIn(min = column), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), null, tint = tint, modifier = Modifier.size((points * 1.2f).dp))
        }
        Spacer(Modifier.width(gap))
        Text(text, style = style, color = tint)
    }
}

/** Two things beside each other, one over the other with large text. `fills`: the first takes the room there is. */
@Composable
internal fun BesideOrOver(gap: Dp, fills: Boolean, first: @Composable (Modifier) -> Unit, second: @Composable () -> Unit) {
    if (TrekType.scale >= LARGE_TEXT) Column(verticalArrangement = Arrangement.spacedBy(gap)) {
        first(Modifier)
        second()
    } else Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(gap)) {
        first(Modifier.weight(1f, fills))
        second()
    }
}

private const val LARGE_TEXT = 1.6f
