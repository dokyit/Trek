package dev.trek.mobile.proto

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put

const val PROTOCOL = 1

/** The platform this app names when it pairs and says hello. */
const val PLATFORM = "android"

val wireJson = Json {
    ignoreUnknownKeys = true
    coerceInputValues = true
    explicitNulls = false
    isLenient = false
}

/** What the phone sends. Each encodes to one JSON text frame. */
sealed interface ClientMessage {
    fun encode(id: String?): String

    data class Pair(val code: String, val deviceId: String, val deviceName: String, val appVersion: String) : ClientMessage {
        override fun encode(id: String?) = obj("pair", id) {
            put("protocol", PROTOCOL)
            put("code", code)
            put("device_id", deviceId)
            put("device_name", deviceName)
            put("app_version", appVersion)
            put("platform", PLATFORM)
        }
    }

    data class Hello(val deviceId: String, val token: String, val appVersion: String) : ClientMessage {
        override fun encode(id: String?) = obj("hello", id) {
            put("protocol", PROTOCOL)
            put("device_id", deviceId)
            put("token", token)
            put("app_version", appVersion)
            put("platform", PLATFORM)
        }
    }

    data class Subscribe(val threadId: String, val afterSeq: Long? = null, val limit: Int? = null) : ClientMessage {
        override fun encode(id: String?) = obj("subscribe", id) {
            put("thread_id", threadId)
            afterSeq?.let { put("after_seq", it) }
            limit?.let { put("limit", it) }
        }
    }

    data class Unsubscribe(val threadId: String) : ClientMessage {
        override fun encode(id: String?) = obj("unsubscribe", id) { put("thread_id", threadId) }
    }

    data class TranscriptBefore(val threadId: String, val before: String, val limit: Int) : ClientMessage {
        override fun encode(id: String?) = obj("transcript_before", id) {
            put("thread_id", threadId)
            put("before", before)
            put("limit", limit)
        }
    }

    /**
     * `mode`: steer (into the running turn) or queue (after it); null takes the Mac's setting.
     * `consult`: other models to ask first (feature `consult`).
     */
    data class Send(
        val threadId: String,
        val text: String,
        val mode: String?,
        val consult: Consult? = null,
        /** Photos with it, as JPEGs in base64. */
        val images: List<ImageUpload> = emptyList(),
        /** Videos and files that went up first (`upload_part`), by upload id (feature `uploads`). */
        val files: List<String> = emptyList(),
    ) : ClientMessage {
        override fun encode(id: String?) = obj("send", id) {
            put("thread_id", threadId)
            put("text", text)
            mode?.let { put("mode", it) }
            if (images.isNotEmpty()) put("images", buildJsonArray { images.forEach { add(it.json()) } })
            if (files.isNotEmpty()) put("files", buildJsonArray { files.forEach { add(JsonPrimitive(it)) } })
            consult?.takeIf { it.with.isNotEmpty() }?.let { c ->
                put("consult", buildJsonObject {
                    put("with", buildJsonArray { c.with.forEach { add(JsonPrimitive(it)) } })
                    put("style", c.style)
                    put("then", if (c.implement) "implement" else "report")
                })
            }
        }
    }

    /**
     * A piece of a video or file going with a message (feature `uploads`): `data` is base64 of the
     * bytes of `name` from `offset`, at most [Uploads.PIECE] of them. Answered with `upload_progress`.
     */
    data class UploadPart(
        val uploadId: String, val name: String, val total: Long, val offset: Long, val data: String,
        /** Who sends it, for the name the computer keeps it under (else it says `iPhone`). */
        val from: String? = null,
    ) : ClientMessage {
        override fun encode(id: String?) = obj("upload_part", id) {
            put("upload_id", uploadId)
            put("name", name)
            put("total", total)
            put("offset", offset)
            put("data", data)
            from?.let { put("from", it) }
        }
    }

    /** Image `index` of a message (a `user` item) as a JPEG that fits in `maxPx` (feature `attachment`). */
    data class Attachment(val threadId: String, val itemId: String, val index: Int, val maxPx: Int? = null, val long: String? = null) : ClientMessage {
        override fun encode(id: String?) = obj("attachment", id) {
            put("thread_id", threadId)
            put("item_id", itemId)
            put("index", index)
            maxPx?.let { put("max_px", it) }
            long?.let { put("long", it) }
        }
    }

    /** A thread's agent, model, effort, access, plan or fast mode; only what's set changes. */
    data class SetPrefs(
        val threadId: String,
        val agent: String? = null,
        val model: String? = null,
        val effort: String? = null,
        val access: String? = null,
        val plan: Boolean? = null,
        val fast: Boolean? = null,
    ) : ClientMessage {
        override fun encode(id: String?) = obj("set_prefs", id) {
            put("thread_id", threadId)
            agent?.let { put("agent", it) }
            model?.let { put("model", it) }
            effort?.let { put("effort", it) }
            access?.let { put("access", it) }
            plan?.let { put("plan", it) }
            fast?.let { put("fast", it) }
        }
    }

    data class NewThread(
        val projectId: String,
        val agent: String,
        val model: String?,
        val text: String,
        val worktree: Boolean,
        /** A study session of this kind instead of an ordinary thread. */
        val study: String? = null,
        val effort: String? = null,
        /** How freely it acts (`Access.wire`); null is the computer's own default. */
        val access: String? = null,
        val plan: Boolean = false,
        val images: List<ImageUpload> = emptyList(),
        /** Videos and files the computer already has, by upload id. */
        val files: List<String> = emptyList(),
        /** Said only when it's on: a computer refuses it for a model without a fast mode. */
        val fast: Boolean = false,
    ) : ClientMessage {
        override fun encode(id: String?) = obj("new_thread", id) {
            put("project_id", projectId)
            put("agent", agent)
            if (model != null) put("model", model)
            put("text", text)
            put("worktree", worktree)
            if (effort != null) put("effort", effort)
            if (access != null) put("access", access)
            if (plan) put("plan", true)
            if (fast) put("fast", true)
            if (study != null) put("study", study)
            if (images.isNotEmpty()) put("images", buildJsonArray { images.forEach { add(it.json()) } })
            if (files.isNotEmpty()) put("files", buildJsonArray { files.forEach { add(JsonPrimitive(it)) } })
        }
    }

    data class Answer(val threadId: String, val requestId: String, val response: AnswerResponse) : ClientMessage {
        override fun encode(id: String?) = obj("answer", id) {
            put("thread_id", threadId)
            put("request_id", requestId)
            put("response", when (val r = response) {
                is AnswerResponse.Approval -> buildJsonObject {
                    put("kind", "approval")
                    put("decision", r.decision)
                    if (r.read) put("read", true)
                }
                is AnswerResponse.Questions -> buildJsonObject {
                    put("kind", "questions")
                    put("answers", buildJsonArray {
                        r.answers.forEach { qa -> add(buildJsonObject { put("question", qa.question); put("answer", qa.answer) }) }
                    })
                }
                is AnswerResponse.Plan -> buildJsonObject {
                    put("kind", "plan")
                    put("approve", r.approve)
                    r.feedback?.takeIf { it.isNotBlank() }?.let { put("feedback", it) }
                }
                is AnswerResponse.Secret -> buildJsonObject {
                    put("kind", "secret")
                    r.value?.let { put("value", it) }
                }
                is AnswerResponse.Server -> buildJsonObject {
                    put("kind", "server")
                    r.answer?.let { put("answer", it) }
                }
            })
        }
    }

    /** What the agent's own sub-agent started by [callId] has done so far (`sub_agent_view`). */
    data class SubAgent(val threadId: String, val callId: String) : ClientMessage {
        override fun encode(id: String?) = obj("sub_agent", id) {
            put("thread_id", threadId)
            put("call_id", callId)
        }
    }

    /** Stops it (`stop`), or sends it [text] (`message`). Answered with `sub_agent`, as it stands after. */
    data class SubAgentAction(val threadId: String, val callId: String, val action: String, val text: String? = null) : ClientMessage {
        override fun encode(id: String?) = obj("sub_agent_action", id) {
            put("thread_id", threadId)
            put("call_id", callId)
            put("action", action)
            text?.let { put("text", it) }
        }
    }

    /** "Add rule and allow": the computer keeps the rule, then allows the request (feature `rules`). */
    data class AlwaysAllow(val threadId: String, val requestId: String, val pattern: String) : ClientMessage {
        override fun encode(id: String?) = obj("always_allow", id) {
            put("thread_id", threadId)
            put("request_id", requestId)
            put("pattern", pattern)
        }
    }

    /**
     * Undo, retry, fork or rewind (`action`), as a turn's footer and a message's actions do on the
     * computer. `itemId`: the item that ends the turn, or one of the user's messages (rewind, and a
     * fork from just before it). `restoreFiles` isn't sent for a fork, which changes no files.
     */
    data class TurnAction(
        val threadId: String,
        val itemId: String,
        val action: String,
        val model: String? = null,
        val restoreFiles: Boolean = true,
    ) : ClientMessage {
        override fun encode(id: String?) = obj("turn_action", id) {
            put("thread_id", threadId)
            put("item_id", itemId)
            put("action", action)
            model?.let { put("model", it) }
            if (action != "fork") put("restore_files", restoreFiles)
        }
    }

    /** What the confirmation before an undo, retry or rewind lists (feature `turn_preview`). */
    data class TurnPreview(val threadId: String, val itemId: String, val action: String) : ClientMessage {
        override fun encode(id: String?) = obj("turn_preview", id) {
            put("thread_id", threadId)
            put("item_id", itemId)
            put("action", action)
        }
    }

    /**
     * Drop (`remove`), change (`edit`, with [edit]), or send now (`send`) one of a thread's queued
     * follow-ups. `index` counts among those with the same `reset`; `text` is the message as shown,
     * so one that went out meanwhile is refused.
     */
    data class QueueAction(
        val threadId: String,
        val index: Int,
        val reset: Boolean,
        val text: String,
        val kind: String,
        val edit: String? = null,
    ) : ClientMessage {
        override fun encode(id: String?) = obj("queue_action", id) {
            put("thread_id", threadId)
            put("index", index)
            if (reset) put("reset", true)
            put("text", text)
            put("action", buildJsonObject {
                put("kind", kind)
                edit?.let { put("text", it) }
            })
        }
    }

    /** The end of a background task's output (feature `background`). */
    data class BackgroundOutput(val threadId: String, val taskId: String) : ClientMessage {
        override fun encode(id: String?) = obj("background_output", id) {
            put("thread_id", threadId)
            put("task_id", taskId)
        }
    }

    /** Stop a background task its agent can stop (feature `background`). */
    data class StopBackground(val threadId: String, val taskId: String) : ClientMessage {
        override fun encode(id: String?) = obj("stop_background", id) {
            put("thread_id", threadId)
            put("task_id", taskId)
        }
    }

    data class Interrupt(val threadId: String) : ClientMessage {
        override fun encode(id: String?) = obj("interrupt", id) { put("thread_id", threadId) }
    }

    data class MarkSeen(val threadId: String) : ClientMessage {
        override fun encode(id: String?) = obj("mark_seen", null) { put("thread_id", threadId) }
    }

    /** The computer's Usage card. */
    data object Usage : ClientMessage {
        override fun encode(id: String?) = obj("usage", id) {}
    }

    /** Threads and messages that match, as the computer's sidebar search finds them (feature `search`). */
    data class Search(val query: String, val limit: Int = 50) : ClientMessage {
        override fun encode(id: String?) = obj("search", id) {
            put("query", query)
            put("limit", limit)
        }
    }

    /** Basecamp for `range`: today, week or all. */
    data class Basecamp(val range: String) : ClientMessage {
        override fun encode(id: String?) = obj("basecamp", id) { put("range", range) }
    }

    data object Notes : ClientMessage {
        override fun encode(id: String?) = obj("notes", id) {}
    }

    data class GetNote(val noteId: String) : ClientMessage {
        override fun encode(id: String?) = obj("note", id) { put("note_id", noteId) }
    }

    data class CreateNote(val body: String) : ClientMessage {
        override fun encode(id: String?) = obj("create_note", id) { put("body", body) }
    }

    /** `modified`: when the copy edited was read; the computer refuses if it changed since. Null writes it regardless. */
    data class SaveNote(val noteId: String, val body: String, val modified: Long?) : ClientMessage {
        override fun encode(id: String?) = obj("save_note", id) {
            put("note_id", noteId)
            put("body", body)
            modified?.let { put("modified", it) }
        }
    }

    data class DeleteNote(val noteId: String) : ClientMessage {
        override fun encode(id: String?) = obj("delete_note", id) { put("note_id", noteId) }
    }

    /**
     * Presses one of a card's buttons (feature `card_actions`). `key` is the card's; a card that no
     * longer offers `action` is refused with `conflict`. The card's next update shows how it goes.
     */
    data class CardActionRequest(val threadId: String, val key: String, val action: CardAction) : ClientMessage {
        override fun encode(id: String?) = obj("card_action", id) {
            put("thread_id", threadId)
            put("key", key)
            put("action", action.wire)
        }
    }

    /** The phone's other computers, for this one to wake (feature `wake`): it replaces what this phone said before. */
    data class WakePeers(val peers: List<WakePeer>) : ClientMessage {
        override fun encode(id: String?) = obj("wake_peers", id) { put("peers", buildJsonArray { peers.forEach { add(it.json()) } }) }
    }

    /** Wake another of the phone's computers: answered with `ack` once the packet left. */
    data class Wake(val hostId: String) : ClientMessage {
        override fun encode(id: String?) = obj("wake", id) { put("host_id", hostId) }
    }

    /** Somebody here woke this computer to use it: it stays up for them. */
    data object InUse : ClientMessage {
        override fun encode(id: String?) = obj("in_use", id) {}
    }

    data object Ping : ClientMessage {
        override fun encode(id: String?) = obj("ping", id) {}
    }

    /** The computer's settings a phone may see (`settings`). */
    data object Settings : ClientMessage {
        override fun encode(id: String?) = obj("settings", id) {}
    }
}

internal inline fun obj(type: String, id: String?, body: kotlinx.serialization.json.JsonObjectBuilder.() -> Unit): String =
    buildJsonObject {
        put("type", type)
        id?.let { put("id", it) }
        body()
    }.toString()

/** A computer this phone is paired with, as it's introduced to another (`wake_peers`). */
data class WakePeer(
    val id: String,
    val name: String,
    /** The SHA-256 of its certificate, 64 hex characters. */
    val fingerprint: String,
    val routes: List<String>,
    /** What shows it that this phone is paired with it. A secret: never logged. */
    val ticket: String,
    /** It said it was going to sleep, and hasn't been heard from since: the other leaves it alone. */
    val asleep: Boolean = false,
) {
    fun json(): JsonObject = buildJsonObject {
        put("id", id)
        put("name", name)
        put("fingerprint", fingerprint)
        put("routes", buildJsonArray { routes.forEach { add(JsonPrimitive(it)) } })
        put("ticket", ticket)
        if (asleep) put("asleep", true)
    }

    override fun toString() = "WakePeer($id)"

    companion object {
        /** The most computers one `wake_peers` introduces, and the most routes for each. */
        const val MOST = 16
        const val MOST_ROUTES = 8
    }
}

/** What the Mac sends. Types this app doesn't know come back as [Unknown] and are ignored. */
sealed interface ServerMessage {
    val re: String? get() = null

    data class Paired(override val re: String?, val token: String, val host: HostInfo, val routes: List<String>, val features: List<String>) : ServerMessage
    data class Welcome(override val re: String?, val host: HostInfo, val routes: List<String>, val features: List<String>) : ServerMessage
    data class Snapshot(
        val threads: List<ThreadSummary>,
        val projects: List<ProjectSummary>,
        val agents: List<AgentOption>,
        val unlisted: List<ThreadSummary>,
        /** Whether the computer lets a thread run with no prompts and no sandbox. */
        val fullAccess: Boolean = false,
        /** How the computer looks; none from one too old to say, or that said it in a way this app can't read. */
        val look: dev.trek.mobile.model.MacLook? = null,
        /** The newest Trek the computer knows of. */
        val release: dev.trek.mobile.model.TrekRelease? = null,
        /** What the computer's sleep does to Trek there; none where it doesn't matter, and from an older Trek. */
        val power: dev.trek.mobile.model.HostPower? = null,
    ) : ServerMessage
    /** The computer is about to sleep: its connection goes quiet because of that. [power] as in the snapshot, as it is now. */
    data class GoingToSleep(val power: dev.trek.mobile.model.HostPower? = null) : ServerMessage
    /** It's awake again, or didn't go to sleep after all. */
    data object Awake : ServerMessage
    /** How an update the computer runs is going. */
    data class PhoneUpdated(val update: dev.trek.mobile.model.PhoneUpdate) : ServerMessage
    data class Thread(val thread: ThreadSummary) : ServerMessage
    data class Unlisted(val thread: ThreadSummary) : ServerMessage
    data class ThreadRemoved(val threadId: String) : ServerMessage
    data class Transcript(override val re: String?, val threadId: String, val reset: Boolean, val seq: Long, val items: List<Item>, val more: Boolean) : ServerMessage
    data class TranscriptPage(override val re: String?, val threadId: String, val items: List<Item>, val more: Boolean) : ServerMessage
    data class ItemUpdate(val threadId: String, val item: Item) : ServerMessage
    data class TranscriptReset(val threadId: String) : ServerMessage
    data class Ack(override val re: String?, val threadId: String?, val text: String?, val raw: JsonObject) : ServerMessage {
        /** The project a clone became (`clone_project`). */
        val projectId: String? get() = raw.str("project_id")
    }
    /** A line git said while it clones into [folder] for this phone. */
    data class CloneProgress(val folder: String, val line: String) : ServerMessage
    data class Error(override val re: String?, val code: String, val message: String) : ServerMessage
    data class Pong(override val re: String?) : ServerMessage
    /** The reply to `settings` and `set_settings`. */
    data class Settings(
        override val re: String?,
        val sessionApprovals: Boolean?,
        /** What new threads start with on the computer, and what a message to a working thread does. */
        val defaultAgent: String? = null,
        val defaultModel: String? = null,
        val defaultEffort: String? = null,
        val followUp: String? = null,
        /** The computer lets this phone write permission rules (only the computer changes that). */
        val phoneRules: Boolean? = null,
        /** All of them; null when they can't be read, which costs the page of them and nothing else. */
        val all: ComputerSettings? = null,
    ) : ServerMessage {
        companion object {
            fun of(re: String?, s: ComputerSettings) = Settings(re, s.session_approvals, s.default_agent, s.default_model, s.default_effort, s.follow_up.name, s.phone_rules, s)
        }
    }
    /** The reply to `upload_part`: how much of the file the computer has; `done` once it's all in. */
    data class UploadProgress(override val re: String?, val uploadId: String, val received: Long, val total: Long, val done: Boolean) : ServerMessage
    /** The reply to `attachment`: one image of a message, base64; `cut` when it's only the top of a long one. */
    data class AttachmentImage(override val re: String?, val threadId: String, val itemId: String, val index: Int, val data: String, val cut: Boolean) : ServerMessage
    /** The reply to `wake_peers`: the computers it could wake now, by id. */
    data class WakePeers(override val re: String?, val can: List<String>) : ServerMessage
    data class Unknown(val type: String, override val re: String?) : ServerMessage
    /** A reply read by the screen that asked: usage, search results, Basecamp, notes. */
    data class Reply(val type: String, override val re: String?, val raw: JsonObject) : ServerMessage {
        /** The reply as [T]; one the phone can't read is a [RequestFailed], never a crash. */
        inline fun <reified T> read(): T = try {
            wireJson.decodeFromJsonElement(raw)
        } catch (e: kotlinx.serialization.SerializationException) {
            throw dev.trek.mobile.net.RequestFailed("The computer answered in a way this app can't read. Update Trek on both.", dev.trek.mobile.net.RequestFailed.UNREADABLE)
        } catch (e: IllegalArgumentException) {
            throw dev.trek.mobile.net.RequestFailed("The computer answered in a way this app can't read. Update Trek on both.", dev.trek.mobile.net.RequestFailed.UNREADABLE)
        }
    }

    companion object {
        /** Null when the frame isn't a JSON object with a `type`. */
        fun decode(text: String): ServerMessage? {
            val o = runCatching { wireJson.parseToJsonElement(text).jsonObject }.getOrNull() ?: return null
            val type = o.str("type") ?: return null
            val re = o.str("re")
            return runCatching {
                when (type) {
                    "paired" -> Paired(re, o.str("token")!!, o.decode("host")!!, o.strings("routes"), o.strings("features"))
                    "welcome" -> Welcome(re, o.decode("host")!!, o.strings("routes"), o.strings("features"))
                    "snapshot" -> Snapshot(o.each("threads"), o.each("projects"), o.each("agents"), o.each("unlisted"), o.bool("full_access") ?: false, o.look(), o.decode("release"),
                        o.power())
                    "going_to_sleep" -> GoingToSleep(o.power())
                    "awake" -> Awake
                    "phone_update" -> PhoneUpdated(dev.trek.mobile.model.PhoneUpdate(dev.trek.mobile.model.PhoneUpdate.State.of(o.str("state")), o.str("version"), o.str("message")))
                    "thread" -> Thread(o.decode("thread")!!)
                    "unlisted" -> Unlisted(o.decode("thread")!!)
                    "thread_removed" -> ThreadRemoved(o.str("thread_id")!!)
                    "transcript" -> Transcript(re, o.str("thread_id")!!, o.bool("reset") ?: true, o.long("seq") ?: 0, o.each("items"), o.bool("more") ?: false)
                    "transcript_page" -> TranscriptPage(re, o.str("thread_id")!!, o.each("items"), o.bool("more") ?: false)
                    "item" -> ItemUpdate(o.str("thread_id")!!, o.decode("item")!!)
                    "transcript_reset" -> TranscriptReset(o.str("thread_id")!!)
                    "ack" -> Ack(re, o.str("thread_id"), o.str("text"), o)
                    "clone_progress" -> CloneProgress(o.str("folder")!!, o.str("line").orEmpty())
                    "error" -> Error(re, o.str("code") ?: "host_error", o.str("message") ?: "")
                    "pong" -> Pong(re)
                    "wake_peers" -> WakePeers(re, o.strings("can"))
                    "settings" -> Settings(
                        re, o.bool("session_approvals"), o.str("default_agent"), o.str("default_model"), o.str("default_effort"), o.str("follow_up"),
                        o.bool("phone_rules"), runCatching { wireJson.decodeFromJsonElement<ComputerSettings>(o) }.getOrNull(),
                    )
                    "upload_progress" -> UploadProgress(re, o.str("upload_id").orEmpty(), o.long("received") ?: 0, o.long("total") ?: 0, o.bool("done") ?: false)
                    "attachment" -> AttachmentImage(re, o.str("thread_id").orEmpty(), o.str("item_id").orEmpty(), o.long("index")?.toInt() ?: 0, o.str("data").orEmpty(), o.bool("cut") ?: false)
                    "usage", "search_results", "basecamp", "notes", "note", "machine_info", "sub_agent",
                    "bots", "bot_check", "bot_chat", "bot_page", "bot_kinds", "context_card", "connections", "connection_catalog",
                    "phone_sign_in", "icon",
                    "rules", "rule_test", "git_status", "git_diff", "git_branches", "tool_output",
                    "commands", "side_chat", "switch_preview", "turn_preview", "background_output", "media",
                    "note_asset", "note_image", "note_file_chunk", "pull_requests", "pull_requests_changed" -> Reply(type, re, o)
                    else -> Unknown(type, re)
                }
            }.getOrElse { Unknown(type, re) }
        }
    }
}

internal fun JsonObject.str(key: String): String? = (this[key] as? JsonPrimitive)?.takeIf { it.isString }?.contentOrNull
private fun JsonObject.bool(key: String): Boolean? = (this[key] as? JsonPrimitive)?.booleanOrNull
private fun JsonObject.long(key: String): Long? = (this[key] as? JsonPrimitive)?.longOrNull
private fun JsonObject.strings(key: String): List<String> =
    (this[key] as? JsonArray)?.mapNotNull { (it as? JsonPrimitive)?.takeIf { p -> p.isString }?.content }.orEmpty()

/** A look this app can't read costs only itself, not the threads that came with it. */
private fun JsonObject.look(): dev.trek.mobile.model.MacLook? =
    runCatching { decode<dev.trek.mobile.model.MacLook>("look") }.getOrNull()

internal inline fun <reified T> JsonObject.decode(key: String): T? =
    this[key]?.let { wireJson.decodeFromJsonElement<T>(it) }

/** What the computer's sleep does; one this app can't read is none. */
private fun JsonObject.power(): dev.trek.mobile.model.HostPower? =
    runCatching { decode<dev.trek.mobile.model.HostPower>("power") }.getOrNull()

/** A list read element by element: one that doesn't decode is left out, not the whole message. */
internal inline fun <reified T> JsonObject.each(key: String): List<T> =
    (this[key] as? JsonArray)?.mapNotNull { e: JsonElement -> runCatching { wireJson.decodeFromJsonElement<T>(e) }.getOrNull() }.orEmpty()
