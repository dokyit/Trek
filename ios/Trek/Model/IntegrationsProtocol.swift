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

    private enum CodingKeys: String, CodingKey { case bots, platforms, roles, agents, pals }

    init(bots: [BotRow] = [], platforms: [BotPlatform] = [], roles: [BotRole] = [], agents: [BotAgent] = [], pals: [String] = []) {
        (self.bots, self.platforms, self.roles, self.agents, self.pals) = (bots, platforms, roles, agents, pals)
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        bots = (try c.decodeIfPresent(Lossy<BotRow>.self, forKey: .bots))?.elements ?? []
        platforms = (try c.decodeIfPresent(Lossy<BotPlatform>.self, forKey: .platforms))?.elements ?? []
        roles = (try c.decodeIfPresent(Lossy<BotRole>.self, forKey: .roles))?.elements ?? []
        agents = (try c.decodeIfPresent(Lossy<BotAgent>.self, forKey: .agents))?.elements ?? []
        pals = try c.decodeIfPresent([String].self, forKey: .pals) ?? []
    }

    func platform(_ key: String) -> BotPlatform? { platforms.first { $0.key == key } }
    func pal(_ n: Int) -> String? { pals.indices.contains(n - 1) ? pals[n - 1] : nil }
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

    var json: [String: Any] {
        switch self {
        case .pause(let id): ["action": "pause", "bot_id": id]
        case .resume(let id): ["action": "resume", "bot_id": id]
        case .remove(let id): ["action": "remove", "bot_id": id]
        case .takeOver(let id): ["action": "take_over", "bot_id": id]
        case .setKey(let id, let secret): ["action": "set_key", "bot_id": id, "secret": secret]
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

    var json: [String: Any] {
        var o: [String: Any] = ["role_key": roleKey, "name": name, "role": role, "instructions": instructions,
                                "schedule": schedule, "routine": routine]
        if let agent { o["agent"] = agent }
        if let pal { o["pal"] = pal }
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
    var id: String { name }
}

nonisolated struct ConnectionsList: Decodable, Hashable {
    var servers: [ConnectionRow] = []

    private enum CodingKeys: String, CodingKey { case servers }
    init(servers: [ConnectionRow] = []) { self.servers = servers }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        servers = (try c.decodeIfPresent(Lossy<ConnectionRow>.self, forKey: .servers))?.elements ?? []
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

    var json: [String: Any] {
        switch self {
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

    /// It carries something secret the user typed: never held for later, never logged.
    var carriesSecret: Bool {
        switch self {
        case .botCheck(_, let secret, _, _): secret != nil
        case .botAction(.setKey): true
        case .connectionAction(.add), .connectionAction(.setClient), .connectionAction(.setValues): true
        default: false
        }
    }
}
