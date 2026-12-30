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

    /// What a row waits on stands beside its title while it is short, and under it when it would
    /// leave the title a few letters (BasecampView's `TitleAndState`).
    @Test func longWordsGoUnderTheTitle() {
        // "Approval" beside a title that is cut a little: it stays beside.
        #expect(TitleAndState.beside(state: 58, title: 300, width: 300, gap: 6))
        // "CI failed: test (ios) and 1 more" beside the same title: under it.
        #expect(!TitleAndState.beside(state: 190, title: 300, width: 300, gap: 6))
        // On a wide row both fit whole, however long the words.
        #expect(TitleAndState.beside(state: 190, title: 300, width: 700, gap: 6))
    }
}
