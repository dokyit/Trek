import SwiftUI

/// The new thread box's controls and Start, every one whole in any width. In one row where they
/// fit, the second group's (Access, Plan, the worktree) losing their words one by one first.
/// Where even that is too wide (a phone, an iPad's narrow pane) in two rows: what the thread is
/// about and who works on it above, how it works below, with Start at the end. Nothing scrolls,
/// and nothing is rebuilt when the form changes: an open menu or picker stays.
struct ControlRows: Layout {
    /// Between two controls (each has 8 inside).
    var spacing: CGFloat = 4
    /// Before Start.
    var gap: CGFloat = 8

    /// Where a control stands, and what it gives up.
    nonisolated struct Place: Equatable, Sendable {
        /// In two rows it stands in the second.
        var second = false
        /// It has a shorter form (`ViewThatFits`: its symbol alone, a model without its effort),
        /// and takes it before a control of its row with a higher number. Nil: it has none.
        var sheds: Int? = nil
        /// It stands at the end of the last row (Start).
        var end = false
    }

    /// What the layout knows of one control: its width with all it says, in its shorter form
    /// (`full` where it has none), and the least it takes with its name cut short, which is the
    /// last resort.
    nonisolated struct Part: Equatable {
        var full: CGFloat
        var short: CGFloat
        var least: CGFloat
        var place = Place()

        init(full: CGFloat, short: CGFloat? = nil, least: CGFloat, place: Place = Place()) {
            (self.full, self.short, self.least, self.place) = (full, short ?? full, least, place)
        }
    }

    nonisolated struct Spot: Equatable {
        var row: Int
        var x: CGFloat
        var width: CGFloat
    }

    /// Each control's row, place and width in a box `width` wide, in the order given.
    nonisolated static func spots(_ parts: [Part], width: CGFloat, spacing: CGFloat = 4, gap: CGFloat = 8) -> [Spot] {
        let ends = parts.indices.filter { parts[$0].place.end }
        let rest = parts.indices.filter { !parts[$0].place.end }
        let first = rest.filter { !parts[$0].place.second }
        let second = rest.filter { parts[$0].place.second }
        let endWidth = run(ends.map { parts[$0].full }, spacing)
        let tail = ends.isEmpty ? 0 : endWidth + gap
        var spots = [Spot](repeating: Spot(row: 0, x: 0, width: 0), count: parts.count)

        func lay(_ ids: [Int], _ widths: [CGFloat], row: Int) {
            var x: CGFloat = 0
            for (i, w) in zip(ids, widths) {
                spots[i] = Spot(row: row, x: x, width: w)
                x += w + spacing
            }
        }
        func layEnds(row: Int) {
            var x = width - endWidth
            for i in ends {
                spots[i] = Spot(row: row, x: x, width: parts[i].full)
                x += parts[i].full + spacing
            }
        }

        // One row. With no second group (a study session, a thread on this phone) there is only
        // the one, whatever it takes.
        let one = fitted(rest, in: width - tail, shedding: second.isEmpty ? rest : second, parts, spacing)
            ?? (second.isEmpty || first.isEmpty ? pressed(rest, in: width - tail, parts, spacing) : nil)
        if let one {
            lay(rest, one, row: 0)
            layEnds(row: 0)
            return spots
        }
        lay(first, fitted(first, in: width, shedding: first, parts, spacing) ?? pressed(first, in: width, parts, spacing), row: 0)
        lay(second, fitted(second, in: width - tail, shedding: second, parts, spacing) ?? pressed(second, in: width - tail, parts, spacing), row: 1)
        layEnds(row: 1)
        return spots
    }

    /// The widths `ids` take in `room`, those of `shedding` taking their shorter form in their
    /// order until the row fits. Nil: it doesn't, even so.
    private nonisolated static func fitted(_ ids: [Int], in room: CGFloat, shedding: [Int], _ parts: [Part], _ spacing: CGFloat) -> [CGFloat]? {
        var widths = Dictionary(uniqueKeysWithValues: ids.map { ($0, parts[$0].full) })
        func fits() -> Bool { run(ids.map { widths[$0] ?? 0 }, spacing) <= room + 0.5 }
        if fits() { return ids.map { widths[$0] ?? 0 } }
        let order = shedding.filter { parts[$0].place.sheds != nil }
            .sorted { (parts[$0].place.sheds ?? 0, $0) < (parts[$1].place.sheds ?? 0, $1) }
        for i in order {
            widths[i] = parts[i].short
            if fits() { return ids.map { widths[$0] ?? 0 } }
        }
        return nil
    }

    /// The last resort: every control that has a shorter form is in it, and the names share what
    /// the row still lacks, each by what it has to give.
    private nonisolated static func pressed(_ ids: [Int], in room: CGFloat, _ parts: [Part], _ spacing: CGFloat) -> [CGFloat] {
        var widths = ids.map { parts[$0].place.sheds != nil ? parts[$0].short : parts[$0].full }
        let over = run(widths, spacing) - room
        let give = zip(ids, widths).map { max(0, $1 - parts[$0].least) }
        let all = give.reduce(0, +)
        guard over > 0, all > 0 else { return widths }
        let share = min(1, over / all)
        for n in widths.indices { widths[n] -= give[n] * share }
        return widths
    }

    private nonisolated static func run(_ widths: [CGFloat], _ spacing: CGFloat) -> CGFloat {
        widths.reduce(0, +) + spacing * CGFloat(max(0, widths.count - 1))
    }

    private struct Made {
        var spots: [Spot]
        var sizes: [CGSize]
        /// Each row's height.
        var rows: [CGFloat]
    }

    private func made(width: CGFloat?, _ subviews: Subviews) -> (Made, CGFloat) {
        let parts = subviews.map { view in
            let full = view.sizeThatFits(.unspecified).width
            let place = view[ControlPlaceKey.self]
            // Offered a little less than it wants, a control with two forms answers with its
            // shorter one's width. One whose forms are the same (a model with no effort to lose)
            // answers with its name cut by that little: it has no shorter form.
            let offered = place.sheds == nil ? full : view.sizeThatFits(ProposedViewSize(width: full - 1, height: nil)).width
            let short = offered < full - 1.5 ? offered : full
            return Part(full: full, short: short, least: min(short, view.sizeThatFits(ProposedViewSize(width: 0, height: nil)).width),
                        place: place)
        }
        // Asked what it would like: one row, everything said.
        let ideal = Self.run(parts.map(\.full), spacing) + (parts.contains { $0.place.end } ? gap - spacing : 0)
        let width = width.flatMap { $0.isFinite ? $0 : nil } ?? ideal
        let spots = Self.spots(parts, width: width, spacing: spacing, gap: gap)
        let sizes = zip(subviews, spots).map { $0.sizeThatFits(ProposedViewSize(width: $1.width, height: nil)) }
        var rows: [CGFloat] = [0]
        for (spot, size) in zip(spots, sizes) {
            while rows.count <= spot.row { rows.append(0) }
            rows[spot.row] = max(rows[spot.row], size.height)
        }
        return (Made(spots: spots, sizes: sizes, rows: rows), width)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let (made, width) = made(width: proposal.width, subviews)
        return CGSize(width: width, height: made.rows.reduce(0, +))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let (made, _) = made(width: bounds.width, subviews)
        for (n, view) in subviews.enumerated() {
            let spot = made.spots[n], size = made.sizes[n]
            let top = made.rows.prefix(spot.row).reduce(0, +)
            view.place(at: CGPoint(x: bounds.minX + spot.x, y: bounds.minY + top + (made.rows[spot.row] - size.height) / 2),
                       anchor: .topLeading, proposal: ProposedViewSize(width: spot.width, height: size.height))
        }
    }
}

private nonisolated struct ControlPlaceKey: LayoutValueKey {
    static let defaultValue = ControlRows.Place()
}

extension View {
    /// Where this control stands in `ControlRows`, and what it gives up there.
    func controlPlace(second: Bool = false, sheds: Int? = nil, end: Bool = false) -> some View {
        layoutValue(key: ControlPlaceKey.self, value: ControlRows.Place(second: second, sheds: sheds, end: end))
    }
}
