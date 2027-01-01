import SwiftUI

// Small pieces the Mac screens share: the card, the usage bar, reset times and a layout
// that wraps words and chips like a paragraph.

/// Which machine a host-wide screen (Notes, Basecamp, Usage, Search) shows: nothing with one
/// paired, a menu of them all with more. Picking sets `selectedHostId`, and the screens bound
/// to `model.selected` follow it.
struct MachinePicker: View {
    /// For what only a computer has (Basecamp, Usage): this phone isn't offered, and the one
    /// shown is `model.computer`.
    var computersOnly = false
    @Environment(AppModel.self) private var model

    private var choices: [HostLink] { computersOnly ? model.links.filter { !$0.isPhone } : model.links }
    private var current: HostLink? { computersOnly ? model.computer : model.selected }

    var body: some View {
        if choices.count > 1 {
            Menu {
                Picker("Machine", selection: Binding(
                    get: { current?.id },
                    set: { model.selectedHostId = $0 })) {
                    ForEach(choices) { link in
                        Label(link.name, symbol: link.connection == .connected ? TrekSymbol.computer : "wifi.exclamationmark")
                            .tag(Optional(link.id))
                    }
                }
            } label: {
                Label(current?.name ?? "Machine", symbol: TrekSymbol.computer)
                    .font(.ui(.subheadline).weight(.medium))
                    .foregroundStyle(Trek.muted)
            }
            .accessibilityLabel("Machine")
        }
    }
}

extension View {
    /// The dashboard's surface, as the Mac draws its panels: the muted fill, a hairline edge.
    func card(radius: Trek.Corner = .card, padding: CGFloat = 16) -> some View {
        self
            .padding(padding)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Trek.surface, in: RoundedRectangle(cornerRadius: Trek.corner(radius), style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Trek.corner(radius), style: .continuous).strokeBorder(Trek.border, lineWidth: 0.75))
    }
}

/// How much of a limit is used: red from 90%, full ink from 70%.
struct UsageBar: View {
    /// 0–100.
    var percent: Double
    /// The colour by what's left (the "Left on" tiles) rather than what's used.
    var left = false
    var height: CGFloat = 5
    /// Where an even pace would have it by now, 0 to 1: a mark over the bar.
    var pace: Double? = nil

    var body: some View {
        GeometryReader { g in
            ZStack(alignment: .leading) {
                Capsule().fill(Trek.foreground.opacity(0.09))
                Capsule().fill(color)
                    .frame(width: max(height, g.size.width * min(max(percent, 0), 100) / 100))
                    .opacity(percent > 0 ? 1 : 0)
                if let pace {
                    // A line in the text's colour inside a halo of the page's, so it shows over
                    // the track and over a fill of any colour.
                    Rectangle().fill(Trek.foreground).frame(width: 1.5, height: height + 6)
                        .padding(.horizontal, 1)
                        .background(Trek.background.opacity(0.9))
                        .offset(x: g.size.width * min(max(pace, 0), 1) - 1.75)
                }
            }
            .frame(height: g.size.height)
        }
        .frame(height: height)
        .accessibilityHidden(true)
    }

    private var color: Color {
        if left {
            percent <= 10 ? Trek.failed : percent <= 30 ? Trek.caution : Trek.foreground.opacity(0.85)
        } else {
            percent >= 90 ? Trek.failed : percent >= 70 ? Trek.caution : Trek.foreground.opacity(0.85)
        }
    }
}

enum Resets {
    /// When a limit resets, as the Mac's Usage popover says it: "in 42m", "in 2h 10m", "Fri 9:41 AM
    /// (in 4d)".
    static func until(_ ms: Int64, now: Date = .now) -> String {
        let s = max(0, Int((Double(ms) / 1000 - now.timeIntervalSince1970).rounded()))
        switch s {
        case ..<60: return "in under a minute"
        case ..<3600: return "in \(s / 60)m"
        case ..<86_400: return "in \(s / 3600)h \(s % 3600 / 60)m"
        default:
            let day = Date(timeIntervalSince1970: Double(ms) / 1000).formatted(.dateTime.weekday(.abbreviated).hour().minute())
            return "\(day) (in \(s / 86_400)d)"
        }
    }

    /// "7:41 PM" today, "Oct 1, 7:41 PM" another day (the Mac's `clock`).
    static func clock(_ ms: Int64) -> String {
        let date = Date(timeIntervalSince1970: Double(ms) / 1000)
        return Calendar.current.isDateInToday(date)
            ? date.formatted(date: .omitted, time: .shortened)
            : date.formatted(.dateTime.month(.abbreviated).day().hour().minute())
    }
}

/// Lays its children out like words in a paragraph: left to right, wrapping onto new lines, each
/// line's children centred on one another.
struct WordFlow: Layout {
    var spacing: CGFloat = 5
    var lineSpacing: CGFloat = 4

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let lines = lines(width: proposal.width ?? .infinity, subviews: subviews)
        let height = lines.reduce(0) { $0 + $1.height } + CGFloat(max(lines.count - 1, 0)) * lineSpacing
        let width = lines.map(\.width).max() ?? 0
        return CGSize(width: proposal.width ?? width, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var y = bounds.minY
        for line in lines(width: bounds.width, subviews: subviews) {
            var x = bounds.minX
            for i in line.items {
                let size = Self.size(subviews[i], within: bounds.width)
                subviews[i].place(at: CGPoint(x: x, y: y + (line.height - size.height) / 2), proposal: ProposedViewSize(size))
                x += size.width + spacing
            }
            y += line.height + lineSpacing
        }
    }

    /// A part wider than the whole line (a long name) gives way within it.
    private static func size(_ view: LayoutSubview, within width: CGFloat) -> CGSize {
        let own = view.sizeThatFits(.unspecified)
        return own.width <= width ? own : view.sizeThatFits(ProposedViewSize(width: width, height: nil))
    }

    private struct Line {
        var items: [Int] = []
        var width: CGFloat = 0
        var height: CGFloat = 0
    }

    private func lines(width: CGFloat, subviews: Subviews) -> [Line] {
        var out: [Line] = []
        var line = Line()
        for (i, view) in subviews.enumerated() {
            let size = Self.size(view, within: width)
            let extra = line.items.isEmpty ? size.width : spacing + size.width
            if !line.items.isEmpty, line.width + extra > width {
                out.append(line)
                line = Line()
            }
            line.width += line.items.isEmpty ? size.width : spacing + size.width
            line.height = max(line.height, size.height)
            line.items.append(i)
        }
        if !line.items.isEmpty { out.append(line) }
        return out
    }
}
