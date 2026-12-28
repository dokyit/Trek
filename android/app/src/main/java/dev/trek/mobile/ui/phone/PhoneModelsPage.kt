package dev.trek.mobile.ui.phone

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.compose.ui.text.font.FontWeight
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.phone.AccountsState
import dev.trek.mobile.phone.ChatGPTState
import dev.trek.mobile.phone.PhoneAgents
import dev.trek.mobile.phone.PhoneCatalog
import dev.trek.mobile.phone.PhoneProviderInfo
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.Places
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.BarWords
import dev.trek.mobile.ui.form.RowsScope
import dev.trek.mobile.ui.place
import dev.trek.mobile.ui.TrekSymbol

/**
 * Settings › This phone: the models threads on this phone can use, simplest first. The user's
 * subscriptions, then API keys and servers of their own.
 */
@Composable
fun PhoneModelsPage(model: AppModel, nav: Nav, onDone: (() -> Unit)? = null) {
    val phone = model.phone ?: return FormPage(ThisDevice.NAME, nav::pop, large = true) {}
    val version by phone.version.collectAsStateWithLifecycle()
    val chatGPT by phone.accounts.state.collectAsStateWithLifecycle()
    val s by phone.book.state.collectAsStateWithLifecycle()
    val servers = remember(version) { phone.servers.all().map { it to phone.servers.models(it).size } }
    LaunchedEffect(Unit) {
        phone.book.reload()
        phone.accounts.reload()
    }
    fun RowsScope.service(p: PhoneProviderInfo) =
        source(p.id, p.name, serviceWords(s, p), s.ready(p), "provider-${p.id}") { nav.push(place(Places.PROVIDER, p.id)) }

    FormPage(
        ThisDevice.NAME, if (onDone == null) nav::pop else null, large = true,
        trailing = { if (onDone != null) BarWords("Done", FontWeight.Normal, true, Modifier.testTag("setup-done"), onDone) },
    ) {
        if (chatGPT.all.isEmpty()) chatGPTSection(model, chatGPT)
        section(if (chatGPT.all.isEmpty()) "Other subscriptions" else "Your subscriptions", key = "subscriptions") {
            if (chatGPT.all.isNotEmpty()) source(PhoneAgents.CHATGPT, "ChatGPT", chatGPTWords(chatGPT, s.out), chatGPTReady(chatGPT, s.out), "chatgpt") { nav.push(place(Places.CHATGPT)) }
            for (p in PhoneCatalog.subscriptions) if (s.of(p.id).isNotEmpty()) service(p)
            addRow(R.drawable.ic_plus_circle, 21.6.dp, "Add a subscription", "Claude, Gemini, Grok Build, Copilot, Kimi, Mistral and more", "add-subscription") { nav.push(place(Places.SUBSCRIPTIONS)) }
        }
        section(
            "API keys and servers",
            "Messages go from this ${ThisDevice.NOUN} straight to the service you pick, never through Trek. A provider bills your own account with it.",
            key = "services",
        ) {
            val (set, unset) = PhoneCatalog.keyed.partition { s.of(it.id).isNotEmpty() }
            for (p in set) service(p)
            for ((server, n) in servers) {
                source(server.logo ?: server.agentKey, server.name, "${if (n > 0) models(n) else "No models yet"} · ${server.place}", n > 0, "server-${server.id}") {
                    nav.push(place(Places.SERVER, server.id))
                }
            }
            if (unset.isNotEmpty()) addRow(TrekSymbol.key, 21.6.dp, "Add an API key", "Anthropic, OpenAI, Google and more", "add-provider") { nav.push(place(Places.PROVIDERS)) }
            addRow(TrekSymbol.server, 21.6.dp, "Add your own server", "Ollama, LM Studio, llama.cpp or a company address", "add-server") {
                nav.push(place(Places.SERVER))
            }
        }
    }
    ChatGPTWelcome(model)
}

/** Whether a new thread could run on the ChatGPT account in use now. */
internal fun chatGPTReady(s: ChatGPTState, out: Set<String>): Boolean = s.active?.let { PhoneAgents.chatGPT(it.id) !in out } ?: false

internal fun chatGPTWords(s: ChatGPTState, out: Set<String>): String {
    val a = s.active ?: return when {
        s.all.any { it.ready } -> "Choose the account to use"
        s.all.any { it.signedIn } -> "Plan use is off"
        else -> "Sign in again to use your plan"
    }
    if (PhoneAgents.chatGPT(a.id) in out) return "Usage limit reached · ${s.label(a)}"
    val n = s.all.count { it.ready }
    return "Using your plan · ${if (n > 1) "$n accounts" else s.label(a)}"
}

/** "Work · 12 models", "2 accounts · 12 models", "Usage limit reached · Work". */
internal fun serviceWords(s: AccountsState, p: PhoneProviderInfo): String {
    val mine = s.of(p.id)
    val a = mine.firstOrNull { !it.ended } ?: return "Sign in again to use it"
    val who = if (mine.size > 1) "${mine.size} accounts" else s.title(a)
    if (mine.size == 1 && s.refused(a)) return "${p.name} refused this ${p.noun}"
    if (a.agentKey in s.out) return "Usage limit reached · ${s.title(a)}"
    val n = s.models[a.name].orEmpty().size
    return "$who · ${if (n > 0) models(n) else "No models yet"}"
}

/** Settings › This phone › Add an API key: the services billed by what's used, and what each is for. */
@Composable
fun ProvidersPage(model: AppModel, nav: Nav) {
    val phone = model.phone ?: return FormPage("Add an API key", nav::pop) {}
    val s by phone.book.state.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { phone.book.reload() }
    FormPage("Add an API key", nav::pop) {
        section(footer = "An API key is a long code you make on the provider's site and paste here. What you use is billed to your account there.", key = "providers") {
            for (p in PhoneCatalog.keyed) {
                source(p.id, p.name, if (s.of(p.id).isNotEmpty()) "Set up" else p.blurb, s.ready(p), "provider-${p.id}") { nav.push(place(Places.PROVIDER, p.id)) }
            }
        }
    }
}
