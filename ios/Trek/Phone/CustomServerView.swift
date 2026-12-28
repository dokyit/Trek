import SwiftUI

/// Settings › This iPhone › a server of the user's own: its name, address and key, a test that
/// says what's wrong, and its models, listed or typed by hand.
struct CustomServerView: View {
    /// Nil: adding one.
    @State private var server: CustomServer?
    @State private var name: String
    @State private var address: String
    @State private var key = ""
    @State private var hasKey: Bool
    @State private var typed: [String]
    @State private var modelID = ""
    /// What the last test found, for the address and key as they were then.
    @State private var check: CustomServerCheck?
    @State private var checking = false
    /// The test under way: another address, or another test, ends it.
    @State private var testing: Task<Void, Never>?
    @State private var problem: String?
    @State private var saved = false
    @State private var removing = false
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @FocusState private var focus: Field?

    private enum Field { case name, address, key, model }

    init(server: CustomServer?) {
        _server = State(initialValue: server)
        _name = State(initialValue: server?.name ?? "")
        _address = State(initialValue: server?.baseURL ?? "")
        _hasKey = State(initialValue: server.map { PhoneKeys.has($0.keyName) } ?? false)
        _typed = State(initialValue: server?.typed ?? [])
    }

    private var listed: [ModelOption] {
        if case .works(let m) = check { return m }
        guard let server, (try? CustomServers.address(address)) == server.baseURL else { return [] }
        return PhoneModelLists.cached(server.keyName)
    }

    /// A key is for the address it was given with: another one gets none until it's typed again.
    private var keepsKey: Bool {
        guard hasKey, let server, let now = try? CustomServers.address(address) else { return false }
        return CustomServers.origin(now) == CustomServers.origin(server.baseURL)
    }

    private var empty: Bool { address.trimmingCharacters(in: .whitespaces).isEmpty }

    var body: some View {
        CardList {
            // Said before anything is typed, not when it's saved.
            if server == nil, !model.allows(.deviceModels) {
                Section { PlusRow(feature: .deviceModels, words: "Adding a server comes with Trek Plus") }
            }
            Section {
                TextField("Name (optional)", text: $name)
                    .focused($focus, equals: .name)
                    .submitLabel(.next)
                    .onSubmit { focus = .address }
                    .accessibilityIdentifier("server-name")
                TextField("Address, like 192.168.1.20:11434", text: $address)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .keyboardType(.URL)
                    .focused($focus, equals: .address)
                    .submitLabel(.go)
                    .onSubmit(test)
                    .accessibilityIdentifier("server-address")
                SecureField(keepsKey ? "Key saved. Type another to replace it" : "Key, if it needs one", text: $key)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .textContentType(.password)
                    .focused($focus, equals: .key)
                    .submitLabel(.go)
                    .onSubmit(test)
                    .accessibilityIdentifier("server-key")
                Button(action: test) {
                    HStack {
                        Text("Test the connection")
                        if checking { Spacer(); ProgressView() }
                    }
                }
                .disabled(empty || checking)
                .accessibilityIdentifier("server-test")
                if let problem {
                    Label(problem, symbol: TrekSymbol.warning).foregroundStyle(Trek.failed)
                        .font(.ui(.subheadline)).fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("server-problem")
                } else if let check {
                    result(check)
                }
                if saved {
                    Label("Saved. Its models appear once it answers.", symbol: TrekSymbol.done)
                        .foregroundStyle(Trek.done).font(.ui(.subheadline))
                }
            } footer: {
                Text("Any server that speaks OpenAI's API: Ollama, LM Studio or llama.cpp on your own network or Tailscale, or your company's address. The key stays in this \(ThisDevice.noun)'s Keychain.")
                    .font(.ui(.footnote))
            }

            if !listed.isEmpty || !typed.isEmpty || check == .noList || server != nil {
                models
            }

            if server != nil {
                Section {
                    if hasKey {
                        Button("Remove its key", role: .destructive) {
                            guard let s = server, PhoneKeys.remove(s.keyName) else { return keychainRefused() }
                            hasKey = false
                        }
                    }
                    Button("Remove this server", role: .destructive) { removing = true }
                        .accessibilityIdentifier("server-remove")
                }
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(PageGround(color: Trek.grouped))
        .navigationTitle(server?.name ?? "Your own server")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                Button("Save", action: save)
                    .disabled(empty || checking)
                    .accessibilityIdentifier("server-save")
            }
            .plainInBar()
        }
        .onAppear { if server == nil { focus = .address } }
        .onChange(of: address) { outdated() }
        .onChange(of: key) { if !key.isEmpty { outdated() } }
        .confirmationDialog("Remove \(server?.name ?? "this server")?", isPresented: $removing, titleVisibility: .visible) {
            Button("Remove", role: .destructive) {
                guard let s = server, CustomServers.remove(s) else { return keychainRefused() }
                dismiss()
            }
        } message: {
            Text("Its key goes too. Threads that used it stay.")
        }
    }

    private var models: some View {
        Section {
            ForEach(listed.prefix(50)) { m in
                Text(m.label).foregroundStyle(Trek.foreground)
            }
            if listed.count > 50 { Text("and \(listed.count - 50) more").foregroundStyle(Trek.muted) }
            ForEach(typed, id: \.self) { id in
                HStack {
                    Text(id)
                    Spacer()
                    Button { typed.removeAll { $0 == id }; saved = false } label: {
                        Image(systemName: "minus.circle.fill").foregroundStyle(Trek.muted)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Remove \(id)")
                }
            }
            HStack {
                TextField("Add a model by its id", text: $modelID)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .focused($focus, equals: .model)
                    .onSubmit(addModel)
                    .accessibilityIdentifier("server-model")
                Button("Add", action: addModel)
                    .disabled(modelID.trimmingCharacters(in: .whitespaces).isEmpty)
            }
        } header: {
            Text("Models")
        } footer: {
            Text("The id is the name the server knows the model by, like qwen3:8b.").font(.ui(.footnote))
        }
    }

    @ViewBuilder private func result(_ check: CustomServerCheck) -> some View {
        Group {
            switch check {
            case .works(let m):
                Label("It works: \(m.count) model\(m.count == 1 ? "" : "s")", symbol: TrekSymbol.done).foregroundStyle(Trek.done)
            case .noList:
                Label("It answers, but doesn't list its models. Add one by its id below.", symbol: TrekSymbol.done).foregroundStyle(Trek.foreground)
            case .failed(let why):
                Label(why, symbol: TrekSymbol.warning).foregroundStyle(Trek.failed)
            }
        }
        .font(.ui(.subheadline))
        .fixedSize(horizontal: false, vertical: true)
        .accessibilityIdentifier("server-result")
    }

    /// What was found is about what was tested.
    private func outdated() {
        testing?.cancel()
        checking = false
        check = nil
        problem = nil
        saved = false
    }

    private func keychainRefused() { problem = "The Keychain didn't do that. Try again." }

    private func addModel() {
        let id = modelID.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !id.isEmpty else { return }
        if !typed.contains(id), !listed.contains(where: { $0.id == id }) { typed.append(id) }
        modelID = ""
        saved = false
    }

    private func readAddress() -> String? {
        do {
            return try CustomServers.address(address)
        } catch {
            problem = error.words
            return nil
        }
    }

    /// The key a test or a save uses: the one typed, else the one saved for this address.
    private func keyNow() -> String {
        let t = key.trimmingCharacters(in: .whitespacesAndNewlines)
        if !t.isEmpty { return t }
        return keepsKey ? server.flatMap { PhoneKeys.key($0.keyName) } ?? "" : ""
    }

    private func test() {
        focus = nil
        guard let base = readAddress() else { return }
        testing?.cancel()
        testing = Task { await run(base) }
    }

    private func run(_ base: String) async {
        checking = true
        problem = nil
        let found = await CustomServerCheck.run(base, key: keyNow())
        // Changed while it was asked: that answer is about something else.
        guard !Task.isCancelled else { return }
        checking = false
        check = found
    }

    private func save() {
        // Typed and not added yet: it counts.
        addModel()
        focus = nil
        guard let base = readAddress() else { return }
        // Adding a server is Plus: the paywall, and what was typed stays.
        guard model.allows(.deviceModels) else { return model.askForPlus(.deviceModels) }
        testing?.cancel()
        testing = Task {
            if check == nil { await run(base) }
            guard !Task.isCancelled else { return }
            let newKey = key.trimmingCharacters(in: .whitespacesAndNewlines)
            let keeps = keepsKey
            var s = server ?? CustomServer(name: "", baseURL: base)
            let called = name.trimmingCharacters(in: .whitespacesAndNewlines)
            s.baseURL = base
            s.name = called.isEmpty ? CustomServers.name(for: base) : called
            s.typed = typed
            if !newKey.isEmpty {
                guard PhoneKeys.save(newKey, for: s.keyName) else { return keychainRefused() }
            } else if hasKey, !keeps {
                guard PhoneKeys.remove(s.keyName) else { return keychainRefused() }
            }
            CustomServers.save(s)
            if case .works(let m) = check { PhoneModelLists.store(m, for: s.keyName) }
            NotificationCenter.default.post(name: PhoneKeys.changed, object: s.keyName)
            server = s
            name = s.name
            hasKey = PhoneKeys.has(s.keyName)
            key = ""
            // Its models are in the menu: done here. Without any, what's wrong stays on the page.
            if s.models.isEmpty { saved = true } else { dismiss() }
        }
    }
}
