import Foundation
import Testing
@testable import Trek

/// A bot set up from here (feature `bot_setup`): the lines crates/trek-remote writes to
/// bot-setup-wire.jsonl decode, requests encode as it reads them, a schedule reads back as it's
/// written, what a kind lacks is said, and only what was changed is sent.
@MainActor
struct BotSetupTests {
    private static func fixture() throws -> [String] {
        let url = RepoFiles.ios.appending(path: "TrekTests/Fixtures/bot-setup-wire.jsonl")
        return try String(contentsOf: url, encoding: .utf8).split(separator: "\n").map(String.init)
    }

    private func line(_ type: String, in lines: [String]) throws -> ServerMessage {
        let found = try #require(lines.last { $0.contains("\"type\":\"\(type)\"") })
        return try ServerMessage.decode(Data(found.utf8))
    }

    @Test func theComputersKindsDecode() throws {
        guard case .botKinds(let re, let read) = try line("bot_kinds", in: Self.fixture()) else { Issue.record("not bot_kinds"); return }
        #expect(re != nil && !read.kinds.isEmpty)
        #expect(read.kinds.allSatisfy { !$0.role.title.isEmpty })
        #expect(read.kinds.contains { $0.needs == .project && $0.ends != nil })
        #expect(read.kinds.flatMap(\.gives).contains { $0.on == true })
        for kind in read.kinds where !kind.schedule.isEmpty { #expect(BotRuns(kind.schedule)?.text == kind.schedule) }
    }

    @Test func thePageSaysWhatAFormStartsWith() throws {
        guard case .botPage(_, let page) = try line("bot_page", in: Self.fixture()) else { Issue.record("not bot_page"); return }
        let form = try #require(page.edit)
        #expect(!form.name.isEmpty)
        #expect(page.memory.contains { $0.id != nil })
    }

    /// Every request in the fixture is one this app can say, field for field.
    @Test func requestsEncodeAsTheComputerReadsThem() throws {
        func same(_ message: ClientMessage, _ line: String) throws -> Bool {
            let theirs = try #require(JSONSerialization.jsonObject(with: Data(line.utf8)) as? NSDictionary)
            let ours = NSDictionary(dictionary: message.json(id: theirs["id"] as? String))
            // A phone sends every text field of a hire, empty or not.
            let all = Set(theirs.allKeys.compactMap { $0 as? String })
            for key in all where (theirs[key] as? NSObject) != (ours[key] as? NSObject) {
                Issue.record("\(key): \(String(describing: ours[key])) in \(line)")
                return false
            }
            return Set(ours.allKeys.compactMap { $0 as? String }).subtracting(all).allSatisfy { ours[$0] as? String == "" }
        }
        var seen = 0
        for line in try Self.fixture() {
            let o = try #require(JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any])
            let text = { (key: String) in o[key] as? String }
            switch text("type") {
            case "bot_kinds" where o["kinds"] == nil:
                #expect(try same(.botKinds, line))
            case "bot_hire":
                #expect(try same(.botHire(BotHire(roleKey: text("role_key") ?? "", name: text("name") ?? "", role: text("role") ?? "",
                                                  instructions: text("instructions") ?? "", agent: text("agent"), schedule: text("schedule") ?? "",
                                                  routine: text("routine") ?? "", pal: o["pal"] as? Int, picked: o["picked"] as? Bool ?? false, projectId: text("project_id"),
                                                  gives: o["gives"] as? [String] ?? [], people: text("people") ?? "", about: text("about") ?? "")), line))
            case "bot_edit":
                var edit = BotEdit(botId: text("bot_id") ?? "", name: text("name"), role: text("role"), instructions: text("instructions"),
                                   agent: text("agent"), schedule: text("schedule"), routine: text("routine"), pal: o["pal"] as? Int)
                if let m = o["memory"] as? [String: Any] {
                    let (note, words) = (m["note_id"] as? String ?? "", m["text"] as? String ?? "")
                    edit.memory = switch m["kind"] as? String {
                    case "add": .add(words)
                    case "change": .change(note, text: words)
                    case "pin": .pin(note, m["pinned"] as? Bool ?? false)
                    default: .forget(note)
                    }
                }
                #expect(try same(.botEdit(edit), line))
            default: continue
            }
            seen += 1
        }
        #expect(seen >= 8)
    }

    @Test func aScheduleReadsBackAsItsWritten() throws {
        for text in ["", "daily 09:00", "weekdays 08:30", "mondays 09:00", "sundays 23:59", "every 1h", "every 24h"] {
            #expect(BotRuns(text)?.text == text, "\(text)")
        }
        for text in ["whenever", "every 0h", "every 25h", "daily 24:00", "daily 9", "daily 9:05", "daily  09:00", "daily x:09:00", "someday 09:00", "daily"] {
            #expect(BotRuns(text) == nil, "\(text)")
        }
    }

    @Test func aKindThisAppDoesntKnowLosesOnlyItself() throws {
        let json = #"{"type":"bot_kinds","id":"1","kinds":[{"key":"a","title":"A","blurb":"b","name":"N","pal":1,"needs":"moon"},{"nonsense":1},{"key":"b","title":"B","blurb":"b","name":"N","pal":2}]}"#
        guard case .botKinds(_, let read) = try ServerMessage.decode(Data(json.utf8)) else { Issue.record("not bot_kinds"); return }
        #expect(read.kinds.map(\.id) == ["a", "b"])
        // Something it needs that this app can't ask for: said, and not made.
        #expect(read.kinds[0].needs == .unknown)
        #expect(BotNeedsView.lacks(read.kinds[0], BotHire(), projects: [], on: "Studio") != nil)
        #expect(BotNeedsView.lacks(read.kinds[1], BotHire(), projects: [], on: "Studio") == nil)
    }

    @Test func aFormStartsWithWhatItsKindIsGiven() {
        func project(_ id: String, repo: Bool) -> ProjectSummary { ProjectSummary(id: id, name: id, hue: 1, monogram: "P", branch: nil, isRepo: repo) }
        let kinds = DemoBotSetup.kinds
        let flaky = kinds.first { $0.id == "flaky" }!
        var hire = BotHire()
        BotNeedsView.start(flaky, projects: [project("notes", repo: false)], &hire)
        #expect(hire.projectId == nil && BotNeedsView.lacks(flaky, hire, projects: [], on: "Studio") != nil)
        BotNeedsView.start(flaky, projects: [project("notes", repo: false), project("app", repo: true)], &hire)
        #expect(hire.projectId == "app" && BotNeedsView.lacks(flaky, hire, projects: [], on: "Studio") == nil)
        // One inbox, however many start on.
        var inbox = kinds.first { $0.id == "inbox" }!
        inbox.gives.append(BotGive(key: "gmail-2", title: "Second", on: true))
        BotNeedsView.start(inbox, projects: [], &hire)
        #expect(hire.gives == ["gmail"] && hire.projectId == nil)
        inbox.missing = "It needs a Gmail account you've added to Trek."
        #expect(BotNeedsView.lacks(inbox, hire, projects: [], on: "Studio") == inbox.missing)
        BotNeedsView.start(kinds.first { $0.id == "career" }!, projects: [], &hire)
        #expect(hire.gives == ["cv", "jobs"])
    }

    /// A form shows the character the bot will be, and Your own none until one is picked.
    @Test func aNewBotStartsAsTheOneItWillBe() throws {
        let line = try #require(try Self.fixture().first { $0.contains("\"kinds\"") })
        guard case .botKinds(_, let read) = try ServerMessage.decode(Data(line.utf8)) else { Issue.record("not bot_kinds"); return }
        #expect(read.kinds.map(\.stands) == [6, 7, 5, nil], "the second kind's own is another bot's already")
        #expect(BotHire(pal: 4).json["picked"] == nil)
        #expect(BotHire(pal: 4, picked: true).json["picked"] as? Bool == true)
    }

    @Test func aCharacterIsNamedByItsNumber() {
        for pal in 1...16 {
            let look = BotCast.of(pal: pal)!
            #expect(BotCast.pal(look.character, dressed: look.dressed) == pal)
        }
        #expect(BotCast.pal("owl", dressed: true) == nil)
        #expect(BotEdit(botId: "b1", pal: 14).json["pal"] as? Int == 14)
    }

    /// The demo's New bot offers what a computer's does (`trek_core::bots::ROLES`), in its order.
    @Test func theDemoHasEveryKind() {
        #expect(DemoBotSetup.kinds.map(\.id) == ["brief", "weekly", "release", "flaky", "dead-code", "stale-docs", "inbox",
                                                 "researcher", "docs", "reviewer", "issues", "study", "career", "own"])
    }

    @Test func anEmptyEditSaysNothing() {
        #expect(BotEdit(botId: "b1").isEmpty)
        #expect(!BotEdit(botId: "b1", schedule: "").isEmpty)
    }
}
