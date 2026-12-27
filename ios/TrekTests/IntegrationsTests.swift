import Foundation
import Testing
@testable import Trek

/// Bots and Connections over the link: the Mac's replies decode (from the fixture the Mac's own
/// test writes, crates/trek-remote/src/protocol/integrations.rs), requests encode as it reads them,
/// what the user types for a key is never held back for later, and the catalog search finds what
/// the Mac's does.
@MainActor
struct IntegrationsTests {
    /// The lines of the fixture the Mac's own test writes.
    static func fixture() throws -> [ServerMessage] {
        let url = RepoFiles.ios.appending(path: "TrekTests/Fixtures/integrations-wire.jsonl")
        return try String(contentsOf: url, encoding: .utf8).split(separator: "\n").map { try ServerMessage.decode(Data($0.utf8)) }
    }

    @Test func macRepliesDecode() throws {
        let replies = try Self.fixture()
        #expect(replies.count == 6)

        guard case .bots(let re, let list) = replies[0] else { Issue.record("not bots"); return }
        #expect(re == "1")
        #expect(list.bots.map(\.id) == ["b1", "b2"])
        #expect(list.bots[0].state == .working && list.bots[0].busy == true && list.bots[0].avatar == "a1b2")
        #expect(list.bots[1].state == .needsKey && list.bots[1].canTakeOver == true)
        #expect(list.platform("telegram")?.credential == "Bot token")
        let api = list.platform("openai-compatible")
        #expect(api?.credentialOptional == true && api?.picksModel == true && api?.endpoint == "Address" && api?.namesBot == true)
        #expect(list.roles.first?.isStudyPartner == true)
        #expect(list.pal(3) == "p3" && list.pal(4) == nil)
        let muse = try #require(list.muse)
        #expect(muse.id == "m1" && muse.avatar == "c3d4" && muse.state == .connected)
        #expect(muse.mayHere == "Ask me first")
        #expect(muse.projects == [MuseProject(name: "trek"), MuseProject(name: "site")])
        #expect(muse.activity.map(\.failed) == [nil, true])
        #expect(muse.activity[0].at == 1_765_600_000_000)

        guard case .botCheck(_, let check) = replies[1] else { Issue.record("not bot_check"); return }
        #expect(check.checkId == "c1" && check.code == nil && check.error == nil)
        #expect(check.account?.bots?.first?.added == true)
        #expect(check.account?.models == ["m1"])

        guard case .connections(_, let connections) = replies[2] else { Issue.record("not connections"); return }
        let outlook = connections.servers[0]
        #expect(outlook.state == .signingIn && outlook.state.moving)
        #expect(outlook.next.kind == "cancel")
        #expect(outlook.signIn?.code == "K7QF2XMB")
        let brave = connections.servers[1]
        #expect(brave.state == .needsKey && brave.next == ConnectionStep(kind: "add_key", from: "brave.com"))
        #expect(brave.entry == nil && brave.detail == "401 from brave.com")
        #expect(outlook.another == "microsoft365" && brave.another == nil)
        let google = try #require(connections.group("google"))
        #expect(google.canAdd && google.finding && connections.moving)
        let maya = try #require(google.accounts.first)
        #expect(maya.title == "maya@example.com" && maya.state == .needsSignIn && maya.next.kind == "sign_in")
        #expect(maya.apps?.map(\.on) == [true, false] && maya.apps?.last?.refused == true)
        #expect(maya.connections == ["gmail", "googledrive"])
        #expect(google.adding.first?.key == "google+7" && google.adding.first?.failed == nil)

        guard case .connectionCatalog(_, let catalog) = replies[3] else { Issue.record("not connection_catalog"); return }
        #expect(catalog.entries.map(\.access.kind) == ["sign_in", "open", "token", "own_client", "device_code", "cli"])
        #expect(catalog.entry("gmail")?.access.needsClient == true && catalog.entry("gmail")?.group == "google")
        #expect(catalog.entry("linear")?.group == nil)
        #expect(catalog.entry("brave")?.asks?.first?.secret == true)
        #expect(catalog.entry("brave")?.added == true)
        #expect(catalog.featured == ["linear"])
    }

    /// A newer Mac's state or bot the phone doesn't know yet doesn't lose the rest of the list.
    @Test func unknownStatesDegrade() throws {
        let json = #"{"type":"bots","bots":[{"id":"x","name":"X","platform":"new","state":"dreaming","words":"Dreaming","on":true},{"broken":true}]}"#
        guard case .bots(_, let list) = try ServerMessage.decode(Data(json.utf8)) else { Issue.record("not bots"); return }
        #expect(list.bots.count == 1)
        #expect(list.bots[0].state == .unknown)
        let rows = #"{"type":"connections","servers":[{"name":"n","title":"N","on":true,"state":"warp","words":"?","next":{"kind":"teleport"}}]}"#
        guard case .connections(_, let c) = try ServerMessage.decode(Data(rows.utf8)) else { Issue.record("not connections"); return }
        #expect(c.servers.first?.state == .unknown)
    }

    /// A Mac from before accounts sends none: its servers are listed as they always were.
    @Test func anOlderMacsConnectionsAreAllListed() throws {
        let rows = #"{"type":"connections","servers":[{"name":"gmail","title":"Gmail","on":true,"state":"connected","words":"Connected","next":{"kind":"sign_out"}},{"name":"gmail-2","title":"Gmail","on":true,"state":"connected","words":"Connected","next":{"kind":"sign_out"}}]}"#
        guard case .connections(_, let c) = try ServerMessage.decode(Data(rows.utf8)) else { Issue.record("not connections"); return }
        #expect(c.groups.isEmpty && c.single.map(\.name) == ["gmail", "gmail-2"] && !c.moving)
        #expect(c.servers.allSatisfy { $0.another == nil })
    }

    /// A newer one says which belong to an account: those aren't listed again by themselves, and
    /// an account is found by any connection it has, as the one it goes by can change.
    @Test func anAccountsServersAreListedOnce() throws {
        let row = { (n: String) in #"{"name":"\#(n)","title":"T","on":true,"state":"connected","words":"Connected","next":{"kind":"none"}}"# }
        let json = #"{"type":"connections","servers":[\#(row("gmail")),\#(row("linear")),\#(row("googledrive"))],"groups":[{"id":"google","name":"Google","can_add":true,"accounts":[{"name":"gmail","title":"maya@example.com","on":true,"state":"connected","next":{"kind":"none"},"connections":["gmail","googledrive"]},{"broken":1}]}]}"#
        guard case .connections(_, let c) = try ServerMessage.decode(Data(json.utf8)) else { Issue.record("not connections"); return }
        #expect(c.single.map(\.name) == ["linear"])
        #expect(c.group("google")?.accounts.count == 1)
        #expect(c.account("googledrive")?.title == "maya@example.com")
        #expect(c.account("linear") == nil)
    }

    @Test func accountActionsEncodeAsTheMacReadsThem() {
        func json(_ a: ConnectionAction) -> [String: Any] { ClientMessage.connectionAction(a).json(id: nil) }
        let add = json(.addAccount(group: "google", apps: ["gmail"]))
        #expect(add["action"] as? String == "add_account" && add["group"] as? String == "google" && add["apps"] as? [String] == ["gmail"])
        let app = json(.appOn("gmail-4", entryId: "gmail", true))
        #expect(app["action"] as? String == "app_on" && app["name"] as? String == "gmail-4")
        #expect(app["entry_id"] as? String == "gmail" && app["on"] as? Bool == true)
        #expect(json(.cancelAccount(key: "google+1"))["key"] as? String == "google+1")
        #expect(json(.removeAccount("gmail"))["action"] as? String == "remove_account")
        #expect(json(.accountOn("gmail", false))["on"] as? Bool == false)
    }

    private func bots(_ json: String) throws -> BotsList {
        guard case .bots(_, let list) = try ServerMessage.decode(Data(json.utf8)) else { throw AppError("not bots") }
        return list
    }

    /// An older Mac says nothing of Muse: there's no row of it. A newer one's Muse that this app
    /// can't read doesn't take the bots with it.
    @Test func museIsThereOnlyWhenTheMacSaysSo() throws {
        let bot = #"{"id":"b","name":"B","platform":"trek","state":"connected","words":"Ready","on":true}"#
        #expect(try bots(#"{"type":"bots","bots":[\#(bot)]}"#).muse == nil)
        let strange = try bots(#"{"type":"bots","bots":[\#(bot)],"muse":{"who":"knows"}}"#)
        #expect(strange.muse == nil && strange.bots.count == 1)
        let newer = try bots(#"{"type":"bots","muse":{"id":"m","name":"Muse","state":"napping","words":"Napping","may":"Read only","projects":[{"name":"trek"},{}]}}"#)
        #expect(newer.muse?.state == .unknown && newer.muse?.words == "Napping")
        #expect(newer.muse?.projects.map(\.name) == ["trek"])
    }

    /// Off, it may do nothing, and the page says where that's changed. On, the same: a phone only
    /// turns it off.
    @Test func musesPageSaysWhatItMayDoAndWhereThatsChanged() throws {
        let off = try #require(try bots(#"{"type":"bots","muse":{"id":"m","name":"Muse","state":"off","words":"Off"}}"#).muse)
        #expect(off.mayHere == "Nothing in Trek" && off.projects.isEmpty && off.activity.isEmpty)
        #expect(off.changedOn("Studio") == "Turn it on in Trek on Studio.")
        let on = DemoIntegrations.muse
        #expect(on.changedOn("Studio") == "To let it do more, use Trek on Studio.")

        let turnOff = ClientMessage.botAction(.turnOff("m")).json(id: "3")
        #expect(turnOff["type"] as? String == "bot_action" && turnOff["action"] as? String == "turn_off")
        #expect(turnOff["bot_id"] as? String == "m")
        // Pressed as the connection comes back, it goes as soon as that's up.
        #expect(HostLink.waits(.botAction(.turnOff("m"))))
    }

    /// Open Muse leaves Trek for an address of Meta's: one the Muse app takes (its chat), that
    /// carries nothing of the user's.
    @Test func openMuseIsMusesOwnAddress() {
        #expect(MuseRow.page.absoluteString == "https://muse.ai/chat")
    }

    @Test func botAnswersAreOptionalPlainStrings() throws {
        let json = #"{"type":"bots","bots":[{"id":"b","name":"Routine","platform":"grok-bot","state":"connected","words":"Ready","on":true,"answer":"**plain** <script>"}]}"#
        guard case .bots(_, let list) = try ServerMessage.decode(Data(json.utf8)) else { Issue.record("not bots"); return }
        #expect(list.bots.first?.answer == "**plain** <script>")
    }

    @Test func requestsEncodeAsTheMacReadsThem() {
        let poll = ClientMessage.botCheck(platform: nil, secret: nil, endpoint: nil, checkId: "c1").json(id: "7")
        #expect(poll["type"] as? String == "bot_check")
        #expect(poll["platform"] as? String == "")
        #expect(poll["check_id"] as? String == "c1")
        #expect(poll["secret"] == nil)

        let setKey = ClientMessage.botAction(.setKey("b1", secret: "typed")).json(id: nil)
        #expect(setKey["type"] as? String == "bot_action")
        #expect(setKey["action"] as? String == "set_key")
        #expect(setKey["bot_id"] as? String == "b1")

        var hire = BotHire()
        hire.roleKey = "study"
        hire.name = "Sage"
        hire.pal = 3
        let h = ClientMessage.botHire(hire).json(id: nil)
        #expect(h["type"] as? String == "bot_hire" && h["role_key"] as? String == "study" && h["pal"] as? Int == 3)

        let add = ClientMessage.connectionAction(.add(entryId: "brave", values: ["k"])).json(id: nil)
        #expect(add["type"] as? String == "connection_action" && add["action"] as? String == "add")
        #expect(add["entry_id"] as? String == "brave" && add["values"] as? [String] == ["k"])

        let icon = ClientMessage.integrationIcon(integration: "linear", bot: nil, pal: nil).json(id: "2")
        #expect(icon["type"] as? String == "icon" && icon["integration"] as? String == "linear")
    }

    @Test func secretsAreNeverHeld() {
        let secret: [ClientMessage] = [
            .botCheck(platform: "telegram", secret: "t", endpoint: nil, checkId: nil),
            .botAction(.setKey("b", secret: "t")),
            .connectionAction(.add(entryId: "brave", values: ["t"])),
            .connectionAction(.setClient(vendor: "google", entryId: "gmail", clientId: "i", clientSecret: "s")),
            .connectionAction(.setValues("brave", values: ["t"])),
        ]
        for m in secret {
            #expect(m.carriesSecret)
            #expect(!HostLink.waits(m))
        }
        let plain: [ClientMessage] = [.bots, .connections, .connectionCatalog, .botAction(.pause("b")),
                                      .botCheck(platform: nil, secret: nil, endpoint: nil, checkId: "c")]
        for m in plain {
            #expect(!m.carriesSecret)
        }
        #expect(HostLink.waits(.bots))
    }

    @Test func catalogSearchFindsWhatTheMacsDoes() {
        let catalog = DemoIntegrations.catalog
        #expect(catalog.search("").count == catalog.entries.count)
        // Every word, anywhere in the entry, whatever the case.
        #expect(catalog.search("OUTLOOK teams").map(\.id) == ["microsoft-365"])
        // The category's name counts.
        #expect(Set(catalog.search("developer").map(\.id)) == ["github", "sentry", "supabase"])
        // Those whose name starts with it come first.
        #expect(catalog.search("se").first?.id == "sentry")
        // Within a category.
        #expect(catalog.search("", in: "notes").map(\.id) == ["notion", "obsidian"])
        #expect(catalog.search("zzz").isEmpty)
    }

    /// The demo Mac answers all of it, so the pages work there too (App Review uses it).
    @Test func demoAnswersBotsAndConnections() {
        #expect(MockHost.features.contains(MacFeature.bots.rawValue))
        #expect(MockHost.features.contains(MacFeature.connections.rawValue))
        #expect(!DemoIntegrations.botsList.bots.isEmpty)
        #expect(DemoIntegrations.botsList.muse?.state == .connected)
        #expect(DemoIntegrations.servers.contains { $0.state == .needsSignIn })
        #expect(DemoIntegrations.connections.group("google")?.accounts.isEmpty == false)
    }
}
