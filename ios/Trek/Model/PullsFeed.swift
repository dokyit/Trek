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
    /// That project, while there's more than one to pick from and it's one of them.
    var picked: String? { project.flatMap { projects.count > 1 && projects.contains($0) ? $0 : nil } }
    /// The list is too old for a number beside its name.
    private(set) var aged = false

    /// How long a list stands for now: past this it says from when it is.
    nonisolated static let fresh: TimeInterval = 10 * 60

    /// Pages showing it: an iPad may have two up for a moment as its window changes.
    @ObservationIgnored private var showing = 0
    @ObservationIgnored private var asking = 0
    /// The asks sent, and the last of them whose answer is the list: answers may come in any order.
    @ObservationIgnored private var sent = 0
    @ObservationIgnored private var answered = 0
    /// The last ask sent before a list came without one: its answer may be older than that list.
    @ObservationIgnored private var before = 0
    /// What changed while the whole list was on its way: either may come first.
    @ObservationIgnored private var waiting: [PullChange] = []
    @ObservationIgnored private var aging: Task<Void, Never>?

    init(link: HostLink) { self.link = link }

    /// Those that need the user, in the computer's order: each for its own state, whatever it's
    /// stacked with.
    var needs: [Pull] { list?.pulls.filter(\.needsYou) ?? [] }
    /// What the page lists: these, or the picked project's.
    var shown: [Pull] { picked.map { id in needs.filter { $0.projectId == id } } ?? needs }
    /// The projects these are from.
    var projects: Set<String> { Set(needs.map(\.projectId)) }

    /// How many need the user, as last read.
    var needsYou: Int { aged ? 0 : needs.count }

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
        sent += 1
        let mine = sent
        model.request(.pullRequests(again: again), on: link) { [weak self] reply in
            guard let self else { return done() }
            asking -= 1
            if case .pullRequests(_, let list) = reply, mine > answered {
                answered = mine
                if mine <= before, let held = self.list, list.rev < held.rev { answers() } else { take(list) }
            }
            let held = waiting
            waiting = []
            for change in held { take(change, model) }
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

    /// The whole list without a question: what was sent before it was too much to go on from.
    func heard(_ list: PullList) {
        before = sent
        take(list)
    }

    func take(_ list: PullList) {
        if self.list != list { self.list = list }
        answers()
    }

    /// The list is as it is now: an ask that had no answer is no matter any more.
    private func answers() {
        if link.unanswered[.pulls] != nil { link.unanswered[.pulls] = nil }
    }

    /// What changed. One that goes on from another list than this asks for the whole, while the page
    /// is open: to ask is to open it.
    func take(_ change: PullChange, _ model: AppModel) {
        guard asking == 0 else { return waiting.append(change) }
        var now = list
        switch now?.take(change) {
        case .applied:
            list = now
            answers()
        case .known: break
        case .lost, nil: if showing > 0 { ask(model) }
        }
    }

    // MARK: What the page says about it

    /// When the list is from, where that isn't now: the computer is away, GitHub couldn't be
    /// read for some of it, or it's been a while.
    func from(now: Date = .now) -> Int64? {
        guard let list, let read = list.status.readAt else { return nil }
        let held = (list.status.problems ?? []).contains { p in
            // (What there's no access to is gone from the list.)
            guard p.why != .noAccess, p.why != .notAsked else { return false }
            guard let of = p.projectIds, !of.isEmpty else { return true }
            return needs.contains { of.contains($0.projectId) }
        }
        let old = now.timeIntervalSince1970 - Double(read) / 1000 > Self.fresh
        return link.connection != .connected || held || old ? read : nil
    }

    /// Nothing has been read yet, and nothing says it can't be.
    var waits: Bool {
        guard let list else { return true }
        return needs.isEmpty && list.status.readAt == nil && list.status.noProjects != true && (list.status.problems ?? []).isEmpty
    }

    /// Nothing is known of what there is, so an empty page says why (`problems`), not that nothing
    /// needs the user.
    var blocked: Bool {
        guard let status = list?.status else { return false }
        return status.noProjects == true || status.readAt == nil || (status.problems ?? []).contains { ($0.projectIds ?? []).isEmpty }
    }

    /// A line for each thing that couldn't be read. `computer`: its name, where there are several.
    func problems(computer: String?, name: (String) -> String?) -> [String] {
        guard let status = list?.status else { return [] }
        if status.noProjects == true { return ["None of your projects is on GitHub."] }
        return (status.problems ?? []).map { p in
            let names = (p.projectIds ?? []).compactMap(name)
            let of = names.isEmpty ? "your projects" : names.count > 2 ? "\(names[0]) and \(names.count - 1) more" : names.formatted(.list(type: .and))
            switch p.why {
            case .signedOut where !names.isEmpty: return "GitHub isn't signed in for \(of)."
            case .signedOut: return "GitHub isn't signed in on \(computer ?? "your computer"). Run gh auth login there."
            case .noGh: return "Trek needs the GitHub CLI on \(computer ?? "your computer"): cli.github.com."
            case .noAccess: return "Your GitHub account can't see \(of)."
            case .offline: return "\(computer ?? "Your computer") can't reach GitHub."
            case .limited: return p.until.map { "GitHub asked Trek to wait until \(When.clock($0))." } ?? "GitHub asked Trek to wait a while."
            case .failed: return "Couldn't read everything in \(of) from GitHub."
            case .notAsked: return "Not read, too many projects: \(of)."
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
