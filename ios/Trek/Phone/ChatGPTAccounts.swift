import AuthenticationServices
import SwiftUI

/// The ChatGPT accounts on this device as the screens show them, and what the user does with
/// them. The tokens stay in `ChatGPTService`.
@MainActor @Observable
final class ChatGPTAccounts {
    static let shared = ChatGPTAccounts()

    private(set) var all: [ChatGPTAccount] = []
    private(set) var active: ChatGPTAccount?
    /// The one Continue with ChatGPT signs in to again.
    private(set) var last: ChatGPTAccount?
    private(set) var signingIn = false
    /// Account ids whose sign-out is under way.
    private(set) var leaving: Set<String> = []
    /// Account ids whose models are being read.
    private(set) var reading: Set<String> = []
    /// What went wrong last, or what the user should know (a sign-out OpenAI didn't confirm).
    var note: String?
    /// The first sign-in with plan use on: said once, ever.
    var welcoming = false

    private let service: ChatGPTService
    private static let welcomedKey = "chatgpt.welcomed"

    init(service: ChatGPTService = .shared) {
        self.service = service
        reload()
    }

    private var vault: ChatGPTVault { service.vault }

    func reload() {
        all = vault.accounts()
        active = vault.active()
        last = vault.last()
    }

    /// The phone's agents changed: its host lists them again.
    nonisolated static func announce() {
        DispatchQueue.main.async {
            MainActor.assumeIsolated { shared.reload() }
            NotificationCenter.default.post(name: PhoneKeys.changed, object: "chatgpt")
        }
    }

    func label(_ a: ChatGPTAccount) -> String { AccountLabels.label(Self.list(a.id)) ?? a.label(among: all) }

    // MARK: Signing in

    /// Signs in to `account` again, or (nil) adds one. `consent`: the user is turning plan use on.
    /// Another one is signed in to in a browser with nobody in it, so it isn't the same one again.
    func signIn(_ account: ChatGPTAccount? = nil, consent: Bool = false, web: WebAuthenticationSession) async {
        guard !signingIn else { return }
        signingIn = true
        note = nil
        defer { signingIn = false }
        // A client id kept from a sign-in that didn't finish gets one more try. If that one ends
        // without a sign-in too, the next registers anew rather than hold the user to it.
        let held = account == nil ? vault.pending : nil
        var signedIn = false
        defer { if let held, !signedIn, vault.pending == held { vault.pending = nil } }
        do {
            guard let host = vault.hostID() else { throw PhoneProviderError(message: "The Keychain didn't take the sign-in. Try again.") }
            var attempt = try ChatGPTSignIn(account: account, pending: vault.pending, hostID: host, consent: consent)
            let endpoints = service.endpoints
            let callback = try await LoopbackSignIn.run(web: web, fresh: account == nil && !all.isEmpty, path: ChatGPTSignIn.callbackPath, state: attempt.state) { port in
                attempt.redirect = ChatGPTSignIn.redirect(port: port)
                return attempt.url(endpoints)
            }
            let done = try await service.finish(attempt, callback: callback)
            signedIn = true
            PhoneLimits.clear(PhoneAgents.chatGPT(done.id))
            reload()
            await readModels(done)
            Self.announce()
            if done.usesPlan, !UserDefaults.standard.bool(forKey: Self.welcomedKey) {
                UserDefaults.standard.set(true, forKey: Self.welcomedKey)
                welcoming = true
            }
        } catch is CancellationError {
            // Closed by the user: nothing to say.
        } catch is ChatGPTSignIn.Declined {
            note = "ChatGPT wasn't connected: the request was declined."
        } catch {
            note = error.localizedDescription
        }
    }

    /// New threads start on this account from now on. A thread that's there stays on its own.
    func use(_ a: ChatGPTAccount) {
        guard a.ready else { return }
        vault.setActive(a.id)
        reload()
        Self.announce()
        Task { await readModels(a) }
    }

    func signOut(_ a: ChatGPTAccount) async {
        guard leaving.insert(a.id).inserted else { return }
        defer { leaving.remove(a.id) }
        note = nil
        let confirmed: Bool
        do { confirmed = try await service.signOut(a.id) } catch {
            reload()
            note = error.localizedDescription
            return
        }
        PhoneModelLists.forget(Self.list(a.id))
        PhoneLimits.clear(PhoneAgents.chatGPT(a.id))
        reload()
        Self.announce()
        if !confirmed {
            note = "Signed out on this \(ThisDevice.noun). ChatGPT couldn't be told, so also disconnect Trek in ChatGPT's settings."
        }
    }

    /// A signed-out account off the list. Its client id goes with it.
    func forget(_ a: ChatGPTAccount) {
        guard !a.signedIn else { return }
        note = nil
        guard vault.forget(a.id) else {
            note = "The Keychain kept \(label(a)). Try again."
            return
        }
        AccountLabels.set(nil, for: Self.list(a.id))
        PhoneTally.forget(PhoneAgents.chatGPT(a.id))
        reload()
        Self.announce()
    }

    /// The user's own name for it; nil or empty is its email again.
    func rename(_ a: ChatGPTAccount, _ label: String?) {
        AccountLabels.set(label, for: Self.list(a.id))
        reload()
        Self.announce()
    }

    /// The account `agent` runs on: the one in its key, else the one in use.
    func account(of agent: String) -> ChatGPTAccount? {
        guard PhoneAgents.isChatGPT(agent) else { return nil }
        return AccountKey.slot(agent).map { id in all.first { $0.id == id } } ?? active
    }

    // MARK: Models

    /// The name an account's model list is kept under.
    nonisolated static func list(_ id: String) -> String { "chatgpt:\(id)" }

    func readModels(_ a: ChatGPTAccount) async {
        guard a.ready, reading.insert(a.id).inserted else { return }
        defer { reading.remove(a.id) }
        do {
            let models = try await service.models(for: a.id)
            if models.isEmpty {
                note = "ChatGPT listed no models for this account."
            } else {
                PhoneModelLists.store(models, for: Self.list(a.id))
                Self.announce()
            }
        } catch {
            reload()
            // Said on ChatGPT's own page, where signing in again is right there.
            let ended = all.contains { $0.id == a.id && !$0.signedIn }
            note = ended ? "The sign-in to \(label(a)) has ended. Sign in to it again." : error.localizedDescription
        }
    }

    /// Each account's models, read again when they were never read or are hours old: true when
    /// any changed.
    nonisolated static func refreshModels(_ service: ChatGPTService = .shared) async -> Bool {
        var changed = false
        for a in service.vault.accounts() where a.ready && PhoneModelLists.stale(list(a.id)) {
            guard let models = try? await service.models(for: a.id), !models.isEmpty else { continue }
            if models != PhoneModelLists.cached(list(a.id)) { changed = true }
            PhoneModelLists.store(models, for: list(a.id))
        }
        return changed
    }
}

extension PhoneAgents {
    /// Turns on the user's ChatGPT plan (`ResponsesProvider`). Not `direct:openai`, which is the
    /// API with a key: another wire, another bill, another consent. Free in Trek.
    ///
    /// A thread's key says whose plan too (`phone:chatgpt#<client id>`). On its own, as threads
    /// from before there could be several have it, it's the account in use (`pinned`).
    nonisolated static let chatGPT = "phone:chatgpt"
    nonisolated static func chatGPT(_ account: String) -> String { "\(chatGPT)\(AccountKey.mark)\(account)" }

    /// `agent` with its account said, where it isn't: a thread doesn't change plans because
    /// another account was chosen for new ones, nor because the one it's on has to be signed in
    /// to again.
    nonisolated static func pinned(_ agent: String, _ vault: ChatGPTVault = ChatGPTVault()) -> String {
        guard isChatGPT(agent) else { return agent }
        return AccountKey.slot(agent) != nil ? agent : vault.chosen().map(chatGPT) ?? agent
    }

    /// An agent for each account that can run, the one in use first.
    nonisolated static func chatGPTAgents(_ vault: ChatGPTVault = ChatGPTVault()) -> [AgentOption] {
        let all = vault.accounts(), able = all.filter(\.ready), active = vault.active()?.id
        return (able.filter { $0.id == active } + able.filter { $0.id != active }).compactMap { a in
            let models = PhoneModelLists.cached(ChatGPTAccounts.list(a.id))
            guard !models.isEmpty else { return nil }
            var agent = AgentOption(key: chatGPT(a.id), name: "ChatGPT", defaultModel: models.first?.id, models: models, logo: "openai")
            agent.unchosen = active == nil
            if all.count > 1 { agent.account = AccountLabels.label(ChatGPTAccounts.list(a.id)) ?? a.label(among: all) }
            return agent
        }
    }

    nonisolated static func chatGPTProvider(_ agent: String, _ service: ChatGPTService = .shared) -> PhoneProvider? {
        let id = AccountKey.slot(agent) ?? service.vault.active()?.id
        guard let id, service.vault.account(id)?.ready == true else { return nil }
        return ResponsesProvider(account: id, endpoint: service.endpoints.api.appending(path: "responses"),
                                 token: { try await service.token(for: id, refused: $0) })
    }
}
