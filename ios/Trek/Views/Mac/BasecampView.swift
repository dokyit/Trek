import SwiftUI

/// Where a Basecamp tap leads: a thread from "Ready for review", or plan usage.
enum BasecampRoute: Hashable {
    case thread(String)
    case usage
    /// Bots: the computer's, as a place of its own.
    case integration(IntegrationKind)
    /// Study: start a session, or go back to one.
    case study
    /// The computer's pull requests.
    case pulls
}

/// Which range's numbers stay on screen while another is read.
nonisolated struct HeldRange: Equatable {
    private(set) var range: BasecampRange?

    /// A pick away from `old`. It is held if its numbers were on screen; a range that was never
    /// read holds nothing, so after two quick picks the numbers shown last are still the ones held.
    mutating func pick(from old: BasecampRange, shown: Bool) {
        if shown { range = old }
    }
}

/// Basecamp, the Mac's activity dashboard: what needs the user and what's ready for review
/// (`BasecampNow`), the plans' limits, then, for today, this week or all time, the
/// range's totals, its turns over time and the tables by project and by model
/// (`BasecampNumbers`). One column on a phone; in an iPad's pane what stands now takes the wide
/// column and the figures the narrow one beside it, until nothing stands now: then the range's
/// numbers have the wide column (`NumbersPlace`). From a Mac before `basecamp_v2`, the older
/// recap: the trek in sentences, the elevation profile and the stat tiles. Worded as the Mac
/// words it.
struct BasecampView: View {
    @Environment(AppModel.self) private var model
    @Binding var path: [BasecampRoute]
    @Binding var showNew: Bool
    @AppStorage("basecampRange") private var range = BasecampRange.today
    /// The range whose numbers were on screen last: they stay until the picked one's are read.
    @State private var before = HeldRange()
    /// The picked range has been asked for longer than a moment.
    @State private var slow = false
    /// The pane's width.
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var width: CGFloat = 0
    @Environment(\.horizontalSizeClass) private var sizeClass
    /// Rows answered in place closed up a moment ago: what stood under them moved, and for
    /// that moment nothing on the page takes a tap (`BasecampNow`).
    @State private var closing = 0
    /// What was answered from the rows of the computer shown.
    @State private var answers = BasecampAnswers()
    /// Where a wide pane has the range's numbers; nil until the computer's first answer.
    @State private var stands: NumbersPlace?
    /// Whether a finger is on the page, and whether it is at its top.
    @State private var rest = PageRest.State()
    /// How high the quiet line stands over the numbers: what stands in for it takes as much.
    @State private var line: CGFloat = 0
    @Environment(\.scenePhase) private var phase
    @Environment(\.accessibilityVoiceOverEnabled) private var spoken
    @MotionAllowed private var motion

    /// The figures' column in a wide pane, and the least pane that has two columns.
    static let figures: CGFloat = 264
    static let twoColumns: CGFloat = 680
    /// The widest the two columns run, and their margin.
    static let widest: CGFloat = 1000
    static let margin: CGFloat = 24

    /// The machine shown (the picked one, else the first connected).
    /// A computer's: this phone keeps no Basecamp of its own.
    private var link: HostLink? { model.computer }
    private var recap: Basecamp? { link?.basecamp[range] }
    /// The range read last, whichever it is: what needs the user is the same in each, so the
    /// newest read has it right.
    private var loaded: Basecamp? { link?.basecamp.values.max { $0.updatedAt < $1.updatedAt } }
    private var v2: Bool { link?.serves(.basecampV2) == true }
    /// The rows that wait: what needs the user, then what's finished and unread
    /// (`Basecamp.waiting`, as the count beside "Basecamp" reads it).
    private var review: [ReviewRow] { link?.waiting(range) ?? [] }
    /// How many of the computer's own threads are at work or running something.
    private var working: Int {
        guard let link else { return 0 }
        return BasecampQuiet.atWork(model.threads, owns: { link.owns($0) })
    }
    /// The computer's name, while threads wait that aren't its own: Basecamp is one computer's,
    /// and its "Nothing needs you" then says whose, so it never stands against a list that has some.
    private var apart: String? {
        guard let link, BasecampQuiet.elsewhere(model.threads, owns: { link.owns($0) }) > 0 else { return nil }
        return link.name
    }
    /// Two columns: an iPad's pane, wide enough for both.
    /// (At the accessibility text sizes the column of figures is too narrow for its words.)
    private var wide: Bool { sizeClass == .regular && width >= Self.twoColumns && v2 && !typeSize.isAccessibilitySize }
    /// Nothing waits and nothing runs, in a wide pane with art behind it: the art comes up.
    private var idle: Bool {
        wide && loaded != nil && review.isEmpty && working == 0 && ArtBackdrop.fills(.pane) && place == .beside
    }
    /// Nothing to answer or to review, and no row answered here that still stands.
    private var clear: Bool { review.isEmpty && answers.standing.isEmpty }
    /// Where the numbers belong as things are, and where they are: they follow when that moves
    /// nothing under a finger (`NumbersPlace.follows`).
    private var due: NumbersPlace { .of(clear: clear, artComesUp: working == 0 && ArtBackdrop.fills(.pane)) }
    private var place: NumbersPlace { stands ?? (loaded == nil ? .beside : due) }
    /// The page is on screen, with its two columns.
    private var seen: Bool { wide && path.isEmpty && phase != .background }
    /// How many totals stand in a row of the wide column. Five need its usual width and text:
    /// in less, "Agent time" is cut short.
    private var across: Int {
        min(width, Self.widest) - 2 * Self.margin - Self.figures - BasecampColumns.gap >= 440 && typeSize <= .xLarge ? 5 : 3
    }
    /// The numbers that stay while the picked range is read: the range before it, and only while
    /// the computer is still expected to answer. Once it's away or didn't answer they'd stand
    /// under another range's title for good.
    private var held: Basecamp? {
        guard recap == nil, link?.connection == .connected, link?.unanswered[.basecamp] == nil else { return nil }
        return before.range.flatMap { link?.basecamp[$0] }
    }
    /// The range, and with a pick the one it replaces, in the same pass: set a pass later, the
    /// numbers would go and come back.
    private var picked: Binding<BasecampRange> {
        Binding { range } set: { new in
            before.pick(from: range, shown: recap != nil)
            range = new
        }
    }

    /// The computer is being asked for the range, or can't be: the line that says so.
    private var asking: some View {
        MachineAsk(link: link, asking: "Reading the trail…", ask: .basecamp) { model.loadBasecamp(range, on: link) }
            .font(.ui(.subheadline))
            .multilineTextAlignment(.center)
            .frame(maxWidth: .infinity)
    }

    var body: some View {
        NavigationStack(path: $path) {
            ScrollView {
                Group {
                    if !v2 { older } else if wide { columns } else { column }
                }
                .environment(\.basecampWide, wide)
                .padding(.bottom, 24)
                // The limits and the figures move up with the rows, as the next row does.
                .allowsHitTesting(closing == 0)
            }
            .modifier(PageRest(on: wide, rest: $rest, following: following, follow: follow))
            .fadesUnderBottomBars()
            .readableMargins(wide ? Self.widest : 820)
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
            .background {
                if idle {
                    BasecampIdleGround(figures: max(0, (width - Self.widest) / 2) + Self.margin + Self.figures)
                        .transition(.opacity)
                } else {
                    RidgeBackdrop(height: 300, surface: .pane, yields: true)
                }
            }
            .clearsColumn()
            .navigationTitle("Basecamp")
            .navigationSubtitle(v2 ? "" : recap?.greeting ?? "")
            .toolbarTitleDisplayMode(sizeClass == .regular ? .inline : .automatic)
            // In an iPad's pane the title stands in the bar, at its start: the page begins
            // with what needs the user.
            .paneTitle("Basecamp", on: sizeClass == .regular, inset: Self.margin - 10)
            .bringsSidebarBack()
            .refreshable { await reload() }
            .toolbar {
                ToolbarItemGroup(placement: .topBarTrailing) {
                    // Spelled out, and only while there's something unread: as a lone checkmark it
                    // read as Settle.
                    if review.contains(where: { $0.unseen == true }) {
                        Button("Mark all read") {
                            for row in review where row.unseen == true { model.markSeen(row.threadId) }
                            model.loadBasecamp(range, on: link)
                        }
                    }
                    MachinePicker(computersOnly: true)
                    // The limits stand on a wide page itself, with the way to Usage.
                    if !wide { UsageButton { path.append(.usage) } }
                }
                .plainInBar()
            }
            // Another computer's page: what was answered on this one isn't drawn there.
            .onChange(of: link?.id) {
                answers = BasecampAnswers()
                stands = nil
            }
            .task(id: "\(range)-\(link?.id ?? "")") {
                slow = false
                model.loadBasecamp(range, on: link)
                if link?.usage == nil { model.loadUsage(quiet: true, on: link) }
                // A read that takes longer than a moment is said at the title: the numbers of
                // the range before give no sign of it to VoiceOver.
                try? await Task.sleep(for: .milliseconds(700))
                if !Task.isCancelled { slow = true }
            }
            // A thread began or stopped waiting (answered here, or anywhere): the list of what
            // needs the user is read again.
            .onChange(of: model.waitingThreads) {
                // (Which threads, not how many: one answered as another asks leaves the count
                // as it was. They are every computer's: only one that can answer is asked.)
                if loaded != nil, link?.connection == .connected { model.loadBasecamp(range, on: link) }
            }
            .asksAgainOnConnect(link) { if recap == nil { model.loadBasecamp(range, on: link) } }
            .onAppear { if Launch.sheet == "usage", path.isEmpty { path.append(.usage) } }
            .navigationDestination(for: BasecampRoute.self) { route in
                switch route {
                case .thread(let id): ThreadView(threadID: id)
                case .usage: UsageView()
                case .integration(let kind): IntegrationPlace(kind: kind)
                case .pulls: PullRequestsPlace { path.append(.thread($0)) }
                case .study: StudyPlace { path.append(.thread($0)) }
                }
            }
        }
    }

    /// What stands now: what needs the user and what's ready.
    @ViewBuilder
    private var now: some View {
        if loaded != nil {
            BasecampNow(rows: review, working: working, apart: apart, answers: $answers, closing: $closing) { model.loadBasecamp(range, on: link) }
        }
    }

    /// The picked range's numbers; until they're read, the range before it stays, quiet: the
    /// page keeps its length, so it doesn't jump under the finger.
    @ViewBuilder
    private func numbers(asks: Bool) -> some View {
        if asks, recap == nil, held == nil { asking }
        if let numbers = recap ?? held {
            VStack(alignment: .leading, spacing: 24) {
                BasecampNumbers(recap: numbers) { showNew = true }
            }
            .opacity(recap == nil ? 0.4 : 1)
            .allowsHitTesting(recap != nil)
            .accessibilityHidden(recap == nil)
            .id(numbers.range)
            .transition(.opacity)
        }
    }

    /// A phone, or a narrow window: one column. What needs the user is the same in every range,
    /// so it stands first and stays while another range is read; the range is picked where the
    /// numbers it changes start, and before the first read too (a range that can't be read
    /// mustn't be the only one on offer).
    private var column: some View {
        VStack(alignment: .leading, spacing: 28) {
            // On an iPhone the tab bar has no room for them: Bots and Study open from here, the
            // computer's own page. An iPad has them in its sidebar.
            if sizeClass != .regular {
                BasecampPlaceRows { path.append($0) }
                    .padding(.vertical, -10)
            }
            now
            BasecampLimits(link: link) { path.append(.usage) }
            VStack(alignment: .leading, spacing: 14) {
                BasecampRangeTitle(range: picked, reading: slow && held != nil)
                numbers(asks: true)
            }
        }
        .padding(.horizontal, 16)
        .padding(.top, 4)
    }

    /// An iPad's pane: what stands now in the wide column, the limits and the range's figures in
    /// the narrow one beside it; with nothing standing now, the figures under that line.
    private var columns: some View {
        BasecampColumns(place: place, side: Self.figures) {
            VStack(alignment: .leading, spacing: 28) {
                // Before the first read, the line that says it's being read, once.
                if loaded == nil {
                    asking.padding(.top, 40)
                } else if place == .main, !clear {
                    // Something came in under a finger: the page stays as it is, and its line
                    // says so and brings the rows.
                    BasecampArrived(rows: review) { move(to: due) }
                        .frame(minHeight: line, alignment: .topLeading)
                } else {
                    now
                }
            }
            .onGeometryChange(for: CGFloat?.self) { [quiet = loaded != nil && place == .main && clear] in quiet ? $0.size.height : nil } action: { if let high = $0 { line = high } }
            .frame(maxWidth: .infinity, alignment: .leading)
            VStack(alignment: .leading, spacing: 28) {
                BasecampLimits(link: link) { path.append(.usage) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            VStack(alignment: .leading, spacing: 10) {
                head {
                    HStack(spacing: 8) {
                        BasecampTitle(title: "Usage")
                        if slow, held != nil { ProgressView().controlSize(.small) }
                    }
                    BasecampRangeTabs(range: picked, reading: slow && held != nil)
                        .frame(maxWidth: Self.figures, alignment: place == .main ? .trailing : .leading)
                        .frame(maxWidth: .infinity, alignment: place == .main ? .trailing : .leading)
                }
                numbers(asks: loaded != nil)
                    .environment(\.basecampWide, place == .beside)
                    .environment(\.basecampAcross, across)
                    .padding(.top, place == .main ? 10 : 0)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.horizontal, Self.margin)
        .padding(.top, 12)
    }

    /// "Usage" and the range: over the narrow column's figures, or at the two ends of a line.
    private var head: AnyLayout {
        place == .main ? AnyLayout(HStackLayout(spacing: 8)) : AnyLayout(VStackLayout(alignment: .leading, spacing: 10))
    }

    private var following: Following {
        Following(due: due, place: stands, loaded: loaded != nil, seen: seen, spoken: spoken, touched: rest.touched, atTop: rest.atTop)
    }

    /// The numbers take the place that is due, now or once nothing under a finger would move.
    private func follow() async {
        guard loaded != nil else { return }
        guard let stands else { return stands = due }
        guard stands != due else { return }
        switch NumbersPlace.follows(seen: seen, atTop: rest.atTop, touched: rest.touched, spoken: spoken, sinceTouch: Date.now.timeIntervalSince(rest.lifted)) {
        case .now: if seen { move(to: due) } else { self.stands = due }
        case .after(let wait):
            try? await Task.sleep(for: .seconds(wait))
            if !Task.isCancelled { move(to: due) }
        case .later: break
        }
    }

    /// The numbers go over to the other column, and for a moment nothing on the page takes a tap.
    private func move(to new: NumbersPlace) {
        withAnimation(motion ? .smooth(duration: 0.35) : nil) { stands = new }
        closing += 1
        Task {
            try? await Task.sleep(for: AnswerInPlace.hold)
            closing -= 1
        }
    }

    /// A Mac from before `basecamp_v2`: its recap, profile and tiles, and the range over all of it.
    private var older: some View {
        VStack(alignment: .leading, spacing: 16) {
            if sizeClass != .regular {
                BasecampPlaceRows { path.append($0) }
            }
            Picker("Range", selection: $range.animation(.snappy)) {
                ForEach(BasecampRange.allCases) { Text($0.label).tag($0) }
            }
            .pickerStyle(.segmented)
            .padding(.bottom, 2)
            Group {
                if let recap {
                    if !recap.review.isEmpty { ReviewCard(rows: recap.review) }
                    if recap.empty == true {
                        EmptyTrekCard(recap: recap) { showNew = true }
                    } else {
                        TrekCard(recap: recap, loading: link?.basecampLoading.contains(range) == true)
                        TileGrid(tiles: recap.tiles)
                        if recap.review.isEmpty {
                            // As the newer page's line: it says whose, while threads wait elsewhere.
                            Label(apart.map { "Nothing waiting on you on \($0). Every thread there is read." }
                                  ?? "Nothing waiting on you. Every thread is read.", symbol: TrekSymbol.done)
                                .font(.ui(.subheadline))
                                .foregroundStyle(Trek.muted)
                                .padding(.horizontal, 4)
                        }
                    }
                } else {
                    asking.padding(.top, 60)
                }
            }
            .id(range)
            .transition(.opacity)
        }
        .padding(.horizontal, 16)
    }

    /// Ask again and wait (a little) for the answer, for pull to refresh.
    private func reload() async {
        model.loadBasecamp(range, on: link)
        for _ in 0..<30 where link?.basecampLoading.contains(range) == true {
            try? await Task.sleep(for: .milliseconds(100))
        }
    }
}

// MARK: Ready for review

/// "Ready for review": what needs the user first, then finished threads not looked at yet.
private struct ReviewCard: View {
    var rows: [ReviewRow]

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 7) {
                Text("Ready for review").font(.ui(.subheadline).weight(.semibold))
                Text("\(rows.count)").font(.ui(.subheadline).monospacedDigit()).foregroundStyle(Trek.muted)
            }
            .padding(.bottom, 6)
            ForEach(Array(rows.enumerated()), id: \.element.id) { i, row in
                if i > 0 { Divider().overlay(Trek.foreground.opacity(0.04)) }
                NavigationLink(value: BasecampRoute.thread(row.threadId)) {
                    ReviewRowView(row: row)
                }
                .buttonStyle(.plain)
            }
        }
        .card(padding: 14)
    }
}

/// A row of "Ready for review" (or the Mac's "Needs you" and "Needs review"): status, title, then
/// agent, diff stat and project, and what it waits on or how long ago it finished.
struct ReviewRowView: View {
    var row: ReviewRow
    /// The agent's logo on the second line (the Mac's newer rows leave it out).
    var showsAgent = true
    @Environment(\.dynamicTypeSize) private var typeSize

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

    var body: some View {
        HStack(alignment: .top, spacing: 11) {
            Image(symbol: look.symbol)
                .font(.system(size: 16, weight: .regular))
                .foregroundStyle(row.status == .needsYou ? Trek.ember : look.color)
                .frame(width: 20)
                .padding(.top, 1)
            TitleAndState(stacked: typeSize.isAccessibilitySize) {
                Text(row.title)
                    .font(.ui(.body).weight(row.unseen == true ? .semibold : .regular))
                    .lineLimit(typeSize.isAccessibilitySize ? 3 : 1)
                state
                if showsAgent || row.project != nil || row.additions + row.deletions > 0 {
                    WordFlow(spacing: 6, lineSpacing: 2) {
                        if showsAgent { AgentGlyph(row.agent, size: 14) }
                        if let p = row.project {
                            ProjectBadge(project: p, size: 14)
                            Text(p.name).lineLimit(1)
                        }
                        if row.additions + row.deletions > 0 {
                            DiffStat(additions: row.additions, deletions: row.deletions)
                        }
                    }
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.muted)
                }
            }
        }
        .padding(.vertical, 9)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }

    /// What it waits on, or when it changed.
    private var state: some View {
        Group {
            if let label = row.label {
                Text(label).fontWeight(.medium).foregroundStyle(look.color)
            } else {
                Text(When.short(row.updatedAt)).monospacedDigit().foregroundStyle(Trek.muted)
            }
        }
        .font(.ui(.footnote))
        .lineLimit(1)
        .fixedSize()
    }
}

/// A row's title, what it waits on, and the line under the title, in that order. What it waits on
/// stands at the title's right while it is short. Longer words ("CI failed: test and 1 more") go
/// under the title, whole: beside it they left the title a few letters.
struct TitleAndState: Layout {
    /// Always one under the other, as at the accessibility text sizes.
    var stacked = false
    /// Between the lines.
    var lineSpacing: CGFloat = 4
    /// Between the title and what stands beside it.
    var gap: CGFloat = 6
    /// What stands beside the title sits this far down, on the title's line.
    var drop: CGFloat = 2

    /// Whether the state stands beside the title: it takes at most 0.4 of the row, or the whole
    /// title fits beside it.
    nonisolated static func beside(state: CGFloat, title: CGFloat, width: CGFloat, gap: CGFloat) -> Bool {
        state <= width * 0.4 || title + gap + state <= width
    }

    private struct Plan {
        var beside: Bool
        var title: CGSize
        var state: CGSize
        var rest: CGSize
        var size: CGSize
    }

    private func plan(width proposed: CGFloat?, subviews: Subviews) -> Plan {
        guard subviews.count >= 2 else {
            let only = subviews.first?.sizeThatFits(ProposedViewSize(width: proposed, height: nil)) ?? .zero
            return Plan(beside: false, title: only, state: .zero, rest: .zero, size: only)
        }
        let state = subviews[1].sizeThatFits(.unspecified)
        let ideal = subviews[0].sizeThatFits(.unspecified).width
        let width = proposed.map { $0.isFinite ? $0 : ideal + gap + state.width } ?? ideal + gap + state.width
        let beside = !stacked && Self.beside(state: state.width, title: ideal, width: width, gap: gap)
        let title = subviews[0].sizeThatFits(ProposedViewSize(width: beside ? max(0, width - gap - state.width) : width, height: nil))
        let rest = subviews.count > 2 ? subviews[2].sizeThatFits(ProposedViewSize(width: width, height: nil)) : .zero
        var height = beside ? max(title.height, state.height + drop) : title.height + lineSpacing + state.height
        if subviews.count > 2 { height += lineSpacing + rest.height }
        return Plan(beside: beside, title: title, state: state, rest: rest, size: CGSize(width: width, height: height))
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        plan(width: proposal.width, subviews: subviews).size
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let p = plan(width: bounds.width, subviews: subviews)
        guard subviews.count >= 2 else {
            subviews.first?.place(at: bounds.origin, proposal: ProposedViewSize(p.title))
            return
        }
        var y = bounds.minY
        subviews[0].place(at: CGPoint(x: bounds.minX, y: y), proposal: ProposedViewSize(p.title))
        if p.beside {
            subviews[1].place(at: CGPoint(x: bounds.maxX - p.state.width, y: y + drop), proposal: ProposedViewSize(p.state))
            y += max(p.title.height, p.state.height + drop)
        } else {
            y += p.title.height + lineSpacing
            subviews[1].place(at: CGPoint(x: bounds.minX, y: y), proposal: ProposedViewSize(p.state))
            y += p.state.height
        }
        if subviews.count > 2 {
            subviews[2].place(at: CGPoint(x: bounds.minX, y: y + lineSpacing), proposal: ProposedViewSize(width: bounds.width, height: nil))
        }
    }
}

// MARK: The trek

/// The recap: what the trek came to in sentences, then the elevation profile.
private struct TrekCard: View {
    var recap: Basecamp
    var loading: Bool
    @State private var selected: Int?
    @State private var risen = 0.0
    @MotionAllowed private var motion

    private var line: String {
        guard let p = recap.profile else { return "" }
        if let s = selected, s < p.buckets.count { return p.buckets[s].line }
        return p.line
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(alignment: .firstTextBaseline) {
                Text(recap.title).font(.ui(.subheadline).weight(.semibold))
                Spacer()
                Text(loading ? "Updating…" : "Updated \(Resets.clock(recap.updatedAt))")
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.muted)
            }
            Narrative(spans: recap.narrative)
            if let profile = recap.profile {
                Divider().overlay(Trek.foreground.opacity(0.05)).padding(.top, 4)
                HStack(alignment: .firstTextBaseline) {
                    Text(line).lineLimit(1).contentTransition(.opacity)
                    Spacer(minLength: 8)
                    Text(profile.total).monospacedDigit()
                }
                .font(.ui(.footnote))
                .foregroundStyle(Trek.muted)
                ElevationChart(profile: profile, progress: risen, selected: $selected)
                    .frame(height: 150)
            }
        }
        .card(padding: 18)
        .onAppear {
            guard motion else { risen = 1; return }
            risen = 0
            withAnimation(.smooth(duration: 1.1).delay(0.1)) { risen = 1 }
        }
    }
}

/// The recap's sentences: quiet words, numbers in bold, projects and models as badges. Punctuation
/// stays with the word or badge before it.
private struct Narrative: View {
    var spans: [RecapSpan]

    private enum Piece {
        case word(String, strong: Bool)
        case project(ProjectRef?, String)
        case model(AgentRef?, String)
    }

    /// Each group wraps as one: a word, or a badge and the punctuation after it.
    private var groups: [[Piece]] {
        var groups: [[Piece]] = []
        var spaceBefore = true
        func push(_ p: Piece, newWord: Bool) {
            if newWord || groups.isEmpty { groups.append([p]) } else { groups[groups.count - 1].append(p) }
        }
        for span in spans {
            switch span.kind {
            case "strong":
                push(.word(span.text, strong: true), newWord: spaceBefore)
                spaceBefore = false
            case "project":
                push(.project(span.project, span.text), newWord: spaceBefore)
                spaceBefore = false
            case "model":
                push(.model(span.agent, span.text), newWord: spaceBefore)
                spaceBefore = false
            default:
                let words = span.text.split(whereSeparator: \.isWhitespace)
                for (i, w) in words.enumerated() {
                    push(.word(String(w), strong: false), newWord: i > 0 || spaceBefore || span.text.first?.isWhitespace == true)
                }
                spaceBefore = span.text.last?.isWhitespace ?? spaceBefore
            }
        }
        return groups
    }

    var body: some View {
        WordFlow(spacing: 5, lineSpacing: 5) {
            ForEach(Array(groups.enumerated()), id: \.offset) { _, group in
                HStack(spacing: 0) {
                    ForEach(Array(group.enumerated()), id: \.offset) { _, piece in view(piece) }
                }
            }
        }
        .scaledFont(17)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(spans.map(\.text).joined())
    }

    @ViewBuilder
    private func view(_ piece: Piece) -> some View {
        switch piece {
        case .word(let text, let strong):
            Text(text)
                .fontWeight(strong ? .semibold : .regular)
                .foregroundStyle(strong ? Trek.foreground : Trek.foreground.opacity(0.62))
        case .project(let project, let name):
            HStack(spacing: 5) {
                if let project { ProjectBadge(project: project, size: 18) }
                Text(name).fontWeight(.semibold).foregroundStyle(Trek.foreground)
            }
        case .model(let agent, let label):
            HStack(spacing: 5) {
                if let agent { AgentGlyph(agent, size: 17) }
                Text(label).fontWeight(.semibold).foregroundStyle(Trek.foreground)
            }
        }
    }
}

/// Nothing on the trail in this range yet: a flat trail, the invitation and New thread.
private struct EmptyTrekCard: View {
    var recap: Basecamp
    var newThread: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            ElevationChart(profile: recap.profile.map { ElevationProfile(buckets: [], now: $0.now, nowAt: $0.nowAt, line: $0.line, total: $0.total, ticks: $0.ticks) },
                           selected: .constant(nil))
                .frame(height: 70)
            Text(recap.invitation ?? "Nothing on the trail yet — start a thread.")
                .scaledFont(17)
                .foregroundStyle(Trek.foreground.opacity(0.85))
            Button(action: newThread) {
                Label("New thread", symbol: TrekSymbol.newThread).fontWeight(.semibold).foregroundStyle(Trek.background)
            }
            .buttonStyle(.contentProminent)
            .tint(Trek.foreground)
        }
        .card(padding: 18)
    }
}

// MARK: Tiles

/// The stat tiles, two to a row: best model, worked most on, tokens, agent time, and what's
/// left on each plan.
private struct TileGrid: View {
    var tiles: [StatTile]

    var body: some View {
        LazyVGrid(columns: [GridItem(.flexible(), spacing: 12), GridItem(.flexible(), spacing: 12)], spacing: 12) {
            ForEach(tiles) { tile in
                if tile.kind == .planLeft {
                    NavigationLink(value: BasecampRoute.usage) { TileView(tile: tile) }
                        .buttonStyle(.plain)
                } else {
                    TileView(tile: tile)
                }
            }
        }
    }
}

/// A stat tile: a quiet label, the figure, a note under it.
private struct TileView: View {
    var tile: StatTile

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(tile.label)
                .font(.ui(.footnote))
                .foregroundStyle(Trek.muted)
                .lineLimit(1)
            figure
            Spacer(minLength: 0)
            Text(tile.note)
                .font(.ui(.footnote))
                .foregroundStyle(Trek.muted)
                .lineLimit(2, reservesSpace: true)
                .fixedSize(horizontal: false, vertical: true)
        }
        .frame(maxWidth: .infinity, minHeight: 104, alignment: .topLeading)
        .card(radius: .card, padding: 14)
        .accessibilityElement(children: .combine)
    }

    private var figureText: some View {
        Text(tile.figure)
            .scaledFont(20)
            .lineLimit(1)
            .minimumScaleFactor(0.7)
            .monospacedDigit()
    }

    @ViewBuilder
    private var figure: some View {
        switch tile.kind {
        case .bestModel:
            HStack(spacing: 7) {
                if let agent = tile.agent { AgentGlyph(agent, size: 18) }
                figureText
            }
        case .workedMostOn:
            HStack(spacing: 7) {
                if let project = tile.project { ProjectBadge(project: project, size: 19) }
                figureText
            }
        case .tokens:
            VStack(alignment: .leading, spacing: 6) {
                figureText
                if let spark = tile.sparkline, spark.count > 1 {
                    Sparkline(points: spark).frame(height: 18)
                }
            }
        case .planLeft:
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: 7) {
                    if let agent = tile.agent { AgentGlyph(agent, size: 18) }
                    figureText
                }
                UsageBar(percent: tile.percent ?? 0, left: true, height: 4)
            }
        case .agentTime, .unknown:
            figureText
        }
    }
}
