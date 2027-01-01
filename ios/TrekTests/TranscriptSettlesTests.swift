import SwiftUI
import Testing
import UIKit
@testable import Trek

/// The list stops laying itself out once its rows are measured. A row's own height and the
/// height it's measured at have to agree for that.
@MainActor
struct TranscriptSettlesTests {
    private var threads: [[TItem]] {
        func items(_ bodies: [(ItemBody, Int64?, ItemExtras?)]) -> [TItem] {
            bodies.enumerated().map { TItem(id: "i\($0)", seq: Int64($0), at: $1.1, body: $1.0, extras: $1.2 ?? ItemExtras()) }
        }
        return [items(DemoMac.markdownThread(endingAt: 1_000_000_000)), items(DemoMac.parityThread(endingAt: 1_000_000_000)),
                items(DemoMac.wrapThread(endingAt: 1_000_000_000)),
                items(DemoMac.richThread(60, endingAt: 1_000_000_000).map { ($0.0, $0.1, nil) })]
    }

    @Test(arguments: [375.0, 402, 440], [DynamicTypeSize.large, .accessibility2])
    func theListComesToRest(width: Double, size: DynamicTypeSize) async throws {
        for (n, items) in threads.enumerated() {
            let store = ThreadStore(id: "h:t\(n)", host: "h", summary: nil)
            store.restore(items: items, seq: Int64(items.count), more: false)
            let window = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first.map { UIWindow(windowScene: $0) } ?? UIWindow()
            window.frame = CGRect(x: 0, y: 0, width: width, height: 900)
            let list = TranscriptController()
            window.rootViewController = list
            window.makeKeyAndVisible()
            defer { window.isHidden = true }
            list.loadViewIfNeeded()
            list.setEnvironment(TranscriptEnvironment(model: AppModel(), projectHue: nil, liveThreadID: nil, calm: true, compact: false,
                                                      openThread: nil, dynamicTypeSize: size))
            list.view.frame = window.bounds
            let view = try #require(list.view.subviews.compactMap { $0 as? TranscriptCollectionView }.first)
            var passes = 0
            let after = view.didLayout
            view.didLayout = { passes += 1; after() }
            list.show(store)
            list.update(rows: [.header(store)] + store.blocks.map { b in
                .block(BlockRow(block: b, threadID: store.id, projectName: "", expanded: true, folded: [], endsTurn: true, latest: true,
                                busy: false, retryModels: [], toggle: {}, fold: { _ in }, act: { _ in }))
            } + [.footer(store)], generation: store.generation)
            // Every part of it on screen in turn, from the end up.
            list.pinned = false
            var y = view.contentSize.height
            while y > 0 {
                y -= 600
                view.contentOffset.y = max(0, y)
                view.layoutIfNeeded()
                try await Task.sleep(for: .milliseconds(20))
            }
            // At rest: a quiet half second, within a few.
            var quiet = false
            for _ in 0..<10 where !quiet {
                let before = passes
                try await Task.sleep(for: .milliseconds(500))
                quiet = passes == before
            }
            #expect(quiet, "thread \(n) at \(width) points, \(size): still laying out after \(passes) passes")
        }
    }
}
