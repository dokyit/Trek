import Foundation

// The pull requests of the projects this phone is shown (feature `pull_requests`;
// `crates/trek-remote/src/protocol/pull_requests.rs`), to look at and to open. Nothing here acts on
// one: the card in its thread does.
//
// The computer decides what needs the user, the order and the stacks, so every device says the same.
// Everything may be missing and reads as "not known". Titles, branches, names of people and of
// checks are someone else's words: shown as plain text, never as markup.

/// Where a pull request stands. A word this app doesn't know reads as open, and nothing more.
nonisolated enum PullState: String, LenientEnum {
    case merged, closed, draft, conflicts, failing, running, after, ready, waiting, approved, cancelled, open
    case needsReview = "needs_review"
    case changesRequested = "changes_requested"
    /// The one it stood on is merged, and it still goes into that one's branch.
    case baseMerged = "base_merged"
    static var fallback: PullState { .open }
}

nonisolated enum PullSection: String, LenientEnum {
    case needsYou = "needs_you", open, closed
    static var fallback: PullSection { .open }
}

/// One pull request (`PullRow` there).
nonisolated struct Pull: Decodable, Hashable, Identifiable {
    /// Its own for as long as it's listed (`acme/atlas-web#128`).
    var key: String
    var number: Int
    var title: String
    var url: String
    var projectId: String
    var section: PullSection
    /// It waits for this user.
    var needsYou = false
    var state: PullState
    /// The stack it's in, by the key of its first.
    var stack: String?
    /// The number of the one it stands on.
    var after: Int?
    /// The branch it goes into.
    var base = ""
    var passed = 0
    var left = 0
    var failed = 0
    /// The first of the failed checks' names.
    var failing: [String] = []
    var approved = false
    var author: String?
    /// When it last changed, or closed (ms).
    var at: Int64
    /// The thread it's from, one of those in this phone's list (the computer's own id for it).
    var threadId: String?

    var id: String { key }

    /// Its page, only where it's a web page over a secure link.
    var page: URL? {
        guard let page = URL(string: url), page.scheme == "https", page.host()?.isEmpty == false else { return nil }
        return page
    }

    private enum CodingKeys: String, CodingKey {
        case key, number, title, url, projectId, section, needsYou, state, stack, after, base, passed, left, failed, failing,
             approved, author, at, threadId
    }

    init(key: String, number: Int, title: String, url: String = "", projectId: String, section: PullSection, needsYou: Bool = false,
         state: PullState, stack: String? = nil, after: Int? = nil, base: String = "main", passed: Int = 0, left: Int = 0,
         failed: Int = 0, failing: [String] = [], approved: Bool = false, author: String? = nil, at: Int64, threadId: String? = nil) {
        (self.key, self.number, self.title, self.url, self.projectId) = (key, number, title, url, projectId)
        (self.section, self.needsYou, self.state, self.stack, self.after) = (section, needsYou, state, stack, after)
        (self.base, self.passed, self.left, self.failed, self.failing) = (base, passed, left, failed, failing)
        (self.approved, self.author, self.at, self.threadId) = (approved, author, at, threadId)
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        key = try c.decode(String.self, forKey: .key)
        number = try c.decode(Int.self, forKey: .number)
        title = try c.decode(String.self, forKey: .title)
        url = try c.decodeIfPresent(String.self, forKey: .url) ?? ""
        projectId = try c.decode(String.self, forKey: .projectId)
        section = try c.decodeIfPresent(PullSection.self, forKey: .section) ?? .open
        needsYou = try c.decodeIfPresent(Bool.self, forKey: .needsYou) ?? false
        state = try c.decodeIfPresent(PullState.self, forKey: .state) ?? .open
        stack = try c.decodeIfPresent(String.self, forKey: .stack)
        after = try c.decodeIfPresent(Int.self, forKey: .after)
        base = try c.decodeIfPresent(String.self, forKey: .base) ?? ""
        passed = try c.decodeIfPresent(Int.self, forKey: .passed) ?? 0
        left = try c.decodeIfPresent(Int.self, forKey: .left) ?? 0
        failed = try c.decodeIfPresent(Int.self, forKey: .failed) ?? 0
        failing = try c.decodeIfPresent([String].self, forKey: .failing) ?? []
        approved = try c.decodeIfPresent(Bool.self, forKey: .approved) ?? false
        author = try c.decodeIfPresent(String.self, forKey: .author)
        at = try c.decodeIfPresent(Int64.self, forKey: .at) ?? 0
        threadId = try c.decodeIfPresent(String.self, forKey: .threadId)
    }
}

/// What couldn't be read, and why.
nonisolated struct PullProblem: Decodable, Hashable {
    nonisolated enum Why: String, LenientEnum {
        case signedOut = "signed_out", noGh = "no_gh", noAccess = "no_access", offline, limited, failed
        case notAsked = "not_asked"
        static var fallback: Why { .failed }
    }
    var why: Why
    /// The projects it's about. None: all of them.
    var projectIds: [String]?
    var until: Int64?
}

/// How the reading of the list goes.
nonisolated struct PullStatus: Decodable, Hashable {
    /// When GitHub last answered (ms), the longest ago of the projects'. None: not yet.
    var readAt: Int64?
    var reading: Bool?
    /// Open ones there are beyond those listed.
    var leftOut: Int?
    /// None of the projects is on GitHub.
    var noProjects: Bool?
    var problems: [PullProblem]?
}

/// `pull_requests`: the whole list.
nonisolated struct PullList: Decodable, Hashable {
    /// Stands for the list as it is here: a change says which one it goes on from.
    var rev: UInt64
    var pulls: [Pull]
    var status: PullStatus

    init(rev: UInt64, pulls: [Pull], status: PullStatus = PullStatus()) {
        (self.rev, self.pulls, self.status) = (rev, pulls, status)
    }

    private enum CodingKeys: String, CodingKey { case rev, pulls, status }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        rev = try c.decode(UInt64.self, forKey: .rev)
        pulls = (try c.decodeIfPresent(Lossy<Pull>.self, forKey: .pulls))?.elements ?? []
        status = try c.decodeIfPresent(PullStatus.self, forKey: .status) ?? PullStatus()
    }

    /// What a change did to the list.
    enum Taken { case applied, known, lost }

    /// Brings the list up to date. `lost`: it goes on from a list this phone doesn't have, so the
    /// whole one is asked for. `known`: an earlier one, already in here.
    mutating func take(_ change: PullChange) -> Taken {
        guard change.from == rev else { return change.rev <= rev ? .known : .lost }
        var rows = Dictionary(pulls.map { ($0.key, $0) }) { a, _ in a }
        for key in change.gone ?? [] { rows[key] = nil }
        let new = change.pulls ?? []
        for row in new { rows[row.key] = row }
        // With no order said, the rows stand where they stood.
        let order = change.order ?? pulls.map(\.key) + new.map(\.key).filter { key in !pulls.contains { $0.key == key } }
        pulls = order.compactMap { rows.removeValue(forKey: $0) }
        if let now = change.status { status = now }
        rev = change.rev
        return .applied
    }
}

/// `pull_requests_changed`: what's new since `from`.
nonisolated struct PullChange: Decodable {
    var from: UInt64
    var rev: UInt64
    var pulls: [Pull]?
    var gone: [String]?
    /// Every key in order, when the order isn't what it was.
    var order: [String]?
    var status: PullStatus?
}

nonisolated extension PullChange {
    private enum CodingKeys: String, CodingKey { case from, rev, pulls, gone, order, status }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        from = try c.decode(UInt64.self, forKey: .from)
        rev = try c.decode(UInt64.self, forKey: .rev)
        pulls = (try c.decodeIfPresent(Lossy<Pull>.self, forKey: .pulls))?.elements
        gone = try c.decodeIfPresent([String].self, forKey: .gone)
        order = try c.decodeIfPresent([String].self, forKey: .order)
        status = try c.decodeIfPresent(PullStatus.self, forKey: .status)
    }
}

nonisolated extension ClientMessage {
    var pullRequestsJSON: [String: Any] {
        switch self {
        case .pullRequests(let again):
            var o: [String: Any] = ["type": "pull_requests"]
            if again { o["again"] = true }
            return o
        case .pullRequestsClose:
            return ["type": "pull_requests_close"]
        default:
            return [:]
        }
    }
}

// MARK: As the list shows them

/// Pull requests that stand on one another, the one to merge first at the top; or one alone.
nonisolated struct PullGroup: Hashable, Identifiable {
    var pulls: [Pull]
    var id: String { pulls[0].key }

    /// The rows of one section, in the computer's order, a stack's together.
    static func of(_ pulls: [Pull], in section: PullSection, project: String? = nil) -> [PullGroup] {
        var out: [PullGroup] = []
        for pull in pulls where pull.section == section && (project == nil || pull.projectId == project) {
            if let stack = pull.stack, let last = out.last, last.pulls[0].stack == stack {
                out[out.count - 1].pulls.append(pull)
            } else {
                out.append(PullGroup(pulls: [pull]))
            }
        }
        return out
    }
}

nonisolated extension Pull {
    /// What colours its state.
    enum Tone { case needsYou, failed, working, merged, plain, quiet }

    /// Its state in words, as the list says it.
    var words: String {
        switch state {
        case .ready: "Ready to merge"
        case .needsReview: "Needs your review"
        case .changesRequested: "Changes requested"
        case .failing: failed > 0 ? "\(failed) check\(failed == 1 ? "" : "s") failing" : "Checks failing"
        case .running: left > 0 ? "\(left) check\(left == 1 ? "" : "s") left" : "Checks running"
        case .conflicts: base.isEmpty ? "Conflicts" : "Conflicts with \(base)"
        case .waiting: "Waiting for review"
        case .approved: "Approved"
        case .after: after.map { "After #\($0)" } ?? "Waiting for the one under it"
        case .baseMerged: after.map { "Base #\($0) merged" } ?? "Base merged"
        case .cancelled: "Checks cancelled"
        case .draft: "Draft"
        case .merged: "Merged"
        case .closed: "Closed unmerged"
        case .open: "Open"
        }
    }

    /// Ember only where it waits for the user: someone else's that's ready is quiet.
    var tone: Tone {
        switch state {
        case .failing: .failed
        case .running: .working
        case .merged: .merged
        case .conflicts, .baseMerged: .plain
        case .ready, .needsReview, .changesRequested: needsYou ? .needsYou : .plain
        case .waiting, .approved, .after, .cancelled, .draft, .closed, .open: .quiet
        }
    }

    /// What's said after the state: the failed checks' names, how many passed, and the review.
    var failingNames: String? { state == .failing && !failing.isEmpty ? failing.joined(separator: ", ") : nil }
    /// (Not beside those that fail or run: these are what there is to know.)
    var passedWords: String? {
        passed > 0 && section != .closed && state != .failing && state != .running ? "\(passed) passed" : nil
    }
    var reviewWords: String? { approved && state != .approved && section != .closed ? "Approved" : nil }
}
