import AuthenticationServices
import SwiftUI

/// Settings › This iPhone › one service: the user's accounts there, each with how it stands and
/// what's used of it, and adding one by signing in or with a key.
struct ServiceView: View {
    var provider: PhoneProviderInfo
    @Environment(\.webAuthenticationSession) private var web
    @Environment(AppModel.self) private var model
    private var book: PhoneAccountBook { .shared }

    /// One more account is being added; `replacing`: a new key for this one instead.
    @State private var adding = false
    @State private var replacing: String?
    @State private var label = ""
    @State private var key = ""
    @State private var sync = false
    @State private var saveFailed = false
    @State private var renaming: AccountRename.Asked?
    @State private var removing: PhoneAccount?
    @FocusState private var editing: Bool

    private var accounts: [PhoneAccount] { book.of(provider.id) }
    private var locked: Bool { !model.allows(.deviceModels) }
    /// What the service calls what's pasted.
    private var noun: String { provider.noun }
    private var signingIn: Bool { book.signingIn == provider.id }

    var body: some View {
        ScrollViewReader { scroll in list(scroll) }
    }

    private func list(_ scroll: ScrollViewProxy) -> some View {
        List {
            Section {
                HStack(alignment: .top, spacing: 14) {
                    AgentGlyph(key: provider.id, size: 44)
                    VStack(alignment: .leading, spacing: 4) {
                        Text(provider.name).font(.ui(.title3).weight(.semibold)).accessibilityAddTraits(.isHeader)
                        Text(provider.blurb).font(.ui(.subheadline)).foregroundStyle(Trek.foreground)
                        if let detail = provider.detail, accounts.isEmpty || adding || replacing != nil {
                            Text(detail).font(.ui(.footnote)).foregroundStyle(Trek.muted)
                        }
                    }
                    .fixedSize(horizontal: false, vertical: true)
                }
                .padding(.vertical, 6)
                // Said before anything is pasted, not when it's saved.
                if locked, accounts.isEmpty {
                    PlusRow(feature: .deviceModels, words: provider.signsIn ? "Signing in comes with Trek Plus" : "Adding a key comes with Trek Plus")
                }
            }

            ForEach(accounts) { a in
                Section { card(a) } header: {
                    if a == accounts.first { Text(accounts.count > 1 ? "Accounts" : "Account") }
                }
            }

            if accounts.isEmpty || adding || replacing != nil {
                add
            } else {
                Section {
                    Button("Add another account") {
                        guard !locked else { return model.askForPlus(.deviceModels) }
                        if provider.takesKey { withAnimation { adding = true } } else { signIn(nil) }
                    }
                    .disabled(signingIn)
                    .accessibilityIdentifier("add-account")
                } footer: {
                    note
                }
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(Trek.grouped)
        .navigationTitle(provider.name)
        .navigationBarTitleDisplayMode(.inline)
        .modifier(AccountRename(asked: $renaming) { book.rename($0, $1) })
        .confirmationDialog(removing.map { "\($0.signedIn ? "Sign out of" : "Remove") “\(book.title($0))”?" } ?? "", isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }),
                            titleVisibility: .visible, presenting: removing) { a in
            Button(a.signedIn ? "Sign Out" : "Remove", role: .destructive) { Task { await book.remove(a) } }
        } message: { a in
            Text(removal(a))
        }
        .task {
            book.reload()
            for a in book.of(provider.id) where !a.ended {
                if book.checks[a.name] == nil { await book.check(a.name) }
                await book.readUsage(a.name)
            }
        }
        .onChange(of: accounts.map(\.name)) { old, new in
            if Self.formOver(was: old, now: new, replacing: replacing) { done() }
        }
        .onChange(of: replacing) { _, name in
            let now = accounts.map(\.name)
            if Self.formOver(was: now, now: now, replacing: name) { done() }
        }
        // What's to be filled in opens under the accounts: bring it up from behind the tab bar.
        .onChange(of: adding || replacing != nil) { _, open in
            guard open else { return }
            Task {
                try? await Task.sleep(for: .milliseconds(350))
                withAnimation { scroll.scrollTo(Self.form, anchor: .center) }
                editing = provider.takesKey && !provider.signsIn
            }
        }
        .onDisappear { book.notes[provider.id] = nil }
    }

    private static let form = "add-form"

    /// What's being typed has nowhere to go any more: an account was added, or the one getting a
    /// new key is gone.
    nonisolated static func formOver(was: [String], now: [String], replacing: String?) -> Bool {
        now.count > was.count || replacing.map { !now.contains($0) } ?? false
    }

    private func done() {
        withAnimation {
            adding = false
            replacing = nil
        }
        (label, key, sync) = ("", "", false)
        saveFailed = false
    }

    // MARK: An account

    private func card(_ a: PhoneAccount) -> some View {
        AccountCard(title: book.title(a), state: state(a), isDefault: accounts.count > 1 && a == accounts.first && !a.ended,
                    usage: a.ended ? nil : book.usage[a.name], week: PhoneTally.week(a.agentKey).words,
                    page: PhoneUsage.page(provider.id),
                    fix: !a.ended && !book.refused(a) ? nil : a.signedIn || !provider.takesKey ? "Sign in again" : "New \(noun)", fixing: signingIn,
                    runFix: { again(a) }) {
            Button("Rename…", systemImage: "pencil") { renaming = .init(id: a.name, now: a.label ?? "") }
            if accounts.count > 1, a != accounts.first, !a.ended {
                Button("Use for New Threads", systemImage: "square.and.pencil") { book.setDefault(a) }
            }
            if !a.ended {
                Button("Check Its Models", systemImage: "arrow.clockwise") {
                    Task {
                        await book.check(a.name)
                        await book.readUsage(a.name)
                    }
                }
            }
            // OpenRouter's sign-in gives an ordinary key of the user's.
            if !a.signedIn || provider.id == "openrouter", !a.ended {
                if PhoneKeys.canSync(a.name) {
                    Toggle("Sync with iCloud Keychain", systemImage: "icloud",
                           isOn: Binding(get: { PhoneKeys.isSynced(a.name) }, set: { PhoneKeys.setSynced($0, for: a.name) }))
                }
                Button("Replace \(noun.capitalized)…", systemImage: "key") { replace(a) }
            }
            if provider.signsIn, !a.ended {
                Button(a.signedIn ? "Sign In Again" : "Sign In Instead", systemImage: "person.crop.circle") { signIn(a.name) }
            }
            Divider()
            Button(a.signedIn ? "Sign Out…" : "Remove…", systemImage: a.signedIn ? "rectangle.portrait.and.arrow.right" : "trash", role: .destructive) { removing = a }
        }
    }

    private func state(_ a: PhoneAccount) -> AccountState {
        if a.ended { return .off("Not signed in") }
        if book.checking.contains(a.name) { return .busy("Reading its models…") }
        if book.out.contains(a.agentKey) { return .limit(resets: book.usage[a.name]?.resets) }
        switch book.checks[a.name] {
        case .refused(let why): return .refused(why)
        case .unchecked(let why): return .unknown(why)
        default: break
        }
        let n = PhoneModelLists.models(for: provider, account: a.name).count
        return n > 0 ? .ready("Ready · \(n) model\(n == 1 ? "" : "s")") : .unknown("Its models haven't been read yet")
    }

    private func again(_ a: PhoneAccount) {
        if a.signedIn || !provider.takesKey { signIn(a.name) } else { replace(a) }
    }

    /// A new key goes where the old one was: one that synced still does.
    private func replace(_ a: PhoneAccount) {
        sync = PhoneKeys.isSynced(a.name)
        withAnimation { replacing = a.name }
    }

    private func removal(_ a: PhoneAccount) -> String {
        let threads = "Its threads stay on this \(ThisDevice.noun); pick another model in them to carry on."
        return provider.id == "openrouter" ? "\(threads) The key itself stays in your OpenRouter account until you delete it there." : threads
    }

    // MARK: Adding

    @ViewBuilder private var add: some View {
        let more = !accounts.isEmpty
        if provider.signsIn, replacing == nil {
            Section {
                if more { nameField }
                ServiceSignInButton(glyph: "glyph-\(provider.id)", words: "Sign in with \(provider.name)", busy: signingIn) { signIn(nil) }
                    .padding(.vertical, 6)
                    .accessibilityIdentifier("\(provider.id)-sign-in")
            } header: {
                if more { Text("Another account") }
            } footer: {
                VStack(alignment: .leading, spacing: 8) {
                    note
                    Text(signInWords)
                }
                .font(.ui(.footnote))
            }
        }
        if provider.takesKey {
            Section {
                if more, !provider.signsIn, replacing == nil { nameField }
                SecureField(provider.keyPrompt, text: $key)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .textContentType(.password)
                    .focused($editing)
                    .onSubmit(save)
                    .accessibilityIdentifier("api-key")
                    .id(Self.form)
                if replacing.map(PhoneKeys.canSync) ?? true { Toggle("Sync with iCloud Keychain", isOn: $sync) }
                Button("Save \(noun)", action: save)
                    .disabled(key.trimmingCharacters(in: .whitespaces).isEmpty)
                if saveFailed {
                    Label("The Keychain didn't take the \(noun). Try again.", systemImage: "exclamationmark.triangle.fill")
                        .font(.ui(.footnote)).foregroundStyle(Trek.failed)
                }
                if let url = URL(string: provider.keysPage) {
                    Link("Get a \(noun) at \(url.host() ?? provider.keysPage)", destination: url)
                }
                if more { Button("Cancel", role: .cancel) { done() } }
            } header: {
                Text(replacing.flatMap { r in accounts.first { $0.name == r } }.map { "New \(noun) for \(book.title($0))" }
                     ?? (more && !provider.signsIn ? "Another account" : provider.signsIn ? "Or paste a \(noun)" : provider.pays == .plan ? "Your plan's \(noun)" : "API \(noun)"))
            } footer: {
                Text(sync
                     ? "Synced, end-to-end encrypted, to your other Apple devices with iCloud Keychain."
                     : "Kept in this \(ThisDevice.noun)'s Keychain only: not synced, not backed up. Never sent to a paired computer or to Trek.")
                    .font(.ui(.footnote))
            }
        }
    }

    private var nameField: some View {
        TextField("Name, like Work or Personal", text: $label)
            .accessibilityIdentifier("account-name")
    }

    @ViewBuilder private var note: some View {
        if let note = book.notes[provider.id] {
            let advice = book.advice[provider.id] == note
            Label(note, systemImage: advice ? "info.circle" : "exclamationmark.triangle.fill")
                .font(.ui(.footnote)).foregroundStyle(advice ? Trek.foreground : Trek.failed)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("account-note")
        }
    }

    private var signInWords: String {
        let kept = "Nothing to copy, and the sign-in stays in this \(ThisDevice.noun)'s Keychain."
        return switch provider.id {
        case HuggingFace.id: "Approve Trek on Hugging Face's page. Models run on your account's included credits, then at Hugging Face's prices. \(kept)"
        case "nanogpt": "Approve Trek on NanoGPT's page, with a spending cap if you like. Models run on your balance there. \(kept)"
        default: "Approve Trek on \(provider.name)'s page. Models run on your credits there. \(kept)"
        }
    }

    private func signIn(_ name: String?) {
        // Signing in is Plus: the paywall first, as it is for a key.
        guard !locked else { return model.askForPlus(.deviceModels) }
        let web = web
        let label = label
        Task {
            if await book.signIn(provider, again: name, label: name == nil ? label : "", web: web) != nil { done() }
        }
    }

    private func save() {
        guard !key.trimmingCharacters(in: .whitespaces).isEmpty else { return }
        // What was typed stays in the field behind the paywall.
        guard !locked else { return model.askForPlus(.deviceModels) }
        saveFailed = book.save(key, for: provider, in: replacing, label: label, synced: sync) == nil
        guard !saveFailed else { return }
        editing = false
        done()
    }
}
