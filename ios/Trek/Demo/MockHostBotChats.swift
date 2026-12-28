import Foundation

/// The demo Mac's bots as chats: a conversation with each bot that lives elsewhere, words to one
/// (it answers a moment later), what was seen, and each bot's page, as a real Mac gives them.
/// One of its own bots talks in a thread, started with its first message.
extension MockHost {
    func takeBotChats(_ message: ClientMessage, id: String?) {
        typealias D = DemoIntegrations
        typealias C = DemoBotChats
        func bot(_ botId: String) -> BotRow? {
            if let row = D.bots.first(where: { $0.id == botId }) { return row }
            deliver(.error(re: id, code: .notFound, message: "That bot isn't here any more"))
            return nil
        }
        switch message {
        case .botChat(let botId, let conversation, let before, let limit):
            guard let row = bot(botId) else { return }
            guard row.platform != "trek" else {
                return deliver(.error(re: id, code: .badRequest, message: "\(row.name) talks in its thread"))
            }
            let key = C.conversation(of: row)
            guard conversation == nil || conversation == key?.id else {
                return deliver(.error(re: id, code: .notFound, message: "That chat isn't open on this Mac any more"))
            }
            var all = C.messages[botId] ?? []
            if let before, let i = all.firstIndex(where: { $0.id == before }) { all = Array(all[..<i]) }
            let page = Array(all.suffix(min(limit ?? 50, 100)))
            deliver(.botChat(re: id, BotChat(botId: botId, conversation: key?.id, messages: page, more: page.count < all.count,
                                             working: C.working.contains(botId), unsent: C.unsent[botId] ?? [],
                                             cantSend: row.on ? nil : "This bot is paused: resume it to send.")), after: 0.25)
        case .botSend(let botId, let conversation, let text):
            guard let row = bot(botId) else { return }
            if row.platform == "trek" {
                // Its chat is a thread: this one's, or a new one that it keeps.
                if let tid = row.threadId {
                    send(.send(threadId: tid, text: text, mode: nil, images: []), id: id)
                } else {
                    send(.newThread(projectId: "", agent: agents[0].key, model: nil, text: text, worktree: false, effort: nil,
                                    access: nil, plan: false, images: []), id: id)
                    D.setBot(botId) { $0.threadId = newestThread }
                }
                return
            }
            guard row.on else {
                return deliver(.error(re: id, code: .conflict, message: "This bot is paused: resume it to send."))
            }
            let key = C.conversation(of: row)
            guard conversation == key?.id || (conversation == nil && row.platform != "telegram") else {
                let code: ErrorCode = conversation == nil ? .badRequest : .notFound
                return deliver(.error(re: id, code: code, message: conversation == nil ? "Say which chat it goes to" : "That chat isn't open on this Mac any more"))
            }
            // `-TrekDemoUnsent YES`: the Mac took the words and the platform didn't, so they wait
            // in the chat with why.
            if UserDefaults.standard.bool(forKey: "TrekDemoUnsent") {
                let now = RemoteCard.nowMs()
                C.unsent[botId, default: []].append(BotUnsent(id: "u-\(now)", text: text, why: "\(row.platform == "telegram" ? "Telegram" : "It") didn’t answer", at: now))
                return deliver(.ack(re: id, threadId: nil), after: 0.2)
            }
            let now = RemoteCard.nowMs()
            C.add(BotMessage(id: "\(now)-0", from: .you, text: text, at: now), to: botId, mine: true)
            C.working.insert(botId)
            deliver(.ack(re: id, threadId: nil), after: 0.2)
            later(2.5) {
                let at = RemoteCard.nowMs()
                C.working.remove(botId)
                C.add(BotMessage(id: "\(at)-0", from: .bot, text: "Noted. I’ll have it for you shortly.", at: at), to: botId, mine: false)
            }
        case .botSeen(let botId, _, let taken):
            D.setBot(botId) { $0.unread = 0 }
            C.unsent[botId]?.removeAll { taken.contains($0.id) }
            deliver(.ack(re: id, threadId: nil))
        case .botPage(let botId):
            guard let row = bot(botId) else { return }
            deliver(.botPage(re: id, DemoBotSetup.page(of: row)), after: 0.25)
        default:
            break
        }
    }

    /// The list as it is now. One of the demo's own bots stands as its thread does: at work,
    /// needing you, or done.
    func botsNow() -> BotsList {
        typealias D = DemoIntegrations
        seedBotThreads()
        for row in D.bots where row.on {
            guard let t = row.threadId.flatMap({ thread($0) }) else { continue }
            D.setBot(row.id) { bot in
                switch t.runState {
                case .working:
                    (bot.state, bot.words, bot.doing, bot.since) = (.working, "Working", t.activity, t.workingSince)
                    bot.look?.mood = .working
                case .needsYou:
                    (bot.state, bot.words, bot.doing) = (.needsYou, "Needs you", bot.doing ?? t.needs?.text)
                    bot.look?.mood = .alert
                default:
                    guard bot.state == .working || bot.state == .needsYou else { return }
                    (bot.state, bot.words, bot.doing, bot.since) = (.connected, "Finished", nil, nil)
                    bot.look?.mood = .idle
                }
            }
        }
        return D.botsList
    }
}

/// What the demo Mac's bots have said, and what each one's page holds.
enum DemoBotChats {
    /// The bots with a message on its way: the one on Telegram is answering as the demo starts,
    /// until it's written to.
    static var working: Set<String> = ["bot-tg"]
    /// Words the Mac took that didn't go, by bot.
    static var unsent: [String: [BotUnsent]] = [:]

    static let hazelAsks = "May I close the two reports that say the same thing?"

    /// A task one of the demo's own bots did, with the thread it ran in.
    struct Job {
        var id: String
        var title: String
        var ask: String
        var answer: String
        /// How it ended, as the bot's page says it.
        var words: String
        var hoursAgo: Int64
        var failed = false
    }

    static let tasks: [String: [Job]] = [
        "bot-fern": [
            Job(id: "t-fern-list", title: "Weekly reading list", ask: "Put together this week's reading list.",
                 answer: "Eight links this week. Two are worth your time: both are about what a small team pays for its tools.",
                 words: "8 links, 2 worth your time", hoursAgo: 24),
            Job(id: "t-fern-draft", title: "Summed up the standards draft", ask: "Sum up the standards draft in one page.",
                 answer: "The draft's twelve pages come down to one: three rules change, and the rest is wording.",
                 words: "12 pages into one", hoursAgo: 4 * 24),
            Job(id: "t-fern-trains", title: "Looked up train times for Thursday", ask: "When do trains leave on Thursday morning?",
                 answer: "The site asked for a sign-in, and this bot has none for it.",
                 words: "the site asked for a sign-in", hoursAgo: 5 * 24, failed: true),
        ],
        "bot-lead": [
            Job(id: "t-lead-week", title: "This week's plan", ask: "What's on this week?",
                 answer: "Three things this week: the quote on Monday, the fitting on Thursday, and the numbers on Friday.",
                 words: "3 things, the quote first", hoursAgo: 26),
        ],
    ]

    /// A bot's first message as a Mac sends it: who the bot is, then what was asked.
    static func firstMessage(_ name: String, role: String, standing: String, ask: String) -> String {
        "You are \(name), a bot the user set up in Trek. Your role: \(role).\n\nStanding instructions:\n\(standing)\n\nNow: \(ask)"
    }

    static var messages: [String: [BotMessage]] = {
        let now = RemoteCard.nowMs()
        func at(_ minutes: Int64) -> Int64 { now - minutes * 60_000 }
        // Four in the afternoon, the day before.
        let then = Int64(Calendar.current.startOfDay(for: .now).timeIntervalSince1970 * 1000) - 8 * 3_600_000
        return [
            "bot-tg": [
                BotMessage(id: "\(then)-0", from: .person, name: "Ana", text: "Can we move the fitting to Thursday?", at: then),
                BotMessage(id: "\(then + 60_000)-0", from: .bot, text: "Thursday is free from ten. I’ve held ten o’clock for you.", at: then + 60_000,
                           files: ["thursday.ics"]),
                BotMessage(id: "\(then + 120_000)-0", from: .you, text: "I’ll bring the fabric samples.", at: then + 120_000),
                BotMessage(id: "\(at(1))-0", from: .person, name: "Ana", text: "Is the invoice out yet?", at: at(1)),
            ],
            "bot-routine": [
                BotMessage(id: "\(at(24 * 60 + 71))-0", from: .bot, text: "Two things today. **This is plain text**, including <script> and https://example.com.",
                           at: at(24 * 60 + 71)),
                BotMessage(id: "\(at(71))-0", from: .bot, text: "Three things today. The printer’s invoice is due on Friday. The fitting moved to Thursday at ten. And the shop’s numbers didn’t come in: the address didn’t answer.",
                           at: at(71)),
            ],
            "bot-numbers": [
                BotMessage(id: "\(at(8 * 24 * 60))-0", from: .bot, text: "Week 50 is in: 412 orders, 6% over last year.", at: at(8 * 24 * 60)),
            ],
        ]
    }()

    /// The one conversation a chat app's bot has here; a bot elsewhere has only its standing one.
    static func conversation(of bot: BotRow) -> BotConversation? {
        guard bot.platform == "telegram" else { return nil }
        let last = messages[bot.id]?.last
        return BotConversation(id: "demo-chat-ana", title: "Ana", at: last?.at ?? 0, waits: last?.from == .person)
    }

    static func add(_ message: BotMessage, to botId: String, mine: Bool) {
        messages[botId, default: []].append(message)
        DemoIntegrations.setBot(botId) { row in
            row.last = BotLast(text: message.text, at: message.at, mine: mine ? true : nil)
            if mine {
                (row.state, row.words, row.since) = (.working, "Working", message.at)
                row.look?.mood = .thinking
            } else {
                row.unread += 1
                (row.state, row.words, row.doing, row.since) = (.connected, "Connected", nil, nil)
                row.look?.mood = .idle
            }
        }
    }

    static func page(of bot: BotRow) -> BotPage {
        let now = RemoteCard.nowMs()
        let h: Int64 = 3_600_000
        guard bot.platform == "trek" else {
            // Newest first, as the computer sends them.
            let last = bot.last?.at ?? now - 6 * 60_000
            return BotPage(botId: bot.id, did: [BotDid(at: last, text: "A message came in"),
                                                 BotDid(at: last - 17 * h, text: "Answered in a chat"),
                                                 BotDid(at: last - 9 * 24 * h, text: "It took too long to answer", failed: true)])
        }
        var threads = (tasks[bot.id] ?? []).map {
            BotThread(threadId: $0.id, title: $0.title, at: now - $0.hoursAgo * h, words: $0.words, failed: $0.failed ? true : nil)
        }
        // The thread its chat is: still going, so it has no last words yet.
        if let tid = bot.threadId {
            threads.insert(BotThread(threadId: tid, title: tid == "t-fern" ? "Compare three plans" : "This morning’s reports", at: bot.last?.at ?? now), at: 0)
        }
        return BotPage(
            botId: bot.id, instructions: bot.detail.map { "\($0)." } ?? "", threads: threads,
            did: [BotDid(at: now - 10 * h, text: "Ran its routine")],
            schedule: bot.schedule, nextRun: bot.nextRun, lastRun: bot.schedule == nil ? nil : now - 10 * h,
            routine: bot.schedule == nil ? "" : bot.id == "bot-fern" ? "Gather the week’s reading and say which two are worth the time."
                : "List what needs me today, most urgent first.",
            may: BotMay(level: "Supervised", words: "Asks before every edit and command.", uses: bot.id == "bot-fern" ? ["Browser", "Drive"] : ["GitHub"],
                        starts: bot.id == "bot-hazel" ? ["A new report"] : nil),
            memory: [BotNote(text: "Prefers short lists", at: now - 3 * 24 * h, pinned: true, id: "n1"),
                     BotNote(text: "Mondays start with the planning thread", at: now - 24 * h, id: "n2"),
                     BotNote(text: "The printer is closed on Wednesdays", at: now - 6 * 24 * h, id: "n3")])
    }
}
