import Foundation

/// What Trek Plus adds on the phone. The split between free and Plus lives in `Entitlements.plusOnly`
/// and nowhere else: views and the model ask `allows(_:)`, never whether the user has Plus.
///
/// Free, always, and never asked about: pairing one computer, seeing its threads, answering
/// approvals, questions and plans (in the app and on the Live Activity), notifications, dictation
/// and feedback.
nonisolated enum PlusFeature: String, CaseIterable, Sendable, Identifiable {
    /// More than one paired computer.
    case moreComputers
    /// A row for each thread at work in the Live Activity (free shows the one that matters most).
    case liveActivityRows
    /// Home Screen and Lock Screen widgets.
    case widgets
    /// Starting a thread from the phone, on a computer or on the phone itself. One on the user's
    /// ChatGPT plan never asks for it (`AppModel.mayStart`).
    case newThreads
    /// Running a thread on the phone itself with any model but Apple's on-device one: a provider
    /// (a key, or OpenRouter's sign-in) or a model downloaded from Hugging Face. Seeing them, in
    /// the picker and in Settings, is free; choosing one to run, adding a key or downloading one
    /// is Plus. Apple Intelligence and the user's ChatGPT plan are never asked about
    /// (`AppModel.isDeviceModel`).
    case deviceModels
    /// What Trek itself adds to a thread on the phone: its tools (`PhoneTools.all`; today, reading
    /// the web page behind a link). The models and the user's ChatGPT plan are whole without it.
    case webPages
    /// Asking Trek by voice, from Shortcuts or the Action button (the App Intents). Dictation in
    /// the composer is free.
    case voice
    /// Trek's built-in themes, the other app icons and background art. "Match your Mac", light or
    /// dark and text size stay free.
    case themes
    /// Pets, when the phone has them.
    case pets

    var id: String { rawValue }
}

/// The products, as App Store Connect and `ios/TrekPlus.storekit` name them. The ids share the
/// `dev.trek.` prefix of the app's bundle ids (`dev.trek.TrekMobile`, the Mac's `dev.trek.Trek`).
nonisolated enum PlusProduct: String, CaseIterable, Sendable, Identifiable {
    case annual = "dev.trek.plus.annual"
    case monthly = "dev.trek.plus.monthly"
    case lifetime = "dev.trek.plus.lifetime"

    /// The subscription group both subscriptions are in.
    static let group = "Trek Plus"

    var id: String { rawValue }
    var isSubscription: Bool { self != .lifetime }
}

/// Whether this Apple Account has Trek Plus on this phone, and why.
nonisolated struct Entitlements: Equatable, Sendable, Codable {
    enum Source: Equatable, Sendable, Codable {
        /// An active subscription: when its period ends, and whether it renews then (nil: not known).
        case subscription(product: String, periodEnds: Date?, autoRenews: Bool?)
        /// Bought once.
        case lifetime
        /// Got the app from the App Store at or before 0.4.80, when everything was free.
        case grandfathered
    }

    /// Nil: free.
    var source: Source?
    /// Lifetime was bought while a subscription still renews: buying it doesn't cancel that, so
    /// the paywall says to (Settings › Apple Account › Subscriptions).
    var subscriptionStillRenews = false

    static let free = Entitlements(source: nil)

    var plus: Bool { source != nil }

    /// An offer code can still add something: free, or subscribed (a code for Lifetime). Not with
    /// Lifetime or grandfathered, which have everything for good.
    var mayRedeem: Bool {
        switch source {
        case nil, .subscription: true
        case .lifetime, .grandfathered: false
        }
    }

    /// The features only Plus has. Take one out of this set and it's free for everybody.
    static let plusOnly: Set<PlusFeature> = Set(PlusFeature.allCases)

    func allows(_ feature: PlusFeature) -> Bool { plus || !Self.plusOnly.contains(feature) }

    /// How many paired computers stay connected.
    var computers: Int { allows(.moreComputers) ? .max : 1 }
    /// How many threads the Live Activity gives a row of their own.
    var liveActivityRows: Int { allows(.liveActivityRows) ? .max : 1 }

    /// Which of the pairings (oldest first) connect, and which wait for Plus. A pairing that waits
    /// isn't forgotten: it connects again the moment Plus is back.
    func split<T>(_ paired: [T]) -> (connected: [T], paused: [T]) {
        let n = min(computers, paired.count)
        return (Array(paired.prefix(n)), Array(paired.dropFirst(n)))
    }

    /// Whether pairing with `hostId` is allowed beside `paired` (the host ids already paired, oldest
    /// first). Pairing one of those again always is; a new one while the free computer is taken
    /// isn't. A pairing whose machine isn't known yet (typed by hand) counts as new.
    func mayPair(hostId: String?, paired: [String]) -> Bool {
        if let hostId, paired.contains(hostId) { return true }
        return paired.count < computers
    }
}

// MARK: Working it out

/// A verified transaction, as far as Plus cares (a StoreKit `Transaction`, or a test's).
nonisolated struct PlusTransaction: Equatable, Sendable {
    var productID: String
    /// When its subscription period ends; nil for a purchase that doesn't.
    var expires: Date?
    /// Whether the subscription renews when its period ends (nil: not known, or not a subscription).
    var autoRenews: Bool? = nil
    /// Refunded, or taken back by Apple: it gives nothing.
    var revoked: Date?
    /// A subscription replaced by a higher one in the group: the new one counts.
    var upgraded = false
    /// Shared by a family member. Trek Plus isn't shared (Family Sharing is off for its products),
    /// so a shared one gives nothing even if one arrives.
    var familyShared = false
}

/// The verified app transaction: where and in which build this Apple Account first got the app.
nonisolated struct PlusAppTransaction: Equatable, Sendable {
    enum Environment: Sendable { case production, sandbox, xcode }
    var environment: Environment
    /// On iOS, the build (`CFBundleVersion`) first downloaded: Trek's store builds are dated,
    /// `202612081712`.
    var originalAppVersion: String
}

extension Entitlements {
    /// The App Store build of 0.4.80, the last version before Plus (App Store Connect: Trek's
    /// 0.4.80 builds were 202612081412, 202612081540 and 202612081712, and 202612081712 is the one
    /// on the store). Whoever first got the app in it or earlier keeps everything, free.
    static let grandfatheredThroughBuild: Int64 = 202_612_081_712
    /// The same, for a version given as `x.y.z` rather than a build.
    static let grandfatheredThroughVersion = [0, 4, 80]

    /// From the verified transactions `Transaction.currentEntitlements` lists (active subscriptions,
    /// purchases not refunded) and the verified app transaction. Only the App Store's own production
    /// environment grandfathers: in the sandbox and TestFlight `originalAppVersion` is always "1.0",
    /// and in Xcode it is the build being run, which would let every test build through.
    static func resolve(_ transactions: [PlusTransaction], app: PlusAppTransaction?) -> Entitlements {
        let counting = transactions.filter { t in
            t.revoked == nil && !t.upgraded && !t.familyShared && PlusProduct(rawValue: t.productID) != nil
        }
        let subscriptions = counting.filter { PlusProduct(rawValue: $0.productID)?.isSubscription == true }
        if counting.contains(where: { $0.productID == PlusProduct.lifetime.rawValue }) {
            return Entitlements(source: .lifetime, subscriptionStillRenews: subscriptions.contains { $0.autoRenews != false })
        }
        if let sub = subscriptions.max(by: { ($0.expires ?? .distantFuture) < ($1.expires ?? .distantFuture) }) {
            return Entitlements(source: .subscription(product: sub.productID, periodEnds: sub.expires, autoRenews: sub.autoRenews))
        }
        if let app, grandfathered(app) { return Entitlements(source: .grandfathered) }
        return .free
    }

    static func grandfathered(_ app: PlusAppTransaction) -> Bool {
        guard app.environment == .production else { return false }
        let v = app.originalAppVersion.trimmingCharacters(in: .whitespaces)
        if !v.isEmpty, v.allSatisfy(\.isASCIIDigit), let build = Int64(v) {
            return build <= grandfatheredThroughBuild
        }
        let parts = v.split(separator: ".", omittingEmptySubsequences: false).map { Int($0) }
        guard !parts.isEmpty, parts.allSatisfy({ $0 != nil }) else { return false }
        let version = parts.compactMap { $0 }
        for i in 0..<max(version.count, grandfatheredThroughVersion.count) {
            let a = i < version.count ? version[i] : 0
            let b = i < grandfatheredThroughVersion.count ? grandfatheredThroughVersion[i] : 0
            if a != b { return a < b }
        }
        return true
    }
}

// MARK: Saying it

extension Entitlements {
    /// Settings' line for it.
    func summary(now: Date = .now) -> String {
        switch source {
        case nil: return "Free"
        case .lifetime: return "Lifetime"
        case .grandfathered: return "Included: you were here early"
        case .subscription(let product, let ends, let renews):
            let plan = product == PlusProduct.annual.rawValue ? "Yearly" : "Monthly"
            guard let ends, let renews else { return plan }
            return "\(plan), \(renews ? "renews" : "ends") \(ends.formatted(.dateTime.day().month(.abbreviated).year()))"
        }
    }
}

extension PlusFeature {
    /// What's free with the user's ChatGPT plan and what Plus adds to it: the same words in
    /// Settings › This iPhone, on ChatGPT's page and on the paywall.
    static let chatGPTSplit = "Free in Trek, with or without Trek Plus. Plus adds opening links, other models and starting threads on your computer."

    /// What the paywall says it gives.
    var title: String {
        switch self {
        case .moreComputers: "Every computer you use"
        case .liveActivityRows: "Every thread at work, on the Lock Screen"
        case .widgets: "Widgets"
        case .newThreads: "Start threads from your \(ThisDevice.noun)"
        case .deviceModels: "Any model on this \(ThisDevice.noun)"
        case .webPages: "Threads that open links"
        case .voice: "Ask Trek by voice"
        case .themes: "Themes, icons and art"
        case .pets: "Pets"
        }
    }

    var detail: String {
        switch self {
        case .moreComputers: "Pair more than one Mac or PC; their threads share one list."
        case .liveActivityRows: "A row for each thread in the Live Activity, not just the first."
        case .widgets: "Your threads at a glance on the Home Screen, as they come."
        case .newThreads: "On a computer, or on the \(ThisDevice.noun) itself, with the agent and model you pick."
        case .deviceModels: "Claude, GPT, Gemini and hundreds more with your own key, a server of your own, and open models that run on the \(ThisDevice.noun) itself."
        case .webPages: "Put a link in a thread on this \(ThisDevice.noun) and it reads the page before it answers."
        case .voice: "Hear what needs you, what's running and what your agent did. Answer it, allow it, approve its plan, stop it, or start a thread with any agent and model. From Shortcuts or the Action button."
        case .themes: "Trek's themes, the Lavender and Glass icons, and the background paintings."
        case .pets: "A companion on the trail, when they come to the \(ThisDevice.noun)."
        }
    }

    var symbol: String {
        switch self {
        case .moreComputers: TrekSymbol.computer
        case .liveActivityRows: "list.bullet.rectangle"
        case .widgets: "square.grid.2x2"
        case .newThreads: TrekSymbol.newThread
        case .deviceModels: TrekSymbol.models
        case .webPages: "link"
        case .voice: "waveform"
        case .themes: "paintpalette"
        case .pets: "pawprint"
        }
    }

    /// Why the paywall came up, at its top.
    var reason: String {
        switch self {
        case .moreComputers: "Free Trek connects one computer. Plus pairs as many as you use."
        case .liveActivityRows: "Free Trek shows one thread in the Live Activity. Plus shows them all."
        case .widgets: "Widgets come with Trek Plus."
        case .newThreads: "Starting threads from your \(ThisDevice.noun) comes with Trek Plus. On your ChatGPT plan it's free."
        case .deviceModels: "Models other than Apple Intelligence and your ChatGPT plan come with Trek Plus on this \(ThisDevice.noun)."
        case .webPages: "Opening links from a thread on this \(ThisDevice.noun) comes with Trek Plus."
        case .voice: "Asking Trek by voice comes with Trek Plus."
        case .themes: "Themes, icons and art come with Trek Plus."
        case .pets: "Pets come with Trek Plus."
        }
    }
}

private extension Character {
    var isASCIIDigit: Bool { ("0"..."9").contains(self) }
}
