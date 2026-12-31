package dev.trek.mobile.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.fragment.app.FragmentActivity
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.connected
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.DoRuleAction
import dev.trek.mobile.proto.GetRules
import dev.trek.mobile.proto.Rule
import dev.trek.mobile.proto.RuleKind
import dev.trek.mobile.proto.RuleOutcome
import dev.trek.mobile.proto.RuleTest
import dev.trek.mobile.proto.RuleVerdict
import dev.trek.mobile.proto.RulesList
import dev.trek.mobile.proto.TestRule
import dev.trek.mobile.ui.DeviceOwner
import dev.trek.mobile.ui.Nav
import dev.trek.mobile.ui.theme.activity
import dev.trek.mobile.ui.form.FormField
import dev.trek.mobile.ui.form.FormPage
import dev.trek.mobile.ui.form.LocalRowActions
import dev.trek.mobile.ui.form.RowInsets
import dev.trek.mobile.ui.form.Segments
import dev.trek.mobile.ui.form.SwipeAction
import dev.trek.mobile.ui.form.Swipeable
import dev.trek.mobile.ui.form.action
import dev.trek.mobile.ui.form.label
import dev.trek.mobile.ui.form.picker
import dev.trek.mobile.ui.form.words
import dev.trek.mobile.ui.integrations.WhileShown
import dev.trek.mobile.ui.integrations.hostOf
import dev.trek.mobile.ui.integrations.machineAsk
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekColors
import dev.trek.mobile.ui.theme.TrekType
import dev.trek.mobile.ui.TrekSymbol
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * The computer's Settings › Permissions rules, as its page has them: the list, a tester that says
 * which rule decides a call at each level, and adding and removing a rule. Writing them is the
 * computer's to allow (its Settings › Phone): until it does, the list and the tester are here and
 * the rest says where to turn it on. The iPhone's `RulesView`.
 */
@Composable
fun RulesPage(model: AppModel, nav: Nav, hostId: String) {
    val host = hostOf(model, hostId)
    val scope = rememberCoroutineScope()
    val owner = LocalContext.current.activity() as? FragmentActivity
    var list by remember(hostId) { mutableStateOf<RulesList?>(null) }
    var failure by remember(hostId) { mutableStateOf<String?>(null) }
    var kind by rememberSaveable { mutableStateOf(RuleKind.command) }
    var action by rememberSaveable { mutableStateOf(RuleVerdict.deny) }
    var pattern by rememberSaveable { mutableStateOf("") }
    var testKind by rememberSaveable { mutableStateOf(RuleKind.command) }
    var tried by rememberSaveable { mutableStateOf("") }
    var test by remember { mutableStateOf<RuleTest?>(null) }
    var busy by remember { mutableStateOf(false) }
    if (host == null) return FormPage("Permission rules", nav::pop, inset = true) {}

    suspend fun load() {
        failure = null
        try { list = model.ask(hostId, GetRules).read<RulesList>() } catch (e: RequestFailed) {
            failure = e.message
            // A list that's shown stays; why it couldn't be asked for again is said.
            if (list != null) model.show(e.message.orEmpty(), error = true)
        }
    }
    WhileShown(hostId, host.connected) { if (host.connected) load() }
    LaunchedEffect(testKind, tried, host.connected) {
        val text = tried.trim()
        if (text.isEmpty()) { test = null; return@LaunchedEffect }
        // As it's typed: once it settles a moment.
        delay(250)
        try { test = model.ask(hostId, TestRule(testKind, text)).read<RuleTest>() } catch (_: RequestFailed) { }
    }

    fun change(rule: Rule, index: Int? = null) {
        busy = true
        model.later {
            try {
                list = model.ask(hostId, DoRuleAction(rule, index)).read<RulesList>()
                if (index == null) pattern = ""
            } catch (e: RequestFailed) {
                model.show(e.message.orEmpty(), error = true)
            } finally {
                busy = false
            }
        }
    }
    fun add() {
        val p = pattern.trim()
        if (p.isEmpty() || busy) return
        val rule = Rule(kind, p, action)
        if (action != RuleVerdict.allow) return change(rule)
        val at = owner ?: return
        scope.launch {
            when (val r = DeviceOwner.confirm(at, "Allow ${rule.kind.label.lowercase()} “$p” without asking, until the rule is removed")) {
                DeviceOwner.Result.Confirmed -> change(rule)
                DeviceOwner.Result.Cancelled -> Unit
                is DeviceOwner.Result.Refused -> model.show(r.message, error = true)
            }
        }
    }

    FormPage("Permission rules", nav::pop, inset = true, subtitle = host.name, large = true) {
        val rules = list
        section("Rules", "A deny holds at every level. An ask puts a card up even at Full access. An allow lets it through without asking. Deny is tried first, then ask, then allow.", key = "rules") {
            if (rules == null) machineAsk(host, "Asking your Mac…", failure) { scope.launch { load() } }
            else {
                if (rules.rules.isEmpty()) words("No rules yet. The thread's level decides what asks.")
                rules.rules.forEachIndexed { i, rule ->
                    // The line under it starts at the badge's word, as on the iPhone.
                    raw("rule-$i-${rule.shown}", 24.dp) {
                        if (rules.editable) Swipeable(listOf(SwipeAction("Remove", Trek.colors.danger) { change(rule, i) })) { RuleRow(rule) }
                        else RuleRow(rule)
                    }
                }
            }
        }
        if (rules?.editable == true) section(
            "New rule",
            if (action == RuleVerdict.allow) "An allow lasts until it's removed. It asks that it's you first." else "It applies from the next request, in sessions already running.",
            key = "new",
        ) {
            picker("Looks at", RuleKind.entries.map { it to it.label }, kind, key = "kind", tag = "rule-kind") { kind = it }
            row("action") { Segments(RuleVerdict.entries.map { it to it.label }, action, "Then") { action = it } }
            row("pattern") {
                FormField(kind.placeholder, pattern, { pattern = it }, Modifier.weight(1f), plain = true, style = TrekType.mono(15f), tag = "rule-pattern", onDone = ::add)
            }
            action("Add rule", enabled = pattern.isNotBlank() && !busy, key = "add", tag = "add-rule", onClick = ::add)
        } else if (rules != null) section(key = "off") {
            row("off") {
                Icon(painterResource(TrekSymbol.supervised), null, tint = Trek.colors.muted, modifier = Modifier.size(15.6.dp))
                Text(
                    "Adding and removing rules from this phone is off on your Mac. Turn it on there in Settings › Phone, or change them on the Mac.",
                    style = TrekType.footnote, color = Trek.colors.muted, modifier = Modifier.padding(start = 12.dp),
                )
            }
        }
        section("Try a call", "What happens to it at each level, with your rules, as the Mac's tester says.", key = "try") {
            picker("Try", RuleKind.entries.map { it to it.label }, testKind, key = "test-kind", tag = "test-kind") { testKind = it }
            row("tried") { FormField(testKind.testPlaceholder, tried, { tried = it }, Modifier.weight(1f), plain = true, style = TrekType.mono(15f), tag = "tried") }
            val said = test?.takeIf { it.text == tried.trim() || it.text == tried }
            if (said != null) {
                words(said.said, "said", { Trek.colors.text }, TrekType.footnote, tag = "said")
                said.levels.forEach { l ->
                    row("level-${l.level}") {
                        Text(l.access.label, style = TrekType.body, color = Trek.colors.label, modifier = Modifier.weight(1f))
                        Text(l.outcome.label, style = TrekType.body.copy(fontWeight = FontWeight.Medium), color = l.outcome.tint(Trek.colors))
                    }
                }
            }
        }
    }
}

private fun RuleOutcome.tint(c: TrekColors): Color = when (this) {
    RuleOutcome.refused -> c.failed
    RuleOutcome.asks -> c.caution
    RuleOutcome.runs -> c.done
    RuleOutcome.unknown -> c.muted
}

/** A rule as the computer's list shows it: its action in its colour, what it looks at, the pattern. */
@Composable
internal fun RuleRow(rule: Rule) {
    val c = Trek.colors
    val swipes = LocalRowActions.current
    val tint = when (rule.action) {
        RuleVerdict.deny -> c.failed
        RuleVerdict.ask -> c.caution
        RuleVerdict.allow -> c.done
    }
    Row(
        Modifier.fillMaxWidth().padding(RowInsets).clearAndSetSemantics {
            contentDescription = rule.shown
            if (swipes.isNotEmpty()) customActions = swipes
        },
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text(
            rule.action.label, style = TrekType.inter(12f, FontWeight.SemiBold), color = tint,
            modifier = Modifier.background(tint.copy(alpha = 0.12f), RoundedCornerShape(Trek.corner(6f))).padding(horizontal = 8.dp, vertical = 3.dp),
        )
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(rule.pattern, style = TrekType.mono(15f), color = c.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(rule.kind.label, style = TrekType.inter(12f), color = c.muted)
        }
    }
}
