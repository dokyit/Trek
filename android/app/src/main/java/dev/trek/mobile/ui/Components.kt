package dev.trek.mobile.ui

import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.foundation.layout.fillMaxSize
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.distinctUntilChanged
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.IconStore
import dev.trek.mobile.model.AgentIcons
import dev.trek.mobile.phone.CustomServers
import dev.trek.mobile.proto.IconReply
import dev.trek.mobile.proto.IntegrationIcon
import dev.trek.mobile.proto.ProjectRef
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import android.view.MotionEvent
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.core.withInfiniteAnimationFrameMillis
import androidx.compose.runtime.mutableFloatStateOf
import kotlin.math.PI
import kotlin.math.cos
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.material3.HorizontalDivider
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.platform.testTag
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Icon
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.composed
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import dev.trek.mobile.R
import dev.trek.mobile.phone.AccountKey
import dev.trek.mobile.ui.theme.LocalCalm
import dev.trek.mobile.ui.theme.TrekType
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.input.pointer.pointerInteropFilter
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.trek.mobile.ui.theme.Trek

/** Presses as Trek's do: a little smaller and dimmer while held. */
fun Modifier.pressable(source: MutableInteractionSource, small: Boolean = false): Modifier = composed {
    val pressed by source.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) (if (small) 0.88f else 0.97f) else 1f, spring(dampingRatio = 0.85f, stiffness = 1400f), label = "press")
    this.graphicsLayer {
        scaleX = scale
        scaleY = scale
        alpha = if (pressed) (if (small) 0.85f else 0.8f) else 1f
    }
}

/** The ground glass floats over where it isn't the window's: a page of grouped settings. */
val LocalGlassGround = compositionLocalOf<Color?> { null }

/** Trek's glass: a light surface with a faint rim and a soft shadow, for what floats over content. `over`: what it floats over, when that isn't the page's ground. */
fun Modifier.glass(shape: Shape = CircleShape, onCard: Boolean = false, solid: Boolean = false, over: Color? = null): Modifier = composed {
    val c = Trek.colors
    if (onCard) {
        // A button on a card, as iOS's glass draws it there: lit from above (lighter at the top,
        // a bright rim catching the light), the card's colour showing through, a soft shadow.
        this.shadow(5.dp, shape, ambientColor = Color.Black.copy(alpha = 0.10f), spotColor = Color.Black.copy(alpha = if (c.dark) 0.30f else 0.14f))
            .clip(shape)
            .background(Brush.verticalGradient(listOf(c.glassOnCard.lit(if (c.dark) 0.05f else 0.25f), c.glassOnCard)))
            // On a light card the rim is drawn all round: a white edge would be lost on it.
            .border(if (c.dark) 0.75.dp else 0.5.dp, Brush.verticalGradient(listOf(if (c.dark) Color.White.copy(alpha = 0.22f) else c.glassRim, c.glassRim)), shape)
    } else {
        this.shadow(if (c.dark) 10.dp else 8.dp, shape, ambientColor = Color.Black.copy(alpha = 0.25f), spotColor = Color.Black.copy(alpha = if (c.dark) 0.35f else 0.12f))
            .clip(shape).background(c.glass(over ?: LocalGlassGround.current ?: c.window).let { if (solid) it.copy(alpha = 1f) else it }).border(0.5.dp, c.glassRim, shape)
    }
}

/** Soft contact shadow for floating controls. Keep the centre clear for translucent fills. */
internal fun Modifier.controlShadow(corner: Dp? = null): Modifier = drawWithCache {
    val radius = corner?.toPx() ?: size.minDimension / 2
    val bounds = android.graphics.RectF(0f, 0f, size.width, size.height)
    val outline = android.graphics.Path().apply { addRoundRect(bounds, radius, radius, android.graphics.Path.Direction.CW) }
    val paint = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG).apply {
        setShadowLayer(12.dp.toPx(), 0f, 3.dp.toPx(), if (corner == null) 0x10000000 else 0x20000000)
    }
    onDrawBehind {
        val canvas = drawContext.canvas.nativeCanvas
        val save = canvas.save()
        canvas.clipOutPath(outline)
        canvas.drawRoundRect(bounds, radius, radius, paint)
        canvas.restoreToCount(save)
    }
}

/** Floating navigation controls sit above the page even when the platform omits elevation shadows. */
internal fun Modifier.toolbarGlass(): Modifier = composed {
    val c = Trek.colors
    controlShadow().clip(CircleShape).background(c.glass(LocalGlassGround.current ?: c.window))
        .border(.5.dp, c.glassRim, CircleShape)
}

/** This colour with some white in it: glass's light from above. */
internal fun Color.lit(amount: Float): Color = Color(
    red + (1f - red) * amount, green + (1f - green) * amount, blue + (1f - blue) * amount, alpha + (1f - alpha) * amount,
)

/**
 * The large button of a page or a card, 50dp tall, as the iPhone's: filled with [fill], or a thin
 * line with no fill until it's pressed. Its corner is the theme's own and stops short of a pill.
 */
@Composable
private fun LargeButton(
    text: String, onClick: () -> Unit, modifier: Modifier, enabled: Boolean,
    fill: Color?, ink: Color, weight: FontWeight, icon: Int? = null, shorter: List<String> = emptyList(),
) {
    val c = Trek.colors
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val shape = controlShape(50.dp)
    // What can't be pressed now is grey where it would be filled, and fainter where it's a line.
    val base = if (fill == null) modifier.alpha(if (enabled) 1f else 0.5f).clip(shape).controlLine(shape, pressed)
    else modifier.alpha(if (pressed) 0.75f else 1f).clip(shape).background(if (enabled) fill else c.text.copy(alpha = 0.08f))
    Row(
        base.heightIn(min = 50.dp).pressable(source)
            .clickable(source, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 20.dp),
        horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically,
    ) {
        val color = if (enabled || fill == null) ink else c.muted
        icon?.let {
            Symbol(it, 17f, color)
            Spacer(Modifier.width(8.dp))
        }
        // Where the whole label doesn't fit, the first shorter one that does (never cut off with an
        // ellipsis, nor broken in a word), checked at each width as iOS's ViewThatFits does.
        val style = TrekType.inter(17f, weight)
        if (shorter.isEmpty()) Text(text, style = style, color = color, maxLines = 1)
        else {
            val measurer = rememberTextMeasurer()
            BoxWithConstraints(contentAlignment = Alignment.Center) {
                val fits = (listOf(text) + shorter).firstOrNull { measurer.measure(it, style, softWrap = false).size.width <= constraints.maxWidth } ?: shorter.last()
                Text(
                    fits, Modifier.semantics { if (fits != text) contentDescription = text }, style = style, color = color, softWrap = false,
                    maxLines = fits.count { it == '\n' } + 1, textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                )
            }
        }
    }
}

/** Ember: the action on what needs you, and Send. Dark text on it in both modes. */
@Composable
fun EmberButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, icon: Int? = null, short: String? = null) =
    LargeButton(text, onClick, modifier, enabled, Trek.colors.ember, Trek.colors.onEmber, FontWeight.SemiBold, icon, listOfNotNull(short))

/** The screen's main button when nothing needs the user: the ink, filled. */
@Composable
fun InkButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, icon: Int? = null, shorter: List<String> = emptyList()) =
    LargeButton(text, onClick, modifier, enabled, Trek.colors.text, Trek.colors.window, FontWeight.SemiBold, icon, shorter)

/** A button in the ink with a line round it: never competes with what needs the user. */
@Composable
fun QuietButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, color: Color? = null, icon: Int? = null, enabled: Boolean = true, shorter: List<String> = emptyList(), weight: FontWeight = FontWeight.Normal) =
    LargeButton(text, onClick, modifier, enabled, null, color ?: Trek.colors.text, weight, icon, shorter)

/** A control's corner [height] high: the theme's, and never a pill's. */
@Composable
internal fun controlShape(height: Dp): Shape = RoundedCornerShape(minOf(Trek.corner(10f), height * 0.4f))

/** A button's thin line, and its fill under the finger. */
@Composable
internal fun Modifier.controlLine(shape: Shape, pressed: Boolean): Modifier {
    val c = Trek.colors
    return background(c.text.copy(alpha = if (pressed) (if (c.dark) 0.08f else 0.06f) else 0f)).border(1.dp, c.text.copy(alpha = 0.18f), shape)
}

/**
 * A button in the content, as the iPhone's: a thin line, no fill until it's pressed, and the
 * theme's own corner, which stops short of a pill. [height] is the least it's drawn at.
 */
@Composable
fun CalmButton(
    onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, height: Dp = 48.dp, onClickLabel: String? = null,
    content: @Composable RowScope.() -> Unit,
) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val shape = controlShape(height)
    Row(
        modifier.heightIn(min = height).alpha(if (enabled) 1f else 0.5f).pressable(source).clip(shape).controlLine(shape, pressed)
            .clickable(source, indication = null, enabled = enabled, onClickLabel = onClickLabel, role = Role.Button, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 5.dp),
        horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally), verticalAlignment = Alignment.CenterVertically,
        content = content,
    )
}

/**
 * An iPhone symbol's size here: its points times its drawing's factor, from the icon table (1.2
 * for most; the wide drawings fill their square side to side, so theirs is larger).
 */
fun sym(points: Float, factor: Float = 1.2f): Dp = (points * factor).dp

/** A bar button's symbol: 17 points at iOS's large image scale, as its toolbars draw them. */
const val BarSymbol = 17f * 1.27f

/** A round glass button for a bar: back, a menu, an action. 44dp, the icon in the ink. */
@Composable
fun GlassCircle(
    icon: Int, label: String, onClick: () -> Unit, modifier: Modifier = Modifier, tint: Color? = null, factor: Float = 1.2f,
    enabled: Boolean = true,
) = GlassCircle(label, onClick, modifier, enabled) {
    Icon(painterResource(icon), null, tint = tint ?: Trek.colors.text, modifier = Modifier.requiredSize(sym(BarSymbol, factor)))
}

/** The same, around a mark of its own; [onGlass]: one of several on a piece of glass they share. */
@Composable
fun GlassCircle(label: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, onGlass: Boolean = false, mark: @Composable () -> Unit) {
    val source = remember { MutableInteractionSource() }
    Box(
        modifier.size(44.dp).pressable(source, small = true).then(if (onGlass) Modifier else Modifier.toolbarGlass()).alpha(if (enabled) 1f else 0.45f)
            .clickable(source, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) { mark() }
}

/** A grouped card, as Settings draws its sections. */
@Composable
fun Card(modifier: Modifier = Modifier, padding: PaddingValues = PaddingValues(16.dp), content: @Composable ColumnScope.() -> Unit) {
    val c = Trek.colors
    Column(
        modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(22.dp))
            .background(if (c.dark) c.surface else c.raised)
            .padding(padding),
        verticalArrangement = Arrangement.spacedBy(8.dp),
        content = content,
    )
}

/** A section's name over a list or a card: muted, as Trek on iPhone sets it. */
@Composable
fun SectionLabel(text: String, modifier: Modifier = Modifier, color: Color? = null) {
    Text(
        text,
        modifier = modifier.padding(start = 4.dp, top = 18.dp, bottom = 6.dp),
        style = TrekType.inter(15f, FontWeight.SemiBold),
        color = color ?: Trek.colors.muted,
    )
}

/** The app whose computers the badges ask for their projects' icons; none in a picture of one part. */
val LocalIcons = staticCompositionLocalOf<AppModel?> { null }

/** The computer whose threads and projects are being drawn: the one to ask for their icons. */
val LocalIconHost = staticCompositionLocalOf<String?> { null }

/**
 * A project's badge (the iPhone's `ProjectBadge`): the icon chosen for it on the computer, a shape
 * in the letters' colour or a picture that fills it, else its two letters; on the project's colour.
 */
@Composable
fun ProjectBadge(project: ProjectRef, size: Dp = 18.dp, label: String? = null, hostId: String? = LocalIconHost.current) {
    val hash = project.icon
    Box(
        // Read as the project's name, not its letters.
        Modifier.then(if (label != null) Modifier.clearAndSetSemantics { contentDescription = label } else Modifier)
            .then(if (hash != null) Modifier.size(size) else Modifier.height(size).widthIn(min = size * 1.25f)).clip(RoundedCornerShape(size * 0.25f))
            .background(Trek.colors.project(project.hue)),
        contentAlignment = Alignment.Center,
    ) {
        if (hash != null) {
            // Only the colour until it has come: the letters would be swapped for it a moment later.
            val icon = projectIcon(hash, project.id, hostId) ?: return@Box
            Image(
                icon.image.asImageBitmap(), null, Modifier.fillMaxSize().padding(if (icon.template) size * 0.2f else 0.dp),
                contentScale = if (icon.template) ContentScale.Fit else ContentScale.Crop,
                colorFilter = if (icon.template) ColorFilter.tint(Trek.colors.projectLetters) else null, filterQuality = FilterQuality.High,
            )
        } else Text(
            project.monogram.ifEmpty { project.name }.take(2).uppercase(), Modifier.padding(horizontal = size * 0.19f),
            color = Trek.colors.projectLetters,
            style = TrekType.inter(size.value * 0.59f, FontWeight.Bold).let { it.copy(lineHeight = it.fontSize * 1.19f) },
            maxLines = 1,
        )
    }
}

@Composable
private fun projectIcon(hash: String, project: String, hostId: String?): IconStore.Icon? {
    val model = LocalIcons.current ?: return null
    var loaded by remember(hash) { mutableStateOf(model.icons.cached(hash)) }
    // Asked again once the computer answers: a list shown from the last time comes before it does.
    val up by remember(model, hostId) { model.ui.map { s -> s.hosts.any { it.hostId == hostId && it.connected } }.distinctUntilChanged() }.collectAsStateWithLifecycle(false)
    LaunchedEffect(hash, up) {
        // Away, only what's here: an ask bound to fail would be shared with one that isn't.
        if (loaded == null) loaded = if (hostId == null || !up) model.icons.kept(hash) else model.icons.icon(hash) {
            model.ask(hostId, IntegrationIcon(project = project)).read<IconReply>()
        }
    }
    return loaded
}

/** Trek's mark, as drawn on this screen's ground (light or dark, as Trek is set, not only the phone). */
@Composable
fun trekMark(): Int = if (Trek.colors.dark) R.drawable.trek_mark_dark else R.drawable.trek_mark

/** Agents added on a computer that have an icon of their own, by key: its hash ([AgentIcons]). */
val LocalAgentIcons = compositionLocalOf<Map<String, String>> { emptyMap() }

/**
 * An agent's own logo, in a rounded square (the iPhone's `AgentGlyph`). A server of the user's
 * own that Trek has no logo for shows a server; an agent added on a computer, the icon it has
 * there; any other, the person mark (a model reached by key, the box). Dark, the logo's dark
 * version (a black mark drawn white), as Trek is set rather than as the phone is.
 */
@Composable
fun AgentLogo(key: String, size: Dp = 18.dp, modifier: Modifier = Modifier, label: String? = null) {
    val res = AgentLogos.of(key, Trek.colors.dark)
    val hash = LocalAgentIcons.current[key]
    when {
        res != null -> Image(
            painterResource(res), label,
            modifier.size(size).clip(RoundedCornerShape(size * 0.22f)),
        )
        key.startsWith("direct:" + CustomServers.PREFIX) -> Icon(
            painterResource(TrekSymbol.server), label, modifier.size(size).padding(size * 0.05f), tint = Trek.colors.text,
        )
        hash != null -> AddedAgentIcon(key, hash, size, modifier, label)
        else -> Icon(
            painterResource(if (key.startsWith("direct:")) TrekSymbol.models else TrekSymbol.agents), label,
            modifier.size(size), tint = Trek.colors.muted,
        )
    }
}

/** An agent added on a computer: the icon it has there, a shape in the ink or a picture that fills it. Nothing until it has come. */
@Composable
private fun AddedAgentIcon(key: String, hash: String, size: Dp, modifier: Modifier, label: String?) {
    val icon = agentIcon(key, hash)
    Box(modifier.size(size).then(if (label != null) Modifier.clearAndSetSemantics { contentDescription = label } else Modifier)) {
        if (icon != null) Image(
            icon.image.asImageBitmap(), null, Modifier.fillMaxSize().padding(if (icon.template) size * 0.06f else 0.dp),
            contentScale = if (icon.template) ContentScale.Fit else ContentScale.Crop,
            colorFilter = if (icon.template) ColorFilter.tint(Trek.colors.text) else null, filterQuality = FilterQuality.High,
        )
    }
}

@Composable
private fun agentIcon(key: String, hash: String): IconStore.Icon? {
    val model = LocalIcons.current ?: return null
    var loaded by remember(hash) { mutableStateOf(model.icons.cached(hash)) }
    // Asked of a computer that has the agent, once it answers.
    val host by remember(model, key, hash) {
        model.ui.map { s -> AgentIcons.host(s, key, hash)?.takeIf { id -> s.hosts.any { it.hostId == id && it.connected } } }.distinctUntilChanged()
    }.collectAsStateWithLifecycle(null)
    LaunchedEffect(hash, host) {
        // None to ask: only what's here.
        if (loaded == null) loaded = host?.let { id -> model.icons.icon(hash) { model.ask(id, IntegrationIcon(agent = key)).read<IconReply>() } }
            ?: model.icons.kept(hash)
    }
    return loaded
}

/** Which bundled logo an agent key draws (Trek on iPhone's `AgentLogo`). */
object AgentLogos {
    private val aliases = mapOf(
        "phone:chatgpt" to "openai", "kimi-code" to "kimi", "opencode-go" to "opencode", "ollama-cloud" to "ollama",
        "antigravity" to "gemini", "gemini-cli" to "gemini", "copilot" to "github-copilot",
        "qwen" to "qwen-code", "factory" to "droid", "cursor" to "grok",
    )
    private val known = mapOf(
        "amp" to R.drawable.logo_amp, "anthropic" to R.drawable.logo_anthropic, "claude-code" to R.drawable.logo_claude_code,
        "codex" to R.drawable.logo_codex, "cursor" to R.drawable.logo_cursor, "deepseek" to R.drawable.logo_deepseek,
        "devin" to R.drawable.logo_devin, "droid" to R.drawable.logo_droid, "figma" to R.drawable.logo_figma,
        "gemini" to R.drawable.logo_gemini, "github-copilot" to R.drawable.logo_github_copilot, "google" to R.drawable.logo_google,
        "goose" to R.drawable.logo_goose, "grok" to R.drawable.logo_grok, "groq" to R.drawable.logo_groq,
        "huggingface" to R.drawable.logo_huggingface, "kimi" to R.drawable.logo_kimi, "lmstudio" to R.drawable.logo_lmstudio,
        "mistral" to R.drawable.logo_mistral, "ollama" to R.drawable.logo_ollama, "openai" to R.drawable.logo_openai,
        "opencode" to R.drawable.logo_opencode, "openrouter" to R.drawable.logo_openrouter, "pi" to R.drawable.logo_pi,
        "qwen-code" to R.drawable.logo_qwen_code, "xai" to R.drawable.logo_xai,
        "kilo" to R.drawable.logo_kilo,
        "minimax" to R.drawable.logo_minimax,
        "nanogpt" to R.drawable.logo_nanogpt,
    )

    fun name(agent: String): String {
        val key = AccountKey.base(agent)
        val id = key.removePrefix("acp:").removePrefix("direct:")
        return aliases[key] ?: aliases[id] ?: id
    }

    private val dark = mapOf(
        "amp" to R.drawable.logo_amp_dark, "anthropic" to R.drawable.logo_anthropic_dark, "claude-code" to R.drawable.logo_claude_code_dark,
        "codex" to R.drawable.logo_codex_dark, "cursor" to R.drawable.logo_cursor_dark, "deepseek" to R.drawable.logo_deepseek_dark,
        "devin" to R.drawable.logo_devin_dark, "droid" to R.drawable.logo_droid_dark, "figma" to R.drawable.logo_figma_dark,
        "gemini" to R.drawable.logo_gemini_dark, "github-copilot" to R.drawable.logo_github_copilot_dark, "google" to R.drawable.logo_google_dark,
        "goose" to R.drawable.logo_goose_dark, "grok" to R.drawable.logo_grok_dark, "groq" to R.drawable.logo_groq_dark,
        "kimi" to R.drawable.logo_kimi_dark, "lmstudio" to R.drawable.logo_lmstudio_dark,
        "mistral" to R.drawable.logo_mistral_dark, "ollama" to R.drawable.logo_ollama_dark, "openai" to R.drawable.logo_openai_dark,
        "opencode" to R.drawable.logo_opencode_dark, "openrouter" to R.drawable.logo_openrouter_dark, "pi" to R.drawable.logo_pi_dark,
        "qwen-code" to R.drawable.logo_qwen_code_dark, "xai" to R.drawable.logo_xai_dark,
        "kilo" to R.drawable.logo_kilo_dark,
        "minimax" to R.drawable.logo_minimax_dark,
        "nanogpt" to R.drawable.logo_nanogpt_dark,
    )

    private val glyphs = mapOf(
        "amp" to R.drawable.glyph_amp, "anthropic" to R.drawable.glyph_anthropic, "claude-code" to R.drawable.glyph_claude_code,
        "codex" to R.drawable.glyph_codex, "cursor" to R.drawable.glyph_cursor, "deepseek" to R.drawable.glyph_deepseek,
        "devin" to R.drawable.glyph_devin, "figma" to R.drawable.glyph_figma, "gemini" to R.drawable.glyph_gemini,
        "github-copilot" to R.drawable.glyph_github_copilot, "google" to R.drawable.glyph_google, "goose" to R.drawable.glyph_goose,
        "grok" to R.drawable.glyph_grok, "groq" to R.drawable.glyph_groq, "huggingface" to R.drawable.glyph_huggingface,
        "kimi" to R.drawable.glyph_kimi, "lmstudio" to R.drawable.glyph_lmstudio, "mistral" to R.drawable.glyph_mistral,
        "ollama" to R.drawable.glyph_ollama, "openai" to R.drawable.glyph_openai, "opencode" to R.drawable.glyph_opencode,
        "openrouter" to R.drawable.glyph_openrouter, "pi" to R.drawable.glyph_pi, "qwen-code" to R.drawable.glyph_qwen_code,
        "xai" to R.drawable.glyph_xai,
        "kilo" to R.drawable.glyph_kilo,
        "minimax" to R.drawable.glyph_minimax,
        "nanogpt" to R.drawable.glyph_nanogpt,
    )

    /** Its outline in one colour, as a menu's symbols are drawn. */
    fun glyph(key: String): Int? = glyphs[name(key)]

    fun of(key: String, isDark: Boolean = false): Int? = name(key).let { if (isDark) dark[it] ?: known[it] else known[it] }
}

/**
 * A thread's state as Trek marks it, never colour alone: an ember dot for "needs you", a blue dot
 * that breathes while working, a red ring for what broke, an emerald dot for done and unread, a
 * pin or a moon for quiet rows. Named for screen readers.
 */
@Composable
fun StatusDot(kind: StatusKind, modifier: Modifier = Modifier) {
    val c = Trek.colors
    val m = modifier.size(8.dp).semantics { if (kind.label.isNotEmpty()) contentDescription = kind.label }
    when (kind) {
        StatusKind.NeedsYou -> Box(m.clip(CircleShape).background(c.ember))
        StatusKind.Working -> Breathing(c.working, m)
        StatusKind.Failed -> Box(m.border(2.dp, c.failed, CircleShape))
        StatusKind.DoneUnseen -> Box(m.clip(CircleShape).background(c.done))
        StatusKind.Background -> Box(m.clip(CircleShape).background(c.working))
        StatusKind.Paused -> Box(m.clip(CircleShape).background(c.text))
        StatusKind.Pinned -> Icon(painterResource(TrekSymbol.pin), kind.label, modifier.size(sym(10f)), tint = c.muted.copy(alpha = 0.8f))
        StatusKind.Snoozed -> Icon(painterResource(TrekSymbol.snooze), kind.label, modifier.size(sym(11f)), tint = c.muted)
        StatusKind.Idle -> Box(m)
    }
}

/**
 * A breath placed by the clock, as on the iPhone: read from the one clock, every beacon on screen
 * breathes together, and a dot drawn again mid-breath carries on rather than starting over.
 */
object Breath {
    /** One breath, in and out: 0.8 s each way. */
    const val PERIOD_MS = 1600L

    /** Where a breath is read from. Pictures hold it halfway, lit. */
    @Volatile var now: () -> Long = System::currentTimeMillis

    /** How far into its breath anything is at [at]: 0 dim as it begins, 1 lit halfway, eased in and out. */
    fun level(at: Long): Float {
        val t = Math.floorMod(at, PERIOD_MS).toDouble() / PERIOD_MS
        return ((1 - cos(2 * PI * t)) / 2).toFloat()
    }
}

/** A dot that breathes, every one in step: work going on. Still when animations are off. */
@Composable
fun Breathing(color: Color, modifier: Modifier = Modifier) {
    if (reduceMotion()) {
        Box(modifier.clip(CircleShape).background(color))
        return
    }
    val level = remember { mutableFloatStateOf(Breath.level(Breath.now())) }
    LaunchedEffect(Unit) {
        while (true) withInfiniteAnimationFrameMillis { level.floatValue = Breath.level(Breath.now()) }
    }
    Box(modifier, contentAlignment = Alignment.Center) {
        // The iPhone's glow: a disc 2.2 times the dot, 35 % of its colour, blurred by 3.
        Box(
            Modifier.matchParentSize().drawBehind {
                val reach = size.minDimension * 1.1f + 5.dp.toPx()
                val lit = 0.1f + 0.8f * level.floatValue
                fun ink(a: Float) = color.copy(alpha = a * lit)
                drawCircle(
                    Brush.radialGradient(0f to ink(0.35f), 0.38f to ink(0.32f), 0.62f to ink(0.17f), 0.84f to ink(0.04f), 1f to ink(0f), radius = reach),
                    radius = reach,
                )
            },
        )
        // It breathes in size, staying solid.
        Box(Modifier.matchParentSize().graphicsLayer { val k = 0.8f + 0.2f * level.floatValue; scaleX = k; scaleY = k }.clip(CircleShape).background(color))
    }
}

/** Fewer animations: turned off in the phone's accessibility settings, in Trek's, or by a theme that holds still. */
@Composable
fun reduceMotion(): Boolean {
    val context = LocalContext.current
    return LocalCalm.current || systemReduceMotion(context)
}

/** The phone's own setting. */
@Composable
fun systemReduceMotion(context: android.content.Context = LocalContext.current): Boolean {
    return remember(context) {
        android.provider.Settings.Global.getFloat(context.contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
    }
}

enum class StatusKind(val label: String) {
    NeedsYou("Needs you"), Working("Working"), Failed("Failed"), DoneUnseen("Done, unread"), Background("Running in the background"),
    Paused("Paused"), Pinned("Pinned"), Snoozed("Snoozed"), Idle("")
}

/** A computer that isn't connected, said plainly: the ink and its words, no alarm colour. */
@Composable
fun Banner(text: String, modifier: Modifier = Modifier) {
    Row(
        modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(Trek.colors.surface).padding(horizontal = 14.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(painterResource(R.drawable.ic_wifi_exclamationmark), null, tint = Trek.colors.text, modifier = Modifier.size(sym(15f)))
        Text(text, style = TrekType.subheadline, color = Trek.colors.text)
    }
}

/**
 * Whether the touch that's about to click came through another app's window drawn over Trek
 * (tapjacking). Pair and Allow ignore such a touch; Android 12 and later also hide those windows.
 */
class TouchGuard {
    var obscured = false
        internal set
}

@Composable
fun rememberTouchGuard(): TouchGuard = remember { TouchGuard() }

/** Watches the touches that reach this element for [TouchGuard]; it never consumes one. */
@OptIn(ExperimentalComposeUiApi::class)
fun Modifier.watchObscured(guard: TouchGuard): Modifier = pointerInteropFilter { e ->
    if (e.actionMasked == MotionEvent.ACTION_DOWN) {
        guard.obscured = e.flags and (MotionEvent.FLAG_WINDOW_IS_OBSCURED or MotionEvent.FLAG_WINDOW_IS_PARTIALLY_OBSCURED) != 0
    }
    false
}

/**
 * Trek's text field: no Material outline, the words on a soft ground with the placeholder in the
 * muted ink (the question card's "Or type an answer", the pairing form). A secret one hides what's
 * typed and asks for a password keyboard with no suggestions.
 */
@Composable
fun TrekField(
    value: String,
    onValue: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    style: TextStyle = TrekType.inter(15f),
    secret: Boolean = false,
    keyboard: KeyboardOptions = KeyboardOptions.Default,
    maxLines: Int = 1,
    leading: Int? = null,
    ground: Color? = null,
    padding: PaddingValues = PaddingValues(horizontal = 10.dp, vertical = 8.dp),
) {
    val c = Trek.colors
    BasicTextField(
        // Named by the placeholder while empty; once typed, TalkBack reads the words (a name
        // would be read in their place).
        value, onValue, modifier.fillMaxWidth().semantics { if (value.isEmpty()) contentDescription = placeholder },
        textStyle = style.copy(color = c.text),
        cursorBrush = SolidColor(c.text),
        singleLine = maxLines == 1, maxLines = maxLines,
        visualTransformation = if (secret) PasswordVisualTransformation() else VisualTransformation.None,
        keyboardOptions = if (secret) keyboard.copy(keyboardType = KeyboardType.Password, autoCorrectEnabled = false) else keyboard,
        decorationBox = { inner ->
            Row(
                Modifier.clip(RoundedCornerShape(8.dp)).background(ground ?: c.window.copy(alpha = 0.7f)).padding(padding),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                leading?.let { Icon(painterResource(it), null, tint = c.muted, modifier = Modifier.size(sym(13f))) }
                Box(Modifier.weight(1f)) {
                    // iOS's placeholder grey: the ink, faint.
                    if (value.isEmpty()) Text(placeholder, style = style, color = c.text.copy(alpha = if (c.dark) 0.30f else 0.28f), maxLines = 1)
                    inner()
                }
            }
        },
    )
}

/**
 * A titled group of rows on one card, as an iPhone inset-grouped section: the title muted above,
 * the rows on a raised card, and an optional footnote under it.
 */
@Composable
fun GroupSection(title: String?, footer: String? = null, content: @Composable ColumnScope.() -> Unit) {
    val c = Trek.colors
    Column(Modifier.padding(horizontal = 16.dp)) {
        if (title != null) Text(
            title, style = TrekType.inter(15f, FontWeight.SemiBold), color = c.muted,
            modifier = Modifier.padding(start = 16.dp, top = 22.dp, bottom = 7.dp).semantics { heading() },
        ) else Spacer(Modifier.height(16.dp))
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(c.raised), content = content)
        footer?.let {
            Text(it, style = TrekType.footnote, color = c.muted, modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 7.dp))
        }
    }
}

/** A hairline between rows of a [GroupSection], starting at the text. */
@Composable
fun Hairline(start: Dp = 58.dp) {
    HorizontalDivider(Modifier.padding(start = start), thickness = 0.5.dp, color = Trek.colors.border)
}

/**
 * A row of a [GroupSection]: its symbol on a soft tile, a title, a line under it, and a chevron
 * when it goes somewhere (the iPhone's `SettingsLabel` in a `NavigationLink`).
 */
@Composable
fun IconRow(
    icon: Int, title: String, subtitle: String? = null, tint: Color? = null,
    onClick: (() -> Unit)? = null, tag: String? = null, trailing: (@Composable () -> Unit)? = null,
) {
    val c = Trek.colors
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp)
            .then(if (onClick != null) Modifier.clickable(role = Role.Button, onClick = onClick) else Modifier)
            .padding(horizontal = 16.dp, vertical = 10.dp)
            .then(if (tag != null) Modifier.testTag(tag) else Modifier),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(Modifier.size(30.dp).clip(RoundedCornerShape(8.dp)).background((tint ?: c.text).copy(alpha = 0.07f)), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), null, tint = tint ?: c.text, modifier = Modifier.size(16.dp))
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = TrekType.body, color = tint ?: c.text)
            subtitle?.let { Text(it, style = TrekType.footnote, color = c.muted) }
        }
        trailing?.invoke()
        if (onClick != null) Icon(painterResource(R.drawable.ic_chevron_right), null, tint = c.muted.copy(alpha = 0.6f), modifier = Modifier.size(sym(13f)))
    }
}

/** "+12 / −3" in the mono face, green and red, a zero muted (the iPhone's `DiffStat`). */
@Composable
fun DiffStat(added: Int, removed: Int, size: Float = 12f, modifier: Modifier = Modifier) {
    val c = Trek.colors
    Text(
        buildAnnotatedString {
            withStyle(SpanStyle(color = if (added == 0) c.muted.copy(alpha = 0.6f) else c.additions)) { append("+$added") }
            withStyle(SpanStyle(color = c.muted.copy(alpha = 0.6f))) { append(" / ") }
            withStyle(SpanStyle(color = if (removed == 0) c.muted.copy(alpha = 0.6f) else c.deletions)) { append("−$removed") }
        },
        style = TrekType.mono(size), modifier = modifier.semantics { contentDescription = "$added added, $removed removed" },
    )
}

/**
 * iOS's activity spinner: eight spokes, the newest darkest, stepping round. Under reduced motion
 * it holds still, its spokes still reading as "under way".
 */
@Composable
fun Spinner(color: Color, modifier: Modifier = Modifier.size(14.dp)) {
    val still = reduceMotion()
    val t = rememberInfiniteTransition(label = "spinner")
    val turn = t.animateFloat(0f, 8f, infiniteRepeatable(tween(800, easing = androidx.compose.animation.core.LinearEasing)), label = "step")
    androidx.compose.foundation.Canvas(modifier.semantics { contentDescription = "Running" }) {
        // Read here, in the drawing: the spinner redraws each frame without recomposing.
        val step = if (still) 0 else turn.value.toInt()
        val r = size.minDimension / 2
        val w = r * 0.24f
        for (i in 0 until 8) {
            // The spoke at `step` is the darkest; those behind it fade.
            val age = (step - i + 8) % 8
            val angle = Math.toRadians(i * 45.0 - 90.0)
            val dx = kotlin.math.cos(angle).toFloat()
            val dy = kotlin.math.sin(angle).toFloat()
            drawLine(
                color.copy(alpha = color.alpha * (1f - age * 0.11f)),
                center + androidx.compose.ui.geometry.Offset(dx * r * 0.45f, dy * r * 0.45f),
                center + androidx.compose.ui.geometry.Offset(dx * (r - w / 2), dy * (r - w / 2)),
                strokeWidth = w, cap = androidx.compose.ui.graphics.StrokeCap.Round,
            )
        }
    }
}
