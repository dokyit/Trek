import JavaScriptCore
import SwiftUI
import Testing
import UIKit
@testable import Trek

/// A finished `trek-viz` block always draws: the cases every reader shares
/// (crates/trek-core/fixtures/viz-broken.json), every slip that can be made in a good block
/// (script/site/test/viz-slips.mjs, the browser's own list), and blocks made to hurt.
nonisolated struct VizBrokenTests {
    private static let root = RepoFiles.root

    nonisolated struct Case: Sendable {
        var step: String
        var name: String
        var block: String
        var viz: Visualization
        var notes: [String]
        var whole: [String: String]
    }

    static func cases() throws -> [Case] {
        let url = root.appending(path: "crates/trek-core/fixtures/viz-broken.json")
        guard case .array(let all) = try JSONReader.parse(String(contentsOf: url, encoding: .utf8)) else { return [] }
        return try all.map { entry in
            guard case .object(let members) = entry.value else { throw VizError.invalid("not a case") }
            func value(_ key: String) -> JSONValue? { members.first { $0.key == key }?.value }
            func text(_ value: JSONValue?) -> String { if case .string(let s)? = value { s } else { "" } }
            func list(_ value: JSONValue?) -> [JSONValue] { if case .array(let a)? = value { a.map(\.value) } else { [] } }
            var whole: [String: String] = [:]
            for pair in list(value("whole")) { whole[text(list(pair)[0])] = text(list(pair)[1]) }
            return try Case(step: text(value("step")), name: text(value("name")), block: text(value("block")), viz: VizParse.salvaged(value("viz")!),
                            notes: list(value("notes")).map(text), whole: whole)
        }
    }

    @Test func brokenBlocksDrawTheSameAsOnTheMacAndInTheBrowser() throws {
        let cases = try Self.cases()
        #expect(cases.count > 80)
        for c in cases {
            let drawn = VizRead.read(c.block)
            #expect(drawn.viz.content == c.viz.content, "\(c.name)")
            #expect(drawn.viz.title == c.viz.title && drawn.viz.summary == c.viz.summary, "\(c.name)")
            #expect(drawn.notes == c.notes, "\(c.name)")
            #expect(drawn.whole == c.whole, "\(c.name)")
            #expect(VizRead.read(c.block + "\n").viz.content == c.viz.content, "\(c.name)")
        }
    }

    /// The closing line of a ```json fence inside the block ends that fence, not the answer's prose.
    @Test func aFenceInsideTheBlockTakesNothingWithIt() {
        let json = #"{"version":1,"title":"T","summary":"S","type":"bar","bars":[{"label":"a","value":1}]}"#
        let blocks = Markdown.parse("Before.\n\n```trek-viz\n```json\n\(json)\n```\n```\n\nAfter **it**.")
        #expect(blocks.count == 3)
        guard blocks.count == 3, case .viz = blocks[1], case .paragraph(let after) = blocks[2] else {
            Issue.record("\(blocks)")
            return
        }
        #expect(after == "After **it**.")
        #expect(Markdown.parse("```trek-html\n```html\n<p>a</p>\n```\n```\nAfter.")
            == [.code(lang: "trek-html", code: "<p>a</p>", closed: true), .paragraph("After.")])
    }

    /// Every slip in a good block of every type, one by one.
    static func eachSlip(_ body: (String) throws -> Void) throws {
        let context = try #require(JSContext())
        let module = try String(contentsOf: root.appending(path: "script/site/test/viz-slips.mjs"), encoding: .utf8)
        context.evaluateScript("const structuredClone = (v) => JSON.parse(JSON.stringify(v));\n" + module.replacingOccurrences(of: "\nexport ", with: "\n"))
        context.evaluateScript("function* every() { for (const [kind, body] of Object.entries(GOOD)) yield* slips(common(kind, body)); }\nconst all = every();")
        while let block = context.evaluateScript("all.next().value"), !block.isUndefined { try body(block.toString()) }
        #expect(context.exception == nil)
    }

    @Test func everySlipInAGoodBlockStillDraws() throws {
        var count = 0
        try Self.eachSlip { block in
            count += 1
            let drawn = VizRead.read(block)
            if case .plain(let text) = drawn.viz.content, text.isEmpty { #expect(!drawn.notes.isEmpty) }
        }
        #expect(count > 40_000)
    }

    /// Values down to the smallest there is, alone and beside large ones.
    static let sizes: [[Double]] = [
        [1e-300, 2e-300], [5e-324], [1e-323, 2e-323], [0, 0], [1e-300, 1e15], [1e300, 1e-300], [-5e-324, -2e-323],
        [-1e-300, 1e-300], [-2e-323, 1e-323], [-1e15, -1e-300], [100, 100.00000000000003],
    ]

    /// A block of each type that draws numbers, for each of `sizes`.
    static func sized() -> [(String, String)] {
        sizes.flatMap { values -> [(String, String)] in
            let list = "[" + values.map { "\($0)" }.joined(separator: ",") + "]"
            let named = { (key: String) in "[" + values.enumerated().map { "{\"label\":\"p\($0.offset)\",\"\(key)\":\($0.element)}" }.joined(separator: ",") + "]" }
            let names = "[" + values.indices.map { "\"x\($0)\"" }.joined(separator: ",") + "]"
            let events = "[" + values.map { "{\"label\":\"e\",\"start\":\(min($0, 0)),\"end\":\(max($0, 0))}" }.joined(separator: ",") + "]"
            let bodies = [
                "bar": "\"bars\":\(named("value"))",
                "line": "\"x_labels\":\(names),\"series\":[{\"label\":\"s\",\"values\":\(list)}]",
                "donut": "\"parts\":\(named("value"))",
                "treemap": "\"items\":\(named("weight"))",
                "heatmap": "\"x_labels\":\(names),\"y_labels\":[\"y\"],\"values\":[\(list)]",
                "stats": "\"tiles\":[{\"label\":\"t\",\"value\":\"1\",\"trend\":\(list)}]",
                "timeline": "\"events\":\(events)",
            ]
            return bodies.sorted { $0.key < $1.key }.map { type, body in
                ("\(type) of \(values)", "{\"version\":1,\"title\":\"T\",\"summary\":\"S\",\"type\":\"\(type)\",\(body)}")
            }
        }
    }

    @Test func anAxisHasWholeStepsWhateverTheNumbers() {
        for values in Self.sizes where values.allSatisfy({ abs($0) <= 1e15 }) {
            for target in [1, 3, 4, 6] {
                let (lo, hi) = (values.min()!, values.max()!)
                let scale = VizScale.nice(lo, hi, target: target)
                #expect(scale.step > 0 && scale.hi > scale.lo, "\(values): \(scale)")
                #expect((2...12).contains(scale.ticks.count) && scale.ticks.allSatisfy(\.isFinite), "\(values): \(scale.ticks)")
                #expect(values.allSatisfy { (-1e-9...1 + 1e-9).contains(scale.frac($0)) }, "\(values): \(values.map(scale.frac))")
            }
        }
        // Small ones still stand apart.
        let small = VizScale.nice(0, 2e-200, target: 3)
        #expect(small.frac(2e-200) > 0.6 && abs(small.frac(1e-200) * 2 - small.frac(2e-200)) < 1e-9)
    }

    @Test func blocksMadeToHurtAreReadSoonToo() {
        let deep = String(repeating: "[", count: 100_000)
        let wide = "[" + String(repeating: "{\"label\":\"a\",\"value\":1},", count: 40_000) + "]"
        let hostile: [(String, String)] = [
            ("deep lists", deep),
            ("deep objects", String(repeating: "{\"a\":", count: 60_000)),
            ("a deep title", "{\"title\":\(deep)"),
            ("very many bars", "{\"type\":\"bar\",\"bars\":\(wide)}"),
            ("one long string", "{\"title\":\"" + String(repeating: "x", count: 2_000_000) + "\"}"),
            ("quotes", String(repeating: "\"", count: 200_000)),
            ("backslashes", "{\"title\":\"" + String(repeating: "\\", count: 200_000)),
            ("braces and fences", String(repeating: "```json\n{", count: 30_000)),
            ("every key twice", "{" + String(repeating: "type:'bar',", count: 30_000)),
            ("nothing", ""),
            ("null bytes", String(repeating: "\0", count: 5000)),
        ]
        for (name, block) in hostile {
            let start = ContinuousClock.now
            let drawn = VizRead.read(block)
            let took = ContinuousClock.now - start
            print("viz hostile: \(name) \(took)")
            #expect(took < .seconds(3), "\(name)")
            #expect(drawn.viz.content.name != "", "\(name)")
        }
    }
}

/// The cards themselves, laid out and drawn in a window.
@MainActor
struct VizDrawingTests {
    private static func card(_ drawn: VizDrawn, width: CGFloat, scheme: ColorScheme = .light) -> UIHostingController<some View> {
        VizEntrance.play(drawn.viz.ident)
        let view = VizCard(drawn: drawn, drawing: false).padding(16).frame(width: width).background(Trek.background).environment(\.colorScheme, scheme)
        let host = UIHostingController(rootView: view)
        host.safeAreaRegions = []
        host.overrideUserInterfaceStyle = scheme == .dark ? .dark : .light
        return host
    }

    /// `host`'s size once what it measures of itself has settled.
    private static func settle(_ host: UIViewController, in window: UIWindow, width: CGFloat) async -> CGSize {
        window.rootViewController = host
        window.layoutIfNeeded()
        var size = CGSize.zero
        for _ in 0..<3 {
            try? await Task.sleep(for: .milliseconds(4))
            size = host.view.sizeThatFits(CGSize(width: width, height: .greatestFiniteMagnitude))
            window.frame.size = CGSize(width: width, height: min(size.height, 6000))
            window.layoutIfNeeded()
        }
        return size
    }

    /// What to draw, the shared cases first. Read off the main thread: other suites time things on
    /// it while this one runs.
    @concurrent private nonisolated static func drawings(every: Int) async throws -> (all: [(String, VizDrawn)], shared: Int) {
        var all: [(String, VizDrawn)] = try VizBrokenTests.cases().map { ($0.name, VizRead.read($0.block)) }
        let shared = all.count
        var count = 0
        var seen: Set<String> = []
        try VizBrokenTests.eachSlip { block in
            count += 1
            guard count % every == 0 else { return }
            let drawn = VizRead.read(block)
            if seen.insert("\(drawn.viz.json.pretty())\(drawn.notes)").inserted { all.append(("slip \(count)", drawn)) }
        }
        return (all, shared)
    }

    @Test func numbersOfEverySizeDraw() async throws {
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 393, height: 800))
        window.isHidden = false
        for (name, block) in VizBrokenTests.sized() {
            let size = await Self.settle(Self.card(VizRead.read(block), width: 343), in: window, width: 343)
            #expect(size.height > 60 && size.height < 5000 && size.width <= 343.5, "\(name): \(size)")
        }
    }

    /// The shared cases and a spread of the slips (`TEST_RUNNER_TREK_VIZ_EVERY=101` for more), at a
    /// phone's width and an iPad's. With `TEST_RUNNER_TREK_VIZ_SHOTS=<dir>` the shared cases are
    /// kept as pictures.
    @Test(.timeLimit(.minutes(10))) func everyBrokenBlockDrawsACardThatFits() async throws {
        let environment = ProcessInfo.processInfo.environment
        let every = environment["TREK_VIZ_EVERY"].flatMap { Int($0) } ?? 2003
        let (drawings, shared) = try await Self.drawings(every: every)
        let dir = environment["TREK_VIZ_SHOTS"].map { URL(filePath: $0) }
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 393, height: 800))
        window.isHidden = false
        for (i, (name, drawn)) in drawings.enumerated() {
            for width: CGFloat in [343, 760] {
                // Room between drawings for what else the main thread is asked to do.
                try await Task.sleep(for: .milliseconds(40))
                let size = await Self.settle(Self.card(drawn, width: width), in: window, width: width)
                #expect(size.height > 60 && size.height < 5000, "\(name) at \(width): \(size.height) tall")
                #expect(size.width <= width + 0.5, "\(name) at \(width): \(size.width) wide")
            }
            guard let dir, i < shared else { continue }
            for scheme in [ColorScheme.light, .dark] {
                let host = Self.card(drawn, width: 393, scheme: scheme)
                let size = await Self.settle(host, in: window, width: 393)
                let image = UIGraphicsImageRenderer(size: size).image { _ in host.view.drawHierarchy(in: CGRect(origin: .zero, size: size), afterScreenUpdates: true) }
                let file = name.replacingOccurrences(of: "/", with: "-")
                try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
                try image.pngData()?.write(to: dir.appending(path: "\(file) \(scheme == .dark ? "dark" : "light").png"))
            }
        }
    }
}
