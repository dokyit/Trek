import AuthenticationServices
import SwiftUI

// The accounts of Connections: Google's apps by whose they are, and any app signed in to twice.
// One account is one sign-in on the Mac, with a switch for each app. Another account is always
// one tap away, at the end of its group.

/// A group's accounts, the sign-ins to another on their way, and Add account.
struct ConnectionGroupSection: View {
    var group: ConnectionGroup
    var link: HostLink
    /// What's being done now, its sign-in here with it.
    var doing: ConnectionAction?
    var focus: AccessibilityFocusState<ConnectionAction?>.Binding
    @Binding var list: ConnectionsList?
    var act: (ConnectionAction) -> Void

    private var add: ConnectionAction { .addAccount(group: group.id, apps: []) }

    var body: some View {
        Section {
            ForEach(group.accounts) { account in
                NavigationLink {
                    ConnectionAccountView(link: link, name: account.name, list: $list)
                } label: {
                    ConnectionAccountLabel(account: account, link: link)
                }
                .swipeActions {
                    Button(account.on ? "Turn off" : "Turn on") { act(.accountOn(account.name, !account.on)) }
                        .tint(Trek.muted)
                }
            }
            if group.finding {
                Text("Finding out whose these are…").foregroundStyle(Trek.muted)
            }
            ForEach(group.adding) { adding in
                ConnectionAddingRow(adding: adding, link: link, focus: focus, act: act).disabled(doing != nil)
            }
            if group.canAdd {
                Button { act(add) } label: {
                    HStack {
                        Label("Add account", systemImage: "plus")
                        if doing == add { Spacer(); ProgressView() }
                    }
                }
                .disabled(doing != nil)
                .accessibilityLabel("Add a \(group.name) account")
                .accessibilityFocused(focus, equals: add)
            } else {
                NavigationLink {
                    GroupSetUpView(link: link, group: group.id) { list = $0 }
                } label: {
                    Label("Add account", systemImage: "plus")
                }
                .accessibilityLabel("Add a \(group.name) account")
            }
        } header: {
            Text(group.name)
        }
    }
}

/// An account's row: its address, the apps it has (those that are off, faded) and what it needs,
/// if anything.
struct ConnectionAccountLabel: View {
    var account: ConnectionAccount
    var link: HostLink

    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            Text(account.title)
                .foregroundStyle(account.on ? Trek.foreground : Trek.muted)
                .lineLimit(1)
                .truncationMode(.middle)
            if let apps = account.apps, !apps.isEmpty {
                HStack(spacing: 6) {
                    ForEach(apps) { app in
                        IntegrationLogo(hash: app.logo, entry: app.entry, name: app.title, link: link, size: 20)
                            .saturation(app.on ? 1 : 0)
                            .opacity(app.on ? 1 : 0.3)
                    }
                }
            }
            if let words = account.words, !words.isEmpty {
                StateLine(words: words, tint: account.state.tint)
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(spoken)
    }

    private var spoken: String {
        let on = (account.apps ?? []).filter(\.on).map(\.title)
        return [account.title, on.isEmpty ? (account.on ? nil : "Off") : on.joined(separator: ", "), account.words]
            .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: ". ")
    }
}

/// A sign-in to another account: where it's finished, or why it failed.
struct ConnectionAddingRow: View {
    var adding: ConnectionAdding
    var link: HostLink
    var focus: AccessibilityFocusState<ConnectionAction?>.Binding
    var act: (ConnectionAction) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("New account").foregroundStyle(Trek.foreground)
                .accessibilityFocused(focus, equals: .retryAccount(key: adding.key))
            // With no page open on the computer it's being signed in to on a phone, as it says.
            StateLine(words: adding.failed == true || (link.signsInHere && adding.signIn == nil)
                          ? adding.words : "Finish signing in on \(link.name)",
                      tint: adding.failed == true ? Trek.failed : Trek.needsYou, whole: true)
            if adding.otherClient != nil { BlockedLine() }
            CardFlow(spacing: 8, lineSpacing: 8) {
                if let other = adding.otherClient {
                    Button(other) { act(.otherClient(key: adding.key)) }
                }
                if adding.failed == true {
                    Button("Try again") { act(.retryAccount(key: adding.key)) }
                }
                Button("Cancel") { act(.cancelAccount(key: adding.key)) }
            }
            .buttonStyle(.glass)
            .font(.ui(.subheadline))
            .padding(.top, 2)
        }
        .padding(.vertical, 2)
    }
}

/// Why there's another client to sign in as.
struct BlockedLine: View {
    var body: some View {
        Text("Blocked on Google's page? It may let in only the other client.")
            .font(.ui(.footnote))
            .foregroundStyle(Trek.muted)
            .fixedSize(horizontal: false, vertical: true)
    }
}

/// One account's page: on and off, each app with its switch, and its one sign-in.
struct ConnectionAccountView: View {
    var link: HostLink
    var name: String
    @Binding var list: ConnectionsList?
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var busy = false
    @State private var removing = false
    /// Where VoiceOver goes on once a sign-in's page has closed.
    @AccessibilityFocusState private var focus: ConnectionAction?
    @Environment(\.webAuthenticationSession) private var web

    private var account: ConnectionAccount? { list?.account(name) }
    private var group: ConnectionGroup? {
        list?.groups.first { $0.accounts.contains { $0.name == account?.name } }
    }

    var body: some View {
        CardForm {
            if let account, let group {
                Section {
                    if let words = account.words, !words.isEmpty {
                        StateLine(words: words, tint: account.state.tint, whole: true)
                    }
                    Toggle("On", isOn: Binding(get: { account.on }, set: { act(.accountOn(account.name, $0)) }))
                        .disabled(busy)
                }

                if account.state == .signingIn, !busy {
                    SignInStepSection(step: account.signIn, link: link) { act(.cancelAccount(key: account.key ?? account.name)) }
                }

                if let other = account.otherClient, !busy {
                    Section {
                        Button(other) { act(.otherClient(key: account.key ?? account.name)) }
                    } footer: {
                        BlockedLine()
                    }
                }

                if let apps = account.apps, !apps.isEmpty {
                    Section {
                        ForEach(apps) { app in
                            Toggle(isOn: Binding(get: { app.on }, set: { act(.appOn(account.name, entryId: app.entry, $0)) })) {
                                HStack(spacing: 12) {
                                    IntegrationLogo(hash: app.logo, entry: app.entry, name: app.title, link: link, size: 28)
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(app.title).foregroundStyle(Trek.foreground)
                                        if let words = app.words, !words.isEmpty {
                                            Text(words)
                                                .font(.ui(.footnote))
                                                .foregroundStyle(app.refused == true ? Trek.needsYou : Trek.muted)
                                        }
                                    }
                                }
                            }
                            .disabled(busy || account.state == .signingIn)
                            .accessibilityFocused($focus, equals: .appOn(account.name, entryId: app.entry, true))
                        }
                    } header: {
                        Text("\(group.name) apps")
                    } footer: {
                        Text("An app \(account.title) hasn't allowed yet asks \(link.signsInHere ? "here" : "on \(link.name)") when you turn it on.")
                            .font(.ui(.footnote))
                    }
                }

                Section {
                    Button("Check it works") { act(.checkAccount(account.name)) }
                        .disabled(busy || !account.on || account.state.moving)
                    Button(account.state == .needsSignIn ? "Sign in" : "Sign in again") { act(.accountSignIn(account.name)) }
                        .disabled(busy || account.state == .signingIn)
                        .accessibilityFocused($focus, equals: .accountSignIn(account.name))
                    Button("Remove account", role: .destructive) { removing = true }.disabled(busy)
                }
            } else if list != nil {
                Text("That account is no longer on \(link.name).").foregroundStyle(Trek.muted)
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(PageGround(color: Trek.grouped))
        .navigationTitle(account?.title ?? "Account")
        .navigationBarTitleDisplayMode(.inline)
        .confirmationDialog("Remove \(account?.title ?? "this account")?", isPresented: $removing, titleVisibility: .visible) {
            Button("Remove", role: .destructive) {
                guard let account else { return }
                act(.removeAccount(account.name), said: "Removed \(account.title)") { dismiss() }
            }
        } message: {
            Text("Trek forgets it, and its sign-in on \(link.name).")
        }
        .task(id: list?.moving ?? false) {
            guard list?.moving == true else { return }
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(2))
                guard !Task.isCancelled else { return }
                model.loadConnections(on: link) { list = $0 }
            }
        }
    }

    private func act(_ action: ConnectionAction, said: String? = nil, then: (() -> Void)? = nil) {
        busy = true
        let before = list
        model.connect(action, on: link, web: web) { went in
            busy = false
            if let after = went.list { list = after }
            model.say(went, since: before, said: said)
            if action.maySignIn {
                AfterSheet.place {
                    if case .appOn = action { focus = action } else { focus = .accountSignIn(name) }
                }
            }
            if went.why == nil { then?() }
        }
    }
}

/// A sign-in under way: a code to enter here, the Mac's browser, or another phone (no step).
struct SignInStepSection: View {
    var step: SignInStep?
    var link: HostLink
    var cancel: () -> Void
    @Environment(\.openURL) private var openURL
    @State private var copied = false

    var body: some View {
        if let step, let code = step.code {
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
                Button("Cancel sign-in", role: .cancel, action: cancel)
            } header: {
                Text("Sign in")
            } footer: {
                Text("Open the page, enter the code and sign in. \(link.name) keeps the sign-in.")
                    .font(.ui(.footnote))
            }
        } else {
            Section {
                if step != nil {
                    HStack(spacing: 10) {
                        Image(symbol: TrekSymbol.computer).foregroundStyle(Trek.foreground)
                        Text("Finish signing in on \(link.name): its browser has the page open.")
                            .foregroundStyle(Trek.foreground)
                    }
                }
                HStack(spacing: 10) {
                    ProgressView()
                    Text("Waiting for the sign-in…").foregroundStyle(Trek.muted)
                }
                Button("Cancel sign-in", role: .cancel, action: cancel)
            } header: {
                Text("Sign in")
            }
        }
    }
}

/// One of a group's apps in the catalog (Gmail): in the accounts that are here, its switch; and
/// another account, for the apps picked, with one sign-in for them all.
struct CatalogGroupView: View {
    var link: HostLink
    var entry: CatalogEntry
    /// Every app of the group, in the catalog's order.
    var apps: [CatalogEntry]
    var changed: (ConnectionsList) -> Void
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var list: ConnectionsList?
    @State private var picked: Set<String> = []
    @State private var busy = false
    @State private var error: String?
    @Environment(\.webAuthenticationSession) private var web

    private var accounts: [ConnectionAccount] { list?.group(entry.group)?.accounts ?? [] }
    private var family: String { entry.access.vendorName ?? "Google" }

    var body: some View {
        CardForm {
            Section {
                HStack(spacing: 14) {
                    IntegrationLogo(hash: entry.logo, entry: entry.id, name: entry.name, link: link, size: 44)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(entry.name).font(.ui(.headline)).foregroundStyle(Trek.foreground)
                        Text(entry.about).font(.ui(.subheadline)).foregroundStyle(Trek.muted)
                    }
                }
                if let url = URL(string: entry.docs) {
                    Link("About \(entry.name)", destination: url)
                }
            }

            if !accounts.isEmpty {
                Section("\(entry.name) in your accounts") {
                    ForEach(accounts) { account in
                        let on = account.apps?.first { $0.entry == entry.id }?.on ?? false
                        Toggle(isOn: Binding(get: { on }, set: { act(.appOn(account.name, entryId: entry.id, $0)) })) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(account.title).lineLimit(1).truncationMode(.middle)
                                if let words = account.words, !words.isEmpty {
                                    StateLine(words: words, tint: account.state.tint)
                                }
                            }
                        }
                        .disabled(busy || account.state == .signingIn)
                    }
                }
            }

            Section {
                ForEach(apps) { app in
                    Button {
                        if picked.contains(app.id) { picked.remove(app.id) } else { picked.insert(app.id) }
                    } label: {
                        HStack(spacing: 12) {
                            IntegrationLogo(hash: app.logo, entry: app.id, name: app.name, link: link, size: 28)
                            Text(app.name).foregroundStyle(Trek.foreground)
                            Spacer()
                            Image(systemName: picked.contains(app.id) ? "checkmark.circle.fill" : "circle")
                                .foregroundStyle(picked.contains(app.id) ? Trek.accent : Trek.muted)
                        }
                    }
                    .accessibilityAddTraits(picked.contains(app.id) ? .isSelected : [])
                }
            } header: {
                Text(accounts.isEmpty ? "One sign-in for" : "Another account, for")
            }

            Section {
                SignInButton("Sign in with \(family)", busy: busy) {
                    let asked = apps.map(\.id).filter(picked.contains)
                    act(.addAccount(group: entry.group ?? "", apps: asked), said: "Finish signing in on \(link.name)") { dismiss() }
                }
                .disabled(picked.isEmpty || entry.group == nil)
                if let error {
                    Text(error).font(.ui(.footnote)).foregroundStyle(Trek.failed)
                }
            } footer: {
                Text(link.signInLine).font(.ui(.footnote))
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(PageGround(color: Trek.grouped))
        .navigationTitle(entry.name)
        .navigationBarTitleDisplayMode(.inline)
        .onAppear { if picked.isEmpty { picked = Set(apps.map(\.id)) } }
        .task { model.loadConnections(on: link) { list = $0 } }
        .task(id: list?.moving ?? false) {
            guard list?.moving == true else { return }
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(2))
                guard !Task.isCancelled else { return }
                model.loadConnections(on: link) { list = $0; changed($0) }
            }
        }
    }

    private func act(_ action: ConnectionAction, said: String? = nil, then: (() -> Void)? = nil) {
        busy = true
        error = nil
        let before = list
        model.connect(action, on: link, web: web) { went in
            busy = false
            if let after = went.list {
                list = after
                changed(after)
            }
            if let why = went.why {
                error = why
                model.announce(why, error: true, after: AfterSheet.words)
            } else {
                model.say(went, since: before, said: said)
                // A sheet that was closed leaves the page as it was.
                if went.signIn != .closed { then?() }
            }
        }
    }
}

/// Add account where the Mac has nothing to sign in as yet: the page of the group's first app,
/// which says what to make and takes it.
struct GroupSetUpView: View {
    var link: HostLink
    var group: String
    var added: (ConnectionsList) -> Void
    @Environment(AppModel.self) private var model
    @State private var catalog: ConnectionCatalog?

    var body: some View {
        Group {
            if let entry = catalog?.entries.first(where: { $0.group == group }) {
                CatalogEntryView(link: link, entry: entry, added: added)
            } else {
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity).background(PageGround(color: Trek.grouped))
            }
        }
        .task { model.loadCatalog(on: link) { catalog = $0 } }
    }
}
