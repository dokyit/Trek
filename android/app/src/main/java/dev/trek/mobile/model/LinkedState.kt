package dev.trek.mobile.model

import dev.trek.mobile.proto.*

enum class LinkedState(val label: String) {
    Working("Working"), Approval("Needs your approval"), Paused("Paused at a usage limit"),
    Interrupted("Interrupted"), Failed("Failed"), Finished("Finished");

    companion object {
        fun of(link: Item, row: ThreadSummary?): LinkedState? {
            if (row == null) return when {
                link.interrupted || link.state == "interrupted" -> Interrupted
                link.state == "needs_approval" -> Approval
                link.state == "working" -> Working
                link.state == "failed" -> Failed
                link.state == "paused" -> Paused
                link.state != null -> Finished
                else -> null
            }
            return when (row.needs?.kind) {
                "failed" -> Failed
                "limit" -> Paused
                null -> when (row.runState) {
                    RunState.NEEDS_YOU -> Approval
                    RunState.FAILED -> Failed
                    RunState.WORKING -> Working
                    RunState.IDLE -> when {
                        row.pause != null -> Paused
                        row.cut_short != null || row.cut_left -> Interrupted
                        else -> Finished
                    }
                }
                else -> Approval
            }
        }
    }
}

fun wakeSummary(text: String): String {
    val reports = text.split(TurnRows.WAKE_PREFIX).drop(1)
    val first = reports.firstOrNull().orEmpty()
    val thread = first.startsWith("Thread ")
    if (reports.size > 1) return if (thread) "${reports.size} threads and sub-agents reported back" else "${reports.size} sub-agents reported back"
    val name = first.substringAfter('“', "").substringBefore('”').ifEmpty { if (thread) "a thread" else "a task" }
    if (thread) {
        val how = when {
            ") failed: " in first -> "failed"
            ") is waiting for the user's approval" in first -> "needs your approval"
            ") was interrupted before it finished" in first -> "was interrupted"
            ") can't be followed any more" in first -> "can't be followed any more"
            ") is paused at its usage limit" in first -> "paused at its usage limit"
            ") carries on after its usage limit" in first -> "carries on"
            else -> "finished"
        }
        return "Thread “$name” $how"
    }
    val agent = first.substringAfter("” (", "").substringBefore(',', "").ifBlank { "A sub-agent" }
    val verb = when {
        " failed: " in first -> "failed on"
        " was stopped " in first -> "was stopped on"
        else -> "reported back on"
    }
    return "$agent $verb “$name”"
}
