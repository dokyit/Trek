import Foundation
import Observation

/// A computer's pull requests, one list for the app's run: the page reads it, and so does the count
/// beside it in an iPad's sidebar. Asked for when the page comes up; from then on the computer sends
/// what changes, until the page closes (or the connection goes: then it's asked for again).
@Observable
final class PullsFeed {
    let link: HostLink
    private(set) var list: PullList?
    /// The project picked in the page's menu (the computer's own id for it). Nil: all.
    var project: String?
    /// That project, while the computer still shows it.
    var picked: String? { project.flatMap { id in link.projects.contains { $0.id == id } ? id : nil } }
    /// The list is too old for a number beside its name.
    private(set) var aged = false

    /// How long a list stands for now: past this it says from when it is.
    nonisolated static let fresh: TimeInterval = 10 * 60

    /// Pages showing it: an iPad may have two up for a moment as its window changes.
    @ObservationIgnored private var showing = 0
    @ObservationIgnored private var asking = 0
    @ObservationIgnored private var aging: Task<Void, Never>?

    init(link: HostLink) { self.link = link }

    /// How many wait for the user, as last read.
    var needsYou: Int { aged ? 0 : list?.pulls.count(where: \.needsYou) ?? 0 }

    /// The page is up and the computer is there: asks, and lets go as the task ends.
    func run(_ model: AppModel) async {
        showing += 1
        aging?.cancel()
        aged = false
        // Also when an answer is on its way: the page may have been closed on the computer since.
        ask(model, opens: true)
        // Until the page closes, the app is left or the connection goes.
        while !Task.isCancelled { try? await Task.sleep(for: .seconds(3600)) }
        showing -= 1
        guard showing == 0 else { return }
        if link.connection == .connected { model.request(.pullRequestsClose, on: link) }
        aging = Task { [weak self] in
            try? await Task.sleep(for: .seconds(Self.fresh))
            if !Task.isCancelled { self?.aged = true }
        }
    }

    /// The whole list. `again`: GitHub is looked at again too. `opens`: the page comes up. `done`:
    /// the answer came, or didn't.
    func ask(_ model: AppModel, again: Bool = false, opens: Bool = false, done: @escaping () -> Void = {}) {
        guard asking == 0 || again || opens else { return done() }
        asking += 1
        model.request(.pullRequests(again: again), on: link) { [weak self] reply in
            self?.asking -= 1
            if case .pullRequests(_, let list) = reply { self?.take(list) }
            done()
        }
    }

    /// Pull to refresh: until the computer has looked, or for as long as a hand would wait.
    func refresh(_ model: AppModel) async {
        await withCheckedContinuation { done in ask(model, again: true) { done.resume() } }
        for _ in 0..<40 where list?.status.reading == true && !Task.isCancelled {
            try? await Task.sleep(for: .milliseconds(250))
        }
    }

    func take(_ list: PullList) {
        if self.list != list { self.list = list }
    }

    /// What changed. One that goes on from another list than this asks for the whole.
    func take(_ change: PullChange, _ model: AppModel) {
        guard var now = list else { return ask(model) }
        switch now.take(change) {
        case .applied: list = now
        case .known: break
        case .lost: ask(model)
        }
    }

    // MARK: What the page says about it

    /// When the list is from, where that isn't now: the computer is away, GitHub couldn't be
    /// asked, or it's been a while.
    func from(now: Date = .now) -> Int64? {
        guard let list, let read = list.status.readAt else { return nil }
        let held = (list.status.problems ?? []).contains { $0.why == .offline || $0.why == .limited }
        let old = now.timeIntervalSince1970 - Double(read) / 1000 > Self.fresh
        return link.connection != .connected || held || old ? read : nil
    }

    /// Nothing can be read at all, and why: the GitHub CLI isn't there or has no login, or there's
    /// no project to ask about.
    var closedDoor: PullProblem.Why? {
        guard let list, list.pulls.isEmpty else { return nil }
        return list.status.problems?.first { $0.why == .noGh || $0.why == .signedOut && ($0.projectIds ?? []).isEmpty }?.why
    }

    /// A line for each thing that couldn't be read, over the list. `name`: a project's.
    func problems(name: (String) -> String?) -> [String] {
        guard let list, closedDoor == nil else { return [] }
        return (list.status.problems ?? []).map { p in
            let names = (p.projectIds ?? []).compactMap(name)
            let of = names.isEmpty ? "your projects" : names.count > 2 ? "\(names[0]) and \(names.count - 1) more" : names.formatted(.list(type: .and))
            switch p.why {
            case .signedOut where !names.isEmpty: return "The GitHub CLI on \(link.name) isn't signed in for \(of)."
            case .signedOut: return "The GitHub CLI isn't signed in on \(link.name). Run gh auth login in a terminal there."
            case .noGh: return "Trek needs the GitHub CLI on \(link.name) to read pull requests."
            case .noAccess: return "The GitHub account on \(link.name) can't see \(of)."
            case .offline: return "\(link.name) can't reach GitHub."
            case .limited: return p.until.map { "GitHub asked Trek to wait until \(When.clock($0))." } ?? "GitHub asked Trek to wait a while."
            case .failed: return "Couldn't read \(of) from GitHub."
            case .notAsked: return "Not read, as there are too many projects: \(of)."
            }
        }
    }
}

extension AppModel {
    func pullsFeed(on link: HostLink) -> PullsFeed {
        if let feed = pullsFeeds[link.id], feed.link === link { return feed }
        let feed = PullsFeed(link: link)
        pullsFeeds[link.id] = feed
        return feed
    }

    /// The computer whose pull requests can be shown: the one Basecamp is about, if it has them.
    var pullsLink: HostLink? { computer.flatMap { $0.serves(.pullRequests) ? $0 : nil } }
}
