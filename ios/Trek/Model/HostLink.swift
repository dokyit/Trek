import Foundation
import Observation
import SwiftUI

/// One machine the phone is paired with: its connection and everything it alone serves
/// (threads, notes, basecamp, settings). The phone holds one link per pairing; thread and
/// project ids it reports are prefixed with its host id (`"host:thread"`) wherever they enter
/// shared state, so several hosts' threads can sit in one list without colliding.
@Observable
final class HostLink: Identifiable, Equatable {
    static func == (a: HostLink, b: HostLink) -> Bool { a === b }

    var paired: PairedMac
    let backend: Backend

    var id: String { paired.hostId }
    /// Its name as the user knows it: what it said on connect, else what pairing said.
    var name: String { host?.name ?? paired.hostName }
    /// What it runs on, as it said.
    var kind: MachineKind { MachineKind(platform: paired.platform) }
    /// This iPhone itself (`PhoneHost`), not a paired machine.
    var isPhone: Bool { backend is PhoneHost }

    var host: HostInfo?
    var connection: ConnectionState = .idle {
        didSet { if connection != oldValue { connectionMoved(from: oldValue) } }
    }
    /// What the connection is doing, in words, while it's connecting, connected or offline.
    var connectionDetail: String?
    /// Those words send the user to iOS Settings (Local Network is off for Trek).
    var detailOpensSettings = false
    /// When it said it was going to sleep (ms): one that pauses from then on, until it's known to be
    /// awake again (`Asleep`); another once its connection went, until it's back (`Wake`).
    var sleptAt: Int64?
    /// Counts its returns and drops: what was asked over an earlier connection no longer counts.
    @ObservationIgnored var returns = 0
    /// The optional requests this host serves (`MacFeature`).
    var features: Set<String> = []
    /// Its projects and agents (bare ids), for the new-thread sheet and this host's pickers.
    var projects: [ProjectSummary] = []
    var agents: [AgentOption] = []
    /// It lets threads run with Full access (unlocked in its Permissions settings).
    var fullAccessAllowed = false
    /// The newest Trek it knows of, from its snapshot (`AppUpdate`).
    var release: TrekRelease?
    /// How it looks (its Trek theme and art), from its snapshot: "Match your Mac" draws it.
    var look: MacLook?
    /// Its snapshot has come, with a look or (from an older Trek) without.
    var lookHeard = false
    /// Its snapshot has come since it was paired or the app started: it has said what its threads are.
    @ObservationIgnored var listed = false

    /// How the phone reaches it (pinned TLS or plain `ws://`), as the client has it now — it can
    /// tighten from a prefix pin to the full fingerprint after pairing.
    var transport: Transport { (backend as? TrekClient)?.transport ?? paired.transport }

    // MARK: Host-scoped surfaces (usage, basecamp, notes, its settings)

    var usage: Usage?
    var usageLoading = false
    var basecamp: [BasecampRange: Basecamp] = [:]
    var basecampLoading: Set<BasecampRange> = []
    @ObservationIgnored var basecampAsked: Set<BasecampRange> = []
    var notes: [NoteSummary] = []
    /// The Mac has sent its notes at least once (so "no notes" is its word, not silence), or the
    /// last ask failed (it couldn't be reached, or doesn't serve notes).
    var notesLoaded = false
    var notesFailed = false
    var openNotes: [String: Note] = [:]
    @ObservationIgnored var notesAsked = false
    @ObservationIgnored var notesSaving: Set<String> = []
    @ObservationIgnored var notesToSave: [String: String] = [:]
    /// What an editor closed with, until a save of it is in: an editor opened again meanwhile (an
    /// iPad window crossing between its layouts makes a new one) shows it, not the older body.
    @ObservationIgnored var notesLeft: [String: String] = [:]
    /// Notes deleted here: nothing saves them again, and an editor open on one closes.
    var notesDeleted: Set<String> = []
    var macSettings: MacSettings?
    /// The clone running there, or how the last one asked for here ended (`CloneProject.swift`).
    var cloning: CloneRun?
    /// Its sheet is up, and says how it goes.
    @ObservationIgnored var cloneShown = false

    // MARK: Waking (Wake.swift)

    /// The ids of the computers it could wake now, as it last said on this connection.
    var canWake: Set<String> = []
    /// It's being woken: which tap of Wake.
    var waking: Int?
    /// Since when (`now`).
    var wakingSince: TimeInterval?
    /// Why the last Wake didn't bring it back, until it's heard from or looked for again.
    var wakeFailed: String?
    /// It was looked for and didn't answer, and hasn't since.
    var lost = false
    /// When its connection went (ms), as long as it's gone; nil when this phone wasn't there to see it.
    var offlineSince: Int64?
    /// Its list has come over the connection it has now.
    @ObservationIgnored var listedNow = false
    /// It said it's going to sleep, and is still connected.
    @ObservationIgnored var sleepSaid: TimeInterval?
    /// The `sleepSaid` it was last left alone for.
    @ObservationIgnored var leftFor: TimeInterval?
    /// Somebody here wanted it while it slept, then (`now`): it's told so if it answers soon.
    @ObservationIgnored var wanted: TimeInterval?
    /// Try now was tapped while it slept: it's seen to be looked for, until that's over.
    var trying = false
    /// Bumped by each introduction: an answer to an earlier one no longer counts.
    @ObservationIgnored var introduced = 0

    // MARK: Requests and replies (request ids are per connection)

    private var nextRequest = 1
    private var replies: [String: (ServerMessage) -> Void] = [:]
    /// Runs `work` after `delay`: the wait for a reply (`ReplyTimeout`). A test runs time by hand.
    @ObservationIgnored var after: (_ delay: TimeInterval, _ work: @escaping @MainActor () -> Void) -> Void = { Timeline().after($0, $1) }

    init(paired: PairedMac, backend: Backend) {
        self.paired = paired
        self.backend = backend
    }

    /// The id shared state uses for this host's `bare` thread or project id.
    func qualified(_ bare: String) -> String { "\(id):\(bare)" }

    /// Whether `qid` is this host's (already prefixed), for ids that reach a call site either way.
    func owns(_ qid: String) -> Bool { qid.hasPrefix("\(id):") }

    /// `qid` as this host knows it: the prefix off when present.
    func bare(_ qid: String) -> String { owns(qid) ? String(qid.dropFirst(id.count + 1)) : qid }

    /// Whether it serves `feature` (`AppModel.serves(_:on:)` is the same by qualified id).
    func serves(_ feature: MacFeature) -> Bool { features.contains(feature.rawValue) }

    /// The rows its Basecamp lists as waiting, with `range` picked (`Basecamp.waiting`).
    func waiting(_ range: BasecampRange) -> [ReviewRow] {
        Basecamp.waiting(in: basecamp, range: range, together: serves(.basecampV2))
    }

    /// Its bots are shown as chats. Otherwise the Bots page as it was, and no `bot_chat`,
    /// `bot_send`, `bot_seen` or `bot_page` is ever asked of it.
    var botChats: Bool { serves(.bots) && serves(.botChats) }

    /// The models `agentKey` offers here, and the efforts `modelId` takes.
    func models(of agentKey: String) -> [ModelOption] { agents.first { $0.key == agentKey }?.models ?? [] }
    func efforts(agent agentKey: String, model modelId: String? = nil) -> [String] {
        let models = models(of: agentKey)
        let id = modelId ?? agents.first { $0.key == agentKey }?.defaultModel
        return models.first { $0.id == id }?.efforts ?? []
    }

    /// Why the last ask of each page-filling kind (`Ask`) failed, while it stands: the page shows
    /// it with Try again in place of a spinner that would turn for ever. Cleared as it's asked again.
    var unanswered: [Ask: String] = [:]

    /// What a page waits for with a spinner until the machine answers.
    enum Ask: Hashable {
        case settings, rules, usage, basecamp, bots, connections, catalog, pulls

        init?(_ message: ClientMessage) {
            switch message {
            case .settings: self = .settings
            case .rules: self = .rules
            case .bots: self = .bots
            case .connections: self = .connections
            case .connectionCatalog: self = .catalog
            case .pullRequests: self = .pulls
            case .usage: self = .usage
            case .basecamp: self = .basecamp
            default: return nil
            }
        }
    }

    @discardableResult
    func request(_ message: ClientMessage, then: ((ServerMessage) -> Void)? = nil) -> String {
        let id = "\(nextRequest)"
        nextRequest += 1
        var then = then
        if let ask = Ask(message), let inner = then {
            if unanswered[ask] != nil { unanswered[ask] = nil }
            then = { [weak self] reply in
                if case .error(_, _, let text) = reply { self?.unanswered[ask] = text }
                inner(reply)
            }
        }
        if let then { replies[id] = then }
        // A key never goes over a link anyone on the network could read, whoever asks.
        if message.carriesSecret, !takesSecrets {
            reply(id, .error(re: id, code: .notSent, message: "The link to \(name) isn’t encrypted, so it wasn’t sent. Pair again to encrypt it."))
            return id
        }
        guard backend.send(message, id: id) else {
            // Not connected yet, though it's coming back (the app just came to the front, a
            // notification opened a thread before the Mac said hello): it goes once it's up.
            // Otherwise nothing went, and whoever waits for the answer hears so now.
            if then != nil, comingBack, Self.waits(message) {
                hold(message, id: id)
            } else {
                reply(id, .error(re: id, code: .notSent, message: AppModel.notConnected(self)))
            }
            return id
        }
        awaitReply(to: message, id: id, waited: then != nil)
        return id
    }

    /// `message` went as `id`. Whoever waits for the answer doesn't wait for ever: one that hasn't
    /// come in time (a host call stuck on the Mac) fails it. An answer that comes later still
    /// finds no one waiting; a transcript's is applied all the same (`AppModel.handle`).
    private func awaitReply(to message: ClientMessage, id: String, waited: Bool) {
        if waited, let wait = ReplyTimeout.seconds(for: message) {
            // Its words now: the timer must not hold the message (a piece of a file) while it waits.
            let words = ReplyTimeout.words(for: message, machine: name)
            after(wait) { [weak self] in
                guard let self, self.replies[id] != nil else { return }
                protocolLog.error("No answer to request \(id, privacy: .public) after \(Int(wait)) s")
                self.reply(id, .error(re: id, code: .timedOut, message: words))
            }
        }
    }

    // MARK: Asks that wait for the connection

    /// An ask made while the connection was coming back, sent once it's up.
    private struct Held {
        var id: String
        var message: ClientMessage
    }
    @ObservationIgnored private var held: [Held] = []
    /// How long an ask waits for the connection to come back before it fails, naming the machine.
    static let holdFor: TimeInterval = 10
    /// When the app last came back to the front, or a notification opened one of this machine's
    /// threads: its connection is being found again (it may still say offline from before).
    @ObservationIgnored var wokeAt: TimeInterval?
    /// The clock `wokeAt` is read on (a test runs time by hand).
    @ObservationIgnored var now: () -> TimeInterval = { Date().timeIntervalSinceReferenceDate }

    /// The connection is coming back by itself, so an ask can wait for it: it's being made, it
    /// says it's up (and finds out otherwise), or it was down when the app came back to the front
    /// a moment ago. Not when the Mac refused this iPhone, or a search ended without finding it.
    var comingBack: Bool {
        switch connection {
        case .idle, .connecting, .connected: true
        case .offline: wokeAt.map { now() - $0 < Self.holdFor } ?? false
        case .unauthorized, .identityChanged: false
        }
    }

    /// Whether `message` waits for the connection: what a screen asks for by itself (a page of a
    /// transcript, usage, a picture). A transcript's subscription doesn't: a new connection asks
    /// again for every open one by itself (`AppModel.attach`). Nor do the user's own words: they
    /// come back to the composer at once, rather than going some seconds after they were cleared.
    static func waits(_ message: ClientMessage) -> Bool {
        switch message {
        case .subscribe, .unsubscribe, .pair, .hello: false
        case .send, .sendConsult, .newThread, .sideChat, .botSend, .cloneProject: false
        // What the user typed for a key isn't kept waiting: it goes now or not at all.
        case let m where m.carriesSecret: false
        // Nor is saying no to one: by then the request may be another.
        case .answer(_, _, .secret): false
        // Nor a yes to a server: it's for the thing as it stood on the card.
        case .answer(_, _, .server): false
        // Nor waking another computer: the next connection introduces them afresh.
        case .wakePeers, .wake, .inUse: false
        default: true
        }
    }

    /// How many asks wait for the connection (a test reads it).
    var heldCount: Int { held.count }

    private func hold(_ message: ClientMessage, id: String) {
        protocolLog.info("Request \(id, privacy: .public) waits for \(self.name, privacy: .public) to connect")
        held.append(Held(id: id, message: message))
        after(Self.holdFor) { [weak self] in
            guard let self, let i = self.held.firstIndex(where: { $0.id == id }) else { return }
            self.held.remove(at: i)
            protocolLog.error("Request \(id, privacy: .public) gave up waiting for \(self.name, privacy: .public)")
            self.reply(id, .error(re: id, code: .notSent, message: AppModel.notConnected(self)))
        }
    }

    /// The connection is up: what waited goes now. Down for good: it fails, naming the machine.
    private func connectionMoved(from was: ConnectionState) {
        if was == .connected { returns += 1 }
        guard !held.isEmpty else { return }
        switch connection {
        case .connected:
            let going = held
            held.removeAll()
            for h in going {
                if backend.send(h.message, id: h.id) {
                    awaitReply(to: h.message, id: h.id, waited: true)
                } else {
                    reply(h.id, .error(re: h.id, code: .notSent, message: AppModel.notConnected(self)))
                }
            }
        case .unauthorized, .identityChanged:
            failHeld()
        case .offline where was == .connecting:
            // The search ended without finding it: the thread's banner says so, with Try now.
            failHeld()
        default:
            break
        }
    }

    private func failHeld() {
        let failing = held
        held.removeAll()
        for h in failing { reply(h.id, .error(re: h.id, code: .notSent, message: AppModel.notConnected(self))) }
    }

    /// Failures of an action become a toast; `ok` runs on success.
    func act(_ message: ClientMessage, show: @escaping (String, Bool) -> Void, ok: ((ServerMessage) -> Void)? = nil) {
        request(message) { reply in
            if case .error(_, _, let text) = reply { show(text, true) } else { ok?(reply) }
        }
    }

    func hasReply(_ re: String) -> Bool { replies[re] != nil }

    func reply(_ re: String?, _ message: ServerMessage) {
        guard let re, let f = replies.removeValue(forKey: re) else { return }
        guard case .error(let re, let code, let text) = message else { return f(message) }
        f(.error(re: re, code: code, message: Self.naming(name, in: text)))
    }

    /// A machine's own words for itself ("Codex isn't set up on this Mac"), read somewhere else:
    /// by its name.
    static func naming(_ machine: String, in text: String) -> String {
        if text.hasPrefix(SecretWords.heldThere) { return SecretWords.inCard }
        return ["this Mac", "This Mac", "this PC", "This PC", "this computer", "This computer"]
            .reduce(text) { $0.replacingOccurrences(of: $1, with: machine) }
    }

    /// The connection went: the answers still awaited aren't coming (a request isn't sent again
    /// by itself, the host may have done it already), so what waits on them stops waiting.
    func failPending(_ why: String = "The connection dropped. Check that it went through before trying again.") {
        // What never went keeps waiting for the next connection (`held`): only what went is lost.
        let unsent = Set(held.map(\.id))
        let waiting = replies.filter { !unsent.contains($0.key) }
        for id in waiting.keys { replies[id] = nil }
        for (id, f) in waiting { f(.error(re: id, code: .dropped, message: why)) }
    }

    /// The computer answers, and won't let this phone in until its owner says so there: it isn't out
    /// of reach, and `connectionText` is why.
    var notLetIn: Bool { connection != .connected && (backend as? TrekClient)?.notLetIn == true }

    /// The connection in words: what it's doing while connecting, connected or offline, else
    /// why it stopped.
    var connectionText: String {
        switch connection {
        case .connecting, .connected, .offline: asleepText ?? connectionDetail ?? connection.label
        case .idle, .unauthorized, .identityChanged: connection.label
        }
    }
}
