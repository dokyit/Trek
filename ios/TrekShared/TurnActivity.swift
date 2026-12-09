import ActivityKit
import AppIntents
import Foundation

// Trek's Live Activity, as the app (which starts and updates it) and its widget extension (which
// draws it) both know it. This folder is compiled into both.

/// One activity for the whole phone: the thread most worth a glance, and how many others there are.
/// With several at it, a row each for the first three (what waits on the user first), and how
/// many more past those.
nonisolated struct TurnActivityAttributes: ActivityAttributes {
    nonisolated struct ContentState: Codable, Hashable, Sendable {
        nonisolated enum Kind: String, Codable, Sendable {
            /// A turn is running.
            case working
            /// Its turn is over, but what it started is still at it.
            case waiting
            /// It can't go on without the user: an approval, a question, a plan.
            case asking
            /// Nothing is left at work: the words it ends on.
            case finished
            /// Its turn failed, and nothing else is at work: what broke.
            case failed
        }

        var kind: Kind
        var title: String
        var project: String?
        var agent: String
        /// What it's doing, or what it's asking, in plain words: "Running the iOS tests", "Run
        /// cargo test?". Never a raw command or a folder.
        var line: String
        /// How far through its plan, when its agent keeps one: steps done, of all of them.
        var stepsDone: Int? = nil
        var steps: Int? = nil
        /// When its turn started, to tick from.
        var since: Date?
        /// The thread as shared state knows it (`host:thread`), and the two parts of that, for
        /// the link that opens it.
        var threadID: String
        var hostID: String
        var bareID: String
        /// How many threads wait on the user, and how many are at work, all told.
        var waitingOnYou: Int
        var atWork: Int
        /// Threads whose turn is over with a command of theirs still running.
        var inBackground: Int
        /// The approval to answer from here. Nil for a question or a plan, a sub-agent's request,
        /// one that looks destructive, or a Mac too old to say which request it is.
        var requestID: String?
        /// Why it can't be answered from here: "deletes files".
        var warning: String?
        /// When the app last had this from the Mac: past `staleDate` the card says so.
        var heard: Date
        /// Every thread at work or waiting on the user, a row each, up to `ContentState.mostRows`:
        /// what asks first, then the turn started last, so the first is this thread. Nil (or one)
        /// draws the one-thread card. Optional so a card an older build left still decodes.
        var rows: [Row]? = nil
        /// Threads at work or waiting on the user past those rows.
        var more: Int? = nil

        /// At most this many rows: three fit the Lock Screen's 160 points.
        static let mostRows = 3

        /// A thread as a row of the card, when several are at it.
        nonisolated struct Row: Codable, Hashable, Sendable {
            /// Asking, working or waiting: nothing else is ever a row.
            var kind: Kind
            var title: String
            var agent: String
            /// What it's at, in a few words: the question it asks, the Mac's words for its step,
            /// or the hiker's trail word ("Breaking trail…") where all it says is "Thinking".
            var status: String
            /// When its turn started, to tick from.
            var since: Date?
            var hostID: String
            var bareID: String

            /// Opens its thread.
            var link: URL? { TurnActivityAttributes.link(host: hostID, bare: bareID) }
        }

        /// The rows to draw: empty when it's one thread's card.
        var shownRows: [Row] { (rows?.count ?? 0) > 1 ? rows ?? [] : [] }
        /// Several threads, a row each.
        var isList: Bool { !shownRows.isEmpty }
        /// All the threads at work or waiting on the user: its rows and the rest.
        var threadCount: Int { max(1, rows?.count ?? 1) + (more ?? 0) }

        /// The same to look at (`heard` moves on by itself).
        func looksLike(_ other: ContentState) -> Bool {
            var a = self
            a.heard = other.heard
            return a == other
        }

        /// The other threads, each as what it is: waiting on the user, at work, or only running
        /// something in the background. This one isn't among them.
        var otherAsking: Int { max(0, waitingOnYou - (kind == .asking ? 1 : 0)) }
        var otherWorking: Int { max(0, atWork - (kind == .working || kind == .waiting ? 1 : 0)) }
        var otherBackground: Int { max(0, inBackground) }
        var otherCount: Int { otherAsking + otherWorking + otherBackground }

        /// What else is going on, in a few words: "+2 threads", "1 more needs you". Empty when
        /// this thread is all there is. What waits on the user is named: it's the one to act on.
        var others: String {
            if otherAsking > 0 {
                let rest = otherWorking + otherBackground
                let asking = "\(otherAsking) more \(otherAsking == 1 ? "needs" : "need") you"
                return rest > 0 ? "\(asking) · +\(rest)" : asking
            }
            let n = otherCount
            return n == 0 ? "" : "+\(n) \(n == 1 ? "thread" : "threads")"
        }

        /// "Step 3 of 5", when the plan is known.
        var stepsLine: String? {
            guard let steps, steps > 1, let stepsDone else { return nil }
            return stepsDone >= steps ? "All \(steps) steps done" : "Step \(min(stepsDone + 1, steps)) of \(steps)"
        }

        /// The plan's share done, 0…1.
        var fraction: Double? {
            guard let steps, steps > 0, let stepsDone else { return nil }
            return min(1, Double(stepsDone) / Double(steps))
        }

        /// Opens its thread (`trek://open`, as a notification's link does).
        var link: URL? { TurnActivityAttributes.link(host: hostID, bare: bareID) }
    }

    /// `trek://open?thread=…&host=…`.
    static func link(host: String, bare: String) -> URL? {
        var c = URLComponents()
        c.scheme = "trek"
        c.host = "open"
        c.queryItems = [URLQueryItem(name: "thread", value: bare), URLQueryItem(name: "host", value: host)]
        return c.url
    }
}

/// Allow or Deny on the Lock Screen or in the Dynamic Island. It runs in the app, which iOS starts
/// in the background if it has to. A locked phone asks for Face ID first: whoever holds the phone
/// doesn't get to run commands on the Mac.
struct AnswerAskIntent: LiveActivityIntent {
    nonisolated static let title: LocalizedStringResource = "Answer the agent"
    nonisolated static let description = IntentDescription("Allow or deny what an agent is asking to do.")
    nonisolated static let isDiscoverable = false
    nonisolated static var authenticationPolicy: IntentAuthenticationPolicy { .requiresAuthentication }

    @Parameter(title: "Thread") var thread: String
    @Parameter(title: "Request") var request: String
    @Parameter(title: "Allow") var allow: Bool

    init() {}

    init(thread: String, request: String, allow: Bool) {
        self.thread = thread
        self.request = request
        self.allow = allow
    }

    @MainActor
    func perform() async throws -> some IntentResult {
        await TurnActivityAnswers.handler?(thread, request, allow)
        return .result()
    }
}

/// What answers `AnswerAskIntent`: the app sets it as it starts; the extension, which only draws
/// the button, never does.
@MainActor
enum TurnActivityAnswers {
    static var handler: ((_ thread: String, _ request: String, _ allow: Bool) async -> Void)?
}
