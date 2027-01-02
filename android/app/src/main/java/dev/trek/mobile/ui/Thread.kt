package dev.trek.mobile.ui

import androidx.compose.animation.core.spring
import android.os.Build
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.foundation.layout.BoxWithConstraints
import android.view.WindowManager
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.produceState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import dev.trek.mobile.ui.phone.ChatGPTPlanRow
import dev.trek.mobile.model.ArtSurface
import dev.trek.mobile.model.ThreadStore
import dev.trek.mobile.model.CommandRules
import dev.trek.mobile.model.ComposerDraft
import dev.trek.mobile.model.ComposerRules
import dev.trek.mobile.model.Quote
import dev.trek.mobile.model.SideCommand
import dev.trek.mobile.model.SlashCommand
import dev.trek.mobile.model.MessageText
import dev.trek.mobile.model.RestateCheck
import dev.trek.mobile.proto.Uploads
import dev.trek.mobile.proto.botClock
import dev.trek.mobile.proto.botTime
import androidx.compose.runtime.CompositionLocalProvider
import dev.trek.mobile.proto.RunState
import dev.trek.mobile.ui.theme.activity
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.runtime.derivedStateOf
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.semantics
import dev.trek.mobile.R
import dev.trek.mobile.ui.theme.TrekType
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import kotlinx.coroutines.flow.MutableStateFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.Block
import dev.trek.mobile.model.ThreadUi
import dev.trek.mobile.proto.ChangedFile
import dev.trek.mobile.model.SecretWords
import dev.trek.mobile.model.ServerAskWords
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.model.Confirmation
import dev.trek.mobile.model.RowAction
import dev.trek.mobile.model.TurnRows
import dev.trek.mobile.model.canWakeHeld
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import dev.trek.mobile.proto.Consult
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.HomeMessage
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.SubAgentLink
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.cards.CardChipRow
import dev.trek.mobile.ui.cards.TranscriptCard

/**
 * A thread: its transcript, what it asks of you pinned under it (approval, question, plan) until
 * the computer says it's answered, and the composer. The transcript follows its end while you're
 * at the bottom, and loads earlier pages when you reach the top.
 */
@Composable
fun ThreadScreen(model: AppModel, key: String, onBack: () -> Unit, onOpen: (String) -> Unit = {}, side: SideChatHost? = null,
    chatBot: dev.trek.mobile.proto.BotRow? = null,
    botHeader: (@Composable () -> Unit)? = null) {
    val ui by model.ui.collectAsStateWithLifecycle()
    val state by model.thread(key).collectAsStateWithLifecycle()
    val row = ui.threads.firstOrNull { it.key == key } ?: ui.unlisted[key]
    val snack = remember { ToastState() }
    DisposableEffect(key) {
        model.openThread(key)
        model.showing(key)
        onDispose {
            // A screen sliding out mustn't undo the one that came in over it.
            model.stopShowing(key)
            model.closeThread(key)
        }
    }
    var usageOpen by rememberSaveable(key) { mutableStateOf(false) }
    // Said in the sheet while it's up.
    if (!usageOpen) CollectToasts(model.notices, snack)
    val agent = chatBot?.name ?: row?.thread?.agent?.name?.ifEmpty { null } ?: "The agent"
    // A sub-agent's request is read from its own transcript and answered here, as on the computer.
    val host = ui.hosts.firstOrNull { it.hostId == row?.hostId }
    val kidKey = row?.thread?.needs_thread
        ?.takeIf { host?.features?.contains("sub_agents") == true }
        ?.let { "${row.hostId}:$it" }
    DisposableEffect(kidKey) {
        kidKey?.let(model::openThread)
        onDispose { kidKey?.let(model::closeThread) }
    }
    // A sub-agent opens where the computer lets it: one with a thread of its own in that thread,
    // one of the agent's own in a sheet over this one (the iPhone's `open(subAgent:)`).
    var sheet by remember(key) { mutableStateOf<SubAgentTarget?>(null) }
    // The Git sheet, and a turn's changed files with the one opened first (null: the list).
    var gitOpen by remember(key) { mutableStateOf(false) }
    var diff by remember(key) { mutableStateOf<Triple<List<ChangedFile>, String?, String?>?>(null) }
    fun serves(f: String) = host?.features?.contains(f) == true
    fun opener(link: SubAgentLink?, kid: String?, call: String?, orSheet: Boolean = false): (() -> Unit)? {
        val r = row ?: return null
        val thread = kid ?: link?.thread_id
        val inSheet = if (call != null && serves("sub_agent_view")) { { sheet = SubAgentTarget(key, call, link) } } else null
        return when {
            thread != null && serves("sub_agents") -> { { onOpen("${r.hostId}:$thread") } }
            // A transcript row with a thread opens only that; the card falls back to the sheet.
            thread != null -> if (orSheet) inSheet else null
            else -> inSheet
        }
    }
    val kidFlow = remember(kidKey) { kidKey?.let(model::thread) ?: MutableStateFlow(ThreadUi()) }
    val kidState by kidFlow.collectAsStateWithLifecycle()
    val kidAgent = kidKey?.let { model.row(it)?.thread?.agent?.name?.ifEmpty { null } } ?: "A sub-agent"
    // The thread's own requests; only when it has none, its sub-agent's, under the line saying
    // whose they are (the iPhone's `SubAgentAsk.of`). A secret or a server's question comes on the
    // row, not in the transcript: either counts as the thread's own request too.
    val ownSecret = row?.thread?.secret
    val ownServer = ServerAskWords.of(row?.thread)
    val own = state.store.pending.map { Triple(it, key, agent) }
    val kidRow = kidKey?.let { model.row(it)?.thread }
    val ownAsks = own.isNotEmpty() || ownSecret != null || ownServer != null
    val pending = if (ownAsks || kidKey == null) own else kidState.store.pending.map { Triple(it, kidKey, kidAgent) }
    // The secret and server question pinned here: the thread's own, or its sub-agent's when it has none.
    val askOwner = if (ownAsks || kidKey == null) key else kidKey
    val askAgent = if (askOwner == key) agent else kidAgent
    val upSecret = if (askOwner == key) ownSecret else kidRow?.secret
    val upServer = if (askOwner == key) ownServer else ServerAskWords.of(kidRow)
    val kidAsks = askOwner != key && (pending.isNotEmpty() || upSecret != null || upServer != null)
    // A secret is being asked for: no screenshots, and a blank preview in Recents, while any such
    // card is up (one flag for the screen, so answering one doesn't lift it from another).
    val secret = upSecret != null || pending.any { (p, _, _) -> p.kind == "question" && p.questions.orEmpty().any { it.secret } }
    if (secret) {
        val activity = LocalContext.current.activity()
        DisposableEffect(activity) {
            activity?.window?.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
            onDispose { activity?.window?.clearFlags(WindowManager.LayoutParams.FLAG_SECURE) }
        }
    }
    val t = row?.thread
    // Who's at work for the thread: opened from the status strip, or a background task with no output to show.
    var workOpen by remember(key) { mutableStateOf(false) }
    // Sub-agents done with their task, whose threads still open.
    val earlier = remember(ui.unlisted, t?.sub_agents, row?.hostId, host?.features) {
        if (t == null || !serves("sub_agents")) emptyList() else {
            val live = t.sub_agents.orEmpty().mapNotNull { it.thread_id }.toSet()
            ui.unlisted.values.filter { it.hostId == row?.hostId && it.thread.parent_id == t.id && it.thread.id !in live }
                .map { it.thread }.sortedByDescending { it.updated_at }
        }
    }
    val strip = t != null && (t.context != null || t.cost != null || t.sub_agents.orEmpty().isNotEmpty() ||
        t.background.orEmpty().isNotEmpty() || t.waitsInBackground || earlier.isNotEmpty())
    val armKey = pending.map { (p, owner, _) -> owner to p.id }
    // The notices that say to answer on the computer give their place to the cards.
    val items = ServerAskWords.shown(SecretWords.shown(state.store.items.filter { !it.isPendingRequest }, ownSecret), ownServer)
    // The agent's steps fold into one row per run, as on the iPhone.
    val blocks = remember(items) { Block.build(items) }
    val chatDays = remember(items, chatBot?.id) {
        if (chatBot == null) emptyMap() else buildMap {
            val now = System.currentTimeMillis()
            var previous: String? = null
            for (message in items) if (message.kind == "user" && message.at != null) {
                val day = botTime(message.at, now, day = true)
                if (day != previous) put(message.id, day)
                previous = day
            }
        }
    }
    // A run the reader opened or closed stays so; otherwise only the last one opens, while it works.
    var toggled by remember(key) { mutableStateOf(mapOf<String, Boolean>()) }
    val list = rememberLazyListState()
    val scope = rememberCoroutineScope()
    // The item that was first before an earlier page came in, and how far down the screen it
    // stood: it stays there once the page is in.
    var anchor by remember(key) { mutableStateOf<Pair<String, Int>?>(null) }
    // Where the reader is: kept at the latest only while they're there (TranscriptPlace).
    val rows = remember(blocks) {
        blocks.map { b ->
            when (b) {
                is Block.One -> TranscriptRow(b.id, listOf(ThreadStore.mark(b.item)))
                is Block.Steps -> TranscriptRow(b.id, b.items.map(ThreadStore::mark))
            }
        }
    }
    val place = rememberTranscriptPlace(key, list, state.store.loaded, rows, lead = if (state.store.more) 1 else 0) {
        // The store's count too: the list may not have laid the newest items out yet.
        val now = model.thread(key).value.store
        maxOf(list.layoutInfo.totalItemsCount, Block.build(now.items).size + if (now.more) 1 else 0) - 1
    }
    // The top reached: the page before, kept in place under the reader.
    LaunchedEffect(list, key) {
        snapshotFlow { place.ready && list.firstVisibleItemIndex == 0 && list.layoutInfo.totalItemsCount > 0 }
            .collect { top ->
                val now = model.thread(key).value
                if (top && now.store.more && !now.loadingEarlier) {
                    val first = now.store.items.firstOrNull { !it.isPendingRequest }?.id ?: return@collect
                    val at = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == blockOf(blocks, first) }?.offset ?: 0
                    if (model.loadEarlier(key)) anchor = first to at
                }
            }
    }
    // The page is in, dropped or refused: the anchor goes back where it stood, then goes.
    LaunchedEffect(items.firstOrNull()?.id, state.loadingEarlier) {
        val (id, at) = anchor ?: return@LaunchedEffect
        if (state.loadingEarlier) return@LaunchedEffect
        anchor = null
        // An earlier page can join the anchor's run of steps: the run is found by what it holds.
        val held = blockOf(blocks, id) ?: return@LaunchedEffect
        val i = blocks.indexOfFirst { it.id == held }
        if (i <= 0) return@LaunchedEffect
        val index = i + if (state.store.more) 1 else 0
        place.moving {
            list.scrollToItem(index)
            val now = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == held }?.offset ?: return@moving
            list.scrollBy((now - at).toFloat())
        }
    }

    // This thread's computer may not be the one the list's bar reads.
    val plans by model.usages.held.collectAsStateWithLifecycle()
    LaunchedEffect(host?.hostId, host?.connected) {
        if (host?.connected == true && plans[host.hostId]?.reply == null) model.usages.load(host.hostId, quiet = true)
    }
    // Deleted from here: back to the list, unless the reader has left already.
    val here = remember(key) { booleanArrayOf(true) }
    DisposableEffect(key) { onDispose { here[0] = false } }

    // The composer.
    val working = row?.thread?.runState == RunState.WORKING
    // What it holds: the words typed, and the words of answers quoted ahead of them.
    var composed by remember(key) { mutableStateOf(ComposerDraft.of(model.draft(key))) }
    fun compose(draft: ComposerDraft, secret: Boolean = false) {
        composed = draft
        model.keepDraft(key, draft.unsent, secret = secret)
    }
    var picked by remember(key) { mutableStateOf<String?>(null) }
    var busy by remember(key) { mutableStateOf(false) }
    // Who to consult with the next message: kept on the phone, cleared once it goes.
    var consult by remember(key) { mutableStateOf(Consult()) }
    var consultOpen by remember(key) { mutableStateOf(false) }
    // Photos, videos and files to send with it.
    val attached = remember(key) { model.attachments(key) }
    // The draft changed behind this screen (a message with files went, or one came back): shown as it is.
    LaunchedEffect(key) { model.draftResets.collect { if (it == key) composed = ComposerDraft.of(model.draft(key)) } }
    // What's attached changed: a message that waits for its computer isn't the one that was to go.
    LaunchedEffect(key) { snapshotFlow { attached.photos.map { it.id } + attached.files.map { it.id } }.collect { model.held.edited(key) } }
    val holding by model.held.all.collectAsStateWithLifecycle()
    // The messages' images, from a computer that sends them.
    val pictures = remember(key, serves("attachment")) {
        if (serves("attachment")) MessagePictures { item, index, px, long -> model.attachment(key, item, index, px, long) } else null
    }
    val mode = ComposerRules.mode(working, picked, model.followUp.collectAsStateWithLifecycle().value.name)
    // `/side` and the menu open a side chat beside this thread, where its computer serves them and
    // it isn't one itself: beside a sub-agent too.
    val offersSide = side == null && serves("side_chat")
    var sideAsk by remember(key) { mutableStateOf<String?>(null) }
    // The `/` picker: the thread's commands that match what's typed after the slash, asked for
    // afresh each time a slash starts the message (the agent's may have changed).
    val commands by model.commands.collectAsStateWithLifecycle()
    val query = CommandRules.query(composed.words)
    LaunchedEffect(key, query != null) { if (query != null) model.loadCommands(key) }
    val listed = commands[key].orEmpty().let { if (offersSide) SideCommand.adding(it) else it }
    val picks = query?.let { CommandRules.matches(listed, it) }.orEmpty()
    var previewing by remember(key) { mutableStateOf(false) }
    // The Compact chip dismissed: until the thread is next active (its `last_active` then).
    var compactDismissed by rememberSaveable(key) { mutableStateOf<Long?>(null) }
    // In a sheet the bar starts at the sheet's top, not under the status bar.
    val statusTop = if (side != null) 0.dp else WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    // A message taken back to edit brings the keyboard up.
    var focusRequest by remember(key) { mutableStateOf(0) }
    // An undo, retry or rewind waiting to be confirmed.
    var confirming by remember(key) { mutableStateOf<Confirmation?>(null) }
    val clipboard = LocalClipboardManager.current
    // The latest turn and message have their actions out; a turn running holds back those that need the computer idle.
    val ends = remember(blocks, working) { TurnRows.ends(blocks, open = working).toSet() }
    val lastTurn = blocks.lastOrNull { it.id in ends }?.id
    val lastUser = blocks.lastOrNull { TurnRows.isPrompt(it) }?.id
    // The latest turn restated what it was asked: under it, "Is that what you meant?".
    val goAhead = remember(blocks, lastTurn, working) { if (working) null else lastTurn?.let { RestateCheck.goAhead(blocks, it) } }
    // A turn that failed for want of a sign-in: its button is under the transcript, and says where in place of the error's last line.
    val signIn = row?.thread?.offeredSignIn(host?.features.orEmpty())
    val signing = remember(key, signIn) { TurnSignInAsk() }
    val lastBlock = blocks.lastOrNull()?.id
    fun shown(b: Block.One): Item =
        if (signIn != null && b.id == lastBlock && b.item.kind == "error") b.item.copy(text = signIn.without(b.item.text.orEmpty())) else b.item
    val retryModels = row?.thread?.let { t ->
        ui.agents[row.hostId].orEmpty().firstOrNull { it.key == t.agent.key }
            .let { a -> TurnRows.retryModels(a?.models.orEmpty(), t.model, a?.default_model, t.agent.key) }
    }.orEmpty()
    // The answer opened to select from, and whether that's to quote it. A bot's chat opens it from a held answer's menu, as on the iPhone.
    var selecting by remember(key) { mutableStateOf<Pair<String, Boolean>?>(null) }
    val select: ((String) -> Unit)? = if (chatBot == null) ({ selecting = it to false }) else null
    fun perform(action: RowAction) {
        when (action) {
            is RowAction.Copy -> {
                clipboard.setText(AnnotatedString(action.text))
                // Android 13 on shows its own notice for what was copied.
                if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) model.notice("Copied")
            }
            is RowAction.SelectResponse -> selecting = TurnRows.responseText(state.store.items, action.end).ifEmpty { null }?.let { it to false }
            is RowAction.Quote -> selecting = action.text to true
            is RowAction.QuoteResponse -> {
                val words = TurnRows.responseText(state.store.items, action.end)
                if (words.isEmpty()) model.notice("Nothing to quote in this turn") else selecting = words to true
            }
            is RowAction.CopyResponse -> {
                val words = TurnRows.responseText(state.store.items, action.end)
                if (words.isEmpty()) model.notice("Nothing to copy in this turn") else {
                    clipboard.setText(AnnotatedString(words))
                    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) model.notice("Copied the response")
                }
            }
            is RowAction.Undo -> confirming = Confirmation("undo", action.end)
            is RowAction.Retry -> confirming = Confirmation("retry", action.end, action.model)
            is RowAction.Rewind -> confirming = Confirmation("rewind", action.user, edit = action.edit)
            is RowAction.Fork -> model.turnAction(key, action.item, "fork") { _, forked -> forked?.let(onOpen) }
            is RowAction.GoAhead -> scope.launch {
                model.send(key, action.text, null)?.let { model.show(it.substringBefore(" What you typed"), error = true) }
            }
            RowAction.Correct -> focusRequest++
        }
    }

    val c = Trek.colors
    val under by remember { derivedStateOf { list.canScrollBackward } }
    // An answer's pictures come from the thread's computer.
    val media = remember(row?.hostId, row?.thread?.id, host?.features) {
        row?.let { r -> ThreadMedia.of(model, r.hostId, r.thread.id, host?.features.orEmpty()) }
    }
    ProvideThreadMedia(media) {
    BoxWithConstraints(Modifier.fillMaxSize().background(c.window).imePadding()) {
        ArtBackdrop(ArtSurface.THREAD)
        // The requests may take all the room under the bar but a strip of transcript, as on the
        // iPhone; past that they scroll.
        val cardsMax = (maxHeight - statusTop - BarHeight - 64.dp - ComposerRoom)
            .coerceAtLeast(140.dp)
        val cardsScroll = rememberScrollState()
        Column(Modifier.fillMaxSize()) {
            Box(Modifier.weight(1f).fillMaxWidth()) {
                when {
                    state.error != null && !state.store.loaded -> CouldNotLoad(state.error.orEmpty()) { model.retryLoad(key) }
                    !state.store.loaded -> CircularProgressIndicator(Modifier.align(Alignment.Center).size(28.dp), color = c.muted, strokeWidth = 2.5.dp)
                    else -> LazyColumn(
                        Modifier.fillMaxSize().testTag("transcript"), state = list,
                        contentPadding = PaddingValues(
                            start = 20.dp, end = 20.dp, bottom = 16.dp,
                            top = statusTop + BarHeight + 12.dp +
                                if (botHeader != null) 52.dp else if (strip) 42.dp else 0.dp,
                        ),
                        verticalArrangement = Arrangement.spacedBy(18.dp),
                    ) {
                        if (state.store.more) item(key = "earlier") {
                            Row(
                                Modifier.fillMaxWidth().padding(vertical = 4.dp).testTag("earlier"),
                                horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically,
                            ) {
                                if (state.loadingEarlier) {
                                    CircularProgressIndicator(Modifier.size(13.dp), strokeWidth = 1.5.dp, color = c.muted)
                                    Spacer(Modifier.width(8.dp))
                                }
                                Text(
                                    if (state.loadingEarlier) "Loading earlier messages…" else "Earlier messages",
                                    style = TrekType.footnote, color = c.muted,
                                )
                            }
                        }
                        val parent = row?.thread?.started_by ?: row?.thread?.continued_from
                        if (parent != null && blocks.none { it is Block.One && it.item.kind == "thread_link" && it.item.thread_id == parent }) {
                            item(key = "lineage") {
                                LinkedRow(model, key, Item("origin", kind = "thread_link", thread_id = parent,
                                    link = if (row?.thread?.started_by != null) "started_by" else "continued_from"), onOpen)
                            }
                        }
                        val lastRun = blocks.lastOrNull { it is Block.Steps }?.id
                        items(blocks, key = { it.id }) { b ->
                            chatDays[b.id]?.let { day ->
                                Text(day, Modifier.fillMaxWidth().padding(bottom = 12.dp), style = TrekType.caption,
                                    color = c.muted, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
                            }
                            when (b) {
                                is Block.Steps -> StepsRow(
                                    b, output = { ToolOutputRest(model, key, it) }, open = toggled[b.id] ?: (working && b.id == lastRun),
                                    onToggle = { toggled = toggled + (b.id to !(toggled[b.id] ?: (working && b.id == lastRun))) },
                                )
                                is Block.One -> when {
                                    b.item.kind == "thread_link" -> LinkedRow(model, key, b.item, onOpen)
                                    b.item.kind == "user" && TurnRows.isWake(b.item.text) -> WakeRow(b.item.text.orEmpty())
                                    b.item.sub_agent != null -> SubAgentRow(b.item, onOpen = opener(b.item.sub_agent, null, b.item.call_id))
                                    b.item.kind == "changes" -> ChangesCard(
                                        b.item.files.orEmpty(), row?.thread?.project?.takeIf { !it.isNone }?.name,
                                        // In the card's order: by folder.
                                        onOpen = { path ->
                                            val files = b.item.files.orEmpty().groupBy { it.path.substringBeforeLast('/', "") }.toSortedMap().values.flatten()
                                            diff = Triple(files, path, b.item.id.takeIf { serves("turn_diff") })
                                        },
                                    )
                                    b.item.kind == "card" && b.item.card != null -> TranscriptCard(model, key, b.item.card)
                                    // A message, with when it was sent and what can be done with it under it.
                                    b.item.kind == "user" -> Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                        CompositionLocalProvider(LocalMessagePictures provides pictures) { TranscriptItem(b.item) }
                                        val parts = remember(b.item.text) { MessageText.of(b.item.text.orEmpty()) }
                                        // Trek waking the agent with what came back has nothing to act on.
                                        if (!TurnRows.isWake(b.item.text)) MessageNotes(parts, ui.agents[row?.hostId].orEmpty())
                                        if (chatBot != null) b.item.at?.let { Text(botClock(it), color = c.muted, style = TrekType.caption) }
                                        else if (!TurnRows.isWake(b.item.text)) MessageActions(
                                            b.item.id, parts.copied, b.item.at, latest = b.id == lastUser, busy = working,
                                            aside = b.item.aside == true, act = ::perform,
                                        )
                                    }
                                    // The turn's footer: copy, when and how long, then undo, retry and fork.
                                    b.item.kind == "turn_end" -> Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                        if (chatBot != null) b.item.at?.let { BotAnswered(botClock(it), b.id, ::perform) }
                                        else TurnActions(
                                            b.id, b.item.took_secs, b.item.at, latest = b.id == lastTurn, busy = working, models = retryModels, act = ::perform,
                                        )
                                        if (b.id == lastTurn && goAhead != null) {
                                            RestateCheckRow(yes = { perform(RowAction.GoAhead(goAhead)) }, no = { perform(RowAction.Correct) })
                                        }
                                    }
                                    // A turn that stopped with an error, a limit or a notice: its actions go under it.
                                    b.id in ends -> Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                        TranscriptItem(shown(b), select)
                                        TurnActions(b.id, null, null, latest = b.id == lastTurn, busy = working, models = retryModels, act = ::perform)
                                    }
                                    chatBot != null && b.item.kind == "assistant" -> BotAnswer(b.item.text.orEmpty(), ::perform) {
                                        CompositionLocalProvider(LocalMessagePictures provides pictures) { TranscriptItem(b.item) }
                                    }
                                    else -> CompositionLocalProvider(LocalMessagePictures provides pictures) { TranscriptItem(shown(b), select) }
                                }
                            }
                        }
                        // While the agent works, or its sub-agents do: who's at it, and on what.
                        row?.let { r ->
                            val t = r.thread
                            if (working || t.runningSubAgents.isNotEmpty()) item(key = "working") {
                                val opens = serves("sub_agents")
                                if (chatBot != null && t.runningSubAgents.isEmpty()) {
                                    dev.trek.mobile.ui.integrations.BotLine(chatBot, System.currentTimeMillis())
                                } else WorkingFooter(
                                    t, working,
                                    onOpen = { s -> opener(s.asLink(), s.thread_id, s.call_id, orSheet = true)?.invoke() },
                                    opens = { s -> opener(s.asLink(), s.thread_id, s.call_id, orSheet = true) != null },
                                    onStop = if (opens) { s ->
                                        s.thread_id?.let { kid -> scope.launch { model.interrupt("${r.hostId}:$kid")?.let(model::notice) } }
                                    } else null,
                                )
                            }
                            if (signIn != null) item(key = "sign-in") {
                                TurnSignInRow(signIn, host?.name ?: "your computer", signing) {
                                    model.later { signing.ask { model.tell(r.hostId, HomeMessage.AgentSignIn(signIn.agent)) } }
                                }
                            }
                        }
                    }
                }
                // It springs in from a little smaller, as on the iPhone; it only fades with fewer animations.
                val still = reduceMotion()
                androidx.compose.animation.AnimatedVisibility(
                    place.ready && !place.following && list.canScrollForward,
                    Modifier.align(Alignment.BottomEnd).padding(end = 14.dp, bottom = 12.dp),
                    enter = if (still) androidx.compose.animation.fadeIn() else androidx.compose.animation.scaleIn(spring(0.7f, 400f), initialScale = 0.6f) + androidx.compose.animation.fadeIn(),
                    exit = if (still) androidx.compose.animation.fadeOut() else androidx.compose.animation.scaleOut(targetScale = 0.6f) + androidx.compose.animation.fadeOut(),
                ) {
                    LatestButton(Modifier, onClick = { scope.launch { place.jump() } })
                }
            }
            // The foot: the requests, what's queued, the composer. The transcript fades out under it;
            // the gesture bar's inset sits outside the requests' scroll, so a tall card scrolls above
            // it, never under it.
            Column(
                Modifier.fillMaxWidth()
                    .background(Brush.verticalGradient(0f to c.window.copy(alpha = 0f), 0.06f to c.window))
                    .navigationBarsPadding()
                    .padding(start = 14.dp, end = 14.dp, top = 8.dp, bottom = 6.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                val asking = pending.isNotEmpty() || upSecret != null || upServer != null
                if (asking) {
                    Column(
                        Modifier.fillMaxWidth().heightIn(max = cardsMax)
                            // A cut edge fades while there's more that way, so it reads as "scroll".
                            .fadeEdges(cardsScroll.canScrollBackward, cardsScroll.canScrollForward)
                            .verticalScroll(cardsScroll)
                            .padding(top = 4.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        var asked = false
                        // A sub-agent's requests: whose they are, and the way into its thread, over them.
                        if (kidAsks && kidKey != null) {
                            asked = true
                            SubAgentAskLine(kidRow, onOpen = if (serves("sub_agents")) { { onOpen(kidKey) } } else null)
                        }
                        val machine = host?.name ?: "your computer"
                        val connected = host?.state is ConnectionState.Connected
                        upServer?.let { ask ->
                            key(askOwner, "server", ask.request_id) {
                                ServerAskCard(ask, machine, connected) { given, done ->
                                    model.answerServer(askOwner, ask, given, done)
                                }
                            }
                        }
                        upSecret?.let { ask ->
                            key(askOwner, "secret", ask.request_id) {
                                SecretCard(
                                    ask, askAgent, machine, connected,
                                    served = ask.request_id.isNotEmpty() && serves("secret_answer"),
                                    encrypted = row?.hostId?.let(model::takesSecrets) == true,
                                    answer = { value, done -> model.answerSecret(askOwner, ask, value, done) },
                                    stop = { scope.launch { model.interrupt(askOwner)?.let(model::notice) } },
                                    pairAgain = { model.notice("Pair again from Settings to encrypt the link to $machine.") },
                                )
                            }
                        }
                        for ((p, owner, who) in pending) {
                            // A sub-agent's requests: whose they are, and the way into its thread, over them.
                            if (owner == kidKey && !asked) {
                                asked = true
                                SubAgentAskLine(model.row(owner)?.thread, onOpen = if (serves("sub_agents")) { { onOpen(owner) } } else null)
                            }
                            // Keyed by request: a card's state (busy, a tap under way) never passes to the next one.
                            key(owner, p.id) {
                                RequestCard(
                                    p, who, host?.sessionApprovals,
                                    answer = { r, done -> model.answerLater(owner, p.request_id.orEmpty(), r, done) },
                                    onNotice = model::notice,
                                    arm = armKey,
                                    rulesServed = serves("rules"), phoneRules = host?.phoneRules, aboutServed = serves(Feature.APPROVAL_ABOUT),
                                    alwaysAllow = { pattern, done -> model.alwaysAllow(owner, p.request_id.orEmpty(), pattern, done) },
                                )
                            }
                        }
                    }
                }
                // What the agent left running in the background, turn or no turn.
                row?.thread?.let { t ->
                    BackgroundStrip(
                        t.backgroundWork, served = serves("background") && !t.background_tasks.isNullOrEmpty(), agentName = agent,
                        onStop = { model.stopBackground(key, it.id) },
                        readOutput = { model.backgroundOutput(key, it.id) },
                        onList = { workOpen = true },
                    )
                }
                // The newest card's chip, as the computer's composer has it; it waits while a request is pinned here.
                if (!asking) CardChipRow(model, key, state.store.items, row?.thread)
                // A large idle thread whose prompt cache has gone: the computer's Compact chip.
                val offer = row?.thread?.compact_offer
                if (row != null && offer != null && serves("compact_offer") && !asking && !working) {
                    // The cache goes while the page is open: looked at again every 15 s.
                    val now by produceState(System.currentTimeMillis()) { while (true) { delay(15_000); value = System.currentTimeMillis() } }
                    if (offer.shows(now, compactDismissed)) Row(Modifier.fillMaxWidth()) {
                        CompactChip(offer, onCompact = { model.actions.compact(row) }, onDismiss = { compactDismissed = offer.last_active })
                    }
                }
                SteersStrip(row?.thread?.steers.orEmpty()) { model.readNow(key, it) }
                if (serves("queue_action")) QueuedStrip(
                    row?.thread?.queued.orEmpty(), canSendNow = serves("queue_send"),
                    onSendNow = { i, q -> model.queueSend(key, i, q) },
                    onEdit = { i, q, words -> model.queueAction(key, i, q, edit = words) },
                    onDontSend = { i, q ->
                        model.queueAction(key, i, q) { taken ->
                            compose(composed.adding(taken))
                            focusRequest++
                        }
                    },
                )
                // What stopped it, in the computer's order: the network, a limit or a closed Trek, failing checks.
                if (row != null) OfflineBar(model, row)
                if (row != null && !asking && !working) PauseNotice(model, row)
                if (row != null && !asking && serves(Feature.FAILED_CHECKS)) ChecksBar(model, row)
                // Another agent picked: the move waits for the next message, as on the computer.
                val switchRow = row?.thread
                val switching = switchRow?.pending_switch
                if (switchRow != null && switching != null && serves("switch_preview")) SwitchBar(
                    switchRow, switching, onStay = { model.stayOnAgent(key) }, onPreview = { previewing = true },
                )
                if (row != null) MuseHourBar(model, row)
                val agents = ui.agents[row?.hostId].orEmpty()
                val canConsult = host?.features?.contains("consult") == true
                if (picks.isNotEmpty()) {
                    CommandPicker(picks, onPick = { cmd ->
                        compose(composed.copy(words = "/${cmd.name} "))
                    })
                } else {
                    if (row?.thread?.shares_folder == true) FolderSharedLine()
                    if (canConsult) ConsultLine(agents, consult) { consult = consult.copy(with = emptyList()) }
                    model.phone?.takeIf { host?.isPhone == true && row?.thread?.pause == null }?.let { p ->
                        val plan by p.accounts.state.collectAsStateWithLifecycle()
                        val agent = row?.thread?.agent?.key
                        if (agent != null && plan.of(agent)?.ready == true) ChatGPTPlanRow(p, agent, Modifier.padding(horizontal = 6.dp))
                    }
                    if (botHeader == null) row?.let { r ->
                        ThreadChips(
                            r.thread, agents, fullAccessAllowed = r.hostId in ui.fullAccess, canConsult = canConsult,
                            consulting = consult.with.isNotEmpty(), onConsult = { consultOpen = true },
                            onPrefs = { model.setPrefs(key, it) }, onNotice = model::notice, onPhone = host?.isPhone == true,
                            servesFast = serves(Feature.FAST),
                        )
                    }
                }
                // Sends what's in the box, as it is when it runs: at the tap, or once a computer that
                // was asleep is back.
                fun deliver() {
                    val unsent = composed.unsent.trim()
                    val typed = composed.words.trim()
                    val quotes = composed.quotes
                    val photos = attached.photos.toList()
                    val files = attached.files.toList()
                    val mode = ComposerRules.mode(model.row(key)?.thread?.runState == RunState.WORKING, picked, model.followUp.value.name)
                    // Quotes say enough by themselves; attachments alone get a line of their own.
                    val said = if (typed.isNotEmpty() || (photos.isEmpty() && files.isEmpty())) typed
                        else Uploads.caption(photos.size, files.count { it.video }, files.count { !it.video })
                    val words = Quote.prepend(quotes, said)
                    val asking = consult.takeIf { it.with.isNotEmpty() && host?.features?.contains("consult") == true }
                    // Sent while at the latest: the message joins the end and the reader with it,
                    // as following does. Sent from further up: the reader keeps their place.
                    if (files.isEmpty()) {
                        compose(ComposerDraft())
                        attached.photos.clear()
                        busy = true
                        // Sent from the app's own scope: a message that doesn't go comes back in
                        // the draft, ahead of anything typed since, and its photos with it, even
                        // if this screen went.
                        model.sendLater(key, words, mode, asking, photos) { failed ->
                            if (failed != null) composed = ComposerDraft.of(model.draft(key))
                            else if (asking != null && consult == asking) consult = Consult()
                            scope.launch {
                                // The button turns to Stop as the turn runs: a quick second tap
                                // on Send mustn't stop it.
                                if (failed == null) delay(500)
                                busy = false
                            }
                        }
                    } else {
                        // Videos and files go up first, a piece at a time; the message waits as it
                        // is, and stays in the composer if they, or it, don't go.
                        model.sendWithFiles(key, words, unsent, mode, asking, photos, files) { failed ->
                            if (failed == null && asking != null && consult == asking) consult = Consult()
                        }
                    }
                }
                val waits = holding[key]
                QuoteStrip(composed.quotes) { i -> compose(composed.copy(quotes = composed.quotes.filterIndexed { at, _ -> at != i }), secret = secret) }
                Composer(
                    text = composed.words,
                    onText = { compose(composed.copy(words = it), secret = secret) },
                    placeholder = "Message ${row?.thread?.agent?.name?.ifEmpty { null } ?: "the agent"}",
                    working = working,
                    mode = mode ?: "steer",
                    onMode = { picked = it },
                    busy = busy || row == null,
                    attached = attached,
                    uploads = serves("uploads"),
                    onNotice = model::notice,
                    onSend = send@{
                        // Words can't go while a secret is asked for: they may be the secret,
                        // typed in the wrong place. They stay here.
                        upSecret?.let { ask ->
                            val takes = ask.request_id.isNotEmpty() && serves("secret_answer")
                            model.notice(if (takes) SecretWords.IN_CARD else SecretWords.noMessage(ask.name, askAgent))
                            return@send
                        }
                        row?.let { r -> model.beforeSharing(r.hostId, r.thread.agent) {
                        val typed = composed.words.trim()
                        val quotes = composed.quotes
                        val photos = attached.photos.toList()
                        val files = attached.files.toList()
                        // `/side`: the side chat's sheet opens over the thread, with what followed the
                        // command as the first thing asked there. Nothing goes to this thread's agent.
                        val aside = if (offersSide) composed.aside(model.asides[key]) else null
                        if (aside != null) {
                            // (One that came back leaves what else is here, attachments too.)
                            if (!aside.cameBack && (photos.isNotEmpty() || files.isNotEmpty())) {
                                model.notice("A side chat takes words only. Take the attachments off, then send /side again.")
                                return@beforeSharing
                            }
                            model.asides.remove(key)
                            compose(aside.left)
                            // What was quoted here goes along: it's what the question is about.
                            sideAsk = aside.question
                            return@beforeSharing
                        }
                        // With a quote ahead of it a command would go to the agent as words.
                        if (quotes.isNotEmpty() && SlashCommand.starts(typed, listed)) {
                            model.notice(SlashCommand.NOT_QUOTED)
                            return@beforeSharing
                        }
                        // Its computer doesn't answer: the message stays, and the composer says what can be done.
                        if (model.held.canHold(key)) model.held.hold(key, ::deliver) else deliver()
                    } } },
                    onStop = {
                        busy = true
                        scope.launch {
                            model.interrupt(key)?.let(model::notice)
                            busy = false
                        }
                    },
                    focusRequest = focusRequest, quoted = composed.quotes.isNotEmpty(),
                    notice = if (waits == null || host == null) null else ({
                        HeldNotice(
                            waits, host, room = (cardsMax - 140.dp).coerceAtLeast(140.dp),
                            onWake = { model.wake(host.hostId) }.takeIf { ui.canWakeHeld(host) },
                            onTryNow = { model.tryNow(host.hostId) }, onKeep = { model.held.drop(key) },
                        )
                    }),
                )
            }
        }
        val gitUi by model.git.ui.collectAsStateWithLifecycle()
        val gitThread = t?.takeIf { model.git.offers(key, it, gitUi) }
        if (botHeader != null) botHeader() else TopGround(
            under = under, title = null, showTitle = false, art = ArtSurface.THREAD, below = if (strip) 40.dp else 0.dp,
            leading = {
                if (side != null) GlassCircle(R.drawable.ic_xmark, "Done", side.close, Modifier.testTag("side-close"))
                else GlassCircle(R.drawable.ic_chevron_left, "Back", onBack, Modifier.testTag("back"))
            },
            middleTitle = t?.title?.ifEmpty { "New thread" } ?: "Thread",
            middleSubtitle = when {
                side != null -> listOfNotNull("Side chat", t?.model_label).joinToString(" · ")
                t?.parent_id != null -> listOfNotNull("Sub-agent", t.model_label).joinToString(" · ")
                // A thread in no project says so, as the iPhone's does ("No project").
                else -> listOfNotNull(t?.project?.name?.ifEmpty { null }, t?.branch).joinToString(" · ")
            }.ifEmpty { null },
            trailing = {
                // In its sheet: another side chat started. Beside a thread: Git, and its menu.
                if (side != null) GlassCircle(TrekSymbol.newThread, "New side chat", side.startNew, Modifier.testTag("side-new"))
                else {
                    if (gitThread != null) GitButton(gitThread.git?.changed ?: 0, onClick = { gitOpen = true })
                    // Apart, as the iPhone's fixed spacer keeps them: 12 between.
                    if (gitThread != null && row != null) Spacer(Modifier.width(4.dp))
                    row?.let {
                        val plan = plans[it.hostId]?.reply?.providers?.firstOrNull { p -> p.agent.key == it.thread.agent.key }
                        ThreadMenuButton(
                            it, model.actions, plan, onUsage = { usageOpen = true }, onSide = if (offersSide) ({ sideAsk = "" }) else null,
                            onGone = { if (here[0]) onBack() },
                        )
                    }
                }
            },
        )
        // Under the bar: how full the context is and what it costs, and who's at work for it.
        var costOpen by remember(key) { mutableStateOf(false) }
        if (t != null && botHeader == null) StatusStrip(
            t, earlier.size, onCost = { costOpen = true }, onWork = { workOpen = true },
            Modifier.align(Alignment.TopStart)
                .padding(top = statusTop + BarHeight + 6.dp)
                .padding(horizontal = 14.dp),
        )
        if (usageOpen) UsageSheet(model, row?.hostId) { usageOpen = false }
        if (costOpen) ContextSheet(
            t?.context, t?.cost,
            parts = if (row != null && serves(Feature.CONTEXT_CARD)) ({ ContextBreakdown(model, row) }) else null,
            onDismiss = { costOpen = false },
        )
        if (workOpen && t != null) AtWorkSheet(
            t, earlier,
            opens = { s -> opener(s.asLink(), s.thread_id, s.call_id, orSheet = true) != null },
            onOpen = { s -> opener(s.asLink(), s.thread_id, s.call_id, orSheet = true)?.invoke() },
            onDismiss = { workOpen = false },
            onStop = if (serves("sub_agents")) { s ->
                s.thread_id?.let { kid -> scope.launch { model.interrupt("${row?.hostId}:$kid")?.let(model::notice) } }
            } else null,
        )
        Toasts(snack)
        sheet?.let { t -> SubAgentSheet(model, t, onDismiss = { sheet = null }) }
        if (gitOpen) GitSheet(model, key, onDismiss = { gitOpen = false })
        diff?.let { (files, path, turn) -> DiffSheet(model, key, files, path, turn = turn, onDismiss = { diff = null }) }
        sideAsk?.let { q -> SideChatSheet(model, key, q, onDismiss = { sideAsk = null }) }
        selecting?.let { (answer, quotes) ->
            // What the words went for, done once the sheet is down: a question typed, or models picked.
            var next by remember { mutableStateOf<(() -> Unit)?>(null) }
            fun quote(q: Quote, then: () -> Unit): Boolean {
                val more = composed.quoting(q) ?: return false
                compose(more, secret = secret)
                next = then
                return true
            }
            SelectAnswerSheet(
                answer, quotes,
                onQuote = { q -> quote(q) { focusRequest++ } },
                // Whoever is picked already stays picked.
                onConsult = if (chatBot == null && host?.consults(ui.agents[host.hostId].orEmpty()) == true) ({ q -> quote(q) { consultOpen = true } }) else null,
                onDismiss = { selecting = null; next?.invoke() },
            )
        }
        if (consultOpen) ConsultSheet(ui.agents[row?.hostId].orEmpty(), consult, { consult = it }, onDismiss = { consultOpen = false })
        if (previewing) SwitchPreviewSheet(model, key, onDismiss = { previewing = false })
        confirming?.let { c ->
            ConfirmTurn(
                c, previews = serves("turn_preview"), agentName = agent,
                preview = { model.turnPreview(key, c.item, c.action) },
                run = { restore ->
                    model.turnAction(key, c.item, c.action, c.model?.id, restore) { taken, _ ->
                        if (taken != null) {
                            model.asides.remove(key)
                            compose(ComposerDraft.of(taken))
                        }
                        if (c.edit) focusRequest++
                    }
                },
                onDismiss = { confirming = null },
            )
        }
    }
    }
}

/** The composer's height and the space over it, which the requests leave room for. */
private val ComposerRoom = 44.dp + 24.dp + 36.dp

/** Back to the newest message, once the reader has scrolled up: a small round button, as on the iPhone. */
@Composable
private fun LatestButton(modifier: Modifier, onClick: () -> Unit) {
    val c = Trek.colors
    val source = remember { MutableInteractionSource() }
    Box(
        // A 40 dp glass circle, as the iPhone's.
        modifier.size(40.dp).pressable(source, small = true).glass(CircleShape)
            .clickable(source, indication = null, role = Role.Button, onClick = onClick)
            .semantics { contentDescription = "Jump to the latest" }
            .testTag("latest"),
        contentAlignment = Alignment.Center,
    ) {
        Icon(painterResource(R.drawable.ic_arrow_down), null, tint = c.text.copy(alpha = 0.85f), modifier = Modifier.size(sym(15f)))
    }
}

/** One transcript item, as Trek on iPhone draws it. [onSelect]: an answer, held, opens to select part of it. */
@Composable
fun TranscriptItem(item: Item, onSelect: ((String) -> Unit)? = null) {
    val c = Trek.colors
    when (item.kind) {
        "user" -> UserMessage(item)
        "assistant" -> Markdown(
            item.text.orEmpty(), if (onSelect != null) Modifier.holdToSelect { onSelect(item.text.orEmpty()) }.testTag("answer") else Modifier,
            live = item.streaming == true,
        )
        "tool" -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
            Icon(painterResource(TrekSymbol.command), null, tint = c.muted, modifier = Modifier.size(sym(13f)))
            Text(
                listOfNotNull(item.title, item.detail?.ifEmpty { null }).joinToString(" "),
                style = TrekType.mono(13f), color = c.text.copy(alpha = 0.85f), maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
        }
        "approval", "question", "plan" -> Line(requestIcon(item), requestLine(item), c.muted)
        // A notice's marks read as on the Mac: "**Compacted**" comes with its asterisks.
        "notice" -> Line(TrekSymbol.about, item.text.orEmpty(), c.muted, marked = true)
        "handoff" -> Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
            val agents = mapOf("Claude Code" to "claude-code", "Codex" to "codex")
            val from = agents[item.from]
            val to = agents[item.to]
            if (from != null && to != null) {
                AgentLogo(from, 14.dp)
                Text("→", style = TrekType.footnote, color = c.muted)
                AgentLogo(to, 14.dp)
            }
            Text(item.text ?: "Handed over from ${item.from} to ${item.to}", style = TrekType.subheadline, color = c.muted)
        }
        "limit" -> Column {
            Line(TrekSymbol.usage, item.text.orEmpty(), c.caution)
            item.resets_at?.let { at ->
                val left = (at - rememberNow()) / 1000
                if (left > 0) Text("Resets " + dev.trek.mobile.model.Clock.duration(left), Modifier.padding(start = 24.dp),
                    style = TrekType.footnote, color = c.caution)
            }
        }
        "error" -> Row(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(c.failed.copy(alpha = 0.08f)).padding(12.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Icon(painterResource(TrekSymbol.warning), null, tint = c.failed, modifier = Modifier.padding(top = 1.dp).size(sym(15f)))
            Text(item.text.orEmpty(), style = TrekType.subheadline, color = c.failed)
        }
        "turn_end", "reasoning", "changes", "card", "thread_link" -> Unit
        else -> Line(TrekSymbol.update, "Update Trek on this phone to see this", c.muted.copy(alpha = 0.8f))
    }
}

/** A quiet line in the transcript: a mark and words. */
@Composable
private fun Line(icon: Int, text: String, color: androidx.compose.ui.graphics.Color, marked: Boolean = false) {
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Icon(painterResource(icon), null, tint = color, modifier = Modifier.padding(top = 1.dp).size(sym(15f)))
        if (marked) InlineMarkdown(text, TrekType.subheadline, color) else Text(text, style = TrekType.subheadline, color = color)
    }
}

/** An answered request's mark, as the iPhone's `ResolvedRequestRow` picks it. */
internal fun requestIcon(item: Item): Int = when (item.kind) {
    "approval" -> if (item.state == "denied") TrekSymbol.failed else TrekSymbol.done
    "question" -> TrekSymbol.question
    "plan" -> if (item.state == "rejected") TrekSymbol.undo else TrekSymbol.plan
    else -> R.drawable.ic_circle
}

internal fun requestLine(item: Item): String = when (item.kind) {
    "approval" -> "${item.title ?: "Request"}: ${when (item.state) {
        "allowed" -> "allowed"
        "allowed_for_session" -> "allowed for the session"
        "denied" -> "denied"
        else -> "resolved"
    }}"
    "question" -> {
        // A secret answer (a password, a key) is never shown again.
        val secret = item.questions.orEmpty().filter { it.secret }.map { it.question }.toSet()
        "Question: " + (item.answers?.joinToString("; ") { if (it.question in secret) "••••••" else it.answer } ?: "resolved")
    }
    else -> "Plan: " + when (item.state) {
        "approved" -> "approved"
        "rejected" -> "sent back"
        else -> "resolved"
    }
}

/** Fades the content's top and bottom edges out, each only while it's on. */
private fun Modifier.fadeEdges(top: Boolean, bottom: Boolean, fade: Dp = 24.dp): Modifier =
    if (!top && !bottom) this else this
        .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
        .drawWithContent {
            drawContent()
            val h = fade.toPx().coerceAtMost(size.height / 2)
            if (top) drawRect(
                Brush.verticalGradient(listOf(Color.Transparent, Color.Black), startY = 0f, endY = h),
                blendMode = BlendMode.DstIn,
            )
            if (bottom) drawRect(
                Brush.verticalGradient(listOf(Color.Black, Color.Transparent), startY = size.height - h, endY = size.height),
                blendMode = BlendMode.DstIn,
            )
        }

/** The id of the block that holds an item: its own, or its run of steps. */
private fun blockOf(blocks: List<Block>, itemId: String): String? = blocks.firstOrNull { b ->
    when (b) {
        is Block.One -> b.item.id == itemId
        is Block.Steps -> b.items.any { it.id == itemId }
    }
}?.id
