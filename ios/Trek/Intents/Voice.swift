import Foundation

/// What Trek answers when asked by voice, from Shortcuts, Spotlight or the Action button
/// (Intents.swift holds the intents; this, what they find and say). iOS may start the app in the
/// background just for one: the machines are woken and given `patience` to answer, then whatever
/// answered is used and the rest is named. Nothing waits past that (ios/docs/never-hangs.md).
///
/// Words spoken here never name a product of the phone's maker: the machine's own name is used
/// ("Studio"), and the phone is `ThisDevice.noun`.
/// The clock `Voice` waits by: the real one, or a test's run by hand.
@MainActor
struct VoiceTime {
    var now: @MainActor () -> ContinuousClock.Instant = { .now }
    var sleep: @MainActor (Duration) async -> Void = { try? await Task.sleep(for: $0) }
}

@MainActor
struct Voice {
    let model: AppModel
    /// How long the machines get to connect and list their threads. A spoken request that
    /// stays silent longer than this sounds broken.
    var patience: Duration = .seconds(10)
    /// How long an answer the Mac was sent may take before it's called lost.
    var replyPatience: Duration = .seconds(12)
    /// How long a machine's defaults (agent, model, effort) may take before its first agent is used.
    var settingsPatience: Duration = .seconds(5)
    /// The clock every wait above runs on. A test runs it by hand: on the real one, a test's
    /// wait also queues behind every other test on the main actor, so it measures the suite.
    var time = VoiceTime()

    /// The app as it runs, set as it starts (TrekApp.init), before any intent is performed.
    static var app: AppModel?

    /// The running app's, its machines started if iOS started the app just for this; or a
    /// spoken error when it isn't up yet.
    static func current() throws -> Voice {
        guard let app else { throw VoiceError("Trek is still starting. Ask again in a moment.") }
        if !app.booted { app.boot(demo: Launch.demo) }
        return Voice(model: app)
    }

    /// `current()`, for what Trek Plus gives (`PlusFeature.voice`): asking by voice, from Shortcuts
    /// or the Action button. Without it, a spoken answer saying so. StoreKit is given a moment to
    /// answer when iOS started the app just for this.
    static func plus() async throws -> Voice {
        let voice = try current()
        await voice.model.plus.settle()
        guard voice.model.allows(.voice) else { throw VoiceError(needsPlus) }
        return voice
    }

    static let needsPlus = "Asking Trek by voice or from a shortcut comes with Trek Plus. Open Trek, then Settings, Trek Plus."

    // MARK: Reaching the machines

    struct Reach {
        /// Connected, with their threads listed.
        var answered: [HostLink] = []
        /// Paired, but didn't connect in time.
        var missed: [HostLink] = []
        /// Paired, but refuse this phone now (pair again).
        var refused: [HostLink] = []

        /// What to say about the machines that couldn't be asked, if any.
        var excuse: String? { Voice.excuse(missed: missed.map(\.name), refused: refused.map(\.name)) }
    }

    /// Wakes each machine that isn't connected, and waits until every one has connected and listed its threads, refused this
    /// phone, or run out of `patience`.
    func reach(patience: Duration? = nil) async -> Reach {
        for link in model.links where link.connection != .connected { link.backend.wake() }
        let end = time.now() + (patience ?? self.patience)
        while time.now() < end, model.links.contains(where: { Self.waiting($0) }) {
            await time.sleep(.milliseconds(200))
        }
        var r = Reach()
        for link in model.links {
            if Self.ready(link) { r.answered.append(link) }
            else if Self.refuses(link) { r.refused.append(link) }
            else { r.missed.append(link) }
        }
        return r
    }

    private static func ready(_ link: HostLink) -> Bool { link.connection == .connected && link.listed }

    private static func refuses(_ link: HostLink) -> Bool {
        switch link.connection {
        case .unauthorized, .identityChanged: true
        default: false
        }
    }

    private static func waiting(_ link: HostLink) -> Bool { !ready(link) && !refuses(link) }

    /// The machines Trek knows of, or why none can be asked: nothing paired, or none answered.
    func reached() async throws -> Reach {
        let r = await reach()
        guard !model.links.isEmpty else {
            throw VoiceError("Trek isn't connected to a computer yet. Open Trek to pair one.")
        }
        // Only this phone's own threads answered while a computer was asked: say so, rather than
        // answer from half the list.
        if r.answered.allSatisfy(\.isPhone), let excuse = r.excuse { throw VoiceError(excuse) }
        return r
    }

    // MARK: What needs me

    /// The threads waiting on the user, newest first (snoozed ones wait quietly).
    static func waiting(_ threads: [ThreadSummary]) -> [ThreadSummary] {
        threads.filter { $0.waitsOnYou && $0.section != .snoozed }.sorted { $0.updatedAt > $1.updatedAt }
    }

    func whatNeedsMe() async throws -> (words: String, threads: [ThreadSummary]) {
        let r = try await reached()
        let waiting = Self.waiting(model.threads)
        let atWork = model.threads.count { $0.atWork && !$0.waitsOnYou }
        var words = Self.needsYouWords(waiting, atWork: atWork, where: place)
        if let excuse = r.excuse { words += " " + excuse }
        return (words, waiting)
    }

    static func needsYouWords(_ waiting: [ThreadSummary], atWork: Int,
                              where place: (ThreadSummary) -> String = { _ in "" }) -> String {
        switch waiting.count {
        case 0:
            let rest = atWork == 0 ? "" : atWork == 1 ? " One thread is at work." : " \(atWork) threads are at work."
            return "Nothing needs you." + rest
        case 1:
            return about(waiting[0], place: place(waiting[0]))
        default:
            let told = waiting.prefix(3).map { about($0, place: place($0)) }.joined(separator: " ")
            let more = waiting.count > 3 ? " And \(waiting.count - 3) more." : ""
            return "\(waiting.count) threads need you. " + told + more
        }
    }

    /// One waiting thread in a sentence: “Fix login” in trek wants your OK: Run ./migrate.
    static func about(_ t: ThreadSummary, place: String = "") -> String {
        let name = "“\(t.title)”\(place)"
        guard let needs = t.needs else {
            return t.runState == .failed ? "\(name) stopped with an error." : "\(name) is waiting on you."
        }
        // A sub-agent's ask is answered in its own thread: say whose it is, not its words.
        if t.needsThread != nil { return "\(name) has a sub-agent waiting on you." }
        // Typed, never spoken: anyone near would hear it.
        if needs.kind == .question, let secret = t.secret { return "\(name) needs \(secret.name). Open Trek to enter it." }
        let text = sentence(needs.text)
        switch needs.kind {
        case .approval: return "\(name) wants your OK: \(text)"
        case .question: return "\(name) asks: \(text)"
        case .failed: return "\(name) stopped: \(text)"
        case .plan, .limit: return "\(name): \(text)"
        }
    }

    /// " in trek", " in trek on Studio": where a thread is, the machine named only when there's
    /// more than one to tell apart.
    func place(_ t: ThreadSummary) -> String {
        var s = t.project.map { " in \($0.name)" } ?? ""
        if let link = model.link(for: t.id), Self.namesMachines(model.threads, links: model.links) {
            s += link.isPhone ? " on this \(ThisDevice.noun)" : " on \(link.name)"
        }
        return s
    }

    /// Whether a thread's machine is worth saying: only when the threads live on more than one
    /// (This iPhone alone, or one computer alone, goes unsaid).
    static func namesMachines(_ threads: [ThreadSummary], links: [HostLink]) -> Bool {
        Set(threads.compactMap { t in links.first { $0.owns(t.id) }?.id }).count > 1
    }

    // MARK: Is my agent done

    /// The thread last at work or last changed: the one "my agent" most likely means. Sub-agents
    /// and snoozed threads aren't it.
    static func latest(_ threads: [ThreadSummary]) -> ThreadSummary? {
        threads.filter { $0.parentId == nil && $0.section != .snoozed }
            .max { max($0.updatedAt, $0.workingSince ?? 0) < max($1.updatedAt, $1.workingSince ?? 0) }
    }

    func status(of id: String?) async throws -> (words: String, thread: ThreadSummary) {
        let r = try await reached()
        let t: ThreadSummary
        if let id {
            guard let found = model.thread(id) else {
                throw VoiceError(r.excuse ?? "That thread isn't in Trek any more.")
            }
            t = found
        } else {
            guard let found = Self.latest(model.threads) else {
                throw VoiceError(r.excuse ?? "There are no threads yet. Start one in Trek.")
            }
            t = found
        }
        return (Self.statusWords(t, place: place(t), now: Date()), t)
    }

    /// Paused at its limit, it waits on nobody and isn't done either.
    static func isDone(_ t: ThreadSummary) -> Bool { !t.atWork && !t.waitsOnYou && !t.pausedAtLimit }

    static func statusWords(_ t: ThreadSummary, place: String = "", now: Date) -> String {
        let name = "“\(t.title)”\(place)"
        if t.waitsOnYou {
            return t.runState == .failed && t.needs == nil
                ? "Not done: \(name) stopped with an error."
                : "Not yet. It's waiting on you. " + about(t, place: place)
        }
        if t.pausedAtLimit { return "Not yet. " + about(t, place: place) }
        if t.runState == .working {
            var s = "Not yet. \(name) is still working"
            if let since = t.workingSince { s += ", for \(span(from: since, to: now))" }
            if let doing = t.activity, !doing.isEmpty { s += ": \(sentence(doing))" } else { s += "." }
            return s
        }
        if t.waitsInBackground {
            return "Its turn is done, but \(name) is still waiting on work it started in the background."
        }
        var s = "Yes. \(name) finished \(ago(t.updatedAt, now: now))."
        if t.additions + t.deletions > 0 {
            s += " \(lines(t.additions)) added, \(t.deletions) removed."
        }
        return s
    }

    // MARK: Allow or deny

    /// Threads whose own approval can be answered from here (the Mac sent the request with the
    /// row: `ask`).
    static func approvals(_ threads: [ThreadSummary]) -> [ThreadSummary] {
        waiting(threads).filter { $0.needs?.kind == .approval && $0.ask != nil }
    }

    /// The approvals waiting, or why there's none to answer.
    func approvals() async throws -> [ThreadSummary] {
        let r = try await reached()
        let found = Self.approvals(model.threads)
        if found.isEmpty { throw VoiceError(Self.noApproval(model.threads, excuse: r.excuse)) }
        return found
    }

    static func noApproval(_ threads: [ThreadSummary], excuse: String?) -> String {
        let waiting = waiting(threads)
        if let old = waiting.first(where: { $0.needs?.kind == .approval && $0.ask == nil && $0.needsThread == nil }) {
            return "“\(old.title)” wants your OK, but its computer runs an older Trek. Open Trek to answer it."
        }
        var s = "Nothing is waiting for your OK."
        if let other = waiting.first { s += " " + about(other) + " Open Trek to answer it." }
        if let excuse { s += " " + excuse }
        return s
    }

    /// The longest request read out in full before an Allow: past it, it's read in the app.
    static let longestSpoken = 240

    /// What's spoken before allowing: who wants to do what, all of it. The row's own words are a
    /// summary (a command's first line); an Allow approves the whole request, so the whole of it
    /// is read. Nil when it's too long to judge by ear.
    static func askWords(_ t: ThreadSummary) -> String? {
        let summary = t.needs.map { sentence($0.text) } ?? "Something."
        let lines = (t.ask?.detail ?? "").split(whereSeparator: \.isNewline)
            .map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        let full = lines.joined(separator: "; then ")
        if full.count > longestSpoken || lines.count > 4 { return nil }
        // The summary already says all of a one-line request.
        let said = summary.lowercased().contains(full.lowercased()) || full.isEmpty
        return "\(t.agent.name) in “\(t.title)” asks: \(summary)" + (said ? "" : " In full: \(sentence(full))") + " Allow it?"
    }

    /// Sends the answer to `requestId`, the request that was read out, and waits for the machine
    /// to take it. A request the thread has moved on from since isn't answered. (What's allowed was
    /// read out whole: `askWords`.)
    func answer(_ id: String, requestId: String, allow: Bool) async throws -> String {
        guard let t = model.thread(id), let ask = t.ask else {
            throw VoiceError("That request was already answered.")
        }
        guard ask.requestId == requestId else {
            throw VoiceError("“\(t.title)” is asking something else now. Ask again to hear it.")
        }
        if let link = model.link(for: id), link.connection != .connected {
            throw VoiceError(Self.excuse(missed: [link.name], refused: []) ?? Voice.lost)
        }
        if let failed = await send(.answer(threadId: id, requestId: ask.requestId, response: .approval(allow ? .allow : .deny, read: true))) {
            throw VoiceError(failed)
        }
        return allow ? "Allowed. \(t.agent.name) carries on." : "Denied. \(t.agent.name) won't do it."
    }

    // MARK: Start a thread

    /// `agent` and `model`: what was named (an agent's key, a model's id), else what the machine's
    /// own New thread starts with. A model alone means the agent it belongs to.
    func startThread(project id: String, task: String, agent named: String? = nil, model chosen: String? = nil) async throws -> String {
        let words = task.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !words.isEmpty else { throw VoiceError("Say what the agent should do.") }
        let r = try await reached()
        guard let link = model.link(for: id) else {
            throw VoiceError("Trek isn't connected to that project's computer any more.")
        }
        guard Self.ready(link) else {
            throw VoiceError(Self.excuse(missed: r.missed.contains { $0 === link } ? [link.name] : [],
                                         refused: r.refused.contains { $0 === link } ? [link.name] : []) ?? Voice.lost)
        }
        // `<machine>:` is no project, as the New thread sheet has it: how threads start on this
        // phone, which lists no projects.
        let projectless = id == link.qualified("")
        let project = model.project(id)
        guard projectless || project != nil else {
            throw VoiceError("\(link.name) doesn't list that project any more.")
        }
        // The agent, model and effort the machine's own New thread would start with.
        if link.macSettings == nil, !link.isPhone {
            model.loadSettings(on: link)
            let end = time.now() + settingsPatience
            while link.macSettings == nil, time.now() < end { await time.sleep(.milliseconds(100)) }
            // Never another agent than the one the machine starts with, unless one was named.
            guard link.macSettings != nil || named != nil else {
                throw VoiceError("\(link.name) didn't say which agent it starts new threads with. Try again, or start it in Trek.")
            }
        }
        let pick = try Self.startChoice(on: link, agent: named, model: chosen)
        let start = pick.start
        let agent = pick.agent
        // The question the composer asks before anything leaves the phone can't be asked by
        // voice: it's asked in the app, once.
        let recipient: SharingRecipient = link.isPhone ? .onPhone(key: agent.key, name: agent.name) : .of(agent.ref)
        guard model.sharingAllowed(recipient, on: link) else {
            throw VoiceError("Trek asks once before your words go to \(agent.name). Open Trek and start a thread there first.")
        }
        let message = ClientMessage.newThread(projectId: id, agent: agent.key,
                                              model: start.model ?? ModelNaming.defaultModel(agent)?.id, text: words,
                                              worktree: project?.isRepo ?? false, effort: start.effort, access: nil, plan: false,
                                              images: [], files: [])
        if let failed = await send(message) { throw VoiceError(failed) }
        var where_ = project.map { " in \($0.name)" } ?? ""
        if link.isPhone { where_ += " on this \(ThisDevice.noun)" }
        else if model.links.count(where: { !$0.isPhone }) > 1 || projectless { where_ += " on \(link.name)" }
        let with = pick.named.map { "\(agent.name), \($0)" } ?? agent.name
        return "Started “\(Self.clip(words))”\(where_) with \(with)."
    }

    /// What a thread starts with on `link`: the agent and model named, checked against what the
    /// machine offers, or its own New thread's. `named`: the model's label, when one was named.
    static func startChoice(on link: HostLink, agent key: String?, model id: String?) throws
        -> (agent: AgentOption, start: NewThreadStart.Choice, named: String?) {
        let defaults = NewThreadStart.choice(agents: link.agents, settings: link.macSettings)
        // A model alone: the agent of this machine's that offers it.
        let wanted = key.map { PhoneAgents.pinned($0) } ?? id.flatMap { id in link.agents.first { !$0.unchosen && $0.models.contains { ModelNaming.same(id, $0.id) } }?.key }
            ?? (id == nil ? nil : "")
        guard let wanted else {
            guard let agent = link.agents.first(where: { $0.key == defaults.agent }) else {
                throw VoiceError("\(link.name) has no agent set up yet. Open Trek there to add one.")
            }
            return (agent, defaults, nil)
        }
        guard let agent = link.agents.first(where: { $0.key == wanted }) else {
            if wanted.isEmpty { throw VoiceError("No agent on \(link.name) offers that model.") }
            let name = VoiceCatalog.agentName(wanted) ?? "That agent"
            let offered = list(link.agents.map(\.name), or: false)
            throw VoiceError("\(name) isn't set up on \(link.name)." + (offered.isEmpty ? "" : " It has \(offered)."))
        }
        guard let id else {
            // The machine's own defaults when it's the agent it starts with anyway.
            if agent.key == defaults.agent { return (agent, defaults, nil) }
            return (agent, NewThreadStart.Choice(agent: agent.key), nil)
        }
        guard let model = agent.models.first(where: { ModelNaming.same(id, $0.id) }) else {
            throw VoiceError("\(agent.name) on \(link.name) doesn't offer that model.")
        }
        // The machine's effort, where the model takes it.
        let effort = link.macSettings?.defaultEffort
        let start = NewThreadStart.Choice(agent: agent.key, model: model.id,
                                          effort: effort.flatMap { (model.efforts ?? []).contains($0) ? $0 : nil })
        return (agent, start, model.label)
    }

    // MARK: Sending

    static var nowhereToStart: String {
        "There's nowhere to start a thread yet. Open Trek to pair a computer or set up a model on this \(ThisDevice.noun)."
    }

    static let lost = "Trek didn't hear back in time. Open Trek to check whether it went through."

    /// Sends `message` and waits for the machine to take or refuse it: nil, or why it didn't go.
    /// Never longer than `replyPatience`, whatever the link does.
    func send(_ message: ClientMessage) async -> String? {
        if case .failure(let why) = await call(message, take: { _ in true }) { return why.text }
        return nil
    }

    // MARK: Words

    /// Why some machines weren't asked, naming them.
    static func excuse(missed: [String], refused: [String]) -> String? {
        var parts: [String] = []
        if !missed.isEmpty {
            parts.append("Couldn't reach \(list(missed)) in time. Check that Trek is open there, and that this \(ThisDevice.noun) is on the same network or Tailscale.")
        }
        for name in refused {
            parts.append("\(name) no longer knows this \(ThisDevice.noun). Open Trek to pair again.")
        }
        return parts.isEmpty ? nil : parts.joined(separator: " ")
    }

    static func list(_ names: [String]) -> String {
        switch names.count {
        case 0: return ""
        case 1: return names[0]
        default: return names.dropLast().joined(separator: ", ") + " or " + names.last!
        }
    }

    /// Ends with a full stop unless it ends a sentence already.
    static func sentence(_ s: String) -> String {
        let t = s.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let last = t.last else { return t }
        return ".?!…".contains(last) ? t : t + "."
    }

    /// A task said back, cut at a word near 60 characters.
    static func clip(_ s: String, to limit: Int = 60) -> String {
        guard s.count > limit else { return s }
        let cut = s.prefix(limit)
        let word = cut.lastIndex(of: " ").map { cut[..<$0] } ?? cut
        return word + "…"
    }

    static func lines(_ n: Int) -> String { n == 1 ? "1 line" : "\(n) lines" }

    /// "4 minutes", "an hour", "2 hours".
    static func span(from ms: Int64, to now: Date) -> String {
        let seconds = max(0, now.timeIntervalSince1970 - Double(ms) / 1000)
        let f = DateComponentsFormatter()
        f.unitsStyle = .full
        f.maximumUnitCount = 1
        f.allowedUnits = seconds < 60 ? [.second] : seconds < 3600 ? [.minute] : seconds < 86_400 ? [.hour] : [.day]
        return f.string(from: seconds) ?? "a while"
    }

    /// "2 minutes ago", "yesterday".
    static func ago(_ ms: Int64, now: Date) -> String {
        let then = Date(timeIntervalSince1970: Double(ms) / 1000)
        if now.timeIntervalSince(then) < 45 { return "just now" }
        let f = RelativeDateTimeFormatter()
        f.unitsStyle = .full
        return f.localizedString(for: then, relativeTo: now)
    }
}

/// What Trek says when it can't do what was asked: spoken as it is.
nonisolated struct VoiceError: Error, CustomLocalizedStringResourceConvertible {
    let text: String
    init(_ text: String) { self.text = text }
    var localizedStringResource: LocalizedStringResource { LocalizedStringResource(stringLiteral: text) }
}
