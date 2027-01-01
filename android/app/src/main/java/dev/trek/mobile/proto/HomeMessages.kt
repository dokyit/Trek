package dev.trek.mobile.proto

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// What the thread list and the Usage card ask a computer for (docs/MOBILE.md).

/** What a computer serves beyond the first protocol, as `welcome` lists it (`features`). */
/** Build the app and install it here (a computer whose features say `update_phone`). */
data class UpdatePhone(val version: String?) : ClientMessage {
    override fun encode(id: String?) = obj("update_phone", id) { version?.let { put("version", it) } }
}

object Feature {
    const val LIMIT_ACTIONS = "limit_actions"
    const val CONTINUE_ON_ACCOUNT = "continue_on_account"
    const val AGENT_SIGN_IN = "agent_sign_in"
    const val SEARCH = "search"
    const val SUB_AGENTS = "sub_agents"
    const val SNOOZE = "snooze"
    const val MARK_UNREAD = "mark_unread"
    const val DELETE = "delete"
    const val REGENERATE_TITLE = "regenerate_title"
    const val USE_RESET = "use_reset"
    const val BASECAMP_V2 = "basecamp_v2"
    const val NOTE_IMAGES = "note_images"
    const val NOTE_FILES = "note_files"
    const val MACHINES = "machines"
    const val SIDE_CHAT = "side_chat"
    /** It can wake another of the user's computers on its network. */
    const val WAKE = "wake"
    const val APPROVAL_ABOUT = "approval_about"
    const val USAGE_ACCOUNTS = "usage_accounts"
    const val STAY_REACHABLE = "stay_reachable"
    const val TURN_SIGN_IN = "turn_sign_in"
    const val FAST = "fast"
    const val BASECAMP_WAITS = "basecamp_waits"
    const val LAST_SELECTED = "last_selected"
    const val FAILED_CHECKS = "failed_checks"
    const val CONTEXT_CARD = "context_card"
    const val BOT_SETUP = "bot_setup"
    /** The projects' pull requests in one list, to look at and to open. */
    const val PULL_REQUESTS = "pull_requests"
}

/** The computer's snooze menu. */
enum class SnoozePreset(val wire: String, val label: String) {
    HOUR("hour", "For 1 hour"),
    THREE_HOURS("three_hours", "For 3 hours"),
    TOMORROW("tomorrow", "Until tomorrow morning"),
    NEXT_WEEK("next_week", "Until next week"),
}

/** What the sidebar's thread menu does (`thread_action`). */
sealed interface ThreadAction {
    val kind: String
    fun JsonObjectBuilder.fill() {}
    fun json(): JsonObject = buildJsonObject { put("kind", kind); fill() }

    private data class Plain(override val kind: String) : ThreadAction
    data class ContinueOnAccount(val account: String?) : ThreadAction {
        override val kind get() = "continue_on_account"
        override fun JsonObjectBuilder.fill() { account?.let { put("account", it) } }
    }
    data class Rename(val title: String) : ThreadAction {
        override val kind get() = "rename"
        override fun JsonObjectBuilder.fill() { put("title", title) }
    }

    /** Until `until` (ms), or one of the computer's presets. */
    data class Snooze(val until: Long? = null, val preset: SnoozePreset? = null) : ThreadAction {
        override val kind get() = "snooze"
        override fun JsonObjectBuilder.fill() {
            until?.let { put("until", it) }
            preset?.let { put("preset", it.wire) }
        }
    }

    /** Unconfirmed, the computer answers `conflict` with what its confirmation says. */
    data class Delete(val confirmed: Boolean) : ThreadAction {
        override val kind get() = "delete"
        override fun JsonObjectBuilder.fill() { if (confirmed) put("confirmed", true) }
    }

    companion object {
        val Pin: ThreadAction = Plain("pin")
        val Unpin: ThreadAction = Plain("unpin")
        val Settle: ThreadAction = Plain("settle")
        val Unsettle: ThreadAction = Plain("unsettle")
        val Archive: ThreadAction = Plain("archive")
        val Wake: ThreadAction = Plain("wake")
        val MarkUnread: ThreadAction = Plain("mark_unread")
        val RegenerateTitle: ThreadAction = Plain("regenerate_title")
        val ResumeInterrupted: ThreadAction = Plain("resume_interrupted")
        val DismissInterrupted: ThreadAction = Plain("dismiss_interrupted")
        val ResumeAtReset: ThreadAction = Plain("resume_at_reset")
        val CancelResume: ThreadAction = Plain("cancel_resume")
        val TryAgain: ThreadAction = Plain("try_again")
        val SnoozeUntilReset: ThreadAction = Plain("snooze_until_reset")
        val Compact: ThreadAction = Plain("compact")
        val SendFailedChecks: ThreadAction = Plain("send_failed_checks")
        val DismissFailedChecks: ThreadAction = Plain("dismiss_failed_checks")
        val EndMuseHour: ThreadAction = Plain("end_muse_hour")
    }
}

/** What the list and the Usage card ask for, beside [ClientMessage]'s own. */
sealed interface HomeMessage : ClientMessage {
    data class Act(val threadId: String, val action: ThreadAction) : HomeMessage {
        override fun encode(id: String?) = obj("thread_action", id) {
            put("thread_id", threadId)
            put("action", action.json())
        }
    }

    data object MachineInfo : HomeMessage {
        override fun encode(id: String?) = obj("machine_info", id) {}
    }

    /** Clone a repository into a folder there and add it as a project (`machines`): `clone_progress` as it goes, then the project's id. */
    data class CloneProject(val url: String, val folder: String, val name: String) : HomeMessage {
        override fun encode(id: String?) = obj("clone_project", id) {
            put("url", url)
            put("folder", folder)
            put("name", name)
        }
    }

    data class AgentSignIn(val agent: String) : HomeMessage {
        override fun encode(id: String?) = obj("agent_sign_in", id) { put("agent", agent) }
    }

    /** Spend one of the resets an agent granted. */
    data class UseReset(val creditId: String) : HomeMessage {
        override fun encode(id: String?) = obj("use_reset", id) { put("credit_id", creditId) }
    }
}
