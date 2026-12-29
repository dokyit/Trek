import AppIntents
import Foundation

// What the intents (Intents.swift) take and give: a project to start a thread in, the agent and
// model to start it with, and threads.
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

    /// A machine that's no longer paired takes its projects and agents along.
    static func forget(host: String) {
        let kept = load().filter { $0.host != host }
        if let data = try? JSONEncoder().encode(kept) { defaults.set(data, forKey: key) }
        let agents = loadAgents().filter { $0.host != host }
        if let data = try? JSONEncoder().encode(agents) { defaults.set(data, forKey: agentsKey) }
    }

    // MARK: Agents and models

    private static let agentsKey = "voiceAgents"

    private struct KeptAgent: Codable, Equatable {
        struct Model: Codable, Equatable {
            var id: String
            var label: String
        }
        var key: String
        var name: String
        var models: [Model]
        var machine: String
        var host: String
    }

    /// The machine's agents and their models, as it just listed them. True when they changed
    /// (voice learns the names again). This phone's are read live, never kept.
    @discardableResult
    static func remember(_ agents: [AgentOption], on link: HostLink) -> Bool {
        guard !link.isPhone else { return false }
        let before = loadAgents()
        let mine = agents.map {
            KeptAgent(key: $0.key, name: $0.name, models: $0.models.map { KeptAgent.Model(id: $0.id, label: $0.label) },
                      machine: link.name, host: link.id)
        }
        let after = before.filter { $0.host != link.id } + mine
        guard after != before else { return false }
        if let data = try? JSONEncoder().encode(after) { defaults.set(data, forKey: agentsKey) }
        return true
    }

    private static func loadAgents() -> [KeptAgent] {
        defaults.data(forKey: agentsKey).flatMap { try? JSONDecoder().decode([KeptAgent].self, from: $0) } ?? []
    }

    /// Every machine's agents: what the app has from those that listed theirs, then what was kept
    /// of the rest.
    private static func catalog() -> [KeptAgent] {
        var out: [KeptAgent] = []
        var listed = Set<String>()
        for link in Voice.app?.links ?? [] where !link.agents.isEmpty {
            listed.insert(link.id)
            out += link.agents.map {
                KeptAgent(key: $0.key, name: $0.account.map { [name = $0.name] in "\(name) · \($0)" } ?? $0.name,
                          models: $0.models.map { KeptAgent.Model(id: $0.id, label: $0.label) },
                          machine: link.isPhone ? "This \(ThisDevice.noun)" : link.name, host: link.id)
            }
        }
        return out + loadAgents().filter { !listed.contains($0.host) }
    }

    /// One entity per agent, whichever machines offer it.
    static func agents() -> [AgentEntity] {
        var order: [String] = []
        var byKey: [String: (name: String, machines: [String])] = [:]
        for a in catalog() {
            if byKey[a.key] == nil { order.append(a.key); byKey[a.key] = (a.name, []) }
            if !byKey[a.key]!.machines.contains(a.machine) { byKey[a.key]!.machines.append(a.machine) }
        }
        return order.map { AgentEntity(id: $0, name: byKey[$0]!.name, machines: Voice.list(byKey[$0]!.machines, or: false)) }
    }

    /// One entity per agent's model, whichever machines offer it.
    static func models() -> [ModelEntity] {
        var seen = Set<String>()
        var out: [ModelEntity] = []
        for a in catalog() {
            for m in a.models {
                let e = ModelEntity(agent: a.key, model: m.id, name: m.label, agentName: a.name)
                if seen.insert(e.id).inserted { out.append(e) }
            }
        }
        return out
    }

    /// An agent's name, from its key.
    static func agentName(_ key: String) -> String? { catalog().first { $0.key == key }?.name }

    /// `agents()` and `models()`, once this phone has said what it offers (`live()`).
    static func liveAgents() async -> [AgentEntity] {
        await settle()
        return agents()
    }

    static func liveModels() async -> [ModelEntity] {
        await settle()
        return models()
    }

    private static func load() -> [Kept] {
        defaults.data(forKey: key).flatMap { try? JSONDecoder().decode([Kept].self, from: $0) } ?? []
    }

    /// `projects()`, once this phone's own machine has said what it offers: iOS may have started
    /// the app just to ask, and the phone answers at once (computers' projects are kept).
    static func live() async -> [ProjectEntity] {
        await settle()
        return projects()
    }

    /// Gives this phone's own machine a moment to list what it offers: it answers at once.
    private static func settle() async {
        if let voice = try? Voice.current() {
            let clock = ContinuousClock()
            let end = clock.now + .seconds(2)
            while clock.now < end, voice.model.links.contains(where: { $0.isPhone && !$0.listed }) {
                try? await Task.sleep(for: .milliseconds(100))
            }
        }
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
        matching(said, in: all, name: \.name)
    }

    nonisolated static func matching<E>(_ said: String, in all: [E], name: (E) -> String) -> [E] {
        func fold(_ s: String) -> String {
            s.lowercased().filter { $0.isLetter || $0.isNumber }
        }
        let q = fold(said)
        guard !q.isEmpty else { return all }
        let exact = all.filter { fold(name($0)) == q }
        if !exact.isEmpty { return exact }
        let starts = all.filter { fold(name($0)).hasPrefix(q) }
        if !starts.isEmpty { return starts }
        return all.filter { fold(name($0)).contains(q) || q.contains(fold(name($0))) && !fold(name($0)).isEmpty }
    }
}

/// An agent a paired machine offers (Claude Code, Codex…), by its key: the same agent on two
/// machines is one. Known from the last list each machine sent, as projects are.
nonisolated struct AgentEntity: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Agent"
    static let defaultQuery = AgentQuery()

    let id: String
    let name: String
    /// The machines that offer it, for its subtitle.
    let machines: String

    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "\(name)", subtitle: "\(machines)")
    }
}

nonisolated struct AgentQuery: EntityStringQuery {
    func entities(for identifiers: [String]) async throws -> [AgentEntity] {
        let known = await VoiceCatalog.liveAgents()
        // A Shortcut from before ChatGPT could have several accounts names it without one.
        return identifiers.compactMap { id in known.first { $0.id == PhoneAgents.pinned(id) } }
    }

    func entities(matching string: String) async throws -> [AgentEntity] {
        VoiceCatalog.matching(string, in: await VoiceCatalog.liveAgents(), name: \.name)
    }

    func suggestedEntities() async throws -> [AgentEntity] {
        await VoiceCatalog.liveAgents()
    }
}

/// A model an agent offers, as `<agent key>|<model id>`: naming one names its agent too.
nonisolated struct ModelEntity: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Model"
    static let defaultQuery = ModelQuery()

    let id: String
    let name: String
    let agentName: String

    init(agent: String, model: String, name: String, agentName: String) {
        id = "\(agent)|\(model)"
        self.name = name
        self.agentName = agentName
    }

    init?(id: String, name: String, agentName: String) {
        guard let bar = id.firstIndex(of: "|") else { return nil }
        self.init(agent: String(id[..<bar]), model: String(id[id.index(after: bar)...]), name: name, agentName: agentName)
    }

    var agent: String { String(id.prefix { $0 != "|" }) }
    var model: String { String(id.drop { $0 != "|" }.dropFirst()) }

    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "\(name)", subtitle: "\(agentName)")
    }
}

nonisolated struct ModelQuery: EntityStringQuery {
    func entities(for identifiers: [String]) async throws -> [ModelEntity] {
        let known = await VoiceCatalog.liveModels()
        return identifiers.compactMap { id in
            let asked = ModelEntity(id: id, name: "", agentName: "")
            return known.first { $0.id == id || ($0.model == asked?.model && $0.agent == asked.map { PhoneAgents.pinned($0.agent) }) }
        }
    }

    func entities(matching string: String) async throws -> [ModelEntity] {
        VoiceCatalog.matching(string, in: await VoiceCatalog.liveModels(), name: \.name)
    }

    func suggestedEntities() async throws -> [ModelEntity] {
        await VoiceCatalog.liveModels()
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
        if let needs = t.needs, t.waitsOnYou || t.pausedAtLimit { status = needs.text }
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
