import SwiftUI

/// Settings › This iPhone › Models from Hugging Face: the recommended models that run in the app,
/// by what they're good for, the ones the user added, and a search of Hugging Face for more. Each
/// says its size, whether it fits this device and its licence; one too big can't be downloaded.
struct LocalModelsView: View {
    @Environment(AppModel.self) private var model
    @State private var confirmDelete: LocalModel?
    @State private var query = Launch.hubQuery ?? ""
    @State private var found: [LocalModel]?
    @State private var searching = false
    @State private var searchFailed: String?
    /// The sizes of what was found, read as each row comes up; 0: it couldn't be read.
    @State private var hubSizes: [String: Int64] = [:]
    @State private var connected = PhoneAccount.of(HuggingFace.id).contains { !$0.ended }
    private var store: LocalModelStore { .shared }
    private let budget = LocalModels.memoryBudget
    /// Hugging Face's own page, opened from a model that needs an account.
    @State private var connecting: PhoneProviderInfo?

    private var isSearch: Bool { !query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    var body: some View {
        CardList {
            if !model.allows(.deviceModels) {
                Section { PlusRow(feature: .deviceModels, words: "Downloading a model comes with Trek Plus") }
            }
            if isSearch { results } else { recommended }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(PageGround(color: Trek.grouped))
        .navigationTitle("Models from Hugging Face")
        .navigationBarTitleDisplayMode(.inline)
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: "Find more models")
        .textInputAutocapitalization(.never)
        .autocorrectionDisabled()
        .task(id: query) { await search() }
        .onAppear {
            store.refresh()
            connected = PhoneAccount.of(HuggingFace.id).contains { !$0.ended }
        }
        .onReceive(NotificationCenter.default.publisher(for: PhoneKeys.changed)) { _ in connected = PhoneAccount.of(HuggingFace.id).contains { !$0.ended } }
        .navigationDestination(item: $connecting) { ServiceView(provider: $0) }
        .confirmationDialog(confirmDelete.map { "Delete \($0.name)?" } ?? "", isPresented: Binding(get: { confirmDelete != nil }, set: { if !$0 { confirmDelete = nil } }), titleVisibility: .visible) {
            if let m = confirmDelete {
                Button("Delete \(LocalModels.size(store.sizes[m.id] ?? m.bytes))", role: .destructive) { store.delete(m) }
            }
        } message: {
            Text("Threads that used it stay. Download it again to use it again.")
        }
    }

    @ViewBuilder private var recommended: some View {
        // Downloaded or on the way from a search.
        let added = LocalModels.added.filter { !LocalModels.isRecommended($0) }
        if !added.isEmpty {
            Section("Added by you") { ForEach(added) { row($0) } }
        }
        ForEach(LocalModel.Use.allCases, id: \.self) { use in
            Section {
                ForEach(LocalModels.catalogue.filter { $0.use == use }) { m in
                    row(m)
                }
            } header: {
                Text(use.title)
            }
        }

        Section {
            LabeledContent("Memory", value: "\(LocalModels.deviceMemory) · up to \(LocalModels.memory(budget)) for a model")
            LabeledContent("Downloaded", value: store.totalSize > 0 ? LocalModels.size(store.totalSize) : "None")
            LabeledContent("Free storage", value: LocalModels.size(store.freeSpace))
            Toggle("Download over cellular", isOn: Binding(get: { store.allowCellular }, set: { store.allowCellular = $0 }))
                .accessibilityIdentifier("cellular")
        } header: {
            Text("This \(ThisDevice.noun)")
        } footer: {
            Text((store.allowCellular
                 ? "Downloads use cellular data when there's no Wi-Fi. Models are large."
                 : "Downloads wait for Wi-Fi. Models stay out of iCloud Backup; you can download one again any time.")
                 + "\n\nFrom Hugging Face (huggingface.co), each at a fixed version and under its own licence. They run with MLX on this \(ThisDevice.noun)'s GPU, and the conversation stays on it.")
                .font(.ui(.footnote))
        }
    }

    // MARK: Search

    @ViewBuilder private var results: some View {
        Section {
            if let searchFailed {
                Label(searchFailed, systemImage: "wifi.exclamationmark").foregroundStyle(Trek.muted)
                Button("Try again") { Task { await search(now: true) } }
            } else if let found {
                let fitting = found.filter { LocalModels.fits(sized($0), budget: budget) }
                let large = found.filter { !LocalModels.fits(sized($0), budget: budget) }
                if fitting.isEmpty {
                    Text(large.isEmpty ? "No model that runs in Trek goes by that name. Try part of it, like “qwen” or “gemma”."
                         : "None by that name fits this \(ThisDevice.noun).")
                        .foregroundStyle(Trek.muted)
                        .accessibilityIdentifier("hub-nothing")
                }
                ForEach(fitting) { hit($0) }
                if !large.isEmpty {
                    DisclosureGroup("\(large.count) too big for this \(ThisDevice.noun)") { ForEach(large) { hit($0) } }
                        .foregroundStyle(Trek.muted)
                        .accessibilityIdentifier("hub-large")
                }
            } else {
                HStack(spacing: 10) {
                    ProgressView()
                    Text("Searching Hugging Face…").foregroundStyle(Trek.muted)
                }
            }
        } header: {
            if searching, found != nil { Text("Searching…") } else if let found, !found.isEmpty { Text("On Hugging Face") }
        } footer: {
            if let found, !found.isEmpty {
                Text("From people and companies on Hugging Face, most downloaded first. Trek hasn't tried these, unlike the recommended ones.")
                    .font(.ui(.footnote))
            }
        }
    }

    private func hit(_ m: LocalModel) -> some View {
        row(sized(m))
            .task {
                guard !LocalModels.isRecommended(m), hubSizes[m.id] == nil else { return }
                let size = await HubSearch.size(m)
                if !Task.isCancelled { hubSizes[m.id] = size ?? 0 }
            }
    }

    /// With the size read for it: the one it was added at, the recommended one's, the Hub's, else
    /// what the search made of it.
    private func sized(_ m: LocalModel) -> LocalModel {
        if let known = LocalModels.entry(m.id) { return known }
        var m = m
        if let read = hubSizes[m.id], read > 0 { m.bytes = read }
        return m
    }

    private func search(now: Bool = false) async {
        guard isSearch else {
            found = nil
            searchFailed = nil
            return
        }
        // Typing: one search for where it pauses.
        if !now { try? await Task.sleep(for: .milliseconds(350)) }
        guard !Task.isCancelled else { return }
        searching = true
        defer { searching = false }
        do {
            let models = try await HubSearch.search(query)
            guard !Task.isCancelled else { return }
            found = models
            searchFailed = nil
        } catch is CancellationError {
            // Another search took its place.
        } catch {
            guard !Task.isCancelled else { return }
            searchFailed = error.localizedDescription
        }
    }

    /// What a model not downloaded yet says at its row's end.
    nonisolated enum Offer: Equatable {
        case get, tooBig
        /// Its owner asks who downloads it, and no account is connected: its row says what to do.
        case gated
        /// Its exact size is being read: a download is measured against it.
        case reading
        /// Its size couldn't be read, so whether it fits can't be said.
        case unknown

        /// `read`: the size the Hub gave for it, 0 when it couldn't be; nil before it's asked.
        init(_ m: LocalModel, known: Bool, read: Int64?, connected: Bool, budget: Int64) {
            if !LocalModels.fits(m, budget: budget) {
                // Said at once, and before any account is asked for: nothing makes it fit.
                self = .tooBig
            } else if m.bytes == 0 || (!known && read == nil) {
                self = read == nil ? .reading : .unknown
            } else {
                self = m.gated && !connected ? .gated : .get
            }
        }
    }

    /// Reading the size still, or it couldn't be.
    private func size(_ m: LocalModel) -> String {
        if m.bytes > 0 { return LocalModels.size(m.bytes) }
        return hubSizes[m.id] == 0 ? "Size unknown" : "…"
    }

    /// A model whose owner asks who downloads it: what to do about that.
    @ViewBuilder private func gate(_ m: LocalModel) -> some View {
        Text(connected ? "Its owner asks you to agree to its terms first." : "Its owner asks who downloads it. Connect your Hugging Face account, then agree to its terms.")
            .font(.ui(.footnote)).foregroundStyle(Trek.muted)
            .fixedSize(horizontal: false, vertical: true)
        BesideOrOver(spacing: 16) {
            if !connected, let hub = PhoneCatalog.provider(HuggingFace.id) {
                Button("Connect account") { connecting = hub }
                    .accessibilityIdentifier("connect-hub")
            }
            Link("Open its page", destination: m.page)
        }
        .font(.ui(.footnote).weight(.semibold))
        .buttonStyle(.borderless)
    }

    private func row(_ m: LocalModel) -> some View {
        let fits = LocalModels.fits(m, budget: budget)
        let state = store.state(m)
        return VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(m.name).font(.ui(.headline))
                    .foregroundStyle(fits ? Trek.foreground : Trek.muted)
                Spacer(minLength: 6)
                trailing(m, state: state)
            }
            Text(m.blurb).font(.ui(.subheadline)).foregroundStyle(Trek.muted)
            // One line, or one under another where large text needs the room: never a word in two.
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 6) { facts(m, state) }
                VStack(alignment: .leading, spacing: 6) { facts(m, state) }
            }
            .font(.ui(.footnote))
            .foregroundStyle(Trek.muted)
            if !fits {
                Text("Needs \(LocalModels.memory(m.memoryNeeded)) of memory. This \(ThisDevice.noun) gives an app up to \(LocalModels.memory(budget)).")
                    .font(.ui(.footnote)).foregroundStyle(Trek.muted)
            }
            if m.gated, fits, state != .ready, !state.isActive { gate(m) }
            switch state {
            case .downloading(let done, let total):
                ProgressView(value: Double(done), total: Double(max(total, 1))) {
                    EmptyView()
                } currentValueLabel: {
                    Text("\(LocalModels.size(done)) of \(LocalModels.size(total))").font(.ui(.footnote)).monospacedDigit()
                }
                .tint(Trek.working)
            case .waiting:
                Label(store.allowCellular ? "Waiting for a connection" : "Waiting for Wi-Fi", systemImage: "wifi")
                    .font(.ui(.footnote)).foregroundStyle(Trek.muted)
            case .failed(let why):
                Label(why, symbol: TrekSymbol.warning)
                    .font(.ui(.footnote)).foregroundStyle(Trek.failed)
            default:
                EmptyView()
            }
            if let url = URL(string: m.licenseURL) {
                Link(destination: url) {
                    Text("\(m.license) · \(m.id)").font(.ui(.footnote)).foregroundStyle(Trek.muted).lineLimit(1).truncationMode(.middle)
                }
            }
        }
        .padding(.vertical, 4)
        .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("local-\(m.id)")
    }

    @ViewBuilder private func trailing(_ m: LocalModel, state: LocalModelStore.State) -> some View {
        switch state {
        case .ready:
            Menu {
                Button("Delete", systemImage: "trash", role: .destructive) { confirmDelete = m }
            } label: {
                HStack(spacing: 4) {
                    Image(symbol: TrekSymbol.done).foregroundStyle(Trek.done)
                    Text(LocalModels.size(store.sizes[m.id] ?? m.bytes)).font(.ui(.footnote)).foregroundStyle(Trek.muted)
                }
            }
            .accessibilityLabel("Downloaded. Delete \(m.name)")
        case .downloading, .waiting:
            Button {
                store.cancel(m)
            } label: {
                Image(systemName: "xmark.circle.fill").font(.system(size: 20)).foregroundStyle(Trek.muted)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Stop downloading \(m.name)")
        case .idle, .failed:
            switch Offer(m, known: LocalModels.entry(m.id) != nil, read: hubSizes[m.id], connected: connected, budget: budget) {
            case .reading:
                ProgressView().controlSize(.small)
            case .gated, .unknown:
                EmptyView()
            case .tooBig:
                Text("Too big for this \(ThisDevice.noun)")
                    .font(.ui(.footnote).weight(.semibold)).foregroundStyle(Trek.muted)
                    .multilineTextAlignment(.trailing)
                    .accessibilityIdentifier("too-big")
            case .get:
                Button {
                    // Browsing is free; downloading is Plus.
                    guard model.allows(.deviceModels) else { return model.askForPlus(.deviceModels) }
                    store.download(m)
                } label: {
                    Text(state == .idle ? "Get" : "Retry")
                        .font(.ui(.subheadline).weight(.semibold))
                }
                .buttonStyle(.bordered)
                .buttonBorderShape(.capsule)
                .controlSize(.small)
                .accessibilityLabel("Download \(m.name), \(LocalModels.size(m.bytes))")
            }
        }
    }

    @ViewBuilder private func facts(_ m: LocalModel, _ state: LocalModelStore.State) -> some View {
        // Once it's here, what it takes is said beside the tick.
        if state != .ready { Text(size(m)) }
        if m.tools { badge("Tools", TrekSymbol.tool) }
        if m.vision { badge("Pictures", "photo") }
        if m.thinking { badge("Thinks", TrekSymbol.thought) }
    }

    private func badge(_ text: String, _ symbol: String) -> some View {
        // Not a Label: a list gives a label's icon a column of its own.
        HStack(spacing: 4) {
            Image(symbol: symbol).accessibilityHidden(true)
            Text(text)
        }
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(Trek.foreground.opacity(0.06), in: Capsule())
    }
}
