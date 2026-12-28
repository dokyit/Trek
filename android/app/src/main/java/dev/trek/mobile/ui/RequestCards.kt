package dev.trek.mobile.ui

import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.runtime.LaunchedEffect
import dev.trek.mobile.ui.theme.activity
import kotlinx.coroutines.delay
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.platform.LocalDensity
import androidx.fragment.app.FragmentActivity
import dev.trek.mobile.R
import dev.trek.mobile.model.CommandRisk
import dev.trek.mobile.proto.AnswerResponse
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.QA
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.launch


/** Who wants to do what, and the card's rules, as plain values (tested apart from Compose). */
object ApprovalWords {
    /** "Run command" → "run a command": the request's title as the end of a sentence. */
    fun phrase(title: String): String {
        val t = title.lowercase()
        return when {
            t.startsWith("run") || t.startsWith("bash") || t.startsWith("exec") -> "run a command"
            t.startsWith("edit") || t.startsWith("write") || t.startsWith("apply") -> "change files"
            t.startsWith("fetch") || t.startsWith("web") -> "go online"
            t.isEmpty() -> "do something"
            else -> "use $title"
        }
    }

    private const val BOT = "trek-browser-ask-each-time-no-session-bot-"

    /** A bot's request, and Muse's, already says whose it is. */
    fun heading(agent: String, requestId: String, title: String): String =
        if (requestId.startsWith(BOT)) title else "$agent wants to ${phrase(title)}"

    /** Roughly how many lines the detail wraps to (~40 monospaced characters a line). */
    fun estimatedLines(detail: String): Int =
        detail.split('\n').sumOf { maxOf(1, (it.length + 39) / 40) }

    fun isLong(detail: String) = estimatedLines(detail) > 7

    /** Muse's words are opened in full before Allow takes them: what matters may be at the end. */
    fun mustOpen(requestId: String, long: Boolean, expanded: Boolean) =
        long && !expanded && requestId.startsWith(BOT + "send-muse-")

    /** The card's line when it's asked about every time. */
    fun everyTime(item: Item): String? = item.asked_by?.let {
        if (item.asked_by_trek == true) "Trek always asks about $it." else "Your rule asks about this every time: $it."
    }

    /** "Allow for this session" is offered unless it's asked about every time or offers its own. */
    /** `macAllows`: the computer's Settings › Phone switch (null: not known yet, as an older Trek says nothing). */
    fun offersSession(item: Item, macAllows: Boolean?) = macAllows != false && item.asked_by == null && item.session_label == null

    /**
     * "Always allow…" is offered where the computer has a rule for it to write, serves `rules`, and
     * its own Settings › Phone lets this phone write rules (`macAllows`; null: it doesn't say, so
     * it doesn't).
     */
    fun offersRule(item: Item, served: Boolean, macAllows: Boolean?) =
        served && macAllows == true && item.always_allow != null && item.asked_by == null
}

/** How long a card's buttons ignore taps after it appears. */
const val ARM_MS = 500L

/** A pending request's card, whichever kind. `answer` returns the computer's refusal, or null. */
@Composable
fun RequestCard(
    item: Item, agentName: String, sessionAllowed: Boolean?,
    /** Sends the answer; `done` comes back with the computer's refusal, or null. It outlives the card. */
    answer: (AnswerResponse, done: (String?) -> Unit) -> Unit,
    onNotice: (String) -> Unit,
    /** The requests on screen: when it changes, a card can have moved under the finger. */
    arm: Any? = null,
    /** The computer serves `rules`, and whether its Settings › Phone lets this phone write one. */
    rulesServed: Boolean = false,
    phoneRules: Boolean? = null,
    /** It serves `approval_about`: what the agent says a command is for. */
    aboutServed: Boolean = false,
    /** "Add rule and allow": `done(true)` once the computer has kept it. */
    alwaysAllow: (pattern: String, done: (Boolean) -> Unit) -> Unit = { _, done -> done(false) },
) {
    val view = LocalView.current
    var busy by remember(item.id) { mutableStateOf(false) }
    // A tap meant for the card before mustn't land on this one, nor on one that moved up into its
    // place: the buttons wait a moment each time the requests on screen change.
    var armed by remember(item.id) { mutableStateOf(false) }
    LaunchedEffect(item.id, arm) {
        armed = false
        delay(ARM_MS)
        armed = true
    }
    val send: (AnswerResponse) -> Unit = { r ->
        if (!busy && armed) {
            busy = true
            // Allow, approve and answer confirm; deny and send back are the softer reject.
            val yes = when (r) {
                is AnswerResponse.Approval -> r.decision != "deny"
                is AnswerResponse.Plan -> r.approve
                else -> true
            }
            if (yes) Haptics.confirm(view) else Haptics.reject(view)
            // Answered: the card stays busy until the computer takes it away. Refused: it can be
            // answered again.
            answer(r) { refusal ->
                if (refusal != null) {
                    busy = false
                    Haptics.reject(view)
                }
            }
        }
    }
    when (item.kind) {
        "approval" -> ApprovalCard(item, agentName, sessionAllowed, busy, send, onNotice, ApprovalWords.offersRule(item, rulesServed, phoneRules), alwaysAllow, item.about.takeIf { aboutServed })
        "question" -> QuestionCard(item, agentName, busy, send)
        "plan" -> PlanCard(item, agentName, busy, send, onNotice)
    }
}

/**
 * The frame every request shares, as on the iPhone: the surface with ember through it, an ember
 * rim (stronger for an approval), a soft shadow, and the ember mark with the title on top.
 */
@Composable
internal fun CardChrome(icon: Int, title: String, tag: String, strong: Boolean = false, content: @Composable ColumnScope.() -> Unit) {
    val c = Trek.colors
    val shape = RoundedCornerShape(Trek.corner(16f))
    Column(
        Modifier
            .fillMaxWidth()
            .shadow(16.dp, shape, ambientColor = Color.Black.copy(alpha = 0.10f), spotColor = Color.Black.copy(alpha = 0.10f))
            .clip(shape)
            // The raised ground, as the iPhone's cards (`Trek.elevated`).
            .background(c.raised)
            // Only an approval carries ember through its surface, so it stays the strongest card.
            .background(if (strong) c.ember.copy(alpha = 0.07f) else Color.Transparent)
            .border(1.dp, c.ember.copy(alpha = if (strong) 0.6f else 0.45f), shape)
            .padding(14.dp)
            .animateContentSize()
            .testTag(tag),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // On the title's first line, as the iPhone's first-baseline row: a title that wraps (large
        // text) keeps the mark beside its start, not between its lines. The mark grows with the
        // text, as the iPhone's does, and sits centred on its capitals.
        val style = TrekType.inter(15f, FontWeight.SemiBold)
        val density = LocalDensity.current
        val mark = with(density) { (TrekType.fit(14f) * 1.2f).toDp() }
        val capsHalf = with(density) { (style.fontSize * 0.36f).roundToPx() }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Icon(
                painterResource(icon), null, tint = c.ember,
                modifier = Modifier.size(mark).alignBy { it.measuredHeight / 2 + capsHalf },
            )
            Text(title, style = style, color = c.text, modifier = Modifier.alignByBaseline())
        }
        content()
    }
}

/** A small link in the card: "Show all 12 lines", "Show the whole plan". */
@Composable
internal fun CardLink(text: String, onClick: () -> Unit) {
    Text(
        text, color = Trek.colors.emberInk, style = TrekType.inter(13f, FontWeight.Medium),
        modifier = Modifier.clickable(role = Role.Button, onClick = onClick).padding(vertical = 2.dp),
    )
}

@Composable
private fun ApprovalCard(
    item: Item, agentName: String, sessionAllowed: Boolean?, busy: Boolean, send: (AnswerResponse) -> Unit, onNotice: (String) -> Unit,
    offersRule: Boolean, alwaysAllow: (String, (Boolean) -> Unit) -> Unit, about: String?,
) {
    val c = Trek.colors
    val detail = item.detail.orEmpty()
    val long = ApprovalWords.isLong(detail)
    var expanded by rememberSaveable(item.id) { mutableStateOf(false) }
    var menu by remember { mutableStateOf(false) }
    val warning = remember(detail) { CommandRisk.warning(detail) }
    val read = !long || expanded
    val locked = ApprovalWords.mustOpen(item.request_id.orEmpty(), long, expanded)
    val activity = LocalContext.current.activity() as? FragmentActivity
    val scope = rememberCoroutineScope()
    val title = item.title.orEmpty()
    // "Always allow…": the rule being written (its sheet is up).
    var writingRule by remember(item.id) { mutableStateOf(false) }

    CardChrome(TrekSymbol.permissions, ApprovalWords.heading(agentName, item.request_id.orEmpty(), title), "approval-card", strong = true) {
        // The command or file in full: wrapped, monospaced. A long one folds at about seven lines.
        Box(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(Trek.corner(8f))).background(c.text.copy(alpha = 0.05f))
                .fadeBottom(long && !expanded)
                .heightIn(max = if (!long) 2000.dp else if (expanded) 300.dp else 124.dp)
                .verticalScroll(rememberScrollState(), enabled = expanded)
                .padding(10.dp),
        ) {
            Text(detail, style = TrekType.mono(13f), color = c.text, modifier = Modifier.testTag("approval-detail"))
        }
        if (long) CardLink(if (expanded) "Show less" else "Show all ${ApprovalWords.estimatedLines(detail)} lines") { expanded = !expanded }
        // Its agent's word for it, which nobody has checked: small, and over the warning.
        if (!about.isNullOrEmpty()) Text(about, color = c.muted, style = TrekType.footnote, modifier = Modifier.testTag("approval-about"))
        warning?.let {
            Row(verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Icon(painterResource(TrekSymbol.warning), null, tint = c.failed, modifier = Modifier.padding(top = 1.dp).size(sym(13f)))
                Text(
                    "Looks destructive: $it. Read it all before allowing.", color = c.failed,
                    style = TrekType.inter(13f, FontWeight.Medium), modifier = Modifier.testTag("destructive"),
                )
            }
        }
        ApprovalWords.everyTime(item)?.let { Text(it, color = c.muted, style = TrekType.footnote) }

        Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
            QuietButton("Deny", { send(AnswerResponse.Approval("deny", read = false)) }, Modifier.weight(1f).testTag("deny"))
            val allowLabel = if (item.session_label == null) "Allow" else "Allow once"
            // A destructive-looking command gets no visual push towards Allow.
            val guard = rememberTouchGuard()
            val allow = {
                if (guard.obscured) onNotice(OBSCURED) else if (!locked) send(AnswerResponse.Approval("allow", read))
            }
            if (warning == null) {
                EmberButton(allowLabel, allow, Modifier.weight(1f).watchObscured(guard).testTag("allow"), enabled = !busy && !locked)
            } else {
                QuietButton(allowLabel, allow, Modifier.weight(1f).watchObscured(guard).testTag("allow"))
            }
            val session = ApprovalWords.offersSession(item, sessionAllowed)
            if (session || offersRule) {
                Box {
                    val source = remember { MutableInteractionSource() }
                    Box(
                        Modifier.size(width = 60.dp, height = 50.dp).pressable(source).glass(CircleShape, onCard = true)
                            .clickable(source, indication = null, role = Role.Button) { menu = true }
                            .semantics { contentDescription = "More options" }
                            .testTag("approval-more"),
                        contentAlignment = Alignment.Center,
                    ) { Icon(painterResource(R.drawable.ic_ellipsis), null, tint = c.text, modifier = Modifier.size(sym(17f))) }
                    DropdownMenu(expanded = menu, onDismissRequest = { menu = false }, containerColor = c.raised, shape = RoundedCornerShape(14.dp)) {
                        if (session) DropdownMenuItem(
                            text = { Text("Allow for this session…", style = TrekType.body, color = c.text) },
                            leadingIcon = { Icon(painterResource(R.drawable.ic_checkmark_seal), null, tint = c.text, modifier = Modifier.size(sym(15f))) },
                            onClick = {
                                menu = false
                                // It stops the agent asking for this kind of action: the owner first.
                                val a = activity ?: return@DropdownMenuItem
                                scope.launch {
                                    when (val r = DeviceOwner.confirm(a, "Let $agentName ${ApprovalWords.phrase(title)} without asking again this session.")) {
                                        DeviceOwner.Result.Confirmed -> send(AnswerResponse.Approval("allow_for_session", read))
                                        DeviceOwner.Result.Cancelled -> Unit
                                        is DeviceOwner.Result.Refused -> onNotice(r.message)
                                    }
                                }
                            },
                        )
                        if (offersRule) DropdownMenuItem(
                            text = { Text("Always allow…", style = TrekType.body, color = c.text) },
                            leadingIcon = { Icon(painterResource(TrekSymbol.permissions), null, tint = c.text, modifier = Modifier.size(sym(15f))) },
                            onClick = { menu = false; writingRule = true },
                            modifier = Modifier.testTag("always-allow"),
                        )
                    }
                }
            }
        }
        val draft = item.always_allow
        if (writingRule && draft != null) AlwaysAllowSheet(
            item, draft, agentName, onDismiss = { writingRule = false }, onNotice = onNotice, add = alwaysAllow,
        )
        // Muse's own "for an hour": no screen lock, whoever holds the phone can send these.
        item.session_label?.let { label ->
            val guard = rememberTouchGuard()
            QuietButton(
                label,
                { if (guard.obscured) onNotice(OBSCURED) else if (!locked) send(AnswerResponse.Approval("allow_for_session", read)) },
                Modifier.fillMaxWidth().watchObscured(guard).testTag("allow-session"),
            )
        }
    }
}

@Composable
private fun QuestionCard(item: Item, agentName: String, busy: Boolean, send: (AnswerResponse) -> Unit) {
    val c = Trek.colors
    val view = LocalView.current
    val questions = item.questions.orEmpty()
    val picks = remember(item.id) { mutableStateMapOf<Int, Set<String>>() }
    val typed = remember(item.id) { mutableStateMapOf<Int, String>() }
    val answers = questions.mapIndexedNotNull { qi, q ->
        val own = typed[qi].orEmpty().trim()
        val chosen = q.options.map { it.label }.filter { picks[qi]?.contains(it) == true }
        val value = own.ifEmpty { chosen.joinToString(", ") }
        if (value.isEmpty()) null else QA(q.question, value)
    }
    CardChrome(TrekSymbol.question, "$agentName has a question", "question-card") {
        questions.forEachIndexed { qi, q ->
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(q.question, style = TrekType.inter(17f, FontWeight.Medium), color = c.text)
                q.options.forEach { o ->
                    val on = picks[qi]?.contains(o.label) == true
                    val source = remember { MutableInteractionSource() }
                    val shape = RoundedCornerShape(Trek.corner(10f))
                    Row(
                        Modifier.fillMaxWidth().pressable(source).clip(shape)
                            .background(if (on) c.accent.copy(alpha = 0.08f) else Color.Transparent)
                            .border(1.dp, if (on) c.accent.copy(alpha = 0.7f) else c.text.copy(alpha = 0.1f), shape)
                            .then(run {
                                val pick = {
                                    Haptics.tick(view)
                                    val now = picks[qi].orEmpty()
                                    picks[qi] = if (on) now - o.label else if (q.multi) now + o.label else setOf(o.label)
                                    if (!q.multi) typed[qi] = ""
                                    Unit
                                }
                                // Toggleable and selectable tell TalkBack whether it's picked.
                                if (q.multi) Modifier.toggleable(on, source, null, role = Role.Checkbox) { pick() }
                                else Modifier.selectable(on, source, null, role = Role.RadioButton) { pick() }
                            })
                            .padding(10.dp)
                            .testTag("option-${o.label}"),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Choice(on, q.multi)
                        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text(o.label, style = TrekType.inter(15f, FontWeight.SemiBold), color = c.text)
                            o.description?.takeIf { it.isNotBlank() }?.let { Text(it, style = TrekType.caption, color = c.muted) }
                        }
                    }
                }
                TrekField(
                    typed[qi].orEmpty(), { typed[qi] = it },
                    if (q.secret) "Type a secret answer" else "Or type an answer",
                    Modifier.testTag("answer-$qi"),
                    secret = q.secret, maxLines = if (q.secret) 1 else 4,
                )
            }
        }
        EmberButton(
            "Answer", { send(AnswerResponse.Questions(answers)) }, Modifier.fillMaxWidth().testTag("send-answer"),
            enabled = !busy && answers.size == questions.size && questions.isNotEmpty(),
        )
    }
}

/** A radio or check, as the iPhone's 17-point symbols: the accent when picked, the muted ink when not. */
@Composable
internal fun Choice(on: Boolean, multi: Boolean) {
    val c = Trek.colors
    val icon = when {
        multi && on -> R.drawable.ic_checkmark_square_fill
        multi -> R.drawable.ic_square
        on -> R.drawable.ic_largecircle_fill_circle
        else -> R.drawable.ic_circle
    }
    Icon(painterResource(icon), null, tint = if (on) c.accent else c.muted, modifier = Modifier.size(sym(17f)))
}

@Composable
private fun PlanCard(item: Item, agentName: String, busy: Boolean, send: (AnswerResponse) -> Unit, onNotice: (String) -> Unit) {
    val c = Trek.colors
    var all by rememberSaveable(item.id) { mutableStateOf(false) }
    var revising by rememberSaveable(item.id) { mutableStateOf(false) }
    var feedback by rememberSaveable(item.id) { mutableStateOf("") }
    CardChrome(TrekSymbol.plan, "$agentName's plan", "plan-card") {
        val scroll = rememberScrollState()
        val folds = all || scroll.maxValue > 0
        Box(
            Modifier.fillMaxWidth().fadeBottom(!all && scroll.maxValue > 0, fade = 42.dp)
                .heightIn(max = if (all) 360.dp else 150.dp).verticalScroll(scroll, enabled = all),
        ) {
            Markdown(item.markdown.orEmpty(), size = 15f)
        }
        if (folds) CardLink(if (all) "Show less" else "Show the whole plan") { all = !all }
        if (revising) {
            TrekField(feedback, { feedback = it }, "What should change?", Modifier.testTag("plan-feedback"), maxLines = 4)
        } else {
            Text("Nothing has been changed yet.", style = TrekType.footnote, color = c.muted)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            QuietButton(if (revising) "Send back" else "Keep planning", {
                if (revising) send(AnswerResponse.Plan(false, feedback)) else revising = true
            }, Modifier.testTag("keep-planning"))
            val guard = rememberTouchGuard()
            EmberButton(
                "Approve and start",
                { if (guard.obscured) onNotice(OBSCURED) else send(AnswerResponse.Plan(true, null)) },
                Modifier.weight(1f).watchObscured(guard).testTag("approve-plan"), enabled = !busy, short = "Approve",
            )
        }
    }
}

/** Folded text fades out at the bottom instead of stopping mid-line. */
private fun Modifier.fadeBottom(on: Boolean, fade: Dp = 36.dp): Modifier = if (!on) this else this
    .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
    .drawWithContent {
        drawContent()
        val h = fade.toPx().coerceAtMost(size.height)
        drawRect(
            Brush.verticalGradient(listOf(Color.Black, Color.Transparent), startY = size.height - h, endY = size.height),
            blendMode = BlendMode.DstIn,
        )
    }
