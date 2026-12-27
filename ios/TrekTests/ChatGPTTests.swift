import Foundation
import Security
import Testing
@testable import Trek

/// The user's ChatGPT plan on the phone (docs/PHONE_STANDALONE.md, "ChatGPT plan"): the sign-in's
/// address and answer, the ID token's checks, tokens renewed once at a time, signing out, and the
/// Responses wire. Every token and key is made here as the test runs.
struct ChatGPTTests {
    /// A host of this test's own, answered by `StubWeb`.
    private static func place() -> String { "openai-\(UUID().uuidString.prefix(8).lowercased()).example" }
    private static func made(_ what: String) -> String { "made-\(what)-\(UUID().uuidString.lowercased())" }

    private static func endpoints(_ host: String) -> ChatGPTEndpoints {
        let b = URL(string: "https://\(host)")!
        return ChatGPTEndpoints(issuer: "https://\(host)", authorize: b.appending(path: "authorize"), token: b.appending(path: "token"),
                                revoke: b.appending(path: "revoke"), keys: b.appending(path: "jwks"), api: b.appending(path: "v1"))
    }

    private static func vault() -> ChatGPTVault {
        let id = UUID().uuidString
        return ChatGPTVault(box: KeychainBox(service: "dev.trek.tests.\(id)"), activeKey: "tests.chatgpt.\(id)")
    }

    private static func service(_ host: String, _ vault: ChatGPTVault) -> ChatGPTService {
        ChatGPTService(vault: vault, endpoints: endpoints(host), session: StubWeb.session(), pause: { _ in })
    }

    private static func account(expires: TimeInterval = 3600, plan: Bool = true, id: String? = nil) -> ChatGPTAccount {
        ChatGPTAccount(clientID: id ?? made("client"), subject: "user-1", email: "ada@example.com", idToken: made("id"), accessToken: made("access"),
                       refreshToken: made("refresh"), expires: Date().addingTimeInterval(expires), scopes: plan ? ChatGPTSignIn.scopes : ["openid"])
    }

    // MARK: The address

    @Test func theFirstSignInRegistersThisDevicesTrekAndCarriesWhatOpenAIAsks() throws {
        var a = try ChatGPTSignIn(account: nil, pending: nil, hostID: "urn:uuid:test")
        a.redirect = ChatGPTSignIn.redirect(port: 49_152)
        let url = a.url(.openAI)
        #expect(url.absoluteString.hasPrefix("https://auth.openai.com/api/accounts/authorize?"))
        let q = Dictionary(uniqueKeysWithValues: (URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems ?? []).map { ($0.name, $0.value ?? "") })
        #expect(q["client_id"] == "dynamic_agent_client" && q["agent_name_hint"] == "Trek" && q["ext_agent_host_id"] == "urn:uuid:test")
        #expect(q["redirect_uri"] == "http://127.0.0.1:49152/auth/callback", "only the port may change")
        #expect(q["scope"] == "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct")
        #expect(q["resource"] == "https://api.openai.com/v1" && q["response_type"] == "code")
        #expect(q["code_challenge_method"] == "S256" && q["code_challenge"] == OpenRouterSignIn.challenge(a.verifier))
        #expect(q["state"] == a.state && q["nonce"] == a.nonce && a.state != a.nonce)
        #expect(q["prompt"] == nil, "consent is asked for again only when the user turns plan use on")
        #expect(!url.absoluteString.contains(a.verifier), "the verifier never goes in an address")
    }

    @Test func signingInAgainIsTheSameClientAndSaysWhichAccount() throws {
        var account = Self.account()
        account.email = "ada+trek@example.com"
        var a = try ChatGPTSignIn(account: account, pending: "ignored", hostID: "urn:uuid:test", consent: true)
        a.redirect = ChatGPTSignIn.redirect(port: 1)
        let text = a.url(.openAI).absoluteString
        #expect(text.contains("client_id=\(account.clientID)") && !text.contains("agent_name_hint"))
        #expect(text.contains("login_hint=ada%2Btrek@example.com") || text.contains("login_hint=ada%2Btrek%40example.com"), "a plus isn't a space")
        #expect(text.contains("id_token_hint=") && text.contains("prompt=consent"))
        // A registration that didn't finish is used again rather than made twice.
        #expect(try ChatGPTSignIn(account: nil, pending: "issued-before", hostID: "x").clientID == "issued-before")
    }

    @Test func theCallbackCountsOnlyForThisAttempt() throws {
        let a = try ChatGPTSignIn(account: nil, pending: nil, hostID: "x")
        func back(_ q: String) -> URL { URL(string: "http://127.0.0.1:1/auth/callback?\(q)")! }
        let ok = try a.read(back("code=c&state=\(a.state)&client_id=issued"))
        #expect(ok.code == "c" && ok.clientID == "issued")
        #expect(throws: PhoneProviderError.self) { try a.read(back("code=c&state=other&client_id=issued")) }
        #expect(throws: PhoneProviderError.self) { try a.read(back("code=c&state=\(a.state)")) }
        #expect(throws: PhoneProviderError.self) { try a.read(back("code=c&state=\(a.state)&client_id=dynamic_agent_client")) }
        #expect(throws: ChatGPTSignIn.Declined.self) { try a.read(back("error=access_denied&state=\(a.state)")) }
        let again = try ChatGPTSignIn(account: Self.account(id: "mine"), pending: nil, hostID: "x")
        #expect(throws: PhoneProviderError.self) { try again.read(back("code=c&state=\(again.state)&client_id=someone-elses")) }
    }

    @Test func theDevicesIdIsMadeOnceAndKept() {
        let v = Self.vault()
        let id = v.hostID()
        #expect(id?.hasPrefix("urn:uuid:") == true && v.hostID() == id)
        #expect(Self.vault().hostID() != id)
        v.box.remove("host")
    }

    // MARK: The ID token

    /// An issuer made for one test: its key, and tokens it signs.
    private struct Issuer {
        let key: SecKey
        let keys: Data

        init() throws {
            key = try #require(SecKeyCreateRandomKey([kSecAttrKeyType: kSecAttrKeyTypeRSA, kSecAttrKeySizeInBits: 2048] as CFDictionary, nil))
            // PKCS#1: SEQUENCE { INTEGER n, INTEGER e }; n is 257 bytes with its leading zero.
            let der = [UInt8](try #require(SecKeyCopyPublicKey(key).flatMap { SecKeyCopyExternalRepresentation($0, nil) }) as Data)
            let n = Data(der[9 ..< 265]), e = Data(der[267...])
            keys = try JSONSerialization.data(withJSONObject: ["keys": [["kty": "RSA", "kid": "k1", "n": Self.b64(n), "e": Self.b64(e)]]])
        }

        static func b64(_ d: Data) -> String {
            d.base64EncodedString().replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
        }

        func token(_ claims: [String: Any], header: [String: Any] = ["alg": "RS256", "kid": "k1"]) throws -> String {
            let head = Self.b64(try JSONSerialization.data(withJSONObject: header)) + "." + Self.b64(try JSONSerialization.data(withJSONObject: claims))
            let sig = try #require(SecKeyCreateSignature(key, .rsaSignatureMessagePKCS1v15SHA256, Data(head.utf8) as CFData, nil)) as Data
            return head + "." + Self.b64(sig)
        }
    }

    private static func claims(_ change: [String: Any?] = [:], issuer: String = "https://issuer.example") -> [String: Any] {
        var c: [String: Any] = ["iss": issuer, "aud": "client", "sub": "user-1", "nonce": "n", "email": "ada@example.com",
                                "iat": Date().timeIntervalSince1970, "exp": Date().timeIntervalSince1970 + 600]
        for (k, v) in change { c[k] = v }
        return c
    }

    @Test func anIDTokenIsReadOnlyWhenEverythingAboutItChecksOut() throws {
        let issuer = try Issuer()
        func check(_ token: String, keys: Data? = nil) throws -> IDToken {
            try IDToken.verify(token, keys: keys ?? issuer.keys, issuer: "https://issuer.example", audience: "client", nonce: "n")
        }
        let good = try issuer.token(Self.claims())
        #expect(try check(good) == IDToken(subject: "user-1", email: "ada@example.com", name: nil))
        #expect(try check(issuer.token(Self.claims(["aud": ["client", "other"], "azp": "client"]))).subject == "user-1")

        let wrong: [(String, [String: Any?])] = [
            ("issuer", ["iss": "https://elsewhere.example"]), ("audience", ["aud": "another"]), ("audience", ["aud": ["client", "other"]]),
            ("audience", ["azp": "another"]), ("expired", ["exp": Date().timeIntervalSince1970 - 120]), ("not yet valid", ["iat": Date().timeIntervalSince1970 + 600]),
            ("nonce", ["nonce": "another"]), ("nonce", ["nonce": nil]), ("subject", ["sub": ""]),
        ]
        for (why, change) in wrong {
            let token = try issuer.token(Self.claims(change))
            #expect(throws: IDToken.Refused(why), "\(change)") { try check(token) }
        }
        // Another's key, words changed after signing, and the algorithms that sign nothing.
        #expect(throws: IDToken.Refused("signature")) { try check(good, keys: try Issuer().keys) }
        var parts = good.split(separator: ".").map(String.init)
        parts[1] = Issuer.b64(try JSONSerialization.data(withJSONObject: Self.claims(["sub": "someone-else"])))
        let changed = parts.joined(separator: ".")
        #expect(throws: IDToken.Refused("signature")) { try check(changed) }
        for alg in ["none", "HS256"] {
            let token = try issuer.token(Self.claims(), header: ["alg": alg, "kid": "k1"])
            #expect(throws: IDToken.Refused("algorithm")) { try check(token) }
        }
        let unknown = try issuer.token(Self.claims(), header: ["alg": "RS256", "kid": "k2"])
        #expect(throws: IDToken.Refused("unknown key")) { try check(unknown) }
    }

    // MARK: Signing in

    nonisolated private static func json(_ o: [String: Any]) -> String { String(decoding: (try? JSONSerialization.data(withJSONObject: o)) ?? Data(), as: UTF8.self) }

    @Test func aSignInIsKeptOnlyOnceItsChecked() async throws {
        let host = Self.place(), vault = Self.vault(), issuer = try Issuer()
        let attempt = try { var a = try ChatGPTSignIn(account: nil, pending: nil, hostID: "x"); a.redirect = ChatGPTSignIn.redirect(port: 9); return a }()
        let good = try issuer.token(Self.claims(["aud": "issued", "nonce": attempt.nonce], issuer: "https://\(host)"))
        let forged = try issuer.token(Self.claims(["aud": "issued", "nonce": "another"], issuer: "https://\(host)"))
        let access = Self.made("access"), keys = String(decoding: issuer.keys, as: UTF8.self)
        let serve: @Sendable (String) -> Void = { idToken in
            let answer = Self.json(["access_token": access, "refresh_token": "r1", "id_token": idToken, "expires_in": 3600, "scope": ChatGPTSignIn.scopes.joined(separator: " ")])
            StubWeb.on(host) { req, web in
                if req.url?.path() == "/jwks" { return web.respond(body: keys) }
                let form = web.form
                #expect(form["client_id"] == "issued" && form["code"] == "c" && form["code_verifier"] == attempt.verifier)
                #expect(form["redirect_uri"] == attempt.redirect && form["resource"] == ChatGPTEndpoints.resource && form["client_secret"] == nil)
                web.respond(body: answer)
            }
        }
        let callback = URL(string: "\(attempt.redirect)?code=c&state=\(attempt.state)&client_id=issued")!
        let service = Self.service(host, vault)
        serve(forged)
        await #expect(throws: PhoneProviderError.self) { try await service.finish(attempt, callback: callback) }
        #expect(vault.accounts().isEmpty && vault.pending == "issued", "nothing kept but the client to try again as")
        serve(good)
        let a = try await service.finish(attempt, callback: callback)
        #expect(a.ready && a.email == "ada@example.com" && vault.active()?.id == "issued" && vault.pending == nil)

        // Signing in again as somebody else changes nothing.
        let again = try { var x = try ChatGPTSignIn(account: a, pending: nil, hostID: "x"); x.redirect = attempt.redirect; return x }()
        let other = try issuer.token(Self.claims(["aud": "issued", "nonce": again.nonce, "sub": "user-2"], issuer: "https://\(host)"))
        StubWeb.on(host) { req, web in
            web.respond(body: req.url?.path() == "/jwks" ? keys : Self.json(["access_token": "another", "id_token": other, "expires_in": 60]))
        }
        await #expect(throws: PhoneProviderError.self) { try await service.finish(again, callback: URL(string: "\(again.redirect)?code=c&state=\(again.state)")!) }
        #expect(vault.account("issued")?.accessToken == access)
        vault.forget("issued")
    }

    /// One login, two workspaces: OpenAI's answer doesn't say which one an account is.
    @Test func aRemovedAccountsThreadsGoToNoOtherAccountOfTheSameLogin() async throws {
        let host = Self.place(), vault = Self.vault(), issuer = try Issuer(), service = Self.service(host, vault), keys = String(decoding: issuer.keys, as: UTF8.self)
        let work = Self.account(id: "work"), own = Self.account(id: "own")
        for a in [work, own] { vault.save(a) }
        vault.setActive(work.id)
        let thread = PhoneAgents.pinned(PhoneAgents.chatGPT, vault)
        #expect(thread == PhoneAgents.chatGPT("work"))
        vault.forget(work.id)
        // The one that stayed, signed in to again; then one more of that login.
        for (known, client) in [(own, "own"), (nil, "third")] as [(ChatGPTAccount?, String)] {
            let attempt = try { var a = try ChatGPTSignIn(account: known, pending: nil, hostID: "x"); a.redirect = ChatGPTSignIn.redirect(port: 9); return a }()
            let token = try issuer.token(Self.claims(["aud": client, "nonce": attempt.nonce], issuer: "https://\(host)"))
            let answer = Self.json(["access_token": Self.made("access"), "id_token": token, "expires_in": 3600, "scope": ChatGPTSignIn.scopes.joined(separator: " ")])
            StubWeb.on(host) { req, web in web.respond(body: req.url?.path() == "/jwks" ? keys : answer) }
            let a = try await service.finish(attempt, callback: URL(string: "\(attempt.redirect)?code=c&state=\(attempt.state)&client_id=\(client)")!)
            #expect(a.id == client && a.subject == work.subject && a.ready)
            #expect(PhoneAgents.pinned(thread, vault) == thread, "\(client)")
        }
        for a in vault.accounts() { vault.forget(a.id) }
    }

    @Test func aSignInWithoutPlanUseRunsNothing() {
        let v = Self.vault(), a = Self.account(plan: false)
        v.save(a)
        #expect(a.signedIn && !a.ready && v.active() == nil)
        v.forget(a.id)
    }

    /// Signed in to a work and a personal account, one ending never moves turns to the other.
    @Test func anotherAccountsPlanIsNeverSpentUnasked() {
        let v = Self.vault(), work = Self.account(id: "work"), own = Self.account(id: "own")
        v.save(work)
        v.save(own)
        v.setActive(work.id)
        v.settle(own.id)
        #expect(v.active()?.id == work.id, "one more account doesn't take new threads over")
        var ended = work
        ended.clearTokens()
        v.save(ended)
        #expect(v.active() == nil && v.last()?.id == work.id, "not the other one, and it's the one to sign in to again")
        v.forget(work.id)
        #expect(v.active() == nil)
        v.settle(own.id)
        #expect(v.active()?.id == own.id, "signing in to it when none can run is choosing it")
        v.forget(own.id)
    }

    /// The account is taken off the list while its page is still open.
    @Test func aLateSignInCannotBringBackARemovedAccount() async throws {
        let issuer = try Issuer(), keys = String(decoding: issuer.keys, as: UTF8.self)
        for (removed, told) in [(false, true), (true, true), (true, false)] {
            let host = Self.place(), vault = Self.vault(), refresh = Self.made("refresh"), revoked = Box<[String]>([])
            var a = Self.account()
            a.clearTokens()
            vault.save(a)
            let attempt = try { var x = try ChatGPTSignIn(account: a, pending: nil, hostID: "x"); x.redirect = ChatGPTSignIn.redirect(port: 9); return x }()
            let id = try issuer.token(Self.claims(["aud": a.id, "nonce": attempt.nonce], issuer: "https://\(host)"))
            let answer = Self.json(["access_token": Self.made("access"), "refresh_token": refresh, "id_token": id, "expires_in": 3600])
            StubWeb.on(host) { req, web in
                switch req.url?.path() {
                case "/jwks": web.respond(body: keys)
                case "/revoke":
                    revoked.value += [web.form["token"] ?? "", web.form["client_id"] ?? ""]
                    web.respond(status: told ? 200 : 400, body: "")
                default: web.respond(body: answer)
                }
            }
            let service = Self.service(host, vault), callback = URL(string: "\(attempt.redirect)?code=c&state=\(attempt.state)")!
            if removed {
                vault.forget(a.id)
                await #expect { try await service.finish(attempt, callback: callback) } throws: {
                    $0.localizedDescription.contains("removed") && $0.localizedDescription.contains("disconnect Trek in ChatGPT's settings") == !told
                }
                #expect(vault.account(a.id) == nil && Array(revoked.value.prefix(2)) == [refresh, a.id], "and what came is ended at OpenAI")
            } else {
                #expect(try await service.finish(attempt, callback: callback).signedIn)
                #expect(vault.account(a.id)?.refreshToken == refresh && revoked.value.isEmpty)
            }
            vault.forget(a.id)
        }
    }

    /// Signing in again to an account that's signed in, and Sign Out before that has ended.
    @Test func aSignOutWhileASignInEndsHolds() async throws {
        let issuer = try Issuer(), keys = String(decoding: issuer.keys, as: UTF8.self)
        let host = Self.place(), vault = Self.vault(), a = Self.account(), late = Self.made("late"), revoked = Box<[String]>([])
        vault.save(a)
        let service = Self.service(host, vault)
        let attempt = try { var x = try ChatGPTSignIn(account: a, pending: nil, hostID: "x"); x.redirect = ChatGPTSignIn.redirect(port: 9); return x }()
        let id = try issuer.token(Self.claims(["aud": a.id, "nonce": attempt.nonce], issuer: "https://\(host)"))
        let answer = Self.json(["access_token": Self.made("access"), "refresh_token": late, "id_token": id, "expires_in": 3600])
        StubWeb.on(host) { req, web in
            switch req.url?.path() {
            case "/jwks": web.respond(body: keys)
            case "/revoke":
                revoked.value.append(web.form["token"] ?? "")
                web.respond(body: "")
            default:
                // Its answer comes once the account is signed out.
                nonisolated(unsafe) let web = web
                Task {
                    _ = try? await service.signOut(a.id)
                    web.respond(body: answer)
                }
            }
        }
        let callback = URL(string: "\(attempt.redirect)?code=c&state=\(attempt.state)")!
        await #expect { try await service.finish(attempt, callback: callback) } throws: { $0.localizedDescription.contains("signed out") }
        #expect(vault.account(a.id)?.signedIn == false && revoked.value == [a.refreshToken ?? "", late], "and what came is ended at OpenAI")
        // Signed in to afterwards, it's in again.
        StubWeb.on(host) { req, web in web.respond(body: req.url?.path() == "/jwks" ? keys : answer) }
        #expect(try await service.finish(attempt, callback: callback).signedIn)
        vault.forget(a.id)
    }

    @MainActor @Test func aSignOutTheKeychainRefusedIsSaidAndCanBeTriedAgain() async {
        let host = Self.place(), vault = Self.vault(), a = Self.account(), told = Counter()
        vault.save(a)
        StubWeb.on(host) { _, web in
            told.add()
            web.respond(body: "")
        }
        let accounts = ChatGPTAccounts(service: Self.service(host, vault))
        await KeychainRefusal.$services.withValue([vault.box.service]) { await accounts.signOut(a) }
        #expect(accounts.note?.contains("Try again") == true && accounts.leaving.isEmpty && told.value == 0)
        #expect(accounts.all.first?.signedIn == true && vault.account(a.id)?.refreshToken == a.refreshToken, "still signed in, and shown so")
        await accounts.signOut(a)
        #expect(accounts.note == nil && accounts.all.first?.signedIn == false && told.value == 1)
        // Then off the list, which the Keychain can refuse too.
        let out = accounts.all[0]
        KeychainRefusal.$services.withValue([vault.box.service]) { accounts.forget(out) }
        #expect(accounts.note?.contains("Try again") == true && accounts.all.count == 1)
        accounts.forget(out)
        #expect(accounts.note == nil && accounts.all.isEmpty && vault.account(a.id) == nil)
    }

    // MARK: Tokens

    @Test func aTokenIsRenewedOnceHoweverManyAsk() async throws {
        let host = Self.place(), vault = Self.vault(), a = Self.account(expires: 30), count = Counter()
        vault.save(a)
        let fresh = Self.made("access"), used = a.refreshToken
        StubWeb.on(host) { _, web in
            count.add()
            let form = web.form
            #expect(form["grant_type"] == "refresh_token" && form["refresh_token"] == used && form["resource"] == ChatGPTEndpoints.resource)
            web.respond(body: Self.json(["access_token": fresh, "refresh_token": "next", "expires_in": 3600]))
        }
        let service = Self.service(host, vault)
        let asking = (0..<8).map { _ in Task { try await service.token(for: a.id) } }
        var got: Set<String> = []
        for t in asking { got.insert(try await t.value) }
        #expect(got == [fresh] && count.value == 1, "a refresh token is good once")
        let kept = vault.account(a.id)
        #expect(kept?.refreshToken == "next" && kept?.ready == true, "the scopes stay when they aren't named")
        // Refused by the API though its date is good: renewed. An old refusal isn't.
        #expect(try await service.token(for: a.id, refused: "an older one") == fresh && count.value == 1)
        vault.forget(a.id)
    }

    @Test func OpenAIsNotYetIsHeededWhileTheTokenStillWorks() async throws {
        let host = Self.place(), vault = Self.vault()
        var a = Self.account(expires: 60)
        a.refreshAfter = Date().addingTimeInterval(30)
        vault.save(a)
        #expect(try await Self.service(host, vault).token(for: a.id) == a.accessToken)
        #expect(!StubWeb.requested(host))
        vault.forget(a.id)
    }

    @Test func aFinishedSignInEndsHereAndAPassingFaultDoesnt() async throws {
        let host = Self.place(), vault = Self.vault(), a = Self.account(expires: 1)
        vault.save(a)
        let service = Self.service(host, vault)
        StubWeb.on(host) { _, web in web.respond(status: 500, body: "{}") }
        await #expect(throws: PhoneProviderError.self) { try await service.token(for: a.id) }
        #expect(vault.account(a.id)?.signedIn == true, "a server's bad moment signs nobody out")
        StubWeb.on(host) { _, web in web.respond(status: 400, body: #"{"error":{"code":"refresh_token_reused"}}"#) }
        await #expect(throws: PhoneProviderError.self) { try await service.token(for: a.id) }
        let kept = vault.account(a.id)
        #expect(kept != nil && kept?.signedIn == false && kept?.email == a.email, "kept to sign in to again")
        vault.forget(a.id)
    }

    @Test func signingOutTellsOpenAIAndClearsTheTokensWhateverItSays() async throws {
        for (status, confirmed, tries) in [(200, true, 1), (503, false, 3), (400, false, 1)] {
            let host = Self.place(), vault = Self.vault(), a = Self.account(), count = Counter()
            vault.save(a)
            StubWeb.on(host) { req, web in
                count.add()
                #expect(req.url?.path() == "/revoke" && web.form["token"] == a.refreshToken && web.form["token_type_hint"] == "refresh_token")
                web.respond(status: status, body: "")
            }
            #expect(try await Self.service(host, vault).signOut(a.id) == confirmed, "\(status)")
            let kept = vault.account(a.id)
            #expect(count.value == tries && kept?.signedIn == false && kept?.refreshToken == nil && kept?.idToken == nil)
            vault.forget(a.id)
        }
    }

    /// Nothing runs on a token being given up, and a sign-in that comes back meanwhile stays.
    @Test func signingOutStopsItsUseAtOnceAndLeavesANewSignInAlone() async throws {
        let host = Self.place(), vault = Self.vault(), a = Self.account()
        vault.save(a)
        let seen = Counter()
        StubWeb.on(host) { _, web in
            if vault.account(a.id)?.signedIn == false { seen.add() }
            var again = a
            again.refreshToken = "new"
            vault.save(again)
            web.respond(body: "")
        }
        #expect(try await Self.service(host, vault).signOut(a.id))
        #expect(seen.value == 1, "cleared before OpenAI is told")
        #expect(vault.account(a.id)?.refreshToken == "new")
        vault.forget(a.id)
    }

    @Test func aRenewalAheadOfTimeThatFailsLeavesTheTokenInUse() async throws {
        let host = Self.place(), vault = Self.vault(), a = Self.account(expires: 90)
        vault.save(a)
        StubWeb.on(host) { _, web in web.respond(status: 500, body: "{}") }
        let service = Self.service(host, vault)
        #expect(try await service.token(for: a.id) == a.accessToken)
        await #expect(throws: PhoneProviderError.self, "but not once it was refused") { try await service.token(for: a.id, refused: a.accessToken) }
        vault.forget(a.id)
    }

    @Test func aClientOpenAIForgotIsntAskedWithAgain() async throws {
        let host = Self.place(), vault = Self.vault(), a = Self.account(expires: 1)
        vault.save(a)
        StubWeb.on(host) { _, web in web.respond(status: 401, body: #"{"error":"invalid_client"}"#) }
        await #expect(throws: PhoneProviderError.self) { try await Self.service(host, vault).token(for: a.id) }
        #expect(vault.accounts().isEmpty)
    }

    @Test func onlyModelsMeantToBeShownAreListed() {
        let list = #"{"models":[{"slug":"gpt-6","display_name":"GPT-6","visibility":"list","supported_reasoning_levels":[{"effort":"high"},{"effort":"low"}]},{"slug":"x","visibility":"hide"},{"slug":"gpt-6-mini","visibility":"list"}]}"#
        let models = ChatGPTService.models(from: Data(list.utf8))
        #expect(models.map(\.id) == ["gpt-6", "gpt-6-mini"] && models[0].label == "GPT-6" && models[0].efforts == ["low", "high"] && models[1].efforts == nil)
    }

    // MARK: The wire

    @Test func aRequestCarriesTheConversationAndNothingThePlanRefuses() throws {
        let call = PhoneToolCall(id: "c1", name: "web_fetch", arguments: "{}")
        let kept = ResponsesProvider.Kept(account: "me", model: "gpt-6", items: [
            ["type": "reasoning", "encrypted_content": "sealed"], ["type": "function_call", "call_id": "c1", "name": "web_fetch", "arguments": "{}"]])
        let messages = [PhoneMessage(role: .user, text: "look", pictures: [(Data([1, 2]), "image/png")]),
                        PhoneMessage(role: .assistant, text: "", raw: kept.raw, calls: [call]), .toolResult(call, output: "page")]
        func body(_ account: String, _ model: String) -> [String: Any] {
            ResponsesProvider.body(account: account, model: model, effort: "high", system: "Be brief.", messages: messages, tools: PhoneTools.all)
        }
        let b = body("me", "gpt-6")
        #expect(Set(b.keys) == ["model", "instructions", "input", "store", "stream", "include", "reasoning", "tools"], "no field the route refuses")
        #expect(b["store"] as? Bool == false && b["stream"] as? Bool == true && b["instructions"] as? String == "Be brief.")
        let tools = try #require(b["tools"] as? [[String: Any]])
        #expect(tools.count == 1 && tools[0]["type"] as? String == "namespace" && (tools[0]["tools"] as? [[String: Any]])?.count == PhoneTools.all.count)
        let input = try #require(b["input"] as? [[String: Any]])
        #expect(input.map { $0["type"] as? String } == ["message", "reasoning", "function_call", "function_call_output"])
        #expect(!input.contains { ["system", "developer"].contains($0["role"] as? String) })
        #expect(((input[0]["content"] as? [[String: Any]])?[1]["image_url"] as? String) == "data:image/png;base64,AQI=")
        // Sealed reasoning is for the account and model that wrote it.
        for (account, model) in [("another", "gpt-6"), ("me", "gpt-6-mini")] {
            #expect((body(account, model)["input"] as? [[String: Any]])?.map { $0["type"] as? String } == ["message", "function_call", "function_call_output"])
        }
        // An answer from another provider: its words and calls, in this wire's shape.
        let foreign = ResponsesProvider.input(PhoneMessage(role: .assistant, text: "hm", calls: [call]), account: "me", model: "gpt-6")
        #expect(foreign.map { $0["type"] as? String } == ["message", "function_call"] && foreign[1]["namespace"] as? String == "trek")
    }

    @Test func theStreamGivesWordsCallsAndTheWholeAnswer() throws {
        var s = ResponsesStream(account: "me", model: "gpt-6")
        var out: [PhoneEvent] = []
        for line in [#"{"type":"response.reasoning_summary_text.delta","delta":"Hm"}"#, #"{"type":"response.output_text.delta","delta":"Hi"}"#,
                     #"{"type":"response.output_item.done","output_index":0,"item":{"type":"message","content":[{"type":"output_text","text":"Hi"}]}}"#,
                     #"{"type":"response.output_item.done","output_index":1,"item":{"type":"function_call","call_id":"c1","namespace":"trek","name":"web_fetch","arguments":"{\"url\":\"u\"}"}}"#,
                     #"{"type":"response.completed","response":{"usage":{"input_tokens":7,"output_tokens":3}}}"#] { out += try s.take(line) }
        var text = "", thought = "", calls: [PhoneToolCall] = [], raw: String?, tokens = (0, 0)
        for e in out {
            switch e {
            case .text(let t): text += t
            case .reasoning(let t): thought += t
            case .toolCall(let c): calls.append(c)
            case .done(let r, let i, let o, _): raw = r; tokens = (i, o)
            default: break
            }
        }
        #expect(text == "Hi" && thought == "Hm" && calls.map(\.id) == ["c1"] && calls.first?.name == "web_fetch" && tokens == (7, 3) && s.completed)
        #expect(raw.flatMap(ResponsesProvider.Kept.init)?.items.count == 2)
        var cut = ResponsesStream(account: "me", model: "gpt-6")
        #expect(throws: PhoneProviderError.self) { try cut.take(#"{"type":"response.incomplete","response":{"incomplete_details":{"reason":"max_output_tokens"}}}"#) }
        #expect(throws: PhoneProviderError.self) { try cut.take(#"{"type":"response.failed","response":{"error":{"code":"server_error","message":"no"}}}"#) }
    }

    private static func collect(_ p: ResponsesProvider) async throws -> String {
        var text = ""
        for try await e in p.answer(model: "gpt-6", effort: nil, system: "", messages: [PhoneMessage(role: .user, text: "q")]) { if case .text(let t) = e { text += t } }
        return text
    }

    @Test func aRefusedTokenIsRenewedOnceAndTheLimitIsSaid() async throws {
        let host = Self.place(), asked = Counter(), limits = Seen()
        let stream = "data: {\"type\":\"response.output_text.delta\",\"delta\":\"ok\"}\n\ndata: {\"type\":\"response.completed\",\"response\":{}}\n\n"
        StubWeb.on(host) { req, web in
            asked.add()
            if req.value(forHTTPHeaderField: "Authorization") == "Bearer old" { return web.respond(status: 401, body: "{}") }
            web.respond(body: stream)
        }
        let p = ResponsesProvider(account: "me", endpoint: URL(string: "https://\(host)/v1/responses")!, token: { $0 == nil ? "old" : "new" },
                                  session: StubWeb.session(), pause: { _ in }, limited: { limits.add($0) })
        #expect(try await Self.collect(p) == "ok" && asked.value == 2 && limits.all == [false])
        StubWeb.on(host) { _, web in web.respond(status: 429, body: #"{"error":{"code":"subscription_sharing_usage_limit_exceeded","message":"x"}}"#) }
        await #expect { try await Self.collect(p) } throws: { $0.localizedDescription.hasPrefix("Usage limit reached") }
        #expect(limits.all == [false, true])
        // Busy: tried again, then said. A stream that stops half way isn't an answer.
        asked.reset()
        StubWeb.on(host) { _, web in asked.add(); web.respond(status: 503, body: "{}") }
        await #expect(throws: PhoneProviderError.self) { try await Self.collect(p) }
        #expect(asked.value == 3)
        StubWeb.on(host) { _, web in web.respond(body: "data: {\"type\":\"response.output_text.delta\",\"delta\":\"half\"}\n\n") }
        await #expect(throws: PhoneProviderError.self) { try await Self.collect(p) }
    }

    // MARK: The way back

    private static func ask(_ url: String, host: String? = nil) async throws -> (Int, String?) {
        let session = URLSession(configuration: .ephemeral)
        var req = URLRequest(url: URL(string: url)!, timeoutInterval: 5)
        if let host { req.setValue(host, forHTTPHeaderField: "Host") }
        let (_, response) = try await session.data(for: req, delegate: StayPut())
        let http = try #require(response as? HTTPURLResponse)
        return (http.statusCode, http.value(forHTTPHeaderField: "Location"))
    }

    @Test func theListenerTakesThisSignInsAnswerAndNoOther() async throws {
        let l = LoopbackListener(path: "/auth/callback", then: LoopbackSignIn.closing) { OAuthCallback($0)["state"] == "mine" }
        let port = try await l.start()
        let base = "http://127.0.0.1:\(port)"
        #expect(try await Self.ask("\(base)/auth/callback?code=c&state=theirs").0 == 404)
        #expect(try await Self.ask("\(base)/elsewhere?code=c&state=mine").0 == 404)
        #expect(LoopbackListener.request("GET /auth/callback?state=mine HTTP/1.1\r\nHost: evil.example\r\n\r\n", port: port) == nil, "a page elsewhere that points its name here")
        #expect(LoopbackListener.request("POST /auth/callback?state=mine HTTP/1.1\r\nHost: 127.0.0.1:\(port)\r\n\r\n", port: port) == nil)
        #expect(await l.arrived() == nil)
        let answer = try await Self.ask("\(base)/auth/callback?code=c&state=mine")
        #expect(answer.0 == 302 && answer.1 == LoopbackSignIn.closing.absoluteString, "and the code isn't in where it goes")
        #expect(OAuthCallback(try await l.callback())["code"] == "c")
        l.stop()
    }

    @Test func theListenerComesBackAtItsPort() async throws {
        let l = LoopbackListener(path: "/cb", then: LoopbackSignIn.closing) { _ in true }
        let port = try await l.start()
        l.revive()
        try await Task.sleep(for: .seconds(1))
        #expect(try await Self.ask("http://127.0.0.1:\(port)/cb?code=c").0 == 302)
        l.stop()
        let gone = LoopbackListener(path: "/cb", then: LoopbackSignIn.closing) { _ in true }
        _ = try await gone.start()
        let waiting = Task { try await gone.callback() }
        gone.stop()
        await #expect(throws: CancellationError.self) { try await waiting.value }
    }
}

nonisolated final class Counter: @unchecked Sendable {
    private let lock = NSLock()
    private var n = 0
    var value: Int { lock.withLock { n } }
    func add() { lock.withLock { n += 1 } }
    func reset() { lock.withLock { n = 0 } }
}

nonisolated private final class Seen: @unchecked Sendable {
    private let lock = NSLock()
    private var list: [Bool] = []
    var all: [Bool] { lock.withLock { list } }
    func add(_ b: Bool) { lock.withLock { list.append(b) } }
}

nonisolated extension StubWeb {
    /// What was posted (a URLProtocol is handed a stream, not the body).
    var posted: Data {
        if let d = request.httpBody { return d }
        guard let s = request.httpBodyStream else { return Data() }
        s.open()
        defer { s.close() }
        var out = Data(), buffer = [UInt8](repeating: 0, count: 4096)
        while s.hasBytesAvailable {
            let n = s.read(&buffer, maxLength: buffer.count)
            guard n > 0 else { break }
            out.append(contentsOf: buffer[0 ..< n])
        }
        return out
    }

    var form: [String: String] {
        var c = URLComponents()
        c.percentEncodedQuery = String(decoding: posted, as: UTF8.self)
        return (c.queryItems ?? []).reduce(into: [:]) { $0[$1.name] = $1.value }
    }
}
