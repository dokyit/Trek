import StoreKit
import StoreKitTest
import SwiftUI
import Testing
@testable import Trek

/// The paywall as it is in the app, with the App Store's products from `ios/TrekPlus.storekit`, for
/// screenshots of the simulator itself, and Settings' Trek Plus rows (real Liquid Glass): set `TEST_RUNNER_TREK_PLUS_SHOTS=<dir>`.
/// For each state the test shows the paywall over the app, writes `<dir>/ready-<state>` and waits
/// (a minute at most) for `<dir>/<state>.png`, which whoever runs it takes with
/// `xcrun simctl io <device> screenshot`. Without the variable it does nothing.
@MainActor @Suite(.serialized)
struct PlusShots {
    @Test func paywallStates() async throws {
        guard let path = ProcessInfo.processInfo.environment["TREK_PLUS_SHOTS"] else { return }
        let dir = URL(fileURLWithPath: path)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let config = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("TrekPlus.storekit")
        let session = try SKTestSession(contentsOf: config)
        session.resetToDefaultState()
        session.clearTransactions()
        session.disableDialogs = true
        defer { session.clearTransactions() }

        let defaults = try #require(UserDefaults(suiteName: "PlusShots"))
        defaults.removePersistentDomain(forName: "PlusShots")
        let store = PlusStore(defaults: defaults, override: nil)
        let model = AppModel(plus: store)
        await store.refresh()
        await store.loadProducts()

        // Free, asked for by a second computer: the three plans, yearly picked, the free week.
        try await shoot("paywall-free", dir: dir, PaywallView(feature: .moreComputers), model: model)
        // Scrolled to the foot: Restore, Manage Subscription, Terms and Privacy.
        try await shoot("paywall-free-foot", dir: dir, PaywallView(feature: .moreComputers), model: model, bottom: true)
        // Settings without Plus: the Trek Plus row, and Redeem Code under it.
        try await shoot("settings-free", dir: dir, SettingsView(), model: model)
        // Subscribed (in the free week): Lifetime alone is offered, with the note about cancelling.
        _ = try await session.buyProduct(identifier: PlusProduct.annual.rawValue)
        for _ in 0..<50 where !store.entitlements.plus {
            await store.refresh()
            try await Task.sleep(for: .milliseconds(100))
        }
        try await shoot("paywall-subscribed", dir: dir, PaywallView(), model: model)
    }

    private func shoot(_ name: String, dir: URL, _ view: some View, model: AppModel, bottom: Bool = false) async throws {
        let scene = try #require(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let window = try #require(scene.windows.first { $0.isKeyWindow } ?? scene.windows.first)
        var top = try #require(window.rootViewController)
        while let next = top.presentedViewController { top = next }
        let host = UIHostingController(rootView: view.environment(model).modifier(ShotScroll(bottom: bottom)))
        host.modalPresentationStyle = .pageSheet
        top.present(host, animated: false)
        try await Task.sleep(for: .seconds(2.5))

        let ready = dir.appendingPathComponent("ready-\(name)")
        let shot = dir.appendingPathComponent("\(name).png")
        try? FileManager.default.removeItem(at: shot)
        FileManager.default.createFile(atPath: ready.path, contents: Data())
        for _ in 0..<600 where !FileManager.default.fileExists(atPath: shot.path) {
            try await Task.sleep(for: .milliseconds(100))
        }
        try? FileManager.default.removeItem(at: ready)
        host.dismiss(animated: false)
        try await Task.sleep(for: .seconds(0.5))
        #expect(FileManager.default.fileExists(atPath: shot.path), "nobody took \(name).png within a minute")
    }
}

/// Scrolls the paywall to its end, for the shot of its foot.
private struct ShotScroll: ViewModifier {
    var bottom: Bool
    func body(content: Content) -> some View {
        content.defaultScrollAnchor(bottom ? .bottom : .top)
    }
}
