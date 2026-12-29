import SwiftUI

/// Changing one of Trek's own bots from here: its character, its name, what it's for, what it should do, when it
/// runs and on which agent. Only what was changed is sent. What it may do isn't here: that's
/// changed on the computer.
struct BotEditView: View {
    var link: HostLink
    /// Its row, for the picture of one that has the user's own.
    var bot: BotRow?
    var agents: [BotAgent]
    var saved: (BotPage) -> Void
    /// The page as it was when this opened. It's read again behind this, and a field nobody
    /// touched would else look changed, back to what it was.
    @State private var page: BotPage
    @State private var form: BotEditable
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var name: String
    @State private var role: String
    @State private var instructions: String
    @State private var routine: String
    @State private var agent: String
    @State private var pal: Int?
    @State private var runs: BotRuns
    /// It has a schedule written some way this app can't: it stays as it is until another is picked.
    @State private var written: String?
    @State private var busy = false
    @State private var error: String?

    init(link: HostLink, bot: BotRow?, page: BotPage, form: BotEditable, agents: [BotAgent], saved: @escaping (BotPage) -> Void) {
        (self.link, self.bot, self.agents, self.saved) = (link, bot, agents, saved)
        _page = State(initialValue: page)
        _form = State(initialValue: form)
        _name = State(initialValue: form.name)
        _role = State(initialValue: form.role ?? "")
        _instructions = State(initialValue: page.instructions)
        _routine = State(initialValue: page.routine)
        _agent = State(initialValue: form.agent ?? "")
        _pal = State(initialValue: form.pal)
        let runs = BotRuns(form.schedule ?? "")
        _runs = State(initialValue: runs ?? BotRuns())
        _written = State(initialValue: runs == nil ? form.schedule : nil)
    }

    private var cut: [String] { form.cut ?? [] }

    /// What was changed, and nothing else: an edit made on the computer meanwhile stays.
    private var edit: BotEdit {
        func changed(_ now: String, from was: String) -> String? {
            let now = now.trimmingCharacters(in: .whitespacesAndNewlines)
            return now == was.trimmingCharacters(in: .whitespacesAndNewlines) ? nil : now
        }
        var edit = BotEdit(botId: page.botId)
        edit.name = changed(name, from: form.name)
        edit.role = changed(role, from: form.role ?? "")
        if !cut.contains("instructions") { edit.instructions = changed(instructions, from: page.instructions) }
        if !cut.contains("routine") { edit.routine = changed(routine, from: page.routine) }
        edit.agent = changed(agent, from: form.agent ?? "")
        if pal != form.pal { edit.pal = pal }
        // One this app can't read stays until another is picked, "Change" pressed or not.
        let unread = BotRuns(form.schedule ?? "") == nil && runs == BotRuns()
        if written == nil, !unread { edit.schedule = changed(runs.text, from: form.schedule ?? "") }
        return edit
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                BotLookPicker(pal: $pal, bot: bot, link: link)
                BotFormPart(title: "Name") {
                    TextField("Name", text: $name).submitLabel(.done).padding(14).font(.ui(.subheadline))
                }
                BotFormPart(title: "What it’s for") {
                    TextField("In a few words", text: $role, axis: .vertical).padding(14).font(.ui(.subheadline))
                }
                if cut.contains("instructions") {
                    long("What it should do")
                } else {
                    BotFormPart(title: "What it should do") {
                        TextField("What it should do, and how", text: $instructions, axis: .vertical)
                            .lineLimit(3...12)
                            .padding(14)
                            .font(.ui(.subheadline))
                    }
                }
                if let written {
                    BotFormPart(title: "Runs") {
                        BotFormLine(verbatim: written) {
                            Button { self.written = nil } label: {
                                Text("Change").frame(minHeight: 44).contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            .foregroundStyle(Trek.accent)
                        }
                        .font(.ui(.subheadline))
                    }
                } else {
                    BotFormPart(title: "Runs", note: runs.kind == .asked ? "It works when you message it." : "\(runs.saidHere), by \(link.name)’s clock.") {
                        BotRunsFields(runs: $runs, routine: cut.contains("routine") ? nil : $routine)
                    }
                }
                if cut.contains("routine"), runs.kind != .asked { long("What to do when it runs") }
                if !agents.isEmpty {
                    BotCard {
                        BotFormLine("Runs on") {
                            Picker("Runs on", selection: $agent) {
                                Text("Your default").tag("")
                                ForEach(agents) { Text(verbatim: $0.name).tag($0.key) }
                                // It stays on the one it's on, ready or not.
                                if !agent.isEmpty, !agents.contains(where: { $0.key == agent }) { Text(verbatim: agent).tag(agent) }
                            }
                            .pickerStyle(.menu)
                            .tint(Trek.foreground)
                        }
                        .font(.ui(.subheadline))
                    }
                }
                if let error { BotFormError(text: error) }
            }
            .padding(.horizontal, 16)
            .padding(.top, 8)
            .padding(.bottom, 28)
            .readableWidth()
        }
        .scrollDismissesKeyboard(.interactively)
        .background(PageGround())
        .navigationTitle("Edit \(form.name)")
        .navigationBarTitleDisplayMode(.inline)
        // What was written isn't lost to a swipe, nor an answer to its save.
        .interactiveDismissDisabled(busy || !edit.isEmpty)
        .navigationBarBackButtonHidden(busy)
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                if busy {
                    ProgressView().controlSize(.small)
                } else {
                    Button("Save", action: save)
                        .disabled(edit.isEmpty || name.trimmingCharacters(in: .whitespaces).isEmpty)
                }
            }
            .plainInBar()
        }
    }

    private func long(_ title: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            BotPageHeading(title)
            Text("Too long to change here. Change it on \(link.name).")
                .font(.ui(.footnote))
                .foregroundStyle(Trek.muted)
        }
    }

    private func save() {
        (busy, error) = (true, nil)
        model.editBot(edit, on: link) { result in
            busy = false
            switch result {
            case .success(let page):
                saved(page)
                model.show("Saved on \(link.name)")
                dismiss()
            // Nothing was changed: what was written stays.
            case .failure(let no): error = no.message
            }
        }
    }
}

/// What a bot remembers: pinned first, as the computer orders them. Where the computer takes
/// edits, a note opens to be changed, pinned or forgotten, and another can be added.
struct BotMemory: View {
    var link: HostLink
    var botId: String
    var notes: [BotNote]
    var name: String
    /// The computer takes edits (`BotPage.edit`).
    var edits: Bool
    var changed: (BotPage) -> Void
    @Environment(AppModel.self) private var model
    @State private var writing: Writing?
    @State private var busy = false
    @State private var error: String?

    /// The note being written: one of its own, or a new one.
    struct Writing: Identifiable, Hashable {
        var note: BotNote?
        var id: String { note?.id ?? "new" }
    }

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                if notes.isEmpty {
                    Text("Nothing yet. What it learns about you is listed here.")
                        .font(.ui(.subheadline))
                        .foregroundStyle(Trek.muted)
                        .padding(.vertical, 12)
                }
                if let error { BotFormError(text: error).padding(.vertical, 10) }
                ForEach(Array(notes.enumerated()), id: \.offset) { _, note in
                    if edits, let id = note.id {
                        Button { writing = Writing(note: note) } label: { row(note).contentShape(Rectangle()) }
                            .buttonStyle(.plain)
                            .disabled(busy)
                            .accessibilityHint("Changes it")
                            .contextMenu {
                                Button(note.pinned == true ? "Unpin" : "Pin", symbol: TrekSymbol.pin) { send(.pin(id, note.pinned != true)) }
                                Button("Forget", role: .destructive) { send(.forget(id)) }
                            }
                    } else {
                        row(note).textSelection(.enabled)
                    }
                    Divider().overlay(Trek.border)
                }
            }
            .padding(.horizontal, 20)
            .readableWidth()
        }
        .background(PageGround())
        .navigationTitle("\(name) remembers")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if edits {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Add a note", systemImage: "plus") { writing = Writing() }.disabled(busy)
                }
                .plainInBar()
            }
        }
        .navigationDestination(item: $writing) { writing in
            BotNoteView(note: writing.note, name: name) { send($0, done: $1) }
        }
    }

    private func row(_ note: BotNote) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            VStack(alignment: .leading, spacing: 3) {
                Text(verbatim: note.text)
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.foreground)
                    .multilineTextAlignment(.leading)
                    .fixedSize(horizontal: false, vertical: true)
                Text(BotLine.when(note.at, now: .now, calendar: .current)).font(.ui(.footnote)).foregroundStyle(Trek.muted)
            }
            Spacer(minLength: 6)
            if note.pinned == true {
                Image(symbol: TrekSymbol.pin, label: "Pinned")
                    .font(.system(size: 11))
                    .foregroundStyle(Trek.muted)
            }
        }
        .padding(.vertical, 11)
        .accessibilityElement(children: .combine)
    }

    /// `done`: for a note that's open, which says itself why it wasn't kept.
    private func send(_ memory: BotEdit.Memory, done: ((String?) -> Void)? = nil) {
        (busy, error) = (true, nil)
        model.editBot(BotEdit(botId: botId, memory: memory), on: link) { result in
            busy = false
            switch result {
            case .success(let page):
                changed(page)
                done?(nil)
            case .failure(let no):
                if let done { done(no.message) } else { error = no.message }
            }
        }
    }
}

/// One note of a bot's memory, to write or change.
private struct BotNoteView: View {
    var note: BotNote?
    var name: String
    /// Sends it; called back with why it wasn't kept, if it wasn't.
    var send: (BotEdit.Memory, @escaping (String?) -> Void) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var text = ""
    @State private var busy = false
    @State private var error: String?
    @FocusState private var focused: Bool

    private var words: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                BotCard {
                    TextField("What \(name) should remember", text: $text, axis: .vertical)
                        .lineLimit(3...12)
                        .font(.ui(.body))
                        .padding(14)
                        .focused($focused)
                }
                if let error { BotFormError(text: error) }
                if let note, let id = note.id {
                    HStack(spacing: 24) {
                        Button { leave(.pin(id, note.pinned != true)) } label: { target(note.pinned == true ? "Unpin" : "Pin") }
                            .foregroundStyle(Trek.foreground)
                            // Pinning closes the note: not over words that aren't saved.
                            .disabled(words != note.text.trimmingCharacters(in: .whitespacesAndNewlines))
                        Button(role: .destructive) { leave(.forget(id)) } label: { target("Forget") }
                            .foregroundStyle(Trek.failed)
                    }
                    .font(.ui(.subheadline).weight(.medium))
                    .buttonStyle(.plain)
                    .disabled(busy)
                    .padding(.horizontal, 4)
                }
            }
            .padding(.horizontal, 16)
            .padding(.top, 8)
            .readableWidth()
        }
        .scrollDismissesKeyboard(.interactively)
        .background(PageGround())
        .navigationTitle(note == nil ? "New note" : "Note")
        .navigationBarTitleDisplayMode(.inline)
        .interactiveDismissDisabled(busy || words != (note?.text ?? ""))
        .navigationBarBackButtonHidden(busy)
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                if busy {
                    ProgressView().controlSize(.small)
                } else {
                    Button("Save") { leave(note?.id.map { .change($0, text: words) } ?? .add(words)) }
                        .disabled(words.isEmpty || words == note?.text)
                }
            }
            .plainInBar()
        }
        .onAppear {
            guard text.isEmpty else { return }
            text = note?.text ?? ""
            if note == nil { focused = true }
        }
    }

    /// A word that takes a tap as tall as a finger.
    private func target(_ words: String) -> some View {
        Text(words).frame(minWidth: 44, minHeight: 44, alignment: .leading).contentShape(Rectangle())
    }

    private func leave(_ memory: BotEdit.Memory) {
        (busy, error) = (true, nil)
        send(memory) { why in
            busy = false
            // Not kept: what was written stays, with why.
            if let why { error = why } else { dismiss() }
        }
    }
}
