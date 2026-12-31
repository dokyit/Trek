import SwiftUI
import UIKit

// Trek's palette (docs/COLOUR.md): Night in dark mode (navy), Paper in light (cool white). Ember
// means "needs you", and is Send with the actions on what needs you. Working is calm blue and
// moves; a warning that can wait is ink with its words or icon; red is for what broke; each
// project has a colour of its own.

nonisolated extension Color {
    /// A colour that follows the scheme: `provider(dark)`. Every dynamic colour is made here.
    /// SwiftUI resolves them on its render thread (`com.apple.SwiftUI.AsyncRenderer`) while
    /// something animates, and a `UIColor { … }` closure written in the app's default isolation is
    /// main-actor isolated and traps there: the phone did, flung through a transcript's file
    /// chips. This closure is nonisolated and the provider `@Sendable`, so neither can be.
    static func dynamic(_ provider: @escaping @Sendable (_ dark: Bool) -> UIColor) -> Color {
        Color(uiColor: UIColor { provider($0.userInterfaceStyle == .dark) })
    }

    init(hex: UInt32, alpha: Double = 1) {
        self.init(.sRGB, red: Double((hex >> 16) & 0xFF) / 255, green: Double((hex >> 8) & 0xFF) / 255,
                  blue: Double(hex & 0xFF) / 255, opacity: alpha)
    }

    init(light: UInt32, dark: UInt32) {
        self = .dynamic { $0 ? UIColor(hex: dark) : UIColor(hex: light) }
    }

    /// HSL like the desktop's `hsla()`, with a light and a dark lightness.
    static func hsl(_ hue: Double, _ s: Double, light: Double, dark: Double) -> Color {
        .dynamic { UIColor(hue: hue, saturation: s, lightness: $0 ? dark : light) }
    }
}

nonisolated extension UIColor {
    convenience init(hex: UInt32) {
        self.init(red: CGFloat((hex >> 16) & 0xFF) / 255, green: CGFloat((hex >> 8) & 0xFF) / 255,
                  blue: CGFloat(hex & 0xFF) / 255, alpha: 1)
    }

    convenience init(hue: Double, saturation s: Double, lightness l: Double) {
        let c = (1 - abs(2 * l - 1)) * s
        let x = c * (1 - abs((hue * 6).truncatingRemainder(dividingBy: 2) - 1))
        let m = l - c / 2
        let (r, g, b): (Double, Double, Double) = switch Int(hue * 6) % 6 {
        case 0: (c, x, 0)
        case 1: (x, c, 0)
        case 2: (0, c, x)
        case 3: (0, x, c)
        case 4: (x, 0, c)
        default: (c, 0, x)
        }
        self.init(red: r + m, green: g + m, blue: b + m, alpha: 1)
    }
}

// The look's colours (`LookStore`, Design/Looks.swift): Trek's own are taken from the Mac's theme
// (crates/trek-app/assets/themes/trek.json), a theme's from its file. Read in a view's body, they
// redraw it when the look changes. Status colours (crates/trek-app/src/palette.rs) are Trek's in
// every theme, as on the Mac: (Paper, Night).
enum Trek {
    private static var paint: Paint { LookStore.shared.paint }

    static var background: Color { paint.background }
    /// Behind grouped lists (Settings): the Mac's sidebar, so the rows' cards stand out.
    static var grouped: Color { paint.grouped }
    /// A row's card in a grouped list (`CardForm`, `CardList`).
    static var row: Color { paint.row }
    /// Cards and tool blocks (`muted.background`).
    static var surface: Color { paint.surface }
    /// Popovers and cards that float over content (`popover.background`).
    static var elevated: Color { paint.elevated }
    static var border: Color { paint.border }
    static var foreground: Color { paint.foreground }
    static var muted: Color { paint.muted }
    /// Ember, the same in every look: what needs you (as a dot, mark, icon or wash) and the one
    /// main button's fill.
    static var ember: Color { paint.ember }
    /// Text on an ember fill (`primary.foreground`).
    static var onEmber: Color { paint.onEmber }
    /// Ember as words: a shade darker on Paper so it passes at body size.
    static var emberInk: Color { paint.emberInk }
    /// The look's own accent (the ink in Trek's own): what's picked or switched on. Never what
    /// needs you, which is always ember.
    static var accent: Color { paint.accent }
    /// Text on the accent: white on ink, ink on Night's near-white.
    static var onAccent: Color { paint.onAccent }
    /// Links in answers: the accent, a shade darker on Paper so it reads at body size.
    static var link: Color { paint.link }
    static let sunrise = LinearGradient(colors: [Color(hex: 0xFF4D2E), Color(hex: 0xFF8A3D), Color(hex: 0xFFC56B)],
                                        startPoint: .bottomLeading, endPoint: .topTrailing)

    // Status. Paper's are dark enough to read as small text.
    /// Work going on: calm blue (the Mac's `trek_palette::WORKING`), with a breath or spinner
    /// saying it's live.
    static let working = Color(light: 0x2563C9, dark: 0x7DB3FF)
    /// A filled button that destroys something, with white text on it (the Mac's
    /// `danger.background`: 4.5:1 under white, which `failed` isn't in Night).
    static let danger = Color(hex: 0xD93A3F)
    /// Anything waiting on you (an approval, a question, a plan to review, a secret asked, a cut-off
    /// turn), as words: ember's ink, so they read on Paper. Its dots and icons take plain `ember`
    /// (`StatusLook.markColor`).
    static var needsYou: Color { emberInk }
    /// A warning that doesn't need you yet (usage nearing a limit, unencrypted, connecting,
    /// conflicts): the primary ink, not muted, with its icon or words saying what. Red is for
    /// what broke.
    static var caution: Color { foreground }
    static let indigo = Color(light: 0x5B5BD6, dark: 0x8B8CFF)
    /// Plan mode (the switch), not a plan waiting on you: that's `needsYou`.
    static let plan = indigo
    /// Teal, for charts and lanes: the series slot ember and amber used to take.
    static let teal = Color(light: 0x0F766E, dark: 0x2DD4BF)
    static let done = Color(light: 0x177D4E, dark: 0x3FCF8E)
    static let failed = Color(light: 0xCC343A, dark: 0xFF5A5F)
    /// Work running in the background.
    static let sky = Color(light: 0x2B6CC4, dark: 0x5AA9FF)
    static let additions = done
    static let deletions = failed

    static let mono = Font.code(.footnote)
}

// MARK: Type

/// The Mac's faces, bundled (OFL): Inter for the interface, JetBrains Mono NL for code, paths and
/// commands, and Spectral, the serif a theme may set the conversation (or everything) in. A theme
/// picks the interface's and the conversation's (`Look`); code is always JetBrains Mono. All grow
/// with Dynamic Type from the text style they stand in for.
nonisolated enum TrekFont {
    static let ui = "Inter"
    static let code = "JetBrains Mono NL"
    static let serif = "Spectral"

    /// The point size of `style` at the Default text size (UIKit's).
    static func size(_ style: Font.TextStyle) -> CGFloat {
        switch style {
        case .largeTitle: 34
        case .title: 28
        case .title2: 22
        case .title3: 20
        case .headline, .body: 17
        case .callout: 16
        case .subheadline: 15
        case .footnote: 13
        case .caption: 12
        case .caption2: 11
        default: 17
        }
    }

    /// Navigation titles in the look's interface face too (Inter in Trek's own): UIKit draws
    /// them, so SwiftUI's font doesn't reach them. Bars made after a change take it.
    @MainActor static func styleBars(_ look: Look = LookStore.shared.look) {
        let bar = UINavigationBar.appearance()
        let scale = look.uiScale
        if let large = UIFont(name: look.uiFont.postScript(.bold), size: 34 * scale) {
            bar.largeTitleTextAttributes = [.font: UIFontMetrics(forTextStyle: .largeTitle).scaledFont(for: large)]
        }
        if let title = UIFont(name: look.uiFont.postScript(.semibold), size: 17 * scale) {
            bar.titleTextAttributes = [.font: UIFontMetrics(forTextStyle: .headline).scaledFont(for: title)]
        }
        // The tab bar's labels too (Console's are monospace).
        let tab = UIFont(name: look.uiFont.postScript(.medium), size: 10 * scale)
        if let tab {
            let item = UITabBarItem.appearance()
            for state in [UIControl.State.normal, .selected] {
                item.setTitleTextAttributes([.font: tab], for: state)
            }
        }
        // Appearance proxies reach bars made from now on: the ones on screen take it here.
        let navBar = UINavigationBar.appearance()
        func restyle(_ view: UIView) {
            if let bar = view as? UINavigationBar {
                bar.titleTextAttributes = navBar.titleTextAttributes
                bar.largeTitleTextAttributes = navBar.largeTitleTextAttributes
            }
            if let bar = view as? UITabBar, let tab {
                for item in bar.items ?? [] {
                    for state in [UIControl.State.normal, .selected] { item.setTitleTextAttributes([.font: tab], for: state) }
                }
            }
            view.subviews.forEach(restyle)
        }
        for scene in UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }) {
            scene.windows.forEach(restyle)
        }
    }
}

extension Font {
    /// The interface's face (Inter in Trek's own look) in place of a text style
    /// (`.ui(.subheadline)` for `.subheadline`), at the look's size.
    static func ui(_ style: TextStyle) -> Font {
        let look = LookStore.shared.look
        let f = Font.custom(look.uiFont.family, size: TrekFont.size(style) * look.uiScale, relativeTo: style)
        return style == .headline ? f.weight(.semibold) : f
    }

    /// The interface's face at a point size (scaled by the look): fixed, or growing with Dynamic
    /// Type like `style`.
    static func ui(size: CGFloat, weight: Weight = .regular, relativeTo style: TextStyle? = nil) -> Font {
        let look = LookStore.shared.look
        return face(look.uiFont.family, size: size * look.uiScale, weight: weight, relativeTo: style)
    }

    /// The conversation's face (messages and answers: Journal's serif) at a point size, scaled
    /// by the look's conversation size.
    static func conversation(size: CGFloat, weight: Weight = .regular, relativeTo style: TextStyle? = nil) -> Font {
        let look = LookStore.shared.look
        return face(look.conversationFont.family, size: size * look.conversationScale, weight: weight, relativeTo: style)
    }

    private static func face(_ family: String, size: CGFloat, weight: Weight, relativeTo style: TextStyle?) -> Font {
        let f = style.map { Font.custom(family, size: size, relativeTo: $0) } ?? Font.custom(family, fixedSize: size)
        return weight == .regular ? f : f.weight(weight)
    }

    /// JetBrains Mono NL in place of a text style.
    static func code(_ style: TextStyle) -> Font {
        Font.custom(TrekFont.code, size: TrekFont.size(style), relativeTo: style)
    }

    /// JetBrains Mono NL at a point size: fixed, or growing with Dynamic Type like `style`.
    static func code(size: CGFloat, weight: Weight = .regular, relativeTo style: TextStyle? = nil) -> Font {
        let f = style.map { Font.custom(TrekFont.code, size: size, relativeTo: $0) } ?? Font.custom(TrekFont.code, fixedSize: size)
        return weight == .regular ? f : f.weight(weight)
    }
}

// MARK: Thread status

/// How a thread's state shows in a row: what to say and in which colour.
struct StatusLook {
    var label: String
    /// The words' colour.
    var color: Color
    var symbol: String?
    var pulses: Bool
    /// A dot's or an icon's colour when it isn't the words': plain ember for what needs you, whose
    /// words take ember's ink (as on the Mac).
    var mark: Color? = nil
    /// Drawn as a ring, not a dot: what broke. Ember (asked) and red are close for tritan readers,
    /// so the shape tells them apart too.
    var ring = false
    var markColor: Color { mark ?? color }

    static func of(_ t: ThreadSummary) -> StatusLook? {
        if let needs = t.needs {
            switch needs.kind {
            case .approval: return StatusLook(label: "Approval", color: Trek.needsYou, symbol: TrekSymbol.needsYou, pulses: false, mark: Trek.ember)
            case .question: return StatusLook(label: "Question", color: Trek.needsYou, symbol: TrekSymbol.question, pulses: false, mark: Trek.ember)
            case .plan: return StatusLook(label: "Plan", color: Trek.needsYou, symbol: TrekSymbol.plan, pulses: false, mark: Trek.ember)
            // A pull request it opened is failing (its turn didn't): the Mac's "CI failed".
            case .failed where t.checks != nil && t.runState != .failed:
                return StatusLook(label: "CI failed", color: Trek.failed, symbol: TrekSymbol.failed, pulses: false, ring: true)
            case .failed: return StatusLook(label: "Failed", color: Trek.failed, symbol: TrekSymbol.failed, pulses: false, ring: true)
            case .limit: return StatusLook(label: "Paused", color: Trek.caution, symbol: TrekSymbol.paused, pulses: false)
            }
        }
        switch t.runState {
        case .working: return StatusLook(label: "Working", color: Trek.working, symbol: nil, pulses: true)
        case .needsYou: return StatusLook(label: "Needs you", color: Trek.needsYou, symbol: TrekSymbol.needsYou, pulses: false, mark: Trek.ember)
        case .failed: return StatusLook(label: "Failed", color: Trek.failed, symbol: TrekSymbol.failed, pulses: false, ring: true)
        case .idle: return t.cutShort == nil ? nil : StatusLook(label: "Interrupted", color: Trek.needsYou, symbol: TrekSymbol.interrupted, pulses: false, mark: Trek.ember)
        }
    }
}

extension Access {
    /// The chip icon's tint: muted, but the primary ink for full access (its words say which).
    var tint: Color? {
        self == .fullAccess ? Trek.caution : nil
    }
}

// MARK: Projects

/// A project's own colour (desktop `trek_palette::project_rgb`): a solid badge, lighter on Night
/// under dark letters, deeper on Paper under white ones. Greens and teals go a step deeper on
/// Paper, as they look lighter.
enum ProjectColor {
    /// The badge's fill, and the project's colour as a mark (its folders, its row).
    static func fill(_ hue: Int) -> Color {
        let h = Double(((hue % 360) + 360) % 360)
        let paper = (90...190).contains(h) ? 0.34 : 0.42
        return .dynamic { dark in
            dark ? UIColor(hue: h / 360, saturation: 0.45, lightness: 0.6)
                 : UIColor(hue: h / 360, saturation: 0.5, lightness: paper)
        }
    }
    /// The letters and icon on the badge (desktop `PROJECT_LETTERS`).
    static let letters = Color(light: 0xFFFFFF, dark: 0x0E0F14)
    /// The project's colour where it marks something besides its badge (folders named in a
    /// thread): its fill.
    static func ink(_ hue: Int) -> Color { fill(hue) }
}

// MARK: Files

/// A file's type as the Mac badges it (`file_icon::file_type`): a mark ("RS", "{}", a lock…), the
/// type's colour (none: neutral, for plain files and lockfiles), and whether the mark is dark.
nonisolated struct FileType: Hashable {
    enum Mark: Hashable { case text(String), lock, image, file, folder }
    var mark: Mark
    var fill: UInt32?
    var darkMark = false

    private static func text(_ label: String, _ fill: UInt32, dark: Bool = false) -> FileType {
        FileType(mark: .text(label), fill: fill, darkMark: dark)
    }
    static let plain = FileType(mark: .file, fill: nil)
    static let folder = FileType(mark: .folder, fill: nil)

    static let lockfiles: Set<String> = ["package-lock.json", "pnpm-lock.yaml", "npm-shrinkwrap.json", "go.sum"]

    /// The badge for `path`, from its name and extension.
    static func of(_ path: String) -> FileType {
        if path.hasSuffix("/") { return .folder }
        let name = (path.split(separator: "/").last.map(String.init) ?? path).lowercased()
        if name.hasSuffix(".lock") || lockfiles.contains(name) { return FileType(mark: .lock, fill: nil) }
        guard let dot = name.lastIndex(of: "."), dot != name.startIndex else {
            switch name {
            case "makefile", "dockerfile", "justfile": return text("$", 0x4E9A2E)
            default: return .plain
            }
        }
        switch name[name.index(after: dot)...] {
        case "rs": return text("RS", 0xC8572D)
        case "ts", "tsx", "mts", "cts": return text("TS", 0x3178C6)
        case "js", "jsx", "mjs", "cjs": return text("JS", 0xF0D23C, dark: true)
        case "py", "pyi": return text("PY", 0x3572A5)
        case "go": return text("GO", 0x00A3CC)
        case "swift": return text("SW", 0xF05138)
        case "kt", "kts": return text("KT", 0x7F52FF)
        case "java": return text("JV", 0xB07219)
        case "rb": return text("RB", 0xCC342D)
        case "md", "mdx", "markdown": return text("MD", 0x56677A)
        case "json", "jsonc", "json5": return text("{}", 0xD9B23A, dark: true)
        case "toml": return text("TM", 0x9C4A26)
        case "yaml", "yml": return text("YM", 0xB8466A)
        case "html", "htm": return text("<>", 0xE34C26)
        case "css", "scss", "sass", "less": return text("#", 0x6B45B5)
        case "sh", "bash", "zsh", "fish": return text("$", 0x4E9A2E)
        case "sql": return text("DB", 0x336791)
        case "png", "jpg", "jpeg", "gif", "svg", "webp", "ico", "heic", "bmp", "tiff", "avif":
            return FileType(mark: .image, fill: 0x8E6CC9)
        default: return .plain
        }
    }

    /// Whether inline code reads as a file or folder (and gets a file chip) rather than code: no
    /// spaces or call syntax, and a known type, a lockfile, or a path with a slash.
    static func looksLikePath(_ s: String) -> Bool {
        guard s.count > 1, s.count < 160, !s.contains(where: { $0.isWhitespace || "()[]{}=<>,;'\"|*$!?@`".contains($0) }) else { return false }
        if s.hasPrefix("-") || s.hasPrefix("http") || s.allSatisfy({ $0 == "." || $0 == "/" }) { return false }
        let t = of(s)
        if t.fill != nil { return true }
        let name = (s.split(separator: "/").last.map(String.init) ?? s).lowercased()
        if lockfiles.contains(name) || ["cargo.lock", "yarn.lock", "gemfile.lock", "poetry.lock", "flake.lock", "composer.lock", "bun.lock"].contains(name) { return true }
        // A path: `src/net/`, `crates/trek-app/src`, `./build` (not `a/b` fractions or `and/or`).
        if s.contains("/") {
            let parts = s.split(separator: "/")
            return s.hasSuffix("/") || s.hasPrefix("./") || s.hasPrefix("~/") || s.hasPrefix("/") || parts.count >= 3
                || parts.last?.contains(".") == true
        }
        return false
    }
}

/// A file chip's colours (`file_icon::tint_in`): a wash of the type's colour behind the name, a rim
/// of it, and the name in a shade of it that reads on Night and Paper. Plain files stay neutral.
struct FileTint: Hashable {
    var fill: Color
    var edge: Color
    var ink: Color

    static let neutral = FileTint(fill: Trek.foreground.opacity(0.06), edge: Trek.foreground.opacity(0.14), ink: Trek.foreground.opacity(0.9))

    static func of(_ path: String, projectHue: Int? = nil) -> FileTint {
        let type = FileType.of(path)
        if let fill = type.fill { return of(rgb: fill) }
        if type.mark == .folder, let hue = projectHue { return of(hue: Double(hue % 360) / 360, s: 0.55, l: 0.5) }
        return .neutral
    }

    static func of(rgb: UInt32) -> FileTint {
        let (h, s, l) = HSL.from(rgb)
        return of(hue: h, s: s, l: l)
    }

    /// `tint_in`, for both themes at once.
    static func of(hue h: Double, s: Double, l: Double) -> FileTint {
        // Yellows through cyans are bright for their shade: on paper their ink comes down further.
        let bright = (0.09..<0.55).contains(h)
        let inkS = min(s, 0.75)
        let inkLight = bright ? 0.26 : 0.34 - max(l - 0.5, 0) * 0.3
        func dyn(light: (Double, Double), dark: (Double, Double)) -> Color {
            .dynamic { isDark in
                let (ll, a) = isDark ? dark : light
                return UIColor(hue: h, saturation: s, lightness: ll).withAlphaComponent(a)
            }
        }
        return FileTint(
            fill: dyn(light: (l, 0.11), dark: (l, 0.16)),
            edge: dyn(light: (l, 0.30), dark: (l, 0.38)),
            ink: .dynamic { UIColor(hue: h, saturation: inkS, lightness: $0 ? 0.78 : inkLight) })
    }
}

nonisolated enum HSL {
    /// Hue (0…1), saturation and lightness of an `0xRRGGBB` colour.
    static func from(_ rgb: UInt32) -> (Double, Double, Double) {
        let r = Double((rgb >> 16) & 0xFF) / 255, g = Double((rgb >> 8) & 0xFF) / 255, b = Double(rgb & 0xFF) / 255
        let mx = max(r, g, b), mn = min(r, g, b)
        let l = (mx + mn) / 2
        guard mx != mn else { return (0, 0, l) }
        let d = mx - mn
        let s = l > 0.5 ? d / (2 - mx - mn) : d / (mx + mn)
        var h: Double
        if mx == r { h = (g - b) / d + (g < b ? 6 : 0) } else if mx == g { h = (b - r) / d + 2 } else { h = (r - g) / d + 4 }
        h /= 6
        return (h, s, l)
    }
}

// MARK: Symbols

/// Trek's own symbols: the Mac's Lucide icons as custom symbols (`Assets.xcassets/Lucide`, made
/// by `ios/scripts/lucide-symbols.swift`), one for each idea the Mac draws, so a place, a status, a
/// tool or a Git step looks the same on both. They size, align, weigh and tint as SF Symbols do; a
/// name of one goes wherever an SF Symbol's does, drawn with `Image(symbol:)`. An idea that shares
/// its drawing with another on the Mac shares it here (`threads = sideChat`).
///
/// What iOS itself draws stays iOS's: share, close, back, delete, copy, a chosen row's tick, plus,
/// the "more" dots, chevrons, the search tab, photos and files, the camera and the microphone, text
/// formatting, a lost network, and what a Live Activity or Siri shows.
///
/// `crates/trek-assets/tests/phone_symbols.rs` holds these to the Mac's (`Mark`, `hand_icon`,
/// `kind_icon`) and to Android's `TrekSymbol`: a new drawing there fails until it's made here.
nonisolated enum TrekSymbol {
    // Places and pages.
    static let threads = sideChat
    static let basecamp = "lucide-tent"
    static let notes = "lucide-notebook-pen"
    static let study = "lucide-graduation-cap"
    /// One of Trek's own soft creatures, drawn for Trek.
    static let bots = "trek-bots"
    static let search = "lucide-search"
    static let settings = "lucide-settings"
    static let newThread = "lucide-square-pen"
    /// Agents, and the accounts they run on.
    static let agents = "lucide-circle-user-round"
    static let skills = "lucide-scroll-text"
    /// Models: on this device, by key, or of a server.
    static let models = "lucide-box"
    /// An interactive page an agent made.
    static let artifact = "lucide-shapes"
    static let connections = "lucide-plug"
    static let permissions = "lucide-shield-check"
    static let key = "lucide-key-round"
    /// Trek's own settings on a computer.
    static let general = "lucide-settings-2"
    static let appearance = "lucide-palette"
    static let notifications = "lucide-bell"
    static let privacy = "lucide-shield"
    static let about = "lucide-info"
    static let feedback = "lucide-megaphone"
    /// A plan's limits, and a turn that ran into one.
    static let usage = "lucide-gauge"

    // Where work runs.
    /// A new thread in the project's own folder, or in a worktree of its own.
    static let local = "lucide-folder-git-2"
    static let worktree = "lucide-git-branch-plus"
    static let computer = "lucide-laptop"
    static let server = "lucide-server"
    static let folder = "lucide-folder"

    /// The access levels, as the Mac's `hand_icon` has them. Auto finds its own way.
    static let supervised = "lucide-lock"
    static let edits = "lucide-file-pen"
    static let auto = "lucide-route"
    static let fullAccess = "lucide-lock-open"

    // How a thread is doing, and what it waits for.
    static let needsYou = "lucide-hand"
    static let question = "lucide-message-circle-question-mark"
    static let plan = "lucide-list-checks"
    static let failed = "lucide-circle-x"
    static let done = "lucide-circle-check"
    /// Waiting its turn, or for a limit to reset.
    static let paused = "lucide-clock"
    static let interrupted = rewind
    static let warning = "lucide-triangle-alert"
    static let alert = "lucide-circle-alert"
    /// A turn's checks passed.
    static let verified = "lucide-badge-check"
    static let update = "lucide-circle-arrow-up"

    // What you do to a thread or a message.
    static let pin = "lucide-pin"
    static let unpin = "lucide-pin-off"
    static let snooze = paused
    static let archive = "lucide-archive"
    static let inbox = "lucide-inbox"
    static let settle = "lucide-check"
    static let unread = "lucide-circle-dashed"
    static let rename = "lucide-pencil"
    static let fork = "lucide-git-fork"
    static let undo = "lucide-undo-2"
    static let retry = "lucide-refresh-cw"
    static let rewind = "lucide-rotate-ccw-clock"
    static let stop = "lucide-square"
    static let play = "lucide-play"
    static let pause = "lucide-pause"
    static let send = "lucide-send"
    /// It goes on with another agent, or on another computer.
    static let handoff = "lucide-arrow-left-right"
    /// It came from another thread.
    static let from = "lucide-corner-down-right"

    // The composer's.
    /// Consult: other models asked before the agent acts.
    static let consult = "lucide-messages-square"
    /// A side chat: one bubble, where Consult is two.
    static let sideChat = "lucide-message-square"
    /// The agent says back what was asked before it starts.
    static let restate = "lucide-message-square-quote"
    /// Fast mode, for the models that have it.
    static let fast = "lucide-zap"
    /// A slash command, and a command an agent runs.
    static let command = "lucide-square-terminal"
    static let compact = "lucide-chevrons-down-up"
    static let expand = "lucide-chevrons-up-down"
    static let attachment = "lucide-paperclip"
    static let quote = "lucide-quote"

    // What an agent does (the Mac's `kind_icon`s).
    static let read = "lucide-file-text"
    static let edit = rename
    static let web = "lucide-globe"
    static let subAgents = "lucide-users"
    static let tool = "lucide-wrench"
    static let thought = "lucide-brain"
    static let shell = "lucide-terminal"
    static let monitor = "lucide-radar"
    static let background = "lucide-activity"

    // Git.
    static let branch = "lucide-git-branch"
    static let merge = "lucide-git-merge"
    static let pullRequest = "lucide-git-pull-request"
    static let diff = "lucide-file-diff"
    static let push = "lucide-arrow-up"
    static let pull = "lucide-arrow-down"

    // What a study session does.
    static let practice = "lucide-repeat"
    static let quiz = plan
    static let solve = "lucide-square-function"
    static let research = search
    static let studyRead = read
    static let book = "lucide-book-open"
    static let lesson = "lucide-video"

    // Charts and diagrams, by what they draw.
    static let bars = "lucide-chart-bar-big"
    static let lines = "lucide-chart-spline"
    static let donut = "lucide-chart-pie"
    static let stats = usage
    static let table = "lucide-table-2"
    static let heatmap = "lucide-grid-3x3"
    static let treemap = "lucide-layout-dashboard"
    static let timeline = "lucide-chart-gantt"
    static let flow = "lucide-workflow"
    static let layers = "lucide-layers"
    static let mockup = "lucide-app-window"
    static let text = "lucide-text-align-start"
    static let chart = "lucide-chart-no-axes-column"

    /// Each drawing once.
    static let all = [
        basecamp, notes, study, bots, search, settings, newThread, agents, skills, models, artifact, connections,
        permissions, key, general, appearance, notifications, privacy, about, feedback, usage, local, worktree,
        computer, server, folder, supervised, edits, auto, fullAccess, needsYou, question, plan, failed, done,
        paused, warning, alert, verified, update, pin, unpin, archive, inbox, settle, unread, rename, fork, undo,
        retry, rewind, stop, play, pause, send, handoff, from, consult, sideChat, restate, command, compact, expand,
        attachment, quote, read, web, subAgents, tool, thought, shell, monitor, background, branch, merge,
        pullRequest, diff, push, pull, practice, solve, book, lesson, bars, lines, donut, table, heatmap, treemap,
        timeline, flow, layers, mockup, text, chart,
    ]

    /// What stands for an agent with no logo of its own: a model reached by key is a model, the
    /// rest are agents (the Mac's `agent_icon`).
    static func unmarked(_ key: String) -> String { key.hasPrefix("direct:") ? models : agents }

    static func isOwn(_ name: String) -> Bool { name.hasPrefix("lucide-") || name.hasPrefix("trek-") }
}

extension Image {
    /// An SF Symbol, or one of Trek's own (`TrekSymbol`), which VoiceOver passes over: it would read
    /// its file's name, and the words beside it say what it is.
    init(symbol name: String) {
        if TrekSymbol.isOwn(name) { self.init(decorative: name) } else { self.init(systemName: name) }
    }

    /// One of Trek's own symbols where no words beside it say what it is: VoiceOver reads `label`.
    init(symbol name: String, label: String) { self.init(name, label: Text(label)) }
}

extension Label where Title == Text, Icon == Image {
    /// `Label(_:systemImage:)` that takes one of Trek's own symbols too.
    init(_ title: String, symbol: String) {
        self.init { Text(title) } icon: { Image(symbol: symbol) }
    }
}

extension Button where Label == SwiftUI.Label<Text, Image> {
    /// `Button(_:systemImage:role:action:)` that takes one of Trek's own symbols too.
    init(_ title: String, symbol: String, role: ButtonRole? = nil, action: @escaping () -> Void) {
        self.init(role: role, action: action) { SwiftUI.Label(title, symbol: symbol) }
    }
}

extension ContentUnavailableView where Label == SwiftUI.Label<Text, Image>, Description == Text?, Actions == EmptyView {
    /// `ContentUnavailableView(_:systemImage:description:)` that takes one of Trek's own symbols
    /// too, with its words in the look's face.
    init(_ title: String, symbol: String, description: Text? = nil) {
        self.init { SwiftUI.Label { Text(title).emptyTitle() } icon: { Image(symbol: symbol) } } description: { description?.emptyWords() }
    }
}

extension Text {
    /// An empty state's title in the look's own face, at the size and weight the system gives
    /// it. (`ContentUnavailableView` sets its words in the system's face, whatever the look.)
    func emptyTitle() -> Text { font(.ui(.title2)).fontWeight(.bold) }
    /// What an empty state says under its title, in the look's own face.
    func emptyWords() -> Text { font(.ui(.callout)) }
}

// MARK: Agents

enum AgentLogo {
    /// The asset for an `AgentId::key()`: `claude-code`, `acp:cursor`, `direct:openai`…
    static func asset(_ key: String) -> String? {
        name(key).map { "logo-\($0)" }
    }

    /// Its one-colour glyph, drawn as a template like an SF Symbol: for menus and labels.
    static func glyph(_ key: String) -> String? {
        name(key).map { "glyph-\($0)" }
    }

    private static func name(_ key: String) -> String? {
        let id: String
        if key.hasPrefix("acp:") { id = String(key.dropFirst(4)) } else if key.hasPrefix("direct:") { id = String(key.dropFirst(7)) } else { id = key }
        let known: Set<String> = ["amp", "anthropic", "claude-code", "codex", "cursor", "deepseek", "devin", "droid", "figma", "gemini",
                                  "github-copilot", "google", "goose", "grok", "groq", "huggingface", "kimi", "lmstudio", "mistral", "ollama",
                                  "openai", "opencode", "openrouter", "pi", "qwen-code", "xai", "minimax", "kilo", "nanogpt"]
        let aliases = ["phone:chatgpt": "openai", "kimi-code": "kimi", "opencode-go": "opencode", "ollama-cloud": "ollama", "antigravity": "gemini", "gemini-cli": "gemini", "copilot": "github-copilot", "qwen": "qwen-code", "factory": "droid", "cursor": "grok"]
        let base = AccountKey.base(id)
        let name = aliases[base] ?? base
        return known.contains(name) ? name : nil
    }
}

// MARK: Time

enum When {
    static func short(_ ms: Int64, now: Date = .now) -> String {
        let secs = max(0, now.timeIntervalSince1970 - Double(ms) / 1000)
        switch secs {
        case ..<60: return "now"
        case ..<3600: return "\(Int(secs / 60))m"
        case ..<86_400: return "\(Int(secs / 3600))h"
        case ..<(86_400 * 7): return "\(Int(secs / 86_400))d"
        default: return "\(Int(secs / (86_400 * 7)))w"
        }
    }

    private static let time: DateFormatter = {
        let f = DateFormatter()
        f.setLocalizedDateFormatFromTemplate("jmm")
        return f
    }()
    private static let dayTime: DateFormatter = {
        let f = DateFormatter()
        f.setLocalizedDateFormatFromTemplate("EEEjmm")
        return f
    }()
    private static let dateTime: DateFormatter = {
        let f = DateFormatter()
        f.setLocalizedDateFormatFromTemplate("MMMdjmm")
        return f
    }()

    /// When something happened, as a message's footer says it: "10:42" today, "Mon 10:42" this
    /// week, else "3 Oct, 10:42".
    static func clock(_ ms: Int64, now: Date = .now) -> String {
        let date = Date(timeIntervalSince1970: Double(ms) / 1000)
        let cal = Calendar.current
        if cal.isDate(date, inSameDayAs: now) { return time.string(from: date) }
        if now.timeIntervalSince(date) < 6 * 86_400 { return dayTime.string(from: date) }
        return dateTime.string(from: date)
    }

    /// The time of day alone ("10:42"), under a line that says the day.
    static func hour(_ ms: Int64) -> String {
        time.string(from: Date(timeIntervalSince1970: Double(ms) / 1000))
    }

    /// After "It went to sleep": "at 10:42" today, else with its day ("Mon 10:42").
    static func at(_ ms: Int64, now: Date = .now) -> String {
        let time = hour(ms), whole = clock(ms, now: now)
        return time == whole ? "at \(time)" : whole
    }

    static func duration(_ secs: Int) -> String {
        if secs < 60 { return "\(secs)s" }
        if secs < 3600 { return "\(secs / 60)m \(secs % 60)s" }
        return "\(secs / 3600)h \((secs % 3600) / 60)m"
    }
}
