import SwiftUI

/// What opens a thread's side chat: `/side` (what followed it is the first thing asked there, and
/// goes at once) or the thread's menu.
struct SideChatAsk: Identifiable {
    let id = UUID()
    var question = ""
    /// Photos that were on the message `/side` was typed in.
    var photos: [PickedPhoto] = []

    var isEmpty: Bool { question.isEmpty && photos.isEmpty }

    /// `first` and this as one, for a composer they both go back to.
    func after(_ first: SideChatAsk) -> SideChatAsk {
        let (one, two) = (Quote.split(first.question), Quote.split(question))
        let words = [one.words, two.words].filter { !$0.isEmpty }.joined(separator: "\n")
        return SideChatAsk(question: Quote.prepend(one.quotes + two.quotes, words), photos: first.photos + photos)
    }
}

/// What a thread's screen does differently in a side chat's sheet: its bar closes the sheet and
/// starts another side chat.
struct SideChatHost {
    var close: () -> Void
    var startNew: () -> Void
}

/// A side chat as a sheet over its thread: the Mac's Side Chat, a quick question in a session of
/// its own that the thread's agent doesn't hear. The thread's newest side chat is found again; with
/// none, the first message starts one. Under the sheet the thread stays as it was (its place in
/// the transcript, its draft, its turn), and closing the sheet is all it takes to be back there.
struct SideChatSheet: View {
    /// The thread it's beside (qualified).
    var parent: String
    var ask: SideChatAsk
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var phase: SideChatPhase = .finding
    @State private var opened = false
    /// The draft is one the user asked for ("New side chat"), not for want of a chat.
    @State private var fresh = false
    /// The chat left for a new one: the draft offers the way back.
    @State private var previous: String?
    @State private var composer = ComposerState()
    /// The first message is on its way to the Mac.
    @State private var starting = false
    /// What came with `/side`, until the Mac has said where it goes.
    @State private var waiting: SideChatAsk?
    @State private var life = SheetLife()

    /// Whether the sheet is still up. A class: what's asked here is answered after it closed, too,
    /// when the rest of its state can't be read any more.
    private final class SheetLife {
        var open = true
        /// The draft was asked and didn't go: closed with it, the sheet leaves it in the thread.
        var owed = false
        /// What came with `/side`, when a new side chat was already starting: it goes after its
        /// first message, or comes back with it.
        var held: SideChatAsk?
        /// The new side chat's first message is on its way.
        var starting = false
    }

    var body: some View {
        NavigationStack {
            content
        }
        .showsToasts()
        .asksBeforeSharing()
        .presentationDetents([.large])
        .presentationDragIndicator(.visible)
        .sensoryFeedback(.impact(weight: .light), trigger: starting) { _, now in now }
        .onAppear {
            life.open = true
            open()
        }
        .onDisappear {
            life.open = false
            let left = composer.unsent.trimmingCharacters(in: .whitespacesAndNewlines)
            if life.owed, !left.isEmpty || !composer.photos.isEmpty {
                model.composer(parent).restore(side: SideChatAsk(question: left, photos: composer.photos))
            }
            life.owed = false
        }
    }

    @ViewBuilder
    private var content: some View {
        switch phase {
        case .chat(let id):
            ThreadView(threadID: id, side: SideChatHost(close: { dismiss() }, startNew: startNew))
        case .draft:
            SideChatDraft(parent: parent, composer: composer, starting: starting,
                          previous: previous.flatMap { model.thread($0) },
                          back: { if let previous { withAnimation(.smooth(duration: 0.25)) { fresh = false; phase = .chat(previous) } } },
                          close: { dismiss() }, send: start)
        case .finding:
            ProgressView()
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(PageGround())
                .modifier(SideChatBar(parent: parent, close: { dismiss() }))
                .accessibilityLabel("Looking for this thread's side chat")
        case .unavailable(let why):
            ContentUnavailableView { Label("No side chat", symbol: TrekSymbol.sideChat) } description: { Text(why) }
                .background(PageGround())
                .modifier(SideChatBar(parent: parent, close: { dismiss() }))
        }
    }

    /// The side chat this thread was last found with shows at once; the Mac says whether it's
    /// still the one. Then what came with `/side` goes.
    private func open() {
        guard !opened else { return }
        opened = true
        if !ask.isEmpty { waiting = ask }
        if let known = model.sideChats[parent] { phase = .chat(known) }
        let (life, model, parent, ask) = (self.life, self.model, self.parent, self.ask)
        model.findSideChat(of: parent) { result in
            guard life.open else {
                // The new side chat asked for before it closed is still on its way: there.
                if life.starting { life.held = ask.isEmpty ? nil : ask } else { Self.late(ask, result, beside: parent, model) }
                return
            }
            switch result {
            case .success(let found):
                phase = phase.found(found, fresh: fresh)
                deliverWaiting()
            case .failure(let why):
                let was = phase
                phase = phase.failed(why.message)
                // On a chat or a draft there's somewhere to say it.
                if was != .finding { model.show(why.message, error: true) }
                if let w = waiting { putBack(w) }
                waiting = nil
            }
        }
    }

    /// What came with `/side`: into the side chat there is, or as the first message of a new one.
    private func deliverWaiting() {
        guard let w = waiting else { return }
        waiting = nil
        switch phase {
        case .chat(let id):
            Self.send(w, to: id, model)
        case .draft where starting:
            // The draft is on its way: put in it, this would be cleared with it.
            life.held = w
        case .draft:
            // Ahead of what was typed here meanwhile; then it waits, as that may not be finished.
            let typed = !composer.unsent.isEmpty || !composer.photos.isEmpty
            composer.restore(text: w.question, photos: w.photos)
            life.owed = true
            if !typed { start() }
        case .finding, .unavailable:
            break
        }
    }

    private static func send(_ w: SideChatAsk, to id: String, _ model: AppModel) {
        let uploads = w.photos.compactMap(\.upload)
        let words = w.question.isEmpty ? MessageFiles.caption(photos: uploads.count, videos: 0, files: 0) : w.question
        model.send(words, to: id, mode: nil, images: uploads, failed: { _ in
            model.composer(id).restore(text: w.question, photos: w.photos)
        })
    }

    /// The Mac answered after the sheet closed: what came with `/side` goes into the side chat
    /// there is. With none it waits in the thread, as it was typed there.
    private static func late(_ w: SideChatAsk, _ result: Result<String?, SideChatFailure>, beside parent: String, _ model: AppModel) {
        guard !w.isEmpty else { return }
        switch result {
        case .success(let id?):
            send(w, to: id, model)
        case .success(nil):
            back(w, to: parent, "The side chat didn't start.", model)
        case .failure(let why):
            back(w, to: parent, why.message, model)
        }
    }

    private static func back(_ w: SideChatAsk, to parent: String, _ why: String, _ model: AppModel) {
        model.composer(parent).restore(side: w)
        model.show(why, error: true)
    }

    /// What came with `/side` and went nowhere waits in the composer there is: the side chat's, a
    /// new one's, or the thread's, as it was typed there.
    private func putBack(_ w: SideChatAsk) {
        switch phase {
        case .chat(let id):
            model.composer(id).restore(text: w.question, photos: w.photos)
        case .draft where starting:
            life.held = w
        case .draft:
            composer.restore(text: w.question, photos: w.photos)
            life.owed = true
        case .finding, .unavailable:
            model.composer(parent).restore(side: w)
        }
    }

    /// The first message starts the side chat; the sheet turns into it. If it doesn't start, what
    /// was typed stays here, or goes back to the thread when the sheet is closed by then.
    private func start() {
        // With what was quoted in the thread, when `/side` was typed there.
        let text = composer.unsent.trimmingCharacters(in: .whitespacesAndNewlines)
        let uploads = composer.photos.compactMap(\.upload)
        guard !starting, !text.isEmpty || !uploads.isEmpty else { return }
        guard model.link(for: parent)?.connection == .connected else {
            model.show(AppModel.notConnected(model.link(for: parent)), error: true)
            return
        }
        // Asked before anything goes (Sharing.swift); "Not now" leaves what was typed here.
        guard model.mayShare(with: model.sharingRecipient(thread: parent), on: model.link(for: parent), then: { start() }) else { return }
        starting = true
        life.starting = true
        life.owed = false
        let words = text.isEmpty ? MessageFiles.caption(photos: uploads.count, videos: 0, files: 0) : text
        let (life, model, parent) = (self.life, self.model, self.parent)
        let went = SideChatAsk(question: text, photos: composer.photos)
        model.startSideChat(beside: parent, text: words, images: uploads) { result in
            let held = life.held
            life.held = nil
            life.starting = false
            guard life.open else {
                let both = held.map { went.after($0) } ?? went
                switch result {
                case .success(let id?): if let held { Self.send(held, to: id, model) }
                case .success(nil): Self.back(both, to: parent, "The side chat didn't start.", model)
                case .failure(let why): Self.back(both, to: parent, why.message, model)
                }
                return
            }
            starting = false
            // What was typed stays in the composer if it didn't start, with what waited for it.
            if case .success(let id?) = result {
                if let held { Self.send(held, to: id, model) }
            } else {
                if let held { composer.restore(text: held.question, photos: held.photos) }
                life.owed = true
            }
            switch result {
            case .success(let id?):
                composer.cleared(after: composer.draft)
                fresh = false
                withAnimation(.smooth(duration: 0.25)) { phase = .chat(id) }
            case .success(nil):
                model.show("The side chat didn't start.", error: true)
            case .failure(let why):
                model.show(why.message, error: true)
            }
        }
    }

    private func startNew() {
        if case .chat(let id) = phase { previous = id }
        fresh = true
        withAnimation(.smooth(duration: 0.25)) { phase = .draft }
    }
}

/// The sheet's bar while there's no thread to draw one: the title, the thread it's beside, Done.
private struct SideChatBar: ViewModifier {
    var parent: String
    var close: () -> Void
    @Environment(AppModel.self) private var model

    func body(content: Content) -> some View {
        content
            .navigationTitle("Side chat")
            .navigationSubtitle(model.thread(parent).map { "Beside “\($0.title)”" } ?? "")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Done", systemImage: "xmark", action: close)
                }
                .plainInBar()
            }
    }
}

/// A side chat not started yet: what it is, and the composer whose first message starts it.
private struct SideChatDraft: View {
    var parent: String
    let composer: ComposerState
    var starting: Bool
    /// The side chat left for this new one.
    var previous: ThreadSummary?
    var back: () -> Void
    var close: () -> Void
    var send: () -> Void
    @Environment(AppModel.self) private var model

    var body: some View {
        @Bindable var c = composer
        let thread = model.thread(parent)
        let agent = thread?.agent.name ?? "The agent"
        ScrollView {
            VStack(spacing: 12) {
                Image(symbol: TrekSymbol.sideChat)
                    .font(.system(size: 30, weight: .regular))
                    .foregroundStyle(Trek.muted)
                    .padding(.bottom, 2)
                    .accessibilityHidden(true)
                Text("Ask beside the thread")
                    .font(.ui(.title3).weight(.semibold))
                    .foregroundStyle(Trek.foreground)
                Text(SideChatDraftWords.blurb(agent: agent, project: thread?.project?.name))
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                if let previous {
                    Button(action: back) {
                        // A long title gives way at its end, and keeps its closing quote.
                        HStack(spacing: 0) {
                            Image(symbol: TrekSymbol.undo)
                                .font(.system(size: 13, weight: .semibold))
                                .padding(.trailing, 8)
                            Text("Back to “\(previous.title)")
                                .lineLimit(1)
                                .truncationMode(.tail)
                            Text("”").fixedSize()
                        }
                            .font(.ui(.subheadline).weight(.medium))
                            .foregroundStyle(Trek.foreground)
                            .padding(.horizontal, 14)
                            .frame(minHeight: 40)
                            .background(Trek.foreground.opacity(0.07), in: Capsule())
                            .contentShape(Capsule())
                    }
                    .buttonStyle(.press)
                    .padding(.top, 6)
                    .accessibilityLabel("Back to \(previous.title)")
                    .accessibilityHint("The side chat you were in")
                }
            }
            .padding(.horizontal, 32)
            .padding(.top, 56)
            .frame(maxWidth: .infinity)
        }
        .scrollBounceBehavior(.basedOnSize)
        .scrollDismissesKeyboard(.interactively)
        .background(PageGround())
        .glassFoot {
            Composer(text: $c.draft, mode: .constant(.steer), photos: $c.photos, files: .constant([]), quoted: !composer.quotes.isEmpty,
                     placeholder: "Ask \(thread?.agent.name ?? "the agent")", working: false, uploads: false, uploading: starting,
                     focusRequest: composer.focusRequest, echoDropped: composer.echoDropped,
                     // What it quotes: rows in the box, over the words.
                     notices: composer.quotes.isEmpty ? nil : AnyView(QuoteStrip(quotes: $c.quotes)),
                     send: send, stop: {})
                .padding(.horizontal, 14)
                .padding(.bottom, 6)
                .padding(.top, 8)
        }
        .modifier(SideChatBar(parent: parent, close: close))
        // It's here to be typed in: the keyboard comes up once the sheet has.
        .task {
            try? await Task.sleep(for: .seconds(0.45))
            if !Task.isCancelled, !starting { composer.focusRequest += 1 }
        }
    }
}

nonisolated enum SideChatDraftWords {
    /// What a side chat is, in a sentence or two, naming the thread's agent and project.
    static func blurb(agent: String, project: String?) -> String {
        // A project's name stays in one piece: no line ends at the hyphen in "trek-api".
        let place = project.map { " in \($0.replacingOccurrences(of: "-", with: "\u{2060}-\u{2060}"))" } ?? ""
        return "A side chat has a session of its own\(place), so \(agent) carries on in the thread and hears none of it. It asks before every edit and command."
    }
}
