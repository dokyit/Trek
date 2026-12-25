import Foundation
import Testing
@testable import Trek

/// Signing in to services and having several accounts of one (docs/PHONE_STANDALONE.md,
/// "Accounts"): which account is which, the tokens renewed once at a time, limits and usage.
/// Every token and key is made here as the test runs; every service is `StubWeb`.
@MainActor
@Suite(.serialized)
struct PhoneAccountsTests {
    nonisolated private static func made(_ what: String) -> String { "made-\(what)-\(UUID().uuidString.lowercased())" }
    nonisolated private static func json(_ o: Any) -> String { String(decoding: (try? JSONSerialization.data(withJSONObject: o)) ?? Data(), as: UTF8.self) }
    private static func slot(_ provider: String) -> String { "\(provider)#t\(UUID().uuidString.prefix(8).lowercased())" }

    private static func drop(_ names: String...) {
        for n in names {
            SignIns.forget(n)
            PhoneKeys.remove(n)
            PhoneModelLists.forget(n)
            AccountLabels.set(nil, for: n)
        }
    }

    nonisolated private static let kilo = "uts.kiloapps.io", gateway = "ai-gateway.kilo.ai"

    nonisolated private static func issued(_ run: String, _ refresh: String?, profile: String = "p", expires: Int = 600) -> String {
        var o: [String: Any] = ["issued_tokens": [["scope": KiloSignIn.run, "access_token": run, "expires_in": expires],
                                                  ["scope": KiloSignIn.read, "access_token": profile, "expires_in": expires]]]
        o["refresh_token"] = refresh
        return json(o)
    }

    // MARK: Which is which

    /// Never the plain name, free or not: an account removed before had it, and its threads do.
    @Test func everyNewAccountGetsANameNobodyHad() {
        #expect(AccountKey.next(for: "openrouter", taken: []) != "openrouter")
        let second = AccountKey.next(for: "openrouter", taken: ["openrouter"])
        #expect(second.hasPrefix("openrouter#") && AccountKey.base(second) == "openrouter" && AccountKey.slot(second)?.isEmpty == false)
        let later = AccountKey.next(for: "openrouter", taken: ["openrouter", second], now: Date().addingTimeInterval(60))
        #expect(second < later, "oldest first")
        #expect(PhoneCatalog.provider(agent: "direct:\(second)")?.id == "openrouter")
        #expect(AgentLogo.asset("direct:\(second)") == AgentLogo.asset("direct:openrouter"))
    }

    @Test func anAccountIsCalledWhatTheUserSaysThenWhoItIs() {
        var a = PhoneAccount(name: "kilo", provider: "kilo"), b = PhoneAccount(name: "kilo#a", provider: "kilo", who: "ada@example.com", signedIn: true)
        #expect(a.title(among: [a]) == "Kilo" && a.title(among: [b, a]) == "Kilo 1" && b.title(among: [a, b]) == "ada@example.com")
        b.who = nil
        #expect(b.title(among: [a, b]) == "Kilo 2")
        var c = ChatGPTAccount(clientID: "c1", subject: "s"), d = ChatGPTAccount(clientID: "c2", subject: "t")
        #expect(c.label(among: [c]) == "ChatGPT" && d.label(among: [d, c]) == "ChatGPT 2")
        (c.email, d.email) = ("ada@example.com", "ada@example.com")
        #expect(c.label(among: [c, d]) == "ada@example.com · c1")
        a.label = "Work"
        #expect(a.title(among: [a, b]) == "Work")
        let name = Self.slot("kilo")
        AccountLabels.set("  \(String(repeating: "x", count: 40)) ", for: name)
        #expect(AccountLabels.label(name)?.count == AccountLabels.longest)
        AccountLabels.set("  ", for: name)
        #expect(AccountLabels.label(name) == nil)
        #expect(AccountLabels.short("ada@example.com") == "ada" && AccountLabels.short("A very long account name") == "A very long a…")
    }

    @Test func eachAccountIsAnAgentWithItsOwnKeyAndTheChosenOneIsFirst() {
        let one = Self.slot("groq"), two = "\(one)z", keys = (Self.made("key"), Self.made("key"))
        PhoneKeys.save(keys.0, for: one)
        PhoneKeys.save(keys.1, for: two)
        for n in [one, two] { PhoneModelLists.store([ModelOption(id: "llama", label: "Llama")], for: n) }
        AccountLabels.set("Second", for: two)
        AccountDefaults.set(two, for: "groq")
        let mine = PhoneAccount.of("groq").filter { [one, two].contains($0.name) }
        #expect(mine.map(\.name) == [two, one] && mine[0].label == "Second")
        let agents = PhoneAgents.available().filter { ["direct:\(one)", "direct:\(two)"].contains($0.key) }
        #expect(agents.map(\.key) == ["direct:\(two)", "direct:\(one)"] && agents[0].account == "Second")
        #expect((PhoneAgents.provider(for: "direct:\(one)") as? OpenAIChatProvider)?.key == keys.0)
        #expect((PhoneAgents.provider(for: "direct:\(two)") as? OpenAIChatProvider)?.key == keys.1)
        AccountDefaults.set(nil, for: "groq")
        Self.drop(one, two)
        #expect(PhoneAgents.provider(for: "direct:\(one)") == nil)
    }

    @Test func theMenuShowsAServiceOnceHoweverManyAccounts() {
        func agent(_ key: String, _ account: String?) -> AgentOption {
            var a = AgentOption(key: key, name: "S", defaultModel: nil, models: [])
            a.account = account
            return a
        }
        let groups = AgentGroup.of([agent("phone:chatgpt#a", "Work"), agent("direct:groq", nil), agent("phone:chatgpt#b", "Own")])
        #expect(groups.map(\.id) == ["phone:chatgpt", "direct:groq"] && groups[0].agents.map(\.key) == ["phone:chatgpt#a", "phone:chatgpt#b"])
    }

    @Test func aYesIsToTheCompanyWhicheverAccountItsOn() {
        let one = SharingRecipient.onPhone(key: "direct:kilo", name: "Kilo"), two = SharingRecipient.onPhone(key: "direct:kilo#a", name: "Kilo")
        #expect(one.id == two.id && one.company == "Kilo")
        let words = SharingWords(one, machine: "")
        #expect(words.computer.contains("on your Kilo account") && words.agent.contains("the company that runs the model"))
        #expect(SharingRecipient.onPhone(key: "phone:chatgpt#a", name: "ChatGPT").chatGPT)
        let router = SharingRecipient.onPhone(key: "direct:openrouter", name: "OpenRouter")
        #expect(router.id != "phone:openrouter" && SharingRecipient.label(id: router.id) == SharingRecipient.label(id: "phone:openrouter"), "asked again, now that it says who it's passed to")
        for p in PhoneCatalog.providers { #expect(SharingRecipient.onPhone(key: p.agentKey, name: p.name).company != nil, "\(p.id) says whose it is") }
    }

    // MARK: The list

    @Test func everyServiceHasItsLogoAndAWayIn() {
        #expect(PhoneCatalog.subscriptions.map(\.id) == ["openrouter", "mistral", "huggingface", "kimi-code", "minimax", "opencode-go", "ollama-cloud", "kilo", "nanogpt"])
        for p in PhoneCatalog.providers {
            #expect(AgentLogo.asset(p.agentKey) != nil, "\(p.id)")
            #expect(p.signsIn || p.takesKey, "\(p.id)")
            #expect(PhoneUsage.page(p.id) != nil, "\(p.id)")
            #expect(p.baseURL.hasPrefix("https://"), "\(p.id)")
        }
        #expect(PhoneCatalog.userAgent.hasPrefix("Trek/"))
        for plan in ComputerPlan.all { #expect(AgentLogo.asset(plan.id) != nil, "\(plan.id)") }
    }

    @Test func aComputersSignInIsAskedForByTheAgentsKeyAlone() {
        let o = ClientMessage.agentSignIn(agent: "claude-code").json(id: "7")
        #expect(o["type"] as? String == "agent_sign_in" && o["agent"] as? String == "claude-code" && o["id"] as? String == "7" && o.count == 3)
        #expect(MacFeature.agentSignIn.rawValue == "agent_sign_in")
    }

    @Test func eachPlansListIsReadAsItComes() {
        func read(_ provider: String, _ list: [[String: Any]]) -> [ModelOption] { PhoneCatalog.models(from: Data(Self.json(["data": list]).utf8), provider: provider) }
        let go = read("opencode-go", [["id": "glm-5", "name": "GLM 5", "type": "chat", "capabilities": ["reasoning": ["effort": ["none", "low", "high"]]]],
                                      ["id": "embed", "name": "E", "type": "embedding"]])
        #expect(go.map(\.label) == ["GLM 5"] && go[0].efforts == ["low", "high"])
        let kilo = read("kilo", [["id": "a/b", "name": "A: B", "supported_parameters": ["reasoning"], "opencode": ["reasoning_options": [["type": "effort", "values": ["high", "low"]]]]],
                                 ["id": "a/c", "name": "A: C", "supported_parameters": ["tools"]]])
        #expect(kilo.map(\.id) == ["a/b", "a/c"] && kilo[0].efforts == ["low", "high"] && kilo[1].efforts == nil)
        #expect(read("minimax", [["id": "MiniMax-M4"], ["id": "speech-3"]]).map(\.label) == ["MiniMax M4"])
        #expect(read("nanogpt", [["id": "x", "name": "X", "reasoning": ["supported_efforts": ["high"]]]]).first?.efforts == ["high"])
    }

    // MARK: Signing in

    @Test func kilosSignInAsksForWhatItsDocsSayAndTakesNoOthersAnswer() throws {
        var a = try SignInAttempt(KiloSignIn())
        a.redirect = SignInAttempt.redirect(port: 50_000)
        let q = Dictionary(uniqueKeysWithValues: (URLComponents(url: a.url(), resolvingAgainstBaseURL: false)?.queryItems ?? []).map { ($0.name, $0.value ?? "") })
        #expect(a.url().host() == Self.kilo && q["client_id"] == "https://trekdesktop.com/.well-known/oauth-cimd" && q["client_secret"] == nil)
        #expect(q["resource"] == "https://ai-gateway.kilo.ai" && q["code_challenge"] == OpenRouterSignIn.challenge(a.verifier) && q["code_challenge_method"] == "S256")
        #expect(!a.url().absoluteString.contains(a.verifier))
        let back = "\(a.redirect)?code=c&state=\(a.state)"
        #expect(try a.code(URL(string: "\(back)&iss=https://uts.kiloapps.io")!) == "c")
        #expect(throws: PhoneProviderError.self) { try a.code(URL(string: back)!) }
        #expect(throws: PhoneProviderError.self) { try a.code(URL(string: "\(back)&iss=https://evil.example")!) }
        #expect(throws: PhoneProviderError.self) { try a.code(URL(string: "\(a.redirect)?code=c&state=x&iss=https://uts.kiloapps.io")!) }
    }

    @Test func signingInAgainIsTheSameAccountAndSomebodyElseIsAnother() async throws {
        let session = StubWeb.session(), who = Box("ada")
        let runs = (Self.made("run"), Self.made("run"), Self.made("run"))
        let next = Box(runs.0)
        StubWeb.on(Self.kilo) { _, web in web.respond(body: Self.issued(next.value, "r")) }
        StubWeb.on(Self.gateway) { _, web in
            web.respond(body: Self.json(["account": ["id": who.value, "email": "\(who.value)@example.com"], "organization": NSNull(), "balance": ["credits": 1]]))
        }
        func signIn(again: String? = nil) async throws -> String {
            var a = try SignInAttempt(KiloSignIn())
            a.redirect = SignInAttempt.redirect(port: 9)
            return try await SignIns.finish(a, callback: URL(string: "\(a.redirect)?code=c&state=\(a.state)&iss=\(KiloSignIn.issuer)")!, again: again, session: session).name
        }
        let ada = try await signIn()
        #expect(AccountKey.base(ada) == "kilo" && PhoneKeys.key(ada) == runs.0 && SignIns.record(ada)?.name == "ada@example.com" && !PhoneKeys.isSynced(ada))
        next.value = runs.1
        #expect(try await signIn() == ada, "the same account isn't there twice")
        #expect(PhoneKeys.key(ada) == runs.1)
        who.value = "grace"
        next.value = runs.2
        let grace = try await signIn(again: ada)
        #expect(grace != ada && AccountKey.base(grace) == "kilo", "signed in to somebody else: that's another account")
        #expect(PhoneKeys.key(ada) == runs.1 && PhoneKeys.key(grace) == runs.2)
        #expect(Set(PhoneAccount.of("kilo").filter { [ada, grace].contains($0.name) }.map(\.who)) == ["ada@example.com", "grace@example.com"])
        Self.drop(ada, grace)
    }

    @Test func nanoGPTsKeyIsTreksOwnAndEndedAtNanoGPT() async throws {
        let key = Self.made("key"), session = StubWeb.session(), revoked = Counter()
        var a = try SignInAttempt(NanoGPTSignIn())
        a.redirect = SignInAttempt.redirect(port: 9)
        let verifier = a.verifier
        StubWeb.on("nano-gpt.com") { req, web in
            if req.url?.path() == "/oauth/revoke" {
                if web.form["token"] == key, web.form["client_id"] == "issued" { revoked.add() }
                return web.respond(body: "{}")
            }
            let o = (try? JSONSerialization.jsonObject(with: web.posted)) as? [String: String]
            #expect(o?["code"] == "c" && o?["code_verifier"] == verifier && req.url?.path() == "/api/v1/auth/keys")
            web.respond(body: Self.json(["key": key, "client_id": "issued"]))
        }
        let name = try await SignIns.finish(a, callback: URL(string: "\(a.redirect)?code=c&state=\(a.state)")!, session: session).name
        #expect(PhoneKeys.key(name) == key)
        let record = try #require(SignIns.record(name))
        #expect(await NanoGPTSignIn().revoke(record, session: session) && revoked.value == 1)
        Self.drop(name)
    }

    /// Signing in to a second account again mustn't come back with whichever the browser knows.
    @Test func aPageOpensWithNobodySignedInWhereItCouldBeTheWrongAccount() {
        #expect(!PhoneAccountBook.fresh(0, again: false) && PhoneAccountBook.fresh(1, again: false))
        #expect(!PhoneAccountBook.fresh(1, again: true) && PhoneAccountBook.fresh(2, again: true))
    }

    /// Kilo's profile couldn't be read: the sign-in may be somebody else's.
    @Test func aSignInThatDoesntSayWhoseItIsReplacesNobodys() async throws {
        let name = Self.slot("kilo"), old = Self.made("run"), session = StubWeb.session(), ended = Counter()
        Self.put(Self.record(old, expires: 600), name)
        StubWeb.on(Self.kilo) { req, web in
            if req.url?.path() == "/revoke" {
                if web.form["token"] == "theirs" { ended.add() }
                return web.respond(body: "")
            }
            web.respond(body: Self.issued("run", "theirs"))
        }
        StubWeb.on(Self.gateway) { _, web in web.respond(status: 503, body: "{}") }
        var a = try SignInAttempt(KiloSignIn())
        a.redirect = SignInAttempt.redirect(port: 9)
        let back = URL(string: "\(a.redirect)?code=c&state=\(a.state)&iss=\(KiloSignIn.issuer)")!, attempt = a
        await #expect { try await SignIns.finish(attempt, callback: back, again: name, session: session) } throws: { $0.localizedDescription.contains("didn't say whose") }
        #expect(PhoneKeys.key(name) == old && SignIns.record(name)?.refresh == "r1" && ended.value == 1, "and what came isn't left open")
        Self.drop(name)
    }

    @Test func anotherAccountThanTheOneAskedForIsSaidAndAReplacedSignInIsEnded() async throws {
        let ada = Self.slot("kilo"), grace = "\(ada)z", session = StubWeb.session(), ended = Box<[String]>([])
        let kilo = try #require(PhoneCatalog.provider("kilo"))
        StubWeb.on(Self.kilo) { _, web in
            ended.value.append(web.form["token"] ?? "")
            web.respond(body: "")
        }
        Self.put(Self.record(Self.made("run"), expires: 600), ada)
        let book = PhoneAccountBook(session: session)
        var r = SignInRecord(name: "grace", token: Self.made("run"), refresh: "g1", subject: "2")
        let first = try SignIns.keep(r, provider: "kilo", again: ada)
        #expect(first.other && first.name != ada && first.old == nil)
        book.kept(first, at: kilo, again: ada)
        #expect(book.notes["kilo"] == "You signed in to grace, so that account was added. ada is as it was." && book.advice["kilo"] == book.notes["kilo"])
        #expect(SignIns.record(ada)?.name == "ada")

        (r.token, r.refresh) = (Self.made("run"), "g2")
        let again = try SignIns.keep(r, provider: "kilo", again: first.name)
        #expect(!again.other && again.name == first.name && again.old?.refresh == "g1")
        book.notes["kilo"] = nil
        book.kept(again, at: kilo, again: first.name)
        #expect(book.notes["kilo"] == nil)
        try await Self.until { ended.value == ["g1"] }
        Self.drop(ada, grace, first.name)
    }

    @Test func aKeyPastedOverASignInEndsIt() async throws {
        let name = Self.slot("nanogpt"), was = Self.made("key"), key = Self.made("key"), session = StubWeb.session(), ended = Counter()
        StubWeb.on("nano-gpt.com") { req, web in
            if req.url?.path() == "/oauth/revoke", web.form["token"] == was, web.form["client_id"] == "issued" { ended.add() }
            web.respond(body: "{}")
        }
        Self.put(SignInRecord(name: nil, token: was, client: "issued"), name)
        let book = PhoneAccountBook(session: session)
        #expect(book.save(key, for: try #require(PhoneCatalog.provider("nanogpt")), in: name, synced: false) == name)
        #expect(PhoneKeys.key(name) == key && SignIns.record(name) == nil)
        try await Self.until { ended.value == 1 }
        Self.drop(name)
    }

    @Test func replacingAKeyCannotBringBackARemovedAccount() async throws {
        let name = Self.slot("groq"), groq = try #require(PhoneCatalog.provider("groq")), book = PhoneAccountBook(session: StubWeb.session())
        PhoneKeys.save(Self.made("key"), for: name)
        book.reload()
        let a = try #require(book.of("groq").first { $0.name == name })
        // Gone behind the book's back too (another device's synced key): its list is still the old one.
        #expect(PhoneKeys.remove(name) && book.of("groq").contains(a))
        #expect(book.save(Self.made("key"), for: groq, in: name, synced: false) == nil)
        #expect(!PhoneKeys.has(name) && !book.of("groq").contains { $0.name == name }, "and the list catches up")
        Self.drop(name)
    }

    /// What's typed for an account goes with it; another account's coming or going leaves it.
    @Test func theNewKeysFieldClosesWhenItsAccountIsGone() {
        #expect(ServiceView.formOver(was: ["a", "b"], now: ["b"], replacing: "a"))
        #expect(!ServiceView.formOver(was: ["a", "b"], now: ["a"], replacing: "a"))
        #expect(ServiceView.formOver(was: ["a", "b"], now: ["b", "c"], replacing: "a"), "one came as it went")
        #expect(ServiceView.formOver(was: ["b"], now: ["b"], replacing: "a"), "it was gone already")
        #expect(ServiceView.formOver(was: ["a"], now: ["a", "b"], replacing: nil) && !ServiceView.formOver(was: ["a", "b"], now: ["a"], replacing: nil))
    }

    @Test(arguments: [true, false]) func aLateSignInCannotBringBackARemovedAccount(told: Bool) async throws {
        let name = Self.slot("nanogpt"), key = Self.made("new"), session = StubWeb.session(), ended = Box<[String]>([])
        StubWeb.on("nano-gpt.com") { req, web in
            guard req.url?.path() == "/oauth/revoke" else { return web.respond(body: Self.json(["key": key, "client_id": "issued"])) }
            ended.value.append(web.form["token"] ?? "")
            web.respond(status: told ? 200 : 400, body: "{}")
        }
        PhoneKeys.save(Self.made("old"), for: name)
        var a = try SignInAttempt(NanoGPTSignIn())
        a.redirect = SignInAttempt.redirect(port: 9)
        let book = PhoneAccountBook(session: session)
        await book.remove(try #require(book.of("nanogpt").first { $0.name == name }))
        let back = URL(string: "\(a.redirect)?code=c&state=\(a.state)")!, attempt = a
        await #expect { try await SignIns.finish(attempt, callback: back, again: name, session: session) } throws: {
            $0.localizedDescription.contains("removed") && $0.localizedDescription.contains("remove Trek in your account there") == !told
        }
        #expect(!PhoneKeys.has(name) && SignIns.record(name) == nil && !PhoneAccount.of("nanogpt").contains { PhoneKeys.key($0.name) == key })
        #expect(ended.value == [key], "and what came is ended at NanoGPT")
        Self.drop(name)
    }

    @Test func aLateOpenRouterSignInSaysWhereTheKeyStays() {
        let name = Self.slot("openrouter")
        #expect { try SignIns.keep(SignInRecord(name: nil, token: Self.made("new")), provider: "openrouter", again: name) } throws: {
            $0.localizedDescription.contains("removed") && $0.localizedDescription.contains("stays in your OpenRouter account until you delete it there")
        }
        #expect(!PhoneKeys.has(name) && SignIns.record(name) == nil)
    }

    /// The record is gone and the Keychain keeps the key: the next try still ends the sign-in.
    @Test func aRemovalTheKeychainRefusedCanBeTriedAgainAndStillEndsTheSignIn() async throws {
        let name = Self.slot("kilo"), session = StubWeb.session(), ended = Box<[String]>([])
        StubWeb.on(Self.kilo) { _, web in
            ended.value.append(web.form["token"] ?? "")
            web.respond(body: "")
        }
        Self.put(Self.record(Self.made("run"), expires: 600), name)
        let was = SignIns.record(name), book = PhoneAccountBook(session: session)
        let a = try #require(book.of("kilo").first { $0.name == name })
        await KeychainRefusal.$services.withValue([PhoneKeys.service]) { await book.remove(a) }
        #expect(book.notes["kilo"]?.contains("Try again") == true && ended.value.isEmpty)
        #expect(SignIns.record(name) == was && PhoneKeys.has(name) && book.of("kilo").contains(a), "as it was")
        await book.remove(a)
        #expect(ended.value == ["r1"] && SignIns.record(name) == nil && !PhoneKeys.has(name) && book.notes["kilo"] == nil)
        Self.drop(name)
    }

    /// OpenRouter's sign-in gives a key: the account is one signed in to all the same.
    @Test func anOpenRouterAccountCanBeSignedInToAgain() async throws {
        let keys = (Self.made("key"), Self.made("key"), Self.made("key")), who = Self.made("user"), session = StubWeb.session()
        let next = Box((keys.0, who))
        StubWeb.on("openrouter.ai") { _, web in web.respond(body: Self.json(["key": next.value.0, "user_id": next.value.1])) }
        func signIn(again: String? = nil) async throws -> SignIns.Kept {
            try SignIns.keep(await OpenRouterSignIn.key(code: "c", verifier: "v", session: session), provider: "openrouter", again: again)
        }
        let name = try await signIn().name
        #expect(PhoneAccount.of("openrouter").first { $0.name == name }.map { $0.signedIn && !$0.ended } == true && PhoneKeys.key(name) == keys.0)
        #expect(try await SignInTokens().token(name, session: session) == keys.0)
        next.value.0 = keys.1
        let again = try await signIn(again: name)
        #expect(again.name == name && !again.other && again.old?.token == keys.0 && PhoneKeys.key(name) == keys.1)
        next.value = (keys.2, Self.made("user"))
        let other = try await signIn(again: name)
        #expect(other.other && other.name != name && PhoneKeys.key(name) == keys.1, "somebody else's key isn't put there")
        #expect(try await SignInTokens().token(name, refused: keys.1, session: session) == nil)
        Self.drop(name, other.name)
    }

    /// A key as another device syncs it.
    private static func sync(_ key: String, _ name: String) -> OSStatus {
        SecItemAdd([kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: PhoneKeys.service, kSecAttrAccount as String: name,
                    kSecAttrSynchronizable as String: true, kSecValueData as String: Data(key.utf8)] as CFDictionary, nil)
    }

    /// A key synced from another device under the same name as this one's own, from before each
    /// account had a name of its own: two accounts, and neither stands in for the other.
    @Test func thisDevicesKeyAndAnothersUnderOneNameAreKeptApart() throws {
        let name = Self.slot("groq"), theirs = name + PhoneKeys.theirs, keys = (Self.made("key"), Self.made("key"))
        PhoneKeys.save(keys.0, for: name)
        try #require(Self.sync(keys.1, name) == errSecSuccess)
        #expect(Set(PhoneAccount.of("groq").map(\.name)).isSuperset(of: [name, theirs]))
        #expect(PhoneKeys.key(name) == keys.0 && PhoneKeys.key(theirs) == keys.1)
        #expect(!PhoneKeys.isSynced(name) && PhoneKeys.isSynced(theirs) && !PhoneKeys.canSync(name) && PhoneKeys.canSync(theirs))
        #expect(!PhoneKeys.setSynced(true, for: name) && PhoneKeys.key(name) == keys.0, "it would take the other's place on every device")
        #expect(PhoneKeys.remove(name) && PhoneKeys.key(name) == nil && PhoneAgents.provider(for: "direct:\(name)") == nil, "its threads don't run on the other")
        #expect(PhoneKeys.key(theirs) == keys.1)
        #expect(PhoneKeys.setSynced(false, for: theirs) && PhoneKeys.key(theirs) == keys.1 && !PhoneKeys.isSynced(theirs) && PhoneKeys.canSync(name))
        #expect(PhoneKeys.remove(theirs) && !PhoneKeys.has(theirs))
    }

    /// The token of a sign-in is this device's: a synced one of that name stays on the others.
    @Test func signingInLeavesASyncedKeyOnTheOtherDevices() async throws {
        let name = Self.slot("huggingface"), theirs = name + PhoneKeys.theirs, pasted = Self.made("token"), session = StubWeb.session()
        #expect(PhoneKeys.save(pasted, for: name, synced: true))
        try #require(PhoneKeys.isSynced(name))
        let r = SignInRecord(name: "ada", token: Self.made("token"), subject: "1")
        #expect(try SignIns.keep(r, provider: "huggingface", again: name).name == name)
        #expect(PhoneKeys.key(name) == r.token && !PhoneKeys.isSynced(name) && PhoneKeys.key(theirs) == pasted)
        SignIns.end(name)
        let book = PhoneAccountBook(session: session)
        await book.remove(try #require(book.of("huggingface").first { $0.name == name }))
        #expect(!PhoneKeys.has(name) && PhoneKeys.key(theirs) == pasted)
        Self.drop(name, theirs)
    }

    @Test func aPastedKeyASignInReplacesIsSaidToBeLeftAtTheService() throws {
        let name = Self.slot("openrouter"), router = try #require(PhoneCatalog.provider("openrouter"))
        PhoneKeys.save(Self.made("key"), for: name)
        let kept = try SignIns.keep(SignInRecord(name: nil, token: Self.made("key"), subject: Self.made("user")), provider: "openrouter", again: name)
        #expect(kept.pasted && kept.name == name && kept.old == nil)
        let book = PhoneAccountBook(session: StubWeb.session())
        book.kept(kept, at: router, again: name)
        #expect(book.notes["openrouter"] == "The earlier key stays in your OpenRouter account until you delete it there.")
        Self.drop(name)
    }

    private static func until(_ ok: () -> Bool) async throws {
        for _ in 0..<200 where !ok() { try await Task.sleep(for: .milliseconds(10)) }
        #expect(ok())
    }

    // MARK: Tokens

    private static func record(_ token: String, expires: TimeInterval) -> SignInRecord {
        SignInRecord(name: "ada", token: token, refresh: "r1", expires: Date().addingTimeInterval(expires), subject: "1", profile: "p")
    }

    private static func put(_ r: SignInRecord, _ name: String) {
        SignIns.write(r, name)
        PhoneKeys.save(r.token, for: name)
    }

    @Test func aTokenIsRenewedOnceHoweverManyAskAndItsNextRenewalTokenKept() async throws {
        let name = Self.slot("kilo"), fresh = Self.made("run"), count = Counter(), tokens = SignInTokens(), session = StubWeb.session()
        Self.put(Self.record(Self.made("run"), expires: 30), name)
        StubWeb.on(Self.kilo) { _, web in
            count.add()
            #expect(web.form["grant_type"] == "refresh_token" && web.form["refresh_token"] == "r1" && web.form["client_secret"] == nil)
            #expect(SignIns.record(name)?.spent == true, "marked before it's sent: closed now, the app doesn't send it twice")
            web.respond(body: Self.issued(fresh, "r2"))
        }
        let asking = (0..<8).map { _ in Task { try await tokens.token(name, session: session) } }
        for t in asking { #expect(try await t.value == fresh) }
        #expect(count.value == 1 && SignIns.record(name)?.refresh == "r2" && PhoneKeys.key(name) == fresh && SignIns.record(name)?.name == "ada" && SignIns.record(name)?.spent == nil)
        #expect(try await tokens.token(name, session: session) == fresh && count.value == 1)
        #expect(try await tokens.token(name, refused: "an older one", session: session) == fresh && count.value == 1)
        Self.drop(name)
    }

    @Test func aServicesBadMomentSignsNobodyOut() async throws {
        let host = "\(UUID().uuidString.prefix(8).lowercased()).example", status = Box(429), session = StubWeb.session()
        StubWeb.on(host) { _, web in web.respond(status: status.value, body: "{}") }
        let service = HuggingFaceSignIn(site: URL(string: "https://\(host)")!), r = Self.record("old", expires: 60)
        for passing in [408, 429, 503] {
            status.value = passing
            await #expect(throws: PhoneProviderError.self, "\(passing)") { try await service.renew(r, session: session) }
        }
        status.value = 400
        await #expect(throws: SignInFailure.self) { try await service.renew(r, session: session) }
    }

    @Test func aSignInTheServiceEndedStaysToSignInToAgain() async throws {
        let name = Self.slot("kilo"), tokens = SignInTokens(), session = StubWeb.session()
        Self.put(Self.record(Self.made("run"), expires: 1), name)
        StubWeb.on(Self.kilo) { _, web in web.respond(status: 400, body: #"{"error":"invalid_grant"}"#) }
        await #expect(throws: PhoneProviderError.self) { try await tokens.token(name, session: session) }
        let r = SignIns.record(name)
        #expect(r?.ended == true && r?.name == "ada" && r?.token == "" && r?.refresh == nil && !PhoneKeys.has(name))
        #expect(PhoneAccount.of("kilo").first { $0.name == name }?.ended == true)
        #expect(!PhoneAgents.available().contains { $0.key == "direct:\(name)" })
        Self.drop(name)
    }

    /// The user signs in again as a renewal is under way: the new sign-in stays, and what the
    /// renewal brought is ended.
    @Test(arguments: [200, 502, 400]) func aRenewalThatEndsLateDoesntReplaceANewSignIn(status: Int) async throws {
        let name = Self.slot("kilo"), new = Self.made("run"), late = Self.made("run"), tokens = SignInTokens(), session = StubWeb.session(), ended = Box<[String]>([])
        Self.put(Self.record(Self.made("run"), expires: 1), name)
        StubWeb.on(Self.kilo) { req, web in
            if req.url?.path() == "/revoke" {
                ended.value.append(web.form["token"] ?? "")
                return web.respond(body: "")
            }
            _ = try? SignIns.keep(SignInRecord(name: "ada", token: new, refresh: "n1", expires: Date().addingTimeInterval(600), subject: "1"), provider: "kilo", again: name)
            web.respond(status: status, body: status == 200 ? Self.issued(late, "r2") : "{}")
        }
        #expect(try await tokens.token(name, session: session) == new)
        #expect(PhoneKeys.key(name) == new && SignIns.record(name)?.refresh == "n1" && ended.value == (status == 200 ? ["r2"] : []))
        Self.drop(name)
    }

    /// Kilo ends a sign-in whose renewal token is used twice, so one that may have been used isn't.
    /// It's kept for one thing: ending the sign-in at Kilo when the account is removed.
    @Test func aRenewalWhoseAnswerWasLostIsntAskedForTwiceButStillEndsTheSignIn() async throws {
        let name = Self.slot("kilo"), old = Self.made("run"), count = Counter(), tokens = SignInTokens(), session = StubWeb.session(), ended = Counter()
        Self.put(Self.record(old, expires: 60), name)
        StubWeb.on(Self.kilo) { req, web in
            if req.url?.path() == "/revoke" {
                if web.form["token"] == "r1" { ended.add() }
                return web.respond(body: "")
            }
            count.add()
            web.respond(status: 502, body: "")
        }
        #expect(try await tokens.token(name, session: session) == old, "used while it lasts")
        #expect(try await tokens.token(name, session: session) == old && count.value == 1)
        await #expect(throws: PhoneProviderError.self) { try await tokens.token(name, refused: old, session: session) }
        #expect(count.value == 1 && SignIns.record(name)?.ended == true && !PhoneKeys.has(name))
        let book = PhoneAccountBook(session: session)
        await book.remove(try #require(book.of("kilo").first { $0.name == name }))
        #expect(ended.value == 1 && SignIns.record(name) == nil)
        Self.drop(name)
    }

    @Test func aRenewalAskedForTooSoonWaitsAndOneThatNeverLeftEndsNothing() async throws {
        let name = Self.slot("kilo"), fresh = Self.made("run"), count = Counter(), waited = Counter(), session = StubWeb.session()
        StubWeb.on(Self.kilo) { _, web in
            count.add()
            if count.value == 1 { web.respond(status: 429, body: "{}") } else { web.respond(body: Self.issued(fresh, "r2")) }
        }
        let r = Self.record("old", expires: 1)
        #expect(try await KiloSignIn(pause: { _ in waited.add() }).renew(r, session: session).token == fresh && waited.value == 1)
        Self.put(r, name)
        StubWeb.off(Self.kilo)
        await #expect(throws: PhoneProviderError.self) { try await SignInTokens().token(name, session: session) }
        #expect(SignIns.record(name)?.refresh == "r1" && SignIns.record(name)?.ended != true && SignIns.record(name)?.spent != true, "offline: it can be asked again")
        Self.drop(name)
    }

    @Test func aRefusedSignInsTurnIsSentAgainOnceWithANewToken() async throws {
        let host = "\(UUID().uuidString.prefix(8).lowercased()).example", seen = Counter()
        var p = try #require(PhoneCatalog.provider("opencode-go"))
        p.baseURL = "https://\(host)/v1"
        StubWeb.on(host) { req, web in
            seen.add()
            #expect(req.value(forHTTPHeaderField: "User-Agent")?.hasPrefix("Trek/") == true && req.value(forHTTPHeaderField: "x-opencode-session") == "thread-1")
            if req.value(forHTTPHeaderField: "Authorization") == "Bearer old" { return web.respond(status: 401, body: "{}") }
            web.respond(body: "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n")
        }
        var chat = OpenAIChatProvider(provider: p, key: "k", session: StubWeb.session(), renewed: { $0 == nil ? "old" : "new" })
        chat.conversation = "thread-1"
        #expect(try await Self.say(chat) == "ok" && seen.value == 2)
        seen.reset()
        chat.renewed = { _ in "old" }
        await #expect { try await Self.say(chat) } throws: { $0.localizedDescription.contains("refused the sign-in") }
        #expect(seen.value == 1, "the same token isn't sent twice")
        seen.reset()
        chat.renewed = { _ in nil }
        await #expect { try await Self.say(chat) } throws: { $0.localizedDescription.contains("sign-in has ended") }
        #expect(seen.value == 0, "signed out since the turn began: not the key it began with")
    }

    private static func say(_ p: OpenAIChatProvider) async throws -> String {
        var text = ""
        for try await e in p.answer(model: "m", effort: nil, system: "", messages: [PhoneMessage(role: .user, text: "q")]) { if case .text(let t) = e { text += t } }
        return text
    }

    // MARK: Limits and usage

    @Test func goingTooFastIsntTheLimitUnlessTheAccountSaysItsOut() async throws {
        let host = "\(UUID().uuidString.prefix(8).lowercased()).example", resets = Date().addingTimeInterval(1800)
        var p = try #require(PhoneCatalog.provider("minimax"))
        p.baseURL = "https://\(host)/v1"
        let status = Box(429), out = Box(false)
        StubWeb.on(host) { _, web in web.respond(status: status.value, body: #"{"error":{"message":"slow down"}}"#) }
        let chat = OpenAIChatProvider(provider: p, key: "k", session: StubWeb.session(), usage: { AccountUsage(lines: ["x"], out: out.value, resets: resets) })
        await #expect(throws: PhoneProviderError.self) { try await Self.say(chat) }
        out.value = true
        await #expect { try await Self.say(chat) } throws: { ($0 as? PhoneLimitReached)?.resets == resets }
        out.value = false
        status.value = 402
        await #expect { try await Self.say(chat) } throws: { ($0 as? PhoneLimitReached).map { $0.resets == nil && $0.words.hasPrefix("Your MiniMax plan's usage limit was reached.") } == true }
    }

    @Test func anthropicsCreditRunningOutIsALimitAndItsRateLimitIsnt() {
        let spent = #"{"error":{"type":"invalid_request_error","message":"Your credit balance is too low to access the Anthropic API."}}"#
        #expect(AnthropicProvider.ranOut(status: 400, body: spent) && !AnthropicProvider.ranOut(status: 429, body: "{}"))
        #expect(!AnthropicProvider.ranOut(status: 400, body: #"{"error":{"message":"max_tokens is too large"}}"#))
    }

    @Test func anAccountIsOutUntilItsResetOrForAnHour() {
        let a = "direct:\(Self.slot("kilo"))", now = Date()
        PhoneLimits.mark(a, until: nil, now: now)
        #expect(PhoneLimits.isOut(a, now: now.addingTimeInterval(3500)) && !PhoneLimits.isOut(a, now: now.addingTimeInterval(3700)))
        PhoneLimits.mark(a, until: now.addingTimeInterval(9000), now: now)
        #expect(PhoneLimits.isOut(a, now: now.addingTimeInterval(8000)))
        PhoneLimits.clear(a)
        #expect(!PhoneLimits.isOut(a, now: now))
    }

    @Test func theLastSevenDaysAreCountedPerAccount() {
        let a = "direct:\(Self.slot("kilo"))", now = Date()
        PhoneTally.add(a, tokens: 900, now: now.addingTimeInterval(-9 * 86_400))
        PhoneTally.add(a, tokens: 1000, now: now.addingTimeInterval(-3 * 86_400))
        PhoneTally.add(a, tokens: 500, now: now)
        #expect(PhoneTally.week(a, now: now) == PhoneTally.Week(answers: 2, tokens: 1500))
        #expect(PhoneTally.week("\(a)x").words == nil && PhoneTally.week(a, now: now).words?.hasPrefix("2 answers") == true)
        PhoneTally.forget(a)
    }

    @Test func eachServicesUsageIsReadAsItSaysIt() {
        func read(_ provider: String, _ o: [String: Any]) -> AccountUsage? { PhoneUsage.parse(Data(Self.json(o).utf8), provider: provider) }
        let reset = "2026-12-22T10:00:00.000Z", at = Int64(1_798_020_000_000)
        let mini = read("minimax", ["base_resp": ["status_code": 0], "model_remains": [["current_interval_status": 2, "current_interval_used_percent": 100, "end_time": at,
                                                                                         "current_weekly_status": 3, "current_weekly_used_percent": 4]]])
        #expect(mini?.limits.map(\.label) == ["5-hour limit"] && mini?.out == true && mini?.limits[0].resetsAt == at && mini?.resets == Date(timeIntervalSince1970: Double(at) / 1000))
        let go = read("opencode-go", ["usage": ["rolling": ["percent": 24, "resetsAt": reset, "status": "ok"], "monthly": ["percent": 41, "status": "ok"]]])
        #expect(go?.limits.map(\.percent) == [24, 41] && go?.limits[0].resetsAt != nil && go?.out == false)
        let ollama = read("ollama-cloud", ["included": ["balance_usd": 0, "allowance_usd": 20], "purchased": ["balance_usd": "5"]])
        #expect(ollama?.limits.first?.percent == 100 && ollama?.out == false && ollama?.lines == ["$5.00 of bought credits left"], "bought credits carry on")
        #expect(read("kilo", ["balance": ["credits": 0, "isDepleted": true]])?.out == true)
        #expect(read("nanogpt", ["usd_spendable_balance": 7.5])?.lines == ["$7.50 left"])
        #expect(read("deepseek", ["is_available": true, "balance_infos": [["currency": "CNY", "total_balance": "110.00"]]])?.lines.first?.hasSuffix("110.00 left") == true)
        let router = read("openrouter", ["data": ["usage_monthly": 3.2, "limit": 10, "limit_remaining": 2.5]])
        #expect(router?.lines == ["$3.20 used this month"] && router?.limits.first?.percent == 75)
        for p in PhoneUsage.told {
            #expect(read(p, [:]) == nil && read(p, ["error": "x"]) == nil, "\(p)")
            #expect(PhoneUsage.request(p, token: "t")?.url?.scheme == "https")
        }
    }

    // MARK: ChatGPT

    @Test func aChatGPTThreadStaysOnItsAccountWhenAnotherIsChosen() {
        let id = UUID().uuidString
        let v = ChatGPTVault(box: KeychainBox(service: "dev.trek.tests.\(id)"), activeKey: "tests.chatgpt.\(id)")
        func account(_ name: String) -> ChatGPTAccount {
            ChatGPTAccount(clientID: "\(name)-\(id)", subject: name, email: "\(name)@example.com", idToken: Self.made("id"), accessToken: Self.made("access"),
                           refreshToken: Self.made("refresh"), expires: Date().addingTimeInterval(3600), scopes: ChatGPTSignIn.scopes)
        }
        let work = account("work"), own = account("own")
        for a in [work, own] {
            v.save(a)
            PhoneModelLists.store([ModelOption(id: "gpt-6", label: "GPT-6")], for: ChatGPTAccounts.list(a.id))
        }
        v.setActive(work.id)
        let was = PhoneAgents.pinned(PhoneAgents.chatGPT, v)
        #expect(was == PhoneAgents.chatGPT(work.id))
        // The one it's on has to be signed in to again: nothing goes to the other meanwhile.
        var ended = work
        ended.clearTokens()
        v.save(ended)
        #expect(PhoneAgents.pinned(PhoneAgents.chatGPT, v) == was)
        let left = PhoneAgents.chatGPTAgents(v)
        #expect(left.map(\.account) == ["own@example.com"] && NewThreadStart.choice(agents: left, settings: nil).agent == nil)
        v.save(work)
        v.setActive(own.id)
        #expect(PhoneAgents.pinned(was, v) == was)
        AccountLabels.set("Home", for: ChatGPTAccounts.list(own.id))
        let agents = PhoneAgents.chatGPTAgents(v)
        #expect(agents.map(\.key) == [PhoneAgents.chatGPT(own.id), was] && agents.map(\.account) == ["Home", "work@example.com"])
        #expect(agents.allSatisfy { PhoneAgents.isChatGPT($0.key) } && !PhoneAgents.isChatGPT("direct:openai"))
        AccountLabels.set(nil, for: ChatGPTAccounts.list(own.id))
        for a in [work, own] {
            PhoneModelLists.forget(ChatGPTAccounts.list(a.id))
            v.forget(a.id)
        }
    }

    /// The Hugging Face sign-in as it was kept before there could be several accounts.
    @Test func anEarlierHuggingFaceSignInIsStillRead() throws {
        let token = Self.made("token"), refresh = Self.made("refresh")
        let old = Self.json(["name": "ada", "token": token, "refresh": refresh, "expires": 800_000_000])
        let r = try JSONDecoder().decode(SignInRecord.self, from: Data(old.utf8))
        #expect(r.name == "ada" && r.token == token && r.refresh == refresh && r.expires != nil && r.ended == nil)
    }
}

/// A value a stub reads as it answers, and the test changes.
nonisolated final class Box<T: Sendable>: @unchecked Sendable {
    private let lock = NSLock()
    private var v: T
    init(_ v: T) { self.v = v }
    var value: T {
        get { lock.withLock { v } }
        set { lock.withLock { v = newValue } }
    }
}

nonisolated extension StubWeb {
    /// Nothing answers at `host` any more: a request there never leaves.
    static func off(_ host: String) { on(host) { _, web in web.client?.urlProtocol(web, didFailWithError: URLError(.notConnectedToInternet)) } }
}
