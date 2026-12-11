import SwiftUI

/// Above the composer: what the thread runs with, each a chip that changes it, as the Mac's
/// composer does. The model (or another agent), its effort, how much the agent may do without
/// asking, and plan mode. Full access, when the Mac allows it at all, asks for Face ID first.
struct ThreadSettingsBar: View {
    var thread: ThreadSummary
    /// Bumped by the composer to open the model picker (the limit bar's Switch agent…).
    var pickRequest = 0
    /// Consultants for the next message (the consult pill), where the Mac takes them.
    var consult: Binding<ConsultRequest?>? = nil
    /// Bumped to open the consult sheet (the line over the composer was tapped).
    var consultRequest = 0
    @State private var consulting = false
    @Environment(AppModel.self) private var model
    @State private var confirmingFull = false

    @State private var picking = false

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
        // All three in the width, never cut off at the screen's edge: the words go from the
        // plan chip, then the access chip, before the row has to scroll.
        ViewThatFits(in: .horizontal) {
            row(words: 4)
            row(words: 3)
            row(words: 2)
            row(words: 1)
            row(words: 0)
            ScrollView(.horizontal, showsIndicators: false) { row(words: 0) }
                .scrollClipDisabled()
        }
        .onAppear { if Launch.sheet == "model" { picking = true } }
        .onChange(of: pickRequest) { picking = true }
        .onChange(of: consultRequest) { consulting = true }
        .sheet(isPresented: $consulting) {
            if let consult { ConsultSheet(threadID: thread.id, consult: consult) }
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
                    // Any model on this phone but Apple's is Plus: the paywall comes up over the
                    // picker, and the thread keeps the model it has.
                    guard model.mayRun(agentKey, on: model.link(for: thread.id)) else {
                        return model.askForPlus(.deviceModels)
                    }
                    // A Mac that holds a move for the next message, as its own composer does (the
                    // bar over the composer says so, and Stay on drops it); an older one moves now.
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
                pickEffort: { model.setPrefs(thread.id, effort: $0) })
                .showsPaywall()
        }

    }

    /// The chips; `words`: 4 all labelled, 3 the plan chip an icon, 2 the access chip's label
    /// shortened too ("Accept edits"), 1 the model's effort left out too, 0 the access chip an
    /// icon (the effort back).
    private func row(words: Int) -> some View {
        HStack(spacing: 6) {
            modelChip(effort: words != 1)
            // A thread on this phone has no tools to gate or plan with.
            if model.link(for: thread.id)?.isPhone != true {
                accessChip(label: words >= 3 ? access.label : words >= 1 ? access.shortLabel : nil)
                planChip(labelled: words >= 4)
            }
            if consult != nil, model.serves(.consult, on: thread.id) { consultChip }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 2)
    }

    /// Logo, model and effort, like the Mac's composer pill; opens the model picker.
    private func modelChip(effort: Bool) -> some View {
        Button {
            picking = true
        } label: {
            chip {
                ModelChipLabel(agentKey: thread.agent.key, agentLogo: thread.agent.logo, model: modelName, effort: effort ? thread.effort : nil)
            }
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Model: \(modelName)\(thread.effort.map { ", effort \(Effort.label($0))" } ?? "")")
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
                        Image(systemName: level == access ? "checkmark" : level.icon)
                    }
                }
                .disabled(level == .fullAccess && !fullAccessAllowed)
            }
        } label: {
            chip {
                Image(systemName: access.icon).font(.system(size: 12, weight: .semibold)).foregroundStyle(access.tint ?? Trek.muted)
                if let label { Text(label).fixedSize() }
                Image(systemName: "chevron.down").font(.system(size: 9, weight: .bold)).foregroundStyle(Trek.muted)
            }
        }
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
            chip(selected: on) {
                Image(systemName: "person.2.wave.2").font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(on ? Trek.accent : Trek.muted)
            }
        }
        .buttonStyle(.plain)
        .accessibilityLabel(on ? "Consulting other models" : "Consult other models")
    }

    private func planChip(labelled: Bool) -> some View {
        Button {
            model.setPrefs(thread.id, plan: !plan)
        } label: {
            chip(selected: plan) {
                Image(systemName: "checklist").font(.system(size: 12, weight: .semibold)).foregroundStyle(plan ? Trek.plan : Trek.muted)
                if labelled { Text("Plan").fixedSize() }
            }
        }
        .buttonStyle(.plain)
        .accessibilityLabel(plan ? "Plan mode on" : "Plan mode off")
    }

    /// A pill as the Mac's composer has them: neutral, its icon tinted where it means something,
    /// a shade darker when `selected` (plan mode on).
    private func chip<Content: View>(selected: Bool = false, @ViewBuilder _ content: () -> Content) -> some View {
        HStack(spacing: 5) { content() }
            .font(.ui(.footnote).weight(.medium))
            .foregroundStyle(Trek.foreground)
            .padding(.horizontal, 10)
            .frame(height: 30)
            .barText()
            .glassEffect(selected ? .regular.tint(Trek.foreground.opacity(0.12)).interactive() : .regular.interactive(), in: Capsule())
    }
}
