import Foundation

/// The demo Mac's side of a bot set up from here: the kinds New bot offers, and a change to one
/// of its own bots.
extension MockHost {
    func takeBotSetup(_ message: ClientMessage, id: String?) {
        typealias D = DemoIntegrations
        switch message {
        case .botKinds:
            deliver(.botKinds(re: id, BotKinds(kinds: DemoBotSetup.kinds)), after: 0.2)
        case .botEdit(let edit):
            guard let row = D.bots.first(where: { $0.id == edit.botId }) else {
                return deliver(.error(re: id, code: .notFound, message: "That bot isn't here any more"))
            }
            guard row.isTrekOwn else {
                return deliver(.error(re: id, code: .badRequest,
                                      message: "Only Trek's own bots can be changed from a phone. Change \(row.name) on this Mac."))
            }
            DemoBotSetup.take(edit, row)
            deliver(.botPage(re: id, DemoBotSetup.page(of: D.bots.first { $0.id == edit.botId } ?? row)), after: 0.3)
        default:
            break
        }
    }
}

enum DemoBotSetup {
    /// The pages changed here, by bot.
    private static var changed: [String: BotPage] = [:]

    static func page(of row: BotRow) -> BotPage {
        if var page = changed[row.id] {
            page.threads = DemoBotChats.page(of: row).threads
            return page
        }
        var page = DemoBotChats.page(of: row)
        guard row.isTrekOwn, MockHost.features.contains(MacFeature.botSetup.rawValue) else { return page }
        page.edit = BotEditable(name: row.name, role: row.detail, agent: "claude", pal: row.look.flatMap { BotCast.pal($0.character, dressed: $0.dressed == true) }, schedule: schedules[row.id] ?? "")
        return page
    }

    private static let schedules = ["bot-fern": "mondays 09:00", "bot-lead": "weekdays 08:30", "bot-moss": "fridays 17:00", "bot-hazel": "daily 09:30"]

    static func take(_ edit: BotEdit, _ row: BotRow) {
        var page = page(of: row)
        guard var form = page.edit else { return }
        if let name = edit.name { form.name = name }
        if let role = edit.role { form.role = role }
        if let agent = edit.agent { form.agent = agent.isEmpty ? nil : agent }
        if let pal = edit.pal { form.pal = pal }
        if let text = edit.instructions { page.instructions = text }
        if let text = edit.routine { page.routine = text }
        if let schedule = edit.schedule, let runs = BotRuns(schedule) {
            form.schedule = schedule
            page.schedule = schedule.isEmpty ? nil : runs.said
            page.nextRun = schedule.isEmpty ? nil : RemoteCard.nowMs() + 14 * 3_600_000
        }
        switch edit.memory {
        case .add(let text): page.memory.append(BotNote(text: text, at: RemoteCard.nowMs(), id: "n-\(DemoIntegrations.nextId())"))
        case .change(let id, let text): if let i = page.memory.firstIndex(where: { $0.id == id }) { page.memory[i].text = text }
        case .pin(let id, let pinned): if let i = page.memory.firstIndex(where: { $0.id == id }) { page.memory[i].pinned = pinned ? true : nil }
        case .forget(let id): page.memory.removeAll { $0.id == id }
        case nil: break
        }
        // Pinned first, then newest first, as a Mac orders them.
        page.memory.sort { ($0.pinned == true ? 1 : 0, $0.at) > ($1.pinned == true ? 1 : 0, $1.at) }
        page.edit = form
        changed[row.id] = page
        DemoIntegrations.setBot(row.id) { bot in
            bot.name = form.name
            bot.detail = form.role.flatMap { $0.isEmpty ? nil : $0 }
            (bot.schedule, bot.nextRun) = (page.schedule, page.nextRun)
            if let pal = edit.pal, let look = BotCast.of(pal: pal) {
                bot.look = BotLook(character: look.character, dressed: look.dressed, mood: bot.look?.mood ?? .idle)
            }
        }
    }

    /// Why a Mac makes no such bot.
    static func refuses(_ hire: BotHire) -> String? {
        guard let kind = kinds.first(where: { $0.role.key == hire.roleKey }) else { return nil }
        if kind.needs == .project, hire.projectId == nil { return "Choose the project it works in." }
        if kind.needs == .mail, hire.gives.isEmpty, !hire.people.isEmpty || !hire.about.isEmpty {
            return "Pick the inbox it looks in, or leave out whose emails start it."
        }
        return nil
    }

    private static let supervised = BotMay(level: "Supervised", words: "Asks before every edit and command.")
    private static let auto = BotMay(level: "Auto", words: "Works by itself, and asks before anything that reaches outside its project.")

    static let kinds: [BotKind] = [
        BotKind(role: BotRole(key: "brief", title: "Morning check", blurb: "Each morning, lists what needs you across your projects.", name: "Maple", pal: 8,
                              instructions: "Look across my projects and say what needs me."),
                when: "On a schedule", runs: "every day at 08:30", schedule: "daily 08:30", routine: "List what needs me today, most urgent first.",
                may: supervised),
        BotKind(role: BotRole(key: "weekly", title: "Weekly summary", blurb: "Every Friday, says what got done and what's still open.", name: "Linden", pal: 2,
                              instructions: "Keep it to one screen."),
                when: "On a schedule", runs: "Fridays at 16:00", schedule: "fridays 16:00",
                routine: "Sum up my week: what got done, what's still open, and what to start with on Monday.", may: supervised),
        BotKind(role: BotRole(key: "release", title: "Release scout", blurb: "Checks merged work and failing runs, on a schedule.", name: "Cairn", pal: 2,
                              instructions: "Say what was merged, what's open and what's failing."),
                when: "On a schedule", runs: "Weekdays at 09:00", schedule: "weekdays 09:00",
                routine: "What was merged since the last run, what's open, and what's failing?", may: supervised),
        BotKind(role: BotRole(key: "flaky", title: "Fix flaky tests", blurb: "Each week, finds a test that fails now and then, and fixes the cause.",
                              name: "Cedar", pal: 6, instructions: "One test a run. Fix the cause, never the symptom."),
                when: "On a schedule", runs: "Mondays at 09:00", schedule: "mondays 09:00", routine: "Find one flaky test and fix its cause.",
                needs: .project, may: auto,
                ends: "Has its own copy of the project, and opens one draft pull request at most. Never merges, releases or comments."),
        BotKind(role: BotRole(key: "dead-code", title: "Remove dead code", blurb: "Each week, removes a little code that nothing uses.", name: "Bracken", pal: 3,
                              instructions: "A little at a time, and only what nothing uses."),
                when: "On a schedule", runs: "Mondays at 09:00", schedule: "mondays 09:00", routine: "Find code nothing uses and remove it.",
                needs: .project, may: auto,
                ends: "Has its own copy of the project, and opens one draft pull request at most. Never merges, releases or comments."),
        BotKind(role: BotRole(key: "stale-docs", title: "Update docs", blurb: "Each week, corrects docs the code no longer matches.", name: "Sedge", pal: 8,
                              instructions: "Small, exact corrections."),
                when: "On a schedule", runs: "Mondays at 09:00", schedule: "mondays 09:00", routine: "Find docs the code no longer matches and correct them.",
                needs: .project, may: auto,
                ends: "Has its own copy of the project, and opens one draft pull request at most. Never merges, releases or comments."),
        BotKind(role: BotRole(key: "inbox", title: "Inbox helper", blurb: "Starts when an email you're waiting for comes in, and drafts your reply.",
                              name: "Briar", pal: 4, instructions: "Draft in my voice. Never send."),
                when: "When an email comes in", needs: .mail,
                gives: [BotGive(key: "gmail", title: "sam@example.com", note: "Reads mail and writes drafts, never sends", on: true)], may: supervised),
        BotKind(role: BotRole(key: "researcher", title: "Sources and facts", blurb: "Looks things up and answers with its sources.", name: "Wren", pal: 5,
                              instructions: "Answer first, then the sources."),
                when: "When you ask", may: supervised),
        BotKind(role: BotRole(key: "docs", title: "Docs and notes", blurb: "Keeps the README, changelog and release notes up to date.", name: "Quill", pal: 6,
                              instructions: "Write plainly and briefly. Ask before publishing anything."),
                when: "When you ask", may: supervised),
        BotKind(role: BotRole(key: "reviewer", title: "Code review", blurb: "Reads diffs and pull requests for real bugs.", name: "Flint", pal: 7,
                              instructions: "Real bugs first, then clarity. Don't change code unless asked."),
                when: "When you ask", may: supervised),
        BotKind(role: BotRole(key: "issues", title: "Issue triage", blurb: "Reads new issues, reproduces them and drafts replies.", name: "Juniper", pal: 4,
                              instructions: "Try to reproduce each one, then draft a reply. Ask before posting."),
                when: "When you ask", may: supervised),
        BotKind(role: BotRole(key: "study", title: "Study partner", blurb: "Tutors you as Study does, from your phone too.", name: "Sage", pal: 1),
                when: "When you ask", may: supervised),
        BotKind(role: BotRole(key: "career", title: "Career", blurb: "Drafts from your CV, keeps your profiles current and looks for jobs. You send and apply.",
                              name: "Rowan", pal: 5, instructions: "Use only what my CV says."),
                when: "When you ask", needs: .career,
                gives: [BotGive(key: "cv", title: "Your CV", note: "Reads it and suggests changes", on: true),
                        BotGive(key: "jobs", title: "Job search", note: "Looks for openings, never applies", on: true)], may: supervised),
        BotKind(role: BotRole(key: "own", title: "Your own", blurb: "A role and instructions you write.", name: "Pebble", pal: 3), may: supervised),
    ]
}
