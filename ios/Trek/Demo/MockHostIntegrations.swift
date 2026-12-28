import Foundation

/// The demo Mac's Bots and Connections: a few of each in every state, the catalog's familiar
/// entries, and answers to adding, signing in and removing, as a real Mac gives them. Nothing typed
/// for a key is kept: the demo only checks that something was typed.
extension MockHost {
    func takeIntegrations(_ message: ClientMessage, id: String?) {
        typealias D = DemoIntegrations
        switch message {
        case .bots:
            deliver(.bots(re: id, botsNow()), after: 0.25)
        case .botAction(let action):
            switch action {
            case .pause(let b): D.setBot(b) { $0.on = false; $0.state = .paused; $0.words = "Paused" }
            case .resume(let b): D.setBot(b) { $0.on = true; $0.state = .connected; $0.words = "Connected" }
            case .remove(let b): D.bots.removeAll { $0.id == b }
            case .takeOver(let b): D.setBot(b) { $0.state = .connected; $0.words = "Connected" }
            case .setKey(let b, let secret):
                guard !secret.trimmingCharacters(in: .whitespaces).isEmpty else {
                    return deliver(.error(re: id, code: .badRequest, message: "Type its key first"))
                }
                D.setBot(b) { $0.state = .connected; $0.words = "Connected"; $0.detail = nil }
            case .turnOff:
                D.muse = MuseRow(id: D.muse.id, name: D.muse.name, state: .off, words: "Off", activity: D.muse.activity)
            }
            deliver(.bots(re: id, D.botsList), after: 0.3)
        case .botCheck(let platform, let secret, _, let checkId):
            if let checkId, platform?.isEmpty != false {
                // MausBot's Allow: pressed on the second ask.
                D.allowAsks += 1
                let account = D.allowAsks >= 2 ? BotAccount(name: "MausBot on this Mac", bots: [BotRemote(id: "maus-main", name: "MausBot", detail: "Local")]) : nil
                return deliver(.botCheck(re: id, BotCheckReply(checkId: checkId, code: account == nil ? "4821" : nil, account: account)), after: 0.3)
            }
            let check = "demo-check-\(D.nextId())"
            switch platform {
            case "mausbot":
                D.allowAsks = 0
                deliver(.botCheck(re: id, BotCheckReply(checkId: check, code: "4821")), after: 0.6)
            case "telegram":
                guard secret?.contains(":") == true else {
                    return deliver(.botCheck(re: id, BotCheckReply(checkId: check, error: "Telegram didn't know that token. Copy it again from BotFather.")), after: 0.8)
                }
                deliver(.botCheck(re: id, BotCheckReply(checkId: check, account: BotAccount(
                    name: "@trek_demo_bot", bots: [BotRemote(id: "tg-1", name: "Trek demo bot", detail: "@trek_demo_bot")]))), after: 0.8)
            default:
                guard secret?.trimmingCharacters(in: .whitespaces).isEmpty == false else {
                    return deliver(.botCheck(re: id, BotCheckReply(checkId: check, error: "Type its key first.")), after: 0.3)
                }
                deliver(.botCheck(re: id, BotCheckReply(checkId: check, account: BotAccount(
                    name: "Your account", bots: [], note: nil, models: ["claude-sonnet-5-5", "claude-opus-5-5"]))), after: 0.8)
            }
        case .botAdd(_, let remoteIds, let name, _, _):
            let added = remoteIds.isEmpty ? [name] : remoteIds.map { $0 == "maus-main" ? "MausBot" : $0 == "tg-1" ? "Trek demo bot" : $0 }
            for n in added {
                let platform = remoteIds.first == "maus-main" ? "mausbot" : remoteIds.first == "tg-1" ? "telegram" : "api"
                D.bots.append(BotRow(id: "bot-\(D.nextId())", name: n, platform: platform, state: .connected, words: "Connected", on: true, canPause: true))
            }
            deliver(.bots(re: id, D.botsList), after: 0.4)
        case .botHire(let hire):
            if let no = DemoBotSetup.refuses(hire) {
                return deliver(.error(re: id, code: .badRequest, message: no), after: 0.3)
            }
            // Newest last, as a Mac lists them, with the character its picture number means.
            let cast = ["kitten", "bunny", "axolotl", "yeti", "frog", "bear", "dragon", "fox"]
            let pal = max(hire.pal ?? 1, 1)
            D.bots.append(BotRow(id: "bot-\(D.nextId())", name: hire.name, platform: "trek",
                                 detail: hire.role.isEmpty ? nil : hire.role, state: .connected,
                                 words: hire.schedule.isEmpty ? "Ready" : "Next run: \(hire.schedule)", on: true, canPause: true,
                                 look: BotLook(character: cast[(pal - 1) % cast.count], dressed: pal <= cast.count, mood: .idle),
                                 schedule: hire.schedule.isEmpty ? nil : hire.schedule))
            deliver(.bots(re: id, D.botsList), after: 0.5)
        case .connections:
            D.settle()
            deliver(.connections(re: id, D.connections), after: 0.25)
        case .connectionCatalog:
            deliver(.connectionCatalog(re: id, D.catalog), after: 0.3)
        case .connectionAction(let action):
            switch action {
            case .add(let entryId, let values):
                guard let e = D.catalog.entry(entryId) else {
                    return deliver(.error(re: id, code: .notFound, message: "That isn't in the catalog"))
                }
                guard !D.servers.contains(where: { $0.entry == entryId }) else {
                    return deliver(.error(re: id, code: .conflict, message: "\(e.name) is already added"))
                }
                let missing = (e.asks ?? []).indices.first { i in e.asks?[i].optional != true && (i >= values.count || values[i].isEmpty) }
                if let missing { return deliver(.error(re: id, code: .badRequest, message: "\(e.asks?[missing].label ?? "A value") is needed")) }
                D.servers.append(D.row(for: e))
            case .remove(let name):
                D.servers.removeAll { $0.name == name }
            case .setOn(let name, let on):
                D.setServer(name) { r in
                    r.on = on
                    if !on { r.state = .off; r.words = "Off" } else { r.state = .checking; r.words = "Checking…"; D.checkingSince[name] = .now }
                }
            case .signIn(let name):
                D.setServer(name) { r in
                    r.state = .signingIn
                    r.words = "Signing in…"
                    r.next = ConnectionStep(kind: "cancel")
                    r.signIn = r.entry == "microsoft-365"
                        ? SignInStep(url: "https://microsoft.com/devicelogin", code: "K7QF-2XMB")
                        : SignInStep(url: "https://accounts.google.com/", code: nil)
                    D.signingSince[name] = .now
                }
            case .cancelSignIn(let name):
                D.signingSince[name] = nil
                D.setServer(name) { r in r.state = .needsSignIn; r.words = "Sign in to use it"; r.signIn = nil; r.next = ConnectionStep(kind: "sign_in") }
            case .signOut(let name):
                D.setServer(name) { r in r.state = .needsSignIn; r.words = "Signed out"; r.next = ConnectionStep(kind: "sign_in") }
            case .check(let name):
                D.setServer(name) { r in r.state = .checking; r.words = "Checking…"; D.checkingSince[name] = .now }
            case .setClient(_, let entryId, _, _):
                D.hasClient = true
                if let e = D.catalog.entry(entryId), !D.servers.contains(where: { $0.entry == entryId }) {
                    var row = D.row(for: e)
                    row.state = .signingIn
                    row.words = "Signing in…"
                    row.next = ConnectionStep(kind: "cancel")
                    row.signIn = SignInStep(url: "https://accounts.google.com/", code: nil)
                    D.servers.append(row)
                    D.signingSince[row.name] = .now
                }
            case .setValues(let name, let values):
                guard values.contains(where: { !$0.isEmpty }) else {
                    return deliver(.error(re: id, code: .badRequest, message: "Type its key first"))
                }
                D.setServer(name) { r in r.state = .checking; r.words = "Checking…"; r.detail = nil; D.checkingSince[name] = .now }
            case .addAccount(_, let apps):
                let key = "google+\(D.nextId())"
                D.google.adding.append(ConnectionAdding(key: key, words: "Waiting for you in the browser",
                                                        signIn: SignInStep(url: "https://accounts.google.com/", code: nil)))
                D.adding[key] = (.now, apps)
            case .retryAccount(let key), .otherClient(let key):
                D.adding[key]?.since = .now
            case .cancelAccount(let key):
                D.adding[key] = nil
                D.google.adding.removeAll { $0.key == key }
                D.setAccount(key) { a in a.state = .connected; a.words = nil; a.signIn = nil; a.key = nil }
            case .accountOn(let name, let on):
                D.setAccount(name) { a in
                    a.on = on
                    a.state = on ? .connected : .off
                    a.apps = a.apps?.map { var app = $0; app.on = on; return app }
                }
            case .appOn(let name, let entry, let on):
                D.setAccount(name) { a in
                    a.apps = a.apps?.map { var app = $0; if app.entry == entry { app.on = on }; return app }
                    a.on = a.apps?.contains(where: \.on) ?? false
                }
            case .accountSignIn(let name):
                D.setAccount(name) { a in
                    a.state = .signingIn
                    a.words = "Waiting for you in the browser"
                    a.key = a.name
                    a.signIn = SignInStep(url: "https://accounts.google.com/", code: nil)
                    D.signingSince[a.name] = .now
                }
            case .checkAccount:
                break
            case .removeAccount(let name):
                D.google.accounts.removeAll { $0.name == name }
            }
            deliver(.connections(re: id, D.connections), after: 0.35)
        case .integrationIcon:
            deliver(.error(re: id, code: .notFound, message: "No icon for that"))
        default:
            break
        }
    }
}

/// What the demo Mac has set up.
enum DemoIntegrations {
    static var counter = 0
    static func nextId() -> Int { counter += 1; return counter }
    static var allowAsks = 0
    static var hasClient = false
    static var signingSince: [String: Date] = [:]
    static var checkingSince: [String: Date] = [:]

    /// `-TrekDemoBots none`, `one` or `many`: no bot, one bot, or two dozen, for a look at each.
    static let botsWord = UserDefaults.standard.string(forKey: "TrekDemoBots") ?? ""

    /// Oldest first, as a Mac sends them. Between them: every state, one with a picture of its own,
    /// one with a long name, chats on other platforms and threads of Trek's own.
    static var bots: [BotRow] = {
        let now = RemoteCard.nowMs()
        let (m, h): (Int64, Int64) = (60_000, 3_600_000)
        let monday = Calendar.current.nextDate(after: .now, matching: DateComponents(hour: 9, minute: 0, weekday: 2),
                                               matchingPolicy: .nextTime)
        let fern = BotRow(id: "bot-fern", name: "Fern", platform: "trek", detail: "Research", state: .working,
                          words: "Working", on: true, canPause: true,
                          last: BotLast(text: "I’ll read all three and line them up by seats, storage and price.", at: now - 4 * m),
                          threadId: "t-fern", look: BotLook(character: "frog", dressed: true, wears: "Glasses", mood: .working),
                          schedule: "Mondays at 09:00", nextRun: monday.map { Int64($0.timeIntervalSince1970 * 1000) },
                          doing: "Reading the third page", since: now - 4 * m)
        switch botsWord {
        case "none": return []
        case "one": return [fern]
        default: break
        }
        let all = [
            BotRow(id: "bot-lead", name: "Lead", platform: "trek", detail: "Plans the week", state: .connected,
                   words: "Next run: weekdays 08:30", on: true, canPause: true,
                   last: BotLast(text: "Three ran this morning. Hazel has a question for you, and Dawn’s brief is ready.", at: now - 70 * m),
                   look: BotLook(character: "bear", dressed: true, wears: "Glasses", mood: .idle), lead: true,
                   schedule: "weekdays at 08:30", nextRun: now + 14 * h),
            BotRow(id: "bot-moss", name: "Moss", platform: "trek", detail: "Tidies the Downloads folder", state: .paused,
                   words: "Paused", on: false, canPause: true,
                   last: BotLast(text: "Cleared 14 old downloads", at: now - 4 * 24 * h),
                   look: BotLook(character: "bunny", dressed: true, wears: "Bow", mood: .resting), schedule: "Fridays at 17:00"),
            BotRow(id: "bot-routine", name: "Dawn", platform: "grok-bot", detail: "Morning brief", state: .connected,
                   words: "Finished", on: true, answer: "Three things today. **This is plain text**, including <script> and https://example.com.",
                   last: BotLast(text: "Three things today. The printer’s invoice is due on Friday.", at: now - 71 * m), unread: 1,
                   look: BotLook(character: "axolotl", dressed: true, wears: "Headphones", mood: .idle)),
            BotRow(id: "bot-tg", name: "Trek on Telegram", platform: "telegram", detail: "@trek_home_bot", state: .working,
                   words: "Working", on: true, canPause: true,
                   last: BotLast(text: "Is the invoice out yet?", at: now - m, name: "Ana"), unread: 1,
                   look: BotLook(character: "yeti", dressed: true, wears: "Scarf", mood: .thinking), since: now - m),
            // No character of Trek's: it keeps its own picture.
            BotRow(id: "bot-manus", name: "Market notes", platform: "manus", state: .needsKey,
                   words: "Needs its key again", on: true, canPause: true),
            BotRow(id: "bot-hazel", name: "Hazel", platform: "trek", detail: "Watches the issue tracker", state: .needsYou,
                   words: "Needs you", on: true, canPause: true,
                   last: BotLast(text: DemoBotChats.hazelAsks, at: now - 5 * m), unread: 1, threadId: "t-hazel",
                   look: BotLook(character: "fox", dressed: true, wears: "Beanie", mood: .alert), schedule: "every day at 09:30", nextRun: now + 23 * h,
                   doing: DemoBotChats.hazelAsks, since: now - 5 * m),
            fern,
            BotRow(id: "bot-numbers", name: "The shop’s weekly numbers, with last year’s beside them", platform: "api",
                   detail: "numbers.example", state: .error, words: "Stopped: the address didn’t answer", on: true, canPause: true,
                   last: BotLast(text: "Week 50 is in: 412 orders, 6% over last year.", at: now - 8 * 24 * h),
                   look: BotLook(character: "dragon", dressed: true, wears: "Bow tie", mood: .sad)),
        ]
        guard botsWord == "many" else { return all }
        let names = ["Ivy", "Reed", "Sage", "Wren", "Olive", "Jasper", "Pearl", "Cedar", "Flint", "Maple", "Lark", "Heath",
                     "Juniper", "Birch", "Clover", "Robin"]
        let jobs = ["Sorts the receipts", "Reads the release notes", "Keeps the reading list", "Checks the calendar"]
        let said = ["Nothing new since Monday.", "Filed 9 receipts under December.", "Two meetings moved to Thursday.",
                    "The notes for version 3.2 are ready to read."]
        let cast = ["kitten", "bunny", "axolotl", "yeti", "frog", "bear", "dragon", "fox"]
        return all + names.enumerated().map { i, name in
            let paused = i % 5 == 4
            return BotRow(id: "bot-more-\(i)", name: name, platform: "trek", detail: jobs[i % jobs.count],
                          state: paused ? .paused : .connected, words: paused ? "Paused" : "Finished", on: !paused, canPause: true,
                          last: BotLast(text: said[i % said.count], at: now - Int64(i + 2) * 7 * h),
                          look: BotLook(character: cast[i % cast.count], dressed: i % 3 == 0, mood: paused ? .resting : .idle))
        }
    }()

    static var botsList: BotsList {
        BotsList(bots: bots, platforms: platforms, roles: roles,
                 agents: [BotAgent(key: "claude", name: "Claude Code"), BotAgent(key: "codex", name: "Codex")],
                 muse: ["none", "one"].contains(botsWord) ? nil : muse)
    }

    static var muse = MuseRow(
        id: "bot-muse", name: "Muse", state: .connected, words: "Connected", may: "Ask me first",
        projects: [MuseProject(name: "trek"), MuseProject(name: "website")],
        activity: [
            MuseNote(at: RemoteCard.nowMs() - 4 * 60_000, text: "List what needs you: allowed"),
            MuseNote(at: RemoteCard.nowMs() - 3 * 3_600_000, text: "Start a thread “Fix the footer links”: you allowed it"),
            MuseNote(at: RemoteCard.nowMs() - 26 * 3_600_000, text: "Start a thread “Rename the repo”: you said no"),
        ])

    static let platforms: [BotPlatform] = [
        BotPlatform(key: "grok-bot", name: "Grok Bot", blurb: "A routine with replies on."),
        BotPlatform(key: "trek", name: "Trek", blurb: "A bot of Trek's own, on the agents on this Mac."),
        BotPlatform(key: "telegram", name: "Telegram", blurb: "Message your agents from Telegram.", credential: "Bot token",
                    credentialPage: "https://t.me/BotFather"),
        BotPlatform(key: "mausbot", name: "MausBot", blurb: "The MausBot app on this Mac.", signsIn: true),
        BotPlatform(key: "manus", name: "Manus", blurb: "Your Manus agents.", credential: "API key", credentialPage: "https://manus.im"),
        BotPlatform(key: "api", name: "An API", blurb: "Any OpenAI-compatible API.", credential: "API key", credentialOptional: true,
                    endpoint: "Address", picksModel: true),
    ]

    static let roles: [BotRole] = [
        BotRole(key: "lead", title: "Lead", blurb: "Plans the work and hands it out", name: "Alder", pal: 6,
                instructions: "Keep a plan for the week and say each morning what's next."),
        BotRole(key: "writer", title: "Writer", blurb: "Drafts posts, notes and replies", name: "Linden", pal: 2,
                instructions: "Draft in my voice: short sentences, no jargon."),
        BotRole(key: "study", title: "Study partner", blurb: "Quizzes you and keeps your notes", name: "Laurel", pal: 3),
        BotRole(key: "own", title: "Your own", blurb: "Start from nothing", name: "", pal: 4),
    ]

    static func setBot(_ id: String, _ f: (inout BotRow) -> Void) {
        if let i = bots.firstIndex(where: { $0.id == id }) { f(&bots[i]) }
    }

    // MARK: Connections

    static var servers: [ConnectionRow] = [
        ConnectionRow(name: "github", entry: "github", title: "GitHub", summary: "Issues, pull requests and code",
                      remote: true, on: true, state: .connected, words: "Connected", next: ConnectionStep(kind: "sign_out")),
        ConnectionRow(name: "microsoft-365", entry: "microsoft-365", title: "Microsoft 365", summary: "Outlook, Teams, OneDrive",
                      remote: true, on: true, state: .needsSignIn, words: "Sign in to use it", next: ConnectionStep(kind: "sign_in")),
        ConnectionRow(name: "brave-search", entry: "brave-search", title: "Brave Search", summary: "Web search",
                      on: true, state: .needsKey, words: "Needs its key", next: ConnectionStep(kind: "add_key", from: "brave.com")),
        ConnectionRow(name: "notion", entry: "notion", title: "Notion", summary: "Pages and databases",
                      remote: true, on: false, state: .off, words: "Off", next: ConnectionStep(kind: "none")),
    ]

    /// The Google accounts, each with one sign-in for its apps.
    static var google = ConnectionGroup(id: "google", name: "Google", accounts: [
        account("gmail", "maya@example.com"),
        account("gmail-2", "maya@studio.example.com", without: ["googleslides"]),
    ])
    /// Sign-ins to another account, when each began and for which apps (none: all).
    static var adding: [String: (since: Date, apps: [String])] = [:]

    static var connections: ConnectionsList {
        ConnectionsList(servers: servers, groups: google.accounts.isEmpty && google.adding.isEmpty ? [] : [google])
    }

    static func account(_ name: String, _ address: String, without: Set<String> = []) -> ConnectionAccount {
        let apps = [("gmail", "Gmail"), ("googledrive", "Drive"), ("googledocs", "Docs"), ("googlesheets", "Sheets"),
                    ("googleslides", "Slides"), ("googlecalendar", "Calendar")]
        return ConnectionAccount(name: name, title: address, on: true, state: .connected, next: ConnectionStep(kind: "none"),
                                 apps: apps.map { ConnectionApp(entry: $0.0, title: $0.1, on: !without.contains($0.0)) },
                                 connections: [name])
    }

    static func setAccount(_ name: String, _ f: (inout ConnectionAccount) -> Void) {
        if let i = google.accounts.firstIndex(where: { $0.name == name }) { f(&google.accounts[i]) }
    }

    static func setServer(_ name: String, _ f: (inout ConnectionRow) -> Void) {
        if let i = servers.firstIndex(where: { $0.name == name }) { f(&servers[i]) }
    }

    /// Checks and sign-ins finish a few seconds after they start, as the Mac's do.
    static func settle() {
        for (name, since) in checkingSince where Date.now.timeIntervalSince(since) > 2 {
            checkingSince[name] = nil
            setServer(name) { r in r.state = .connected; r.words = "Connected"; r.next = ConnectionStep(kind: r.remote == true ? "sign_out" : "none") }
        }
        for (name, since) in signingSince where Date.now.timeIntervalSince(since) > 12 {
            signingSince[name] = nil
            setServer(name) { r in r.state = .connected; r.words = "Connected"; r.signIn = nil; r.next = ConnectionStep(kind: "sign_out") }
            setAccount(name) { a in a.state = .connected; a.words = nil; a.signIn = nil; a.key = nil }
        }
        for (key, it) in adding where Date.now.timeIntervalSince(it.since) > 12 {
            adding[key] = nil
            google.adding.removeAll { $0.key == key }
            let all: Set = ["gmail", "googledrive", "googledocs", "googlesheets", "googleslides", "googlecalendar"]
            let n = nextId()
            google.accounts.append(account("gmail-\(n + 2)", "maya.\(n)@example.com", without: it.apps.isEmpty ? [] : all.subtracting(it.apps)))
        }
    }

    static func row(for e: CatalogEntry) -> ConnectionRow {
        let signs = ["sign_in", "device_code", "own_client"].contains(e.access.kind)
        return ConnectionRow(name: e.id, entry: e.id, title: e.name, summary: e.about, remote: signs, on: true,
                             state: signs ? .needsSignIn : .connected, words: signs ? "Sign in to use it" : "Connected",
                             next: ConnectionStep(kind: signs ? "sign_in" : "none"))
    }

    static var catalog: ConnectionCatalog {
        let added = Set(servers.compactMap(\.entry))
        let entries = listed.map { e -> CatalogEntry in
            var e = e
            e.added = added.contains(e.id)
            if e.access.kind == "own_client" { e.access.hasClient = hasClient }
            return e
        }
        return ConnectionCatalog(categories: [
            CatalogCategory(key: "work", name: "Work"),
            CatalogCategory(key: "dev", name: "Developer"),
            CatalogCategory(key: "search", name: "Search and web"),
            CatalogCategory(key: "notes", name: "Notes and docs"),
        ], entries: entries, featured: ["google-workspace", "microsoft-365", "github", "notion"])
    }

    private static func entry(_ id: String, _ name: String, _ about: String, _ category: String, _ access: CatalogAccess,
                              asks: [CatalogAsk]? = nil) -> CatalogEntry {
        let page = pages[id] ?? "https://github.com/modelcontextprotocol/servers"
        return CatalogEntry(id: id, name: name, about: about, category: category, url: page, docs: page, access: access, asks: asks)
    }

    /// Each entry's real page, so "About" in the demo opens something (App Review taps it).
    private static let pages = [
        "google-workspace": "https://workspace.google.com/", "microsoft-365": "https://www.microsoft.com/microsoft-365",
        "slack": "https://slack.com/", "linear": "https://linear.app/", "github": "https://github.com/",
        "sentry": "https://sentry.io/", "supabase": "https://supabase.com/", "brave-search": "https://brave.com/search/api/",
        "fetch": "https://github.com/modelcontextprotocol/servers/tree/main/src/fetch", "notion": "https://www.notion.com/",
        "obsidian": "https://obsidian.md/",
    ]

    static let listed: [CatalogEntry] = [
        entry("google-workspace", "Google Workspace", "Gmail, Calendar, Drive and Docs", "work",
              CatalogAccess(kind: "own_client", vendor: "google", vendorName: "Google", console: "https://console.cloud.google.com/apis/credentials",
                            steps: ["Make an OAuth client of type Desktop app.", "Copy its client ID and secret here."],
                            otherwise: "Every Google connection uses the same client.")),
        entry("microsoft-365", "Microsoft 365", "Outlook, Teams, OneDrive", "work", CatalogAccess(kind: "device_code")),
        entry("slack", "Slack", "Channels and messages", "work", CatalogAccess(kind: "sign_in")),
        entry("linear", "Linear", "Issues and projects", "work", CatalogAccess(kind: "sign_in")),
        entry("github", "GitHub", "Issues, pull requests and code", "dev", CatalogAccess(kind: "sign_in")),
        entry("sentry", "Sentry", "Errors and releases", "dev", CatalogAccess(kind: "sign_in")),
        entry("supabase", "Supabase", "Databases and auth", "dev", CatalogAccess(kind: "token", from: "supabase.com"),
              asks: [CatalogAsk(label: "Access token", hint: "From Account › Access Tokens", secret: true)]),
        entry("brave-search", "Brave Search", "Web search", "search", CatalogAccess(kind: "token", from: "brave.com"),
              asks: [CatalogAsk(label: "API key", hint: "From api-dashboard.search.brave.com", secret: true)]),
        entry("fetch", "Fetch", "Reads web pages for the agents", "search", CatalogAccess(kind: "open")),
        entry("notion", "Notion", "Pages and databases", "notes", CatalogAccess(kind: "sign_in")),
        entry("obsidian", "Obsidian", "Your vault's notes", "notes", CatalogAccess(kind: "open"),
              asks: [CatalogAsk(label: "Vault folder", hint: "~/Documents/Vault")]),
    ]
}
