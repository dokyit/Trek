import SwiftUI

/// Settings › This iPhone › Models › Local models: the catalogue of models that run in the app,
/// by what they're good for. Each says its size, the memory it needs and its licence; one too big
/// for this device says so and can't be downloaded.
struct LocalModelsView: View {
    @Environment(AppModel.self) private var model
    @State private var confirmDelete: LocalModel?
    private var store: LocalModelStore { .shared }
    private let budget = LocalModels.memoryBudget

    var body: some View {
        List {
            Section {
                LabeledContent("Memory", value: "\(LocalModels.deviceMemory) · up to \(LocalModels.memory(budget)) for a model")
                LabeledContent("Downloaded", value: store.totalSize > 0 ? LocalModels.size(store.totalSize) : "None")
                LabeledContent("Free storage", value: LocalModels.size(store.freeSpace))
                Toggle("Download over cellular", isOn: Binding(get: { store.allowCellular }, set: { store.allowCellular = $0 }))
                    .accessibilityIdentifier("cellular")
            } header: {
                Text("This \(ThisDevice.noun)")
            } footer: {
                Text(store.allowCellular
                     ? "Downloads use cellular data when there's no Wi-Fi. Models are large."
                     : "Downloads wait for Wi-Fi. Models stay out of iCloud Backup; you can download one again any time.")
                    .font(.ui(.footnote))
            }

            ForEach(LocalModel.Use.allCases, id: \.self) { use in
                Section(use.title) {
                    ForEach(LocalModels.catalogue.filter { $0.use == use }) { m in
                        row(m)
                    }
                }
            }

            Section {
                EmptyView()
            } footer: {
                Text("From Hugging Face (huggingface.co), each at a fixed version and under its own licence. They run with MLX on this \(ThisDevice.noun)'s GPU, and the conversation stays on it.\(model.allows(.deviceModels) ? "" : " Downloading one comes with Trek Plus.")")
                    .font(.ui(.footnote))
            }
        }
        .scrollContentBackground(.hidden)
        .readableMargins()
        .background(Trek.grouped)
        .navigationTitle("Local models")
        .navigationBarTitleDisplayMode(.inline)
        .onAppear { store.refresh() }
        .confirmationDialog(confirmDelete.map { "Delete \($0.name)?" } ?? "", isPresented: Binding(get: { confirmDelete != nil }, set: { if !$0 { confirmDelete = nil } }), titleVisibility: .visible) {
            if let m = confirmDelete {
                Button("Delete \(LocalModels.size(store.sizes[m.id] ?? m.bytes))", role: .destructive) { store.delete(m) }
            }
        } message: {
            Text("Threads that used it stay. Download it again to use it again.")
        }
    }

    private func row(_ m: LocalModel) -> some View {
        let fits = LocalModels.fits(m, budget: budget)
        let state = store.state(m)
        return VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(m.name).font(.ui(.headline))
                    .foregroundStyle(fits ? Trek.foreground : Trek.muted)
                Spacer(minLength: 6)
                trailing(m, state: state, fits: fits)
            }
            Text(m.blurb).font(.ui(.subheadline)).foregroundStyle(Trek.muted)
            HStack(spacing: 6) {
                Text(LocalModels.size(m.bytes))
                if m.tools { badge("Tools", "wrench.and.screwdriver") }
                if m.vision { badge("Pictures", "photo") }
                if m.thinking { badge("Thinks", "brain") }
                Spacer(minLength: 0)
            }
            .font(.ui(.caption))
            .foregroundStyle(Trek.muted)
            if !fits {
                Label("Needs \(LocalModels.memory(m.memoryNeeded)) of memory: more than this \(ThisDevice.noun) gives an app", systemImage: "memorychip")
                    .font(.ui(.caption)).foregroundStyle(Trek.muted)
            }
            switch state {
            case .downloading(let done, let total):
                ProgressView(value: Double(done), total: Double(max(total, 1))) {
                    EmptyView()
                } currentValueLabel: {
                    Text("\(LocalModels.size(done)) of \(LocalModels.size(total))").font(.ui(.caption)).monospacedDigit()
                }
                .tint(Trek.working)
            case .waiting:
                Label(store.allowCellular ? "Waiting for a connection" : "Waiting for Wi-Fi", systemImage: "wifi")
                    .font(.ui(.caption)).foregroundStyle(Trek.muted)
            case .failed(let why):
                Label(why, systemImage: "exclamationmark.triangle.fill")
                    .font(.ui(.caption)).foregroundStyle(Trek.failed)
            default:
                EmptyView()
            }
            if let url = URL(string: m.licenseURL) {
                Link(destination: url) {
                    Text("\(m.license) · \(m.id)").font(.ui(.caption2)).foregroundStyle(Trek.muted).lineLimit(1).truncationMode(.middle)
                }
            }
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("local-\(m.id)")
    }

    @ViewBuilder private func trailing(_ m: LocalModel, state: LocalModelStore.State, fits: Bool) -> some View {
        switch state {
        case .ready:
            Menu {
                Button("Delete", systemImage: "trash", role: .destructive) { confirmDelete = m }
            } label: {
                HStack(spacing: 4) {
                    Image(systemName: "checkmark.circle.fill").foregroundStyle(Trek.done)
                    Text(LocalModels.size(store.sizes[m.id] ?? m.bytes)).font(.ui(.caption)).foregroundStyle(Trek.muted)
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
            if fits {
                Button {
                    // Browsing is free; downloading is Plus.
                    guard model.allows(.deviceModels) else { return model.askForPlus(.deviceModels) }
                    store.download(m)
                } label: {
                    Label(state == .idle ? "Get" : "Retry", systemImage: "arrow.down.circle")
                        .font(.ui(.subheadline).weight(.semibold))
                }
                .buttonStyle(.bordered)
                .buttonBorderShape(.capsule)
                .controlSize(.small)
                .accessibilityLabel("Download \(m.name), \(LocalModels.size(m.bytes))")
            } else {
                Text("Too large").font(.ui(.caption).weight(.semibold)).foregroundStyle(Trek.muted)
            }
        }
    }

    private func badge(_ text: String, _ symbol: String) -> some View {
        Label(text, systemImage: symbol)
            .labelStyle(.titleAndIcon)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(Trek.foreground.opacity(0.06), in: Capsule())
    }
}
