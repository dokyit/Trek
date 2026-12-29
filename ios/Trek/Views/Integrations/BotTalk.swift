import SwiftUI

// A chat with a bot that lives on another platform (Telegram, an API): what was said there, as
// the computer has it, and a box to write to it. What a bot or a person there wrote is plain
// text, shown as text: never as markup, never as a link that opens by itself.

// MARK: The rows

nonisolated enum BotTalkRow: Hashable, Identifiable {
    /// "Today", "Yesterday", a day.
    case day(String, before: String)
    /// `stamp`: what's under it (who sent it as the bot, and when).
    case message(BotMessage, stamp: String?)
    /// The user's own copy of words on their way.
    case pending(BotPending)
    /// Words that didn't go, with why.
    case undelivered(BotUnsent)

    var id: String {
        switch self {
        case .day(_, let next): "day \(next)"
        case .message(let message, _): "message \(message.id)"
        case .pending(let copy): "pending \(copy.id)"
        case .undelivered(let entry): "undelivered \(entry.id)"
        }
    }
}

enum BotTalkRows {
    /// A conversation as rows: a line where a day starts; each of the user's messages says it
    /// went as the bot, and when; of the others the last of a day says when. Words on their way
    /// and words that didn't go come last, where the box is.
    static func of(_ chat: BotTranscript, undelivered: [BotUnsent], as bot: String, now: Date = .now,
                   calendar: Calendar = .current) -> [BotTalkRow] {
        func date(_ ms: Int64) -> Date { Date(timeIntervalSince1970: Double(ms) / 1000) }
        var rows: [BotTalkRow] = []
        var last: Date?
        func enter(_ at: Int64, before row: BotTalkRow) {
            let start = calendar.startOfDay(for: date(at))
            guard start != last else { return }
            last = start
            rows.append(.day(day(at, now: now, calendar: calendar), before: row.id))
        }
        for (i, message) in chat.messages.enumerated() {
            let ends = i == chat.messages.count - 1 || !calendar.isDate(date(message.at), inSameDayAs: date(chat.messages[i + 1].at))
            let stamp: String? = message.from == .you ? "You, as \(bot) · \(When.hour(message.at))" : ends ? When.hour(message.at) : nil
            let row = BotTalkRow.message(message, stamp: stamp)
            enter(message.at, before: row)
            rows.append(row)
        }
        let waiting = chat.pending.map { (at: $0.at, row: BotTalkRow.pending($0)) }
            + undelivered.map { (at: $0.at, row: BotTalkRow.undelivered($0)) }
        for entry in waiting.sorted(by: { $0.at < $1.at }) {
            enter(entry.at, before: entry.row)
            rows.append(entry.row)
        }
        return rows
    }

    /// "Today", "Yesterday", the weekday within a week, else the date.
    static func day(_ ms: Int64, now: Date, calendar: Calendar) -> String {
        let date = Date(timeIntervalSince1970: Double(ms) / 1000)
        let ago = calendar.dateComponents([.day], from: calendar.startOfDay(for: date), to: calendar.startOfDay(for: now)).day ?? 0
        if ago == 0 { return "Today" }
        if ago == 1 { return "Yesterday" }
        let format = DateFormatter()
        format.calendar = calendar
        format.timeZone = calendar.timeZone
        if let locale = calendar.locale { format.locale = locale }
        let sameYear = calendar.component(.year, from: date) == calendar.component(.year, from: now)
        format.setLocalizedDateFormatFromTemplate(ago > 1 && ago < 7 ? "EEEE" : sameYear ? "dMMMM" : "dMMMMy")
        return format.string(from: date)
    }
}

// MARK: The chat

struct BotTalk: View {
    var seat: BotSeat
    var bot: BotRow
    var platform: BotPlatform?
    let feed: BotChatFeed
    private var composer: ComposerState {
        model.botComposer(bot.id, on: seat.link, conversation: feed.chat.conversation)
    }
    @Environment(AppModel.self) private var model
    @Environment(\.scenePhase) private var phase

    /// Who the chat on screen is with, when the computer says.
    private var with: String? {
        let chat = feed.chat
        if let title = chat.conversations.first(where: { $0.id == chat.conversation })?.title, !title.isEmpty { return title }
        return chat.messages.last { $0.from == .person }?.name.flatMap { $0.isEmpty ? nil : $0 }
    }

    var body: some View {
        let chat = feed.chat
        let rows = BotTalkRows.of(chat, undelivered: feed.undelivered, as: bot.name)
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                if chat.more {
                    Button { feed.earlier(model) } label: {
                        Group {
                            if feed.fetchingEarlier {
                                ProgressView().controlSize(.small)
                            } else {
                                Text("Earlier messages").font(.ui(.footnote).weight(.medium)).foregroundStyle(Trek.link)
                            }
                        }
                        .frame(maxWidth: .infinity, minHeight: 44)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .disabled(feed.fetchingEarlier)
                }
                ForEach(rows) { row in
                    BotTalkRowView(row: row, place: platform?.name,
                                   again: { feed.again($0, name: bot.name, model) },
                                   edit: { entry in
                                       composer.restore(text: entry.text, photos: [])
                                       feed.take(entry, model)
                                       composer.focusRequest += 1
                                   })
                }
                if chat.working {
                    HStack(spacing: 10) {
                        BeaconDot(color: Trek.working, pulses: true, size: 8)
                        Text(platform.map { "Answering on \($0.name)" } ?? "Answering")
                            .font(.ui(.subheadline).weight(.semibold))
                            .foregroundStyle(Trek.working)
                    }
                    .padding(.leading, 8)
                    .padding(.top, 18)
                    .accessibilityElement(children: .combine)
                }
            }
            .padding(.horizontal, 16)
            .padding(.top, 8)
            .padding(.bottom, 14)
            .readableWidth(extra: 40)
        }
        .defaultScrollAnchor(.bottom)
        .scrollDismissesKeyboard(.interactively)
        .background(PageGround())
        .overlay {
            if !feed.loaded {
                waiting
            } else if rows.isEmpty {
                VStack(spacing: 10) {
                    Text("Nothing said here yet").font(.ui(.headline))
                    Text("What \(bot.name) hears and says\(platform.map { " on \($0.name)" } ?? "") shows up here.")
                        .font(.ui(.subheadline))
                        .foregroundStyle(Trek.muted)
                        .multilineTextAlignment(.center)
                }
                .padding(.horizontal, 32)
                .accessibilityElement(children: .combine)
            }
        }
        .glassFoot { foot }
        .botChatHeader(seat) { under }
        .task { await feed.run(model) }
        .onChange(of: phase == .active, initial: true) { _, active in feed.front(active, model) }
        .onDisappear { feed.front(false, model) }
    }

    /// Before the first page: asking, or why it didn't come, with a way to ask again.
    private var waiting: some View {
        VStack(spacing: 10) {
            if let failure = feed.failure {
                Image(symbol: TrekSymbol.alert)
                    .font(.system(size: 28, weight: .regular))
                    .foregroundStyle(Trek.muted)
                    .accessibilityHidden(true)
                Text("Couldn't load this chat").font(.ui(.headline))
                Text(failure)
                    .font(.ui(.subheadline))
                    .foregroundStyle(Trek.muted)
                    .multilineTextAlignment(.center)
                if !feed.gone {
                    Button("Try again") { feed.ask(model) }
                        .buttonStyle(.content)
                        .padding(.top, 4)
                }
            } else {
                MachineWaiting(link: seat.link, asking: "Asking \(seat.link.name)…")
            }
        }
        .padding(.horizontal, 32)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    /// The box, once the chat is known; or why this bot can't be written to now.
    @ViewBuilder
    private var foot: some View {
        @Bindable var c = composer
        if feed.loaded {
            Group {
                if let no = feed.chat.cantSend {
                    Text(no)
                        .font(.ui(.subheadline))
                        .foregroundStyle(Trek.muted)
                        .multilineTextAlignment(.center)
                        .padding(.horizontal, 16)
                        .padding(.vertical, 13)
                        .frame(maxWidth: .infinity)
                        .glassPanel()
                } else {
                    Composer(text: $c.draft, mode: .constant(.steer), photos: .constant([]), files: .constant([]),
                             placeholder: with.map { "Reply to \($0)" } ?? "Message \(bot.name)", working: false, attaches: false,
                             focusRequest: composer.focusRequest, echoDropped: composer.echoDropped, send: send, stop: {})
                        .id(feed.chat.conversation)
                }
            }
            .padding(.horizontal, 14)
            .padding(.bottom, 6)
            .padding(.top, 8)
            .readableWidth(extra: 40)
        }
    }

    /// Under the bot's name: who the chat is with; with several chats, a menu of them.
    @ViewBuilder
    private var under: some View {
        let chat = feed.chat
        if chat.conversations.count > 1 {
            Menu {
                ForEach(chat.conversations) { other in
                    Button { feed.open(other.id, model) } label: {
                        Label(other.title.flatMap { $0.isEmpty ? nil : $0 } ?? "Chat",
                              symbol: other.id == chat.conversation ? "checkmark" : other.waits == true ? "ellipsis.bubble" : TrekSymbol.threads)
                    }
                }
            } label: {
                HStack(spacing: 3) {
                    Text(with.map { "with \($0)" } ?? "Chats")
                    Image(systemName: "chevron.down").font(.system(size: 8, weight: .bold))
                }
                .font(.ui(.footnote))
                .foregroundStyle(Trek.muted)
                .frame(minHeight: 28)
                .contentShape(Rectangle())
            }
            .accessibilityLabel(with.map { "Chat with \($0). Other chats" } ?? "Chats")
        } else if let with {
            Text("with \(with)").font(.ui(.footnote)).foregroundStyle(Trek.muted)
        }
    }

    private func send() {
        let text = composer.draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        composer.cleared(after: text)
        // What doesn't go stays in the chat (`feed.undelivered`), with why and Send again.
        feed.send(text, name: bot.name, model)
    }
}

// MARK: One row

struct BotTalkRowView: View {
    var row: BotTalkRow
    /// The platform's name, for a message that came cut.
    var place: String?
    var again: (BotUnsent) -> Void
    var edit: (BotUnsent) -> Void

    var body: some View {
        switch row {
        case .day(let words, _):
            Text(words)
                .font(.ui(.footnote))
                .foregroundStyle(Trek.muted)
                .frame(maxWidth: .infinity)
                .padding(.top, 24)
                .padding(.bottom, 2)
                .accessibilityAddTraits(.isHeader)
        case .message(let message, let stamp):
            said(message, stamp)
        case .pending(let copy):
            mine(copy.text, stamp: "Sending…")
                .opacity(0.55)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("Sending: \(copy.text)")
        case .undelivered(let entry):
            VStack(alignment: .trailing, spacing: 6) {
                mine(entry.text, stamp: nil)
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel("Didn't go: \(entry.text). \(entry.why)")
                Label("Didn't go · \(entry.why)", symbol: TrekSymbol.alert)
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.failed)
                    .multilineTextAlignment(.trailing)
                    .padding(.trailing, 6)
                    .accessibilityHidden(true)
                HStack(spacing: 10) {
                    Button("Edit") { edit(entry) }
                        .accessibilityHint("Puts the words back in the box")
                    Button("Send again") { again(entry) }
                }
                .buttonStyle(.content)
                .controlSize(.small)
            }
            .frame(maxWidth: .infinity, alignment: .trailing)
        }
    }

    @ViewBuilder
    private func said(_ message: BotMessage, _ stamp: String?) -> some View {
        switch message.from {
        case .you:
            mine(message.text, files: message.files ?? [], cut: message.cut == true, stamp: stamp)
                .accessibilityElement(children: .combine)
        case .person:
            VStack(alignment: .leading, spacing: 4) {
                if let name = message.name, !name.isEmpty {
                    Text(name).font(.ui(.footnote).weight(.medium)).foregroundStyle(Trek.muted).padding(.leading, 15)
                }
                HStack(spacing: 0) {
                    bubble(message.text, files: message.files ?? [], cut: message.cut == true)
                    Spacer(minLength: 48)
                }
                if let stamp { self.stamp(stamp).padding(.leading, 15) }
            }
            .padding(.top, 14)
            .accessibilityElement(children: .combine)
        case .bot:
            VStack(alignment: .leading, spacing: 6) {
                words(message.text, files: message.files ?? [], cut: message.cut == true)
                if let stamp { self.stamp(stamp) }
            }
            .padding(.horizontal, 4)
            .padding(.top, 16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
        }
    }

    /// One of the user's own, on the trailing side.
    private func mine(_ text: String, files: [String] = [], cut: Bool = false, stamp: String?) -> some View {
        VStack(alignment: .trailing, spacing: 6) {
            HStack(spacing: 0) {
                Spacer(minLength: 48)
                bubble(text, files: files, cut: cut)
            }
            if let stamp { self.stamp(stamp).padding(.trailing, 6) }
        }
        .padding(.top, 14)
    }

    private func bubble(_ text: String, files: [String], cut: Bool) -> some View {
        let shape = RoundedRectangle(cornerRadius: Trek.corner(.card), style: .continuous)
        return words(text, files: files, cut: cut)
            .padding(.horizontal, 15)
            .padding(.vertical, 11)
            .background(Trek.surface, in: shape)
            .overlay(shape.strokeBorder(Trek.border, lineWidth: 0.5))
    }

    /// Words from another platform as they're drawn: the characters as they came, with nothing
    /// read as marks, a link or a page.
    static func plain(_ text: String) -> AttributedString { AttributedString(text) }

    /// What was written, as plain text, with the names of what was sent with it.
    private func words(_ text: String, files: [String], cut: Bool) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            if !text.isEmpty {
                Text(Self.plain(cut ? text + "…" : text))
                    .font(.conversation(size: 16, relativeTo: .body))
                    .lineSpacing(3)
                    .foregroundStyle(Trek.foreground)
                    .textSelection(.enabled)
            }
            ForEach(files, id: \.self) { name in
                Label(name, symbol: TrekSymbol.attachment)
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.muted)
                    .lineLimit(1)
            }
            if cut {
                Text("Cut short here. The whole message is \(place.map { "on \($0)" } ?? "where it was sent").")
                    .font(.ui(.footnote))
                    .foregroundStyle(Trek.muted)
            }
        }
    }

    private func stamp(_ words: String) -> some View {
        Text(words).font(.ui(.footnote)).foregroundStyle(Trek.muted)
    }
}
