package dev.trek.mobile.proto

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// The computer's settings a phone may see and change (`settings`, `set_settings`), and its
// permission rules (`rules`, `rule_action`, `rule_test`; feature `rules`). A setting the computer
// doesn't send isn't shown. Full access is unlocked, and rules from a phone allowed, on the
// computer only.

@Suppress("EnumEntryName")
@Serializable
enum class NotifyMode(val label: String) {
    off("Off"), banner("Banner"), sound("Sound"), banner_and_sound("Banner and sound")
}

@Suppress("EnumEntryName")
@Serializable
enum class PushWhen(val label: String) { away("When I'm away"), always("Always") }

@Suppress("EnumEntryName")
@Serializable
enum class ComputerTheme(val label: String) { system("Match macOS"), night("Night"), paper("Paper") }

@Suppress("EnumEntryName")
@Serializable
enum class SendMode(val label: String) { steer("Steer"), queue("Queue") }

/** Notifications on the phone through ntfy. */
@Serializable
data class PushSettings(
    val enabled: Boolean = false,
    val `when`: PushWhen = PushWhen.away,
    /** "https://ntfy.sh", or the user's own server. */
    val server: String = "",
    /** The topic (empty until push is first on). Anyone who has it can read the notes. */
    val topic: String = "",
    val topic_url: String? = null,
    /** `ntfy://<host>/<topic>`: ntfy's subscribe link. */
    val subscribe_url: String? = null,
) {
    override fun toString() = "PushSettings(enabled=$enabled)"
}

@Serializable
data class ComputerSettings(
    /** New threads' agent, model (null: the agent's default), effort and access. */
    val default_agent: String,
    val default_model: String? = null,
    val default_effort: String = "",
    val default_access: String? = null,
    /** What a message to a working thread does. */
    val follow_up: SendMode = SendMode.steer,
    /** The computer's own notifications. */
    val notifications: NotifyMode = NotifyMode.banner_and_sound,
    val push: PushSettings = PushSettings(),
    /** Settle finished threads after this many idle days (0: never). */
    val auto_settle_days: Int = 0,
    val theme: ComputerTheme = ComputerTheme.system,
    val full_access: Boolean? = null,
    val session_approvals: Boolean? = null,
    /** At launch the computer resumes by itself the threads a quit or crash cut off. */
    val resume_interrupted: Boolean? = null,
    /** At a usage limit a thread carries on by itself on another account of its agent. */
    val continue_on_other_account: Boolean? = null,
    /** The computer lets this phone write permission rules. */
    val phone_rules: Boolean? = null,
    /** The projects whose failing checks go back to their threads by themselves. */
    val send_failed_checks: List<String>? = null,
    /** While it's plugged in the computer doesn't go to sleep by itself, so its phones reach it. */
    val stay_reachable: Boolean? = null,
    /** Its system wouldn't let Trek keep it awake when last asked. */
    val stay_refused: Boolean = false,
    /** New threads start with what was last selected; the defaults above say what that is now. */
    val last_selected: Boolean? = null,
) {
    val access: Access get() = Access.of(default_access)
}

/** A project's sending of failing checks by itself, on or off. */
data class ProjectSwitch(val projectId: String, val on: Boolean)

/** What to change in the computer's settings; null leaves it as it is. */
data class SettingsChange(
    val defaultAgent: String? = null,
    /** "" goes back to the agent's default. */
    val defaultModel: String? = null,
    val defaultEffort: String? = null,
    val defaultAccess: Access? = null,
    val followUp: SendMode? = null,
    val notifications: NotifyMode? = null,
    val push: Boolean? = null,
    val pushWhen: PushWhen? = null,
    val pushServer: String? = null,
    /** Make a new random topic (the old one stops getting notes). */
    val newPushTopic: Boolean = false,
    /** Send a test notification, once the rest is changed. */
    val pushTest: Boolean = false,
    val autoSettleDays: Int? = null,
    val theme: ComputerTheme? = null,
    val resumeInterrupted: Boolean? = null,
    val continueOnOtherAccount: Boolean? = null,
    val sendFailedChecks: ProjectSwitch? = null,
    val stayReachable: Boolean? = null,
    /** Sent alone: the computer refuses it beside a default agent, model or effort. */
    val lastSelected: Boolean? = null,
) {
    internal fun into(o: JsonObjectBuilder) = with(o) {
        defaultAgent?.let { put("default_agent", it) }
        defaultModel?.let { put("default_model", it) }
        defaultEffort?.let { put("default_effort", it) }
        defaultAccess?.let { put("default_access", it.wire) }
        followUp?.let { put("follow_up", it.name) }
        notifications?.let { put("notifications", it.name) }
        push?.let { put("push", it) }
        pushWhen?.let { put("push_when", it.name) }
        pushServer?.let { put("push_server", it) }
        if (newPushTopic) put("new_push_topic", true)
        if (pushTest) put("push_test", true)
        autoSettleDays?.let { put("auto_settle_days", it) }
        theme?.let { put("theme", it.name) }
        resumeInterrupted?.let { put("resume_interrupted", it) }
        continueOnOtherAccount?.let { put("continue_on_other_account", it) }
        sendFailedChecks?.let { put("send_failed_checks", buildJsonObject { put("project_id", it.projectId); put("on", it.on) }) }
        stayReachable?.let { put("stay_reachable", it) }
        lastSelected?.let { put("last_selected", it) }
    }

    /** The settings with this change made, to show before the computer answers. */
    fun appliedTo(s: ComputerSettings): ComputerSettings {
        val agent = defaultAgent?.takeIf { it != s.default_agent }
        // Picking a default is what ends "Last selected", even the agent it stands at now.
        val picks = defaultAgent != null || defaultModel != null || defaultEffort != null
        return s.copy(
            default_agent = agent ?: s.default_agent,
            default_model = when {
                defaultModel != null -> defaultModel.ifEmpty { null }
                agent != null -> null
                else -> s.default_model
            },
            default_effort = defaultEffort ?: s.default_effort,
            default_access = defaultAccess?.wire ?: s.default_access,
            follow_up = followUp ?: s.follow_up,
            notifications = notifications ?: s.notifications,
            push = s.push.copy(enabled = push ?: s.push.enabled, `when` = pushWhen ?: s.push.`when`, server = pushServer ?: s.push.server),
            auto_settle_days = autoSettleDays ?: s.auto_settle_days,
            theme = theme ?: s.theme,
            resume_interrupted = resumeInterrupted ?: s.resume_interrupted,
            continue_on_other_account = continueOnOtherAccount ?: s.continue_on_other_account,
            send_failed_checks = sendFailedChecks?.let { p -> s.send_failed_checks?.let { on -> (on - p.projectId) + if (p.on) listOf(p.projectId) else emptyList() } }
                ?: s.send_failed_checks,
            stay_reachable = stayReachable ?: s.stay_reachable,
            // Whether the computer lets it is for its answer to say.
            stay_refused = s.stay_refused && stayReachable == null,
            last_selected = s.last_selected?.let { was -> if (picks) false else lastSelected ?: was },
        )
    }
}

data class SetSettings(val change: SettingsChange) : ClientMessage {
    override fun encode(id: String?) = obj("set_settings", id) { change.into(this) }
}

// Permission rules

/** What a rule looks at, as the computer's Settings › Permissions names it. */
@Suppress("EnumEntryName")
@Serializable
enum class RuleKind(val label: String, val placeholder: String, val testPlaceholder: String) {
    command("Command", "A command, like rm or git push", "A command to try, like rm -rf build; echo done"),
    edit("File edit", "A file or folder, like ~/.ssh/** or *.lock", "A path to try, like src/main.rs"),
    fetch("Web fetch", "An address, like example.com", "An address to try, like https://example.com/x"),
    tool("Tool", "A tool's name, like WebSearch or mcp__github__*", "A tool's name to try, like mcp__github__create_issue"),
}

/** What a rule says. */
@Suppress("EnumEntryName")
@Serializable
enum class RuleVerdict(val label: String) { deny("Deny"), ask("Ask"), allow("Allow") }

/** One of the user's rules. */
@Serializable
data class Rule(val kind: RuleKind = RuleKind.tool, val pattern: String, val action: RuleVerdict = RuleVerdict.ask) {
    /** "Deny command “rm”", as the computer shows a rule. */
    val shown: String get() = "${action.label} ${kind.label.lowercase()} “$pattern”"
    internal val json: JsonObject get() = buildJsonObject { put("kind", kind.name); put("pattern", pattern); put("action", action.name) }
}

/** The reply to `rules` and `rule_action`. */
@Serializable
data class RulesList(
    @Serializable(with = LossyList::class) val rules: List<Rule> = emptyList(),
    /** This phone may change them (the computer's Settings › Phone). */
    val editable: Boolean = false,
)


data object GetRules : ClientMessage {
    override fun encode(id: String?) = obj("rules", id) {}
}

/** Adds a rule, or removes the one at `index`, `rule` as shown: if the list changed meanwhile, the computer refuses. */
data class DoRuleAction(val rule: Rule, val index: Int? = null) : ClientMessage {
    override fun encode(id: String?) = obj("rule_action", id) {
        put("action", if (index == null) "add" else "remove")
        index?.let { put("index", it) }
        put("rule", rule.json)
    }
}

data class TestRule(val kind: RuleKind, val text: String) : ClientMessage {
    override fun encode(id: String?) = obj("rule_test", id) { put("kind", kind.name); put("text", text) }
}

@Suppress("EnumEntryName")
@Serializable
enum class RuleOutcome(val label: String) { refused("Refused"), asks("Asks"), runs("Runs"), unknown("?") }

@Serializable
data class LevelOutcome(val level: String? = null, val outcome: RuleOutcome = RuleOutcome.unknown) {
    val access: Access get() = Access.of(level)
}

/** The reply to `rule_test`: which rule decides the call, and what happens at each level. */
@Serializable
data class RuleTest(
    val kind: RuleKind = RuleKind.command,
    val text: String = "",
    val decided_by: String? = null,
    val rule: Int? = null,
    @Serializable(with = LossyList::class) val levels: List<LevelOutcome> = emptyList(),
) {
    /** What decides it, or that no rule does. */
    val said: String get() = decided_by ?: "No rule decides this: the thread's level does."
}

