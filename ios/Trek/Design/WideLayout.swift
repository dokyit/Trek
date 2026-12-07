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
}

/// The ground of the row whose thread or note is open beside a sidebar (an iPad).
struct PickedGround: View {
    var picked: Bool

    var body: some View {
        if picked {
            RoundedRectangle(cornerRadius: Trek.corner(12), style: .continuous)
                .fill(Trek.foreground.opacity(0.08))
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
