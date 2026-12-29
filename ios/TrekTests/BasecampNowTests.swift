import Foundation
import Testing
@testable import Trek

/// A row as the Mac sends it, with `extra` fields merged in.
private func row(_ extra: [String: Any] = [:]) throws -> ThreadSummary {
    var json: [String: Any] = [
        "id": "t", "title": "Migration tests for old settings files",
        "project": ["id": "p", "name": "atlas-web", "hue": 24, "monogram": "AT"],
        "agent": ["key": "claude-code", "name": "Claude Code"],
        "run_state": "idle", "section": "inbox", "unseen": false, "pinned": false, "worktree": false,
        "updated_at": 1_791_020_400_000, "additions": 0, "deletions": 0,
    ]
    json.merge(extra) { $1 }
    let d = JSONDecoder()
    d.keyDecodingStrategy = .convertFromSnakeCase
    return try d.decode(ThreadSummary.self, from: JSONSerialization.data(withJSONObject: json))
}

private let approval: [String: Any] = ["kind": "approval", "text": "Run pnpm test settings"]

/// Allow and Deny stand in a Basecamp row only where all of the request does: Allow approves
/// all of it.
struct AnswerInPlaceTests {
    @Test func aShortCommandIsAnsweredInItsRow() throws {
        let thread = try row(["needs": approval, "ask": ["request_id": "r1", "detail": "pnpm test settings"]])
        #expect(AnswerInPlace.ask(of: thread)?.requestId == "r1")
        #expect(AnswerInPlace.fits("pnpm test settings"))
        #expect(AnswerInPlace.fits("one\ntwo\nthree\nfour"), "four lines still stand in a row")
        #expect(AnswerInPlace.fits(String(repeating: "a", count: AnswerInPlace.mostLetters)))
    }

    @Test func whatDoesNotStandWholeIsReadInItsThread() throws {
        #expect(!AnswerInPlace.fits(""))
        #expect(!AnswerInPlace.fits(" \n "), "nothing to judge")
        #expect(!AnswerInPlace.fits("one\ntwo\nthree\nfour\nfive"))
        #expect(!AnswerInPlace.fits(String(repeating: "a", count: AnswerInPlace.mostLetters + 1)))
        // The computer sent no request with the row (an older one, or a request too long to send whole).
        #expect(try AnswerInPlace.ask(of: row(["needs": approval])) == nil)
        #expect(try AnswerInPlace.ask(of: row(["needs": approval, "ask": ["request_id": "r1"]])) == nil,
                "a request without its words")
        #expect(AnswerInPlace.ask(of: nil) == nil)
    }

    @Test func whatLooksDestructiveIsReadInItsThread() throws {
        let wipe = "rm -rf build"
        #expect(CommandRisk.warning(for: wipe) != nil)
        #expect(!AnswerInPlace.fits(wipe))
        #expect(!AnswerInPlace.fits("pnpm test\n\(wipe)"), "on any line of it")
        #expect(try AnswerInPlace.ask(of: row(["needs": approval, "ask": ["request_id": "r1", "detail": wipe]])) == nil)
    }

    @Test func onlyTheThreadsOwnApproval() throws {
        let ask: [String: Any] = ["request_id": "r1", "detail": "pnpm test settings"]
        // A sub-agent's request is answered in that agent's thread.
        #expect(try AnswerInPlace.ask(of: row(["needs": approval, "ask": ask, "needs_thread": "sub"])) == nil)
        // A question is answered with words, not with Allow.
        #expect(try AnswerInPlace.ask(of: row(["needs": ["kind": "question", "text": "Which one?"], "ask": ask])) == nil)
        // Nothing is asked any more: a request left on the row answers nothing.
        #expect(try AnswerInPlace.ask(of: row(["ask": ask])) == nil)
    }
}

/// The line Basecamp says in place of its lists.
struct BasecampQuietTests {
    @Test func somethingNeedsYou() {
        #expect(BasecampQuiet.of(needs: 2, review: 0, working: 0, listsWork: true) == .busy)
        #expect(BasecampQuiet.busy.words == nil)
    }

    @Test func nothingNeedsYouOverWhatIsListed() {
        #expect(BasecampQuiet.of(needs: 0, review: 3, working: 0, listsWork: false) == .nothingNeedsYou)
        #expect(BasecampQuiet.of(needs: 0, review: 0, working: 2, listsWork: true) == .nothingNeedsYou)
        #expect(BasecampQuiet.nothingNeedsYou.words == "Nothing needs you")
    }

    @Test func aPhoneCountsTheWorkItDoesNotList() {
        #expect(BasecampQuiet.of(needs: 0, review: 0, working: 2, listsWork: false) == .atWork(2))
        #expect(BasecampQuiet.atWork(2).words == "Nothing needs you. 2 threads are at work.")
        #expect(BasecampQuiet.atWork(1).words == "Nothing needs you. 1 thread is at work.")
        // With rows under it, the line stays short.
        #expect(BasecampQuiet.of(needs: 0, review: 1, working: 2, listsWork: false) == .nothingNeedsYou)
    }

    @Test func nothingAtAll() {
        #expect(BasecampQuiet.of(needs: 0, review: 0, working: 0, listsWork: true) == .idle)
        #expect(BasecampQuiet.of(needs: 0, review: 0, working: 0, listsWork: false) == .idle)
        #expect(BasecampQuiet.idle.words == "Nothing needs you, and nothing is running")
    }
}
