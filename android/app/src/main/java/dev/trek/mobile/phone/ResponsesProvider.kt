package dev.trek.mobile.phone

import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody
import okhttp3.Response

/**
 * OpenAI's Responses API, streamed, as ChatGPT plan usage takes it: nothing stored at OpenAI, so
 * every request carries the conversation; instructions apart from it; tools in a namespace; none of
 * the fields that route refuses.
 */
class ResponsesProvider(
    /** The account's client id: whose plan this is, and whose reasoning may be sent back. */
    private val account: String,
    private val endpoint: String,
    private val http: OkHttpClient,
    /** Waits before another try, in seconds (tests don't). */
    private val pause: suspend (Int) -> Unit = { delay(it * 1000L) },
    /** A token that's good now; `refused`, the one that just wasn't. */
    private val token: suspend (refused: String?) -> String,
) : PhoneProvider {
    override fun answer(ask: PhoneAsk): Flow<PhoneEvent> = streamed(http, { "ChatGPT couldn't be reached: ${it.words()}" }) { opener ->
        open(opener, body(account, ask).body()).use { r ->
            val parser = ResponsesStream(account, ask.model)
            r.body!!.source().eachLine { line ->
                if (line.startsWith("data:")) for (out in parser.take(line.drop(5).trim())) send(out)
                !parser.completed
            }
            if (!parser.completed) throw PhoneProviderError("The answer from ChatGPT stopped part way.")
        }
    }

    /**
     * Sends `body` until the stream opens: once more with a renewed token when the first was refused,
     * and twice more when OpenAI says it's busy. Nothing is sent again once it streams.
     */
    private suspend fun open(opener: Opener, body: RequestBody): Response {
        var refused: String? = null
        var busy = 0
        while (true) {
            val token = token(refused)
            val r = opener.open(Request.Builder().url(endpoint).header("Authorization", "Bearer $token").header("Accept", "text/event-stream").post(body.once()).build())
            if (r.code == 200) return r
            val said = r.use { it.errorWords() }
            when {
                r.code == 401 && refused == null -> refused = token
                r.code == 503 && busy < 2 -> pause(++busy * 2)
                else -> throw failure(r.code, said)
            }
        }
    }

    /** The plan's limit, or this app's share of it. */
    class Limit : PhoneLimitReached("Usage limit reached. Look at your plan's limit and Trek's in ChatGPT's settings.")

    /**
     * An answer's items as they came, to send back unchanged, and whose they are. An object, so
     * Anthropic's reader (an array) never takes it for its own.
     */
    class Kept(val account: String, val model: String, val items: List<JsonObject>) {
        val raw: String get() = buildJsonObject { put("responses", JsonArray(items)); put("account", account); put("model", model) }.toString()

        companion object {
            fun of(raw: String): Kept? {
                val o = parseObject(raw) ?: return null
                return Kept(o.text("account").orEmpty(), o.text("model").orEmpty(), o.objects("responses") ?: return null)
            }
        }
    }

    companion object {
        const val NAMESPACE = "trek"

        fun body(account: String, ask: PhoneAsk): JsonObject = buildJsonObject {
            put("model", ask.model)
            put("instructions", ask.system)
            put("input", JsonArray(ask.messages.flatMap { input(it, account, ask.model) }))
            put("store", false)
            put("stream", true)
            // What it reasoned comes back sealed, to send along next time: nothing is stored there.
            put("include", buildJsonArray { add("reasoning.encrypted_content") })
            put("reasoning", buildJsonObject {
                put("summary", "auto")
                if (!ask.effort.isNullOrEmpty()) put("effort", ask.effort)
            })
            if (ask.tools.isNotEmpty()) {
                put("tools", buildJsonArray {
                    add(buildJsonObject {
                        put("type", "namespace"); put("name", NAMESPACE); put("description", "What Trek can do on this device.")
                        put("tools", buildJsonArray {
                            ask.tools.forEach {
                                add(buildJsonObject {
                                    put("type", "function"); put("name", it.name); put("description", it.description)
                                    put("parameters", it.schemaObject); put("strict", false)
                                })
                            }
                        })
                    })
                })
                if (ask.final) put("tool_choice", "none")
            }
        }

        /** One message as input items. */
        fun input(m: PhoneMessage, account: String, model: String): List<JsonObject> = when (m.role) {
            PhoneMessage.Role.USER -> listOf(buildJsonObject {
                put("type", "message"); put("role", "user")
                put("content", buildJsonArray {
                    add(textBlock("input_text", m.text.ifEmpty { "What's in this picture?" }))
                    m.pictures.forEach { add(buildJsonObject { put("type", "input_image"); put("image_url", "data:${it.mime};base64,${it.base64}") }) }
                })
            })
            PhoneMessage.Role.TOOL -> listOf(buildJsonObject {
                put("type", "function_call_output"); put("call_id", m.call?.id.orEmpty()); put("output", m.text.ifEmpty { "(empty)" })
            })
            PhoneMessage.Role.ASSISTANT -> asItCame(m, account, model) ?: buildList {
                // Another provider's answer (the thread changed model): its words and calls.
                if (m.text.isNotEmpty() || m.calls.isEmpty()) add(buildJsonObject {
                    put("type", "message"); put("role", "assistant")
                    put("content", buildJsonArray { add(textBlock("output_text", m.text.ifEmpty { "…" })) })
                })
                m.calls.forEach { c ->
                    add(buildJsonObject {
                        put("type", "function_call"); put("call_id", c.id); put("namespace", NAMESPACE); put("name", c.name); put("arguments", c.arguments)
                    })
                }
            }
        }

        private fun asItCame(m: PhoneMessage, account: String, model: String): List<JsonObject>? {
            val kept = m.raw?.let(Kept::of) ?: return null
            // Reasoning is sealed for the account and model that wrote it; another can't open it.
            val same = kept.account == account && kept.model == model
            val items = kept.items.filter { it.text("type") != "reasoning" || (same && it.text("encrypted_content") != null) }
            // Only an answer whose calls are the ones the conversation answers.
            val calls = items.filter { it.text("type") == "function_call" }.mapNotNull { it.text("call_id") }
            return items.takeIf { it.isNotEmpty() && calls.toSet() == m.calls.map { c -> c.id }.toSet() }
        }

        /** A refusal before the stream opened: OpenAI's error object, or `{"detail":…}`. */
        fun failure(status: Int, body: String): PhoneProviderError {
            val o = parseObject(body)
            val e = o?.obj("error")
            return failure(e?.text("code"), e?.text("param"), e?.text("message") ?: o?.text("detail").orEmpty(), status)
        }

        fun failure(code: String?, param: String?, detail: String, status: Int?): PhoneProviderError {
            fun only(s: String) = PhoneProviderError(s)
            fun words(s: String) = PhoneProviderError(if (detail.isEmpty()) s else "$s $detail")
            val settings = "Settings › ${ThisDevice.NAME} › ChatGPT"
            when (code) {
                "subscription_sharing_usage_limit_exceeded" -> return Limit()
                "subscription_sharing_user_not_eligible" -> return words("This ChatGPT account or workspace can't use its plan in other apps.")
                "subscription_sharing_usage_unavailable", "subscription_sharing_user_unavailable" ->
                    return only("ChatGPT can't check your plan right now. Try again in a few minutes.")
                "subscription_sharing_unsupported_capability" -> return words("Your ChatGPT plan doesn't take this request${param?.let { " ($it)" }.orEmpty()}.")
                "subscription_sharing_invalid_user" -> return only("ChatGPT didn't accept the sign-in. Sign in again in $settings.")
                "chatpass_v2_scope_not_authorized", "chatpass_v2_invalid_authorization_context" ->
                    return only("Trek isn't allowed to use this ChatGPT plan. Turn it on in $settings.")
                "context_length_exceeded" -> return only("The conversation is longer than this model can hold. Start a new thread, or pick a model with a larger window.")
                "rate_limit_exceeded" -> return words("ChatGPT is getting requests too fast. Try again in a minute.")
                "server_is_overloaded", "slow_down" -> return only("ChatGPT is overloaded right now. Try again shortly.")
            }
            return when (status) {
                401 -> only("ChatGPT didn't accept the sign-in. Sign in again in $settings.")
                403 -> words("ChatGPT won't run this here.")
                404 -> words("ChatGPT doesn't offer that model on this account. Pick another in the model menu.")
                413 -> words("The message is too large for ChatGPT (pictures count).")
                429 -> words("ChatGPT is getting requests too fast. Try again in a minute.")
                503 -> only("ChatGPT can't take requests right now. Try again in a few minutes.")
                in 500..599 -> only("ChatGPT is having trouble right now ($status). Try again shortly.")
                else -> only(detail.ifEmpty { "ChatGPT refused the request." })
            }
        }
    }
}

/** Reads the Responses API's events into [PhoneEvent]s, keeping the answer's items whole. */
class ResponsesStream(private val account: String, private val model: String) {
    /** Finished items by their place in the answer. */
    private val items = sortedMapOf<Int, JsonObject>()
    private var refused = false
    /** Words came as they were written (a server may send only the whole). */
    private var streamed = false
    var completed = false
        private set

    fun take(payload: String): List<PhoneEvent> {
        val o = parseObject(payload) ?: return emptyList()
        fun delta() = o.text("delta").orEmpty()
        when (o.text("type")) {
            "response.output_text.delta", "response.refusal.delta" -> {
                if (o.text("type") == "response.refusal.delta") refused = true
                streamed = true
                return listOfNotNull(delta().ifEmpty { null }?.let(PhoneEvent::Text))
            }
            // Its summary comes in parts, each a paragraph.
            "response.reasoning_summary_part.added" -> return if ((o.int("summary_index") ?: 0) > 0) listOf(PhoneEvent.Reasoning("\n\n")) else emptyList()
            "response.reasoning_summary_text.delta" -> return listOfNotNull(delta().ifEmpty { null }?.let(PhoneEvent::Reasoning))
            "response.output_item.done" -> {
                val item = o.obj("item") ?: return emptyList()
                items[o.int("output_index") ?: items.size] = item
                if (item.text("type") != "function_call") return emptyList()
                val name = item.text("name")
                val call = item.text("call_id")
                if (name.isNullOrEmpty() || call.isNullOrEmpty()) throw PhoneProviderError("ChatGPT asked for a tool without naming it, so nothing was run.")
                return listOf(PhoneEvent.Call(PhoneToolCall(call, name, item.text("arguments").orEmpty().trim().ifEmpty { "{}" })))
            }
            "response.completed" -> {
                completed = true
                val r = o.obj("response")
                val usage = r?.obj("usage")
                val kept = items.values.toList().ifEmpty { r?.objects("output").orEmpty() }
                // Words that came only whole.
                val whole: List<PhoneEvent> = if (streamed) emptyList() else kept.filter { it.text("type") == "message" }.mapNotNull { m ->
                    m.objects("content").orEmpty().mapNotNull { it.text("text") ?: it.text("refusal") }.joinToString("").ifEmpty { null }?.let(PhoneEvent::Text)
                }
                return whole + PhoneEvent.Done(
                    ResponsesProvider.Kept(account, model, kept).raw, usage?.int("input_tokens") ?: 0, usage?.int("output_tokens") ?: 0, refused,
                )
            }
            "response.failed" -> {
                val e = o.obj("response")?.obj("error")
                throw ResponsesProvider.failure(e?.text("code"), null, e?.text("message").orEmpty(), null)
            }
            "response.incomplete" -> throw PhoneProviderError(
                when (o.obj("response")?.obj("incomplete_details")?.text("reason")) {
                    "content_filter" -> "OpenAI's filter stopped this answer."
                    "max_output_tokens" -> "The answer reached its length limit. Ask it to carry on."
                    else -> "ChatGPT stopped before the answer was finished. Try again."
                },
            )
            "error" -> {
                val e = o.obj("error") ?: o
                throw ResponsesProvider.failure(e.text("code"), e.text("param"), e.text("message").orEmpty(), o.int("status"))
            }
        }
        return emptyList()
    }
}
