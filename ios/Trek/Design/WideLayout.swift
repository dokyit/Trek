import SwiftUI
import UIKit

extension Trek {
    /// The widest a transcript's text runs, as a book's measure: an iPad's detail column (or a
    /// window in Stage Manager) is wider than lines read well. An iPhone never reaches it.
    static let readableWidth: CGFloat = 760
}

extension View {
    /// At most `Trek.readableWidth` (plus `extra`, for a part with insets of its own), centred in
    /// what it's given.
    func readableWidth(extra: CGFloat = 0) -> some View {
        frame(maxWidth: Trek.readableWidth + extra).frame(maxWidth: .infinity)
    }
}

extension EnvironmentValues {
    /// Set on the view a split view's detail column starts with (an iPad's thread or note beside
    /// its list): `dismiss` can't take that one away, so going (deleted, gone) clears the pick.
    @Entry var leaveDetail: (() -> Void)? = nil
    /// The sidebar beside this, for what needs its room for a moment; nil where there's none.
    @Entry var sidebar: SidebarRoom? = nil
    /// Beside an iPad's sidebar: the columns' grounds (`RidgeBackdrop(yields:)`, `ColumnGround`)
    /// are the window's one ground (`SharedGround`), laid out across the window, not the column.
    @Entry var sharedBackdrop = false
}

extension View {
    /// The root of a column beside an iPad's sidebar: the split view's own column grounds (the
    /// sidebar's panel, the detail's solid colour) cleared, so the one backdrop behind both shows.
    func clearsColumn(_ on: Bool = true) -> some View { modifier(ClearsColumn(on: on)) }
}

/// A ground that lets the shared backdrop through but still counts as one: given `.clear`,
/// SwiftUI reads no ground, and the split view keeps its own (the sidebar's lighter panel).
let yieldedGround = Color.black.opacity(0.001)

private struct ClearsColumn: ViewModifier {
    var on = true
    @Environment(\.sharedBackdrop) private var shared

    func body(content: Content) -> some View {
        if shared, on {
            content
                .containerBackground(yieldedGround, for: .navigation)
                .containerBackground(yieldedGround, for: .navigationSplitView)
        } else {
            content
        }
    }
}

/// A screen's plain ground; beside an iPad's sidebar, the window's one ground (`SharedGround`).
struct ColumnGround: View {
    var color: Color = Trek.background
    @Environment(\.sharedBackdrop) private var shared

    var body: some View {
        if shared { SharedGround() } else { color }
    }
}

/// The ground of an iPad's split view, the same in each column: the theme's colour, and its art
/// laid out across the window (not the column), so it runs on from the sidebar into the detail
/// without starting again at their edge. Art that fills the chat fills both columns; art only the
/// sidebar has (in the sidebar, or at the top of the list) stays under the sidebar, and the
/// detail is the plain colour beside it. (Each column draws it rather than one view behind both:
/// the split view puts a panel of its own under the sidebar wherever the list leaves it bare.)
struct SharedGround: View {
    /// Drawn in the sidebar.
    var sidebar = false

    var body: some View {
        ZStack(alignment: .top) {
            Trek.background
            ArtBackdrop(surface: .thread)
            if sidebar, !ArtBackdrop.fills(.thread) {
                ArtBackdrop(surface: .threadList, height: 300)
            }
        }
        .ignoresSafeArea()
        .accessibilityHidden(true)
        .allowsHitTesting(false)
    }
}

/// Behind the whole split view, for what no column covers (its bars' edges), and over it the line
/// the Mac's sidebar has at its edge: the sidebar told apart by a hairline, not a new ground.
struct SplitBackdrop: View {
    var body: some View { SharedGround() }
}

/// An iPad's sidebar, as the page beside it may ask of it. One object for as long as the split view
/// stands, so a list that changes redraws nothing beside it.
@Observable
final class SidebarRoom {
    /// The room the sidebar takes while it's shown (the split view's column is set to this).
    nonisolated static let width: CGFloat = 340
    /// The window's width: what the page would have with the sidebar out of the way.
    fileprivate(set) var whole: CGFloat = 0
    /// What the split view shows.
    var columns: NavigationSplitViewVisibility {
        // Brought back by hand: it's the reader's again.
        didSet { if columns != .detailOnly { yielded = false } }
    }
    @ObservationIgnored private var yielded = false

    init(columns: NavigationSplitViewVisibility) { self.columns = columns }

    func measured(_ width: CGFloat) { if width != whole { whole = width } }

    /// Puts the sidebar away, for a page that needs its room.
    func putAway() {
        guard columns != .detailOnly else { return }
        columns = .detailOnly
        yielded = true
    }

    /// The reader's own button: away, or back.
    func toggle() { columns = columns == .detailOnly ? .all : .detailOnly }

    /// Brings it back, if it was put away for a page and not by the reader.
    func bringBack() {
        if yielded { columns = .all }
    }
}

/// The sidebar's own button, in place of the split view's (which comes on glass): in the sidebar's
/// bar it puts the sidebar away, and in the bar of the page beside it, it brings it back.
struct SidebarButton: ToolbarContent {
    var room: SidebarRoom
    /// Read where a view's body is: the bar is drawn again when the sidebar comes or goes.
    var hidden: Bool

    var body: some ToolbarContent {
        ToolbarItem(placement: .topBarLeading) {
            Button(hidden ? "Show sidebar" : "Hide sidebar", systemImage: "sidebar.left") {
                withAnimation { room.toggle() }
            }
            .keyboardShortcut("s", modifiers: [.control, .command])
        }
        .plainInBar()
    }
}

extension View {
    /// A page beside an iPad's sidebar, at the root of its stack or pushed there: while the
    /// sidebar is away, its bar has the button that brings it back. Nothing where there is no
    /// sidebar (an iPhone). `on`: false where the page is in a sheet, which stands over both.
    func bringsSidebarBack(_ on: Bool = true) -> some View { modifier(BringsSidebarBack(on: on)) }
}

private struct BringsSidebarBack: ViewModifier {
    var on: Bool
    @Environment(\.sidebar) private var sidebar

    func body(content: Content) -> some View {
        if on, let sidebar {
            content
                .toolbar(removing: .sidebarToggle)
                .toolbar {
                    if sidebar.columns == .detailOnly { SidebarButton(room: sidebar, hidden: true) }
                }
        } else {
            content
        }
    }
}

extension View {
    /// A pane's title (`navigationTitle`) at the start of its bar, in the size of a section's
    /// title: the page under it starts with what it's for, and the system's own title there is
    /// the largest words on the screen. `on`: false leaves the bar as it is (an iPhone). `inset`:
    /// how far the page's own words start past the bar's first item, so the title starts where
    /// they do. Applied before `bringsSidebarBack`: the bar's items stand in order from the
    /// outermost `toolbar`, and the sidebar's button is first.
    func paneTitle(_ title: String, on: Bool = true, inset: CGFloat = 0) -> some View {
        modifier(PaneTitle(title: title, on: on, inset: inset))
    }
}

private struct PaneTitle: ViewModifier {
    var title: String
    var on: Bool
    var inset: CGFloat
    @Environment(\.sidebar) private var sidebar

    func body(content: Content) -> some View {
        // Beside the sidebar's button it stands as the bar puts it.
        let first = sidebar?.columns != .detailOnly
        content
            .toolbar(removing: on ? .title : nil)
            .toolbar {
                if on {
                    ToolbarItem(placement: .topBarLeading) {
                        Text(title)
                            .font(.ui(.title3))
                            .fontWeight(.semibold)
                            .foregroundStyle(Trek.foreground)
                            .lineLimit(1)
                            .fixedSize()
                            .barText()
                            .padding(.leading, first ? inset : 0)
                            .accessibilityAddTraits(.isHeader)
                    }
                    .plainInBar()
                }
            }
    }
}

extension GeometryProxy {
    /// How much bigger the screen shows this than it's laid out: 1, but for the screenshots of an
    /// iPad on its side (`DebugCanvas`), which are drawn smaller. A place in the window
    /// (`.global`) is divided by it to be one in the view's own points.
    var drawnScale: CGFloat {
        let shown = frame(in: .global).width
        return size.width > 0 && shown > 0 ? shown / size.width : 1
    }
}

struct SidebarHairline: View {
    /// The sidebar's trailing edge in the window; nil while it's hidden.
    var edge: CGFloat?
    @Environment(\.colorScheme) private var scheme
    @Environment(\.displayScale) private var scale

    var body: some View {
        GeometryReader { g in
            let shown = g.drawnScale
            if let edge, edge - g.frame(in: .global).minX > 0 {
                Rectangle()
                    .fill(Trek.foreground.opacity(scheme == .dark ? 0.14 : 0.12))
                    .frame(width: 1 / scale)
                    .offset(x: (edge - g.frame(in: .global).minX) / shown - 1 / scale)
            }
        }
        .ignoresSafeArea()
        .accessibilityHidden(true)
        .allowsHitTesting(false)
    }
}

/// The ground of the row whose thread or note is open beside a sidebar (an iPad).
struct PickedGround: View {
    var picked: Bool

    var body: some View {
        if picked {
            // Over art the tint stands on the look's ground: a lighter row would take the grey
            // words on it under their contrast.
            RoundedRectangle(cornerRadius: Trek.corner(.control), style: .continuous)
                .fill(Trek.foreground.opacity(0.08))
                .background(Trek.underCard, in: RoundedRectangle(cornerRadius: Trek.corner(.control), style: .continuous))
                .padding(.horizontal, 8)
                .padding(.vertical, 2)
                .accessibilityHidden(true)
        }
    }
}

/// A list row that pushes its value onto the stack (an iPhone) or, given `pick`, opens it beside
/// a sidebar (an iPad). A plain button there, not the list's own selection: that drew a hard
/// outline over the row, and the picked row has its own ground (`PickedGround`).
struct PickOrPush<Label: View>: View {
    var id: String
    var pick: ((String) -> Void)?
    @ViewBuilder var label: () -> Label

    var body: some View {
        if let pick {
            Button { pick(id) } label: {
                label().frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
        } else {
            NavigationLink(value: id, label: label)
                .navigationLinkIndicatorVisibility(.hidden)
        }
    }
}

/// What the app calls the device it's on, in what it says: "this iPad" on an iPad.
nonisolated enum ThisDevice {
    /// From the hardware's model ("iPad16,3"; a simulator says which it stands for), not
    /// `UIDevice`, so text made off the main actor can say it too.
    static let noun: String = {
        var model = ProcessInfo.processInfo.environment["SIMULATOR_MODEL_IDENTIFIER"] ?? ""
        if model.isEmpty {
            var info = utsname()
            uname(&info)
            model = withUnsafeBytes(of: &info.machine) { String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self) }
        }
        return model.hasPrefix("iPad") ? "iPad" : "iPhone"
    }()
    static var isPad: Bool { noun == "iPad" }
    /// Its name as a machine in the list (`PhoneHost`): "This iPhone".
    static var name: String { "This \(noun)" }
}

extension View {
    /// A scrolling list or page wider than `width` (an iPad) keeps its rows in a centred column
    /// of that width, its ground and scrolling still edge to edge. Nothing changes on an iPhone.
    func readableMargins(_ width: CGFloat = 820) -> some View {
        modifier(ReadableMargins(width: width))
    }
}

private struct ReadableMargins: ViewModifier {
    var width: CGFloat
    @State private var side: CGFloat = 0

    func body(content: Content) -> some View {
        content
            .contentMargins(.horizontal, side, for: .scrollContent)
            .onGeometryChange(for: CGFloat.self) { max(0, (($0.size.width - width) / 2).rounded()) } action: { side = $0 }
    }
}
