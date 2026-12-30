// isloading.swift URL [SECONDS]  -- opens the page in a real WKWebView (the engine Safari and other WebKit
// browsers use) and reads its isLoading: after the page finishes, after scrolling to the end, and with the
// window taken off screen as a background tab is. Prints one line a phase; exits 1 if it was ever loading again.
// Run: swift script/site/load/isloading.swift http://127.0.0.1:8000/   (with site/ served there)
import AppKit
import WebKit

let url = URL(string: CommandLine.arguments[1])!
let seconds = CommandLine.arguments.count > 2 ? Int(CommandLine.arguments[2])! : 30

final class Check: NSObject, WKNavigationDelegate {
    let view = WKWebView(frame: NSRect(x: 0, y: 0, width: 1440, height: 900))
    // Four pixels of the window's corner are on screen, at the bottom right: enough for WebKit to count
    // the page as visible, as a front tab is, and nothing anyone could click.
    let window: NSWindow = {
        let screen = NSScreen.main!.frame
        let w = NSWindow(contentRect: NSRect(x: screen.maxX - 4, y: screen.minY - 896, width: 1440, height: 900), styleMask: [.borderless], backing: .buffered, defer: false)
        w.ignoresMouseEvents = true
        return w
    }()
    let start = Date()
    var finished: TimeInterval?
    var bad = false

    func run() {
        window.contentView = view
        window.orderFrontRegardless()
        view.navigationDelegate = self
        view.load(URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData))
        DispatchQueue.main.asyncAfter(deadline: .now() + 20) { if self.finished == nil { print("FAILED: the page did not finish loading in 20 s (isLoading \(self.view.isLoading))"); exit(1) } }
    }
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        finished = Date().timeIntervalSince(start)
        print(String(format: "finished loading after %.2f s", finished!))
        watch("after loading") {
            self.view.callAsyncJavaScript("const end = document.documentElement.scrollHeight; for (let y = 0; y <= end; y += 600) { scrollTo(0, y); await new Promise(r => setTimeout(r, 120)); } scrollTo(0, end); return end;", arguments: [:], in: nil, in: .page) { _ in
                self.watch("after scrolling to the end") {
                    self.window.orderOut(nil)    // no longer on screen: what a background tab is to WebKit
                    self.watch("in the background") { exit(self.bad ? 1 : 0) }
                }
            }
        }
    }
    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) { print("FAILED: \(error.localizedDescription)"); exit(1) }
    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) { print("FAILED: \(error.localizedDescription)"); exit(1) }

    /// Reads isLoading four times a second for `seconds`, then says what it saw.
    func watch(_ phase: String, then: @escaping () -> Void) {
        var loadingSamples = 0, samples = 0
        let timer = Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { _ in samples += 1; if self.view.isLoading { loadingSamples += 1 } }
        DispatchQueue.main.asyncAfter(deadline: .now() + .seconds(seconds)) {
            timer.invalidate()
            self.view.evaluateJavaScript("[document.readyState, document.visibilityState, performance.getEntriesByType('resource').length].join(' | ')") { value, _ in
                if loadingSamples > 0 { self.bad = true }
                print("\(phase): isLoading true in \(loadingSamples) of \(samples) readings over \(seconds) s | readyState, visibility, requests answered so far: \(value ?? "?")")
                then()
            }
        }
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.accessory)              // no Dock icon, never in front
let check = Check()
check.run()
app.run()
