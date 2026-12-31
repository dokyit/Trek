package dev.trek.mobile.ui

import android.graphics.BlurMaskFilter
import android.graphics.Paint
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.core.graphics.drawable.toBitmap
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.AppModel.Companion.NEW_THREAD_DRAFT
import dev.trek.mobile.model.ArtSurface
import dev.trek.mobile.model.FastMode
import dev.trek.mobile.model.ModelNaming
import dev.trek.mobile.model.NewThreadStart
import dev.trek.mobile.model.StudyKind
import dev.trek.mobile.model.needsUpdateLine
import dev.trek.mobile.phone.AccountLabels
import dev.trek.mobile.phone.PhoneAgents
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.proto.Access
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.effortLabel
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.integrations.serves
import dev.trek.mobile.ui.phone.ChatGPTPlanRow
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import dev.trek.mobile.ui.theme.activity
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** From this text size on, the field's hint is two words. */
private const val LARGE_TEXT = 1.6f

/**
 * "What are we building?", as Trek on iPhone asks it: a sheet over the screen it was opened from,
 * with the task in a glass card at the foot and chips for what it starts with: the computer (when
 * several are paired), a study session, the project (or none), the agent, model and effort (the
 * computer's own "New thread" defaults until one is picked here), how freely it acts, Plan first
 * and, in a git project, a worktree or the folder itself.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun NewThreadSheet(model: AppModel, toasts: ToastState, onClosed: () -> Unit, onStarted: (String) -> Unit, onSetUp: () -> Unit, startStudy: StudyKind? = null, startOn: String? = null,
    /** Starts it on that one of the machine's agents (a plan picked in Settings). */
    startAgent: String? = null,
    /** Starts it in that one of the machine's projects (its + in the list). */
    startProject: String? = null,
) {
    val c = Trek.colors
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    // Unwrapped: the app's own theme, where it differs from the phone's, wraps the activity.
    val activity = LocalContext.current.activity() as? FragmentActivity
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(Unit) {
        // Typed into at once, as soon as the sheet is up.
        snapshotFlow { sheet.currentValue }.first { it == SheetValue.Expanded }
        if (runCatching { focus.requestFocus() }.isSuccess) keyboard?.show()
    }
    // Photos and files picked here and not sent go with the sheet, as on the iPhone; its words stay as a draft.
    fun closed() {
        if (model.starting.value?.pending != true) model.attachments(NEW_THREAD_DRAFT).clear()
        onClosed()
    }
    FullSheet(sheet, ::closed, c.window, Modifier.testTag("new-thread-sheet")) {
        NewThreadBody(
            model, toasts, focus, activity, startStudy, startOn, startAgent, startProject, onSetUp,
            // Whatever cuts the slide short (a finger on the sheet), what follows it still happens.
            onClose = { scope.launch { try { sheet.hide() } finally { closed() } } },
            onStarted = { scope.launch { try { sheet.hide() } finally { onStarted(it) } } },
        )
    }
}

@Composable
private fun NewThreadBody(
    model: AppModel, toasts: ToastState, focus: FocusRequester, activity: FragmentActivity?, startStudy: StudyKind?, startOn: String?, startAgent: String?, startProject: String?, onSetUp: () -> Unit, onClose: () -> Unit, onStarted: (String) -> Unit,
) {
    val ui by model.ui.collectAsStateWithLifecycle()
    val c = Trek.colors
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    val snack = remember { ToastState() }
    CollectToasts(model.notices, snack)

    val hosts = ui.hosts
    var hostId by rememberSaveable { mutableStateOf(startOn) }
    val host = hosts.firstOrNull { it.hostId == hostId } ?: ui.selected
    // The machine it opened on stays its machine: one dropping off mustn't move it.
    LaunchedEffect(host?.hostId) { if (hostId == null) hostId = host?.hostId }
    val projects = host?.let { ui.projects[it.hostId] }.orEmpty()
    val agents = host?.let { ui.agents[it.hostId] }.orEmpty()
    // Threads on this phone have no folder, tools or plan mode of their own.
    val onPhone = host?.isPhone == true
    // This phone has no model yet: setting one up is the way to start.
    val needsModel = onPhone && agents.isEmpty()

    // Null: not picked here, so the first project. "": no project.
    var projectId by rememberSaveable(host?.hostId) { mutableStateOf(startProject.takeIf { host?.hostId == startOn }) }
    val project = if (projectId == "") null else projects.firstOrNull { it.id == projectId } ?: projects.firstOrNull()
    // The one it opened on stays: the computer sends its projects latest first, so another at work would take its place.
    LaunchedEffect(host?.hostId, projects.isEmpty()) { if (projectId == null) projectId = projects.firstOrNull()?.id }

    // The computer's own defaults hold until an agent, model or effort is picked here.
    val given = startAgent.takeIf { host?.hostId == startOn }
    var picked by rememberSaveable(host?.hostId) { mutableStateOf(given != null) }
    var pickedAgent by rememberSaveable(host?.hostId) { mutableStateOf(given) }
    var pickedModel by rememberSaveable(host?.hostId) { mutableStateOf<String?>(null) }
    var pickedEffort by rememberSaveable(host?.hostId) { mutableStateOf<String?>(null) }
    val now = if (picked) NewThreadStart.Choice(pickedAgent, pickedModel, pickedEffort)
    else NewThreadStart.choice(agents, host?.defaultAgent, host?.defaultModel, host?.defaultEffort)
    fun pick(choice: NewThreadStart.Choice) {
        pickedAgent = choice.agent
        pickedModel = choice.model
        pickedEffort = choice.effort
        picked = true
    }
    val agent = agents.firstOrNull { it.key == now.agent } ?: agents.firstOrNull { !it.unchosen }
    val runs = ModelNaming.current(now.model, agent)
    // Off until it's switched on here: what the computer's own composer is on isn't known.
    var fast by rememberSaveable(host?.hostId) { mutableStateOf(false) }
    val modelLabel = runs?.name ?: agent?.name ?: if (onPhone) "Pick a model" else "Agent"

    var accessWire by rememberSaveable { mutableStateOf<String?>(null) }
    val mayRunFree = host != null && host.hostId in ui.fullAccess
    // Full access picked for one computer doesn't follow to one that locks it.
    val access = Access.entries.firstOrNull { it.wire == accessWire }?.takeIf { it != Access.Full || mayRunFree }
    var plan by rememberSaveable { mutableStateOf(false) }
    var worktree by rememberSaveable { mutableStateOf(true) }
    var text by rememberSaveable { mutableStateOf(model.draft(NEW_THREAD_DRAFT)) }
    // The start asked for here, kept by the app: turning the phone mustn't lose it, or let a second one go.
    // Kept once it's started too: the sheet slides away still holding the words.
    var asked by rememberSaveable { mutableStateOf<Long?>(null) }
    val starting by model.starting.collectAsStateWithLifecycle()
    val mine = starting?.takeIf { it.id == asked }
    val attached = remember { model.attachments(NEW_THREAD_DRAFT) }
    val uploads = host?.serves("uploads") == true
    // These words may be on their way from a sheet closed since.
    val busy = mine != null || attached.uploading || starting?.let { it.pending && it.typed == text.trim() } == true
    LaunchedEffect(mine) {
        val result = mine?.result ?: return@LaunchedEffect
        result.onSuccess(onStarted).onFailure {
            asked = null
            Haptics.reject(view)
        }
    }
    // Started from a sheet closed since: its words are a thread's now, not a draft.
    LaunchedEffect(Unit) { model.draftResets.collect { if (it == NEW_THREAD_DRAFT && asked == null) text = model.draft(it) } }
    var choosingModel by rememberSaveable { mutableStateOf(false) }
    var cloning by rememberSaveable { mutableStateOf(false) }
    // A study session of this kind instead of a thread in a project.
    var studyKey by rememberSaveable { mutableStateOf(startStudy?.key) }
    val study = StudyKind.of(studyKey)
    val noStudyHere = study != null && host != null && !host.serves("study")

    val blocker = when {
        host == null -> "No machine is paired."
        needsModel -> "Set up a model first."
        !host.connected -> "${host.name} isn't connected. Start the thread once it is."
        agents.isEmpty() -> "${host.name} hasn't listed its agents yet."
        agent == null -> "Pick a model to start."
        noStudyHere -> host.needsUpdateLine("Study")
        else -> null
    }
    val canStart = blocker == null && (text.isNotBlank() || !attached.isEmpty)

    fun start() {
        val h = host ?: return
        val a = agent ?: return
        if (!canStart || busy) return
        // Asked before anything goes; "Not now" leaves the sheet as it is.
        model.beforeSharing(h.hostId, AgentRef(a.key, a.name, a.logo)) {
            if (asked != null || attached.uploading) return@beforeSharing
            Haptics.confirm(view)
            // Started from the app's own scope: once the computer has it the draft goes, even if this
            // sheet was closed meanwhile.
            asked = model.startThread(
                hostId = h.hostId,
                projectId = if (study != null) "" else project?.id ?: "",
                agent = a.key,
                model = runs?.id,
                typed = text.trim(),
                worktree = study == null && !onPhone && worktree && project?.is_repo == true,
                study = study,
                effort = now.effort,
                access = access.takeIf { study == null && !onPhone },
                plan = plan && study == null && !onPhone,
                fast = fast,
            )
        }
    }

    val hint = study?.placeholder ?: if (TrekType.scale >= LARGE_TEXT) "The task" else "Describe the task"
    ArtBackdrop(ArtSurface.NEW_THREAD, 520.dp)
    Column(Modifier.fillMaxSize().imePadding().navigationBarsPadding().padding(top = BarHeight + 10.dp)) {
        // Takes what room the task leaves it, and scrolls where that is too little.
        Column(
            Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 24.dp),
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
        ) {
            GlowingMark()
            AnimatedContent(study == null, transitionSpec = { fadeIn(tween(200)) togetherWith fadeOut(tween(200)) }, label = "question") { building ->
                Text(
                    if (building) "What are we building?" else "What are we studying?",
                    style = TrekType.inter(28f, FontWeight.SemiBold).copy(letterSpacing = (-0.5).sp),
                    color = c.label, textAlign = TextAlign.Center, modifier = Modifier.semantics { heading() },
                )
            }
            if (host != null) Text(
                if (study == null) "Runs on ${if (onPhone) "this ${ThisDevice.NOUN}" else host.name}" else "${study.blurb}. The tutor asks on cards you answer here; it runs on ${host.name}.",
                style = TrekType.subheadline, color = c.muted, textAlign = TextAlign.Center,
            )
            val phone = model.phone
            if (phone != null && onPhone && study == null && agent != null && PhoneAgents.isChatGPT(agent.key)) ChatGPTPlanRow(phone, agent.key)
            if (needsModel) EmberButton("Set up a model on this ${ThisDevice.NOUN}", onSetUp, Modifier.testTag("set-up-model"), icon = TrekSymbol.key)
            else blocker?.let {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Symbol(if (noStudyHere) TrekSymbol.update else if (agent == null && agents.isNotEmpty()) TrekSymbol.models else R.drawable.ic_wifi_exclamationmark, 13f, c.caution)
                    Text(it, style = TrekType.footnote, color = c.caution, textAlign = TextAlign.Center, modifier = Modifier.testTag("cant-start"))
                }
            }
        }
        // The task, and what it starts with.
        Column(
            Modifier.padding(start = 14.dp, end = 14.dp, bottom = 10.dp).fillMaxWidth()
                .glass(RoundedCornerShape(30.dp), over = c.window).padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (!attached.isEmpty) AttachmentStrip(attached, locked = attached.uploading)
            // It gives way before the row under it does, where the keyboard leaves little room.
            Box(Modifier.weight(1f, fill = false).fillMaxWidth().padding(start = 6.dp, end = 6.dp, top = 6.dp).alpha(if (attached.uploading) 0.6f else 1f)) {
                if (text.isEmpty()) Text(hint, color = c.muted, style = TrekType.body)
                BasicTextField(
                    text, { text = it; model.keepDraft(NEW_THREAD_DRAFT, it) },
                    // Named by the placeholder while empty; once typed, TalkBack reads the words.
                    Modifier.fillMaxWidth().focusRequester(focus).testTag("task").semantics { if (text.isEmpty()) contentDescription = hint },
                    textStyle = TrekType.body.copy(color = c.label),
                    cursorBrush = SolidColor(c.accent), enabled = !attached.uploading,
                    minLines = 2, maxLines = 8,
                )
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(
                    Modifier.weight(1f).fadingEnd().horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    AttachPicker(attached, uploads, model::notice) { pick ->
                        Chip(attachWords(uploads), "attach", enabled = !attached.uploading, onClick = pick) {
                            Symbol(if (uploads) TrekSymbol.attachment else R.drawable.ic_photo_on_rectangle, 14f, c.text)
                        }
                    }
                    if (hosts.size > 1 && host != null) MenuChip(
                        "Machine: ${host.name}", "pick-computer",
                        label = {
                            MachineMark(host.kind, 13.dp, label = null)
                            ChipText(host.name)
                        },
                    ) { close ->
                        for (h in hosts) CheckRow(h.kind.word?.let { "${h.name} · $it" } ?: h.name, h.hostId == host.hostId) { hostId = h.hostId; close() }
                    }
                    if (!onPhone) MenuChip(
                        "Study: ${study?.label ?: "off"}", "pick-study", selected = study != null,
                        label = {
                            ChipIcon(study?.let { studySymbol(it.label) } ?: TrekSymbol.study, if (study != null) c.accent else c.muted)
                            ChipText(study?.label ?: "Study")
                        },
                    ) { close ->
                        CheckRow("Off", study == null, R.drawable.ic_hammer) { studyKey = null; close() }
                        for (k in StudyKind.entries) CheckRow(k.label, study == k, studySymbol(k.label)) { studyKey = k.key; close() }
                    }
                    // A session works in the learner's study folder: no project, access, plan or
                    // worktree to pick, as on the computer's Study screen.
                    if (host != null && study == null && !onPhone) MenuChip(
                        "Project: ${project?.name ?: "No project"}", "pick-project",
                        label = {
                            if (project != null) {
                                ProjectBadge(project.ref, 18.dp, hostId = host.hostId)
                                ChipText(project.name)
                            } else {
                                ChipIcon(TrekSymbol.threads, c.text)
                                ChipText("No project")
                            }
                        },
                    ) { close ->
                        for (p in projects) CheckRow(p.name, p.id == project?.id) { projectId = p.id; close() }
                        CheckRow("No project", project == null, TrekSymbol.threads) { projectId = ""; close() }
                        if (host.serves(Feature.MACHINES)) CheckRow("Clone a project…", null, TrekSymbol.branch, Modifier.testTag("clone-project")) { cloning = true; close() }
                    }
                    Chip("Model: $modelLabel${agent?.account?.let { ", account $it" } ?: ""}", "pick-agent", onClick = { if (agents.isNotEmpty()) choosingModel = true }) {
                        if (agent != null) AgentLogo(agent.logo ?: agent.key, 17.dp)
                        ChipText(modelLabel)
                        agent?.account?.let { ChipText(AccountLabels.short(it), c.muted) }
                        now.effort?.let { ChipText(effortLabel(it), c.muted) }
                        Symbol(R.drawable.ic_chevron_down, 9f, c.muted)
                    }
                    if (study == null && !onPhone) {
                        MenuChip(
                            "Access: ${access?.label ?: "Default"}", "pick-access",
                            label = {
                                ChipIcon(accessIcon(access ?: Access.AcceptEdits), if (access == Access.Full) c.caution else c.muted)
                                ChipText(access?.label ?: "Access")
                            },
                        ) { close ->
                            CheckRow("Default", access == null) { accessWire = null; close() }
                            for (a in Access.entries) if (a != Access.Full || mayRunFree) CheckRow(a.label, a == access, accessIcon(a)) {
                                close()
                                if (a != Access.Full || a == access) accessWire = a.wire
                                // As in a thread: the phone's owner says so first.
                                else if (activity != null) scope.launch {
                                    when (val r = DeviceOwner.confirm(activity, "Let ${agent?.name ?: "the agent"} run with no prompts and no sandbox")) {
                                        DeviceOwner.Result.Confirmed -> accessWire = a.wire
                                        DeviceOwner.Result.Cancelled -> Unit
                                        is DeviceOwner.Result.Refused -> model.notice(r.message)
                                    }
                                }
                            }
                        }
                        Chip(if (plan) "Plan first: on" else "Plan first: off", "plan", selected = plan, onClick = { plan = !plan }) {
                            ChipIcon(TrekSymbol.plan, if (plan) c.plan else c.muted)
                            ChipText("Plan")
                        }
                        if (project?.is_repo == true) Chip(if (worktree) "New worktree" else "Local", "worktree", onClick = { worktree = !worktree }) {
                            ChipIcon(if (worktree) TrekSymbol.worktree else TrekSymbol.local, c.text)
                            ChipText(if (worktree) "New worktree" else "Local")
                        }
                    }
                }
                val source = remember { MutableInteractionSource() }
                Box(
                    Modifier.size(36.dp).pressable(source, small = true).clip(CircleShape)
                        .background(if (canStart) c.ember else c.muted.copy(alpha = 0.35f))
                        .clickable(source, indication = null, role = Role.Button, enabled = canStart && !busy, onClick = ::start)
                        .semantics { contentDescription = if (attached.uploading) "Sending its files" else "Start thread" }
                        .testTag("start"),
                    contentAlignment = Alignment.Center,
                ) {
                    if (attached.uploading) Spinner(c.onEmber, Modifier.size(18.dp).clearAndSetSemantics {})
                    else Symbol(R.drawable.ic_arrow_up, 16f, c.onEmber)
                }
            }
        }
    }
    Box(Modifier.fillMaxSize().padding(top = 10.dp)) {
        TopGround(under = false, title = if (study == null) "New thread" else "Study", showTitle = true, titleColor = c.label, leading = {
            GlassCircle(R.drawable.ic_xmark, "Close", onClose, Modifier.testTag("back"))
        })
        Toasts(snack)
        // The app's own, too: they're drawn behind this sheet (a clone that ended after its sheet closed).
        Toasts(toasts, "shown")
    }

    if (cloning && host != null) CloneSheet(model, host, onCloned = { projectId = it }, onDismiss = { cloning = false })
    if (choosingModel && agents.isNotEmpty()) ModelPickerSheet(
        agents, agent?.key.orEmpty(), now.model, now.effort,
        onModel = { a, m ->
            pick(now.copy(agent = a, model = m))
            // A model without it leaves nothing on.
            if (!FastMode.has(host?.features.orEmpty(), agents.firstOrNull { it.key == a }, m)) fast = false
        },
        onEffort = { pick(now.copy(agent = agent?.key, effort = it)) },
        phone = model.phone.takeIf { onPhone },
        onDismiss = { choosingModel = false },
        fast = fast, onFast = if (host?.serves(Feature.FAST) == true) { on -> fast = on } else null,
    )
}

private val Glow = Color(0xFFFF7A3D)

/** Trek's mark with the iPhone's ember shadow (18 wide, 0.45 strong): the mark's own shape, blurred. */
@Composable
private fun GlowingMark() {
    val context = LocalContext.current
    val density = LocalDensity.current
    val mark = trekMark()
    val glow = remember(mark, density.density) {
        val side = with(density) { 50.dp.roundToPx() }
        val shape = checkNotNull(ContextCompat.getDrawable(context, mark)).toBitmap(side, side)
        // A mask filter's blur is 0.577 of its radius, plus a half.
        val blur = Paint().apply { maskFilter = BlurMaskFilter((with(density) { 18.dp.toPx() } - 0.5f) / 0.57735f, BlurMaskFilter.Blur.NORMAL) }
        val at = IntArray(2)
        shape.extractAlpha(blur, at).asImageBitmap() to Offset(at[0].toFloat(), at[1].toFloat())
    }
    Image(
        painterResource(mark), null,
        // It spreads past the mark without taking room.
        Modifier.size(50.dp).drawBehind { drawImage(glow.first, glow.second, alpha = 0.45f, colorFilter = ColorFilter.tint(Glow)) },
    )
}

/** What scrolls past the end fades out before the send button. */
private fun Modifier.fadingEnd() = graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
    drawContent()
    drawRect(Brush.horizontalGradient(0f to Color.Black, 0.88f to Color.Black, 1f to Color.Transparent), blendMode = BlendMode.DstIn)
}

/** A chip on a neutral wash (the computer's composer pills), a shade darker when on. */
@Composable
private fun Chip(description: String, tag: String, selected: Boolean? = null, enabled: Boolean = true, onClick: () -> Unit, content: @Composable RowScope.() -> Unit) {
    val source = remember { MutableInteractionSource() }
    Row(
        Modifier.heightIn(min = 36.dp).pressable(source).clip(CircleShape)
            .background(Trek.colors.text.copy(alpha = if (selected == true) 0.12f else 0.06f))
            .clickable(source, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
            .semantics(mergeDescendants = true) { contentDescription = description; if (selected != null) this.selected = selected }
            .padding(horizontal = 12.dp).testTag(tag),
        horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically, content = content,
    )
}

@Composable
private fun ChipText(text: String, color: Color = Trek.colors.text) =
    Text(text, style = TrekType.inter(15f, FontWeight.Medium), color = color, maxLines = 1, overflow = TextOverflow.Ellipsis)

@Composable
private fun ChipIcon(icon: Int, tint: Color) = Symbol(icon, 13f, tint)

/** A chip that opens a menu of choices. */
@Composable
private fun MenuChip(
    description: String, tag: String, selected: Boolean? = null,
    label: @Composable RowScope.() -> Unit, items: @Composable ColumnScope.(close: () -> Unit) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Box {
        Chip(description, tag, selected, onClick = { open = true }, content = label)
        TrekMenu(open, { open = false }) { items { open = false } }
    }
}
