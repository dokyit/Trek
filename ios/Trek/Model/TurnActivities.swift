import ActivityKit
import Foundation
import UIKit
import os

private let activityLog = Logger(subsystem: "dev.trek.TrekMobile", category: "activity")

/// What the Live Activity shows for the threads as they are: what asks for the user first, then
/// the turn started last. Nil: nothing to show, and it ends.
///
/// Only what's moving or blocked holds it up. A failure that was never settled, a thread paused at
/// a limit or a dev server left running could keep it on the Lock Screen for days: they're only
/// counted in what's under it. So is anything snoozed, which the user put away on purpose.
enum TurnActivityPick {
    typealias State = TurnActivityAttributes.ContentState

    /// An approval nobody answered for this long no longer holds it up.
    static let asksFor: TimeInterval = 12 * 3600
    private static let longestTitle = 80
    private static let longestLine = 140

    /// `rows`: a row for each thread when several are at it (Trek Plus, `PlusFeature.liveActivityRows`).
    /// Without, the card is the one thread's, with "+N threads" under it for the rest.
    static func state(threads: [ThreadSummary], now: Date, rows: Bool = true, split: (String) -> (host: String, bare: String)) -> State? {
        let awake = threads.filter { $0.section != .snoozed && $0.parentId == nil }
        let asks = awake.filter { t in
            guard let kind = t.needs?.kind, kind == .approval || kind == .question || kind == .plan else { return false }
            return now.timeIntervalSince1970 - Double(t.updatedAt) / 1000 < asksFor
        }.sorted { ($0.updatedAt, $0.id) > ($1.updatedAt, $1.id) }
        // A thread at work that also waits on the user (a sub-agent's approval) counts once, as
        // waiting on the user, in the rows and the counts alike.
        let working = awake.filter { $0.atWork && !$0.waitsOnYou }
            .sorted { ($0.workingSince ?? 0, $0.id) > ($1.workingSince ?? 0, $1.id) }
        guard let t = asks.first ?? working.first else { return nil }
        let asking = Set(asks.map(\.id))
        var listed: [ThreadSummary] = []
        for row in asks + working where !listed.contains(where: { $0.id == row.id }) { listed.append(row) }
        let (host, bare) = split(t.id)
        var state = State(kind: asks.first != nil ? .asking : t.runState == .working ? .working : .waiting,
                          title: clip(t.title, longestTitle), project: t.project.flatMap { $0.id.isEmpty ? nil : clip($0.name, 40) }, agent: clip(t.agent.name, 24), line: "",
                          since: t.workingSince.map { Date(timeIntervalSince1970: Double($0) / 1000) },
                          threadID: t.id, hostID: host, bareID: bare,
                          waitingOnYou: awake.count(where: \.waitsOnYou), atWork: awake.count { $0.atWork && !$0.waitsOnYou },
                          inBackground: awake.count(where: \.onlyRunsInBackground), requestID: nil, warning: nil, heard: now)
        switch state.kind {
        case .asking:
            state.line = clip(StepWords.tidy(plain(t.needs?.text ?? "Needs you")), longestLine)
            // A request of a sub-agent's is answered in its own thread. What looks destructive is
            // read in full first, as the card in the thread asks; its first line alone won't do.
            if t.needs?.kind == .approval, t.needsThread == nil, let ask = t.ask {
                if let warning = CommandRisk.warning(for: ask.detail) {
                    state.warning = warning
                } else if Self.showsWhole(ask.detail, line: state.line) {
                    // Allow approves all of it, so it's offered only where all of it is on the
                    // card: one line, not cut or tidied to fit. Anything longer is read in Trek.
                    state.requestID = ask.requestId
                }
            }
        case .working:
            state.line = clip(Self.working(t, now: now), longestLine)
            state.stepsDone = t.stepProgress?.done
            state.steps = t.stepProgress?.total
        case .waiting:
            state.line = "Waiting on what it started"
        case .finished, .failed:
            break
        }
        if rows, listed.count > 1 {
            state.rows = listed.prefix(State.mostRows).map { row($0, asking: asking.contains($0.id), now: now, split: split) }
            state.more = max(0, listed.count - State.mostRows)
        }
        return fitted(state)
    }

    /// Row titles and words are shorter than the one-thread card's: three share its height.
    private static let longestRowTitle = 60
    private static let longestRowStatus = 72
    /// ActivityKit refuses a state of more than 4 KB; this leaves room for its own wrapping.
    static let mostBytes = 3584

    /// What a working thread is at: the Mac's words for a glance (from an older Mac, its row's
    /// line tidied), or where that's only "Thinking", the hiker's trail word as the thread's own
    /// view says it. It moves on once a minute here rather than every six seconds: the card is
    /// redrawn only when the app sends it, and each word would be another update.
    static func working(_ t: ThreadSummary, now: Date) -> String {
        let said = t.step ?? t.activity.map { StepWords.tidy(plain($0)) }
        if let said, !said.isEmpty, !onlyThinking(said) { return said }
        let secs = t.workingSince.map { UInt64(max(0, now.timeIntervalSince1970 - Double($0) / 1000)) } ?? 0
        return TrailWord.word(t.id, secs / 60 * 60) + "…"
    }

    /// "Thinking", "Thinking…": the generic word the hiker's stands in for.
    private static func onlyThinking(_ said: String) -> Bool {
        said.trimmingCharacters(in: CharacterSet(charactersIn: ".… ")).caseInsensitiveCompare("Thinking") == .orderedSame
    }

    private static func row(_ t: ThreadSummary, asking: Bool, now: Date, split: (String) -> (host: String, bare: String)) -> State.Row {
        let (host, bare) = split(t.id)
        let kind: State.Kind = asking ? .asking : t.runState == .working ? .working : .waiting
        let status = switch kind {
        case .asking: StepWords.tidy(plain(t.needs?.text ?? "Needs you"))
        case .working: working(t, now: now)
        default: "In the background"
        }
        return State.Row(kind: kind, title: clip(t.title, longestRowTitle), agent: clip(t.agent.name, 24), status: clip(status, longestRowStatus),
                         since: kind == .asking ? nil : t.workingSince.map { Date(timeIntervalSince1970: Double($0) / 1000) },
                         hostID: host, bareID: bare)
    }

    /// The state in bytes, as ActivityKit would carry it.
    static func bytes(_ state: State) -> Int { (try? JSONEncoder().encode(state).count) ?? Int.max }

    /// Within what ActivityKit carries: the last rows go into "+N more" first (two are kept), then
    /// the card's own line is cut short.
    static func fitted(_ state: State) -> State {
        var state = state
        while bytes(state) > mostBytes, var rows = state.rows, rows.count > 2 {
            rows.removeLast()
            state.rows = rows
            state.more = (state.more ?? 0) + 1
        }
        while bytes(state) > mostBytes, state.line.count > 24 {
            state.line = clip(state.line, state.line.count / 2)
        }
        return state
    }

    /// The words it ends on, for the thread it was last showing: what broke if its turn failed,
    /// else that it's done.
    static func finished(_ last: State, thread: ThreadSummary? = nil, now: Date) -> State {
        var state = last
        if let thread, thread.runState == .failed {
            state.kind = .failed
            state.line = clip(StepWords.tidy(plain(thread.needs?.text ?? "The turn failed")), longestLine)
        } else {
            state.kind = .finished
            state.line = "Nothing left at work"
        }
        state.stepsDone = nil
        state.steps = nil
        state.inBackground = 0
        state.requestID = nil
        state.warning = nil
        state.since = nil
        state.waitingOnYou = 0
        state.atWork = 0
        state.rows = nil
        state.more = nil
        state.heard = now
        return state
    }

    /// Without the backticks an activity line or a request carries (the app draws them as chips).
    /// Whether the card's `line` shows the whole of `detail`, the request an Allow approves.
    static func showsWhole(_ detail: String, line: String) -> Bool {
        let whole = detail.trimmingCharacters(in: .whitespacesAndNewlines)
        return !whole.isEmpty && !whole.contains(where: \.isNewline) && line.contains(whole)
    }

    private static func plain(_ text: String) -> String {
        text.replacingOccurrences(of: "`", with: "").replacingOccurrences(of: "\n", with: " ")
    }

    private static func clip(_ text: String, _ most: Int) -> String {
        text.count > most ? String(text.prefix(most - 1)) + "…" : text
    }
}

/// A line from a Mac too old to send `step`, or an approval's words, made fit for a glance: no
/// `cd …&&` in front, and a path only by its last part (never a folder on the Mac).
enum StepWords {
    static func tidy(_ text: String) -> String {
        var line = text.trimmingCharacters(in: .whitespaces)
        // `cd "/Users/…/x" && cargo test`: the work is after the last `cd …&&`.
        while let cd = line.range(of: #"^(Run )?cd\s+("[^"]*"|'[^']*'|\S+)\s*(&&|;)\s*"#, options: .regularExpression) {
            let verb = line.hasPrefix("Run ") ? "Run " : ""
            line = verb + line[cd.upperBound...]
        }
        // Absolute or home paths, quoted or not: their last part.
        let path = #"(?<![\w:/.])("|')?(~|/)[^\s"']*/([^/\s"']+)("|')?"#
        while let r = line.range(of: path, options: .regularExpression) {
            let found = String(line[r]).trimmingCharacters(in: CharacterSet(charactersIn: "\"'"))
            let last = found.split(separator: "/").last.map(String.init) ?? found
            line.replaceSubrange(r, with: last)
        }
        return withoutIDs(line)
    }

    /// Without ids: a word that's a long hex string (a hash, a job id) or a UUID, or a file named
    /// by one, goes. "npx jev apply a759d68c2372397c" never shows its id.
    static func withoutIDs(_ line: String) -> String {
        func hex(_ s: Substring) -> Bool { !s.isEmpty && s.allSatisfy(\.isHexDigit) }
        func id(_ word: Substring) -> Bool {
            let w = word.trimmingCharacters(in: CharacterSet.alphanumerics.inverted)[...]
            let parts = w.split(separator: "-", omittingEmptySubsequences: false)
            if parts.map(\.count) == [8, 4, 4, 4, 12], parts.allSatisfy(hex) { return true }
            let mixed = w.contains(where: \.isNumber) && w.contains(where: \.isLetter)
            if hex(w), w.count >= 12 || (w.count >= 7 && mixed) { return true }
            if let dot = w.firstIndex(of: "."), dot > w.startIndex { return id(w[..<dot]) }
            return false
        }
        let words = line.split(separator: " ")
        let kept = words.filter { !id($0) }
        return kept.count == words.count ? line : kept.joined(separator: " ")
    }
}

/// Keeps Trek's Live Activity in step with the threads. Local updates only: a free signing has no
/// push, so while the app isn't running the card can't change, and past its stale date it says
/// when it last heard from the Mac. iOS lets an activity be started only from the front; updates
/// and ending work from the background too, in the moments the app still runs there.
final class TurnActivities {
    /// `@AppStorage` key: the phone's own setting, on unless turned off.
    static let settingKey = "liveActivity"
    /// How long a card is believed after the app last vouched for it.
    static let believedFor: TimeInterval = 120
    /// While in front, how often it's vouched for even if nothing changed.
    private static let vouchEvery: TimeInterval = 60
    /// Rows change several times a second while a thread works: the card follows every so often.
    private static let settle: TimeInterval = 1.5
    /// How long it shows "Nothing is at work now" before it goes.
    private static let lingers: TimeInterval = 90

    /// The widget extension is in the app: `install-device.sh` leaves it out where a free signing
    /// has no room for it, and the setting goes with it.
    static var installed: Bool {
        Bundle.main.builtInPlugInsURL.map {
            FileManager.default.fileExists(atPath: $0.appending(path: "TrekActivity.appex").path)
        } ?? false
    }

    private static var turnedOn: Bool { UserDefaults.standard.object(forKey: settingKey) as? Bool ?? true }

    /// Reads the threads as they are now.
    var read: (Date) -> TurnActivityPick.State? = { _ in nil }
    /// Every machine has said what its threads are. Until then no threads doesn't mean nothing is
    /// at work: a launch out of reach of the Mac must not end the card that says otherwise.
    var knowsAll: () -> Bool = { true }
    /// The machine of this thread can be heard now. Only then may the card say it was just now.
    var hears: (String) -> Bool = { _ in true }
    /// A thread as it is now, for the words the card ends on (failed or done).
    var thread: (String) -> ThreadSummary? = { _ in nil }

    private var activity: Activity<TurnActivityAttributes>?
    private var shown: TurnActivityPick.State?
    /// The thread and kind the user swiped away: not put back until there's something else to say.
    private var swipedAway: String?
    /// The request just answered from the card: until the Mac's row moves on, it isn't offered again.
    private var answered: String?
    private var flushScheduled = false
    private var vouchScheduled = false
    private var backgroundTask = UIBackgroundTaskIdentifier.invalid

    /// At launch: what an earlier run left is taken over, or ended if there are several.
    func adopt() {
        let left = Activity<TurnActivityAttributes>.activities
        activity = left.first { $0.activityState == .active || $0.activityState == .stale }
        shown = activity?.content.state
        for other in left where other.id != activity?.id {
            // ActivityKit's own types aren't marked Sendable, though they're made to be used so.
            nonisolated(unsafe) let other = other
            Task { await other.end(nil, dismissalPolicy: .immediate) }
        }
    }

    /// The threads changed.
    func threadsChanged() {
        guard !flushScheduled else { return }
        flushScheduled = true
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.settle) { [weak self] in
            self?.flushScheduled = false
            self?.flush()
        }
    }

    /// The setting changed, or the app came to the front: what can start only there starts now.
    func refresh() {
        endBackgroundTask()
        flush()
    }

    /// Leaving the front: the card is brought up to date, and the app asks for the moments iOS
    /// gives it to go on hearing from the Mac, so a turn ending just then still shows.
    func backgrounded() {
        flush()
        guard backgroundTask == .invalid else { return }
        backgroundTask = UIApplication.shared.beginBackgroundTask(withName: "Trek: last words") { [weak self] in
            self?.endBackgroundTask()
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 25) { [weak self] in self?.endBackgroundTask() }
    }

    private func endBackgroundTask() {
        guard backgroundTask != .invalid else { return }
        UIApplication.shared.endBackgroundTask(backgroundTask)
        backgroundTask = .invalid
    }

    /// An answer given on the card is on its way: the buttons go at once, and it says so.
    func answering(_ line: String) {
        guard var state = shown else { return }
        answered = state.requestID ?? answered
        state.line = line
        if var rows = state.rows, rows.first?.bareID == state.bareID, rows.first?.hostID == state.hostID {
            rows[0].status = line
            state.rows = rows
        }
        state.requestID = nil
        state.warning = nil
        state.heard = .now
        push(state)
    }

    private func flush() {
        let now = Date.now
        // The user took it off the Lock Screen, or the eight hours iOS allows ran out.
        if let a = activity, a.activityState == .dismissed || a.activityState == .ended {
            if a.activityState == .dismissed, let shown { swipedAway = Self.key(shown) }
            activity = nil
            shown = nil
        }
        guard Self.turnedOn else {
            finish(now)
            return
        }
        guard let next = Self.sample(now) ?? read(now) else {
            if knowsAll() { finish(now) }
            return
        }
        if activity != nil {
            if let answered, next.requestID == answered {
                // The Mac hasn't moved past the answer yet: it isn't offered again, and its line
                // still says it's on its way, but the rest of the card follows (other threads, the
                // rows Plus brings).
                var held = next
                held.requestID = nil
                if let shown, shown.threadID == held.threadID {
                    held.line = shown.line
                    if var rows = held.rows, rows.first?.bareID == held.bareID, rows.first?.hostID == held.hostID {
                        rows[0].status = shown.line
                        held.rows = rows
                    }
                }
                if let shown, held.looksLike(shown) { return }
                push(held)
                return
            }
            answered = nil
            if let shown, next.looksLike(shown),
               now.timeIntervalSince(shown.heard) < Self.vouchEvery || !hears(shown.threadID) { return }
            push(next)
        } else if Self.key(next) != swipedAway {
            start(next)
        }
        if UIApplication.shared.applicationState == .active { vouchLater() }
    }

    private func start(_ state: TurnActivityPick.State) {
        guard ActivityAuthorizationInfo().areActivitiesEnabled, UIApplication.shared.applicationState == .active else { return }
        do {
            activity = try Activity.request(attributes: TurnActivityAttributes(),
                                            content: Self.content(state), pushType: nil)
            shown = state
            swipedAway = nil
        } catch {
            activityLog.info("no Live Activity: \(error.localizedDescription, privacy: .public)")
        }
    }

    private func push(_ state: TurnActivityPick.State) {
        guard let activity else { return }
        shown = state
        let content = Self.content(state)
        nonisolated(unsafe) let live = activity
        Task { await live.update(content) }
    }

    private func finish(_ now: Date) {
        guard let activity, let shown else { return }
        self.activity = nil
        self.shown = nil
        nonisolated(unsafe) let live = activity
        // Put away on purpose (the setting): gone at once. Over by itself: it says so for a moment.
        let content = ActivityContent(state: TurnActivityPick.finished(shown, thread: thread(shown.threadID), now: now), staleDate: nil)
        let policy: ActivityUIDismissalPolicy = Self.turnedOn ? .after(now.addingTimeInterval(Self.lingers)) : .immediate
        Task { await live.end(content, dismissalPolicy: policy) }
    }

    /// While the app is in front the card stays believed, whatever else happens.
    private func vouchLater() {
        guard !vouchScheduled else { return }
        vouchScheduled = true
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.vouchEvery) { [weak self] in
            self?.vouchScheduled = false
            if UIApplication.shared.applicationState == .active { self?.flush() }
        }
    }

    private static func content(_ state: TurnActivityPick.State) -> ActivityContent<TurnActivityPick.State> {
        #if DEBUG
        if sample(.now) != nil { return sampleContent(state) }
        #endif
        return ActivityContent(state: state, staleDate: state.heard.addingTimeInterval(believedFor))
    }

    private static func key(_ state: TurnActivityPick.State) -> String { "\(state.threadID)/\(state.kind.rawValue)" }

    /// Debug builds: `-TrekActivitySample working|steps|asking|ask|background|done|failed|stale`
    /// shows that state on the card instead of the threads', for screenshots of each.
    /// `-TrekActivityRaw YES` gives it the line an older Mac sends (a raw command).
    static func sample(_ now: Date) -> TurnActivityPick.State? {
        #if DEBUG
        guard let name = UserDefaults.standard.string(forKey: "TrekActivitySample") else { return nil }
        if name.hasPrefix("threads") { return sampleThreads(name, now) }
        let raw = UserDefaults.standard.bool(forKey: "TrekActivityRaw")
        var s = TurnActivityPick.State(
            kind: .working, title: "Push via iCloud (CloudKit), notifications without a server", project: "Trek",
            agent: "Claude Code",
            line: raw ? #"cd "/Users/me/Library/Application Support/dev.trek.Trek/worktrees/Trek/push-via-icloud-cloudkit" && xcodebuild test -scheme Trek -destination 'platform=iOS Simulator,name=iPhone 17'"#
                : "Running the iOS tests",
            since: now.addingTimeInterval(-(43 * 60 + 54)), threadID: "demo:t1", hostID: "demo", bareID: "t1",
            waitingOnYou: 0, atWork: 2, inBackground: 0, requestID: nil, warning: nil, heard: now)
        switch name {
        case "steps":
            s.stepsDone = 2
            s.steps = 5
            s.line = "Editing PhoneHost.swift"
            s.atWork = 3
            s.waitingOnYou = 1
        case "asking", "ask":
            s.kind = .asking
            s.line = raw ? #"Run cd "/Users/me/Developer/Trek" && git push -u origin trek/push-via-icloud?"# : "Run git push -u origin trek/push-via-icloud?"
            s.requestID = name == "ask" ? nil : "r1"
            s.waitingOnYou = name == "ask" ? 2 : 1
            s.since = nil
        case "background":
            s.kind = .waiting
            s.line = "Waiting on what it started"
            s.atWork = 1
        case "done":
            s = TurnActivityPick.finished(s, now: now)
        case "failed":
            let t = ThreadSummary(id: "demo:t1", title: s.title, project: nil, agent: AgentRef(key: "claude", name: "Claude Code"),
                                  model: nil, modelLabel: nil, runState: .failed,
                                  needs: Needs(kind: .failed, text: "error: 3 tests failed in /Users/me/Developer/Trek/ios/TrekTests/TurnActivityTests.swift"),
                                  section: .inbox, unseen: false, pinned: false, branch: nil, worktree: false, activity: nil,
                                  workingSince: nil, updatedAt: 0, additions: 0, deletions: 0)
            s = TurnActivityPick.finished(s, thread: t, now: now)
        case "stale":
            s.heard = now.addingTimeInterval(-600)
        default:
            break
        }
        return s
        #else
        return nil
        #endif
    }

    #if DEBUG
    /// `threads1`, `threads2`, `threads3`, `threads5`: that many threads at work, through the same pick as
    /// the real ones. `threads3ask`: one of three asks to run something, answerable from the card.
    /// `threads5` has a question waiting at the top.
    private static func sampleThreads(_ name: String, _ now: Date) -> TurnActivityPick.State? {
        let ms = Int64(now.timeIntervalSince1970 * 1000)
        func thread(_ id: String, _ title: String, _ agent: (String, String), ago: Int64, step: String?) -> ThreadSummary {
            var t = ThreadSummary(id: "demo:\(id)", title: title, project: ProjectRef(id: "p", name: "Trek", hue: 24, monogram: "TR"),
                                  agent: AgentRef(key: agent.0, name: agent.1), model: nil, modelLabel: nil, runState: .working,
                                  needs: nil, section: .working, unseen: false, pinned: false, branch: nil, worktree: false,
                                  activity: "Thinking", workingSince: ms - ago * 1000, updatedAt: ms, additions: 0, deletions: 0)
            t.step = step
            return t
        }
        var threads = [
            thread("t1", "Live Activity: a row per working thread", ("claude", "Claude Code"), ago: 43 * 60 + 54, step: "Running the iOS tests"),
            thread("t2", "Finding past job application thread", ("codex", "Codex"), ago: 3 * 60 + 12, step: nil),
            thread("t3", "Windows port: tray icon and jump list", ("droid", "Droid"), ago: 12 * 60 + 5, step: "Editing tray.rs"),
            thread("t4", "Blog: this week's post", ("claude", "Claude Code"), ago: 95, step: nil),
            thread("t5", "Fix the flaky sync test", ("opencode", "OpenCode"), ago: 20 * 60, step: "Running cargo test"),
        ]
        switch name {
        case "threads1": threads = Array(threads.prefix(1))
        case "threads2": threads = Array(threads.prefix(2))
        case "threads3": threads = Array(threads.prefix(3))
        case "threads3ask":
            threads = Array(threads.prefix(3))
            threads[2].runState = .needsYou
            threads[2].needs = Needs(kind: .approval, text: "Run `git push -u origin trek/windows-tray`?")
            threads[2].ask = RowAsk(requestId: "r1", detail: "git push -u origin trek/windows-tray")
        default:
            threads[3].runState = .needsYou
            threads[3].needs = Needs(kind: .question, text: "Publish today, or keep it for Thursday?")
        }
        let rows = PlusStore.launchOverride?.allows(.liveActivityRows) ?? true
        return TurnActivityPick.state(threads: threads, now: now, rows: rows) { qid in
            let parts = qid.split(separator: ":", maxSplits: 1).map(String.init)
            return (parts.first ?? "", parts.last ?? qid)
        }
    }

    /// A sample's content: a stale one's stale date has already gone by.
    private static func sampleContent(_ state: TurnActivityPick.State) -> ActivityContent<TurnActivityPick.State> {
        let stale = UserDefaults.standard.string(forKey: "TrekActivitySample") == "stale"
        return ActivityContent(state: state, staleDate: stale ? .now.addingTimeInterval(-1) : state.heard.addingTimeInterval(believedFor))
    }
    #endif
}

extension AppModel {
    /// Resume or Retry on the Interrupted bar. It says "Resuming…" at once rather than when the
    /// Mac's row comes back, so a second tap can't be taken for another resume (the Mac refuses
    /// that, and the refusal would read as if the first had failed).
    func resumeCutShort(_ tid: String) {
        guard let i = threads.firstIndex(where: { $0.id == tid }), let before = threads[i].cutShort, before.state != .resuming else { return }
        threads[i].cutShort?.state = .resuming
        request(.threadAction(threadId: tid, action: .resumeInterrupted)) { [weak self] reply in
            guard case .error(_, _, let text) = reply, let self else { return }
            self.show(text, error: true)
            if let i = self.threads.firstIndex(where: { $0.id == tid }), self.threads[i].cutShort?.state == .resuming {
                self.threads[i].cutShort = before
            }
        }
    }

    /// Dismiss on the Interrupted bar: the bar goes at once, and comes back if the Mac refuses.
    func dismissCutShort(_ tid: String) {
        guard let i = threads.firstIndex(where: { $0.id == tid }), let before = threads[i].cutShort else { return }
        threads[i].cutShort = nil
        request(.threadAction(threadId: tid, action: .dismissInterrupted)) { [weak self] reply in
            guard case .error(_, _, let text) = reply, let self else { return }
            self.show(text, error: true)
            if let i = self.threads.firstIndex(where: { $0.id == tid }) { self.threads[i].cutShort = before }
        }
    }

    /// What `TurnActivities` reads.
    func activityState(now: Date) -> TurnActivityPick.State? {
        TurnActivityPick.state(threads: threads, now: now, rows: allows(.liveActivityRows)) { qid in
            let link = link(for: qid)
            return (link?.id ?? "", link?.bare(qid) ?? qid)
        }
    }

    /// Allow or Deny from the Lock Screen or the Dynamic Island. iOS may have just started the
    /// app for this, or woken it with its connection long gone: it boots if it hasn't, and the
    /// answer waits for the Mac for as long as iOS is likely to wait for it.
    func answerFromActivity(thread qid: String, request rid: String, allow: Bool) async {
        if !booted { boot(demo: Launch.demo) }
        activities.answering(allow ? "Allowing…" : "Denying…")
        guard let link = link(for: qid) else {
            activities.answering("That Mac isn't paired any more.")
            return
        }
        if link.sleeps { ask(for: link) } else if link.connection != .connected { link.backend.wake() }
        let deadline = Date.now.addingTimeInterval(20)
        while link.connection != .connected, Date.now < deadline {
            try? await Task.sleep(for: .milliseconds(250))
        }
        guard link.connection == .connected else {
            activities.answering("Couldn't reach \(link.name). Open Trek to answer.")
            return
        }
        let failed: String? = await withCheckedContinuation { done in
            // (Allow is only there when the whole request fits: `showsWhole`.)
            request(.answer(threadId: qid, requestId: rid, response: .approval(allow ? .allow : .deny, read: true))) { reply in
                if case .error(_, _, let text) = reply { done.resume(returning: text) } else { done.resume(returning: nil) }
            }
        }
        if let failed {
            activities.answering(failed)
        } else {
            activities.answering(allow ? "Allowed" : "Denied")
        }
    }
}
