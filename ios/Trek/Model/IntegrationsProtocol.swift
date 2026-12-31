import Foundation

// Bots and Connections, as the Mac's sidebar › Bots and Settings › Connections have them
// (`crates/trek-remote/src/protocol/integrations.rs`; features `bots` and `connections`). A Mac
// that doesn't list a feature doesn't get its section shown.
//
// What's typed here for a key, a token or a client's secret goes to the Mac in the request and
// is kept in its keychain only: nothing on this phone stores it (no UserDefaults, no file, no
// log), and the field is cleared once it's sent.

// MARK: Bots

nonisolated enum BotState: String, LenientEnum {
    case connected, working, paused, error
    case needsYou = "needs_you"
    case needsKey = "needs_key"
    case signedOut = "signed_out"
    case unknown
    static var fallback: BotState { .unknown }
}

nonisolated struct BotRow: Decodable, Hashable, Identifiable {
    var id: String
    var name: String
    var platform: String
    var detail: String?
    var state: BotState
    var words: String
    var on: Bool
    var canPause: Bool?
    var canTakeOver: Bool?
    var busy: Bool?
    var avatar: String?
    /// Verified on the computer; rendered verbatim, never as Markdown or a link.
    var answer: String?

    // What a computer with `bot_chats` adds (BotChatsProtocol.swift). Each may be missing, and one
    // in a shape this app doesn't know reads as missing: the bot is still listed.
    /// The newest thing said. None: nothing was said yet.
    var last: BotLast? = nil
    /// How many things are new.
    var unread = 0
    /// One of Trek's own: the thread its chat opens on, as the computer names it (`HostLink.qualified`
    /// makes it this app's). None: nothing was said yet, or it lives on another platform.
    var threadId: String? = nil
    /// The thread that needs the user or is at work, when it's another one than `threadId`.
    var aboutThreadId: String? = nil
    /// Trek's character. None: it has a picture of its own (`icon` with `bot`).
    var look: BotLook? = nil
    var lead = false
    /// In words, to follow "Runs".
    var schedule: String? = nil
    /// Milliseconds since 1970. None while paused.
    var nextRun: Int64? = nil
    /// At work: the step it's at. Needs the user: what it asks for.
    var doing: String? = nil
    /// When the work it's at began, or when it began to need the user.
    var since: Int64? = nil
}

nonisolated extension BotRow {
    private enum CodingKeys: String, CodingKey {
        case id, name, platform, detail, state, words, on, canPause, canTakeOver, busy, avatar, answer
        case last, unread, threadId, aboutThreadId, look, lead, schedule, nextRun, doing, since
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.init(id: try c.decode(String.self, forKey: .id),
                  name: try c.decode(String.self, forKey: .name),
                  platform: try c.decode(String.self, forKey: .platform),
                  detail: try c.decodeIfPresent(String.self, forKey: .detail),
                  state: try c.decode(BotState.self, forKey: .state),
                  words: try c.decode(String.self, forKey: .words),
                  on: try c.decode(Bool.self, forKey: .on),
                  canPause: try c.decodeIfPresent(Bool.self, forKey: .canPause),
                  canTakeOver: try c.decodeIfPresent(Bool.self, forKey: .canTakeOver),
                  busy: try c.decodeIfPresent(Bool.self, forKey: .busy),
                  avatar: try c.decodeIfPresent(String.self, forKey: .avatar),
                  answer: try c.decodeIfPresent(String.self, forKey: .answer))
        func known<T: Decodable>(_ type: T.Type, _ key: CodingKeys) -> T? {
            (try? c.decodeIfPresent(type, forKey: key)) ?? nil
        }
        last = known(BotLast.self, .last)
        unread = max(0, known(Int.self, .unread) ?? 0)
        threadId = known(String.self, .threadId)
        aboutThreadId = known(String.self, .aboutThreadId)
        look = known(BotLook.self, .look)
        lead = known(Bool.self, .lead) ?? false
        schedule = known(String.self, .schedule)
        nextRun = known(Int64.self, .nextRun)
        doing = known(String.self, .doing)
        since = known(Int64.self, .since)
    }
}

nonisolated struct BotPlatform: Decodable, Hashable, Identifiable {
    var key: String
    var name: String
    var blurb: String
    var credential: String?
    var credentialPage: String?
    var credentialOptional: Bool?
    var endpoint: String?
    var signsIn: Bool?
    var picksModel: Bool?
    var remoteId: String?
    var namesBot: Bool?
    var id: String { key }
    var isTrek: Bool { key == "trek" }
}

nonisolated struct BotRole: Decodable, Hashable, Identifiable {
    var key: String
    var title: String
    var blurb: String
    var name: String
    var pal: Int
    var instructions: String?
    var id: String { key }
    /// A Study partner's instructions, schedule and folder are made on the Mac.
    var isStudyPartner: Bool { key == "study" }
}

nonisolated struct BotAgent: Decodable, Hashable, Identifiable {
    var key: String
    var name: String
    var id: String { key }
}

/// The reply to `bots`, `bot_action`, `bot_add` and `bot_hire`.
nonisolated struct BotsList: Decodable, Hashable {
    var bots: [BotRow] = []
    var platforms: [BotPlatform] = []
    var roles: [BotRole] = []
    var agents: [BotAgent] = []
    /// A character's hash, by number from 1.
    var pals: [String] = []
    /// Muse, once it's been added on a Mac that says so.
    var muse: MuseRow?

    private enum CodingKeys: String, CodingKey { case bots, platforms, roles, agents, pals, muse }

    init(bots: [BotRow] = [], platforms: [BotPlatform] = [], roles: [BotRole] = [], agents: [BotAgent] = [], pals: [String] = [],
         muse: MuseRow? = nil) {
        (self.bots, self.platforms, self.roles, self.agents, self.pals, self.muse) = (bots, platforms, roles, agents, pals, muse)
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        bots = (try c.decodeIfPresent(Lossy<BotRow>.self, forKey: .bots))?.elements ?? []
        platforms = (try c.decodeIfPresent(Lossy<BotPlatform>.self, forKey: .platforms))?.elements ?? []
        roles = (try c.decodeIfPresent(Lossy<BotRole>.self, forKey: .roles))?.elements ?? []
        agents = (try c.decodeIfPresent(Lossy<BotAgent>.self, forKey: .agents))?.elements ?? []
        pals = try c.decodeIfPresent([String].self, forKey: .pals) ?? []
        // Muse in a shape this app doesn't know doesn't lose the bots.
        muse = (try? c.decodeIfPresent(MuseRow.self, forKey: .muse)) ?? nil
    }

    func platform(_ key: String) -> BotPlatform? { platforms.first { $0.key == key } }
    func pal(_ n: Int) -> String? { pals.indices.contains(n - 1) ? pals[n - 1] : nil }
}

/// Whether Muse can use Trek on the Mac now.
nonisolated enum MuseState: String, LenientEnum {
    case off, connecting, connected
    /// On, and the Mac can't reach its Worker or isn't let in.
    case cantReach = "cant_reach"
    case unknown
    static var fallback: MuseState { .unknown }
}

/// Muse (Meta's assistant), and what it may do in Trek on the Mac. The Mac sends no address or key
/// of its.
nonisolated struct MuseRow: Decodable, Hashable {
    var id: String
    var name: String
    var avatar: String?
    var state: MuseState
    var words: String
    /// What it may do, in the Mac's words. None while it's off.
    var may: String?
    var projects: [MuseProject]
    /// Newest first.
    var activity: [MuseNote]

    private enum CodingKeys: String, CodingKey { case id, name, avatar, state, words, may, projects, activity }

    init(id: String, name: String, avatar: String? = nil, state: MuseState, words: String, may: String? = nil,
         projects: [MuseProject] = [], activity: [MuseNote] = []) {
        (self.id, self.name, self.avatar, self.state, self.words) = (id, name, avatar, state, words)
        (self.may, self.projects, self.activity) = (may, projects, activity)
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decode(String.self, forKey: .name)
        avatar = try c.decodeIfPresent(String.self, forKey: .avatar)
        state = try c.decode(MuseState.self, forKey: .state)
        words = try c.decode(String.self, forKey: .words)
        may = try c.decodeIfPresent(String.self, forKey: .may)
        projects = (try c.decodeIfPresent(Lossy<MuseProject>.self, forKey: .projects))?.elements ?? []
        activity = (try c.decodeIfPresent(Lossy<MuseNote>.self, forKey: .activity))?.elements ?? []
    }

    /// Muse's chat. The Muse app claims this address and not the bare muse.ai (Meta's
    /// apple-app-site-association: `/chat`), so iOS opens the app where it's installed; in a
    /// browser it leads to muse.ai.
    static let page = URL(string: "https://muse.ai/chat")!

    /// What it may do here.
    var mayHere: String { state == .off ? "Nothing in Trek" : may ?? words }

    /// Where the rest is done: a phone only turns it off.
    func changedOn(_ machine: String) -> String {
        state == .off ? "Turn it on in Trek on \(machine)." : "To let it do more, use Trek on \(machine)."
    }
}

nonisolated struct MuseProject: Decodable, Hashable {
    var name: String
}

nonisolated struct MuseNote: Decodable, Hashable {
    /// Milliseconds since 1970.
    var at: Int64
    var text: String
    /// Refused, or it went wrong.
    var failed: Bool?
}

nonisolated struct BotRemote: Decodable, Hashable, Identifiable {
    var id: String
    var name: String
    var detail: String?
    var added: Bool?
}

nonisolated struct BotAccount: Decodable, Hashable {
    var name: String
    var bots: [BotRemote]?
    var note: String?
    var models: [String]?
}

/// The reply to `bot_check`: MausBot's code while Allow waits, the account, or why it failed.
nonisolated struct BotCheckReply: Decodable, Hashable {
    var checkId: String
    var code: String?
    var account: BotAccount?
    var error: String?
}

nonisolated enum BotAction: Hashable {
    case pause(String), resume(String), remove(String), takeOver(String)
    /// Its credential again, kept in the Mac's keychain.
    case setKey(String, secret: String)
    /// Muse can't use Trek any more, from now.
    case turnOff(String)

    var json: [String: Any] {
        switch self {
        case .pause(let id): ["action": "pause", "bot_id": id]
        case .resume(let id): ["action": "resume", "bot_id": id]
        case .remove(let id): ["action": "remove", "bot_id": id]
        case .takeOver(let id): ["action": "take_over", "bot_id": id]
        case .setKey(let id, let secret): ["action": "set_key", "bot_id": id, "secret": secret]
        case .turnOff(let id): ["action": "turn_off", "bot_id": id]
        }
    }
}

/// One of Trek's own bots, as New bot makes it.
nonisolated struct BotHire: Hashable {
    var roleKey = ""
    var name = ""
    var role = ""
    var instructions = ""
    var agent: String? = nil
    var schedule = ""
    var routine = ""
    var pal: Int? = nil
    /// The user chose `pal`: it's that one, though another bot has it too.
    var picked = false
    /// What its kind has to be given (`bot_setup`): the project it works in, the keys of the
    /// switches left on, and whose emails or what about start it.
    var projectId: String? = nil
    var gives: [String] = []
    var people = ""
    var about = ""

    var json: [String: Any] {
        var o: [String: Any] = ["role_key": roleKey, "name": name, "role": role, "instructions": instructions,
                                "schedule": schedule, "routine": routine]
        if let agent { o["agent"] = agent }
        if let pal { o["pal"] = pal }
        if picked { o["picked"] = true }
        if let projectId { o["project_id"] = projectId }
        if !gives.isEmpty { o["gives"] = gives }
        if !people.isEmpty { o["people"] = people }
        if !about.isEmpty { o["about"] = about }
        return o
    }
}

// MARK: Connections

nonisolated enum ServerState: String, LenientEnum {
    case connected, off, checking, error
    case signingIn = "signing_in"
    case needsSignIn = "needs_sign_in"
    case needsKey = "needs_key"
    case unknown
    static var fallback: ServerState { .unknown }
}

/// What a server's row offers next: `sign_in`, `cancel`, `sign_out`, `add_key` (with `from`) or
/// `none`.
nonisolated struct ConnectionStep: Decodable, Hashable {
    var kind: String
    var from: String?
}

nonisolated struct SignInStep: Decodable, Hashable {
    var url: String
    /// A code to enter at `url`; none: the Mac's browser has the sign-in.
    var code: String?
}

nonisolated struct ConnectionRow: Decodable, Hashable, Identifiable {
    var name: String
    var entry: String?
    var title: String
    var summary: String?
    var remote: Bool?
    var on: Bool
    var state: ServerState
    var words: String
    var detail: String?
    var next: ConnectionStep
    var signIn: SignInStep?
    var logo: String?
    /// The group another account of it is added to, for one that takes several.
    var another: String?
    var id: String { name }
}

/// One app of an account (Gmail, Drive) and whether it's on.
nonisolated struct ConnectionApp: Decodable, Hashable, Identifiable {
    var entry: String
    var title: String
    var logo: String?
    var on: Bool
    var words: String?
    /// The sign-in came back without it: switched on, it's asked for again.
    var refused: Bool?
    var id: String { entry }
}

/// One account of a group, with its apps.
nonisolated struct ConnectionAccount: Decodable, Hashable, Identifiable {
    /// What its actions name it by.
    var name: String
    /// Its address, or what it has while the Mac doesn't know that.
    var title: String
    var on: Bool
    var state: ServerState
    /// What it needs or what went wrong; none while all's well.
    var words: String?
    var next: ConnectionStep
    /// What its sign-in is cancelled by, while one is under way.
    var key: String?
    var signIn: SignInStep?
    /// As `ConnectionAdding.otherClient`, with `key`.
    var otherClient: String?
    var apps: [ConnectionApp]?
    /// The servers shown here instead of by themselves.
    var connections: [String]?
    var id: String { name }
}

/// A sign-in to another account, on its way.
nonisolated struct ConnectionAdding: Decodable, Hashable, Identifiable {
    var key: String
    var words: String
    var failed: Bool?
    var signIn: SignInStep?
    /// What to call starting it over as the other client, the Mac's words: Google's page may let
    /// only one of Trek's and the user's own in, and never comes back to say so.
    var otherClient: String?
    var id: String { key }
}

/// Connections that belong together, by account: Google's apps, or an app with two accounts.
nonisolated struct ConnectionGroup: Decodable, Hashable, Identifiable {
    var id: String
    var name: String
    var logo: String?
    var accounts: [ConnectionAccount] = []
    var adding: [ConnectionAdding] = []
    /// The Mac is finding out whose some of them are.
    var finding = false
    /// Another account can be signed in to now.
    var canAdd = false

    private enum CodingKeys: String, CodingKey { case id, name, logo, accounts, adding, finding, canAdd }
    init(id: String, name: String, logo: String? = nil, accounts: [ConnectionAccount] = [],
         adding: [ConnectionAdding] = [], finding: Bool = false, canAdd: Bool = true) {
        (self.id, self.name, self.logo, self.accounts) = (id, name, logo, accounts)
        (self.adding, self.finding, self.canAdd) = (adding, finding, canAdd)
    }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decode(String.self, forKey: .name)
        logo = try c.decodeIfPresent(String.self, forKey: .logo)
        accounts = (try c.decodeIfPresent(Lossy<ConnectionAccount>.self, forKey: .accounts))?.elements ?? []
        adding = (try c.decodeIfPresent(Lossy<ConnectionAdding>.self, forKey: .adding))?.elements ?? []
        finding = try c.decodeIfPresent(Bool.self, forKey: .finding) ?? false
        canAdd = try c.decodeIfPresent(Bool.self, forKey: .canAdd) ?? false
    }
}

nonisolated struct ConnectionsList: Decodable, Hashable {
    /// Every server, those of `groups` among them.
    var servers: [ConnectionRow] = []
    /// Those that belong together; none from a Mac that doesn't know of groups.
    var groups: [ConnectionGroup] = []

    private enum CodingKeys: String, CodingKey { case servers, groups }
    init(servers: [ConnectionRow] = [], groups: [ConnectionGroup] = []) {
        (self.servers, self.groups) = (servers, groups)
    }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        servers = (try c.decodeIfPresent(Lossy<ConnectionRow>.self, forKey: .servers))?.elements ?? []
        groups = (try c.decodeIfPresent(Lossy<ConnectionGroup>.self, forKey: .groups))?.elements ?? []
    }

    /// The servers shown by themselves: those in no group.
    var single: [ConnectionRow] {
        let grouped = Set(groups.flatMap(\.accounts).flatMap { $0.connections ?? [] })
        return servers.filter { !grouped.contains($0.name) }
    }

    func group(_ id: String?) -> ConnectionGroup? { groups.first { $0.id == id } }

    /// The account with connection `name`. An account goes by its first connection, which a new
    /// sign-in can change, so it's found by any it has.
    func account(_ name: String) -> ConnectionAccount? {
        groups.flatMap(\.accounts).first { $0.name == name || $0.connections?.contains(name) == true }
    }

    /// Something is under way on the Mac: the page asks again shortly.
    var moving: Bool {
        servers.contains { $0.state.moving } || groups.contains { g in
            g.finding || g.accounts.contains { $0.state.moving } || g.adding.contains { $0.failed != true }
        }
    }
}

/// How a listed server lets a client in (`kind`: sign_in, open, token, own_client, device_code,
/// cli), with what that kind carries.
nonisolated struct CatalogAccess: Decodable, Hashable {
    var kind: String
    var from: String?
    var vendor: String?
    var vendorName: String?
    var console: String?
    var steps: [String]?
    var otherwise: String?
    var hasClient: Bool?
    var login: String?

    var needsClient: Bool { kind == "own_client" && hasClient != true }
}

nonisolated struct CatalogAsk: Decodable, Hashable {
    var label: String
    var hint: String?
    var secret: Bool?
    var optional: Bool?
}

nonisolated struct CatalogEntry: Decodable, Hashable, Identifiable {
    var id: String
    var name: String
    var about: String
    var category: String
    var url: String
    var note: String?
    var docs: String
    var access: CatalogAccess
    var asks: [CatalogAsk]?
    var added: Bool?
    var runtime: String?
    var logo: String?
    /// The group whose accounts have it, with one sign-in for all of the group's apps.
    var group: String?
}

nonisolated struct CatalogCategory: Decodable, Hashable, Identifiable {
    var key: String
    var name: String
    var id: String { key }
}

nonisolated struct ConnectionCatalog: Decodable, Hashable {
    var categories: [CatalogCategory] = []
    var entries: [CatalogEntry] = []
    var featured: [String] = []

    private enum CodingKeys: String, CodingKey { case categories, entries, featured }
    init(categories: [CatalogCategory] = [], entries: [CatalogEntry] = [], featured: [String] = []) {
        (self.categories, self.entries, self.featured) = (categories, entries, featured)
    }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        categories = (try c.decodeIfPresent(Lossy<CatalogCategory>.self, forKey: .categories))?.elements ?? []
        entries = (try c.decodeIfPresent(Lossy<CatalogEntry>.self, forKey: .entries))?.elements ?? []
        featured = try c.decodeIfPresent([String].self, forKey: .featured) ?? []
    }

    func entry(_ id: String?) -> CatalogEntry? { id.flatMap { id in entries.first { $0.id == id } } }
    func category(_ key: String) -> CatalogCategory? { categories.first { $0.key == key } }

    /// The entries `query` asks for, as the Mac's search finds them: every word of it in the
    /// name, id, line, category, address or note, whatever the case; those whose name starts with
    /// it first. Within `category` when one is picked.
    func search(_ query: String, in category: String? = nil) -> [CatalogEntry] {
        let q = query.trimmingCharacters(in: .whitespaces).lowercased()
        let words = q.split(whereSeparator: \.isWhitespace).map(String.init)
        let found = entries.filter { e in
            if let category, e.category != category { return false }
            guard !words.isEmpty else { return true }
            let all = [e.name, e.id, e.about, self.category(e.category)?.name ?? "", e.url, e.note ?? ""]
                .joined(separator: " ").lowercased()
            return words.allSatisfy { all.contains($0) }
        }
        guard !q.isEmpty else { return found }
        // A stable sort: those whose name starts with it first, the list's order kept.
        let starts = found.filter { $0.name.lowercased().hasPrefix(q) }
        let rest = found.filter { !$0.name.lowercased().hasPrefix(q) }
        return starts + rest
    }
}

nonisolated enum ConnectionAction: Hashable {
    /// Add a listed server with what it asks for, in order.
    case add(entryId: String, values: [String])
    case remove(String)
    case setOn(String, Bool)
    case signIn(String)
    case cancelSignIn(String)
    case signOut(String)
    case check(String)
    case setClient(vendor: String, entryId: String, clientId: String, clientSecret: String)
    case setValues(String, values: [String])
    /// Sign in to another account of a group, for some of its apps (none named: all).
    case addAccount(group: String, apps: [String])
    case retryAccount(key: String)
    case otherClient(key: String)
    case cancelAccount(key: String)
    case accountOn(String, Bool)
    case appOn(String, entryId: String, Bool)
    case accountSignIn(String)
    case checkAccount(String)
    case removeAccount(String)

    var json: [String: Any] {
        switch self {
        case .addAccount(let group, let apps): ["action": "add_account", "group": group, "apps": apps]
        case .retryAccount(let key): ["action": "retry_account", "key": key]
        case .otherClient(let key): ["action": "other_client", "key": key]
        case .cancelAccount(let key): ["action": "cancel_account", "key": key]
        case .accountOn(let name, let on): ["action": "account_on", "name": name, "on": on]
        case .appOn(let name, let entry, let on): ["action": "app_on", "name": name, "entry_id": entry, "on": on]
        case .accountSignIn(let name): ["action": "account_sign_in", "name": name]
        case .checkAccount(let name): ["action": "check_account", "name": name]
        case .removeAccount(let name): ["action": "remove_account", "name": name]
        case .add(let entry, let values): ["action": "add", "entry_id": entry, "values": values]
        case .remove(let name): ["action": "remove", "name": name]
        case .setOn(let name, let on): ["action": "set_on", "name": name, "on": on]
        case .signIn(let name): ["action": "sign_in", "name": name]
        case .cancelSignIn(let name): ["action": "cancel_sign_in", "name": name]
        case .signOut(let name): ["action": "sign_out", "name": name]
        case .check(let name): ["action": "check", "name": name]
        case .setClient(let vendor, let entry, let id, let secret):
            ["action": "set_client", "vendor": vendor, "entry_id": entry, "client_id": id, "client_secret": secret]
        case .setValues(let name, let values): ["action": "set_values", "name": name, "values": values]
        }
    }
}

// MARK: Phone → Mac

nonisolated extension ClientMessage {
    /// The JSON of the requests above (`json(id:)` hands them here).
    var integrationsJSON: [String: Any] {
        switch self {
        case .bots:
            return ["type": "bots"]
        case .botAction(let action):
            return action.json.merging(["type": "bot_action"]) { $1 }
        case .botCheck(let platform, let secret, let endpoint, let checkId):
            var o: [String: Any] = ["type": "bot_check", "platform": platform ?? ""]
            if let secret { o["secret"] = secret }
            if let endpoint, !endpoint.isEmpty { o["endpoint"] = endpoint }
            if let checkId { o["check_id"] = checkId }
            return o
        case .botAdd(let checkId, let remoteIds, let name, let model, let remoteId):
            var o: [String: Any] = ["type": "bot_add", "check_id": checkId, "remote_ids": remoteIds, "name": name]
            if let model, !model.isEmpty { o["model"] = model }
            if let remoteId, !remoteId.isEmpty { o["remote_id"] = remoteId }
            return o
        case .botHire(let hire):
            return hire.json.merging(["type": "bot_hire"]) { $1 }
        case .connections:
            return ["type": "connections"]
        case .connectionCatalog:
            return ["type": "connection_catalog"]
        case .connectionAction(let action):
            return action.json.merging(["type": "connection_action"]) { $1 }
        case .phoneSignIn(let step):
            return step.json.merging(["type": "phone_sign_in"]) { $1 }
        case .integrationIcon(let integration, let bot, let pal):
            var o: [String: Any] = ["type": "icon"]
            if let integration { o["integration"] = integration }
            if let bot { o["bot"] = bot }
            if let pal { o["pal"] = pal }
            return o
        default:
            return [:]
        }
    }

    /// It carries something secret (what the user typed, a sign-in's answer) or asks for it: never
    /// held for later, never logged.
    var carriesSecret: Bool {
        switch self {
        case .botCheck(_, let secret, _, _): secret != nil
        case .botAction(.setKey): true
        case .connectionAction(.add), .connectionAction(.setClient), .connectionAction(.setValues): true
        case .phoneSignIn(let step): step.carriesSecret
        case .answer(_, _, .secret(let value)): value != nil
        // The tickets of the phone's other computers (Wake.swift).
        case .wakePeers: true
        default: false
        }
    }
}
