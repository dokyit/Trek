import CryptoKit
import Foundation

/// "Sign in with OpenRouter": OpenRouter's OAuth PKCE flow, documented for third-party apps
/// (openrouter.ai/docs, "OAuth PKCE"). The user approves in OpenRouter's page; it returns to
/// trekdesktop.com/auth/openrouter, which hands the one-time code to this app
/// (`trek-openrouter://callback`); the app trades it, with the secret only it holds, for a key
/// on the user's own account, kept like a pasted one.
///
/// ChatGPT's plan has its own (`ChatGPT.swift`), as do Hugging Face, Kilo and NanoGPT
/// (`SignIns.swift`). Claude, Gemini, Grok Build and Copilot plans run in their own apps on a
/// paired computer (docs/PHONE_STANDALONE.md, "Subscription sign-ins").
nonisolated enum OpenRouterSignIn {
    static let callbackScheme = "trek-openrouter"
    static let callbackPage = "https://trekdesktop.com/auth/openrouter"

    struct Request: Sendable {
        var verifier: String
        var state: String
        var url: URL
    }

    static func begin() throws -> Request {
        let verifier = try random(48)
        let state = try random(16)
        return Request(verifier: verifier, state: state, url: authURL(challenge: challenge(verifier), state: state))
    }

    /// The verifier's SHA-256, base64url without padding (RFC 7636's S256).
    static func challenge(_ verifier: String) -> String {
        base64url(Data(SHA256.hash(data: Data(verifier.utf8))))
    }

    static func authURL(challenge: String, state: String) -> URL {
        var c = URLComponents(string: "https://openrouter.ai/auth")!
        c.queryItems = [
            URLQueryItem(name: "callback_url", value: callbackPage),
            URLQueryItem(name: "code_challenge", value: challenge),
            URLQueryItem(name: "code_challenge_method", value: "S256"),
            URLQueryItem(name: "state", value: state),
        ]
        return c.url!
    }

    /// The code in the callback, when it answers this sign-in (`state` matches); else why not.
    static func code(from callback: URL, state: String) -> Result<String, PhoneProviderError> {
        let items = URLComponents(url: callback, resolvingAgainstBaseURL: false)?.queryItems ?? []
        let value = { (name: String) in items.first { $0.name == name }?.value }
        guard callback.scheme == callbackScheme else { return .failure(PhoneProviderError(message: "OpenRouter answered at an unexpected address.")) }
        guard let code = value("code"), !code.isEmpty else {
            return .failure(PhoneProviderError(message: "OpenRouter didn't sign you in (it was cancelled or refused)."))
        }
        guard value("state") == state else {
            return .failure(PhoneProviderError(message: "That answer was for another sign-in. Try again."))
        }
        return .success(code)
    }

    /// Trades the code for the user's key, and OpenRouter's id for whose it is.
    static func key(code: String, verifier: String, session: URLSession = .accounts) async throws -> SignInRecord {
        var req = URLRequest(url: URL(string: "https://openrouter.ai/api/v1/auth/keys")!, timeoutInterval: 30)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = try JSONSerialization.data(withJSONObject: ["code": code, "code_verifier": verifier, "code_challenge_method": "S256"])
        let (data, response) = try await session.data(for: req)
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        guard status == 200, let key = obj?["key"] as? String, !key.isEmpty else {
            let detail = ((obj?["error"] as? [String: Any])?["message"] as? String) ?? ""
            throw PhoneProviderError(message: "OpenRouter didn't give a key (\(status)). \(detail)")
        }
        return SignInRecord(name: nil, token: key, subject: (obj?["user_id"] as? String)?.nonEmpty)
    }

    /// `bytes` from the system's secure random source, base64url; throws when it gives none.
    static func random(_ bytes: Int) throws -> String {
        var data = Data(count: bytes)
        let status = data.withUnsafeMutableBytes { SecRandomCopyBytes(kSecRandomDefault, bytes, $0.baseAddress!) }
        guard status == errSecSuccess else {
            throw PhoneProviderError(message: "This \(ThisDevice.noun) couldn't make a secure sign-in code. Try again.")
        }
        return base64url(data)
    }

    static func base64url(_ data: Data) -> String {
        data.base64EncodedString().replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
    }
}

/// Asking a provider about a key by reading its model list, which spends nothing
/// (`check_api_key`): it works (and the list is kept for the picker), it was refused, or the
/// provider couldn't be asked.
nonisolated enum PhoneKeyCheck: Equatable, Sendable {
    case works(models: Int)
    case refused(String)
    case unchecked(String)

    /// The list is kept for the account `name`. `keep` says, when the answer comes, whether it
    /// still matters (the key wasn't replaced meanwhile): if not, the list isn't kept.
    static func run(_ p: PhoneProviderInfo, key: String, for name: String? = nil, session: URLSession = .accounts, keep: @Sendable () -> Bool = { true }) async -> PhoneKeyCheck {
        let url: URL
        var req: URLRequest
        switch p.wire {
        case .anthropic:
            url = URL(string: p.baseURL + "/v1/models")!
            req = URLRequest(url: url, timeoutInterval: 15)
            req.setValue(key, forHTTPHeaderField: "x-api-key")
            req.setValue("2023-06-01", forHTTPHeaderField: "anthropic-version")
        case .openAIChat:
            url = URL(string: p.baseURL + (p.id == "nanogpt" ? "/models?detailed=true" : "/models"))!
            req = URLRequest(url: url, timeoutInterval: 30)
            req.setValue("Bearer \(key)", forHTTPHeaderField: "Authorization")
        }
        req.setValue(PhoneCatalog.userAgent, forHTTPHeaderField: "User-Agent")
        do {
            let (data, response) = try await session.data(for: req)
            let status = (response as? HTTPURLResponse)?.statusCode ?? 0
            if [400, 401, 403].contains(status) {
                return .refused("\(p.name) refused this key.")
            }
            // A plan's own list needn't be there: its models are known.
            if status == 404, !p.starters.isEmpty { return .works(models: p.starters.count) }
            guard status == 200 else { return .unchecked("\(p.name) answered \(status); the key is saved and will be tried when you send.") }
            // Anthropic's own list doesn't say which efforts a model takes: its models stay the
            // ones named in `PhoneAgents.anthropicAgent`.
            if p.wire == .anthropic { return .works(models: PhoneAgents.anthropicAgent().models.count) }
            // OpenRouter's list answers anyone: its key endpoint says whether the key is good,
            // and only its yes is one.
            if p.id == "openrouter" {
                var keyReq = URLRequest(url: URL(string: p.baseURL + "/auth/key")!, timeoutInterval: 15)
                keyReq.setValue("Bearer \(key)", forHTTPHeaderField: "Authorization")
                let (_, r) = try await session.data(for: keyReq)
                let s = (r as? HTTPURLResponse)?.statusCode ?? 0
                if [401, 403].contains(s) { return .refused("OpenRouter refused this key.") }
                guard s == 200 else { return .unchecked("OpenRouter answered \(s) about the key; it's saved and will be tried when you send.") }
            }
            // So does Hugging Face's.
            if p.id == HuggingFace.id {
                var who = URLRequest(url: URL(string: StandIn.url(p.id, "https://huggingface.co/api/whoami-v2"))!, timeoutInterval: 15)
                who.setValue("Bearer \(key)", forHTTPHeaderField: "Authorization")
                let s = (try await session.data(for: who, delegate: StayPut()).1 as? HTTPURLResponse)?.statusCode ?? 0
                if [401, 403].contains(s) { return .refused("Hugging Face refused this token.") }
                guard s == 200 else { return .unchecked("Hugging Face answered \(s) about the token; it's saved and will be tried when you send.") }
            }
            // And these, whose usage only a good key may read.
            if ["opencode-go", "ollama-cloud", "nanogpt"].contains(p.id), let ask = PhoneUsage.request(p.id, token: key) {
                let s = (try await session.data(for: ask, delegate: StayPut()).1 as? HTTPURLResponse)?.statusCode ?? 0
                if s == 403, p.id == "opencode-go" { return .refused("This key's workspace has no Go subscription.") }
                if [401, 403].contains(s) { return .refused("\(p.name) refused this key.") }
                guard s == 200 || s == 429 else { return .unchecked("\(p.name) answered \(s) about the key; it's saved and will be tried when you send.") }
            }
            let models = PhoneCatalog.models(from: data, provider: p.id)
            if !models.isEmpty, keep() { PhoneModelLists.store(models, for: name ?? p.id) }
            return .works(models: models.isEmpty ? p.starters.count : models.count)
        } catch {
            return .unchecked("\(p.name) couldn't be reached; the key is saved and will be tried when you send.")
        }
    }
}
