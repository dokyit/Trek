package dev.trek.mobile.ui.integrations

import androidx.compose.ui.platform.testTag
import dev.trek.mobile.ui.Symbol
import dev.trek.mobile.ui.form.SmallSpinner
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.text.TextStyle
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import dev.trek.mobile.model.Integrations
import dev.trek.mobile.net.RequestFailed
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.IconStore
import dev.trek.mobile.model.connected
import dev.trek.mobile.model.needsUpdateLine
import dev.trek.mobile.model.shortMachine
import dev.trek.mobile.model.waitingWords
import dev.trek.mobile.proto.BotState
import dev.trek.mobile.proto.IconReply
import dev.trek.mobile.proto.IntegrationIcon
import dev.trek.mobile.proto.MuseState
import dev.trek.mobile.proto.ServerState
import dev.trek.mobile.ui.EmberButton
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.PlaceBody
import dev.trek.mobile.ui.PlaceKind
import dev.trek.mobile.ui.Screen
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.RowsScope
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.form.action
import dev.trek.mobile.ui.form.link
import dev.trek.mobile.ui.glass
import dev.trek.mobile.ui.place
import dev.trek.mobile.ui.pressable
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekColors
import dev.trek.mobile.ui.theme.TrekType
import dev.trek.mobile.ui.TrekSymbol

// What Bots and Connections draw with: a listed server's logo (the one the computer draws), a
// bot's picture, how each stands in Trek's status colours, and the lines about where a key goes.

/** Bots and Connections: both run in Trek on a computer, and both are rows in Settings. */
enum class IntegrationKind(val place: PlaceKind, val feature: String, val about: String) {
    Bots(PlaceKind.Bots, "bots", "Bots work for you from other apps, on your computer's agents."),
    Connections(PlaceKind.Connections, "connections", "Connections are the services your agents can use: mail, calendars, GitHub and more.");

    val title get() = place.title
    val icon get() = place.icon
    val summary get() = place.summary
    val page get() = place.route
}

fun HostUi.serves(feature: String) = feature in features

/** Bots and Connections for `host`, as Settings rows, where its Trek serves them. */
fun RowsScope.integrationRows(host: HostUi, onMachine: Boolean = false, open: (Screen.Place) -> Unit) {
    for (kind in IntegrationKind.entries) if (host.serves(kind.feature)) link(
        if (onMachine) "${kind.title} on ${shortMachine(host.name)}" else kind.title,
        kind.summary, kind.icon, tag = "open-${kind.page}",
    ) { open(place(kind.page, host.hostId)) }
}

@Composable
private fun storedIcon(model: AppModel, hostId: String, hash: String?, ask: IntegrationIcon): IconStore.Icon? {
    var loaded by remember(hash) { mutableStateOf(model.icons.cached(hash)) }
    LaunchedEffect(hash) {
        if (hash != null && loaded == null) loaded = model.icons.icon(hash) { model.ask(hostId, ask).read<IconReply>() }
    }
    return loaded
}

private val Grey = ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(0f) })

@Composable
private fun Picture(icon: IconStore.Icon, modifier: Modifier, grey: Boolean = false) = Image(
    icon.image.asImageBitmap(), null, modifier.fillMaxSize(), contentScale = ContentScale.Fit,
    colorFilter = if (icon.template) ColorFilter.tint(Trek.colors.text) else if (grey) Grey else null,
)

@Composable
private fun Initial(name: String, size: Dp, share: Float) = Text(
    name.take(1).uppercase(), style = TrekType.inter(size.value * share, FontWeight.SemiBold), color = Trek.colors.muted,
    modifier = Modifier.clearAndSetSemantics {},
)

/** A listed server's logo on its tile; its first letter on a quiet tile when Trek has none. */
@Composable
fun IntegrationLogo(model: AppModel, hostId: String, hash: String?, entry: String?, name: String, size: Dp = 30.dp, modifier: Modifier = Modifier, grey: Boolean = false) {
    val c = Trek.colors
    val shape = RoundedCornerShape(size * 0.24f)
    val icon = storedIcon(model, hostId, if (entry != null) hash else null, IntegrationIcon(integration = entry))
    Box(
        modifier.size(size).clip(shape).background(if (icon == null) c.text.copy(alpha = 0.06f) else Color.Transparent)
            .border(1.dp, c.text.copy(alpha = 0.08f), shape),
        contentAlignment = Alignment.Center,
    ) { if (icon != null) Picture(icon, Modifier, grey) else Initial(name, size, 0.45f) }
}

/**
 * Where the line under a row with a logo starts: at the words, or, while the tile has only a letter
 * on it, at that letter, which is then the row's first text.
 */
fun afterLogo(hash: String?, words: Dp, letter: Dp = 25.5.dp): Dp = if (hash == null) letter else words

/** A bot's picture, round: one of Trek's characters or the picture it was given; its first letter while there's none. */
@Composable
fun BotAvatar(model: AppModel, hostId: String, hash: String?, bot: String? = null, pal: Int? = null, name: String = "", size: Dp = 34.dp, modifier: Modifier = Modifier) {
    val c = Trek.colors
    val icon = storedIcon(model, hostId, hash, IntegrationIcon(bot = bot, pal = pal))
    Box(modifier.size(size).clip(CircleShape).background(c.text.copy(alpha = 0.06f)), contentAlignment = Alignment.Center) {
        if (icon != null) Picture(icon, Modifier.padding(size * 0.06f)) else if (name.isNotEmpty()) Initial(name, size, 0.42f)
    }
}

/** Green when it's fine, blue at work, ember when it waits on you, red when something's wrong, quiet when paused. */
fun BotState.tint(c: TrekColors): Color = when (this) {
    BotState.connected -> c.done
    BotState.working -> c.working
    BotState.needs_you, BotState.needs_key, BotState.signed_out -> c.emberInk
    BotState.error -> c.failed
    BotState.paused, BotState.unknown -> c.muted
}

fun MuseState.tint(c: TrekColors): Color = when (this) {
    MuseState.connected -> c.done
    MuseState.cant_reach -> c.failed
    else -> c.muted
}

fun ServerState.tint(c: TrekColors): Color = when (this) {
    ServerState.connected -> c.done
    ServerState.signing_in, ServerState.needs_sign_in, ServerState.needs_key -> c.emberInk
    ServerState.error -> c.failed
    else -> c.muted
}

/** A row's state line: a dot in the state's colour and the computer's words. */
@Composable
fun StateLine(words: String, tint: Color, whole: Boolean = false, modifier: Modifier = Modifier) {
    val c = Trek.colors
    Row(modifier.semantics(mergeDescendants = true) {}, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Box(Modifier.offset(y = 5.dp).size(7.dp).background(tint, CircleShape))
        Text(
            words, style = TrekType.footnote, color = if (tint == c.muted) c.muted else c.text,
            maxLines = if (whole) Int.MAX_VALUE else 2, overflow = TextOverflow.Ellipsis,
        )
    }
}

/** Said under a field whose key goes to this computer. */
fun secretsLine(host: HostUi, takes: Boolean): String =
    if (takes) "Sent to ${host.name} over the encrypted link and kept in its keychain. This phone keeps none of it."
    else "The link to ${host.name} isn't encrypted, so a key can't go over it. Pair again to encrypt it."

/** Under a key's field on a link that isn't encrypted: the way to one that is. */
fun RowsScope.pairAgain(takes: Boolean, scan: () -> Unit) {
    if (!takes) action("Pair again…", tag = "pair-again", onClick = scan)
}

/**
 * In place of what a page asked a computer for: "Asking your Mac…" with a spinner; why it failed,
 * with Try again; or, while the computer isn't connected, when it will show.
 */
fun RowsScope.machineAsk(host: HostUi, asking: String, failure: String?, retry: () -> Unit) = row("ask") {
    val c = Trek.colors
    if (failure != null && host.connected) {
        Symbol(R.drawable.ic_wifi_exclamationmark, 17f, c.caution)
        Text(failure, style = TrekType.body, color = c.muted, modifier = Modifier.weight(1f).padding(horizontal = 10.dp))
        GlassWord("Try again", retry, Modifier.testTag("try-again"), style = TrekType.inter(15f, FontWeight.SemiBold))
    } else {
        if (host.connected) {
            Spinner(SmallSpinner)
            Spacer(Modifier.size(10.dp))
        }
        Text(if (host.connected) asking else host.waitingWords, style = TrekType.body, color = c.muted)
    }
}

/** A small glass button with a word on it. */
@Composable
fun GlassWord(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, on: Boolean = false, enabled: Boolean = true,
    style: TextStyle = TrekType.inter(15f, if (on) FontWeight.SemiBold else FontWeight.Medium),
) {
    val c = Trek.colors
    val source = remember { MutableInteractionSource() }
    Box(
        modifier.pressable(source).glass(CircleShape, onCard = true)
            .clickable(source, null, enabled, role = Role.Button, onClick = onClick).semantics { if (on) selected = true }.padding(horizontal = 13.dp, vertical = 7.dp),
        contentAlignment = Alignment.Center,
    ) { Text(text, style = style, color = c.text, maxLines = 1) }
}

/** Runs `work` while the app is in front (again from its start when it comes back), and never behind another app. */
@Composable
fun WhileShown(vararg keys: Any?, work: suspend () -> Unit) {
    val owner = LocalLifecycleOwner.current
    LaunchedEffect(owner, *keys) { owner.lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) { work() } }
}

/** This page's own name for as long as it's open: across tabs and restarts, and new when it's opened again. */
@Composable
fun pageId(): String = rememberSaveable { java.util.UUID.randomUUID().toString() }

/** Starts `work` in the app's own scope; what it refuses is said over whatever is in front by then. */
fun Integrations.startOrSay(model: AppModel, name: String, work: suspend () -> Unit) = start(name) {
    try {
        work()
    } catch (e: RequestFailed) {
        model.show(e.message.orEmpty(), error = true)
    }
}

/** The computer this page is about, or null once it's gone (unpaired). */
@Composable
fun hostOf(model: AppModel, hostId: String): HostUi? {
    val ui by model.ui.collectAsStateWithLifecycle()
    return ui.hosts.firstOrNull { it.hostId == hostId }
}

/**
 * A place for `kind`: the one computer that serves it opens straight on its page; several list
 * themselves; none says how to get it.
 */
@Composable
fun IntegrationPlace(model: AppModel, nav: Nav, kind: IntegrationKind) {
    val ui by model.ui.collectAsStateWithLifecycle()
    val serving = ui.hosts.filter { it.serves(kind.feature) }
    when {
        serving.size == 1 -> PlaceBody(model, place(kind.page, serving[0].hostId), nav)
        serving.size > 1 -> FormPage(kind.title, nav::pop, large = true) {
            section(footer = kind.about) {
                serving.forEach { h -> link(h.name, kind.summary, kind.icon, key = h.hostId) { nav.push(place(kind.page, h.hostId)) } }
            }
        }
        else -> PlaceMissing(nav, kind.title, kind.icon, kind.about, "They run", ui.computers) { it.needsUpdateLine(kind.title) }
    }
}

/** No computer serves a place: why, in a sentence, and the one step that brings it. */
@Composable
fun PlaceMissing(nav: Nav, title: String, icon: Int, about: String, runs: String, computers: List<HostUi>, needs: (HostUi) -> String) {
    val c = Trek.colors
    FormPage(title, nav::pop, large = true) {
        free("missing") {
            Column(
                Modifier.fillMaxWidth().padding(horizontal = 24.dp).widthIn(max = 520.dp),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Icon(painterResource(icon), null, tint = c.accent, modifier = Modifier.padding(top = 60.dp).size(48.dp))
                Text(title, style = TrekType.inter(24f, FontWeight.SemiBold), color = c.text)
                Text(about, style = TrekType.subheadline, color = c.muted, textAlign = TextAlign.Center)
                if (computers.isEmpty()) {
                    Text("$runs in Trek on your Mac or PC. Pair this phone with one to use $title here.", style = TrekType.subheadline, color = c.text, textAlign = TextAlign.Center)
                    EmberButton("Add a machine…", { nav.push(Screen.Scan) }, icon = R.drawable.ic_plus)
                }
                computers.forEach { h ->
                    Row(
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(c.surface).padding(14.dp).semantics(mergeDescendants = true) {},
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Box(Modifier.size(34.dp).clip(RoundedCornerShape(9.dp)).background(c.text.copy(alpha = 0.06f)), contentAlignment = Alignment.Center) {
                            Icon(painterResource(TrekSymbol.computer), null, tint = c.text, modifier = Modifier.size(19.2.dp))
                        }
                        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Text(h.name, style = TrekType.inter(15f, FontWeight.SemiBold), color = c.text)
                            Text(
                                if (h.connected) needs(h) else "Not connected. This fills in once ${h.name} is back.",
                                style = TrekType.footnote, color = c.muted,
                            )
                        }
                    }
                }
            }
        }
    }
}
