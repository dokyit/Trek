import Foundation

// Wire protocol v1 between the phone and Trek on the Mac. See docs/MOBILE.md: this file mirrors
// crates/trek-remote/src/protocol.rs. Keys are snake_case on the wire (the coders convert), times
// are unix milliseconds, and unknown enum values decode to `.unknown` so a newer Mac doesn't
// break an older phone.

nonisolated let trekProtocolVersion = 1

/// An enum decoded from a string that falls back to a catch-all for values it doesn't know.
nonisolated protocol LenientEnum: RawRepresentable, Codable, Hashable where RawValue == String {
    static var fallback: Self { get }
}

nonisolated extension LenientEnum {
    init(from decoder: Decoder) throws {
        let raw = try decoder.singleValueContainer().decode(String.self)
        self = Self(rawValue: raw) ?? Self.fallback
    }
}

nonisolated enum RunState: String, LenientEnum {
    case idle, working, needsYou = "needs-you", failed
    static var fallback: RunState { .idle }
}

nonisolated enum ThreadSection: String, LenientEnum {
    case pinned, inbox, working, snoozed, settled
    static var fallback: ThreadSection { .inbox }
}

nonisolated enum NeedsKind: String, LenientEnum {
    case approval, question, plan, failed, limit
    static var fallback: NeedsKind { .approval }
}

nonisolated enum ToolKind: String, LenientEnum {
    case command, read, edit, search, web, agent, other
    static var fallback: ToolKind { .other }
}

nonisolated enum ToolStatus: String, LenientEnum {
    case running, done, failed, denied
    static var fallback: ToolStatus { .done }
}

nonisolated enum ApprovalState: String, LenientEnum {
    case pending, allowed, allowedForSession = "allowed_for_session", denied, resolved
    static var fallback: ApprovalState { .resolved }
}

nonisolated enum QuestionState: String, LenientEnum {
    case pending, answered, resolved
    static var fallback: QuestionState { .resolved }
}

nonisolated enum PlanState: String, LenientEnum {
    case pending, approved, rejected, resolved
    static var fallback: PlanState { .resolved }
}

nonisolated enum SendMode: String, LenientEnum, CaseIterable, Identifiable {
    case steer, queue
    static var fallback: SendMode { .steer }
    var id: String { rawValue }
    var label: String { self == .steer ? "Steer" : "Queue" }
    var help: String {
        self == .steer ? "Goes into the running turn at its next step" : "Waits until the current turn ends"
    }
}

/// How much a thread's agent may do without asking: the Mac's hand-holding levels.
nonisolated enum Access: String, LenientEnum, CaseIterable, Identifiable {
    case supervised, autoAcceptEdits = "auto-accept-edits", auto, fullAccess = "full-access"
    static var fallback: Access { .autoAcceptEdits }
    var id: String { rawValue }
    /// The label where a chip has little room.
    var shortLabel: String {
        switch self {
        case .autoAcceptEdits: "Accept edits"
        default: label
        }
    }

    var label: String {
        switch self {
        case .supervised: "Supervised"
        case .autoAcceptEdits: "Auto-accept edits"
        case .auto: "Auto"
        case .fullAccess: "Full access"
        }
    }
    var help: String {
        switch self {
        case .supervised: "Asks before every edit and command"
        case .autoAcceptEdits: "Applies file edits; asks before commands"
        case .auto: "Works on its own; checks before risky actions"
        case .fullAccess: "No prompts and no sandbox"
        }
    }
    var icon: String {
        switch self {
        case .supervised: TrekSymbol.supervised
        case .autoAcceptEdits: TrekSymbol.edits
        case .auto: TrekSymbol.auto
        case .fullAccess: TrekSymbol.fullAccess
        }
    }
}

/// Efforts as the Mac names them (`xhigh` → "Extra high").
nonisolated enum Effort {
    static func label(_ raw: String) -> String {
        switch raw {
        case "xhigh": "Extra high"
        default: raw.prefix(1).uppercased() + raw.dropFirst()
        }
    }
}

/// A photo for the agent, as the wire carries it.
nonisolated struct ImageUpload: Hashable {
    var mime: String
    /// Base64.
    var data: String
    var json: [String: Any] { ["mime": mime, "data": data] }
}

/// Pin, settle, archive or rename a thread; snooze, wake, mark unread, regenerate its title or
/// delete it (where the Mac lists those features).
nonisolated enum ThreadAction: Hashable {
    case pin, unpin, settle, unsettle, archive
    case rename(String)
    /// Until `until` (ms), or one of the Mac's presets.
    case snooze(until: Int64?, preset: SnoozePreset?)
    case wake, markUnread, regenerateTitle
    /// Unconfirmed, the Mac answers `conflict` with what its confirmation says.
    case delete(confirmed: Bool)
    /// The limit bar's (`limit_actions`): send what waits once the limit resets, or not; try
    /// again now; snooze until the reset.
    case resumeAtReset, cancelResume, tryAgain, snoozeUntilReset
    /// The context card's Compact now (`context_card`): the agent's own `/compact`.
    case compact
    /// A turn cut off when Trek closed (`resume_interrupted`): Resume or Retry, or leave it.
    case resumeInterrupted, dismissInterrupted
    /// The failing-checks bar's Send to agent and Dismiss (`failed_checks`).
    case sendFailedChecks, dismissFailedChecks
    /// The limit bar's "Continue on <account>" (`continue_on_account`); nil: the normal login.
    case continueOnAccount(String?)
    /// "Stay on …": the switch waiting for the next message goes (`switch_preview`).
    case stayOnAgent
    /// Muse asks again before each message there.
    case endMuseHour
    var json: [String: Any] {
        switch self {
        case .pin: ["kind": "pin"]
        case .unpin: ["kind": "unpin"]
        case .settle: ["kind": "settle"]
        case .unsettle: ["kind": "unsettle"]
        case .archive: ["kind": "archive"]
        case .rename(let title): ["kind": "rename", "title": title]
        case .snooze(let until, let preset):
            { () -> [String: Any] in
                var o: [String: Any] = ["kind": "snooze"]
                if let until { o["until"] = until }
                if let preset { o["preset"] = preset.rawValue }
                return o
            }()
        case .wake: ["kind": "wake"]
        case .markUnread: ["kind": "mark_unread"]
        case .regenerateTitle: ["kind": "regenerate_title"]
        case .delete(let confirmed): confirmed ? ["kind": "delete", "confirmed": true] : ["kind": "delete"]
        case .resumeAtReset: ["kind": "resume_at_reset"]
        case .cancelResume: ["kind": "cancel_resume"]
        case .tryAgain: ["kind": "try_again"]
        case .snoozeUntilReset: ["kind": "snooze_until_reset"]
        case .compact: ["kind": "compact"]
        case .resumeInterrupted: ["kind": "resume_interrupted"]
        case .dismissInterrupted: ["kind": "dismiss_interrupted"]
        case .sendFailedChecks: ["kind": "send_failed_checks"]
        case .dismissFailedChecks: ["kind": "dismiss_failed_checks"]
        case .continueOnAccount(let account): account.map { ["kind": "continue_on_account", "account": $0] } ?? ["kind": "continue_on_account"]
        case .stayOnAgent: ["kind": "stay_on_agent"]
        case .endMuseHour: ["kind": "end_muse_hour"]
        }
    }
}

/// What `turn_action` does to a turn.
nonisolated enum TurnAction: String, Hashable {
    /// Take back the turn: the message and everything after it.
    case undo
    /// Take it back and send the message again (with `model`, another model).
    case retry
    /// A new thread with the conversation up to here.
    case fork
    /// Back to before a message; the ack carries its text, to edit and send again.
    case rewind
}

nonisolated enum Decision: String, Codable {
    case allow, allowForSession = "allow_for_session", deny
}

nonisolated struct HostInfo: Codable, Hashable {
    var id: String
    var name: String
    var version: String
}

nonisolated struct ProjectRef: Codable, Hashable {
    var id: String
    var name: String
    var hue: Int
    var monogram: String
    /// The icon chosen for it on the Mac, by hash (`IconStore` fetches it); nil: the monogram.
    var icon: String? = nil
}

nonisolated struct AgentRef: Codable, Hashable {
    var key: String
    var name: String
    /// The Mac's logo for it: `claude-code`, `codex`, `opencode`, `gemini`, `openai`… (its
    /// `assets/logos/{dark,light}/<logo>.png`); nil draws a neutral glyph.
    var logo: String? = nil
    /// An added agent's own icon, by hash (`IconStore` fetches it).
    var icon: String? = nil
}

nonisolated struct Needs: Codable, Hashable {
    var kind: NeedsKind
    var text: String
}

nonisolated struct ThreadSummary: Codable, Identifiable, Hashable {
    var id: String
    var title: String
    var project: ProjectRef?
    var agent: AgentRef
    var model: String?
    var modelLabel: String?
    var runState: RunState
    var needs: Needs?
    var section: ThreadSection
    var unseen: Bool
    var pinned: Bool
    var branch: String?
    var worktree: Bool
    var activity: String?
    var workingSince: Int64?
    var updatedAt: Int64
    var additions: Int
    var deletions: Int
    /// Its effort, access and plan mode, as the Mac's composer shows them (absent from older Macs).
    var effort: String? = nil
    var access: Access? = nil
    var plan: Bool? = nil
    /// The effort as the Mac labels it ("Extra high").
    var effortLabel: String? = nil
    /// How full its context window is (the composer's ring), once the thread has been opened.
    var context: ContextUse? = nil
    /// What it cost, as the line under the Mac's composer says it, once the thread has been opened.
    var cost: Cost? = nil
    /// Its sub-agents at work: Trek's, and its agent's own.
    var subAgents: [SubAgent]? = nil
    /// What its agent runs in the background (dev servers, watchers), by title.
    var background: [String]? = nil
    /// In a worktree: the branch it started from and merges into (`branch` is the worktree's).
    var base: String? = nil
    /// Its folder's git state, as last read.
    var git: GitSummary? = nil
    /// A sub-agent's: the thread that started it.
    var parentId: String? = nil
    /// Started by another thread's agent (`start_thread`): that thread.
    var startedBy: String? = nil
    /// Took another thread's work over (`handoff`): that thread.
    var continuedFrom: String? = nil
    /// Snoozed: when it wakes (ms).
    var snoozedUntil: Int64? = nil
    /// `needs` is a sub-agent's: its thread, where it's answered.
    var needsThread: String? = nil
    /// Follow-ups waiting to go, in order (`queue_action` changes them).
    var queued: [QueuedMessage]? = nil
    /// What was sent into the running turn and waits there for the agent to read it.
    var steers: [Steer]? = nil
    /// `background` in full: each task's last line, and whether it can be stopped.
    var backgroundTasks: [BackgroundTask]? = nil
    /// Its turn is over but it still waits on work it started: the Mac's sidebar keeps it at work
    /// ("Waiting"). Nil from older Macs (`waitsInBackground` works it out then).
    var busyInBackground: Bool? = nil
    /// Another thread is also editing this folder (the Mac's composer says so). Nil from older Macs.
    var sharesFolder: Bool? = nil
    /// Paused at a usage limit: when it resets, whether it resumes then by itself.
    var pause: LimitPause? = nil
    /// The network failed its turn and the Mac is trying again by itself.
    var offlineWait: OfflineWait? = nil
    /// `needs` is an approval of its own: the request, to answer it from outside the thread (the
    /// Live Activity). Nil from older Macs, and for anything else it may need.
    var ask: RowAsk? = nil
    /// `activity` in plain words for a glance ("Running the iOS tests"): never a command or a
    /// folder. The Live Activity shows it. Nil from older Macs.
    var step: String? = nil
    /// How far through its plan a working thread is, when its agent keeps one.
    var stepProgress: StepProgress? = nil
    /// Its last turn was cut off when Trek closed on the Mac, and that isn't dealt with yet
    /// (`resumeInterrupted`). Nil from older Macs.
    var cutShort: CutShort? = nil
    /// Its last turn was cut off so and the offer to resume it dismissed: it still didn't finish.
    /// Nil from older Macs, and once it has gone on.
    var cutLeft: Bool? = nil
    /// A pull request it opened is failing, not dealt with yet (`failed_checks`).
    var checks: FailingChecks? = nil
    /// Large and idle: the Compact chip, once its prompt cache has gone (`compact_offer`).
    var compactOffer: CompactOffer? = nil
    /// A move to another agent waits for its next message (`switch_preview`).
    var pendingSwitch: PendingSwitch? = nil
    /// Till when (ms) Muse may message it without a card each time.
    var museUntil: Int64? = nil
    /// It waits for a secret (`secret_answer`): the request, to give it from here. From a Trek
    /// that can't take one, what its `needs` says (`SecretWords.tidied`).
    var secret: SecretAsk? = nil
    /// A server its agent called asks the person something first (`server_answer`).
    var server: ServerAsk? = nil
    /// Fast mode is on for it, on a model that has it (`fast`).
    var fast: Bool? = nil
    /// Its last word is an error its agent's sign-in would put right (`turn_sign_in`).
    var signIn: TurnSignIn? = nil
}

/// The button under an error that a sign-in would put right.
nonisolated struct TurnSignIn: Codable, Hashable {
    /// What `agent_sign_in` takes.
    var agent: String
    /// "Sign in to Claude Code".
    var label: String
    /// The line the error ends with, saying where to sign in: the button stands in for it.
    var hint: String

    /// `error` without that line.
    func without(_ error: String) -> String {
        guard !hint.isEmpty, error.hasSuffix(hint) else { return error }
        let rest = error.dropLast(hint.count).trimmingCharacters(in: .whitespacesAndNewlines)
        return rest.isEmpty ? error : rest
    }
}

/// The approval behind a row's `needs`.
nonisolated struct StepProgress: Codable, Hashable {
    var done: Int
    var total: Int
}

nonisolated struct RowAsk: Codable, Hashable {
    var requestId: String
    /// All of the command or file it asks about, so it can be judged before it's answered.
    var detail: String = ""
}

/// A turn cut off when Trek closed, as the Mac's offer has it.
nonisolated struct CutShort: Codable, Hashable {
    var state: CutShortState
    /// How its agent comes back: "Reopens its Claude Code session".
    var how: String = ""
    /// It was waiting on the user, not working: it comes back waiting.
    var waiting: Bool = false
    /// What it was asking then, when that's known.
    var asked: String? = nil
    /// Why the last resume failed.
    var why: String? = nil
}

// Written out: what's synthesized wants every field that isn't optional, and one a Mac leaves out
// would lose the whole row, and with it the snapshot it came in.
nonisolated extension RowAsk {
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        requestId = try c.decode(String.self, forKey: .requestId)
        detail = try c.decodeIfPresent(String.self, forKey: .detail) ?? ""
    }
}

nonisolated extension CutShort {
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        state = try c.decode(CutShortState.self, forKey: .state)
        how = try c.decodeIfPresent(String.self, forKey: .how) ?? ""
        waiting = try c.decodeIfPresent(Bool.self, forKey: .waiting) ?? false
        asked = try c.decodeIfPresent(String.self, forKey: .asked)
        why = try c.decodeIfPresent(String.self, forKey: .why)
    }
}

nonisolated enum CutShortState: String, LenientEnum {
    case offered, resuming, failed
    static var fallback: CutShortState { .offered }
}

nonisolated struct ContextUse: Codable, Hashable {
    var used: Int64
    var window: Int64
    /// 0–100.
    var percent: Int
}

nonisolated enum Billing: String, LenientEnum {
    /// A subscription covers it: the figure is what it would cost at API prices.
    case plan
    /// Billed per token.
    case metered
    /// A model on the Mac: nothing is billed.
    case local
    case unknown
    static var fallback: Billing { .unknown }
}

nonisolated struct Cost: Codable, Hashable {
    /// "$1.24", "≈ $1.24 at API prices", "12.3K tokens · price unknown", "202K tokens · free".
    var label: String
    var billing: Billing? = nil
    /// "Claude Max" when billed through a plan.
    var plan: String? = nil
    /// "Included in your Claude Max plan".
    var detail: String? = nil
    /// "92% cached": how much of its prompts the prompt cache served, and in words.
    var cached: String? = nil
    var cachedDetail: String? = nil
}

nonisolated enum SubAgentState: String, LenientEnum {
    case running, needsYou = "needs_you", done, failed, stopped
    static var fallback: SubAgentState { .running }
}

nonisolated struct SubAgent: Codable, Hashable {
    /// Whose logo it wears.
    var agent: AgentRef
    /// "Sol" for one Trek runs; nil for the agent's own.
    var model: String? = nil
    var title: String
    var state: SubAgentState
    /// When it started (ms): it's been at work for now minus this.
    var since: Int64? = nil
    /// Its thread, for one Trek runs: it opens like any other.
    var threadId: String? = nil
    /// For one of the agent's own: the call that started it, which `sub_agent` opens (a Mac that
    /// serves `sub_agent_view`).
    var callId: String? = nil
}

nonisolated struct GitSummary: Codable, Hashable {
    /// Files with changes not committed.
    var changed: Int = 0
    var ahead: Int = 0
    var behind: Int = 0
    var defaultBranch: String? = nil
}

nonisolated struct ProjectSummary: Codable, Identifiable, Hashable {
    var id: String
    var name: String
    var hue: Int
    var monogram: String
    var branch: String?
    var isRepo: Bool
    var icon: String? = nil

    var ref: ProjectRef { ProjectRef(id: id, name: name, hue: hue, monogram: monogram, icon: icon) }
}

nonisolated struct ModelOption: Codable, Identifiable, Hashable {
    var id: String
    var label: String
    /// The efforts it takes, lowest first.
    var efforts: [String]? = nil
    /// It has a fast mode (`fast`).
    var fast: Bool? = nil
}

nonisolated struct AgentOption: Codable, Identifiable, Hashable {
    var key: String
    var name: String
    var defaultModel: String?
    var models: [ModelOption]
    /// As `AgentRef.logo`.
    var logo: String? = nil
    var icon: String? = nil
    /// Which account it is, on this phone, where it has several of the same service
    /// (`PhoneAccounts.swift`). A computer sends none.
    var account: String? = nil
    /// Nobody chose it for new threads (the account that was has ended): it's there to pick, and
    /// nothing starts on it by itself.
    var unchosen = false
    var id: String { key }
    var ref: AgentRef { AgentRef(key: key, name: name, logo: logo, icon: icon) }

    private enum CodingKeys: String, CodingKey { case key, name, defaultModel, models, logo, icon }

    /// An agent whose models the Mac left out still reads (with none).
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        key = try c.decode(String.self, forKey: .key)
        name = try c.decode(String.self, forKey: .name)
        defaultModel = try c.decodeIfPresent(String.self, forKey: .defaultModel)
        models = (try c.decodeIfPresent(Lossy<ModelOption>.self, forKey: .models))?.elements ?? []
        logo = try c.decodeIfPresent(String.self, forKey: .logo)
        icon = try c.decodeIfPresent(String.self, forKey: .icon)
    }

    init(key: String, name: String, defaultModel: String?, models: [ModelOption], logo: String? = nil, icon: String? = nil, account: String? = nil) {
        (self.key, self.name, self.defaultModel, self.models, self.logo, self.icon) = (key, name, defaultModel, models, logo, icon)
        self.account = account
    }
}

nonisolated struct QuestionOption: Codable, Hashable {
    var label: String
    var description: String
}

nonisolated struct Question: Codable, Hashable {
    var header: String
    var question: String
    var options: [QuestionOption]
    var multi: Bool
    var secret: Bool
}

nonisolated struct QuestionAnswer: Codable, Hashable {
    var question: String
    var answer: String
}

// MARK: Transcript items

nonisolated struct ToolCall: Hashable {
    var callId: String
    var tool: ToolKind
    var title: String
    var detail: String
    var status: ToolStatus
    var output: String
    var added: Int?
    var removed: Int?
    /// The row stands for a sub-agent: which, and how it opens (a Mac that serves
    /// `sub_agent_view`; nil from an older one, whose rows fold with the other calls).
    var subAgent: SubAgentLink? = nil
    /// It was cut off (its turn was stopped, or Trek quit): `status` says failed, as an older app
    /// reads it. False from an older Mac, whose cut-off calls read as failed.
    var interrupted: Bool = false
    /// How long the whole output is, in bytes, when `output` is only the end of it. Nil when it's
    /// all here, and from an older Mac, which doesn't say (`outputNote`).
    var outputLen: Int? = nil
}

nonisolated struct ApprovalRequest: Hashable {
    var requestId: String
    var title: String
    var detail: String
    var state: ApprovalState
    /// The user's rule that asks about this every time, as the Mac's Settings shows it: there's
    /// no "Allow for session" for it. Nil from a Mac before it, which is told no rule.
    var askedBy: String? = nil
    /// It's Trek that always asks, and no rule of the user's: `askedBy` says about what. Nil from a
    /// Mac before it.
    var askedByTrek: Bool? = nil
    /// What a yes to more than this alone is called, where that isn't "for this session": "Allow
    /// messages to this thread for an hour". Nil from a Mac before it.
    var sessionLabel: String? = nil
    /// The rule its "Always allow…" would add (a Mac that serves `rules`).
    var alwaysAllow: RuleDraft? = nil
    /// What its agent says the command is for, in the computer's words ("Claude Code says: …").
    var about: String? = nil

    /// What it's called once that was the answer: "Allowed messages to this thread for an hour".
    var allowedFor: String {
        guard let label = sessionLabel, label.hasPrefix("Allow ") else { return "Allowed for this session" }
        return "Allowed " + label.dropFirst("Allow ".count)
    }
}

nonisolated struct QuestionRequest: Hashable {
    var requestId: String
    var questions: [Question]
    var state: QuestionState
    var answers: [QuestionAnswer]?
}

nonisolated struct PlanRequest: Hashable {
    var requestId: String
    var markdown: String
    var state: PlanState
}

nonisolated enum ItemBody: Hashable {
    /// `aside`: not a prompt (a command Trek answered, a typed answer): nothing to rewind to.
    case user(text: String, images: Int, aside: Bool = false)
    case assistant(text: String, streaming: Bool)
    case reasoning(text: String)
    case tool(ToolCall)
    case approval(ApprovalRequest)
    case question(QuestionRequest)
    case plan(PlanRequest)
    case turnEnd(tookSecs: Int)
    case notice(String)
    case error(String)
    case limit(text: String, resetsAt: Int64?)
    case handoff(from: String, to: String)
    /// A row that opens another thread: one this thread's agent started or handed over to, or
    /// the one that started it or that it continues.
    case threadLink(ThreadLink)
    /// The files a turn changed, after its `turnEnd`.
    case changes(TurnChanges)
    /// A live card for work the agent pushed out (a pull request, a workflow run, a release),
    /// sent again under the same id as it moves on.
    case card(RemoteCard)
    case unknown(String)
}

nonisolated enum FileStatus: String, LenientEnum {
    case added, modified, deleted, renamed
    /// New and not added to git yet (git status only; a turn's changes say `added`).
    case untracked
    static var fallback: FileStatus { .modified }
}

/// A changed file: in a turn's changes, or in a folder's git status.
nonisolated struct ChangedFile: Codable, Hashable, Identifiable {
    var path: String
    var status: FileStatus
    /// A renamed file's old path.
    var from: String? = nil
    var added: Int = 0
    var removed: Int = 0
    /// No line counts: it isn't text.
    var binary: Bool? = nil
    var id: String { path }
    var name: String { (path as NSString).lastPathComponent }
}

/// What a turn changed, with its totals.
nonisolated struct TurnChanges: Hashable {
    var files: [ChangedFile]
    var added: Int
    var removed: Int
}

nonisolated struct TItem: Identifiable, Hashable, Codable {
    var id: String
    var seq: Int64
    var at: Int64?
    var body: ItemBody
    /// What newer Macs add to some kinds (a turn's verification, a handoff's agents, a message's
    /// videos, a `watch_video` call's frames); empty from older ones.
    var extras = ItemExtras()

    init(id: String, seq: Int64, at: Int64? = nil, body: ItemBody, extras: ItemExtras = ItemExtras()) {
        self.id = id
        self.seq = seq
        self.at = at
        self.body = body
        self.extras = extras
    }

    /// Every field any item kind can carry; the `kind` picks which ones matter.
    private struct Raw: Codable {
        var id: String
        var seq: Int64
        var at: Int64?
        var kind: String
        var text: String? = nil
        var images: Int? = nil
        var aside: Bool? = nil
        var streaming: Bool? = nil
        var callId: String? = nil
        var tool: ToolKind? = nil
        var title: String? = nil
        var detail: String? = nil
        var status: ToolStatus? = nil
        var output: String? = nil
        var outputLen: Int? = nil
        var added: Int? = nil
        var removed: Int? = nil
        var requestId: String? = nil
        var state: String? = nil
        var interrupted: Bool? = nil
        var questions: [Question]? = nil
        var answers: [QuestionAnswer]? = nil
        var markdown: String? = nil
        var tookSecs: Int? = nil
        var resetsAt: Int64? = nil
        var from: String? = nil
        var to: String? = nil
        var files: [ChangedFile]? = nil
        var link: ThreadLinkKind? = nil
        var threadId: String? = nil
        var agent: AgentRef? = nil
        var open: Bool? = nil
        var card: RemoteCard? = nil
        var verified: Verification? = nil
        var fromAgent: AgentRef? = nil
        var toAgent: AgentRef? = nil
        var videos: [String]? = nil
        var watch: WatchedMedia? = nil
        var askedBy: String? = nil
        var askedByTrek: Bool? = nil
        var sessionLabel: String? = nil
        var subAgent: SubAgentLink? = nil
        var alwaysAllow: RuleDraft? = nil
        var about: String? = nil
    }

    init(from decoder: Decoder) throws {
        let r = try Raw(from: decoder)
        id = r.id
        seq = r.seq
        at = r.at
        extras = ItemExtras(verified: r.verified, fromAgent: r.fromAgent, toAgent: r.toAgent, videos: r.videos ?? [], watch: r.watch)
        let text = r.text ?? ""
        switch r.kind {
        case "user": body = .user(text: text, images: r.images ?? 0, aside: r.aside ?? false)
        case "assistant": body = .assistant(text: text, streaming: r.streaming ?? false)
        case "reasoning": body = .reasoning(text: text)
        case "tool":
            body = .tool(ToolCall(callId: r.callId ?? r.id, tool: r.tool ?? .other, title: r.title ?? "",
                                  detail: r.detail ?? "", status: r.status ?? .done, output: r.output ?? "",
                                  added: r.added, removed: r.removed, subAgent: r.subAgent,
                                  interrupted: r.interrupted ?? false, outputLen: r.outputLen))
        case "approval":
            body = .approval(ApprovalRequest(requestId: r.requestId ?? "", title: r.title ?? "", detail: r.detail ?? "",
                                             state: ApprovalState(rawValue: r.state ?? "") ?? .resolved,
                                             askedBy: r.askedBy, askedByTrek: r.askedByTrek, sessionLabel: r.sessionLabel,
                                             alwaysAllow: r.alwaysAllow, about: r.about))
        case "question":
            body = .question(QuestionRequest(requestId: r.requestId ?? "", questions: r.questions ?? [],
                                             state: QuestionState(rawValue: r.state ?? "") ?? .resolved,
                                             answers: r.answers))
        case "plan":
            body = .plan(PlanRequest(requestId: r.requestId ?? "", markdown: r.markdown ?? "",
                                     state: PlanState(rawValue: r.state ?? "") ?? .resolved))
        case "turn_end": body = .turnEnd(tookSecs: r.tookSecs ?? 0)
        case "notice": body = .notice(text)
        case "error": body = .error(text)
        case "limit": body = .limit(text: text, resetsAt: r.resetsAt)
        case "handoff": body = .handoff(from: r.from ?? "", to: r.to ?? "")
        case "thread_link":
            body = .threadLink(ThreadLink(link: r.link ?? .startedBy, threadId: r.threadId ?? "", title: r.title ?? "",
                                          agent: r.agent,
                                          state: r.interrupted == true ? .interrupted : r.state.flatMap(LinkedThreadState.init(rawValue:)),
                                          open: r.open ?? true))
        case "changes":
            let files = r.files ?? []
            body = .changes(TurnChanges(files: files, added: r.added ?? files.reduce(0) { $0 + $1.added },
                                        removed: r.removed ?? files.reduce(0) { $0 + $1.removed }))
        case "card": body = r.card.map(ItemBody.card) ?? .unknown(r.kind)
        default: body = .unknown(r.kind)
        }
    }

    /// The item as the wire carries it (with `convertToSnakeCase`), so what `init(from:)` reads
    /// back: for the transcript cache on disk, and for the demo Mac.
    func encode(to encoder: Encoder) throws {
        var r = Raw(id: id, seq: seq, at: at, kind: "")
        r.verified = extras.verified
        r.fromAgent = extras.fromAgent
        r.toAgent = extras.toAgent
        r.videos = extras.videos.isEmpty ? nil : extras.videos
        r.watch = extras.watch
        switch body {
        case .user(let text, let images, let aside): r.kind = "user"; r.text = text; r.images = images; r.aside = aside ? true : nil
        case .assistant(let text, let streaming): r.kind = "assistant"; r.text = text; r.streaming = streaming
        case .reasoning(let text): r.kind = "reasoning"; r.text = text
        case .tool(let c):
            r.kind = "tool"; r.callId = c.callId; r.tool = c.tool; r.title = c.title; r.detail = c.detail
            r.status = c.status; r.output = c.output; r.added = c.added; r.removed = c.removed
            r.subAgent = c.subAgent
            r.interrupted = c.interrupted ? true : nil
            r.outputLen = c.outputLen
        case .approval(let a):
            r.kind = "approval"; r.requestId = a.requestId; r.title = a.title; r.detail = a.detail; r.state = a.state.rawValue
            r.askedBy = a.askedBy
            r.askedByTrek = a.askedByTrek
            r.sessionLabel = a.sessionLabel
            r.alwaysAllow = a.alwaysAllow
            r.about = a.about
        case .question(let q): r.kind = "question"; r.requestId = q.requestId; r.questions = q.questions; r.state = q.state.rawValue; r.answers = q.answers
        case .plan(let p): r.kind = "plan"; r.requestId = p.requestId; r.markdown = p.markdown; r.state = p.state.rawValue
        case .turnEnd(let secs): r.kind = "turn_end"; r.tookSecs = secs
        case .notice(let s): r.kind = "notice"; r.text = s
        case .error(let s): r.kind = "error"; r.text = s
        case .limit(let s, let at): r.kind = "limit"; r.text = s; r.resetsAt = at
        case .handoff(let a, let b): r.kind = "handoff"; r.from = a; r.to = b
        case .threadLink(let l):
            r.kind = "thread_link"; r.link = l.link; r.threadId = l.threadId; r.title = l.title; r.agent = l.agent
            r.state = l.state?.rawValue; r.open = l.open
        case .changes(let c): r.kind = "changes"; r.files = c.files; r.added = c.added; r.removed = c.removed
        case .card(let c): r.kind = "card"; r.card = c
        case .unknown(let kind): r.kind = kind
        }
        try r.encode(to: encoder)
    }

    /// A request that waits on the user right now.
    var isPendingRequest: Bool {
        switch body {
        case .approval(let a): a.state == .pending
        case .question(let q): q.state == .pending
        case .plan(let p): p.state == .pending
        default: false
        }
    }

    /// The request no longer waiting: closed somewhere else (answered on the Mac, or its turn
    /// ended), as the Mac sends a request it closed without a phone's answer.
    var closed: TItem {
        var item = self
        switch body {
        case .approval(var a): a.state = .resolved; item.body = .approval(a)
        case .question(var q): q.state = .resolved; item.body = .question(q)
        case .plan(var p): p.state = .resolved; item.body = .plan(p)
        default: break
        }
        return item
    }
}

// MARK: Server → phone

nonisolated struct Snapshot: Decodable {
    var threads: [ThreadSummary]
    var projects: [ProjectSummary]
    var agents: [AgentOption]
    /// The Mac lets threads run with Full access.
    var fullAccess: Bool? = nil
    /// Threads the list leaves out that the phone may open (sub-agents, ones open from a search).
    var unlisted: [ThreadSummary] = []
    /// The newest Trek the Mac knows of (none from a Mac before `update_phone`).
    var release: TrekRelease? = nil
    /// How the Mac looks, for "Match your Mac" (none from a Mac before themes).
    var look: MacLook? = nil
    /// What its sleep does to Trek there (none where it doesn't matter, and from an older Trek).
    var power: HostPower? = nil
}

nonisolated enum ErrorCode: String, LenientEnum {
    case badRequest = "bad_request", unauthorized, pairingFailed = "pairing_failed", rateLimited = "rate_limited"
    case unsupportedProtocol = "unsupported_protocol", notFound = "not_found", conflict, hostError = "host_error"
    /// Git couldn't clone; the message is what it said (`clone_project`).
    case cloneFailed = "clone_failed"
    case unknown
    // The phone's own, never on the wire: what became of a request the Mac didn't answer.
    /// Nothing went: no connection, or the user said no to sharing.
    case notSent = "phone_not_sent"
    /// It went, and the connection dropped before the answer.
    case dropped = "phone_dropped"
    /// It went, and no answer came in the time allowed (`ReplyTimeout`).
    case timedOut = "phone_timed_out"
    /// The answer came and this app couldn't read it.
    case unreadable = "phone_unreadable"
    static var fallback: ErrorCode { .unknown }

    /// One of the phone's own.
    var isLocal: Bool { self == .notSent || self == .dropped || self == .timedOut || self == .unreadable }
    /// The request went and its answer never arrived: the Mac may have done it all the same.
    var unsure: Bool { self == .dropped || self == .timedOut || self == .unreadable }
}

/// How long the phone waits for the Mac's answer to a request before whoever asked hears that
/// none came. Without it a reply that never arrives (a host call stuck on the Mac, an answer this
/// app couldn't read) left its caller waiting until the socket dropped: a thread spinning for ever.
nonisolated enum ReplyTimeout {
    /// Something read: a transcript, a list, a status.
    static let read: TimeInterval = 20
    /// Something done, answered with an ack: longer, since the Mac runs a connection's actions one
    /// after another and a false "no answer" on a message invites sending it twice.
    static let action: TimeInterval = 60
    /// Bytes moving (a file going up, a picture or a video coming down) and work that can take the
    /// Mac minutes (a push, a merge, a worktree made or removed, files put back).
    static let slow: TimeInterval = 180
    /// A repository coming down, however large.
    static let clone: TimeInterval = 1_800

    /// The wait for `message`'s answer; nil for one that has none.
    static func seconds(for message: ClientMessage) -> TimeInterval? {
        switch message {
        case .pair, .hello, .unsubscribe, .markSeen, .typing:
            return nil
        case .subscribe, .transcriptBefore, .ping, .machineInfo, .usage, .basecamp, .notes, .note, .gitStatus, .gitDiff,
             .gitBranches, .commands, .settings, .backgroundOutput, .icon, .contextCard, .turnPreview, .subAgent,
             .switchPreview, .rules, .ruleTest, .bots, .connections, .connectionCatalog, .integrationIcon,
             .botChat, .botPage, .botKinds, .toolOutput, .turnDiff, .wake, .pullRequests:
            return read
        case .botCheck(let platform, _, _, _):
            // Asking how a check stands only reads; checking a credential asks its platform.
            return platform == nil ? read : action
        case .uploadPart, .media, .attachment, .noteAsset, .noteFile, .addNoteImage,
             .gitCommit, .gitPush, .gitSwitch, .worktreeMerge, .worktreeRemove, .turnAction, .newThread, .updatePhone:
            return slow
        case .cloneProject:
            return clone
        case .send(_, _, _, let images, let files):
            return images.isEmpty && files.isEmpty ? action : slow
        case .sendConsult(_, _, _, let images, _, let files):
            return images.isEmpty && files.isEmpty ? action : slow
        case .sideChat(_, _, let images):
            return images.isEmpty ? action : slow
        default:
            return action
        }
    }

    /// What whoever asked is told. For something done, whether it went through isn't known.
    static func words(for message: ClientMessage, machine: String) -> String {
        seconds(for: message) == read
            ? "\(machine) didn't answer."
            : "\(machine) didn't answer. Check that it went through before trying again."
    }
}

nonisolated enum ServerMessage {
    /// `features`: the optional requests the Mac serves (`MacFeature`). `routes`: every
    /// `host:port` it answers on (Wi-Fi, tailnet), to try in turn; none from older Macs.
    case paired(re: String?, token: String, host: HostInfo, features: [String] = [], routes: [String] = [])
    case welcome(re: String?, host: HostInfo, features: [String] = [], routes: [String] = [])
    case snapshot(Snapshot)
    case thread(ThreadSummary)
    case threadRemoved(String)
    /// `more`: items before these exist (load them with `transcriptBefore`).
    case transcript(re: String?, threadId: String, reset: Bool, seq: Int64, items: [TItem], more: Bool = false)
    /// The items just before the one asked for, in order.
    case transcriptPage(re: String?, threadId: String, items: [TItem], more: Bool)
    case item(threadId: String, item: TItem)
    case transcriptReset(String)
    /// `open`: the phone carries on by itself (`/new` sent to a thread opens the new-thread sheet).
    /// `text`: a rewound message, for the composer.
    case ack(re: String?, threadId: String?, open: OpenScreen? = nil, text: String? = nil)
    /// The project a clone became (`clone_project`'s ack, with its `project_id`).
    case cloned(re: String?, projectId: String)
    /// A line git said while a clone runs, to the phone that asked for it.
    case cloneProgress(folder: String, line: String)
    case pong(re: String?)
    /// What the machine is (`machine_info`): its platform marks its threads here.
    case machineInfo(re: String?, MachineInfo)
    case error(re: String?, code: ErrorCode, message: String)
    case usage(re: String?, Usage)
    case basecamp(re: String?, Basecamp)
    case notes(re: String?, [NoteSummary])
    case note(re: String?, Note)
    case gitStatus(re: String?, GitStatus)
    case gitDiff(re: String?, GitDiff)
    case gitBranches(re: String?, GitBranches)
    case commands(re: String?, threadId: String, [CommandInfo])
    case settings(re: String?, MacSettings)
    /// A thread the list leaves out (a sub-agent's, one open from a search).
    case unlisted(ThreadSummary)
    case searchResults(re: String?, SearchResults)
    case attachment(re: String?, Attachment)
    case backgroundOutput(re: String?, BackgroundOutput)
    case icon(re: String?, IconReply)
    case noteAsset(re: String?, NoteAsset)
    case noteImage(re: String?, NoteImage)
    case noteFileChunk(re: String?, NoteFileChunk)
    /// A file a thread names (`media`): an image whole, scaled down, or a piece of a video.
    case media(re: String?, MediaChunk)
    case contextCard(re: String?, ContextCard)
    case turnPreview(re: String?, TurnPreview)
    /// A call's output whole, or as much of it as goes at once (`tool_output`).
    case toolOutput(re: String?, ToolOutput)
    /// How much of a file sent with a message the Mac has (`upload_part`).
    case uploadProgress(re: String?, UploadProgress)
    /// How an iPhone update the Mac runs is going (to every phone, asked or not).
    case phoneUpdate(PhoneUpdate)
    /// The computer is about to sleep: its connection goes quiet because of that.
    /// `power` as in the snapshot, as it is now.
    case goingToSleep(HostPower?)
    /// It's awake again, or didn't go to sleep after all.
    case awake
    /// The side chat beside a thread (`side_chat`): the one found or just started, or none.
    case sideChat(re: String?, SideChatReply)
    /// What one of the agent's own sub-agents has done (`sub_agent`, `sub_agent_action`).
    case subAgent(re: String?, SubAgentLog)
    /// What the next message carries to the agent it switches to (`switch_preview`).
    case switchPreview(re: String?, SwitchPreview)
    /// The user's permission rules (`rules`, `rule_action`).
    case rules(re: String?, RulesList)
    /// Which rule decides a call, and what happens at each level (`rule_test`).
    case ruleTest(re: String?, RuleTest)
    /// The Mac's bots (`bots`, `bot_action`, `bot_add`, `bot_hire`).
    case bots(re: String?, BotsList)
    /// A bot's credential checked (`bot_check`).
    case botCheck(re: String?, BotCheckReply)
    /// A page of a conversation with a bot on another platform (`bot_chat`).
    case botChat(re: String?, BotChat)
    /// A bot's page, to read (`bot_page`).
    case botPage(re: String?, BotPage)
    case botKinds(re: String?, BotKinds)
    /// The pull requests: whole, and then what changes while their page is open.
    case pullRequests(re: String?, PullList)
    case pullRequestsChanged(PullChange)
    /// The Mac's MCP servers (`connections`, `connection_action`).
    case connections(re: String?, ConnectionsList)
    /// Every listed server (`connection_catalog`).
    case connectionCatalog(re: String?, ConnectionCatalog)
    /// A sign-in's page to open here, or how it went (`phone_sign_in`).
    case phoneSignIn(re: String?, PhoneSignInReply)
    /// The ids of the computers it could wake now (`wake_peers`).
    case wakePeers(re: String?, can: [String])
    case unknown(String)

    private struct Raw: Decodable {
        var type: String
        var re: String?
        var token: String?
        var host: HostInfo?
        // Lists read item by item: one that doesn't decode is left out, not the message.
        var threads: Lossy<ThreadSummary>?
        var projects: Lossy<ProjectSummary>?
        var agents: Lossy<AgentOption>?
        var unlisted: Lossy<ThreadSummary>?
        var features: [String]?
        var routes: [String]?
        var thread: ThreadSummary?
        var threadId: String?
        var reset: Bool?
        var seq: Int64?
        var items: Lossy<TItem>?
        var item: TItem?
        var code: ErrorCode?
        var message: String?
        var fullAccess: Bool?
        var open: OpenScreen?
        var notes: [NoteSummary]?
        var note: Note?
        var commands: [CommandInfo]?
        var text: String?
        var more: Bool?
        var release: TrekRelease?
        var look: MacLook.Lenient?
        var power: HostPower?
    }

    static let decoder: JSONDecoder = {
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        return d
    }()

    static func decode(_ data: Data) throws -> ServerMessage {
        let r = try decoder.decode(Raw.self, from: data)
        switch r.type {
        case "paired":
            guard let token = r.token, let host = r.host else { throw ProtocolError.missing("paired") }
            return .paired(re: r.re, token: token, host: host, features: r.features ?? [], routes: r.routes ?? [])
        case "welcome":
            guard let host = r.host else { throw ProtocolError.missing("welcome") }
            return .welcome(re: r.re, host: host, features: r.features ?? [], routes: r.routes ?? [])
        case "snapshot":
            return .snapshot(Snapshot(threads: r.threads?.elements ?? [], projects: r.projects?.elements ?? [],
                                      agents: r.agents?.elements ?? [], fullAccess: r.fullAccess,
                                      unlisted: r.unlisted?.elements ?? [], release: r.release, look: r.look?.value, power: r.power))
        case "thread":
            guard let t = r.thread else { throw ProtocolError.missing("thread") }
            return .thread(t)
        case "thread_removed": return .threadRemoved(r.threadId ?? "")
        case "transcript":
            return .transcript(re: r.re, threadId: r.threadId ?? "", reset: r.reset ?? true, seq: r.seq ?? 0,
                               items: r.items?.elements ?? [], more: r.more ?? false)
        case "transcript_page":
            return .transcriptPage(re: r.re, threadId: r.threadId ?? "", items: r.items?.elements ?? [], more: r.more ?? false)
        case "item":
            guard let item = r.item, let tid = r.threadId else { throw ProtocolError.missing("item") }
            return .item(threadId: tid, item: item)
        case "transcript_reset": return .transcriptReset(r.threadId ?? "")
        case "ack":
            if let id = (try? decoder.decode(CloneWire.self, from: data))?.projectId { return .cloned(re: r.re, projectId: id) }
            return .ack(re: r.re, threadId: r.threadId, open: r.open, text: r.text)
        case "clone_progress":
            let c = try decoder.decode(CloneWire.self, from: data)
            return .cloneProgress(folder: c.folder ?? "", line: c.line ?? "")
        case "pong": return .pong(re: r.re)
        case "machine_info": return .machineInfo(re: r.re, try decoder.decode(MachineInfo.self, from: data))
        case "error": return .error(re: r.re, code: r.code ?? .unknown, message: r.message ?? "")
        // Replies that are a value whole: decoded from the message itself.
        case "usage": return .usage(re: r.re, try decoder.decode(Usage.self, from: data))
        case "basecamp": return .basecamp(re: r.re, try decoder.decode(Basecamp.self, from: data))
        case "notes": return .notes(re: r.re, r.notes ?? [])
        case "note":
            guard let note = r.note else { throw ProtocolError.missing("note") }
            return .note(re: r.re, note)
        case "git_status": return .gitStatus(re: r.re, try decoder.decode(GitStatus.self, from: data))
        case "git_diff": return .gitDiff(re: r.re, try decoder.decode(GitDiff.self, from: data))
        case "git_branches": return .gitBranches(re: r.re, try decoder.decode(GitBranches.self, from: data))
        case "commands": return .commands(re: r.re, threadId: r.threadId ?? "", r.commands ?? [])
        case "settings": return .settings(re: r.re, try decoder.decode(MacSettings.self, from: data))
        case "unlisted":
            guard let t = r.thread else { throw ProtocolError.missing("unlisted") }
            return .unlisted(t)
        case "search_results": return .searchResults(re: r.re, try decoder.decode(SearchResults.self, from: data))
        case "attachment": return .attachment(re: r.re, try decoder.decode(Attachment.self, from: data))
        case "background_output": return .backgroundOutput(re: r.re, try decoder.decode(BackgroundOutput.self, from: data))
        case "icon": return .icon(re: r.re, try decoder.decode(IconReply.self, from: data))
        case "note_asset": return .noteAsset(re: r.re, try decoder.decode(NoteAsset.self, from: data))
        case "note_image": return .noteImage(re: r.re, try decoder.decode(NoteImage.self, from: data))
        case "note_file_chunk": return .noteFileChunk(re: r.re, try decoder.decode(NoteFileChunk.self, from: data))
        case "phone_update": return .phoneUpdate(try decoder.decode(PhoneUpdate.self, from: data))
        case "going_to_sleep": return .goingToSleep(r.power)
        case "awake": return .awake
        case "media": return .media(re: r.re, try decoder.decode(MediaChunk.self, from: data))
        case "context_card": return .contextCard(re: r.re, try decoder.decode(ContextCard.self, from: data))
        case "turn_preview": return .turnPreview(re: r.re, try decoder.decode(TurnPreview.self, from: data))
        case "tool_output": return .toolOutput(re: r.re, try decoder.decode(ToolOutput.self, from: data))
        case "upload_progress": return .uploadProgress(re: r.re, try decoder.decode(UploadProgress.self, from: data))
        case "side_chat": return .sideChat(re: r.re, try decoder.decode(SideChatReply.self, from: data))
        case "sub_agent": return .subAgent(re: r.re, try decoder.decode(SubAgentLog.self, from: data))
        case "switch_preview": return .switchPreview(re: r.re, try decoder.decode(SwitchPreview.self, from: data))
        case "rules": return .rules(re: r.re, try decoder.decode(RulesList.self, from: data))
        case "rule_test": return .ruleTest(re: r.re, try decoder.decode(RuleTest.self, from: data))
        case "bots": return .bots(re: r.re, try decoder.decode(BotsList.self, from: data))
        case "bot_check": return .botCheck(re: r.re, try decoder.decode(BotCheckReply.self, from: data))
        case "bot_chat": return .botChat(re: r.re, try decoder.decode(BotChat.self, from: data))
        case "bot_kinds": return .botKinds(re: r.re, try decoder.decode(BotKinds.self, from: data))
        case "pull_requests": return .pullRequests(re: r.re, try decoder.decode(PullList.self, from: data))
        case "pull_requests_changed": return .pullRequestsChanged(try decoder.decode(PullChange.self, from: data))
        case "bot_page": return .botPage(re: r.re, try decoder.decode(BotPage.self, from: data))
        case "connections": return .connections(re: r.re, try decoder.decode(ConnectionsList.self, from: data))
        case "phone_sign_in": return .phoneSignIn(re: r.re, try decoder.decode(PhoneSignInReply.self, from: data))
        case "connection_catalog": return .connectionCatalog(re: r.re, try decoder.decode(ConnectionCatalog.self, from: data))
        case "wake_peers":
            nonisolated struct Can: Decodable { var can: [String]? }
            return .wakePeers(re: r.re, can: try decoder.decode(Can.self, from: data).can ?? [])
        default: return .unknown(r.type)
        }
    }
}

nonisolated extension ServerMessage {
    /// Decodes off the main actor: a long transcript takes a while to read, and the UI keeps going.
    /// A message that doesn't decode is logged and left out; when it answered a request (`re`),
    /// whoever asked hears that the answer couldn't be read, rather than wait for one for ever.
    @concurrent static func decodeInBackground(_ data: Data) async -> ServerMessage? {
        do {
            return try decode(data)
        } catch {
            protocolLog.error("Left out a message from the Mac that didn't decode: \(String(describing: error), privacy: .public)")
            return unreadable(data)
        }
    }

    /// For a reply that didn't decode: an error to the request it answered. Nil for a message
    /// that answered nothing (a push), which is just left out.
    static func unreadable(_ data: Data) -> ServerMessage? {
        nonisolated struct Head: Decodable { var re: String? }
        guard let re = (try? decoder.decode(Head.self, from: data))?.re else { return nil }
        return .error(re: re, code: .unreadable,
                      message: "This \(ThisDevice.noun) couldn't read the answer. Update Trek on this \(ThisDevice.noun) and on your computer.")
    }
}

nonisolated enum ProtocolError: Error {
    case missing(String)
}

// MARK: Phone → server

nonisolated enum AnswerResponse {
    /// `read`: the whole request was there to read (the Mac takes no Allow for Muse's without it).
    case approval(Decision, read: Bool = false)
    case questions([QuestionAnswer])
    case plan(approve: Bool, feedback: String?)
    /// A secret the agent asked for; nil declines. It goes only over an encrypted link
    /// (`HostLink.request`), and is never held for later.
    case secret(SecretValue?)
    /// What was picked or filled in on a server's card, by the server's names; nil closes it.
    case server([String: ServerValue]?)

    var json: [String: Any] {
        switch self {
        case .approval(let d, let read): ["kind": "approval", "decision": d.rawValue, "read": read]
        case .questions(let qa):
            ["kind": "questions", "answers": qa.map { ["question": $0.question, "answer": $0.answer] }]
        case .plan(let approve, let feedback):
            ["kind": "plan", "approve": approve, "feedback": feedback ?? NSNull()]
        case .secret(let value):
            value.map { ["kind": "secret", "value": $0.reveal()] } ?? ["kind": "secret"]
        case .server(let answer):
            answer.map { ["kind": "server", "answer": $0.mapValues(\.json)] } ?? ["kind": "server"]
        }
    }
}

nonisolated enum ClientMessage {
    case pair(code: String, deviceId: String, deviceName: String)
    case hello(deviceId: String, token: String)
    /// `limit`: on a reset, only the last `limit` items (and every pending request).
    case subscribe(threadId: String, afterSeq: Int64?, limit: Int? = nil)
    /// The `limit` items just before item `before` (the Mac caps it at 500).
    case transcriptBefore(threadId: String, before: String, limit: Int)
    /// Undo, retry, fork or rewind a turn, from its `turn_end` item (or, rewinding and forking from
    /// a message, its `user` item). `model`: retry with another model.
    case turnAction(threadId: String, itemId: String, action: TurnAction, model: String? = nil, restoreFiles: Bool = true)
    case unsubscribe(threadId: String)
    /// `files`: upload ids of what went up first (`uploadPart`, feature `uploads`).
    case send(threadId: String, text: String, mode: SendMode?, images: [ImageUpload], files: [String] = [])
    case newThread(projectId: String, agent: String, model: String?, text: String, worktree: Bool,
                   effort: String?, access: Access?, plan: Bool, images: [ImageUpload], files: [String] = [], study: String? = nil, fast: Bool = false)
    case setPrefs(threadId: String, agent: String?, model: String?, effort: String?, access: Access?, plan: Bool?, fast: Bool? = nil)
    case threadAction(threadId: String, action: ThreadAction)
    case answer(threadId: String, requestId: String, response: AnswerResponse)
    case interrupt(threadId: String)
    case markSeen(threadId: String)
    /// A message for the thread is being typed (none of it goes along): its agent can start.
    case typing(threadId: String)
    case usage
    case basecamp(BasecampRange)
    case notes
    case note(id: String)
    case createNote(body: String)
    /// `modified`: the note's `modified` as the phone read it (the Mac refuses if it changed since).
    case saveNote(id: String, body: String, modified: Int64?)
    case deleteNote(id: String)
    case gitStatus(GitTarget)
    case gitDiff(GitTarget, path: String)
    case gitCommit(GitTarget, message: String)
    case gitPush(GitTarget)
    case gitBranches(GitTarget)
    case gitSwitch(GitTarget, branch: String)
    case worktreeMerge(threadId: String)
    /// Without `force` the Mac refuses (`conflict`, saying what) when work would be lost.
    case worktreeRemove(threadId: String, deleteBranch: Bool, force: Bool)
    case commands(threadId: String)
    case settings
    case setSettings(SettingsChange)
    case ping
    /// What the machine is: its name and platform (a Mac that lists `machines` answers).
    case machineInfo
    /// `git clone url folder` there, then the folder a project named `name`.
    case cloneProject(url: String, folder: String, name: String)
    /// Threads whose title or messages match, as the Mac's own search finds them.
    case search(query: String, limit: Int?)
    // Parity with the Mac (Parity.swift); a Mac lists the ones it answers in `features`.
    case useReset(creditId: String)
    /// `text`: the message as shown, so one that went out meanwhile isn't touched.
    case queueAction(threadId: String, index: Int, reset: Bool, text: String, edit: String?)
    /// `waiting`: one of the row's `steers`, by its text, rather than a queued one.
    case queueSend(threadId: String, index: Int, text: String, waiting: Bool = false)
    case attachment(threadId: String, itemId: String, index: Int, maxPx: Int?, long: LongPicture.Part? = nil)
    case backgroundOutput(threadId: String, taskId: String)
    case stopBackground(threadId: String, taskId: String)
    case icon(agent: String?, projectId: String?)
    /// One of a note's pictures (`attachments/…`), fitting `maxPx` a side.
    case noteAsset(noteId: String, path: String, maxPx: Int?, long: LongPicture.Part? = nil)
    /// Keep a photo (a base64 JPEG) with the notes; the Mac answers with its link.
    case addNoteImage(noteId: String, data: String, name: String?)
    /// `length` bytes from `offset` of a file kept with the notes (`attachments/…`), as it is.
    case noteFile(path: String, offset: Int64, length: Int)
    /// Press one of a card's buttons (Merge, Resolve conflicts, Re-run).
    case cardAction(threadId: String, key: String, action: CardAction)
    /// Build this app on the Mac and install it here (`update_phone`), at `version` when it's one
    /// the Mac found but hasn't installed itself.
    case updatePhone(version: String?)
    /// A file the thread names (`media`): an image fitting `maxPx`, or `length` bytes of a video
    /// from `offset`.
    case media(threadId: String, path: String, maxPx: Int?, offset: Int64, length: Int?, long: LongPicture.Part? = nil)
    /// What fills the thread's context window (`context_card`).
    case contextCard(threadId: String)
    /// Which files undoing, retrying or rewinding would put back (`turn_preview`).
    case turnPreview(threadId: String, itemId: String, action: TurnAction)
    /// The whole output of a call whose row has only its end (`tool_output`).
    case toolOutput(threadId: String, callId: String)
    /// What a turn did to `path`, one of the files its `changes` item (`itemId`) lists
    /// (`turn_diff`). Answered with `git_diff`.
    case turnDiff(threadId: String, itemId: String, path: String)
    /// `send` with consultants (`consult`).
    case sendConsult(threadId: String, text: String, mode: SendMode?, images: [ImageUpload], consult: ConsultRequest,
                     files: [String] = [])
    /// A piece of a file sent with a message (`uploads`): base64 `data` from `offset` of a file
    /// `total` bytes long, every piece under the same `uploadId` (a UUID).
    case uploadPart(uploadId: String, name: String, total: Int64, offset: Int64, data: String)
    /// The side chat beside a thread (`side_chat`): without `text` the newest one it has, with
    /// `text` a new one started with that message (and `images`, as `send`'s).
    case sideChat(threadId: String, text: String?, images: [ImageUpload])
    /// What the agent's own sub-agent started by call `callId` has done so far (`sub_agent`).
    case subAgent(threadId: String, callId: String)
    /// Stop it, or send it `text` (`sub_agent_action`).
    case subAgentAction(threadId: String, callId: String, action: SubAgentAction, text: String?)
    // What the Mac's composer and Settings gained (BarsProtocol.swift).
    /// Another agent for the thread, held for its next message (`set_prefs` with `hold`).
    case holdSwitch(threadId: String, agent: String, model: String?)
    /// What the next message would carry to the agent it switches to.
    case switchPreview(threadId: String)
    /// The user's permission rules.
    case rules
    /// Add a rule or remove one (where the Mac lets this phone).
    case ruleAction(RuleChange)
    /// Which rule decides a call, and what happens at each level.
    case ruleTest(kind: RuleKind, text: String)
    /// An approval's "Add rule and allow".
    case alwaysAllow(threadId: String, requestId: String, pattern: String)
    /// Mark one of the folder's changed files viewed, or not.
    case setViewed(GitTarget, path: String, viewed: Bool)
    // Bots and Connections (IntegrationsProtocol.swift).
    /// Every bot, and what Add offers.
    case bots
    case botAction(BotAction)
    /// Check a credential (or, with `checkId` alone, how a check that waits stands).
    case botCheck(platform: String?, secret: String?, endpoint: String?, checkId: String?)
    /// Add the bots a check found, or one made by hand.
    case botAdd(checkId: String, remoteIds: [String], name: String, model: String?, remoteId: String?)
    case botHire(BotHire)
    // Bots as chats (BotChatsProtocol.swift; feature `bot_chats`).
    /// A page of a conversation with a bot on another platform. `conversation` none: its standing
    /// one, else its newest. `before`: the id of the oldest message held.
    case botChat(botId: String, conversation: String? = nil, before: String? = nil, limit: Int? = nil)
    /// Words to a bot. One of Trek's own with a thread takes `send` to that thread instead.
    case botSend(botId: String, conversation: String?, text: String)
    /// Its chat is open and in front. `taken`: the unsent entries this phone has dealt with.
    case botSeen(botId: String, conversation: String?, taken: [String] = [])
    case botPage(botId: String)
    case botKinds
    case botEdit(BotEdit)
    /// The pull requests' page is open, or is looked at again; and it's closed.
    case pullRequests(again: Bool)
    case pullRequestsClose
    /// The Mac's MCP servers.
    case connections
    /// Every listed server to add.
    case connectionCatalog
    case connectionAction(ConnectionAction)
    /// Open `agent`'s own sign-in on the computer (`agent_sign_in`): acked once it's open there.
    case agentSignIn(agent: String)
    /// A connection's sign-in on this device (ConnectionSignIn.swift).
    case phoneSignIn(PhoneSignInStep)
    /// A listed server's logo, a bot's picture, one of Trek's characters (`icon`).
    case integrationIcon(integration: String?, bot: String?, pal: Int?)
    /// This phone's other computers, introduced to one that may be asked to wake them (Wake.swift).
    case wakePeers([WakePeer])
    /// Wake one of those: acked once the packet has gone out.
    case wake(hostId: String)
    /// Somebody here woke this computer to use it: it stays up for them.
    case inUse

    static let appVersion = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "0.1.0"
    /// What this app can do that an older one couldn't, where the Mac has to know: show one of
    /// Muse's requests whole and allow it, so Muse can say it's answered here.
    static let can = ["allow_muse"]
    /// The build (the number of commits it was built from, `install-device.sh`).
    static let appBuild = Bundle.main.infoDictionary?["CFBundleVersion"] as? String

    /// The JSON object for this message; `id` correlates the Mac's reply (`re`).
    func json(id: String?) -> [String: Any] {
        var o: [String: Any]
        switch self {
        case .pair(let code, let deviceId, let deviceName):
            o = ["type": "pair", "protocol": trekProtocolVersion, "code": code, "device_id": deviceId,
                 "device_name": deviceName, "app_version": Self.appVersion, "platform": "ios", "can": Self.can]
        case .hello(let deviceId, let token):
            o = ["type": "hello", "protocol": trekProtocolVersion, "device_id": deviceId, "token": token,
                 "app_version": Self.appVersion, "platform": "ios", "can": Self.can]
        case .subscribe(let threadId, let afterSeq, let limit):
            o = ["type": "subscribe", "thread_id": threadId, "after_seq": afterSeq.map { $0 as Any } ?? NSNull()]
            if let limit { o["limit"] = limit }
        case .transcriptBefore(let threadId, let before, let limit):
            o = ["type": "transcript_before", "thread_id": threadId, "before": before, "limit": limit]
        case .turnAction(let threadId, let itemId, let action, let model, let restoreFiles):
            o = ["type": "turn_action", "thread_id": threadId, "item_id": itemId, "action": action.rawValue]
            if let model { o["model"] = model }
            if action != .fork { o["restore_files"] = restoreFiles }
        case .unsubscribe(let threadId):
            o = ["type": "unsubscribe", "thread_id": threadId]
        case .send(let threadId, let text, let mode, let images, let files):
            o = ["type": "send", "thread_id": threadId, "text": text, "mode": mode?.rawValue ?? NSNull()]
            if !images.isEmpty { o["images"] = images.map(\.json) }
            if !files.isEmpty { o["files"] = files }
        case .newThread(let projectId, let agent, let model, let text, let worktree, let effort, let access, let plan, let images,
                        let files, let study, let fast):
            o = ["type": "new_thread", "project_id": projectId, "agent": agent, "model": model ?? NSNull(),
                 "text": text, "worktree": worktree]
            if let effort { o["effort"] = effort }
            if let access { o["access"] = access.rawValue }
            if plan { o["plan"] = true }
            if !images.isEmpty { o["images"] = images.map(\.json) }
            if !files.isEmpty { o["files"] = files }
            if let study { o["study"] = study }
            if fast { o["fast"] = true }
        case .uploadPart(let uploadId, let name, let total, let offset, let data):
            o = ["type": "upload_part", "upload_id": uploadId, "name": name, "total": total, "offset": offset, "data": data]
        case .sideChat(let threadId, let text, let images):
            o = ["type": "side_chat", "thread_id": threadId]
            if let text { o["text"] = text }
            if !images.isEmpty { o["images"] = images.map(\.json) }
        case .subAgent(let threadId, let callId):
            o = ["type": "sub_agent", "thread_id": threadId, "call_id": callId]
        case .subAgentAction(let threadId, let callId, let action, let text):
            o = ["type": "sub_agent_action", "thread_id": threadId, "call_id": callId, "action": action.rawValue]
            if let text { o["text"] = text }
        case .setPrefs(let threadId, let agent, let model, let effort, let access, let plan, let fast):
            o = ["type": "set_prefs", "thread_id": threadId]
            if let agent { o["agent"] = agent }
            if let model { o["model"] = model }
            if let effort { o["effort"] = effort }
            if let access { o["access"] = access.rawValue }
            if let plan { o["plan"] = plan }
            if let fast { o["fast"] = fast }
        case .threadAction(let threadId, let action):
            o = ["type": "thread_action", "thread_id": threadId, "action": action.json]
        case .answer(let threadId, let requestId, let response):
            o = ["type": "answer", "thread_id": threadId, "request_id": requestId, "response": response.json]
        case .interrupt(let threadId):
            o = ["type": "interrupt", "thread_id": threadId]
        case .markSeen(let threadId):
            o = ["type": "mark_seen", "thread_id": threadId]
        case .typing(let threadId):
            o = ["type": "typing", "thread_id": threadId]
        case .usage:
            o = ["type": "usage"]
        case .basecamp(let range):
            o = ["type": "basecamp", "range": range.rawValue]
        case .notes:
            o = ["type": "notes"]
        case .note(let id):
            o = ["type": "note", "note_id": id]
        case .createNote(let body):
            o = ["type": "create_note", "body": body]
        case .saveNote(let id, let body, let modified):
            o = ["type": "save_note", "note_id": id, "body": body]
            if let modified { o["modified"] = modified }
        case .deleteNote(let id):
            o = ["type": "delete_note", "note_id": id]
        case .gitStatus(let target):
            o = target.json.merging(["type": "git_status"]) { $1 }
        case .gitDiff(let target, let path):
            o = target.json.merging(["type": "git_diff", "path": path]) { $1 }
        case .turnDiff(let threadId, let itemId, let path):
            o = ["type": "turn_diff", "thread_id": threadId, "item_id": itemId, "path": path]
        case .toolOutput(let threadId, let callId):
            o = ["type": "tool_output", "thread_id": threadId, "call_id": callId]
        case .gitCommit(let target, let message):
            o = target.json.merging(["type": "git_commit", "message": message]) { $1 }
        case .gitPush(let target):
            o = target.json.merging(["type": "git_push"]) { $1 }
        case .gitBranches(let target):
            o = target.json.merging(["type": "git_branches"]) { $1 }
        case .gitSwitch(let target, let branch):
            o = target.json.merging(["type": "git_switch", "branch": branch]) { $1 }
        case .worktreeMerge(let threadId):
            o = ["type": "worktree_merge", "thread_id": threadId]
        case .worktreeRemove(let threadId, let deleteBranch, let force):
            o = ["type": "worktree_remove", "thread_id": threadId]
            if deleteBranch { o["delete_branch"] = true }
            if force { o["force"] = true }
        case .commands(let threadId):
            o = ["type": "commands", "thread_id": threadId]
        case .settings:
            o = ["type": "settings"]
        case .setSettings(let change):
            o = change.json.merging(["type": "set_settings"]) { $1 }
        case .ping:
            o = ["type": "ping"]
        case .machineInfo:
            o = ["type": "machine_info"]
        case .cloneProject(let url, let folder, let name):
            o = ["type": "clone_project", "url": url, "folder": folder, "name": name]
        case .search(let query, let limit):
            o = ["type": "search", "query": query]
            if let limit { o["limit"] = limit }
        case .updatePhone(let version):
            o = ["type": "update_phone"]
            if let version { o["version"] = version }
        case .useReset, .queueAction, .queueSend, .attachment, .backgroundOutput, .stopBackground, .icon, .noteAsset, .addNoteImage, .noteFile,
             .cardAction:
            o = parityJSON
        case .media, .contextCard, .turnPreview, .sendConsult:
            o = transcriptParityJSON
        case .holdSwitch, .switchPreview, .rules, .ruleAction, .ruleTest, .alwaysAllow, .setViewed:
            o = barsJSON
        case .agentSignIn(let agent):
            o = ["type": "agent_sign_in", "agent": agent]
        case .bots, .botAction, .botCheck, .botAdd, .botHire, .connections, .connectionCatalog, .connectionAction,
             .phoneSignIn, .integrationIcon:
            o = integrationsJSON
        case .botChat, .botSend, .botSeen, .botPage, .botKinds, .botEdit:
            o = botChatsJSON
        case .pullRequests, .pullRequestsClose:
            o = pullRequestsJSON
        case .wakePeers(let peers):
            o = ["type": "wake_peers", "peers": peers.map(\.json)]
        case .wake(let hostId):
            o = ["type": "wake", "host_id": hostId]
        case .inUse:
            o = ["type": "in_use"]
        }
        if let id { o["id"] = id }
        return o
    }

    func encoded(id: String?) throws -> Data {
        try JSONSerialization.data(withJSONObject: json(id: id), options: [.sortedKeys])
    }
}

/// A machine's answer to `machine_info`.
nonisolated struct MachineInfo: Codable, Sendable, Equatable {
    var name: String
    /// "macos", "windows", "linux".
    var platform: String
}
