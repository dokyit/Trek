package dev.trek.mobile.demo

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.Access
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ComputerSettings
import dev.trek.mobile.proto.DoRuleAction
import dev.trek.mobile.proto.GetRules
import dev.trek.mobile.proto.LevelOutcome
import dev.trek.mobile.proto.NotifyMode
import dev.trek.mobile.proto.PushSettings
import dev.trek.mobile.proto.Rule
import dev.trek.mobile.proto.RuleKind
import dev.trek.mobile.proto.RuleOutcome
import dev.trek.mobile.proto.RuleTest
import dev.trek.mobile.proto.RuleVerdict
import dev.trek.mobile.proto.RulesList
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.SetSettings
import dev.trek.mobile.proto.TestRule
import dev.trek.mobile.proto.wireJson
import java.util.UUID
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.jsonObject

/** The demo computer's settings and permission rules, as the iPhone's demo has them. */
class DemoSettings {
    private var settings = ComputerSettings(
        default_agent = "claude-code", default_effort = "high", default_access = Access.AcceptEdits.wire,
        notifications = NotifyMode.banner_and_sound,
        push = PushSettings(enabled = true, server = "https://ntfy.sh", topic = "trek-demo-topic").linked(),
        auto_settle_days = 3, full_access = true, session_approvals = false,
        resume_interrupted = false, continue_on_other_account = true,
        // This demo computer lets the phone write rules (a real one starts with it off).
        phone_rules = true, send_failed_checks = emptyList(), stay_reachable = false, last_selected = false,
    )
    private val rules = mutableListOf(
        Rule(RuleKind.command, "rm", RuleVerdict.deny),
        Rule(RuleKind.command, "git push", RuleVerdict.ask),
        Rule(RuleKind.edit, "~/.ssh/**", RuleVerdict.deny),
        Rule(RuleKind.fetch, "docs.rs", RuleVerdict.allow),
    )

    /** Null for a message that isn't about these. */
    @Synchronized
    fun answer(m: ClientMessage): ServerMessage? = when (m) {
        ClientMessage.Settings -> ServerMessage.Settings.of(null, settings)
        is SetSettings -> {
            val c = m.change
            if (c.defaultAccess == Access.Full && settings.full_access != true) {
                throw RequestFailed("Full access is locked on this Mac: unlock it in Trek's Permissions settings first.", "bad_request")
            }
            if (c.lastSelected == true && (c.defaultAgent != null || c.defaultModel != null || c.defaultEffort != null)) {
                throw RequestFailed("Last selected goes without a default of its own.", "bad_request")
            }
            settings = c.appliedTo(settings)
            if (c.push == true && settings.push.topic.isEmpty() || c.newPushTopic) {
                settings = settings.copy(push = settings.push.copy(topic = "trek-" + UUID.randomUUID().toString().replace("-", "")))
            }
            settings = settings.copy(push = settings.push.linked())
            ServerMessage.Settings.of(null, settings)
        }
        GetRules -> list()
        is DoRuleAction -> {
            when (val i = m.index) {
                null -> if (m.rule !in rules) rules += m.rule
                else -> if (rules.getOrNull(i) == m.rule) rules.removeAt(i)
                else throw RequestFailed("Your rules have changed since. Look at them again.", "conflict")
            }
            list()
        }
        is TestRule -> ServerMessage.Reply("rule_test", null, wireJson.encodeToJsonElement(test(m.kind, m.text)).jsonObject)
        else -> null
    }

    private fun list() = ServerMessage.Reply("rules", null, wireJson.encodeToJsonElement(RulesList(rules.toList(), editable = true)).jsonObject)

    /** What the rules say about a call: the first of its kind it falls under (deny, then ask, then allow). */
    fun test(kind: RuleKind, text: String): RuleTest {
        val parts = if (kind == RuleKind.command) text.split(';', '|', '&').map { it.trim() }.filter { it.isNotEmpty() } else listOf(text)
        val found = RuleVerdict.entries.firstNotNullOfOrNull { verdict ->
            rules.withIndex().firstNotNullOfOrNull { (i, r) ->
                if (r.kind != kind || r.action != verdict) null
                else parts.firstOrNull { it.contains(r.pattern) }?.let { Triple(i, r, it) }
            }
        }
        if (found == null) return RuleTest(
            kind, text,
            levels = Access.entries.map { level ->
                val asks = level == Access.Supervised || kind == RuleKind.command && level == Access.AcceptEdits
                LevelOutcome(level.wire, if (asks) RuleOutcome.asks else RuleOutcome.runs)
            },
        )
        val (i, rule, part) = found
        val outcome = when (rule.action) {
            RuleVerdict.deny -> RuleOutcome.refused
            RuleVerdict.ask -> RuleOutcome.asks
            RuleVerdict.allow -> RuleOutcome.runs
        }
        val why = if (part == text) "${rule.shown} decides." else "${rule.shown} decides, because this line runs “$part”."
        return RuleTest(kind, text, why, i, Access.entries.map { LevelOutcome(it.wire, outcome) })
    }

    /** ntfy's links for a topic, as the computer makes them. */
    private fun PushSettings.linked(): PushSettings {
        if (topic.isEmpty()) return copy(topic_url = null, subscribe_url = null)
        val at = server.removeSuffix("/")
        return copy(topic_url = "$at/$topic", subscribe_url = "ntfy://${at.substringAfter("://")}/$topic${if (server.startsWith("http://")) "?secure=false" else ""}")
    }
}
