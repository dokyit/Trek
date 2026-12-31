import SwiftUI
import UIKit

// Trek's Liquid Glass, in one place (ios/docs/motion-audit.md, "Glass").
//
// Glass is for what floats over the content: the composer and the bars over it. The content
// itself (cards in a list, a paywall's plans, an empty state's button) is never glass: it sits on
// `contentCard`, with `ContentButton`s. So glass never lies on glass, and what's glass is always
// over something that shows through it. A control that only picks something (a thread's model, its
// access) is no glass either: it's its words (`QuietControl`), as on the computer.

enum GlassLook {
    /// The message box's corner, and that of a panel over it: its buttons (34 points) sit 5 in
    /// from its edge.
    static let corner: CGFloat = Trek.Corner.panel.rawValue
    /// Between two pieces of glass, and how near two have to be before they flow together: the
    /// same, so at rest they're apart, and one that comes or goes leaves from its neighbour.
    static let gap: CGFloat = 8
    /// The spring all of it moves with (`Animation.glass`, and the list behind it).
    static let spring = 0.36
    static let bounce = 0.18
    /// How long a panel's words take to go. The conversation waits for that, so two texts are
    /// never read through each other.
    static let leave = 0.09

    static var panel: RoundedRectangle { RoundedRectangle(cornerRadius: Trek.corner(corner), style: .continuous) }
}

extension Animation {
    /// How glass changes shape: a spring with a little life, which can be caught and turned back at
    /// any point. With Reduce Motion it eases without the spring, and what comes and goes only
    /// fades (`panel`).
    static func glass(_ motion: Bool) -> Animation {
        motion ? .spring(duration: GlassLook.spring, bounce: GlassLook.bounce) : .easeOut(duration: 0.18)
    }
}

extension AnyTransition {
    /// A panel over the composer: it comes up a little way out of it and settles, and goes back the
    /// same way, gone before the conversation is back where it was (`GlassLook.leave`).
    static func panel(_ motion: Bool) -> AnyTransition {
        let fade = AnyTransition.asymmetric(insertion: .opacity, removal: .opacity.animation(.easeOut(duration: GlassLook.leave)))
        guard motion else { return fade }
        return .scale(scale: 0.94, anchor: .bottom).combined(with: .offset(y: 12)).combined(with: fade)
    }
}

extension View {
    /// A panel floating over the conversation, stacked on the composer. The glass stays clear of
    /// colour: what a notice says at a glance is its row's tint in the box (`notice`).
    func glassPanel() -> some View {
        // Its whole shape takes touches: what's under it isn't pressed through it.
        contentShape(GlassLook.panel)
            .glassEffect(.regular, in: GlassLook.panel)
            .glassRim(GlassLook.panel)
            .groundsGlass(GlassLook.panel)
    }

    /// A notice in the message box: a row at its top, on the box's own glass, with a hairline
    /// under it. `tint`: a breath of a status colour behind it (red: something broke). The box
    /// clips it to its corners.
    func notice(tint: Color? = nil) -> some View {
        frame(maxWidth: .infinity, alignment: .leading)
            .background { if let tint { tint.opacity(0.07) } }
            .overlay(alignment: .bottom) {
                Rectangle().fill(Trek.foreground.opacity(0.1)).frame(height: 1).allowsHitTesting(false)
            }
    }

    /// The face of a notice's button: the main one on the card's button colour, the others a
    /// thin line. 32 points to the eye and 44 to a finger.
    func barButton(strong: Bool) -> some View {
        let reach = (ControlLook.touch - 32) / 2
        return padding(.horizontal, 12)
            .frame(minHeight: 32)
            .background { if strong { ControlLook.shape(height: 32).fill(CardInk.button) } }
            .overlay {
                if !strong { ControlLook.shape(height: 32).strokeBorder(Trek.foreground.opacity(0.18), lineWidth: 1) }
            }
            .padding(.vertical, reach)
            .contentShape(.interaction, Rectangle())
            .padding(.vertical, -reach)
    }

    /// A pill floating there. `pressed`: the pill is one button, so the glass answers the finger;
    /// one that holds several leaves that to them.
    func glassPill(pressed: Bool = true) -> some View {
        contentShape(Capsule()).glassEffect(pressed ? .regular.interactive() : .regular, in: Capsule())
            .glassRim(Capsule())
    }

    /// With Increase Contrast, a line round a piece of glass: the system's own edge there is
    /// fainter against a dark page than it is without the setting.
    func glassRim(_ shape: some InsettableShape, shown: Bool = true) -> some View { modifier(GlassRim(shape: shape, shown: shown)) }

    /// Glass that holds words, over picked art: it stands on the look's own ground. Art lit
    /// through the glass would lighten what its grey words stand on past what they can take.
    func groundsGlass(_ shape: some InsettableShape) -> some View { background(Trek.underCard, in: shape) }

    /// What a typed answer goes in, on a card.
    func fieldGround(radius: Trek.Corner = .control) -> some View {
        let shape = RoundedRectangle(cornerRadius: Trek.corner(radius), style: .continuous)
        return background(Trek.foreground.opacity(0.05), in: shape)
            .overlay(shape.strokeBorder(Trek.foreground.opacity(0.1), lineWidth: 1).allowsHitTesting(false))
    }

    /// A card in the content: the theme's surface with a hairline, never glass.
    func contentCard(radius: Trek.Corner = .card) -> some View {
        let shape = RoundedRectangle(cornerRadius: Trek.corner(radius), style: .continuous)
        return background(Trek.surface, in: shape)
            .overlay(shape.strokeBorder(Trek.border, lineWidth: 0.75).allowsHitTesting(false))
    }

    /// The sheet `source` opens grows out of it and shrinks back into it.
    func growsSheet(_ source: GrowingSheet, in space: Namespace.ID) -> some View {
        matchedTransitionSource(id: source, in: space)
    }

    /// On the sheet: what it grows out of.
    func grows(from source: GrowingSheet, in space: Namespace.ID) -> some View {
        modifier(GrowsFrom(source: source, space: space))
    }
}

private struct GlassRim<S: InsettableShape>: ViewModifier {
    var shape: S
    var shown: Bool
    @Environment(\.colorSchemeContrast) private var contrast

    func body(content: Content) -> some View {
        content.overlay {
            if shown, contrast == .increased {
                shape.strokeBorder(Trek.foreground.opacity(0.6), lineWidth: 1).allowsHitTesting(false).accessibilityHidden(true)
            }
        }
    }
}

/// Only where motion is welcome, Trek's own Calm included, which iOS doesn't know of.
private struct GrowsFrom: ViewModifier {
    var source: GrowingSheet
    var space: Namespace.ID
    @MotionAllowed private var motion
    /// As it opened: turned over while the sheet is up, it would start the sheet again, empty.
    @State private var grew: Bool?

    func body(content: Content) -> some View {
        sheet(content).onAppear { if grew == nil { grew = motion } }
    }

    @ViewBuilder private func sheet(_ content: Content) -> some View {
        if grew ?? motion {
            content.navigationTransition(.zoom(sourceID: source, in: space))
        } else {
            content
        }
    }
}

/// The buttons that grow into their sheets.
enum GrowingSheet: Hashable { case model, consult, work, git, newThread }

/// The shapes of Trek's own controls (docs/CONTROLS.md, with a finger's sizes). Never a pill: a
/// control's corner is the theme's, so Console's are nearly square and Alpenglow's rounder, and
/// stops short of half its height whatever a theme of the user's own asks for.
enum ControlLook {
    /// What a finger needs, whatever is drawn.
    static let touch: CGFloat = 44
    /// A button or a quiet control `height` high. A small one's corner is smaller, so it doesn't
    /// round into a pill.
    static func shape(height: CGFloat = 36) -> RoundedRectangle {
        RoundedRectangle(cornerRadius: min(Trek.corner(height < 32 ? .small : .control), height * 0.4), style: .continuous)
    }
    /// Under the finger.
    static func soft(_ scheme: ColorScheme) -> Double { scheme == .dark ? 0.08 : 0.06 }
    /// What's on.
    static func firm(_ scheme: ColorScheme) -> Double { scheme == .dark ? 0.14 : 0.10 }
}

/// A button in the content. The main one is filled with the tint it's given (the ink, or ember
/// where it answers what waits on the user); every other is a thin line with no fill, so on a card
/// the filled one is the one to press.
struct ContentButton: ButtonStyle {
    /// Filled with the tint it's given (ember, the ink).
    var prominent = false

    func makeBody(configuration: Configuration) -> some View {
        Face(configuration: configuration, prominent: prominent)
    }

    private struct Face: View {
        var configuration: Configuration
        var prominent: Bool
        @MotionAllowed private var motion
        @Environment(\.isEnabled) private var enabled
        @Environment(\.controlSize) private var size
        @Environment(\.colorSchemeContrast) private var contrast
        @Environment(\.colorScheme) private var scheme

        /// The system's own heights, and the room at each end.
        private var metrics: (height: CGFloat, side: CGFloat) {
            switch size {
            case .mini, .small: (28, 11)
            case .large: (50, 20)
            case .extraLarge: (54, 22)
            default: (36, 14)
            }
        }

        var body: some View {
            let down = configuration.isPressed && enabled
            let shape = ControlLook.shape(height: metrics.height)
            configuration.label
                .foregroundStyle(ink)
                .padding(.horizontal, metrics.side)
                .padding(.vertical, 5)
                .frame(minHeight: metrics.height)
                .background(fill(down: down), in: shape)
                .overlay {
                    if !prominent {
                        shape.strokeBorder(contrast == .increased ? Trek.muted : Trek.foreground.opacity(0.18), lineWidth: 1)
                    }
                }
                .contentShape([.interaction, .hoverEffect], shape)
                .hoverEffect(.highlight)
                .opacity(down && prominent ? 0.75 : enabled || prominent ? 1 : 0.5)
                .scaleEffect(down && motion ? 0.97 : 1)
                .animation(down ? .snappy(duration: 0.1) : .snappy(duration: 0.22), value: down)
                // Drawn `height` high, touched at a finger's 44: the reach takes no room in
                // the row.
                .padding(.vertical, reach)
                .contentShape(.interaction, Rectangle())
                .padding(.vertical, -reach)
        }

        private var reach: CGFloat { max(0, (ControlLook.touch - metrics.height) / 2) }

        private var ink: Color {
            if prominent { return enabled ? Trek.background : Trek.muted }
            return configuration.role == .destructive ? Trek.failed : Trek.foreground
        }

        private func fill(down: Bool) -> AnyShapeStyle {
            if prominent { return enabled ? AnyShapeStyle(.tint) : AnyShapeStyle(Trek.foreground.opacity(0.08)) }
            // No fill at rest: the line says it's a button, its words what it does.
            return AnyShapeStyle(Trek.foreground.opacity(down ? ControlLook.soft(scheme) : 0))
        }
    }
}

/// A control that picks or switches something beside other things (a thread's model, its access,
/// plan mode): its icon and words and no shape at rest, a soft fill under the finger or the
/// pointer, a firmer one when it's on. Drawn `height` high and touched at 44.
struct QuietControl: ViewModifier {
    var on = false
    var pressed = false
    var height: CGFloat = 30
    /// It takes only `height` of its row, and the touch reaches past that. Off, it takes the 44
    /// itself: for a menu's label (a menu is touched only inside its own frame; `quietMenu` then
    /// gives the row its room back) and inside what clips (a row that scrolls).
    var overhangs = true
    @Environment(\.colorScheme) private var scheme
    @Environment(\.colorSchemeContrast) private var contrast

    func body(content: Content) -> some View {
        let shape = ControlLook.shape(height: height)
        let reach = max(0, (ControlLook.touch - height) / 2)
        content
            .padding(.horizontal, 8)
            .frame(minWidth: ControlLook.touch)
            .frame(height: height)
            .background { if on || pressed { shape.fill(Trek.foreground.opacity(fill)) } }
            // With Increase Contrast a faint fill alone doesn't say "on".
            .overlay { if on, contrast == .increased { shape.strokeBorder(Trek.muted, lineWidth: 1).allowsHitTesting(false) } }
            .contentShape(.hoverEffect, shape)
            .hoverEffect(.highlight)
            .padding(.vertical, reach)
            .contentShape(.interaction, Rectangle())
            .padding(.vertical, overhangs ? -reach : 0)
    }

    private var fill: Double {
        switch (on, pressed) {
        case (true, true): ControlLook.firm(scheme) + 0.04
        case (true, false): ControlLook.firm(scheme)
        default: ControlLook.soft(scheme)
        }
    }
}

/// A button that is a quiet control.
struct QuietButton: ButtonStyle {
    var on = false
    var height: CGFloat = 30
    /// Off where the row has no room to lend: it wraps or clips, and each takes its own 44.
    var overhangs = true

    func makeBody(configuration: Configuration) -> some View {
        configuration.label.modifier(QuietControl(on: on, pressed: configuration.isPressed, height: height, overhangs: overhangs))
    }
}

extension View {
    /// What a menu shows as its label, as a quiet control (a button takes `QuietButton`). The menu
    /// itself takes `quietMenu`, unless its row has the 44 points to give.
    func quietControl(on: Bool = false, height: CGFloat = 30) -> some View {
        modifier(QuietControl(on: on, height: height, overhangs: false))
    }

    /// On a menu whose label is a quiet control: it takes only `height` of its row, as the buttons
    /// beside it do, and is still touched at 44.
    func quietMenu(height: CGFloat = 30) -> some View {
        padding(.vertical, -max(0, (ControlLook.touch - height) / 2))
    }
}

extension ButtonStyle where Self == ContentButton {
    static var content: ContentButton { ContentButton() }
    static var contentProminent: ContentButton { ContentButton(prominent: true) }
}

/// The iPhone saves its battery: glass keeps its shape, and what's costly to draw behind it goes.
@MainActor @Observable
final class PowerSaving {
    static let shared = PowerSaving()
    private(set) var on = ProcessInfo.processInfo.isLowPowerModeEnabled
    @ObservationIgnored private var watch: NSObjectProtocol?

    private init() {
        watch = NotificationCenter.default.addObserver(forName: .NSProcessInfoPowerStateDidChange, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.on = ProcessInfo.processInfo.isLowPowerModeEnabled }
        }
    }
}

extension View {
    /// The composer (or a bar like it) at the foot of a scrolling page: the page runs on under it,
    /// and the system's own scroll edge softens the rows as they go under, as it does under the
    /// title. Where that would be hard to read or costly, the bar has a solid ground instead.
    /// `overArt`: the page may have the user's art behind it, which the ground then carries on.
    func glassFoot(overArt: Bool = false, @ViewBuilder _ bar: () -> some View) -> some View {
        modifier(GlassFoot(overArt: overArt, bar: bar()))
    }
}

private struct GlassFoot<Bar: View>: ViewModifier {
    var overArt: Bool
    var bar: Bar
    @State private var list = FootList()
    @Environment(\.accessibilityReduceTransparency) private var opaque
    @Environment(\.colorSchemeContrast) private var contrast

    func body(content: Content) -> some View {
        let solid = GlassGround.isSolid(opaque: opaque, contrast: contrast, saving: PowerSaving.shared.on)
        content
            .environment(\.footList, list)
            .safeAreaBar(edge: .bottom, spacing: 0) {
                bar.background {
                    ScrollEdge(list: list, solid: solid).ignoresSafeArea(edges: .bottom)
                    // It starts over the last rows by less than the page leaves under the last
                    // one, so nothing at the end is dimmed; and it's all there where the glass is.
                    GlassGround(solid: solid, overArt: overArt).padding(.top, -14).ignoresSafeArea(edges: .bottom)
                }
                // Below the glass there's nothing for the rows to show through: scraps of them
                // round the home indicator only looked untidy.
                .background(alignment: .bottom) {
                    Color.clear.frame(height: 24)
                        .background { GlassGround(solid: true, overArt: overArt).ignoresSafeArea(edges: .bottom) }
                }
            }
            .scrollEdgeEffectStyle(.soft, for: .bottom)
            .scrollEdgeEffectHidden(solid, for: .bottom)
    }
}

/// The UIKit list behind a `glassFoot`. SwiftUI gives its own scroll views the system's edge under
/// a bar; a list of UIKit's (the transcript) says here that it's there, and is given it by hand.
@MainActor
final class FootList {
    weak var scroll: UIScrollView? { didSet { connect() } }
    fileprivate weak var edge: UIScrollEdgeElementContainerInteraction? { didSet { connect() } }
    fileprivate var solid = false { didSet { connect() } }

    private func connect() {
        guard let scroll else { return }
        edge?.scrollView = scroll
        scroll.bottomEdgeEffect.style = .soft
        scroll.bottomEdgeEffect.isHidden = solid
        scroll.topEdgeEffect.style = .soft
        scroll.topEdgeEffect.isHidden = solid
    }
}

extension EnvironmentValues {
    @Entry var footList: FootList? = nil
}

/// The system's scroll edge for that list. It starts at the first label, image or control in the
/// view it's given, and the bar's are SwiftUI's, which it doesn't see: so an empty label stands
/// where the bar's first row is.
private struct ScrollEdge: UIViewRepresentable {
    var list: FootList
    var solid: Bool

    func makeUIView(context: Context) -> UIView {
        let view = UIView()
        view.isUserInteractionEnabled = false
        view.accessibilityElementsHidden = true
        let mark = UILabel(frame: CGRect(x: 0, y: 4, width: 0, height: 30))
        mark.autoresizingMask = .flexibleWidth
        mark.text = " \u{2014} "
        mark.textColor = .clear
        view.addSubview(mark)
        let edge = UIScrollEdgeElementContainerInteraction()
        edge.edge = .bottom
        view.addInteraction(edge)
        list.edge = edge
        return view
    }

    func updateUIView(_ view: UIView, context: Context) {
        if list.solid != solid { list.solid = solid }
    }
}

/// The page's colour over the softened rows, so nothing between two pieces of glass can be read as
/// text, while the glass still has their colour and movement to show. Solid for Reduce
/// Transparency, Increase Contrast and Low Power Mode.
struct GlassGround: View {
    var solid: Bool
    /// The thread's page may have art edge to edge where another screen has none: the ground is
    /// then that art, in its place.
    var overArt = false
    /// Which edge of the screen it stands on: it fades out at the other end.
    var edge: VerticalEdge = .bottom
    /// How much of the page's colour covers what's behind.
    var cover = 0.5
    /// How long it takes to run out.
    var fade: CGFloat = 22

    static func isSolid(opaque: Bool, contrast: ColorSchemeContrast, saving: Bool) -> Bool {
        opaque || contrast == .increased || saving
    }

    var body: some View {
        Trek.background
            .overlay { ArtBackdrop(surface: overArt ? .thread : .page, fullOnly: true) }
            .clipped()
            .mask {
                VStack(spacing: 0) {
                    // Eased, so there's no line where it begins.
                    LinearGradient(stops: [.init(color: .black.opacity(0), location: 0),
                                           .init(color: .black.opacity(0.55), location: 0.5),
                                           .init(color: .black, location: 1)],
                                   startPoint: .top, endPoint: .bottom)
                        .frame(height: fade)
                    Color.black
                }
                .scaleEffect(y: edge == .top ? -1 : 1)
            }
        .opacity(solid ? 1 : cover)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

/// The same ground, the other way up, under a thread's title. It covers more: the title and the
/// line under it are read against the rows themselves.
struct TitleGround: View {
    @Environment(\.accessibilityReduceTransparency) private var opaque
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.isBotChat) private var botChat
    /// How far below the bar it runs out: less than the space over the first row.
    static let under: CGFloat = 10

    var body: some View {
        // Under a bot and its name there's more of it and little on it: rows showing through
        // there, however faintly, read as clutter round the bot.
        GlassGround(solid: GlassGround.isSolid(opaque: opaque, contrast: contrast, saving: PowerSaving.shared.on),
                    overArt: true, edge: .top, cover: botChat ? 1 : 0.94, fade: 18)
    }
}

extension ToolbarContent {
    /// A bar's button with no glass behind it: its symbol or its word stands on the bar, as the
    /// Mac's do. Glass is for what floats over a page (the message box, the tab bar); a row of
    /// grey circles along the top was the loudest thing on a calm screen. The system keeps the
    /// button's 44 points.
    func plainInBar() -> some ToolbarContent { sharedBackgroundVisibility(.hidden) }
}

extension Text {
    /// What an empty field asks for: the system's grey was too faint to read on glass.
    static func hint(_ words: String) -> Text { Text(words).foregroundStyle(Trek.muted) }
}
