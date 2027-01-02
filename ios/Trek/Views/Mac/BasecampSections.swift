import SwiftUI

// Basecamp's numbers, as the Mac draws them now (`basecamp_v2`): the range's totals, turns over
// time, how long agents waited, and tables by project and by model. On the page's own ground, no
// card: on a phone the Mac's row of figures stands three to a row and its tables are two-line
// rows; in a wide pane they are one column beside what needs the user (`BasecampNow`), or have
// its wide column while nothing does, the figures then side by side as on the Mac.

/// "Usage", and the range its numbers are for, picked at the title's end.
struct BasecampRangeTitle: View {
    @Binding var range: BasecampRange
    /// The picked range is still being read, with another's numbers under the title meanwhile.
    var reading = false

    var body: some View {
        HStack(alignment: .center, spacing: 8) {
            BasecampTitle(title: "Usage")
            if reading { ProgressView().controlSize(.small) }
            Spacer(minLength: 8)
            BasecampRangeMenu(range: $range, reading: reading)
        }
        // 44 to the finger, a title's height in the column.
        .padding(.vertical, -10)
    }
}

/// The range as a word that opens the three to pick from.
struct BasecampRangeMenu: View {
    @Binding var range: BasecampRange
    var reading = false

    var body: some View {
        Menu {
            Picker("Range", selection: $range.animation(.snappy)) {
                ForEach(BasecampRange.allCases) { Text($0.label).tag($0) }
            }
        } label: {
            HStack(spacing: 5) {
                Text(range.label)
                Image(systemName: "chevron.down").font(.system(size: 11, weight: .semibold))
            }
            .font(.ui(.subheadline))
            .foregroundStyle(Trek.muted)
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .accessibilityLabel("Range")
        .accessibilityValue(reading ? Text("\(range.label), reading") : Text(range.label))
    }
}

/// The range as three words in a row over its figures (a wide pane's column): the picked one in
/// ink, on the accent's line. Where they don't fit side by side (large text), the menu.
struct BasecampRangeTabs: View {
    @Binding var range: BasecampRange
    var reading = false

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 0) {
                ForEach(Array(BasecampRange.allCases.enumerated()), id: \.element) { i, r in
                    if i > 0 { Spacer(minLength: 10) }
                    Button { withAnimation(.snappy) { range = r } } label: {
                        Text(r.label)
                            .font(.ui(.subheadline))
                            .foregroundStyle(r == range ? Trek.foreground : Trek.muted)
                            .fixedSize()
                            .frame(minHeight: 44)
                            .overlay(alignment: .bottom) {
                                if r == range { Rectangle().fill(Trek.accent).frame(height: 2) }
                            }
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.press)
                    .accessibilityAddTraits(r == range ? .isSelected : [])
                    .accessibilityValue(r == range && reading ? Text("reading") : Text(verbatim: ""))
                }
            }
            .background(alignment: .bottom) { BasecampHairline() }
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Range")
            BasecampRangeMenu(range: $range, reading: reading)
        }
    }
}

/// A range in numbers, under its title: totals, turns over time, how long agents waited, and the
/// tables by project and by model.
struct BasecampNumbers: View {
    var recap: Basecamp
    var newThread: () -> Void

    var body: some View {
        if recap.empty == true {
            NoActivity(range: recap.range, newThread: newThread)
        } else {
            if let totals = recap.totals { Totals(totals: totals) }
            if let chart = recap.chart, !chart.bars.isEmpty { TurnsCard(chart: chart) }
            if let waits = recap.waits { WaitedSection(waits: waits) }
            if let rows = recap.projects, !rows.isEmpty { UsageTable(title: "Projects", rows: rows) }
            if let rows = recap.models, !rows.isEmpty { UsageTable(title: "Models", rows: rows) }
        }
    }
}

/// A section's title, with a count beside it (none at zero).
private struct SectionTitle: View {
    var title: String
    var count: Int? = nil

    var body: some View {
        HStack(spacing: 6) {
            Text(title).fontWeight(.semibold)
            if let count, count > 0 {
                Text("\(count)").monospacedDigit().foregroundStyle(Trek.muted)
            }
        }
        .font(.ui(.subheadline))
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}

// MARK: Totals

/// The range's totals. On a phone the cost leads and the rest stand three to a row (all in one in
/// a wide pane's wide column); in its narrow one they are a list, a figure a line.
private struct Totals: View {
    var totals: BasecampTotals
    @Environment(\.basecampWide) private var wide
    @Environment(\.basecampAcross) private var across

    private struct Figure: Identifiable {
        var label: String
        var value: String
        var alert = false
        var id: String { label }
    }

    private var figures: [Figure] {
        [
            Figure(label: "Threads", value: "\(totals.threads)"),
            Figure(label: "Turns", value: "\(totals.turns)"),
            Figure(label: "Tokens", value: totals.tokensLabel),
            Figure(label: "Failures", value: "\(totals.failed ?? 0)", alert: (totals.failed ?? 0) > 0),
            Figure(label: "Agent time", value: totals.agentTime),
        ]
    }

    /// Some of it has a price ("—" when none has).
    private var priced: Bool { totals.cost.contains(where: \.isNumber) }

    var body: some View {
        if wide {
            VStack(alignment: .trailing, spacing: 0) {
                ForEach(figures + [Figure(label: "Cost", value: priced ? "≈ \(totals.cost)" : totals.cost)]) { f in
                    HStack(alignment: .firstTextBaseline) {
                        Text(f.label).foregroundStyle(Trek.muted)
                        Spacer(minLength: 8)
                        Text(f.value).monospacedDigit().foregroundStyle(f.alert ? Trek.failed : Trek.foreground)
                    }
                    .font(.ui(.subheadline))
                    .lineLimit(1)
                    .frame(minHeight: 32)
                    .accessibilityElement(children: .combine)
                }
                if priced {
                    Text("at API prices").font(.ui(.footnote)).foregroundStyle(Trek.muted)
                }
            }
        } else {
            VStack(alignment: .leading, spacing: 16) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(priced ? "≈ \(totals.cost)" : totals.cost)
                        .scaledFont(28, weight: .semibold)
                        .monospacedDigit()
                        .lineLimit(1)
                        .minimumScaleFactor(0.6)
                    Text(priced ? "At API prices" : "No price for these tokens")
                        .font(.ui(.footnote))
                        .foregroundStyle(Trek.muted)
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(priced ? "Cost, about \(totals.cost) at API prices" : "Cost: no price for these tokens")
                Grid(alignment: .leading, horizontalSpacing: 14, verticalSpacing: 16) {
                    ForEach(0..<(figures.count + across - 1) / across, id: \.self) { r in
                        GridRow {
                            ForEach(0..<across, id: \.self) { c in
                                if r * across + c < figures.count {
                                    let f = figures[r * across + c]
                                    VStack(alignment: .leading, spacing: 3) {
                                        Text(f.label)
                                            .font(.ui(.footnote))
                                            .foregroundStyle(Trek.muted)
                                            .lineLimit(1)
                                        Text(f.value)
                                            .scaledFont(20, weight: .medium)
                                            .monospacedDigit()
                                            .lineLimit(1)
                                            .minimumScaleFactor(0.6)
                                            .foregroundStyle(f.alert ? Trek.failed : Trek.foreground)
                                    }
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .accessibilityElement(children: .combine)
                                } else {
                                    Color.clear.gridCellUnsizedAxes([.horizontal, .vertical])
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

// MARK: Turns

/// Turns over the range, a bar a stretch; tap a bar to read it ("2–3 PM · 4 turns · 12K tokens").
private struct TurnsCard: View {
    var chart: BasecampChart
    @State private var selected: Int?
    @State private var grown = 0.0
    @MotionAllowed private var motion

    private var line: String {
        if let s = selected, s < chart.bars.count { return chart.bars[s].line }
        return "Turns per \(chart.step)"
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline) {
                Text(line).lineLimit(1).contentTransition(.opacity)
                Spacer(minLength: 8)
                Text(chart.total).monospacedDigit()
            }
            .font(.ui(.footnote))
            .foregroundStyle(selected == nil ? Trek.muted : Trek.foreground)
            TurnsChart(chart: chart, progress: grown, selected: $selected)
        }
        .onAppear {
            guard motion else { grown = 1; return }
            grown = 0
            withAnimation(.smooth(duration: 0.8).delay(0.05)) { grown = 1 }
        }
    }
}

/// The bars, drawn as the Mac draws them: muted, at most 28 pt wide, the one being read darker,
/// the axis labels under their bars. They grow in one after another.
private struct TurnsChart: View, Animatable {
    var chart: BasecampChart
    var progress: Double
    /// The bar being read: a tap picks one, tapping it again puts it away.
    @Binding var selected: Int?

    static let height: CGFloat = 96
    /// Room under the bars for their labels, growing with the text.
    @ScaledMetric(relativeTo: .caption2) private var axis: CGFloat = 20
    /// A bar's widest: a week's seven stay bars, not blocks.
    private static let maxBar: CGFloat = 28

    var animatableData: Double {
        get { progress }
        set { progress = newValue }
    }

    private var gap: CGFloat { chart.bars.count > 40 ? 1 : 3 }

    var body: some View {
        GeometryReader { g in
            Canvas { ctx, size in draw(ctx, size) }
                .contentShape(Rectangle())
                .onTapGesture(coordinateSpace: .local) { at in
                    let i = bar(at: at.x, width: g.size.width)
                    withAnimation(.snappy(duration: 0.2)) { selected = selected == i ? nil : i }
                }
        }
        .frame(height: Self.height + axis)
        .sensoryFeedback(.selection, trigger: selected) { _, new in new != nil }
        .accessibilityElement()
        .accessibilityLabel("Turns per \(chart.step)")
        .accessibilityValue(selected.flatMap { chart.bars.indices.contains($0) ? chart.bars[$0].line : nil } ?? chart.total)
        .accessibilityAdjustableAction { direction in
            let n = chart.bars.count
            switch direction {
            case .increment: selected = min((selected ?? -1) + 1, n - 1)
            case .decrement: selected = max((selected ?? n) - 1, 0)
            @unknown default: break
            }
        }
    }

    /// The bar under `x`.
    private func bar(at x: CGFloat, width: CGFloat) -> Int {
        let n = chart.bars.count
        return min(max(Int((x / max(width, 1) * CGFloat(n)).rounded(.down)), 0), n - 1)
    }

    private func draw(_ ctx: GraphicsContext, _ size: CGSize) {
        let n = chart.bars.count
        guard n > 0 else { return }
        let ink = Trek.foreground
        let base = Self.height
        let slot = (size.width - gap * CGFloat(n - 1)) / CGFloat(n)
        let top = Double(chart.bars.map(\.turns).max() ?? 0)
        let x0 = { (i: Int) in CGFloat(i) * (slot + gap) }

        // The stretch being read.
        if let s = selected, s < n {
            ctx.fill(Path(CGRect(x: x0(s) - gap / 2, y: 0, width: slot + gap, height: base)), with: .color(ink.opacity(0.05)))
        }
        for (i, b) in chart.bars.enumerated() where b.turns > 0 && top > 0 {
            // One after another: each starts a little after the one before.
            let spread = 0.6
            let t = min(max(progress * (1 + spread) - Double(i) / Double(n) * spread, 0), 1)
            let h = max(CGFloat(Double(b.turns) / top * t) * (base - 2), 2 * t)
            let w = min(slot, Self.maxBar)
            let rect = CGRect(x: x0(i) + (slot - w) / 2, y: base - h, width: w, height: h)
            ctx.fill(Path(roundedRect: rect, cornerRadius: min(1.5, w / 2)), with: .color(ink.opacity(selected == i ? 0.8 : 0.42)))
        }
        // The baseline.
        ctx.fill(Path(CGRect(x: 0, y: base, width: size.width, height: 0.75)), with: .color(ink.opacity(0.12)))
        // Axis labels, each centred under its bar, kept inside the edges; one that would run into
        // the one before (large text, a narrow phone) is left out.
        var taken: CGFloat = -.infinity
        for tick in chart.ticks where tick.bar < n {
            let label = ctx.resolve(Text(tick.label).font(.ui(.caption2)).foregroundStyle(Trek.muted))
            let w = label.measure(in: size).width
            let x = min(max(x0(tick.bar) + slot / 2, w / 2), size.width - w / 2)
            guard x - w / 2 >= taken + 6 else { continue }
            taken = x + w / 2
            ctx.draw(label, at: CGPoint(x: x, y: base + 5), anchor: .top)
        }
    }
}

// MARK: Waited on you

/// Threads of "Waited on you" shown before "Show more".
private let waitedRows = 5

/// How long agents waited for the user's answers, and in which threads, longest first.
private struct WaitedSection: View {
    var waits: BasecampWaits
    @State private var expanded = false

    var body: some View {
        let shown = expanded ? waits.threads : Array(waits.threads.prefix(waitedRows))
        let line = Trek.foreground.opacity(0.07)
        VStack(alignment: .leading, spacing: 8) {
            SectionTitle(title: "Waited on you")
            VStack(alignment: .leading, spacing: 0) {
                HStack(alignment: .top, spacing: 0) {
                    figure("Median", waits.median)
                    figure("Average", waits.average).padding(.leading, 14).overlay(alignment: .leading) { Rectangle().fill(line).frame(width: 0.75) }
                    figure("Longest", waits.longest).padding(.leading, 14).overlay(alignment: .leading) { Rectangle().fill(line).frame(width: 0.75) }
                }
                .fixedSize(horizontal: false, vertical: true)
                Text("From an agent asking to your answer · \(waits.asks) \(waits.asks == 1 ? "ask" : "asks")")
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.muted)
                    .padding(.top, 10)
                    .padding(.bottom, shown.isEmpty ? 0 : 6)
                ForEach(shown) { t in
                    BasecampHairline()
                    NavigationLink(value: BasecampRoute.thread(t.threadId)) { WaitedRow(thread: t) }
                        .buttonStyle(.plain)
                }
            }
            if waits.threads.count > waitedRows {
                Button { withAnimation(.snappy) { expanded.toggle() } } label: {
                    Text(expanded ? "Show less" : "Show \(waits.threads.count - waitedRows) more")
                        .frame(minHeight: 44)
                        .contentShape(Rectangle())
                }
                .font(.ui(.footnote))
                .foregroundStyle(Trek.muted)
            }
            if let more = waits.more, more > 0, expanded || waits.threads.count <= waitedRows {
                Text("and \(more) more on the computer")
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.muted)
            }
        }
    }

    private func figure(_ label: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label).font(.ui(.footnote)).foregroundStyle(Trek.muted).lineLimit(1)
            Text(value).scaledFont(20, weight: .medium).monospacedDigit().lineLimit(1).minimumScaleFactor(0.6)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }
}

private struct WaitedRow: View {
    var thread: WaitedThread

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            AgentGlyph(thread.agent, size: 18).frame(minWidth: 22, minHeight: 20)
            VStack(alignment: .leading, spacing: 3) {
                Text(thread.title).font(.ui(.body)).lineLimit(1)
                Text(under).font(.ui(.footnote)).foregroundStyle(Trek.muted).lineLimit(1)
            }
            Spacer(minLength: 6)
            VStack(alignment: .trailing, spacing: 3) {
                Text(thread.waited).font(.ui(.subheadline).weight(.medium)).monospacedDigit()
                Text("longest \(thread.longest)").font(.ui(.footnote)).monospacedDigit().foregroundStyle(Trek.muted)
            }
            .fixedSize()
        }
        .padding(.vertical, 9)
        .frame(minHeight: 44)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(thread.title), \(under). Waited \(thread.waited), longest \(thread.longest)")
        .accessibilityAddTraits(.isButton)
    }

    private var under: String {
        [thread.project?.name ?? "No project", thread.subAgent == true ? "sub-agent" : nil].compactMap { $0 }.joined(separator: " · ")
    }
}

// MARK: Tables

/// A table by project or by model, a two-line row each: badge and name with its tokens, then its
/// threads, turns and failures with its cost.
private struct UsageTable: View {
    var title: String
    var rows: [BasecampRow]

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            SectionTitle(title: title)
            VStack(alignment: .leading, spacing: 0) {
                ForEach(Array(rows.enumerated()), id: \.element.id) { i, row in
                    if i > 0 { BasecampHairline() }
                    UsageTableRow(row: row)
                }
            }
        }
    }
}

private struct UsageTableRow: View {
    var row: BasecampRow

    private var figures: Text {
        // Verbatim: the Mac's figures, unlocalized ("1872 turns").
        var text = Text(verbatim: "\(row.threads) \(row.threads == 1 ? "thread" : "threads") · \(row.turns) \(row.turns == 1 ? "turn" : "turns")")
        if let failed = row.failed, failed > 0 {
            text = Text("\(text)\(Text(verbatim: " · "))\(Text(verbatim: "\(failed) failed").foregroundStyle(Trek.failed))")
        }
        return text
    }

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            Group {
                if let agent = row.agent {
                    AgentGlyph(agent, size: 18)
                } else if let project = row.project {
                    ProjectBadge(project: project, size: 18)
                } else {
                    Image(symbol: TrekSymbol.threads).font(.system(size: 13)).foregroundStyle(Trek.muted)
                }
            }
            .frame(minWidth: 22, minHeight: 20)
            VStack(alignment: .leading, spacing: 3) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(row.label).font(.ui(.body)).lineLimit(1)
                    Spacer(minLength: 6)
                    Text("\(row.tokensLabel) tokens").font(.ui(.subheadline).weight(.medium)).monospacedDigit().fixedSize()
                }
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    figures.lineLimit(2)
                    Spacer(minLength: 6)
                    Text(row.cost).fixedSize()
                }
                .font(.ui(.footnote).monospacedDigit())
                .foregroundStyle(Trek.muted)
            }
        }
        .padding(.vertical, 9)
        .accessibilityElement(children: .combine)
    }
}

// MARK: Empty

/// Nothing done in this range yet, and New thread.
private struct NoActivity: View {
    var range: BasecampRange
    var newThread: () -> Void

    private var text: String {
        switch range {
        case .today: "No activity today."
        case .week: "No activity this week."
        case .all: "No activity yet."
        }
    }

    var body: some View {
        // Side by side, or one under the other in a narrow column.
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 12) {
                words
                Spacer(minLength: 8)
                button
            }
            VStack(alignment: .leading, spacing: 10) {
                words
                button
            }
        }
    }

    private var words: some View {
        Text(text).font(.ui(.subheadline)).foregroundStyle(Trek.muted).fixedSize()
    }

    private var button: some View {
        Button(action: newThread) {
            Label("New thread", symbol: TrekSymbol.newThread).fontWeight(.semibold).fixedSize()
        }
        .buttonStyle(.content)
    }
}
