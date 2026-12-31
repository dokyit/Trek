import SwiftUI

/// The agent's logo (the desktop's Lobe icons), rounded as the Mac rounds it, or the Mac's neutral
/// mark for agents without one.
struct AgentGlyph: View {
    var key: String
    var size: CGFloat = 22

    init(key: String, size: CGFloat = 22) {
        self.key = key
        self.size = size
    }

    /// An agent's logo: the one the Mac names for it, else its key's.
    init(_ agent: AgentRef, size: CGFloat = 22) {
        self.init(key: agent.logo ?? agent.key, size: size)
    }

    var body: some View {
        Group {
            if let asset = AgentLogo.asset(key) {
                Image(asset).resizable().interpolation(.high).scaledToFit()
                    .clipShape(RoundedRectangle(cornerRadius: size * 0.22))
            } else if key == PhoneAgents.onDevice {
                Image(systemName: "apple.intelligence").resizable().scaledToFit().foregroundStyle(Trek.foreground).padding(size * 0.08)
            } else if key == PhoneAgents.local {
                Image(symbol: TrekSymbol.models).resizable().scaledToFit().fontWeight(.light).foregroundStyle(Trek.foreground).padding(size * 0.1)
            } else if key.hasPrefix("direct:" + CustomServers.prefix) {
                // A server of the user's own that isn't one Trek has a logo for.
                Image(symbol: TrekSymbol.server).resizable().scaledToFit().fontWeight(.light).foregroundStyle(Trek.foreground).padding(size * 0.1)
            } else if let hash = IconStore.shared.agentIcons[key] {
                // An agent added on the Mac: its registry icon.
                StoredIcon(hash: hash, agent: key, inset: size * 0.06)
            } else {
                Image(symbol: TrekSymbol.unmarked(key)).resizable().scaledToFit().fontWeight(.light).foregroundStyle(Trek.muted).padding(size * 0.06)
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// The agent's mark for a menu row: its one-colour glyph, tinted like the SF Symbols beside it,
/// or the Mac's neutral mark for agents without one.
struct AgentMenuIcon: View {
    var agent: AgentRef

    var body: some View {
        if let glyph = AgentLogo.glyph(agent.logo ?? agent.key) {
            Image(glyph)
        } else if agent.key == PhoneAgents.onDevice {
            Image(systemName: "apple.intelligence")
        } else if agent.key == PhoneAgents.local {
            Image(symbol: TrekSymbol.models)
        } else if agent.key.hasPrefix("direct:" + CustomServers.prefix) {
            Image(symbol: TrekSymbol.server)
        } else {
            Image(symbol: TrekSymbol.unmarked(agent.key))
        }
    }
}

/// Two-letter project badge in the project's hue (desktop `monogram_in`): a little wider than
/// tall, square-cornered, bold letters.
struct ProjectBadge: View {
    var project: ProjectRef
    var size: CGFloat = 16

    var body: some View {
        Group {
            if let icon = project.icon {
                // The icon chosen for it on the Mac: a symbol in its colours, or a picture.
                StoredIcon(hash: icon, project: project.id, tint: ProjectColor.letters, inset: size * 0.2)
                    .frame(width: size, height: size)
            } else {
                Text(project.monogram)
                    .font(.ui(size: size * 0.59, weight: .bold))
                    .foregroundStyle(ProjectColor.letters)
                    .padding(.horizontal, size * 0.19)
            }
        }
        .frame(minWidth: project.icon == nil ? size * 1.25 : size, minHeight: size, maxHeight: size)
        .background(ProjectColor.fill(project.hue), in: RoundedRectangle(cornerRadius: size * 0.25))
        .clipShape(RoundedRectangle(cornerRadius: size * 0.25))
        .fixedSize()
        .accessibilityHidden(true)
    }
}

/// The beacon: a dot that breathes while an agent works (design spec: "beacon status dot").
///
/// It breathes by the clock (`Breath`), not by a repeating animation. Begun with `withAnimation`,
/// a `repeatForever` goes with whatever else changes in that update and loops that too: on an
/// iPhone on iOS 27.2 the thread list took it, and with a thread at work on screen the whole list
/// slid up under the bar and back down every 1.6 s (the beacon's two 0.8 s halves), with nobody
/// touching it. A clock has no transaction to lend.
struct BeaconDot: View {
    var color: Color
    var pulses: Bool
    var size: CGFloat = 7
    @MotionAllowed private var motion

    var body: some View {
        // Whenever it's to pulse, not only if it was when the row first showed: a thread that
        // starts working with its row on screen breathes at once.
        if pulses && motion {
            TimelineView(.animation(minimumInterval: Breath.frame)) { ctx in
                dot(level: Breath.level(at: ctx.date))
            }
        } else {
            dot(level: nil)
        }
    }

    /// The dot `level` of the way through its breath (0 dim, 1 lit), or still with no level.
    private func dot(level: Double?) -> some View {
        Circle()
            .fill(color)
            .frame(width: size, height: size)
            // It breathes in size, staying solid: faded, it took the colour of what's under it.
            .scaleEffect(level.map { 0.8 + 0.2 * $0 } ?? 1)
            .background {
                if let level {
                    Circle().fill(color.opacity(0.35)).frame(width: size * 2.2, height: size * 2.2).blur(radius: 3)
                        .opacity(0.1 + 0.8 * level)
                }
            }
    }
}

/// What broke: a red ring where the others are dots (the Mac's sidebar mark).
struct FailedRing: View {
    var color: Color
    var size: CGFloat = 8

    var body: some View {
        Circle().strokeBorder(color, lineWidth: max(1.5, size * 0.25)).frame(width: size, height: size)
    }
}

/// A breath placed by the clock: what the beacon, a "Drawing…" label and a spinner use in place
/// of a repeating animation (see `BeaconDot`, and `Sweep` for the shimmer).
nonisolated enum Breath {
    /// One breath, in and out, in seconds: the 0.8 s ease each way the beacon always had.
    static let period: TimeInterval = 1.6
    /// How often a breath is drawn: smooth for a dot, without redrawing every row at 120 Hz.
    static let frame: TimeInterval = 1.0 / 30

    /// How far into its breath anything is at `date`: 0 dim as it begins, 1 lit halfway, eased in
    /// and out. Read from the one clock, every beacon on screen breathes together, and a row drawn
    /// again mid-breath carries on rather than starting over.
    static func level(at date: Date, period: TimeInterval = period) -> Double {
        let t = date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: period) / period
        return (1 - cos(2 * .pi * t)) / 2
    }

    /// How far round a turn taking `period` seconds is at `date`, from 0 up to 1.
    static func turn(at date: Date, period: TimeInterval) -> Double {
        date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: period) / period
    }
}

/// "Working", "Approval", "Question"… as the Mac's sidebar shows a thread's state: a dot (breathing
/// while it works) and the word, both in Trek's status colour: ember for what needs you, blue
/// (breathing) for working, a red ring for what broke.
struct StatusPill: View {
    var look: StatusLook
    var compact = false

    var body: some View {
        HStack(spacing: 6) {
            if look.ring {
                FailedRing(color: look.markColor, size: 7)
            } else {
                BeaconDot(color: look.markColor, pulses: look.pulses, size: 7)
            }
            if !compact {
                Text(look.label).font(.ui(.footnote).weight(.medium))
            }
        }
        .foregroundStyle(look.color)
        .fixedSize()
        .accessibilityElement(children: .combine)
    }
}

struct DiffStat: View {
    var additions: Int
    var deletions: Int
    var font: Font = .ui(.footnote).monospacedDigit()

    var body: some View {
        HStack(spacing: 4) {
            Text("+\(additions)").foregroundStyle(Trek.additions)
            Text("−\(deletions)").foregroundStyle(Trek.deletions)
        }
        .font(font)
    }
}

/// A file's icon (`file_icon::badge`): Catppuccin's for its name or type, a folder's when the
/// path ends in "/".
struct FileBadge: View {
    var path: String
    var size: CGFloat = 14

    var body: some View {
        Image(FileIcons.any(path))
            .resizable()
            .interpolation(.high)
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }
}

/// A file in a chip of its type's colour (`file_icon::chip`): its badge, then its name in a shade
/// of the colour, on a wash of it with a rim. What tool rows show for the files they touched.
struct FileChip: View {
    var path: String
    var added: Int? = nil
    var removed: Int? = nil
    var size: CGFloat = 12.5
    @Environment(\.projectHue) private var projectHue
    @Environment(\.dynamicTypeSize) private var dynamicType

    var body: some View {
        let tint = FileTint.of(path, projectHue: projectHue)
        let s = size * TextScale.factor(dynamicType, style: .footnote)
        HStack(spacing: s * 0.4) {
            FileBadge(path: path, size: s * 1.1)
            Text(name)
                .font(.code(size: s, weight: .medium))
                .foregroundStyle(tint.ink)
                .lineLimit(1)
                .truncationMode(.middle)
            if let added, let removed, added + removed > 0 {
                DiffStat(additions: added, deletions: removed, font: .code(size: s * 0.88, weight: .medium))
            }
        }
        .padding(.leading, s * 0.38)
        .padding(.trailing, s * 0.6)
        .frame(minHeight: s * 1.85)
        .background(tint.fill, in: RoundedRectangle(cornerRadius: s * 0.48, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: s * 0.48, style: .continuous).strokeBorder(tint.edge, lineWidth: 0.75))
        .accessibilityElement(children: .combine)
    }

    private var name: String {
        let folder = path.hasSuffix("/")
        let last = ((folder ? String(path.dropLast()) : path) as NSString).lastPathComponent
        return folder ? last + "/" : last
    }
}

/// A form (Settings and what it opens) whose rows are cards in the look's own colour: the system's
/// are a plain grey, which is no colour of a dark theme's.
struct CardForm<Content: View>: View {
    @ViewBuilder var content: Content

    var body: some View { Form { Group { content }.cardRows() } }
}

/// The same for a grouped list.
struct CardList<Content: View>: View {
    @ViewBuilder var content: Content

    var body: some View { List { Group { content }.cardRows() } }
}

private extension View {
    func cardRows() -> some View { listRowBackground(Trek.row).listRowSeparatorTint(Trek.border) }
}

/// The ground behind a screen, with the background art Settings › Appearance (or the Mac) has
/// there (`ArtBackdrop`): edge to edge under its scrim, or at the top fading into the ground.
/// `always` is the welcome screen's ridge, there whatever the setting. Otherwise the plain
/// background, as a new Mac shows it.
struct RidgeBackdrop: View {
    var height: CGFloat = 320
    var always = false
    /// The thread list is the phone's sidebar: the art "in the sidebar" shows only there.
    var surface = ArtSurface.threadList
    /// A column's own ground, which beside an iPad's sidebar is the window's one ground
    /// (`SharedGround`), so the art doesn't start again at the columns' edge.
    var yields = false
    /// A screen with little written on it: art that fills it is drawn as it is (`QuietGround`),
    /// and its words stand on `overArt()`.
    var quiet = false
    @Environment(\.sharedBackdrop) private var shared

    var body: some View {
        if quiet, ArtBackdrop.fills(surface) {
            QuietGround(surface: surface)
        } else if yields, shared {
            SharedGround(sidebar: surface == .threadList)
        } else {
            ground
        }
    }

    private var ground: some View {
        ZStack(alignment: .top) {
            Trek.background
            if !always {
                ArtBackdrop(surface: surface, height: height)
            } else {
                Image("Backdrop")
                    .resizable()
                    .interpolation(.none)
                    .scaledToFill()
                    .frame(height: height)
                    .clipped()
                    .opacity(0.9)
                    .mask(LinearGradient(stops: [.init(color: .black, location: 0), .init(color: .black.opacity(0.6), location: 0.55),
                                                 .init(color: .clear, location: 1)], startPoint: .top, endPoint: .bottom))
            }
        }
        .ignoresSafeArea()
    }
}

/// The toast over everything. It comes in from the top and goes back up the way it came, by
/// itself or flicked: the finger moves it one to one, a flick carries it off at the finger's speed,
/// pulled down it gives a little and springs back. While a finger is on it, it stays. Something
/// that went wrong is felt as well as shown.
struct ToastOverlay: View {
    /// False for a second copy over something that covers the app's own (the image viewer): what
    /// went wrong is felt once.
    var feels = true
    /// A page's bar, which the toast comes in under: its title and buttons stay in reach. It's as
    /// high at every text size.
    static let bar: CGFloat = 54
    @Environment(AppModel.self) private var model
    /// How far the finger has it from its place (up is negative).
    @State private var drag: CGFloat = 0
    @State private var holding = false
    @MotionAllowed private var motion

    var body: some View {
        ZStack(alignment: .top) {
            if let toast = model.toast, !feels || model.toastSheets == 0 {
                ToastView(toast: toast)
                    .offset(y: drag)
                    .gesture(swipe)
                    .accessibilityAction(named: "Dismiss") { model.dismissToast() }
                    .transition(motion ? .move(edge: .top).combined(with: .opacity) : .opacity)
                    .padding(.top, Self.bar + 4)
            }
        }
        .sensoryFeedback(trigger: model.toast) { [feels] _, new in feels && new?.isError == true ? .error : nil }
        .onChange(of: model.toast?.id) { _, id in
            // A new toast starts in its place, wherever the finger left the last one.
            guard id != nil, drag != 0 else { return }
            var t = Transaction()
            t.disablesAnimations = true
            withTransaction(t) { drag = 0 }
        }
    }

    private var swipe: some Gesture {
        DragGesture(minimumDistance: 4)
            .onChanged { value in
                if !holding {
                    holding = true
                    model.holdToast(true)
                }
                let dy = value.translation.height
                // Up, the way out, follows the finger; down there's nowhere to go: it gives less
                // the further it's pulled.
                drag = dy < 0 ? dy : Fling.rubberBand(dy, size: 80)
            }
            .onEnded { value in
                holding = false
                let v = value.velocity.height
                let resting = value.translation.height + Fling.carry(v)
                if v <= 0, value.translation.height < -28 || resting < -80 {
                    // Off the way it was going, at the speed it was going.
                    withAnimation(motion ? .interpolatingSpring(duration: 0.3, bounce: 0, initialVelocity: Fling.relative(-v, over: 80)) : .easeOut(duration: 0.15)) {
                        model.dismissToast()
                    }
                } else {
                    model.holdToast(false)
                    withAnimation(motion ? .interpolatingSpring(duration: 0.35, bounce: 0.2, initialVelocity: Fling.relative(v, over: -drag)) : .snappy(duration: 0.2)) {
                        drag = 0
                    }
                }
            }
    }
}

extension View {
    /// On a sheet: the toast shows here, not dimmed behind it.
    func showsToasts() -> some View { modifier(ShowsToasts()) }
}

private struct ShowsToasts: ViewModifier {
    @Environment(AppModel.self) private var model

    func body(content: Content) -> some View {
        content
            .overlay(alignment: .top) { ToastOverlay(feels: false) }
            .onAppear { model.toastSheets += 1 }
            .onDisappear { model.toastSheets -= 1 }
    }
}

/// A floating message at the top: pairing done, an action that failed.
struct ToastView: View {
    var toast: Toast
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: toast.isError ? "exclamationmark.circle.fill" : "checkmark.circle.fill")
                .foregroundStyle(toast.isError ? Trek.failed : Trek.done)
            Text(toast.text).font(.ui(.subheadline).weight(.medium)).lineLimit(size.isAccessibilitySize ? 5 : 2)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 11)
        .glassEffect(.regular, in: RoundedRectangle(cornerRadius: Trek.corner(.panel), style: .continuous))
        .groundsGlass(RoundedRectangle(cornerRadius: Trek.corner(.panel), style: .continuous))
        .padding(.horizontal, 24)
    }
}
