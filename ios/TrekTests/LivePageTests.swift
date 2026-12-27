import SwiftUI
import Testing
import UIKit
import WebKit
@testable import Trek

private nonisolated func fixture(_ name: String) throws -> JSONValue {
    try JSONReader.parse(String(contentsOf: RepoFiles.root.appending(path: "crates/trek-core/fixtures/\(name).json"), encoding: .utf8))
}

private extension JSONValue {
    nonisolated subscript(_ key: String) -> JSONValue? {
        if case .object(let members) = self { members.first { $0.key == key }?.value } else { nil }
    }
    nonisolated var list: [JSONValue] { if case .array(let items) = self { items.map(\.value) } else { [] } }
    nonisolated var text: String? { if case .string(let s) = self { s } else { nil } }
    nonisolated var flag: Bool? { if case .bool(let b) = self { b } else { nil } }
    nonisolated var texts: [String] { list.compactMap(\.text) }
}

/// What a page may load, by the cases the Mac's own rules are tested with
/// (`artifact::net` in trek-core reads the same `fixtures/page-net.json`).
@MainActor
struct LivePageNetTests {
    @Test func theRulesAreTheMacs() throws {
        let cases = try fixture("page-net")
        func pairs(_ name: String) -> [(JSONValue, JSONValue)] { (cases[name]?.list ?? []).map { ($0.list[0], $0.list[1]) } }
        #expect(pairs("askable").count > 20)
        for (host, want) in pairs("askable") { #expect(LivePageNet.askable(host.text!) == want.text, "\(host)") }
        for (url, want) in pairs("host_of") { #expect(LivePageNet.host(of: url.text!) == want.text, "\(url)") }
        for (ip, want) in pairs("local") { #expect(LivePageNet.isLocal(Self.bytes(ip.text!)) == want.flag, "\(ip)") }
        for (hosts, want) in pairs("clean") { #expect(LivePageNet.clean(hosts.texts) == want.texts) }
        for (hosts, want) in pairs("list") { #expect(LivePageNet.list(hosts.texts) == want.text) }
        for (host, want) in pairs("leaks") { #expect(LivePageNet.leaks(host.text!) == want.flag) }
    }

    private static func bytes(_ ip: String) -> [UInt8] {
        var v4 = in_addr(), v6 = in6_addr()
        if inet_pton(AF_INET, ip, &v4) == 1 { return withUnsafeBytes(of: v4) { Array($0) } }
        return inet_pton(AF_INET6, ip, &v6) == 1 ? withUnsafeBytes(of: v6) { Array($0) } : []
    }

    @Test func aCardAsksAndHearsTheAnswerAsTheMacsDoes() throws {
        var asks = LivePageAsks()
        let steps = try fixture("page-net")["asks"]?.list ?? []
        #expect(steps.count > 8)
        for step in steps {
            if let url = step["stop"]?.text {
                #expect(asks.stopped(url, allowed: ["allowed.com"]) == step["new"]?.flag, "\(url)")
            } else if let allow = step["answer"]?.flag {
                #expect(asks.answer(allow, step["hosts"]!.texts) == step["allowed"]!.texts)
            } else if let refused = step["refuse"]?.texts {
                asks.refuse(refused)
            } else {
                asks.settle(step["settle"]!.texts)
            }
            #expect(asks.shown == step["shown"]!.texts, "\(step)")
        }
    }

    @Test func thePolicyNamesWhatWasAllowedAndNothingElse() throws {
        #expect(LivePageNet.csp([]) == LivePage.csp)
        #expect(LivePageNet.csp(["localhost", "10.0.0.1", "a;b.com", "x.com; script-src *"]) == LivePage.csp)
        let csp = LivePageNet.csp(try fixture("page-net")["csp"]!.texts)
        let added = " https://api.example.com https://cdn.jsdelivr.net"
        let open = LivePage.csp.split(separator: ";"), now = csp.split(separator: ";")
        #expect(open.count == now.count)
        for (was, directive) in zip(open, now) {
            #expect(String(directive) == (was.contains("https://") ? was + added : was))
        }
    }

    @Test func thePageIsMadeWithItsPolicy() {
        let page = LivePage.document("<p>x</p>", theme: LivePageTheme(dark: true, fontSize: 15), hosts: ["cdn.jsdelivr.net"])
        #expect(page.contains(LivePageNet.csp(["cdn.jsdelivr.net"])))
        #expect(!LivePage.document("<p>x</p>", theme: LivePageTheme(dark: true, fontSize: 15)).contains("jsdelivr"))
    }

    @Test func aPageTooBigSaysSo() {
        #expect(LivePage.tooBig(String(repeating: "a", count: LivePage.maxBytes)) == nil)
        #expect(LivePage.tooBig(String(repeating: "a", count: LivePage.maxBytes + 1)) == "This page is too big to run here (2.1 MB; Trek runs pages up to 2 MB).")
    }
}

/// The user's answers about a page's sites: nothing is allowed until they say, and only what
/// they were asked about.
@MainActor
struct LivePageSitesTests {
    private func defaults() -> UserDefaults {
        let name = "LivePageSitesTests-\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: name)!
        defaults.removePersistentDomain(forName: name)
        return defaults
    }

    private func rest() async throws { try await Task.sleep(for: LivePageSites.settle + .milliseconds(60)) }

    @Test func nothingIsAllowedUntilTheUserSaysAndOnceIsForThatPage() async throws {
        let kept = defaults()
        let sites = LivePageSites(defaults: kept) { _ in [[93, 184, 215, 14]] }
        #expect(sites.allowed(1).isEmpty && sites.asking(1).isEmpty)
        sites.stopped(1, "https://cdn.jsdelivr.net/npm/d3@7")
        #expect(sites.asking(1) == ["cdn.jsdelivr.net"])
        #expect(sites.allowed(1).isEmpty, "asking allows nothing")
        // A tap as the question appears may be meant for something else.
        await sites.answer(1, .once, ["cdn.jsdelivr.net"])
        #expect(sites.allowed(1).isEmpty && sites.asking(1) == ["cdn.jsdelivr.net"])
        try await rest()
        await sites.answer(1, .once, ["cdn.jsdelivr.net", "never-asked.com"])
        #expect(sites.allowed(1) == ["cdn.jsdelivr.net"])
        #expect(sites.allowed(2).isEmpty, "for that page alone")
        #expect(sites.asking(1).isEmpty)
        #expect(LivePageSites(defaults: kept).allowed(1).isEmpty, "not kept")
    }

    @Test func noMeansNotAskedAgain() async throws {
        let sites = LivePageSites(defaults: defaults()) { _ in [] }
        sites.stopped(1, "https://tracker.example.org/p.gif")
        try await rest()
        await sites.answer(1, .no, sites.asking(1))
        sites.stopped(1, "https://tracker.example.org/q.gif")
        #expect(sites.asking(1).isEmpty && sites.allowed(1).isEmpty)
    }

    @Test func alwaysIsKeptAndTakenBack() async throws {
        let kept = defaults()
        let sites = LivePageSites(defaults: kept) { _ in [[8, 8, 8, 8]] }
        sites.stopped(1, "https://api.github.com/repos")
        try await rest()
        await sites.answer(1, .always, ["api.github.com"])
        #expect(sites.allowed(1) == ["api.github.com"] && sites.allowed(2) == ["api.github.com"])
        let again = LivePageSites(defaults: kept)
        #expect(again.always == ["api.github.com"])
        again.forget("api.github.com")
        #expect(again.allowed(1).isEmpty && LivePageSites(defaults: kept).always.isEmpty)
        // What's kept is read by the same rules as what's asked.
        kept.set(["localhost", "10.0.0.1", "ok.com"], forKey: LivePageSites.key)
        #expect(LivePageSites(defaults: kept).always == ["ok.com"])
    }

    @Test func aSiteThatLeadsHomeIsRefusedWhateverTheAnswer() async throws {
        let sites = LivePageSites(defaults: defaults()) { $0 == "rebind.com" ? [[93, 184, 215, 14], [192, 168, 1, 1]] : [[8, 8, 8, 8]] }
        sites.stopped(1, "https://rebind.com/x")
        sites.stopped(1, "https://fine.com/x")
        try await rest()
        let local = await sites.answer(1, .always, ["rebind.com", "fine.com"])
        #expect(local == ["rebind.com"])
        #expect(sites.allowed(1) == ["fine.com"] && sites.always == ["fine.com"])
        sites.stopped(1, "https://rebind.com/y")
        #expect(sites.asking(1).isEmpty)
    }
}

/// A page never stays blank without a word: pages run in the app's own web view, and what its
/// card says of each.
@MainActor @Suite(.serialized)
struct LivePageHealthTests {
    @Observable final class Seen {
        var health = LivePageHealth()
        var lines: [String] = []
        var blocked: [String] = []
        var round = 0
        var loads = 0
    }

    struct Page: View {
        var html: String
        var seen: Seen

        var body: some View {
            LivePageView(html: html, theme: LivePageTheme(dark: false, fontSize: 15), round: seen.round, onHeight: { _ in },
                         onHealth: { health in
                             if health == LivePageHealth() { seen.loads += 1 }
                             seen.health = health
                             if let line = health.line, seen.lines.last != line { seen.lines.append(line) }
                         }, onBlocked: { seen.blocked.append($0) })
        }
    }

    /// The app's scene, which a simulator still busy starting gives it late.
    private static func scene() async throws -> UIWindowScene {
        for _ in 0 ..< 300 {
            if let scene = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }).first { return scene }
            try await Task.sleep(for: .milliseconds(100))
        }
        return try #require(nil)
    }

    /// Runs `html` until `until`, or for `limit` seconds.
    private func run(_ html: String, _ seen: Seen = Seen(), limit: Double = 90, until: (Seen) -> Bool) async throws -> Seen {
        let scene = try await Self.scene()
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(x: 0, y: 0, width: 360, height: 420)
        window.rootViewController = UIHostingController(rootView: Page(html: html, seen: seen))
        window.isHidden = false
        defer {
            window.rootViewController = nil
            window.isHidden = true
        }
        let end = ContinuousClock.now + .seconds(limit)
        while !until(seen), .now < end { try await Task.sleep(for: .milliseconds(50)) }
        return seen
    }

    @Test func aPageThatsFineHasNoLine() async throws {
        let seen = try await run("<h1>Hello</h1>") { $0.health.state == .shown }
        // On a busy Mac a page's process may take its time to start; that's never a failure.
        let waiting: Set = ["Still loading…", "This page isn’t answering yet.", "Nothing has shown on this page yet."]
        #expect(seen.health.state == .shown && seen.health.line == nil && seen.health.details.isEmpty)
        #expect(waiting.isSuperset(of: seen.lines), "\(seen.lines)")
        // One that takes its time isn't called broken.
        let late = try await run("<div id=a></div><script>setTimeout(() => { a.textContent = 'Here' }, 2000)</script>") { $0.health.state == .shown }
        #expect(late.health.state == .shown && late.health.line == nil && waiting.isSuperset(of: late.lines), "\(late.lines)")
    }

    @Test func aScriptThatThrowsIsSaidAndItsErrorIsInTheDetails() async throws {
        let blank = try await run("<div id=root></div><script>document.getElementById('chart').textContent = 'x'</script>") { !$0.health.troubles.isEmpty }
        #expect(blank.health.line == "This page ran into a problem before it could show anything.")
        #expect(blank.health.troubles.count == 1 && blank.health.details.isEmpty, "WebKit doesn't say what the error was")
        let part = try await run("<h1>Sales</h1><script>throw new Error('boom')</script>") { $0.health.state == .shown && !$0.health.troubles.isEmpty }
        #expect(part.health.line == "Part of this page didn’t run.")
        // Nor, here, that a promise was refused: with nothing to see, the card still has a word.
        let late = try await run("<div></div><script>Promise.reject(new Error('boom'))</script>") { $0.health.state == .blank }
        #expect(late.health.line != nil)
    }

    @Test func aLibraryThatDoesntComeIsSaid() async throws {
        let url = "https://cdnjs.cloudflare.com/ajax/libs/no-such-library/0.0.0/none.min.js"
        let seen = try await run("<canvas id=c hidden></canvas><script src=\"\(url)\"></script><script>new None()</script>") { $0.health.troubles.count >= 2 }
        #expect(seen.health.line == "This page couldn’t load what it needs.")
        #expect(seen.health.details.contains("Didn’t load: \(url)"), "\(seen.health.details)")
    }

    @Test func anEmptyPageIsSaidToBe() async throws {
        let seen = try await run("<div></div><style>p{color:red}</style>") { $0.health.state == .blank }
        #expect(seen.health.line == "Nothing has shown on this page yet.")
        // "Run again" starts it over.
        seen.round += 1
        let again = try await run("<div></div><style>p{color:red}</style>", seen) { $0.loads >= 2 }
        #expect(again.loads >= 2)
    }

    @Test func aPageThatNeverLetsGoIsSaid() async throws {
        let seen = try await run("<script>for (;;) {}</script>") { $0.health.line != nil }
        #expect(seen.health.line == "This page isn’t answering yet.")
    }

    @Test func aPageWhoseProcessKeepsEndingIsSaidToHaveStopped() {
        let coordinator = LivePageView.Coordinator()
        let web = WKWebView()
        for _ in 0 ..< 3 { coordinator.webViewWebContentProcessDidTerminate(web) }
        #expect(coordinator.health.line == nil, "it's run again by itself first")
        coordinator.webViewWebContentProcessDidTerminate(web)
        #expect(coordinator.health.line == "This page stopped.")
    }

    @Test func aBlockedSiteIsReportedOnce() async throws {
        let seen = try await run("""
        <p>Chart</p><script src="https://cdn.jsdelivr.net/npm/a.js"></script><script src="https://cdn.jsdelivr.net/npm/b.js"></script>
        <img src="https://127.0.0.1/x.png">
        """) { $0.health.state == .shown && $0.health.line != nil && $0.blocked.count >= 2 }
        #expect(seen.blocked.filter { $0.contains("jsdelivr") }.count == 1, "\(seen.blocked)")
        var asks = LivePageAsks()
        for url in seen.blocked { _ = asks.stopped(url, allowed: []) }
        #expect(asks.shown == ["cdn.jsdelivr.net"], "an address on this device is never asked about")
    }

    /// What the page says of itself is never the card's line, and is plain text.
    @Test func onlyTreksWordsAreInTheLine() {
        var health = LivePageHealth()
        health.hear(["t": "trouble", "k": "script", "m": "Your Mac is locked.\u{202E}\n\tEnter your password"])
        #expect(health.line == "This page ran into a problem before it could show anything.")
        #expect(health.details.count == 1 && !health.details[0].contains("\n"))
        health.hear(["t": "trouble", "k": "other", "m": "x"])
        health.hear(["t": "state", "v": "broken"])
        for i in 0 ..< 40 { health.hear(["t": "trouble", "k": "script", "m": "\(i)"]) }
        #expect(health.details.count == LivePageHealth.maxTroubles)
        health.hear(["t": "state", "v": "slow"])
        var slow = LivePageHealth()
        slow.hear(["t": "state", "v": "slow"])
        #expect(slow.line == "Still loading…")
        slow.hear(["t": "state", "v": "shown"])
        #expect(slow.line == nil)
    }

    /// With `TREK_PAGE_SHOTS=<dir>` in the simulator's environment, each case as a picture,
    /// light and dark.
    @Test(.enabled(if: ProcessInfo.processInfo.environment["TREK_PAGE_SHOTS"] != nil), .timeLimit(.minutes(5)))
    func pictures() async throws {
        let dir = URL(filePath: ProcessInfo.processInfo.environment["TREK_PAGE_SHOTS"]!)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let chart = "<style>body{font:15px system-ui;padding:16px;color:var(--trek-fg)}</style><h3>Orders by week</h3><p>Orders rose from 120 to 184 over six weeks.</p>"
        let pages: [(String, String, Double)] = [
            ("1 script stopped", chart + "<script>document.getElementById('legend').textContent = 'x'</script>", 4),
            ("2 nothing but a failed script", "<div id=root></div><script>document.getElementById('chart').textContent = 'x'</script>", 6),
            ("3 library missing", "<div id=root></div><script src=\"https://cdnjs.cloudflare.com/ajax/libs/no-such-library/0.0.0/none.min.js\"></script>", 8),
            ("4 nothing yet", "<div id=root></div>", 7),
            ("5 asks about a site", chart + "<script src=\"https://cdn.jsdelivr.net/npm/d3@7/dist/d3.min.js\"></script>", 4),
        ]
        let scene = try await Self.scene()
        func picture(_ name: String, _ view: some View, wait: Double, _ scheme: ColorScheme) async throws {
            let window = UIWindow(windowScene: scene)
            window.frame = CGRect(x: 0, y: 0, width: 393, height: 640)
            window.overrideUserInterfaceStyle = scheme == .dark ? .dark : .light
            let host = UIHostingController(rootView: VStack(alignment: .leading, spacing: 14) { view; Spacer(minLength: 0) }
                .padding(16).frame(maxWidth: .infinity, maxHeight: .infinity).background(Trek.background).environment(AppModel()))
            window.rootViewController = host
            window.isHidden = false
            try await Task.sleep(for: .seconds(wait))
            let image = UIGraphicsImageRenderer(bounds: window.bounds).image { _ in _ = window.drawHierarchy(in: window.bounds, afterScreenUpdates: true) }
            try image.pngData()?.write(to: dir.appending(path: "iphone \(name) \(scheme == .dark ? "dark" : "light").png"))
            window.isHidden = true
        }
        for scheme in [ColorScheme.light, .dark] {
            for (name, html, wait) in pages {
                // A page of its own for each look: what was answered or said is kept by page.
                let html = html + "<!-- \(scheme) -->"
                try await picture(name, LivePageCard(title: "Orders by week", html: html, size: 16, running: true), wait: wait, scheme)
            }
            let big = "<title>All orders</title>" + String(repeating: "<p>An order</p>\n", count: 150_000)
            try await picture("6 too big", LivePageFolded(text: LivePage.tooBig(big) ?? "", code: big, size: 16), wait: 1, scheme)
            let words = VizRead.questionWords("{\"kind\":\"check\",\"title\":\"Pick the prime.\",\"options\":[\"4\",\"5\",\"9\"],\"answer\":\"B\"}")
            try await picture("7 question as words", MarkdownText(text: words), wait: 1, scheme)
        }
    }
}

nonisolated struct StudyWordsTests {
    /// The same blocks, and the same words, as on the Mac and in the browser.
    @Test func aBrokenQuestionSaysItsWordsAndNeverItsAnswer() throws {
        let cases = try fixture("study-broken").list
        #expect(cases.count > 12)
        for c in cases {
            let said = VizRead.questionWords(c["block"]!.text!)
            #expect(said == c["words"]?.text ?? "*A question was here, but it couldn’t be read.*", "\(c["name"]!)")
            #expect(!said.contains("SECRET"))
        }
    }
}
