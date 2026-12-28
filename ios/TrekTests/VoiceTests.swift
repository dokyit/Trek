import Foundation
import Testing
@testable import Trek

/// Trek by voice and from Shortcuts (Intents/Voice.swift): what it says, which thread it means,
/// what it sends, and that a machine that doesn't answer is named rather than waited on for ever.
@MainActor
struct VoiceTests {
    // MARK: Fixtures

    /// A clock run by hand: each wait moves it on by what was asked, at once.
    @MainActor
    private final class HandClock {
        private let start = ContinuousClock.now
        private(set) var elapsed: Duration = .zero
        var time: VoiceTime {
            VoiceTime(now: { [unowned self] in start + elapsed },
                      sleep: { [unowned self] d in elapsed += d; await Task.yield() })
        }
    }

    private static let claude = AgentRef(key: "claude-code", name: "Claude Code")
    private static let trek = ProjectRef(id: "studio:p1", name: "trek", hue: 24, monogram: "TR")
    private static let now = Date(timeIntervalSince1970: 1_800_000_600)
    private static let tenMinutesAgo: Int64 = 1_800_000_000_000

    private func thread(_ id: String, _ title: String, state: RunState = .idle, needs: Needs? = nil,
                        section: ThreadSection = .inbox, updated: Int64 = tenMinutesAgo, ask: RowAsk? = nil,
                        project: ProjectRef? = trek) -> ThreadSummary {
        var t = ThreadSummary(id: id, title: title, project: project, agent: Self.claude, model: nil, modelLabel: nil,
                              runState: state, needs: needs, section: section, unseen: false, pinned: false, branch: nil,
                              worktree: false, activity: nil, workingSince: nil, updatedAt: updated, additions: 0, deletions: 0)
        t.ask = ask
        return t
    }

    /// A machine that's connected and has listed its threads.
    private func studio(_ backend: Backend = RecordingBackend()) -> HostLink {
        var paired = PairedMac.demo
        paired.hostId = "studio"
        paired.hostName = "Studio"
        let link = HostLink(paired: paired, backend: backend)
        link.connection = .connected
        link.listed = true
        return link
    }

    // MARK: What needs me

    @Test func nothingWaitingSaysWhatsAtWork() {
        #expect(Voice.needsYouWords([], atWork: 0) == "Nothing needs you.")
        #expect(Voice.needsYouWords([], atWork: 1) == "Nothing needs you. One thread is at work.")
        #expect(Voice.needsYouWords([], atWork: 3) == "Nothing needs you. 3 threads are at work.")
    }

    @Test func oneWaitingThreadIsSaidInFull() {
        let t = thread("studio:a", "Fix login", state: .needsYou, needs: Needs(kind: .approval, text: "Run ./migrate"))
        #expect(Voice.needsYouWords([t], atWork: 2, where: { _ in " in trek" })
                == "“Fix login” in trek wants your OK: Run ./migrate.")
    }

    @Test func eachKindOfWaitHasItsOwnWords() {
        #expect(Voice.about(thread("a", "Counters", needs: Needs(kind: .question, text: "Where should the counters live?")))
                == "“Counters” asks: Where should the counters live?")
        #expect(Voice.about(thread("a", "Vite", needs: Needs(kind: .failed, text: "Build failed: 3 type errors")))
                == "“Vite” stopped: Build failed: 3 type errors.")
        #expect(Voice.about(thread("a", "Docs", needs: Needs(kind: .plan, text: "Plan ready: 5 steps")))
                == "“Docs”: Plan ready: 5 steps.")
        #expect(Voice.about(thread("a", "Old", state: .failed)) == "“Old” stopped with an error.")
        var parent = thread("a", "Profile", needs: Needs(kind: .approval, text: "Sub-agent needs you"))
        parent.needsThread = "a-kid"
        #expect(Voice.about(parent) == "“Profile” has a sub-agent waiting on you.")
    }

    @Test func manyWaitingAreCountedAndOnlyThreeRead() {
        let four = (1...4).map { thread("s:\($0)", "T\($0)", needs: Needs(kind: .question, text: "Q\($0)?")) }
        let words = Voice.needsYouWords(four, atWork: 0)
        #expect(words.hasPrefix("4 threads need you. "))
        #expect(words.contains("“T3” asks: Q3?"))
        #expect(!words.contains("T4"))
        #expect(words.hasSuffix(" And 1 more."))
    }

    @Test func snoozedAndSettledThreadsDontWait() {
        let threads = [
            thread("s:a", "Waiting", state: .needsYou, needs: Needs(kind: .question, text: "?"), updated: 1),
            thread("s:b", "Snoozed", state: .needsYou, needs: Needs(kind: .question, text: "?"), section: .snoozed),
            thread("s:c", "Settled", state: .needsYou, needs: Needs(kind: .question, text: "?"), section: .settled),
            thread("s:d", "Newer", state: .failed, updated: 2),
        ]
        #expect(Voice.waiting(threads).map(\.title) == ["Newer", "Waiting"])
    }

    // MARK: Is my agent done

    @Test func theLatestThreadIsTheOneLastAtWork() {
        var working = thread("s:w", "Working", state: .working, updated: 100)
        working.workingSince = 500
        let threads = [
            working,
            thread("s:r", "Recent", updated: 300),
            thread("s:z", "Snoozed", section: .snoozed, updated: 900),
            { var t = thread("s:k", "Sub-agent", updated: 950); t.parentId = "s:r"; return t }(),
        ]
        #expect(Voice.latest(threads)?.title == "Working")
    }

    @Test func statusSaysDoneWorkingOrWaiting() {
        var done = thread("s:a", "Fix login", updated: Self.tenMinutesAgo)
        done.additions = 12
        done.deletions = 3
        let doneWords = Voice.statusWords(done, now: Self.now)
        #expect(doneWords.hasPrefix("Yes. “Fix login” finished "))
        #expect(doneWords.contains("10 minutes ago"))
        #expect(doneWords.hasSuffix("12 lines added, 3 removed."))

        var working = thread("s:a", "Fix login", state: .working)
        working.workingSince = Self.tenMinutesAgo
        working.activity = "Reading store.rs"
        #expect(Voice.statusWords(working, now: Self.now) == "Not yet. “Fix login” is still working, for 10 minutes: Reading store.rs.")

        let asking = thread("s:a", "Fix login", state: .needsYou, needs: Needs(kind: .approval, text: "Run ./migrate"))
        #expect(Voice.statusWords(asking, now: Self.now) == "Not yet. It's waiting on you. “Fix login” wants your OK: Run ./migrate.")
        #expect(!Voice.isDone(asking) && Voice.isDone(done) && !Voice.isDone(working))
    }

    // MARK: Allow or deny

    @Test func onlyApprovalsTheMacSentCanBeAnswered() {
        let threads = [
            thread("s:a", "Has ask", state: .needsYou, needs: Needs(kind: .approval, text: "Run x"), ask: RowAsk(requestId: "r1")),
            thread("s:b", "Older Mac", state: .needsYou, needs: Needs(kind: .approval, text: "Run y")),
            thread("s:c", "Question", state: .needsYou, needs: Needs(kind: .question, text: "Which?"), ask: nil),
        ]
        #expect(Voice.approvals(threads).map(\.title) == ["Has ask"])
        #expect(Voice.noApproval(Array(threads.dropFirst()), excuse: nil)
                == "“Older Mac” wants your OK, but its computer runs an older Trek. Open Trek to answer it.")
        // A sub-agent's approval is answered in its own thread, not "an older Trek".
        var parent = thread("s:p", "Profile", state: .needsYou, needs: Needs(kind: .approval, text: "Sub-agent needs you"))
        parent.needsThread = "s:kid"
        #expect(Voice.noApproval([parent], excuse: nil)
                == "Nothing is waiting for your OK. “Profile” has a sub-agent waiting on you. Open Trek to answer it.")
        #expect(Voice.noApproval([threads[2]], excuse: nil)
                == "Nothing is waiting for your OK. “Question” asks: Which? Open Trek to answer it.")
    }

    @Test func allowSendsTheApprovalAndSaysSoOnceTheMacTookIt() async throws {
        let backend = RecordingBackend()
        let link = studio(backend)
        let model = AppModel()
        model.links = [link]
        model.threads = [thread("studio:a", "Fix login", state: .needsYou, needs: Needs(kind: .approval, text: "Run ./migrate"),
                                ask: RowAsk(requestId: "r7"))]
        let voice = Voice(model: model)
        let answering = Task { try await voice.answer("studio:a", requestId: "r7", allow: true) }
        while backend.sent.isEmpty { await Task.yield() }
        guard case .answer(let tid, let rid, .approval(.allow, read: true)) = backend.sent[0].message else {
            Issue.record("sent \(backend.sent[0].message)")
            return
        }
        #expect(tid == "a" && rid == "r7")
        model.handle(.ack(re: try #require(backend.sent[0].id), threadId: nil), from: link)
        #expect(try await answering.value == "Allowed. Claude Code carries on.")
    }

    @Test func anAnswerTheMacNeverAcksIsCalledLostInTime() async throws {
        let model = AppModel()
        model.links = [studio()]
        model.threads = [thread("studio:a", "Fix login", state: .needsYou, needs: Needs(kind: .approval, text: "Run x"),
                                ask: RowAsk(requestId: "r1"))]
        let clock = HandClock()
        var voice = Voice(model: model)
        voice.time = clock.time
        voice.replyPatience = .milliseconds(300)
        do {
            _ = try await voice.answer("studio:a", requestId: "r1", allow: false)
            Issue.record("answered without the Mac taking it")
        } catch let e as VoiceError {
            #expect(e.text == Voice.lost)
        }
        // It gave up at its own patience, not the 12 s a real answer gets. Timed on its own clock:
        // on the wall's, the wait also queues behind every other test on the main actor.
        #expect(clock.elapsed == .milliseconds(300))
    }

    // MARK: Machines that don't answer

    @Test func aMachineThatNeverConnectsIsNamedNotWaitedOn() async {
        let link = studio(NeverConnects())
        link.connection = .connecting
        link.listed = false
        let model = AppModel()
        model.links = [link]
        let clock = HandClock()
        var voice = Voice(model: model)
        voice.time = clock.time
        voice.patience = .milliseconds(400)
        do {
            _ = try await voice.whatNeedsMe()
            Issue.record("answered without the machine")
        } catch let e as VoiceError {
            #expect(e.text.hasPrefix("Couldn't reach Studio in time."))
        } catch {
            Issue.record("\(error)")
        }
        // Named once its patience was up, and no later.
        #expect(clock.elapsed >= .milliseconds(400) && clock.elapsed < .milliseconds(600))
    }

    @Test func aMachineThatRefusesThisPhoneEndsTheWaitAtOnce() async {
        let link = studio(NeverConnects())
        link.connection = .unauthorized("no")
        let model = AppModel()
        model.links = [link]
        let clock = HandClock()
        var voice = Voice(model: model)
        voice.time = clock.time
        voice.patience = .seconds(30)
        let reach = await voice.reach()
        #expect(reach.refused.map(\.name) == ["Studio"])
        #expect(reach.excuse?.contains("Studio no longer knows this") == true)
        #expect(clock.elapsed == .zero, "not the 30 s of patience")
    }

    @Test func oneMachineAnsweringIsEnoughAndTheOtherIsNamed() async throws {
        let quiet = studio(NeverConnects())
        quiet.paired.hostId = "pc"
        quiet.paired.hostName = "T-Book"
        quiet.connection = .offline("")
        quiet.listed = false
        let model = AppModel()
        model.links = [studio(), quiet]
        model.threads = [thread("studio:a", "Fix login", state: .needsYou, needs: Needs(kind: .question, text: "Which?"))]
        var voice = Voice(model: model)
        voice.patience = .milliseconds(300)
        let found = try await voice.whatNeedsMe()
        #expect(found.threads.map(\.title) == ["Fix login"])
        // Studio's are the only threads: its name goes unsaid.
        #expect(found.words.hasPrefix("“Fix login” in trek asks: Which?"))
        #expect(found.words.contains("Couldn't reach T-Book in time."))
    }

    // MARK: Start a thread

    @Test func startingAThreadUsesTheMachinesDefaultsAndTheProjectsWorktree() async throws {
        let backend = RecordingBackend()
        let link = studio(backend)
        link.agents = [AgentOption(key: "codex", name: "Codex", defaultModel: nil, models: []),
                       AgentOption(key: "claude-code", name: "Claude Code", defaultModel: "opus", models: [ModelOption(id: "opus", label: "Opus")])]
        link.macSettings = DemoMac.settings()
        link.macSettings?.defaultAgent = "claude-code"
        link.macSettings?.defaultModel = "opus"
        let model = AppModel()
        model.allowSharing()
        model.links = [link]
        model.projects = [ProjectSummary(id: "studio:p1", name: "trek", hue: 24, monogram: "TR", branch: "main", isRepo: true)]
        var voice = Voice(model: model)
        voice.settingsPatience = .milliseconds(50)
        let starting = Task { try await voice.startThread(project: "studio:p1", task: "  Add a dark mode toggle  ") }
        while !backend.sent.contains(where: { if case .newThread = $0.message { true } else { false } }) { await Task.yield() }
        let sent = try #require(backend.sent.last)
        guard case .newThread(let pid, let agent, _, let text, let worktree, _, _, _, _, _, _, _) = sent.message else {
            Issue.record("sent \(sent.message)")
            return
        }
        // The machine's default, not its first agent.
        #expect(pid == "p1" && agent == "claude-code" && text == "Add a dark mode toggle" && worktree)
        model.handle(.ack(re: try #require(sent.id), threadId: "t9"), from: link)
        #expect(try await starting.value == "Started “Add a dark mode toggle” in trek with Claude Code.")
    }

    @Test func aMachineThatDoesntSayItsDefaultsStartsNothing() async {
        let backend = RecordingBackend()
        let link = studio(backend)
        link.agents = [AgentOption(key: "codex", name: "Codex", defaultModel: nil, models: []),
                       AgentOption(key: "claude-code", name: "Claude Code", defaultModel: nil, models: [])]
        let model = AppModel()
        model.allowSharing()
        model.links = [link]
        model.projects = [ProjectSummary(id: "studio:p1", name: "trek", hue: 24, monogram: "TR", branch: nil, isRepo: true)]
        var voice = Voice(model: model)
        voice.settingsPatience = .milliseconds(50)
        await #expect(throws: VoiceError.self) { try await voice.startThread(project: "studio:p1", task: "Hi") }
        #expect(!backend.sent.contains { if case .newThread = $0.message { true } else { false } },
                "not the first agent in its place")
    }

    @Test func allowReadsTheWholeRequestNotItsSummary() {
        var t = thread("s:a", "Clean", state: .needsYou, needs: Needs(kind: .approval, text: "Run cargo test -p auth?"),
                       ask: RowAsk(requestId: "r1", detail: "cargo test -p auth\nrm -rf target"))
        #expect(Voice.askWords(t) == "Claude Code in “Clean” asks: Run cargo test -p auth? In full: cargo test -p auth; then rm -rf target. Allow it?")
        t.ask = RowAsk(requestId: "r1", detail: "./migrate")
        t.needs = Needs(kind: .approval, text: "Run ./migrate")
        #expect(Voice.askWords(t) == "Claude Code in “Clean” asks: Run ./migrate. Allow it?", "a one-line request isn't said twice")
        t.ask = RowAsk(requestId: "r1", detail: String(repeating: "x", count: 300))
        #expect(Voice.askWords(t) == nil, "too long to judge by ear: read in the app")
    }

    @Test func anAnswerGoesOnlyToTheRequestThatWasReadOut() async {
        let backend = RecordingBackend()
        let model = AppModel()
        model.links = [studio(backend)]
        // Read out r1; meanwhile the thread moved on to r2.
        model.threads = [thread("studio:a", "Fix", state: .needsYou, needs: Needs(kind: .approval, text: "Run y"),
                                ask: RowAsk(requestId: "r2"))]
        let voice = Voice(model: model)
        await #expect(throws: VoiceError.self) { try await voice.answer("studio:a", requestId: "r1", allow: true) }
        #expect(backend.sent.isEmpty)
    }

    @Test func startingAThreadNeverSkipsTheSharingQuestion() async {
        let backend = RecordingBackend()
        let link = studio(backend)
        link.agents = [AgentOption(key: "claude-code", name: "Claude Code", defaultModel: nil, models: [])]
        let model = AppModel.neverAsked()
        model.links = [link]
        model.projects = [ProjectSummary(id: "studio:p1", name: "trek", hue: 24, monogram: "TR", branch: nil, isRepo: false)]
        var voice = Voice(model: model)
        voice.settingsPatience = .milliseconds(50)
        await #expect(throws: VoiceError.self) { try await voice.startThread(project: "studio:p1", task: "Hi") }
        #expect(!backend.sent.contains { if case .newThread = $0.message { true } else { false } })
        #expect(model.sharingAsk == nil, "no sheet comes up behind a spoken request")
    }

    // MARK: Words and names

    @Test func spokenProjectNamesMatchLoosely() {
        let all = [ProjectEntity(id: "s:1", name: "trek-site", machine: "Studio"),
                   ProjectEntity(id: "s:2", name: "Trek", machine: "Studio"),
                   ProjectEntity(id: "s:3", name: "mausbot", machine: "Studio")]
        #expect(VoiceCatalog.matching("trek", in: all).map(\.id) == ["s:2"])
        #expect(VoiceCatalog.matching("trek site", in: all).map(\.id) == ["s:1"])
        #expect(VoiceCatalog.matching("Maus", in: all).map(\.id) == ["s:3"])
        #expect(VoiceCatalog.matching("the mausbot project", in: all).map(\.id) == ["s:3"])
    }

    @Test func projectsAreRememberedPerMachine() {
        let defaults = UserDefaults(suiteName: "trek-tests-\(UUID().uuidString)")!
        let before = VoiceCatalog.defaults
        VoiceCatalog.defaults = defaults
        defer { VoiceCatalog.defaults = before }
        let link = studio()
        let p = ProjectSummary(id: "p1", name: "trek", hue: 1, monogram: "T", branch: nil, isRepo: true)
        #expect(VoiceCatalog.remember([p], on: link))
        #expect(!VoiceCatalog.remember([p], on: link), "the same list again changes nothing")
        let saved = VoiceCatalog.projects().filter { $0.id == "studio:p1" }
        #expect(saved.map(\.name) == ["trek"] && saved.map(\.machine) == ["Studio"])
        VoiceCatalog.forget(host: "studio")
        #expect(!VoiceCatalog.projects().contains { $0.id == "studio:p1" })
    }

    // MARK: This iPhone alone (no computer paired)

    private func thisPhone() -> HostLink {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let link = HostLink(paired: .phone, backend: PhoneHost(store: PhoneStore(root: root)))
        link.connection = .connected
        link.listed = true
        return link
    }

    @Test func withOnlyThisPhoneItsThreadsAreWhatNeedsYou() async throws {
        let phone = thisPhone()
        let model = AppModel()
        model.links = [phone]
        var stuck = thread(phone.qualified("p-1"), "Plan the trip", state: .failed, project: nil)
        stuck.needs = Needs(kind: .failed, text: "The key was refused")
        model.threads = [stuck, thread(phone.qualified("p-2"), "Draft", state: .working, project: nil)]
        var voice = Voice(model: model)
        voice.patience = .milliseconds(200)
        let found = try await voice.whatNeedsMe()
        #expect(found.words == "“Plan the trip” stopped: The key was refused.", "no machine named, no computer asked for")
        let status = try await voice.status(of: nil)
        #expect(status.thread.title == "Plan the trip" || status.thread.title == "Draft")
    }

    @Test func thisPhonesThreadsAreNamedBesideAComputers() async throws {
        let phone = thisPhone()
        let model = AppModel()
        model.links = [studio(), phone]
        model.threads = [thread(phone.qualified("p-1"), "Local", state: .needsYou, needs: Needs(kind: .question, text: "Which?"), project: nil),
                         thread("studio:a", "Remote", state: .working)]
        let voice = Voice(model: model)
        #expect(voice.place(model.threads[0]) == " on this \(ThisDevice.noun)")
        #expect(voice.place(model.threads[1]) == " in trek on Studio")
    }

    @Test func thisPhoneIsAPlaceToStartAThread() async throws {
        let phone = thisPhone()
        // The on-device model: nothing leaves the phone, so no sharing question.
        phone.agents = [AgentOption(key: PhoneAgents.onDevice, name: "On device", defaultModel: nil, models: [])]
        #expect(VoiceCatalog.phone([phone]).map(\.id) == [phone.qualified("")])
        #expect(VoiceCatalog.phone([thisPhone()]).isEmpty, "not before it has an agent")
        let model = AppModel()
        model.allowSharing()
        model.links = [phone]
        // What the app's `attach` does: the phone's replies reach the model.
        phone.backend.onMessage = { [weak model, weak phone] m in if let phone { model?.handle(m, from: phone) } }
        var voice = Voice(model: model)
        voice.replyPatience = .seconds(5)
        // No project, no settings to wait for: it goes straight to the phone, which starts it, or
        // (a simulator without the on-device model) answers for itself that it can't.
        do {
            let words = try await voice.startThread(project: phone.qualified(""), task: "Plan the trip")
            #expect(words == "Started “Plan the trip” on this \(ThisDevice.noun) with On device.")
        } catch let e as VoiceError {
            #expect(e.text.contains("isn't available on this \(ThisDevice.noun)"), "\(e.text)")
        }
    }

    @Test func machinesAreListedForSpeech() {
        #expect(Voice.list(["Studio"]) == "Studio")
        #expect(Voice.list(["Studio", "T-Book"]) == "Studio or T-Book")
        #expect(Voice.list(["A", "B", "C"]) == "A, B or C")
        #expect(Voice.clip(String(repeating: "word ", count: 20)).hasSuffix("…"))
    }
}

/// A machine that never connects, however often it's woken.
private final class NeverConnects: Backend {
    var onMessage: ((ServerMessage) -> Void)?
    var onState: ((ConnectionState) -> Void)?
    func start() {}
    func wake() {}
    func stop() {}
    @discardableResult func send(_ message: ClientMessage, id: String?) -> Bool { false }
}
