import Foundation
import Testing
import UIKit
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

/// The Study page's past sessions: threads in no project titled as the Mac titles a session.
struct StudySessionTests {
    private func thread(_ id: String, _ title: String, project: String? = nil, parent: String? = nil, at: Int64 = 0) -> ThreadSummary {
        var t = ThreadSummary(id: id, title: title,
                              project: project.map { ProjectRef(id: $0, name: $0.isEmpty || $0.hasSuffix(":") ? "No project" : "trek", hue: 0, monogram: "") },
                              agent: AgentRef(key: "claude-code", name: "Claude Code"), model: nil, modelLabel: nil,
                              runState: .idle, needs: nil, section: .settled, unseen: false, pinned: false, branch: nil, worktree: false,
                              activity: nil, workingSince: nil, updatedAt: at, additions: 0, deletions: 0)
        t.parentId = parent
        return t
    }

    /// Study, its kinds and Bots show the Mac's icons (Lucide, as custom symbols): each is in the
    /// app as a symbol, so it sizes and weighs with the text beside it.
    @Test func studyAndBotsDrawTheMacsIcons() {
        #expect(StudySessions.symbol == TrekSymbol.study && IntegrationKind.bots.symbol == TrekSymbol.bots)
        #expect(StudyKind.allCases.map(\.symbol) == [TrekSymbol.study, TrekSymbol.practice, TrekSymbol.quiz, TrekSymbol.solve])
        #expect(StudySessions.kinds.map(StudySessions.symbol(of:)) == ["lucide-graduation-cap", "lucide-repeat", "lucide-list-checks",
            "lucide-square-function", "lucide-search", "lucide-file-text", "lucide-book-open", "lucide-video"])
        #expect(Access.allCases.map(\.icon) == ["lucide-lock", "lucide-file-pen", "lucide-route", "lucide-lock-open"])
        #expect(TrekSymbol.consult == "lucide-messages-square" && TrekSymbol.sideChat == "lucide-message-square")
        #expect(Set(TrekSymbol.all).count == TrekSymbol.all.count)
        for name in TrekSymbol.all {
            let image = UIImage(named: name)
            #expect(image?.isSymbolImage == true, "\(name) is a symbol")
        }
    }

    /// One idea, one icon, as on the Mac: and nowhere a robot, a puzzle piece, a sparkle or a chip.
    @Test func noRobotPuzzleSparkleOrChipIsDrawn() throws {
        #expect(PlusFeature.deviceModels.symbol == TrekSymbol.models && Access.auto.icon == TrekSymbol.auto)
        #expect(TrekSymbol.unmarked("direct:mistral") == TrekSymbol.models && TrekSymbol.unmarked("acp:goose") == TrekSymbol.agents)
        let ios = RepoFiles.ios
        let shapes = try Regex(#""(sparkles?|wand\.and\.[a-z.]+|cpu(\.fill)?|memorychip(\.fill)?|puzzlepiece[a-z.]*|robot[a-z.]*|lucide-(bot|puzzle|sparkles?|cpu))""#)
        var read = 0, found: [String] = []
        for folder in ["Trek", "TrekActivity", "TrekNotify", "TrekShared"] {
            let files = FileManager.default.enumerator(at: ios.appendingPathComponent(folder), includingPropertiesForKeys: nil)
            while let f = files?.nextObject() as? URL {
                guard f.pathExtension == "swift", let text = try? String(contentsOf: f, encoding: .utf8) else { continue }
                read += 1
                found += text.matches(of: shapes).map { "\(f.lastPathComponent): \(text[$0.range])" }
            }
        }
        #expect(read > 100 && found.isEmpty, "draw these with a TrekSymbol: \(found)")
    }

    /// What the Mac draws with a symbol of Trek's isn't drawn with Apple's lookalike. Siri's list and
    /// the Live Activity may only show Apple's, and the demo draws no more than it's told.
    /// (`xmark.circle` isn't here: filled, it's the button that clears a field, as on every iPhone.)
    @Test func noLookalikeStandsForATrekSymbol() throws {
        let retired = ["mountain.2", "note.text", "point.3.connected.trianglepath.dotted", "gearshape", "bubble.left",
                       "bubble.left.and.text.bubble.right", "hand.raised", "questionmark.bubble", "list.bullet.clipboard", "pin.slash",
                       "archivebox", "moon.zzz", "tray", "tray.and.arrow.down", "arrow.triangle.branch", "arrow.triangle.merge",
                       "arrow.uturn.backward", "apple.terminal", "doc.text", "person.2", "wrench.adjustable", "server.rack", "laptopcomputer",
                       "checkmark.shield", "exclamationmark.triangle", "slider.horizontal.3", "paperplane", "square.and.pencil", "desktopcomputer", "square.3.layers.3d", "chart.pie",
                       "globe", "pencil", "arrow.clockwise", "info.circle", "person.crop.circle"]
        let trek = RepoFiles.ios.appendingPathComponent("Trek")
        let files = FileManager.default.enumerator(at: trek, includingPropertiesForKeys: nil)
        var read = 0, found: [String] = []
        while let f = files?.nextObject() as? URL {
            guard f.pathExtension == "swift", !["Demo", "Intents"].contains(f.deletingLastPathComponent().lastPathComponent) else { continue }
            let text = try String(contentsOf: f, encoding: .utf8)
            read += 1
            for name in retired where ["", ".fill"].contains(where: { text.contains("\"\(name)\($0)\"") }) {
                found.append("\(f.lastPathComponent): \(name)")
            }
        }
        #expect(read > 100 && found.isEmpty, "draw these with a TrekSymbol: \(found)")
    }

    @Test func aSessionIsKnownByItsTitleInNoProject() {
        #expect(StudySessions.session(thread("a", "Learn · Ratios and rates")) == .init(kind: "Learn", topic: "Ratios and rates"))
        // "No project" as the Mac sends it: empty, qualified with the machine's prefix on the phone.
        #expect(StudySessions.session(thread("b", "Quiz · Verbs", project: "mac-1:"))?.kind == "Quiz")
        #expect(StudySessions.session(thread("c", "Research · Tides", project: ""))?.symbol == TrekSymbol.research,
                "a kind the phone can't start is still listed")
        #expect(StudySessions.session(thread("d", "Solve · x² = 4"))?.symbol == StudyKind.solve.symbol)
    }

    @Test func otherThreadsAreNotSessions() {
        #expect(StudySessions.session(thread("a", "Learn · Ratios", project: "mac-1:p-trek")) == nil, "a project's thread")
        #expect(StudySessions.session(thread("b", "Learn · Ratios", parent: "a")) == nil, "a sub-agent's")
        #expect(StudySessions.session(thread("c", "Learn the codebase")) == nil)
        #expect(StudySessions.session(thread("d", "Migrate the schema")) == nil)
    }

    @Test func theLatestComesFirst() {
        let list = StudySessions.of([thread("old", "Learn · A", at: 1), thread("x", "Fix it", at: 9), thread("new", "Quiz · B", at: 5)])
        #expect(list.map(\.id) == ["new", "old"])
    }
}
