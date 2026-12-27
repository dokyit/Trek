import Foundation
import StoreKitTest
import StoreKit
import Testing
@testable import Trek

/// Trek Plus: what's free and what's Plus (`Entitlements`), how StoreKit's transactions come to an
/// answer (subscriptions, lifetime, refunds, grandfathering), and the paywall's words.
struct PlusEntitlementTests {
    private let annual = PlusProduct.annual.rawValue
    private let monthly = PlusProduct.monthly.rawValue
    private let lifetime = PlusProduct.lifetime.rawValue
    private let soon = Date.now.addingTimeInterval(7 * 86_400)
    private let later = Date.now.addingTimeInterval(300 * 86_400)
    private let store = PlusAppTransaction(environment: .production, originalAppVersion: "202612200900")

    // MARK: The split

    @Test func freeHasOneComputerAndNoneOfPlus() {
        let free = Entitlements.free
        #expect(!free.plus)
        #expect(free.computers == 1)
        #expect(free.liveActivityRows == 1)
        for feature in PlusFeature.allCases { #expect(!free.allows(feature), "\(feature)") }
    }

    @Test func plusAllowsEverything() {
        for source in [Entitlements.Source.lifetime, .grandfathered, .subscription(product: annual, periodEnds: later, autoRenews: true)] {
            let e = Entitlements(source: source)
            #expect(e.plus)
            #expect(e.computers == .max)
            for feature in PlusFeature.allCases { #expect(e.allows(feature), "\(feature)") }
        }
    }

    @Test func aCodeIsOfferedWhileItCanStillAddSomething() {
        #expect(Entitlements.free.mayRedeem)
        #expect(Entitlements(source: .subscription(product: annual, periodEnds: later, autoRenews: true)).mayRedeem, "a code for Lifetime")
        #expect(!Entitlements(source: .lifetime).mayRedeem)
        #expect(!Entitlements(source: .grandfathered).mayRedeem)
    }

    @Test func freeKeepsTheOldestPairingConnected() {
        let (connected, paused) = Entitlements.free.split(["mac", "pc", "laptop"])
        #expect(connected == ["mac"])
        #expect(paused == ["pc", "laptop"])
        let plus = Entitlements(source: .lifetime).split(["mac", "pc", "laptop"])
        #expect(plus.connected == ["mac", "pc", "laptop"])
        #expect(plus.paused.isEmpty)
        #expect(Entitlements.free.split([String]()).connected.isEmpty)
    }

    @Test func freePairsOneComputerAndMayPairItAgain() {
        let free = Entitlements.free
        #expect(free.mayPair(hostId: "mac", paired: []))
        #expect(free.mayPair(hostId: nil, paired: []))
        #expect(free.mayPair(hostId: "mac", paired: ["mac"]))
        #expect(!free.mayPair(hostId: "pc", paired: ["mac"]))
        // Typed by hand, the machine isn't known until it answers: it counts as a new one.
        #expect(!free.mayPair(hostId: nil, paired: ["mac"]))
        #expect(Entitlements(source: .lifetime).mayPair(hostId: "pc", paired: ["mac", "laptop"]))
    }

    // MARK: From transactions

    @Test func noTransactionsIsFree() {
        #expect(Entitlements.resolve([], app: nil) == .free)
        #expect(Entitlements.resolve([], app: store) == .free)
    }

    @Test func anActiveSubscriptionIsPlus() {
        let e = Entitlements.resolve([PlusTransaction(productID: annual, expires: later, autoRenews: true)], app: store)
        #expect(e.source == .subscription(product: annual, periodEnds: later, autoRenews: true))
        #expect(e.plus)
        #expect(!e.subscriptionStillRenews)
    }

    @Test func lifetimeIsPlusAndSaysWhenASubscriptionStillRenews() {
        let alone = Entitlements.resolve([PlusTransaction(productID: lifetime, expires: nil)], app: nil)
        #expect(alone.source == .lifetime)
        #expect(!alone.subscriptionStillRenews)

        let both = Entitlements.resolve([PlusTransaction(productID: monthly, expires: soon, autoRenews: true),
                                         PlusTransaction(productID: lifetime, expires: nil)], app: nil)
        #expect(both.source == .lifetime)
        #expect(both.subscriptionStillRenews)

        let cancelled = Entitlements.resolve([PlusTransaction(productID: monthly, expires: soon, autoRenews: false),
                                              PlusTransaction(productID: lifetime, expires: nil)], app: nil)
        #expect(cancelled.source == .lifetime)
        #expect(!cancelled.subscriptionStillRenews)
    }

    @Test func aRefundTakesPlusAway() {
        let refunded = Date.now
        #expect(Entitlements.resolve([PlusTransaction(productID: lifetime, expires: nil, revoked: refunded)], app: store) == .free)
        #expect(Entitlements.resolve([PlusTransaction(productID: annual, expires: later, autoRenews: true, revoked: refunded)], app: store) == .free)
        // A refunded lifetime beside a live subscription: the subscription still counts.
        let e = Entitlements.resolve([PlusTransaction(productID: lifetime, expires: nil, revoked: refunded),
                                      PlusTransaction(productID: monthly, expires: soon, autoRenews: true)], app: nil)
        #expect(e.source == .subscription(product: monthly, periodEnds: soon, autoRenews: true))
    }

    @Test func aRefundDoesNotTakeAwayWhatWasGrandfathered() {
        let early = PlusAppTransaction(environment: .production, originalAppVersion: "202612011200")
        let e = Entitlements.resolve([PlusTransaction(productID: lifetime, expires: nil, revoked: .now)], app: early)
        #expect(e.source == .grandfathered)
    }

    @Test func sharedUpgradedAndUnknownTransactionsGiveNothing() {
        #expect(Entitlements.resolve([PlusTransaction(productID: lifetime, expires: nil, familyShared: true)], app: nil) == .free)
        #expect(Entitlements.resolve([PlusTransaction(productID: monthly, expires: soon, upgraded: true)], app: nil) == .free)
        #expect(Entitlements.resolve([PlusTransaction(productID: "dev.trek.something.else", expires: nil)], app: nil) == .free)
        // An upgrade: the old one is marked upgraded, the new one counts.
        let e = Entitlements.resolve([PlusTransaction(productID: monthly, expires: soon, upgraded: true),
                                      PlusTransaction(productID: annual, expires: later, autoRenews: true)], app: nil)
        #expect(e.source == .subscription(product: annual, periodEnds: later, autoRenews: true))
    }

    @Test func theSubscriptionThatLastsLongestIsShown() {
        let e = Entitlements.resolve([PlusTransaction(productID: monthly, expires: soon, autoRenews: false),
                                      PlusTransaction(productID: annual, expires: later, autoRenews: true)], app: nil)
        #expect(e.source == .subscription(product: annual, periodEnds: later, autoRenews: true))
    }

    // MARK: Grandfathering

    @Test func buildsUpToTheStoresZeroFourEightyAreGrandfathered() {
        func production(_ v: String) -> Bool {
            Entitlements.grandfathered(PlusAppTransaction(environment: .production, originalAppVersion: v))
        }
        #expect(production("202612081712"), "0.4.80 on the store")
        #expect(production("202612081412"), "an earlier 0.4.80 build")
        #expect(production("202611020930"), "an earlier version")
        #expect(production(" 202612081712 "))
        #expect(!production("202612081713"), "the build after")
        #expect(!production("202612200900"))
        // Given as a version rather than a build.
        #expect(production("0.4.80"))
        #expect(production("0.4.79"))
        #expect(production("0.4"))
        #expect(production("0.3.12"))
        #expect(!production("0.4.81"))
        #expect(!production("0.5"))
        #expect(!production("1.0"))
        // What can't be read grants nothing.
        #expect(!production(""))
        #expect(!production("0.4.x"))
        #expect(!production("abc"))
    }

    @Test func onlyTheAppStoresOwnAppTransactionGrandfathers() {
        // TestFlight and the sandbox say "1.0"; Xcode says the build being run, whatever it is.
        for env in [PlusAppTransaction.Environment.sandbox, .xcode] {
            #expect(!Entitlements.grandfathered(PlusAppTransaction(environment: env, originalAppVersion: "202612011200")))
            #expect(!Entitlements.grandfathered(PlusAppTransaction(environment: env, originalAppVersion: "0.4.12")))
        }
        let early = PlusAppTransaction(environment: .production, originalAppVersion: "202612011200")
        #expect(Entitlements.resolve([], app: early).source == .grandfathered)
        #expect(Entitlements.resolve([], app: PlusAppTransaction(environment: .sandbox, originalAppVersion: "1.0")) == .free)
    }

    @Test func aPurchaseOutranksGrandfathering() {
        let early = PlusAppTransaction(environment: .production, originalAppVersion: "202612011200")
        #expect(Entitlements.resolve([PlusTransaction(productID: lifetime, expires: nil)], app: early).source == .lifetime)
    }

    // MARK: The gates stay in one place

    @Test func takingAFeatureOutOfPlusOnlyMakesItFree() {
        // The split is `Entitlements.plusOnly`: every feature that's Plus is in it, and `allows`
        // reads nothing else.
        #expect(Entitlements.plusOnly == Set(PlusFeature.allCases))
        for feature in PlusFeature.allCases {
            #expect(Entitlements.free.allows(feature) == !Entitlements.plusOnly.contains(feature))
        }
    }

    @Test func productIdsShareTheAppsPrefix() {
        #expect(PlusProduct.allCases.map(\.rawValue) == ["dev.trek.plus.annual", "dev.trek.plus.monthly", "dev.trek.plus.lifetime"])
        #expect(PlusProduct.annual.isSubscription && PlusProduct.monthly.isSubscription && !PlusProduct.lifetime.isSubscription)
        let bundle = Bundle.main.bundleIdentifier ?? ""
        #expect(bundle.hasPrefix("dev.trek."), "\(bundle)")
    }

    @Test func theAnswerIsKeptForTheNextLaunch() throws {
        let defaults = try #require(UserDefaults(suiteName: "PlusEntitlementTests.kept"))
        defaults.removePersistentDomain(forName: "PlusEntitlementTests.kept")
        let fresh = PlusStore(defaults: defaults, override: nil)
        #expect(!fresh.known)
        #expect(!fresh.entitlements.plus)

        let kept = Entitlements(source: .subscription(product: annual, periodEnds: later, autoRenews: true))
        defaults.set(try JSONEncoder().encode(kept), forKey: PlusStore.cacheKey)
        let next = PlusStore(defaults: defaults, override: nil)
        #expect(next.known)
        #expect(next.entitlements == kept)
        defaults.removePersistentDomain(forName: "PlusEntitlementTests.kept")
    }

    @Test func summaries() {
        #expect(Entitlements.free.summary() == "Free")
        #expect(Entitlements(source: .lifetime).summary() == "Lifetime")
        #expect(Entitlements(source: .grandfathered).summary() == "Included: you were here early")
        #expect(Entitlements(source: .subscription(product: annual, periodEnds: nil, autoRenews: nil)).summary() == "Yearly")
        #expect(Entitlements(source: .subscription(product: monthly, periodEnds: soon, autoRenews: true)).summary().hasPrefix("Monthly, renews "))
        #expect(Entitlements(source: .subscription(product: monthly, periodEnds: soon, autoRenews: false)).summary().hasPrefix("Monthly, ends "))
    }
}

/// The gates in the model: without Plus, a new thread isn't sent and the paywall is asked for;
/// answering stays free.
@MainActor
struct PlusGateTests {
    private func model(_ e: Entitlements) -> (AppModel, RecordingBackend) {
        let backend = RecordingBackend()
        let link = HostLink(paired: .demo, backend: backend)
        link.connection = .connected
        let model = AppModel.neverAsked()
        let plus = AppModel(plus: PlusStore(override: e))
        plus.sharingDefaults = model.sharingDefaults
        plus.sharingConsent = SharingConsent(version: SharingConsent.currentVersion,
                                             recipients: ["anthropic", "openai", SharingRecipient.otherID, SharingRecipient.localID], at: Date())
        plus.links = [link]
        return (plus, backend)
    }

    @Test func freeCantStartAThreadAndIsShownThePaywall() {
        let (model, backend) = model(.free)
        #expect(!model.allows(.newThreads))
        model.newThread(project: "demo:p", agent: "codex", model: nil, text: "Start here", worktree: false) { _ in }
        #expect(backend.sent.isEmpty)
        #expect(model.paywall == PaywallAsk(feature: .newThreads))
    }

    @Test func plusStartsAThread() {
        let (model, backend) = model(Entitlements(source: .lifetime))
        model.newThread(project: "demo:p", agent: "codex", model: nil, text: "Start here", worktree: false) { _ in }
        #expect(backend.sent.count == 1)
        #expect(model.paywall == nil)
    }

    @Test func freeStillAnswers() {
        let (model, backend) = model(.free)
        model.answer("demo:t", requestId: "q1", .questions([QuestionAnswer(question: "Which branch?", answer: "main")]))
        #expect(backend.sent.count == 1)
        #expect(model.paywall == nil)
    }
}

/// Models on this phone (`PlusFeature.deviceModels`): Apple's on-device model is free; a provider
/// or a downloaded model, chosen to run a thread, is Plus. Free is shown the paywall and nothing
/// reaches the phone's host; Plus and grandfathered go straight through. A computer's agents are
/// never asked about.
@MainActor
struct DeviceModelPlusTests {
    private let router = "direct:openrouter"
    private static let plusKinds: [Entitlements] = [Entitlements(source: .lifetime), Entitlements(source: .grandfathered),
                                                    Entitlements(source: .subscription(product: PlusProduct.annual.rawValue, periodEnds: .now.addingTimeInterval(86_400), autoRenews: true))]

    private func summary(_ id: String, agent: String) -> ThreadSummary {
        ThreadSummary(id: id, title: "T", project: nil, agent: AgentRef(key: agent, name: agent), model: "m", modelLabel: nil, runState: .idle, needs: nil,
                      section: .inbox, unseen: false, pinned: false, branch: nil, worktree: false, activity: nil,
                      workingSince: nil, updatedAt: 0, additions: 0, deletions: 0, effort: nil)
    }

    /// The app with only this phone: one thread on Apple Intelligence (`p-1`), one on OpenRouter
    /// (`p-2`). Its host has no agents, so nothing that gets through calls a provider.
    private func phone(_ e: Entitlements) -> (AppModel, HostLink) {
        let host = PhoneHost(store: PhoneStore(root: FileManager.default.temporaryDirectory.appendingPathComponent("plus-\(UUID().uuidString)")))
        host.agents = { [] }
        host.provider = { _ in nil }
        let link = HostLink(paired: .phone, backend: host)
        link.connection = .connected
        let model = AppModel(plus: PlusStore(override: e))
        model.sharingDefaults = AppModel.neverAsked().sharingDefaults
        model.sharingConsent = SharingConsent(version: SharingConsent.currentVersion,
                                              recipients: [SharingRecipient.onPhone(key: router, name: nil).id], at: Date())
        model.links = [link]
        host.onMessage = { [weak model, weak link] m in if let link { model?.handle(m, from: link) } }
        model.threads = [summary(link.qualified("p-1"), agent: PhoneAgents.onDevice), summary(link.qualified("p-2"), agent: router)]
        return (model, link)
    }

    /// What `request` hears back for `message`, at once when it's held for Plus.
    private func reply(_ model: AppModel, _ message: ClientMessage) -> String? {
        var heard: String?
        model.request(message) { if case .error(_, _, let text) = $0 { heard = text } else { heard = "ok" } }
        return heard
    }

    @Test func onlyAModelOnThisPhoneOtherThanApplesCounts() {
        #expect(!AppModel.isDeviceModel(PhoneAgents.onDevice, onPhone: true))
        #expect(AppModel.isDeviceModel(router, onPhone: true))
        #expect(AppModel.isDeviceModel(PhoneAgents.local, onPhone: true))
        #expect(AppModel.isDeviceModel("direct:anthropic", onPhone: true))
        #expect(!AppModel.isDeviceModel(nil, onPhone: true))
        #expect(!AppModel.isDeviceModel(router, onPhone: false), "a computer's agents aren't this phone's models")
        #expect(Entitlements.plusOnly.contains(.deviceModels))
        #expect(PaywallView.listed.contains(.deviceModels))
        #expect(PlusFeature.deviceModels.title == "Any model on this \(ThisDevice.noun)")
        #expect(PlusFeature.deviceModels.reason.contains("Apple Intelligence"))
    }

    @Test func freeIsShownThePaywallForAnyModelButApples() {
        let (model, link) = phone(.free)
        #expect(!model.allows(.deviceModels))
        #expect(model.mayRun(PhoneAgents.onDevice, on: link) && !model.mayRun(router, on: link) && !model.mayRun(PhoneAgents.local, on: link))
        let p1 = link.qualified("p-1"), p2 = link.qualified("p-2")
        let held: [ClientMessage] = [
            .newThread(projectId: link.qualified(""), agent: router, model: "x/chat", text: "hi", worktree: false, effort: nil, access: nil, plan: false, images: []),
            .newThread(projectId: link.qualified(""), agent: PhoneAgents.local, model: nil, text: "hi", worktree: false, effort: nil, access: nil, plan: false, images: []),
            .send(threadId: p2, text: "more", mode: nil, images: []),
            .turnAction(threadId: p2, itemId: "i1", action: .retry),
            .setPrefs(threadId: p1, agent: router, model: "x/chat", effort: nil, access: nil, plan: nil),
            .setPrefs(threadId: p2, agent: nil, model: "y/chat", effort: nil, access: nil, plan: nil),
        ]
        for message in held {
            model.paywall = nil
            #expect(reply(model, message) == PlusFeature.deviceModels.reason, "\(message)")
            #expect(model.paywall == PaywallAsk(feature: .deviceModels), "\(message)")
        }
        // Apple's model, and what runs nothing, go through.
        let through: [ClientMessage] = [
            .send(threadId: p1, text: "hi", mode: nil, images: []),
            .newThread(projectId: link.qualified(""), agent: PhoneAgents.onDevice, model: nil, text: "hi", worktree: false, effort: nil, access: nil, plan: false, images: []),
            .setPrefs(threadId: p2, agent: nil, model: nil, effort: "low", access: nil, plan: nil),
            .turnAction(threadId: p2, itemId: "i1", action: .undo),
            .interrupt(threadId: p2),
        ]
        for message in through {
            model.paywall = nil
            #expect(reply(model, message) != PlusFeature.deviceModels.reason, "\(message)")
            #expect(model.paywall == nil, "\(message)")
        }
    }

    /// OpenAI opens ChatGPT plan use to open-source apps, and those terms don't cover offering it
    /// as a paid feature (docs/PHONE_STANDALONE.md, "ChatGPT plan"). So it's free in Trek, starting
    /// a thread with it included. If this fails, what changed put it behind Trek Plus: undo that.
    @Test func theUsersChatGPTPlanIsNeverBehindPlus() {
        let (model, link) = phone(.free)
        let chatGPT = PhoneAgents.chatGPT
        #expect(!model.allows(.deviceModels) && !model.allows(.newThreads))
        #expect(!AppModel.isDeviceModel(chatGPT, onPhone: true))
        #expect(model.mayRun(chatGPT, on: link) && model.mayStart(chatGPT, on: link))
        // The exception is that plan on this phone, and nothing else.
        #expect(!model.mayStart(PhoneAgents.onDevice, on: link) && !model.mayStart(router, on: link) && !model.mayStart("direct:openai", on: link))
        let mac = HostLink(paired: .demo, backend: RecordingBackend())
        #expect(!model.mayStart(chatGPT, on: mac) && !model.mayStart("codex", on: mac))

        model.sharingConsent = SharingConsent(version: SharingConsent.currentVersion,
                                              recipients: [SharingRecipient.onPhone(key: chatGPT, name: nil).id], at: Date())
        let t = link.qualified("p-3")
        model.threads.append(summary(t, agent: chatGPT))
        let messages: [ClientMessage] = [
            .newThread(projectId: link.qualified(""), agent: chatGPT, model: "gpt", text: "hi", worktree: false, effort: nil, access: nil, plan: false, images: []),
            .send(threadId: t, text: "more", mode: nil, images: []),
            .turnAction(threadId: t, itemId: "i1", action: .retry),
            .setPrefs(threadId: link.qualified("p-1"), agent: chatGPT, model: "gpt", effort: nil, access: nil, plan: nil),
            .setPrefs(threadId: t, agent: nil, model: "another", effort: nil, access: nil, plan: nil),
        ]
        for message in messages {
            model.paywall = nil
            let heard = reply(model, message)
            #expect(heard != PlusFeature.deviceModels.reason && heard != PlusFeature.newThreads.reason, "\(message)")
            #expect(model.paywall == nil, "\(message)")
        }
        // As the New thread sheet starts one.
        model.newThread(project: link.qualified(""), agent: chatGPT, model: "gpt", text: "hi", worktree: false) { _ in }
        #expect(model.paywall == nil)
        model.newThread(project: link.qualified(""), agent: PhoneAgents.onDevice, model: nil, text: "hi", worktree: false) { _ in }
        #expect(model.paywall == PaywallAsk(feature: .newThreads), "every other way to start one is as it was")
    }

    /// What Trek adds to a thread here is Plus; the plan's own models and messages aren't. The link
    /// row is for the threads that would be given the tool, and only without Plus.
    @Test func openingLinksComesWithPlusAndIsReadAsEachTurnStarts() throws {
        #expect(Entitlements.plusOnly.contains(.webPages) && PaywallView.listed.contains(.webPages))
        let (model, link) = phone(.free)
        let t = link.qualified("p-3")
        model.threads.append(summary(t, agent: PhoneAgents.chatGPT))
        #expect(model.phoneTools.isEmpty)
        #expect(model.notesLinks(t) && !model.notesLinks(link.qualified("p-1")), "Apple's model has no tools with Plus either")
        #expect(model.mayStart(PhoneAgents.chatGPT, on: link) && model.mayRun(thread: t))

        // The host the app makes asks the app, each time.
        let own = AppModel(plus: PlusStore(override: .free))
        own.attachPhone()
        let host = try #require(own.links.first { $0.isPhone }?.backend as? PhoneHost)
        #expect(host.tools().isEmpty)
        own.mode = .demo
        #expect(host.tools() == PhoneTools.all, "the demo has everything")
        own.leaveAll()

        for e in Self.plusKinds {
            let (model, link) = phone(e)
            model.threads.append(summary(link.qualified("p-3"), agent: PhoneAgents.chatGPT))
            #expect(model.phoneTools == PhoneTools.all && !model.notesLinks(link.qualified("p-3")), "\(e)")
        }
    }

    /// Where a model or a computer is chosen: what needs Plus says so before it's picked, at the
    /// feature it needs, and the user's ChatGPT plan never does.
    @Test func thePickerMarksWhatNeedsPlus() {
        let (model, link) = phone(.free)
        let mac = HostLink(paired: .demo, backend: RecordingBackend())
        for starting in [true, false] {
            #expect(model.plusFor(PhoneAgents.chatGPT, on: link, starting: starting) == nil)
            #expect(model.plusFor(router, on: link, starting: starting) == .deviceModels)
        }
        #expect(model.plusFor(PhoneAgents.onDevice, on: link, starting: false) == nil)
        #expect(model.plusFor(PhoneAgents.onDevice, on: link, starting: true) == .newThreads)
        #expect(model.plusFor("codex", on: mac, starting: false) == nil)

        #expect(model.plusOffers(on: link, starting: true).map(\.feature) == [.deviceModels, .deviceModels], "no computer paired: none offered")
        model.links.append(mac)
        #expect(model.plusOffers(on: link, starting: true).map(\.feature) == [.deviceModels, .deviceModels, .newThreads])
        #expect(model.plusOffers(on: link, starting: false).map(\.feature) == [.deviceModels, .deviceModels], "a thread doesn't move")
        #expect(model.plusOffers(on: mac, starting: true).isEmpty)
        let (plus, its) = phone(Self.plusKinds[0])
        #expect(plus.plusOffers(on: its, starting: true).isEmpty && plus.plusFor(router, on: its, starting: true) == nil)
    }

    /// Once in a thread, under the first finished answer to a message with a link, unless the page
    /// was read.
    @Test func theLinkRowComesOnceUnderTheAnswer() {
        func item(_ id: String, _ body: ItemBody) -> TItem { TItem(id: id, seq: 1, body: body) }
        func turn(_ items: [TItem]) -> String? { LinkNote.turn(Block.build(items).blocks) }
        let plain = [item("1", .user(text: "hi", images: 0)), item("2", .assistant(text: "Hello", streaming: false)), item("3", .turnEnd(tookSecs: 1))]
        let asked = [item("4", .user(text: "what does https://swift.org say", images: 0)), item("5", .assistant(text: "I can't open links here.", streaming: false))]
        let ended = item("6", .turnEnd(tookSecs: 1))
        let again = [item("7", .user(text: "and https://example.com", images: 0)), item("8", .assistant(text: "Nor that.", streaming: false)), item("9", .turnEnd(tookSecs: 1))]
        #expect(turn(plain) == nil)
        #expect(turn(plain + asked) == nil, "not while it answers")
        #expect(turn(plain + asked + [item("6", .error("No connection"))]) == nil, "not under a failure")
        #expect(turn(plain + asked + [ended]) == "6")
        #expect(turn(plain + asked + [ended] + again) == "6", "once")
        let read = item("5a", .tool(ToolCall(callId: "c", tool: .web, title: "Read swift.org", detail: "", status: .done, output: "", added: nil, removed: nil)))
        #expect(turn(plain + [asked[0], read, asked[1], ended]) == nil)
    }

    @Test func freeChoosingAModelKeepsTheOneItHad() {
        let (model, link) = phone(.free)
        let p1 = link.qualified("p-1")
        model.setPrefs(p1, agent: router, model: "x/chat")
        #expect(model.thread(p1)?.agent.key == PhoneAgents.onDevice, "the row is put back")
        #expect(model.paywall == PaywallAsk(feature: .deviceModels))
        var failed: ErrorCode?
        model.send("more", to: link.qualified("p-2"), mode: nil, failed: { failed = $0 })
        #expect(failed == .notSent)
    }

    @Test func plusAndGrandfatheredRunAnyModel() {
        for e in Self.plusKinds {
            let (model, link) = phone(e)
            #expect(model.allows(.deviceModels) && model.mayRun(router, on: link) && model.mayRun(PhoneAgents.local, on: link), "\(e)")
            for message: ClientMessage in [
                .newThread(projectId: link.qualified(""), agent: router, model: "x/chat", text: "hi", worktree: false, effort: nil, access: nil, plan: false, images: []),
                .send(threadId: link.qualified("p-2"), text: "more", mode: nil, images: []),
                .setPrefs(threadId: link.qualified("p-1"), agent: router, model: "x/chat", effort: nil, access: nil, plan: nil),
            ] {
                // It reaches the phone's host (which has no agents here, so it answers itself).
                #expect(reply(model, message) != PlusFeature.deviceModels.reason, "\(e) \(message)")
                #expect(model.paywall == nil, "\(e) \(message)")
            }
        }
    }

    @Test func aComputersAgentsAreNeverAskedAbout() {
        let backend = RecordingBackend()
        let mac = HostLink(paired: .demo, backend: backend)
        mac.connection = .connected
        let model = AppModel(plus: PlusStore(override: .free))
        model.sharingDefaults = AppModel.neverAsked().sharingDefaults
        model.sharingConsent = SharingConsent(version: SharingConsent.currentVersion, recipients: ["openrouter"], at: Date())
        model.links = [mac]
        model.threads = [summary(mac.qualified("t-1"), agent: router)]
        #expect(model.mayRun(router, on: mac))
        model.setPrefs(mac.qualified("t-1"), model: "x/chat")
        model.send("hi", to: mac.qualified("t-1"), mode: nil)
        #expect(backend.kinds == ["set_prefs", "send"])
        #expect(model.paywall == nil)
    }
}

/// The paywall's words: Apple's (the price after the free week, renews automatically, cancel in
/// Settings), the yearly plan's month and saving, and no trial wording without a trial.
struct PaywallWordsTests {
    private let usd = Decimal.FormatStyle.Currency(code: "USD", locale: Locale(identifier: "en_US"))
    private let year = PlanPeriod(value: 1, unit: .year)
    private let month = PlanPeriod(value: 1, unit: .month)
    private let week = PlanPeriod(value: 1, unit: .week)

    @Test func yearlyWithItsTrial() {
        let w = PaywallView.words(.annual, price: "$29.99", amount: Decimal(string: "29.99")!, format: usd,
                                  period: year, trial: week, monthly: Decimal(string: "4.99")!)
        #expect(w.title == "Yearly")
        #expect(w.price == "$29.99 a year")
        #expect(w.detail == "1 week free, then $2.50 a month, billed yearly")
        #expect(w.badge == "Save 49%")
        #expect(w.action == "Start 1 week free trial")
        #expect(w.terms.contains("Free for 1 week, then $29.99 a year."))
        #expect(w.terms.contains("renews automatically each year until you cancel"))
        #expect(w.terms.contains("Cancel anytime in Settings › your name › Subscriptions."))
    }

    @Test func monthlyWithoutATrialSaysNoTrial() {
        // Not eligible (the week was had already): no trial words at all.
        let w = PaywallView.words(.monthly, price: "$4.99", amount: Decimal(string: "4.99")!, format: usd,
                                  period: month, trial: nil, monthly: Decimal(string: "4.99")!)
        #expect(w.price == "$4.99 a month")
        #expect(w.detail == "Billed monthly")
        #expect(w.badge == nil)
        #expect(w.action == "Subscribe for $4.99 a month")
        #expect(!w.terms.localizedCaseInsensitiveContains("trial"))
        #expect(!w.terms.localizedCaseInsensitiveContains("free"))
        #expect(w.terms.contains("Renews automatically each month at $4.99"))
    }

    @Test func lifetimeIsOnePayment() {
        let w = PaywallView.words(.lifetime, price: "$79.99", amount: Decimal(string: "79.99")!, format: usd,
                                  period: nil, trial: nil, monthly: Decimal(string: "4.99")!)
        #expect(w.title == "Lifetime")
        #expect(w.action == "Buy Lifetime for $79.99")
        #expect(w.terms.contains("nothing renews"))
        #expect(PaywallView.lifetimeCancelNote.contains("cancel it in Settings"))
    }

    @Test func savingIsRoundedDown() {
        #expect(PaywallView.saving(annual: Decimal(string: "29.99")!, monthly: Decimal(string: "4.99")!) == 49)
        #expect(PaywallView.saving(annual: 60, monthly: 5) == nil)
        #expect(PaywallView.saving(annual: 70, monthly: 5) == nil)
        #expect(PaywallView.saving(annual: 30, monthly: nil) == nil)
    }
}

/// The same through StoreKit itself, with `ios/TrekPlus.storekit` in a test session: buying,
/// a refund, a subscription that lapses, and the free week offered.
@MainActor @Suite(.serialized)
struct PlusStoreKitTests {
    private static let config = RepoFiles.ios.appendingPathComponent("TrekPlus.storekit")

    private func session() throws -> SKTestSession {
        let session = try SKTestSession(contentsOf: Self.config)
        session.resetToDefaultState()
        session.clearTransactions()
        session.disableDialogs = true
        return session
    }

    private func store() throws -> PlusStore {
        let name = "PlusStoreKitTests"
        let defaults = try #require(UserDefaults(suiteName: name))
        defaults.removePersistentDomain(forName: name)
        return PlusStore(defaults: defaults, override: nil)
    }

    /// The test session tells StoreKit's daemon, which lists the change a moment later: ask again
    /// until it's there (or forty-five seconds have gone). In a full run, with every other suite going, the
    /// daemon has taken more than fifteen seconds for a purchase or an expiry; alone, well under one.
    /// `again`: said to the session again each second until then (its `expireSubscription` is
    /// sometimes lost when it comes just after another change).
    private func refresh(_ store: PlusStore, again: (() throws -> Void)? = nil, until done: (Entitlements) -> Bool) async {
        let end = ContinuousClock.now + .seconds(45)
        var said = ContinuousClock.now
        repeat {
            await store.refresh()
            if done(store.entitlements) { return }
            try? await Task.sleep(for: .milliseconds(100))
            if let again, ContinuousClock.now - said > .seconds(1) {
                try? again()
                said = .now
            }
        } while ContinuousClock.now < end
    }

    @Test func theProductsAndTheFreeWeek() async throws {
        let session = try session()
        defer { session.clearTransactions() }
        let store = try store()
        await store.loadProducts()
        #expect(store.productsError == nil)
        #expect(Set(store.products.keys) == Set(PlusProduct.allCases))
        #expect(store.products[.annual]?.price == Decimal(string: "29.99"))
        #expect(store.products[.monthly]?.price == Decimal(string: "4.99"))
        #expect(store.products[.lifetime]?.price == Decimal(string: "79.99"))
        #expect(store.products[.lifetime]?.type == .nonConsumable)
        #expect(store.products[.lifetime]?.isFamilyShareable == false)
        #expect(store.products[.annual]?.isFamilyShareable == false)
        for id in [PlusProduct.annual, .monthly] {
            let offer = store.products[id]?.subscription?.introductoryOffer
            #expect(offer?.paymentMode == .freeTrial)
            #expect(offer?.period == .weekly)
            #expect(store.products[id]?.subscription?.subscriptionGroupID == store.products[.annual]?.subscription?.subscriptionGroupID)
        }
        #expect(store.products[.annual]?.subscription?.subscriptionPeriod == .yearly)
        #expect(store.products[.monthly]?.subscription?.subscriptionPeriod == .monthly)
        #expect(store.trialEligible)
    }

    @Test func buyingLifetimeThenARefund() async throws {
        let session = try session()
        defer { session.clearTransactions() }
        let store = try store()
        await store.refresh()
        #expect(!store.entitlements.plus)

        let bought = try await session.buyProduct(identifier: PlusProduct.lifetime.rawValue)
        await refresh(store) { $0.plus }
        #expect(store.entitlements.source == .lifetime)

        try session.refundTransaction(identifier: UInt(bought.id))
        await refresh(store) { !$0.plus }
        #expect(store.entitlements == .free)
    }

    @Test func theFirstFreeAnswerAppliesTheComputerLimit() async throws {
        let session = try session()
        defer { session.clearTransactions() }
        let store = try store()
        let model = AppModel(plus: store)
        #expect(model.computerAllowance == .max)
        var applied: [Int] = []
        store.changed = { _ in applied.append(model.computerAllowance) }

        await store.refresh()
        #expect(store.known)
        #expect(applied == [1])
        await store.refresh()
        #expect(applied == [1], "an unchanged answer doesn't reconnect machines")
    }

    @Test func restoreFindsLifetimeWithNoLocalCache() async throws {
        let session = try session()
        defer { session.clearTransactions() }
        _ = try await session.buyProduct(identifier: PlusProduct.lifetime.rawValue)
        let store = try store()
        #expect(!store.known)
        await store.restore()
        #expect(store.entitlements.source == .lifetime)
        #expect(store.note == nil)
        #expect(!store.busy)
    }

    @Test func aSubscriptionThatLapsesEndsPlus() async throws {
        let session = try session()
        defer { session.clearTransactions() }
        let store = try store()
        let bought = try await session.buyProduct(identifier: PlusProduct.annual.rawValue)
        await refresh(store) { $0.plus }
        guard case .subscription(let product, _, _) = store.entitlements.source else {
            Issue.record("expected a subscription, got \(String(describing: store.entitlements.source))")
            return
        }
        #expect(product == PlusProduct.annual.rawValue)

        // Cancelled, then its period ends (one that still renews would be renewed at once).
        try session.disableAutoRenewForTransaction(identifier: UInt(bought.id))
        await refresh(store) { if case .subscription(_, _, false) = $0.source { true } else { false } }
        #expect(store.entitlements.summary().hasPrefix("Yearly, ends "))
        let expire = { try session.expireSubscription(productIdentifier: PlusProduct.annual.rawValue) }
        try expire()
        await refresh(store, again: expire) { !$0.plus }
        #expect(store.entitlements == .free)
    }

    @Test func lifetimeOverAMonthlyThatStillRenews() async throws {
        let session = try session()
        defer { session.clearTransactions() }
        let store = try store()
        _ = try await session.buyProduct(identifier: PlusProduct.monthly.rawValue)
        _ = try await session.buyProduct(identifier: PlusProduct.lifetime.rawValue)
        await refresh(store) { $0.source == .lifetime && $0.subscriptionStillRenews }
        #expect(store.entitlements.source == .lifetime)
        #expect(store.entitlements.subscriptionStillRenews)
    }
}
