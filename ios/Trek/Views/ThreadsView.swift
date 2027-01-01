import SwiftUI

/// Home: every thread on the paired machines, laid out as the Mac's sidebar is. What waits on you
/// first, under its own heading; then Pinned; then what's at work, across projects (Active);
/// then each project with its quiet threads, one line each; Snoozed; and Settled folded away. Or
/// by status (Pinned · Working · In the background · Snoozed · Recent), under the same block.
/// Every row starts with a state column that says how its thread stands; colour only where
/// something wants action, is moving or broke, and the rest recedes.
struct ThreadsView: View {
    @Environment(AppModel.self) private var model
    @Binding var path: [String]
    @Binding var showNew: Bool
    /// An iPad's sidebar: which place is open beside it (Threads, Basecamp, Notes, Search or
    /// Settings) and what each other than Threads shows there. The sidebar is the app's one
    /// navigation there, as the Mac's is: no tab bar beside it.
    var place: Binding<MainTab>? = nil
    var placeView: ((MainTab) -> AnyView)? = nil
    /// A thread to open once this list's tab is on screen (an iPhone, from another tab): see `stack`.
    var pendingOpen: Binding<String?>? = nil
    /// UIKit has this stack's tab on screen (its appearance callbacks done).
    @State private var stackShown = false
    @AppStorage(ThreadGrouping.key) private var groupingRaw = ThreadGrouping.project.rawValue
    @State private var collapsed: Set<String> = Launch.folded
    /// Groups showing all their threads, not just the first few: a project's id, "settled:" and
    /// one, or the Needs you block's key.
    @State private var showingAll: Set<String> = []
    /// Beside Basecamp in an iPad's sidebar "Needs you" is one line, the page having its rows:
    /// whether a tap has unfolded it. Folded again each time Basecamp is opened.
    @State private var needsUnfolded = false
    @State private var settledOpen = Launch.folded.contains("-Settled")
    @State private var projectFilter: String?
    @State private var pickedMachine: String?
    /// The picked machine, while it is still paired and the picker that clears it is on offer:
    /// a machine unpaired meanwhile must not leave the list filtered to nothing.
    private var machineFilter: String? {
        guard let id = pickedMachine, model.links.count > 1, model.links.contains(where: { $0.id == id }) else { return nil }
        return id
    }
    @State private var deleteAsk: DeleteAsk?
    /// A thread whose swipe asked for the snooze menu, or a time of one's own.
    @State private var snoozeChoice: ThreadSummary?
    @State private var snoozePicking: ThreadSummary?
    @State private var showingUsage = false
    /// An iPad's: Settings in a sheet over what's open, and Usage in a popover from the sidebar's foot.
    @State private var showingSettings = false
    @State private var usagePopover = false
    /// An iPad's first look: Basecamp beside the list rather than an empty pane, once.
    @State private var placedHome = false
    /// The status bar's height: the navigation bar's row starts below it.
    @State private var statusBar: CGFloat = 0
    /// Where the list's head (title, chips, cards) is: the bar turns solid once it goes under.
    @State private var head = ListHead()
    @Environment(\.compactRows) private var compact

    /// Quiet threads a project shows before "Show more" (the Mac's sidebar: 3, and 5 settled).
    private static let quietShown = 3
    private static let settledShown = 5
    /// Threads the Needs you block shows before "Show more": the rest of the list stays in reach
    /// when a dozen wait.
    private static let needsShown = 4
    private static let needsKey = "needs"

    /// A project or a machine is picked: the list shows part of what the phone has.
    private var filtering: Bool { projectFilter != nil || machineFilter != nil }

    private var grouping: ThreadGrouping { ThreadGrouping(rawValue: Launch.grouping ?? groupingRaw) ?? .project }

    /// Regular width (an iPad, or a wide window of one): the list is a sidebar and the open thread
    /// fills the rest, as Mail and Messages are there. Compact (an iPhone, or an iPad app narrowed
    /// in Split View or Stage Manager): the list and a pushed thread, as ever.
    @Environment(\.horizontalSizeClass) private var sizeClass
    private var splitting: Bool { sizeClass == .regular }
    /// The place open beside the sidebar (Threads when this list isn't one).
    private var current: MainTab { place?.wrappedValue ?? .threads }
    /// The range Basecamp's page shows (its pick, kept): a computer from before `basecamp_v2`
    /// lists what waits range by range, and the count beside "Basecamp" is of the page's list.
    @AppStorage("basecampRange") private var basecampRange = BasecampRange.today
    /// Whether the sidebar shows: hidden only with something open beside it, so the list is never
    /// gone behind an empty pane.
    @State private var sidebar = SidebarRoom(columns: Launch.sidebarHidden ? .detailOnly : .all)
    /// The sidebar's trailing edge in the window, for the hairline the backdrop draws there.
    @State private var sidebarEdge: CGFloat = 0
    /// "New thread" was tapped on an iPad, where it's the pane beside the list: its field takes the caret.
    @State private var newCaret = false

    var body: some View {
        Group {
            if splitting { split } else { stack }
        }
        // The status bar's foot in the window: the stack's top edge (it keeps out of the status bar).
        .onGeometryChange(for: CGFloat.self) { $0.frame(in: .global).minY } action: { statusBar = $0 }
        .environment(\.openThread, OpenThreadAction { tid in
            // From a place beside the sidebar (a Basecamp card, a note): the thread opens as if
            // picked from the list.
            if splitting, current != .threads { open(.threads); path = [tid] } else { path.append(tid) }
        })
    }

    /// Open a place beside the sidebar.
    private func open(_ p: MainTab) {
        place?.wrappedValue = p
    }

    /// Nothing open beside the sidebar: it shows, whatever hid it.
    private var nothingOpen: Bool { current == .threads && path.isEmpty }

    private var stack: some View {
        NavigationStack(path: $path.onSet { if Perf.enabled { Perf.navigated = Perf.now } }) {
            list
                .navigationDestination(for: String.self) { tid in
                    ThreadView(threadID: tid)
                }
        }
        // A thread opened from another tab waits for this tab to be on screen. Pushed while the tab
        // switch was still under way, the stack's controller reported the list as shown when the
        // switch ended, and SwiftUI emptied `path` to match while UIKit kept the page: a frozen page
        // (no transcript, no composer, the tab bar still up) that nothing updated again.
        .background(AppearanceProbe { shown in
            stackShown = shown
            if shown { openPending() }
        })
        .onChange(of: pendingOpen?.wrappedValue) { if stackShown { openPending() } }
    }

    /// Opens the thread waiting for this tab, a turn of the run loop after UIKit's appearance
    /// callbacks: the stack matches its path to what its controller shows in the same pass.
    private func openPending() {
        DispatchQueue.main.async {
            guard stackShown, let pendingOpen, let id = pendingOpen.wrappedValue else { return }
            pendingOpen.wrappedValue = nil
            if Perf.enabled { Perf.navigated = Perf.now }
            path = [id]
        }
    }

    /// The sidebar picks the thread (`path`'s first); what the thread opens from there (a
    /// sub-agent, a fork) is pushed over it in the detail column, as on an iPhone.
    private var split: some View {
        NavigationSplitView(columnVisibility: $sidebar.columns) {
            list
                // Inside the column's width, which the split view reads off the column's root.
                .onGeometryChange(for: CGFloat.self) { $0.frame(in: .global).maxX } action: { sidebarEdge = $0 }
                .navigationSplitViewColumnWidth(min: 300, ideal: SidebarRoom.width, max: 400)
        } detail: {
            if current == .threads {
                NavigationStack(path: Binding(get: { Array(path.dropFirst()) }, set: { path = Array(path.prefix(1)) + $0 })) {
                    Group {
                        if let first = path.first {
                            // (A thread brings the sidebar back itself, pushed or not.)
                            ThreadView(threadID: first)
                                // Only while it's still the one open: a delete answered after another was picked.
                                .environment(\.leaveDetail) { if path.first == first { path = [] } }
                        } else if model.allows(.newThreads) {
                            // Nothing open: the pane is where a thread starts, the picked art
                            // across the window behind it. No sheet on an iPad.
                            NewThreadSheet(project: model.newThreadProject, on: model.newThreadProject.flatMap(model.link(for:)),
                                           pane: true, caret: $newCaret) { tid in
                                // Into the pane it was sent from only: a thread picked since then
                                // stays the one being read (the new one is in the list).
                                if path.isEmpty, current == .threads { path = [tid] }
                            }
                            .bringsSidebarBack()
                        } else {
                            NoThreadPicked(needsYou: model.needsYouCount, working: model.workingCount) { showNew = true }
                                .bringsSidebarBack()
                        }
                    }
                    .navigationDestination(for: String.self) { tid in
                        ThreadView(threadID: tid)
                    }
                }
            } else if let placeView {
                placeView(current)
            }
        }
        // Side by side in portrait too: a sidebar that overlays leaves the list out of sight.
        .navigationSplitViewStyle(.balanced)
        // One ground across both columns: the art runs on across the window, and a hairline, not
        // the art starting again, marks the sidebar's edge.
        .environment(\.sharedBackdrop, true)
        .background { SplitBackdrop() }
        .overlay { SidebarHairline(edge: sidebar.columns == .detailOnly ? nil : sidebarEdge) }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { sidebar.measured($0) }
        .environment(\.sidebar, sidebar)
        .onChange(of: nothingOpen) { _, empty in
            if empty, sidebar.columns == .detailOnly { sidebar.columns = .all }
            // Its project was for the thread that has started (or was left for another).
            if !empty { model.newThreadProject = nil }
        }
        // "New thread" on an iPad: the pane, with the caret in its field (`TrekApp` keeps the sheet
        // for where there's no pane, and for the paywall).
        .onChange(of: showNew, initial: true) { _, asked in
            guard asked, model.allows(.newThreads) else { return }
            showNew = false
            path = []
            open(.threads)
            newCaret = true
        }
        // A place that took the sidebar's room (Bots, side by side) was left for another: the
        // sidebar is back. (Not for Settings, which opens over the place and leaves it there.)
        // (Nor on the way to Bots or the pull requests: those pages take the room in the same pass,
        // and this would undo it.)
        .onChange(of: current) { old, new in
            if old != .settings, new != .settings, new != .bots, new != .pulls { sidebar.bringBack() }
            // Basecamp opens with the sidebar's "Needs you" as one line again.
            if new == .basecamp, old != .settings { needsUnfolded = false }
        }
        // The count beside "Basecamp" while another place is open (its page reads for itself): a
        // thread began or stopped waiting, so the computer's list is read again.
        .onChange(of: model.waitingThreads) {
            guard splitting, place != nil, current != .basecamp, let link = model.computer,
                  link.connection == .connected, !link.basecamp.isEmpty else { return }
            model.loadBasecamp(basecampRange, on: link)
        }
        // Settings is a sheet over what's open, not a place: the thread being read stays.
        .onChange(of: current, initial: true) { old, new in
            guard new == .settings else { return }
            open(old == .settings ? .threads : old)
            showingSettings = true
        }
        .onChange(of: model.links.contains { !$0.isPhone }, initial: true) { _, computer in
            // Nothing asked for at launch: Basecamp, what needs you and what's ready, rather than
            // an empty pane.
            guard computer, !placedHome else { return }
            placedHome = true
            if nothingOpen, Launch.open == nil, Launch.tab == nil, Launch.note == nil, model.openRequest == nil {
                open(.basecamp)
            }
        }
        .sheet(isPresented: $showingSettings) {
            SettingsView(done: { showingSettings = false })
                .showsToasts()
                .presentationSizing(.form)
        }
        // "Pair again", tapped in Settings: its scanner is the app's own sheet, which can't come up
        // over this one (it waited behind it, unseen, till Settings was closed).
        .onChange(of: model.pairingAgain?.id) { _, machine in
            if machine != nil { showingSettings = false }
        }
    }

    /// The list of threads, in a stack or a sidebar alike.
    private var list: some View {
        ScrollViewReader { proxy in
            dress(List { listRows }, proxy: proxy)
        }
    }

    /// A row picked beside the list (an iPad): the thread it opens replaces the one open there.
    private func pick(_ id: String) {
        if current != .threads {
            open(.threads)
        } else {
            guard id != path.first || path.count > 1 else { return }
        }
        if Perf.enabled { Perf.navigated = Perf.now }
        path = [id]
    }

    @ViewBuilder
    private var listRows: some View {
        if splitting, place != nil {
            // The Mac sidebar's places, above its threads: each opens beside the list.
            PlaceRows(current: current, hasComputer: model.links.contains { !$0.isPhone },
                      pulls: model.pullsLink.map { current == .pulls ? 0 : model.pullsFeed(on: $0).needsYou },
                      waiting: Basecamp.beside(model.computer?.waiting(basecampRange) ?? [], open: current == .basecamp)) { open($0) }
                .reportsListHead($head)
                .listRowBackground(yieldedGround)
                .listRowSeparator(.hidden)
                .listRowInsets(EdgeInsets(top: 4, leading: 0, bottom: 6, trailing: 0))
        }
        let inSidebar = splitting && place != nil
        let unreachable = model.mode == .live || Launch.demoOffline != nil || Launch.demoConnection != nil
            ? model.links.filter { $0.connection != .connected } : []
        // In an iPad's sidebar the head is only its cards: none to show, no empty row.
        if !inSidebar || model.offeredUpdate != nil || !unreachable.isEmpty {
            ThreadsHeader(picked: $pickedMachine, titled: !inSidebar, chips: !inSidebar, update: model.offeredUpdate,
                          unreachable: unreachable)
                .modifier(ReportsListHead(head: $head, on: !inSidebar))
                .listRowBackground(yieldedGround)
                .listRowSeparator(.hidden)
                .listRowInsets(EdgeInsets())
        }
        needsBlock
        switch grouping {
        case .project: byProject
        case .status: byStatus
        }
        if filtering, filtered(model.threads).isEmpty, !model.threads.isEmpty {
            // The filter, not the inbox, is why nothing shows.
            ContentUnavailableView {
                Label { Text("No threads here").emptyTitle() } icon: { Image(systemName: "line.3.horizontal.decrease") }
            } description: {
                Text("Nothing matches the project or machine you picked.").emptyWords()
            } actions: {
                Button("Show every thread") { projectFilter = nil; pickedMachine = nil }
                    .buttonStyle(.content)
            }
            .listRowBackground(yieldedGround)
            .listRowSeparator(.hidden)
        }
        if model.threads.isEmpty, model.connection == .connected {
            if model.mode == .live, !model.links.contains(where: { !$0.isPhone }) {
                // A first launch: only this device is a machine. Its threads, a Mac's and the demo
                // are each one tap away, so someone without a Mac (an App Review included) isn't
                // left at an empty list.
                FirstLaunchEmpty()
                    .listRowBackground(yieldedGround)
                    .listRowSeparator(.hidden)
            } else {
                ContentUnavailableView("No threads yet", symbol: TrekSymbol.threads,
                                       description: Text("Start one here or on your Mac."))
                    .listRowBackground(yieldedGround)
                    .listRowSeparator(.hidden)
            }
        }
    }

    /// What the list wears, in a stack or a sidebar alike.
    private func dress(_ list: some View, proxy: ScrollViewProxy) -> some View {
        list
            .listStyle(.plain)
            .listSectionSpacing(6)
            .environment(\.defaultMinListHeaderHeight, 0)
            // A quiet thread is one 44 pt line (the HIG's least), not the taller rows the
            // list gives by default.
            .environment(\.defaultMinListRowHeight, 44)
            .scrollContentBackground(.hidden)
            .background(RidgeBackdrop(height: 300, yields: true))
            .clearsColumn()
            // Rows fade out above the tab bar, and the last row clears it.
            .fadesUnderBottomBars()
            // The bar turns solid as soon as the head goes under it, and says "Threads" once
            // the list's own title has gone (drawn from where the head is: see `TopBarFade`).
            .fadesUnderTopBar(title: splitting && place != nil ? "" : "Threads", statusBar: statusBar, head: head, ground: RidgeBackdrop(height: 300))
            .navigationTitle("Threads")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar(removing: .title)
            .toolbar(removing: .sidebarToggle)
            .refreshable { await model.refresh() }
            .toolbar { toolbar }
            .confirmationDialog("Snooze", isPresented: Binding(get: { snoozeChoice != nil }, set: { if !$0 { snoozeChoice = nil } }),
                                titleVisibility: .visible, presenting: snoozeChoice) { t in
                ForEach(SnoozePreset.allCases) { preset in
                    Button(preset.label) { model.snooze(t.id, preset) }
                }
                Button("Pick a time…") { snoozePicking = t }
            } message: { t in
                Text(t.title)
            }
            .sheet(item: $snoozePicking) { SnoozePicker(thread: $0) }
            .sheet(isPresented: $showingUsage) { UsageSheet() }
            .task(id: model.connection == .connected || model.mode == .demo) {
                if model.connection == .connected || model.mode == .demo {
                    for link in model.links { model.loadUsage(quiet: true, on: link) }
                }
            }
            .deleteConfirmation($deleteAsk, model: model)
            .onChange(of: model.revealRequest) {
                // Bring a thread into view without opening it.
                guard let id = model.revealRequest else { return }
                model.revealRequest = nil
                reveal(id, proxy: proxy)
            }
    }

    @ToolbarContentBuilder
    private var toolbar: some ToolbarContent {
        // Plan usage, always in reach, as the Usage button in the Mac's sidebar.
        // A computer's agents' plans: there with one paired (this phone's keys bill as they go).
        // Beside the open thread (an iPad): Settings and Usage at the sidebar's foot, as the Mac's
        // sidebar has them, and the top keeps to New thread and the list's menu.
        if splitting, place != nil {
            ToolbarItem(placement: .bottomBar) {
                Button { showingSettings = true } label: {
                    Label("Settings", symbol: TrekSymbol.settings).labelStyle(.titleAndIcon)
                }
                .keyboardShortcut(",", modifiers: .command)
            }
            .plainInBar()
            ToolbarSpacer(.flexible, placement: .bottomBar)
            if model.links.contains(where: { !$0.isPhone }) {
                ToolbarItem(placement: .bottomBar) {
                    UsageButton { usagePopover = true }
                        .popover(isPresented: $usagePopover) {
                            UsageSheet().frame(minWidth: 380, idealWidth: 420, minHeight: 520)
                        }
                }
                .plainInBar()
            }
        } else if model.links.contains(where: { !$0.isPhone }) {
            ToolbarItem(placement: .topBarTrailing) {
                UsageButton { showingUsage = true }
            }
            .plainInBar()
            ToolbarSpacer(.fixed, placement: .topBarTrailing)
        }
        // Beside the list in a sidebar: a phone's round "New thread" button would sit over the open
        // thread's composer there, so the sidebar has the compose button Mail has instead.
        if splitting {
            SidebarButton(room: sidebar, hidden: sidebar.columns == .detailOnly)
            ToolbarItem(placement: .topBarTrailing) {
                Button("New thread", symbol: TrekSymbol.newThread) { showNew = true }
                    .keyboardShortcut("n", modifiers: .command)
            }
            .plainInBar()
            ToolbarSpacer(.fixed, placement: .topBarTrailing)
        }
        ToolbarItem(placement: .topBarTrailing) {
            Menu {
                Section("Group by") {
                    Picker("Group by", selection: $groupingRaw) {
                        ForEach(ThreadGrouping.allCases) { g in
                            Label(g.label, symbol: g == .project ? TrekSymbol.folder : "circle.grid.2x1").tag(g.rawValue)
                        }
                    }
                }
                if model.links.count > 1 {
                    Section("Machine") {
                        Picker("Machine", selection: $pickedMachine) {
                            Text("All machines").tag(String?.none)
                            ForEach(model.links) { l in
                                Text(l.name).tag(Optional(l.id))
                            }
                        }
                    }
                }
                Section("Project") {
                    Picker("Project", selection: $projectFilter) {
                        Text("All projects").tag(String?.none)
                        ForEach(model.projects) { p in
                            Text(model.links.count > 1 ? "\(p.name) · \(model.hostName(of: p.id) ?? "")" : p.name).tag(Optional(p.id))
                        }
                    }
                }
                Section {
                    Button("Mark all read", symbol: TrekSymbol.done) {
                        for t in model.threads where t.unseen { model.markSeen(t.id) }
                    }
                    Button("New thread", symbol: TrekSymbol.newThread) { showNew = true }
                }
            } label: {
                // In an iPad's sidebar, beside the open thread's own "…": the filter's glyph.
                if splitting, place != nil {
                    Image(systemName: filtering ? "line.3.horizontal.decrease.circle.fill" : "line.3.horizontal.decrease.circle")
                } else {
                    Image(systemName: projectFilter == nil && machineFilter == nil ? "ellipsis" : "line.3.horizontal.decrease")
                }
            }
            // What it holds: grouping, the machine and project filters, Mark all read, New thread.
            .accessibilityLabel("Group and filter")
            .accessibilityValue(filtering ? "Filtered" : "")
        }
        .plainInBar()
    }

    // MARK: Needs you

    /// What waits on you, first: the first few, then "Show more". No ground of its own: ember is
    /// each row's dot and word, and its count. The tab's badge counts these. A pinned thread that
    /// asks stays under Pinned, as on the Mac.
    @ViewBuilder
    private var needsBlock: some View {
        let needs = filtered(model.needsYou)
        if !needs.isEmpty {
            // Beside Basecamp, whose page lists them: one line, "Needs you 10 ›", until it's tapped.
            let beside = splitting && place != nil && current == .basecamp
            let folded = beside && !needsUnfolded
            let all = showingAll.contains(Self.needsKey)
            let shown = folded ? [] : all ? needs : Array(needs.prefix(Self.needsShown))
            let more = !folded && needs.count > Self.needsShown
            Section {
                NeedsHeader(count: needs.count, folded: beside ? folded : nil) {
                    withAnimation(.snappy) { needsUnfolded.toggle() }
                }
                .listRowBackground(yieldedGround)
                .listRowSeparator(.hidden)
                .listRowInsets(EdgeInsets(top: 0, leading: 20, bottom: 0, trailing: 18))
                ForEach(shown) { t in
                    row(t, showsProject: true)
                }
                if more {
                    moreRow(hidden: needs.count - shown.count) {
                        if all { showingAll.remove(Self.needsKey) } else { showingAll.insert(Self.needsKey) }
                    }
                }
            }
            .listSectionSeparator(.hidden)
        }
    }

    // MARK: By project

    @ViewBuilder
    private var byProject: some View {
        let list = filtered(model.threads)
        let pinned = filtered(model.pinned)
        let active = model.active(of: list)
        let groups = model.quietGroups(of: list)
        section("Pinned", pinned)
        section("Active", active)
        if !groups.isEmpty {
            // What the groups under it are; each project's header then stays put above its rows.
            SectionLabel(title: "Projects", count: groups.count)
                .listRowBackground(yieldedGround)
                .listRowSeparator(.hidden)
                .listRowInsets(EdgeInsets(top: 0, leading: 20, bottom: 0, trailing: 18))
            ForEach(groups) { group in
                projectSection(group)
            }
        }
        // Beside Basecamp in an iPad's sidebar the page says that nothing waits: the list doesn't
        // say it a second time, and shows what it has.
        if groups.isEmpty, active.isEmpty, pinned.isEmpty, filtered(model.needsYou).isEmpty, !model.threads.isEmpty, !list.isEmpty || !filtering,
           model.connection == .connected || model.mode == .demo, !(splitting && place != nil && current == .basecamp) {
            // The Mac's words for an empty inbox.
            ContentUnavailableView("Inbox zero", symbol: TrekSymbol.done,
                                   description: Text("Running agents and anything that needs you will show up here."))
                .listRowBackground(yieldedGround)
                .listRowSeparator(.hidden)
        }
        section("Snoozed", filtered(model.snoozed))
        settledSection(model.settledGroups(of: list))
    }

    /// Starts a thread in `g`'s project, on the computer its first thread is on; nil where that
    /// computer has no such project any more.
    private func newThread(in g: ProjectGroup) -> (() -> Void)? {
        guard let id = g.project?.id, !id.isEmpty, model.projects.contains(where: { $0.id == id }) else { return nil }
        return {
            model.newThreadProject = id
            showNew = true
        }
    }

    /// A project's quiet threads under its badge: the first few, then "Show more". What waits on
    /// you and what's at work are above, in Needs you and Active.
    @ViewBuilder
    private func projectSection(_ g: ProjectGroup) -> some View {
        let key = "project:\(g.id)"
        let folded = collapsed.contains(key)
        let all = showingAll.contains(g.id)
        let rows = g.active + g.quiet
        let shown = all ? rows : Array(rows.prefix(Self.quietShown))
        Section {
            if !folded {
                ForEach(shown) { t in row(t, showsProject: false) }
                if rows.count > Self.quietShown {
                    moreRow(hidden: rows.count - shown.count) {
                        if all { showingAll.remove(g.id) } else { showingAll.insert(g.id) }
                    }
                }
            }
        } header: {
            ProjectHeader(group: g, folded: folded, new: newThread(in: g)) {
                withAnimation(.snappy) { if folded { collapsed.remove(key) } else { collapsed.insert(key) } }
            }
            .id(key)
        }
        .listSectionSeparator(.hidden)
    }

    /// History, folded away: by project, the first few of each.
    @ViewBuilder
    private func settledSection(_ groups: [ProjectGroup]) -> some View {
        let total = groups.reduce(0) { $0 + $1.count }
        if total > 0 {
            Section {
                if settledOpen {
                    ForEach(groups) { g in
                        let key = "settled:\(g.id)"
                        let all = showingAll.contains(key)
                        let shown = all ? g.active + g.quiet : Array((g.active + g.quiet).prefix(Self.settledShown))
                        SettledProjectLabel(group: g)
                            .listRowBackground(yieldedGround)
                            .listRowSeparator(.hidden)
                            .listRowInsets(EdgeInsets(top: 10, leading: 20, bottom: 2, trailing: 18))
                        ForEach(shown) { t in row(t, showsProject: false) }
                        if g.count > Self.settledShown {
                            moreRow(hidden: g.count - shown.count) {
                                if all { showingAll.remove(key) } else { showingAll.insert(key) }
                            }
                        }
                    }
                }
            } header: {
                SectionHeader(title: "Settled", count: total, folded: !settledOpen) {
                    withAnimation(.snappy) { settledOpen.toggle() }
                }
            }
            .listSectionSeparator(.hidden)
        }
    }

    private func moreRow(hidden: Int, toggle: @escaping () -> Void) -> some View {
        Button {
            withAnimation(.snappy) { toggle() }
        } label: {
            Text(hidden > 0 ? "Show \(hidden) more" : "Show less")
                .font(.ui(.subheadline).weight(.medium))
                .foregroundStyle(Trek.muted)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.leading, ThreadRow.titleInset)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .listRowBackground(RowGround())
        .listRowSeparator(.hidden)
        .listRowInsets(EdgeInsets(top: 2, leading: 20, bottom: 6, trailing: 18))
    }

    // MARK: By status

    @ViewBuilder
    private var byStatus: some View {
        section("Pinned", filtered(model.pinned))
        section("Working", filtered(model.working))
        section("In the background", filtered(model.inBackground))
        section("Snoozed", filtered(model.snoozed))
        section("Recent", filtered(model.recent))
    }

    @ViewBuilder
    private func section(_ title: String, _ threads: [ThreadSummary]) -> some View {
        if !threads.isEmpty {
            Section {
                if !collapsed.contains(title) {
                    ForEach(threads) { t in row(t, showsProject: true) }
                }
            } header: {
                SectionHeader(title: title, count: threads.count, folded: collapsed.contains(title)) {
                    withAnimation(.snappy) {
                        if collapsed.contains(title) { collapsed.remove(title) } else { collapsed.insert(title) }
                    }
                }
            }
            .listSectionSeparator(.hidden)
        }
    }

    // MARK: Rows

    private func filtered(_ list: [ThreadSummary]) -> [ThreadSummary] {
        var list = list
        if let machineFilter { list = list.filter { model.link(for: $0.id)?.id == machineFilter } }
        if let projectFilter { list = list.filter { $0.project?.id == projectFilter } }
        return list
    }

    /// The machine a row says it's on: with two or more paired and the list showing them all.
    /// Picked to one, every row is on it and none says so.
    private func host(of t: ThreadSummary) -> String? {
        model.links.count > 1 && machineFilter == nil ? model.hostName(of: t.id) : nil
    }

    private func row(_ t: ThreadSummary, showsProject: Bool) -> some View {
        // A quiet thread is one 44 pt line; one with something to say is two.
        let quiet = compact || !RowState.of(t).says
        return PickOrPush(id: t.id, pick: splitting ? { pick($0) } : nil) {
            ThreadRow(thread: t, showsProject: showsProject, host: host(of: t), hostKind: model.machineKind(of: t.id),
                      unsent: model.leftUnsent(t.id))
        }
        .id(t.id)
        .listRowBackground(RowGround(picked: splitting && current == .threads && path.first == t.id))
        .listRowSeparator(.hidden)
        .listRowInsets(EdgeInsets(top: quiet ? (compact ? 7 : 10) : 8, leading: 20, bottom: quiet ? (compact ? 7 : 10) : 8, trailing: 18))
        .swipeActions(edge: .leading) {
            if t.unseen {
                Button("Read", systemImage: "checkmark") { model.markSeen(t.id) }.tint(Trek.done)
            } else if model.serves(.markUnread, on: t.id) {
                Button("Unread", symbol: TrekSymbol.unread) { model.markUnread(t.id) }.tint(Trek.sky)
            }
        }
        .swipeActions(edge: .trailing) {
            if model.serves(.snooze, on: t.id) {
                if t.section == .snoozed {
                    Button("Wake", systemImage: "sun.max") { model.wake(t.id) }.tint(Trek.teal)
                } else {
                    Button("Snooze", symbol: TrekSymbol.snooze) { snoozeChoice = t }.tint(.indigo)
                }
            }
        }
        .contextMenu {
            Button("Copy title", systemImage: "doc.on.doc") { UIPasteboard.general.string = t.title }
            if t.runState == .working {
                Button("Stop", symbol: TrekSymbol.stop, role: .destructive) { model.interrupt(t.id) }
            }
            if t.section == .settled {
                Button("Back to the inbox", symbol: TrekSymbol.inbox) { model.threadAction(t.id, .unsettle) }
            } else if t.section != .pinned {
                Button("Settle", symbol: TrekSymbol.settle) { model.threadAction(t.id, .settle, done: "Settled") }
            }
            if model.serves(.snooze, on: t.id) {
                SnoozeMenu(thread: t) { snoozePicking = t }
            }
            if t.unseen {
                Button("Mark read", symbol: TrekSymbol.done) { model.markSeen(t.id) }
            } else if model.serves(.markUnread, on: t.id) {
                Button("Mark unread", symbol: TrekSymbol.unread) { model.markUnread(t.id) }
            }
            if model.serves(.regenerateTitle, on: t.id) {
                Button("Regenerate title", symbol: TrekSymbol.retry) { model.regenerateTitle(t.id) }
            }
            if model.serves(.delete, on: t.id) {
                Divider()
                Button("Delete…", systemImage: "trash", role: .destructive) { model.askToDelete(t, into: $deleteAsk) }
            }
        }
    }

    /// Unfold whatever hides `id` and scroll to it.
    private func reveal(_ id: String, proxy: ScrollViewProxy) {
        guard let t = model.thread(id) else { return }
        projectFilter = nil
        pickedMachine = nil
        withAnimation(.snappy) {
            collapsed.remove("project:\(model.groupKey(of: t))")
            for title in ["Pinned", "Active", "Working", "In the background", "Snoozed", "Recent"] { collapsed.remove(title) }
            if model.needsYou.contains(where: { $0.id == id }) { showingAll.insert(Self.needsKey) }
            if t.section == .settled { settledOpen = true }
        }
        DispatchQueue.main.async {
            withAnimation(.snappy) { proxy.scrollTo(id, anchor: .center) }
        }
    }
}

/// The ground behind a row: the list's own, and the picked row's over it.
private struct RowGround: View {
    /// The thread open beside the list, in a sidebar.
    var picked = false

    var body: some View {
        ZStack {
            // Something to stand on, even when it's nothing: `.clear` (in a stack or not) left
            // the row to the list's own, which in an iPad's sidebar is a translucent panel over
            // the art.
            yieldedGround
            PickedGround(picked: picked)
        }
    }
}

/// The detail column before a thread is picked (an iPad): what waits, and a way to start one.
struct NoThreadPicked: View {
    var needsYou: Int
    var working: Int
    var start: () -> Void

    var body: some View {
        ContentUnavailableView {
            Label { Text("Pick a thread").emptyTitle() } icon: { Image(symbol: TrekSymbol.threads) }
        } description: {
            Text(summary).emptyWords()
        } actions: {
            Button("New thread", symbol: TrekSymbol.newThread, action: start)
                .buttonStyle(.content)
        }
        // The few words here stand on a calm part of the art, which is otherwise as it is.
        .background { ArtPlate(surface: .thread, reach: 70).frame(width: 520, height: 330) }
        .background { if ArtBackdrop.fills(.thread) { QuietGround(surface: .thread) } else { ColumnGround() } }
        .clearsColumn()
    }

    private var summary: String {
        switch (needsYou, working) {
        case (0, 0): "Its transcript opens here, beside the list."
        case (let n, 0): "\(n) \(n == 1 ? "thread needs" : "threads need") you."
        case (0, let w): "\(w) \(w == 1 ? "thread is" : "threads are") working."
        case (let n, let w): "\(n) \(n == 1 ? "thread needs" : "threads need") you, \(w) \(w == 1 ? "is" : "are") working."
        }
    }
}

/// The head of the Needs you block, as a section's title is drawn, a step firmer: the words in
/// ink (the other sections' are muted), how many in ember's ink.
private struct NeedsHeader: View {
    var count: Int
    /// Beside Basecamp the block folds to this line: whether it is folded now. Nil where it
    /// doesn't fold (every other page, and a phone).
    var folded: Bool? = nil
    var toggle: () -> Void = {}

    var body: some View {
        if let folded {
            Button(action: toggle) {
                words(folded: folded)
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .padding(.top, 6)
            .accessibilityLabel("Needs you, \(count)")
            .accessibilityHint(folded ? "Shows them" : "Folds them away")
            .accessibilityAddTraits(.isHeader)
        } else {
            words(folded: nil)
                .padding(.top, 14)
                .padding(.bottom, 2)
                .accessibilityElement(children: .combine)
                .accessibilityLabel("Needs you, \(count)")
                .accessibilityAddTraits(.isHeader)
        }
    }

    private func words(folded: Bool?) -> some View {
        HStack(spacing: 7) {
            Text("Needs you").font(.ui(.subheadline).weight(.semibold)).foregroundStyle(Trek.foreground)
            Text("\(count)")
                .font(.ui(.subheadline).weight(.semibold).monospacedDigit())
                .foregroundStyle(Trek.needsYou)
                // One more or one fewer rolls to it, as a row comes in or goes.
                .contentTransition(.numericText(value: Double(count)))
            Spacer()
            if let folded { FoldChevron(folded: folded) }
        }
    }
}

/// What the groups under it are, as a section's title is drawn, without a fold: "Projects 4".
private struct SectionLabel: View {
    var title: String
    var count: Int

    var body: some View {
        HStack(spacing: 7) {
            Text(title).font(.ui(.subheadline).weight(.semibold)).foregroundStyle(Trek.muted)
            Text("\(count)").font(.ui(.subheadline).monospacedDigit()).foregroundStyle(Trek.muted.opacity(0.7))
            Spacer()
        }
        .padding(.top, 14)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}

/// A section's title, how many it holds, and its fold chevron.
private struct SectionHeader: View {
    var title: String
    var count: Int
    var folded: Bool
    var toggle: () -> Void

    var body: some View {
        Button(action: toggle) {
            HStack(spacing: 7) {
                Text(title).font(.ui(.subheadline).weight(.semibold)).foregroundStyle(Trek.muted)
                Text("\(count)").font(.ui(.subheadline).monospacedDigit()).foregroundStyle(Trek.muted.opacity(0.7))
                    .contentTransition(.numericText(value: Double(count)))
                Spacer()
                FoldChevron(folded: folded)
            }
            .padding(.horizontal, 4)
            .padding(.top, 10)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .modifier(HeaderGround())
        .accessibilityLabel("\(title), \(count)")
        .accessibilityHint(folded ? "Shows them" : "Folds them away")
    }
}

/// A project's header, as the Mac's sidebar draws it: its badge and name, what's new in it, how
/// many, and the fold chevron. One for a name, whichever machines it's on (`groupKey`).
private struct ProjectHeader: View {
    var group: ProjectGroup
    var folded: Bool
    /// Starts a thread in it.
    var new: (() -> Void)?
    var toggle: () -> Void

    var body: some View {
        HStack(spacing: 0) {
            fold
            if let new {
                Button(action: new) {
                    Image(systemName: "plus")
                        .font(.system(size: 14, weight: .medium))
                        .foregroundStyle(Trek.muted)
                        // A finger's width and height; the header is no taller for it.
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .padding(.vertical, -10)
                .padding(.top, 12)
                .padding(.trailing, -12)
                .accessibilityLabel("New thread in \(group.name)")
            }
        }
        .modifier(HeaderGround())
    }

    private var fold: some View {
        Button(action: toggle) {
            HStack(spacing: 8) {
                if let p = group.project {
                    ProjectBadge(project: p, size: 18)
                } else {
                    Image(symbol: TrekSymbol.threads)
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(Trek.muted)
                        .frame(width: 22, height: 18)
                        .background(Trek.foreground.opacity(0.08), in: SoftCorners(.small))
                }
                Text(group.name)
                    .font(.ui(.subheadline).weight(.semibold))
                    .foregroundStyle(Trek.foreground.opacity(0.88))
                    .lineLimit(1)
                if group.unread > 0 {
                    Text("\(group.unread) new").foregroundStyle(Trek.done)
                }
                Spacer(minLength: 4)
                Text("\(group.count)").foregroundStyle(Trek.muted.opacity(0.7))
                FoldChevron(folded: folded)
            }
            .font(.ui(.footnote).weight(.medium).monospacedDigit())
            .padding(.horizontal, 4)
            .padding(.top, 14)
            .padding(.bottom, 2)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityHint(folded ? "Shows its threads" : "Folds its threads away")
    }
}

/// A section header held at the top of the list stands on the list's own ground, edge to edge,
/// so the rows passing under it don't show through its words. The ground reaches up over the
/// room the list leaves above a header, so one held at the top meets the bar's solid ground
/// with no strip between where a row scrolling away still showed, faded (`TopBarFade`).
private struct HeaderGround: ViewModifier {
    func body(content: Content) -> some View {
        content.background {
            // Over art across the list, the ground is that art, in its place on the screen and
            // under the same scrim: a plain band would cut across the picture.
            Trek.background
                .overlay { ArtBackdrop(surface: .threadList, fullOnly: true) }
                .clipped()
                .padding(.horizontal, -24)
                .padding(.top, -12)
                .padding(.bottom, -4)
                .allowsHitTesting(false)
        }
    }
}

/// Inside Settled: the project the threads under it are in.
private struct SettledProjectLabel: View {
    var group: ProjectGroup

    var body: some View {
        HStack(spacing: 7) {
            if let p = group.project, !p.isNone { ProjectBadge(project: p, size: 15) }
            Text(group.name).font(.ui(.footnote).weight(.semibold)).foregroundStyle(Trek.muted)
            Text("\(group.count)").font(.ui(.footnote).monospacedDigit()).foregroundStyle(Trek.muted.opacity(0.7))
        }
        .accessibilityElement(children: .combine)
    }
}

private struct FoldChevron: View {
    var folded: Bool

    var body: some View {
        Image(systemName: "chevron.down")
            .font(.ui(.footnote).weight(.semibold))
            .foregroundStyle(Trek.muted.opacity(0.8))
            .rotationEffect(.degrees(folded ? -90 : 0))
    }
}

/// How a row's thread stands, said once: the mark in its state column and, for a thread with
/// something to say, the words its second line opens with, in the state's colour (the Mac's
/// sidebar's one state column). A quiet thread has no words and is one line.
struct RowState {
    enum Mark: Equatable {
        /// At work: the neutral beacon, breathing.
        case beacon
        /// Asked, interrupted, background work, finished and unread.
        case dot
        /// Failed: a ring.
        case ring
        case pin
        case snoozed
        case none
    }

    var mark: Mark
    var color: Color
    /// The dot's colour when it isn't the words' (plain ember for what needs you).
    var dot: Color? = nil
    /// "Approval", "Working", "Running"…; nil for a quiet thread.
    var words: String?
    /// What VoiceOver says for a mark with no words beside it ("Unread", "Pinned").
    var spoken: String?

    /// Whether it has something to say: two lines.
    var says: Bool { words != nil }

    static func of(_ t: ThreadSummary) -> RowState {
        if t.runState == .working, t.needs == nil {
            return RowState(mark: .beacon, color: Trek.working, words: "Working")
        }
        // Asked (approval, question, plan, paused at a limit), failed, interrupted.
        if let look = StatusLook.of(t) {
            return RowState(mark: look.ring ? .ring : .dot, color: look.color, dot: look.mark, words: look.label)
        }
        // Its turn is over, but it waits on what it started (the Mac's "Waiting").
        if t.waitsInBackground {
            return RowState(mark: .beacon, color: Trek.working, words: "Waiting")
        }
        if t.runsInBackground {
            return RowState(mark: .dot, color: Trek.working, words: "Running")
        }
        if t.section == .snoozed { return RowState(mark: .snoozed, color: Trek.muted, spoken: "Snoozed") }
        if t.unseen { return RowState(mark: .dot, color: Trek.done, spoken: "Unread") }
        if t.section == .pinned { return RowState(mark: .pin, color: Trek.muted, spoken: "Pinned") }
        return RowState(mark: .none, color: Trek.muted)
    }
}

/// A row's state column (20 pt): where every row starts, so how each thread stands reads down one
/// edge of the list. Empty for a quiet thread.
struct StateColumn: View {
    var state: RowState
    static let width: CGFloat = 20

    var body: some View {
        Group {
            switch state.mark {
            case .beacon: BeaconDot(color: state.color, pulses: true, size: 8)
            case .dot: Circle().fill(state.dot ?? state.color).frame(width: 8, height: 8)
            case .ring: FailedRing(color: state.dot ?? state.color, size: 8)
            case .pin:
                Image(symbol: TrekSymbol.pin, label: state.spoken ?? "").font(.system(size: 10, weight: .semibold)).foregroundStyle(Trek.muted.opacity(0.8))
            case .snoozed:
                Image(symbol: TrekSymbol.snooze, label: state.spoken ?? "").font(.system(size: 11, weight: .medium)).foregroundStyle(Trek.muted)
            case .none: Color.clear.frame(width: 8, height: 8)
            }
        }
        .frame(width: Self.width)
        .accessibilityHidden(state.spoken == nil)
        .accessibilityLabel(state.spoken ?? "")
    }
}

/// A thread's row. Its state column, then: a quiet thread is one line, its title and how long
/// ago (with two machines, which one, by its mark); a thread with something to say is two, its
/// title with its agent's logo at the end, then where it stands in its state's colour, why, its
/// project and its machine, muted, the reason giving way first.
struct ThreadRow: View {
    var thread: ThreadSummary
    /// Its project's name on the second line (its badge on a quiet line): left out under the
    /// project's own header.
    var showsProject = true
    /// Which machine it's on, when several are paired and the list shows them all, and what that
    /// machine is.
    var host: String? = nil
    var hostKind: MachineKind = .unknown
    /// A message typed here was left unsent: a pencil after its title.
    var unsent = false
    @Environment(\.compactRows) private var compact
    @Environment(\.dynamicTypeSize) private var typeSize

    /// Where a row's title starts, from its leading edge: past the state column.
    static let titleInset: CGFloat = StateColumn.width + 10

    private var state: RowState { RowState.of(thread) }

    /// Read, idle, nothing to say: its title steps back.
    private var recedes: Bool { !state.says && !thread.unseen }

    var body: some View {
        if typeSize.isAccessibilitySize { accessibleBody } else if compact { compactBody } else if state.says { twoLines } else { oneLine }
    }

    private var title: some View {
        HStack(alignment: .center, spacing: 6) {
            Text(thread.title)
                .scaledFont(17, weight: thread.unseen ? .semibold : .regular)
                .foregroundStyle(recedes ? Trek.foreground.opacity(0.72) : Trek.foreground)
            if unsent {
                Image(symbol: TrekSymbol.edit, label: "Message not sent")
                    .font(.system(size: 12))
                    .foregroundStyle(Trek.muted)
                    .fixedSize()
            }
        }
    }

    /// Something to say: the title (and its agent), then the state's words, why, and where.
    private var twoLines: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(alignment: .center, spacing: 10) {
                StateColumn(state: state)
                title.lineLimit(1)
                Spacer(minLength: 4)
                SubAgentsPill(agents: thread.runningSubAgents)
                AgentGlyph(thread.agent, size: 18)
            }
            standing
                .font(.ui(.subheadline))
                .lineLimit(1)
                .padding(.leading, Self.titleInset)
                .transaction { $0.animation = nil }
        }
        .accessibilityElement(children: .combine)
    }

    /// Quiet: the title, then how long ago (and, with two machines, which).
    private var oneLine: some View {
        HStack(alignment: .center, spacing: 10) {
            StateColumn(state: state)
            title.lineLimit(1)
            Spacer(minLength: 4)
            HStack(spacing: 6) {
                if showsProject, let p = thread.project, !p.isNone {
                    ProjectBadge(project: p, size: 15)
                }
                if let host { MachineMark(kind: hostKind, size: 10).accessibilityLabel("On \(host)") }
                Text(when)
                    .font(.ui(.subheadline).monospacedDigit())
                    .foregroundStyle(Trek.muted.opacity(0.8))
            }
            .fixedSize()
        }
        .accessibilityElement(children: .combine)
    }

    /// The setting for one line a row: the state column, the title, the state's words or the time.
    private var compactBody: some View {
        HStack(alignment: .center, spacing: 10) {
            StateColumn(state: state)
            if showsProject, let p = thread.project, !p.isNone { ProjectBadge(project: p, size: 15) }
            title.lineLimit(1)
            Spacer(minLength: 4)
            SubAgentsPill(agents: thread.runningSubAgents)
            if let words = state.words {
                Group {
                    if state.mark == .beacon, thread.runState == .working, let since = thread.workingSince {
                        Ticking(since: since) { "\(words) \($0)" }
                    } else {
                        Text(words)
                    }
                }
                .font(.ui(.footnote).weight(.medium))
                .foregroundStyle(state.color)
                .fixedSize()
            } else {
                if let host { MachineMark(kind: hostKind, size: 10).accessibilityLabel("On \(host)") }
                Text(when).font(.ui(.subheadline).monospacedDigit()).foregroundStyle(Trek.muted.opacity(0.8)).fixedSize()
            }
        }
        .accessibilityElement(children: .combine)
    }

    /// At the accessibility sizes, a line for each: beside the status, the title was squeezed down
    /// to nothing.
    private var accessibleBody: some View {
        HStack(alignment: .top, spacing: 10) {
            StateColumn(state: state)
                .padding(.top, 8)
            VStack(alignment: .leading, spacing: 4) {
                title.lineLimit(3)
                WordFlow(spacing: 8, lineSpacing: 4) {
                    if state.says { standingWords.foregroundStyle(state.color) }
                    SubAgentsPill(agents: thread.runningSubAgents)
                    if !state.says { Text(when).foregroundStyle(Trek.muted) }
                }
                .font(.ui(.subheadline))
                if let reason {
                    Text(reason).font(.ui(.subheadline)).foregroundStyle(Trek.muted).lineLimit(2)
                        .transaction { $0.animation = nil }
                }
                if showsProject, let p = thread.project {
                    HStack(spacing: 6) {
                        if !p.isNone { ProjectBadge(project: p, size: 16) }
                        Text(p.name).font(.ui(.subheadline)).foregroundStyle(Trek.muted).lineLimit(1)
                    }
                }
                if let host { MachineTag(name: host, kind: hostKind, compact: true) }
            }
        }
        .accessibilityElement(children: .combine)
    }

    /// The second line: the state's words (and its clock), why, then the project and machine.
    /// The reason gives way first; the project and machine stay whole as long as they can.
    private var standing: some View {
        StandingLayout {
            standingWords
                .fontWeight(.medium)
                .foregroundStyle(state.color)
            Group {
                if let reason {
                    reasonText(reason).foregroundStyle(Trek.muted)
                } else {
                    Color.clear.frame(width: 0, height: 0)
                }
            }
            .clipped()
            Text(context.map { " · " + $0 } ?? "")
                .foregroundStyle(Trek.muted)
        }
    }

    /// Why, after a dot: a command still running in the background in code's face.
    private func reasonText(_ reason: String) -> Text {
        state.words == "Running" ? Text(" · ") + Text(reason).font(.code(.footnote)) : Text(" · " + reason)
    }

    /// "Working 3m 05s" and "Running 1h 2m" (ticking), "Approval", "Waiting"…
    @ViewBuilder
    private var standingWords: some View {
        let words = state.words ?? ""
        if state.mark == .beacon, thread.runState == .working, let since = thread.workingSince {
            Ticking(since: since) { "\(words) \($0)" }
        } else if words == "Running", let since = thread.backgroundWork.compactMap(\.since).min() {
            Ticking(since: since) { "\(words) \($0)" }
        } else {
            Text(words)
        }
    }

    /// Why it stands so: what it asks or why it failed, what it's doing or runs, when it wakes.
    private var reason: String? {
        if let needs = thread.needs { return needs.text.replacingOccurrences(of: "`", with: "") }
        if state.words == "Running", let first = thread.backgroundWork.first {
            // What it runs: the first command, and how many more.
            let more = thread.backgroundWork.count - 1
            return BackgroundLine.oneLine(first.title) + (more > 0 ? " +\(more)" : "")
        }
        if thread.cutShort != nil, thread.runState != .working { return "Cut short when Trek closed" }
        if thread.runState == .working, let activity = thread.activity, !activity.isEmpty {
            return activity.replacingOccurrences(of: "`", with: "")
        }
        if thread.section == .snoozed, let until = SnoozeWords.until(thread.snoozedUntil) { return until }
        return nil
    }

    /// Where it is: its project (unless under the project's header) and, with two machines, which.
    private var context: String? {
        let parts = [showsProject ? thread.project?.name : nil, host.map(MachineTag.short)].compactMap { $0 }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    /// How long ago, or when a snoozed thread wakes ("Sat 9:00 AM": the moon beside it says
    /// until, and the title keeps the room).
    private var when: String {
        if thread.section == .snoozed, let until = SnoozeWords.until(thread.snoozedUntil) {
            return until.hasPrefix("Until ") ? String(until.dropFirst(6)) : until
        }
        return When.short(thread.updatedAt)
    }
}

/// A row's second line, in three parts: the state's words, why, and where (project, machine).
/// The words and where keep their width; why takes what's left, cut short, and is left out when
/// that's less than `leastReason` (a dot and an ellipsis said nothing: "Working 1m 13s ·… · trek").
struct StandingLayout: Layout {
    var leastReason: CGFloat = 56

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let ideal = subviews.map { $0.sizeThatFits(.unspecified) }
        let total = ideal.reduce(0) { $0 + $1.width }
        return CGSize(width: min(proposal.width ?? total, total), height: ideal.map(\.height).max() ?? 0)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let widths = Self.widths(available: bounds.width, ideal: subviews.map { $0.sizeThatFits(.unspecified).width },
                                 leastReason: leastReason)
        var x = bounds.minX
        for (i, view) in subviews.enumerated() {
            let w = i < widths.count ? widths[i] : 0
            // What it takes of `w`: a reason cut short ends at its ellipsis, and where follows it.
            let size = view.sizeThatFits(ProposedViewSize(width: w, height: nil))
            view.place(at: CGPoint(x: x, y: bounds.midY - size.height / 2), proposal: ProposedViewSize(width: w, height: size.height))
            x += min(w, size.width)
        }
    }

    /// Each part's width in `available`, from their ideal widths (words, why, where): the words
    /// whole, then where, then why in what's left, or none of it under `leastReason`.
    static func widths(available: CGFloat, ideal: [CGFloat], leastReason: CGFloat) -> [CGFloat] {
        guard ideal.count == 3 else { return ideal }
        let words = min(ideal[0], available)
        let place = min(ideal[2], max(0, available - words))
        let left = max(0, available - words - place)
        let reason = ideal[1] <= left ? ideal[1] : (left >= leastReason ? left : 0)
        return [words, reason, place]
    }
}

/// Text that ticks every second with how long since `since` (ms): "Working 3m 05s".
private struct Ticking: View {
    var since: Int64
    var words: (String) -> String

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { ctx in
            Text(words(When.duration(max(0, Int(ctx.date.timeIntervalSince1970 - Double(since) / 1000)))))
                .monospacedDigit()
        }
    }
}

/// A command a thread left running, as its row and the strip above the composer name it.
enum BackgroundLine {
    /// A command's first line, its runs of spaces closed up.
    static func oneLine(_ title: String) -> String {
        let first = title.split(separator: "\n", omittingEmptySubsequences: true).first.map(String.init) ?? title
        return first.split(separator: " ", omittingEmptySubsequences: true).joined(separator: " ")
    }
}

/// The sub-agents at work for a thread: their agents' logos, overlapping (three at most), and how
/// many there are. A label with no ground of its own.
struct SubAgentsPill: View {
    var agents: [SubAgent]
    var size: CGFloat = 15

    var body: some View {
        if !agents.isEmpty {
            let logos = AtWorkLabel.byAgent(agents).prefix(3)
            HStack(spacing: 4) {
                HStack(spacing: -size * 0.3) {
                    ForEach(Array(logos.enumerated()), id: \.offset) { _, entry in
                        AgentGlyph(entry.agent, size: size)
                            .padding(1)
                            .background(Trek.background, in: RoundedRectangle(cornerRadius: Trek.corner(size * 0.3)))
                    }
                }
                Text("\(agents.count)")
                    .font(.ui(.footnote).weight(.semibold).monospacedDigit())
                    .foregroundStyle(Trek.working)
            }
            .fixedSize()
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("\(agents.count) sub-agent\(agents.count == 1 ? "" : "s") at work")
        }
    }
}

/// What the connection is doing, above the list ("Looking for … on this Wi-Fi…", "This Wi-Fi
/// may not let devices see each other. Trying Tailscale…"), with the cached threads still shown
/// below it. While it waits to retry, "Try now" (or a tap on it) looks for the Mac at once.
struct ConnectionBanner: View {
    var state: ConnectionState
    /// The words; the state's own when nil.
    var detail: String? = nil
    var host: String?
    var retry: (() -> Void)? = nil
    /// Offered beside Try now when another of the user's computers can wake it.
    var wake: (() -> Void)? = nil
    /// Offered when the Mac refused this iPhone (revoked, or a code that didn't work).
    var pairAgain: (() -> Void)? = nil
    /// The words say to turn something on in iOS Settings (Local Network): Open Settings, as
    /// trying again won't help until it's on (coming back to the app tries again by itself).
    var opensSettings = false
    /// The Mac answered, and won't let this iPhone in until its owner says so there.
    var notLetIn = false
    /// Under a thread's title, over its conversation: glass. In a list it's one of its cards.
    var floats = false
    @Environment(\.openURL) private var openURL
    @Environment(\.dynamicTypeSize) private var typeSize

    private var waiting: Bool { if case .offline = state { true } else { false } }
    /// The Mac won't have this iPhone as it is: forgotten, or its certificate changed.
    private var refused: Bool {
        switch state {
        case .unauthorized, .identityChanged: true
        default: false
        }
    }

    var body: some View {
        Group {
            if wake != nil, waiting, !opensSettings {
                // Two buttons: under the words where the three don't fit on one line.
                ViewThatFits(in: .horizontal) {
                    beside
                    over
                }
            } else if typeSize.isAccessibilitySize {
                // At the largest sizes the button goes under the words, which then keep their width.
                over
            } else {
                beside
            }
        }
        .padding(12)
        .contentShape(Rectangle())
        .onTapGesture { if waiting { retry?() } }
        .modifier(BannerGround(floats: floats))
        .accessibilityElement(children: .combine)
    }

    private var beside: some View {
        HStack(spacing: 10) {
            mark
            words
            Spacer()
            HStack(spacing: 8) { buttons }
        }
    }

    private var over: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            mark
            VStack(alignment: .leading, spacing: 10) {
                words
                // At the largest sizes one over the other.
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 8) { buttons }
                    VStack(alignment: .leading, spacing: 8) { buttons }
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    @ViewBuilder private var mark: some View {
        if state == .connecting {
            ProgressView().controlSize(.small)
        } else {
            Image(symbol: notLetIn ? TrekSymbol.alert : "wifi.exclamationmark").foregroundStyle(Trek.caution)
        }
    }

    private var words: some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(host ?? "Your Mac").font(.ui(.subheadline).weight(.semibold))
            // Changes in place: a cross-fade drew the old words and the new ones over each
            // other (seen on iOS 27.2, the row resizing under it), and they change often.
            Text(detail ?? state.label).font(.ui(.footnote)).foregroundStyle(Trek.muted)
                .fixedSize(horizontal: false, vertical: true)
                .contentTransition(.identity)
                .transaction { $0.animation = nil }
        }
    }

    @ViewBuilder private var buttons: some View {
        if refused, let pairAgain {
            button("Pair again", pairAgain)
        } else if waiting, opensSettings, let url = URL(string: UIApplication.openSettingsURLString) {
            button("Open Settings") { openURL(url) }
        } else if waiting, let retry {
            if let wake { button("Wake", wake) }
            button("Try now", retry)
        }
    }

    /// Its label stays on one line, whole.
    private func button(_ label: String, _ action: @escaping () -> Void) -> some View {
        Button(action: action) { Text(label).lineLimit(1).fixedSize() }
            .font(.ui(.subheadline).weight(.semibold))
            .buttonStyle(.content)
    }
}

private struct BannerGround: ViewModifier {
    var floats: Bool
    func body(content: Content) -> some View {
        if floats { content.glassPanel() } else { content.contentCard() }
    }
}

/// The Mac answered with a certificate other than the pinned one. Nothing reconnects until the
/// user pairs again: that's the only way a new certificate becomes trusted.
struct IdentityChangedCard: View {
    var host: String?
    var expected: String
    var seen: String?
    var pairAgain: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Label {
                Text("This Mac's identity changed").font(.ui(.headline))
            } icon: {
                Image(systemName: "exclamationmark.shield.fill").foregroundStyle(Trek.failed)
            }
            Text("\(host ?? "Your Mac") answered with a different certificate than the one this \(ThisDevice.noun) paired with. Trek may have been reinstalled on it, or something else on the network is posing as it. Trek won't connect until you pair again.")
                .font(.ui(.subheadline))
                .foregroundStyle(Trek.foreground.opacity(0.85))
                .fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 14) {
                LabeledContent("Paired") { Text(expected).font(.code(.footnote)) }
                if let seen { LabeledContent("Now") { Text(seen).font(.code(.footnote)).foregroundStyle(Trek.failed) } }
            }
            .labeledContentStyle(FingerprintLabelStyle())
            Button(action: pairAgain) {
                Text("Pair again").fontWeight(.semibold).foregroundStyle(Trek.background).frame(maxWidth: .infinity)
            }
            .buttonStyle(.contentProminent)
            .tint(Trek.foreground)
            .controlSize(.large)
            .padding(.top, 2)
        }
        .padding(16)
        .background(Trek.failed.opacity(0.08), in: RoundedRectangle(cornerRadius: Trek.corner(.panel), style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Trek.corner(.panel), style: .continuous).strokeBorder(Trek.failed.opacity(0.4), lineWidth: 1))
    }
}

private struct FingerprintLabelStyle: LabeledContentStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 6) {
            configuration.label.foregroundStyle(Trek.muted)
            configuration.content
        }
        .font(.ui(.footnote))
    }
}

/// The head of the thread list, one row of it: the title, the machine chips (with more than one
/// machine), the update card and a banner for each machine that can't be reached. They stack,
/// each in its own room, and scroll together; the bar's small title takes over once the title
/// has gone under it (see `TopBarFade`).
struct ThreadsHeader: View {
    @Environment(AppModel.self) private var model
    @Binding var picked: String?
    /// The big "Threads": not in an iPad's sidebar, whose places come first (as the Mac's has).
    var titled = true
    /// The machine chips: not in an iPad's sidebar, where the filter menu picks the machine.
    var chips = true
    var update: AppUpdate.Available?
    /// The machines to say can't be reached, each under its own name.
    var unreachable: [HostLink] = []

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if titled {
                ScreenTitle(title: "Threads")
                    .padding(.leading, 20)
                    .padding(.trailing, 16)
                    .padding(.bottom, 6)
            }
            if chips, model.links.count > 1 {
                // Each is 44 to the finger, 6 pt above and below what it shows; the bar's own
                // room is that much less. Its words stand on the list's text edge.
                MachineFilterBar(picked: $picked)
                    .padding(.horizontal, 8)
                    .padding(.top, -4)
            }
            if let update {
                UpdateCard(update: update)
                    .padding(.horizontal, 16)
                    .padding(.top, 4)
                    .padding(.bottom, 8)
                    // Fades where it stands: sliding up, it passed over the title and the chips.
                    .transition(.asymmetric(insertion: .opacity,
                                            removal: .opacity.animation(.easeOut(duration: 0.12))))
            }
            ForEach(unreachable) { link in
                Group {
                    if case .identityChanged(let expected, let seen) = link.connection {
                        IdentityChangedCard(host: link.name, expected: expected, seen: seen) { model.pairAgain(link) }
                    } else {
                        ConnectionBanner(state: link.bannerState, detail: link.bannerWords,
                                         host: link.name,
                                         retry: { model.retryNow(link) }, wake: model.wakeAction(link), pairAgain: { model.pairAgain(link) },
                                         opensSettings: link.bannerOpensSettings, notLetIn: link.notLetIn)
                    }
                }
                .padding(.horizontal, 16)
                .padding(.top, 4)
                .padding(.bottom, 8)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .animation(.snappy, value: update?.version)
    }
}

/// Which machines' threads the list shows: all, or one, each by its platform's mark and its
/// name, so a Mac's threads and a PC's read apart. Words; the one picked has the firm ground.
private struct MachineFilterBar: View {
    @Binding var picked: String?
    @Environment(AppModel.self) private var model
    private static let height: CGFloat = 32

    var body: some View {
        // Wrapping rather than scrolling sideways: on iOS 27.2 a scroll view at the head of the
        // list was taken for the list's own, and the bar's large title stopped following the list.
        WordFlow(spacing: 4, lineSpacing: 0) {
            Button {
                withAnimation(.snappy(duration: 0.2)) { picked = nil }
            } label: {
                Text("All")
                    .font(.ui(.subheadline).weight(.medium))
                    .foregroundStyle(picked == nil ? Trek.foreground : Trek.muted)
            }
            .buttonStyle(QuietButton(on: picked == nil, height: Self.height, overhangs: false))
            .accessibilityAddTraits(picked == nil ? .isSelected : [])
            ForEach(model.links) { link in
                Button {
                    withAnimation(.snappy(duration: 0.2)) { picked = picked == link.id ? nil : link.id }
                } label: {
                    // Its short name: every machine of one person begins with the same "Alex's".
                    HStack(spacing: 5) {
                        MachineMark(kind: link.kind, size: 12)
                        Text(MachineTag.short(link.name)).lineLimit(1)
                        // Out of reach: said beside its name.
                        if link.connection != .connected {
                            Circle().fill(Trek.failed).frame(width: 7, height: 7)
                        }
                    }
                    .font(.ui(.subheadline).weight(.medium))
                    .foregroundStyle(picked == link.id ? Trek.foreground : Trek.muted)
                }
                .buttonStyle(QuietButton(on: picked == link.id, height: Self.height, overhangs: false))
                .accessibilityLabel("\(link.name)\(link.kind.word.map { ", \($0)" } ?? "")\(link.connection != .connected ? ", not connected" : "")")
                .accessibilityAddTraits(picked == link.id ? .isSelected : [])
            }
        }
    }
}

/// The places above an iPad sidebar's threads, as the Mac's sidebar has them: Basecamp (⌘1), Notes
/// (⌘2), Study (⌘3), Bots (⌘4), the pull requests and Search (⌘F), each opening beside the list. The one open wears the picked row's ground.
private struct PlaceRows: View {
    var current: MainTab
    /// Basecamp is a computer's: there with one paired.
    var hasComputer: Bool
    /// How many pull requests need the person, while another place is open. Nil: the computer
    /// doesn't list them, and they have no row.
    var pulls: Int?
    /// How many of Basecamp's rows need the person, while another place is open (`Basecamp.beside`).
    var waiting: Int
    var open: (MainTab) -> Void

    var body: some View {
        VStack(spacing: 0) {
            if hasComputer {
                row(.basecamp, "Basecamp", TrekSymbol.basecamp, count: waiting)
                    .keyboardShortcut("1", modifiers: .command)
            }
            row(.notes, "Notes", TrekSymbol.notes)
                .keyboardShortcut("2", modifiers: .command)
            // A computer's, as on the Mac's sidebar; with none serving them, their pages say how
            // to get them (pair one, or update Trek on it). Connections are in Settings.
            row(.study, StudySessions.title, StudySessions.symbol)
                .keyboardShortcut("3", modifiers: .command)
            row(.bots, IntegrationKind.bots.title, IntegrationKind.bots.symbol)
                .keyboardShortcut("4", modifiers: .command)
            if let pulls {
                row(.pulls, "Pull requests", TrekSymbol.pullRequest, count: pulls)
            }
            row(.search, "Search", TrekSymbol.search)
                .keyboardShortcut("f", modifiers: .command)
        }
    }

    private func row(_ p: MainTab, _ title: String, _ symbol: String, count: Int = 0) -> some View {
        Button { open(p) } label: {
            HStack(spacing: 12) {
                Image(symbol: symbol)
                    .font(.system(size: 16, weight: .regular))
                    .foregroundStyle(current == p ? Trek.foreground : Trek.muted)
                    .frame(width: 24)
                Text(title)
                    .font(.ui(.body).weight(current == p ? .semibold : .regular))
                    .foregroundStyle(Trek.foreground)
                Spacer(minLength: 8)
                if count > 0 {
                    Text("\(count)").font(.ui(.footnote).monospacedDigit()).foregroundStyle(Trek.muted)
                }
            }
            .padding(.horizontal, 20)
            .frame(minHeight: 44)
            .background(PickedGround(picked: current == p))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(current == p ? .isSelected : [])
    }
}

/// Reports the list's head where it is the first row (`reportsListHead`); an iPad's sidebar has
/// its places above it, which report instead.
private struct ReportsListHead: ViewModifier {
    @Binding var head: ListHead
    var on: Bool

    func body(content: Content) -> some View {
        if on { content.reportsListHead($head) } else { content }
    }
}

/// The list with nothing in it and no computer paired: start a thread on this device (the "New
/// thread" button) or choose what runs it, pair with Trek on a Mac, or look around the demo.
private struct FirstLaunchEmpty: View {
    @Environment(AppModel.self) private var model
    @State private var scanning = false
    @State private var choosing = false

    var body: some View {
        VStack(spacing: 14) {
            Image(symbol: TrekSymbol.threads)
                .font(.system(size: 44, weight: .regular))
                .foregroundStyle(Trek.muted)
                .padding(.bottom, 4)
            Text("No threads yet")
                .font(.ui(.title3).weight(.semibold))
                .foregroundStyle(Trek.foreground)
            Text("Start one here: it runs on this \(ThisDevice.noun). Or pair with Trek on your Mac to see its agents’ threads.")
                .font(.ui(.subheadline))
                .foregroundStyle(Trek.muted)
                .multilineTextAlignment(.center)
            // The pairing screen's two buttons, in its styles.
            Button {
                scanning = true
            } label: {
                Label("Pair with your Mac", systemImage: "qrcode.viewfinder")
                    .font(.ui(.body).weight(.semibold))
                    .foregroundStyle(Trek.background)
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.contentProminent)
            .tint(Trek.foreground)
            .controlSize(.extraLarge)
            .padding(.top, 10)
            Button {
                choosing = true
            } label: {
                Text("Set up this \(ThisDevice.noun)").frame(maxWidth: .infinity)
            }
            .buttonStyle(.content)
            .controlSize(.extraLarge)
            .accessibilityIdentifier("set-up-this-device")
            Button {
                model.startDemo()
            } label: {
                Text("Explore the demo").frame(maxWidth: .infinity)
            }
            .buttonStyle(.content)
            .controlSize(.extraLarge)
        }
        .frame(maxWidth: 420)
        .frame(maxWidth: .infinity)
        .padding(.horizontal, 24)
        .padding(.vertical, 48)
        .sheet(isPresented: $choosing) {
            NavigationStack {
                PhoneModelsView()
                    .toolbar {
                        ToolbarItem(placement: .confirmationAction) { Button("Done") { choosing = false } }.plainInBar()
                    }
            }
        }
        .sheet(isPresented: $scanning) {
            ScannerSheet { link in
                scanning = false
                // Same confirmation as a deep link: name, address and fingerprint first.
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { model.offer(link) }
            }
        }
    }
}

/// Says when UIKit has finished showing (or hiding) the controller this view sits in: its
/// `viewDidAppear` and `viewDidDisappear`, which come after SwiftUI's `onAppear` and, on a tab
/// switch, after the switch has settled.
struct AppearanceProbe: UIViewControllerRepresentable {
    var changed: (Bool) -> Void

    func makeUIViewController(context: Context) -> Probe { Probe() }

    func updateUIViewController(_ probe: Probe, context: Context) {
        probe.changed = changed
    }

    final class Probe: UIViewController {
        var changed: ((Bool) -> Void)?

        override func loadView() {
            view = UIView()
            view.isUserInteractionEnabled = false
            view.isAccessibilityElement = false
        }

        override func viewDidAppear(_ animated: Bool) {
            super.viewDidAppear(animated)
            changed?(true)
        }

        override func viewDidDisappear(_ animated: Bool) {
            super.viewDidDisappear(animated)
            changed?(false)
        }
    }
}
