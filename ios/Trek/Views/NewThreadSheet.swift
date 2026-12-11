import SwiftUI

/// What the new-thread sheet starts with: the agent, model and effort the machine's own "New
/// thread" would (its settings' defaults, which it sends), as far as it offers them; else its
/// first agent, with that agent's own default model. The sheet used to start on whichever agent
/// the machine listed first.
enum NewThreadStart {
    struct Choice: Equatable {
        var agent: String?
        /// Nil: the agent's own default.
        var model: String?
        /// Nil: the machine's default for the model.
        var effort: String?
    }

    static func choice(agents: [AgentOption], settings: MacSettings?) -> Choice {
        guard let settings, let agent = agents.first(where: { $0.key == settings.defaultAgent }) else {
            return Choice(agent: agents.first?.key)
        }
        // A default the agent no longer offers falls back to the agent's own.
        let model = settings.defaultModel.flatMap { id in agent.models.first { ModelNaming.same(id, $0.id) } }
        let efforts = (model ?? ModelNaming.defaultModel(agent))?.efforts ?? []
        return Choice(agent: agent.key, model: model?.id, effort: efforts.contains(settings.defaultEffort) ? settings.defaultEffort : nil)
    }
}

/// "What are we building?": pick a project, an agent and model, worktree or local; then describe it.
struct NewThreadSheet: View {
    @Environment(\.dynamicTypeSize) private var typeSize
    var opened: (String) -> Void
    /// The machine the thread starts on (the picked one when not handed in, e.g. by `/new`).
    @State private var machine: HostLink?
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var text = ""
    @State private var projectID: String?
    @State private var agentKey: String?
    @State private var modelID: String?
    @State private var worktree = true
    @State private var effort: String?
    @State private var access: Access?
    @State private var plan = false
    /// A study session of this kind instead of a thread in a project (the Mac's Study screen).
    @State private var study: StudyKind?
    @State private var photos: [PickedPhoto] = []
    /// Videos and files to start it with (`uploads`).
    @State private var files: [PickedFile] = []
    @State private var sending = false
    /// Its files are going up: it starts once they're in.
    @State private var uploading = false
    @State private var choosingModel = false
    /// The agent or model was picked here: the machine's defaults no longer replace it.
    @State private var pickedModel = false
    @FocusState private var focused: Bool

    /// `project` and `prompt` start it filled in (`/new` sent from a thread: its project, and what
    /// was typed after the command); `study` starts it as a session of that kind (the Study page).
    init(project: String? = nil, prompt: String = "", on machine: HostLink? = nil, study: StudyKind? = nil,
         opened: @escaping (String) -> Void) {
        self.opened = opened
        _machine = State(initialValue: machine)
        _study = State(initialValue: study)
        _projectID = State(initialValue: project.flatMap { $0.isEmpty ? nil : $0 })
        _text = State(initialValue: prompt)
    }

    private var link: HostLink? { machine ?? model.selected }
    /// This machine's projects (their qualified ids, as the shared list carries them).
    private var linkProjects: [ProjectSummary] {
        guard let link else { return [] }
        return model.projects.filter { link.owns($0.id) }
    }
    private var agents: [AgentOption] { link?.agents ?? [] }
    /// "No project" on this machine: its prefix with nothing after it, which routes the request
    /// to it and reaches it as `""` (a thread of no project, as the Mac's "No project" starts).
    private var noProjectID: String? { link?.qualified("") }
    private var isNoProject: Bool { projectID != nil && projectID == noProjectID }
    private var project: ProjectSummary? {
        isNoProject ? nil : linkProjects.first { $0.id == projectID } ?? linkProjects.first
    }
    private var agent: AgentOption? { agents.first { $0.key == agentKey } ?? agents.first }
    private var modelLabel: String {
        ModelNaming.current(modelID, agent: agent)?.label ?? agent?.name ?? "Agent"
    }

    /// Starting a thread from the phone is Trek Plus: without it, the paywall stands where the
    /// composer would (every way in, `/new` and Study included, comes here).
    var body: some View {
        if model.allows(.newThreads) {
            composer
        } else {
            PaywallView(feature: .newThreads)
                // `/new`'s prompt is kept as the composer would keep it, for when Plus is there.
                .onAppear { if !text.isEmpty { model.drafts.set(DraftBook.newThread, text) } }
        }
    }

    private var composer: some View {
        NavigationStack {
            VStack(spacing: 0) {
                Spacer()
                VStack(spacing: 16) {
                    Image("TrekMark")
                        .resizable()
                        .scaledToFit()
                        .frame(width: 50, height: 50)
                        .shadow(color: Color(hex: 0xFF7A3D).opacity(0.45), radius: 18)
                        .accessibilityHidden(true)
                    Text(study == nil ? "What are we building?" : "What are we studying?")
                        .font(.ui(size: 28, weight: .semibold))
                        .tracking(-0.5)
                        .contentTransition(.opacity)
                    if let study, let link {
                        Text("\(study.blurb). The tutor asks on cards you answer here; it runs on \(link.name).")
                            .font(.ui(.subheadline)).foregroundStyle(Trek.muted)
                            .multilineTextAlignment(.center)
                            .padding(.horizontal, 24)
                    } else if let host = link.map({ $0.isPhone ? "this \(ThisDevice.noun)" : $0.name }) {
                        Text("Runs on \(host)").font(.ui(.subheadline)).foregroundStyle(Trek.muted)
                            .multilineTextAlignment(.center)
                            .minimumScaleFactor(0.7)
                    }
                    if needsModel {
                        // This phone has no model yet: setting one up is the way to start.
                        NavigationLink {
                            PhoneModelsView()
                        } label: {
                            Label("Set up a model on this \(ThisDevice.noun)", systemImage: "key")
                                .font(.ui(.subheadline).weight(.semibold))
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(Trek.ember)
                    } else if let why = cantStart {
                        Label(why, systemImage: study != nil && link?.serves(.study) == false ? "arrow.down.circle" : "wifi.exclamationmark")
                            .font(.ui(.footnote))
                            .foregroundStyle(Trek.caution)
                            .multilineTextAlignment(.center)
                            .padding(.horizontal, 24)
                    }
                }
                Spacer()
                card
                    .padding(.horizontal, 14)
                    .padding(.bottom, 10)
            }
            .background(alignment: .top) {
                RidgeBackdrop(height: 520, surface: .newThread)
            }
            .navigationTitle(study == nil ? "New thread" : "Study")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button { dismiss() } label: { Image(systemName: "xmark") }
                        .accessibilityLabel("Close")
                }
            }
        }
        .asksBeforeSharing()
        .onAppear {
            // The machine it opened on stays its machine: a connection changing under it (a Mac
            // dropping off, so the selection falls to this phone) mustn't move it.
            if machine == nil { machine = model.selected }
            projectID = linkProjects.contains(where: { $0.id == projectID }) || isNoProject
                ? projectID : linkProjects.first?.id ?? noProjectID
            startFromDefaults()
            // What was typed here last time and never sent (`/new`'s own prompt comes first).
            if text.isEmpty { text = model.drafts.text(DraftBook.newThread) ?? "" } else { model.drafts.set(DraftBook.newThread, text) }
            // Screenshots of the picker from here (`-TrekSheet new-model`), as `model` opens a thread's.
            if Launch.sheet == "new-model" {
                choosingModel = true
            } else {
                focused = true
            }
        }
        // The machine's settings came in while the sheet was up (it had only just connected).
        .onChange(of: link?.macSettings) { startFromDefaults() }
        .onChange(of: link?.agents) { startFromDefaults() }
        .onChange(of: text) { model.drafts.set(DraftBook.newThread, text) }
    }

    /// The machine's default agent, model and effort, unless one was picked here.
    private func startFromDefaults() {
        guard !pickedModel else { return }
        let start = NewThreadStart.choice(agents: agents, settings: link?.macSettings)
        agentKey = start.agent
        modelID = start.model
        effort = start.effort
    }

    private var card: some View {
        VStack(alignment: .leading, spacing: 12) {
            if !photos.isEmpty || !files.isEmpty { AttachmentStrip(photos: $photos, files: $files, locked: uploading) }
            TextField(study?.placeholder ?? (typeSize.isAccessibilitySize ? "The task" : "Describe the task"), text: $text, axis: .vertical)
                .lineLimit(2...8)
                .font(.ui(size: 17, relativeTo: .body))
                .focused($focused)
                .disabled(uploading)
                .opacity(uploading ? 0.6 : 1)
                .padding(.horizontal, 6)
                .padding(.top, 6)
            HStack(spacing: 8) {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        photoChip
                        if model.links.count > 1 { machineChip }
                        if link?.isPhone == true {
                            // Threads on this phone have no folder, tools or plan mode of their own.
                            agentChip
                        } else if study != nil {
                            // A session works in the learner's study folder: no project, access,
                            // plan or worktree to pick, as on the Mac's Study screen.
                            studyChip
                            agentChip
                        } else {
                            studyChip
                            projectChip
                            agentChip
                            accessChip
                            planChip
                            if !isNoProject, project?.isRepo ?? true { worktreeChip }
                        }
                    }
                }
                .mask(LinearGradient(stops: [.init(color: .black, location: 0), .init(color: .black, location: 0.88),
                                             .init(color: .clear, location: 1)], startPoint: .leading, endPoint: .trailing))
                Button(action: start) {
                    Group {
                        if uploading {
                            ProgressView().tint(Trek.onEmber).controlSize(.small)
                        } else {
                            Image(systemName: "arrow.up").font(.system(size: 16, weight: .bold))
                        }
                    }
                    .foregroundStyle(Trek.onEmber)
                    .frame(width: 36, height: 36)
                    .background(Circle().fill(empty || cantStart != nil ? Trek.muted.opacity(0.35) : Trek.ember))
                }
                .buttonStyle(.pressRound)
                .disabled(empty || sending || cantStart != nil)
                .accessibilityLabel(uploading ? "Sending its files" : "Start thread")
                // Felt as it goes, as a message sent in a thread is.
                .sensoryFeedback(.impact(weight: .light), trigger: sending) { _, now in now }
            }
        }
        .padding(12)
        .glassEffect(.regular, in: RoundedRectangle(cornerRadius: 26, style: .continuous))
    }

    /// Photos, and (from a Mac that takes them) videos and files.
    private var photoChip: some View {
        AttachPicker(photos: $photos, files: $files, uploads: link?.serves(.uploads) == true) {
            chip { Image(systemName: link?.serves(.uploads) == true ? "paperclip" : "photo.on.rectangle").font(.system(size: 14, weight: .medium)) }
        }
        .buttonStyle(.press)
        .disabled(uploading)
    }

    private var accessChip: some View {
        Menu {
            Picker("Access", selection: Binding(get: { access }, set: { access = $0 })) {
                Text("Default").tag(Access?.none)
                ForEach(Access.allCases.filter { $0 != .fullAccess || link?.fullAccessAllowed == true }) { level in
                    Label(level.label, systemImage: level.icon).tag(Optional(level))
                }
            }
        } label: {
            chip {
                Image(systemName: (access ?? .autoAcceptEdits).icon).font(.system(size: 13, weight: .medium))
                    .foregroundStyle(access?.tint ?? Trek.muted)
                Text(access?.label ?? "Access")
            }
        }
    }

    /// Study: off (an ordinary thread), or the kind of session it starts.
    private var studyChip: some View {
        Menu {
            Picker("Study", selection: Binding(get: { study }, set: { kind in
                withAnimation(.snappy(duration: 0.2)) { study = kind }
            })) {
                Label("Off", systemImage: "hammer").tag(StudyKind?.none)
                ForEach(StudyKind.allCases) { kind in
                    Label(kind.label, symbol: kind.symbol).tag(Optional(kind))
                }
            }
        } label: {
            chip(selected: study != nil) {
                Image(symbol: study?.symbol ?? StudySessions.symbol).font(.system(size: 13, weight: .medium))
                    .foregroundStyle(study != nil ? Trek.accent : Trek.muted)
                Text(study?.label ?? "Study")
            }
        }
        .accessibilityLabel(study.map { "Study: \($0.label)" } ?? "Study: off")
    }

    private var planChip: some View {
        Button { withAnimation(.snappy(duration: 0.15)) { plan.toggle() } } label: {
            chip(selected: plan) {
                Image(systemName: "checklist").font(.system(size: 13, weight: .medium))
                    .foregroundStyle(plan ? Trek.plan : Trek.muted)
                Text("Plan")
            }
        }
        .buttonStyle(.press)
        .accessibilityLabel(plan ? "Plan first: on" : "Plan first: off")
    }

    /// Why a thread can't be started yet: the machine can't be reached, or hasn't said which agents
    /// it has. Nil when it can.
    private var cantStart: String? {
        guard let link else { return "No machine is paired." }
        if needsModel { return "Set up a model first." }
        if link.connection != .connected { return "\(link.name) isn't connected. Start the thread once it is." }
        if link.agents.isEmpty { return "\(link.name) hasn't listed its agents yet." }
        if study != nil, !link.serves(.study) {
            return link.needsUpdateLine(for: "Study")
        }
        return nil
    }

    /// This phone, with no model set up on it yet.
    private var needsModel: Bool { link?.isPhone == true && link?.agents.isEmpty == true }

    private var empty: Bool { text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && photos.isEmpty && files.isEmpty }

    /// Which machine the thread runs on (several paired only).
    private var machineChip: some View {
        Menu {
            Picker("Machine", selection: Binding(get: { link?.id }, set: { id in
                machine = model.links.first { $0.id == id }
                projectID = linkProjects.first?.id ?? noProjectID
                // Another machine: its own agents, and its own defaults among them.
                pickedModel = false
                startFromDefaults()
            })) {
                ForEach(model.links) { l in
                    Text(l.isPhone ? l.name : l.kind.word.map { "\(l.name) · \($0)" } ?? l.name).tag(Optional(l.id))
                }
            }
        } label: {
            chip {
                MachineMark(kind: link?.kind ?? .unknown, size: 13)
                Text(link?.name ?? "Machine")
            }
        }
    }

    private var projectChip: some View {
        Menu {
            Picker("Project", selection: Binding(get: { isNoProject ? noProjectID : project?.id }, set: { projectID = $0 })) {
                ForEach(linkProjects) { p in
                    Text(p.name).tag(Optional(p.id))
                }
                Label("No project", systemImage: "tray").tag(noProjectID)
            }
        } label: {
            chip {
                if let p = project {
                    ProjectBadge(project: p.ref, size: 18)
                    Text(p.name)
                } else if isNoProject {
                    Image(systemName: "tray").font(.system(size: 13, weight: .medium))
                    Text("No project")
                } else {
                    Text("Project")
                }
            }
        }
    }

    /// Logo, model and effort, like the thread's chip; opens the same picker.
    private var agentChip: some View {
        Button { choosingModel = true } label: {
            chip { ModelChipLabel(agentKey: agent?.key ?? "", agentLogo: agent?.logo, model: modelLabel, effort: effort, logo: 17) }
        }
        .buttonStyle(.press)
        .accessibilityLabel("Model: \(modelLabel)")
        .sheet(isPresented: $choosingModel) {
            ModelPickerSheet(
                agents: agents,
                agentKey: agent?.key ?? "",
                modelID: modelID ?? ModelNaming.defaultModel(agent)?.id,
                effort: effort,
                efforts: { key, id in ModelNaming.current(id, agent: agents.first { $0.key == key })?.efforts ?? [] },
                pickModel: { key, id in
                    guard model.mayRun(key, on: link) else { return model.askForPlus(.deviceModels) }
                    pickedModel = true
                    agentKey = key
                    modelID = id
                },
                pickEffort: {
                    pickedModel = true
                    effort = $0
                })
                .showsPaywall()
        }
    }

    private var worktreeChip: some View {
        Button {
            withAnimation(.snappy(duration: 0.15)) { worktree.toggle() }
        } label: {
            chip {
                Image(systemName: worktree ? "arrow.triangle.branch" : "laptopcomputer")
                    .font(.system(size: 13, weight: .medium))
                Text(worktree ? "New worktree" : "Local")
            }
        }
        .buttonStyle(.press)
    }

    /// A chip on a neutral wash (the Mac's composer pills), a shade darker when `selected`.
    private func chip<Content: View>(selected: Bool = false, @ViewBuilder _ content: () -> Content) -> some View {
        HStack(spacing: 6) { content() }
            .font(.ui(.subheadline).weight(.medium))
            .foregroundStyle(Trek.foreground)
            .padding(.horizontal, 12)
            .frame(height: 36)
            .barText()
            .background(Trek.foreground.opacity(selected ? 0.12 : 0.06), in: Capsule())
    }

    private func start() {
        guard cantStart == nil, let pid = study != nil ? noProjectID : project?.id ?? (isNoProject ? noProjectID : nil), let agent
        else { return }
        // Asked before anything goes (Sharing.swift); "Not now" leaves the sheet as it is.
        let recipient: SharingRecipient = link?.isPhone == true ? .onPhone(key: agent.key, name: agent.name) : .of(agent.ref)
        guard model.mayShare(with: recipient, on: link, then: { start() }) else { return }
        let words = text.trimmingCharacters(in: .whitespacesAndNewlines)
        let images = photos.compactMap(\.upload)
        let begin = { (ids: [String], failed: ((ErrorCode) -> Void)?) in
            model.newThread(project: pid, agent: agent.key, model: modelID ?? ModelNaming.defaultModel(agent)?.id,
                            text: words.isEmpty
                                ? MessageFiles.caption(photos: images.count, videos: files.count { $0.kind == .video },
                                                       files: files.count { $0.kind == .file })
                                : words,
                            worktree: study == nil && worktree && (project?.isRepo ?? false),
                            effort: effort, access: study == nil ? access : nil, plan: plan && study == nil, images: images,
                            files: ids, study: study, failed: failed) { tid in
                // The machine has it: what was typed is the thread's first message now.
                model.drafts.clear(DraftBook.newThread)
                for f in files { f.discard() }
                dismiss()
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) { opened(tid) }
            }
        }
        sending = true
        guard !files.isEmpty else {
            begin([], nil)
            DispatchQueue.main.asyncAfter(deadline: .now() + 5) { sending = false }
            return
        }
        guard let link, link.connection == .connected else {
            sending = false
            model.show(AppModel.notConnected(link), error: true)
            return
        }
        // Videos and files go up first; the sheet stays, as it is, until the thread starts.
        uploading = true
        Task {
            do {
                let ids = try await model.upload(files, on: link) { id, f in
                    if let i = files.firstIndex(where: { $0.id == id }) { f(&files[i]) }
                }
                begin(ids) { code in
                    uploading = false
                    sending = false
                    if code == .badRequest { for i in files.indices { files[i].sent = nil } }
                }
            } catch {
                uploading = false
                sending = false
                model.show(error.localizedDescription, error: true)
            }
        }
    }
}
