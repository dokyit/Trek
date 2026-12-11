import Foundation

/// This iPhone as a machine (docs/PHONE_STANDALONE.md): its threads are kept here and its agents
/// run here, calling providers with the user's own keys or Apple's on-device model. It answers the
/// same `ClientMessage`s with the same `ServerMessage`s a Mac does, so every screen works on it
/// unchanged, and its `welcome` lists only the optional features it serves, so nothing it can't
/// do is drawn.
final class PhoneHost: Backend {
    var onMessage: ((ServerMessage) -> Void)?
    var onState: ((ConnectionState) -> Void)?

    static let hostId = "phone"
    /// The optional requests it serves (`MacFeature`).
    static let features: [String] = [MacFeature.delete.rawValue]

    private let store: PhoneStore
    private var threads: [String: PhoneThread] = [:]
    private var subscribed: Set<String> = []
    private var notes: [Note] = []
    /// Each thread's turn under way: at most one a thread.
    private var running: [String: Task<Void, Never>] = [:]
    /// Messages waiting for a thread's turn to end, in order (queued, or steering one that's
    /// stopping), each with the agent the thread had when it was sent: the one the user agreed
    /// to send it to.
    private var pending: [String: [Pending]] = [:]
    private struct Pending { var text: String; var images: [ImageUpload]; var agent: String }
    /// Whether the user has agreed to send to an agent of this phone's (`SharingConsent`; tests
    /// give their own).
    var mayShare: (_ agent: String) -> Bool = { key in
        let recipient = SharingRecipient.onPhone(key: key, name: nil)
        return recipient.onDevice || SharingConsent.load()?.covers(recipient) == true
    }
    /// Reads the model lists of providers that have a key but no list yet (a key synced from
    /// another device): true when one was read (tests give their own).
    var refreshLists: () async -> Bool = { await PhoneModelLists.refreshMissing() }
    private var refreshing: Task<Void, Never>?
    /// Stopped: turns still wind down, but nothing more is written (a new host may own the store).
    private var retired = false
    private var keysObserver: NSObjectProtocol?
    private var localObserver: NSObjectProtocol?
    /// Where the providers come from (tests give their own).
    var provider: (_ agent: String) -> PhoneProvider? = PhoneAgents.provider(for:)
    var agents: () -> [AgentOption] = PhoneAgents.available
    /// The tools a turn may call (not Apple's on-device model's), and how a call is run (tests
    /// give their own).
    var tools: [PhoneToolSpec] = PhoneTools.all
    var toolRunner: (_ call: PhoneToolCall, _ limit: Int) async -> (output: String, failed: Bool) = { call, limit in
        await PhoneTools.run(call, limit: limit)
    }
    /// How often a streaming answer is sent on to the screen.
    var streamInterval: TimeInterval = 0.08

    let host = HostInfo(id: PhoneHost.hostId, name: ThisDevice.name, version: Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "")

    init(store: PhoneStore = PhoneStore()) {
        self.store = store
    }

    // MARK: Backend

    func start() {
        for t in store.loadAll() { threads[t.summary.id] = t }
        notes = store.loadNotes()
        // A turn the app was ended in the middle of: it ended there.
        for (tid, t) in threads where t.summary.runState == .working {
            edit(tid, push: false) { t in
                for i in t.items.indices { if case .assistant(let text, true) = t.items[i].body { t.items[i].body = .assistant(text: text, streaming: false) } }
            }
            appendItem(tid, .error("Stopped when Trek closed."))
            edit(tid, push: false) { $0.summary.runState = .idle; $0.summary.activity = nil; $0.summary.workingSince = nil; $0.summary.section = Self.resting($0.summary) }
        }
        if keysObserver == nil {
            keysObserver = NotificationCenter.default.addObserver(forName: PhoneKeys.changed, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.sendSnapshot() }
            }
        }
        if localObserver == nil {
            localObserver = NotificationCenter.default.addObserver(forName: LocalModelStore.changed, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.sendSnapshot() }
            }
        }
        onState?(.connected)
        deliver(.welcome(re: "auth", host: host, features: Self.features))
        sendSnapshot()
        readMissingLists()
    }

    /// Back in front: what's available may have changed meanwhile (Apple Intelligence turned on,
    /// a key synced from another device).
    func wake() {
        sendSnapshot()
        readMissingLists()
    }

    private func readMissingLists() {
        guard refreshing == nil, !retired else { return }
        refreshing = Task { [weak self] in
            guard let read = await self?.refreshLists() else { return }
            self?.refreshing = nil
            if read, self?.retired == false { self?.sendSnapshot() }
        }
    }
    func stop() {
        retired = true
        pending = [:]
        for task in running.values { task.cancel() }
        if let keysObserver { NotificationCenter.default.removeObserver(keysObserver) }
        keysObserver = nil
        if let localObserver { NotificationCenter.default.removeObserver(localObserver) }
        localObserver = nil
    }

    @discardableResult
    func send(_ message: ClientMessage, id: String?) -> Bool {
        take(message, id: id)
        return true
    }

    // MARK: Requests

    private func take(_ message: ClientMessage, id: String?) {
        switch message {
        case .pair, .hello:
            break
        case .ping:
            deliver(.pong(re: id))
        case .machineInfo:
            deliver(.machineInfo(re: id, MachineInfo(name: host.name, platform: ThisDevice.isPad ? "ipados" : "ios")))
        case .subscribe(let tid, let afterSeq, let limit):
            guard let t = threads[tid] else { return refuse(id, .notFound, "That thread isn't on this \(ThisDevice.noun) any more.") }
            subscribed.insert(tid)
            if let after = afterSeq, after <= t.seq, after >= (t.rewritten ?? 0) {
                deliver(.transcript(re: id, threadId: tid, reset: false, seq: t.seq, items: t.items.filter { $0.seq > after }))
            } else {
                var list = t.items
                var more = false
                if let limit, list.count > limit {
                    list = Array(list.suffix(limit))
                    more = true
                }
                deliver(.transcript(re: id, threadId: tid, reset: true, seq: t.seq, items: list, more: more))
            }
        case .transcriptBefore(let tid, let before, let limit):
            guard let all = threads[tid]?.items, let i = all.firstIndex(where: { $0.id == before }) else {
                return refuse(id, .notFound, "That item isn't in this thread any more.")
            }
            let start = max(0, i - min(limit, 500))
            deliver(.transcriptPage(re: id, threadId: tid, items: Array(all[start..<i]), more: start > 0))
        case .unsubscribe(let tid):
            subscribed.remove(tid)
        case .markSeen(let tid):
            edit(tid) { $0.summary.unseen = false }
        case .newThread(_, let agentKey, let model, let text, _, let effort, _, _, let images, _, _):
            newThread(agent: agentKey, model: model, effort: effort, text: text, images: images, id: id)
        case .send(let tid, let text, let mode, let images, _):
            guard threads[tid] != nil else { return refuse(id, .notFound, "That thread isn't on this \(ThisDevice.noun) any more.") }
            ack(id)
            guard let turn = running[tid] else { return begin(tid, text: text, images: images) }
            // Sent while it answers: it waits for the answer to end. Steering stops the answer where
            // it is, so the message is answered next with it in view (no tools to steer between).
            pending[tid, default: []].append(Pending(text: text, images: images, agent: threads[tid]?.summary.agent.key ?? ""))
            if mode != .queue { turn.cancel() }
        case .interrupt(let tid):
            ack(id)
            pending[tid] = nil
            running[tid]?.cancel()
        case .setPrefs(let tid, let agentKey, let model, let effort, _, _):
            ack(id)
            edit(tid) { t in
                if let agentKey, let a = self.agents().first(where: { $0.key == agentKey }) {
                    t.summary.agent = a.ref
                    t.summary.model = a.defaultModel
                    t.summary.modelLabel = a.models.first { $0.id == a.defaultModel }?.label
                }
                if let model {
                    t.summary.model = model
                    t.summary.modelLabel = self.agents().first { $0.key == t.summary.agent.key }?.models.first { $0.id == model }?.label
                }
                if let effort { t.summary.effort = effort }
            }
        case .threadAction(let tid, let action):
            threadAction(tid, action, id: id)
        case .turnAction(let tid, let itemId, let action, let model, _):
            turnAction(tid, itemId, action, model: model, id: id)
        case .notes:
            deliver(.notes(re: id, notes.sorted { $0.modified > $1.modified }.map(DemoMac.summary)))
        case .note(let nid):
            if let n = notes.first(where: { $0.id == nid }) { deliver(.note(re: id, n)) } else { refuse(id, .notFound, "That note isn't on this \(ThisDevice.noun) any more.") }
        case .createNote(let body):
            let n = Note(id: "n-\(UUID().uuidString.prefix(8).lowercased())", title: DemoMac.title(of: body), body: body, modified: Self.nowMs)
            guard store.saveNotes(notes + [n]) else { return refuse(id, .hostError, Self.notSaved) }
            notes.append(n)
            deliver(.note(re: id, n))
        case .saveNote(let nid, let body, let modified):
            guard let i = notes.firstIndex(where: { $0.id == nid }) else { return refuse(id, .notFound, "That note isn't on this \(ThisDevice.noun) any more.") }
            if let modified, modified != notes[i].modified {
                return refuse(id, .conflict, "This note changed since you opened it. Open it again to see the change.")
            }
            var changed = notes
            changed[i].body = body
            changed[i].title = DemoMac.title(of: body)
            changed[i].modified = Self.nowMs
            guard store.saveNotes(changed) else { return refuse(id, .hostError, Self.notSaved) }
            notes = changed
            deliver(.note(re: id, notes[i]))
        case .deleteNote(let nid):
            let kept = notes.filter { $0.id != nid }
            guard store.saveNotes(kept) else { return refuse(id, .hostError, Self.notSaved) }
            notes = kept
            ack(id)
        default:
            refuse(id, .notFound, "\(ThisDevice.name) doesn't serve that.")
        }
    }

    private func threadAction(_ tid: String, _ action: ThreadAction, id: String?) {
        guard threads[tid] != nil else { return refuse(id, .notFound, "That thread isn't on this \(ThisDevice.noun) any more.") }
        switch action {
        case .delete(let confirmed):
            guard confirmed else {
                return refuse(id, .conflict, "The thread and its transcript are deleted from this \(ThisDevice.noun). This can't be undone.")
            }
            running[tid]?.cancel()
            running[tid] = nil
            pending[tid] = nil
            threads[tid] = nil
            subscribed.remove(tid)
            store.delete(tid)
            ack(id)
            deliver(.threadRemoved(tid))
            return
        default:
            break
        }
        ack(id)
        edit(tid) { t in
            switch action {
            case .pin: t.summary.pinned = true; t.summary.section = .pinned
            case .unpin, .unsettle: t.summary.pinned = false; t.summary.section = .inbox
            case .settle, .archive: t.summary.pinned = false; t.summary.section = .settled
            case .rename(let title): t.summary.title = title
            default: break
            }
        }
    }

    // MARK: Turn actions

    private func turnAction(_ tid: String, _ itemId: String, _ action: TurnAction, model: String?, id: String?) {
        guard let t = threads[tid], let i = t.items.firstIndex(where: { $0.id == itemId }) else {
            return refuse(id, .notFound, "That message isn't in this thread any more.")
        }
        if action != .fork, running[tid] != nil { return refuse(id, .badRequest, "Stop the answer first.") }
        let isMessage = if case .user = t.items[i].body { true } else { false }
        switch action {
        case .fork:
            // From an answer: everything up to its end. From a message: what came before it.
            var end = isMessage ? i : i + 1
            while !isMessage, end < t.items.count, case .turnEnd = t.items[end].body { end += 1 }
            var copy = t
            let newId = "p-\(UUID().uuidString.prefix(8).lowercased())"
            copy.summary.id = newId
            copy.summary.title = "Fork of \(t.summary.title)"
            copy.summary.runState = .idle
            copy.summary.section = .inbox
            copy.summary.pinned = false
            copy.summary.unseen = false
            copy.summary.updatedAt = Self.nowMs
            // An answer still streaming in the original is finished as it stands in the copy.
            copy.items = t.items.prefix(end).map { item in
                guard case .assistant(let text, true) = item.body else { return item }
                return TItem(id: item.id, seq: item.seq, at: item.at, body: .assistant(text: text, streaming: false))
            }
            copy.summary.activity = nil
            copy.summary.workingSince = nil
            // Its pictures go with it, copied into its own folder.
            copy.pictures = [:]
            for item in copy.items {
                for name in t.pictures[item.id] ?? [] {
                    if let data = store.picture(name, in: tid), let kept = store.keepPicture(data, mime: Self.mime(of: name), in: newId) {
                        copy.pictures[item.id, default: []].append(kept)
                    }
                }
            }
            threads[newId] = copy
            save(newId)
            if isMessage, case .user(let text, _, _) = t.items[i].body {
                deliver(.ack(re: id, threadId: newId, text: text))
            } else {
                deliver(.ack(re: id, threadId: newId))
            }
            deliver(.thread(copy.summary))
        case .rewind:
            guard case .user(let text, _, _) = t.items[i].body else { return refuse(id, .badRequest, "Rewind from one of your messages.") }
            cut(tid, at: i)
            deliver(.ack(re: id, threadId: nil, text: text))
        case .undo, .retry:
            guard let start = t.items[...i].lastIndex(where: { if case .user = $0.body { true } else { false } }),
                  case .user(let text, _, _) = t.items[start].body else {
                return refuse(id, .badRequest, "This turn didn't start from a message of yours.")
            }
            let pictures = t.pictures[t.items[start].id] ?? []
            cut(tid, at: start)
            guard action == .retry else { return deliver(.ack(re: id, threadId: nil, text: text)) }
            ack(id)
            if let model {
                edit(tid) { t in
                    t.summary.model = model
                    t.summary.modelLabel = self.agents().first { $0.key == t.summary.agent.key }?.models.first { $0.id == model }?.label
                }
            }
            begin(tid, text: text, keeping: pictures)
        }
    }

    /// Everything from item `i` on goes; the screen gets the transcript afresh.
    private func cut(_ tid: String, at i: Int) {
        edit(tid) { t in
            let gone = t.items[i...].map(\.id)
            let goneRounds = Set(gone.compactMap { t.rounds[$0] })
            for g in gone {
                t.raw[g] = nil
                t.pictures[g] = nil
                t.calls[g] = nil
                t.rounds[g] = nil
            }
            // A round's answer kept under the round goes with its last item.
            let kept = Set(t.rounds.values)
            for r in goneRounds where !kept.contains(r) { t.raw[r] = nil }
            t.items = Array(t.items.prefix(i))
            t.seq += 1
            t.rewritten = t.seq
            t.summary.runState = .idle
            t.summary.updatedAt = Self.nowMs
        }
        if subscribed.contains(tid) { deliver(.transcriptReset(tid)) }
    }

    // MARK: Turns

    private func newThread(agent agentKey: String, model: String?, effort: String?, text: String, images: [ImageUpload], id: String?) {
        // Only the agent asked for: another would get the words without its own consent.
        guard let agent = agents().first(where: { $0.key == agentKey }) else {
            return refuse(id, .badRequest, "That model isn't available on this \(ThisDevice.noun) right now. Pick another in the model menu.")
        }
        let modelId = model.flatMap { m in agent.models.contains { $0.id == m } ? m : nil } ?? agent.defaultModel ?? agent.models.first?.id
        let now = Self.nowMs
        let tid = "p-\(UUID().uuidString.prefix(8).lowercased())"
        let summary = ThreadSummary(id: tid, title: Self.title(text), project: nil, agent: agent.ref, model: modelId,
                                    modelLabel: agent.models.first { $0.id == modelId }?.label, runState: .idle, needs: nil,
                                    section: .inbox, unseen: false, pinned: false, branch: nil, worktree: false, activity: nil,
                                    workingSince: nil, updatedAt: now, additions: 0, deletions: 0,
                                    effort: Self.effort(effort, of: agent.models.first { $0.id == modelId }))
        threads[tid] = PhoneThread(summary: summary)
        guard save(tid) else {
            threads[tid] = nil
            return refuse(id, .hostError, "This \(ThisDevice.noun) couldn't save the thread. Is its storage full?")
        }
        deliver(.ack(re: id, threadId: tid))
        deliver(.thread(summary))
        begin(tid, text: text, images: images)
    }

    private func begin(_ tid: String, text: String, images: [ImageUpload] = [], keeping kept: [String] = []) {
        // One turn a thread: anything sent meanwhile waits its turn.
        if running[tid] != nil {
            pending[tid, default: []].append(Pending(text: text, images: images, agent: threads[tid]?.summary.agent.key ?? ""))
            return
        }
        var names = kept
        for image in images {
            if let data = Data(base64Encoded: image.data), let name = store.keepPicture(data, mime: image.mime, in: tid) { names.append(name) }
        }
        let userItem = appendItem(tid, .user(text: text, images: names.count))
        if !names.isEmpty { edit(tid, push: false) { $0.pictures[userItem] = names } }
        edit(tid) { t in
            t.summary.runState = .working
            t.summary.needs = nil
            t.summary.workingSince = Self.nowMs
            t.summary.activity = "Thinking"
            t.summary.section = t.summary.pinned ? .pinned : .working
        }
        guard let t = threads[tid] else { return }
        let agentKey = t.summary.agent.key
        if !names.isEmpty, !PhoneAgents.seesPictures(agent: agentKey, model: t.summary.model) {
            let who = agentKey == PhoneAgents.onDevice ? "Apple's on-device model" : (t.summary.modelLabel ?? "This model")
            appendItem(tid, .error("\(who) can't see pictures. Pick a model that can in the model menu, then send them again."))
            settle(tid, failed: true)
            next(tid)
            return
        }
        guard let provider = provider(agentKey) else {
            let words = agentKey == PhoneAgents.onDevice
                ? "Apple Intelligence isn't available on this \(ThisDevice.noun) right now."
                : agentKey == PhoneAgents.local
                ? "No local model is ready on this \(ThisDevice.noun). Download one in Settings › \(ThisDevice.name) › Models."
                : "There's no key for \(t.summary.agent.name). Add one in Settings › \(ThisDevice.name) › Models."
            appendItem(tid, .error(words))
            settle(tid, failed: true)
            next(tid)
            return
        }
        let messages = conversation(t)
        let model = t.summary.model ?? ""
        let effort = t.summary.effort
        let started = Date()
        let tools = agentKey == PhoneAgents.onDevice ? [] : self.tools
        running[tid] = Task { [weak self] in
            await self?.run(tid, provider: provider, model: model, effort: effort, messages: messages, tools: tools, started: started)
        }
    }

    /// A turn: the provider answers; when it calls tools they run and it answers again with what
    /// they said, until it answers without calling any (or `maxRounds`).
    private func run(_ tid: String, provider: PhoneProvider, model: String, effort: String?, messages: [PhoneMessage], tools: [PhoneToolSpec], started: Date) async {
        var conversation = messages
        var failure: String?
        var refused = false
        var rounds = 0
        var capped = false
        rounds: while true {
            rounds += 1
            // After the last round of tools, one more answer with none to call: it reads what
            // they said.
            let final = rounds > Self.maxRounds
            let round = "r-\(UUID().uuidString.prefix(8).lowercased())"
            var text = ""
            var thinking = ""
            var answerId: String?
            var thinkingId: String?
            var lastSent = Date.distantPast
            var raw: String?
            var calls: [(call: PhoneToolCall, item: String)] = []
            do {
                for try await event in provider.answer(model: model, effort: effort, system: Self.system, messages: conversation, tools: tools, final: final) {
                    switch event {
                    case .reasoning(let delta):
                        thinking += delta
                        if thinkingId == nil {
                            thinkingId = appendItem(tid, .reasoning(text: thinking))
                            edit(tid, push: false) { $0.rounds[thinkingId!] = round }
                        }
                        if Date().timeIntervalSince(lastSent) >= streamInterval {
                            replaceItem(tid, thinkingId!, .reasoning(text: thinking))
                            lastSent = Date()
                        }
                    case .text(let delta):
                        text += delta
                        if answerId == nil {
                            if let thinkingId { replaceItem(tid, thinkingId, .reasoning(text: thinking)) }
                            answerId = appendItem(tid, .assistant(text: text, streaming: true))
                            edit(tid, push: false) { $0.rounds[answerId!] = round }
                            edit(tid) { $0.summary.activity = "Writing" }
                        } else if Date().timeIntervalSince(lastSent) >= streamInterval {
                            replaceItem(tid, answerId!, .assistant(text: text, streaming: true))
                            lastSent = Date()
                        }
                    case .toolCall(let call):
                        let shown = PhoneTools.title(call)
                        let item = appendItem(tid, .tool(ToolCall(callId: call.id, tool: shown.kind, title: shown.title, detail: shown.detail,
                                                                  status: .running, output: "", added: nil, removed: nil)))
                        edit(tid, push: false) { t in
                            t.rounds[item] = round
                            t.calls[item] = call
                        }
                        calls.append((call, item))
                    case .done(let r, _, _, let wasRefused):
                        raw = r
                        refused = refused || wasRefused
                    }
                }
            } catch is CancellationError {
                failure = "Interrupted"
            } catch {
                failure = error.localizedDescription
            }
            if Task.isCancelled, failure == nil { failure = "Interrupted" }
            guard threads[tid] != nil else { return }
            if let thinkingId { replaceItem(tid, thinkingId, .reasoning(text: thinking)) }
            if let answerId { replaceItem(tid, answerId, .assistant(text: text, streaming: false)) }
            if let raw, failure == nil {
                // Under the round, and under the answer for threads read by an older build.
                edit(tid, push: false) { t in
                    t.raw[round] = raw
                    if let answerId { t.raw[answerId] = raw }
                }
            }
            // A call the answer was cut off in the middle of never runs.
            if failure != nil {
                for c in calls { finishTool(tid, c.item, c.call, output: "Not run: the answer stopped.", status: .failed) }
                break rounds
            }
            guard !calls.isEmpty else { break rounds }
            if final {
                for c in calls { finishTool(tid, c.item, c.call, output: "Not run: the turn's tool rounds were used up.", status: .failed) }
                capped = true
                break rounds
            }
            edit(tid) { $0.summary.activity = calls.count == 1 ? PhoneTools.title(calls[0].call).title : "Using \(calls.count) tools" }
            var results: [PhoneMessage] = []
            for c in calls {
                if Task.isCancelled {
                    finishTool(tid, c.item, c.call, output: "Not run: stopped.", status: .failed)
                    results.append(.toolResult(c.call, output: "Not run: the user stopped the turn.", failed: true))
                    continue
                }
                let out = await toolRunner(c.call, provider.toolOutputLimit)
                guard threads[tid] != nil else { return }
                finishTool(tid, c.item, c.call, output: out.output, status: out.failed ? .failed : .done)
                results.append(.toolResult(c.call, output: out.output, failed: out.failed))
            }
            conversation.append(PhoneMessage(role: .assistant, text: text, raw: raw, calls: calls.map(\.call), reasoning: thinking.isEmpty ? nil : thinking))
            conversation.append(contentsOf: results)
            if Task.isCancelled {
                failure = "Interrupted"
                break rounds
            }
            edit(tid) { $0.summary.activity = "Thinking" }
        }
        if refused { appendItem(tid, .notice("The model declined to answer this.")) }
        if capped { appendItem(tid, .notice("Stopped after \(Self.maxRounds) rounds of tool calls. Send a message to carry on.")) }
        if let failure {
            appendItem(tid, .error(failure))
        } else {
            appendItem(tid, .turnEnd(tookSecs: max(1, Int(Date().timeIntervalSince(started).rounded()))))
        }
        running[tid] = nil
        settle(tid, failed: failure != nil && failure != "Interrupted")
        next(tid)
    }

    /// What was sent while the thread answered, next. One sent to another agent than the thread
    /// has now goes only if the user agreed to send to that one too; else it's handed back.
    private func next(_ tid: String) {
        guard running[tid] == nil, !retired, var waiting = pending[tid], !waiting.isEmpty else { return }
        let message = waiting.removeFirst()
        pending[tid] = waiting.isEmpty ? nil : waiting
        let now = threads[tid]?.summary.agent
        if let now, now.key != message.agent, !mayShare(now.key) {
            let words = message.text.isEmpty ? "" : "\n\n\(message.text)"
            appendItem(tid, .error("Not sent: this thread changed to \(now.name) after you wrote this, and you haven't agreed to send messages there. Send it again to be asked.\(words)"))
            return next(tid)
        }
        begin(tid, text: message.text, images: message.images)
    }

    /// The rounds of tools a turn takes (each one a provider answer that called tools); then
    /// one more answer, without tools, reads what the last said.
    static let maxRounds = 12

    private func finishTool(_ tid: String, _ item: String, _ call: PhoneToolCall, output: String, status: ToolStatus) {
        let shown = PhoneTools.title(call)
        replaceItem(tid, item, .tool(ToolCall(callId: call.id, tool: shown.kind, title: shown.title, detail: shown.detail,
                                             status: status, output: output, added: nil, removed: nil)))
    }

    /// The turn is over: the row rests, unread unless it's open.
    private func settle(_ tid: String, failed: Bool) {
        running[tid] = nil
        edit(tid) { t in
            t.summary.runState = failed ? .failed : .idle
            t.summary.activity = nil
            t.summary.workingSince = nil
            t.summary.unseen = !self.subscribed.contains(tid)
            t.summary.section = Self.resting(t.summary)
        }
    }

    /// The conversation so far, for the provider: messages, answers and the tools they called
    /// with what each said, in order. An answer's round (`PhoneThread.rounds`) keeps its words
    /// and calls together; threads from before rounds have one answer per item.
    func conversation(_ t: PhoneThread) -> [PhoneMessage] {
        var out: [PhoneMessage] = []
        /// The round the last assistant message came from, and the tool answers owed after it.
        var openRound: String?
        var owed: [PhoneMessage] = []
        /// What each round's answer reasoned (sent back to DeepSeek with its calls).
        var reasoned: [String: String] = [:]
        for item in t.items {
            if case .reasoning(let text) = item.body, let r = t.rounds[item.id] { reasoned[r, default: ""] += text }
        }
        func flush() {
            out.append(contentsOf: owed)
            owed = []
        }
        for item in t.items {
            let round = t.rounds[item.id]
            switch item.body {
            case .user(let text, _, _):
                flush()
                openRound = nil
                let pictures = (t.pictures[item.id] ?? []).compactMap { name -> (data: Data, mime: String)? in
                    guard let data = store.picture(name, in: t.summary.id) else { return nil }
                    return (data, Self.mime(of: name))
                }
                out.append(PhoneMessage(role: .user, text: text, pictures: pictures))
            case .assistant(let text, _):
                if let round, round == openRound, let last = out.indices.last(where: { out[$0].role == .assistant }) {
                    out[last].text += out[last].text.isEmpty ? text : "\n\n" + text
                } else if round == nil, owed.isEmpty, let last = out.last, last.role == .assistant {
                    out[out.count - 1].text += "\n\n" + text
                } else {
                    flush()
                    openRound = round
                    out.append(PhoneMessage(role: .assistant, text: text, raw: t.raw[round ?? item.id] ?? t.raw[item.id], reasoning: round.flatMap { reasoned[$0] }))
                }
            case .tool(let shown):
                guard let call = t.calls[item.id] else { continue }
                if round == nil || round != openRound {
                    flush()
                    openRound = round
                    out.append(PhoneMessage(role: .assistant, text: "", raw: round.flatMap { t.raw[$0] }, reasoning: round.flatMap { reasoned[$0] }))
                }
                out[out.count - 1].calls.append(call)
                let output = shown.status == .running ? "Not run: the turn stopped." : shown.output
                owed.append(.toolResult(call, output: output, failed: shown.status != .done))
            default:
                break
            }
        }
        flush()
        // Two messages in a row from the user (an answer that failed between them): one message.
        var merged: [PhoneMessage] = []
        for m in out {
            if let last = merged.last, last.role == m.role, m.role == .user {
                merged[merged.count - 1].text += "\n\n" + m.text
                merged[merged.count - 1].pictures += m.pictures
            } else {
                merged.append(m)
            }
        }
        return merged
    }

    // MARK: State

    @discardableResult
    private func appendItem(_ tid: String, _ body: ItemBody) -> String {
        guard var t = threads[tid] else { return "" }
        t.counter += 1
        let iid = "i\(t.counter)"
        threads[tid] = t
        putItem(tid, TItem(id: iid, seq: 0, body: body))
        return iid
    }

    private func replaceItem(_ tid: String, _ iid: String, _ body: ItemBody) {
        guard let t = threads[tid], let old = t.items.first(where: { $0.id == iid }) else { return }
        putItem(tid, TItem(id: iid, seq: 0, at: old.at, body: body))
    }

    /// Adds or replaces an item, with a fresh seq, and tells the screen if it's open.
    private func putItem(_ tid: String, _ item: TItem) {
        guard var t = threads[tid] else { return }
        var item = item
        t.seq += 1
        item.seq = t.seq
        if item.at == nil { item.at = Self.nowMs }
        if let i = t.items.firstIndex(where: { $0.id == item.id }) { t.items[i] = item } else { t.items.append(item) }
        t.summary.updatedAt = Self.nowMs
        threads[tid] = t
        // A streaming answer is saved when it ends, not at every word.
        if case .assistant(_, true) = item.body {} else if case .reasoning = item.body {} else { save(tid) }
        if subscribed.contains(tid) { deliver(.item(threadId: tid, item: item)) }
    }

    private func edit(_ tid: String, push: Bool = true, _ change: (inout PhoneThread) -> Void) {
        guard var t = threads[tid] else { return }
        change(&t)
        threads[tid] = t
        save(tid)
        if push { deliver(.thread(t.summary)) }
    }

    @discardableResult
    private func save(_ tid: String) -> Bool {
        guard !retired, let t = threads[tid] else { return false }
        return store.save(t)
    }

    private func sendSnapshot() {
        let rows = threads.values.map(\.summary).sorted { $0.updatedAt > $1.updatedAt }
        deliver(.snapshot(Snapshot(threads: rows, projects: [], agents: agents(), fullAccess: false)))
    }

    private func deliver(_ m: ServerMessage) {
        // After the caller's own work, as a connection would: a reply never arrives before the
        // request has been recorded.
        DispatchQueue.main.async { [weak self] in self?.onMessage?(m) }
    }

    private func ack(_ id: String?) { deliver(.ack(re: id, threadId: nil)) }

    private func refuse(_ id: String?, _ code: ErrorCode, _ message: String) {
        deliver(.error(re: id, code: code, message: message))
    }

    // MARK: Words

    /// The effort asked for, where the model takes it; else high, where it takes efforts at all.
    static func effort(_ asked: String?, of model: ModelOption?) -> String? {
        guard let efforts = model?.efforts else { return nil }
        if let asked, efforts.contains(asked) { return asked }
        return "high"
    }

    static var notSaved: String { "This \(ThisDevice.noun) couldn't save the note. Is its storage full?" }

    static var nowMs: Int64 { Int64(Date().timeIntervalSince1970 * 1000) }

    static func resting(_ t: ThreadSummary) -> ThreadSection {
        if t.pinned { return .pinned }
        return t.section == .settled ? .settled : .inbox
    }

    /// A thread's first title: the start of its first message.
    static func title(_ text: String) -> String {
        let words = text.split(whereSeparator: \.isWhitespace).prefix(7).joined(separator: " ")
        guard !words.isEmpty else { return "New thread" }
        let title = words.count > 60 ? String(words.prefix(60)) + "…" : words
        return title.prefix(1).uppercased() + title.dropFirst()
    }

    static func mime(of name: String) -> String {
        switch (name as NSString).pathExtension.lowercased() {
        case "png": "image/png"
        case "gif": "image/gif"
        case "webp": "image/webp"
        default: "image/jpeg"
        }
    }

    static var system: String {
        """
        You are Trek, a helpful assistant running in the Trek app on the user's \(ThisDevice.noun). \
        Answer clearly and concisely; use Markdown where it helps (lists, code blocks, tables). \
        Where you have a web_fetch tool, use it to read links the user gives or to check current facts. \
        Today is \(Date().formatted(date: .complete, time: .omitted)).
        """
    }
}
