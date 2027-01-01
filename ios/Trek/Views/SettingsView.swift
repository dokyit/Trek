import SwiftUI
import UIKit

enum SettingsRoute: Hashable {
    case appearance
    case feedback
    case storage
    /// The sites interactive pages may load from (`-TrekTab page-sites`).
    case pageSites
    /// The selected Mac's permission rules (`-TrekTab settings -TrekSheet rules`).
    case rules
    /// This device's models, ChatGPT's page, the models from Hugging Face, the providers, a
    /// provider's key page, a new server (`-TrekTab models`, `chatgpt`, `local-models`, `providers`,
    /// `subscriptions`, `provider:openrouter`, `server`), for screenshots.
    case phoneModels
    case chatGPT
    case localModels
    case providers
    case subscriptions
    case server
    case provider(String)

    /// Where `-TrekTab` opens Settings.
    static var launched: [SettingsRoute] {
        switch Launch.tab {
        case "appearance": [.appearance]
        case "feedback": [.feedback]
        case "storage": [.storage]
        case "page-sites": [.pageSites]
        case "settings" where Launch.sheet == "rules": [.rules]
        case "models": [.phoneModels]
        case "local-models": [.phoneModels, .localModels]
        case "chatgpt": [.phoneModels, .chatGPT]
        case "providers": [.phoneModels, .providers]
        case "subscriptions": [.phoneModels, .subscriptions]
        case "server": [.phoneModels, .server]
        case let tab? where tab.hasPrefix("provider:"): [.phoneModels, .provider(String(tab.dropFirst(9)))]
        default: []
        }
    }
}

/// The Settings tab. At the top, what this iPhone is connected to and how; then the machines,
/// how threads and the composer behave, notifications, approvals and security, what's kept on
/// this iPhone, privacy and feedback, and about the app. Each row says what it does; settings that
/// live on a machine are changed on its own page, and say which machine they belong to.
struct SettingsView: View {
    @Environment(AppModel.self) private var model
    @State private var scanning = false
    @State private var cloudDetails = false
    @State private var redeeming = false
    @State private var path: [SettingsRoute] = SettingsRoute.launched
    @State private var storage: PhoneStorage.Usage?
    @State private var icon = AppIconChoice.of(UIApplication.shared.alternateIconName)
    /// "Face ID", read once: asking LocalAuthentication on every redraw is wasteful.
    @State private var ownerMethod = DeviceOwner.methodName
    @AppStorage(AppearanceKey.theme) private var theme = ThemeChoice.system.rawValue
    @AppStorage(AppearanceKey.textSize) private var textSize = TextSizeChoice.system.rawValue
    @AppStorage(TurnActivities.settingKey) private var liveActivity = true
    /// Given, Settings is a sheet (an iPad's, over what's open) and says Done.
    var done: (() -> Void)? = nil

    var body: some View {
        @Bindable var model = model
        let update = model.appUpdate
        NavigationStack(path: $path) {
            CardForm {
                Section {
                    SettingsHeader(icon: icon)
                }

                if let update {
                    Section {
                        UpdateCard(update: update, offersLater: false)
                            .listRowBackground(Color.clear)
                            .listRowInsets(EdgeInsets())
                    }
                }

                plusSection
                machines
                integrations
                threads
                notifications
                // About computers' approvals and connections: there with one paired (or the demo).
                if model.mode == .demo || !computers.isEmpty { approvals }
                thisIPhone
                privacy
                about(update)
            }
            .scrollContentBackground(.hidden)
            .fadesUnderBottomBars(Trek.grouped)
            .readableMargins()
            .background(PageGround(color: Trek.grouped))
            .navigationTitle("Settings")
            .toolbar {
                if let done {
                    ToolbarItem(placement: .confirmationAction) { Button("Done", action: done) }.plainInBar()
                }
            }
            .navigationDestination(for: SettingsRoute.self) { route in
                switch route {
                case .appearance: AppearanceView()
                case .feedback: FeedbackView()
                case .storage: StorageView()
                case .pageSites: PageSitesView()
                case .rules: RulesView(link: model.selected)
                case .phoneModels: PhoneModelsView()
                case .chatGPT: ChatGPTView()
                case .localModels: LocalModelsView()
                case .providers: ProvidersView()
                case .subscriptions: SubscriptionsView()
                case .server: CustomServerView(server: nil)
                case .provider(let id):
                    if let p = PhoneCatalog.provider(id) { ServiceView(provider: p) }
                }
            }
            // On an iPad Settings is a sheet: the paywall comes up over it.
            .showsPaywall()
            .redeemsOfferCode(isPresented: $redeeming, store: model.plus)
            .sheet(isPresented: $scanning) {
                ScannerSheet { link in
                    scanning = false
                    // Same confirmation as a deep link: name, address and fingerprint first.
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { model.offer(link) }
                }
            }
            // Read again on the way back: Storage may have been cleared, the icon changed.
            .task(id: path.isEmpty) {
                guard path.isEmpty else { return }
                icon = AppIconChoice.of(UIApplication.shared.alternateIconName)
                storage = await PhoneStorage.measure()
            }
        }
    }

    // MARK: Machines

    private var machines: some View {
        Section {
            ForEach(model.links) { link in
                NavigationLink {
                    if link.isPhone { PhoneModelsView() } else { MachineView(link: link) }
                } label: {
                    MachineLabel(link: link)
                }
            }
            // Paired, but waiting for Trek Plus: free Trek connects one computer.
            ForEach(model.pausedComputers, id: \.hostId) { paused in
                Menu {
                    Button("Get Trek Plus", systemImage: "plus.circle") { model.askForPlus(.moreComputers) }
                    Button("Connect This One Instead", symbol: TrekSymbol.handoff) { model.preferComputer(paused.hostId) }
                    Button("Forget \(paused.hostName)", systemImage: "trash", role: .destructive) { model.forgetPaused(paused.hostId) }
                } label: {
                    SettingsLabel(title: paused.hostName, subtitle: "Paused: free Trek connects one computer", symbol: TrekSymbol.pause)
                }
                .accessibilityIdentifier("paused-\(paused.hostId)")
            }
            Button {
                if model.mayPair(hostId: nil) { scanning = true } else { model.askForPlus(.moreComputers) }
            } label: {
                SettingsLabel(title: "Add a machine…", subtitle: model.mayPair(hostId: nil) ? nil : "A second computer comes with Trek Plus",
                              symbol: "plus")
            }
            if model.mode != .demo, !model.links.contains(where: { !$0.isPhone }) {
                Button {
                    model.startDemo()
                } label: {
                    SettingsLabel(title: "Explore the demo", subtitle: "A sample Mac with threads at work", symbol: "play.circle")
                }
            }
        } header: {
            Text(model.links.count > 1 ? "Machines" : "Machine")
        } footer: {
            if !model.links.isEmpty {
                Text("Every machine stays connected at once; their threads share one list. Tap one for its agents, its connection and its own settings.")
                    .font(.ui(.footnote))
            }
        }
    }

    // MARK: Trek Plus

    private var plusSection: some View {
        let e = model.plus.entitlements
        return Section {
            Button {
                model.askForPlus(nil)
            } label: {
                SettingsValueRow {
                    Image(systemName: "chevron.right").font(.ui(.footnote).weight(.semibold)).foregroundStyle(Trek.muted)
                } label: {
                    SettingsLabel(title: "Trek Plus",
                                  subtitle: e.plus ? e.summary() : "More computers, new threads, voice and themes",
                                  symbol: e.plus ? "checkmark.seal.fill" : "plus.circle")
                }
            }
            .accessibilityIdentifier("settings-plus")
            // An offer code from App Store Connect (one-time or custom), for a subscription or Lifetime.
            if e.mayRedeem {
                Button {
                    redeeming = true
                } label: {
                    SettingsLabel(title: "Redeem Code", symbol: "giftcard")
                }
                .accessibilityIdentifier("settings-redeem")
            }
        }
    }

    // MARK: Bots and connections

    @ViewBuilder
    private var integrations: some View {
        let serving = model.links.filter { $0.serves(.bots) || $0.serves(.connections) }
        Section {
            if serving.isEmpty {
                // No computer serves them (none paired, or its Trek is older): their pages say how
                // to get them, rather than the rows not being there.
                ForEach(IntegrationKind.allCases) { kind in
                    NavigationLink {
                        IntegrationPlace(kind: kind)
                    } label: {
                        SettingsLabel(title: kind.title, subtitle: kind.summary, symbol: kind.symbol)
                    }
                }
            }
            ForEach(serving) { link in
                IntegrationRows(link: link, onMachine: serving.count > 1)
            }
        } header: {
            Text("Bots and connections")
        } footer: {
            Text("Bots that work for you from other apps, and the services your agents can use. They run on the machine; what you type for a key is kept only there.")
                .font(.ui(.footnote))
        }
    }

    // MARK: Threads and the composer

    private var threads: some View {
        @Bindable var model = model
        return Section {
            Picker(selection: $model.followUpMode) {
                ForEach(SendMode.allCases) { Text($0.label).tag($0) }
            } label: {
                SettingsLabel(title: "While an agent works", symbol: TrekSymbol.send)
            }
            if let link = model.selected, !link.isPhone {
                NavigationLink {
                    MacSettingsView(machine: link)
                } label: {
                    SettingsValueRow {
                        Text(defaultModel(on: link) ?? "")
                    } label: {
                        SettingsLabel(title: "New threads", subtitle: newThreadsLine(on: link), symbol: TrekSymbol.newThread)
                    }
                }
            }
        } header: {
            Text("Threads")
        } footer: {
            Text("Steer adds your message to the running turn at its next step; Queue holds it until the turn ends. You can switch per message from the composer.")
                .font(.ui(.footnote))
        }
    }

    /// The model new threads start with on `link`: its pick, else its agent's default.
    private func defaultModel(on link: HostLink) -> String? {
        guard let s = link.macSettings else { return nil }
        let agent = link.agents.first { $0.key == s.defaultAgent }
        return ModelNaming.current(s.defaultModel, agent: agent)?.label
    }

    /// "Claude Code · Auto-accept edits", with the machine's name when there are several.
    private func newThreadsLine(on link: HostLink) -> String {
        guard let s = link.macSettings else { return link.waitingWords }
        let agent = link.agents.first { $0.key == s.defaultAgent }?.name ?? s.defaultAgent
        var line = "\(agent) · \(s.defaultAccess.label)"
        if model.links.count > 1 { line += " · on \(MachineTag.short(link.name))" }
        return line
    }

    // MARK: Notifications

    private var notifications: some View {
        Section {
            // Only a computer sends notes: This iPhone has no push settings to ask for.
            ForEach(computers) { link in
                NavigationLink {
                    PushSettingsView(link: link)
                } label: {
                    SettingsValueRow {
                        Text(link.macSettings.map { $0.push.enabled ? "On" : "Off" } ?? "")
                    } label: {
                        SettingsLabel(title: computers.count > 1 ? "From \(MachineTag.short(link.name))" : "Push notifications",
                                      subtitle: link.macSettings?.push.summary ?? link.waitingWords,
                                      symbol: TrekSymbol.notifications)
                    }
                }
            }
            if model.cloudPush.state != .unavailable {
                // The route notes from a Mac on this Apple Account take: iCloud, or what's missing.
                Button {
                    if model.cloudPush.state == .notAllowed, let url = URL(string: UIApplication.openSettingsURLString) {
                        UIApplication.shared.open(url)
                    } else {
                        Task { await model.cloudPush.start(ask: true) }
                    }
                } label: {
                    SettingsValueRow {
                        Text(model.cloudPush.summary)
                    } label: {
                        SettingsLabel(title: "Through iCloud", subtitle: model.cloudPush.detail, symbol: "icloud")
                    }
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("cloud-push")
                // Held down: what this phone knows of iCloud, to compare with the Mac's.
                .contextMenu {
                    Button("iCloud Details", symbol: TrekSymbol.about) { cloudDetails = true }
                }
                .sheet(isPresented: $cloudDetails) { CloudPushDetails() }
            }
            if TurnActivities.installed {
                Toggle(isOn: $liveActivity) {
                    SettingsLabel(title: "Live Activity", subtitle: "The thread at work and what waits on you, on the Lock Screen and in the Dynamic Island",
                                  symbol: "platter.filled.top.iphone")
                }
                // The app's tint is the foreground, which draws a switch white on white in Dark.
                .tint(Trek.done)
                .onChange(of: liveActivity) { model.activities.refresh() }
            }
        } header: {
            Text("Notifications")
        } footer: {
            Text(TurnActivities.installed
                 ? "Your Mac can tell this \(ThisDevice.noun) when a thread needs you, through your iCloud when both use the same Apple Account, and through the ntfy app if you use it. iOS soon stops Trek once you leave it, so the Live Activity says when it last heard from your Mac."
                 : "Your Mac can tell this \(ThisDevice.noun) when a thread needs you, through your iCloud when both use the same Apple Account, and through the ntfy app if you use it.")
                .font(.ui(.footnote))
        }
    }

    // MARK: Approvals and security

    private var approvals: some View {
        Section {
            SettingsValueRow {
                Text(sessionAllowed ? "Needs \(ownerMethod)" : "Off on your Mac")
            } label: {
                SettingsLabel(title: "Allow for a session", symbol: ownerMethod == "Touch ID" ? "touchid" : "faceid")
            }
            SettingsValueRow {
                connectionValue
            } label: {
                SettingsLabel(title: "Connection", symbol: TrekSymbol.supervised)
            }
        } header: {
            Text("Approvals and security")
        } footer: {
            Text("Trek never answers for you: an approval or question waits on the Mac and here, with no time limit, until someone decides. Your Mac decides whether this \(ThisDevice.noun) may allow a request for a whole session.")
                .font(.ui(.footnote))
        }
    }

    /// Some machine lets this iPhone allow a request for the rest of a session (a Mac that
    /// doesn't say takes them, as the approval card has it).
    private var sessionAllowed: Bool {
        computers.isEmpty || computers.contains { $0.macSettings?.sessionApprovals != false }
    }

    /// The paired computers (and the demo's), without this phone.
    private var computers: [HostLink] { model.links.filter { !$0.isPhone } }

    @ViewBuilder
    private var connectionValue: some View {
        let plain = computers.count { !$0.transport.isEncrypted }
        if model.mode == .demo {
            Text("Demo, on this \(ThisDevice.noun)")
        } else if plain == 0 {
            Label("Encrypted · pinned", symbol: TrekSymbol.supervised)
                .labelStyle(SettingsLineLabelStyle())
                .foregroundStyle(Trek.done)
        } else {
            Label(computers.count == 1 ? "Unencrypted" : "\(plain) unencrypted", symbol: TrekSymbol.fullAccess)
                .labelStyle(SettingsLineLabelStyle())
                .foregroundStyle(Trek.caution)
        }
    }

    // MARK: This iPhone

    private var thisIPhone: some View {
        Section {
            NavigationLink(value: SettingsRoute.appearance) {
                SettingsValueRow {
                    Text(LookStore.shared.look.name)
                } label: {
                    SettingsLabel(title: "Appearance", subtitle: appearanceLine, symbol: TrekSymbol.appearance)
                }
            }
            NavigationLink(value: SettingsRoute.storage) {
                SettingsValueRow {
                    Text(storage.map { PhoneStorage.size($0.bytes) } ?? "…")
                } label: {
                    SettingsLabel(title: "Storage", subtitle: storageLine, symbol: "internaldrive")
                }
            }
        } header: {
            Text("This \(ThisDevice.noun)")
        } footer: {
            Text("Kept on this \(ThisDevice.noun) only. Your threads and notes stay on your machines.")
                .font(.ui(.footnote))
        }
    }

    /// "Night icon · iPhone's text size", "Paper icon · Larger text".
    private var appearanceLine: String {
        let size = TextSizeChoice(rawValue: textSize) ?? .system
        let mode = (ThemeChoice(rawValue: theme) ?? .system).label
        return "\(mode) · \(icon.label) icon · " + (size == .system ? "\(ThisDevice.noun)'s text size" : "\(size.label) text")
    }

    /// "14 threads and 3 files kept for quick opening".
    private var storageLine: String {
        guard let s = storage else { return "Threads and files kept for quick opening" }
        if s.threads == 0 && s.files == 0 { return "Nothing kept yet" }
        let threads = s.threads == 1 ? "1 thread" : "\(s.threads) threads"
        let files = s.files == 1 ? "1 file" : "\(s.files) files"
        return "\(threads) and \(files) kept for quick opening"
    }

    // MARK: Privacy and feedback

    private var privacy: some View {
        Section {
            NavigationLink(value: SettingsRoute.feedback) {
                SettingsLabel(title: "Send feedback…", subtitle: "A bug, an idea or anything else, to Trek's developer", symbol: TrekSymbol.feedback)
            }
            // Only once there is one, and only shared by hand.
            if let freeze = HangWatch.shared.latest {
                ShareLink(item: freeze) {
                    SettingsLabel(title: "Share the last freeze", subtitle: "Where Trek was when it stopped answering. Nothing from your threads.", symbol: TrekSymbol.feedback)
                }
            }
            Link(destination: SharingConsent.policy) {
                HStack {
                    SettingsLabel(title: "Privacy policy", subtitle: "What Trek sends, and what it never does", symbol: TrekSymbol.privacy)
                    Spacer()
                    Image(systemName: "arrow.up.right").font(.ui(.footnote).weight(.semibold)).foregroundStyle(Trek.muted)
                }
            }
            NavigationLink(value: SettingsRoute.pageSites) {
                SettingsLabel(title: "Interactive pages", subtitle: PageSitesView.summary(LivePageSites.shared.always), symbol: TrekSymbol.artifact)
            }
            // The yes asked for before the first message (SharingSheet), and taking it back.
            SettingsLabel(title: "Messages to AI agents", subtitle: model.sharingLine, symbol: TrekSymbol.send)
            if model.sharingConsent?.stands == true {
                Button {
                    model.withdrawSharing()
                    model.show("Trek will ask before your next message")
                } label: {
                    SettingsLabel(title: "Withdraw permission", subtitle: "Nothing more is sent until you allow it again", symbol: TrekSymbol.undo, tint: Trek.failed)
                }
            }
        } header: {
            Text("Privacy and feedback")
        } footer: {
            Text("What you send in a computer's thread goes to that computer and on to the agent you chose there, which may be a cloud AI service. In a thread on this \(ThisDevice.noun) it goes straight to the service you chose, under your own account with it, or nowhere with a model that runs on the \(ThisDevice.noun). Trek has no servers in between. Dictation becomes text on this \(ThisDevice.noun) when your language allows it, and at Apple when it doesn't. The iPhone app sends no usage data or crash reports. Feedback goes only when you send it.")
                .font(.ui(.footnote))
        }
    }

    // MARK: About

    private func about(_ update: AppUpdate.Available?) -> some View {
        Section {
            LabeledContent("Version", value: ClientMessage.appBuild.map { "\(ClientMessage.appVersion) (\($0))" } ?? ClientMessage.appVersion)
            if let update {
                LabeledContent("Update available", value: update.version)
            }
            if let expiry = AppSigning.expiry {
                LabeledContent("Signed until") {
                    Text(expiry.formatted(.dateTime.weekday(.abbreviated).day().month(.abbreviated)))
                        .foregroundStyle(expiry.timeIntervalSinceNow < AppSigning.soon ? Trek.caution : Trek.muted)
                }
            }
            LabeledContent("Protocol", value: "v\(trekProtocolVersion)")
            Link(destination: URL(string: "https://github.com/dokyit/Trek")!) {
                HStack {
                    Text("Trek on GitHub").foregroundStyle(Trek.foreground)
                    Spacer()
                    Image(systemName: "arrow.up.right").font(.ui(.footnote).weight(.semibold)).foregroundStyle(Trek.muted)
                }
            }
        } header: {
            Text("About")
        } footer: {
            VStack(alignment: .leading, spacing: 8) {
                // Never in a build from the App Store: `model.appUpdate` is nil there (Distribution).
                if let update, !update.canUpdate {
                    Text("Update available — your Mac will install it over Wi-Fi.").font(.ui(.footnote))
                }
                if AppSigning.expiry != nil {
                    Text("A free signing lasts 7 days. Your Mac signs Trek again when two days are left, whenever it can reach this \(ThisDevice.noun).")
                        .font(.ui(.footnote))
                }
                Text("Trek is not affiliated with or endorsed by the makers of the agents it connects. Agent and provider names and logos are trademarks of their respective owners, shown only to identify the agent a thread uses.")
                    .font(.ui(.footnote))
            }
        }
    }
}

/// A machine's row in the Machines list: its badge, name, whether it's connected, and what it
/// runs (Trek's version, its agents and projects).
private struct MachineLabel: View {
    var link: HostLink
    @Environment(AppModel.self) private var model

    var body: some View {
        HStack(spacing: 14) {
            MachineMark(kind: link.kind, size: 20)
                .frame(width: 42, height: 42)
                .background(link.kind.tint.opacity(0.12), in: RoundedRectangle(cornerRadius: Trek.corner(.control), style: .continuous))
            VStack(alignment: .leading, spacing: 3) {
                Text(link.name).font(.ui(.headline))
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Circle().fill(MachineStatus.color(link, demo: model.mode == .demo)).frame(width: 7, height: 7)
                    Text(model.mode == .demo ? "Demo · sample data" : link.isPhone ? "Models that run without a computer" : link.bannerWords)
                        .font(.ui(.subheadline)).foregroundStyle(Trek.muted)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if let detail {
                    Text(detail).font(.ui(.footnote)).foregroundStyle(Trek.muted)
                }
            }
            .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] }
        }
        .padding(.vertical, 2)
    }

    /// "Trek 0.4.42 · 4 agents · 6 projects": nil until it has said.
    private var detail: String? {
        var parts: [String] = []
        if let host = link.host { parts.append("Trek \(host.version)") }
        if link.isPhone {
            return link.agents.isEmpty ? "No model set up yet" : link.agents.map(\.name).reduce(into: [String]()) { if !$0.contains($1) { $0.append($1) } }.joined(separator: " · ")
        }
        if !link.agents.isEmpty { parts.append(link.agents.count == 1 ? "1 agent" : "\(link.agents.count) agents") }
        if !link.projects.isEmpty { parts.append(link.projects.count == 1 ? "1 project" : "\(link.projects.count) projects") }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }
}

/// One machine: what it is and how it's doing, its agents and their plans, how the phone reaches
/// it (its addresses and the connection's security), its Trek settings, what it tells this
/// iPhone, and Unpair.
struct MachineView: View {
    var link: HostLink
    @Environment(AppModel.self) private var model
    @State private var confirmUnpair = false

    private var paired: PairedMac { link.paired }
    private var routes: [String] {
        ([paired.address] + paired.routes).filter { !$0.isEmpty }.reduce(into: [String]()) { if !$0.contains($1) { $0.append($1) } }
    }
    /// "Mac", "PC": how its own words name it.
    private var word: String { link.kind == .mac || link.kind == .unknown ? "Mac" : "PC" }

    var body: some View {
        CardForm {
            Section {
                MachineSummary(link: link)
                    .listRowBackground(Color.clear)
                    .listRowInsets(EdgeInsets(top: 4, leading: 0, bottom: 4, trailing: 0))
            }

            agents

            if model.mode == .live {
                Section {
                    switch link.bannerState {
                    case .offline:
                        if let wake = model.wakeAction(link) { Button("Wake", action: wake) }
                        Button("Try now") { model.retryNow(link) }
                    case .unauthorized, .identityChanged:
                        Button("Pair again") { model.pairAgain(link) }
                    default: EmptyView()
                    }
                    // Each way to the Mac, the one in use ticked: Wi-Fi at home, the tailnet
                    // anywhere Tailscale is on.
                    ForEach(routes, id: \.self) { route in
                        LabeledContent(Self.routeLabel(route)) {
                            HStack(spacing: 6) {
                                Text(route).font(.code(.subheadline))
                                if route == paired.address, link.connection == .connected {
                                    Image(systemName: "checkmark").font(.ui(.footnote).weight(.semibold)).foregroundStyle(Trek.done)
                                }
                            }
                        }
                    }
                    SecurityRow(transport: link.transport)
                    if case .tls(let pin) = link.transport {
                        LabeledContent("Fingerprint") { Text(pin.short).font(.code(.body)) }
                    }
                } header: {
                    Text("Connection")
                } footer: {
                    Text("The phone tries each way to the \(word) at once; the one in use is ticked.")
                        .font(.ui(.footnote))
                }
            }

            Section {
                NavigationLink {
                    MacSettingsView(machine: link)
                } label: {
                    SettingsLabel(title: "Trek settings", subtitle: settingsLine, symbol: TrekSymbol.general)
                }
            } footer: {
                Text("New threads, the composer, the inbox, hand-holding, and the \(word)'s own alerts and theme. Each change goes to the \(word) at once.")
                    .font(.ui(.footnote))
            }

            if link.serves(.bots) || link.serves(.connections) {
                Section {
                    IntegrationRows(link: link)
                } header: {
                    Text("Bots and connections")
                }
            }

            PhoneNotificationsSection(machine: link)

            Section {
                if model.mode == .demo {
                    Button("Pair with a Mac") { model.endDemo() }
                } else {
                    Button("Unpair this \(ThisDevice.noun)", role: .destructive) { confirmUnpair = true }
                }
            }
        }
        .scrollContentBackground(.hidden)
        .background(PageGround(color: Trek.grouped))
        .navigationTitle(link.name)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            model.loadSettings(on: link)
            // Plans and what's left of them, for the agents' rows; asked quietly, once a visit.
            if link.usage == nil { model.loadUsage(quiet: true, on: link) }
        }
        .onChange(of: link.connection) { if link.connection == .connected { model.loadSettings(on: link) } }
        .confirmationDialog("Unpair this \(ThisDevice.noun)?", isPresented: $confirmUnpair, titleVisibility: .visible) {
            Button("Unpair", role: .destructive) { model.leave(link) }
        } message: {
            Text("You'll need a new code from \(link.name) to connect again. Revoke the device on it too to be sure. Other machines stay paired.")
        }
    }

    // MARK: Agents

    @ViewBuilder
    private var agents: some View {
        if !link.agents.isEmpty {
            Section {
                ForEach(link.agents) { agent in
                    AgentRow(agent: agent, link: link)
                }
                NavigationLink {
                    UsageView(host: link)
                } label: {
                    SettingsLabel(title: "Plan usage", subtitle: "Each plan's limits, and when they reset", symbol: TrekSymbol.usage)
                }
            } header: {
                Text("Agents")
            } footer: {
                Text("The agents set up on \(link.name), with the plan each is signed in with. Sign-ins stay on the \(word).")
                    .font(.ui(.footnote))
            }
        }
    }

    /// "Claude Code · Opus 5.5 · Auto-accept edits": what new threads start with here.
    private var settingsLine: String {
        guard let s = link.macSettings else { return link.waitingWords }
        let agent = link.agents.first { $0.key == s.defaultAgent }
        let name = agent?.name ?? s.defaultAgent
        let model = ModelNaming.current(s.defaultModel, agent: agent)?.label
        return ([name, model, s.defaultAccess.label].compactMap { $0 }).joined(separator: " · ")
    }

    /// Which way to the Mac an address is.
    private static func routeLabel(_ address: String) -> String {
        switch Address.kind(address) {
        case .local: "Wi-Fi"
        case .tailnet: "Tailscale"
        case .other: "Address"
        }
    }
}

/// The top of a machine's page: its mark, name, connection and Trek version, then its threads in
/// four figures.
private struct MachineSummary: View {
    var link: HostLink
    @Environment(AppModel.self) private var model

    private var threads: [ThreadSummary] { model.threads.filter { link.owns($0.id) } }

    var body: some View {
        VStack(spacing: 14) {
            VStack(spacing: 6) {
                MachineMark(kind: link.kind, size: 32)
                    .frame(width: 72, height: 72)
                    .background(Trek.row, in: SoftCorners(.panel))
                    .padding(.bottom, 4)
                Text(link.name)
                    .font(.ui(.title3).weight(.semibold))
                    .multilineTextAlignment(.center)
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Circle().fill(MachineStatus.color(link, demo: model.mode == .demo)).frame(width: 7, height: 7)
                    Text(model.mode == .demo ? "Demo · sample data" : link.bannerWords)
                        .font(.ui(.subheadline)).foregroundStyle(Trek.muted)
                        .multilineTextAlignment(.center)
                }
                if let line = versionLine {
                    Text(line).font(.ui(.footnote)).foregroundStyle(Trek.muted)
                }
            }
            .frame(maxWidth: .infinity)
            .accessibilityElement(children: .combine)

            HStack(spacing: 0) {
                figure(threads.count, threads.count == 1 ? "thread" : "threads")
                figure(threads.count { $0.atWork }, "working")
                figure(threads.count { $0.waitsOnYou && $0.section != .snoozed }, "need you")
                figure(link.projects.count, link.projects.count == 1 ? "project" : "projects")
            }
            .padding(.vertical, 12)
            .background(Trek.row, in: RoundedRectangle(cornerRadius: Trek.corner(.panel), style: .continuous))
        }
    }

    /// "Trek 0.4.42 · macOS".
    private var versionLine: String? {
        let parts = [link.host.map { "Trek \($0.version)" }, link.kind == .mac ? "macOS" : link.kind.word].compactMap { $0 }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    private func figure(_ n: Int, _ label: String) -> some View {
        VStack(spacing: 2) {
            Text("\(n)").font(.ui(.title3).weight(.semibold).monospacedDigit()).foregroundStyle(Trek.foreground)
            Text(label).font(.ui(.footnote).weight(.medium)).foregroundStyle(Trek.muted).lineLimit(1).minimumScaleFactor(0.8)
        }
        .frame(maxWidth: .infinity)
        .accessibilityElement(children: .combine)
    }
}

/// An agent on a machine: its logo and name ("Default" for the one new threads start with), the
/// plan it's signed in with and its default model, and what's left of its tightest limit.
private struct AgentRow: View {
    var agent: AgentOption
    var link: HostLink

    private var plan: ProviderUsage? { link.usage?.providers.first { $0.agent.key == agent.key } }
    private var isDefault: Bool { link.macSettings?.defaultAgent == agent.key }

    var body: some View {
        SettingsValueRow {
            if let left = left {
                Text(left).foregroundStyle(leftColor)
            }
        } label: {
            HStack(spacing: 12) {
                AgentGlyph(agent.ref, size: 30)
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Text(agent.name).foregroundStyle(Trek.foreground)
                        if isDefault {
                            Text("Default")
                                .font(.ui(.footnote).weight(.semibold))
                                .foregroundStyle(Trek.muted)
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(Trek.foreground.opacity(0.07), in: Capsule())
                        }
                    }
                    if let line {
                        Text(line).font(.ui(.footnote)).foregroundStyle(Trek.muted)
                    }
                }
                .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] }
            }
        }
        .accessibilityElement(children: .combine)
    }

    /// "Claude Max · Opus 5.5".
    private var line: String? {
        let model = ModelNaming.defaultModel(agent)?.label
        let parts = [plan?.plan, model].compactMap { $0 }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    /// "58% left" on its tightest limit; nil when its plan has none (or hasn't said).
    private var left: String? {
        guard let t = plan?.tightest else { return nil }
        return "\(Int(max(0, 100 - t.percent).rounded()))% left"
    }

    /// Full ink from 80% used, red from 95%, as the Mac's Usage button.
    private var leftColor: Color {
        let used = plan?.tightest?.percent ?? 0
        return used >= 95 ? Trek.failed : used >= 80 ? Trek.caution : Trek.muted
    }
}

extension HostLink {
    /// What a row says while this machine's settings haven't come: asked for, or waiting for the
    /// machine to be reachable (a row that said "Asking…" for an offline Mac would wait for ever).
    var waitingWords: String {
        connection == .connected ? "Asking \(name)…" : "Shown once \(MachineTag.short(name)) is connected"
    }

    /// What a page says in place of what it asked this machine for: `asking` with a spinner while
    /// it's connected, else when it will show (and no spinner: nothing is coming until then).
    func waiting(_ asking: String) -> (text: String, spins: Bool) {
        connection == .connected ? (asking, true) : (waitingWords, false)
    }
}

/// A page's stand-in for what it asked a machine for: "Asking your Mac…" with a spinner, or, while
/// the machine isn't connected, "Shown once … is connected". The page asks again when it is.
struct MachineWaiting: View {
    var link: HostLink?
    var asking: String

    var body: some View {
        let (text, spins) = link?.waiting(asking) ?? (asking, true)
        HStack(spacing: 10) {
            if spins { ProgressView().controlSize(.small) }
            Text(text).foregroundStyle(Trek.muted)
        }
    }
}

extension View {
    /// Runs `ask` again when `link` connects (back from offline, or after launch): what a page
    /// asked for while it couldn't be reached never came.
    func asksAgainOnConnect(_ link: HostLink?, _ ask: @escaping () -> Void) -> some View {
        onChange(of: link?.connection == .connected) { _, up in if up { ask() } }
    }
}

/// "Encrypted · pinned" with a lock, or "Unencrypted" with an open lock for a plain `ws://` Mac.
struct SecurityRow: View {
    var transport: Transport

    var body: some View {
        LabeledContent("Connection") {
            if transport.isEncrypted {
                Label("Encrypted · pinned", symbol: TrekSymbol.supervised)
                    .foregroundStyle(Trek.done)
            } else {
                Label("Unencrypted", symbol: TrekSymbol.fullAccess)
                    .foregroundStyle(Trek.caution)
            }
        }
        .labelStyle(SecurityLabelStyle())
        .accessibilityElement(children: .combine)
    }
}

private struct SecurityLabelStyle: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 5) {
            configuration.icon.font(.ui(.footnote).weight(.semibold))
            configuration.title.fontWeight(.medium)
        }
    }
}

/// Settings › Through iCloud, held down: the iCloud user, subscriptions, push registration and
/// the last note, ack and banner this phone can see (`CloudPush.details`). The Mac's
/// `icloud whoami` says the same of itself: the users must match for a note to arrive.
struct CloudPushDetails: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var rows: [(String, String)]?

    var body: some View {
        NavigationStack {
            CardList {
                if let rows {
                    ForEach(rows.indices, id: \.self) { i in
                        VStack(alignment: .leading, spacing: 2) {
                            Text(rows[i].0).font(.ui(.footnote)).foregroundStyle(Trek.muted)
                            Text(rows[i].1).font(.ui(.body)).textSelection(.enabled)
                        }
                        .accessibilityElement(children: .combine)
                    }
                } else {
                    ProgressView("Asking iCloud…")
                }
            }
            .scrollContentBackground(.hidden)
            .background(PageGround(color: Trek.grouped))
            .navigationTitle("iCloud Details")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } }.plainInBar()
                if let rows {
                    ToolbarItem(placement: .topBarLeading) {
                        Button("Copy", systemImage: "doc.on.doc") {
                            UIPasteboard.general.string = rows.map { "\($0.0): \($0.1)" }.joined(separator: "\n")
                        }
                    }
                    .plainInBar()
                }
            }
            .task { rows = await model.cloudPush.details() }
            .refreshable { rows = await model.cloudPush.details() }
        }
    }
}

/// The sites interactive pages may load from, as "Always allow" put them there, each with a way to
/// take it back (the Mac has the same list in its settings).
struct PageSitesView: View {
    private let sites = LivePageSites.shared

    static func summary(_ sites: [String]) -> String {
        switch sites.count {
        case 0: "They ask before loading from a site"
        case 1: "They may load from \(sites[0]); others ask"
        default: "They may load from \(sites.count) sites; others ask"
        }
    }

    var body: some View {
        CardForm {
            Section {
                if sites.always.isEmpty {
                    Text("No sites yet").foregroundStyle(Trek.muted)
                }
                ForEach(sites.always, id: \.self) { site in
                    HStack {
                        Text(verbatim: site).foregroundStyle(Trek.foreground).lineLimit(1).truncationMode(.middle)
                        Spacer(minLength: 12)
                        Button("Remove") { withAnimation { sites.forget(site) } }
                            .foregroundStyle(Trek.failed)
                            .accessibilityLabel("Remove \(site)")
                    }
                }
            } header: {
                Text("Sites pages may load from")
            } footer: {
                Text("An interactive page in an answer runs in a sandbox. When one wants to load something from another site it asks, and the sites you always allow are listed here. Once removed, a page asks again.")
                    .font(.ui(.footnote))
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(PageGround(color: Trek.grouped))
        .navigationTitle("Interactive pages")
        .navigationBarTitleDisplayMode(.inline)
    }
}
