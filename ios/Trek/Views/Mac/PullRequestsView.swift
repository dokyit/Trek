import SwiftUI

/// The pull requests of a computer's projects that need the user (feature `pull_requests`): ready to
/// merge, failing, sent back or waiting for their review, and nothing else. A row opens its thread,
/// where its card is, or its page on GitHub where no thread here is about it. The computer reads
/// them and says what changes while this is open (`PullsFeed`).
struct PullRequestsView: View {
    var link: HostLink
    /// Beside a thread, in an iPad's pane: the row whose thread stands there is marked.
    var columns = false
    var picked: String? = nil
    var open: (Pull) -> Void

    @Environment(AppModel.self) private var model
    @Environment(\.scenePhase) private var scenePhase

    private var feed: PullsFeed { model.pullsFeed(on: link) }
    private var up: Bool { link.connection == .connected }
    /// The computer's name, where it isn't the only one.
    private var computer: String? { model.links.count { !$0.isPhone } > 1 ? link.name : nil }

    private func name(_ project: String) -> String? { link.projects.first { $0.id == project }?.name }

    var body: some View {
        let pulls = feed.shown
        let problems = feed.problems(computer: computer, name: name)
        let blocked = pulls.isEmpty && feed.blocked
        // The last ask had no answer, and the list is the one from before it.
        let missed = up && !feed.waits ? link.unanswered[.pulls] : nil
        List {
            if !up {
                ConnectionBanner(state: link.bannerState, detail: link.bannerWords, host: link.name,
                                 retry: { model.retryNow(link) }, wake: model.wakeAction(link), pairAgain: nil,
                                 opensSettings: link.bannerOpensSettings, notLetIn: link.notLetIn)
                    .padding(.top, 4)
                    .padding(.bottom, 8)
                    .pullRow()
            }
            if !blocked || missed != nil {
                ForEach([missed].compactMap { $0 } + (blocked ? [] : problems), id: \.self) { line in
                    Text(line)
                        .font(.ui(.subheadline))
                        .foregroundStyle(Trek.muted)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.vertical, 6)
                        .pullRow()
                }
            }
            if pulls.isEmpty, !up {
                // The banner says it: what there is now isn't known.
            } else if feed.waits {
                MachineAsk(link: link, asking: "Reading pull requests…", ask: .pulls) { feed.ask(model) }
                    .font(.ui(.subheadline))
                    .frame(maxWidth: .infinity, minHeight: 220)
                    .pullRow()
            } else if pulls.isEmpty {
                // (Of a project with very many, only the newest are read.)
                PullsQuiet(line: blocked ? problems.joined(separator: "\n")
                           : (feed.list?.status.leftOut ?? 0) > 0 ? "Nothing needs you in the newest pull requests" : "Nothing needs you")
                    .frame(minHeight: 460)
                    .pullRow()
            } else {
                BasecampTitle(title: "Needs you", count: pulls.count)
                    .padding(.top, 8)
                    .padding(.bottom, 2)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .pullRow()
                ForEach(pulls) { row($0, last: $0.key == pulls.last?.key) }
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
        .navigationSubtitle([computer, feed.from().map { "From \(When.clock($0))" }].compactMap { $0 }.joined(separator: " · "))
        .navigationBarTitleDisplayMode(.inline)
        .bringsSidebarBack()
        .refreshable { if up { await feed.refresh(model) } }
        .toolbar {
            if feed.projects.count > 1 {
                ToolbarItem(placement: .topBarTrailing) { filter }.plainInBar()
            }
        }
        // Open only while it's on screen and the computer is there: coming back to the app, or the
        // connection to the computer, asks again.
        .task(id: up && scenePhase != .background ? link.id : nil) {
            if up, scenePhase != .background { await feed.run(model) }
        }
    }

    /// Which project's.
    private var filter: some View {
        let projects = link.projects.filter { feed.projects.contains($0.id) }.sorted { $0.name.localizedCompare($1.name) == .orderedAscending }
        return Menu {
            Picker("Project", selection: Binding(get: { feed.picked }, set: { feed.project = $0 })) {
                Text("All projects").tag(String?.none)
                ForEach(projects) { Text($0.name).tag(String?.some($0.id)) }
            }
        } label: {
            Image(systemName: feed.picked == nil ? "line.3.horizontal.decrease" : "line.3.horizontal.decrease.circle.fill")
        }
        .accessibilityLabel("Project")
        .accessibilityValue(feed.picked.flatMap(name) ?? "All projects")
    }

    private func row(_ pull: Pull, last: Bool) -> some View {
        let here = pull.threadId.flatMap { model.thread(link.qualified($0)) } != nil
        return Button { open(pull) } label: {
            PullRow(pull: pull, project: name(pull.projectId))
                .overlay(alignment: .bottom) { if !last { BasecampHairline() } }
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityHint(here ? "Opens its thread" : "Opens it on GitHub")
        .accessibilityAddTraits(columns && picked == pull.key ? .isSelected : [])
        .pullRow(picked: columns && picked == pull.key)
    }
}

private extension View {
    func pullRow(picked: Bool = false) -> some View {
        listRowSeparator(.hidden)
            .listRowBackground(PickedGround(picked: picked))
            .listRowInsets(EdgeInsets(top: 0, leading: 16, bottom: 0, trailing: 16))
    }
}

/// A pull request: its title, then what it waits for and its project.
private struct PullRow: View {
    var pull: Pull
    var project: String?
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let large = typeSize.isAccessibilitySize
        VStack(alignment: .leading, spacing: 4) {
            Text(verbatim: pull.title)
                .font(.ui(.body))
                .foregroundStyle(Trek.foreground)
                .lineLimit(large ? 5 : 1)
            state
                .font(.ui(.subheadline))
                .foregroundStyle(Trek.muted)
                .lineLimit(large ? 3 : 1)
        }
        .multilineTextAlignment(.leading)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.vertical, 13)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel([pull.title, pull.words, project].compactMap { $0 }.joined(separator: ", "))
    }

    private var state: Text {
        let words = Text(verbatim: pull.words).fontWeight(.medium).foregroundStyle(pull.state == .failing ? Trek.failed : Trek.needsYou)
        guard let project else { return words }
        return Text("\(words) · \(Text(verbatim: project))")
    }
}

/// The page with nothing to list: one line says why.
private struct PullsQuiet: View {
    var line: String

    var body: some View {
        ContentUnavailableView {
            Label { Text(line).emptyWords().fontWeight(.regular).foregroundStyle(Trek.muted) } icon: { Image(symbol: TrekSymbol.pullRequest) }
        }
    }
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
                PullsQuiet(line: model.computer.map { "Update Trek on \($0.name) to see them here." } ?? "Pair with your computer in Settings to see them.")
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
        /// It was tapped. The first in the list stands there by itself.
        var chosen = false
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
        guard let sidebar, let link = model.pullsLink else { return false }
        // With no thread to stand beside it the list has the room to itself. (While it's first read
        // that isn't known yet.)
        guard shown(link) != nil || link.connection == .connected && model.pullsFeed(on: link).waits else { return false }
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
                if here(thread) { pick = Pick(key: key(of: thread) ?? "", thread: thread, chosen: true) }
                path = []
            } else if was, !now {
                // And one that was opened beside it is pushed over it.
                if let pick, pick.chosen, here(pick.thread) { path = [pick.thread] }
                pick = nil
            }
        }
        .onChange(of: model.pullsLink?.id) { pick = nil }
    }

    /// Thread `id` is there, on the computer whose list this is.
    private func here(_ id: String) -> Bool {
        model.thread(id) != nil && model.link(for: id)?.id == model.pullsLink?.id
    }

    /// The pull request listed first that thread `id` is about.
    private func key(of id: String) -> String? {
        guard let link = model.pullsLink else { return nil }
        return model.pullsFeed(on: link).needs.first { $0.threadId.map { link.qualified($0) } == id }?.key
    }

    /// What was picked; before that, the first in the list that has a thread. A pick stays as the
    /// list moves: the thread being read doesn't change under the reader.
    private func shown(_ link: HostLink) -> Pick? {
        pick ?? first(link)
    }

    private func first(_ link: HostLink, besides left: String? = nil) -> Pick? {
        for pull in model.pullsFeed(on: link).shown {
            if let id = pull.threadId.map({ link.qualified($0) }), id != left, model.thread(id) != nil { return Pick(key: pull.key, thread: id) }
        }
        return nil
    }

    private func beside(_ link: HostLink) -> some View {
        let now = shown(link)
        return NavigationSplitView(columnVisibility: .constant(.all)) {
            PullRequestsView(link: link, columns: true, picked: now?.key) { pull in
                openPull(pull, on: link, model, browser: openURL) { pick = Pick(key: pull.key, thread: $0, chosen: true) }
            }
            .navigationSplitViewColumnWidth(Self.listWidth)
        } detail: {
            NavigationStack {
                Group {
                    if let now {
                        ThreadView(threadID: now.thread)
                            // Deleted or archived: the next one's stands there.
                            .environment(\.leaveDetail) { if shown(link)?.thread == now.thread { pick = first(link, besides: now.thread) } }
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
