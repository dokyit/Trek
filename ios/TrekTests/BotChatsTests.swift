import Foundation
import Testing
@testable import Trek

/// Bots as chats over the link (feature `bot_chats`): the Mac's answers decode (from the fixture
/// its own test writes, and from the lines of crates/trek-remote/tests/protocol.rs), requests
/// encode as it reads them, a Mac from before it is asked for none of it, the list's order, how a
/// conversation is put together from pages, and the asking again while a screen is open.
@MainActor
struct BotChatsTests {
    // MARK: What the Mac sends

    private func decode(_ json: String) throws -> ServerMessage { try ServerMessage.decode(Data(json.utf8)) }

    /// The first line of the Mac's fixture: `bots`, with one bot that has everything and one from
    /// a platform that says none of it.
    private func fixtureBots() throws -> BotsList {
        guard case .bots(_, let list) = try IntegrationsTests.fixture()[0] else { throw AppError("not bots") }
        return list
    }

    @Test func eachBotSaysWhatItSaidLastAndIsDoing() throws {
        let list = try fixtureBots()
        let lead = try #require(list.bots.first { $0.id == "b1" })
        #expect(lead.last == BotLast(text: "Two things need you today.", at: 1_766_400_000_000, name: "Ana"))
        #expect(lead.unread == 1)
        #expect(lead.threadId == "t1" && lead.aboutThreadId == "t2")
        #expect(lead.look == BotLook(character: "fox", dressed: true, wears: "Beanie", mood: .working))
        #expect(lead.lead)
        #expect(lead.schedule == "every day at 08:30" && lead.nextRun == 1_766_478_600_000)
        #expect(lead.doing == "Read notes.md" && lead.since == 1_766_399_760_000)
        // What it had before is still there.
        #expect(lead.state == .working && lead.canPause == true && lead.avatar == "a1b2")

        // A bot with none of it: not known, never an error.
        let other = try #require(list.bots.first { $0.id == "b2" })
        #expect(other.last == nil && other.unread == 0 && other.threadId == nil && other.aboutThreadId == nil)
        #expect(other.look == nil && !other.lead && other.schedule == nil && other.nextRun == nil)
        #expect(other.doing == nil && other.since == nil)
        #expect(other.state == .needsKey && other.canTakeOver == true)
    }

    /// The Mac's own lines for a chat and a page, with every field they have.
    @Test func theMacsChatAndPageDecode() throws {
        let lines = try IntegrationsTests.fixture()
        #expect(lines.count == 6)
        guard case .botChat(_, let chat) = lines[4] else { Issue.record("not bot_chat"); return }
        #expect(chat.botId == "b2" && chat.conversation == "5f1c" && chat.more && chat.working)
        #expect(chat.messages.map(\.from) == [.you, .bot, .person])
        #expect(chat.messages[1] == BotMessage(id: "1766400004000-0", from: .bot, text: "Three things.", cut: true,
                                               at: 1_766_400_004_000, files: ["notes.pdf"]))
        #expect(chat.messages[2].name == "Ana")
        #expect(chat.conversations == [BotConversation(id: "5f1c", title: "Ana", at: 1_766_400_009_000, waits: true)])
        #expect(chat.unsent == [BotUnsent(id: "u1", text: "And yesterday?", why: "It took too long to answer", at: 1_766_400_020_000)])
        #expect(chat.cantSend == "This bot is paused: resume it to send.")

        guard case .botPage(_, let page) = lines[5] else { Issue.record("not bot_page"); return }
        #expect(page.botId == "b1" && page.instructions == "Plan the week." && page.routine == "List what needs me today.")
        // Each task says how it ended, and whether it stopped before it was done.
        #expect(page.threads == [
            BotThread(threadId: "t2", title: "Read the links", at: 1_766_400_000_000, words: "It took too long to answer", failed: true),
            BotThread(threadId: "t1", title: "List what needs me", at: 1_766_390_000_000, words: "Two things need you today."),
        ])
        #expect(page.did == [BotDid(at: 1_766_400_000_000, text: "Ran its routine", failed: true)])
        #expect(page.schedule == "every day at 08:30" && page.nextRun == 1_766_478_600_000 && page.lastRun == 1_766_392_200_000)
        #expect(page.may?.level == "Supervised" && page.may?.uses == ["Browser"])
        #expect(page.memory == [BotNote(text: "Prefers short lists", at: 1_766_300_000_000, pinned: true)])
    }

    /// A newer Mac's field in a shape this app doesn't know reads as missing; the bot stays.
    @Test func aFieldInAnotherShapeDoesntLoseTheBot() throws {
        let json = #"{"type":"bots","bots":[{"id":"x","name":"X","platform":"trek","state":"working","words":"Working","on":true,"last":"soon","unread":"many","look":{"character":"owl","mood":"dreaming"},"lead":1,"next_run":"tomorrow","since":{}}]}"#
        guard case .bots(_, let list) = try decode(json) else { Issue.record("not bots"); return }
        let bot = try #require(list.bots.first)
        #expect(bot.name == "X" && bot.state == .working)
        #expect(bot.last == nil && bot.unread == 0 && !bot.lead && bot.nextRun == nil && bot.since == nil)
        // A character or a mood it doesn't know: the name as sent, and the mood at rest.
        #expect(bot.look == BotLook(character: "owl", mood: .idle))
    }

    @Test func aConversationsPageDecodes() throws {
        let full = #"{"type":"bot_chat","re":"11","bot_id":"b7","conversation":"5f1c","messages":[{"id":"1766400000000-0","from":"you","text":"What changed?","at":1766400000000},{"id":"1766400004000-0","from":"person","name":"Ana","text":"Three things","cut":true,"at":1766400004000,"files":["notes.pdf"]}],"more":true,"working":true,"conversations":[{"id":"5f1c","title":"Ana","at":1766400004000,"waits":true}],"unsent":[{"id":"u1","text":"And yesterday?","why":"It took too long to answer","at":1766400020000}],"cant_send":"This bot is paused: resume it to send."}"#
        guard case .botChat(let re, let chat) = try decode(full) else { Issue.record("not bot_chat"); return }
        #expect(re == "11" && chat.botId == "b7" && chat.conversation == "5f1c")
        #expect(chat.messages == [
            BotMessage(id: "1766400000000-0", from: .you, text: "What changed?", at: 1_766_400_000_000),
            BotMessage(id: "1766400004000-0", from: .person, name: "Ana", text: "Three things", cut: true, at: 1_766_400_004_000,
                       files: ["notes.pdf"]),
        ])
        #expect(chat.more && chat.working)
        #expect(chat.conversations == [BotConversation(id: "5f1c", title: "Ana", at: 1_766_400_004_000, waits: true)])
        #expect(chat.unsent == [BotUnsent(id: "u1", text: "And yesterday?", why: "It took too long to answer", at: 1_766_400_020_000)])
        #expect(chat.cantSend == "This bot is paused: resume it to send.")

        guard case .botChat(_, let empty) = try decode(#"{"type":"bot_chat","re":"11","bot_id":"b7","messages":[]}"#) else {
            Issue.record("not bot_chat"); return
        }
        #expect(empty == BotChat(botId: "b7"))

        // A writer this app doesn't know is drawn as the bot, and a message it can't read is left out.
        let newer = #"{"type":"bot_chat","bot_id":"b7","messages":[{"id":"1","from":"moderator","text":"Hello","at":1},{"id":"2"}]}"#
        guard case .botChat(_, let page) = try decode(newer) else { Issue.record("not bot_chat"); return }
        #expect(page.messages == [BotMessage(id: "1", from: .bot, text: "Hello", at: 1)])
    }

    @Test func aBotsPageDecodes() throws {
        let full = #"{"type":"bot_page","re":"14","bot_id":"b1","instructions":"List what needs me","threads":[{"thread_id":"t1","title":"Today","at":1766400000000}],"did":[{"at":1766400000000,"text":"Ran its routine"},{"at":1766390000000,"text":"It took too long to answer","failed":true}],"schedule":"every day at 08:30","next_run":1766478600000,"last_run":1766392200000,"routine":"List what needs me today","may":{"level":"Supervised","words":"Asks before every edit and command.","uses":["Browser"],"starts":["An error happens too often"]},"memory":[{"text":"Prefers short lists","at":1766300000000,"pinned":true}]}"#
        guard case .botPage(let re, let page) = try decode(full) else { Issue.record("not bot_page"); return }
        #expect(re == "14" && page.botId == "b1" && page.instructions == "List what needs me")
        #expect(page.threads == [BotThread(threadId: "t1", title: "Today", at: 1_766_400_000_000)])
        #expect(page.did.map(\.text) == ["Ran its routine", "It took too long to answer"])
        #expect(page.did.map(\.failed) == [nil, true])
        #expect(page.schedule == "every day at 08:30" && page.nextRun == 1_766_478_600_000 && page.lastRun == 1_766_392_200_000)
        #expect(page.routine == "List what needs me today")
        #expect(page.may == BotMay(level: "Supervised", words: "Asks before every edit and command.", uses: ["Browser"],
                                   starts: ["An error happens too often"]))
        #expect(page.memory == [BotNote(text: "Prefers short lists", at: 1_766_300_000_000, pinned: true)])

        // A bot elsewhere: its id and nothing else.
        guard case .botPage(_, let bare) = try decode(#"{"type":"bot_page","re":"14","bot_id":"b7"}"#) else {
            Issue.record("not bot_page"); return
        }
        #expect(bare == BotPage(botId: "b7"))
    }

    // MARK: What the phone sends

    private func same(_ message: ClientMessage, id: String, as line: String) throws -> Bool {
        let theirs = try #require(try JSONSerialization.jsonObject(with: Data(line.utf8)) as? NSDictionary)
        return (message.json(id: id) as NSDictionary).isEqual(theirs)
    }

    /// Each as the line of the Mac's own test reads.
    @Test func requestsEncodeAsTheMacReadsThem() throws {
        #expect(try same(.botChat(botId: "b7", conversation: "5f1c", before: "1766400000000-0", limit: 50), id: "11",
                         as: #"{"type":"bot_chat","id":"11","bot_id":"b7","conversation":"5f1c","before":"1766400000000-0","limit":50}"#))
        #expect(try same(.botSend(botId: "b7", conversation: "5f1c", text: "And yesterday?"), id: "12",
                         as: #"{"type":"bot_send","id":"12","bot_id":"b7","conversation":"5f1c","text":"And yesterday?"}"#))
        #expect(try same(.botSeen(botId: "b7", conversation: "5f1c", taken: ["u1"]), id: "13",
                         as: #"{"type":"bot_seen","id":"13","bot_id":"b7","conversation":"5f1c","taken":["u1"]}"#))
        #expect(try same(.botPage(botId: "b1"), id: "14", as: #"{"type":"bot_page","id":"14","bot_id":"b1"}"#))
        // What isn't named isn't sent.
        #expect(try same(.botChat(botId: "b7"), id: "2", as: #"{"type":"bot_chat","id":"2","bot_id":"b7"}"#))
        #expect(try same(.botSend(botId: "b1", conversation: nil, text: "What needs me today?"), id: "5",
                         as: #"{"type":"bot_send","id":"5","bot_id":"b1","text":"What needs me today?"}"#))
        #expect(try same(.botSeen(botId: "b7", conversation: nil), id: "6", as: #"{"type":"bot_seen","id":"6","bot_id":"b7"}"#))
    }

    /// Words to a bot are the user's own: they don't wait for a connection to come back, and they
    /// go only after a yes. Reading a chat waits and asks nobody.
    @Test func wordsToABotAreTheUsersOwn() {
        let send = ClientMessage.botSend(botId: "b7", conversation: "5f1c", text: "And yesterday?")
        #expect(!HostLink.waits(send))
        #expect(send.sharedWith == .bot("b7"))
        #expect(!send.carriesSecret)
        for read in [ClientMessage.botChat(botId: "b7"), .botPage(botId: "b7"), .botSeen(botId: "b7", conversation: nil)] {
            #expect(HostLink.waits(read) && read.sharedWith == nil && !read.carriesSecret)
        }
        #expect(ReplyTimeout.seconds(for: .botChat(botId: "b7")) == ReplyTimeout.read)
        #expect(ReplyTimeout.seconds(for: .botPage(botId: "b7")) == ReplyTimeout.read)
        #expect(ReplyTimeout.seconds(for: send) == ReplyTimeout.action)
    }

    // MARK: A Mac with it, and one from before

    private func paired(botChats: Bool = true, asked: Bool = true) -> (AppModel, HostLink, RecordingBackend) {
        let backend = RecordingBackend()
        let link = HostLink(paired: PairedMac(address: "10.0.0.2:7420", token: "t", hostName: "Studio", hostId: "studio",
                                              transport: .tls(.full(String(repeating: "ab", count: 32)))), backend: backend)
        link.connection = .connected
        link.features = botChats ? [MacFeature.bots.rawValue, MacFeature.botChats.rawValue] : [MacFeature.bots.rawValue]
        link.after = { _, _ in }
        let model = asked ? AppModel(drafts: DraftStore(url: nil)) : AppModel.neverAsked()
        if asked { model.allowSharing() }
        model.links = [link]
        return (model, link, backend)
    }

    /// The Mac's answer to the last thing sent.
    private func answer(_ link: HostLink, _ backend: RecordingBackend, _ json: String) throws {
        let id = try #require(backend.sent.last?.id)
        link.reply(id, try decode(json))
    }

    @Test func aMacFromBeforeIsAskedForNoneOfIt() {
        let (model, link, backend) = paired(botChats: false)
        #expect(!link.botChats)
        var refusals = 0
        model.botChat("b7", on: link) { if case .failure = $0 { refusals += 1 } }
        model.botPage("b7", on: link) { if case .failure = $0 { refusals += 1 } }
        model.sendToBot("b7", name: "Research", text: "Hello", on: link) { if case .failure = $0 { refusals += 1 } }
        model.botSeen("b7", on: link)
        #expect(refusals == 3)
        #expect(backend.sent.isEmpty)
        #expect(MacFeature(rawValue: "bot_chats") == .botChats)

        let (_, newer, _) = paired()
        #expect(newer.botChats)
    }

    @Test func theFirstWordsToABotAskFirstAndThenGo() throws {
        let (model, link, backend) = paired(asked: false)
        var thread: String??
        model.sendToBot("b1", name: "Lead", text: "What needs me today?", on: link) { if case .success(let tid) = $0 { thread = tid } }
        #expect(backend.sent.isEmpty, "nothing leaves before a yes")
        let ask = try #require(model.sharingAsk)
        #expect(ask.recipient == SharingRecipient(agent: "Lead"))
        model.answerSharing(ask, allow: true)
        #expect(backend.kinds == ["bot_send"])
        // One of Trek's own: the ack names its new thread, as this app knows it.
        try answer(link, backend, #"{"type":"ack","re":"x","thread_id":"t9"}"#)
        #expect(thread == .some("studio:t9"))
    }

    @Test func aNoKeepsTheWords() throws {
        let (model, link, backend) = paired(asked: false)
        var why: String?
        model.sendToBot("b7", name: "Research", text: "Hello", on: link) { if case .failure(let no) = $0 { why = no.message } }
        model.answerSharing(try #require(model.sharingAsk), allow: false)
        #expect(backend.sent.isEmpty)
        #expect(why == SharingConsent.notSent)
    }

    @Test func aBotsFirstMessageShowsWhatWasAsked() {
        let sent = DemoBotChats.firstMessage("Fern", role: "Research", standing: "Watch prices.", ask: "What changed?\n\nNow: and since when?")
        let parts = MessageParts.of(sent)
        #expect(parts.bot == "Fern")
        #expect(parts.said == "What changed?\n\nNow: and since when?")
        let instructions = "Some rules.\n\nNow: do not display this.\n\nTrek keeps it on this computer and gives it to you next time."
        let ask = "What changed?\n\nNow: and since when?"
        let withMemory = DemoBotChats.firstMessage("Fern", role: "Research", standing: instructions, ask: ask)
        #expect(MessageParts.of(withMemory).said == ask)
        // Any other message is as it was written.
        #expect(MessageParts.of("You are right.\n\nGo on.").bot == nil)
        let prompt = "You are reviewing a draft.\n\nNow: tell me what changed."
        #expect(MessageParts.of(prompt).said == prompt && MessageParts.of(prompt).bot == nil)
        #expect(MessageParts.of("Now: tell me").said == "Now: tell me")
        // A handover's words start the same way and have no ask to cut to.
        let handover = "You are taking this conversation over from another agent."
        #expect(MessageParts.of(handover).said == handover && MessageParts.of(handover).bot == nil)
    }

    // MARK: A bot's alert, and words from elsewhere

    @Test func aBotsAlertOpensThatBot() throws {
        let (model, link, backend) = paired()
        // The alert names a thread and its computer, as every alert of a thread does.
        let alert = try #require(URL(string: "trek://open?thread=t2&host=\(link.id)"))
        #expect(model.openNotification(alert))
        #expect(model.openRequest == link.qualified("t2"))
        // The computer's bots are asked for, and the thread is then the chat of the bot it's about.
        guard case .bots? = backend.sent.last?.message else { Issue.record("the bots weren't asked for"); return }
        #expect(model.botOwning(link.qualified("t2")) == nil)
        model.botsFeed(on: link).take(try fixtureBots())
        #expect(model.botOwning(link.qualified("t2"))?.botId == "b1")
        // So is the thread its chat opens on. Any other thread stays a thread.
        #expect(model.botOwning(link.qualified("t1"))?.botId == "b1")
        #expect(model.botOwning(link.qualified("t9")) == nil)

        // A computer from before bots were chats: the thread opens as it always did.
        let (older, oldLink, oldBackend) = paired(botChats: false)
        #expect(older.openNotification(try #require(URL(string: "trek://open?thread=t2&host=\(oldLink.id)"))))
        #expect(older.openRequest == oldLink.qualified("t2") && oldBackend.sent.isEmpty)
    }

    @Test func wordsFromAnotherPlatformStayPlainText() {
        let said = "**Bold** _it_ [here](https://example.com) <b>x</b> https://example.com"
        // As a row draws them: every character as it came, in one run, with no link made.
        let drawn = BotTalkRowView.plain(said)
        #expect(String(drawn.characters) == said)
        #expect(drawn.runs.count == 1 && drawn.runs.allSatisfy { $0.link == nil && $0.inlinePresentationIntent == nil })
        // They reach the row unchanged, and so does the list's line.
        var chat = BotTranscript()
        chat.messages = [BotMessage(id: "1-0", from: .person, name: "Ana", text: said, at: ago(3))]
        let rows = BotTalkRows.of(chat, undelivered: [], as: "Trek on Telegram", now: tuesday, calendar: utc)
        #expect(rows.contains { if case .message(let message, _) = $0 { message.text == said } else { false } })
        let row = BotRow(id: "b", name: "B", platform: "telegram", state: .connected, words: "Connected", on: true,
                         last: BotLast(text: said, at: ago(3), name: "Ana"))
        #expect(BotLine.of(row, now: tuesday, calendar: utc).detail == "Ana: " + said)
    }

    @Test func theDemoMacServesIt() throws {
        #expect(MockHost.features.contains(MacFeature.botChats.rawValue))
        #expect(DemoIntegrations.bots.contains { $0.look != nil } && DemoIntegrations.bots.contains { $0.last != nil })
        let page = DemoBotChats.page(of: try #require(DemoIntegrations.bots.first { $0.platform == "trek" }))
        #expect(page.may != nil && !page.memory.isEmpty)
        let fern = try #require(DemoIntegrations.bots.first { $0.id == "bot-fern" })
        let next = try #require(DemoBotChats.page(of: fern).nextRun)
        let date = Date(timeIntervalSince1970: Double(next) / 1000)
        let parts = Calendar.current.dateComponents([.weekday, .hour, .minute], from: date)
        #expect(parts.weekday == 2 && parts.hour == 9 && parts.minute == 0)
        // Between them the demo's bots stand every way a row can.
        let states = Set(DemoIntegrations.bots.map(\.state))
        #expect(states.isSuperset(of: [.connected, .working, .needsYou, .needsKey, .paused, .error]))
        #expect(DemoIntegrations.bots.contains { $0.look == nil })
    }

    // MARK: The list's order

    private func bot(_ id: String, _ state: BotState = .connected, last: Int64? = nil, lead: Bool = false) -> BotRow {
        BotRow(id: id, name: id, platform: "trek", state: state, words: "", on: true,
               last: last.map { BotLast(text: "…", at: $0) }, lead: lead)
    }

    @Test func thoseThatNeedYouComeFirstThenThoseAtWork() {
        let order = BotsOrder([
            bot("quiet-old", last: 10), bot("at-work", .working, last: 5), bot("silent"), bot("key", .needsKey, last: 1),
            bot("quiet-new", last: 30), bot("asks", .needsYou, last: 20), bot("paused", .paused, last: 40), bot("silent-2"),
        ])
        #expect(order.sorted.map(\.id) == ["asks", "key", "at-work", "paused", "quiet-new", "quiet-old", "silent", "silent-2"])
        // Nobody leads: the first of them stands at the top, and isn't listed twice.
        #expect(order.lead?.id == "asks")
        #expect(order.rest.map(\.id) == ["key", "at-work", "paused", "quiet-new", "quiet-old", "silent", "silent-2"])
    }

    // MARK: A bot's line, and a chat's rows

    private var utc: Calendar {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC") ?? .gmt
        calendar.locale = Locale(identifier: "en_US_POSIX")
        return calendar
    }

    /// Tuesday 22 December 2026, 09:41 UTC.
    private let tuesday = Date(timeIntervalSince1970: 1_797_932_460)
    private func ago(_ minutes: Double) -> Int64 { Int64((tuesday.timeIntervalSince1970 - minutes * 60) * 1000) }

    @Test func aBotsLineSaysHowItStandsThenWhatItIsAtOrSaidLast() {
        func line(_ bot: BotRow) -> BotLine { BotLine.of(bot, now: tuesday, calendar: utc) }
        func row(_ state: BotState, words: String = "", detail: String? = nil, last: BotLast? = nil, unread: Int = 0,
                 doing: String? = nil, since: Int64? = nil) -> BotRow {
            BotRow(id: "b", name: "B", platform: "trek", detail: detail, state: state, words: words, on: state != .paused,
                   last: last, unread: unread, doing: doing, since: since)
        }
        // At work: for how long, and what it's doing rather than what was said.
        let working = line(row(.working, words: "Working", last: BotLast(text: "On it.", at: ago(10)), doing: "Reading the third page", since: ago(4.2)))
        #expect(working.state == "Working 4m" && working.tone == .working && working.detail == "Reading the third page")
        #expect(line(row(.working, since: ago(125))).state == "Working 2h 5m")
        #expect(line(row(.working)).state == "Working")
        // What was said last, with who said it.
        let asks = line(row(.needsYou, words: "Needs you", last: BotLast(text: "May I close the two reports?", at: ago(5)), unread: 1))
        #expect(asks.state == "Needs you" && asks.tone == .needs && asks.detail == "May I close the two reports?" && asks.fresh)
        #expect(line(row(.connected, words: "Connected", last: BotLast(text: "Is the invoice out yet?", at: ago(1.5), name: "Ana"))).detail
                == "Ana: Is the invoice out yet?")
        #expect(line(row(.connected, last: BotLast(text: "Thanks", at: ago(3), mine: true))).detail == "You: Thanks")
        // The computer's own word for a state this app has none for; "Connected" says nothing.
        #expect(line(row(.connected, words: "Finished", last: BotLast(text: "Three things today.", at: ago(70)))).state == "Finished")
        #expect(line(row(.connected, words: "Connected")).state == nil)
        // Its words where they say more, and what it's for when there's nothing else.
        #expect(line(row(.connected, words: "Next run: weekdays 08:30", detail: "Plans the week")).detail == "Next run: weekdays 08:30")
        #expect(line(row(.paused, words: "Paused", detail: "Watches the tracker")) == BotLine(state: "Paused", tone: .quiet, detail: "Watches the tracker"))
        // Why it stopped and what it needs come before what was said.
        let stopped = line(row(.error, words: "Another app reads its messages", last: BotLast(text: "Hello", at: ago(9))))
        #expect(stopped.state == "Stopped" && stopped.tone == .stopped && stopped.detail == "Another app reads its messages")
        // Words that only say the state again aren't said twice.
        #expect(line(row(.needsKey, words: "Needs its key again")).detail == nil)
        // Why it stopped is said after the word, once.
        let why = line(row(.error, words: "Stopped: the address didn't answer"))
        #expect(why.state == "Stopped" && why.detail == "the address didn't answer")
        #expect(line(row(.needsYou)).spoken == "Needs you")
    }

    @Test func aBotsPageSaysHowItStandsAndWhenItRuns() {
        func standing(_ bot: BotRow) -> BotLine { BotLine.standing(bot, now: tuesday, calendar: utc) }
        func row(_ state: BotState, words: String = "", last: BotLast? = nil, doing: String? = nil) -> BotRow {
            BotRow(id: "b", name: "B", platform: "trek", state: state, words: words, on: state != .paused, last: last, doing: doing)
        }
        // Always a word, and what it's at; what it said last is in its chat.
        #expect(standing(row(.connected, words: "Connected", last: BotLast(text: "Hello", at: ago(3)))) == BotLine(state: "Ready"))
        #expect(standing(row(.working, last: BotLast(text: "On it.", at: ago(3)), doing: "Reading the third page")).detail == "Reading the third page")
        #expect(standing(row(.working, last: BotLast(text: "On it.", at: ago(3)))).detail == nil)
        #expect(standing(row(.error, words: "Stopped: the address didn't answer")).detail == "the address didn't answer")
        #expect(standing(row(.paused, words: "Paused", last: BotLast(text: "Done", at: ago(3)))) == BotLine(state: "Paused", tone: .quiet))

        func runs(_ schedule: String?, next: Double? = nil, on: Bool = true) -> String {
            BotLine.runs(schedule: schedule, next: next.map { ago(-$0) }, on: on, now: tuesday, calendar: utc)
        }
        #expect(runs(nil) == "When you ask" && runs(" ") == "When you ask")
        #expect(runs("mondays at 09:00") == "Mondays at 09:00")
        // The day's own order is the reader's ("28 Dec", "Dec 28").
        let later = runs("mondays at 09:00", next: 6 * 24 * 60)
        #expect(later.hasPrefix("Mondays at 09:00 · next ") && later.contains("28") && later.contains("Dec"))
        #expect(runs("weekdays at 08:30", next: 23 * 60) == "Weekdays at 08:30 · next Wed")
        // Never the day it names already ("Mondays … next Mon"): the date then.
        let monday = runs("mondays at 09:00", next: 6 * 24 * 60 - 30)
        #expect(!monday.hasSuffix("Mon") && monday.contains("28") && monday.contains("Dec"))
        #expect(BotLine.lives(on: "Telegram") == "On Telegram" && BotLine.lives(on: "An API") == "On an API")
        // Beside the word "Asks", the computer's sentence doesn't say it again.
        #expect(BotLine.asks("Asks before every edit and command.") == "before every edit and command")
        #expect(BotLine.asks("Applies file edits automatically. Asks before running commands.") == "before running commands")
        #expect(BotLine.asks("Works on its own. Checks with you before risky actions.") == "Works on its own. Checks with you before risky actions")
        #expect(runs("fridays at 17:00", next: 60, on: false) == "Fridays at 17:00 · not while paused")
    }

    @Test func aScheduleIsSentInTheWordsTheComputersFieldTakes() {
        // "daily 09:00", "weekdays 08:30", "mondays 09:00", "every 4h": what its schedule field reads.
        #expect(BotRuns().text == "" && BotRuns().said == "When you ask")
        #expect(BotRuns(kind: .daily).text == "daily 09:00")
        #expect(BotRuns(kind: .weekdays, hour: 8, minute: 30).text == "weekdays 08:30")
        #expect(BotRuns(kind: .weekly, hour: 17, minute: 5, day: 4).text == "fridays 17:05")
        #expect(BotRuns(kind: .weekly, day: 4).said == "Fridays at 09:00")
        #expect(BotRuns(kind: .hours).text == "every 4h" && BotRuns(kind: .hours, every: 1).said == "Every hour")
        // Never a time or a gap the computer would refuse.
        #expect(BotRuns(kind: .hours, every: 40).text == "every 24h" && BotRuns(kind: .hours, every: 0).text == "every 1h")
        #expect(BotRuns(kind: .daily, hour: 30, minute: 75).text == "daily 23:59")
        #expect(BotRuns(kind: .weekly, day: 9).text == "sundays 09:00")
    }

    @Test func aRowSaysWhenInAsLittleRoomAsItHas() {
        func when(_ minutes: Double) -> String { BotLine.when(ago(minutes), now: tuesday, calendar: utc) }
        #expect(when(0.5) == "now")
        #expect(when(5).contains("9:36"))
        #expect(when(4 * 24 * 60) == "Fri")
        #expect(when(30 * 24 * 60).contains("22") && when(30 * 24 * 60).contains("Nov"))
    }

    @Test func answerActionsUseOnlyTheEndOfTheirOwnTurn() {
        let bodies: [ItemBody] = [
            .assistant(text: "Older page", streaming: false), .turnEnd(tookSecs: 10),
            .user(text: "Check it", images: 0), .assistant(text: "Checking", streaming: false),
            .assistant(text: "Done", streaming: false), .turnEnd(tookSecs: 15),
            .user(text: "Again", images: 0), .assistant(text: "Still working", streaming: true),
        ]
        let blocks = bodies.enumerated().compactMap { i, body in
            Block.single(TItem(id: "i\(i)", seq: Int64(i), body: body))
        }
        let actions = BotAnswerActions.byMessage(blocks, ends: Set(Block.turnEnds(blocks, open: true)))
        #expect(actions["i0"] == BotAnswerActions(end: "i1", hasPrompt: false))
        #expect(actions["i3"] == BotAnswerActions(end: "i5", hasPrompt: true))
        #expect(actions["i4"] == actions["i3"])
        #expect(actions["i7"] == nil)
    }

    @Test func aChatsRowsHaveALineForEachDayAndSayWhoSentAsTheBot() {
        var chat = BotTranscript()
        chat.take(BotChat(botId: "b", messages: [
            BotMessage(id: "1", from: .person, name: "Ana", text: "Can we move the fitting?", at: ago(24 * 60 + 60)),
            BotMessage(id: "2", from: .bot, text: "Thursday is free.", at: ago(24 * 60 + 59)),
            BotMessage(id: "3", from: .you, text: "I'll bring the samples.", at: ago(24 * 60 + 30)),
            BotMessage(id: "4", from: .person, name: "Ana", text: "Is the invoice out yet?", at: ago(1)),
        ]))
        chat.sending("On its way", at: ago(0.2))
        let stuck = BotUnsent(id: "here-1", text: "Didn't go", why: "This bot is paused.", at: ago(0.5))
        let rows = BotTalkRows.of(chat, undelivered: [stuck], as: "Trek on Telegram", now: tuesday, calendar: utc)
        #expect(rows.map { $0.id.split(separator: " ").first.map(String.init) ?? "" }
                == ["day", "message", "message", "message", "day", "message", "undelivered", "pending"])
        guard case .day(let first, _) = rows[0], case .day(let second, _) = rows[4] else { Issue.record("no day lines"); return }
        #expect(first == "Yesterday" && second == "Today")
        // The user's own says it went as the bot; of the others, the last of a day says when.
        guard case .message(_, let ana) = rows[1], case .message(_, let mine) = rows[3], case .message(_, let newest) = rows[5] else {
            Issue.record("no messages"); return
        }
        #expect(ana == nil && mine?.hasPrefix("You, as Trek on Telegram · ") == true && newest != nil)
        // Days further back: the weekday within a week, then the date.
        #expect(BotTalkRows.day(ago(3 * 24 * 60), now: tuesday, calendar: utc) == "Saturday")
        #expect(BotTalkRows.day(ago(40 * 24 * 60), now: tuesday, calendar: utc).contains("November"))
        #expect(Set(rows.map(\.id)).count == rows.count)
        // An older failed message can bring yesterday and today back after the newest message.
        let older = BotUnsent(id: "here-2", text: "Early", why: "Paused", at: ago(24 * 60 + 30))
        let repeated = BotTalkRows.of(chat, undelivered: [older], as: "Research", now: tuesday, calendar: utc)
        #expect(Set(repeated.map(\.id)).count == repeated.count)
    }

    @Test func theFirstLeadTheMacListsStandsAtTheTop() {
        let order = BotsOrder([bot("a", last: 9), bot("lead-1", lead: true), bot("asks", .needsYou), bot("lead-2", last: 99, lead: true)])
        #expect(order.lead?.id == "lead-1")
        #expect(order.rest.map(\.id) == ["asks", "lead-2", "a"])
        #expect(BotsOrder([]).lead == nil && BotsOrder([]).sorted.isEmpty)
    }

    // MARK: A conversation, from pages

    private func said(_ n: Int, _ from: BotWriter = .bot, _ text: String? = nil) -> BotMessage {
        BotMessage(id: "\(n)-0", from: from, text: text ?? "message \(n)", at: Int64(n))
    }

    private func page(_ messages: [BotMessage], more: Bool = false, working: Bool = false, unsent: [BotUnsent] = []) -> BotChat {
        BotChat(botId: "b7", conversation: "5f1c", messages: messages, more: more, working: working, unsent: unsent)
    }

    @Test func theNewestPageJoinsWhatIsHeld() {
        var chat = BotTranscript()
        chat.take(page([said(3), said(4)], more: true))
        #expect(chat.messages.map(\.id) == ["3-0", "4-0"] && chat.more && chat.conversation == "5f1c")

        // Earlier ones as the user scrolls up, without doubling the one both pages have.
        chat.take(earlier: page([said(1), said(2), said(3)]), before: "3-0")
        #expect(chat.messages.map(\.id) == ["1-0", "2-0", "3-0", "4-0"] && !chat.more)

        // The newest again: one changed, one new. What's held from before it stays.
        chat.take(page([said(3), said(4, .bot, "message 4, finished"), said(5)], more: true, working: true))
        #expect(chat.messages.map(\.id) == ["1-0", "2-0", "3-0", "4-0", "5-0"])
        #expect(chat.messages[3].text == "message 4, finished")
        #expect(!chat.more && chat.working, "`more` is about what's before the oldest held")

        // A page for earlier ones that comes after the list was replaced is dropped.
        chat.take(page([said(8), said(9)], more: true))
        #expect(chat.messages.map(\.id) == ["8-0", "9-0"] && chat.more)
        chat.take(earlier: page([said(0)]), before: "1-0")
        #expect(chat.messages.map(\.id) == ["8-0", "9-0"])
    }

    @Test func anOwnCopyStaysUntilTheMacHasTheWords() {
        var chat = BotTranscript()
        chat.take(page([said(1, .you, "Hello"), said(2)]))
        chat.sending("Hello", at: 3)
        chat.sending("Hello", at: 4)
        #expect(chat.pending.count == 2)

        // The same words from before it was sent aren't it.
        chat.take(page([said(1, .you, "Hello"), said(2)], working: true))
        #expect(chat.pending.count == 2)

        // One arrives: one copy goes, and the other still waits for its own.
        chat.take(page([said(1, .you, "Hello"), said(2), said(5, .you, "Hello")], working: true))
        #expect(chat.pending.count == 1)
        chat.take(page([said(1, .you, "Hello"), said(2), said(5, .you, "Hello")], working: true))
        #expect(chat.pending.count == 1)

        // The other didn't go: the Mac says why, and its entry stands for the copy.
        let unsent = BotUnsent(id: "u1", text: "Hello", why: "It took too long to answer", at: 6)
        chat.take(page([said(1, .you, "Hello"), said(2), said(5, .you, "Hello")], unsent: [unsent]))
        #expect(chat.pending.isEmpty && chat.unsent == [unsent])

        // Refused outright: the copy is dropped, and the words go back in the box.
        let copy = chat.sending("Again", at: 7)
        chat.drop(copy)
        #expect(chat.pending.isEmpty)
    }

    // MARK: Asking again

    @Test func theChatIsAskedFasterWhileTheBotIsAtIt() {
        #expect(BotPace.list == .seconds(5))
        #expect(BotPace.chat(working: false) == .seconds(3))
        #expect(BotPace.chat(working: true) == .seconds(1))
    }

    @Test func oneAskOfTheListIsOnItsWayAtATime() throws {
        let (model, link, backend) = paired()
        let feed = BotsFeed(link: link)
        feed.ask(model)
        feed.ask(model)
        #expect(backend.kinds == ["bots"], "a slow answer is waited for")
        try answer(link, backend, #"{"type":"bots","bots":[{"id":"b1","name":"Lead","platform":"trek","state":"working","words":"Working","on":true}]}"#)
        #expect(feed.list?.bots.map(\.id) == ["b1"])
        #expect(feed.order.lead?.id == "b1")

        // An action's answer is newer than an ask that left before it.
        feed.ask(model)
        feed.take(BotsList(bots: []))
        try answer(link, backend, #"{"type":"bots","bots":[{"id":"b1","name":"Lead","platform":"trek","state":"working","words":"Working","on":true}]}"#)
        #expect(feed.list?.bots.isEmpty == true)
        feed.ask(model)
        #expect(backend.kinds == ["bots", "bots", "bots"])
    }

    @Test func anOpenChatFillsSendsAndSaysWhatWasSeen() throws {
        let (model, link, backend) = paired()
        let feed = BotChatFeed(link: link, botId: "b7")
        feed.front(true, model)
        feed.ask(model)
        #expect(backend.kinds == ["bot_chat"], "nothing is seen before it's shown")
        try answer(link, backend, #"{"type":"bot_chat","bot_id":"b7","conversation":"5f1c","messages":[{"id":"1-0","from":"person","name":"Ana","text":"Is the invoice out yet?","at":1}]}"#)
        #expect(feed.loaded && feed.chat.messages.count == 1 && feed.pace == .seconds(3))
        // In front with something new: seen, once.
        #expect(backend.kinds == ["bot_chat", "bot_seen"])
        #expect(try same(backend.sent[1].message, id: "0", as: #"{"type":"bot_seen","id":"0","bot_id":"b7","conversation":"5f1c"}"#))

        // Words go to the conversation on screen, with an own copy until the Mac has them.
        var back: String?
        feed.send("It went out at nine.", name: "Trek on Telegram", model) { back = $0 }
        #expect(feed.chat.pending.map(\.text) == ["It went out at nine."] && feed.pace == .seconds(1))
        #expect(try same(try #require(backend.sent.last).message, id: "0",
                         as: #"{"type":"bot_send","id":"0","bot_id":"b7","conversation":"5f1c","text":"It went out at nine."}"#))
        try answer(link, backend, #"{"type":"ack","re":"x"}"#)
        // Asked once more after the send, by its conversation.
        #expect(backend.kinds == ["bot_chat", "bot_seen", "bot_send", "bot_chat"])
        try answer(link, backend, #"{"type":"bot_chat","bot_id":"b7","conversation":"5f1c","messages":[{"id":"1-0","from":"person","name":"Ana","text":"Is the invoice out yet?","at":1},{"id":"2-0","from":"you","text":"It went out at nine.","at":2}]}"#)
        #expect(feed.chat.pending.isEmpty && feed.chat.messages.count == 2 && back == nil)
        #expect(backend.kinds.last == "bot_seen")
    }

    /// The Mac keeps nothing of words it refuses: they stay in the chat here, with why and a
    /// way to send them again.
    @Test func refusedWordsStayInTheChat() throws {
        let (model, link, backend) = paired()
        let feed = BotChatFeed(link: link, botId: "b7")
        var back: String?
        feed.send("Hello", name: "Research", model) { back = $0 }
        try answer(link, backend, #"{"type":"error","re":"x","code":"conflict","message":"This bot is paused: resume it to send."}"#)
        #expect(back == "This bot is paused: resume it to send.")
        #expect(feed.chat.pending.isEmpty)
        #expect(feed.stuck.map(\.text) == ["Hello"] && feed.stuck.first?.why == "This bot is paused: resume it to send.")
        #expect(feed.undelivered == feed.stuck)
        #expect(backend.kinds == ["bot_send"], "refused: nothing went, so nothing is asked again")

        // Sent again: it leaves the list and goes as any message does.
        let entry = try #require(feed.stuck.first)
        feed.again(entry, name: "Research", model)
        #expect(feed.stuck.isEmpty && feed.chat.pending.map(\.text) == ["Hello"])
        #expect(backend.kinds == ["bot_send", "bot_send"], "kept only here: the Mac isn't told of it")
        // Refused once more, then put back in the box: it's gone from the chat.
        try answer(link, backend, #"{"type":"error","re":"x","code":"conflict","message":"Still paused."}"#)
        feed.take(try #require(feed.stuck.first), model)
        #expect(feed.undelivered.isEmpty && backend.kinds == ["bot_send", "bot_send"])
    }

    @Test func aLateRefusalAndADraftStayWithTheirRecipient() throws {
        let (model, link, backend) = paired()
        let feed = BotChatFeed(link: link, botId: "b7")
        feed.ask(model)
        let first = #"{"type":"bot_chat","bot_id":"b7","conversation":"first","messages":[]}"#
        try answer(link, backend, first)
        feed.send("For the first chat", name: "Research", model)
        let request = try #require(backend.sent.last?.id)
        model.botComposer("b7", on: link, conversation: "first").draft = "One more thing"
        feed.open("second", model)
        try answer(link, backend, #"{"type":"bot_chat","bot_id":"b7","conversation":"second","messages":[]}"#)
        link.reply(request, try decode(#"{"type":"error","re":"x","code":"conflict","message":"Paused"}"#))
        #expect(feed.undelivered.isEmpty && feed.chat.pending.isEmpty)
        #expect(model.botComposer("b7", on: link, conversation: "second").draft.isEmpty)
        feed.open("first", model)
        try answer(link, backend, first)
        #expect(feed.undelivered.map(\.text) == ["For the first chat"] && feed.chat.pending.isEmpty)
        #expect(model.botComposer("b7", on: link, conversation: "first").draft == "One more thing")
    }

    @Test func theFirstSendCanGainAChatKeyBeforeItsRefusal() throws {
        let (model, link, backend) = paired()
        let feed = BotChatFeed(link: link, botId: "b7")
        feed.ask(model)
        try answer(link, backend, #"{"type":"bot_chat","bot_id":"b7","messages":[]}"#)
        feed.send("First message", name: "Research", model)
        let sent = try #require(backend.sent.last?.id)
        let first = #"{"type":"bot_chat","bot_id":"b7","conversation":"first","messages":[]}"#
        feed.ask(model)
        try answer(link, backend, first)
        feed.open("second", model)
        try answer(link, backend, #"{"type":"bot_chat","bot_id":"b7","conversation":"second","messages":[]}"#)
        link.reply(sent, try decode(#"{"type":"error","re":"x","code":"conflict","message":"Paused"}"#))
        #expect(feed.undelivered.isEmpty)
        feed.open("first", model)
        try answer(link, backend, first)
        #expect(feed.chat.pending.isEmpty && feed.undelivered.map(\.text) == ["First message"])
    }

    @Test func aRepeatedMessageIsMatchedOnlyOnceAcrossChats() throws {
        let (model, link, backend) = paired()
        let feed = BotChatFeed(link: link, botId: "b7")
        feed.ask(model)
        try answer(link, backend, #"{"type":"bot_chat","bot_id":"b7","conversation":"first","messages":[]}"#)
        feed.send("Hi", name: "Research", model)
        let sent = try #require(backend.sent.last?.id)
        feed.send("Hi", name: "Research", model)
        let once = #"{"type":"bot_chat","bot_id":"b7","conversation":"first","messages":[{"id":"1-0","from":"you","text":"Hi","at":1}]}"#
        feed.ask(model)
        try answer(link, backend, once)
        #expect(feed.chat.pending.count == 1)
        feed.open("second", model)
        try answer(link, backend, #"{"type":"bot_chat","bot_id":"b7","conversation":"second","messages":[]}"#)
        // The chat already showed the first send before the reply failed.
        link.reply(sent, try decode(#"{"type":"error","re":"x","code":"conflict","message":"Paused"}"#))
        feed.open("first", model)
        try answer(link, backend, once)
        #expect(feed.chat.pending.count == 1 && feed.undelivered.isEmpty)
    }

    @Test func aChatIsMarkedSeenAgainAfterARefusal() throws {
        let (model, link, backend) = paired()
        let feed = BotChatFeed(link: link, botId: "b7")
        let page = #"{"type":"bot_chat","bot_id":"b7","conversation":"first","messages":[{"id":"1-0","from":"bot","text":"Hi","at":1}]}"#
        feed.front(true, model)
        feed.ask(model)
        try answer(link, backend, page)
        #expect(backend.kinds.last == "bot_seen")
        try answer(link, backend, #"{"type":"error","re":"x","code":"conflict","message":"Try again"}"#)
        feed.ask(model)
        try answer(link, backend, page)
        #expect(backend.kinds.last == "bot_seen")
        try answer(link, backend, #"{"type":"ack","re":"x"}"#)
        feed.ask(model)
        try answer(link, backend, page)
        #expect(backend.kinds.last == "bot_chat")
    }

    @Test func forgettingAComputerForgetsItsBotDrafts() {
        let (model, link, _) = paired()
        let draft = model.botComposer("b7", on: link, conversation: "first")
        draft.draft = "For this computer"
        let feed = model.botChatFeed("b7", on: link)
        model.detach(link)
        model.drafts.forget(host: link.id)
        draft.draft = "Late edit"
        #expect(model.botComposer("b7", on: link, conversation: "first").draft.isEmpty)
        #expect(model.botChatFeed("b7", on: link) !== feed)
    }

    /// The Mac's key for a chat is good until Trek quits there.
    @Test func aChatTheMacForgotIsAskedForAgainWithoutItsKey() throws {
        let (model, link, backend) = paired()
        let feed = BotChatFeed(link: link, botId: "b7")
        feed.ask(model)
        try answer(link, backend, #"{"type":"bot_chat","bot_id":"b7","conversation":"old","messages":[{"id":"1-0","from":"bot","text":"Hello","at":1}]}"#)
        feed.ask(model)
        try answer(link, backend, #"{"type":"error","re":"x","code":"not_found","message":"That chat isn't open any more"}"#)
        #expect(!feed.gone)
        #expect(try same(try #require(backend.sent.last).message, id: "0", as: #"{"type":"bot_chat","id":"0","bot_id":"b7"}"#))
        try answer(link, backend, #"{"type":"bot_chat","bot_id":"b7","conversation":"new","messages":[{"id":"1-0","from":"bot","text":"Hello","at":1}]}"#)
        #expect(feed.chat.conversation == "new" && feed.chat.messages.count == 1)

        // Without a key, `not_found` is the bot itself: it's gone, and isn't asked for again.
        feed.open("other", model)
        try answer(link, backend, #"{"type":"error","re":"x","code":"not_found","message":"No such chat"}"#)
        try answer(link, backend, #"{"type":"error","re":"x","code":"not_found","message":"That bot isn't here any more"}"#)
        #expect(feed.gone)
        let asked = backend.sent.count
        feed.ask(model)
        #expect(backend.sent.count == asked)
    }

    @Test func anUnsentEntryIsNamedUntilTheMacLetsItGo() throws {
        let (model, link, backend) = paired()
        let feed = BotChatFeed(link: link, botId: "b7")
        feed.ask(model)
        let withUnsent = #"{"type":"bot_chat","bot_id":"b7","conversation":"5f1c","messages":[],"unsent":[{"id":"u1","text":"And yesterday?","why":"It took too long to answer","at":5}]}"#
        try answer(link, backend, withUnsent)
        let entry = try #require(feed.unsent.first)
        feed.take(entry, model)
        #expect(feed.unsent.isEmpty, "dealt with here, whatever the Mac still lists")
        #expect(try same(try #require(backend.sent.last).message, id: "0",
                         as: #"{"type":"bot_seen","id":"0","bot_id":"b7","conversation":"5f1c","taken":["u1"]}"#))
        // Still listed by an answer that left before: not shown again.
        feed.ask(model)
        try answer(link, backend, withUnsent)
        #expect(feed.unsent.isEmpty && feed.taken == ["u1"])
        feed.ask(model)
        try answer(link, backend, #"{"type":"bot_chat","bot_id":"b7","conversation":"5f1c","messages":[]}"#)
        #expect(feed.taken.isEmpty)
    }
}

/// Whose chat is open on the Bots page: pushed over the list, or beside it.
struct BotsOpenTests {
    private let bots = ["hazel", "fern", "moss"]

    /// The launch that fell back, as its log has it: the bots arrive, the page goes side by
    /// side, and in the same pass a chat is picked. The list's stack is being taken down in that
    /// pass. The pick was a push onto it, and the stack stayed up with the chat pushed. (One
    /// build opened 40 times each way in turns: 13 fell back with the pick written to what the
    /// stack is bound to, none without.)
    @Test func thePickMadeAsSideBySideBeginsIsNoPushOntoTheListsStack() {
        var open = BotsOpen()
        open.settle(first: "hazel") { bots.contains($0) }
        #expect(open.beside == "hazel")
        #expect(open.pushed == nil, "what the list's stack is bound to must not change as the stack goes")
    }

    @Test func aChatThatWasPushedStandsBesideTheListWhenThePaneWidens() {
        var open = BotsOpen()
        open.pick("fern", sideBySide: false)
        #expect(open.pushed == "fern")
        open.settle(first: "hazel") { bots.contains($0) }
        #expect(open.beside == "fern")
        #expect(open.pushed == "fern", "left as it was: the stack is on its way out")
    }

    /// Side by side with Moss, then upright: Moss is pushed. Back, and Fern is opened. On its
    /// side again, Fern stands beside the list, not the chat that stood there before.
    @Test func theChatOpenedInOneColumnIsTheOneBesideTheListNext() {
        var open = BotsOpen()
        open.pick("moss", sideBySide: true)
        open.settle(first: "hazel") { bots.contains($0) }
        open.narrowed(picks: 3)
        #expect(open.pushed == "moss")
        open.pushed = nil
        open.pick("fern", sideBySide: false)
        open.settle(first: "hazel") { bots.contains($0) }
        #expect(open.beside == "fern")
    }

    /// Opened in one column, then back at the list: wider, that chat stands beside the list, not
    /// the first bot's.
    @Test func theChatOpenedAndLeftInOneColumnStandsBesideTheListNext() {
        var open = BotsOpen()
        open.pick("fern", sideBySide: false)
        open.pushed = nil
        open.settle(first: "hazel") { bots.contains($0) }
        #expect(open.beside == "fern")
    }

    /// Back at the list in one column, with no chat open: the last one stands beside it again.
    @Test func theLastChatStandsBesideTheListAgainAfterTheListAlone() {
        var open = BotsOpen()
        open.pick("moss", sideBySide: true)
        open.narrowed(picks: 3)
        open.pushed = nil
        open.settle(first: "hazel") { bots.contains($0) }
        #expect(open.beside == "moss")
    }

    /// The list is sorted again as bots ask and finish: the chat beside it stays.
    @Test func thePickStaysWhileTheComputerHasIt() {
        var open = BotsOpen()
        open.pick("moss", sideBySide: true)
        open.settle(first: "hazel") { bots.contains($0) }
        #expect(open.beside == "moss")
        open.settle(first: "fern") { $0 != "moss" }
        #expect(open.beside == "fern", "removed on the computer: who needs the user most")
    }

    @Test func aPickBesideTheListIsPushedWhenThePaneNarrows() {
        var open = BotsOpen()
        open.pick("fern", sideBySide: false)
        open.settle(first: "hazel") { bots.contains($0) }
        open.pick("moss", sideBySide: true)
        #expect(open.pushed == nil, "the old stack's chat isn't what comes back with the stack")
        open.narrowed(picks: 3)
        #expect(open.pushed == "moss")
        // One chat is the screen itself.
        open.narrowed(picks: 1)
        #expect(open.pushed == nil)
    }
}

/// Bots as a list beside a chat on an iPad, and the sidebar's room it takes.
struct BotsRoomTests {
    /// The window decides, with its sidebar counted in: an iPad on its side has the room, an
    /// upright one doesn't, and one chat is never a list beside a chat.
    @Test func theWindowDecides() {
        #expect(BotsRoom.sideBySide(whole: 1180, sidebar: 340, picks: 8))
        #expect(!BotsRoom.sideBySide(whole: 820, sidebar: 340, picks: 8))
        #expect(BotsRoom.sideBySide(whole: 980, sidebar: 340, picks: 2))
        #expect(!BotsRoom.sideBySide(whole: 979, sidebar: 340, picks: 2))
        #expect(!BotsRoom.sideBySide(whole: 1180, sidebar: 340, picks: 1))
        #expect(!BotsRoom.sideBySide(whole: 0, sidebar: 340, picks: 8), "not measured yet")
    }

    @Test func sideBySideTakesTheSidebarsRoomOnceAndGivesItBackOnce() {
        var room = BotsRoom()
        #expect(room.found(sideBySide: true) == .putAway)
        #expect(room.found(sideBySide: true) == nil)
        #expect(room.found(sideBySide: false) == .bringBack)
        #expect(room.found(sideBySide: false) == nil)
    }

    /// A split view makes a second copy of the page beside its sidebar and drops one of them.
    /// A copy that comes up before the bots are known, or goes without having had side by side,
    /// has nothing to give back: the other copy's two columns keep the sidebar's room.
    @Test func aCopyThatNeverHadSideBySideGivesNothingBack() {
        var late = BotsRoom()
        #expect(late.found(sideBySide: false) == nil)
        #expect(late.found(sideBySide: true) == .putAway)
    }
}
