import Foundation

// The pull requests of the projects this phone is shown (feature `pull_requests`;
// `crates/trek-remote/src/protocol/pull_requests.rs`), to look at and to open. Nothing here acts on
// one: the card in its thread does.
//
// The computer decides what needs the user and the order, so every device says the same. It sends
// more of a pull request than is read here: this app lists those that need the user, each for its
// own state. Titles are someone else's words: shown as plain text, never as markup.

/// What a pull request that needs the user waits for. The states of the others read as `other`, as
/// does a word this app doesn't know.
nonisolated enum PullState: String, LenientEnum {
    case ready, failing, other
    case needsReview = "needs_review"
    case changesRequested = "changes_requested"
    static var fallback: PullState { .other }
}

/// One pull request (`PullRow` there).
nonisolated struct Pull: Decodable, Hashable, Identifiable {
    /// Its own for as long as it's listed (`acme/atlas-web#128`).
    var key: String
    var title: String
    var url: String
    var projectId: String
    /// It waits for this user.
    var needsYou = false
    var state: PullState
    /// How many checks failed.
    var failed = 0
    /// The thread it's from, one of those in this phone's list (the computer's own id for it).
    var threadId: String?

    var id: String { key }

    /// Its page, only where it's a web page over a secure link.
    var page: URL? {
        guard let page = URL(string: url), page.scheme == "https", page.host()?.isEmpty == false else { return nil }
        return page
    }

    /// Its state in words, as the list says it.
    var words: String {
        switch state {
        case .ready: "Ready to merge"
        case .needsReview: "Needs your review"
        case .changesRequested: "Changes requested"
        case .failing: failed > 0 ? "\(failed) check\(failed == 1 ? "" : "s") failing" : "Checks failing"
        case .other: "Needs you"
        }
    }

    private enum CodingKeys: String, CodingKey { case key, title, url, projectId, needsYou, state, failed, threadId }

    init(key: String, title: String, url: String = "", projectId: String, needsYou: Bool = false, state: PullState, failed: Int = 0,
         threadId: String? = nil) {
        (self.key, self.title, self.url, self.projectId) = (key, title, url, projectId)
        (self.needsYou, self.state, self.failed, self.threadId) = (needsYou, state, failed, threadId)
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        key = try c.decode(String.self, forKey: .key)
        title = try c.decode(String.self, forKey: .title)
        url = try c.decodeIfPresent(String.self, forKey: .url) ?? ""
        projectId = try c.decode(String.self, forKey: .projectId)
        needsYou = try c.decodeIfPresent(Bool.self, forKey: .needsYou) ?? false
        state = try c.decodeIfPresent(PullState.self, forKey: .state) ?? .other
        failed = try c.decodeIfPresent(Int.self, forKey: .failed) ?? 0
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
