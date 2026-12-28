import SwiftUI

/// A bot's page, over its chat: the bot itself, how it stands, what it did, and when it runs,
/// what it asks before, what it uses and what it remembers. Those four are read here and changed
/// on the computer. Pausing, resuming and removing are done here, and so is what a bot needs to
/// go on: its key again, or its sign-in.
struct BotPageSheet: View {
    var link: HostLink
    let feed: BotsFeed
    var botId: String
    /// Makes another bot: this is the only one, so its page is where that starts.
    var add: (() -> Void)? = nil
    /// The bot was removed here.
    var removed: () -> Void = {}
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var typeSize
    @Environment(\.horizontalSizeClass) private var sizeClass
    @State private var page: BotPage?
    /// Why the page couldn't be read.
    @State private var why: String?
    @State private var busy = false
    @State private var removing = false
    @State private var key = ""
    @State private var path: [Step] = []

    enum Step: Hashable {
        case history, memory, told, connect
        case thread(String)
    }

    private var bot: BotRow? { feed.list?.bots.first { $0.id == botId } }
    private var large: Bool { typeSize.isAccessibilitySize }

    var body: some View {
        NavigationStack(path: $path) {
            ScrollView {
                VStack(spacing: 0) {
                    if let bot {
                        head(bot)
                        needs(bot)
                        if let page {
                            did(page, bot)
                            if bot.isTrekOwn { facts(bot, page) }
                        } else {
                            waiting
                        }
                        actions(bot)
                    } else {
                        Text("This bot isn't on \(link.name) any more.")
                            .foregroundStyle(Trek.muted)
                            .padding(.top, 80)
                    }
                }
                .padding(.horizontal, 16)
                .padding(.bottom, 12)
                .readableWidth()
            }
            // The bot stands beside the Close button, not under a bar's worth of nothing: so
            // nothing of the bar may soften it.
            .scrollEdgeEffectHidden(true, for: .top)
            .background(Trek.background)
            .navigationTitle(bot?.name ?? "Bot")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                // The name is on the page, large.
                ToolbarItem(placement: .principal) { Color.clear.frame(width: 1, height: 1).accessibilityHidden(true) }
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close", systemImage: "xmark") { dismiss() }
                }
            }
            .navigationDestination(for: Step.self) { step in
                switch step {
                case .history: BotHistory(threads: page?.threads ?? []) { path.append(.thread($0)) }
                case .memory: BotMemory(notes: page?.memory ?? [], name: bot?.name ?? "It")
                case .told: BotTold(page: page, name: bot?.name ?? "It", computer: link.name)
                // The thread as it is: on this page it has no page of its own to open.
                case .thread(let id): ThreadView(threadID: link.qualified(id), plain: true)
                case .connect:
                    if let platform = bot.flatMap({ feed.list?.platform($0.platform) }) {
                        ConnectBotView(link: link, platform: platform) { feed.take($0) }
                    }
                }
            }
        }
        .presentationSizing(.page)
        .presentationDragIndicator(.visible)
        .presentationBackground(Trek.background)
        .task(id: botId) { ask() }
        .asksAgainOnConnect(link) { ask() }
        // What its page says moves with it: paused, at work, done.
        .onChange(of: bot?.state) { ask() }
        .onDisappear { key = "" }
        .confirmationDialog("Remove \(bot?.name ?? "this bot")?", isPresented: $removing, titleVisibility: .visible) {
            Button("Remove", role: .destructive) { remove() }
        } message: {
            Text(bot?.isTrekOwn == true ? "Its threads stay, as any thread." : "Trek forgets it and its key. It stays where it lives.")
        }
    }

    // MARK: The bot

    private func head(_ bot: BotRow) -> some View {
        let line = BotLine.standing(bot)
        let platform = feed.list?.platform(bot.platform)
        let detail = bot.detail.flatMap { $0.isEmpty ? nil : $0 }
        let about = bot.isTrekOwn ? [detail, "one of Trek’s own"] : [BotLine.lives(on: platform?.name ?? bot.platform), detail]
        let portrait: CGFloat = large || sizeClass == .regular ? 84 : 100
        return VStack(spacing: 3) {
            BotCharacter(bot, link: link, size: portrait, spoken: false, lively: true)
                .opacity(bot.state == .paused ? 0.5 : 1)
                .background(alignment: .bottom) { BotGround(width: portrait * 1.1) }
                .accessibilityHidden(true)
            Text(bot.name)
                .font(.ui(.title).weight(.bold))
                .foregroundStyle(Trek.foreground)
                .multilineTextAlignment(.center)
                .lineLimit(3)
                .padding(.top, 4)
                .accessibilityAddTraits(.isHeader)
            BotLineText(line: line)
                .font(.ui(.subheadline))
                .multilineTextAlignment(.center)
                .lineLimit(large ? 6 : 3)
                .accessibilityLabel(line.spoken)
            Text(about.compactMap { $0 }.joined(separator: " · "))
                .font(.ui(.footnote))
                .foregroundStyle(Trek.muted)
                .multilineTextAlignment(.center)
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, 12)
        // Beside Close, not a bar's height under it.
        .padding(.top, large ? 2 : -42)
    }

    /// What it needs to go on, done here: its key, its sign-in, or taking it over from another app.
    @ViewBuilder
    private func needs(_ bot: BotRow) -> some View {
        let platform = feed.list?.platform(bot.platform)
        if bot.state == .needsKey, let platform {
            BotCard {
                VStack(alignment: .leading, spacing: 12) {
                    Text(platform.credential ?? "Its key").font(.ui(.subheadline).weight(.semibold))
                    SecretField(label: platform.credential ?? "Key", text: $key)
                        .padding(.horizontal, 12)
                        .frame(minHeight: 44)
                        .background(Trek.foreground.opacity(0.055), in: RoundedRectangle(cornerRadius: Trek.corner(10), style: .continuous))
                    HStack(spacing: 12) {
                        Button("Save to \(link.name)") { saveKey(bot) }
                            .buttonStyle(.contentProminent)
                            .disabled(key.trimmingCharacters(in: .whitespaces).isEmpty || busy || !link.takesSecrets)
                        if let page = platform.credentialPage.flatMap(URL.init(string:)) {
                            Link("Get one", destination: page).font(.ui(.subheadline).weight(.medium))
                        }
                    }
                    PairAgainRow(link: link)
                    Text(link.secretsLine).font(.ui(.footnote)).foregroundStyle(Trek.muted)
                }
                .padding(16)
            }
            .padding(.top, 20)
        }
        if bot.state == .signedOut, let platform {
            VStack(spacing: 8) {
                Button { path.append(.connect) } label: {
                    Label("Connect \(platform.name) again", systemImage: "link").frame(maxWidth: .infinity)
                }
                .buttonStyle(.contentProminent)
                .controlSize(.large)
                Text("Its chats stay; the bots take the new sign-in.").font(.ui(.footnote)).foregroundStyle(Trek.muted)
            }
            .padding(.top, 20)
        }
        if bot.canTakeOver == true {
            VStack(spacing: 8) {
                Button { act(.takeOver(bot.id)) } label: {
                    Label("Take over", symbol: TrekSymbol.retry).frame(maxWidth: .infinity)
                }
                .buttonStyle(.content)
                .controlSize(.large)
                .disabled(busy)
                Text("Makes Trek the one that reads its messages.").font(.ui(.footnote)).foregroundStyle(Trek.muted)
            }
            .padding(.top, 20)
        }
    }

    /// While the page is asked for, and when it couldn't be read: why, with a way to ask again.
    private var waiting: some View {
        Group {
            if let why, link.connection == .connected {
                VStack(spacing: 12) {
                    Text(why)
                        .foregroundStyle(Trek.muted)
                        .multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true)
                    Button("Try again") { ask() }
                        .font(.ui(.subheadline).weight(.semibold))
                        .buttonStyle(.content)
                }
            } else {
                MachineWaiting(link: link, asking: "Asking \(link.name)…")
            }
        }
        .font(.ui(.subheadline))
        .frame(maxWidth: .infinity)
        .padding(.vertical, 36)
    }

    // MARK: What it did

    @ViewBuilder
    private func did(_ page: BotPage, _ bot: BotRow) -> some View {
        // The thread it's at work in has no last words yet: its row says what it's at.
        let atWork = bot.state == .working ? bot.aboutThreadId ?? bot.threadId : nil
        VStack(alignment: .leading, spacing: 0) {
            BotPageHeading("What it did")
            if !page.threads.isEmpty {
                ForEach(page.threads.prefix(Self.shown)) { thread in
                    BotTaskRow(thread: thread, doing: thread.threadId == atWork ? bot.doing ?? "" : nil) { path.append(.thread(thread.threadId)) }
                    Divider().overlay(Trek.border)
                }
                if page.threads.count > Self.shown {
                    Button { path.append(.history) } label: {
                        Text("See all \(page.threads.count)")
                            .font(.ui(.subheadline).weight(.medium))
                            .foregroundStyle(Trek.foreground)
                            .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            } else if !page.did.isEmpty {
                // A bot that lives elsewhere: what the computer noted of it, with no thread to open.
                ForEach(Array(page.did.prefix(Self.shown + 2).enumerated()), id: \.offset) { _, line in
                    BotDidRow(line: line)
                    Divider().overlay(Trek.border)
                }
            } else {
                Text("Nothing yet. What it does is listed here.")
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
                    .padding(.vertical, 10)
            }
        }
        .padding(.horizontal, 4)
        .padding(.top, sizeClass == .regular ? 14 : 26)
    }

    static let shown = 3

    // MARK: When it runs and what it may

    private func facts(_ bot: BotRow, _ page: BotPage) -> some View {
        let uses = page.may?.uses ?? []
        let starts = page.may?.starts ?? []
        let told = !page.routine.isEmpty || !page.instructions.isEmpty
        return VStack(alignment: .leading, spacing: 10) {
            BotCard {
                VStack(spacing: 0) {
                    BotFact(name: "Runs", value: BotLine.runs(schedule: page.schedule ?? bot.schedule, next: page.nextRun ?? bot.nextRun, on: bot.on))
                    if !starts.isEmpty {
                        BotFact(name: "Starts on", value: ListFormatter.localizedString(byJoining: starts))
                    }
                    if let may = page.may {
                        BotFact(name: "Asks", value: may.words.isEmpty ? may.level : BotLine.asks(may.words))
                        BotFact(name: "Uses", value: uses.isEmpty ? "Nothing but the computer" : ListFormatter.localizedString(byJoining: uses))
                    }
                    BotFact(name: "Remembers", value: page.memory.isEmpty ? "Nothing yet" : page.memory.count == 1 ? "1 thing" : "\(page.memory.count) things",
                            open: page.memory.isEmpty ? nil : { path.append(.memory) })
                }
                .padding(.vertical, 8)
            }
            // Said once, for all of the card; and what it was told, in full, a tap away.
            let changed = Text("Changed on \(link.name).").font(.ui(.footnote)).foregroundStyle(Trek.muted)
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                    changed.lineLimit(1)
                    Spacer(minLength: 0)
                    if told { toldLink }
                }
                VStack(alignment: .leading, spacing: 4) {
                    changed
                    if told { toldLink }
                }
            }
            .padding(.horizontal, 16)
        }
        .padding(.top, sizeClass == .regular ? 12 : 22)
    }

    /// Opens its routine and its instructions, in full.
    private var toldLink: some View {
        Button { path.append(.told) } label: {
            HStack(spacing: 3) {
                Text("What it was told")
                Image(systemName: "chevron.right")
                    .font(.system(size: 9, weight: .bold))
                    .foregroundStyle(Trek.muted)
                    .accessibilityHidden(true)
            }
            .font(.ui(.footnote).weight(.medium))
            .foregroundStyle(Trek.foreground)
            .lineLimit(1)
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        // A finger's height to tap, a line's height in the page.
        .padding(.vertical, -13)
    }

    // MARK: What can be done here

    private func actions(_ bot: BotRow) -> some View {
        let across = sizeClass == .regular && !large
        let layout = across ? AnyLayout(HStackLayout(spacing: 24)) : AnyLayout(VStackLayout(spacing: 6))
        return layout {
            let both = add != nil && bot.canPause == true
            let row = both && !large ? AnyLayout(HStackLayout(spacing: 12)) : AnyLayout(VStackLayout(spacing: 10))
            row {
                if let add {
                    Button {
                        dismiss()
                        add()
                    } label: {
                        Label("New bot", systemImage: "plus").frame(maxWidth: .infinity)
                    }
                }
                if bot.canPause == true {
                    Button { act(bot.on ? .pause(bot.id) : .resume(bot.id)) } label: {
                        Label(bot.on ? "Pause" : "Resume", symbol: bot.on ? TrekSymbol.pause : TrekSymbol.play).frame(maxWidth: .infinity)
                    }
                    .disabled(busy || bot.busy == true)
                    .accessibilityHint(bot.on ? "Trek stops reading it and running its schedule" : "")
                }
            }
            .buttonStyle(.content)
            .controlSize(.large)
            Button("Remove bot", role: .destructive) { removing = true }
                .font(.ui(.subheadline).weight(.medium))
                .buttonStyle(.plain)
                .foregroundStyle(Trek.failed)
                .frame(minHeight: 44)
                .disabled(busy)
        }
        .padding(.top, 18)
    }

    // MARK: Asking and doing

    private func ask() {
        guard bot != nil else { return }
        model.botPage(botId, on: link) { result in
            switch result {
            case .success(let read): (page, why) = (read, nil)
            // What was read before stays while a later ask fails.
            case .failure(let no): if page == nil { why = no.message }
            }
        }
    }

    private func act(_ action: BotAction, then: (() -> Void)? = nil) {
        busy = true
        model.botAction(action, on: link) { after in
            busy = false
            guard let after else { return }
            feed.take(after)
            then?()
        }
    }

    private func saveKey(_ bot: BotRow) {
        let secret = key.trimmingCharacters(in: .whitespacesAndNewlines)
        key = ""
        act(.setKey(bot.id, secret: secret)) { model.show("Saved on \(link.name)") }
    }

    private func remove() {
        guard let bot else { return }
        act(.remove(bot.id)) {
            model.show("Removed \(bot.name)")
            dismiss()
            removed()
        }
    }
}

// MARK: Parts

struct BotPageHeading: View {
    var text: String

    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text)
            .font(.ui(.footnote).weight(.semibold))
            .foregroundStyle(Trek.muted)
            .padding(.bottom, 4)
            .accessibilityAddTraits(.isHeader)
    }
}

/// A card of a bot's page: the app's surface, rounded, with its hairline.
struct BotCard<Content: View>: View {
    @ViewBuilder var content: Content

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Trek.corner(16), style: .continuous)
        content
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Trek.surface, in: shape)
            .overlay(shape.strokeBorder(Trek.border, lineWidth: 0.5))
    }
}

/// One of a bot's tasks: what it was, how it ended, when. A tap opens its thread.
struct BotTaskRow: View {
    var thread: BotThread
    /// It's at work in this one, on this (which may be nothing it has said).
    var doing: String? = nil
    var open: () -> Void
    @Environment(\.dynamicTypeSize) private var typeSize

    /// "Finished · 8 links, 2 worth your time", "Stopped · the site asked for a sign-in". None
    /// while the computer has no last words for it (it's still at it, or it's an older computer).
    private var ended: (word: String, words: String)? {
        guard let words = thread.words, !words.isEmpty else { return thread.failed == true ? ("Stopped", "") : nil }
        return (thread.failed == true ? "Stopped" : "Finished", words)
    }

    var body: some View {
        let when = BotLine.when(thread.at, now: .now, calendar: .current)
        Button(action: open) {
            HStack(alignment: .center, spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(thread.title.isEmpty ? "A task" : thread.title)
                        .font(.ui(.subheadline).weight(.medium))
                        .foregroundStyle(Trek.foreground)
                        .lineLimit(2)
                        .multilineTextAlignment(.leading)
                    if let doing {
                        let word = Text("Working").fontWeight(.medium).foregroundStyle(Trek.working)
                        (doing.isEmpty ? word : Text("\(word)\(Text(verbatim: " · " + doing).foregroundStyle(Trek.muted))"))
                            .font(.ui(.footnote))
                            .lineLimit(2)
                            .multilineTextAlignment(.leading)
                    } else if let ended {
                        let word = Text(ended.word).fontWeight(.medium).foregroundStyle(thread.failed == true ? Trek.failed : Trek.muted)
                        (ended.words.isEmpty ? word : Text("\(word)\(Text(verbatim: " · " + ended.words).foregroundStyle(Trek.muted))"))
                            .font(.ui(.footnote))
                            .lineLimit(2)
                            .multilineTextAlignment(.leading)
                    }
                    if typeSize.isAccessibilitySize { Text(when).font(.ui(.footnote)).foregroundStyle(Trek.muted) }
                }
                Spacer(minLength: 6)
                if !typeSize.isAccessibilitySize { Text(when).font(.ui(.footnote)).foregroundStyle(Trek.muted) }
                Image(systemName: "chevron.right")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(Trek.muted.opacity(0.7))
                    .accessibilityHidden(true)
            }
            .frame(minHeight: 44)
            .padding(.vertical, 7)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityHint("Opens its thread")
    }
}

/// A line of what the computer noted of a bot that lives elsewhere.
private struct BotDidRow: View {
    var line: BotDid

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Text(verbatim: line.text)
                .font(.ui(.subheadline))
                .foregroundStyle(line.failed == true ? Trek.failed : Trek.foreground)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 6)
            Text(BotLine.when(line.at, now: .now, calendar: .current)).font(.ui(.footnote)).foregroundStyle(Trek.muted)
        }
        .padding(.vertical, 11)
        .accessibilityElement(children: .combine)
    }
}

/// A line of the card: what it's about, and how it is. One that opens more has a chevron.
private struct BotFact: View {
    var name: String
    var value: String
    var lines = 3
    var open: (() -> Void)? = nil
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        if let open {
            Button(action: open) { row.contentShape(Rectangle()) }
                .buttonStyle(.plain)
                .accessibilityHint("Shows all of it")
        } else {
            row
        }
    }

    private var row: some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            let stacked = typeSize.isAccessibilitySize
            let both = stacked ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2)) : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 12))
            both {
                Text(name)
                    .foregroundStyle(Trek.muted)
                    .frame(width: stacked ? nil : 92, alignment: .leading)
                Text(verbatim: value)
                    .foregroundStyle(Trek.foreground)
                    .lineLimit(stacked ? lines + 3 : lines)
                    .multilineTextAlignment(.leading)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            if open != nil {
                Image(systemName: "chevron.right")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(Trek.muted.opacity(0.7))
                    .accessibilityHidden(true)
            }
        }
        .font(.ui(.subheadline))
        .padding(.horizontal, 16)
        .padding(.vertical, 7)
        .accessibilityElement(children: .combine)
    }
}

// MARK: More of it

/// Everything a bot did, newest first.
private struct BotHistory: View {
    var threads: [BotThread]
    var open: (String) -> Void

    var body: some View {
        ScrollView {
            LazyVStack(spacing: 0) {
                ForEach(threads) { thread in
                    BotTaskRow(thread: thread) { open(thread.threadId) }
                    Divider().overlay(Trek.border)
                }
            }
            .padding(.horizontal, 20)
            .readableWidth()
        }
        .background(Trek.background)
        .navigationTitle("What it did")
        .navigationBarTitleDisplayMode(.inline)
    }
}

/// What a bot remembers: pinned first, as the computer orders them.
private struct BotMemory: View {
    var notes: [BotNote]
    var name: String

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(Array(notes.enumerated()), id: \.offset) { _, note in
                    HStack(alignment: .firstTextBaseline, spacing: 10) {
                        VStack(alignment: .leading, spacing: 3) {
                            Text(verbatim: note.text)
                                .font(.ui(.subheadline))
                                .foregroundStyle(Trek.foreground)
                                .fixedSize(horizontal: false, vertical: true)
                                .textSelection(.enabled)
                            Text(BotLine.when(note.at, now: .now, calendar: .current)).font(.ui(.footnote)).foregroundStyle(Trek.muted)
                        }
                        Spacer(minLength: 6)
                        if note.pinned == true {
                            Image(symbol: TrekSymbol.pin, label: "Pinned")
                                .font(.system(size: 11))
                                .foregroundStyle(Trek.muted)
                        }
                    }
                    .padding(.vertical, 11)
                    .accessibilityElement(children: .combine)
                    Divider().overlay(Trek.border)
                }
            }
            .padding(.horizontal, 20)
            .readableWidth()
        }
        .background(Trek.background)
        .navigationTitle("\(name) remembers")
        .navigationBarTitleDisplayMode(.inline)
    }
}

/// What a bot was told: what it does when it runs, and its standing instructions, whole.
private struct BotTold: View {
    var page: BotPage?
    var name: String
    var computer: String

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                if let routine = page?.routine, !routine.isEmpty { part("When it runs", routine) }
                if let instructions = page?.instructions, !instructions.isEmpty { part("Always", instructions) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 20)
            .padding(.vertical, 12)
            .readableWidth()
        }
        .background(Trek.background)
        .navigationTitle("\(name) was told")
        .navigationBarTitleDisplayMode(.inline)
    }

    private func part(_ title: String, _ text: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            BotPageHeading(title)
            Text(verbatim: text)
                .font(.ui(.body))
                .foregroundStyle(Trek.foreground)
                .fixedSize(horizontal: false, vertical: true)
                .textSelection(.enabled)
        }
    }
}
