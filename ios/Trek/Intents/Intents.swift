import AppIntents
import Foundation

// Trek by voice, in Shortcuts, Spotlight and on the Action button. Each intent runs in the app,
// which iOS starts in the background if it has to; `Voice` reaches the machines (with a deadline)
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
        let waiting = try await voice.approvals()
        if let named {
            guard let t = waiting.first(where: { $0.id == named.id }) else {
                throw VoiceError("“\(named.title)” isn't waiting for your OK now.")
            }
            return t
        }
        if waiting.count == 1 { return waiting[0] }
        let picked = try await choose(waiting.map(ThreadEntity.init))
        guard let t = waiting.first(where: { $0.id == picked.id }) else {
            throw VoiceError("That request was already answered.")
        }
        return t
    }
}

struct StartThreadIntent: AppIntent {
    nonisolated static let title: LocalizedStringResource = "Start a Thread"
    nonisolated static let description = IntentDescription("Start a thread in a project, with the agent and model its machine starts new threads with.")
    nonisolated static var authenticationPolicy: IntentAuthenticationPolicy { .requiresAuthentication }

    @Parameter(title: "Project", description: "Leave empty to be asked, or for the only place there is.",
               requestValueDialog: "Which project?")
    var project: ProjectEntity?

    @Parameter(title: "Task", inputOptions: String.IntentInputOptions(multiline: true), requestValueDialog: "What should the agent do?")
    var task: String

    nonisolated static var parameterSummary: some ParameterSummary {
        Summary("Start a thread in \(\.$project): \(\.$task)")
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
        let words = try await voice.startThread(project: place.id, task: task)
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
        ], shortTitle: "Start a Thread", systemImageName: "plus.bubble")
    }
}
