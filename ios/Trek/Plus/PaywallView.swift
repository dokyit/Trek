import StoreKit
import SwiftUI

/// Trek Plus: what it adds, the three ways to have it (yearly, picked first; monthly; lifetime),
/// and Apple's words for each: the price after the free week, that it renews until cancelled and
/// where to cancel. Restore Purchases, Manage Subscription, Terms and Privacy at the foot. With
/// Plus already, what it came from instead of the plans.
///
/// `feature`: what asked for it, said at the top. A sheet of its own, or inside another sheet
/// (New thread shows it in place of its composer).
struct PaywallView: View {
    var feature: PlusFeature? = nil
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @Environment(\.purchase) private var purchase
    @Environment(\.openURL) private var openURL
    @State private var picked: PlusProduct = .annual
    @State private var managing = false
    @State private var redeeming = false

    /// Apple's standard licence (the EULA App Store Connect applies when an app names none of its
    /// own), which covers the app's purchases; the site's terms page says so for the app.
    static let terms = URL(string: "https://www.apple.com/legal/internet-services/itunes/dev/stdeula/")!
    static let privacy = URL(string: "https://trekdesktop.com/privacy/#the-iphone-app")!

    private var store: PlusStore { model.plus }
    private var entitlements: Entitlements { store.entitlements }
    /// The plans offered: all three without Plus; Lifetime alone to a subscriber; none after that.
    private var offered: [PlusProduct] {
        switch entitlements.source {
        case nil: PlusProduct.allCases
        case .subscription: [.lifetime]
        case .lifetime, .grandfathered: []
        }
    }
    /// The plans offered that the App Store listed (it leaves out any it couldn't find).
    private var available: [PlusProduct] { offered.filter { store.products[$0] != nil } }

    /// Yearly when it's there, else the first listed: the plan picked to begin with, and again
    /// when the one picked isn't offered any more.
    private func pickAvailable() {
        guard !available.contains(picked) else { return }
        picked = available.contains(.annual) ? .annual : available.first ?? picked
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 22) {
                    header
                    if entitlements.plus { status }
                    // Asked for a thread or a model: the way that's free comes before the price.
                    if planFirst { chatGPTPlan }
                    features
                    if !planFirst { chatGPTPlan }
                    if !offered.isEmpty { plans }
                    // What a purchase or a restore came to, with Plus or without.
                    if let note = store.note {
                        Text(note)
                            .font(.ui(.footnote).weight(.medium))
                            .foregroundStyle(Trek.foreground)
                            .multilineTextAlignment(.center)
                            .fixedSize(horizontal: false, vertical: true)
                            .accessibilityIdentifier("plus-note")
                    }
                    links
                }
                .padding(.horizontal, 20)
                .padding(.bottom, 32)
                .frame(maxWidth: Trek.readableWidth)
                .frame(maxWidth: .infinity)
            }
            .scrollBounceBehavior(.basedOnSize)
            .background { RidgeBackdrop(height: 460, always: true).ignoresSafeArea() }
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button { dismiss() } label: { Image(systemName: "xmark") }
                        .accessibilityLabel("Close")
                        .accessibilityIdentifier("plus-close")
                }
                .plainInBar()
            }
        }
        .task {
            // Eligibility may have changed since this sheet last opened (for example after
            // using the trial on another device). Ask Apple again with the current products.
            if !offered.isEmpty { await store.loadProducts() }
            pickAvailable()
        }
        .onChange(of: available) { pickAvailable() }
        .manageSubscriptionsSheet(isPresented: $managing)
        .redeemsOfferCode(isPresented: $redeeming, store: store)
    }

    // MARK: Parts

    private var header: some View {
        VStack(spacing: 10) {
            Image("TrekMark")
                .resizable()
                .scaledToFit()
                .frame(width: 60, height: 60)
                .shadow(color: Color(hex: 0xFF7A3D).opacity(0.5), radius: 22)
                .accessibilityHidden(true)
            Text("Trek Plus")
                .font(.ui(size: 34, weight: .bold, relativeTo: .largeTitle))
                .tracking(-0.6)
                .foregroundStyle(Trek.foreground)
                .accessibilityAddTraits(.isHeader)
            Text(feature?.reason ?? "More of Trek on your \(ThisDevice.noun).")
                .font(.ui(.body))
                .foregroundStyle(Trek.muted)
                .multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(.top, 18)
    }

    /// With Plus: where it came from, and what to do about a subscription.
    private var status: some View {
        VStack(alignment: .leading, spacing: 8) {
            Label {
                Text(entitlements.source == .grandfathered ? "Trek Plus is yours" : "You have Trek Plus")
                    .font(.ui(.headline))
            } icon: {
                Image(systemName: "checkmark.seal.fill").foregroundStyle(Trek.done)
            }
            Text(statusLine)
                .font(.ui(.subheadline))
                .foregroundStyle(Trek.muted)
                .fixedSize(horizontal: false, vertical: true)
            if entitlements.subscriptionStillRenews {
                Text(Self.lifetimeCancelNote)
                    .font(.ui(.footnote).weight(.medium))
                    .foregroundStyle(Trek.foreground)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentCard(radius: 22)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("plus-status")
    }

    private var statusLine: String {
        switch entitlements.source {
        case .grandfathered: "You had Trek from the App Store before Plus came, so everything in it is included, free, for as long as you keep the app."
        case .lifetime: "Lifetime: bought once, yours to keep."
        case .subscription: entitlements.summary() + ". Change or cancel it with Manage Subscription."
        case nil: ""
        }
    }

    /// What Plus adds, then what stays free.
    private var features: some View {
        VStack(alignment: .leading, spacing: 14) {
            ForEach(Self.listed) { f in
                HStack(alignment: .top, spacing: 12) {
                    Image(symbol: f.symbol)
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundStyle(f == feature ? Trek.onEmber : Trek.foreground)
                        .frame(width: 30, height: 30)
                        .background(f == feature ? Trek.ember : Trek.foreground.opacity(0.08),
                                    in: RoundedRectangle(cornerRadius: 9, style: .continuous))
                    VStack(alignment: .leading, spacing: 2) {
                        Text(f.title).font(.ui(.subheadline).weight(.semibold)).foregroundStyle(Trek.foreground)
                        Text(f.detail).font(.ui(.footnote)).foregroundStyle(Trek.muted)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .accessibilityElement(children: .combine)
            }
            Divider()
            Text("Always free: one computer, every thread, approvals and answers, notifications, dictation and feedback.")
                .font(.ui(.footnote))
                .foregroundStyle(Trek.muted)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(18)
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentCard(radius: 24)
    }

    private var planFirst: Bool {
        !entitlements.plus && (feature == .newThreads || feature == .deviceModels) && ChatGPTAccounts.shared.active == nil
    }

    /// With Plus or without: the user's own ChatGPT plan, which Trek doesn't charge for.
    private var chatGPTPlan: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .top, spacing: 12) {
                AgentGlyph(key: "openai", size: 22)
                    .frame(width: 30, height: 30)
                VStack(alignment: .leading, spacing: 2) {
                    Text("Use your ChatGPT plan").font(.ui(.subheadline).weight(.semibold)).foregroundStyle(Trek.foreground)
                    Text(PlusFeature.chatGPTSplit)
                        .font(.ui(.footnote)).foregroundStyle(Trek.muted)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .accessibilityElement(children: .combine)
            BesideOrOver(spacing: 18) {
                if ChatGPTAccounts.shared.active == nil {
                    NavigationLink("Set it up") { ChatGPTView() }
                        .accessibilityIdentifier("plus-chatgpt")
                }
                Link("Learn more", destination: ChatGPTEndpoints.help)
            }
            .font(.ui(.footnote).weight(.semibold))
            .tint(Trek.link)
            .padding(.leading, 42)
        }
        .padding(18)
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentCard(radius: 24)
    }

    /// The features listed, in order: only what the phone has now (widgets and pets aren't on
    /// it, and nothing here says they're coming).
    static let listed: [PlusFeature] = [.moreComputers, .newThreads, .deviceModels, .webPages, .liveActivityRows, .voice, .themes]

    @ViewBuilder
    private var plans: some View {
        VStack(spacing: 10) {
            if available.isEmpty {
                if store.loadingProducts {
                    ProgressView().padding(24)
                } else {
                    VStack(spacing: 10) {
                        Text(store.productsError ?? (store.products.isEmpty ? "Loading…" : "The App Store didn't list this plan. Try again in a moment."))
                            .font(.ui(.footnote))
                            .foregroundStyle(Trek.muted)
                            .multilineTextAlignment(.center)
                        Button("Try again") { Task { await store.loadProducts() } }
                            .buttonStyle(.content)
                    }
                    .padding(16)
                }
            } else {
                ForEach(available) { id in
                    if let product = store.products[id] {
                        PlusPlanCard(plan: id, product: product, words: words(id, product), selected: picked == id) {
                            withAnimation(.snappy(duration: 0.2)) { picked = id }
                        }
                    }
                }
                if let product = store.products[picked] {
                    buy(product)
                }
            }
        }
    }

    private func buy(_ product: Product) -> some View {
        let w = words(picked, product)
        return VStack(spacing: 10) {
            Button {
                Task {
                    store.purchasing(true)
                    defer { store.purchasing(false) }
                    do {
                        await store.finish(try await purchase(product))
                    } catch {
                        store.purchaseFailed(error)
                    }
                }
            } label: {
                Group {
                    if store.busy { ProgressView().tint(Trek.onEmber) } else { Text(w.action) }
                }
                .font(.ui(.body).weight(.semibold))
                .foregroundStyle(Trek.onEmber)
                .frame(maxWidth: .infinity)
            }
            .buttonStyle(.contentProminent)
            .tint(Trek.ember)
            .controlSize(.extraLarge)
            .disabled(store.busy)
            .accessibilityIdentifier("plus-buy")

            Text(w.terms)
                .font(.ui(.caption))
                .foregroundStyle(Trek.muted)
                .multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("plus-terms")
            if picked == .lifetime {
                Text(Self.lifetimeCancelNote)
                    .font(.ui(.caption).weight(.medium))
                    .foregroundStyle(Trek.foreground.opacity(0.85))
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.top, 4)
    }

    static let lifetimeCancelNote = "Subscribed already? Lifetime doesn't end your subscription: cancel it in Settings › your name › Subscriptions so it isn't charged again."

    /// Restore, Manage Subscription, Terms and Privacy.
    private var links: some View {
        VStack(spacing: 12) {
            HStack(spacing: 10) {
                Button {
                    Task { await store.restore() }
                } label: {
                    Text("Restore Purchases").frame(maxWidth: .infinity)
                }
                .accessibilityIdentifier("plus-restore")
                Button {
                    managing = true
                } label: {
                    Text("Manage Subscription").frame(maxWidth: .infinity)
                }
                .accessibilityIdentifier("plus-manage")
            }
            .buttonStyle(.content)
            .font(.ui(.footnote).weight(.semibold))
            .disabled(store.busy)
            if entitlements.mayRedeem {
                Button("Redeem Code") { redeeming = true }
                    .font(.ui(.footnote).weight(.semibold))
                    .tint(Trek.link)
                    .disabled(store.busy)
                    .accessibilityIdentifier("plus-redeem")
            }
            HStack(spacing: 18) {
                Link("Terms of Use", destination: Self.terms)
                Text("·").foregroundStyle(Trek.muted).accessibilityHidden(true)
                Link("Privacy", destination: Self.privacy)
            }
            .font(.ui(.footnote))
            .tint(Trek.link)
            Text("No account. Purchases are Apple's: Trek sees none of them, and this app sends no usage data.")
                .font(.ui(.caption))
                .foregroundStyle(Trek.muted)
                .multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    // MARK: Words

    /// A plan's words: its title, price line, the line under it, its badge, the button and the
    /// terms under the button, all from what the App Store says of it (price, period, offer).
    struct Words: Equatable {
        var title: String
        var price: String
        var detail: String
        var badge: String?
        var action: String
        var terms: String
    }

    private func words(_ plan: PlusProduct, _ product: Product) -> Words {
        let monthly = store.products[.monthly]
        let trial = store.trialEligible ? product.subscription?.introductoryOffer.flatMap { $0.paymentMode == .freeTrial ? $0.period : nil } : nil
        return Self.words(plan, price: product.displayPrice, amount: product.price, format: product.priceFormatStyle,
                          period: product.subscription.map { PlanPeriod($0.subscriptionPeriod) }, trial: trial.map(PlanPeriod.init),
                          monthly: monthly?.price)
    }

    static let cancelWhere = "Settings › your name › Subscriptions"

    /// The words, from plain values (tests give their own).
    static func words(_ plan: PlusProduct, price: String, amount: Decimal, format: Decimal.FormatStyle.Currency,
                      period: PlanPeriod?, trial: PlanPeriod?, monthly: Decimal?) -> Words {
        guard plan.isSubscription, let period else {
            return Words(title: "Lifetime", price: "\(price) once", detail: "Pay once, keep Plus.", badge: nil,
                         action: "Buy Lifetime for \(price)",
                         terms: "One payment, charged to your Apple Account when you confirm. Not a subscription: nothing renews.")
        }
        let per = every(period)
        var detail = plan == .annual ? "Billed yearly" : "Billed monthly"
        var badge: String?
        if plan == .annual, period.unit == .year, period.value == 1 {
            let perMonth = (amount / 12).formatted(format)
            detail = "\(perMonth) a month, billed yearly"
            if let saving = saving(annual: amount, monthly: monthly) { badge = "Save \(saving)%" }
        }
        if let trial {
            let free = length(trial)
            return Words(title: plan == .annual ? "Yearly" : "Monthly", price: "\(price) \(per)", detail: "\(free) free, then \(detail.lowercased())",
                         badge: badge, action: "Start \(free) free trial",
                         terms: "Free for \(free), then \(price) \(per). Your Apple Account is charged when the trial ends, and the subscription renews automatically \(each(period)) until you cancel it at least 24 hours before the end of the trial or period. Cancel anytime in \(cancelWhere).")
        }
        return Words(title: plan == .annual ? "Yearly" : "Monthly", price: "\(price) \(per)", detail: detail, badge: badge,
                     action: "Subscribe for \(price) \(per)",
                     terms: "Charged to your Apple Account when you confirm. Renews automatically \(each(period)) at \(price) until you cancel it at least 24 hours before the end of the period. Cancel anytime in \(cancelWhere).")
    }

    /// The whole percent a year saves on twelve months, rounded down so it never claims more.
    static func saving(annual: Decimal, monthly: Decimal?) -> Int? {
        guard let monthly, monthly > 0 else { return nil }
        let ratio = NSDecimalNumber(decimal: annual / (monthly * 12)).doubleValue
        let percent = Int(((1 - ratio) * 100).rounded(.down))
        return percent > 0 ? percent : nil
    }

    /// "1 week", "3 days", "1 month".
    static func length(_ p: PlanPeriod) -> String {
        "\(p.value) \(p.unit.rawValue)\(p.value == 1 ? "" : "s")"
    }

    /// "a year", "every 3 months".
    static func every(_ p: PlanPeriod) -> String {
        p.value == 1 ? "a \(p.unit.rawValue)" : "every \(length(p))"
    }

    /// "each year", "every 3 months".
    static func each(_ p: PlanPeriod) -> String {
        p.value == 1 ? "each \(p.unit.rawValue)" : "every \(length(p))"
    }
}

/// A subscription's or an offer's period, as the words need it (StoreKit's has no initializer to
/// test with).
struct PlanPeriod: Equatable, Sendable {
    enum Unit: String, Sendable { case day, week, month, year }
    var value: Int
    var unit: Unit

    init(value: Int, unit: Unit) {
        self.value = value
        self.unit = unit
    }

    init(_ p: Product.SubscriptionPeriod) {
        value = p.value
        unit = switch p.unit {
        case .day: .day
        case .week: .week
        case .month: .month
        case .year: .year
        @unknown default: .month
        }
    }
}

/// One plan to pick: its name and badge, its price, and the line under it.
private struct PlusPlanCard: View {
    var plan: PlusProduct
    var product: Product
    var words: PaywallView.Words
    var selected: Bool
    var action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(alignment: .center, spacing: 14) {
                Image(systemName: selected ? "largecircle.fill.circle" : "circle")
                    .font(.system(size: 20, weight: .regular))
                    .foregroundStyle(selected ? Trek.ember : Trek.muted)
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 8) {
                        Text(words.title).font(.ui(.headline)).foregroundStyle(Trek.foreground)
                        if let badge = words.badge {
                            Text(badge)
                                .font(.ui(.caption).weight(.bold))
                                .foregroundStyle(Trek.onEmber)
                                .padding(.horizontal, 8)
                                .padding(.vertical, 3)
                                .background(Trek.ember, in: Capsule())
                        }
                    }
                    Text(words.detail)
                        .font(.ui(.footnote))
                        .foregroundStyle(Trek.muted)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 8)
                Text(words.price)
                    .font(.ui(.subheadline).weight(.semibold).monospacedDigit())
                    .foregroundStyle(Trek.foreground)
                    .multilineTextAlignment(.trailing)
            }
            .padding(16)
            .contentShape(Rectangle())
            .background(Trek.surface, in: RoundedRectangle(cornerRadius: 20, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 20, style: .continuous)
                    .strokeBorder(selected ? Trek.ember : Trek.foreground.opacity(0.08), lineWidth: selected ? 2 : 1)
            )
        }
        .buttonStyle(.press)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
        .accessibilityIdentifier("plus-plan-\(plan == .annual ? "annual" : plan == .monthly ? "monthly" : "lifetime")")
    }
}

/// Shows the paywall the model asks for (`AppModel.paywall`) from wherever it's put: a sheet can
/// only come up over the topmost thing on screen, so the app itself and each sheet that can ask
/// for it has one, and the one that appeared last shows it (as `asksBeforeSharing`).
private struct PaywallPresenter: ViewModifier {
    @Environment(AppModel.self) private var model
    @State private var id = UUID()

    func body(content: Content) -> some View {
        content
            .onAppear {
                model.paywallPresenters.removeAll { $0 == id }
                model.paywallPresenters.append(id)
            }
            .onDisappear { model.paywallPresenters.removeAll { $0 == id } }
            .sheet(item: Binding(get: { model.paywallPresenters.last == id ? model.paywall : nil },
                                 set: { if $0 == nil { model.paywall = nil } })) { ask in
                PaywallView(feature: ask.feature)
            }
    }
}

extension View {
    /// This view can show the paywall the model asks for.
    func showsPaywall() -> some View { modifier(PaywallPresenter()) }

    /// Apple's sheet for an offer code (App Store Connect's one-time or custom codes): Plus comes
    /// on through `Transaction.updates` as a purchase would, and is read again when it closes.
    func redeemsOfferCode(isPresented: Binding<Bool>, store: PlusStore) -> some View {
        offerCodeRedemption(isPresented: isPresented) { result in
            if case .failure(let error) = result {
                store.note = "Couldn't redeem that code: \(error.localizedDescription)"
            }
            Task { await store.refresh() }
        }
    }
}
