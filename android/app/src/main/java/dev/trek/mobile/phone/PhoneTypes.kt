package dev.trek.mobile.phone

import java.util.UUID
import kotlinx.coroutines.flow.Flow
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// The models this phone calls itself (docs/PHONE_STANDALONE.md, "Providers"). Each turns a
// conversation into a stream of events; `PhoneHost` turns those into transcript items.

/** A tool as a model is told of it. `schema` is its input's JSON Schema, as JSON. */
data class PhoneToolSpec(val name: String, val description: String, val schema: String) {
    val schemaObject: JsonObject
        get() = parseObject(schema) ?: buildJsonObject { put("type", "object"); put("properties", JsonObject(emptyMap())) }

    /** The OpenAI shape. */
    val openAIFunction: JsonObject
        get() = buildJsonObject {
            put("type", "function")
            put("function", buildJsonObject { put("name", name); put("description", description); put("parameters", schemaObject) })
        }
}

/** A call a model made: its id, the tool's name and its input (JSON). */
@Serializable
data class PhoneToolCall(
    val id: String,
    val name: String,
    val arguments: String,
    /** What the provider attached to the call and wants back with it (Gemini's thought signature, as JSON). */
    val extra: String? = null,
) {
    val input: JsonObject get() = parseObject(arguments) ?: JsonObject(emptyMap())

    companion object {
        /** An id for a call its model didn't name: letters, digits and `_`, as every wire accepts. */
        fun newId(): String = "call_" + UUID.randomUUID().toString().replace("-", "").take(20)
    }
}

/** A picture sent with a message. */
class Picture(val data: ByteArray, val mime: String) {
    val base64: String get() = java.util.Base64.getEncoder().encodeToString(data)
}

/** One message of the conversation sent to a provider. */
data class PhoneMessage(
    val role: Role,
    val text: String,
    val pictures: List<Picture> = emptyList(),
    /** An answer's content as the provider sent it (JSON), to send back unchanged. */
    val raw: String? = null,
    /** The tools an answer called (its content when it has no `raw` of this provider's). */
    val calls: List<PhoneToolCall> = emptyList(),
    /** A tool's answer: the call it answers. */
    val call: PhoneToolCall? = null,
    /** A tool's answer failed (Anthropic's `is_error`). */
    val failed: Boolean = false,
    /** The reasoning an answer showed before its tool calls (DeepSeek wants it back with them). */
    val reasoning: String? = null,
) {
    enum class Role { USER, ASSISTANT, TOOL }

    companion object {
        fun toolResult(call: PhoneToolCall, output: String, failed: Boolean = false) =
            PhoneMessage(Role.TOOL, output, call = call, failed = failed)
    }
}

/** What comes back while a provider answers. */
sealed interface PhoneEvent {
    data class Text(val text: String) : PhoneEvent
    data class Reasoning(val text: String) : PhoneEvent
    /** The model calls a tool; the host runs it and asks again with the result. */
    data class Call(val call: PhoneToolCall) : PhoneEvent
    /** Something the user should know about the answer: another model took it over, or it ran out of room. */
    data class Notice(val words: String) : PhoneEvent
    /** The provider stopped the answer, and why in words. A refused [Done] follows. */
    data class Declined(val words: String) : PhoneEvent
    /** The answer is complete: its content to keep (JSON, for the next turn), and its token counts. */
    data class Done(val raw: String?, val input: Int = 0, val output: Int = 0, val refused: Boolean = false) : PhoneEvent
}

/** One request for an answer. */
data class PhoneAsk(
    val model: String,
    val effort: String?,
    val system: String,
    val messages: List<PhoneMessage>,
    /** The tools the model may call. */
    val tools: List<PhoneToolSpec> = emptyList(),
    /** The turn's last answer: the tools stay described (the conversation has their calls) but none may be called. */
    val final: Boolean = false,
    /** The thread this is, the same for every request of it (OpenCode asks for it). */
    val thread: String? = null,
)

interface PhoneProvider {
    /** The answer as it comes; a [PhoneProviderError] says in words why there's none. */
    fun answer(ask: PhoneAsk): Flow<PhoneEvent>
    /** The most a tool's answer may hold, in characters. */
    val toolOutputLimit: Int get() = 40_000
}

internal fun textBlock(type: String, text: String): JsonObject = buildJsonObject { put("type", type); put("text", JsonPrimitive(text)) }
