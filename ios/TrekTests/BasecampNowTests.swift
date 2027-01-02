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

/// Rows answered in place stand where they were until they close up together.
struct StandingRowsTests {
    private func listed(_ id: String) -> ReviewRow {
        ReviewRow(threadId: id, title: "Migrate the schema", status: .needsYou, label: "Approval",
                  agent: AgentRef(key: "claude-code", name: "Claude Code"), updatedAt: 1_791_020_400_000, needsYou: true)
    }
    private func answer(_ id: String, allowed: Bool = true) -> AnswerInPlace.Stood {
        AnswerInPlace.Stood(row: listed(id), ask: RowAsk(requestId: "r-\(id)", detail: "pnpm test"), words: nil, allowed: allowed)
    }

    /// The computer's list drops the answered row when it is read again: the row is still drawn,
    /// between the two it stood between, so nothing moved under a second tap.
    @Test func anAnsweredRowStaysWhereItStood() {
        var standing = StandingRows()
        standing.sent(answer("b"), among: ["a", "b", "c"])
        #expect(standing.drawn([listed("a"), listed("b"), listed("c")]).map(\.threadId) == ["a", "b", "c"])
        standing.landed("b", took: true)
        #expect(standing.drawn([listed("a"), listed("c")]).map(\.threadId) == ["a", "b", "c"])
        #expect(standing["b"]?.says == "Allowed")
    }

    /// The row is drawn as it was when answered, whatever the computer says of it since.
    @Test func itIsDrawnAsItWasAnswered() {
        var standing = StandingRows()
        standing.sent(answer("b"), among: ["a", "b"])
        var later = listed("b")
        later.title = "Migrate the schema, second try"
        #expect(standing.drawn([listed("a"), later]) == [listed("a"), listed("b")])
    }

    @Test func aRequestThatComesInSinceWaitsUnderThemAll() {
        var standing = StandingRows()
        standing.sent(answer("a"), among: ["a", "b"])
        #expect(standing.drawn([listed("new"), listed("b")]).map(\.threadId) == ["a", "b", "new"])
        // Answered too, it keeps that place when the computer's list drops it.
        standing.sent(answer("new"), among: ["a", "b", "new"])
        #expect(standing.drawn([listed("b")]).map(\.threadId) == ["a", "b", "new"])
    }

    /// Three rows allowed one after the other: each stands, and they go together, once each has
    /// the computer's word.
    @Test func threeInARowCloseUpTogether() {
        var standing = StandingRows()
        let all = ["a", "b", "c", "d"]
        for id in ["a", "b", "c"] { standing.sent(answer(id), among: all) }
        #expect(standing.drawn([listed("d")]).map(\.threadId) == all)
        standing.landed("a", took: true)
        standing.landed("b", took: true)
        #expect(!standing.settled, "one answer is still on its way")
        standing.landed("c", took: true)
        #expect(standing.settled)
        let left = standing.close()
        #expect(left.keys.sorted() == ["a", "b", "c"])
        #expect(left["a"] == AnswerInPlace.Answered(requestId: "r-a", row: listed("a")))
        #expect(standing.isEmpty && standing.drawn([listed("d")]) == [listed("d")])
    }

    @Test func anAnswerTheComputerRefusedGivesTheRowBack() {
        var standing = StandingRows()
        standing.sent(answer("a", allowed: false), among: ["a", "b"])
        #expect(standing["a"]?.says == "Denying…")
        standing.landed("a", took: false)
        #expect(standing.isEmpty && !standing.settled)
        #expect(standing.drawn([listed("a"), listed("b")]) == [listed("a"), listed("b")])
    }

    @Test func aRowTheComputerDroppedThatWasNotAnsweredHereLeaves() {
        var standing = StandingRows()
        standing.sent(answer("a"), among: ["a", "b", "c"])
        #expect(standing.drawn([listed("c")]).map(\.threadId) == ["a", "c"])
    }

    @Test func whatStandsWhereTheButtonsStood() {
        var stood = answer("a")
        #expect(stood.says == "Allowing…")
        stood.landed = true
        #expect(stood.says == "Allowed")
        stood.allowed = false
        #expect(stood.says == "Denied")
    }
}

/// Which changes of the drawn rows move a row under the finger.
struct RowsMovedTests {
    private let a = "a\u{0}r-a", b = "b\u{0}r-b", c = "c\u{0}r-c"

    @Test func aRequestThatComesInUnderTheOthersMovesNothing() {
        #expect(!AnswerInPlace.moved(from: [a, b], to: [a, b, c]))
        #expect(!AnswerInPlace.moved(from: [], to: [a]))
        #expect(!AnswerInPlace.moved(from: [a, b], to: [a, b]))
    }

    @Test func aRowThatLeavesMovesThoseUnderIt() {
        #expect(AnswerInPlace.moved(from: [a, b, c], to: [a, c]))
        #expect(AnswerInPlace.moved(from: [a, b], to: [a]))
        #expect(AnswerInPlace.moved(from: [a, b], to: [c, a, b]), "one came in above")
    }

    /// The same thread asks something else: other buttons stand where the first ones stood.
    @Test func anotherRequestInARowCountsAsMoved() {
        #expect(AnswerInPlace.moved(from: [a, b], to: [a, "b\u{0}r-b2"]))
    }
}

/// The line Basecamp says in place of its lists.
struct BasecampQuietTests {
    @Test func somethingNeedsYou() {
        #expect(BasecampQuiet.of(needs: 2, review: 0, working: 3) == .busy)
        #expect(BasecampQuiet.busy.words() == nil)
    }

    @Test func nothingNeedsYouOverWhatIsListed() {
        #expect(BasecampQuiet.of(needs: 0, review: 3, working: 0) == .nothingNeedsYou)
        #expect(BasecampQuiet.nothingNeedsYou.words() == "Nothing needs you")
    }

    /// On an iPad as on an iPhone: no row here says that threads work, so the line does.
    @Test func threadsAtWorkAreCountedWhereNothingIsListed() {
        #expect(BasecampQuiet.of(needs: 0, review: 0, working: 2) == .atWork(2))
        #expect(BasecampQuiet.atWork(2).words() == "Nothing needs you. 2 threads are at work.")
        #expect(BasecampQuiet.atWork(1).words() == "Nothing needs you. 1 thread is at work.")
        // With rows under it, the line stays short.
        #expect(BasecampQuiet.of(needs: 0, review: 1, working: 2) == .nothingNeedsYou)
    }

    @Test func nothingAtAll() {
        #expect(BasecampQuiet.of(needs: 0, review: 0, working: 0) == .idle)
        #expect(BasecampQuiet.idle.words() == "Nothing needs you, and nothing is running")
    }

    /// Basecamp is one computer's. While threads wait on another, or on this device, the line
    /// says whose it is: the list beside it still has a "Needs you".
    @Test func theLineNamesItsComputerWhileThreadsWaitElsewhere() {
        #expect(BasecampQuiet.nothingNeedsYou.words(on: "Studio") == "Nothing needs you on Studio")
        #expect(BasecampQuiet.atWork(2).words(on: "Studio") == "Nothing needs you on Studio. 2 threads are at work.")
        #expect(BasecampQuiet.idle.words(on: "Studio") == "Nothing needs you on Studio, and nothing is running there")
        #expect(BasecampQuiet.busy.words(on: "Studio") == nil)
    }
}

/// What waits for the user somewhere other than the computer Basecamp shows.
@MainActor
struct WaitingElsewhereTests {
    private func owns(_ id: String) -> Bool { id.hasPrefix("mac:") }

    @Test func onlyOtherPlacesCount() throws {
        let threads = [
            try row(["id": "mac:a", "needs": approval]),
            try row(["id": "pc:b", "needs": approval]),
            try row(["id": "phone:c", "run_state": "failed"]),
            try row(["id": "pc:d"]),
        ]
        #expect(BasecampQuiet.elsewhere(threads, owns: owns) == 2)
        #expect(BasecampQuiet.elsewhere([threads[0], threads[3]], owns: owns) == 0)
    }

    /// As the list's "Needs you" counts: a snoozed thread and a settled failure raise no hand.
    @Test func whatTheListDoesNotCountIsNotCounted() throws {
        let threads = [
            try row(["id": "pc:a", "needs": approval, "section": "snoozed"]),
            try row(["id": "pc:b", "run_state": "failed", "section": "settled"]),
        ]
        #expect(BasecampQuiet.elsewhere(threads, owns: owns) == 0)
    }
}

/// What Basecamp counts as at work: "nothing is running" and the art that comes up with it are
/// only for a computer on which nothing runs.
@MainActor
struct AtWorkOnTheComputerTests {
    private func count(_ threads: ThreadSummary...) -> Int {
        BasecampQuiet.atWork(threads, owns: { $0.hasPrefix("mac:") })
    }

    /// The computer's list keeps a pinned thread under "Pinned" while it works, and a snoozed or
    /// settled one in its place too.
    @Test(arguments: ["working", "inbox", "pinned", "snoozed", "settled"])
    func aThreadAtWorkCountsWhereverItIsKept(section: String) throws {
        #expect(count(try row(["id": "mac:a", "run_state": "working", "section": section])) == 1)
        #expect(count(try row(["id": "mac:b", "busy_in_background": true, "section": section])) == 1)
        #expect(count(try row(["id": "mac:c", "background": ["pnpm dev"], "section": section])) == 1)
        #expect(count(try row(["id": "mac:d", "section": section])) == 0)
    }

    @Test func onlyThisComputersOwnThreadsCount() throws {
        #expect(count(try row(["id": "pc:a", "run_state": "working", "section": "working"])) == 0)
        // A sub-agent's thread: the one that sent it counts.
        #expect(count(try row(["id": "mac:b", "run_state": "working", "section": "working"]),
                      try row(["id": "mac:c", "run_state": "working", "section": "working", "parent_id": "mac:b"])) == 1)
    }
}

/// Where a wide Basecamp has the range's numbers, and when they may change columns.
struct NumbersPlaceTests {
    @Test func theyHaveTheWideColumnOnlyWhileNothingIsListed() {
        #expect(NumbersPlace.of(clear: true, artComesUp: false) == .main)
        #expect(NumbersPlace.of(clear: false, artComesUp: false) == .beside)
        // The look's art comes up in the wide column once nothing runs: it keeps it.
        #expect(NumbersPlace.of(clear: true, artComesUp: true) == .beside)
        #expect(NumbersPlace.of(clear: false, artComesUp: true) == .beside)
    }

    @Test func nothingMovesUnderAFinger() {
        #expect(NumbersPlace.follows(seen: true, atTop: true, touched: true, spoken: false, sinceTouch: 60) == .later)
        // Scrolled: what is read would leave the screen.
        #expect(NumbersPlace.follows(seen: true, atTop: false, touched: false, spoken: false, sinceTouch: 60) == .later)
        // VoiceOver's place on the page isn't a touch.
        #expect(NumbersPlace.follows(seen: true, atTop: true, touched: false, spoken: true, sinceTouch: 60) == .later)
    }

    @Test func theyGoOverOnceThePageIsLeftAlone() {
        #expect(NumbersPlace.follows(seen: true, atTop: true, touched: false, spoken: false, sinceTouch: 0.5) == .after(NumbersPlace.rest - 0.5))
        #expect(NumbersPlace.follows(seen: true, atTop: true, touched: false, spoken: false, sinceTouch: NumbersPlace.rest) == .now)
    }

    /// In one column, or under another page, there is nothing to jump.
    @Test func unseenTheyGoAtOnce() {
        #expect(NumbersPlace.follows(seen: false, atTop: false, touched: true, spoken: true, sinceTouch: 0) == .now)
    }

    @Test func theLineSaysWhatCameIn() {
        #expect(BasecampArrived.words(needs: 1, review: 3) == "1 thread needs you")
        #expect(BasecampArrived.words(needs: 2, review: 0) == "2 threads need you")
        #expect(BasecampArrived.words(needs: 0, review: 1) == "1 thread needs review")
        #expect(BasecampArrived.words(needs: 0, review: 4) == "4 threads need review")
    }
}

/// Basecamp's page and the count beside "Basecamp" read one list.
struct BasecampWaitingTests {
    private func listed(_ id: String) -> ReviewRow {
        ReviewRow(threadId: id, title: "Migrate the schema", status: .needsYou, label: "Approval",
                  agent: AgentRef(key: "claude-code", name: "Claude Code"), updatedAt: 1_791_020_400_000, needsYou: true)
    }
    private func read(_ range: BasecampRange, at: Int64, _ rows: [ReviewRow]) -> Basecamp {
        Basecamp(range: range, greeting: "", title: "", updatedAt: at, review: rows)
    }

    /// The number beside "Basecamp" is the page's "Needs you": what only waits for a review isn't
    /// in it (11 beside the page's 10), and while Basecamp is open there is no number at all.
    @Test func theNumberBesideBasecampCountsOnlyWhatNeedsThePerson() {
        var finished = listed("c"); finished.status = .done; finished.label = nil; finished.needsYou = false
        let rows = [listed("a"), listed("b"), finished]
        #expect(Basecamp.beside(rows, open: false) == 2)
        // A computer from before the two lists: the row's own state says it.
        var older = listed("d"); older.needsYou = nil
        var olderDone = finished; olderDone.needsYou = nil
        #expect(Basecamp.beside([older, olderDone], open: false) == 1)
        #expect(Basecamp.beside(rows, open: true) == 0)
        #expect(Basecamp.beside([], open: false) == 0)
    }

    /// "This week" was read after "Today": its rows are the newer word, for the page and the
    /// count alike. (The count once read only "Today", and stood still while the page moved on.)
    @Test func theNewestReadSpeaksForEveryRange() {
        let today = read(.today, at: 100, [listed("a"), listed("b")])
        let week = read(.week, at: 200, [listed("b")])
        let all = [BasecampRange.today: today, .week: week]
        #expect(Basecamp.waiting(in: all, range: .today, together: true) == [listed("b")])
        #expect(Basecamp.waiting(in: all, range: .week, together: true) == [listed("b")])
        // Only "This week" was ever read (the pick is remembered): there is still a count.
        #expect(Basecamp.waiting(in: [.week: week], range: .today, together: true) == [listed("b")])
    }

    @Test func anOlderComputerSpeaksPerRange() {
        let today = read(.today, at: 100, [listed("a"), listed("b")])
        let week = read(.week, at: 200, [listed("b")])
        let all = [BasecampRange.today: today, .week: week]
        #expect(Basecamp.waiting(in: all, range: .today, together: false) == [listed("a"), listed("b")])
        #expect(Basecamp.waiting(in: [.week: week], range: .today, together: false).isEmpty)
    }

    @Test func nothingReadIsNothingListed() {
        #expect(Basecamp.waiting(in: [:], range: .today, together: true).isEmpty)
    }
}

/// The demo's quieter computers change the threads themselves, so the list, the count beside
/// Basecamp and Basecamp's page all say the same.
@MainActor
struct QuietDemoTests {
    @Test func quietLeavesNothingWaitingAndKeepsTheRest() throws {
        let asks = try row(["needs": approval, "ask": ["request_id": "r1", "detail": "pnpm test settings"], "run_state": "needs-you"])
        let failed = try row(["run_state": "failed"])
        let works = try row(["run_state": "working", "section": "working"])
        let unread = try row(["unseen": true])
        for thread in [asks, failed] {
            let shown = MockHost.shown(thread, as: "quiet")
            #expect(!shown.waitsOnYou && shown.needs == nil && shown.ask == nil && shown.runState == .idle)
        }
        #expect(MockHost.shown(works, as: "quiet") == works)
        #expect(MockHost.shown(unread, as: "quiet") == unread)
    }

    @Test func idleLeavesNothingWaitingWorkingOrUnread() throws {
        let threads = [
            try row(["needs": approval, "run_state": "needs-you"]),
            try row(["run_state": "working", "section": "working"]),
            try row(["unseen": true]),
        ]
        for thread in threads {
            let shown = MockHost.shown(thread, as: "idle")
            #expect(!shown.waitsOnYou && !shown.atWork && !shown.unseen && shown.section == .settled)
        }
    }

    @Test func withoutTheSwitchTheDemoIsAsItWas() throws {
        let asks = try row(["needs": approval, "run_state": "needs-you"])
        #expect(MockHost.shown(asks, as: nil) == asks)
    }

    /// The whole demo, once started. (A later step of its seeding once put a failing check
    /// back on a thread, which then waited beside "Nothing needs you".)
    @Test func aQuieterDemoStartsWithNothingWaiting() {
        for shows in ["quiet", "idle"] {
            let mac = MockHost()
            mac.shows = shows
            mac.start()
            #expect(!mac.all.isEmpty)
            #expect(!mac.all.contains { $0.waitsOnYou || $0.needs != nil }, "\(shows)")
            // What the demo's Basecamp lists besides, and what it shows at work.
            if shows == "idle" {
                #expect(!mac.all.contains { $0.unseen || $0.runState == .failed || $0.atWork })
            }
            mac.stop()
        }
    }

    @Test func aSubAgentThatWaitedWorksOnInAQuietDemo() throws {
        let waits = SubAgent(agent: AgentRef(key: "claude-code", name: "Claude Code"), title: "Benchmark the scroll path", state: .needsYou)
        var thread = try row(["run_state": "working", "section": "working"])
        thread.subAgents = [waits]
        #expect(MockHost.shown(thread, as: "quiet").subAgents?.map(\.state) == [.running])
    }
}
