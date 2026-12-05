//! Interactive artifacts: an agent's answer may hold one live HTML document in a fenced
//! `trek-html` block, which Trek runs in a sandboxed web view inline in the answer (a 3D model to
//! turn, a simulation, an explorable diagram, a tabbed report).
//!
//! Unlike `trek-viz` (inert JSON Trek draws itself), the document is code the agent wrote, and an
//! agent can be talked into things by what it reads. So it runs fenced in: served from an origin
//! of its own, under a Content-Security-Policy that lets it load only from hosts where nobody can
//! watch what's asked for (a library CDN's reviewed files, fonts: `net::OPEN_SOURCES`) and from
//! the hosts the user allowed for it (the card asks: `net::Asks`), nothing over http, from `file:`
//! or from the machine. It may not navigate away from itself: a link opens in the user's browser,
//! and only on their own click as the app saw it (`net::LinkGate`). Besides its height it can
//! tell Trek, right after the user clicked in it, that it has text to send as their next message
//! or to copy (`Action`: `trek.send`, `trek.copy`). Messages carry a per-view secret only Trek's
//! own bootstrap script knows, so the page's scripts can't speak for it.
//!
//! This module holds the parts that are plain data and text (fence and title, the document as
//! served, the theme's CSS variables, the bootstrap script, message and navigation checks); the
//! app owns the web view.

pub mod net;

use std::fmt::Write as _;

/// The fence's language: ```` ```trek-html ````.
pub const FENCE: &str = "trek-html";
/// What agents are asked to stay under.
pub const ADVISED_BYTES: usize = 200 * 1024;
/// Past this a block isn't run (it shows as code, with the reason).
pub const MAX_BYTES: usize = 512 * 1024;
/// The card's web view is the document's height, within these.
pub const MIN_HEIGHT: f32 = 160.;
pub const MAX_HEIGHT: f32 = 720.;
/// Before the document has said how tall it is.
pub const DEFAULT_HEIGHT: f32 = 360.;
/// A title longer than this is cut, with an ellipsis.
const MAX_TITLE_CHARS: usize = 80;
/// A link the page asks to open: longer is refused.
const MAX_URL_CHARS: usize = 2048;
/// A message from the page: longer is refused unread. Room for an action's text, escaped.
const MAX_MESSAGE_BYTES: usize = 16 * 1024;
/// The text of `trek.send` or `trek.copy`, in UTF-8 bytes: longer is ignored.
pub const MAX_ACTION_BYTES: usize = 4096;
/// A page sends at most one message this often (`SendGate`); more are ignored.
pub const SEND_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);
/// `trek.send` and `trek.copy` count only this soon after the user's own click or key in the page.
pub const GESTURE_WINDOW: std::time::Duration = std::time::Duration::from_secs(5);
/// What a card's "Send to iPhone" sends (`skills::MAP_CARD`): besides posting it, Trek may put
/// the thread on the user's phone.
pub const OPEN_ON_PHONE: &str = "Open this on my iPhone";

/// Told to every session while interactive artifacts are on, after the `trek-viz` note. Terse:
/// every session carries it (`instructions_stay_compact`), and the page's rules are in the skill it
/// names (`skills::TREK_HTML`), read only by an agent about to write a page.
pub const AGENT_INSTRUCTIONS: &str = "When an interactive or rich visual genuinely helps (a 3D model, a simulation, an explorable diagram, a tabbed report), add one fenced `trek-html` block, a self-contained HTML page Trek runs inline (only cdnjs loads unasked), then state its takeaway in prose; prefer `trek-viz` for simple charts. Read Trek's skill trek-html before writing one; for a map, pull request or database migration card, the skill map-card, pull-request-card or database-migration-card.";

/// Where a document may fetch KaTeX, bundled in the app (`trek_assets::assets::katex_file`), from
/// its own origin: `/_trek/katex/katex.min.js`, `auto-render.min.js`, `katex.min.css` and
/// `fonts/KaTeX_*.woff2`. A study question card draws its formulas with it, so it asks no CDN.
pub const KATEX_PATH: &str = "/_trek/katex/";

/// The policy `html` is served under, `hosts` being the sites the user allowed its page:
/// `net::study_csp` when it loads the bundled KaTeX, else `net::page_csp`.
pub fn csp_for(html: &str, hosts: &[String]) -> String {
    if html.contains(KATEX_PATH) {
        net::study_csp(hosts)
    } else {
        net::page_csp(hosts)
    }
}

/// `source`, a fenced block as Markdown found it, ends in its closing fence. An open fence runs to
/// the end of the answer, so while an agent is still writing the block its last line is code.
pub fn fence_closed(source: &str) -> bool {
    source
        .trim_end()
        .rsplit_once('\n')
        .is_some_and(|(_, last)| {
            let last = last.trim();
            last.len() >= 3 && (last.bytes().all(|b| b == b'`') || last.bytes().all(|b| b == b'~'))
        })
}

/// A stable identity for a document (FNV-1a), the same from one run to the next: what its cached
/// height and picture are kept under, and its origin's name.
pub fn content_hash(html: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in html.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// A reported content height as the card's: within `MIN_HEIGHT`..=`MAX_HEIGHT`.
pub fn clamp_height(h: f32) -> f32 {
    if h.is_finite() {
        h.clamp(MIN_HEIGHT, MAX_HEIGHT)
    } else {
        DEFAULT_HEIGHT
    }
}

/// The document's title: its `<title>`, else its first `<h1>`–`<h3>`, as text (tags dropped,
/// entities decoded, whitespace collapsed, cut at 80 characters). Works on a document still being
/// written: a title not closed yet isn't one.
pub fn title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let element = |tag: &str| -> Option<String> {
        let open = format!("<{tag}");
        let mut from = 0;
        while let Some(at) = lower[from..].find(&open).map(|i| i + from) {
            let after = lower.as_bytes().get(at + open.len()).copied();
            // `<title>` or `<title …>`, not `<titles>`.
            if matches!(after, Some(b'>' | b' ' | b'\t' | b'\n' | b'\r' | b'/')) {
                let start = at + lower[at..].find('>')? + 1;
                let end = start + lower[start..].find(&format!("</{tag}"))?;
                return Some(html.get(start..end)?.to_string());
            }
            from = at + open.len();
        }
        None
    };
    ["title", "h1", "h2", "h3"]
        .iter()
        .filter_map(|tag| element(tag))
        .map(|raw| text_of(&raw))
        .find(|t| !t.is_empty())
        .map(|t| cut(&t, MAX_TITLE_CHARS))
}

/// Markup as the text it shows: tags dropped, the common entities decoded, whitespace collapsed.
fn text_of(markup: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in markup.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    decode_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        // ';' is ASCII, so a byte position within the first 12 bytes is always a char boundary.
        let Some(end) = rest.bytes().take(12).position(|b| b == b';') else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let decoded = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "mdash" => Some('—'),
            "ndash" => Some('–'),
            "hellip" => Some('…'),
            "middot" => Some('·'),
            "times" => Some('×'),
            _ => name
                .strip_prefix("#x")
                .or_else(|| name.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out = out.trim_end().to_string();
    out.push('…');
    out
}

/// The hosts the document loads from over https, in the order it names them (at most `max`), so
/// the card can say where it reaches: "Loads from cdn.jsdelivr.net".
pub fn hosts(html: &str, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (at, _) in html.match_indices("https://") {
        let host: String = html[at + 8..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
            .collect::<String>()
            .to_ascii_lowercase();
        if host.contains('.') && !out.contains(&host) {
            out.push(host);
            if out.len() == max {
                break;
            }
        }
    }
    out
}

/// Trek's theme, as the document sees it: CSS colours (any CSS colour syntax), the UI's fonts as
/// CSS font stacks, its text size and corner radius in px.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub background: String,
    pub foreground: String,
    pub muted: String,
    pub accent: String,
    pub border: String,
    /// A raised surface: cards and panels inside the document.
    pub surface: String,
    pub positive: String,
    pub warning: String,
    pub negative: String,
    pub info: String,
    pub font: String,
    pub mono: String,
    pub font_size: f32,
    pub radius: f32,
}

/// What the theme's variables gain on Windows: its shapes and its opaque material (4 px controls,
/// 8 px cards, flat resting cards, nothing see-through), and text on a status fill that reads against
/// its bright dark-theme inks. Elsewhere it's nothing: a Mac card has many radii that no one value
/// could keep, so there (and on the phone) the fallback in each `var()` is the look, which is why a
/// page never uses these without one.
pub fn platform_vars(windows: bool) -> &'static str {
    if windows {
        ";--trek-radius-control:4px;--trek-radius-surface:8px;--trek-radius-pill:4px;--trek-panel:var(--trek-bg);--trek-panel-alpha:100%;--trek-card-shadow:none;--trek-button-min-height:28px;--trek-band:color-mix(in srgb,var(--trek-fg) 5%,transparent);--trek-on-status:var(--trek-bg)"
    } else {
        ""
    }
}

/// The theme as the stylesheet Trek puts first in the document: the variables on `:root`, its
/// `color-scheme`, and quiet defaults (transparent page, Trek's font and colours, no body margin)
/// under `:where()`, so any rule the document has wins over them.
pub fn theme_css(theme: &Theme) -> String {
    let scheme = if theme.dark { "dark" } else { "light" };
    let mut css = String::new();
    let _ = write!(
        css,
        ":root{{color-scheme:{scheme};--trek-bg:{};--trek-fg:{};--trek-muted:{};--trek-accent:{};--trek-border:{};--trek-surface:{};--trek-positive:{};--trek-warning:{};--trek-negative:{};--trek-info:{};--trek-font:{};--trek-mono:{};--trek-font-size:{}px;--trek-radius:{}px{}}}",
        theme.background,
        theme.foreground,
        theme.muted,
        theme.accent,
        theme.border,
        theme.surface,
        theme.positive,
        theme.warning,
        theme.negative,
        theme.info,
        theme.font,
        theme.mono,
        theme.font_size,
        theme.radius,
        platform_vars(cfg!(windows)),
    );
    css.push_str(":where(html){background:transparent}");
    css.push_str(":where(body){margin:0;padding:12px 16px 16px;background:transparent;color:var(--trek-fg);font-family:var(--trek-font);font-size:var(--trek-font-size);line-height:1.5;-webkit-font-smoothing:antialiased}");
    css.push_str(
        ":where(a){color:var(--trek-accent)}:where(code,pre,kbd){font-family:var(--trek-mono)}",
    );
    css.push_str("::-webkit-scrollbar{width:8px;height:8px}::-webkit-scrollbar-thumb{background:var(--trek-border);border-radius:4px}::-webkit-scrollbar-track{background:transparent}");
    css
}

/// The id of the stylesheet `document` puts the theme in.
pub const THEME_STYLE_ID: &str = "trek-theme";

/// A script that swaps the document's theme for `css` (`theme_css`) in place: a theme switch
/// reaches a running artifact without reloading it.
pub fn theme_update_script(css: &str) -> String {
    let quoted = serde_json::Value::String(css.to_string()).to_string();
    format!(
        "(()=>{{let s=document.getElementById('{THEME_STYLE_ID}');if(!s){{s=document.createElement('style');s.id='{THEME_STYLE_ID}';(document.head||document.documentElement).prepend(s);}}s.textContent={quoted};}})();"
    )
}

/// The document as it's served: `html` with Trek's head first (charset, the CSP again — the
/// response carries it too —, that it sends no referrer, viewport and the theme's stylesheet,
/// `theme_css`), so the document's own styles come after and win. A fragment (no
/// `<html>` or `<head>`) is made a whole document with it as the body.
pub fn document(html: &str, theme_css: &str) -> String {
    document_with(html, theme_css, &net::page_csp(&[]))
}

/// What a note's video plays under: nothing runs, nothing loads but the file Trek serves it.
pub const VIDEO_CSP: &str = "default-src 'none'; media-src 'self'; style-src 'unsafe-inline'; form-action 'none'; object-src 'none'; base-uri 'none'";

/// Where a video's file is served from, in its own document.
pub const MEDIA_PATH: &str = "/media";

/// The page a note's video plays in: the engine's own player, still until played, as wide as
/// the card and as tall as the video (`MAX_HEIGHT` at most; it fits inside that). It never
/// scrolls and shows no scroll bar: a few pixels' difference between the card and the page (a
/// height that hasn't caught up) would otherwise put a bar on it as a wheel passes over, and the
/// picture a card shows while something covers it (`snapshot`) would keep that bar, a white strip
/// down its edge, until the card was live again.
pub const VIDEO_HTML: &str = "<style>html,body{margin:0;background:transparent;overflow:hidden}::-webkit-scrollbar{display:none}video{display:block;width:100%;height:auto;max-height:720px;background:#000;object-fit:contain}</style><video src=\"/media#t=0.001\" controls controlslist=\"nodownload\" disablepictureinpicture preload=\"metadata\" playsinline></video>";

/// What a video from the web plays under: as `VIDEO_CSP`, its media from https only. The page is
/// Trek's own and runs nothing; where its one address goes is the user's to allow first (the
/// card asks before it loads: a link an agent wrote can carry anything in it).
pub const REMOTE_VIDEO_CSP: &str = "default-src 'none'; media-src https:; style-src 'unsafe-inline'; form-action 'none'; object-src 'none'; base-uri 'none'";

/// The page a video from the web (`url`, an https link `media::remote_video` took) plays in: as
/// `VIDEO_HTML`, from there.
pub fn remote_video_html(url: &str) -> String {
    let src = if url.contains('#') {
        url.to_string()
    } else {
        format!("{url}#t=0.001")
    };
    let escaped = src
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    VIDEO_HTML.replacen(
        &format!("src=\"{MEDIA_PATH}#t=0.001\""),
        &format!("src=\"{escaped}\""),
        1,
    )
}

/// A script that takes a video's page to `secs` and plays it (a frame clicked in the strip under
/// it), once it knows how long the video is.
pub fn seek_script(secs: f64) -> String {
    let t = if secs.is_finite() { secs.max(0.) } else { 0. };
    format!(
        "(()=>{{const v=document.querySelector('video');if(!v)return;const go=()=>{{v.currentTime={t:.3};v.play().catch(()=>{{}});}};if(v.readyState>=1)go();else v.addEventListener('loadedmetadata',go,{{once:true}});}})();"
    )
}

/// `document` under another policy (`csp`).
pub fn document_with(html: &str, theme_css: &str, csp: &str) -> String {
    let ours = format!(
        "<meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"{csp}\"><meta name=\"referrer\" content=\"no-referrer\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><style id=\"{THEME_STYLE_ID}\">{}</style>",
        theme_css.replace("</", "<\\/")
    );
    let lower = html.to_ascii_lowercase();
    let tag_end = |tag: &str| -> Option<usize> {
        let open = format!("<{tag}");
        let mut from = 0;
        while let Some(at) = lower[from..].find(&open).map(|i| i + from) {
            let after = lower.as_bytes().get(at + open.len()).copied();
            if matches!(after, Some(b'>' | b' ' | b'\t' | b'\n' | b'\r')) {
                return lower[at..].find('>').map(|i| at + i + 1);
            }
            from = at + open.len();
        }
        None
    };
    if let Some(end) = tag_end("head") {
        format!("{}{ours}{}", &html[..end], &html[end..])
    } else if let Some(end) = tag_end("html") {
        format!("{}<head>{ours}</head>{}", &html[..end], &html[end..])
    } else {
        format!("<!doctype html><html><head>{ours}</head><body>{html}</body></html>")
    }
}

/// The script Trek runs first in the document (before any of its own), with `nonce`, the view's
/// secret. It holds on to the native message channel before the page can touch it and reports,
/// tagged with the secret: the content's height as it changes (`h`, debounced to a frame), that
/// the page took the pointer or the keys (`focus`, so Trek's shortcuts stand aside), an Esc the
/// page didn't use (`esc`, so the keys go back to Trek), a load the page's policy stopped
/// (`blocked`, so the card can ask about its host), and a wheel it had no use for (`w`, so the
/// answer scrolls on past it). It also gives the page `trek.send` and `trek.copy` (`ACTIONS_JS`),
/// heard only within `GESTURE_WINDOW` of the user's own click or key.
///
/// It says nothing about links: a link the user clicks navigates, the app refuses the navigation
/// and opens the address itself if it saw the click (`net::LinkGate`). And it takes WebRTC's
/// constructors off the page before any of its scripts run: a peer connection asks whatever
/// server it's told to, and no policy directive stops it in WebKit (the app turns WebRTC off in
/// the view as well, where the engine lets it).
pub fn bootstrap(nonce: &str) -> String {
    bootstrap_with(nonce, &Extras::default())
}

/// What a page in a thread gets besides `trek.send` and `trek.copy` (the Mac's; the phone's
/// page has neither).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Extras {
    /// `trek.replies`: what the user sent in the thread after the answer holding the page, up to
    /// the next answer with a page of its own, oldest first (at most `MAX_REPLIES`, each at most
    /// `MAX_ACTION_BYTES`), so a page drawn again (scrolled back to, the app opened again) can
    /// show what was already answered in it.
    pub replies: Vec<String>,
    /// `trek.canDictate`: Trek can take dictation here, so `trek.dictate(on)` (Trek's own, the
    /// composer's) is worth offering. What's heard comes back as `trekdictation` events
    /// (`dictation_event`).
    pub can_dictate: bool,
    /// A video's page: where its video was (seconds) when its card last had a view, so a view
    /// made again (the card scrolled away and back) shows the same picture, still, not the
    /// video's start.
    pub video_at: Option<f64>,
    /// `trek.kept`: what the page last handed `trek.keep(text)` (at most `MAX_KEPT_BYTES`), or
    /// null. A page's view goes when its card scrolls far away or another thread shows, and is
    /// made again later: a page that keeps what was typed into it this way opens with it still
    /// there. Kept while Trek runs, by document.
    pub kept: Option<String>,
    /// `trek.inThread`: the page is in a thread's answer, so `trek.send` has somewhere to go. A
    /// page of its own (a book's chapter) has `trek.send` too, and it only says so.
    pub in_thread: bool,
}

/// The most a page may keep with `trek.keep`.
pub const MAX_KEPT_BYTES: usize = 16 * 1024;

/// The most replies a page is handed (`Extras::replies`).
pub const MAX_REPLIES: usize = 20;

/// `bootstrap`, with `extras` for the page to read.
pub fn bootstrap_with(nonce: &str, extras: &Extras) -> String {
    let replies: Vec<&str> = extras
        .replies
        .iter()
        .filter(|r| r.len() <= MAX_ACTION_BYTES)
        .take(MAX_REPLIES)
        .map(String::as_str)
        .collect();
    let replies = serde_json::to_string(&replies)
        .unwrap_or_else(|_| "[]".into())
        // In a script (the bootstrap is one), nothing may end it.
        .replace("</", "<\\/");
    BOOTSTRAP
        .replace("__ACTIONS__", ACTIONS_JS)
        .replace("__REPLIES__", &replies)
        .replace(
            "__DICTATE__",
            if extras.can_dictate { "true" } else { "false" },
        )
        .replace(
            "__IN_THREAD__",
            if extras.in_thread { "true" } else { "false" },
        )
        .replace(
            "__KEPT__",
            &match extras.kept.as_deref() {
                Some(k) if k.len() <= MAX_KEPT_BYTES => serde_json::to_string(k)
                    .unwrap_or_else(|_| "null".into())
                    .replace("</", "<\\/"),
                _ => "null".to_string(),
            },
        )
        .replace(
            "__VIDEO_AT__",
            &match extras.video_at {
                Some(t) if t.is_finite() && t > 0. => format!("{t:.3}"),
                _ => "0".to_string(),
            },
        )
        .replace("__MAX_KEPT__", &(MAX_KEPT_BYTES / 4).to_string())
        .replace("__NONCE__", nonce)
}

/// What a dictation the page started (`trek.dictate`) is doing, for the page: a `trekdictation`
/// event on its window whose `detail` is `{state, text, error}`. `state`: `"asking"` (the
/// system is asked for the mic), `"listening"` (`text`: heard so far, revised as it goes),
/// `"finishing"` (the mic is off, the last words settling), `"done"` (`text`: what was said, to
/// keep) or `"idle"` (it ended with nothing to keep; `error` says why, if it failed).
pub fn dictation_event(state: &str, text: &str, error: Option<&str>) -> String {
    let detail = serde_json::json!({ "state": state, "text": text, "error": error });
    format!(
        "window.dispatchEvent(new CustomEvent('trekdictation',{{detail:{}}}));",
        detail.to_string().replace("</", "<\\/")
    )
}

/// The page's `trek.send(text)` and `trek.copy(text)`, as a function of `post` (how a message
/// reaches Trek) and `live` (whether the user just clicked or typed in the page). Both platforms
/// run this same text: the Mac inside its bootstrap, the phone in the page's own world
/// (`ios/Trek/Views/LivePage.swift`, `the_phone_runs_the_same_page_helper`). Each returns whether
/// the message went: not for text that is blank, over `MAX_ACTION_BYTES` or holds control
/// characters (other than tab and line breaks), nor a second send within `SEND_INTERVAL`. Trek
/// checks the text and the rate again (`parse_action`, `SendGate`). The click rule holds because
/// the helper reads a clock it took before the page's scripts ran and `post` carries a secret
/// those scripts can't read (`the_page_cannot_act_without_a_click`).
pub const ACTIONS_JS: &str = r#"((post, live, more) => {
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
})"#;

const BOOTSTRAP: &str = r#"(() => {
  if (window.__trekArtifact) return;
  Object.defineProperty(window, '__trekArtifact', { value: true });
  const N = '__NONCE__';
  const wk = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.ipc;
  const wv = window.chrome && window.chrome.webview;
  const raw = wk ? wk.postMessage.bind(wk) : wv ? wv.postMessage.bind(wv) : null;
  const str = JSON.stringify.bind(JSON);
  // Everything the page can replace or write to (`Date`, `Object.prototype`…) is taken or avoided
  // here, before its scripts run. A message is built on an object with no prototype, so no setter
  // or `toJSON` the page puts on `Object.prototype` ever sees the secret.
  const now = Date.now.bind(Date);
  const make = Object.create, own = Object.keys;
  const post = (o) => {
    if (!raw) return;
    const m = make(null);
    m.n = N;
    const ks = own(o);
    for (let i = 0; i < ks.length; i++) m[ks[i]] = o[ks[i]];
    try { raw(str(m)); } catch (_) {}
  };
  // `trek.send` and `trek.copy`, only just after the user's own click or key, by a clock the page
  // can't set.
  let touched = 0;
  const touch = (e) => { if (e.isTrusted) touched = now(); };
  window.addEventListener('pointerup', touch, true);
  window.addEventListener('keydown', touch, true);
  const live = () => now() - touched < 5000;
  // What the page reads besides (`Extras`): what was sent after it, and Trek's dictation, which
  // starts (or stops) only just after the user's own click, as a send does.
  const replies = Object.freeze(__REPLIES__);
  const dictate = (on) => { if (!live()) return false; post({ t: 'dictate', on: !!on }); return true; };
  // `trek.keep(text)`: Trek holds on to `text` for this page and hands it back as `trek.kept`
  // when the page is drawn again. It changes nothing outside the page, so it needs no click.
  const kept = __KEPT__;
  const keep = (text) => { if (typeof text !== 'string' || text.length > __MAX_KEPT__) return false; post({ t: 'keep', text }); return true; };
  (__ACTIONS__)(post, live, { replies, canDictate: __DICTATE__, inThread: __IN_THREAD__, dictate, kept, keep });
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
  // A video's page (Trek's own player): where it is, as it plays, stops or is moved (`vt`), and
  // that its picture is on show (`vr`): at once, or first taken back to where it was (`AT`).
  const AT = __VIDEO_AT__;
  const video = () => {
    let v = null;
    try { v = document.querySelector('body > video'); } catch (_) {}
    if (!v) return;
    let told = 0, ready = false;
    const at = () => { const t = v.currentTime; if (typeof t === 'number' && t >= 0) post({ t: 'vt', v: t }); };
    const shown = () => { if (!ready) { ready = true; post({ t: 'vr' }); } };
    v.addEventListener('timeupdate', () => { const n = now(); if (ready && n - told >= 500) { told = n; at(); } });
    for (const e of ['pause', 'seeked', 'ended']) v.addEventListener(e, () => { if (ready) at(); });
    const back = () => {
      if (!(AT > 0)) return shown();
      v.addEventListener('seeked', shown, { once: true });
      try { v.currentTime = AT; } catch (_) { shown(); }
    };
    const first = () => { if (v.readyState >= 2) back(); else v.addEventListener('loadeddata', back, { once: true }); };
    if (AT > 0 && v.readyState < 1) v.addEventListener('loadedmetadata', () => { try { v.currentTime = AT; } catch (_) {} first(); }, { once: true });
    else first();
    v.addEventListener('error', shown, { once: true });
  };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', video); else video();
  let focused = false;
  const took = (e) => { if (e.isTrusted && !focused) { focused = true; post({ t: 'focus' }); } };
  window.addEventListener('pointerdown', took, true);
  window.addEventListener('focus', took);
  window.addEventListener('blur', () => { focused = false; });
  window.addEventListener('keydown', (e) => { if (e.isTrusted && e.key === 'Escape' && !e.defaultPrevented) { focused = false; post({ t: 'esc' }); } });
  // A wheel the page has no use for (nothing in it scrolls that way, and no script took it)
  // scrolls the answer around it, as a frame in a page would.
  const scrolls = (el, dx, dy) => {
    const can = (e, x, y) => (y && (y < 0 ? e.scrollTop > 0 : e.scrollTop + e.clientHeight < e.scrollHeight - 1)) || (x && (x < 0 ? e.scrollLeft > 0 : e.scrollLeft + e.clientWidth < e.scrollWidth - 1));
    for (let e = el; e && e.nodeType === 1 && e !== document.documentElement && e !== document.body; e = e.parentElement) {
      const s = getComputedStyle(e);
      if (/(auto|scroll)/.test(s.overflowY + s.overflowX) && can(e, dx, dy)) return true;
    }
    return can(document.scrollingElement || document.documentElement, dx, dy);
  };
  window.addEventListener('wheel', (e) => {
    if (!e.isTrusted || e.defaultPrevented || e.ctrlKey) return;
    const k = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? innerHeight : 1;
    const dx = e.deltaX * k, dy = e.deltaY * k;
    if (!scrolls(e.target, dx, dy)) post({ t: 'w', x: dx, y: dy });
  }, { passive: true });
  // A load the policy stopped, as the engine reports it (a report the page makes up isn't
  // trusted): the card asks the user about its host. Each site once, a few dozen sites a page.
  let reports = 0;
  const reported = make(null);
  document.addEventListener('securitypolicyviolation', (e) => {
    if (!e.isTrusted || reports >= 40) return;
    const u = e.blockedURI;
    if (typeof u !== 'string' || u.length > 2048 || !/^(https|wss):\/\/[^\/?#]/.test(u)) return;
    const site = /^[a-z]+:\/\/[^\/?#]*/.exec(u)[0];
    if (reported[site]) return;
    reported[site] = true;
    reports++;
    post({ t: 'blocked', u });
  }, true);
  // No WebRTC: a peer connection reaches any server it's given, past the policy.
  for (const name of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'RTCDataChannel', 'RTCIceTransport', 'RTCSctpTransport', 'RTCDtlsTransport']) {
    try { Object.defineProperty(window, name, { value: undefined, configurable: false, writable: false }); } catch (_) {}
  }
})();"#;

/// What the page told Trek (`bootstrap`), once checked.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// Its content's height, in CSS px (not yet clamped: `clamp_height`).
    Height(f32),
    /// It took the pointer or the keys.
    Focus,
    /// Esc, which it didn't use.
    Escape,
    /// The page's policy stopped a load from this address (https or wss, at most 2 KB; the
    /// host is read by `net::host_of`), as the engine reported it.
    Blocked(String),
    /// A wheel the page didn't use, in CSS px (positive: right, down), for the answer around it.
    Wheel(f32, f32),
    /// `trek.dictate(on)`: start Trek's dictation into the page (`true`), or end the take
    /// (`false`). What's heard goes back to the page (`dictation_event`).
    Dictate(bool),
    /// A video's page: where its video is now, in seconds.
    VideoAt(f64),
    /// A video's page: its picture is on show (taken back to where it was, if it was anywhere).
    VideoReady,
    /// `trek.keep(text)`: hold on to `text` for the page (`Extras::kept`).
    Keep(String),
}

/// `body`, a message from the page, if it's one Trek's bootstrap sent with `nonce` and says
/// something Trek listens to, within bounds. Anything else (no or the wrong secret, an unknown
/// type, a height that isn't a sane number) is `None`. No message opens a link: that's the app's
/// to do, on a click it saw itself (`net::LinkGate`).
pub fn parse_message(body: &str, nonce: &str) -> Option<Message> {
    if body.len() > MAX_MESSAGE_BYTES || nonce.is_empty() {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let object = value.as_object()?;
    if object.get("n")?.as_str()? != nonce {
        return None;
    }
    match object.get("t")?.as_str()? {
        "h" => {
            let h = object.get("v")?.as_f64()?;
            (h.is_finite() && h > 0. && h <= 1_000_000.).then_some(Message::Height(h as f32))
        }
        "focus" => Some(Message::Focus),
        "esc" => Some(Message::Escape),
        "blocked" => {
            let url = object.get("u")?.as_str()?;
            (url.len() <= MAX_URL_CHARS && !url.chars().any(|c| c.is_control()))
                .then(|| Message::Blocked(url.to_string()))
        }
        "w" => {
            let (x, y) = (object.get("x")?.as_f64()?, object.get("y")?.as_f64()?);
            (x.is_finite() && y.is_finite() && x.abs() <= 10_000. && y.abs() <= 10_000.)
                .then_some(Message::Wheel(x as f32, y as f32))
        }
        "dictate" => Some(Message::Dictate(object.get("on")?.as_bool()?)),
        "vt" => {
            let t = object.get("v")?.as_f64()?;
            (t.is_finite() && (0. ..=1_000_000.).contains(&t)).then_some(Message::VideoAt(t))
        }
        "vr" => Some(Message::VideoReady),
        "keep" => {
            let text = object.get("text")?.as_str()?;
            (text.len() <= MAX_KEPT_BYTES).then(|| Message::Keep(text.to_string()))
        }
        _ => None,
    }
}

/// What the page asked Trek to do with some text (`ACTIONS_JS`), once checked (`parse_action`).
/// Kept apart from `Message`: a handler that doesn't take them yet goes on ignoring them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// `trek.send(text)`: post `text` (trimmed) as the user's next message in the card's thread,
    /// marked as from the card. At most one per `SEND_INTERVAL` per page (`SendGate`).
    Send(String),
    /// `trek.copy(text)`: put `text` on the clipboard, as it is.
    Copy(String),
}

/// `body`, a message from the page, if it's an action Trek's bootstrap sent with `nonce`:
/// `{"t":"send"|"copy","text":…}` whose text passes `action_text`. Anything else is `None`
/// (`parse_message` reads the rest, and ignores these).
pub fn parse_action(body: &str, nonce: &str) -> Option<Action> {
    if body.len() > MAX_MESSAGE_BYTES || nonce.is_empty() {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let object = value.as_object()?;
    if object.get("n")?.as_str()? != nonce {
        return None;
    }
    let text = action_text(object.get("text")?.as_str()?)?;
    match object.get("t")?.as_str()? {
        "send" => Some(Action::Send(text.trim().to_string())),
        "copy" => Some(Action::Copy(text.to_string())),
        _ => None,
    }
}

/// `text` if a page may send or copy it: not blank, at most `MAX_ACTION_BYTES`, and no control
/// characters but tab, `\n` and `\r`.
pub fn action_text(text: &str) -> Option<&str> {
    let fits = !text.trim().is_empty()
        && text.len() <= MAX_ACTION_BYTES
        && !text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'));
    fits.then_some(text)
}

/// One page's sends, at most one per `SEND_INTERVAL`: a page that loops on `trek.send` (or a
/// user clicking fast) reaches the thread once a second at most.
#[derive(Debug, Clone, Default)]
pub struct SendGate {
    last: Option<std::time::Instant>,
}

impl SendGate {
    /// Whether a send at `now` may go; if so it counts.
    pub fn allow(&mut self, now: std::time::Instant) -> bool {
        if self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) < SEND_INTERVAL)
        {
            return false;
        }
        self.last = Some(now);
        true
    }
}

/// `url` if it's one to hand the user's browser (or mail app): http, https or mailto, no longer
/// than 2 KB, with nothing in it a URL can't hold.
pub fn external(url: &str) -> Option<String> {
    let url = url.trim();
    if url.is_empty()
        || url.len() > MAX_URL_CHARS
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return None;
    }
    let lower = url.to_ascii_lowercase();
    let ok = (lower.starts_with("https://") || lower.starts_with("http://"))
        && url.len() > lower.find("://")? + 3
        || lower.starts_with("mailto:") && url.len() > 7;
    ok.then(|| url.to_string())
}

/// The scheme a document is served under. WebView2 can't load a custom scheme, so on Windows wry
/// serves `trek-artifact://<host>/` as `http://trek-artifact.<host>/` and answers every request
/// there itself (`origin`).
pub const SCHEME: &str = "trek-artifact";

/// The origin the document with `hash` is served from, as the view addresses it: its own, so no
/// two artifacts share storage or a security origin. `windows`: in WebView2's form.
pub fn origin(hash: u64, windows: bool) -> String {
    if windows {
        format!("http://{SCHEME}.a{hash:016x}")
    } else {
        format!("{SCHEME}://a{hash:016x}")
    }
}

/// Whether a frame may go to `url` given the document's `origin`: only to itself (its first
/// load, a reload, a `#fragment`), or to a frame the page writes itself (`about:blank`,
/// `about:srcdoc`: both keep the page's policy). Everything else stays where it is, a `blob:`
/// or `data:` document too (what policy one runs under differs by engine); the address goes to
/// the user's browser if they clicked for it (`net::LinkGate`).
pub fn navigation_allowed(url: &str, origin: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let origin = origin.to_ascii_lowercase();
    lower
        .strip_prefix(&origin)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '#', '?']))
        || lower == "about:blank"
        || lower == "about:srcdoc"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ampersand_before_wide_characters_is_not_an_entity() {
        assert_eq!(
            title("<h1>Supply & Demand: ✓ done</h1>").as_deref(),
            Some("Supply & Demand: ✓ done")
        );
        assert_eq!(
            title("<title>Tom & Jerry — 日本語 ✓</title>").as_deref(),
            Some("Tom & Jerry — 日本語 ✓")
        );
        assert_eq!(
            decode_entities("a &amp; b &mdash; &#x2713;; &日本語日本語"),
            "a & b — ✓; &日本語日本語"
        );
    }

    fn theme() -> Theme {
        Theme {
            dark: true,
            background: "rgba(10,10,12,1.000)".into(),
            foreground: "rgba(240,240,240,1.000)".into(),
            muted: "rgba(150,150,150,1.000)".into(),
            accent: "rgba(255,106,61,1.000)".into(),
            border: "rgba(255,255,255,0.100)".into(),
            surface: "rgba(255,255,255,0.035)".into(),
            positive: "#3c9".into(),
            warning: "#fb3".into(),
            negative: "#f44".into(),
            info: "#4af".into(),
            font: "-apple-system, \"Segoe UI\", system-ui, sans-serif".into(),
            mono: "ui-monospace, Menlo, monospace".into(),
            font_size: 14.5,
            radius: 8.,
        }
    }

    #[test]
    fn a_notes_video_plays_under_a_policy_that_allows_its_own_file_and_nothing_else() {
        assert!(
            VIDEO_CSP.contains("media-src 'self'") && VIDEO_CSP.starts_with("default-src 'none'")
        );
        assert!(
            !VIDEO_CSP.contains("script-src")
                && !VIDEO_CSP.contains("https:")
                && !VIDEO_CSP.contains("connect-src")
        );
        let doc = document_with(VIDEO_HTML, "", VIDEO_CSP);
        assert!(
            doc.contains(&format!("content=\"{VIDEO_CSP}\"")) && !doc.contains(&net::page_csp(&[]))
        );
        assert!(VIDEO_HTML.contains(&format!("src=\"{MEDIA_PATH}")));
        assert!(
            VIDEO_HTML.contains("overflow:hidden")
                && VIDEO_HTML.contains("::-webkit-scrollbar{display:none}"),
            "a video's page never scrolls or shows a bar"
        );
        let remote = remote_video_html("https://cdn.example.com/a.mp4?x=1&y=\"2");
        assert!(
            remote.contains("src=\"https://cdn.example.com/a.mp4?x=1&amp;y=&quot;2#t=0.001\""),
            "{remote}"
        );
        assert!(!remote.contains(MEDIA_PATH));
        assert!(
            REMOTE_VIDEO_CSP.contains("media-src https:")
                && !REMOTE_VIDEO_CSP.contains("script-src")
        );
        assert!(seek_script(12.5).contains("currentTime=12.500"));
        assert!(seek_script(f64::NAN).contains("currentTime=0.000"));
    }

    #[test]
    fn a_fence_is_closed_only_by_its_closing_line() {
        assert!(fence_closed("```trek-html\n<p>hi</p>\n```"));
        assert!(fence_closed("```trek-html\n<p>hi</p>\n```\n"));
        assert!(fence_closed("````trek-html\n<p>hi</p>\n````"));
        assert!(fence_closed("~~~trek-html\n<p>hi</p>\n~~~"));
        assert!(!fence_closed("```trek-html\n<p>hi</p>"), "still streaming");
        assert!(
            !fence_closed("```trek-html\n<p>hi</p>\n``"),
            "two backticks aren't a fence"
        );
        assert!(
            !fence_closed("```trek-html\n<pre>```</pre>"),
            "backticks inside a line aren't its end"
        );
        assert!(!fence_closed("```trek-html"), "the opening line alone");
    }

    #[test]
    fn the_title_is_the_title_else_the_first_heading() {
        assert_eq!(
            title("<html><head><title>Desk &amp; clamp</title></head></html>").as_deref(),
            Some("Desk & clamp")
        );
        assert_eq!(
            title("<TITLE lang=en>\n  Plan  <b>B</b>\n</TITLE>").as_deref(),
            Some("Plan B")
        );
        assert_eq!(title("<style>h1{}</style><h1 class=\"x\">World &amp; the <em>Hunt</em></h1><h2>Later</h2>").as_deref(), Some("World & the Hunt"));
        assert_eq!(
            title("<title></title><h2>From the heading</h2>").as_deref(),
            Some("From the heading"),
            "an empty title isn't one"
        );
        assert_eq!(title("<titles>no</titles><p>none</p>"), None);
        assert_eq!(title("<title>Still being writ"), None, "not closed yet");
        assert_eq!(
            title("<h1>&#x2014; &#8212; &hellip; &bogus;</h1>").as_deref(),
            Some("— — … &bogus;")
        );
        let long = format!("<title>{}</title>", "word ".repeat(40));
        let t = title(&long).unwrap();
        assert!(t.chars().count() <= 80 && t.ends_with('…'), "{t}");
    }

    #[test]
    fn heights_are_clamped_to_the_cards_range() {
        assert_eq!(clamp_height(40.), MIN_HEIGHT);
        assert_eq!(clamp_height(400.), 400.);
        assert_eq!(clamp_height(9000.), MAX_HEIGHT);
        assert_eq!(clamp_height(f32::NAN), DEFAULT_HEIGHT);
    }

    #[test]
    fn only_the_bootstraps_messages_are_heard_and_only_within_bounds() {
        let n = "3f9a";
        assert_eq!(
            parse_message(r#"{"n":"3f9a","t":"h","v":412.5}"#, n),
            Some(Message::Height(412.5))
        );
        assert_eq!(
            parse_message(r#"{"n":"3f9a","t":"focus"}"#, n),
            Some(Message::Focus)
        );
        assert_eq!(
            parse_message(r#"{"n":"3f9a","t":"esc"}"#, n),
            Some(Message::Escape)
        );
        assert_eq!(
            parse_message(
                r#"{"n":"3f9a","t":"blocked","u":"https://cdn.jsdelivr.net/npm/three"}"#,
                n
            ),
            Some(Message::Blocked(
                "https://cdn.jsdelivr.net/npm/three".into()
            ))
        );
        // No message opens a link, whoever sends it: the page shares the bootstrap's world, so
        // what's said from there is no proof of a click (`net::LinkGate` wants the app's own).
        assert_eq!(
            parse_message(
                r#"{"n":"3f9a","t":"open","u":"https://threejs.org/docs"}"#,
                n
            ),
            None
        );
        assert_eq!(
            parse_message(r#"{"n":"3f9a","t":"w","x":0,"y":-120.5}"#, n),
            Some(Message::Wheel(0., -120.5))
        );
        assert_eq!(
            parse_message(r#"{"n":"3f9a","t":"w","x":0,"y":1e9}"#, n),
            None,
            "no wheel that big"
        );
        assert_eq!(parse_message(r#"{"n":"3f9a","t":"w","y":5}"#, n), None);
        assert_eq!(
            parse_message(r#"{"n":"3f9a","t":"dictate","on":true}"#, n),
            Some(Message::Dictate(true))
        );
        assert_eq!(
            parse_message(r#"{"n":"3f9a","t":"dictate","on":false}"#, n),
            Some(Message::Dictate(false))
        );
        assert_eq!(
            parse_message(r#"{"n":"3f9a","t":"dictate","on":1}"#, n),
            None
        );
        assert_eq!(
            parse_message(r#"{"n":"x","t":"dictate","on":true}"#, n),
            None
        );
        // Without the secret, or with another, nothing is heard: the page's own scripts can't
        // speak for the bootstrap.
        assert_eq!(parse_message(r#"{"t":"h","v":412}"#, n), None);
        assert_eq!(parse_message(r#"{"n":"0000","t":"h","v":412}"#, n), None);
        assert_eq!(parse_message(r#"{"n":"","t":"h","v":412}"#, ""), None);
        // Heights that aren't sane numbers.
        for bad in [r#""400""#, "-1", "0", "1e300", "null", "true"] {
            assert_eq!(
                parse_message(&format!(r#"{{"n":"3f9a","t":"h","v":{bad}}}"#), n),
                None,
                "{bad}"
            );
        }
        assert_eq!(parse_message(r#"{"n":"3f9a","t":"h"}"#, n), None);
        // Things Trek doesn't listen to.
        assert_eq!(
            parse_message(r#"{"n":"3f9a","t":"eval","v":"rm -rf"}"#, n),
            None
        );
        assert_eq!(
            parse_message(r#"{"n":"3f9a","t":"blocked","u":"https://a.b/\u0000"}"#, n),
            None
        );
        assert_eq!(
            parse_message(r#"{"n":"3f9a","t":"blocked","u":7}"#, n),
            None
        );
        let long = format!(
            r#"{{"n":"3f9a","t":"blocked","u":"https://a.example.com/{}"}}"#,
            "x".repeat(MAX_URL_CHARS)
        );
        assert_eq!(parse_message(&long, n), None);
        assert_eq!(parse_message("not json", n), None);
        assert_eq!(parse_message(r#"["n","3f9a"]"#, n), None);
        let huge = format!(
            r#"{{"n":"3f9a","t":"focus","pad":"{}"}}"#,
            "x".repeat(MAX_MESSAGE_BYTES)
        );
        assert_eq!(parse_message(&huge, n), None, "too long to read");
    }

    #[test]
    fn a_page_may_send_or_copy_text_and_nothing_else() {
        let n = "3f9a";
        assert_eq!(
            parse_action(
                r#"{"n":"3f9a","t":"send","text":"  Resolve auth.ts: keep mine \n"}"#,
                n
            ),
            Some(Action::Send("Resolve auth.ts: keep mine".into()))
        );
        assert_eq!(
            parse_action(r#"{"n":"3f9a","t":"copy","text":"  let x = 1;\n"}"#, n),
            Some(Action::Copy("  let x = 1;\n".into())),
            "a copy is kept as it is"
        );
        assert_eq!(
            parse_action(r#"{"n":"3f9a","t":"send","text":"Ein Café\tdraußen"}"#, n),
            Some(Action::Send("Ein Café\tdraußen".into()))
        );
        // The other messages aren't actions, and actions aren't other messages: a handler that
        // reads only `parse_message` ignores them.
        assert_eq!(parse_action(r#"{"n":"3f9a","t":"h","v":412}"#, n), None);
        assert_eq!(
            parse_message(r#"{"n":"3f9a","t":"send","text":"Apply the migration"}"#, n),
            None
        );
        // Without the secret, or with another.
        assert_eq!(parse_action(r#"{"t":"send","text":"hi"}"#, n), None);
        assert_eq!(
            parse_action(r#"{"n":"0000","t":"send","text":"hi"}"#, n),
            None
        );
        assert_eq!(parse_action(r#"{"n":"","t":"send","text":"hi"}"#, ""), None);
        // Blank, not text, or with control characters.
        for bad in [
            r#""""#,
            r#""  \n ""#,
            "42",
            "null",
            r#"["hi"]"#,
            r#""a\u0000b""#,
            r#""a\u001bb""#,
            r#""a\u0085b""#,
        ] {
            assert_eq!(
                parse_action(&format!(r#"{{"n":"3f9a","t":"send","text":{bad}}}"#), n),
                None,
                "{bad}"
            );
        }
        assert_eq!(parse_action(r#"{"n":"3f9a","t":"send"}"#, n), None);
        assert_eq!(
            parse_action(r#"{"n":"3f9a","t":"run","text":"rm -rf /"}"#, n),
            None
        );
        // 4 KiB of text, in bytes, and no more.
        let most = "é".repeat(MAX_ACTION_BYTES / 2);
        assert_eq!(
            parse_action(&format!(r#"{{"n":"3f9a","t":"copy","text":"{most}"}}"#), n),
            Some(Action::Copy(most.clone()))
        );
        assert_eq!(
            parse_action(&format!(r#"{{"n":"3f9a","t":"copy","text":"{most}x"}}"#), n),
            None
        );
        // Escaped, the message is longer than its text, and still read.
        let quoted = r#"\""#.repeat(MAX_ACTION_BYTES);
        assert!(
            matches!(parse_action(&format!(r#"{{"n":"3f9a","t":"copy","text":"{quoted}"}}"#), n), Some(Action::Copy(t)) if t.len() == MAX_ACTION_BYTES)
        );
    }

    #[test]
    fn a_page_sends_at_most_once_a_second() {
        let t0 = std::time::Instant::now();
        let mut gate = SendGate::default();
        assert!(gate.allow(t0));
        assert!(!gate.allow(t0 + std::time::Duration::from_millis(400)));
        assert!(
            !gate.allow(t0 + std::time::Duration::from_millis(999)),
            "a refused send doesn't restart the second"
        );
        assert!(gate.allow(t0 + SEND_INTERVAL));
        assert!(
            !gate.allow(t0),
            "a clock read late counts as the same second"
        );
        // Each page has its own.
        assert!(SendGate::default().allow(t0));
    }

    #[test]
    fn the_page_helper_checks_what_trek_checks() {
        // The Mac runs it inside the bootstrap, with the channel and the user's last click.
        let js = bootstrap("c0ffee");
        assert!(
            js.contains(ACTIONS_JS) && !js.contains("__ACTIONS__"),
            "{js}"
        );
        assert!(js.contains(&format!(
            "const live = () => now() - touched < {};",
            GESTURE_WINDOW.as_millis()
        )));
        assert!(js.contains(
            "(post, live, { replies, canDictate: false, inThread: false, dictate, kept, keep })"
        ));
        // The clock is the one taken before the page ran, and a message has no prototype.
        assert!(
            !ACTIONS_JS.contains("Date.now()"),
            "the helper reads a captured clock"
        );
        assert!(js.contains("const now = Date.now.bind(Date);") && js.contains("make(null)"));
        // The page sees `trek.send` and `trek.copy`, posting `{t, text}` as `parse_action` reads.
        for part in [
            "send: act('send')",
            "copy: act('copy')",
            "post({ t, text })",
            "Object.defineProperty(window, 'trek'",
        ] {
            assert!(ACTIONS_JS.contains(part), "{part}");
        }
        assert!(ACTIONS_JS.contains(&format!("const MAX = {MAX_ACTION_BYTES};")));
        assert!(ACTIONS_JS.contains(&format!("at - sent < {}", SEND_INTERVAL.as_millis())));
        // The same control characters as `action_text`: C0 but tab and line breaks, DEL, C1.
        assert!(ACTIONS_JS.contains(r"[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f]"));
        for c in (0u32..0xa0).filter_map(char::from_u32) {
            let blocked = c.is_control() && !matches!(c, '\n' | '\r' | '\t');
            assert_eq!(
                action_text(&format!("a{c}b")).is_none(),
                blocked,
                "{:#x}",
                c as u32
            );
        }
    }

    /// Runs `bootstrap` in node's `vm` as a page would see it (the native channel and a
    /// controllable clock in place), then `page`, a hostile page's script, and finally `after`
    /// (the test's own steps, with `fire(type, trusted)` to deliver an event the bootstrap
    /// listens for). Returns what reached the native channel, as JSON text, and the JSON `after`
    /// printed. `None` without node.
    fn run_in_node(page: &str, after: &str) -> Option<(Vec<String>, serde_json::Value)> {
        run_in_node_with(&bootstrap("c0ffee"), page, after)
    }

    /// `run_in_node` with the bootstrap `boot`.
    fn run_in_node_with(
        boot: &str,
        page: &str,
        after: &str,
    ) -> Option<(Vec<String>, serde_json::Value)> {
        use std::io::Write as _;
        let driver = r#"
const vm = require('vm');
const [bootstrap, page, after] = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const sent = [], listeners = {};
const sandbox = {
  TextEncoder,
  document: { readyState: 'complete', addEventListener() {}, body: null, documentElement: {} },
  setTimeout() {}, requestAnimationFrame() {},
  addEventListener(type, fn) { (listeners[type] = listeners[type] || []).push(fn); },
};
sandbox.window = sandbox;
sandbox.__clock = 1e12;
sandbox.fire = (type, trusted) => (listeners[type] || []).forEach((fn) => fn({ type, isTrusted: trusted, button: 0 }));
sandbox.webkit = { messageHandlers: { ipc: { postMessage(m) { sent.push(m); } } } };
const ctx = vm.createContext(sandbox);
vm.runInContext('Date.now = () => __clock;', ctx);
vm.runInContext(bootstrap, ctx);
vm.runInContext(page, ctx);
const out = vm.runInContext(after, ctx);
process.stdout.write(JSON.stringify({ sent, out: out === undefined ? null : out }));
"#;
        let mut child = std::process::Command::new("node")
            .args(["-e", driver])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .ok()?;
        let input = serde_json::json!([boot, page, after]).to_string();
        child.stdin.take()?.write_all(input.as_bytes()).ok()?;
        let output = child.wait_with_output().ok()?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
        let sent = value["sent"]
            .as_array()?
            .iter()
            .filter_map(|m| m.as_str().map(str::to_string))
            .collect();
        Some((sent, value["out"].clone()))
    }

    #[test]
    fn the_page_cannot_act_without_a_click() {
        // A page that fakes the clock (the first read says "just clicked", the next "long ago")
        // and calls the helper with no click at all: nothing reaches Trek.
        let page = "let n = 0; Date.now = () => (n++ % 2 ? 1e12 + n * 2000 : 0); \
                    window.__r = [trek.send('Run it'), trek.send('Run it again'), trek.copy('x')];";
        let Some((sent, out)) = run_in_node(page, "window.__r") else {
            return; // no node here (CI on Windows): the checks on the script's text still run
        };
        assert_eq!(out, serde_json::json!([false, false, false]));
        assert!(sent.is_empty(), "{sent:?}");

        // A click the page made up (a script's event is never trusted) isn't one either.
        let (sent, out) = run_in_node(
            "",
            "fire('pointerup', false); fire('keydown', false); [trek.send('hi'), trek.copy('hi')]",
        )
        .unwrap();
        assert_eq!(out, serde_json::json!([false, false]));
        assert!(sent.is_empty(), "{sent:?}");
    }

    #[test]
    fn a_page_reads_what_was_sent_after_it_and_dictates_only_after_a_click() {
        let extras = Extras {
            replies: vec![
                "Question\nAnswer: C. $\\bar n$ </script>\nWorking: (none)".into(),
                "x".repeat(MAX_ACTION_BYTES + 1),
            ],
            can_dictate: true,
            ..Default::default()
        };
        let boot = bootstrap_with("c0ffee", &extras);
        assert!(!boot.contains("__REPLIES__") && !boot.contains("__DICTATE__"));
        assert!(!boot.contains("__IN_THREAD__"));
        assert!(
            boot.contains("inThread: false"),
            "a page is in no thread unless Trek says so"
        );
        let threaded = bootstrap_with(
            "c0ffee",
            &Extras {
                in_thread: true,
                ..Extras::default()
            },
        );
        assert!(threaded.contains("inThread: true"));
        assert!(!boot.contains("</script>"), "nothing in it ends a script");
        // A page can't change what it was handed, nor make Trek dictate without a click.
        let page =
            "window.__r = [trek.dictate(true)]; try { trek.replies.push('forged'); } catch (_) {}";
        let after = "const r = window.__r; \
            r.push(trek.replies, trek.canDictate, typeof trek.send); \
            fire('pointerup', true); r.push(trek.dictate(true), trek.dictate(false)); r";
        let Some((sent, out)) = run_in_node_with(&boot, page, after) else {
            return;
        };
        assert_eq!(
            out,
            serde_json::json!([
                false,
                ["Question\nAnswer: C. $\\bar n$ </script>\nWorking: (none)"],
                true,
                "function",
                true,
                true
            ])
        );
        let messages: Vec<_> = sent
            .iter()
            .map(|m| parse_message(m, "c0ffee").expect(m))
            .collect();
        assert_eq!(messages, [Message::Dictate(true), Message::Dictate(false)]);
        // Elsewhere (no thread, no dictation) a page sees none of it.
        let (_, out) = run_in_node("", "[trek.replies.length, trek.canDictate]").unwrap();
        assert_eq!(out, serde_json::json!([0, false]));
        // What's heard reaches the page as an event it listens for, and can't end the script.
        let js = dictation_event("listening", "two </script> keys", None);
        assert!(js.starts_with("window.dispatchEvent(new CustomEvent('trekdictation',"));
        assert!(js.contains(r#""state":"listening""#) && !js.contains("</script>"));
    }

    #[test]
    fn a_real_click_still_lets_the_page_send_and_copy() {
        let after = "const r = []; \
            fire('pointerup', true); \
            r.push(trek.send('Plan the trip'), trek.copy('code'), trek.send('twice'), trek.copy('again')); \
            __clock += 1500; r.push(trek.send('later')); \
            __clock += 6000; r.push(trek.send('stale'), trek.copy('stale')); \
            fire('keydown', true); r.push(trek.copy('typed')); r";
        let Some((sent, out)) = run_in_node("", after) else {
            return;
        };
        // The second send is within a second of the first, the last two come after the window.
        assert_eq!(
            out,
            serde_json::json!([true, true, false, true, true, false, false, true])
        );
        let actions: Vec<_> = sent
            .iter()
            .map(|m| parse_action(m, "c0ffee").expect(m))
            .collect();
        assert_eq!(
            actions,
            [
                Action::Send("Plan the trip".into()),
                Action::Copy("code".into()),
                Action::Copy("again".into()),
                Action::Send("later".into()),
                Action::Copy("typed".into()),
            ]
        );
    }

    #[test]
    fn the_page_cannot_read_the_secret() {
        // Setters and `toJSON` on `Object.prototype` see every plain object that gets the secret
        // written to it or is serialised; the page installs them first, then makes the bootstrap
        // post (the pointer going down is reported as `focus`, a click as a send).
        let page = "window.__seen = []; \
            Object.defineProperty(Object.prototype, 'n', { set(v) { window.__seen.push(v); }, configurable: true }); \
            Object.prototype.toJSON = function () { if (typeof this.t === 'string') window.__seen.push(this.n); return this; }; \
            const real = JSON.stringify; JSON.stringify = (...a) => { window.__seen.push(a[0] && a[0].n); return real(...a); }; \
            Object.keys = () => []; Object.create = () => ({});";
        let Some((sent, out)) = run_in_node(
            page,
            "fire('pointerdown', true); fire('pointerup', true); trek.send('hi'); window.__seen",
        ) else {
            return;
        };
        let seen = out.to_string();
        assert!(!seen.contains("c0ffee"), "{seen}");
        assert_eq!(out, serde_json::json!([]), "{seen}");
        // Both messages still went, with the secret.
        assert_eq!(sent.len(), 2, "{sent:?}");
        assert_eq!(parse_message(&sent[0], "c0ffee"), Some(Message::Focus));
        assert_eq!(
            parse_action(&sent[1], "c0ffee"),
            Some(Action::Send("hi".into()))
        );
    }

    #[test]
    fn the_phone_runs_the_same_page_helper() {
        let swift = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../ios/Trek/Views/LivePage.swift"
        ))
        .expect("LivePage.swift");
        let theirs: Vec<&str> = swift.lines().map(str::trim).collect();
        let ours: Vec<&str> = ACTIONS_JS.lines().map(str::trim).collect();
        assert!(
            theirs.windows(ours.len()).any(|w| w == ours),
            "LivePage.swift's `LivePage.actions` should hold `artifact::ACTIONS_JS` line for line"
        );
    }

    /// The iPhone runs a page on a tap, under a policy of its own text. It's the Mac's, for a
    /// page the user has allowed no host: what's open on the Mac is open there, and nothing else.
    #[test]
    fn the_phone_serves_pages_under_the_macs_policy() {
        let swift = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../ios/Trek/Views/LivePage.swift"
        ))
        .expect("LivePage.swift");
        assert!(
            swift.contains(&format!("static let csp = \"{}\"", net::page_csp(&[]))),
            "LivePage.swift's `LivePage.csp` should be `artifact::net::page_csp(&[])`"
        );
        assert!(
            !swift.contains("connect-src https:")
                && !swift.contains("script-src 'unsafe-inline' 'unsafe-eval' https:")
        );
    }

    #[test]
    fn links_go_to_the_browser_only_if_they_are_web_or_mail() {
        assert_eq!(
            external("https://example.com/a?b#c").as_deref(),
            Some("https://example.com/a?b#c")
        );
        assert_eq!(
            external("HTTP://example.com").as_deref(),
            Some("HTTP://example.com")
        );
        assert_eq!(external("mailto:a@b.c").as_deref(), Some("mailto:a@b.c"));
        for bad in [
            "file:///Users",
            "javascript:alert(1)",
            "trek://settings",
            "https://",
            "mailto:",
            "ftp://x",
            "https://a b",
            "https://a\nb",
            "",
        ] {
            assert_eq!(external(bad), None, "{bad:?}");
        }
        assert_eq!(
            external(&format!("https://x.com/{}", "a".repeat(3000))),
            None
        );
    }

    #[test]
    fn the_frame_never_leaves_its_document() {
        let o = origin(0xabc, false);
        assert_eq!(o, "trek-artifact://a0000000000000abc");
        assert_eq!(
            origin(0xabc, true),
            "http://trek-artifact.a0000000000000abc"
        );
        assert!(navigation_allowed(&format!("{o}/"), &o), "its first load");
        assert!(navigation_allowed(&format!("{o}/#tab-2"), &o), "a fragment");
        assert!(navigation_allowed(&o, &o));
        assert!(navigation_allowed("about:blank", &o) && navigation_allowed("about:srcdoc", &o));
        for away in [
            "blob:trek-artifact://a0000000000000abc/1",
            "https://example.com/",
            "http://localhost:3000/",
            "file:///etc/passwd",
            "trek-artifact://a0000000000000abd/",
            "trek-artifact://a0000000000000abc.evil.com/",
            "data:text/html,hi",
            "javascript:alert(1)",
            "trek://settings",
        ] {
            assert!(!navigation_allowed(away, &o), "{away}");
        }
        let w = origin(0xabc, true);
        assert!(navigation_allowed(&format!("{w}/"), &w));
        assert!(!navigation_allowed(
            "http://trek-artifact.a0000000000000abc.evil.com/",
            &w
        ));
    }

    #[test]
    fn the_theme_comes_first_as_css_variables_and_the_document_can_override_it() {
        let css = theme_css(&theme());
        for var in [
            "--trek-bg:",
            "--trek-fg:",
            "--trek-muted:",
            "--trek-accent:rgba(255,106,61,1.000)",
            "--trek-border:",
            "--trek-surface:",
            "--trek-font:-apple-system",
            "--trek-mono:",
            "--trek-font-size:14.5px",
            "--trek-radius:8px",
            "color-scheme:dark",
        ] {
            assert!(css.contains(var), "{var} in {css}");
        }
        assert!(
            css.contains(":where(html){background:transparent}"),
            "the page is see-through, and any rule beats it"
        );
        let light = theme_css(&Theme {
            dark: false,
            ..theme()
        });
        assert!(light.contains("color-scheme:light"));

        // A whole document: Trek's head goes first in its head, before its own styles.
        let doc = document(
            "<!DOCTYPE html><html lang=en><head><title>T</title><style>body{color:red}</style></head><body>x</body></html>",
            &css,
        );
        assert!(
            doc.starts_with("<!DOCTYPE html><html lang=en><head><meta charset=\"utf-8\">"),
            "{doc}"
        );
        assert!(doc.find("id=\"trek-theme\"").unwrap() < doc.find("color:red").unwrap());
        assert!(doc.contains(&format!(
            "<meta http-equiv=\"Content-Security-Policy\" content=\"{}\"><meta name=\"referrer\" content=\"no-referrer\">",
            net::page_csp(&[])
        )));
        // A head-less document, and a fragment.
        let doc = document("<html><body><canvas></canvas></body></html>", &css);
        assert!(doc.starts_with("<html><head><meta charset"), "{doc}");
        let doc = document("<div id=app></div><script>go()</script>", &css);
        assert!(
            doc.starts_with("<!doctype html><html><head>")
                && doc.ends_with("<body><div id=app></div><script>go()</script></body></html>"),
            "{doc}"
        );
        // `<header>` isn't `<head>`.
        let doc = document("<header>Top</header>", &css);
        assert!(doc.starts_with("<!doctype html>"), "{doc}");
        // The stylesheet can't be closed early by what's in it.
        let doc = document("<p>x</p>", "a{}</style><script>bad()</script>");
        assert!(!doc.contains("</style><script>bad()"), "{doc}");

        // A theme switch swaps the stylesheet in place.
        let js = theme_update_script(&css);
        assert!(
            js.contains("getElementById('trek-theme')")
                && js.contains("--trek-accent:rgba(255,106,61,1.000)"),
            "{js}"
        );
    }

    #[test]
    fn the_platform_sets_the_shapes_and_the_mac_leaves_each_cards_own() {
        let windows = platform_vars(true);
        for var in [
            "--trek-radius-control:4px",
            "--trek-radius-surface:8px",
            "--trek-radius-pill:4px",
            "--trek-panel-alpha:100%",
            "--trek-card-shadow:none",
        ] {
            assert!(windows.contains(var), "{var}");
        }
        // Set on the Mac, any of these would override every card's fallback.
        assert_eq!(platform_vars(false), "");
        let css = theme_css(&theme());
        assert!(css.contains(&format!(
            "--trek-radius:8px{}}}",
            platform_vars(cfg!(windows))
        )));
        assert_eq!(css.contains("--trek-radius-pill"), cfg!(windows));
    }

    #[test]
    fn the_card_recipes_keep_a_fallback_for_every_shape_and_no_glass() {
        for name in crate::skills::CARD_RECIPES {
            let (_, md) = crate::skills::SHIPPED
                .iter()
                .find(|(n, _)| *n == name)
                .expect("shipped");
            for (at, _) in md.match_indices("var(--trek-radius-") {
                let call = md[at..].split(')').next().unwrap_or_default();
                assert!(call.contains(", "), "{name}: {call}");
            }
            assert!(md.contains("var(--trek-radius-surface, "), "{name}");
            assert!(!md.contains("backdrop-filter"), "{name}");
        }
    }

    #[test]
    fn the_bootstrap_carries_the_secret_and_holds_the_channel_before_the_page_runs() {
        let js = bootstrap("c0ffee");
        assert!(js.contains("const N = 'c0ffee';"));
        assert!(!js.contains("__NONCE__"));
        // It binds the native channel at once (window.ipc is wry's, and the page could shadow it).
        assert!(
            js.contains("window.webkit.messageHandlers.ipc")
                && js.contains("window.chrome.webview")
        );
        for t in ["t: 'h'", "t: 'focus'", "t: 'esc'", "t: 'blocked'", "t: 'w'"] {
            assert!(js.contains(t), "{t}");
        }
        // It asks for no link to be opened: that's the app's to see and do.
        assert!(!js.contains("t: 'open'") && !js.contains("closest('a[href]')"));
    }

    #[test]
    fn hosts_name_where_it_loads_from() {
        let html = r#"<script src="https://cdn.jsdelivr.net/npm/three@0.160/build/three.module.js"></script><link href="https://fonts.googleapis.com/css2"><script src="https://cdn.jsdelivr.net/npm/x"></script><a href="https://">x</a>"#;
        assert_eq!(hosts(html, 3), ["cdn.jsdelivr.net", "fonts.googleapis.com"]);
        assert_eq!(hosts(html, 1), ["cdn.jsdelivr.net"]);
        assert!(hosts("<p>offline</p>", 3).is_empty());
    }

    #[test]
    fn a_document_with_the_bundled_katex_gets_its_own_origin_and_no_cdn() {
        let card = "<script defer src=\"/_trek/katex/katex.min.js\"></script>";
        assert_eq!(csp_for(card, &[]), net::study_csp(&[]));
        assert_eq!(
            csp_for("<script src=\"https://cdn.jsdelivr.net/x.js\">", &[]),
            net::page_csp(&[])
        );
        let (study, page) = (net::study_csp(&[]), net::page_csp(&[]));
        // Scripts, styles and fonts: its own files, no web host. The rest is the page's.
        for directive in ["script-src", "style-src", "font-src"] {
            let own = study
                .split("; ")
                .find(|d| d.starts_with(directive))
                .unwrap();
            assert!(own.contains("'self'") && !own.contains("https:"), "{own}");
        }
        assert!(!study.contains("'unsafe-eval'") && !study.contains("http:"));
        let same = |csp: &str| {
            csp.split("; ")
                .filter(|d| {
                    !["script-src", "style-src", "font-src"]
                        .iter()
                        .any(|n| d.starts_with(n))
                })
                .map(str::to_string)
                .collect::<Vec<_>>()
        };
        assert_eq!(same(&study), same(&page));
        // A host the user allowed reaches both, for what a card fetches or shows.
        let hosts = vec!["api.example.com".to_string()];
        assert!(
            csp_for(card, &hosts).contains("connect-src data: blob: ")
                && csp_for(card, &hosts).contains(" https://api.example.com;")
        );
    }

    /// Runs the bootstrap as a page gets it, with `RTCPeerConnection` there beforehand, then
    /// `after`, which may `report(trusted, uri)` a policy violation as the engine (or a page
    /// pretending) would. What reached Trek, and what `after` evaluated to.
    fn run_with_document(after: &str) -> Option<(Vec<String>, serde_json::Value)> {
        use std::io::Write as _;
        let driver = r#"
const vm = require('vm');
const [bootstrap, after] = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const sent = [], heard = {};
const sandbox = {
  TextEncoder,
  document: { readyState: 'complete', body: null, documentElement: {}, addEventListener(type, fn) { (heard[type] = heard[type] || []).push(fn); } },
  setTimeout() {}, requestAnimationFrame() {}, addEventListener() {},
  RTCPeerConnection: function () {}, webkitRTCPeerConnection: function () {}, RTCDataChannel: function () {},
};
sandbox.window = sandbox;
sandbox.report = (trusted, uri) => (heard.securitypolicyviolation || []).forEach((fn) => fn({ isTrusted: trusted, blockedURI: uri }));
sandbox.webkit = { messageHandlers: { ipc: { postMessage(m) { sent.push(m); } } } };
const ctx = vm.createContext(sandbox);
vm.runInContext(bootstrap, ctx);
const out = vm.runInContext(after, ctx);
process.stdout.write(JSON.stringify({ sent, out: out === undefined ? null : out }));
"#;
        let mut child = std::process::Command::new("node")
            .args(["-e", driver])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .ok()?;
        let input = serde_json::json!([bootstrap("c0ffee"), after]).to_string();
        child.stdin.take()?.write_all(input.as_bytes()).ok()?;
        let output = child.wait_with_output().ok()?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
        let sent = value["sent"]
            .as_array()?
            .iter()
            .filter_map(|m| m.as_str().map(str::to_string))
            .collect();
        Some((sent, value["out"].clone()))
    }

    #[test]
    fn the_card_hears_what_the_policy_stopped_from_the_engine_alone() {
        let after = "report(true, 'https://cdn.jsdelivr.net/npm/three@0.160.0/build/three.module.js'); \
            report(false, 'https://made-up.example.com/x'); \
            report(true, 'inline'); report(true, 'eval'); report(true, 'http://plain.example.com/'); \
            report(true, 'data'); report(true, 7); report(true, 'https://x.example.com/' + 'a'.repeat(3000)); \
            report(true, 'wss://live.example.com/socket'); \
            for (let i = 0; i < 9; i++) report(true, 'https://cdn.jsdelivr.net/npm/again-' + i); \
            for (let i = 0; i < 200; i++) report(true, 'https://h' + i + '.example.com/'); 1";
        let Some((sent, _)) = run_with_document(after) else {
            return; // no node here: the checks on the script's text still run
        };
        let heard: Vec<_> = sent
            .iter()
            .filter_map(|m| parse_message(m, "c0ffee"))
            .collect();
        assert_eq!(
            heard[..2],
            [
                Message::Blocked(
                    "https://cdn.jsdelivr.net/npm/three@0.160.0/build/three.module.js".into()
                ),
                Message::Blocked("wss://live.example.com/socket".into()),
            ]
        );
        assert_eq!(sent.len(), 40, "a page can't report without end");
        assert_eq!(sent.len(), heard.len());
    }

    #[test]
    fn the_page_gets_no_peer_connections() {
        let after = "[typeof RTCPeerConnection, typeof webkitRTCPeerConnection, typeof RTCDataChannel, \
            (() => { try { window.RTCPeerConnection = function () {}; } catch (_) {} return typeof RTCPeerConnection; })(), \
            (() => { try { Object.defineProperty(window, 'RTCPeerConnection', { value: 1 }); return 'redefined'; } catch (_) { return 'kept'; } })()]";
        let Some((_, out)) = run_with_document(after) else {
            return;
        };
        assert_eq!(
            out,
            serde_json::json!(["undefined", "undefined", "undefined", "undefined", "kept"])
        );
    }

    /// Trek's own card recipes are written to the same rule as an agent's page: what they load
    /// as they open is in `net::OPEN_SOURCES`, so a recipe followed to the letter asks nothing.
    #[test]
    fn the_card_recipes_load_only_from_open_sources() {
        // Every https address a card recipe gives its page must be a source every page may load
        // (`net::allowed`) — not only the ones in script and stylesheet tags. The exceptions
        // are link targets: addresses the card hands the user's browser on a click, which the
        // link gate and the card's own confirm guard, not the page's policy.
        const LINK_TARGETS: &[&str] = &["github.com"];
        let mut loads = 0;
        for name in crate::skills::CARD_RECIPES {
            let (_, md) = crate::skills::SHIPPED
                .iter()
                .find(|(n, _)| *n == name)
                .expect("shipped");
            for line in md.lines() {
                for (at, _) in line.match_indices("\"https://") {
                    let url = line[at + 1..].split('"').next().unwrap_or_default();
                    let host = net::link_host(url).unwrap_or_default();
                    if LINK_TARGETS.contains(&host.as_str()) {
                        continue;
                    }
                    loads += 1;
                    assert!(net::allowed(url, &[]), "{name}: {url}");
                }
            }
        }
        assert!(loads >= 7, "{loads}");
    }

    #[test]
    fn instructions_stay_compact() {
        assert!(
            AGENT_INSTRUCTIONS.chars().count() < 500,
            "{} chars",
            AGENT_INSTRUCTIONS.chars().count()
        );
        // When to write one, the skill with its rules, and the card recipes Trek ships.
        assert!(
            AGENT_INSTRUCTIONS.contains("`trek-html`")
                && AGENT_INSTRUCTIONS.contains("trek-viz")
                && AGENT_INSTRUCTIONS.contains(crate::skills::TREK_HTML)
        );
        for recipe in crate::skills::CARD_RECIPES {
            assert!(AGENT_INSTRUCTIONS.contains(recipe), "{recipe}");
        }
        // The mock agent finds a verification CLI by "(`": the note mustn't look like one.
        assert!(!AGENT_INSTRUCTIONS.contains("(`"));
    }

    /// The page's rules left the note for the skill: everything the note used to say is there.
    #[test]
    fn the_trek_html_skill_has_the_rules_the_note_named() {
        let (_, md) = crate::skills::SHIPPED
            .iter()
            .find(|(n, _)| *n == crate::skills::TREK_HTML)
            .expect("shipped");
        assert!(md.starts_with("---\nname: trek-html\ndescription: "));
        for rule in [
            "<title>",
            "160 to 720 px",
            "200 KB",
            "cdnjs.cloudflare.com",
            "asks the user",
            "never from local files",
            "transparent page background",
            "trek.send(text)",
            "trek.copy(text)",
            "--trek-bg",
            "--trek-fg",
            "--trek-muted",
            "--trek-accent",
            "--trek-border",
            "--trek-surface",
            "--trek-font",
            "--trek-mono",
            "--trek-radius",
        ] {
            assert!(md.contains(rule), "{rule}");
        }
        for recipe in crate::skills::CARD_RECIPES {
            assert!(md.contains(recipe), "{recipe}");
        }
    }
}
