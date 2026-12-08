import Foundation
import Testing
@testable import Trek

/// The inbox's "Needs you" and Basecamp's count the same threads, as on the Mac: a waiting
/// sub-agent once, through its parent, and a thread whose pull request is failing in both (the
/// demo's showed 8 in the inbox and 7 in Basecamp).
@MainActor
struct NeedsYouCountTests {
    @Test func basecampCountsWhatTheInboxCounts() async throws {
        let was = UserDefaults.standard.object(forKey: "demoMode")
        defer { UserDefaults.standard.set(was, forKey: "demoMode") }
        let model = AppModel()
        model.startDemo()
        for _ in 0..<200 where model.threads.isEmpty { try await Task.sleep(for: .milliseconds(25)) }
        let link = try #require(model.selected)
        model.loadBasecamp(.today, on: link)
        for _ in 0..<200 where link.basecamp[.today] == nil { try await Task.sleep(for: .milliseconds(25)) }
        let review = try #require(link.basecamp[.today]?.review)

        let inbox = Set(model.needsYou.map(\.id))
        let basecamp = Set(review.filter { $0.needsYou == true }.map(\.threadId))
        #expect(!inbox.isEmpty)
        #expect(basecamp == inbox, "only in the inbox: \(inbox.subtracting(basecamp)); only in Basecamp: \(basecamp.subtracting(inbox))")
        // A failing pull request is in both, with the inbox row's words.
        let ci = try #require(review.first { $0.threadId == "demo:t-tailscale" })
        #expect(ci.status == .failed && ci.label?.hasPrefix("CI failed") == true)
        // A sub-agent waiting is counted once, as its parent.
        #expect(!inbox.contains("demo:t-profile-bench") && inbox.contains("demo:t-profile"))
    }
}
