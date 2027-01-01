import Foundation
import Testing
@testable import Trek

/// What a remote server asks before it does something, answered from this device: exactly what came
/// is shown, exactly what was picked goes, and a Mac that can't take it keeps its own words.
@MainActor
struct ServerAskTests {
    private static let json = """
    {"request_id":"trek-server-ask-3","lasting":true,"form":{"from":"Gmail","account":"maya@example.com",
     "tool":"trash_thread","label":"trash thread","message":"[Bin](https://example.com) it?","again":false,"fields":[
      {"key":"approval_choice","title":"Allow?","required":true,"kind":"choice","choices":[
       {"value":"ALLOW_ONCE","title":"Allow once"},
       {"value":"ALLOW_TOOL_ALWAYS","title":"Always allow this tool","lasting":true},
       {"value":"DENY_ONCE","title":"Don't allow","no":true}]}]}}
    """

    private func read(_ json: String = json) throws -> ServerAsk {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try decoder.decode(ServerAsk.self, from: Data(json.utf8))
    }

    private func row(_ ask: ServerAsk?, needs: String = "Gmail asks before “trash thread”. Answer it on this Mac.") -> ThreadSummary {
        var t = ThreadSummary(id: "t", title: "Tidy the inbox", project: nil, agent: AgentRef(key: "claude-code", name: "Claude Code"),
                              model: nil, modelLabel: nil, runState: .needsYou, needs: Needs(kind: .question, text: needs),
                              section: .inbox, unseen: false, pinned: false, branch: nil, worktree: false, activity: nil,
                              workingSince: nil, updatedAt: 1, additions: 0, deletions: 0)
        t.server = ask
        return t
    }

    private func setUp() throws -> (model: AppModel, link: HostLink, backend: RecordingBackend, ask: ServerAsk) {
        let backend = RecordingBackend()
        let link = HostLink(paired: PairedMac(address: "10.0.0.2:7420", token: "t", hostName: "W-Desk", hostId: "book",
                                              transport: .tls(.full(String(repeating: "ab", count: 32)))), backend: backend)
        link.connection = .connected
        link.features = [MacFeature.serverAnswer.rawValue]
        link.after = { _, _ in }
        let model = AppModel(drafts: DraftStore(url: nil))
        model.allowSharing()
        model.links = [link]
        let ask = try read()
        model.threads = [model.qualify(row(ask), on: link)]
        return (model, link, backend, ask)
    }

    private func answers(_ backend: RecordingBackend) -> [[String: Any]] {
        backend.sent.map { $0.message.json(id: $0.id) }.filter { $0["type"] as? String == "answer" }
    }

    @Test func theQuestionIsReadWhole() throws {
        let ask = try read()
        #expect(ask.readable)
        #expect(ask.form.title == "Gmail asks before “trash thread”")
        #expect(ask.form.account == "maya@example.com")
        let choices = try #require(ask.form.buttons?.choices)
        #expect(choices.map(\.title) == ["Allow once", "Always allow this tool", "Don't allow"])
        #expect(choices.map(\.lasting) == [false, true, false])
        #expect(choices.map(\.no) == [false, false, true])
        #expect(ask.form.lasts)
    }

    @Test func theRowSaysWhatIsAskedAndNotWhereElseToAnswer() throws {
        let (model, _, _, _) = try setUp()
        #expect(model.threads.first?.needs?.text == "Gmail asks before “trash thread”")
        #expect(model.threads.first?.server?.requestId == "trek-server-ask-3")
    }

    /// A Mac with a newer kind of field: its notice stays, and nothing is asked here by half.
    @Test func aFieldThisAppDoesntKnowIsLeftToTheMac() throws {
        let ask = try read(Self.json.replacingOccurrences(of: "\"kind\":\"choice\"", with: "\"kind\":\"signature\""))
        #expect(!ask.readable)
        let tidied = ServerAskWords.tidied(row(ask))
        #expect(tidied.server == nil)
        #expect(tidied.needs?.text == "Gmail asks before “trash thread”. Answer it on this Mac.")
    }

    @Test func whatWasPickedGoesUnderTheServersOwnNames() throws {
        let (model, link, backend, ask) = try setUp()
        var refused: [String] = []
        model.answerServer(ask, in: "book:t", ["approval_choice": .text("ALLOW_ONCE"), "other": .text("x")]) { refused.append($0) }
        let sent = try #require(answers(backend).first)
        #expect(sent["thread_id"] as? String == "t")
        #expect(sent["request_id"] as? String == "trek-server-ask-3")
        let response = try #require(sent["response"] as? [String: Any])
        #expect(response["kind"] as? String == "server")
        #expect(response["answer"] as? [String: String] == ["approval_choice": "ALLOW_ONCE"])
        link.reply(backend.sent.last?.id, .error(re: nil, code: .badRequest, message: "Pick one of its choices."))
        #expect(refused == ["Pick one of its choices."])
    }

    @Test func closingTheCardSendsNoAnswer() throws {
        let (model, _, backend, ask) = try setUp()
        model.answerServer(ask, in: "book:t", nil) { _ in }
        let response = try #require(answers(backend).first?["response"] as? [String: Any])
        #expect(response["kind"] as? String == "server")
        #expect(!response.keys.contains("answer"))
    }

    /// A yes isn't kept for later: it may be about something else by then.
    @Test func nothingIsQueued() throws {
        let (model, link, backend, ask) = try setUp()
        link.connection = .offline("")
        var refused = 0
        model.answerServer(ask, in: "book:t", ["approval_choice": .text("ALLOW_ONCE")]) { _ in refused += 1 }
        #expect(refused == 1)
        #expect(!HostLink.waits(.answer(threadId: "t", requestId: "r", response: .server(["a": .text("b")]))))
        link.connection = .connected
        #expect(answers(backend).isEmpty)
    }

    @Test func aFormSendsNumbersAsNumbersAndLeavesOutWhatIsEmpty() {
        let form = ServerForm(from: "Huts", tool: "book", label: "book", fields: [
            ServerField(key: "bunks", title: "Bunks", kind: .number, default: .whole(2)),
            ServerField(key: "who", title: "Who", required: true, kind: .text),
            ServerField(key: "room", title: "Room", kind: .choice, choices: [ServerChoice(value: "keep", title: "Always", lasting: true)], default: .text("keep")),
            ServerField(key: "quiet", title: "Quiet", kind: .yesNo, default: .yes(false)),
        ])
        #expect(form.suggested == ["bunks": .whole(2), "quiet": .yes(false)], "never a choice the server keeps")
        #expect(!form.complete(form.suggested))
        #expect(form.answer(["bunks": .text(" 3 "), "who": .text("  "), "quiet": .yes(false), "more": .text("x")])
            == ["bunks": .whole(3), "quiet": .yes(false)])
        #expect(form.answer(["bunks": .text("three")]) == ["bunks": .text("three")], "the Mac says what's wrong with it")
    }

    /// "Always allow this tool", Yes or No: its yes is as lasting as a choice that says so.
    @Test func aYesThatLastsIsNeverFilledInAndIsToldApart() throws {
        let ask = try read("""
        {"request_id":"trek-server-ask-a","lasting":false,"form":{"from":"Huts","tool":"book","label":"book","message":"Book it?","fields":[
          {"key":"always","title":"Always allow this tool","required":true,"kind":"yes_no","default":true,"lasting":true},
          {"key":"quiet","title":"Quiet","kind":"yes_no","default":true}]}}
        """)
        #expect(ask.form.lasts)
        #expect(ask.form.suggested == ["quiet": .yes(true)])
        #expect(!ask.form.complete(ask.form.suggested))
        #expect(ask.form.complete(["always": .yes(false)]))
        #expect(ask.form.picksLasting(["always": .yes(true)]))
        #expect(!ask.form.picksLasting(["always": .yes(false), "quiet": .yes(true)]))
        let one = try read().form
        #expect(one.picksLasting(["approval_choice": .text("ALLOW_TOOL_ALWAYS")]))
        #expect(!one.picksLasting(["approval_choice": .text("ALLOW_ONCE")]))
    }

    /// The second tap of two doesn't answer the question that took the first one's place.
    @Test func aCardThatHasJustComeUpTakesNoTap() {
        let up = ContinuousClock.now
        #expect(!ServerAsk.takesTaps(up: nil))
        #expect(!ServerAsk.takesTaps(up: up, now: up))
        #expect(!ServerAsk.takesTaps(up: up, now: up + .milliseconds(399)))
        #expect(ServerAsk.takesTaps(up: up, now: up + .milliseconds(400)))
    }

    private func notice(_ id: String, _ text: String) -> Block {
        Block(id: id, itemID: id, kind: .notice(text), version: 0, count: 1)
    }

    @Test func theNoticeGivesItsPlaceToTheCard() throws {
        let ask = try read()
        let waits = notice("a", "Gmail asks before “trash thread”. Answer it on this Mac.")
        let over = notice("b", "Gmail asked before “trash thread” on this Mac.")
        let said = notice("c", "Gmail asked before “trash thread”: Allow once")
        #expect(ServerAskWords.shown([waits, over, said], waiting: ask).map(\.id) == ["c"])
        #expect(ServerAskWords.shown([waits, said], waiting: nil).map(\.id) == ["a", "c"])
    }
}
