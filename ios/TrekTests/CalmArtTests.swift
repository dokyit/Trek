import Foundation
import SwiftUI
import Testing
import UIKit
@testable import Trek

/// The art behind words (`CalmArt`): a piece's own pixels, none merged, and every one of them,
/// made calm for a look, leaves that look's text 4.5:1 and its grey text 3:1. Measured on the
/// pixels that are drawn, not on one colour said to be the worst.
@MainActor
struct CalmArtTests {
    /// The piece's file for a phone or an iPad, Night or Paper, as the app loads it.
    private func source(_ piece: ArtPiece, dark: Bool, pad: Bool) throws -> CGImage {
        let traits = UITraitCollection { t in
            t.userInterfaceStyle = dark ? .dark : .light
            t.userInterfaceIdiom = pad ? .pad : .phone
        }
        return try #require(UIImage(named: piece.asset, in: Bundle.main, compatibleWith: traits)?.cgImage, "\(piece.asset)")
    }

    /// The piece at a size small enough to try every look: the limit holds pixel by pixel, at any
    /// size. One pixel in a hundred of a piece whose pixels are kept, none mixed; a glow smoothed.
    private func small(_ image: CGImage, smooth: Bool) throws -> (pixels: [Float], width: Int) {
        let width = max(24, image.width / 10), height = max(24, image.height / 10)
        return (try #require(CalmArt.pixels(of: image, width: width, height: height, smooth: smooth)), width)
    }

    @Test(arguments: Look.builtIn)
    func everyPixelOfEveryPieceLeavesTheTextItsRatio(look: Look) throws {
        let c = LookColors(look)
        for piece in ArtPiece.all {
            for dark in [true, false] {
                for pad in [true, false] {
                    let block = piece.collection.block(pad: pad)
                    let from = try small(source(piece, dark: dark, pad: pad), smooth: block == 0)
                    let text = c.foreground.rgb(dark: dark), muted = c.muted.rgb(dark: dark)
                    let spec = CalmArt.Spec(asset: piece.asset, dark: dark, pad: pad, ground: c.background.rgb(dark: dark), text: text,
                                            muted: muted, block: block)
                    let calm = CalmArt.calm(from.pixels, width: from.width, spec: spec)
                    // As drawn: eight bits a colour.
                    let drawn = calm.map { ($0 * 255).rounded() / 255 }
                    let where_ = "\(look.id) \(piece.key) dark=\(dark) pad=\(pad)"
                    // A look whose own ground is under the rule can't be helped by its art.
                    let own = Scrim.contrast(muted, c.background.rgb(dark: dark))
                    #expect(CalmArt.leastContrast(of: text, over: drawn) >= 4.5, "\(where_)")
                    #expect(CalmArt.leastContrast(of: muted, over: drawn) >= min(3, own - 0.01), "\(where_)")
                }
            }
        }
    }

    /// What lies behind words is the painting's own pixels in calm's colours: one for each block
    /// of five in an iPad's file, none mixed, and every one leaves the text its ratio.
    @Test(arguments: Look.builtIn)
    func aPaintingsOwnPixelsLeaveTheTextItsRatio(look: Look) throws {
        let c = LookColors(look)
        for piece in ArtPiece.all where piece.collection == .paintings {
            for dark in [true, false] {
                let file = try source(piece, dark: dark, pad: true)
                let block = piece.collection.block(pad: true)
                #expect(block == 5 && file.width % block == 0 && file.height % block == 0, "\(piece.asset)")
                let width = file.width / block, height = file.height / block
                let own = try #require(CalmArt.pixels(of: file, width: width, height: height, smooth: false))
                let text = c.foreground.rgb(dark: dark), muted = c.muted.rgb(dark: dark)
                let spec = CalmArt.Spec(asset: piece.asset, dark: dark, pad: true, ground: c.background.rgb(dark: dark), text: text,
                                        muted: muted, block: block)
                let drawn = CalmArt.calm(own, width: width, spec: spec).map { ($0 * 255).rounded() / 255 }
                let ownRatio = Scrim.contrast(muted, c.background.rgb(dark: dark))
                #expect(CalmArt.leastContrast(of: text, over: drawn) >= 4.5, "\(look.id) \(piece.key) dark=\(dark)")
                #expect(CalmArt.leastContrast(of: muted, over: drawn) >= min(3, ownRatio - 0.01), "\(look.id) \(piece.key) dark=\(dark)")
            }
        }
    }

    /// Those pixels are the painting's own: each is the colour of the file's pixel at the middle
    /// of its block, so the calm piece lines up with the painting as it is on a quiet screen.
    @Test func theCalmPixelsAreThePaintingsOwn() throws {
        for piece in ArtPiece.all where piece.collection == .paintings {
            let file = try source(piece, dark: true, pad: true)
            let block = piece.collection.block(pad: true), width = file.width / block, height = file.height / block
            let own = try #require(CalmArt.pixels(of: file, width: width, height: height, smooth: false))
            let whole = try #require(CalmArt.pixels(of: file, width: file.width, height: file.height, smooth: false))
            for at in [(0, 0), (width / 2, height / 2), (width - 1, height - 1), (width / 3, height * 2 / 3), (7, height - 9)] {
                let mine = 3 * (at.1 * width + at.0), theirs = 3 * ((at.1 * block + block / 2) * file.width + at.0 * block + block / 2)
                #expect(Array(own[mine..<mine + 3]) == Array(whole[theirs..<theirs + 3]), "\(piece.asset) \(at)")
            }
        }
    }

    /// The calm piece as the app makes it (`CalmArt.render`) for an iPad: a painting's is one pixel
    /// for each block of its file, Classic's every pixel of its file, and the text keeps its ratio.
    @Test func anIPadsCalmPieceIsMadeFromItsOwnPixels() throws {
        let c = LookColors(.console)
        let text = c.foreground.rgb(dark: true), muted = c.muted.rgb(dark: true)
        for piece in ArtPiece.all where piece.collection == .paintings || piece.collection == .classic {
            let file = try source(piece, dark: true, pad: true)
            let block = piece.collection.block(pad: true)
            let spec = CalmArt.Spec(asset: piece.asset, dark: true, pad: true, ground: c.background.rgb(dark: true), text: text,
                                    muted: muted, block: block)
            let made = try #require(CalmArt.render(file, spec: spec), "\(piece.asset)")
            #expect(made.width == file.width / block && made.height == file.height / block, "\(piece.asset)")
            let step = max(1, made.width / 480)
            let drawn = try #require(CalmArt.pixels(of: made, width: made.width / step, height: made.height / step, smooth: false))
            #expect(CalmArt.leastContrast(of: text, over: drawn) >= 4.5, "\(piece.key)")
            #expect(CalmArt.leastContrast(of: muted, over: drawn) >= min(3, Scrim.contrast(muted, c.background.rgb(dark: true)) - 0.01), "\(piece.key)")
        }
    }

    /// The calm piece as the app makes it (`CalmArt.render`), for a phone's cut and for Classic
    /// art, whose files aren't blocks: every pixel of the file kept, and the text keeps its ratio.
    @Test func aPhonesAndClassicOwnPixelsLeaveTheTextItsRatio() throws {
        for piece in ArtPiece.all where piece.collection == .paintings || piece.collection == .classic {
            for (dark, look) in [(true, Look.console), (false, Look.trek)] {
                let c = LookColors(look)
                let file = try source(piece, dark: dark, pad: false)
                let text = c.foreground.rgb(dark: dark), muted = c.muted.rgb(dark: dark)
                #expect(piece.collection.block(pad: false) == 1)
                let spec = CalmArt.Spec(asset: piece.asset, dark: dark, pad: false, ground: c.background.rgb(dark: dark), text: text,
                                        muted: muted, block: 1)
                let made = try #require(CalmArt.render(file, spec: spec), "\(piece.asset)")
                #expect(made.width == file.width && made.height == file.height, "\(piece.asset)")
                // One pixel in sixteen, none mixed: enough to catch a wrong path, quick enough to run.
                let drawn = try #require(CalmArt.pixels(of: made, width: made.width / 4, height: made.height / 4, smooth: false))
                let ownRatio = Scrim.contrast(muted, c.background.rgb(dark: dark))
                #expect(CalmArt.leastContrast(of: text, over: drawn) >= 4.5, "\(look.id) \(piece.key) dark=\(dark)")
                #expect(CalmArt.leastContrast(of: muted, over: drawn) >= min(3, ownRatio - 0.01), "\(look.id) \(piece.key) dark=\(dark)")
            }
        }
    }

    /// A glow has no pixels to keep: its calm piece is made smaller and smooth, and it too leaves
    /// the text its ratio as the app makes it.
    @Test func aGlowIsMadeSmallerAndLeavesTheTextItsRatio() throws {
        let piece = try #require(ArtPiece.all.first { $0.collection == .light })
        #expect(piece.collection.block(pad: true) == 0 && piece.collection.block(pad: false) == 0)
        for (dark, look) in [(true, Look.console), (false, Look.trek)] {
            let c = LookColors(look)
            let file = try source(piece, dark: dark, pad: true)
            let text = c.foreground.rgb(dark: dark), muted = c.muted.rgb(dark: dark)
            let spec = CalmArt.Spec(asset: piece.asset, dark: dark, pad: true, ground: c.background.rgb(dark: dark), text: text,
                                    muted: muted, block: 0)
            let made = try #require(CalmArt.render(file, spec: spec), "\(piece.asset)")
            #expect(made.width == Int((Double(file.width) / CalmArt.shrink).rounded()), "\(piece.asset)")
            let drawn = try #require(CalmArt.pixels(of: made, width: made.width / 2, height: made.height / 2, smooth: false))
            let ownRatio = Scrim.contrast(muted, c.background.rgb(dark: dark))
            #expect(CalmArt.leastContrast(of: text, over: drawn) >= 4.5, "\(look.id) \(piece.key) dark=\(dark)")
            #expect(CalmArt.leastContrast(of: muted, over: drawn) >= min(3, ownRatio - 0.01), "\(look.id) \(piece.key) dark=\(dark)")
        }
    }

    /// Calm is not gone: a painting keeps a spread of tones and its colour.
    @Test func aCalmPaintingStillShowsAndKeepsItsColour() throws {
        let piece = try #require(ArtPiece.named("builtin:paintings/aosta"))
        let c = LookColors(.console)
        let from = try small(source(piece, dark: true, pad: true), smooth: false)
        let spec = CalmArt.Spec(asset: piece.asset, dark: true, pad: true, ground: c.background.rgb(dark: true),
                                text: c.foreground.rgb(dark: true), muted: c.muted.rgb(dark: true), block: piece.collection.block(pad: true))
        let calm = CalmArt.calm(from.pixels, width: from.width, spec: spec)
        var lums: [Double] = [], warm = 0
        for i in stride(from: 0, to: calm.count, by: 3) {
            lums.append(Scrim.luminance([Double(calm[i]), Double(calm[i + 1]), Double(calm[i + 2])]))
            // The painting's orange: red well over blue.
            if calm[i] > calm[i + 2] * 1.6, calm[i] > 0.12 { warm += 1 }
        }
        lums.sort()
        let ground = Scrim.luminance(Scrim.rgb(c.background.rgb(dark: true)))
        let limit = CalmArt.limit(text: c.foreground.rgb(dark: true), muted: c.muted.rgb(dark: true), dark: true)
        #expect(lums[lums.count * 9 / 10] > ground + (limit - ground) * 0.5, "its lights use the room the text leaves")
        #expect(lums[lums.count / 10] < ground + (limit - ground) * 0.35, "and its darks stay dark")
        #expect(warm > lums.count / 50, "its orange is still orange")
    }

    /// The limit follows the look's text: fainter grey text leaves the art less room.
    @Test func theLimitFollowsTheText() {
        let bright = CalmArt.limit(text: 0xE4E4E7, muted: 0x9A9AA2, dark: true)
        let faint = CalmArt.limit(text: 0xE4E4E7, muted: 0x6A6A72, dark: true)
        #expect(faint < bright)
        let pale = CalmArt.limit(text: 0x1A1A1C, muted: 0x8A8884, dark: false)
        let firm = CalmArt.limit(text: 0x1A1A1C, muted: 0x5E5C58, dark: false)
        #expect(pale > firm, "paler grey text needs a lighter ground")
    }

    /// A piece fills the window whatever its shape, and the part worth seeing stays in it.
    @Test func aPieceFillsTheWindowRoundItsSubject() {
        let piece = CGSize(width: 2400, height: 1500)
        for window in [CGSize(width: 1180, height: 820), CGSize(width: 820, height: 1180), CGSize(width: 1366, height: 1024), CGSize(width: 507, height: 1180)] {
            for focus in [0.22, 0.5, 0.64] {
                let r = ArtPicture.place(piece, in: window, focus: focus)
                #expect(r.minX <= 0.5 && r.minY <= 0.5 && r.maxX >= window.width - 0.5 && r.maxY >= window.height - 0.5, "never half empty: \(window)")
                let subject = r.minX + r.width * focus
                #expect(subject >= 0 && subject <= window.width, "the subject is on screen: \(window) \(focus)")
                // In the middle wherever the piece has room either side of it.
                if r.width * focus > window.width / 2, r.width * (1 - focus) > window.width / 2 {
                    #expect(abs(subject - window.width / 2) < 1)
                }
            }
        }
    }

    /// An iPad is given the wide cut of each piece, whichever way up it is held: the tall cut is
    /// the phone's, and would be stretched across a window. (ASCII art is the sidebar's, a tall
    /// column on every device.)
    @Test func anIPadGetsTheWideCut() throws {
        for piece in ArtPiece.all where piece.collection != .ascii {
            for dark in [true, false] {
                let wide = try source(piece, dark: dark, pad: true)
                #expect(wide.width > wide.height, "\(piece.asset) \(dark ? "dark" : "light")")
            }
        }
    }

    /// Art fills every screen only when it's put everywhere; the other choices stay as they were.
    @Test func whereTheArtShows() throws {
        let painting = try #require(ArtPiece.named("builtin:paintings/aosta"))
        let everywhere = ArtChoice(piece: painting, placement: .chat, dim: 0)
        for surface in [ArtSurface.threadList, .thread, .pane, .newThread, .page] {
            #expect(everywhere.shows(on: surface) == .full)
        }
        let sidebar = ArtChoice(piece: painting, placement: .sidebar, dim: 0)
        #expect(sidebar.shows(on: .threadList) == .full)
        #expect(sidebar.shows(on: .page) == nil && sidebar.shows(on: .thread) == nil)
        let top = ArtChoice(piece: painting, placement: .newThread, dim: 0)
        #expect(top.shows(on: .page) == nil, "Settings gets no ridge of its own")
        #expect(top.shows(on: .pane) == .header)
    }
}
