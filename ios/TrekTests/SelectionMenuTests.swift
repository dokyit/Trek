import SwiftUI
import Testing
import UIKit
@testable import Trek

/// Quote and Consult in the system's menu over words selected in an answer.
@MainActor
struct SelectionMenuTests {
    private let answer = """
    ## Plan

    The cache is read from `src/store.rs` and `warm()`, then closed.

    - First
    - Where $x^2$ grows, it stops

    ```swift
    let a = 1
    ```
    """

    // MARK: The words

    private func read(_ s: SelectedWords, in answer: String) -> (line: String, picked: String) {
        let (line, picked) = AnswerWords.read(s, in: answer)
        return (line, Array(line.unicodeScalars)[picked].map(String.init).joined())
    }

    @Test func aChipsFurnitureIsntQuoted() {
        // As `Inline.chip` sets a path: a badge, and joiners that keep it on one line.
        let s = SelectedWords(before: "The cache is read from \u{2009}\u{FFFC}\u{202F}src/\u{2060}st", picked: "ore.rs\u{2009} and \u{2009}warm()",
                              after: "\u{2009}, then closed.")
        #expect(read(s, in: answer) == ("The cache is read from src/store.rs and warm(), then closed.", "ore.rs and warm()"))
        // The badge alone is nothing to quote.
        let badge = SelectedWords(before: "The cache is read from \u{2009}", picked: "\u{FFFC}\u{202F}",
                                  after: "src/\u{2060}store.rs\u{2009} and \u{2009}warm()\u{2009}, then closed.")
        #expect(AnswerWords.quote(badge, of: answer) == nil)
    }

    @Test func theAnswersOwnNarrowSpacesStay() {
        for line in ["10\u{2009}000 et 10\u{202F}000 !", "It weighs 5\u{2009}kg", "👩‍👩‍👧 ok"] {
            #expect(read(SelectedWords(picked: line), in: line) == (line, line))
            // In code too.
            #expect(read(SelectedWords(picked: line), in: "```\n\(line)\n```") == (line, line))
        }
        #expect(read(SelectedWords(picked: "Que vaut \u{FFFC}\u{202F}?"), in: "Que vaut $x^2$\u{202F}?").line == "Que vaut $x^2$\u{202F}?")
        #expect(read(SelectedWords(picked: "\u{FFFC} is 5\u{2009}kg"), in: "$m$ is 5\u{2009}kg").line == "$m$ is 5\u{2009}kg")
    }

    @Test func linesThatDifferOnlyInTheirFormulasAreToldApart() {
        let list = "- $a$ grows\n- $b$ grows"
        var s = SelectedWords(picked: "\u{FFFC} grows", twin: 1, twins: 2)
        #expect(read(s, in: list).line == "$b$ grows")
        s.twin = 0
        #expect(read(s, in: list).line == "$a$ grows")
        // Which one isn't known: no formula, rather than the other's.
        s.twins = 1
        #expect(read(s, in: list).line == "… grows")
        #expect(read(s, in: "- $a$ grows\n- $a$ grows").line == "$a$ grows")
    }

    /// A long answer is drawn in parts, each in a cell of its own.
    @Test func aFormulaIsFoundInThePartItsCellShows() throws {
        let s = SelectedWords(picked: "\u{FFFC} grows")
        #expect(try #require(AnswerWords.quote(s, of: "- $a$ grows\n- $b$ grows", part: "- $b$ grows")).text == "$b$ grows")
    }

    @Test func aTutorsQuestionIsQuotedAsItReads() {
        let block = "```trek-study\n{\"kind\":\"check\",\"title\":\"What is $x^2$ in `src/a.rs`?\",\"options\":[\"4\",\"9\"],\"answer\":\"B\"}\n```"
        let held = "What is \u{FFFC} in \u{2009}\u{FFFC}\u{202F}src/\u{2060}a.rs\u{2009}?"
        #expect(read(SelectedWords(picked: held), in: block).line == "What is $x^2$ in src/a.rs?")
    }

    @Test func codeIsQuotedCharacterForCharacter() {
        let code = "a\u{2060}b \u{FFFC} c"
        #expect(read(SelectedWords(picked: code), in: "```\n\(code)\n```").line == code)
    }

    /// One Trek can't draw shows its source in a chip.
    @Test func aFormulaShownAsItsSourceIsQuotedSo() {
        #expect(read(SelectedWords(picked: "So \u{2009}$\u{2060}\\nope{x}\u{2060}$\u{2009}!"), in: "So $\\nope{x}$!").line == "So $\\nope{x}$!")
    }

    @Test func aFormulaReadAloudIsQuotedAsWritten() {
        #expect(AnswerWords.line("The set \\(\\{a, b\\}\\) is **closed**") == "The set \\(\\{a, b\\}\\) is closed")
        #expect(AnswerWords.line("$a*b*c$ and `x`") == "$a*b*c$ and x")
    }

    @Test func aShortPickSaysWhatsBesideItInTheWholeAnswer() throws {
        let first = try #require(AnswerWords.quote(SelectedWords(picked: "First"), of: answer))
        #expect(first.text == "First" && first.from == "assistant")
        #expect(first.before.hasSuffix("• ") && first.after.hasPrefix(" • Where"))
        // As the picker quotes the same words.
        let whole = AnswerWords.text(AnswerWords.pieces(answer))
        #expect(try first == Quote.picked(#require(whole.range(of: "First")), in: whole))
        // Not in the answer once: by the line alone.
        let twice = try #require(AnswerWords.quote(SelectedWords(before: "a ", picked: "b", after: " c"), of: "a b c\n\na b c"))
        #expect(twice.before == "a " && twice.after == " c")
        #expect(AnswerWords.quote(SelectedWords(picked: " \n"), of: answer) == nil)
    }

    @Test func aFormulaIsQuotedAsWritten() throws {
        let q = try #require(AnswerWords.quote(SelectedWords(before: "Where ", picked: "\u{FFFC} grows", after: ", it stops"), of: answer))
        #expect(q.text == "$x^2$ grows")
    }

    // MARK: Where they're offered

    private func model(_ connection: ConnectionState = .connected, serves: Bool = true, agents: Bool = true) -> AppModel {
        let link = HostLink(paired: PairedMac(address: "10.0.0.2:7420", token: "t", hostName: "W-Desk", hostId: "book", transport: .plain),
                            backend: RecordingBackend())
        link.connection = connection
        link.features = serves ? [MacFeature.consult.rawValue] : []
        link.agents = agents ? MockHost().agents : []
        let model = AppModel(drafts: DraftStore(url: nil))
        model.links = [link]
        return model
    }

    @Test func consultOnlyWhereItCanGo() {
        let tid = "book:t"
        #expect(model().wordsActions(in: tid, botChat: false) == [.quote, .consult])
        #expect(model().wordsActions(in: tid, botChat: true) == [])
        #expect(model(.offline("gone")).wordsActions(in: tid, botChat: false) == [.quote])
        #expect(model(serves: false).wordsActions(in: tid, botChat: false) == [.quote])
        #expect(model(agents: false).wordsActions(in: tid, botChat: false) == [.quote])
    }

    // MARK: The composer

    @Test func consultKeepsWhoIsPicked() {
        let c = ComposerState()
        #expect(c.take(.quote, Quote(text: "one")))
        #expect(c.quotes.map(\.text) == ["one"] && c.focusRequest == 1 && c.consultRequest == 0)
        let picked = ConsultRequest(with: ["codex/gpt-5.6-sol/high"], style: .discuss, implement: false)
        c.consult = picked
        #expect(c.take(.consult, Quote(text: "two")))
        #expect(c.quotes.map(\.text) == ["one", "two"] && c.consult == picked && c.focusRequest == 1 && c.consultRequest == 1)
        #expect(!c.take(.consult, Quote(text: String(repeating: "a", count: Quote.longest))))
        #expect(c.quotes.count == 2 && c.consultRequest == 1)
    }

    // MARK: SwiftUI's own selection

    /// A transcript's cell with `text` in it, its first `Text` selected whole.
    private func selected(_ text: String) async throws -> (cell: TranscriptCell, window: UIWindow) {
        let scene = try #require(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(x: 0, y: 0, width: 393, height: 800)
        let page = UIViewController()
        window.rootViewController = page
        window.makeKeyAndVisible()
        let cell = TranscriptCell(frame: CGRect(x: 0, y: 0, width: 393, height: 300))
        page.view.addSubview(cell)
        cell.configure(AnyView(MarkdownText(text: text).textSelection(.enabled)), id: "a", parent: page)
        func input(_ v: UIView) -> (UIView & UITextInput)? {
            if let t = v as? UIView & UITextInput { return t }
            return v.subviews.lazy.compactMap(input).first
        }
        var found: (UIView & UITextInput)?
        for _ in 0..<50 where found == nil {
            cell.layoutIfNeeded()
            try await Task.sleep(for: .milliseconds(20))
            found = input(cell)
        }
        let field = try #require(found, "SwiftUI draws selectable text with no text input in it")
        #expect(field.becomeFirstResponder())
        field.selectedTextRange = field.textRange(from: field.beginningOfDocument, to: field.endOfDocument)
        return (cell, window)
    }

    @Test func wordsSelectedInAnAnswerAreQuoted() async throws {
        guard #available(iOS 27.0, *) else { return }
        let text = "The cache is read from `src/store.rs` and `warm()`, then closed."
        let (cell, window) = try await selected(text)
        defer { window.isHidden = true }
        var got: [(WordsAction, Quote)] = []
        let clipboard = UIPasteboard.general.changeCount
        let menu = try #require(AnswerMenu(answer: text, offers: { [.quote, .consult] }, act: { got.append(($0, $1)) }).menu(in: cell))
        let actions = menu.children.compactMap { $0 as? UIAction }
        #expect(actions.map(\.title) == ["Quote", "Consult"] && actions.allSatisfy { $0.image != nil })
        for a in actions { UIControl().sendAction(a) }
        #expect(got.map(\.0) == [.quote, .consult])
        #expect(got.allSatisfy { $0.1 == Quote(text: "The cache is read from src/store.rs and warm(), then closed.", from: "assistant") })
        #expect(UIPasteboard.general.changeCount == clipboard)
        #expect(SelectedWords.holder(in: cell) == nil, "the selection goes")
        // Nowhere to send them: nothing of Trek's in the menu.
        #expect(AnswerMenu(answer: text, offers: { [] }, act: { _, _ in }).menu(in: cell) == nil)
    }

    /// As SwiftUI holds them: a table's cells that are a formula each.
    @Test func theFormulaOfTheCellSelectedIsQuoted() async throws {
        guard #available(iOS 27.0, *) else { return }
        let text = "| $x^2$ | $y^3$ |\n|---|---|\n| $z^4$ | $w^5$ |"
        let (cell, window) = try await selected(text)
        defer { window.isHidden = true }
        func inputs(_ v: UIView) -> [UIView & UITextInput] {
            if let t = v as? UIView & UITextInput { return [t] }
            return v.subviews.flatMap(inputs)
        }
        var got: Set<String> = []
        for field in inputs(cell) {
            #expect(field.becomeFirstResponder())
            field.selectedTextRange = field.textRange(from: field.beginningOfDocument, to: field.endOfDocument)
            let at = field.convert(field.bounds, to: cell)
            let quote = try #require(SelectedWords(in: cell).flatMap { AnswerWords.quote($0, of: text) })
            got.insert(quote.text)
            if at.minY < 20, at.minX < 40 { #expect(quote.text == "$x^2$") }
        }
        #expect(got == ["$x^2$", "$y^3$", "$z^4$", "$w^5$"])
    }
}
