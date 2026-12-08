import AppIntents
import Foundation

// What the intents (Intents.swift) take and give: a project to start a thread in, and threads.
// Their text is App Intent metadata: no product names of the phone's maker (ITMS-90626, checked by
// scripts/testflight.sh).

/// A project on one of the paired machines. Known from the last list each machine sent
/// (`VoiceCatalog`), so Shortcuts and voice can name one before the machine has connected.
nonisolated struct ProjectEntity: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Project"
    static let defaultQuery = ProjectQuery()

    /// Qualified with its machine's id, as the app's lists carry it.
    let id: String
    let name: String
    let machine: String

    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "\(name)", subtitle: "\(machine)")
    }
}

nonisolated struct ProjectQuery: EntityStringQuery {
    func entities(for identifiers: [String]) async throws -> [ProjectEntity] {
        let known = await VoiceCatalog.live()
        return identifiers.compactMap { id in known.first { $0.id == id } }
    }

    func entities(matching string: String) async throws -> [ProjectEntity] {
        VoiceCatalog.matching(string, in: await VoiceCatalog.live())
    }

    func suggestedEntities() async throws -> [ProjectEntity] {
        await VoiceCatalog.live()
    }
}

/// The projects each machine last listed, kept so a project can be named while its machine is
/// still being reached. Replaced machine by machine as their lists come in.
@MainActor
enum VoiceCatalog {
    private static let key = "voiceProjects"
    nonisolated(unsafe) static var defaults = UserDefaults.standard

    private struct Kept: Codable {
        var id: String
        var name: String
        var machine: String
        var host: String
    }

    /// The machine's projects, as it just listed them. True when the names changed (voice
    /// learns them again: `TrekShortcuts.updateAppShortcutParameters()`).
    @discardableResult
    static func remember(_ projects: [ProjectSummary], on link: HostLink) -> Bool {
        let before = load()
        let mine = projects.map { Kept(id: link.qualified($0.id), name: $0.name, machine: link.name, host: link.id) }
        let after = before.filter { $0.host != link.id } + mine
        guard after.map(\.id) != before.map(\.id) || after.map(\.name) != before.map(\.name) else { return false }
        if let data = try? JSONEncoder().encode(after) { defaults.set(data, forKey: key) }
        return true
    }

    /// A machine that's no longer paired takes its projects along.
    static func forget(host: String) {
        let kept = load().filter { $0.host != host }
        if let data = try? JSONEncoder().encode(kept) { defaults.set(data, forKey: key) }
    }

    private static func load() -> [Kept] {
        defaults.data(forKey: key).flatMap { try? JSONDecoder().decode([Kept].self, from: $0) } ?? []
    }

    /// `projects()`, once this phone's own machine has said what it offers: iOS may have started
    /// the app just to ask, and the phone answers at once (computers' projects are kept).
    static func live() async -> [ProjectEntity] {
        if let voice = try? Voice.current() {
            let clock = ContinuousClock()
            let end = clock.now + .seconds(2)
            while clock.now < end, voice.model.links.contains(where: { $0.isPhone && !$0.listed }) {
                try? await Task.sleep(for: .milliseconds(100))
            }
        }
        return projects()
    }

    /// What the app lists now, and before that what was kept; one machine's name each.
    static func projects() -> [ProjectEntity] {
        var seen = Set<String>()
        var out: [ProjectEntity] = []
        if let model = Voice.app {
            for p in model.projects {
                guard let link = model.link(for: p.id), seen.insert(p.id).inserted else { continue }
                out.append(ProjectEntity(id: p.id, name: p.name, machine: link.name))
            }
            out += phone(model.links)
        }
        for k in load() where seen.insert(k.id).inserted {
            out.append(ProjectEntity(id: k.id, name: k.name, machine: k.machine))
        }
        return out
    }

    /// This phone as a place to start a thread: it lists no projects, and its threads start with
    /// none (`<id>:`). Offered once it has an agent to start one with.
    static func phone(_ links: [HostLink]) -> [ProjectEntity] {
        guard let link = links.first(where: \.isPhone), !link.agents.isEmpty else { return [] }
        return [ProjectEntity(id: link.qualified(""), name: link.name, machine: "No project, on this \(ThisDevice.noun)")]
    }

    /// Names said aloud rarely match exactly: equal first, then a name that starts with or holds
    /// what was said, ignoring case, spaces and dashes.
    nonisolated static func matching(_ said: String, in all: [ProjectEntity]) -> [ProjectEntity] {
        func fold(_ s: String) -> String {
            s.lowercased().filter { $0.isLetter || $0.isNumber }
        }
        let q = fold(said)
        guard !q.isEmpty else { return all }
        let exact = all.filter { fold($0.name) == q }
        if !exact.isEmpty { return exact }
        let starts = all.filter { fold($0.name).hasPrefix(q) }
        if !starts.isEmpty { return starts }
        return all.filter { fold($0.name).contains(q) || q.contains(fold($0.name)) && !fold($0.name).isEmpty }
    }
}

/// A thread, as voice and Shortcuts see it: what it's called, where, and how it stands. Opening
/// one brings up its thread in the app (`OpenThreadIntent`).
struct ThreadEntity: AppEntity {
    nonisolated static let typeDisplayRepresentation: TypeDisplayRepresentation = "Thread"
    nonisolated static let defaultQuery = ThreadQuery()

    nonisolated let id: String
    @Property(title: "Title") var title: String
    @Property(title: "Project") var project: String?
    @Property(title: "Status") var status: String
    @Property(title: "Done") var done: Bool
    @Property(title: "Needs You") var needsYou: Bool

    nonisolated init(id: String, title: String, project: String?, status: String, done: Bool, needsYou: Bool) {
        self.id = id
        self.title = title
        self.project = project
        self.status = status
        self.done = done
        self.needsYou = needsYou
    }

    nonisolated var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "\(title)", subtitle: "\(status)")
    }
}

extension ThreadEntity {
    @MainActor
    init(_ t: ThreadSummary) {
        let status: String
        if let needs = t.needs, t.waitsOnYou { status = needs.text }
        else if t.runState == .failed { status = "Stopped with an error" }
        else if t.runState == .working { status = t.activity.map { $0.isEmpty ? "Working" : $0 } ?? "Working" }
        else if t.waitsInBackground { status = "Waiting on background work" }
        else { status = "Done" }
        self.init(id: t.id, title: t.title, project: t.project?.name, status: status,
                  done: Voice.isDone(t), needsYou: t.waitsOnYou)
    }
}

nonisolated struct ThreadQuery: EntityStringQuery {
    func entities(for identifiers: [String]) async throws -> [ThreadEntity] {
        await Self.lookup { threads in identifiers.compactMap { id in threads.first { $0.id == id } } }
    }

    func entities(matching string: String) async throws -> [ThreadEntity] {
        let q = string.lowercased()
        return await Self.lookup { threads in Self.listed(threads).filter { $0.title.lowercased().contains(q) } }
    }

    func suggestedEntities() async throws -> [ThreadEntity] {
        await Self.lookup { Self.listed($0) }
    }

    /// Waiting, at work, then the rest, newest first: the ones worth picking.
    @MainActor
    private static func listed(_ threads: [ThreadSummary]) -> [ThreadSummary] {
        let top = threads.filter { $0.parentId == nil && $0.section != .snoozed }
        let rank = { (t: ThreadSummary) in t.waitsOnYou ? 0 : t.atWork ? 1 : 2 }
        return Array(top.sorted { (rank($0), -$0.updatedAt) < (rank($1), -$1.updatedAt) }.prefix(30))
    }

    /// Threads come from the machines, so they're reached first, briefly.
    @MainActor
    private static func lookup(_ pick: @MainActor ([ThreadSummary]) -> [ThreadSummary]) async -> [ThreadEntity] {
        guard let voice = try? Voice.current() else { return [] }
        _ = await voice.reach(patience: .seconds(5))
        return pick(voice.model.threads).map(ThreadEntity.init)
    }
}
