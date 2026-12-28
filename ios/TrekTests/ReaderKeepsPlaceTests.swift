import ObjectiveC
import SwiftUI
import Testing
import UIKit
@testable import Trek

/// Only a reader who is at the latest is kept there. Everyone else keeps their place, whatever
/// comes in: new rows, a turn's end, a transcript sent whole, the bars and the keyboard, another
/// view of the same thread.
@MainActor
struct ReaderKeepsPlaceTests {
    // MARK: A finger, which a test can't put on the screen

    private enum Finger {
        /// The list it's on, and whether it moves there or only rests.
        @MainActor static weak var list: UIScrollView?
        @MainActor static var drags = false
    }

    private static let wired: Void = {
        let tracks: @convention(block) (UIScrollView) -> Bool = { v in MainActor.assumeIsolated { v === Finger.list } }
        let drags: @convention(block) (UIScrollView) -> Bool = { v in MainActor.assumeIsolated { v === Finger.list && Finger.drags } }
        class_addMethod(TranscriptCollectionView.self, #selector(getter: UIScrollView.isTracking), imp_implementationWithBlock(tracks), "B@:")
        class_addMethod(TranscriptCollectionView.self, #selector(getter: UIScrollView.isDragging), imp_implementationWithBlock(drags), "B@:")
    }()

    // MARK: A thread and its list

    @MainActor
    private final class Bench {
        let store: ThreadStore
        let list = TranscriptController()
        let window: UIWindow
        let view: UICollectionView

        init(calm: Bool = true, store kept: ThreadStore? = nil, width: CGFloat = 393) {
            store = kept ?? ThreadStore(id: "h:t1", host: "h", summary: nil)
            // In the app's own scene: with none, UIKit gives the window another size later.
            window = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first.map({ UIWindow(windowScene: $0) }) ?? UIWindow()
            window.frame = CGRect(x: 0, y: 0, width: width, height: 800)
            _ = ReaderKeepsPlaceTests.wired
            window.rootViewController = list
            window.makeKeyAndVisible()
            list.loadViewIfNeeded()
            list.setEnvironment(TranscriptEnvironment(model: AppModel(), projectHue: nil, liveThreadID: nil, calm: calm, compact: false,
                                                      openThread: nil, dynamicTypeSize: .large))
            list.view.frame = window.bounds
            list.view.layoutIfNeeded()
            view = list.view.subviews.compactMap { $0 as? UICollectionView }.first!
            list.show(store)
        }

        /// The rows as the thread's view makes them from the store.
        func show() {
            let rows = store.blocks.map { b in
                TranscriptRow.block(BlockRow(block: b, threadID: store.id, projectName: "", expanded: false, folded: [], endsTurn: false,
                                             latest: false, busy: false, retryModels: [], toggle: {}, fold: { _ in }, act: { _ in }))
            }
            list.update(rows: [.header(store)] + rows + [.footer(store)], generation: store.generation)
            view.layoutIfNeeded()
        }

        /// Up until the row at the top is `rowsUp` from the end, as a reader who scrolled there.
        func go(rowsUp: Int) -> Bool {
            for _ in 0..<400 {
                let top = view.indexPathsForVisibleItems.map(\.item).min() ?? 0
                if list.rows.count - top >= rowsUp { return true }
                drag(up: 300)
            }
            return false
        }

        var left: CGFloat { view.contentSize.height + view.adjustedContentInset.bottom - view.bounds.height - view.contentOffset.y }

        /// The reader drags the list up by `points`.
        func drag(up points: CGFloat) {
            touch(drags: true)
            list.scrollViewWillBeginDragging(view)
            view.contentOffset.y -= points
            view.layoutIfNeeded()
            lift()
            list.scrollViewDidEndDragging(view, willDecelerate: false)
            view.layoutIfNeeded()
        }

        func touch(drags: Bool) {
            Finger.list = view
            Finger.drags = drags
        }

        func lift() {
            Finger.list = nil
            Finger.drags = false
        }

        /// What the first message or answer on the screen says, and where it is.
        var reading: (words: String, y: CGFloat)? { reading(under: 0) }

        /// The same, of those that reach out from under a bar of `top` points.
        func reading(under top: CGFloat) -> (words: String, y: CGFloat)? {
            let cells = view.visibleCells.compactMap { c in view.indexPath(for: c).map { (c, $0.item) } }.sorted { $0.1 < $1.1 }
            for (cell, i) in cells where cell.frame.maxY > view.contentOffset.y + top && i < list.rows.count {
                guard case .block(let r) = list.rows[i] else { continue }
                switch r.block.kind {
                case .user(let text, _, _, _): return (text, cell.frame.minY - view.contentOffset.y)
                case .assistant(let text, _): return (text, cell.frame.minY - view.contentOffset.y)
                default: continue
                }
            }
            return nil
        }
    }

    // MARK: What a computer sends

    private func said(_ n: Int, _ turn: Int) -> TItem {
        TItem(id: "i\(n)", seq: Int64(n), at: Int64(1000 + turn), body: .user(text: "message \(turn)", images: 0, aside: false))
    }

    private func tool(_ n: Int, _ call: String) -> TItem {
        TItem(id: "i\(n)", seq: Int64(n), body: .tool(ToolCall(callId: call, tool: .command, title: "Run", detail: "cargo test", status: .done,
                                                               output: "", added: nil, removed: nil)))
    }

    private func answer(_ n: Int, _ turn: Int) -> TItem {
        TItem(id: "i\(n)", seq: Int64(n), body: .assistant(text: "answer \(turn)\n\nA second paragraph of it.\n\nAnd a third.", streaming: false))
    }

    /// Whole turns: a message, a tool call, an answer.
    private func turns(_ range: Range<Int>) -> [TItem] {
        range.flatMap { [said($0 * 3, $0), tool($0 * 3 + 1, "call-\($0)"), answer($0 * 3 + 2, $0)] }
    }

    /// The turn after `turns(0..<15)`, by a model that hides its reasoning: an empty thought before
    /// each call while it runs. As the turn ends the computer takes those out, and everything after
    /// them moves up (its ids are positions).
    private func hiding(over: Bool) -> [TItem] {
        var out: [TItem] = [said(45, 15)]
        var n = 46
        for k in 0..<4 {
            if !over {
                out.append(TItem(id: "i\(n)", seq: Int64(n), body: .reasoning(text: "")))
                n += 1
            }
            out.append(tool(n, "late-\(k)"))
            n += 1
        }
        out.append(answer(n, 15))
        if over { out.append(TItem(id: "i\(n + 1)", seq: Int64(n + 1), at: 9000, body: .turnEnd(tookSecs: 40))) }
        return out
    }

    // MARK: The reader's place

    /// A turn ends, by a model whose thoughts are hidden, while the reader is far up.
    @Test func aTurnEndingKeepsTheReader() throws {
        let b = Bench()
        b.store.applyReply(reset: true, seq: 100, items: turns(0..<15) + hiding(over: false), more: false)
        b.show()
        #expect(abs(b.left) < 1, "opened at the latest")
        b.drag(up: 1200)
        let before = try #require(b.reading)

        b.store.applyReply(reset: true, seq: 200, items: Array((turns(0..<15) + hiding(over: true)).suffix(60)), more: false)
        b.show()
        let after = try #require(b.reading)
        #expect(after.words == before.words)
        #expect(abs(after.y - before.y) < 1)
    }

    /// The list moved without a finger: the status bar tapped, VoiceOver, a keyboard's keys.
    @Test func aScrollWithNoFingerCountsToo() throws {
        let b = Bench()
        b.store.applyReply(reset: true, seq: 100, items: turns(0..<15), more: false)
        b.show()
        // A frame at a time, as those are.
        let start = b.view.contentOffset.y
        for step in 1...12 {
            b.view.contentOffset.y = start - 100 * CGFloat(step)
            b.view.layoutIfNeeded()
        }
        let before = try #require(b.reading)
        #expect(b.left > 1000, "it stays where it was put")

        b.store.applyReply(reset: false, seq: 110, items: [said(45, 15)], more: false)
        b.show()
        let after = try #require(b.reading)
        #expect(after.words == before.words)
        #expect(abs(after.y - before.y) < 1)
    }

    /// The composer grows, the keyboard comes and goes: the row being read stays put.
    @Test func typingKeepsTheReader() throws {
        let b = Bench()
        b.store.applyReply(reset: true, seq: 100, items: turns(0..<15), more: false)
        b.show()
        b.list.setInsets(top: 100, bottom: 120)
        b.view.layoutIfNeeded()
        b.drag(up: 1200)
        let before = try #require(b.reading)
        for bottom in [456.0, 478, 500, 700, 456, 120] {
            b.list.setInsets(top: 100, bottom: bottom)
            b.view.layoutIfNeeded()
            let after = try #require(b.reading)
            #expect(after.words == before.words)
            #expect(abs(after.y - before.y) < 1)
        }
    }

    // MARK: A long turn

    /// Whole turns, then one of `steps` steps by a model that hides its reasoning, with an empty
    /// thought before each while it runs.
    private func long(turns n: Int, steps: Int, over: Bool) -> [TItem] {
        var out = turns(0..<n)
        out.append(said(n * 3, n))
        var i = n * 3 + 1
        for k in 0..<steps {
            if !over {
                out.append(TItem(id: "i\(i)", seq: Int64(i), body: .reasoning(text: "")))
                i += 1
            }
            out.append(tool(i, "step-\(k)"))
            out.append(TItem(id: "i\(i + 1)", seq: Int64(i), body: .assistant(text: "Step \(k) of the long turn is done.", streaming: false)))
            i += 2
        }
        if over { out.append(TItem(id: "i\(i)", seq: Int64(i), at: 9000, body: .turnEnd(tookSecs: 9000))) }
        return out
    }

    /// The pages of `all` a computer answers with, `limit` at a time.
    private func page(of all: [TItem], before id: String, limit: Int) -> (items: [TItem], more: Bool) {
        let end = all.firstIndex { $0.id == id } ?? 0
        let start = max(0, end - limit)
        return (Array(all[start..<end]), start > 0)
    }

    /// The turn that ran for hours ends with the reader far above the last page: once inside the
    /// turn, once before it.
    @Test(arguments: [150, 330]) func aLongTurnEndingKeepsTheReader(rowsUp: Int) throws {
        let running = long(turns: 60, steps: 80, over: false), over = long(turns: 60, steps: 80, over: true)
        let b = Bench()
        b.store.onGap = {}
        b.store.applyReply(reset: true, seq: 1000, items: Array(running.suffix(60)), more: true)
        b.show()
        for _ in 0..<2 {
            let p = page(of: running, before: b.store.earliestID!, limit: 200)
            b.store.prepend(p.items, more: p.more, asked: b.store.paging)
            b.show()
        }
        try #require(b.go(rowsUp: rowsUp))
        let before = try #require(b.reading)

        b.store.applyReply(reset: true, seq: 2000, items: Array(over.suffix(60)), more: true)
        b.show()
        let after = try #require(b.reading)
        #expect(b.store.gap == nil, "the last page meets what's here by itself")
        #expect(after.words == before.words)
        #expect(abs(after.y - before.y) < 1)
        #expect(!b.list.pinned)
        // What's here is the transcript as it is now, under its own ids.
        #expect(b.store.items.map(\.id) == over.suffix(b.store.items.count).map(\.id))
        #expect(b.store.items.map(\.body) == over.suffix(b.store.items.count).map(\.body))
        #expect(b.store.more == (b.store.items.count < over.count))
    }

    /// Away while the turn went on for hundreds of rows and ended: the last page shares nothing
    /// with what's here. What's being read stays until the pages between are in, and after.
    @Test func comingBackFarBehindKeepsTheReader() throws {
        let then = long(turns: 60, steps: 10, over: false), now = long(turns: 60, steps: 400, over: true)
        let b = Bench()
        var asked = 0
        b.store.onGap = { asked += 1 }
        b.store.applyReply(reset: true, seq: 1000, items: Array(then.suffix(200)), more: true)
        b.show()
        try #require(b.go(rowsUp: 120))
        let before = try #require(b.reading)
        let here = b.store.items.map(\.id)

        b.store.applyReply(reset: true, seq: 5000, items: Array(now.suffix(60)), more: true)
        #expect(asked == 1)
        #expect(b.store.items.map(\.id) == here, "nothing is swapped under the reader")
        #expect(b.store.seq == 1000, "and it's no further on than what's here")
        // Something new meanwhile follows the page that waits.
        b.store.enqueue(TItem(id: "i\(now.count)", seq: 5001, body: .notice("One more thing")))
        b.store.flushQueued()
        #expect(b.store.items.map(\.id) == here)

        var pages = 0
        while let gap = b.store.gap, let id = gap.before, pages < 10 {
            let p = page(of: now, before: id, limit: 500)
            pages += 1
            if !b.store.bridge(p.items, more: p.more, number: gap.number) { break }
        }
        b.show()
        #expect(b.store.gap == nil)
        #expect(b.store.seq == 5001)
        #expect(b.store.items.last?.id == "i\(now.count)")
        #expect(b.store.items.dropLast().map(\.id) == now.suffix(b.store.items.count - 1).map(\.id))
        let after = try #require(b.reading)
        #expect(after.words == before.words)
        #expect(abs(after.y - before.y) < 1)
    }

    /// The connection goes before those pages are in: what's here stands, and is asked about
    /// again. At the latest there's nothing to keep: the page goes in at once.
    @Test func thePagesBetweenAreLetGoWithTheConnection() throws {
        let then = turns(0..<40), now = turns(0..<100)
        let b = Bench()
        b.store.onGap = {}
        b.store.applyReply(reset: true, seq: 1000, items: Array(then.suffix(60)), more: true)
        b.show()
        b.drag(up: 1200)
        b.store.applyReply(reset: true, seq: 5000, items: Array(now.suffix(60)), more: true)
        b.store.dropGap(number: try #require(b.store.gap).number)
        #expect(b.store.seq == 1000)
        #expect(b.store.items.map(\.id) == then.suffix(60).map(\.id))

        b.store.applyReply(reset: true, seq: 5000, items: Array(now.suffix(60)), more: true)
        #expect(b.store.gap != nil)
        b.list.scrollToLatest(animated: false)
        #expect(b.store.gap == nil, "gone to the latest: it's shown")
        b.show()
        #expect(b.store.items.map(\.id) == now.suffix(60).map(\.id))
        #expect(abs(b.left) < 1)
    }

    /// The transcript is sent whole again while the pages before its last one are still coming: the
    /// first of those is out of date, and what the reader ends up with is the second, once.
    @Test func aSecondOneWhileThePagesComeKeepsTheReader() throws {
        let then = long(turns: 60, steps: 10, over: false), next = long(turns: 60, steps: 400, over: false), now = long(turns: 60, steps: 400, over: true)
        let b = Bench()
        var asked = 0
        b.store.onGap = { asked += 1 }
        b.store.applyReply(reset: true, seq: 1000, items: Array(then.suffix(200)), more: true)
        b.show()
        try #require(b.go(rowsUp: 120))
        let before = try #require(b.reading)

        b.store.applyReply(reset: true, seq: 5000, items: Array(next.suffix(60)), more: true)
        let first = try #require(b.store.gap)
        let p = page(of: next, before: try #require(first.before), limit: 200)
        #expect(b.store.bridge(p.items, more: p.more, number: first.number), "one more is wanted")
        // The turn ends here, and with it every id moves.
        b.store.enqueue(TItem(id: "i\(next.count)", seq: 5001, body: .notice("Said before the turn's end")))
        b.store.applyReply(reset: true, seq: 6000, items: Array(now.suffix(60)), more: true)
        #expect(asked == 2)
        let second = try #require(b.store.gap)
        #expect(second.number != first.number)
        // The page that was on its way for the first comes in now.
        let late = page(of: next, before: p.items[0].id, limit: 200)
        #expect(!b.store.bridge(late.items, more: late.more, number: first.number))
        b.store.dropGap(number: first.number)
        #expect(b.store.gap?.items.map(\.id) == now.suffix(60).map(\.id))

        while let gap = b.store.gap, let id = gap.before {
            let p = page(of: now, before: id, limit: 500)
            if !b.store.bridge(p.items, more: p.more, number: gap.number) { break }
        }
        b.show()
        #expect(b.store.gap == nil)
        #expect(b.store.seq == 6000)
        #expect(b.store.items.map(\.id) == now.suffix(b.store.items.count).map(\.id))
        #expect(b.store.items.map(\.body) == now.suffix(b.store.items.count).map(\.body))
        let after = try #require(b.reading)
        #expect(after.words == before.words)
        #expect(abs(after.y - before.y) < 1)
    }

    /// The reader goes back to the latest while the pages come: what's in is shown at once, with
    /// what was said since, and what comes after that isn't added again.
    @Test func goingToTheLatestWhileThePagesCome() throws {
        let then = long(turns: 60, steps: 10, over: false), now = long(turns: 60, steps: 400, over: true)
        let b = Bench()
        b.store.onGap = {}
        b.store.applyReply(reset: true, seq: 1000, items: Array(then.suffix(200)), more: true)
        b.show()
        try #require(b.go(rowsUp: 120))
        b.store.applyReply(reset: true, seq: 5000, items: Array(now.suffix(60)), more: true)
        let gap = try #require(b.store.gap)
        let p = page(of: now, before: try #require(gap.before), limit: 200)
        #expect(b.store.bridge(p.items, more: p.more, number: gap.number))
        // Said since, and not in yet.
        b.store.enqueue(TItem(id: "i\(now.count)", seq: 5001, body: .notice("One more thing")))

        b.list.scrollToLatest(animated: false)
        b.show()
        let ids = now.suffix(260).map(\.id) + ["i\(now.count)"]
        #expect(b.store.items.map(\.id) == ids)
        #expect(b.store.seq == 5001)
        #expect(b.list.pinned && abs(b.left) < 1)

        // The page that was on its way.
        let late = page(of: now, before: p.items[0].id, limit: 200)
        #expect(!b.store.bridge(late.items, more: late.more, number: gap.number))
        #expect(b.store.items.map(\.id) == ids)
        // Further up from here, the pages come as they always do.
        b.store.prepend(late.items, more: late.more, asked: b.store.paging)
        b.show()
        #expect(b.store.items.map(\.id) == now.suffix(460).map(\.id) + ["i\(now.count)"])
        #expect(abs(b.left) < 1)
    }

    /// The connection goes with something said that isn't in yet: it follows pages that never
    /// came, so it isn't put after what's here, and the next connection asks for all of it.
    @Test func whatFollowsThePagesGoesWithThem() throws {
        let then = turns(0..<40), now = turns(0..<100)
        let b = Bench()
        b.store.onGap = {}
        b.store.applyReply(reset: true, seq: 1000, items: Array(then.suffix(60)), more: true)
        b.show()
        b.drag(up: 1200)
        b.store.applyReply(reset: true, seq: 5000, items: Array(now.suffix(60)), more: true)
        b.store.enqueue(TItem(id: "i300", seq: 5001, body: .notice("One more thing")))
        b.store.dropGap(number: try #require(b.store.gap).number)
        b.store.flushQueued()
        #expect(b.store.seq == 1000)
        #expect(b.store.items.map(\.id) == then.suffix(60).map(\.id))
    }

    /// With only the last page loaded, the thread is taken back to before what's being read, and
    /// the page that comes goes back further than what was here. What's left ends on the screen:
    /// that's the latest, and what's said next is followed.
    @Test func aRewindOfTheOnlyPageEndsAtTheLatest() throws {
        let b = Bench()
        b.store.applyReply(reset: true, seq: 100, items: turns(20..<40), more: true)
        b.show()
        b.drag(up: 1200)
        let before = try #require(b.reading)
        let turn = try #require(Int(before.words.split(separator: "\n")[0].split(separator: " ")[1]))
        b.store.applyReply(reset: true, seq: 200, items: Array(turns(0..<turn).suffix(60)), more: true)
        b.show()
        #expect(b.list.pinned && abs(b.left) < 1)
        b.store.applyReply(reset: false, seq: 210, items: [said(turn * 3, turn), answer(turn * 3 + 1, turn)], more: true)
        b.show()
        #expect(b.list.pinned && abs(b.left) < 1)
        #expect(b.store.items.last?.id == "i\(turn * 3 + 1)")
    }

    /// A page that goes back further than what's here, with rows taken out before it: the same ids
    /// stand for other rows, so it's told as a transcript replaced.
    @Test func aPageThatGoesBackFurtherUnderOtherIdsIsReplaced() throws {
        let b = Bench()
        let running = turns(0..<15) + hiding(over: false), over = turns(0..<15) + hiding(over: true)
        b.store.applyReply(reset: true, seq: 100, items: Array(running.suffix(40)), more: true)
        b.show()
        b.drag(up: 900)
        let before = try #require(b.reading), was = b.store.generation
        b.store.applyReply(reset: true, seq: 200, items: over, more: false)
        b.show()
        #expect(b.store.generation == was + 1)
        #expect(b.store.items.map(\.id) == over.map(\.id))
        let after = try #require(b.reading)
        #expect(after.words == before.words)
        #expect(abs(after.y - before.y) < 1)
    }

    /// The thread opened again over itself (by way of a sub-agent's) starts at the latest. Back in
    /// the first one, it's where it was, with all that was loaded, and still kept there.
    @Test func openedAgainOverItselfLeavesTheFirstAsItWas() async throws {
        let model = AppModel()
        model.listTakesOver = .milliseconds(50)
        let first = Bench()
        first.store.onGap = {}
        first.store.applyReply(reset: true, seq: 100, items: turns(0..<40), more: false)
        first.show()
        first.drag(up: 5000)
        // (Rows it landed on may still be measured.)
        try await Task.sleep(for: .milliseconds(500))
        let before = try #require(first.reading), place = try #require(first.store.place)

        let second = Bench(store: first.store)
        second.show()
        #expect(second.list.pinned && abs(second.left) < 1, "it opens at the latest")
        second.list.listGone = { model.listGone($0) }
        second.list.gone()
        first.list.viewWillAppear(false)
        #expect(first.store.place?.says == place.says)
        try await Task.sleep(for: .milliseconds(400))
        #expect(first.store.items.count == 120, "nothing is let go under it")

        first.store.applyReply(reset: true, seq: 900, items: Array(turns(0..<200).suffix(60)), more: true)
        #expect(first.store.gap != nil, "the pages between come first here too")
        first.show()
        let after = try #require(first.reading)
        #expect(after.words == before.words)
        #expect(abs(after.y - before.y) < 1)
    }

    /// What comes while the pages do goes where the computer orders it: a turn's changed files
    /// under that turn, and news of a row from before the last page to that row.
    @Test func whatComesMeanwhileGoesWhereItBelongs() throws {
        let then = turns(0..<40), now = turns(0..<100)
        func open() -> Bench {
            let b = Bench()
            b.store.onGap = {}
            b.store.applyReply(reset: true, seq: 1000, items: Array(then.suffix(60)), more: true)
            b.show()
            b.drag(up: 1200)
            b.store.applyReply(reset: true, seq: 5000, items: Array(now.suffix(60)), more: true)
            b.store.enqueue(TItem(id: "c250", seq: 5001, body: .notice("Files of that turn")))
            b.store.enqueue(TItem(id: "i130", seq: 5002, body: .notice("News of an earlier row")))
            b.store.flushQueued()
            return b
        }
        let read = open()
        while let gap = read.store.gap, let id = gap.before {
            let p = page(of: now, before: id, limit: 100)
            if !read.store.bridge(p.items, more: p.more, number: gap.number) { break }
        }
        var ids = now.suffix(read.store.items.count - 1).map(\.id)
        ids.insert("c250", at: try #require(ids.firstIndex(of: "i250")) + 1)
        #expect(read.store.items.map(\.id) == ids)
        #expect(read.store.items.first { $0.id == "i130" }?.body == .notice("News of an earlier row"))
        #expect(read.store.seq == 5002)

        // Gone to the latest before those pages were in: that row comes with its page.
        let left = open()
        left.list.scrollToLatest(animated: false)
        ids = now.suffix(60).map(\.id)
        ids.insert("c250", at: 11)
        #expect(left.store.items.map(\.id) == ids)
    }

    /// Asked again while the pages come, the computer answers with all that's new since what's
    /// here: that follows it, and the pages aren't needed.
    @Test func allThatsNewMeanwhileTakesThePagesPlace() throws {
        let then = turns(0..<40), now = turns(0..<100)
        let b = Bench()
        b.store.onGap = {}
        b.store.applyReply(reset: true, seq: 1000, items: Array(then.suffix(60)), more: true)
        b.show()
        b.drag(up: 1200)
        let before = try #require(b.reading)
        b.store.applyReply(reset: true, seq: 5000, items: Array(now.suffix(60)), more: true)
        b.store.applyReply(reset: false, seq: 5000, items: Array(now[120...]), more: true)
        b.show()
        #expect(b.store.gap == nil)
        #expect(b.store.seq == 5000)
        #expect(b.store.items.map(\.id) == now[60...].map(\.id))
        let after = try #require(b.reading)
        #expect(after.words == before.words)
        #expect(abs(after.y - before.y) < 1)
    }

    // MARK: Telling rows apart

    /// A group opened by hand is remembered by its first call: another one under its old id isn't open.
    @Test func aGroupIsRememberedByItsCall() {
        func group(_ call: String) -> Block? { Block.build([tool(60, call)], from: 0).blocks.first }
        #expect(group("a")?.id == group("b")?.id)
        #expect(group("a")?.openKey == "a" && group("b")?.openKey == "b")
    }

    private func rows(_ says: [String]) -> [TranscriptRow] {
        let store = ThreadStore(id: "h:rows", host: "h", summary: nil)
        store.applyReply(reset: true, seq: 1, items: says.enumerated().map { n, words in
            TItem(id: "i\(n)", seq: Int64(n), at: 1, body: .user(text: words, images: 0, aside: false))
        }, more: false)
        return store.blocks.map { b in
            .block(BlockRow(block: b, threadID: store.id, projectName: "", expanded: false, folded: [], endsTurn: false,
                            latest: false, busy: false, retryModels: [], toggle: {}, fold: { _ in }, act: { _ in }))
        }
    }

    /// Long lists with nothing in common are told apart within a few frames, and long ones that
    /// do have much in common are matched as the short ones are.
    @Test func longListsAreToldApartQuickly() {
        let a = rows((0..<3000).map { "old \($0)" }), b = rows((0..<3000).map { "new \($0)" })
        #expect(a.count == 3000 && b.count == 3000)
        let took = ContinuousClock().measure { #expect(TranscriptController.moves(from: a, to: b).allSatisfy { $0 == nil }) }
        #expect(took < .milliseconds(50))

        // Every tenth goes, as many come in at the front, and some say the same as others.
        let was = (0..<3000).map { $0 % 50 == 7 ? "again" : "row \($0)" }
        let kept = was.indices.filter { $0 % 10 != 3 }
        let now = (0..<300).map { "first \($0)" } + kept.map { was[$0] } + ["last"]
        let moves = TranscriptController.moves(from: rows(["start"] + was), to: rows(["begin"] + now))
        for (n, i) in kept.enumerated() { #expect(moves[i + 1] == n + 301) }
        #expect(moves.filter { $0 == nil }.count == 301)
    }

    /// The thread is taken back to before what's being read: the nearest row that's left is there.
    @Test func aRewindKeepsTheNearestRow() throws {
        let b = Bench()
        b.store.applyReply(reset: true, seq: 100, items: turns(0..<30), more: false)
        b.show()
        b.drag(up: 2400)
        let before = try #require(b.reading)
        let turn = try #require(Int(before.words.split(separator: "\n")[0].split(separator: " ")[1]))
        // Its own turn stays: so does it.
        b.store.applyReply(reset: true, seq: 200, items: Array(turns(0..<(turn + 8)).suffix(60)), more: true)
        b.show()
        let after = try #require(b.reading)
        #expect(after.words == before.words)
        #expect(abs(after.y - before.y) < 1)
        // Now it goes too: what's left ends at the turn before.
        b.store.applyReply(reset: true, seq: 300, items: Array(turns(0..<(turn - 1)).suffix(60)), more: true)
        b.show()
        #expect(abs(b.left) < 1)
        #expect(b.list.pinned)
    }

    /// At the latest, a turn's end keeps it there.
    @Test func aReaderAtTheLatestStaysThere() {
        let b = Bench()
        b.store.applyReply(reset: true, seq: 100, items: turns(0..<15) + hiding(over: false), more: false)
        b.show()
        b.store.applyReply(reset: true, seq: 200, items: Array((turns(0..<15) + hiding(over: true)).suffix(60)), more: false)
        b.show()
        #expect(abs(b.left) < 1)
        #expect(b.list.pinned)
        b.store.applyReply(reset: false, seq: 210, items: [said(60, 16)], more: false)
        b.show()
        #expect(abs(b.left) < 1)
    }

    /// One row is taken out as another comes in: the ids of those between move by one, with no
    /// word from the computer that the transcript was replaced.
    @Test func idsThatMoveByOneKeepTheReader() throws {
        let b = Bench()
        b.store.applyReply(reset: true, seq: 100, items: turns(0..<15), more: false)
        b.show()
        b.drag(up: 900)
        let before = try #require(b.reading)
        // The first turn's call goes, and everything after it moves up into its place.
        var next = turns(0..<15)
        next.remove(at: 1)
        next.append(said(44, 15))
        let changed = next.enumerated().map { n, item in TItem(id: "i\(n)", seq: Int64(200 + n), at: item.at, body: item.body) }
        b.store.applyReply(reset: false, seq: 300, items: Array(changed[1...]), more: false)
        b.show()
        let after = try #require(b.reading)
        #expect(after.words == before.words)
        #expect(abs(after.y - before.y) < 1)
    }

    /// The bars over the composer change as a turn ends (what waited goes, what failed comes),
    /// with the page that comes with it.
    @Test func theBarsOfATurnsEndKeepTheReader() throws {
        let b = Bench(calm: false)
        b.store.applyReply(reset: true, seq: 100, items: turns(0..<15) + hiding(over: false), more: false)
        b.show()
        b.list.setInsets(top: 140, bottom: 260)
        b.view.layoutIfNeeded()
        b.drag(up: 1200)
        let before = try #require(b.reading)
        b.list.setInsets(top: 140, bottom: 190)
        b.store.applyReply(reset: true, seq: 200, items: Array((turns(0..<15) + hiding(over: true)).suffix(60)), more: false)
        b.show()
        b.list.setInsets(top: 100, bottom: 300)
        b.view.layoutIfNeeded()
        let after = try #require(b.reading)
        #expect(after.words == before.words)
        #expect(abs(after.y - before.y) < 1)
    }

    /// Turned, or in a window of another size: whoever is at the latest stays there, and a reader
    /// keeps their row.
    @Test func anotherSizeKeepsWhoeverIsThere() throws {
        let b = Bench(calm: false)
        b.store.applyReply(reset: true, seq: 100, items: turns(0..<30), more: false)
        b.show()
        b.list.setInsets(top: 80, bottom: 100)
        b.view.layoutIfNeeded()
        let sizes = [CGSize(width: 700, height: 500), CGSize(width: 320, height: 500), CGSize(width: 320, height: 900), CGSize(width: 393, height: 800)]
        for size in sizes {
            b.list.view.frame.size = size
            #expect(b.view.frame.size == size)
            b.list.view.layoutIfNeeded()
            b.view.layoutIfNeeded()
            #expect(b.list.pinned && abs(b.left) < 1, "at the latest at \(size): \(b.left) left")
        }
        b.drag(up: 1500)
        let before = try #require(b.reading(under: 80))
        for size in sizes {
            b.list.view.frame.size = size
            b.list.view.layoutIfNeeded()
            b.view.layoutIfNeeded()
            let after = try #require(b.reading(under: 80))
            #expect(after.words == before.words, "at \(size)")
            #expect(!b.list.pinned)
        }
    }

    // MARK: Another list of the same thread

    /// An iPad window made narrow draws the thread in a new list, while the old one is still
    /// there. Opened again after that one went, it's at the latest.
    @Test func aListThatTakesOverStartsWhereTheOtherWas() async throws {
        let wide = Bench(width: 744)
        wide.store.applyReply(reset: true, seq: 100, items: turns(0..<40), more: false)
        wide.show()
        wide.list.setInsets(top: 80, bottom: 100)
        wide.view.layoutIfNeeded()
        wide.drag(up: 2000)
        let before = try #require(wide.reading(under: 80))

        let narrow = Bench(store: wide.store, width: 375)
        narrow.list.setInsets(top: 80, bottom: 100)
        narrow.show()
        wide.list.gone()
        let after = try #require(narrow.reading(under: 80))
        #expect(after.words == before.words)
        #expect(!narrow.list.pinned)
        #expect(narrow.store.place != nil)

        // The old one may have gone just before the new one is there.
        let model = AppModel()
        narrow.list.listGone = { model.listGone($0) }
        narrow.list.gone()
        let wider = Bench(store: wide.store, width: 744)
        wider.list.setInsets(top: 80, bottom: 100)
        wider.show()
        #expect(wider.reading(under: 80)?.words == before.words)
        try await Task.sleep(for: .milliseconds(1500))
        #expect(wide.store.place != nil, "it has a list again")

        wider.list.listGone = { model.listGone($0) }
        wider.list.gone()
        for _ in 0..<100 where wide.store.place != nil { try await Task.sleep(for: .milliseconds(50)) }
        #expect(wide.store.place == nil)
        let again = Bench(store: wide.store)
        again.show()
        #expect(abs(again.left) < 1)
    }

    /// A list made and dropped without ever being on screen leaves the thread with the one that is.
    @Test func aListNeverShownTakesNothing() {
        let shown = Bench()
        #expect(shown.store.list === shown.list)
        let ahead = TranscriptController()
        ahead.loadViewIfNeeded()
        ahead.show(shown.store)
        #expect(shown.store.list === shown.list)
        ahead.gone()
        #expect(shown.store.list === shown.list)
    }

    /// The same in the app itself: the thread is still followed, and still where it was, after
    /// the window went from an iPad's width to a phone's and back.
    @Test func anotherWidthKeepsTheThreadOpen() async throws {
        let backend = RecordingBackend()
        let link = HostLink(paired: .demo, backend: backend)
        link.connection = .connected
        link.after = { _, _ in }
        let model = AppModel(drafts: DraftStore(url: nil))
        model.links = [link]
        // (Tests side by side hold each other up.)
        model.listTakesOver = .seconds(60)
        let row = ThreadSummary(id: "t", title: "t", project: nil, agent: AgentRef(key: "codex", name: "Codex"), model: nil, modelLabel: nil,
                                runState: .idle, needs: nil, section: .inbox, unseen: false, pinned: false, branch: nil, worktree: false,
                                activity: nil, workingSince: nil, updatedAt: 0, additions: 0, deletions: 0)
        model.handle(.snapshot(Snapshot(threads: [row], projects: [], agents: [])), from: link)
        let tid = link.qualified("t")
        let store = model.store(tid)
        store.applyReply(reset: true, seq: 100, items: turns(0..<40), more: false)

        let scene = try #require(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(x: 0, y: 0, width: 1000, height: 1000)
        let root = UIViewController()
        let host = UIHostingController(rootView: MainView().environment(model))
        root.addChild(host)
        host.view.frame = window.bounds
        root.view.addSubview(host.view)
        host.didMove(toParent: root)
        window.rootViewController = root
        host.traitOverrides.horizontalSizeClass = .regular
        window.makeKeyAndVisible()
        func settled(_ step: String, _ what: () -> Bool) async throws {
            for _ in 0..<100 where !what() { try await Task.sleep(for: .milliseconds(50)) }
            try #require(what(), "\(step): \(store.list == nil ? "no list" : "a list"), followed \(store.subscribed), asked for \(model.openRequest ?? "nothing")")
            try await Task.sleep(for: .milliseconds(600))
        }
        func list() -> TranscriptController? { (store.list as? TranscriptController).flatMap { $0.view.window == nil ? nil : $0 } }
        model.openRequest = tid
        try await settled("opened") { list()?.rows.isEmpty == false && store.subscribed }
        let first = try #require(list())
        first.pinned = false
        let cv = first.view.subviews.compactMap { $0 as? UICollectionView }.first!
        cv.setContentOffset(CGPoint(x: 0, y: cv.contentOffset.y - 1500), animated: false)
        cv.layoutIfNeeded()
        let says = try #require(store.place).says

        // (An iPhone's split view doesn't open out again.)
        let pad = UIDevice.current.userInterfaceIdiom == .pad
        for (size, width) in [(UIUserInterfaceSizeClass.compact, 390.0), (.regular, 1000.0)].prefix(pad ? 2 : 1) {
            let last = try #require(list())
            host.traitOverrides.horizontalSizeClass = size
            host.view.frame.size.width = width
            window.layoutIfNeeded()
            try await settled("\(width) wide") { list() != nil && list() !== last }
            #expect(store.subscribed, "still followed")
            #expect(model.showing == tid)
            // (The bars at the top aren't as tall: the row over it may show too.)
            let now = try #require(list()), rows = now.view.subviews.compactMap { $0 as? UICollectionView }.first!
            let read = try #require(now.rows.firstIndex { $0.says == says })
            #expect(!now.pinned)
            let row = try #require(rows.layoutAttributesForItem(at: IndexPath(item: read, section: 0))?.frame)
            let bar = rows.contentOffset.y + rows.adjustedContentInset.top
            #expect(row.maxY > bar && row.minY < bar + 150, "still at the top of the screen: \(row.minY - bar) to \(row.maxY - bar) below the bar")
        }
        window.isHidden = true
    }

    // MARK: On its way to the latest

    /// A finger resting on the list while it slides to its new end doesn't stop it, a drag of a
    /// few points neither (let go, it goes the rest); a real drag up does.
    @Test(arguments: [0, 12, 200]) func aFingerDuringTheSlide(drag points: CGFloat) async throws {
        let b = Bench(calm: false)
        b.store.applyReply(reset: true, seq: 100, items: turns(0..<15), more: false)
        b.show()
        b.list.setInsets(top: 100, bottom: 120)
        b.view.layoutIfNeeded()
        try await Task.sleep(for: .milliseconds(300))
        try #require(abs(b.left) < 1 && b.list.pinned, "at rest at the latest, \(b.view.bounds)")
        if points == 0 { b.touch(drags: false) }
        b.list.setInsets(top: 100, bottom: 300)
        if points > 0 {
            b.touch(drags: true)
            b.list.scrollViewWillBeginDragging(b.view)
            b.view.contentOffset.y -= points
            b.view.layoutIfNeeded()
            b.lift()
            b.list.scrollViewDidEndDragging(b.view, willDecelerate: false)
        }
        try await Task.sleep(for: .seconds(1))
        for _ in 0..<100 where points < 32 && abs(b.left) >= 1 { try await Task.sleep(for: .milliseconds(50)) }
        b.lift()
        if UIAccessibility.isReduceMotionEnabled { return }
        #expect(points < 32 ? abs(b.left) < 1 : b.left > 150, "\(b.left) left, \(b.view.bounds)")
        #expect(b.list.pinned == (points < 32))
    }
}
