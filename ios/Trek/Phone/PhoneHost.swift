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
    static let features: [String] = [MacFeature.delete, .limitActions, .continueOnAccount, .queueAction, .queueSend, .typing].map(\.rawValue)

    private let store: PhoneStore
    private var threads: [String: PhoneThread] = [:]
    private var subscribed: Set<String> = []
    private var notes: [Note] = []
    /// Each thread's turn under way: at most one a thread.
    private var running: [String: Task<Void, Never>] = [:]
    /// Told when a thread has messages for its composer (`takeUnsent`).
    var hasUnsent: ((_ thread: String) -> Void)?
    /// Who an agent of this phone's sends to, as a yes names them: a server of the user's own is its
    /// address, which can change while the agent stays (tests give their own).
    var recipient: (_ agent: String) -> String = { SharingRecipient.onPhone(key: $0, name: nil).id }
    /// Whether the user has agreed to send to an agent of this phone's (`SharingConsent`; tests
    /// give their own).
    var mayShare: (_ agent: String) -> Bool = { key in
        let recipient = SharingRecipient.onPhone(key: key, name: nil)
        return recipient.onDevice || SharingConsent.load()?.covers(recipient) == true
    }
    /// Reads the model lists of providers that have a key but no list yet (a key synced from
    /// another device): true when one was read (tests give their own).
    var refreshLists: () async -> Bool = {
        async let chatGPT = ChatGPTAccounts.refreshModels()
        async let keys = PhoneModelLists.refreshMissing()
        return await (chatGPT, keys) != (false, false)
    }
    private var refreshing: Task<Void, Never>?
    /// Which agents were told of typing, and when.
    private var readyTold = TypingPace()
    /// Stopped: turns still wind down, but nothing more is written (a new host may own the store).
    private var retired = false
    private var keysObserver: NSObjectProtocol?
    private var localObserver: NSObjectProtocol?
    private var limitsObserver: NSObjectProtocol?
    /// Where the providers come from (tests give their own).
    var provider: (_ agent: String) -> PhoneProvider? = PhoneAgents.provider(for:)
    var agents: () -> [AgentOption] = PhoneAgents.available
    var pinned: (_ agent: String) -> String = { PhoneAgents.pinned($0) }
    /// The tools a turn may call (not Apple's on-device model's), asked as each turn starts: the
    /// app gives none without Trek Plus (`PlusFeature.webPages`). And how a call is run (tests
    /// give their own).
    var tools: () -> [PhoneToolSpec] = { PhoneTools.all }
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
        pinAccounts()
        // A turn the app was ended in the middle of: it ended there.
        for (tid, t) in threads where t.summary.runState == .working {
            edit(tid, push: false) { t in
                for i in t.items.indices { if case .assistant(let text, true) = t.items[i].body { t.items[i].body = .assistant(text: text, streaming: false) } }
            }
            appendItem(tid, .error("Stopped when Trek closed."))
            edit(tid, push: false) { $0.summary.runState = .idle; $0.summary.activity = nil; $0.summary.workingSince = nil; $0.summary.section = Self.resting($0.summary) }
        }
        // What waited then never goes by itself: it's for the user to send.
        for tid in threads.keys { giveBack(tid, push: false) }
        if keysObserver == nil {
            keysObserver = NotificationCenter.default.addObserver(forName: PhoneKeys.changed, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated {
                    self?.pinAccounts()
                    self?.sendSnapshot()
                }
            }
        }
        if localObserver == nil {
            localObserver = NotificationCenter.default.addObserver(forName: LocalModelStore.changed, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.sendSnapshot() }
            }
        }
        if limitsObserver == nil {
            limitsObserver = NotificationCenter.default.addObserver(forName: PhoneLimits.changed, object: nil, queue: .main) { [weak self] _ in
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
        for task in running.values { task.cancel() }
        if let keysObserver { NotificationCenter.default.removeObserver(keysObserver) }
        keysObserver = nil
        if let localObserver { NotificationCenter.default.removeObserver(localObserver) }
        localObserver = nil
        if let limitsObserver { NotificationCenter.default.removeObserver(limitsObserver) }
        limitsObserver = nil
    }

    /// Threads from before ChatGPT could have several accounts stay on the one they've been on.
    private func pinAccounts() {
        var now: [String: String] = [:]
        for (tid, t) in threads where PhoneAgents.isChatGPT(t.summary.agent.key) {
            let was = t.summary.agent.key, key = now[was] ?? pinned(was)
            now[was] = key
            if key != t.summary.agent.key { edit(tid, push: false) { $0.summary.agent.key = key } }
        }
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
        case .typing(let tid):
            if let t = threads[tid] { getReady(t.summary.agent.key, since: Self.began(t)) }
        case .markSeen(let tid):
            edit(tid) { $0.summary.unseen = false }
        case .newThread(_, let agentKey, let model, let text, _, let effort, _, _, let images, _, _, _):
            newThread(agent: agentKey, model: model, effort: effort, text: text, images: images, id: id)
        case .send(let tid, let text, let mode, let images, _):
            guard threads[tid] != nil else { return refuse(id, .notFound, "That thread isn't on this \(ThisDevice.noun) any more.") }
            ack(id)
            guard let turn = running[tid] else { return begin(tid, text: text, images: images) }
            // Sent while it answers: it waits for the answer to end. Steering stops the answer where
            // it is, so the message is answered next with it in view (no tools to steer between).
            hold(tid, text: text, images: images, push: mode == .queue)
            if mode != .queue { turn.cancel() }
        case .queueAction(let tid, let index, let reset, let text, let edit):
            guard !reset, isWaiting(tid, index, text) else { return refuse(id, .conflict, Self.notWaiting) }
            if let edit {
                self.edit(tid) { $0.waiting[index].text = edit }
                return ack(id)
            }
            // Its words go back in the answer, as a computer's do; its pictures beside them.
            guard let words = threads[tid]?.waiting[index].words else { return }
            self.edit(tid) { t in
                let message = t.waiting.remove(at: index)
                Self.keepPictures(of: message, in: &t)
            }
            deliver(.ack(re: id, threadId: nil, text: words.isEmpty ? nil : words))
            hasUnsent?(tid)
        case .queueSend(let tid, let index, let text, let read):
            guard !read, isWaiting(tid, index, text) else { return refuse(id, .conflict, Self.notWaiting) }
            // As steering does: the answer stops where it is, and this one goes before the rest.
            edit(tid, push: false) { $0.waiting.insert($0.waiting.remove(at: index), at: 0) }
            ack(id)
            running[tid]?.cancel()
        case .interrupt(let tid):
            ack(id)
            giveBack(tid)
            running[tid]?.cancel()
        case .setPrefs(let tid, let agentKey, let model, let effort, _, _, _):
            ack(id)
            edit(tid) { t in
                let before = (t.summary.agent.key, t.summary.model)
                if let agentKey, let a = self.agents().first(where: { $0.key == agentKey }) {
                    if a.key != t.summary.agent.key { Self.unpause(&t.summary) }
                    t.summary.agent = a.ref
                    t.summary.model = a.defaultModel
                    t.summary.modelLabel = a.models.first { $0.id == a.defaultModel }?.label
                }
                if let model {
                    t.summary.model = model
                    t.summary.modelLabel = self.agents().first { $0.key == t.summary.agent.key }?.models.first { $0.id == model }?.label
                }
                if (t.summary.agent.key, t.summary.model) != before { Self.forgetDeclined(&t) }
                if let effort { t.summary.effort = effort }
                // Another model may not take the effort the last one had.
                if agentKey != nil || model != nil { t.summary.effort = self.effort(for: t) }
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
            threads[tid] = nil
            subscribed.remove(tid)
            store.delete(tid)
            ack(id)
            deliver(.threadRemoved(tid))
            return
        case .tryAgain:
            return carryOn(tid, as: nil, id: id)
        case .continueOnAccount(let account):
            guard let account else { return refuse(id, .badRequest, "That account isn't on this \(ThisDevice.noun).") }
            return carryOn(tid, as: account, id: id)
        case .resumeAtReset, .cancelResume, .snoozeUntilReset:
            return refuse(id, .notFound, "\(ThisDevice.name) doesn't serve that.")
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

    // MARK: At a limit

    /// Runs the turn that stopped at a limit again: on the thread's account, or on `account`,
    /// another of the same service, which the thread is on from then. Only ever asked for by the
    /// user: a thread never moves to another plan by itself.
    private func carryOn(_ tid: String, as account: String?, id: String?) {
        guard let t = threads[tid], running[tid] == nil else { return refuse(id, .conflict, "It's answering already.") }
        if let account, account != t.summary.agent.key {
            guard AccountKey.base(account) == AccountKey.base(t.summary.agent.key),
                  let agent = agents().first(where: { $0.key == account }) else {
                return refuse(id, .conflict, "That account isn't set up on this \(ThisDevice.noun) any more.")
            }
            guard mayShare(account) else { return refuse(id, .conflict, "Send a message to be asked about sending there first.") }
            edit(tid) { t in
                t.summary.agent = agent.ref
                // The same model where that account has it.
                let model = agent.models.first { $0.id == t.summary.model } ?? agent.models.first { $0.id == agent.defaultModel }
                t.summary.model = model?.id
                t.summary.modelLabel = model?.label
                t.summary.effort = Self.effort(t.summary.effort, of: model)
            }
            appendItem(tid, .notice("Continued on \(agent.account ?? agent.name)"))
        }
        ack(id)
        work(tid)
    }

    /// Another account of `agent`'s service that hasn't run out, for "Continue on …".
    private func other(than agent: String, among agents: [AgentOption]) -> OtherAccount? {
        let out = PhoneLimits.out()
        let next = agents.first { $0.key != agent && AccountKey.base($0.key) == AccountKey.base(agent) && !out.contains($0.key) }
        return next.map { OtherAccount(account: $0.key, label: $0.account ?? $0.name) }
    }

    private static func unpause(_ s: inout ThreadSummary) {
        s.pause = nil
        if s.needs?.kind == .limit { s.needs = nil }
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
            Self.unpause(&copy.summary)
            copy.waiting = []
            copy.unsent = []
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
                    let before = t.summary.model
                    t.summary.model = model
                    t.summary.modelLabel = self.agents().first { $0.key == t.summary.agent.key }?.models.first { $0.id == model }?.label
                    // Another model reads an earlier question as it was asked.
                    if model != before { Self.forgetDeclined(&t) }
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
            t.declined.removeAll(where: gone.contains)
            t.leftOut.removeAll(where: gone.contains)
            // A round's answer kept under the round goes with its last item.
            let kept = Set(t.rounds.values)
            for r in goneRounds where !kept.contains(r) { t.raw[r] = nil }
            t.items = Array(t.items.prefix(i))
            t.seq += 1
            t.rewritten = t.seq
            t.summary.runState = .idle
            Self.unpause(&t.summary)
            t.summary.updatedAt = Self.nowMs
        }
        if subscribed.contains(tid) { deliver(.transcriptReset(tid)) }
    }

    // MARK: Turns

    private func newThread(agent agentKey: String, model: String?, effort: String?, text: String, images: [ImageUpload], id: String?) {
        // Only the agent asked for: another would get the words without its own consent.
        let agentKey = pinned(agentKey)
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

    /// A message for `agentKey` is being typed: what answers it gets ready (`PhoneProvider.getReady`),
    /// where the user has agreed to send to it.
    func getReady(_ agentKey: String, since: Date = Date()) {
        let key = pinned(agentKey)
        // A server the user added hears nothing early: whatever reaches it may start a machine they pay for.
        guard CustomServers.server(agent: key) == nil, mayShare(key), readyTold.due(key), let provider = provider(key) else { return }
        provider.getReady(system: Self.system(tools: key == PhoneAgents.onDevice ? [] : tools(), since: since))
    }

    private func begin(_ tid: String, text: String, images: [ImageUpload] = [], keeping kept: [String] = []) {
        // One turn a thread: anything sent meanwhile waits its turn.
        if running[tid] != nil {
            return hold(tid, text: text, images: images, keeping: kept)
        }
        put(tid, text: text, images: images, keeping: kept)
        work(tid)
    }

    /// The user's message in the thread, its pictures kept.
    private func put(_ tid: String, text: String, images: [ImageUpload], keeping kept: [String] = []) {
        let names = kept + keep(images, in: tid)
        let userItem = appendItem(tid, .user(text: text, images: names.count))
        if !names.isEmpty { edit(tid, push: false) { $0.pictures[userItem] = names } }
    }

    /// Keeps `images` in the thread's folder: their file names.
    private func keep(_ images: [ImageUpload], in tid: String) -> [String] {
        images.compactMap { image in
            Data(base64Encoded: image.data).flatMap { store.keepPicture($0, mime: image.mime, in: tid) }
        }
    }

    // MARK: Waiting messages

    /// The message waits for the turn to end, saved with the thread.
    private func hold(_ tid: String, text: String, images: [ImageUpload], keeping kept: [String] = [], push: Bool = true) {
        let message = WaitingMessage(text: text, pictures: kept + keep(images, in: tid), recipient: recipient(threads[tid]?.summary.agent.key ?? ""))
        edit(tid, push: push) { $0.waiting.append(message) }
    }

    /// What waits in `tid` won't go by itself any more: it's for the composer.
    private func giveBack(_ tid: String, push: Bool = true) {
        guard let t = threads[tid], !t.waiting.isEmpty || !t.unsent.isEmpty else { return }
        if !t.waiting.isEmpty {
            edit(tid, push: push) { t in
                t.unsent += t.waiting
                t.waiting = []
            }
        }
        hasUnsent?(tid)
    }

    /// The pictures of a message whose words went elsewhere, for the composer.
    private static func keepPictures(of message: WaitingMessage, in t: inout PhoneThread) {
        guard !message.pictures.isEmpty else { return }
        t.unsent.append(WaitingMessage(text: "", pictures: message.pictures, recipient: message.recipient))
    }

    /// Hands `place` the thread's unsent messages, in order, as one: it's done with them once it
    /// returns, and they're gone from here only then.
    func takeUnsent(_ tid: String, _ place: (_ text: String, _ pictures: [Data]) -> Void) {
        guard let unsent = threads[tid]?.unsent, !unsent.isEmpty else { return }
        let pictures = unsent.flatMap(\.pictures)
        place(unsent.map(\.words).filter { !$0.isEmpty }.joined(separator: "\n\n"), pictures.compactMap { store.picture($0, in: tid) })
        edit(tid, push: false) { $0.unsent = [] }
        // One that got into the thread too, as Trek was ended, is still shown there.
        let shown = Set(threads[tid]?.pictures.values.flatMap { $0 } ?? [])
        for name in pictures where !shown.contains(name) { store.deletePicture(name, in: tid) }
    }

    /// Answers the thread as it stands.
    private func work(_ tid: String) {
        edit(tid) { t in
            t.summary.agent.key = self.pinned(t.summary.agent.key)
            t.summary.runState = .working
            Self.unpause(&t.summary)
            t.summary.needs = nil
            t.summary.workingSince = Self.nowMs
            t.summary.activity = "Thinking"
            t.summary.section = t.summary.pinned ? .pinned : .working
        }
        guard let t = threads[tid] else { return }
        let agentKey = t.summary.agent.key
        let asked = t.items.last { if case .user = $0.body { true } else { false } }
        if let asked, t.pictures[asked.id]?.isEmpty == false, !PhoneAgents.seesPictures(agent: agentKey, model: t.summary.model) {
            let who = agentKey == PhoneAgents.onDevice ? "Apple's on-device model" : (t.summary.modelLabel ?? "This model")
            appendItem(tid, .error("\(who) can't see pictures. Pick a model that can in the model menu, then send them again."))
            settle(tid, failed: true)
            next(tid)
            return
        }
        guard var provider = provider(agentKey) else {
            let words = switch AccountKey.base(agentKey) {
            case PhoneAgents.onDevice: "Apple Intelligence isn't available on this \(ThisDevice.noun) right now."
            case PhoneAgents.local: "No local model is ready on this \(ThisDevice.noun). Download one in Settings › \(ThisDevice.name)."
            default: gone(agentKey, t.summary.agent.name)
            }
            appendItem(tid, .error(words))
            settle(tid, failed: true)
            next(tid)
            return
        }
        if var chat = provider as? OpenAIChatProvider {
            chat.conversation = tid
            provider = chat
        }
        var messages = conversation(t)
        // An answer that stopped part way, carried on with: no provider takes a conversation that
        // ends with its own words.
        if let last = messages.last, last.role == .assistant { messages.append(PhoneMessage(role: .user, text: "Carry on from where you stopped.")) }
        let model = t.summary.model ?? ""
        let effort = effort(for: t)
        let started = Date()
        let tools = agentKey == PhoneAgents.onDevice ? [] : self.tools()
        running[tid] = Task { [weak self, provider, messages] in
            await self?.run(tid, agent: agentKey, provider: provider, model: model, effort: effort, messages: messages, tools: tools, started: started)
        }
    }

    /// Why a thread's account answers nothing: signed out, or not here any more. Another one of the
    /// same service is never used in its place: the user picks it.
    private func gone(_ agent: String, _ name: String) -> String {
        if PhoneAgents.signedOut(agent) {
            return PhoneAgents.isChatGPT(agent) ? ChatGPTService.signedOut.message : SignIns.endedWords(AccountKey.base(String(agent.dropFirst(7)))).message
        }
        guard agents().contains(where: { AccountKey.base($0.key) == AccountKey.base(agent) }) else {
            return "\(name) isn't set up on this \(ThisDevice.noun) any more. Add it again in Settings › \(ThisDevice.name)."
        }
        return "The \(name) account this thread was on isn't on this \(ThisDevice.noun) any more. Pick another in the model menu to carry on."
    }

    /// A turn: the provider answers; when it calls tools they run and it answers again with what
    /// they said, until it answers without calling any (or `maxRounds`).
    private func run(_ tid: String, agent: String, provider: PhoneProvider, model: String, effort: String?, messages: [PhoneMessage], tools: [PhoneToolSpec], started: Date) async {
        var conversation = messages
        var failure: String?
        var limit: PhoneLimitReached?
        var tokens = 0
        var refused: String?
        /// Stopped by the provider's safety check, which the model is told of afterwards.
        var stopped = false
        let system = Self.system(tools: tools, since: threads[tid].map(Self.began) ?? started)
        var rounds = 0
        var capped = false
        rounds: while true {
            rounds += 1
            // Its account was signed out or removed as tools ran: nothing more is asked with it.
            if rounds > 1, self.provider(agent) == nil {
                failure = gone(agent, threads[tid]?.summary.agent.name ?? "This model")
                break
            }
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
                for try await event in provider.answer(model: model, effort: effort, system: system, messages: conversation, tools: tools, final: final) {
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
                    case .notice(let words):
                        // What came before it is finished; what follows is an item of its own.
                        if let thinkingId { replaceItem(tid, thinkingId, .reasoning(text: thinking)) }
                        if let answerId { replaceItem(tid, answerId, .assistant(text: text, streaming: false)) }
                        (thinkingId, answerId, thinking, text) = (nil, nil, "", "")
                        appendItem(tid, .notice(words))
                    case .declined(let words):
                        refused = words
                        stopped = true
                    case .done(let r, let read, let wrote, let wasRefused):
                        raw = r
                        tokens += read + wrote
                        if wasRefused { refused = refused ?? "The model declined to answer this." }
                    }
                }
            } catch is CancellationError {
                failure = "Interrupted"
            } catch {
                failure = error.localizedDescription
                limit = error as? PhoneLimitReached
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
            if refused != nil {
                for c in calls { finishTool(tid, c.item, c.call, output: "Not run: the answer was stopped.", status: .failed) }
                // An earlier stopped turn can be what had this one stopped: leave it out, and ask
                // once more. There's none left the next time. Work done in it stays.
                if stopped, leaveOutDeclined(tid, round: round), let t = threads[tid] {
                    refused = nil
                    stopped = false
                    appendItem(tid, .notice("This answer was stopped by the safety check too, so Trek is asking again without the earlier message it stopped. That message is out of the conversation from here on."))
                    conversation = self.conversation(t)
                    continue rounds
                }
                if stopped, let t = threads[tid], !Self.stoppedSinceAnswer(t).isEmpty { refused? += AnthropicStream.declinedAgain }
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
                // Only what this turn was given: a conversation that used a tool before can have the
                // model ask for it again.
                let out = tools.contains { $0.name == c.call.name }
                    ? await toolRunner(c.call, provider.toolOutputLimit)
                    : (output: "There is no tool called \(c.call.name) in this thread.", failed: true)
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
        if let refused {
            let item = appendItem(tid, .notice(refused))
            if stopped { edit(tid, push: false) { $0.declined.append(item) } }
        }
        if capped { appendItem(tid, .notice("Stopped after \(Self.maxRounds) rounds of tool calls. Send a message to carry on.")) }
        let onService = agent != PhoneAgents.onDevice && agent != PhoneAgents.local
        if onService, tokens > 0 { PhoneTally.add(agent, tokens: tokens) }
        // The user moved the thread to another account or model as it answered: that one has room.
        let moved = threads[tid]?.summary.agent.key != agent
        if let limit {
            PhoneLimits.mark(agent, until: limit.resets)
            let resets = limit.resets.map { Int64($0.timeIntervalSince1970 * 1000) }
            appendItem(tid, .limit(text: limit.words, resetsAt: resets))
            if !moved { edit(tid, push: false) { t in
                t.summary.pause = LimitPause(resetsAt: resets, resume: false, wrapped: false, otherAccount: self.other(than: agent, among: self.agents()))
                t.summary.needs = Needs(kind: .limit, text: "Usage limit reached")
            } }
        } else if let failure {
            appendItem(tid, .error(failure))
        } else {
            PhoneLimits.clear(agent)
            appendItem(tid, .turnEnd(tookSecs: max(1, Int(Date().timeIntervalSince(started).rounded()))))
        }
        running[tid] = nil
        settle(tid, failed: limit == nil && failure != nil && failure != "Interrupted")
        guard limit != nil, !moved else { return next(tid) }
        // At a limit what waits is put in the thread, not sent: it would only stop there too. It's
        // answered with the rest once the user carries on.
        let waiting = threads[tid]?.waiting ?? []
        for m in waiting { put(tid, text: m.text, images: [], keeping: m.pictures) }
        if !waiting.isEmpty { edit(tid) { $0.waiting = [] } }
    }

    /// What was sent while the thread answered, next. One written for another recipient than the
    /// thread has now goes only if the user agreed to send there too; else it's handed back.
    private func next(_ tid: String) {
        guard running[tid] == nil, !retired, let message = threads[tid]?.waiting.first else { return }
        let now = threads[tid]?.summary.agent
        if let now, recipient(now.key) != message.recipient, !mayShare(now.key) {
            let words = message.text.isEmpty ? "" : "\n\n\(message.text)"
            appendItem(tid, .error("Not sent: this thread changed to \(now.name) after you wrote this, and you haven't agreed to send messages there. Send it again to be asked.\(words)"))
            edit(tid) { t in
                t.waiting.removeFirst()
                Self.keepPictures(of: message, in: &t)
            }
            hasUnsent?(tid)
            return next(tid)
        }
        // In the thread before it's off the list: wherever Trek is ended, it's in one of them.
        put(tid, text: message.text, images: [], keeping: message.pictures)
        edit(tid, push: false) { $0.waiting.removeFirst() }
        work(tid)
    }

    /// The rounds of tools a turn takes (each one a provider answer that called tools); then
    /// one more answer, without tools, reads what the last said.
    static let maxRounds = 12

    /// Leaves the turns stopped before this one, and what this one's stopped `round` wrote, out of
    /// what the model gets. False when there's none that got nowhere: work done stays.
    private func leaveOutDeclined(_ tid: String, round: String) -> Bool {
        guard let t = threads[tid] else { return false }
        var gone = Self.stoppedSinceAnswer(t).filter { turn in !turn.contains { Self.answered($0, t) } }.flatMap { $0 }
        guard !gone.isEmpty else { return false }
        gone += t.items.map(\.id).filter { t.rounds[$0] == round }
        edit(tid, push: false) { t in
            t.leftOut += gone
            t.declined.removeAll(where: gone.contains)
        }
        return true
    }

    /// Whether `item` is part of a round the model finished: it kept its blocks, or its calls (a
    /// stopped answer has neither).
    private static func answered(_ item: String, _ t: PhoneThread) -> Bool {
        t.calls[item] != nil || t.rounds[item].map { t.raw[$0] != nil } == true
    }

    /// The turns stopped by the safety check with no answer since, each its items' ids up to the
    /// notice saying so. One answered since, if only a round, didn't stop what came after it.
    private static func stoppedSinceAnswer(_ t: PhoneThread) -> [[String]] {
        var turns: [[String]] = []
        var turn: [String] = []
        var stopped = false
        for item in t.items {
            if case .user = item.body { (turn, stopped) = ([], false) }
            turn.append(item.id)
            if answered(item.id, t) { turns = [] }
            if t.declined.contains(item.id) {
                turns.append(turn)
                stopped = true
            } else if case .turnEnd = item.body, !stopped {
                turns = []
            }
        }
        return turns
    }

    /// Another model answers from here on: it gets the question that was stopped as it was asked,
    /// without the note telling the first one to leave it alone.
    private static func forgetDeclined(_ t: inout PhoneThread) {
        for turn in stoppedSinceAnswer(t) {
            // What there was of the answer. A round that finished kept its blocks, or its calls.
            if let round = turn.last(where: { t.rounds[$0] != nil }).flatMap({ t.rounds[$0] }), t.raw[round] == nil {
                let said = turn.filter { t.rounds[$0] == round }
                if !said.contains(where: { t.calls[$0] != nil }) { t.leftOut += said }
            }
            t.declined.removeAll(where: turn.contains)
        }
    }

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
    /// Nothing sent before changes later on: Claude refuses its own thinking after an edit.
    func conversation(_ t: PhoneThread) -> [PhoneMessage] {
        var out: [PhoneMessage] = []
        let leftOut = Set(t.leftOut), declined = Set(t.declined)
        /// The day the model was last told of (`system`, then a later day's messages).
        var day = Self.day(Self.began(t))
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
        for item in t.items where !leftOut.contains(item.id) {
            let round = t.rounds[item.id]
            switch item.body {
            case .user(var text, _, _):
                flush()
                openRound = nil
                if let at = item.at, case let sent = Self.day(Self.date(at)), sent != day {
                    day = sent
                    text = "(Sent on \(sent).)" + (text.isEmpty ? "" : "\n\n" + text)
                }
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
            case .notice where declined.contains(item.id):
                flush()
                openRound = nil
                out.append(PhoneMessage(role: .user, text: AnthropicStream.declinedNote))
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
        if push { deliver(.thread(Self.row(t))) }
    }

    /// The thread's row, with what waits for its turn to end.
    private static func row(_ t: PhoneThread) -> ThreadSummary {
        var row = t.summary
        if !t.waiting.isEmpty {
            row.queued = t.waiting.map { QueuedMessage(text: $0.text, images: $0.pictures.isEmpty ? nil : $0.pictures.count) }
        }
        return row
    }

    /// Whether the message at `index` is still the one the user saw there.
    private func isWaiting(_ tid: String, _ index: Int, _ text: String) -> Bool {
        guard let waiting = threads[tid]?.waiting, waiting.indices.contains(index) else { return false }
        return waiting[index].text == text
    }

    @discardableResult
    private func save(_ tid: String) -> Bool {
        guard !retired, let t = threads[tid] else { return false }
        return store.save(t)
    }

    private func sendSnapshot() {
        let agents = agents()
        // Which other account has room changes as accounts come, go and run out.
        for (tid, t) in threads {
            guard let pause = t.summary.pause else { continue }
            let other = other(than: t.summary.agent.key, among: agents)
            if pause.otherAccount != other { edit(tid, push: false) { $0.summary.pause?.otherAccount = other } }
        }
        let rows = threads.values.map(Self.row).sorted { $0.updatedAt > $1.updatedAt }
        deliver(.snapshot(Snapshot(threads: rows, projects: [], agents: agents, fullAccess: false)))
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

    /// The effort asked for, where the model takes it; else medium for Claude and high for the
    /// rest, where it takes efforts at all.
    static func effort(_ asked: String?, of model: ModelOption?) -> String? {
        guard let model, let efforts = model.efforts else { return nil }
        if let asked, efforts.contains(asked) { return asked }
        if let usual = PhoneAgents.claudeEffort(model.id), efforts.contains(usual) { return usual }
        return efforts.contains("high") ? "high" : efforts.last
    }

    /// The thread's effort as its model takes it; as it is while the model's facts aren't known.
    private func effort(for t: PhoneThread) -> String? {
        guard let model = agents().first(where: { $0.key == t.summary.agent.key })?.models.first(where: { $0.id == t.summary.model }) else { return t.summary.effort }
        return Self.effort(t.summary.effort, of: model)
    }

    static let notWaiting = "That message isn't queued any more."

    static var notSaved: String { "This \(ThisDevice.noun) couldn't save the note. Is its storage full?" }

    static func date(_ ms: Int64) -> Date { Date(timeIntervalSince1970: Double(ms) / 1000) }

    static func day(_ date: Date) -> String { date.formatted(date: .complete, time: .omitted) }

    /// When the thread's first message was sent.
    static func began(_ t: PhoneThread) -> Date { t.items.lazy.compactMap(\.at).first.map(date) ?? Date() }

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

    /// What the model is told, with the tools it has this turn. Without any it's told so, so it
    /// says it can't open a link rather than guess at the page. The date is the day the thread
    /// began, so these words stay as they are; messages from a later day say so themselves.
    static func system(tools: [PhoneToolSpec], since: Date = Date()) -> String {
        let links = tools.contains { $0.name == PhoneTools.webFetch.name }
            ? "Where you have a web_fetch tool, use it to read links the user gives or to check current facts."
            : "You can't open links or look anything up on the web in this thread. When the user gives you a link, say plainly that you can't open it here, never describe or guess at what the page says, and offer to work from any text they paste."
        return """
        You are Trek, a helpful assistant running in the Trek app on the user's \(ThisDevice.noun). \
        Answer clearly and concisely; use Markdown where it helps (lists, code blocks, tables). \
        \(links) \
        This conversation began on \(day(since)); a message sent on a later day says so.
        """
    }
}
