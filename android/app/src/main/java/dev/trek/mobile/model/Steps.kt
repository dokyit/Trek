package dev.trek.mobile.model

import dev.trek.mobile.proto.Item

/**
 * A transcript as the iPhone draws it: the agent's steps (thoughts and tool calls) folded into one
 * row per run, everything else on its own.
 */
sealed interface Block {
    val id: String

    data class One(val item: Item) : Block {
        override val id: String get() = item.id
    }

    /** A run of steps: "Thought once · edited 2 files". */
    data class Steps(val items: List<Item>) : Block {
        override val id: String get() = "g-" + items.first().id
        val running: Boolean get() = items.any { it.kind == "tool" && !it.interrupted && it.status == "running" }
        val failed: Int get() = items.count { it.kind == "tool" && !it.interrupted && it.status == "failed" }
        val summary: String get() = StepWords.summary(items)
    }

    companion object {
        /** A step folds into a run: a thought, or a tool call that didn't send out a sub-agent. */
        fun folds(item: Item): Boolean = item.kind == "reasoning" || (item.kind == "tool" && item.sub_agent == null)

        fun build(items: List<Item>): List<Block> {
            val out = mutableListOf<Block>()
            val run = mutableListOf<Item>()
            fun flush() {
                if (run.isNotEmpty()) out.add(Steps(run.toList()))
                run.clear()
            }
            for (item in items) {
                when {
                    folds(item) -> run.add(item)
                    // A request still waiting neither joins a run nor ends one: it's drawn over the composer.
                    item.isPendingRequest -> Unit
                    else -> {
                        flush()
                        out.add(One(item))
                    }
                }
            }
            flush()
            return out
        }
    }
}

object StepWords {
    /** The run in words, in the iPhone's order: "Thought once · ran 2 commands · edited 1 file". */
    fun summary(items: List<Item>): String {
        val tools = items.filter { it.kind == "tool" }
        fun n(kind: String) = tools.count { (it.tool ?: "other").let { t -> if (t in KINDS) t else "other" } == kind }
        val thought = items.count { it.kind == "reasoning" }
        val edited = tools.filter { it.tool == "edit" }.mapNotNull { it.detail }.distinct().size
        val parts = listOfNotNull(
            thought.takeIf { it > 0 }?.let { if (it == 1) "thought once" else "thought $it times" },
            n("command").takeIf { it > 0 }?.let { if (it == 1) "ran 1 command" else "ran $it commands" },
            n("read").takeIf { it > 0 }?.let { if (it == 1) "read 1 file" else "read $it files" },
            edited.takeIf { it > 0 }?.let { if (it == 1) "edited 1 file" else "edited $it files" },
            n("search").takeIf { it > 0 }?.let { if (it == 1) "searched once" else "searched $it times" },
            n("web").takeIf { it > 0 }?.let { if (it == 1) "browsed once" else "browsed $it times" },
            n("agent").takeIf { it > 0 }?.let { if (it == 1) "ran 1 sub-agent" else "ran $it sub-agents" },
            n("other").takeIf { it > 0 }?.let { if (it == 1) "used 1 tool" else "used $it tools" },
        )
        if (parts.isEmpty()) return "Worked"
        return parts.joinToString(" · ").replaceFirstChar { it.uppercase() }
    }

    private val KINDS = setOf("command", "read", "edit", "search", "web", "agent", "other")

    /** A step's verb: Run, Read, Edit (Write for a new file), Search, Fetch, Agent, or its tool's name. */
    fun verb(item: Item): String = when (item.tool) {
        "command" -> "Run"
        "read" -> "Read"
        "edit" -> if (item.title.orEmpty().startsWith("Wr")) "Write" else "Edit"
        "search" -> "Search"
        "web" -> "Fetch"
        "agent" -> "Agent"
        else -> item.title?.ifEmpty { null } ?: "Tool"
    }

    /** A read or an edit names one file: drawn as a chip. */
    fun isFile(item: Item): Boolean =
        (item.tool == "read" || item.tool == "edit") && !item.detail.isNullOrEmpty() && !item.detail.contains(' ')

    /** A step opens to more: a thought's words, a tool's output, or a detail too long for its line. */
    fun hasMore(item: Item): Boolean =
        if (item.kind == "reasoning") !item.text.isNullOrBlank()
        else (item.output_len ?: 0) > 0 || !item.output.isNullOrEmpty() || (item.detail?.length ?: 0) > 38

    /** "171K", "1.2K", "1.2M": a token count, short. */
    fun tokens(n: Long): String = when {
        n < 1_000 -> "$n"
        n < 10_000 -> String.format(java.util.Locale.US, "%.1fK", n / 1000.0).replace(".0K", "K")
        n < 1_000_000 -> "${n / 1000}K"
        else -> String.format(java.util.Locale.US, "%.1fM", n / 1_000_000.0).replace(".0M", "M")
    }
}
