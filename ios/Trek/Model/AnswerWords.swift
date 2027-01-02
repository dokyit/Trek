import Foundation

/// An answer as one text to pick words from: its words as they read, with nothing the transcript
/// only draws with. The transcript sets it in many texts, and a selection can't run from one into
/// the next.
nonisolated enum AnswerWords {
    enum Style: Equatable, Sendable { case plain, strong, italic, code, link }

    struct Piece: Equatable, Sendable {
        var text: String
        var style: Style = .plain
    }

    /// `markdown`'s blocks, a blank line apart.
    static func pieces(_ markdown: String) -> [Piece] {
        joined(Markdown.blocks(markdown).map(words), "\n\n")
    }

    static func text(_ pieces: [Piece]) -> String { pieces.map(\.text).joined() }

    private static func words(_ block: Markdown.Block) -> [Piece] {
        switch block {
        case .heading(_, let s): inline(s).map { $0.style == .plain ? Piece(text: $0.text, style: .strong) : $0 }
        case .paragraph(let s): inline(s)
        case .rule: []
        case .list(let list): self.list(list)
        case .quote(let blocks): joined(blocks.map(words), "\n\n")
        case .math(_, let source): [Piece(text: source)]
        // A drawing or a card has no words to pick.
        case .code(let lang, _, _) where Markdown.isStudy(lang): []
        case .code(_, let code, _): [Piece(text: code, style: .code)]
        case .viz: []
        case .table(let header, _, let rows):
            joined(([header] + rows).map { joined($0.map(inline), "\t", gaps: true) }, "\n")
        case .images(let pictures): joined(pictures.map { [Piece(text: $0.name)] }, "\n")
        case .video(let link): [Piece(text: link.name)]
        }
    }

    /// "• ", "1. " or a task's box before each item; what an item holds besides its first line is
    /// set in under it.
    private static func list(_ list: Markdown.List) -> [Piece] {
        joined(list.items.enumerated().map { i, item in
            let mark = switch item.task {
            case true?: "[x] "
            case false?: "[ ] "
            case nil: list.ordered ? "\(list.start + i). " : "• "
            }
            let held = joined(item.blocks.map(words), "\n").map {
                Piece(text: $0.text.replacingOccurrences(of: "\n", with: "\n    "), style: $0.style)
            }
            return [Piece(text: mark)] + held
        }, list.loose ? "\n\n" : "\n")
    }

    /// A paragraph's or a heading's words.
    static func line(_ markdown: String) -> String { text(inline(markdown)) }

    private static func inline(_ markdown: String) -> [Piece] {
        let parsed = MathInline.hasMath(markdown) ? MathInline.asWritten(markdown) : Inline.parsed(markdown)
        return parsed.runs.map { run in
            let intent = run.inlinePresentationIntent ?? []
            let style: Style = if intent.contains(.code) { .code } else if run.link != nil { .link }
                else if intent.contains(.stronglyEmphasized) { .strong } else if intent.contains(.emphasized) { .italic } else { .plain }
            return Piece(text: String(parsed[run.range].characters), style: style)
        }
    }

    /// `gaps`: an empty part keeps its place (a table's empty cell).
    private static func joined(_ parts: [[Piece]], _ between: String, gaps: Bool = false) -> [Piece] {
        var out: [Piece] = []
        var first = true
        for part in parts where gaps || part.contains(where: { !$0.text.isEmpty }) {
            if !first { out.append(Piece(text: between)) }
            first = false
            out += part
        }
        return out
    }
}
