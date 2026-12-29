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

    /// A thread paused at its usage limit asks nothing of anyone, as on the Mac, whose badge and
    /// "Needs you" leave it out and whose Basecamp lists it for review. (Counted here, the
    /// sidebar and the tab said one more than Basecamp's page.) Its row still says "Paused".
    @Test func aThreadPausedAtItsLimitWaitsOnNobody() {
        func thread(_ id: String, _ state: RunState = .idle, needs: Needs? = nil) -> ThreadSummary {
            ThreadSummary(id: "h:\(id)", title: id, project: ProjectRef(id: "p", name: "trek", hue: 24, monogram: "TR"),
                          agent: AgentRef(key: "codex", name: "Codex"), model: nil, modelLabel: nil, runState: state, needs: needs,
                          section: .inbox, unseen: false, pinned: false, branch: nil, worktree: false, activity: nil,
                          workingSince: nil, updatedAt: 1_791_020_400_000, additions: 0, deletions: 0)
        }
        let paused = thread("paused", needs: Needs(kind: .limit, text: "Paused at its usage limit"))
        let asking = thread("asking", .needsYou, needs: Needs(kind: .approval, text: "Run ./migrate"))
        let broke = thread("broke", .failed, needs: Needs(kind: .failed, text: "It broke"))
        #expect(!paused.waitsOnYou && paused.pausedAtLimit && asking.waitsOnYou && broke.waitsOnYou)
        // Neither under "Needs you" nor among the threads at work: an ordinary row, which says why.
        #expect(!paused.isActive && !paused.atWork)
        #expect(StatusLook.of(paused)?.label == "Paused")
        // What Siri and the widgets say: not waiting on the user, and not finished.
        #expect(Voice.waiting([paused, asking, broke]).map(\.id).sorted() == ["h:asking", "h:broke"])
        #expect(!Voice.isDone(paused))
        #expect(Voice.statusWords(paused, now: Date(timeIntervalSince1970: 1_791_020_460)) == "Not yet. “paused”: Paused at its usage limit.")
        let entity = ThreadEntity(paused)
        #expect(!entity.needsYou && !entity.done && entity.status == "Paused at its usage limit")
        // The limit was lifted while its turn failed: that is a failure, and counts.
        var both = paused; both.runState = .failed
        #expect(both.waitsOnYou)
    }
}
