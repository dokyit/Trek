import CoreGraphics
import Testing
@testable import Trek

/// The new thread box's controls: every one whole in any width.
struct ControlRowsTests {
    private typealias Part = ControlRows.Part
    private typealias Place = ControlRows.Place

    /// Attach, Study, a project, a model, Access, Plan, the worktree, Start, in the box's order,
    /// at widths of about their size.
    private let box: [Part] = [
        Part(full: 44, least: 44),
        Part(full: 90, short: 44, least: 44, place: Place(sheds: 0)),
        Part(full: 83, least: 60),
        Part(full: 154, short: 113, least: 70, place: Place(sheds: 1)),
        Part(full: 170, short: 44, least: 44, place: Place(second: true, sheds: 1)),
        Part(full: 65, short: 44, least: 44, place: Place(second: true, sheds: 2)),
        Part(full: 73, short: 44, least: 44, place: Place(second: true, sheds: 0)),
        Part(full: 36, least: 36, place: Place(end: true)),
    ]

    private func whole(_ spots: [ControlRows.Spot], in width: CGFloat) -> Bool {
        // Nothing past the box's edge, and nothing over its neighbour in the same row.
        for row in Set(spots.map(\.row)) {
            let line = spots.filter { $0.row == row }.sorted { $0.x < $1.x }
            guard line.allSatisfy({ $0.x >= 0 && $0.x + $0.width <= width + 0.5 }) else { return false }
            for (a, b) in zip(line, line.dropFirst()) where a.x + a.width > b.x + 0.5 { return false }
        }
        return true
    }

    @Test func aWideBoxIsOneRowWithEveryWord() {
        let spots = ControlRows.spots(box, width: 760)
        #expect(spots.allSatisfy { $0.row == 0 })
        #expect(spots.map(\.width) == box.map(\.full))
        // Start ends the row.
        #expect(spots[7].x == 724 && spots[7].width == 36)
    }

    @Test func aNarrowerRowDropsWordsOneByOneTheWorktreesFirst() {
        // 760 holds all; each step down takes one more word of the second group, never Study's.
        let one = ControlRows.spots(box, width: 740)
        #expect(one.allSatisfy { $0.row == 0 } && one[6].width == 44 && one[4].width == 170 && one[5].width == 65)
        let two = ControlRows.spots(box, width: 620)
        #expect(two.allSatisfy { $0.row == 0 } && two[6].width == 44 && two[4].width == 44 && two[5].width == 65)
        let three = ControlRows.spots(box, width: 590)
        #expect(three.allSatisfy { $0.row == 0 } && three[4].width == 44 && three[5].width == 44 && three[1].width == 90)
        for width in [740, 620, 590] as [CGFloat] { #expect(whole(ControlRows.spots(box, width: width), in: width)) }
    }

    @Test func aPhoneHasTwoRowsAndNothingLeavesTheBox() {
        for width in [350, 318, 398, 280] as [CGFloat] {
            let spots = ControlRows.spots(box, width: width)
            #expect(spots[0...3].allSatisfy { $0.row == 0 } && spots[4...].allSatisfy { $0.row == 1 })
            #expect(whole(spots, in: width))
            // Start ends the second row.
            #expect(spots[7].x + spots[7].width == width)
            // Each control keeps a finger's width.
            #expect(spots.dropLast().allSatisfy { $0.width >= 44 })
        }
    }

    @Test func inTwoRowsAWordGoesOnlyWhereItsOwnRowLacksTheRoom() {
        // 350: the first row lacks room for Study's word; the second holds Access's and Plan's.
        let spots = ControlRows.spots(box, width: 350)
        #expect(spots[1].width == 44 && spots[2].width == 83 && spots[3].width == 154)
        #expect(spots[6].width == 44 && spots[4].width == 170 && spots[5].width == 65)
        // 318: the model's effort goes next, and no name is cut.
        let small = ControlRows.spots(box, width: 318)
        #expect(small[1].width == 44 && small[2].width == 83 && small[3].width == 113)
    }

    @Test func aNameIsCutOnlyWhereNothingElseHelps() {
        // 280: Study's word and the effort are gone, and the first row is still 16 too wide:
        // the project's name and the model's share it by what each has to give (23 and 43).
        let spots = ControlRows.spots(box, width: 280)
        #expect(abs(spots[2].width - (83 - 16 * 23 / 66)) < 0.01 && abs(spots[3].width - (113 - 16 * 43 / 66)) < 0.01)
        #expect(whole(spots, in: 280))
    }

    @Test func withNoSecondGroupItStaysOneRow() {
        // A study session: attach, Study, a model, Start.
        let study = [box[0], box[1], box[3], box[7]]
        let spots = ControlRows.spots(study, width: 300)
        #expect(spots.allSatisfy { $0.row == 0 } && whole(spots, in: 300))
        #expect(spots[1].width == 44)
    }
}
