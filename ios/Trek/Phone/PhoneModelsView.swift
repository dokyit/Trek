import AuthenticationServices
import SwiftUI
#if canImport(FoundationModels)
import FoundationModels
#endif

/// Settings › This iPhone › Models: what threads on this phone can use. Apple's on-device model
/// where the phone has it, models downloaded from Hugging Face, OpenRouter's sign-in, and each
/// provider the desktop calls with a key (kept in the Keychain).
struct PhoneModelsView: View {
    @Environment(AppModel.self) private var model
    @State private var keys: Set<String> = Set(PhoneCatalog.providers.map(\.id).filter(PhoneKeys.has))
    private var store: LocalModelStore { .shared }

    var body: some View {
        List {
            Section {
                if let onDevice = OnDeviceStatus.current {
                    HStack(spacing: 14) {
                        AgentGlyph(key: PhoneAgents.onDevice, size: 30)
                        VStack(alignment: .leading, spacing: 3) {
                            Text("Apple Intelligence").font(.ui(.headline))
                            Text(onDevice.words).font(.ui(.subheadline)).foregroundStyle(Trek.muted)
                        }
                        Spacer()
                        if onDevice == .ready {
                            Image(systemName: "checkmark.circle.fill").foregroundStyle(Trek.done)
                        }
                    }
                    .padding(.vertical, 2)
                    if onDevice == .turnedOff, let url = URL(string: UIApplication.openSettingsURLString) {
                        Link("Open Settings", destination: url)
                    }
                }
                NavigationLink {
                    LocalModelsView()
                } label: {
                    HStack(spacing: 14) {
                        AgentGlyph(key: PhoneAgents.local, size: 30)
                        VStack(alignment: .leading, spacing: 3) {
                            Text("Local models").font(.ui(.headline))
                            Text(localWords).font(.ui(.subheadline)).foregroundStyle(Trek.muted)
                        }
                    }
                    .padding(.vertical, 2)
                }
                .accessibilityIdentifier("local-models")
            } header: {
                Text("On this \(ThisDevice.noun)")
            } footer: {
                Text("They work offline, and the conversation stays on this \(ThisDevice.noun).\(plusWords)")
                    .font(.ui(.footnote))
            }

            Section {
                ForEach(PhoneCatalog.providers) { p in
                    NavigationLink {
                        ProviderKeyView(provider: p, saved: keys.contains(p.id))
                    } label: {
                        HStack(spacing: 14) {
                            AgentGlyph(key: p.id, size: 30)
                            VStack(alignment: .leading, spacing: 3) {
                                Text(p.name).font(.ui(.headline))
                                Text(keys.contains(p.id) ? savedWords(p) : p.blurb)
                                    .font(.ui(.subheadline)).foregroundStyle(Trek.muted)
                                    .lineLimit(2)
                            }
                            Spacer()
                            if keys.contains(p.id) {
                                Image(systemName: "checkmark.circle.fill").foregroundStyle(Trek.done)
                                    .accessibilityLabel("Set up")
                            }
                        }
                        .padding(.vertical, 2)
                    }
                    .accessibilityIdentifier("provider-\(p.id)")
                }
            } header: {
                Text("Providers")
            } footer: {
                Text("With your own key, or OpenRouter's sign-in. Words go from this \(ThisDevice.noun) straight to the provider, never through Trek; it bills your account.")
                    .font(.ui(.footnote))
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(Trek.grouped)
        .navigationTitle(ThisDevice.name)
        .onReceive(NotificationCenter.default.publisher(for: PhoneKeys.changed)) { _ in
            keys = Set(PhoneCatalog.providers.map(\.id).filter(PhoneKeys.has))
        }
        .onAppear {
            store.refresh()
            keys = Set(PhoneCatalog.providers.map(\.id).filter(PhoneKeys.has))
        }
    }

    /// Said to Free: what comes with Plus here. Everything is shown either way.
    private var plusWords: String {
        model.allows(.deviceModels) ? "" : " Local models and providers come with Trek Plus; Apple Intelligence doesn't need it."
    }

    private var localWords: String {
        let ready = LocalModels.catalogue.filter { store.state($0) == .ready }
        if let busy = LocalModels.catalogue.first(where: { store.state($0).isActive }) { return "Downloading \(busy.name)…" }
        if ready.isEmpty { return "Download a model from Hugging Face to run here" }
        return "\(ready.count) downloaded · \(LocalModels.size(store.totalSize))"
    }

    private func savedWords(_ p: PhoneProviderInfo) -> String {
        let n = PhoneModelLists.models(for: p).count
        let synced = PhoneKeys.isSynced(p.id) ? " · iCloud Keychain" : ""
        return (n > 0 ? "\(n) model\(n == 1 ? "" : "s")" : "Key saved") + synced
    }
}

/// One provider's key: paste it (or sign in, for OpenRouter), choose whether it syncs with
/// iCloud Keychain, see that it works, remove it.
struct ProviderKeyView: View {
    var provider: PhoneProviderInfo
    @State var saved: Bool
    @State private var key = ""
    @State private var sync = false
    @State private var synced = false
    @State private var check: PhoneKeyCheck?
    @State private var checking = false
    @State private var saveFailed = false
    @State private var removeFailed = false
    @State private var signInError: String?
    @State private var signingIn = false
    @FocusState private var editing: Bool
    @Environment(\.webAuthenticationSession) private var webAuth
    @Environment(AppModel.self) private var model

    var body: some View {
        List {
            Section {
                HStack(spacing: 14) {
                    AgentGlyph(key: provider.id, size: 40)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(provider.name).font(.ui(.title3).weight(.semibold))
                        Text(provider.blurb).font(.ui(.subheadline)).foregroundStyle(Trek.muted)
                    }
                }
                .padding(.vertical, 4)
            }

            if saved {
                Section {
                    Label(savedLine, systemImage: "key.fill")
                        .foregroundStyle(Trek.foreground)
                    if let check { checkRow(check) }
                    Toggle("Sync with iCloud Keychain", isOn: Binding(get: { synced }, set: { on in
                        if PhoneKeys.setSynced(on, for: provider.id) { synced = on }
                    }))
                    Button {
                        runCheck()
                    } label: {
                        HStack {
                            Text("Check the key and its models")
                            if checking { Spacer(); ProgressView() }
                        }
                    }
                    .disabled(checking)
                    Button("Remove key", role: .destructive) {
                        guard PhoneKeys.remove(provider.id) else {
                            removeFailed = true
                            return
                        }
                        PhoneModelLists.forget(provider.id)
                        saved = false
                        check = nil
                        checking = false
                        removeFailed = false
                    }
                    if removeFailed {
                        Label("The Keychain kept the key. Try again.", systemImage: "exclamationmark.triangle.fill")
                            .font(.ui(.footnote)).foregroundStyle(Trek.failed)
                    }
                } footer: {
                    Text(synced
                         ? "Synced, end-to-end encrypted, to your other Apple devices signed in to iCloud Keychain. Never sent to a paired computer or to Trek."
                         : "Kept on this \(ThisDevice.noun) only: not synced, not in backups, never sent to a paired computer or to Trek.")
                        .font(.ui(.footnote))
                }
            } else {
                if provider.id == "openrouter" {
                    Section {
                        Button {
                            signIn()
                        } label: {
                            HStack {
                                Label("Sign in with OpenRouter", systemImage: "person.crop.circle.badge.checkmark")
                                    .font(.ui(.body).weight(.semibold))
                                if signingIn { Spacer(); ProgressView() }
                            }
                        }
                        .disabled(signingIn)
                        .accessibilityIdentifier("openrouter-sign-in")
                        if let signInError {
                            Label(signInError, systemImage: "exclamationmark.triangle.fill")
                                .font(.ui(.footnote)).foregroundStyle(Trek.failed)
                        }
                    } footer: {
                        Text("Approve Trek in OpenRouter's page and it hands this \(ThisDevice.noun) a key on your account, paid from your OpenRouter credits. Nothing to copy.")
                            .font(.ui(.footnote))
                    }
                }
                Section {
                    SecureField("API key (\(provider.keyHint))", text: $key)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .textContentType(.password)
                        .focused($editing)
                        .onSubmit(save)
                        .accessibilityIdentifier("api-key")
                    Toggle("Sync with iCloud Keychain", isOn: $sync)
                    Button("Save key", action: save)
                        .disabled(key.trimmingCharacters(in: .whitespaces).isEmpty)
                    if saveFailed {
                        Label("The Keychain didn't take the key. Try again.", systemImage: "exclamationmark.triangle.fill")
                            .font(.ui(.footnote)).foregroundStyle(Trek.failed)
                    }
                    if let url = URL(string: provider.keysPage) {
                        Link("Get a key at \(url.host() ?? provider.keysPage)", destination: url)
                    }
                } header: {
                    Text(provider.id == "openrouter" ? "Or paste a key" : "API key")
                } footer: {
                    Text(sync
                         ? "Synced, end-to-end encrypted, to your other Apple devices with iCloud Keychain."
                         : "Kept on this \(ThisDevice.noun)'s Keychain only: not synced, not backed up. Never sent to a paired computer or to Trek.")
                        .font(.ui(.footnote))
                }
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(Trek.grouped)
        .navigationTitle(provider.name)
        .navigationBarTitleDisplayMode(.inline)
        .onAppear { synced = saved && PhoneKeys.isSynced(provider.id) }
    }

    private var savedLine: String {
        let n = PhoneModelLists.models(for: provider).count
        return n > 0 ? "Key saved · \(n) model\(n == 1 ? "" : "s") in the model menu" : "Key saved"
    }

    @ViewBuilder private func checkRow(_ check: PhoneKeyCheck) -> some View {
        switch check {
        case .works(let n):
            Label("It works\(n > 0 ? ": \(n) model\(n == 1 ? "" : "s")" : "")", systemImage: "checkmark.circle.fill")
                .foregroundStyle(Trek.done)
        case .refused(let why):
            Label(why, systemImage: "xmark.octagon.fill").foregroundStyle(Trek.failed)
        case .unchecked(let why):
            Label(why, systemImage: "wifi.exclamationmark").foregroundStyle(Trek.muted)
        }
    }

    private func save() {
        guard !key.trimmingCharacters(in: .whitespaces).isEmpty else { return }
        // Adding a key is Plus: the paywall, and what was typed stays in the field.
        guard model.allows(.deviceModels) else { return model.askForPlus(.deviceModels) }
        saved = PhoneKeys.save(key, for: provider.id, synced: sync)
        saveFailed = !saved
        guard saved else { return }
        synced = sync
        key = ""
        editing = false
        runCheck()
    }

    private func runCheck() {
        guard let key = PhoneKeys.key(provider.id) else { return }
        checking = true
        let id = provider.id
        // The answer counts only while this is still the saved key: one about a key removed or
        // replaced meanwhile is dropped, its list with it.
        let current: @Sendable () -> Bool = { PhoneKeys.key(id) == key }
        Task {
            let result = await PhoneKeyCheck.run(provider, key: key, keep: current)
            guard current() else { return }
            check = result
            checking = false
            // A new model list: the model menu changes.
            NotificationCenter.default.post(name: PhoneKeys.changed, object: provider.id)
        }
    }

    private func signIn() {
        guard model.allows(.deviceModels) else { return model.askForPlus(.deviceModels) }
        let request: OpenRouterSignIn.Request
        do {
            request = try OpenRouterSignIn.begin()
        } catch {
            signInError = error.localizedDescription
            return
        }
        signingIn = true
        signInError = nil
        Task {
            defer { signingIn = false }
            do {
                let callback = try await webAuth.authenticate(using: request.url, callbackURLScheme: OpenRouterSignIn.callbackScheme)
                switch OpenRouterSignIn.code(from: callback, state: request.state) {
                case .failure(let e): signInError = e.message
                case .success(let code):
                    let key = try await OpenRouterSignIn.key(code: code, verifier: request.verifier)
                    saved = PhoneKeys.save(key, for: provider.id, synced: sync)
                    synced = sync
                    if saved { runCheck() } else { signInError = "The Keychain didn't take the key. Try again." }
                }
            } catch let e as ASWebAuthenticationSessionError where e.code == .canceledLogin {
                // Closed by the user: nothing to say.
            } catch {
                signInError = error.localizedDescription
            }
        }
    }
}

/// Where Apple's on-device model stands on this phone, as Settings shows it; nil where the
/// hardware can't run it (nothing is shown then).
enum OnDeviceStatus: Equatable {
    case ready, turnedOff, downloading

    var words: String {
        switch self {
        case .ready: "Ready"
        case .turnedOff: "Turn on Apple Intelligence in Settings to use it"
        case .downloading: "The model is downloading"
        }
    }

    static var current: OnDeviceStatus? {
        #if canImport(FoundationModels)
        switch SystemLanguageModel.default.availability {
        case .available: return .ready
        case .unavailable(.appleIntelligenceNotEnabled): return .turnedOff
        case .unavailable(.modelNotReady): return .downloading
        default: return nil
        }
        #else
        return nil
        #endif
    }
}
