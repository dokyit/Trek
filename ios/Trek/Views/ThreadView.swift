import SwiftUI

/// A thread: its transcript, the requests waiting on the user, and the composer.
///
/// Built so each part redraws on its own: the transcript observes only the thread's store (not
/// the app's thread list), its rows are equatable values compared in constant time, and the
/// composer's text lives in its own observable object, so typing redraws only the composer.
struct ThreadView: View {
    var threadID: String
    /// Shown in a side chat's sheet (`SideChatSheet`): what its bar's buttons do there.
    var side: SideChatHost? = nil
    /// Shown as a bot's chat (`BotChatScreen`): the bot stands in the bar, over its name.
    var bot: BotSeat? = nil
    /// Always the thread as it is, also where it's a bot's (opened from that bot's page).
    var plain = false
    @Environment(AppModel.self) private var model
    /// The page of the bot this thread turned out to be the chat of.
    @State private var botPage = false

    var body: some View {
        // A bot's thread opened from elsewhere (its alert, the list of threads) is that bot's
        // chat: it gets the bot's header once the computer's bots are known.
        let asks = bot == nil && side == nil && !plain
        let own = asks ? model.botOwning(threadID) : nil
        let seat = bot ?? own.map { BotSeat(link: $0.link, feed: $0.feed, botId: $0.botId, page: { botPage = true }) }
        // One identity per thread: when a thread replaces another in the path (a fork, a
        // notification), the screen is made anew, subscribes, and has its own composer: the one
        // the model keeps for the thread, with what was typed there before.
        ThreadScreen(store: model.store(threadID), side: side, bot: seat, composer: model.composer(threadID))
            .environment(\.isBotChat, seat != nil)
            .id(threadID)
            .task(id: threadID) { if asks { model.learnBots(for: threadID) } }
            // Its header follows the bot (at work, needing you) while it's on screen.
            .task(id: own?.botId) { if let own { await own.feed.run(model) } }
            .asksAgainOnConnect(model.link(for: threadID)) { if asks { model.learnBots(for: threadID) } }
            .sheet(isPresented: $botPage) {
                if let own { BotPageSheet(link: own.link, feed: own.feed, botId: own.botId) }
            }
    }
}

/// What's being written to the thread: read only by the composer area, so a keystroke redraws
/// nothing else. The model keeps one per thread (`AppModel.composer`), so it's there again when
/// the thread is opened again, and its text is kept on disk as it changes (`onDraft`).
@Observable
final class ComposerState {
    var draft = "" {
        didSet {
            guard draft != oldValue else { return }
            // The question that came back was deleted or changed: typed again, it's a new one,
            // and all of it goes.
            if aside != nil, !hasAside { aside = nil }
            // Checked here, on every write, not where a view sees the change: the keyboard's
            // write-back can land in the same update as the clearing, and a view then sees no
            // change at all (2026-11-29: a dictated steer stayed in the composer after it went).
            if echoing() {
                // Emptied once the field's own update is over: emptied inside it, the field kept
                // showing the words while the composer held none.
                let echo = draft
                later { [weak self] in
                    guard let self, self.draft == echo else { return }
                    self.draft = ""
                    // The field itself still shows the words the keyboard put in it (SwiftUI
                    // doesn't hand it the empty draft): the composer clears it (`Composer`).
                    self.echoDropped = (self.echoDropped.count + 1, echo)
                }
                return
            }
            onDraft?(unsent)
            heldEdited()
        }
    }
    /// Words of answers that go ahead of it, in the order they were picked.
    var quotes: [Quote] = [] {
        didSet { if quotes != oldValue { onDraft?(unsent); heldEdited() } }
    }
    /// What would go, quotes and all: how the draft is kept, and how it comes back (`put`).
    var unsent: String { Quote.prepend(quotes, draft) }
    /// The answer words are being picked in, as written: the picker is up.
    var quoting: String? {
        didSet { if quoting != oldValue, quoting != nil { picked = NSRange(location: 0, length: 0) } }
    }
    /// What's picked in it. Here, not in the picker: an iPad turned upright draws that anew.
    var picked = NSRange(location: 0, length: 0)
    /// Bumped with the words each time the keyboard's write-back was emptied: the field showing
    /// them is cleared too.
    var echoDropped: (count: Int, text: String) = (0, "")
    /// Runs `work` once the current update is over (a test runs it at once).
    @ObservationIgnored var later: (@escaping @MainActor () -> Void) -> Void = { work in DispatchQueue.main.async { work() } }
    /// Told the text whenever it changes, to keep it (`DraftStore`).
    @ObservationIgnored var onDraft: ((String) -> Void)?
    var photos: [PickedPhoto] = [] { didSet { heldEdited() } }
    /// Videos and files to send with it (`uploads`).
    var files: [PickedFile] = [] { didSet { heldEdited() } }
    /// Send was tapped and its computer didn't answer: what the notice over the box is about.
    var held: HeldSend?
    /// Its files are going up: the message waits, as it is, until they're in.
    var uploading = false {
        didSet { if uploading { found = nil } }
    }
    /// What the draft was as something was first put in it on purpose, since its files started going
    /// up: the message on its way, as the keyboard left it. None: nothing was put there. What the
    /// draft holds then isn't told by how alike it looks.
    @ObservationIgnored private var found: String?
    var mode: SendMode = .steer
    /// Bumped to bring the keyboard up (after "Edit" put a message back in the composer).
    var focusRequest = 0
    /// Bumped to open the model picker (the limit bar's Switch agent…).
    var pickModelRequest = 0
    /// Consultants picked for the next message (the consult pill).
    var consult: ConsultRequest?
    /// Bumped to open the consult sheet.
    var consultRequest = 0
    /// What followed `/new` in the message just sent: the new thread's prompt, if the Mac asks
    /// for the sheet.
    @ObservationIgnored var newPrompt = ""
    /// What was just sent, and when. The keyboard can write it back into the field after it was
    /// cleared: dictation finishing, or a correction or prediction it was holding being committed
    /// as the field lets go of it. Then the field keeps showing the message that went.
    @ObservationIgnored private var sent: (text: String, at: Date)?
    /// The clock the watch runs on (a test sets it).
    @ObservationIgnored var now: () -> Date = { Date() }

    /// How long after a send the keyboard's write-back is told from typing. Dictation's last pass
    /// can land seconds after the message went; a keystroke ends the watch long before this.
    static let echoWindow: TimeInterval = 8

    /// A message went: the composer starts empty. `quoted`: what it quoted, where another quote
    /// could be picked while its files went up; that one stays for the next, and so does what was
    /// put back ahead of `text` meanwhile (`restore`), with its photos: `carried` are those that went, and `took` the files (one picked before the
    /// send can finish loading after it).
    func cleared(after text: String, quoted: [Quote]? = nil, carried: [PickedPhoto]? = nil, took: [PickedFile]? = nil, at time: Date? = nil) {
        KeyboardEcho.after(sending: text)
        // Put beside words the keyboard had corrected: it's those that went. More words than went
        // may be new ones: they stay.
        let asSent = found.flatMap { Self.isEcho($0, of: text) && Self.words($0).count <= Self.words(text).count ? $0 : nil } ?? text
        let left = quoted == nil ? "" : Self.left(of: draft, after: asSent, corrected: found == nil)
        (found, aside) = (nil, nil)
        // What stays may be words of what went: it's no write-back.
        sent = left.isEmpty ? (text, time ?? now()) : nil
        draft = left
        quotes = quoted.map { went in quotes.filter { q in !went.contains { $0.id == q.id } } } ?? []
        photos = carried.map { went in photos.filter { !went.contains($0) } } ?? []
        let went = took.map { Set($0.map(\.id)) }
        for f in files where went?.contains(f.id) ?? true { f.discard() }
        files = went.map { went in files.filter { !went.contains($0.id) } } ?? []
    }

    /// What's left of `draft` once `text` went: words put back ahead of it (`restore`), a queued
    /// message taken back after it (`add`), or all of it where another took its place (`put`).
    /// `corrected`: nothing was put there, so what looks like `text` is `text`, corrected.
    nonisolated static func left(of draft: String, after text: String, corrected: Bool = true) -> String {
        // Only files went: whatever is here now came since.
        guard !text.allSatisfy(\.isWhitespace) else { return draft }
        if draft == text { return "" }
        if draft.hasSuffix("\n\n" + text) { return String(draft.dropLast(text.count + 2)) }
        if draft.hasSuffix("\n" + text) { return String(draft.dropLast(text.count + 1)) }
        if draft.hasPrefix(text + "\n\n") { return String(draft.dropFirst(text.count + 2)) }
        if let went = draft.range(of: "\n\n" + text + "\n\n") ?? draft.range(of: "\n" + text + "\n\n") {
            return draft[..<went.lowerBound] + "\n\n" + draft[went.upperBound...]
        }
        // As the keyboard corrected it when its field was locked.
        return corrected && isEcho(draft, of: text) ? "" : draft
    }

    /// `f` done to the file `id`, if it's still with the message.
    func change(_ id: PickedFile.ID, _ f: (inout PickedFile) -> Void) {
        if let i = files.firstIndex(where: { $0.id == id }) { f(&files[i]) }
    }

    /// A message that didn't go comes back, ahead of anything typed since.
    func restore(text: String, photos kept: [PickedPhoto], between: String = "\n") {
        (sent, found, aside) = (nil, found ?? draft, nil)
        let (quoted, text) = Quote.split(text)
        quotes = quoted + quotes
        let typed = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        if !text.isEmpty { draft = typed.isEmpty ? text : text + between + draft }
        photos = kept + photos
    }

    /// A `/side` question that came back with something already here: its words, quotes and photos.
    /// It goes by itself (`takeSide`), and the rest stays.
    @ObservationIgnored private(set) var aside: (words: String, quotes: [Quote], photos: [PickedPhoto])?

    /// `w` was for the side chat and went nowhere: it waits here, as it was typed.
    func restore(side w: SideChatAsk) {
        let alone = draft.allSatisfy(\.isWhitespace) && quotes.isEmpty && photos.isEmpty && files.isEmpty
        let had = quotes.count
        let typed = SideCommand.typed(w.question)
        restore(text: typed, photos: w.photos, between: "\n\n")
        if !alone { aside = (Quote.split(typed).words, Array(quotes.dropLast(had)), w.photos) }
    }

    /// The question that came back, still as it was, at the start of what's here.
    var hasAside: Bool { aside.map { draft == $0.words || draft.hasPrefix($0.words + "\n\n") } ?? false }

    /// What `/side` here asks, which leaves the composer; nil when this isn't the command.
    func takeSide() -> SideChatAsk? {
        if hasAside, let aside, let question = SideCommand.question(aside.words) {
            let mine = quotes.filter { q in aside.quotes.contains { $0.id == q.id } }
            let ask = SideChatAsk(question: Quote.prepend(mine, question), photos: photos.filter(aside.photos.contains))
            // (It stands where it was put: nothing here is told by how alike it reads.)
            found = nil
            cleared(after: aside.words, quoted: aside.quotes, carried: aside.photos, took: [])
            return ask
        }
        guard let question = SideCommand.question(draft) else { return nil }
        let ask = SideChatAsk(question: Quote.prepend(quotes, question), photos: photos)
        cleared(after: draft)
        return ask
    }

    /// A message put back on purpose (undo, rewind, Edit): not an echo, however soon.
    func put(_ text: String) {
        // (In the place of what was there: none of that is left to find.)
        (sent, found, aside) = (nil, "", nil)
        let (quoted, words) = Quote.split(text)
        quotes = quoted
        draft = words
    }

    /// A message taken back to change (one that was queued), after what's here.
    func add(_ text: String) {
        (sent, found) = (nil, found ?? draft)
        let (quoted, words) = Quote.split(text)
        quotes += quoted
        if !words.isEmpty { draft = draft.isEmpty ? words : draft + "\n\n" + words }
    }

    /// `quote` goes with the next message. False when that would be more than one message quotes.
    func quote(_ quote: Quote) -> Bool {
        guard Quote.prepend(quotes + [quote], "").count <= Quote.longest else { return false }
        quotes.append(quote)
        return true
    }

    /// `quote` goes with the next message, and the keyboard comes up for it; or the consult sheet,
    /// with whoever is picked already still picked. False when it's too long.
    func take(_ what: WordsAction, _ quote: Quote) -> Bool {
        guard self.quote(quote) else { return false }
        switch what {
        case .quote: focusRequest += 1
        case .consult: consultRequest += 1
        }
        return true
    }

    /// The draft changed: if that's the keyboard putting back what was just sent, it's emptied
    /// again (and true comes back). Anything else typed ends the watch.
    @discardableResult
    func dropEcho(at time: Date? = nil) -> Bool {
        guard echoing(at: time) else { return false }
        draft = ""
        return true
    }

    /// The draft is the keyboard writing back what was just sent. Anything else ends the watch;
    /// an echo doesn't (dictation can hand its words back more than once).
    private func echoing(at time: Date? = nil) -> Bool {
        guard let s = sent, !draft.isEmpty else { return false }
        guard (time ?? now()).timeIntervalSince(s.at) < Self.echoWindow, Self.isEcho(draft, of: s.text) else {
            sent = nil
            return false
        }
        return true
    }

    /// `text` is `sent` written back by the keyboard, at once: whole; as dictation's last pass
    /// leaves it (its capitals and punctuation changed, a word or two heard again); or a piece of
    /// it of two words or more (the phrase dictation was still finishing). No keystroke makes
    /// any of these, and a suggestion tapped is one word.
    nonisolated static func isEcho(_ text: String, of sent: String) -> Bool {
        let a = text.trimmingCharacters(in: .whitespacesAndNewlines)
        let b = sent.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !a.isEmpty, !b.isEmpty else { return false }
        if a == b { return true }
        // Its last word corrected.
        let shared = a.commonPrefix(with: b).count
        if shared >= 4 && shared * 10 >= b.count * 7 && a.count * 10 >= b.count * 7 { return true }
        let wa = words(a), wb = words(b)
        guard !wa.isEmpty, !wb.isEmpty else { return false }
        if wa == wb { return true }
        // A piece of it, whole.
        if wa.count >= 2, a.count >= 8, wb.count > wa.count,
           (0...(wb.count - wa.count)).contains(where: { Array(wb[$0..<$0 + wa.count]) == wa }) { return true }
        // Heard again: about as long, and nearly all its words the message's.
        let known = Set(wb)
        return wa.count >= 3 && wa.count * 10 >= wb.count * 7 && wa.count * 10 <= wb.count * 13
            && wa.filter(known.contains).count * 10 >= wa.count * 8
    }

    /// Its words, lower-cased, without punctuation.
    nonisolated private static func words(_ s: String) -> [String] {
        s.lowercased().split { !$0.isLetter && !$0.isNumber && $0 != "'" && $0 != "’" }.map(String.init)
    }
}

private struct ThreadScreen: View {
    let store: ThreadStore
    /// It's a side chat, in its sheet over the thread it's beside.
    var side: SideChatHost? = nil
    /// It's a bot's chat: its header is the bot's, and what's sent asks the bot by name.
    var bot: BotSeat? = nil
    /// The side chat beside this thread, asked for (`/side`, the menu): its sheet is up.
    @State private var sideChat: SideChatAsk?
    @Namespace private var growing
    @Environment(AppModel.self) private var model
    @Environment(\.horizontalSizeClass) private var sizeClass
    @Environment(\.leaveDetail) private var leaveDetail
    /// A bot's chat beside the list of bots: its bar names the bot, and nothing under it does.
    @Environment(\.botBeside) private var botBeside
    /// The thread's composer, kept by the model: leaving this screen doesn't lose what's in it.
    let composer: ComposerState
    /// This view of it (`AppModel.subscribe`).
    @State private var view = UUID()
    @State private var renaming = false
    @State private var newTitle = ""
    @State private var archiving = false
    @State private var showingGit = false
    @State private var showingUsage = false
    /// The cost's details, opened from the thread's menu.
    @State private var showingCost = false
    @State private var newThread: NewThreadRequest?
    @State private var snoozePicking = false
    @State private var deleteAsk: DeleteAsk?
    @State private var room: CGFloat = 0
    @State private var stripHeight: CGFloat = 0
    /// The thread's, with what stands beside it.
    @State private var width: CGFloat = 0
    /// The Mac has said its list and this thread isn't in it any more.
    @State private var gone = false
    /// Its row has been in the Mac's list while this screen was up.
    @State private var sawRow = false
    @Environment(\.dismiss) private var dismiss

    @Environment(\.sidebar) private var sidebar
    private var quotePlace: QuotePlace {
        // (A side chat is a sheet: hiding what's under it gives it nothing.)
        .of(regular: sizeClass == .regular, width: width, whole: side == nil ? sidebar?.whole : nil)
    }

    private func quotePicker(beside: Bool) -> some View {
        QuotePicker(markdown: composer.quoting ?? "", picked: Bindable(composer).picked, quote: { quote in
            guard composer.take(.quote, quote) else { return model.show(Quote.tooLong, error: true) }
            composer.quoting = nil
        }, close: { composer.quoting = nil }, beside: beside)
    }

    private var threadID: String { store.id }
    private var thread: ThreadSummary? { store.summary }
    /// The machine this thread is on, once it can't be reached (not while it's still connecting:
    /// the banner would come and go with every reconnect).
    private var unreachable: HostLink? {
        guard let link = model.link(for: threadID) else { return nil }
        return link.away ? link : nil
    }

    var body: some View {
        let t = thread
        TranscriptList(store: store, composer: composer, working: t?.runState == .working,
                       projectName: t?.project?.name ?? "Project", retryModels: retryModels(t))
            .equatable()
            .environment(\.projectHue, t?.project?.hue)
            .environment(\.liveThreadID, threadID)
            // Beside an iPad's sidebar, the split view's one backdrop shows through (a side chat, in its
            // sheet, keeps its own).
            .background(RidgeBackdrop(surface: .thread, yields: side == nil))
            .clearsColumn()
            .safeAreaBar(edge: .top, spacing: 0) {
                let link = unreachable
                // A bot's name under the bar: not beside the list of bots, whose bar has it.
                let named = bot != nil && botBeside == 0
                if (bot == nil && t != nil) || link != nil || named {
                    VStack(spacing: bot == nil ? 6 : 8) {
                        // A bot's chat has the bot's name where a thread says how it stands, and
                        // first: the bot in the bar stands on it.
                        if let bot, named { BotNameplate(seat: bot) }
                        // The machine's own banner, as the list has it: what's wrong, and Try now. Not
                        // while the composer says it, with what became of the message.
                        if let link, composer.held == nil {
                            ConnectionBanner(state: link.bannerState, detail: link.bannerWords, host: link.name,
                                             retry: { model.retryNow(link) }, wake: model.wakeAction(link), pairAgain: { model.pairAgain(link) },
                                             opensSettings: link.bannerOpensSettings, notLetIn: link.notLetIn, floats: true)
                        }
                        if bot == nil, let t { ThreadStatusStrip(thread: t, hasMenu: side == nil) }
                    }
                    .padding(.horizontal, 14)
                    .padding(.top, named ? -BotChatBar.lift : 6)
                    .padding(.bottom, 6)
                    .readableWidth(extra: 40)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { stripHeight = $0 }
                }
            }
            // The thread's controls are in the message box, on its glass: under the box the page
            // shows through as it does under any glass.
            .glassFoot(overArt: true) {
                ComposerArea(store: store, composer: composer, room: room - (t == nil ? 0 : stripHeight),
                             newPromptSent: { composer.newPrompt = $0 },
                             // A side chat has none of its own.
                             offersSide: side == nil && model.serves(.sideChat, on: threadID),
                             openSide: { sideChat = $0 }, asks: bot?.bot?.name)
                    .readableWidth(extra: 40)
            }
            // Between the title bar and the keyboard (or the screen's foot): what the requests
            // over the composer may take, the strip under the title kept clear.
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { room = $0 }
            // Words of an answer to ask about: beside the thread where both fit, else a sheet. (An
            // `inspector` here had the navigation bar lay itself out without end, open or not.)
            .safeAreaInset(edge: .trailing, spacing: 0) {
                if quotePlace == .beside, composer.quoting != nil {
                    quotePicker(beside: true)
                        .frame(width: 380)
                        .transition(.move(edge: .trailing))
                }
            }
            .animation(.smooth(duration: 0.25), value: composer.quoting != nil)
            .modifier(RoomForQuotes(composer: composer, place: quotePlace))
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
            // Not in the Mac's list any more (deleted or archived there): nothing here can be sent.
            .overlay {
                if gone { MissingThread(machine: model.link(for: threadID)?.name) { leave() } }
            }
            .task(id: t == nil) {
                guard side == nil, t == nil else {
                    gone = false
                    sawRow = t != nil || sawRow
                    return
                }
                // It was there only for what was turned down here (Muse asking to start it), and
                // went with the answer: back, with nothing to explain.
                if sawRow, store.turnedDown { leave(); return }
                // It was listed and isn't now: deleted or archived.
                if sawRow { gone = true; return }
                // Never seen: the list may not have come yet (a notification opened this first), or
                // the thread is one the Mac no longer has and sends nothing for.
                for _ in 0..<15 {
                    try? await Task.sleep(for: .seconds(1))
                    if Task.isCancelled || thread != nil { return }
                    if model.link(for: threadID)?.listed == true, !store.loaded { gone = true; return }
                }
            }
            .navigationTitle(bot?.bot?.name ?? t?.title ?? "Thread")
            .navigationSubtitle(bot == nil ? subtitle : "")
            .navigationBarTitleDisplayMode(.inline)
            // Beside the list of bots, the bar's own words say whose chat it is.
            .toolbar(removing: bot != nil && botBeside > 0 ? .title : nil)
            // On an iPhone the thread has the screen; beside a sidebar (an iPad) the tabs stay in reach.
            .toolbarVisibility(sizeClass == .regular ? .automatic : .hidden, for: .tabBar)
            .toolbar { toolbar }
            // (A side chat is a sheet over the sidebar and the thread alike.)
            .bringsSidebarBack(side == nil)
            .alert("Rename thread", isPresented: $renaming) {
                TextField("Title", text: $newTitle)
                Button("Rename") {
                    let title = newTitle.trimmingCharacters(in: .whitespacesAndNewlines)
                    if !title.isEmpty { model.threadAction(threadID, .rename(title)) }
                }
                Button("Cancel", role: .cancel) {}
            }
            .confirmationDialog("Archive this thread?", isPresented: $archiving, titleVisibility: .visible) {
                Button("Archive", role: .destructive) { model.threadAction(threadID, .archive, done: "Archived") }
            } message: {
                Text("It leaves your threads on the Mac too.")
            }
            .sheet(isPresented: Binding(get: { composer.quoting != nil && quotePlace == .sheet }, set: { if !$0 { composer.quoting = nil } })) {
                quotePicker(beside: false)
            }
            .sheet(isPresented: $showingGit) { GitSheet(threadID: threadID).grows(from: .git, in: growing) }
            .sheet(isPresented: $showingUsage) { UsageSheet(host: model.link(for: threadID)) }
            .sheet(isPresented: $snoozePicking) { if let t = thread { SnoozePicker(thread: t) } }
            // Over the thread, which stays as it is under it: closed, the reader is where they were.
            .sheet(item: $sideChat) { SideChatSheet(parent: threadID, ask: $0) }
            // One of the agent's own sub-agents, opened from its row or the at-work card.
            .sheet(item: Binding(get: { model.openSubAgent.flatMap { $0.threadId == threadID ? $0 : nil } },
                                 set: { if $0 == nil { model.openSubAgent = nil } })) { SubAgentView(target: $0).asksBeforeSharing() }
            .deleteConfirmation($deleteAsk, model: model) { _ in leave() }
            .sheet(item: $newThread) { request in
                NewThreadSheet(project: request.project, prompt: request.prompt, on: request.link) { model.openRequest = $0 }
            }
            .onChange(of: model.newThreadPrompt) {
                // `/new` was sent: the Mac asks for the new-thread sheet, in this project.
                guard let prompt = model.newThreadPrompt else { return }
                model.newThreadPrompt = nil
                newThread = NewThreadRequest(link: prompt.link, project: prompt.projectId, prompt: composer.newPrompt)
                composer.newPrompt = ""
            }
            .onAppear {
                composer.mode = model.followUpMode
                model.subscribe(threadID, view: view)
                let link = model.link(for: threadID)
                if link?.usage == nil { model.loadUsage(quiet: true, on: link) }
                // Screenshots' sheets are the thread's own, not a side chat's in its sheet.
                guard side == nil else { return }
                switch Launch.sheet {
                case "git": showingGit = true
                case "commands":
                    composer.draft = "/"
                    // A screenshot's, not something typed: not kept for the next launch.
                    model.drafts.clear(threadID)
                case "snooze": snoozePicking = true
                case "quote":
                    // Once the transcript is in: its latest answer.
                    DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
                        if let end = store.items.last(where: { if case .turnEnd = $0.body { true } else { false } }) {
                            composer.quoting = store.responseText(endingAt: end.id)
                        }
                    }
                case "delete":
                    // Once the row is in.
                    DispatchQueue.main.asyncAfter(deadline: .now() + 1) { if let t = thread { model.askToDelete(t, into: $deleteAsk) } }
                case "side":
                    // Once the Mac has said what it serves.
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) { sideChat = SideChatAsk(question: Launch.sideAsk ?? "") }
                case let s? where s.hasPrefix("sub-agent:"):
                    // `-TrekSheet sub-agent:<call>`: one of the agent's own sub-agents, opened.
                    let call = String(s.dropFirst("sub-agent:".count))
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) {
                        model.openSubAgent = SubAgentTarget(threadId: threadID, callId: call, link: nil)
                    }
                default: break
                }
            }
            .onDisappear {
                model.unsubscribe(threadID, view: view)
                // The composer outlives the screen: back here, the picker isn't up again.
                composer.quoting = nil
            }
    }

    /// The models a turn can be retried with: the thread's agent's others.
    private func retryModels(_ t: ThreadSummary?) -> [ModelOption] {
        guard let t else { return [] }
        let agent = model.link(for: threadID)?.agents.first { $0.key == t.agent.key }
        let current = ModelNaming.current(t.model, agent: agent)?.id
        return (agent?.models ?? []).filter { m in current.map { !ModelNaming.same($0, m.id) } ?? true }
    }

    private var subtitle: String {
        guard let t = thread else { return "" }
        if side != nil { return ["Side chat", t.modelLabel].compactMap { $0 }.joined(separator: " · ") }
        if t.parentId != nil { return ["Sub-agent", t.modelLabel].compactMap { $0 }.joined(separator: " · ") }
        return [t.project?.name, t.branch].compactMap { $0 }.joined(separator: " · ")
    }

    /// The Git button, for a thread whose folder git serves. A thread in no project works in a
    /// chat folder of its own: the Mac sends it no branch or git state, and an older Mac that
    /// did refuses its git requests (the sheet says so, then the button goes).
    private func offersGit(_ t: ThreadSummary) -> Bool {
        (t.git != nil || t.branch != nil) && model.gitUnavailable[.thread(threadID)]?.refused != true
    }

    @ToolbarContentBuilder
    private var toolbar: some ToolbarContent {
        if let side {
            // In its sheet: closed, and another started. What moves a thread around the list
            // (pin, settle, snooze, archive) isn't a side chat's: no list holds it.
            ToolbarItem(placement: .cancellationAction) {
                Button("Done", systemImage: "xmark") { side.close() }
            }
            .plainInBar()
            ToolbarItem(placement: .topBarTrailing) {
                Button("New side chat", symbol: TrekSymbol.newThread) { side.startNew() }
                    .accessibilityHint("This one stays on your Mac, in the Side Chat panel's history")
            }
            .plainInBar()
        } else if let bot {
            BotChatBar(seat: bot, beside: botBeside)
        } else {
            threadToolbar
        }
    }

    @ToolbarContentBuilder
    private var threadToolbar: some ToolbarContent {
        if let t = thread, offersGit(t) {
            ToolbarItem(placement: .topBarTrailing) {
                Button { showingGit = true } label: { GitButtonLabel(changed: t.git?.changed ?? 0) }
            }
            .matchedTransitionSource(id: GrowingSheet.git, in: growing)
            .plainInBar()
            ToolbarSpacer(.fixed, placement: .topBarTrailing)
        }
        ToolbarItem(placement: .topBarTrailing) {
            ThreadMenu(shown: thread.map { ThreadMenu.Shown($0, model: model) }, thread: thread,
                       usage: { showingUsage = true },
                       cost: { showingCost = true },
                       side: { sideChat = SideChatAsk() },
                       pickSnooze: { snoozePicking = true },
                       rename: {
                           newTitle = thread?.title ?? ""
                           renaming = true
                       },
                       archive: { archiving = true },
                       delete: { if let t = thread { model.askToDelete(t, into: $deleteAsk) } })
                .equatable()
                // The menu's Cost row: its details come out of the button the menu was under.
                .popover(isPresented: $showingCost) {
                    ContextCostDetail(context: thread?.context, cost: thread?.cost, threadID: threadID).asCostPopover()
                }
        }
        .plainInBar()
    }
}

// MARK: Transcript

/// An action under a message or a turn.
enum RowAction {
    case copy(String)
    case copyResponse(end: String)
    /// Pick words of an answer, to go with the next message: of this text, or of a turn's.
    case quote(String)
    case quoteResponse(end: String)
    /// Words selected in an answer, quoted at once or consulted about.
    case words(WordsAction, Quote)
    case undo(end: String)
    case retry(end: String, model: ModelOption?)
    case fork(item: String)
    case rewind(user: String, edit: Bool)
    /// The restatement was right: send the go-ahead (with what the asking message held back).
    case goAhead(String)
    /// It wasn't: the keyboard comes up to say what was meant.
    case correct
}

/// An action that changes the conversation and the files, waiting for the user to confirm it.
private struct Confirmation: Identifiable {
    var action: TurnAction
    var item: String
    var model: ModelOption?
    /// Edit: rewind, then bring up the keyboard.
    var edit = false
    var id: String { "\(action)-\(item)-\(model?.id ?? "")" }

    var title: String {
        switch action {
        case .undo: "Undo this turn?"
        case .retry: model.map { "Retry with \($0.label)?" } ?? "Retry this turn?"
        case .rewind: edit ? "Edit this message?" : "Rewind to this message?"
        case .fork: "Fork from here?"
        }
    }

    var message: String {
        switch action {
        case .undo: "Your message and everything after it go; the message waits in the composer."
        case .retry: "The answer goes, and your message is sent again."
        case .rewind: edit ? "Back to before this message, to change it and send it again." : "Back to before this message; it waits in the composer."
        case .fork: ""
        }
    }

    var verb: String {
        switch action {
        case .undo: "Undo"
        case .retry: "Retry"
        case .rewind: edit ? "Edit" : "Rewind"
        case .fork: "Fork"
        }
    }
}

private struct TranscriptList: View, nonisolated Equatable {
    // Read by `==`, which SwiftUI may call off the main thread: nothing it compares is isolated.
    nonisolated let store: ThreadStore
    let composer: ComposerState
    nonisolated(unsafe) var working: Bool
    nonisolated(unsafe) var projectName: String
    nonisolated(unsafe) var retryModels: [ModelOption]

    @Environment(AppModel.self) private var model
    @Environment(\.projectHue) private var projectHue
    @Environment(\.liveThreadID) private var liveThreadID
    @Environment(\.trekCalm) private var calm
    @Environment(\.compactRows) private var compact
    @Environment(\.openThread) private var openThread
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    @Environment(\.isBotChat) private var botChat
    @State private var groupOpen: [String: Bool] = [:]
    /// Each changes card's folded folders, by item.
    @State private var folded: [String: Set<String>] = [:]
    @State private var confirming: Confirmation?
    /// Far enough above the latest that the jump-down button is out.
    @State private var awayFromBottom = false
    @MotionAllowed private var motion
    @State private var scroller = TranscriptScroller()

    nonisolated static func == (a: TranscriptList, b: TranscriptList) -> Bool {
        a.store === b.store && a.working == b.working && a.projectName == b.projectName && a.retryModels == b.retryModels
    }

    var body: some View {
        // The list itself is UIKit (`TranscriptCollection`): it keeps the reader's place as rows
        // are measured, earlier pages land and answers grow. SwiftUI says what the rows are.
        GeometryReader { geo in
            TranscriptCollection(rows: rows, generation: store.generation, store: store,
                                 environment: TranscriptEnvironment(model: model, projectHue: projectHue, liveThreadID: liveThreadID,
                                                                    calm: calm, compact: compact, openThread: openThread,
                                                                    dynamicTypeSize: dynamicTypeSize, botChat: botChat),
                                 scroller: scroller,
                                 loadEarlier: { [model, store] in model.loadEarlier(store.id) },
                                 edges: { e in if e.awayFromBottom != awayFromBottom { awayFromBottom = e.awayFromBottom } },
                                 insets: geo.safeAreaInsets)
            // Under the bars, the composer and the keyboard, as a scroll view is: its insets keep
            // the rows clear of them.
            .ignoresSafeArea(.all, edges: .vertical)
            // Under the title, which is words on the page with no glass of its own (from the bar's
            // foot, where this view begins, up to the top of the screen).
            TitleGround()
                .frame(height: geo.safeAreaInsets.top + TitleGround.under)
                .offset(y: -geo.safeAreaInsets.top)
        }
        // A thread with nothing in it: said over the list (as a row of its own, going as the first
        // message came in, it upset the list's batch updates).
        .overlay {
            if store.nothingYet, !working { TranscriptEmpty().allowsHitTesting(false) }
        }
        // Jump back to the latest when the transcript has been left behind.
        .overlay(alignment: .bottomTrailing) {
            Group {
                if awayFromBottom {
                    Button {
                        scroller.scrollToLatest()
                    } label: {
                        Image(systemName: "arrow.down")
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundStyle(Trek.foreground.opacity(0.85))
                            .frame(width: 40, height: 40)
                            .contentShape(Circle())
                    }
                    .buttonStyle(.plain)
                    .glassEffect(.regular.interactive(), in: .circle)
                    .glassRim(Circle())
                    .accessibilityLabel("Jump to the latest")
                    .padding(.trailing, 14)
                    .padding(.bottom, 12)
                    .transition(motion ? .scale(scale: 0.6).combined(with: .opacity) : .opacity)
                }
            }
            .animation(.glass(motion), value: awayFromBottom)
        }
        // A Mac that says which files restoring puts back: the Mac's confirmation, with them.
        .sheet(item: Binding(get: { previewing ? confirming : nil }, set: { if $0 == nil { confirming = nil } })) { c in
            ConfirmSheet(title: c.title, message: c.message, verb: c.verb, threadID: store.id, itemID: c.item, action: c.action,
                         agentName: store.summary?.agent.name ?? "The agent") { restore in run(c, restoreFiles: restore) }
        }
        .confirmationDialog(confirming?.title ?? "", isPresented: Binding(get: { confirming != nil && !previewing }, set: { if !$0 { confirming = nil } }),
                            titleVisibility: .visible, presenting: confirming) { c in
            Button("\(c.verb) and restore files", role: .destructive) { run(c, restoreFiles: true) }
            Button("\(c.verb), keep files") { run(c, restoreFiles: false) }
            Button("Cancel", role: .cancel) {}
        } message: { c in
            Text(c.message)
        }
    }

    /// The Mac lists the files an undo, retry or rewind puts back (`turn_preview`).
    private var previewing: Bool { model.serves(.turnPreview, on: store.id) }

    /// The list's rows: what's above the transcript, its blocks, and what's under it.
    private var rows: [TranscriptRow] {
        // A secret's request is its card; what a computer says of it is in this app's words.
        let blocks = ServerAskWords.shown(SecretWords.shown(store.blocks, waiting: store.summary?.secret), waiting: store.summary?.server)
        // The latest group, turn and message: open, and with their actions out.
        let lastGroup = blocks.last(where: \.isGroup)?.id
        let ends = Set(Block.turnEnds(blocks, open: working))
        let lastTurn = blocks.last { ends.contains($0.id) }?.id
        let lastUser = blocks.last(where: \.isPrompt)?.id
        // The latest turn restated what it was asked: under it, "Is that what you meant?".
        let goAhead = working ? nil : lastTurn.flatMap { RestateCheck.goAhead(blocks, endingAt: $0) }
        // A turn that failed for want of a sign-in: its button is in the footer, under the error.
        let signIn = working ? nil : store.summary.flatMap { model.offeredSignIn($0) }
        // With earlier messages still to come in, its place may be among them.
        let linkTurn = !store.more && model.notesLinks(store.id) ? LinkNote.turn(blocks) : nil
        var rows: [TranscriptRow] = []
        rows.reserveCapacity(blocks.count + 3)
        rows.append(.header(store))
        // A bot's chat says where each day starts, as a chat does.
        let answers = botChat ? BotAnswerActions.byMessage(blocks, ends: ends) : [:]
        let online = botChat && model.link(for: store.id)?.connection == .connected
        var lastDay: String?
        if !store.loaded {
            // Not in the cache, and the machine can't be asked, or was and didn't send it: say so,
            // rather than spin for ever.
            var waiting: LoadingWait?
            if let link = model.link(for: store.id) {
                switch link.connection {
                case .offline, .unauthorized, .identityChanged: waiting = LoadingWait(thread: store.id, machine: link.name, notLetIn: link.notLetIn)
                default:
                    if let why = store.failure { waiting = LoadingWait(thread: store.id, machine: link.name, failure: why) }
                }
            }
            rows.append(.loading(waiting: waiting))
        } else if store.more {
            rows.append(.earlier(loading: store.loadingEarlier))
        }
        for block in blocks {
            let open = groupOpen[block.openKey] ?? ((block.id == lastGroup && working) || Launch.expandAll)
            var row = BlockRow(block: block, threadID: store.id, projectName: projectName,
                               expanded: open,
                               folded: folded[block.id] ?? [],
                               endsTurn: ends.contains(block.id),
                               latest: block.id == lastTurn || block.id == lastUser,
                               busy: working, retryModels: retryModels,
                               toggle: { groupOpen[block.openKey] = !open },
                               fold: { folded[block.id] = $0 },
                               act: perform)
            if block.id == lastTurn, block.isTurnEnd { row.goAhead = goAhead }
            row.linkNote = block.id == linkTurn
            if let signIn, block.id == blocks.last?.id { row.signIn = signIn }
            row.botOnline = online
            row.botAnswer = answers[block.id]
            if botChat, case .user(let text, _, let at?, _) = block.kind, !WakeNote.isWake(text) {
                let day = BotTalkRows.day(at, now: .now, calendar: .current)
                if day != lastDay { (row.day, lastDay) = (day, day) }
            }
            // A long answer goes in as parts, a few paragraphs each: laid out a part at a time as
            // the reader comes to it, not several screens at once. Not while it's being written.
            if case .assistant(let text, false) = block.kind, let parts = AnswerPart.split(text, key: block.id, version: block.version) {
                for part in parts {
                    var r = row
                    r.part = part
                    r.endsTurn = row.endsTurn && part.index == parts.count - 1
                    rows.append(.block(r))
                }
            } else {
                rows.append(.block(row))
            }
        }
        rows.append(.footer(store))
        return rows
    }

    private func perform(_ action: RowAction) {
        switch action {
        case .copy(let text):
            UIPasteboard.general.string = text
            model.show("Copied")
        case .copyResponse(let end):
            let text = store.responseText(endingAt: end)
            guard !text.isEmpty else { return model.show("Nothing to copy in this turn") }
            UIPasteboard.general.string = text
            model.show("Copied the response")
        case .quote(let text):
            composer.quoting = text
        case .quoteResponse(let end):
            let text = store.responseText(endingAt: end)
            guard !text.isEmpty else { return model.show("Nothing to quote in this turn") }
            composer.quoting = text
        case .words(let what, let quote):
            if !composer.take(what, quote) { model.show(Quote.tooLong, error: true) }
        case .undo(let end):
            confirming = Confirmation(action: .undo, item: end)
        case .retry(let end, let m):
            confirming = Confirmation(action: .retry, item: end, model: m)
        case .rewind(let user, let edit):
            confirming = Confirmation(action: .rewind, item: user, edit: edit)
        case .goAhead(let text):
            let link = model.link(for: store.id)
            guard link?.connection == .connected else { return model.show(AppModel.notConnected(link), error: true) }
            model.send(text, to: store.id, mode: nil)
        case .correct:
            composer.focusRequest += 1
        case .fork(let item):
            model.turnAction(store.id, item: item, .fork)
        }
    }

    private func run(_ c: Confirmation, restoreFiles: Bool) {
        let composer = composer
        model.turnAction(store.id, item: c.item, c.action, model: c.model?.id, restoreFiles: restoreFiles) { text in
            composer.put(text)
            if c.edit { composer.focusRequest += 1 }
        }
    }
}

/// Over a thread the Mac doesn't list any more.
struct MissingThread: View {
    var machine: String?
    var back: () -> Void

    var body: some View {
        ContentUnavailableView {
            Label("This thread is gone", symbol: TrekSymbol.inbox)
        } description: {
            Text("\(machine ?? "Your Mac") doesn't list it any more. It was deleted or archived there.")
        } actions: {
            Button("Back to threads", action: back).buttonStyle(.content)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(PageGround())
    }
}

/// A transcript that can't be fetched: which thread, and the machine it's on.
nonisolated struct LoadingWait: Hashable {
    var thread: String
    var machine: String
    /// The machine is connected and the transcript still didn't come: why (it refused, or never
    /// answered). Nil: the machine can't be reached.
    var failure: String? = nil
    /// The machine answers, and won't let this phone in for now.
    var notLetIn = false
}

/// Where the spinner would be when the transcript isn't on this iPhone and its machine can't be
/// reached, or didn't send it: what's wrong, and a way to try again.
struct TranscriptWaiting: View {
    var wait: LoadingWait
    @Environment(AppModel.self) private var model

    var body: some View {
        VStack(spacing: 10) {
            Image(symbol: wait.failure == nil && !wait.notLetIn ? "wifi.exclamationmark" : TrekSymbol.alert)
                .font(.system(size: 28, weight: .regular))
                .foregroundStyle(Trek.muted)
                .accessibilityHidden(true)
            if let why = wait.failure {
                Text("Couldn't load this thread").font(.ui(.headline))
                Text(why)
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
                    .multilineTextAlignment(.center)
                Button("Try again") { model.retryLoad(wait.thread) }
                    .buttonStyle(.content)
                    .padding(.top, 4)
            } else {
                Text(wait.notLetIn ? "Not let in yet" : "Can't reach \(wait.machine)").font(.ui(.headline))
                Text("This thread isn't kept on this \(ThisDevice.noun) yet. It opens as soon as \(wait.machine) \(wait.notLetIn ? "lets it in" : "is back").")
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
                    .multilineTextAlignment(.center)
                if let link = model.link(for: wait.thread) {
                    Button("Try now") { model.retryNow(link) }
                        .buttonStyle(.content)
                        .padding(.top, 4)
                }
            }
        }
        .padding(.horizontal, 32)
        .padding(.top, 70)
        .frame(maxWidth: .infinity)
        .accessibilityElement(children: .contain)
    }
}

/// Where the transcript would be, when the thread has nothing in it yet.
struct TranscriptEmpty: View {
    var body: some View {
        VStack(spacing: 10) {
            Image(symbol: TrekSymbol.threads)
                .font(.system(size: 28, weight: .regular))
                .foregroundStyle(Trek.muted)
                .accessibilityHidden(true)
            Text("Nothing here yet").font(.ui(.headline))
            Text("Messages and the agent's work show up here.")
                .font(.ui(.subheadline))
                .foregroundStyle(Trek.muted)
                .multilineTextAlignment(.center)
        }
        .padding(.horizontal, 32)
        .frame(maxWidth: .infinity)
        .accessibilityElement(children: .combine)
    }
}

/// One row of the transcript's list: what's above the transcript (where this thread came from),
/// the spinner or marker for earlier items, a block, and what's under it (who's working).
enum TranscriptRow: View, nonisolated Equatable, Identifiable {
    case header(ThreadStore)
    /// The transcript isn't in yet; `waiting`: the machine it comes from can't be reached.
    case loading(waiting: LoadingWait?)
    case earlier(loading: Bool)
    case block(BlockRow)
    case footer(ThreadStore)

    var id: String {
        switch self {
        case .header: "~header"
        case .loading: "~loading"
        case .earlier: "~earlier"
        case .block(let r): r.part.map { "\(r.block.id)#\($0.index)" } ?? r.block.id
        case .footer: "~footer"
        }
    }

    /// What the row says, the same for as long as it's there, whatever its id: ids are places in
    /// the transcript, and stand for other rows once some before them have gone.
    var says: String {
        guard case .block(let r) = self else { return id }
        switch r.block.kind {
        case .user(let text, _, let at, _): return "user \(at ?? 0) \(text.prefix(80))"
        case .assistant(let text, _): return "answer \(r.part?.index ?? 0) \(text.prefix(48))"
        case .group(let items):
            if let call = r.block.firstCall { return "group \(call)" }
            for case .reasoning(let text) in items.map(\.body) where !text.isEmpty { return "thought \(text.prefix(48))" }
            return "thought"
        case .turnEnd(_, let at): return "end \(at ?? 0)"
        case .subAgent(let call): return "agent \(call.callId)"
        case .notice(let text): return "notice \(text.prefix(48))"
        case .error(let text): return "error \(text.prefix(48))"
        case .limit(let text, _): return "limit \(text.prefix(48))"
        case .handoff(let from, let to): return "handoff \(from) \(to)"
        case .changes(let c): return "changes \(c.files.prefix(8).map(\.path).joined(separator: " ").prefix(200))"
        case .threadLink(let link): return "link \(link.threadId)"
        case .card(let card): return "card \(card.key)"
        case .unsupported: return "unsupported"
        // A request's id is its own.
        case .resolved: return id
        }
    }

    /// An answer: what it says, whole, and what its row's actions go to.
    var answer: (text: String, row: BlockRow)? {
        guard case .block(let r) = self, case .assistant(let text, _) = r.block.kind else { return nil }
        return (text, r)
    }

    /// Above the transcript: goes when earlier items have all come in.
    var isMarker: Bool {
        switch self {
        case .loading, .earlier: true
        default: false
        }
    }

    /// The space above the row: a long answer's parts sit as close as its paragraphs do.
    var gapBefore: CGFloat {
        if case .block(let r) = self, let part = r.part, part.index > 0 { return 10 }
        return 18
    }

    /// Not a block: what's around the transcript.
    var isChrome: Bool {
        switch self {
        case .header, .footer: true
        default: false
        }
    }

    // SwiftUI compares rows off the main thread at times (its async renderer): nothing here
    // may assume the main actor, or the app stops.
    nonisolated static func == (a: TranscriptRow, b: TranscriptRow) -> Bool {
        switch (a, b) {
        case (.header(let x), .header(let y)), (.footer(let x), .footer(let y)): x === y
        case (.loading(let x), .loading(let y)): x == y
        case (.earlier(let x), .earlier(let y)): x == y
        case (.block(let x), .block(let y)): x == y
        default: false
        }
    }

    var body: some View {
        switch self {
        case .header(let store): LineageHeader(store: store)
        case .loading(let waiting):
            if let waiting { TranscriptWaiting(wait: waiting) } else { ProgressView().frame(maxWidth: .infinity).padding(.top, 80) }
        case .earlier(let loading): EarlierMarker(loading: loading)
        case .block(let row): row.equatable()
        case .footer(let store): WorkingFooter(store: store)
        }
    }

    /// `guesses` scaled so that, with `gaps` between them, they come to `whole`.
    nonisolated static func shareOut(_ whole: CGFloat, guesses: [CGFloat], gaps: CGFloat) -> [CGFloat] {
        let room = whole - gaps
        let sum = guesses.reduce(0, +)
        guard room > 0, sum > 0 else { return guesses }
        return guesses.map { $0 * room / sum }
    }

    /// A guess at the row's height before it's drawn: close enough that the scroll bar doesn't
    /// lurch as rows are measured (the reader's place doesn't depend on it).
    func estimatedHeight(width: CGFloat) -> CGFloat {
        let inner = max(120, width - 40)
        // About 8.4 pt a character at the body size.
        let perLine = max(16, Int(inner / 8.4))
        func lines(_ text: some StringProtocol, per: Int) -> CGFloat { CGFloat(max(1, (text.count + per - 1) / per)) }
        switch self {
        case .header, .footer: return 0
        case .loading(let waiting): return waiting == nil ? 100 : 220
        case .earlier: return 28
        case .block(let row):
            var h: CGFloat
            switch row.block.kind {
            case .user(let text, let images, _, _):
                h = 22 + 22 * min(lines(text.prefix(4000), per: perLine - 8), 40) + 26 + (images > 0 ? 90 : 0)
            case .assistant(let text, _):
                h = Self.markdownHeight(row.part?.text ?? text, perLine: perLine)
            case .group(let items):
                h = row.expanded ? 24 + 30 * CGFloat(min(items.count, ToolGroupView.shownAtFirst)) : 22
            case .resolved: h = 90
            case .turnEnd: h = 24
            case .notice, .handoff, .unsupported: h = 22
            case .error(let text), .limit(let text, _): h = 24 + 20 * lines(text, per: perLine)
            case .threadLink: h = 44
            case .subAgent: h = 52
            case .changes(let c): h = 54 + 30 * CGFloat(min(c.files.count, ChangesCard.shownAtFirst))
            case .card(let c): h = 150 + 34 * CGFloat(c.stages.count + c.checks.count + min(c.history.count, 3))
            }
            if row.endsTurn, !row.block.isTurnEnd { h += 30 }
            if row.linkNote { h += 34 }
            return h
        }
    }

    /// Markdown: text lines wrap, code and table lines don't, gaps between blocks.
    private static func markdownHeight(_ text: String, perLine: Int) -> CGFloat {
        var h: CGFloat = 0
        var code = false
        var scanned = 0
        for line in text.split(separator: "\n", omittingEmptySubsequences: false) {
            scanned += line.count
            if scanned > 60_000 { break }
            if line.hasPrefix("```") { code.toggle(); h += 14; continue }
            if code { h += 18; continue }
            if line.isEmpty { h += 10; continue }
            if line.hasPrefix("|") { h += line.contains("---") ? 0 : 32; continue }
            if line.hasPrefix("#") { h += 34; continue }
            h += 24 * CGFloat(max(1, (line.count + perLine - 1) / perLine))
        }
        return max(24, h)
    }
}

/// A stretch of a long answer: whole Markdown blocks (never inside a code fence, a list, a table
/// or display maths), about `target` characters.
nonisolated struct AnswerPart: Equatable {
    var index: Int
    var text: String

    static func == (a: AnswerPart, b: AnswerPart) -> Bool { a.index == b.index && a.text.utf8.count == b.text.utf8.count }

    /// Answers this long or longer are split.
    static let threshold = 2400
    static let target = 1200

    nonisolated(unsafe) private static var cache: [String: [AnswerPart]] = [:]

    /// The parts of `text` (the answer `key` at `version`), or nil when it's short enough whole.
    static func split(_ text: String, key: String, version: Int64) -> [AnswerPart]? {
        guard text.utf8.count >= threshold else { return nil }
        let k = "\(key)@\(version)"
        if let hit = cache[k] { return hit.count > 1 ? hit : nil }
        let parts = cut(text).enumerated().map { AnswerPart(index: $0.offset, text: $0.element) }
        if cache.count > 4000 { cache.removeAll() }
        cache[k] = parts
        return parts.count > 1 ? parts : nil
    }

    /// Cuts at blank lines outside fences and display maths, where the next line doesn't carry
    /// on a list, a quote, a table or indented text.
    nonisolated static func cut(_ text: String, target: Int = 1200) -> [String] {
        let lines = text.split(separator: "\n", omittingEmptySubsequences: false)
        var parts: [String] = []
        var current: [Substring] = []
        var size = 0
        var fence = false, math = false
        var opened: (mark: Character, count: Int)?
        func continues(_ line: Substring) -> Bool {
            let t = line.drop { $0 == " " }
            if line.first == " " || line.first == "\t" || t.hasPrefix(">") || t.hasPrefix("|") { return true }
            if t.hasPrefix("- ") || t.hasPrefix("* ") || t.hasPrefix("+ ") { return true }
            let digits = t.prefix { $0.isNumber }
            return !digits.isEmpty && (t.dropFirst(digits.count).hasPrefix(". ") || t.dropFirst(digits.count).hasPrefix(") "))
        }
        for (i, line) in lines.enumerated() {
            let t = line.trimmingCharacters(in: .whitespaces)
            // A fence closes only on its own kind, at least as long, with nothing after it (a
            // four-backtick block holds three-backtick ones): the cut never falls inside one.
            if let c = t.first, c == "`" || c == "~" {
                let n = t.prefix { $0 == c }.count
                if n >= 3 {
                    if let o = opened {
                        if o.mark == c, n >= o.count, t.dropFirst(n).allSatisfy({ $0 == " " }) { opened = nil }
                    } else {
                        opened = (c, n)
                    }
                }
            }
            fence = opened != nil
            if !fence, t == "$$" || (t.hasPrefix("$$") && !(t.count > 2 && t.hasSuffix("$$"))) { math.toggle() }
            if !fence, !math, t.isEmpty, size >= target, i + 1 < lines.count, !continues(lines[i + 1]),
               lines[(i + 1)...].contains(where: { !$0.trimmingCharacters(in: .whitespaces).isEmpty }) {
                parts.append(current.joined(separator: "\n"))
                current = []
                size = 0
                continue
            }
            current.append(line)
            size += line.utf8.count + 1
        }
        if !current.isEmpty { parts.append(current.joined(separator: "\n")) }
        return parts
    }
}

/// At the top while earlier items exist: a spinner while a page is on its way.
struct EarlierMarker: View {
    var loading: Bool

    var body: some View {
        HStack {
            Spacer()
            if loading {
                ProgressView().controlSize(.small)
            } else {
                Text("Earlier messages").font(.ui(.footnote)).foregroundStyle(Trek.muted.opacity(0.7))
            }
            Spacer()
        }
        .frame(height: 28)
    }
}

/// Under the transcript while the agent works, or its sub-agents do. Observes the thread's row
/// itself, so its ticking activity doesn't redraw the transcript.
struct WorkingFooter: View {
    let store: ThreadStore
    @Environment(\.isBotChat) private var botChat
    @Environment(AppModel.self) private var model

    var body: some View {
        if let t = store.summary {
            let agents = t.subAgents ?? []
            let out = !t.runningSubAgents.isEmpty
            VStack(alignment: .leading, spacing: 12) {
                // While the turn runs, or while what it started is still at it.
                if !agents.isEmpty, store.showsWorking || out {
                    SubAgentsCard(agents: agents)
                        .transition(.opacity.combined(with: .move(edge: .bottom)))
                }
                if store.showsWorking, botChat {
                    // The bot is at it, in the bar above: one quiet line says for how long and at what.
                    BotWorkingLine(since: t.workingSince, activity: t.activity)
                        .padding(.top, 6)
                        .transaction { $0.animation = nil }
                } else if store.showsWorking {
                    WorkingLine(threadID: t.id, agentKey: t.agent.logo ?? t.agent.key, since: t.workingSince, activity: t.activity,
                                model: t.modelLabel, subAgents: (t.runningSubAgents.count, agents.count))
                        .padding(.top, 2)
                        .transaction { $0.animation = nil }
                } else if store.loaded, let offer = model.offeredSignIn(t) {
                    TurnSignInRow(threadID: t.id, offer: offer)
                }
            }
            .animation(.snappy(duration: 0.25), value: agents.isEmpty)
        }
    }
}

/// One block of the transcript. Equatable on its values (the block compares by id and seqs), so
/// the list redraws only the rows that changed.
struct BlockRow: View, nonisolated Equatable {
    // Read by `==`, which SwiftUI may call off the main thread: the compared fields are plain
    // values, marked so the comparison needn't assume the main actor.
    nonisolated(unsafe) var block: Block
    var threadID: String
    nonisolated(unsafe) var projectName: String
    nonisolated(unsafe) var expanded: Bool
    nonisolated(unsafe) var folded: Set<String>
    /// An error, limit or notice a turn stopped with: the turn's actions go under it.
    nonisolated(unsafe) var endsTurn: Bool
    /// The latest turn or message: its actions are out.
    nonisolated(unsafe) var latest: Bool
    /// A turn is running: the actions that need the Mac idle are off.
    nonisolated(unsafe) var busy: Bool
    nonisolated(unsafe) var retryModels: [ModelOption]
    var toggle: () -> Void
    var fold: (Set<String>) -> Void
    var act: (RowAction) -> Void
    /// One stretch of a long answer (it's drawn, and measured, a part at a time).
    nonisolated(unsafe) var part: AnswerPart? = nil
    /// The latest turn restated its request: "Is that what you meant?", and this go-ahead.
    nonisolated(unsafe) var goAhead: String? = nil
    /// Under this turn, once in the thread: opening links comes with Plus.
    nonisolated(unsafe) var linkNote = false
    /// The sign-in offered under this error, which says so in place of its last line.
    nonisolated(unsafe) var signIn: TurnSignIn? = nil
    /// In a bot's chat, the day this message starts ("Today"): said on a line over it.
    nonisolated(unsafe) var day: String? = nil
    nonisolated(unsafe) var botOnline = false
    nonisolated(unsafe) var botAnswer: BotAnswerActions? = nil
    @Environment(\.isBotChat) private var botChat

    nonisolated static func == (a: BlockRow, b: BlockRow) -> Bool {
        a.block == b.block && a.part == b.part && a.expanded == b.expanded && a.folded == b.folded && a.endsTurn == b.endsTurn
            && a.latest == b.latest && a.day == b.day && a.botOnline == b.botOnline && a.botAnswer == b.botAnswer
            && a.busy == b.busy && a.projectName == b.projectName && a.retryModels == b.retryModels && a.goAhead == b.goAhead && a.linkNote == b.linkNote && a.signIn == b.signIn
    }

    var body: some View {
        if endsTurn, !block.isTurnEnd {
            VStack(alignment: .leading, spacing: 6) {
                content
                TurnActions(end: block.itemID, secs: nil, at: nil, latest: latest, busy: busy, models: retryModels, act: act)
            }
        } else {
            content
        }
    }

    @ViewBuilder
    private var content: some View {
        switch block.kind {
        case .user(let text, let images, let at, let aside):
            if WakeNote.isWake(text) {
                // Trek waking the agent with what its sub-agents came back with: a note, folded.
                WakeRow(text: text)
            } else {
                // As written: what Trek added for the agent (a consult, a restatement) is a line
                // under the bubble.
                let parts = MessageParts.of(text)
                // Files it ends with (`@/…/uploads/iPhone … clip.mov`): by name under the bubble, or
                // playing there for a video, not as a path in it.
                let attached = MessageFiles.split(parts.said)
                let files = attached.files.filter { !block.extras.videos.contains($0) }
                VStack(alignment: .trailing, spacing: 4) {
                    if botChat, let day { BotDayLine(words: day) }
                    ForEach(parts.quotes.indices, id: \.self) { i in
                        HStack(spacing: 6) {
                            Image(symbol: TrekSymbol.quote).foregroundStyle(Trek.muted)
                            Text(verbatim: parts.quotes[i]).lineLimit(2)
                        }
                        .font(.ui(.footnote))
                        .padding(.horizontal, 10).padding(.vertical, 6)
                        .overlay(RoundedRectangle(cornerRadius: Trek.corner(.control)).strokeBorder(Trek.border, lineWidth: 0.5))
                    }
                    if !attached.text.isEmpty || images > 0 || (attached.files.isEmpty && parts.quotes.isEmpty) {
                        UserBubble(text: attached.text, images: images, threadID: threadID, itemID: block.itemID)
                            .modifier(BotMessageMenu(on: botChat) {
                                if !parts.copied.isEmpty {
                                    Button("Copy", systemImage: "doc.on.doc") { act(.copy(parts.copied)) }
                                }
                                if botOnline && !aside {
                                    if !busy {
                                        Button("Edit", symbol: TrekSymbol.rename) { act(.rewind(user: block.itemID, edit: true)) }
                                        Button("Rewind to here", symbol: TrekSymbol.rewind) { act(.rewind(user: block.itemID, edit: false)) }
                                    }
                                    Button("Fork from here", symbol: TrekSymbol.fork) { act(.fork(item: block.itemID)) }
                                }
                            })
                    }
                    if !block.extras.videos.isEmpty {
                        AttachedVideos(paths: block.extras.videos, threadID: threadID)
                    }
                    if !files.isEmpty { MessageFileChips(paths: files) }
                    MessageNotes(parts: parts, threadID: threadID)
                    MessageActions(item: block.itemID, text: parts.copied, at: at, latest: latest, busy: busy, aside: aside, act: act)
                }
            }
        case .assistant(let text, let streaming):
            let answerText = MarkdownText(text: part?.text ?? text, live: streaming).equatable()
            if botChat {
                answerText.modifier(BotMessageMenu(on: true) {
                    Button("Copy", systemImage: "doc.on.doc") { act(.copy(text)) }
                    Button("Quote", symbol: TrekSymbol.quote) { act(.quote(text)) }
                    if botOnline, let answer = botAnswer {
                        if !busy && answer.hasPrompt {
                            Button("Try again", symbol: TrekSymbol.retry) { act(.retry(end: answer.end, model: nil)) }
                            Button("Undo this turn", symbol: TrekSymbol.undo) { act(.undo(end: answer.end)) }
                        }
                        Button("Fork from here", symbol: TrekSymbol.fork) { act(.fork(item: answer.end)) }
                    }
                })
            } else {
                answerText.textSelection(.enabled)
                    .environment(\.answerWords, AnswerWordsTarget(threadID: threadID) { act(.words($0, $1)) })
            }
        case .group(let items):
            ToolGroupView(items: items, expanded: expanded, toggle: toggle)
        case .resolved(let item):
            ResolvedRequestRow(item: item)
        case .turnEnd(let secs, let at):
            VStack(alignment: .leading, spacing: 2) {
                TurnActions(end: block.itemID, secs: secs, at: at, latest: latest, busy: busy, models: retryModels,
                            verified: block.extras.verified, act: act)
                if let goAhead {
                    RestateCheckRow(yes: { act(.goAhead(goAhead)) }, no: { act(.correct) })
                }
                if linkNote { PlusRow(feature: .webPages, words: "Opening links comes with Trek Plus") }
            }
        case .notice(let text):
            // Its marks read as on the Mac: "**Compacted**" came with its asterisks.
            Label { RichText(markdown: text, size: 15, style: .subheadline) } icon: { Image(symbol: TrekSymbol.about) }
                .font(.ui(.subheadline)).foregroundStyle(Trek.muted)
        case .unsupported:
            // Something a newer Mac sends that this app can't draw: said, not left out.
            Label(Block.unsupportedText, symbol: TrekSymbol.update)
                .font(.ui(.subheadline))
                .foregroundStyle(Trek.muted.opacity(0.8))
        case .error(let text):
            Label {
                Text(signIn?.without(text) ?? text)
            } icon: {
                Image(symbol: TrekSymbol.warning)
            }
            .font(.ui(.subheadline))
            .foregroundStyle(Trek.failed)
            .padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Trek.failed.opacity(0.08), in: RoundedRectangle(cornerRadius: Trek.corner(.card), style: .continuous))
        case .limit(let text, let resets):
            Label {
                VStack(alignment: .leading, spacing: 2) {
                    Text(text)
                    if let resets {
                        Text("Resets \(Date(timeIntervalSince1970: Double(resets) / 1000), style: .relative)").font(.ui(.footnote))
                    }
                }
            } icon: {
                Image(symbol: TrekSymbol.usage)
            }
            .font(.ui(.subheadline))
            .foregroundStyle(Trek.caution)
        case .handoff(let from, let to):
            HandoffRow(from: from, to: to, fromAgent: block.extras.fromAgent, toAgent: block.extras.toAgent)
        case .threadLink(let link):
            ThreadLinkRow(link: link)
        case .subAgent(let call):
            SubAgentCallRow(call: call, threadID: threadID)
        case .changes(let changes):
            ChangesCard(changes: changes, threadID: threadID, itemID: block.id, rootName: projectName,
                        folded: Binding(get: { folded }, set: { fold($0) }),
                        showsAll: Binding(get: { expanded }, set: { if $0 != expanded { toggle() } }))
        case .card(let card):
            TranscriptCard(card: card, threadID: threadID)
        }
    }
}

// MARK: Composer and pending requests

/// Above the keyboard: requests waiting on the user, the `/` command picker, and the message box
/// with the thread's notices and settings in it. The only view that reads the draft.
private struct ComposerArea: View {
    let store: ThreadStore
    let composer: ComposerState
    /// The height between the strip under the title and the keyboard (or the screen's foot).
    var room: CGFloat
    var newPromptSent: (String) -> Void
    /// `/side` opens a side chat beside this thread (its Mac serves them, and it isn't one itself).
    var offersSide = false
    var openSide: (SideChatAsk) -> Void = { _ in }
    /// The bot this thread is the chat of: the box asks it by name.
    var asks: String? = nil
    @Environment(AppModel.self) private var model
    /// The requests' own height, and that of what's under them (queued, settings, composer).
    @State private var requestsHeight: CGFloat = 0
    @State private var restHeight: CGFloat = 0
    @State private var scroller = RequestScroller()
    /// Requests answered here and on their way to the Mac: a card goes as the tap is felt, not a
    /// round trip later when the Mac's word comes back. One the Mac refuses comes back.
    @State private var answered: Set<String> = []
    /// What the last tap here is felt as: a message going, a turn stopped, a request answered.
    @State private var felt: Felt?
    /// A sub-agent has waited long enough for its request that the card that opens it will do.
    @State private var kidWaited = false
    /// Sub-agents answered from here a moment ago: their parent's row hasn't caught up yet.
    @State private var settling: Set<String> = []
    /// The Compact chip dismissed, by thread: the `lastActive` it was dismissed at.
    @State private var compactDismissed: [String: Int64] = [:]
    /// What's typed into the card for a secret, while it's up.
    @State private var secretEntry = SecretEntry()
    @MotionAllowed private var motion

    private struct Felt: Equatable {
        let id = UUID()
        var feedback: SensoryFeedback
    }

    private var threadID: String { store.id }

    /// A request comes up from behind the composer, a little way and fading in. Answered, it stays
    /// where it is, settles a touch and fades, softening into the transcript its answer joins: it
    /// doesn't slide down through the composer.
    private var requestTransition: AnyTransition {
        guard motion else { return .opacity }
        return .asymmetric(insertion: .offset(y: 24).combined(with: .opacity),
                           removal: .scale(scale: 0.96, anchor: .bottom).combined(with: .opacity).combined(with: .soften))
    }

    /// What the requests may take: the room left over the composer, with a strip of the
    /// transcript still showing above them.
    private var requestRoom: CGFloat { max(140, room - restHeight - 64) }

    var body: some View {
        @Bindable var c = composer
        let thread = store.summary
        let working = thread?.runState == .working
        let query = CommandPicker.query(composer.draft)
        // The Mac's list, with `/side` among Trek's own where it opens a side chat here.
        let listed = offersSide ? SideCommand.adding(to: model.commands[threadID] ?? []) : model.commands[threadID] ?? []
        let commands = query.map { CommandPicker.matches(listed, $0) } ?? []
        let needsKid = thread?.needsThread.flatMap { model.serves(.subAgents, on: threadID) ? $0 : nil }
        let pending = store.pending.filter { !answered.contains($0.id) }
        // A sub-agent's request is read from its own transcript and answered here, as on the Mac.
        let kidStore = needsKid.map { model.store($0) }
        let ask = SubAgentAsk.of(kid: needsKid, own: store.pending, kidPending: kidStore?.pending ?? [], answered: answered,
                                 kidLoaded: kidStore?.loaded ?? false, waited: kidWaited,
                                 settling: needsKid.map(settling.contains) ?? false,
                                 secret: needsKid.flatMap { model.thread($0)?.secret }, ownSecret: thread?.secret != nil || thread?.server != nil,
                                 server: needsKid.flatMap { model.thread($0)?.server })
        let secret = secretCard(thread, ask)
        let server = serverCard(thread, ask)
        // A card waits on the user here, over the box.
        let cardUp = ask.pins || !pending.isEmpty || secret != nil || server != nil
        VStack(spacing: 10) {
            if cardUp {
                // Requests can be taller than the screen (many questions, each with its options):
                // they scroll on their own, under the strip and over the composer, and the field
                // being typed in comes into view over the keyboard.
                ScrollViewReader { proxy in
                    ScrollView {
                        VStack(spacing: 10) {
                            if let kid = needsKid {
                                switch ask {
                                case .cards(let asked):
                                    SubAgentAskLine(threadID: kid)
                                        .transition(requestTransition)
                                    ForEach(asked) { item in
                                        PendingRequestCard(item: item, agentName: kidStore?.summary?.agent.name ?? "The sub-agent",
                                                           threadID: kid) { response in
                                            if let rid = Self.requestId(item) { answer(item.id, requestId: rid, response, in: kid) }
                                        }
                                        .transition(requestTransition)
                                    }
                                case .secret, .server:
                                    SubAgentAskLine(threadID: kid)
                                        .transition(requestTransition)
                                case .open:
                                    SubAgentNeedsCard(threadID: kid, needs: thread?.needs)
                                        .transition(requestTransition)
                                case .none, .waiting:
                                    EmptyView()
                                }
                            }
                            ForEach(pending) { item in
                                // In a bot's chat it's the bot that asks, by its name.
                                PendingRequestCard(item: item, agentName: asks ?? thread?.agent.name ?? "The agent", threadID: threadID) { response in
                                    if let rid = Self.requestId(item) { answer(item.id, requestId: rid, response) }
                                }
                                .transition(requestTransition)
                            }
                            if let server {
                                ServerAskCard(ask: server.ask, threadID: server.threadID)
                                    .id(server)
                                    .transition(requestTransition)
                            }
                            // After the requests answered with a tap, as it's typed.
                            if let secret {
                                let tid = secret.threadID
                                SecretCard(ask: secret.ask, agentName: model.thread(tid)?.agent.name ?? "The agent",
                                           link: model.link(for: tid), served: model.takesSecret(secret.ask, in: tid), entry: secretEntry,
                                           send: { felt = Felt(feedback: .impact(weight: .medium)); model.answerSecret(secretEntry, secret.ask, in: tid, declined: false) },
                                           decline: { felt = Felt(feedback: .impact(weight: .light)); model.answerSecret(secretEntry, secret.ask, in: tid, declined: true) },
                                           pairAgain: { if let link = model.link(for: tid) { model.pairAgain(link) } },
                                           stop: { felt = Felt(feedback: .impact(weight: .medium)); model.interrupt(tid) })
                                    .id(secret.key)
                                    .transition(requestTransition)
                            }
                        }
                        // Room for the cards' shadows, inside what clips them.
                        .padding(.horizontal, 14)
                        .padding(.top, 12)
                        .padding(.bottom, 6)
                        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { requestsHeight = $0 }
                    }
                    .frame(height: min(requestsHeight, requestRoom))
                    // Nothing to scroll, nothing to clip: the cards' shadows end by themselves.
                    .scrollClipDisabled(requestsHeight <= requestRoom)
                    .scrollBounceBehavior(.basedOnSize)
                    .scrollDismissesKeyboard(.interactively)
                    .padding(.horizontal, -14)
                    .padding(.top, -12)
                    .environment(\.requestScroller, scroller)
                    .onAppear { scroller.proxy = proxy }
                }
                .transition(requestTransition)
            }
            // What stays under the requests, measured for the room it leaves them.
            VStack(spacing: 10) {
                // The newest card's chip, as the Mac's composer has it; it waits while a request
                // is pinned here.
                if needsKid == nil, pending.isEmpty, secret == nil, server == nil {
                    CardChipRow(store: store)
                }
                if !commands.isEmpty {
                    CommandPicker(commands: listed, query: query ?? "") { cmd in
                        composer.draft = "/\(cmd.name) "
                    }
                    .transition(.panel(motion))
                }
                // One box. What the thread has to say stands in it as rows, over the words, and
                // its controls in its last row. While a card waits on the user, or a command is
                // being picked, it's one line; a bot's model and what it may do are its own, set
                // where it was made, so its chat's box is one line too.
                let lined = asks != nil || cardUp || !commands.isEmpty
                // What sending does to a card of this thread's own (a sub-agent's approval is
                // answered in its card: the words here go to this thread). A secret's card holds
                // them back whichever of the two asks.
                let note = ReplyNote.of(pending: pending, secret: model.secretNote(over: threadID), server: thread?.server != nil)
                Composer(text: $c.draft.timed("keystroke"), mode: $c.mode, photos: $c.photos, files: $c.files, quoted: !composer.quotes.isEmpty,
                         placeholder: note?.words ?? asks.map { "Ask \($0)" } ?? "Message \(thread?.agent.name ?? "the agent")",
                         brief: note?.brief ?? "Message",
                         working: working, uploads: model.serves(.uploads, on: threadID), uploading: composer.uploading,
                         focusRequest: composer.focusRequest, echoDropped: composer.echoDropped,
                         notices: AnyView(notices(thread, working: working, asked: !pending.isEmpty, held: secret != nil || server != nil,
                                                  picking: !commands.isEmpty)),
                         waits: notice != nil,
                         // One bar, there whatever the box shows: the sheets it opens (the model
                         // picker a notice's "Switch…" asks for, the consult sheet) are its own,
                         // and a card coming up must not close one.
                         controls: thread.map {
                             AnyView(ThreadSettingsBar(thread: $0, pickRequest: composer.pickModelRequest,
                                                       consult: $c.consult, consultRequest: composer.consultRequest, showsChips: !lined))
                         },
                         lined: lined,
                         send: send, stop: {
                             felt = Felt(feedback: .impact(weight: .medium))
                             model.interrupt(threadID)
                         })
                    .onChange(of: composer.draft) { _, words in model.typing(threadID, words) }
            }
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { restHeight = $0 }
            // Over the requests: one coming up comes from behind the composer, not across it.
            .zIndex(1)
        }
        .padding(.horizontal, 14)
        .padding(.bottom, 6)
        .padding(.top, 8)
        .animation(.glass(motion), value: pending.map(\.id))
        .animation(.glass(motion), value: thread?.needsThread)
        .animation(.glass(motion), value: ask)
        .animation(.glass(motion), value: secret?.key)
        .animation(.glass(motion), value: server)
        .animation(.glass(motion), value: secretEntry.phase)
        // Another request, or none: what was typed for the last one goes with its card.
        .onChange(of: secret?.key, initial: true) { old, new in
            guard secretEntry.moved(to: new), let name = old?.name else { return }
            let left = model.thread(old?.threadID ?? threadID)
            model.show(left?.runState == .working ? "\(name) was answered somewhere else. What you typed wasn’t sent."
                                                  : "\(name) isn’t needed any more. What you typed wasn’t sent.")
        }
        .animation(.glass(motion), value: thread?.queued)
        .animation(.glass(motion), value: thread?.steers)
        .animation(.glass(motion), value: thread?.runsInBackground)
        .animation(.glass(motion), value: thread?.cutShort)
        .animation(.glass(motion), value: commands.isEmpty)
        .animation(.glass(motion), value: composer.held?.stage)
        // The notices in the message box, each as it comes and goes.
        .animation(.glass(motion), value: [thread?.pause != nil, thread?.offlineWait != nil, thread?.checks?.bar == true,
                                           thread?.pendingSwitch != nil, thread?.museUntil != nil, composer.consult != nil])
        .animation(.glass(motion), value: composer.quotes)
        .sensoryFeedback(trigger: felt) { _, new in new?.feedback }
        // What the Mac has closed needn't be kept back any more.
        .onChange(of: store.pending.map(\.id) + (kidStore?.pending ?? []).map { SubAgentAsk.key($0.id, in: needsKid) }) { _, ids in
            if !answered.isEmpty { answered.formIntersection(ids) }
        }
        // The sub-agent that waits: its transcript is listened to while this thread shows, for
        // the request it carries. Its own screen may have it open too (`AppModel.subscribe`).
        .onAppear { if let kid = needsKid { model.subscribe(kid, as: SubAgentAsk.holder(threadID)) } }
        .onDisappear { if let kid = needsKid { model.unsubscribe(kid, as: SubAgentAsk.holder(threadID)) } }
        .onChange(of: needsKid) { old, new in
            if let old { model.unsubscribe(old, as: SubAgentAsk.holder(threadID)) }
            if let new { model.subscribe(new, as: SubAgentAsk.holder(threadID)) }
        }
        .task(id: needsKid) {
            kidWaited = false
            guard needsKid != nil else { return }
            try? await Task.sleep(for: .seconds(1.2))
            if !Task.isCancelled { kidWaited = true }
        }
        .onChange(of: composer.draft) {
            // (The keyboard putting back the message just sent is undone by the composer itself.)
            // `/` typed at the start: the picker wants the thread's commands (asked again each
            // time, as the agent's may have changed).
            let draft = composer.draft
            if draft == "/" || (CommandPicker.query(draft) != nil && model.commands[threadID] == nil) {
                model.loadCommands(threadID)
            }
        }
    }

    /// What the thread has to say, as rows at the top of the message box, in the Mac's order.
    /// `asked`: a request of the thread's own waits; `held`: a secret's or a connection's card is
    /// up; `picking`: a command is being picked.
    @ViewBuilder
    private func notices(_ thread: ThreadSummary?, working: Bool, asked: Bool, held: Bool, picking: Bool) -> some View {
        @Bindable var c = composer
        VStack(spacing: 0) {
            // What the agent left running in the background, turn or no turn: the Mac's strip.
            if let thread, thread.runsInBackground {
                BackgroundStrip(thread: thread)
                    .transition(.opacity)
            }
            // A large idle thread whose prompt cache has gone: the Mac's Compact chip.
            if let offer = thread?.compactOffer, model.serves(.compactOffer, on: threadID),
               model.serves(.contextCard, on: threadID), !asked, !held, !working {
                TimelineView(.periodic(from: .now, by: 15)) { ctx in
                    if offer.shows(at: ctx.date, dismissed: compactDismissed[threadID]) {
                        CompactChip(threadID: threadID, offer: offer) { compactDismissed[threadID] = offer.lastActive }
                            .transition(.opacity)
                    }
                }
            }
            if let steers = thread?.steers, !steers.isEmpty {
                SteersStrip(threadID: threadID, steers: steers)
                    .transition(.opacity)
            }
            if let queued = thread?.queued, !queued.isEmpty, model.serves(.queueAction, on: threadID) {
                QueuedStrip(threadID: threadID, queued: queued) { text in
                    composer.add(text)
                    composer.focusRequest += 1
                }
                .transition(.opacity)
            }
            // Paused at the agent's usage limit: the Mac's limit bar.
            if let thread, let pause = thread.pause, thread.runState != .working {
                LimitBar(thread: thread, pause: pause) { composer.pickModelRequest += 1 }
                    .transition(.opacity)
            }
            // The network failed its turn: when the Mac tries again.
            if let thread, let wait = thread.offlineWait, thread.runState != .working {
                OfflineBar(thread: thread, wait: wait)
                    .transition(.opacity)
            }
            // Cut off when Trek closed on the Mac: its offer to carry on.
            if let thread, let cut = thread.cutShort, thread.runState != .working, model.serves(.resumeInterrupted, on: threadID) {
                CutShortBar(thread: thread, cut: cut)
                    .transition(.opacity)
            }
            // A pull request it opened is failing: the Mac's failing-checks bar.
            if let thread, let checks = thread.checks, checks.bar, !asked, model.serves(.failedChecks, on: threadID) {
                ChecksBar(thread: thread, checks: checks)
                    .transition(.opacity)
            }
            // Another agent picked: the move waits for the next message, as on the Mac.
            if let thread, let switching = thread.pendingSwitch, model.serves(.switchPreview, on: threadID) {
                SwitchBar(thread: thread, pending: switching)
                    .transition(.opacity)
            }
            if let thread, let until = thread.museUntil {
                MuseHourBar(thread: thread, until: until)
                    .transition(.opacity)
            }
            // Sent, and its computer didn't answer: what can be done.
            if let notice {
                notice
                    .notice()
                    .transition(.opacity)
            }
            // Words of an answer that go with the next message: nearest what's typed.
            if !composer.quotes.isEmpty {
                QuoteStrip(quotes: $c.quotes)
                    .transition(.opacity)
            }
            if !picking, let thread {
                if thread.sharesFolder == true { FolderSharedLine() }
                if let consult = composer.consult {
                    ConsultLine(consult: consult, threadID: threadID, clear: { composer.consult = nil },
                                edit: { composer.consultRequest += 1 })
                        .transition(.opacity)
                }
                // At its limit the row above says so, with Manage usage.
                if let a = ChatGPTAccounts.shared.account(of: thread.agent.key), a.ready, thread.pause == nil {
                    ChatGPTPlanRow(compact: true, agent: thread.agent.key, naming: false)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 8)
                        .notice()
                }
                // Its model needs Plus (it was picked with it): said before anything is typed.
                if !model.mayRun(thread: threadID) {
                    PlusRow(feature: .deviceModels, words: "Threads on \(thread.agent.name) come with Trek Plus")
                        .padding(.horizontal, 12)
                        .notice()
                }
            }
        }
    }

    /// The secret's card pinned here: the thread's own, or its sub-agent's.
    private struct PinnedSecret {
        struct Key: Hashable {
            var threadID: String
            var request: String
            var name: String
        }
        var threadID: String
        var ask: SecretAsk
        var key: Key { Key(threadID: threadID, request: ask.requestId, name: ask.name) }
    }

    private func secretCard(_ thread: ThreadSummary?, _ ask: SubAgentAsk) -> PinnedSecret? {
        if let own = thread?.secret { return PinnedSecret(threadID: threadID, ask: own) }
        if case .secret(let kids) = ask, let kid = thread?.needsThread { return PinnedSecret(threadID: kid, ask: kids) }
        return nil
    }

    /// What a server asks, pinned here: in the thread, or in its sub-agent's.
    private struct PinnedServer: Hashable {
        var threadID: String
        var ask: ServerAsk
    }

    private func serverCard(_ thread: ThreadSummary?, _ ask: SubAgentAsk) -> PinnedServer? {
        if let own = thread?.server { return PinnedServer(threadID: threadID, ask: own) }
        if case .server(let kids) = ask, let kid = thread?.needsThread { return PinnedServer(threadID: kid, ask: kids) }
        return nil
    }

    private static func requestId(_ item: TItem) -> String? {
        switch item.body {
        case .approval(let a): a.requestId
        case .question(let q): q.requestId
        case .plan(let p): p.requestId
        default: nil
        }
    }

    /// Felt, and the card gone, as the finger lifts; the Mac's word decides whether it stays gone.
    /// `kid`: the request is a sub-agent's, pinned here: the answer goes to its thread.
    private func answer(_ id: String, requestId rid: String, _ response: AnswerResponse, in kid: String? = nil) {
        // The Mac can't hear it: the card stays, with its answer, until it can.
        let machine = model.link(for: kid ?? threadID)
        guard machine?.connection == .connected else {
            model.show("\(AppModel.notConnected(machine)) Answer once it's back.", error: true)
            return
        }
        felt = Felt(feedback: Self.goesAhead(response) ? .impact(weight: .medium) : .impact(weight: .light))
        let key = SubAgentAsk.key(id, in: kid)
        answered.insert(key)
        if let kid { settling.insert(kid) }
        let asked = kid.map { model.store($0) } ?? store
        if kid == nil { store.answered(goesAhead: Self.goesAhead(response)) }
        model.answer(kid ?? threadID, requestId: rid, response) { ok in
            // Refused (the toast says why): back, to be answered again.
            guard ok else {
                answered.remove(key)
                store.answerRefused()
                if let kid { settling.remove(kid) }
                return
            }
            // Taken, yet still asking a moment later: back rather than lost.
            DispatchQueue.main.asyncAfter(deadline: .now() + 3) {
                if asked.pending.contains(where: { $0.id == id }) { answered.remove(key) }
                if let kid { settling.remove(kid) }
            }
        }
    }

    /// Allow, approve, an answer: the agent goes ahead. Deny, or the plan sent back: it doesn't.
    private static func goesAhead(_ response: AnswerResponse) -> Bool {
        switch response {
        case .approval(let d, _): d != .deny
        case .plan(let approve, _): approve
        case .questions: true
        case .secret(let value): value != nil
        case .server(let answer): answer != nil
        }
    }

    /// Over the box once Send was tapped and the computer didn't answer.
    private var notice: HeldNotice? {
        guard let held = composer.held, let link = model.link(for: threadID) else { return nil }
        return HeldNotice(held: held, link: link, now: model.now, room: max(140, room - 330), wake: model.wakeHeld(link), tryNow: { model.retryNow(link) },
                          keep: { composer.held = nil })
    }

    private func send() {
        let text = composer.draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !composer.uploading, !text.isEmpty || !composer.photos.isEmpty || !composer.files.isEmpty || !composer.quotes.isEmpty else { return }
        // A secret's card is up: what's typed here may be the secret, in the wrong place. It stays
        // in the composer, as on the Mac, whichever of this thread and its sub-agent asks.
        if let held = model.secretHold(over: threadID) { return model.show(held, error: true) }
        // Nothing can go while the Mac is out of reach: what's typed stays in the composer, which says
        // what can be done if it doesn't answer. (A side chat's question isn't this thread's to send.)
        guard let link = model.link(for: threadID), link.connection == .connected else {
            let aside = offersSide && SideCommand.question(text) != nil
            if !aside, model.canHold(threadID) {
                // Asked now, not once the computer has woken and nobody may be looking.
                guard model.mayShare(with: model.sharingRecipient(thread: threadID), on: model.link(for: threadID), then: { send() }) else { return }
                return model.hold(threadID) { send() }
            }
            model.show("\(AppModel.notConnected(model.link(for: threadID))) What you typed stays here.", error: true)
            return
        }
        // `/side`: the side chat's sheet opens over the thread, with what followed the command as
        // the first thing asked there. Nothing goes to this thread's agent.
        if offersSide, SideCommand.question(text) != nil {
            // (One that came back leaves what else is here, files too.)
            guard composer.files.isEmpty || composer.hasAside else {
                model.show("A side chat takes photos, not files. Take the files off, then send /side again.", error: true)
                return
            }
            felt = Felt(feedback: .impact(weight: .light))
            if let ask = composer.takeSide() { openSide(ask) }
            return
        }
        // With a quote ahead of it a command would go to the agent as words.
        if !composer.quotes.isEmpty, SlashCommand.starts(text, among: model.commands[threadID] ?? []) {
            return model.show(SlashCommand.notQuoted, error: true)
        }
        // The first message from this iPhone (or the first to this agent's provider): say where
        // it goes and ask. Until there's a yes nothing is sent and the draft stays as it is.
        // A model on this phone other than Apple's is Plus: the paywall, and the draft stays.
        guard model.mayRun(thread: threadID) else { return model.askForPlus(.deviceModels) }
        guard model.mayShare(with: model.sharingRecipient(thread: threadID), on: link, then: { send() }) else { return }
        felt = Felt(feedback: .impact(weight: .light))
        let uploads = composer.photos.compactMap(\.upload)
        // `/new` and `/clear` open the new-thread sheet: what follows them is its prompt.
        var prompt = ""
        for command in ["/new ", "/clear "] where text.hasPrefix(command) {
            prompt = String(text.dropFirst(command.count)).trimmingCharacters(in: .whitespaces)
        }
        let files = composer.files
        let said = text.isEmpty && !(composer.photos.isEmpty && files.isEmpty)
            ? MessageFiles.caption(photos: uploads.count, videos: files.count { $0.kind == .video }, files: files.count { $0.kind == .file })
            : text
        let words = Quote.prepend(composer.quotes, said)
        let mode = store.summary?.runState == .working ? composer.mode : nil
        let consult = model.serves(.consult, on: threadID) ? composer.consult : nil
        guard !files.isEmpty else {
            newPromptSent(prompt)
            // Cleared first, as it goes, and put back if the Mac doesn't take it: the failure may
            // come back at once (not connected), so the clearing must already have happened. The
            // model holds it meanwhile and puts it back into this thread's composer itself, so it
            // comes back even when this screen has gone by then (its toast says where it is), and
            // the kept draft isn't dropped before the Mac has the message.
            let held = model.takeComposed(threadID)
            let box = composer
            model.send(words, to: threadID, mode: mode, images: uploads, consult: consult, held: held, sent: {
                box.consult = nil
            })
            return
        }
        // Videos and files go up first, a piece at a time; the message waits as it is (and stays
        // in the composer if they, or it, don't go).
        let composer = composer, model = model, threadID = threadID, newPromptSent = newPromptSent
        let (typed, quoted, carried) = (composer.draft, composer.quotes, composer.photos)
        composer.uploading = true
        Task {
            do {
                let ids = try await model.upload(files, on: link) { id, f in composer.change(id, f) }
                newPromptSent(prompt)
                model.send(words, to: threadID, mode: mode, images: uploads, consult: consult, files: ids, failed: { code in
                    composer.uploading = false
                    // A file it names may be gone from the Mac (it restarted): sent again next time.
                    if code == .badRequest { for f in files { composer.change(f.id) { $0.sent = nil } } }
                }, sent: {
                    composer.uploading = false
                    composer.consult = nil
                    composer.cleared(after: typed, quoted: quoted, carried: carried, took: files)
                })
            } catch {
                composer.uploading = false
                model.show(error.localizedDescription, error: true)
            }
        }
    }
}

/// The Mac asked for the new-thread sheet from a thread (`/new`): on which machine, in which
/// project, with what.
struct NewThreadRequest: Identifiable {
    let id = UUID()
    var link: HostLink
    var project: String
    var prompt: String
}

private extension ThreadScreen {
    /// Back to the list: popped from a stack, or the pick cleared beside a sidebar.
    func leave() {
        if let leaveDetail { leaveDetail() } else { dismiss() }
    }
}
