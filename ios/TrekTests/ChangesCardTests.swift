import SwiftUI
import Testing
import UIKit
@testable import Trek

/// The card under a finished turn lists the first files, then "Show N more": its height is the same
/// however many files the turn changed.
@MainActor
struct ChangesCardTests {
    private func files(_ n: Int, perFolder: Int = 10) -> [ChangedFile] {
        (0..<n).map { ChangedFile(path: "area\($0 / 70)/part\($0 / perFolder)/SomeFile\($0).swift", status: $0 % 5 == 0 ? .added : .modified, added: $0, removed: $0 / 2) }
    }

    /// The card's height, all of it laid out.
    private func drawn(_ files: [ChangedFile], folded: Set<String> = [], showsAll: Bool = false) -> CGFloat {
        let card = ChangesCard(changes: TurnChanges(files: files, added: 10, removed: 5), threadID: "h:t", itemID: "c1", rootName: "r",
                               folded: .constant(folded), showsAll: .constant(showsAll))
        let host = UIHostingController(rootView: card)
        let window = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first.map { UIWindow(windowScene: $0) } ?? UIWindow()
        window.frame = CGRect(x: 0, y: 0, width: 402, height: 900)
        window.rootViewController = host
        window.makeKeyAndVisible()
        defer { window.isHidden = true }
        let height = host.sizeThatFits(in: CGSize(width: 402, height: CGFloat.greatestFiniteMagnitude)).height
        host.view.frame = CGRect(x: 0, y: 0, width: 402, height: height)
        host.view.layoutIfNeeded()
        return height
    }

    @Test func aLongListDrawsNoMoreThanItsFirstFiles() {
        let few = drawn(files(30))
        let all = files(400)
        #expect(drawn(all) == few)
        // Nor does asking for them all, or folding every folder (each is a row too).
        #expect(drawn(all, showsAll: true) == few)
        let folders = Set(ChangesCard.folders(all).map(\.dir))
        #expect(folders.count == 40)
        #expect(drawn(all, folded: folders) < 500)
    }

    @Test func theRestComeInTheCardWhenTheyFit() {
        let some = files(30)
        #expect(drawn(some, showsAll: true) > drawn(some) + 20 * 30)
        // Few enough: all there, with no row to ask for more.
        #expect(drawn(files(8)) == drawn(files(8), showsAll: true))
    }

    @Test func theFirstFilesAreTheCardsFirst() {
        let groups = ChangesCard.folders(files(30, perFolder: 6))
        let first = ChangesCard.first(groups, folded: [])
        #expect(first.map(\.files.count) == [6, 2])
        #expect(first.flatMap(\.files) == Array(groups.flatMap(\.files).prefix(8)))
        // A folded folder gives its place to the next one's files.
        #expect(ChangesCard.first(groups, folded: [groups[0].dir]).map(\.files.count) == [0, 6, 2])
    }
}
