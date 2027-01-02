import Foundation

// What the phone asks the Mac for beyond threads and transcripts: usage, Basecamp, notes, git,
// slash commands and settings. Mirrors crates/trek-remote/src/protocol.rs (docs/MOBILE.md); the
// replies are decoded whole from their message (snake_case keys, the coder converts).

// MARK: Usage

/// Plan usage, as the Mac's Usage popover shows it.
nonisolated struct Usage: Codable, Hashable {
    /// Agents that reported their plan, in the Mac's agent order.
    var providers: [ProviderUsage] = []
    /// The Mac was still asking an agent when it answered: ask again shortly for the rest.
    var loading: Bool? = nil
    /// The providers are the Mac's Usage card's: picked there by the user (true) or by Trek.
    var picked: Bool? = nil
}

nonisolated struct ProviderUsage: Codable, Hashable, Identifiable {
    var agent: AgentRef
    /// "Claude Max", "ChatGPT Plus".
    var plan: String? = nil
    /// 5-hour, weekly and per-model windows. Empty: the plan has none.
    var limits: [UsageLimit] = []
    /// Something the plan reports besides its limits (Devin's on-demand balance).
    var note: String? = nil
    var error: String? = nil
    /// It said it has no plan limits.
    var noLimits: Bool? = nil
    /// When the oldest of its limits was read (ms), where that is worth saying.
    var asOf: Int64? = nil
    /// With no limits to show: "Today in Trek: 12K tokens".
    var today: String? = nil
    /// Resets Codex granted and the user hasn't spent.
    var resets: [ResetCredit]? = nil
    /// What the agent's own login is called beside its other accounts ("Default").
    var account: String? = nil
    /// Its other accounts (`usage_accounts`), in the computer's order.
    var accounts: [ProviderAccount]? = nil
    var id: String { agent.key }

    /// The limit closest to running out.
    var tightest: UsageLimit? { limits.max { $0.percent < $1.percent } }

    /// "79% left · 5-hour limit", for a line under the agent's name.
    var summary: String? {
        guard let t = tightest else { return nil }
        return "\(Int(max(0, 100 - t.percent).rounded()))% left · \(t.label)"
    }
}

/// One of an agent's accounts beside its own login: what the user calls it, and its plan.
nonisolated struct ProviderAccount: Codable, Hashable {
    var label: String
    var plan: String? = nil
    var limits: [UsageLimit] = []
    var note: String? = nil
    var error: String? = nil
    /// Said only when it's so: an account that says nothing hasn't been read yet.
    var noLimits: Bool? = nil
    var asOf: Int64? = nil

    /// It has something to show.
    var read: Bool { noLimits == true || !limits.isEmpty || note != nil || error != nil }
}

extension Usage {
    /// The most used of any limit shown, 0–100.
    var peak: Double { providers.flatMap(\.limits).map(\.percent).max() ?? 0 }
}

nonisolated struct UsageLimit: Codable, Hashable, Identifiable {
    /// "5-hour limit", "Weekly limit", "Weekly · Opus".
    var label: String
    /// 0–100 used.
    var percent: Double
    var resetsAt: Int64? = nil
    /// "5h", "7d".
    var window: String? = nil
    /// When this one was read (ms), where that is well before the others. An older computer doesn't say.
    var asOf: Int64? = nil
    var id: String { label }

    /// How far through its window it is at `now` (0 to 1): where its use would stand at an even
    /// pace, so a bar past this is running ahead. Nil without a reset ahead or a window to go by.
    func pace(now: Int64) -> Double? {
        guard let resetsAt, let length = Self.length(window) else { return nil }
        let left = resetsAt - now
        guard left > 0, left <= length else { return nil }
        return 1 - Double(left) / Double(length)
    }

    /// The window to show beside the label, where it adds something: nil where the label says it
    /// already ("5-hour limit" beside "5h", "Weekly · Opus" beside "7d"), so nothing is said twice.
    var chip: String? {
        let words = label.lowercased()
        // "5-hour" isn't said by "15-hour limit".
        func says(_ forms: String...) -> Bool {
            forms.contains { form in
                words.ranges(of: form).contains { hit in
                    guard form.first?.isNumber == true, hit.lowerBound > words.startIndex else { return true }
                    return !words[words.index(before: hit.lowerBound)].isNumber
                }
            }
        }
        guard let window, let unit = window.last, let n = Int(window.dropLast()), n > 0 else {
            // One it can't read is shown as sent, unless it is a word of the name.
            return window.flatMap { $0.isEmpty || says($0.lowercased()) ? nil : $0 }
        }
        let said = switch (unit, n) {
        case ("h", 24), ("d", 1): says("daily", "24-hour", "24 hour", "1-day", "per day")
        case ("d", 7): says("week", "7-day", "7 day")
        case ("d", 28...31): says("month", "\(n)-day", "\(n) day")
        case ("h", _): says("\(n)-hour", "\(n) hour", "\(n)h")
        case ("d", _): says("\(n)-day", "\(n) day", "\(n)d")
        case ("m", _): says("\(n)-minute", "\(n) minute", "\(n)m")
        default: false
        }
        return said ? nil : window
    }

    /// Which of a plan's limits, in order, have a reset to say that the limit right above them
    /// didn't: two that reset within a minute of each other ("Weekly limit", "Weekly · Opus")
    /// say it once. Only the one right above: a line further up reads as that limit's alone.
    static func freshResets(_ limits: [UsageLimit]) -> [Bool] {
        limits.indices.map { i in
            guard let at = limits[i].resetsAt else { return false }
            guard i > 0, let above = limits[i - 1].resetsAt else { return true }
            return abs(at - above) >= 60_000
        }
    }

    /// "5h", "7d" or "90m", in milliseconds.
    static func length(_ window: String?) -> Int64? {
        guard let window, let unit = window.last, let n = Int64(window.dropLast()), n > 0, n < 100_000 else { return nil }
        switch unit {
        case "m": return n * 60_000
        case "h": return n * 3_600_000
        case "d": return n * 86_400_000
        default: return nil
        }
    }
}

// MARK: Basecamp

nonisolated enum BasecampRange: String, LenientEnum, CaseIterable, Identifiable {
    case today, week, all
    static var fallback: BasecampRange { .today }
    var id: String { rawValue }
    /// As the Mac's segmented control says it.
    var label: String {
        switch self {
        case .today: "Today"
        case .week: "This week"
        case .all: "All time"
        }
    }
}

/// The Basecamp recap, worded as the Mac words it.
nonisolated struct Basecamp: Codable, Hashable {
    var range: BasecampRange
    /// "Good evening, Monday 5 October", "Good evening — on the trail since 3 June".
    var greeting: String
    /// "Today's trek".
    var title: String
    var updatedAt: Int64
    /// "Ready for review": what needs the user first, then finished threads not looked at yet.
    var review: [ReviewRow] = []
    /// Nothing on the trail in the range: show `invitation` (and a New thread button).
    var empty: Bool? = nil
    var invitation: String? = nil
    /// The recap in sentences: text, numbers in bold, project and model badges.
    var narrative: [RecapSpan] = []
    var summary: RecapSummary? = nil
    var profile: ElevationProfile? = nil
    var tiles: [StatTile] = []
    /// What the Mac's Basecamp shows now (`basecamp_v2`; none when nothing happened in the
    /// range): the totals, turns over time, and the range by project and by model.
    var totals: BasecampTotals? = nil
    var chart: BasecampChart? = nil
    var projects: [BasecampRow]? = nil
    var models: [BasecampRow]? = nil
    /// "Waited on you" (`basecamp_waits`): nil when nobody asked anything in the range.
    var waits: BasecampWaits? = nil
}

/// How long agents waited for the user's answers. The times are in the computer's words ("4m").
nonisolated struct BasecampWaits: Codable, Hashable {
    var asks: Int
    var median: String
    var average: String
    var longest: String
    /// The threads that waited, longest in all first.
    var threads: [WaitedThread] = []
    /// How many more there are than the computer sends.
    var more: Int? = nil
}

nonisolated struct WaitedThread: Codable, Hashable, Identifiable {
    var threadId: String
    var title: String
    var agent: AgentRef
    var project: ProjectRef? = nil
    /// A sub-agent's thread.
    var subAgent: Bool? = nil
    /// In all, and its longest wait.
    var waited: String
    var longest: String
    var id: String { threadId }
}

/// The range's totals: figures, and the words the Mac shows for them.
nonisolated struct BasecampTotals: Codable, Hashable {
    var threads: Int
    var turns: Int
    var tokens: Int64
    /// "182K".
    var tokensLabel: String
    /// "$1.28", "—" when none of it has a price.
    var cost: String
    var failed: Int? = nil
    var agentSecs: Int
    /// "<1m", "42m", "1h 2m".
    var agentTime: String
}

/// Turns over the range: hours for today, days for the week, days or weeks for all time.
nonisolated struct BasecampChart: Codable, Hashable {
    /// What a bar covers: "hour", "day", "week", "4 weeks".
    var step: String
    var bars: [BasecampBar]
    var ticks: [BasecampTick] = []
    var turns: Int
    /// "18 turns".
    var total: String
}

nonisolated struct BasecampBar: Codable, Hashable {
    /// "2 PM–3 PM", "Tue, Oct 7", "Week of Oct 6".
    var label: String
    var turns: Int
    var tokens: Int64? = nil
    /// What the Mac says over it when it's hovered: "2 PM–3 PM · 4 turns · 12K tokens".
    var line: String
}

nonisolated struct BasecampTick: Codable, Hashable {
    /// The bar it sits under.
    var bar: Int
    var label: String
}

/// A row of the tables by project and by model.
nonisolated struct BasecampRow: Codable, Hashable, Identifiable {
    /// The project's name ("No project"), or the model's.
    var label: String
    var project: ProjectRef? = nil
    var agent: AgentRef? = nil
    var threads: Int
    var turns: Int
    var tokens: Int64
    /// "182K".
    var tokensLabel: String
    /// "$1.28", "—".
    var cost: String
    var failed: Int? = nil
    var id: String { (agent?.key ?? project?.id ?? "") + "\u{0}" + label }
}

nonisolated enum ReviewStatus: String, LenientEnum {
    case needsYou = "needs_you", failed, paused, done
    static var fallback: ReviewStatus { .done }
}

extension Basecamp {
    /// The rows Basecamp lists as waiting, from what was read of a computer. One that sends one
    /// list for every range (`together`) has it right in its newest read, whichever range that
    /// was; an older one in the range's own. Basecamp's page and the count beside "Basecamp"
    /// both read this, so they can't say different things.
    nonisolated static func waiting(in read: [BasecampRange: Basecamp], range: BasecampRange, together: Bool) -> [ReviewRow] {
        let from = together ? read.values.max { $0.updatedAt < $1.updatedAt } : read[range]
        return from?.review ?? []
    }

    /// The number beside "Basecamp" in an iPad's sidebar: how many of its waiting `rows` need the
    /// person, which is what the page counts under "Needs you" (what only waits for a review isn't
    /// counted: 11 beside the page's 10 read as a mistake). None while Basecamp is the open page:
    /// the page says it, and the sidebar's own "Needs you" line beside it. A computer from before
    /// the two lists doesn't say which rows need the person: there the row's own state does.
    nonisolated static func beside(_ rows: [ReviewRow], open: Bool) -> Int {
        open ? 0 : rows.count { $0.needsYou ?? ($0.status == .needsYou) }
    }
}

nonisolated struct ReviewRow: Codable, Hashable, Identifiable {
    var threadId: String
    var title: String
    var status: ReviewStatus
    /// "Approval", "Question", "Plan to review", "Paused until 3 PM", "Failed"; nil when done.
    var label: String? = nil
    var agent: AgentRef
    var project: ProjectRef? = nil
    var additions: Int = 0
    var deletions: Int = 0
    var updatedAt: Int64
    var unseen: Bool? = nil
    /// Listed under "Needs you" (a request, a failure, a sub-agent waiting), else under "Needs
    /// review" (`basecamp_v2`).
    var needsYou: Bool? = nil
    var id: String { threadId }
}

/// A piece of the recap's sentences.
nonisolated struct RecapSpan: Codable, Hashable {
    /// `text`, `strong` (a number worth reading first), `project` (drawn as its badge), `model`
    /// (with its agent's logo).
    var kind: String
    var text: String
    var project: ProjectRef? = nil
    var agent: AgentRef? = nil
}

nonisolated struct RecapSummary: Codable, Hashable {
    var prompts: Int
    var threads: Int
    var turns: Int
    var agentSecs: Int
    /// "1h 2m", "under a minute".
    var agentTime: String
    var tokens: Int64
    var failed: Int? = nil
    var topProject: ProjectShare? = nil
    var bestModel: ModelShare? = nil
}

nonisolated struct ProjectShare: Codable, Hashable {
    var project: ProjectRef
    var prompts: Int
    var tokens: Int64? = nil
}

nonisolated struct ModelShare: Codable, Hashable {
    var agent: AgentRef
    /// "Claude Opus 5.5".
    var label: String
    var tokens: Int64? = nil
    var turns: Int? = nil
    /// Its share of the reported tokens, in percent.
    var share: Int? = nil
}

/// The elevation profile: activity drawn as a mountain, the summit flagged, the hiker at "now".
nonisolated struct ElevationProfile: Codable, Hashable {
    var buckets: [ProfileBucket]
    var summit: Int? = nil
    /// The stretch "now" is in, while the range is current.
    var now: Int? = nil
    /// Where "now" is across the range, 0–1.
    var nowAt: Double? = nil
    /// "Peak at 2 PM", "No activity yet".
    var line: String
    /// "18 prompts".
    var total: String
    var ticks: [Tick] = []
}

nonisolated struct ProfileBucket: Codable, Hashable {
    /// Height: agent minutes when turns were timed, else prompts.
    var value: Double
    /// "2–3 PM", "Tue 3–6 PM", "Sep 14".
    var label: String
    /// What the Mac says over it when it's hovered: "2–3 PM · 4 prompts · 12m of agent time".
    var line: String
    var prompts: Int? = nil
    var agentSecs: Int? = nil
    var tokens: Int64? = nil
}

nonisolated struct Tick: Codable, Hashable {
    /// 0–1 across the profile.
    var at: Double
    var label: String
}

nonisolated enum TileKind: String, LenientEnum {
    case bestModel = "best_model", workedMostOn = "worked_most_on", tokens, agentTime = "agent_time", planLeft = "plan_left"
    case unknown
    static var fallback: TileKind { .unknown }
}

/// A stat tile: a quiet label, the figure, a note under it.
nonisolated struct StatTile: Codable, Hashable, Identifiable {
    var kind: TileKind
    var label: String
    var figure: String
    var note: String
    /// The logo beside the figure (best model, plan left).
    var agent: AgentRef? = nil
    /// The badge beside the figure (worked most on).
    var project: ProjectRef? = nil
    /// Tokens used so far through the range, 0–1 a stretch (tokens).
    var sparkline: [Double]? = nil
    /// How much is left, 0–100 (plan left).
    var percent: Double? = nil
    var resetsAt: Int64? = nil
    var id: String { label }
}

// MARK: Notes

nonisolated struct NoteSummary: Codable, Hashable, Identifiable {
    var id: String
    /// The first line with words in it, without markdown; "Untitled".
    var title: String
    /// The text after the title, on one line.
    var preview: String
    /// Last changed (ms).
    var modified: Int64
}

/// A note, whole: markdown (colour and highlights are inline `<span style="color: …">` and
/// `<mark>`).
nonisolated struct Note: Codable, Hashable, Identifiable {
    var id: String
    var title: String
    var body: String
    /// Pass it back when saving: if the note changed on the Mac since, the Mac refuses.
    var modified: Int64
}

// MARK: Git

/// Whose folder a git request is about: a thread's (its worktree, for one in a worktree), or a
/// project's.
nonisolated enum GitTarget: Hashable {
    case thread(String)
    case project(String)
    var json: [String: Any] {
        switch self {
        case .thread(let id): ["thread_id": id]
        case .project(let id): ["project_id": id]
        }
    }

    /// The id it carries, qualified or not.
    var id: String {
        switch self {
        case .thread(let id), .project(let id): id
        }
    }

    /// Whether the thread or project named is `link`'s.
    @MainActor func owned(by link: HostLink) -> Bool { link.owns(id) }
}

/// Why a target's git couldn't be read, in the Mac's words.
nonisolated struct GitUnavailable: Hashable {
    var text: String
    /// The Mac refused the request itself ("This thread has no folder of its own"): asking again
    /// won't change it, so the thread's Git button goes.
    var refused: Bool
}

/// A folder's git status, as the Mac's Git panel shows it. For a worktree thread: its changes
/// against its base (its commits and what isn't committed yet).
nonisolated struct GitStatus: Codable, Hashable {
    var isRepo: Bool? = nil
    var branch: String? = nil
    var defaultBranch: String? = nil
    /// Against the upstream, or for a worktree, against its base.
    var ahead: Int? = nil
    var behind: Int? = nil
    var hasUpstream: Bool? = nil
    var files: [ChangedFile] = []
    var worktree: WorktreeStatus? = nil
    /// Another branch can be checked out now; else `switchBlocked` says why.
    var canSwitch: Bool? = nil
    var switchBlocked: String? = nil
    /// Of `files`, the paths marked viewed in review that haven't changed since (`diff_viewed`).
    var viewed: [String]? = nil
}

nonisolated struct WorktreeStatus: Codable, Hashable {
    var branch: String
    var base: String
    var uncommitted: Int? = nil
    var unpushed: Int? = nil
    /// Why it can't be merged into its base now; nil: it can.
    var mergeBlocked: String? = nil
    /// Commits its base doesn't have (lost with the branch, if it's deleted).
    var unmerged: Int? = nil
    var missing: Bool? = nil
}

nonisolated struct GitDiff: Codable, Hashable {
    var path: String
    /// Unified diff (an untracked file: all its lines, `+`).
    var diff: String
    var truncated: Bool? = nil
}

nonisolated struct GitBranches: Codable, Hashable {
    var current: String? = nil
    var defaultBranch: String? = nil
    /// Local branches, most recently committed first.
    var branches: [String] = []
}

// MARK: Commands

nonisolated enum CommandKind: String, LenientEnum {
    case command, skill, agent
    static var fallback: CommandKind { .command }
}

/// A slash command, as the Mac composer's `/` picker lists it.
nonisolated struct CommandInfo: Codable, Hashable, Identifiable {
    /// Without the slash: "permissions full", "compact".
    var name: String
    var description: String
    var kind: CommandKind
    /// One of Trek's own (the Mac answers it, not the agent).
    var trek: Bool? = nil
    var id: String { name }
}

// MARK: Settings

nonisolated enum NotifyMode: String, LenientEnum, CaseIterable, Identifiable {
    case off, banner, sound, bannerAndSound = "banner_and_sound"
    static var fallback: NotifyMode { .bannerAndSound }
    var id: String { rawValue }
    var label: String {
        switch self {
        case .off: "Off"
        case .banner: "Banner"
        case .sound: "Sound"
        case .bannerAndSound: "Banner and sound"
        }
    }
}

nonisolated enum PushWhen: String, LenientEnum, CaseIterable, Identifiable {
    case away, always
    static var fallback: PushWhen { .away }
    var id: String { rawValue }
    var label: String { self == .away ? "When I'm away" : "Always" }
}

nonisolated enum MacTheme: String, LenientEnum, CaseIterable, Identifiable {
    case system, night, paper
    static var fallback: MacTheme { .system }
    var id: String { rawValue }
    var label: String {
        switch self {
        case .system: "Match macOS"
        case .night: "Night"
        case .paper: "Paper"
        }
    }
}

/// The Mac's settings the phone may see and change.
nonisolated struct MacSettings: Codable, Hashable {
    /// New threads' agent, model (nil: the agent's default), effort and access.
    var defaultAgent: String
    var defaultModel: String? = nil
    var defaultEffort: String
    var defaultAccess: Access
    /// What a message to a working thread does.
    var followUp: SendMode
    /// The Mac's own notifications.
    var notifications: NotifyMode
    var push: PushSettings
    /// Settle finished threads after this many idle days (0: never).
    var autoSettleDays: Int
    var theme: MacTheme
    /// Full access is unlocked on the Mac (only the Mac changes that).
    var fullAccess: Bool? = nil
    /// The Mac lets this phone allow a request for the rest of a session (only the Mac changes
    /// that). Nil from a Mac that doesn't say: it takes them.
    var sessionApprovals: Bool? = nil
    /// At launch the Mac resumes by itself the threads a quit or crash cut off. Nil from a Mac
    /// before the setting: not shown.
    var resumeInterrupted: Bool? = nil
    /// At a usage limit a thread carries on by itself on another account of its agent.
    var continueOnOtherAccount: Bool? = nil
    /// The Mac lets this phone write permission rules (only the Mac changes that). Nil from a
    /// Mac before `rules`.
    var phoneRules: Bool? = nil
    /// The projects (by bare id) whose failing checks go back to their threads by themselves.
    /// Nil from a Mac before `failed_checks`.
    var sendFailedChecks: [String]? = nil
    /// The computer stays awake while it's plugged in. Nil from one before `stay_reachable`.
    var stayReachable: Bool? = nil
    /// It's on, and the computer doesn't let Trek keep it awake.
    var stayRefused: Bool? = nil
    /// New threads start with what was last selected, not with the default above. Nil from a
    /// computer before `last_selected`.
    var lastSelected: Bool? = nil
}

/// Notifications on the phone through ntfy.
nonisolated struct PushSettings: Codable, Hashable {
    var enabled: Bool
    var when: PushWhen
    /// "https://ntfy.sh", or the user's own server.
    var server: String
    /// The topic (empty until push is first on). Anyone who has it can read the notes.
    var topic: String
    /// The topic on the web, `https://ntfy.sh/<topic>` (ntfy's web app).
    var topicUrl: String? = nil
    /// `ntfy://<host>/<topic>`: ntfy's subscribe link. ntfy documents it for Android only; its iOS
    /// app registers no URL scheme, so on an iPhone offer "Copy topic" and have the user add it
    /// in ntfy (+, paste the topic; another server under "Use another server").
    var subscribeUrl: String? = nil
}

/// What to change in the Mac's settings; nil leaves it as it is.
nonisolated struct SettingsChange: Hashable {
    var defaultAgent: String? = nil
    /// "" goes back to the agent's default.
    var defaultModel: String? = nil
    var defaultEffort: String? = nil
    var defaultAccess: Access? = nil
    var followUp: SendMode? = nil
    var notifications: NotifyMode? = nil
    var push: Bool? = nil
    var pushWhen: PushWhen? = nil
    var pushServer: String? = nil
    /// Make a new random topic (the old one stops getting notes).
    var newPushTopic = false
    /// Send a test notification, once the rest is changed.
    var pushTest = false
    var autoSettleDays: Int? = nil
    var theme: MacTheme? = nil
    var resumeInterrupted: Bool? = nil
    var continueOnOtherAccount: Bool? = nil
    /// A project's sending failing checks by itself (its bare id, as the Mac knows it).
    var sendFailedChecks: ProjectSwitch? = nil
    var stayReachable: Bool? = nil
    /// Sent alone: with a default of its own the computer refuses it.
    var lastSelected: Bool? = nil

    var json: [String: Any] {
        var o: [String: Any] = [:]
        if let defaultAgent { o["default_agent"] = defaultAgent }
        if let defaultModel { o["default_model"] = defaultModel }
        if let defaultEffort { o["default_effort"] = defaultEffort }
        if let defaultAccess { o["default_access"] = defaultAccess.rawValue }
        if let followUp { o["follow_up"] = followUp.rawValue }
        if let notifications { o["notifications"] = notifications.rawValue }
        if let push { o["push"] = push }
        if let pushWhen { o["push_when"] = pushWhen.rawValue }
        if let pushServer { o["push_server"] = pushServer }
        if newPushTopic { o["new_push_topic"] = true }
        if pushTest { o["push_test"] = true }
        if let autoSettleDays { o["auto_settle_days"] = autoSettleDays }
        if let theme { o["theme"] = theme.rawValue }
        if let resumeInterrupted { o["resume_interrupted"] = resumeInterrupted }
        if let continueOnOtherAccount { o["continue_on_other_account"] = continueOnOtherAccount }
        if let sendFailedChecks { o["send_failed_checks"] = sendFailedChecks.json }
        if let stayReachable { o["stay_reachable"] = stayReachable }
        if let lastSelected { o["last_selected"] = lastSelected }
        return o
    }

    /// The settings with this change made (for showing it before the Mac answers).
    func applied(to s: MacSettings) -> MacSettings {
        var s = s
        if let defaultAgent, defaultAgent != s.defaultAgent { s.defaultAgent = defaultAgent; s.defaultModel = nil }
        if let defaultModel { s.defaultModel = defaultModel.isEmpty ? nil : defaultModel }
        if let defaultEffort { s.defaultEffort = defaultEffort }
        if let defaultAccess { s.defaultAccess = defaultAccess }
        if let followUp { s.followUp = followUp }
        if let notifications { s.notifications = notifications }
        if let push { s.push.enabled = push }
        if let pushWhen { s.push.when = pushWhen }
        if let pushServer { s.push.server = pushServer }
        if let autoSettleDays { s.autoSettleDays = autoSettleDays }
        if let theme { s.theme = theme }
        if let resumeInterrupted { s.resumeInterrupted = resumeInterrupted }
        if let continueOnOtherAccount { s.continueOnOtherAccount = continueOnOtherAccount }
        if let p = sendFailedChecks, var on = s.sendFailedChecks {
            on.removeAll { $0 == p.projectId }
            if p.on { on.append(p.projectId) }
            s.sendFailedChecks = on
        }
        if let stayReachable {
            s.stayReachable = stayReachable
            // Whether the computer lets it is for its answer to say.
            s.stayRefused = nil
        }
        // A default picked here is what new threads start with again.
        if s.lastSelected != nil {
            if defaultAgent != nil || defaultModel != nil || defaultEffort != nil { s.lastSelected = false }
            if let lastSelected { s.lastSelected = lastSelected }
        }
        return s
    }
}

// MARK: Acks that ask for something

/// A screen the phone should open, as an ack asks (`/new` sent to a thread).
nonisolated struct OpenScreen: Codable, Hashable {
    /// `new_thread`.
    var screen: String
    var projectId: String? = nil
}
