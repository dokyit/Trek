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
        guard let selected = SelectedWords(in: cell), !selected.picked.allSatisfy(\.isWhitespace) else { return nil }
        let offers = offers()
        guard !offers.isEmpty else { return nil }
        return UIMenu(options: .displayInline, children: offers.map { offer in
            UIAction(title: offer.title, image: UIImage(named: offer.symbol)) { [weak cell] _ in
                guard let quote = AnswerWords.quote(selected, of: answer) else { return }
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
}

extension SelectedWords {
    @MainActor init?(in view: UIView) {
        guard let input = Self.holder(in: view) as? any UITextInput, let range = input.selectedTextRange, !range.isEmpty,
              let picked = input.text(in: range) else { return nil }
        func text(_ from: UITextPosition, _ to: UITextPosition) -> String {
            input.textRange(from: from, to: to).flatMap { input.text(in: $0) } ?? ""
        }
        self.init(before: text(input.beginningOfDocument, range.start), picked: picked, after: text(range.end, input.endOfDocument))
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

nonisolated extension AnswerWords {
    /// The quote of `selected`, with what's beside it in `answer` when it's short, as the picker
    /// makes it.
    @MainActor static func quote(_ selected: SelectedWords, of answer: String) -> Quote? {
        let (line, range) = read(selected, formulas: formulas(in: selected, of: answer))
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

    /// The `Text` `selected` is in without what only sets it (a chip's spaces, its badge and the
    /// joiners in its path: `Inline.chip`), and where the picked words are in it, in scalars.
    /// `formulas`: the source of each one drawn in it, in order.
    static func read(_ selected: SelectedWords, formulas: [String] = []) -> (line: String, picked: Range<Int>) {
        let held = Array((selected.before + selected.picked + selected.after).unicodeScalars)
        let start = selected.before.unicodeScalars.count
        let end = start + selected.picked.unicodeScalars.count
        var out = String.UnicodeScalarView()
        var size = 0, from = 0, to = 0, drawn = 0
        func digit(_ i: Int) -> Bool { held.indices.contains(i) && ("0"..."9").contains(held[i]) }
        for (i, c) in held.enumerated() {
            if i == start { from = size }
            if i == end { to = size }
            let kept: String
            switch c {
            case "\u{2060}": kept = ""
            // Beside a chip; between digits it's the answer's own ("10 000").
            case "\u{2009}": kept = digit(i - 1) && digit(i + 1) ? String(c) : ""
            case "\u{202F}": kept = i > 0 && held[i - 1] == picture ? "" : String(c)
            case picture where i + 1 < held.count && held[i + 1] == "\u{202F}": kept = ""
            case picture:
                kept = drawn < formulas.count ? formulas[drawn] : "…"
                drawn += 1
            default: kept = String(c)
            }
            out.append(contentsOf: kept.unicodeScalars)
            size += kept.unicodeScalars.count
        }
        if start == held.count { from = size }
        if end == held.count { to = size }
        return (String(out), from..<to)
    }

    /// What a picture in a `Text` is in its words.
    private static let picture: Unicode.Scalar = "\u{FFFC}"

    /// The sources of the formulas drawn in the line `selected` is in, found by the rest of it.
    @MainActor private static func formulas(in selected: SelectedWords, of answer: String) -> [String] {
        guard (selected.before + selected.picked + selected.after).unicodeScalars.contains(picture) else { return [] }
        let line = read(selected).line
        for markdown in Markdown.blocks(answer).flatMap(\.inlines) where MathInline.hasMath(markdown) {
            let (words, sources) = MathInline.words(markdown)
            if words == line { return sources }
        }
        return []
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
