package dev.trek.mobile.ui.integrations

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.connected
import dev.trek.mobile.proto.ConnectionAccount
import dev.trek.mobile.proto.ConnectionAction
import dev.trek.mobile.proto.ConnectionAdding
import dev.trek.mobile.proto.ConnectionGroup
import dev.trek.mobile.proto.ServerState
import dev.trek.mobile.proto.SignInStep
import dev.trek.mobile.ui.Haptics
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.Places
import dev.trek.mobile.ui.form.AfterSymbol
import dev.trek.mobile.ui.form.LabelSymbol
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.Chevron
import dev.trek.mobile.ui.form.Confirm
import dev.trek.mobile.ui.form.FooterText
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.FormScope
import dev.trek.mobile.ui.form.RowBody
import dev.trek.mobile.ui.form.RowInsets
import dev.trek.mobile.ui.form.RowsScope
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.form.SwipeAction
import dev.trek.mobile.ui.form.Swipeable
import dev.trek.mobile.ui.form.TrekSwitch
import dev.trek.mobile.ui.form.action
import dev.trek.mobile.ui.form.openUrl
import dev.trek.mobile.ui.form.toggle
import dev.trek.mobile.ui.form.words
import dev.trek.mobile.ui.place
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import dev.trek.mobile.ui.TrekSymbol
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

// The accounts of Connections: Google's apps by whose they are, and any app signed in to twice.
// One account is one sign-in on the computer, with a switch for each app. Another account is
// always one tap away, at the end of its group.

/** Why there's another client to sign in as. */
private const val BLOCKED = "Blocked on Google's page? It may let in only the other client."

/** A group's accounts, the sign-ins to another on their way, and Add account. `doing`: what's being done now. */
internal fun FormScope.connectionGroup(
    model: AppModel, nav: Nav, host: HostUi, here: Boolean, group: ConnectionGroup, doing: ConnectionAction?, act: (ConnectionAction) -> Unit,
) = section(group.name, key = "group-${group.id}") {
    group.accounts.forEach { a ->
        raw("account-${a.name}", closesAtText = true) {
            Swipeable(listOf(SwipeAction(if (a.on) "Turn off" else "Turn on", Trek.colors.muted) { act(ConnectionAction.AccountOn(a.name, !a.on)) })) {
                RowBody({ nav.push(place(Places.ACCOUNT, host.hostId, a.name)) }, true, "account-${a.name}", RowInsets) {
                    AccountLabel(model, host.hostId, a, Modifier.weight(1f))
                    Chevron()
                }
            }
        }
    }
    if (group.finding) words("Finding out whose these are…", "finding")
    group.adding.forEach { a -> row("adding-${a.key}") { AddingRow(a, host, here, doing == null, act) } }
    val add = ConnectionAction.AddAccount(group.id)
    // With nothing to sign in as yet, it opens the page that says what to make.
    action(
        "Add account", enabled = doing == null || !group.can_add, busy = doing == add, opens = !group.can_add, key = "add", icon = R.drawable.ic_plus,
        label = "Add a ${group.name} account", tag = "add-account-${group.id}",
    ) { if (group.can_add) act(add) else nav.push(place(Places.GROUP_SET_UP, host.hostId, group.id)) }
}

/** What a screen reader says of an account's row: whose it is, the apps that are on, what it needs. */
internal fun ConnectionAccount.spoken(): String {
    val on = apps.orEmpty().filter { it.on }.joinToString(", ") { it.title }
    return listOf(title, on.ifEmpty { if (this.on) "" else "Off" }, words.orEmpty()).filter { it.isNotEmpty() }.joinToString(". ")
}

/** An account's row: its address, the apps it has (those that are off, faded) and what it needs, if anything. */
@Composable
private fun AccountLabel(model: AppModel, hostId: String, account: ConnectionAccount, modifier: Modifier) {
    val c = Trek.colors
    Column(modifier.padding(vertical = 2.dp).clearAndSetSemantics { contentDescription = account.spoken() }, verticalArrangement = Arrangement.spacedBy(7.dp)) {
        Text(account.title, style = TrekType.body, color = if (account.on) c.text else c.muted, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
        if (!account.apps.isNullOrEmpty()) Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            account.apps.forEach { app ->
                IntegrationLogo(model, hostId, app.logo, app.entry, app.title, 20.dp, Modifier.alpha(if (app.on) 1f else 0.3f), grey = !app.on)
            }
        }
        if (!account.words.isNullOrEmpty()) StateLine(account.words, account.state.tint(c))
    }
}

/** A sign-in to another account: where it's finished, or why it failed. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AddingRow(adding: ConnectionAdding, host: HostUi, here: Boolean, enabled: Boolean, act: (ConnectionAction) -> Unit) {
    val c = Trek.colors
    val failed = adding.failed == true
    Column(Modifier.fillMaxWidth().padding(vertical = 2.dp).alpha(if (enabled) 1f else 0.4f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("New account", style = TrekType.body, color = c.text)
        // With no page open on the computer it's being signed in to on a phone, as it says.
        StateLine(
            if (failed || (here && adding.sign_in == null)) adding.words else "Finish signing in on ${host.name}",
            if (failed) c.failed else c.emberInk, whole = true,
        )
        if (adding.other_client != null) Text(BLOCKED, style = TrekType.footnote, color = c.muted)
        FlowRow(Modifier.padding(top = 2.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            adding.other_client?.let { GlassWord(it, { act(ConnectionAction.OtherClient(adding.key)) }, enabled = enabled) }
            if (failed) GlassWord("Try again", { act(ConnectionAction.RetryAccount(adding.key)) }, enabled = enabled)
            GlassWord("Cancel", { act(ConnectionAction.CancelAccount(adding.key)) }, enabled = enabled)
        }
    }
}

/** A switch with more than words beside it. */
internal fun RowsScope.switchRow(key: Any, textStart: Dp, on: Boolean, enabled: Boolean, tag: String, onChange: (Boolean) -> Unit, label: @Composable (Modifier) -> Unit) =
    raw(key, textStart) {
        val view = LocalView.current
        Row(
            Modifier.fillMaxWidth()
                .toggleable(on, enabled = enabled, role = Role.Switch) { Haptics.tick(view); onChange(it) }
                .testTag(tag).padding(start = 16.dp, end = 14.dp, top = 15.dp, bottom = 15.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            label(Modifier.weight(1f).alpha(if (enabled) 1f else 0.4f))
            Spacer(Modifier.width(12.dp))
            TrekSwitch(on, enabled)
        }
    }

/** One account's page: on and off, each app with its switch, and its one sign-in. */
@Composable
fun AccountPage(model: AppModel, nav: Nav, hostId: String, name: String) {
    val host = hostOf(model, hostId)
    val state = remember(hostId) { model.integrations(hostId) }
    val asked by state.connections.collectAsStateWithLifecycle()
    val doing by state.doing.collectAsStateWithLifecycle()
    val browser = signInTab(model)
    val page = "account-$name"
    val busy = doing[page]?.busy == true
    var removing by remember { mutableStateOf(false) }
    if (host == null) return FormPage("Account", nav::pop) {}
    val list = asked.value
    val account = list?.account(name)
    val group = list?.groups?.firstOrNull { g -> g.accounts.any { it.name == account?.name } }
    KeepConnections(state, host.connected, list?.moving == true)

    fun act(action: ConnectionAction, said: String? = null, then: () -> Unit = {}) = state.connect(model, page, action, browser, said, then)

    FormPage(account?.title ?: "Account", nav::pop) {
        if (account == null || group == null) {
            if (list != null) section { words("That account is no longer on ${host.name}.") }
            return@FormPage
        }
        val signing = account.state == ServerState.signing_in
        section(key = "state") {
            if (!account.words.isNullOrEmpty()) row("words") { StateLine(account.words, account.state.tint(Trek.colors), whole = true) }
            toggle("On", account.on, enabled = !busy, key = "on", tag = "account-on") { act(ConnectionAction.AccountOn(account.name, it)) }
        }
        if (signing && !busy) signInStep(host.name, account.sign_in) { act(ConnectionAction.CancelAccount(account.key ?: account.name)) }
        if (account.other_client != null && !busy) section(footer = BLOCKED, key = "other") {
            action(account.other_client) { act(ConnectionAction.OtherClient(account.key ?: account.name)) }
        }
        if (!account.apps.isNullOrEmpty()) section(
            "${group.name} apps",
            "An app ${account.title} hasn't allowed yet asks ${if (state.signsInHere) "here" else "on ${host.name}"} when you turn it on.", key = "apps",
        ) {
            account.apps.forEach { app ->
                switchRow("app-${app.entry}", afterLogo(app.logo, 56.dp), app.on, !busy && !signing, "app-${app.entry}", { act(ConnectionAction.AppOn(account.name, app.entry, it)) }) { m ->
                    Row(m, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        IntegrationLogo(model, hostId, app.logo, app.entry, app.title, 28.dp)
                        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text(app.title, style = TrekType.body, color = Trek.colors.text)
                            if (!app.words.isNullOrEmpty()) {
                                Text(app.words, style = TrekType.footnote, color = if (app.refused == true) Trek.colors.emberInk else Trek.colors.muted)
                            }
                        }
                    }
                }
            }
        }
        section(key = "more") {
            action("Check it works", enabled = !busy && account.on && !account.state.moving) { act(ConnectionAction.CheckAccount(account.name)) }
            action(if (account.state == ServerState.needs_sign_in) "Sign in" else "Sign in again", enabled = !busy && !signing, tag = "account-sign-in") {
                act(ConnectionAction.AccountSignIn(account.name))
            }
            action("Remove account", destructive = true, enabled = !busy, tag = "remove-account") { removing = true }
        }
    }
    if (removing && account != null) Confirm("Remove ${account.title}?", "Trek forgets it, and its sign-in on ${host.name}.", "Remove", { removing = false }) {
        act(ConnectionAction.RemoveAccount(account.name), "Removed ${account.title}") { nav.close(place(Places.ACCOUNT, hostId, name)) }
    }
}

/** A sign-in under way: a code to enter here, the computer's browser, or another phone (no step). */
internal fun FormScope.signInStep(name: String, step: SignInStep?, cancel: () -> Unit) {
    val code = step?.code
    val under: (@Composable () -> Unit)? = if (code == null) null else { { FooterText("Open the page, enter the code and sign in. $name keeps the sign-in.") } }
    sectionOver("Sign in", under, key = "signing-in") {
        if (step != null && code != null) {
            row("code") {
                val clipboard = LocalClipboardManager.current
                var copied by remember { mutableStateOf(false) }
                SelectionContainer(Modifier.weight(1f)) {
                    Text(
                        code, style = TrekType.mono(22f, FontWeight.SemiBold), color = Trek.colors.label,
                        modifier = Modifier.semantics { contentDescription = "Code ${code.toList().joinToString(" ")}" }.testTag("sign-in-code"),
                    )
                }
                GlassWord(if (copied) "Copied" else "Copy", { clipboard.setText(AnnotatedString(code)); copied = true }, style = TrekType.body)
            }
            raw("open", AfterSymbol, closesAtText = true) {
                val clipboard = LocalClipboardManager.current
                val context = LocalContext.current
                RowBody({ clipboard.setText(AnnotatedString(code)); openUrl(context, step.url) }, true, "open-sign-in", RowInsets) {
                    LabelSymbol(R.drawable.ic_safari, Trek.colors.text)
                    Text("Open ${step.url.toHttpUrlOrNull()?.host ?: step.url}", style = TrekType.body, color = Trek.colors.text)
                }
            }
        } else if (step != null) row("where") {
            Icon(painterResource(TrekSymbol.computer), null, tint = Trek.colors.text, modifier = Modifier.size(20.4.dp))
            Text("Finish signing in on $name: its browser has the page open.", style = TrekType.body, color = Trek.colors.text, modifier = Modifier.padding(start = 10.dp))
        }
        row("waiting", if (code != null) 46.dp else 16.dp) {
            Spinner()
            Text(
                if (code != null) "Waiting for you to sign in…" else "Waiting for the sign-in…", style = TrekType.body, color = Trek.colors.muted,
                modifier = Modifier.padding(start = 10.dp),
            )
        }
        action("Cancel sign-in", tag = "cancel-sign-in", onClick = cancel)
    }
}
