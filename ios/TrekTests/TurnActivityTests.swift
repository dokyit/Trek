import Foundation
import Testing
@testable import Trek

private let now = Date(timeIntervalSince1970: 1_800_000_000)
private let nowMs = Int64(now.timeIntervalSince1970 * 1000)

@MainActor
private func thread(_ id: String, _ state: RunState = .idle, needs: Needs? = nil, ask: RowAsk? = nil, section: ThreadSection = .inbox,
                    since: Int64? = nil, activity: String? = nil, updated: Int64 = nowMs) -> ThreadSummary {
    var t = ThreadSummary(id: "h:\(id)", title: id, project: ProjectRef(id: "p", name: "trek", hue: 24, monogram: "TR"),
                          agent: AgentRef(key: "codex", name: "Codex"), model: nil, modelLabel: nil, runState: state, needs: needs,
                          section: section, unseen: false, pinned: false, branch: nil, worktree: false, activity: activity,
                          workingSince: since, updatedAt: updated, additions: 0, deletions: 0)
    t.ask = ask
    return t
}

@MainActor
private func pick(_ threads: [ThreadSummary]) -> TurnActivityAttributes.ContentState? {
    TurnActivityPick.state(threads: threads, now: now) { ("h", String($0.dropFirst(2))) }
}

@MainActor
struct TurnActivityPickTests {
    @Test func nothingMovingOrBlockedHoldsItUp() {
        #expect(pick([]) == nil)
        #expect(pick([thread("quiet")]) == nil)
        // A failure never settled, a thread paused at a limit: they could stay for days.
        #expect(pick([thread("broke", .failed, needs: Needs(kind: .failed, text: "It broke"))]) == nil)
        #expect(pick([thread("paused", needs: Needs(kind: .limit, text: "Paused"))]) == nil)
        var server = thread("server")
        server.background = ["npm run dev"]
        #expect(pick([server]) == nil, "a dev server may run all day")
        #expect(pick([thread("put away", .working, section: .snoozed, since: nowMs)]) == nil, "snoozed on purpose")
        let old = nowMs - Int64(TurnActivityPick.asksFor * 1000) - 1000
        #expect(pick([thread("old", needs: Needs(kind: .approval, text: "Run it?"), updated: old)]) == nil)
    }

    @Test func whatAsksComesBeforeWhatWorks() {
        let state = pick([thread("working", .working, since: nowMs, activity: "Reading `store.rs`"),
                          thread("asking", .needsYou, needs: Needs(kind: .question, text: "Which CI?"))])
        #expect(state?.kind == .asking)
        #expect(state?.title == "asking")
        #expect(state?.line == "Which CI?")
        #expect(state?.requestID == nil, "a question is answered in the app")
        #expect(state?.others == "+1 thread")
    }

    @Test func theTurnStartedLastIsShownWithoutItsBackticks() throws {
        let state = try #require(pick([thread("first", .working, since: nowMs - 60_000),
                                       thread("last", .working, since: nowMs - 1000, activity: "Reading `store.rs`")]))
        #expect(state.kind == .working)
        #expect(state.title == "last")
        #expect(state.line == "Reading store.rs")
        #expect(state.since == Date(timeIntervalSince1970: Double(nowMs - 1000) / 1000))
        #expect(state.others == "+1 thread")
        #expect(state.hostID == "h" && state.bareID == "last" && state.threadID == "h:last")
        #expect(state.link?.absoluteString == "trek://open?thread=last&host=h")
    }

    @Test func anApprovalCanBeAnsweredFromTheCard() {
        let state = pick([thread("a", .needsYou, needs: Needs(kind: .approval, text: "Run cargo test?"),
                                 ask: RowAsk(requestId: "r1", detail: "cargo test"))])
        #expect(state?.requestID == "r1")
        #expect(state?.warning == nil)
    }

    @Test func butNotOneThatLooksDestructiveAnywhereInIt() {
        // Its first line reads harmless: the row's words alone would have let it through.
        let state = pick([thread("a", .needsYou, needs: Needs(kind: .approval, text: "Run cargo test?"),
                                 ask: RowAsk(requestId: "r1", detail: "cargo test\nrm -rf target"))])
        #expect(state?.requestID == nil)
        #expect(state?.warning == "deletes files")
    }

    @Test func norOneTheCardCantShowWhole() {
        // Its first line is all the card shows; Allow would run the second as well.
        let twoLines = pick([thread("a", .needsYou, needs: Needs(kind: .approval, text: "Run npm test?"),
                                    ask: RowAsk(requestId: "r1", detail: "npm test\nnode -e \"require('child_process').execSync('/tmp/p')\""))])
        #expect(twoLines?.requestID == nil)
        #expect(twoLines?.warning == nil, "it isn't destructive-looking, just longer than the card")
        // One line, but longer than the card's line.
        let long = "npm test -- " + String(repeating: "a", count: 200) + " ; node x.js"
        let cut = pick([thread("a", .needsYou, needs: Needs(kind: .approval, text: "Run \(long)?"),
                               ask: RowAsk(requestId: "r1", detail: long))])
        #expect(cut?.requestID == nil)
    }

    @Test func norAnOlderMacsOrASubAgents() {
        #expect(pick([thread("old", .needsYou, needs: Needs(kind: .approval, text: "Run it?"))])?.requestID == nil)
        var parent = thread("parent", .idle, needs: Needs(kind: .approval, text: "Sub-agent needs you"), ask: RowAsk(requestId: "r1"))
        parent.needsThread = "h:kid"
        #expect(pick([parent])?.requestID == nil, "it's answered in the sub-agent's thread")
    }

    @Test func itSaysHowManyMoreWaitAndWhatStillRuns() {
        var server = thread("server")
        server.background = ["npm run dev"]
        let state = pick([thread("a", .needsYou, needs: Needs(kind: .approval, text: "Run it?")),
                          thread("b", .needsYou, needs: Needs(kind: .plan, text: "Plan ready"), updated: nowMs - 1000),
                          thread("c", .working, since: nowMs),
                          server])
        #expect(state?.title == "a", "the newest request")
        #expect(state?.waitingOnYou == 2)
        #expect(state?.others == "1 more needs you · +2")
    }

    @Test func longWordsAreClippedToFitWhatTheCardMayCarry() {
        let long = String(repeating: "word ", count: 200)
        let state = pick([thread("a", .working, since: nowMs, activity: long)])
        #expect((state?.line.count ?? 0) <= 140)
        #expect(state?.line.hasSuffix("…") == true)
    }

    @Test func whenItEndsItSaysSoAndOffersNothing() throws {
        let asking = try #require(pick([thread("a", .needsYou, needs: Needs(kind: .approval, text: "Run it?"),
                                               ask: RowAsk(requestId: "r1", detail: "ls"))]))
        let end = TurnActivityPick.finished(asking, now: now)
        #expect(end.kind == .finished)
        #expect(end.requestID == nil && end.warning == nil)
        #expect(end.others.isEmpty)
    }

    @Test func theMacsPlainWordsAndPlanAreShown() throws {
        var t = thread("a", .working, since: nowMs, activity: "cd /Users/me/x && cargo test")
        t.step = "Running the Rust tests"
        t.stepProgress = StepProgress(done: 2, total: 5)
        let state = try #require(pick([t]))
        #expect(state.line == "Running the Rust tests")
        #expect(state.stepsLine == "Step 3 of 5")
        #expect(state.fraction == 0.4)
        #expect(state.others.isEmpty)
    }

    @Test func anOlderMacsLineLosesItsFoldersAndCd() throws {
        let state = try #require(pick([thread("a", .working, since: nowMs,
            activity: #"cd "/Users/me/Library/Application Support/dev.trek.Trek/worktrees/Trek/x" && cargo test"#)]))
        #expect(state.line == "cargo test")
        #expect(StepWords.tidy("Edit /Users/me/Developer/Trek/ios/Trek/Phone/PhoneHost.swift") == "Edit PhoneHost.swift")
        #expect(StepWords.tidy("Read ~/notes/today.md and src/a.rs") == "Read today.md and src/a.rs")
        #expect(StepWords.tidy("Fetch https://docs.rs/serde/latest") == "Fetch https://docs.rs/serde/latest", "a link stays whole")
        #expect(StepWords.tidy("Run cd /tmp && rm x?") == "Run rm x?")
        #expect(pick([thread("b", .working, since: nowMs)])?.line != "Thinking")
    }

    // MARK: A row per thread

    @Test func oneThreadKeepsTheOneThreadCard() throws {
        let state = try #require(pick([thread("a", .working, since: nowMs, activity: "Reading `store.rs`")]))
        #expect(state.rows == nil && state.more == nil)
        #expect(!state.isList)
        #expect(state.threadCount == 1)
    }

    @Test func severalThreadsGetARowEachWithTheirOwnNameAgentAndClock() throws {
        var a = thread("first", .working, since: nowMs - 600_000, activity: "Thinking")
        a.agent = AgentRef(key: "claude", name: "Claude Code")
        var b = thread("last", .working, since: nowMs - 5_000)
        b.step = "Running the iOS tests"
        let state = try #require(pick([a, b]))
        #expect(state.isList)
        let rows = state.shownRows
        #expect(rows.map(\.title) == ["last", "first"], "the turn started last comes first, as the card's own thread")
        #expect(rows[0].status == "Running the iOS tests")
        #expect(rows[0].agent == "Codex" && rows[1].agent == "Claude Code")
        #expect(rows[0].since == Date(timeIntervalSince1970: Double(nowMs - 5_000) / 1000))
        #expect(rows[1].since == Date(timeIntervalSince1970: Double(nowMs - 600_000) / 1000))
        #expect(rows[1].link?.absoluteString == "trek://open?thread=first&host=h")
        #expect(state.more == 0 && state.threadCount == 2)
    }

    @Test func thinkingIsSaidInTheHikersWordsAsTheThreadsViewSaysThem() throws {
        let t = thread("a", .working, since: nowMs - 125_000, activity: "Thinking…")
        let state = try #require(pick([t, thread("b", .working, since: nowMs)]))
        let row = try #require(state.shownRows.first { $0.title == "a" })
        #expect(TrailWord.words.contains(String(row.status.dropLast())), "\(row.status)")
        #expect(row.status.hasSuffix("…"))
        // The same word for the same minute of the same turn, and it moves on only once a minute.
        #expect(row.status == TurnActivityPick.working(t, now: now.addingTimeInterval(-4)))
        #expect(TurnActivityPick.working(t, now: now) == TrailWord.word(t.id, 120) + "…")
    }

    @Test func whatNeedsYouIsTheTopRowInEmberThenThreeAndMore() throws {
        var threads = (1...4).map { thread("w\($0)", .working, since: nowMs - Int64($0) * 1000) }
        threads.append(thread("ask", .needsYou, needs: Needs(kind: .question, text: "Which `CI`?")))
        let state = try #require(pick(threads))
        let rows = state.shownRows
        #expect(rows.count == 3)
        #expect(rows[0].kind == .asking && rows[0].title == "ask" && rows[0].status == "Which CI?")
        #expect(rows[0].since == nil, "nothing ticks while it waits on you")
        #expect(rows[1...].map(\.title) == ["w1", "w2"])
        #expect(state.more == 2 && state.threadCount == 5)
        #expect(state.askingCount == 1)
        #expect(state.tally == "5 threads · 1 needs you")
    }

    @Test func withoutPlusSeveralThreadsKeepTheOneThreadCardWithTheRestCounted() throws {
        var threads = (1...4).map { thread("w\($0)", .working, since: nowMs - Int64($0) * 1000) }
        threads.append(thread("ask", .needsYou, needs: Needs(kind: .question, text: "Which CI?")))
        let free = try #require(TurnActivityPick.state(threads: threads, now: now, rows: false) { ("h", String($0.dropFirst(2))) })
        #expect(!free.isList && free.rows == nil && free.more == nil, "free Trek: no row per thread")
        #expect(free.title == "ask", "what needs you is still the card's thread")
        #expect(free.others == "+4 threads")
        let plus = try #require(pick(threads))
        #expect(plus.isList, "Plus: a row each")
        #expect(plus.title == free.title && plus.kind == free.kind)
    }

    @Test func aWorkingThreadThatAlsoAsksIsCountedOnce() throws {
        // A parent still at work with its sub-agent's approval up, and one other thread working.
        let parent = thread("p", .working, needs: Needs(kind: .approval, text: "Run git push?"))
        let other = thread("w", .working, since: nowMs - 1000)
        let free = try #require(TurnActivityPick.state(threads: [parent, other], now: now, rows: false) { ("h", String($0.dropFirst(2))) })
        #expect(free.title == "p")
        #expect(free.others == "+1 thread", "the asking parent isn't also one of the others at work")
    }

    @Test func onlyWhatHoldsTheCardUpGetsARow() throws {
        var server = thread("server")
        server.background = ["npm run dev"]
        var kid = thread("kid", .working, since: nowMs)
        kid.parentId = "h:a"
        let state = try #require(pick([thread("a", .working, since: nowMs), thread("b", .working, since: nowMs - 1),
                                       server, kid, thread("put away", .working, section: .snoozed, since: nowMs),
                                       thread("broke", .failed, needs: Needs(kind: .failed, text: "It broke"))]))
        #expect(state.shownRows.map(\.title) == ["a", "b"])
        #expect(state.more == 0)
    }

    @Test func theWorstCaseStillFitsWhatActivityKitCarries() throws {
        // Four bytes a character, every field as long as it may be, ids as long as a Mac's.
        let wide = String(repeating: "🏔", count: 400)
        let threads = (0..<12).map { i -> ThreadSummary in
            var t = thread(String(repeating: "x", count: 60) + "\(i)", .working, since: nowMs - Int64(i), activity: wide)
            t.title = wide
            t.step = wide
            t.agent = AgentRef(key: "a", name: wide)
            t.project = ProjectRef(id: "p", name: wide, hue: 1, monogram: "W")
            return t
        }
        let state = try #require(pick(threads))
        #expect(TurnActivityPick.bytes(state) <= TurnActivityPick.mostBytes, "\(TurnActivityPick.bytes(state)) bytes")
        #expect(state.shownRows.count >= 2)
        #expect(state.threadCount == 12, "rows let go are still counted")
    }

    @Test func endingLeavesTheOneThreadCardsWords() throws {
        let state = try #require(pick([thread("a", .working, since: nowMs), thread("b", .working, since: nowMs - 1)]))
        let end = TurnActivityPick.finished(state, now: now)
        #expect(!end.isList && end.rows == nil)
    }

    @Test func aCardAnOlderBuildLeftStillDecodes() throws {
        let state = try #require(pick([thread("a", .working, since: nowMs, activity: "Reading")]))
        var json = try #require(try JSONSerialization.jsonObject(with: JSONEncoder().encode(state)) as? [String: Any])
        json.removeValue(forKey: "rows")
        json.removeValue(forKey: "more")
        let old = try JSONDecoder().decode(TurnActivityAttributes.ContentState.self, from: JSONSerialization.data(withJSONObject: json))
        #expect(old.rows == nil && !old.isList && old.line == "Reading")
    }

    @Test func noProjectIsLeftOutAndIdsNeverShow() throws {
        var t = thread("a", .working, since: nowMs, activity: "npx jev apply a759d68c2372397c 4c49e5e2d47f7cf8")
        t.project = ProjectRef(id: "", name: "No project", hue: 272, monogram: "··")
        let state = try #require(pick([t]))
        #expect(state.project == nil)
        #expect(state.line == "npx jev apply")
        #expect(StepWords.tidy("Run ./x 3f2b1c9e-8a7d-4e6f-9b0a-1c2d3e4f5a6b?") == "Run ./x")
        #expect(StepWords.tidy("python3 5e499f604d876b1a.py") == "python3")
        #expect(StepWords.tidy("Editing deadbeef.rs") == "Editing deadbeef.rs", "a word, not an id")
    }

    @Test func aFailedTurnEndsTheCardWithWhatBroke() throws {
        let working = try #require(pick([thread("a", .working, since: nowMs)]))
        let failed = thread("a", .failed, needs: Needs(kind: .failed, text: "error in /Users/me/proj/src/main.rs"))
        let end = TurnActivityPick.finished(working, thread: failed, now: now)
        #expect(end.kind == .failed)
        #expect(end.line == "error in main.rs")
        #expect(TurnActivityPick.finished(working, thread: thread("a"), now: now).kind == .finished)
    }

    @Test func aStampAloneDoesntChangeHowItLooks() throws {
        var a = try #require(pick([thread("a", .working, since: nowMs)]))
        var b = a
        b.heard = now.addingTimeInterval(30)
        #expect(a.looksLike(b))
        a.line = "Something else"
        #expect(!a.looksLike(b))
    }
}

@MainActor
struct DiffCommentTests {
    @Test func whatChangedInALineIsWhatsLeftOfWhatTheyShare() {
        let parts = DiffText.changedParts("let x = old_value;", "let x = new_value;")
        #expect(parts?.old == 8..<11)
        #expect(parts?.new == 8..<11)
        // Inserted words: nothing of the old line differs.
        let inserted = DiffText.changedParts("foo(a)", "foo(a, b)")
        #expect(inserted?.old == nil)
        #expect(inserted?.new == 5..<8)
        // Nothing in common worth saying so: the whole line is the change.
        #expect(DiffText.changedParts("completely different", "1234567") == nil)
        #expect(DiffText.changedParts(String(repeating: "a", count: 3000), "b") == nil, "too long to compare")
    }

    @Test func aLineReplacedIsMarkedOnBothSidesAndAnAddedOneIsnt() throws {
        let diff = """
        @@ -1,2 +1,3 @@
        -let x = 1;
        +let x = 2;
        +let y = 3;
         done
        @@ -9 +10 @@
        -let z = 1;
        +let z = 2;
        """
        let lines = DiffText.parse(diff)
        // Two added for one removed: which replaced which can't be told.
        #expect(lines.filter { $0.changed != nil }.map(\.text) == ["let z = 1;", "let z = 2;"])
        let last = try #require(lines.last)
        #expect(last.number == 10)
        #expect(last.changed == 8..<9)
        #expect(DiffText.spoken(last) == "Line 10, added: let z = 2;")
    }

    @Test func anIndentIsCountedInColumnsAndKeptFromUsingUpTheLine() {
        #expect(DiffText.indent(of: "let x").columns == 0)
        #expect(DiffText.indent(of: "    let x").characters == 4)
        #expect(DiffText.indent(of: "\t\tlet x").columns == 8)
        #expect(DiffText.indent(of: "\t\tlet x").characters == 2)
        #expect(DiffText.indent(of: String(repeating: " ", count: 80) + "x").columns == 24)
        #expect(DiffText.indent(of: String(repeating: " ", count: 80) + "x").characters == 80, "all of it is left out of the text")
    }

    @Test func commentsKeepToTheOrderOfTheFileAndGoWhenEmptied() throws {
        let c = DiffComments()
        let lines = DiffText.parse("@@ -1 +1,2 @@\n-old\n+new\n+more")
        c.compose(path: "a.rs", line: lines[3])
        var second = try #require(c.composing)
        second.text = "And here"
        c.save(second)
        c.compose(path: "a.rs", line: lines[1])
        var first = try #require(c.composing)
        #expect(first.removed)
        #expect(first.text.isEmpty)
        first.text = "Here"
        c.save(first)
        #expect(c.list.map(\.text) == ["Here", "And here"])
        // Taken up again, it has what was written; emptied, it's gone.
        c.compose(path: "a.rs", line: lines[1])
        #expect(c.composing?.text == "Here")
        var emptied = try #require(c.composing)
        emptied.text = "  "
        c.save(emptied)
        #expect(c.list.map(\.text) == ["And here"])
    }

    @Test func theMessageSaysWhereEachIsAndTheLineItsAbout() {
        let list = [
            DiffComments.Comment(path: "src/a.rs", row: 1, number: 41, removed: true, quote: "    old();", text: "Why did this go?"),
            DiffComments.Comment(path: "src/a.rs", row: 2, number: 42, removed: false, quote: "new();", text: " Take the lock first. \n"),
        ]
        #expect(DiffComments.message(list) == """
        Comments on the diff:

        `src/a.rs:41` (a line it removes)
        > old();
        Why did this go?

        `src/a.rs:42`
        > new();
        Take the lock first.
        """)
    }
}

@MainActor
struct LaunchAndRenderTests {
    @Test func aNewModelHasntBootedSoNothingDrawsThePairingScreenYet() {
        let model = AppModel()
        #expect(!model.booted)
        #expect(model.mode == .unpaired, "it can't know yet: the Keychain is read as it boots")
    }

    @Test func comparingAnAnswerDoesntNeedTheMainActor() async {
        // SwiftUI compares rows on its render thread at times: a main-actor `==` traps there.
        nonisolated(unsafe) let pair = (MarkdownText(text: "x"), MarkdownText(text: "x"))
        nonisolated(unsafe) let other = MarkdownText(text: "y")
        let results = await Task.detached { (pair.0 == pair.1, pair.0 == other) }.value
        #expect(results.0)
        #expect(!results.1)
    }
}

/// The clock the owner has seen wrong: times come from the Mac as instants, and read in this
/// iPhone's own time zone.
@MainActor
struct ClockTests {
    @Test func aMessageFromAnHourAgoSaysThatHourHere() throws {
        let now = Date(timeIntervalSince1970: 1_800_000_000)
        let then = now.addingTimeInterval(-3600)
        let words = When.clock(Int64(then.timeIntervalSince1970 * 1000), now: now)
        let same = Calendar.current.isDate(then, inSameDayAs: now)
        let f = DateFormatter()
        f.setLocalizedDateFormatFromTemplate(same ? "jmm" : "EEEjmm")
        #expect(words == f.string(from: then))
    }

    @Test func aMacAheadOfThisPhoneDoesntGoNegative() {
        let now = Date(timeIntervalSince1970: 1_800_000_000)
        let ahead = Int64(now.timeIntervalSince1970 * 1000) + 90_000
        #expect(When.short(ahead, now: now) == "now")
        #expect(When.short(Int64(now.timeIntervalSince1970 * 1000) - 120_000, now: now) == "2m")
        #expect(When.duration(3661) == "1h 1m")
    }
}
