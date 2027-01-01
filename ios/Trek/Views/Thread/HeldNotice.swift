import SwiftUI

/// Over what's typed, on the composer's own card: its computer didn't answer, and what can be done.
struct HeldNotice: View {
    var held: HeldSend
    var link: HostLink
    /// The clock `held` runs on.
    var now: () -> TimeInterval
    /// What its words may take: at the largest text they scroll rather than push the box away.
    var room: CGFloat = .infinity
    /// Wakes it and sends; nil while no computer can wake it.
    var wake: (() -> Void)?
    /// Looks for it again.
    var tryNow: () -> Void
    /// Puts the notice away: what's typed stays, and nothing sends it by itself.
    var keep: () -> Void
    @Environment(\.dynamicTypeSize) private var typeSize

    /// At the very largest text the line is the title's alone: its icon would take a word's room.
    private var roomy: Bool { typeSize < .accessibility3 }

    var body: some View {
        let words = held.words(link)
        VStack(alignment: .leading, spacing: 14) {
            // As tall as its words, and scrolled only where there's less room than that.
            AtMost(height: room) {
                ScrollView { told(words) }.scrollBounceBehavior(.basedOnSize)
            }
            // At the largest sizes the words come first: the buttons' stop growing before theirs.
            buttons.dynamicTypeSize(...DynamicTypeSize.accessibility2)
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .contain)
        // Said as it comes up and as it changes, not every second it counts.
        .onChange(of: words, initial: true) { _, words in
            AccessibilityNotification.Announcement([words.title + ".", words.strong, words.text].compactMap(\.self).joined(separator: " ")).post()
        }
    }

    private func told(_ words: HeldSend.Words) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(alignment: .firstTextBaseline, spacing: 9) {
                if roomy { mark }
                if case .waking(let since) = held.stage {
                    // How long so far drops under the title where both don't fit.
                    ViewThatFits(in: .horizontal) {
                        HStack(alignment: .firstTextBaseline, spacing: 12) {
                            title(words.title).lineLimit(1)
                            Spacer(minLength: 0)
                            soFar(since).lineLimit(1)
                        }
                        VStack(alignment: .leading, spacing: 2) {
                            title(words.title)
                            soFar(since)
                        }
                    }
                    .fixedSize(horizontal: false, vertical: true)
                } else {
                    title(words.title)
                }
            }
            Text(said(words))
                .font(.ui(.subheadline))
                .foregroundStyle(Trek.muted)
                .fixedSize(horizontal: false, vertical: true)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder private var mark: some View {
        switch held.stage {
        case .waking:
            ProgressView().controlSize(.small).alignmentGuide(.firstTextBaseline) { $0[.bottom] - 2 }.accessibilityHidden(true)
        case .asked, .failed:
            (held.stage == .asked && link.sleptAt != nil ? Image(symbol: TrekSymbol.snooze) : Image(systemName: "wifi.exclamationmark"))
                .font(.ui(.callout))
                .foregroundStyle(Trek.muted)
                .accessibilityHidden(true)
        }
    }

    private func title(_ words: String) -> some View {
        Text(words).font(.ui(.callout).weight(.semibold)).foregroundStyle(Trek.foreground).accessibilityAddTraits(.isHeader)
    }

    private func soFar(_ since: TimeInterval) -> some View {
        TimelineView(.periodic(from: .now, by: 1)) { _ in
            Text(HeldSend.soFar(now() - since)).font(.ui(.subheadline).monospacedDigit()).foregroundStyle(Trek.muted)
        }
        .accessibilityHidden(true)
    }

    private func said(_ words: HeldSend.Words) -> AttributedString {
        guard let strong = words.strong else { return AttributedString(words.text) }
        var first = AttributedString(strong)
        first.foregroundColor = Trek.foreground
        return first + AttributedString(" " + words.text)
    }

    @ViewBuilder private var buttons: some View {
        switch held.stage {
        case .asked:
            if let wake {
                button(["Wake \(link.name) and send", "Wake and send", "Wake\nand send"], main: true, action: wake)
            } else {
                button(["Try now"], action: tryNow)
            }
        case .waking:
            button(["Cancel"], action: keep)
        case .failed:
            if let wake {
                HalvesOrOver(spacing: 8) {
                    button(["Keep as a draft", "Keep as\na draft"], action: keep)
                    button(["Try again"], main: true, action: wake)
                }
            } else {
                button(["Keep as a draft", "Keep as\na draft"], action: keep)
            }
        }
    }

    /// As wide as it's let be. `labels`: the first that fits whole, so none breaks inside a word.
    private func button(_ labels: [String], main: Bool = false, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            ViewThatFits(in: .horizontal) {
                ForEach(labels, id: \.self) { Text($0).multilineTextAlignment(.center).fixedSize() }
            }
            .font(.ui(.body).weight(.semibold))
            .frame(maxWidth: .infinity)
        }
        .buttonStyle(ContentButton(prominent: main))
        .tint(Trek.foreground)
        .controlSize(.large)
        .accessibilityLabel(labels[0])
    }
}

/// One part, as tall as it wants to be up to `height`, and less where there's less.
private struct AtMost: Layout {
    var height: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let whole = subviews.first?.sizeThatFits(.init(width: proposal.width, height: nil)) ?? .zero
        return CGSize(width: proposal.width ?? whole.width, height: min(whole.height, height, proposal.height ?? .infinity))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        subviews.first?.place(at: bounds.origin, proposal: .init(bounds.size))
    }
}

/// Two parts side by side, as wide as each other, or one over the other (the second, the main one,
/// first) where a half is too narrow for either.
struct HalvesOrOver: Layout {
    var spacing: CGFloat = 8

    private func beside(_ width: CGFloat, _ parts: Subviews) -> Bool {
        let widest = parts.map { $0.sizeThatFits(.unspecified).width }.max() ?? 0
        return widest * CGFloat(parts.count) + spacing * CGFloat(parts.count - 1) <= width
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let widest = subviews.map { $0.sizeThatFits(.unspecified).width }.max() ?? 0
        let width = proposal.width ?? widest * CGFloat(subviews.count) + spacing * CGFloat(subviews.count - 1)
        guard width.isFinite, width > 0 else { return CGSize(width: widest, height: 0) }
        if beside(width, subviews) {
            let each = (width - spacing * CGFloat(subviews.count - 1)) / CGFloat(subviews.count)
            return CGSize(width: width, height: subviews.map { $0.sizeThatFits(.init(width: each, height: nil)).height }.max() ?? 0)
        }
        let heights = subviews.map { $0.sizeThatFits(.init(width: width, height: nil)).height }
        return CGSize(width: width, height: heights.reduce(0, +) + spacing * CGFloat(subviews.count - 1))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        if beside(bounds.width, subviews) {
            let each = (bounds.width - spacing * CGFloat(subviews.count - 1)) / CGFloat(subviews.count)
            for (i, s) in subviews.enumerated() {
                s.place(at: CGPoint(x: bounds.minX + CGFloat(i) * (each + spacing), y: bounds.minY), proposal: .init(width: each, height: bounds.height))
            }
            return
        }
        var y = bounds.minY
        for s in subviews.reversed() {
            let size = s.sizeThatFits(.init(width: bounds.width, height: nil))
            s.place(at: CGPoint(x: bounds.minX, y: y), proposal: .init(width: bounds.width, height: size.height))
            y += size.height + spacing
        }
    }
}
