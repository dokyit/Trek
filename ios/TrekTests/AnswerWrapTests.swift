import SwiftUI
import Testing
import UIKit
@testable import Trek

/// An answer's lines wrap in full, as on the Mac: nothing in a message body is cut with "…".
///
/// The case (`DemoMac.wrapAnswer`): an answer with a picture and lists
/// of long bold lead-ins. A transcript row is measured at its width with no limit on its height
/// (`TranscriptCell`), then laid out in exactly that height. The picture was set to fit, up to
/// 360 pt, so it could give height up; so can a `Text`, by dropping its last lines.
/// Laid out in a set height, the stack shared the height out between them, and the longest items
/// lost a line each while the picture took the slack. The picture's box is its own now (`ShownPicture`).
@MainActor @Suite(.serialized)
struct AnswerWrapTests {
    /// What the answer's own view measured and was laid out at.
    private final class Heights {
        var laidOut: CGFloat = 0
    }

    /// A row as `TranscriptCell` hosts one: the picture as `AnswerImage` sets it, then the answer.
    private struct Row: View {
        var text: String
        var heights: Heights

        var body: some View {
            VStack(alignment: .leading, spacing: 10) {
                ShownPicture(image: AnswerWrapTests.picture, long: false, tallest: 360)
                    .frame(maxWidth: .infinity, alignment: .leading)
                MarkdownText(text: text, size: 15)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { heights.laidOut = $0 }
            }
            .padding(.horizontal, 20)
        }
    }

    static let picture = UIGraphicsImageRenderer(size: CGSize(width: 1280, height: 800)).image { ctx in
        UIColor.systemPurple.setFill()
        ctx.fill(CGRect(x: 0, y: 0, width: 1280, height: 800))
    }

    /// The answer, with the picture taken out (`Row` draws one in its place).
    private static var answer: String {
        DemoMac.wrapAnswer.split(separator: "\n", omittingEmptySubsequences: false)
            .filter { !$0.hasPrefix("![") }
            .joined(separator: "\n")
    }

    private func host<V: View>(_ view: V) -> UIHostingController<AnyView> {
        UIHostingController(rootView: AnyView(view.environment(AppModel()).environment(\.colorScheme, .dark)))
    }

    /// The answer's height with all its lines, at `width` (the row's, less its margins).
    private func whole(_ text: String, width: CGFloat) -> CGFloat {
        host(MarkdownText(text: text, size: 15))
            .sizeThatFits(in: CGSize(width: width - 40, height: .greatestFiniteMagnitude)).height
    }

    /// The answer's height laid out in the room its row was measured for, as the list does.
    private func laidOut(_ text: String, width: CGFloat) async -> CGFloat {
        let heights = Heights()
        let hc = host(Row(text: text, heights: heights))
        let measured = ceil(hc.sizeThatFits(in: CGSize(width: width, height: .greatestFiniteMagnitude)).height)
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: width, height: measured))
        window.rootViewController = hc
        window.isHidden = false
        hc.view.frame = window.bounds
        hc.view.layoutIfNeeded()
        for _ in 0..<20 where heights.laidOut == 0 {
            try? await Task.sleep(for: .milliseconds(20))
            hc.view.layoutIfNeeded()
        }
        window.isHidden = true
        return heights.laidOut
    }

    @Test(arguments: ["console", "trek"], [402, 393, 375] as [CGFloat])
    func everyLineOfTheAnswerKeepsItsRoomBesideAPicture(look: String, width: CGFloat) async {
        let before = UserDefaults.standard.string(forKey: AppearanceKey.trekTheme)
        UserDefaults.standard.set(look, forKey: AppearanceKey.trekTheme)
        LookStore.shared.refresh()
        defer {
            UserDefaults.standard.set(before, forKey: AppearanceKey.trekTheme)
            LookStore.shared.refresh()
        }

        let text = Self.answer
        let full = whole(text, width: width)
        let got = await laidOut(text, width: width)
        #expect(got > 0, "the answer was laid out")
        #expect(abs(got - full) < 1,
                "\(look) at \(Int(width)) pt: the answer had \(Int(got)) pt of the \(Int(full)) its lines take, so some were cut with …")
    }

    /// What scrolls sideways keeps its lines too: laid out in less than it takes, a code block dropped
    /// its last ones for "…" (`t-markdown`'s fence that holds another fence ended at "```sh…").
    @Test func codeAndTablesKeepTheirHeight() {
        let fence = "````markdown\nReload the cache with:\n\n```sh\ntrek cache reload\n```\n````"
        for text in [fence, "| a | b |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |"] {
            let hc = host(MarkdownText(text: text, size: 15))
            let full = hc.sizeThatFits(in: CGSize(width: 353, height: CGFloat.greatestFiniteMagnitude)).height
            let squeezed = hc.sizeThatFits(in: CGSize(width: 353, height: 60)).height
            #expect(full > 60)
            #expect(abs(squeezed - full) < 1, "\(Int(squeezed)) pt of \(Int(full)) in a shorter space: \(text.prefix(12))")
        }
    }

    /// The whole of that answer, in the row it was measured for.
    @Test func anAnswerWithAFenceInAFenceKeepsItsRoom() async {
        let text = DemoMac.markdownAnswer.split(separator: "\n", omittingEmptySubsequences: false)
            .filter { !$0.hasPrefix("![") }.joined(separator: "\n")
        let full = whole(text, width: 440)
        let got = await laidOut(text, width: 440)
        #expect(abs(got - full) < 1, "\(Int(got)) pt of \(Int(full))")
    }
}
