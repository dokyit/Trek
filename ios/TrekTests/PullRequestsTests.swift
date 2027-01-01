import Foundation
import Testing
@testable import Trek

/// The pull requests (feature `pull_requests`): the computer's own lines decode and the phone's
/// asks are the ones it reads (`Fixtures/pull-requests-wire.jsonl`, which its test writes), a
/// change goes onto the list it was made for and no other, a stack stays together, what each row
/// says and its colour, and when the page opens and closes.
@MainActor
struct PullRequestsTests {
    private static func lines() throws -> [String] {
        let url = RepoFiles.ios.appending(path: "TrekTests/Fixtures/pull-requests-wire.jsonl")
        return try String(contentsOf: url, encoding: .utf8).split(separator: "\n").map(String.init)
    }

    private static func list() throws -> PullList {
        guard case .pullRequests(_, let list) = try ServerMessage.decode(Data(lines()[3].utf8)) else { throw AppError("not the list") }
        return list
    }

    private static func change() throws -> PullChange {
        guard case .pullRequestsChanged(let change) = try ServerMessage.decode(Data(lines()[4].utf8)) else { throw AppError("not a change") }
        return change
    }

    private static func row(_ number: Int, _ state: PullState = .open, section: PullSection = .open, stack: String? = nil, needs: Bool = false,
                            project: String = "p1") -> Pull {
        Pull(key: "acme/web#\(number)", number: number, title: "Change \(number)", url: "https://github.com/acme/web/pull/\(number)",
             projectId: project, section: section, needsYou: needs, state: state, stack: stack, at: 1_798_000_000_000)
    }

    // MARK: The wire

    @Test func theAsksAreTheOnesTheComputerReads() throws {
        let asks: [ClientMessage] = [.pullRequests(again: false), .pullRequests(again: true), .pullRequestsClose]
        for (ask, line) in zip(asks, try Self.lines()) {
            let sent = ask.json(id: "1") as NSDictionary
            let read = try JSONSerialization.jsonObject(with: Data(line.utf8)) as? NSDictionary
            #expect(sent == read)
        }
    }

    @Test func theComputersListDecodesWhole() throws {
        let list = try Self.list()
        #expect(list.rev == 7 && list.pulls.count == 15)
        let first = try #require(list.pulls.first)
        #expect(first.key == "acme/atlas-web#128" && first.section == .needsYou && first.needsYou && first.state == .ready)
        #expect(first.passed == 14 && first.approved && first.threadId == "t1" && first.author == "sample-dev")
        #expect(first.page == URL(string: "https://github.com/acme/atlas-web/pull/128"))
        // Every state the computer has is one this app knows.
        #expect(Set(list.pulls.map(\.state)) == Set([.ready, .after, .failing, .needsReview, .changesRequested, .running, .conflicts, .waiting,
                                                     .draft, .approved, .cancelled, .baseMerged, .open, .merged, .closed]))
        #expect(list.status.readAt == 1_798_000_100_000 && list.status.reading == true && list.status.leftOut == 12)
        #expect(list.status.problems == [PullProblem(why: .noAccess, projectIds: ["p2"])])
    }

    @Test func aStateOrASectionFromANewerComputerReadsAsOpen() throws {
        let json = #"{"type":"pull_requests","rev":1,"pulls":[{"key":"a/b#1","number":1,"title":"One","project_id":"p1","section":"later","state":"queued","at":5},{"number":2}]}"#
        guard case .pullRequests(_, let list) = try ServerMessage.decode(Data(json.utf8)) else { Issue.record("not the list"); return }
        // The row that can't be read is left out, not the list.
        #expect(list.pulls.count == 1)
        #expect(list.pulls[0].state == .open && list.pulls[0].section == .open && !list.pulls[0].needsYou)
        #expect(list.pulls[0].page == nil)
    }

    @Test func onlyASecureWebPageIsOpened() {
        var pull = Self.row(1)
        for bad in ["http://github.com/a/b/pull/1", "javascript:alert(1)", "trek://open?thread=t1", "https://", ""] {
            pull.url = bad
            #expect(pull.page == nil, "\(bad)")
        }
    }

    // MARK: Changes

    @Test func aChangeGoesOntoTheListItWasMadeFor() throws {
        var list = try Self.list()
        #expect(list.take(try Self.change()) == .applied)
        #expect(list.rev == 8)
        // Its order says what is there, and in which order.
        #expect(list.pulls.map(\.number) == [90, 128])
        #expect(list.pulls[0].state == .waiting)
        #expect(list.status.problems == [PullProblem(why: .limited, until: 1_798_000_900_000)])
        // The same again is known already; one further on means something was missed.
        #expect(list.take(try Self.change()) == .known)
        #expect(list.take(PullChange(from: 11, rev: 12)) == .lost)
        #expect(list.pulls.count == 2)
    }

    @Test func withoutAnOrderRowsStayWhereTheyStood() {
        var list = PullList(rev: 1, pulls: [Self.row(1), Self.row(2), Self.row(3)])
        #expect(list.take(PullChange(from: 1, rev: 2, pulls: [Self.row(3, .draft), Self.row(4)], gone: ["acme/web#1"])) == .applied)
        #expect(list.pulls.map(\.number) == [2, 3, 4])
        #expect(list.pulls[1].state == .draft)
    }

    // MARK: The page

    @Test func aStackStaysTogetherAndCountsOnlyWhatNeedsYou() throws {
        let groups = PullGroup.of(try Self.list().pulls, in: .needsYou)
        #expect(groups.map { $0.pulls.map(\.number) } == [[128, 131], [87], [412], [143]])
        #expect(groups.flatMap(\.pulls).count(where: \.needsYou) == 4)
        let places = PullPlace.all(groups)
        #expect(places[0].n == 1 && places[0].of == 2 && places[1].n == 2)
        // No line inside a stack, none under the last.
        #expect(places.map(\.last) == [true, false, false, false, true])
        // Two stacks that follow each other stay two.
        let two = PullGroup.of([Self.row(1, stack: "a"), Self.row(2, stack: "a"), Self.row(3, stack: "b"), Self.row(4), Self.row(5)], in: .open)
        #expect(two.map(\.pulls.count) == [2, 1, 1, 1])
        #expect(PullGroup.of([Self.row(1), Self.row(2, project: "p2")], in: .open, project: "p2").map(\.id) == ["acme/web#2"])
    }

    @Test func eachRowSaysHowItStands() throws {
        let words = try Self.list().pulls.map(\.words)
        #expect(words == ["Ready to merge", "After #128", "2 checks failing", "Needs your review", "Changes requested", "3 checks left",
                          "Conflicts with main", "Waiting for review", "Draft", "Approved", "Checks cancelled", "Base #126 merged", "Open",
                          "Merged", "Closed unmerged"])
        let approved = try #require(try Self.list().pulls.first { $0.state == .approved })
        #expect(approved.reviewWords == nil)
    }

    /// Ember is for what waits for the user: someone else's that could be merged is quiet.
    @Test func onlyWhatNeedsYouIsEmber() {
        #expect(Self.row(1, .ready, needs: true).tone == .needsYou)
        #expect(Self.row(1, .ready).tone == .plain)
        #expect(Self.row(1, .changesRequested).tone == .plain)
        #expect(Self.row(1, .failing, needs: true).tone == .failed)
    }

    @Test func aRowIsReadOutWhole() throws {
        let places = PullPlace.all(PullGroup.of(try Self.list().pulls, in: .needsYou))
        #expect(places[0].spoken(project: "atlas-web", thread: "Ship it", ago: "4m ago")
            == "Refresh sessions in the auth middleware, Ready to merge, 14 passed, Approved, pull request 128 in atlas-web, 1 of 2 in a stack, thread Ship it, 4m ago")
        #expect(places[2].spoken(project: nil, thread: nil, ago: "just now")
            == "Keep drafts when the connection drops, 2 checks failing, clippy, Test (macOS), pull request 87, by sample-dev, just now")
    }

    // MARK: With a computer

    private func connect(features: [String]) -> (AppModel, HostLink, WakeTests.Computer) {
        let model = AppModel(drafts: DraftStore(url: nil))
        let mac = WakeTests.Computer()
        let link = HostLink(paired: PairedMac(address: "192.168.1.20:7420", token: "token-studio", hostName: "Studio", hostId: "studio",
                                              transport: .tls(.full(String(repeating: "ab", count: 32)))), backend: mac)
        model.attach(link)
        link.connection = .connected
        link.features = Set(features)
        return (model, link, mac)
    }

    @Test func aComputerWithoutThemHasNoDoor() {
        let (model, link, _) = connect(features: ["bots"])
        #expect(model.pullsLink == nil)
        link.features.insert("pull_requests")
        #expect(model.pullsLink === link)
    }

    @Test func thePageAsksAsItOpensAndLetsGoAsItCloses() async throws {
        let (model, link, mac) = connect(features: ["pull_requests"])
        let feed = model.pullsFeed(on: link)
        let page = Task { await feed.run(model) }
        while mac.pulls.isEmpty { try await Task.sleep(for: .milliseconds(5)) }
        #expect(mac.pulls == ["pull_requests"])
        mac.onMessage?(.pullRequests(re: mac.sent.last { $0.message.asksForPulls }?.id, PullList(rev: 3, pulls: [Self.row(1, .ready, section: .needsYou, needs: true)])))
        #expect(feed.list?.rev == 3 && feed.needsYou == 1)
        // What changes comes by itself.
        mac.onMessage?(.pullRequestsChanged(PullChange(from: 3, rev: 4, pulls: [Self.row(2)])))
        #expect(feed.list?.pulls.count == 2)
        #expect(mac.pulls == ["pull_requests"])
        // One that goes on from a list this phone never had: the whole is asked for.
        mac.onMessage?(.pullRequestsChanged(PullChange(from: 8, rev: 9)))
        #expect(mac.pulls == ["pull_requests", "pull_requests"])
        // A whole list nobody asked for stands for the one before it.
        mac.onMessage?(.pullRequests(re: nil, PullList(rev: 12, pulls: [])))
        #expect(feed.list?.rev == 12 && feed.needsYou == 0)
        page.cancel()
        await page.value
        #expect(mac.pulls.last == "pull_requests_close")
    }

    /// Closed before its answer came and opened again: the computer has to hear of both.
    @Test func thePageAsksAgainWhenItWasClosedBeforeTheAnswer() async throws {
        let (model, link, mac) = connect(features: ["pull_requests"])
        let feed = model.pullsFeed(on: link)
        let first = Task { await feed.run(model) }
        while mac.pulls.isEmpty { try await Task.sleep(for: .milliseconds(5)) }
        first.cancel()
        await first.value
        let second = Task { await feed.run(model) }
        while mac.pulls.count < 3 { try await Task.sleep(for: .milliseconds(5)) }
        #expect(mac.pulls == ["pull_requests", "pull_requests_close", "pull_requests"])
        second.cancel()
        await second.value
    }

    @Test func aPickedProjectThatIsHiddenIsPickedNoMore() throws {
        let (_, link, _) = connect(features: ["pull_requests"])
        let feed = PullsFeed(link: link)
        link.projects = [ProjectSummary(id: "p1", name: "atlas-web", hue: 24, monogram: "AW", branch: "main", isRepo: true)]
        feed.project = "p1"
        #expect(feed.picked == "p1")
        link.projects = []
        #expect(feed.picked == nil)
    }

    @Test func aListReadAWhileAgoSaysFromWhen() {
        let (_, link, _) = connect(features: ["pull_requests"])
        let feed = PullsFeed(link: link)
        let now = Date(timeIntervalSince1970: 1_798_000_000)
        let ms = Int64(now.timeIntervalSince1970 * 1000)
        func read(_ ago: Int64, _ problems: [PullProblem]? = nil) -> Int64? {
            feed.take(PullList(rev: 1, pulls: [Self.row(1)], status: PullStatus(readAt: ms - ago * 60_000, problems: problems)))
            return feed.from(now: now)
        }
        #expect(read(4) == nil)
        #expect(read(11) == ms - 11 * 60_000)
        #expect(read(4, [PullProblem(why: .limited)]) != nil)
        #expect(read(4, [PullProblem(why: .noAccess)]) == nil)
        link.connection = .offline("")
        #expect(read(4) != nil)
    }

    @Test func whatCouldNotBeReadIsSaid() {
        let (_, link, _) = connect(features: ["pull_requests"])
        let feed = PullsFeed(link: link)
        feed.take(PullList(rev: 1, pulls: [], status: PullStatus(problems: [PullProblem(why: .signedOut)])))
        #expect(feed.closedDoor == .signedOut && feed.problems { _ in nil }.isEmpty)
        // No login for one server: the rest can be read.
        feed.take(PullList(rev: 1, pulls: [], status: PullStatus(problems: [PullProblem(why: .signedOut, projectIds: ["p2"])])))
        #expect(feed.closedDoor == nil)
        #expect(feed.problems { _ in "tidepool" } == ["The GitHub CLI on Studio isn't signed in for tidepool."])
        feed.take(PullList(rev: 2, pulls: [Self.row(1)], status: PullStatus(problems: [PullProblem(why: .noAccess, projectIds: ["p2"]), PullProblem(why: .offline)])))
        #expect(feed.closedDoor == nil)
        #expect(feed.problems { $0 == "p2" ? "tidepool" : nil } == ["The GitHub account on Studio can't see tidepool.", "Studio can't reach GitHub."])
    }
}

private extension ClientMessage {
    var asksForPulls: Bool { if case .pullRequests = self { true } else { false } }
}

private extension WakeTests.Computer {
    /// Each thing it was sent about the pull requests, by its name on the wire.
    var pulls: [String] { sent.compactMap { $0.message.json(id: nil)["type"] as? String }.filter { $0.hasPrefix("pull_requests") } }
}
