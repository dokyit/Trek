import Testing
@testable import Trek

/// Which range's numbers Basecamp keeps on screen while another is read (BasecampView).
struct BasecampRangeTests {
    @Test func aPickHoldsTheRangeWhoseNumbersWereShown() {
        var held = HeldRange()
        #expect(held.range == nil)
        held.pick(from: .today, shown: true)
        #expect(held.range == .today)
    }

    /// Today is read; This week is picked, then All time before the week arrives. The week was
    /// never on screen, so today's numbers are still the ones held.
    @Test func twoQuickPicksKeepTheNumbersShownLast() {
        var held = HeldRange()
        held.pick(from: .today, shown: true)
        held.pick(from: .week, shown: false)
        #expect(held.range == .today)
        held.pick(from: .all, shown: true)
        #expect(held.range == .all)
    }
}
