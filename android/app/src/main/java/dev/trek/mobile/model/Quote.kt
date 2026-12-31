package dev.trek.mobile.model

/**
 * Words of an answer that go with the next message, as the computer's composer sends them: ahead
 * of what was typed, each in a block of its own. Every quoted line starts with "> ", blank ones
 * and a closing tag in the words among them, so nothing quoted reads as the message. Mirrors
 * `trek_core::quotes`.
 */
data class Quote(
    val text: String,
    /** Whose words they are: "assistant". */
    val from: String = "",
    /** A few words on each side of a short one, which could stand in several places. */
    val before: String = "",
    val after: String = "",
) {
    /** The quoted words on one line. */
    val line: String get() = words(text.take(300)).joinToString(" ")

    /** The quotes a message starts with, and what follows them. */
    data class Split(val quotes: List<Quote>, val words: String)

    companion object {
        const val OPEN = "<conversation-quote>\n"
        const val CLOSE = "\n</conversation-quote>"

        /**
         * All that may be quoted in one message, as it goes ([prepend]: each line has its "> ").
         * A draft is kept to [DraftBook.MAX_LENGTH] characters, and the quotes come first: past
         * this they'd push out what was typed.
         */
        const val LONGEST = 10_000

        /** A selection this short gets the words beside it. */
        const val SHORT = 30

        /** The message: [quotes], then [words]. */
        fun prepend(quotes: List<Quote>, words: String): String {
            val blocks = quotes.map { q ->
                buildString {
                    append(OPEN)
                    for ((prefix, value) in listOf(">From: " to q.from, ">Before: " to q.before, ">After: " to q.after)) {
                        if (value.isNotEmpty()) append(prefix).append(value.replace(BREAK, " ")).append('\n')
                    }
                    append("> ").append(q.text.replace("\n", "\n> ")).append(CLOSE)
                }
            }
            return (if (words.isEmpty()) blocks else blocks + words).joinToString("\n\n")
        }

        /** The quotes [text] starts with, and what follows them. Older ones have only the "> " lines. */
        fun split(text: String): Split {
            val quotes = mutableListOf<Quote>()
            var rest = text
            while (rest.startsWith(OPEN)) {
                val end = rest.indexOf(CLOSE)
                if (end < OPEN.length) break
                val tail = rest.substring(end + CLOSE.length)
                if (tail.isNotEmpty() && !tail.startsWith("\n\n")) break
                var lines = rest.substring(OPEN.length, end).split('\n')
                fun field(prefix: String): String {
                    val first = lines.first()
                    if (lines.size < 2 || !first.startsWith(prefix)) return ""
                    lines = lines.drop(1)
                    return first.substring(prefix.length)
                }
                val from = field(">From: ")
                val before = field(">Before: ")
                val after = field(">After: ")
                if (lines.any { !it.startsWith("> ") }) break
                quotes += Quote(lines.joinToString("\n") { it.drop(2) }, from, before, after)
                rest = tail.drop(2)
            }
            return Split(quotes, rest)
        }

        /** The words from [start] to [end] of [answer] (as it reads on screen), or null when they're only spaces. */
        fun picked(answer: String, start: Int, end: Int): Quote? {
            // Spaces at its ends are beside it: there they say that it's whole words.
            var start = start
            var end = end
            while (start < end && answer[start].isWhitespace()) start++
            while (end > start && answer[end - 1].isWhitespace()) end--
            val text = answer.substring(start, end).replace("\r\n", "\n").replace('\r', '\n')
            if (text.isEmpty()) return null
            if (length(text) > SHORT) return Quote(text, from = "assistant")
            return Quote(text, "assistant", beside(answer.substring(0, start), left = true), beside(answer.substring(end), left = false))
        }

        /**
         * The nearest whole words on one side, at most three and 19 characters, with "…" where more
         * was left out. A long unbroken one (a link) is left out whole.
         */
        private fun beside(side: String, left: Boolean): String {
            // Far more than is ever kept, so a long answer isn't read through.
            val near = if (left) side.takeLast(400) else side.take(400)
            val words = words(near)
            val kept = mutableListOf<String>()
            var size = 0
            for (word in if (left) words.takeLast(4).reversed() else words.take(4)) {
                val more = length(word) + (if (kept.isEmpty()) 0 else 1)
                if (kept.size == 3 || size + more > 19) break
                kept += word
                size += more
            }
            if (kept.isEmpty()) return ""
            val cut = kept.size < words.size || near.length < side.length
            val line = (if (left) kept.reversed() else kept).joinToString(" ")
            // Whether the selection starts or ends inside a word shows by the space at the join.
            if (left) return (if (cut) "…" else "") + line + (if (near.last().isWhitespace()) " " else "")
            // A sentence's end isn't followed by the "…" as well.
            return (if (near.first().isWhitespace()) " " else "") + (if (cut) line.trimEnd('.', '…') + "…" else line)
        }

        /** As a reader counts them, and the computer: an emoji is one. */
        private fun length(s: String): Int = s.codePointCount(0, s.length)

        private fun words(s: String): List<String> = s.map { if (it.isWhitespace()) ' ' else it }.joinToString("").split(' ').filter { it.isNotEmpty() }

        /** Every break a reader of the message could take for a new line. */
        private val BREAK = Regex("\r\n|[\n\r\u000B\u000C\u0085\u2028\u2029]")
    }
}

/**
 * What a composer holds and hasn't sent: the words typed, and the quotes that go ahead of them.
 * It's kept, and comes back, as the one text that would go ([unsent], [of]).
 */
data class ComposerDraft(val words: String = "", val quotes: List<Quote> = emptyList()) {
    /** What would go, quotes and all. */
    val unsent: String get() = Quote.prepend(quotes, words)

    /** [quote] goes with the next message too. Null when that would be more than one message quotes. */
    fun quoting(quote: Quote): ComposerDraft? =
        copy(quotes = quotes + quote).takeIf { Quote.prepend(it.quotes, "").length <= Quote.LONGEST }

    /** A message that didn't go comes back, ahead of anything typed since. */
    fun restoring(text: String, between: String = "\n"): ComposerDraft {
        val (quoted, said) = Quote.split(text)
        return ComposerDraft(if (said.isEmpty()) words else if (words.isBlank()) said else said + between + words, quoted + quotes)
    }

    /** `/side` as it's sent: what it asks, quotes and all, and what stays in the thread's composer. */
    data class Aside(val question: String, val left: ComposerDraft, val cameBack: Boolean)

    /**
     * What `/side` here asks, or null when this isn't the command. [back]: a question that came back
     * with something already here ([AppModel.putBackAside]). It goes by itself, and the rest stays.
     */
    fun aside(back: ComposerDraft?): Aside? {
        if (back != null && (words.trim() == back.words || words.startsWith(back.words + "\n\n"))) {
            val question = SideCommand.question(back.words) ?: return null
            return Aside(Quote.prepend(back.quotes.filter { it in quotes }, question), without(back.unsent), cameBack = true)
        }
        return SideCommand.question(words)?.let { Aside(Quote.prepend(quotes, it), ComposerDraft(), cameBack = false) }
    }

    /**
     * What's left once [text] went: a quote picked while its files were going up, words put back
     * ahead of it ([restoring]) and a queued message taken back after it ([adding]) stay for the next.
     */
    fun without(text: String): ComposerDraft {
        val (quoted, said) = Quote.split(text)
        val sent = said.trim()
        val left = when {
            words.trim() == sent -> ""
            sent.isEmpty() -> words
            else -> rest(sent) ?: words
        }
        // One for each that went: the same words picked again meanwhile are another.
        return ComposerDraft(left, quotes.toMutableList().apply { quoted.forEach { remove(it) } })
    }

    /**
     * [words] without [sent], where it stands on lines of its own. It's sent without the space a
     * keyboard leaves at its end, which is still here.
     */
    private fun rest(sent: String): String? {
        val at = Regex("(?:^\\s*|\\n)${Regex.escape(sent)}(?:\\s*\\n\\n|\\s*$)").find(words)?.range ?: return null
        val ahead = words.substring(0, at.first).removeSuffix("\n")
        val after = words.substring(at.last + 1)
        return if (ahead.isEmpty() || after.isEmpty()) ahead + after else ahead + "\n\n" + after
    }

    /** A message taken back to change (one that was queued), after what's here. */
    fun adding(text: String): ComposerDraft {
        val (quoted, said) = Quote.split(text)
        return ComposerDraft(if (said.isEmpty()) words else if (words.isEmpty()) said else words + "\n\n" + said, quotes + quoted)
    }

    companion object {
        /** A draft as it was kept, or a message put back on purpose (undo, rewind, Edit). */
        fun of(text: String): ComposerDraft = Quote.split(text).let { ComposerDraft(it.words, it.quotes) }
    }
}
