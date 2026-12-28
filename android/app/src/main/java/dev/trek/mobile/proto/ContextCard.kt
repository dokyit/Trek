package dev.trek.mobile.proto

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.put

/** What fills a thread's context window, part by part (feature `context_card`). */
data class AskContextCard(val threadId: String) : ClientMessage {
    override fun encode(id: String?) = obj("context_card", id) { put("thread_id", threadId) }
}

/** The reply to `context_card`: the card the computer's context ring opens. Its split is an estimate. */
@Serializable
data class ContextCard(
    val thread_id: String? = null,
    val used: Long = 0,
    val window: Long = 0,
    /** What the agent keeps free so compacting has room. */
    val reserved: Long = 0,
    val parts: List<ContextPart> = emptyList(),
    /** ready · running · busy (a turn runs, or it's paused) · none (nothing to compact). */
    val compact: String = "none",
) {
    /** What fills the window: the parts before what's free and what the agent keeps back. */
    val filled: List<ContextPart> get() = parts.filter { it.kind != "free" && it.kind != "reserved" }

    /** Free until auto-compact. */
    val free: Long get() = parts.firstOrNull { it.kind == "free" }?.tokens ?: maxOf(0, window - used - reserved)

    /** Kept back so compacting has room. */
    val held: Long get() = parts.firstOrNull { it.kind == "reserved" }?.tokens ?: reserved
}

/** One segment: `system`, `mcp`, `skills`, `messages`, `free`, `reserved`, or one this app doesn't know. */
@Serializable
data class ContextPart(val kind: String = "", val label: String = "", val tokens: Long = 0)
