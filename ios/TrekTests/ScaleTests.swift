import CoreGraphics
import Testing
@testable import Trek

/// The one scale the app's corners come from (Design/Looks.swift).
struct ScaleTests {
    @Test func cornersAreFourSteps() {
        let steps = [Trek.Corner.small, .control, .card, .panel].map(\.rawValue)
        #expect(steps == [6, 10, 16, 22])
        #expect(steps == steps.sorted(), "each step is larger than the one before")
    }

    /// A small tile or a tag never turns into a circle or a pill, however round the look.
    @Test func aSmallShapeStaysASoftSquare() {
        // A 34-point tile in a look whose corners are 1.5 times the scale's: 15 would be nearly a circle.
        #expect(abs(SoftCorners.capped(15, in: CGSize(width: 34, height: 34)) - 13.6) < 0.001)
        // A tag one line high: 9 would be a pill, 6 fits as it is.
        #expect(abs(SoftCorners.capped(9, in: CGSize(width: 80, height: 19)) - 7.6) < 0.001)
        #expect(SoftCorners.capped(6, in: CGSize(width: 80, height: 19)) == 6)
        // A large card keeps the scale's corner.
        #expect(SoftCorners.capped(22, in: CGSize(width: 320, height: 200)) == 22)
    }
}
