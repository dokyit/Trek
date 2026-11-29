import SwiftUI
import Testing
import UIKit
@testable import Trek

/// SwiftUI resolves a dynamic colour on its render thread (`com.apple.SwiftUI.AsyncRenderer`)
/// while something animates: a chip drawn by `ChipRenderer` as a long transcript is flung past.
/// A provider closure isolated to the main actor (the target's default) traps there in
/// `dispatch_assert_queue`, as the phone did on 29 Nov scrolling up through a turn's 150 files
/// into answers with file chips. Every dynamic colour the app makes is resolved here off the main
/// thread, in both schemes: a regression crashes this test.
struct RenderThreadColorTests {
    /// The app's dynamic colours, built on the main actor as a view's body builds them.
    @MainActor private static func colors() -> [(String, Color)] {
        var out: [(String, Color)] = [
            ("Color(light:dark:)", Color(light: 0xFFFFFF, dark: 0x000000)),
            ("Color.hsl", Color.hsl(0.3, 0.5, light: 0.4, dark: 0.7)),
            ("Color.card", Color.card(0x111111, 0.1, 0xEEEEEE, 0.2)),
            ("LookColors.Pair", LookColors.Pair(light: 0x123456, dark: 0x654321).color),
            ("Trek.foreground", Trek.foreground),
            ("Trek.link", Trek.link),
        ]
        // Every chip a file can get: each type's colour, a folder in the project's hue, plain.
        let paths = ["main.rs", "a.ts", "b.js", "c.py", "d.go", "Theme.swift", "e.kt", "F.java", "g.rb", "README.md",
                     "package.json", "Cargo.toml", "ci.yml", "index.html", "git.css", "run.sh", "q.sql", "icon.svg",
                     "Makefile", "Cargo.lock", "notes.txt", "crates/trek-app/src/"]
        for path in paths {
            for tint in [FileTint.of(path), FileTint.of(path, projectHue: 200)] {
                out += [("\(path) fill", tint.fill), ("\(path) edge", tint.edge), ("\(path) ink", tint.ink)]
            }
        }
        return out
    }

    @Test func dynamicColorsResolveOffTheMainThread() async {
        let colors = Self.colors()
        let resolved = await Task.detached(priority: .userInitiated) { () -> Int in
            precondition(!Thread.isMainThread)
            var n = 0
            for (_, color) in colors {
                for scheme in [ColorScheme.light, .dark] {
                    var env = EnvironmentValues()
                    env.colorScheme = scheme
                    _ = color.resolve(in: env)
                    n += 1
                }
            }
            return n
        }.value
        #expect(resolved == colors.count * 2)
    }

    /// Every dynamic colour goes through `Color.dynamic`, whose provider is `@Sendable` and so
    /// never main-actor isolated: a `UIColor { … }` written anywhere else, in the target's default
    /// isolation, would trap on the render thread again (as `FileTint`'s did).
    @Test func dynamicColorsAreMadeInOnePlace() throws {
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
        var found: [String] = []
        for dir in ["Trek", "TrekActivity", "TrekShared"] {
            guard let files = FileManager.default.enumerator(at: root.appending(path: dir), includingPropertiesForKeys: nil) else { continue }
            for case let url as URL in files where url.pathExtension == "swift" {
                let lines = try String(contentsOf: url, encoding: .utf8).split(separator: "\n", omittingEmptySubsequences: false)
                for (i, line) in lines.enumerated() {
                    let code = line.trimmingCharacters(in: .whitespaces)
                    if code.hasPrefix("//") || code.contains("extension UIColor") { continue }
                    guard code.contains("UIColor {") || code.contains("UIColor(dynamicProvider") else { continue }
                    found.append("\(dir)/\(url.lastPathComponent):\(i + 1)")
                }
            }
        }
        #expect(found.count == 1 && found.first?.hasPrefix("Trek/Theme.swift") == true, "dynamic UIColors outside Color.dynamic: \(found)")
    }

    /// The crash's own path: UIKit asking the chip's `UIColor` provider for its colour in a trait
    /// collection (`-[UIDynamicProviderColor _resolvedColorWithTraitCollection:]`), off the main
    /// thread, while filling.
    @Test func fileChipFillsOffTheMainThread() async {
        let tint = FileTint.of("ios/Trek/Views/Thread/DiffSheet.swift")
        let ok = await Task.detached { () -> Bool in
            let format = UIGraphicsImageRendererFormat()
            format.scale = 1
            let trait = UITraitCollection(userInterfaceStyle: .dark)
            let image = UIGraphicsImageRenderer(size: CGSize(width: 8, height: 8), format: format).image { ctx in
                for c in [tint.fill, tint.edge, tint.ink] {
                    UIColor(c).resolvedColor(with: trait).setFill()
                    ctx.fill(CGRect(x: 0, y: 0, width: 8, height: 8))
                }
            }
            return image.size.width == 8
        }.value
        #expect(ok)
    }
}
