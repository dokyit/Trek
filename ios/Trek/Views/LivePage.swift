import SwiftUI
import UIKit
import WebKit

/// An interactive artifact (a `trek-html` block): the agent's own HTML page, which the Mac runs live
/// in the answer. The phone shows its title and runs it on a tap, so a long transcript with a few of
/// them stays light; then it runs inline in a sandboxed web view (`LivePageView`), styled with
/// Trek's `--trek-*` variables and as tall as its content. A button on the page may send text to
/// the thread (`trek.send`) or copy it (`trek.copy`).
/// A page (or a tutor's question) still being written: its fence hasn't closed, so there is
/// nothing whole to run yet. The card's own header, at rest, with how much has come; the Mac
/// shows "Building…" the same way. Run was offered on half a page before, and a page started
/// that way loaded again with every piece that arrived.
struct LivePageBuilding: View {
    var title: String?
    var bytes: Int
    var size: CGFloat
    /// False for something that won't be a page to run (a tutor's question).
    var interactive = true

    var body: some View {
        HStack(alignment: .center, spacing: 12) {
            Image(symbol: interactive ? TrekSymbol.artifact : "ellipsis")
                .font(.system(size: size * 1.05, weight: .medium))
                .foregroundStyle(Trek.muted)
                .frame(width: 34, height: 34)
                .background(Trek.foreground.opacity(0.05), in: SoftCorners(.control))
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(title ?? (interactive ? "Interactive page" : "Question"))
                    .scaledFont(size * 0.95, weight: .semibold)
                    .foregroundStyle(Trek.foreground)
                    .lineLimit(2)
                Text("Building… \(Self.amount(bytes))")
                    .scaledFont(size * 0.8)
                    .foregroundStyle(Trek.muted)
                    .lineLimit(1)
                    .contentTransition(.identity)
            }
            Spacer(minLength: 0)
        }
        .padding(12)
        .background(Trek.surface)
        .clipShape(RoundedRectangle(cornerRadius: Trek.corner(.control), style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Trek.corner(.control), style: .continuous).strokeBorder(Trek.border, lineWidth: 0.5))
        .accessibilityElement(children: .combine)
    }

    /// "3 KB" of what has come so far.
    nonisolated static func amount(_ bytes: Int) -> String {
        bytes < 1024 ? "\(bytes) bytes" : "\(bytes / 1024) KB"
    }
}

struct LivePageCard: View {
    var title: String?
    var html: String
    var size: CGFloat

    @State private var running: Bool
    @State private var showingSource = false
    @State private var height: CGFloat
    /// How the page is getting on, which the line under it says.
    @State private var health = LivePageHealth()
    /// Goes up each time the user runs the page again.
    @State private var round = 0
    private let sites = LivePageSites.shared
    @Environment(\.colorScheme) private var scheme
    @Environment(\.dynamicTypeSize) private var dynamicType
    @Environment(\.liveThreadID) private var threadID
    @Environment(AppModel.self) private var model: AppModel?

    init(title: String?, html: String, size: CGFloat, running: Bool = false) {
        self.title = title
        self.html = html
        self.size = size
        _height = State(initialValue: LivePage.heights[html.hashValue] ?? (LivePage.isBare(html) ? 220 : LivePage.defaultHeight))
        _running = State(initialValue: running || LivePage.isBare(html))
    }

    /// What the page is known by, for what it may load (`LivePageSites`).
    private var page: Int { html.hashValue }

    /// The user answered the card's question about the sites it named.
    private func answer(_ answer: LivePageSites.Answer, _ hosts: [String]) {
        Task {
            let local = await sites.answer(page, answer, hosts)
            guard !local.isEmpty else { return }
            model?.show("Trek didn’t allow \(LivePageNet.list(local)): it leads to this \(ThisDevice.noun) or its network, which a page can’t reach.")
        }
    }

    /// A study card: no header or Run, it's part of the answer.
    private var bare: Bool { LivePage.isBare(html) }

    /// What a bare page in a thread reads: the replies after its answer, and what it kept.
    private var extras: LivePageExtras {
        guard bare, let threadID, let model else { return LivePageExtras() }
        return LivePageExtras(replies: model.store(threadID).replies(after: html), inThread: true,
                              kept: LivePage.kept[html.hashValue])
    }

    var body: some View {
        VStack(spacing: 0) {
            if !bare { header }
            if running {
                if !bare { Rectangle().fill(Trek.border).frame(height: 0.5) }
                let asking = sites.asking(page)
                if !asking.isEmpty { LivePageAskStrip(hosts: asking, size: size, answer: answer) }
                LivePageView(html: html, theme: theme, extras: extras, hosts: sites.allowed(page), round: round, onHeight: { h in
                    LivePage.heights[html.hashValue] = h
                    height = h
                }, onAction: perform, onHealth: { health = $0 }, onBlocked: { sites.stopped(page, $0) })
                .frame(height: height)
                .background(bare ? Trek.surface : Trek.background)
                .transition(.opacity)
                // While the card asks about a site, that's the word.
                if asking.isEmpty, let line = health.line {
                    Rectangle().fill(Trek.border).frame(height: 0.5)
                    LivePageHealthLine(line: line, details: health.details, size: size) { round += 1 }
                }
            }
        }
        .background(Trek.surface)
        .clipShape(RoundedRectangle(cornerRadius: Trek.corner(.control), style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Trek.corner(.control), style: .continuous).strokeBorder(Trek.border, lineWidth: 0.5))
        .sheet(isPresented: $showingSource) { LongTextSheet(title: title ?? "Page source", text: html) }
    }

    private var header: some View {
        HStack(alignment: .center, spacing: 12) {
            Image(symbol: TrekSymbol.artifact)
                .font(.system(size: size * 1.05, weight: .medium))
                .foregroundStyle(Trek.accent)
                .frame(width: 34, height: 34)
                .background(Trek.foreground.opacity(0.05), in: SoftCorners(.control))
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(title ?? "Interactive page")
                    .scaledFont(size * 0.95, weight: .semibold)
                    .foregroundStyle(Trek.foreground)
                    .lineLimit(2)
                Text(LivePage.summary(html))
                    .scaledFont(size * 0.8)
                    .foregroundStyle(Trek.muted)
                    .lineLimit(1)
            }
            Spacer(minLength: 0)
            Button {
                withAnimation(.easeOut(duration: 0.2)) { running.toggle() }
            } label: {
                Label(running ? "Stop" : "Run", symbol: running ? TrekSymbol.stop : TrekSymbol.play)
                    .scaledFont(size * 0.82, weight: .semibold)
                    .foregroundStyle(Trek.foreground)
                    .padding(.horizontal, 11)
                    .padding(.vertical, 6)
                    .background(Trek.foreground.opacity(0.07), in: Capsule())
                    .contentShape(Capsule())
            }
            .buttonStyle(.plain)
            .accessibilityHint(running ? "Stops the page" : "Runs the page here")
            Menu {
                Button("View source", systemImage: "chevron.left.forwardslash.chevron.right") { showingSource = true }
                Button("Copy HTML", systemImage: "doc.on.doc") {
                    UIPasteboard.general.string = html
                    model?.show("HTML copied")
                }
            } label: {
                Image(systemName: "ellipsis")
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundStyle(Trek.muted)
                    .frame(width: 28, height: 28)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel("More")
        }
        .padding(12)
    }

    /// What a button on the page asked for (already checked: `LivePageView.Coordinator`). A send
    /// goes into the thread as the user's next message, steering the turn if one is running.
    private func perform(_ action: LivePageAction) {
        switch action {
        case .send(let text):
            guard let model else { return }
            guard let threadID else {
                model.show("Open the thread to send from this page", error: true)
                return
            }
            // Said once the Mac has taken it: a send that fails says so, and only that.
            let name = title ?? "the page"
            model.send(text, to: threadID, mode: .steer, sent: { [weak model] in
                UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                model?.show("Sent from \(name)")
            })
        case .copy(let text):
            UIPasteboard.general.string = text
            UINotificationFeedbackGenerator().notificationOccurred(.success)
            model?.show("Copied")
        }
    }

    private var theme: LivePageTheme {
        // The Mac's page text is its transcript's, a shade smaller.
        let px = size * 0.93 * TextScale.factor(dynamicType)
        return LivePageTheme(dark: scheme == .dark, fontSize: (px * 2).rounded() / 2)
    }
}

/// What the card knows of a page before it runs, and what it keeps between runs.
enum LivePage {
    /// The web view is the page's height, within these (the Mac's, in points).
    static let minHeight: CGFloat = 160
    static let maxHeight: CGFloat = 720
    /// Past this a page isn't run, as on the Mac (`artifact::MAX_BYTES`): its card says so, with
    /// the code folded away.
    static let maxBytes = 2097152

    /// "This page is too big to run here (3.1 MB; Trek runs pages up to 2 MB)."
    static func tooBig(_ html: String) -> String? {
        let bytes = html.utf8.count
        guard bytes > maxBytes else { return nil }
        let mb = (Double(bytes) / 1_048_576 * 10).rounded(.up) / 10
        return "This page is too big to run here (\(String(format: "%.1f", mb)) MB; Trek runs pages up to \(maxBytes / 1_048_576) MB)."
    }

    /// Before the page has said how tall it is.
    static let defaultHeight: CGFloat = 360
    /// A page that keeps changing its height is let be at this many changes.
    static let maxHeightChanges = 60

    /// `trek.send` and `trek.copy`: their text in UTF-8 bytes at most, a page's sends at most this
    /// often, and only this soon after the user touched or typed in the page (the Mac's limits:
    /// `artifact::MAX_ACTION_BYTES`, `SEND_INTERVAL`, `GESTURE_WINDOW`).
    static let maxActionBytes = 4096
    static let sendInterval: TimeInterval = 1
    static let gestureWindow: TimeInterval = 5

    /// Pages' heights as they last said, so a card made again (scrolled back to, the thread shown
    /// again) takes its height at once and the transcript doesn't jump.
    static var heights: [Int: CGFloat] = [:]
    /// What each page last handed `trek.keep`, by its HTML (`LivePageExtras.kept`): a card's
    /// choice and working survive its view going (scrolled far off, another thread opened).
    static var kept: [Int: String] = [:]

    /// A page that asks to be drawn without the card's frame (`<meta name="trek-bare">` in its
    /// head, as the Mac's `artifact::is_bare` reads it): a tutor's question card. It runs at once,
    /// as a part of the answer, and answers in the thread.
    static func isBare(_ html: String) -> Bool {
        let head = html.range(of: "</head>", options: .caseInsensitive).map { html[..<$0.lowerBound] } ?? html.prefix(2048)
        return head.contains("<meta name=\"trek-bare\"")
    }

    /// "Uses cdn.jsdelivr.net" (where it loads from), or just what it is. Short: it shares a line
    /// with the Run button.
    static func summary(_ html: String) -> String {
        let hosts = hosts(html, max: 2)
        return hosts.isEmpty ? "Interactive page" : "Uses " + hosts.joined(separator: ", ")
    }

    /// The hosts the page loads from over https, in the order it names them.
    static func hosts(_ html: String, max: Int) -> [String] {
        var out: [String] = []
        var from = html.startIndex
        while out.count < max, let at = html.range(of: "https://", range: from..<html.endIndex) {
            let host = html[at.upperBound...].prefix { $0.isLetter || $0.isNumber || $0 == "." || $0 == "-" }.lowercased()
            if host.contains("."), !out.contains(host) { out.append(host) }
            from = at.upperBound
        }
        return out
    }

    /// `url` if it's one to hand Safari (or Mail): http, https or mailto, and not absurdly long.
    static func external(_ url: URL?) -> URL? {
        guard let url, let scheme = url.scheme?.lowercased(), url.absoluteString.count <= 2048 else { return nil }
        switch scheme {
        case "http", "https":
            guard let host = url.host?.lowercased(), !host.isEmpty, host != LivePageWall.address.host else { return nil }
            return url
        case "mailto": return url.absoluteString.count > 7 ? url : nil
        default: return nil
        }
    }

    /// What the page may load and run: the Mac's policy for a page the user has allowed no host
    /// (`artifact::net::page_csp(&[])`, held to it by `the_phone_serves_pages_under_the_macs_policy`).
    /// Inline code runs; scripts, styles, images, fonts, media and `fetch` reach only the hosts
    /// that load without asking on the Mac (cdnjs's library files, Google Fonts, the map card's
    /// sources), and the sites the user allows when the card asks (`LivePageNet.csp`). Nothing
    /// over http or from files, no frames, no forms. WebKit doesn't act on `webrtc 'block'` (nor
    /// has the policy a say over a preconnect): `LivePageWall` closes both.
    nonisolated static let csp = "default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval' blob: https://cdnjs.cloudflare.com/ajax/libs/ https://fonts.googleapis.com/ https://fonts.gstatic.com/ https://tiles.openfreemap.org/ https://basemaps.cartocdn.com/rastertiles/ https://unpkg.com/leaflet@1.9.4/dist/ https://unpkg.com/maplibre-gl@5.24.0/dist/ https://unpkg.com/@maplibre/maplibre-gl-leaflet@0.1.4/; style-src 'unsafe-inline' https://cdnjs.cloudflare.com/ajax/libs/ https://fonts.googleapis.com/ https://fonts.gstatic.com/ https://tiles.openfreemap.org/ https://basemaps.cartocdn.com/rastertiles/ https://unpkg.com/leaflet@1.9.4/dist/ https://unpkg.com/maplibre-gl@5.24.0/dist/ https://unpkg.com/@maplibre/maplibre-gl-leaflet@0.1.4/; img-src data: blob: https://cdnjs.cloudflare.com/ajax/libs/ https://fonts.googleapis.com/ https://fonts.gstatic.com/ https://tiles.openfreemap.org/ https://basemaps.cartocdn.com/rastertiles/ https://unpkg.com/leaflet@1.9.4/dist/ https://unpkg.com/maplibre-gl@5.24.0/dist/ https://unpkg.com/@maplibre/maplibre-gl-leaflet@0.1.4/; font-src data: https://cdnjs.cloudflare.com/ajax/libs/ https://fonts.googleapis.com/ https://fonts.gstatic.com/ https://tiles.openfreemap.org/ https://basemaps.cartocdn.com/rastertiles/ https://unpkg.com/leaflet@1.9.4/dist/ https://unpkg.com/maplibre-gl@5.24.0/dist/ https://unpkg.com/@maplibre/maplibre-gl-leaflet@0.1.4/; media-src data: blob: https://cdnjs.cloudflare.com/ajax/libs/ https://fonts.googleapis.com/ https://fonts.gstatic.com/ https://tiles.openfreemap.org/ https://basemaps.cartocdn.com/rastertiles/ https://unpkg.com/leaflet@1.9.4/dist/ https://unpkg.com/maplibre-gl@5.24.0/dist/ https://unpkg.com/@maplibre/maplibre-gl-leaflet@0.1.4/; connect-src data: blob: https://cdnjs.cloudflare.com/ajax/libs/ https://fonts.googleapis.com/ https://fonts.gstatic.com/ https://tiles.openfreemap.org/ https://basemaps.cartocdn.com/rastertiles/ https://unpkg.com/leaflet@1.9.4/dist/ https://unpkg.com/maplibre-gl@5.24.0/dist/ https://unpkg.com/@maplibre/maplibre-gl-leaflet@0.1.4/; worker-src blob:; frame-src 'none'; object-src 'none'; form-action 'none'; base-uri 'none'; webrtc 'block'"

    /// `text` if a page may send or copy it: not blank, at most `maxActionBytes`, and no control
    /// characters but tab and line breaks (`artifact::action_text`).
    static func actionText(_ text: String) -> String? {
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, text.utf8.count <= maxActionBytes else { return nil }
        let control = text.unicodeScalars.contains { $0.properties.generalCategory == .control && !["\n", "\r", "\t"].contains($0) }
        return control ? nil : text
    }

    /// What the page asked for, if it's a send or a copy within bounds.
    static func action(_ body: Any) -> LivePageAction? {
        guard let body = body as? [String: Any], let kind = body["t"] as? String,
              let raw = body["text"] as? String, let text = actionText(raw) else { return nil }
        switch kind {
        case "send": return .send(text.trimmingCharacters(in: .whitespacesAndNewlines))
        case "copy": return .copy(text)
        default: return nil
        }
    }

    /// The id of the stylesheet the theme goes in.
    static let themeStyleID = "trek-theme"

    /// The page as it's loaded: `html` with Trek's head first (charset, the policy, the viewport
    /// and the theme's stylesheet), so the page's own styles come after and win. A fragment (no
    /// `<html>` or `<head>`) becomes the body.
    static func document(_ html: String, theme: LivePageTheme, hosts: [String] = []) -> String {
        let ours = "<meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"\(LivePageNet.csp(hosts))\">"
            + "<meta name=\"viewport\" content=\"width=device-width,initial-scale=1,maximum-scale=1\">"
            + "<style id=\"\(themeStyleID)\">\(theme.css.replacingOccurrences(of: "</", with: "<\\/"))</style>"
        // Ours is the very first thing the parser sees, so the policy is in force before any of
        // the page's markup, however the page begins (a script ahead of its `<head>`, a comment
        // that names one). The page's own doctype, `<html>` and `<head>` after it merge into
        // this head, and a fragment falls into the body the parser makes.
        return "<!doctype html><html><head>\(ours)</head>\(html)"
    }

    /// A script that swaps the page's theme stylesheet for `css` in place: a switch between Night
    /// and Paper reaches a running page without reloading it.
    static func themeUpdate(_ css: String) -> String {
        let quoted = (try? String(data: JSONEncoder().encode(css), encoding: .utf8)) ?? "\"\""
        return "(()=>{let s=document.getElementById('\(themeStyleID)');if(!s){s=document.createElement('style');s.id='\(themeStyleID)';(document.head||document.documentElement).prepend(s);}s.textContent=\(quoted);})();"
    }

    /// Run first, in a world of its own the page can't see (so it can't post as Trek): reports the
    /// content's height as it changes (`h`), sends a tapped link to elsewhere to Safari (`open`),
    /// and says when the user touched or typed in the page (`tap`), which `trek.send` and
    /// `trek.copy` need; the page itself never leaves its document.
    static let bootstrap = #"""
    (() => {
      const post = (o) => { try { window.webkit.messageHandlers.trek.postMessage(o); } catch (_) {} };
      let tapped = 0;
      const tap = (e) => { if (e.isTrusted && Date.now() - tapped > 250) { tapped = Date.now(); post({ t: 'tap' }); } };
      window.addEventListener('pointerup', tap, true);
      window.addEventListener('keydown', tap, true);
      let last = -1, queued = false;
      const measure = () => {
        queued = false;
        const b = document.body;
        if (!b) return;
        let bottom = b.getBoundingClientRect().bottom;
        for (const c of b.children) {
          const r = c.getBoundingClientRect();
          bottom = Math.max(bottom, r.bottom + (parseFloat(getComputedStyle(c).marginBottom) || 0));
        }
        const h = Math.ceil(bottom + window.scrollY + (parseFloat(getComputedStyle(b).marginBottom) || 0));
        if (h > 0 && Math.abs(h - last) >= 1) { last = h; post({ t: 'h', v: h }); }
      };
      const later = () => { if (!queued) { queued = true; setTimeout(() => requestAnimationFrame(measure), 50); } };
      const watch = () => {
        try { const ro = new ResizeObserver(later); ro.observe(document.documentElement); if (document.body) ro.observe(document.body); } catch (_) {}
        try { new MutationObserver(later).observe(document.documentElement, { childList: true, subtree: true, attributes: true }); } catch (_) {}
        later();
      };
      if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', watch); else watch();
      window.addEventListener('load', later);
      window.addEventListener('click', (e) => {
        if (!e.isTrusted || e.defaultPrevented || e.button !== 0) return;
        const a = e.target && e.target.closest ? e.target.closest('a[href]') : null;
        if (!a) return;
        let u;
        try { u = new URL(a.href, location.href); } catch (_) { return; }
        // A place in the page, or a file beside it (there are none).
        if (u.protocol === 'about:' || u.origin === location.origin) return;
        e.preventDefault();
        if (/^(https?|mailto):$/.test(u.protocol)) post({ t: 'open', u: u.href });
      });
    })();
    """#

    /// The page's `trek.send(text)` and `trek.copy(text)`, run in the page's own world so its
    /// scripts can call them. The helper in the middle is the Mac's, line for line
    /// (`artifact::ACTIONS_JS` in trek-core, whose test reads this file); what it posts is checked
    /// again here (`action`) and heard only just after a touch (`Coordinator`).
    static let actions = #"""
    (() => {
      const h = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.trekAction;
      if (!h) return;
      const send = (o) => { try { h.postMessage(o); } catch (_) {} };
      const helper = (
      ((post, live, more) => {
        const MAX = 4096;
        // The clock and the encoder are taken now, before the page's own scripts run: a page that
        // replaces `Date.now` or `TextEncoder` later changes nothing here.
        const now = Date.now.bind(Date);
        const encode = (() => { try { const e = new TextEncoder(); return e.encode.bind(e); } catch (_) { return null; } })();
        const bytes = (s) => { try { return encode(s).length; } catch (_) { return s.length * 3; } };
        const fit = (s) => typeof s === 'string' && s.trim() !== '' && bytes(s) <= MAX && !/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f]/.test(s);
        let sent = 0;
        const act = (t) => (text) => {
          if (!fit(text) || !live()) return false;
          if (t === 'send') { const at = now(); if (at - sent < 1000) return false; sent = at; }
          post({ t, text });
          return true;
        };
        const api = Object.freeze(Object.assign({}, more, { send: act('send'), copy: act('copy') }));
        try { Object.defineProperty(window, 'trek', { value: api, enumerable: true }); } catch (_) {}
      })
      );
      helper(send, () => true, __MORE__);
    })();
    """#

    /// `actions` with what the page reads besides (`trek.replies`, `trek.inThread`, `trek.kept`,
    /// `trek.keep`), as the Mac's `artifact::bootstrap_with` hands them: a study card in a thread
    /// sends its answer to the tutor and shows it again once drawn anew.
    static func actions(_ extras: LivePageExtras) -> String {
        actions.replacingOccurrences(of: "__MORE__", with: extras.script)
    }
}

/// What a page in a thread reads besides `trek.send` and `trek.copy` (the Mac's
/// `artifact::Extras`). Only a bare page (`<meta name="trek-bare">`, a study card) gets more than
/// the empty set: an ordinary page's `trek.inThread` stays false, as before.
struct LivePageExtras: Equatable {
    /// What the user sent after the answer holding the page (`trek.replies`), oldest first.
    var replies: [String] = []
    var inThread = false
    /// What the page last handed `trek.keep` (`trek.kept`).
    var kept: String?

    /// The most replies a page is handed, and the most it may keep (the Mac's `MAX_REPLIES` and
    /// `MAX_KEPT_BYTES / 4`).
    static let maxReplies = 20
    static let maxKept = 4096

    /// The object handed to the helper as `more`, in the page's own world: `trek.keep(text)`
    /// posts on the actions channel, which takes it without a touch (it changes nothing outside
    /// the page). No dictation here: `canDictate` is false, so a card offers no mic.
    var script: String {
        let list = replies.filter { $0.utf8.count <= LivePage.maxActionBytes }.prefix(Self.maxReplies)
        let json = { (v: Any) -> String in
            (try? JSONSerialization.data(withJSONObject: v, options: [.fragmentsAllowed]))
                .flatMap { String(data: $0, encoding: .utf8) }?
                .replacingOccurrences(of: "</", with: "<\\/") ?? "null"
        }
        let keptJS = kept.map { json($0) } ?? "null"
        return "(() => { const replies = Object.freeze(\(json(Array(list)))); const kept = \(keptJS); "
            + "const keep = (text) => { if (typeof text !== 'string' || text.length > \(Self.maxKept)) return false; send({ t: 'keep', text }); return true; }; "
            + "return { replies, canDictate: false, inThread: \(inThread ? "true" : "false"), dictate: () => false, kept, keep }; })()"
    }
}

/// What a page asked Trek to do with some text (`trek.send`, `trek.copy`).
enum LivePageAction: Equatable {
    /// Post it as the user's next message in the page's thread.
    case send(String)
    /// Put it on the pasteboard.
    case copy(String)
}

extension EnvironmentValues {
    /// The thread whose transcript a page is in: where its `trek.send` goes.
    @Entry var liveThreadID: String? = nil
}

/// Trek's look as a page sees it: the `--trek-*` variables for Night or Paper, and quiet defaults
/// (transparent page, Trek's font and colours, no body margin) under `:where()`, so any rule the
/// page has wins over them.
struct LivePageTheme: Equatable {
    var dark: Bool
    var fontSize: CGFloat

    var css: String {
        let traits = UITraitCollection(userInterfaceStyle: dark ? .dark : .light)
        func c(_ color: Color) -> String {
            var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
            UIColor(color).resolvedColor(with: traits).getRed(&r, green: &g, blue: &b, alpha: &a)
            return String(format: "rgba(%.0f,%.0f,%.0f,%.3f)", r * 255, g * 255, b * 255, a)
        }
        let vars = [
            "color-scheme:\(dark ? "dark" : "light")",
            "--trek-bg:\(c(Trek.background))",
            "--trek-fg:\(c(Trek.foreground))",
            "--trek-muted:\(c(Trek.muted))",
            "--trek-accent:\(c(Trek.accent))",
            "--trek-border:\(c(Trek.border))",
            "--trek-surface:\(c(Trek.surface))",
            "--trek-positive:\(c(Trek.done))",
            "--trek-warning:\(c(Trek.caution))",
            "--trek-negative:\(c(Trek.failed))",
            "--trek-info:\(c(Trek.sky))",
            "--trek-font:\"\(TrekFont.ui)\", -apple-system, system-ui, sans-serif",
            "--trek-mono:\"\(TrekFont.code)\", ui-monospace, Menlo, monospace",
            "--trek-font-size:\(String(format: "%.1f", fontSize))px",
            "--trek-radius:8px",
        ]
        return ":root{\(vars.joined(separator: ";"))}"
            + ":where(html){background:transparent}"
            + ":where(body){margin:0;padding:12px 16px 16px;background:transparent;color:var(--trek-fg);font-family:var(--trek-font);font-size:var(--trek-font-size);line-height:1.5;-webkit-font-smoothing:antialiased;-webkit-text-size-adjust:100%}"
            + ":where(a){color:var(--trek-accent)}:where(code,pre,kbd){font-family:var(--trek-mono)}"
    }
}

/// The page, running: a web view with nothing kept (a store of its own, forgotten when it goes),
/// walled in (`LivePageWall`), that loads only its own document and https subresources, sends links to Safari, takes the
/// theme as it changes, and is as tall as its content (`onHeight`). It doesn't scroll by itself
/// unless the page is taller than the card can be, so the transcript scrolls straight past it.
struct LivePageView: UIViewRepresentable {
    var html: String
    var theme: LivePageTheme
    /// Fixed for the view's life: the page reads them as it loads.
    var extras = LivePageExtras()
    /// The sites the user allowed the page: it loads again when they change.
    var hosts: [String] = []
    /// Changes when the page is to run again.
    var round = 0
    var onHeight: (CGFloat) -> Void
    var onAction: (LivePageAction) -> Void = { _ in }
    var onHealth: (LivePageHealth) -> Void = { _ in }
    /// The page's policy stopped a load from this address.
    var onBlocked: (String) -> Void = { _ in }

    func makeCoordinator() -> Coordinator { Coordinator() }

    func makeUIView(context: Context) -> WKWebView {
        let coordinator = context.coordinator
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.defaultWebpagePreferences.allowsContentJavaScript = true
        config.preferences.javaScriptCanOpenWindowsAutomatically = false
        config.allowsInlineMediaPlayback = true
        config.mediaTypesRequiringUserActionForPlayback = .all
        config.dataDetectorTypes = []
        let controller = config.userContentController
        controller.addUserScript(WKUserScript(source: LivePage.bootstrap, injectionTime: .atDocumentStart, forMainFrameOnly: true, in: Coordinator.world))
        controller.addUserScript(WKUserScript(source: LivePageHealth.script, injectionTime: .atDocumentStart, forMainFrameOnly: true, in: Coordinator.world))
        controller.addUserScript(WKUserScript(source: LivePageWall.own, injectionTime: .atDocumentStart, forMainFrameOnly: false, in: .page))
        // The controller keeps its handlers: a weak go-between, so it doesn't keep the coordinator.
        controller.add(WeakScriptHandler(coordinator), contentWorld: Coordinator.world, name: "trek")
        // `trek.send` and `trek.copy` live in the page's world, with a channel of their own that
        // carries nothing else.
        controller.addUserScript(WKUserScript(source: LivePage.actions(extras), injectionTime: .atDocumentStart, forMainFrameOnly: true, in: .page))
        controller.add(WeakScriptHandler(coordinator), contentWorld: .page, name: Coordinator.actionChannel)
        // Formulas for a page that asks for Trek's KaTeX (a study card).
        controller.addUserScript(WKUserScript(source: LivePageMath.script, injectionTime: .atDocumentStart, forMainFrameOnly: true, in: .page))
        controller.addScriptMessageHandler(WeakScriptHandler(coordinator), contentWorld: .page, name: LivePageMath.channel)

        let web = WKWebView(frame: .zero, configuration: config)
        web.isOpaque = false
        web.backgroundColor = .clear
        web.scrollView.backgroundColor = .clear
        web.scrollView.isScrollEnabled = false
        web.scrollView.bounces = false
        web.scrollView.contentInsetAdjustmentBehavior = .never
        web.allowsLinkPreview = false
        web.allowsBackForwardNavigationGestures = false
        web.overrideUserInterfaceStyle = theme.dark ? .dark : .light
        web.navigationDelegate = coordinator
        web.uiDelegate = coordinator
        #if DEBUG
        web.isInspectable = true
        #endif
        coordinator.web = web
        listen(coordinator)
        coordinator.round = round
        coordinator.load(html, theme: theme, hosts: hosts)
        return web
    }

    private func listen(_ coordinator: Coordinator) {
        coordinator.onHeight = onHeight
        coordinator.onAction = onAction
        coordinator.onHealth = onHealth
        coordinator.onBlocked = onBlocked
    }

    func updateUIView(_ web: WKWebView, context: Context) {
        let coordinator = context.coordinator
        listen(coordinator)
        if html != coordinator.html || hosts != coordinator.hosts || round != coordinator.round {
            coordinator.round = round
            coordinator.load(html, theme: theme, hosts: hosts)
        } else if theme != coordinator.theme {
            coordinator.theme = theme
            web.overrideUserInterfaceStyle = theme.dark ? .dark : .light
            web.evaluateJavaScript(LivePage.themeUpdate(theme.css))
        }
    }

    static func dismantleUIView(_ web: WKWebView, coordinator: Coordinator) {
        web.stopLoading()
        coordinator.silence?.cancel()
        coordinator.starting?.cancel()
        web.configuration.userContentController.removeAllScriptMessageHandlers()
        web.navigationDelegate = nil
        web.uiDelegate = nil
    }

    final class Coordinator: NSObject, WKNavigationDelegate, WKUIDelegate, WKScriptMessageHandler {
        /// Where Trek's script runs and hears from: the page shares the document with it but not
        /// its variables, nor its message channel.
        static let world = WKContentWorld.world(name: "trek")
        /// The page's own channel, for `trek.send` and `trek.copy` only.
        static let actionChannel = "trekAction"

        weak var web: WKWebView?
        var onHeight: (CGFloat) -> Void = { _ in }
        var onAction: (LivePageAction) -> Void = { _ in }
        var onHealth: (LivePageHealth) -> Void = { _ in }
        var onBlocked: (String) -> Void = { _ in }
        private(set) var health = LivePageHealth()
        /// Waits for the page's first word (`awaitWord`).
        fileprivate var silence: Task<Void, Never>?
        /// When the user last touched or typed in the page, as Trek's script saw it.
        private var touched: Date?
        private var lastSend: Date?
        private(set) var html = ""
        private(set) var hosts: [String] = []
        var round = 0
        var theme = LivePageTheme(dark: true, fontSize: 15)
        /// The page's own load is about to begin and may go ahead; anything after it may not.
        private var loading = false
        /// Gets the page's rules ready, then loads it.
        fileprivate var starting: Task<Void, Never>?
        /// Formulas the page may still have drawn (`LivePageMath`).
        private var formulas = LivePageMath.maxFormulas
        private var heightChanges = 0
        /// Times this page took its web process down.
        private var crashes = 0
        private var height: CGFloat = 0

        /// `again`: by itself, after its process ended; otherwise the count of those starts over.
        func load(_ html: String, theme: LivePageTheme, hosts: [String], again: Bool = false) {
            if !again { crashes = 0 }
            self.html = html
            self.theme = theme
            self.hosts = hosts
            health = LivePageHealth()
            told()
            awaitWord()
            heightChanges = 0
            touched = nil
            formulas = LivePageMath.maxFormulas
            loading = false
            starting?.cancel()
            starting = Task { [weak self] in
                let rules = await LivePageWall.list(hosts)
                guard !Task.isCancelled, let self, let web = self.web else { return }
                let controller = web.configuration.userContentController
                controller.removeAllContentRuleLists()
                if let rules { controller.add(rules) }
                self.loading = true
                let page = LivePage.document(html, theme: self.theme, hosts: hosts)
                web.loadSimulatedRequest(URLRequest(url: LivePageWall.address), response: LivePageWall.response, responseData: Data(page.utf8))
            }
        }

        /// The page's formulas, drawn (`LivePageMath`).
        func typeset(_ body: Any) -> Any {
            LivePageMath.wanted(html) ? LivePageMath.typeset(body, left: &formulas) : []
        }

        /// The card hears how the page is doing, once this turn of the view is over.
        private func told() {
            let health = health
            Task { [weak self] in
                guard let self, self.health == health else { return }
                self.onHealth(health)
            }
        }

        /// A page whose script never lets go says nothing at all, not even that it's loading:
        /// after a while the card says so. One that's only slow is heard from.
        private func awaitWord() {
            silence?.cancel()
            silence = Task { [weak self] in
                try? await Task.sleep(for: LivePageHealth.silentAfter)
                // Not while the view isn't on screen: it may not have been given its turn.
                while !Task.isCancelled, let self, self.web?.window == nil {
                    try? await Task.sleep(for: .seconds(1))
                }
                guard !Task.isCancelled, let self else { return }
                self.health.unanswered()
                self.told()
            }
        }

        private func heard(_ change: (inout LivePageHealth) -> Void) {
            silence?.cancel()
            let before = health
            change(&health)
            if health != before { told() }
        }

        func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
            if message.name == Coordinator.actionChannel {
                // `trek.keep(text)`: held for this page, no touch needed (it changes nothing outside it).
                if let body = message.body as? [String: Any], body["t"] as? String == "keep" {
                    guard let text = body["text"] as? String, text.count <= LivePageExtras.maxKept else { return }
                    LivePage.kept[html.hashValue] = text.isEmpty ? nil : text
                    return
                }
                act(message.body)
                return
            }
            guard let body = message.body as? [String: Any], let kind = body["t"] as? String else { return }
            switch kind {
            case "tap":
                touched = Date()
            case "state", "trouble":
                heard { $0.hear(body) }
            case "blocked":
                guard let url = body["u"] as? String, url.utf8.count <= 2048 else { return }
                onBlocked(url)
            case "h":
                heard { $0.answered() }
                guard let v = body["v"] as? Double, v.isFinite else { return }
                let h = min(max(CGFloat(v), LivePage.minHeight), LivePage.maxHeight)
                // Past the card's tallest, the page scrolls inside it.
                web?.scrollView.isScrollEnabled = v > LivePage.maxHeight
                guard abs(h - height) >= 1, heightChanges < LivePage.maxHeightChanges else { return }
                heightChanges += 1
                height = h
                onHeight(h)
            case "open":
                if let url = LivePage.external((body["u"] as? String).flatMap(URL.init(string:))) {
                    UIApplication.shared.open(url)
                }
            default:
                break
            }
        }

        /// A send or a copy from the page: only within bounds, only just after the user touched
        /// the page, and a send at most once a second.
        private func act(_ body: Any) {
            guard let action = LivePage.action(body), let touched, Date().timeIntervalSince(touched) < LivePage.gestureWindow else { return }
            if case .send = action {
                let now = Date()
                if let lastSend, now.timeIntervalSince(lastSend) < LivePage.sendInterval { return }
                lastSend = now
            }
            onAction(action)
        }

        func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
            let scheme = action.request.url?.scheme?.lowercased() ?? ""
            if action.targetFrame?.isMainFrame != false {
                // Only the page's own document; a link that got past the script goes to Safari,
                // and only on the user's own tap as Trek's script saw it: a script's `a.click()`
                // asks the same way.
                if loading, action.request.url == LivePageWall.address, action.navigationType == .other {
                    // This once: the page asking for its own address is no load of Trek's.
                    loading = false
                    return .allow
                }
                if action.navigationType == .linkActivated,
                   let touched, Date().timeIntervalSince(touched) < LivePage.gestureWindow,
                   let url = LivePage.external(action.request.url) {
                    await UIApplication.shared.open(url)
                }
                return .cancel
            }
            // Frames inside the page: only ones it made itself.
            return ["about", "blob", "data"].contains(scheme) ? .allow : .cancel
        }

        /// `target=_blank` and `window.open`: no new windows; a tapped link goes to Safari, on
        /// the user's own recent tap alone (as above).
        func webView(_ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration,
                     for action: WKNavigationAction, windowFeatures: WKWindowFeatures) -> WKWebView? {
            if action.navigationType == .linkActivated,
               let touched, Date().timeIntervalSince(touched) < LivePage.gestureWindow,
               let url = LivePage.external(action.request.url) {
                UIApplication.shared.open(url)
            }
            return nil
        }

        /// The page crashed or was let go for memory: run it again.
        func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
            // Not for ever: a page that crashes as it starts would go round and round.
            guard crashes < LivePageHealth.runsAgain else { return heard { $0.ended() } }
            crashes += 1
            load(html, theme: theme, hosts: hosts, again: true)
        }
    }
}

/// Holds the coordinator weakly for the content controller, which keeps its handlers strongly.
private final class WeakScriptHandler: NSObject, WKScriptMessageHandler, WKScriptMessageHandlerWithReply {
    weak var target: LivePageView.Coordinator?

    init(_ target: LivePageView.Coordinator) { self.target = target }

    /// `LivePageMath.channel` alone is answered.
    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) async -> (Any?, String?) {
        (target?.typeset(message.body) ?? [], nil)
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        target?.userContentController(controller, didReceive: message)
    }
}

/// The card's question about the sites its page tried to load from and the policy stopped: the
/// Mac's words and its three answers, with "Don't allow" what stands until one is tapped. Trek
/// draws it above the page and outside it: nothing in the page can cover or word it.
struct LivePageAskStrip: View {
    var hosts: [String]
    var size: CGFloat
    var answer: (LivePageSites.Answer, [String]) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(verbatim: LivePageNet.question(hosts))
                .scaledFont(size * 0.86)
                .foregroundStyle(Trek.foreground)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("page-ask")
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 8) { buttons }
                VStack(alignment: .leading, spacing: 6) { buttons }
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Trek.foreground.opacity(0.03))
        .overlay(alignment: .bottom) { Rectangle().fill(Trek.border).frame(height: 0.5) }
        .accessibilityElement(children: .contain)
    }

    @ViewBuilder private var buttons: some View {
        button("Allow once", .once, filled: true)
        button("Always allow", .always)
        button("Don’t allow", .no)
    }

    private func button(_ title: String, _ said: LivePageSites.Answer, filled: Bool = false) -> some View {
        // The answer is for the sites drawn here, however the list moves before the tap.
        Button { answer(said, hosts) } label: {
            Text(title)
                .scaledFont(size * 0.82, weight: .medium)
                .foregroundStyle(Trek.foreground)
                .lineLimit(1)
                .fixedSize()
                .padding(.horizontal, 11)
                .frame(minHeight: 32)
                .background(Trek.foreground.opacity(filled ? 0.09 : 0), in: Capsule())
                .overlay(Capsule().strokeBorder(Trek.border, lineWidth: 0.5))
                .contentShape(Capsule())
        }
        .buttonStyle(.plain)
    }
}
