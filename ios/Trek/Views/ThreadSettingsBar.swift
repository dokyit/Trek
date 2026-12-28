import SwiftUI

/// In the message box's last row: what the thread runs with, each a quiet control that changes
/// it, as the Mac's composer has them: words at rest, a fill when on. The model (or another agent), its
/// effort, how much the agent may do without asking, and plan mode. Full access, when the Mac
/// allows it at all, asks for Face ID first.
struct ThreadSettingsBar: View {
    var thread: ThreadSummary
    /// Bumped by the composer to open the model picker (the limit bar's Switch agent…).
    var pickRequest = 0
    /// Consultants for the next message (the consult pill), where the Mac takes them.
    var consult: Binding<ConsultRequest?>? = nil
    /// Bumped to open the consult sheet (its line in the message box was tapped).
    var consultRequest = 0
    /// Off while the box is one line (a card waits, a command is being picked, a bot's chat):
    /// nothing of it shows, and the sheets a notice asks for (the limit's "Switch…", a pending
    /// consult) still open from it.
    var showsChips = true
    @State private var consulting = false
    @Environment(AppModel.self) private var model
    @State private var confirmingFull = false

    @State private var picking = false
    @Namespace private var growing
    @MotionAllowed private var motion

    private var agent: AgentOption? { model.link(for: thread.id)?.agents.first { $0.key == thread.agent.key } }
    private var fullAccessAllowed: Bool { model.link(for: thread.id)?.fullAccessAllowed ?? false }
    private var current: ModelOption? { ModelNaming.current(thread.model, agent: agent) }
    private var access: Access { thread.access ?? .autoAcceptEdits }
    private var plan: Bool { thread.plan ?? false }
    /// The model's name: the Mac's label, else the agent's default model, else the agent.
    private var modelName: String {
        if let label = thread.modelLabel, !label.isEmpty, thread.model != nil { return label }
        return current?.label ?? thread.agent.name
    }

    var body: some View {
        // One view whichever it shows: on a `Group` the sheets would belong to the branch, and a
        // card coming up (which takes the chips away) would close an open one.
        ZStack {
            if showsChips { chips }
            else { Color.clear.frame(width: 0, height: 0) }
        }
        .onAppear { if Launch.sheet == "model" { picking = true } }
        .onChange(of: pickRequest) { picking = true }
        .onChange(of: consultRequest) { consulting = true }
        .sheet(isPresented: $consulting) {
            if let consult { ConsultSheet(threadID: thread.id, consult: consult).grows(from: .consult, in: growing) }
        }
        .sheet(isPresented: $picking) {
            ModelPickerSheet(
                agents: model.link(for: thread.id)?.agents ?? [],
                agentKey: thread.agent.key,
                modelID: thread.model ?? current?.id,
                effort: thread.effort,
                efforts: { agentKey, modelID in
                    let a = model.link(for: thread.id)?.agents.first { $0.key == agentKey }
                    return ModelNaming.current(modelID, agent: a)?.efforts ?? []
                },
                pickModel: { agentKey, modelID in
                    // A Mac that holds a move for the next message, as its own composer does (the
                    // row in the message box says so, and Stay on drops it); an older one moves now.
                    let holds = model.serves(.switchPreview, on: thread.id)
                    if agentKey != thread.agent.key {
                        if holds {
                            model.holdSwitch(thread.id, agent: agentKey, model: modelID)
                        } else {
                            // Another provider: switch the agent and pick its model in one request.
                            model.setPrefs(thread.id, agent: agentKey, model: modelID)
                        }
                    } else {
                        // Back on its own agent: nothing waits to move any more.
                        if holds, thread.pendingSwitch != nil { model.stayOnAgent(thread.id) }
                        if modelID != thread.model { model.setPrefs(thread.id, model: modelID) }
                    }
                },
                pickEffort: { model.setPrefs(thread.id, effort: $0) },
                fast: thread.fast == true,
                // With a move to another agent waiting, the next message is that agent's.
                pickFast: model.serves(.fast, on: thread.id) && thread.pendingSwitch == nil
                    ? { model.setPrefs(thread.id, fast: $0) } : nil,
                // Any model on this phone but Apple's and the ChatGPT plan's is Plus.
                plusFor: { model.plusFor($0, on: model.link(for: thread.id), starting: false) },
                offers: model.plusOffers(on: model.link(for: thread.id), starting: false))
                .showsPaywall()
                .grows(from: .model, in: growing)
        }

    }

    private var chips: some View {
        // All of them in the room between + and the buttons, never over either: the words go
        // from the plan chip, then the access chip, then the effort, before the row has to scroll.
        ViewThatFits(in: .horizontal) {
            row(words: 4)
            row(words: 3)
            row(words: 2)
            row(words: 1)
            row(words: 0)
            row(words: -1)
            // A scroll view is touched only inside its own frame: here the row takes a finger's
            // 44 itself, and the scroll view gives the 14 back. It clips at its edges: + stands
            // before it and the buttons after.
            ScrollView(.horizontal, showsIndicators: false) { row(words: -1).padding(.vertical, Self.reach) }
                .padding(.vertical, -Self.reach)
        }
        .animation(.glass(motion), value: plan)
        .animation(.glass(motion), value: access)
        .animation(.glass(motion), value: consult?.wrappedValue != nil)
    }

    /// The chips; `words`: 4 all labelled, 3 the plan chip an icon, 2 the access chip's label
    /// shortened too ("Accept edits"), 1 the model's effort left out too, 0 the access chip an
    /// icon (the effort back), -1 an icon and no effort: what a phone's box has room for beside
    /// the microphone and Send.
    private func row(words: Int) -> some View {
        HStack(spacing: Self.gap) {
            modelChip(effort: words != 1 && words != -1)
            // A thread on this phone has no tools to gate or plan with.
            if model.link(for: thread.id)?.isPhone != true {
                accessChip(label: words >= 3 ? access.label : words >= 1 ? access.shortLabel : nil)
                planChip(labelled: words >= 4)
            }
            if consult != nil, model.serves(.consult, on: thread.id) { consultChip }
            Spacer(minLength: 0)
        }
    }

    /// Between two of them: with the room inside each, their words stand 20 apart.
    private static let gap: CGFloat = 4
    /// How far a finger reaches past one of them, above and below (`QuietControl`).
    private static let reach: CGFloat = (ControlLook.touch - 30) / 2

    /// Logo, model and effort, like the Mac's composer pill; opens the model picker.
    private func modelChip(effort: Bool) -> some View {
        Button {
            picking = true
        } label: {
            chip {
                ModelChipLabel(agentKey: thread.agent.key, agentLogo: thread.agent.logo, model: modelName,
                               account: effort ? agent?.account : nil, effort: effort ? thread.effort : nil)
            }
        }
        .buttonStyle(QuietButton())
        .growsSheet(.model, in: growing)
        .accessibilityLabel("Model: \(modelName)\(agent?.account.map { ", account \($0)" } ?? "")\(thread.effort.map { ", effort \(Effort.label($0))" } ?? "")")
    }

    private func accessChip(label: String?) -> some View {
        Menu {
            ForEach(Access.allCases) { level in
                Button {
                    if level == .fullAccess { confirmingFull = true } else { model.setPrefs(thread.id, access: level) }
                } label: {
                    Label {
                        Text(level.label)
                        Text(level == .fullAccess && !fullAccessAllowed ? "Locked on your Mac" : level.help)
                    } icon: {
                        Image(symbol: level == access ? "checkmark" : level.icon)
                    }
                }
                .disabled(level == .fullAccess && !fullAccessAllowed)
            }
        } label: {
            chip {
                Image(symbol: access.icon).font(.system(size: 12, weight: .semibold)).foregroundStyle(access.tint ?? Trek.muted)
                if let label { Text(label).fixedSize() }
                Image(systemName: "chevron.down").font(.system(size: 9, weight: .bold)).foregroundStyle(Trek.muted)
            }
            .quietControl()
        }
        .quietMenu()
        .accessibilityLabel("Access: \(access.label)")
        .task(id: confirmingFull) {
            guard confirmingFull else { return }
            confirmingFull = false
            switch await DeviceOwner.confirm("Let \(thread.agent.name) run with no prompts and no sandbox") {
            case .success: model.setPrefs(thread.id, access: .fullAccess)
            case .failure(let e): if let m = e.message { model.show(m, error: true) }
            }
        }
    }

    /// The Mac's consult pill: other models to ask before the agent acts.
    private var consultChip: some View {
        let on = consult?.wrappedValue != nil
        return Button { consulting = true } label: {
            chip {
                Image(symbol: TrekSymbol.consult).font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(on ? Trek.accent : Trek.muted)
            }
        }
        .buttonStyle(QuietButton(on: on))
        .growsSheet(.consult, in: growing)
        .accessibilityLabel(on ? "Consulting other models" : "Consult other models")
    }

    private func planChip(labelled: Bool) -> some View {
        Button {
            model.setPrefs(thread.id, plan: !plan)
        } label: {
            chip {
                Image(symbol: TrekSymbol.plan).font(.system(size: 12, weight: .semibold)).foregroundStyle(plan ? Trek.plan : Trek.muted)
                if labelled { Text("Plan").fixedSize() }
            }
        }
        .buttonStyle(QuietButton(on: plan))
        .accessibilityLabel(plan ? "Plan mode on" : "Plan mode off")
    }

    /// What one of them says: its icon tinted where it means something, its words in the ink. Its
    /// shape is `QuietControl`'s: none at rest.
    private func chip<Content: View>(@ViewBuilder _ content: () -> Content) -> some View {
        HStack(spacing: 6) { content() }
            .font(.ui(.footnote).weight(.medium))
            .foregroundStyle(Trek.foreground)
            .barText()
    }
}
