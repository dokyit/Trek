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
    /// Each thread's turn under way.
    private var running: [String: Task<Void, Never>] = [:]
    private var keysObserver: NSObjectProtocol?
    /// Where the providers come from (tests give their own).
    var provider: (_ agent: String) -> PhoneProvider? = PhoneAgents.provider(for:)
    var agents: () -> [AgentOption] = PhoneAgents.available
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
        onState?(.connected)
        deliver(.welcome(re: "auth", host: host, features: Self.features))
        sendSnapshot()
    }

    func wake() {}
    func stop() {
        for task in running.values { task.cancel() }
        if let keysObserver { NotificationCenter.default.removeObserver(keysObserver) }
        keysObserver = nil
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
        case .newThread(_, let agentKey, let model, let text, _, _, _, _, let images, _):
            newThread(agent: agentKey, model: model, text: text, images: images, id: id)
        case .send(let tid, let text, _, let images, _):
            guard threads[tid] != nil else { return refuse(id, .notFound, "That thread isn't on this \(ThisDevice.noun) any more.") }
            ack(id)
            // Sent while it answers: the answer stops where it is, and the new message is answered
            // with it in view (an answer has no tools to steer between).
            if let turn = running[tid] {
                turn.cancel()
                after(turn) { [weak self] in self?.begin(tid, text: text, images: images) }
            } else {
                begin(tid, text: text, images: images)
            }
        case .interrupt(let tid):
            ack(id)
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
            notes.append(n)
            store.saveNotes(notes)
            deliver(.note(re: id, n))
        case .saveNote(let nid, let body, let modified):
            guard let i = notes.firstIndex(where: { $0.id == nid }) else { return refuse(id, .notFound, "That note isn't on this \(ThisDevice.noun) any more.") }
            if let modified, modified != notes[i].modified {
                return refuse(id, .conflict, "This note changed since you opened it. Open it again to see the change.")
            }
            notes[i].body = body
            notes[i].title = DemoMac.title(of: body)
            notes[i].modified = Self.nowMs
            store.saveNotes(notes)
            deliver(.note(re: id, notes[i]))
        case .deleteNote(let nid):
            notes.removeAll { $0.id == nid }
            store.saveNotes(notes)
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
            copy.items = Array(t.items.prefix(end))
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
            for g in gone {
                t.raw[g] = nil
                t.pictures[g] = nil
            }
            t.items = Array(t.items.prefix(i))
            t.seq += 1
            t.rewritten = t.seq
            t.summary.runState = .idle
            t.summary.updatedAt = Self.nowMs
        }
        if subscribed.contains(tid) { deliver(.transcriptReset(tid)) }
    }

    /// Runs `work` once `turn` has wound up.
    private func after(_ turn: Task<Void, Never>, _ work: @escaping @MainActor () -> Void) {
        Task { @MainActor in
            await turn.value
            work()
        }
    }

    // MARK: Turns

    private func newThread(agent agentKey: String, model: String?, text: String, images: [ImageUpload], id: String?) {
        let list = agents()
        guard let agent = list.first(where: { $0.key == agentKey }) ?? list.first else {
            return refuse(id, .badRequest, "Add a model in Settings › \(ThisDevice.name) to start a thread here.")
        }
        let modelId = model.flatMap { m in agent.models.contains { $0.id == m } ? m : nil } ?? agent.defaultModel ?? agent.models.first?.id
        let now = Self.nowMs
        let tid = "p-\(UUID().uuidString.prefix(8).lowercased())"
        let summary = ThreadSummary(id: tid, title: Self.title(text), project: nil, agent: agent.ref, model: modelId,
                                    modelLabel: agent.models.first { $0.id == modelId }?.label, runState: .idle, needs: nil,
                                    section: .inbox, unseen: false, pinned: false, branch: nil, worktree: false, activity: nil,
                                    workingSince: nil, updatedAt: now, additions: 0, deletions: 0,
                                    effort: agent.models.first { $0.id == modelId }?.efforts == nil ? nil : "high")
        threads[tid] = PhoneThread(summary: summary)
        save(tid)
        deliver(.ack(re: id, threadId: tid))
        deliver(.thread(summary))
        begin(tid, text: text, images: images)
    }

    private func begin(_ tid: String, text: String, images: [ImageUpload] = [], keeping kept: [String] = []) {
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
        guard let provider = provider(agentKey) else {
            let words = agentKey == PhoneAgents.onDevice
                ? "Apple Intelligence isn't available on this \(ThisDevice.noun) right now."
                : "There's no key for \(t.summary.agent.name). Add one in Settings › \(ThisDevice.name) › Models."
            appendItem(tid, .error(words))
            settle(tid, failed: true)
            return
        }
        let messages = conversation(t)
        let model = t.summary.model ?? ""
        let effort = t.summary.effort
        let started = Date()
        running[tid] = Task { [weak self] in
            await self?.run(tid, provider: provider, model: model, effort: effort, messages: messages, started: started)
        }
    }

    private func run(_ tid: String, provider: PhoneProvider, model: String, effort: String?, messages: [PhoneMessage], started: Date) async {
        var text = ""
        var thinking = ""
        var answerId: String?
        var thinkingId: String?
        var lastSent = Date.distantPast
        var failure: String?
        var refused = false
        var raw: String?
        do {
            for try await event in provider.answer(model: model, effort: effort, system: Self.system, messages: messages) {
                switch event {
                case .reasoning(let delta):
                    thinking += delta
                    if thinkingId == nil { thinkingId = appendItem(tid, .reasoning(text: thinking)) }
                    if Date().timeIntervalSince(lastSent) >= streamInterval {
                        replaceItem(tid, thinkingId!, .reasoning(text: thinking))
                        lastSent = Date()
                    }
                case .text(let delta):
                    text += delta
                    if answerId == nil {
                        if let thinkingId { replaceItem(tid, thinkingId, .reasoning(text: thinking)) }
                        answerId = appendItem(tid, .assistant(text: text, streaming: true))
                        edit(tid) { $0.summary.activity = "Writing" }
                    } else if Date().timeIntervalSince(lastSent) >= streamInterval {
                        replaceItem(tid, answerId!, .assistant(text: text, streaming: true))
                        lastSent = Date()
                    }
                case .done(let r, _, _, let wasRefused):
                    raw = r
                    refused = wasRefused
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
        if let answerId {
            replaceItem(tid, answerId, .assistant(text: text, streaming: false))
            if let raw, failure == nil { edit(tid, push: false) { $0.raw[answerId] = raw } }
        }
        if refused { appendItem(tid, .notice("The model declined to answer this.")) }
        if let failure {
            appendItem(tid, .error(failure))
        } else {
            appendItem(tid, .turnEnd(tookSecs: max(1, Int(Date().timeIntervalSince(started).rounded()))))
        }
        running[tid] = nil
        settle(tid, failed: failure != nil && failure != "Interrupted")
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

    /// The conversation so far, for the provider: messages and answers, in order.
    private func conversation(_ t: PhoneThread) -> [PhoneMessage] {
        var out: [PhoneMessage] = []
        for item in t.items {
            switch item.body {
            case .user(let text, _, _):
                let pictures = (t.pictures[item.id] ?? []).compactMap { name -> (data: Data, mime: String)? in
                    guard let data = store.picture(name, in: t.summary.id) else { return nil }
                    return (data, Self.mime(of: name))
                }
                out.append(PhoneMessage(role: .user, text: text, pictures: pictures))
            case .assistant(let text, _):
                if let last = out.last, last.role == .assistant {
                    out[out.count - 1].text += "\n\n" + text
                } else {
                    out.append(PhoneMessage(role: .assistant, text: text, raw: t.raw[item.id]))
                }
            default:
                break
            }
        }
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

    private func save(_ tid: String) {
        if let t = threads[tid] { store.save(t) }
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
        Today is \(Date().formatted(date: .complete, time: .omitted)).
        """
    }
}
