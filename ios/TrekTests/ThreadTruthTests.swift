import Foundation
import Testing
@testable import Trek

/// A thread read on the phone says the same as it does on its computer.
@MainActor
struct ThreadTruthTests {
    private func user(_ id: String, _ text: String) -> TItem {
        TItem(id: id, seq: 1, at: 1, body: .user(text: text, images: 0, aside: false))
    }

    private func call(_ id: String, output: String = "") -> TItem {
        TItem(id: id, seq: 1, body: .tool(ToolCall(callId: "call-\(id)", tool: .command, title: "Run", detail: "make deploy", status: .done,
                                                  output: output, added: nil, removed: nil)))
    }

    private func approval(_ id: String, _ state: ApprovalState) -> TItem {
        TItem(id: id, seq: 1, body: .approval(ApprovalRequest(requestId: String(id.dropFirst()), title: "Run a command", detail: "make deploy",
                                                              state: state)))
    }

    private func setUp(serves: [MacFeature]) -> (model: AppModel, backend: RecordingBackend) {
        let backend = RecordingBackend()
        let link = HostLink(paired: PairedMac(address: "10.0.0.2:7420", token: "t", hostName: "W-Desk", hostId: "book",
                                              transport: .tls(.full(String(repeating: "ab", count: 32)))), backend: backend)
        link.connection = .connected
        link.features = Set(serves.map(\.rawValue))
        link.after = { _, _ in }
        let model = AppModel(drafts: DraftStore(url: nil))
        model.allowSharing()
        model.links = [link]
        return (model, backend)
    }

    // MARK: What was answered here

    /// A computer that keeps no answered requests (an older Trek, or one started again since)
    /// sends a page without them: what was allowed here stays where it was asked.
    @Test func whatWasAllowedStaysWhenThePageHasItNot() {
        let s = ThreadStore(id: "book:t", host: "book", summary: nil)
        s.restore(items: [user("i0", "ship it"), approval("r7", .allowed), call("i1"), approval("r8", .pending), user("i2", "and then")],
                  seq: 9, more: false)
        s.applyReply(reset: true, seq: 40, items: [user("i0", "ship it"), call("i1"), user("i2", "and then"), call("i3")], more: false)
        #expect(s.items.map(\.id) == ["i0", "r7", "i1", "i2", "i3"])
        guard case .approval(let a)? = s.item("r7")?.body else { Issue.record("the approval is gone"); return }
        #expect(a.state == .allowed)
        #expect(s.pending.isEmpty, "one closed elsewhere stops asking")
    }

    /// One that keeps them says where they go, once each.
    @Test func whatTheComputerKeptIsNotThereTwice() {
        let s = ThreadStore(id: "book:t", host: "book", summary: nil)
        s.restore(items: [user("i0", "ship it"), approval("r7", .allowed), call("i1")], seq: 9, more: false)
        s.applyReply(reset: true, seq: 40, items: [user("i0", "ship it"), approval("r7", .allowed), call("i1"), call("i2")], more: false)
        #expect(s.items.map(\.id) == ["i0", "r7", "i1", "i2"])
    }

    // MARK: A call cut off, and one whose output is only its end

    private func tool(_ fields: String) throws -> ToolCall {
        let json = """
        {"id": "i4", "seq": 4, "kind": "tool", "call_id": "c1", "tool": "command", "title": "Run", "detail": "make", \(fields)}
        """
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        guard case .tool(let c) = try decoder.decode(TItem.self, from: Data(json.utf8)).body else { throw Unread(text: "not a tool") }
        return c
    }

    @Test func aCallThatWasCutOffDoesNotReadAsFailed() throws {
        #expect(try tool(#""status": "failed", "interrupted": true, "output": """#).mark == .interrupted)
        #expect(try tool(#""status": "failed", "output": """#).mark == .failed)
        // Kept as it was in the phone's own copy.
        let kept = TItem(id: "i4", seq: 4, body: .tool(try tool(#""status": "failed", "interrupted": true, "output": "end", "output_len": 9000"#)))
        let again = try JSONDecoder().decode(TItem.self, from: JSONEncoder().encode(kept))
        #expect(again.body == kept.body)
    }

    @Test func outputThatIsOnlyItsEndSaysSo() throws {
        let end = String(repeating: "x", count: 4096)
        let cut = try tool(#""status": "done", "output": "\#(end)", "output_len": 2097152"#)
        #expect(cut.outputNote(served: true, on: "W-Desk") == "The last \(ToolCall.size(4096)) of \(ToolCall.size(2_097_152)).")
        #expect(cut.hasMoreOutput(served: true))
        let running = try tool(#""status": "running", "output": "\#(end)", "output_len": 2097152"#)
        #expect(!running.hasMoreOutput(served: true), "its end is what's of interest, and moves")
        // An older Mac doesn't say: output as long as a row gets is likely only the end.
        let old = try tool(#""status": "done", "output": "\#(end)""#)
        #expect(old.outputNote(served: false, on: "W-Desk") == "The last \(ToolCall.size(4096)). Update Trek on W-Desk to see the rest here.")
        #expect(!old.hasMoreOutput(served: false))
        #expect(old.outputNote(served: true, on: "W-Desk") == nil, "all of it")
        #expect(try tool(#""status": "done", "output": "ok""#).outputNote(served: false, on: "W-Desk") == nil)
    }

    // MARK: What's asked for

    @Test func theRestAndATurnsDiffAreAskedOfTheThreadsComputer() async throws {
        let (model, backend) = setUp(serves: [.toolOutput, .turnDiff])
        async let output = model.toolOutput("book:t", call: "c1")
        async let diff = model.turnDiff("book:t", item: "c12", path: "src/lib.rs")
        for _ in 0..<200 where backend.sent.count < 2 { try await Task.sleep(for: .milliseconds(5)) }
        let sent = backend.sent.map { (id: $0.id, json: $0.message.json(id: $0.id)) }
        let askedOutput = try #require(sent.first { $0.json["type"] as? String == "tool_output" })
        #expect(askedOutput.json["thread_id"] as? String == "t")
        #expect(askedOutput.json["call_id"] as? String == "c1")
        let askedDiff = try #require(sent.first { $0.json["type"] as? String == "turn_diff" })
        #expect(askedDiff.json["thread_id"] as? String == "t")
        #expect(askedDiff.json["item_id"] as? String == "c12")
        #expect(askedDiff.json["path"] as? String == "src/lib.rs")

        let link = try #require(model.links.first)
        link.reply(askedOutput.id, .toolOutput(re: askedOutput.id, ToolOutput(threadId: "t", callId: "c1", output: "all of it", total: 9)))
        link.reply(askedDiff.id, .error(re: askedDiff.id, code: .notFound, message: "That turn didn't change that file."))
        let (whole, refused) = await (output, diff)
        #expect(try whole.get().output == "all of it")
        #expect(refused == .failure(Unread(text: "That turn didn't change that file.")))
    }

    @Test func outputTooLongToComeWholeSaysSo() {
        let end = ToolOutput(threadId: "t", callId: "c", output: "end", total: 3_000_000)
        #expect(end.note?.hasPrefix("The last ") == true)
        #expect(ToolOutput(threadId: "t", callId: "c", output: "all", total: 3).note == nil)
    }
}
