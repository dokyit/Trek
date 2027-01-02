import Foundation

/// The demo computer's pull requests: the whole list when the page opens, then one that changes a
/// moment later, as a real one sends them. `-TrekPulls <which>` shows another state of the page:
/// `empty`, `signed-out`, `limited` or `long`.
extension MockHost {
    func takePulls(_ message: ClientMessage, id: String?) {
        switch message {
        case .pullRequests(let again):
            pullsOpen = true
            deliver(.pullRequests(re: id, DemoPulls.list(Launch.pulls, now: Self.now, changed: pullsChanged)), after: again ? 0.9 : 0.25)
            guard Launch.pulls == nil, !again, !pullsChanged else { return }
            later(20) { [weak self] in
                guard let self, self.pullsOpen, !self.pullsChanged else { return }
                self.pullsChanged = true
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

    private static func pull(_ number: Int, _ title: String, _ project: String, _ state: PullState, failed: Int = 0, thread: String? = nil) -> Pull {
        let names = ["p-api": "trek-api", "p-atlas": "atlas-web", "p-field": "fieldnotes-ios"]
        let repo = "acme/\(names[project] ?? project)"
        return Pull(key: "\(repo)#\(number)", title: title, url: "https://github.com/\(repo)/pull/\(number)", projectId: project, needsYou: true,
                    state: state, failed: failed, threadId: thread)
    }

    static func list(_ which: String?, now: Int64, changed: Bool) -> PullList {
        switch which {
        case "empty": PullList(rev: 1, pulls: [], status: PullStatus(readAt: now))
        case "signed-out": PullList(rev: 1, pulls: [], status: PullStatus(problems: [PullProblem(why: .signedOut)]))
        case "limited":
            PullList(rev: 1, pulls: pulls, status: PullStatus(readAt: now - 24 * m, problems: [PullProblem(why: .limited, until: now + 18 * m)]))
        case "long":
            PullList(rev: 1, pulls: long + pulls, status: PullStatus(readAt: now, problems: [PullProblem(why: .noAccess, projectIds: ["p-mobile"])]))
        default: PullList(rev: changed ? 2 : 1, pulls: changed ? pulls + [new] : pulls, status: PullStatus(readAt: now))
        }
    }

    /// One more has its checks done.
    static func later(now: Int64) -> PullChange {
        PullChange(from: 1, rev: 2, pulls: [new], status: PullStatus(readAt: now))
    }

    private static let new = pull(90, "Search notes by what's in their pictures", "p-field", .ready, thread: "t-onboarding")

    private static let pulls = [
        pull(128, "Refresh sessions in the auth middleware", "p-atlas", .ready, thread: "t-settings"),
        pull(87, "Keep drafts when the connection drops", "p-field", .failing, failed: 2, thread: "t-offline"),
        pull(412, "Limit how often a login can fail", "p-api", .needsReview),
    ]

    private static let long = [
        pull(143, "Move every settings page onto the shared form so labels, hints and errors line up, and drop the four old form kits that are left over from the first version",
             "p-atlas", .changesRequested, thread: "t-settings"),
    ]
}
