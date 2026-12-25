package dev.trek.mobile.phone

import dev.trek.mobile.model.ModelNaming
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.ProducerScope
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.channelFlow
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okhttp3.Call
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import okio.BufferedSource

internal val JSON = "application/json".toMediaType()
internal fun JsonObject.body(): RequestBody = toString().toRequestBody(JSON)

/** At most this much of an error's words is read. */
internal const val MAX_ERROR_BYTES = 20_000L

internal fun Response.errorWords(): String {
    val s = body?.source() ?: return ""
    s.request(MAX_ERROR_BYTES)
    return s.buffer.snapshot(minOf(s.buffer.size, MAX_ERROR_BYTES).toInt()).utf8()
}

/** Opens calls for one answer; the one under way stops when nobody waits for the answer any more. */
internal class Opener(private val http: OkHttpClient) {
    @Volatile private var call: Call? = null
    @Volatile private var over = false

    fun open(request: Request): Response {
        val c = http.newCall(request)
        call = c
        if (over) c.cancel()
        return c.execute()
    }

    fun stop() {
        over = true
        call?.cancel()
    }
}

/** An answer read off the network, line by line, on a thread of its own. `name`: whose it is, for what's said when it can't be reached. */
internal fun streamed(
    http: OkHttpClient, unreached: (IOException) -> String, read: suspend ProducerScope<PhoneEvent>.(Opener) -> Unit,
): Flow<PhoneEvent> = channelFlow {
    val opener = Opener(http)
    launch(Dispatchers.IO) {
        try {
            read(opener)
            channel.close()
        } catch (e: CancellationException) {
            throw e
        } catch (e: IOException) {
            // Stopped by whoever asked, not by the network.
            ensureActive()
            channel.close(PhoneProviderError(unreached(e)))
        } catch (e: Exception) {
            channel.close(e as? PhoneProviderError ?: PhoneProviderError("The answer couldn't be read."))
        }
    }
    awaitClose { opener.stop() }
}

internal inline fun BufferedSource.eachLine(take: (String) -> Boolean) {
    while (true) if (!take(readUtf8Line() ?: return)) return
}

/** Anthropic's Messages API, streamed: the request the desktop makes (`anthropic_body` in direct.rs). */
class AnthropicProvider(private val key: String, private val http: OkHttpClient, private val endpoint: String = "https://api.anthropic.com/v1/messages") : PhoneProvider {
    override fun answer(ask: PhoneAsk): Flow<PhoneEvent> = streamed(http, { "Anthropic couldn't be reached: ${it.words()}" }) { opener ->
        opener.open(
            Request.Builder().url(endpoint).header("x-api-key", key).header("anthropic-version", "2023-06-01")
                .header("anthropic-beta", "$FALLBACK_BETA,$BINDING_BETA").post(body(ask).body().once()).build(),
        ).use { response ->
            if (response.code != 200) {
                val said = response.errorWords()
                val words = explain(response.code, said)
                throw if (ranOut(response.code, said)) PhoneLimitReached(words) else PhoneProviderError(words)
            }
            val parser = AnthropicStream()
            var event = ""
            response.body!!.source().eachLine { line ->
                if (line.startsWith("event:")) event = line.drop(6).trim()
                else if (line.startsWith("data:")) for (out in parser.take(event, line.drop(5))) send(out)
                true
            }
            if (!parser.finished) throw PhoneProviderError("The answer from Anthropic stopped part way.")
        }
    }

    companion object {
        const val FALLBACK_BETA = "server-side-fallback-2026-07-01"
        /** Lets a request say what happens to thinking that no longer matches what came before it. */
        const val BINDING_BETA = "thinking-binding-controls-2026-08-01"

        /**
         * What the model is told after its answer was stopped, in Anthropic's words (`DECLINED_NOTE`
         * in direct/failure.rs).
         */
        const val DECLINED_NOTE = "Your response above was stopped by a safety classifier \u2014 this is not a tool or API error. The rest of it was withheld, and tool calls in it that had not finished did not run. Do not produce that content again, even reworded. Assume the stop was right. Tell the person that an automated safety check stopped the response and don't guess why it happened."

        /** Added when the answer before was stopped too, after work that's kept (`DECLINED_AGAIN`). */
        const val DECLINED_AGAIN = " It stopped the answer before this one too. The work done for that one is still in the conversation, so the next answer may be stopped as well. Another model can carry on from it."

        fun body(ask: PhoneAsk): JsonObject = buildJsonObject {
            // Each message as Anthropic's blocks; tool answers go in a user message, and messages of
            // the same role in a row (a tool's answer, then what the user typed after a stop) join.
            val msgs = mutableListOf<Pair<String, List<JsonObject>>>()
            for (m in ask.messages) {
                val role = if (m.role == PhoneMessage.Role.ASSISTANT) "assistant" else "user"
                val last = msgs.lastOrNull()
                if (last != null && last.first == role) {
                    // Tool answers first: Anthropic wants them at the start of the message.
                    msgs[msgs.lastIndex] = role to (last.second + blocks(m)).sortedBy { if (it.text("type") == "tool_result") 0 else 1 }
                } else {
                    msgs += role to blocks(m)
                }
            }
            val ephemeral = buildJsonObject { put("type", "ephemeral") }
            put("model", ask.model)
            // All these models can write; thinking counts too, and only what's written is billed.
            put("max_tokens", 128_000)
            put("stream", true)
            put("system", buildJsonArray { add(buildJsonObject { put("type", "text"); put("text", ask.system); put("cache_control", ephemeral) }) })
            put("messages", buildJsonArray { msgs.forEach { (role, content) -> add(buildJsonObject { put("role", role); put("content", JsonArray(content)) }) } })
            put("cache_control", ephemeral)
            // A thread whose tools or instructions changed (web reading switched off, an update) goes on
            // without its earlier thinking, rather than being refused.
            put("thinking", buildJsonObject {
                put("type", "adaptive"); put("display", "summarized")
                put("block_binding", buildJsonObject { put("prefix_mismatch_behavior", "drop_block") })
            })
            put("output_config", buildJsonObject {
                put("effort", ask.effort?.takeIf { it in PhoneAgents.CLAUDE_EFFORTS } ?: PhoneAgents.claudeEffort(ask.model) ?: "medium")
            })
            put("fallbacks", "default")
            if (ask.tools.isNotEmpty()) {
                put("tools", buildJsonArray {
                    ask.tools.forEach { add(buildJsonObject { put("name", it.name); put("description", it.description); put("input_schema", it.schemaObject) }) }
                })
                if (ask.final) put("tool_choice", buildJsonObject { put("type", "none") })
            }
        }

        /** One message's content blocks. */
        fun blocks(m: PhoneMessage): List<JsonObject> = when (m.role) {
            PhoneMessage.Role.ASSISTANT -> {
                val kept = m.raw?.let { parseJson(it) as? JsonArray }?.filterIsInstance<JsonObject>().orEmpty()
                // Another provider's answer (the thread changed model): its words and calls.
                kept.ifEmpty {
                    buildList {
                        if (m.text.isNotEmpty() || m.calls.isEmpty()) add(textBlock("text", m.text.ifEmpty { "…" }))
                        m.calls.forEach { c -> add(buildJsonObject { put("type", "tool_use"); put("id", c.id); put("name", c.name); put("input", c.input) }) }
                    }
                }
            }
            PhoneMessage.Role.TOOL -> listOf(buildJsonObject {
                put("type", "tool_result")
                put("tool_use_id", m.call?.id.orEmpty())
                put("content", m.text.ifEmpty { "(empty)" })
                if (m.failed) put("is_error", true)
            })
            PhoneMessage.Role.USER -> m.pictures.map { p ->
                buildJsonObject {
                    put("type", "image")
                    put("source", buildJsonObject { put("type", "base64"); put("media_type", p.mime); put("data", p.base64) })
                }
            } + textBlock("text", m.text.ifEmpty { "(picture)" })
        }

        /** The account's credit or its own spending limit is used up, as against going too fast. */
        fun ranOut(status: Int, body: String): Boolean {
            val l = body.lowercase()
            return status == 402 || (status == 400 && ("credit balance is too low" in l || "api usage limits" in l))
        }

        /** An error answer in words, as `direct/failure.rs` tells them apart. */
        fun explain(status: Int, body: String): String {
            val detail = parseObject(body)?.obj("error")?.text("message").orEmpty()
            return when (status) {
                401 -> "Anthropic refused the API key. Check it in Settings › ${ThisDevice.NAME}."
                403 -> "This API key isn't allowed to do that. $detail"
                404 -> "Anthropic doesn't know that model on this key. $detail"
                413 -> "The message is too large for Anthropic (pictures count). $detail"
                429 -> "Anthropic's rate limit for this key was reached. Try again in a minute. $detail"
                529, 503 -> "Anthropic is overloaded right now. Try again shortly."
                400 -> detail.ifEmpty { "Anthropic refused the request." }
                else -> "Anthropic answered with an error ($status). $detail"
            }.trim()
        }
    }
}

/**
 * Reads Anthropic's server-sent events into [PhoneEvent]s, keeping the content blocks whole. Tool
 * calls are given at the end, once it's known that the answer they're in stands.
 */
class AnthropicStream {
    private val blocks = sortedMapOf<Int, JsonObject>()
    private var input = 0
    private var output = 0
    private var stop: String? = null
    private var stopDetails: JsonObject? = null
    /** Some thinking has been shown, and a new stretch of it has begun since. */
    private var thought = false
    private var newThought = false
    var finished = false
        private set
    /** A tool call's input as it arrives, by block. */
    private val partial = mutableMapOf<Int, String>()

    private fun grow(i: Int, key: String, by: String) {
        val b = blocks[i] ?: return
        blocks[i] = JsonObject(b + (key to JsonPrimitive(b.text(key).orEmpty() + by)))
    }

    fun take(event: String, data: String): List<PhoneEvent> {
        val o = parseObject(data) ?: return emptyList()
        when (o.text("type") ?: event) {
            "message_start" -> input = o.obj("message")?.obj("usage")?.let { u ->
                listOf("input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens").sumOf { u.int(it) ?: 0 }
            } ?: 0
            "content_block_start" -> {
                val block = o.obj("content_block") ?: return emptyList()
                blocks[o.int("index") ?: return emptyList()] = block
                when (block.text("type")) {
                    "thinking" -> newThought = thought
                    "fallback" -> return listOf(PhoneEvent.Notice(tookOver(block)))
                }
            }
            "content_block_delta" -> {
                val i = o.int("index") ?: return emptyList()
                val d = o.obj("delta") ?: return emptyList()
                if (i !in blocks) return emptyList()
                when (d.text("type")) {
                    "text_delta" -> d.text("text").orEmpty().let { grow(i, "text", it); return listOf(PhoneEvent.Text(it)) }
                    "thinking_delta" -> {
                        val t = d.text("thinking").orEmpty()
                        grow(i, "thinking", t)
                        if (t.isEmpty()) return listOf(PhoneEvent.Reasoning(""))
                        // Each stretch of thinking is a paragraph of its own.
                        val said = if (newThought) "\n\n$t" else t
                        thought = true
                        newThought = false
                        return listOf(PhoneEvent.Reasoning(said))
                    }
                    "signature_delta" -> grow(i, "signature", d.text("signature").orEmpty())
                    "input_json_delta" -> partial[i] = partial[i].orEmpty() + d.text("partial_json").orEmpty()
                }
            }
            "content_block_stop" -> {
                // A tool call is whole when its block ends: its input, read from the pieces.
                val i = o.int("index") ?: return emptyList()
                val b = blocks[i]?.takeIf { it.text("type") == "tool_use" } ?: return emptyList()
                val whole = parseObject(partial[i].orEmpty().ifEmpty { "{}" }) ?: JsonObject(emptyMap())
                blocks[i] = JsonObject(b + ("input" to whole))
            }
            "message_delta" -> {
                o.obj("delta")?.text("stop_reason")?.let { stop = it }
                o.obj("delta")?.obj("stop_details")?.let { stopDetails = it }
                o.obj("usage")?.int("output_tokens")?.let { output = it }
            }
            "message_stop" -> {
                finished = true
                // A stopped answer keeps only its words (the host has them): its thinking and calls aren't
                // to be sent back.
                if (stop == "refusal") return listOf(PhoneEvent.Declined(declined(stopDetails)), PhoneEvent.Done(null, input, output, refused = true))
                var kept = sentBack(blocks.values.toList())
                val out = mutableListOf<PhoneEvent>()
                if (stop in CUT_OFF) {
                    // The last call may be cut off in the middle, so none of them run.
                    kept = kept.filter { it.text("type") != "tool_use" }
                    out += PhoneEvent.Notice(
                        if (stop == "max_tokens") "The answer reached the most the model can write at once, so it may stop part way. Send a message to carry on."
                        else "The answer stopped part way. Send a message to carry on, or start a new thread if this one has grown very long.",
                    )
                }
                for (b in kept) if (b.text("type") == "tool_use") {
                    out += PhoneEvent.Call(PhoneToolCall(b.text("id") ?: PhoneToolCall.newId(), b.text("name").orEmpty(), (b.obj("input") ?: JsonObject(emptyMap())).toString()))
                }
                val says = kept.any { it.text("type") == "text" || it.text("type") == "tool_use" }
                return out + PhoneEvent.Done(if (says) JsonArray(kept).toString() else null, input, output)
            }
            "error" -> {
                val e = o.obj("error")
                throw PhoneProviderError(
                    if (e?.text("type") == "overloaded_error") "Anthropic is overloaded right now. Try again shortly."
                    else e?.text("message") ?: "Anthropic stopped with an error.",
                )
            }
        }
        return emptyList()
    }
    companion object {
        private val CUT_OFF = listOf("max_tokens", "model_context_window_exceeded", "schema_enforcement_failed")

        /**
         * An answer's blocks as they go back: where another model took over, what the first one thought
         * and called before that stays out (`sent_back` in direct.rs).
         */
        internal fun sentBack(blocks: List<JsonObject>): List<JsonObject> {
            val last = blocks.indexOfLast { it.text("type") == "fallback" }
            return blocks.filterIndexed { i, b -> i >= last || b.text("type") == "text" || b.text("type") == "fallback" }
        }

        /** Which model answers now, and why (`fallback_notice` in direct.rs). */
        private fun tookOver(block: JsonObject): String {
            fun name(side: String) = block.obj(side)?.text("model")?.let(ModelNaming::display)
            return "${name("from") ?: "The model"}'s safety check stopped its answer, so ${name("to") ?: "another model"} is answering instead."
        }

        /** Why an answer was stopped, in words (`declined` in direct/failure.rs). */
        fun declined(details: JsonObject?): String {
            val category = details?.text("category")
            if (category == "reasoning_extraction") {
                return "Claude's safety check stopped this answer: it read the request as asking for the model's private reasoning word for word. Ask for a short explanation instead."
            }
            val about = when (category) {
                "cyber" -> "cybersecurity"
                "cryptanalysis" -> "breaking cryptography"
                "bio" -> "biology"
                "frontier_llm" -> "building large AI models"
                else -> null
            }
            val why = "Claude's safety check stopped this answer" + (about?.let { ", under its rules on $it." } ?: ".")
            return "$why It can stop harmless requests too: say it another way, or pick another model."
        }
    }
}
