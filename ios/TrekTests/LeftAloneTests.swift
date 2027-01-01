import Foundation
import Testing
@testable import Trek

/// A computer that said it's going to sleep isn't dialled: on some networks that alone wakes it
/// halfway, and then it can't be woken for good. As the computer app does (crates/trek-remote/src/client.rs).
@MainActor
struct LeftAloneTests {
    // MARK: Fakes

    final class Sleeper {
        var up = true
        /// How long it takes to answer `hello`; nil when it never does.
        var answers: TimeInterval? = 0.1
        var says: ServerMessage = .welcome(re: "auth", host: HostInfo(id: "studio", name: "Studio", version: "0.4.85"), features: ["wake"])
        var dials: [TimeInterval] = []
        var links: [Link] = []
        var open: [Link] { links.filter { $0.isOpen && !$0.closed } }
    }

    final class Link: MacLink {
        let address: String
        let mac: Sleeper
        let timeline: Timeline
        var isOpen = false, closed = false
        var sent: [String] = []
        var onOpen: (() -> Void)?
        var onMessage: ((ServerMessage) -> Void)?
        var onClose: ((LinkFailure) -> Void)?
        var fingerprint: String? { nil }
        init(_ address: String, mac: Sleeper, timeline: Timeline) { (self.address, self.mac, self.timeline) = (address, mac, timeline) }
        func start(timeout: TimeInterval) {
            mac.dials.append(timeline.now())
            mac.links.append(self)
            timeline.after(0.1) { [weak self] in
                guard let self, !self.closed else { return }
                if self.mac.up { self.isOpen = true; self.onOpen?() } else { self.goes(.unreachable) }
            }
        }
        func send(_ text: String, done: @escaping @MainActor (Bool) -> Void) {
            sent.append(text)
            done(true)
            guard text.contains("hello") || text.contains("\"pair\""), let wait = mac.answers else { return }
            timeline.after(wait) { [weak self] in
                guard let self, !self.closed else { return }
                self.onMessage?(self.mac.says)
                if case .error = self.mac.says { self.goes(.dropped) }
            }
        }
        func close() { closed = true }
        func goes(_ why: LinkFailure) { closed = true; onClose?(why) }
    }

    /// Bonjour that goes on seeing it, as a half-awake Mac does.
    final class Finder: MacBrowsing {
        var onEvent: ((FinderEvent) -> Void)?
        func start() { onEvent?(.found("10.0.0.2:7420")) }
        func resolveAgain() { onEvent?(.found("10.0.0.2:7420")) }
        func cancel() {}
    }

    private let timeline = NeverHangsTests.ManualTimeline()
    private let mac = Sleeper()
    private let wifi = NeverHangsTests.WiFi()
    private let client = TrekClient(address: "10.0.0.2:7420", auth: .hello(deviceId: "d", token: "t"), transport: .plain, hostId: "studio", hostName: "Studio")

    init() {
        client.timeline = timeline
        client.paths = wifi
        client.makeFinder = { _ in Finder() }
        client.makeLink = { [mac, timeline] address, _ in Link(address, mac: mac, timeline: timeline) }
        client.start()
        run(1)
    }

    private func run(_ seconds: TimeInterval) { timeline.run(to: timeline.t + seconds, every: 0.05) }
    private var offline: Bool { if case .offline = client.state { true } else { false } }

    /// It rests, and its connection is gone.
    private func restsUnconnected() {
        client.rest()
        mac.up = false
        mac.open.first?.goes(.dropped)
        run(25)
    }

    // MARK: Tests

    /// Paired a moment ago: the time a pairing may take isn't what ends the connection it became.
    @Test func oneThatSleepsJustAfterPairingIsLeftAloneToo() {
        let new = TrekClient(address: "10.0.0.2:7420", auth: .pair(code: "K7Q2-9XMV", deviceId: "d", deviceName: "Phone"), transport: .plain)
        new.timeline = timeline
        new.paths = wifi
        new.makeFinder = { _ in Finder() }
        new.makeLink = { [mac, timeline] address, _ in Link(address, mac: mac, timeline: timeline) }
        mac.says = .paired(re: nil, token: "t", host: HostInfo(id: "studio", name: "Studio", version: "0.4.85"), features: ["wake"])
        new.start()
        run(1)
        #expect(new.state == .connected)
        new.rest()
        run(TrekClient.pairDeadline + 1)
        #expect(new.resting)
        mac.says = .welcome(re: "auth", host: HostInfo(id: "studio", name: "Studio", version: "0.4.85"), features: ["wake"])
        new.rouse(for: TrekClient.lookFor)
        run(1)
        #expect(new.state == .connected)
    }

    @Test func itIsntDialledWhateverThePhoneDoes() throws {
        #expect(client.state == .connected && mac.dials.count == 1)
        let link = try #require(mac.open.first)
        let sent = link.sent.count
        client.rest()
        #expect(offline && !client.authenticated)
        for _ in 0 ..< 40 {
            run(60)
            // What it says in a half-wake isn't its word that it's awake.
            link.onMessage?(.pong(re: nil))
            link.onMessage?(.goingToSleep(nil))
            wifi.onChange?(NetworkPath(kind: client.path?.kind == .wifi ? .cellular : .wifi))
            client.hostId = "studio"
            client.wake()
        }
        #expect(mac.dials.count == 1 && offline)
        #expect(link.sent.count == sent && !link.closed, "nothing is sent there either, and it's listened to")
        link.onMessage?(.awake)
        run(1)
        #expect(mac.dials.count == 2 && client.state == .connected && link.closed)
        client.stop()
    }

    @Test func whenItCantSayItIsLookedForOnceNowAndThen() {
        client.rest()
        mac.up = false
        mac.open.first?.goes(.dropped)
        let gone = timeline.t
        run(25)
        #expect(mac.dials.count > 1, "its connection went: it may be up")
        #expect(mac.dials.allSatisfy { $0 < gone + TrekClient.lookFor })
        #expect(client.resting && offline)
        let looked = mac.dials.count
        for _ in 0 ..< 5 { client.wake(); run(50) }
        #expect(mac.dials.count == looked, "just looked")
        run(60)
        client.wake()
        let again = timeline.t
        run(60)
        #expect(mac.dials.count > looked && mac.dials.allSatisfy { $0 < again + TrekClient.lookFor })
        #expect(client.resting)
        client.stop()
    }

    @Test func aConnectionThatHasSaidNothingForLongIsNotTrusted() {
        client.rest()
        run(200)
        client.wake()
        run(1)
        #expect(mac.dials.count == 1)
        run(100)
        client.wake()
        run(1)
        #expect(mac.dials.count == 2 && client.state == .connected)
        client.stop()
    }

    @Test func wantedItIsLookedForAndThenLeftAloneAgain() {
        restsUnconnected()
        run(30)
        let before = mac.dials.count, at = timeline.t
        client.rouse(for: 20)
        #expect(client.state == .connecting)
        // Another network meanwhile is no reason to go on for longer.
        run(18)
        wifi.onChange?(NetworkPath(kind: .cellular))
        run(200)
        let since = mac.dials.dropFirst(before)
        #expect(since.count > 2 && since.allSatisfy { $0 < at + 20 }, "\(since.map { $0 - at })")
        #expect(client.resting && offline)
        // Up, it's there at once.
        mac.up = true
        client.rouse(for: 20)
        run(1)
        #expect(client.state == .connected && !client.resting)
        run(300)
        #expect(client.state == .connected, "the end of the look is not its end")
        client.stop()
    }

    @Test func oneThatOpenedInTimeMaySayWhoItIs() {
        restsUnconnected()
        run(30)
        mac.up = true
        mac.answers = 3
        client.rouse(for: 1)
        run(2)
        #expect(client.asking, "it's still being asked")
        run(2)
        #expect(client.state == .connected)
        // One that never does is left alone.
        client.rest()
        mac.answers = nil
        mac.open.first?.goes(.dropped)
        client.rouse(for: 1)
        run(20)
        #expect(client.resting && !client.asking && mac.open.isEmpty)
        let dials = mac.dials.count
        run(200)
        #expect(mac.dials.count == dials)
        client.stop()
    }

    @Test func oneThatWontLetThePhoneInIsAwake() {
        restsUnconnected()
        run(30)
        mac.up = true
        mac.says = .error(re: "auth", code: .hostError, message: "Open Trek there and choose Review to let it in.")
        client.rouse(for: 20)
        run(60)
        #expect(client.notLetIn && !client.resting, "it goes on asking")
        mac.says = Sleeper().says
        run(15)
        #expect(client.state == .connected)
        client.stop()
    }

    @Test func stoppedItKeepsNothingOpen() {
        client.rest()
        client.stop()
        #expect(mac.open.isEmpty && !client.resting)
        run(600)
        #expect(mac.dials.count == 1)
    }
}
