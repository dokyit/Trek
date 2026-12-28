import Foundation
import Testing
@testable import Trek

private func decoder() -> JSONDecoder {
    let d = JSONDecoder()
    d.keyDecodingStrategy = .convertFromSnakeCase
    return d
}

private func approval(_ extra: [String: Any] = [:]) throws -> ApprovalRequest {
    var json: [String: Any] = [
        "id": "rr1", "seq": 4, "kind": "approval", "request_id": "r1",
        "title": "Run command", "detail": "./deploy.sh --prod", "state": "pending",
    ]
    json.merge(extra) { $1 }
    let item = try decoder().decode(TItem.self, from: JSONSerialization.data(withJSONObject: json))
    guard case .approval(let a) = item.body else { throw CocoaError(.coderReadCorrupt) }
    return a
}

private func row(_ extra: [String: Any] = [:]) throws -> ThreadSummary {
    var json: [String: Any] = [
        "id": "t", "title": "Ship it",
        "project": ["id": "p", "name": "trek", "hue": 24, "monogram": "TR"],
        "agent": ["key": "claude-code", "name": "Claude Code"],
        "run_state": "needs-you", "section": "inbox", "unseen": false, "pinned": false, "worktree": false,
        "updated_at": 1_791_020_400_000, "additions": 0, "deletions": 0,
    ]
    json.merge(extra) { $1 }
    return try decoder().decode(ThreadSummary.self, from: JSONSerialization.data(withJSONObject: json))
}

struct SessionApprovalTests {
    @Test func aRuleThatAlwaysAsksTakesAwayAllowForSession() throws {
        let ruled = try approval(["asked_by": "Ask before running ./deploy.sh"])
        #expect(ruled.askedBy == "Ask before running ./deploy.sh")
        #expect(!ApprovalCard.offersSession(ruled, macAllows: true))
        #expect(!ApprovalCard.offersSession(ruled, macAllows: nil))
    }

    /// Trek's own asking isn't put down to a rule the person never made.
    @Test func theCardSaysWhoAlwaysAsks() throws {
        let ruled = try approval(["asked_by": "Ask before running ./deploy.sh"])
        #expect(ApprovalCard.everyTime(ruled) == "Your rule asks about this every time: Ask before running ./deploy.sh.")
        let muse = try approval(["asked_by": "what Muse does here", "asked_by_trek": true])
        #expect(ApprovalCard.everyTime(muse) == "Trek always asks about what Muse does here.")
        #expect(!ApprovalCard.offersSession(muse, macAllows: true))
        #expect(ApprovalCard.everyTime(try approval()) == nil)
    }

    /// An hour of Muse's messages has its own button, whatever the Mac says of sessions.
    @Test func anHourOfMessagesIsCalledThat() throws {
        let label = "Allow messages to this thread for an hour"
        let muse = try approval(["request_id": "trek-browser-ask-each-time-no-session-bot-send-muse-hour-1", "session_label": label])
        #expect(muse.sessionLabel == label)
        #expect(!ApprovalCard.offersSession(muse, macAllows: true))
        #expect(ApprovalCard.mustOpen(muse, isLong: true, expanded: false))
        #expect(muse.allowedFor == "Allowed messages to this thread for an hour")
        #expect(try approval().allowedFor == "Allowed for this session")
    }

    @Test func theHourSaysWhatIsLeftOfIt() throws {
        let row = try row(["muse_until": 1_000_000])
        #expect(row.museUntil == 1_000_000)
        #expect(MuseHourBar.sentence(1_000_000, now: 1_000_000 - 3_000_000) == "Muse can message for 50 min")
        #expect(MuseHourBar.sentence(1_000_000, now: 999_000) == "Muse can message for 1 min")
        #expect(MuseHourBar.sentence(1_000_000, now: 1_000_000) == nil)
    }

    @Test func aMacFromBeforeTheRuleOffersItAsBefore() throws {
        let old = try approval()
        #expect(old.askedBy == nil)
        #expect(ApprovalCard.offersSession(old, macAllows: true))
        #expect(ApprovalCard.offersSession(old, macAllows: nil), "a Mac that doesn't say")
        #expect(!ApprovalCard.offersSession(old, macAllows: false), "Settings › Phone has it off")
    }

    @Test func theRuleSurvivesTheTranscriptCache() throws {
        let item = TItem(id: "rr1", seq: 4, body: .approval(ApprovalRequest(
            requestId: "r1", title: "Run command", detail: "./deploy.sh", state: .pending, askedBy: "Ask before ./deploy.sh", askedByTrek: true)))
        let e = JSONEncoder()
        e.keyEncodingStrategy = .convertToSnakeCase
        let back = try decoder().decode(TItem.self, from: e.encode(item))
        #expect(back == item)
    }
}

struct ApprovalHeadingTests {
    @Test func anAgentsRequestAsksItsQuestionAndNamesTheAgent() throws {
        let heading = ApprovalCard.heading("Codex", try approval())
        #expect(heading.title == "Run this command?")
        #expect(heading.who == "Codex")
        #expect(ApprovalCard.sentence("Codex", try approval()) == "Codex wants to run a command")
    }

    @Test func eachKindOfRequestIsAQuestion() {
        #expect(ApprovalCard.question("Run command") == "Run this command?")
        #expect(ApprovalCard.question("Bash") == "Run this command?")
        #expect(ApprovalCard.question("Edit file") == "Change these files?")
        #expect(ApprovalCard.question("WebFetch") == "Go online?")
        #expect(ApprovalCard.question("") == "Allow this?")
        #expect(ApprovalCard.question("Linear") == "Use Linear?")
    }

    @Test func aTitleOfSeveralWordsIsTheQuestionAsItStands() {
        // "Use Use tool?" and "Use Grant permissions?" were the card's headline.
        #expect(ApprovalCard.question("Use tool") == "Use tool?")
        #expect(ApprovalCard.question("Grant permissions") == "Grant permissions?")
        #expect(ApprovalCard.question("Search the web") == "Search the web?")
        #expect(ApprovalCard.question("Pay 12.00 USD to Example Shop") == "Pay 12.00 USD to Example Shop?")
        // Not a command: the site it runs in stays in the question.
        #expect(ApprovalCard.question("Run a script in example.com") == "Run a script in example.com?")
        #expect(ApprovalCard.question("Send it now?") == "Send it now?", "one question mark")
    }

    @Test func aBotsOwnSaysWhoseItIs() throws {
        let muse = try approval([
            "request_id": "trek-browser-ask-each-time-no-session-bot-send-muse-1",
            "title": "Muse wants to start this thread",
        ])
        let heading = ApprovalCard.heading("Codex", muse)
        #expect(heading.title == "Muse wants to start this thread")
        #expect(heading.who == nil, "it says whose it is already")
        #expect(ApprovalCard.sentence("Codex", muse) == "Muse wants to start this thread")
    }

    @Test func musesLongWordsAreOpenedBeforeAllow() throws {
        let muse = try approval(["request_id": "trek-browser-ask-each-time-no-session-bot-send-muse-1"])
        #expect(ApprovalCard.mustOpen(muse, isLong: true, expanded: false))
        #expect(!ApprovalCard.mustOpen(muse, isLong: true, expanded: true))
        #expect(!ApprovalCard.mustOpen(muse, isLong: false, expanded: false))
        #expect(!ApprovalCard.mustOpen(try approval(), isLong: true, expanded: false))
        // The Mac takes no Allow for Muse's that doesn't say so.
        #expect(AnswerResponse.approval(.allow, read: true).json["read"] as? Bool == true)
        #expect(AnswerResponse.approval(.deny).json["read"] as? Bool == false)
    }

    @Test func theMacHearsThatItCanAllowMuses() {
        // Without it, Muse sends the person to the Mac for a yes.
        let pair = ClientMessage.pair(code: "c", deviceId: "d", deviceName: "n").json(id: "1")
        let hello = ClientMessage.hello(deviceId: "d", token: "t").json(id: "1")
        #expect(pair["can"] as? [String] == ["allow_muse"])
        #expect(hello["can"] as? [String] == ["allow_muse"])
    }
}

struct DiffCommentsHeldBackTests {
    @Test func aQuestionOrASecretKeepsTheCommentsBack() throws {
        let asking = try row(["needs": ["kind": "question", "text": "Which database?"]])
        #expect(DiffComments.heldBack(asking) == "Answer what Claude Code asked first, then send the comments.")
        // The Mac's row for a secret's card is a question too.
        let secret = try row(["needs": ["kind": "question", "text": "Needs GITHUB_TOKEN. Enter it on this Mac."]])
        #expect(DiffComments.heldBack(secret) != nil)
    }

    @Test func anythingElseLetsThemGo() throws {
        #expect(DiffComments.heldBack(try row(["run_state": "idle"])) == nil)
        #expect(DiffComments.heldBack(try row(["needs": ["kind": "approval", "text": "Run it?"]])) == nil,
                "they decline an approval, as a typed message does")
        // A sub-agent's question is answered in its own thread.
        #expect(DiffComments.heldBack(try row(["needs": ["kind": "question", "text": "Sub-agent needs you"],
                                               "needs_thread": "kid"])) == nil)
        #expect(DiffComments.heldBack(nil) == nil)
    }
}
