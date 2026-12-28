import SwiftUI

/// Clone a repository onto a computer, as its own Clone from GitHub does: what, and the folder
/// there. Closing it leaves the clone running.
struct CloneSheet: View {
    let link: HostLink
    /// The project it became, once it's in the computer's list.
    var cloned: (String) -> Void
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var typed = ""
    /// The folder typed; nil while it follows the repository's name.
    @State private var folder: String?
    /// Clone was pressed with something that isn't a repository.
    @State private var asked = false
    /// This sheet's clone, not how the one before it ended.
    @State private var started = false
    @FocusState private var focused: Bool

    private var source: CloneSource? { CloneSource(typed) }
    private var into: String { CloneSource.folder(folder.flatMap { $0.allSatisfy(\.isWhitespace) ? nil : $0 } ?? source?.folder ?? "") }
    private var run: CloneRun? { link.cloning.flatMap { $0.running || started ? $0 : nil } }
    private var running: Bool { run?.running == true }
    /// Cloned, and in the list: the sheet has done what it's for.
    private var ready: String? { run?.project.flatMap { id in model.projects.contains { $0.id == id } ? id : nil } }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 24) {
                    VStack(alignment: .leading, spacing: 8) {
                        BotFormPart(title: "Repository", note: asked && source == nil ? nil : "\(link.name) clones it with its own git, signed in as it is there.") {
                            TextField("owner/repo or URL", text: $typed)
                                .keyboardType(.URL)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                                .submitLabel(.go)
                                .focused($focused)
                                .disabled(running)
                                .onSubmit(start)
                                .accessibilityLabel("Repository")
                                .accessibilityIdentifier("clone-repository")
                                .padding(14)
                        }
                        if asked, source == nil {
                            BotFormError(text: "Type the repository as owner/repo, or paste its URL.")
                        }
                    }
                    BotFormPart(title: "Folder on \(link.name)") {
                        TextField(source?.folder ?? "~/repo", text: Binding(get: { folder ?? source?.folder ?? "" }, set: { folder = $0 }))
                            .font(.code(.subheadline))
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .disabled(running)
                            .accessibilityLabel("Folder on \(link.name)")
                            .accessibilityIdentifier("clone-folder")
                            .padding(14)
                    }
                    if let run { progress(run) }
                }
                .font(.ui(.subheadline))
                .padding(.horizontal, 16)
                .padding(.top, 8)
                .padding(.bottom, 28)
                .readableWidth()
            }
            .scrollDismissesKeyboard(.interactively)
            .background(PageGround())
            .navigationTitle("Clone a project")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close", systemImage: "xmark") { dismiss() }
                }
                .plainInBar()
                ToolbarItem(placement: .confirmationAction) {
                    Button("Clone", action: start).disabled(running || typed.isEmpty)
                }
                .plainInBar()
            }
        }
        .onAppear {
            // One already running when it opened is this sheet's too: from now on only it says how that ends.
            if running { started = true }
            link.cloneShown = true
            if !running { focused = true }
        }
        .onDisappear { link.cloneShown = false }
        .onChange(of: typed) { asked = false }
        .onChange(of: ready) { _, id in
            guard let id else { return }
            cloned(id)
            dismiss()
        }
    }

    @ViewBuilder
    private func progress(_ run: CloneRun) -> some View {
        if let error = run.error {
            BotFormError(text: error).textSelection(.enabled)
        } else {
            VStack(alignment: .leading, spacing: 8) {
                Text(run.project == nil ? "Cloning \(run.name) into \(run.folder)" : "Adding \(run.name)")
                if let fraction = run.fraction { ProgressView(value: fraction) } else { ProgressView() }
                if !run.line.isEmpty {
                    Text(verbatim: run.line).font(.code(.caption)).foregroundStyle(Trek.muted).lineLimit(2)
                }
                Text("You can close this. It goes on there.").font(.ui(.footnote)).foregroundStyle(Trek.muted)
            }
            .accessibilityElement(children: .combine)
        }
    }

    private func start() {
        asked = true
        guard !running, let source, !into.isEmpty else { return }
        focused = false
        started = true
        model.clone(source, into: into, on: link)
    }
}
