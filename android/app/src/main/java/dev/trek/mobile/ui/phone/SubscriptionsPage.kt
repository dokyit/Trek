package dev.trek.mobile.ui.phone

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.phone.ComputerPlan
import dev.trek.mobile.phone.PhoneAgents
import dev.trek.mobile.phone.PhoneCatalog
import dev.trek.mobile.phone.ThisDevice
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.HomeMessage
import dev.trek.mobile.ui.AgentLogo
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.Places
import dev.trek.mobile.ui.Screen
import dev.trek.mobile.ui.Symbol
import dev.trek.mobile.ui.form.Choices
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.FormScope
import dev.trek.mobile.ui.form.Spinner
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.place
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType

/**
 * Settings › This phone › Add a subscription: every one that can be used here, on this phone by
 * itself or on the user's computer.
 */
@Composable
fun SubscriptionsPage(model: AppModel, nav: Nav) {
    val phone = model.phone ?: return FormPage("Add a subscription", nav::pop) {}
    val ui by model.ui.collectAsStateWithLifecycle()
    val s by phone.book.state.collectAsStateWithLifecycle()
    val chatGPT by phone.accounts.state.collectAsStateWithLifecycle()
    // By plan: the computer its sign-in was opened on, or why it wasn't.
    val opened = remember { mutableStateMapOf<String, String>() }
    val refused = remember { mutableStateMapOf<String, String>() }
    var asking by remember { mutableStateOf<String?>(null) }
    // The plan whose computer is being picked, where there are several.
    var choosing by remember { mutableStateOf<ComputerPlan?>(null) }
    LaunchedEffect(Unit) {
        phone.book.reload()
        phone.accounts.reload()
    }
    val computers = ui.hosts.filter { !it.isPhone }
    // The one computer paired, where it's one: the section is named for it, not every row.
    val only = computers.singleOrNull()
    // The computers whose sign-ins can be opened from here.
    val able = computers.filter { it.connected && it.signsIn }

    /** Opens the plan's own sign-in on `there`. */
    fun signIn(plan: ComputerPlan, there: HostUi) {
        if (!there.connected || !there.signsIn || asking != null) return
        asking = plan.id
        refused -= plan.id
        model.later {
            try {
                model.tell(there.hostId, HomeMessage.AgentSignIn(plan.agents[0]))
                opened[plan.id] = there.hostId
            } catch (e: RequestFailed) {
                val why = e.message ?: "The computer didn't take that."
                refused[plan.id] = if (only == null) "${there.name}: $why" else why
            } finally {
                asking = null
            }
        }
    }

    fun FormScope.onPhone() = section("Without a computer", "Messages go from this ${ThisDevice.NOUN} straight to the service.", key = "phone") {
        source(PhoneAgents.CHATGPT, "ChatGPT", "Your ChatGPT plan or credits", chatGPTReady(chatGPT, s.out), "chatgpt") { nav.push(place(Places.CHATGPT)) }
        for (p in PhoneCatalog.subscriptions) source(p.id, p.name, p.blurb, s.ready(p), "provider-${p.id}") { nav.push(place(Places.PROVIDER, p.id)) }
    }

    fun FormScope.onComputer() = section(only?.let { "On ${it.name}" } ?: "On your computer", computerNote(computers), key = "computer") {
        for (plan in ComputerPlan.all) {
            val ready = computers.firstOrNull { it.connected && plan.agent(ui.agents[it.hostId].orEmpty()) != null }
            val there = ready ?: computers.firstOrNull { it.hostId == opened[plan.id] } ?: able.firstOrNull() ?: computers.firstOrNull { it.connected } ?: computers.firstOrNull()
            val enabled = asking == null && (ready != null || there == null || there.connected)
            row(plan.id, AfterLogo, enabled = enabled, tag = "computer-plan-${plan.id}", onClick = {
                val agent = ready?.let { plan.agent(ui.agents[it.hostId].orEmpty()) }
                when {
                    ready != null && agent != null -> nav.push(Screen.NewThreadOn(ready.hostId, agent.key))
                    there == null -> nav.push(Screen.Scan)
                    able.size > 1 -> choosing = plan
                    else -> signIn(plan, there)
                }
            }) {
                val c = Trek.colors
                val waits = ready == null && there != null && opened[plan.id] == there.hostId
                Row(Modifier.weight(1f).padding(vertical = 2.dp).alpha(if (enabled || asking != null) 1f else 0.5f),
                    verticalAlignment = Alignment.CenterVertically) {
                    AgentLogo(plan.id, 30.dp)
                    Spacer(Modifier.width(14.dp))
                    BesideOrOver(8.dp, fills = true, { m ->
                        Column(m, verticalArrangement = Arrangement.spacedBy(3.dp)) {
                            Text(plan.name, style = TrekType.headline, color = c.text)
                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                if (ready != null) Symbol(R.drawable.ic_checkmark_circle_fill, TrekType.grown(13f), c.done, Modifier.padding(top = 2.dp))
                                Text(planWords(plan, ready, there, waits, only != null), style = TrekType.subheadline, color = c.muted)
                            }
                            refused[plan.id]?.takeIf { ready == null }?.let { Text(it, style = TrekType.footnote, color = c.failed) }
                        }
                    }) {
                        if (asking == plan.id) Spinner() else planVerb(ready, there, waits)?.let {
                            // Ember only where the user is waited for: a sign-in opened and not finished.
                            Text(it, style = TrekType.inter(15f, FontWeight.SemiBold), color = if (waits) c.link else c.text)
                        }
                    }
                }
            }
        }
    }

    FormPage("Add a subscription", nav::pop) {
        // What works at once comes first.
        if (computers.isEmpty()) {
            onPhone()
            onComputer()
        } else {
            onComputer()
            onPhone()
        }
    }
    choosing?.let { plan ->
        Choices("Sign in to ${plan.name} on", null, able.map { h -> h.name to { choosing = null; signIn(plan, h) } }, { choosing = null })
    }
}

private val HostUi.signsIn get() = Feature.AGENT_SIGN_IN in features

internal fun computerNote(computers: List<HostUi>): String {
    val only = computers.singleOrNull()
    return when {
        only != null && !only.connected -> "${only.name} isn't connected."
        only != null && !only.signsIn -> "To add one, sign in on ${only.name}, in Trek's Settings › Agents & Subscriptions."
        computers.isEmpty() -> "Trek runs each one's own app on your computer, on your plan. Start its threads and answer it from here."
        else -> "Sign in opens on ${only?.name ?: "the computer you pick"}. Trek runs each one's own app there, on your plan, and you start its threads and answer it from here."
    }
}

/** `waits`: its sign-in was opened on `there` and isn't finished. */
internal fun planWords(plan: ComputerPlan, ready: HostUi?, there: HostUi?, waits: Boolean, one: Boolean): String = when {
    ready != null -> if (one) "Ready" else "Ready on ${ready.name}"
    there == null -> plan.plans
    waits -> "Finish signing in on ${there.name}"
    one -> plan.plans
    !there.connected -> "${plan.plans} · ${there.name} isn't connected"
    there.signsIn -> plan.plans
    else -> "Sign in on ${there.name}, in Trek's Settings › Agents & Subscriptions"
}

internal fun planVerb(ready: HostUi?, there: HostUi?, waits: Boolean): String? = when {
    ready != null -> "New thread"
    there == null -> "Pair"
    !there.connected || !there.signsIn -> null
    waits -> "Open again"
    else -> "Sign in"
}
