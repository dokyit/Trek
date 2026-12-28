package dev.trek.mobile.model

import java.util.Locale
import kotlin.math.roundToInt

/** Text too long to lay out in one piece: a message with a pasted log, a crash report. The iPhone's `LongText`, with its limits. */
object LongText {
    /** Folded past either of these. */
    const val FOLD_LINES = 24
    const val FOLD_BYTES = 1_500

    /** The start of [text] to show in its place, or null when it's short enough to show whole. Reads only as far as it needs to. */
    fun preview(text: String): String? {
        var bytes = 0
        var lines = 0
        var end = 0
        while (end < text.length && bytes < FOLD_BYTES && lines < FOLD_LINES) {
            val step = step(text, end)
            val more = bytes + utf8(text, end, step)
            // The character that would go past the limit isn't cut in two.
            if (more > FOLD_BYTES) break
            bytes = more
            if (text[end] == '\n') lines++
            end += step
        }
        if (end >= text.length) return null
        // Back to the end of a line where there's one close by.
        val line = text.lastIndexOf('\n', end - 1)
        if (line >= 0 && end - line < 400) end = line
        return text.substring(0, end) + " …"
    }

    /** "12 KB", "2.1 MB": how much there is in all, as the iPhone counts a file. */
    fun size(text: String): String {
        var bytes = 0L
        var i = 0
        while (i < text.length) {
            val step = step(text, i)
            bytes += utf8(text, i, step)
            i += step
        }
        val kilos = (bytes / 1_000.0).roundToInt()
        return when {
            bytes == 1L -> "1 byte"
            bytes < 1_000 -> "$bytes bytes"
            kilos < 1_000 -> "$kilos KB"
            else -> String.format(Locale.US, "%.1f", bytes / 1_000_000.0).removeSuffix(".0") + " MB"
        }
    }

    /**
     * [text] in stretches of at most [lines] lines and about [characters] characters (a log may be
     * one enormous line), each short enough to draw, for a lazy list.
     */
    fun chunks(text: String, lines: Int = 20, characters: Int = 2_000): List<String> {
        val out = mutableListOf<String>()
        var start = 0
        var count = 0
        var length = 0
        var i = 0
        while (i < text.length) {
            val newline = text[i] == '\n'
            val step = step(text, i)
            if (newline) count++
            length++
            if (count == lines || (length >= characters && (newline || length >= characters * 2))) {
                // At a line's end where one comes soon enough, else mid-line.
                val end = if (!newline) i + step else if (i > start && text[i - 1] == '\r') i - 1 else i
                out += text.substring(start, end)
                start = i + step
                count = 0
                length = 0
            }
            i += step
        }
        if (start < text.length) out += text.substring(start)
        return out
    }

    /** How many places the character at [i] takes: two for one past the basic plane. */
    private fun step(text: String, i: Int): Int =
        if (text[i].isHighSurrogate() && i + 1 < text.length && text[i + 1].isLowSurrogate()) 2 else 1

    private fun utf8(text: String, i: Int, step: Int): Int = when {
        step == 2 -> 4
        text[i].code < 0x80 -> 1
        text[i].code < 0x800 -> 2
        else -> 3
    }
}
