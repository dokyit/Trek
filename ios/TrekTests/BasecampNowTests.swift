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
        // One letter to the eye, under a pile of marks: each is counted.
        #expect(!AnswerInPlace.fits("a" + String(repeating: "\u{0301}", count: AnswerInPlace.mostLetters)))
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

/// What a row says the request is, beside what it's about.
struct AnswerWordsTests {
    private func asks(_ text: String, _ detail: String) throws -> ThreadSummary {
        try row(["needs": ["kind": "approval", "text": text], "ask": ["request_id": "r1", "detail": detail]])
    }

    @Test func aCommandIsSaidByItsSign() throws {
        #expect(try AnswerInPlace.words(of: asks("Run `pnpm test settings`", "pnpm test settings")) == nil)
        #expect(try AnswerInPlace.words(of: asks("Run pnpm test settings", " pnpm test settings\n")) == nil)
    }

    @Test func aCommandAsTheComputerShortensIt() throws {
        // It asks, leaves a `cd` out, says the first line only and cuts a long one.
        #expect(try AnswerInPlace.words(of: asks("Run pnpm test?", "pnpm test")) == nil)
        #expect(try AnswerInPlace.words(of: asks("Run pnpm test?", "cd apps/web && pnpm test")) == nil)
        #expect(try AnswerInPlace.words(of: asks("Run git add -A?", "git add -A\ngit commit -m tidy")) == nil)
        #expect(try AnswerInPlace.words(of: asks("Run pnpm test --filter set…?", "pnpm test --filter settings --reporter dot")) == nil)
        #expect(try AnswerInPlace.words(of: asks("Run echo $(date)?", "echo `date`")) == "Run echo $(date)?")
        #expect(try AnswerInPlace.words(of: asks("Run echo date?", "echo `date`")) == nil)
    }

    @Test func anythingElseKeepsTheComputersWords() throws {
        // The same file read or written is two requests: the row says which.
        #expect(try AnswerInPlace.words(of: asks("Read file `notes/plan.md`", "notes/plan.md")) == "Read file notes/plan.md")
        #expect(try AnswerInPlace.words(of: asks("Write file `notes/plan.md`", "notes/plan.md")) == "Write file notes/plan.md")
        // Words that start like a command's but are about something else are kept too.
        #expect(try AnswerInPlace.words(of: asks("Run the migration", "./migrate")) == "Run the migration")
    }

    @Test func wordsTooLongForARowAreReadInTheThread() throws {
        let long = "Fetch " + String(repeating: "a", count: AnswerInPlace.mostLetters)
        #expect(try AnswerInPlace.ask(of: asks(long, "example.com")) == nil)
        #expect(try AnswerInPlace.ask(of: asks("Fetch example.com", "example.com"))?.requestId == "r1")
    }
}

/// A row answered here stays out of the list until the list is read again, unless its thread asks again.
struct AnsweredRowTests {
    @Test func itStaysOutWhileNothingNewIsAsked() throws {
        // Answered: the thread asks for nothing now, or the list hasn't caught up with the answer.
        #expect(try AnswerInPlace.stillAnswered("r1", thread: row()))
        #expect(try AnswerInPlace.stillAnswered("r1", thread: row(["needs": approval, "ask": ["request_id": "r1", "detail": "pnpm test"]])))
        #expect(AnswerInPlace.stillAnswered("r1", thread: nil))
    }

    @Test func aSecondRequestOfTheSameThreadComesBack() throws {
        #expect(try !AnswerInPlace.stillAnswered("r1", thread: row(["needs": approval, "ask": ["request_id": "r2", "detail": "pnpm build"]])))
        // One the computer didn't send whole: its row is back too, to be opened.
        #expect(try !AnswerInPlace.stillAnswered("r1", thread: row(["needs": approval])))
        #expect(try !AnswerInPlace.stillAnswered("r1", thread: row(["needs": ["kind": "question", "text": "Which one?"]])))
    }
}

/// An answered row and a list that was read before the answer arrived.
struct AnsweredRowsKeptTests {
    private func listed(_ id: String, _ title: String = "Migrate the schema") -> ReviewRow {
        ReviewRow(threadId: id, title: title, status: .needsYou, label: "Approval",
                  agent: AgentRef(key: "claude-code", name: "Claude Code"), updatedAt: 1_791_020_400_000, needsYou: true)
    }

    @Test func aRowTheListStillHasAsItWasStaysOut() {
        let a = listed("a"), b = listed("b")
        let gone = ["a": AnswerInPlace.Answered(requestId: "r1", row: a)]
        #expect(AnswerInPlace.kept(gone, in: [a, b]) == gone)
    }

    @Test func aRowThatChangedOrLeftIsTheComputersWord() {
        let a = listed("a"), b = listed("b")
        let gone = ["a": AnswerInPlace.Answered(requestId: "r1", row: a)]
        #expect(AnswerInPlace.kept(gone, in: [b]).isEmpty)
        #expect(AnswerInPlace.kept(gone, in: [listed("a", "Migrate the schema again"), b]).isEmpty)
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
