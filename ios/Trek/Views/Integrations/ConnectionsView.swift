import SwiftUI

/// The Mac's Settings › Connections: every server Trek's agents can reach with how it stands, each
/// one's page (sign in, sign out, its key again, on and off, remove), and Add from the catalog.
/// Asked of `link`, and asked again while one is checking or signing in.
struct ConnectionsView: View {
    var link: HostLink
    @Environment(AppModel.self) private var model
    @State private var list: ConnectionsList?
    @State private var removing: ConnectionRow?

    var body: some View {
        Form {
            Section {
                if let list {
                    if list.servers.isEmpty {
                        Text("Nothing connected on \(link.name) yet.")
                            .foregroundStyle(Trek.muted)
                    }
                    ForEach(list.servers) { row in
                        NavigationLink {
                            ConnectionDetailView(link: link, name: row.name, list: $list)
                        } label: {
                            ConnectionRowLabel(row: row, link: link)
                        }
                        .swipeActions {
                            Button("Remove", role: .destructive) { removing = row }
                            Button(row.on ? "Turn off" : "Turn on") { act(.setOn(row.name, !row.on)) }
                                .tint(Trek.muted)
                        }
                    }
                } else {
                    MachineAsk(link: link, asking: "Asking your Mac…", ask: .connections) { load() }
                }
            } header: {
                Text("Connections")
            } footer: {
                Text("Apps and services the agents on \(link.name) can use. Sign-ins and keys stay on \(link.name).")
                    .font(.ui(.footnote))
            }

            if list != nil {
                Section {
                    NavigationLink {
                        CatalogView(link: link) { list = $0 }
                    } label: {
                        SettingsLabel(title: "Add from the catalog…", subtitle: "Google Workspace, Microsoft 365, GitHub, Notion and more", symbol: "plus")
                    }
                }
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(Trek.grouped)
        .navigationTitle("Connections")
        .navigationSubtitle(link.name)
        .confirmationDialog(removing.map { "Remove \($0.title)?" } ?? "", isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }),
                            titleVisibility: .visible) {
            if let row = removing {
                Button("Remove", role: .destructive) { act(.remove(row.name), said: "Removed \(row.title)") }
            }
        } message: {
            Text("Trek forgets it, and its sign-in and keys on \(link.name).")
        }
        .task { load() }
        .asksAgainOnConnect(link) { if list == nil { load() } }
        .task(id: list?.servers.contains { $0.state.moving } ?? false) {
            guard list?.servers.contains(where: { $0.state.moving }) == true else { return }
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(2))
                guard !Task.isCancelled else { return }
                load()
            }
        }
    }

    private func load() {
        model.loadConnections(on: link) { list = $0 }
    }

    private func act(_ action: ConnectionAction, said: String? = nil) {
        model.connectionAction(action, on: link) { result in
            switch result {
            case .success(let after):
                list = after
                if let said { model.show(said) }
            case .failure(let e):
                model.show(e.message, error: true)
            }
        }
    }
}

/// A server's row: its logo, its name, and how it stands.
struct ConnectionRowLabel: View {
    var row: ConnectionRow
    var link: HostLink

    var body: some View {
        HStack(spacing: 12) {
            IntegrationLogo(hash: row.logo, entry: row.entry, name: row.title, link: link)
                .opacity(row.on ? 1 : 0.5)
            VStack(alignment: .leading, spacing: 3) {
                Text(row.title).foregroundStyle(Trek.foreground)
                if let summary = row.summary, !summary.isEmpty {
                    Text(summary)
                        .font(.ui(.footnote))
                        .foregroundStyle(Trek.muted)
                        .lineLimit(1)
                }
                StateLine(words: row.words, tint: row.state.tint)
            }
            .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] }
        }
        .accessibilityElement(children: .combine)
    }
}

/// One server's page: how it stands, its sign-in (a code to enter here, or the Mac's browser),
/// its keys again, on and off, check again, remove.
struct ConnectionDetailView: View {
    var link: HostLink
    var name: String
    @Binding var list: ConnectionsList?
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL
    @State private var values: [String] = []
    @State private var catalog: ConnectionCatalog?
    @State private var busy = false
    @State private var removing = false
    @State private var copied = false

    private var row: ConnectionRow? { list?.servers.first { $0.name == name } }
    private var entry: CatalogEntry? { catalog?.entry(row?.entry) }
    /// What a new key is asked as: the catalog's secret asks, or one key.
    private var asks: [CatalogAsk] {
        let secret = (entry?.asks ?? []).filter { $0.secret == true }
        return secret.isEmpty ? [CatalogAsk(label: "Key", hint: nil, secret: true, optional: false)] : secret
    }

    var body: some View {
        Form {
            if let row {
                Section {
                    HStack(spacing: 14) {
                        IntegrationLogo(hash: row.logo, entry: row.entry, name: row.title, link: link, size: 44)
                        VStack(alignment: .leading, spacing: 4) {
                            Text(row.title).font(.ui(.headline)).foregroundStyle(Trek.foreground)
                            StateLine(words: row.words, tint: row.state.tint)
                        }
                    }
                    if let detail = row.detail, !detail.isEmpty {
                        Text(detail)
                            .font(.ui(.subheadline))
                            .foregroundStyle(row.state == .error ? Trek.failed : Trek.muted)
                            .textSelection(.enabled)
                    }
                    Toggle("On", isOn: Binding(get: { row.on }, set: { act(.setOn(row.name, $0)) }))
                        .disabled(busy)
                } footer: {
                    if let summary = row.summary { Text(summary).font(.ui(.footnote)) }
                }

                if row.state == .signingIn, let step = row.signIn {
                    signInSection(row, step)
                }

                switch row.next.kind {
                case "sign_in":
                    Section {
                        Button("Sign in") { act(.signIn(row.name)) }.disabled(busy)
                    } footer: {
                        Text(entry?.access.kind == "device_code"
                             ? "You get a code to enter on its page, from here."
                             : "The sign-in opens in the browser on \(link.name), to finish there.")
                            .font(.ui(.footnote))
                    }
                case "add_key":
                    keySection(row)
                case "sign_out":
                    Section {
                        Button("Sign out", role: .destructive) { act(.signOut(row.name), said: "Signed out of \(row.title)") }
                            .disabled(busy)
                    }
                default:
                    EmptyView()
                }

                Section {
                    Button("Check again") { act(.check(row.name)) }.disabled(busy || row.state.moving)
                    if let docs = entry?.docs, let url = URL(string: docs) {
                        Link("About \(row.title)", destination: url)
                    }
                    Button("Remove", role: .destructive) { removing = true }.disabled(busy)
                }
            } else if list != nil {
                Text("\(name) is no longer on \(link.name).").foregroundStyle(Trek.muted)
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(Trek.grouped)
        .navigationTitle(row?.title ?? name)
        .navigationBarTitleDisplayMode(.inline)
        .confirmationDialog("Remove \(row?.title ?? name)?", isPresented: $removing, titleVisibility: .visible) {
            Button("Remove", role: .destructive) {
                act(.remove(name), said: "Removed \(row?.title ?? name)") { dismiss() }
            }
        } message: {
            Text("Trek forgets it, and its sign-in and keys on \(link.name).")
        }
        .task { model.loadCatalog(on: link) { catalog = $0 } }
        // A sign-in or check under way: ask again until it's done.
        .task(id: row?.state.moving ?? false) {
            guard row?.state.moving == true else { return }
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(2))
                guard !Task.isCancelled else { return }
                model.loadConnections(on: link) { list = $0 }
            }
        }
        .onDisappear { values = [] }
    }

    @ViewBuilder private func signInSection(_ row: ConnectionRow, _ step: SignInStep) -> some View {
        if let code = step.code {
            Section {
                HStack {
                    Text(code)
                        .font(.code(.title2).weight(.semibold))
                        .textSelection(.enabled)
                        .accessibilityLabel("Code \(code.map(String.init).joined(separator: " "))")
                    Spacer()
                    Button(copied ? "Copied" : "Copy") {
                        UIPasteboard.general.string = code
                        copied = true
                    }
                    .buttonStyle(.glass)
                }
                if let url = URL(string: step.url) {
                    Button {
                        UIPasteboard.general.string = code
                        openURL(url)
                    } label: {
                        Label("Open \(url.host() ?? step.url)", systemImage: "safari")
                    }
                }
                HStack(spacing: 10) {
                    ProgressView()
                    Text("Waiting for you to sign in…").foregroundStyle(Trek.muted)
                }
                Button("Cancel sign-in", role: .cancel) { act(.cancelSignIn(row.name)) }
            } header: {
                Text("Sign in")
            } footer: {
                Text("Open the page, enter the code and sign in. \(link.name) keeps the sign-in.")
                    .font(.ui(.footnote))
            }
        } else {
            Section {
                HStack(spacing: 10) {
                    Image(systemName: "macbook").foregroundStyle(Trek.foreground)
                    Text("Finish signing in on \(link.name): its browser has the page open.")
                        .foregroundStyle(Trek.foreground)
                }
                HStack(spacing: 10) {
                    ProgressView()
                    Text("Waiting for the sign-in…").foregroundStyle(Trek.muted)
                }
                Button("Cancel sign-in", role: .cancel) { act(.cancelSignIn(row.name)) }
            } header: {
                Text("Sign in")
            }
        }
    }

    @ViewBuilder private func keySection(_ row: ConnectionRow) -> some View {
        Section {
            ForEach(asks.indices, id: \.self) { i in
                SecretField(label: asks[i].label, text: Binding(
                    get: { i < values.count ? values[i] : "" },
                    set: { v in
                        while values.count <= i { values.append("") }
                        values[i] = v
                    }))
            }
            Button("Save to \(link.name)") {
                let typed = asks.indices.map { i in i < values.count ? values[i].trimmingCharacters(in: .whitespacesAndNewlines) : "" }
                values = []
                act(.setValues(row.name, values: typed), said: "Saved")
            }
            .disabled(busy || !link.takesSecrets || values.allSatisfy { $0.trimmingCharacters(in: .whitespaces).isEmpty })
        } header: {
            Text(row.next.from.map { "Key from \($0)" } ?? "Key")
        } footer: {
            Text(link.secretsLine).font(.ui(.footnote))
        }
    }

    private func act(_ action: ConnectionAction, said: String? = nil, then: (() -> Void)? = nil) {
        busy = true
        model.connectionAction(action, on: link) { result in
            busy = false
            switch result {
            case .success(let after):
                list = after
                if let said { model.show(said) }
                then?()
            case .failure(let e):
                model.show(e.message, error: true)
            }
        }
    }
}

/// The catalog: search, categories, and each listed server with whether it's added.
struct CatalogView: View {
    var link: HostLink
    var added: (ConnectionsList) -> Void
    @Environment(AppModel.self) private var model
    @State private var catalog: ConnectionCatalog?
    @State private var query = ""
    @State private var category: String?

    var body: some View {
        List {
            if let catalog {
                Section {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            chip("All", key: nil)
                            ForEach(catalog.categories) { chip($0.name, key: $0.key) }
                        }
                        .padding(.vertical, 2)
                    }
                    .listRowInsets(EdgeInsets(top: 6, leading: 12, bottom: 6, trailing: 12))
                    .listRowBackground(Color.clear)
                }

                let found = catalog.search(query, in: category)
                if query.isEmpty && category == nil {
                    let featured = catalog.featured.compactMap { catalog.entry($0) }
                    if !featured.isEmpty {
                        Section("Featured") { rows(featured) }
                    }
                    ForEach(catalog.categories) { c in
                        let inIt = found.filter { $0.category == c.key }
                        if !inIt.isEmpty { Section(c.name) { rows(inIt) } }
                    }
                } else if found.isEmpty {
                    Text("Nothing in the catalog matches.").foregroundStyle(Trek.muted)
                } else {
                    Section { rows(found) }
                }
            } else {
                MachineAsk(link: link, asking: "Asking your Mac…", ask: .catalog) { load() }
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(Trek.grouped)
        .searchable(text: $query, prompt: "Search the catalog")
        .navigationTitle("Catalog")
        .navigationBarTitleDisplayMode(.inline)
        .task { load() }
        .asksAgainOnConnect(link) { if catalog == nil { load() } }
    }

    private func load() {
        model.loadCatalog(on: link) { catalog = $0 }
    }

    private func chip(_ title: String, key: String?) -> some View {
        let on = category == key
        return Button(title) { category = key }
            .font(.ui(.subheadline).weight(on ? .semibold : .regular))
            .buttonStyle(.glass)
            .tint(on ? Trek.foreground : nil)
            .accessibilityAddTraits(on ? .isSelected : [])
    }

    @ViewBuilder private func rows(_ entries: [CatalogEntry]) -> some View {
        ForEach(entries) { e in
            NavigationLink {
                CatalogEntryView(link: link, entry: e) { after in
                    added(after)
                    model.loadCatalog(on: link) { catalog = $0 }
                }
            } label: {
                HStack(spacing: 12) {
                    IntegrationLogo(hash: e.logo, entry: e.id, name: e.name, link: link)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(e.name).foregroundStyle(Trek.foreground)
                        Text(e.about)
                            .font(.ui(.footnote))
                            .foregroundStyle(Trek.muted)
                            .lineLimit(2)
                    }
                    Spacer(minLength: 6)
                    if e.added == true {
                        Text("Added").font(.ui(.footnote)).foregroundStyle(Trek.muted)
                    }
                }
                .accessibilityElement(children: .combine)
            }
        }
    }
}

/// A listed server: what it is, how it lets Trek in, what it asks for, and Add.
struct CatalogEntryView: View {
    var link: HostLink
    var entry: CatalogEntry
    var added: (ConnectionsList) -> Void
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var values: [String] = []
    @State private var clientId = ""
    @State private var clientSecret = ""
    @State private var clientSaved = false
    @State private var busy = false
    @State private var error: String?

    private var asks: [CatalogAsk] { entry.asks ?? [] }
    private var needsClient: Bool { entry.access.needsClient && !clientSaved }
    private var asksSecret: Bool { asks.contains { $0.secret == true } }
    private var ready: Bool {
        !needsClient && asks.indices.allSatisfy { i in
            asks[i].optional == true || !(i < values.count ? values[i] : "").trimmingCharacters(in: .whitespaces).isEmpty
        }
    }

    var body: some View {
        Form {
            Section {
                HStack(spacing: 14) {
                    IntegrationLogo(hash: entry.logo, entry: entry.id, name: entry.name, link: link, size: 44)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(entry.name).font(.ui(.headline)).foregroundStyle(Trek.foreground)
                        Text(entry.about).font(.ui(.subheadline)).foregroundStyle(Trek.muted)
                    }
                }
                Text(accessLine).font(.ui(.subheadline)).foregroundStyle(Trek.foreground)
                if let note = entry.note, !note.isEmpty {
                    Text(note).font(.ui(.footnote)).foregroundStyle(Trek.muted)
                }
                if let url = URL(string: entry.docs) {
                    Link("About \(entry.name)", destination: url)
                }
            }

            if needsClient {
                clientSection
            }

            if !asks.isEmpty {
                Section {
                    ForEach(asks.indices, id: \.self) { i in
                        let ask = asks[i]
                        let text = Binding(
                            get: { i < values.count ? values[i] : "" },
                            set: { v in
                                while values.count <= i { values.append("") }
                                values[i] = v
                            })
                        VStack(alignment: .leading, spacing: 4) {
                            if ask.secret == true {
                                SecretField(label: ask.label + (ask.optional == true ? " (optional)" : ""), text: text)
                            } else {
                                TextField(ask.label + (ask.optional == true ? " (optional)" : ""), text: text)
                                    .textInputAutocapitalization(.never)
                                    .autocorrectionDisabled()
                            }
                            if let hint = ask.hint, !hint.isEmpty {
                                Text(hint).font(.ui(.caption)).foregroundStyle(Trek.muted)
                            }
                        }
                    }
                } header: {
                    Text("It asks for")
                } footer: {
                    if asksSecret { Text(link.secretsLine).font(.ui(.footnote)) }
                }
            }

            Section {
                Button {
                    add()
                } label: {
                    HStack {
                        Text(entry.added == true ? "Added" : "Add \(entry.name)")
                        if busy { Spacer(); ProgressView() }
                    }
                }
                .disabled(entry.added == true || !ready || busy || (asksSecret && !link.takesSecrets))
                if let error {
                    Text(error).font(.ui(.footnote)).foregroundStyle(Trek.failed)
                }
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(Trek.grouped)
        .navigationTitle(entry.name)
        .navigationBarTitleDisplayMode(.inline)
        .onDisappear {
            values = []
            clientSecret = ""
        }
    }

    private var accessLine: String {
        let a = entry.access
        switch a.kind {
        case "sign_in": return "You sign in once it's added."
        case "device_code": return "You sign in with a code once it's added: here, or on \(link.name)."
        case "open": return "Nothing to sign in to."
        case "token": return a.from.map { "It needs a key from \($0)." } ?? "It needs a key."
        case "cli": return a.login.map { "It uses the sign-in of \($0) on \(link.name)." } ?? "It uses a sign-in on \(link.name)."
        case "own_client":
            if a.hasClient == true || clientSaved { return "You sign in once it's added, with your own \(a.vendorName ?? "app") client." }
            return "It signs in with your own \(a.vendorName ?? "app") client: set one up once, then every \(a.vendorName ?? "such") connection uses it."
        default: return ""
        }
    }

    private var clientSection: some View {
        Section {
            ForEach(Array((entry.access.steps ?? []).enumerated()), id: \.offset) { i, step in
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text("\(i + 1).").foregroundStyle(Trek.muted).monospacedDigit()
                    Text(step).foregroundStyle(Trek.foreground)
                }
                .font(.ui(.subheadline))
            }
            if let console = entry.access.console.flatMap(URL.init(string:)) {
                Link("Open \(console.host() ?? "the console")", destination: console)
            }
            TextField("Client ID", text: $clientId)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
            SecretField(label: "Client secret", text: $clientSecret)
            Button("Save to \(link.name)") { saveClient() }
                .disabled(busy || !link.takesSecrets
                          || clientId.trimmingCharacters(in: .whitespaces).isEmpty
                          || clientSecret.trimmingCharacters(in: .whitespaces).isEmpty)
        } header: {
            Text("Your \(entry.access.vendorName ?? "") client")
        } footer: {
            Text([entry.access.otherwise, link.secretsLine].compactMap { $0 }.joined(separator: " "))
                .font(.ui(.footnote))
        }
    }

    private func saveClient() {
        guard let vendor = entry.access.vendor else { return }
        busy = true
        error = nil
        let id = clientId.trimmingCharacters(in: .whitespacesAndNewlines)
        let secret = clientSecret.trimmingCharacters(in: .whitespacesAndNewlines)
        clientSecret = ""
        model.connectionAction(.setClient(vendor: vendor, entryId: entry.id, clientId: id, clientSecret: secret), on: link) { result in
            busy = false
            switch result {
            // The Mac keeps the client, adds the server and opens its sign-in in its browser.
            case .success(let after):
                clientSaved = true
                model.show("Added \(entry.name): finish signing in on \(link.name)")
                added(after)
                dismiss()
            case .failure(let e): error = e.message
            }
        }
    }

    private func add() {
        busy = true
        error = nil
        let typed = asks.indices.map { i in i < values.count ? values[i].trimmingCharacters(in: .whitespacesAndNewlines) : "" }
        model.connectionAction(.add(entryId: entry.id, values: typed), on: link) { result in
            busy = false
            switch result {
            case .success(let after):
                values = []
                model.show("Added \(entry.name)")
                added(after)
                dismiss()
            case .failure(let e):
                error = e.message
            }
        }
    }
}
