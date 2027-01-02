import SwiftUI
import UIKit

// The two columns of a wide Basecamp (an iPad's pane). With something to answer or to review the
// lists have the wide one; with nothing in it but its line, the range's numbers do. They go over
// when nothing under a finger would move.

/// Where a wide Basecamp has the range's numbers.
nonisolated enum NumbersPlace: Equatable {
    /// In the narrow column, under the limits.
    case beside
    /// In the wide column, under the line that says nothing needs the user.
    case main

    /// `clear`: nothing is listed. `artComesUp`: nothing runs either, and the look's art has the
    /// wide column to itself (`BasecampIdleGround`).
    static func of(clear: Bool, artComesUp: Bool) -> NumbersPlace {
        clear && !artComesUp ? .main : .beside
    }

    enum Follows: Equatable {
        case now
        /// Once this many seconds pass without a touch.
        case after(TimeInterval)
        /// Not while the page is as it is.
        case later
    }

    /// How long the page is left alone before its columns change by themselves.
    static let rest: TimeInterval = 2.5

    /// When the numbers may go where they belong now. Never under a finger or soon after one,
    /// and never while the page is scrolled: what is read then would leave the screen. Nor while
    /// VoiceOver reads it, whose place on the page isn't known: the page's line brings the rows.
    static func follows(seen: Bool, atTop: Bool, touched: Bool, spoken: Bool, sinceTouch: TimeInterval) -> Follows {
        guard seen else { return .now }
        guard atTop, !touched, !spoken else { return .later }
        return sinceTouch >= rest ? .now : .after(rest - sinceTouch)
    }
}

/// What decides whether the numbers go over: asked again when one of these changes.
struct Following: Equatable {
    var due: NumbersPlace
    var place: NumbersPlace?
    var loaded: Bool
    var seen: Bool
    var spoken: Bool
    var touched: Bool
    var atTop: Bool
}

/// Watches a page for fingers and for its top, and lets it follow what is due.
struct PageRest: ViewModifier {
    struct State: Equatable {
        /// A finger is on the page, and when the last one left it or the page came back to its top.
        var touched = false
        var lifted = Date.distantPast
        var atTop = true
    }

    /// Whether the page has two columns; one column has nothing to follow, and isn't watched.
    var on: Bool
    @Binding var rest: State
    var following: Following
    var follow: () async -> Void

    func body(content: Content) -> some View {
        content
            .onScrollGeometryChange(for: Bool.self) { $0.contentOffset.y + $0.contentInsets.top < 8 } action: { _, top in
                rest.atTop = top
                // A flick still runs once the finger is off: the rest starts when it's back at the top.
                if top { rest.lifted = .now }
            }
            .gesture(TouchWatch(on: on) { down in
                rest.touched = down
                if !down { rest.lifted = .now }
            })
            .task(id: following) { await follow() }
    }
}

/// What stands now, the limits and the range's numbers, in two columns. One layout for both
/// places, so the numbers are the same view in each: a bar being read stays picked.
struct BasecampColumns: Layout {
    var place: NumbersPlace
    /// The narrow column's width.
    var side: CGFloat
    static let gap: CGFloat = 40
    var spacing: CGFloat = 28

    private var stack: AnyLayout { AnyLayout(VStackLayout(alignment: .leading, spacing: spacing)) }

    /// A column's views, top to bottom, without one that has nothing in it (no plan's limits).
    private func column(_ views: Subviews, _ indices: [Int], _ width: CGFloat) -> Subviews {
        views[indices.filter { views[$0].sizeThatFits(ProposedViewSize(width: width, height: nil)).height > 0 }]
    }

    private func columns(_ width: CGFloat, _ views: Subviews) -> [(width: CGFloat, views: Subviews)] {
        let main = max(0, width - side - Self.gap)
        return [(main, column(views, place == .main ? [0, 2] : [0], main)),
                (side, column(views, place == .main ? [1] : [1, 2], side))]
    }

    private func size(_ width: CGFloat, _ views: Subviews) -> CGSize {
        var cache = stack.makeCache(subviews: views)
        return stack.sizeThatFits(proposal: ProposedViewSize(width: width, height: nil), subviews: views, cache: &cache)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.replacingUnspecifiedDimensions(by: CGSize(width: 700, height: 0)).width
        return CGSize(width: width, height: columns(width, subviews).map { size($0.width, $0.views).height }.max() ?? 0)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var x = bounds.minX
        for (width, views) in columns(bounds.width, subviews) {
            var cache = stack.makeCache(subviews: views)
            let high = size(width, views).height
            stack.placeSubviews(in: CGRect(x: x, y: bounds.minY, width: width, height: high),
                                proposal: ProposedViewSize(width: width, height: nil), subviews: views, cache: &cache)
            x += width + Self.gap
        }
    }
}

/// The page's line while rows that came in under a finger wait to be shown: what they are, and a
/// tap brings them.
struct BasecampArrived: View {
    var rows: [ReviewRow]
    var show: () -> Void

    nonisolated static func words(needs: Int, review: Int) -> String {
        needs > 0 ? "\(needs) \(needs == 1 ? "thread needs" : "threads need") you"
            : "\(review) \(review == 1 ? "thread needs" : "threads need") review"
    }

    var body: some View {
        let needs = rows.count { $0.needsYou == true }
        Button(action: show) {
            HStack(spacing: 6) {
                Text(Self.words(needs: needs, review: rows.count - needs)).fontWeight(.semibold)
                Image(systemName: "chevron.down").font(.system(size: 11, weight: .semibold)).foregroundStyle(Trek.muted)
            }
            .font(.ui(.headline))
            .foregroundStyle(needs > 0 ? Trek.needsYou : Trek.foreground)
            // 44 to the finger, a line's height on the page.
            .contentShape(Rectangle().inset(by: -12))
        }
        .buttonStyle(.press)
        .accessibilityHint("Shows them here")
        .accessibilityAddTraits(.isHeader)
    }
}

/// Says when a finger comes down on a view and when the last one leaves. It only watches: it
/// never takes a touch, so what is under the finger works as it did.
struct TouchWatch: UIGestureRecognizerRepresentable {
    var on: Bool
    var changed: (Bool) -> Void

    func makeUIGestureRecognizer(context: Context) -> Recognizer { Recognizer() }
    func updateUIGestureRecognizer(_ recognizer: Recognizer, context: Context) {
        recognizer.changed = changed
        if recognizer.isEnabled != on { recognizer.isEnabled = on }
    }

    final class Recognizer: UIGestureRecognizer {
        var changed: ((Bool) -> Void)?
        private var down: Set<UITouch> = []
        private var told = false

        override init(target: Any?, action: Selector?) {
            super.init(target: target, action: action)
            cancelsTouchesInView = false
            delaysTouchesEnded = false
        }

        override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
            if down.isEmpty { tell(true) }
            down.formUnion(touches)
        }
        override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) { left(touches) }
        override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) { left(touches) }

        private func left(_ touches: Set<UITouch>) {
            down.subtract(touches)
            if down.isEmpty { state = .failed }
        }

        override func reset() {
            super.reset()
            down = []
            tell(false)
        }
        /// Only what changed: a reset without a touch says nothing.
        private func tell(_ on: Bool) {
            guard told != on else { return }
            told = on
            changed?(on)
        }
        override func canPrevent(_ other: UIGestureRecognizer) -> Bool { false }
        override func canBePrevented(by other: UIGestureRecognizer) -> Bool { false }
    }
}
