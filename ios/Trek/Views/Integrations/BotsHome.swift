import SwiftUI

/// Whether Bots stands as a list beside a chat, and what that asks of an iPad's sidebar.
///
/// Decided from the window's width, which nothing here changes. The pane's own width can't
/// decide it: side by side puts the sidebar away, which widens the pane, and going back narrows
/// it again, so a rule read off the pane answers to its own effect.
nonisolated struct BotsRoom: Equatable {
    enum Step: Equatable { case putAway, bringBack }

    /// The list's column beside a chat, and the least pane that holds both.
    static let listWidth: CGFloat = 340
    static let twoColumns: CGFloat = 640

    /// `whole`: the window. `sidebar`: the room its sidebar takes while shown. `picks`: the
    /// chats to pick from. The pane beside the shown sidebar must hold a list and a chat; the
    /// sidebar's room, which side by side then takes as well, is only what it gains.
    static func sideBySide(whole: CGFloat, sidebar: CGFloat, picks: Int) -> Bool {
        picks > 1 && whole - sidebar >= twoColumns
    }

    /// Side by side is on.
    private(set) var on = false

    /// What the page found, when it came up and at each change. A page that comes up without
    /// side by side has nothing to give back: only one that had it brings the sidebar back.
    mutating func found(sideBySide now: Bool) -> Step? {
        guard now != on else { return nil }
        on = now
        return now ? .putAway : .bringBack
    }
}

/// Whose chat is open on the Bots page, kept apart for its two forms: pushed over the list (one
/// column), or standing beside it (side by side).
///
/// They were one value once, which the list's stack was bound to. The pick made as side by side
/// began was then a push onto that stack in the very pass that took the stack down, and on a
/// busy iPad the stack stayed up with the chat pushed, in place of the two columns. So what
/// the stack is bound to (`pushed`) changes only while the stack is the page.
nonisolated struct BotsOpen: Equatable {
    /// Pushed over the list: what the list's stack is bound to.
    var pushed: String?
    /// Standing beside the list.
    private(set) var beside: String?

    /// A chat was asked for: a row was tapped, or a bot was made.
    mutating func pick(_ id: String, sideBySide: Bool) {
        if sideBySide {
            beside = id
            // The stack is long gone: what it showed last isn't what comes back with it.
            pushed = nil
        } else {
            pushed = id
            // It is the one to stand beside the list next, not the chat that stood there last:
            // also after the list was gone back to, when nothing is pushed any more.
            beside = id
        }
    }

    /// Side by side begins, or its bots changed. The chat beside the list is a pick that stays
    /// (the list is sorted again as bots ask and finish, and the chat must not change under
    /// what is being written in it): the one picked, or the one that was pushed, while the
    /// computer still `has` it; else `first`, who needs the user most. `pushed` is left as it is.
    mutating func settle(first: String?, has: (String) -> Bool) {
        if let id = beside ?? pushed, has(id) { beside = id } else { beside = first }
    }

    /// One column again, with `picks` chats to pick from: the chat that stood beside the list is
    /// pushed over it. One chat is the screen itself, with nothing pushed.
    mutating func narrowed(picks: Int) {
        pushed = picks > 1 ? beside : nil
    }
}

/// Bots on a computer that serves them as chats: who needs you first, each with what it's doing
/// or said last, and a tap opens its chat. With one bot the screen is that bot's chat; with none
/// it says what a bot is and how to make one. Beside an iPad's sidebar (`beside`), in a pane wide
/// enough, the list and the picked bot's chat stand side by side.
struct BotsHome: View {
    var link: HostLink
    /// The whole pane beside an iPad's sidebar, with no stack around it: it brings its own.
    var beside = false
    @Environment(AppModel.self) private var model
    @Environment(\.sidebar) private var sidebar
    /// The bot whose chat is open: pushed, or the one picked beside the list.
    @State private var opened = BotsOpen()
    /// `-TrekBot <id>` in an iPad's pane, until the bots are known: then it is pushed or picked.
    @State private var asked = Launch.bot
    /// The bot whose page is up, from a row's menu.
    @State private var paging: Opened?
    @State private var adding: Adding?
    @State private var museOpen = false
    @State private var removing: BotRow?
    /// The pane's width, for the chat's bar to set itself in.
    @State private var width: CGFloat = 0
    /// Side by side, and the sidebar's room it took.
    @State private var room = BotsRoom()

    struct Opened: Hashable, Identifiable {
        var id: String
    }

    /// Making a bot of Trek's own, or adding one that lives elsewhere already.
    enum Adding: Hashable, Identifiable {
        case new, elsewhere
        var id: Self { self }
    }

    /// `-TrekBotShows new` opened New bot, once.
    private static var shown = false
    static let listWidth = BotsRoom.listWidth
    /// Muse's place among the picks: no bot has this id.
    private static let museID = "\u{0}muse"

    /// The computer's bots, as every screen that shows one reads them.
    private var feed: BotsFeed { model.botsFeed(on: link) }

    /// The list and a chat side by side: several to pick from, in a window with room for both
    /// beside its sidebar (`BotsRoom`).
    private var columns: Bool {
        guard beside, let sidebar, let list = feed.list else { return false }
        return BotsRoom.sideBySide(whole: sidebar.whole, sidebar: SidebarRoom.width,
                                   picks: feed.order.sorted.count + (list.muse == nil ? 0 : 1))
    }

    var body: some View {
        Group {
            if !beside {
                leads(content, pushes: true)
            } else if columns, let list = feed.list {
                sideBySide(list, feed.order)
            } else {
                NavigationStack { leads(content, pushes: true).bringsSidebarBack() }
            }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { if $0 > 0 { width = $0 } }
        .task { await feed.run(model) }
        .asksAgainOnConnect(link) { feed.ask(model) }
        .sheet(item: $paging) { BotPageSheet(link: link, feed: feed, botId: $0.id) }
        .confirmationDialog(removing.map { "Remove \($0.name)?" } ?? "",
                            isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }), titleVisibility: .visible) {
            if let bot = removing {
                Button("Remove", role: .destructive) { remove(bot) }
            }
        } message: {
            Text(removing?.isTrekOwn == true ? "Its threads stay, as any thread." : "Trek forgets it and its key. It stays where it lives.")
        }
        .onAppear {
            // For a picture of one chat: `-TrekBot <id>` opens it. (In an iPad's pane once the
            // bots are known, `settlePick`: nothing is pushed over a list that two columns replace.)
            if !beside, opened.pushed == nil, let id = Launch.bot { opened.pushed = id }
            if adding == nil, Launch.botShows == "new", !Self.shown {
                Self.shown = true
                adding = .new
            }
        }
        // Two columns of its own take the sidebar's room. It comes back when they end, or with
        // the next place (the list of places sees to that: this page may be one of two copies).
        .onChange(of: columns, initial: true) { was, now in
            switch room.found(sideBySide: now) {
            case .putAway: withAnimation(.smooth(duration: 0.25)) { sidebar?.putAway() }
            case .bringBack: withAnimation(.smooth(duration: 0.25)) { sidebar?.bringBack() }
            case nil: break
            }
            // (With the New bot form open, the form is what the list's stack shows: no chat over it.)
            if was, !now, let list = feed.list { opened.narrowed(picks: adding == nil ? feed.order.sorted.count + (list.muse == nil ? 0 : 1) : 0) }
            settlePick()
        }
        .onChange(of: feed.order.sorted.map(\.id)) { settlePick() }
        .onChange(of: feed.list?.muse == nil) { settlePick() }
    }

    /// What a list or a chat here leads on to: making a bot, adding one, Muse and, where a chat
    /// is pushed over the list (`pushes`), the chat.
    @ViewBuilder
    private func leads(_ root: some View, pushes: Bool) -> some View {
        let more = root
            .navigationDestination(item: $adding) { adding in
                if let list = feed.list {
                    switch adding {
                    case .new:
                        if link.serves(.botSetup) {
                            BotKindsView(link: link, list: list) { made($0, $1) }
                        } else {
                            NewBotView(link: link, list: list) { made($0, $1) }
                        }
                    case .elsewhere: AddBotView(link: link, list: list, own: false) { feed.take($0) }
                    }
                }
            }
        if pushes {
            more
                .navigationDestination(item: pushed) { chat($0.id) }
                .navigationDestination(isPresented: $museOpen) { muse }
        } else {
            more
        }
    }

    private var muse: some View {
        MuseView(link: link, list: Binding(get: { feed.list }, set: { if let list = $0 { feed.take(list) } }))
    }

    @ViewBuilder
    private var content: some View {
        if let list = feed.list {
            let order = feed.order
            if order.sorted.isEmpty, list.muse == nil {
                BotsEmpty(link: link, new: { adding = .new }, elsewhere: { adding = .elsewhere })
            } else if order.sorted.count == 1, list.muse == nil, let only = order.sorted.first {
                // One bot: its chat is the screen, and "New bot" is in its bar and its page.
                BotChatScreen(link: link, feed: feed, botId: only.id, add: { adding = .new })
                    .id(only.id)
            } else {
                many(list, order)
            }
        } else {
            MachineAsk(link: link, asking: "Asking \(link.name)…", ask: .bots) { feed.ask(model) }
                .padding(.horizontal, 32)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(PageGround())
                .navigationTitle("Bots")
                .navigationSubtitle(link.name)
                .navigationBarTitleDisplayMode(.inline)
        }
    }

    // MARK: Side by side

    /// The bot whose chat stands beside the list: the one picked, while the computer still has
    /// it; else who needs the user most (the list's first).
    private func picked(_ list: BotsList, _ order: BotsOrder) -> String? {
        var now = opened
        now.settle(first: order.sorted.first?.id ?? (list.muse == nil ? nil : Self.museID)) { has($0, list, order) }
        return now.beside
    }

    /// The computer still has this pick.
    private func has(_ id: String, _ list: BotsList, _ order: BotsOrder) -> Bool {
        id == Self.museID ? list.muse != nil : order.sorted.contains { $0.id == id }
    }

    /// The chat pushed over the list, as its stack is bound to it.
    private var pushed: Binding<Opened?> {
        Binding { opened.pushed.map { Opened(id: $0) } } set: { opened.pushed = $0?.id }
    }

    /// Beside the list, the chat that stands there is a pick that stays: the list is sorted again
    /// as bots ask and finish, and the chat must not change under what is being written in it.
    /// Another is picked only once the computer no longer has this one.
    private func settlePick() {
        guard beside, let list = feed.list else { return }
        let order = feed.order
        guard columns else {
            // One chat is the screen now (or none is): the pick isn't pushed over it.
            if order.sorted.count + (list.muse == nil ? 0 : 1) <= 1 {
                if opened.pushed != nil { opened.pushed = nil }
            } else if let id = asked {
                opened.pushed = id
            }
            asked = nil
            return
        }
        if let id = asked, has(id, list, order) { opened.pick(id, sideBySide: true) }
        asked = nil
        // The stack that held the list is being taken down as this runs: only the pick beside
        // the list is written, never what that stack is bound to (`BotsOpen`).
        var now = opened
        now.settle(first: order.sorted.first?.id ?? (list.muse == nil ? nil : Self.museID)) { has($0, list, order) }
        if now != opened { opened = now }
    }

    private func sideBySide(_ list: BotsList, _ order: BotsOrder) -> some View {
        let picked = picked(list, order)
        // Two columns of its own, as Notes has: each has its bar. (Two stacks side by side in the
        // pane shared the pane's one bar, and the chat's name stood over the list.)
        return NavigationSplitView(columnVisibility: .constant(.all)) {
            many(list, order, columns: true, picked: picked)
                .navigationSplitViewColumnWidth(Self.listWidth)
        } detail: {
            // The sidebar's button is the list's.
            NavigationStack {
                leads(chat(picked), pushes: false)
                    .toolbar(removing: .sidebarToggle)
            }
            .id(picked)
            .environment(\.sidebar, nil)
            .environment(\.botBeside, max(1, width - Self.listWidth))
        }
        .navigationSplitViewStyle(.balanced)
        // The pane's own bar is empty over the two columns' bars: it would stand as a band of
        // nothing over them.
        .toolbarVisibility(.hidden, for: .navigationBar)
    }

    @ViewBuilder
    private func chat(_ id: String?) -> some View {
        if id == Self.museID {
            muse
        } else if let id {
            BotChatScreen(link: link, feed: feed, botId: id)
        } else {
            BotMissing(link: link, asked: feed.list != nil) { feed.ask(model) }
        }
    }

    // MARK: The list

    /// Every bot, a row each. `picked`: beside a chat, where each row is one size and the open
    /// chat's row is marked; else the first stands large over the others.
    private func many(_ list: BotsList, _ order: BotsOrder, columns: Bool = false, picked: String? = nil) -> some View {
        List {
            if columns {
                ForEach(order.sorted) { bot in
                    row(bot, list, picked: bot.id == picked) { BotListLabel(bot: bot, link: link, small: true) }
                }
            } else {
                if let lead = order.lead {
                    row(lead, list) { BotLeadLabel(bot: lead, link: link) }
                }
                ForEach(order.rest) { bot in
                    row(bot, list) { BotListLabel(bot: bot, link: link) }
                }
            }
            if let muse = list.muse {
                Button {
                    // In a pane that can widen it is a pick as a bot is, so it stays the chat.
                    if beside { pick(Self.museID) } else { museOpen = true }
                } label: {
                    MuseRowLabel(muse: muse, link: link, asBot: true, small: columns)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .botListRow(picked: columns && picked == Self.museID)
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .background { if columns { RidgeBackdrop(height: 300, surface: .pane, yields: true) } else { PageGround() } }
        .clearsColumn(columns)
        .readableMargins()
        .fadesUnderBottomBars()
        // The computer went out of reach: the bots stay as they were last read, under its banner.
        .safeAreaBar(edge: .top, spacing: 0) {
            if link.away {
                BotsAway(link: link)
                    .padding(.horizontal, 14)
                    .padding(.vertical, 6)
                    .readableWidth(extra: 40)
            }
        }
        .navigationTitle("Bots")
        .navigationSubtitle(columns ? "" : link.name)
        .navigationBarTitleDisplayMode(.inline)
        // Beside a chat the title stands at the bar's start, as the pane's title does.
        .paneTitle("Bots", on: columns, inset: 6)
        .bringsSidebarBack(columns)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button {
                    // The form takes the chat's column.
                    adding = .new
                } label: { NewBotLabel() }
            }
            .plainInBar()
        }
    }

    /// Opens a bot's chat: pushed, or beside the list where it stands there.
    private func pick(_ id: String) {
        if columns { adding = nil }
        opened.pick(id, sideBySide: columns)
    }

    /// A bot's row: a tap opens its chat; a swipe or a long press pauses or removes it.
    private func row(_ bot: BotRow, _ list: BotsList, picked: Bool = false, @ViewBuilder label: () -> some View) -> some View {
        Button { pick(bot.id) } label: {
            label().contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .botListRow(picked: picked)
        .swipeActions(edge: .trailing, allowsFullSwipe: false) {
            Button("Remove", role: .destructive) { removing = bot }
                .tint(Trek.failed)
            if bot.canPause == true {
                Button(bot.on ? "Pause" : "Resume") { pause(bot) }
                    .tint(Trek.working)
            }
        }
        .contextMenu {
            Button("Open chat", symbol: TrekSymbol.threads) { pick(bot.id) }
            Button("Its page", symbol: TrekSymbol.agents) { paging = Opened(id: bot.id) }
            if bot.canPause == true {
                Button(bot.on ? "Pause" : "Resume", symbol: bot.on ? TrekSymbol.pause : TrekSymbol.play) { pause(bot) }
            }
            Divider()
            Button("Remove", systemImage: "trash", role: .destructive) { removing = bot }
        }
        .accessibilityHint("Opens its chat")
    }

    /// A bot was made: its chat is where to go next. With one bot the screen already is that chat.
    private func made(_ list: BotsList, _ id: String?) {
        feed.take(list)
        adding = nil
        guard let id, list.bots.count > 1 || list.muse != nil else { return }
        // Beside the list its chat takes the form's place at once.
        if columns {
            opened.pick(id, sideBySide: true)
            return
        }
        Task {
            // Once the page that made it has closed.
            try? await Task.sleep(for: .milliseconds(550))
            opened.pick(id, sideBySide: columns)
        }
    }

    private func pause(_ bot: BotRow) {
        model.botAction(bot.on ? .pause(bot.id) : .resume(bot.id), on: link) { after in
            if let after {
                feed.take(after)
                model.show(bot.on ? "Paused \(bot.name)" : "\(bot.name) is on again")
            }
        }
    }

    private func remove(_ bot: BotRow) {
        model.botAction(.remove(bot.id), on: link) { after in
            if let after {
                feed.take(after)
                model.show("Removed \(bot.name)")
            }
        }
    }
}

private extension View {
    /// A row of the bots' list: no lines, the page's margins, and no ground of its own but the
    /// open chat's row beside that chat.
    func botListRow(picked: Bool = false) -> some View {
        listRowSeparator(.hidden)
            .listRowBackground(PickedGround(picked: picked))
            .listRowInsets(EdgeInsets(top: 0, leading: 16, bottom: 0, trailing: 18))
    }
}

/// "New bot" in a bar, in words: a plus alone says "add" of anything.
struct NewBotLabel: View {
    var body: some View {
        HStack(spacing: 5) {
            Image(systemName: "plus").font(.system(size: 13, weight: .semibold))
            Text("New bot").font(.ui(.subheadline).weight(.medium))
        }
        .padding(.horizontal, 2)
        .accessibilityElement(children: .combine)
    }
}

// MARK: Rows

/// A bot's state and what it's at or said last, as one run of text.
struct BotLineText: View {
    var line: BotLine
    /// A paused bot's line is quiet all through.
    var quiet = false

    private var tint: Color {
        switch line.tone {
        case .needs: Trek.needsYou
        case .working: Trek.working
        case .stopped: Trek.failed
        case .quiet: Trek.muted
        case .plain: quiet ? Trek.muted : Trek.foreground
        }
    }

    var body: some View {
        let rest = Text(verbatim: line.detail ?? "").foregroundStyle(line.fresh && !quiet ? Trek.foreground : Trek.muted)
        if let state = line.state {
            let word = Text(verbatim: state).fontWeight(.semibold).foregroundStyle(tint)
            if line.detail == nil { word } else { Text("\(word)\(Text(verbatim: " · ").foregroundStyle(Trek.muted))\(rest)") }
        } else {
            rest
        }
    }
}

/// One bot in the list: its character, its name, when it last said something, and its line.
struct BotListLabel: View {
    var bot: BotRow
    var link: HostLink
    /// Beside a chat: a smaller figure and one line, as a sidebar's row.
    var small = false
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let line = BotLine.of(bot)
        let paused = bot.state == .paused
        Group {
            if typeSize.isAccessibilitySize {
                // One thing a line: nothing is cut short but the last words.
                VStack(alignment: .leading, spacing: 4) {
                    HStack(alignment: .center) {
                        BotCharacter(bot, link: link, size: 72, spoken: false).opacity(paused ? 0.5 : 1)
                        Spacer(minLength: 8)
                        if let when = line.when { Text(when).font(.ui(.footnote)).foregroundStyle(Trek.muted) }
                    }
                    name(paused)
                    BotLineText(line: line, quiet: paused).font(.ui(.subheadline)).lineLimit(3)
                }
                .padding(.vertical, 10)
            } else {
                HStack(alignment: small ? .center : .top, spacing: small ? 12 : 14) {
                    BotCharacter(bot, link: link, size: small ? 44 : 56, spoken: false).opacity(paused ? 0.5 : 1)
                    VStack(alignment: .leading, spacing: 1) {
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            name(paused)
                            Spacer(minLength: 0)
                            if let when = line.when { Text(when).font(.ui(.footnote)).foregroundStyle(Trek.muted) }
                        }
                        BotLineText(line: line, quiet: paused).font(.ui(.subheadline)).lineLimit(small ? 1 : 2)
                    }
                    .padding(.top, small ? 0 : 5)
                }
                .padding(.vertical, 8)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel([bot.name, line.spoken, line.when, line.fresh ? "new" : nil].compactMap { $0?.isEmpty == false ? $0 : nil }.joined(separator: ", "))
        .accessibilityAddTraits(.isButton)
    }

    private func name(_ paused: Bool) -> some View {
        Text(bot.name)
            .font(.ui(.body).weight(.semibold))
            .foregroundStyle(paused ? Trek.muted : Trek.foreground)
            .lineLimit(1)
    }
}

/// The bot at the top of the list, drawn large: the lead, or whoever needs you most.
struct BotLeadLabel: View {
    var bot: BotRow
    var link: HostLink
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let line = BotLine.of(bot)
        Group {
            if typeSize.isAccessibilitySize {
                // One thing a line, from the leading edge, as the rows under it: beside a name
                // this large there's no room for when.
                VStack(alignment: .leading, spacing: 4) {
                    HStack(alignment: .center) {
                        figure(96)
                        Spacer(minLength: 8)
                        if let when = line.when { Text(when).font(.ui(.footnote)).foregroundStyle(Trek.muted) }
                    }
                    Text(bot.name)
                        .font(.ui(.title3).weight(.bold))
                        .foregroundStyle(Trek.foreground)
                        .lineLimit(2)
                    BotLineText(line: line).font(.ui(.subheadline)).lineLimit(3)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                VStack(spacing: 2) {
                    figure(124)
                    Text(bot.name)
                        .font(.ui(.title3).weight(.bold))
                        .foregroundStyle(Trek.foreground)
                        .lineLimit(1)
                        .frame(maxWidth: .infinity)
                        .padding(.horizontal, 64)
                        .overlay(alignment: .trailing) {
                            if let when = line.when { Text(when).font(.ui(.footnote)).foregroundStyle(Trek.muted) }
                        }
                        .padding(.top, 4)
                    BotLineText(line: line)
                        .font(.ui(.subheadline))
                        .multilineTextAlignment(.center)
                        .lineLimit(3)
                        .padding(.horizontal, 28)
                }
                .frame(maxWidth: .infinity)
            }
        }
        .padding(.top, 2)
        .padding(.bottom, 14)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel([bot.name, line.spoken, line.when].compactMap { $0?.isEmpty == false ? $0 : nil }.joined(separator: ", "))
        .accessibilityAddTraits(.isButton)
    }

    private func figure(_ size: CGFloat) -> some View {
        BotCharacter(bot, link: link, size: size, spoken: false, lively: true)
            .opacity(bot.state == .paused ? 0.5 : 1)
            .background(alignment: .bottom) { BotGround(width: size * 1.1) }
    }
}

/// The soft shadow a large character stands on.
struct BotGround: View {
    var width: CGFloat

    var body: some View {
        Circle()
            .fill(RadialGradient(colors: [Trek.foreground.opacity(0.14), Trek.foreground.opacity(0)], center: .center,
                                 startRadius: 0, endRadius: width / 2))
            .frame(width: width, height: width)
            .scaleEffect(x: 1, y: 0.16)
            .frame(width: width, height: width * 0.16)
            .offset(y: width * 0.05)
            .accessibilityHidden(true)
    }
}

// MARK: No bots

/// No bot on this computer yet: the characters gathered, what a bot is in two sentences, and the
/// way to make one.
struct BotsEmpty: View {
    var link: HostLink
    /// Makes one of Trek's own.
    var new: () -> Void
    /// Adds one that lives elsewhere already.
    var elsewhere: () -> Void

    private static let back: [(String, CGFloat)] = [("yeti", 66), ("kitten", 70), ("dragon", 70), ("bunny", 66)]
    private static let front: [(String, CGFloat)] = [("frog", 84), ("bear", 96), ("fox", 92), ("axolotl", 82)]

    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                ZStack(alignment: .bottom) {
                    BotGround(width: 320)
                    line(Self.back, overlap: 2).padding(.bottom, 52)
                    line(Self.front, overlap: 16)
                }
                .accessibilityHidden(true)
                Text("No bots yet")
                    .font(.ui(.title).weight(.bold))
                    .padding(.top, 30)
                Text("Give one a job. It works on \(link.name), on a schedule or when you ask, and comes here when it needs you.")
                    .font(.ui(.body))
                    .foregroundStyle(Trek.muted)
                    .multilineTextAlignment(.center)
                    .padding(.top, 10)
                    .frame(maxWidth: 380)
                    .padding(.horizontal, 34)
                Button(action: new) {
                    // The ink: it starts something new. Ember is for what waits on the user
                    // (docs/COLOUR.md).
                    HStack(spacing: 7) {
                        Image(systemName: "plus").font(.system(size: 15, weight: .bold))
                        Text("New bot").fontWeight(.semibold)
                    }
                    .frame(minWidth: 170)
                    .accessibilityElement(children: .combine)
                }
                .buttonStyle(.contentProminent)
                .controlSize(.large)
                .padding(.top, 28)
                Button("Add one you already have", action: elsewhere)
                    .font(.ui(.subheadline).weight(.medium))
                    .buttonStyle(.plain)
                    .foregroundStyle(Trek.foreground)
                    .frame(minHeight: 44)
                    .padding(.top, 10)
            }
            .padding(.top, 56)
            .padding(.bottom, 24)
            .frame(maxWidth: .infinity)
        }
        .scrollBounceBehavior(.basedOnSize)
        .background(PageGround())
        .navigationTitle("Bots")
        .navigationSubtitle(link.name)
        .navigationBarTitleDisplayMode(.inline)
    }

    /// Each in its own thing, as a bot that's made is.
    private func line(_ cast: [(String, CGFloat)], overlap: CGFloat) -> some View {
        HStack(alignment: .bottom, spacing: -overlap) {
            ForEach(cast.indices, id: \.self) { i in
                BotFigure(character: cast[i].0, dressed: true, size: cast[i].1, id: "empty-\(cast[i].0)")
            }
        }
    }
}
