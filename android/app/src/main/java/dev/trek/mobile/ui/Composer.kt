package dev.trek.mobile.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.height
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.withFrameNanos
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.withStyle
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import dev.trek.mobile.model.ComposerAttachments
import dev.trek.mobile.model.Dictated
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.trek.mobile.R
import dev.trek.mobile.model.ComposerRules
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * The floating glass composer under a thread, as Trek on iPhone draws it. + attaches photos (and,
 * from a computer that takes them, videos and files); the mic dictates. While a turn runs, a
 * follow-up steers it or waits for after it (the computer's follow-up setting, changeable here),
 * and an empty box's button is Stop.
 */
@Composable
fun Composer(
    text: String,
    onText: (String) -> Unit,
    placeholder: String,
    working: Boolean,
    mode: String,
    onMode: (String) -> Unit,
    busy: Boolean,
    onSend: () -> Unit,
    onStop: () -> Unit,
    modifier: Modifier = Modifier,
    attached: ComposerAttachments = remember { ComposerAttachments() },
    /** The computer takes videos and files (`uploads`). */
    uploads: Boolean = false,
    onNotice: (String) -> Unit = {},
    dictation: Dictation? = null,
    /** Raised to bring the keyboard up (a message taken back to edit). */
    focusRequest: Int = 0,
    /** What's typed didn't go, and why ([HeldNotice]): over the box, the two on one card. Its own buttons send meanwhile. */
    notice: (@Composable () -> Unit)? = null,
) {
    val c = Trek.colors
    val view = LocalView.current
    val context = LocalContext.current
    val uploading = attached.uploading
    val button = ComposerRules.button(working, text, attached = !attached.isEmpty)
    val given = dictation ?: LocalDictation.current
    val voice = given ?: remember { Dictation(context.applicationContext) }
    val keyboard = LocalSoftwareKeyboardController.current
    val focus = remember { FocusRequester() }
    var focused by remember { mutableStateOf(false) }
    // The keyboard comes up even when the field already had focus (and had put it away).
    LaunchedEffect(focusRequest) { if (focusRequest > 0) { runCatching { focus.requestFocus() }; keyboard?.show() } }
    // Where the caret goes back to if the dictation is dropped.
    var wasFocused by remember { mutableStateOf(false) }
    val currentText by rememberUpdatedState(text)
    val currentOnText by rememberUpdatedState(onText)
    // The caret goes back once the field is there again, a frame after listening ends.
    var refocus by remember { mutableStateOf(false) }
    LaunchedEffect(voice.listening, refocus) {
        if (refocus && !voice.listening) {
            withFrameNanos { }
            runCatching { focus.requestFocus() }
            refocus = false
        }
    }
    // Fold what's been heard into the field, after whatever was typed, and stop listening.
    fun keepDictation(focusAfter: Boolean = true) {
        val kept = voice.keep()
        if (kept.isNotEmpty()) currentOnText(Dictated(kept).mergedInto(currentText))
        if (focusAfter) refocus = true
    }
    val hear = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) voice.start(onNotice)
        else onNotice("Trek needs the microphone to hear you. Turn it on in Settings › Apps › Trek › Permissions.")
    }
    fun listen() {
        wasFocused = focused
        // Keyboard down first: the waveform takes the field's place.
        keyboard?.hide()
        if (ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) voice.start(onNotice)
        else hear.launch(Manifest.permission.RECORD_AUDIO)
    }
    // Listening can't carry on in the background; keep the words rather than lose them.
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle, voice) {
        val watch = LifecycleEventObserver { _, e -> if (e == Lifecycle.Event.ON_PAUSE && voice.listening) keepDictation(focusAfter = false) }
        lifecycle.addObserver(watch)
        onDispose {
            lifecycle.removeObserver(watch)
            // Leaving the thread stops listening and keeps the words in the draft.
            if (voice.listening) keepDictation(focusAfter = false)
        }
    }
    // The words with the caret. Words put back from outside (a message that didn't go) put the
    // caret at their end, so what's typed next follows them.
    var field by remember { mutableStateOf(TextFieldValue(text, TextRange(text.length))) }
    val shown = if (field.text == text) field else TextFieldValue(text, TextRange(text.length)).also { field = it }
    val panel = RoundedCornerShape(Trek.corner(22f))
    Column(modifier.fillMaxWidth().then(if (notice == null) Modifier else Modifier.glass(panel))) {
    if (notice != null) {
        Box(Modifier.background(c.text.copy(alpha = 0.05f))) { notice() }
        Box(Modifier.fillMaxWidth().height(0.75.dp).background(c.border))
    }
    // One card then, and the row has no glass of its own.
    Row(Modifier.fillMaxWidth().padding(if (notice == null) 0.dp else 4.dp), verticalAlignment = Alignment.Bottom) {
        // While dictating the capsule takes the full width.
        AnimatedVisibility(!voice.listening, enter = fadeIn() + expandHorizontally(), exit = fadeOut() + shrinkHorizontally()) {
            Box(Modifier.padding(end = 8.dp).alpha(if (uploading) 0.5f else 1f)) {
                AttachButton(attached, uploads, enabled = !uploading, onNotice = onNotice, onGlass = notice != null)
            }
        }
        Row(Modifier.weight(1f).then(if (notice == null) Modifier.glass(panel) else Modifier), verticalAlignment = Alignment.Bottom) {
            Column(Modifier.weight(1f).padding(start = if (notice == null) 16.dp else 4.dp, top = 11.dp, bottom = 11.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                if (!attached.isEmpty) AttachmentStrip(attached, locked = uploading)
                AnimatedVisibility(working, enter = fadeIn(), exit = fadeOut()) { ModeChip(mode, onMode) }
                if (voice.listening) {
                    // While dictating, the words as heard: typed ones plain, those still being
                    // heard italic and muted.
                    val heard = voice.heard.text
                    Text(
                        if (text.isEmpty() && heard.isEmpty()) AnnotatedString("Listening…", SpanStyle(color = c.muted)) else listeningText(text, heard, c.muted),
                        style = TrekType.body.copy(color = c.text), maxLines = 6, overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.fillMaxWidth().testTag("listening"),
                    )
                    DictationWave(voice.levels, Modifier.padding(top = 4.dp).fillMaxWidth().height(22.dp))
                } else Box(contentAlignment = Alignment.CenterStart) {
                    // At accessibility sizes (the iPhone's start at 28 of 17) the agent's name gives way to "Message", as the iPhone's does.
                    val hint = if (TrekType.scale >= 1.5f) "Message" else placeholder
                    // In the muted text colour, as the iPhone's field draws its hint.
                    if (text.isEmpty()) Text(hint, color = c.muted, style = TrekType.body, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    BasicTextField(
                        shown, { field = it; if (it.text != text) onText(it.text) },
                        // Named by the placeholder while empty; once typed, TalkBack reads the words.
                        Modifier.fillMaxWidth().focusRequester(focus).onFocusChanged { focused = it.isFocused }
                            .alpha(if (uploading) 0.6f else 1f)
                            .testTag("composer").semantics { if (text.isEmpty()) contentDescription = hint },
                        // Going out as it is once its files are up.
                        enabled = !uploading,
                        textStyle = TrekType.body.copy(color = c.text),
                        cursorBrush = SolidColor(c.text),
                        maxLines = 6,
                    )
                }
            }
            if (voice.listening) {
                RoundButton(
                    "Discard dictation", "discard-dictation", c.text.copy(alpha = 0.12f), Modifier.padding(start = 13.dp, top = 5.dp, bottom = 5.dp, end = 5.dp),
                    onClick = {
                        voice.drop()
                        if (wasFocused) refocus = true
                    },
                ) { Icon(painterResource(R.drawable.ic_xmark), null, tint = c.text, modifier = Modifier.size(sym(13f))) }
                RoundButton(
                    "Keep dictation", "keep-dictation", c.text, Modifier.padding(start = 13.dp, top = 5.dp, bottom = 5.dp, end = 5.dp),
                    onClick = { Haptics.tick(view); keepDictation() },
                ) { Icon(painterResource(R.drawable.ic_checkmark), null, tint = c.window, modifier = Modifier.size(sym(15f))) }
            } else {
                // The send button's shape and padding, so the two read as one pair: a soft round
                // button beside the filled one.
                RoundButton(
                    "Speak your message", "dictate", c.text.copy(alpha = 0.08f), Modifier.padding(start = 8.dp, top = 5.dp, bottom = 5.dp),
                    enabled = !uploading, onClick = { listen() },
                ) { Icon(painterResource(R.drawable.ic_mic), null, tint = c.text.copy(alpha = 0.8f), modifier = Modifier.size(sym(15f))) }
                // Send is the screen's one main button: ember. Stop is ink. Nothing to send: a muted circle.
                val stops = button == ComposerRules.Button.STOP
                val fill = if (notice != null) c.muted.copy(alpha = 0.35f) else when (button) {
                    ComposerRules.Button.SEND -> c.ember
                    ComposerRules.Button.STOP -> c.text
                    ComposerRules.Button.OFF -> c.muted.copy(alpha = 0.35f)
                }
                RoundButton(
                    if (uploading) "Sending its files" else if (stops) "Stop" else "Send", if (stops) "stop" else "send", fill,
                    Modifier.padding(start = 7.dp, top = 5.dp, bottom = 5.dp, end = 5.dp),
                    enabled = !busy && !uploading && notice == null && button != ComposerRules.Button.OFF,
                    onClick = {
                        if (stops) {
                            Haptics.tick(view)
                            onStop()
                        } else {
                            Haptics.confirm(view)
                            onSend()
                        }
                    },
                ) {
                    if (uploading) CircularProgressIndicator(Modifier.size(18.dp), color = c.onEmber, strokeWidth = 2.dp)
                    else Icon(
                        painterResource(if (stops) R.drawable.ic_stop_fill else R.drawable.ic_arrow_up), null,
                        tint = if (stops) c.window else c.onEmber, modifier = Modifier.size(sym(if (stops) 13f else 16f)),
                    )
                }
            }
        }
    }
    }
}

/** A 34dp round button in the composer: the mic, Send, Discard and Keep. */
@Composable
private fun RoundButton(
    label: String, tag: String, fill: Color, modifier: Modifier, enabled: Boolean = true, onClick: () -> Unit, icon: @Composable () -> Unit,
) {
    val source = remember { MutableInteractionSource() }
    Box(
        // 34dp as drawn, 48dp to touch.
        modifier.reach(34.dp)
            .clickable(source, indication = null, role = Role.Button, enabled = enabled, onClick = onClick)
            .semantics { contentDescription = label }
            .testTag(tag)
            .wrapContentSize().size(34.dp).pressable(source, small = true).clip(CircleShape).background(fill),
        contentAlignment = Alignment.Center,
    ) { icon() }
}

/** Typed words plain, the words still being heard italic and muted, one space between. */
private fun listeningText(typed: String, heard: String, muted: Color): AnnotatedString = buildAnnotatedString {
    append(typed)
    val gap = if (typed.isEmpty() || heard.isEmpty() || typed.last().isWhitespace()) "" else " "
    withStyle(SpanStyle(color = muted, fontStyle = FontStyle.Italic)) { append(gap + heard) }
}

/**
 * The dictation waveform: `levels` drawn newest at the right as centred bars. Silence still draws a
 * dot, so the strip reads as a continuous row rather than a gap. The left edge fades out where old
 * bars scroll off.
 */
@Composable
private fun DictationWave(levels: List<Float>, modifier: Modifier) {
    val c = Trek.colors
    Canvas(modifier.graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }) {
        val bar = 2.5.dp.toPx()
        val step = bar + 2.dp.toPx()
        val shown = levels.takeLast((size.width / step).toInt())
        shown.forEachIndexed { i, level ->
            val h = maxOf(bar, level * size.height)
            val x = size.width - (shown.size - i) * step
            val dot = h <= bar
            drawRoundRect(
                if (dot) c.muted.copy(alpha = 0.5f) else c.text.copy(alpha = 0.55f),
                topLeft = Offset(x, (size.height - h) / 2), size = Size(bar, h), cornerRadius = CornerRadius(bar / 2),
            )
        }
        drawRect(
            Brush.horizontalGradient(0f to Color.Transparent, 0.15f to Color.Black), blendMode = BlendMode.DstIn,
        )
    }
}

/** Where a follow-up goes while a turn runs, and a menu to change it. */
@Composable
private fun ModeChip(mode: String, onMode: (String) -> Unit) {
    val c = Trek.colors
    var open by remember { mutableStateOf(false) }
    Box {
        Row(
            Modifier.clip(RoundedCornerShape(6.dp)).clickable(role = Role.DropdownList) { open = true }.padding(vertical = 2.dp)
                .semantics { contentDescription = "Follow-up mode: ${ComposerRules.modeLabel(mode)}" }.testTag("follow-up-mode"),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Icon(painterResource(modeIcon(mode)), null, tint = c.muted, modifier = Modifier.size(sym(11f, modeFactor(mode))))
            Text(ComposerRules.modeLabel(mode), color = c.muted, style = TrekType.inter(12f, FontWeight.SemiBold))
            Icon(painterResource(R.drawable.ic_chevron_down), null, tint = c.muted, modifier = Modifier.size(sym(8f)))
        }
        DropdownMenu(open, { open = false }, shape = RoundedCornerShape(16.dp), containerColor = c.raised) {
            for (m in listOf("steer", "queue")) {
                DropdownMenuItem(
                    text = {
                        Column {
                            Text(if (m == "steer") "Steer" else "Queue", style = TrekType.body, color = c.text)
                            Text(ComposerRules.modeHelp(m), style = TrekType.footnote, color = c.muted)
                        }
                    },
                    leadingIcon = { Icon(painterResource(modeIcon(m)), null, tint = c.text, modifier = Modifier.requiredSize(sym(15f, modeFactor(m)))) },
                    trailingIcon = if (m == mode) {
                        { Icon(painterResource(R.drawable.ic_checkmark), null, tint = c.text, modifier = Modifier.size(sym(15f))) }
                    } else null,
                    onClick = { onMode(m); open = false },
                    modifier = Modifier.testTag("mode-$m"),
                )
            }
        }
    }
}

private fun modeIcon(mode: String) = if (mode == "queue") R.drawable.ic_text_line_last_and_arrowtriangle_forward else R.drawable.ic_arrow_turn_down_right

private fun modeFactor(mode: String) = if (mode == "queue") 1.45f else 1.2f
