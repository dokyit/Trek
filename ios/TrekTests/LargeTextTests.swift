import SwiftUI
import Testing
import UIKit
@testable import Trek

/// At the largest accessibility size nothing runs off the screen, and a row's title keeps its room.
/// Measured, as `ThreadsHeaderLayoutTests` does: these were seen broken in the simulator.
@MainActor
struct LargeTextTests {
    static let widths: [CGFloat] = [375, 402, 440]

    private func size<V: View>(_ view: V, width: CGFloat, type: DynamicTypeSize = .accessibility5) -> CGSize {
        let model = AppModel()
        let host = UIHostingController(rootView: view.environment(model).dynamicTypeSize(type))
        return host.sizeThatFits(in: CGSize(width: width, height: .greatestFiniteMagnitude))
    }

    private func thread(_ title: String, state: RunState = .working) -> ThreadSummary {
        ThreadSummary(id: "h:t", title: title, project: ProjectRef(id: "p", name: "trek", hue: 24, monogram: "TR"),
                      agent: AgentRef(key: "codex", name: "Codex"), model: nil, modelLabel: "GPT-6 Astra", runState: state, needs: nil,
                      section: .working, unseen: false, pinned: false, branch: "main", worktree: false, activity: "Reading store.rs",
                      workingSince: 1_800_000_000_000, updatedAt: 1_800_000_000_000, additions: 12, deletions: 3)
    }

    @Test func aPlansButtonsStayInTheScreen() {
        // Side by side they ran off both sides, and the composer under them went along.
        let plan = PlanRequest(requestId: "r", markdown: "Migrate settings to v2", state: .pending)
        for width in Self.widths {
            let card = PlanCard(request: plan, agentName: "Claude Code") { _ in }
            #expect(size(card, width: width).width <= width + 0.5, "at \(Int(width)) pt")
            #expect(size(card, width: width, type: .large).width <= width + 0.5, "the usual size at \(Int(width)) pt")
        }
    }

    @Test func anApprovalsButtonsStayInTheScreen() {
        let ask = ApprovalRequest(requestId: "r", title: "Run command", detail: "cargo test -p auth", state: .pending)
        // Its title is the whole question and nobody is named beside it.
        let long = ApprovalRequest(requestId: "trek-browser-ask-each-time-no-session-bot-send-muse-1",
                                   title: "Muse wants to send a long message to the thread about the release", detail: "Hello", state: .pending)
        for width in Self.widths {
            for request in [ask, long] {
                let card = ApprovalCard(request: request, agentName: "Claude Code", threadID: "h:t") { _ in }
                #expect(size(card, width: width).width <= width + 0.5, "at \(Int(width)) pt")
                // Deny and Allow beside each other, and beside the "…" where it shows.
                #expect(size(card, width: width, type: .large).width <= width + 0.5, "the usual size at \(Int(width)) pt")
                #expect(size(card, width: width, type: .xxxLarge).width <= width + 0.5, "large text at \(Int(width)) pt")
                // An iPad's window: the buttons at their own width at the card's end.
                let wide = card.environment(\.horizontalSizeClass, .regular)
                #expect(size(wide, width: width, type: .large).width <= width + 0.5, "an iPad's narrow window at \(Int(width)) pt")
            }
        }
    }

    @Test func aQuestionsAnswersStayInTheCard() {
        // Its rows reach past the card's text edge to put their marks on it, and no further.
        let question = Question(header: "Database", question: "Which database should the migration run against first?", options: [
            QuestionOption(label: "The staging copy", description: "Yesterday's snapshot, safe to break, slower to load than the others"),
            QuestionOption(label: "A new empty one", description: ""),
        ], multi: false, secret: false)
        let request = QuestionRequest(requestId: "q", questions: [question], state: .pending, answers: nil)
        for width in Self.widths {
            let card = QuestionCard(request: request, agentName: "Claude Code") { _ in }
            #expect(size(card, width: width).width <= width + 0.5, "at \(Int(width)) pt")
            #expect(size(card, width: width, type: .large).width <= width + 0.5, "the usual size at \(Int(width)) pt")
        }
    }

    @Test func theMessageBoxStaysInTheScreen() {
        // One box: a notice at its top, the words, then +, the thread's own controls and the
        // buttons. It's 28 narrower than its screen, and a third of an iPad is 320 wide.
        let notice = Text("Usage limit reached").padding(12).notice()
        let controls = ThreadSettingsBar(thread: thread("Fix"))
        for width in [292] + Self.widths.map({ $0 - 28 }) {
            for working in [false, true] {
                let box = Composer(text: .constant(""), mode: .constant(.steer), photos: .constant([]), files: .constant([]),
                                   placeholder: "Message Claude Code", working: working,
                                   notices: AnyView(notice), controls: AnyView(controls), send: {}, stop: {})
                #expect(size(box, width: width).width <= width + 0.5, "at \(Int(width)) pt")
                let usual = size(box, width: width, type: .large)
                #expect(usual.width <= width + 0.5, "the usual size at \(Int(width)) pt")
                // The notice, the words (and where a follow-up goes), one row of controls.
                #expect(usual.height <= (working ? 190 : 150), "the usual size at \(Int(width)) pt: \(usual.height)")
            }
            // While a card waits it's one line, and no taller than a finger's row and its margins,
            // with the controls still in it and out of sight.
            let line = Composer(text: .constant(""), mode: .constant(.steer), photos: .constant([]), files: .constant([]),
                                placeholder: ReplyNote.declines.words, working: false,
                                controls: AnyView(ThreadSettingsBar(thread: thread("Fix"), showsChips: false)), lined: true,
                                send: {}, stop: {})
            let one = size(line, width: width, type: .large)
            #expect(one.width <= width + 0.5, "at \(Int(width)) pt")
            // In a third of an iPad the sentence may take a second line.
            #expect(one.height <= (width < 340 ? 82 : 60), "one line at \(Int(width)) pt: \(one.height)")
        }
    }

    /// The box's parts keep clear of each other, two lines or one, and nothing leaves the box.
    @Test func theMessageBoxsPartsKeepClearOfEachOther() {
        let plus = CGSize(width: 44, height: 44)
        for width in [292, 347, 365, 412, 760] as [CGFloat] {
            for buttons in [44, 88] as [CGFloat] {
                for lines in [1, 6] as [CGFloat] {
                    for lined in [false, true] {
                        for attach in [plus, .zero] {
                            let f = BoxLayout.frames(lined: lined, inset: 5, width: width, attach: attach,
                                                     buttons: CGSize(width: buttons, height: 44),
                                                     controls: { CGSize(width: $0, height: 30) },
                                                     field: { CGSize(width: $0, height: 22 * lines) })
                            let shown = lined ? [f.attach, f.field, f.buttons] : [f.attach, f.field, f.controls, f.buttons]
                            for (i, a) in shown.enumerated() {
                                #expect(a.minX >= 0 && a.maxX <= width + 0.5 && a.minY >= 0 && a.maxY <= f.height + 0.5, "in the box: \(a)")
                                for b in shown.dropFirst(i + 1) where a.width > 0 && b.width > 0 {
                                    #expect(!a.insetBy(dx: 0.25, dy: 0.25).intersects(b), "\(a) and \(b), lined \(lined)")
                                }
                            }
                            // One line of words: a finger's row. The words begin on one edge
                            // whatever the box shows before them.
                            if lined, lines == 1 { #expect(f.height == 44) }
                            #expect(f.field.width >= 100, "room to write at \(Int(width)) pt")
                            if attach == .zero { #expect(f.field.minX == BoxLayout.margin) }
                        }
                    }
                }
            }
        }
    }

    @Test func aRowsTitleKeepsItsRoom() {
        // One short title and one long: beside "Working 6m 12s" a title got no room at all, so a row
        // grew no taller for three lines of it. On lines of their own, it takes them.
        for width in Self.widths {
            let short = size(ThreadRow(thread: thread("Fix")), width: width)
            let long = size(ThreadRow(thread: thread("Snoozed threads raise their hand when something needs the user")), width: width)
            #expect(long.height > short.height + 30, "at \(Int(width)) pt: \(short.height) to \(long.height)")
            #expect(long.width <= width + 0.5, "at \(Int(width)) pt")
        }
        // At the usual sizes it's still one line, cut off.
        let short = size(ThreadRow(thread: thread("Fix")), width: 402, type: .large)
        let long = size(ThreadRow(thread: thread("Snoozed threads raise their hand when something needs the user")), width: 402, type: .large)
        #expect(short.height == long.height)
    }

    @Test func aChangedFileKeepsItsName() {
        let file = ChangedFile(path: "crates/trek-core/src/store_with_a_long_name.rs", status: .modified)
        for width in Self.widths {
            #expect(size(ChangedFileRow(file: file), width: width).width <= width + 0.5, "at \(Int(width)) pt")
        }
        // Its lines go under its name rather than beside it.
        #expect(size(ChangedFileRow(file: file), width: 402).height > size(ChangedFileRow(file: file), width: 402, type: .xxLarge).height * 2)
    }

    @Test func aTurnsButtonsStayInTheScreen() {
        for width in Self.widths {
            let turn = TurnActions(end: "i1", secs: 412, at: 1_800_000_000_000, latest: true, busy: false, models: []) { _ in }
            #expect(size(turn, width: width - 40).width <= width - 40 + 0.5, "at \(Int(width)) pt")
            let message = MessageActions(item: "i1", text: "Hi", at: 1_800_000_000_000, latest: true, busy: false) { _ in }
            #expect(size(message, width: width - 40).width <= width - 40 + 8.5, "at \(Int(width)) pt (it hangs 8 pt out on purpose)")
        }
    }

    @Test func aQuietControlKeepsItsRowHoweverLargeTheText() {
        let context = ContextUse(used: 61_000, window: 200_000, percent: 31)
        let chip = ContextLabel(context: context).modifier(QuietControl())
        // It takes 30 of the row, though a finger has 44 of it (`QuietControl`).
        #expect(size(chip, width: 402).height == 30)
        // A menu's label takes the 44 itself, and the menu gives the row its room back.
        #expect(size(ContextLabel(context: context).quietControl(), width: 402).height == ControlLook.touch)
        #expect(size(ContextLabel(context: context).quietControl().quietMenu(), width: 402).height == 30)
        // And says the same as at xxLarge, however large the text.
        #expect(size(chip, width: 402) == size(chip, width: 402, type: .xxLarge))
        // An icon alone is still as wide as a finger.
        let icon = Image(systemName: "plus").font(.system(size: 12, weight: .semibold))
        #expect(size(icon.modifier(QuietControl()), width: 402).width == ControlLook.touch)
    }

    @Test func noControlRoundsIntoAPill() {
        // Whatever the look's corners, a control's corner stops short of half its height.
        for height: CGFloat in [28, 30, 36, 38, 50, 54] {
            #expect(ControlLook.shape(height: height).cornerSize.width <= height * 0.4, "\(Int(height)) pt high")
        }
    }

    @Test func fourPhotosFitTheBubble() {
        // The bubble: the row's width (402, less 20 each side) less its 48 pt of air and 15 each side.
        let room = 402 - 40 - 48 - 30.0
        for count in 1...6 {
            let tiles = min(count, 4)
            let width = CGFloat(tiles) * MessageImages.side(count: count) + CGFloat(tiles - 1) * 6
            #expect(width <= room, "\(count) photos: \(width) of \(room)")
        }
    }

    @Test func photosWithNoWordsAreCounted() {
        #expect(PickedPhoto.caption(0) == "Here's a photo.")
        #expect(PickedPhoto.caption(1) == "Here's a photo.")
        #expect(PickedPhoto.caption(4) == "Here are 4 photos.")
    }
}

@MainActor
struct SidewaysAndPartsTests {
    @Test func theFadeShowsOnlyWhereThereIsMore() {
        // It all fits: nothing to hint at, with a point's slack.
        var edges = SidewaysEdges(contentWidth: 300, viewWidth: 300, offset: 0)
        #expect(!edges.before && !edges.after)
        edges = SidewaysEdges(contentWidth: 300.5, viewWidth: 300, offset: 0)
        #expect(!edges.before && !edges.after)
        // Runs off the side: more after, none before.
        edges = SidewaysEdges(contentWidth: 800, viewWidth: 300, offset: 0)
        #expect(!edges.before && edges.after)
        // Part-way along: both. At the end: only before.
        edges = SidewaysEdges(contentWidth: 800, viewWidth: 300, offset: 200)
        #expect(edges.before && edges.after)
        edges = SidewaysEdges(contentWidth: 800, viewWidth: 300, offset: 500)
        #expect(edges.before && !edges.after)
    }

    @Test func anAnswersPartsAddUpToWhatItMeasuredWhole() {
        let whole: CGFloat = 1000
        let shares = TranscriptRow.shareOut(whole, guesses: [200, 300, 500], gaps: 20)
        #expect(abs(shares.reduce(0, +) + 20 - whole) < 0.001, "so nothing under it moves as it changes hands")
        #expect(abs(shares[2] / shares[0] - 2.5) < 0.001, "in proportion to the guesses")
        // Nothing to go on: the guesses stand.
        #expect(TranscriptRow.shareOut(0, guesses: [10, 20], gaps: 10) == [10, 20])
        #expect(TranscriptRow.shareOut(100, guesses: [0, 0], gaps: 10) == [0, 0])
    }

    @Test func goingThroughTheFilesKeepsTheCardsOrder() {
        // The list the diff steps through is the order the card shows: folder by folder.
        let files = [ChangedFile(path: "b/two.rs", status: .modified), ChangedFile(path: "top.rs", status: .modified),
                     ChangedFile(path: "a/one.rs", status: .modified)]
        #expect(ChangesCard.folders(files).flatMap(\.files).map(\.path) == ["top.rs", "a/one.rs", "b/two.rs"])
    }
}

/// The Interrupted bar answers at once, and doesn't go on saying what the Mac refused.
@MainActor
struct CutShortBarTests {
    /// Takes what's sent; the test answers for the Mac.
    private final class FakeMac: Backend {
        var onMessage: ((ServerMessage) -> Void)?
        var onState: ((ConnectionState) -> Void)?
        var sent: [String] = []
        func start() {}
        func wake() {}
        func stop() {}
        @discardableResult func send(_ message: ClientMessage, id: String?) -> Bool {
            if let id { sent.append(id) }
            return true
        }
    }

    private func setUp(_ state: CutShortState = .offered) -> (AppModel, HostLink, FakeMac) {
        let mac = FakeMac()
        let link = HostLink(paired: .demo, backend: mac)
        let model = AppModel()
        model.links = [link]
        var row = ThreadSummary(id: link.qualified("t"), title: "t", project: nil, agent: AgentRef(key: "codex", name: "Codex"), model: nil,
                                modelLabel: nil, runState: .idle, needs: nil, section: .inbox, unseen: false, pinned: false, branch: nil,
                                worktree: false, activity: nil, workingSince: nil, updatedAt: 0, additions: 0, deletions: 0)
        row.cutShort = CutShort(state: state, how: "Reopens its Codex session")
        model.threads = [row]
        return (model, link, mac)
    }

    @Test func resumeSaysSoAtOnceAndGoesOnce() {
        let (model, link, mac) = setUp()
        let id = link.qualified("t")
        model.resumeCutShort(id)
        #expect(model.thread(id)?.cutShort?.state == .resuming)
        #expect(mac.sent.count == 1)
        // A second tap before the Mac answers: not a second resume.
        model.resumeCutShort(id)
        #expect(mac.sent.count == 1)
        link.reply(mac.sent[0], .ack(re: mac.sent[0], threadId: nil))
        #expect(model.thread(id)?.cutShort?.state == .resuming, "until the Mac's row says otherwise")
    }

    @Test func aRefusedResumePutsTheOfferBack() {
        let (model, link, mac) = setUp(.failed)
        let id = link.qualified("t")
        model.resumeCutShort(id)
        #expect(model.thread(id)?.cutShort?.state == .resuming)
        link.reply(mac.sent[0], .error(re: mac.sent[0], code: .conflict, message: "There's nothing to resume"))
        #expect(model.thread(id)?.cutShort?.state == .failed, "Retry is back")
        #expect(model.toast?.text == "There's nothing to resume")
    }

    @Test func dismissGoesAtOnceAndComesBackIfRefused() {
        let (model, link, mac) = setUp()
        let id = link.qualified("t")
        model.dismissCutShort(id)
        #expect(model.thread(id)?.cutShort == nil)
        link.reply(mac.sent[0], .error(re: mac.sent[0], code: .unknown, message: "No"))
        #expect(model.thread(id)?.cutShort?.state == .offered)
    }
}
