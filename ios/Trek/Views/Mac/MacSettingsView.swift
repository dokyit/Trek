import SwiftUI
import UIKit

/// The Mac's settings the phone may change, grouped as the Mac's Settings pages group them:
/// General (new threads, composer, inbox), Permissions, Notifications and Appearance. Each change
/// shows at once and goes to the Mac, which puts it back (saying why) if it refuses. Full access
/// is unlocked, and API keys and the phone server set, on the Mac only.
struct MacSettingsView: View {
    /// The machine whose settings these are (the selected one when it isn't handed in).
    var machine: HostLink? = nil
    @Environment(AppModel.self) private var model

    private var link: HostLink? { machine ?? model.selected }

    var body: some View {
        CardForm {
            if let s = link?.macSettings {
                MacSettingsForm(s: s, link: link)
            } else {
                MachineAsk(link: link, asking: "Asking your Mac…", ask: .settings) { model.loadSettings(on: link) }
            }
        }
        .scrollContentBackground(.hidden)
        .background(PageGround(color: Trek.grouped))
        // Named as the machine's row names it: a PC has these too.
        .navigationTitle("Trek settings")
        .navigationSubtitle(link?.name ?? "")
        .task { model.loadSettings(on: link) }
        .asksAgainOnConnect(link) { model.loadSettings(on: link) }
    }
}

private struct MacSettingsForm: View {
    var s: MacSettings
    var link: HostLink?
    @Environment(AppModel.self) private var model

    private func set(_ change: SettingsChange) { model.changeSettings(change, on: link) }

    private var agentName: String { link?.agents.first { $0.key == s.defaultAgent }?.name ?? s.defaultAgent }
    private var models: [ModelOption] { link?.models(of: s.defaultAgent) ?? [] }
    private var efforts: [String] { link?.efforts(agent: s.defaultAgent, model: s.defaultModel) ?? [] }

    var body: some View {
        Section {
            Picker("Agent", selection: Binding(get: { lastSelected ? Self.lastSelectedTag : s.defaultAgent },
                                               set: { set($0 == Self.lastSelectedTag ? SettingsChange(lastSelected: true) : SettingsChange(defaultAgent: $0)) })) {
                if s.lastSelected != nil, link?.serves(.lastSelected) == true { Text("Last selected").tag(Self.lastSelectedTag) }
                ForEach(link?.agents ?? []) { a in Text(a.name).tag(a.key) }
                if link?.agents.contains(where: { $0.key == s.defaultAgent }) != true { Text(agentName).tag(s.defaultAgent) }
            }
            if !lastSelected {
                Picker("Model", selection: Binding(get: { s.defaultModel ?? "" }, set: { set(SettingsChange(defaultModel: $0)) })) {
                    Text("Agent's default").tag("")
                    ForEach(models) { m in Text(m.label).tag(m.id) }
                    if let id = s.defaultModel, !models.contains(where: { $0.id == id }) { Text(ModelNaming.display(id)).tag(id) }
                }
            }
            if !lastSelected, !efforts.isEmpty {
                Picker("Reasoning effort", selection: Binding(get: { s.defaultEffort }, set: { set(SettingsChange(defaultEffort: $0)) })) {
                    ForEach(efforts, id: \.self) { e in Text(Effort.label(e)).tag(e) }
                    if !efforts.contains(s.defaultEffort) { Text(Effort.label(s.defaultEffort)).tag(s.defaultEffort) }
                }
            }
        } header: {
            Text("New threads")
        } footer: {
            Text(lastSelected
                 ? "New threads start with the agent, account, model and effort last selected in the composer."
                 : "New threads on the Mac and here start with this agent and model. Leave the model on the agent's default to follow whatever it recommends.")
                .font(.ui(.footnote))
        }

        Section {
            VStack(alignment: .leading, spacing: 10) {
                Text("Messages sent while an agent works")
                Picker("Messages sent while an agent works", selection: Binding(get: { s.followUp }, set: { set(SettingsChange(followUp: $0)) })) {
                    ForEach(SendMode.allCases) { Text($0.label).tag($0) }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
            }
            .padding(.vertical, 4)
        } header: {
            Text("Composer")
        } footer: {
            Text("Steer slips your message in at the agent's next step. Queue holds it until the turn ends. For messages sent on the Mac; this \(ThisDevice.noun) has its own in Settings › Threads.")
                .font(.ui(.footnote))
        }

        Section {
            Picker("Settle finished threads", selection: Binding(get: { s.autoSettleDays }, set: { set(SettingsChange(autoSettleDays: $0)) })) {
                ForEach(Self.settleChoices, id: \.days) { c in Text(c.label).tag(c.days) }
                if !Self.settleChoices.contains(where: { $0.days == s.autoSettleDays }) {
                    Text("\(s.autoSettleDays) days").tag(s.autoSettleDays)
                }
            }
        } header: {
            Text("Inbox")
        } footer: {
            Text("Read threads leave the inbox after this long. Threads waiting on you never settle on their own.")
                .font(.ui(.footnote))
        }

        if s.resumeInterrupted != nil || s.continueOnOtherAccount != nil {
            Section {
                if let on = s.resumeInterrupted {
                    Toggle(isOn: Binding(get: { on }, set: { set(SettingsChange(resumeInterrupted: $0)) })) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Resume interrupted threads")
                            Text("When Trek opens, threads a quit or crash cut off carry on by themselves")
                                .font(.ui(.footnote)).foregroundStyle(Trek.muted)
                        }
                    }
                }
                if let on = s.continueOnOtherAccount {
                    Toggle(isOn: Binding(get: { on }, set: { set(SettingsChange(continueOnOtherAccount: $0)) })) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Continue on another account")
                            Text("At a usage limit, carry on with another account of the same agent that has room")
                                .font(.ui(.footnote)).foregroundStyle(Trek.muted)
                        }
                    }
                }
            } header: {
                Text("Interruptions")
            } footer: {
                Text("Off, the Mac offers these and waits for you.")
                    .font(.ui(.footnote))
            }
            .tint(Trek.done)
        }

        if let on = s.stayReachable, link?.serves(.stayReachable) == true {
            Section {
                Toggle("Stay reachable while plugged in",
                       isOn: Binding(get: { on }, set: { set(SettingsChange(stayReachable: $0)) }))
            } header: {
                Text("Staying reachable")
            } footer: {
                Text(on && s.stayRefused == true
                     ? "It doesn't let Trek keep it awake. Trek asks again every few minutes."
                     : "It doesn't go to sleep by itself while it's plugged in. The screen still turns off, and choosing Sleep or closing the lid still works.")
                    .font(.ui(.footnote))
            }
            .tint(Trek.done)
        }

        Section {
            NavigationLink {
                AccessPicker(current: s.defaultAccess, unlocked: s.fullAccess == true) { set(SettingsChange(defaultAccess: $0)) }
            } label: {
                LabeledContent("Hand-holding", value: s.defaultAccess.label)
            }
            // The rules on top of the level: read and tried from here, written where the Mac lets it.
            if link?.serves(.rules) == true {
                NavigationLink {
                    RulesView(link: link)
                } label: {
                    LabeledContent("Permission rules", value: s.phoneRules == true ? "" : "Read only")
                }
            }
        } header: {
            Text("Permissions")
        } footer: {
            Text(s.fullAccess == true
                 ? "What new threads start with. Change it for any thread from its settings bar."
                 : "What new threads start with. Full access is locked: only your Mac can unlock it, in Settings › Permissions.")
                .font(.ui(.footnote))
        }

        if let on = s.sendFailedChecks, let projects = link?.projects.filter(\.isRepo), !projects.isEmpty {
            Section {
                ForEach(projects) { p in
                    Toggle(p.name, isOn: Binding(get: { on.contains(p.id) },
                                                 set: { set(SettingsChange(sendFailedChecks: ProjectSwitch(projectId: p.id, on: $0))) }))
                }
            } header: {
                Text("Send failing checks to the agent")
            } footer: {
                Text("When a pull request a thread opened fails CI, its checks and the end of their logs go back to that thread without asking, up to \(FailingChecks.autoTries) tries a pull request. Off, the thread's bar offers Send to agent.")
                    .font(.ui(.footnote))
            }
            .tint(Trek.done)
        }

        Section {
            Picker("Alerts", selection: Binding(get: { s.notifications }, set: { set(SettingsChange(notifications: $0)) })) {
                ForEach([NotifyMode.bannerAndSound, .banner, .sound, .off]) { Text($0.label).tag($0) }
            }
        } header: {
            Text("Notifications on the Mac")
        } footer: {
            Text("When a turn finishes or an agent is waiting for your approval.")
                .font(.ui(.footnote))
        }

        Section {
            Picker("Theme", selection: Binding(get: { s.theme }, set: { set(SettingsChange(theme: $0)) })) {
                ForEach(MacTheme.allCases) { Text($0.label).tag($0) }
            }
            .pickerStyle(.segmented)
            .padding(.vertical, 2)
        } header: {
            Text("Appearance on the Mac")
        } footer: {
            Text("This \(ThisDevice.noun)'s own theme is under Appearance.")
                .font(.ui(.footnote))
        }
    }

    /// The Agent picker's own choice, which no agent's key is.
    private static let lastSelectedTag = "last selected"
    private var lastSelected: Bool { s.lastSelected == true && link?.serves(.lastSelected) == true }

    private static let settleChoices: [(days: Int, label: String)] = [(0, "Never"), (1, "1 day"), (3, "3 days"), (7, "1 week")]
}

/// The Mac's hand-holding levels, each with what it means, the current one ticked. Full access
/// shows only once the Mac has unlocked it.
private struct AccessPicker: View {
    var current: Access
    var unlocked: Bool
    var pick: (Access) -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        CardForm {
            Section {
                ForEach(Access.allCases.filter { $0 != .fullAccess || unlocked || current == .fullAccess }) { a in
                    Button {
                        pick(a)
                        dismiss()
                    } label: {
                        HStack(spacing: 12) {
                            VStack(alignment: .leading, spacing: 3) {
                                Text(a.label).foregroundStyle(Trek.foreground)
                                Text(a.help).font(.ui(.footnote)).foregroundStyle(Trek.muted)
                            }
                            Spacer()
                            if a == current {
                                Image(systemName: "checkmark").fontWeight(.semibold).foregroundStyle(Trek.foreground)
                            }
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(a == current ? .isSelected : [])
                }
            } footer: {
                Text("Change it for any thread from its settings bar.")
                    .font(.ui(.footnote))
            }
        }
        .scrollContentBackground(.hidden)
        .background(PageGround(color: Trek.grouped))
        .navigationTitle("Hand-holding")
        .navigationBarTitleDisplayMode(.inline)
    }
}

/// Settings › Notifications: the Mac tells this iPhone when a thread needs the user, through
/// the ntfy app. ntfy's iOS app opens no subscribe link, so the topic is copied and pasted.
struct PhoneNotificationsSection: View {
    /// The machine whose settings these are (the selected one when it isn't handed in).
    var machine: HostLink? = nil
    @Environment(AppModel.self) private var model
    @State private var server = ""
    @State private var confirmNewTopic = false

    private var link: HostLink? { machine ?? model.selected }

    var body: some View {
        if let s = link?.macSettings {
            sections(s.push)
        } else {
            Section {
                MachineAsk(link: link, asking: "Asking your Mac…", ask: .settings) { model.loadSettings(on: link) }
            } header: {
                Text("Notifications")
            }
        }
    }

    @ViewBuilder
    private func sections(_ push: PushSettings) -> some View {
        Section {
            Toggle(isOn: Binding(get: { push.enabled }, set: { model.changeSettings(SettingsChange(push: $0), on: link) })) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Tell my phone when a thread needs me")
                    Text("Also when one finishes or fails: here through your iCloud when your Mac uses the same Apple Account, on the Home Screen web remote once its Notifications are on, and through the ntfy app if you use it")
                        .font(.ui(.footnote))
                        .foregroundStyle(Trek.muted)
                }
            }
            .tint(Trek.done)
            if push.enabled {
                Picker("Send them", selection: Binding(get: { push.when }, set: { model.changeSettings(SettingsChange(pushWhen: $0), on: link) })) {
                    ForEach(PushWhen.allCases) { Text($0.label).tag($0) }
                }
            }
        } header: {
            Text("Notifications")
        } footer: {
            Group {
                if push.enabled {
                    Text("Away means no keyboard or mouse on your Mac for two minutes, or its screen locked. Tapping a notification opens the thread here.")
                }
            }
            .font(.ui(.footnote))
        }

        if push.enabled, !push.topic.isEmpty {
            Section {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Topic").font(.ui(.footnote)).foregroundStyle(Trek.muted)
                    Text(push.topic)
                        .font(.code(.subheadline))
                        .textSelection(.enabled)
                        .lineLimit(1)
                        .minimumScaleFactor(0.6)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 7)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(Trek.foreground.opacity(0.06), in: RoundedRectangle(cornerRadius: Trek.corner(.control), style: .continuous))
                }
                .padding(.vertical, 2)
                Button("Copy topic", systemImage: "doc.on.doc") {
                    UIPasteboard.general.string = push.topic
                    model.show("Topic copied")
                }
                Button("Send a test", symbol: TrekSymbol.notifications) {
                    model.changeSettings(SettingsChange(pushTest: true), on: link) {
                        model.show("Sent. It should arrive through ntfy in a moment.")
                    }
                }
                VStack(alignment: .leading, spacing: 8) {
                    step(1, "Copy the topic.")
                    step(2, "Open ntfy and tap +.")
                    step(3, "Paste the topic and tap Subscribe.")
                    if !Self.isDefault(push.server) {
                        step(4, "Turn on “Use another server” and enter \(push.server).")
                    }
                }
                .padding(.vertical, 4)
            } header: {
                Text("Also through the ntfy app (optional)")
            } footer: {
                Text("Keep the topic to yourself: anyone who has it can read what's sent.")
                    .font(.ui(.footnote))
            }

            Section {
                TextField("Server", text: $server, prompt: Text("https://ntfy.sh"))
                    .keyboardType(.URL)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .submitLabel(.done)
                    .onSubmit {
                        let value = server.trimmingCharacters(in: .whitespaces)
                        if !value.isEmpty, value != push.server { model.changeSettings(SettingsChange(pushServer: value), on: link) } else { server = push.server }
                    }
                Button("New topic", symbol: TrekSymbol.retry, role: .destructive) { confirmNewTopic = true }
            } header: {
                Text("ntfy server")
            } footer: {
                Text("The free ntfy.sh, or your own server.")
                    .font(.ui(.footnote))
            }
            .onAppear { server = push.server }
            .onChange(of: push.server) { server = push.server }
            .confirmationDialog("Make a new topic?", isPresented: $confirmNewTopic, titleVisibility: .visible) {
                Button("New topic", role: .destructive) { model.changeSettings(SettingsChange(newPushTopic: true), on: link) }
            } message: {
                Text("The old topic stops getting notifications. Subscribe to the new one in ntfy.")
            }
        }
    }

    private func step(_ n: Int, _ text: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Text("\(n)")
                .font(.ui(.caption).weight(.bold).monospacedDigit())
                .foregroundStyle(Trek.foreground)
                .frame(width: 20, height: 20)
                .background(Trek.foreground.opacity(0.08), in: Circle())
            Text(text).font(.ui(.subheadline))
        }
    }

    private static func isDefault(_ server: String) -> Bool {
        let s = server.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: "/ "))
        return s == "https://ntfy.sh" || s == "ntfy.sh"
    }
}
