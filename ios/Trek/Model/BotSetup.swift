import Foundation

// A bot set up from here as on the computer (feature `bot_setup`, docs/MOBILE.md "Setting up a
// bot"): every kind New bot offers there with what it has to be given, and a change to one of
// Trek's own. What a bot may do is only read: its level, its connections and its rules are
// changed on the computer.

/// What a kind has to be given before it can work.
nonisolated enum BotNeeds: String, LenientEnum {
    /// One of the user's mailboxes, and whose emails or what about start it.
    case mail
    /// The CV, the job search, the GitHub profile: its `gives`.
    case career
    /// A project that is a repository.
    case project
    /// Something this app doesn't know: that kind is made on the computer.
    case unknown
    static var fallback: BotNeeds { .unknown }
}

/// Something a new bot can be given, by a switch.
nonisolated struct BotGive: Decodable, Hashable, Identifiable {
    var key: String
    var title: String
    var note: String?
    /// Its switch starts on.
    var on: Bool?
    var id: String { key }
}

/// A kind of bot, as New bot on the computer lists it.
nonisolated struct BotKind: Decodable, Hashable, Identifiable {
    var role: BotRole
    /// The character one made now gets, where another bot has the kind's own already.
    var free: Int? = nil
    /// The group it's in ("On a schedule"). None for Your own.
    var when: String?
    /// "Mondays at 09:00".
    var runs = ""
    var schedule = ""
    var routine = ""
    var needs: BotNeeds?
    var gives: [BotGive] = []
    /// Why there's nothing to give it yet.
    var missing: String?
    var may: BotMay?
    /// What it does with its work, whatever it may do.
    var ends: String?
    var id: String { role.key }
    /// Your own: nothing is filled in for it, nor a character that stands for another kind.
    var isOwn: Bool { role.key == "own" }
    /// The character its form starts with: none for Your own, until one is picked.
    var stands: Int? { isOwn ? nil : free ?? role.pal }

    private enum CodingKeys: String, CodingKey { case free, when, runs, schedule, routine, needs, gives, missing, may, ends }

    init(role: BotRole, when: String? = nil, runs: String = "", schedule: String = "", routine: String = "", needs: BotNeeds? = nil,
         gives: [BotGive] = [], missing: String? = nil, may: BotMay? = nil, ends: String? = nil) {
        (self.role, self.when, self.runs, self.schedule, self.routine) = (role, when, runs, schedule, routine)
        (self.needs, self.gives, self.missing, self.may, self.ends) = (needs, gives, missing, may, ends)
    }

    init(from decoder: Decoder) throws {
        role = try BotRole(from: decoder)
        let c = try decoder.container(keyedBy: CodingKeys.self)
        free = try c.decodeIfPresent(Int.self, forKey: .free)
        when = try c.decodeIfPresent(String.self, forKey: .when)
        runs = try c.decodeIfPresent(String.self, forKey: .runs) ?? ""
        schedule = try c.decodeIfPresent(String.self, forKey: .schedule) ?? ""
        routine = try c.decodeIfPresent(String.self, forKey: .routine) ?? ""
        needs = try c.decodeIfPresent(BotNeeds.self, forKey: .needs)
        gives = (try c.decodeIfPresent(Lossy<BotGive>.self, forKey: .gives))?.elements ?? []
        missing = try c.decodeIfPresent(String.self, forKey: .missing)
        may = (try? c.decodeIfPresent(BotMay.self, forKey: .may)) ?? nil
        ends = try c.decodeIfPresent(String.self, forKey: .ends)
    }
}

/// The reply to `bot_kinds`.
nonisolated struct BotKinds: Decodable, Hashable {
    var kinds: [BotKind] = []

    init(kinds: [BotKind]) { self.kinds = kinds }

    private enum CodingKeys: String, CodingKey { case kinds }

    /// A kind in a shape this app doesn't know loses that kind, not the list.
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        kinds = (try c.decodeIfPresent(Lossy<BotKind>.self, forKey: .kinds))?.elements ?? []
    }

    /// In the computer's order, under its headings; Your own has none and comes last.
    var groups: [(when: String?, kinds: [BotKind])] {
        var out: [(when: String?, kinds: [BotKind])] = []
        for kind in kinds {
            if let i = out.firstIndex(where: { $0.when == kind.when }) { out[i].kinds.append(kind) } else { out.append((kind.when, [kind])) }
        }
        return out
    }
}

/// What a bot's page says beside what it shows, for a form to change it.
nonisolated struct BotEditable: Decodable, Hashable {
    var name: String
    var role: String?
    /// The agent it runs on; none: the default one.
    var agent: String?
    /// Its character's number (`BotCast.of`); none: it has a picture of the user's own.
    var pal: Int?
    /// As `BotRuns` writes it; none: it has no schedule.
    var schedule: String?
    /// The page has only the start of these ("instructions", "routine"): they're changed on the computer.
    var cut: [String]?
    /// Why only its memory can be changed now.
    var fixed: String?
}

/// `bot_edit`: what isn't said stays as it is.
nonisolated struct BotEdit: Hashable {
    enum Memory: Hashable {
        case add(String)
        case change(String, text: String)
        case pin(String, Bool)
        case forget(String)

        var json: [String: Any] {
            switch self {
            case .add(let text): ["kind": "add", "text": text]
            case .change(let id, let text): ["kind": "change", "note_id": id, "text": text]
            case .pin(let id, let pinned): ["kind": "pin", "note_id": id, "pinned": pinned]
            case .forget(let id): ["kind": "forget", "note_id": id]
            }
        }
    }

    var botId: String
    var name: String? = nil
    var role: String? = nil
    var instructions: String? = nil
    /// Empty: the default agent.
    var agent: String? = nil
    /// Empty: no schedule.
    var schedule: String? = nil
    var routine: String? = nil
    /// Another character, by its number (`BotCast.of`).
    var pal: Int? = nil
    var memory: Memory? = nil

    var json: [String: Any] {
        var o: [String: Any] = ["bot_id": botId]
        if let name { o["name"] = name }
        if let role { o["role"] = role }
        if let instructions { o["instructions"] = instructions }
        if let agent { o["agent"] = agent }
        if let schedule { o["schedule"] = schedule }
        if let routine { o["routine"] = routine }
        if let pal { o["pal"] = pal }
        if let memory { o["memory"] = memory.json }
        return o
    }

    /// It says nothing: there's nothing to save.
    var isEmpty: Bool { json.count == 1 }
}

nonisolated extension BotRuns {
    /// A schedule in the computer's words ("weekdays 08:30"), back as what's picked. None for one
    /// written some other way.
    init?(_ text: String) {
        self.init()
        guard !text.isEmpty else { return }
        guard read(text), self.text == text else { return nil }
    }

    /// Takes `text` apart; whether it was understood. `init` then checks it reads back the same,
    /// so "daily 9:5" isn't taken for something else.
    private mutating func read(_ text: String) -> Bool {
        let words = text.split(separator: " ")
        guard words.count == 2 else { return false }
        if words[0] == "every" {
            guard words[1].hasSuffix("h"), let n = Int(words[1].dropLast()), (1...24).contains(n) else { return false }
            (kind, every) = (.hours, n)
            return true
        }
        let time = words[1].split(separator: ":").compactMap { Int($0) }
        guard time.count == 2, (0..<24).contains(time[0]), (0..<60).contains(time[1]) else { return false }
        (hour, minute) = (time[0], time[1])
        switch words[0] {
        case "daily": kind = .daily
        case "weekdays": kind = .weekdays
        default:
            guard let day = Self.days.firstIndex(where: { $0 + "s" == words[0] }) else { return false }
            (kind, self.day) = (.weekly, day)
        }
        return true
    }
}

extension AppModel {
    /// Every kind New bot offers on `link`, with what each can be given now.
    func botKinds(on link: HostLink, done: @escaping (Result<BotKinds, BotRefusal>) -> Void) {
        request(.botKinds, on: link) { reply in
            switch reply {
            case .botKinds(_, let kinds): done(.success(kinds))
            case .error(_, let code, let text): done(.failure(BotRefusal(code: code, message: text)))
            default: done(.failure(BotRefusal(code: .unreadable, message: "\(link.name) didn't answer.")))
            }
        }
    }

    /// Change one of Trek's own bots: its page as it is after, or why nothing was changed.
    func editBot(_ edit: BotEdit, on link: HostLink, done: @escaping (Result<BotPage, BotRefusal>) -> Void) {
        request(.botEdit(edit), on: link) { reply in
            switch reply {
            case .botPage(_, let page): done(.success(page))
            case .error(_, let code, let text): done(.failure(BotRefusal(code: code, message: text)))
            default: done(.failure(BotRefusal(code: .unreadable, message: "\(link.name) didn't answer.")))
            }
        }
    }
}
