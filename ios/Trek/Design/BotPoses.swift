import ImageIO
import SwiftUI
import UIKit

// Trek's characters as the app carries them (Resources/Bots): eight of them, plain or dressed, a
// picture for each pose. Open, busy, thinking and the rest are whole pictures. Blink, left and
// right hold only the eyes, on a clear canvas of the same size, and are drawn over open: a blink
// changes nothing but the eyes.

/// A picture of a character: `<character>-<plain|dressed>-<pose>.webp`.
nonisolated enum BotPose: String, CaseIterable, Sendable {
    case open, busy, thinking, asleep, delivering, happy, sad
    case needsYou = "needs-you"
    /// The eyes only, over `open`.
    case blink, left, right

    var isEyes: Bool { self == .blink || self == .left || self == .right }

    /// How a bot stands for its mood. At rest it stands open, where it blinks and glances; with
    /// something new and nothing else going on it holds that out until its chat is opened. Happy
    /// is a moment (`BotFigure` shows it as the mood turns), not a way to stand.
    static func standing(mood: BotMood, unread: Int) -> BotPose {
        switch mood {
        case .thinking: .thinking
        case .working: .busy
        case .alert: .needsYou
        case .sad: .sad
        case .resting: .asleep
        case .idle, .happy: unread > 0 ? .delivering : .open
        }
    }
}

nonisolated enum BotCast {
    /// The characters this app has pictures of. A computer may name another: its bot then shows
    /// the picture the computer sends for it.
    static let all = ["kitten", "bunny", "axolotl", "yeti", "frog", "bear", "dragon", "fox"]

    /// The character a computer's number names, as it gives one to a bot it makes: 1 to 8 in
    /// the order above, dressed; the next eight the same ones, plain.
    static func of(pal: Int) -> (character: String, dressed: Bool)? {
        guard pal >= 1, pal <= all.count * 2 else { return nil }
        return (all[(pal - 1) % all.count], pal <= all.count)
    }

    /// The number `of(pal:)` reads as this character.
    static func pal(_ character: String, dressed: Bool) -> Int? {
        all.firstIndex(of: character).map { $0 + 1 + (dressed ? 0 : all.count) }
    }

    /// What it wears when dressed, as the computer says it.
    static func wears(_ character: String) -> String {
        switch character {
        case "bunny": "Bow"
        case "axolotl": "Headphones"
        case "frog", "bear": "Glasses"
        case "dragon": "Bow tie"
        case "fox": "Beanie"
        default: "Scarf"
        }
    }

    /// How much larger than its picture a character is drawn, so the eight look one size side by
    /// side: the pictures are all on one canvas, and the fox is small on it.
    static func fit(_ character: String) -> CGFloat {
        switch character {
        case "fox": 1.1
        case "yeti": 1.03
        case "axolotl": 0.93
        default: 1
        }
    }

    /// Where every character's feet are, down its picture: it grows and settles from there.
    static let feet = UnitPoint(x: 0.5, y: 504.0 / 512.0)
}

nonisolated struct BotPoseKey: Hashable, Sendable {
    var character: String
    var dressed: Bool
    var pose: BotPose
    /// Drawn large (a bot's page, the one at the top of the list): decoded whole. Otherwise at
    /// the size a row needs, which is a quarter of the memory.
    var large: Bool

    var file: String { "\(character)-\(dressed ? "dressed" : "plain")-\(pose.rawValue)" }
    /// The most pixels a side it's decoded at. A picture is never made larger than its file.
    var pixels: Int { large ? 416 : 192 }
}

/// A decoded picture. A whole one fills the character's square; the eyes are cut down to what
/// they cover, with where that sits in the square (0 to 1, from the top left).
nonisolated struct BotPicture: Equatable, Sendable {
    var image: UIImage
    var rect: CGRect
}

/// The decoded pictures of the characters on screen, and no others but how each last stood in a
/// row. A character holds what it draws while it's in view and lets go as it leaves; a picture
/// nobody holds is dropped at once. Decoding is done off the main thread.
@MainActor @Observable
final class BotPoseStore {
    static let shared = BotPoseStore()

    private(set) var pictures: [BotPoseKey: BotPicture] = [:]
    /// Memory ran short: the eyes are dropped and stay still until the app is next brought to
    /// the front. What stands on screen stays.
    private(set) var eyesRest = false
    @ObservationIgnored private var holds: [BotPoseKey: Int] = [:]
    /// How each character last stood at a row's size: eight small pictures at most, kept after
    /// their rows have left, so a row that comes back has something to draw at once.
    @ObservationIgnored private var rows: [String: (key: BotPoseKey, picture: BotPicture)] = [:]
    @ObservationIgnored private var decoding: Set<BotPoseKey> = []
    @ObservationIgnored private var watches: [NSObjectProtocol] = []

    private init() {
        let center = NotificationCenter.default
        watches = [
            center.addObserver(forName: UIApplication.didReceiveMemoryWarningNotification, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.memoryRanShort() }
            },
            center.addObserver(forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.inFrontAgain() }
            },
        ]
    }

    /// A character on screen draws `key`: decoded if it isn't yet. Each hold is let go once.
    func hold(_ key: BotPoseKey) {
        holds[key, default: 0] += 1
        if let picture = pictures[key] { remember(key, picture) }
        load(key)
    }

    /// What to draw for `key` until its picture is read again: how this character last stood in
    /// a row, in the same clothes. Nothing for a big one, which a row's picture would blur.
    func last(for key: BotPoseKey) -> (key: BotPoseKey, picture: BotPicture)? {
        guard !key.large, let last = rows[key.character], last.key.dressed == key.dressed else { return nil }
        return last
    }

    private func remember(_ key: BotPoseKey, _ picture: BotPicture) {
        // A smile is a moment, and the eyes aren't a character.
        guard !key.large, !key.pose.isEyes, key.pose != .happy else { return }
        rows[key.character] = (key, picture)
    }

    func release(_ key: BotPoseKey) {
        guard let n = holds[key] else { return }
        if n > 1 {
            holds[key] = n - 1
        } else {
            holds[key] = nil
            pictures[key] = nil
        }
    }

    func memoryRanShort() {
        eyesRest = true
        pictures = pictures.filter { !$0.key.pose.isEyes }
    }

    func inFrontAgain() {
        guard eyesRest else { return }
        eyesRest = false
        for key in holds.keys where key.pose.isEyes { load(key) }
    }

    private func load(_ key: BotPoseKey) {
        guard pictures[key] == nil, !decoding.contains(key), !(key.pose.isEyes && eyesRest) else { return }
        decoding.insert(key)
        Task {
            let picture = await Task.detached(priority: .userInitiated) { BotPoseStore.decode(key) }.value
            decoding.remove(key)
            // Still wanted: it may have left the screen while it was read.
            if let picture, holds[key] != nil, !(key.pose.isEyes && eyesRest) {
                pictures[key] = picture
                remember(key, picture)
            }
        }
    }

    /// Reads and decodes `key`'s file, at no more pixels than it's drawn with. Nil for a
    /// character this app has no picture of.
    nonisolated static func decode(_ key: BotPoseKey) -> BotPicture? {
        guard let url = Bundle.main.url(forResource: key.file, withExtension: "webp")
                ?? Bundle.main.url(forResource: key.file, withExtension: "webp", subdirectory: "Bots"),
              let source = CGImageSourceCreateWithURL(url as CFURL, [kCGImageSourceShouldCache: false] as CFDictionary) else { return nil }
        // Never larger than the file: a picture made bigger is only softer.
        let native = (CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any])?[kCGImagePropertyPixelWidth] as? Int
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceShouldCacheImmediately: true,
            kCGImageSourceThumbnailMaxPixelSize: min(key.pixels, native ?? key.pixels),
        ]
        guard let whole = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else { return nil }
        guard key.pose.isEyes else {
            return BotPicture(image: UIImage(cgImage: whole), rect: CGRect(x: 0, y: 0, width: 1, height: 1))
        }
        return eyes(of: whole)
    }

    /// The part of an eyes picture that isn't clear, as a picture of its own: a canvas that's
    /// nearly all clear would take as much memory as a whole character.
    private nonisolated static func eyes(of canvas: CGImage) -> BotPicture? {
        let (w, h) = (canvas.width, canvas.height)
        let info = CGImageAlphaInfo.premultipliedLast.rawValue
        guard w > 0, h > 0,
              let all = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0,
                                  space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: info) else { return nil }
        all.draw(canvas, in: CGRect(x: 0, y: 0, width: w, height: h))
        guard let data = all.data else { return nil }
        // The buffer's first row is the picture's top row.
        let bytes = data.bindMemory(to: UInt8.self, capacity: all.bytesPerRow * h)
        var (x0, y0, x1, y1) = (w, h, -1, -1)
        for y in 0..<h {
            let row = y * all.bytesPerRow
            for x in 0..<w where bytes[row + x * 4 + 3] != 0 {
                (x0, x1) = (min(x0, x), max(x1, x))
                (y0, y1) = (min(y0, y), max(y1, y))
            }
        }
        guard x1 >= x0, y1 >= y0 else { return nil }
        let (cw, ch) = (x1 - x0 + 1, y1 - y0 + 1)
        // Drawn again into a canvas of its own size: a crop would keep the whole one alive.
        guard let cut = CGContext(data: nil, width: cw, height: ch, bitsPerComponent: 8, bytesPerRow: 0,
                                  space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: info) else { return nil }
        cut.draw(canvas, in: CGRect(x: -x0, y: -(h - 1 - y1), width: w, height: h))
        guard let image = cut.makeImage() else { return nil }
        return BotPicture(image: UIImage(cgImage: image),
                          rect: CGRect(x: CGFloat(x0) / CGFloat(w), y: CGFloat(y0) / CGFloat(h),
                                       width: CGFloat(cw) / CGFloat(w), height: CGFloat(ch) / CGFloat(h)))
    }
}

// MARK: The eyes' pace

/// When a character at rest blinks and glances: the calm pace of the computer's Bots page
/// (`eyes` in crates/trek-app/src/bots/portrait.rs, as a row that stands together has it). In
/// each stretch of 6.4 s it blinks once, now and then twice, and in one stretch of four it
/// glances to a side and holds it. The times look random and are the same on every read, and
/// each character has its own, so neighbours don't blink together.
nonisolated enum BotEyes {
    static let beat = 0.4
    static let stretch = 16 * beat
    /// How long a blink keeps the eyes shut.
    static let shut = 0.13

    /// A character's own number, from its bot's id: the same on every launch.
    static func seed(_ id: String) -> UInt32 {
        id.utf8.reduce(2_166_136_261) { ($0 ^ UInt32($1)) &* 16_777_619 }
    }

    static func scramble(_ a: UInt32, _ b: UInt32) -> UInt32 {
        var h = (a &* 0x9e37_79b1) ^ (b &* 0x85eb_ca77) ^ 0x5bd1_e995
        h = (h ^ (h >> 15)) &* 0x2c1b_3c6d
        h = (h ^ (h >> 12)) &* 0x297a_2d39
        return h ^ (h >> 15)
    }

    /// The eyes at `t` seconds on the shared clock (`open`, or one of the eye pictures), and how
    /// long until they change.
    static func at(_ t: TimeInterval, seed: UInt32) -> (pose: BotPose, until: TimeInterval) {
        let slot = (max(t, 0) / stretch).rounded(.down)
        let into = max(t, 0) - slot * stretch
        let h = scramble(UInt32(truncatingIfNeeded: Int64(slot)), seed)
        func beats(_ bits: UInt32, _ n: UInt32) -> Double { Double(((h >> bits) & 0xff) % n) }
        let glance = (h >> 26) & 3 == 0
        // Somewhere inside its beat, so two of a row don't shut their eyes in the same frame.
        let within = Double(scramble(h, 5) & 0xff) / 256 * 0.9
        let blink = (beats(0, glance ? 7 : 15) + within) * beat
        var script: [(from: Double, to: Double, pose: BotPose)] = [(blink, blink + shut, .blink)]
        if (h >> 24) & 3 == 0 { script.append((blink + 0.29, blink + 0.29 + shut, .blink)) }
        if glance {
            let from = blink + (2 + beats(8, 2)) * beat
            script.append((from, from + (4 + beats(16, 3)) * beat, (h >> 28) & 1 == 0 ? .left : .right))
        }
        for step in script {
            if into < step.from { return (.open, step.from - into) }
            if into < step.to { return (step.pose, step.to - into) }
        }
        return (.open, stretch - into)
    }
}

// MARK: A big character's moves

/// How a big character breathes: a little taller and back, for as long as it stands there. The
/// numbers are the computer's (`act` in crates/trek-app/src/bots/portrait.rs): about 1%, slower
/// and deeper asleep, quicker at work.
nonisolated struct BotBreath: Equatable, Sendable {
    /// Its pace, in radians a second.
    var rate: Double
    /// How much taller it is at the top of a breath, as a share of its height.
    var depth: Double

    /// From breathed out to breathed in, in seconds.
    var half: TimeInterval { .pi / rate }

    static func of(_ pose: BotPose) -> BotBreath {
        switch pose {
        case .asleep: BotBreath(rate: 1.3, depth: 0.015)
        case .busy: BotBreath(rate: 3.6, depth: 0.012)
        default: BotBreath(rate: 1.9, depth: 0.012)
        }
    }
}

/// The wave of a character that has just come to need you: its paw is up in the picture, and it
/// leans from its feet to one side and the other, less each time, as on the computer.
nonisolated enum BotWave {
    static let seconds = 2.4
    /// Over the last of it, it comes back upright rather than stopping mid-lean.
    static let settles = 0.4

    /// How far the top of its head is to the side `at` seconds in, as a share of its height.
    static func lean(at: TimeInterval) -> Double {
        guard at > 0, at < seconds else { return 0 }
        return 0.052 * sin(at * 7) * exp(-0.6 * at) * min(1, (seconds - at) / settles)
    }

    /// The whole wave, a thirtieth of a second apart: it starts and ends upright.
    static var leans: [Double] { (0...72).map { lean(at: Double($0) / 30) } }
}

/// The one clock every character on screen shares. It sleeps until the next thing any of them
/// does (a blink starting or ending, a glance, a smile's end) and says so; with nobody watching
/// it doesn't run at all.
@MainActor @Observable
final class BotClock {
    static let shared = BotClock()

    /// The eyes of each character that watches, by its seed. Missing: open.
    private(set) var eyes: [UInt32: BotPose] = [:]
    /// Goes up as a moment someone asked to hear of (`wake`) passes.
    private(set) var passed = 0
    @ObservationIgnored private var watching: [UInt32: Int] = [:]
    @ObservationIgnored private var wakes: [TimeInterval] = []
    @ObservationIgnored private var run: Task<Void, Never>?
    /// Seconds on a clock that only goes forward (a test runs it by hand).
    @ObservationIgnored var now: () -> TimeInterval = { ProcessInfo.processInfo.systemUptime }

    /// A character at rest came into view: its eyes are kept from now.
    func watch(_ seed: UInt32) {
        watching[seed, default: 0] += 1
        restart()
    }

    func unwatch(_ seed: UInt32) {
        guard let n = watching[seed] else { return }
        if n > 1 {
            watching[seed] = n - 1
        } else {
            watching[seed] = nil
            if eyes[seed] != nil { eyes[seed] = nil }
        }
        restart()
    }

    /// `passed` goes up once `time` has come.
    func wake(at time: TimeInterval) {
        wakes.append(time)
        restart()
    }

    private func restart() {
        run?.cancel()
        run = nil
        guard !watching.isEmpty || !wakes.isEmpty else { return }
        run = Task { [weak self] in
            while !Task.isCancelled {
                guard let wait = self?.step() else { return }
                try? await Task.sleep(for: .seconds(wait))
            }
        }
    }

    /// Sets what stands now, and says how long until something changes: nil with nothing to wait for.
    func step() -> TimeInterval? {
        let t = now()
        var next = TimeInterval.infinity
        var eyes: [UInt32: BotPose] = [:]
        for seed in watching.keys {
            let (pose, until) = BotEyes.at(t, seed: seed)
            if pose != .open { eyes[seed] = pose }
            next = min(next, until)
        }
        if eyes != self.eyes { self.eyes = eyes }
        if wakes.contains(where: { $0 <= t }) {
            wakes.removeAll { $0 <= t }
            passed += 1
        }
        if let first = wakes.min() { next = min(next, first - t) }
        // Just past the moment, never just before it.
        return next.isFinite ? max(next, 0) + 0.002 : nil
    }
}
