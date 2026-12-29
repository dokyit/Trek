import SwiftUI

/// Bots on `link`, from wherever they're opened (Settings, the Bots place): the one spot that
/// picks their screen by what the computer serves (`HostLink.botChats`). One from before
/// `bot_chats` gets the page below, and is never asked for a chat or a bot's page.
struct BotsPlace: View {
    var link: HostLink

    var body: some View {
        if link.botChats {
            BotsHome(link: link).id(link.id)
        } else {
            BotsView(link: link)
        }
    }
}

/// Bots as the pane beside an iPad's sidebar. With one computer that serves them as chats, the
/// list and the picked bot's chat side by side (`BotsHome(beside:)`); else as anywhere.
struct BotsPane: View {
    @Environment(AppModel.self) private var model
    @Environment(\.sidebar) private var sidebar

    var body: some View {
        let serving = model.links.filter { !$0.isPhone && $0.serves(IntegrationKind.bots.feature) }
        let chats = serving.count == 1 ? serving.first.flatMap { $0.botChats ? $0 : nil } : nil
        Group {
            if let chats {
                BotsHome(link: chats, beside: true).id(chats.id)
            } else {
                NavigationStack { IntegrationPlace(kind: .bots).bringsSidebarBack() }
            }
        }
        // The computer whose bots stood side by side isn't the one shown any more (another
        // serves bots too now, or it was unpaired): the room its page took is the sidebar's again.
        .onChange(of: chats?.id) { old, _ in
            if old != nil { sidebar?.bringBack() }
        }
    }
}

/// The Mac's sidebar › Bots, as Settings has it: every bot with how it stands, each one's page
/// (on and off, its key again, take over, remove), and Add: one of Trek's own, or one connected
/// from another platform. Asked of `link`, and asked again while something is under way.
struct BotsView: View {
    var link: HostLink
    @Environment(AppModel.self) private var model
    @State private var list: BotsList?
    @State private var removing: BotRow?

    var body: some View {
        CardForm {
            Section {
                if let list {
                    if list.bots.isEmpty, list.muse == nil {
                        Text("No bots on \(link.name) yet.")
                            .foregroundStyle(Trek.muted)
                    }
                    if let muse = list.muse {
                        NavigationLink {
                            MuseView(link: link, list: $list)
                        } label: {
                            MuseRowLabel(muse: muse, link: link)
                        }
                    }
                    ForEach(list.bots) { bot in
                        NavigationLink {
                            BotDetailView(link: link, botId: bot.id, list: $list)
                        } label: {
                            BotRowLabel(bot: bot, platform: list.platform(bot.platform), link: link)
                        }
                        .swipeActions {
                            Button("Remove", role: .destructive) { removing = bot }
                        }
                    }
                } else {
                    MachineAsk(link: link, asking: "Asking your Mac…", ask: .bots) { load() }
                }
            } header: {
                Text("Bots")
            } footer: {
                // Not under Muse alone, which is none of these and has no pause.
                if list?.muse == nil || list?.bots.isEmpty == false {
                    Text("They work on \(link.name): Trek's own on its agents, the others where they live. Pause one to stop it reading and running.")
                        .font(.ui(.footnote))
                }
            }

            if let list {
                Section {
                    NavigationLink {
                        AddBotView(link: link, list: list) { self.list = $0 }
                    } label: {
                        SettingsLabel(title: "Add a bot…", subtitle: "One of Trek's own, or from Telegram, MausBot, Manus, an API", symbol: "plus")
                    }
                }
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(PageGround(color: Trek.grouped))
        .navigationTitle("Bots")
        .navigationSubtitle(link.name)
        .confirmationDialog(removing.map { "Remove \($0.name)?" } ?? "", isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }),
                            titleVisibility: .visible) {
            if let bot = removing {
                Button("Remove", role: .destructive) { remove(bot) }
            }
        } message: {
            Text(removing?.platform == "trek"
                 ? "Its threads stay, as any thread."
                 : "Trek forgets it and its key. It stays where it lives.")
        }
        .task { load() }
        .asksAgainOnConnect(link) { if list == nil { load() } }
        // While a pause or a take-over is under way at its platform, or Muse is on its way, ask
        // again until it's done.
        .task(id: moving) {
            guard moving else { return }
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(2))
                guard !Task.isCancelled else { return }
                load()
            }
        }
    }

    private var moving: Bool {
        list?.muse?.state == .connecting || list?.bots.contains { $0.busy == true || $0.state == .working } == true
    }

    private func load() {
        model.loadBots(on: link) { list = $0 }
    }

    private func remove(_ bot: BotRow) {
        model.botAction(.remove(bot.id), on: link) { after in
            if let after { list = after; model.show("Removed \(bot.name)") }
        }
    }
}

/// A bot's row: its picture, its name, where it lives, and how it stands.
struct BotRowLabel: View {
    var bot: BotRow
    var platform: BotPlatform?
    var link: HostLink

    var body: some View {
        HStack(spacing: 12) {
            BotAvatar(hash: bot.avatar, bot: bot.id, link: link)
            VStack(alignment: .leading, spacing: 3) {
                Text(bot.name).foregroundStyle(Trek.foreground)
                Text([platform?.isTrek == true ? nil : platform?.name, bot.detail].compactMap { $0?.isEmpty == false ? $0 : nil }
                        .joined(separator: " · "))
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.muted)
                    .lineLimit(1)
                if !bot.words.isEmpty {
                    StateLine(words: bot.words, tint: bot.state.tint)
                }
            }
            .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] }
        }
        .accessibilityElement(children: .combine)
    }
}

/// One bot's page: how it stands, on or off, its key again, take over, remove.
struct BotDetailView: View {
    var link: HostLink
    var botId: String
    @Binding var list: BotsList?
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var key = ""
    @State private var busy = false
    @State private var removing = false
    @State private var refreshGeneration = 0

    private var bot: BotRow? { list?.bots.first { $0.id == botId } }

    var body: some View {
        CardForm {
            if let bot {
                let platform = list?.platform(bot.platform)
                Section {
                    HStack(spacing: 14) {
                        BotAvatar(hash: bot.avatar, bot: bot.id, link: link, size: 52)
                        VStack(alignment: .leading, spacing: 3) {
                            Text(bot.name).font(.ui(.title3).weight(.semibold))
                            Text(platform?.isTrek == true ? "One of Trek's own" : "On \(platform?.name ?? bot.platform)")
                                .font(.ui(.footnote)).foregroundStyle(Trek.muted)
                            if let detail = bot.detail, !detail.isEmpty {
                                Text(detail).font(.ui(.footnote)).foregroundStyle(Trek.muted)
                            }
                        }
                    }
                    .padding(.vertical, 4)
                }

                Section {
                    HStack {
                        StateLine(words: bot.words.isEmpty ? "Ready" : bot.words, tint: bot.state.tint)
                        Spacer()
                        if bot.busy == true || busy { ProgressView() }
                    }
                    if bot.canPause == true {
                        Toggle(isOn: Binding(get: { bot.on }, set: { act($0 ? .resume(bot.id) : .pause(bot.id)) })) {
                            SettingsLabel(title: "On", subtitle: bot.on ? nil : "Paused: Trek doesn't read it or run its schedule", symbol: "power")
                        }
                        .tint(Trek.done)
                        .disabled(busy || bot.busy == true)
                    }
                    if bot.canTakeOver == true {
                        Button {
                            act(.takeOver(bot.id))
                        } label: {
                            SettingsLabel(title: "Take over", subtitle: "Make Trek the one that reads its messages", symbol: TrekSymbol.retry)
                        }
                        .disabled(busy)
                    }
                } header: {
                    Text("Status")
                }

                if let answer = bot.answer, !answer.isEmpty {
                    Section("Latest answer") {
                        Text(verbatim: answer)
                            .textSelection(.enabled)
                            .accessibilityIdentifier("bot-latest-answer")
                    }
                }

                if bot.state == .needsKey, let platform {
                    Section {
                        SecretField(label: platform.credential ?? "Key", text: $key)
                        Button("Save to \(link.name)") { saveKey(bot) }
                            .disabled(key.trimmingCharacters(in: .whitespaces).isEmpty || busy || !link.takesSecrets)
                        PairAgainRow(link: link)
                        if let page = platform.credentialPage.flatMap(URL.init(string:)) {
                            Link("Get one", destination: page)
                        }
                    } header: {
                        Text("Its key")
                    } footer: {
                        Text(link.secretsLine).font(.ui(.footnote))
                    }
                }

                if bot.state == .signedOut, let platform {
                    Section {
                        NavigationLink {
                            ConnectBotView(link: link, platform: platform) { self.list = $0 }
                        } label: {
                            SettingsLabel(title: "Connect \(platform.name) again", symbol: "link")
                        }
                    } footer: {
                        Text("Its chats stay; the bots take the new sign-in.").font(.ui(.footnote))
                    }
                }

                Section {
                    Button("Remove bot", role: .destructive) { removing = true }
                }
            } else if list != nil {
                Text("This bot isn't on \(link.name) any more.").foregroundStyle(Trek.muted)
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(PageGround(color: Trek.grouped))
        .navigationTitle(bot?.name ?? "Bot")
        .navigationBarTitleDisplayMode(.inline)
        .confirmationDialog("Remove \(bot?.name ?? "this bot")?", isPresented: $removing, titleVisibility: .visible) {
            Button("Remove", role: .destructive) {
                guard let bot else { return }
                act(.remove(bot.id)) { dismiss() }
            }
        }
        .task {
            // Keep answers arriving while this details page is open, including a late reply.
            while !Task.isCancelled {
                if !busy {
                    refreshGeneration += 1
                    let generation = refreshGeneration
                    model.loadBots(on: link) { after in
                        guard generation == refreshGeneration, !busy else { return }
                        list = after
                    }
                }
                try? await Task.sleep(for: .seconds(5))
            }
        }
        .onDisappear {
            key = ""
            refreshGeneration += 1
        }
    }

    private func act(_ action: BotAction, then: (() -> Void)? = nil) {
        refreshGeneration += 1
        busy = true
        model.botAction(action, on: link) { after in
            busy = false
            if let after {
                list = after
                then?()
            }
        }
    }

    private func saveKey(_ bot: BotRow) {
        let secret = key.trimmingCharacters(in: .whitespacesAndNewlines)
        key = ""
        act(.setKey(bot.id, secret: secret)) { model.show("Saved on \(link.name)") }
    }
}
