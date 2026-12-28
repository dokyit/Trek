import Foundation
import Testing
@testable import Trek

/// The voice commands that read a thread (Intents/VoiceThreads.swift): answer the agent, what did
/// my agent do, read me the plan, stop a thread, what's running, and starting a thread with a
/// named agent and model. What each says, what it sends, and that it lets go of what it read.
@MainActor
struct VoiceThreadsTests {
    private static let claude = AgentRef(key: "claude-code", name: "Claude Code")
    private static let trek = ProjectRef(id: "studio:p1", name: "trek", hue: 24, monogram: "TR")
    private static let now = Date(timeIntervalSince1970: 1_800_000_600)
    private static let tenMinutesAgo: Int64 = 1_800_000_000_000

    private func thread(_ id: String, _ title: String, state: RunState = .idle, needs: Needs? = nil,
                        updated: Int64 = tenMinutesAgo, project: ProjectRef? = trek) -> ThreadSummary {
        ThreadSummary(id: id, title: title, project: project, agent: Self.claude, model: nil, modelLabel: nil,
                      runState: state, needs: needs, section: .inbox, unseen: false, pinned: false, branch: nil,
                      worktree: false, activity: nil, workingSince: nil, updatedAt: updated, additions: 0, deletions: 0)
    }

    private func machine(_ id: String, _ name: String, _ backend: Backend = RecordingBackend()) -> HostLink {
        var paired = PairedMac.demo
        paired.hostId = id
        paired.hostName = name
        let link = HostLink(paired: paired, backend: backend)
        link.connection = .connected
        link.listed = true
        return link
    }

    private func item(_ id: String, _ body: ItemBody) -> TItem { TItem(id: id, seq: 1, body: body) }

    private static let counters = Question(header: "Counters", question: "Where should the counters live?",
                                           options: [QuestionOption(label: "In the store", description: ""),
                                                     QuestionOption(label: "In the view", description: ""),
                                                     QuestionOption(label: "Both", description: "")],
                                           multi: false, secret: false)

    /// Waits for the backend to send a message of `type`, and gives it with its id.
    private func sent(_ backend: RecordingBackend, _ type: String) async throws -> (message: ClientMessage, id: String?) {
        let end = Date().addingTimeInterval(10)
        while !backend.kinds.contains(type), Date() < end { await Task.yield() }
        return try #require(backend.sent.last { $0.message.json(id: nil)["type"] as? String == type }, "nothing of type \(type) was sent")
    }

    // MARK: Reading a thread

    @Test func aThreadReadForVoiceIsLetGoOfAfterwards() async throws {
        let backend = RecordingBackend()
        let link = machine("studio", "Studio", backend)
        let model = AppModel()
        model.links = [link]
        model.threads = [thread("studio:a", "Fix login")]
        let voice = Voice(model: model)
        let reading = Task { try await voice.transcript(of: "studio:a") }
        let ask = try await sent(backend, "subscribe")
        guard case .subscribe("a", nil, let limit) = ask.message, limit == Voice.recapItems else {
            Issue.record("sent \(ask.message)")
            return
        }
        model.handle(.transcript(re: ask.id, threadId: "a", reset: true, seq: 4,
                                 items: [item("u1", .user(text: "Fix it", images: 0))], more: false), from: link)
        #expect(try await reading.value.count == 1)
        #expect(backend.kinds.last == "unsubscribe", "the Mac stops sending it events")
    }

    @Test func aThreadOpenInTheAppStaysSubscribed() async throws {
        let backend = RecordingBackend()
        let link = machine("studio", "Studio", backend)
        let model = AppModel()
        model.links = [link]
        model.threads = [thread("studio:a", "Fix login")]
        model.subscribe("studio:a")
        let voice = Voice(model: model)
        let reading = Task { try await voice.transcript(of: "studio:a") }
        while backend.kinds.filter({ $0 == "subscribe" }).count < 2 { await Task.yield() }
        let ask = backend.sent.last!
        model.handle(.transcript(re: ask.id, threadId: "a", reset: true, seq: 4, items: [], more: false), from: link)
        _ = try await reading.value
        #expect(!backend.kinds.contains("unsubscribe"), "its screen still reads it")
    }

    // MARK: Answer the agent

    @Test func theQuestionIsReadWithItsOptions() {
        let t = thread("s:a", "Counters", needs: Needs(kind: .question, text: "Where should the counters live?"))
        let one = QuestionRequest(requestId: "q1", questions: [Self.counters], state: .pending, answers: nil)
        #expect(Voice.questionWords(t, one, index: 0)
                == "Claude Code in “Counters” asks: Where should the counters live? Options: In the store, In the view or Both.")
        let free = Question(header: "", question: "What should the button say", options: [], multi: false, secret: false)
        let two = QuestionRequest(requestId: "q2", questions: [Self.counters, free], state: .pending, answers: nil)
        #expect(Voice.questionWords(t, two, index: 0).hasPrefix("Claude Code in “Counters” has 2 questions. First: "))
        #expect(Voice.questionWords(t, two, index: 1) == "Last: What should the button say.")
    }

    @Test func aSpokenAnswerPicksTheOptionItNames() {
        let q = Self.counters
        #expect(Voice.choose("in the store", for: q) == "In the store")
        #expect(Voice.choose("the second one", for: q) == "In the view")
        #expect(Voice.choose("option 3", for: q) == "Both")
        #expect(Voice.choose("3", for: q) == "Both")
        #expect(Voice.choose("put them in the store please", for: q) == "In the store")
        // Words of its own go as they were said, as the card's answer field takes them.
        #expect(Voice.choose("Keep them in a separate counters module", for: q) == "Keep them in a separate counters module")
        var multi = q
        multi.multi = true
        #expect(Voice.choose("in the store and in the view", for: multi) == "In the store, In the view")
    }

    @Test func onlyTheNewestPendingRequestIsAnswered() {
        let items = [
            item("1", .question(QuestionRequest(requestId: "old", questions: [Self.counters], state: .answered, answers: nil))),
            item("2", .question(QuestionRequest(requestId: "new", questions: [Self.counters], state: .pending, answers: nil))),
            item("3", .plan(PlanRequest(requestId: "p-old", markdown: "x", state: .rejected))),
        ]
        #expect(Voice.pendingQuestion(items)?.requestId == "new")
        #expect(Voice.pendingPlan(items) == nil)
    }

    @Test func aSecretQuestionIsNeverAskedAloud() async throws {
        let backend = RecordingBackend()
        let link = machine("studio", "Studio", backend)
        let model = AppModel()
        model.links = [link]
        let t = thread("studio:a", "Deploy", state: .needsYou, needs: Needs(kind: .question, text: "The token?"))
        model.threads = [t]
        let voice = Voice(model: model)
        let asking = Task { try await voice.question(in: t) }
        let ask = try await sent(backend, "subscribe")
        let secret = Question(header: "", question: "The token?", options: [], multi: false, secret: true)
        model.handle(.transcript(re: ask.id, threadId: "a", reset: true, seq: 1,
                                 items: [item("q", .question(QuestionRequest(requestId: "q1", questions: [secret], state: .pending, answers: nil)))],
                                 more: false), from: link)
        do {
            _ = try await asking.value
            Issue.record("a secret was read out")
        } catch let e as VoiceError {
            #expect(e.text.contains("asks for something secret"))
        } catch { Issue.record("\(error)") }
    }

    @Test func answersGoToTheQuestionReadOut() async throws {
        let backend = RecordingBackend()
        let link = machine("studio", "Studio", backend)
        let model = AppModel()
        model.allowSharing()
        model.links = [link]
        let t = thread("studio:a", "Counters", state: .needsYou, needs: Needs(kind: .question, text: "Where?"))
        model.threads = [t]
        let voice = Voice(model: model)
        let q = QuestionRequest(requestId: "q7", questions: [Self.counters], state: .pending, answers: nil)
        let answering = Task {
            try await voice.answer(t, question: q, with: [QuestionAnswer(question: Self.counters.question, answer: "In the store")])
        }
        let answer = try await sent(backend, "answer")
        guard case .answer("a", "q7", .questions(let given)) = answer.message else {
            Issue.record("sent \(answer.message)")
            return
        }
        #expect(given.map(\.answer) == ["In the store"])
        model.handle(.ack(re: answer.id, threadId: nil), from: link)
        #expect(try await answering.value == "Sent. Claude Code carries on.")
    }

    @Test func aSubAgentsQuestionIsAnsweredInItsOwnThread() {
        var t = thread("studio:a", "Profile", needs: Needs(kind: .question, text: "Which?"))
        t.needsThread = "studio:kid"
        #expect(Voice.asker(t) == "studio:kid")
        #expect(Voice.questions([t]).map(\.id) == ["studio:a"])
    }

    @Test func nothingAskingSaysWhatElseWaits() {
        let approval = thread("s:b", "Migrate", state: .needsYou, needs: Needs(kind: .approval, text: "Run ./migrate"))
        #expect(Voice.nothingOf("No agent is asking you anything.", [approval], excuse: nil)
                == "No agent is asking you anything. “Migrate” wants your OK: Run ./migrate.")
    }

    // MARK: Read me the plan

    @Test func aShortPlanIsReadWhole() {
        let t = thread("s:a", "Docs", needs: Needs(kind: .plan, text: "Plan ready: 3 steps"))
        let plan = PlanRequest(requestId: "p1", markdown: """
        ## Plan

        1. Move the **counters** into `Store`
        2. Read them in [the view](https://example.com)
        3. Add a test

        ```swift
        let x = 1
        ```
        """, state: .pending)
        #expect(Voice.planWords(t, plan)
                == "Claude Code's plan for “Docs”: Plan. Move the counters into Store. Read them in the view. Add a test.")
    }

    @Test func aLongPlanIsReadByItsSteps() {
        let t = thread("s:a", "Docs")
        let filler = String(repeating: "This paragraph explains the reasoning in more detail than anyone wants to hear. ", count: 12)
        let plan = PlanRequest(requestId: "p1", markdown: "Context\n\n\(filler)\n\n1. First step\n   - a detail\n2. Second step\n", state: .pending)
        #expect(Voice.planWords(t, plan) == "Claude Code's plan for “Docs” is long. Its steps: First step. Second step.")
        let endless = PlanRequest(requestId: "p2", markdown: filler, state: .pending)
        #expect(Voice.planWords(t, endless).hasSuffix("That's the start of it: the rest is in Trek."))
        #expect(Voice.planWords(t, endless).count < Voice.longestPlan + 120)
    }

    @Test func aRejectedPlanCarriesWhatShouldChange() async throws {
        let backend = RecordingBackend()
        let link = machine("studio", "Studio", backend)
        let model = AppModel()
        model.allowSharing()
        model.links = [link]
        let t = thread("studio:a", "Docs", state: .needsYou, needs: Needs(kind: .plan, text: "Plan ready"))
        model.threads = [t]
        let voice = Voice(model: model)
        let plan = PlanRequest(requestId: "p9", markdown: "1. Go", state: .pending)
        let deciding = Task { try await voice.decide(t, plan: plan, approve: false, feedback: "  Use the store  ") }
        let answer = try await sent(backend, "answer")
        guard case .answer("a", "p9", .plan(false, "Use the store")) = answer.message else {
            Issue.record("sent \(answer.message)")
            return
        }
        model.handle(.ack(re: answer.id, threadId: nil), from: link)
        #expect(try await deciding.value == "Sent back. Claude Code keeps planning.")
    }

    // MARK: What did my agent do

    @Test func theLastTurnIsSummedUp() {
        var t = thread("s:a", "Fix login", updated: Self.tenMinutesAgo)
        t.additions = 0
        let items = [
            item("u0", .user(text: "Earlier", images: 0)),
            item("t0", .tool(ToolCall(callId: "c0", tool: .command, title: "ls", detail: "", status: .done, output: "", added: nil, removed: nil))),
            item("u1", .user(text: "Fix the login", images: 0)),
            item("t1", .tool(ToolCall(callId: "c1", tool: .read, title: "Read", detail: "", status: .done, output: "", added: nil, removed: nil))),
            item("t2", .tool(ToolCall(callId: "c2", tool: .command, title: "cargo test", detail: "", status: .done, output: "", added: nil, removed: nil))),
            item("t3", .tool(ToolCall(callId: "c3", tool: .command, title: "cargo test", detail: "", status: .done, output: "", added: nil, removed: nil))),
            item("a1", .assistant(text: "Fixed the **session** check in `auth.rs`. All tests pass now.\n\n- One more thing", streaming: false)),
            item("e1", .turnEnd(tookSecs: 40)),
            item("c1", .changes(TurnChanges(files: [ChangedFile(path: "auth.rs", status: .modified, added: 12, removed: 3)], added: 12, removed: 3))),
        ]
        #expect(Voice.recapWords(t, items: items, now: Self.now)
                == "In its last turn, “Fix login” ran 2 commands, read 1 file and changed 1 file (12 lines added, 3 removed). That was 10 minutes ago. It said: Fixed the session check in auth.rs. All tests pass now. One more thing.")
    }

    @Test func aWorkingThreadSaysWhatItsDoneSoFar() {
        var t = thread("s:a", "Fix login", state: .working)
        t.workingSince = Self.tenMinutesAgo
        let items = [
            item("u1", .user(text: "Go", images: 0)),
            item("t1", .tool(ToolCall(callId: "c1", tool: .edit, title: "Edit", detail: "", status: .done, output: "", added: 1, removed: 0))),
        ]
        #expect(Voice.recapWords(t, items: items, now: Self.now) == "“Fix login” is still on it, for 10 minutes. So far it made 1 edit.")
        #expect(Voice.recapWords(t, items: [item("u", .user(text: "Go", images: 0))], now: Self.now) == "“Fix login” has only just started.")
    }

    @Test func aTurnThatFailedSaysWhy() {
        var t = thread("s:a", "Build", state: .failed)
        t.needs = Needs(kind: .failed, text: "Build failed")
        let items = [item("u1", .user(text: "Build it", images: 0)), item("x", .error("Exit code 101"))]
        let words = Voice.recapWords(t, items: items, now: Self.now)
        #expect(words.hasPrefix("In its last turn, “Build” stopped with an error: Exit code 101."))
        #expect(words.hasSuffix("Now it's waiting on you. “Build” stopped: Build failed."))
    }

    // MARK: Stop a thread

    @Test func onlyThreadsInATurnCanBeStopped() {
        var background = thread("s:b", "Server")
        background.busyInBackground = true
        var kid = thread("s:k", "Kid", state: .working)
        kid.parentId = "s:a"
        let threads = [thread("s:a", "Working", state: .working), background, kid, thread("s:d", "Done")]
        #expect(Voice.running(threads).map(\.title) == ["Working"])
    }

    @Test func stoppingSaysWhatItInterruptsThenSendsIt() async throws {
        var t = thread("studio:a", "Fix login", state: .working)
        t.workingSince = Self.tenMinutesAgo
        t.step = "Running the tests"
        #expect(Voice.stopWords(t, place: " in trek", now: Self.now)
                == "Stop “Fix login” in trek? It's been working for 10 minutes: Running the tests.")
        let backend = RecordingBackend()
        let link = machine("studio", "Studio", backend)
        let model = AppModel()
        model.links = [link]
        model.threads = [t]
        let voice = Voice(model: model)
        let stopping = Task { try await voice.stop(t) }
        let stop = try await sent(backend, "interrupt")
        guard case .interrupt("a") = stop.message else {
            Issue.record("sent \(stop.message)")
            return
        }
        model.handle(.ack(re: stop.id, threadId: nil), from: link)
        #expect(try await stopping.value == "Stopped “Fix login”.")
    }

    @Test func aThreadThatFinishedMeanwhileIsntStopped() async {
        let backend = RecordingBackend()
        let model = AppModel()
        model.links = [machine("studio", "Studio", backend)]
        let was = thread("studio:a", "Fix login", state: .working)
        model.threads = [thread("studio:a", "Fix login", state: .idle)]
        await #expect(throws: VoiceError.self) { try await Voice(model: model).stop(was) }
        #expect(backend.sent.isEmpty)
    }

    // MARK: What's running

    @Test func runningThreadsAreToldMachineByMachine() {
        var a = thread("studio:a", "Fix login", state: .working)
        a.workingSince = Self.tenMinutesAgo
        a.step = "Running the tests"
        var b = thread("pc:b", "Docs")
        b.busyInBackground = true
        let one = Voice.runningWords([("Studio", [a])], now: Self.now)
        #expect(one == "One thread is running: “Fix login”, for 10 minutes: Running the tests.")
        let two = Voice.runningWords([("Studio", [a]), ("T-Book", [b])], now: Self.now)
        #expect(two == "2 threads are running. On Studio: “Fix login”, for 10 minutes: Running the tests. On T-Book: “Docs”, waiting on work it started.")
        #expect(Voice.runningWords([], now: Self.now) == "Nothing is running.")
        let many = (1...7).map { thread("studio:\($0)", "T\($0)", state: .working) }
        #expect(Voice.runningWords([("Studio", many)], now: Self.now).hasSuffix("And 2 more."))
    }

    @Test func whatsRunningAsksEveryMachine() async throws {
        let studio = machine("studio", "Studio")
        let pc = machine("pc", "T-Book")
        let model = AppModel()
        model.links = [studio, pc]
        model.threads = [thread("studio:a", "Fix login", state: .working), thread("pc:b", "Docs", state: .working),
                         thread("pc:c", "Idle")]
        var voice = Voice(model: model)
        voice.patience = .milliseconds(100)
        let found = try await voice.whatsRunning()
        #expect(found.threads.map(\.title) == ["Fix login", "Docs"])
        #expect(found.words.contains("On Studio: “Fix login” in trek.") && found.words.contains("On T-Book: “Docs” in trek."))
    }

    // MARK: Start a thread with an agent and a model

    private func studioWithAgents(_ backend: RecordingBackend) -> HostLink {
        let link = machine("studio", "Studio", backend)
        link.agents = [AgentOption(key: "claude-code", name: "Claude Code", defaultModel: "opus",
                                   models: [ModelOption(id: "opus", label: "Opus", efforts: ["low", "high"])]),
                       AgentOption(key: "codex", name: "Codex", defaultModel: "gpt-5.5",
                                   models: [ModelOption(id: "gpt-5.5", label: "GPT-5.5", efforts: ["medium", "high"]),
                                            ModelOption(id: "gpt-5.5-mini", label: "GPT-5.5 mini")])]
        link.macSettings = DemoMac.settings()
        link.macSettings?.defaultAgent = "claude-code"
        link.macSettings?.defaultModel = "opus"
        link.macSettings?.defaultEffort = "high"
        return link
    }

    @Test func aNamedAgentAndModelAreWhatStarts() async throws {
        let backend = RecordingBackend()
        let link = studioWithAgents(backend)
        let model = AppModel()
        model.allowSharing()
        model.links = [link]
        model.projects = [ProjectSummary(id: "studio:p1", name: "trek", hue: 24, monogram: "TR", branch: nil, isRepo: true)]
        let voice = Voice(model: model)
        let starting = Task { try await voice.startThread(project: "studio:p1", task: "Add dark mode", agent: "codex", model: "gpt-5.5") }
        let start = try await sent(backend, "new_thread")
        guard case .newThread("p1", "codex", "gpt-5.5", "Add dark mode", true, "high", _, _, _, _, _, _) = start.message else {
            Issue.record("sent \(start.message)")
            return
        }
        model.handle(.ack(re: start.id, threadId: "t1"), from: link)
        #expect(try await starting.value == "Started “Add dark mode” in trek with Codex, GPT-5.5.")
    }

    @Test func aModelAloneNamesItsAgent() throws {
        let link = studioWithAgents(RecordingBackend())
        let pick = try Voice.startChoice(on: link, agent: nil, model: "gpt-5.5-mini")
        #expect(pick.agent.key == "codex" && pick.start.model == "gpt-5.5-mini" && pick.start.effort == nil)
        #expect(pick.named == "GPT-5.5 mini")
        // The machine's own agent, named, starts with its own defaults.
        let same = try Voice.startChoice(on: link, agent: "claude-code", model: nil)
        #expect(same.start == NewThreadStart.Choice(agent: "claude-code", model: "opus", effort: "high") && same.named == nil)
        // Another agent, named without a model: its own default model, the machine's effort not forced on it.
        let other = try Voice.startChoice(on: link, agent: "codex", model: nil)
        #expect(other.start == NewThreadStart.Choice(agent: "codex"))
    }

    @Test func anAgentOrModelTheMachineLacksStartsNothing() {
        let link = studioWithAgents(RecordingBackend())
        #expect(throws: VoiceError.self) { try Voice.startChoice(on: link, agent: "gemini", model: nil) }
        #expect(throws: VoiceError.self) { try Voice.startChoice(on: link, agent: "codex", model: "opus") }
        #expect(throws: VoiceError.self) { try Voice.startChoice(on: link, agent: nil, model: "nobody-has-this") }
        do {
            _ = try Voice.startChoice(on: link, agent: "gemini", model: nil)
        } catch let e as VoiceError {
            #expect(e.text.hasSuffix("isn't set up on Studio. It has Claude Code and Codex."))
        } catch { Issue.record("\(error)") }
    }

    @Test func agentsAndModelsAreRememberedPerMachine() throws {
        let defaults = UserDefaults(suiteName: "trek-tests-\(UUID().uuidString)")!
        let before = VoiceCatalog.defaults
        VoiceCatalog.defaults = defaults
        let app = Voice.app
        Voice.app = nil
        defer { VoiceCatalog.defaults = before; Voice.app = app }
        let studio = studioWithAgents(RecordingBackend())
        #expect(VoiceCatalog.remember(studio.agents, on: studio))
        #expect(!VoiceCatalog.remember(studio.agents, on: studio), "the same list again changes nothing")
        let pc = machine("pc", "T-Book")
        VoiceCatalog.remember([AgentOption(key: "codex", name: "Codex", defaultModel: nil,
                                           models: [ModelOption(id: "gpt-5.5", label: "GPT-5.5")])], on: pc)
        let agents = VoiceCatalog.agents()
        #expect(agents.map(\.id) == ["claude-code", "codex"])
        #expect(agents.last?.machines == "Studio and T-Book", "one agent, on both machines")
        #expect(VoiceCatalog.models().map(\.id) == ["claude-code|opus", "codex|gpt-5.5", "codex|gpt-5.5-mini"])
        let mini = try #require(VoiceCatalog.models().last)
        #expect(mini.agent == "codex" && mini.model == "gpt-5.5-mini" && mini.agentName == "Codex")
        #expect(VoiceCatalog.matching("codex", in: agents, name: \.name).map(\.id) == ["codex"])
        VoiceCatalog.forget(host: "studio")
        #expect(VoiceCatalog.agents().map(\.id) == ["codex"])
    }

    // MARK: Words

    @Test func markdownIsReadWithoutItsMarks() {
        #expect(Voice.spoken("# Title\nSome *soft* text\nthat wraps.\n\n| a | b |\n|---|---|\n- [x] done item") == "Title. Some soft text that wraps. done item.")
        #expect(Voice.start(of: "One. Two is longer. Three goes past the end of it.", limit: 25) == "One. Two is longer.")
    }
}
