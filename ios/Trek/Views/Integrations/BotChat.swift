import SwiftUI

/// Whose chat a screen is: the bot is read from the list's feed, so its header changes as it
/// does (at work, needing you, paused).
struct BotSeat {
    let link: HostLink
    let feed: BotsFeed
    var botId: String
    /// Opens the bot's page.
    var page: () -> Void
    /// Makes another bot. Only where this chat is the whole Bots screen (there's one bot).
    var add: (() -> Void)? = nil

    var bot: BotRow? { feed.list?.bots.first { $0.id == botId } }
}

/// A bot's chat. One of Trek's own talks in a thread: this app's thread, under the bot's header.
/// A bot on another platform shows what was said where it lives (`BotTalk`). Before a bot of
/// Trek's own has been written to, its first words start its thread.
struct BotChatScreen: View {
    var link: HostLink
    let feed: BotsFeed
    var botId: String
    /// Makes another bot: this chat is the whole Bots screen.
    var add: (() -> Void)? = nil
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var showsPage = false
    /// The thread the first words here started, until the list names it too.
    @State private var started: String?

    private var bot: BotRow? { feed.list?.bots.first { $0.id == botId } }
    private var seat: BotSeat { BotSeat(link: link, feed: feed, botId: botId, page: { showsPage = true }, add: add) }
    /// `-TrekBotShows page` brought the page up, once.
    private static var shown = false

    var body: some View {
        content
            // The list isn't on screen under a chat: the chat keeps it asked for.
            .task { await feed.run(model) }
            .onChange(of: bot?.threadId) { _, thread in
                if thread != nil { started = nil }
            }
            .onAppear {
                if Launch.botShows == "page", !Self.shown {
                    Self.shown = true
                    showsPage = true
                }
            }
            .sheet(isPresented: $showsPage) {
                // Removed there: its chat goes too (where this chat is the whole screen, the
                // screen turns to what's left by itself).
                BotPageSheet(link: link, feed: feed, botId: botId, add: add) { dismiss() }
            }
    }

    @ViewBuilder
    private var content: some View {
        if let bot {
            if !bot.isTrekOwn {
                BotTalk(seat: seat, bot: bot, platform: feed.list?.platform(bot.platform),
                        feed: model.botChatFeed(botId, on: link))
                    .id(botId)
            } else if let thread = bot.threadId.map({ link.qualified($0) }) ?? started {
                ThreadView(threadID: thread, bot: seat)
            } else {
                BotFirstWords(seat: seat, bot: bot, composer: model.botComposer(botId, on: link)) { started = $0 }
            }
        } else {
            BotMissing(link: link, asked: feed.list != nil) { feed.ask(model) }
        }
    }
}

/// Where a bot's chat would be while the list hasn't come, or once the bot isn't in it.
struct BotMissing: View {
    var link: HostLink
    /// The list came, without this bot.
    var asked: Bool
    var retry: () -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        Group {
            if asked {
                ContentUnavailableView {
                    Label("This bot is gone", symbol: TrekSymbol.inbox)
                } description: {
                    Text("\(link.name) doesn't have it any more. It was removed there.")
                } actions: {
                    Button("Back") { dismiss() }.buttonStyle(.content)
                }
            } else {
                MachineAsk(link: link, asking: "Asking \(link.name)…", ask: .bots, retry: retry)
                    .padding(.horizontal, 32)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(PageGround())
        .navigationBarTitleDisplayMode(.inline)
    }
}

// MARK: The bot's header

/// The bar of a bot's chat: the bot itself stands in the middle of it, over its name. Beside
/// the list of bots (`beside`), the bot, its name and what it's for stand at the bar's start, and
/// its page opens from the bar's end. A tap on the bot opens its page.
struct BotChatBar: ToolbarContent {
    var seat: BotSeat
    /// The width of the chat's column beside the list of bots; 0 where the chat has the screen.
    var beside: CGFloat = 0

    var body: some ToolbarContent {
        if beside > 0 {
            ToolbarItem(placement: .topBarLeading) {
                if let bot = seat.bot {
                    // In line with the chat under it, which is centred in a wide column.
                    let lead = max(0, (beside - (Trek.readableWidth + 40)) / 2) + 2
                    Button(action: seat.page) {
                        HStack(spacing: 10) {
                            BotCharacter(bot, link: seat.link, size: 38, spoken: false, lively: true, pinned: true)
                            // A bar gives its items what they ask for: each asks for no more
                            // than the column has, and what the bot is for goes first.
                            Text(bot.name)
                                .font(.ui(.title3))
                                .fontWeight(.semibold)
                                .foregroundStyle(Trek.foreground)
                                .lineLimit(1)
                                .frame(maxWidth: max(80, min(260, beside - 170)), alignment: .leading)
                            if beside >= 560, let what = bot.detail, !what.isEmpty {
                                Text(what)
                                    .font(.ui(.subheadline))
                                    .foregroundStyle(Trek.muted)
                                    .lineLimit(1)
                                    .frame(maxWidth: beside - 440 - lead, alignment: .leading)
                            }
                        }
                        .fixedSize()
                        .barText()
                        .padding(.leading, lead)
                        .frame(minHeight: 44)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.press)
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel([bot.name, bot.detail ?? "", bot.words].filter { !$0.isEmpty }.joined(separator: ", "))
                    .accessibilityHint("Opens its page")
                    .accessibilityAddTraits(.isHeader)
                }
            }
            .plainInBar()
            ToolbarItem(placement: .topBarTrailing) {
                Button("\(seat.bot?.name ?? "This bot")'s page", systemImage: "ellipsis", action: seat.page)
            }
            .plainInBar()
        } else {
            ToolbarItem(placement: .principal) {
                if let bot = seat.bot {
                    Button(action: seat.page) {
                        BotCharacter(bot, link: seat.link, size: Self.size, spoken: false, lively: true, pinned: true)
                    }
                    .buttonStyle(.press)
                    // It stands on its name, which is right under the bar.
                    .frame(width: Self.size, height: 44, alignment: .bottom)
                    .accessibilityLabel([bot.name, bot.words].filter { !$0.isEmpty }.joined(separator: ", "))
                    .accessibilityHint("Opens its page")
                }
            }
            .plainInBar()
        }
        if let add = seat.add {
            ToolbarItem(placement: .topBarTrailing) {
                Button(action: add) { NewBotLabel() }
            }
            .plainInBar()
        }
    }

    static let size: CGFloat = 52
    /// How far the name under the bar comes up, to the bot's feet: the bar ends some way under
    /// what stands in it.
    static let lift: CGFloat = 11
}

extension EnvironmentValues {
    /// The thread on screen is a bot's chat: its header is the bot, and its foot says less.
    @Entry var isBotChat = false
    /// A bot's chat stands beside the list of bots (an iPad), in a column this wide: the bot and
    /// its name are in the chat's bar, at its start, and nothing stands under the bar for them.
    /// 0 anywhere else.
    @Entry var botBeside: CGFloat = 0
}

/// Under the bar: the bot's name on glass, and what's under it (who a chat is with). A tap opens
/// the bot's page.
struct BotNameplate<Under: View>: View {
    var seat: BotSeat
    var under: Under

    init(seat: BotSeat, @ViewBuilder under: () -> Under) {
        self.seat = seat
        self.under = under()
    }

    var body: some View {
        VStack(spacing: 4) {
            Button(action: seat.page) {
                HStack(spacing: 4) {
                    Text(seat.bot?.name ?? "Bot")
                        .font(.ui(.subheadline).weight(.semibold))
                        .foregroundStyle(Trek.foreground)
                        .lineLimit(1)
                    Image(systemName: "chevron.right")
                        .font(.system(size: 9, weight: .bold))
                        .foregroundStyle(Trek.muted)
                        .accessibilityHidden(true)
                }
                .padding(.leading, 12)
                .padding(.trailing, 9)
                .frame(minHeight: 28)
                .glassEffect(.regular.interactive(), in: .capsule)
                .glassRim(Capsule())
                // A whole finger's worth around a small capsule.
                .padding(.vertical, 6)
                .padding(.horizontal, 16)
                .contentShape(Rectangle())
            }
            .buttonStyle(.press)
            .padding(.vertical, -6)
            .accessibilityLabel("\(seat.bot?.name ?? "This bot")'s page")
            under
        }
        .frame(maxWidth: .infinity)
    }
}

extension BotNameplate where Under == EmptyView {
    init(seat: BotSeat) {
        self.init(seat: seat) { EmptyView() }
    }
}

extension View {
    /// The header of a bot's chat, on a screen that isn't a thread: the bot in the bar, its name
    /// under it with `under`, and the computer's banner when it can't be reached.
    func botChatHeader(_ seat: BotSeat, @ViewBuilder under: () -> some View) -> some View {
        modifier(BotChatHeader(seat: seat, under: under()))
    }

    func botChatHeader(_ seat: BotSeat) -> some View {
        modifier(BotChatHeader(seat: seat, under: EmptyView()))
    }
}

private struct BotChatHeader<Under: View>: ViewModifier {
    var seat: BotSeat
    var under: Under
    @Environment(\.horizontalSizeClass) private var sizeClass
    @Environment(\.botBeside) private var column
    private var beside: Bool { column > 0 }

    private var unreachable: HostLink? { seat.link.away ? seat.link : nil }

    func body(content: Content) -> some View {
        content
            .safeAreaBar(edge: .top, spacing: 0) {
                VStack(spacing: 8) {
                    // The name first: the bot in the bar stands on it. Beside the list of bots
                    // the bar has the name, and only who the chat is with stands here.
                    if beside { under } else { BotNameplate(seat: seat) { under } }
                    if let link = unreachable { BotsAway(link: link) }
                }
                .padding(.horizontal, 14)
                .padding(.top, beside ? 0 : -BotChatBar.lift)
                .padding(.bottom, 6)
                .readableWidth(extra: 40)
            }
            .navigationTitle(seat.bot?.name ?? "Bot")
            .navigationBarTitleDisplayMode(.inline)
            // The bar's own words say whose chat it is.
            .toolbar(removing: beside ? .title : nil)
            .toolbarVisibility(sizeClass == .regular ? .automatic : .hidden, for: .tabBar)
            .toolbar { BotChatBar(seat: seat, beside: column) }
    }
}

/// Under a bot's chat while it works: for how long, and at what. The bot itself is at it in the
/// bar above, so this is one quiet line.
struct BotWorkingLine: View {
    var since: Int64?
    var activity: String?

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { ctx in
            let time = since.map { " " + When.duration(max(0, Int(ctx.date.timeIntervalSince1970 - Double($0) / 1000))) } ?? ""
            let word = Text(verbatim: "Working" + time).fontWeight(.semibold).foregroundStyle(Trek.working)
            let what = Text(verbatim: activity.flatMap { $0.isEmpty ? nil : " · " + $0 } ?? "").foregroundStyle(Trek.muted)
            HStack(spacing: 10) {
                BeaconDot(color: Trek.working, pulses: true, size: 8)
                Text("\(word)\(what)")
                    .font(.ui(.subheadline))
                    .monospacedDigit()
                    .lineLimit(2)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }
}

/// The computer's own banner where its bots are, once it can't be reached: what's wrong, and
/// Try now. What was read before stays under it.
struct BotsAway: View {
    var link: HostLink
    @Environment(AppModel.self) private var model

    var body: some View {
        ConnectionBanner(state: link.bannerState, detail: link.bannerWords, host: link.name,
                         retry: { model.retryNow(link) }, wake: model.wakeAction(link), pairAgain: { model.pairAgain(link) },
                         opensSettings: link.bannerOpensSettings, notLetIn: link.notLetIn, floats: true)
    }
}

extension HostLink {
    /// It can't be reached (not while it's still connecting, unless it's being woken).
    var away: Bool {
        switch bannerState {
        case .offline, .unauthorized, .identityChanged: true
        case .connecting: waking != nil
        case .idle, .connected: false
        }
    }
}

// MARK: Before the first words

/// One of Trek's own bots that hasn't been written to yet: it stands there, and what's sent
/// starts its thread. Words that don't go stay in the box, with why.
struct BotFirstWords: View {
    var seat: BotSeat
    var bot: BotRow
    let composer: ComposerState
    /// The thread the words started.
    var started: (String) -> Void
    @Environment(AppModel.self) private var model
    private var sending: Bool { composer.uploading }
    @State private var why: String?

    var body: some View {
        @Bindable var c = composer
        ScrollView {
            VStack(spacing: 10) {
                Text("Nothing said yet").font(.ui(.headline))
                Text(bot.detail?.isEmpty == false ? "\(bot.name): \(bot.detail ?? "")" : "Ask \(bot.name) for something, and its answer comes here.")
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
                    .multilineTextAlignment(.center)
                if let why {
                    Label(why, symbol: TrekSymbol.alert)
                        .font(.ui(.footnote))
                        .foregroundStyle(Trek.failed)
                        .multilineTextAlignment(.center)
                        .padding(.top, 6)
                }
            }
            .padding(.horizontal, 32)
            .padding(.top, 90)
            .frame(maxWidth: .infinity)
        }
        .scrollBounceBehavior(.basedOnSize)
        .scrollDismissesKeyboard(.interactively)
        .background(PageGround())
        .glassFoot {
            Composer(text: $c.draft, mode: .constant(.steer), photos: .constant([]), files: .constant([]),
                     placeholder: "Ask \(bot.name)", working: false, attaches: false, uploading: sending,
                     focusRequest: composer.focusRequest, echoDropped: composer.echoDropped, send: send, stop: {})
                .padding(.horizontal, 14)
                .padding(.bottom, 6)
                .padding(.top, 8)
                .readableWidth(extra: 40)
        }
        .botChatHeader(seat)
    }

    private func send() {
        let text = composer.draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, !sending else { return }
        (composer.uploading, why) = (true, nil)
        model.sendToBot(bot.id, name: bot.name, text: text, on: seat.link) { result in
            composer.uploading = false
            switch result {
            case .success(let thread):
                if composer.draft.trimmingCharacters(in: .whitespacesAndNewlines) == text {
                    composer.cleared(after: text)
                } else if let thread, !composer.draft.isEmpty {
                    // The first reply can arrive after the chat was reopened and edited.
                    model.composer(thread).restore(text: composer.draft, photos: [])
                    composer.put("")
                }
                seat.feed.ask(model, after: true)
                if let thread { started(thread) }
            case .failure(let no):
                // Nothing is known to have gone: the words are still in the box.
                why = no.message
            }
        }
    }
}
