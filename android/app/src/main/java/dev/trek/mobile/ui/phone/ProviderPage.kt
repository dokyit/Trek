package dev.trek.mobile.ui.phone

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.phone.AccountsState
import dev.trek.mobile.phone.HuggingFace
import dev.trek.mobile.phone.PhoneAccount
import dev.trek.mobile.phone.PhoneCatalog
import dev.trek.mobile.phone.PhoneKeyCheck
import dev.trek.mobile.phone.PhoneKeys
import dev.trek.mobile.phone.PhoneProviderInfo
import dev.trek.mobile.phone.PhoneUsage
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.ui.AgentLogo
import dev.trek.mobile.ui.AgentLogos
import dev.trek.mobile.ui.MenuDivider
import dev.trek.mobile.ui.MenuRow
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.form.Confirm
import dev.trek.mobile.ui.form.FooterText
import dev.trek.mobile.ui.form.FormField
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.FormScope
import dev.trek.mobile.ui.form.RowsScope
import dev.trek.mobile.ui.form.action
import dev.trek.mobile.ui.form.destructive
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.webLink
import dev.trek.mobile.ui.integrations.signInTab
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import java.net.URI
import kotlinx.coroutines.delay

/**
 * Settings › This phone › one service: the user's accounts there, each with how it stands and
 * what's used of it, and adding one by signing in or with a key.
 */
@Composable
fun ProviderPage(model: AppModel, nav: Nav, id: String) {
    val phone = model.phone
    val p = PhoneCatalog.provider(id)
    if (phone == null || p == null) return FormPage(p?.name ?: "Service", nav::pop) {}
    val book = phone.book
    val s by book.state.collectAsStateWithLifecycle()
    val accounts = s.of(id)
    val signingIn = s.signingIn == id
    // One more account is being added; `replacing`: a new key for this one instead.
    var adding by rememberSaveable { mutableStateOf(false) }
    var replacing by rememberSaveable { mutableStateOf<String?>(null) }
    var name by rememberSaveable { mutableStateOf("") }
    // The key lives in memory only while it's typed: never in the page's saved state.
    var typed by remember { mutableStateOf("") }
    var notWhole by remember { mutableStateOf(false) }
    var saveFailed by remember { mutableStateOf(false) }
    var renaming by remember { mutableStateOf<PhoneAccount?>(null) }
    var removing by remember { mutableStateOf<PhoneAccount?>(null) }
    val browser = signInTab(model)
    val focus = LocalFocusManager.current
    val field = remember { FocusRequester() }
    val list = rememberLazyListState()
    // Said once: another visit to the page starts clean.
    DisposableEffect(id) { onDispose { book.clearNote(id) } }

    fun done() {
        adding = false
        replacing = null
        name = ""
        typed = ""
        notWhole = false
        saveFailed = false
    }
    fun signIn(again: String?) = model.later {
        if (book.signIn(p, browser, again, if (again == null) name else "") != null) done()
    }
    fun again(a: PhoneAccount) { if (a.signedIn || !p.takesKey) signIn(a.name) else replacing = a.name }
    fun save() {
        if (typed.isBlank()) return
        notWhole = !PhoneKeys.sendable(typed.trim())
        saveFailed = !notWhole && book.save(typed, p, replacing, name) == null
        if (notWhole || saveFailed) return
        focus.clearFocus()
        done()
    }

    LaunchedEffect(id) {
        book.reload()
        for (a in book.state.value.of(id)) if (!a.ended) {
            if (a.name !in book.state.value.checks) book.check(a.name)
            book.readUsage(a.name)
        }
    }
    var had by remember { mutableIntStateOf(accounts.size) }
    LaunchedEffect(accounts.map { it.name }, replacing) {
        if (accounts.size > had || (replacing != null && accounts.none { it.name == replacing })) done()
        had = accounts.size
    }
    // What's to be filled in opens under the accounts: bring it up from behind the tab bar.
    val open = adding || replacing != null
    LaunchedEffect(open) {
        if (!open) return@LaunchedEffect
        delay(350)
        list.animateScrollToItem((list.layoutInfo.totalItemsCount - 1).coerceAtLeast(0))
        if (p.takesKey && !p.signsIn) runCatching { field.requestFocus() }
    }

    FormPage(p.name, nav::pop, list = list) {
        section(key = "about") {
            row("about") {
                Row(Modifier.weight(1f).padding(vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    AgentLogo(p.id, 44.dp)
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(p.name, style = TrekType.title3, color = Trek.colors.label, modifier = Modifier.semantics { heading() })
                        Text(p.blurb, style = TrekType.subheadline, color = Trek.colors.text)
                        p.detail?.takeIf { accounts.isEmpty() || open }?.let { Text(it, style = TrekType.footnote, color = Trek.colors.muted) }
                    }
                }
            }
        }
        accounts.forEachIndexed { i, a ->
            section(if (i > 0) null else if (accounts.size > 1) "Accounts" else "Account", key = "account-${a.name}") {
                accountCard(
                    a.name, s.title(a), standing(s, a), isDefault = accounts.size > 1 && i == 0 && !a.ended,
                    usage = if (a.ended) null else s.usage[a.name], week = phone.week(a.agentKey), page = PhoneUsage.page(id),
                    fix = if (!a.ended && !s.refused(a)) null else if (a.signedIn || !p.takesKey) "Sign in again" else "New ${p.noun}",
                    fixing = signingIn, onFix = { again(a) },
                ) { close ->
                    MenuRow("Rename…", R.drawable.ic_pencil) { close(); renaming = a }
                    if (accounts.size > 1 && i > 0 && !a.ended) MenuRow("Use for New Threads", R.drawable.ic_square_and_pencil) { close(); book.setDefault(a) }
                    if (!a.ended) MenuRow("Check Its Models", R.drawable.ic_arrow_clockwise) {
                        close()
                        model.later { book.check(a.name); book.readUsage(a.name) }
                    }
                    // OpenRouter's sign-in gives an ordinary key of the user's.
                    if ((!a.signedIn || id == "openrouter") && !a.ended) MenuRow("Replace ${p.noun.replaceFirstChar { it.uppercase() }}…", R.drawable.ic_key) { close(); replacing = a.name }
                    if (p.signsIn && !a.ended) MenuRow(if (a.signedIn) "Sign In Again" else "Sign In Instead", R.drawable.ic_person_crop_circle) { close(); signIn(a.name) }
                    MenuDivider()
                    LeaveRow(a.signedIn) { close(); removing = a }
                }
            }
        }
        if (accounts.isEmpty() || open) add(p, s, accounts, replacing, signingIn, name, { name = it }, ::signIn, typed, { typed = it }, field, notWhole, saveFailed, ::save, ::done)
        else sectionOver(null, note(s, id)?.let { n -> { Note(n) } }, "more") {
            action("Add another account", enabled = !signingIn, key = "add", tag = "add-account") { if (p.takesKey) adding = true else signIn(null) }
        }
    }
    renaming?.let { a -> AccountRename(a.label.orEmpty(), { renaming = null }) { book.rename(a.name, it) } }
    removing?.let { a ->
        val threads = "Its threads stay on this ${ThisDevice.NOUN}; pick another model in them to carry on."
        Confirm(
            "${if (a.signedIn) "Sign out of" else "Remove"} “${s.title(a)}”?",
            if (id == "openrouter") "$threads The key itself stays in your OpenRouter account until you delete it there." else threads,
            if (a.signedIn) "Sign Out" else "Remove", { removing = null },
        ) { removing = null; model.later { book.remove(a) } }
    }
}

/** A menu's last row, which takes the account off this phone. (The iPhone's way-out symbol isn't in the set yet.) */
@Composable
internal fun LeaveRow(signedIn: Boolean, onClick: () -> Unit) {
    val red = Trek.colors.destructive
    MenuRow(if (signedIn) "Sign Out…" else "Remove…", if (signedIn) R.drawable.ic_rectangle_portrait_and_arrow_right else R.drawable.ic_trash, danger = true, tint = red, modifier = Modifier.testTag("account-leave"), onClick = onClick)
}

/** Adding an account: by the service's own sign-in, with a key, or either. */
private fun FormScope.add(
    p: PhoneProviderInfo, s: AccountsState, accounts: List<PhoneAccount>, replacing: String?, signingIn: Boolean,
    name: String, onName: (String) -> Unit, signIn: (String?) -> Unit,
    typed: String, onTyped: (String) -> Unit, field: FocusRequester, notWhole: Boolean, saveFailed: Boolean, save: () -> Unit, done: () -> Unit,
) {
    val more = accounts.isNotEmpty()
    fun RowsScope.nameField() = row("account-name") { FormField("Name, like Work or Personal", name, onName, Modifier.weight(1f), tag = "account-name") }
    if (p.signsIn && replacing == null) sectionOver(if (more) "Another account" else null, {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            note(s, p.id)?.let { Note(it) }
            FooterText(signInWords(p))
        }
    }, "sign-in") {
        if (more) nameField()
        row("sign-in") {
            Column(Modifier.weight(1f).padding(vertical = 6.dp)) {
                ServiceSignInButton(AgentLogos.glyph(p.id), "Sign in with ${p.name}", signingIn, "${p.id}-sign-in") { signIn(null) }
            }
        }
    }
    if (p.takesKey) section(
        accounts.firstOrNull { it.name == replacing }?.let { "New ${p.noun} for ${s.title(it)}" } ?: when {
            more && !p.signsIn -> "Another account"
            p.signsIn -> "Or paste a ${p.noun}"
            p.pays == PhoneProviderInfo.Pays.PLAN -> "Your plan's ${p.noun}"
            else -> "API ${p.noun}"
        },
        "Kept on this ${ThisDevice.NOUN} only, encrypted: not synced, not backed up. Never sent to a paired computer or to Trek.", key = "key",
    ) {
        if (more && !p.signsIn && replacing == null) nameField()
        row("api-key") { FormField(p.keyPrompt, typed, onTyped, Modifier.weight(1f).focusRequester(field), secret = true, tag = "api-key", onDone = save) }
        action("Save ${p.noun}", enabled = typed.isNotBlank(), key = "save", tag = "save-key") { save() }
        if (notWhole) trouble(PhoneKeys.notWhole(p.noun), "not-whole")
        if (saveFailed) trouble("This phone didn't keep the ${p.noun}. Try again.", "save-failed")
        webLink("Get a ${p.noun} at ${runCatching { URI(p.keysPage).host }.getOrNull() ?: p.keysPage}", p.keysPage, key = "get")
        if (more) action("Cancel", key = "cancel", tag = "cancel-add") { done() }
    }
}

private fun standing(s: AccountsState, a: PhoneAccount): AccountState {
    if (a.ended) return AccountState.Off("Not signed in")
    if (a.name in s.checking) return AccountState.Busy("Reading its models…")
    if (a.agentKey in s.out) return AccountState.AtLimit(s.usage[a.name]?.resets)
    when (val check = s.checks[a.name]) {
        is PhoneKeyCheck.Refused -> return AccountState.Refused(check.why)
        is PhoneKeyCheck.Unchecked -> return AccountState.Unknown(check.why)
        else -> Unit
    }
    val n = s.models[a.name].orEmpty().size
    return if (n > 0) AccountState.Ready("Ready · ${models(n)}") else AccountState.Unknown("Its models haven't been read yet")
}

private fun signInWords(p: PhoneProviderInfo): String {
    val kept = "Nothing to copy, and the sign-in stays on this ${ThisDevice.NOUN}, encrypted."
    return when (p.id) {
        HuggingFace.ID -> "Approve Trek on Hugging Face's page. Models run on your account's included credits, then at Hugging Face's prices. $kept"
        "nanogpt" -> "Approve Trek on NanoGPT's page, with a spending cap if you like. Models run on your balance there. $kept"
        else -> "Approve Trek on ${p.name}'s page. Models run on your credits there. $kept"
    }
}

/** What the page has to say: something that went wrong, or (true) what else can be done. */
private fun note(s: AccountsState, id: String): Pair<String, Boolean>? = s.notes[id]?.let { it to (s.advice[id] == it) }

@Composable
private fun Note(note: Pair<String, Boolean>) = Said(
    note.first, if (note.second) R.drawable.ic_info_circle else R.drawable.ic_exclamationmark_triangle_fill, 13f, TrekType.footnote,
    if (note.second) Trek.colors.text else Trek.colors.failed, Modifier.fillMaxWidth().testTag("account-note"), 0.dp, 6.dp,
)

/** What went wrong, small and in red. */
internal fun RowsScope.trouble(words: String, tag: String) =
    said(words, R.drawable.ic_exclamationmark_triangle_fill, 13f, TrekType.footnote, tag) { Trek.colors.failed }
