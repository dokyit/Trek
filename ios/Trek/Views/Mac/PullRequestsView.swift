import SwiftUI

/// The pull requests of a computer's projects (feature `pull_requests`), to look at and to open:
/// what needs the user, the open ones, and the closed ones folded at the foot. A row opens its
/// thread, where its card is, or its page on GitHub where no thread here is about it. The computer
/// reads them and says what changes while this is open (`PullsFeed`).
struct PullRequestsView: View {
    var link: HostLink
    /// Beside a thread, in an iPad's pane: the row whose thread stands there is marked.
    var columns = false
    var picked: String? = nil
    var open: (Pull) -> Void

    @Environment(AppModel.self) private var model
    @Environment(\.scenePhase) private var scenePhase
    /// Closed is unfolded.
    @State private var closedOpen = Launch.pulls == "closed"

    private var feed: PullsFeed { model.pullsFeed(on: link) }
    private var list: PullList? { feed.list }
    private var up: Bool { link.connection == .connected }
    private var project: String? { feed.picked }
    /// Nothing has been read yet, and nothing says it can't be.
    private var waits: Bool {
        guard let list else { return true }
        return list.pulls.isEmpty && list.status.readAt == nil && list.status.noProjects != true
            && (list.status.problems ?? []).isEmpty
    }

    private func groups(_ section: PullSection) -> [PullGroup] {
        PullGroup.of(list?.pulls ?? [], in: section, project: project)
    }

    var body: some View {
        let needs = groups(.needsYou), others = groups(.open), closed = groups(.closed)
        List {
            if !up {
                ConnectionBanner(state: link.bannerState, detail: link.bannerWords, host: link.name,
                                 retry: { model.retryNow(link) }, wake: model.wakeAction(link), pairAgain: nil,
                                 opensSettings: link.bannerOpensSettings, notLetIn: link.notLetIn)
                    .padding(.top, 4)
                    .padding(.bottom, 8)
                    .pullRow()
            }
            ForEach(feed.problems { id in link.projects.first { $0.id == id }?.name }, id: \.self) { line in
                Text(line)
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.vertical, 6)
                    .pullRow()
            }
            if waits {
                // (Away, the banner says it: there is nothing to ask.)
                if up {
                    MachineAsk(link: link, asking: "Reading pull requests…", ask: .pulls) { feed.ask(model) }
                        .font(.ui(.subheadline))
                        .frame(maxWidth: .infinity, minHeight: 220)
                        .pullRow()
                }
            } else if needs.isEmpty, others.isEmpty {
                empty(closed: closed.isEmpty)
                    .frame(minHeight: closed.isEmpty ? 460 : 380)
                    .pullRow()
            }
            if !needs.isEmpty {
                head("Needs you", needs.flatMap(\.pulls).count(where: \.needsYou), first: true)
                rows(needs)
            }
            if !others.isEmpty {
                head("Open", others.reduce(0) { $0 + $1.pulls.count }, first: needs.isEmpty)
                rows(others)
            }
            if let more = list?.status.leftOut, more > 0 {
                Text("And \(more) more open on GitHub" + (project == nil ? "" : ", in all projects"))
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
                    .padding(.top, 12)
                    .padding(.leading, StateColumn.width + 10)
                    .pullRow()
            }
            if !closed.isEmpty {
                fold(closed.reduce(0) { $0 + $1.pulls.count })
                if closedOpen { rows(closed) }
            }
        }
        .listStyle(.plain)
        .environment(\.defaultMinListRowHeight, 0)
        .scrollContentBackground(.hidden)
        .background(RidgeBackdrop(height: 300, surface: .pane, yields: true))
        .clearsColumn(columns)
        .readableMargins()
        .fadesUnderBottomBars()
        .navigationTitle("Pull requests")
        .navigationSubtitle(subtitle(needs + others))
        .navigationBarTitleDisplayMode(.inline)
        .bringsSidebarBack()
        .refreshable { if up { await feed.refresh(model) } }
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) { filter }.plainInBar()
        }
        // Open only while it's on screen and the computer is there: coming back to the app, or the
        // connection to the computer, asks again.
        .task(id: up && scenePhase != .background) {
            if up, scenePhase != .background { await feed.run(model) }
        }
    }

    /// "7 open · Studio", and from when where it isn't now.
    private func subtitle(_ open: [PullGroup]) -> String {
        if let from = feed.from() { return "\(link.name) · from \(When.clock(from))" }
        let n = open.reduce(0) { $0 + $1.pulls.count } + (project == nil ? list?.status.leftOut ?? 0 : 0)
        return n == 0 ? link.name : "\(n) open · \(link.name)"
    }

    @ViewBuilder
    private func empty(closed none: Bool) -> some View {
        switch feed.closedDoor {
        case .signedOut:
            ContentUnavailableView("No pull requests to show", symbol: TrekSymbol.pullRequest,
                                   description: Text("The GitHub CLI isn't signed in on \(link.name). Run gh auth login in a terminal there."))
        case .noGh:
            ContentUnavailableView("No pull requests to show", symbol: TrekSymbol.pullRequest,
                                   description: Text("Trek reads them with the GitHub CLI, which isn't on \(link.name). Get it at cli.github.com."))
        default:
            if list?.status.noProjects == true {
                ContentUnavailableView("No pull requests to show", symbol: TrekSymbol.pullRequest,
                                       description: Text("Trek found no project on \(link.name) that is on GitHub."))
            } else if list?.status.readAt == nil || (project != nil && list?.status.leftOut ?? 0 > 0) {
                // What couldn't be read is said over it: never "none" on a guess.
                ContentUnavailableView("No pull requests to show", symbol: TrekSymbol.pullRequest)
            } else {
                ContentUnavailableView("No open pull requests", symbol: TrekSymbol.pullRequest,
                                       description: Text("One shows here as soon as it's opened, by an agent or by hand."))
            }
        }
    }

    /// Which project's: those that have one here, and the picked one.
    private var filter: some View {
        let ids = Set((list?.pulls ?? []).map(\.projectId)).union(project.map { [$0] } ?? [])
        let projects = link.projects.filter { ids.contains($0.id) }.sorted { $0.name.localizedCompare($1.name) == .orderedAscending }
        let name = projects.first { $0.id == project }?.name
        return Menu {
            Picker("Project", selection: Binding(get: { project }, set: { feed.project = $0 })) {
                Text("All projects").tag(String?.none)
                ForEach(projects) { Text($0.name).tag(String?.some($0.id)) }
            }
        } label: {
            Image(systemName: project == nil ? "line.3.horizontal.decrease" : "line.3.horizontal.decrease.circle.fill")
        }
        .accessibilityLabel("Project")
        .accessibilityValue(name ?? "All projects")
    }

    private func head(_ title: String, _ n: Int, first: Bool) -> some View {
        BasecampTitle(title: title, count: n)
            .padding(.top, first ? 8 : 26)
            .padding(.bottom, 2)
            .frame(maxWidth: .infinity, alignment: .leading)
            .pullRow()
    }

    private func fold(_ n: Int) -> some View {
        Button { withAnimation(.snappy) { closedOpen.toggle() } } label: {
            HStack(spacing: 8) {
                BasecampTitle(title: "Closed", count: n)
                Image(systemName: closedOpen ? "chevron.up" : "chevron.down")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(Trek.muted)
                Spacer(minLength: 0)
            }
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Closed, \(n)")
        .accessibilityValue(closedOpen ? "Expanded" : "Collapsed")
        .accessibilityAddTraits([.isHeader, .isButton])
        .accessibilityAction { withAnimation(.snappy) { closedOpen.toggle() } }
        .padding(.top, 18)
        .pullRow()
    }

    private func rows(_ groups: [PullGroup]) -> some View {
        ForEach(PullPlace.all(groups)) { place in
            let pull = place.pull
            let thread = pull.threadId.flatMap { model.thread(link.qualified($0)) }
            Button { open(pull) } label: {
                PullRow(place: place, project: link.projects.first { $0.id == pull.projectId }.map { model.qualify($0, on: link).ref },
                        thread: thread, still: !up)
                    .overlay(alignment: .bottom) {
                        if !place.last { BasecampHairline().padding(.leading, StateColumn.width + 10) }
                    }
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityHint(thread == nil ? "Opens it on GitHub" : "Opens its thread")
            .accessibilityAddTraits(columns && picked == pull.key ? .isSelected : [])
            .pullRow(picked: columns && picked == pull.key)
        }
    }
}

private extension View {
    func pullRow(picked: Bool = false) -> some View {
        listRowSeparator(.hidden)
            .listRowBackground(PickedGround(picked: picked))
            .listRowInsets(EdgeInsets(top: 0, leading: 16, bottom: 0, trailing: 16))
    }
}

/// A row, and where it stands in its stack.
nonisolated struct PullPlace: Hashable, Identifiable {
    var pull: Pull
    /// Counted from 1, of `of`: 1 of 1 stands alone.
    var n = 1
    var of = 1
    /// The last before the next heading, or inside a stack: no line under it.
    var last = false
    var id: String { pull.key }

    static func all(_ groups: [PullGroup]) -> [PullPlace] {
        groups.enumerated().flatMap { g, group in
            group.pulls.enumerated().map { i, pull in
                PullPlace(pull: pull, n: i + 1, of: group.pulls.count,
                          last: i < group.pulls.count - 1 || g == groups.count - 1)
            }
        }
    }

    /// The row read out: what it is, how it stands, then where it's from.
    func spoken(project: String?, thread: String?, ago: String) -> String {
        var out = [pull.title, pull.words]
        out += [pull.failingNames, pull.passedWords, pull.reviewWords].compactMap { $0 }
        out.append("pull request \(pull.number)" + (project.map { " in \($0)" } ?? ""))
        if of > 1 { out.append("\(n) of \(of) in a stack") }
        if let thread { out.append("thread \(thread)") } else if let author = pull.author { out.append("by \(author)") }
        out.append(ago)
        return out.joined(separator: ", ")
    }
}

// MARK: A row

struct PullRow: View {
    var place: PullPlace
    var project: ProjectRef?
    /// The thread it's from, where there is one here.
    var thread: ThreadSummary?
    /// The computer is away: nothing is known to move.
    var still = false
    @Environment(\.dynamicTypeSize) private var typeSize
    @ScaledMetric(relativeTo: .body) private var first: CGFloat = 22
    private let pad: CGFloat = 12

    private var pull: Pull { place.pull }
    private var large: Bool { typeSize.isAccessibilitySize }

    private var ink: Color {
        switch pull.tone {
        case .needsYou: Trek.needsYou
        case .failed: Trek.failed
        case .working: still ? Trek.muted : Trek.working
        case .merged: CardHue.purple.text
        case .plain: Trek.foreground
        case .quiet: Trek.muted
        }
    }

    var body: some View {
        // (The list stays as it is for minutes on end: its ages go on.)
        TimelineView(.everyMinute) { _ in row(When.short(pull.at)) }
    }

    private func row(_ ago: String) -> some View {
        HStack(alignment: .top, spacing: 10) {
            mark.frame(width: StateColumn.width, height: first)
            VStack(alignment: .leading, spacing: 4) {
                TitleAndState(stacked: large, gap: 10, drop: 3) {
                    Text(verbatim: pull.title)
                        .font(.ui(.body))
                        .foregroundStyle(Trek.foreground)
                        .lineLimit(large ? 5 : 2)
                        .multilineTextAlignment(.leading)
                    Text(ago).font(.ui(.footnote)).monospacedDigit().foregroundStyle(Trek.muted).fixedSize()
                }
                standing
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
                origin
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.vertical, pad)
        .background(alignment: .topLeading) { trail }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(place.spoken(project: project?.name, thread: thread?.title, ago: ago == "now" ? "just now" : "\(ago) ago"))
    }

    /// How it stands. The names of failed checks give way at the line's end; the rest wraps.
    @ViewBuilder private var standing: some View {
        if large || pull.failingNames == nil {
            WordFlow(spacing: 6, lineSpacing: 2) { standingParts }
        } else {
            HStack(spacing: 6) { standingParts }
        }
    }

    @ViewBuilder private var standingParts: some View {
        Text(verbatim: pull.words).fontWeight(.medium).foregroundStyle(ink).lineLimit(large ? 3 : 1).layoutPriority(1)
        if let names = pull.failingNames {
            Text(verbatim: "·")
            Text(verbatim: names).lineLimit(large ? 3 : 1)
        }
        if let passed = pull.passedWords {
            Text(verbatim: "·")
            HStack(spacing: 4) {
                CardIcon(name: "check", size: 12).foregroundStyle(CardHue.green.text)
                Text(passed)
            }
        }
        if let review = pull.reviewWords {
            Text(verbatim: "·")
            Text(review).layoutPriority(1)
        }
    }

    /// Its project and number, then the thread it's from, or who opened it and the way out.
    @ViewBuilder private var origin: some View {
        if large {
            WordFlow(spacing: 6, lineSpacing: 2) { originParts }
        } else {
            HStack(spacing: 6) { originParts }
        }
    }

    @ViewBuilder private var originParts: some View {
        // Under the first of a stack the project is said already.
        if place.n == 1, let project {
            HStack(spacing: 6) {
                ProjectBadge(project: project, size: 14)
                Text(verbatim: project.name).lineLimit(1)
            }
        }
        Text(verbatim: "#\(pull.number)").fixedSize()
        if let thread {
            Text(verbatim: "·")
            HStack(spacing: 6) {
                AgentGlyph(thread.agent, size: 14)
                Text(verbatim: thread.title).lineLimit(large ? 3 : 1)
            }
        } else {
            if let author = pull.author {
                Text(verbatim: "·")
                Text("by \(author)").lineLimit(1)
            }
            CardIcon(name: "arrow-up-right", size: 12)
        }
    }

    /// The line of a stack, through the marks: it stops short of each.
    private var trail: some View {
        GeometryReader { geo in
            let mid = pad + first / 2, gap: CGFloat = 8
            let line = Trek.foreground.opacity(0.22)
            if place.n > 1 {
                Rectangle().fill(line).frame(width: 1.5, height: mid - gap).offset(x: StateColumn.width / 2 - 0.75)
            }
            if place.n < place.of {
                // A hair over the row's edge, where the next row's line begins.
                Rectangle().fill(line).frame(width: 1.5, height: max(0, geo.size.height - mid - gap + 0.34))
                    .offset(x: StateColumn.width / 2 - 0.75, y: mid + gap)
            }
        }
        .accessibilityHidden(true)
    }

    @ViewBuilder private var mark: some View {
        switch pull.state {
        case .ready, .needsReview, .changesRequested:
            if pull.needsYou { Circle().fill(Trek.ember).frame(width: 8, height: 8) } else { dot }
        case .failing: FailedRing(color: Trek.failed, size: 8)
        case .running:
            if still { dot } else { BeaconDot(color: Trek.working, pulses: true, size: 8) }
        case .conflicts, .baseMerged: CardIcon(name: "triangle-alert", size: 14).foregroundStyle(Trek.foreground)
        case .merged: CardIcon(name: "git-merge", size: 14).foregroundStyle(CardHue.purple.text)
        case .closed: CardIcon(name: "git-pull-request", size: 14).foregroundStyle(Trek.muted)
        case .waiting, .approved, .after, .cancelled, .open: dot
        case .draft: Circle().strokeBorder(Trek.muted.opacity(0.7), lineWidth: 1.25).frame(width: 7, height: 7)
        }
    }

    private var dot: some View { Circle().fill(Trek.muted.opacity(0.6)).frame(width: 7, height: 7) }
}

// MARK: Where it opens

/// A pull request opened: its thread here, else its page on GitHub.
@MainActor
func openPull(_ pull: Pull, on link: HostLink, _ model: AppModel, browser: OpenURLAction, thread: (String) -> Void) {
    if let id = pull.threadId.map({ link.qualified($0) }), model.thread(id) != nil {
        thread(id)
    } else if let page = pull.page {
        browser(page)
    }
}

/// The page on an iPhone, out of Basecamp's line of places.
struct PullRequestsPlace: View {
    var openThread: (String) -> Void
    @Environment(AppModel.self) private var model
    @Environment(\.openURL) private var openURL

    var body: some View {
        if let link = model.pullsLink {
            PullRequestsView(link: link) { openPull($0, on: link, model, browser: openURL, thread: openThread) }
                .id(link.id)
        } else {
            NoPullRequests()
        }
    }
}

/// The computer doesn't list them (it went, or runs an older Trek).
private struct NoPullRequests: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        Group {
            if let link = model.computer, link.connection != .connected {
                MachineWaiting(link: link, asking: "Reading pull requests…")
                    .padding(.horizontal, 32)
            } else {
                ContentUnavailableView("No pull requests to show", symbol: TrekSymbol.pullRequest,
                                       description: Text(model.computer.map { "Update Trek on \($0.name) to see them here." }
                                           ?? "They come from Trek on your computer: pair with it in Settings."))
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(PageGround())
        .navigationTitle("Pull requests")
        .navigationBarTitleDisplayMode(.inline)
        .bringsSidebarBack()
    }
}

// MARK: iPad

/// The page beside an iPad's sidebar: the list and the picked one's thread side by side where
/// there's room for both, else the list, with a thread pushed over it.
struct PullsPane: View {
    @Environment(AppModel.self) private var model
    @Environment(\.sidebar) private var sidebar
    @Environment(\.openURL) private var openURL

    /// The pull request whose thread stands beside the list.
    private struct Pick: Hashable {
        var key: String
        var thread: String
    }
    @State private var pick: Pick?
    /// The thread pushed over the list, in one column.
    @State private var path: [String] = []
    /// What this page asked of the sidebar, as Bots does.
    @State private var room = BotsRoom()

    static let listWidth: CGFloat = 400
    /// The least room beside the sidebar that holds the list and a thread.
    static let twoColumns: CGFloat = 720

    private var columns: Bool {
        guard let sidebar, model.pullsLink != nil else { return false }
        return sidebar.whole - SidebarRoom.width >= Self.twoColumns
    }

    var body: some View {
        Group {
            if columns, let link = model.pullsLink {
                beside(link)
            } else {
                NavigationStack(path: $path) {
                    PullRequestsPlace { path = [$0] }
                        .navigationDestination(for: String.self) { ThreadView(threadID: $0) }
                }
            }
        }
        // Two columns of its own take the sidebar's room, until they end or another place opens.
        .onChange(of: columns, initial: true) { was, now in
            switch room.found(sideBySide: now) {
            case .putAway: withAnimation(.smooth(duration: 0.25)) { sidebar?.putAway() }
            case .bringBack: withAnimation(.smooth(duration: 0.25)) { sidebar?.bringBack() }
            case nil: break
            }
            // The thread that was pushed is the one beside the list now.
            if now, let thread = path.last {
                pick = Pick(key: key(of: thread) ?? "", thread: thread)
                path = []
            }
        }
        .onChange(of: model.pullsLink?.id) { pick = nil }
    }

    /// The pull request listed first that thread `id` is about.
    private func key(of id: String) -> String? {
        guard let link = model.pullsLink else { return nil }
        return model.pullsFeed(on: link).list?.pulls.first { $0.threadId.map { link.qualified($0) } == id }?.key
    }

    /// What was picked; before that, the first in the list that has a thread. A pick stays as the
    /// list moves: the thread being read doesn't change under the reader.
    private func shown(_ link: HostLink) -> Pick? {
        pick ?? first(link)
    }

    private func first(_ link: HostLink) -> Pick? {
        let feed = model.pullsFeed(on: link)
        for pull in feed.list?.pulls ?? [] where pull.section != .closed && (feed.picked == nil || feed.picked == pull.projectId) {
            if let id = pull.threadId.map({ link.qualified($0) }), model.thread(id) != nil { return Pick(key: pull.key, thread: id) }
        }
        return nil
    }

    private func beside(_ link: HostLink) -> some View {
        let now = shown(link)
        return NavigationSplitView(columnVisibility: .constant(.all)) {
            PullRequestsView(link: link, columns: true, picked: now?.key) { pull in
                openPull(pull, on: link, model, browser: openURL) { pick = Pick(key: pull.key, thread: $0) }
            }
            .navigationSplitViewColumnWidth(Self.listWidth)
        } detail: {
            NavigationStack {
                Group {
                    if let now {
                        ThreadView(threadID: now.thread)
                    } else {
                        Color.clear.background(PageGround())
                    }
                }
                .toolbar(removing: .sidebarToggle)
            }
            .id(now?.thread)
            .environment(\.sidebar, nil)
        }
        .navigationSplitViewStyle(.balanced)
        .toolbarVisibility(.hidden, for: .navigationBar)
        // The one that stood there first is a pick from then on.
        .onChange(of: first(link), initial: true) { _, first in
            if pick == nil { pick = first }
        }
    }
}
