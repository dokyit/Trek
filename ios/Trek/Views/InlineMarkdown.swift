import Synchronization
import SwiftUI
import UIKit

/// Inline Markdown (bold, italics, links, `code`) as one `Text`, with code spans in chips: a file or
/// folder in a chip of its type's colour with its badge, as the Mac shows paths in answers; other
/// code in a quiet neutral chip. The chips are drawn by `ChipRenderer` behind the runs that carry
/// a `ChipAttribute`, so they wrap and select with the text around them.
struct RichText: View {
    var markdown: String
    var size: CGFloat = 16
    var weight: Font.Weight = .regular
    var style: Font.TextStyle = .body
    /// Chip path-like words in plain text too ("Reading store.rs"), for activity lines.
    var autoPaths = false
    @Environment(\.colorScheme) private var scheme
    @Environment(\.projectHue) private var projectHue
    @Environment(\.dynamicTypeSize) private var dynamicType
    @Environment(\.trekConversation) private var conversation

    var body: some View {
        let s = size * TextScale.factor(dynamicType, style: style)
        Inline.cachedText(markdown, size: s, weight: weight, dark: scheme == .dark, projectHue: projectHue, autoPaths: autoPaths)
            .font(.text(size: s, weight: weight, conversation: conversation))
            .textRenderer(ChipRenderer())
            // Links in the accent, a shade darker on Paper (the Mac's `link`).
            .tint(Trek.link)
    }
}

/// Marks the runs of a chip: its wash and rim.
nonisolated struct ChipAttribute: TextAttribute {
    var fill: Color
    var edge: Color
}

/// Draws a rounded chip behind each stretch of runs that carries a `ChipAttribute` (one per line
/// a chip wraps onto), then the text. Nonisolated: SwiftUI draws it on its render thread, and the
/// chips' colours resolve there too (`Color.dynamic`).
nonisolated struct ChipRenderer: TextRenderer {
    func draw(layout: Text.Layout, in ctx: inout GraphicsContext) {
        for line in layout {
            var current: (chip: ChipAttribute, rect: CGRect)?
            func flush(_ ctx: inout GraphicsContext) {
                guard let c = current else { return }
                let h = c.rect.height
                let r = c.rect.insetBy(dx: -max(3, h * 0.18), dy: -1)
                let shape = RoundedRectangle(cornerRadius: min(6, h * 0.32), style: .continuous).path(in: r)
                ctx.fill(shape, with: .color(c.chip.fill))
                ctx.stroke(shape, with: .color(c.chip.edge), lineWidth: 0.75)
                current = nil
            }
            for run in line {
                if let chip = run[ChipAttribute.self] {
                    let rect = run.typographicBounds.rect
                    if let c = current, c.chip == chip {
                        current = (chip, c.rect.union(rect))
                    } else {
                        flush(&ctx)
                        current = (chip, rect)
                    }
                } else {
                    flush(&ctx)
                }
            }
            flush(&ctx)
            for run in line { ctx.draw(run) }
        }
    }
}

enum Inline {
    /// A chip's padding from its neighbours: a thin space on each side, outside the chip.
    nonisolated static let pad = "\u{2009}"

    private nonisolated struct Key: Hashable {
        var markdown: String
        var size: CGFloat
        var weight: Font.Weight
        var dark: Bool
        var projectHue: Int?
        var autoPaths: Bool
        /// The look it was built in: its chips take the look's colours.
        var look: Int
    }

    /// Lines of text kept, built and parsed: 6 MiB each by what they're reckoned to cost, eight
    /// times their Markdown and a few hundred bytes (a `Text` is a tree of its pieces, an
    /// `AttributedString` its runs and their attributes; neither says what it weighs, so this is
    /// an estimate). A line is a paragraph, some 200 bytes: about 3,000 of them, the threads read
    /// lately. They were 4,000 and 6,000 lines of any length, all dropped at once past that.
    /// A line streaming in replaces its shorter self.
    nonisolated static let cacheBudget = 6 << 20
    /// One line's most to be kept: 32 KB of Markdown. A longer one is built each time.
    nonisolated static let cacheEntryCap = 256 << 10

    /// What a line of `markdown` costs to keep.
    nonisolated static func cost(_ markdown: String) -> Int { markdown.utf8.count * 8 + 256 }

    @MainActor private static var texts = ByteLRU<Key, Text>(budget: cacheBudget, entryCap: cacheEntryCap) { new, old in
        new.size == old.size && new.weight == old.weight && new.dark == old.dark && new.projectHue == old.projectHue
            && new.autoPaths == old.autoPaths && new.markdown.extends(old.markdown)
    }
    private nonisolated static let attributed = Mutex(ByteLRU<String, AttributedString>(budget: cacheBudget, entryCap: cacheEntryCap) { new, old in
        new.extends(old)
    })

    /// `text(…)`, built once per Markdown, size and look: a transcript redrawn (scrolled back
    /// to, or around a row that changed) doesn't parse and assemble its text again.
    @MainActor static func cachedText(_ markdown: String, size: CGFloat, weight: Font.Weight = .regular, dark: Bool,
                                      projectHue: Int? = nil, autoPaths: Bool = false) -> Text {
        let key = Key(markdown: markdown, size: size, weight: weight, dark: dark, projectHue: projectHue, autoPaths: autoPaths,
                      look: LookStore.shared.generation)
        if let hit = texts.value(for: key) { return hit }
        let t = text(markdown, size: size, weight: weight, dark: dark, projectHue: projectHue, autoPaths: autoPaths)
        texts.insert(t, for: key, cost: cost(markdown))
        return t
    }

    /// Inline Markdown parsed, once (safe off the main thread, to parse ahead).
    nonisolated static func parsed(_ markdown: String) -> AttributedString {
        if let hit = attributed.withLock({ $0.value(for: markdown) }) { return hit }
        let a = (try? AttributedString(markdown: LenientLinks.normalize(markdown, .percent),
                                       options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace)))
            ?? AttributedString(markdown)
        attributed.withLock { _ = $0.insert(a, for: markdown, cost: cost(markdown)) }
        return a
    }

    /// Whether `markdown`'s parse is kept (for tests).
    nonisolated static func isParsedCached(_ markdown: String) -> Bool { attributed.withLock { $0.contains(markdown) } }

    static func text(_ markdown: String, size: CGFloat, weight: Font.Weight = .regular, dark: Bool,
                     projectHue: Int? = nil, autoPaths: Bool = false) -> Text {
        let attributed = parsed(markdown)
        // Text between chips goes in as one attributed string, and the pieces are joined as a
        // balanced tree: each `Text("\(a)\(b)")` is a level SwiftUI resolves recursively, and a
        // long line joined one piece at a time (every word of an error, with `autoPaths`)
        // overflowed the main thread's stack.
        var parts: [Text] = []
        var plain = AttributedString()
        func flushPlain() {
            guard !plain.characters.isEmpty else { return }
            parts.append(Text(plain))
            plain = AttributedString()
        }
        func append(_ chip: Text) {
            flushPlain()
            parts.append(chip)
        }
        for run in attributed.runs {
            let slice = attributed[run.range]
            let string = String(slice.characters)
            if run.inlinePresentationIntent?.contains(.code) == true {
                append(chip(string, size: size, dark: dark, projectHue: projectHue))
            } else if autoPaths {
                for (word, isPath) in words(string) {
                    if isPath { append(chip(word, size: size, dark: dark, projectHue: projectHue)) } else { plain += AttributedString(word) }
                }
            } else {
                plain += AttributedString(slice)
            }
        }
        flushPlain()
        return joined(parts[...])
    }

    /// `parts` as one `Text`, nested about log₂(n) deep rather than n.
    static func joined(_ parts: ArraySlice<Text>) -> Text {
        switch parts.count {
        case 0: return Text(verbatim: "")
        case 1: return parts[parts.startIndex]
        default:
            let mid = parts.startIndex + parts.count / 2
            return Text("\(joined(parts[..<mid]))\(joined(parts[mid...]))")
        }
    }

    nonisolated private static func unbroken(_ code: String) -> String {
        code.replacingOccurrences(of: "/", with: "/\u{2060}").replacingOccurrences(of: "-", with: "\u{2060}-\u{2060}")
    }

    /// What `chip(code)` sets, character by character, with what each is in the words: nothing, for
    /// its padding, its badge and the joiners in a path.
    nonisolated static func drawnChip(_ code: String) -> [DrawnWords.Mark] {
        let path = FileType.looksLikePath(code)
        let furniture = { (s: String) in s.unicodeScalars.map { DrawnWords.Mark(drawn: $0, words: "") } }
        return furniture(path ? pad + "\u{FFFC}\u{202F}" : pad) + DrawnWords.joined(path ? unbroken(code) : code, as: code) + furniture(pad)
    }

    /// `code`, or a file or folder in its type's chip.
    static func chip(_ code: String, size: CGFloat, dark: Bool, projectHue: Int?) -> Text {
        let mono = Font.code(size: size * 0.86, weight: .medium)
        guard FileType.looksLikePath(code) else {
            let n = FileTint.neutral
            let body = Text(verbatim: code).font(mono).foregroundStyle(Trek.foreground.opacity(0.92))
            return Text("\(pad)\(body.customAttribute(ChipAttribute(fill: n.fill, edge: n.edge)))\(pad)")
        }
        let tint = FileTint.of(code, projectHue: projectHue)
        let attr = ChipAttribute(fill: tint.fill, edge: tint.edge)
        let badgeSize = (size * 0.84).rounded()
        let badge = Text(Image(uiImage: BadgeImage.make(code, size: badgeSize, dark: dark)))
            .baselineOffset(-badgeSize * 0.14)
        // A narrow no-break space: the badge never wraps away from the name.
        let gap = Text(verbatim: "\u{202F}").font(mono)
        // Word joiners after slashes and hyphens: a path breaks only where it must, not at every `/`.
        let unbroken = unbroken(code)
        let name = Text(verbatim: unbroken).font(mono).foregroundStyle(tint.ink)
        return Text("\(pad)\(badge.customAttribute(attr))\(gap.customAttribute(attr))\(name.customAttribute(attr))\(pad)")
    }

    /// Plain text split into words and the spaces between, with path-like words marked (trailing
    /// punctuation stays outside the chip).
    static func words(_ s: String) -> [(String, Bool)] {
        var out: [(String, Bool)] = []
        var word = ""
        func flush() {
            guard !word.isEmpty else { return }
            var core = word
            var tail = ""
            while let last = core.last, ",.:;)!?".contains(last) {
                tail.insert(last, at: tail.startIndex)
                core.removeLast()
            }
            if FileType.looksLikePath(core) {
                out.append((core, true))
                if !tail.isEmpty { out.append((tail, false)) }
            } else {
                out.append((word, false))
            }
            word = ""
        }
        for ch in s {
            if ch.isWhitespace {
                flush()
                out.append((String(ch), false))
            } else {
                word.append(ch)
            }
        }
        flush()
        return out
    }
}

/// A file's icon as an image, to sit inline in text (`Text(Image)`). Cached per icon, size and
/// theme.
enum BadgeImage {
    @MainActor private static var cache: [String: UIImage] = [:]

    @MainActor static func make(_ path: String, size: CGFloat, dark: Bool) -> UIImage {
        let name = FileIcons.any(path)
        let key = "\(name)-\(size)-\(dark)"
        if let hit = cache[key] { return hit }
        let traits = UITraitCollection(userInterfaceStyle: dark ? .dark : .light)
        let icon = UIImage(named: name, in: nil, compatibleWith: traits)
        let image = UIGraphicsImageRenderer(size: CGSize(width: size, height: size)).image { _ in
            icon?.draw(in: CGRect(x: 0, y: 0, width: size, height: size))
        }
        cache[key] = image
        return image
    }
}
