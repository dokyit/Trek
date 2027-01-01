import Foundation
import SwiftUI
import Testing
@testable import Trek

/// Waking a computer that's asleep: who is introduced to whom, when its banner offers Wake, and
/// what the banner says from the tap until it answers or doesn't.
@MainActor
struct WakeTests {
    // MARK: Fakes

    /// A computer that keeps what it's sent and answers when the test says.
    final class Computer: Backend {
        var onMessage: ((ServerMessage) -> Void)?
        var onState: ((ConnectionState) -> Void)?
        private(set) var sent: [(message: ClientMessage, id: String?)] = []
        private(set) var dials = 0
        /// How often it was left alone, and looked for as the app came to the front.
        private(set) var rests = 0
        private(set) var looks = 0
        var there = true

        func start() {}
        func wake() { looks += 1 }
        func stop() {}
        func reconnect() { dials += 1; onState?(.connecting) }
        func rest() { rests += 1; onState?(.offline("")) }
        func send(_ message: ClientMessage, id: String?) -> Bool {
            guard there else { return false }
            sent.append((message, id))
            return true
        }

        /// Each `wake_peers` it was sent.
        var introductions: [(peers: [WakePeer], id: String?)] {
            sent.compactMap { if case .wakePeers(let peers) = $0.message { (peers, $0.id) } else { nil } }
        }
        /// Each `wake` it was sent.
        var wakes: [(hostId: String, id: String?)] {
            sent.compactMap { if case .wake(let host) = $0.message { (host, $0.id) } else { nil } }
        }
        /// How often it was told that it's in use.
        var uses: Int { sent.count { if case .inUse = $0.message { true } else { false } } }
        func says(can: [String]) { onMessage?(.wakePeers(re: introductions.last?.id, can: can)) }
        func refuses(_ text: String, code: ErrorCode = .conflict) { onMessage?(.error(re: wakes.last?.id, code: code, message: text)) }
        func acks() { onMessage?(.ack(re: wakes.last?.id, threadId: nil)) }
    }

    private let clock = NeverHangsTests.ManualTimeline()
    private let model = AppModel(drafts: DraftStore(url: nil))

    init() {
        clock.t = 800_000_000
        model.mode = .live
        model.now = { [clock] in clock.now() }
        model.after = { [clock] in clock.after($0, $1) }
    }

    private func run(_ seconds: TimeInterval) { clock.run(to: clock.t + seconds) }

    private func paired(_ id: String, transport: Transport? = nil) -> PairedMac {
        PairedMac(address: "192.168.1.20:7420", token: "token-\(id)", hostName: id.capitalized, hostId: id,
                  transport: transport ?? .tls(.full(String(repeating: "ab", count: 32))),
                  routes: ["100.90.1.2:7420", "192.168.1.20:7420", "10.0.0.9:7420", "studio.local:7420"])
    }

    private func pair(_ id: String, transport: Transport? = nil) -> (link: HostLink, computer: Computer) {
        let computer = Computer()
        return (attach(HostLink(paired: paired(id, transport: transport), backend: computer)), computer)
    }

    private func attach(_ link: HostLink) -> HostLink {
        link.now = { [clock] in clock.now() }
        link.after = { [clock] in clock.after($0, $1) }
        model.attach(link)
        return link
    }

    private func connect(_ link: HostLink, _ computer: Computer, wakes: Bool = true) {
        computer.onMessage?(.welcome(re: "auth", host: HostInfo(id: link.id, name: link.paired.hostName, version: "0.4.85"),
                                     features: wakes ? ["wake"] : []))
        computer.onState?(.connected)
    }

    /// Studio can't be reached, and Laptop, connected, can wake it.
    private func asleep() -> (studio: (link: HostLink, computer: Computer), laptop: (link: HostLink, computer: Computer)) {
        let studio = pair("studio"), laptop = pair("laptop")
        studio.computer.onState?(.offline("Studio isn't answering."))
        connect(laptop.link, laptop.computer)
        run(1.5)
        laptop.computer.says(can: ["studio"])
        return (studio, laptop)
    }

    /// Studio said it's going to sleep and is left alone.
    private func goesToSleep(_ studio: (link: HostLink, computer: Computer)) {
        studio.computer.onMessage?(.goingToSleep(nil))
        run(2.5)
    }

    /// As `asleep`, by Studio's own word.
    private func sleeping() -> (studio: (link: HostLink, computer: Computer), laptop: (link: HostLink, computer: Computer)) {
        let (studio, laptop) = asleep()
        connect(studio.link, studio.computer)
        run(1.5)
        laptop.computer.says(can: ["studio"])
        goesToSleep(studio)
        return (studio, laptop)
    }

    // MARK: The wire

    @Test func theTicketIsTheOneTheComputerWorksOut() {
        #expect(WakePeer.ticket(tokenHash: String(repeating: "0", count: 64))
            == "b2a1207a7e699dc2a1a8720b52792cdf6035d4b31997be6dd3b67df36e45c7fc")
        // From the token: its hash first, as the computer keeps it.
        let hash = Fingerprint.of(Data("token".utf8))
        #expect(WakePeer.ticket(token: "token") == WakePeer.ticket(tokenHash: hash))
    }

    @Test func theMessagesReadAndWriteAsTheProtocolHasThem() throws {
        let peer = WakePeer(id: "studio-id", name: "Studio", fingerprint: "ab", routes: ["192.168.1.20:7420"], ticket: "cd")
        func json(_ m: ClientMessage, _ id: String) throws -> NSDictionary {
            try #require(JSONSerialization.jsonObject(with: m.encoded(id: id)) as? NSDictionary)
        }
        func object(_ text: String) throws -> NSDictionary {
            try #require(JSONSerialization.jsonObject(with: Data(text.utf8)) as? NSDictionary)
        }
        #expect(try json(.wakePeers([peer]), "1") == object(#"{"type":"wake_peers","id":"1","peers":[{"id":"studio-id","name":"Studio","fingerprint":"ab","routes":["192.168.1.20:7420"],"ticket":"cd"}]}"#))
        #expect(try json(.wake(hostId: "studio-id"), "3") == object(#"{"type":"wake","id":"3","host_id":"studio-id"}"#))
        var slept = peer
        slept.asleep = true
        #expect(slept.json["asleep"] as? Bool == true)
        #expect(try json(.inUse, "4") == object(#"{"type":"in_use","id":"4"}"#))
        #expect(!"\(ClientMessage.wakePeers([peer]))".contains("cd"), "the ticket is never logged")
        guard case .wakePeers("1", let can) = try ServerMessage.decode(Data(#"{"type":"wake_peers","re":"1","can":["studio-id"]}"#.utf8)) else {
            Issue.record("not wake_peers"); return
        }
        #expect(can == ["studio-id"])
        guard case .awake = try ServerMessage.decode(Data(#"{"type":"awake"}"#.utf8)) else {
            Issue.record("awake isn't read")
            return
        }
        guard case .goingToSleep = try ServerMessage.decode(Data(#"{"type":"going_to_sleep"}"#.utf8)) else {
            Issue.record("not going_to_sleep"); return
        }
        // What this app never asks for, and what it doesn't know, is still only left out.
        guard case .unknown = try ServerMessage.decode(Data(#"{"type":"wake_info","re":"2","can":"plugged_in"}"#.utf8)) else {
            Issue.record("wake_info isn't the phone's"); return
        }
    }

    @Test func onlyAddressesAnotherComputerCanDialAreGivenTheLocalOnesFirst() {
        let many = ["100.90.1.2:7420", "studio.local:7420", "[fe80::1%en0]:7420", "192.168.1.20:7420", "192.168.1.20:7420"]
            + (1...12).map { "10.0.0.\($0):7420" }
        let routes = WakePeer.routes(many)
        #expect(routes == ["192.168.1.20:7420"] + (1...7).map { "10.0.0.\($0):7420" })
        #expect(WakePeer.routes(["100.90.1.2:7420", "10.0.0.1:7420"]) == ["10.0.0.1:7420", "100.90.1.2:7420"])
    }

    // MARK: Introducing

    @Test func aComputerHearsOfTheOthersOnceItConnects() throws {
        let studio = pair("studio"), laptop = pair("laptop"), plain = pair("plain", transport: .plain), old = pair("old")
        connect(laptop.link, laptop.computer)
        connect(old.link, old.computer, wakes: false)
        #expect(laptop.computer.introductions.isEmpty, "a moment later, not at once")
        run(1.5)
        let peers = try #require(laptop.computer.introductions.first?.peers)
        // Not itself, nor one paired without encryption: it has no certificate to know it by.
        #expect(peers.map(\.id) == ["studio", "old"])
        #expect(peers[0] == WakePeer(id: "studio", name: "Studio", fingerprint: String(repeating: "ab", count: 32),
                                     routes: ["192.168.1.20:7420", "10.0.0.9:7420", "100.90.1.2:7420"],
                                     ticket: WakePeer.ticket(token: "token-studio")))
        #expect(laptop.computer.introductions.count == 1, "both came within the second")
        // One that doesn't serve it, isn't connected, or that anyone could overhear, is sent none.
        #expect(old.computer.introductions.isEmpty && studio.computer.introductions.isEmpty)
        connect(plain.link, plain.computer)
        run(1.5)
        #expect(plain.computer.introductions.isEmpty)
        #expect(laptop.computer.introductions.count == 2, "again, as another connected")
    }

    @Test func itHearsAgainWhenAnotherConnectsOrIsForgotten() {
        let studio = pair("studio"), laptop = pair("laptop"), desk = pair("desk")
        connect(laptop.link, laptop.computer)
        run(1.5)
        laptop.computer.says(can: ["studio", "desk"])
        #expect(laptop.link.canWake == ["studio", "desk"])
        connect(studio.link, studio.computer)
        run(1.5)
        #expect(laptop.computer.introductions.count == 2)
        #expect(studio.computer.introductions.count == 1)
        // An answer to the one before no longer counts.
        laptop.computer.onMessage?(.wakePeers(re: laptop.computer.introductions[0].id, can: []))
        #expect(laptop.link.canWake == ["studio", "desk"])
        model.detach(desk.link)
        run(1.5)
        #expect(laptop.computer.introductions.last?.peers.map(\.id) == ["studio"])
        laptop.computer.says(can: ["studio"])
        // What it said goes with its connection.
        laptop.computer.onState?(.connecting)
        #expect(laptop.link.canWake.isEmpty)
    }

    @Test func theLastOneLeftHearsThatTheOthersAreForgotten() {
        let (studio, laptop) = asleep()
        model.detach(studio.link)
        run(1.5)
        #expect(laptop.computer.introductions.count == 2)
        #expect(laptop.computer.introductions.last?.peers.isEmpty == true, "it may not wake it for this phone any more")
        laptop.computer.says(can: [])
        #expect(laptop.link.canWake.isEmpty)
    }

    // MARK: When Wake shows

    @Test func wakeShowsOnlyWhereItCanBeDone() {
        let (studio, laptop) = asleep()
        #expect(model.wakeAction(studio.link) != nil)
        #expect(studio.link.bannerWords == "Studio isn't answering.", "never said to be asleep")
        #expect(model.wakeAction(laptop.link) == nil, "it's connected")
        // Still looking, refused, or not the computer it was: no.
        for state in [ConnectionState.connecting, .unauthorized("Pair again."), .identityChanged(expected: "a", seen: "b"), .connected] {
            studio.link.connection = state
            #expect(model.wakeAction(studio.link) == nil, "\(state)")
        }
        studio.link.connection = .offline("")
        #expect(model.wakeAction(studio.link) != nil)
        // The one that can isn't there any more, or can't now.
        laptop.computer.says(can: [])
        #expect(model.wakeAction(studio.link) != nil, "an answer nobody waits for says nothing")
        laptop.link.canWake = []
        #expect(model.wakeAction(studio.link) == nil)
        laptop.link.canWake = ["studio"]
        laptop.computer.onState?(.offline(""))
        #expect(model.wakeAction(studio.link) == nil)
    }

    @Test func aComputerThatHasntLetThisPhoneInIsNotOneToWake() {
        let mac = NeverHangsTests.AskingMac(.error(re: "auth", code: .hostError, message: "Open Trek there and choose Review to let it in."))
        let client = TrekClient(address: "10.0.0.2:7420", auth: .hello(deviceId: "d", token: "t"), transport: .plain, hostId: "studio", hostName: "Studio")
        client.timeline = clock
        client.paths = NeverHangsTests.WiFi()
        client.makeFinder = { [clock] _ in NeverHangsTests.RestlessFinder(clock) }
        client.makeLink = { [clock] address, _ in NeverHangsTests.AskingLink(address, mac: mac, timeline: clock) }
        let studio = attach(HostLink(paired: paired("studio"), backend: client)), laptop = pair("laptop")
        connect(laptop.link, laptop.computer)
        run(3)
        laptop.computer.says(can: ["studio"])
        #expect(studio.notLetIn && studio.connection != .connecting)
        #expect(model.wakeAction(studio) == nil)
        #expect(studio.bannerWords.contains("choose Review"))
        // Gone, it can be woken; there again, it isn't being woken any more, and says why itself.
        mac.says = nil
        run(25)
        #expect(!studio.notLetIn && model.wakeAction(studio) != nil, "\(studio.connection)")
        model.wake(studio)
        #expect(studio.bannerWords == "Waking Studio…")
        mac.says = .error(re: "auth", code: .hostError, message: "Open Trek there and choose Review to let it in.")
        run(12)
        #expect(studio.waking == nil && studio.bannerWords.contains("choose Review"), "\(studio.bannerWords)")
        client.stop()
    }

    // MARK: Waking

    @Test func itIsLookedForUntilItAnswers() throws {
        let (studio, laptop) = asleep()
        let wake = try #require(model.wakeAction(studio.link))
        wake()
        #expect(laptop.computer.wakes.map(\.hostId) == ["studio"])
        #expect(studio.link.bannerWords == "Waking Studio…")
        #expect(studio.link.bannerState == .connecting && studio.link.away, "its banner stays, with a spinner")
        #expect(model.wakeAction(studio.link) == nil, "no second Wake meanwhile")
        #expect(studio.computer.dials == 1, "dialled at once")
        laptop.computer.acks()
        run(8.5)
        #expect(studio.computer.dials == 2)
        // The search itself gives up in between: it's still being woken.
        studio.computer.onState?(.offline("Studio didn't answer."))
        #expect(studio.link.bannerWords == "Waking Studio…" && studio.link.bannerState == .connecting)
        run(8)
        #expect(studio.computer.dials == 3)
        #expect(studio.computer.uses == 0)
        connect(studio.link, studio.computer)
        #expect(studio.computer.uses == 1, "it stays up for whoever woke it")
        #expect(studio.link.waking == nil && studio.link.wakeFailed == nil)
        run(120)
        #expect(studio.computer.dials == 3, "nothing more once it's there")
        #expect(studio.link.wakeFailed == nil)
    }

    @Test func afterNinetySecondsItSaysItDidntAnswer() throws {
        let (studio, laptop) = asleep()
        model.wake(studio.link)
        laptop.computer.acks()
        run(89)
        #expect(studio.link.bannerWords == "Waking Studio…")
        #expect(studio.computer.dials == 12, "at once, then every 8 s")
        run(2)
        let words = "Studio didn't answer in 90 seconds. It may be off, not set to wake, or Trek may be closed there."
        #expect(studio.link.bannerWords == words)
        run(30)
        #expect(studio.computer.dials == 12 && studio.link.bannerWords == words)
        // Wake again, or Try now, which goes back to the usual words.
        #expect(studio.link.bannerState == .offline(""))
        #expect(model.wakeAction(studio.link) != nil)
        model.retryNow(studio.link)
        #expect(studio.link.bannerWords == ConnectionState.connecting.label)
        // The first tap's 90 seconds don't end a second one's.
        studio.computer.onState?(.offline(""))
        model.wake(studio.link)
        run(5)
        #expect(studio.link.bannerWords == "Waking Studio…")
    }

    @Test func itSaysAtOnceWhenEveryComputerRefuses() {
        let (studio, laptop) = asleep()
        let desk = pair("desk")
        connect(desk.link, desk.computer)
        run(1.5)
        laptop.computer.says(can: ["studio"])
        desk.computer.says(can: ["studio"])
        model.wake(studio.link)
        desk.computer.refuses("not on its network now")
        #expect(studio.link.bannerWords == "Waking Studio…", "the other may still do it")
        laptop.computer.refuses("Something else.")
        #expect(studio.link.bannerWords == "Couldn't wake Studio: not on its network now.")
        #expect(studio.link.bannerState == .offline(""))
        let dials = studio.computer.dials
        run(100)
        #expect(studio.computer.dials == dials)
        #expect(studio.link.bannerWords == "Couldn't wake Studio: not on its network now.")
        // One that ends its sentence itself gets no second full stop.
        model.wake(studio.link)
        desk.computer.refuses("Too often.", code: .rateLimited)
        laptop.computer.refuses("Something else.")
        #expect(studio.link.bannerWords == "Couldn't wake Studio: Too often.")
    }

    @Test func aComputerThatNeverAnswersIsNotOneThatRefused() {
        let (studio, laptop) = asleep()
        model.wake(studio.link)
        // Its connection goes before it answers: the packet may have left.
        laptop.computer.onState?(.connecting)
        #expect(studio.link.bannerWords == "Waking Studio…")
        run(91)
        #expect(studio.link.wakeFailed?.contains("90 seconds") == true)
    }

    // MARK: Going to sleep

    @Test func itSaysWhenItWentToSleepUntilItsHeardFrom() {
        let (studio, _) = asleep()
        connect(studio.link, studio.computer)
        let at = When.at(ms(clock.t))
        studio.computer.onMessage?(.goingToSleep(nil))
        // On its way out it may still answer a ping.
        run(1)
        studio.computer.onMessage?(.pong(re: nil))
        #expect(studio.link.sleptAt == nil && studio.computer.rests == 0, "it's still there")
        run(1.5)
        #expect(studio.computer.rests == 1, "it's left alone")
        #expect(studio.link.bannerWords == "Went to sleep \(at)" && studio.link.bannerState == .offline(""))
        #expect(model.wakeAction(studio.link) != nil)
        // Looked for now and then, it's no less asleep.
        studio.computer.onState?(.connecting)
        #expect(studio.link.bannerWords == "Went to sleep \(at)" && studio.link.bannerState == .offline("") && studio.link.away)
        #expect(model.wakeAction(studio.link) != nil)
        studio.computer.onState?(.offline("Studio isn't answering."))
        #expect(studio.link.bannerWords == "Went to sleep \(at)")
        #expect(studio.computer.rests == 1 && studio.computer.dials == 0)
        // Whoever is asked to wake it is told, and doesn't dial it meanwhile.
        #expect(studio.link.introduction?.asleep == true)
        #expect(studio.computer.uses == 0, "connecting by itself isn't use")
        model.wake(studio.link)
        #expect(studio.link.bannerWords == "Waking Studio…")
        connect(studio.link, studio.computer)
        #expect(studio.link.sleptAt == nil && studio.link.introduction?.asleep == false)
        // The next time it goes without a word: the usual ones.
        studio.computer.onState?(.offline("Studio isn't answering."))
        #expect(studio.link.bannerWords == "Studio isn't answering.")
    }

    @Test func oneThatTakesItBackIsntLeftAlone() {
        let (studio, _) = asleep()
        connect(studio.link, studio.computer)
        studio.computer.onMessage?(.goingToSleep(nil))
        run(1)
        studio.computer.onMessage?(.awake)
        run(5)
        #expect(studio.computer.rests == 0 && studio.link.connection == .connected)
        studio.computer.onState?(.offline("Studio isn't answering."))
        #expect(studio.link.sleptAt == nil)
    }

    /// Nor does one that pauses, which no connection wakes, or an older one, which never says it's awake.
    @Test(arguments: [true, false])
    func oneThatCantSayItsAwakeIsntLeftAlone(pauses: Bool) {
        let (studio, _) = asleep()
        connect(studio.link, studio.computer, wakes: pauses)
        studio.computer.onMessage?(.goingToSleep(pauses ? HostPower(pauses: true, onBattery: true) : nil))
        run(10)
        studio.computer.onState?(.connecting)
        #expect(studio.computer.rests == 0 && studio.link.sleptAt != nil)
        model.retryNow(studio.link)
        #expect(studio.computer.dials == 1 && studio.link.bannerState == .connecting)
    }

    /// Its connection may go before it's left alone: then it's being looked for again.
    @Test func oneThatWentFirstIsLeftAloneToo() {
        let (studio, _) = asleep()
        connect(studio.link, studio.computer)
        studio.computer.onMessage?(.goingToSleep(nil))
        run(1)
        studio.computer.onState?(.connecting)
        run(1.5)
        #expect(studio.computer.rests == 1 && studio.computer.dials == 0)
        // Asked for meanwhile, it's looked for, which ends by itself only in one that was left alone.
        connect(studio.link, studio.computer)
        studio.computer.onMessage?(.goingToSleep(nil))
        run(1)
        studio.computer.onState?(.connecting)
        model.retryNow(studio.link)
        #expect(studio.computer.rests == 1 && studio.computer.dials == 1)
        run(1.5)
        #expect(studio.computer.rests == 2 && studio.computer.dials == 2)
    }

    /// The phone slept in between, and its timers with it: once its connection proves gone, the
    /// computer is looked for a last time and left alone.
    @Test func heardJustBeforeThisPhoneSleptItIsLeftAloneToo() {
        let (studio, _) = asleep()
        connect(studio.link, studio.computer)
        studio.computer.onMessage?(.goingToSleep(nil))
        clock.t += 600
        run(1)
        #expect(studio.computer.rests == 0, "it may be there still")
        studio.computer.onState?(.connecting)
        run(1)
        #expect(studio.computer.rests == 1 && studio.computer.dials == 1)
        #expect(studio.link.bannerWords.hasPrefix("Went to sleep"))
        // Or its connection ends first.
        connect(studio.link, studio.computer)
        studio.computer.onMessage?(.goingToSleep(nil))
        clock.t += 600
        studio.computer.onState?(.connecting)
        run(5)
        #expect(studio.computer.rests == 2 && studio.computer.dials == 2, "once")
    }

    /// Opening a thread of it is asking for it; it's told that it's in use, so it stays up.
    @Test func openingAThreadLooksForIt() {
        let (studio, _) = sleeping()
        model.subscribe("studio:t")
        #expect(studio.computer.dials == 1)
        connect(studio.link, studio.computer)
        #expect(studio.computer.uses == 1)
        // Back by itself much later, nobody here is using it.
        model.unsubscribe("studio:t")
        goesToSleep(studio)
        model.subscribe("studio:t")
        run(40)
        connect(studio.link, studio.computer)
        #expect(studio.computer.uses == 1)
    }

    @Test func tryNowIsSeenToTry() {
        let (studio, _) = sleeping()
        model.retryNow(studio.link)
        #expect(studio.computer.dials == 1 && studio.link.bannerState == .connecting)
        studio.computer.onState?(.offline("Studio isn't answering."))
        #expect(studio.link.bannerState == .offline("") && studio.link.bannerWords.hasPrefix("Went to sleep"))
        studio.computer.onState?(.connecting)
        #expect(studio.link.bannerState == .offline(""), "the next look is its own")
    }

    /// Only the computer app's short look (`TrekClient.wake`).
    @Test func neitherTheFrontNorPullToRefreshDialsIt() async {
        let (studio, _) = sleeping()
        let looks = studio.computer.looks
        model.foregrounded()
        #expect(studio.computer.looks == looks + 1)
        run(20)
        studio.computer.there = false
        for link in model.links where link.id != "studio" { model.detach(link) }
        await model.refresh()
        #expect(studio.computer.looks == looks + 2 && studio.computer.dials == 0)
    }

    /// The packet wakes it, not a dial, which may do it halfway.
    @Test func wokenItIsDialledOnceThePacketIsOnItsWay() {
        let (studio, laptop) = sleeping()
        model.wake(studio.link)
        run(5)
        #expect(studio.computer.dials == 0 && studio.link.bannerWords == "Waking Studio…")
        laptop.computer.refuses("not on its network now")
        run(30)
        #expect(studio.computer.dials == 0 && studio.link.bannerWords.hasPrefix("Couldn't wake Studio"))
        model.wake(studio.link)
        laptop.computer.acks()
        #expect(studio.computer.dials == 1)
        run(8.5)
        #expect(studio.computer.dials == 2)
        connect(studio.link, studio.computer)
        #expect(studio.computer.uses == 1)
        // One whose word is lost may have sent it.
        goesToSleep(studio)
        model.wake(studio.link)
        laptop.computer.onState?(.offline(""))
        #expect(studio.computer.dials == 3)
    }

    /// As `sleeping`, with Studio over a client of its own, which dials `mac` and still listens to it.
    private func sleepingOverALink(_ mac: LeftAloneTests.Sleeper) -> (studio: HostLink, client: TrekClient, laptop: (link: HostLink, computer: Computer)) {
        let client = TrekClient(address: "10.0.0.2:7420", auth: .hello(deviceId: "d", token: "t"), transport: .plain, hostId: "studio", hostName: "Studio")
        client.timeline = clock
        client.paths = NeverHangsTests.WiFi()
        client.makeFinder = { _ in LeftAloneTests.Finder() }
        client.makeLink = { [clock] address, _ in LeftAloneTests.Link(address, mac: mac, timeline: clock) }
        let studio = attach(HostLink(paired: paired("studio"), backend: client)), laptop = pair("laptop")
        connect(laptop.link, laptop.computer)
        run(1.5)
        laptop.computer.says(can: ["studio"])
        mac.open.first?.onMessage?(.goingToSleep(nil))
        run(2.5)
        return (studio, client, laptop)
    }

    /// It says so on the connection it had. Gone again before it's reached, it isn't said to sleep.
    @Test func oneThatSaysItsAwakeIsntSaidToSleep() throws {
        let mac = LeftAloneTests.Sleeper()
        let (studio, client, _) = sleepingOverALink(mac)
        #expect(studio.sleeps && studio.bannerWords.hasPrefix("Went to sleep"))
        mac.up = false
        try #require(mac.open.first).onMessage?(.awake)
        #expect(studio.sleptAt == nil && !client.resting)
        run(30)
        #expect(mac.dials.count > 1 && studio.connection != .connected)
        #expect(!studio.bannerWords.hasPrefix("Went to sleep"), "\(studio.bannerWords)")
        client.stop()
    }

    /// Nothing else that looks for it by itself comes before the packet: not the app coming to the
    /// front, nor the end of the connection it had.
    @Test(arguments: [true, false])
    func nothingDialsItBeforeThePacketIsOnItsWay(sent: Bool) throws {
        let mac = LeftAloneTests.Sleeper()
        let (studio, client, laptop) = sleepingOverALink(mac)
        run(TrekClient.lookAgain)
        #expect(studio.sleeps && mac.dials.count == 1)
        model.wake(studio)
        model.foregrounded()
        run(1)
        #expect(mac.dials.count == 1, "the app came to the front")
        mac.open.first?.goes(.dropped)
        run(1)
        #expect(mac.dials.count == 1, "its connection ended")
        #expect(studio.bannerWords == "Waking Studio…")
        // Then it's dialled. Refused, it still gets the look it missed: it may be up.
        if sent { laptop.computer.acks() } else { laptop.computer.refuses("not on its network now") }
        run(1)
        #expect(mac.dials.count == 2 && studio.connection == .connected)
        client.stop()
    }

    /// Laptop came to its network since, and its connection here never dropped.
    @Test func oneThatNobodyCanWakeIsIntroducedAgainFromTheFront() {
        let (studio, laptop) = asleep()
        let first = laptop.computer.introductions.count
        laptop.link.canWake = []
        model.foregrounded()
        run(1.5)
        #expect(laptop.computer.introductions.count == first, "not every time")
        run(300)
        model.foregrounded()
        run(1.5)
        #expect(laptop.computer.introductions.count == first + 1)
        laptop.computer.says(can: ["studio"])
        #expect(model.wakeAction(studio.link) != nil)
        run(300)
        model.foregrounded()
        run(1.5)
        #expect(laptop.computer.introductions.count == first + 1, "somebody can")
    }

    @Test func aSleepThatWasCalledOffIsNotSaid() {
        let (studio, _) = asleep()
        connect(studio.link, studio.computer, wakes: false)
        studio.computer.onMessage?(.goingToSleep(nil))
        run(60)
        studio.computer.onMessage?(.pong(re: nil))
        run(600)
        studio.computer.onState?(.offline("Studio isn't answering."))
        #expect(studio.link.sleptAt == nil && studio.link.bannerWords == "Studio isn't answering.")
    }

    /// Windows pauses Trek there until somebody is at it: whoever says it could wake it, Wake isn't offered.
    @Test func oneThatPausesIsNeverOfferedWake() {
        let (studio, laptop) = asleep()
        #expect(model.wakeAction(studio.link) != nil)
        connect(studio.link, studio.computer)
        studio.computer.onMessage?(.goingToSleep(HostPower(pauses: true, onBattery: true)))
        studio.computer.onState?(.offline("Studio isn't answering."))
        run(1.5)
        laptop.computer.says(can: ["studio"])
        #expect(model.wakeAction(studio.link) == nil)
        model.wake(studio.link)
        #expect(laptop.computer.wakes.isEmpty)
        #expect(studio.link.bannerWords.hasPrefix("Went to sleep at "))
        #expect(studio.link.bannerWords.hasSuffix("Press a key on it to go on."))
        // A moment awake in the middle of it isn't back.
        connect(studio.link, studio.computer)
        studio.computer.onMessage?(.pong(re: nil))
        studio.computer.onState?(.offline("Studio isn't answering."))
        #expect(studio.link.bannerWords.hasPrefix("Went to sleep at "))
    }

    /// Its connection may look up for a while after Windows paused it: it would send nothing.
    @Test func oneThatIsPausedWakesNobody() {
        let (studio, laptop) = asleep()
        #expect(model.wakeAction(studio.link) != nil)
        laptop.computer.onMessage?(.goingToSleep(HostPower(pauses: true, onBattery: true)))
        #expect(laptop.link.connection == .connected)
        #expect(model.wakeAction(studio.link) == nil)
    }

    // MARK: A message that waits

    private func ms(_ at: TimeInterval) -> Int64 { Int64((at + Date.timeIntervalBetween1970AndReferenceDate) * 1000) }

    private func row(_ id: String, title: String = "Fix the checkout timeout") -> ThreadSummary {
        ThreadSummary(id: id, title: title, project: nil, agent: AgentRef(key: "claude-code", name: "Claude Code"),
                      model: nil, modelLabel: nil, runState: .idle, needs: nil, section: .inbox, unseen: false, pinned: false,
                      branch: nil, worktree: false, activity: nil, workingSince: nil, updatedAt: 1, additions: 0, deletions: 0)
    }

    private func lists(_ computer: Computer) {
        computer.onMessage?(.snapshot(Snapshot(threads: [row("t")], projects: [], agents: [])))
    }

    /// How many times Send went through, as the composer's own does it.
    private final class Sends { var count = 0 }

    /// A thread on Studio open with words typed, and Studio gone since, a word about sleeping before it or not.
    private func typed(sleeping: Bool = false) -> (studio: (link: HostLink, computer: Computer), laptop: (link: HostLink, computer: Computer), box: ComposerState) {
        let (studio, laptop) = asleep()
        connect(studio.link, studio.computer)
        lists(studio.computer)
        model.subscribe("studio:t")
        let box = model.composer("studio:t")
        box.put("Run the tests again")
        if sleeping { studio.computer.onMessage?(.goingToSleep(nil)) }
        studio.computer.onState?(.connecting)
        studio.computer.onState?(.offline("Studio isn't answering."))
        return (studio, laptop, box)
    }

    private func hold(_ box: ComposerState) -> Sends {
        let sends = Sends()
        model.hold("studio:t") {
            sends.count += 1
            box.cleared(after: box.draft)
        }
        return sends
    }

    @Test func aMessageWaitsForItsComputerAndGoesOnce() throws {
        let (studio, laptop, box) = typed()
        let sends = hold(box)
        #expect(box.held?.stage == .asked && box.draft == "Run the tests again")
        #expect(box.held?.words(studio.link) == .init(title: "Studio isn't answering",
            text: "Offline since \(When.clock(ms(clock.t))). Your message hasn't been sent. It's still in the box."))
        let wake = try #require(model.wakeHeld(studio.link))
        wake()
        #expect(laptop.computer.wakes.map(\.hostId) == ["studio"])
        #expect(box.held?.stage == .waking(since: clock.t))
        #expect(box.held?.words(studio.link).title == "Waking Studio" && model.wakeHeld(studio.link) == nil)
        run(24)
        connect(studio.link, studio.computer)
        #expect(sends.count == 0 && box.held?.stage.isWaking == true, "not before its list has come")
        lists(studio.computer)
        #expect(sends.count == 1 && box.held == nil && box.draft.isEmpty)
        // Its list again, and another connection: never twice.
        lists(studio.computer)
        studio.computer.onState?(.connecting)
        connect(studio.link, studio.computer)
        lists(studio.computer)
        run(120)
        #expect(sends.count == 1)
    }

    @Test func aConnectionThatGoesBeforeItsListComesIsNotTheOne() {
        let (studio, _, box) = typed()
        let sends = hold(box)
        model.wake(studio.link)
        run(20)
        connect(studio.link, studio.computer)
        studio.computer.onState?(.connecting)
        #expect(sends.count == 0 && box.held?.stage.isWaking == true)
        connect(studio.link, studio.computer)
        #expect(sends.count == 0, "the list of the connection before doesn't count")
        lists(studio.computer)
        #expect(sends.count == 1)
    }

    @Test func itIsOnlySaidToSleepWhenItSaidSo() {
        let (studio, _, box) = typed(sleeping: true)
        _ = hold(box)
        #expect(box.held?.words(studio.link) == .init(title: "Studio is asleep",
            text: "It went to sleep \(When.at(ms(clock.t))). Your message hasn't been sent. It's still in the box."))
        // Found gone as the app came back: when it went isn't known, so it isn't said.
        studio.link.sleptAt = nil
        studio.link.offlineSince = nil
        #expect(box.held?.words(studio.link).text == "Your message hasn't been sent. It's still in the box.")
    }

    @Test func whenItWentIsLeftOutIfThisPhoneWasAway() {
        let (studio, _) = asleep()
        connect(studio.link, studio.computer)
        model.foregrounded()
        run(2)
        studio.computer.onState?(.connecting)
        #expect(studio.link.offlineSince == nil)
        connect(studio.link, studio.computer)
        run(60)
        studio.computer.onState?(.connecting)
        #expect(studio.link.offlineSince == ms(clock.t))
    }

    @Test func editedItStays() {
        let (studio, _, box) = typed()
        var sends = hold(box)
        box.draft = "Run the tests again, please"
        #expect(box.held?.stage == .asked, "nothing is on its way yet, so it still says so")
        model.wake(studio.link)
        box.draft = "Run the tests again"
        #expect(box.held == nil, "what was to go isn't what's there")
        connect(studio.link, studio.computer)
        lists(studio.computer)
        #expect(sends.count == 0 && box.draft == "Run the tests again")
        // So are the words of an answer that go ahead of it.
        studio.computer.onState?(.offline(""))
        sends = hold(box)
        model.wake(studio.link)
        box.quotes = [Quote(text: "All 12 tests pass.")]
        #expect(box.held == nil)
        sends = hold(box)
        box.draft = ""
        #expect(box.held == nil)
        sends = hold(box)
        #expect(box.held?.stage.isWaking == true, "they can go alone")
        box.quotes = []
        #expect(box.held == nil)
        box.draft = "Run the tests again"
        connect(studio.link, studio.computer)
        lists(studio.computer)
        #expect(sends.count == 0)
        // A photo added is a change too.
        studio.computer.onState?(.offline(""))
        sends = hold(box)
        model.wake(studio.link)
        box.photos = [PickedPhoto(image: UIImage())]
        #expect(box.held == nil)
        // Sent again while it's being woken, it waits as it is now.
        sends = hold(box)
        #expect(box.held?.stage.isWaking == true)
        connect(studio.link, studio.computer)
        lists(studio.computer)
        #expect(sends.count == 1)
        // Emptied, there's nothing to say.
        studio.computer.onState?(.offline(""))
        box.put("Again")
        _ = hold(box)
        box.draft = " "
        #expect(box.held == nil)
    }

    @Test func cancelledLeftOrForgottenItStays() {
        for way in ["cancelled", "left", "forgotten", "not let in"] {
            let (studio, _, box) = typed()
            let sends = hold(box)
            model.wake(studio.link)
            switch way {
            case "cancelled":
                box.held = nil
                #expect(studio.link.waking != nil, "it may still wake")
            case "left": model.unsubscribe("studio:t")
            case "forgotten": model.detach(studio.link)
            default: studio.computer.onState?(.unauthorized("Pair again."))
            }
            #expect(box.held == nil, "\(way)")
            // Back in the thread, it's its draft and no more.
            if way == "left" { model.subscribe("studio:t") }
            connect(studio.link, studio.computer)
            lists(studio.computer)
            #expect(sends.count == 0 && box.draft == "Run the tests again", "\(way)")
            model.detach(studio.link)
        }
    }

    @Test func onceItDidntAnswerNothingGoesByItself() {
        let (studio, laptop, box) = typed()
        let sends = hold(box)
        model.wake(studio.link)
        run(91)
        #expect(box.held?.stage == .failed(why: nil))
        #expect(box.held?.words(studio.link) == .init(title: "Studio didn't answer", strong: "Nothing was sent.",
            text: "Studio may be off or not set to wake, or Trek may be closed there."))
        #expect(model.wakeHeld(studio.link) != nil, "Try again")
        // Tomorrow.
        run(86_400)
        connect(studio.link, studio.computer)
        lists(studio.computer)
        #expect(sends.count == 0 && box.held == nil && box.draft == "Run the tests again")
        // Try again wakes it and sends; refused, it says why at once.
        studio.computer.onState?(.offline(""))
        let again = hold(box)
        laptop.link.canWake = ["studio"]
        model.wake(studio.link)
        laptop.computer.refuses("not on its network now")
        #expect(box.held?.words(studio.link) == .init(title: "Couldn't wake Studio", strong: "Nothing was sent.", text: "Not on its network now."))
        model.wake(studio.link)
        run(10)
        connect(studio.link, studio.computer)
        lists(studio.computer)
        #expect(again.count == 1)
    }

    /// It's back, and its list never comes.
    @Test func theNinetySecondsEndAlsoOnceItsConnected() {
        let (studio, _, box) = typed()
        let sends = hold(box)
        model.wake(studio.link)
        run(20)
        connect(studio.link, studio.computer)
        run(69)
        #expect(box.held?.stage.isWaking == true)
        run(2)
        #expect(box.held?.stage == .failed(why: nil))
        lists(studio.computer)
        #expect(sends.count == 0 && box.draft == "Run the tests again")
    }

    @Test func theDemoServesNoWaking() {
        #expect(!MockHost.features.contains(MacFeature.wake.rawValue))
    }

    @Test func withNoComputerToWakeItItOnlySaysSo() {
        let (studio, laptop, box) = typed()
        laptop.computer.onState?(.offline(""))
        let sends = hold(box)
        #expect(box.held?.stage == .asked && model.wakeHeld(studio.link) == nil)
        connect(studio.link, studio.computer)
        lists(studio.computer)
        #expect(sends.count == 0 && box.held == nil && box.draft == "Run the tests again", "it was never woken")
        // Not the notice's to say: still looking for the first time, or it refuses this phone.
        studio.computer.onState?(.connecting)
        #expect(!model.canHold("studio:t"))
        studio.computer.onState?(.unauthorized("Pair again."))
        #expect(!model.canHold("studio:t"))
    }

    @Test func wokenFromItsBannerItGoesToo() {
        let (studio, _, box) = typed()
        let sends = hold(box)
        model.wakeAction(studio.link)?()
        #expect(box.held?.stage.isWaking == true)
        connect(studio.link, studio.computer)
        lists(studio.computer)
        #expect(sends.count == 1)
    }

    // MARK: On screen

    private static let shots = ProcessInfo.processInfo.environment["TREK_WAKE_SHOTS"].map { URL(fileURLWithPath: $0) }
    private static let longWords = ["Went to sleep at 3:19 PM", "Waking Studio…",
                                    "Studio didn't answer in 90 seconds. It may be off, not set to wake, or Trek may be closed there."]

    /// The banner keeps to its width at every text size, its buttons' words whole; with
    /// `TEST_RUNNER_TREK_WAKE_SHOTS=<dir>` each state is also kept as a picture.
    @Test func theBannerFitsWithBothButtons() async throws {
        for width in ThreadsHeaderLayoutTests.widths {
            for size in ThreadsHeaderLayoutTests.sizes + [.accessibility5] {
                for words in Self.longWords {
                    for wake in [nil, {}] as [(() -> Void)?] {
                        let banner = ConnectionBanner(state: .offline(""), detail: words, host: "Studio in the garden office", retry: {}, wake: wake)
                        let fits = UIHostingController(rootView: banner.dynamicTypeSize(size))
                            .sizeThatFits(in: CGSize(width: width - 32, height: .greatestFiniteMagnitude))
                        #expect(fits.width <= width - 31.5, "\(fits) at \(Int(width)) pt, \(size)")
                    }
                }
            }
        }
        guard let dir = Self.shots else { return }
        let (studio, laptop) = asleep()
        studio.link.connectionDetail = "Studio isn't answering on this Wi-Fi. Is it awake, with Trek open?"
        laptop.link.paired.platform = "macos"
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        try await shoot("wake", studio.link, dir)
        try await shoot("wake-large", studio.link, dir, size: .xxxLarge)
        try await shoot("wake-largest", studio.link, dir, size: .accessibility5)
        laptop.link.canWake = []
        try await shoot("only-try-now", studio.link, dir)
        laptop.link.canWake = ["studio"]
        model.wake(studio.link)
        try await shoot("waking", studio.link, dir)
        run(91)
        try await shoot("no-answer", studio.link, dir)
        try await shoot("no-answer-largest", studio.link, dir, size: .accessibility5)
        model.retryNow(studio.link)
        studio.link.sleptAt = try today(15, 19)
        studio.computer.onState?(.offline(""))
        try await shoot("slept", studio.link, dir)
    }

    private func today(_ hour: Int, _ minute: Int) throws -> Int64 {
        let at = try #require(Calendar.current.date(bySettingHour: hour, minute: minute, second: 0, of: .now))
        return Int64(at.timeIntervalSince1970 * 1000)
    }

    /// The notice over a thread's composer, in the thread's own screen: every state as a picture.
    @Test func theNoticeOverTheComposer() async throws {
        let (studio, laptop, box) = typed(sleeping: true)
        for size in [DynamicTypeSize.large, .xxxLarge, .accessibility5] {
            for name in ["Studio", "Studio in the garden office"] {
                studio.link.host = HostInfo(id: "studio", name: name, version: "0.4.85")
                for stage in [HeldSend.Stage.asked, .waking(since: clock.t), .failed(why: nil), .failed(why: "not on its network now")] {
                    let fits = [CGFloat(700), 1400].map { (room: CGFloat) -> CGSize in
                        let notice = HeldNotice(held: HeldSend(stage, box) {}, link: studio.link, now: model.now, room: room, wake: {}, tryNow: {}, keep: {})
                        return UIHostingController(rootView: notice.dynamicTypeSize(size)).sizeThatFits(in: CGSize(width: 347, height: room + 200))
                    }
                    #expect(fits[0].width <= 347.5, "\(fits) at \(size), \(stage)")
                    // As tall as its words and buttons, however much room there is.
                    if size < .accessibility1 { #expect(fits[0].height == fits[1].height, "\(fits) for \(name) at \(size), \(stage)") }
                }
            }
        }
        studio.link.host = HostInfo(id: "studio", name: "Studio", version: "0.4.85")
        guard let dir = Self.shots else { return }
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let items = [
            TItem(id: "1", seq: 1, at: try today(14, 51), body: .user(text: "Checkout times out when the bank asks for a code. Find out why and fix it.", images: 0)),
            TItem(id: "2", seq: 2, at: try today(14, 58), body: .assistant(text: "Checkout gave up after 10 seconds, and the bank's check often takes longer. It now waits 60 seconds, and a retry can't charge the card twice.\n\nBoth failed tests still expected the old 10 second limit. I've updated them, but haven't run the tests since.", streaming: false)),
        ]
        studio.computer.onMessage?(.transcript(re: nil, threadId: "t", reset: true, seq: 2, items: items))
        studio.link.sleptAt = try today(15, 19)
        _ = hold(box)
        try await shootThread("composer-asleep", box, dir)
        try await shootThread("composer-largest", box, dir, size: .accessibility5)
        studio.link.sleptAt = nil
        studio.link.offlineSince = try today(15, 19)
        try await shootThread("composer-not-answering", box, dir)
        laptop.link.canWake = []
        try await shootThread("composer-no-waker", box, dir)
        laptop.link.canWake = ["studio"]
        model.wake(studio.link)
        run(24)
        try await shootThread("composer-waking", box, dir)
        try await shootThread("composer-waking-largest", box, dir, size: .accessibility5)
        run(67)
        try await shootThread("composer-no-answer", box, dir)
        try await shootThread("composer-no-answer-largest", box, dir, size: .accessibility5)
        // Kept as a draft: the thread's banner is back, with the words still in the box.
        box.held = nil
        try await shootThread("thread-banner", box, dir)
    }

    private func shootThread(_ name: String, _ box: ComposerState, _ dir: URL, size: DynamicTypeSize = .large) async throws {
        let held = box.held
        try await picture(name, dir) {
            // (Its screen leaving the window lets go of what's held: it's put back for each.)
            NavigationStack { ThreadView(threadID: "studio:t") }.environment(model).dynamicTypeSize(size)
        } before: {
            box.held = held
        }
        box.held = held
    }

    private func shoot(_ name: String, _ link: HostLink, _ dir: URL, size: DynamicTypeSize = .large) async throws {
        try await picture(name, dir, height: size.isAccessibilitySize ? nil : size > .large ? 480 : 330) {
            ScrollView {
                ThreadsHeader(picked: .constant(nil), unreachable: [link])
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity).background(Trek.background).environment(model).dynamicTypeSize(size)
        }
    }

    private func picture(_ name: String, _ dir: URL, height: CGFloat? = nil, @ViewBuilder _ view: () -> some View,
                         before: () -> Void = {}) async throws {
        let scene = try #require(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        for dark in [false, true] {
            let window = UIWindow(windowScene: scene)
            window.overrideUserInterfaceStyle = dark ? .dark : .light
            window.rootViewController = UIHostingController(rootView: view())
            window.isHidden = false
            defer { window.isHidden = true }
            try await Task.sleep(for: .seconds(1))
            before()
            try await Task.sleep(for: .seconds(1))
            let bounds = window.bounds
            let image = UIGraphicsImageRenderer(bounds: CGRect(x: 0, y: 0, width: bounds.width, height: height ?? bounds.height)).image { _ in
                window.drawHierarchy(in: bounds, afterScreenUpdates: true)
            }
            try #require(image.pngData()).write(to: dir.appendingPathComponent("ios-\(name)-\(dark ? "dark" : "light").png"))
        }
    }
}
