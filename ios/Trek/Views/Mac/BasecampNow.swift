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
    /// that agent's thread), which the computer sent whole, and whose words stand whole in the row.
    static func ask(of thread: ThreadSummary?) -> RowAsk? {
        guard let thread, thread.needs?.kind == .approval, thread.needsThread == nil, let ask = thread.ask,
              fits(ask.detail) else { return nil }
        if let words = words(of: thread), !short(words) { return nil }
        return ask
    }

    /// All of `detail` stands in a row, and nothing in it looks destructive: Allow approves all
    /// of it, so what's longer, or is to be read twice, is read in its thread, under its warning.
    static func fits(_ detail: String) -> Bool {
        let whole = detail.trimmingCharacters(in: .whitespacesAndNewlines)
        return short(whole) && CommandRisk.warning(for: whole) == nil
    }

    /// Counted in code points: marks stacked on one letter each take their room.
    private static func short(_ text: String) -> Bool {
        !text.isEmpty && text.unicodeScalars.count <= mostLetters
            && text.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline).count <= mostLines
    }

    /// What the computer says the request is ("Read file …", "Fetch …"), for a row to show with
    /// what it's about: the same file read or written is two requests. Nil for a command its agent
    /// runs, which the row's "$" says. (The computer words those "Run …"; in words this doesn't
    /// know, a command is shown with them too.)
    static func words(of thread: ThreadSummary) -> String? {
        guard let said = thread.needs?.text.replacingOccurrences(of: "`", with: "").trimmingCharacters(in: .whitespacesAndNewlines),
              !said.isEmpty else { return nil }
        // The computer says a command as "Run pnpm test?": without a `cd` before it, its first
        // line only, cut with "…" when long. What it says is then part of the command.
        if said.hasPrefix("Run ") {
            let command = thread.ask?.detail.replacingOccurrences(of: "`", with: "") ?? ""
            let rest = said.dropFirst(4).trimmingCharacters(in: CharacterSet(charactersIn: "?…").union(.whitespacesAndNewlines))
            if !rest.isEmpty, command.contains(rest) { return nil }
        }
        return said
    }

    /// A request answered from its row, and the row as the list had it then.
    nonisolated struct Answered: Equatable {
        var requestId: String
        var row: ReviewRow
    }

    /// The answered rows that stay out when the computer's list is read again: those the new list
    /// still has exactly as they were (it was read before the answer reached the computer). A row
    /// that changed, or left, is the computer's word on it.
    static func kept(_ gone: [String: Answered], in rows: [ReviewRow]) -> [String: Answered] {
        gone.filter { rows.contains($0.value.row) }
    }

    /// A row whose request `answered` was answered here stays out of the list until the computer's
    /// list is read again, unless its thread asks for something else by then: that is a new row.
    static func stillAnswered(_ answered: String, thread: ThreadSummary?) -> Bool {
        guard let thread, thread.needs != nil else { return true }
        return thread.ask?.requestId == answered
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
    @Environment(AppModel.self) private var model
    @Environment(\.basecampWide) private var wide
    @State private var allNeeds = false
    @State private var allReview = false
    /// Threads whose request was answered here, and which request, until the computer's list is
    /// read again.
    @State private var gone: [String: AnswerInPlace.Answered] = [:]
    /// The rows have just moved (one left, or the list was read again): for a moment no row takes
    /// an answer, so a second tap meant for the row that left can't allow the one that took its place.
    @State private var settling = 0
    /// A request was answered here a moment ago: nothing on the page takes a tap, so a second tap
    /// in the same place doesn't open the row that moved up either.
    @State private var answering = 0

    private var mostNeeds: Int { wide ? 5 : 3 }
    private var mostReview: Int { wide ? 5 : 8 }

    var body: some View {
        let needs = rows.filter { row in
            guard row.needsYou == true else { return false }
            guard let answered = gone[row.threadId] else { return true }
            return !AnswerInPlace.stillAnswered(answered.requestId, thread: model.thread(row.threadId))
        }
        // What stands where: a row's request comes and goes with its thread, between two reads
        // of the list, and the rows under it move.
        let drawn = needs.map { "\($0.threadId)\u{0}\(AnswerInPlace.ask(of: model.thread($0.threadId))?.requestId ?? "")" }
        let review = rows.filter { $0.needsYou != true }
        let quiet = BasecampQuiet.of(needs: needs.count, review: review.count, working: working.count, listsWork: wide)
        VStack(alignment: .leading, spacing: 28) {
            if let words = quiet.words {
                // Alone on the page it's the page's line; over other lists it only says why the
                // first one is missing.
                Text(words)
                    .font(quiet == .nothingNeedsYou ? .ui(.subheadline) : wide ? .ui(.headline) : .ui(.title3))
                    // On the text, not the font: a look's own face keeps its weight otherwise.
                    .fontWeight(quiet == .nothingNeedsYou ? .regular : .semibold)
                    .foregroundStyle(quiet == .nothingNeedsYou ? Trek.muted : Trek.foreground)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityAddTraits(.isHeader)
            }
            if !needs.isEmpty {
                section("Needs you", needs.count) {
                    ForEach(Array((allNeeds ? needs : Array(needs.prefix(mostNeeds))).enumerated()), id: \.element.id) { i, row in
                        if i > 0 { BasecampHairline() }
                        NeedRow(row: row, held: settling > 0) { requestId in
                            settle()
                            answering += 1
                            Task {
                                try? await Task.sleep(for: .milliseconds(800))
                                answering -= 1
                            }
                            withAnimation(.snappy) { gone[row.threadId] = .init(requestId: requestId, row: row) }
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
                        NeedRow(row: row, held: settling > 0) { _ in }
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
        .onChange(of: rows) {
            gone = AnswerInPlace.kept(gone, in: rows)
            settle()
        }
        .onChange(of: drawn) { settle() }
        .allowsHitTesting(answering == 0)
    }

    private func settle() {
        settling += 1
        Task {
            try? await Task.sleep(for: .milliseconds(800))
            settling -= 1
        }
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
    /// The rows around it have just moved: it takes no answer for a moment.
    var held = false
    /// Its request (this id) was answered from this row.
    var answered: (String) -> Void
    @Environment(AppModel.self) private var model
    @Environment(\.basecampWide) private var wide
    @Environment(\.dynamicTypeSize) private var typeSize
    /// The answer on its way: true for Allow.
    @State private var sending: Bool?
    /// When the request in this row last became another one.
    @State private var changed = Date.distantPast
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
        .onChange(of: ask?.requestId) { changed = Date() }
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
                        // In a wide pane the time follows the project, so every row's stands in
                        // one place, with buttons at its end or without.
                        if row.label != nil, !wide, !typeSize.isAccessibilitySize {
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
                        if row.label != nil, wide {
                            Text(verbatim: "·")
                            Text(When.short(row.updatedAt)).monospacedDigit()
                        }
                    }
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
                    if let ask {
                        let detail = ask.detail.trimmingCharacters(in: .whitespacesAndNewlines)
                        let words = thread.flatMap(AnswerInPlace.words(of:))
                        // What it asks to do, in the computer's words, where it isn't a command.
                        if let words {
                            Text(verbatim: words)
                                .font(.ui(.footnote))
                                .foregroundStyle(Trek.foreground.opacity(0.86))
                                .multilineTextAlignment(.leading)
                                .fixedSize(horizontal: false, vertical: true)
                                .padding(.top, 2)
                        }
                        // Whole, however it wraps: it is what Allow approves.
                        if words?.contains(detail) != true {
                            Text("\(Text(verbatim: words == nil ? "$ " : "").foregroundStyle(Trek.muted))\(Text(verbatim: detail))")
                                .font(.code(.footnote))
                                .foregroundStyle(Trek.foreground.opacity(0.86))
                                .multilineTextAlignment(.leading)
                                .fixedSize(horizontal: false, vertical: true)
                                .padding(.top, 2)
                                .accessibilityLabel(words == nil ? "Asks to run \(detail)" : detail)
                        }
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
            // Another request in this row is other buttons: a tap on its way to these isn't theirs.
            .id(ask.requestId)
            .allowsHitTesting(!held)
        }
    }

    private func answer(_ ask: RowAsk, _ allow: Bool) {
        // Still the request the thread waits on, and still one that stands whole in the row; and
        // the row has stood still under the finger (`held`, `changed`).
        guard sending == nil, !held, Date().timeIntervalSince(changed) > 0.8, self.ask == ask else { return }
        // Sent now or not at all: an answer kept for a computer that comes back would arrive late.
        let link = model.link(for: row.threadId)
        guard link?.connection == .connected else { return model.show(AppModel.notConnected(link), error: true) }
        sending = allow
        // Read: all of it stood in the row (`AnswerInPlace.fits`).
        model.answer(row.threadId, requestId: ask.requestId, .approval(allow ? .allow : .deny, read: true)) { took in
            sending = nil
            if took { answered(ask.requestId) }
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

    var body: some View {
        GeometryReader { geo in
            // Where the pane begins, as the picture's own place is measured.
            let pane = geo.frame(in: .global).minX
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
                            // Gone before the figures begin: their grey words keep 3:1.
                            Color.clear.frame(width: figures + 12)
                        }
                        .ignoresSafeArea()
                    }
                    // It comes in from where the pane begins beside the sidebar, wherever the
                    // picture itself begins (it may run on under the sidebar, which covers it).
                    .mask {
                        GeometryReader { art in
                            // How much of the picture lies before the pane: under the sidebar.
                            let under = max(0, (pane - art.frame(in: .global).minX) / art.drawnScale)
                            HStack(spacing: 0) {
                                Color.clear.frame(width: under)
                                BesideSidebarFade(on: under > 1)
                            }
                        }
                        .ignoresSafeArea()
                    }
            }
            .ignoresSafeArea()
        }
        .accessibilityHidden(true)
        .allowsHitTesting(false)
    }
}
