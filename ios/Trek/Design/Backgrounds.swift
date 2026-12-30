import SwiftUI

// The Mac's background art on the phone (crates/trek-app/src/backgrounds.rs): the same four
// collections, cut to a phone's shape in Backgrounds.xcassets with the whole piece beside it for
// an iPad (ios/scripts/backgrounds.py).
//
// Art someone picked is the app's background: one picture across the whole window, behind every
// screen, never a picture in a box. Behind words it is the piece made calm for the look
// (`CalmArt`): its own pixels, their brightness pressed into what the look's text allows (4.5:1,
// and 3:1 for grey text, against every pixel), their hue kept. A screen with few words (a new thread,
// the empty pane) has the piece as it is, and the calm one only round its words. The user's Dim
// lies over both.
//
// Where it shows: the thread list is the phone's sidebar, a thread its chat. Art "across the
// chat" lies behind every screen; art "in the sidebar" (ASCII always) behind the thread list alone;
// art "behind a new thread" at the top of the lists and the new-thread sheet, fading into the
// ground, as the phone has always drawn the ridge.

/// A labelled group of pieces, as the Mac's gallery has them.
nonisolated enum ArtCollection: String, CaseIterable, Sendable {
    case classic, paintings, ascii, light

    var title: String {
        switch self {
        case .classic: "Classic"
        case .paintings: "Paintings"
        case .ascii: "ASCII"
        case .light: "Light"
        }
    }

    var note: String {
        switch self {
        case .classic: "Dithered ridges, wherever you put them."
        case .paintings: "Public-domain landscapes in Trek's colours, behind your threads and the chat."
        case .ascii: "Mountains drawn in text. Behind the thread list only: the chat stays plain."
        case .light: "Long-exposure light made of glyphs, behind your threads and the chat."
        }
    }

    /// Where a piece from here goes when it's picked; nil keeps the user's choice.
    var placement: ArtPlacement? {
        switch self {
        case .classic: nil
        case .paintings, .light: .chat
        case .ascii: .sidebar
        }
    }

    /// The pixel that asks the most of a scrim: the brightest of the Night files (`dark`), the
    /// darkest of the Paper ones (`Collection::extreme`; backgrounds.py holds the phone's files to
    /// it).
    func extreme(dark: Bool) -> UInt32 {
        switch (self, dark) {
        case (.paintings, true): 0xFF7A3D
        case (.paintings, false): 0x6A6058
        case (.ascii, true): 0xFF8448
        case (.ascii, false): 0x655A4E
        case (.light, true): 0xBEAAA0
        case (.light, false): 0x74604F
        case (.classic, true): 0xFFFFFF
        case (.classic, false): 0x000000
        }
    }
}

/// Where the art shows (the Mac's `BackgroundPlacement`, by the wire's names).
nonisolated enum ArtPlacement: String, CaseIterable, Sendable {
    /// Across the chat: behind the thread list and the thread.
    case chat
    /// Behind the sidebar: the thread list alone.
    case sidebar
    /// Behind a new thread: the top of the lists and the new-thread sheet.
    case newThread = "new_thread"

    var label: String {
        switch self {
        case .chat: "Everywhere"
        case .sidebar: "Thread list"
        case .newThread: "New thread"
        }
    }
}

/// One piece of built-in art.
nonisolated struct ArtPiece: Identifiable, Equatable, Hashable, Sendable {
    /// Its file's name in its collection (and the setting's id).
    var key: String
    var name: String
    var collection: ArtCollection
    /// Who made it, for a painting.
    var credit = ""

    /// The setting that names it: `builtin:dawn` for Classic, `builtin:<collection>/<key>` for
    /// the rest (as the Mac's).
    var spec: String { collection == .classic ? "builtin:\(key)" : "builtin:\(collection.rawValue)/\(key)" }
    var id: String { spec }
    /// Its image set: a Night and a Paper version, but for Classic's.
    var asset: String { "bg-\(collection.rawValue)-\(key)" }
    var thumbnail: String { asset + "-thumb" }

    /// Where across the whole piece its subject is (the phone's cut is taken round it,
    /// ios/scripts/backgrounds.py): a window narrower than the piece shows that part.
    var focus: Double {
        switch key {
        case "matterhorn", "oxbow": 0.64
        case "kauterskill": 0.22
        case "notch": 0.46
        case "green-river", "aosta": 0.6
        case "keelmen": 0.42
        case "merced": 0.36
        default: 0.5
        }
    }

    /// Every built-in piece, in the gallery's order.
    static let all: [ArtPiece] = [
        ArtPiece(key: "dawn", name: "Dawn", collection: .classic),
        ArtPiece(key: "night", name: "Night", collection: .classic),
        ArtPiece(key: "paper", name: "Paper", collection: .classic),
        ArtPiece(key: "matterhorn", name: "Matterhorn", collection: .paintings,
                 credit: "Albert Bierstadt, Sunrise on the Matterhorn (after 1875). The Metropolitan Museum of Art."),
        ArtPiece(key: "kauterskill", name: "Kauterskill", collection: .paintings,
                 credit: "Sanford Robinson Gifford, A Gorge in the Mountains (Kauterskill Clove) (1862). The Metropolitan Museum of Art."),
        ArtPiece(key: "oxbow", name: "Oxbow", collection: .paintings,
                 credit: "Thomas Cole, View from Mount Holyoke after a Thunderstorm (The Oxbow) (1836). The Metropolitan Museum of Art."),
        ArtPiece(key: "notch", name: "Notch", collection: .paintings,
                 credit: "Thomas Cole, A View of the Mountain Pass Called the Notch of the White Mountains (1839). National Gallery of Art."),
        ArtPiece(key: "green-river", name: "Green River", collection: .paintings,
                 credit: "Thomas Moran, Green River Cliffs, Wyoming (1881). National Gallery of Art."),
        ArtPiece(key: "aosta", name: "Aosta", collection: .paintings,
                 credit: "J. M. W. Turner, Valley of Aosta: Snowstorm, Avalanche, and Thunderstorm (1836–37). Art Institute of Chicago."),
        ArtPiece(key: "keelmen", name: "Moonlight", collection: .paintings,
                 credit: "J. M. W. Turner, Keelmen Heaving in Coals by Moonlight (1835). National Gallery of Art."),
        ArtPiece(key: "merced", name: "Merced", collection: .paintings,
                 credit: "Albert Bierstadt, Merced River, Yosemite Valley (1866). The Metropolitan Museum of Art."),
        ArtPiece(key: "ramp", name: "Ramp", collection: .ascii),
        ArtPiece(key: "braille", name: "Braille", collection: .ascii),
        ArtPiece(key: "halftone", name: "Halftone", collection: .ascii),
        ArtPiece(key: "dense", name: "Dense", collection: .ascii),
        ArtPiece(key: "led", name: "LED", collection: .ascii),
        ArtPiece(key: "streaks", name: "Streaks", collection: .light),
        ArtPiece(key: "aurora", name: "Aurora", collection: .light),
        ArtPiece(key: "window", name: "Window", collection: .light),
        ArtPiece(key: "switchbacks", name: "Switchbacks", collection: .light),
    ]

    /// The piece a setting names (`builtin:paintings/oxbow`, or a bare `builtin:oxbow`, as the
    /// Mac reads them), if it names one this version has.
    static func named(_ spec: String) -> ArtPiece? {
        guard spec.hasPrefix("builtin:") else { return nil }
        let name = String(spec.dropFirst("builtin:".count))
        return all.first { $0.spec == spec || $0.key == name }
    }
}

/// The art in use: which piece, where it shows, and how much it's dimmed beyond what the text
/// needs.
nonisolated struct ArtChoice: Equatable, Sendable {
    var piece: ArtPiece
    var placement: ArtPlacement
    var dim: Double

    /// Whether it lies behind `surface`, and how: full (under a scrim) or as the fading header.
    func shows(on surface: ArtSurface) -> ArtStyle? {
        // ASCII art is the sidebar's, wherever it's put.
        let placement = piece.collection == .ascii ? .sidebar : placement
        switch (placement, surface) {
        case (.chat, _): return .full
        case (.sidebar, .threadList): return .full
        case (.sidebar, _): return nil
        case (.newThread, .thread), (.newThread, .page): return nil
        case (.newThread, _): return .header
        }
    }
}

/// Where a backdrop is drawn.
enum ArtSurface {
    /// The thread list: the phone's sidebar.
    case threadList
    /// A thread's transcript: the phone's chat.
    case thread
    /// Basecamp and Notes.
    case pane
    /// The new-thread sheet.
    case newThread
    /// Every other screen (Settings, Study, Bots, what they open): art only when it's everywhere.
    case page
}

/// How much of the art a place shows.
enum ArtStrength {
    /// Behind words: the piece's own pixels, their colours made calm for the look (`CalmArt`).
    case calm
    /// Where little is written: the piece as it is. Its words stand on `overArt()`: the calm
    /// piece again, so the picture runs on through the words' ground and only its brightness
    /// gives way.
    case strong
}

enum ArtStyle {
    /// Edge to edge, under the scrim.
    case full
    /// At the top, fading into the ground.
    case header
}

/// The contrast the art leaves the text (`backgrounds.rs`'s `scrim`, `with_dim` and WCAG's maths).
nonisolated enum Scrim {
    /// Transcript text over art keeps WCAG AA for body text.
    static let textRatio = 4.5
    /// Grey text (times, counts, labels).
    static let mutedRatio = 3.0
    /// The most a scrim takes: the art nearly gone.
    static let most = 0.92

    /// The least alpha of `ground` over `art` (both `0xRRGGBB`) at which `text` keeps `ratio`.
    static func alpha(art: UInt32, ground: UInt32, text: UInt32, ratio: Double) -> Double {
        func reads(_ a: Double) -> Bool { contrast(rgb(text), mix(rgb(art), rgb(ground), a)) >= ratio }
        if reads(0) { return 0 }
        if !reads(most) { return most }
        var lo = 0.0, hi = most
        for _ in 0..<24 {
            let mid = (lo + hi) / 2
            if reads(mid) { hi = mid } else { lo = mid }
        }
        // Rounded up a little, so the text keeps its ratio after the GPU's rounding.
        return min(hi + 0.01, most)
    }

    /// The scrim `need`ed, with the user's Dim on top: Dim darkens the art further, it never
    /// takes away what the text needs.
    static func withDim(_ need: Double, _ dim: Double) -> Double {
        1 - (1 - min(max(need, 0), 1)) * (1 - min(max(dim, 0), 0.9))
    }

    /// The scrim over `choice`'s art on `ground` for `text` (4.5:1) and `muted` (3:1), Dim on top.
    static func over(_ choice: ArtChoice, dark: Bool, ground: UInt32, text: UInt32, muted: UInt32) -> Double {
        let extreme = choice.piece.collection.extreme(dark: dark)
        let need = max(alpha(art: extreme, ground: ground, text: text, ratio: textRatio),
                       alpha(art: extreme, ground: ground, text: muted, ratio: mutedRatio))
        return withDim(need, choice.dim)
    }

    static func rgb(_ hex: UInt32) -> [Double] {
        [Double((hex >> 16) & 0xFF) / 255, Double((hex >> 8) & 0xFF) / 255, Double(hex & 0xFF) / 255]
    }

    /// `art` with `ground` over it at `alpha`, as the GPU blends them.
    static func mix(_ art: [Double], _ ground: [Double], _ alpha: Double) -> [Double] {
        (0..<3).map { art[$0] * (1 - alpha) + ground[$0] * alpha }
    }

    static func luminance(_ c: [Double]) -> Double {
        func lin(_ v: Double) -> Double { v <= 0.04045 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4) }
        return 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
    }

    static func contrast(_ a: [Double], _ b: [Double]) -> Double {
        let la = luminance(a), lb = luminance(b)
        return (max(la, lb) + 0.05) / (min(la, lb) + 0.05)
    }

    static func contrast(_ a: UInt32, _ b: UInt32) -> Double { contrast(rgb(a), rgb(b)) }
}

/// The art behind a surface, as the look and Settings › Appearance have it: edge to edge, calm
/// behind words or as it is, or the fading header. Nothing when no art goes there, and nothing
/// with Reduce Transparency: the plain ground.
struct ArtBackdrop: View {
    var surface: ArtSurface
    /// The header's height, when it's the header.
    var height: CGFloat = 320
    /// Only art edge to edge (a section header's ground): never the fading header.
    var fullOnly = false
    var strength = ArtStrength.calm
    @Environment(\.accessibilityReduceTransparency) private var plain

    var body: some View {
        if !plain, let art = LookStore.shared.art, let style = art.shows(on: surface), style == .full || !fullOnly {
            switch style {
            case .full:
                ArtPicture(art: art, strength: strength)
            case .header:
                HeaderArt(art: art, height: height)
            }
        }
    }

    /// Whether art lies edge to edge behind `surface` now.
    @MainActor static func fills(_ surface: ArtSurface) -> Bool {
        !UIAccessibility.isReduceTransparencyEnabled && LookStore.shared.art?.shows(on: surface) == .full
    }

    /// The window's size: what edge-to-edge art is laid out across.
    fileprivate static var window: CGSize {
        #if DEBUG
        if let canvas = DebugCanvas.size { return canvas }
        #endif
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        return scene?.windows.first?.bounds.size ?? scene?.screen.bounds.size ?? CGSize(width: 390, height: 844)
    }
}

/// Art at the top of a screen, fading into its ground: what "New thread" as its place gives the
/// new thread screen and the top of the list. Beside an iPad's sidebar it is laid out across the
/// window, so the list and the pane show one picture and not the same one twice.
private struct HeaderArt: View {
    var art: ArtChoice
    var height: CGFloat
    @Environment(\.sharedBackdrop) private var across
    /// The picture's height across a window: one for both columns, or they wouldn't meet.
    private static let wide: CGFloat = 520
    /// How far down it reaches behind a list, whose rows begin at its top. A pane's heading
    /// stands lower, so there it reaches the pane's own height.
    private static let overRows: CGFloat = 300
    /// The first of a pane beside a list, over which the reach grows from the list's to its own.
    private static let ramp: CGFloat = 160

    var body: some View {
        Color.clear
            .frame(height: across ? Self.wide : height)
            // Its middle where it stands alone; across a window, the reader places its own part.
            .overlay {
                if across {
                    GeometryReader { g in
                        let frame = g.frame(in: .global), shown = g.drawnScale
                        Color.clear
                            .frame(width: ArtBackdrop.window.width, height: Self.wide)
                            .overlay { image }
                            .clipped()
                            .offset(x: -frame.minX / shown, y: -frame.minY / shown)
                    }
                } else {
                    image
                }
            }
            .clipped()
            .opacity(0.9)
            .mask {
                if across {
                    GeometryReader { g in reach(besideList: g.frame(in: .global).minX > 1) }
                } else {
                    Self.fade(height)
                }
            }
            .frame(maxHeight: .infinity, alignment: .top)
            .accessibilityHidden(true)
    }

    private var image: some View {
        Image(art.piece.asset)
            .resizable()
            .interpolation(.none)
            .scaledToFill()
            // Dim is the look's ground over the art here too, as on the Mac's new thread.
            .overlay(Trek.background.opacity(art.dim))
    }

    /// The picture fading out downwards, gone at `reach`.
    private static func fade(_ reach: CGFloat) -> some View {
        LinearGradient(stops: [.init(color: .black, location: 0), .init(color: .black.opacity(0.6), location: 0.55),
                               .init(color: .clear, location: 1)], startPoint: .top, endPoint: .bottom)
            .frame(height: reach)
            .frame(maxHeight: .infinity, alignment: .top)
    }

    /// One picture across a window, in this column's part of it. Beside a list the pane begins
    /// with the list's reach and grows to its own, so nothing steps where the columns meet.
    @ViewBuilder private func reach(besideList: Bool) -> some View {
        let own = min(height, Self.wide)
        if besideList, own > Self.overRows {
            ZStack {
                Self.fade(Self.overRows).mask { Self.side(.black, .clear) }
                // Added, not laid over: the two parts make one whole at every point of the ramp.
                Self.fade(own).mask { Self.side(.clear, .black) }.blendMode(.plusLighter)
            }
            .compositingGroup()
        } else {
            Self.fade(own)
        }
    }

    private static func side(_ from: Color, _ to: Color) -> some View {
        HStack(spacing: 0) {
            LinearGradient(colors: [from, to], startPoint: .leading, endPoint: .trailing).frame(width: ramp)
            to
        }
    }
}

/// A piece laid out across the whole window wherever it's drawn, so every part of it (a column,
/// the ground of a bar, a sheet, a held section header) is that part of the one picture.
struct ArtPicture: View {
    var art: ArtChoice
    var strength = ArtStrength.calm
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        let dark = scheme == .dark
        GeometryReader { g in
            let frame = g.frame(in: .global)
            let window = ArtBackdrop.window, shown = g.drawnScale
            let source = UIImage(named: art.piece.asset)?.size ?? CGSize(width: 692, height: 1500)
            let place = Self.place(source, in: window, focus: source.width > source.height ? art.piece.focus : 0.5)
            ZStack(alignment: .topLeading) {
                Color.clear
                picture(dark: dark, whole: source.width > source.height)
                    .frame(width: place.width, height: place.height)
                    .offset(x: place.minX, y: place.minY)
            }
            .frame(width: window.width, height: window.height, alignment: .topLeading)
            .clipped()
            // Dim: the ground over the art, all the way.
            .overlay(Trek.background.opacity(art.dim))
            .offset(x: -frame.minX / shown, y: -frame.minY / shown)
        }
        .ignoresSafeArea()
        .clipped()
        .accessibilityHidden(true)
    }

    @ViewBuilder private func picture(dark: Bool, whole: Bool) -> some View {
        if strength == .strong {
            // Pixel art is drawn as it is; only Light's glows are smoothed.
            Image(art.piece.asset)
                .resizable()
                .interpolation(art.piece.collection == .light ? .medium : .none)
        } else {
            let c = LookStore.shared.colors
            let block = art.piece.collection.block(pad: whole)
            let calm = CalmArtStore.shared.image(CalmArt.Spec(
                asset: art.piece.asset, dark: dark, pad: whole, ground: c.background.rgb(dark: dark), text: c.foreground.rgb(dark: dark),
                muted: c.muted.rgb(dark: dark), block: block, tone: ArtTuning.tone))
            ZStack {
                if let calm {
                    // Its pixels drawn as they are, each one a colour within the limit. A glow, and
                    // ASCII's round dots (square pixels made crosses of them), are drawn larger
                    // without sharpening: an edge made crisper than the calm piece has it would
                    // pass the limit the piece was made to.
                    let square = block > 0 && art.piece.collection != .ascii
                    Image(uiImage: calm).resizable().interpolation(square ? .none : .medium).transition(.opacity)
                }
            }
            .animation(.easeOut(duration: 0.25), value: calm != nil)
        }
    }

    /// Where a picture `source` in size lies to fill `window`, the part at `focus` across it as
    /// near the middle as its edges allow.
    nonisolated static func place(_ source: CGSize, in window: CGSize, focus: Double) -> CGRect {
        guard source.width > 0, source.height > 0 else { return CGRect(origin: .zero, size: window) }
        let scale = max(window.width / source.width, window.height / source.height)
        let size = CGSize(width: source.width * scale, height: source.height * scale)
        let x = min(max(size.width * focus - window.width / 2, 0), size.width - window.width)
        return CGRect(x: -x, y: -(size.height - window.height) / 2, width: size.width, height: size.height)
    }
}

nonisolated extension ArtCollection {
    /// How many of a file's pixels make one of the art's own, which its calm piece keeps: a
    /// painting's iPad file is drawn in blocks of five by five (`CalmArtTests`); every other
    /// file is kept pixel for pixel. None for Light, whose glows have no pixels to keep.
    func block(pad: Bool) -> Int {
        switch self {
        case .light: 0
        case .paintings: pad ? 5 : 1
        case .classic, .ascii: 1
        }
    }
}

/// The calm piece's tone, which a DEBUG build takes from its launch arguments to try others.
enum ArtTuning {
    static let tone: CalmArt.Tone = {
        var tone = CalmArt.Tone()
        #if DEBUG
        let d = UserDefaults.standard
        if let v = d.string(forKey: "TrekArtGamma").flatMap(Double.init) { tone.gamma = v }
        if let v = d.string(forKey: "TrekArtShoulder").flatMap(Double.init) { tone.shoulder = v }
        #endif
        return tone
    }()
}

extension Trek {
    /// Under a card's own faint fill wherever art may lie behind it: the look's ground, so the
    /// card is solid, the art frames it, and its words are read against the look's colour alone.
    /// Nothing without art, where the faint fill already lies on that ground.
    @MainActor static var underCard: Color { LookStore.shared.art == nil ? .clear : background }
}

/// A screen's ground: the look's colour, and the art where it lies behind every screen, as that
/// part of the window's one picture. For a whole screen, a sheet, or the ground of a bar that hides
/// what scrolls under it.
struct PageGround: View {
    var color: Color = Trek.background
    var surface = ArtSurface.page

    var body: some View {
        ZStack {
            color
            ArtBackdrop(surface: surface, fullOnly: true)
        }
        .ignoresSafeArea()
        .accessibilityHidden(true)
    }
}

/// The ground of a screen with little written on it (a new thread, the empty pane): the piece as
/// it is, coming in softly below the status bar and, beside an iPad's sidebar, from its edge, so
/// the calm ground of the list runs out into it with no line between.
struct QuietGround: View {
    var surface = ArtSurface.pane
    @Environment(\.sharedBackdrop) private var beside
    /// How far below the bar the art comes to its full strength.
    static let fade: CGFloat = 96

    var body: some View {
        // The bars over it (the status bar, the title's) are its top safe area: the title is read,
        // so the art stays calm down to their foot, on a tall screen as on a short one.
        GeometryReader { geo in
            ZStack {
                PageGround(surface: surface)
                ArtBackdrop(surface: surface, fullOnly: true, strength: .strong)
                    .mask {
                        VStack(spacing: 0) {
                            Color.clear.frame(height: geo.safeAreaInsets.top)
                            LinearGradient(colors: [.clear, .black], startPoint: .top, endPoint: .bottom).frame(height: Self.fade)
                            Color.black
                        }
                        .ignoresSafeArea()
                    }
                    .mask { BesideSidebarFade(on: beside) }
            }
            .ignoresSafeArea()
        }
        .accessibilityHidden(true)
    }
}

/// A mask for art that begins at an iPad's sidebar: it comes in over the first of the pane, so
/// no edge stands where the sidebar's calmer ground ends.
struct BesideSidebarFade: View {
    var on: Bool
    /// It runs out to the window's edges by itself. Not where it is placed at the pane's start
    /// in a picture that runs on under the sidebar: there it must begin where it is put.
    var reaches = true

    var body: some View {
        HStack(spacing: 0) {
            if on {
                LinearGradient(stops: [.init(color: .clear, location: 0), .init(color: .black.opacity(0.5), location: 0.55),
                                       .init(color: .black, location: 1)], startPoint: .leading, endPoint: .trailing)
                    .frame(width: 160)
            }
            Color.black
        }
        .ignoresSafeArea(edges: reaches ? .all : [])
    }
}

/// The calm piece in its place in the picture, running out softly at its edges: the ground of the
/// words on a quiet screen (`QuietGround`), so they read and nothing is boxed.
struct ArtPlate: View {
    var surface = ArtSurface.pane
    /// How far in from its edges it is whole.
    var reach: CGFloat = 36
    /// It runs out upwards and downwards only (it is laid from side to side of a narrow screen,
    /// where a pool's sides would show).
    var band = false

    var body: some View {
        // No reach: the screen's ground is calm already, and there is nothing to run out into.
        if reach > 0, ArtBackdrop.fills(surface) {
            PageGround(surface: surface)
                .mask {
                    if band {
                        VStack(spacing: 0) {
                            LinearGradient(colors: [.clear, .black], startPoint: .top, endPoint: .bottom).frame(height: reach)
                            Color.black
                            LinearGradient(colors: [.black, .clear], startPoint: .top, endPoint: .bottom).frame(height: reach)
                        }
                    } else {
                        // Whole under the words (two and a half blur widths in from where it thins),
                        // gone at its edge: a slow change with no line to see.
                        RoundedRectangle(cornerRadius: reach, style: .continuous)
                            .padding(reach * 0.5)
                            .blur(radius: reach * 0.2)
                    }
                }
                .allowsHitTesting(false)
        }
    }
}

extension View {
    /// Words on a quiet screen's art: an `ArtPlate` behind them, `reach` past them on every side.
    /// `band`: across the whole width instead (a phone), running out above and below the words.
    func overArt(_ surface: ArtSurface = .pane, reach: CGFloat = 36, band: Bool = false) -> some View {
        background {
            ArtPlate(surface: surface, reach: reach, band: band)
                .padding(.vertical, -reach)
                // A band reaches past both sides of any phone; what holds it clips it.
                .padding(.horizontal, band ? -600 : -reach)
        }
    }
}
