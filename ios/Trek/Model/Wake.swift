import CryptoKit
import Foundation
import Network

// Waking a computer that's asleep (feature `wake`; crates/trek-remote/src/protocol/wake.rs). iOS
// doesn't let an app send the packet that wakes one, so the phone asks another computer it's paired
// with, awake on that one's network. It introduces its computers to each other while they're awake
// (`wake_peers`), and a computer answers with those it could wake now.

/// A computer this phone is paired with, as it's introduced to another.
nonisolated struct WakePeer: Equatable, CustomStringConvertible, CustomDebugStringConvertible {
    /// The most computers one `wake_peers` introduces, and the most routes for each.
    static let most = 16
    static let mostRoutes = 8

    var id: String
    var name: String
    /// The SHA-256 of its certificate, 64 hex characters.
    var fingerprint: String
    var routes: [String]
    /// What shows it that this phone is paired with it. A secret: never logged.
    var ticket: String
    /// It said it was going to sleep, and hasn't been heard from since: the other leaves it alone.
    var asleep = false

    var json: [String: Any] {
        var o: [String: Any] = ["id": id, "name": name, "fingerprint": fingerprint, "routes": routes, "ticket": ticket]
        if asleep { o["asleep"] = true }
        return o
    }

    var description: String { "WakePeer(\(id))" }
    var debugDescription: String { description }

    /// The ticket for the computer that gave this phone `token`: it can work it out from the hash
    /// of the token it keeps, and nobody can get the token back from it.
    static func ticket(token: String) -> String { ticket(tokenHash: hex(token)) }
    static func ticket(tokenHash: String) -> String { hex("trek-wake:" + tokenHash) }

    private static func hex(_ text: String) -> String {
        SHA256.hash(data: Data(text.utf8)).map { String(format: "%02x", $0) }.joined()
    }

    /// The addresses worth trying from another computer: `ip:port` ones, those on a local network
    /// first (it's looked for only there).
    static func routes(_ all: [String]) -> [String] {
        var seen = Set<String>()
        let plain = all.filter { a in
            let parts = a.split(separator: ":", omittingEmptySubsequences: false)
            return parts.count == 2 && IPv4Address(String(parts[0])) != nil && UInt16(parts[1]) != nil && seen.insert(a).inserted
        }
        return Array((plain.filter(Address.isLocal) + plain.filter { !Address.isLocal($0) }).prefix(mostRoutes))
    }
}

extension HostLink {
    /// This computer as it's introduced to another; nil without its whole certificate fingerprint
    /// (an unencrypted pairing): the other has no way to know it's this one.
    var introduction: WakePeer? {
        guard !isPhone, case .tls(.full(let fingerprint)) = transport, !paired.token.isEmpty else { return nil }
        // Where it's known to answer now; its record is from when the app started.
        let client = backend as? TrekClient
        let routes = client.map { [$0.address] + $0.routes + $0.known } ?? [paired.address] + paired.routes + paired.known
        return WakePeer(id: id, name: name, fingerprint: fingerprint, routes: WakePeer.routes(routes),
                        ticket: WakePeer.ticket(token: paired.token), asleep: sleptAt != nil && connection != .connected)
    }

    /// How long after "going to sleep" a computer may still be heard from before it slept: a word
    /// later than this means it didn't.
    static let sleepsWithin: TimeInterval = 30

    /// How long it's wanted for, after somebody opened a thread of it or looked for it.
    static let wantedFor: TimeInterval = 30

    /// It said it sleeps, and is left alone since. Not one that pauses, which no connection wakes.
    var sleeps: Bool { sleptAt != nil && !pauses && serves(.wake) && connection != .connected }

    /// Something came from it: it isn't asleep.
    func heard(_ message: ServerMessage) {
        // One that pauses may say something from the middle of its sleep (`Asleep`).
        if sleptAt != nil, !pauses { sleptAt = nil }
        if case .goingToSleep = message {
            sleepSaid = now()
            wanted = nil
        } else if case .awake = message {
            sleepSaid = nil
        } else if let said = sleepSaid, now() - said > Self.sleepsWithin {
            sleepSaid = nil
        }
    }

    /// Its connection moved from `was`, for what's said of waking it and of its sleep.
    /// `watched`: the app was in front as it moved.
    func wakeMoved(from was: ConnectionState, watched: Bool = true) {
        switch connection {
        case .connected, .unauthorized, .identityChanged:
            // It was woken for somebody here: it stays up for them. A connection alone doesn't say so.
            let asked = waking != nil || wanted.map { now() - $0 < Self.wantedFor } == true
            if connection == .connected, asked, serves(.wake) { request(.inUse) }
            answered()
        case .idle, .connecting, .offline:
            // It answered, though it won't let this phone in yet.
            if notLetIn { answered() } else if case .offline = connection { (lost, trying) = (true, false) }
            guard was == .connected else { return }
            // Found gone as the app came back to the front, it may have gone long before.
            if watched, wokeAt.map({ now() - $0 > Self.holdFor }) ?? true { offlineSince = Self.ms(now()) }
            canWake = []
            introduced += 1
            if let said = sleepSaid, !pauses { sleptAt = Self.ms(said) }
            sleepSaid = nil
        }
    }

    /// It's there: nothing is left to say of waking it.
    private func answered() {
        waking = nil
        wakingSince = nil
        wanted = nil
        (lost, trying) = (false, false)
        offlineSince = nil
        wakeFailed = nil
        if !pauses { sleptAt = nil }
        sleepSaid = nil
    }

    static func ms(_ at: TimeInterval) -> Int64 { Int64((at + Date.timeIntervalBetween1970AndReferenceDate) * 1000) }

    /// Its connection as its banner shows it: being woken it's being looked for, however the search
    /// stands; and once waking it has failed, or while it sleeps, it can't be reached (that it's
    /// looked for now and then doesn't show).
    var bannerState: ConnectionState {
        switch connection {
        case .connecting, .offline:
            waking != nil ? .connecting : wakeFailed != nil || (sleeps && !trying) ? .offline("") : connection
        case .idle, .connected, .unauthorized, .identityChanged: connection
        }
    }

    /// The banner's words.
    var bannerWords: String { wakeWords ?? connectionText }
    /// The banner sends the user to iOS Settings.
    var bannerOpensSettings: Bool { detailOpensSettings && wakeWords == nil }

    private var wakeWords: String? {
        guard !notLetIn else { return nil }
        switch connection {
        case .idle, .connected, .unauthorized, .identityChanged: return nil
        case .connecting, .offline:
            if waking != nil { return "Waking \(name)…" }
            return wakeFailed ?? (pauses ? nil : sleptAt).map { "Went to sleep \(When.at($0))" }
        }
    }
}

extension AppModel {
    /// How long a computer has to answer once Wake was tapped, and how often it's dialled meanwhile.
    static let wakeFor: TimeInterval = 90
    static let wakeRedial: TimeInterval = 8
    /// The computers are introduced to each other this long after the last of them came or went.
    static let introduceAfter: TimeInterval = 1
    /// One that nobody can wake is introduced again as the app comes to the front, this long after the
    /// last time: another computer may have come to its network since.
    static let introduceAgainAfter: TimeInterval = 300
    /// A computer that says it's going to sleep is left alone this long after: what it had under way
    /// still comes.
    static let leaveAfter: TimeInterval = 2

    // MARK: Introducing

    /// A computer connected, was paired or was forgotten: those that can wake others hear who this
    /// phone's computers are now.
    func introduceSoon() {
        introductions += 1
        let n = introductions
        after(Self.introduceAfter) { [weak self] in
            guard let self, self.introductions == n else { return }
            self.introduce()
        }
    }

    /// The app came back to the front.
    func introduceAgain() {
        if let introducedAt, now() - introducedAt < Self.introduceAgainAfter { return }
        let others = links.filter { $0.connection == .connected && $0.serves(.wake) }
        let nobody = links.contains { link in
            link.introduction != nil && !link.pauses && wakers(of: link).isEmpty && others.contains { $0 !== link }
        }
        if nobody { introduceSoon() }
    }

    private func introduce() {
        introducedAt = now()
        for link in links where link.connection == .connected && link.serves(.wake) {
            let peers = links.filter { $0 !== link }.compactMap(\.introduction).prefix(WakePeer.most)
            link.introduced += 1
            let n = link.introduced
            // With none left it's told so too: it forgets the ones this phone has forgotten.
            // It may take seconds (it meets each of them first): nothing waits on it.
            link.request(.wakePeers(Array(peers))) { [weak link] reply in
                guard let link, link.introduced == n, case .wakePeers(_, let can) = reply else { return }
                link.canWake = Set(can)
            }
        }
    }

    // MARK: Leaving it alone

    /// `link` said it's going to sleep. It says when it's awake: until then nothing is sent to it,
    /// which could wake it halfway, or keep it from sleeping.
    func leaveAlone(_ link: HostLink) {
        guard link.serves(.wake), !link.pauses, let said = link.sleepSaid else { return }
        after(Self.leaveAfter) { [weak self, weak link] in
            if let self, let link { self.leave(link, said) }
        }
    }

    /// Its connection ended: one that had said (`said`) that it sleeps, longer ago than it's given to
    /// be left alone. This phone was away itself then, and its timers with it.
    func leaveLate(_ link: HostLink, _ said: TimeInterval) {
        guard now() - said >= Self.leaveAfter else { return }
        after(0) { [weak self, weak link] in
            if let self, let link { self.leave(link, said) }
        }
    }

    private func leave(_ link: HostLink, _ said: TimeInterval) {
        guard link.serves(.wake), !link.pauses, link.leftFor != said else { return }
        let gone = link.connection != .connected
        let late = now() - said >= Self.leaveAfter * 5
        // Said again since, or taken back: then it's another matter. And a connection that outlived
        // this phone's own sleep shows by itself whether it's still there.
        guard gone ? link.sleptAt == HostLink.ms(said) : link.sleepSaid == said && !late else { return }
        link.leftFor = said
        link.backend.rest()
        // Asked for since, or long ago: it's looked for, but not for ever. (Waking it dials by itself.)
        if link.waking == nil, late || link.wanted != nil { link.backend.rouse(for: TrekClient.lookFor) }
    }

    /// Somebody here wants `link` (they open a thread of it, or tap Try now): one that's left alone
    /// as it sleeps is looked for. On some networks that alone wakes it.
    func ask(for link: HostLink) {
        guard link.sleeps, link.waking == nil else { return }
        link.wanted = now()
        link.backend.rouse(for: TrekClient.lookFor)
    }

    // MARK: Waking

    /// The connected computers that can wake `link`: none can one that Windows pauses as it sleeps,
    /// nor can one that's paused itself, though its connection still looks up.
    private func wakers(of link: HostLink) -> [HostLink] {
        link.pauses ? [] : links.filter {
            $0 !== link && $0.connection == .connected && !($0.pauses && $0.sleptAt != nil) && $0.canWake.contains(link.id)
        }
    }

    /// It isn't something else that's in the way, and a connected computer can wake it.
    func canBeWoken(_ link: HostLink) -> Bool {
        !link.notLetIn && !link.bannerOpensSettings && !wakers(of: link).isEmpty
    }

    /// Wake on `link`'s banner: only while it can't be reached and a computer that can wake it is
    /// connected.
    func wakeAction(_ link: HostLink) -> (() -> Void)? {
        guard case .offline = link.bannerState, canBeWoken(link) else { return nil }
        return { [weak self] in self?.wake(link) }
    }

    /// Ask every computer that can to wake `link`, and look for it until it answers.
    func wake(_ link: HostLink) {
        let asked = wakers(of: link)
        guard link.waking == nil, !asked.isEmpty else { return }
        wakes += 1
        let n = wakes
        link.wakeFailed = nil
        link.waking = n
        link.wakingSince = now()
        armHeld(for: link)
        // One that sleeps isn't dialled before the packet is on its way: that could wake it halfway
        // only, and then it's up for neither.
        var dialling = !link.sleeps
        if dialling { lookForWaking(link, n) }
        after(Self.wakeFor) { [weak self, weak link] in
            guard let link, link.waking == n else { return }
            link.waking = nil
            link.wakingSince = nil
            self?.heldFailed(on: link)
            link.wakeFailed = "\(link.name) didn't answer in 90 seconds. It may be off, not set to wake, or Trek may be closed there."
        }
        var refused = 0
        var why: String?
        for waker in asked {
            waker.request(.wake(hostId: link.id)) { [weak self, weak link] reply in
                guard let link, link.waking == n else { return }
                // One that didn't say may have sent it all the same: only a refusal counts.
                guard case .error(_, let code, let text) = reply, !code.unsure else {
                    if !dialling {
                        dialling = true
                        self?.lookForWaking(link, n)
                    }
                    return
                }
                refused += 1
                why = why ?? text
                guard refused == asked.count else { return }
                link.waking = nil
                link.wakingSince = nil
                let words = why ?? text
                self?.heldFailed(on: link, why: words)
                link.wakeFailed = "Couldn't wake \(link.name): \(words.asSentence)"
                // A look held back meanwhile: it may be up, and can't say so.
                if link.sleeps { link.backend.wake() }
            }
        }
    }

    /// Dial it now, and again every few seconds while it's being woken.
    private func lookForWaking(_ link: HostLink, _ n: Int) {
        guard link.waking == n, let since = link.wakingSince else { return }
        // It opened and is being asked who this is: starting over would only cut that short.
        if (link.backend as? TrekClient)?.asking != true { link.backend.rouse(for: Self.wakeFor - (now() - since)) }
        after(Self.wakeRedial) { [weak self, weak link] in
            guard let self, let link else { return }
            self.lookForWaking(link, n)
        }
    }
}
