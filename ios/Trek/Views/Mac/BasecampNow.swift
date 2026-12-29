import SwiftUI

// Basecamp as it stands now, before its numbers: what needs the user, what's ready to look at
// and, on a wide pane, what's at work. Rows lie on the page's own ground with a hairline between
// them, and an approval whose whole command fits its row is answered there.

extension EnvironmentValues {
    /// Basecamp in two columns (an iPad's pane): rows carry a mark, buttons stand beside their
    /// row, and the range's figures are a list.
    @Entry var basecampWide = false
}

/// Whether an approval is answered where it's listed, outside its thread.
nonisolated enum AnswerInPlace {
    /// The most lines and letters of a request that stand whole in a row.
    static let mostLines = 4
    static let mostLetters = 240

    /// The request a row of `thread` answers: an approval of its own (a sub-agent's is answered in
    /// that agent's thread), which the computer sent whole.
    static func ask(of thread: ThreadSummary?) -> RowAsk? {
        guard let thread, thread.needs?.kind == .approval, thread.needsThread == nil, let ask = thread.ask,
              fits(ask.detail) else { return nil }
        return ask
    }

    /// All of `detail` stands in a row, and nothing in it looks destructive: Allow approves all
    /// of it, so what's longer, or is to be read twice, is read in its thread, under its warning.
    static func fits(_ detail: String) -> Bool {
        let whole = detail.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !whole.isEmpty, whole.count <= mostLetters,
              whole.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline).count <= mostLines else { return false }
        return CommandRisk.warning(for: whole) == nil
    }
}

/// What Basecamp says in place of its lists.
nonisolated enum BasecampQuiet: Equatable {
    /// Something is listed: no line.
    case busy
    /// Nothing needs the user, but something is listed under it.
    case nothingNeedsYou
    /// Nothing needs the user, and `working` threads are at work that this screen doesn't list.
    case atWork(Int)
    /// Nothing needs the user and nothing runs.
    case idle

    /// `listsWork`: threads at work have rows here (a wide pane).
    static func of(needs: Int, review: Int, working: Int, listsWork: Bool) -> BasecampQuiet {
        if needs > 0 { return .busy }
        if review == 0, working == 0 { return .idle }
        if review == 0, !listsWork { return .atWork(working) }
        return .nothingNeedsYou
    }

    var words: String? {
        switch self {
        case .busy: nil
        case .nothingNeedsYou: "Nothing needs you"
        case .atWork(let n): "Nothing needs you. \(n) \(n == 1 ? "thread is" : "threads are") at work."
        case .idle: "Nothing needs you, and nothing is running"
        }
    }
}

/// A section's title, with a count beside it (none at zero).
struct BasecampTitle: View {
    var title: String
    var count: Int? = nil
    @Environment(\.basecampWide) private var wide

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text(title).fontWeight(.semibold)
            if let count, count > 0 {
                Text("\(count)").monospacedDigit().foregroundStyle(Trek.muted)
            }
        }
        .font(wide ? .ui(.headline) : .ui(.title3))
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}

/// The line between two rows.
struct BasecampHairline: View {
    var body: some View {
        Rectangle().fill(Trek.foreground.opacity(0.08)).frame(height: 0.75).accessibilityHidden(true)
    }
}

/// "Show 7 more", and "Show less" once they're out.
private struct ShowMore: View {
    var more: Int
    @Binding var expanded: Bool

    var body: some View {
        Button { withAnimation(.snappy) { expanded.toggle() } } label: {
            HStack(spacing: 6) {
                Text(expanded ? "Show less" : "Show \(more) more")
                Image(systemName: expanded ? "chevron.up" : "chevron.down").font(.system(size: 11, weight: .semibold))
            }
            .font(.ui(.subheadline))
            .foregroundStyle(Trek.muted)
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.press)
    }
}

/// "Needs you" (questions, approvals, plans, failures), "Needs review" (finished threads not
/// looked at yet) and, in a wide pane, "Working". A row opens its thread.
struct BasecampNow: View {
    var rows: [ReviewRow]
    /// The computer's threads at work, the longest at it last.
    var working: [ThreadSummary]
    /// A request was answered here: the lists are read again.
    var answered: () -> Void
    @Environment(\.basecampWide) private var wide
    @State private var allNeeds = false
    @State private var allReview = false
    /// Threads whose request was answered here, until the computer's list is read again.
    @State private var gone: Set<String> = []

    private var mostNeeds: Int { wide ? 5 : 3 }
    private var mostReview: Int { wide ? 5 : 8 }

    var body: some View {
        let needs = rows.filter { $0.needsYou == true && !gone.contains($0.threadId) }
        let review = rows.filter { $0.needsYou != true }
        let quiet = BasecampQuiet.of(needs: needs.count, review: review.count, working: working.count, listsWork: wide)
        VStack(alignment: .leading, spacing: 28) {
            if let words = quiet.words {
                // Alone on the page it's the page's line; over other lists it only says why the
                // first one is missing.
                Text(words)
                    .font(quiet == .nothingNeedsYou ? .ui(.subheadline) : (wide ? Font.ui(.headline) : .ui(.title3)).weight(.semibold))
                    .foregroundStyle(quiet == .nothingNeedsYou ? Trek.muted : Trek.foreground)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityAddTraits(.isHeader)
            }
            if !needs.isEmpty {
                section("Needs you", needs.count) {
                    ForEach(Array((allNeeds ? needs : Array(needs.prefix(mostNeeds))).enumerated()), id: \.element.id) { i, row in
                        if i > 0 { BasecampHairline() }
                        NeedRow(row: row) {
                            withAnimation(.snappy) { _ = gone.insert(row.threadId) }
                            answered()
                        }
                    }
                    if needs.count > mostNeeds {
                        BasecampHairline()
                        ShowMore(more: needs.count - mostNeeds, expanded: $allNeeds)
                    }
                }
            }
            if !review.isEmpty {
                section("Needs review", review.count) {
                    ForEach(Array((allReview ? review : Array(review.prefix(mostReview))).enumerated()), id: \.element.id) { i, row in
                        if i > 0 { BasecampHairline() }
                        NeedRow(row: row) {}
                    }
                    if review.count > mostReview {
                        BasecampHairline()
                        ShowMore(more: review.count - mostReview, expanded: $allReview)
                    }
                }
            }
            if wide, !working.isEmpty {
                section("Working", working.count) {
                    ForEach(Array(working.enumerated()), id: \.element.id) { i, thread in
                        if i > 0 { BasecampHairline() }
                        NavigationLink(value: BasecampRoute.thread(thread.id)) {
                            ThreadRow(thread: thread)
                                .environment(\.compactRows, false)
                                .padding(.vertical, 11)
                                .frame(minHeight: 44)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
        }
        // The computer's list was read again, after the answer: it says what waits now.
        .onChange(of: rows) { gone = [] }
    }

    private func section(_ title: String, _ count: Int, @ViewBuilder rows: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            BasecampTitle(title: title, count: count)
            VStack(alignment: .leading, spacing: 0) { rows() }
        }
    }
}

/// A row of "Needs you" or "Needs review": its title, then what it waits on (or when it
/// finished), its project and its diff; under an approval, the command it asks about, whole, and
/// Deny and Allow.
struct NeedRow: View {
    var row: ReviewRow
    /// Its request was answered from this row.
    var answered: () -> Void
    @Environment(AppModel.self) private var model
    @Environment(\.basecampWide) private var wide
    @Environment(\.dynamicTypeSize) private var typeSize
    /// The answer on its way: true for Allow.
    @State private var sending: Bool?
    /// One line of the title, for the mark beside it.
    @ScaledMetric(relativeTo: .body) private var line: CGFloat = 22

    private var thread: ThreadSummary? { model.thread(row.threadId) }
    private var ask: RowAsk? { row.status == .needsYou ? AnswerInPlace.ask(of: thread) : nil }
    /// An approval that isn't answered here because of what it would do.
    private var warning: String? {
        guard row.status == .needsYou, ask == nil, thread?.needs?.kind == .approval, let detail = thread?.ask?.detail else { return nil }
        return CommandRisk.warning(for: detail)
    }

    private var look: (symbol: String, color: Color) {
        switch row.status {
        case .needsYou:
            switch row.label {
            case "Question": (TrekSymbol.threads, Trek.needsYou)
            case "Plan to review": (TrekSymbol.plan, Trek.needsYou)
            case "Approval", "Sub-agent needs you": (TrekSymbol.permissions, Trek.needsYou)
            default: (TrekSymbol.alert, Trek.needsYou)
            }
        case .failed: (TrekSymbol.failed, Trek.failed)
        case .paused: (TrekSymbol.paused, Trek.caution)
        case .done: (TrekSymbol.done, Trek.done)
        }
    }

    /// What it waits on, or when it finished.
    private var standing: String {
        if let label = row.label { return label }
        let ago = When.short(row.updatedAt)
        return ago == "now" ? "Finished just now" : "Finished \(ago) ago"
    }

    var body: some View {
        // The buttons stand outside the row's own button: beside it in a wide pane, under it
        // (and as wide as it at the largest text) on a phone.
        let stacked = !wide || typeSize.isAccessibilitySize
        Group {
            if stacked {
                VStack(alignment: .trailing, spacing: 10) {
                    opens
                    if let ask { answers(to: ask, fills: typeSize.isAccessibilitySize) }
                }
            } else {
                RowAndEnd(spacing: 16) {
                    opens
                    if let ask { answers(to: ask, fills: false) }
                }
            }
        }
        .padding(.vertical, 12)
    }

    /// The row itself: a tap opens its thread.
    private var opens: some View {
        NavigationLink(value: BasecampRoute.thread(row.threadId)) {
            Group {
                VStack(alignment: .leading, spacing: 4) {
                    // The title wraps in what the time leaves it (in a stack beside a spacer it
                    // was cut to one line).
                    TitleAndState(gap: 10, drop: 3) {
                        Text(row.title)
                            .font(.ui(.body).weight(row.unseen == true ? .semibold : .regular))
                            .lineLimit(typeSize.isAccessibilitySize ? 3 : 2)
                            .multilineTextAlignment(.leading)
                        if row.label != nil, !typeSize.isAccessibilitySize {
                            Text(When.short(row.updatedAt)).font(.ui(.footnote)).monospacedDigit().foregroundStyle(Trek.muted).fixedSize()
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    WordFlow(spacing: 6, lineSpacing: 2) {
                        Text(standing).fontWeight(.medium).foregroundStyle(look.color)
                        if let p = row.project {
                            Text(verbatim: "·")
                            ProjectBadge(project: p, size: 14)
                            Text(p.name).lineLimit(1)
                        }
                        if row.additions + row.deletions > 0 {
                            Text(verbatim: "·")
                            DiffStat(additions: row.additions, deletions: row.deletions)
                        }
                    }
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
                    if let ask {
                        // Whole, however it wraps: it is what Allow approves.
                        Text("\(Text(verbatim: runs ? "$ " : "").foregroundStyle(Trek.muted))\(Text(verbatim: ask.detail.trimmingCharacters(in: .whitespacesAndNewlines)))")
                            .font(.code(.footnote))
                            .foregroundStyle(Trek.foreground.opacity(0.86))
                            .multilineTextAlignment(.leading)
                            .fixedSize(horizontal: false, vertical: true)
                            .padding(.top, 2)
                            .accessibilityLabel(runs ? "Asks to run \(ask.detail)" : "Asks about \(ask.detail)")
                    } else if let warning {
                        Text("Looks destructive: \(warning). Read it in its thread.")
                            .font(.ui(.footnote))
                            .foregroundStyle(Trek.failed)
                            .multilineTextAlignment(.leading)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            // The mark stands in a column of its own before the words, on the title's first line.
            .padding(.leading, wide ? StateColumn.width + 10 : 0)
            .overlay(alignment: .topLeading) {
                if wide { mark.frame(width: StateColumn.width, height: line) }
            }
            .frame(minHeight: 44, alignment: .top)
            .contentShape(Rectangle())
            .accessibilityElement(children: .combine)
        }
        .buttonStyle(.plain)
    }

    /// The command is one its agent runs (the computer words those "Run …"), not a file it edits.
    private var runs: Bool { thread?.needs?.text.replacingOccurrences(of: "`", with: "").hasPrefix("Run ") == true }

    /// The mark a wide row starts with, where the threads' rows have their state.
    @ViewBuilder
    private var mark: some View {
        if row.status == .done {
            Circle().fill(Trek.done).frame(width: 8, height: 8)
        } else {
            Image(symbol: look.symbol)
                .font(.system(size: 15, weight: .regular))
                .foregroundStyle(row.status == .needsYou ? Trek.ember : look.color)
        }
    }

    /// Deny and Allow for `ask`, the request whose words stand in the row as it is drawn: a
    /// request that came in since is not answered by a tap meant for this one.
    @ViewBuilder
    private func answers(to ask: RowAsk, fills: Bool) -> some View {
        if let sending {
            Text(sending ? "Allowing…" : "Denying…")
                .font(.ui(.subheadline))
                .foregroundStyle(Trek.muted)
                .frame(minHeight: 36)
        } else {
            HStack(spacing: 8) {
                Button { answer(ask, false) } label: {
                    Text("Deny").frame(minWidth: 44).frame(maxWidth: fills ? .infinity : nil)
                }
                .buttonStyle(.content)
                .accessibilityHint(row.title)
                Button { answer(ask, true) } label: {
                    PrimaryLabel(title: "Allow", fills: fills).frame(minWidth: 44)
                }
                .buttonStyle(.contentProminent)
                .tint(Trek.ember)
                .accessibilityHint(row.title)
            }
        }
    }

    private func answer(_ ask: RowAsk, _ allow: Bool) {
        // Still the request the thread waits on, and still one that stands whole in the row.
        guard sending == nil, self.ask == ask else { return }
        sending = allow
        // Read: all of it stood in the row (`AnswerInPlace.fits`).
        model.answer(row.threadId, requestId: ask.requestId, .approval(allow ? .allow : .deny, read: true)) { took in
            sending = nil
            if took { answered() }
        }
    }
}

/// A row and what stands at its end (its buttons): the end takes the width it asks for, and the
/// row wraps in what that leaves. (In a stack the row was measured wider than it was laid out, and
/// a title of two lines was cut to one, or ran over the rows beside it.)
struct RowAndEnd: Layout {
    var spacing: CGFloat = 16

    private func sizes(width: CGFloat?, subviews: Subviews) -> (row: CGSize, end: CGSize) {
        guard let row = subviews.first else { return (.zero, .zero) }
        let end = subviews.count > 1 ? subviews[1].sizeThatFits(.unspecified) : .zero
        let taken = subviews.count > 1 ? end.width + spacing : 0
        return (row.sizeThatFits(ProposedViewSize(width: width.map { max(0, $0 - taken) }, height: nil)), end)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width.flatMap { $0.isFinite ? $0 : nil }
        let s = sizes(width: width, subviews: subviews)
        let taken = subviews.count > 1 ? s.end.width + spacing : 0
        return CGSize(width: width ?? s.row.width + taken, height: max(s.row.height, s.end.height))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        guard let row = subviews.first else { return }
        let s = sizes(width: bounds.width, subviews: subviews)
        row.place(at: CGPoint(x: bounds.minX, y: bounds.midY - s.row.height / 2), proposal: ProposedViewSize(s.row))
        if subviews.count > 1 {
            subviews[1].place(at: CGPoint(x: bounds.maxX - s.end.width, y: bounds.midY - s.end.height / 2), proposal: ProposedViewSize(s.end))
        }
    }
}

// MARK: Limits

/// The plans' limits, as Usage has them, each with what is left: a glance, and the way to Usage.
struct BasecampLimits: View {
    var link: HostLink?
    var open: () -> Void

    private var providers: [ProviderUsage] { (link?.usage?.providers ?? []).filter { !$0.limits.isEmpty } }

    var body: some View {
        if !providers.isEmpty {
            VStack(alignment: .leading, spacing: 10) {
                Button(action: open) {
                    HStack(spacing: 6) {
                        BasecampTitle(title: "Limits")
                        Image(systemName: "chevron.right").font(.system(size: 11, weight: .semibold)).foregroundStyle(Trek.muted)
                        Spacer(minLength: 0)
                    }
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.press)
                .accessibilityHint("Opens Usage")
                .padding(.vertical, -10)
                ForEach(providers) { provider in
                    VStack(alignment: .leading, spacing: 10) {
                        HStack(spacing: 7) {
                            AgentGlyph(provider.agent, size: 16)
                            Text(provider.plan ?? provider.agent.name)
                                .font(.ui(.subheadline).weight(.medium))
                                .lineLimit(1)
                        }
                        .accessibilityElement(children: .combine)
                        ForEach(provider.limits) { LimitRow(limit: $0) }
                    }
                    .padding(.top, 4)
                }
            }
        }
    }
}

// MARK: Nothing needs you, nothing runs

/// The ground of a wide Basecamp with nothing on it: the piece as it is where nothing is written,
/// coming in under the page's line and running out before the column of figures, whose ground
/// stays calm. The one picture, edge to edge; nothing is framed.
struct BasecampIdleGround: View {
    /// What the figures take of the pane's trailing side.
    var figures: CGFloat
    @Environment(\.sharedBackdrop) private var beside

    var body: some View {
        GeometryReader { geo in
            ZStack {
                RidgeBackdrop(height: 300, surface: .pane, yields: true)
                ArtBackdrop(surface: .pane, fullOnly: true, strength: .strong)
                    .mask {
                        VStack(spacing: 0) {
                            Color.clear.frame(height: geo.safeAreaInsets.top + 72)
                            LinearGradient(colors: [.clear, .black], startPoint: .top, endPoint: .bottom).frame(height: QuietGround.fade)
                            Color.black
                        }
                        .ignoresSafeArea()
                    }
                    .mask {
                        HStack(spacing: 0) {
                            Color.black
                            LinearGradient(colors: [.black, .clear], startPoint: .leading, endPoint: .trailing).frame(width: 140)
                            Color.clear.frame(width: max(0, figures - 40))
                        }
                        .ignoresSafeArea()
                    }
                    .mask { BesideSidebarFade(on: beside) }
            }
            .ignoresSafeArea()
        }
        .accessibilityHidden(true)
        .allowsHitTesting(false)
    }
}
