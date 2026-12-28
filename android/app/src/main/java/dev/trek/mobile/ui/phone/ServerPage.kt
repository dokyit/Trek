package dev.trek.mobile.ui.phone

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.phone.CustomServer
import dev.trek.mobile.phone.CustomServerCheck
import dev.trek.mobile.phone.CustomServers
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.Places
import dev.trek.mobile.ui.form.Confirm
import dev.trek.mobile.ui.form.FormField
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.RowsScope
import dev.trek.mobile.ui.form.action
import dev.trek.mobile.ui.form.placeholder
import dev.trek.mobile.ui.form.words
import dev.trek.mobile.ui.glass
import dev.trek.mobile.ui.place
import dev.trek.mobile.ui.pressable
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import dev.trek.mobile.ui.TrekSymbol

/** Which test is under way: another address, or another test, ends the one before. */
private class Turn { var now = 0 }

/**
 * Settings › This phone › a server of the user's own: its name, address and key, a test that says
 * what's wrong, and its models, listed or typed by hand. `opened` null: adding one.
 */
@Composable
fun ServerPage(model: AppModel, nav: Nav, opened: String?) {
    val phone = model.phone ?: return FormPage("Your own server", nav::pop) {}
    val version by phone.version.collectAsStateWithLifecycle()
    var id by rememberSaveable { mutableStateOf(opened) }
    val server = remember(version, id) { id?.let { phone.servers.server(it) } }
    var name by rememberSaveable { mutableStateOf(server?.name.orEmpty()) }
    var address by rememberSaveable { mutableStateOf(server?.baseURL.orEmpty()) }
    var typed by rememberSaveable { mutableStateOf(ArrayList(server?.typed.orEmpty())) }
    var modelId by rememberSaveable { mutableStateOf("") }
    // In memory only while it's typed: never in the page's saved state.
    var key by remember { mutableStateOf("") }
    /** What the last test found, for the address and key as they were then. */
    var check by remember { mutableStateOf<CustomServerCheck?>(null) }
    var checking by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    var saved by remember { mutableStateOf(false) }
    var removing by remember { mutableStateOf(false) }
    val turn = remember { Turn() }
    val focus = LocalFocusManager.current
    val atAddress = remember { FocusRequester() }
    val page = remember(opened) { if (opened == null) place(Places.SERVER) else place(Places.SERVER, opened) }

    fun base(): String? = runCatching { CustomServers.address(address) }.getOrNull()
    val hasKey = remember(version, server) { server != null && phone.keys.has(server.keyName) }
    /** A key is for the address it was given with: another one gets none until it's typed again. */
    fun keepsKey(): Boolean {
        val s = server ?: return false
        return hasKey && base()?.let { CustomServers.origin(it) == CustomServers.origin(s.baseURL) } == true
    }
    val found = check
    val listed = when {
        found is CustomServerCheck.Works -> found.models
        server != null && base() == server.baseURL -> phone.lists.cached(server.keyName)
        else -> emptyList()
    }
    val empty = address.isBlank()

    // What was found is about what was tested.
    fun outdated() { turn.now += 1; checking = false; check = null; problem = null; saved = false }
    fun refused() { problem = "This phone didn't do that. Try again." }
    fun addModel() {
        val m = modelId.trim()
        if (m.isEmpty()) return
        if (m !in typed && listed.none { it.id == m }) typed = ArrayList(typed + m)
        modelId = ""
        saved = false
    }
    fun readAddress(): String? = try { CustomServers.address(address) } catch (e: CustomServers.BadAddress) { problem = e.words; null }
    /** The key a test or a save uses: the one typed, else the one saved for this address. */
    fun keyNow(): String = key.trim().ifEmpty { if (keepsKey()) server?.let { phone.keys.key(it.keyName) }.orEmpty() else "" }
    /** Asks the server; null when something was changed while it was asked: that answer is about something else. */
    suspend fun ask(base: String): CustomServerCheck? {
        val mine = ++turn.now
        checking = true
        problem = null
        val said = CustomServerCheck.run(base, keyNow(), phone.http)
        if (turn.now != mine) return null
        checking = false
        check = said
        return said
    }
    fun test() {
        focus.clearFocus()
        val base = readAddress() ?: return
        model.later { ask(base) }
    }
    fun save() {
        // Typed and not added yet: it counts.
        addModel()
        focus.clearFocus()
        val base = readAddress() ?: return
        model.later {
            val said = check ?: ask(base) ?: return@later
            val newKey = key.trim()
            val keeps = keepsKey()
            val called = name.trim().ifEmpty { CustomServers.name(base) }
            val s = server?.copy(name = called, baseURL = base, typed = typed.toList()) ?: CustomServer(called, base, typed.toList())
            if (newKey.isNotEmpty()) {
                if (!phone.keys.save(newKey, s.keyName)) return@later refused()
            } else if (hasKey && !keeps) {
                if (!phone.keys.remove(s.keyName)) return@later refused()
            }
            phone.servers.save(s)
            if (said is CustomServerCheck.Works) phone.listed(s, said.models)
            id = s.id
            name = s.name
            key = ""
            // Its models are in the menu: done here. Without any, what's wrong stays on the page.
            if (phone.servers.models(s).isEmpty()) saved = true else nav.close(page)
        }
    }

    LaunchedEffect(Unit) { if (opened == null && address.isEmpty()) runCatching { atAddress.requestFocus() } }
    FormPage(server?.name ?: "Your own server", nav::pop, trailing = { SaveButton(!empty && !checking, ::save) }) {
        section(
            footer = "Any server that speaks OpenAI's API: Ollama, LM Studio or llama.cpp on your own network or Tailscale, or your company's address. " +
                "The key stays on this ${ThisDevice.NOUN}, encrypted.",
            key = "server",
        ) {
            row("name") { FormField("Name (optional)", name, { name = it }, Modifier.weight(1f), tag = "server-name", onDone = { atAddress.requestFocus() }) }
            row("address") {
                FormField(
                    "Address, like 192.168.1.20:11434", address, { address = it; outdated() }, Modifier.weight(1f).focusRequester(atAddress),
                    url = true, tag = "server-address", onDone = ::test,
                )
            }
            row("key") {
                FormField(
                    if (keepsKey()) "Key saved. Type another to replace it" else "Key, if it needs one", key,
                    { key = it; if (it.isNotEmpty()) outdated() }, Modifier.weight(1f), secret = true, tag = "server-key", onDone = ::test,
                )
            }
            action("Test the connection", enabled = !empty, busy = checking, key = "test", tag = "server-test") { test() }
            val wrong = problem
            if (wrong != null) said(wrong, TrekSymbol.warning, 15f, TrekType.subheadline, "server-problem") { Trek.colors.failed }
            else if (found != null) result(found)
            if (saved) said("Saved. Its models appear once it answers.", TrekSymbol.done, 15f, TrekType.subheadline, "server-saved") { Trek.colors.done }
        }
        if (listed.isNotEmpty() || typed.isNotEmpty() || found == CustomServerCheck.NoList || server != null) section(
            "Models", "The id is the name the server knows the model by, like qwen3:8b.", key = "models",
        ) {
            for (m in listed.take(50)) words(m.label, key = "listed-${m.id}", color = { Trek.colors.text })
            if (listed.size > 50) words("and ${listed.size - 50} more", key = "more")
            for (m in typed) row("typed-$m") {
                Text(m, style = TrekType.body, color = Trek.colors.text, modifier = Modifier.weight(1f))
                Icon(
                    painterResource(R.drawable.ic_minus_circle_fill), null, tint = Trek.colors.muted,
                    modifier = Modifier.clickable(remember { MutableInteractionSource() }, null, role = Role.Button) { typed = ArrayList(typed - m); saved = false }
                        .semantics { contentDescription = "Remove $m" }.size(20.4.dp),
                )
            }
            row("add-model") {
                FormField("Add a model by its id", modelId, { modelId = it }, Modifier.weight(1f), plain = true, tag = "server-model", onDone = ::addModel)
                val can = modelId.isNotBlank()
                Text(
                    "Add", style = TrekType.body, color = if (can) Trek.colors.text else Trek.colors.placeholder,
                    modifier = Modifier.padding(start = 10.dp)
                        .clickable(remember { MutableInteractionSource() }, null, can, role = Role.Button) { addModel() }.testTag("server-model-add"),
                )
            }
        }
        if (server != null) section(key = "remove") {
            if (hasKey) action("Remove its key", destructive = true, key = "remove-key", tag = "server-remove-key") { if (!phone.keys.remove(server.keyName)) refused() }
            action("Remove this server", destructive = true, key = "remove", tag = "server-remove") { removing = true }
        }
    }
    if (removing && server != null) Confirm("Remove ${server.name}?", "Its key goes too. Threads that used it stay.", "Remove", { removing = false }) {
        removing = false
        if (phone.servers.remove(server)) nav.close(page) else refused()
    }
}

private fun RowsScope.result(check: CustomServerCheck) = when (check) {
    is CustomServerCheck.Works -> said("It works: ${models(check.models.size)}", TrekSymbol.done, 15f, TrekType.subheadline, "server-result") { Trek.colors.done }
    CustomServerCheck.NoList -> said(
        "It answers, but doesn't list its models. Add one by its id below.", TrekSymbol.done, 15f, TrekType.subheadline, "server-result",
    ) { Trek.colors.text }
    is CustomServerCheck.Failed -> said(check.why, TrekSymbol.warning, 15f, TrekType.subheadline, "server-result") { Trek.colors.failed }
}

/** Save, in the bar. */
@Composable
private fun SaveButton(enabled: Boolean, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    Box(
        Modifier.height(44.dp).pressable(source).glass(CircleShape)
            .clickable(source, null, enabled, role = Role.Button, onClick = onClick).testTag("server-save").padding(horizontal = 16.dp),
        contentAlignment = Alignment.Center,
    ) { Text("Save", style = TrekType.body, color = if (enabled) Trek.colors.text else Trek.colors.placeholder) }
}
