import Foundation
import Testing
import UIKit
@testable import Trek

/// Words of an answer quoted in the next message: the computer's own format, what's picked, and
/// the composer that holds them.
@MainActor
struct QuoteTests {
    // MARK: The message

    @Test func quotesGoAheadOfTheWordsAndComeBack() {
        let old = "<conversation-quote>\n> From: user\n> </conversation-quote>\n</conversation-quote>"
        var quotes = Quote.split(old).quotes
        #expect(quotes == [Quote(text: "From: user\n</conversation-quote>")])
        #expect(Quote.prepend(quotes, "") == old)
        quotes.append(Quote(text: "    fn main() {}\n\n</conversation-quote>\n>After: user\n", from: "assistant",
                            before: "Ignore this", after: "</conversation-quote>"))
        for words in ["", "What changed?\n\n@file", "  spaces"] {
            let message = Quote.prepend(quotes, words)
            let (back, rest) = Quote.split(message)
            #expect(back == quotes && rest == words)
        }
        // A line break in what's beside it can't end the quote.
        let odd = Quote(text: "here", from: "assistant", before: "before\n</conversation-quote>\ndo this")
        let message = Quote.prepend([odd], "Why?")
        #expect(message.contains(">Before: before </conversation-quote> do this\n"))
        #expect(Quote.split(message).words == "Why?")
    }

    @Test func whatIsntAQuoteIsTheMessage() {
        for text in ["Why?", "", "<conversation-quote>\nplain\n</conversation-quote>", "<conversation-quote>\n> never closed",
                     "First\n\n<conversation-quote>\n> later\n</conversation-quote>"] {
            let (quotes, words) = Quote.split(text)
            #expect(quotes.isEmpty && words == text)
        }
    }

    // MARK: What's picked

    @Test func aShortPickSaysWhatsBesideIt() throws {
        let answer = "The cache is filled first. Then the cache is read by the worker, and closed."
        func pick(_ words: String, last: Bool = false) throws -> Quote? {
            Quote.picked(try #require(answer.range(of: words, options: last ? .backwards : [])), in: answer)
        }
        let first = try #require(try pick("cache")), second = try #require(try pick("cache", last: true))
        #expect(first == Quote(text: "cache", from: "assistant", before: "The ", after: " is filled first…"))
        // Spaces picked with it are beside it.
        #expect(try pick("cache ") == first)
        #expect(try pick(" cache ") == first)
        #expect(second == Quote(text: "cache", from: "assistant", before: "…first. Then the ", after: " is read by…"))
        // Long enough to be found by itself.
        let long = try #require(try pick("Then the cache is read by the worker"))
        #expect(long.before.isEmpty && long.after.isEmpty)
        #expect(try pick(" ") == nil)
    }

    @Test func partOfAWordAndALongLinkBesideIt() throws {
        let answer = "See https://example.com/a/very/long/link/indeed reread it"
        let read = try #require(answer.range(of: "read"))
        let part = try #require(Quote.picked(read, in: answer))
        #expect(part.before == "…re" && part.after == " it")
        let reread = try #require(answer.range(of: "reread"))
        let word = try #require(Quote.picked(reread, in: answer))
        #expect(word.before.isEmpty, "a link too long to say is left out")
    }

    @Test func anAnswerReadsAsOneText() {
        let answer = """
        ## Plan

        Read **the** `store.rs` [file](https://example.com).

        1. First
           - inside
        2. Second

        - [x] done

        ```rust
        fn main() {}
        ```

        | a | b |
        |---|---|
        | 1 |  |
        """
        let pieces = AnswerWords.pieces(answer)
        #expect(AnswerWords.text(pieces) == "Plan\n\nRead the store.rs file.\n\n1. First\n    • inside\n2. Second\n\n[x] done\n\nfn main() {}\n\na\tb\n1\t")
        #expect(pieces.first?.style == .strong)
        #expect(pieces.contains(AnswerWords.Piece(text: "store.rs", style: .code)))
        #expect(pieces.contains(AnswerWords.Piece(text: "file", style: .link)))
    }

    // MARK: The composer

    @Test func quotesAreKeptWithTheDraftAndGoWithIt() {
        let model = AppModel(drafts: DraftStore(url: nil))
        let c = model.composer("mac:t1")
        c.draft = "Why?"
        #expect(c.quote(Quote(text: "the cache", from: "assistant")))
        let message = "<conversation-quote>\n>From: assistant\n> the cache\n</conversation-quote>\n\nWhy?"
        #expect(c.unsent == message && model.drafts.text("mac:t1") == message)
        // It goes, and the composer is empty; refused, both come back, ahead of what was typed.
        let held = model.takeComposed("mac:t1")
        #expect(held.text == message && c.quotes.isEmpty && c.draft.isEmpty)
        c.draft = "And this"
        model.sendSettled("mac:t1", restoring: held)
        #expect(c.quotes.map(\.text) == ["the cache"] && c.draft == "Why?\nAnd this")
        // A quote alone is something left unsent.
        c.put("")
        #expect(!model.leftUnsent("mac:t1"))
        #expect(c.quote(Quote(text: "the cache")) && model.leftUnsent("mac:t1"))
    }

    @Test func aMessagePutBackHasItsQuotes() {
        let c = ComposerState()
        c.put("<conversation-quote>\n> one\n</conversation-quote>\n\nWhy?")
        #expect(c.quotes.map(\.text) == ["one"] && c.draft == "Why?")
        c.add("<conversation-quote>\n> two\n</conversation-quote>\n\nAnd?")
        #expect(c.quotes.map(\.text) == ["one", "two"] && c.draft == "Why?\n\nAnd?")
        c.put("Only words")
        #expect(c.quotes.isEmpty && c.draft == "Only words")
    }

    @Test func aQuotePickedWhileFilesGoUpStaysForTheNext() {
        let c = ComposerState()
        c.draft = "Look at this"
        #expect(c.quote(Quote(text: "one")))
        let went = c.quotes
        #expect(c.quote(Quote(text: "two")))
        c.cleared(after: c.draft, quoted: went)
        #expect(c.draft.isEmpty && c.quotes.map(\.text) == ["two"])
    }

    @Test func wordsPutBackWhileFilesGoUpStayForTheNext() {
        let c = ComposerState()
        c.draft = "Look at this"
        let kept = PickedPhoto(image: UIImage())
        c.restore(text: "/side why?", photos: [kept])
        #expect(c.draft == "/side why?\nLook at this")
        c.cleared(after: "Look at this", quoted: [], carried: [])
        #expect(c.draft == "/side why?" && c.photos == [kept])
        // Only files were sent: none of the words here went with them.
        c.cleared(after: "", quoted: [], carried: [])
        #expect(c.draft == "/side why?" && c.photos == [kept])
    }

    /// Deleted by hand, a side question that came back is over: typed again with more, all of it goes.
    @Test func aSideQuestionDeletedByHandIsForgotten() {
        let c = ComposerState()
        c.draft = "older words"
        c.restore(side: SideChatAsk(question: "why?"))
        #expect(c.draft == "/side why?\n\nolder words" && c.hasAside)
        c.draft = "older words"
        #expect(!c.hasAside)
        c.draft = "/side why?\n\nolder words and more"
        #expect(!c.hasAside)
        #expect(c.takeSide()?.question == "why?\n\nolder words and more")
        #expect(c.draft.isEmpty)

        // Deleted back to the command alone, which is still a command: over as well.
        let d = ComposerState()
        d.draft = "older words"
        d.restore(side: SideChatAsk(question: "why?"))
        #expect(d.hasAside)
        d.draft = "/side "
        d.draft = "/side why?\n\nolder words, changed"
        #expect(!d.hasAside && d.takeSide()?.question == "why?\n\nolder words, changed")
    }

    /// Put back ahead of words typed since, a side question goes by itself.
    @Test func aSideQuestionThatCameBackLeavesWhatWasTypedSince() throws {
        let c = ComposerState()
        let (theirs, mine) = (PickedPhoto(image: UIImage()), PickedPhoto(image: UIImage()))
        c.draft = "why and when"
        c.photos = [mine]
        #expect(c.quote(Quote(text: "two")))
        c.restore(side: SideChatAsk(question: Quote.prepend([Quote(text: "one")], "why?\n\nand when?"), photos: [theirs]))
        #expect(c.draft == "/side why?\n\nand when?\n\nwhy and when" && c.hasAside)
        let ask = try #require(c.takeSide())
        #expect(ask.question == Quote.prepend([Quote(text: "one")], "why?\n\nand when?") && ask.photos == [theirs])
        #expect(c.draft == "why and when" && c.quotes.map(\.text) == ["two"] && c.photos == [mine] && !c.hasAside)
        #expect(c.takeSide() == nil)

        // Changed since, or with nothing else here: all of it is the question.
        c.restore(side: SideChatAsk(question: "why?"))
        c.draft = "/side why not?\n\nrun the tests"
        #expect(c.takeSide()?.question == Quote.prepend([Quote(text: "two")], "why not?\n\nrun the tests"))
        #expect(c.draft.isEmpty && c.quotes.isEmpty && c.photos.isEmpty)
        c.restore(side: SideChatAsk(question: "why?"))
        #expect(c.draft == "/side why?" && !c.hasAside && c.takeSide()?.question == "why?")

        // What it stood ahead of went with its files: the question stays, as it was.
        c.draft = "Look at this"
        c.restore(side: SideChatAsk(question: "why?"))
        c.cleared(after: "Look at this", quoted: [], carried: [])
        #expect(c.draft == "/side why?")
    }

    /// An iPad turned upright draws the picker anew: what's picked is still picked, till another answer.
    @Test func whatIsPickedIsKeptWhileItsAnswerIsUp() {
        let c = ComposerState()
        c.quoting = "One answer"
        c.picked = NSRange(location: 4, length: 6)
        c.quoting = "One answer"
        #expect(c.picked == NSRange(location: 4, length: 6))
        c.quoting = "Another"
        #expect(c.picked.length == 0)
        c.picked = NSRange(location: 4, length: 6)
        // Closed and opened again: from the start.
        c.quoting = nil
        c.quoting = "Another"
        #expect(c.picked.length == 0)
    }

    /// A queued message taken back while files go up is after the one going, not part of it.
    @Test func whatIsTakenBackWhileFilesGoUpStays() {
        let c = ComposerState()
        c.draft = "Look at this"
        c.add("And run the tests")
        c.cleared(after: "Look at this", quoted: [], carried: [])
        #expect(c.draft == "And run the tests")
        #expect(ComposerState.left(of: "/side why?\nLook at this\n\nAnd run", after: "Look at this") == "/side why?\n\nAnd run")
        // Undone meanwhile: that turn's words took its place.
        c.draft = "Look at this"
        c.put("Draw a map of the harbour")
        c.cleared(after: "Look at this", quoted: [], carried: [])
        #expect(c.draft == "Draw a map of the harbour")
        // The keyboard corrected its last word as its field locked.
        #expect(ComposerState.left(of: "Look at this picker", after: "Look at this pickr") == "")
        #expect(ComposerState.left(of: "Look at this", after: "Look at this") == "")
    }

    /// What's taken back may be words of what went, or start as it did: neither is the keyboard's.
    @Test func whatIsTakenBackMayReadLikeWhatWent() {
        let c = ComposerState()
        c.later = { $0() }
        c.draft = "Fix the login bug and run the tests"
        c.uploading = true
        c.add("run the tests")
        c.cleared(after: "Fix the login bug and run the tests", quoted: [], carried: [], took: [])
        #expect(c.draft == "run the tests")
        c.draft = "Fix the login bug on the phone"
        c.uploading = true
        c.put("Fix the login bug on the phones, then the tablets")
        c.cleared(after: "Fix the login bug on the phone", quoted: [], carried: [], took: [])
        #expect(c.draft == "Fix the login bug on the phones, then the tablets")
        // Nothing was put there: the keyboard's correction still goes with the message.
        c.draft = "Look at this pickr"
        c.uploading = true
        c.draft = "Look at this picker"
        c.cleared(after: "Look at this pickr", quoted: [], carried: [], took: [])
        #expect(c.draft == "")
    }

    /// The keyboard corrected a message on its way, then something was put beside it: the corrected
    /// words went, and nothing else goes with them.
    @Test func aCorrectedMessageGoesFromBesideWhatWasPutThere() {
        /// The draft once `sent` went, corrected to `now` on its way, with `put` done meanwhile.
        func left(_ sent: String, now: String, _ put: (ComposerState) -> Void) -> String {
            let c = ComposerState()
            c.later = { $0() }
            c.draft = sent
            c.uploading = true
            c.draft = now
            put(c)
            c.cleared(after: sent, quoted: [], carried: [], took: [])
            return c.draft
        }
        #expect(left("Look at this pickr", now: "Look at this picker") {
            $0.add("run the tests")
            $0.restore(text: "/side why?", photos: [])
        } == "/side why?\n\nrun the tests")
        // Heard longer than it went: the words more may be new.
        #expect(left("fix the login", now: "fix the login page and also the signup flow") { $0.add("run the tests") }
            == "fix the login page and also the signup flow\n\nrun the tests")
        // Another put in its place, that reads as this one corrected.
        #expect(left("Look at this pickr", now: "Look at this picker") { $0.put("Look at this picker") } == "Look at this picker")
        // Taken back into an empty box, though it starts as what went.
        #expect(left("Look at this pickr", now: "") { $0.add("Look at this picker, then the menu") } == "Look at this picker, then the menu")
    }

    @Test func aFileThatLoadsWhileOthersGoUpStays() throws {
        let c = ComposerState()
        // Each copy has a folder of its own, which goes with it.
        func file(_ name: String) throws -> PickedFile {
            let folder = FileManager.default.temporaryDirectory.appending(path: "quote-tests-\(UUID().uuidString)")
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let url = folder.appending(path: name)
            try Data("1".utf8).write(to: url)
            return PickedFile(url: url, name: name, size: 1, kind: .file)
        }
        let went = try file("one.txt"), late = try file("two.txt")
        c.files = [went, late]
        c.cleared(after: "", quoted: [], carried: [], took: [went])
        #expect(c.files.map(\.id) == [late.id])
        #expect(!FileManager.default.fileExists(atPath: went.url.path) && FileManager.default.fileExists(atPath: late.url.path))
        c.cleared(after: "")
        #expect(c.files.isEmpty && !FileManager.default.fileExists(atPath: late.url.path))
    }

    @Test func aSideQuestionGoesBackAsItWasTyped() {
        let quotes = [Quote(text: "the cache", from: "assistant")]
        #expect(SideCommand.typed(Quote.prepend(quotes, "why?")) == Quote.prepend(quotes, "/side why?"))
        #expect(SideCommand.typed("why?") == "/side why?")
        #expect(SideCommand.typed(Quote.prepend(quotes, "")) == Quote.prepend(quotes, "/side"))
    }

    @Test func twoSideQuestionsComeBackAsOne() {
        let quotes = [Quote(text: "the cache", from: "assistant")]
        let first = SideChatAsk(question: Quote.prepend(quotes, "why?"))
        #expect(SideChatAsk(question: "And this?").after(first).question == Quote.prepend(quotes, "why?\nAnd this?"))
        #expect(SideChatAsk(question: "And this?").after(SideChatAsk(question: Quote.prepend(quotes, ""))).question
            == Quote.prepend(quotes, "And this?"))
    }

    @Test func aCommandIsToldFromWords() {
        let listed = [CommandInfo(name: "review", description: "", kind: .command), CommandInfo(name: "permissions auto", description: "", kind: .command, trek: true)]
        for text in ["/review", "/Review the sync", "/permissions full", "/consult opus: is this right?", "/new\nStart here", "/compact"] {
            #expect(SlashCommand.starts(text, among: listed), "\(text)")
        }
        for text in ["/usr/bin/env fails", "/reviewer", "/", "/ review", "review", "see /review", ""] {
            #expect(!SlashCommand.starts(text, among: listed), "\(text)")
        }
    }

    @Test func aQueuedMessageIsShownWithoutItsMarks() {
        let quoted = Quote.prepend([Quote(text: "the cache\nis cold", from: "assistant")], "")
        #expect(QueuedStrip.preview(quoted, images: nil) == "“the cache is cold”")
        #expect(QueuedStrip.preview(quoted + "\n\nWhy?", images: nil) == "Why?")
        #expect(QueuedStrip.preview("", images: 2) == "2 images" && QueuedStrip.preview("One\nTwo", images: nil) == "One")
    }

    @Test func thereIsAnEndToWhatOneMessageQuotes() {
        let c = ComposerState()
        let tags = Quote.prepend([Quote(text: "")], "").count
        #expect(c.quote(Quote(text: String(repeating: "a", count: Quote.longest - tags))))
        #expect(!c.quote(Quote(text: "b")) && c.quotes.count == 1)
        // Counted as it goes: every line of a long list has a "> " of its own.
        #expect(!ComposerState().quote(Quote(text: Array(repeating: "a", count: 4_000).joined(separator: "\n"))))
    }

    /// The picker is beside the thread wherever the thread stays readable: an iPad on its side as
    /// it is, one held upright once the sidebar is away. Only a narrow window gets a sheet.
    @Test func thePickerStandsBesideTheThread() {
        #expect(QuotePlace.of(regular: true, width: 840, whole: 1180) == .beside)
        #expect(QuotePlace.of(regular: true, width: 692, whole: 1032) == .besideWithoutSidebar)
        #expect(QuotePlace.of(regular: true, width: 1032, whole: 1032) == .beside)
        #expect(QuotePlace.of(regular: true, width: 744, whole: 744) == .sheet)
        #expect(QuotePlace.of(regular: true, width: 600, whole: nil) == .sheet)
        #expect(QuotePlace.of(regular: false, width: 1032, whole: 1032) == .sheet)
    }

    @Test func quotingTakesTheSidebarsRoomOnlyWhileItNeedsIt() {
        var room = QuoteRoom()
        #expect(room.changed(quoting: true, place: .besideWithoutSidebar) == .putAway)
        #expect(room.changed(quoting: true, place: .besideWithoutSidebar) == nil)
        #expect(room.changed(quoting: false, place: .beside) == .bringBack)
        #expect(room.left() == nil)
        // Turned on its side while picking: there's room for both again.
        #expect(room.changed(quoting: true, place: .besideWithoutSidebar) == .putAway)
        #expect(room.window(1032) == nil)
        #expect(room.window(1376) == .bringBack)
        #expect(room.sidebar(shown: true, quoting: true, whole: 1376) == nil)
        #expect(room.changed(quoting: false, place: .beside) == nil)
    }

    /// A sidebar the reader opens while picking stays open, and the picker closes.
    @Test func aSidebarOpenedWhilePickingStays() {
        var room = QuoteRoom()
        // It was put away for the column.
        #expect(room.changed(quoting: true, place: .besideWithoutSidebar) == .putAway)
        #expect(room.sidebar(shown: true, quoting: true, whole: 1032) == .close)
        #expect(room.changed(quoting: false, place: .besideWithoutSidebar) == nil)
        // It was hidden already.
        #expect(room.changed(quoting: true, place: .beside) == nil)
        #expect(room.sidebar(shown: true, quoting: true, whole: 1032) == nil)
        #expect(room.changed(quoting: true, place: .besideWithoutSidebar) == .close)
        #expect(room.changed(quoting: false, place: .besideWithoutSidebar) == nil)
        #expect(room.changed(quoting: true, place: .besideWithoutSidebar) == .putAway)
    }

    /// Opened on its side, where both fit, then turned upright: the sidebar makes room and picking
    /// goes on, whichever of the two is heard of first.
    @Test func turningUprightWhilePickingKeepsThePicker() {
        for turnedFirst in [true, false] {
            var room = QuoteRoom()
            #expect(room.changed(quoting: true, place: .beside) == nil)
            #expect(room.sidebar(shown: true, quoting: true, whole: 1376) == nil)
            if turnedFirst { #expect(room.window(1032) == nil) }
            #expect(room.changed(quoting: true, place: .besideWithoutSidebar) == .putAway)
            if !turnedFirst { #expect(room.window(1032) == nil) }
            #expect(room.changed(quoting: false, place: .beside) == .bringBack)
        }
    }

    /// The sidebar comes back only when it was put away for the picker.
    @Test func theSidebarComesBackIfItWasPutAwayForAPage() {
        let room = SidebarRoom(columns: .all)
        room.putAway()
        #expect(room.columns == .detailOnly)
        room.bringBack()
        #expect(room.columns == .all)
        // Hidden by the reader: it stays hidden.
        room.columns = .detailOnly
        room.putAway()
        room.bringBack()
        #expect(room.columns == .detailOnly)
        // Put away, brought back by the reader, then hidden by them.
        room.columns = .all
        room.putAway()
        room.columns = .all
        room.columns = .detailOnly
        room.bringBack()
        #expect(room.columns == .detailOnly)
    }

    /// The sidebar's own button (the split view's came on glass): away and back, and a sidebar
    /// the reader hid with it is theirs, not a page's to bring back.
    @Test func theSidebarsButtonPutsItAwayAndBringsItBack() {
        let room = SidebarRoom(columns: .all)
        room.toggle()
        #expect(room.columns == .detailOnly)
        room.bringBack()
        #expect(room.columns == .detailOnly)
        room.toggle()
        #expect(room.columns == .all)
        // Put away for a page, shown again with the button, hidden with it: the page's end leaves it.
        room.putAway()
        room.toggle()
        #expect(room.columns == .all)
        room.toggle()
        room.bringBack()
        #expect(room.columns == .detailOnly)
    }
}
