import Foundation

/// The demo computer's pull requests: the whole list when the page opens, then one that changes a
/// moment later, as a real one sends them. `-TrekPulls <which>` shows another state of the page:
/// `empty`, `signed-out`, `no-gh`, `no-projects`, `limited`, `long` or `closed` (unfolded).
extension MockHost {
    func takePulls(_ message: ClientMessage, id: String?) {
        switch message {
        case .pullRequests(let again):
            pullsOpen = true
            deliver(.pullRequests(re: id, DemoPulls.list(Launch.pulls, now: Self.now)), after: again ? 0.9 : 0.25)
            guard Launch.pulls == nil, !again else { return }
            later(20) { [weak self] in
                guard let self, self.pullsOpen else { return }
                self.deliver(.pullRequestsChanged(DemoPulls.later(now: Self.now)))
            }
        case .pullRequestsClose:
            pullsOpen = false
            deliver(.ack(re: id, threadId: nil))
        default:
            break
        }
    }
}

enum DemoPulls {
    private static let m: Int64 = 60_000

    private static func pull(_ number: Int, _ title: String, _ project: String, _ section: PullSection, _ state: PullState, needs: Bool = false,
                             stack: Int? = nil, after: Int? = nil, passed: Int = 0, left: Int = 0, failing: [String] = [],
                             approved: Bool = false, author: String? = nil, ago: Int64, now: Int64, thread: String? = nil) -> Pull {
        let names = ["p-trek": "trek", "p-api": "trek-api", "p-atlas": "atlas-web", "p-field": "fieldnotes-ios", "p-mobile": "mobile"]
        let repo = "acme/\(names[project] ?? project)"
        return Pull(key: "\(repo)#\(number)", number: number, title: title, url: "https://github.com/\(repo)/pull/\(number)", projectId: project,
                    section: section, needsYou: needs, state: state, stack: stack.map { "\(repo)#\($0)" }, after: after, passed: passed, left: left,
                    failed: failing.count, failing: failing, approved: approved, author: author, at: now - ago * m, threadId: thread)
    }

    static func list(_ which: String?, now: Int64) -> PullList {
        let status = PullStatus(readAt: now)
        switch which {
        case "empty": return PullList(rev: 1, pulls: closed(now), status: status)
        case "signed-out": return PullList(rev: 1, pulls: [], status: PullStatus(problems: [PullProblem(why: .signedOut)]))
        case "no-gh": return PullList(rev: 1, pulls: [], status: PullStatus(problems: [PullProblem(why: .noGh)]))
        case "no-projects": return PullList(rev: 1, pulls: [], status: PullStatus(noProjects: true))
        case "limited":
            return PullList(rev: 1, pulls: needs(now) + open(now) + closed(now),
                            status: PullStatus(readAt: now - 24 * m, problems: [PullProblem(why: .limited, until: now + 18 * m)]))
        case "long":
            return PullList(rev: 1, pulls: long(now) + needs(now).suffix(2) + open(now) + closed(now),
                            status: PullStatus(readAt: now, leftOut: 12, problems: [PullProblem(why: .noAccess, projectIds: ["p-mobile"])]))
        default: return PullList(rev: 1, pulls: needs(now) + open(now) + closed(now), status: status)
        }
    }

    /// The last of the stack has its checks done.
    static func later(now: Int64) -> PullChange {
        PullChange(from: 1, rev: 2, pulls: [pull(134, "Show where you're signed in", "p-atlas", .needsYou, .after, stack: 128, after: 131,
                                                       passed: 14, ago: 0, now: now, thread: "t-docs")],
                   status: PullStatus(readAt: now))
    }

    private static func needs(_ now: Int64) -> [Pull] {
        [pull(128, "Refresh sessions in the auth middleware", "p-atlas", .needsYou, .ready, needs: true, stack: 128, passed: 14, approved: true,
              ago: 4, now: now, thread: "t-settings"),
         pull(131, "Sign out every device at once", "p-atlas", .needsYou, .after, stack: 128, after: 128, passed: 14, approved: true,
              ago: 4, now: now, thread: "t-settings"),
         pull(134, "Show where you're signed in", "p-atlas", .needsYou, .running, stack: 128, after: 131, passed: 8, left: 6,
              ago: 1, now: now, thread: "t-docs"),
         pull(87, "Keep drafts when the connection drops", "p-field", .needsYou, .failing, needs: true, passed: 9,
              failing: ["clippy", "Test (macOS)"], ago: 12, now: now, thread: "t-offline"),
         pull(412, "Limit how often a login can fail", "p-api", .needsYou, .needsReview, needs: true, passed: 9, author: "sample-dev",
              ago: 120, now: now)]
    }

    private static func open(_ now: Int64) -> [Pull] {
        [pull(90, "Search notes by what's in their pictures", "p-field", .open, .running, left: 3, approved: true, ago: 2, now: now,
              thread: "t-onboarding"),
         pull(57, "Put the Tailscale address in the pairing code", "p-trek", .open, .conflicts, passed: 11, ago: 40, now: now,
              thread: "t-tailscale"),
         pull(409, "Streaks on the home screen", "p-mobile", .open, .waiting, passed: 9, ago: 180, now: now, thread: "t-flaky"),
         pull(140, "Try the new build tool", "p-atlas", .open, .draft, passed: 14, ago: 1_440, now: now, thread: "t-vite")]
    }

    private static func closed(_ now: Int64) -> [Pull] {
        [pull(126, "Read session expiry from the token", "p-atlas", .closed, .merged, ago: 60, now: now, thread: "t-settings"),
         pull(84, "Faster first load of a long note", "p-field", .closed, .merged, ago: 300, now: now, thread: "t-onboarding"),
         pull(55, "Swap the queue library", "p-trek", .closed, .closed, ago: 1_440, now: now, thread: "t-tokio"),
         pull(405, "Name every limit in the settings", "p-api", .closed, .merged, author: "sample-dev", ago: 2_880, now: now)]
    }

    private static func long(_ now: Int64) -> [Pull] {
        [pull(143, "Move every settings page onto the shared form so labels, hints and errors line up, and drop the four old form kits that are left over from the first version",
              "p-atlas", .needsYou, .changesRequested, needs: true, passed: 14, ago: 9, now: now, thread: "t-settings"),
         pull(88, "Run every check on every kind of computer", "p-field", .needsYou, .failing, needs: true, passed: 2,
              failing: ["Build and test the whole workspace (macOS, release, with every feature)", "clippy", "Windows"],
              ago: 11, now: now, thread: "t-offline")]
    }
}
