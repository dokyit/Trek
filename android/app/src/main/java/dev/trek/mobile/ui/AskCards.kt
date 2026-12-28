package dev.trek.mobile.ui

import android.content.ClipboardManager
import android.content.Context
import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.fragment.app.FragmentActivity
import dev.trek.mobile.R
import dev.trek.mobile.model.SecretWords
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.RuleDraft
import dev.trek.mobile.proto.SecretAsk
import dev.trek.mobile.proto.ServerAsk
import dev.trek.mobile.proto.ServerChoice
import dev.trek.mobile.proto.ServerField
import dev.trek.mobile.proto.ServerValue
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** A card that has only just come up takes no tap yet (the computer's `CLICK_GUARD`). */
private const val TAP_GUARD_MS = 400L

/**
 * A remote server asks before it does something: who asks, its message in its own plain words,
 * and exactly the choices or fields that came, pinned over the composer as every request is (the
 * iPhone's `ServerAskCard`).
 */
@Composable
fun ServerAskCard(
    ask: ServerAsk,
    /** The computer it runs on, and whether it's connected now. */
    machine: String,
    connected: Boolean,
    /** Sends the answer (null closes the card); `done` gets the refusal, or null. */
    answer: (Map<String, ServerValue>?, done: (String?) -> Unit) -> Unit,
) {
    val form = ask.form
    val view = LocalView.current
    val activity = LocalContext.current as? FragmentActivity
    val scope = rememberCoroutineScope()
    val given = remember(ask.request_id) { mutableStateMapOf<String, ServerValue>().apply { putAll(form.suggested) } }
    var note by remember(ask.request_id) { mutableStateOf<String?>(null) }
    var sending by remember(ask.request_id) { mutableStateOf(false) }
    var armed by remember(ask.request_id) { mutableStateOf(false) }
    LaunchedEffect(ask.request_id) {
        delay(TAP_GUARD_MS)
        armed = true
    }
    val off = sending || !connected

    fun go(given: Map<String, ServerValue>?) {
        sending = true
        Haptics.confirm(view)
        answer(given) { why ->
            sending = false
            note = why
            if (why != null) Haptics.reject(view)
        }
    }

    // A choice the server keeps needs the phone's owner, as "Allow for this session" does.
    fun send(picked: Map<String, ServerValue>?) {
        if (!armed || sending) return
        note = null
        if (!form.picksLasting(picked.orEmpty())) return go(picked)
        val a = activity ?: return
        sending = true
        scope.launch {
            val r = DeviceOwner.confirm(a, "Let ${form.from} do this without asking again.")
            sending = false
            when (r) {
                DeviceOwner.Result.Confirmed -> go(picked)
                DeviceOwner.Result.Cancelled -> Unit
                is DeviceOwner.Result.Refused -> note = r.message
            }
        }
    }

    CardChrome(TrekSymbol.permissions, form.title, "server-ask-card", strong = true) {
        form.account?.let { CardLine(it, Modifier.offset(y = (-8).dp)) }
        if (form.again) CardLine("${form.from} asks again: what it asked before ran out, or it has more to ask.")
        if (form.message.isNotEmpty()) ServerWords(form.message)
        val one = form.buttons
        if (one != null) {
            FieldName(one, picks = true)
            ServerButtons(ask, one, off, pick = { send(mapOf(one.key to ServerValue.Text(it.value))) }, cancel = { send(null) })
        } else {
            form.fields.forEach { field ->
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    FieldName(field, picks = false)
                    FieldInput(ask, field, given) { note = null }
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                QuietButton("Cancel", { send(null) }, Modifier.weight(1f).testTag("server-cancel"), enabled = !off)
                EmberButton(
                    if (form.fields.isEmpty()) "Continue" else "Answer", { send(given.toMap()) },
                    Modifier.weight(1f).testTag("server-answer"), enabled = !off && form.complete(given),
                )
            }
        }
        note?.let { Warning(it) }
        if (form.lasts) CardLine(
            if (ask.lasting) "An “always” choice is kept at ${form.from}, not in Trek."
            else "An “always” choice is kept at ${form.from}, not in Trek. It’s made on $machine.",
        )
    }
}

/** A footnote in the card's muted ink. */
@Composable
private fun CardLine(text: String, modifier: Modifier = Modifier) =
    Text(text, style = TrekType.footnote, color = Trek.colors.muted, modifier = modifier.fillMaxWidth())

@Composable
private fun Warning(text: String) {
    val c = Trek.colors
    Row(verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Icon(painterResource(TrekSymbol.warning), null, tint = c.caution, modifier = Modifier.padding(top = 1.dp).size(sym(13f)))
        Text(text, style = TrekType.footnote, color = c.caution)
    }
}

/** The server's words: never Markdown here, so nothing in them is a link or stands out as Trek's. */
@Composable
private fun ServerWords(message: String) {
    val c = Trek.colors
    val density = LocalDensity.current
    var expanded by remember(message) { mutableStateOf(false) }
    var long by remember(message) { mutableStateOf(false) }
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Box(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(c.text.copy(alpha = 0.05f))
                .heightIn(max = if (!long) 2000.dp else if (expanded) 320.dp else 170.dp)
                .verticalScroll(rememberScrollState(), enabled = expanded),
        ) {
            Text(
                message, style = TrekType.subheadline, color = c.text,
                modifier = Modifier.fillMaxWidth().padding(10.dp).testTag("server-message"),
                // Its whole height, padding included: one well over the fold folds.
                onTextLayout = { if (!long && it.size.height > with(density) { (170 + 24 - 20).dp.toPx() }) long = true },
            )
        }
        if (long) CardLink(if (expanded) "Show less" else "Show all of it") { expanded = !expanded }
    }
}

@Composable
private fun FieldName(field: ServerField, picks: Boolean) {
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(
            if (field.required || picks) field.shown else "${field.shown} (optional)",
            style = TrekType.inter(15f, FontWeight.Medium), color = Trek.colors.text,
        )
        if (field.about.isNotEmpty()) CardLine(field.about)
    }
}

/**
 * One pick: the yes for this once first, what the server would keep under it, its no last: one
 * over the other, as their names can be long; beside each other when it's only yes or no.
 */
@Composable
private fun ServerButtons(ask: ServerAsk, field: ServerField, off: Boolean, pick: (ServerChoice) -> Unit, cancel: () -> Unit) {
    val choices = field.choices
    val main = if (choices.any { it.no }) choices.firstOrNull { !it.no && !it.lasting } else null
    val rest = choices.filter { it != main && !it.no }
    val noes = choices.filter { it.no }
    @Composable
    fun plain(choice: ServerChoice, modifier: Modifier) = QuietButton(
        choice.shown, { pick(choice) }, modifier.testTag("server-choice-${choice.value}"),
        enabled = !off && !(choice.lasting && !ask.lasting),
    )
    @Composable
    fun primary(choice: ServerChoice, modifier: Modifier) =
        EmberButton(choice.shown, { pick(choice) }, modifier.testTag("server-choice-${choice.value}"), enabled = !off)
    if (rest.isEmpty() && noes.size == 1 && main != null) {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            plain(noes[0], Modifier.weight(1f))
            primary(main, Modifier.weight(1f))
        }
    } else {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            main?.let { primary(it, Modifier.fillMaxWidth()) }
            rest.forEach { plain(it, Modifier.fillMaxWidth()) }
            noes.forEach { plain(it, Modifier.fillMaxWidth()) }
            if (noes.isEmpty()) QuietButton("Cancel", cancel, Modifier.fillMaxWidth().testTag("server-cancel"), enabled = !off)
        }
    }
}

@Composable
private fun FieldInput(ask: ServerAsk, field: ServerField, given: MutableMap<String, ServerValue>, changed: () -> Unit) {
    when (field.kind()) {
        ServerField.Kind.TEXT, ServerField.Kind.NUMBER -> TrekField(
            given[field.key]?.typed.orEmpty(), { given[field.key] = ServerValue.Text(it); changed() },
            hint(field), Modifier.testTag("server-field-${field.key}"),
            keyboard = KeyboardOptions(
                capitalization = if (field.format == null) KeyboardCapitalization.Sentences else KeyboardCapitalization.None,
                autoCorrectEnabled = field.format == null,
                keyboardType = when {
                    field.kind() == ServerField.Kind.NUMBER -> KeyboardType.Number
                    field.format == "email" -> KeyboardType.Email
                    field.format == "uri" -> KeyboardType.Uri
                    else -> KeyboardType.Text
                },
            ),
            padding = PaddingValues(10.dp),
        )
        ServerField.Kind.YES_NO -> Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            PickRow("Yes", given[field.key] == ServerValue.Yes(true), several = false, enabled = !(field.lasting && !ask.lasting), Modifier.weight(1f)) {
                given[field.key] = ServerValue.Yes(true); changed()
            }
            PickRow("No", given[field.key] == ServerValue.Yes(false), several = false, enabled = true, Modifier.weight(1f)) {
                given[field.key] = ServerValue.Yes(false); changed()
            }
        }
        ServerField.Kind.CHOICE, ServerField.Kind.SEVERAL -> Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            val several = field.kind() == ServerField.Kind.SEVERAL
            field.choices.forEach { choice ->
                PickRow(choice.shown, given[field.key]?.has(choice.value) == true, several, enabled = !(choice.lasting && !ask.lasting), Modifier.fillMaxWidth()) {
                    given[field.key] = if (!several) ServerValue.Text(choice.value) else {
                        val now = (given[field.key] as? ServerValue.Several)?.all.orEmpty()
                        ServerValue.Several(if (choice.value in now) now - choice.value else now + choice.value)
                    }
                    changed()
                }
            }
        }
        ServerField.Kind.UNKNOWN -> Unit
    }
}

/** A radio or check row, as the question card's. */
@Composable
private fun PickRow(title: String, on: Boolean, several: Boolean, enabled: Boolean, modifier: Modifier, tap: () -> Unit) {
    val c = Trek.colors
    val view = LocalView.current
    val source = remember { MutableInteractionSource() }
    val shape = RoundedCornerShape(10.dp)
    val pick = { Haptics.tick(view); tap() }
    Row(
        modifier.pressable(source).clip(shape)
            .background(if (on) c.accent.copy(alpha = 0.08f) else Color.Transparent)
            .border(1.dp, if (on) c.accent.copy(alpha = 0.7f) else c.text.copy(alpha = 0.1f), shape)
            .then(
                if (several) Modifier.toggleable(on, source, null, enabled, Role.Checkbox) { pick() }
                else Modifier.selectable(on, source, null, enabled, Role.RadioButton) { pick() },
            )
            .padding(10.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Choice(on, several)
        Text(title, style = TrekType.subheadline, color = if (enabled) c.text else c.muted)
    }
}

private fun hint(field: ServerField): String = when (field.format) {
    "email" -> "name@example.com"
    "uri" -> "https://"
    "date" -> "2026-12-24"
    "date-time" -> "2026-12-24T09:30:00Z"
    else -> ""
}

/**
 * An agent asked for a secret: what it's called, why it wants it, and a field that hides what's
 * typed, pinned over the composer as every request is. The value goes once, to the computer that
 * asked; this phone keeps none of it (the iPhone's `SecretCard`).
 */
@Composable
fun SecretCard(
    ask: SecretAsk,
    agentName: String,
    machine: String,
    connected: Boolean,
    /** The computer takes it from here (`secret_answer`, and the request came with an id). */
    served: Boolean,
    /** The link to it is encrypted. */
    encrypted: Boolean,
    /** Sends it, or null to decline; `done` gets the refusal, or null. */
    answer: (String?, done: (String?) -> Unit) -> Unit,
    stop: () -> Unit,
    pairAgain: () -> Unit,
) {
    val c = Trek.colors
    val view = LocalView.current
    val context = LocalContext.current
    val key = ask.request_id + ask.name
    var value by remember(key) { mutableStateOf("") }
    var shown by remember(key) { mutableStateOf(false) }
    var pasted by remember(key) { mutableStateOf(false) }
    var sending by remember(key) { mutableStateOf(false) }
    var note by remember(key) { mutableStateOf<String?>(null) }
    // Answered: one quiet line, till the thread's own says it.
    var outcome by remember(key) { mutableStateOf<Boolean?>(null) }
    var focused by remember { mutableStateOf(false) }
    val clipboard = remember { context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager }

    fun send(declined: Boolean) {
        if (sending || !connected) return
        val v = value.trim()
        if (!declined && v.isEmpty()) return
        sending = true
        note = null
        if (declined) Haptics.reject(view) else Haptics.confirm(view)
        answer(if (declined) null else v) { why ->
            sending = false
            if (why == null) {
                // Pasted: it's cleared from the clipboard too.
                if (!declined && pasted && Build.VERSION.SDK_INT >= 28) runCatching { clipboard?.clearPrimaryClip() }
                value = ""
                outcome = !declined
            } else {
                note = why
                Haptics.reject(view)
            }
        }
    }

    outcome?.let { given ->
        Row(
            Modifier.fillMaxWidth().padding(vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally), verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(painterResource(if (given) R.drawable.ic_checkmark else R.drawable.ic_key_slash), null, tint = c.muted, modifier = Modifier.size(sym(13f)))
            Text(if (given) SecretWords.given(ask.name) else SecretWords.notGiven(ask.name), style = TrekType.inter(13f, FontWeight.Medium), color = c.muted)
        }
        return
    }

    CardChrome(TrekSymbol.key, "$agentName needs a secret", "secret-card") {
        // Its name as the agent gave it, and why.
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(ask.name, style = TrekType.mono(15f, FontWeight.SemiBold), color = c.text)
            if (ask.why.isNotEmpty()) Text(ask.why, style = TrekType.subheadline, color = c.muted)
        }
        when {
            !served -> {
                CardLine("$machine needs Trek ${SecretAsk.SINCE} or later to take it from here.")
                QuietButton("Stop the turn", stop, Modifier.fillMaxWidth(), enabled = connected)
            }
            !encrypted -> {
                CardLine("The link to $machine isn’t encrypted, so a secret can’t go over it. Pair again to encrypt it.")
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    QuietButton("Don’t give it", { send(true) }, Modifier.weight(1f), enabled = !sending && connected)
                    EmberButton("Pair again", pairAgain, Modifier.weight(1f))
                }
            }
            else -> {
                val shape = RoundedCornerShape(10.dp)
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 46.dp).clip(shape).background(c.window.copy(alpha = 0.7f))
                        .border(1.dp, if (focused) c.accent.copy(alpha = 0.7f) else c.text.copy(alpha = 0.12f), shape)
                        .padding(start = 12.dp, end = 5.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    BasicTextField(
                        value, { value = it; pasted = false; note = null },
                        Modifier.weight(1f).padding(vertical = 8.dp).onFocusChanged { focused = it.isFocused }
                            .semantics { contentDescription = ask.name }.testTag("secret-field"),
                        enabled = !sending,
                        textStyle = (if (shown) TrekType.mono(13f) else TrekType.body).copy(color = c.text),
                        cursorBrush = SolidColor(c.accent),
                        singleLine = true,
                        visualTransformation = if (shown) VisualTransformation.None else PasswordVisualTransformation(),
                        keyboardOptions = KeyboardOptions(
                            capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false,
                            keyboardType = KeyboardType.Password, imeAction = ImeAction.Send,
                        ),
                        keyboardActions = KeyboardActions(onSend = { send(false) }),
                        decorationBox = { inner ->
                            Box {
                                if (value.isEmpty()) Text(
                                    "Type or paste it", style = TrekType.body, maxLines = 1,
                                    color = c.text.copy(alpha = if (c.dark) 0.30f else 0.28f),
                                )
                                inner()
                            }
                        },
                    )
                    if (value.isEmpty()) {
                        // What was copied comes in only when it's tapped.
                        val has = clipboard?.hasPrimaryClip() == true
                        PasteButton(enabled = has && !sending) {
                            val text = clipboard?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString()
                            if (!text.isNullOrBlank()) {
                                value = text.trim()
                                pasted = true
                            }
                        }
                    } else if (!sending) {
                        Glyph(if (shown) R.drawable.ic_eye_slash else R.drawable.ic_eye, if (shown) "Hide what you typed" else "Show what you typed") { shown = !shown }
                        Glyph(R.drawable.ic_xmark_circle_fill, "Clear") { value = ""; pasted = false }
                    }
                }
                when {
                    !connected -> CardLine("$machine isn’t connected. Send it once it’s back.")
                    note != null -> Warning(note!!)
                    pasted -> CardLine("Once it’s sent, it’s cleared from the clipboard too.")
                    else -> CardLine("Goes encrypted to $machine, into a private file for this session. It stays out of the conversation.")
                }
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    QuietButton("Don’t give it", { send(true) }, Modifier.weight(1f).testTag("secret-decline"), enabled = !sending && connected)
                    EmberButton(
                        if (sending) "Sending…" else "Send", { send(false) }, Modifier.weight(1f).testTag("secret-send"),
                        enabled = value.isNotBlank() && !sending && connected,
                    )
                }
            }
        }
    }
}

/** The system's paste button, as iOS draws it in the field: a capsule in the accent, grey while there's nothing to paste. */
@Composable
private fun PasteButton(enabled: Boolean, onClick: () -> Unit) {
    val c = Trek.colors
    val source = remember { MutableInteractionSource() }
    val fill = if (enabled) c.accent else c.muted.copy(alpha = if (c.dark) 0.40f else 0.38f)
    val ink = if (enabled) c.onAccent else Color.White.copy(alpha = if (c.dark) 0.7f else 1f)
    Row(
        Modifier.height(36.dp).pressable(source).clip(CircleShape).background(fill)
            .clickable(source, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 12.dp).testTag("secret-paste"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Icon(painterResource(R.drawable.ic_doc_on_clipboard), null, tint = ink, modifier = Modifier.size(sym(15f)))
        Text("Paste", style = TrekType.body, color = ink)
    }
}

@Composable
private fun Glyph(icon: Int, label: String, onClick: () -> Unit) {
    Box(
        Modifier.size(width = 40.dp, height = 44.dp).clickable(role = Role.Button, onClick = onClick).semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) { Icon(painterResource(icon), null, tint = Trek.colors.muted, modifier = Modifier.size(sym(16f))) }
}

/**
 * An approval card's "Always allow…": the rule it would write, ready to shorten, then "Add rule and
 * allow" (after the screen lock: it lasts until it's removed). The computer checks the rule would
 * let this card's call through, and says why not when it wouldn't.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun AlwaysAllowSheet(
    item: Item, draft: RuleDraft, agentName: String, onDismiss: () -> Unit, onNotice: (String) -> Unit,
    add: (String, (Boolean) -> Unit) -> Unit,
) {
    val c = Trek.colors
    val activity = LocalContext.current as? FragmentActivity
    val scope = rememberCoroutineScope()
    var pattern by remember(item.id) { mutableStateOf(draft.pattern) }
    var busy by remember { mutableStateOf(false) }
    val title = item.title.orEmpty()
    val ground = with(c) { if (dark) raised else sidebar }
    val rowGround = c.text.copy(alpha = if (c.dark) 0.08f else 0.055f)
    fun addIt() {
        val p = pattern.trim()
        if (p.isEmpty() || busy) return
        val a = activity ?: return
        busy = true
        scope.launch {
            when (val r = DeviceOwner.confirm(a, "Let $agentName ${ApprovalWords.phrase(title)} without asking, until the rule is removed")) {
                DeviceOwner.Result.Confirmed -> add(p) { ok -> busy = false; if (ok) onDismiss() }
                DeviceOwner.Result.Cancelled -> busy = false
                is DeviceOwner.Result.Refused -> { busy = false; onNotice(r.message) }
            }
        }
    }
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(), containerColor = ground) {
        Column(Modifier.fillMaxWidth().fillMaxHeight(0.5f).imePadding().testTag("always-allow-sheet")) {
            Row(
                Modifier.fillMaxWidth().padding(horizontal = 16.dp).heightIn(min = 52.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                BarCapsule("Cancel", onDismiss, enabled = true, tag = "always-allow-cancel")
                Text(
                    "Always allow", style = TrekType.headline, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    textAlign = TextAlign.Center, modifier = Modifier.weight(1f).semantics { heading() },
                )
                BarCapsule("Add rule and allow", ::addIt, enabled = pattern.isNotBlank() && !busy, tag = "always-allow-add")
            }
            Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 8.dp)) {
                SheetHeader(ApprovalWords.heading(agentName, item.request_id.orEmpty(), title))
                Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(26.dp)).background(rowGround).padding(horizontal = 16.dp, vertical = 15.dp)) {
                    Text(item.detail.orEmpty(), style = TrekType.mono(13f), color = c.muted, maxLines = 4, overflow = TextOverflow.Ellipsis)
                }
                Spacer(Modifier.height(18.dp))
                SheetHeader("Allow ${draft.label.lowercase()}")
                Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(26.dp)).background(rowGround).padding(horizontal = 16.dp, vertical = 15.dp)) {
                    BasicTextField(
                        pattern, { pattern = it }, Modifier.fillMaxWidth().semantics { contentDescription = draft.placeholder }.testTag("always-allow-pattern"),
                        textStyle = TrekType.mono(15f).copy(color = c.text), cursorBrush = SolidColor(c.text),
                        keyboardOptions = KeyboardOptions(KeyboardCapitalization.None, autoCorrectEnabled = false),
                        decorationBox = { inner ->
                            Box {
                                if (pattern.isEmpty()) Text(draft.placeholder, style = TrekType.mono(15f), color = c.text.copy(alpha = 0.3f))
                                inner()
                            }
                        },
                    )
                }
                Text(
                    "It runs without asking from now on. The computer's Settings › Permissions lists it, and it can be removed there or from this phone's Trek settings.",
                    style = TrekType.footnote, color = c.muted, modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp),
                )
            }
        }
    }
}

@Composable
private fun SheetHeader(text: String) =
    Text(text, style = TrekType.inter(17f), color = Trek.colors.muted, modifier = Modifier.padding(start = 16.dp, bottom = 10.dp, top = 6.dp))

/** A bar's button on a sheet: its words in a glass capsule. */
@Composable
private fun BarCapsule(text: String, onClick: () -> Unit, enabled: Boolean, tag: String) {
    val c = Trek.colors
    val source = remember { MutableInteractionSource() }
    Box(
        Modifier.height(44.dp).pressable(source, small = true).glass(RoundedCornerShape(50))
            .clickable(source, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 16.dp).testTag(tag),
        contentAlignment = Alignment.Center,
    ) { Text(text, style = TrekType.body, color = if (enabled) c.text else c.muted, maxLines = 1) }
}

/**
 * Where the transcript would be when its computer didn't send it: what's wrong, and a way to try
 * again (the iPhone's `TranscriptWaiting`).
 */
@Composable
fun CouldNotLoad(why: String, retry: () -> Unit) {
    val c = Trek.colors
    Column(
        Modifier.fillMaxWidth().statusBarsPadding().padding(top = BarHeight + 12.dp + 70.dp)
            .padding(horizontal = 32.dp).testTag("could-not-load"),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(painterResource(TrekSymbol.alert), null, tint = c.muted, modifier = Modifier.size(sym(28f)))
        Text("Couldn't load this thread", style = TrekType.headline, color = c.text, textAlign = TextAlign.Center)
        Text(why, style = TrekType.subheadline, color = c.muted, textAlign = TextAlign.Center)
        Box(Modifier.padding(top = 4.dp)) { BarCapsule("Try again", retry, enabled = true, tag = "try-again") }
    }
}
