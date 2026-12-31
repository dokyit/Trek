import Foundation

/// What the demo Mac says about everything besides threads: usage, Basecamp, notes, git, slash
/// commands and settings. Realistic, made up, the same shapes a real Mac sends.
enum DemoMac {
    static var now: Int64 { Int64(Date().timeIntervalSince1970 * 1000) }
    static let claude = AgentRef(key: "claude-code", name: "Claude Code", logo: "claude-code")
    static let codex = AgentRef(key: "codex", name: "Codex", logo: "codex")

    /// The newest Trek the demo Mac knows of: `-TrekDemoRelease 0.4.28` (or "newer": a step past
    /// this app) is a release its updater found, with a line of notes, so the update offer shows;
    /// else the version it runs.
    static func release(running: String) -> TrekRelease {
        guard var version = UserDefaults.standard.string(forKey: "TrekDemoRelease") else { return TrekRelease(version: running) }
        if version == "newer" {
            var parts = ClientMessage.appVersion.split(separator: ".").map { Int($0) ?? 0 }
            parts[parts.count - 1] += 1
            version = parts.map(String.init).joined(separator: ".")
        }
        return TrekRelease(version: version, note: "Update the iPhone app from the iPhone: the Mac builds and installs it when you tap Update now.")
    }

    /// How the demo Mac looks: `-TrekDemoMacTheme journal` puts one of Trek's themes on it (the
    /// art it comes with too), `-TrekDemoMacArt builtin:ascii/braille` art of its own; else
    /// Trek's own look and no art, as a new Mac.
    static var look: MacLook {
        let defaults = UserDefaults.standard
        let theme = defaults.string(forKey: "TrekDemoMacTheme").flatMap(Look.builtIn) ?? .trek
        let piece = (defaults.string(forKey: "TrekDemoMacArt") ?? theme.art).flatMap(ArtPiece.named)
        let art = piece.map { ArtChoice(piece: $0, placement: $0.collection.placement ?? .newThread, dim: 0) }
        return MacLook(theme, art: art)
    }

    // MARK: Thread details

    /// The details a Mac row carries, for the seeded threads (context, cost, sub-agents…).
    static func details(_ t: inout ThreadSummary) {
        let plan = Cost(label: "≈ $1.84 at API prices", billing: .plan, plan: "Claude Max", detail: "Included in your Claude Max plan",
                        cached: "92% cached",
                        cachedDetail: "157K of 171K prompt tokens came from the prompt cache, cheaper and faster than sending them again.")
        let metered = Cost(label: "$0.41", billing: .metered, detail: "Billed per token by your API provider")
        t.effortLabel = Effort.label(t.effort ?? "high")
        t.git = GitSummary(changed: 0, ahead: 0, behind: 0, defaultBranch: "main")
        if t.worktree { t.base = "main" }
        switch t.id {
        case "t-inbox":
            t.context = ContextUse(used: 171_000, window: 200_000, percent: 86)
            t.cost = plan
            t.subAgents = [
                SubAgent(agent: codex, model: "Sol", title: "Review the inbox section rules", state: .running, since: now - 95_000,
                         threadId: "t-inbox-review"),
                SubAgent(agent: claude, title: "Find every place that reads snoozed_until", state: .running, since: now - 40_000,
                         callId: "toolu-scout"),
                SubAgent(agent: AgentRef(key: "acp:devin", name: "Devin", logo: "devin"), model: "SWE-2",
                         title: "Write the migration for settled_at", state: .running, since: now - 25_000),
                SubAgent(agent: claude, title: "Check the sidebar's empty state copy", state: .done, since: now - 300_000,
                         callId: "toolu-copy"),
            ]
            t.background = ["cargo watch -x 'test -p trek-core'"]
            t.backgroundTasks = [BackgroundTask(id: "bg-watch", kind: .shell, title: "cargo watch -x 'test -p trek-core'",
                                                line: "test result: ok. 214 passed; 0 failed", since: now - 18 * 60_000,
                                                readable: true, stoppable: true)]
            t.queued = [QueuedMessage(text: "Once the tests pass, write a short note in CHANGELOG.md under Unreleased."),
                        QueuedMessage(text: "Leave the release script as it is.", from: "Plan the release")]
            t.git = GitSummary(changed: 3, ahead: 2, behind: 0, defaultBranch: "main")
        case "t-flaky":
            t.context = ContextUse(used: 61_200, window: 200_000, percent: 31)
            t.cost = plan
            t.git = GitSummary(changed: 2, ahead: 1, behind: 0, defaultBranch: "main")
        case "t-parity":
            // Work on a branch with no PR yet: the composer offers Create PR.
            t.context = ContextUse(used: 132_000, window: 200_000, percent: 66)
            t.cost = plan
            t.git = GitSummary(changed: 2, ahead: 3, behind: 0, defaultBranch: "main")
            // Another thread works in the same folder: the composer says so.
            t.sharesFolder = true
        case "t-limit":
            t.context = ContextUse(used: 88_000, window: 200_000, percent: 44)
            t.cost = plan
        case "t-ratelimit":
            t.context = ContextUse(used: 22_400, window: 272_000, percent: 8)
            t.cost = metered
        case "t-offline":
            t.context = ContextUse(used: 88_000, window: 200_000, percent: 44)
            t.cost = plan
            t.background = ["xcodebuild -scheme Fieldnotes test"]
            t.backgroundTasks = [BackgroundTask(id: "bg-xcode", kind: .shell, title: "xcodebuild -scheme Fieldnotes test",
                                                line: "Test Suite 'OfflineBannerTests' passed", since: now - 4 * 60_000,
                                                readable: true, stoppable: true)]
            t.git = GitSummary(changed: 2, ahead: 0, behind: 3, defaultBranch: "main")
        case "t-background":
            // Done with its turn an hour ago; the dev server it started still runs.
            t.context = ContextUse(used: 48_000, window: 200_000, percent: 24)
            t.cost = plan
            t.background = [devCommand]
            t.backgroundTasks = [BackgroundTask(id: "bg-dev", kind: .shell, title: devCommand,
                                                line: "GET /api/health 200 in 4ms", since: now - 61 * 60_000 + 38_000,
                                                readable: true, stoppable: true)]
        case "t-profile":
            t.subAgents = [SubAgent(agent: claude, model: "Sonnet 5.5", title: "Benchmark the scroll path", state: .needsYou,
                                    since: now - 240_000, threadId: "t-profile-bench"),
                           SubAgent(agent: codex, title: "layout timer", state: .running, since: now - 70_000, callId: "agent-layout")]
        case "t-worktree" where t.signIn == nil:
            // An agent added on the Mac, with its registry icon.
            t.agent = vibe
            t.model = "devstral-2"
            t.modelLabel = "Devstral 2"
        case "t-tailscale":
            t.context = ContextUse(used: 104_000, window: 200_000, percent: 52)
            t.cost = Cost(label: "≈ $3.10 at API prices", billing: .plan, plan: "Claude Max", detail: "Included in your Claude Max plan")
        case "t-chat":
            // A chat folder of its own: no git there (an older Mac still sent its branch).
            t.git = oldMac ? t.git : nil
        case "t-waiting":
            // Both sub-agents are done; the last one's report is on its way to the thread.
            t.subAgents = [
                SubAgent(agent: claude, model: "Sonnet 5.5", title: "Audit tokio and hyper", state: .done, since: now - 300_000),
                SubAgent(agent: codex, model: "Sol", title: "Audit serde and its derive crates", state: .done, since: now - 200_000),
            ]
        default:
            break
        }
        // What the Mac's sidebar says "Waiting" for; a Mac from before rows said so leaves it out.
        t.busyInBackground = oldMac ? nil : t.id == "t-waiting" || (t.runState == .idle && t.needs == nil && !t.runningSubAgents.isEmpty)
    }

    /// The command `t-background` left running: a dev server, started from its folder.
    static let devCommand = "cd \"/Users/sam/Developer/Fieldnotes/web\" && npm run dev -- --port 5173"

    /// `-TrekDemoOldMac YES`: the demo Mac is one from before rows said whether a thread waits in
    /// the background, and before it left out a chat folder's branch.
    static var oldMac: Bool { UserDefaults.standard.bool(forKey: "TrekDemoOldMac") }

    /// Several questions at once, each with its options: taller than the screen.
    static let quiz: [Question] = [
        Question(header: "CI", question: "Which CI should run the release?", options: [
            QuestionOption(label: "GitHub Actions", description: "Where the tests already run"),
            QuestionOption(label: "Buildkite", description: "The self-hosted agents, faster for Rust"),
            QuestionOption(label: "Both", description: "Build on Buildkite, publish from Actions")], multi: false, secret: false),
        Question(header: "Trigger", question: "What starts a release?", options: [
            QuestionOption(label: "A tag", description: "Push v1.2.3 and it goes"),
            QuestionOption(label: "A button", description: "Run the workflow by hand"),
            QuestionOption(label: "Every merge to main", description: "Continuous delivery")], multi: false, secret: false),
        Question(header: "Targets", question: "Which targets should it build?", options: [
            QuestionOption(label: "Linux x86-64", description: "The servers"),
            QuestionOption(label: "Linux arm64", description: "The Graviton fleet"),
            QuestionOption(label: "macOS", description: "For local runs"),
            QuestionOption(label: "Windows", description: "Nobody asked yet")], multi: true, secret: false),
        Question(header: "Publish", question: "Where should the artefacts go?", options: [
            QuestionOption(label: "GitHub Releases", description: "Next to the tag"),
            QuestionOption(label: "S3", description: "The internal bucket"),
            QuestionOption(label: "A container registry", description: "As an image")], multi: true, secret: false),
        Question(header: "Notes", question: "How should the release notes be written?", options: [
            QuestionOption(label: "From the commits", description: "Conventional commits, grouped"),
            QuestionOption(label: "By hand", description: "A draft to edit before it goes"),
            QuestionOption(label: "Not at all", description: "Just the tag")], multi: false, secret: false),
    ]

    /// What "Regenerate title" comes back with, for a few seeded threads.
    static func betterTitle(for tid: String) -> String? {
        switch tid {
        case "t-flaky": "Add streak days to users"
        case "t-ratelimit": "Rate-limit logins per IP and account"
        case "t-worktree": "What the worktree cleanup deletes"
        case "t-glass": "Liquid Glass tab bar over the map"
        default: nil
        }
    }

    /// The files a finished turn changed, for the seeded transcripts.
    static func changes(for tid: String) -> TurnChanges? {
        let f = { (path: String, status: FileStatus, added: Int, removed: Int) in ChangedFile(path: path, status: status, added: added, removed: removed) }
        let files: [ChangedFile]
        switch tid {
        case "t-tailscale":
            files = [f("crates/trek-remote/src/pairing.rs", .modified, 41, 3), f("crates/trek-remote/tests/pairing.rs", .added, 13, 0),
                     ChangedFile(path: "crates/trek-remote/src/address.rs", status: .renamed, from: "crates/trek-remote/src/lan.rs", added: 6, removed: 2)]
        case "t-vite":
            files = [f("package.json", .modified, 6, 6), f("pnpm-lock.yaml", .modified, 412, 389), f("vite.config.ts", .modified, 14, 9),
                     f("src/legacy/polyfills.ts", .deleted, 0, 48), ChangedFile(path: "public/og.png", status: .modified, binary: true)]
        case "t-release":
            files = [f("CHANGELOG.md", .modified, 48, 2)]
        default:
            return nil
        }
        return TurnChanges(files: files, added: files.reduce(0) { $0 + $1.added }, removed: files.reduce(0) { $0 + $1.removed })
    }

    // MARK: Usage

    static func usage() -> Usage {
        let h = { (hours: Int64) in now + hours * 3_600_000 }
        return Usage(providers: [
            ProviderUsage(agent: claude, plan: "Claude Max", limits: [
                UsageLimit(label: "5-hour limit", percent: 42, resetsAt: h(2), window: "5h"),
                UsageLimit(label: "Weekly limit", percent: 18, resetsAt: h(96), window: "7d"),
                UsageLimit(label: "Weekly · Opus", percent: 64, resetsAt: h(96), window: "7d"),
            ], account: "Default", accounts: [
                ProviderAccount(label: "Work", plan: "Claude Team", limits: [
                    UsageLimit(label: "5-hour limit", percent: 12, resetsAt: h(3), window: "5h"),
                    UsageLimit(label: "Weekly limit", percent: 47, resetsAt: h(70), window: "7d"),
                ]),
                ProviderAccount(label: "Side projects", error: "Not signed in"),
            ]),
            ProviderUsage(agent: codex, plan: "ChatGPT Pro", limits: [
                UsageLimit(label: "5-hour limit", percent: 91, resetsAt: h(1), window: "5h"),
                UsageLimit(label: "Weekly limit", percent: 33, resetsAt: h(130), window: "7d"),
            ], resets: resetCredits),
            ProviderUsage(agent: AgentRef(key: "acp:devin", name: "Devin", logo: "devin"), plan: "Devin Core", limits: [],
                          note: "$18.40 of on-demand credit left", asOf: now - 40 * 60_000),
        ], picked: false)
    }

    // MARK: Basecamp

    static func basecamp(_ range: BasecampRange, threads: [ThreadSummary], projects: [ProjectSummary]) -> Basecamp {
        let n: Int
        let label: (Int) -> String
        switch range {
        case .today:
            n = 24
            label = { i in "\((i + 11) % 12 + 1)–\((i + 12) % 12 + 1) \(i < 12 ? "AM" : "PM")" }
        case .week:
            n = 56
            label = { i in "\(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][i / 8]) \(["12–3 AM", "3–6 AM", "6–9 AM", "9 AM–12 PM", "12–3 PM", "3–6 PM", "6–9 PM", "9 PM–12 AM"][i % 8])" }
        case .all:
            n = 60
            label = { i in "Day \(i + 1)" }
        }
        let shape = { (i: Int) -> Double in
            let quiet = range == .today && !(9..<20).contains(i)
            return quiet ? 0 : sin(Double(i) * 0.7) * 0.5 + 0.5
        }
        let buckets = (0..<n).map { i -> ProfileBucket in
            let prompts = Int((shape(i) * 6).rounded())
            let secs = Int(shape(i) * 1500)
            let l = label(i)
            return ProfileBucket(value: Double(secs) / 60, label: l,
                                 line: prompts == 0 ? "\(l) · quiet" : "\(l) · \(prompts) prompts · \(secs / 60)m of agent time",
                                 prompts: prompts, agentSecs: secs, tokens: Int64(secs) * 900)
        }
        let summit = buckets.indices.max { buckets[$0].value < buckets[$1].value }
        let prompts = buckets.reduce(0) { $0 + ($1.prompts ?? 0) }
        let secs = buckets.reduce(0) { $0 + ($1.agentSecs ?? 0) }
        let tokens = buckets.reduce(Int64(0)) { $0 + ($1.tokens ?? 0) }
        let time = "\(secs / 3600)h \(secs % 3600 / 60)m"
        var sum: Int64 = 0
        let spark = buckets.map { b -> Double in sum += b.tokens ?? 0; return Double(sum) / Double(max(tokens, 1)) }
        let trek = projects.first { $0.id == "p-trek" }?.ref ?? ProjectRef(id: "p-trek", name: "trek", hue: 272, monogram: "TR")
        let review = threads.filter { $0.needs != nil || $0.unseen || $0.runState == .failed }.map { t -> ReviewRow in
            let (status, text): (ReviewStatus, String?) = switch (t.needs?.kind, t.runState) {
            case (.limit?, _): (.paused, "Paused at its limit")
            case (_, .failed): (.failed, "Failed")
            // Idle with a failure on it: a pull request it opened is failing, in the row's words.
            case (.failed?, _): (.failed, t.needs?.text)
            case (.question?, _): (.needsYou, "Question")
            case (.plan?, _): (.needsYou, "Plan to review")
            case (.approval?, _): (.needsYou, "Approval")
            default: (.done, nil)
            }
            return ReviewRow(threadId: t.id, title: t.title, status: status, label: text, agent: t.agent, project: t.project,
                             additions: t.additions, deletions: t.deletions, updatedAt: t.updatedAt, unseen: t.unseen,
                             // As a real Mac's: a failure settled is history, and raises no hand.
                             needsYou: status == .needsYou || (status == .failed && t.section != .settled))
        }
        let numbers = activity(range, projects: projects)
        let opening = switch range {
        case .today: "You sent "
        case .week: "This week you sent "
        case .all: "So far you've sent "
        }
        return Basecamp(
            range: range,
            greeting: range == .all ? "Good evening — on the trail since 3 June" : "Good evening, Monday 5 October",
            title: range == .today ? "Today's trek" : range == .week ? "This week's trek" : "Your trek so far",
            updatedAt: now,
            review: review,
            narrative: [
                RecapSpan(kind: "text", text: opening), RecapSpan(kind: "strong", text: "\(prompts) prompts"),
                RecapSpan(kind: "text", text: " across "), RecapSpan(kind: "strong", text: "9 threads"),
                RecapSpan(kind: "text", text: ". Most of it went into "), RecapSpan(kind: "project", text: trek.name, project: trek),
                RecapSpan(kind: "text", text: ", with "), RecapSpan(kind: "model", text: "Claude Opus 5.5", agent: claude),
                RecapSpan(kind: "text", text: " carrying "), RecapSpan(kind: "strong", text: "77%"),
                RecapSpan(kind: "text", text: " of the tokens, ahead of "), RecapSpan(kind: "model", text: "GPT-6 Astra", agent: codex),
                RecapSpan(kind: "text", text: ". Your agents worked for "), RecapSpan(kind: "strong", text: time),
                RecapSpan(kind: "text", text: "."),
            ],
            summary: RecapSummary(prompts: prompts, threads: 9, turns: prompts + 4, agentSecs: secs, agentTime: time, tokens: tokens, failed: 1,
                                  topProject: ProjectShare(project: trek, prompts: prompts * 2 / 3, tokens: tokens / 2),
                                  bestModel: ModelShare(agent: claude, label: "Claude Opus 5.5", tokens: tokens * 77 / 100, turns: 14, share: 77)),
            profile: ElevationProfile(
                buckets: buckets, summit: summit, now: n * 3 / 4, nowAt: 0.75,
                line: summit.map { "Peak \(range == .today ? "at" : "on") \(buckets[$0].label)" } ?? "No activity yet",
                total: "\(prompts) prompts",
                ticks: range == .today ? [Tick(at: 0.25, label: "6 AM"), Tick(at: 0.5, label: "Noon"), Tick(at: 0.75, label: "6 PM")]
                    : [Tick(at: 0.1, label: "Sep 14"), Tick(at: 0.5, label: "Sep 21"), Tick(at: 0.9, label: "Oct 1")]),
            tiles: [
                StatTile(kind: .bestModel, label: "Your best model", figure: "Claude Opus 5.5", note: "77% of tokens · 14 turns", agent: claude),
                StatTile(kind: .workedMostOn, label: "You worked most on", figure: trek.name, note: "\(prompts * 2 / 3) prompts · 1.2M tokens", project: trek),
                StatTile(kind: .tokens, label: "You used", figure: String(format: "%.1fM tokens", Double(tokens) / 1e6),
                         note: "≈ $14.20 at API prices \(range == .today ? "today" : range == .week ? "this week" : "so far")", sparkline: spark),
                StatTile(kind: .agentTime, label: "Your agents worked for", figure: time, note: "1 turn failed \(range == .today ? "today" : range == .week ? "this week" : "so far")"),
                StatTile(kind: .planLeft, label: "Left on Claude Max", figure: "36%", note: "Weekly · Opus · resets in 4d", agent: claude, percent: 36, resetsAt: now + 96 * 3_600_000),
                StatTile(kind: .planLeft, label: "Left on ChatGPT Pro", figure: "9%", note: "5-hour limit · resets in 58m", agent: codex, percent: 9, resetsAt: now + 3_500_000),
            ],
            totals: numbers.totals, chart: numbers.chart, projects: numbers.projects, models: numbers.models,
            waits: waits(threads))
    }

    /// How long the demo's agents waited, in threads it has.
    private static func waits(_ threads: [ThreadSummary]) -> BasecampWaits? {
        let times = [("38m", "21m"), ("17m", "9m"), ("12m", "12m"), ("6m", "4m"), ("3m", "2m"), ("48s", "48s"), ("12s", "12s")]
        let waited = zip(threads.filter { $0.project != nil }, times).map { t, time in
            WaitedThread(threadId: t.id, title: t.title, agent: t.agent, project: t.project, waited: time.0, longest: time.1)
        }
        return waited.isEmpty ? nil : BasecampWaits(asks: 14, median: "1m", average: "5m", longest: "21m", threads: waited)
    }

    /// The range in numbers, as the Mac's Basecamp draws it now: turns a bar an hour (today), a day
    /// (this week) or a week (all time, since early June), the totals, and the tables.
    private static func activity(_ range: BasecampRange, projects: [ProjectSummary])
        -> (totals: BasecampTotals, chart: BasecampChart, projects: [BasecampRow], models: [BasecampRow]) {
        let cal = Calendar.current
        let today = cal.startOfDay(for: Date())
        let date = Date.FormatStyle().month(.abbreviated).day()
        var bars: [BasecampBar] = []
        var ticks: [BasecampTick] = []
        var step = "hour"
        func bar(_ label: String, _ turns: Int) -> BasecampBar {
            let tokens = Int64(turns) * 41_300
            let line = [label, "\(turns) \(turns == 1 ? "turn" : "turns")"] + (tokens > 0 ? ["\(tokensLabel(tokens)) tokens"] : [])
            return BasecampBar(label: label, turns: turns, tokens: tokens, line: line.joined(separator: " · "))
        }
        switch range {
        case .today:
            let hour = { (h: Int) in "\(h % 12 == 0 ? 12 : h % 12) \(h % 24 < 12 ? "AM" : "PM")" }
            let shape = [0, 0, 0, 0, 0, 0, 0, 1, 3, 7, 9, 6, 2, 5, 11, 8, 6, 9, 4, 2, 3, 1, 0, 0]
            bars = (0..<24).map { bar("\(hour($0))–\(hour($0 + 1))", shape[$0]) }
            ticks = [(0, "12 AM"), (6, "6 AM"), (12, "Noon"), (18, "6 PM")].map { BasecampTick(bar: $0.0, label: $0.1) }
        case .week:
            step = "day"
            let weekday = (cal.component(.weekday, from: today) + 5) % 7
            let monday = cal.date(byAdding: .day, value: -weekday, to: today)!
            let shape = [34, 52, 41, 63, 47, 12, 8]
            bars = (0..<7).map { i in
                let d = cal.date(byAdding: .day, value: i, to: monday)!
                return bar("\(d.formatted(.dateTime.weekday(.abbreviated))), \(d.formatted(date))", i <= weekday ? shape[i] : 0)
            }
            ticks = (0..<7).map { BasecampTick(bar: $0, label: cal.date(byAdding: .day, value: $0, to: monday)!.formatted(.dateTime.weekday(.abbreviated))) }
        case .all:
            step = "week"
            let weekday = (cal.component(.weekday, from: today) + 5) % 7
            let monday = cal.date(byAdding: .day, value: -weekday, to: today)!
            let n = 19
            let start = cal.date(byAdding: .day, value: -7 * (n - 1), to: monday)!
            let week = { (i: Int) in cal.date(byAdding: .day, value: 7 * i, to: start)! }
            bars = (0..<n).map { i in bar("Week of \(week(i).formatted(date))", Int(110 + 90 * sin(Double(i) * 0.55) + Double(i) * 9)) }
            ticks = (0..<6).map { k in (k * (n - 1) + 2) / 5 }.map { BasecampTick(bar: $0, label: week($0).formatted(date)) }
        }
        let turns = bars.reduce(0) { $0 + $1.turns }
        let tokens = bars.reduce(Int64(0)) { $0 + ($1.tokens ?? 0) }
        let (threads, failed) = switch range {
        case .today: (6, 1)
        case .week: (17, 3)
        case .all: (142, 21)
        }
        let secs = turns * 74
        let cost = { (t: Int64) in String(format: "$%.2f", Double(t) / 1e6 * 4.6) }
        let totals = BasecampTotals(threads: threads, turns: turns, tokens: tokens, tokensLabel: tokensLabel(tokens), cost: cost(tokens),
                                    failed: failed, agentSecs: secs, agentTime: secs < 3600 ? "\(secs / 60)m" : "\(secs / 3600)h \(secs % 3600 / 60)m")
        // Each row's share of the range: threads, turns, tokens and failures alike.
        func row(_ label: String, _ share: Double, project: ProjectRef? = nil, agent: AgentRef? = nil, failed f: Int = 0, priced: Bool = true) -> BasecampRow {
            let t = Int64(Double(tokens) * share)
            return BasecampRow(label: label, project: project, agent: agent, threads: max(1, Int((Double(threads) * share).rounded())),
                               turns: Int(Double(turns) * share), tokens: t, tokensLabel: tokensLabel(t), cost: priced ? cost(t) : "—",
                               failed: min(f, failed))
        }
        let named = projects.prefix(3).map(\.ref)
        var byProject: [BasecampRow] = zip(named, [0.48, 0.27, 0.17]).map { p, share in
            row(p.name, share, project: p, failed: p.id == named.first?.id ? failed : 0)
        }
        byProject.append(row("No project", 0.08))
        let models = [
            row("Claude Opus 5.5", 0.55, agent: claude, failed: 1),
            row("GPT-6 Astra", 0.28, agent: codex, failed: failed - 1),
            row("Claude Sonnet 5.5", 0.11, agent: claude),
            row("Kimi K3", 0.06, agent: AgentRef(key: "opencode", name: "OpenCode", logo: "opencode"), priced: false),
        ]
        let chart = BasecampChart(step: step, bars: bars, ticks: ticks, turns: turns, total: "\(turns) \(turns == 1 ? "turn" : "turns")")
        return (totals, chart, byProject, models)
    }

    /// "12K", "1.4M", as the Mac words tokens.
    private static func tokensLabel(_ n: Int64) -> String {
        switch n {
        case ..<1_000: return "\(n)"
        case ..<1_000_000: return "\(Int((Double(n) / 1e3).rounded()))K"
        case ..<1_000_000_000:
            let m = Double(n) / 1e6
            return m.truncatingRemainder(dividingBy: 1) < 0.05 ? "\(Int(m))M" : String(format: "%.1fM", m)
        default:
            let b = Double(n) / 1e9
            return b.truncatingRemainder(dividingBy: 1) < 0.05 ? "\(Int(b))B" : String(format: "%.1fB", b)
        }
    }

    // MARK: Notes

    static func notes() -> [Note] {
        [
            Note(id: "n-release", title: "0.3.5 release", body: "# 0.3.5 release\n\n- [x] Phone: usage and Basecamp\n- [ ] Changelog\n- [ ] Tag and publish\n\nAsk **Mara** about the <mark>pricing page</mark> copy.", modified: now - 35 * 60_000),
            Note(id: "n-ideas", title: "Ideas", body: "Ideas\n\n- Rate limit per account *and* per IP\n- Cache the dashboard query for 30 s\n- <span style=\"color: #ef4444\">Drop</span> the Docker image", modified: now - 20 * 3_600_000),
            Note(id: "n-groceries", title: "Groceries", body: "Groceries\n\n- [ ] Oat milk\n- [ ] Coffee beans\n- [x] Bread", modified: now - 3 * 86_400_000),
        ]
    }

    static func title(of body: String) -> String {
        let line = body.split(separator: "\n").map { $0.trimmingCharacters(in: CharacterSet(charactersIn: "#-*[] x").union(.whitespaces)) }.first { !$0.isEmpty }
        return line.map { String($0.prefix(80)) } ?? "Untitled"
    }

    /// A line without its markdown, as the Mac's list shows it (`trek_core::notes::plain`).
    static func plain(_ line: String) -> String {
        line.replacing(/^\s*(#+\s*|>\s?|[-*+]\s+\[[ xX]\]\s+|[-*+]\s+|\d+\.\s+)/, with: "")
            .replacing(/<[^>]*>/, with: "")
            .replacing(/!\[([^\]]*)\]\([^)]*\)/) { String($0.output.1) }
            .replacing(/[*_~`]/, with: "")
            .trimmingCharacters(in: .whitespaces)
    }

    static func summary(_ n: Note) -> NoteSummary {
        let preview = n.body.split(separator: "\n").map { plain(String($0)) }.filter { !$0.isEmpty }.dropFirst().prefix(3).joined(separator: " ")
        return NoteSummary(id: n.id, title: n.title, preview: preview, modified: n.modified)
    }

    // MARK: Git

    static func gitStatus(thread t: ThreadSummary?) -> GitStatus {
        let f = { (path: String, status: FileStatus, added: Int, removed: Int) in ChangedFile(path: path, status: status, added: added, removed: removed) }
        // A finished turn's files are still uncommitted, so their diffs can be shown.
        let turn = t.flatMap { changes(for: $0.id)?.files } ?? []
        guard let t, t.worktree else {
            return GitStatus(isRepo: true, branch: t?.branch ?? "main", defaultBranch: "main", ahead: 0, behind: 2, hasUpstream: true,
                             files: turn + [f("README.md", .modified, 12, 4), f("docs/phone.md", .untracked, 38, 0)],
                             canSwitch: t?.runState != .working,
                             switchBlocked: t?.runState == .working ? "A thread is working in this folder: switch once it's done." : nil)
        }
        let branch = t.branch ?? "trek/work"
        return GitStatus(isRepo: true, branch: branch, defaultBranch: "main", ahead: 2, behind: 0, hasUpstream: false,
                         files: turn.isEmpty ? [f("crates/trek-core/src/store.rs", .modified, 18, 4), f("crates/trek-app/src/sidebar.rs", .modified, 22, 6),
                                                f("crates/trek-core/tests/inbox.rs", .untracked, 46, 0)] : turn,
                         worktree: WorktreeStatus(branch: branch, base: t.base ?? "main", uncommitted: 2, unpushed: nil,
                                                  mergeBlocked: "2 files aren't committed yet. Commit or revert them first.", unmerged: 2, missing: false),
                         canSwitch: false,
                         switchBlocked: "This thread works in a worktree: \(branch) stays checked out there. Merge it into \(t.base ?? "main") instead.")
    }

    static func diff(_ path: String) -> GitDiff {
        GitDiff(path: path, diff: """
        diff --git a/\(path) b/\(path)
        --- a/\(path)
        +++ b/\(path)
        @@ -212,9 +212,14 @@ impl Thread {
             pub fn own_section(&self, now: i64) -> Section {
        -        if self.snoozed_until.is_some_and(|t| t > now) {
        -            return Section::Snoozed;
        -        }
        +        // A thread that needs the user raises its hand, snoozed or not.
        +        if self.needs_you() {
        +            return Section::Inbox;
        +        }
        +        if self.snoozed_until.is_some_and(|t| t > now) {
        +            return Section::Snoozed;
        +        }
                 if self.run_state == RunState::Working {
        @@ -240,3 +245,3 @@ impl Thread {
             pub fn wake(&mut self, now: i64) {
        -        self.snoozed_until = None;
        +        self.snoozed_until = self.next_wake(now);
             }
        """)
    }

    /// A long answer of every kind of block, for `-TrekDemoStream`: as uneven as a real one.
    static func longAnswer(_ n: Int) -> String {
        var out = "## Step \(n)\n\n"
        for k in 0..<6 {
            out += "The transcript keeps the reader's place while **this** grows: part \(k + 1) of step \(n) says what changed in `store.rs`, and why the list measures each row only once, however long the answer gets.\n\n"
            switch k % 3 {
            case 0: out += "- Rows are measured by id\n- A row above the screen moves the offset\n- At the latest, the bottom stays at the latest\n\n"
            case 1: out += "```swift\nlet row\(k) = layout.frame(for: index + \(k)) // a line long enough to run off the side of a phone's screen\nlet next = row\(k).maxY + spacing\n```\n\n"
            default: out += "| Case | Before | After |\n|---|---:|---:|\n| Open | 1.9 s | 80 ms |\n| Type | 120 ms | 4 ms |\n\n"
            }
        }
        return out
    }

    static let branches = GitBranches(current: "main", defaultBranch: "main", branches: ["main", "inbox/raise-hand", "remote/tailscale", "perf/transcript", "release/0.3"])

    // MARK: Commands and settings

    static func commands() -> [CommandInfo] {
        let c = { (name: String, description: String, kind: CommandKind, trek: Bool) in CommandInfo(name: name, description: description, kind: kind, trek: trek) }
        return [
            c("new", "Start a new thread in this project", .command, true),
            c("usage", "Show plan usage and reset times", .command, true),
            c("context", "Show how much of the context window is used", .command, true),
            c("cost", "Show this session's estimated cost", .command, true),
            c("model", "Show the model this thread uses", .command, true),
            c("permissions", "Show or change how much the agent asks first", .command, true),
            c("permissions supervised", "Ask before every edit and command", .command, true),
            c("permissions edits", "Apply file edits; ask before commands", .command, true),
            c("permissions auto", "Work on its own; check before risky actions", .command, true),
            c("permissions full", "No prompts and no sandbox", .command, true),
            c("consult", "Ask other models first: /consult sol high, opus max: your message", .command, true),
            c("restate", "Have the agent say back what you asked before it starts", .command, true),
            c("compact", "Clear the conversation but keep a summary in context", .command, false),
            c("review", "Review a pull request", .command, false),
            c("frontend-design", "Create distinctive, production-grade frontend interfaces", .skill, false),
            c("code-reviewer", "Reviews code for bugs, style and missed edge cases", .agent, false),
        ]
    }

    /// How the demo Mac answers one of Trek's own commands, as a notice.
    static func reply(to command: String) -> String? {
        switch command {
        case "usage": "**Claude Code** · Claude Max\n- 5-hour limit: 42% used, resets in 2h 10m\n- Weekly limit: 18% used, resets in 4d"
        case "context": "171K of 200K tokens in context (86%)."
        case "cost": "≈ $1.84 at API prices (included in your Claude Max plan)."
        case "model": "Claude Code · claude-opus-5-5"
        case "permissions", "access", "mode": "Hand-holding is **Auto-accept edits**. Switch with `/permissions supervised`, `/permissions edits`, `/permissions auto` or `/permissions full`."
        default: nil
        }
    }

    static func settings() -> MacSettings {
        MacSettings(defaultAgent: "claude-code", defaultModel: nil, defaultEffort: "high", defaultAccess: .autoAcceptEdits, followUp: .steer,
                    notifications: .bannerAndSound,
                    push: PushSettings(enabled: true, when: .away, server: "https://ntfy.sh", topic: "trek-q7Hx2VbK9pL3mN8RtY4wZ6cE1fJ5aD0s",
                                       topicUrl: "https://ntfy.sh/trek-q7Hx2VbK9pL3mN8RtY4wZ6cE1fJ5aD0s",
                                       subscribeUrl: "ntfy://ntfy.sh/trek-q7Hx2VbK9pL3mN8RtY4wZ6cE1fJ5aD0s"),
                    autoSettleDays: 3, theme: .system, fullAccess: true, sessionApprovals: false,
                    resumeInterrupted: false, continueOnOtherAccount: true,
                    // This demo Mac lets the phone write rules (a real one starts with it off).
                    phoneRules: true, sendFailedChecks: [], stayReachable: false, lastSelected: false)
    }

    /// ntfy's links for a topic, as the Mac makes them.
    static func ntfyLinks(server: String, topic: String) -> (String?, String?) {
        guard !topic.isEmpty else { return (nil, nil) }
        let server = server.hasSuffix("/") ? String(server.dropLast()) : server
        let host = server.components(separatedBy: "://").last ?? server
        return ("\(server)/\(topic)", "ntfy://\(host)/\(topic)\(server.hasPrefix("http://") ? "?secure=false" : "")")
    }
}
