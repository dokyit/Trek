import Foundation
import Testing
@testable import Trek

/// Small parts the computer's own screens have: the even-pace mark on a limit's bar, the pencil
/// on a thread with an unsent message, and Run again on a pull request's cancelled checks.
@MainActor
struct SmallPartsTests {
    // MARK: The even-pace mark

    @Test func anEvenPaceIsHowFarThroughItsWindowALimitIs() throws {
        let h: Int64 = 3_600_000
        func limit(_ window: String?, resetsIn left: Int64?) -> UsageLimit {
            UsageLimit(label: "Limit", percent: 40, resetsAt: left.map { 1_000_000_000_000 + $0 }, window: window)
        }
        func pace(_ l: UsageLimit) -> Double? { l.pace(now: 1_000_000_000_000) }
        #expect(abs(try #require(pace(limit("5h", resetsIn: 2 * h))) - 0.6) < 0.0001)
        #expect(abs(try #require(pace(limit("7d", resetsIn: 84 * h))) - 0.5) < 0.0001)
        #expect(abs(try #require(pace(limit("90m", resetsIn: h))) - 1.0 / 3) < 0.0001)
        // Just started, and nothing to go by: no reset, one gone by or further off than its window.
        #expect(pace(limit("5h", resetsIn: 5 * h)) == 0)
        for l in [limit("5h", resetsIn: nil), limit(nil, resetsIn: h), limit("5h", resetsIn: 0), limit("5h", resetsIn: -h),
                  limit("5h", resetsIn: 6 * h), limit("", resetsIn: h), limit("h", resetsIn: h), limit("0h", resetsIn: h),
                  limit("5w", resetsIn: h), limit("99999999999999999d", resetsIn: h)] {
            #expect(pace(l) == nil, "\(l)")
        }
    }

    // MARK: A limit's window, said once

    @Test func theWindowIsShownOnlyWhereTheNameDoesntSayIt() {
        func chip(_ label: String, _ window: String?) -> String? { UsageLimit(label: label, percent: 10, window: window).chip }
        #expect(chip("5-hour limit", "5h") == nil)
        #expect(chip("Weekly limit", "7d") == nil)
        #expect(chip("Weekly · Opus", "7d") == nil)
        #expect(chip("Daily limit", "24h") == nil)
        #expect(chip("Monthly spend", "30d") == nil)
        #expect(chip("Monthly limit", "28d") == nil)
        // Where the name doesn't say how long, the window does.
        #expect(chip("Session", "5h") == "5h")
        #expect(chip("Opus", "7d") == "7d")
        #expect(chip("5-hour limit", "7d") == "7d")
        #expect(chip("Weekly limit", "5h") == "5h")
        #expect(chip("Limit", nil) == nil)
        // "15-hour" doesn't say "5h".
        #expect(chip("15-hour limit", "5h") == "5h")
        #expect(chip("15-hour limit", "15h") == nil)
        // One it can't read is shown as sent, unless it is a word of the name.
        #expect(chip("Weekly limit", "rolling") == "rolling")
        #expect(chip("Rolling limit", "rolling") == nil)
        #expect(chip("Limit", "") == nil)
    }

    @Test func aResetTheLimitAboveSaidIsNotSaidAgain() {
        func limit(_ label: String, _ at: Int64?) -> UsageLimit { UsageLimit(label: label, percent: 10, resetsAt: at, window: "7d") }
        let t: Int64 = 1_800_000_000_000
        #expect(UsageLimit.freshResets([limit("5-hour limit", t), limit("Weekly limit", t + 86_400_000), limit("Weekly · Opus", t + 86_400_000 + 20_000)])
            == [true, true, false])
        #expect(UsageLimit.freshResets([limit("a", nil), limit("b", t), limit("c", t + 60_000)]) == [false, true, true])
        // Either side of a minute's turn, they are still one reset.
        #expect(UsageLimit.freshResets([limit("a", 59_999), limit("b", 60_001)]) == [true, false])
        // Only the limit right above: under another reset, the first one's is said again.
        #expect(UsageLimit.freshResets([limit("a", t), limit("b", t + 3_600_000), limit("c", t)]) == [true, true, true])
        #expect(UsageLimit.freshResets([limit("a", t), limit("b", t), limit("c", t)]) == [true, false, false])
        #expect(UsageLimit.freshResets([]).isEmpty)
    }

    // MARK: When a limit was read

    @Test func aLimitOlderThanTheOthersSaysSoItself() {
        let now = Int64(Date.now.timeIntervalSince1970 * 1000)
        let old = now - 3 * 3_600_000 - 5000
        let plain = UsageLimit(label: "5-hour limit", percent: 42)
        let kept = UsageLimit(label: "Weekly · Fable", percent: 12, asOf: old)
        // All read together: one line under the plan, as an older computer has it too.
        #expect(UsageAge.line(old, limits: [plain]) == "As of 3h ago")
        #expect(UsageAge.line(now, limits: [plain]) == "As of just now")
        #expect(UsageAge.line(nil, limits: [plain]) == nil)
        #expect(UsageAge.under(plain) == nil)
        // One left out of the last answer: it says its own time, and the plan says none.
        #expect(UsageAge.line(old, limits: [plain, kept]) == nil)
        #expect(UsageAge.under(kept) == "As of 3h ago")
        let resets = UsageLimit(label: "Weekly · Fable", percent: 12, resetsAt: now + 7_200_000 + 30_000, asOf: old)
        #expect(UsageAge.under(resets)?.hasPrefix("Resets ") == true && UsageAge.under(resets)?.hasSuffix(" · As of 3h ago") == true)
        // Its reset said by the limit above it, its age is still its own.
        #expect(UsageAge.under(resets, resets: false) == "As of 3h ago")
    }

    // MARK: The pencil

    @Test func aThreadWithAnUnsentMessageIsMarked() {
        let model = AppModel(drafts: DraftStore(url: nil))
        #expect(!model.leftUnsent("mac:t1"))
        model.composer("mac:t1").draft = "Not sent yet"
        #expect(model.leftUnsent("mac:t1") && !model.leftUnsent("mac:t2"))
        // On its way, it isn't left unsent; refused, it is again; taken, it's gone.
        let held = model.takeComposed("mac:t1")
        #expect(!model.leftUnsent("mac:t1"))
        model.sendSettled("mac:t1", restoring: held)
        #expect(model.leftUnsent("mac:t1"))
        _ = model.takeComposed("mac:t1")
        model.sendSettled("mac:t1", restoring: nil)
        #expect(!model.leftUnsent("mac:t1"))
        // Nothing but spaces is no message.
        model.composer("mac:t1").draft = "  \n"
        #expect(!model.leftUnsent("mac:t1"))
    }

    @Test func typingOnDoesntChangeWhoseDraftsThereAre() {
        let store = DraftStore(url: nil)
        store.set("a", "one")
        nonisolated(unsafe) var changes = 0
        withObservationTracking { _ = store.kept } onChange: { changes += 1 }
        store.set("a", "one more letter")
        #expect(changes == 0 && store.kept == ["a"])
        store.clear("a")
        #expect(changes == 1 && store.kept.isEmpty)
    }

    // MARK: Refused

    @Test func whatTheComputerRefusesIsPutBack() throws {
        let computer = RecordingBackend()
        let link = HostLink(paired: .demo, backend: computer)
        link.connection = .connected
        let model = AppModel(drafts: DraftStore(url: nil))
        model.allowSharing()
        model.links = [link]
        let (tid, project) = (link.qualified("t"), link.qualified("p"))
        var row = ThreadSummary(id: tid, title: "Retry the sync", project: ProjectRef(id: project, name: "Trail", hue: 210, monogram: "T"),
                                agent: AgentRef(key: "claude-code", name: "Claude Code"),
                                model: nil, modelLabel: nil, runState: .idle, needs: Needs(kind: .failed, text: "CI failed"),
                                section: .inbox, unseen: false, pinned: false, branch: nil, worktree: false, activity: nil,
                                workingSince: nil, updatedAt: 1, additions: 0, deletions: 0)
        row.checks = FailingChecks(url: "https://example.com/checks", failing: ["build"], bar: true)
        row.museUntil = 5_000
        model.threads = [row]
        func refuse() throws {
            model.handle(.error(re: try #require(computer.sent.last?.id), code: .conflict, message: "Trek is busy"), from: link)
        }
        model.dismissFailedChecks(tid)
        #expect(model.thread(tid)?.checks == nil && model.thread(tid)?.needs == nil, "gone at once")
        try refuse()
        #expect(model.thread(tid) == row)
        model.endMuseHour(tid)
        #expect(model.thread(tid)?.museUntil == nil)
        try refuse()
        #expect(model.thread(tid) == row)
        model.setSendsFailedChecks(project, true)
        #expect(model.thread(tid)?.checks?.auto == true)
        try refuse()
        #expect(model.thread(tid) == row)
        // A newer row stands.
        model.dismissFailedChecks(tid)
        model.threads[0].title = "Renamed meanwhile"
        try refuse()
        #expect(model.thread(tid)?.checks == nil && model.thread(tid)?.title == "Renamed meanwhile")
        // Compact can be pressed again.
        var again = false
        model.threadAction(tid, .compact) { again = true }
        try refuse()
        #expect(again)
    }

    // MARK: Run again

    @Test func cancelledChecksOfferToRunAgain() {
        var card = DemoMac.card("pr-cancelled")
        #expect(card.checksCancelled && card.actions == [.rerun])
        #expect(card.chipParts.state == "Checks cancelled")
        // Red checks, a refused merge and a finished pull request have their own words.
        for step in ["2 checks are failing", "Merge failed: 5 checks were cancelled"] {
            card.step = step
            #expect(!card.checksCancelled, "\(step)")
        }
        card.step = "1 check was cancelled"
        #expect(card.checksCancelled)
        card.phase = .merged
        #expect(!card.checksCancelled)
        #expect(DemoMac.cardAfter(.rerun, on: "pr-cancelled") == "pr-checking")
    }
}
