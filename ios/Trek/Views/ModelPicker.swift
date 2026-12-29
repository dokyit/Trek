import SwiftUI

/// Names a thread's model as the Mac's composer does (`composer::model_name`, `default_model`).
enum ModelNaming {
    /// True when `id` is `candidate` or a dated snapshot of it (`claude-haiku-4-5-20251001`).
    static func same(_ id: String, _ candidate: String) -> Bool {
        if id == candidate { return true }
        guard id.hasPrefix(candidate + "-") else { return false }
        let date = id.dropFirst(candidate.count + 1)
        return date.count == 8 && date.allSatisfy(\.isNumber)
    }

    /// The agent's model when the thread hasn't picked one: Opus 5.6 for Claude, or 5.5, else the first.
    /// OpenCode's is only the one the computer names: the first it lists may cost money.
    static func defaultModel(_ agent: AgentOption?) -> ModelOption? {
        guard let agent else { return nil }
        return agent.models.first { $0.id == "claude-opus-5-6" }
            ?? agent.models.first { $0.id == "claude-opus-5-5" }
            ?? agent.models.first { $0.id == agent.defaultModel }
            ?? (agent.key == "opencode" ? nil : agent.models.first)
    }

    /// The model a thread runs: its own pick, else its agent's default.
    static func current(_ modelID: String?, agent: AgentOption?) -> ModelOption? {
        if let id = modelID {
            return agent?.models.first { same(id, $0.id) } ?? ModelOption(id: id, label: display(id))
        }
        return defaultModel(agent)
    }

    /// A model the agent didn't name, named from its id: `claude-opus-5-5` → "Opus 5.5",
    /// `gpt-5.6-sol` → "GPT-5.6 Sol", `kimi-k3` → "Kimi K3". The id itself is never shown.
    nonisolated static func display(_ id: String) -> String {
        var words = id.split(separator: "-").map(String.init)
        // A dated snapshot (`…-20251001`) and the vendor before the family say nothing more.
        if let last = words.last, last.count == 8, last.allSatisfy(\.isNumber) { words.removeLast() }
        if words.count > 1, ["claude", "anthropic"].contains(words[0].lowercased()) { words.removeFirst() }
        var out: [String] = []
        for w in words {
            if w.lowercased() == "gpt" {
                out.append("GPT")
                continue
            }
            if let prev = out.last {
                // `gpt-5.6` → "GPT-5.6".
                if prev == "GPT", w.first?.isNumber == true {
                    out[out.count - 1] = "GPT-" + w
                    continue
                }
                // Version digits split by hyphens (`5-5`) join with a dot.
                if w.allSatisfy(\.isNumber), prev.allSatisfy({ $0.isNumber || $0 == "." }) {
                    out[out.count - 1] = prev + "." + w
                    continue
                }
            }
            out.append(w.prefix(1).uppercased() + w.dropFirst())
        }
        return out.isEmpty ? id : out.joined(separator: " ")
    }
}

/// The model chip's label, as on the Mac: the agent's logo, the model, its effort in muted text.
struct ModelChipLabel: View {
    var agentKey: String
    /// The agent's logo, when the Mac names one (`AgentRef.logo`).
    var agentLogo: String? = nil
    var model: String
    /// Which account, where this phone has several of the same service.
    var account: String? = nil
    var effort: String?
    var logo: CGFloat = 15

    var body: some View {
        HStack(spacing: 5) {
            AgentGlyph(key: agentLogo ?? agentKey, size: logo)
            Text(model).lineLimit(1)
            if let account {
                Text(AccountLabels.short(account)).foregroundStyle(Trek.muted).lineLimit(1)
            }
            if let effort {
                Text(Effort.label(effort)).foregroundStyle(Trek.muted).lineLimit(1)
            }
            Image(systemName: "chevron.down").font(.system(size: 9, weight: .bold)).foregroundStyle(Trek.muted)
        }
    }
}

/// The model picker, in the spirit of the Mac's model popover: a rail of providers (their logos)
/// down the side, the chosen provider's models beside it with the current one checked, and the
/// effort underneath, Faster to Smarter. Picking a model from another provider switches the
/// thread's agent and model in one go.
struct ModelPickerSheet: View {
    var agents: [AgentOption]
    var agentKey: String
    var modelID: String?
    var effort: String?
    /// The efforts `model` of `agent` takes, lowest first.
    var efforts: (_ agent: String, _ model: String?) -> [String]
    var pickModel: (_ agent: String, _ model: String) -> Void
    var pickEffort: (String) -> Void
    /// Fast mode, where the computer serves it: on or off, and what switches it.
    var fast = false
    var pickFast: ((Bool) -> Void)? = nil
    /// What an agent's models need Plus for here, or nil when they can be picked.
    var plusFor: (_ agent: String) -> PlusFeature? = { _ in nil }
    /// Without Plus, what it would add to this list: under the models that can be picked.
    var offers: [PlusOffer] = []

    @Environment(AppModel.self) private var model
    @State private var rail: String?
    /// Narrows a long list (OpenRouter's hundreds) by name or id.
    @State private var query = ""
    @Environment(\.dismiss) private var dismiss

    /// Lists longer than this get a search field.
    static let searchFrom = 12

    private var agent: AgentOption? { agents.first { $0.key == agentKey } }
    private var current: ModelOption? { ModelNaming.current(modelID, agent: agent) }
    private var shown: AgentOption? { agents.first { $0.key == (rail ?? agentKey) } ?? agent }
    private var groups: [AgentGroup] { AgentGroup.of(agents) }
    /// The other accounts of what's shown, itself among them.
    private var accounts: [AgentOption] { shown.map { s in groups.first { $0.agents.contains(s) }?.agents ?? [] } ?? [] }
    private var currentEfforts: [String] { efforts(agentKey, current?.id) }
    private var offersFast: Bool { pickFast != nil && current?.fast == true }

    /// Tall enough for every provider on the rail and the longest model list, up to most of the
    /// screen (it scrolls, or drags up to full height, past that).
    private var fitHeight: CGFloat {
        let rail = CGFloat(groups.count) * 56 + 8
        let list = CGFloat(agents.map(\.models.count).max() ?? 0) * 52 + 40
        let effort: CGFloat = currentEfforts.isEmpty ? 16 : 128
        let plan: CGFloat = agents.contains { PhoneAgents.isChatGPT($0.key) } ? 44 : 0
        let several: CGFloat = groups.contains { $0.agents.count > 1 } ? 56 : 0
        let more: CGFloat = offers.isEmpty ? 0 : CGFloat(offers.count) * 62 + 40
        let quick: CGFloat = offersFast ? 56 : 0
        return min(96 + max(rail, list + plan + several + more) + effort + quick, 640)
    }

    var body: some View {
        VStack(spacing: 0) {
            header
            HStack(alignment: .top, spacing: 0) {
                railColumn
                Rectangle().fill(Trek.border).frame(width: 0.5).padding(.vertical, 4)
                modelList
            }
            .frame(maxHeight: .infinity)
            if offersFast { fastRow }
            if !currentEfforts.isEmpty {
                effortSection
            }
        }
        // Its glass at the edge, the theme's ground under the list: a request's orange button
        // behind the sheet shone through as the loudest thing on it.
        .background(Trek.background.opacity(0.82).ignoresSafeArea())
        .presentationDetents([.height(fitHeight), .large])
        .presentationDragIndicator(.visible)
        .sensoryFeedback(.selection, trigger: modelID)
        .sensoryFeedback(.selection, trigger: effort)
    }

    private var header: some View {
        HStack(alignment: .center, spacing: 12) {
            VStack(alignment: .leading, spacing: 3) {
                Text("Model").font(.ui(.title3).weight(.semibold))
                HStack(spacing: 5) {
                    AgentGlyph(key: agent?.logo ?? agentKey, size: 13)
                    Text([agent?.name, agent?.account, current?.label, effort.map(Effort.label)].compactMap { $0 }.joined(separator: " · "))
                        .lineLimit(1)
                }
                .font(.ui(.footnote))
                .foregroundStyle(Trek.muted)
            }
            Spacer()
            Button {
                dismiss()
            } label: {
                Image(systemName: "checkmark")
                    .font(.system(size: 15, weight: .semibold))
                    .frame(width: 40, height: 40)
            }
            .buttonStyle(.glass)
            .buttonBorderShape(.circle)
            .accessibilityLabel("Done")
        }
        .padding(.horizontal, 20)
        .padding(.top, 22)
        .padding(.bottom, 12)
    }

    private var railColumn: some View {
        ScrollView(showsIndicators: false) {
            VStack(spacing: 6) {
                ForEach(groups) { group in
                    // The thread's own account where it's of this service, else the first.
                    let a = group.agents.first { $0.key == agentKey } ?? group.agents[0]
                    let browsing = group.agents.contains { $0.key == (rail ?? agentKey) }
                    Button {
                        withAnimation(.snappy(duration: 0.2)) { rail = a.key }
                    } label: {
                        AgentGlyph(a.ref, size: 26)
                            .frame(width: 50, height: 50)
                            .background {
                                SoftCorners(.card)
                                    .fill(browsing ? Trek.foreground.opacity(0.09) : .clear)
                            }
                            .overlay {
                                if browsing {
                                    SoftCorners(.card)
                                        .strokeBorder(Trek.foreground.opacity(0.12), lineWidth: 0.75)
                                }
                            }
                            .overlay(alignment: .bottomTrailing) {
                                // The thread's own agent, wherever the rail is.
                                if a.key == agentKey {
                                    Image(systemName: "checkmark.circle.fill")
                                        .font(.system(size: 13, weight: .semibold))
                                        .symbolRenderingMode(.palette)
                                        .foregroundStyle(Trek.background, Trek.foreground)
                                        .offset(x: 2, y: 2)
                                } else if plusFor(a.key) != nil {
                                    // The tile doesn't grow with the text, so nor does what's on it.
                                    PlusMark().dynamicTypeSize(...DynamicTypeSize.large).offset(x: 5, y: 3)
                                }
                            }
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(plusFor(a.key) == nil ? a.name : "\(a.name). Trek Plus")
                    .accessibilityAddTraits(browsing ? .isSelected : [])
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 4)
        }
        .frame(width: 74)
    }

    private var modelList: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 2) {
                if let shown {
                    HStack(spacing: 8) {
                        Text(shown.name)
                            .font(.ui(.footnote).weight(.semibold))
                            .foregroundStyle(Trek.muted)
                        if plusFor(shown.key) != nil { PlusMark() }
                    }
                        .padding(.horizontal, 12)
                        .padding(.bottom, 6)
                    if accounts.count > 1 {
                        accountMenu(shown)
                            .padding(.horizontal, 2)
                            .padding(.bottom, 8)
                    }
                    if PhoneAgents.isChatGPT(shown.key) {
                        ChatGPTPlanRow(compact: true, agent: shown.key, naming: false)
                            .padding(.horizontal, 12)
                            .padding(.bottom, 8)
                    }
                    if shown.models.isEmpty {
                        Text("No models on offer.").font(.ui(.subheadline)).foregroundStyle(Trek.muted).padding(12)
                    }
                    if shown.models.count > Self.searchFrom {
                        HStack(spacing: 6) {
                            Image(systemName: "magnifyingglass").foregroundStyle(Trek.muted)
                            TextField("Search \(shown.models.count) models", text: $query)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                                .accessibilityIdentifier("model-search")
                        }
                        .font(.ui(.subheadline))
                        .padding(.horizontal, 10)
                        .padding(.vertical, 8)
                        .background(Trek.foreground.opacity(0.06), in: RoundedRectangle(cornerRadius: Trek.corner(.control), style: .continuous))
                        .padding(.horizontal, 2)
                        .padding(.bottom, 4)
                    }
                    // A search only narrows a list that shows its field.
                    ForEach(Self.filter(shown.models, shown.models.count > Self.searchFrom ? query : "")) { m in
                        modelRow(m, of: shown)
                    }
                    if plusFor(shown.key) == nil, !offers.isEmpty { offered }
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 4)
        }
        .id(shown?.key)
        .transition(.opacity)
        // Another provider's list (picked in the rail, or the thread's agent changed): its own search.
        .onChange(of: shown?.key) { query = "" }
    }

    /// Which account of the service: a thread on it moves to the one picked, on the same model.
    private func accountMenu(_ shown: AgentOption) -> some View {
        let out = PhoneAccountBook.shared.out
        return Menu {
            Picker("Account", selection: Binding(get: { shown.key }, set: { pick(account: $0) })) {
                ForEach(accounts) { a in
                    Text(out.contains(a.key) ? "\(a.account ?? a.name) · Limit reached" : a.account ?? a.name).tag(a.key)
                }
            }
        } label: {
            HStack(spacing: 8) {
                Image(symbol: TrekSymbol.agents).foregroundStyle(Trek.muted)
                VStack(alignment: .leading, spacing: 1) {
                    Text(shown.account ?? shown.name).lineLimit(1).truncationMode(.middle)
                    if out.contains(shown.key) { Text("Limit reached").font(.ui(.footnote)).foregroundStyle(Trek.caution) }
                }
                Spacer(minLength: 4)
                Image(systemName: "chevron.up.chevron.down").font(.system(size: 11, weight: .semibold)).foregroundStyle(Trek.muted)
            }
            .font(.ui(.subheadline).weight(.medium))
            .foregroundStyle(Trek.foreground)
            .padding(.horizontal, 10)
            .padding(.vertical, 9)
            .background(Trek.foreground.opacity(0.06), in: RoundedRectangle(cornerRadius: Trek.corner(.control), style: .continuous))
            .contentShape(Rectangle())
        }
        .accessibilityLabel("Account: \(shown.account ?? shown.name)\(out.contains(shown.key) ? ", limit reached" : "")")
        .accessibilityIdentifier("model-account")
    }

    private func pick(account key: String) {
        let onIt = accounts.contains { $0.key == agentKey }
        rail = key
        guard onIt, key != agentKey, plusFor(key) == nil, let a = agents.first(where: { $0.key == key }),
              let m = a.models.first(where: { $0.id == current?.id }) ?? ModelNaming.defaultModel(a) else { return }
        pickModel(key, m.id)
    }

    /// What Plus adds here, each opening the paywall at it.
    private var offered: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 8) {
                Text("More to run on").font(.ui(.footnote).weight(.semibold)).foregroundStyle(Trek.muted)
                PlusMark()
            }
            .padding(.horizontal, 12)
            .padding(.top, 14)
            .padding(.bottom, 4)
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isHeader)
            ForEach(offers) { o in
                Button { model.askForPlus(o.feature) } label: {
                    HStack(spacing: 10) {
                        Group {
                            if let machine = o.machine {
                                MachineMark(kind: machine, size: 15)
                            } else {
                                Image(symbol: o.symbol).font(.system(size: 15, weight: .medium)).foregroundStyle(Trek.muted)
                            }
                        }
                        .frame(width: 22)
                        .accessibilityHidden(true)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(o.name).font(.ui(.subheadline).weight(.medium)).foregroundStyle(Trek.foreground)
                            Text(o.words).font(.ui(.footnote)).foregroundStyle(Trek.muted)
                        }
                        .multilineTextAlignment(.leading)
                        Spacer(minLength: 0)
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 9)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("\(o.name). \(o.words). Trek Plus")
                .accessibilityIdentifier("plus-offer-\(o.id)")
            }
        }
    }

    /// The models whose name or id has every word of `query`.
    static func filter(_ models: [ModelOption], _ query: String) -> [ModelOption] {
        let words = query.lowercased().split(whereSeparator: \.isWhitespace)
        guard !words.isEmpty else { return models }
        return models.filter { m in
            let hay = (m.label + " " + m.id).lowercased()
            return words.allSatisfy { hay.contains($0) }
        }
    }

    private func modelRow(_ m: ModelOption, of a: AgentOption) -> some View {
        let selected = a.key == agentKey && current.map { ModelNaming.same($0.id, m.id) } == true
        let isDefault = ModelNaming.defaultModel(a)?.id == m.id
        return Button {
            // Without Plus: the paywall over the picker, and what was picked stays.
            if let feature = plusFor(a.key) { model.askForPlus(feature) } else { pickModel(a.key, m.id) }
        } label: {
            HStack(spacing: 10) {
                BesideOrOver(spacing: 6) {
                    Text(m.label).font(.ui(.body).weight(selected ? .semibold : .regular)).foregroundStyle(Trek.foreground)
                    if isDefault {
                        Text("Default")
                            .font(.ui(.footnote).weight(.semibold))
                            .foregroundStyle(Trek.muted)
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(Trek.foreground.opacity(0.06), in: Capsule())
                    }
                }
                Spacer(minLength: 6)
                if selected {
                    Image(systemName: "checkmark").font(.system(size: 15, weight: .semibold)).foregroundStyle(Trek.foreground)
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 14)
            .background {
                if selected {
                    SoftCorners(.card).fill(Trek.foreground.opacity(0.06))
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    /// Only for a model that has it, as the Mac's model menu has it over Effort.
    private var fastRow: some View {
        Toggle(isOn: Binding(get: { fast }, set: { pickFast?($0) })) {
            HStack(spacing: 8) {
                Image(symbol: TrekSymbol.fast).font(.system(size: 14, weight: .medium)).foregroundStyle(Trek.muted)
                    .accessibilityHidden(true)
                Text("Fast").font(.ui(.subheadline).weight(.semibold))
            }
        }
        .tint(Trek.done)
        .padding(.horizontal, 20)
        .padding(.vertical, 8)
        .frame(minHeight: 48)
        .overlay(alignment: .top) { Rectangle().fill(Trek.border).frame(height: 0.5) }
        .sensoryFeedback(.selection, trigger: fast)
    }

    private var effortSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Effort").font(.ui(.subheadline).weight(.semibold))
                Spacer()
                HStack(spacing: 4) {
                    Text("Faster").fixedSize()
                    Image(systemName: "arrow.left.and.right").font(.system(size: 9, weight: .semibold))
                    Text("Smarter").fixedSize()
                }
                .dynamicTypeSize(...DynamicTypeSize.xxLarge)
                .font(.ui(.footnote))
                .foregroundStyle(Trek.muted)
            }
            EffortPicker(efforts: currentEfforts, selection: effort, pick: pickEffort)
        }
        .padding(.horizontal, 20)
        .padding(.top, 14)
        .padding(.bottom, 18)
        .overlay(alignment: .top) { Rectangle().fill(Trek.border).frame(height: 0.5) }
    }
}

/// A service in the picker's rail: one logo, whichever of its accounts are on this phone. A
/// computer names no accounts, so there each agent is its own.
struct AgentGroup: Identifiable {
    var id: String
    var agents: [AgentOption]

    static func of(_ agents: [AgentOption]) -> [AgentGroup] {
        var out: [AgentGroup] = []
        for a in agents {
            let id = a.account == nil ? a.key : AccountKey.base(a.key)
            if let i = out.firstIndex(where: { $0.id == id }) { out[i].agents.append(a) } else { out.append(AgentGroup(id: id, agents: [a])) }
        }
        return out
    }
}

/// Something Plus adds to what a thread can run on, shown where that's chosen.
struct PlusOffer: Identifiable {
    var id: String
    var name: String
    var words: String
    var symbol = ""
    /// A paired computer: its mark instead of a symbol.
    var machine: MachineKind? = nil
    var feature: PlusFeature
}

extension AppModel {
    /// Without Plus, what it adds to the picker of a thread on this phone (nothing on a computer's,
    /// whose agents are all there): the other models and, for a new thread, the computers paired.
    func plusOffers(on link: HostLink?, starting: Bool) -> [PlusOffer] {
        guard link?.isPhone == true else { return [] }
        var offers: [PlusOffer] = []
        if !allows(.deviceModels) {
            offers.append(PlusOffer(id: "providers", name: "Claude, GPT, Gemini and more", words: "With your own plan or API key",
                                    symbol: TrekSymbol.key, feature: .deviceModels))
            offers.append(PlusOffer(id: "local", name: "Models from Hugging Face", words: "They run on this \(ThisDevice.noun), offline",
                                    symbol: "arrow.down.circle", feature: .deviceModels))
        }
        if starting, !allows(.newThreads) {
            for l in links where !l.isPhone {
                let agents = l.agents.prefix(2).map(\.name)
                offers.append(PlusOffer(id: l.id, name: l.name, words: agents.isEmpty ? "The agents on it" : "\(agents.joined(separator: ", ")) and what else is on it",
                                        machine: l.kind, feature: .newThreads))
            }
        }
        return offers
    }
}

/// Efforts side by side, lowest first, each with a little meter that fills as effort rises; the
/// current one lifted on a glass-like plate that glides to the next.
struct EffortPicker: View {
    var efforts: [String]
    var selection: String?
    var pick: (String) -> Void
    @Namespace private var plate

    var body: some View {
        HStack(spacing: 2) {
            ForEach(Array(efforts.enumerated()), id: \.element) { i, e in
                let on = e == selection
                Button {
                    withAnimation(.snappy(duration: 0.25)) { pick(e) }
                } label: {
                    VStack(spacing: 5) {
                        Meter(level: i + 1, of: efforts.count, on: on)
                        Text(Effort.label(e))
                            .font(.ui(.footnote).weight(on ? .semibold : .medium))
                            .foregroundStyle(on ? Trek.foreground : Trek.muted)
                            .lineLimit(1)
                            .minimumScaleFactor(0.8)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 9)
                    .background {
                        if on {
                            RoundedRectangle(cornerRadius: max(Trek.corner(.card) - 3, 0), style: .continuous)
                                .fill(Trek.elevated)
                                .shadow(color: .black.opacity(0.12), radius: 6, y: 2)
                                .overlay(RoundedRectangle(cornerRadius: max(Trek.corner(.card) - 3, 0), style: .continuous).strokeBorder(Trek.foreground.opacity(0.1), lineWidth: 0.75))
                                .matchedGeometryEffect(id: "plate", in: plate)
                        }
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Effort \(Effort.label(e))")
                .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
        .padding(3)
        .background(Trek.foreground.opacity(0.06), in: RoundedRectangle(cornerRadius: Trek.corner(.card), style: .continuous))
        // Five across the sheet: bigger than this, each is a letter or two. VoiceOver says them whole.
        .dynamicTypeSize(...DynamicTypeSize.xLarge)
    }

    private struct Meter: View {
        var level: Int
        var of: Int
        var on: Bool

        var body: some View {
            HStack(alignment: .bottom, spacing: 2) {
                ForEach(0..<of, id: \.self) { i in
                    RoundedRectangle(cornerRadius: 1)
                        .fill(i < level ? (on ? Trek.foreground : Trek.muted.opacity(0.8)) : Trek.muted.opacity(0.22))
                        .frame(width: 3, height: 4 + CGFloat(i) * 2)
                }
            }
            .frame(height: 4 + CGFloat(max(of - 1, 0)) * 2)
            .accessibilityHidden(true)
        }
    }
}
