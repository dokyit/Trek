import Foundation
import Network
import Synchronization
import Testing
@testable import Trek

/// A very long thread and a Mac whose answers have no bound: the phone gets the thread's newest
/// messages, with what it had still there, and stays connected.
@MainActor @Suite(.serialized)
struct LongThreadCatchUpTests {
    // MARK: A Mac whose answers have no bound

    /// A server on this device that speaks the protocol: a `subscribe` after a seq gets every item
    /// since, however many; one without gets the last `limit`.
    private nonisolated final class UnboundedMac: Sendable {
        struct Heard { var connections = 0; var subscribes: [Int64?] = []; var largest = 0 }
        private let listener: NWListener
        private let state = Mutex(Heard())
        /// Each item's output, in bytes.
        private let bytes: Int
        static let count = 13_000
        static let seq: Int64 = 50_000
        var heard: Heard { state.withLock { $0 } }

        init(bytes: Int = 1_500) throws {
            self.bytes = bytes
            let params = NWParameters.tcp
            let ws = NWProtocolWebSocket.Options()
            ws.autoReplyPing = true
            params.defaultProtocolStack.applicationProtocols.insert(ws, at: 0)
            params.requiredInterfaceType = .loopback
            listener = try NWListener(using: params, on: .any)
            listener.newConnectionHandler = { [weak self] c in
                c.start(queue: .global())
                self?.read(c)
            }
            listener.start(queue: .global())
        }

        func address() async throws -> String {
            for _ in 0 ..< 200 {
                if let port = listener.port, port != .any { return "127.0.0.1:\(port.rawValue)" }
                try await Task.sleep(for: .milliseconds(50))
            }
            return try #require(nil)
        }

        func stop() { listener.cancel() }

        static func item(_ n: Int, seq: Int64, bytes: Int) -> [String: Any] {
            ["id": "i\(n)", "seq": seq, "at": NSNull(), "kind": "tool", "call_id": "call-\(n)", "tool": "command", "title": "Run command",
             "detail": "cargo test -p parser", "status": "done", "output": String(repeating: "ok ", count: bytes / 3)]
        }

        private func read(_ c: NWConnection) {
            c.receiveMessage { [weak self] data, _, _, error in
                guard let self, error == nil, let data, !data.isEmpty else { return c.cancel() }
                if let ask = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] { self.answer(ask, on: c) }
                self.read(c)
            }
        }

        private func answer(_ ask: [String: Any], on c: NWConnection) {
            let re = ask["id"] ?? NSNull()
            switch ask["type"] as? String {
            case "hello":
                state.withLock { $0.connections += 1 }
                send(["type": "welcome", "re": re, "protocol": 1, "host": ["id": "desk", "name": "W-Desk", "version": "0"]], on: c)
                send(["type": "snapshot", "threads": [], "projects": [], "agents": []], on: c)
            case "subscribe":
                let after = (ask["after_seq"] as? NSNumber)?.int64Value
                state.withLock { $0.subscribes.append(after) }
                let n = after == nil ? (ask["limit"] as? Int ?? Self.count) : after == Self.seq ? 0 : Self.count
                let items = (Self.count - n ..< Self.count).map { Self.item($0, seq: Self.seq, bytes: bytes) }
                send(["type": "transcript", "re": re, "thread_id": "days", "reset": after == nil, "seq": Self.seq, "items": items,
                      "more": after == nil], on: c)
            case "transcript_before":
                let end = Int((ask["before"] as? String ?? "i0").dropFirst()) ?? 0
                let start = max(0, end - (ask["limit"] as? Int ?? 200))
                send(["type": "transcript_page", "re": re, "thread_id": "days", "more": start > 0,
                      "items": (start ..< end).map { Self.item($0, seq: Self.seq, bytes: bytes) }], on: c)
            case "ping":
                send(["type": "pong", "re": re], on: c)
            default:
                break
            }
        }

        private func send(_ message: [String: Any], on c: NWConnection) {
            guard let data = try? JSONSerialization.data(withJSONObject: message) else { return }
            state.withLock { $0.largest = max($0.largest, data.count) }
            let frame = NWConnection.ContentContext(identifier: "text", metadata: [NWProtocolWebSocket.Metadata(opcode: .text)])
            c.send(content: data, contentContext: frame, isComplete: true, completion: .idempotent)
        }
    }

    /// What the phone has of the thread: its items up to `end`, as read before it went away.
    private static func had(upTo end: Int) -> [TItem] {
        (end - 200 ..< end).map { n in
            TItem(id: "i\(n)", seq: 40_000, body: .tool(ToolCall(callId: "call-\(n)", tool: .command, title: "Run command", detail: "cargo test -p parser",
                                                                status: .done, output: "ok")))
        }
    }

    private func open(_ mac: UnboundedMac, upTo end: Int, reading: Bool) async throws -> (AppModel, ThreadStore) {
        let model = AppModel(drafts: DraftStore(url: nil))
        let paired = PairedMac(address: try await mac.address(), token: "t", hostName: "W-Desk", hostId: "desk-\(UUID().uuidString)", transport: .plain)
        let tid = "\(paired.hostId):days"
        let was = UserDefaults.standard.object(forKey: "demoMode")
        defer { UserDefaults.standard.set(was, forKey: "demoMode") }
        model.startLive(paired)
        #expect(model.links.last?.qualified("days") == tid)
        let store = model.store(tid)
        store.restore(items: Self.had(upTo: end), seq: 40_000, more: true)
        if reading { store.place = ReaderPlace(row: "i\(end - 150)", says: "", y: 0, width: 393) }
        model.subscribe(tid)
        return (model, store)
    }

    @Test(arguments: [false, true])
    func aThreadWithMoreNewThanOneMessageHoldsCatchesUpAndStaysConnected(reading: Bool) async throws {
        let mac = try UnboundedMac()
        defer { mac.stop() }
        let (model, store) = try await open(mac, upTo: UnboundedMac.count - 100, reading: reading)
        let newest = "i\(UnboundedMac.count - 1)"
        var lost = 0
        for _ in 0 ..< 200 where store.items.last?.id != newest {
            // What was there stays on the screen all along.
            if store.items.count < (reading ? 200 : 1) { lost += 1 }
            try await Task.sleep(for: .milliseconds(50))
        }
        let heard = mac.heard
        print("largest answer \(heard.largest) bytes, \(heard.connections) connections, asked after \(heard.subscribes)")
        #expect(heard.largest > 16 << 20, "the answer that ends the connection")
        #expect(store.items.last?.id == newest, "after \(heard.connections) connections, asked after \(heard.subscribes)")
        #expect(heard.subscribes == [40_000, nil] && heard.connections == 2, "\(heard.connections) connections, asked after \(heard.subscribes)")
        #expect(lost == 0)
        if reading {
            // What they read is still there, above the newest, and they're where they were.
            #expect(store.items.contains { $0.id == "i\(UnboundedMac.count - 250)" })
            #expect(store.place?.row == "i\(UnboundedMac.count - 250)")
        } else {
            // At the thread's end: the newest page, with what's before it a scroll away.
            #expect(store.more)
        }
        // And it stays.
        try await Task.sleep(for: .seconds(2))
        #expect(mac.heard.connections == heard.connections && model.links.last?.connection == .connected)
        model.links.last?.backend.stop()
    }

    @Test func anAnswerThatFitsIsStillOnlyWhatsNew() async throws {
        let mac = try UnboundedMac(bytes: 300)
        defer { mac.stop() }
        let (model, store) = try await open(mac, upTo: UnboundedMac.count - 100, reading: false)
        for _ in 0 ..< 200 where store.items.last?.id != "i\(UnboundedMac.count - 1)" { try await Task.sleep(for: .milliseconds(50)) }
        #expect(store.items.last?.id == "i\(UnboundedMac.count - 1)")
        #expect(mac.heard.subscribes == [40_000] && mac.heard.connections == 1)
        model.links.last?.backend.stop()
    }

    // MARK: A connection that ends right after the welcome

    /// A Mac that says welcome, then ends the connection `after` seconds later.
    private final class BriefLink: MacLink {
        let address: String
        let timeline: Timeline
        let lasts: TimeInterval
        var onOpen: (() -> Void)?
        var onMessage: ((ServerMessage) -> Void)?
        var onClose: ((LinkFailure) -> Void)?
        var fingerprint: String? { nil }
        init(_ address: String, timeline: Timeline, lasts: TimeInterval) { self.address = address; self.timeline = timeline; self.lasts = lasts }
        func start(timeout: TimeInterval) { timeline.after(0.05) { [weak self] in self?.onOpen?() } }
        func send(_ text: String, done: @escaping @MainActor (Bool) -> Void) {
            done(true)
            guard text.contains("hello") else { return }
            timeline.after(0.05) { [weak self] in
                guard let self else { return }
                self.onMessage?(.welcome(re: "auth", host: HostInfo(id: "desk", name: "W-Desk", version: "0"), features: []))
                self.timeline.after(self.lasts) { [weak self] in self?.onClose?(.dropped) }
            }
        }
        func close() {}
    }

    /// Bonjour that sees the Mac again the moment it's asked to look.
    private final class EagerFinder: MacBrowsing {
        var onEvent: ((FinderEvent) -> Void)?
        func start() { onEvent?(.found("10.0.0.2:7420")) }
        func resolveAgain() {}
        func cancel() {}
    }

    /// `reconnecting`: when it's told to look again now, as Wake does.
    private func welcomes(lasting: TimeInterval, over seconds: TimeInterval, reconnecting: TimeInterval? = nil) -> [TimeInterval] {
        let timeline = NeverHangsTests.ManualTimeline()
        let c = TrekClient(address: "10.0.0.2:7420", auth: .hello(deviceId: "d", token: "t"), transport: .plain, hostId: "desk", hostName: "W-Desk")
        c.timeline = timeline
        c.paths = NeverHangsTests.WiFi()
        c.makeFinder = { _ in EagerFinder() }
        c.makeLink = { address, _ in BriefLink(address, timeline: timeline, lasts: lasting) }
        var at: [TimeInterval] = []
        c.onState = { if $0 == .connected { at.append(timeline.t) } }
        c.start()
        if let reconnecting {
            timeline.run(to: reconnecting)
            c.reconnect()
        }
        timeline.run(to: seconds)
        c.stop()
        return at
    }

    @Test func aConnectionThatKeepsEndingRightAfterTheWelcomeIsMadeLessAndLessOften() {
        let at = welcomes(lasting: 0.2, over: 60)
        print("welcomed \(at.count) times in a minute: \(at)")
        #expect(at.count >= 5 && at.count <= 12, "\(at.count) in a minute")
        #expect(at[1] - at[0] < 1.5, "the first time it's made again at once")
        #expect(at[at.count - 1] - at[at.count - 2] > 8)
    }

    @Test func aComputerBeingWokenIsDialledAtOnceHoweverShortItsConnectionsWere() throws {
        // A moment after the last of several short ones ended, with a long wait ahead.
        let before = welcomes(lasting: 0.2, over: 60)
        let woken = before[before.count - 2] + 1
        #expect(before[before.count - 1] - woken > 5)
        let after = welcomes(lasting: 0.2, over: woken + 20, reconnecting: woken).filter { $0 > woken }
        #expect(try #require(after.first) - woken < 0.5)
        // The waits grow again: it isn't a loop.
        #expect(after.count >= 3 && after.count <= 7, "\(after.count) in 20 seconds")
    }

    @Test func aConnectionThatWorkedIsMadeAgainAtOnce() {
        let at = welcomes(lasting: 30, over: 200)
        #expect(at.count >= 6)
        for (a, b) in zip(at, at.dropFirst()) { #expect(b - a < 32) }
    }
}
