import SwiftUI
import Testing
@testable import Trek

/// The rules Trek's glass keeps (Design/Glass.swift).
@MainActor
struct GlassTests {
    /// The message box's corner follows its buttons: half a face (34) and how far it stands in (5).
    @Test func composerButtonsShareItsCorner() {
        #expect(GlassLook.corner == CGFloat(34) / 2 + 5)
    }

    /// What's behind the composer is a solid ground wherever seeing through would cost legibility
    /// or battery, and only there.
    @Test func groundIsSolidWhenAsked() {
        #expect(!GlassGround.isSolid(opaque: false, contrast: .standard, saving: false))
        #expect(GlassGround.isSolid(opaque: true, contrast: .standard, saving: false), "Reduce Transparency")
        #expect(GlassGround.isSolid(opaque: false, contrast: .increased, saving: false), "Increase Contrast")
        #expect(GlassGround.isSolid(opaque: false, contrast: .standard, saving: true), "Low Power Mode")
    }

    /// With Reduce Motion glass fades rather than springs.
    @Test func reduceMotionFades() {
        #expect(Animation.glass(false) == .easeOut(duration: 0.18))
        #expect(Animation.glass(true) != Animation.glass(false))
    }
}
