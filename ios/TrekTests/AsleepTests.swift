import Foundation
import Testing
@testable import Trek

/// A computer that Windows pauses while it sleeps: the phone says so, and what to do.
@MainActor
struct AsleepTests {
    /// Runs what's due by hand.
    private final class Clock {
        var now: TimeInterval = 800_000_000
        var due: [(at: TimeInterval, work: @MainActor () -> Void)] = []

        @MainActor func pass(_ secs: TimeInterval) {
            now += secs
            while let i = due.firstIndex(where: { $0.at <= now }) { due.remove(at: i).work() }
        }
    }

    private let onBattery = HostPower(pauses: true, onBattery: true)

    private func link(_ power: HostPower?) -> (AppModel, HostLink, Clock) {
        let clock = Clock()
        let link = HostLink(paired: .demoPC, backend: RecordingBackend())
        link.now = { clock.now }
        link.after = { delay, work in clock.due.append((clock.now + delay, work)) }
        link.connection = .connected
        let model = AppModel()
        model.links = [link]
        model.handle(.snapshot(Snapshot(threads: [], projects: [], agents: [], power: power)), from: link)
        return (model, link, clock)
    }

    private func drops(_ link: HostLink) {
        link.connectionDetail = "This Wi-Fi may not let devices see each other. Trying Tailscale…"
        link.connection = .offline("")
    }

    private func returns(_ link: HostLink) {
        link.connection = .connected
        link.backFromSleep()
    }

    @Test func theComputerSaysWhatItsSleepDoes() throws {
        let said = try ServerMessage.decode(Data(#"{"type":"snapshot","threads":[],"projects":[],"agents":[],"power":{"pauses":true,"on_battery":true}}"#.utf8))
        guard case .snapshot(let s) = said else { Issue.record("not a snapshot"); return }
        #expect(s.power == HostPower(pauses: true, onBattery: true))
        let older = try ServerMessage.decode(Data(#"{"type":"snapshot","threads":[],"projects":[],"agents":[]}"#.utf8))
        guard case .snapshot(let s) = older else { Issue.record("not a snapshot"); return }
        #expect(s.power == nil)
        guard case .goingToSleep(nil) = try ServerMessage.decode(Data(#"{"type":"going_to_sleep"}"#.utf8)) else {
            Issue.record("not going_to_sleep"); return
        }
    }

    @Test func oneAsleepOnBatterySaysToPressAKeyOnIt() {
        let (model, link, _) = link(onBattery)
        model.handle(.goingToSleep(onBattery), from: link)
        drops(link)
        #expect(link.connectionText.hasPrefix("Went to sleep at "))
        #expect(link.connectionText.hasSuffix("Windows pauses Trek while it sleeps on battery. Press a key on it to go on."))
        link.connection = .connecting
        #expect(link.connectionText.hasPrefix("Went to sleep at "), "while it's looked for too")
    }

    @Test func aMomentAwakeInTheMiddleOfASleepIsNotBack() {
        let (model, link, clock) = link(onBattery)
        model.handle(.goingToSleep(onBattery), from: link)
        drops(link)
        let asleep = link.connectionText
        returns(link)
        clock.pass(6)
        drops(link)
        clock.pass(60)
        #expect(link.connectionText == asleep)
        // For good now: asked after a moment, and it answered.
        returns(link)
        clock.pass(HostLink.settled)
        clock.pass(10)
        drops(link)
        #expect(link.connectionText.hasPrefix("No answer. If it’s asleep, press a key on it"))
    }

    /// Woken before its connection was gone: it isn't asleep, whatever happens later.
    @Test func oneWhoseConnectionHeldIsAwake() {
        let (model, link, clock) = link(onBattery)
        model.handle(.goingToSleep(onBattery), from: link)
        clock.pass(HostLink.stillHere)
        clock.pass(10)
        drops(link)
        #expect(link.connectionText.hasPrefix("No answer. If it’s asleep, press a key on it"))
    }

    /// Unplugged a moment before: the message says so, whatever the last snapshot said.
    @Test func theMessageItselfSaysItsOnBattery() {
        let (model, link, _) = link(HostPower(pauses: true, onBattery: false))
        model.handle(.goingToSleep(onBattery), from: link)
        drops(link)
        #expect(link.connectionText.hasPrefix("Went to sleep at "))
    }

    /// Somebody picked Sleep on one that's plugged in.
    @Test func pluggedInItSaysNothingOfABattery() {
        let pluggedIn = HostPower(pauses: true, onBattery: false)
        let (model, link, clock) = link(pluggedIn)
        model.handle(.goingToSleep(pluggedIn), from: link)
        drops(link)
        #expect(link.connectionText.hasPrefix("Went to sleep at "))
        #expect(link.connectionText.hasSuffix(". Windows pauses Trek while it sleeps. Press a key on it to go on."))
        returns(link)
        clock.pass(HostLink.settled)
        clock.pass(10)
        drops(link)
        #expect(link.connectionText == "No answer. If it’s asleep, press a key on it: Windows pauses Trek while it sleeps.")
    }

    @Test func oneThatSaysNothingOfItsSleepIsAsItWas() {
        let (model, link, _) = link(nil)
        model.handle(.goingToSleep(nil), from: link)
        drops(link)
        #expect(link.connectionText.hasPrefix("This Wi-Fi may not"))
    }

    @Test func thePairingKeepsWhatItSaid() throws {
        var pc = PairedMac.demoPC
        pc.power = HostPower(pauses: true, onBattery: true)
        let kept = try JSONDecoder().decode(PairedMac.self, from: JSONEncoder().encode(pc))
        #expect(kept.power == pc.power)
    }
}
