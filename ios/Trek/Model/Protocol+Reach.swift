import Foundation
import os

// What came with sub-agents, search and the rest of the thread menu (see docs/MOBILE.md): the
// Mac's feature list, the snooze presets, search results, and lists that read item by item.

nonisolated let protocolLog = Logger(subsystem: "dev.trek.TrekMobile", category: "protocol")

/// The optional requests a Mac may serve, as `welcome` lists them (`trek_remote::feature`). What
/// the Mac doesn't list, the phone doesn't offer (an older Mac simply doesn't show it).
nonisolated enum MacFeature: String, CaseIterable {
    /// A secret an agent asked for, given from here (`ThreadSummary.secret`, 0.4.68).
    case secretAnswer = "secret_answer"
    /// What a remote server asks before it does something, answered here (`ThreadSummary.server`, 0.4.82).
    case serverAnswer = "server_answer"
    case search
    /// `typing`: a thread's agent started while its next message is typed.
    case typing
    /// Sub-agents' threads open from their parent.
    case subAgents = "sub_agents"
    case snooze
    case markUnread = "mark_unread"
    case delete
    case regenerateTitle = "regenerate_title"
    /// Codex's "Use reset" on the Usage card.
    case useReset = "use_reset"
    /// Change or drop a queued follow-up.
    case queueAction = "queue_action"
    /// Send one now, and who sent one (`QueuedMessage.from`).
    case queueSend = "queue_send"
    /// A message's images.
    case attachment
    /// Background tasks' output, and Stop.
    case background
    /// Added agents' and projects' icons.
    case icon
    /// Basecamp as the Mac draws it now: totals, the chart of turns, the tables by project and by
    /// model, and review rows split into "Needs you" and "Needs review".
    case basecampV2 = "basecamp_v2"
    /// A note's pictures, and adding one from the phone.
    case noteImages = "note_images"
    /// A note's other files (PDFs, videos, anything) as they are, a piece at a time.
    case noteFiles = "note_files"
    /// `machine_info`, `clone_project` (and running another Trek's threads, which the phone doesn't).
    case machines
    /// A card's Merge, Resolve conflicts and Re-run.
    case cardActions = "card_actions"
    /// `update_phone`: the Mac builds and installs this app when asked, saying how it goes
    /// (`phone_update`), and its snapshot names the newest Trek it knows of (`release`).
    case updatePhone = "update_phone"
    /// `media`: files a thread names (images and videos in answers, videos attached to messages,
    /// a `watch_video` call's video and frames).
    case media
    /// The limit bar's Resume at reset, Cancel, Try again and Snooze until reset.
    case limitActions = "limit_actions"
    /// The context ring's card (what fills the window) and Compact now.
    case contextCard = "context_card"
    /// Which files an undo, retry or rewind would put back, for its confirmation.
    case turnPreview = "turn_preview"
    /// A turn cut off when Trek closed: the row's `cut_short`, and Resume and Dismiss.
    case resumeInterrupted = "resume_interrupted"
    /// Sending with consultants (the composer's consult pill).
    case consult
    /// Videos and files sent with a message, a piece at a time (`upload_part`, `send.files`).
    case uploads
    /// `side_chat`: a thread's side chat found, or one started beside it (`/side`, the thread's menu).
    case sideChat = "side_chat"
    /// Tool items carry `sub_agent` (the sub-agent a row stands for), and one of the agent's own
    /// opens from it: `sub_agent` reads what it has done, `sub_agent_action` stops it or sends it
    /// a message where its agent takes one (`SubAgentLog.swift`).
    case subAgentView = "sub_agent_view"
    /// The failing-checks bar (a row's `checks`), Send to agent and Dismiss, and each project's
    /// sending them by itself (`BarsProtocol.swift`).
    case failedChecks = "failed_checks"
    /// An approval says what its agent says the command is for (`ApprovalRequest.about`, 0.4.84).
    case approvalAbout = "approval_about"
    /// Fast mode: a row's, a model's that has it, and turning it on and off.
    case fast
    /// Under a turn that failed for want of a sign-in, the button for it (`ThreadSummary.signIn`).
    case turnSignIn = "turn_sign_in"
    /// Each of an agent's accounts on Usage (`ProviderUsage.accounts`).
    case usageAccounts = "usage_accounts"
    /// "Waited on you" in Basecamp (`Basecamp.waits`).
    case basecampWaits = "basecamp_waits"
    /// "Stay reachable while plugged in", in the computer's settings.
    case stayReachable = "stay_reachable"
    /// Every kind of bot made from here, and one of Trek's own changed (`BotSetup.swift`).
    case botSetup = "bot_setup"
    /// New threads start with what was last selected, in the computer's settings.
    case lastSelected = "last_selected"
    /// The permission rules: the list, the tester, adding and removing one, and an approval's
    /// "Always allow…" (writing only where the Mac's `phoneRules` lets this phone).
    case rules
    /// The limit bar's "Continue on <account>".
    case continueOnAccount = "continue_on_account"
    /// The Compact chip, once a large thread's prompt cache has gone.
    case compactOffer = "compact_offer"
    /// Picking another agent holds it for the next message, with what goes with it and Stay on.
    case switchPreview = "switch_preview"
    /// Files marked viewed in a diff review, as the Mac's Git panel keeps them.
    case diffViewed = "diff_viewed"
    /// The Mac's bots: each with how it stands, on and off, adding one and removing one
    /// (IntegrationsProtocol.swift).
    case bots
    /// Bots as chats: what each said last and is doing, a conversation with one on another
    /// platform, writing to one, and its page to read (BotChatsProtocol.swift). Without it the
    /// Bots page stays as it was and none of those are asked.
    case botChats = "bot_chats"
    /// The Mac's MCP servers and the catalog to add from, with their sign-ins.
    case connections
    /// A connection's sign-in finished on this device, in the system's browser sheet
    /// (ConnectionSignIn.swift). Only over an encrypted link.
    case phoneSignIn = "phone_sign_in"
    /// `agent_sign_in`: an agent's own sign-in opened on the computer, asked for from here
    /// (`Phone/ComputerPlans.swift`).
    case agentSignIn = "agent_sign_in"
    /// `new_thread.study`: a study session started from the composer, as the Mac's Study screen
    /// starts one; its question cards answer in the thread.
    case study
    /// `turn_diff`: a turn's files open what that turn did to them, not the folder as it is now.
    case turnDiff = "turn_diff"
    /// `tool_output`: a call's output whole, when its row has only the end of it.
    case toolOutput = "tool_output"
    /// `wake_peers` and `wake`: it can wake another of this phone's computers (Wake.swift).
    case wake
    /// The projects' pull requests in one list, to look at and to open (PullRequestsProtocol.swift).
    case pullRequests = "pull_requests"
}

/// The Mac's snooze menu.
nonisolated enum SnoozePreset: String, CaseIterable, Identifiable {
    case hour, threeHours = "three_hours", tomorrow, nextWeek = "next_week"
    var id: String { rawValue }
    var label: String {
        switch self {
        case .hour: "For 1 hour"
        case .threeHours: "For 3 hours"
        case .tomorrow: "Until tomorrow morning"
        case .nextWeek: "Until next week"
        }
    }
}

/// An array read element by element: one that doesn't decode is left out (and logged) instead of
/// the whole message.
nonisolated struct Lossy<Element: Decodable>: Decodable {
    var elements: [Element]

    init(_ elements: [Element]) { self.elements = elements }

    init(from decoder: Decoder) throws {
        var c = try decoder.unkeyedContainer()
        var out: [Element] = []
        while !c.isAtEnd {
            do {
                out.append(try c.decode(Element.self))
            } catch {
                protocolLog.error("Left out a \(String(describing: Element.self), privacy: .public) that didn't decode: \(String(describing: error), privacy: .public)")
                // Past the one that failed.
                _ = try? c.decode(Skipped.self)
            }
        }
        elements = out
    }

    private struct Skipped: Decodable {
        init(from decoder: Decoder) {}
    }
}

/// The reply to `search`: title matches first, then message matches.
nonisolated struct SearchResults: Decodable {
    var query: String
    var results: [SearchResult]

    private enum CodingKeys: String, CodingKey { case query, results }

    init(query: String, results: [SearchResult]) {
        (self.query, self.results) = (query, results)
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        query = try c.decodeIfPresent(String.self, forKey: .query) ?? ""
        results = (try c.decodeIfPresent(Lossy<SearchResult>.self, forKey: .results))?.elements ?? []
    }
}

/// A thread that matched, with its whole row (it may not be in the list).
nonisolated struct SearchResult: Codable, Hashable, Identifiable {
    var thread: ThreadSummary
    /// For a message match: an excerpt, on one line.
    var snippet: String? = nil
    /// The matched words in `snippet`, `[start, end)` in characters.
    var ranges: [[Int]]? = nil
    var id: String { thread.id }
}
