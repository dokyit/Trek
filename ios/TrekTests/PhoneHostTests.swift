import Foundation
import Testing
@testable import Trek

/// A provider that answers from a script, and keeps what it was asked.
private final class ScriptedProvider: PhoneProvider, @unchecked Sendable {
    var events: [PhoneEvent]
    var failure: Error?
    /// One script per call, the last repeated: a turn of several rounds (tool calls).
    var rounds: [[PhoneEvent]] = []
    private(set) var asked: [[PhoneMessage]] = []
    private(set) var toolsAsked: [[PhoneToolSpec]] = []

    init(_ events: [PhoneEvent], failure: Error? = nil) {
        self.events = events
        self.failure = failure
    }

    func answer(model: String, effort: String?, system: String, messages: [PhoneMessage], tools: [PhoneToolSpec]) -> AsyncThrowingStream<PhoneEvent, Error> {
        toolsAsked.append(tools)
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
        #expect(PhoneHost.features == ["delete"])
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
        #expect((body["thinking"] as? [String: String]) == ["type": "adaptive", "display": "summarized"])
        #expect((body["output_config"] as? [String: String]) == ["effort": "high"])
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
}
