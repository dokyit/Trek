import Foundation
import Testing
@testable import Trek

/// The pull requests (feature `pull_requests`): the computer's own lines decode and the phone's
/// asks are the ones it reads (`Fixtures/pull-requests-wire.jsonl`, which its test writes), a
/// change goes onto the list it was made for and no other, the page lists only what needs the user,
/// what it says where it can't be read, and when it opens and closes.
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

    private static func row(_ number: Int, _ state: PullState = .other, needs: Bool = false, project: String = "p1") -> Pull {
        Pull(key: "acme/web#\(number)", title: "Change \(number)", url: "https://github.com/acme/web/pull/\(number)", projectId: project,
             needsYou: needs, state: state)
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
        #expect(first.key == "acme/atlas-web#128" && first.needsYou && first.state == .ready && first.threadId == "t1")
        #expect(first.page == URL(string: "https://github.com/acme/atlas-web/pull/128"))
        #expect(list.status.readAt == 1_798_000_100_000 && list.status.reading == true && list.status.leftOut == 12)
        #expect(list.status.problems == [PullProblem(why: .noAccess, projectIds: ["p2"])])
    }

    @Test func aStateFromANewerComputerIsStillRead() throws {
        let json = #"{"type":"pull_requests","rev":1,"pulls":[{"key":"a/b#1","number":1,"title":"One","project_id":"p1","needs_you":true,"state":"queued","at":5},{"number":2}]}"#
        guard case .pullRequests(_, let list) = try ServerMessage.decode(Data(json.utf8)) else { Issue.record("not the list"); return }
        // The row that can't be read is left out, not the list.
        #expect(list.pulls.count == 1)
        #expect(list.pulls[0].needsYou && list.pulls[0].words == "Needs you")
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
        #expect(list.pulls.map(\.key) == ["acme/atlas-web#90", "acme/atlas-web#128"])
        #expect(!list.pulls[0].needsYou)
        #expect(list.status.problems == [PullProblem(why: .limited, until: 1_798_000_900_000)])
        // The same again is known already; one further on means something was missed.
        #expect(list.take(try Self.change()) == .known)
        #expect(list.take(PullChange(from: 11, rev: 12)) == .lost)
        #expect(list.pulls.count == 2)
    }

    @Test func withoutAnOrderRowsStayWhereTheyStood() {
        var list = PullList(rev: 1, pulls: [Self.row(1), Self.row(2), Self.row(3)])
        #expect(list.take(PullChange(from: 1, rev: 2, pulls: [Self.row(3, .ready), Self.row(4)], gone: ["acme/web#1"])) == .applied)
        #expect(list.pulls.map(\.key) == ["acme/web#2", "acme/web#3", "acme/web#4"])
        #expect(list.pulls[1].state == .ready)
    }

    // MARK: The page

    /// Of a stack only the one that needs the user is listed: the computer's list has #128, ready,
    /// and #131 that comes after it in one section.
    @Test func aStackBringsInOnlyTheOneThatNeedsYou() throws {
        let (_, link, _) = connect(features: ["pull_requests"])
        let feed = PullsFeed(link: link)
        feed.take(try Self.list())
        let keys = feed.shown.map(\.key)
        #expect(feed.list?.pulls.contains { $0.key == "acme/atlas-web#131" } == true)
        #expect(keys == ["acme/atlas-web#128", "acme/atlas-web#87", "acme/atlas-web#412", "acme/atlas-web#143"])
        // The number beside them, here and in an iPad's sidebar, is the rows there are.
        #expect(feed.needsYou == keys.count)
        #expect(feed.shown.map(\.words) == ["Ready to merge", "2 checks failing", "Needs your review", "Changes requested"])
    }

    @Test func aProjectIsPickedOnlyAmongSeveral() {
        let (_, link, _) = connect(features: ["pull_requests"])
        let feed = PullsFeed(link: link)
        feed.take(PullList(rev: 1, pulls: [Self.row(1, .ready, needs: true), Self.row(2, .ready, needs: true, project: "p2"), Self.row(3, project: "p3")]))
        #expect(feed.projects == ["p1", "p2"])
        feed.project = "p2"
        #expect(feed.shown.map(\.key) == ["acme/web#2"])
        // Its last one is done with: the others are listed again, and there's nothing to pick from.
        feed.take(PullList(rev: 2, pulls: [Self.row(1, .ready, needs: true)]))
        #expect(feed.picked == nil && feed.shown.map(\.key) == ["acme/web#1"])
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
        mac.onMessage?(.pullRequests(re: mac.sent.last { $0.message.asksForPulls }?.id, PullList(rev: 3, pulls: [Self.row(1, .ready, needs: true)])))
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

    /// Asked twice, and answered the other way round: the later ask's answer stands. What changed
    /// before an answer came is kept for it.
    @Test func answersAndChangesMayComeInAnyOrder() async throws {
        let (model, link, mac) = connect(features: ["pull_requests"])
        let feed = model.pullsFeed(on: link)
        let page = Task { await feed.run(model) }
        while mac.pulls.isEmpty { try await Task.sleep(for: .milliseconds(5)) }
        feed.ask(model, again: true)
        let asks = mac.sent.filter { $0.message.asksForPulls }.map(\.id)
        try #require(asks.count == 2)
        mac.onMessage?(.pullRequestsChanged(PullChange(from: 9, rev: 10, pulls: [Self.row(2)])))
        mac.onMessage?(.pullRequests(re: asks[1], PullList(rev: 9, pulls: [Self.row(1)])))
        mac.onMessage?(.pullRequests(re: asks[0], PullList(rev: 3, pulls: [])))
        #expect(feed.list?.rev == 10 && feed.list?.pulls.count == 2)
        #expect(mac.pulls == ["pull_requests", "pull_requests"])
        // Closed: a change it can't place asks for nothing, as that would open the page again.
        page.cancel()
        await page.value
        mac.onMessage?(.pullRequestsChanged(PullChange(from: 40, rev: 41)))
        #expect(mac.pulls.last == "pull_requests_close")
    }

    /// A whole list comes unasked while an ask is on its way: the newer of the two stands. After
    /// it, a computer that was started again counts from the beginning.
    @Test func anOlderAnswerDoesNotReplaceAListThatCameUnasked() async throws {
        for (unasked, answer) in [(UInt64(11), UInt64(10)), (10, 11)] {
            let (model, link, mac) = connect(features: ["pull_requests"])
            let feed = model.pullsFeed(on: link)
            feed.ask(model)
            mac.onMessage?(.pullRequests(re: nil, PullList(rev: unasked, pulls: [Self.row(Int(unasked))])))
            mac.onMessage?(.pullRequestsChanged(PullChange(from: 11, rev: 12)))
            mac.onMessage?(.pullRequests(re: mac.sent.last?.id, PullList(rev: answer, pulls: [Self.row(Int(answer))])))
            #expect(feed.list?.rev == 12 && feed.list?.pulls.map(\.key) == ["acme/web#11"])
            feed.ask(model)
            mac.onMessage?(.pullRequests(re: mac.sent.last?.id, PullList(rev: 1, pulls: [])))
            #expect(feed.list?.rev == 1)
        }
    }

    /// An ask with no answer leaves the list, and is said until the computer is heard again.
    @Test func aFailedAskKeepsTheListAndIsSaid() async throws {
        let (model, link, mac) = connect(features: ["pull_requests"])
        let feed = model.pullsFeed(on: link)
        feed.take(PullList(rev: 1, pulls: [Self.row(1)]))
        feed.ask(model, again: true)
        mac.onMessage?(.error(re: mac.sent.last?.id, code: .hostError, message: "No answer."))
        #expect(feed.list?.pulls.count == 1 && link.unanswered[.pulls] == "No answer.")
        mac.onMessage?(.pullRequestsChanged(PullChange(from: 1, rev: 2)))
        #expect(link.unanswered[.pulls] == nil)
    }

    @Test func aListReadAWhileAgoSaysFromWhen() {
        let (_, link, _) = connect(features: ["pull_requests"])
        let feed = PullsFeed(link: link)
        let now = Date(timeIntervalSince1970: 1_798_000_000)
        let ms = Int64(now.timeIntervalSince1970 * 1000)
        func read(_ ago: Int64, _ problems: [PullProblem]? = nil) -> Int64? {
            feed.take(PullList(rev: 1, pulls: [Self.row(1, .ready, needs: true)], status: PullStatus(readAt: ms - ago * 60_000, problems: problems)))
            return feed.from(now: now)
        }
        #expect(read(4) == nil)
        #expect(read(11) == ms - 11 * 60_000)
        #expect(read(4, [PullProblem(why: .limited)]) != nil)
        // What was read before stays listed, whatever the reason.
        for why in [PullProblem.Why.signedOut, .noGh, .failed, .offline] { #expect(read(4, [PullProblem(why: why)]) != nil) }
        #expect(read(4, [PullProblem(why: .failed, projectIds: ["p1"])]) != nil)
        #expect(read(4, [PullProblem(why: .failed, projectIds: ["p2"])]) == nil, "nothing of it is listed")
        #expect(read(4, [PullProblem(why: .noAccess, projectIds: ["p1"])]) == nil)
        link.connection = .offline("")
        #expect(read(4) != nil)
    }

    @Test func whatCouldNotBeReadIsSaid() {
        let (_, link, _) = connect(features: ["pull_requests"])
        let feed = PullsFeed(link: link)
        func said(_ status: PullStatus, computer: String? = nil) -> [String] {
            feed.take(PullList(rev: 1, pulls: [], status: status))
            return feed.problems(computer: computer) { $0 == "p2" ? "tidepool" : nil }
        }
        #expect(feed.waits)
        // Nothing could be asked: an empty page says that, never that nothing needs the user.
        #expect(said(PullStatus(problems: [PullProblem(why: .signedOut)])) == ["GitHub isn't signed in on your computer. Run gh auth login there."])
        #expect(feed.blocked && !feed.waits)
        #expect(said(PullStatus(readAt: 5, problems: [PullProblem(why: .offline)])) == ["Your computer can't reach GitHub."])
        #expect(feed.blocked)
        #expect(said(PullStatus(noProjects: true)) == ["None of your projects is on GitHub."])
        #expect(feed.blocked)
        #expect(said(PullStatus(problems: [PullProblem(why: .noAccess, projectIds: ["p2"])])) == ["Your GitHub account can't see tidepool."])
        #expect(feed.blocked)
        // The rest was read: this is said over it.
        #expect(said(PullStatus(readAt: 5, problems: [PullProblem(why: .signedOut, projectIds: ["p2"])])) == ["GitHub isn't signed in for tidepool."])
        #expect(!feed.blocked)
        // Not all of it was read: one that needs the user may be missing.
        #expect(said(PullStatus(readAt: 5, problems: [PullProblem(why: .failed, projectIds: ["p2"])])) == ["Couldn't read everything in tidepool from GitHub."])
        // The computer has its name where there are several.
        #expect(said(PullStatus(problems: [PullProblem(why: .offline)]), computer: "Studio") == ["Studio can't reach GitHub."])
        // All read, and nothing.
        #expect(said(PullStatus(readAt: 5)).isEmpty && !feed.blocked && !feed.waits)
        // Not all read yet: what there is doesn't need the user, the rest isn't known.
        feed.take(PullList(rev: 1, pulls: [Self.row(1)], status: PullStatus(reading: true)))
        #expect(feed.waits)
    }
}

private extension ClientMessage {
    var asksForPulls: Bool { if case .pullRequests = self { true } else { false } }
}

private extension WakeTests.Computer {
    /// Each thing it was sent about the pull requests, by its name on the wire.
    var pulls: [String] { sent.compactMap { $0.message.json(id: nil)["type"] as? String }.filter { $0.hasPrefix("pull_requests") } }
}
