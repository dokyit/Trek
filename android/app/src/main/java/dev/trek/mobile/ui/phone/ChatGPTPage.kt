package dev.trek.mobile.ui.phone

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.phone.ChatGPTAccount
import dev.trek.mobile.phone.ChatGPTAccounts
import dev.trek.mobile.phone.ChatGPTEndpoints
import dev.trek.mobile.phone.ChatGPTState
import dev.trek.mobile.phone.PhoneAgents
import dev.trek.mobile.phone.PhoneModels
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.ui.AgentLogo
import dev.trek.mobile.ui.InkButton
import dev.trek.mobile.ui.MenuDivider
import dev.trek.mobile.ui.MenuRow
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.form.Confirm
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.FormScope
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.form.action
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.openUrl
import dev.trek.mobile.ui.integrations.signInTab
import dev.trek.mobile.ui.pressable
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.launch

/**
 * Settings › This phone › ChatGPT: the user's ChatGPT plans in Trek (OpenAI's UI guidelines for plan
 * usage: what the button says, the first-time card, where usage is managed). Each account with how
 * it stands, and the same things to do with it as any other service's.
 */
@Composable
fun ChatGPTPage(model: AppModel, nav: Nav) {
    val phone = model.phone ?: return FormPage("ChatGPT", nav::pop) {}
    val accounts = phone.accounts
    val s by accounts.state.collectAsStateWithLifecycle()
    val book by phone.book.state.collectAsStateWithLifecycle()
    val version by phone.version.collectAsStateWithLifecycle()
    val browser = signInTab(model)
    val read = remember(version, s.all) { s.all.associate { it.id to phone.lists.cached(ChatGPTAccounts.list(it.id)).size } }
    var renaming by remember { mutableStateOf<ChatGPTAccount?>(null) }
    var removing by remember { mutableStateOf<ChatGPTAccount?>(null) }
    DisposableEffect(Unit) { onDispose { accounts.clearNote() } }
    LaunchedEffect(Unit) { accounts.reload() }
    fun signIn(a: ChatGPTAccount?, consent: Boolean = false) = model.later { accounts.signIn(a, browser, consent) }

    FormPage("ChatGPT", nav::pop) {
        chatGPTSection(model, s)
        s.listed.forEachIndexed { i, a ->
            val active = a.id == s.active?.id
            section(if (i > 0) null else if (s.listed.size > 1) "Accounts" else "Account", key = "account-${a.id}") {
                accountCard(
                    a.id, s.label(a), standing(s, a, PhoneAgents.chatGPT(a.id) in book.out, read[a.id] ?: 0), isDefault = active && s.all.count { it.ready } > 1,
                    week = phone.week(PhoneAgents.chatGPT(a.id)), page = if (a.ready) ChatGPTEndpoints.USAGE else null, pageWords = "Manage usage",
                    fix = if (!a.signedIn) "Sign in again" else if (!a.usesPlan) "Turn on plan use" else null, fixing = s.signingIn,
                    onFix = { signIn(a, consent = a.signedIn) },
                ) { close ->
                    MenuRow("Rename…", R.drawable.ic_pencil) { close(); renaming = a }
                    if (a.ready && !active) MenuRow("Use for New Threads", R.drawable.ic_square_and_pencil) { close(); model.later { accounts.use(a) } }
                    if (a.ready) {
                        MenuRow("Check Its Models", R.drawable.ic_arrow_clockwise) {
                            close()
                            accounts.clearNote()
                            model.later { accounts.readModels(a) }
                        }
                        MenuRow("Sign In Again", R.drawable.ic_person_crop_circle) { close(); signIn(a) }
                    }
                    MenuDivider()
                    LeaveRow(a.signedIn) { close(); removing = a }
                }
            }
        }
        if (s.all.isNotEmpty()) section(key = "another") {
            action(if (s.signedIn.isNotEmpty()) "Add another account" else "Use a different account", enabled = !s.signingIn, key = "another", tag = "chatgpt-another") { signIn(null) }
        }
    }
    renaming?.let { a -> AccountRename(s.labels[a.id].orEmpty(), { renaming = null }) { accounts.rename(a, it) } }
    removing?.let { a ->
        Confirm(
            "${if (a.signedIn) "Sign out of" else "Remove"} “${s.label(a)}”?",
            if (a.signedIn) "Its threads stay on this ${ThisDevice.NOUN}. Sign in to it again, or pick another model in them, to carry on."
            else "It leaves this list. Its threads stay on this ${ThisDevice.NOUN}; pick another model in them to carry on.",
            if (a.signedIn) "Sign Out" else "Remove", { removing = null },
        ) { removing = null; if (a.signedIn) model.later { accounts.signOut(a) } else accounts.forget(a) }
    }
    ChatGPTWelcome(model)
}

private fun standing(s: ChatGPTState, a: ChatGPTAccount, out: Boolean, read: Int): AccountState = when {
    a.id in s.leaving -> AccountState.Busy("Signing out…")
    !a.signedIn -> AccountState.Off("Not signed in")
    !a.usesPlan -> AccountState.Off("Signed in. Plan use is off")
    out -> AccountState.AtLimit(null)
    a.id in s.reading -> AccountState.Busy("Reading its models…")
    read > 0 -> AccountState.Ready("Using your plan · ${models(read)}")
    else -> AccountState.Unknown("Its models haven't been read yet")
}

/**
 * What the plan does in Trek, and the button that signs in to it while nothing is: first in
 * Settings › This phone, and on ChatGPT's own page.
 */
internal fun FormScope.chatGPTSection(model: AppModel, s: ChatGPTState) = section(
    footer = if (s.signedIn.isEmpty()) "Your sign-in stays on this ${ThisDevice.NOUN}, encrypted." else null, key = "chatgpt",
) {
    row("card", closesAtText = true) {
        val c = Trek.colors
        val browser = signInTab(model)
        Column(Modifier.weight(1f).padding(vertical = 6.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            if (s.signedIn.isNotEmpty()) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                AgentLogo("openai", 44.dp)
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text("ChatGPT", style = TrekType.title3, color = c.label, modifier = Modifier.semantics { heading() })
                    Text("Your ChatGPT plan or credits", style = TrekType.subheadline, color = c.label)
                }
            } else {
                Row(Modifier.semantics(mergeDescendants = true) { heading() }, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    AgentLogo("openai", 30.dp)
                    Text("Use your ChatGPT plan", style = TrekType.title3, color = c.label)
                }
                Text(
                    "Run threads on this ${ThisDevice.NOUN} with the usage included in your ChatGPT plan or credits. There's no key to copy.",
                    style = TrekType.subheadline, color = c.muted,
                )
                // OpenAI's words for it.
                ServiceSignInButton(R.drawable.glyph_openai, "Continue with ChatGPT", s.signingIn, "continue-with-chatgpt") { model.later { model.phone?.accounts?.signIn(s.last, browser) } }
                s.last?.let { Text("Signs in to ${s.label(it)} again.", style = TrekType.footnote, color = c.muted) }
            }
            s.note?.let { Said(it, R.drawable.ic_exclamationmark_triangle_fill, 13f, TrekType.footnote, c.failed, Modifier.testTag("chatgpt-note"), 0.dp, 6.dp) }
        }
    }
}

/**
 * The button that opens a service's own sign-in page: its mark and its name, black on light and white
 * on dark, at the proportions of OpenAI's brand sheet (45 high, a 21dp mark, 12dp corners).
 */
@Composable
internal fun ServiceSignInButton(glyph: Int?, words: String, busy: Boolean, tag: String, onClick: () -> Unit) {
    val dark = Trek.colors.dark
    val ink = if (dark) Color.Black else Color.White
    val source = remember { MutableInteractionSource() }
    Row(
        Modifier.widthIn(max = 340.dp).fillMaxWidth().heightIn(min = 45.dp).pressable(source).clip(RoundedCornerShape(12.dp))
            .background(if (dark) Color.White else Color.Black)
            .clickable(source, null, !busy, role = Role.Button, onClick = onClick).testTag(tag)
            .padding(horizontal = 18.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
    ) {
        if (busy) Spinner(21.dp, ink) else if (glyph != null) Icon(painterResource(glyph), null, tint = ink, modifier = Modifier.size(21.dp))
        Text(words, style = TrekType.headline, color = ink)
    }
}

/**
 * "Using ChatGPT plan", with where its usage is managed: in the model menu and over the composer of a
 * thread that runs on `agent`. At the limit it says so on a plate of its own, and Manage usage is what
 * to do.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ChatGPTPlanRow(phone: PhoneModels, agent: String, modifier: Modifier = Modifier) {
    val c = Trek.colors
    val context = LocalContext.current
    val s by phone.accounts.state.collectAsStateWithLifecycle()
    val book by phone.book.state.collectAsStateWithLifecycle()
    val limited = s.of(agent)?.let { PhoneAgents.chatGPT(it.id) in book.out } == true
    val style = TrekType.footnote
    val ink = if (limited) c.text else c.muted
    val plate = if (limited) Modifier.clip(RoundedCornerShape(14.dp)).background(c.text.copy(alpha = 0.06f)).padding(10.dp) else Modifier
    // Beside each other, or one over the other where the words are large.
    FlowRow(
        modifier.then(plate).testTag("chatgpt-plan"),
        horizontalArrangement = if (limited) Arrangement.SpaceBetween else Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
            Icon(painterResource(R.drawable.glyph_openai), null, tint = ink, modifier = Modifier.size(15.dp))
            Text(if (limited) "Usage limit reached" else "Using ChatGPT plan", style = style.copy(fontWeight = if (limited) FontWeight.SemiBold else FontWeight.Medium), color = ink)
        }
        Text(
            "Manage usage", style = style.copy(fontWeight = FontWeight.SemiBold), color = if (limited) c.window else c.accent,
            modifier = Modifier.clip(CircleShape).then(if (limited) Modifier.background(c.text) else Modifier)
                .clickable(role = Role.Button) { openUrl(context, ChatGPTEndpoints.USAGE) }
                .padding(horizontal = if (limited) 12.dp else 0.dp, vertical = if (limited) 6.dp else 0.dp),
        )
    }
}

/** Once, after the first sign-in with plan use on. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ChatGPTWelcome(model: AppModel) {
    val accounts = model.phone?.accounts ?: return
    val s by accounts.state.collectAsStateWithLifecycle()
    if (!s.welcoming) return
    val c = Trek.colors
    val context = LocalContext.current
    val sheet = rememberModalBottomSheetState()
    val scope = rememberCoroutineScope()
    ModalBottomSheet(accounts::welcomed, sheetState = sheet, containerColor = c.raised) {
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(24.dp).testTag("chatgpt-welcome"),
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            AgentLogo("openai", 56.dp)
            Text("You're using your ChatGPT plan", style = TrekType.inter(22f, FontWeight.SemiBold), color = c.text, textAlign = TextAlign.Center, modifier = Modifier.semantics { heading() })
            Text(
                "ChatGPT threads on this ${ThisDevice.NOUN} use the usage included in your plan or credits. You can see it, and give Trek a limit, in ChatGPT's settings.",
                style = TrekType.body, color = c.muted, textAlign = TextAlign.Center,
            )
            InkButton("Got it", { scope.launch { sheet.hide(); accounts.welcomed() } }, Modifier.fillMaxWidth().padding(top = 8.dp).testTag("chatgpt-got-it"))
            Text(
                "Manage usage", style = TrekType.subheadline, color = c.accent,
                modifier = Modifier.clickable(role = Role.Button) { openUrl(context, ChatGPTEndpoints.USAGE) },
            )
        }
    }
}
