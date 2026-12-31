import PhotosUI
import SwiftUI
import UIKit

/// The Mac's notes, newest first: open one to read or write it, swipe to delete it (the Mac keeps
/// it in the notes folder's Deleted), + for a new one.
struct NotesView: View {
    @Environment(AppModel.self) private var model
    @Binding var path: [String]
    /// In an iPad's detail column, beside the app's sidebar: the list pushes its note, as on an
    /// iPhone, rather than a second sidebar of notes.
    var stacked = false
    @State private var query = ""
    /// Notes made here this visit: left empty, they go again.
    @State private var made: Set<String> = []

    /// The machine whose notes these are (the picked one, else the first connected).
    private var link: HostLink? { model.selected }

    private var shown: [NoteSummary] {
        let q = query.trimmingCharacters(in: .whitespaces).lowercased()
        guard !q.isEmpty else { return link?.notes ?? [] }
        return (link?.notes ?? []).filter { $0.title.lowercased().contains(q) || $0.preview.lowercased().contains(q) }
    }

    /// A note's id in the path is qualified (`"host:id"`), so its editor goes back to its own
    /// machine even if the picked machine changes meanwhile.
    private func qid(_ note: NoteSummary) -> String { link?.qualified(note.id) ?? note.id }

    /// Regular width (an iPad): the notes in a sidebar and the open one beside them, unless
    /// `stacked`.
    @Environment(\.horizontalSizeClass) private var sizeClass
    private var splitting: Bool { sizeClass == .regular && !stacked }

    var body: some View {
        layout
            // The open note deleted (from its row, or an empty new one that went): its editor closes.
            .onChange(of: link?.notesDeleted, initial: true) { _, deleted in
                // Initially too: on an iPad, leaving Notes for another place takes this view away
                // while an empty new note goes, and its id stayed in the path for the return.
                guard let open = path.first, let link, let deleted,
                      deleted.contains(where: { link.qualified($0) == open }) else { return }
                path = []
            }
    }

    @ViewBuilder
    private var layout: some View {
        if splitting {
            NavigationSplitView {
                notes(picking: true)
                    .navigationSplitViewColumnWidth(min: 300, ideal: 360, max: 460)
            } detail: {
                NavigationStack {
                    if let id = path.first {
                        NoteEditor(noteID: id, isNew: made.contains(id))
                            .id(id)
                            .environment(\.leaveDetail) { if path.first == id { path = [] } }
                    } else {
                        ContentUnavailableView {
                            Label("Pick a note", symbol: TrekSymbol.notes)
                        } description: {
                            Text("It opens here, to read or write.")
                        } actions: {
                            Button("New note", systemImage: "plus", action: newNote)
                                .buttonStyle(.content)
                                .disabled(link?.connection != .connected)
                        }
                        .background(PageGround())
                    }
                }
            }
            .navigationSplitViewStyle(.balanced)
        } else {
            NavigationStack(path: $path) {
                notes(picking: false)
                    .navigationDestination(for: String.self) { id in
                        NoteEditor(noteID: id, isNew: made.contains(id))
                    }
            }
        }
    }

    /// Given `picking`, in a sidebar: a row opens its note beside the list instead of pushing it.
    private func notes(picking: Bool) -> some View {
        dress(List {
            ForEach(shown) { note in
                PickOrPush(id: qid(note), pick: picking ? { path = [$0] } : nil) { NoteRow(note: note) }
                    .listRowBackground(PickedGround(picked: picking && path.first == qid(note)))
                    .listRowSeparator(.hidden)
                    .listRowInsets(EdgeInsets(top: 10, leading: 20, bottom: 10, trailing: 18))
                    .swipeActions {
                        Button("Delete", systemImage: "trash", role: .destructive) { model.deleteNote(note.id, on: link) }
                    }
                    .contextMenu {
                        Button("Delete", systemImage: "trash", role: .destructive) { model.deleteNote(note.id, on: link) }
                    }
            }
        })
    }

    private func dress(_ list: some View) -> some View {
        list
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
            .fadesUnderBottomBars()
            // Beside an iPad's sidebar, a column a page wide, not rows across the whole pane.
            .readableMargins()
            .background(RidgeBackdrop(height: 300, surface: .pane, yields: true))
            .clearsColumn()
            .overlay {
                if shown.isEmpty {
                    if query.isEmpty, let link, !link.notesLoaded {
                        // Not the Mac's word yet: still asking, or it can't be reached.
                        if link.notesFailed || link.connection != .connected {
                            ContentUnavailableView {
                                Label("Can't load your notes", systemImage: "wifi.exclamationmark")
                            } description: {
                                Text("\(link.name) isn't answering. Your notes are on it.")
                            } actions: {
                                Button("Try again") { model.retryNow(link); model.loadNotes(on: link) }
                                    .buttonStyle(.content)
                            }
                        } else {
                            ProgressView()
                        }
                    } else if query.isEmpty {
                        ContentUnavailableView {
                            Label("No notes yet", symbol: TrekSymbol.notes)
                        } description: {
                            Text("Jot something down here or in Notes on your Mac.")
                        } actions: {
                            Button("New note", systemImage: "plus", action: newNote)
                                .buttonStyle(.content)
                        }
                    } else {
                        ContentUnavailableView.search(text: query)
                    }
                }
            }
            .navigationTitle("Notes")
            .bringsSidebarBack()
            .searchable(text: $query, placement: .navigationBarDrawer, prompt: "Search notes")
            .refreshable { model.loadNotes(on: link) }
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) { MachinePicker() }.plainInBar()
                ToolbarItem(placement: .topBarTrailing) {
                    Button("New note", systemImage: "plus", action: newNote)
                        .disabled(link?.connection != .connected)
                }
                .plainInBar()
            }
            .task(id: link?.id) { model.loadNotes(on: link) }
            // Back in reach: ask again for what an unanswered ask left out.
            .onChange(of: link?.connection) { _, now in if now == .connected, link?.notesLoaded != true { model.loadNotes(on: link) } }
    }

    private func newNote() {
        model.createNote("", on: link) { note in
            let qid = qid(NoteSummary(id: note.id, title: note.title, preview: "", modified: note.modified))
            made.insert(qid)
            if splitting { path = [qid] } else { path.append(qid) }
        }
    }
}

private struct NoteRow: View {
    var note: NoteSummary
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline) {
                Text(note.title).scaledFont(17, weight: .semibold).lineLimit(typeSize.isAccessibilitySize ? 3 : 1)
                Spacer(minLength: 8)
                Text(When.short(note.modified)).font(.ui(.subheadline).monospacedDigit()).foregroundStyle(Trek.muted.opacity(0.8))
            }
            Text(note.preview.isEmpty ? "No more text" : note.preview)
                .font(.ui(.subheadline))
                .foregroundStyle(Trek.muted)
                .lineLimit(2)
        }
        .accessibilityElement(children: .combine)
    }
}

// MARK: Editor

/// A note, to read (as the Mac's preview draws it, boxes tickable) or to write (its markdown, with
/// the Mac's formatting on a bar over the keyboard). Saved a moment after typing stops. Colour,
/// underline and anything else the bar doesn't offer stays in the text as it was.
///
/// If the note changed on the Mac since it was opened, the Mac refuses the save: the user then
/// keeps their version (saved over the Mac's) or takes the Mac's.
struct NoteEditor: View {
    /// The note's qualified id (`"host:id"`): its machine is found from it, and a bare id (an
    /// old path) opens on the selected machine.
    var noteID: String
    /// Made here just now: opens for writing, and goes again if left empty.
    var isNew = false

    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @Environment(\.horizontalSizeClass) private var sizeClass
    @Environment(\.leaveDetail) private var leaveDetail
    @State private var text = ""
    @State private var loaded = false
    @State private var writing = false
    @State private var selection: TextSelection?
    /// The text the Mac has, as far as the phone knows (last opened or saved).
    @State private var saved = ""
    @State private var saving = false
    @State private var pending: Task<Void, Never>?
    /// The Mac's version, when it refused a save because it had changed.
    @State private var theirs: Note?
    @State private var confirmDelete = false
    @State private var deleted = false
    /// Gone from the screen: what's unsaved is the model's to save now.
    @State private var left = false
    /// A photo picked to put in the note, and whether it's on its way to the Mac.
    @State private var photo: PhotosPickerItem?
    @State private var adding = false
    @FocusState private var focused: Bool
    #if DEBUG
    @State private var fakedConflict = false
    #endif

    /// The machine the note is on, and its id there.
    private var link: HostLink? { model.link(for: noteID) ?? model.selected }
    private var bare: String { link?.bare(noteID) ?? noteID }

    private var status: String {
        if adding { return "Adding photo…" }
        if saving { return "Saving…" }
        if text != saved { return "Edited" }
        if let modified = link?.openNotes[bare]?.modified { return "Saved · \(Resets.clock(modified))" }
        return ""
    }

    var body: some View {
        Group {
            if !loaded {
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if writing {
                TextEditor(text: $text, selection: $selection)
                    .focused($focused)
                    .scaledFont(17)
                    .scrollContentBackground(.hidden)
                    .padding(.horizontal, 14)
                    .scrollDismissesKeyboard(.interactively)
            } else {
                ScrollView {
                    Group {
                        if text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                            Text("Empty note. Tap to write.").foregroundStyle(Trek.muted)
                        } else {
                            NoteMarkdown(text: text, noteID: noteID, toggle: tick)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 20)
                    .padding(.vertical, 12)
                }
                .contentShape(Rectangle())
                .onTapGesture { startWriting() }
            }
        }
        .safeAreaInset(edge: .bottom) {
            // Over the keyboard while writing (and at the foot of the screen with a hardware one).
            if writing {
                FormatBar(apply: format, photo: model.serves(.noteImages, on: noteID) ? $photo : nil)
                    .padding(.vertical, 4)
                    .glassEffect(.regular, in: .capsule)
                    .padding(.horizontal, 12)
                    .padding(.bottom, 8)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .animation(.snappy, value: writing)
        .background(PageGround())
        .navigationTitle(NoteEditing.title(of: text))
        .navigationSubtitle(status)
        .navigationBarTitleDisplayMode(.inline)
        // On an iPhone the thread has the screen; beside a sidebar (an iPad) the tabs stay in reach.
        .toolbarVisibility(sizeClass == .regular ? .automatic : .hidden, for: .tabBar)
        .bringsSidebarBack()
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                if writing {
                    Button("Done", systemImage: "checkmark") { stopWriting() }
                        .buttonStyle(.glassProminent)
                        .tint(Trek.foreground)
                } else {
                    Button("Edit", symbol: TrekSymbol.rename) { startWriting() }
                        .disabled(!loaded)
                }
            }
            .plainInBar()
            ToolbarItem(placement: .topBarTrailing) {
                Menu("More", systemImage: "ellipsis") {
                    Button("Copy text", systemImage: "doc.on.doc") {
                        UIPasteboard.general.string = text
                        model.show("Copied")
                    }
                    Button("Delete note", systemImage: "trash", role: .destructive) { confirmDelete = true }
                }
            }
            .plainInBar()
        }
        .confirmationDialog("Delete this note?", isPresented: $confirmDelete, titleVisibility: .visible) {
            Button("Delete", role: .destructive) {
                deleted = true
                pending?.cancel()
                model.deleteNote(bare, on: link)
                if let leaveDetail { leaveDetail() } else { dismiss() }
            }
        } message: {
            Text("Your Mac keeps it in the notes folder's Deleted.")
        }
        .sheet(item: $theirs) { note in
            ConflictSheet(theirs: note, noteID: noteID, keepMine: keepMine, takeTheirs: { take(note) })
        }
        .task { open() }
        .onChange(of: text) { old, new in changed(old, new) }
        .onChange(of: photo) { _, item in if let item { addPhoto(item) } }
        // Back in touch with the note's Mac: what couldn't be read or saved meanwhile goes now.
        .onChange(of: link?.connection) { _, state in
            guard state == .connected else { return }
            if loaded { scheduleSave() } else { open() }
        }
        .onAppear { left = false }
        .onDisappear(perform: leave)
    }

    // MARK: Loading and saving

    private func open() {
        if let note = link?.openNotes[bare] { load(note) }
        // An editor of this note closed with changes not yet saved (an iPad window that changed
        // layout made this one anew): carry on from them. The save they wait on still goes.
        if let left = link?.notesLeft[bare], left != text {
            if !loaded { loaded = true }
            text = left
        }
        model.openNote(bare, on: link) { note in
            // Only while nothing's been typed: the text on screen is the user's.
            if text == saved { load(note) }
        }
    }

    private func load(_ note: Note) {
        text = note.body
        saved = note.body
        if !loaded {
            loaded = true
            if isNew || note.body.isEmpty { startWriting() }
        }
    }

    private func changed(_ old: String, _ new: String) {
        // Return after a list item carries the list on (or ends it, after an empty one).
        if writing, new.count == old.count + 1, let at = insertedNewline(old, new), let edit = NoteEditing.newline(new, at: at) {
            apply(edit)
            return
        }
        scheduleSave()
    }

    private func scheduleSave() {
        pending?.cancel()
        guard text != saved, loaded else { return }
        pending = Task {
            try? await Task.sleep(for: .seconds(1))
            if !Task.isCancelled { save() }
        }
    }

    /// One save at a time: each carries the version it was made from, so a second one sent
    /// before the first came back would be refused as a change on the Mac.
    private func save() {
        // Offline, it waits for the connection to come back (as "Edited").
        guard loaded, !deleted, !left, !saving, theirs == nil, text != saved, link?.connection == .connected,
              !model.savingNote(bare, on: link) else { return }
        let body = text
        saving = true
        #if DEBUG
        // Screenshots of the conflict: the Mac "changed" the note since it was opened.
        if UserDefaults.standard.bool(forKey: "TrekNoteConflict"), !fakedConflict {
            fakedConflict = true
            link?.openNotes[bare]?.modified -= 1
        }
        #endif
        model.saveNote(bare, body: body, on: link, done: { _ in
            saving = false
            saved = body
            if text != saved, !left { scheduleSave() }
        }, conflict: {
            saving = false
            if !left { model.openNote(bare, on: link) { theirs = $0 } }
        }, failed: {
            // Said in a toast; the next change, or the connection coming back, tries again.
            saving = false
        })
        // A reply that never comes (the connection seemed up): let the next change try again.
        Task {
            try? await Task.sleep(for: .seconds(10))
            if saving, saved != body { saving = false }
        }
    }

    private func keepMine() {
        theirs = nil
        // The Mac's version is the one opened now, so this save goes over it.
        save()
    }

    private func take(_ note: Note) {
        theirs = nil
        saved = note.body
        text = note.body
    }

    private func leave() {
        pending?.cancel()
        guard !deleted else { return }
        left = true
        if isNew, text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            model.deleteNote(bare, on: link)
        } else if loaded, theirs == nil, text != saved {
            // The model saves it, after a save still out or once the Mac is back: this view, and
            // the text in it, may be gone by then.
            model.saveNoteLeft(bare, body: text, on: link)
        }
    }

    // MARK: Writing

    private func startWriting() {
        writing = true
        focused = true
    }

    private func stopWriting() {
        focused = false
        writing = false
        pending?.cancel()
        save()
    }

    private func tick(_ line: Int) {
        if let ticked = NoteEditing.toggleCheck(text, line: line) {
            text = ticked
            UISelectionFeedbackGenerator().selectionChanged()
        }
    }

    /// The selection, in characters (the end of the text when there is none).
    private var selected: Range<Int> {
        let end = text.count
        guard let selection, case .selection(let r) = selection.indices,
              r.lowerBound >= text.startIndex, r.upperBound <= text.endIndex else { return end..<end }
        let lo = text.distance(from: text.startIndex, to: r.lowerBound)
        return lo..<(lo + text.distance(from: r.lowerBound, to: r.upperBound))
    }

    private func format(_ action: FormatBar.Action) {
        let edit: NoteEditing.Edit = switch action {
        case .wrap(let open, let close): NoteEditing.wrap(text, selected, open: open, close: close)
        case .block(let block): NoteEditing.toggle(text, selected, block)
        case .color(let css, let highlight): NoteEditing.color(text, selected, css: css, highlight: highlight)
        }
        apply(edit)
    }

    /// Send the picked photo to the Mac, to keep with the notes, and put the line that shows it
    /// where the cursor was, as the Mac's Write does with a picture dropped in.
    private func addPhoto(_ item: PhotosPickerItem) {
        let at = selected
        adding = true
        Task {
            let picked = await PickedPhoto.load([item]).first
            photo = nil
            guard let picked else {
                adding = false
                return model.show("That photo couldn't be read", error: true)
            }
            model.addNoteImage(noteID, photo: picked) { image in
                adding = false
                guard let image else { return }
                apply(NoteEditing.insertLines(text, at, image.markdown))
            }
        }
    }

    private func apply(_ edit: NoteEditing.Edit) {
        text = edit.text
        let lo = text.index(text.startIndex, offsetBy: min(edit.selection.lowerBound, text.count))
        let hi = text.index(text.startIndex, offsetBy: min(edit.selection.upperBound, text.count))
        selection = TextSelection(range: lo..<hi)
    }

    /// Where a single new line went in, as the offset just after it.
    private func insertedNewline(_ old: String, _ new: String) -> Int? {
        let a = Array(old), b = Array(new)
        var i = 0
        while i < a.count, a[i] == b[i] { i += 1 }
        guard b[i] == "\n", a[i...] == b[(i + 1)...] else { return nil }
        return i + 1
    }
}

/// The Mac's formatting, on a glass bar over the keyboard: a photo (where the Mac keeps notes'
/// pictures), bold, italics, underline, strikethrough, headings, lists, quote, code, and text
/// colour and highlights.
private struct FormatBar: View {
    enum Action {
        case wrap(String, String)
        case block(NoteEditing.Block)
        case color(String, highlight: Bool)
    }

    var apply: (Action) -> Void
    /// Where a picked photo goes; nil on a Mac that can't keep one.
    var photo: Binding<PhotosPickerItem?>? = nil
    /// Tools past the bar's right edge, still to scroll to.
    @State private var more = true

    var body: some View {
        tools
            // The tools run on past the bar's edge: they fade out there while there's more to
            // scroll to, instead of stopping flush against it as if cut off.
            .onScrollGeometryChange(for: Bool.self) { g in g.visibleRect.maxX < g.contentSize.width - 2 } action: { _, now in
                more = now
            }
            .mask(LinearGradient(stops: [.init(color: .black, location: 0), .init(color: .black, location: more ? 0.88 : 1),
                                         .init(color: more ? .clear : .black, location: 1)],
                                 startPoint: .leading, endPoint: .trailing))
    }

    private var tools: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 2) {
                if let photo {
                    // Its label is made off the main actor: drawn here, not by `icon`.
                    PhotosPicker(selection: photo, matching: .images) {
                        Image(systemName: "photo.badge.plus")
                            .font(.system(size: 16, weight: .medium))
                            .frame(width: 38, height: 34)
                            .contentShape(Rectangle())
                    }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Add a photo")
                    divider
                }
                tool("bold", "Bold") { apply(.wrap("**", "**")) }
                tool("italic", "Italic") { apply(.wrap("*", "*")) }
                tool("underline", "Underline") { apply(.wrap("<u>", "</u>")) }
                tool("strikethrough", "Strikethrough") { apply(.wrap("~~", "~~")) }
                divider
                Menu {
                    Button("Heading") { apply(.block(.heading(1))) }
                    Button("Subheading") { apply(.block(.heading(2))) }
                } label: {
                    icon("textformat.size")
                }
                .accessibilityLabel("Heading")
                tool("list.bullet", "Bullet list") { apply(.block(.bullets)) }
                tool("list.number", "Numbered list") { apply(.block(.numbers)) }
                tool("checklist", "Checklist") { apply(.block(.checklist)) }
                tool("text.quote", "Quote") { apply(.block(.quote)) }
                tool("chevron.left.forwardslash.chevron.right", "Code") { apply(.wrap("`", "`")) }
                divider
                Menu {
                    Section("Text colour") {
                        ForEach(NoteEditing.colors, id: \.name) { c in
                            Button { apply(.color(c.text, highlight: false)) } label: { swatch(c.name, c.text, symbol: "textformat") }
                        }
                    }
                    Section("Highlight") {
                        ForEach(NoteEditing.colors, id: \.name) { c in
                            Button { apply(.color(c.mark, highlight: true)) } label: { swatch(c.name, c.text, symbol: "highlighter") }
                        }
                    }
                } label: {
                    icon("paintpalette")
                }
                .accessibilityLabel("Colour and highlight")
            }
            .padding(.horizontal, 4)
        }
    }

    private var divider: some View {
        Rectangle().fill(Trek.foreground.opacity(0.12)).frame(width: 1, height: 20).padding(.horizontal, 4)
    }

    private func icon(_ symbol: String) -> some View {
        Image(systemName: symbol)
            .font(.system(size: 16, weight: .medium))
            .frame(width: 38, height: 34)
            .contentShape(Rectangle())
    }

    private func tool(_ symbol: String, _ label: String, action: @escaping () -> Void) -> some View {
        Button(action: action) { icon(symbol) }
            .buttonStyle(.plain)
            .accessibilityLabel(label)
    }

    /// A menu item in its colour (menus draw template images in one colour, so it's drawn as is).
    private func swatch(_ name: String, _ css: String, symbol: String) -> some View {
        let color = NoteInline.color(css).map { UIColor($0) } ?? .label
        let image = UIImage(systemName: symbol)?.withTintColor(color, renderingMode: .alwaysOriginal) ?? UIImage()
        return Label { Text(name) } icon: { Image(uiImage: image) }
    }
}

/// The note changed on the Mac since the phone opened it: keep this version (saved over the
/// Mac's) or take the Mac's.
private struct ConflictSheet: View {
    var theirs: Note
    /// The note's id as the app knows it (qualified): the Mac's own `theirs.id` is bare, and
    /// its pictures are fetched by the qualified one.
    var noteID: String
    var keepMine: () -> Void
    var takeTheirs: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            VStack(alignment: .leading, spacing: 6) {
                Label("Changed on your Mac", systemImage: "exclamationmark.arrow.trianglehead.2.clockwise.rotate.90")
                    .font(.ui(.title3).weight(.semibold))
                Text("This note was edited on your Mac after you opened it here. Here's the Mac's version, \(Resets.clock(theirs.modified)):")
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
            }
            ScrollView {
                NoteMarkdown(text: theirs.body, size: 15, noteID: noteID)
                    .padding(14)
            }
            .frame(maxHeight: .infinity)
            .background(Trek.foreground.opacity(0.04), in: RoundedRectangle(cornerRadius: Trek.corner(.card), style: .continuous))
            VStack(spacing: 10) {
                Button(action: keepMine) {
                    Text("Keep mine").fontWeight(.semibold).foregroundStyle(Trek.background).frame(maxWidth: .infinity)
                }
                .buttonStyle(.contentProminent)
                .tint(Trek.foreground)
                Button(action: takeTheirs) {
                    Text("Use the Mac's version").frame(maxWidth: .infinity)
                }
                .buttonStyle(.content)
            }
            .controlSize(.large)
            Text("Keep mine saves this \(ThisDevice.noun)'s version over the Mac's.")
                .font(.ui(.footnote))
                .foregroundStyle(Trek.muted)
                .frame(maxWidth: .infinity)
        }
        .padding(20)
        .presentationDetents([.medium, .large])
        .presentationDragIndicator(.visible)
        .interactiveDismissDisabled()
    }
}
