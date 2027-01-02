import Foundation
import Testing
@testable import Trek

/// What the phone shows of what computers tell it since 0.4.84, read from the fixture their own
/// test writes (crates/trek-remote/src/protocol/catch_up.rs): an agent's word on a command, fast
/// mode, a sign-in under a failed turn, each account's usage, "Waited on you" and two settings.
@MainActor
struct CatchUpTests {
    static func fixture() throws -> [ServerMessage] {
        let url = RepoFiles.ios.appending(path: "TrekTests/Fixtures/catch-up-wire.jsonl")
        return try String(contentsOf: url, encoding: .utf8).split(separator: "\n").map { try ServerMessage.decode(Data($0.utf8)) }
    }

    /// The fixture's threads and agents on a connected computer that serves `features`.
    private func connected(_ features: [MacFeature]) throws -> (AppModel, HostLink, RecordingBackend) {
        guard case .snapshot(let snapshot) = try Self.fixture()[0] else { throw CancellationError() }
        let computer = RecordingBackend()
        let link = HostLink(paired: .demo, backend: computer)
        link.connection = .connected
        link.features = Set(features.map(\.rawValue))
        link.agents = snapshot.agents
        let model = AppModel(drafts: DraftStore(url: nil))
        model.allowSharing()
        model.links = [link]
        model.threads = snapshot.threads.map { t in
            var t = t
            t.id = link.qualified(t.id)
            return t
        }
        return (model, link, computer)
    }

    @Test func whatAComputerSendsIsRead() throws {
        let messages = try Self.fixture()
        #expect(messages.count == 5)

        guard case .snapshot(let snapshot) = messages[0] else { Issue.record("not a snapshot"); return }
        #expect(snapshot.threads.map(\.fast) == [true, nil])
        #expect(snapshot.threads[1].signIn?.agent == "claude-code" && snapshot.threads[1].signIn?.label == "Sign in to Claude Code")
        #expect(snapshot.agents[0].models.map(\.fast) == [true, nil])

        guard case .item(_, let item) = messages[1], case .approval(let ask) = item.body else { Issue.record("not an approval"); return }
        #expect(ask.about == "Claude Code says: Run the auth tests" && ask.detail == "cargo test -p auth")
        // Kept with the transcript, so it's there when the thread opens again.
        let encoder = JSONEncoder()
        encoder.keyEncodingStrategy = .convertToSnakeCase
        #expect(try ServerMessage.decoder.decode(TItem.self, from: encoder.encode(item)) == item)

        guard case .usage(_, let usage) = messages[2] else { Issue.record("not usage"); return }
        let claude = usage.providers[0]
        #expect(claude.account == "Default" && claude.accounts?.map(\.label) == ["Work", "Side projects"])
        #expect(claude.accounts?[0].limits.map(\.percent) == [91, 33] && claude.accounts?[1].error == "Not signed in")
        // One that says nothing hasn't been read yet: that isn't a plan without limits.
        #expect(!ProviderAccount(label: "New").read && ProviderAccount(label: "New", noLimits: true).read)
        // A model's limit the last answer left out keeps its own time. It says it, so the card doesn't.
        #expect(claude.limits.map(\.asOf) == [nil, 1_798_360_000_000] && claude.asOf == 1_798_360_000_000)
        #expect(UsageAge.line(claude.asOf, limits: claude.limits) == nil)
        // The toolbar's gauge is the login's own, as the card's figure is.
        #expect(usage.peak == 42)

        guard case .basecamp(_, let recap) = messages[3] else { Issue.record("not basecamp"); return }
        let waits = try #require(recap.waits)
        #expect(waits.asks == 14 && waits.longest == "1h 5m" && waits.more == 2)
        #expect(waits.threads.map(\.threadId) == ["t1", "t3"] && waits.threads[1].subAgent == true && waits.threads[1].project == nil)

        guard case .settings(_, let settings) = messages[4] else { Issue.record("not settings"); return }
        #expect(settings.stayReachable == true && settings.stayRefused == true && settings.lastSelected == true)
    }

    @Test func theThreadsThatWaitedOpen() throws {
        let recap = try Self.fixture()[3]
        func loaded(_ features: [MacFeature]) throws -> (HostLink, Basecamp?) {
            let (model, link, computer) = try connected(features)
            model.loadBasecamp(.week, on: link)
            guard case .basecamp(_, let b) = recap else { throw CancellationError() }
            model.handle(.basecamp(re: try #require(computer.sent.last?.id), b), from: link)
            return (link, link.basecamp[.week])
        }
        let (link, said) = try loaded([.basecampV2, .basecampWaits])
        #expect(said?.waits?.threads.map(\.threadId) == [link.qualified("t1"), link.qualified("t3")], "as the thread's page is asked for")
        // A computer that doesn't list it: nothing of it is shown.
        #expect(try loaded([.basecampV2]).1?.waits == nil)
    }

    @Test func fastIsAskedForOnlyWhereTheModelHasIt() throws {
        let (model, link, computer) = try connected([.fast])
        let tid = link.qualified("t2")
        #expect(model.hasFast(agent: "claude-code", model: "claude-opus-5-5", on: tid))
        #expect(!model.hasFast(agent: "claude-code", model: "claude-sonnet-5-5", on: tid))
        let last = { computer.sent.last?.message.json(id: nil) ?? [:] }
        model.setPrefs(tid, fast: true)
        #expect(last()["fast"] as? Bool == true && last()["model"] == nil)
        #expect(model.thread(tid)?.fast == true, "shown at once")
        // Refused: the row is as it was.
        model.handle(.error(re: try #require(computer.sent.last?.id), code: .badRequest, message: "It has no fast mode"), from: link)
        #expect(model.thread(tid)?.fast != true)
        // On a model without it nothing stays on, and the change says nothing of it.
        let quick = link.qualified("t1")
        model.setPrefs(quick, model: "claude-sonnet-5-5")
        #expect(model.thread(quick)?.fast == false && last()["fast"] == nil)
        // A computer from before it isn't asked.
        link.features = []
        #expect(!model.hasFast(agent: "claude-code", model: "claude-opus-5-5", on: tid))
    }

    @Test func aNewThreadSaysFastOnlyWhenItsOn() {
        func json(_ fast: Bool) -> [String: Any] {
            ClientMessage.newThread(projectId: "p", agent: "claude-code", model: nil, text: "x", worktree: false, effort: nil,
                                    access: nil, plan: false, images: [], fast: fast).json(id: nil)
        }
        #expect(json(true)["fast"] as? Bool == true)
        #expect(json(false)["fast"] == nil)
    }

    @Test func aSignInIsOfferedOnlyWhereItCanBeOpened() throws {
        let (model, link, _) = try connected([.turnSignIn, .agentSignIn])
        let failed = try #require(model.thread(link.qualified("t2")))
        let offer = try #require(model.offeredSignIn(failed))
        // The button says where: the error's own line for it goes.
        #expect(offer.without("Unauthorized (401). \(offer.hint)") == "Unauthorized (401).")
        #expect(offer.without("Something else") == "Something else")
        #expect(offer.without(offer.hint) == offer.hint, "never an empty error")
        #expect(try model.offeredSignIn(#require(model.thread(link.qualified("t1")))) == nil)
        link.features = [MacFeature.turnSignIn.rawValue]
        #expect(model.offeredSignIn(failed) == nil)
    }

    @Test func aDefaultPickedEndsLastSelected() throws {
        guard case .settings(_, let settings) = try Self.fixture()[4] else { Issue.record("not settings"); return }
        // Each goes alone: the computer refuses the two together.
        #expect(SettingsChange(defaultAgent: "codex").json.keys.sorted() == ["default_agent"])
        #expect(SettingsChange(lastSelected: true).json as? [String: Bool] == ["last_selected": true])
        #expect(SettingsChange(stayReachable: false).json as? [String: Bool] == ["stay_reachable": false])
        #expect(SettingsChange(defaultAgent: "codex").applied(to: settings).lastSelected == false)
        #expect(SettingsChange(theme: .paper).applied(to: settings).lastSelected == true)
        #expect(SettingsChange(lastSelected: true).applied(to: settings).defaultAgent == settings.defaultAgent)
        let off = SettingsChange(stayReachable: false).applied(to: settings)
        #expect(off.stayReachable == false && off.stayRefused == nil)
        // A computer from before the setting isn't given one.
        var old = settings
        old.lastSelected = nil
        #expect(SettingsChange(defaultAgent: "codex").applied(to: old).lastSelected == nil)
    }
}
