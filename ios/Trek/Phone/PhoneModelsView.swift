import SwiftUI
#if canImport(FoundationModels)
import FoundationModels
#endif

/// Settings › This iPhone: the models threads on this phone can use, simplest first. The user's
/// subscriptions, then what runs on the phone itself (Apple's model, and ones from Hugging Face),
/// then API keys and servers of their own.
struct PhoneModelsView: View {
    @Environment(AppModel.self) private var model
    @State private var servers = CustomServers.all()
    private var store: LocalModelStore { .shared }
    private var chatGPT: ChatGPTAccounts { .shared }

    private var book: PhoneAccountBook { .shared }

    private func setUp(_ list: [PhoneProviderInfo]) -> [PhoneProviderInfo] { list.filter { !book.of($0.id).isEmpty } }

    var body: some View {
        CardList {
            if chatGPT.all.isEmpty { ChatGPTSection() }
            Section {
                if !chatGPT.all.isEmpty {
                    NavigationLink {
                        ChatGPTView()
                    } label: {
                        ModelSourceRow(key: PhoneAgents.chatGPT, name: "ChatGPT", words: chatGPTWords,
                                       ready: chatGPT.active.map { !book.out.contains(PhoneAgents.chatGPT($0.id)) } ?? false)
                    }
                    .accessibilityIdentifier("chatgpt")
                }
                ForEach(setUp(PhoneCatalog.subscriptions)) { service($0) }
                NavigationLink {
                    SubscriptionsView()
                } label: {
                    AddRow(symbol: "plus.circle", name: "Add a subscription", words: "Claude, Gemini, Grok Build, Copilot, Kimi, Mistral and more")
                }
                .accessibilityIdentifier("add-subscription")
            } header: {
                Text(chatGPT.all.isEmpty ? "Other subscriptions" : "Your subscriptions")
            } footer: {
                if !chatGPT.all.isEmpty { Text("ChatGPT: \(PlusFeature.chatGPTSplit)").font(.ui(.footnote)) }
            }

            Section {
                if let onDevice = OnDeviceStatus.current {
                    let row = ModelSourceRow(key: PhoneAgents.onDevice, name: "Apple Intelligence", words: onDevice.words, ready: model.allows(.newThreads) && onDevice == .ready)
                    if model.allows(.newThreads) {
                        row
                    } else {
                        // It has no page of its own to say it on: starting a thread with it is Plus.
                        Button { model.askForPlus(.newThreads) } label: { row.marksPlus(true).contentShape(Rectangle()) }
                            .buttonStyle(.plain)
                            .accessibilityIdentifier("on-device")
                    }
                    if onDevice == .turnedOff, let url = URL(string: UIApplication.openSettingsURLString) {
                        Link("Open Settings", destination: url)
                    }
                }
                NavigationLink {
                    LocalModelsView()
                } label: {
                    ModelSourceRow(key: PhoneAgents.local, name: "Models from Hugging Face", words: localWords,
                                   ready: !locked && LocalModels.all.contains { store.state($0) == .ready })
                        .marksPlus(locked)
                }
                .accessibilityIdentifier("local-models")
            } header: {
                Text("On this \(ThisDevice.noun)")
            } footer: {
                Text("They work offline, and the conversation stays on this \(ThisDevice.noun).")
                    .font(.ui(.footnote))
            }

            Section {
                ForEach(setUp(PhoneCatalog.keyed)) { service($0) }
                ForEach(servers) { s in
                    NavigationLink {
                        CustomServerView(server: s)
                    } label: {
                        ModelSourceRow(key: s.logo ?? s.agentKey, name: s.name, words: serverWords(s), ready: !locked && !s.models.isEmpty)
                            .marksPlus(locked)
                    }
                    .accessibilityIdentifier("server-\(s.name)")
                }
                if setUp(PhoneCatalog.keyed).count < PhoneCatalog.keyed.count {
                    NavigationLink {
                        ProvidersView()
                    } label: {
                        AddRow(symbol: TrekSymbol.key, name: "Add an API key", words: "Anthropic, OpenAI, Google and more")
                            .marksPlus(locked)
                    }
                    .accessibilityIdentifier("add-provider")
                }
                NavigationLink {
                    CustomServerView(server: nil)
                } label: {
                    AddRow(symbol: TrekSymbol.server, name: "Add your own server", words: "Ollama, LM Studio, llama.cpp or a company address")
                        .marksPlus(locked)
                }
                .accessibilityIdentifier("add-server")
            } header: {
                Text("API keys and servers")
            } footer: {
                Text("Messages go from this \(ThisDevice.noun) straight to the service you pick, never through Trek. A provider bills your own account with it.")
                    .font(.ui(.footnote))
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(PageGround(color: Trek.grouped))
        .navigationTitle(ThisDevice.name)
        .onReceive(NotificationCenter.default.publisher(for: PhoneKeys.changed)) { _ in read() }
        .onAppear {
            store.refresh()
            chatGPT.reload()
            read()
        }
        .welcomesToChatGPT()
    }

    private func read() {
        book.reload()
        servers = CustomServers.all()
    }

    private func service(_ p: PhoneProviderInfo) -> some View {
        NavigationLink {
            ServiceView(provider: p)
        } label: {
            ModelSourceRow(key: p.id, name: p.name, words: words(p), ready: !locked && book.ready(p))
                .marksPlus(locked)
        }
        .accessibilityIdentifier("provider-\(p.id)")
    }

    /// Without Plus: everything is shown, and what comes with it is marked.
    private var locked: Bool { !model.allows(.deviceModels) }

    private var chatGPTWords: String {
        guard let a = chatGPT.active else {
            if chatGPT.all.contains(where: \.ready) { return "Choose the account to use" }
            return chatGPT.all.contains(where: \.signedIn) ? "Plan use is off" : "Sign in again to use your plan"
        }
        if book.out.contains(PhoneAgents.chatGPT(a.id)) { return "Usage limit reached · \(chatGPT.label(a))" }
        let n = chatGPT.all.filter(\.ready).count
        return "Using your plan · \(n > 1 ? "\(n) accounts" : chatGPT.label(a))"
    }

    private var localWords: String {
        let ready = LocalModels.all.filter { store.state($0) == .ready }
        if let busy = LocalModels.all.first(where: { store.state($0).isActive }) { return "Downloading \(busy.name)…" }
        if ready.isEmpty { return "Download one and it runs here, offline" }
        return "\(ready.count) downloaded · \(LocalModels.size(store.totalSize))"
    }

    /// "Work · 12 models", "2 accounts · 12 models", "Usage limit reached · Work".
    private func words(_ p: PhoneProviderInfo) -> String {
        let mine = book.of(p.id)
        guard let a = mine.first(where: { !$0.ended }) else { return "Sign in again to use it" }
        let who = mine.count > 1 ? "\(mine.count) accounts" : book.title(a)
        if mine.count == 1, book.refused(a) { return "\(p.name) refused this \(p.noun)" }
        if book.out.contains(a.agentKey) { return "Usage limit reached · \(mine.count > 1 ? book.title(a) : who)" }
        let n = PhoneModelLists.models(for: p, account: a.name).count
        return n > 0 ? "\(who) · \(n) model\(n == 1 ? "" : "s")" : "\(who) · No models yet"
    }

    private func serverWords(_ s: CustomServer) -> String {
        let n = s.models.count
        return n > 0 ? "\(n) model\(n == 1 ? "" : "s") · \(s.place)" : "No models yet · \(s.place)"
    }
}

/// A place models come from: its logo, name, how it stands, and a tick when it's ready.
struct ModelSourceRow: View {
    var key: String
    var name: String
    var words: String
    var ready = false

    var body: some View {
        HStack(spacing: 14) {
            AgentGlyph(key: key, size: 30)
            VStack(alignment: .leading, spacing: 3) {
                Text(name).font(.ui(.headline))
                Text(words).font(.ui(.subheadline)).foregroundStyle(Trek.muted).lineLimit(3)
            }
            Spacer(minLength: 4)
            if ready {
                Image(systemName: "checkmark.circle.fill").foregroundStyle(Trek.done)
                    .accessibilityLabel("Ready")
                    .accessibilityHidden(words == "Ready")
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
    }
}

private struct AddRow: View {
    var symbol: String
    var name: String
    var words: String

    var body: some View {
        HStack(spacing: 14) {
            Image(symbol: symbol).font(.system(size: 18, weight: .regular)).foregroundStyle(Trek.muted)
                .frame(width: 30, height: 30).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 3) {
                Text(name).font(.ui(.headline))
                Text(words).font(.ui(.subheadline)).foregroundStyle(Trek.muted)
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
    }
}

/// Settings › This iPhone › Add an API key: the services billed by what's used, and what each is for.
struct ProvidersView: View {
    private var book: PhoneAccountBook { .shared }

    var body: some View {
        CardList {
            Section {
                ForEach(PhoneCatalog.keyed) { p in
                    let added = !book.of(p.id).isEmpty
                    NavigationLink {
                        ServiceView(provider: p)
                    } label: {
                        ModelSourceRow(key: p.id, name: p.name, words: added ? "Set up" : p.blurb, ready: book.ready(p))
                    }
                    .accessibilityIdentifier("provider-\(p.id)")
                }
            } footer: {
                Text("An API key is a long code you make on the provider's site and paste here. What you use is billed to your account there.")
                    .font(.ui(.footnote))
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(PageGround(color: Trek.grouped))
        .navigationTitle("Add an API key")
        .navigationBarTitleDisplayMode(.inline)
        .onAppear { book.reload() }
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
