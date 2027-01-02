import Foundation

/// Words of an answer that go with the next message, as the computer's composer sends them: ahead
/// of what was typed, each in a block of its own. Every quoted line starts with "> ", blank ones
/// and a closing tag in the words among them, so nothing quoted reads as the message. Mirrors
/// `trek_core::quotes`.
nonisolated struct Quote: Equatable, Identifiable, Sendable {
    var id = UUID()
    var text: String
    /// Whose words they are: "assistant".
    var from = ""
    /// A few words on each side of a short one, which could stand in several places.
    var before = ""
    var after = ""

    /// The quoted words on one line.
    var line: String { text.prefix(300).split(whereSeparator: \.isWhitespace).joined(separator: " ") }

    static func == (a: Quote, b: Quote) -> Bool {
        a.text == b.text && a.from == b.from && a.before == b.before && a.after == b.after
    }

    static let open = "<conversation-quote>\n"
    static let close = "\n</conversation-quote>"

    /// All that may be quoted in one message, as it goes (`prepend`: each line has its "> "). A
    /// draft is kept to `DraftBook.maxLength` characters, and the quotes come first: past this
    /// they'd push out what was typed.
    static let longest = 10_000
    static let tooLong = "That's too long to quote. Pick a shorter part."

    /// The message: `quotes`, then `words`.
    static func prepend(_ quotes: [Quote], _ words: String) -> String {
        var parts = quotes.map { q in
            var block = open
            for (prefix, value) in [(">From: ", q.from), (">Before: ", q.before), (">After: ", q.after)] where !value.isEmpty {
                block += prefix + oneLine(value) + "\n"
            }
            return block + "> " + q.text.replacingOccurrences(of: "\n", with: "\n> ") + close
        }
        if !words.isEmpty { parts.append(words) }
        return parts.joined(separator: "\n\n")
    }

    /// The quotes `text` starts with, and what follows them. Older ones have only the "> " lines.
    static func split(_ text: String) -> (quotes: [Quote], words: String) {
        guard text.hasPrefix(open) else { return ([], text) }
        var quotes: [Quote] = []
        var rest = Substring(text)
        while rest.hasPrefix(open), let end = rest.range(of: close) {
            let tail = rest[end.upperBound...]
            guard tail.isEmpty || tail.hasPrefix("\n\n") else { break }
            var lines = rest[..<end.lowerBound].dropFirst(open.count).split(separator: "\n", omittingEmptySubsequences: false)
            func field(_ prefix: String) -> String {
                guard lines.count > 1, let first = lines.first, first.hasPrefix(prefix) else { return "" }
                lines.removeFirst()
                return String(first.dropFirst(prefix.count))
            }
            let from = field(">From: "), before = field(">Before: "), after = field(">After: ")
            guard !lines.isEmpty, lines.allSatisfy({ $0.hasPrefix("> ") }) else { break }
            quotes.append(Quote(text: lines.map { $0.dropFirst(2) }.joined(separator: "\n"), from: from, before: before, after: after))
            rest = tail.dropFirst(2)
        }
        return (quotes, String(rest))
    }

    // MARK: From an answer

    /// A selection this short gets the words beside it.
    static let short = 30

    /// The words picked in `answer` (as it reads on screen), or nil when they're only spaces.
    static func picked(_ range: Range<String.Index>, in answer: String) -> Quote? {
        // Spaces at its ends are beside it: there they say that it's whole words.
        var range = range
        while !range.isEmpty, answer[range.lowerBound].isWhitespace { range = answer.index(after: range.lowerBound)..<range.upperBound }
        while !range.isEmpty, answer[answer.index(before: range.upperBound)].isWhitespace { range = range.lowerBound..<answer.index(before: range.upperBound) }
        let text = String(answer[range])
            .replacingOccurrences(of: "\r\n", with: "\n")
            .replacingOccurrences(of: "\r", with: "\n")
        guard !text.isEmpty else { return nil }
        var quote = Quote(text: text, from: "assistant")
        if text.count <= short {
            quote.before = beside(answer[..<range.lowerBound], left: true)
            quote.after = beside(answer[range.upperBound...], left: false)
        }
        return quote
    }

    /// The nearest whole words on one side, at most three and 19 characters, with "…" where more
    /// was left out. A long unbroken one (a link) is left out whole.
    static func beside(_ side: Substring, left: Bool) -> String {
        // Far more than is ever kept, so a long answer isn't read through.
        let near = left ? side.suffix(400) : side.prefix(400)
        let words = near.split(whereSeparator: \.isWhitespace)
        var kept: [Substring] = []
        var size = 0
        for word in left ? words.suffix(4).reversed() : Array(words.prefix(4)) {
            let more = word.count + (kept.isEmpty ? 0 : 1)
            guard kept.count < 3, size + more <= 19 else { break }
            kept.append(word)
            size += more
        }
        let cut = kept.count < words.count || near.count < side.count
        // Whether the selection starts or ends inside a word shows by the space at the join.
        let line = (left ? kept.reversed() : kept).joined(separator: " ")
        guard !line.isEmpty else { return "" }
        let spaced = left ? near.last?.isWhitespace == true : near.first?.isWhitespace == true
        if left { return (cut ? "…" : "") + line + (spaced ? " " : "") }
        // A sentence's end isn't followed by the "…" as well.
        let ended = cut ? String(line.reversed().drop { $0 == "." || $0 == "…" }.reversed()) + "…" : line
        return (spaced ? " " : "") + ended
    }

    private static func oneLine(_ s: String) -> String {
        String(s.map { $0.isNewline ? " " : $0 })
    }
}
