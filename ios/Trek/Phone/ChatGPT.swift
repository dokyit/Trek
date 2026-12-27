import Foundation

// ChatGPT plan usage for open-source apps (developers.openai.com/siwc/token-sharing-open-source,
// read 14 December 2026; docs/PHONE_STANDALONE.md, "ChatGPT plan"). The user signs in with their
// own ChatGPT account in the system browser, OpenAI registers this device's Trek as a client of
// that account (no partner key, no secret), and turns are paid by the user's ChatGPT plan.
//
// It's free in Trek, always: OpenAI's open-source terms don't cover offering it as a paid
// feature. `PlusTests` holds that.

/// Where OpenAI's sign-in and API are. A debug build can be pointed at a stand-in server.
nonisolated struct ChatGPTEndpoints: Equatable, Sendable {
    var issuer: String
    var authorize: URL
    var token: URL
    var revoke: URL
    var keys: URL
    var api: URL

    static let openAI = ChatGPTEndpoints(
        issuer: "https://auth.openai.com",
        authorize: URL(string: "https://auth.openai.com/api/accounts/authorize")!,
        token: URL(string: "https://auth.openai.com/api/accounts/oauth/token")!,
        revoke: URL(string: "https://auth.openai.com/api/accounts/oauth/revoke")!,
        keys: URL(string: "https://auth.openai.com/.well-known/jwks.json")!,
        api: URL(string: "https://api.openai.com/v1")!)

    static let current: ChatGPTEndpoints = {
        #if DEBUG
        // `-TrekChatGPTServer https://localhost:8443`: ios/scripts/chatgpt-standin.py.
        if let s = UserDefaults.standard.string(forKey: "TrekChatGPTServer"), let base = URL(string: s) {
            return ChatGPTEndpoints(issuer: s, authorize: base.appending(path: "api/accounts/authorize"),
                                    token: base.appending(path: "api/accounts/oauth/token"),
                                    revoke: base.appending(path: "api/accounts/oauth/revoke"),
                                    keys: base.appending(path: ".well-known/jwks.json"),
                                    api: base.appending(path: "v1"))
        }
        #endif
        return .openAI
    }()

    /// ChatGPT settings › Usage: what's left, and this app's own limit.
    static let usage = URL(string: "https://chatgpt.com/settings/usage")!
    static let help = URL(string: "https://help.openai.com")!
    /// The API every token is for, whatever server the calls go to.
    static let resource = "https://api.openai.com/v1"
}

/// One ChatGPT account signed in here: the client OpenAI issued for it, who it is, its tokens.
/// Signed out, its tokens are gone and the rest stays, so signing in again is the same client.
nonisolated struct ChatGPTAccount: Codable, Equatable, Identifiable, Sendable {
    /// The client id OpenAI issued (`oaiapp_…`): this registration's identity.
    var clientID: String
    /// The ID token's `sub`.
    var subject: String
    var email: String?
    var name: String?
    /// Kept to tell OpenAI which account a later sign-in is for.
    var idToken: String?
    var accessToken: String?
    var refreshToken: String?
    var expires: Date?
    /// OpenAI doesn't renew before this.
    var refreshAfter: Date?
    var scopes: [String] = []

    var id: String { clientID }

    static let planScope = "chatgpt.tokens.use.direct"

    var signedIn: Bool { accessToken != nil }
    /// The user let Trek use their plan (a sign-in alone doesn't).
    var usesPlan: Bool { scopes.contains(Self.planScope) }
    /// Turns can run on it.
    var ready: Bool { signedIn && usesPlan }

    mutating func clearTokens() {
        idToken = nil
        accessToken = nil
        refreshToken = nil
        expires = nil
        refreshAfter = nil
        scopes = []
    }

    /// The account as lists show it: its email or name, and the end of its client id where
    /// another account here has the same (one person's account in two workspaces).
    func label(among all: [ChatGPTAccount]) -> String {
        guard let plain = email ?? name else {
            // As the other services' unnamed ones: "ChatGPT", or "ChatGPT 2" where there are several.
            guard all.count > 1, let i = all.map(\.id).sorted().firstIndex(of: id) else { return "ChatGPT" }
            return "ChatGPT \(i + 1)"
        }
        guard all.contains(where: { $0.id != id && ($0.email ?? $0.name) == plain }) else { return plain }
        return "\(plain) · \(clientID.suffix(4))"
    }
}

/// The accounts kept on this device (Keychain), which one is in use, and this device's id.
nonisolated struct ChatGPTVault: Sendable {
    var box = KeychainBox(service: "dev.trek.TrekMobile.chatgpt")
    /// Which account is in use isn't a secret: UserDefaults, under this name.
    var activeKey = "chatgpt.active"

    private static let prefix = "account:"
    private static let turn = NSRecursiveLock()

    /// An account is looked at and changed in one go: a sign-in that ends as the user removes the
    /// account can't put it back.
    func whole<T>(_ body: () throws -> T) rethrows -> T { try Self.turn.withLock(body) }

    func accounts() -> [ChatGPTAccount] { box.all(Self.prefix) }
    func account(_ id: String) -> ChatGPTAccount? { box.read(Self.prefix + id) }
    @discardableResult func save(_ a: ChatGPTAccount) -> Bool { box.write(a, Self.prefix + a.id) }
    /// Off this device. Signed in to again it has another client id, and OpenAI doesn't say whether
    /// it's the same workspace: its threads wait for the user to pick an account in them.
    @discardableResult func forget(_ id: String) -> Bool { whole { box.remove(Self.prefix + id) } }

    /// The account turns run on: the first signed in to or the one chosen, while it can. When it
    /// can't, none: another account's plan is never spent without the user saying so.
    func active() -> ChatGPTAccount? {
        let able = accounts().filter(\.ready)
        guard let chosen = UserDefaults.standard.string(forKey: activeKey) else { return able.first }
        return able.first { $0.id == chosen }
    }

    /// The account Continue with ChatGPT signs in to again: the last one used, else any kept.
    func last() -> ChatGPTAccount? {
        let all = accounts(), chosen = UserDefaults.standard.string(forKey: activeKey)
        return all.first { $0.id == chosen } ?? all.first
    }

    /// The id of the account chosen, whether or not it can run now; before any was, the one there
    /// is. Nil when the one chosen is gone: nothing is put on another in its place.
    func chosen() -> String? {
        guard let id = UserDefaults.standard.string(forKey: activeKey) else { return active()?.id ?? last()?.id }
        return account(id) == nil ? nil : id
    }

    func setActive(_ id: String) { UserDefaults.standard.set(id, forKey: activeKey) }

    /// `id` was signed in to: new threads use it only when nothing else can take them.
    func settle(_ id: String) {
        if UserDefaults.standard.string(forKey: activeKey) == nil {
            // Said from the first on: which one is used never hangs on the order they're listed in.
            setActive(accounts().first { $0.ready && $0.id != id }?.id ?? id)
        } else if active() == nil {
            setActive(id)
        }
    }

    /// This device's `ext_agent_host_id`: made once, before the first sign-in, then the same for
    /// every account and sign-in. It says nothing about the user. Nil when it couldn't be kept:
    /// nothing is registered under an id that wouldn't be there next time.
    func hostID() -> String? {
        if let id: String = box.read("host") { return id }
        let id = "urn:uuid:\(UUID().uuidString.lowercased())"
        return box.write(id, "host") ? id : nil
    }

    /// A client id OpenAI issued in a sign-in that didn't finish: the next try uses it rather
    /// than registering Trek once more.
    var pending: String? {
        get { box.read("pending") }
        nonmutating set { if let newValue { box.write(newValue, "pending") } else { box.remove("pending") } }
    }
}

/// The sign-in itself (OAuth with PKCE, a public client), one attempt at a time.
nonisolated struct ChatGPTSignIn: Sendable {
    static let callbackPath = "/auth/callback"
    static let firstTime = "dynamic_agent_client"
    static let scopes = ["openid", "profile", "email", "offline_access", "resource.invoke", ChatGPTAccount.planScope]

    /// The client id this attempt asks with: `firstTime`, or one OpenAI issued before.
    var clientID: String
    /// The account it must come back as (signing in to one again).
    var account: ChatGPTAccount?
    var verifier: String
    var state: String
    var nonce: String
    var hostID: String
    /// Ask OpenAI to show the permission screen: only when the user turns plan use on.
    var consent: Bool
    /// Set once the listener has its port.
    var redirect = ""

    init(account: ChatGPTAccount?, pending: String?, hostID: String, consent: Bool = false) throws {
        self.account = account
        clientID = account?.clientID ?? pending ?? Self.firstTime
        verifier = try OpenRouterSignIn.random(48)
        state = try OpenRouterSignIn.random(24)
        nonce = try OpenRouterSignIn.random(24)
        self.hostID = hostID
        self.consent = consent
    }

    static func redirect(port: UInt16) -> String { "http://127.0.0.1:\(port)\(callbackPath)" }

    func url(_ endpoints: ChatGPTEndpoints) -> URL {
        var items = [
            URLQueryItem(name: "client_id", value: clientID),
            URLQueryItem(name: "ext_agent_host_id", value: hostID),
            URLQueryItem(name: "response_type", value: "code"),
            URLQueryItem(name: "redirect_uri", value: redirect),
            URLQueryItem(name: "scope", value: Self.scopes.joined(separator: " ")),
            URLQueryItem(name: "resource", value: ChatGPTEndpoints.resource),
            URLQueryItem(name: "state", value: state),
            URLQueryItem(name: "nonce", value: nonce),
            URLQueryItem(name: "code_challenge_method", value: "S256"),
            URLQueryItem(name: "code_challenge", value: OpenRouterSignIn.challenge(verifier)),
        ]
        if clientID == Self.firstTime { items.append(URLQueryItem(name: "agent_name_hint", value: "Trek")) }
        if let token = account?.idToken { items.append(URLQueryItem(name: "id_token_hint", value: token)) }
        if let email = account?.email { items.append(URLQueryItem(name: "login_hint", value: email)) }
        if consent { items.append(URLQueryItem(name: "prompt", value: "consent")) }
        var c = URLComponents(url: endpoints.authorize, resolvingAgainstBaseURL: false)!
        c.queryItems = items
        // `+` in a value (an email) would be read as a space.
        c.percentEncodedQuery = c.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B")
        return c.url!
    }

    /// What the callback brought: the code, and the client id it's for.
    func read(_ callback: URL) throws -> (code: String, clientID: String) {
        let values = OAuthCallback(callback)
        guard values["state"] == state else { throw PhoneProviderError(message: "That answer was for another sign-in. Try again.") }
        if let error = values["error"] {
            if error == "access_denied" { throw Declined() }
            throw PhoneProviderError(message: "ChatGPT didn't finish the sign-in. \(values["error_description"] ?? "Try again.")")
        }
        let issued = values["client_id"]
        if clientID == Self.firstTime {
            guard let issued, issued != Self.firstTime else { throw PhoneProviderError(message: "ChatGPT didn't finish setting Trek up. Try again.") }
        } else if let issued, issued != clientID {
            throw PhoneProviderError(message: "ChatGPT answered for another account. Nothing was changed.")
        }
        guard let code = values["code"] else { throw PhoneProviderError(message: "ChatGPT didn't finish the sign-in. Try again.") }
        return (code, issued ?? clientID)
    }

    /// The user said no on OpenAI's page: nothing to report but that.
    struct Declined: Error {}
}

/// What OpenAI's token endpoint answers.
nonisolated struct ChatGPTTokens: Equatable, Sendable {
    var access: String
    var refresh: String?
    var id: String?
    var expires: Date
    var refreshAfter: Date?
    /// Nil: not said, so as granted before.
    var scopes: [String]?

    init?(_ data: Data, now: Date = Date()) {
        guard let o = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let access = o["access_token"] as? String, !access.isEmpty else { return nil }
        self.access = access
        refresh = (o["refresh_token"] as? String).flatMap { $0.isEmpty ? nil : $0 }
        id = (o["id_token"] as? String).flatMap { $0.isEmpty ? nil : $0 }
        expires = now.addingTimeInterval((o["expires_in"] as? NSNumber)?.doubleValue ?? 3600)
        scopes = (o["scope"] as? String).map { $0.split(separator: " ").map(String.init) }
        if let at = o["earliest_refresh_at"] as? NSNumber {
            refreshAfter = Date(timeIntervalSince1970: at.doubleValue)
        } else if let at = o["earliest_refresh_at"] as? String {
            refreshAfter = try? Date(at, strategy: .iso8601)
        }
    }
}

/// Signing in, keeping the token fresh, and signing out. One at a time for each account: a
/// refresh token is good once, so two refreshes at once would sign the user out.
actor ChatGPTService {
    static let shared = ChatGPTService()

    let vault: ChatGPTVault
    let endpoints: ChatGPTEndpoints
    private let session: URLSession
    private let pause: @Sendable (Duration) async throws -> Void
    private var refreshing: [String: Task<String, Error>] = [:]
    /// How often each account was signed out of: a sign-in that was ending meanwhile stays out.
    private var signOuts: [String: Int] = [:]

    init(vault: ChatGPTVault = ChatGPTVault(), endpoints: ChatGPTEndpoints = .current, session: URLSession? = nil,
         pause: @escaping @Sendable (Duration) async throws -> Void = { try await Task.sleep(for: $0) }) {
        self.vault = vault
        self.endpoints = endpoints
        self.pause = pause
        self.session = session ?? .accounts
    }

    // MARK: Sign in

    /// Ends `attempt` with the callback it got: the code for tokens, the ID token checked, the
    /// account saved. An account already here changes only once everything has been checked.
    func finish(_ attempt: ChatGPTSignIn, callback: URL) async throws -> ChatGPTAccount {
        let (code, clientID) = try attempt.read(callback)
        let outs = signOuts[clientID]
        // Kept before the exchange: if that fails, the next try is the same client.
        if attempt.account == nil { vault.pending = clientID }
        let (data, status) = try await post(endpoints.token, [
            ("grant_type", "authorization_code"), ("client_id", clientID), ("code", code),
            ("code_verifier", attempt.verifier), ("redirect_uri", attempt.redirect), ("resource", ChatGPTEndpoints.resource),
        ])
        guard status == 200, let tokens = ChatGPTTokens(data) else {
            if Self.errorCode(data) == "invalid_client" {
                vault.pending = nil
                if let account = attempt.account { unknown(account.id) }
            }
            throw PhoneProviderError(message: "ChatGPT didn't accept the sign-in (\(status)). Try again.")
        }
        guard let idToken = tokens.id else { throw PhoneProviderError(message: "ChatGPT didn't say whose account this is. Try again.") }
        let who: IDToken
        do {
            let (keys, response) = try await session.data(for: URLRequest(url: endpoints.keys, timeoutInterval: 30))
            guard (response as? HTTPURLResponse)?.statusCode == 200 else { throw PhoneProviderError(message: "ChatGPT's sign-in couldn't be checked. Try again in a moment.") }
            who = try IDToken.verify(idToken, keys: keys, issuer: endpoints.issuer, audience: clientID, nonce: attempt.nonce)
        } catch let e as URLError {
            throw PhoneProviderError(message: "ChatGPT's sign-in couldn't be checked: \(e.localizedDescription)")
        } catch is IDToken.Refused {
            throw PhoneProviderError(message: "ChatGPT's answer didn't check out, so Trek didn't use it. Check this \(ThisDevice.noun)'s date and time, then try again.")
        }
        if let account = attempt.account, account.subject != who.subject {
            throw PhoneProviderError(message: "You signed in to another ChatGPT account. To use that one, choose Use a different account.")
        }
        let account = ChatGPTAccount(clientID: clientID, subject: who.subject, email: who.email ?? attempt.account?.email, name: who.name ?? attempt.account?.name,
                                     idToken: idToken, accessToken: tokens.access, refreshToken: tokens.refresh,
                                     expires: tokens.expires, refreshAfter: tokens.refreshAfter, scopes: tokens.scopes ?? [])
        let refused: String? = try vault.whole {
            if attempt.account != nil, vault.account(account.id) == nil { return "That account was removed, so nothing was changed." }
            if signOuts[clientID] != outs { return "You signed out of that account, so it stays signed out." }
            guard vault.save(account) else { throw PhoneProviderError(message: "The Keychain didn't take the sign-in. Try again.") }
            return nil
        }
        if let refused {
            // Removed while its page was open, or signed out of since: it isn't brought back, and
            // what came is ended.
            if let refresh = tokens.refresh, await !revoke(refresh, clientID) {
                throw PhoneProviderError(message: "\(refused) ChatGPT couldn't be told, so also disconnect Trek in ChatGPT's settings.")
            }
            throw PhoneProviderError(message: refused)
        }
        vault.pending = nil
        vault.settle(account.id)
        return account
    }

    // MARK: Tokens

    /// A token for `id` that's good now, renewed first when it's about to run out. `refused`: the
    /// one OpenAI just said no to, so it's renewed whatever its date says.
    func token(for id: String, refused: String? = nil) async throws -> String {
        if let under = refreshing[id] { return try await under.value }
        guard let a = vault.account(id), let access = a.accessToken else { throw Self.signedOut }
        let left = a.expires?.timeIntervalSinceNow ?? 0
        if access != refused {
            if left > 120 { return access }
            // Not yet, says OpenAI, and it still works.
            if left > 5, let after = a.refreshAfter, after > Date() { return access }
        }
        guard let refresh = a.refreshToken else {
            if left > 5, access != refused { return access }
            expire(a)
            throw Self.signedOut
        }
        // Its own task: a turn that's stopped doesn't stop a renewal half way, which would lose
        // the new refresh token and sign the user out.
        let task = Task {
            do { return try await self.renew(a, refresh) } catch {
                // Renewed ahead of time, and that failed: the one in hand is good for a little yet.
                guard access != refused, left > 5, self.vault.account(id)?.accessToken == access else { throw error }
                return access
            }
        }
        refreshing[id] = task
        defer { refreshing[id] = nil }
        return try await task.value
    }

    private func renew(_ a: ChatGPTAccount, _ refresh: String) async throws -> String {
        let done = await BackgroundWork.begin("ChatGPT sign-in")
        defer { done() }
        let (data, status) = try await post(endpoints.token, [
            ("grant_type", "refresh_token"), ("client_id", a.clientID), ("refresh_token", refresh), ("resource", ChatGPTEndpoints.resource),
        ])
        // The account as it is now: it may have been signed out meanwhile.
        guard var now = vault.account(a.id), now.refreshToken == refresh else {
            // Signed out: the token that came too late to be ended with the rest is ended here.
            if vault.account(a.id)?.signedIn != true, status == 200, let late = ChatGPTTokens(data)?.refresh { _ = await revoke(late, a.clientID) }
            throw Self.signedOut
        }
        guard status == 200, let t = ChatGPTTokens(data) else {
            let code = Self.errorCode(data)
            if let code, Self.unusable.contains(code) {
                expire(now)
                throw Self.signedOut
            }
            if code == "invalid_client" {
                unknown(a.id)
                throw Self.signedOut
            }
            throw PhoneProviderError(message: "ChatGPT couldn't renew your sign-in just now (\(status)). Try again in a moment.")
        }
        now.accessToken = t.access
        now.expires = t.expires
        now.refreshAfter = t.refreshAfter
        if let r = t.refresh { now.refreshToken = r }
        if let s = t.scopes { now.scopes = s }
        // A new ID token here has no nonce to check, so the one checked at sign-in stays.
        guard vault.save(now) else { throw PhoneProviderError(message: "The Keychain didn't take the renewed ChatGPT sign-in. Try again.") }
        return t.access
    }

    /// The codes that mean the refresh token is finished.
    static let unusable: Set<String> = ["invalid_grant", "invalid_refresh_token", "token_expired", "refresh_token_expired",
                                        "refresh_token_invalidated", "refresh_token_reused"]

    static var signedOut: PhoneProviderError {
        PhoneProviderError(message: "Your ChatGPT sign-in has ended. Sign in again in Settings › \(ThisDevice.name) › ChatGPT.")
    }

    /// The tokens don't work any more: gone, the account kept to sign in to again.
    private func expire(_ a: ChatGPTAccount) {
        var a = a
        a.clearTokens()
        vault.save(a)
        ChatGPTAccounts.announce()
    }

    /// OpenAI doesn't know the client id any more, so no sign-in with it can work: the account goes,
    /// and the next sign-in registers Trek anew.
    private func unknown(_ id: String) {
        vault.forget(id)
        ChatGPTAccounts.announce()
    }

    // MARK: Sign out

    /// Clears the tokens here, so nothing more is asked with them, then ends the session at OpenAI.
    /// False when OpenAI couldn't be told. Throws when the Keychain kept the tokens: nothing has
    /// changed then, so it can be tried again.
    func signOut(_ id: String) async throws -> Bool {
        let done = await BackgroundWork.begin("ChatGPT sign-out")
        defer { done() }
        _ = try? await refreshing[id]?.value
        let was: ChatGPTAccount? = try vault.whole {
            guard let a = vault.account(id) else { return nil }
            var now = a
            now.clearTokens()
            guard vault.save(now) else {
                throw PhoneProviderError(message: "This \(ThisDevice.noun) couldn't sign out of ChatGPT. Try again.")
            }
            signOuts[id, default: 0] += 1
            return a
        }
        guard let a = was, let refresh = a.refreshToken else { return true }
        return await revoke(refresh, a.clientID)
    }

    private func revoke(_ refresh: String, _ clientID: String) async -> Bool {
        for wait in [0, 1, 3] {
            if wait > 0 { try? await pause(.seconds(wait)) }
            guard let (_, status) = try? await post(endpoints.revoke, [
                ("token", refresh), ("token_type_hint", "refresh_token"), ("client_id", clientID),
            ]) else { continue }
            // A 5xx may pass; anything else is its answer.
            if status < 500 { return status == 200 }
        }
        return false
    }

    // MARK: Models

    /// The models the account may use, as OpenAI lists them.
    func models(for id: String) async throws -> [ModelOption] {
        var token = try await token(for: id)
        for attempt in 0... {
            var req = URLRequest(url: endpoints.api.appending(path: "models"), timeoutInterval: 30)
            req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
            let data: Data, response: URLResponse
            do { (data, response) = try await session.data(for: req, delegate: StayPut()) } catch let e as URLError {
                throw PhoneProviderError(message: "ChatGPT couldn't be reached: \(e.localizedDescription)")
            }
            let status = (response as? HTTPURLResponse)?.statusCode ?? 0
            if status == 401, attempt == 0 {
                token = try await self.token(for: id, refused: token)
                continue
            }
            guard status == 200 else { throw ResponsesProvider.failure(status: status, data: data) }
            return Self.models(from: data)
        }
        return []
    }

    /// Those meant to be shown, in OpenAI's order, by the names it gives them.
    static func models(from data: Data) -> [ModelOption] {
        let items = ((try? JSONSerialization.jsonObject(with: data)) as? [String: Any])?["models"] as? [[String: Any]] ?? []
        var seen = Set<String>()
        return items.compactMap { m in
            guard m["visibility"] as? String == "list", let slug = m["slug"] as? String, !slug.isEmpty, seen.insert(slug).inserted else { return nil }
            let name = (m["display_name"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? ModelNaming.display(slug)
            return ModelOption(id: slug, label: name, efforts: efforts(m))
        }
    }

    /// The efforts a model takes, where its entry says; nil (and none sent) where it doesn't.
    private static func efforts(_ m: [String: Any]) -> [String]? {
        let raw = (m["supported_reasoning_levels"] ?? m["supported_reasoning_efforts"]) as? [Any] ?? []
        let said = raw.compactMap { ($0 as? String) ?? ($0 as? [String: Any])?["effort"] as? String }
        let known = ["minimal", "low", "medium", "high", "xhigh", "max"].filter(said.contains)
        return known.isEmpty ? nil : known
    }

    // MARK: Asking

    private func post(_ url: URL, _ fields: [(String, String)]) async throws -> (Data, Int) {
        do {
            let (data, response) = try await session.data(for: OAuthForm.request(url, fields), delegate: StayPut())
            return (data, (response as? HTTPURLResponse)?.statusCode ?? 0)
        } catch let e as URLError {
            throw PhoneProviderError(message: "ChatGPT couldn't be reached: \(e.localizedDescription)")
        }
    }

    /// `{"error":"invalid_grant"}` or `{"error":{"code":…}}`.
    static func errorCode(_ data: Data) -> String? {
        guard let o = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else { return nil }
        return (o["error"] as? String) ?? ((o["error"] as? [String: Any])?["code"] as? String) ?? (o["code"] as? String)
    }
}

/// Follows no redirect to another server: what's sent carries a token, and it's for this one.
nonisolated final class StayPut: NSObject, URLSessionTaskDelegate, Sendable {
    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void) {
        // With its completion handler: Swift 6.4 never finishes compiling the `async` form.
        guard let from = task.currentRequest?.url ?? task.originalRequest?.url, let to = request.url,
              from.host() == to.host(), from.port == to.port, from.scheme == to.scheme else { return completionHandler(nil) }
        completionHandler(request)
    }
}
