package dev.trek.mobile.phone

import java.io.IOException
import kotlinx.coroutines.flow.Flow
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okhttp3.OkHttpClient
import okhttp3.Request

/** OpenAI's Chat Completions, streamed: every provider but Anthropic, and the user's own servers. */
class OpenAIChatProvider(
    private val provider: PhoneProviderInfo,
    private val key: String,
    private val http: OkHttpClient,
    /**
     * How much of the account is used, where its service says: asked when it's refused for going too
     * fast, which some also say at a plan's limit.
     */
    private val usage: (suspend () -> AccountUsage?)? = null,
    /** A sign-in's token as it is now, in place of `key`; `refused`, the one that just wasn't taken. */
    private val renewed: (suspend (refused: String?) -> String?)? = null,
) : PhoneProvider {
    override fun answer(ask: PhoneAsk): Flow<PhoneEvent> = streamed(http, ::unreached) { opener ->
        // None: signed out, or removed, since the turn began.
        var key = if (renewed == null) key else renewed.invoke(null) ?: throw SignIns.ended(provider.id)
        var again = renewed != null
        var offered = ask.tools
        while (true) {
            val request = Request.Builder().url(provider.baseURL + "/chat/completions").header("Accept", "text/event-stream")
                .apply {
                    if (key.isNotEmpty()) header("Authorization", "Bearer $key")
                    if (!provider.id.startsWith(CustomServers.PREFIX)) header("User-Agent", PhoneCatalog.userAgent)
                    if (provider.id == "opencode-go" && ask.thread != null) header("x-opencode-session", ask.thread)
                    if (provider.id == "openrouter") header("HTTP-Referer", "https://trekdesktop.com").header("X-Title", "Trek")
                }
                .post(body(provider, ask.copy(tools = offered)).body().once()).build()
            val response = opener.open(request)
            if (response.code != 200) {
                val said = response.use { it.errorWords() }
                // A model that takes no tools (many on one's own server) answers without.
                if ((response.code == 400 || response.code == 422) && offered.isNotEmpty() && refusesTools(said)) {
                    offered = emptyList()
                    continue
                }
                // A sign-in's token can be ended before its time: a new one, once.
                if (response.code == 401 && again) {
                    again = false
                    val new = renewed?.invoke(key)
                    if (new != null && new != key) {
                        key = new
                        continue
                    }
                }
                limit(response.code, said)?.let { throw it }
                throw PhoneProviderError(explain(provider, response.code, said, signedIn = renewed != null))
            }
            response.use { r ->
                val parser = OpenAIChatStream()
                r.body!!.source().eachLine { line ->
                    if (line.startsWith("data:")) for (out in parser.take(line.drop(5).trim(), provider.name)) send(out)
                    !parser.finished
                }
                for (out in parser.finish(provider.name)) send(out)
                if (!parser.sawFinish) throw PhoneProviderError("The answer from ${provider.name} stopped part way.")
            }
            return@streamed
        }
    }

    /** The account ran out (its plan's limit, its credit), as against going too fast. */
    private suspend fun limit(status: Int, body: String): PhoneLimitReached? {
        if (status != 402 && status != 429 && !(status == 403 && usage != null)) return null
        val l = body.lowercase()
        val says = status == 402 || (status == 429 && listOf("usage limit", "insufficient_quota", "credit balance", "usage balance").any { it in l })
        val now = usage?.invoke()
        if (!says && now?.out != true) return null
        return PhoneLimitReached(explain(provider, 402, body), now?.takeIf { it.out }?.resets)
    }

    private fun unreached(e: IOException): String {
        val host = runCatching { provider.baseURL.asUrl().host }.getOrNull()
        return if (provider.id.startsWith(CustomServers.PREFIX) && host != null) CustomServerCheck.words(e, provider.blurb, host)
        else "${provider.name} couldn't be reached: ${e.words()}"
    }

    companion object {
        fun body(provider: PhoneProviderInfo, ask: PhoneAsk): JsonObject = buildJsonObject {
            put("model", ask.model)
            put("messages", buildJsonArray {
                add(buildJsonObject { put("role", "system"); put("content", ask.system) })
                ask.messages.forEach { add(message(it, provider)) }
            })
            put("stream", true)
            if (provider.streamUsage) put("stream_options", buildJsonObject { put("include_usage", true) })
            if (ask.tools.isNotEmpty()) {
                put("tools", JsonArray(ask.tools.map { it.openAIFunction }))
                if (ask.final) put("tool_choice", "none")
            }
            if (!ask.effort.isNullOrEmpty()) when (provider.id) {
                "openrouter", "kilo" -> put("reasoning", buildJsonObject { put("effort", ask.effort) })
                "openai", "google", HuggingFace.ID, "nanogpt", "opencode-go", "kimi-code" -> put("reasoning_effort", ask.effort)
            }
        }

        private fun message(m: PhoneMessage, provider: PhoneProviderInfo): JsonObject = buildJsonObject {
            when (m.role) {
                PhoneMessage.Role.USER -> {
                    put("role", "user")
                    if (m.pictures.isEmpty()) put("content", m.text.ifEmpty { "(picture)" })
                    else put("content", buildJsonArray {
                        add(textBlock("text", m.text.ifEmpty { "What's in this picture?" }))
                        m.pictures.forEach { p ->
                            add(buildJsonObject {
                                put("type", "image_url")
                                put("image_url", buildJsonObject { put("url", "data:${p.mime};base64,${p.base64}") })
                            })
                        }
                    })
                }
                PhoneMessage.Role.ASSISTANT -> {
                    put("role", "assistant")
                    if (m.calls.isEmpty()) put("content", m.text)
                    else {
                        put("content", if (m.text.isEmpty()) JsonNull else JsonPrimitive(m.text))
                        put("tool_calls", buildJsonArray {
                            m.calls.forEach { c ->
                                add(buildJsonObject {
                                    put("id", c.id)
                                    put("type", "function")
                                    put("function", buildJsonObject { put("name", c.name); put("arguments", c.arguments) })
                                    c.extra?.let(::parseJson)?.let { put("extra_content", it) }
                                })
                            }
                        })
                        // DeepSeek refuses a tool call sent back without the reasoning that led to it
                        // while thinking is on; any text will do where none was kept (`direct.rs`).
                        if (provider.id == "deepseek") put("reasoning_content", m.reasoning?.ifEmpty { null } ?: " ")
                    }
                }
                PhoneMessage.Role.TOOL -> {
                    put("role", "tool")
                    put("tool_call_id", m.call?.id.orEmpty())
                    put("content", m.text.ifEmpty { "(empty)" })
                }
            }
        }

        /** "… does not support tools", as Ollama, vLLM and Hugging Face's providers say it. */
        fun refusesTools(body: String): Boolean {
            val l = body.lowercase()
            return ("tool" in l || "function call" in l) &&
                listOf("not support", "n't support", "unsupported", "not enabled", "--jinja", "--enable-auto-tool-choice").any { it in l }
        }

        /** An error answer in words (`direct/failure.rs`'s classes). */
        fun explain(provider: PhoneProviderInfo, status: Int, body: String, signedIn: Boolean = false): String {
            // `{"error":{"message":…}}`, `{"message":…}`, `{"detail":…}`, or Google's `[{"error":{"message":…}}]`.
            val json = parseJson(body)
            val o = json as? JsonObject ?: (json as? JsonArray)?.firstOrNull() as? JsonObject
            val detail = o?.obj("error")?.text("message") ?: o?.text("error") ?: o?.text("message") ?: o?.text("detail") ?: ""
            val name = provider.name
            val own = when {
                status == 401 && signedIn -> "$name refused the sign-in. Sign in again in Settings › ${ThisDevice.NAME} › $name."
                status == 402 && provider.pays == PhoneProviderInfo.Pays.PLAN -> "Your $name plan's usage limit was reached. $detail"
                provider.id.startsWith(CustomServers.PREFIX) -> when (status) {
                    401, 403 -> "$name refused the key, or wants one. Check it in Settings › ${ThisDevice.NAME}. $detail"
                    404 -> "$name doesn't have that model. Pick another in the model menu. $detail"
                    400, 422 -> if (detail.isEmpty()) "$name refused the request." else "$name: $detail"
                    in 500..599 -> "$name answered with an error of its own ($status). $detail"
                    else -> null
                }
                provider.id == HuggingFace.ID -> when (status) {
                    401 -> "Hugging Face refused the sign-in. Connect it again in Settings › ${ThisDevice.NAME}."
                    402 -> "Your Hugging Face credits for this month are used up. Add credits in your Hugging Face settings. $detail"
                    403 -> "Your Hugging Face token may not run models. Make one that can, or sign in, in Settings › ${ThisDevice.NAME}. $detail"
                    else -> null
                }
                else -> null
            }
            return (own ?: when (status) {
                401 -> "$name refused the API key. Check it in Settings › ${ThisDevice.NAME}."
                402 -> "$name says the account is out of credit. $detail"
                403 -> "This key isn't allowed to do that on $name. $detail"
                404 -> "$name doesn't know that model on this key. $detail"
                413 -> "The message is too large for $name (pictures count). $detail"
                429 -> "$name's rate limit for this key was reached. Try again in a minute. $detail"
                in 500..599 -> "$name is having trouble right now ($status). Try again shortly."
                400, 422 -> detail.ifEmpty { "$name refused the request." }
                else -> "$name answered with an error ($status). $detail"
            }).trim()
        }
    }
}

/**
 * Reads Chat Completions' stream chunks into [PhoneEvent]s, putting each tool call back together
 * from its pieces (they arrive by `index`, the arguments a few characters at a time).
 */
class OpenAIChatStream {
    private data class Partial(val id: String = "", val name: String = "", val arguments: String = "", val extra: String? = null)
    private val calls = sortedMapOf<Int, Partial>()
    private var input = 0
    private var output = 0
    /** The last `finish_reason` given (`stop`, `tool_calls`, `length`…). */
    private var finishReason: String? = null
    var finished = false
        private set
    /** A `finish_reason` or `[DONE]` arrived: the answer is whole. */
    var sawFinish = false
        private set

    fun take(payload: String, provider: String): List<PhoneEvent> {
        if (payload == "[DONE]") {
            sawFinish = true
            finished = true
            return emptyList()
        }
        val o = parseObject(payload) ?: return emptyList()
        o.obj("error")?.let { e -> throw PhoneProviderError(e.text("message")?.let { "$provider: $it" } ?: "$provider stopped with an error.") }
        o.obj("usage")?.let { u ->
            input = u.int("prompt_tokens") ?: input
            output = u.int("completion_tokens") ?: output
        }
        val out = mutableListOf<PhoneEvent>()
        for (choice in o.objects("choices").orEmpty()) {
            val delta = choice.obj("delta") ?: JsonObject(emptyMap())
            (delta.text("reasoning_content") ?: delta.text("reasoning"))?.ifEmpty { null }?.let { out += PhoneEvent.Reasoning(it) }
            delta.text("content")?.ifEmpty { null }?.let { out += PhoneEvent.Text(it) }
            delta.objects("tool_calls").orEmpty().forEachIndexed { n, c ->
                val i = c.int("index") ?: n
                val f = c.obj("function")
                val p = calls[i] ?: Partial()
                calls[i] = Partial(
                    id = c.text("id")?.ifEmpty { null } ?: p.id,
                    name = f?.text("name")?.ifEmpty { null } ?: p.name,
                    arguments = p.arguments + f?.text("arguments").orEmpty(),
                    extra = c["extra_content"]?.takeIf { it !is JsonNull }?.toString() ?: p.extra,
                )
            }
            choice.text("finish_reason")?.ifEmpty { null }?.let { sawFinish = true; finishReason = it }
        }
        return out
    }

    /**
     * The calls the answer made, then its end. A call from an answer cut off at its length limit, or
     * one without a tool's name, is never run: the answer fails instead.
     */
    fun finish(provider: String): List<PhoneEvent> {
        val parts = calls.values.toList()
        calls.clear()
        if (parts.isNotEmpty() && finishReason == "length") {
            throw PhoneProviderError("The answer from $provider reached its length limit in the middle of a tool call, so the tool wasn't run.")
        }
        if (parts.any { it.name.isEmpty() }) throw PhoneProviderError("$provider asked for a tool without naming it, so nothing was run.")
        return parts.map { p ->
            PhoneEvent.Call(PhoneToolCall(p.id.ifEmpty { PhoneToolCall.newId() }, p.name, p.arguments.trim().ifEmpty { "{}" }, p.extra))
        } + PhoneEvent.Done(null, input, output)
    }
}
