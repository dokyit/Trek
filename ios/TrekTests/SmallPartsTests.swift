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
