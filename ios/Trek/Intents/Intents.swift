import AppIntents
import Foundation

// Trek by voice, in Shortcuts, Spotlight and on the Action button: what needs me, what's running,
// is my agent done, what did it do; allow, deny, answer it, read me the plan, stop a thread, and
// start one with the agent and model named. Each intent runs in the app, which iOS starts in the
// background if it has to; `Voice` (and VoiceThreads.swift) reaches the machines, with a deadline,
// and words the answer. All of them ask a locked phone to unlock first: threads are private work,
// and an Allow runs a command on a computer.
//
// Titles, descriptions, prompts and phrases here are App Intent metadata: App Store processing
// refuses any that names a product of the phone's maker (ITMS-90626), and scripts/testflight.sh
// checks before an upload. Phrases say the app's name, as voice requires.

struct WhatNeedsMeIntent: AppIntent {
    nonisolated static let title: LocalizedStringResource = "What Needs Me"
    nonisolated static let description = IntentDescription("Hear which threads are waiting on you: approvals, questions, plans and failures.")
    nonisolated static var authenticationPolicy: IntentAuthenticationPolicy { .requiresAuthentication }

    init() {}

    @MainActor
    func perform() async throws -> some IntentResult & ReturnsValue<[ThreadEntity]> & ProvidesDialog {
        let found = try await Voice.plus().whatNeedsMe()
        return .result(value: found.threads.map(ThreadEntity.init), dialog: "\(found.words)")
    }
}

struct AgentDoneIntent: AppIntent {
    nonisolated static let title: LocalizedStringResource = "Is My Agent Done"
    nonisolated static let description = IntentDescription("Hear how your latest thread stands: still working, waiting on you, or done.")
    nonisolated static var authenticationPolicy: IntentAuthenticationPolicy { .requiresAuthentication }

    @Parameter(title: "Thread", description: "Leave empty for the latest thread.")
    var thread: ThreadEntity?

    nonisolated static var parameterSummary: some ParameterSummary {
        Summary("Is \(\.$thread) done")
    }

    init() {}

    @MainActor
    func perform() async throws -> some IntentResult & ReturnsValue<ThreadEntity> & ProvidesDialog {
        let found = try await Voice.plus().status(of: thread?.id)
        return .result(value: ThreadEntity(found.thread), dialog: "\(found.words)")
    }
}

struct AllowRequestIntent: AppIntent {
    nonisolated static let title: LocalizedStringResource = "Allow Waiting Request"
    nonisolated static let description = IntentDescription("Allow what an agent is waiting to do, after hearing what it is.")
    nonisolated static var authenticationPolicy: IntentAuthenticationPolicy { .requiresAuthentication }

    @Parameter(title: "Thread", description: "Leave empty for the one waiting.")
    var thread: ThreadEntity?

    nonisolated static var parameterSummary: some ParameterSummary {
        Summary("Allow the request in \(\.$thread)")
    }

    init() {}

    @MainActor
    func perform() async throws -> some IntentResult & ProvidesDialog {
        let voice = try await Voice.plus()
        let t = try await RequestPick.pick(thread, voice: voice, verb: "allow") { options in
            try await $thread.requestDisambiguation(among: options, dialog: "Which one should be allowed?")
        }
        // Said back in full before it goes: a spoken yes shouldn't run a command nobody heard.
        guard let ask = t.ask, let asking = Voice.askWords(t) else {
            throw VoiceError("“\(t.title)” asks for something too long to read out. Open Trek to read it before allowing it.")
        }
        try await requestConfirmation(actionName: .custom(acceptLabel: "Allow", acceptAlternatives: ["Yes", "Approve"],
                                                          denyLabel: "Cancel", denyAlternatives: ["No"], destructive: false),
                                      dialog: "\(asking)")
        // The request that was read out, even if the thread has moved on since.
        let words = try await voice.answer(t.id, requestId: ask.requestId, allow: true)
        return .result(dialog: "\(words)")
    }
}

struct DenyRequestIntent: AppIntent {
    nonisolated static let title: LocalizedStringResource = "Deny Waiting Request"
    nonisolated static let description = IntentDescription("Deny what an agent is waiting to do.")
    nonisolated static var authenticationPolicy: IntentAuthenticationPolicy { .requiresAuthentication }

    @Parameter(title: "Thread", description: "Leave empty for the one waiting.")
    var thread: ThreadEntity?

    nonisolated static var parameterSummary: some ParameterSummary {
        Summary("Deny the request in \(\.$thread)")
    }

    init() {}

    @MainActor
    func perform() async throws -> some IntentResult & ProvidesDialog {
        let voice = try await Voice.plus()
        let t = try await RequestPick.pick(thread, voice: voice, verb: "deny") { options in
            try await $thread.requestDisambiguation(among: options, dialog: "Which one should be denied?")
        }
        guard let ask = t.ask else { throw VoiceError("That request was already answered.") }
        let words = try await voice.answer(t.id, requestId: ask.requestId, allow: false)
        return .result(dialog: "\(words)")
    }
}

/// The approval an Allow or Deny means: the thread named, else the only one waiting, else the
/// one picked from those waiting.
@MainActor
enum RequestPick {
    static func pick(_ named: ThreadEntity?, voice: Voice, verb: String,
                     choose: ([ThreadEntity]) async throws -> ThreadEntity) async throws -> ThreadSummary {
        try await ThreadPick.pick(named, among: voice.approvals(), choose: choose,
                                  notThere: { "“\($0.title)” isn't waiting for your OK now." },
                                  gone: "That request was already answered.")
    }
}

/// The thread a command means, among those it can act on: the one named, else the only one,
/// else the one picked when asked.
@MainActor
enum ThreadPick {
    static func pick(_ named: ThreadEntity?, among candidates: [ThreadSummary],
                     choose: ([ThreadEntity]) async throws -> ThreadEntity,
                     notThere: (ThreadEntity) -> String, gone: String) async throws -> ThreadSummary {
        if let named {
            guard let t = candidates.first(where: { $0.id == named.id }) else { throw VoiceError(notThere(named)) }
            return t
        }
        if candidates.count == 1 { return candidates[0] }
        let picked = try await choose(candidates.map(ThreadEntity.init))
        guard let t = candidates.first(where: { $0.id == picked.id }) else { throw VoiceError(gone) }
        return t
    }
}

struct AnswerAgentIntent: AppIntent {
    nonisolated static let title: LocalizedStringResource = "Answer the Agent"
    nonisolated static let description = IntentDescription("Hear the question an agent is waiting on, then answer it by voice.")
    nonisolated static var authenticationPolicy: IntentAuthenticationPolicy { .requiresAuthentication }

    @Parameter(title: "Thread", description: "Leave empty for the one asking.")
    var thread: ThreadEntity?

    @Parameter(title: "Answer", description: "Leave empty to hear the question first.",
               inputOptions: String.IntentInputOptions(multiline: true))
    var reply: String?

    nonisolated static var parameterSummary: some ParameterSummary {
        Summary("Answer the agent in \(\.$thread)") {
            \.$reply
        }
    }

    init() {}

    @MainActor
    func perform() async throws -> some IntentResult & ProvidesDialog {
        let voice = try await Voice.plus()
        let t = try await ThreadPick.pick(thread, among: voice.questions(), choose: { options in
            try await $thread.requestDisambiguation(among: options, dialog: "Which one should be answered?")
        }, notThere: { "“\($0.title)” isn't asking anything now." }, gone: "That question was already answered.")
        let q = try await voice.question(in: t)
        var answers: [QuestionAnswer] = []
        for (i, question) in q.questions.enumerated() {
            let asked = Voice.questionWords(t, q, index: i)
            // An answer given ahead (a shortcut's) is for a lone question; it's still read out
            // with the question before it goes.
            let said: String
            if q.questions.count == 1, let given = reply?.trimmingCharacters(in: .whitespacesAndNewlines), !given.isEmpty {
                said = given
            } else {
                said = try await $reply.requestValue("\(asked)")
            }
            let answer = Voice.choose(said, for: question)
            guard !answer.isEmpty else { throw VoiceError("Nothing was said, so nothing was sent.") }
            answers.append(QuestionAnswer(question: question.question, answer: answer))
        }
        // Heard back before it goes: dictation mishears.
        let check = q.questions.count == 1 && reply?.isEmpty == false
            ? Voice.questionWords(t, q, index: 0) + " " + Voice.answersWords(q, answers)
            : Voice.answersWords(q, answers)
        try await requestConfirmation(actionName: .send, dialog: "\(check)")
        let words = try await voice.answer(t, question: q, with: answers)
        return .result(dialog: "\(words)")
    }
}

struct WhatDidMyAgentDoIntent: AppIntent {
    nonisolated static let title: LocalizedStringResource = "What Did My Agent Do"
    nonisolated static let description = IntentDescription("Hear a short summary of a thread's last turn: what it ran and changed, and what it said.")
    nonisolated static var authenticationPolicy: IntentAuthenticationPolicy { .requiresAuthentication }

    @Parameter(title: "Thread", description: "Leave empty for the latest thread.")
    var thread: ThreadEntity?

    nonisolated static var parameterSummary: some ParameterSummary {
        Summary("What did \(\.$thread) do")
    }

    init() {}

    @MainActor
    func perform() async throws -> some IntentResult & ReturnsValue<ThreadEntity> & ProvidesDialog {
        let found = try await Voice.plus().recap(of: thread?.id)
        return .result(value: ThreadEntity(found.thread), dialog: "\(found.words)")
    }
}

struct StopThreadIntent: AppIntent {
    nonisolated static let title: LocalizedStringResource = "Stop a Thread"
    nonisolated static let description = IntentDescription("Stop a thread that's working, after hearing what it's doing.")
    nonisolated static var authenticationPolicy: IntentAuthenticationPolicy { .requiresAuthentication }

    @Parameter(title: "Thread", description: "Leave empty for the one working.")
    var thread: ThreadEntity?

    nonisolated static var parameterSummary: some ParameterSummary {
        Summary("Stop \(\.$thread)")
    }

    init() {}

    @MainActor
    func perform() async throws -> some IntentResult & ProvidesDialog {
        let voice = try await Voice.plus()
        let t = try await ThreadPick.pick(thread, among: voice.running(), choose: { options in
            try await $thread.requestDisambiguation(among: options, dialog: "Which one should stop?")
        }, notThere: { "“\($0.title)” isn't running." }, gone: "That thread isn't running any more.")
        try await requestConfirmation(actionName: .custom(acceptLabel: "Stop", acceptAlternatives: ["Yes", "Stop it"],
                                                          denyLabel: "Cancel", denyAlternatives: ["No", "Keep going"], destructive: true),
                                      dialog: "\(Voice.stopWords(t, place: voice.place(t), now: Date()))")
        let words = try await voice.stop(t)
        return .result(dialog: "\(words)")
    }
}

/// Approve, or reject and send back to keep planning: decided ahead in a shortcut.
enum PlanDecision: String, AppEnum {
    case approve, reject

    nonisolated static let typeDisplayRepresentation: TypeDisplayRepresentation = "Decision"
    nonisolated static let caseDisplayRepresentations: [PlanDecision: DisplayRepresentation] = [
        .approve: "Approve",
        .reject: "Reject",
    ]
}

struct ReadPlanIntent: AppIntent {
    nonisolated static let title: LocalizedStringResource = "Read Me the Plan"
    nonisolated static let description = IntentDescription("Hear the plan an agent is waiting on, then approve it, or reject it with what should change.")
    nonisolated static var authenticationPolicy: IntentAuthenticationPolicy { .requiresAuthentication }

    @Parameter(title: "Thread", description: "Leave empty for the one waiting.")
    var thread: ThreadEntity?

    @Parameter(title: "Decision", description: "Leave empty to choose after hearing it.")
    var decision: PlanDecision?

    @Parameter(title: "What Should Change", description: "Told to the agent when the plan is rejected.",
               requestValueDialog: "What should change?")
    var feedback: String?

    nonisolated static var parameterSummary: some ParameterSummary {
        Summary("Read me the plan in \(\.$thread)") {
            \.$decision
            \.$feedback
        }
    }

    init() {}

    @MainActor
    func perform() async throws -> some IntentResult & ProvidesDialog {
        let voice = try await Voice.plus()
        let t = try await ThreadPick.pick(thread, among: voice.plans(), choose: { options in
            try await $thread.requestDisambiguation(among: options, dialog: "Which plan should be read?")
        }, notThere: { "“\($0.title)” isn't waiting on a plan now." }, gone: "That plan was already answered.")
        let plan = try await voice.plan(in: t)
        let heard = Voice.planWords(t, plan)
        let approve: Bool
        if let decision {
            // Decided ahead: the plan is still read out, and the decision confirmed.
            approve = decision == .approve
            try await requestConfirmation(actionName: .custom(acceptLabel: approve ? "Approve" : "Reject",
                                                              acceptAlternatives: ["Yes"], denyLabel: "Cancel",
                                                              denyAlternatives: ["No"], destructive: false),
                                          dialog: "\(heard) \(approve ? "Approve it?" : "Reject it?")")
        } else {
            let yes = IntentChoiceOption(title: "Approve")
            let back = IntentChoiceOption(title: "Reject", style: .destructive)
            let picked = try await requestChoice(between: [yes, back, .cancel], dialog: "\(heard) Approve it, or reject it?")
            guard picked == yes || picked == back else { throw VoiceError("Left as it is. It's still waiting on you.") }
            approve = picked == yes
        }
        var note = feedback
        if !approve, note?.isEmpty != false { note = try await $feedback.requestValue("What should change?") }
        let words = try await voice.decide(t, plan: plan, approve: approve, feedback: note)
        return .result(dialog: "\(words)")
    }
}

struct WhatsRunningIntent: AppIntent {
    nonisolated static let title: LocalizedStringResource = "What's Running"
    nonisolated static let description = IntentDescription("Hear which threads are working, on every computer Trek is paired with.")
    nonisolated static var authenticationPolicy: IntentAuthenticationPolicy { .requiresAuthentication }

    init() {}

    @MainActor
    func perform() async throws -> some IntentResult & ReturnsValue<[ThreadEntity]> & ProvidesDialog {
        let found = try await Voice.plus().whatsRunning()
        return .result(value: found.threads.map(ThreadEntity.init), dialog: "\(found.words)")
    }
}

struct StartThreadIntent: AppIntent {
    nonisolated static let title: LocalizedStringResource = "Start a Thread"
    nonisolated static let description = IntentDescription("Start a thread in a project, with the agent and model you name, or the ones its computer starts new threads with.")
    nonisolated static var authenticationPolicy: IntentAuthenticationPolicy { .requiresAuthentication }

    @Parameter(title: "Project", description: "Leave empty to be asked, or for the only place there is.",
               requestValueDialog: "Which project?")
    var project: ProjectEntity?

    @Parameter(title: "Task", inputOptions: String.IntentInputOptions(multiline: true), requestValueDialog: "What should the agent do?")
    var task: String

    @Parameter(title: "Agent", description: "Leave empty for the one its computer starts new threads with.")
    var agent: AgentEntity?

    @Parameter(title: "Model", description: "Leave empty for the agent's own default.")
    var model: ModelEntity?

    nonisolated static var parameterSummary: some ParameterSummary {
        Summary("Start a thread in \(\.$project): \(\.$task)") {
            \.$agent
            \.$model
        }
    }

    init() {}

    @MainActor
    func perform() async throws -> some IntentResult & ProvidesDialog {
        let voice = try await Voice.plus()
        var place = project
        // Picked here rather than by the system, so "nowhere yet" is said, not a silent stop.
        if place == nil {
            _ = await voice.reach(patience: .seconds(5))
            let places = VoiceCatalog.projects()
            switch places.count {
            case 0: throw VoiceError(Voice.nowhereToStart)
            case 1: place = places[0]
            default: place = try await $project.requestDisambiguation(among: places, dialog: "Which project?")
            }
        }
        guard let place else { throw VoiceError(Voice.nowhereToStart) }
        // A model of another agent than the one named can't be both.
        if let agent, let model, model.agent != agent.id {
            throw VoiceError("\(model.name) is \(model.agentName)'s, not \(agent.name)'s. Name one of \(agent.name)'s models, or leave the model out.")
        }
        let words = try await voice.startThread(project: place.id, task: task, agent: agent?.id ?? model?.agent, model: model?.model)
        return .result(dialog: "\(words)")
    }
}

/// Opens a thread in the app: a thread an intent gave back, tapped. Works in both layouts (the
/// thread list's own path, as a notification opens one).
struct OpenThreadIntent: OpenIntent {
    nonisolated static let title: LocalizedStringResource = "Open Thread"
    nonisolated static let description = IntentDescription("Open a thread in Trek.")

    @Parameter(title: "Thread")
    var target: ThreadEntity

    init() {}

    @MainActor
    func perform() async throws -> some IntentResult {
        let model = try Voice.current().model
        model.openRequest = target.id
        return .result()
    }
}

struct TrekShortcuts: AppShortcutsProvider {
    nonisolated static var appShortcuts: [AppShortcut] {
        AppShortcut(intent: WhatNeedsMeIntent(), phrases: [
            "What needs me in \(.applicationName)",
            "What's waiting in \(.applicationName)",
            "What does \(.applicationName) need",
        ], shortTitle: "What Needs Me", systemImageName: "tray")
        AppShortcut(intent: AgentDoneIntent(), phrases: [
            "Is my agent done in \(.applicationName)",
            "Is my \(.applicationName) agent done",
            "Check my agent in \(.applicationName)",
        ], shortTitle: "Is My Agent Done", systemImageName: "checkmark.circle")
        AppShortcut(intent: AllowRequestIntent(), phrases: [
            "Allow the request in \(.applicationName)",
            "Approve the request in \(.applicationName)",
            "Allow it in \(.applicationName)",
        ], shortTitle: "Allow Request", systemImageName: "hand.thumbsup")
        AppShortcut(intent: DenyRequestIntent(), phrases: [
            "Deny the request in \(.applicationName)",
            "Reject the request in \(.applicationName)",
        ], shortTitle: "Deny Request", systemImageName: "hand.thumbsdown")
        AppShortcut(intent: StartThreadIntent(), phrases: [
            "Start a thread in \(.applicationName)",
            "Start a \(.applicationName) thread in \(\.$project)",
            "Start a thread in \(\.$project) with \(.applicationName)",
            "Start a \(\.$agent) thread in \(.applicationName)",
        ], shortTitle: "Start a Thread", systemImageName: "plus.bubble")
        AppShortcut(intent: AnswerAgentIntent(), phrases: [
            "Answer my agent in \(.applicationName)",
            "Answer the question in \(.applicationName)",
            "Reply to my \(.applicationName) agent",
        ], shortTitle: "Answer the Agent", systemImageName: "bubble.left.and.text.bubble.right")
        AppShortcut(intent: WhatDidMyAgentDoIntent(), phrases: [
            "What did my agent do in \(.applicationName)",
            "What did my \(.applicationName) agent do",
            "Catch me up in \(.applicationName)",
        ], shortTitle: "What Did My Agent Do", systemImageName: "text.bubble")
        AppShortcut(intent: StopThreadIntent(), phrases: [
            "Stop a thread in \(.applicationName)",
            "Stop my agent in \(.applicationName)",
            "Stop my \(.applicationName) agent",
        ], shortTitle: "Stop a Thread", systemImageName: "stop.circle")
        AppShortcut(intent: ReadPlanIntent(), phrases: [
            "Read me the plan in \(.applicationName)",
            "Read me the \(.applicationName) plan",
            "What's the plan in \(.applicationName)",
        ], shortTitle: "Read Me the Plan", systemImageName: "checklist")
        AppShortcut(intent: WhatsRunningIntent(), phrases: [
            "What's running in \(.applicationName)",
            "What is \(.applicationName) working on",
            "What are my agents doing in \(.applicationName)",
        ], shortTitle: "What's Running", systemImageName: "play.circle")
    }
}
