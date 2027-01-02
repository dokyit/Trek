import Foundation
import UIKit

/// A pretend Mac for demo mode: realistic threads across projects and agents, transcripts with
/// every item kind, a thread that keeps working, and answers to everything the phone sends. It
/// replies with the same `ServerMessage`s a real Mac would, so the whole app runs on it.
final class MockHost: Backend {
    var onMessage: ((ServerMessage) -> Void)?
    var onState: ((ConnectionState) -> Void)?

    private var threads: [ThreadSummary] = []
    /// Every thread it has, as it stands.
    var all: [ThreadSummary] { threads }
    /// `-TrekBasecampShows`: a quieter computer (`shown(_:as:)`).
    var shows: String? = Launch.basecampShows
    /// The thread New thread made last: one of the demo's own bots takes it as its chat with its
    /// first message (MockHostBotChats.swift).
    var newestThread: String?
    private var items: [String: [TItem]] = [:]
    private var seq: [String: Int64] = [:]
    private var subscribed: Set<String> = []
    /// Side chats, by their thread: the thread each is beside. No list holds them.
    private var sideOf: [String: String] = [:]
    /// Study sessions started here: a card's answer gets the tutor's next card.
    private var studyThreads: [String: Int] = [:]
    /// Each thread's item counter, for the Mac's ids: `i<n>`, `c<n>` for a turn's changes, `r<n>`
    /// for requests.
    private var counters: [String: Int] = [:]
    /// The seq at which a thread was last rewound (undo, retry, rewind): a subscribe from before
    /// it gets the whole transcript again.
    private var rewritten: [String: Int64] = [:]
    private var timer: Timer?
    /// `-TrekDemoMacCycle`: the demo Mac's theme changing, and how far it's gone.
    private var lookTimer: Timer?
    private var lookStep = 0
    private var chatter: Timer?
    private var tick = 0
    private var notes = DemoMac.notes()
    private var settings = DemoMac.settings()
    /// The visualizations thread's answer still being written: its item, and the text to come.
    private var vizStream: (tid: String, id: String, text: String, rest: [String])?
    /// `-TrekDemoStream YES`: the answer being written into the opened thread, and how many so far.
    private var answerStream: (tid: String, id: String, text: String, rest: [String])?
    private var answersStreamed = 0
    /// The `t-card` thread's cards, by family (`pr`, `run`, `release`): their item and state.
    private var cardItems: [String: String] = [:]
    private var cardStates: [String: String] = [:]
    /// Its run was re-run: this time it passes.
    private var cardRerun = false
    /// The pull requests' page is open on the phone.
    var pullsOpen = false
    /// What changes a moment after it opens did.
    var pullsChanged = false
    let host: HostInfo
    /// What it says it runs on (`machine_info`).
    private let platform: String
    /// It never answers (`-TrekDemoOffline <machine> -TrekDemoSilent YES`).
    private let silent: Bool
    /// Threads whose transcript it doesn't send the first time it's asked (`-TrekDemoNoAnswer
    /// <thread id>` in debug builds, and tests): the phone's wait for a reply runs out, the thread
    /// says it couldn't be loaded, and Try again gets it.
    var unanswered: Set<String> = Launch.demoNoAnswer.map { [$0] } ?? []
    /// The launch argument's thread is held back for a reply's whole wait, however often it's
    /// asked for: the app asks again by itself when its connection settles, and the first ask
    /// alone was answered a moment later.
    private let heldUntil = Date().addingTimeInterval(Launch.demoNoAnswer == nil ? 0 : 22)

    /// The demo's Mac; `-TrekDemoPC` adds a Windows machine beside it (the same threads, on a
    /// machine of another name), for the machine tags and filter.
    init(name: String = "Sam’s MacBook Pro", id: String = "demo-mac", platform: String = "macos") {
        // `-TrekDemoHostVersion 9.9.9`: the demo Mac runs a newer Trek than the app (Settings says an update is coming).
        host = HostInfo(id: id, name: name, version: UserDefaults.standard.string(forKey: "TrekDemoHostVersion") ?? "0.3.2")
        self.platform = platform
        silent = Launch.demoSilent && [name, id == "demo-mac" ? PairedMac.demo.hostId : id].contains(Launch.demoOffline)
    }

    var projects: [ProjectSummary] = [
        MockHost.project("p-trek", "trek", hue: 272, branch: "main"),
        MockHost.project("p-api", "trek-api", hue: 175, branch: "main"),
        MockHost.project("p-atlas", "atlas-web", hue: 145, branch: "develop"),
        MockHost.project("p-field", "fieldnotes-ios", hue: 300, branch: "main"),
        MockHost.project("p-mobile", "mobile", hue: 335, branch: "main"),
    ]

    var agents: [AgentOption] = [
        AgentOption(key: "claude-code", name: "Claude Code", defaultModel: "claude-opus-5-5", models: [
            ModelOption(id: "claude-opus-5-5", label: "Opus 5.5", fast: true), ModelOption(id: "claude-sonnet-5-5", label: "Sonnet 5.5"),
            ModelOption(id: "claude-haiku-4-5", label: "Haiku 4.5")], logo: "claude-code"),
        AgentOption(key: "codex", name: "Codex", defaultModel: "gpt-6-astra", models: [
            ModelOption(id: "gpt-6-astra", label: "GPT-6 Astra", fast: true), ModelOption(id: "gpt-5.6-sol", label: "GPT-5.6 Sol"),
            ModelOption(id: "gpt-5.6-luna", label: "GPT-5.6 Luna")], logo: "codex"),
        AgentOption(key: "opencode", name: "OpenCode", defaultModel: "kimi-k3", models: [
            ModelOption(id: "kimi-k3", label: "Kimi K3"), ModelOption(id: "glm-5", label: "GLM 5")], logo: "opencode"),
        AgentOption(key: "acp:cursor", name: "Grok Build", defaultModel: "composer-2", models: [
            ModelOption(id: "composer-2", label: "Composer 2")], logo: "grok"),
    ]

    static func project(_ id: String, _ name: String, hue: Int, branch: String) -> ProjectSummary {
        ProjectSummary(id: id, name: name, hue: hue, monogram: monogram(name), branch: branch, isRepo: true, icon: DemoMac.projectIcon(id))
    }

    /// The desktop's two-letter badge: first letters of the first two words, else two letters.
    static func monogram(_ name: String) -> String {
        let words = name.split { !$0.isLetter && !$0.isNumber }
        switch words.count {
        case 0: return "·"
        case 1: return String(words[0].prefix(2)).uppercased()
        default: return "\(words[0].prefix(1))\(words[1].prefix(1))".uppercased()
        }
    }

    // MARK: Quieter demos

    /// A thread with everything behind it: settled, read, nothing asked and nothing running.
    static func settled(_ thread: ThreadSummary) -> ThreadSummary {
        var t = thread
        t.section = .settled
        t.runState = .idle
        t.needs = nil
        t.needsThread = nil
        t.ask = nil
        t.secret = nil
        t.server = nil
        t.unseen = false
        t.pinned = false
        t.activity = nil
        t.workingSince = nil
        t.subAgents = nil
        t.background = nil
        t.backgroundTasks = nil
        t.busyInBackground = false
        return t
    }

    /// `-TrekBasecampShows quiet`: a computer where nothing waits for the user (threads still
    /// work, and finished ones are still unread). `idle`: nothing works or is unread either.
    /// The threads themselves change, so every screen says the same: the list's "Needs you",
    /// the count beside Basecamp, and Basecamp's own page.
    static func shown(_ thread: ThreadSummary, as shows: String?) -> ThreadSummary {
        switch shows {
        case "idle": return settled(thread)
        case "quiet":
            var t = thread
            if t.waitsOnYou || t.needs != nil {
                t.needs = nil
                t.needsThread = nil
                if t.runState != .working { t.runState = .idle }
            }
            t.ask = nil
            t.secret = nil
            t.server = nil
            // A sub-agent that waited works on.
            t.subAgents = t.subAgents?.map { a in
                var a = a
                if a.state == .needsYou { a.state = .running }
                return a
            }
            return t
        default: return thread
        }
    }

    // MARK: Backend

    func start() {
        onState?(.connecting)
        guard !silent else { away = true; return }
        seed()
        seedReach()
        seedLinks()
        seedCards()
        // What the Mac's composer shows for each: efforts per model, each thread's effort and access.
        let efforts = ["low", "medium", "high", "xhigh", "max"]
        agents = (agents + DemoMac.addedAgents).map { a in
            var a = a
            a.models = a.models.map { m in var m = m; m.efforts = efforts; return m }
            return a
        }
        threads = threads.map { t in
            var t = t
            t.effort = t.effort ?? "high"
            t.access = t.access ?? .autoAcceptEdits
            // What the Mac's rows carry besides: context, cost, sub-agents, git.
            DemoMac.details(&t)
            return t
        }
        // `-TrekDemoEmpty none`: a Mac with nothing on it. `quiet`: everything settled.
        switch UserDefaults.standard.string(forKey: "TrekDemoEmpty") {
        case "none":
            threads = []
            notes = []
        case "quiet":
            threads = threads.map(Self.settled)
        default: break
        }
        seedBars()
        // After the bars: they put a failing check on a thread, which waits for the user too.
        threads = threads.map { Self.shown($0, as: shows) }
        deliver(.welcome(re: "auth", host: host, features: Self.features), after: 0.15)
        // The demo PC has Trek's own look, so two machines' looks can be told apart.
        deliver(.snapshot(snapshot(look: platform == "windows" ? MacLook(.trek, art: nil) : DemoMac.look)), after: 0.2)
        // `-TrekDemoMacCycle 5`: the demo Mac changes its Trek theme every few seconds (Trek,
        // Console, Journal, Alpenglow with its painting), each sent in a new snapshot as a Mac
        // sends a change, for "Match your Mac".
        let cycle = UserDefaults.standard.double(forKey: "TrekDemoMacCycle")
        if cycle > 0 {
            lookTimer = Timer.scheduledTimer(withTimeInterval: cycle, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.nextLook() }
            }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) { [weak self] in self?.onState?(.connected) }
        watchBackground()
        timer = Timer.scheduledTimer(withTimeInterval: 3.5, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.advanceWorkingThread() }
        }
        // `-TrekDemoStream YES`: long answers written into the opened thread a few words at a time,
        // one after another, to measure the transcript while it grows (`-TrekScrollProbe YES`).
        if UserDefaults.standard.bool(forKey: "TrekDemoStream"), let tid = Launch.open {
            later(4) { [weak self] in self?.startAnswer(in: tid) }
        }
        // `-TrekDemoAskAfter <seconds>`: the opened thread asks for something while it's being read
        // (the request's card comes up over the composer).
        let askAfter = UserDefaults.standard.double(forKey: "TrekDemoAskAfter")
        if askAfter > 0, let tid = Launch.open {
            later(askAfter) { [weak self] in
                self?.append(tid, .approval(ApprovalRequest(requestId: "r-late", title: "Run command", detail: "cargo test -p trek-core", state: .pending)))
                self?.update(tid) {
                    $0.runState = .needsYou
                    $0.needs = Needs(kind: .approval, text: "Run cargo test -p trek-core")
                }
            }
        }
        // `-TrekDemoHidden <seconds>`: the opened thread works for that long with a model that hides its
        // reasoning, then its turn ends as a real computer ends one: the empty thoughts go, every
        // item after them moves up, and the phone is told to read the thread again.
        let hidden = UserDefaults.standard.double(forKey: "TrekDemoHidden")
        if hidden > 0, let tid = Launch.open { workHiding(in: tid, for: hidden) }
        // `-TrekDemoChat <seconds>`: a message into the opened thread that often, each answered, so
        // new answers keep arriving under the reader (the transcript's layout as a long thread grows).
        if Launch.demoChat > 0, let tid = Launch.open {
            var n = 0
            chatter = Timer.scheduledTimer(withTimeInterval: Launch.demoChat, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated {
                    n += 1
                    self?.take(.send(threadId: tid, text: "Step \(n): carry on", mode: nil, images: [], files: []), id: nil)
                }
            }
        }
    }

    func stop() {
        timer?.invalidate()
        timer = nil
        lookTimer?.invalidate()
        lookTimer = nil
        chatter?.invalidate()
        chatter = nil
    }

    /// `-TrekDemoReconnect n`: the connection went with the app to the background and isn't back
    /// yet: nothing sent goes.
    private var away = false
    private var awayWatch: NSObjectProtocol?

    /// `-TrekDemoReconnect n`: the connection goes as the app leaves the front.
    private func watchBackground() {
        guard Launch.demoReconnect > 0, awayWatch == nil else { return }
        awayWatch = NotificationCenter.default.addObserver(forName: UIApplication.didEnterBackgroundNotification,
                                                           object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.away = true
                self.onState?(.connecting)
            }
        }
    }

    func wake() {
        // Found again `-TrekDemoReconnect` seconds after the app came back.
        guard away, !silent else { return }
        DispatchQueue.main.asyncAfter(deadline: .now() + Launch.demoReconnect) { [weak self] in
            guard let self, self.away else { return }
            self.away = false
            self.onState?(.connected)
        }
    }

    @discardableResult
    func send(_ message: ClientMessage, id: String?) -> Bool {
        if away { return false }
        take(message, id: id)
        return true
    }

    private func take(_ message: ClientMessage, id: String?) {
        switch message {
        case .pair, .hello:
            break
        case .subscribe(let tid, let afterSeq, let limit):
            // A Mac whose host call hangs: the first ask for this thread gets no answer.
            if unanswered.contains(tid) {
                if Date() < heldUntil { return }
                unanswered.remove(tid)
                if Launch.demoNoAnswer != tid { return }
            }
            subscribed.insert(tid)
            if vizStream?.tid == tid { later(0.8) { [weak self] in self?.streamViz() } }
            let all = items[tid] ?? []
            let current = seq[tid] ?? 0
            if let after = afterSeq, after <= current, after >= (rewritten[tid] ?? 0) {
                // What changed since the phone's copy.
                deliverWire(WireMessage(type: "transcript", re: id, threadId: tid, reset: false, seq: current,
                                        items: all.filter { $0.seq > after }), after: 0.05)
            } else {
                // The last `limit` items, and every request still pending.
                var list = all
                var more = false
                // Turns' changed files (`c…`) come with their ends and don't count.
                if let limit, let cut = Self.cut(all, keeping: limit) {
                    list = all[..<cut].filter(\.isPendingRequest) + all[cut...]
                    more = true
                }
                deliverWire(WireMessage(type: "transcript", re: id, threadId: tid, reset: true, seq: current, items: list, more: more),
                            after: 0.05)
            }
        case .transcriptBefore(let tid, let before, let limit):
            let all = items[tid] ?? []
            guard let i = all.firstIndex(where: { $0.id == before }) else { return refuse(id, .notFound, "That item isn't in this thread any more.") }
            let start = max(0, i - min(limit, 500))
            deliverWire(WireMessage(type: "transcript_page", re: id, threadId: tid, items: Array(all[start..<i]), more: start > 0),
                        after: 0.12)
        case .turnAction(let tid, let itemID, let action, let model, let restore):
            turnAction(tid, itemID, action, model: model, restoreFiles: restore, id: id)
        case .unsubscribe(let tid):
            subscribed.remove(tid)
        case .typing: break
        case .markSeen(let tid):
            update(tid, push: false) { $0.unseen = false }
        case .ping:
            deliver(.pong(re: id))
        case .machineInfo:
            deliver(.machineInfo(re: id, MachineInfo(name: host.name, platform: platform)))
        case .cloneProject(_, let folder, let name):
            clone(name, into: folder, id: id)
        case .useReset, .queueAction, .queueSend, .attachment, .backgroundOutput, .stopBackground, .icon, .noteAsset, .addNoteImage, .noteFile:
            takeParity(message, id: id)
        case .cardAction(let tid, let key, let action):
            takeCardAction(tid, key: key, action, id: id)
        case .interrupt(let tid):
            ack(id)
            for item in items[tid] ?? [] {
                if case .tool(var call) = item.body, call.status == .running {
                    call.status = .failed
                    put(tid, TItem(id: item.id, seq: 0, body: .tool(call)), keepID: true)
                }
            }
            append(tid, .error("Interrupted"))
            update(tid) { $0.runState = .idle; $0.activity = nil; $0.workingSince = nil }
            subAgentChanged(tid, to: .stopped)
        case .send(let tid, let typed, _, let images, let files):
            // Files that went up first: mentioned after the words, as the Mac does.
            let text = mentioning(typed, files)
            // Trek's own commands: `/new` opens the phone's sheet, the rest get the Mac's answer.
            let command = text.hasPrefix("/") ? text.dropFirst().split(separator: " ").first.map(String.init) : nil
            if command == "new" || command == "clear" {
                deliver(.ack(re: id, threadId: nil, open: OpenScreen(screen: "new_thread", projectId: thread(tid)?.project?.id)))
                return
            }
            if let command, let answer = DemoMac.reply(to: command) {
                ack(id)
                append(tid, .user(text: text, images: 0))
                append(tid, .notice(answer))
                return
            }
            ack(id)
            // A switch held for this message happens now, as the Mac's composer makes it.
            if let p = thread(tid)?.pendingSwitch {
                update(tid) { t in t.agent = p.agent; t.model = p.model; t.modelLabel = p.modelLabel; t.pendingSwitch = nil }
                append(tid, .handoff(from: p.from, to: p.to))
            }
            append(tid, .user(text: text, images: images.count))
            update(tid) { $0.runState = .working; $0.needs = nil; $0.workingSince = Self.now; $0.activity = "Thinking"; $0.section = $0.pinned ? .pinned : .working }
            if sideOf[tid] != nil { answerAside(tid) } else if studyThreads[tid] != nil { tutor(tid) } else { respond(in: tid, to: text) }
        case .setPrefs(let tid, let agentKey, let model, let effort, let access, let plan, let fast):
            ack(id)
            update(tid) { t in
                if let agentKey, let a = self.agents.first(where: { $0.key == agentKey }) {
                    t.agent = AgentRef(key: a.key, name: a.name)
                    t.model = a.defaultModel
                    t.modelLabel = a.models.first { $0.id == a.defaultModel }?.label
                }
                if let model {
                    t.model = model
                    t.modelLabel = self.agents.flatMap(\.models).first { $0.id == model }?.label
                }
                if let effort { t.effort = effort }
                if let access { t.access = access }
                if let plan { t.plan = plan }
                if let fast { t.fast = fast }
            }
        case .threadAction(let tid, let action):
            if barThreadAction(tid, action, id: id) { return }
            if moreThreadAction(tid, action, id: id) { return }
            ack(id)
            update(tid) { t in
                switch action {
                case .pin: t.pinned = true; t.section = .pinned
                case .unpin, .unsettle: t.pinned = false; t.section = .inbox
                case .settle, .archive: t.pinned = false; t.section = .settled
                case .rename(let title): t.title = title
                default: break
                }
            }
        case .newThread(_, let agentKey, let model, let typed, _, _, _, _, _, _, let study?, _):
            startStudy(id: id, kind: study, text: typed, agentKey: agentKey, model: model)
        case .newThread(let pid, let agentKey, let model, let typed, let worktree, _, _, _, let images, let files, _, let fast):
            let text = mentioning(typed, files)
            let tid = "t-new-\(Int(Date().timeIntervalSince1970))"
            let project = projects.first { $0.id == pid } ?? projects[0]
            let agent = agents.first { $0.key == agentKey } ?? agents[0]
            let modelId = model ?? agent.defaultModel
            let words = typed.split(separator: " ").prefix(6).joined(separator: " ")
            let t = ThreadSummary(id: tid, title: words.isEmpty ? "New thread" : words.prefix(1).uppercased() + words.dropFirst(),
                                  project: project.ref, agent: AgentRef(key: agent.key, name: agent.name), model: modelId,
                                  modelLabel: agent.models.first { $0.id == modelId }?.label, runState: .working, needs: nil,
                                  section: .working, unseen: false, pinned: false,
                                  branch: worktree ? "trek/\(words.lowercased().split(separator: " ").prefix(3).joined(separator: "-"))" : project.branch,
                                  worktree: worktree, activity: "Thinking", workingSince: Self.now, updatedAt: Self.nowMs,
                                  additions: 0, deletions: 0, fast: fast)
            threads.insert(t, at: 0)
            items[tid] = []
            newestThread = tid
            deliver(.ack(re: id, threadId: tid))
            deliver(.thread(t))
            append(tid, .user(text: text, images: images.count))
            respond(in: tid, to: text)
        case .answer(let tid, let rid, let response):
            answer(tid, rid, response, id: id)
        case .usage:
            deliver(.usage(re: id, DemoMac.usage()), after: 0.4)
        case .basecamp(let range):
            deliver(.basecamp(re: id, DemoMac.basecamp(range, threads: threads.filter { $0.parentId == nil && sideOf[$0.id] == nil }, projects: projects)), after: 0.3)
        case .notes:
            deliver(.notes(re: id, notes.sorted { $0.modified > $1.modified }.map(DemoMac.summary)))
        case .note(let nid):
            if let n = notes.first(where: { $0.id == nid }) { deliver(.note(re: id, n)) } else { refuse(id, .notFound, "No such note") }
        case .createNote(let body):
            let n = Note(id: "n-\(UUID().uuidString.prefix(8))", title: DemoMac.title(of: body), body: body, modified: Self.now)
            notes.append(n)
            deliver(.note(re: id, n))
        case .saveNote(let nid, let body, let modified):
            guard let i = notes.firstIndex(where: { $0.id == nid }) else { return refuse(id, .notFound, "No such note") }
            if let modified, modified != notes[i].modified {
                return refuse(id, .conflict, "This note changed on the Mac since you opened it. Open it again to see the change.")
            }
            notes[i].body = body
            notes[i].title = DemoMac.title(of: body)
            notes[i].modified = Self.now
            deliver(.note(re: id, notes[i]))
        case .deleteNote(let nid):
            notes.removeAll { $0.id == nid }
            ack(id)
        case .gitStatus(let target) where gitThread(target)?.project?.id.isEmpty == true,
             .gitBranches(let target) where gitThread(target)?.project?.id.isEmpty == true:
            refuse(id, .badRequest, "This thread has no folder of its own")
        case .gitStatus(let target):
            deliver(.gitStatus(re: id, viewedStatus(DemoMac.gitStatus(thread: gitThread(target)), target)), after: 0.2)
        case .gitDiff(_, let path):
            deliver(.gitDiff(re: id, DemoMac.diff(path)), after: 0.2)
        case .turnDiff(_, _, let path):
            deliver(.gitDiff(re: id, DemoMac.diff(path)), after: 0.2)
        case .toolOutput(let tid, let callId):
            let output = (items[tid] ?? []).lazy.compactMap { item -> String? in
                if case .tool(let c) = item.body, c.callId == callId { c.output } else { nil }
            }.first ?? ""
            deliver(.toolOutput(re: id, ToolOutput(threadId: tid, callId: callId, output: output, total: output.utf8.count)), after: 0.2)
        case .gitBranches:
            deliver(.gitBranches(re: id, DemoMac.branches))
        case .gitCommit(_, let message):
            if message.trimmingCharacters(in: .whitespaces).isEmpty { refuse(id, .badRequest, "Write a commit message first.") } else { ack(id, after: 0.6) }
        case .gitPush:
            ack(id, after: 0.8)
        case .gitSwitch(let target, let branch):
            let t = gitThread(target)
            if t?.worktree == true {
                refuse(id, .conflict, "This thread works in a worktree: its branch stays checked out there.")
            } else if t?.runState == .working {
                refuse(id, .conflict, "A thread is working in this folder: switch once it's done.")
            } else {
                if let t { update(t.id) { $0.branch = branch } }
                ack(id, after: 0.3)
            }
        case .worktreeMerge(let tid):
            if thread(tid)?.worktree == true {
                refuse(id, .conflict, "2 files aren't committed yet. Commit or revert them first.")
            } else {
                refuse(id, .badRequest, "This thread has no worktree.")
            }
        case .worktreeRemove(let tid, let deleteBranch, let force):
            guard thread(tid)?.worktree == true else { return refuse(id, .badRequest, "This thread has no worktree.") }
            if !force {
                let branch = thread(tid)?.branch ?? "its branch"
                let lose = deleteBranch ? "\(branch) has 2 commits that main doesn't have." : "\(branch) keeps its 2 commits that main doesn't have."
                return refuse(id, .conflict, "2 uncommitted changes in the worktree would be lost. \(lose)")
            }
            ack(id, after: 0.5)
            update(tid) { $0.worktree = false; $0.base = nil; $0.branch = "main" }
            append(tid, .notice("Its worktree was removed. The thread runs in the project folder now, in a new agent session."))
        case .commands(let tid):
            deliver(.commands(re: id, threadId: tid, DemoMac.commands()))
        case .settings:
            deliver(.settings(re: id, settings))
        case .setSettings(let change):
            if change.defaultAccess == .fullAccess && settings.fullAccess != true {
                return refuse(id, .badRequest, "Full access is locked on this Mac: unlock it in Trek's Permissions settings first.")
            }
            settings = change.applied(to: settings)
            // A project's sending failing checks by itself shows on its threads' bars.
            if let p = change.sendFailedChecks {
                for t in threads where t.project?.id == p.projectId && t.checks != nil { update(t.id) { $0.checks?.auto = p.on } }
            }
            if change.push == true && settings.push.topic.isEmpty || change.newPushTopic {
                settings.push.topic = "trek-\(UUID().uuidString.replacingOccurrences(of: "-", with: "").prefix(32))"
            }
            (settings.push.topicUrl, settings.push.subscribeUrl) = DemoMac.ntfyLinks(server: settings.push.server, topic: settings.push.topic)
            deliver(.settings(re: id, settings))
        case .search(let query, let limit):
            search(query, limit: limit ?? 50, id: id)
        case .updatePhone(let version):
            updatePhone(version: version, id: id)
        case .media, .contextCard, .turnPreview:
            takeTranscriptParity(message, id: id)
        case .sendConsult(let tid, let text, let mode, let images, let consult, let files):
            take(.send(threadId: tid, text: DemoMac.withConsult(mentioning(text, files), consult), mode: mode, images: images), id: id)
        case .uploadPart:
            takeUpload(message, id: id)
        case .sideChat(let tid, let text, let images):
            sideChat(tid, text: text, images: images.count, id: id)
        case .subAgent, .subAgentAction:
            takeSubAgent(message, id: id)
        case .holdSwitch, .switchPreview, .rules, .ruleAction, .ruleTest, .alwaysAllow, .setViewed:
            takeBars(message, id: id)
        case .agentSignIn(let key):
            // Signed in a few seconds after its sign-in opened there.
            deliver(.ack(re: id, threadId: nil), after: 0.4)
            guard !agents.contains(where: { $0.key == key }), let plan = ComputerPlan.all.first(where: { $0.agents.contains(key) }) else { return }
            later(4) { [weak self] in
                guard let self else { return }
                self.agents.append(AgentOption(key: key, name: plan.name, defaultModel: "default", models: [ModelOption(id: "default", label: plan.name)], logo: plan.id))
                self.deliver(.snapshot(self.snapshot(look: DemoMac.look)))
            }
        case .bots, .botAction, .botCheck, .botAdd, .botHire, .connections, .connectionCatalog, .connectionAction, .phoneSignIn, .integrationIcon:
            takeIntegrations(message, id: id)
        case .botKinds, .botEdit:
            takeBotSetup(message, id: id)
        case .botChat, .botSend, .botSeen, .botPage:
            takeBotChats(message, id: id)
        case .pullRequests, .pullRequestsClose:
            takePulls(message, id: id)
        case .wakePeers, .wake, .inUse:
            // It doesn't list `wake`: never asked.
            break
        }
    }

    /// One of an agent's own sub-agents was stopped: its row in the transcript, and its parent's
    /// at-work card, say so.
    func subAgentStopped(_ tid: String, call: String, _ link: SubAgentLink) {
        if let item = items[tid]?.first(where: { if case .tool(let c) = $0.body { c.callId == call } else { false } }),
           case .tool(var c) = item.body {
            c.status = .failed
            c.subAgent = link
            c.output = "Stopped by the user."
            put(tid, TItem(id: item.id, seq: 0, body: .tool(c)), keepID: true)
        }
        update(tid) { t in
            t.subAgents = t.subAgents?.map { s in
                var s = s
                if s.callId == call { s.state = .stopped }
                return s
            }
        }
    }

    /// What a Mac does when the phone asks for an update: `ack`, then how the build and install go,
    /// minutes squeezed into seconds. `-TrekDemoPhoneUpdate fail` fails at the install, as when the
    /// iPhone is out of the Mac's reach.
    private func updatePhone(version: String?, id: String?) {
        let version = version ?? host.version
        let fails = UserDefaults.standard.string(forKey: "TrekDemoPhoneUpdate") == "fail"
        ack(id, after: 0.4)
        deliver(.phoneUpdate(PhoneUpdate(state: .building, version: version)), after: 0.5)
        if fails {
            deliver(.phoneUpdate(PhoneUpdate(state: .failed, version: version,
                                             message: "Your Mac couldn't reach the iPhone: plug it in or join the same Wi-Fi.")), after: 25)
            return
        }
        deliver(.phoneUpdate(PhoneUpdate(state: .installing, version: version)), after: 25)
        // A real install closes the app here; the demo keeps running, so it hears the rest.
        deliver(.phoneUpdate(PhoneUpdate(state: .installed, version: version)), after: 33)
    }

    func thread(_ tid: String) -> ThreadSummary? { threads.first { $0.id == tid } }

    private func gitThread(_ target: GitTarget) -> ThreadSummary? {
        if case .thread(let tid) = target { thread(tid) } else { nil }
    }

    /// Where to cut so `limit` items that aren't changed files are kept; nil when they all fit.
    private static func cut(_ all: [TItem], keeping limit: Int) -> Int? {
        var kept = 0
        var i = all.count
        while i > 0 {
            if !all[i - 1].id.hasPrefix("c") {
                if kept == limit { return i }
                kept += 1
            }
            i -= 1
        }
        return nil
    }

    /// Undo, retry, rewind or fork, as the Mac does them: undo, retry and rewind cut the
    /// transcript back (to before the turn's message) and tell subscribers to load it again.
    private func turnAction(_ tid: String, _ itemID: String, _ action: TurnAction, model: String?, restoreFiles: Bool, id: String?) {
        let all = items[tid] ?? []
        guard let i = all.firstIndex(where: { $0.id == itemID }) else {
            return refuse(id, .notFound, "That message isn't in this thread any more.")
        }
        if action != .fork, thread(tid)?.runState == .working {
            return refuse(id, .badRequest, "Stop the running turn to \(action.rawValue).")
        }
        let isMessage = if case .user = all[i].body { true } else { false }
        switch action {
        case .fork:
            // From a turn: everything up to its end (and what it changed). From a message: what came before it.
            var end = isMessage ? i : i + 1
            if !isMessage, end < all.count, case .changes = all[end].body { end += 1 }
            guard var t = thread(tid) else { return }
            let newID = "t-fork-\(Self.nowMs)"
            t.id = newID
            t.title = "Fork of \(t.title)"
            t.runState = .idle
            t.needs = nil
            t.needsThread = nil
            t.secret = nil
            t.server = nil
            t.activity = nil
            t.workingSince = nil
            t.section = .inbox
            t.pinned = false
            t.unseen = false
            t.updatedAt = Self.now
            threads.insert(t, at: 0)
            items[newID] = all.prefix(end).filter { !$0.isPendingRequest }
            seq[newID] = seq[tid]
            counters[newID] = counters[tid]
            if isMessage, case .user(let text, _, _) = all[i].body {
                deliver(.ack(re: id, threadId: newID, text: text))
            } else {
                deliver(.ack(re: id, threadId: newID))
            }
            deliver(.thread(t))
        case .rewind:
            guard case .user(let text, _, _) = all[i].body else { return refuse(id, .badRequest, "Rewind from one of your messages.") }
            cut(tid, at: i)
            deliver(.ack(re: id, threadId: nil, text: text))
            rewound(tid, restoreFiles: restoreFiles)
        case .undo, .retry:
            guard let start = all[...i].lastIndex(where: { if case .user = $0.body { true } else { false } }),
                  case .user(let text, let images, _) = all[start].body else {
                return refuse(id, .badRequest, "This turn didn't start from a message of yours.")
            }
            cut(tid, at: start)
            if action == .undo { deliver(.ack(re: id, threadId: nil, text: text)) } else { ack(id) }
            rewound(tid, restoreFiles: restoreFiles)
            if action == .retry {
                if let model {
                    update(tid) { t in
                        t.model = model
                        t.modelLabel = self.agents.flatMap(\.models).first { $0.id == model }?.label
                    }
                }
                later(0.3) { [weak self] in
                    guard let self else { return }
                    self.append(tid, .user(text: text, images: images))
                    self.update(tid) { $0.runState = .working; $0.needs = nil; $0.workingSince = Self.now; $0.activity = "Thinking" }
                    self.respond(in: tid, to: text)
                }
            }
        }
    }

    /// Drops item `at` and everything after it.
    private func cut(_ tid: String, at i: Int) {
        items[tid] = Array((items[tid] ?? []).prefix(i))
        let n = nextSeq(tid)
        rewritten[tid] = n
        update(tid) { $0.runState = .idle; $0.needs = nil; $0.secret = nil; $0.server = nil; $0.activity = nil; $0.workingSince = nil; $0.updatedAt = Self.now }
    }

    private func rewound(_ tid: String, restoreFiles: Bool) {
        if restoreFiles { update(tid, push: true) { $0.additions = max(0, $0.additions - 12); $0.deletions = max(0, $0.deletions - 3) } }
        if subscribed.contains(tid) { deliver(.transcriptReset(tid), after: 0.05) }
    }

    private func refuse(_ id: String?, _ code: ErrorCode, _ message: String) {
        deliver(.error(re: id, code: code, message: message), after: 0.2)
    }

    // MARK: Behaviour

    /// The request as the Mac sends it: a notice for devices that can't answer, and (where it
    /// takes the answer from one) the request itself on the thread's row.
    private func askForSecret(_ tid: String, _ request: String, _ name: String, _ why: String) {
        items[tid, default: []].append(TItem(id: "r\(request)", seq: nextSeq(tid), body: .notice(DemoSecret.waiting(name, platform))))
        guard Self.features.contains(MacFeature.secretAnswer.rawValue), let i = threads.firstIndex(where: { $0.id == tid }) else { return }
        threads[i].secret = DemoSecret.ask(request, name, why)
    }

    /// Given or declined, as the Mac does it. What was typed is let go of here: the demo keeps no
    /// more of it than the Mac's transcript would.
    private func answerSecret(_ tid: String, _ rid: String, given: Bool, empty: Bool, id: String?) {
        guard let ask = thread(tid)?.secret, ask.requestId == rid else { return refuse(id, .conflict, "Already answered") }
        if empty { return refuse(id, .badRequest, "The secret is empty") }
        ack(id, after: 0.5)
        later(0.6) { [weak self] in
            guard let self else { return }
            self.put(tid, TItem(id: "r\(rid)", seq: 0, body: .notice(DemoSecret.closed(ask.name, self.platform))), keepID: true)
            if given { self.append(tid, .notice(DemoSecret.saved(ask.name))) }
            self.update(tid) { $0.secret = nil; $0.needs = nil; $0.runState = .working; $0.workingSince = Self.now; $0.activity = "Thinking" }
            self.subAgentChanged(tid, to: .running)
            self.later(2.5) { [weak self] in
                self?.finish(tid, with: given ? "The key works: all 14 huts have tomorrow's high, low and wind under their pins."
                    : "I'll carry on without it. The pins show “No forecast” until a key is set, and nothing else changes.", took: 96)
            }
        }
    }

    /// What a server asks, picked or closed, as the Mac does it.
    private func answerServer(_ tid: String, _ rid: String, _ answer: [String: ServerValue]?, id: String?) {
        guard let ask = thread(tid)?.server, ask.requestId == rid else { return refuse(id, .conflict, "Already answered") }
        let picked = ask.form.fields.flatMap(\.choices).first { c in answer?.values.contains { $0.has(c.value) } == true }
        let no = answer == nil || picked?.no == true
        ack(id, after: 0.3)
        later(0.4) { [weak self] in
            guard let self else { return }
            self.put(tid, TItem(id: "r\(rid)", seq: 0, body: .notice(DemoServerAsk.closed(self.platform))), keepID: true)
            self.append(tid, .notice(DemoServerAsk.said(answer == nil ? "not answered, nothing done" : picked?.title ?? "answered")))
            self.update(tid) { $0.server = nil; $0.needs = nil; $0.runState = .working; $0.workingSince = Self.now; $0.activity = "Thinking" }
            self.later(2) { [weak self] in
                self?.finish(tid, with: no ? "It wasn't sent. The draft is still there if you want to change it." : "Sent. I'll watch for the hut's answer.", took: 41)
            }
        }
    }

    private func answer(_ tid: String, _ rid: String, _ response: AnswerResponse, id: String?) {
        if case .server(let given) = response { return answerServer(tid, rid, given, id: id) }
        if case .secret(let value) = response {
            return answerSecret(tid, rid, given: value != nil, empty: value?.reveal().isEmpty == true, id: id)
        }
        guard let item = items[tid]?.first(where: { $0.isPendingRequest && Self.requestId($0) == rid }) else {
            deliver(.error(re: id, code: .conflict, message: "That request was already answered."))
            return
        }
        ack(id)
        var allowed = true
        switch (item.body, response) {
        case (.approval(var a), .approval(let d, _)):
            a.state = switch d { case .allow: .allowed; case .allowForSession: .allowedForSession; case .deny: .denied }
            allowed = d != .deny
            put(tid, TItem(id: item.id, seq: 0, body: .approval(a)), keepID: true)
        case (.question(var q), .questions(let answers)):
            q.state = .answered
            q.answers = answers
            put(tid, TItem(id: item.id, seq: 0, body: .question(q)), keepID: true)
        case (.plan(var p), .plan(let approve, let feedback)):
            p.state = approve ? .approved : .rejected
            allowed = approve
            put(tid, TItem(id: item.id, seq: 0, body: .plan(p)), keepID: true)
            if let feedback, !feedback.isEmpty { append(tid, .user(text: feedback, images: 0)) }
        default:
            break
        }
        update(tid) { $0.needs = nil; $0.runState = .working; $0.workingSince = Self.now; $0.activity = allowed ? "Running" : "Thinking" }
        subAgentChanged(tid, to: .running)
        if case .approval(let a) = item.body, allowed {
            let tool = TItem(id: newID(tid, .notice("")), seq: 0, body: .tool(ToolCall(callId: "c\(Self.nowMs)", tool: .command, title: "Run", detail: a.detail, status: .running, output: "", added: nil, removed: nil)))
            put(tid, tool)
            later(2.2) { [weak self] in
                guard let self else { return }
                if case .tool(var c) = tool.body {
                    c.status = .done
                    c.output = "running 48 tests\n........................................\ntest result: ok. 48 passed; 0 failed"
                    self.put(tid, TItem(id: tool.id, seq: 0, body: .tool(c)), keepID: true)
                }
                self.finish(tid, with: "All **48** auth tests pass, including the new `concurrent_refresh_keeps_newest_token` regression test (50 concurrent refreshes, 200 runs, no failures).\n\nThe fix is two lines in `refresh()`: the expiry check now happens *after* taking the lock.", took: 214)
            }
        } else {
            respond(in: tid, to: allowed ? "" : "denied")
        }
    }

    /// `new_thread.study`: a session in no project, titled as the Mac titles one ("Learn · Ratios"),
    /// whose first answer asks the first card.
    private func startStudy(id: String?, kind: String, text: String, agentKey: String, model: String?) {
        let tid = "t-study-\(Int(Date().timeIntervalSince1970))"
        let agent = agents.first { $0.key == agentKey } ?? agents[0]
        let modelId = model ?? agent.defaultModel
        let topic = text.split(separator: " ").prefix(5).joined(separator: " ")
        let t = ThreadSummary(id: tid, title: "\(kind.prefix(1).uppercased() + kind.dropFirst()) · \(topic.isEmpty ? "Study" : topic)",
                              project: nil, agent: AgentRef(key: agent.key, name: agent.name), model: modelId,
                              modelLabel: agent.models.first { $0.id == modelId }?.label, runState: .working, needs: nil,
                              section: .working, unseen: false, pinned: false, branch: nil, worktree: false, activity: "Thinking",
                              workingSince: Self.now, updatedAt: Self.nowMs, additions: 0, deletions: 0)
        threads.insert(t, at: 0)
        items[tid] = []
        studyThreads[tid] = 0
        deliver(.ack(re: id, threadId: tid))
        deliver(.thread(t))
        append(tid, .user(text: text, images: 0))
        tutor(tid)
    }

    /// The tutor's next turn in a study session: the first card, the second, then a wrap-up.
    private func tutor(_ tid: String) {
        let step = studyThreads[tid] ?? 0
        studyThreads[tid] = step + 1
        later(1.6) { [weak self] in
            let reply = switch step {
            case 0: StudyDemo.first
            case 1: StudyDemo.second
            default: "Good: that's the idea the next two steps build on. We'll pick up with unit rates next time."
            }
            self?.finish(tid, with: reply, took: 3)
        }
    }

    private func respond(in tid: String, to text: String) {
        later(1.0) { [weak self] in
            self?.append(tid, .reasoning(text: "The user wants: \(text.prefix(80)). Let me look at the relevant code first."))
            self?.update(tid) { $0.activity = "Reading files" }
        }
        later(2.0) { [weak self] in
            self?.append(tid, .tool(ToolCall(callId: "c1", tool: .search, title: "Search", detail: "\"\(text.split(separator: " ").first ?? "todo")\" in src/", status: .done, output: "", added: nil, removed: nil)))
            self?.append(tid, .tool(ToolCall(callId: "c2", tool: .read, title: "Read", detail: "src/lib.rs", status: .done, output: "", added: nil, removed: nil)))
        }
        later(3.6) { [weak self] in
            let reply = text == "denied"
                ? "Understood — I won't run that. I'll stop here; tell me how you'd like to proceed."
                : "On it. I've read through `src/lib.rs` and the change is small:\n\n- Keep the public API as it is\n- Move the check into the helper\n- Add a test for the edge case\n\nI'll make the edit now and run the tests."
            self?.finish(tid, with: reply, took: 4)
        }
    }

    private func finish(_ tid: String, with text: String, took: Int) {
        append(tid, .assistant(text: text, streaming: false))
        append(tid, .turnEnd(tookSecs: took))
        update(tid) {
            $0.runState = .idle
            $0.activity = nil
            $0.workingSince = nil
            // As a real Mac: a turn that ends leaves its thread unread unless it's on the Mac's
            // own screen, whoever is subscribed. A phone reading it says so again (`mark_seen`).
            $0.unseen = true
            if $0.section == .working { $0.section = .inbox }
        }
    }

    private func workHiding(in tid: String, for secs: Double) {
        later(2) { [weak self] in
            guard let self else { return }
            append(tid, .user(text: "Check every crate, one by one", images: 0))
            update(tid) { $0.runState = .working; $0.workingSince = Self.now; $0.activity = "Running" }
            for k in 0..<12 {
                append(tid, .reasoning(text: ""))
                append(tid, .tool(ToolCall(callId: "hidden-\(k)", tool: .command, title: "Run", detail: "cargo test -p crate-\(k)",
                                           status: .done, output: "", added: nil, removed: nil)))
            }
        }
        later(secs) { [weak self] in
            guard let self else { return }
            append(tid, .assistant(text: "Every crate passes.", streaming: false))
            append(tid, .turnEnd(tookSecs: Int(secs)))
            var n = -1
            var kept: [TItem] = []
            for item in items[tid] ?? [] {
                if case .reasoning("") = item.body { continue }
                let kind = item.id.prefix(1)
                if kind == "i" { n += 1 }
                kept.append(kind == "r" ? item : TItem(id: "\(kind)\(max(n, 0))", seq: item.seq, at: item.at, body: item.body, extras: item.extras))
            }
            items[tid] = kept
            counters[tid] = n
            rewritten[tid] = nextSeq(tid)
            update(tid) { $0.runState = .idle; $0.activity = nil; $0.workingSince = nil }
            deliver(.transcriptReset(tid))
        }
    }

    /// The phone fell behind on `tid`'s events: it's told to read the transcript again, as a Mac
    /// does after dropping events for a slow connection (nothing was rewritten).
    func fallBehind(_ tid: String) {
        deliver(.transcriptReset(tid))
    }

    private func startAnswer(in tid: String) {
        answersStreamed += 1
        append(tid, .user(text: "Step \(answersStreamed): carry on", images: 0))
        update(tid) { $0.runState = .working; $0.workingSince = Self.now; $0.activity = "Writing the answer" }
        let body = ItemBody.assistant(text: "", streaming: true)
        answerStream = (tid, newID(tid, body), "", DemoMac.tokens(DemoMac.longAnswer(answersStreamed)))
        streamAnswer()
    }

    private func streamAnswer() {
        guard var s = answerStream else { return }
        s.text += s.rest.prefix(4).joined()
        s.rest.removeFirst(min(4, s.rest.count))
        let done = s.rest.isEmpty
        answerStream = done ? nil : s
        put(s.tid, TItem(id: s.id, seq: 0, body: .assistant(text: s.text, streaming: !done)), keepID: true)
        if done {
            finish(s.tid, with: "That's step \(answersStreamed) done.", took: 30)
            later(2) { [weak self] in self?.startAnswer(in: s.tid) }
        } else {
            later(0.05) { [weak self] in self?.streamAnswer() }
        }
    }

    /// The visualizations thread's last answer arrives a few characters at a time, its chart
    /// drawing in as it comes (and stopping part-way with `-TrekVizHold`).
    private func streamViz() {
        guard var s = vizStream, !s.rest.isEmpty else { return }
        if let hold = DemoMac.vizHold, s.text.components(separatedBy: "```trek-viz\n").last?.count ?? 0 >= hold { return }
        s.text += s.rest.removeFirst()
        let done = s.rest.isEmpty
        vizStream = done ? nil : s
        put(s.tid, TItem(id: s.id, seq: 0, body: .assistant(text: s.text, streaming: !done)), keepID: true)
        if done {
            append(s.tid, .turnEnd(tookSecs: 9))
            update(s.tid) { $0.runState = .idle; $0.activity = nil; $0.workingSince = nil }
        } else {
            later(0.09) { [weak self] in self?.streamViz() }
        }
    }

    /// The pinned thread keeps working: a step every few seconds, then it starts over.
    private func advanceWorkingThread() {
        let tid = "t-inbox"
        guard threads.contains(where: { $0.id == tid && $0.runState == .working }) else { return }
        tick += 1
        let steps: [(ToolKind, String, String)] = [
            (.read, "Read", "crates/trek-core/src/store.rs"),
            (.search, "Search", "\"snoozed_until\" in crates/"),
            (.edit, "Edit", "crates/trek-core/src/store.rs"),
            (.command, "Run", "cargo test -p trek-core inbox"),
            (.read, "Read", "crates/trek-app/src/sidebar.rs"),
        ]
        let (kind, title, detail) = steps[tick % steps.count]
        let id = newID(tid, .notice(""))
        put(tid, TItem(id: id, seq: 0, body: .tool(ToolCall(callId: id, tool: kind, title: title, detail: detail, status: kind == .command ? .running : .done, output: "", added: kind == .edit ? 9 : nil, removed: kind == .edit ? 2 : nil))))
        update(tid, push: true) {
            $0.activity = kind == .command ? "Running \(detail)" : "\(title == "Edit" ? "Editing" : title == "Read" ? "Reading" : "Searching") \((detail as NSString).lastPathComponent)"
            if kind == .edit { $0.additions += 9; $0.deletions += 2 }
        }
        if kind == .command {
            later(2.0) { [weak self] in
                self?.put(tid, TItem(id: id, seq: 0, body: .tool(ToolCall(callId: id, tool: kind, title: title, detail: detail, status: .done, output: "test result: ok. 31 passed; 0 failed", added: nil, removed: nil))), keepID: true)
            }
        }
    }

    // MARK: Plumbing

    static var now: Int64 { Int64(Date().timeIntervalSince1970 * 1000) }
    private static var nowMs: Int64 { now }

    private static func requestId(_ item: TItem) -> String? {
        switch item.body {
        case .approval(let a): a.requestId
        case .question(let q): q.requestId
        case .plan(let p): p.requestId
        default: nil
        }
    }

    func later(_ secs: Double, _ f: @escaping () -> Void) {
        DispatchQueue.main.asyncAfter(deadline: .now() + secs) { f() }
    }

    /// A clone, as git tells it: some seconds of progress, then a project. One named "private"
    /// fails, as a repository does that the computer isn't signed in to.
    private func clone(_ name: String, into folder: String, id: String?) {
        let lines = ["Cloning into '\(name)'...", "Receiving objects:  18% (412/2290)", "Receiving objects:  56% (1283/2290), 3.10 MiB | 2.06 MiB/s",
                     "Receiving objects: 100% (2290/2290), 5.62 MiB | 2.21 MiB/s, done.", "Resolving deltas:  71% (902/1270)"]
        for (i, line) in lines.enumerated() { deliver(.cloneProgress(folder: folder, line: line), after: 0.3 + Double(i) * 0.7) }
        guard name != "private" else {
            return deliver(.error(re: id, code: .cloneFailed, message: "Repository not found."), after: 1.2)
        }
        later(4) { [weak self] in
            guard let self else { return }
            let project = Self.project("p-clone-\(projects.count)", name, hue: 210, branch: "main")
            projects.append(project)
            deliver(.snapshot(snapshot(look: DemoMac.look)))
            deliver(.cloned(re: id, projectId: project.id))
        }
    }

    /// Everything the demo Mac's inbox has, with its look.
    private func snapshot(look: MacLook) -> Snapshot {
        // Sub-agents' threads aren't listed: they come as unlisted rows.
        Snapshot(threads: threads.filter { $0.parentId == nil && sideOf[$0.id] == nil }, projects: projects, agents: agents, fullAccess: true,
                 unlisted: threads.filter { $0.parentId != nil }, release: DemoMac.release(running: host.version), look: look,
                 power: platform == "windows" && UserDefaults.standard.bool(forKey: "TrekDemoAsleep") ? HostPower(pauses: true, onBattery: true) : nil)
    }

    /// The next of Trek's themes on the demo Mac, sent as a Mac sends a change: a new snapshot.
    private func nextLook() {
        lookStep += 1
        let look = Look.builtIn[lookStep % Look.builtIn.count]
        let art = look.art.flatMap(ArtPiece.named).map { ArtChoice(piece: $0, placement: .chat, dim: 0) }
        deliver(.snapshot(snapshot(look: MacLook(look, art: art))))
    }

    func deliver(_ m: ServerMessage, after: Double = 0.03) {
        DispatchQueue.main.asyncAfter(deadline: .now() + after) { [weak self] in self?.post(.message(m)) }
    }

    /// What's on its way to the phone, in order. Transcripts go as JSON, encoded (as the Mac
    /// would) and read back (as `TrekClient` does) off the main thread.
    private enum Outgoing {
        case message(ServerMessage)
        case wire(WireMessage)
    }

    private var outbox: [Outgoing] = []
    private var sending = false

    private func post(_ o: Outgoing) {
        outbox.append(o)
        guard !sending else { return }
        sending = true
        Task { await drain() }
    }

    private func drain() async {
        while !outbox.isEmpty {
            switch outbox.removeFirst() {
            case .message(let m):
                onMessage?(m)
            case .wire(let w):
                guard let data = await Self.encode(w) else { continue }
                if let m = await Perf.measureAsync("decode", "\(data.count / 1024) KB", { await ServerMessage.decodeInBackground(data) }) {
                    onMessage?(m)
                }
            }
        }
        sending = false
    }

    @concurrent private nonisolated static func encode(_ w: WireMessage) async -> Data? {
        let encoder = JSONEncoder()
        encoder.keyEncodingStrategy = .convertToSnakeCase
        return try? encoder.encode(w)
    }

    /// A transcript or a page of one, as a real Mac sends it.
    nonisolated struct WireMessage: Encodable, Sendable {
        var type: String
        var re: String?
        var threadId: String
        var reset: Bool? = nil
        var seq: Int64? = nil
        var items: [TItem]
        var more: Bool? = nil
    }

    private func deliverWire(_ message: WireMessage, after: Double) {
        DispatchQueue.main.asyncAfter(deadline: .now() + after) { [weak self] in self?.post(.wire(message)) }
    }

    func ack(_ id: String?, after: Double = 0.03) { deliver(.ack(re: id, threadId: nil), after: after) }

    private func nextSeq(_ tid: String) -> Int64 {
        let n = (seq[tid] ?? 0) + 1
        seq[tid] = n
        return n
    }

    private func append(_ tid: String, _ body: ItemBody) {
        put(tid, TItem(id: newID(tid, body), seq: 0, body: body))
    }

    /// The next item id, as the Mac makes them.
    private func newID(_ tid: String, _ body: ItemBody) -> String {
        let n = (counters[tid] ?? 0) + 1
        counters[tid] = n
        switch body {
        case .approval, .question, .plan: return "r\(n)"
        case .changes: return "c\(n)"
        default: return "i\(n)"
        }
    }

    /// Adds or replaces an item (a fresh seq either way) and tells subscribers.
    private func put(_ tid: String, _ item: TItem, keepID: Bool = false) {
        var item = item
        item.seq = nextSeq(tid)
        if item.at == nil { if case .user = item.body { item.at = Self.now } else if case .turnEnd = item.body { item.at = Self.now } }
        var list = items[tid] ?? []
        if let i = list.firstIndex(where: { $0.id == item.id }) { list[i] = item } else { list.append(item) }
        items[tid] = list
        if subscribed.contains(tid) { deliver(.item(threadId: tid, item: item)) }
        update(tid, push: false) { $0.updatedAt = Self.now }
    }

    func update(_ tid: String, push: Bool = true, _ f: (inout ThreadSummary) -> Void) {
        guard let i = threads.firstIndex(where: { $0.id == tid }) else { return }
        f(&threads[i])
        // Sub-agents' rows and side chats' are no list's: they go as unlisted rows.
        if push { deliver(threads[i].parentId == nil && sideOf[tid] == nil ? .thread(threads[i]) : .unlisted(threads[i])) }
    }

    // MARK: Sample data

    private func seed() {
        let now = Self.now
        let m: Int64 = 60_000
        let p = Dictionary(uniqueKeysWithValues: projects.map { ($0.id, $0.ref) })
        func t(_ id: String, _ title: String, _ pid: String, _ agent: String, _ model: String, _ state: RunState,
               needs: Needs? = nil, section: ThreadSection, unseen: Bool = false, pinned: Bool = false, branch: String?,
               worktree: Bool = false, activity: String? = nil, since: Int64? = nil, ago: Int64, add: Int = 0, del: Int = 0) -> ThreadSummary {
            let a = agents.first { $0.key == agent }!
            return ThreadSummary(id: id, title: title, project: p[pid], agent: AgentRef(key: a.key, name: a.name), model: model,
                                 modelLabel: a.models.first { $0.id == model }?.label, runState: state, needs: needs,
                                 section: section, unseen: unseen, pinned: pinned, branch: branch, worktree: worktree,
                                 activity: activity, workingSince: since.map { now - $0 * m }, updatedAt: now - ago * m,
                                 additions: add, deletions: del)
        }
        threads = [
            t("t-inbox", "Snoozed threads raise their hand", "p-trek", "claude-code", "claude-opus-5-5", .working,
              section: .pinned, pinned: true, branch: "inbox/raise-hand", worktree: true, activity: "Running cargo test -p trek-core",
              since: 6, ago: 0, add: 86, del: 21),
            t("t-release", "Release notes for 0.3.3", "p-trek", "codex", "gpt-6-astra", .idle, section: .pinned, pinned: true,
              branch: "main", ago: 60 * 26, add: 48, del: 2),
            // The same thread the Mac's pictures show waiting (site/, media/): keep the two in step.
            t("t-flaky", "Migrate the schema", "p-mobile", "claude-code", "claude-opus-5-5", .needsYou,
              needs: Needs(kind: .approval, text: "Run ./migrate"), section: .inbox, unseen: true,
              branch: "add-streaks", worktree: true, ago: 2, add: 38, del: 2),
            t("t-ratelimit", "Rate limit the /login endpoint", "p-api", "codex", "gpt-6-astra", .needsYou,
              needs: Needs(kind: .question, text: "Where should the counters live?"), section: .inbox, unseen: true,
              branch: "feat/login-rate-limit", worktree: true, ago: 9, add: 12, del: 0),
            t("t-settings", "Migrate settings to the v2 schema", "p-atlas", "claude-code", "claude-sonnet-5-5", .needsYou,
              needs: Needs(kind: .plan, text: "Plan ready: 5 steps"), section: .inbox, unseen: true, branch: "develop", ago: 14),
            t(DemoSecret.thread, "Hut forecasts on the trail map", "p-mobile", "claude-code", "claude-opus-5-5", .needsYou,
              needs: Needs(kind: .question, text: DemoSecret.waiting(DemoSecret.name, platform)), section: .inbox,
              branch: "feat/hut-weather", worktree: true, ago: 18, add: 37, del: 2),
            t(DemoServerAsk.thread, "Book the huts for July", "p-mobile", "claude-code", "claude-opus-5-5", .needsYou,
              needs: Needs(kind: .question, text: DemoServerAsk.waiting(platform)), section: .inbox, branch: nil, ago: 21),
            t("t-vite", "Upgrade to Vite 7", "p-atlas", "opencode", "kimi-k3", .failed,
              needs: Needs(kind: .failed, text: "Build failed: 3 type errors"), section: .inbox, branch: "chore/vite-7",
              worktree: true, ago: 31, add: 120, del: 96),
            t("t-offline", "Offline banner and queued sends", "p-field", "claude-code", "claude-sonnet-5-5", .working,
              section: .working, branch: "feat/offline", worktree: true, activity: "Editing OfflineBanner.swift", since: 3, ago: 0,
              add: 64, del: 8),
            t("t-profile", "Profile the transcript renderer", "p-trek", "codex", "gpt-5.6-sol", .working, section: .working,
              branch: "perf/transcript", worktree: true, activity: "Reading thread_view.rs", since: 12, ago: 1),
            t("t-docs", "Dark mode for the docs site", "p-atlas", "acp:cursor", "composer-2", .working, section: .working,
              branch: "docs/dark", activity: "Running pnpm build", since: 1, ago: 0, add: 31, del: 14),
            t("t-tailscale", "Put the Tailscale address in the pairing QR", "p-trek", "claude-code", "claude-opus-5-5", .idle,
              section: .inbox, unseen: true, branch: "remote/tailscale", worktree: true, ago: 22, add: 54, del: 3),
            t("t-worktree", "Explain the worktree cleanup job", "p-api", "codex", "gpt-6-astra", .idle, section: .inbox,
              branch: "main", ago: 60 * 3),
            t("t-tokio", "Bump tokio and fix deprecations", "p-trek", "opencode", "kimi-k3", .idle, section: .settled,
              branch: "main", ago: 60 * 30, add: 18, del: 22),
            t("t-onboarding", "Onboarding copy pass", "p-field", "acp:cursor", "composer-2", .idle, section: .settled,
              branch: "main", ago: 60 * 24 * 4, add: 40, del: 37),
            // Failed, then settled: history, not something waiting on you.
            t("t-crash", "A log too long to send", "p-trek", "codex", "gpt-6-astra", .failed,
              needs: Needs(kind: .failed, text: "Client error: Protocol error (invalid_argument)"), section: .settled,
              branch: "main", ago: 60 * 20),
            // Study sessions, in no project, titled as the Mac titles them (the Study page's past
            // sessions).
            t("t-study-ratios", "Learn · Ratios and rates", "", "claude-code", "claude-opus-5-5", .idle, section: .settled,
              branch: nil, ago: 60 * 5),
            t("t-study-verbs", "Quiz · French irregular verbs", "", "codex", "gpt-6-astra", .idle, section: .settled,
              branch: nil, ago: 60 * 24 * 2),
        ]
        for th in threads { seq[th.id] = 0; items[th.id] = [] }

        var sentAt: [String: Int64] = [:]
        func add(_ tid: String, _ body: ItemBody, at: Int64? = nil) {
            let n = nextSeq(tid)
            var at = at
            // A turn ends its took-seconds after the message that started it.
            if case .user = body { sentAt[tid] = at }
            if at == nil, case .turnEnd(let secs) = body { at = (sentAt[tid] ?? now) + Int64(secs) * 1000 }
            items[tid, default: []].append(TItem(id: newID(tid, body), seq: n, at: at, body: body))
        }
        func tool(_ kind: ToolKind, _ title: String, _ detail: String, _ status: ToolStatus = .done, out: String = "",
                  add: Int? = nil, del: Int? = nil) -> ItemBody {
            .tool(ToolCall(callId: UUID().uuidString, tool: kind, title: title, detail: detail, status: status, output: out, added: add, removed: del))
        }

        // A log pasted whole: a message of a megabyte and more, with the underscores and
        // backticks that make Markdown cut it into thousands of runs.
        let report = (0..<14_000).map { i in
            "\(i % 60)   tides  \(String(format: "%08lx", i * 2654435761 % 0xFFFF_FFFF)) __HARBOUR_\(i % 97)__ asked_for_the_next_page_of_the_tide_table_and_waited `src/tides/harbour_list.rs:\(i % 400)` _still_waiting_for_an_answer"
        }.joined(separator: "\n")
        add("t-crash", .user(text: "The tide table stops loading after the third harbour. Here is the whole log.\nTide table, one line a request\n\n" + report, images: 0), at: now - 21 * 60 * m)
        add("t-crash", .error("Client error: Protocol error (invalid_argument): the request was too large"))
        add("t-study-ratios", .user(text: "Ratios and rates, for my maths exam on Friday", images: 0), at: now - 5 * 60 * m)
        add("t-study-ratios", .assistant(text: StudyDemo.first, streaming: false))
        add("t-study-ratios", .turnEnd(tookSecs: 6))
        add("t-study-verbs", .user(text: "French irregular verbs: être, avoir, aller, faire", images: 0), at: now - 2 * 24 * 60 * m)
        add("t-study-verbs", .assistant(text: "Ten questions on the four verbs, present and passé composé. Answer on each card.", streaming: false))
        add("t-study-verbs", .turnEnd(tookSecs: 4))
        // Answered as sessions: the tutor's next card, then its wrap-up.
        studyThreads["t-study-ratios"] = 1
        studyThreads["t-study-verbs"] = 2

        // Needs approval
        var id = "t-flaky"
        add(id, .user(text: "Add a `streak_days` column to users and backfill it from the activity log.", images: 0), at: now - 9 * m)
        add(id, .reasoning(text: "A new column needs a migration and a backfill. Let me read the schema and the last migration."))
        add(id, tool(.read, "Read", "db/schema.sql"))
        add(id, tool(.read, "Read", "db/migrations/0041_add_last_active.sql"))
        add(id, tool(.search, "Search", "\"activity_log\" in src/"))
        add(id, .reasoning(text: "The activity log has one row per user per day."))
        add(id, tool(.command, "Run", "./migrate --status", out: "41 applied\n0 pending"))
        add(id, .assistant(text: "The schema has no streak yet. The activity log keeps one row per user per day, so the count can be backfilled in the same migration that adds the column:\n\n```sql\nALTER TABLE users ADD streak_days INT;\n```\n\nI'll write migration 0042 with the backfill, then read the new column in the user model.", streaming: false))
        add(id, .reasoning(text: "Write the migration, then the model."))
        add(id, tool(.edit, "Write", "db/migrations/0042_add_streak_days.sql", add: 24, del: 0))
        add(id, tool(.edit, "Edit", "src/models/user.rs", add: 14, del: 2))
        add(id, .assistant(text: "Both edits are in. Migration 0042 is written but not applied, so I'd like to run `./migrate` on the development database. It applies 0042 and nothing else.", streaming: false))
        add(id, .approval(ApprovalRequest(requestId: "r-flaky", title: "Run command", detail: "./migrate", state: .pending,
                                          alwaysAllow: RuleDraft(kind: .command, pattern: "./migrate"),
                                          about: "Claude Code says: Apply migration 0042 to the development database")))
        if let i = threads.firstIndex(where: { $0.id == id }) {
            threads[i].ask = RowAsk(requestId: "r-flaky", detail: "./migrate")
        }

        // Question
        id = "t-ratelimit"
        add(id, .user(text: "Rate limit /login: 5 attempts per minute per IP and per account. Return 429 with Retry-After.", images: 0), at: now - 16 * m)
        add(id, tool(.read, "Read", "src/routes/login.rs"))
        add(id, tool(.read, "Read", "src/state.rs"))
        add(id, .reasoning(text: "Nothing limits /login yet. See what state the replicas already share before picking a store."))
        add(id, tool(.search, "Search", "\"redis\" in Cargo.toml"))
        for row in DemoSubAgents.rows(in: id) { add(id, row) }
        add(id, .assistant(text: "The handler is easy to wrap with a middleware. One decision first: the service runs **3 replicas** behind the load balancer, so an in-memory counter would let an attacker get 15 tries a minute.", streaming: false))
        add(id, .question(QuestionRequest(requestId: "r-rate", questions: [
            Question(header: "Store", question: "Where should the counters live?", options: [
                QuestionOption(label: "Redis", description: "Shared by all replicas; adds a dependency on the existing cache"),
                QuestionOption(label: "Postgres", description: "No new infra; one UPSERT per attempt"),
                QuestionOption(label: "In memory", description: "Per replica; simplest, but limits multiply")],
                     multi: false, secret: false)], state: .pending, answers: nil)))

        // A secret, which the Mac asks for in a card of its own
        id = DemoSecret.thread
        add(id, .user(text: "Show tomorrow’s weather beside each hut on the trail map.", images: 0), at: now - 24 * m)
        add(id, tool(.read, "Read", "app/map/HutPin.tsx"))
        add(id, tool(.edit, "Write", "app/weather/forecast.ts", add: 29, del: 0))
        add(id, tool(.edit, "Edit", "app/map/HutPin.tsx", add: 8, del: 2))
        add(id, .assistant(text: "The pins have room for tomorrow's high, low and wind. The forecast service wants a key with every request, so I'm asking you for it. It stays in a private file and never goes into the repository.", streaming: false))
        askForSecret(id, "secret-demo-1", DemoSecret.name, DemoSecret.why)

        // A connection asks before it sends something
        id = DemoServerAsk.thread
        add(id, .user(text: "Ask Glacier Hut for two bunks, 18 to 20 July.", images: 0), at: now - 22 * m)
        add(id, .assistant(text: "The hut takes bookings by mail. I've written it, and Gmail asks you before it goes.", streaming: false))
        items[id, default: []].append(TItem(id: "r\(DemoServerAsk.ask.requestId)", seq: nextSeq(id), body: .notice(DemoServerAsk.waiting(platform))))
        if Self.features.contains(MacFeature.serverAnswer.rawValue), let i = threads.firstIndex(where: { $0.id == id }) {
            threads[i].server = DemoServerAsk.ask
        }

        // Plan
        id = "t-settings"
        add(id, .user(text: "What's wrong with the v1 settings format?", images: 0), at: now - 27 * m)
        add(id, tool(.read, "Read", "src/settings/defaults.ts"))
        add(id, .assistant(text: "Three things hold it back:\n\n- **It's flat.** 23 keys at one level, so `theme`, `accent` and `fontSize` sit beside `emailDigest` and `pushQuiet`.\n- **No version.** Nothing in the stored blob says which format it is, so every change so far has been a guess at load time.\n- **Defaults live in two places**, `defaults.ts` and the settings screen, and they already disagree on `fontSize`.\n\nGrouping them into `appearance` and `notifications` with a version field fixes all three.", streaming: false), at: now - 26 * m)
        add(id, .user(text: "Plan the migration of user settings to the v2 schema. Don't change anything yet.", images: 0), at: now - 20 * m)
        add(id, tool(.read, "Read", "src/settings/schema.ts"))
        add(id, tool(.read, "Read", "src/settings/migrate.ts"))
        add(id, tool(.search, "Search", "\"settings.v1\" in src/"))
        add(id, .assistant(text: "`settings.v1` is read in 11 places, 9 of them only for the theme. The stored settings carry no version, so the migration tells the two shapes apart by their keys, and nothing is lost if it runs twice. Here is the plan; nothing changes until you approve it.", streaming: false))
        add(id, .plan(PlanRequest(requestId: "r-plan", markdown: "## Migrate settings to v2\n\n1. Add `SettingsV2` with the nested `appearance` and `notifications` groups\n2. Write `migrateV1toV2()` with defaults for the 4 new keys\n3. Run it on load, keep a `settings.v1.bak` copy for one release\n4. Update the 11 call sites that read `settings.theme` directly\n5. Tests: round-trip every v1 fixture through the migration", state: .pending)))

        // Failed
        id = "t-vite"
        add(id, .user(text: "Upgrade to Vite 7 and fix whatever breaks.", images: 0), at: now - 40 * m)
        add(id, tool(.edit, "Edit", "package.json", add: 6, del: 6))
        add(id, tool(.command, "Run", "pnpm install"))
        add(id, tool(.edit, "Edit", "vite.config.ts", add: 14, del: 9))
        add(id, tool(.command, "Run", "pnpm build", .failed, out: "src/env.d.ts:3:1 - error TS2304: Cannot find name 'ImportMetaEnv'.\nsrc/main.ts:12:7 - error TS2339\nsrc/router.ts:40:3 - error TS2345\n\nFound 3 errors."))
        add(id, .error("Build failed: 3 type errors in src/env.d.ts, src/main.ts and src/router.ts"))
        add(id, .turnEnd(tookSecs: 188))

        // Working (pinned)
        id = "t-inbox"
        add(id, .user(text: "Snoozed threads should come back to the inbox early when they need the user: an approval, a question, a failure or a finished turn. Make it work and test it.", images: 0), at: now - 6 * m)
        add(id, .reasoning(text: "Section is computed in Thread::own_section. Snoozed wins over needs_you today."))
        add(id, tool(.read, "Read", "crates/trek-core/src/store.rs"))
        add(id, tool(.search, "Search", "\"Section::Snoozed\" in crates/"))
        add(id, tool(.read, "Read", "crates/trek-app/src/sidebar.rs"))
        add(id, .assistant(text: "`own_section` returns **Snoozed** before it checks `needs_you()`, so a snoozed thread with a pending approval stays hidden. I'll check needs-you first and add a `raised_hand` flag so the sidebar can flash the row when it wakes.", streaming: false))
        // Sub-agents sent out: Trek's own (a thread of its own) and Claude Code's.
        for row in DemoSubAgents.rows(in: id) { add(id, row) }
        add(id, tool(.edit, "Edit", "crates/trek-core/src/store.rs", add: 18, del: 4))
        add(id, tool(.edit, "Edit", "crates/trek-app/src/sidebar.rs", add: 22, del: 6))
        add(id, tool(.command, "Run", "cargo test -p trek-core inbox", out: "   Compiling trek-core v0.3.2\n    Finished test profile in 14.2s\n     Running unittests src/lib.rs\ntest result: ok. 29 passed; 0 failed"))

        // Other working threads
        id = "t-offline"
        add(id, .user(text: "Show a banner when the Mac is unreachable and queue sends until it's back.", images: 2), at: now - 3 * m)
        add(id, tool(.read, "Read", "Fieldnotes/Sync/Connection.swift"))
        add(id, tool(.edit, "Write", "Fieldnotes/Views/OfflineBanner.swift", add: 64, del: 0))
        add(id, tool(.edit, "Edit", "Fieldnotes/Views/RootView.swift", .running, add: 8, del: 2))
        id = "t-profile"
        add(id, .user(text: "Scrolling a 3,000-item transcript drops frames. Profile it and tell me where the time goes before changing anything.", images: 0), at: now - 12 * m)
        add(id, tool(.command, "Run", "cargo build --release -p trek-app"))
        add(id, tool(.read, "Read", "crates/trek-app/src/thread_view.rs"))
        for row in DemoSubAgents.rows(in: id) { add(id, row) }
        id = "t-docs"
        add(id, .user(text: "Add a dark theme to the docs site that follows the system setting.", images: 0), at: now - 1 * m)
        add(id, tool(.edit, "Edit", "docs/.vitepress/theme/style.css", add: 31, del: 14))
        add(id, tool(.command, "Run", "pnpm build", .running))
        // `-TrekDemoAsk YES`: it asks for something harmless, for the Live Activity's Allow and Deny.
        if UserDefaults.standard.bool(forKey: "TrekDemoAsk"), let i = threads.firstIndex(where: { $0.id == id }) {
            add(id, .approval(ApprovalRequest(requestId: "r-docs", title: "Run command", detail: "pnpm build --filter docs", state: .pending)))
            threads[i].runState = .needsYou
            threads[i].section = .inbox
            threads[i].needs = Needs(kind: .approval, text: "Run pnpm build --filter docs?")
            threads[i].ask = RowAsk(requestId: "r-docs", detail: "pnpm build --filter docs")
            threads[i].updatedAt = now
        }
        // `-TrekDemoCutShort YES`: Trek closed on the Mac in the middle of its turn. `waiting`: while
        // it waited on the user. `failed`: a resume didn't take. `failing`: the next one won't.
        if let how = UserDefaults.standard.string(forKey: "TrekDemoCutShort"), let i = threads.firstIndex(where: { $0.id == "t-worktree" }) {
            var cut = CutShort(state: .offered, how: "Reopens its \(threads[i].agent.name) session")
            if how == "waiting" {
                cut.waiting = true
                cut.asked = "Run the cleanup job on the staging box?"
            } else if how == "failed" {
                cut.state = .failed
                cut.why = "Its session is gone, and starting again from a recap failed."
            }
            threads[i].cutShort = cut
        }

        // Finished
        id = "t-tailscale"
        add(id, .user(text: "When Tailscale is up, put the tailnet address in the pairing QR instead of the LAN one.", images: 0), at: now - 30 * m)
        add(id, tool(.command, "Run", "tailscale ip -4"))
        add(id, tool(.edit, "Edit", "crates/trek-remote/src/pairing.rs", add: 41, del: 3))
        add(id, tool(.edit, "Write", "crates/trek-remote/tests/pairing.rs", add: 13, del: 0))
        add(id, tool(.command, "Run", "cargo test -p trek-remote", out: "test result: ok. 37 passed; 0 failed"))
        add(id, .assistant(text: "Done. The QR now prefers the **tailnet address** (`100.x` or the MagicDNS name) when `tailscale status` reports the Mac online, and falls back to the LAN address otherwise.\n\n- `advertise_address()` picks the address\n- The QR text shows which network it uses\n- 3 new tests cover both paths and a stopped Tailscale", streaming: false))
        add(id, .turnEnd(tookSecs: 412))

        id = "t-release"
        add(id, .user(text: "Draft release notes for 0.3.3 from the commits since 0.3.2.", images: 0), at: now - 27 * 60 * m)
        add(id, tool(.command, "Run", "git log v0.3.2..HEAD --oneline"))
        add(id, .assistant(text: "## Trek 0.3.3\n\n- **Reports parked by a quit stay parked** through later launches\n- Agent updates wait for background work to finish\n- Notes are told on delivery\n\nWant me to add the commit links?", streaming: false))
        add(id, .turnEnd(tookSecs: 41))

        id = "t-worktree"
        add(id, .user(text: "What does the worktree cleanup job actually delete?", images: 0), at: now - 3 * 60 * m)
        add(id, tool(.read, "Read", "src/jobs/worktree_gc.rs"))
        add(id, .assistant(text: "It removes worktrees whose branch was **merged** into the default branch more than 7 days ago, and never touches one with uncommitted changes.", streaming: false))
        add(id, .turnEnd(tookSecs: 18))

        // The files finished turns changed, after their ends.
        for tid in ["t-tailscale", "t-vite", "t-release"] {
            if let c = DemoMac.changes(for: tid) { add(tid, .changes(c)) }
        }

        for tid in ["t-tokio", "t-onboarding"] {
            add(tid, .user(text: threads.first { $0.id == tid }!.title, images: 0), at: now - 30 * 60 * m)
            add(tid, tool(.command, "Run", "cargo update -p tokio"))
            add(tid, .assistant(text: "Done, and the build is clean.", streaming: false))
            add(tid, .turnEnd(tookSecs: 64))
        }

        // Native visualizations: one of each, one that won't draw, and one being written.
        // (`-TrekVizKind line` makes it `t-viz-line`: the phone keeps each transcript it has seen.)
        id = DemoMac.vizKind.map { "t-viz-\($0)" } ?? "t-viz"
        let viz = DemoMac.vizThread()
        threads.insert(t(id, "Draw this week's numbers", "p-trek", "claude-code", "claude-opus-5-5", viz.streamed == nil ? .idle : .working,
                         section: .inbox, branch: "main", activity: viz.streamed == nil ? nil : "Writing the answer",
                         since: viz.streamed == nil ? nil : 0, ago: 0), at: 2)
        seq[id] = 0
        items[id] = []
        add(id, .user(text: "Show me one of each native visualization, so I can check how they draw on the phone.", images: 0), at: now - 2 * m)
        if let gallery = viz.gallery { add(id, .assistant(text: gallery, streaming: false)) }
        if let mended = viz.mended { add(id, .assistant(text: mended, streaming: false)) }
        add(id, .turnEnd(tookSecs: 38))
        if let streamed = viz.streamed {
            add(id, .user(text: "And one more, drawn as you write it.", images: 0), at: now - 10_000)
            add(id, .assistant(text: streamed.seed, streaming: true))
            vizStream = (id, items[id]!.last!.id, streamed.seed, DemoMac.tokens(streamed.rest))
        }
        // Its stream moves the seqs on each launch: a copy the phone kept from another is redrawn whole.
        rewritten[id] = seq[id]

        // Maths typeset inline and on its own, and a live `trek-html` page.
        id = "t-math"
        threads.insert(t(id, "Bayes’ rule, with numbers", "p-trek", "claude-code", "claude-opus-5-5", .idle, section: .inbox,
                         branch: "main", ago: 1), at: 3)
        seq[id] = 0
        items[id] = []
        add(id, .user(text: DemoMac.mathAsk, images: 0), at: now - 4 * m)
        add(id, .assistant(text: DemoMac.mathAnswer, streaming: false))
        add(id, .turnEnd(tookSecs: 52))

        // A thread in no project: its chat folder has no git (no branch, and git requests are
        // refused, as the Mac does). `-TrekDemoOldMac YES` plays a Mac from before rows said so:
        // a branch anyway, and no `busy_in_background`.
        id = "t-chat"
        var chat = t(id, "What's a good name for the cat?", "", "claude-code", "claude-opus-5-5", .idle, section: .inbox,
                     branch: DemoMac.oldMac ? "main" : nil, ago: 5)
        chat.project = ProjectRef(id: "", name: "No project", hue: 272, monogram: "··")
        threads.insert(chat, at: 4)
        seq[id] = 0
        items[id] = []
        add(id, .user(text: "Our new cat is grey with one white paw. Suggest a few names.", images: 0), at: now - 6 * m)
        add(id, .assistant(text: "A few that suit a grey cat with one white paw: **Sock**, **Pewter**, **Mitt**, **Smoke** and **Earl Grey**.", streaming: false))
        add(id, .turnEnd(tookSecs: 6))

        // An agent asking several things at once: taller than the screen, it scrolls.
        id = "t-quiz"
        threads.insert(t(id, "Set up the release pipeline", "p-api", "claude-code", "claude-opus-5-5", .needsYou,
                         needs: Needs(kind: .question, text: "Which CI should run the release?"), section: .inbox, unseen: true,
                         branch: "ci/release", ago: 1), at: 4)
        seq[id] = 0
        items[id] = []
        add(id, .user(text: "Set up a release pipeline for the API: build, test, tag and publish.", images: 0), at: now - 3 * m)
        add(id, .assistant(text: "A few choices before I write it.", streaming: false))
        add(id, .question(QuestionRequest(requestId: "r-quiz", questions: DemoMac.quiz, state: .pending, answers: nil)))

        // Its turn is over, but its agent's background work isn't: a sub-agent's report is on its
        // way to it. The Mac's sidebar keeps it at work ("Waiting").
        id = "t-waiting"
        threads.insert(t(id, "Audit the dependencies", "p-trek", "claude-code", "claude-opus-5-5", .idle, section: .inbox,
                         branch: "main", ago: 2), at: 4)
        seq[id] = 0
        items[id] = []
        add(id, .user(text: "Audit our dependencies for known advisories; use sub-agents for the big crates.", images: 0), at: now - 8 * m)
        add(id, .assistant(text: "I've started two sub-agents on the largest crates and will report when they're done.", streaming: false))
        add(id, .turnEnd(tookSecs: 40))

        // Its turn ended an hour ago, but the dev server it started still runs: the Mac's sky dot
        // on the row and its strip above the composer.
        id = "t-background"
        threads.insert(t(id, "Start the web app and check the proxy", "p-field", "claude-code", "claude-opus-5-5", .idle,
                         section: .inbox, branch: "main", ago: 60, add: 24, del: 2), at: 5)
        seq[id] = 0
        items[id] = []
        add(id, .user(text: "Start the web app with the API proxy on and check /api/health answers through it.", images: 0), at: now - 61 * m)
        add(id, tool(.edit, "Edit", "web/vite.config.ts", add: 24, del: 2))
        add(id, tool(.command, "Run", DemoMac.devCommand,
                     out: "Command running in background with ID: bash_1. Output is being written to: /tmp/bash_1.log"))
        add(id, tool(.command, "Run", "curl -s localhost:5173/api/health", out: "{\"ok\":true}"))
        add(id, .assistant(text: "The dev server is up on http://localhost:5173 with the proxy on: `/api/health` answers `{\"ok\":true}` through it. It keeps running in the background while you try the app.", streaming: false))
        add(id, .turnEnd(tookSecs: 52))

        // What the Mac's transcript draws besides plain messages and answers: a consult, a
        // restatement, sub-agents' reports, code, a thought in Markdown, a verified turn.
        id = "t-parity"
        threads.insert(t(id, "Cache the session lookups", "p-trek", "claude-code", "claude-opus-5-5", .idle, section: .inbox,
                         branch: "perf/session-cache", worktree: true, ago: 3, add: 64, del: 12), at: 5)
        seq[id] = 0
        items[id] = []
        for (body, at, extras) in DemoMac.parityThread(endingAt: now) {
            add(id, body, at: at)
            if let extras, let last = items[id]?.indices.last { items[id]?[last].extras = extras }
        }
        // Newer than any copy a phone kept of an older demo's: drawn whole.
        rewritten[id] = seq[id]

        // An answer written as agents write on the Mac: the recap under its rule, loose and nested
        // lists, a task list, a quote, a fence in a fence, a picture after text, a notice in bold.
        id = "t-markdown"
        threads.insert(t(id, "Keep the session cache across restarts", "p-trek", "claude-code", "claude-opus-5-5", .idle, section: .inbox,
                         branch: "perf/session-cache", worktree: true, ago: 6, add: 92, del: 14), at: 6)
        seq[id] = 0
        items[id] = []
        for (body, at, extras) in DemoMac.markdownThread(endingAt: now) {
            add(id, body, at: at)
            if let extras, let last = items[id]?.indices.last { items[id]?[last].extras = extras }
        }
        rewritten[id] = seq[id]

        // An answer whose long list items, table, picture and paths all have to wrap in full.
        id = "t-wrap"
        threads.insert(t(id, "Merge quick entry", "p-field", "claude-code", "claude-opus-5-5", .idle, section: .inbox,
                         branch: "main", ago: 2), at: 6)
        seq[id] = 0
        items[id] = []
        for (body, at, extras) in DemoMac.wrapThread(endingAt: now) {
            add(id, body, at: at)
            if let extras, let last = items[id]?.indices.last { items[id]?[last].extras = extras }
        }
        rewritten[id] = seq[id]

        // Stopped at its agent's usage limit, with a message waiting for the reset.
        id = "t-limit"
        var limited = t(id, "Port the docs search to Rust", "p-atlas", "claude-code", "claude-opus-5-5", .idle, section: .inbox,
                        branch: "feat/search-rs", ago: 4)
        limited.pause = LimitPause(resetsAt: now + 134 * m, resume: false, wrapped: false)
        limited.queued = [QueuedMessage(text: "Then wire it into the docs build.", reset: true)]
        threads.insert(limited, at: 5)
        seq[id] = 0
        items[id] = []
        for (body, at, extras) in DemoMac.limitThread(endingAt: now) {
            add(id, body, at: at)
            if let extras, let last = items[id]?.indices.last { items[id]?[last].extras = extras }
        }
        rewritten[id] = seq[id]

        // `-TrekBigThread 3000`: a thread as long as a real day's work, to measure with.
        let big = DemoMac.bigThreadSize
        if big > 0 {
            for (n, tid) in ["t-big", "t-big2"].enumerated() {
                id = tid
                threads.insert(t(id, n == 0 ? "Make the phone fast (\(big) items)" : "Another long day (\(big) items)", "p-trek",
                                 "claude-code", "claude-opus-5-5", .idle, section: .pinned, pinned: true, branch: "perf/phone",
                                 ago: 1 + Int64(n), add: 1240, del: 388), at: 0)
                seq[id] = 0
                items[id] = []
                let made = DemoMac.richThread ? DemoMac.richThread(big, endingAt: now) : DemoMac.bigThread(big, endingAt: now)
                for (body, at) in made { add(id, body, at: at) }
            }
        }

        // `-TrekFixture <path>`: a real thread's items, exported read-only as wire JSON (see
        // `ios/scripts/export-thread.py`), to scroll through as the phone would.
        if let path = DemoMac.fixturePath, let list = DemoMac.fixture(at: path), !list.isEmpty {
            id = "t-fixture"
            threads.insert(t(id, DemoMac.fixtureTitle ?? "Fixture (\(list.count) items)", "p-trek", "claude-code", "claude-opus-5-5",
                             .idle, section: .pinned, pinned: true, branch: "main", ago: 1), at: 0)
            items[id] = list
            seq[id] = list.map(\.seq).max() ?? 0
            counters[id] = list.count
        }
    }
}

// MARK: Sub-agents, the thread menu and search

extension MockHost {
    /// What this Mac serves besides the first phones' requests: everything.
    /// Every feature, less a sign-in's page (the demo has none to open), waking (it knows no other
    /// computer and answers none of that) and those
    /// `-TrekDemoWithout bots,connections,study` names: an older Mac's list, for screenshots of
    /// what the phone says then.
    static let features: [String] = {
        let without = Set((UserDefaults.standard.string(forKey: "TrekDemoWithout") ?? "").split(separator: ",").map(String.init))
            .union([MacFeature.phoneSignIn.rawValue, MacFeature.wake.rawValue])
        return MacFeature.allCases.map(\.rawValue).filter { !without.contains($0) }
    }()

    /// Sub-agents with threads of their own (at work, waiting on an approval, done) and a snoozed
    /// thread.
    private func seedReach() {
        let now = Self.now
        let m: Int64 = 60_000
        func child(_ id: String, of parent: String, _ title: String, agent key: String, model: String, _ state: RunState,
                   needs: Needs? = nil, activity: String? = nil, ago: Int64) -> ThreadSummary? {
            guard let p = thread(parent), let a = agents.first(where: { $0.key == key }) else { return nil }
            var t = ThreadSummary(id: id, title: title, project: p.project, agent: a.ref, model: model,
                                  modelLabel: a.models.first { $0.id == model }?.label, runState: state, needs: needs,
                                  section: state == .working ? .working : .inbox, unseen: false, pinned: false, branch: p.branch,
                                  worktree: p.worktree, activity: activity, workingSince: state == .idle ? nil : now - ago * m,
                                  updatedAt: now - (state == .idle ? ago : 0) * m, additions: 0, deletions: 0)
            t.parentId = parent
            return t
        }
        let kids = [
            child("t-inbox-review", of: "t-inbox", "Review the inbox section rules", agent: "codex", model: "gpt-5.6-sol", .working,
                  activity: "Reading sidebar.rs", ago: 2),
            child("t-profile-bench", of: "t-profile", "Benchmark the scroll path", agent: "claude-code", model: "claude-sonnet-5-5",
                  .needsYou, needs: Needs(kind: .approval, text: "Run cargo bench -p trek-app --bench transcript_scroll"), ago: 4),
            child("t-tailscale-scout", of: "t-tailscale", "Check how pairing.rs picks its address", agent: "codex",
                  model: "gpt-6-astra", .idle, ago: 26),
        ].compactMap { $0 }
        threads += kids
        for k in kids { seq[k.id] = 0; items[k.id] = [] }
        // The parent whose sub-agent waits on the user says so, in the inbox.
        if let i = threads.firstIndex(where: { $0.id == "t-profile" }) {
            threads[i].needs = Needs(kind: .approval, text: "Sub-agent needs you")
            threads[i].needsThread = "t-profile-bench"
            threads[i].section = .inbox
        }
        var snoozed = ThreadSummary(id: "t-glass", title: "Try the Liquid Glass tab bar", project: projects[3].ref,
                                    agent: agents[0].ref, model: "claude-sonnet-5-5", modelLabel: "Sonnet 5.5", runState: .idle,
                                    needs: nil, section: .snoozed, unseen: false, pinned: false, branch: "main", worktree: false,
                                    activity: nil, workingSince: nil, updatedAt: now - 50 * m, additions: 12, deletions: 4)
        snoozed.snoozedUntil = Int64(SnoozePicker.suggested.timeIntervalSince1970 * 1000)
        threads.append(snoozed)
        seq[snoozed.id] = 0
        items[snoozed.id] = []

        func add(_ tid: String, _ body: ItemBody, at: Int64? = nil) {
            let n = nextSeq(tid)
            items[tid, default: []].append(TItem(id: newID(tid, body), seq: n, at: at, body: body))
        }
        func tool(_ kind: ToolKind, _ title: String, _ detail: String, _ status: ToolStatus = .done) -> ItemBody {
            .tool(ToolCall(callId: UUID().uuidString, tool: kind, title: title, detail: detail, status: status, output: "", added: nil, removed: nil))
        }
        add("t-inbox-review", .user(text: "Review how `own_section` orders snoozed, needs-you and settled threads. Advise only: list anything that looks wrong, with file and line.", images: 0), at: now - 2 * m)
        add("t-inbox-review", tool(.read, "Read", "crates/trek-core/src/store.rs"))
        add("t-inbox-review", tool(.search, "Search", "\"own_section(\" in crates/"))
        add("t-inbox-review", tool(.read, "Read", "crates/trek-app/src/sidebar.rs", .running))

        add("t-profile-bench", .user(text: "Benchmark scrolling a 3,000-item transcript before and after caching row heights. Report frames dropped per second.", images: 0), at: now - 4 * m)
        add("t-profile-bench", tool(.read, "Read", "crates/trek-app/benches/transcript_scroll.rs"))
        add("t-profile-bench", .assistant(text: "The bench exists already. I'll run it on the current build first, for the baseline.", streaming: false))
        // `-TrekDemoSignedOut 1`: a turn that failed because its agent's sign-in had ended.
        if UserDefaults.standard.bool(forKey: "TrekDemoSignedOut"), let i = threads.firstIndex(where: { $0.id == "t-worktree" }) {
            let hint = "Sign in to Codex again in Settings › Agents & Subscriptions."
            threads[i].runState = .failed
            threads[i].needs = Needs(kind: .failed, text: "Its sign-in has ended")
            if let codex = threads.first(where: { $0.agent.key == "codex" })?.agent { threads[i].agent = codex }
            threads[i].signIn = TurnSignIn(agent: "codex", label: "Sign in to Codex", hint: hint)
            add("t-worktree", .user(text: "Which job removes a merged worktree?", images: 0), at: now - 3 * 60 * m)
            add("t-worktree", .error("Unauthorized (401): the sign-in has ended. \(hint)"))
        }
        // What it asks, for its parent's thread to show: an approval, or with `-TrekDemoSubAsk`
        // one that looks destructive (`risky`), a question or a plan.
        switch UserDefaults.standard.string(forKey: "TrekDemoSubAsk") {
        case "risky":
            add("t-profile-bench", .approval(ApprovalRequest(requestId: "r-bench", title: "Run command",
                                                              detail: "rm -rf target/criterion && cargo bench -p trek-app --bench transcript_scroll", state: .pending)))
        case "question":
            add("t-profile-bench", .question(QuestionRequest(requestId: "r-bench", questions: [
                Question(header: "Baseline", question: "Which build is the baseline?", options: [
                    QuestionOption(label: "main", description: "What's released now"),
                    QuestionOption(label: "This branch, before the cache", description: "Isolates the change itself")],
                         multi: false, secret: false)], state: .pending, answers: nil)))
            setNeeds("t-profile", .question)
        case "plan":
            add("t-profile-bench", .plan(PlanRequest(requestId: "r-bench", markdown: "## Benchmark the scroll path\n\n1. Build `main` and this branch in release\n2. Run `transcript_scroll` five times on each\n3. Report dropped frames per second, with the spread", state: .pending)))
            setNeeds("t-profile", .plan)
        case "secret":
            askForSecret("t-profile-bench", "secret-demo-2", DemoSecret.subName, DemoSecret.subWhy)
            if let i = threads.firstIndex(where: { $0.id == "t-profile-bench" }) {
                threads[i].needs = Needs(kind: .question, text: DemoSecret.waiting(DemoSecret.subName, platform))
            }
            setNeeds("t-profile", .question)
        default:
            add("t-profile-bench", .approval(ApprovalRequest(requestId: "r-bench", title: "Run command", detail: "cargo bench -p trek-app --bench transcript_scroll", state: .pending)))
        }

        add("t-tailscale-scout", .user(text: "How does pairing.rs choose the address it puts in the QR code?", images: 0), at: now - 30 * m)
        add("t-tailscale-scout", tool(.read, "Read", "crates/trek-remote/src/pairing.rs"))
        add("t-tailscale-scout", .assistant(text: "`advertise_address()` takes the first private IPv4 address of an interface that's up. It never looks at Tailscale, so a phone on the tailnet gets the LAN address.", streaming: false))
        add("t-tailscale-scout", .turnEnd(tookSecs: 48))

        // A side chat from earlier, beside a thread: its sheet finds it again.
        if let p = thread("t-tailscale") {
            var side = ThreadSummary(id: "t-tailscale-side", title: "Where does the QR code get drawn?", project: p.project, agent: p.agent,
                                     model: p.model, modelLabel: p.modelLabel, runState: .idle, needs: nil, section: .settled,
                                     unseen: false, pinned: false, branch: p.branch, worktree: p.worktree, activity: nil,
                                     workingSince: nil, updatedAt: now - 18 * m, additions: 0, deletions: 0)
            side.access = .supervised
            threads.append(side)
            sideOf[side.id] = p.id
            seq[side.id] = 0
            items[side.id] = []
            add(side.id, .user(text: "Where does the QR code get drawn? Just point me at the file.", images: 0), at: now - 19 * m)
            add(side.id, tool(.search, "Search", "\"qr\" in crates/trek-app/src"))
            add(side.id, .assistant(text: "In `crates/trek-app/src/settings/phone.rs`: `pairing_qr()` builds the `trek://pair…` link and `qr_image()` draws it. The address in the link comes from `remote_endpoint()` in `remote.rs`.", streaming: false))
            add(side.id, .turnEnd(tookSecs: 6), at: now - 18 * m)
        }

        add("t-glass", .user(text: "Try the Liquid Glass tab bar on the main screen and tell me how it looks with the map behind it.", images: 0), at: now - 52 * m)
        add("t-glass", .assistant(text: "It reads well over the map in light mode. In dark mode the labels lose contrast over the satellite layer; a slightly stronger tint fixes it.", streaming: false))
        add("t-glass", .turnEnd(tookSecs: 95))
    }

    /// The parent's row says what kind of thing its sub-agent waits on.
    private func setNeeds(_ tid: String, _ kind: NeedsKind) {
        if let i = threads.firstIndex(where: { $0.id == tid }) { threads[i].needs = Needs(kind: kind, text: "Sub-agent needs you") }
    }

    /// `side_chat`: the newest side chat beside `tid`, or a new one started with `text`, as the
    /// Mac starts one: on the thread's agent and model, asking first, in no list.
    private func sideChat(_ tid: String, text: String?, images: Int, id: String?) {
        guard let parent = thread(tid) else { return refuse(id, .notFound, "No such thread") }
        guard sideOf[tid] == nil else { return refuse(id, .badRequest, "A side chat has no side chat of its own") }
        guard let text else {
            deliver(.sideChat(re: id, SideChatReply(threadId: tid, side: threads.last { sideOf[$0.id] == tid })), after: 0.12)
            return
        }
        let words = text.split(separator: " ").prefix(7).joined(separator: " ")
        var side = ThreadSummary(id: "t-side-\(sideOf.count + 1)", title: words.isEmpty ? "Side chat" : words, project: parent.project,
                                 agent: parent.agent, model: parent.model, modelLabel: parent.modelLabel, runState: .working, needs: nil,
                                 section: .settled, unseen: false, pinned: false, branch: parent.branch, worktree: parent.worktree,
                                 activity: "Thinking", workingSince: Self.now, updatedAt: Self.now, additions: 0, deletions: 0)
        side.effort = parent.effort
        side.access = .supervised
        threads.append(side)
        sideOf[side.id] = tid
        items[side.id] = []
        seq[side.id] = 0
        deliver(.sideChat(re: id, SideChatReply(threadId: tid, side: side)), after: 0.25)
        append(side.id, .user(text: text, images: images))
        answerAside(side.id)
    }

    /// A side chat's answer: short, as a quick question's is.
    private func answerAside(_ tid: String) {
        later(1.2) { [weak self] in
            self?.append(tid, .tool(ToolCall(callId: UUID().uuidString, tool: .search, title: "Search", detail: "\"prune\" in src/", status: .done, output: "", added: nil, removed: nil)))
            self?.update(tid) { $0.activity = "Reading src/worktrees.rs" }
        }
        later(2.6) { [weak self] in
            self?.finish(tid, with: "Short answer: it only removes worktrees whose branch is merged **and** whose thread is archived, so nothing in flight is touched.\n\n- The check is `is_stale()` in `src/worktrees.rs`\n- It runs once a day, at launch\n\nAsk again here whenever. The thread beside this one hasn't heard any of it.", took: 3)
        }
    }

    /// A sub-agent was answered or stopped: its parent's row says so.
    private func subAgentChanged(_ tid: String, to state: SubAgentState) {
        guard let parent = thread(tid)?.parentId else { return }
        update(parent) { p in
            if p.needsThread == tid {
                p.needs = nil
                p.needsThread = nil
                if p.section == .inbox, p.runState == .working { p.section = .working }
            }
            p.subAgents = p.subAgents?.map { s in
                var s = s
                if s.threadId == tid { s.state = state }
                return s
            }
        }
    }

    /// Snooze, wake, mark unread, regenerate the title and delete; false for the rest.
    private func moreThreadAction(_ tid: String, _ action: ThreadAction, id: String?) -> Bool {
        guard let t = thread(tid) else {
            refuse(id, .notFound, "No such thread")
            return true
        }
        switch action {
        case .resumeInterrupted:
            guard t.cutShort != nil, t.cutShort?.state != .resuming else {
                refuse(id, .conflict, "There's nothing to resume")
                return true
            }
            ack(id)
            update(tid) { $0.cutShort?.state = .resuming }
            // As a Mac's: Resuming until the agent is back, and then its turn; or, for
            // `-TrekDemoCutShort failing`, why it couldn't come back.
            later(2) { [weak self] in
                guard let self else { return }
                if UserDefaults.standard.string(forKey: "TrekDemoCutShort") == "failing" {
                    self.update(tid) { $0.cutShort?.state = .failed; $0.cutShort?.why = "Its session is gone, and starting again from a recap failed." }
                    return
                }
                self.update(tid) { $0.cutShort = nil; $0.runState = .working; $0.section = .working; $0.workingSince = Self.now; $0.activity = "Reopening its session" }
                self.append(tid, .user(text: "Carry on from where you were when Trek closed.", images: 0))
                self.respond(in: tid, to: "Carry on")
            }
            return true
        case .dismissInterrupted:
            ack(id)
            update(tid) { $0.cutShort = nil }
            return true
        case .snooze(let until, let preset):
            let calendar = Calendar.current
            let morning = { (days: Int) in
                calendar.date(bySettingHour: 9, minute: 0, second: 0, of: calendar.date(byAdding: .day, value: days, to: .now) ?? .now) ?? .now
            }
            let at: Date = switch preset {
            case .hour: .now.addingTimeInterval(3600)
            case .threeHours: .now.addingTimeInterval(3 * 3600)
            case .tomorrow: morning(1)
            case .nextWeek: morning(7)
            case nil: Date(timeIntervalSince1970: Double(until ?? 0) / 1000)
            }
            guard at > .now else {
                refuse(id, .badRequest, "That time has passed")
                return true
            }
            ack(id)
            update(tid) { $0.snoozedUntil = Int64(at.timeIntervalSince1970 * 1000); $0.section = .snoozed; $0.pinned = false }
        case .wake:
            ack(id)
            update(tid) { $0.snoozedUntil = nil; if $0.section == .snoozed { $0.section = .inbox } }
        case .markUnread:
            ack(id)
            update(tid) { $0.unseen = true }
        case .regenerateTitle:
            ack(id)
            later(1.2) { [weak self] in
                self?.update(tid) { $0.title = DemoMac.betterTitle(for: $0.id) ?? $0.title }
            }
        case .delete(let confirmed):
            let kids = threads.filter { $0.parentId == tid }
            guard confirmed else {
                var words = t.worktree
                    ? ["The thread and its transcript are deleted from Trek, and its worktree with them. This can't be undone."]
                    : ["The thread and its transcript are deleted from Trek. This can't be undone."]
                if !kids.isEmpty { words.append(kids.count == 1 ? "Its sub-agent is deleted with it." : "Its \(kids.count) sub-agents are deleted with it.") }
                if t.worktree {
                    words.append("2 uncommitted changes in the worktree would be lost.")
                    words.append("\(t.branch ?? "Its branch") keeps its 2 commits that \(t.base ?? "main") doesn't have.")
                }
                refuse(id, .conflict, words.joined(separator: " "))
                return true
            }
            ack(id, after: 0.3)
            for gone in [tid] + kids.map(\.id) {
                threads.removeAll { $0.id == gone }
                items[gone] = nil
                deliver(.threadRemoved(gone), after: 0.3)
            }
        default:
            return takeLimitAction(tid, action, id: id)
        }
        return true
    }

    /// Titles first, then messages, as the Mac's search finds them.
    private func search(_ query: String, limit: Int, id: String?) {
        let q = query.trimmingCharacters(in: .whitespaces).lowercased()
        var results: [SearchResult] = []
        for t in threads where t.title.lowercased().contains(q) {
            results.append(SearchResult(thread: t))
        }
        for t in threads where !results.contains(where: { $0.id == t.id }) {
            for item in items[t.id] ?? [] {
                let text: String
                switch item.body {
                case .user(let s, _, _), .assistant(let s, _): text = s
                default: continue
                }
                guard let hit = text.range(of: q, options: [.caseInsensitive, .diacriticInsensitive]) else { continue }
                // A few words either side, on one line.
                let from = text.index(hit.lowerBound, offsetBy: -min(40, text.distance(from: text.startIndex, to: hit.lowerBound)))
                let to = text.index(hit.upperBound, offsetBy: min(60, text.distance(from: hit.upperBound, to: text.endIndex)))
                let lead = from > text.startIndex ? "…" : ""
                let snippet = lead + text[from..<to].replacingOccurrences(of: "\n", with: " ") + (to < text.endIndex ? "…" : "")
                let start = lead.unicodeScalars.count + text[from..<hit.lowerBound].unicodeScalars.count
                results.append(SearchResult(thread: t, snippet: snippet, ranges: [[start, start + text[hit].unicodeScalars.count]]))
                break
            }
        }
        deliver(.searchResults(re: id, SearchResults(query: query, results: Array(results.prefix(limit)))), after: 0.35)
    }
}

// MARK: Links between threads, and a note with a picture

extension MockHost {
    /// A thread whose agent started two threads and then handed its work to a fresh one, those
    /// threads (each with its row back), and a note with a picture in it.
    /// A thread whose agent opened a pull request, then watched CI and cut a release: each a live
    /// card that moves on by itself and waits where the user has a button to press (Resolve
    /// conflicts, Merge, Re-run). `-TrekDemoCard <state>` holds one card in one state instead.
    private func seedCards() {
        let now = Self.now
        let m: Int64 = 60_000
        let id = "t-card"
        let a = agents.first { $0.key == "claude-code" }!
        let row = ThreadSummary(id: id, title: "Ship the session refresh fix", project: projects.first { $0.id == "p-trek" }?.ref,
                                agent: a.ref, model: "claude-opus-5-5", modelLabel: a.models.first { $0.id == "claude-opus-5-5" }?.label,
                                runState: .idle, needs: nil, section: .inbox, unseen: false, pinned: false, branch: "feat/session-refresh",
                                worktree: true, activity: nil, workingSince: nil, updatedAt: now, additions: 128, deletions: 36)
        threads.insert(row, at: min(1, threads.count))
        // As a real Mac numbers them (from when it first served the thread, in µs): a launch
        // holding another state isn't taken for the copy the phone kept from the last one.
        seq[id] = now * 1000
        // And what the phone kept from an earlier launch goes whole (its cards may be others).
        rewritten[id] = now * 1000
        items[id] = []
        let ask = ItemBody.user(text: "Open a PR for the session refresh fix, watch its checks, merge it when it's green, then cut a nightly.",
                                images: 0)
        put(id, TItem(id: newID(id, ask), seq: 0, at: now - 6 * m, body: ask))
        append(id, .assistant(text: "Pushing the branch and opening the pull request.", streaming: false))
        if let held = DemoMac.heldCard {
            showCard(held, then: false)
        } else {
            showCard("pr-creating", then: true)
        }
    }

    /// The `t-card` thread's card of `state`'s family shows `state` (a new card when the family
    /// is new), and (`then`) moves on by itself when the demo says it does.
    private func showCard(_ state: String, then: Bool) {
        let tid = "t-card"
        let family = String(state.prefix { $0 != "-" })
        if cardItems[family] == nil {
            switch family {
            case "run": append(tid, .assistant(text: "Merged #128. CI is running on main.", streaming: false))
            case "release": append(tid, .assistant(text: "CI is green. Cutting a nightly.", streaming: false))
            default: break
            }
        }
        let body = ItemBody.card(DemoMac.card(state))
        let iid = cardItems[family] ?? newID(tid, body)
        cardItems[family] = iid
        cardStates[family] = state
        put(tid, TItem(id: iid, seq: 0, body: body))
        guard then else { return }
        var next = DemoMac.nextCard(after: state)
        if state == "run-running", cardRerun { next = ("run-passed", 4) }
        guard let (after, secs) = next else { return }
        later(secs) { [weak self] in
            // Moved on meanwhile (a button was pressed): that one goes on from there.
            guard let self, self.cardStates[family] == state else { return }
            self.showCard(after, then: true)
        }
    }

    /// A card's button pressed on the phone.
    func takeCardAction(_ tid: String, key: String, _ action: CardAction, id: String?) {
        let family = cardStates.first { DemoMac.card($0.value).key == key }?.key
        guard tid == "t-card", let family, let state = cardStates[family] else {
            return deliver(.error(re: id, code: .notFound, message: "That card isn't in the thread any more"))
        }
        guard let next = DemoMac.cardAfter(action, on: state) else {
            return deliver(.error(re: id, code: .conflict, message: "It can't do that right now"))
        }
        ack(id)
        if action == .rerun, family == "run" { cardRerun = true }
        later(0.4) { [weak self] in self?.showCard(next, then: DemoMac.heldCard == nil) }
    }

    /// The threads of the demo's own bots (MockHostBotChats.swift), there once Bots is asked for:
    /// a bot's thread is an ordinary thread. One is at work, one waits for a yes, the rest are done.
    func seedBotThreads() {
        guard thread("t-fern") == nil, let a = agents.first(where: { $0.key == "claude-code" }) ?? agents.first else { return }
        let now = Self.now
        let m: Int64 = 60_000
        let none = ProjectRef(id: "", name: "No project", hue: 272, monogram: "··")
        func row(_ id: String, _ title: String, _ state: RunState, needs: Needs? = nil, activity: String? = nil, ago: Int64) -> ThreadSummary {
            ThreadSummary(id: id, title: title, project: none, agent: a.ref, model: a.models.first?.id, modelLabel: a.models.first?.label,
                          runState: state, needs: needs, section: state == .working ? .working : needs != nil ? .inbox : .settled,
                          unseen: false, pinned: false, branch: nil, worktree: false, activity: activity,
                          workingSince: state == .working ? now - ago * m : nil, updatedAt: now - ago * m, additions: 0, deletions: 0)
        }
        func add(_ tid: String, _ body: ItemBody, at: Int64? = nil) {
            items[tid, default: []].append(TItem(id: newID(tid, body), seq: nextSeq(tid), at: at, body: body))
        }
        func read(_ page: String, _ status: ToolStatus = .done) -> ItemBody {
            .tool(ToolCall(callId: "c-\(page)", tool: .web, title: "Read", detail: page, status: status, output: "", added: nil, removed: nil))
        }
        typealias C = DemoBotChats
        var rows = [
            row("t-fern", "Compare three plans", .working, activity: "Reading the third page", ago: 4),
            row("t-hazel", "This morning's reports", .needsYou, needs: Needs(kind: .approval, text: C.hazelAsks), ago: 5),
        ]
        rows += C.tasks.values.flatMap { $0 }.map { row($0.id, $0.title, $0.failed ? .failed : .idle, ago: $0.hoursAgo * 60) }
        rows = rows.map { Self.shown($0, as: shows) }
        threads.append(contentsOf: rows)
        for t in rows { seq[t.id] = 0; items[t.id] = [] }

        // A bot's first message carries who it is before what was asked; a chat shows the ask.
        let yesterday = now - 24 * 60 * m
        add("t-fern", .user(text: C.firstMessage("Fern", role: "Research", standing: "Watch what small teams pay for their tools.",
                                                 ask: "Put together this week's reading list."), images: 0), at: yesterday)
        add("t-fern", .assistant(text: "The weekly reading list is ready: eight links, and two are worth your time. Both are about pricing a small team’s tools, which you asked me to watch.", streaming: false))
        add("t-fern", .turnEnd(tookSecs: 96), at: yesterday + 96_000)
        add("t-fern", .user(text: "Compare the three plans on the pages I sent. Which one fits a team of five?", images: 0), at: now - 4 * m)
        add("t-fern", .assistant(text: "I’ll read all three and line them up by seats, storage and price.", streaming: false))
        add("t-fern", read("northwind.example/pricing"))
        add("t-fern", read("harbor.example/plans"))
        add("t-fern", read("cedar.example/teams", .running))

        add("t-hazel", .user(text: C.firstMessage("Hazel", role: "Watches the issue tracker", standing: "Read the new reports each morning. Ask before you close one.",
                                                  ask: "Go through this morning's reports."), images: 0), at: now - 9 * m)
        add("t-hazel", .assistant(text: "Seven new reports since yesterday. Five are labelled and passed on. Two say what an older one already says: the export button does nothing in a shared folder. \(C.hazelAsks)", streaming: false))
        add("t-hazel", .approval(ApprovalRequest(requestId: "r-hazel", title: "Run command", detail: "gh issue close 219 221 --reason duplicate", state: .pending)))

        for task in C.tasks.values.flatMap({ $0 }) {
            let at = now - task.hoursAgo * 60 * m
            add(task.id, .user(text: task.ask, images: 0), at: at)
            if task.failed {
                add(task.id, .error(task.answer))
            } else {
                add(task.id, .assistant(text: task.answer, streaming: false))
                add(task.id, .turnEnd(tookSecs: 64), at: at + 64_000)
            }
        }
        for t in rows { deliver(.thread(t)) }
    }

    private func seedLinks() {
        let now = Self.now
        let m: Int64 = 60_000
        let atlas = projects[2].ref
        func row(_ id: String, _ title: String, agent key: String, model: String, _ state: RunState, needs: Needs? = nil,
                 activity: String? = nil, ago: Int64) -> ThreadSummary {
            let a = agents.first { $0.key == key }!
            return ThreadSummary(id: id, title: title, project: atlas, agent: a.ref, model: model,
                                 modelLabel: a.models.first { $0.id == model }?.label, runState: state, needs: needs,
                                 section: needs != nil ? .inbox : state == .working ? .working : .inbox, unseen: false, pinned: false,
                                 branch: "develop", worktree: false, activity: activity,
                                 workingSince: state == .working ? now - ago * m : nil, updatedAt: now - ago * m, additions: 0, deletions: 0)
        }
        let lead = "t-split"
        var docs = row("t-split-docs", "Document the v2 settings schema", agent: "codex", model: "gpt-6-astra", .working,
                       activity: "Editing docs/settings.md", ago: 3)
        docs.startedBy = lead
        var tests = row("t-split-tests", "Migration tests for old settings files", agent: "claude-code", model: "claude-sonnet-5-5",
                        .needsYou, needs: Needs(kind: .approval, text: "Run pnpm test settings"), ago: 5)
        tests.startedBy = lead
        tests.ask = RowAsk(requestId: "r-split", detail: "pnpm test settings")
        var next = row("t-split-next", "Finish the settings migration", agent: "claude-code", model: "claude-opus-5-5", .idle, ago: 1)
        next.continuedFrom = lead
        let first = row(lead, "Split up the settings migration", agent: "claude-code", model: "claude-opus-5-5", .idle, ago: 2)
        threads.insert(contentsOf: [first, next, docs, tests], at: 4)
        for t in [first, next, docs, tests] { seq[t.id] = 0; items[t.id] = [] }

        func add(_ tid: String, _ body: ItemBody, at: Int64? = nil) {
            let n = nextSeq(tid)
            items[tid, default: []].append(TItem(id: newID(tid, body), seq: n, at: at, body: body))
        }
        func link(_ kind: ThreadLinkKind, _ t: ThreadSummary, _ state: LinkedThreadState? = nil) -> ItemBody {
            .threadLink(ThreadLink(link: kind, threadId: t.id, title: t.title, agent: t.agent, state: state))
        }
        add(lead, .user(text: "The settings migration is too big for one go. Split it: docs and tests in threads of their own, and carry on with the code.", images: 0), at: now - 40 * m)
        add(lead, .assistant(text: "I'll start a thread for the schema docs and one for the migration tests, so they run alongside, then do the loader myself.", streaming: false))
        add(lead, link(.started, docs, .working))
        add(lead, link(.started, tests, .working))
        add(lead, .assistant(text: "Both are running. The loader now reads v1 files and writes v2; my context is nearly full, so I'm handing the rest to a fresh thread with a brief.", streaming: false))
        add(lead, link(.continuedIn, next, .working))
        add(lead, .turnEnd(tookSecs: 214))

        add(next.id, link(.continuedFrom, first))
        add(next.id, .user(text: "You're taking over from another thread. Goal: migrate settings to v2. Done: the loader reads v1 and writes v2. Next: drop the v1 writer, then run the suite.", images: 0), at: now - 6 * m)
        add(next.id, .assistant(text: "The v1 writer is gone and the suite passes. The docs and tests threads are still yours to check.", streaming: false))
        add(next.id, .turnEnd(tookSecs: 260))

        for kid in [docs, tests] {
            add(kid.id, link(.startedBy, first))
            add(kid.id, .user(text: kid.id == docs.id ? "Write docs/settings.md for the v2 schema: every key, its type and default." : "Add tests that load every v1 settings file in fixtures/ and check the v2 result.", images: 0), at: now - 30 * m)
        }
        add(docs.id, .tool(ToolCall(callId: "c-docs", tool: .edit, title: "Edit", detail: "docs/settings.md", status: .running, output: "", added: nil, removed: nil)))
        add(tests.id, .approval(ApprovalRequest(requestId: "r-split", title: "Run command", detail: "pnpm test settings", state: .pending)))

        notes.append(Note(id: "n-sketch", title: "Sync flow", body: "# Sync flow\n\nFrom the whiteboard after standup:\n\n![Whiteboard](\(DemoMac.whiteboard))\n\n- [ ] Queue sends while offline\n- [x] Retry with backoff", modified: now - 12 * m))
    }
}
