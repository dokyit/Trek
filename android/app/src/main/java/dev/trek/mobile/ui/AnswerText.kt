package dev.trek.mobile.ui

import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle

/** An answer as text to select from: its words as they read, with nothing the transcript only draws with. */
internal object AnswerText {
    /** One text is cut into another past this many characters, between two blocks. */
    private const val PIECE = 20_000
    /** Between a table's cells: a tab, with room before it, as Compose draws one a few pixels wide. */
    private const val CELLS = "  \t"

    /** [text]'s blocks a blank line apart: one text, or a few where it's very long. */
    fun pieces(text: String, code: SpanStyle, link: SpanStyle): List<AnnotatedString> {
        val out = mutableListOf<AnnotatedString>()
        var held = AnnotatedString.Builder()
        for (b in MarkdownParser.blocks(text)) {
            val said = words(b, code, link)
            if (said.isEmpty()) continue
            if (held.length > PIECE) {
                held.append("\n")
                out += held.toAnnotatedString()
                held = AnnotatedString.Builder()
            }
            if (held.length > 0) held.append("\n\n")
            held.append(said)
        }
        if (held.length > 0) out += held.toAnnotatedString()
        return out
    }

    private fun words(b: MdBlock, code: SpanStyle, link: SpanStyle): AnnotatedString = when (b) {
        is MdBlock.Heading -> buildAnnotatedString { withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(marked(b.text, code, link)) } }
        is MdBlock.Paragraph -> marked(b.text, code, link)
        is MdBlock.Math -> AnnotatedString(b.source)
        is MdBlock.Listed -> list(b.list, code, link)
        is MdBlock.Quote -> joined(b.blocks.map { words(it, code, link) }, "\n\n")
        // A drawing has no words to select.
        is MdBlock.Code -> if (MarkdownParser.firstWord(b.lang) == "trek-viz") AnnotatedString("") else buildAnnotatedString { withStyle(code) { append(b.text) } }
        is MdBlock.Table -> joined((listOf(b.header) + b.rows).map { row -> joined(row.map { marked(it, code, link) }, CELLS) }, "\n")
        is MdBlock.Images -> joined(b.pictures.map { AnnotatedString(it.name) }, "\n")
        is MdBlock.Video -> AnnotatedString(b.link.name)
        MdBlock.Rule -> AnnotatedString("")
    }

    /** "• ", "1. " or a task's box before each item; what an item holds besides its first line is set in under it. */
    private fun list(list: MdList, code: SpanStyle, link: SpanStyle): AnnotatedString = joined(
        list.items.mapIndexed { i, item ->
            val mark = when (item.task) {
                true -> "[x] "
                false -> "[ ] "
                null -> if (list.ordered) "${list.start + i}. " else "• "
            }
            buildAnnotatedString {
                append(mark)
                append(indented(joined(item.blocks.map { words(it, code, link) }, "\n")))
            }
        },
        if (list.loose) "\n\n" else "\n",
    )

    private fun indented(text: AnnotatedString): AnnotatedString = joined(lines(text), "\n    ")

    private fun lines(text: AnnotatedString): List<AnnotatedString> {
        val out = mutableListOf<AnnotatedString>()
        var from = 0
        while (true) {
            val at = text.text.indexOf('\n', from)
            if (at < 0) break
            out += text.subSequence(from, at)
            from = at + 1
        }
        out += text.subSequence(from, text.length)
        return out
    }

    /** A line's marks without the room its code chips stand on, which would be copied with a command. */
    private fun marked(text: String, code: SpanStyle, link: SpanStyle): AnnotatedString {
        val drawn = MarkdownParser.inline(text, code, link)
        val chips = drawn.getStringAnnotations(CODE_TAG, 0, drawn.length).sortedBy { it.start }
        if (chips.isEmpty()) return drawn
        return buildAnnotatedString {
            var from = 0
            for (chip in chips) {
                append(drawn.subSequence(from, chip.start))
                append(drawn.subSequence(chip.start + CHIP_ROOM.length, chip.end - CHIP_ROOM.length))
                from = chip.end
            }
            append(drawn.subSequence(from, drawn.length))
        }
    }

    private fun joined(parts: List<AnnotatedString>, between: String): AnnotatedString = buildAnnotatedString {
        parts.filter { between == CELLS || it.isNotEmpty() }.forEachIndexed { i, p ->
            if (i > 0) append(between)
            append(p)
        }
    }
}
