import SwiftUI
import UIKit
import WebKit

// The system's menu over words selected in an answer (Copy, Look Up, Translate…), with Trek's own
// two ahead of Copy. The answer stays SwiftUI's own selectable `Text`: from iOS 27 a selection in
// one is a real one, whose menu UIKit puts together by asking each responder from the selected
// text up (`buildMenu(with:)`), so the transcript's cell adds them there. What's selected is read
// from the view that holds the selection, by `UITextInput`: the clipboard is never touched.
// Before iOS 27 a long press takes a whole `Text` and nothing is selected: that menu is as it was,
// and the Quote button under the answer is the way.

/// What can be done with words of an answer.
enum WordsAction: Equatable {
    /// They go with the next message.
    case quote
    /// They do, and other models are asked too: the consult sheet comes up.
    case consult

    var title: String {
        switch self {
        case .quote: "Quote"
        case .consult: "Consult"
        }
    }

    var symbol: String {
        switch self {
        case .quote: TrekSymbol.quote
        case .consult: TrekSymbol.consult
        }
    }
}

extension AppModel {
    /// What can be done with an answer's words in the thread `tid`, where its composer can do it. A
    /// quote waits in the composer, so it needs nothing of the computer; a consult needs one that
    /// answers, takes consultants (the composer's consult pill goes by the same) and has models to
    /// pick from. In a bot's chat a long press has a menu of its own.
    func wordsActions(in tid: String, botChat: Bool) -> [WordsAction] {
        guard !botChat else { return [] }
        guard let link = link(for: tid), link.connection == .connected, link.serves(.consult), !link.agents.isEmpty else { return [.quote] }
        return [.quote, .consult]
    }
}

/// What a transcript row that's an answer offers over its selected words.
struct AnswerMenu {
    /// The whole answer, as written.
    var answer: String
    /// What of it the cell shows: a long answer is drawn in several (`AnswerPart`).
    var part: String? = nil
    /// Asked as the menu comes up.
    var offers: () -> [WordsAction]
    var act: (WordsAction, Quote) -> Void

    /// Adds them ahead of Copy, for what's selected in `cell`.
    func add(to builder: any UIMenuBuilder, in cell: UIView) {
        guard builder.system == .context, let menu = menu(in: cell) else { return }
        if builder.menu(for: .standardEdit) != nil {
            builder.insertSibling(menu, beforeMenu: .standardEdit)
        } else {
            builder.insertChild(menu, atStartOfMenu: .root)
        }
    }

    /// The two for what's selected in `cell`; nil with no words of an answer selected there.
    func menu(in cell: UIView) -> UIMenu? {
        // Made here, not at the tap: with only a chip's icon selected there's nothing to offer.
        guard let selected = SelectedWords(in: cell), let quote = AnswerWords.quote(selected, of: answer, part: part) else { return nil }
        let offers = offers()
        guard !offers.isEmpty else { return nil }
        return UIMenu(options: .displayInline, children: offers.map { offer in
            UIAction(title: offer.title, image: UIImage(named: offer.symbol)) { [weak cell] _ in
                // The selection is done with: its handles would stay over the page.
                cell.flatMap(SelectedWords.holder)?.resignFirstResponder()
                act(offer, quote)
            }
        })
    }
}

/// Words selected in a `Text`, and the rest of that `Text` on each side, as it holds them.
nonisolated struct SelectedWords: Equatable {
    var before = ""
    var picked: String
    var after = ""
    /// Which of the cell's texts that read the same this is, from the top, and how many there are.
    var twin = 0
    var twins = 1

    var line: String { before + picked + after }
}

extension SelectedWords {
    @MainActor init?(in view: UIView) {
        guard let input = Self.holder(in: view) as? any UITextInput, let range = input.selectedTextRange, !range.isEmpty,
              let picked = input.text(in: range) else { return nil }
        func text(_ from: UITextPosition, _ to: UITextPosition) -> String {
            input.textRange(from: from, to: to).flatMap { input.text(in: $0) } ?? ""
        }
        self.init(before: text(input.beginningOfDocument, range.start), picked: picked, after: text(range.end, input.endOfDocument))
        // A formula is a picture in every line: lines that differ only in theirs are told apart by
        // where they stand.
        guard line.unicodeScalars.contains(DrawnWords.picture) else { return }
        let same = Self.texts(in: view).filter { t in
            t.textRange(from: t.beginningOfDocument, to: t.endOfDocument).flatMap { t.text(in: $0) } == line
        }.sorted { a, b in
            let (a, b) = (a.convert(a.bounds, to: view), b.convert(b.bounds, to: view))
            return abs(a.minY - b.minY) > 1 ? a.minY < b.minY : a.minX < b.minX
        }
        guard let at = same.firstIndex(where: { $0 === input }) else { return }
        (twin, twins) = (at, same.count)
    }

    @MainActor private static func texts(in view: UIView) -> [UIView & UITextInput] {
        if view is WKWebView || view is UITextField || view is UITextView { return [] }
        if let text = view as? UIView & UITextInput { return [text] }
        return view.subviews.flatMap(texts)
    }

    /// The view in `view` with the focus, when that's an answer's text: not a field being typed in
    /// (a tutor's question has one), nor a page's.
    @MainActor static func holder(in view: UIView) -> UIView? {
        if view is WKWebView || view is UITextField || view is UITextView { return nil }
        if view.isFirstResponder { return view }
        for sub in view.subviews {
            if let found = holder(in: sub) { return found }
        }
        return nil
    }
}

// MARK: The words as they read

/// A line as SwiftUI holds it once it's set, read against the Markdown it was set from: a code chip has
/// padding, a path's a badge and joiners too, and a formula is a picture.
nonisolated struct DrawnWords {
    struct Mark: Equatable {
        var drawn: Unicode.Scalar
        /// What it is in the words; empty for what's only there to set them.
        var words: String
    }

    /// What a picture is in a `Text`'s characters.
    static let picture: Unicode.Scalar = "\u{FFFC}"
    static let joiner: Unicode.Scalar = "\u{2060}"

    private let held: [Unicode.Scalar]
    /// What each character read so far is.
    private(set) var marks: [Mark] = []

    /// What each character of `held` is in the words of `markdown`; nil when it isn't that line.
    static func marks(_ held: [Unicode.Scalar], of markdown: String) -> [Mark]? {
        var line = DrawnWords(held: held)
        if MathInline.hasMath(markdown) {
            guard MathInline.take(markdown, from: &line) else { return nil }
        } else {
            let read = Inline.parsed(markdown)
            for run in read.runs {
                let words = String(read[run.range].characters)
                let chip = run.inlinePresentationIntent?.contains(.code) == true
                guard chip ? line.take(Inline.drawnChip(words)) : line.take(words) else { return nil }
            }
        }
        return line.marks.count == held.count ? line.marks : nil
    }

    private init(held: [Unicode.Scalar]) { self.held = held }

    /// The next of it is `next`; false, and nothing taken, when it isn't.
    mutating func take(_ next: [Mark]) -> Bool {
        guard held[marks.count...].starts(with: next.lazy.map(\.drawn)) else { return false }
        marks += next
        return true
    }

    mutating func take(_ words: String) -> Bool { take(Self.joined(words, as: words)) }

    /// `set`, which is `words` with joiners put in.
    static func joined(_ set: String, as words: String) -> [Mark] {
        var rest = words.unicodeScalars[...]
        return set.unicodeScalars.map { c in
            guard rest.first == c else { return Mark(drawn: c, words: "") }
            rest.removeFirst()
            return Mark(drawn: c, words: String(c))
        }
    }
}

nonisolated extension AnswerWords {
    /// The quote of `selected`, with what's beside it in `answer` when it's short, as the picker
    /// makes it. `part`: what of the answer is in the cell it's selected in, when that isn't all.
    @MainActor static func quote(_ selected: SelectedWords, of answer: String, part: String? = nil) -> Quote? {
        let (line, range) = read(selected, in: part ?? answer)
        guard !range.isEmpty else { return nil }
        // In the whole answer, where the line stands in it once: a short pick at a line's start
        // has words beside it too.
        let whole = text(pieces(answer))
        if let at = whole.range(of: line, options: .literal), whole.range(of: line, options: .literal, range: at.upperBound..<whole.endIndex) == nil {
            let from = whole.unicodeScalars.index(at.lowerBound, offsetBy: range.lowerBound)
            let to = whole.unicodeScalars.index(at.lowerBound, offsetBy: range.upperBound)
            return Quote.picked(from..<to, in: whole)
        }
        let from = line.unicodeScalars.index(line.startIndex, offsetBy: range.lowerBound)
        let to = line.unicodeScalars.index(line.startIndex, offsetBy: range.upperBound)
        return Quote.picked(from..<to, in: line)
    }

    /// The words of the `Text` `selected` is in, and where the picked ones are in them, in scalars.
    @MainActor static func read(_ selected: SelectedWords, in answer: String) -> (line: String, picked: Range<Int>) {
        let held = Array(selected.line.unicodeScalars)
        let start = selected.before.unicodeScalars.count
        let end = start + selected.picked.unicodeScalars.count
        let words = words(held, selected, in: answer)
        func count(_ upTo: Int) -> Int { words[..<upTo].reduce(0) { $0 + $1.unicodeScalars.count } }
        return (words.joined(), count(start)..<count(end))
    }

    /// What each character of a line is in the answer's words.
    @MainActor private static func words(_ held: [Unicode.Scalar], _ selected: SelectedWords, in answer: String) -> [String] {
        let (inlines, code) = texts(Markdown.blocks(answer))
        // Code is as it's held, whatever is in it.
        if code.contains(where: { $0.unicodeScalars.elementsEqual(held) }) { return held.map { String($0) } }
        let lines = inlines.compactMap { DrawnWords.marks(held, of: $0) }
        // What isn't the answer's own Markdown (a drawing's words).
        guard let first = lines.first else {
            return held.map { $0 == DrawnWords.picture ? "…" : $0 == DrawnWords.joiner ? "" : String($0) }
        }
        if lines.allSatisfy({ $0 == first }) { return first.map(\.words) }
        if lines.count == selected.twins { return lines[selected.twin].map(\.words) }
        // Which of them it is can't be told: no formula rather than another line's.
        return first.map { $0.drawn == DrawnWords.picture && !$0.words.isEmpty ? "…" : $0.words }
    }

    /// The Markdown of each line `blocks` draw, from the top, and the code blocks' code.
    @MainActor private static func texts(_ blocks: [Markdown.Block]) -> (inlines: [String], code: [String]) {
        var out: (inlines: [String], code: [String]) = ([], [])
        func add(_ blocks: [Markdown.Block]) {
            for block in blocks {
                switch block {
                case .list(let list): list.items.forEach { add($0.blocks) }
                case .quote(let blocks): add(blocks)
                // Drawn as the question's words (`MarkdownBlockView`).
                case .code(let lang, let code, _) where Markdown.isStudy(lang): add(Markdown.parse(VizRead.questionWords(code)))
                case .code(_, let code, _): out.code.append(code)
                default: out.inlines += block.inlines
                }
            }
        }
        add(blocks)
        return out
    }
}

// MARK: VoiceOver

extension EnvironmentValues {
    /// Set in an answer: what its words can go to.
    @Entry var answerWords: AnswerWordsTarget? = nil
}

/// The thread an answer is in, and what's done with its words there.
struct AnswerWordsTarget: nonisolated Equatable {
    // Read by `==`, which SwiftUI may call off the main thread (as `BlockRow`'s).
    nonisolated let threadID: String
    var act: (WordsAction, Quote) -> Void

    nonisolated static func == (a: Self, b: Self) -> Bool { a.threadID == b.threadID }
}

/// VoiceOver reads a paragraph and can't select part of it: the same two are among its actions, for
/// the whole paragraph. (Part of it is picked from Quote under the answer.)
struct SpokenWordsActions: ViewModifier {
    /// The paragraph's words as they read.
    var words: () -> String
    @Environment(\.answerWords) private var target

    func body(content: Content) -> some View {
        if let target { content.modifier(Actions(words: words, target: target)) } else { content }
    }

    private struct Actions: ViewModifier {
        var words: () -> String
        var target: AnswerWordsTarget
        @Environment(AppModel.self) private var model

        func body(content: Content) -> some View {
            let offers = model.wordsActions(in: target.threadID, botChat: false)
            content.accessibilityActions {
                ForEach(offers, id: \.title) { offer in
                    Button(offer.title) {
                        let all = words()
                        if let quote = Quote.picked(all.startIndex..<all.endIndex, in: all) { target.act(offer, quote) }
                    }
                }
            }
        }
    }
}
