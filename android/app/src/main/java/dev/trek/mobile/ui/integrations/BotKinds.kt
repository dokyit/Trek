package dev.trek.mobile.ui.integrations

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.Clock
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.connected
import dev.trek.mobile.proto.*
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.Places
import dev.trek.mobile.ui.place
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.launch

/** The projects a job can work in: it makes its own copy of a repository. */
internal fun List<ProjectSummary>.repositories(): List<ProjectSummary> = filter { it.is_repo }

/** What this kind's form starts with. */
internal fun BotKind.start(projects: List<ProjectSummary>): BotHire {
    val on = gives.filter { it.on }.map { it.key }
    return BotHire(
        key, name, if (isOwn) "" else blurb, instructions, schedule = schedule, routine = routine, pal = stands,
        projectId = if (needs == BotNeeds.PROJECT) projects.repositories().firstOrNull()?.id else null,
        // One inbox is read, so it's clear which.
        gives = if (needs == BotNeeds.MAIL) on.take(1) else on,
    )
}

/** Why it can't be made yet; null when it can. */
internal fun BotKind.lacks(hire: BotHire, projects: List<ProjectSummary>, computer: String): String? = when {
    missing != null -> missing
    needs == BotNeeds.PROJECT && hire.projectId == null ->
        if (projects.repositories().isEmpty()) "It works in a project that’s a git repository, and $computer has none in Trek." else "Choose the project it works in."
    needs == BotNeeds.UNKNOWN -> "Make this one on $computer."
    else -> null
}

@Composable
private fun Modifier.wholePage() = fillMaxSize().background(Trek.colors.window).statusBarsPadding().navigationBarsPadding().imePadding()

/**
 * New bot, on a computer that serves `bot_setup`: every kind it offers, under what starts each, as
 * New bot there lists them. A tap opens its form, filled in.
 */
@Composable
internal fun BotKindsPage(model: AppModel, nav: Nav, host: HostUi) {
    val id = host.hostId
    val state = model.integrations(id)
    val asked by state.kinds.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    val c = Trek.colors
    // Asked again on the way back: an inbox may have been added there since.
    LaunchedEffect(id, host.connected) { if (host.connected) state.loadKinds() }
    BotFormPage("New bot", nav::pop, Modifier.wholePage()) {
        val kinds = asked.value
        if (kinds == null) {
            BotAsking(host, asked.failure) { scope.launch { state.loadKinds() } }
            return@BotFormPage
        }
        for ((group, listed) in kinds.groups) Column(Modifier.fillMaxWidth().padding(horizontal = 4.dp)) {
            if (group != null) BotHeading(group, Modifier.padding(bottom = 4.dp))
            for (kind in listed) {
                Row(Modifier.fillMaxWidth().testTag("kind-${kind.key}").clickable(role = Role.Button) { nav.push(place(Places.BOT_NEW, id, kind.key)) }
                    .heightIn(min = 60.dp).padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    if (TrekType.scale < 1.35f) { if (kind.isOwn) BotOutline(44, plus = true) else Character(model, id, kind.figure(), 44) }
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(kind.title, style = TrekType.inter(15f, FontWeight.Medium), color = c.text)
                        Text(kind.blurb, style = TrekType.footnote, color = c.muted)
                    }
                    Icon(painterResource(R.drawable.ic_chevron_right), null, Modifier.size(14.dp), tint = c.muted.copy(alpha = .7f))
                }
                BotDivider()
            }
        }
        BotWord("Add one you already have", { nav.push(place(Places.ADD_BOT, id)) }, Modifier.fillMaxWidth(), weight = FontWeight.Medium)
    }
}

/** The character it comes with, as the bot will stand in its chat. */
private fun BotKind.figure() = BotRow("kind-$key", title, "trek", on = true, look = BotLook.forRole(pal))

/** One kind's form, filled in: who it is, what it needs, what it should do, when it runs, and what it may do. */
@Composable
internal fun BotKindForm(model: AppModel, nav: Nav, host: HostUi, key: String) {
    val id = host.hostId
    val state = model.integrations(id)
    val asked by state.kinds.collectAsStateWithLifecycle()
    val bots by state.bots.collectAsStateWithLifecycle()
    val doing by state.doing.collectAsStateWithLifecycle()
    val task = pageId()
    val scope = rememberCoroutineScope()
    LaunchedEffect(id, host.connected) {
        if (!host.connected) return@LaunchedEffect
        if (bots.value == null) state.loadBots()
        if (asked.value == null) state.loadKinds()
    }
    val kind = asked.value?.kinds?.firstOrNull { it.key == key }
    BotFormPage(if (kind == null || kind.isOwn) "New bot" else kind.title, nav::pop, Modifier.wholePage(), busy = doing[task]?.busy == true) {
        if (kind != null) KindFields(model, nav, host, kind, task)
        else if (asked.value == null) BotAsking(host, asked.failure) { scope.launch { state.loadKinds() } }
        else Text("${host.name} doesn’t offer this one any more.", Modifier.fillMaxWidth().padding(vertical = 60.dp),
            style = TrekType.subheadline, color = Trek.colors.muted, textAlign = TextAlign.Center)
    }
}

@Composable
private fun ColumnScope.KindFields(model: AppModel, nav: Nav, host: HostUi, kind: BotKind, task: String) {
    val id = host.hostId
    val state = model.integrations(id)
    val c = Trek.colors
    val ui by model.ui.collectAsStateWithLifecycle()
    val bots by state.bots.collectAsStateWithLifecycle()
    val doing by state.doing.collectAsStateWithLifecycle()
    val projects = ui.projects[id].orEmpty()
    val repositories = projects.repositories()
    val agents = bots.value?.agents.orEmpty()
    val first = remember { kind.start(projects) }
    // The character picked; none: the one it comes with.
    var picked by rememberSaveable { mutableStateOf<Int?>(null) }
    var name by rememberSaveable { mutableStateOf(first.name) }
    var role by rememberSaveable { mutableStateOf(first.role) }
    var instructions by rememberSaveable { mutableStateOf(first.instructions) }
    var routine by rememberSaveable { mutableStateOf(first.routine) }
    var runs by rememberSaveable(stateSaver = RunsSaver) { mutableStateOf(BotRuns.of(first.schedule)) }
    var agent by rememberSaveable { mutableStateOf<String?>(null) }
    var project by rememberSaveable { mutableStateOf(first.projectId) }
    var gives by rememberSaveable { mutableStateOf(first.gives) }
    var people by rememberSaveable { mutableStateOf("") }
    var about by rememberSaveable { mutableStateOf("") }

    // The first one, until another is picked, however late the projects and agents came.
    val works = repositories.firstOrNull { it.id == project } ?: repositories.firstOrNull()
    val runsOn = agents.firstOrNull { it.key == agent } ?: agents.firstOrNull()
    val asks = runs?.kind == BotRuns.Kind.ASKED
    val hire = BotHire(
        kind.key, name.trim(),
        // The computer uses the title for its suggested first questions: kept for an unchanged starter.
        if (!kind.isOwn && role == kind.blurb) kind.title else role.trim(),
        instructions, runsOn?.key, runs?.text ?: kind.schedule,
        // What to do on a run goes only with a schedule, but where the kind came with one: its
        // words without a time say that it was cleared (a Study partner's daily review).
        if (asks && kind.schedule.isEmpty()) "" else routine,
        // Your own is given one no other bot has, unless one is picked.
        picked ?: kind.stands,
        projectId = works?.id?.takeIf { kind.needs == BotNeeds.PROJECT },
        gives = gives.filter { given -> kind.gives.any { it.key == given } },
        people = people.trim(), about = about.trim(),
        picked = picked != null,
    )
    val lacks = kind.lacks(hire, projects, host.name)
    val busy = doing[task]?.busy == true

    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        BotLookPicker(model, id, null, hire.pal) { picked = it }
        Spacer(Modifier.height(4.dp))
        BotWhoField("Name", name, name = true) { name = it }
        BotWhoField("What it’s for, in a few words", role, name = false) { role = it }
    }

    when (kind.needs) {
        BotNeeds.PROJECT -> if (works != null) BotFormPart("Works in") {
            BotChoice(works.name, repositories.map { it.name }, on = repositories.indexOf(works)) { project = repositories[it].id }
        }
        BotNeeds.MAIL -> if (kind.gives.isNotEmpty()) {
            val inbox = kind.gives.firstOrNull { it.key in gives }
            BotFormPart("Inbox", inbox?.note?.ifBlank { null }) {
                BotChoice(inbox?.title ?: "None", listOf("None") + kind.gives.map { it.title }) { gives = if (it == 0) emptyList() else listOf(kind.gives[it - 1].key) }
            }
            BotFormPart("Starts on an email", "Names or words, with commas between. Leave both empty and it works when you message it.") {
                BotFormCard {
                    BotCardField("From", people, 1..4, plain = true) { people = it }
                    BotDivider()
                    BotCardField("About", about, 1..4) { about = it }
                }
            }
        }
        BotNeeds.CAREER -> if (kind.gives.isNotEmpty()) BotFormPart("It can use") {
            BotFormCard {
                kind.gives.forEachIndexed { i, give ->
                    if (i > 0) BotDivider()
                    BotSwitchRow(give.title, give.note, give.key in gives) { on -> gives = if (on) gives + give.key else gives - give.key }
                }
            }
        }
        BotNeeds.UNKNOWN, null -> {}
    }

    if (!kind.isStudyPartner) BotFormPart("What it should do") {
        BotFormCard { BotCardField("What it should do, and how", instructions, 3..10) { instructions = it } }
    }
    BotFormPart("Runs", when {
        asks && kind.isStudyPartner && kind.schedule.isEmpty() -> "Its guide and the study folder are set up on ${host.name}, with its daily review on a schedule unless you pick one."
        asks -> "It works when you message it. A schedule can be added later."
        else -> "${runs?.let { it.said(Clock.time(it.hour, it.minute)) } ?: kind.runs.ifBlank { kind.schedule }}, by ${host.name}’s clock."
    }) {
        BotRunsFields(runs, kind.runs.ifBlank { kind.schedule }, { runs = it }, routine) { routine = it }
    }
    if (agents.size > 1) BotChoice(runsOn?.name.orEmpty(), agents.map { it.name }, label = "Runs on") { agent = agents[it].key }
    kind.may?.let { may ->
        BotFormPart("What it may do", "Changed on ${host.name}.") {
            BotFormCard {
                Column(Modifier.semantics(mergeDescendants = true) {}.padding(horizontal = 16.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    if (may.level.isNotBlank()) Text(may.level, style = TrekType.subheadline, color = c.text)
                    val words = listOfNotNull(may.words, kind.ends).filter { it.isNotBlank() }.joinToString(" ")
                    if (words.isNotEmpty()) Text(words, style = TrekType.footnote, color = c.muted)
                }
            }
        }
    }

    Column(Modifier.fillMaxWidth().padding(top = 4.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        BotFormButton("Make ${name.trim().ifEmpty { "bot" }}", busy, enabled = name.isNotBlank() && !busy && lacks == null && host.connected) {
            val before = state.bots.value.value?.bots?.map { it.id }?.toSet()
            state.start(task) {
                val after = state.hire(hire)
                model.show("Made ${hire.name}")
                // Other phones can add bots meanwhile too: its chat opens only when it's clear which it is.
                val made = if (before == null) null else after.bots.filter { it.id !in before }.singleOrNull()
                if (nav.isOpen(place(Places.BOT_NEW, id, kind.key))) {
                    nav.pop()
                    if (nav.isOpen(place(Places.BOT_NEW, id))) nav.pop()
                    if (made != null) nav.push(place(Places.BOT_CHAT, id, made.id))
                }
            }
        }
        lacks?.let { Text(it, style = TrekType.footnote, color = c.muted, textAlign = TextAlign.Center) }
        // Nothing was made: what was written stays.
        doing[task]?.error?.let { BotFormError(it) }
    }
}
