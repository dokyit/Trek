import SwiftUI

/// A subscription whose maker lets it run in its own app alone: that app runs on a paired computer,
/// signed in with the maker's own sign-in, and its threads are started and followed from here.
struct ComputerPlan: Identifiable, Equatable {
    var id: String
    var name: String
    /// Which subscriptions it takes.
    var plans: String
    /// The keys of its agent on a computer, the usual one first.
    var agents: [String]

    static let all = [
        ComputerPlan(id: "claude-code", name: "Claude", plans: "Pro, Max or Team", agents: ["claude-code"]),
        ComputerPlan(id: "gemini", name: "Gemini", plans: "Google AI plans, in Antigravity", agents: ["acp:antigravity", "acp:antigravity-acp"]),
        ComputerPlan(id: "grok", name: "Grok", plans: "SuperGrok or X Premium", agents: ["acp:grok"]),
        ComputerPlan(id: "github-copilot", name: "GitHub Copilot", plans: "Any Copilot plan", agents: ["acp:github-copilot"]),
        ComputerPlan(id: "cursor", name: "Cursor", plans: "Any Cursor plan", agents: ["acp:cursor"]),
    ]

    /// Its agent on `link`, signed in.
    func agent(on link: HostLink) -> AgentOption? {
        agents.lazy.compactMap { key in link.agents.first { $0.key == key } }.first
    }
}

/// Settings › This iPhone › Add a subscription: every one that can be used here, on this phone by
/// itself or on the user's computer.
struct SubscriptionsView: View {
    @Environment(AppModel.self) private var model
    private var book: PhoneAccountBook { .shared }
    private var chatGPT: ChatGPTAccounts { .shared }
    @State private var scanning = false
    @State private var starting: Start?
    /// By plan: the computer its sign-in was opened on, or why it wasn't.
    @State private var opened: [String: String] = [:]
    @State private var asking: String?
    @State private var refused: [String: String] = [:]
    /// The plan whose computer is being picked, where there are several.
    @State private var choosing: ComputerPlan?

    private struct Start: Identifiable {
        var link: HostLink
        var agent: String
        var id: String { "\(link.id) \(agent)" }
    }

    /// Without Plus these are marked, not ticked.
    private var locked: Bool { !model.allows(.deviceModels) }
    private var computers: [HostLink] { model.links.filter { !$0.isPhone } }

    var body: some View {
        CardList {
            // What works at once comes first.
            if computers.isEmpty {
                onPhone
                onComputer
            } else {
                onComputer
                onPhone
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(PageGround(color: Trek.grouped))
        .navigationTitle("Add a subscription")
        .navigationBarTitleDisplayMode(.inline)
        .onAppear {
            book.reload()
            chatGPT.reload()
        }
        .confirmationDialog(choosing.map { "Sign in to \($0.name) on" } ?? "", isPresented: Binding(get: { choosing != nil }, set: { if !$0 { choosing = nil } }),
                            titleVisibility: .visible, presenting: choosing) { plan in
            ForEach(able) { link in Button(link.name) { signIn(plan, on: link) } }
        }
        .sheet(isPresented: $scanning) {
            ScannerSheet { link in
                scanning = false
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { model.offer(link) }
            }
        }
        .sheet(item: $starting) { s in
            NewThreadSheet(on: s.link, agent: s.agent) { model.openRequest = $0 }
        }
    }

    private var onPhone: some View {
        Section {
            NavigationLink {
                ChatGPTView()
            } label: {
                ModelSourceRow(key: PhoneAgents.chatGPT, name: "ChatGPT", words: "Your ChatGPT plan or credits", ready: chatGPT.active.map { !book.out.contains(PhoneAgents.chatGPT($0.id)) } ?? false)
            }
            .accessibilityIdentifier("chatgpt")
            ForEach(PhoneCatalog.subscriptions) { p in
                NavigationLink {
                    ServiceView(provider: p)
                } label: {
                    ModelSourceRow(key: p.id, name: p.name, words: p.blurb, ready: !locked && book.ready(p))
                        .marksPlus(locked)
                }
                .accessibilityIdentifier("provider-\(p.id)")
            }
        } header: {
            Text("Without a computer")
        } footer: {
            Text("Messages go from this \(ThisDevice.noun) straight to the service.")
                .font(.ui(.footnote))
        }
    }

    // MARK: On a computer

    private var onComputer: some View {
        Section {
            ForEach(ComputerPlan.all) { plan in row(plan) }
        } header: {
            Text(only.map { "On \($0.name)" } ?? "On your computer")
        } footer: {
            Text(computerNote).font(.ui(.footnote))
        }
    }

    /// The one computer paired, where it's one: the section is named for it, not every row.
    private var only: HostLink? { computers.count == 1 ? computers[0] : nil }

    /// The computers whose sign-ins can be opened from here.
    private var able: [HostLink] { computers.filter { $0.connection == .connected && $0.serves(.agentSignIn) } }

    private var computerNote: String {
        if let only, only.connection != .connected { return "\(only.name) isn't connected." }
        if let only, !only.serves(.agentSignIn) { return "To add one, sign in on \(only.name), in Trek's Settings › Agents & Subscriptions." }
        if computers.isEmpty { return "Trek runs each one's own app on your computer, on your plan. Start its threads and answer it from here." }
        return "Sign in opens on \(only?.name ?? "the computer you pick"). Trek runs each one's own app there, on your plan, and you start its threads and answer it from here."
    }

    private func row(_ plan: ComputerPlan) -> some View {
        let ready = computers.first { $0.connection == .connected && plan.agent(on: $0) != nil }
        let there = ready ?? computers.first { $0.id == opened[plan.id] } ?? able.first ?? computers.first { $0.connection == .connected } ?? computers.first
        return Button {
            tap(plan, ready: ready, there: there)
        } label: {
            HStack(spacing: 14) {
                AgentGlyph(key: plan.id, size: 30)
                BesideOrOver(spacing: 8) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(plan.name).font(.ui(.headline)).foregroundStyle(Trek.foreground)
                        HStack(alignment: .firstTextBaseline, spacing: 6) {
                            if ready != nil {
                                Image(symbol: TrekSymbol.done).font(.ui(.footnote)).foregroundStyle(Trek.done).accessibilityHidden(true)
                            }
                            Text(words(plan, ready: ready, there: there)).foregroundStyle(Trek.muted)
                        }
                        .font(.ui(.subheadline))
                        if let why = refused[plan.id], ready == nil {
                            Text(why).font(.ui(.footnote)).foregroundStyle(Trek.failed)
                        }
                    }
                    .multilineTextAlignment(.leading)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    if asking == plan.id {
                        ProgressView()
                    } else if let verb = verb(plan, ready: ready, there: there) {
                        Text(verb).font(.ui(.subheadline).weight(.semibold))
                            // Ember only where the user is waited for: a sign-in opened and not finished.
                            .foregroundStyle(there.map { opened[plan.id] == $0.id } == true && ready == nil ? Trek.link : Trek.foreground)
                    }
                }
            }
            .padding(.vertical, 2)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(asking != nil || (ready == nil && there != nil && there?.connection != .connected))
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("computer-plan-\(plan.id)")
    }

    private func words(_ plan: ComputerPlan, ready: HostLink?, there: HostLink?) -> String {
        if let ready { return only == nil ? "Ready on \(ready.name)" : "Ready" }
        guard let there else { return plan.plans }
        if opened[plan.id] == there.id, ready == nil { return "Finish signing in on \(there.name)" }
        if only != nil { return plan.plans }
        if there.connection != .connected { return "\(plan.plans) · \(there.name) isn't connected" }
        return there.serves(.agentSignIn) ? plan.plans : "Sign in on \(there.name), in Trek's Settings › Agents & Subscriptions"
    }

    private func verb(_ plan: ComputerPlan, ready: HostLink?, there: HostLink?) -> String? {
        if ready != nil { return "New thread" }
        guard let there else { return "Pair" }
        guard there.connection == .connected, there.serves(.agentSignIn) else { return nil }
        return opened[plan.id] == there.id ? "Open again" : "Sign in"
    }

    private func tap(_ plan: ComputerPlan, ready: HostLink?, there: HostLink?) {
        if let ready, let agent = plan.agent(on: ready) {
            starting = Start(link: ready, agent: agent.key)
            return
        }
        guard let there else {
            // Its computer is the first: one is free.
            if model.mayPair(hostId: nil) { scanning = true } else { model.askForPlus(.moreComputers) }
            return
        }
        if able.count > 1 { choosing = plan } else { signIn(plan, on: there) }
    }

    /// Opens the plan's own sign-in on `there`.
    private func signIn(_ plan: ComputerPlan, on there: HostLink) {
        guard there.connection == .connected, there.serves(.agentSignIn) else { return }
        asking = plan.id
        refused[plan.id] = nil
        model.request(.agentSignIn(agent: plan.agents[0]), on: there) { reply in
            asking = nil
            switch reply {
            case .ack: opened[plan.id] = there.id
            case .error(_, _, let why): refused[plan.id] = only == nil ? "\(there.name): \(why)" : why
            default: break
            }
        }
    }
}
