import Foundation

// Bots as chats (feature `bot_chats`; `crates/trek-remote/src/protocol/bot_chats.rs`): what each
// bot of `bots` said last and is doing, a conversation with a bot on another platform in pages,
// writing to a bot, what was seen, and a bot's page to read. One of Trek's own bots talks in
// threads, which this app already has.
//
// Everything here may be missing from a computer's answer and reads as "not known". What a bot
// or a person elsewhere wrote is plain text: shown as text, never as markup or as a link that
// opens by itself. Times are milliseconds since 1970.

// MARK: On each bot of `bots`

/// The newest thing said in a bot's chat, one line.
nonisolated struct BotLast: Decodable, Hashable {
    /// Empty when only a file was sent.
    var text: String
    var at: Int64
    /// The user said it.
    var mine: Bool?
    /// Who did, when it's someone else in the chat.
    var name: String?
}

/// How one of Trek's characters feels, which is how its bot stands.
nonisolated enum BotMood: String, LenientEnum {
    case idle, thinking, working, happy, sad
    /// It needs the user.
    case alert
    /// Paused.
    case resting
    static var fallback: BotMood { .idle }
}

/// Trek's character for a bot. Its pictures are the app's own: none is sent.
nonisolated struct BotLook: Decodable, Hashable {
    /// `kitten bunny axolotl yeti frog bear dragon fox`; a newer computer may name another.
    var character: String
    /// It wears its own thing, named by `wears`.
    var dressed: Bool?
    var wears: String?
    var mood: BotMood
}

// MARK: A conversation (`bot_chat`)

nonisolated enum BotWriter: String, LenientEnum {
    case you, bot
    /// Someone else in a chat app, named by the message's `name`.
    case person
    static var fallback: BotWriter { .bot }
}

nonisolated struct BotMessage: Decodable, Hashable, Identifiable {
    /// Also what `before` takes for the page before it.
    var id: String
    var from: BotWriter
    var name: String?
    var text: String
    /// There was more than the computer sends.
    var cut: Bool?
    var at: Int64
    /// Names only: the files aren't on the computer.
    var files: [String]?
}

nonisolated struct BotConversation: Decodable, Hashable, Identifiable {
    /// A key the computer made for the chat: handed back as it is, never shown.
    var id: String
    /// Empty when nobody but the user and the bot wrote in it.
    var title: String?
    var at: Int64
    /// Someone there waits for a reply.
    var waits: Bool?
}

/// Words sent from a phone to this chat that the computer took and that didn't go, with why. It
/// stays until a phone names it in `bot_seen`'s `taken`.
nonisolated struct BotUnsent: Decodable, Hashable, Identifiable {
    var id: String
    var text: String
    var why: String
    var at: Int64
}

/// The reply to `bot_chat`: a page of a conversation, oldest first.
nonisolated struct BotChat: Decodable, Hashable {
    var botId: String
    /// The conversation this page is of. Good until Trek quits on the computer: after
    /// `not_found`, `bot_chat` is asked again without one.
    var conversation: String?
    var messages: [BotMessage] = []
    /// There are earlier ones.
    var more = false
    /// A message is on its way, or the bot is at it.
    var working = false
    /// Only when there's more than one, newest first.
    var conversations: [BotConversation] = []
    var unsent: [BotUnsent] = []
    /// Why the box is off. None: it can be written to.
    var cantSend: String?

    private enum CodingKeys: String, CodingKey {
        case botId, conversation, messages, more, working, conversations, unsent, cantSend
    }

    init(botId: String, conversation: String? = nil, messages: [BotMessage] = [], more: Bool = false, working: Bool = false,
         conversations: [BotConversation] = [], unsent: [BotUnsent] = [], cantSend: String? = nil) {
        (self.botId, self.conversation, self.messages, self.more) = (botId, conversation, messages, more)
        (self.working, self.conversations, self.unsent, self.cantSend) = (working, conversations, unsent, cantSend)
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        botId = try c.decode(String.self, forKey: .botId)
        conversation = try c.decodeIfPresent(String.self, forKey: .conversation)
        messages = (try c.decodeIfPresent(Lossy<BotMessage>.self, forKey: .messages))?.elements ?? []
        more = try c.decodeIfPresent(Bool.self, forKey: .more) ?? false
        working = try c.decodeIfPresent(Bool.self, forKey: .working) ?? false
        conversations = (try c.decodeIfPresent(Lossy<BotConversation>.self, forKey: .conversations))?.elements ?? []
        unsent = (try c.decodeIfPresent(Lossy<BotUnsent>.self, forKey: .unsent))?.elements ?? []
        cantSend = try c.decodeIfPresent(String.self, forKey: .cantSend)
    }
}

// MARK: A bot's page (`bot_page`)

/// One of a bot's tasks: opened as a thread.
nonisolated struct BotThread: Decodable, Hashable, Identifiable {
    /// As the computer names it (`HostLink.qualified` makes it this app's).
    var threadId: String
    var title: String
    var at: Int64
    /// How it ended, on one line: the start of its answer, or why it stopped; else how it stands.
    var words: String?
    /// It stopped before it was done.
    var failed: Bool?
    var id: String { threadId }
}

/// A line of a bot's activity, as the computer lists it. Text only: it names no thread.
nonisolated struct BotDid: Decodable, Hashable {
    var at: Int64
    var text: String
    var failed: Bool?
}

/// How much one of Trek's own bots asks, and what it was given.
nonisolated struct BotMay: Decodable, Hashable {
    var level: String
    /// The computer's own words for `level`.
    var words: String
    /// The connections it was given.
    var uses: [String]?
    /// What it starts work on by itself.
    var starts: [String]?
}

nonisolated struct BotNote: Decodable, Hashable {
    var text: String
    var at: Int64
    var pinned: Bool?
    /// What `bot_edit` names it by, on a computer that serves it.
    var id: String?
}

/// The reply to `bot_page`.
nonisolated struct BotPage: Decodable, Hashable {
    var botId: String
    var instructions = ""
    /// Its tasks, newest first.
    var threads: [BotThread] = []
    /// Newest first.
    var did: [BotDid] = []
    var schedule: String?
    var nextRun: Int64?
    var lastRun: Int64?
    var routine = ""
    /// Only for Trek's own bots.
    var may: BotMay?
    /// Pinned first, then newest.
    var memory: [BotNote] = []
    /// What a form to change it starts with (`bot_setup`); none: it's only read here.
    var edit: BotEditable?

    private enum CodingKeys: String, CodingKey {
        case botId, instructions, threads, did, schedule, nextRun, lastRun, routine, may, memory, edit
    }

    init(botId: String, instructions: String = "", threads: [BotThread] = [], did: [BotDid] = [], schedule: String? = nil,
         nextRun: Int64? = nil, lastRun: Int64? = nil, routine: String = "", may: BotMay? = nil, memory: [BotNote] = [],
         edit: BotEditable? = nil) {
        self.edit = edit
        (self.botId, self.instructions, self.threads, self.did, self.schedule) = (botId, instructions, threads, did, schedule)
        (self.nextRun, self.lastRun, self.routine, self.may, self.memory) = (nextRun, lastRun, routine, may, memory)
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        botId = try c.decode(String.self, forKey: .botId)
        instructions = try c.decodeIfPresent(String.self, forKey: .instructions) ?? ""
        threads = (try c.decodeIfPresent(Lossy<BotThread>.self, forKey: .threads))?.elements ?? []
        did = (try c.decodeIfPresent(Lossy<BotDid>.self, forKey: .did))?.elements ?? []
        schedule = try c.decodeIfPresent(String.self, forKey: .schedule)
        nextRun = try c.decodeIfPresent(Int64.self, forKey: .nextRun)
        lastRun = try c.decodeIfPresent(Int64.self, forKey: .lastRun)
        routine = try c.decodeIfPresent(String.self, forKey: .routine) ?? ""
        // What it may do in a shape this app doesn't know doesn't lose the page.
        may = (try? c.decodeIfPresent(BotMay.self, forKey: .may)) ?? nil
        memory = (try c.decodeIfPresent(Lossy<BotNote>.self, forKey: .memory))?.elements ?? []
        edit = (try? c.decodeIfPresent(BotEditable.self, forKey: .edit)) ?? nil
    }
}

// MARK: Phone → Mac

nonisolated extension ClientMessage {
    /// The JSON of `bot_chat`, `bot_send`, `bot_seen`, `bot_page`, `bot_kinds` and `bot_edit` (`json(id:)` hands them here).
    var botChatsJSON: [String: Any] {
        switch self {
        case .botChat(let bot, let conversation, let before, let limit):
            var o: [String: Any] = ["type": "bot_chat", "bot_id": bot]
            if let conversation { o["conversation"] = conversation }
            if let before { o["before"] = before }
            if let limit { o["limit"] = limit }
            return o
        case .botSend(let bot, let conversation, let text):
            var o: [String: Any] = ["type": "bot_send", "bot_id": bot, "text": text]
            if let conversation { o["conversation"] = conversation }
            return o
        case .botSeen(let bot, let conversation, let taken):
            var o: [String: Any] = ["type": "bot_seen", "bot_id": bot]
            if let conversation { o["conversation"] = conversation }
            if !taken.isEmpty { o["taken"] = taken }
            return o
        case .botPage(let bot):
            return ["type": "bot_page", "bot_id": bot]
        case .botKinds:
            return ["type": "bot_kinds"]
        case .botEdit(let edit):
            return edit.json.merging(["type": "bot_edit"]) { $1 }
        default:
            return [:]
        }
    }
}

// MARK: The list's order

nonisolated extension BotRow {
    /// One of Trek's own: it talks in a thread. Any other talks where it lives.
    var isTrekOwn: Bool { platform == "trek" }
}

nonisolated extension BotState {
    /// Only the user can move it on: an answer, its key again, a sign-in.
    var needsUser: Bool { self == .needsYou || self == .needsKey || self == .signedOut }
}

// MARK: A bot's line in the list

/// What the list says of a bot under its name: how it stands in a word or two, then what it's
/// doing or what was said last; and when that was.
nonisolated struct BotLine: Hashable {
    enum Tone: Hashable { case needs, working, stopped, quiet, plain }

    /// "Needs you", "Working 4m", "Paused". None for a bot with nothing to say of itself.
    var state: String?
    var tone: Tone = .plain
    /// What it's doing, or the newest thing said, with who said it.
    var detail: String?
    /// "now", "9:36", "Fri", "3 Oct".
    var when: String?
    /// Something new waits in its chat.
    var fresh = false

    /// Read out: its state, then the rest.
    var spoken: String { [state, detail].compactMap { $0 }.joined(separator: ". ") }

    static func of(_ bot: BotRow, now: Date = .now, calendar: Calendar = .current) -> BotLine {
        var line = BotLine(fresh: bot.unread > 0)
        switch bot.state {
        case .needsYou: (line.state, line.tone) = ("Needs you", .needs)
        case .needsKey: (line.state, line.tone) = ("Needs its key", .needs)
        case .signedOut: (line.state, line.tone) = ("Signed out", .needs)
        case .working:
            let minutes = bot.since.map { max(0, Int((now.timeIntervalSince1970 * 1000 - Double($0)) / 60_000)) } ?? 0
            let long = minutes >= 60 ? " \(minutes / 60)h \(minutes % 60)m" : minutes > 0 ? " \(minutes)m" : ""
            (line.state, line.tone) = ("Working" + long, .working)
        case .paused: (line.state, line.tone) = ("Paused", .quiet)
        case .error: (line.state, line.tone) = ("Stopped", .stopped)
        case .connected, .unknown:
            // The computer's own word when it has one ("Finished"); "Connected" says nothing.
            let word = bot.words.trimmingCharacters(in: .whitespaces)
            if !word.isEmpty, !word.contains(" "), word != "Connected" { line.state = word }
        }
        let said = bot.last.flatMap { last -> String? in
            guard !last.text.isEmpty else { return nil }
            if last.mine == true { return "You: " + last.text }
            if let name = last.name, !name.isEmpty { return name + ": " + last.text }
            return last.text
        }
        // The computer's words where they say more than the word above ("Next run: weekdays 08:30").
        let words = bot.words.trimmingCharacters(in: .whitespaces)
        var more = words.isEmpty || words == "Connected" ? nil : words
        if let state = line.state, words.lowercased().hasPrefix(state.lowercased()) {
            // "Stopped: the address didn't answer" says why; "Needs its key again" says it twice.
            let rest = words.dropFirst(state.count)
            let why = rest.dropFirst().trimmingCharacters(in: .whitespaces)
            more = rest.hasPrefix(":") && !why.isEmpty ? why : nil
        }
        let about = bot.detail.flatMap { $0.isEmpty ? nil : $0 }
        switch bot.state {
        case .working: line.detail = bot.doing.flatMap { $0.isEmpty ? nil : $0 } ?? said ?? about
        // Why it stopped, and what it needs, come before what was said.
        case .error, .needsKey, .signedOut: line.detail = more ?? said ?? about
        default: line.detail = said ?? more ?? about
        }
        line.when = (bot.last?.at ?? (bot.state == .working ? bot.since : nil)).map { when($0, now: now, calendar: calendar) }
        return line
    }

    /// How it stands, as its page says it under its name: always a word, then what it's at or
    /// why it stopped. What it said last is in its chat.
    static func standing(_ bot: BotRow, now: Date = .now, calendar: Calendar = .current) -> BotLine {
        let line = of(bot, now: now, calendar: calendar)
        var out = BotLine(state: line.state ?? "Ready", tone: line.tone)
        switch bot.state {
        case .working, .needsYou: out.detail = bot.doing.flatMap { $0.isEmpty ? nil : $0 }
        case .error, .needsKey, .signedOut: out.detail = line.detail
        case .connected, .paused, .unknown: break
        }
        return out
    }

    /// When a bot runs, for its page: "Mondays at 09:00 · next 28 Dec", "When you ask".
    static func runs(schedule: String?, next: Int64?, on: Bool, now: Date = .now, calendar: Calendar = .current) -> String {
        guard let schedule = schedule?.trimmingCharacters(in: .whitespaces), !schedule.isEmpty else { return "When you ask" }
        let said = schedule.prefix(1).uppercased() + schedule.dropFirst()
        if !on { return said + " · not while paused" }
        guard let next else { return said }
        let day = when(next, now: now, calendar: calendar)
        // "Mondays at 09:00 · next Mon" says Monday twice: the date then.
        let again = said.lowercased().hasPrefix(day.lowercased())
        return said + " · next " + (again ? date(next, calendar: calendar) : day)
    }

    /// What a bot asks before, after the word "Asks": the computer's sentence without that word
    /// said twice ("Asks before every edit and command." gives "before every edit and command").
    /// One that says something else stays, without its last full stop.
    static func asks(_ words: String) -> String {
        let said = words.split(separator: ".").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        if let asks = said.first(where: { $0.hasPrefix("Asks ") }) { return String(asks.dropFirst(5)) }
        return said.joined(separator: ". ")
    }

    /// "On Telegram", "On an API": where a bot that isn't Trek's own lives.
    static func lives(on place: String) -> String {
        let article = ["A ", "An "].contains { place.hasPrefix($0) }
        return "On " + (article ? place.prefix(1).lowercased() + place.dropFirst() : place)
    }

    /// The day and month, in the reader's order: "28 Dec", "Dec 28".
    static func date(_ ms: Int64, calendar: Calendar) -> String {
        var day = Date.FormatStyle.dateTime.day().month(.abbreviated)
        (day.timeZone, day.calendar) = (calendar.timeZone, calendar)
        if let locale = calendar.locale { day.locale = locale }
        return Date(timeIntervalSince1970: Double(ms) / 1000).formatted(day)
    }

    /// When the last thing was said, as a list's row has room for.
    static func when(_ ms: Int64, now: Date, calendar: Calendar) -> String {
        let date = Date(timeIntervalSince1970: Double(ms) / 1000)
        let ago = now.timeIntervalSince(date)
        if ago >= 0, ago < 60 { return "now" }
        var time = Date.FormatStyle(date: .omitted, time: .shortened)
        var weekday = Date.FormatStyle.dateTime.weekday(.abbreviated)
        var day = Date.FormatStyle.dateTime.day().month(.abbreviated)
        (time.timeZone, weekday.timeZone, day.timeZone) = (calendar.timeZone, calendar.timeZone, calendar.timeZone)
        (time.calendar, weekday.calendar, day.calendar) = (calendar, calendar, calendar)
        if let locale = calendar.locale { (time.locale, weekday.locale, day.locale) = (locale, locale, locale) }
        if calendar.isDate(date, inSameDayAs: now) { return date.formatted(time) }
        // A time to come reads the same way: later today, this week, or the day.
        if abs(ago) < 6 * 86_400 { return date.formatted(weekday) }
        return date.formatted(day)
    }
}

extension BotsList {
    /// The bot whose chat `thread` is, as the computer names the thread: the thread its chat
    /// opens on, or the other one of its that needs the user or is at work.
    func owner(ofThread thread: String) -> BotRow? {
        bots.first { $0.threadId == thread } ?? bots.first { $0.aboutThreadId == thread }
    }
}

/// When a bot made here runs by itself, as it's picked: the computer takes it in the words of its
/// own schedule field, and runs it by its own clock.
nonisolated struct BotRuns: Hashable {
    enum Kind: String, CaseIterable, Identifiable, Sendable {
        case asked, daily, weekdays, weekly, hours
        var id: Self { self }

        var title: String {
            switch self {
            case .asked: "When I ask"
            case .daily: "Every day"
            case .weekdays: "On weekdays"
            case .weekly: "Once a week"
            case .hours: "Every few hours"
            }
        }

        /// It runs at a time of day.
        var timed: Bool { self == .daily || self == .weekdays || self == .weekly }
    }

    var kind: Kind = .asked
    var hour = 9
    var minute = 0
    /// 0 is Monday.
    var day = 0
    /// 1 to 24.
    var every = 4

    static let days = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"]

    private var time: String { String(format: "%02d:%02d", min(max(hour, 0), 23), min(max(minute, 0), 59)) }
    private var weekday: String { Self.days[min(max(day, 0), 6)] }
    private var gap: Int { min(max(every, 1), 24) }

    /// What `bot_hire` takes as `schedule`: "daily 09:00", "weekdays 08:30", "mondays 09:00",
    /// "every 4h". Empty: it works when it's asked.
    var text: String {
        switch kind {
        case .asked: ""
        case .daily: "daily \(time)"
        case .weekdays: "weekdays \(time)"
        case .weekly: "\(weekday)s \(time)"
        case .hours: "every \(gap)h"
        }
    }

    /// In a sentence: "Every day at 09:00", "Mondays at 09:00", "Every 4 hours".
    var said: String { said(at: time) }

    /// As `said`, with the time as this device tells it ("Mondays at 9:00 AM"), like the form's
    /// own time picker.
    var saidHere: String {
        let at = Calendar.current.date(bySettingHour: min(max(hour, 0), 23), minute: min(max(minute, 0), 59), second: 0, of: .now)
        return said(at: at?.formatted(date: .omitted, time: .shortened) ?? time)
    }

    private func said(at time: String) -> String {
        switch kind {
        case .asked: "When you ask"
        case .daily: "Every day at \(time)"
        case .weekdays: "On weekdays at \(time)"
        case .weekly: "\(weekday.prefix(1).uppercased() + weekday.dropFirst())s at \(time)"
        case .hours: gap == 1 ? "Every hour" : "Every \(gap) hours"
        }
    }
}

/// The bots as the list shows them: the computer sends them oldest first.
nonisolated struct BotsOrder: Hashable {
    /// Who stands at the top: the first the computer lists with `lead`, else the first of `sorted`.
    var lead: BotRow?
    /// Every bot: those that need the user, those at work, then the rest; each newest said first,
    /// and those that said nothing in the computer's order.
    var sorted: [BotRow]
    /// `sorted` without `lead`.
    var rest: [BotRow] { sorted.filter { $0.id != lead?.id } }

    init(_ bots: [BotRow]) {
        func rank(_ b: BotRow) -> Int { b.state.needsUser ? 0 : b.state == .working ? 1 : 2 }
        sorted = bots.enumerated().sorted { a, b in
            let (ra, rb) = (rank(a.element), rank(b.element))
            if ra != rb { return ra < rb }
            let (ta, tb) = (a.element.last?.at ?? .min, b.element.last?.at ?? .min)
            if ta != tb { return ta > tb }
            return a.offset < b.offset
        }.map(\.element)
        lead = bots.first(where: \.lead) ?? sorted.first
    }
}
