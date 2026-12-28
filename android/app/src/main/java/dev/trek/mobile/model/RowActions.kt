package dev.trek.mobile.model

import dev.trek.mobile.proto.effortLabel
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.Queued

/** An action under a message or a turn, as the iPhone's `RowAction`. */
sealed interface RowAction {
    data class Copy(val text: String) : RowAction
    data class CopyResponse(val end: String) : RowAction
    /** The turn's answer opened to select part of it. */
    data class SelectResponse(val end: String) : RowAction
    data class Undo(val end: String) : RowAction
    data class Retry(val end: String, val model: ModelOption?) : RowAction
    data class Fork(val item: String) : RowAction
    data class Rewind(val user: String, val edit: Boolean) : RowAction
    /** The restatement was right: send the go-ahead (with what the asking message held back). */
    data class GoAhead(val text: String) : RowAction
    /** The restatement was off: the keyboard comes up to correct it. */
    data object Correct : RowAction
}

/** An undo, retry or rewind waiting for the user to confirm it: what the confirmation says. */
data class Confirmation(val action: String, val item: String, val model: ModelOption? = null, val edit: Boolean = false) {
    val title: String
        get() = when (action) {
            "undo" -> "Undo this turn?"
            "retry" -> model?.let { "Retry with ${it.label.ifEmpty { it.id }}?" } ?: "Retry this turn?"
            "rewind" -> if (edit) "Edit this message?" else "Rewind to this message?"
            else -> "Fork from here?"
        }

    val message: String
        get() = when (action) {
            "undo" -> "Your message and everything after it go; the message waits in the composer."
            "retry" -> "The answer goes, and your message is sent again."
            "rewind" -> if (edit) "Back to before this message, to change it and send it again." else "Back to before this message; it waits in the composer."
            else -> ""
        }

    val verb: String
        get() = when (action) {
            "undo" -> "Undo"
            "retry" -> "Retry"
            "rewind" -> if (edit) "Edit" else "Rewind"
            else -> "Fork"
        }
}

object TurnRows {
    /** What Trek tells the agent when its sub-agents or the threads it started report back. */
    const val WAKE_PREFIX = "[Trek] "

    fun isWake(text: String?): Boolean = text?.startsWith(WAKE_PREFIX) == true

    /** A message the user wrote (not Trek waking the agent): the latest one has its actions out. */
    fun isPrompt(b: Block): Boolean = b is Block.One && b.item.kind == "user" && !isWake(b.item.text)

    /**
     * The blocks that end a turn, as the computer sees them: its `turn_end`, else (a turn that
     * failed, hit a limit or was interrupted) the error, limit or notice it stopped with. `open`:
     * the last turn is still running, so it hasn't ended.
     */
    fun ends(blocks: List<Block>, open: Boolean): List<String> {
        val ends = mutableListOf<String>()
        var ended = false
        var worked = false
        var stop: String? = null
        fun close() {
            if (!ended) stop?.let { ends.add(it) }
            ended = false; worked = false; stop = null
        }
        for (b in blocks) {
            when (b) {
                is Block.Steps -> { worked = true; stop = null }
                is Block.One -> when (b.item.kind) {
                    "user" -> if (b.item.aside != true) close()
                    "turn_end" -> { ends.add(b.id); ended = true }
                    "assistant", "approval", "question", "plan" -> { worked = true; stop = null }
                    "tool" -> if (b.item.sub_agent != null) { worked = true; stop = null }
                    "error", "limit" -> stop = b.id
                    "notice" -> if (worked) stop = b.id
                    else -> Unit
                }
            }
        }
        if (!open) close()
        return ends
    }

    /** The answer a turn gave, its parts joined, for "Copy response". */
    fun responseText(items: List<Item>, endId: String): String {
        val end = items.indexOfFirst { it.id == endId }
        if (end < 0) return ""
        val parts = mutableListOf<String>()
        for (i in end - 1 downTo 0) {
            val it = items[i]
            if (it.kind == "user") break
            if (it.kind == "assistant") it.text?.let(parts::add)
        }
        return parts.reversed().joinToString("\n\n")
    }

    /** The models a turn can be retried with: the thread's agent's others. All of OpenCode's when nobody named one. */
    fun retryModels(models: List<ModelOption>, current: String?, default: String? = null, agent: String? = null): List<ModelOption> {
        val now = if (current != null) models.firstOrNull { same(current, it.id) }?.id ?: current
            else ModelNaming.PREFERRED.firstNotNullOfOrNull { p -> models.firstOrNull { it.id == p } }?.id
                ?: models.firstOrNull { it.id == default }?.id ?: models.firstOrNull()?.id?.takeIf { agent != "opencode" }
        return models.filter { m -> now == null || !same(now, m.id) }
    }

    /** True when `id` is `candidate` or a dated snapshot of it (`claude-haiku-4-5-20251001`). */
    fun same(id: String, candidate: String): Boolean {
        if (id == candidate) return true
        if (!id.startsWith("$candidate-")) return false
        val date = id.substring(candidate.length + 1)
        return date.length == 8 && date.all { it.isDigit() }
    }

    /** When it was sent or finished, as a message's footer says it: "10:42 AM" today, "Mon 10:42 AM" this week, else "Oct 3, 10:42 AM". */
    fun clock(ms: Long, now: Long = System.currentTimeMillis(), zone: java.time.ZoneId = java.time.ZoneId.systemDefault(), locale: java.util.Locale = java.util.Locale.getDefault()): String {
        val at = java.time.Instant.ofEpochMilli(ms).atZone(zone)
        val today = java.time.Instant.ofEpochMilli(now).atZone(zone)
        val time = java.time.format.DateTimeFormatter.ofLocalizedTime(java.time.format.FormatStyle.SHORT).withLocale(locale).format(at)
        return when {
            at.toLocalDate() == today.toLocalDate() -> time
            now - ms < 6 * 86_400_000L -> java.time.format.DateTimeFormatter.ofPattern("EEE", locale).format(at) + " " + time
            else -> java.time.format.DateTimeFormatter.ofPattern("MMM d", locale).format(at) + ", " + time
        }
    }
}

object QueueRows {
    /** Each message with its place among those waiting for the same thing (after the turn, or the reset). */
    fun places(queued: List<Queued>): List<Pair<Int, Queued>> {
        var turn = 0
        var reset = 0
        return queued.map { q -> if (q.reset) (reset++ to q) else (turn++ to q) }
    }

    /** When it goes, or whose it is when another thread's agent sent it. */
    fun caption(q: Queued): String {
        val whenGoes = if (q.reset) "Sends when your limit resets" else "Sends after this turn"
        val from = q.from ?: return whenGoes
        return if (q.reset) "From $from · $whenGoes" else "From $from"
    }

    /** Its first line, or its images when it has no words. */
    fun preview(text: String, images: Int): String {
        val first = text.lineSequence().firstOrNull { it.isNotEmpty() }.orEmpty()
        if (first.isNotEmpty()) return first
        return "$images image${if (images == 1) "" else "s"}"
    }
}

/** The background card's words. */
object BackgroundWords {
    /** What the computer's strip calls a task of this kind. */
    fun kind(kind: String?): String = when (kind) {
        "shell" -> "Command"
        "monitor" -> "Watching"
        else -> "Task"
    }

    /** A command's first line, its runs of spaces closed up. */
    fun oneLine(title: String): String {
        val first = title.lineSequence().firstOrNull { it.isNotEmpty() } ?: title
        return first.split(' ').filter { it.isNotEmpty() }.joinToString(" ")
    }
}

/**
 * A message as the computer's transcript shows it: what the user wrote, without what Trek added
 * for the agent at its end (a consult, a request to restate it first, the editor's context), and a
 * line for each of those under the bubble.
 */
data class MessageText(
    val said: String,
    val consult: Consult? = null,
    /** It asked the agent to restate it first ("Asked to restate it first"). */
    val restate: Boolean = false,
    /** Sent from the editor's side bar in Ask mode. */
    val ask: Boolean = false,
    /** The context it carried from the editor, as chips' labels ("main.rs", "Terminal"). */
    val context: List<String> = emptyList(),
    val bot: String? = null,
    val quotes: List<String> = emptyList(),
) {
    val copied: String get() = (quotes.map { "> " + it.replace("\n", "\n> ") } + listOfNotNull(said.ifEmpty { null })).joinToString("\n\n")

    /** Anything to say under the bubble. */
    val hasNotes: Boolean get() = bot != null || consult != null || restate || ask || context.isNotEmpty()

    /** One model asked for advice: `codex/gpt-5.6-sol/high`. */
    data class Consultant(val agent: String, val model: String, val effort: String) {
        companion object {
            private val EFFORTS = setOf("off", "minimal", "low", "medium", "high", "xhigh", "max")

            fun of(key: String): Consultant? {
                val k = key.trim()
                // Agent keys have no slash; model ids may.
                val slash = k.indexOf('/')
                if (slash < 0) return null
                val rest = k.substring(slash + 1)
                val last = rest.lastIndexOf('/')
                if (last < 0) return null
                val c = Consultant(k.substring(0, slash), rest.substring(0, last), rest.substring(last + 1).lowercase())
                return c.takeIf { it.agent.isNotEmpty() && it.model.isNotEmpty() && it.effort in EFFORTS }
            }
        }
    }

    enum class Style { ADVISE, DISCUSS, ARENA }

    data class Consult(val consultants: List<Consultant>, val style: Style, /** Then implement, else just report. */ val implement: Boolean, val judge: Consultant? = null) {
        /** The agents' keys whose logos lead the line: the consultants, then the judge. */
        val agents: List<String> get() = (consultants + listOfNotNull(judge)).map { it.agent }

        /** "Consulting Sol · High, Opus · Max · advice, then implement", as the computer words it. */
        fun line(name: (Consultant) -> String): String {
            val who = consultants.joinToString(", ") { "${name(it)} · ${effortLabel(it.effort)}" }
            val then = if (implement) "then implement" else "then report"
            return when (style) {
                Style.ADVISE -> "Consulting $who · ${if (implement) "advice, then implement" else "advice only"}"
                Style.DISCUSS -> "Consulting $who · discuss, $then"
                Style.ARENA -> judge?.let { "Design arena: $who · judged by ${name(it)} · ${effortLabel(it.effort)} · $then" } ?: "Design arena: $who · $then"
            }
        }
    }

    companion object {
        const val CONSULT_OPEN = "<trek-consult"

        fun of(text: String): MessageText {
            var rest = text
            var bot: String? = null
            val marker = ", a bot the user set up in Trek."
            if (text.startsWith("You are ") && marker in text.substringBefore('\n')) {
                val body = text.substringAfter(marker)
                val split = "\n\nNow: "
                val reminder = "Trek keeps it on this computer and gives it to you next time." + split
                if (split in body) {
                    bot = text.removePrefix("You are ").substringBefore(marker)
                    rest = body.substringAfter(if (reminder in body) reminder else split)
                }
            }
            // The first message to a bot can itself start with a quote.
            val open = "<conversation-quote>\n"
            if (bot == null && !rest.startsWith(open) && !rest.contains("\n\n<trek-")) return MessageText(text)
            var consult: Consult? = null
            var restate = false
            var ask = false
            var context = emptyList<String>()
            // In the order the computer takes them off: the consult, the restate, then the editor's.
            splitConsult(rest)?.let { (before, c) -> rest = before; consult = c }
            block(rest, "<trek-restate>", "</trek-restate>")?.let { rest = it; restate = true }
            block(rest, "<trek-ask>", "</trek-ask>")?.let { rest = it; ask = true }
            val at = rest.lastIndexOf("\n\n<trek-context>\n")
            if (at >= 0 && rest.trim().endsWith("</trek-context>")) {
                context = contextLabels(rest.substring(at + "\n\n<trek-context>\n".length))
                rest = rest.substring(0, at)
            }
            val quotes = mutableListOf<String>()
            val close = "\n</conversation-quote>"
            while (rest.startsWith(open)) {
                val end = rest.indexOf(close)
                if (end < open.length) break
                val tail = rest.substring(end + close.length)
                if (tail.isNotEmpty() && !tail.startsWith("\n\n")) break
                val words = rest.substring(open.length, end).split('\n').dropWhile {
                    it.startsWith(">From: ") || it.startsWith(">Before: ") || it.startsWith(">After: ")
                }
                if (words.isEmpty() || words.any { !it.startsWith("> ") }) break
                quotes.add(words.joinToString("\n") { it.drop(2) })
                rest = tail.drop(2)
            }
            return MessageText(rest.trimEnd(), consult, restate, ask, context, bot = bot, quotes = quotes)
        }

        /** The text before a trailing `\n\n<open>…<close>` block, or null when it has none. */
        private fun block(text: String, open: String, close: String): String? {
            val at = text.lastIndexOf("\n\n$open")
            if (at < 0 || !text.substring(at).trim().endsWith(close)) return null
            return text.substring(0, at).trimEnd()
        }

        private fun splitConsult(text: String): Pair<String, Consult>? {
            val at = text.lastIndexOf("\n\n$CONSULT_OPEN")
            if (at < 0) return null
            val block = text.substring(at + 2)
            if (!block.trim().endsWith("</trek-consult>")) return null
            val head = block.substringBefore('\n')
            fun attr(name: String): String? {
                val start = head.indexOf("$name=\"")
                if (start < 0) return null
                val after = head.substring(start + name.length + 2)
                val end = after.indexOf('"')
                return if (end < 0) null else after.substring(0, end)
            }
            val consultants = (attr("with") ?: "").split(',').mapNotNull { Consultant.of(it) }
            if (consultants.isEmpty()) return null
            val style = when (attr("style")) { "discuss" -> Style.DISCUSS; "arena" -> Style.ARENA; else -> Style.ADVISE }
            val judge = if (style == Style.ARENA) attr("judge")?.let { Consultant.of(it) } else null
            return text.substring(0, at).trimEnd() to Consult(consultants, style, attr("then") != "report", judge)
        }

        /**
         * The side bar's context block's items, by label: `@path` and `path:a-b` as the file's name
         * (with its lines), the terminal as "Terminal".
         */
        private fun contextLabels(block: String): List<String> {
            val labels = mutableListOf<String>()
            var fence: String? = null
            for (line in block.split('\n')) {
                val f = fence
                if (f != null) {
                    if (line.trim() == f) fence = null
                    continue
                }
                if (line.startsWith("``")) { fence = line.takeWhile { it == '`' }; continue }
                if (line.startsWith("</trek-context>")) break
                when {
                    line.startsWith("@") -> labels += line.drop(1).split('/').lastOrNull { it.isNotEmpty() }.orEmpty()
                    line.startsWith("Terminal") -> labels += "Terminal"
                    else -> {
                        val colon = line.lastIndexOf(':')
                        if (colon < 0) continue
                        val ends = line.substring(colon + 1).split('-')
                        val a = ends.getOrNull(0)?.toIntOrNull()
                        val b = ends.getOrNull(1)?.toIntOrNull()
                        if (ends.size == 2 && a != null && b != null) {
                            val name = line.substring(0, colon).split('/').lastOrNull { it.isNotEmpty() }.orEmpty()
                            labels += if (a == b) "$name:$a" else "$name:$a–$b"
                        }
                    }
                }
            }
            return labels
        }
    }
}

/** The computer's restate check: a turn asked to restate its request ends with "Is that what you meant?". */
object RestateCheck {
    const val GO_AHEAD = "That's right — go ahead."

    /**
     * The go-ahead for the turn ending at block `end`, or null when its message didn't ask for a
     * restatement. A consult the asking message held back goes ahead with it.
     */
    fun goAhead(blocks: List<Block>, end: String): String? {
        val i = blocks.indexOfFirst { it.id == end }
        if (i < 0) return null
        // The user's messages before it, newest first (Trek's own wake-ups and asides aren't).
        val asked = blocks.subList(0, i).asReversed().mapNotNull { b ->
            val item = (b as? Block.One)?.item ?: return@mapNotNull null
            if (item.kind == "user" && item.aside != true && !TurnRows.isWake(item.text)) item.text.orEmpty() else null
        }
        val last = asked.firstOrNull() ?: return null
        if (!MessageText.of(last).restate) return null
        for (text in asked) {
            val parts = MessageText.of(text)
            if (!parts.restate) break
            if (parts.consult != null) {
                val at = text.lastIndexOf("\n\n${MessageText.CONSULT_OPEN}")
                if (at >= 0) return GO_AHEAD + text.substring(at)
            }
        }
        return GO_AHEAD
    }
}
