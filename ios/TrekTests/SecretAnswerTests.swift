import Foundation
import Testing
import UIKit
@testable import Trek

/// A secret an agent asks for, given from this device: where it may go, where it never shows, and
/// how long it's kept. Values are made up as each test runs.
@MainActor
struct SecretAnswerTests {
    // MARK: Fakes

    private static func made() -> String { "made-up-\(UUID().uuidString)" }
    private static let pin = Transport.tls(.full(String(repeating: "ab", count: 32)))
    private let ask = SecretAsk(requestId: "trek-secret-ask-3", name: "HUT_KEY", why: "To fetch the forecast.")

    private func row(_ id: String, needs: String? = "Needs HUT_KEY. Enter it on this Mac.", secret: SecretAsk? = nil) -> ThreadSummary {
        var t = ThreadSummary(id: id, title: "Hut forecasts", project: nil, agent: AgentRef(key: "claude-code", name: "Claude Code"),
                              model: nil, modelLabel: nil, runState: .needsYou, needs: needs.map { Needs(kind: .question, text: $0) },
                              section: .inbox, unseen: false, pinned: false, branch: nil, worktree: false, activity: nil,
                              workingSince: nil, updatedAt: 1, additions: 0, deletions: 0)
        t.secret = secret
        return t
    }

    private func setUp(_ transport: Transport = pin, serves: Bool = true, waiting: Bool = true,
                       drafts: DraftStore = DraftStore(url: nil)) -> (model: AppModel, link: HostLink, backend: RecordingBackend) {
        let backend = RecordingBackend()
        let link = HostLink(paired: PairedMac(address: "10.0.0.2:7420", token: "t", hostName: "W-Desk", hostId: "book", transport: transport),
                            backend: backend)
        link.connection = .connected
        link.features = serves ? [MacFeature.secretAnswer.rawValue] : []
        link.after = { _, _ in }
        let model = AppModel(drafts: drafts)
        model.allowSharing()
        model.links = [link]
        model.threads = [model.qualify(row("t", needs: waiting ? "Needs HUT_KEY. Enter it on this Mac." : nil,
                                           secret: serves && waiting ? ask : nil), on: link)]
        return (model, link, backend)
    }

    private func entry(_ value: String? = nil, clipboard: SecretEntry.Clipboard = .init(count: { 1 }, empty: {})) -> SecretEntry {
        let e = SecretEntry()
        e.clipboard = clipboard
        e.moved(to: "t/3")
        if let value { e.type(value) }
        return e
    }

    private func answers(_ backend: RecordingBackend) -> [[String: Any]] {
        backend.sent.map { $0.message.json(id: $0.id) }.filter { $0["type"] as? String == "answer" }
    }

    // MARK: What's sent

    @Test func theAnswerIsWhatTheMacTakes() throws {
        let value = Self.made()
        let (model, link, backend) = setUp()
        let e = entry("  \(value)\n")
        model.answerSecret(e, ask, in: "book:t", declined: false)
        #expect(e.phase == .sending)
        #expect(!e.isEmpty, "kept till the Mac has it")
        let sent = try #require(answers(backend).first)
        #expect(sent["thread_id"] as? String == "t")
        #expect(sent["request_id"] as? String == "trek-secret-ask-3")
        let response = try #require(sent["response"] as? [String: Any])
        #expect(response["kind"] as? String == "secret")
        #expect(response["value"] as? String == value, "without the spaces copied around it")
        // Sent twice by a double tap: no.
        model.answerSecret(e, ask, in: "book:t", declined: false)
        #expect(answers(backend).count == 1)
        link.reply(backend.sent.last?.id, .ack(re: nil, threadId: nil))
        #expect(e.phase == .given)
        #expect(e.value.isEmpty)
    }

    @Test func decliningSendsNoValue() throws {
        let (model, link, backend) = setUp()
        let e = entry(Self.made())
        model.answerSecret(e, ask, in: "book:t", declined: true)
        let response = try #require(answers(backend).first?["response"] as? [String: Any])
        #expect(response["kind"] as? String == "secret")
        #expect(response.keys.contains("value") == false)
        link.reply(backend.sent.last?.id, .ack(re: nil, threadId: nil))
        #expect(e.phase == .declined)
        #expect(e.value.isEmpty)
    }

    @Test func anEmptyOneIsNotSent() {
        let (model, _, backend) = setUp()
        let e = entry("  \n ")
        model.answerSecret(e, ask, in: "book:t", declined: false)
        #expect(backend.sent.isEmpty)
        #expect(e.phase == .typing)
    }

    // MARK: Where it may go

    /// Over a link anyone on the network could read: never, whoever asks for it to be sent.
    @Test func itNeverGoesUnencrypted() {
        let (model, link, backend) = setUp(.plain)
        #expect(!link.takesSecrets)
        let value = Self.made()
        let e = entry(value)
        model.answerSecret(e, ask, in: "book:t", declined: false)
        #expect(backend.sent.isEmpty)
        #expect(e.phase == .typing && e.value == value)
        #expect(e.note?.contains("isn’t encrypted") == true)
        // Saying no carries nothing: it goes.
        model.answerSecret(e, ask, in: "book:t", declined: true)
        #expect(answers(backend).count == 1)
    }

    /// Nothing waits to be sent later: not while the Mac is found again, not after a drop.
    @Test func nothingIsQueued() {
        let (model, link, backend) = setUp()
        let value = Self.made()
        for state in [ConnectionState.connecting, .offline("")] {
            link.connection = state
            let e = entry(value)
            model.answerSecret(e, ask, in: "book:t", declined: false)
            model.answerSecret(e, ask, in: "book:t", declined: true)
            #expect(e.phase == .typing && e.value == value, "what was typed stays")
        }
        #expect(!HostLink.waits(.answer(threadId: "t", requestId: "r", response: .secret(SecretValue(value)))))
        #expect(!HostLink.waits(.answer(threadId: "t", requestId: "r", response: .secret(nil))))
        #expect(link.heldCount == 0)
        link.connection = .connected
        #expect(answers(backend).isEmpty)
    }

    @Test func aDroppedConnectionLeavesItInTheField() {
        let (model, link, _) = setUp()
        let value = Self.made()
        let e = entry(value)
        model.answerSecret(e, ask, in: "book:t", declined: false)
        link.failPending()
        #expect(e.phase == .typing && e.value == value)
        #expect(e.note?.contains("W-Desk didn’t say it arrived") == true)
    }

    @Test func answeredMeanwhileOnTheMacItsLetGoOf() {
        let (model, link, backend) = setUp()
        let e = entry(Self.made())
        model.answerSecret(e, ask, in: "book:t", declined: false)
        link.reply(backend.sent.last?.id, .error(re: nil, code: .conflict, message: "Already answered"))
        #expect(e.value.isEmpty)
        #expect(model.toast?.text.contains("answered already") == true)
    }

    // MARK: How long it's kept

    @Test func itGoesWithItsCard() {
        let e = entry(Self.made())
        #expect(e.moved(to: nil), "typed and never sent: said")
        #expect(e.value.isEmpty)
        #expect(!e.moved(to: "t/4"), "nothing was typed for the next one")
        e.type(Self.made())
        _ = e.send()
        #expect(!e.moved(to: nil), "it was on its way")
        #expect(e.value.isEmpty && e.phase == .typing)
    }

    /// Left for a moment (to copy a key), it's there on the way back; left for longer, it's gone.
    @Test func itGoesWhenTheAppIsLeftForAWhile() async throws {
        let value = Self.made()
        let e = entry(value)
        var woken: CheckedContinuation<Void, Never>?
        e.rest = { seconds in
            #expect(seconds == SecretEntry.keptAway)
            await withCheckedContinuation { woken = $0 }
        }
        e.shown = true
        e.left()
        #expect(!e.shown, "hidden at once, for the app switcher's picture")
        while woken == nil { await Task.yield() }
        e.back()
        woken?.resume()
        woken = nil
        for _ in 0..<20 { await Task.yield() }
        #expect(e.value == value, "back in time")

        e.left()
        while woken == nil { await Task.yield() }
        woken?.resume()
        let end = Date().addingTimeInterval(5)
        while !e.value.isEmpty, Date() < end { await Task.yield() }
        #expect(e.value.isEmpty)
        #expect(e.note == "What you typed was cleared while Trek was in the background.")
    }

    /// iOS stops an app about 30 seconds after it's left: what has to be let go of goes before.
    @Test func itsClearedWhileTheAppStillRuns() {
        #expect(SecretEntry.keptAway < 30)
    }

    @Test func aPasteGoesFromTheClipboardOnceSent() {
        var count = 7, emptied = 0
        let clipboard = SecretEntry.Clipboard(count: { count }, empty: { emptied += 1 })
        var e = entry(clipboard: clipboard)
        e.paste(" \(Self.made())\n")
        #expect(!e.value.hasSuffix("\n"))
        // Taken as it goes: the app may be left, or the card gone, before the answer comes.
        let tidy = e.clipboardTidy()
        _ = e.send()
        e.moved(to: nil)
        #expect(emptied == 0)
        tidy()
        #expect(emptied == 1)
        // Something else was copied since: that's left alone.
        e = entry(clipboard: clipboard)
        e.paste(Self.made())
        let late = e.clipboardTidy()
        count = 8
        late()
        // And so is what was pasted, once something else was typed in its place.
        e = entry(clipboard: clipboard)
        e.paste(Self.made())
        e.type(Self.made())
        e.clipboardTidy()()
        // And so is a clipboard nothing was pasted from.
        e = entry(Self.made(), clipboard: clipboard)
        e.clipboardTidy()()
        #expect(emptied == 1)
    }

    /// Given: the clipboard is emptied even if the card has gone by then. Refused or declined: not.
    @Test func theAnswerDecidesTheClipboard() {
        for (declined, reply, emptied) in [(false, ServerMessage.ack(re: nil, threadId: nil), 1), (false, .error(re: nil, code: .badRequest, message: "No"), 0), (true, .ack(re: nil, threadId: nil), 0)] {
            let (model, link, backend) = setUp()
            var times = 0
            let e = entry(clipboard: .init(count: { 1 }, empty: { times += 1 }))
            e.paste(Self.made())
            model.answerSecret(e, ask, in: "book:t", declined: declined)
            e.moved(to: nil)
            link.reply(backend.sent.last?.id, reply)
            #expect(times == emptied)
        }
    }

    /// A computer that couldn't save it says so, whether its card has gone by then or not.
    @Test func aFailedSaveIsSaidAfterTheCardToo() {
        for gone in [false, true] {
            let (model, link, backend) = setUp()
            let e = entry(Self.made())
            model.answerSecret(e, ask, in: "book:t", declined: false)
            if gone { e.moved(to: nil) }
            link.reply(backend.sent.last?.id, .error(re: nil, code: .hostError, message: "Trek on this Mac couldn't save it, so the agent carries on without it."))
            #expect(model.toast?.text == "Trek on W-Desk couldn't save it, so the agent carries on without it.")
            #expect(e.value.isEmpty && e.phase == .typing)
            #expect(gone || !e.moved(to: nil), "no second word about it")
        }
    }

    /// Typed under the card, sent as a message after it went, and refused: back in the box, and
    /// still not on disk.
    @Test func whatComesBackStaysOffTheDisk() {
        let drafts = DraftStore(url: nil)
        let (model, link, _) = setUp(drafts: drafts)
        let value = Self.made()
        model.composer("book:t").draft = value
        model.threads = [model.qualify(row("t", needs: nil), on: link)]
        let held = model.takeComposed("book:t")
        model.sendSettled("book:t", restoring: held)
        #expect(model.composer("book:t").draft == value)
        #expect(drafts.text("book:t") == nil)
        model.composer("book:t").draft = ""
        model.composer("book:t").draft = "Now the huts"
        #expect(drafts.text("book:t") == "Now the huts")
    }

    /// Typed into the message box first, then given in the card: it isn't left to be sent as chat.
    @Test func theCopyInTheMessageBoxGoesToo() {
        let (model, _, _) = setUp()
        let value = Self.made()
        model.composer("book:t").draft = " \(value)\n"
        model.composer("book:other").draft = "Something else"
        model.answerSecret(entry(value), ask, in: "book:t", declined: false)
        #expect(model.composer("book:t").draft.isEmpty)
        #expect(model.composer("book:other").draft == "Something else")
    }

    /// A key file keeps its line breaks, which a one-line field would take out.
    @Test func aKeyFileKeepsItsLines() throws {
        let file = (0..<4).map { _ in Self.made() }.joined(separator: "\n")
        let e = entry()
        e.paste(file + "\n")
        #expect(e.lines == 4)
        #expect(entry(file.replacingOccurrences(of: "\n", with: "\r\n")).lines == 4, "Windows' line ends")
        #expect(try #require(e.send()).reveal() == file)
    }

    // MARK: Where it never shows

    @Test func itsNeverPrinted() {
        let value = Self.made()
        let message = ClientMessage.answer(threadId: "t", requestId: "r", response: .secret(SecretValue(value)))
        var dumped = ""
        dump(message, to: &dumped)
        for text in ["\(message)", String(reflecting: message), String(describing: SecretValue(value)), dumped] {
            #expect(!text.contains(value))
        }
        #expect(message.carriesSecret)
        #expect(!ClientMessage.answer(threadId: "t", requestId: "r", response: .secret(nil)).carriesSecret)
    }

    /// Typed into the message box by mistake, it goes nowhere and isn't written down; the rest of
    /// what the app could send there is held back too.
    @Test func theMessageBoxIsNotAWayToSendIt() {
        let drafts = DraftStore(url: nil)
        let (model, link, backend) = setUp(drafts: drafts)
        let value = Self.made()
        model.composer("book:t").draft = value
        #expect(drafts.text("book:t") == nil)
        var refused: [ErrorCode] = []
        model.send(value, to: "book:t", mode: nil, failed: { refused.append($0) })
        model.send(value, to: "book:t", mode: .queue, failed: { refused.append($0) })
        #expect(refused == [.notSent, .notSent])
        #expect(model.toast?.text == SecretWords.inCard)
        #expect(backend.sent.isEmpty)
        #expect(model.composer("book:t").draft == value, "it stays where it was typed")
        #expect(model.heldForSecret(.queueAction(threadId: "book:t", index: 0, reset: false, text: "a", edit: value)) != nil)
        #expect(model.heldForSecret(.answer(threadId: "book:t", requestId: "p", response: .plan(approve: false, feedback: value))) != nil)
        // Stopping the turn, and taking a follow-up away, still work.
        #expect(model.heldForSecret(.interrupt(threadId: "book:t")) == nil)
        #expect(model.heldForSecret(.queueAction(threadId: "book:t", index: 0, reset: false, text: "a", edit: nil)) == nil)
        // Given: messages go, and drafts are kept, as ever.
        model.threads = [model.qualify(row("t", needs: nil), on: link)]
        // What was typed under the card stays off the disk, edited or not, till the box is emptied.
        model.composer("book:t").draft = value + " "
        #expect(drafts.text("book:t") == nil)
        model.composer("book:t").draft = ""
        model.composer("book:t").draft = "Now the huts"
        #expect(drafts.text("book:t") == "Now the huts")
        model.send("Carry on", to: "book:t", mode: nil)
        #expect(backend.sent.count == 1)
    }

    /// Under a sub-agent's card too, which is pinned over this thread's message box.
    @Test func theParentsBoxKnowsOfTheSubAgents() {
        let (model, link, _) = setUp(waiting: false)
        var kid = model.qualify(row("kid", secret: ask), on: link)
        kid.parentId = "book:t"
        model.threads.append(kid)
        #expect(model.secretUp(over: "book:t") == nil)
        model.threads[0].needsThread = "book:kid"
        #expect(model.secretUp(over: "book:t") == ask)
        #expect(model.takesSecret(ask, in: "book:kid"))
        // The Mac would take these, as the thread itself waits for nothing: they're held here.
        let value = Self.made()
        #expect(model.heldForSecret(.queueAction(threadId: "book:t", index: 0, reset: false, text: "a", edit: value)) == SecretWords.inCard)
        #expect(model.heldForSecret(.send(threadId: "book:t", text: value, mode: nil, images: [])) == SecretWords.inCard)
        #expect(model.heldForSecret(.queueAction(threadId: "book:t", index: 0, reset: false, text: "a", edit: nil)) == nil)
        #expect(model.heldForSecret(.interrupt(threadId: "book:t")) == nil)
    }

    // MARK: What's said

    /// "This Mac" is somewhere else: no row, card or line here says it.
    @Test func noRowSaysThisMac() throws {
        let (model, link, _) = setUp(waiting: false)
        for (machine, name) in [("this Mac", "HUT_KEY"), ("this PC", "GITHUB_TOKEN"), ("this computer", "_A1")] {
            let t = model.qualify(row("t", needs: "Needs \(name). Enter it on \(machine)."), on: link)
            #expect(t.needs?.text == "Needs \(name)")
            #expect(t.secret == SecretAsk(requestId: "", name: name), "an older Trek's is known by its words")
            #expect(Voice.about(t) == "“Hut forecasts” needs \(name). Open Trek to enter it.")
            let state = try #require(TurnActivityPick.state(threads: [t], now: Date(timeIntervalSince1970: 1)) { ("book", $0) })
            #expect(state.line == "Needs \(name)")
            #expect(ThreadEntity(t).status == "Needs \(name)")
        }
        // The request the Mac sends is the one kept.
        #expect(model.qualify(row("t", secret: ask), on: link).secret == ask)
        // Other questions are left as they are.
        let other = "Needs a decision. Enter it on this Mac or the server?"
        let t = model.qualify(row("t", needs: other), on: link)
        #expect(t.needs?.text == other && t.secret == nil)
    }

    @Test func anOlderTrekCantTakeItAndSaysSo() {
        let (model, _, _) = setUp(serves: false)
        let asked = model.threads[0].secret
        #expect(asked == SecretAsk(requestId: "", name: "HUT_KEY"))
        #expect(!model.takesSecret(asked!, in: "book:t"))
        var said: String?
        model.request(.send(threadId: "book:t", text: "x", mode: nil, images: [])) { reply in
            if case .error(_, _, let text) = reply { said = text }
        }
        #expect(said == "Claude Code is waiting for HUT_KEY, so no message can go yet. Stop the turn to say something else.")
    }

    /// What a computer says of itself is read somewhere else: by its name. A message that met a
    /// card this device hadn't heard of yet is told about the card.
    @Test func refusalsNameTheMachine() {
        let (_, link, backend) = setUp()
        var said: [String] = []
        for text in ["Codex isn't set up on this Mac",
                     "This thread is waiting for a secret, which goes in its card on this Mac. Decline the card there to say something else."] {
            link.request(.ping) { if case .error(_, _, let t) = $0 { said.append(t) } }
            link.reply(backend.sent.last?.id, .error(re: nil, code: .conflict, message: text))
        }
        #expect(said == ["Codex isn't set up on W-Desk", SecretWords.inCard])
    }

    /// It's typed, never spoken: Siri neither reads it as a question nor takes an answer to it.
    @Test func siriNeverTakesOne() async {
        let (model, _, _) = setUp()
        #expect(Voice.questions(model.threads).isEmpty)
        #expect(Voice.waiting(model.threads).count == 1, "and it still needs you")
        await #expect(throws: VoiceError.self) { _ = try await Voice(model: model).question(in: model.threads[0]) }
    }

    private func notices(_ texts: String..., waiting: SecretAsk? = nil) -> [String] {
        let blocks = Block.build(texts.enumerated().map { TItem(id: "r\($0.offset)", seq: Int64($0.offset), body: .notice($0.element)) }).blocks
        return SecretWords.shown(blocks, waiting: waiting).compactMap { if case .notice(let t) = $0.kind { t } else { nil } }
    }

    @Test func theTranscriptSaysItInOneLine() {
        let waiting = "Needs HUT_KEY. Enter it on this Mac.", over = "Asked for HUT_KEY on this Mac."
        let saved = "HUT_KEY saved for this session. The agent has its file's path, not the value."
        #expect(notices("Switched model", waiting, waiting: ask) == ["Switched model"], "the card has its place")
        #expect(notices(over, saved) == ["HUT_KEY given"])
        #expect(notices(over) == ["HUT_KEY not given"])
        #expect(notices(over, over, saved) == ["HUT_KEY not given", "HUT_KEY given"], "asked twice, given the second time")
        #expect(notices(over, saved, over) == ["HUT_KEY given", "HUT_KEY not given"])
        #expect(notices("Asked for a review on this PC.") == ["Asked for a review on this PC."])
        #expect(notices(waiting, saved) == ["HUT_KEY given"], "its end was missed")
    }

    /// Asked and answered while this device was away: the Mac's catching-up reply has the notices
    /// first, then the requests, and each is still one line.
    @Test func oneAnsweredWhileAwayIsOneLine() {
        func item(_ id: String, _ seq: Int64, _ text: String) -> TItem { TItem(id: id, seq: seq, body: .notice(text)) }
        let over = "Asked for HUT_KEY on this Mac."
        let saved = "HUT_KEY saved for this session. The agent has its file's path, not the value."
        func said(_ batches: [TItem]...) -> [String] {
            let s = ThreadStore(id: "h:t1", host: "h", summary: nil)
            s.applyReply(reset: true, seq: 1, items: [TItem(id: "i0", seq: 1, body: .user(text: "Go", images: 0, aside: false))], more: false)
            for batch in batches { s.applyReply(reset: false, seq: batch.map(\.seq).max() ?? 0, items: batch, more: false) }
            return SecretWords.shown(s.blocks, waiting: nil).compactMap { if case .notice(let t) = $0.kind { t } else { nil } }
        }
        #expect(said([item("i1", 5, saved), item("rA", 6, over)]) == ["HUT_KEY given"])
        // Declined, then asked for again and given: one of each.
        #expect(said([item("i1", 9, saved), item("rA", 6, over), item("rB", 10, over)]).sorted() == ["HUT_KEY given", "HUT_KEY not given"])
        // Given before, and asked for again and declined while away: the old notice isn't its.
        #expect(said([item("i1", 5, saved)], [item("rB", 10, over)]) == ["HUT_KEY given", "HUT_KEY not given"])
        #expect(said([item("i1", 5, saved), item("rA", 6, over), item("rB", 10, over)]) == ["HUT_KEY given", "HUT_KEY not given"])
    }

    @Test func aSubAgentsIsAnsweredOverItsParent() {
        func of(own: [TItem] = [], kids: [TItem] = [], secret: SecretAsk?, ownSecret: Bool = false) -> SubAgentAsk {
            SubAgentAsk.of(kid: "book:kid", own: own, kidPending: kids, answered: [], kidLoaded: false, waited: false, settling: false,
                           secret: secret, ownSecret: ownSecret)
        }
        #expect(of(secret: ask) == .secret(ask))
        #expect(of(secret: ask).pins)
        #expect(of(secret: nil) == .waiting)
        #expect(of(secret: ask, ownSecret: true) == .none, "the thread's own comes first")
    }

    /// The row as the Mac writes it, with a field this app doesn't know and without `why`.
    @Test func theRowIsRead() throws {
        let json = #"{"request_id":"trek-secret-ask-3","name":"HUT_KEY","new":1}"#
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        #expect(try decoder.decode(SecretAsk.self, from: Data(json.utf8)) == SecretAsk(requestId: "trek-secret-ask-3", name: "HUT_KEY"))
    }

    /// The demo asks for one under a name nobody has, and its Mac takes it and keeps nothing.
    @Test func theDemoTakesOneAndKeepsNothing() async throws {
        let value = Self.made()
        let mac = MockHost()
        var heard: [ServerMessage] = []
        mac.onMessage = { heard.append($0) }
        mac.start()
        func row() -> ThreadSummary? {
            heard.reversed().lazy.compactMap { m -> ThreadSummary? in
                switch m {
                case .thread(let t) where t.id == DemoSecret.thread: t
                case .snapshot(let s): s.threads.first { $0.id == DemoSecret.thread }
                default: nil
                }
            }.first
        }
        // Long enough for the whole suite at once: the demo speaks on the main thread, as they all do.
        let end = Date().addingTimeInterval(60)
        while row()?.secret == nil, Date() < end { try await Task.sleep(for: .milliseconds(20)) }
        let asked = try #require(row()?.secret)
        #expect(asked.name == DemoSecret.name)
        mac.send(.subscribe(threadId: DemoSecret.thread, afterSeq: nil), id: "1")
        mac.send(.answer(threadId: DemoSecret.thread, requestId: asked.requestId, response: .secret(SecretValue(value))), id: "2")
        while row()?.secret != nil, Date() < end { try await Task.sleep(for: .milliseconds(20)) }
        #expect(row()?.secret == nil && row()?.needs == nil)
        #expect(!String(describing: heard).contains(value))
        mac.stop()
    }
}
