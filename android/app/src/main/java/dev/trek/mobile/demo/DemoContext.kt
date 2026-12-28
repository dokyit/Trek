package dev.trek.mobile.demo

import dev.trek.mobile.proto.ContextCard
import dev.trek.mobile.proto.ContextPart
import dev.trek.mobile.proto.ContextUse

/** The context card for [c], split as the iPhone's demo splits it. */
internal fun demoContextCard(c: ContextUse, busy: Boolean): ContextCard {
    val reserved = minOf(c.window / 30, c.window - c.used)
    val system = 21_000L
    val mcp = 9_000L
    val skills = 1_200L
    return ContextCard(
        used = c.used, window = c.window, reserved = reserved, compact = if (busy) "busy" else "ready",
        parts = listOf(
            ContextPart("system", "System", system),
            ContextPart("mcp", "MCP servers", mcp),
            ContextPart("skills", "Skills", skills),
            ContextPart("messages", "Messages", maxOf(0, c.used - system - mcp - skills)),
            ContextPart("free", "Free", maxOf(0, c.window - c.used - reserved)),
            ContextPart("reserved", "Reserved for compacting", reserved),
        ),
    )
}
