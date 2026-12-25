package dev.trek.mobile.proto

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.put

data class TurnDiff(val thread: String, val item: String, val path: String) : ClientMessage {
    override fun encode(id: String?) = obj("turn_diff", id) {
        put("thread_id", thread)
        put("item_id", item)
        put("path", path)
    }
}

data class GetToolOutput(val thread: String, val call: String) : ClientMessage {
    override fun encode(id: String?) = obj("tool_output", id) {
        put("thread_id", thread)
        put("call_id", call)
    }
}

@Serializable
data class ToolOutput(val thread_id: String, val call_id: String, val output: String, val total: Long) {
    override fun toString() = "ToolOutput(total=$total)"
}
