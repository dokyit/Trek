import Foundation
import os
import Testing
import UIKit
@testable import Trek

/// A provider that answers from a script, and keeps what it was asked.
private final class ScriptedProvider: PhoneProvider, @unchecked Sendable {
    var events: [PhoneEvent]
    var failure: Error?
    /// One script per call, the last repeated: a turn of several rounds (tool calls).
    var rounds: [[PhoneEvent]] = []
    private(set) var asked: [[PhoneMessage]] = []
    private(set) var toolsAsked: [[PhoneToolSpec]] = []
    private(set) var told: [String] = []
    private(set) var readied: [String] = []

    func getReady(system: String) { readied.append(system) }

    init(_ events: [PhoneEvent], failure: Error? = nil) {
        self.events = events
        self.failure = failure
    }

    func answer(model: String, effort: String?, system: String, messages: [PhoneMessage], tools: [PhoneToolSpec]) -> AsyncThrowingStream<PhoneEvent, Error> {
        toolsAsked.append(tools)
        told.append(system)
        return answer(model: model, effort: effort, system: system, messages: messages)
    }

    func answer(model: String, effort: String?, system: String, messages: [PhoneMessage]) -> AsyncThrowingStream<PhoneEvent, Error> {
        asked.append(messages)
        let events = rounds.isEmpty ? events : rounds[min(asked.count - 1, rounds.count - 1)]
        let failure = failure
        return AsyncThrowingStream { c in
            for e in events { c.yield(e) }
            c.finish(throwing: failure)
        }
    }
}

private let agent = PhoneAgents.anthropicAgent()

/// Each answer waits until it's let go, so messages can arrive while it runs.
private final class GateProvider: PhoneProvider, @unchecked Sendable {
    var calls = 0
    var open: [AsyncThrowingStream<PhoneEvent, Error>.Continuation] = []
    func answer(model: String, effort: String?, system: String, messages: [PhoneMessage]) -> AsyncThrowingStream<PhoneEvent, Error> {
        calls += 1
        let n = calls
        return AsyncThrowingStream { c in
            c.yield(.text("Answer \(n)"))
            self.open.append(c)
        }
    }
    func release() {
        guard !open.isEmpty else { return }
        let c = open.removeFirst()
        c.yield(.done(raw: nil, input: 0, output: 0, refused: false))
        c.finish()
    }
}

@MainActor
private final class Harness {
    let root: URL
    let host: PhoneHost
    let provider: ScriptedProvider
    var heard: [ServerMessage] = []

    init(root: URL? = nil, provider: ScriptedProvider = ScriptedProvider([.reasoning("Let me see."), .text("Hello"), .text(" there."),
                                                                         .done(raw: #"[{"type":"text","text":"Hello there."}]"#, input: 10, output: 3, refused: false)])) {
        self.root = root ?? FileManager.default.temporaryDirectory.appendingPathComponent("phone-\(UUID().uuidString)/PhoneThreads")
        self.provider = provider
        host = PhoneHost(store: PhoneStore(root: self.root))
        host.provider = { [provider] _ in provider }
        host.agents = { [agent] }
        host.streamInterval = 0
        host.onMessage = { [weak self] in self?.heard.append($0) }
        host.start()
    }

    /// Waits for what `ok` looks for among the messages heard.
    func until(_ what: String, _ ok: () -> Bool) async throws {
        for _ in 0..<200 {
            if ok() { return }
            try await Task.sleep(for: .milliseconds(10))
        }
        Issue.record("never heard: \(what)")
    }

    var rows: [ThreadSummary] { heard.compactMap { if case .thread(let t) = $0 { t } else { nil } } }
    var snapshotRows: [ThreadSummary] { heard.compactMap { if case .snapshot(let s) = $0 { s.threads } else { nil } }.last ?? [] }

    /// The list it sends when it starts.
    func snapshot() async throws -> [ThreadSummary] {
        try await until("snapshot") { heard.contains { if case .snapshot = $0 { true } else { false } } }
        return snapshotRows
    }

    func transcript(_ tid: String) async throws -> [TItem] {
        heard.removeAll()
        host.send(.subscribe(threadId: tid, afterSeq: nil), id: "sub")
        var items: [TItem] = []
        try await until("transcript") {
            for m in heard { if case .transcript(_, let t, _, _, let list, _) = m, t == tid { items = list; return true } }
            return false
        }
        return items
    }

    func start(_ text: String) async throws -> String {
        host.send(.newThread(projectId: "", agent: agent.key, model: "claude-sonnet-5-5", text: text, worktree: false,
                             effort: nil, access: nil, plan: false, images: []), id: "new")
        var tid = ""
        try await until("ack") {
            for m in heard { if case .ack("new", let t?, _, _) = m { tid = t; return true } }
            return false
        }
        try await until("turn over") { rows.last { $0.id == tid }?.runState == .idle }
        return tid
    }
}

@MainActor
struct PhoneHostTests {
    /// Typing gets the model ready with the instructions the message will come with, once however
    /// much is typed, and asks it nothing.
    @Test func typingGetsTheModelReadyWithTheMessagesOwnInstructions() async throws {
        let h = Harness()
        let tid = try await h.start("explain closures")
        let asked = h.provider.asked.count
        h.host.mayShare = { _ in false }
        h.host.send(.typing(threadId: tid), id: nil)
        #expect(h.provider.readied.isEmpty, "not where the user hasn't agreed to send")
        h.host.mayShare = { _ in true }
        h.host.send(.typing(threadId: tid), id: nil)
        h.host.send(.typing(threadId: tid), id: nil)
        #expect(h.provider.readied.count == 1)
        #expect(h.provider.asked.count == asked)
        #expect(h.provider.readied.first == h.provider.told.last)
        #expect(h.provider.readied.allSatisfy { !$0.contains("closures") })
    }

    /// A server the user added may start a machine they pay for when it's reached.
    @Test func aServerTheUserAddedHearsNothingWhileTheyType() {
        let h = Harness()
        h.host.mayShare = { _ in true }
        let s = CustomServer(name: "Lab", baseURL: "https://models.example.com/v1", typed: ["m"])
        CustomServers.save(s)
        defer { _ = CustomServers.remove(s) }
        h.host.getReady(s.agentKey)
        #expect(h.provider.readied.isEmpty)
        h.host.getReady(agent.key)
        #expect(h.provider.readied.count == 1)
    }

    /// What opens a provider's connection early: no key, no words, nothing asked for.
    @Test func theEarlyConnectionCarriesNoKeyAndNoWords() async throws {
        let host = "early-\(UUID().uuidString.lowercased()).example.com"
        let key = "made-up-\(UUID().uuidString)", system = "the instructions"
        let got = OSAllocatedUnfairLock<[URLRequest]>(initialState: [])
        StubWeb.on(host) { req, web in
            got.withLock { $0.append(req) }
            web.respond(body: "")
        }
        let web = StubWeb.session(), url = URL(string: "https://\(host)/v1")!
        var openAI = PhoneCatalog.provider("deepseek")!
        openAI.baseURL = url.absoluteString
        let all: [PhoneProvider] = [
            AnthropicProvider(key: key, endpoint: url, session: web),
            OpenAIChatProvider(provider: openAI, key: key, session: web),
            ResponsesProvider(account: "made-up", endpoint: url, token: { _ in key }, session: web),
        ]
        for (i, provider) in all.enumerated() {
            provider.getReady(system: system)
            for _ in 0..<200 where got.withLock({ $0.count }) <= i { try await Task.sleep(for: .milliseconds(20)) }
        }
        let requests = got.withLock { $0 }
        #expect(requests.count == all.count)
        for r in requests {
            #expect(r.httpMethod == "HEAD" && r.httpBody == nil && r.httpBodyStream == nil)
            let said = "\(r.url!) \(r.allHTTPHeaderFields ?? [:])"
            #expect(!said.contains(key) && !said.contains(system) && !said.lowercased().contains("authorization"), "\(said)")
        }
        // Without TLS there's nothing to get ready.
        web.connect(to: URL(string: "http://\(host)/v1")!)
        try await Task.sleep(for: .milliseconds(200))
        #expect(got.withLock { $0.count } == all.count)
    }

    @Test func onlyAMessageCountsAsTypingAndOnlyNowAndThen() {
        #expect(!TypingPace.counts("h") && !TypingPace.counts("  ") && !TypingPace.counts("/model"))
        #expect(TypingPace.counts("hi"))
        var pace = TypingPace()
        let now = Date()
        #expect(pace.due("a", now: now) && !pace.due("a", now: now.addingTimeInterval(19)))
        #expect(pace.due("b", now: now) && pace.due("a", now: now.addingTimeInterval(21)))
    }

    @Test func aThreadStartedOnThePhoneStreamsItsAnswerAndEndsTheTurn() async throws {
        let h = Harness()
        let tid = try await h.start("explain closures in swift please")
        let row = try #require(h.rows.last { $0.id == tid })
        #expect(row.title == "Explain closures in swift please")
        #expect(row.agent.key == "direct:anthropic" && row.model == "claude-sonnet-5-5" && row.modelLabel == "Sonnet 5.5")
        #expect(h.rows.contains { $0.id == tid && $0.runState == .working }, "it says it's at work while it answers")
        let items = try await h.transcript(tid)
        let kinds = items.map(\.body)
        #expect(kinds.count == 4)
        guard case .user(let asked, _, _) = kinds[0], case .reasoning(let thought) = kinds[1],
              case .assistant(let answer, let streaming) = kinds[2], case .turnEnd = kinds[3] else {
            Issue.record("unexpected items: \(kinds)"); return
        }
        #expect(asked == "explain closures in swift please" && thought == "Let me see.")
        #expect(answer == "Hello there." && !streaming)
        #expect(items.map(\.seq) == items.map(\.seq).sorted(), "seqs only rise")
    }

    @Test func threadsOutliveTheAppAndTheNextTurnSendsTheAnswerBackAsItCame() async throws {
        let first = Harness()
        let tid = try await first.start("hi")
        first.host.stop()

        let again = Harness(root: first.root)
        #expect(try await again.snapshot().map(\.id) == [tid])
        again.host.send(.send(threadId: tid, text: "and again", mode: nil, images: []), id: "s")
        try await again.until("second turn") { again.rows.last { $0.id == tid }?.runState == .idle }
        let asked = try #require(again.provider.asked.last)
        #expect(asked.map(\.role) == [.user, .assistant, .user])
        #expect(asked[1].raw == #"[{"type":"text","text":"Hello there."}]"#, "Anthropic's blocks go back unchanged")
        #expect(asked[2].text == "and again")
    }

    @Test func deletingAsksFirstThenTakesItOffThePhone() async throws {
        let h = Harness()
        let tid = try await h.start("hi")
        h.heard.removeAll()
        h.host.send(.threadAction(threadId: tid, action: .delete(confirmed: false)), id: "d1")
        try await h.until("the question") { h.heard.contains { if case .error("d1", .conflict, _) = $0 { true } else { false } } }
        h.host.send(.threadAction(threadId: tid, action: .delete(confirmed: true)), id: "d2")
        try await h.until("removed") { h.heard.contains { if case .threadRemoved(tid) = $0 { true } else { false } } }
        #expect(!FileManager.default.fileExists(atPath: h.root.appendingPathComponent(tid).path))
        #expect(try await Harness(root: h.root).snapshot().isEmpty)
    }

    @Test func aTurnTheAppWasEndedInSaysSoWhenItOpensAgain() async throws {
        let store = PhoneStore(root: FileManager.default.temporaryDirectory.appendingPathComponent("phone-\(UUID().uuidString)/PhoneThreads"))
        var t = PhoneThread(summary: ThreadSummary(id: "p-1", title: "Cut off", project: nil, agent: agent.ref, model: nil, modelLabel: nil,
                                                   runState: .working, needs: nil, section: .working, unseen: false, pinned: false,
                                                   branch: nil, worktree: false, activity: "Writing", workingSince: 1, updatedAt: 1,
                                                   additions: 0, deletions: 0))
        t.items = [TItem(id: "i1", seq: 1, body: .user(text: "hi", images: 0)), TItem(id: "i2", seq: 2, body: .assistant(text: "Hel", streaming: true))]
        t.seq = 2
        t.counter = 2
        store.save(t)
        let h = Harness(root: store.root)
        #expect(try await h.snapshot().first?.runState == .idle)
        let items = try await h.transcript("p-1")
        #expect(items.contains { if case .assistant("Hel", false) = $0.body { true } else { false } })
        #expect(items.contains { if case .error("Stopped when Trek closed.") = $0.body { true } else { false } })
    }

    @Test func aProviderFailureIsSaidInTheThread() async throws {
        let h = Harness(provider: ScriptedProvider([], failure: PhoneProviderError(message: "Anthropic refused the API key.")))
        h.host.send(.newThread(projectId: "", agent: agent.key, model: nil, text: "hi", worktree: false,
                               effort: nil, access: nil, plan: false, images: []), id: "new")
        try await h.until("failed") { h.rows.contains { $0.runState == .failed } }
        let tid = try #require(h.rows.last?.id)
        let items = try await h.transcript(tid)
        #expect(items.contains { if case .error("Anthropic refused the API key.") = $0.body { true } else { false } })
    }

    @Test func notesAreKeptOnThePhone() async throws {
        let h = Harness()
        h.host.send(.createNote(body: "# Groceries\n- milk"), id: "n")
        var id = ""
        try await h.until("note") { h.heard.contains { if case .note("n", let n) = $0 { id = n.id; return n.title == "Groceries" } else { return false } } }
        let again = Harness(root: h.root)
        again.host.send(.notes, id: "l")
        try await again.until("list") { again.heard.contains { if case .notes("l", let list) = $0 { list.map(\.id) == [id] } else { false } } }
    }

    @Test func undoGivesTheMessageBackAndRetryAsksAgainWithAnotherModel() async throws {
        let h = Harness()
        let tid = try await h.start("hi")
        var items = try await h.transcript(tid)
        let end = try #require(items.last?.id)
        h.host.send(.turnAction(threadId: tid, itemId: end, action: .retry, model: "claude-haiku-5-5"), id: "r")
        try await h.until("retried") { h.rows.last { $0.id == tid }?.model == "claude-haiku-5-5" && h.rows.last { $0.id == tid }?.runState == .idle && h.provider.asked.count == 2 }
        #expect(h.heard.contains { if case .transcriptReset(tid) = $0 { true } else { false } })
        #expect(h.provider.asked[1].map(\.text) == ["hi"], "the answer that was there isn't sent again")
        items = try await h.transcript(tid)
        #expect(items.filter { if case .user = $0.body { true } else { false } }.count == 1)

        h.host.send(.turnAction(threadId: tid, itemId: try #require(items.last?.id), action: .undo), id: "u")
        try await h.until("undone") { h.heard.contains { if case .ack("u", nil, _, "hi") = $0 { true } else { false } } }
        #expect(try await h.transcript(tid).isEmpty)
    }

    @Test func aForkCarriesTheConversationSoFar() async throws {
        let h = Harness()
        let tid = try await h.start("hi")
        let items = try await h.transcript(tid)
        h.host.send(.turnAction(threadId: tid, itemId: try #require(items.last?.id), action: .fork), id: "f")
        var fork = ""
        try await h.until("forked") { h.heard.contains { if case .ack("f", let t?, _, _) = $0 { fork = t; return true } else { return false } } }
        #expect(fork != tid)
        #expect(try await h.transcript(fork).map(\.id) == items.map(\.id))
    }

    @Test func aMessageSentMidAnswerStopsItAndIsAnswered() async throws {
        /// An answer that never ends by itself.
        final class Endless: PhoneProvider, @unchecked Sendable {
            var calls = 0
            func answer(model: String, effort: String?, system: String, messages: [PhoneMessage]) -> AsyncThrowingStream<PhoneEvent, Error> {
                calls += 1
                let first = calls == 1
                return AsyncThrowingStream { c in
                    c.yield(.text(first ? "Partial" : "Done"))
                    if !first { c.yield(.done(raw: nil, input: 0, output: 0, refused: false)); c.finish() }
                    let task = Task { try? await Task.sleep(for: .seconds(30)); c.finish() }
                    c.onTermination = { _ in task.cancel() }
                }
            }
        }
        let endless = Endless()
        let h = Harness()
        h.host.provider = { _ in endless }
        h.host.send(.newThread(projectId: "", agent: agent.key, model: nil, text: "first", worktree: false,
                               effort: nil, access: nil, plan: false, images: []), id: "new")
        try await h.until("working") { h.rows.contains { $0.activity == "Writing" } }
        let tid = try #require(h.rows.last?.id)
        h.host.send(.send(threadId: tid, text: "second", mode: .steer, images: []), id: "s")
        try await h.until("answered") { endless.calls == 2 && h.rows.last { $0.id == tid }?.runState == .idle }
        let texts = try await h.transcript(tid).compactMap { item -> String? in
            switch item.body {
            case .user(let t, _, _), .assistant(let t, _): t
            default: nil
            }
        }
        #expect(texts == ["first", "Partial", "second", "Done"])
    }

    @Test func queuedMessagesWaitForTheAnswerAndNeverRunTwoTurnsAtOnce() async throws {
        /// Each answer waits until it's let go, so messages can arrive while it runs.
        final class Gate: PhoneProvider, @unchecked Sendable {
            var calls = 0
            var open: [AsyncThrowingStream<PhoneEvent, Error>.Continuation] = []
            func answer(model: String, effort: String?, system: String, messages: [PhoneMessage]) -> AsyncThrowingStream<PhoneEvent, Error> {
                calls += 1
                let n = calls
                return AsyncThrowingStream { c in
                    c.yield(.text("Answer \(n)"))
                    self.open.append(c)
                }
            }
            func release() {
                let c = open.removeFirst()
                c.yield(.done(raw: nil, input: 0, output: 0, refused: false))
                c.finish()
            }
        }
        let gate = Gate()
        let h = Harness()
        h.host.provider = { _ in gate }
        h.host.send(.newThread(projectId: "", agent: agent.key, model: nil, text: "one", worktree: false,
                               effort: nil, access: nil, plan: false, images: []), id: "new")
        try await h.until("writing") { h.rows.contains { $0.activity == "Writing" } }
        let tid = try #require(h.rows.last?.id)
        h.host.send(.send(threadId: tid, text: "two", mode: .queue, images: []), id: "q1")
        h.host.send(.send(threadId: tid, text: "three", mode: .queue, images: []), id: "q2")
        try await Task.sleep(for: .milliseconds(100))
        #expect(gate.calls == 1, "nothing starts while the first answer runs")
        gate.release()
        try await h.until("second") { gate.calls == 2 }
        try await Task.sleep(for: .milliseconds(100))
        #expect(gate.calls == 2 && gate.open.count == 1, "one turn at a time")
        gate.release()
        try await h.until("third") { gate.calls == 3 }
        gate.release()
        try await h.until("idle") { h.rows.last { $0.id == tid }?.runState == .idle && gate.open.isEmpty }
        let texts = try await h.transcript(tid).compactMap { item -> String? in
            switch item.body {
            case .user(let t, _, _), .assistant(let t, _): t
            default: nil
            }
        }
        #expect(texts == ["one", "Answer 1", "two", "Answer 2", "three", "Answer 3"], "the first answer wasn't cut off")
    }

    /// The card over the composer: what waits is in the thread's row, and can be changed, taken
    /// back or sent at once, as on a computer.
    @Test func whatWaitsIsInTheRowAndCanBeChangedTakenBackOrSentNow() async throws {
        let gate = GateProvider()
        let h = Harness()
        h.host.provider = { _ in gate }
        h.host.send(.newThread(projectId: "", agent: agent.key, model: nil, text: "one", worktree: false,
                               effort: nil, access: nil, plan: false, images: []), id: "new")
        try await h.until("writing") { h.rows.contains { $0.activity == "Writing" } }
        let tid = try #require(h.rows.last?.id)
        func waiting() -> [String]? { h.rows.last { $0.id == tid }?.queued?.map(\.text) }
        func refused(_ id: String) -> Bool { h.heard.contains { if case .error(id, .conflict, _) = $0 { true } else { false } } }
        let png = ImageUpload(mime: "image/png", data: Data([1, 2, 3]).base64EncodedString())
        for text in ["two", "three", "four"] {
            h.host.send(.send(threadId: tid, text: text, mode: .queue, images: text == "three" ? [png] : []), id: text)
        }
        try await h.until("all wait") { waiting() == ["two", "three", "four"] }
        #expect(h.rows.last?.queued?.map(\.images) == [nil, 1, nil])
        h.host.wake()
        try await h.until("the list has them too") { h.snapshotRows.first?.queued?.count == 3 }

        h.host.send(.queueAction(threadId: tid, index: 1, reset: false, text: "three", edit: "3"), id: "edit")
        try await h.until("changed") { waiting() == ["two", "3", "four"] }
        h.host.send(.queueAction(threadId: tid, index: 0, reset: false, text: "two", edit: nil), id: "take")
        try await h.until("taken back") { waiting() == ["3", "four"] }
        #expect(h.heard.contains { if case .ack("take", _, _, let text) = $0 { text == "two" } else { false } }, "its words go to the composer")
        // The list moved on since the card was drawn: another message isn't taken in its place.
        h.host.send(.queueAction(threadId: tid, index: 0, reset: false, text: "two", edit: nil), id: "late")
        h.host.send(.queueSend(threadId: tid, index: 5, text: "four"), id: "none")
        try await h.until("refused") { refused("late") && refused("none") }

        h.host.send(.queueSend(threadId: tid, index: 1, text: "four"), id: "now")
        try await h.until("four is asked") { gate.calls == 2 && waiting() == ["3"] }
        gate.open.removeFirst()
        gate.release()
        try await h.until("the last is asked") { gate.calls == 3 && waiting() == nil }
        gate.release()
        try await h.until("idle") { h.rows.last { $0.id == tid }?.runState == .idle }
        let asked = try await h.transcript(tid).compactMap { if case .user(let t, _, _) = $0.body { t } else { nil } }
        #expect(asked == ["one", "four", "3"])
    }

    // MARK: What waited is never lost

    /// A phone whose own thread "one" is being answered while "two", "three" (with a photo) and a
    /// photo alone wait: the model over it, the thread, its folder and what it was asked.
    private func waitingThread() async throws -> (model: AppModel, tid: String, root: URL, gate: GateProvider) {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("waits-\(UUID().uuidString)/PhoneThreads")
        let gate = GateProvider()
        let model = phone(at: root, drafts: DraftStore(url: nil), gate)
        let host = try #require(model.links.first?.backend)
        host.send(.newThread(projectId: "", agent: agent.key, model: nil, text: "one", worktree: false,
                             effort: nil, access: nil, plan: false, images: []), id: "new")
        try await until("writing") { model.threads.first?.activity == "Writing" }
        let tid = try #require(model.threads.first?.id)
        let bare = String(tid.dropFirst("phone:".count))
        let photo = try #require(PickedPhoto(image: UIGraphicsImageRenderer(size: CGSize(width: 8, height: 8)).image { $0.fill(CGRect(x: 0, y: 0, width: 8, height: 8)) }).upload)
        host.send(.send(threadId: bare, text: "two", mode: .queue, images: []), id: "2")
        host.send(.send(threadId: bare, text: "three", mode: .queue, images: [photo]), id: "3")
        host.send(.send(threadId: bare, text: PickedPhoto.caption(1), mode: .queue, images: [photo]), id: "4")
        try await until("all wait") { model.threads.first?.queued?.count == 3 }
        return (model, tid, root, gate)
    }

    private func phone(at root: URL, drafts: DraftStore, _ gate: GateProvider) -> AppModel {
        let model = AppModel(drafts: drafts)
        model.attachPhone {
            let host = PhoneHost(store: PhoneStore(root: root))
            host.provider = { _ in gate }
            host.agents = { [agent] }
            host.streamInterval = 0
            return host
        }
        return model
    }

    private func until(_ what: String, _ ok: () -> Bool) async throws {
        for _ in 0..<200 {
            if ok() { return }
            try await Task.sleep(for: .milliseconds(10))
        }
        Issue.record("never: \(what)")
    }

    @Test func stopPutsWhatWaitedInTheComposerAheadOfWhatsTyped() async throws {
        let (model, tid, _, gate) = try await waitingThread()
        let composer = model.composer(tid)
        composer.put("typed since")
        model.interrupt(tid)
        try await until("stopped") { model.threads.first?.runState == .idle }
        try await Task.sleep(for: .milliseconds(50))
        #expect(composer.draft == "two\n\nthree\n\ntyped since", "in order, and no words of Trek's for the photo alone")
        #expect(composer.photos.count == 2)
        #expect(model.drafts.text(tid) == composer.draft)
        #expect(model.threads.first?.queued == nil && gate.calls == 1, "none of it was sent")
    }

    @Test func whatWaitedWhenTrekEndedIsInTheComposerAtTheNextStart() async throws {
        let (_, tid, root, _) = try await waitingThread()
        // Ended there and then: nothing is told to stop.
        let kept = root.deletingLastPathComponent().appendingPathComponent("drafts.json")
        let gate = GateProvider()
        let next = phone(at: root, drafts: DraftStore(url: kept), gate)
        try await until("listed") { next.threads.first?.id == tid }
        try await Task.sleep(for: .milliseconds(50))
        #expect(gate.calls == 0 && next.threads.first?.queued == nil, "it never goes by itself")
        // Ended again before the thread was opened: still there.
        let third = phone(at: root, drafts: DraftStore(url: kept), gate)
        try await until("listed again") { third.threads.first?.id == tid }
        #expect(third.composer(tid).draft == "two\n\nthree")
        #expect(third.composer(tid).photos.count == 2)
        // The composer has it, on disk too: it isn't added a second time.
        let fourth = phone(at: root, drafts: DraftStore(url: kept), gate)
        try await until("listed once more") { fourth.threads.first?.id == tid }
        #expect(fourth.composer(tid).draft == "two\n\nthree" && gate.calls == 0)
    }

    @Test func aWaitingMessageTakenBackBringsItsPhotos() async throws {
        let (model, tid, _, _) = try await waitingThread()
        let composer = model.composer(tid)
        var words: [String] = []
        let three = try #require(model.threads.first?.queued?[1])
        model.queueAction(tid, index: 1, three) { words.append($0) }
        try await until("back") { words == ["three"] && composer.photos.count == 1 }
        let alone = try #require(model.threads.first?.queued?[1])
        model.queueAction(tid, index: 1, alone) { words.append($0) }
        try await until("the photo alone") { composer.photos.count == 2 && model.threads.first?.queued?.map(\.text) == ["two"] }
        #expect(words == ["three"], "no words of Trek's for the photo alone")
    }

    @Test func deletingTheThreadDeletesWhatWaited() async throws {
        let (model, tid, root, gate) = try await waitingThread()
        model.threadAction(tid, .delete(confirmed: true))
        try await until("gone") { model.threads.isEmpty }
        gate.release()
        try await Task.sleep(for: .milliseconds(50))
        #expect(try FileManager.default.contentsOfDirectory(atPath: root.path).isEmpty)
        #expect(model.drafts.text(tid) == nil && gate.calls == 1)
    }

    @Test func aThreadSavedBeforeWaitingMessagesWereKeptStillReads() throws {
        let row = ThreadSummary(id: "p-1", title: "Old", project: nil, agent: agent.ref, model: nil, modelLabel: nil, runState: .idle, needs: nil,
                                section: .inbox, unseen: false, pinned: false, branch: nil, worktree: false, activity: nil,
                                workingSince: nil, updatedAt: 1, additions: 0, deletions: 0, effort: nil)
        var json = try #require(try JSONSerialization.jsonObject(with: JSONEncoder().encode(PhoneThread(summary: row))) as? [String: Any])
        json["waiting"] = nil
        json["unsent"] = nil
        let read = try JSONDecoder().decode(PhoneThread.self, from: JSONSerialization.data(withJSONObject: json))
        #expect(read.summary.title == "Old" && read.waiting.isEmpty && read.unsent.isEmpty)
    }

    @Test func aNewThreadKeepsItsEffortAndOnlyTheAgentAskedFor() async throws {
        let h = Harness()
        h.host.send(.newThread(projectId: "", agent: agent.key, model: nil, text: "hi", worktree: false,
                               effort: "low", access: nil, plan: false, images: []), id: "new")
        try await h.until("row") { h.rows.contains { $0.effort == "low" } }
        h.host.send(.newThread(projectId: "", agent: PhoneAgents.onDevice, model: nil, text: "hi", worktree: false,
                               effort: nil, access: nil, plan: false, images: []), id: "gone")
        try await h.until("refused") { h.heard.contains { if case .error("gone", .badRequest, _) = $0 { true } else { false } } }
        #expect(h.provider.asked.count == 1, "another agent didn't get the words in its place")
    }

    @Test func theOnDeviceModelSaysItCantSeePictures() async throws {
        let h = Harness()
        h.host.agents = { [PhoneAgents.onDeviceAgent()] }
        let png = ImageUpload(mime: "image/png", data: Data([1, 2, 3]).base64EncodedString())
        h.host.send(.newThread(projectId: "", agent: PhoneAgents.onDevice, model: nil, text: "what's this", worktree: false,
                               effort: nil, access: nil, plan: false, images: [png]), id: "new")
        try await h.until("failed") { h.rows.contains { $0.runState == .failed } }
        let tid = try #require(h.rows.last?.id)
        let items = try await h.transcript(tid)
        #expect(items.contains { if case .error(let e) = $0.body { e.contains("can't see pictures") } else { false } })
        #expect(h.provider.asked.isEmpty)
    }

    /// Sends `text` and waits for the turn to end.
    private func say(_ text: String, to tid: String, _ h: Harness) async throws {
        let before = h.provider.asked.count
        h.heard.removeAll()
        h.host.send(.send(threadId: tid, text: text, mode: nil, images: []), id: text)
        try await h.until("answer to \(text)") { h.provider.asked.count > before && h.rows.last { $0.id == tid }?.runState == .idle }
    }

    @Test func aStoppedAnswerIsToldToTheModelAndLeftOutIfItHappensAgain() async throws {
        let stop: [PhoneEvent] = [.text("Well"), .declined("Stopped."), .done(raw: nil, input: 1, output: 1, refused: true)]
        let fine: [PhoneEvent] = [.text("Sure."), .done(raw: #"[{"type":"text","text":"Sure."}]"#, input: 1, output: 1, refused: false)]
        let provider = ScriptedProvider([])
        provider.rounds = [stop, stop, fine, stop, fine, stop, fine]
        let h = Harness(provider: provider)
        let tid = try await h.start("one")
        #expect(try await h.transcript(tid).contains { if case .notice("Stopped.") = $0.body { true } else { false } })

        // The next message carries the note, after what the stopped answer had said. Stopped again:
        // once more, without the first stopped turn.
        try await say("two", to: tid, h)
        #expect(provider.asked.count == 3)
        #expect(provider.asked[1].map(\.text) == ["one", "Well", AnthropicStream.declinedNote + "\n\ntwo"])
        #expect(provider.asked[2].map(\.text) == ["two"])

        // An answer came since, so this stop is that message's own.
        try await say("three", to: tid, h)
        #expect(provider.asked.count == 4)
        try await say("four", to: tid, h)
        #expect(provider.asked[4].map(\.text) == ["two", "Sure.", "three", "Well", AnthropicStream.declinedNote + "\n\nfour"])

        // Another model gets the question as it was asked.
        try await say("five", to: tid, h)
        h.host.send(.setPrefs(threadId: tid, agent: nil, model: "claude-sonnet-5-6", effort: nil, access: nil, plan: nil), id: "p")
        try await say("again", to: tid, h)
        #expect(provider.asked[6].map(\.text) == ["two", "Sure.", "three", "Well", AnthropicStream.declinedNote + "\n\nfour", "Sure.", "five\n\nagain"])
        #expect(try await Harness(root: h.root).snapshot().count == 1, "it reads back")
    }

    /// The work done before a stop isn't thrown away for a second one: only a message that got
    /// nowhere is left out.
    @Test func workDoneBeforeAStopStaysWhenTheNextIsStoppedToo() async throws {
        let stop: [PhoneEvent] = [.text("Well"), .declined("Stopped."), .done(raw: nil, input: 1, output: 1, refused: true)]
        let fine: [PhoneEvent] = [.text("Sure."), .done(raw: #"[{"type":"text","text":"Sure."}]"#, input: 1, output: 1, refused: false)]
        func call(_ id: String) -> [PhoneEvent] {
            [.toolCall(PhoneToolCall(id: id, name: "web_fetch", arguments: #"{"url":"https://swift.org"}"#)),
             .done(raw: #"[{"type":"tool_use","id":"\#(id)","name":"web_fetch","input":{"url":"https://swift.org"}}]"#, input: 1, output: 1, refused: false)]
        }
        let provider = ScriptedProvider([])
        provider.rounds = [call("c1"), stop, stop, stop, fine, stop, call("c2"), stop, stop, fine]
        let h = Harness(provider: provider)
        h.host.toolRunner = { c, _ in ("found by \(c.id)", false) }
        func outputs(_ n: Int) -> String { provider.asked[n].map { "\($0)" }.joined(separator: "\n") }
        func told(_ words: String, _ tid: String) async throws -> Bool {
            try await h.transcript(tid).contains { if case .notice(words) = $0.body { true } else { false } }
        }
        let again = "Stopped." + AnthropicStream.declinedAgain

        let tid = try await h.start("one")
        #expect(try await !told(again, tid))
        try await say("two", to: tid, h)
        #expect(provider.asked.count == 3, "not asked again")
        #expect(try await told(again, tid), "it says the work is still there")
        // The one after leaves out "two", which got nowhere, and still has the work.
        try await say("three", to: tid, h)
        #expect(provider.asked.count == 5)
        #expect(outputs(3).contains("two") && !outputs(4).contains("two"))
        #expect(outputs(4).contains("found by c1") && outputs(4).contains("one"))

        // A round answered since the last stop: that one isn't why this one was stopped.
        try await say("four", to: tid, h)
        try await say("five", to: tid, h)
        #expect(provider.asked.count == 8)
        try await say("six", to: tid, h)
        #expect(provider.asked.count == 9)
        #expect(outputs(8).contains("four") && outputs(8).contains("found by c2"))

        // Another model has the work, and isn't told of either stop.
        h.host.send(.setPrefs(threadId: tid, agent: nil, model: "claude-sonnet-5-6", effort: nil, access: nil, plan: nil), id: "p")
        try await say("seven", to: tid, h)
        #expect(outputs(9).contains("found by c2") && outputs(9).contains("six"))
        #expect(provider.asked[9].last.map { !$0.text.contains(AnthropicStream.declinedNote) } == true)
    }

    /// Claude refuses its own thinking once anything before it changed, so the date can't.
    @Test func aLaterDayIsSaidInItsMessageNotInTheInstructions() throws {
        let day: Int64 = 86_400_000, start: Int64 = 1_760_000_000_000
        let h = Harness()
        var t = PhoneThread(summary: ThreadSummary(id: "t", title: "T", project: nil, agent: agent.ref, model: "claude-opus-5-6",
                                                   modelLabel: nil, runState: .idle, needs: nil, section: .inbox, unseen: false, pinned: false,
                                                   branch: nil, worktree: false, activity: nil, workingSince: nil, updatedAt: 0, additions: 0,
                                                   deletions: 0, effort: nil))
        t.items = [TItem(id: "i1", seq: 1, at: start, body: .user(text: "a", images: 0)),
                   TItem(id: "i2", seq: 2, at: start, body: .assistant(text: "b", streaming: false)),
                   TItem(id: "i3", seq: 3, at: start + 2 * day, body: .user(text: "c", images: 0)),
                   TItem(id: "i4", seq: 4, at: start + 2 * day, body: .assistant(text: "d", streaming: false)),
                   TItem(id: "i5", seq: 5, at: start + 2 * day, body: .user(text: "e", images: 0))]
        let later = PhoneHost.day(PhoneHost.date(start + 2 * day))
        #expect(h.host.conversation(t).map(\.text) == ["a", "b", "(Sent on \(later).)\n\nc", "d", "e"])
        #expect(PhoneHost.system(tools: [], since: PhoneHost.began(t)).contains(PhoneHost.day(PhoneHost.date(start))))
    }

    @Test func aStoppedHostWritesNothingMore() async throws {
        let h = Harness()
        let tid = try await h.start("hi")
        h.host.stop()
        h.host.send(.threadAction(threadId: tid, action: .rename("Changed")), id: "r")
        try await Task.sleep(for: .milliseconds(50))
        #expect(try await Harness(root: h.root).snapshot().first?.title == "Hi", "another host may own the store now")
    }

    @Test func whatThePhoneCantDoIsntOffered() {
        // Its welcome lists only what it serves, so git, basecamp, uploads and the rest aren't drawn.
        #expect(PhoneHost.features == ["delete", "limit_actions", "continue_on_account", "queue_action", "queue_send", "typing"])
    }
}

struct AnthropicWireTests {
    @Test func theStreamKeepsTextThinkingAndItsSignature() throws {
        var s = AnthropicStream()
        func feed(_ json: String) throws -> [PhoneEvent] { try s.take(event: "", data: Data(json.utf8)) }
        _ = try feed(#"{"type":"message_start","message":{"usage":{"input_tokens":5,"cache_read_input_tokens":20}}}"#)
        _ = try feed(#"{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}"#)
        let t = try feed(#"{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Hmm"}}"#)
        _ = try feed(#"{"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"sig"}}"#)
        _ = try feed(#"{"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}"#)
        let x = try feed(#"{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Hi"}}"#)
        _ = try feed(#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":7}}"#)
        let end = try feed(#"{"type":"message_stop"}"#)
        guard case .reasoning("Hmm") = t.first, case .text("Hi") = x.first,
              case .done(let raw?, let input, let output, let refused) = end.first else { Issue.record("events: \(t) \(x) \(end)"); return }
        #expect(input == 25 && output == 7 && !refused && s.finished)
        let blocks = try #require(try JSONSerialization.jsonObject(with: Data(raw.utf8)) as? [[String: String]])
        #expect(blocks == [["type": "thinking", "thinking": "Hmm", "signature": "sig"], ["type": "text", "text": "Hi"]])
    }

    /// Feeds a whole answer to a new stream.
    private func events(_ lines: [String]) throws -> [PhoneEvent] {
        var s = AnthropicStream()
        return try lines.flatMap { try s.take(event: "", data: Data($0.utf8)) }
    }

    @Test func aStoppedAnswerSaysWhyAndItsCallsDontRun() throws {
        let out = try events([
            #"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
            #"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"First,"}}"#,
            #"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"t1","name":"web_fetch","input":{}}}"#,
            #"{"type":"content_block_stop","index":1}"#,
            #"{"type":"message_delta","delta":{"stop_reason":"refusal","stop_details":{"category":"bio","explanation":null}}}"#,
            #"{"type":"message_stop"}"#,
        ])
        #expect(!out.contains { if case .toolCall = $0 { true } else { false } })
        guard case .declined(let why) = out.dropLast().last, case .done(nil, _, _, true) = out.last else { Issue.record("events: \(out)"); return }
        #expect(why.contains("biology"))
        #expect(AnthropicStream.declined(nil).hasPrefix("Claude's safety check stopped this answer."))
    }

    @Test func whereAnotherModelTookOverTheFirstOnesCallsStayOut() throws {
        let out = try events([
            #"{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}"#,
            #"{"type":"content_block_start","index":1,"content_block":{"type":"text","text":"So"}}"#,
            #"{"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"t1","name":"web_fetch","input":{}}}"#,
            #"{"type":"content_block_stop","index":2}"#,
            #"{"type":"content_block_start","index":3,"content_block":{"type":"fallback","from":{"model":"claude-opus-5-6"},"to":{"model":"claude-opus-4-8"}}}"#,
            #"{"type":"content_block_start","index":4,"content_block":{"type":"tool_use","id":"t2","name":"web_fetch","input":{}}}"#,
            #"{"type":"content_block_stop","index":4}"#,
            #"{"type":"message_delta","delta":{"stop_reason":"tool_use"}}"#,
            #"{"type":"message_stop"}"#,
        ])
        #expect(out.compactMap { if case .toolCall(let c) = $0 { c.id } else { nil } } == ["t2"])
        #expect(out.compactMap { if case .notice(let n) = $0 { n } else { nil } } == ["Opus 5.6's safety check stopped its answer, so Opus 4.8 is answering instead."])
        guard case .done(let raw?, _, _, false) = out.last else { Issue.record("no end: \(out)"); return }
        let kept = try #require(try JSONSerialization.jsonObject(with: Data(raw.utf8)) as? [[String: Any]])
        #expect(kept.map { $0["type"] as? String } == ["text", "fallback", "tool_use"])
    }

    @Test func aCallCutOffByTheLengthLimitDoesntRun() throws {
        let out = try events([
            #"{"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"t1","name":"web_fetch","input":{}}}"#,
            #"{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"url\": \"htt"}}"#,
            #"{"type":"message_delta","delta":{"stop_reason":"max_tokens"}}"#,
            #"{"type":"message_stop"}"#,
        ])
        #expect(!out.contains { if case .toolCall = $0 { true } else { false } })
        guard case .notice = out.first, case .done(nil, _, _, false) = out.last else { Issue.record("events: \(out)"); return }
    }

    @Test func eachStretchOfThinkingIsAParagraph() throws {
        let out = try events([
            #"{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}"#,
            #"{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Reading."}}"#,
            #"{"type":"content_block_start","index":1,"content_block":{"type":"thinking","thinking":""}}"#,
            #"{"type":"content_block_delta","index":1,"delta":{"type":"thinking_delta","thinking":""}}"#,
            #"{"type":"content_block_delta","index":1,"delta":{"type":"thinking_delta","thinking":"Now "}}"#,
            #"{"type":"content_block_delta","index":1,"delta":{"type":"thinking_delta","thinking":"writing."}}"#,
        ])
        #expect(out.map { if case .reasoning(let t) = $0 { t } else { "?" } }.joined() == "Reading.\n\nNow writing.")
    }

    @Test func newThreadsStartOnOpusAtMediumEffort() {
        let agent = PhoneAgents.anthropicAgent()
        #expect(agent.defaultModel == "claude-opus-5-6" && ModelNaming.defaultModel(agent)?.label == "Opus 5.6")
        func usual(_ id: String) -> String? { PhoneHost.effort(nil, of: agent.models.first { $0.id == id }) }
        #expect(usual("claude-opus-5-6") == "medium" && usual("claude-fable-5-2") == "high")
        #expect(PhoneHost.effort("max", of: agent.models.first) == "max")
        #expect(PhoneHost.effort(nil, of: ModelOption(id: "gpt-5.6-sol", label: "Sol", efforts: ["low", "high"])) == "high")
    }

    /// OpenCode's first listed model may cost money: with none named by the computer, the phone picks none.
    @Test func openCodesModelIsTheOneTheComputerNames() {
        let listed = [ModelOption(id: "opencode/gpt-5", label: "GPT-5"), ModelOption(id: "opencode/hy4-flash-free", label: "Hy4 flash Free")]
        func start(_ key: String, _ named: String?) -> String? {
            ModelNaming.defaultModel(AgentOption(key: key, name: key, defaultModel: named, models: listed))?.id
        }
        #expect(start("opencode", nil) == nil)
        #expect(start("opencode", "opencode/hy4-flash-free") == "opencode/hy4-flash-free")
        #expect(start("codex", nil) == "opencode/gpt-5")
    }

    @Test func anOverloadedStreamSaysSo() {
        var s = AnthropicStream()
        #expect(throws: PhoneProviderError.self) {
            _ = try s.take(event: "error", data: Data(#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#.utf8))
        }
    }

    @Test func theRequestIsTheMacsWithoutTools() throws {
        let messages = [PhoneMessage(role: .user, text: "look", pictures: [(Data([1, 2, 3]), "image/png")]),
                        PhoneMessage(role: .assistant, text: "ok", raw: #"[{"type":"text","text":"ok"}]"#),
                        PhoneMessage(role: .user, text: "more")]
        let body = AnthropicProvider.body(model: "claude-opus-5-5", effort: nil, system: "Be brief.", messages: messages)
        #expect(body["model"] as? String == "claude-opus-5-5")
        var thinking = try #require(body["thinking"] as? [String: Any])
        #expect((thinking.removeValue(forKey: "block_binding") as? [String: String]) == ["prefix_mismatch_behavior": "drop_block"])
        #expect((thinking as? [String: String]) == ["type": "adaptive", "display": "summarized"])
        #expect((body["output_config"] as? [String: String]) == ["effort": "medium"])
        #expect(body["max_tokens"] as? Int == 128_000)
        #expect(body["fallbacks"] as? String == "default")
        #expect(body["tools"] == nil)
        let msgs = try #require(body["messages"] as? [[String: Any]])
        let first = try #require(msgs[0]["content"] as? [[String: Any]])
        #expect(first[0]["type"] as? String == "image" && first[1]["text"] as? String == "look")
        #expect(((first[0]["source"] as? [String: String])?["data"]) == Data([1, 2, 3]).base64EncodedString())
        #expect((msgs[1]["content"] as? [[String: String]]) == [["type": "text", "text": "ok"]])
    }

    @Test func errorsAreSaidInWords() {
        #expect(AnthropicProvider.explain(status: 401, body: "").contains("refused the API key"))
        #expect(AnthropicProvider.explain(status: 529, body: "").contains("overloaded"))
        #expect(AnthropicProvider.explain(status: 400, body: #"{"error":{"message":"bad model"}}"#) == "bad model")
    }

    @Test func theOnDeviceModelGetsTheNewestOfTheConversation() {
        let long = String(repeating: "x", count: OnDeviceProvider.budget)
        let p = OnDeviceProvider.prompt([PhoneMessage(role: .user, text: long), PhoneMessage(role: .assistant, text: "short answer"),
                                         PhoneMessage(role: .user, text: "next")])
        #expect(!p.contains(long), "the oldest goes first when it doesn't fit")
        #expect(p.contains("Assistant: short answer") && p.hasSuffix("next"))
        #expect(OnDeviceProvider.prompt([PhoneMessage(role: .user, text: "only")]) == "only")
    }
}

@MainActor
struct PhoneSharingTests {
    @Test func aYesForTheMacsAgentIsntOneForThePhonesOwnCalls() {
        let viaMac = SharingRecipient.of(key: "direct:anthropic", name: "Anthropic API")
        let direct = SharingRecipient.onPhone(key: "direct:anthropic", name: "Anthropic API")
        #expect(viaMac.id == "anthropic" && direct.id == "phone:anthropic")
        let consent = SharingConsent(version: SharingConsent.currentVersion, recipients: ["anthropic"], at: Date())
        #expect(consent.covers(viaMac) && !consent.covers(direct))
        #expect(SharingRecipient.label(id: "phone:anthropic").hasPrefix("Anthropic from this "))
    }

    @Test func theWordsSayItGoesStraightToTheProvider() {
        let words = SharingWords(.onPhone(key: "direct:anthropic", name: "Anthropic API"), machine: ThisDevice.name)
        #expect(words.title == "Send to Anthropic?")
        #expect(words.computer.contains("straight to Anthropic") && words.computer.contains("your own API key"))
        #expect(!words.computer.contains("paired computer"))
    }

    @Test func theOnDeviceModelNeverAsks() {
        let model = AppModel.neverAsked()
        let link = HostLink(paired: .phone, backend: PhoneHost(store: PhoneStore(root: FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString))))
        #expect(model.sharingAllowed(.onPhone(key: PhoneAgents.onDevice, name: "Apple Intelligence"), on: link))
        #expect(!model.sharingAllowed(.onPhone(key: "direct:anthropic", name: "Anthropic API"), on: link))
    }

    // MARK: Tools

    @Test func aToolCallRunsAndTheModelAnswersWithWhatItSaid() async throws {
        let call = PhoneToolCall(id: "toolu_1", name: "web_fetch", arguments: #"{"url":"https://swift.org"}"#)
        let provider = ScriptedProvider([])
        provider.rounds = [
            [.text("Let me read it."), .toolCall(call), .done(raw: #"[{"type":"text","text":"Let me read it."},{"type":"tool_use","id":"toolu_1","name":"web_fetch","input":{"url":"https://swift.org"}}]"#, input: 1, output: 1, refused: false)],
            [.text("Swift is a language."), .done(raw: #"[{"type":"text","text":"Swift is a language."}]"#, input: 1, output: 1, refused: false)],
        ]
        let h = Harness(provider: provider)
        var ran: [PhoneToolCall] = []
        h.host.toolRunner = { c, limit in
            ran.append(c)
            #expect(limit == 40_000)
            return ("Swift: a general-purpose language.", false)
        }
        let tid = try await h.start("what is swift.org about")
        #expect(ran.map(\.id) == ["toolu_1"])
        #expect(provider.toolsAsked.first?.map(\.name) == ["web_fetch"], "the model was told of its tools")
        let items = try await h.transcript(tid)
        let tool = items.compactMap { if case .tool(let t) = $0.body { t } else { nil } }.first
        #expect(tool?.status == .done && tool?.tool == .web && tool?.title == "Read swift.org" && tool?.output == "Swift: a general-purpose language.")
        let answers = items.compactMap { if case .assistant(let t, _) = $0.body { t } else { nil } }
        #expect(answers == ["Let me read it.", "Swift is a language."])
        // The second round was asked with the call and its result.
        let second = try #require(provider.asked.dropFirst().first)
        #expect(second.map(\.role) == [.user, .assistant, .tool])
        #expect(second[1].calls.map(\.id) == ["toolu_1"] && second[2].call?.id == "toolu_1" && second[2].text == "Swift: a general-purpose language.")

        // The next turn sends it all back from the saved thread, each round's blocks whole.
        provider.rounds = []
        provider.events = [.text("ok"), .done(raw: nil, input: 1, output: 1, refused: false)]
        h.host.send(.send(threadId: tid, text: "thanks", mode: nil, images: []), id: "s2")
        try await h.until("second turn") { provider.asked.count == 3 && h.rows.last { $0.id == tid }?.runState == .idle }
        let third = try #require(provider.asked.last)
        #expect(third.map(\.role) == [.user, .assistant, .tool, .assistant, .user])
        #expect(third[1].raw?.contains("tool_use") == true && third[1].calls.first?.id == "toolu_1")
        #expect(third[3].text == "Swift is a language.")
    }

    @Test func aTurnThatKeepsCallingToolsStopsAfterItsRounds() async throws {
        let provider = ScriptedProvider([])
        provider.rounds = [[.toolCall(PhoneToolCall(id: PhoneToolCall.newId(), name: "web_fetch", arguments: "{}")), .done(raw: nil, input: 0, output: 0, refused: false)]]
        let h = Harness(provider: provider)
        var ran = 0
        h.host.toolRunner = { _, _ in ran += 1; return ("again", false) }
        let tid = try await h.start("loop")
        // Its rounds of tools, then one answer without any, which still called one: not run.
        #expect(provider.asked.count == PhoneHost.maxRounds + 1)
        #expect(ran == PhoneHost.maxRounds)
        #expect(provider.toolsAsked.last == [], "the last answer may call no tool")
        let items = try await h.transcript(tid)
        #expect(items.contains { if case .notice(let n) = $0.body { n.contains("Stopped after \(PhoneHost.maxRounds) rounds") } else { false } })
        #expect(items.contains { if case .tool(let t) = $0.body { t.status == .failed && t.output.contains("used up") } else { false } })
        #expect(items.contains { if case .turnEnd = $0.body { true } else { false } })
    }

    @Test func theLastRoundsResultsAreReadInOneMoreAnswer() async throws {
        let call: [PhoneEvent] = [.toolCall(PhoneToolCall(id: PhoneToolCall.newId(), name: "web_fetch", arguments: "{}")), .done(raw: nil, input: 0, output: 0, refused: false)]
        let provider = ScriptedProvider([])
        provider.rounds = Array(repeating: call, count: PhoneHost.maxRounds) + [[.text("From what I read: done."), .done(raw: nil, input: 0, output: 0, refused: false)]]
        let h = Harness(provider: provider)
        h.host.toolRunner = { _, _ in ("page", false) }
        let tid = try await h.start("read a lot")
        let items = try await h.transcript(tid)
        let last = try #require(provider.asked.last)
        #expect(last.last?.role == .tool && last.last?.text == "page", "the twelfth round's result was read")
        #expect(items.contains { if case .assistant(let t, _) = $0.body { t == "From what I read: done." } else { false } })
        #expect(!items.contains { if case .notice = $0.body { true } else { false } }, "nothing was cut short")
    }

    @Test func reasoningGoesBackWithItsRound() async throws {
        let h = Harness()
        let tid = try await h.start("hi")
        h.host.send(.send(threadId: tid, text: "more", mode: nil, images: []), id: "s")
        try await h.until("second turn") { h.provider.asked.count == 2 && h.rows.last { $0.id == tid }?.runState == .idle }
        let asked = try #require(h.provider.asked.last)
        #expect(asked[1].role == .assistant && asked[1].reasoning == "Let me see.")
    }

    @Test func undoingATurnDropsItsKeptAnswer() async throws {
        let h = Harness()
        let tid = try await h.start("hi")
        let items = try await h.transcript(tid)
        let first = try #require(items.first?.id)
        h.host.send(.turnAction(threadId: tid, itemId: first, action: .undo), id: "u")
        try await h.until("undone") { h.heard.contains { if case .ack("u", _, _, _) = $0 { true } else { false } } }
        try await Task.sleep(for: .milliseconds(50))
        let file = h.root.appendingPathComponent(tid).appendingPathComponent("thread.json")
        let saved = try JSONDecoder().decode(PhoneThread.self, from: Data(contentsOf: file))
        #expect(saved.items.isEmpty && saved.raw.isEmpty && saved.rounds.isEmpty, "nothing of the turn is left in the file")
    }

    @Test func aQueuedMessageGoesOnlyToTheAgentItWasSentFor() async throws {
        let gate = GateProvider()
        let h = Harness()
        let other = AgentOption(key: "direct:openrouter", name: "OpenRouter", defaultModel: "x/chat", models: [ModelOption(id: "x/chat", label: "Chat")])
        h.host.agents = { [agent, other] }
        h.host.provider = { _ in gate }
        var allowed = false
        h.host.mayShare = { _ in allowed }
        h.host.send(.newThread(projectId: "", agent: agent.key, model: nil, text: "one", worktree: false,
                               effort: nil, access: nil, plan: false, images: []), id: "new")
        try await h.until("writing") { h.rows.contains { $0.activity == "Writing" } }
        let tid = try #require(h.rows.last?.id)
        h.host.send(.send(threadId: tid, text: "two", mode: .queue, images: []), id: "q1")
        // The thread moves to OpenRouter before "two" goes; the user agreed only to Anthropic.
        h.host.send(.setPrefs(threadId: tid, agent: other.key, model: nil, effort: nil, access: nil, plan: nil), id: "p")
        try await h.until("moved") { h.rows.last { $0.id == tid }?.agent.key == other.key }
        gate.release()
        try await h.until("idle") { h.rows.last { $0.id == tid }?.runState == .idle }
        try await Task.sleep(for: .milliseconds(50))
        #expect(gate.calls == 1, "two wasn't sent to OpenRouter")
        let items = try await h.transcript(tid)
        #expect(items.contains { if case .error(let e) = $0.body { e.contains("Not sent") && e.contains("two") } else { false } })

        // Once it's agreed to, a message queued for another agent goes.
        allowed = true
        h.host.send(.send(threadId: tid, text: "three", mode: nil, images: []), id: "s")
        try await h.until("three") { gate.calls == 2 }
        h.host.send(.send(threadId: tid, text: "four", mode: .queue, images: []), id: "q2")
        h.host.send(.setPrefs(threadId: tid, agent: agent.key, model: nil, effort: nil, access: nil, plan: nil), id: "p2")
        try await h.until("back") { h.rows.last { $0.id == tid }?.agent.key == agent.key }
        gate.release()
        try await h.until("four") { gate.calls == 3 }
        gate.release()
    }

    /// A server of the user's own keeps its agent when its address is changed: the yes was for the
    /// old address.
    @Test func aQueuedMessageDoesntFollowAServerToANewAddress() async throws {
        let gate = GateProvider()
        let h = Harness()
        h.host.provider = { _ in gate }
        var address = "a.local"
        h.host.recipient = { _ in address }
        h.host.mayShare = { _ in address == "a.local" }
        h.host.send(.newThread(projectId: "", agent: agent.key, model: nil, text: "one", worktree: false,
                               effort: nil, access: nil, plan: false, images: []), id: "new")
        try await h.until("writing") { h.rows.contains { $0.activity == "Writing" } }
        let tid = try #require(h.rows.last?.id)
        h.host.send(.send(threadId: tid, text: "two", mode: .queue, images: []), id: "q")
        address = "b.local"
        gate.release()
        try await h.until("idle") { h.rows.last { $0.id == tid }?.runState == .idle }
        try await Task.sleep(for: .milliseconds(50))
        #expect(gate.calls == 1)
    }

    /// An effort the next model doesn't take would be refused on every turn, with no way to see why.
    @Test func anotherModelGetsAnEffortItTakes() async throws {
        let h = Harness()
        let few = AgentOption(key: "direct:few", name: "Few", defaultModel: "few", models: [
            ModelOption(id: "few", label: "Few", efforts: ["low", "high"]), ModelOption(id: "none", label: "None"),
        ])
        h.host.agents = { [agent, few] }
        let tid = try await h.start("hi")
        h.host.send(.setPrefs(threadId: tid, agent: nil, model: nil, effort: "max", access: nil, plan: nil), id: "p0")
        h.host.send(.setPrefs(threadId: tid, agent: few.key, model: "few", effort: nil, access: nil, plan: nil), id: "p1")
        try await h.until("high") { h.rows.last { $0.id == tid }?.effort == "high" }
        h.host.send(.setPrefs(threadId: tid, agent: nil, model: "none", effort: nil, access: nil, plan: nil), id: "p2")
        try await h.until("none") { let r = h.rows.last { $0.id == tid }; return r?.model == "none" && r?.effort == nil }
    }

    @Test func aQueuedPictureAModelCantSeeDoesntHoldUpWhatFollows() async throws {
        let gate = GateProvider()
        let h = Harness()
        h.host.agents = { [PhoneAgents.onDeviceAgent()] }
        h.host.provider = { _ in gate }
        h.host.send(.newThread(projectId: "", agent: PhoneAgents.onDevice, model: nil, text: "one", worktree: false,
                               effort: nil, access: nil, plan: false, images: []), id: "new")
        try await h.until("writing") { h.rows.contains { $0.activity == "Writing" } }
        let tid = try #require(h.rows.last?.id)
        let png = ImageUpload(mime: "image/png", data: Data([1, 2, 3]).base64EncodedString())
        h.host.send(.send(threadId: tid, text: "look", mode: .queue, images: [png]), id: "q1")
        h.host.send(.send(threadId: tid, text: "three", mode: .queue, images: []), id: "q2")
        gate.release()
        try await h.until("three answered") { gate.calls == 2 }
        gate.release()
        let items = try await h.transcript(tid)
        #expect(items.contains { if case .error(let e) = $0.body { e.contains("can't see pictures") } else { false } })
        #expect(items.contains { if case .user("three", _, _) = $0.body { true } else { false } })
    }

    /// Without Plus the app gives a turn no tools (`AppModel.phoneTools`): the model is told it
    /// can't open links, in plain words that sell nothing, and Plus counts from the next message.
    @Test func aTurnWithoutToolsIsToldItCantOpenLinksAndTheNextOneHasThem() async throws {
        let h = Harness()
        var given: [PhoneToolSpec] = []
        h.host.tools = { given }
        let tid = try await h.start("what does https://swift.org say")
        #expect(h.provider.toolsAsked == [[]])
        let told = try #require(h.provider.told.first)
        #expect(told.contains("You can't open links") && told.contains("never describe or guess"))
        #expect(!told.contains("web_fetch") && !told.contains("Plus"))
        #expect(h.provider.asked[0].last?.text == "what does https://swift.org say", "the message goes as it was written")

        given = PhoneTools.all
        h.host.send(.send(threadId: tid, text: "and now", mode: nil, images: []), id: "s2")
        try await h.until("second turn") { h.provider.asked.count == 2 && h.rows.last { $0.id == tid }?.runState == .idle }
        #expect(h.provider.toolsAsked.last?.map(\.name) == ["web_fetch"])
        #expect(h.provider.told.last?.contains("use it to read links") == true && h.provider.told.last?.contains("can't open links") == false)
    }

    /// A conversation that read a page before can have the model ask for one again: not run where
    /// the turn was given no tools.
    @Test func aToolTheTurnWasntGivenIsntRun() async throws {
        let provider = ScriptedProvider([])
        provider.rounds = [
            [.toolCall(PhoneToolCall(id: "t1", name: "web_fetch", arguments: #"{"url":"https://swift.org"}"#)), .done(raw: nil, input: 1, output: 1, refused: false)],
            [.text("I can't open that here."), .done(raw: nil, input: 1, output: 1, refused: false)],
        ]
        let h = Harness(provider: provider)
        h.host.tools = { [] }
        var ran = 0
        h.host.toolRunner = { _, _ in ran += 1; return ("", false) }
        let tid = try await h.start("read it")
        #expect(ran == 0)
        let items = try await h.transcript(tid)
        #expect(items.contains { if case .tool(let t) = $0.body { t.status == .failed && t.output.contains("no tool called web_fetch") } else { false } })
        #expect(items.contains { if case .assistant("I can't open that here.", _) = $0.body { true } else { false } })
    }

    @Test func aLinkIsSomethingWebFetchCouldRead() {
        for yes in ["what does https://swift.org/about say?", "see (http://example.com).", "[docs](https://developer.apple.com/swift)",
                    "look at www.example.co.uk please", "read trekdesktop.com/privacy", "is example.com up?"] {
            #expect(PhoneTools.hasLink(yes), "\(yes)")
        }
        for no in ["hello", "fix README.md and main.rs", "mail me@example.com", "http://localhost:3000 is broken", "https://192.168.1.4/admin",
                   "http://nas.local", "version 1.2.3", "the end.Then more", "ftp://example.com/x", "e.g. this"] {
            #expect(!PhoneTools.hasLink(no), "\(no)")
        }
    }

    @Test func appleIntelligenceIsToldOfNoTools() async throws {
        let h = Harness()
        h.host.agents = { [PhoneAgents.onDeviceAgent()] }
        h.host.send(.newThread(projectId: "", agent: PhoneAgents.onDevice, model: nil, text: "hi", worktree: false,
                               effort: nil, access: nil, plan: false, images: []), id: "new")
        try await h.until("answered") { !h.provider.asked.isEmpty }
        #expect(h.provider.toolsAsked == [[]])
    }

    @Test func aThreadSavedBeforeToolsStillReads() async throws {
        let h = Harness()
        let tid = try await h.start("hi")
        let file = h.root.appendingPathComponent(tid).appendingPathComponent("thread.json")
        // As an older build wrote it: no `calls`, no `rounds`.
        var obj = try #require(try JSONSerialization.jsonObject(with: Data(contentsOf: file)) as? [String: Any])
        obj["calls"] = nil
        obj["rounds"] = nil
        let t = try JSONDecoder().decode(PhoneThread.self, from: JSONSerialization.data(withJSONObject: obj))
        #expect(t.summary.id == tid && t.calls.isEmpty && t.rounds.isEmpty && !t.items.isEmpty)
    }

    // MARK: Several accounts

    /// Accounts of this test's own: limits are kept for the whole app.
    private struct Two {
        let work: AgentOption, own: AgentOption
        init() {
            let service = "direct:test-\(UUID().uuidString.prefix(8).lowercased())"
            work = AgentOption(key: service, name: "Service", defaultModel: "m1", models: [ModelOption(id: "m1", label: "M1")], account: "Work")
            own = AgentOption(key: "\(service)#b", name: "Service", defaultModel: "m0",
                              models: [ModelOption(id: "m0", label: "M0"), ModelOption(id: "m1", label: "M1")], account: "Own")
        }
    }

    /// A host with two accounts of one service: the first at its limit, the second with room.
    private func twoAccounts() async throws -> (Harness, String, ScriptedProvider, Two) {
        let two = Two()
        let h = Harness(provider: ScriptedProvider([.text("Half an ans")], failure: PhoneLimitReached(words: "Usage limit reached.", resets: Date().addingTimeInterval(3600))))
        let roomy = ScriptedProvider([.text("Done."), .done(raw: nil, input: 5, output: 2, refused: false)])
        h.host.agents = { [two] in [two.work, two.own] }
        h.host.mayShare = { _ in true }
        h.host.provider = { [provider = h.provider, two] in $0 == two.own.key ? roomy : provider }
        h.host.send(.newThread(projectId: "", agent: two.work.key, model: "m1", text: "hi", worktree: false,
                               effort: nil, access: nil, plan: false, images: []), id: "new")
        try await h.until("paused") { h.rows.last?.pause != nil }
        return (h, try #require(h.rows.last?.id), roomy, two)
    }

    @Test func anAccountAtItsLimitPausesTheThreadAndStaysOnItUntilTheUserSays() async throws {
        let (h, tid, roomy, two) = try await twoAccounts()
        let row = try #require(h.rows.last { $0.id == tid })
        #expect(row.runState == .idle && row.needs?.kind == .limit && row.pause?.resetsAt != nil)
        #expect(row.pause?.otherAccount == OtherAccount(account: two.own.key, label: "Own"))
        #expect(row.agent.key == two.work.key && roomy.asked.isEmpty, "nothing moves to another plan by itself")
        #expect(PhoneLimits.isOut(two.work.key) && !PhoneLimits.isOut(two.own.key))
        #expect(try await h.transcript(tid).contains { if case .limit("Usage limit reached.", _) = $0.body { true } else { false } })

        h.host.send(.threadAction(threadId: tid, action: .continueOnAccount(two.own.key)), id: "c")
        try await h.until("answered") { h.rows.last { $0.id == tid }?.agent.key == two.own.key && h.rows.last { $0.id == tid }?.runState == .idle && !roomy.asked.isEmpty }
        let after = try #require(h.rows.last { $0.id == tid })
        #expect(after.pause == nil && after.needs == nil && after.model == "m1", "the same model, where that account has it")
        #expect(roomy.asked[0].map(\.role) == [.user, .assistant, .user], "the half answer goes along, and is carried on with")
        #expect(try await h.transcript(tid).contains { if case .notice("Continued on Own") = $0.body { true } else { false } })
        PhoneLimits.clear(two.work.key)
        PhoneTally.forget(two.own.key)
    }

    @Test func tryAgainRunsTheSameTurnOnTheSameAccount() async throws {
        let (h, tid, roomy, two) = try await twoAccounts()
        h.host.provider = { _ in roomy }
        h.host.send(.threadAction(threadId: tid, action: .tryAgain), id: "t")
        try await h.until("answered") { h.rows.last { $0.id == tid }?.pause == nil && h.rows.last { $0.id == tid }?.runState == .idle }
        #expect(h.rows.last { $0.id == tid }?.agent.key == two.work.key && !PhoneLimits.isOut(two.work.key), "an answer lets the account go")
        #expect(try await h.transcript(tid).filter { if case .user = $0.body { true } else { false } }.count == 1)
        PhoneTally.forget(two.work.key)
    }

    @Test func anAccountThatsGoneOrOfAnotherServiceIsntContinuedOn() async throws {
        let (h, tid, roomy, two) = try await twoAccounts()
        for (n, account) in ["\(two.work.key)#gone", "direct:another", nil].enumerated() {
            h.host.send(.threadAction(threadId: tid, action: .continueOnAccount(account)), id: "x\(n)")
            try await h.until("refused") { h.heard.contains { if case .error("x\(n)", _, _) = $0 { true } else { false } } }
        }
        #expect(h.rows.last { $0.id == tid }?.agent.key == two.work.key && roomy.asked.isEmpty)
        PhoneLimits.clear(two.work.key)
    }

    /// The thread was moved to an account with room before the first one's limit came.
    @Test func aLimitOfTheAccountAThreadWasMovedFromDoesntPauseIt() async throws {
        let two = Two(), h = Harness(), gate = LimitGate()
        let roomy = ScriptedProvider([.text("Done."), .done(raw: nil, input: 5, output: 2, refused: false)])
        h.host.agents = { [two] in [two.work, two.own] }
        h.host.mayShare = { _ in true }
        h.host.provider = { [two] in $0 == two.own.key ? roomy as PhoneProvider : gate }
        h.host.send(.newThread(projectId: "", agent: two.work.key, model: "m1", text: "hi", worktree: false,
                               effort: nil, access: nil, plan: false, images: []), id: "new")
        try await h.until("asked") { gate.waiting != nil && h.rows.last != nil }
        let tid = try #require(h.rows.last?.id)
        h.host.send(.setPrefs(threadId: tid, agent: two.own.key, model: nil, effort: nil, access: nil, plan: nil), id: "p")
        try await h.until("moved") { h.rows.last { $0.id == tid }?.agent.key == two.own.key }
        h.host.send(.send(threadId: tid, text: "and this", mode: .queue, images: []), id: "q")
        gate.waiting?.finish(throwing: PhoneLimitReached(words: "Usage limit reached."))
        try await h.until("answered") { !roomy.asked.isEmpty && h.rows.last { $0.id == tid }?.runState == .idle }
        #expect(h.rows.last { $0.id == tid }?.pause == nil && roomy.asked[0].last?.text.contains("and this") == true)
        #expect(PhoneLimits.isOut(two.work.key) && !PhoneLimits.isOut(two.own.key))
        for a in [two.work, two.own] {
            PhoneLimits.clear(a.key)
            PhoneTally.forget(a.key)
        }
    }

    /// The account a thread was on was removed: another of the same service isn't used in its place.
    @Test func aThreadWhoseAccountIsGoneAsksWhichToCarryOnWith() async throws {
        let two = Two(), h = Harness()
        h.host.agents = { [two] in [two.work, two.own] }
        h.host.mayShare = { _ in true }
        h.host.send(.newThread(projectId: "", agent: two.work.key, model: "m1", text: "hi", worktree: false,
                               effort: nil, access: nil, plan: false, images: []), id: "new")
        try await h.until("answered") { h.rows.last?.runState == .idle }
        let tid = try #require(h.rows.last?.id), asked = h.provider.asked.count
        h.host.agents = { [two] in [two.own] }
        h.host.provider = { [provider = h.provider, two] in $0 == two.own.key ? provider : nil }
        h.host.send(.send(threadId: tid, text: "more", mode: nil, images: []), id: "s")
        try await h.until("failed") { h.rows.last { $0.id == tid }?.runState == .failed }
        #expect(h.provider.asked.count == asked && h.rows.last { $0.id == tid }?.agent.key == two.work.key)
        #expect(try await h.transcript(tid).contains { if case .error(let e) = $0.body { e.contains("Pick another in the model menu") } else { false } })
        h.host.send(.setPrefs(threadId: tid, agent: two.own.key, model: nil, effort: nil, access: nil, plan: nil), id: "p")
        h.host.send(.send(threadId: tid, text: "more", mode: nil, images: []), id: "s2")
        try await h.until("answered") { h.provider.asked.count == asked + 1 }
        for a in [two.work, two.own] { PhoneTally.forget(a.key) }
    }

    /// Signed out as a tool ran: the turn asks nothing more with that account.
    @Test func aTurnStopsWhenItsAccountIsSignedOut() async throws {
        let provider = ScriptedProvider([])
        provider.rounds = [
            [.toolCall(PhoneToolCall(id: "t1", name: "web_fetch", arguments: #"{"url":"https://swift.org"}"#)), .done(raw: nil, input: 1, output: 1, refused: false)],
            [.text("Read it."), .done(raw: nil, input: 1, output: 1, refused: false)],
        ]
        let h = Harness(provider: provider)
        h.host.tools = { PhoneTools.all }
        h.host.toolRunner = { [weak h] _, _ in
            h?.host.provider = { _ in nil }
            return ("a page", false)
        }
        h.host.send(.newThread(projectId: "", agent: agent.key, model: "claude-sonnet-5-5", text: "read it", worktree: false,
                               effort: nil, access: nil, plan: false, images: []), id: "new")
        try await h.until("stopped") { h.rows.last?.runState == .failed }
        #expect(provider.asked.count == 1)
    }

    /// Threads from before ChatGPT could have several accounts stay on the one they've been on.
    @Test func earlierChatGPTThreadsAreOnTheAccountTheyRanOn() async throws {
        let h = Harness(), key = PhoneAgents.chatGPT
        h.host.agents = { [AgentOption(key: key, name: "ChatGPT", defaultModel: "m1", models: [ModelOption(id: "m1", label: "M1")])] }
        h.host.mayShare = { _ in true }
        h.host.pinned = { $0 }
        h.host.send(.newThread(projectId: "", agent: key, model: "m1", text: "hi", worktree: false,
                               effort: nil, access: nil, plan: false, images: []), id: "new")
        try await h.until("answered") { h.rows.last?.runState == .idle }
        let tid = try #require(h.rows.last?.id)
        let now = PhoneAgents.chatGPT("a")
        h.host.pinned = { $0 == key ? now : $0 }
        NotificationCenter.default.post(name: PhoneKeys.changed, object: nil)
        try await h.until("on \(now)") { h.snapshotRows.first { $0.id == tid }?.agent.key == now }
        PhoneTally.forget(key)
    }

    /// Two messages sent while it answered, one a photo alone: neither is lost, nor sent again.
    @Test func whatWaitsAtALimitIsAnsweredWhenTheUserCarriesOn() async throws {
        let two = Two(), h = Harness(), gate = LimitGate()
        let roomy = ScriptedProvider([.text("Done."), .done(raw: nil, input: 5, output: 2, refused: false)])
        h.host.agents = { [two] in [two.work, two.own] }
        h.host.mayShare = { _ in true }
        h.host.provider = { [two] in $0 == two.own.key ? roomy as PhoneProvider : gate }
        h.host.send(.newThread(projectId: "", agent: two.work.key, model: "m1", text: "hi", worktree: false,
                               effort: nil, access: nil, plan: false, images: []), id: "new")
        try await h.until("asked") { gate.waiting != nil && h.rows.last != nil }
        let tid = try #require(h.rows.last?.id)
        h.host.send(.send(threadId: tid, text: "and this", mode: .queue, images: []), id: "q1")
        h.host.send(.send(threadId: tid, text: "", mode: .queue, images: [ImageUpload(mime: "image/png", data: Data([1, 2]).base64EncodedString())]), id: "q2")
        gate.waiting?.finish(throwing: PhoneLimitReached(words: "Usage limit reached."))
        try await h.until("paused") { h.rows.last { $0.id == tid }?.pause != nil }
        h.host.send(.threadAction(threadId: tid, action: .continueOnAccount(two.own.key)), id: "c")
        try await h.until("answered") { !roomy.asked.isEmpty && h.rows.last { $0.id == tid }?.runState == .idle }
        #expect(roomy.asked.count == 1 && roomy.asked[0].last?.text.contains("and this") == true && roomy.asked[0].last?.pictures.count == 1)
        for a in [two.work, two.own] {
            PhoneLimits.clear(a.key)
            PhoneTally.forget(a.key)
        }
    }
}

/// Answers nothing until the test says how it ends.
private final class LimitGate: PhoneProvider, @unchecked Sendable {
    var waiting: AsyncThrowingStream<PhoneEvent, Error>.Continuation?
    func answer(model: String, effort: String?, system: String, messages: [PhoneMessage]) -> AsyncThrowingStream<PhoneEvent, Error> {
        AsyncThrowingStream { self.waiting = $0 }
    }
}
