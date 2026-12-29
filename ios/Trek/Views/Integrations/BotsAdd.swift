import SwiftUI

/// Add a bot: one of Trek's own (New bot), or one connected from another platform (Connect).
struct AddBotView: View {
    var link: HostLink
    var list: BotsList
    /// Offers a new bot of Trek's own too. Off where this page is only for one that's elsewhere
    /// already.
    var own = true
    var added: (BotsList) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var done = false

    var body: some View {
        CardForm {
            if own, let trek = list.platforms.first(where: \.isTrek) {
                Section {
                    NavigationLink {
                        HireBotView(link: link, list: list) { finish($0) }
                    } label: {
                        SettingsLabel(title: "New bot", subtitle: trek.blurb, symbol: TrekSymbol.bots)
                    }
                } header: {
                    Text("Trek's own")
                }
            }
            Section {
                ForEach(list.platforms.filter { !$0.isTrek }) { p in
                    NavigationLink {
                        ConnectBotView(link: link, platform: p) { finish($0) }
                    } label: {
                        SettingsLabel(title: p.name, subtitle: p.blurb)
                    }
                }
            } header: {
                Text("Connect one")
            } footer: {
                Text(link.secretsLine).font(.ui(.footnote))
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(PageGround(color: Trek.grouped))
        .navigationTitle(own ? "Add a bot" : "Add one you have")
        .navigationBarTitleDisplayMode(.inline)
        // Added from a page further in: back to the list once that page has closed.
        .onChange(of: done) { _, now in if now { dismiss() } }
    }

    private func finish(_ after: BotsList) {
        added(after)
        Task {
            try? await Task.sleep(for: .milliseconds(450))
            done = true
        }
    }
}

/// New bot: a role to start from (its name, character and instructions), the agent it runs on,
/// and a schedule if it should run by itself, as the Mac's New bot has them.
struct HireBotView: View {
    var link: HostLink
    var list: BotsList
    var added: (BotsList) -> Void
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var role: BotRole?
    @State private var hire = BotHire()
    @State private var busy = false
    @State private var error: String?

    var body: some View {
        CardForm {
            Section {
                ForEach(list.roles) { r in
                    Button {
                        pick(r)
                    } label: {
                        HStack(spacing: 12) {
                            BotAvatar(hash: list.pal(r.pal), pal: r.pal, name: r.title, link: link, size: 38)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(r.title).foregroundStyle(Trek.foreground)
                                Text(r.blurb).font(.ui(.footnote)).foregroundStyle(Trek.muted)
                            }
                            Spacer()
                            if role?.key == r.key {
                                Image(systemName: "checkmark").foregroundStyle(Trek.done).fontWeight(.semibold)
                            }
                        }
                    }
                    .accessibilityAddTraits(role?.key == r.key ? .isSelected : [])
                }
            } header: {
                Text("Role")
            }

            if let role {
                Section {
                    TextField("Name", text: $hire.name)
                    TextField("Its role, under its name", text: $hire.role)
                    if !list.agents.isEmpty {
                        Picker("Runs on", selection: Binding(get: { hire.agent ?? list.agents[0].key }, set: { hire.agent = $0 })) {
                            ForEach(list.agents) { Text($0.name).tag($0.key) }
                        }
                    }
                } header: {
                    Text("Bot")
                }

                if !role.isStudyPartner {
                    Section {
                        TextField("What it should do, and how", text: $hire.instructions, axis: .vertical)
                            .lineLimit(3...10)
                    } header: {
                        Text("Standing instructions")
                    }
                }

                Section {
                    TextField("daily 09:00, weekdays 8:30, every 4h", text: $hire.schedule)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    if !hire.schedule.trimmingCharacters(in: .whitespaces).isEmpty {
                        TextField("What to do when it runs", text: $hire.routine, axis: .vertical)
                            .lineLimit(2...6)
                    }
                } header: {
                    Text("Schedule")
                } footer: {
                    Text(role.isStudyPartner
                         ? "Its guide and the study folder are set up on \(link.name), with its daily review on the schedule unless you write another."
                         : "Leave it empty and it works when you message it.")
                        .font(.ui(.footnote))
                }

                Section {
                    Button {
                        make()
                    } label: {
                        HStack {
                            Text("Make \(hire.name.isEmpty ? "bot" : hire.name)")
                            if busy { Spacer(); ProgressView() }
                        }
                    }
                    .disabled(hire.name.trimmingCharacters(in: .whitespaces).isEmpty || busy)
                    if let error {
                        Text(error).font(.ui(.footnote)).foregroundStyle(Trek.failed)
                    }
                }
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(PageGround(color: Trek.grouped))
        .navigationTitle("New bot")
        .navigationBarTitleDisplayMode(.inline)
    }

    private func pick(_ r: BotRole) {
        role = r
        hire.roleKey = r.key
        hire.name = r.name
        hire.role = r.key == "own" ? "" : r.title
        hire.instructions = r.instructions ?? ""
        hire.pal = r.pal
        if hire.agent == nil { hire.agent = list.agents.first?.key }
        error = nil
    }

    private func make() {
        busy = true
        error = nil
        model.hireBot(hire, on: link) { result in
            busy = false
            switch result {
            case .success(let after):
                model.show("Made \(hire.name)")
                added(after)
                dismiss()
            case .failure(let e):
                error = e.message
            }
        }
    }
}

/// Connect a bot from another platform: its credential checked on the Mac (MausBot: Allow pressed
/// in MausBot), then the account's bots to import, or one made by hand where it lists none.
struct ConnectBotView: View {
    var link: HostLink
    var platform: BotPlatform
    var added: (BotsList) -> Void
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var secret = ""
    @State private var endpoint = ""
    @State private var checking = false
    @State private var check: BotCheckReply?
    @State private var picked: Set<String> = []
    @State private var name = ""
    @State private var modelName = ""
    @State private var remoteId = ""
    @State private var adding = false
    @State private var addError: String?

    /// MausBot's Allow, waited for here at most this long (the Mac gives up a little before).
    private static let allowWait: Duration = .seconds(330)

    private var account: BotAccount? { check?.account }
    private var remotes: [BotRemote] { account?.bots ?? [] }
    private var canCheck: Bool {
        if platform.signsIn == true { return true }
        let typed = !secret.trimmingCharacters(in: .whitespaces).isEmpty || platform.credentialOptional == true
        let address = platform.endpoint == nil || !endpoint.trimmingCharacters(in: .whitespaces).isEmpty
        return typed && address && link.takesSecrets
    }

    var body: some View {
        CardForm {
            Section {
                if let credential = platform.credential {
                    SecretField(label: credential, text: $secret)
                }
                if let label = platform.endpoint {
                    TextField(label, text: $endpoint)
                        .keyboardType(.URL)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                }
                Button {
                    start()
                } label: {
                    HStack {
                        Text(platform.signsIn == true ? "Connect" : "Check")
                        if checking && check?.code == nil { Spacer(); ProgressView() }
                    }
                }
                .disabled(!canCheck || checking)
                PairAgainRow(link: link)
                if let page = platform.credentialPage.flatMap(URL.init(string:)) {
                    Link(platform.signsIn == true ? "Get \(platform.name)" : "Get one", destination: page)
                }
            } header: {
                Text(platform.name)
            } footer: {
                Text(platform.signsIn == true
                     ? "\(platform.blurb) Chat only."
                     : "\(platform.blurb) \(link.secretsLine)")
                    .font(.ui(.footnote))
            }

            if let code = check?.code, account == nil {
                Section {
                    Text(code)
                        .font(.code(.title2).weight(.semibold))
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .center)
                        .padding(.vertical, 6)
                    HStack(spacing: 10) {
                        ProgressView()
                        Text("Waiting for Allow…").foregroundStyle(Trek.muted)
                    }
                } header: {
                    Text("Allow Trek in \(platform.name)")
                } footer: {
                    Text("On \(link.name), \(platform.name) shows this code beside Allow. Check it matches, then press Allow.")
                        .font(.ui(.footnote))
                }
            }

            if let error = check?.error {
                Section {
                    Label(error, symbol: TrekSymbol.warning)
                        .foregroundStyle(Trek.failed)
                        .font(.ui(.subheadline))
                }
            }

            if let account {
                Section {
                    ForEach(remotes) { r in
                        let isAdded = r.added == true
                        Button {
                            if picked.contains(r.id) { picked.remove(r.id) } else { picked.insert(r.id) }
                        } label: {
                            HStack {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(r.name).foregroundStyle(Trek.foreground)
                                    if let d = r.detail, !d.isEmpty {
                                        Text(d).font(.ui(.footnote)).foregroundStyle(Trek.muted)
                                    }
                                }
                                Spacer()
                                if isAdded {
                                    Text("Added").font(.ui(.footnote)).foregroundStyle(Trek.muted)
                                } else {
                                    Image(systemName: picked.contains(r.id) ? "checkmark.circle.fill" : "circle")
                                        .foregroundStyle(picked.contains(r.id) ? Trek.done : Trek.muted)
                                }
                            }
                        }
                        .disabled(isAdded)
                    }
                    if remotes.isEmpty && platform.namesBot != false {
                        TextField("Name", text: $name)
                        if platform.picksModel == true {
                            TextField("Model", text: $modelName)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                            if let models = account.models, !models.isEmpty {
                                Text("It can use: \(models.prefix(8).joined(separator: ", "))\(models.count > 8 ? "…" : "")")
                                    .font(.ui(.footnote)).foregroundStyle(Trek.muted)
                            }
                        }
                        if let label = platform.remoteId {
                            TextField(label, text: $remoteId)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                        }
                    }
                    if !remotes.isEmpty || platform.namesBot != false {
                        Button {
                            add()
                        } label: {
                            HStack {
                                Text(addLabel)
                                if adding { Spacer(); ProgressView() }
                            }
                        }
                        .disabled(adding || (!remotes.isEmpty && picked.isEmpty) || (remotes.isEmpty && name.trimmingCharacters(in: .whitespaces).isEmpty))
                    }
                    if let addError {
                        Text(addError).font(.ui(.footnote)).foregroundStyle(Trek.failed)
                    }
                } header: {
                    Text(account.name)
                } footer: {
                    if let note = account.note { Text(note).font(.ui(.footnote)) }
                }
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(PageGround(color: Trek.grouped))
        .navigationTitle(platform.name)
        .navigationBarTitleDisplayMode(.inline)
        // MausBot: ask how its Allow stands until it's pressed, it fails, or the wait ends.
        .task(id: check?.code) {
            guard let id = check?.checkId, check?.code != nil, check?.account == nil else { return }
            let clock = ContinuousClock()
            let end = clock.now + Self.allowWait
            while !Task.isCancelled, clock.now < end {
                try? await Task.sleep(for: .seconds(2))
                guard !Task.isCancelled else { return }
                let now: BotCheckReply = await withCheckedContinuation { c in
                    model.checkBot(platform: nil, secret: nil, endpoint: nil, checkId: id, on: link) { c.resume(returning: $0) }
                }
                if now.account != nil || now.error != nil {
                    finishCheck(now)
                    return
                }
            }
            guard !Task.isCancelled else { return }
            checking = false
            check = BotCheckReply(checkId: id, error: "\(platform.name) wasn't allowed in time. Connect again, then press Allow there.")
        }
        // What was typed for a key isn't kept once the page goes.
        .onDisappear { secret = "" }
    }

    private var addLabel: String {
        if remotes.isEmpty { return "Add bot" }
        return picked.count == 1 ? "Add 1 bot" : "Add \(picked.count) bots"
    }

    private func start() {
        checking = true
        check = nil
        addError = nil
        let typed = secret.trimmingCharacters(in: .whitespacesAndNewlines)
        // Sent once; the Mac keeps it under the check until the bot is added.
        secret = ""
        model.checkBot(platform: platform.key, secret: platform.credential == nil ? nil : typed,
                       endpoint: endpoint.trimmingCharacters(in: .whitespaces), on: link) { reply in
            if reply.code != nil && reply.account == nil && reply.error == nil {
                check = reply
            } else {
                finishCheck(reply)
            }
        }
    }

    private func finishCheck(_ reply: BotCheckReply) {
        checking = false
        check = reply
        picked = Set((reply.account?.bots ?? []).filter { $0.added != true }.map(\.id))
        if let first = reply.account?.models?.first, modelName.isEmpty { modelName = first }
    }

    private func add() {
        guard let id = check?.checkId else { return }
        adding = true
        addError = nil
        model.addBots(checkId: id, remoteIds: Array(picked), name: name, model: modelName, remoteId: remoteId, on: link) { result in
            adding = false
            switch result {
            case .success(let after):
                model.show(remotes.isEmpty ? "Added \(name)" : picked.count == 1 ? "Added 1 bot" : "Added \(picked.count) bots")
                added(after)
                dismiss()
            case .failure(let e):
                addError = e.message
            }
        }
    }
}
