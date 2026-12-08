import Foundation
import Testing
@testable import Trek

/// Study from the phone (`study`): the request as the Mac reads it (`crates/trek-remote`), the
/// question card a Mac sends drawn as a card that answers in the thread, and what it's handed
/// when drawn again.
@MainActor
struct StudyTests {
    @Test func aStudySessionIsAskedForAsTheMacReadsIt() {
        let started = ClientMessage.newThread(projectId: "", agent: "claude-code", model: nil, text: "Ratios", worktree: false,
                                              effort: nil, access: nil, plan: false, images: [], study: StudyKind.learn.rawValue)
            .json(id: "3")
        #expect(started["type"] as? String == "new_thread")
        #expect(started["study"] as? String == "learn")
        #expect(started["plan"] == nil)
        let plain = ClientMessage.newThread(projectId: "p", agent: "codex", model: nil, text: "x", worktree: true,
                                            effort: nil, access: nil, plan: false, images: []).json(id: nil)
        #expect(plain["study"] == nil, "an ordinary thread, and an older Mac, never see it")
        // The kinds the Mac knows (`trek_core::study::Kind::key`).
        #expect(StudyKind.allCases.map(\.rawValue) == ["learn", "practice", "quiz", "solve"])
        #expect(MacFeature(rawValue: "study") == .study)
    }

    /// The demo's cards are the Mac's own pages (written by trek-core's test): bare, so they run
    /// at once as part of the answer, and an ordinary page isn't.
    @Test func aQuestionCardIsABarePage() throws {
        let page = try #require(Self.page(in: StudyDemo.first))
        #expect(LivePage.isBare(page))
        #expect(page.contains("__DATA__") == false, "the question is filled in")
        #expect(!LivePage.isBare("<!doctype html><html><head><title>Chart</title></head><body>…</body></html>"))
        #expect(!LivePage.isBare("<html><head><title>x</title></head><body><meta name=\"trek-bare\"></body></html>"),
                "only in its head")
    }

    /// The card reads `trek.inThread`, `trek.replies` and `trek.kept`, and keeps with `trek.keep`.
    @Test func theCardIsHandedWhatTheMacHandsIt() {
        let script = LivePage.actions(LivePageExtras(replies: ["Question · Step 1\nAnswer: B. 7.5 cups\nWorking: (none)", "</script>"],
                                                     inThread: true, kept: "{\"pick\":1}"))
        #expect(!script.contains("__MORE__"))
        #expect(script.contains("inThread: true"))
        #expect(script.contains("canDictate: false"))
        #expect(script.contains("Answer: B. 7.5 cups"))
        #expect(!script.contains("</script>"), "nothing in it may close a script")
        #expect(script.contains("{\\\"pick\\\":1}"))
        #expect(script.contains("send({ t: 'keep', text })"))
        // An ordinary page: as before, not in a thread, nothing kept.
        let plain = LivePage.actions(LivePageExtras())
        #expect(plain.contains("inThread: false"))
        #expect(plain.contains("const kept = null"))
    }

    /// `trek.replies`: what was sent after the card's answer, up to the next answer with a page.
    @Test func repliesAreWhatWasSentAfterTheCard() throws {
        let page = try #require(Self.page(in: StudyDemo.first))
        let s = ThreadStore(id: "h:t1", host: "h", summary: nil)
        s.applyReply(reset: true, seq: 5, items: [
            TItem(id: "i0", seq: 1, body: .user(text: "Ratios", images: 0)),
            TItem(id: "i1", seq: 2, body: .assistant(text: StudyDemo.first, streaming: false)),
            TItem(id: "i2", seq: 3, body: .user(text: "Question · Step 1 of 4 · Ratios\nAnswer: B. 7.5 cups", images: 0)),
            TItem(id: "i3", seq: 4, body: .assistant(text: StudyDemo.second, streaming: false)),
            TItem(id: "i4", seq: 5, body: .user(text: "Check · Step 2 of 4\nAnswer: same ratio", images: 0)),
        ], more: false)
        #expect(s.replies(after: page) == ["Question · Step 1 of 4 · Ratios\nAnswer: B. 7.5 cups"])
        let second = try #require(Self.page(in: StudyDemo.second))
        #expect(s.replies(after: second) == ["Check · Step 2 of 4\nAnswer: same ratio"])
        #expect(s.replies(after: "<p>not here</p>").isEmpty)
    }

    /// The `trek-html` block's page in an answer, as the transcript hands it to the card.
    static func page(in answer: String) -> String? {
        let blocks = Markdown.parse(answer)
        for block in blocks {
            if case .code(let lang, let code, _) = block, Markdown.isArtifact(lang) { return code }
        }
        return nil
    }
}
