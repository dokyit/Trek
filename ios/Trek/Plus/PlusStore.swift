import Foundation
import StoreKit
import os

private let plusLog = Logger(subsystem: "dev.trek.TrekMobile", category: "plus")

/// Trek Plus through StoreKit 2: the products, the purchase, Restore, and whether this Apple Account
/// has Plus (`Entitlements`), from `Transaction.currentEntitlements`, `Transaction.updates` and the
/// verified `AppTransaction`. No account and no server: the App Store and this phone decide it, and
/// nothing about a purchase is sent anywhere by the app (no app account token, no analytics).
@MainActor @Observable
final class PlusStore {
    /// What the features ask. Until StoreKit has answered this launch, the last answer it gave.
    private(set) var entitlements: Entitlements
    /// StoreKit has answered at least once, this launch or an earlier one. Until then nothing is
    /// taken away (a phone updated from 0.4.80 keeps its machines while the answer comes).
    private(set) var known: Bool
    /// StoreKit has answered this launch.
    private(set) var resolved = false

    private(set) var products: [PlusProduct: Product] = [:]
    private(set) var loadingProducts = false
    /// Why the products couldn't be loaded (no network, the App Store unreachable).
    private(set) var productsError: String?
    /// This Apple Account can still have the group's free week (Apple allows one per group).
    private(set) var trialEligible = false
    /// A purchase or a restore under way.
    private(set) var busy = false
    /// What the last purchase or restore came to, for the paywall to say.
    var note: String?

    /// Told when `entitlements` changes (the model pauses or resumes machines).
    @ObservationIgnored var changed: ((Entitlements) -> Void)?
    @ObservationIgnored private var listener: Task<Void, Never>?
    /// Bumped by each `refresh`: one that a later one overtook while it waited on StoreKit
    /// doesn't write its older answer over the newer one.
    @ObservationIgnored private var refreshes = 0
    @ObservationIgnored private let defaults: UserDefaults
    @ObservationIgnored private let override: Entitlements?

    static let cacheKey = "plusEntitlements"

    init(defaults: UserDefaults = .standard, override: Entitlements? = PlusStore.launchOverride) {
        self.defaults = defaults
        self.override = override
        if let override {
            entitlements = override
            known = true
        } else if let data = defaults.data(forKey: Self.cacheKey), let cached = try? JSONDecoder().decode(Entitlements.self, from: data) {
            entitlements = cached
            known = true
        } else {
            entitlements = .free
            known = false
        }
    }

    /// From launch on: purchases made elsewhere (another device, Ask to Buy, a renewal), refunds and
    /// revocations arrive on `Transaction.updates`, and each one is worked out afresh.
    func start() {
        guard listener == nil else { return }
        listener = Task { [weak self] in
            for await update in Transaction.updates {
                if case .verified(let t) = update { await t.finish() }
                await self?.refresh()
            }
        }
        Task { [weak self] in
            for await pending in Transaction.unfinished {
                if case .verified(let t) = pending { await t.finish() }
            }
            await self?.refresh()
        }
    }

    /// Asks StoreKit again what this Apple Account has.
    func refresh() async {
        if let override {
            set(override)
            return
        }
        refreshes += 1
        let this = refreshes
        var found: [PlusTransaction] = []
        for await result in Transaction.currentEntitlements {
            // Only what the App Store signed for this device counts.
            guard case .verified(let t) = result, PlusProduct(rawValue: t.productID) != nil else { continue }
            found.append(await Self.facts(t))
        }
        let app = await Self.appTransaction()
        guard this == refreshes else { return }
        set(.resolve(found, app: app))
        resolved = true
    }

    /// Waits for this launch's answer, at most `patience` (an intent iOS started the app for).
    func settle(within patience: Duration = .seconds(3)) async {
        let end = ContinuousClock.now + patience
        while !resolved, override == nil, ContinuousClock.now < end {
            try? await Task.sleep(for: .milliseconds(50))
        }
    }

    private func set(_ new: Entitlements) {
        let was = entitlements
        let wasKnown = known
        entitlements = new
        known = true
        if override == nil, let data = try? JSONEncoder().encode(new) { defaults.set(data, forKey: Self.cacheKey) }
        // The first Free answer ends the temporary allowance for existing computers too.
        if new != was || !wasKnown {
            plusLog.info("Trek Plus: \(new.plus ? "on" : "off", privacy: .public)")
            changed?(new)
        }
    }

    // MARK: Products

    func loadProducts() async {
        guard !loadingProducts else { return }
        loadingProducts = true
        trialEligible = false
        defer { loadingProducts = false }
        do {
            let found = try await Product.products(for: PlusProduct.allCases.map(\.rawValue))
            var out: [PlusProduct: Product] = [:]
            for p in found { if let id = PlusProduct(rawValue: p.id) { out[id] = p } }
            products = out
            productsError = out.isEmpty ? "The App Store didn't list Trek Plus. Try again in a moment." : nil
            if let sub = out[.annual]?.subscription ?? out[.monthly]?.subscription {
                trialEligible = await sub.isEligibleForIntroOffer
            }
        } catch {
            productsError = "Couldn't reach the App Store. Check the connection and try again."
            plusLog.error("products: \(error.localizedDescription, privacy: .public)")
        }
    }

    /// What a purchase came to. True when it gave Plus.
    @discardableResult
    func finish(_ result: Product.PurchaseResult) async -> Bool {
        switch result {
        case .success(.verified(let t)):
            await t.finish()
            await refresh()
            note = nil
            return entitlements.plus
        case .success(.unverified):
            note = "The App Store's receipt for that couldn't be checked, so Plus isn't on. Try Restore Purchases."
            return false
        case .pending:
            note = "Waiting for approval. Plus turns on by itself once it's approved."
            return false
        case .userCancelled:
            return false
        @unknown default:
            return false
        }
    }

    func purchaseFailed(_ error: Error) {
        note = "The purchase didn't go through: \(error.localizedDescription)"
    }

    /// Restore Purchases: the App Store sends this Apple Account's transactions again (it may ask
    /// to sign in), and they're read afresh.
    func restore() async {
        busy = true
        defer { busy = false }
        do {
            try await AppStore.sync()
            await refresh()
            note = entitlements.plus ? nil : "No Trek Plus purchase on this Apple Account."
        } catch StoreKitError.userCancelled {
            note = nil
        } catch {
            note = "Couldn't restore: \(error.localizedDescription)"
        }
    }

    func purchasing(_ on: Bool) { busy = on }

    // MARK: From StoreKit

    private static func facts(_ t: Transaction) async -> PlusTransaction {
        var facts = PlusTransaction(productID: t.productID, expires: t.expirationDate, revoked: t.revocationDate,
                                    upgraded: t.isUpgraded, familyShared: t.ownershipType == .familyShared)
        if t.productType == .autoRenewable, let status = await t.subscriptionStatus,
           case .verified(let renewal) = status.renewalInfo {
            facts.autoRenews = renewal.willAutoRenew
        }
        return facts
    }

    /// The verified app transaction, or nil (none yet, or one that didn't verify: no grandfathering).
    private static func appTransaction() async -> PlusAppTransaction? {
        guard let result = try? await AppTransaction.shared, case .verified(let app) = result else { return nil }
        let environment: PlusAppTransaction.Environment = switch app.environment {
        case .production: .production
        case .xcode: .xcode
        default: .sandbox
        }
        return PlusAppTransaction(environment: environment, originalAppVersion: app.originalAppVersion)
    }

    /// Debug builds: `-TrekPlus free|annual|lifetime|grandfathered` (or YES/NO) sets it, for
    /// screenshots and for trying the gates without a purchase.
    static var launchOverride: Entitlements? {
        #if DEBUG
        switch UserDefaults.standard.string(forKey: "TrekPlus")?.lowercased() {
        case "free", "no", "0": .free
        case "yes", "1", "lifetime": Entitlements(source: .lifetime)
        case "grandfathered": Entitlements(source: .grandfathered)
        case "annual": Entitlements(source: .subscription(product: PlusProduct.annual.rawValue,
                                                          periodEnds: Date.now.addingTimeInterval(365 * 86_400), autoRenews: true))
        default: nil
        }
        #else
        nil
        #endif
    }
}
