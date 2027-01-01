import Foundation
import Testing
@testable import Trek

/// A freeze leaves a record of where the main thread was, written while it's still stuck.
@MainActor
struct HangWatchTests {
    @Test func aFreezeIsNotedThenNowAndThenAndItsEnd() {
        var clock = HangClock()
        var said: [HangClock.Event] = []
        for _ in 0..<13 { if let e = clock.waits(0.5) { said.append(e) } }
        #expect(said == [.stuck(2.5), .stuck(3), .stuck(4), .stuck(6)])
        #expect(clock.answered() == .over(6.5))
        // Starting over: a short wait says nothing.
        #expect(clock.waits(2) == nil)
        #expect(clock.answered() == nil)
    }

    /// The main thread held up for real: the record is on disk before it's let go, names the
    /// function that held it, and is closed once it answers.
    @Test func theRecordNamesWhatHeldTheMainThread() async throws {
        let folder = FileManager.default.temporaryDirectory.appending(path: "hangs-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: folder) }
        let watch = HangWatch(folder: folder)
        #expect(watch.latest == nil)
        watch.openedThread()
        watch.start()
        defer { watch.stop() }
        try await Task.sleep(for: .seconds(1))
        // (The first thing noted may be another test that had the main thread before this one.)
        heldUpOnPurpose(until: { watch.latest.flatMap { try? String(contentsOf: $0, encoding: .utf8) }?.contains("heldUpOnPurpose") == true })
        // Read before anything else runs on the main thread.
        let file = try #require(watch.latest)
        let text = try String(contentsOf: file, encoding: .utf8)
        #expect(text.contains("heldUpOnPurpose"), "\(text.prefix(3000))")
        #expect(text.contains("Trek's binary: "))
        #expect(text.contains("A thread was opened"))
        #expect(!text.contains("answered again"))
        var closed = false
        for _ in 0..<50 where !closed {
            try await Task.sleep(for: .milliseconds(200))
            closed = (try? String(contentsOf: file, encoding: .utf8))?.contains("It answered again after") == true
        }
        #expect(closed)
    }

    /// Keeps the main thread until `done`, fifteen seconds at most.
    @inline(never) private func heldUpOnPurpose(until done: () -> Bool) {
        let end = Date.now.addingTimeInterval(15)
        while !done(), Date.now < end { usleep(20_000) }
        usleep(100_000)
    }
}
