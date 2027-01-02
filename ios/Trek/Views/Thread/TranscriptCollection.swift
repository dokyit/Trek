import SwiftUI
import UIKit
import os

private let scrollLog = Logger(subsystem: "dev.trek.TrekMobile", category: "scroll")

// MARK: The transcript's list, in UIKit
//
// A SwiftUI `LazyVStack` guesses the height of every row it hasn't drawn and corrects the scroll
// offset as rows come into view and turn out taller or shorter. With rows as uneven as a real
// transcript's (one-line notes, answers several screens long, code, tables), the corrections
// showed as the transcript jumping a page or more, or to near the end with blank space under the
// last message. Here the list is a `UICollectionView` with a layout of its own: each row's height
// is measured once (by id, at the list's width) and kept; a row measured above the screen moves
// the offset by as much as it grew, so what's on screen stays where it is; a page of earlier rows
// keeps the row being read in place; at the latest, the bottom stays at the latest.

/// What the rows see of the SwiftUI environment around the transcript (a hosting controller in a
/// cell starts with an environment of its own).
struct TranscriptEnvironment {
    var model: AppModel
    var projectHue: Int?
    var liveThreadID: String?
    var calm: Bool
    var compact: Bool
    var openThread: OpenThreadAction?
    var dynamicTypeSize: DynamicTypeSize
    /// The thread is a bot's chat (`isBotChat`): its working line is the bot's.
    var botChat = false

    func apply(_ view: some View) -> some View {
        view
            .environment(model)
            .environment(\.isBotChat, botChat)
            .environment(\.projectHue, projectHue)
            .environment(\.liveThreadID, liveThreadID)
            .environment(\.trekCalm, calm)
            .environment(\.compactRows, compact)
            .environment(\.openThread, openThread)
            .dynamicTypeSize(dynamicTypeSize)
    }

    /// What changes every row's height.
    var sizing: DynamicTypeSize { dynamicTypeSize }
}

/// Where the reader is, for the views around the list.
struct TranscriptEdges: Equatable {
    /// Within a couple of screens of the top.
    var nearTop = false
    /// More than a screen above the latest.
    var awayFromBottom = false
}

/// How the SwiftUI side asks the list to move.
@MainActor
final class TranscriptScroller {
    fileprivate weak var controller: TranscriptController?
    /// Back to the latest (the jump-down button).
    func scrollToLatest() { controller?.scrollToLatest(animated: true) }
}

struct TranscriptCollection: UIViewControllerRepresentable {
    var rows: [TranscriptRow]
    /// Bumped when the transcript was replaced and the rows' ids may stand for others: told apart
    /// by what they say then (`TranscriptRow.says`).
    var generation: Int
    /// Keeps the reader's place, for the list that takes over from this one (an iPad window made
    /// narrow or wide), and what's loaded around it.
    var store: ThreadStore
    var environment: TranscriptEnvironment
    var scroller: TranscriptScroller
    var loadEarlier: () -> Void
    var edges: (TranscriptEdges) -> Void
    /// What covers the list at its top and bottom (the bars, the composer, the keyboard): the
    /// rows scroll under them, and stop clear of them at either end.
    var insets: EdgeInsets

    func makeUIViewController(context: Context) -> TranscriptController {
        TranscriptController()
    }

    static func dismantleUIViewController(_ c: TranscriptController, coordinator: ()) { c.gone() }

    func updateUIViewController(_ c: TranscriptController, context: Context) {
        scroller.controller = c
        c.show(store)
        c.listGone = { [model = environment.model] in model.listGone($0) }
        c.foot = context.environment.footList
        c.loadEarlier = loadEarlier
        c.edgesChanged = edges
        c.setEnvironment(environment)
        c.setInsets(top: insets.top, bottom: insets.bottom)
        // A change made with an animation (a group opened) grows or shrinks its row in step.
        let t = context.transaction
        c.update(rows: rows, generation: generation, animated: t.animation != nil && !t.disablesAnimations)
    }
}

// MARK: Controller

final class TranscriptController: UIViewController, UICollectionViewDataSource, UICollectionViewDelegate {
    var loadEarlier: () -> Void = {}
    var edgesChanged: (TranscriptEdges) -> Void = { _ in }
    /// The bar the rows scroll under, told which list they're in.
    var foot: FootList? {
        didSet { if foot !== oldValue, isViewLoaded { foot?.scroll = collectionView } }
    }

    private(set) var rows: [TranscriptRow] = []
    /// Each row's height as laid out (measured, or a guess until it is), by position.
    fileprivate(set) var heights: [CGFloat] = []
    /// The space above each row (when it isn't empty).
    fileprivate(set) var gaps: [CGFloat] = []
    /// Heights measured so far, by row id, at `measuredWidth`.
    private var measured: [String: CGFloat] = [:]
    private var measuredWidth: CGFloat = 0
    private var index: [String: Int] = [:]
    private var generation: Int?
    private var environment: TranscriptEnvironment?

    private var collectionView: TranscriptCollectionView!
    private var layout: TranscriptLayout!
    /// At the latest: what's added or grows keeps the bottom at the latest. Anywhere else, the
    /// row at the top of the screen stays where it is, whatever comes in.
    var pinned = true {
        didSet { if pinned != oldValue { notePlace() } }
    }
    private weak var store: ThreadStore?
    var listGone: (ThreadStore) -> Void = { _ in }
    /// The reader has scrolled since the thread opened (before that it settles at the bottom).
    private var userScrolled = false
    private var edges = TranscriptEdges()
    private var lastOffset: CGFloat = 0

    override func viewDidLoad() {
        super.viewDidLoad()
        layout = TranscriptLayout()
        layout.source = self
        let cv = TranscriptCollectionView(frame: view.bounds, collectionViewLayout: layout)
        // First: as soon as it has a delegate it can scroll, and that reads `collectionView`.
        collectionView = cv
        cv.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        cv.backgroundColor = .clear
        cv.dataSource = self
        cv.delegate = self
        cv.register(TranscriptCell.self, forCellWithReuseIdentifier: TranscriptCell.reuse)
        cv.keyboardDismissMode = .interactive
        cv.alwaysBounceVertical = true
        cv.contentInsetAdjustmentBehavior = .never
        cv.selfSizingInvalidation = .enabled
        // The list keeps its rows' heights itself: no prefetching of cells it would measure twice.
        cv.isPrefetchingEnabled = false
        cv.didLayout = { [weak self] in self?.afterLayout() }
        cv.insetsChanged = { [weak self] in self?.afterInsetsChange() }
        cv.willResize = { [weak self] in self?.beforeResize() }
        cv.willScroll = { [weak self] in self?.goesElsewhere() }
        view.addSubview(cv)
        foot?.scroll = cv
        NotificationCenter.default.addObserver(self, selector: #selector(keyboardMoves), name: UIResponder.keyboardWillChangeFrameNotification, object: nil)
        if ScrollProbe.on { CADisplayLink(target: self, selector: #selector(probeTick)).add(to: .main, forMode: .common) }
        #if DEBUG
        if ScrollProbe.autoScroll > 0 {
            DispatchQueue.main.asyncAfter(deadline: .now() + 4) { [weak self] in self?.startDriving() }
        }
        #endif
        view.backgroundColor = .clear
    }

    func setInsets(top: CGFloat, bottom: CGFloat) {
        guard isViewLoaded else { return }
        let insets = UIEdgeInsets(top: top, left: 0, bottom: bottom, right: 0)
        guard collectionView.contentInset != insets else { return }
        // Scrolled up, the row at the top stays put as the bars or the keyboard change.
        let anchor = pinned ? nil : captureAnchor()
        ours += 1
        defer { ours -= 1 }
        // A panel over the composer (or another line in it) moves the conversation up with it: the
        // new height comes in one step, so the list goes there on the panel's spring. What comes
        // a little at a time, as a keyboard pulled down does, is followed as it is. Back down it
        // waits until the panel's words are gone, also where it goes in one step (Reduce Motion);
        // a keyboard going down has no words, and isn't waited for.
        let grows = bottom - collectionView.contentInset.bottom
        if pinned, !moving, abs(grows) >= 12, collectionView.contentInset.top == top, view.window != nil, measuredWidth > 0 {
            let wait = grows < 0 && CACurrentMediaTime() - keyboardMoved > 0.1 ? GlassLook.leave : 0
            if !still || wait > 0 {
                let latest = max(-top, collectionView.contentSize.height + bottom - collectionView.bounds.height)
                startGlide(latest - collectionView.contentOffset.y, on: still ? nil : Self.panel, after: wait)
            } else {
                stopGlide()
            }
        }
        collectionView.contentInset = insets
        collectionView.verticalScrollIndicatorInsets = insets
        settle(anchor)
    }

    // MARK: Glide

    /// On its way to the latest: how far it still has to go, and how fast it's going (points, and
    /// points a second). The offset itself is moved, a frame at a time: with a view animation the
    /// list is at its end at once as far as it knows, and drops the rows still leaving at the top.
    private var glide: Glide?
    private var toGo: CGFloat = 0
    /// Dragged while it was on its way there: where the drag took it from. Until the reader has
    /// really moved up from here they're still at the latest, and let go, it goes the rest.
    private var caught: CGFloat?
    /// When the keyboard last set off.
    private var keyboardMoved: CFTimeInterval = 0

    private struct Glide {
        var link: CADisplayLink
        /// None: in one step, once it has waited.
        var spring: Spring?
        var wait: Double
        var from: CGFloat
        var speed: CGFloat
        /// Its first frame, as SwiftUI counts too: a slow frame before it takes nothing off the wait.
        var start: CFTimeInterval?

        /// How far there is to go `t` seconds in, and how fast that changes. While it waits it only
        /// loses the speed it had.
        func at(_ t: Double) -> (toGo: CGFloat, speed: CGFloat) {
            if t < wait { return (from + speed * t * (1 - t / (2 * wait)), speed * (1 - t / wait)) }
            guard let spring else { return (0, 0) }
            let rest = wait > 0 ? from + speed * wait / 2 : from
            let push = wait > 0 ? 0 : speed
            return (rest + spring.value(target: -rest, initialVelocity: push, time: t - wait),
                    spring.velocity(target: -rest, initialVelocity: push, time: t - wait))
        }
    }

    /// With the panel over the composer; and back to the latest, a longer way, without the bounce.
    private static let panel = Spring(duration: GlassLook.spring, bounce: GlassLook.bounce)
    private static let jump = Spring(duration: 0.45)

    private func startGlide(_ distance: CGFloat, on spring: Spring?, after wait: Double = 0) {
        // Caught half way, it turns from where it is at the speed it has.
        let speed = glide.map { g in g.at(max(0, CACurrentMediaTime() - (g.start ?? .infinity))).speed } ?? 0
        stopGlide()
        guard abs(distance) > 0.5 else { return }
        let link = CADisplayLink(target: self, selector: #selector(glideTick))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 80, maximum: 120, preferred: 120)
        link.add(to: .main, forMode: .common)
        glide = Glide(link: link, spring: spring, wait: wait, from: distance, speed: speed)
        toGo = distance
    }

    private func stopGlide() {
        glide?.link.invalidate()
        glide = nil
        toGo = 0
    }

    @objc private func glideTick() {
        guard var g = glide else { return }
        // A finger takes it from where it is.
        guard pinned, !collectionView.isDragging, view.window != nil else { return stopGlide() }
        if g.start == nil {
            g.start = g.link.targetTimestamp
            glide = g
        }
        let t = g.link.targetTimestamp - (g.start ?? 0)
        toGo = g.at(t).toGo
        if t >= g.wait + 2 * (g.spring?.duration ?? 0), abs(toGo) < 0.5 { stopGlide() }
        scrollToBottom()
    }

    private func letGo() {
        guard caught != nil else { return }
        caught = nil
        toGo = 0
        guard pinned else { return }
        if !still { startGlide(max(minOffset, maxOffset) - collectionView.contentOffset.y, on: Self.panel) }
        scrollToBottom()
    }

    @objc private func keyboardMoves() { keyboardMoved = CACurrentMediaTime() }

    /// Reduce Motion, or Trek's own calm setting.
    private var still: Bool { (environment?.calm ?? false) || UIAccessibility.isReduceMotionEnabled }

    func setEnvironment(_ env: TranscriptEnvironment) {
        let resize = environment.map { $0.sizing != env.sizing } ?? false
        environment = env
        guard resize, isViewLoaded else { return }
        // Every row's height changes with the text size: measure again, keeping the reader's row.
        let anchor = pinned ? nil : captureAnchor()
        ours += 1
        defer { ours -= 1 }
        measured.removeAll()
        estimates.removeAll()
        heights = rows.map { estimate($0) }
        collectionView.reloadData()
        collectionView.layoutIfNeeded()
        settle(anchor)
    }

    // MARK: Rows in

    /// Rows that came while an update was under way (`update` lays out, and a layout pass can
    /// ask for the rows again): applied once it's done, never inside it, so the batch update
    /// under way sees the counts it was built from.
    private var updating = false
    private var pendingRows: (rows: [TranscriptRow], generation: Int, animated: Bool)?

    func update(rows new: [TranscriptRow], generation g: Int, animated: Bool = false) {
        guard isViewLoaded else { return }
        if updating {
            pendingRows = (new, g, animated || (pendingRows?.animated ?? false))
            return
        }
        updating = true
        ours += 1
        apply(rows: new, generation: g, animated: animated)
        ours -= 1
        updating = false
        notePlace()
        if let next = pendingRows.take() {
            update(rows: next.rows, generation: next.generation, animated: next.animated)
        }
    }

    private func apply(rows new: [TranscriptRow], generation g: Int, animated: Bool) {
        if generation == nil {
            // Just opened, at the latest; or in place of a list that was being read (the layout
            // may take over by itself).
            generation = g
            let place = takesOver
            rows = new
            reindex()
            heights = new.map { estimate($0) }
            collectionView.reloadData()
            collectionView.layoutIfNeeded()
            ScrollProbe.note("opened: \(new.count) rows\(place == nil ? "" : ", in place of another list")")
            if place == nil { scrollToBottom() } else { takeOver() }
            return
        }
        let old = rows
        // The transcript was replaced, and its ids are positions (`i<n>`): the same id may be
        // another item now, and the same item have another id. What each row says tells them apart,
        // and what was measured goes with it.
        let replaced = g != generation
        generation = g
        let moves = replaced ? Self.moves(from: old, to: new) : nil
        if let moves {
            var kept: [String: CGFloat] = [:], guesses: [String: CGFloat] = [:]
            for (i, j) in moves.enumerated() {
                guard let j else { continue }
                kept[new[j].id] = measured[old[i].id]
                guesses[new[j].id] = estimates[old[i].id]
            }
            measured = kept
            estimates = guesses
            ScrollProbe.note("replaced: \(old.count) rows, \(new.count) now, \(moves.lazy.filter { $0 != nil }.count) of them the same")
        }
        if !replaced, old.count == new.count, zip(old, new).allSatisfy({ $0.id == $1.id }) {
            // The same rows: redraw the ones that changed (an answer being written, a group opened).
            let changed = (0..<new.count).filter { old[$0] != new[$0] }
            let anchor = pinned || changed.isEmpty ? nil : captureAnchor()
            rows = new
            reconfigure(changed)
            // A row taken out and one put in elsewhere: the ones between have each other's ids.
            if let anchor, let at = place(of: anchor, from: old, moves: nil), at.row != anchor.row {
                collectionView.layoutIfNeeded()
                settle(at)
                collectionView.layoutIfNeeded()
            }
            if animated, !changed.isEmpty { animateResize() }
            return
        }
        // Rows went in or out: the rows both lists start with and end with stay; what's between
        // them is replaced. A page of earlier rows is all "between" at the start, new rows at the
        // end; a turn's rows rebuilt at the end likewise.
        var p = 0
        func stays(_ i: Int, _ j: Int) -> Bool { old[i].id == new[j].id && (moves.map { $0[i] == j } ?? true) }
        while p < old.count, p < new.count, stays(p, p) { p += 1 }
        var s = 0
        while s < old.count - p, s < new.count - p, stays(old.count - 1 - s, new.count - 1 - s) { s += 1 }
        let anchor = pinned ? nil : captureAnchor()
        carryWhole(from: old[p..<(old.count - s)], to: new[p..<(new.count - s)])
        var newHeights = new.map { measured[$0.id] ?? estimate($0) }
        let emptied = emptyFooter(of: new, heights: &newHeights)
        let deleted = (p..<(old.count - s)).map { IndexPath(item: $0, section: 0) }
        let inserted = (p..<(new.count - s)).map { IndexPath(item: $0, section: 0) }
        // The collection view counts from its last layout: when that isn't the list the batch
        // was built from (a layout it skipped), a batch update would be inconsistent and UIKit
        // stops the app; it is drawn afresh instead. Counted while the rows are still the old
        // ones, so a view that asks its data source here hears the list the batch starts from.
        let counted = collectionView.numberOfItems(inSection: 0)
        var batched = false
        if old.isEmpty || counted != old.count || deleted.count + inserted.count > 3000 {
            if counted != old.count { ScrollProbe.note("rows redrawn: the view counted \(counted), the list had \(old.count)") }
            take(new, heights: newHeights)
            collectionView.reloadData()
        } else {
            batched = true
            UIView.performWithoutAnimation {
                collectionView.performBatchUpdates {
                    // The rows change inside the batch, as UIKit asks: a collection view whose
                    // layout wasn't up to date reloads as the batch begins, and counted the new
                    // rows as the ones before it when they had changed already. The inserts on top
                    // then didn't add up, and UIKit stopped the app (`Invalid batch updates`, seen
                    // on 21 November 2026).
                    take(new, heights: newHeights)
                    collectionView.deleteItems(at: deleted)
                    collectionView.insertItems(at: inserted)
                }
            }
            // Rows kept at either end whose content changed.
            var changed: [Int] = []
            for i in 0..<p where old[i] != new[i] { changed.append(i) }
            for k in 0..<s where old[old.count - 1 - k] != new[new.count - 1 - k] { changed.append(new.count - 1 - k) }
            reconfigure(changed)
        }
        if let emptied { (collectionView.cellForItem(at: IndexPath(item: emptied, section: 0)) as? TranscriptCell)?.measureAgain() }
        collectionView.layoutIfNeeded()
        let at = anchor.flatMap { place(of: $0, from: old, moves: moves) }
        // Nothing of what was here is left: at the latest, as a thread just opened.
        if replaced, anchor != nil, at == nil {
            pinned = true
            userScrolled = false
        }
        settle(at)
        // The rows at the new offset drawn now, not at the next pass.
        collectionView.layoutIfNeeded()
        // The rows being read went, and everything after them: what's left ends here.
        if replaced, !pinned, let at, at.gone, maxOffset - collectionView.contentOffset.y < 32 { pinned = true }
        if inserted.count > 0, p <= 2 { ScrollProbe.note("\(inserted.count) rows in above, kept \(at.map { rows[$0.row].id } ?? "the bottom")") }
        // New at the end (only the footer after them), with the reader there to see them.
        if batched, !replaced, pinned, s <= 1 { reveal(inserted, after: old) }
        checkEarlier()
    }

    /// Rows new to the transcript at its end (a message just sent, an answer begun, a request
    /// answered) come in rather than appear: a fade, and a rise of a few points. Only what they
    /// draw moves, never their place in the list, so the bottom and the reader's place stay exactly
    /// where the list put them. A fade alone with Reduce Motion; nothing for a block already shown
    /// under another row id (an answer cut into parts).
    private func reveal(_ paths: [IndexPath], after old: [TranscriptRow]) {
        guard !paths.isEmpty, paths.count <= 12 else { return }
        var shown = Set<String>()
        for row in old { if case .block(let r) = row { shown.insert(r.block.id) } }
        for path in paths where path.item < rows.count {
            guard case .block(let r) = rows[path.item], !shown.contains(r.block.id),
                  let cell = collectionView.cellForItem(at: path) as? TranscriptCell else { continue }
            cell.reveal(rise: still ? 0 : 12)
        }
    }

    /// The turn's last rows are coming in, and the working line under them is going: its room goes
    /// in the same layout. Left to measure itself, a frame or two later, it had the bottom go up by
    /// the rows and back down by the line at each turn's end (the scroll probe: 74 pt, then 93).
    /// `heights` of `rows` with the working line's room gone, if it's going: its index, whose cell
    /// is measured again once the rows are in.
    private func emptyFooter(of rows: [TranscriptRow], heights: inout [CGFloat]) -> Int? {
        guard case .footer(let store)? = rows.last, store.footerEmpty, let last = heights.indices.last, heights[last] > 0 else { return nil }
        heights[last] = 0
        measured[rows[last].id] = 0
        return last
    }

    /// The list's rows become `new`, with their heights.
    private func take(_ new: [TranscriptRow], heights newHeights: [CGFloat]) {
        rows = new
        reindex()
        heights = newHeights
    }

    /// An answer done being written goes from one row to its parts (`AnswerPart`), with new ids and
    /// no heights. Its own height is known, so their guesses are made to add up to it: from guesses
    /// of their own the answer lurched, at the latest, up a frame and back the next (the scroll
    /// probe had it at +88 and -93 pt), then settled as they were measured.
    private func carryWhole(from old: ArraySlice<TranscriptRow>, to new: ArraySlice<TranscriptRow>) {
        for row in old {
            guard case .block(let whole) = row, whole.part == nil, let height = measured[row.id] else { continue }
            let parts = new.filter { if case .block(let b) = $0 { b.part != nil && b.block.id == whole.block.id } else { false } }
            guard !parts.isEmpty else { continue }
            let shares = TranscriptRow.shareOut(height, guesses: parts.map { estimate($0) }, gaps: parts.dropFirst().reduce(0) { $0 + $1.gapBefore })
            for (part, share) in zip(parts, shares) { estimates[part.id] = share }
        }
    }

    private func reindex() {
        index.removeAll(keepingCapacity: true)
        for (i, r) in rows.enumerated() { index[r.id] = i }
        gaps = rows.map(\.gapBefore)
    }

    /// Redraw rows whose content changed: the ones on screen now (the others are drawn, and
    /// measured, when they come into view).
    private func reconfigure(_ changed: [Int]) {
        guard !changed.isEmpty else { return }
        let visible = Set(collectionView.indexPathsForVisibleItems.map(\.item))
        let paths = changed.filter { visible.contains($0) }.map { IndexPath(item: $0, section: 0) }
        guard !paths.isEmpty else { return }
        UIView.performWithoutAnimation { collectionView.reconfigureItems(at: paths) }
    }

    /// The rows just redrawn take their new heights, and the rows under them move, over a moment
    /// (the redrawn rows clip what they don't have room for yet).
    private func animateResize() {
        let cells = collectionView.visibleCells
        cells.forEach { $0.clipsToBounds = true }
        UIView.animate(withDuration: 0.24, delay: 0, options: [.curveEaseInOut, .allowUserInteraction, .beginFromCurrentState]) {
            self.collectionView.layoutIfNeeded()
        } completion: { _ in
            cells.forEach { $0.clipsToBounds = false }
        }
    }

    // MARK: Heights

    /// Guesses made so far, by row id: a page landing guesses only its own rows (a guess reads
    /// the row's text).
    private var estimates: [String: CGFloat] = [:]

    private func estimate(_ row: TranscriptRow) -> CGFloat {
        if let e = estimates[row.id] { return e }
        let e = row.estimatedHeight(width: max(200, collectionView?.bounds.width ?? 400))
        estimates[row.id] = e
        return e
    }

    /// A row's measured height: kept, and the offset to move by so what's on screen doesn't move
    /// (nil: none). A row wholly above the screen's top moves everything under it. One that
    /// crosses the top does when it's measured for the first time (scrolling up brings it in
    /// from above at its estimate: what's on screen is its foot and the rows after it). But a
    /// row already measured that crosses the top and changes height is the answer being read
    /// while it's still being written: it grows at its foot, below what's being read, and the
    /// offset stays. It used to move by every line that arrived, so the text ran away under the
    /// reader for as long as the answer streamed (seen on an iPhone).
    fileprivate func measured(_ h: CGFloat, at i: Int) -> CGFloat? {
        guard i < rows.count else { return nil }
        let old = heights[i]
        let first = measured[rows[i].id] == nil
        heights[i] = h
        measured[rows[i].id] = h
        guard !pinned, let cv = collectionView else { return nil }
        var delta = h - old
        // A row going from empty to drawn (or back) takes (or gives back) the gap before it too.
        if (old == 0) != (h == 0) { delta += h > 0 ? gaps[i] : -gaps[i] }
        let top = cv.contentOffset.y + cv.adjustedContentInset.top
        let moves = Self.movesWhatIsRead(origin: layout.origin(of: i), height: old, top: top, first: first)
        if ScrollProbe.on, abs(delta) > 0.5 { ScrollProbe.note("measured \(rows[i].id): \(Int(old))→\(Int(h))\(moves ? ", above the screen: offset \(Int(delta))" : "")") }
        return moves ? delta : nil
    }

    /// Whether a change in the height of a row at `origin`, `height` tall until now, moves what
    /// is on screen below `top` (so the offset must follow it): `first`, it had only been
    /// estimated.
    nonisolated static func movesWhatIsRead(origin: CGFloat, height: CGFloat, top: CGFloat, first: Bool) -> Bool {
        guard origin < top - 0.5 else { return false }
        return first || origin + height <= top + 0.5
    }

    // MARK: Keeping the reader's place

    private struct Anchor {
        var row: Int
        /// Its top's distance from the content offset.
        var y: CGFloat
        /// Where every row was then, for the nearest one still there when this one goes.
        var tops: [CGFloat] = []
        /// It stands in for the row that was being read.
        var gone = false
    }

    /// The first row of the transcript proper on screen (not the marker above it).
    private func captureAnchor() -> Anchor? {
        guard let cv = collectionView, !rows.isEmpty else { return nil }
        let top = cv.contentOffset.y + cv.adjustedContentInset.top
        var i = layout.firstIndex(endingBelow: top)
        while i < rows.count, rows[i].isMarker || heights[i] == 0 { i += 1 }
        guard i < rows.count else { return nil }
        return Anchor(row: i, y: layout.origin(of: i) - cv.contentOffset.y, tops: layout.tops)
    }

    /// Where each of the rows `old` is among `new` (nil: gone), by what they say, in order.
    static func moves(from old: [TranscriptRow], to new: [TranscriptRow]) -> [Int?] {
        let a = old.map(\.says), b = new.map(\.says)
        var p = 0
        while p < a.count, p < b.count, a[p] == b[p] { p += 1 }
        var s = 0
        while s < a.count - p, s < b.count - p, a[a.count - 1 - s] == b[b.count - 1 - s] { s += 1 }
        var out: [Int?] = Array(0..<p)
        if a.count + b.count - 2 * (p + s) > diffAtMost {
            out += movesOfTheOnly(Array(a[p..<(a.count - s)]), Array(b[p..<(b.count - s)])).map { $0.map { $0 + p } }
            for k in 0..<s { out.append(b.count - s + k) }
            return out
        }
        var went = Set<Int>(), came = Set<Int>()
        for change in Array(b[p..<(b.count - s)]).difference(from: Array(a[p..<(a.count - s)])) {
            switch change {
            case .remove(let i, _, _): went.insert(p + i)
            case .insert(let j, _, _): came.insert(p + j)
            }
        }
        var j = p
        for i in p..<(a.count - s) {
            if went.contains(i) { out.append(nil); continue }
            while came.contains(j) { j += 1 }
            out.append(j)
            j += 1
        }
        for k in 0..<s { out.append(b.count - s + k) }
        return out
    }

    /// The most rows, of both lists together, told apart one by one: the time that takes grows
    /// with the square of how much differs, and it's taken from the frame.
    static let diffAtMost = 2000

    /// `moves` for lists too long for that: by what only one row of each says, as many of those as
    /// are in the same order in both, and the rows that say the same on either side of them.
    private static func movesOfTheOnly(_ a: [String], _ b: [String]) -> [Int?] {
        var places: [String: (a: Int?, b: Int?)] = [:]
        places.reserveCapacity(a.count + b.count)
        // (-1: said more than once.)
        for (i, w) in a.enumerated() { places[w, default: (nil, nil)].a = places[w]?.a == nil ? i : -1 }
        for (j, w) in b.enumerated() where places[w] != nil { places[w]!.b = places[w]!.b == nil ? j : -1 }
        // The longest run of them that goes up in both: `ends[n]` ends the best one of `n + 1`.
        var pairs: [(i: Int, j: Int, before: Int?)] = [], ends: [Int] = []
        for (i, w) in a.enumerated() {
            guard let at = places[w], at.a == i, let j = at.b, j >= 0 else { continue }
            var lo = 0, hi = ends.count
            while lo < hi {
                let mid = (lo + hi) / 2
                if pairs[ends[mid]].j < j { lo = mid + 1 } else { hi = mid }
            }
            pairs.append((i, j, lo > 0 ? ends[lo - 1] : nil))
            if lo == ends.count { ends.append(pairs.count - 1) } else { ends[lo] = pairs.count - 1 }
        }
        var out = [Int?](repeating: nil, count: a.count)
        var next = ends.last
        while let n = next {
            out[pairs[n].i] = pairs[n].j
            next = pairs[n].before
        }
        // Down from each, then up, never past the next one that's found.
        var limit = [Int](repeating: b.count, count: a.count + 1)
        for i in a.indices.reversed() { limit[i] = out[i] ?? limit[i + 1] }
        for i in a.indices.dropFirst() where out[i] == nil {
            if let j = out[i - 1], j + 1 < limit[i], a[i] == b[j + 1] { out[i] = j + 1 }
        }
        var floor = -1
        var floors = [Int](repeating: -1, count: a.count)
        for i in a.indices {
            floors[i] = floor
            if let j = out[i] { floor = j }
        }
        for i in a.indices.dropLast().reversed() where out[i] == nil {
            if let j = out[i + 1], j - 1 > floors[i], a[i] == b[j - 1] { out[i] = j - 1 }
        }
        return out
    }

    /// Where the row at `anchor` is now that the rows aren't `old` any more: by its id where that
    /// still says the same, else by what it said; gone, the nearest one still there, kept where
    /// that one was.
    private func place(of anchor: Anchor, from old: [TranscriptRow], moves known: [Int?]?) -> Anchor? {
        let row = old[anchor.row]
        if known == nil {
            // (The row may have just become parts: the first starts where it did.)
            if let i = index[row.id] ?? index["\(row.id)#0"] {
                let was = row.says, now = rows[i].says
                // An answer being written says more as it goes, and a group gets its first call.
                if was == now || was.hasPrefix("thought") || now.hasPrefix(was) { return Anchor(row: i, y: anchor.y) }
            }
        }
        let moves = known ?? Self.moves(from: old, to: rows)
        func at(_ i: Int) -> Anchor? {
            guard moves.indices.contains(i), let j = moves[i], !rows[j].isChrome, !rows[j].isMarker, anchor.tops.indices.contains(i) else { return nil }
            return Anchor(row: j, y: anchor.y + anchor.tops[i] - anchor.tops[anchor.row], gone: i != anchor.row)
        }
        for d in 0..<max(1, old.count) {
            if let a = at(anchor.row + d) ?? at(anchor.row - d) { return a }
        }
        return nil
    }

    /// Which thread this is the list of.
    func show(_ s: ThreadStore) {
        guard s !== store else { return }
        store = s
        // The list it takes over from is still there, or has only just gone (`AppModel.listGone`).
        takesOver = s.place
        // One made ahead of being shown leaves it to the one on screen, and takes it as it appears:
        // SwiftUI makes some that never do (an iPad's split view opening out), and one of those
        // took it along when it went.
        let other = s.list as? TranscriptController
        if other?.onScreen != true || onScreen { s.list = self }
    }

    private var onScreen: Bool { viewIfLoaded?.window != nil }

    /// The place this list starts at, when it takes over from another: one of another width, as an
    /// iPad window made narrow or wide has. One as wide is the thread opened again (from a
    /// sub-agent's, say, over the list it was opened from), and starts at the latest.
    private var takesOver: ReaderPlace?

    /// Back on top of the same thread opened again over it: it's the list once more.
    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        guard let s = store, s.list !== self else { return }
        s.list = self
        notePlace()
    }

    /// Goes on from there, once it has a size.
    private func takeOver() {
        guard let place = takesOver, let cv = collectionView, cv.bounds.height > 100, !rows.isEmpty else { return }
        takesOver = nil
        guard abs(place.width - cv.bounds.width) > 1 else { return scrollToBottom() }
        guard let i = index[place.row].flatMap({ rows[$0].says == place.says ? $0 : nil }) ?? rows.firstIndex(where: { $0.says == place.says }) else {
            return scrollToBottom()
        }
        userScrolled = true
        pinned = false
        // Again once the rows it lands on are measured.
        for _ in 0..<3 {
            settle(Anchor(row: i, y: place.y - cv.adjustedContentInset.top))
            cv.layoutIfNeeded()
        }
        notePlace()
    }

    /// It's off the screen for good.
    func gone() {
        guard let s = store else { return }
        if s.list === self { s.list = nil }
        store = nil
        listGone(s)
    }

    /// Tells the store where the reader is, for a list that takes over and for what it may let go.
    private func notePlace() {
        guard let s = store, s.list === self, generation != nil, takesOver == nil, !updating else { return }
        guard !pinned else {
            if s.place != nil { s.place = nil }
            return
        }
        guard let cv = collectionView, view.window != nil || s.place == nil, let a = captureAnchor() else { return }
        s.place = ReaderPlace(row: rows[a.row].id, says: rows[a.row].says, y: a.y + cv.adjustedContentInset.top,
                              width: cv.bounds.width)
    }

    /// After rows changed: the anchor row back where it was, or the bottom at the latest.
    private func settle(_ anchor: Anchor?) {
        if pinned { return scrollToBottom() }
        guard let anchor, let cv = collectionView else { return }
        ours += 1
        defer { ours -= 1 }
        let y = layout.origin(of: anchor.row) - anchor.y
        let clamped = min(max(y, minOffset), max(minOffset, maxOffset))
        if abs(cv.contentOffset.y - clamped) > 0.25 { cv.contentOffset.y = clamped }
    }

    private var minOffset: CGFloat { -collectionView.adjustedContentInset.top }
    private var maxOffset: CGFloat {
        collectionView.contentSize.height + collectionView.adjustedContentInset.bottom - collectionView.bounds.height
    }

    private func scrollToBottom() {
        guard let cv = collectionView else { return }
        ours += 1
        defer { ours -= 1 }
        let y = max(minOffset, maxOffset) - toGo
        if abs(cv.contentOffset.y - y) > 0.25 { cv.contentOffset.y = y }
    }

    func scrollToLatest(animated: Bool) {
        guard let cv = collectionView else { return }
        ours += 1
        defer { ours -= 1 }
        pinned = true
        caught = nil
        elsewhere = 0
        stray = 0
        toTop = false
        stopGlide()
        // A flick still running ends here: it would count as the reader's own scrolling.
        cv.setContentOffset(cv.contentOffset, animated: false)
        // From far up, most of the way in one step (rows on the way needn't be drawn), then glide.
        // `toGo` says it isn't there yet: the layout, which measures the rows it lands on, puts a
        // list that's at the latest at its end.
        if animated, !still, cv.contentOffset.y < maxOffset - 3 * cv.bounds.height {
            toGo = cv.bounds.height
            scrollToBottom()
            cv.layoutIfNeeded()
        }
        // (`setContentOffset(animated:)` lost to the next layout, which puts a list that's at the
        // latest at its end: the way there was one frame.)
        if animated, !still { startGlide(max(minOffset, maxOffset) - cv.contentOffset.y, on: Self.jump) }
        scrollToBottom()
    }

    /// The reader is moving it, or it's still going from that. A finger resting on it isn't.
    private var moving: Bool { collectionView.isDragging || collectionView.isDecelerating || driving || toTop || CACurrentMediaTime() - elsewhere < 0.2 }
    private var touching: Bool { collectionView.isTracking || moving }

    /// `-TrekAutoScroll <n>` (debug builds): scrolls up by itself, as a reader would, where no
    /// touches can be scripted (a real iPhone).
    private var driving = false
    #if DEBUG
    private var drive: (link: CADisplayLink, frame: Int, left: Int)?

    private func startDriving() {
        let link = CADisplayLink(target: self, selector: #selector(driveTick))
        link.add(to: .main, forMode: .common)
        drive = (link, 0, ScrollProbe.autoScroll)
        driving = true
        userScrolled = true
        ScrollProbe.note("auto-scroll: \(ScrollProbe.autoScroll) swipes")
    }

    /// One swipe: up for 45 frames at a speed that eases in and out (a page and a half), then a
    /// rest of 30 frames. Each frame moves from where the list is now, so the list's own
    /// corrections (a row measured above, a page landing) stand, as they do under a finger.
    @objc private func driveTick() {
        guard var d = drive, let cv = collectionView else { return }
        let f = d.frame % 75
        if f < 45 {
            let t = Double(f) / 45
            let speed = 70 * sin(t * .pi)
            cv.contentOffset.y = max(minOffset, cv.contentOffset.y - speed)
            pinned = false
        }
        d.frame += 1
        if d.frame % 75 == 0 { d.left -= 1 }
        if d.left <= 0 || cv.contentOffset.y <= minOffset + 0.5 && !edgesNearTopLoading {
            d.link.invalidate()
            drive = nil
            driving = false
            ScrollProbe.note("auto-scroll done")
            return
        }
        drive = d
        updateEdges()
    }

    /// At the top with earlier rows still on their way: wait for them rather than stop.
    private var edgesNearTopLoading: Bool { rows.contains { if case .earlier = $0 { true } else { false } } }
    #endif

    /// Where the reader was when the list got the size it's about to be laid out at (rotated, an
    /// iPad window resized): UIKit moves the offset as it sets it, before anything is laid out.
    private var resized: (id: String, anchor: Anchor)?

    private func beforeResize() {
        guard !pinned, generation != nil, resized == nil, let a = captureAnchor() else { return }
        resized = (rows[a.row].id, a)
    }

    private func afterLayout() {
        ours += 1
        defer { ours -= 1 }
        let before = resized.take().flatMap { r in index[r.id].map { Anchor(row: $0, y: r.anchor.y) } }
        if layout.width != measuredWidth {
            // Another width: every height changes. Measure again, keeping the reader's row.
            let first = measuredWidth == 0
            measuredWidth = layout.width
            if !first {
                let anchor = pinned ? nil : before ?? captureAnchor()
                measured.removeAll()
                estimates.removeAll()
                heights = rows.map { estimate($0) }
                layout.invalidateLayout()
                collectionView.layoutIfNeeded()
                settle(anchor)
            }
        } else if let before {
            settle(before)
        }
        takeOver()
        if !touching { letGo() }
        if pinned, !touching { scrollToBottom() }
        lastSizes = sizes
        updateEdges()
    }

    private func afterInsetsChange() {
        // The composer grew or the keyboard came up: at the latest, stay there.
        if pinned { scrollToBottom() }
    }

    private func updateEdges() {
        notePlace()
        guard let cv = collectionView else { return }
        let offset = cv.contentOffset.y + cv.adjustedContentInset.top
        let fromBottom = cv.contentSize.height + cv.adjustedContentInset.bottom - cv.contentOffset.y - cv.bounds.height
        let e = TranscriptEdges(nearTop: offset < 1400, awayFromBottom: fromBottom > 520)
        if e != edges {
            edges = e
            edgesChanged(e)
        }
        checkEarlier()
    }

    /// Earlier items load as the reader scrolls up towards them, or straight away while what's
    /// loaded doesn't fill the screen; not while the list settles at the bottom.
    private func checkEarlier() {
        guard let cv = collectionView, !rows.isEmpty else { return }
        let short = cv.contentSize.height < cv.bounds.height - cv.adjustedContentInset.top - cv.adjustedContentInset.bottom
        if short || (edges.nearTop && userScrolled) { loadEarlier() }
    }

    // MARK: Data source and delegate

    func numberOfSections(in collectionView: UICollectionView) -> Int { 1 }

    func collectionView(_ collectionView: UICollectionView, numberOfItemsInSection section: Int) -> Int { rows.count }

    func collectionView(_ collectionView: UICollectionView, cellForItemAt indexPath: IndexPath) -> UICollectionViewCell {
        let cell = collectionView.dequeueReusableCell(withReuseIdentifier: TranscriptCell.reuse, for: indexPath) as! TranscriptCell
        let row = rows[indexPath.item]
        // The row says when it grows or shrinks by itself (the working footer's sub-agents card
        // coming in, a card's state moving on): measured again, so it never draws over the rows
        // around it or under the composer.
        let content = row.readableWidth().padding(.horizontal, 20)
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { [weak cell] h in cell?.contentHeight(h) }
            .id(row.id)
        let view = environment.map { AnyView($0.apply(content)) } ?? AnyView(content)
        cell.configure(view, id: row.id, parent: self)
        cell.answerMenu = row.answer.map { text, r in
            AnswerMenu(answer: text, part: r.part?.text, offers: { [weak self] in
                guard let env = self?.environment else { return [] }
                return env.model.wordsActions(in: r.threadID, botChat: env.botChat)
            }, act: { r.act(.words($0, $1)) })
        }
        return cell
    }

    func scrollViewWillBeginDragging(_ scrollView: UIScrollView) {
        toTop = false
        if pinned, glide != nil {
            let rest = toGo
            stopGlide()
            toGo = rest
            caught = scrollView.contentOffset.y
        }
        if !userScrolled {
            userScrolled = true
            checkEarlier()
        }
    }

    func scrollViewDidEndDragging(_ scrollView: UIScrollView, willDecelerate decelerate: Bool) {
        if !decelerate { letGo() }
    }

    func scrollViewDidEndDecelerating(_ scrollView: UIScrollView) { letGo() }

    /// The list itself is moving the offset, or laying out: what moves then isn't the reader.
    private var ours = 0
    /// When the list was last moved by something else with no finger on it: the status bar tapped,
    /// VoiceOver, a keyboard's keys.
    private var elsewhere: CFTimeInterval = 0
    /// When it was last moved by something that may have been that.
    private var stray: CFTimeInterval = 0
    /// On its way to the top: the status bar was tapped.
    private var toTop = false

    private func goesElsewhere() {
        elsewhere = CACurrentMediaTime()
        stopGlide()
        caught = nil
        userScrolled = true
    }

    func scrollViewShouldScrollToTop(_ scrollView: UIScrollView) -> Bool {
        toTop = true
        goesElsewhere()
        return true
    }

    func scrollViewDidScrollToTop(_ scrollView: UIScrollView) {
        toTop = false
        elsewhere = CACurrentMediaTime()
    }
    private var lastSizes = [CGFloat]()
    private var sizes: [CGFloat] {
        let cv = collectionView!
        return [cv.bounds.width, cv.bounds.height, cv.contentSize.height, cv.adjustedContentInset.top, cv.adjustedContentInset.bottom]
    }

    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        let cv = collectionView!
        let y = cv.contentOffset.y
        // The same list on the same screen, somewhere else, and not by its own doing: the reader's.
        // Twice in a row, as a scroll with an animation is: UIKit moves it once for reasons of its
        // own, and whoever is at the latest stays there.
        let held = cv.isDragging || cv.isDecelerating || driving
        if !held, ours == 0, !cv.layingOut, sizes == lastSizes, abs(y - lastOffset) > 0.5, generation != nil {
            let now = CACurrentMediaTime()
            if now - stray < 0.15 || now - elsewhere < 0.2 { goesElsewhere() }
            stray = now
            ScrollProbe.note("moved with no finger on it: \(Int(lastOffset))→\(Int(y))")
        }
        lastSizes = sizes
        if moving {
            // The reader moved it: at the latest (or within a few points of it, or of where they
            // caught it on its way there), it stays there.
            if let from = caught {
                caught = from - y < 32 ? from : nil
                toGo = caught == nil ? 0 : max(minOffset, maxOffset) - y
            }
            pinned = maxOffset - y < 32 || caught != nil
        } else if abs(y - lastOffset) > 700 {
            scrollLog.info("transcript moved \(Int(y - self.lastOffset)) pt by itself, content \(Int(cv.contentSize.height)), pinned \(self.pinned), \(self.rows.count) rows")
        }
        lastOffset = y
        updateEdges()
    }

    // MARK: Probe

    private var probeLast: (id: String, y: CGFloat)?

    /// Once a frame, what's on screen (`-TrekScrollProbe YES`): the row at the top, where it is,
    /// and how far the row that was at the top last frame moved on screen since (`motion`).
    @objc private func probeTick() {
        guard let cv = collectionView, isViewLoaded, view.window != nil else { return }
        let top = cv.contentOffset.y + cv.adjustedContentInset.top
        var i = layout.firstIndex(endingBelow: top)
        while i < rows.count, heights[i] == 0 { i += 1 }
        // Rows with something drawn on screen (a blank screen has none).
        let bottom = cv.contentOffset.y + cv.bounds.height - cv.adjustedContentInset.bottom
        let visible = cv.indexPathsForVisibleItems.filter { ip in
            let i = ip.item
            return i < heights.count && heights[i] > 0 && layout.origin(of: i) < bottom && layout.origin(of: i) + heights[i] > top
        }.count
        var motion: CGFloat?
        if let last = probeLast, let j = index[last.id] { motion = layout.origin(of: j) - top - last.y }
        probeLast = i < rows.count ? (rows[i].id, layout.origin(of: i) - top) : nil
        ScrollProbe.frame(offset: cv.contentOffset.y, contentHeight: cv.contentSize.height, top: i < rows.count ? rows[i].id : nil,
                          index: i < rows.count ? i : nil, topY: i < rows.count ? layout.origin(of: i) - top : nil, visible: visible,
                          touching: touching, rows: rows.count, motion: motion)
    }
}

// MARK: Collection view

final class TranscriptCollectionView: UICollectionView {
    var didLayout: () -> Void = {}
    var insetsChanged: () -> Void = {}
    var willResize: () -> Void = {}
    var willScroll: () -> Void = {}
    /// It's being laid out or given another size: UIKit may move the offset as part of that.
    private(set) var layingOut = false

    override func layoutSubviews() {
        layingOut = true
        super.layoutSubviews()
        layingOut = false
        didLayout()
    }

    /// VoiceOver and Switch Control scroll it by the page.
    override func accessibilityScroll(_ direction: UIAccessibilityScrollDirection) -> Bool {
        willScroll()
        return super.accessibilityScroll(direction)
    }

    override var frame: CGRect {
        get { super.frame }
        set {
            guard newValue.size != super.frame.size else { return super.frame = newValue }
            willResize()
            let was = layingOut
            layingOut = true
            super.frame = newValue
            layingOut = was
            setNeedsLayout()
        }
    }

    /// Rows that measure shorter than guessed leave the list past its end, and UIKit brings it back
    /// with an animation of its own. The list keeps its place itself, and took that animation's
    /// steps for the reader's scrolling: it stopped following the latest. In one step, then.
    override func setContentOffset(_ contentOffset: CGPoint, animated: Bool) {
        super.setContentOffset(contentOffset, animated: animated && !layingOut)
    }

    override func adjustedContentInsetDidChange() {
        super.adjustedContentInsetDidChange()
        insetsChanged()
    }
}

// MARK: Layout

/// Rows one under another, `spacing` apart (or as close as the row asks), each as tall as it
/// measured (a guess until then).
final class TranscriptLayout: UICollectionViewLayout {
    static let spacing: CGFloat = 18
    static let top: CGFloat = 12
    static let bottom: CGFloat = 16

    weak var source: TranscriptController?
    private var ys: [CGFloat] = []
    private var hs: [CGFloat] = []
    private var height: CGFloat = 0
    private(set) var width: CGFloat = 0

    override func prepare() {
        super.prepare()
        guard let cv = collectionView, let source else { return }
        width = cv.bounds.width
        hs = source.heights
        let gaps = source.gaps
        ys = [CGFloat](repeating: 0, count: hs.count)
        var y = Self.top
        var placed = false
        for i in 0..<hs.count {
            if hs[i] > 0 {
                if placed { y += i < gaps.count ? gaps[i] : Self.spacing }
                ys[i] = y
                y += hs[i]
                placed = true
            } else {
                ys[i] = y
            }
        }
        height = y + Self.bottom
    }

    override var collectionViewContentSize: CGSize { CGSize(width: width, height: height) }

    /// Every row's top.
    var tops: [CGFloat] { ys }

    func origin(of i: Int) -> CGFloat { i < ys.count ? ys[i] : height }

    /// The first row whose bottom is below `y`.
    func firstIndex(endingBelow y: CGFloat) -> Int {
        var lo = 0, hi = ys.count
        while lo < hi {
            let mid = (lo + hi) / 2
            if ys[mid] + hs[mid] <= y { lo = mid + 1 } else { hi = mid }
        }
        return lo
    }

    private func attributes(_ i: Int) -> UICollectionViewLayoutAttributes {
        let a = UICollectionViewLayoutAttributes(forCellWith: IndexPath(item: i, section: 0))
        a.frame = CGRect(x: 0, y: ys[i], width: width, height: hs[i])
        return a
    }

    override func layoutAttributesForElements(in rect: CGRect) -> [UICollectionViewLayoutAttributes]? {
        var out: [UICollectionViewLayoutAttributes] = []
        var i = firstIndex(endingBelow: rect.minY)
        // A row not measured yet is drawn (and so measured) even when it's empty so far.
        if i > 0, hs[i - 1] == 0 { i -= 1 }
        while i < ys.count, ys[i] <= rect.maxY {
            out.append(attributes(i))
            i += 1
        }
        return out
    }

    override func layoutAttributesForItem(at indexPath: IndexPath) -> UICollectionViewLayoutAttributes? {
        indexPath.item < ys.count ? attributes(indexPath.item) : nil
    }

    override func shouldInvalidateLayout(forBoundsChange newBounds: CGRect) -> Bool { newBounds.width != width }

    override func shouldInvalidateLayout(forPreferredLayoutAttributes preferred: UICollectionViewLayoutAttributes,
                                         withOriginalAttributes original: UICollectionViewLayoutAttributes) -> Bool {
        let i = original.indexPath.item
        guard let source, i < source.heights.count else { return false }
        return abs(preferred.size.height - source.heights[i]) > 0.5
    }

    override func invalidationContext(forPreferredLayoutAttributes preferred: UICollectionViewLayoutAttributes,
                                      withOriginalAttributes original: UICollectionViewLayoutAttributes) -> UICollectionViewLayoutInvalidationContext {
        let ctx = super.invalidationContext(forPreferredLayoutAttributes: preferred, withOriginalAttributes: original)
        if let dy = source?.measured(preferred.size.height, at: original.indexPath.item) {
            ctx.contentOffsetAdjustment = CGPoint(x: 0, y: dy)
        }
        return ctx
    }
}

// MARK: Cell

/// A row's SwiftUI view in a hosting controller of its own (so a row's sheets and menus present
/// as they do anywhere else), measured at the list's width once per content: laying out a long
/// answer is the costliest thing the list does, and the list asks for a cell's size often.
final class TranscriptCell: UICollectionViewCell {
    static let reuse = "row"
    private var host: UIHostingController<AnyView>?
    private var container: HostContainer?
    private(set) var rowID: String?
    /// The row is an answer: what the menu over words selected in it has ahead of Copy.
    var answerMenu: AnswerMenu?
    /// The height measured for the content as it is, and the width it was measured at.
    private var size: (width: CGFloat, height: CGFloat)?

    func configure(_ view: AnyView, id: String, parent: UIViewController) {
        rowID = id
        size = nil
        if let host {
            host.rootView = view
            // Measured again (self-sizing) now its content is new.
            invalidateIntrinsicContentSize()
            return
        }
        let hc = UIHostingController(rootView: view)
        // The hosting view says when its content's size changes (a group opened inside, an image
        // came in): the container hears of it and the row is measured again.
        hc.sizingOptions = .intrinsicContentSize
        hc.safeAreaRegions = []
        hc.view.backgroundColor = .clear
        let box = HostContainer(frame: contentView.bounds)
        box.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        box.hosted = hc.view
        box.changed = { [weak self] in
            self?.size = nil
            self?.invalidateIntrinsicContentSize()
        }
        contentView.addSubview(box)
        parent.addChild(hc)
        hc.view.translatesAutoresizingMaskIntoConstraints = false
        box.addSubview(hc.view)
        let bottom = hc.view.bottomAnchor.constraint(equalTo: box.bottomAnchor)
        bottom.priority = .defaultHigh
        NSLayoutConstraint.activate([
            hc.view.topAnchor.constraint(equalTo: box.topAnchor),
            hc.view.leadingAnchor.constraint(equalTo: box.leadingAnchor),
            hc.view.trailingAnchor.constraint(equalTo: box.trailingAnchor),
            bottom,
        ])
        hc.didMove(toParent: parent)
        host = hc
        container = box
    }

    override func buildMenu(with builder: any UIMenuBuilder) {
        super.buildMenu(with: builder)
        answerMenu?.add(to: builder, in: self)
    }

    /// Its content is about to change: what it measured before doesn't stand.
    func measureAgain() { size = nil }

    /// Comes in: from clear, eased out (a strong ease-out, 0.25 s), and from `rise` points low on a
    /// spring with no bounce. Drawn only: the layer's model stays where the layout put it, so
    /// nothing the list measures or places sees it.
    func reveal(rise: CGFloat) {
        let layer = contentView.layer
        let fade = CABasicAnimation(keyPath: "opacity")
        fade.fromValue = 0
        fade.toValue = 1
        fade.duration = 0.25
        fade.timingFunction = CAMediaTimingFunction(controlPoints: 0.23, 1, 0.32, 1)
        layer.add(fade, forKey: "reveal.fade")
        guard rise > 0 else { return }
        let up = CASpringAnimation(perceptualDuration: 0.32, bounce: 0)
        up.keyPath = "transform.translation.y"
        up.fromValue = rise
        up.toValue = 0
        up.duration = up.settlingDuration
        layer.add(up, forKey: "reveal.rise")
    }

    override func prepareForReuse() {
        super.prepareForReuse()
        contentView.layer.removeAnimation(forKey: "reveal.fade")
        contentView.layer.removeAnimation(forKey: "reveal.rise")
    }

    /// The row's content laid out at `height`: when that isn't the height the cell was given (it
    /// grew or shrank by itself), it's measured again.
    func contentHeight(_ height: CGFloat) {
        guard host != nil, abs(height - bounds.height) > 0.5 else { return }
        if let size, abs(size.height - ceil(height)) <= 0.5 { return }
        size = nil
        invalidateIntrinsicContentSize()
    }

    override func preferredLayoutAttributesFitting(_ attributes: UICollectionViewLayoutAttributes) -> UICollectionViewLayoutAttributes {
        guard let host else { return attributes }
        let width = attributes.size.width
        let height: CGFloat
        if let size, size.width == width {
            height = size.height
        } else {
            height = max(0, ceil(host.sizeThatFits(in: CGSize(width: width, height: .greatestFiniteMagnitude)).height))
            size = (width, height)
        }
        guard abs(attributes.size.height - height) > 0.25 else { return attributes }
        let out = attributes.copy() as! UICollectionViewLayoutAttributes
        out.size.height = height
        return out
    }
}

/// Holds a row's hosting view and says when the size the content wants changes.
private final class HostContainer: UIView {
    weak var hosted: UIView?
    var changed: () -> Void = {}
    private var ideal: CGSize?

    override func layoutSubviews() {
        super.layoutSubviews()
        guard let hosted else { return }
        let now = hosted.intrinsicContentSize
        if let ideal, ideal != now { changed() }
        ideal = now
    }
}
