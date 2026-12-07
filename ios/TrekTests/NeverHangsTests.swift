import Foundation
import Testing
@testable import Trek

/// Nothing the phone waits on while it connects waits for ever: a pairing ends, a search stops
/// spinning and offers Try now (which really looks again), and a page's ask that got no answer
/// says so with Try again. See ios/docs/never-hangs.md.
@MainActor
struct NeverHangsTests {
    // MARK: Fakes

    /// The client's clock, run by hand.
    nonisolated final class ManualTimeline: Timeline {
        nonisolated(unsafe) var t: TimeInterval = 0
        nonisolated(unsafe) private var due: [(at: TimeInterval, seq: Int, work: @MainActor () -> Void)] = []
        nonisolated(unsafe) private var seq = 0

        override func now() -> TimeInterval { t }
        override func after(_ delay: TimeInterval, _ work: @escaping @MainActor () -> Void) {
            seq += 1
            due.append((t + delay, seq, work))
        }

        /// Runs everything due up to `end`, in order, then stops the clock there.
        @MainActor func run(to end: TimeInterval, every step: TimeInterval = 0.25, watch: (TimeInterval) -> Void = { _ in }) {
            while t < end {
                let next = min(end, t + step)
                while let i = due.indices.filter({ due[$0].at <= next }).min(by: { (due[$0].at, due[$0].seq) < (due[$1].at, due[$1].seq) }) {
                    let w = due.remove(at: i)
                    t = max(t, w.at)
                    w.work()
                }
                t = next
                watch(t)
            }
        }
    }

    /// The network: Wi-Fi, reported once.
    final class WiFi: PathWatching {
        var onChange: ((NetworkPath) -> Void)?
        func start() { onChange?(NetworkPath(kind: .wifi)) }
        func cancel() {}
    }

    /// Bonjour that keeps finding the Mac at a new address every 1.5 s: each is dialled, so a
    /// round never runs out of dials by itself.
    final class RestlessFinder: MacBrowsing {
        var onEvent: ((FinderEvent) -> Void)?
        let timeline: Timeline
        private var on = false
        private var n = 0
        init(_ timeline: Timeline) { self.timeline = timeline }
        func start() {
            guard !on else { return }
            on = true
            tick()
        }
        private func tick() {
            timeline.after(1.5) { [weak self] in
                guard let self, self.on else { return }
                self.n += 1
                self.onEvent?(.found("10.0.1.\(self.n):7420"))
                self.tick()
            }
        }
        func resolveAgain() {}
        func cancel() { on = false }
    }

    /// A dial to a Mac that never answers: either the socket never opens, or it opens (TLS and
    /// all) and the Mac never says a word.
    final class DeadLink: MacLink {
        let address: String
        let opens: Bool
        var onOpen: (() -> Void)?
        var onMessage: ((ServerMessage) -> Void)?
        var onClose: ((LinkFailure) -> Void)?
        var fingerprint: String? { nil }
        init(_ address: String, opens: Bool) { self.address = address; self.opens = opens }
        func start(timeout: TimeInterval) { if opens { onOpen?() } }
        func send(_ text: String, done: @escaping @MainActor (Bool) -> Void) { done(true) }
        func close() {}
    }

    private func client(_ auth: TrekClient.Auth, opens: Bool, dials: Counter) -> (TrekClient, ManualTimeline) {
        let timeline = ManualTimeline()
        let c = TrekClient(address: "10.0.0.2:7420", auth: auth, transport: .plain, hostId: "studio", hostName: "Studio")
        c.timeline = timeline
        c.paths = WiFi()
        c.makeFinder = { _ in RestlessFinder(timeline) }
        c.makeLink = { address, _ in dials.n += 1; return DeadLink(address, opens: opens) }
        return (c, timeline)
    }

    final class Counter { var n = 0 }

    private static func spins(_ s: ConnectionState) -> Bool { s == .connecting || s == .idle }

    // MARK: Pairing

    @Test(arguments: [false, true])
    func aPairingThatNeverHearsBackEndsByTheDeadline(socketOpens: Bool) {
        let dials = Counter()
        let (c, timeline) = client(.pair(code: "K7Q2-9XMV", deviceId: "d", deviceName: "Phone"), opens: socketOpens, dials: dials)
        var states: [ConnectionState] = []
        c.onState = { states.append($0) }
        c.start()
        timeline.run(to: TrekClient.pairDeadline + 0.5)
        #expect(states.last == .offline(TrekClient.unreachable), "pairing ended: \(states)")
        #expect(c.stopped, "nothing left dialling")
        #expect(dials.n > 1, "it did try")
    }

    @Test func thePairingScreenSaysWhyAndOffersTryAgain() async throws {
        // A closed port on this device: refused at once.
        let model = AppModel(drafts: DraftStore(url: nil))
        model.pair(address: "127.0.0.1:9", code: "K7Q2-9XMV", transport: .plain)
        #expect(model.pairing)
        let start = Date()
        while model.pairing, Date().timeIntervalSince(start) < TrekClient.pairDeadline + 3 {
            try await Task.sleep(for: .milliseconds(100))
        }
        #expect(!model.pairing, "Pairing… ended")
        #expect(Date().timeIntervalSince(start) <= TrekClient.pairDeadline + 3)
        #expect(model.pairingError?.contains("Couldn't reach that Mac") == true)
        #expect(model.lastPairing?.address == "127.0.0.1:9")
        // Try again pairs again, with the same details; Cancel calls it off without a word.
        model.retryPairing()
        #expect(model.pairing && model.pairingError == nil)
        model.cancelPairing()
        #expect(!model.pairing && model.pairingError == nil)
    }

    @Test func aBlackholedAddressEndsPairingWithinTheDeadline() async throws {
        // 10.255.255.1 drops every packet: the dial neither opens nor is refused.
        let client = TrekClient(address: "10.255.255.1:7420", auth: .pair(code: "K7Q2-9XMV", deviceId: "d", deviceName: "Phone"),
                                transport: .plain)
        var last: ConnectionState = .idle
        client.onState = { last = $0 }
        let start = Date()
        client.start()
        while !client.stopped, last != .offline(TrekClient.unreachable), Date().timeIntervalSince(start) < TrekClient.pairDeadline + 3 {
            try await Task.sleep(for: .milliseconds(200))
        }
        client.stop()
        #expect(last == .offline(TrekClient.unreachable), "ended as: \(last)")
        #expect(Date().timeIntervalSince(start) <= TrekClient.pairDeadline + 3)
    }

    // MARK: A paired Mac that doesn't answer

    @Test(arguments: [false, true])
    func theBannerStopsSpinningByTheDeadlineAndTryNowLooksAgain(socketOpens: Bool) {
        let dials = Counter()
        let (c, timeline) = client(.hello(deviceId: "d", token: "t"), opens: socketOpens, dials: dials)
        var lateSpin: [TimeInterval] = []
        c.start()
        timeline.run(to: ReachStatus.answerDeadline + 15) { t in
            if t >= ReachStatus.answerDeadline, Self.spins(c.state) { lateSpin.append(t) }
        }
        #expect(lateSpin.isEmpty, "still spinning at \(lateSpin.prefix(3))")
        guard case .offline(let why) = c.state else { Issue.record("not offline: \(c.state)"); return }
        #expect(why.contains("didn't answer"))
        #expect(!c.stopped, "it keeps looking")
        // Try now: a fresh search, at once.
        let before = dials.n
        c.reconnect()
        #expect(c.state == .connecting)
        #expect(dials.n > before)
        timeline.run(to: timeline.t + ReachStatus.answerDeadline + 1)
        #expect(!Self.spins(c.state), "and it ends again: \(c.state)")
    }

    @Test func aSearchStillTryingPastTheDeadlineSaysTheMacDidntAnswer() {
        let wifi = NetworkPath(kind: .wifi)
        let early = ReachStatus.searching(ReachFacts(mac: "Studio", path: wifi, bonjourSeen: true, bonjourFound: true, hasLocal: true, elapsed: 2))
        #expect(early.trying)
        let late = ReachStatus.searching(ReachFacts(mac: "Studio", path: wifi, bonjourSeen: true, bonjourFound: true, hasLocal: true,
                                                    elapsed: ReachStatus.answerDeadline))
        #expect(!late.trying)
        #expect(late.text == ReachStatus.notAnswering("Studio"))
        // No path reported at all still stops.
        #expect(!ReachStatus.searching(ReachFacts(mac: "Studio", path: nil, elapsed: 60)).trying)
    }

    // MARK: A page's ask

    @Test func anAskNeverAnsweredOffersTryAgainAndAskingAgainClearsIt() {
        let link = HostLink(paired: PairedMac(address: "10.0.0.2:7420", token: "t", hostName: "Studio", hostId: "studio", transport: .plain),
                            backend: RecordingBackend())
        link.connection = .connected
        var timers: [@MainActor () -> Void] = []
        link.after = { _, work in timers.append(work) }
        for ask in [ClientMessage.settings, .rules, .usage, .basecamp(.today)] {
            guard let kind = HostLink.Ask(ask) else { Issue.record("\(ask) isn't a page's ask"); continue }
            link.request(ask) { _ in }
            #expect(link.unanswered[kind] == nil)
            for t in timers { t() }
            timers = []
            #expect(link.unanswered[kind] == "Studio didn't answer.")
            let id = link.request(ask) { _ in }
            #expect(link.unanswered[kind] == nil, "Try again clears it while it asks")
            link.reply(id, .pong(re: id))
            #expect(link.unanswered[kind] == nil)
        }
    }
}
