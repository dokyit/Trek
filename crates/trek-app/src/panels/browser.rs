//! Browser: tabbed embedded web views (WKWebView on macOS, WebView2 on Windows) with a themed
//! start page that finds local dev servers, element picking and page screenshots for the
//! composer, devtools, and zoom.

use super::browser_adblock::{self, AdBlocker};
use super::browser_extensions::{self, ExtensionsEvent, ExtensionsPage};
use crate::assets::Lucide;
use crate::fluent;
use crate::scale::{radius, text, to_rems};
use crate::ui;
use crate::workspace::{UndoAction, Workspace, WorkspaceEvent};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Selectable as _, Sizable as _,
    ThemeStyled as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use gpui_wry::WebView;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use trek_core::browser_tabs::{self, Kept, KeptTab};
use trek_i18n::{Said, said, t};

// Browser use: agents drive this tool's page (`trek-mcp browser`).
mod agent;
mod agent_core;
pub(crate) mod bar;
pub mod bring;
mod checkout;
mod frames;
mod isolated;
pub use agent::{AgentCall, AgentCallSlot};
#[cfg(windows)]
pub(super) use frames::cdp_in;

/// Run `js` in Trek's own script world of a page shown somewhere else than here (a board's
/// frame), and hand `done` its value, a string: nothing where such a world can't be had, never the
/// page's own word for it.
pub(crate) fn ask_page(
    web: &wry::WebView,
    js: &str,
    done: Box<dyn FnOnce(String)>,
) -> Result<(), String> {
    isolated::eval(web, js, "''", None, done)
}
// What pages ask of the user, and what wry leaves out of WebKit's delegates and WebView2's events
// (popups, dialogs, permissions, links for other apps, why a load failed).
mod asks;
// Which files of this computer each tab may show (`file:`), for every backend's navigation policy.
mod file_gate;
// WebKit's completion handlers kept for later, each answered even if it's let go of first.
#[cfg(target_os = "macos")]
pub(crate) mod owed;
#[cfg(target_os = "macos")]
mod passkeys;
// Elsewhere its tests alone, which need no page.
#[cfg(any(target_os = "macos", target_os = "linux", test))]
mod passwords;
// An approved Link purchase filled into a checkout (macOS; elsewhere it says so).
pub(crate) mod payments;
mod prompts;
pub mod site;
mod suspend;
#[cfg(target_os = "macos")]
mod webkit;
#[cfg(target_os = "macos")]
pub(crate) use webkit::{shown, shown_url};

/// In an isolated capture run, a stand-in camera and microphone for a web view of Trek's.
#[cfg(feature = "shots")]
pub(crate) fn stand_in_devices(wv: &wry::WebView) {
    #[cfg(target_os = "macos")]
    webkit::stand_in_devices(wv);
    #[cfg(target_os = "linux")]
    webkitgtk::stand_in_devices(wv);
    // WebView2 has them only for a whole browser, by its arguments.
    #[cfg(windows)]
    let _ = wv;
}
#[cfg(target_os = "linux")]
mod webkitgtk;
#[cfg(target_os = "linux")]
pub(crate) use webkitgtk::capture_pixels;
#[cfg(windows)]
mod webview2;
pub(crate) use asks::Settling;
use asks::{Above, Ask, AskKind, Reply};

/// Trek's internal pages (start page, load errors) live on this scheme.
const START_URL: &str = "trek://newtab/";
const ERROR_URL: &str = "trek://newtab/error";
const START_HTML: &str = include_str!("browser_start.html");

/// Ports dev servers commonly listen on (Next, Vite, Angular, Django, Tauri, Storybook…).
const DEV_PORTS: [u16; 13] = [
    3000, 3001, 4173, 4200, 5000, 5173, 5174, 8000, 8080, 8081, 8888, 1420, 6006,
];

const ZOOM_STEPS: [f64; 9] = [0.5, 0.67, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 2.0];

/// Runs in every page's main frame: reports title/favicon, SPA URL changes.
const INIT_JS: &str = r#"(() => {
  if (window.__trekInit) return;
  window.__trekInit = true;
  const post = (o) => { try { window.ipc.postMessage(JSON.stringify(o)); } catch (_) {} };
  const icon = () => {
    const links = Array.from(document.querySelectorAll('link[rel~="icon"], link[rel="shortcut icon"], link[rel~="apple-touch-icon"]')).filter((l) => l.href);
    const score = (l) => { const t = (l.type || '').toLowerCase(); if (t.includes('svg') || /\.svg(\?|$)/.test(l.href)) return 1; if (l.rel.includes('apple')) return 2; return 3; };
    links.sort((a, b) => score(b) - score(a));
    if (links[0]) return links[0].href;
    return /^https?:$/.test(location.protocol) ? location.origin + '/favicon.ico' : '';
  };
  const meta = () => post({ t: 'meta', url: location.href, title: document.title, icon: icon() });
  document.addEventListener('DOMContentLoaded', meta);
  window.addEventListener('load', meta);
  const changed = () => post({ t: 'url', url: location.href });
  for (const k of ['pushState', 'replaceState']) {
    const orig = history[k];
    history[k] = function () { const r = orig.apply(this, arguments); changed(); return r; };
  }
  window.addEventListener('popstate', changed);
  window.addEventListener('hashchange', changed);
  // Fields the user typed into, from their own key presses only: a tab whose field still holds
  // such text isn't suspended (`suspend::PROBE_JS` reads them).
  const typed = window.__trekTyped = new Set();
  document.addEventListener('input', (e) => {
    if (!e.isTrusted) return;
    const el = (e.composedPath && e.composedPath()[0]) || e.target;
    if (el) typed.add(el);
  }, true);
})();"#;

/// Element picker: highlight on hover, keep the clicked element, Escape cancels. It runs in
/// Trek's own script world (`isolated.rs`), which shares the page's document and nothing else, and
/// leaves what was picked there (`__trekPicked`) for `PICK_POLL_JS`: the page can neither call
/// it nor fake its answer. Only the user's own pointer and keys count (`isTrusted`): events a
/// page's script makes up are let past. The page's address isn't the script's to say: Trek takes
/// it from the tab.
const PICK_JS: &str = r#"(() => {
  if (globalThis.__trekPick) return;
  globalThis.__trekPicked = null;
  const box = document.createElement('div');
  box.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483647;border:2px solid #1A1A1C;outline:2px solid rgba(255,255,255,.85);background:rgba(26,26,28,.12);border-radius:3px;transition:all 60ms ease-out;display:none';
  const tag = document.createElement('div');
  tag.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483647;background:#1A1A1C;color:#fff;font:600 11px ui-monospace,SFMono-Regular,Menlo,monospace;padding:2px 6px;border-radius:4px;white-space:nowrap;display:none';
  document.documentElement.append(box, tag);
  const cursor = document.documentElement.style.cursor;
  document.documentElement.style.cursor = 'crosshair';
  const part = (el) => {
    let s = el.tagName.toLowerCase();
    if (el.id) return /^[A-Za-z][\w-]*$/.test(el.id) ? s + '#' + el.id : s + '[id="' + el.id.replace(/"/g, '\\"') + '"]';
    const cls = Array.from(el.classList).filter((c) => !/[:\[\]\/]/.test(c)).slice(0, 2);
    if (cls.length) s += '.' + cls.map((c) => CSS.escape(c)).join('.');
    const p = el.parentElement;
    if (p) {
      const same = Array.from(p.children).filter((c) => c.tagName === el.tagName);
      if (same.length > 1) s += ':nth-of-type(' + (same.indexOf(el) + 1) + ')';
    }
    return s;
  };
  const selector = (el) => {
    const parts = [];
    for (let e = el; e && e.nodeType === 1 && e !== document.documentElement && parts.length < 5; e = e.parentElement) {
      parts.unshift(part(e));
      if (e.id) break;
    }
    return parts.join(' > ');
  };
  let current = null;
  const move = (e) => {
    if (!e.isTrusted) return;
    const el = e.target;
    if (!el || el === box || el === tag || el.nodeType !== 1) return;
    current = el;
    const r = el.getBoundingClientRect();
    Object.assign(box.style, { display: 'block', left: r.left + 'px', top: r.top + 'px', width: r.width + 'px', height: r.height + 'px' });
    tag.textContent = part(el) + '  ' + Math.round(r.width) + '×' + Math.round(r.height);
    tag.style.display = 'block';
    const top = r.top > 24 ? r.top - 22 : r.bottom + 4;
    Object.assign(tag.style, { left: Math.max(4, Math.min(r.left, innerWidth - tag.offsetWidth - 4)) + 'px', top: top + 'px' });
  };
  const block = (e) => { e.preventDefault(); e.stopPropagation(); e.stopImmediatePropagation(); };
  const click = (e) => {
    block(e);
    if (!e.isTrusted) return;
    const el = current || e.target;
    stop();
    if (!el || el.nodeType !== 1) return;
    const at = el.getBoundingClientRect();
    globalThis.__trekPicked = { t: 'pick', at: { x: at.left, y: at.top, w: at.width, h: at.height }, selector: selector(el), tag: el.tagName.toLowerCase(),
      text: (el.innerText || '').trim().replace(/\s+/g, ' ').slice(0, 200), html: el.outerHTML.slice(0, 1500) };
  };
  const key = (e) => { if (e.key === 'Escape' && e.isTrusted) { block(e); stop(); globalThis.__trekPicked = { t: 'cancel' }; } };
  const opts = { capture: true };
  const stop = () => {
    document.removeEventListener('mousemove', move, opts);
    document.removeEventListener('click', click, opts);
    document.removeEventListener('keydown', key, opts);
    ['mousedown', 'mouseup', 'pointerdown', 'pointerup', 'dblclick'].forEach((n) => document.removeEventListener(n, block, opts));
    box.remove(); tag.remove();
    document.documentElement.style.cursor = cursor;
    delete globalThis.__trekPick;
  };
  document.addEventListener('mousemove', move, opts);
  document.addEventListener('click', click, opts);
  document.addEventListener('keydown', key, opts);
  ['mousedown', 'mouseup', 'pointerdown', 'pointerup', 'dblclick'].forEach((n) => document.addEventListener(n, block, opts));
  globalThis.__trekPick = { stop };
})();"#;

const PICK_STOP_JS: &str = "globalThis.__trekPick && globalThis.__trekPick.stop();";

/// What the picker has (in Trek's world): the element the user clicked, their Escape, or that
/// it's still waiting; `gone` when the page it was in went.
const PICK_POLL_JS: &str = "(() => { const r = globalThis.__trekPicked; globalThis.__trekPicked = null; return JSON.stringify(r || { t: globalThis.__trekPick ? 'waiting' : 'gone' }); })()";

/// How often the picker is asked what the user picked.
const PICK_POLL: Duration = Duration::from_millis(120);

/// How many asks the picker has to show up in the page before it's taken for gone.
const PICK_SETTLE: u32 = 16;

/// Whether the page is drawn dark, by its background (the body's, or the root's when the body's
/// is see-through): `true`, `false`, or `null` when it can't tell.
const DRAWN_DARK_JS: &str = r#"(() => {
  const bg = (el) => el ? getComputedStyle(el).backgroundColor : '';
  let c = bg(document.body);
  if (!c || c === 'transparent' || /^rgba\(.*,\s*0\)$/.test(c)) c = bg(document.documentElement);
  const m = (c || '').match(/[\d.]+/g);
  if (!m || m.length < 3 || (m.length > 3 && Number(m[3]) === 0)) return null;
  const [r, g, b] = m.map(Number);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b < 128;
})()"#;

/// Google's search pages are drawn by the server, in the scheme its own script last saw the
/// browser ask for (`prefers-color-scheme`, kept in Google's cookie): they don't switch when the
/// view's scheme does, and the first load after a switch still comes in the old one. Only the
/// next load is right. So a search page drawn in the wrong scheme is loaded again, up to twice
/// after a switch (see `BrowserPanel::check_drawn_scheme`): search pages are safe to reload,
/// unlike Docs, Gmail and the rest of Google, which follow the scheme the usual way or not at
/// all. (A Google account set to one scheme keeps it: the reloads are spent, and it stays.)
fn scheme_lags_a_load(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    if !matches!(scheme, "https" | "http") {
        return false;
    }
    let Some(host) = host_of(url) else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let Some(tld) = host.strip_prefix("google.") else {
        return false;
    };
    let path = rest[rest.find(['/', '?', '#']).unwrap_or(rest.len())..]
        .split(['?', '#'])
        .next()
        .unwrap_or("");
    // Google's own country domains: google.de, google.co.uk, google.com.au; not google.example.com.
    let country = match tld.split('.').collect::<Vec<_>>()[..] {
        [one] => !one.is_empty(),
        [second, top] => matches!(second, "co" | "com") && !top.is_empty(),
        _ => false,
    };
    country && matches!(path, "" | "/" | "/search" | "/webhp")
}

/// Darkens a page that stays light while it's asked for dark (it has no dark scheme of its own),
/// or (`false`) takes that back. Pages that declare a dark scheme, or are dark already, are left
/// alone; media is inverted back so photos look like photos.
fn force_dark_js(on: bool) -> String {
    const BODY: &str = r#"(on) => {
  const id = '__trek-force-dark';
  const old = document.getElementById(id);
  if (!on) { if (old) old.remove(); return; }
  if (old || !document.documentElement) return;
  const meta = document.querySelector('meta[name="color-scheme"], meta[name="supported-color-schemes"]');
  if (meta && /dark/i.test(meta.content || '')) return;
  const lum = (el) => {
    if (!el) return null;
    const m = (getComputedStyle(el).backgroundColor || '').match(/[\d.]+/g);
    if (!m || m.length < 3 || (m.length > 3 && +m[3] < 0.1)) return null;
    return (0.2126 * m[0] + 0.7152 * m[1] + 0.0722 * m[2]) / 255;
  };
  const l = lum(document.body) ?? lum(document.documentElement) ?? 1;
  if (l < 0.5) return;
  const s = document.createElement('style');
  s.id = id;
  s.textContent = 'html{filter:invert(0.92) hue-rotate(180deg)!important;background:#fff!important}' +
    'img,video,picture,canvas,iframe,embed,object,svg image,[style*="background-image"]{filter:invert(1) hue-rotate(180deg)!important}';
  (document.head || document.documentElement).appendChild(s);
}"#;
    format!("({BODY})({on});")
}

/// What WKWebView says it is ("… (KHTML, like Gecko)") names no browser, so sites take it for an
/// old or unknown one: Google serves its legacy, fixed-width results page (cut off in a narrow
/// panel), others fall back to layouts they keep for old browsers. Saying Safari, which it is, gets
/// the pages Safari gets.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))] // Only macOS sends it; tests run everywhere.
const SAFARI_FALLBACK: &str = "26.0";

#[cfg_attr(not(target_os = "macos"), allow(dead_code))] // Only macOS sends it; tests run everywhere.
fn safari_user_agent(version: &str) -> String {
    format!(
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) \
         Version/{version} Safari/605.1.15"
    )
}

/// The `<string>` after `<key>key</key>` in an XML property list: a dotted version only.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))] // Only macOS sends it; tests run everywhere.
fn plist_version(xml: &str, key: &str) -> Option<String> {
    let after = xml.split_once(&format!("<key>{key}</key>"))?.1;
    let rest = after.trim_start().strip_prefix("<string>")?;
    let v = rest.split_once("</string>")?.0.trim();
    (!v.is_empty() && v.chars().all(|c| c.is_ascii_digit() || c == '.')).then(|| v.to_string())
}

/// The version of the Safari installed (the one the Browser says it is).
#[cfg(target_os = "macos")]
fn safari_version() -> &'static str {
    static VERSION: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    VERSION.get_or_init(|| {
        std::fs::read_to_string("/Applications/Safari.app/Contents/Info.plist")
            .ok()
            .and_then(|xml| plist_version(&xml, "CFBundleShortVersionString"))
            .unwrap_or_else(|| SAFARI_FALLBACK.to_string())
    })
}

/// The user agent the Browser's views send: Safari's, at the version installed.
#[cfg(target_os = "macos")]
pub(crate) fn user_agent() -> &'static str {
    static UA: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    UA.get_or_init(|| safari_user_agent(safari_version()))
}

/// What WebKit appends to its own agent to make the Browser's (`user_agent`): for views WebKit
/// makes itself, such as extensions' pages and backgrounds.
#[cfg(target_os = "macos")]
pub fn safari_application_name() -> String {
    format!("Version/{} Safari/605.1.15", safari_version())
}

/// A rectangle (window points) moved onto whole device pixels: each edge goes to the nearest
/// one, so the page fills its area exactly at any scale, with no sliver short or over.
fn snap_frame(x: f64, y: f64, w: f64, h: f64, scale: f64) -> (f64, f64, f64, f64) {
    let s = if scale > 0. { scale } else { 1. };
    let edge = |v: f64| (v * s).round() / s;
    let (x0, y0) = (edge(x), edge(y));
    let (x1, y1) = (edge(x + w), edge(y + h));
    (x0, y0, (x1 - x0).max(0.), (y1 - y0).max(0.))
}

/// Where to get the WebView2 runtime when a Windows system has none.
pub const WEBVIEW2_DOWNLOAD: &str = "https://developer.microsoft.com/microsoft-edge/webview2/";

/// The scheme Trek's own pages are registered under, which Trek spells `trek://`. WebView2 can't
/// load a custom scheme, so on Windows wry serves `<scheme>://newtab/…` as `http://<scheme>.newtab/…`
/// and answers every `http://<scheme>.*` request itself: nothing else can be at such an address.
/// So there the scheme is one no web site uses (`http://trek.localhost`, say, is somebody's dev
/// server, not Trek's start page).
const PAGES_SCHEME: &str = if cfg!(windows) { "trek-pages" } else { "trek" };
const WEBVIEW2_TREK: &str = "http://trek-pages.";

/// Trek's form of a page address for WebView2's (`trek://newtab/` is `http://trek-pages.newtab/`),
/// whatever case the scheme was typed in.
fn to_webview2(url: &str) -> Cow<'_, str> {
    const TREK: &str = "trek://";
    match url.get(..TREK.len()) {
        Some(scheme) if scheme.eq_ignore_ascii_case(TREK) => {
            Cow::Owned(format!("{WEBVIEW2_TREK}{}", &url[TREK.len()..]))
        }
        _ => Cow::Borrowed(url),
    }
}

fn from_webview2(url: String) -> String {
    match url.strip_prefix(WEBVIEW2_TREK) {
        Some(rest) => format!("trek://{rest}"),
        None => url,
    }
}

/// A URL on its way into a view, in the view's form (see `WEBVIEW2_TREK`).
fn to_view(url: &str) -> Cow<'_, str> {
    if cfg!(windows) {
        to_webview2(url)
    } else {
        Cow::Borrowed(url)
    }
}

/// A URL a view reported, in Trek's form.
pub(super) fn from_view(url: String) -> String {
    if cfg!(windows) {
        from_webview2(url)
    } else {
        url
    }
}

/// Whether `url` (WebView2's form) is a link another app takes: no page comes of it.
#[cfg(windows)]
pub(super) fn is_app_link(url: &str) -> bool {
    asks::link_kind(&from_view(url.to_string())) == asks::LinkKind::App
}

/// The address a page's message (`window.ipc`) came from, as the panel reads it (wry's
/// `request.uri()`), or `None` when it isn't an http URI. wry's own handler unwraps it on
/// Windows and Linux, and a page with no such address (a file of this computer's, `file:///…`,
/// or a `data:` page) ended the app by posting; there the panel reads the messages itself
/// (`webview2::hook`, `webkitgtk::hook`) and passes such a page's over, as wry does on macOS.
#[cfg(any(test, not(target_os = "macos")))]
fn page_sender(address: &str) -> Option<String> {
    address
        .parse::<wry::http::Uri>()
        .ok()
        .map(|uri| uri.to_string())
}

/// Native WKWebView controls wry doesn't wrap.
#[cfg(target_os = "macos")]
mod native {
    use wry::WebViewExtMacOS as _;

    /// The address of the page the view shows, or `None` while it has none yet (a popup before its
    /// first load commits), not of one still on its way as wry's `url()` has it.
    pub fn address(wv: &wry::WebView) -> Option<String> {
        super::webkit::shown(&wv.webview())
    }
    pub fn can_go_back(wv: &wry::WebView) -> bool {
        unsafe { wv.webview().canGoBack() }
    }
    pub fn can_go_forward(wv: &wry::WebView) -> bool {
        unsafe { wv.webview().canGoForward() }
    }
    pub fn is_loading(wv: &wry::WebView) -> bool {
        unsafe { wv.webview().isLoading() }
    }
    /// How far the load has got, 0-1.
    pub fn progress(wv: &wry::WebView) -> f64 {
        unsafe { wv.webview().estimatedProgress() }
    }
    pub fn go_back(wv: &wry::WebView) {
        let _ = unsafe { wv.webview().goBack() };
    }
    pub fn go_forward(wv: &wry::WebView) {
        let _ = unsafe { wv.webview().goForward() };
    }
    pub fn stop(wv: &wry::WebView) {
        unsafe { wv.webview().stopLoading() }
    }
    pub fn hard_reload(wv: &wry::WebView) {
        let _ = unsafe { wv.webview().reloadFromOrigin() };
    }
    pub fn window_number(wv: &wry::WebView) -> Option<isize> {
        Some(wv.ns_window().windowNumber())
    }

    /// Put the view at `rect` (window points, top-left origin), exactly: wry's `set_bounds` cuts
    /// both to whole points, which leaves the page short of its area or over its edge by up to a
    /// point. WebKit sizes the page's viewport to the view and draws it at the window's scale.
    pub fn place(wv: &wry::WebView, (x, y, w, h): (f64, f64, f64, f64)) {
        use objc2_foundation::{NSPoint, NSRect, NSSize};
        let view = wv.webview();
        let Some(parent) = (unsafe { view.superview() }) else {
            return;
        };
        let y = if parent.isFlipped() {
            y
        } else {
            parent.frame().size.height - y - h
        };
        let frame = NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
        if view.frame() != frame {
            view.setFrame(frame);
        }
    }

    /// Ask the page for its dark scheme or its light one (CSS `prefers-color-scheme`): WebKit
    /// answers by the view's appearance.
    pub fn set_dark(wv: &wry::WebView, dark: bool) {
        use objc2_app_kit::{
            NSAppearance, NSAppearanceCustomization as _, NSAppearanceNameAqua,
            NSAppearanceNameDarkAqua,
        };
        let name = unsafe {
            if dark {
                NSAppearanceNameDarkAqua
            } else {
                NSAppearanceNameAqua
            }
        };
        let appearance = NSAppearance::appearanceNamed(name);
        wv.webview().setAppearance(appearance.as_deref());
    }

    /// Whether the page plays sound, or uses the camera or microphone: WebKit's own account,
    /// which hears frames and Web Audio a script in the page can't be asked about. A tab that
    /// does isn't suspended (`suspend`).
    pub fn plays_media(wv: &wry::WebView) -> bool {
        use objc2::runtime::Sel;
        use objc2::{msg_send, sel};
        let view = wv.webview();
        // SAFETY: NSObject's `respondsToSelector:` on a live view, on the main thread.
        let has = |s: Sel| -> bool { unsafe { msg_send![&*view, respondsToSelector: s] } };
        // SAFETY: WKWebView's getters, each only where this WebKit answers to it (the private
        // `_isPlayingAudio`; the capture states from macOS 12), as above.
        let audio = has(sel!(_isPlayingAudio))
            && unsafe {
                let playing: bool = msg_send![&*view, _isPlayingAudio];
                playing
            };
        let camera = has(sel!(cameraCaptureState))
            && unsafe {
                let state: isize = msg_send![&*view, cameraCaptureState];
                state != 0
            };
        let microphone = has(sel!(microphoneCaptureState))
            && unsafe {
                let state: isize = msg_send![&*view, microphoneCaptureState];
                state != 0
            };
        audio || camera || microphone
    }

    /// A picture of the page as WebKit draws it now (TIFF bytes), kept for a suspended tab:
    /// taken without waiting for the screen (a hidden view never updates it), about one pixel a
    /// point. `None` when WebKit takes none.
    pub fn picture(wv: &wry::WebView) -> async_channel::Receiver<Option<Vec<u8>>> {
        use objc2_app_kit::NSImage;
        use objc2_foundation::{NSError, NSNumber};
        use objc2_web_kit::WKSnapshotConfiguration;
        let (tx, rx) = async_channel::bounded(1);
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            let _ = tx.try_send(None);
            return rx;
        };
        let view = wv.webview();
        let (points, scale) = (
            view.frame().size.width,
            view.window().map_or(1.0, |w| w.backingScaleFactor()),
        );
        let done = block2::RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
            // SAFETY: WebKit hands a valid image or nil.
            let tiff = unsafe { image.as_ref() }
                .and_then(|i| i.TIFFRepresentation())
                .map(|d| d.to_vec());
            let _ = tx.try_send(tiff);
        });
        // SAFETY: on the main thread with a live view; WebKit copies the block.
        unsafe {
            let config = WKSnapshotConfiguration::new(mtm);
            config.setAfterScreenUpdates(false);
            // In points, drawn at the screen's scale: a width of points over scale comes out
            // about a pixel a point, a quarter of the bytes to move.
            if points > 0.0 && scale > 0.0 {
                config.setSnapshotWidth(Some(&NSNumber::new_f64(points / scale)));
            }
            view.takeSnapshotWithConfiguration_completionHandler(Some(&config), &done);
        }
        rx
    }

    /// End the page's web content process, as a crash would (the capture build's `browser
    /// crash`), through WebKit's own `_killWebContentProcess`, which its tests use. How many
    /// processes ended: one.
    #[cfg(feature = "shots")]
    pub fn end_page_process(wv: &wry::WebView) -> Result<usize, String> {
        use objc2::{msg_send, sel};
        let view = wv.webview();
        // SAFETY: `respondsToSelector:` is NSObject's; the view is live, on the main thread.
        let can: bool =
            unsafe { msg_send![&*view, respondsToSelector: sel!(_killWebContentProcess)] };
        if !can {
            return Err("this WebKit can't end a page's process".into());
        }
        // SAFETY: as above; the selector takes nothing and returns nothing.
        let () = unsafe { msg_send![&*view, _killWebContentProcess] };
        Ok(1)
    }

    /// The page as WebKit draws it, as TIFF bytes.
    #[cfg(feature = "shots")]
    pub fn snapshot(wv: &wry::WebView) -> async_channel::Receiver<Result<Vec<u8>, String>> {
        use objc2_app_kit::NSImage;
        use objc2_foundation::NSError;
        let (tx, rx) = async_channel::bounded(1);
        let done = block2::RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
            // SAFETY: WebKit hands a valid image or nil.
            let tiff = unsafe { image.as_ref() }
                .and_then(|i| i.TIFFRepresentation())
                .map(|d| d.to_vec());
            let _ = tx.try_send(tiff.ok_or_else(|| "WebKit took no snapshot".to_string()));
        });
        // SAFETY: called on the main thread with a live view; WebKit copies the block.
        unsafe {
            wv.webview()
                .takeSnapshotWithConfiguration_completionHandler(None, &done)
        };
        rx
    }
}

/// Native WebView2 controls wry doesn't wrap. WebView2 has no loading flag to poll; it says
/// itself when a load ends on its error page (`watch`), so `watch_load` doesn't run here.
#[cfg(windows)]
mod native {
    use super::Msg;

    /// The address of the page the view shows (WebView2's `Source`), `about:blank` before a tab's
    /// first. Measured with a site that never answers: while a load waits, and once it's stopped,
    /// it's the page on show's still, in a popup too, and changes only as the new page comes
    /// (`SourceChanged`, right before `ContentLoading`).
    pub fn address(wv: &wry::WebView) -> Option<String> {
        wv.url().ok()
    }
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG;
    use webview2_com::{
        CallDevToolsProtocolMethodCompletedHandler, CapturePreviewCompletedHandler,
        ContentLoadingEventHandler, HistoryChangedEventHandler,
    };
    use windows_61::Win32::System::Com::{IStream, STREAM_SEEK_SET};
    use windows_61::Win32::UI::Shell::SHCreateMemStream;
    use windows_61::core::{BOOL, w};
    use wry::WebViewExtWindows as _;

    pub fn can_go_back(wv: &wry::WebView) -> bool {
        let mut can = BOOL::default();
        unsafe { wv.webview().CanGoBack(&mut can) }.is_ok() && can.as_bool()
    }
    pub fn can_go_forward(wv: &wry::WebView) -> bool {
        let mut can = BOOL::default();
        unsafe { wv.webview().CanGoForward(&mut can) }.is_ok() && can.as_bool()
    }
    pub fn is_loading(_: &wry::WebView) -> bool {
        false
    }
    pub fn go_back(wv: &wry::WebView) {
        let _ = unsafe { wv.webview().GoBack() };
    }
    pub fn go_forward(wv: &wry::WebView) {
        let _ = unsafe { wv.webview().GoForward() };
    }
    pub fn stop(wv: &wry::WebView) {
        let _ = unsafe { wv.webview().Stop() };
    }
    /// Trackers blocked as Edge's Strict tracking prevention blocks them, or let through as far
    /// as its default (Balanced) does. The level is the profile's: one call covers every tab,
    /// from the next page each loads.
    pub fn block_trackers(wv: &wry::WebView, on: bool) {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
            COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT, ICoreWebView2_13, ICoreWebView2Profile3,
        };
        use windows_61::core::Interface as _;
        let level = if on {
            COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT
        } else {
            COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED
        };
        // SAFETY: COM calls on the tab's own WebView2, on the thread that made it; an older
        // runtime without these interfaces answers with an error.
        let set = unsafe {
            wv.webview()
                .cast::<ICoreWebView2_13>()
                .and_then(|w| w.Profile())
                .and_then(|p| p.cast::<ICoreWebView2Profile3>())
                .and_then(|p| p.SetPreferredTrackingPreventionLevel(level))
        };
        if let Err(e) = set {
            tracing::warn!("couldn't set the Browser's tracking prevention: {e}");
        }
    }
    /// Reload past the cache, as WKWebView's `reloadFromOrigin` does.
    pub fn hard_reload(wv: &wry::WebView) {
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
        if unsafe {
            wv.webview().CallDevToolsProtocolMethod(
                w!("Page.reload"),
                w!(r#"{"ignoreCache":true}"#),
                &done,
            )
        }
        .is_err()
        {
            let _ = wv.reload();
        }
    }

    /// Report what the page-load handler doesn't: a load that ended on WebView2's own error page
    /// (Trek shows its error page instead, as on macOS), and history moving within a page (a
    /// fragment, `pushState`), which changes back and forward without a new load. The error page
    /// is only noted here: the load's `NavigationCompleted` says why it failed, and sends the one
    /// message for it (`webview2::hook`).
    pub fn watch(wv: &wry::WebView, tab: u64, tx: &async_channel::Sender<Msg>) {
        let webview = wv.webview();
        let on_error = ContentLoadingEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut error = BOOL::default();
            let mut navigation = 0u64;
            unsafe {
                args.IsErrorPage(&mut error)?;
                args.NavigationId(&mut navigation)?;
            }
            if error.as_bool() {
                super::webview2::error_page_shown(navigation);
            }
            Ok(())
        }));
        let moved = tx.clone();
        let on_history = HistoryChangedEventHandler::create(Box::new(move |_, _| {
            let _ = moved.try_send(Msg::History(tab));
            Ok(())
        }));
        let mut token = 0;
        unsafe {
            let _ = webview.add_ContentLoading(&on_error, &mut token);
            let _ = webview.add_HistoryChanged(&on_history, &mut token);
        }
    }

    /// End the page's own process, as a crash would (the capture build's `browser crash`): each
    /// renderer WebView2 lists for the tab's environment (another tab's page sharing one ends
    /// with it). How many ended.
    #[cfg(feature = "shots")]
    pub fn end_page_process(wv: &wry::WebView) -> Result<usize, String> {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_PROCESS_KIND, COREWEBVIEW2_PROCESS_KIND_RENDERER, ICoreWebView2_2,
            ICoreWebView2Environment8,
        };
        use windows_61::core::Interface as _;
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_TERMINATE, TerminateProcess,
        };
        // SAFETY: COM calls on the tab's own WebView2, on the thread that made it; an older
        // runtime without these interfaces answers with an error.
        let infos = unsafe {
            wv.webview()
                .cast::<ICoreWebView2_2>()
                .and_then(|w| w.Environment())
                .and_then(|e| e.cast::<ICoreWebView2Environment8>())
                .and_then(|e| e.GetProcessInfos())
        }
        .map_err(|e| format!("WebView2 won't list its processes: {e}"))?;
        let mut count = 0u32;
        // SAFETY: as above.
        unsafe { infos.Count(&mut count) }.map_err(|e| e.to_string())?;
        let mut ended = 0;
        for i in 0..count {
            let (mut pid, mut kind) = (0i32, COREWEBVIEW2_PROCESS_KIND::default());
            // SAFETY: as above, on the collection WebView2 just handed over.
            unsafe {
                let info = infos.GetValueAtIndex(i).map_err(|e| e.to_string())?;
                info.ProcessId(&mut pid).map_err(|e| e.to_string())?;
                info.Kind(&mut kind).map_err(|e| e.to_string())?;
            }
            if kind != COREWEBVIEW2_PROCESS_KIND_RENDERER {
                continue;
            }
            // SAFETY: plain calls on a handle that's checked, used once and closed.
            unsafe {
                let process = OpenProcess(PROCESS_TERMINATE, 0, pid as u32);
                if !process.is_null() {
                    if TerminateProcess(process, 1) != 0 {
                        ended += 1;
                    }
                    CloseHandle(process);
                }
            }
        }
        Ok(ended)
    }

    /// Ask WebView2 to suspend the page of a hidden view (`suspend`): its scripts and timers stop
    /// and its renderer gives memory back, the page kept as it was; it wakes as it's shown again
    /// (`resume`). WebView2 declines one that plays sound, among others; it's said in the log.
    pub fn try_suspend(wv: &wry::WebView, tab: u64) {
        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
        use webview2_com::TrySuspendCompletedHandler;
        use windows_61::core::Interface as _;
        let done = TrySuspendCompletedHandler::create(Box::new(move |result, suspended| {
            if result.is_err() || !suspended {
                tracing::info!("browser: WebView2 didn't suspend tab {tab}'s page");
            }
            Ok(())
        }));
        // SAFETY: COM calls on the view's own thread; an older runtime without the interface
        // answers with an error.
        let asked = unsafe {
            wv.webview()
                .cast::<ICoreWebView2_3>()
                .and_then(|w| w.TrySuspend(&done))
        };
        if let Err(e) = asked {
            tracing::info!("browser: WebView2 can't suspend pages: {e}");
        }
    }

    /// Wake a page `try_suspend` put to sleep (WebView2 does it itself as the view shows; asked
    /// first, so it draws at once).
    pub fn resume(wv: &wry::WebView) {
        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
        use windows_61::core::Interface as _;
        // SAFETY: as `try_suspend`.
        unsafe {
            if let Ok(w) = wv.webview().cast::<ICoreWebView2_3>() {
                let _ = w.Resume();
            }
        }
    }

    /// Whether the page plays sound (WebView2's own account): it isn't suspended.
    pub fn plays_media(wv: &wry::WebView) -> bool {
        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
        use windows_61::core::Interface as _;
        let mut playing = BOOL::default();
        // SAFETY: as `try_suspend`.
        unsafe {
            wv.webview()
                .cast::<ICoreWebView2_8>()
                .and_then(|w| w.IsDocumentPlayingAudio(&mut playing))
        }
        .is_ok()
            && playing.as_bool()
    }

    /// The page as the view shows it: PNG bytes at the view's size in device pixels, which is what
    /// the macOS crop of the window comes to. Answers once WebView2 has drawn it (on this thread's
    /// message loop); a view closed first drops the sender, so the receiver ends instead of hanging.
    pub fn capture_png(wv: &wry::WebView) -> async_channel::Receiver<Result<Vec<u8>, String>> {
        let (tx, rx) = async_channel::bounded(1);
        let started = (|| -> Result<(), String> {
            let stream = unsafe { SHCreateMemStream(None) }
                .ok_or("Couldn't make room for the screenshot.")?;
            let (out, done) = (stream.clone(), tx.clone());
            let handler = CapturePreviewCompletedHandler::create(Box::new(move |result| {
                let png = result
                    .map_err(|e| e.message())
                    .and_then(|()| read_all(&out));
                let _ = done.try_send(png);
                Ok(())
            }));
            unsafe {
                wv.webview().CapturePreview(
                    COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
                    &stream,
                    &handler,
                )
            }
            .map_err(|e| e.message())
        })();
        if let Err(e) = started {
            let _ = tx.try_send(Err(e));
        }
        rx
    }

    fn read_all(stream: &IStream) -> Result<Vec<u8>, String> {
        unsafe { stream.Seek(0, STREAM_SEEK_SET, None) }.map_err(|e| e.message())?;
        let mut out = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0u32;
            unsafe { stream.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut read)) }
                .ok()
                .map_err(|e| e.message())?;
            if read == 0 {
                break;
            }
            out.extend_from_slice(&buf[..read as usize]);
        }
        if out.is_empty() {
            Err("The page didn't draw.".into())
        } else {
            Ok(out)
        }
    }

    /// Put the view at `rect` (window points, top-left origin; already on whole device pixels).
    pub fn place(wv: &wry::WebView, (x, y, w, h): (f64, f64, f64, f64)) {
        let _ = wv.set_bounds(wry::Rect {
            position: wry::dpi::LogicalPosition::new(x, y).into(),
            size: wry::dpi::LogicalSize::new(w, h).into(),
        });
    }

    /// Ask the page for its dark scheme or its light one (CSS `prefers-color-scheme`).
    pub fn set_dark(wv: &wry::WebView, dark: bool) {
        use wry::WebViewExtWindows as _;
        let _ = wv.set_theme(if dark {
            wry::Theme::Dark
        } else {
            wry::Theme::Light
        });
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod native {
    /// The address the view holds (WebKitGTK's `uri`, empty before it has one).
    pub fn address(wv: &wry::WebView) -> Option<String> {
        wv.url().ok().filter(|u| !u.is_empty())
    }
    pub fn can_go_back(_: &wry::WebView) -> bool {
        true
    }
    pub fn can_go_forward(_: &wry::WebView) -> bool {
        true
    }
    pub fn is_loading(_: &wry::WebView) -> bool {
        false
    }
    pub fn go_back(wv: &wry::WebView) {
        let _ = wv.evaluate_script("history.back()");
    }
    pub fn go_forward(wv: &wry::WebView) {
        let _ = wv.evaluate_script("history.forward()");
    }
    pub fn stop(wv: &wry::WebView) {
        let _ = wv.evaluate_script("window.stop()");
    }
    pub fn hard_reload(wv: &wry::WebView) {
        let _ = wv.reload();
    }
    /// For the captures of a window that Linux's Browser has no need of (`capture_png`).
    #[cfg(any(not(target_os = "linux"), feature = "shots"))]
    pub fn window_number(_: &wry::WebView) -> Option<isize> {
        None
    }
    pub fn place(wv: &wry::WebView, (x, y, w, h): (f64, f64, f64, f64)) {
        let _ = wv.set_bounds(wry::Rect {
            position: wry::dpi::LogicalPosition::new(x, y).into(),
            size: wry::dpi::LogicalSize::new(w, h).into(),
        });
    }
    pub fn set_dark(_: &wry::WebView, _: bool) {}

    #[cfg(target_os = "linux")]
    pub use super::webkitgtk::{capture_png, plays_media};
    #[cfg(not(target_os = "linux"))]
    pub fn plays_media(_: &wry::WebView) -> bool {
        false
    }
}

/// Tab ids, from one count: a popup's view is made (and numbered) inside WebKit's call for it,
/// away from the panel.
fn next_tab_id() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// What a view a page opened (`window.open`) must be made from: WebKit's configuration for it
/// (macOS), the environment of the view that opened it (Windows), or that view (Linux). Elsewhere
/// a popup opens as a plain tab.
#[cfg(target_os = "macos")]
type PopupConfig = objc2::rc::Retained<objc2_web_kit::WKWebViewConfiguration>;
#[cfg(windows)]
type PopupConfig = webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment;
#[cfg(target_os = "linux")]
type PopupConfig = webkit2gtk::WebView;
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
type PopupConfig = std::convert::Infallible;

#[cfg(any(target_os = "macos", target_os = "linux"))]
thread_local! {
    /// Popup views made inside WebKit's call, with the tab that opened each, until the panel takes
    /// them (`Msg::Popup`).
    static POPUPS: RefCell<HashMap<u64, (u64, wry::WebView)>> = RefCell::default();
}

/// Events from the native views, bridged onto the GPUI thread.
// The popup, failure and crash events come from `webkit.rs`, which is macOS's.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
enum Msg {
    /// A link out of a site's page (`site`): the person's own browser has it.
    Outside(String),
    Title(u64, String),
    /// `watch_load` gave up on tab `tab`'s load number `seq`: sent through the channel the
    /// view's own events come by, so it's weighed after any of them already sent (a page that
    /// committed and finished while the panel was busy isn't then taken for a failure).
    LoadStalled {
        tab: u64,
        seq: u64,
        url: String,
        why: &'static str,
    },
    Load {
        tab: u64,
        finished: bool,
        url: String,
    },
    Ipc {
        tab: u64,
        origin: String,
        body: String,
    },
    /// A new tab for `url`: a ⌘- or middle-click on macOS (`from`: the page's tab), an extension's
    /// new tab on macOS.
    NewWindow {
        from: Option<u64>,
        url: String,
    },
    /// A page opened tab `id` (`window.open`, `target=_blank`) with `opener` as its
    /// `window.opener`; its view waits in `POPUPS`. `size`: what the page asked for, which makes
    /// it a sheet over its opener.
    Popup {
        id: u64,
        opener: u64,
        url: String,
        size: Option<(f64, f64)>,
        /// The site of the frame in the opener's page that opened it (`None`: the page itself;
        /// empty: a frame of no site's).
        by: Option<String>,
    },
    /// The page closed itself (`window.close()`).
    Closed(u64),
    /// The page waits on the user (`asks.rs`).
    Ask {
        tab: u64,
        id: u64,
        site: String,
        kind: AskKind,
    },
    /// The page went to an address another app opens.
    External {
        tab: u64,
        url: String,
    },
    /// A popup a frame opened by itself went to another app's address: the load is over, nothing
    /// is asked, and a popup with no page yet goes.
    #[cfg(any(target_os = "macos", windows))]
    NotAsked(u64),
    /// The page tried to go to a file of this computer the tab hasn't been allowed
    /// (`file_gate.rs`): the navigation policy stopped it, and the user is asked.
    LocalFile {
        tab: u64,
        url: String,
    },
    /// The navigation policy refused a form submission to another site while an agent's
    /// unapproved action ran in `tab` (`agent.rs` reports it to the agent).
    SubmitBlocked {
        tab: u64,
        url: String,
    },
    /// Loading `url` failed before anything of it showed: WebKit's error.
    LoadFailed {
        tab: u64,
        url: String,
        domain: String,
        code: i64,
    },
    /// The page's web content process ended.
    Crashed(u64),
    /// A page asked Trek's authenticator for a passkey, or took such a request back
    /// (`passkeys.rs`): WebKit's reply handler `id` waits, and `origin` and `main_frame` are
    /// WebKit's own account of the frame that asked.
    #[cfg(target_os = "macos")]
    Passkey {
        tab: u64,
        id: u64,
        origin: trek_passkeys::Origin,
        main_frame: bool,
        body: String,
    },
    /// Tab `tab`'s page, or a frame in it (`frame`: its document's key), at `origin` by the
    /// engine's account, said something about its sign-in fields or what the user sent (`passwords.rs`).
    /// `body` may hold a password.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    Password {
        tab: u64,
        origin: String,
        frame: Option<String>,
        body: zeroize::Zeroizing<String>,
    },
    /// A download started (`path`: where it's saved), or ended.
    Download {
        tab: u64,
        url: String,
        path: PathBuf,
    },
    Downloaded {
        url: String,
        /// Where the file landed, when the view says.
        path: Option<PathBuf>,
        ok: bool,
    },
    /// Whether tab `tab`'s page is drawn dark (`None`: can't tell); see `check_drawn_scheme`.
    Drawn {
        tab: u64,
        dark: Option<bool>,
    },
    /// History moved without a load (a fragment, `pushState`): back and forward may have changed.
    #[cfg(windows)]
    History(u64),
    /// A page in tab `opener` opens `url` (`window.open`, `target=_blank`; `size`: what it asked
    /// for), and WebView2 waits on wry's thread for its view (`webview2::new_window`): the panel
    /// makes it from `from`'s environment and sends it back on `made`, or `None` for no popup.
    #[cfg(windows)]
    OpenPopup {
        opener: u64,
        url: String,
        size: Option<(f64, f64)>,
        from: wry::NewWindowOpener,
        made: std::sync::mpsc::SyncSender<Option<webview2::NewView>>,
    },
    /// Tab `tab`, or a frame in its page, went to `url`, another app's address: sent there `by`,
    /// `user`: by the user's own click or key, or with an address Trek loads for them
    /// (`webview2::who_asks`).
    #[cfg(windows)]
    AppLink {
        tab: u64,
        url: String,
        by: webview2::SentBy,
        user: bool,
    },
}

struct Tab {
    id: u64,
    view: Entity<WebView>,
    /// The page's own zoom (the menu's, ⌘+ with the page's keys): 1 is as the site made it.
    zoom: f64,
    /// What the view was last told: the page's zoom times the interface's (`crate::zoom`), so a
    /// page grows with the rest of Trek.
    zoom_applied: f64,
    page: Page,
    /// Where the page is drawn (window points), as last laid out.
    frame: Rc<std::cell::Cell<Bounds<Pixels>>>,
    /// The scheme the view was last asked for: dark or not (`None`: not yet).
    dark: Option<bool>,
    /// Reloads left for a page drawn in the scheme it was asked for before (see
    /// `scheme_lags_a_load`): one when the tab opens (Google's own note of the scheme may be
    /// from before), two each time its scheme changes (the first load after it comes in the
    /// old one).
    scheme_reloads: u8,
    /// The tab whose page opened this one (`window.opener`): it comes back to the front when
    /// this one closes.
    opener: Option<u64>,
    /// The size a popup's page asked for, while it shows as a sheet over its opener (a sign-in
    /// window, say) rather than as a tab's whole page.
    sheet: Option<(f64, f64)>,
    /// When the page's process last ended: once it's reloaded, twice in a minute it's an error.
    crashed: Option<Instant>,
    /// An agent's script ran in this tab's page's own world (Windows' fallback when its isolated
    /// world couldn't be made): its probe can't be trusted, so every agent action here asks
    /// (`agent.rs`). The fallback sets it itself, as it falls back (`isolated::Untrusted`).
    untrusted_probe: isolated::Untrusted,
    /// When it was last the tab in front (now, while it is): idle tabs are suspended (`suspend`).
    seen: Instant,
    /// The user marked it "Keep awake" (its menu in the strip): never suspended.
    keep_awake: bool,
    /// WebView2 was asked to suspend its page (`native::try_suspend`); it wakes as it's shown.
    #[cfg(windows)]
    suspended: bool,
    /// The Trek bot whose browser profile it's in (its own sign-ins and cookies); none: the
    /// user's. Its popups and the links it opens in new tabs are in it too.
    profile: Option<String>,
}

impl Tab {
    /// Whether it's a popup that still holds its opener's blank document, and is at the opener's
    /// address.
    fn on_openers_blank(&self) -> bool {
        self.opener.is_some() && self.page.committed_seq == 0
    }
}

/// Tabs where an agent's action that the user didn't approve as a form submission is under way:
/// the page's navigation policy refuses a form submission to another site meanwhile, since the
/// page's own handlers can still move the form after `agent.js` checked it.
static FORM_GUARDS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<u64>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashSet::new()));

/// Whether tab `id`'s navigation policy should refuse a form submission to another site now.
fn form_guarded(id: u64) -> bool {
    FORM_GUARDS.lock().is_ok_and(|g| g.contains(&id))
}

/// Raise (`on`) or lower the form-submission guard on tab `id`.
fn form_guard(id: u64, on: bool) {
    if let Ok(mut g) = FORM_GUARDS.lock() {
        if on {
            g.insert(id);
        } else {
            g.remove(&id);
        }
    }
}

/// The window a native web view is made in, by its raw handle: what a task can carry there in
/// place of the `Window` (see `BrowserPanel::build_view`). The editor's preview uses it too.
#[derive(Clone, Copy)]
pub(crate) struct ParentWindow(raw_window_handle::RawWindowHandle);

/// Whether `watch_load` should give up on a load that hasn't committed: its view stopped
/// loading without a page (`loading` now, `seen_loading` at any look so far), never started
/// within 1.5 s, or has been loading for 90 s. A view still loading is waited on, however slow
/// the network or its web process is to start.
fn load_stalled(loading: bool, seen_loading: bool, elapsed: Duration) -> bool {
    if loading {
        return elapsed >= Duration::from_secs(90);
    }
    seen_loading || elapsed >= Duration::from_millis(1500)
}

impl ParentWindow {
    /// `None` where there's no native window (GPUI's test windows), and on Linux where a web view
    /// can't go (`linux_gtk::web_view_parent`).
    pub(crate) fn of(window: &Window) -> Option<Self> {
        let raw = raw_window_handle::HasWindowHandle::window_handle(window)
            .ok()
            .map(|h| h.as_raw())?;
        #[cfg(target_os = "linux")]
        let raw = crate::linux_gtk::web_view_parent(raw)?;
        Some(Self(raw))
    }
}

impl raw_window_handle::HasWindowHandle for ParentWindow {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        // SAFETY: the handle is the window of the view that took it, and only a task of that
        // view's uses it: the task goes with the view, which goes before its window does.
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(self.0) })
    }
}

/// What a tab knows of its page, kept up to date from its view's events. Nothing here touches
/// the view, so the bookkeeping is the same on every platform (and tested without one).
struct Page {
    /// The page's URL (`trek://newtab/…` for internal pages).
    url: String,
    /// The address that failed to load, while the error page is showing.
    failed: Option<String>,
    /// The error page’s heading (its tab says it too), when it was given one.
    failed_heading: Option<asks::Heading>,
    title: String,
    favicon: Option<Arc<Image>>,
    favicon_url: Option<String>,
    loading: bool,
    can_back: bool,
    can_forward: bool,
    /// Hidden until the first page paints, so a new view never flashes white.
    ready: bool,
    /// Navigation bookkeeping for load-failure detection.
    nav_seq: u64,
    committed_seq: u64,
}

impl Page {
    /// A view just created on `url`, its first load under way.
    fn new(url: &str) -> Self {
        Self {
            url: url.to_string(),
            failed: None,
            failed_heading: None,
            title: String::new(),
            favicon: None,
            favicon_url: None,
            loading: true,
            can_back: false,
            can_forward: false,
            ready: false,
            nav_seq: 1,
            committed_seq: 0,
        }
    }

    /// Load number `seq` is still the one asked for, and nothing has committed for it.
    fn uncommitted(&self, seq: u64) -> bool {
        self.nav_seq == seq && self.committed_seq < seq
    }

    /// The panel asked for a new load; its number, for `watch_load`.
    fn navigating(&mut self) -> u64 {
        self.nav_seq += 1;
        self.loading = true;
        self.failed = None;
        self.nav_seq
    }

    /// The view started (`finished` false) or finished loading `url`.
    fn loaded(&mut self, finished: bool, url: String) {
        let internal = url.starts_with("trek://");
        if finished {
            self.loading = false;
            self.ready = true;
        } else {
            if host_of(&url) != host_of(&self.url) {
                self.favicon = None;
                self.favicon_url = None;
            }
            self.committed_seq = self.nav_seq;
            self.loading = true;
            if !url.starts_with(ERROR_URL) {
                self.failed = None;
            }
        }
        self.url = url;
        if internal {
            self.title.clear();
        }
    }

    /// Loading `url` failed: the error page takes over. Returns its address, for the view.
    /// `why`: its heading and what went wrong, when WebKit said (else it says the site can't be
    /// reached).
    fn failed_to_load(&mut self, url: String, why: Option<(asks::Heading, &str)>) -> String {
        let query = why
            .map(|(h, why)| {
                format!(
                    "?h={}&why={}",
                    percent_encode(&h.title()),
                    percent_encode(why)
                )
            })
            .unwrap_or_default();
        let error_page = format!("{ERROR_URL}{query}#{}", percent_encode(&url));
        self.loading = false;
        self.failed = Some(url);
        self.failed_heading = why.map(|(heading, _)| heading);
        self.nav_seq += 1;
        self.ready = true;
        error_page
    }

    /// The user stopped the load.
    fn stopped(&mut self) {
        self.loading = false;
        self.nav_seq += 1;
    }

    fn is_start(&self) -> bool {
        self.url.starts_with("trek://") && self.failed.is_none()
    }

    /// The address shown in the URL bar ("" on the start page). One that failed to load is there
    /// once Trek's error page is, not over the page before it.
    fn address(&self) -> String {
        match &self.failed {
            Some(u) if self.url.starts_with("trek://") => u.clone(),
            Some(_) => self.url.clone(),
            None if self.url.starts_with("trek://") => String::new(),
            None => self.url.clone(),
        }
    }

    /// What its tab says; an agent listing the tabs reads it in English.
    fn label(&self) -> Said {
        if self.is_start() {
            return said!("browser-tab-new");
        }
        if self.failed.is_some() {
            return self.failed_heading.unwrap_or(asks::Heading::Reach).tab();
        }
        if !self.title.trim().is_empty() {
            return self.title.trim().into();
        }
        host_of(&self.url)
            .unwrap_or_else(|| self.url.clone())
            .into()
    }
}

/// How long a page screenshot may take before Trek gives up on it.
#[cfg(any(windows, target_os = "linux"))]
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(10);

/// The page screenshots asked for, one at a time. WebView2 never answers one for a view it isn't
/// drawing, so each is given a number and the first of its answer and its timeout wins.
#[cfg(any(windows, target_os = "linux"))]
#[derive(Default)]
struct Captures {
    last: u64,
    waiting: Option<u64>,
}

#[cfg(any(windows, target_os = "linux"))]
impl Captures {
    /// A screenshot starts; its number.
    fn begin(&mut self) -> u64 {
        self.last += 1;
        self.waiting = Some(self.last);
        self.last
    }

    /// Screenshot `id` answered or ran out of time: whether it was still being waited for.
    fn end(&mut self, id: u64) -> bool {
        self.waiting.take_if(|waiting| *waiting == id).is_some()
    }
}

/// A tab kept from the last launch (`browser_tabs`) that hasn't come to the front since: in the
/// strip by its title, its view made the first time it's shown (`wake`), so a launch with many
/// tabs kept loads one page, not all of them.
struct Waiting {
    id: u64,
    kept: KeptTab,
    /// Its view is being made (it's in front): the tab joins `tabs` in its place shortly.
    waking: bool,
    /// It was suspended for being idle (`suspend`), not kept from the last launch.
    suspended: bool,
    /// Its favicon as it last showed (its address and the image), a suspended tab's.
    favicon: Option<(String, Arc<Image>)>,
    /// A picture of its page as it was suspended (JPEG, one pixel a point), shown in the page's
    /// place as it wakes, until the page paints.
    snapshot: Option<Arc<[u8]>>,
}

/// How long the Browser waits after a change before keeping its tabs (`tabs_changed`): a page
/// loading says so several times.
const SAVE_AFTER: Duration = Duration::from_millis(800);

/// Whether the Browser keeps its tabs between launches (Settings › Tools › Browser).
pub fn keeps_tabs(ws: &Workspace) -> bool {
    !ws.settings.browser.keep_tabs_off
}

/// The switch was turned off (Settings, or the Browser's ⋯ menu): what was kept goes now, though
/// no Browser is open to see it.
pub fn forget_kept_tabs() {
    if let Err(e) = browser_tabs::forget(&browser_tabs::path()) {
        tracing::warn!("browser tabs: couldn't delete what was kept: {e}");
    }
}

/// Whether the next Browser of the main window should open at launch: it was the tool on show
/// when Trek last ran, with the switch on.
pub fn shown_at_launch(ws: &Workspace) -> bool {
    keeps_tabs(ws) && browser_tabs::load(&browser_tabs::path()).is_some_and(|k| k.shown)
}

pub struct BrowserPanel {
    workspace: Entity<Workspace>,
    /// One site's page rather than a browser (`site`): no strip, no address, no agents.
    site: Option<site::Site>,
    tabs: Vec<Tab>,
    active: u64,
    address: Entity<InputState>,
    editing: bool,
    /// Set by the right panel: false when the Browser tool isn't on screen.
    visible: bool,
    menu_open: bool,
    /// The Extensions page (Windows), in the page's place while it's open.
    extensions: Option<(Entity<ExtensionsPage>, Subscription)>,
    /// The ad blocker every Browser shares (`browser_adblock`).
    adblock: Entity<AdBlocker>,
    /// Its lists as this Browser's views have them (macOS, Linux).
    #[cfg(not(windows))]
    adblock_applied: Vec<browser_adblock::webkit::List>,
    /// The tab whose site was just allowed: its view goes without the lists until they're
    /// compiled again with the site let through (macOS).
    #[cfg(not(windows))]
    adblock_paused: Option<u64>,
    /// Load the page in front again once the lists next change (a site no longer allowed).
    #[cfg(not(windows))]
    adblock_reload: bool,
    picking: bool,
    /// A part is being picked for a board of screens (`bring`): where its picture goes.
    part_wanted: Option<async_channel::Sender<Result<crate::designs::Page, trek_i18n::Said>>>,
    /// A page is being taken for one, and is scrolled meanwhile.
    taking: bool,
    /// Asks the picker what the user picked, while `picking` (`watch_pick`).
    pick_watch: Option<Task<()>>,
    /// What the picker last answered Trek (`waiting`, `pick`, `cancel`, `gone`), with ` (page)`
    /// when it ran in the page's own world: the capture build's `browser expect heard:`.
    pick_heard: Option<String>,
    capturing: bool,
    #[cfg(any(windows, target_os = "linux"))]
    captures: Captures,
    unavailable: bool,
    /// Light-only pages are being darkened (see `force_dark_js`).
    forced_dark: bool,
    tx: async_channel::Sender<Msg>,
    /// CSS custom properties for internal pages, shared with every view's protocol handler.
    page_vars: Rc<RefCell<String>>,
    /// Decoded favicons by URL (`None` when the icon couldn't be fetched or decoded).
    favicons: HashMap<String, Option<Arc<Image>>>,
    /// Agents using the browser (`agent.rs`).
    agent: agent::Driver,
    /// What pages wait on the user for, oldest first; the bar shows the front tab's first.
    asks: Vec<Ask>,
    /// What's asked above the page, as drawn: a question waits a moment before it takes a click.
    above: Settling<Above>,
    /// The text field of a `prompt` on show, by its ask's id (and its Enter).
    prompt: Option<(u64, Entity<InputState>, Subscription)>,
    /// Passkey requests pages wait on the user for (`passkeys.rs`); the bar shows the front
    /// tab's.
    #[cfg(target_os = "macos")]
    passkeys: Vec<passkeys::PasskeyAsk>,
    /// What tabs' pages said about their sign-in fields, and the saved-password bar
    /// (`passwords.rs`).
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    passwords: passwords::State,
    /// The page area, as last laid out (a popup's sheet is sized to fit it).
    area: Rc<std::cell::Cell<Bounds<Pixels>>>,
    /// Downloads under way: where each is saved and the tab that started it, by its URL (the
    /// same file twice: in order).
    downloads: HashMap<String, std::collections::VecDeque<(PathBuf, u64)>>,
    /// Tabs kept from the last launch, not shown since (`Waiting`).
    waiting: Vec<Waiting>,
    /// The strip's order while tabs wait: every tab's id, made or waiting, as they were kept.
    /// Tabs opened since go after them.
    order: Vec<u64>,
    /// This Browser keeps its tabs between launches: the main window's, outside tests.
    keeper: bool,
    /// The switch as last seen: turned on, the tabs are kept at once.
    keeping: bool,
    /// The Browser is the tool in front of the open panel (`set_shown`): kept, so the next
    /// launch opens it.
    shown: bool,
    /// Tabs whose page an agent opened or moved while the user wasn't looking at it: not kept
    /// until the user has seen it (an agent's thread is gone by the next launch).
    agent_unseen: HashSet<u64>,
    /// The checkouts the user opened to pay on: no agent acts there (`checkout.rs`).
    checkouts: checkout::Checkouts,
    /// A save of the tabs is due (`tabs_changed`).
    save_due: bool,
    /// Tabs being suspended (`begin_suspend`): their page asked, their picture taken.
    suspending: HashSet<u64>,
    /// Tabs a sweep chose, waiting their turn (`suspend::AT_ONCE` at a time).
    suspend_queue: std::collections::VecDeque<u64>,
    /// The picture of a suspended tab waking in front, until its page paints (`show_tab`).
    snapshot_shown: Option<(u64, Arc<RenderImage>)>,
    /// Pictures no longer shown, for `render` to free (their textures are the window's).
    stale_snapshots: Vec<Arc<RenderImage>>,
    /// The strip's menu for a tab (right-click): which tab, and where.
    tab_menu: Option<(u64, Point<Pixels>)>,
    /// The window's pixels a point, as last drawn: a page's picture is kept one pixel a point.
    scale: f32,
    _tasks: Vec<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

/// The Settings switch for passkeys (macOS): views made from now on, popups included, answer
/// passkey requests with Trek's authenticator (`on`), or leave them to WebKit.
#[cfg(target_os = "macos")]
pub fn set_passkeys(on: bool) {
    passkeys::set_enabled(on);
}

/// Saved passwords in the Browser on or off (Settings › Passwords & Keys), for tabs opened
/// from now on.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn set_passwords(on: bool) {
    passwords::set_enabled(on);
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) use passwords::{asks_an_administrator as password_asks_an_administrator, waits};

/// Why this computer can't have saved passwords, in plain words; `None` where it can. Not on the
/// main thread.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) fn passwords_off_here() -> Option<trek_i18n::Said> {
    passwords::why_off()
}

/// Whether the saved passwords are behind a locked keyring, which only the user's own click opens.
/// Not on the main thread.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) fn passwords_shut_here() -> bool {
    passwords::is_shut()
}

/// Open `url` in Safari, for a site that won't work in an embedded view (one that wants a
/// passkey kept in iCloud Keychain, say: Trek's Browser has only its own).
fn open_in_safari(url: &str) {
    let _ = std::process::Command::new("/usr/bin/open")
        .args(["-a", "Safari", url])
        .spawn();
}

/// Where an isolated run saves a download wry named `name` (`file (2).txt`: numbered against
/// another folder): `dir`, under the name the page gave, numbered against `dir` alone.
/// Files a double-click runs, or follows elsewhere, with no installer or warning of its own in the
/// way: launchers and links on every desktop. Installers (`.exe`, `.msi`, `.pkg`, `.dmg`) aren't
/// here: one the user chose to download is the point, and the system checks those as it opens
/// them.
const RUNS_WHEN_OPENED: [&str; 12] = [
    ".desktop",
    ".lnk",
    ".url",
    ".scf",
    ".command",
    ".tool",
    ".webloc",
    ".inetloc",
    ".terminal",
    ".appref-ms",
    ".application",
    ".library-ms",
];

/// What Windows runs when opened as well: scripts for its own hosts (cmd, Windows Script Host,
/// HTML applications), screen savers and old program shortcuts. Elsewhere these are ordinary files
/// (a `.js` file is source).
const RUNS_WHEN_OPENED_ON_WINDOWS: [&str; 14] = [
    ".bat", ".cmd", ".ps1", ".vbs", ".vbe", ".js", ".jse", ".wsf", ".wsh", ".hta", ".scr", ".pif",
    ".cpl", ".jar",
];

/// Where a download the page names `suggested` is kept, in `dir`: its last part only, with no
/// leading dots (not a hidden file, not `..`), a file the desktop would run when opened
/// (`.desktop`, `.lnk`, `.url`…) kept as `name.download`, and numbered past a file already there.
fn download_destination(dir: &Path, suggested: &Path) -> PathBuf {
    let name = suggested
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .trim_start_matches(['.', ' '])
        .trim_end();
    let name = if name.is_empty() { "download" } else { name };
    let lower = name.to_ascii_lowercase();
    let runs = RUNS_WHEN_OPENED.iter().any(|e| lower.ends_with(e))
        || (cfg!(windows)
            && RUNS_WHEN_OPENED_ON_WINDOWS
                .iter()
                .any(|e| lower.ends_with(e)));
    if runs {
        isolated_download(dir, &format!("{name}.download"))
    } else {
        isolated_download(dir, name)
    }
}

fn isolated_download(dir: &Path, name: &str) -> PathBuf {
    let (stem, ext) = match name.rfind('.') {
        Some(dot) if dot > 0 => (&name[..dot], &name[dot..]),
        _ => (name, ""),
    };
    // wry's numbering: " (n)" at the end of the name's stem.
    let stem = stem
        .strip_suffix(')')
        .and_then(|s| s.rsplit_once(" ("))
        .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map_or(stem, |(base, _)| base);
    let mut path = dir.join(format!("{stem}{ext}"));
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    path
}

#[cfg(test)]
mod isolated_download_tests {
    use super::isolated_download;

    #[test]
    fn a_download_is_a_name_in_downloads() {
        use super::download_destination;
        let dir = std::env::temp_dir().join(format!("trek-dl-dest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let at = |s: &str| download_destination(&dir, std::path::Path::new(s));
        assert_eq!(
            at("/home/u/.config/autostart/x.desktop"),
            dir.join("x.desktop.download")
        );
        assert_eq!(at("/home/u/Downloads/../.bashrc"), dir.join("bashrc"));
        assert_eq!(at("/home/u/Downloads/.."), dir.join("download"));
        assert_eq!(
            at("C:/Users/u/Downloads/Report.LNK"),
            dir.join("Report.LNK.download")
        );
        assert_eq!(at("report.pdf"), dir.join("report.pdf"));
        assert_eq!(
            at("Invoice.application"),
            dir.join("Invoice.application.download")
        );
        assert_eq!(
            at("setup.exe"),
            dir.join("setup.exe"),
            "an installer the user chose"
        );
        if cfg!(windows) {
            assert_eq!(at("run.BAT"), dir.join("run.BAT.download"));
            assert_eq!(at("x.vbs"), dir.join("x.vbs.download"));
            assert_eq!(at("app.js"), dir.join("app.js.download"));
        } else {
            assert_eq!(at("app.js"), dir.join("app.js"), "source, off Windows");
        }
        std::fs::write(dir.join("report.pdf"), "").unwrap();
        assert_eq!(at("/elsewhere/report.pdf"), dir.join("report (1).pdf"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_isolated_download_is_numbered_against_its_own_folder() {
        let dir = std::env::temp_dir().join(format!("trek-isolated-dl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            isolated_download(&dir, "live-check (3).txt"),
            dir.join("live-check.txt")
        );
        std::fs::write(dir.join("live-check.txt"), "").unwrap();
        assert_eq!(
            isolated_download(&dir, "live-check (3).txt"),
            dir.join("live-check (1).txt")
        );
        assert_eq!(isolated_download(&dir, "notes"), dir.join("notes"));
        assert_eq!(
            isolated_download(&dir, "report (final).pdf"),
            dir.join("report (final).pdf"),
            "only wry's numbers go"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Answer what waits on ask `id`: WebKit's handler (`webkit.rs`), WebView2's deferral
/// (`webview2.rs`) or WebKitGTK's dialog (`webkitgtk.rs`).
fn reply_to_page(id: u64, reply: &Reply) {
    #[cfg(target_os = "macos")]
    webkit::answer(id, reply);
    #[cfg(windows)]
    webview2::answer(id, reply);
    #[cfg(target_os = "linux")]
    webkitgtk::answer(id, reply);
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    let _ = (id, reply);
}

/// An address as the field shows it at rest: its host, and the path after it ("" for a site's
/// first page). A name before the host (`name@host`) isn't the site, so it's left out.
fn host_and_path(address: &str) -> (String, String) {
    let Some((_, after)) = split_scheme(address) else {
        return (address.to_string(), String::new());
    };
    let (host, path) = after.split_at(after.find(['/', '?', '#']).unwrap_or(after.len()));
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    let path = if path == "/" { "" } else { path };
    (host.to_string(), path.to_string())
}

/// `url`'s scheme and what follows its `://`; `None` for an address without a host's place
/// (`about:blank`, `data:`). A document a page made is at its site's address (`blob:https://…`).
fn split_scheme(url: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let name = scheme.strip_prefix("blob:").unwrap_or(scheme);
    let named = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.');
    (!name.is_empty() && name.bytes().all(named)).then_some((scheme, rest))
}

fn host_of(url: &str) -> Option<String> {
    let (_, rest) = split_scheme(url)?;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit_once('@').map(|(_, h)| h).unwrap_or(host);
    (!host.is_empty()).then(|| host.strip_prefix("www.").unwrap_or(host).to_string())
}

/// Scheme, host and port of `url` (everything before its path); `None` when it has no authority.
fn origin_of(url: &str) -> Option<&str> {
    let (scheme, rest) = split_scheme(url)?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    Some(&url[..scheme.len() + 3 + end])
}

/// `url` as the log names it: without its query or fragment, where sign-in codes and tokens travel
/// (`?code=…`, `#access_token=…`), nor a name and password before its host. The log may go with
/// feedback.
fn for_log(url: &str) -> String {
    let url = &url[..url.find(['?', '#']).unwrap_or(url.len())];
    match url.split_once("://") {
        Some((scheme, rest)) => {
            let end = rest.find('/').unwrap_or(rest.len());
            let host = rest[..end]
                .rsplit_once('@')
                .map_or(&rest[..end], |(_, h)| h);
            format!("{scheme}://{host}{}", &rest[end..])
        }
        None => url.to_string(),
    }
}

/// `a` and `b` are on one origin: what a page can move between by the history API, and no more.
fn same_origin(a: &str, b: &str) -> bool {
    matches!((origin_of(a), origin_of(b)), (Some(x), Some(y)) if x.eq_ignore_ascii_case(y))
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The reason Trek's error page at `url` gives (`failed_to_load`'s `why`), if it's that page.
#[cfg(any(test, feature = "shots"))]
fn error_page_why(url: &str) -> Option<String> {
    let query = url.strip_prefix(ERROR_URL)?.split('#').next()?;
    let why = query
        .trim_start_matches('?')
        .split('&')
        .find_map(|pair| pair.strip_prefix("why="))?;
    let bytes = why.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(b)) => {
                out.push(b);
                at += 3;
            }
            (b, _) => {
                out.push(b);
                at += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// "3000" → http://localhost:3000, "example.com" → https://example.com, anything else searches Google.
fn normalize(input: &str) -> String {
    let t = input.trim();
    if t.is_empty() {
        return START_URL.into();
    }
    if t.chars().all(|c| c.is_ascii_digit()) && t.len() <= 5 {
        return format!("http://localhost:{t}");
    }
    let port = t
        .strip_prefix(':')
        .map(|r| r.split(['/', '?', '#']).next().unwrap_or(""));
    if port.is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
        return format!("http://localhost{t}");
    }
    if ["localhost", "127.0.0.1", "0.0.0.0", "[::1]"]
        .iter()
        .any(|h| t.starts_with(h))
    {
        return format!("http://{t}");
    }
    if t.contains("://") || t.starts_with("about:") || t.starts_with("data:") {
        return t.to_string();
    }
    // An app's address (`mailto:a@b.c`, `tel:+1…`), not a host and port (`dev.box:8080`).
    if let Some(scheme) = asks::scheme_of(t)
        && !t.contains(char::is_whitespace)
        && !t[scheme.len() + 1..].starts_with(|c: char| c.is_ascii_digit())
        && asks::link_kind(t) == asks::LinkKind::App
    {
        return t.to_string();
    }
    let host = t.split(['/', '?', '#']).next().unwrap_or("");
    let looks_like_host = !t.contains(char::is_whitespace)
        && (host.contains('.') && !host.ends_with('.') || host.contains(':'));
    if looks_like_host {
        return format!("https://{t}");
    }
    format!("https://www.google.com/search?q={}", percent_encode(t))
}

fn css_color(c: Hsla) -> String {
    let c = c.to_rgb();
    format!(
        "rgba({:.0},{:.0},{:.0},{:.3})",
        c.r * 255.,
        c.g * 255.,
        c.b * 255.,
        c.a
    )
}

/// Trek's theme as CSS variables for the internal pages: the colours, corners and type the app's
/// own controls have (docs/CONTROLS.md).
fn page_vars(cx: &App) -> String {
    use gpui_kit::component::face;
    let theme = cx.theme();
    let dark = theme.mode.is_dark();
    let fg = theme.foreground;
    let (plain, field) = (face::plain(fg, cx), face::field(cx));
    let quiet = face::quiet(fg, fg, cx);
    // In the page's `style` attribute, between single quotes.
    let family = |name: &str| format!("'{}'", name.replace(['\'', '"', '\\', '<', ';'], ""));
    let corner = |r: f32| format!("{r}px");
    [
        ("--bg", css_color(theme.background)),
        ("--fg", css_color(fg)),
        ("--muted", css_color(theme.muted_foreground)),
        ("--border", css_color(theme.border)),
        ("--line", css_color(plain.rest.edge)),
        ("--field", css_color(field.rest.edge)),
        ("--field-hover", css_color(field.hover.edge)),
        ("--ring", css_color(theme.ring)),
        ("--hover", css_color(quiet.hover.fill)),
        ("--main", css_color(theme.primary)),
        ("--main-hover", css_color(theme.primary_hover)),
        ("--on-main", css_color(theme.primary_foreground)),
        ("--ok", css_color(crate::palette::emerald(cx))),
        ("--control", corner(fluent::control(radius::CONTROL))),
        ("--font", family(&theme.font_family)),
        ("--mono", family(&theme.mono_font_family)),
        (
            "color-scheme",
            (if dark { "dark" } else { "light" }).to_string(),
        ),
    ]
    .iter()
    .map(|(k, v)| format!("{k}:{v};"))
    .collect()
}

fn internal_page(path: &str, vars: &str) -> (&'static str, Cow<'static, [u8]>) {
    use trek_core::plugins::page::{FONTS_PATH, fonts_css};
    if let Some(face) = path.strip_prefix(FONTS_PATH) {
        let bytes = crate::fonts::face(face).unwrap_or_default();
        return ("font/ttf", Cow::Borrowed(bytes));
    }
    match path {
        // The mark in the page's theme (`page_vars` says which): Night's post is cream, for a
        // dark page, Paper's near-black.
        "/mark.png" => (
            "image/png",
            Cow::Owned(crate::assets::brand_bytes(mark_image(vars)).unwrap_or_default()),
        ),
        _ => (
            "text/html; charset=utf-8",
            // The image's address names the theme, so a page drawn again after the theme
            // changed doesn't keep the other theme's mark from the web view's cache (Night's
            // cream post is all but invisible on Paper's white).
            Cow::Owned(
                start_page_words()
                    .replace("/*VARS*/", vars)
                    .replace("/*FONTS*/", &fonts_css())
                    .replace(
                        "src=\"/mark.png\"",
                        &format!("src=\"/{}\"", mark_address(vars)),
                    )
                    .into_bytes(),
            ),
        ),
    }
}

/// The start page in the language Trek is in: each `[[name]]` in it, in its text or an
/// attribute's, is a text of the catalog's.
fn start_page_words() -> String {
    let code = |text: &str| format!("<code>{text}</code>");
    // The hint's addresses are set apart: their marks survive the escaping.
    let hint = html_escaped(&t!("browser-start-port", port = "\u{1}", address = "\u{2}"))
        .replace('\u{1}', &code("3000"))
        .replace('\u{2}', &code("localhost:3000"));
    let mut page = START_HTML
        .replace("[[lang]]", trek_i18n::current().code)
        .replace("[[hint]]", &hint);
    for (mark, text) in [
        ("[[title]]", t!("browser-tab-new")),
        ("[[search]]", t!("browser-start-search")),
        ("[[servers]]", t!("browser-start-servers")),
        ("[[scan]]", t!("settings-scan-again")),
        ("[[rescan]]", t!("browser-start-rescan")),
        ("[[looking]]", t!("browser-start-looking")),
        ("[[no-servers]]", t!("browser-start-no-servers")),
        ("[[links]]", t!("browser-start-links")),
        ("[[reach]]", t!("browser-error-reach")),
        ("[[reach-tab]]", t!("browser-error-reach-tab")),
        ("[[check]]", t!("browser-error-check")),
        ("[[again]]", t!("connections-try-again")),
        ("[[new-tab]]", t!("browser-new-tab")),
    ] {
        page = page.replace(mark, &html_escaped(&text));
    }
    page
}

/// `text` for a page's HTML, in its text or a quoted attribute.
fn html_escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Where an internal page with these variables asks for the mark: the same image (the path
/// alone picks the route), with its theme in the query.
fn mark_address(vars: &str) -> String {
    let theme = mark_image(vars)
        .trim_start_matches("brand/")
        .trim_end_matches(".png");
    format!("mark.png?{theme}")
}

/// The mark's image for an internal page with these variables.
fn mark_image(vars: &str) -> &'static str {
    if vars.contains("color-scheme:dark;") {
        "brand/mark.png"
    } else {
        "brand/mark-paper.png"
    }
}

/// Probe common dev ports on loopback and read each server's <title>.
fn probe_servers() -> Vec<(u16, Option<String>)> {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream};
    let probe = |port: u16| -> Option<(u16, Option<String>)> {
        let addrs: [SocketAddr; 2] = [
            ([127, 0, 0, 1], port).into(),
            (std::net::Ipv6Addr::LOCALHOST, port).into(),
        ];
        let mut stream = addrs
            .iter()
            .find_map(|a| TcpStream::connect_timeout(a, Duration::from_millis(150)).ok())?;
        let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(300)));
        let req = format!(
            "GET / HTTP/1.0\r\nHost: localhost:{port}\r\nAccept: text/html\r\nUser-Agent: Trek\r\nConnection: close\r\n\r\n"
        );
        if stream.write_all(req.as_bytes()).is_err() {
            return Some((port, None));
        }
        let mut buf = Vec::new();
        let _ = stream.take(96 * 1024).read_to_end(&mut buf);
        let text = String::from_utf8_lossy(&buf);
        // macOS's AirPlay receiver squats on 5000/7000; it isn't a dev server.
        if text
            .lines()
            .take(20)
            .any(|l| l.to_ascii_lowercase().starts_with("server: airtunes"))
        {
            return None;
        }
        Some((port, extract_title(&text)))
    };
    let handles: Vec<_> = DEV_PORTS
        .iter()
        .map(|&p| std::thread::spawn(move || probe(p)))
        .collect();
    let mut found: Vec<_> = handles
        .into_iter()
        .filter_map(|h| h.join().ok().flatten())
        .collect();
    found.sort_by_key(|(p, _)| *p);
    found
}

/// The largest icon Trek downloads.
const FAVICON_MAX_BYTES: usize = 1_000_000;

/// The icon to show for a page: the one it names, if that's on the web, else its site's
/// `/favicon.ico`. None for Trek's own pages, and for icons only the page can reach (`data:`,
/// `blob:`), which the page script never names anyway.
fn favicon_url(icon: &str, page: &str) -> Option<String> {
    if page.starts_with("trek://") {
        return None;
    }
    if icon.starts_with("http://") || icon.starts_with("https://") {
        return Some(icon.to_string());
    }
    if !icon.is_empty() {
        return None;
    }
    let (scheme, rest) = page
        .split_once("://")
        .filter(|(s, _)| *s == "http" || *s == "https")?;
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .filter(|h| !h.is_empty())?;
    Some(format!("{scheme}://{host}/favicon.ico"))
}

/// Fetch an icon (six seconds, `FAVICON_MAX_BYTES` at most, redirects followed) on Trek's tokio
/// runtime; the bytes come back over the channel.
fn fetch_favicon(url: String) -> async_channel::Receiver<Option<Vec<u8>>> {
    let (tx, rx) = async_channel::bounded(1);
    trek_core::runtime().spawn(async move {
        let _ = tx.send(download_favicon(&url).await).await;
    });
    rx
}

async fn download_favicon(url: &str) -> Option<Vec<u8>> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .user_agent("Mozilla/5.0 Trek")
        .build()
        .ok()?;
    let mut response = client.get(url).send().await.ok()?.error_for_status().ok()?;
    if response
        .content_length()
        .is_some_and(|n| n > FAVICON_MAX_BYTES as u64)
    {
        return None;
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        body.extend_from_slice(&chunk);
        if body.len() > FAVICON_MAX_BYTES {
            return None;
        }
    }
    (!body.is_empty()).then_some(body)
}

/// The image in an icon download, by its first bytes (servers often send the wrong type).
fn decode_favicon(b: Vec<u8>) -> Option<Image> {
    let format = if b.starts_with(b"\x89PNG") {
        ImageFormat::Png
    } else if b.starts_with(&[0xFF, 0xD8]) {
        ImageFormat::Jpeg
    } else if b.starts_with(b"GIF8") {
        ImageFormat::Gif
    } else if b.len() > 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP" {
        ImageFormat::Webp
    } else if b.starts_with(&[0, 0, 1, 0]) {
        ImageFormat::Ico
    } else if b.starts_with(b"BM") {
        ImageFormat::Bmp
    } else if String::from_utf8_lossy(&b[..b.len().min(1024)]).contains("<svg") {
        ImageFormat::Svg
    } else {
        return None;
    };
    Some(Image::from_bytes(format, b))
}

fn extract_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let open_end = start + lower[start..].find('>')? + 1;
    let close = open_end + lower[open_end..].find("</title")?;
    let raw = html.get(open_end..close)?.trim();
    let title = raw
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!title.is_empty()).then_some(title)
}

/// End the process web view `wv`'s page runs in, as a crash would (the capture build's `artifacts
/// crash` and `editor crash-preview`). How many ended.
#[cfg(all(feature = "shots", any(target_os = "macos", windows)))]
pub fn end_page_process(wv: &wry::WebView) -> Result<usize, String> {
    native::end_page_process(wv)
}

#[cfg(all(feature = "shots", target_os = "linux"))]
pub fn end_page_process(wv: &wry::WebView) -> Result<usize, String> {
    webkitgtk::end_page_process(wv)
}

/// The process web view `wv`'s page runs in, as WebKit has it (0: none, so nothing is drawn).
#[cfg(all(feature = "shots", target_os = "macos"))]
pub fn page_process(wv: &wry::WebView) -> i32 {
    use objc2::{msg_send, sel};
    use wry::WebViewExtMacOS as _;
    let view = wv.webview();
    // SAFETY: the live view, on the main thread; the selector (WebKit's own, which its tests
    // use) is asked for first, takes nothing and returns a `pid_t`.
    unsafe {
        let can: bool = msg_send![&*view, respondsToSelector: sel!(_webProcessIdentifier)];
        if can {
            msg_send![&*view, _webProcessIdentifier]
        } else {
            0
        }
    }
}

/// A web view's page as a PNG, WebView2 drawing it (the editor's previews for `shots`, and the
/// snapshots interactive artifacts stand in with).
#[cfg(windows)]
pub fn capture_png(wv: &wry::WebView) -> async_channel::Receiver<Result<Vec<u8>, String>> {
    native::capture_png(wv)
}

/// A web view's rectangle as the screen shows it, cropped out of a capture of its window: the
/// editor's previews, for `shots` (the Browser screenshot's own crop).
#[cfg(all(not(windows), feature = "shots"))]
pub fn view_capture(
    view: &gpui_wry::WebView,
    window: &Window,
) -> Option<impl FnOnce(&std::path::Path) -> Result<(), String> + Send + use<>> {
    let rect = view.bounds();
    let number = native::window_number(view.raw())?;
    if rect.size.width <= px(0.) || rect.size.height <= px(0.) {
        return None;
    }
    let window_width = f32::from(window.bounds().size.width);
    Some(move |dest: &std::path::Path| capture_window_rect(number, window_width, rect, dest))
}

/// Where WebView2 keeps its profile (cookies, cache): `%LOCALAPPDATA%\Trek\WebView2`, beside the
/// logs, or in the data folder a test or `TREK_DATA_DIR` moved. Left to itself it would write
/// next to `trek.exe`, a folder an update replaces and that may not be writable.
#[cfg(windows)]
pub fn webview_data_dir() -> PathBuf {
    if trek_core::paths::isolated() {
        return trek_core::paths::data_dir().join("WebView2");
    }
    crate::logging::log_dir().with_file_name("WebView2")
}

/// Where WebKitGTK keeps the Browser's cookies and site data (Linux): `WebKitGTK` in the data
/// folder, so "Delete all Trek data" takes it with the rest.
#[cfg(target_os = "linux")]
pub fn webview_data_dir() -> PathBuf {
    trek_core::paths::data_dir().join("WebKitGTK")
}

/// Forget Trek bot `bot`'s browser profile (the bot was removed): its cookies, sign-ins and site
/// data.
pub fn remove_bot_profile(bot: &str, done: impl FnOnce(bool) + Send + 'static) {
    #[cfg(target_os = "macos")]
    webkit::remove_profile(bot, done);
    #[cfg(any(windows, target_os = "linux"))]
    {
        let dir = trek_core::bots::browser_profile_dir(&webview_data_dir(), bot);
        let gone = !dir.exists() || std::fs::remove_dir_all(&dir).is_ok() || !dir.exists();
        done(gone);
    }
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    {
        let _ = bot;
        done(true);
    }
}

/// Linux: the one WebKitGTK context every Browser view is made on. Left to itself wry gives each
/// view a context of its own with its cookies in memory: a sign-in lasted until Trek quit, and
/// held in that tab alone. On one context with a data folder (`webview_data_dir`), cookies are
/// written to it and every tab has them.
///
/// What wry registers on a context rather than a view goes on it once, with the first view:
/// Trek's page scheme (a second registration fails the view) and the download handlers (a second
/// would answer every download again, once per tab ever opened).
#[cfg(target_os = "linux")]
mod gtk_context {
    use super::Msg;
    use std::cell::RefCell;
    use std::rc::Rc;

    thread_local! {
        /// Made on first use and kept for the app's life, one per browser profile (the user's,
        /// and each Trek bot's, `None` the user's). GTK's: the main thread's alone.
        static CONTEXTS: RefCell<std::collections::HashMap<Option<String>, *mut wry::WebContext>> =
            RefCell::new(std::collections::HashMap::new());
        /// The newest Browser's channel (`None`), and each site's panel's by its profile, for the
        /// contexts' download handlers.
        static SENDER: RefCell<std::collections::HashMap<Option<String>, async_channel::Sender<Msg>>> =
            RefCell::new(std::collections::HashMap::new());
        /// The colours of Trek's pages, which the context's scheme handler serves.
        static VARS: Rc<RefCell<String>> = Rc::default();
    }

    /// Profile `profile`'s context (a Trek bot's, its data in a folder of its own; none: the
    /// user's), and whether no view has been made on it yet (so this one registers what the
    /// context holds).
    pub fn get(profile: Option<&str>) -> (&'static mut wry::WebContext, bool) {
        CONTEXTS.with(|contexts| {
            let mut contexts = contexts.borrow_mut();
            let key = profile.map(str::to_string);
            let first = !contexts.contains_key(&key);
            let ptr = *contexts.entry(key).or_insert_with(|| {
                let dir = match profile {
                    Some(bot) => {
                        trek_core::bots::browser_profile_dir(&super::webview_data_dir(), bot)
                    }
                    None => super::webview_data_dir(),
                };
                let _ = std::fs::create_dir_all(&dir);
                Box::into_raw(Box::new(wry::WebContext::new(Some(dir))))
            });
            // SAFETY: the context is leaked, so it lives as long as the app; only `build_view`
            // takes it, on the main thread, for the one builder it makes and builds right away.
            // It isn't called again meanwhile: a popup's view is made inside WebKitGTK's `create`
            // signal, which only GTK's loop brings, and nothing runs that loop while a view is
            // built. So no two of these borrows are ever alive at once.
            (unsafe { &mut *ptr }, first)
        })
    }

    /// The colours every Browser's pages share.
    pub fn vars() -> Rc<RefCell<String>> {
        VARS.with(Rc::clone)
    }

    /// The download handlers' end of a profile's context: the panel that profile is a site's of,
    /// else whichever Browser was made last.
    pub struct Downloads(pub Option<String>);

    impl Downloads {
        pub fn send_to(site: Option<String>, tx: async_channel::Sender<Msg>) {
            SENDER.with(|s| s.borrow_mut().insert(site, tx));
        }

        pub fn try_send(&self, msg: Msg) -> Result<(), async_channel::TrySendError<Msg>> {
            match SENDER.with(|s| {
                let s = s.borrow();
                s.get(&self.0).or_else(|| s.get(&None)).cloned()
            }) {
                Some(tx) => tx.try_send(msg),
                None => Err(async_channel::TrySendError::Closed(msg)),
            }
        }
    }
}

/// Capture `rect` (window points) of a window by number into a PNG at `dest`.
#[cfg(any(
    not(any(windows, target_os = "linux")),
    all(target_os = "linux", feature = "shots")
))]
fn capture_window_rect(
    window_number: isize,
    window_width: f32,
    rect: Bounds<Pixels>,
    dest: &std::path::Path,
) -> Result<(), String> {
    use std::io::BufReader;
    let tmp = dest.with_extension("full.png");
    let status = std::process::Command::new("/usr/sbin/screencapture")
        .args(["-x", "-o", &format!("-l{window_number}")])
        .arg(&tmp)
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() || !tmp.exists() {
        return Err(t!("browser-capture-permission"));
    }
    let result = (|| {
        let file = std::fs::File::open(&tmp).map_err(|e| e.to_string())?;
        let mut decoder = png::Decoder::new(BufReader::new(file));
        decoder.set_transformations(png::Transformations::EXPAND);
        let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
        let mut buf = vec![
            0;
            reader
                .output_buffer_size()
                .ok_or(t!("browser-capture-too-large"))?
        ];
        let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
        let scale = info.width as f32 / window_width.max(1.);
        let bpp = info.line_size / info.width as usize;
        let x0 = ((f32::from(rect.origin.x) * scale).round().max(0.) as u32).min(info.width);
        let y0 = ((f32::from(rect.origin.y) * scale).round().max(0.) as u32).min(info.height);
        let w = ((f32::from(rect.size.width) * scale).round() as u32).min(info.width - x0);
        let h = ((f32::from(rect.size.height) * scale).round() as u32).min(info.height - y0);
        if w == 0 || h == 0 {
            return Err(t!("browser-capture-nothing"));
        }
        let mut out = Vec::with_capacity((w * h) as usize * bpp);
        for row in y0..y0 + h {
            let start = row as usize * info.line_size + x0 as usize * bpp;
            out.extend_from_slice(&buf[start..start + w as usize * bpp]);
        }
        let file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        encoder.set_color(info.color_type);
        encoder.set_depth(info.bit_depth);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&out).map_err(|e| e.to_string())?;
        Ok(())
    })();
    let _ = std::fs::remove_file(&tmp);
    result
}

impl BrowserPanel {
    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::make(None, workspace, window, cx)
    }

    /// A Browser, or `site`'s page alone.
    fn make(
        site: Option<site::Site>,
        workspace: Entity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let address = cx.new(|cx| InputState::new(window, cx));
        let (tx, rx) = async_channel::unbounded::<Msg>();
        let pump = cx.spawn_in(window, async move |this, cx| {
            while let Ok(msg) = rx.recv().await {
                if this
                    .update_in(cx, |this, window, cx| this.handle(msg, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        let adblock = AdBlocker::get(cx);
        let mut subscriptions = match site {
            Some(_) => vec![],
            None => vec![cx.observe(&adblock, |this, _, cx| this.sync_adblock(cx))],
        };
        subscriptions.push(cx.subscribe_in(
            &address,
            window,
            |this: &mut Self, input, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    let url = normalize(&input.read(cx).value());
                    this.editing = false;
                    this.navigate(url, cx);
                    // WKWebView takes the keys once an address is entered. WebView2 would keep them from
                    // Trek's own shortcuts (Ctrl+K, Ctrl+W…: none reach Trek while the page has them)
                    // until the page is clicked, so on Windows they stay where they were.
                    #[cfg(not(windows))]
                    {
                        if let Some(tab) = this.active_tab() {
                            let _ = tab.view.read(cx).raw().focus();
                        }
                    }
                    let _ = window;
                    cx.notify();
                }
                InputEvent::Blur => {
                    this.editing = false;
                    cx.notify();
                }
                _ => {}
            },
        ));
        // The main window's Browser keeps its tabs (tests' don't: each starts on a new tab).
        let keeper = !cfg!(any(test, feature = "test-support"))
            && site.is_none()
            && workspace.read(cx).main_window == Some(window.window_handle());
        let keeping = keeps_tabs(workspace.read(cx));
        subscriptions.push(cx.observe(&workspace, |this: &mut Self, ws, cx| {
            // Turned on in Settings: the tabs are kept from now (turned off, Settings deleted
            // them already).
            let on = keeps_tabs(ws.read(cx));
            if std::mem::replace(&mut this.keeping, on) != on && on {
                this.tabs_changed(cx);
            }
        }));
        // The last of them, on the way out: a quit, or the window or the tool closing (on
        // Windows a quit closes the windows first).
        subscriptions.push(cx.on_app_quit(|this: &mut Self, cx| {
            this.save_now(cx);
            // What pages still wait on (an `alert`, a permission) is answered "no" now, while
            // WebKit is all there.
            #[cfg(target_os = "macos")]
            webkit::answer_everything();
            async {}
        }));
        subscriptions.push(cx.on_release(|this: &mut Self, cx| this.save_now(cx)));
        #[cfg(target_os = "linux")]
        gtk_context::Downloads::send_to(site.as_ref().map(|s| s.profile.clone()), tx.clone());
        let visible = site.is_none();
        let mut this = Self {
            workspace,
            site,
            tabs: vec![],
            active: 0,
            address,
            editing: false,
            visible,
            menu_open: false,
            extensions: None,
            adblock,
            #[cfg(not(windows))]
            adblock_applied: vec![],
            #[cfg(not(windows))]
            adblock_paused: None,
            #[cfg(not(windows))]
            adblock_reload: false,
            picking: false,
            part_wanted: None,
            taking: false,
            pick_watch: None,
            pick_heard: None,
            capturing: false,
            #[cfg(any(windows, target_os = "linux"))]
            captures: Captures::default(),
            unavailable: false,
            forced_dark: false,
            tx,
            page_vars: {
                // Linux: one set for every Browser, as the scheme's handler is the shared
                // context's (`gtk_context`).
                #[cfg(target_os = "linux")]
                let vars = gtk_context::vars();
                #[cfg(not(target_os = "linux"))]
                let vars = Rc::new(RefCell::new(String::new()));
                *vars.borrow_mut() = page_vars(cx);
                vars
            },
            favicons: HashMap::new(),
            agent: Default::default(),
            asks: vec![],
            above: Settling::default(),
            prompt: None,
            #[cfg(target_os = "macos")]
            passkeys: Vec::new(),
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            passwords: passwords::State::of_this_run(),
            area: Rc::default(),
            downloads: HashMap::new(),
            waiting: vec![],
            order: vec![],
            keeper,
            keeping,
            shown: false,
            agent_unseen: HashSet::new(),
            checkouts: checkout::Checkouts::of_this_run(),
            save_due: false,
            suspending: HashSet::new(),
            suspend_queue: Default::default(),
            snapshot_shown: None,
            stale_snapshots: vec![],
            tab_menu: None,
            scale: window.scale_factor(),
            _tasks: vec![pump, Self::idle_sweeps(cx), Self::pressure_sweeps(cx)],
            _subscriptions: subscriptions,
        };
        // The tabs kept from the last launch come back (the one in front loads), else a new tab.
        match keeper
            .then(|| browser_tabs::load(&browser_tabs::path()))
            .flatten()
            .filter(|_| keeping)
            .filter(|kept| !kept.tabs.is_empty())
        {
            Some(kept) => this.restore(kept, window, cx),
            None => {
                this.new_tab(START_URL, window, cx);
            }
        }
        this.compile_adblock(cx);
        this
    }

    /// No web view could be made, so the tool says so (and on Windows offers WebView2).
    #[cfg(any(test, feature = "test-support"))]
    pub fn unavailable(&self) -> bool {
        self.unavailable && self.tabs.is_empty()
    }

    /// The native view floats above GPUI; hide it whenever its tab isn't on screen.
    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        self.above.restart();
        if let Some((page, _)) = &self.extensions {
            page.update(cx, |page, _| page.moved());
        }
        if !visible {
            self.menu_open = false;
        }
        self.sync_views(cx);
        cx.notify();
    }

    /// Show exactly one native view: the active tab's, when nothing GPUI-drawn needs that space.
    fn sync_views(&mut self, cx: &mut Context<Self>) {
        // The extensions hear of the Browser's tabs, never of a site's.
        #[cfg(target_os = "macos")]
        if self.site.is_none() {
            let tx = self.tx.clone();
            browser_extensions::sync_tabs(
                cx.entity_id().as_u64(),
                self.tabs.iter().map(|t| (t.id, t.view.read(cx).raw())),
                self.active,
                move |url| {
                    let _ = tx.try_send(Msg::NewWindow { from: None, url });
                },
            );
        }
        let show_active =
            self.visible && !self.menu_open && self.tab_menu.is_none() && self.extensions.is_none();
        // The user has seen the page in front: an agent's is kept from now.
        if show_active {
            self.agent_unseen.remove(&self.active);
        }
        for tab in &mut self.tabs {
            let show = show_active && tab.page.ready && tab.id == self.active;
            // WebView2 wakes a suspended page as it's shown; asked first, so it's awake to draw.
            #[cfg(windows)]
            if tab.id == self.active && std::mem::take(&mut tab.suspended) {
                native::resume(tab.view.read(cx).raw());
            }
            tab.view.update(cx, |v, _| {
                if show && !v.visible() {
                    v.show();
                } else if !show && v.visible() {
                    v.hide();
                }
            });
        }
        cx.notify();
    }

    fn active_tab(&self) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == self.active)
    }

    /// Whether the page in front holds a password Trek filled in (`passwords.rs`): an agent's
    /// script there asks the user every time.
    fn filled_password_in_front(&self) -> bool {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            self.password_filled(self.active)
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        false
    }

    /// Whether a script in the page in front could reach another tab's page that holds one.
    fn filled_password_beside(&self) -> bool {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            self.password_filled_beside(self.active)
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        false
    }

    /// Whether the page in front holds the card of a purchase the user approved (`payments`), for
    /// the one thing an agent does next there: the tab, and the page in it (`holds_purchase`).
    fn take_purchase(&mut self) -> Option<(u64, u64)> {
        #[cfg(target_os = "macos")]
        {
            let tab = self.active;
            let paid = self
                .passwords
                .tabs
                .get_mut(&tab)
                .is_some_and(|t| std::mem::take(&mut t.paid));
            Some((tab, self.document_of(tab)?)).filter(|_| paid)
        }
        #[cfg(not(target_os = "macos"))]
        None
    }

    /// Whether the page in front is still the one `take_purchase` was about.
    fn holds_purchase(&self, paid: (u64, u64)) -> bool {
        #[cfg(target_os = "macos")]
        {
            paid.0 == self.active && self.document_of(paid.0) == Some(paid.1)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = paid;
            false
        }
    }

    /// An agent is about to run a script in tab `tab` (`passwords.rs`: no fill there until a
    /// reload). Its page answers `filled` when it holds something Trek filled in.
    fn agent_script_mark(
        &mut self,
        tab: u64,
        cx: &mut Context<Self>,
    ) -> Option<async_channel::Receiver<String>> {
        if let Some(t) = self.tabs.iter().find(|t| t.id == tab) {
            self.checkouts.script_ran(&t.page.url);
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        return self.password_agent_script(tab, cx);
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            let _ = cx;
            None
        }
    }

    /// The fields in front that Trek filled for an agent: each ref, and the reference it came from.
    fn filled_fields(&self) -> Vec<(String, String)> {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            self.agent_filled_fields()
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        vec![]
    }

    /// An agent tool's answer with every password Trek filled in taken out.
    fn redact_filled(&self, result: &mut Result<serde_json::Value, String>) {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        self.password_redact(result);
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        let _ = result;
    }

    fn tab_mut(&mut self, id: u64) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    /// Make tab `id`'s native view, showing `url`, as a child of `parent`. Never from inside an
    /// update: on Windows wry waits for WebView2 in a message loop of its own, which runs whatever
    /// GPUI work falls due meanwhile, and that work can't have the app while an update holds it.
    /// It panics inside a window procedure, which can't unwind, and Trek closes. So it takes
    /// nothing of the panel's (`tx` and `vars` are the panel's, cloned): reading the panel would
    /// hold the app too.
    /// `dark`: the scheme pages are asked for, set before the first page loads. `popup`: the
    /// view is one a page opened, made from WebKit's configuration for it (macOS), its opener's
    /// WebView2 environment (Windows) or its opener's view (Linux), and the web view loads its page
    /// itself (`open_popup`).
    /// `history`: a kept back and forward list to put back in place of loading `url` (macOS).
    #[allow(clippy::too_many_arguments)]
    fn build_view(
        id: u64,
        url: &str,
        dark: bool,
        parent: &ParentWindow,
        tx: async_channel::Sender<Msg>,
        vars: Rc<RefCell<String>>,
        popup: Option<PopupConfig>,
        history: Option<Vec<u8>>,
        profile: Option<&str>,
    ) -> Option<wry::WebView> {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        let is_popup = popup.is_some();
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        let popup_vars = vars.clone();
        // A site's page is the person's alone (`site`): no extension, no developer tools, and
        // nothing of Trek's that reads it.
        let site = site::is(id);
        let built = {
            let handle = parent;
            // A bot's tab keeps its data in a folder of its own (`browser_profile_dir`).
            let (t2, t3, t4) = (tx.clone(), tx.clone(), tx.clone());
            #[cfg(windows)]
            let mut context = wry::WebContext::new(Some(match profile {
                Some(bot) => trek_core::bots::browser_profile_dir(&webview_data_dir(), bot),
                None => webview_data_dir(),
            }));
            // A new view mustn't take the keys from Trek (WebView2 focuses it by default): it gets
            // them when the page is clicked, or after the address bar sends it somewhere.
            #[cfg(windows)]
            let builder =
                wry::WebViewBuilder::new_with_web_context(&mut context).with_focused(false);
            #[cfg(windows)]
            let builder = {
                use wry::WebViewBuilderExtWindows as _;
                builder
                    .with_theme(if dark {
                        wry::Theme::Dark
                    } else {
                        wry::Theme::Light
                    })
                    // Its extensions (see `browser_extensions`). Every view on this data folder
                    // must ask the same (the editor's preview does), or WebView2 makes none.
                    // A site's is a folder of its own, with none.
                    .with_browser_extensions_enabled(!site)
            };
            #[cfg(target_os = "macos")]
            let builder = wry::WebViewBuilder::new();
            // Linux: every view on one context with a data folder (`gtk_context`), so sign-ins
            // last past a restart and are the same in every tab.
            #[cfg(target_os = "linux")]
            let (context, first_on_context) = gtk_context::get(profile);
            #[cfg(target_os = "linux")]
            let builder = wry::WebViewBuilder::new_with_web_context(context);
            #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
            let builder = wry::WebViewBuilder::new();
            #[cfg(target_os = "macos")]
            let builder = builder.with_user_agent(user_agent());
            // A popup is made from the configuration WebKit hands over (it keeps its opener);
            // either way the extensions' controller is in it from the start.
            #[cfg(target_os = "macos")]
            let with_extensions = |config| match site {
                true => config,
                false => browser_extensions::with_extensions(config),
            };
            #[cfg(target_os = "macos")]
            let builder = match popup.map(with_extensions).or_else(|| {
                let config = match site {
                    true => None,
                    false => browser_extensions::webview_configuration(),
                };
                // A bot's tab: its own website data (a popup has its opener's already).
                match profile {
                    Some(bot) => webkit::profile_configuration(config, bot),
                    None => config,
                }
            }) {
                Some(config) => {
                    use wry::WebViewBuilderExtMacos as _;
                    builder.with_webview_configuration(config)
                }
                None => builder,
            };
            // A popup's view is made on the environment its opener's is (WebView2 hands the page
            // only a view of that), and loads no page of its own: WebView2 loads the popup's into
            // it once it's handed over (`SetNewWindow`).
            #[cfg(windows)]
            let builder = match popup {
                Some(environment) => {
                    use wry::WebViewBuilderExtWindows as _;
                    builder.with_environment(environment)
                }
                None => builder.with_url(to_view(url)),
            };
            // A popup's view is related to its opener's (WebKitGTK takes no other), so it's on the
            // opener's context and in its web process, and loads no page of its own: WebKitGTK
            // loads the popup's into it.
            #[cfg(target_os = "linux")]
            let builder = match popup {
                Some(opener) => {
                    use wry::WebViewBuilderExtUnix as _;
                    builder.with_related_view(opener)
                }
                // Its first page loads once Trek has hooked the view (below).
                None => builder,
            };
            #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
            let _ = popup;
            // Downloads (a link's `download`, a response the view can't show, a redirect to a
            // file) go to Downloads, as wry would put them, and the panel says so. On Windows,
            // taking them hides WebView2's own download flyout: Trek's toasts say it instead.
            // WebKitGTK's go through the same handlers.
            // Linux: wry connects these to the context, which every view shares, so they go on
            // the first view only and reach the newest Browser (`gtk_context::Downloads`), not
            // once per tab ever opened.
            #[cfg(target_os = "linux")]
            let hook_downloads = first_on_context;
            #[cfg(not(target_os = "linux"))]
            let hook_downloads = true;
            #[cfg(any(target_os = "macos", target_os = "linux", windows))]
            let builder = if !hook_downloads {
                builder
            } else {
                #[cfg(target_os = "linux")]
                let (t5, t6) = {
                    let downloads = || gtk_context::Downloads(profile.map(str::to_string));
                    (downloads(), downloads())
                };
                #[cfg(not(target_os = "linux"))]
                let (t5, t6) = (tx.clone(), tx.clone());
                builder
                    .with_download_started_handler(move |url, path| {
                        // An isolated run (tests, the capture build) keeps what it downloads in
                        // its own data folder: the user's Downloads isn't its to write in. The
                        // name is numbered against that folder, not the one wry looked in (on
                        // Linux it numbers against Downloads, else the working folder).
                        // Otherwise it goes to Downloads, under a name only: WebKitGTK's path is
                        // Downloads with the page's suggested name pushed on, and a name that is a
                        // whole path (`/home/u/.config/autostart/x.desktop`) or climbs out
                        // replaces it.
                        let dir = if trek_core::paths::isolated() {
                            Some(trek_core::paths::data_dir().join("downloads"))
                        } else if cfg!(target_os = "linux") {
                            Some(trek_core::paths::home().join("Downloads"))
                        } else {
                            path.parent().map(Path::to_path_buf)
                        };
                        let Some(dir) = dir else { return false };
                        let _ = std::fs::create_dir_all(&dir);
                        *path = download_destination(&dir, path);
                        // Any tab's on the context, not only the one this was hooked with.
                        #[cfg(target_os = "linux")]
                        let id = webkitgtk::download_from(&url);
                        let _ = t5.try_send(Msg::Download {
                            tab: id,
                            url,
                            path: path.clone(),
                        });
                        true
                    })
                    .with_download_completed_handler(move |url, path, ok| {
                        let _ = t6.try_send(Msg::Downloaded { url, path, ok });
                    })
            };
            #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
            let _ = hook_downloads;
            // WKWebView takes its scheme from its appearance, which is set once it's made: so it
            // loads its first page after that (below), not as it's made.
            #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
            let builder = builder.with_url(to_view(url));
            let builder = builder
                .with_visible(false)
                .with_devtools(!site)
                .with_accept_first_mouse(true)
                .with_back_forward_navigation_gestures(true);
            let builder = match site {
                true => builder,
                false => builder.with_initialization_script_for_main_only(INIT_JS, true),
            };
            // Trek's own pages. On Linux the scheme is the shared context's, given once (a second
            // time fails the view), and serves every Browser's pages from the one set of colours
            // they share (`gtk_context::vars`).
            #[cfg(target_os = "linux")]
            let serve_pages = first_on_context;
            #[cfg(not(target_os = "linux"))]
            let serve_pages = true;
            let builder = if serve_pages {
                builder.with_custom_protocol(PAGES_SCHEME.into(), move |_, request| {
                    let (mime, body) = internal_page(request.uri().path(), &vars.borrow());
                    wry::http::Response::builder()
                        .header("Content-Type", mime)
                        .header("Cache-Control", "no-store")
                        .body(body)
                        .unwrap_or_default()
                })
            } else {
                builder
            };
            // The page's messages: wry's handler on macOS; on Windows and Linux the panel reads
            // them itself (`page_sender`).
            #[cfg(not(any(windows, target_os = "linux")))]
            let builder = {
                let t1 = tx.clone();
                builder.with_ipc_handler(move |request| {
                    let origin = request.uri().to_string();
                    let _ = t1.try_send(Msg::Ipc {
                        tab: id,
                        origin,
                        body: request.into_body(),
                    });
                })
            };
            let builder = builder
                .with_document_title_changed_handler(move |title| {
                    let _ = t2.try_send(Msg::Title(id, title));
                })
                .with_on_page_load_handler(move |event, url| {
                    let finished = matches!(event, wry::PageLoadEvent::Finished);
                    #[cfg(target_os = "macos")]
                    if !finished {
                        browser_extensions::page_came(id);
                    }
                    let _ = t3.try_send(Msg::Load {
                        tab: id,
                        finished,
                        url,
                    });
                });
            // On macOS `webkit.rs` answers WebKit's call for a new view itself (with a real
            // popup), so this is WebView2's: wry asks for the popup's view on a thread of its own
            // while WebView2 holds the request, and the panel makes it (`webview2::new_window`), so
            // the page keeps it as its popup, `window.opener` and all. On Linux `webkitgtk.rs`
            // answers WebKitGTK's own call, as on macOS.
            #[cfg(windows)]
            let builder = builder.with_new_window_req_handler(move |url, features| {
                webview2::new_window(id, url, features, &t4)
            });
            #[cfg(target_os = "linux")]
            drop(t4);
            #[cfg(not(any(windows, target_os = "linux")))]
            let builder = builder.with_new_window_req_handler(move |url, _| {
                let _ = t4.try_send(Msg::NewWindow {
                    from: Some(id),
                    url,
                });
                wry::NewWindowResponse::Deny
            });
            builder
                .build_as_child(handle)
                .inspect_err(|e| tracing::warn!("browser: no web view: {e}"))
                .ok()?
        };
        #[cfg(windows)]
        {
            // Before the first page, whose requests it answers.
            if !site {
                browser_adblock::page::install(&built, id);
            }
            native::watch(&built, id, &tx);
            webview2::hook(&built, id, &tx);
        }
        #[cfg(target_os = "macos")]
        {
            native::set_dark(&built, dark);
            let make: webkit::MakePopup = {
                let (tx, vars, parent) = (tx.clone(), popup_vars, *parent);
                Box::new(move |url, config, size, by, itself| {
                    Self::open_popup(
                        id,
                        url,
                        config,
                        size,
                        by,
                        itself,
                        dark,
                        &parent,
                        tx.clone(),
                        vars.clone(),
                    )
                })
            };
            // Before the first page: its scripts run at each document's start.
            passkeys::install(&built, id, tx.clone());
            passwords::install(&built, id, tx.clone());
            frames::install(&built, id);
            if !site {
                payments::install(&built, id);
                browser_adblock::page::install(&built, id);
            }
            webkit::hook(&built, id, tx, Some(make));
            if !is_popup {
                // A kept tab's history, its page in front loading with it; one WebKit can't take
                // leaves the view empty, and the address loads instead.
                let restored = history
                    .as_deref()
                    .is_some_and(|state| webkit::restore_history(&built, state));
                if !restored {
                    let _ = built.load_url(&to_view(url));
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = history;
        // Linux: the page's dialogs, permissions, popups, failed loads and crashes
        // (`webkitgtk.rs`).
        #[cfg(target_os = "linux")]
        {
            if !site {
                browser_adblock::page::install(&built, id);
            }
            let make: webkitgtk::MakePopup = {
                let (tx, vars, parent) = (tx.clone(), popup_vars, *parent);
                let profile = profile.map(str::to_string);
                Box::new(move |url, opener_view| {
                    Self::open_popup(
                        id,
                        url,
                        opener_view.clone(),
                        dark,
                        &parent,
                        tx.clone(),
                        vars.clone(),
                        profile.as_deref(),
                    )
                })
            };
            // Before the first page: its script runs at each document's start.
            passwords::install(&built, id, tx.clone());
            webkitgtk::hook(&built, id, tx, (!site).then_some(INIT_JS), make);
            if !is_popup {
                webkitgtk::loading(id, &to_view(url));
                let _ = built.load_url(&to_view(url));
            }
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
        let _ = dark;
        Some(built)
    }

    /// A page in tab `opener` opened `url` (`window.open`, `target=_blank`): make its view now,
    /// inside WebKitGTK's call and related to the opener's (`from`), and hand it back for WebKitGTK
    /// to load. The panel takes it as a tab once WebKitGTK says it's to show, which is when it
    /// knows the size the page asked for: a sheet over the opener when there is one.
    #[cfg(target_os = "linux")]
    #[allow(clippy::too_many_arguments)]
    fn open_popup(
        opener: u64,
        url: String,
        from: PopupConfig,
        dark: bool,
        parent: &ParentWindow,
        tx: async_channel::Sender<Msg>,
        vars: Rc<RefCell<String>>,
        profile: Option<&str>,
    ) -> Option<webkit2gtk::WebView> {
        use wry::WebViewExtUnix as _;
        let id = next_tab_id();
        site::inherit(opener, id);
        let built = Self::build_view(
            id,
            &url,
            dark,
            parent,
            tx.clone(),
            vars,
            Some(from),
            None,
            profile,
        )?;
        let view = built.webview();
        webkitgtk::opened_by(id, opener);
        POPUPS.with(|p| p.borrow_mut().insert(id, (opener, built)));
        webkitgtk::when_ready(&view, move |size| {
            let popup = Msg::Popup {
                id,
                opener,
                url: url.clone(),
                size,
                by: None,
            };
            if tx.try_send(popup).is_err() {
                // The Browser is gone. Not here: this is the view's own signal.
                gtk::glib::idle_add_local_once(move || Self::drop_popup(id));
            }
        });
        Some(view)
    }

    /// A page in tab `opener` opened `url` (`window.open`, `target=_blank`): make its view now,
    /// inside WebKit's call, from WebKit's `config` (the opener's website data, and the opener as
    /// its `window.opener`), and hand it back for WebKit to load. The panel takes it as a tab
    /// (`Msg::Popup`): a sheet over the opener when the page asked for a `size`.
    #[cfg(target_os = "macos")]
    #[allow(clippy::too_many_arguments)]
    fn open_popup(
        opener: u64,
        url: String,
        config: PopupConfig,
        size: Option<(f64, f64)>,
        by: Option<String>,
        itself: bool,
        dark: bool,
        parent: &ParentWindow,
        tx: async_channel::Sender<Msg>,
        vars: Rc<RefCell<String>>,
    ) -> Option<objc2::rc::Retained<objc2_web_kit::WKWebView>> {
        let id = next_tab_id();
        site::inherit(opener, id);
        webkit::own_scripts(&config);
        if itself {
            webkit::opened_by_itself(id);
        }
        let built = Self::build_view(
            id,
            &url,
            dark,
            parent,
            tx.clone(),
            vars,
            Some(config),
            None,
            None,
        )?;
        let view = webkit::web_view(&built);
        POPUPS.with(|p| p.borrow_mut().insert(id, (opener, built)));
        let _ = tx.try_send(Msg::Popup {
            id,
            opener,
            url,
            size,
            by,
        });
        Some(view)
    }

    /// A page in tab `opener` opened `url` (`window.open`, `target=_blank`), and WebView2 holds
    /// the request until it has a view for it (`webview2::new_window`): make one on the opener's
    /// environment (`from`), in a task of its own (see `build_view`), and send it back on `made`
    /// for WebView2 to load as the page's popup, the opener its `window.opener`. The panel takes
    /// it as a tab: a sheet over the opener when the page asked for a `size`. An address only
    /// another app opens gets no view: the bar asks about it, as WebKit's popups do.
    #[cfg(windows)]
    #[allow(clippy::too_many_arguments)]
    fn open_popup(
        &mut self,
        opener: u64,
        url: String,
        size: Option<(f64, f64)>,
        from: wry::NewWindowOpener,
        made: std::sync::mpsc::SyncSender<Option<webview2::NewView>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use wry::WebViewExtWindows as _;
        let url = if url.is_empty() {
            "about:blank".to_string()
        } else {
            url
        };
        let dark = self
            .tabs
            .iter()
            .find(|t| t.id == opener)
            .map(|t| t.dark.unwrap_or_else(|| self.wants_dark(cx)));
        let (Some(dark), Some(parent)) = (dark, ParentWindow::of(window)) else {
            let _ = made.send(None);
            return;
        };
        if !webview2::view_loads(&url) {
            let _ = made.send(None);
            let by = from
                .frame
                .map_or(webview2::SentBy::Load, webview2::SentBy::Frame);
            let link = Msg::AppLink {
                tab: opener,
                url,
                by,
                user: from.user_initiated,
            };
            self.handle(link, window, cx);
            return;
        }
        // Opened by a frame in the page: whose, and whether it did so by itself.
        let by = from.frame.as_deref();
        let by = by.map(|f| origin_of(f).unwrap_or("about:blank").to_string());
        let itself = by.is_some() && !from.user_initiated;
        // A file of this computer's opens in no popup: the user is asked in the opener's tab,
        // and a yes opens it there (`file_gate`).
        if file_gate::is_file(&url) {
            let _ = made.send(None);
            if !itself {
                self.handle(Msg::LocalFile { tab: opener, url }, window, cx);
            }
            return;
        }
        // A link out of a site's page, in a window of its own: the person's own browser's.
        if size.is_none() && self.site_leaves(opener, &url) {
            let _ = made.send(None);
            self.handle(Msg::Outside(url), window, cx);
            return;
        }
        let id = next_tab_id();
        site::inherit(opener, id);
        let (tx, vars) = (self.tx.clone(), self.page_vars.clone());
        let environment = from.environment;
        let profile = self
            .tabs
            .iter()
            .find(|t| t.id == opener)
            .and_then(|t| t.profile.clone());
        self._tasks.push(cx.spawn_in(window, async move |this, cx| {
            let built = Self::build_view(
                id,
                &url,
                dark,
                &parent,
                tx,
                vars,
                Some(environment),
                None,
                profile.as_deref(),
            );
            let Some(built) = built else {
                let _ = made.send(None);
                return;
            };
            let handed = made.send(Some(webview2::NewView(built.webview()))).is_ok();
            // The page stopped waiting (no view in time): the popup is a tab of its own instead.
            if !handed {
                let _ = built.load_url(&to_view(&url));
            }
            let _ = this.update_in(cx, |this, window, cx| {
                let view = cx.new(|cx| WebView::new(built, window, cx));
                let popup = handed.then_some((opener, size));
                // On its own or not, what a checkout opens is the user's alone.
                if this.checkouts.holds(opener) {
                    this.checkout_add(id, &url, cx);
                }
                if this.agent_unseen.contains(&opener) {
                    this.agent_unseen.insert(id);
                }
                if itself {
                    webview2::opened_by_itself(id);
                }
                this.add_tab(id, view, &url, dark, popup, window, cx);
                // A frame's popup is on the frame's site, not the page's around it.
                if handed && let (Some(by), Some(tab)) = (by, this.tab_mut(id)) {
                    tab.page.url = by;
                }
            });
        }));
    }

    /// Open `url` in a new tab. Its view is made in a task of its own, which runs outside any
    /// update (see `build_view`), so the tab joins a moment later.
    /// Returns the tab's id.
    fn new_tab(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) -> u64 {
        if let Some((url, profile)) = self.site_tab(url) {
            return self.new_tab_in(&url, Some(profile), window, cx);
        }
        // A link opened in a new tab stays in the profile of the tab in front.
        let profile = self.active_tab().and_then(|t| t.profile.clone());
        self.new_tab_in(url, profile, window, cx)
    }

    /// Open `url` in a new tab in Trek bot `profile`'s browser profile (none: the user's).
    fn new_tab_in(
        &mut self,
        url: &str,
        profile: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> u64 {
        let id = next_tab_id();
        self.open_tab(id, url, None, profile, window, cx);
        id
    }

    /// Make tab `id`'s view on `url` (or on a kept `history`, macOS), as `new_tab` does.
    fn open_tab(
        &mut self,
        id: u64,
        url: &str,
        history: Option<Vec<u8>>,
        profile: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(parent) = ParentWindow::of(window) else {
            self.checkouts.closed(id);
            self.unavailable = true;
            cx.notify();
            return;
        };
        // A site's bot signs in on its own page only: its profile opens in no other Browser (a
        // kept tab's file that names it, say).
        let profile = profile.filter(|p| !self.kept_to_its_page(p, cx));
        if let Some(site) = &self.site {
            site::keep(id, &site.home);
        }
        let url = url.to_string();
        // Trek opens it for the user: a file among them is the tab's to show (`file_gate`).
        file_gate::allow(id, &url);
        let (tx, vars) = (self.tx.clone(), self.page_vars.clone());
        let dark = self.wants_dark(cx);
        // The view, and the popups its pages open, answer passkeys as the setting says now.
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            let browser = &self.workspace.read(cx).settings.browser;
            #[cfg(target_os = "macos")]
            passkeys::set_enabled(!browser.passkeys_off);
            passwords::set_enabled(!browser.passwords_off);
        }
        self._tasks.push(cx.spawn_in(window, async move |this, cx| {
            let built = Self::build_view(
                id,
                &url,
                dark,
                &parent,
                tx,
                vars,
                None,
                history,
                profile.as_deref(),
            );
            let _ = this.update_in(cx, |this, window, cx| match built {
                Some(built) => {
                    let view = cx.new(|cx| WebView::new(built, window, cx));
                    this.add_tab(id, view, &url, dark, None, window, cx);
                    if let Some(t) = this.tab_mut(id) {
                        t.profile = profile;
                    }
                    this.checkouts.there(id);
                }
                None => {
                    this.checkouts.closed(id);
                    this.unavailable = true;
                    cx.notify();
                }
            });
        }));
    }

    /// `dark`: the scheme the view was made with (see `build_view`). `popup`: the tab whose page
    /// opened this one, and the size it asked for (`Msg::Popup`).
    #[allow(clippy::too_many_arguments)]
    fn add_tab(
        &mut self,
        id: u64,
        view: Entity<WebView>,
        url: &str,
        dark: bool,
        popup: Option<(u64, Option<(f64, f64)>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.stop_picking(cx);
        // A new Browser's own start tab arrives after its view is built, which can be after the
        // Extensions page was asked for (Settings' Extensions… opens both at once): it stays.
        let first = self.tabs.is_empty() && url == START_URL;
        // A kept tab goes back in its place in the strip, with its title until the page says
        // its own, and its zoom.
        let at = self.slot_for(id);
        let kept = self
            .waiting
            .iter()
            .position(|w| w.id == id)
            .map(|ix| self.waiting.remove(ix));
        // A suspended tab's picture stands in for its page meanwhile: the view waits for the page.
        let pictured = kept.as_ref().is_some_and(|w| w.snapshot.is_some());
        if self.waiting.is_empty() {
            self.order.clear();
        }
        if popup.is_some_and(|(opener, _)| self.agent_unseen.contains(&opener)) {
            self.agent_unseen.insert(id);
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if let Some((opener, _)) = popup {
            self.password_popup(opener, id);
        }
        // What a checkout opens (Shop Pay's window) is the user's alone too.
        if popup.is_some_and(|(opener, _)| self.checkouts.holds(opener)) {
            self.checkout_add(id, url, cx);
        }
        // A popup is in its opener's profile (WebKit and WebView2 made it from the opener's).
        let profile = popup.and_then(|(opener, _)| {
            self.tabs
                .iter()
                .find(|t| t.id == opener)
                .and_then(|t| t.profile.clone())
        });
        // A popup holds its opener's blank document until its own page comes, and is on that site
        // meanwhile.
        #[cfg(not(target_os = "linux"))]
        let shown = popup.map(|(opener, _)| {
            let opener = self.tabs.iter().find(|t| t.id == opener);
            opener.map_or_else(|| "about:blank".to_string(), |t| t.page.url.clone())
        });
        #[cfg(target_os = "linux")]
        let shown = popup.map(|_| from_view(webkitgtk::address(id)));
        let asked = url;
        let url = shown.as_deref().unwrap_or(url);
        self.tabs.insert(
            at,
            Tab {
                id,
                view,
                zoom: 1.0,
                zoom_applied: 1.0,
                page: Page::new(url),
                frame: Rc::default(),
                dark: Some(dark),
                scheme_reloads: 1,
                opener: popup.map(|(opener, _)| opener),
                sheet: popup.and_then(|(_, size)| size),
                crashed: None,
                untrusted_probe: isolated::Untrusted::default(),
                seen: Instant::now(),
                keep_awake: false,
                #[cfg(windows)]
                suspended: false,
                profile,
            },
        );
        if let Some(w) = kept {
            if w.suspended {
                tracing::info!(
                    "browser: a suspended tab woke ({})",
                    if w.snapshot.is_some() {
                        "with its picture"
                    } else {
                        "no picture"
                    }
                );
            }
            let tab = &mut self.tabs[at];
            tab.page.title = w.kept.title;
            tab.keep_awake = w.kept.keep_awake;
            // A suspended tab's favicon shows until its page says its own.
            if let Some((url, image)) = w.favicon {
                tab.page.favicon_url = Some(url);
                tab.page.favicon = Some(image);
            }
            tab.zoom = w
                .kept
                .zoom
                .clamp(ZOOM_STEPS[0], ZOOM_STEPS[ZOOM_STEPS.len() - 1]);
            self.apply_zoom(cx);
        }
        // Blockers are the Browser's: on a site's page they could break its sign-in.
        #[cfg(not(windows))]
        if self.site.is_none()
            && self.workspace.read(cx).settings.browser.block_trackers
            && let Some(tab) = self.tabs.get(at)
        {
            browser_extensions::blocker::set(tab.view.read(cx).raw(), true);
        }
        #[cfg(windows)]
        if self.site.is_none()
            && self.workspace.read(cx).settings.browser.block_trackers
            && let Some(tab) = self.tabs.get(at)
        {
            native::block_trackers(tab.view.read(cx).raw(), true);
        }
        #[cfg(not(windows))]
        if self.site.is_none()
            && let Some(tab) = self.tabs.get(at)
        {
            browser_adblock::webkit::apply(tab.view.read(cx).raw(), &[], &self.adblock_applied);
        }
        self.sync_scheme(cx);
        self.active = id;
        let keep_extensions = first && self.extensions.is_some();
        if !keep_extensions {
            self.extensions = None;
        }
        // An ad blocker imported before this Browser had a view installs into this one.
        #[cfg(windows)]
        if self.site.is_none() {
            self.sync_adblock(cx);
        }
        // Reveal after a moment even if the first load never reports in (longer behind a picture,
        // which shows the page as it was: a view shown before its page paints would be blank).
        let reveal_after = Duration::from_millis(if pictured { 8000 } else { 1500 });
        self._tasks.push(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(reveal_after).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(tab) = this.tab_mut(id).filter(|t| !t.page.ready) {
                    tab.page.ready = true;
                    this.sync_views(cx);
                }
            });
        }));
        // A popup's first page is WebKit's to load, and `about:blank` (a popup the page writes
        // into itself) never reports one.
        if popup.is_none() || asked != "about:blank" {
            self.watch_load(id, 1, asked.to_string(), cx);
        }
        if url == START_URL && !keep_extensions {
            self.start_editing(window, cx);
        } else {
            self.editing = false;
        }
        self.sync_views(cx);
        self.tabs_changed(cx);
    }

    fn activate(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.active == id {
            return;
        }
        self.stop_picking(cx);
        self.mark_seen();
        self.active = id;
        self.editing = false;
        // Going to a page leaves the Extensions page.
        self.extensions = None;
        self.sync_views(cx);
        self.tabs_changed(cx);
    }

    fn close_tab(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        // The strip as it was: the tab after the one going (else the one before) comes to the
        // front, kept or made.
        let strip = self.strip_ids();
        let next = strip.iter().position(|t| *t == id).and_then(|p| {
            strip
                .get(p + 1)
                .or_else(|| p.checked_sub(1).and_then(|b| strip.get(b)))
                .copied()
        });
        self.agent_unseen.remove(&id);
        self.checkouts.closed(id);
        if let Some(ix) = self.waiting.iter().position(|w| w.id == id) {
            self.waiting.remove(ix);
            self.order.retain(|t| *t != id);
            if self.active == id {
                match next {
                    Some(next) => self.show_tab(next, window, cx),
                    None => {
                        self.new_tab(START_URL, window, cx);
                    }
                }
            }
            self.tabs_changed(cx);
            cx.notify();
            return;
        }
        let Some(ix) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        if self.active == id {
            self.stop_picking(cx);
        }
        let tab = self.tabs.remove(ix);
        self.order.retain(|t| *t != id);
        self.let_view_go(&tab, cx);
        self.tabs_changed(cx);
        if self.tabs.is_empty() && self.waiting.is_empty() {
            self.new_tab(START_URL, window, cx);
            return;
        }
        if self.active == id {
            // A popup gives the front back to the page that opened it.
            let opener = tab.opener.filter(|o| self.tabs.iter().any(|t| t.id == *o));
            match opener.or(next) {
                Some(next) if self.waiting.iter().any(|w| w.id == next) => {
                    self.show_tab(next, window, cx);
                    return;
                }
                Some(next) => self.active = next,
                None => self.active = self.tabs[ix.min(self.tabs.len().saturating_sub(1))].id,
            }
            self.editing = false;
        }
        self.sync_views(cx);
    }

    /// Tab `tab`'s view is going (the tab closed, or it's suspended): hidden, and what its page
    /// waited on and was hooked to let go.
    fn let_view_go(&mut self, tab: &Tab, cx: &mut Context<Self>) {
        let id = tab.id;
        tab.view.update(cx, |v, _| v.hide());
        self.forget_asks(id);
        file_gate::forget(id);
        site::forget(id);
        frames::forget(id);
        #[cfg(target_os = "macos")]
        {
            self.passkeys_gone(id, cx);
            self.passwords_gone(id, true, cx);
            webkit::unhook(id);
            browser_adblock::page::remove(id);
        }
        #[cfg(target_os = "linux")]
        {
            self.passwords_gone(id, true, cx);
            browser_adblock::page::remove(id);
            webkitgtk::forget(id);
            // Popups it opened that haven't shown yet have no tab to show over.
            let waiting: Vec<u64> = POPUPS.with_borrow(|p| {
                let of_this = p.iter().filter(|(_, (opener, _))| *opener == id);
                of_this.map(|(popup, _)| *popup).collect()
            });
            waiting.into_iter().for_each(Self::drop_popup);
        }
        #[cfg(windows)]
        {
            browser_adblock::page::remove(id);
            webview2::unhook(id);
        }
    }

    /// Let go of popup `id`, which no panel took.
    #[cfg(target_os = "linux")]
    fn drop_popup(id: u64) {
        if let Some(view) = POPUPS.with(|p| p.borrow_mut().remove(&id)) {
            drop(view);
            Self::popup_gone(id);
        }
    }

    /// Popup `id`'s view is gone before it was a tab.
    #[cfg(target_os = "linux")]
    fn popup_gone(id: u64) {
        site::forget(id);
        browser_adblock::page::remove(id);
        webkitgtk::forget(id);
    }

    /// The tab in front was in front until now (it's going to the back, or a sweep looks).
    fn mark_seen(&mut self) {
        let id = self.active;
        if let Some(tab) = self.tab_mut(id) {
            tab.seen = Instant::now();
        }
    }

    /// Bring tab `id` to the front: a kept one waiting has its view made now.
    fn show_tab(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if !self.waiting.iter().any(|w| w.id == id) {
            return self.activate(id, cx);
        }
        self.stop_picking(cx);
        self.mark_seen();
        self.active = id;
        self.editing = false;
        self.extensions = None;
        self.show_snapshot(id, cx);
        self.wake(id, window, cx);
        self.sync_views(cx);
        self.tabs_changed(cx);
    }

    /// Make waiting tab `id`'s view, on its kept history (macOS) or address. It stays in
    /// `waiting` until the view is made (`add_tab` takes it out), so a view that can't be made
    /// loses no tab.
    fn wake(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(w) = self.waiting.iter_mut().find(|w| w.id == id) else {
            return;
        };
        if std::mem::replace(&mut w.waking, true) {
            return;
        }
        let (url, history, profile) = (
            w.kept.url.clone(),
            w.kept.history.clone(),
            w.kept.profile.clone(),
        );
        self.open_tab(id, &url, history, profile, window, cx);
    }

    /// Put back the tabs kept from the last launch: in the strip as they were, the one in front
    /// made now and the rest when first shown.
    fn restore(&mut self, kept: Kept, window: &mut Window, cx: &mut Context<Self>) {
        for tab in kept.tabs {
            let id = next_tab_id();
            self.order.push(id);
            self.waiting.push(Waiting {
                id,
                kept: tab,
                waking: false,
                suspended: false,
                favicon: None,
                snapshot: None,
            });
        }
        let Some(&front) = self
            .order
            .get(kept.active.min(self.order.len().saturating_sub(1)))
        else {
            return;
        };
        self.active = front;
        self.wake(front, window, cx);
        cx.notify();
    }

    /// Every tab's id, made or waiting, in the strip's order.
    fn strip_ids(&self) -> Vec<u64> {
        if self.waiting.is_empty() {
            return self.tabs.iter().map(|t| t.id).collect();
        }
        let mut ids: Vec<u64> = self
            .order
            .iter()
            .copied()
            .filter(|id| {
                self.tabs.iter().any(|t| t.id == *id) || self.waiting.iter().any(|w| w.id == *id)
            })
            .collect();
        ids.extend(
            self.tabs
                .iter()
                .map(|t| t.id)
                .filter(|id| !self.order.contains(id)),
        );
        ids
    }

    /// Where tab `id` goes in `tabs`: after the made tabs before it in the kept order, and at
    /// the end when it wasn't kept.
    fn slot_for(&self, id: u64) -> usize {
        let Some(rank) = self.order.iter().position(|t| *t == id) else {
            return self.tabs.len();
        };
        self.tabs
            .iter()
            .filter(|t| self.order[..rank].contains(&t.id))
            .count()
    }

    /// The Browser is the tool in front of the open panel (`RightPanel::sync_native`), or not:
    /// kept, so the next launch opens it as it was left.
    pub fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.shown, shown) != shown {
            self.tabs_changed(cx);
        }
    }

    /// An agent opened or moved tab `id`'s page: unless the user is looking at it, it isn't kept
    /// until they have (`sync_views`).
    pub(super) fn agent_touched(&mut self, id: u64) {
        let seen = self.visible && !self.menu_open && self.active == id;
        if !seen {
            self.agent_unseen.insert(id);
        }
    }

    /// What the tabs are now, as the file keeps them.
    fn kept(&self, cx: &App) -> Kept {
        let mut tabs = vec![];
        let mut active = 0;
        for id in self.strip_ids() {
            if id == self.active {
                active = tabs.len();
            }
            let tab = match self.waiting.iter().find(|w| w.id == id) {
                Some(w) => Some(w.kept.clone()),
                None => self
                    .tabs
                    .iter()
                    .find(|t| t.id == id)
                    .and_then(|t| self.keep_tab(t, cx)),
            };
            tabs.extend(tab);
        }
        browser_tabs::tidy(Kept {
            tabs,
            active,
            shown: self.shown,
            ..Kept::default()
        })
    }

    /// Tab `t` as it's kept, if it is: a web page (its address, the failed one while the error
    /// page shows), not a sign-in sheet over its opener, not an agent's page the user hasn't
    /// seen. Its history on macOS, cleaned of what forms sent.
    fn keep_tab(&self, t: &Tab, cx: &App) -> Option<KeptTab> {
        // Nor a checkout: its address opens it for whoever reads the file.
        if t.sheet.is_some() || self.agent_unseen.contains(&t.id) || self.checkouts.holds(t.id) {
            return None;
        }
        let url = t.page.address();
        // Nor a popup still on its opener's blank document, whose address is the opener's.
        if t.on_openers_blank() || !browser_tabs::keepable(&url) {
            return None;
        }
        // A form sent with its password in the address (a page's mistake) isn't written down.
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if self.password_in_address(&url) {
            return None;
        }
        #[cfg(target_os = "macos")]
        let history = (!self.password_was_filled_in(t.id))
            .then(|| webkit::history(t.view.read(cx).raw()))
            .flatten()
            .and_then(|state| browser_tabs::clean_webkit_history(&state));
        #[cfg(not(target_os = "macos"))]
        let history = {
            let _ = cx;
            None
        };
        Some(KeptTab {
            url,
            title: t.page.title.trim().to_string(),
            zoom: t.zoom,
            history,
            keep_awake: t.keep_awake,
            profile: t.profile.clone(),
        })
    }

    /// The tabs changed: keep them in a moment, the file written off the main thread. Nothing
    /// is written while the switch is off.
    fn tabs_changed(&mut self, cx: &mut Context<Self>) {
        if !self.keeper || self.save_due || !keeps_tabs(self.workspace.read(cx)) {
            return;
        }
        self.save_due = true;
        // The path is resolved here: an isolated run's data folder can be the main thread's own.
        let path = browser_tabs::path();
        self._tasks.retain(|t| !t.is_ready());
        self._tasks.push(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_AFTER).await;
            let Ok((keep, kept)) = this.update(cx, |this, cx| {
                this.save_due = false;
                (keeps_tabs(this.workspace.read(cx)), this.kept(cx))
            }) else {
                return;
            };
            let stored = cx
                .background_spawn(async move { browser_tabs::store(&path, keep, &kept) })
                .await;
            if let Err(e) = stored {
                tracing::warn!("browser tabs: couldn't keep them: {e}");
            }
        }));
    }

    /// Keep the tabs now, on the way out (a quit, the window or the tool closing).
    fn save_now(&mut self, cx: &App) {
        if !self.keeper || !keeps_tabs(self.workspace.read(cx)) {
            return;
        }
        self.save_due = false;
        if let Err(e) = browser_tabs::store(&browser_tabs::path(), true, &self.kept(cx)) {
            tracing::warn!("browser tabs: couldn't keep them: {e}");
        }
    }

    /// The ⋯ menu's **Keep tabs between launches**: as Settings' switch.
    fn toggle_keep_tabs(&mut self, cx: &mut Context<Self>) {
        let on = !keeps_tabs(self.workspace.read(cx));
        self.workspace.update(cx, |ws, cx| {
            ws.settings.browser.keep_tabs_off = !on;
            ws.save_settings(cx);
        });
        self.keeping = on;
        if on {
            self.tabs_changed(cx);
        } else {
            forget_kept_tabs();
        }
        cx.notify();
    }

    /// Tab `id`'s page is going: what it asked goes unanswered ("no" to WebKit).
    fn forget_asks(&mut self, id: u64) {
        self.asks.retain(|a| {
            if a.tab == id {
                reply_to_page(a.id, &Reply::No);
            }
            a.tab != id
        });
    }

    /// Tab `id` shows another page, at `url`: what the last one asked is answered "no"
    /// (`Ask::ends_on`).
    fn page_changed(&mut self, id: u64, url: &str) {
        let site = host_of(url).unwrap_or_default();
        self.asks.retain(|a| {
            let over = a.tab == id && a.ends_on(&site);
            if over {
                reply_to_page(a.id, &Reply::No);
            }
            !over
        });
    }

    /// The address of the page tab `tab`'s view shows, for what Trek says of it in its own words.
    /// Linux: as WebKitGTK put it there (`webkitgtk::address`); elsewhere the tab's, and none before
    /// a new tab's first page.
    fn shown_address(tab: &Tab) -> String {
        #[cfg(target_os = "linux")]
        return from_view(webkitgtk::address(tab.id));
        #[cfg(not(target_os = "linux"))]
        if tab.opener.is_none() && tab.page.committed_seq == 0 {
            String::new()
        } else {
            tab.page.url.clone()
        }
    }

    /// The address in the bar for tab `tab`. Linux: the page on show's, until Trek's error page
    /// takes its place.
    fn bar_address(tab: &Tab) -> String {
        #[cfg(target_os = "linux")]
        if tab.page.failed.is_some() {
            let shown = Self::shown_address(tab);
            if !shown.is_empty() && !shown.starts_with("trek://") {
                return shown;
            }
        }
        tab.page.address()
    }

    /// The user's click on the strip that shows extension request `id` (macOS).
    #[cfg(target_os = "macos")]
    pub(crate) fn answer_extension(&mut self, id: u64, allow: bool, cx: &mut Context<Self>) {
        if self
            .above
            .takes_click(&Above::Extension(id), Instant::now())
        {
            self.above.restart();
            browser_extensions::answer(id, allow);
            cx.refresh_windows();
        }
    }

    /// The user answered the ask at `ix` (`self.asks`).
    fn answer_ask(&mut self, ix: usize, reply: Reply, cx: &mut Context<Self>) {
        if ix >= self.asks.len() {
            return;
        }
        let ask = self.asks.remove(ix);
        self.above.restart();
        match &ask.kind {
            AskKind::OpenApp { url, app: Some(_) } => {
                if reply == Reply::Yes {
                    cx.open_url(url);
                }
            }
            AskKind::OpenApp { .. } => {}
            AskKind::OpenFile { url } => {
                if reply == Reply::Yes {
                    file_gate::allow(ask.tab, url);
                    self.load_in(ask.tab, url.clone(), cx);
                }
            }
            _ => reply_to_page(ask.id, &reply),
        }
        if self.prompt.as_ref().is_some_and(|(id, ..)| *id == ask.id) {
            self.prompt = None;
        }
        cx.notify();
    }

    /// Show `url` (a link from elsewhere in Trek): in the tab in front while it's a new tab,
    /// else in a tab of its own.
    pub fn open_url(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        if url == browser_extensions::PAGE_URL {
            return self.open_extensions(window, cx);
        }
        let url = normalize(url);
        if self.active_tab().is_some_and(|t| t.page.url == START_URL) {
            self.editing = false;
            self.navigate(url, cx);
        } else {
            self.new_tab(&url, window, cx);
        }
    }

    /// Load `url` in the active tab and watch for it failing to load.
    fn navigate(&mut self, url: String, cx: &mut Context<Self>) {
        // An address only another app opens (typed, or from Trek), goes to it, unasked.
        if asks::link_kind(&url) == asks::LinkKind::App {
            cx.open_url(&url);
            return;
        }
        self.stop_picking(cx);
        self.forget_asks(self.active);
        if self.extensions.take().is_some() {
            self.sync_views(cx);
        }
        self.load_in(self.active, url, cx);
    }

    /// Load `url` in tab `id` for the user (the address bar, Trek, an agent's `browser_open`, a
    /// yes on the bar): a file of this computer's among them is the tab's to show from now on
    /// (`file_gate`). Watch for it failing to load.
    fn load_in(&mut self, id: u64, url: String, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return;
        };
        file_gate::allow(id, &url);
        #[cfg(target_os = "linux")]
        webkitgtk::loading(id, &to_view(&url));
        let (id, seq) = (tab.id, tab.page.navigating());
        let sent = tab.view.read(cx).raw().load_url(&to_view(&url));
        // WebView2 turns an address it can't parse down at once, and then reports nothing.
        if sent.is_err() && cfg!(windows) {
            self.show_load_error(id, url, cx);
        } else {
            self.watch_load(id, seq, url, cx);
        }
        cx.notify();
    }

    /// Loading `url` in tab `id` failed: Trek's error page takes over.
    fn show_load_error(&mut self, id: u64, url: String, cx: &mut Context<Self>) {
        self.show_load_failure(id, url, None, cx);
    }

    /// The same, saying why (`asks::load_failure`): a heading and what went wrong.
    fn show_load_failure(
        &mut self,
        id: u64,
        url: String,
        why: Option<(asks::Heading, &str)>,
        cx: &mut Context<Self>,
    ) {
        let site = self.site.is_some();
        if let Some(tab) = self.tab_mut(id) {
            let mut error_page = tab.page.failed_to_load(url, why);
            if site {
                // There's no new tab to offer (`browser_start.html`).
                let sep = if error_page.contains('?') { '&' } else { '?' };
                error_page = error_page.replacen('#', &format!("{sep}site#"), 1);
            }
            let _ = tab.view.read(cx).raw().load_url(&to_view(&error_page));
        }
        self.sync_views(cx);
    }

    /// WKWebView shows nothing when a load fails, so notice it and show Trek's error page. Only
    /// the Mac's: WebView2 shows an error page of its own and says so (`native::watch`), and
    /// WebKitGTK says every load that failed (`webkitgtk.rs`'s load-failed, which Trek leaves
    /// alone for one only cancelled or replaced). Watched there, a page slow to commit, or one
    /// that committed while the panel was busy, was taken for a failure: Trek's error page went
    /// over a page that had loaded.
    fn watch_load(&mut self, id: u64, seq: u64, url: String, cx: &mut Context<Self>) {
        if url.starts_with("trek://") || !cfg!(target_os = "macos") {
            return;
        }
        let tx = self.tx.clone();
        let task = cx.spawn(async move |this, cx| {
            let started = Instant::now();
            let mut seen_loading = false;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                let state = this.update(cx, |this, cx| {
                    let tab = this.tab_mut(id)?;
                    if !tab.page.uncommitted(seq) {
                        return None;
                    }
                    Some(native::is_loading(tab.view.read(cx).raw()))
                });
                let Ok(Some(loading)) = state else { return };
                seen_loading |= loading;
                if !load_stalled(loading, seen_loading, started.elapsed()) {
                    continue;
                }
                let why = match (loading, seen_loading) {
                    (true, _) => "still loading after 90 s",
                    (false, true) => "stopped without a page",
                    (false, false) => "never started",
                };
                let _ = tx.try_send(Msg::LoadStalled {
                    tab: id,
                    seq,
                    url,
                    why,
                });
                return;
            }
        });
        self._tasks.retain(|t| !t.is_ready());
        self._tasks.push(task);
    }

    fn refresh_nav(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return;
        };
        let raw = tab.view.read(cx).raw();
        tab.page.can_back = native::can_go_back(raw);
        tab.page.can_forward = native::can_go_forward(raw);
    }

    fn handle(&mut self, msg: Msg, window: &mut Window, cx: &mut Context<Self>) {
        match msg {
            Msg::Outside(url) => self.open_outside(&url, cx),
            Msg::Title(id, title) => {
                if let Some(tab) = self.tab_mut(id) {
                    tab.page.title = title;
                }
                self.tabs_changed(cx);
            }
            Msg::Load {
                tab: id,
                finished,
                url,
            } => {
                // The page on show's: the view may already be on its way to another.
                #[cfg(target_os = "macos")]
                let url = self
                    .tabs
                    .iter()
                    .find(|t| t.id == id)
                    .and_then(|t| native::address(t.view.read(cx).raw()))
                    .unwrap_or(url);
                #[cfg(target_os = "linux")]
                let url = webkitgtk::loaded_address(id, url);
                let Some(tab) = self.tab_mut(id) else { return };
                // A popup's first load was stopped, or went to another app: it's still on its
                // opener's blank document, which WebView2 calls `about:blank`.
                #[cfg(windows)]
                let url = if tab.on_openers_blank() && url == "about:blank" {
                    if !finished {
                        return;
                    }
                    tab.page.url.clone()
                } else {
                    url
                };
                tab.page.loaded(finished, from_view(url));
                let at = tab.page.url.clone();
                if !finished {
                    self.page_changed(id, &at);
                }
                self.checkout_went(id, &at, cx);
                if !finished && self.active == id {
                    self.picking = false;
                    self.part_wanted = None;
                }
                // A new page: what the last one asked Trek's authenticator for is over.
                #[cfg(target_os = "macos")]
                if !finished {
                    self.passkeys_gone(id, cx);
                }
                #[cfg(any(target_os = "macos", target_os = "linux"))]
                if !finished {
                    self.passwords_gone(id, false, cx);
                }
                if finished {
                    self.force_dark_page(id, cx);
                    self.check_drawn_scheme(id, cx);
                }
                self.refresh_nav(id, cx);
                self.sync_views(cx);
                self.tabs_changed(cx);
            }
            Msg::NewWindow { from, url } => {
                let url = from_view(url);
                // A page opening a file in a tab of its own: the user is asked, as for its own
                // tab, in the tab of the page that asked (it may be behind another), on that
                // page's site.
                if file_gate::is_file(&url) {
                    let tab = from
                        .filter(|t| self.tabs.iter().any(|tab| tab.id == *t))
                        .unwrap_or(self.active);
                    self.handle(Msg::LocalFile { tab, url }, window, cx);
                } else if from.is_some_and(|tab| self.site_leaves(tab, &url)) {
                    self.handle(Msg::Outside(url), window, cx);
                } else if !url.is_empty() && url != "about:blank" {
                    let id = self.new_tab(&url, window, cx);
                    if from.is_some_and(|t| self.checkouts.holds(t)) {
                        self.checkout_add(id, &url, cx);
                    }
                }
            }
            Msg::Popup {
                id,
                opener,
                url,
                size,
                by,
            } => {
                #[cfg(any(target_os = "macos", target_os = "linux"))]
                if let Some((_, built)) = POPUPS.with(|p| p.borrow_mut().remove(&id)) {
                    // Linux: a link out of a site's page that its script opened, which only now is
                    // known to ask for no size (one that does is a sign-in window, and stays):
                    // the person's own browser has it, as on the Mac.
                    #[cfg(target_os = "linux")]
                    if size.is_none() && self.site_leaves(opener, &url) {
                        drop(built);
                        Self::popup_gone(id);
                        self.handle(Msg::Outside(url), window, cx);
                        return;
                    }
                    let dark = self
                        .tab_mut(opener)
                        .and_then(|t| t.dark)
                        .unwrap_or_else(|| self.wants_dark(cx));
                    let view = cx.new(|cx| WebView::new(built, window, cx));
                    self.add_tab(id, view, &url, dark, Some((opener, size)), window, cx);
                    // A frame's popup is on the frame's site, not the page's around it.
                    if let (Some(by), Some(tab)) = (by, self.tab_mut(id)) {
                        tab.page.url = if by.is_empty() {
                            "about:blank".into()
                        } else {
                            by
                        };
                    }
                }
                #[cfg(not(any(target_os = "macos", target_os = "linux")))]
                let _ = (id, opener, url, size, by);
            }
            Msg::LoadStalled { tab, seq, url, why } => {
                // Still the load the watch was for, and still nothing committed, now that the
                // view's events sent before this one have been taken in.
                let stalled = self.tab_mut(tab).is_some_and(|t| t.page.uncommitted(seq));
                if stalled {
                    tracing::info!("browser: {} {why}: Trek's error page", for_log(&url));
                    self.show_load_error(tab, url, cx);
                }
            }
            Msg::Closed(id) => {
                if self.tabs.iter().any(|t| t.id == id) {
                    self.close_tab(id, window, cx);
                }
            }
            Msg::Ask {
                tab,
                id,
                site,
                kind,
            } => {
                let shown = self
                    .tabs
                    .iter()
                    .find(|t| t.id == tab)
                    .and_then(|t| host_of(&Self::shown_address(t)))
                    .unwrap_or_default();
                let ask = Ask {
                    id,
                    tab,
                    site,
                    shown,
                    kind,
                };
                // A checkout's dialog is the user's to read and answer, whatever an agent is at.
                let for_agent = (self.agent.acting() && !self.checkouts.holds(tab))
                    .then(|| ask.for_agent())
                    .flatten();
                if !self.tabs.iter().any(|t| t.id == tab) {
                    reply_to_page(id, &Reply::No);
                } else if let Some((reply, told)) = for_agent {
                    // A page held by a dialog runs nothing (the agent's own scripts included)
                    // until it's answered, and an agent has no way to: Trek answers as a browser
                    // driver does (`Ask::for_agent`) and the agent is told.
                    reply_to_page(id, &reply);
                    self.agent.dismissed(told);
                } else if let Some(waiting) = self.asks.iter_mut().find(|a| a.id == id) {
                    // One more request joined to one waiting (WebView2's microphone after its
                    // camera): the bar asks for both.
                    *waiting = ask;
                } else if ask.kind.is_link()
                    && self.asks.iter().any(|a| a.tab == tab && a.kind == ask.kind)
                {
                    // The same link again: one question is enough.
                } else {
                    self.asks.push(ask);
                }
            }
            Msg::External { tab: id, url } => {
                // The load that went there (a redirect to an app's scheme) didn't fail.
                let Some(tab) = self.tab_mut(id) else { return };
                if tab.page.loading && tab.page.committed_seq < tab.page.nav_seq {
                    tab.page.stopped();
                }
                let site = host_of(&Self::shown_address(tab)).unwrap_or_default();
                #[cfg(target_os = "macos")]
                let app = webkit::app_for(&url);
                #[cfg(windows)]
                let app = webview2::app_for(&url);
                #[cfg(target_os = "linux")]
                let app = webkitgtk::app_for(&url);
                #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
                let app = Some(t!("browser-ask-its-app"));
                let kind = AskKind::OpenApp { url, app };
                if !self.asks.iter().any(|a| a.tab == id && a.kind == kind) {
                    self.asks.push(Ask {
                        id: 0,
                        tab: id,
                        shown: site.clone(),
                        site,
                        kind,
                    });
                }
            }
            #[cfg(windows)]
            Msg::AppLink {
                tab: id,
                url,
                by,
                user,
            } => {
                let Some(tab) = self.tab_mut(id) else { return };
                let popup = tab.on_openers_blank() && webview2::by_itself(id);
                match webview2::who_asks(&by, &Self::shown_address(tab), popup, user) {
                    webview2::Asks::Page => self.handle(Msg::External { tab: id, url }, window, cx),
                    webview2::Asks::Site(from) => {
                        let ask = Msg::Ask {
                            tab: id,
                            id: webview2::next_ask(),
                            site: host_of(from).unwrap_or_default(),
                            kind: AskKind::OpenApp {
                                app: webview2::app_for(&url),
                                url,
                            },
                        };
                        self.handle(ask, window, cx);
                    }
                    webview2::Asks::Nobody => {
                        tracing::info!(
                            "browser: tab {id}'s frame went to an app's address by itself: not asked"
                        );
                        if popup {
                            self.handle(Msg::NotAsked(id), window, cx);
                        }
                    }
                }
            }
            #[cfg(any(target_os = "macos", windows))]
            Msg::NotAsked(id) => {
                let Some(tab) = self.tab_mut(id) else { return };
                if tab.page.loading && tab.page.committed_seq < tab.page.nav_seq {
                    tab.page.stopped();
                }
                if tab.on_openers_blank() {
                    self.close_tab(id, window, cx);
                }
            }
            Msg::LocalFile { tab: id, url } => {
                let url = from_view(url);
                let Some(tab) = self.tab_mut(id) else { return };
                if tab.page.loading && tab.page.committed_seq < tab.page.nav_seq {
                    tab.page.stopped();
                }
                let site = host_of(&Self::shown_address(tab)).unwrap_or_default();
                tracing::info!("browser: tab {id}'s page tried to open a local file; asking");
                if self.agent.acting() {
                    self.agent.dismissed(format!(
                        "The page tried to open {}, a file on {}; Trek stopped it and asked the user in the Browser.",
                        file_gate::shown(&url),
                        crate::words::words().this_computer
                    ));
                }
                let kind = AskKind::OpenFile { url };
                if !self.asks.iter().any(|a| a.tab == id && a.kind == kind) {
                    self.asks.push(Ask {
                        id: 0,
                        tab: id,
                        shown: site.clone(),
                        site,
                        kind,
                    });
                }
            }
            Msg::SubmitBlocked { tab: id, url } => {
                // A form submission to another site was refused while an agent's action ran:
                // its next answer says so (`Driver::blocked`).
                tracing::debug!("browser: tab {id}'s form to {} was refused", for_log(&url));
                self.agent
                    .blocked
                    .push(host_of(&url).unwrap_or_else(|| url.clone()));
            }
            Msg::LoadFailed {
                tab: id,
                url,
                domain,
                code,
            } => {
                let Some(tab) = self.tab_mut(id) else { return };
                let url = from_view(url);
                // Trek's own page failing (its error page too) leaves the view's own showing:
                // another error page of Trek's would fail the same way, again and again.
                if url.starts_with("trek://") {
                    tracing::warn!("browser: Trek's page {url} didn't load");
                    return;
                }
                // WebView2 may not say which address failed: the tab's own, then.
                let url = if url.is_empty() {
                    tab.page.url.clone()
                } else {
                    url
                };
                if let Some((heading, why)) = asks::load_failure(&domain, code, &url) {
                    tracing::info!("browser: {} failed: {domain} {code}", for_log(&url));
                    self.show_load_failure(id, url, Some((heading, &why)), cx);
                }
            }
            Msg::Crashed(id) => {
                self.forget_asks(id);
                // The page that asked for a passkey is gone with its process: an answer still
                // on its way (Touch ID up) reaches nobody, so a passkey being made must not take
                // an older one's place.
                #[cfg(target_os = "macos")]
                self.passkeys_gone(id, cx);
                #[cfg(any(target_os = "macos", target_os = "linux"))]
                self.passwords_gone(id, false, cx);
                let Some(tab) = self.tab_mut(id) else { return };
                let again = tab
                    .crashed
                    .is_some_and(|at| at.elapsed() < Duration::from_secs(60));
                tab.crashed = Some(Instant::now());
                let url = tab.page.address();
                tracing::warn!("browser: the page's process ended ({})", for_log(&url));
                if again || url.is_empty() {
                    let why = t!("browser-error-process");
                    self.show_load_failure(id, url, Some((asks::Heading::Crashed, &why)), cx);
                } else {
                    let _ = tab.view.read(cx).raw().reload();
                }
            }
            Msg::Download { tab: id, url, path } => {
                let name = asks::file_name(&path);
                self.downloads.entry(url).or_default().push_back((path, id));
                let mut close = false;
                if let Some(tab) = self.tab_mut(id) {
                    // The load that became the download didn't fail; a tab opened only for it
                    // (a link to the file with `target=_blank`) has nothing to show, and goes.
                    if tab.page.loading && tab.page.committed_seq < tab.page.nav_seq {
                        tab.page.stopped();
                    }
                    close = tab.opener.is_some() && tab.page.committed_seq == 0;
                }
                if close {
                    self.close_tab(id, window, cx);
                }
                self.toast(t!("browser-downloading", name = name), cx);
            }
            Msg::Downloaded { url, path, ok } => {
                let started = self
                    .downloads
                    .get_mut(&url)
                    .and_then(|q| q.pop_front())
                    .map(|(path, _)| path);
                if self.downloads.get(&url).is_some_and(|q| q.is_empty()) {
                    self.downloads.remove(&url);
                }
                let (message, undo) = downloaded(path.or(started), ok);
                self.workspace
                    .update(cx, |_, cx| cx.emit(WorkspaceEvent::Toast { message, undo }));
            }
            Msg::Ipc { tab, origin, body } => {
                self.handle_ipc(tab, from_view(origin), body, window, cx)
            }
            #[cfg(target_os = "macos")]
            Msg::Passkey {
                tab,
                id,
                origin,
                main_frame,
                body,
            } => self.passkey_message(tab, id, origin, main_frame, body, cx),
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            Msg::Password {
                tab,
                origin,
                frame,
                body,
            } => self.password_message(tab, origin, frame, body, cx),
            Msg::Drawn { tab: id, dark } => {
                let Some(tab) = self.tab_mut(id) else { return };
                if dark.is_some() && dark != tab.dark && tab.scheme_reloads > 0 {
                    tab.scheme_reloads -= 1;
                    let _ = tab.view.read(cx).raw().reload();
                }
            }
            #[cfg(windows)]
            Msg::History(id) => self.refresh_nav(id, cx),
            #[cfg(windows)]
            Msg::OpenPopup {
                opener,
                url,
                size,
                from,
                made,
            } => self.open_popup(opener, from_view(url), size, from, made, window, cx),
        }
        cx.notify();
    }

    /// Simulate a download's start and end, as the web view reports them (a test has no view).
    #[cfg(any(test, feature = "test-support"))]
    pub fn download_for_test(
        &mut self,
        url: &str,
        path: PathBuf,
        ok: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = self.active_tab().map(|t| t.id).unwrap_or_default();
        let url = url.to_string();
        self.handle(
            Msg::Download {
                tab,
                url: url.clone(),
                path: path.clone(),
            },
            window,
            cx,
        );
        self.handle(
            Msg::Downloaded {
                url,
                path: Some(path),
                ok,
            },
            window,
            cx,
        );
    }

    fn toast(&self, message: String, cx: &mut Context<Self>) {
        self.workspace.update(cx, |_, cx| {
            cx.emit(WorkspaceEvent::Toast {
                message,
                undo: None,
            })
        });
    }

    fn handle_ipc(
        &mut self,
        id: u64,
        origin: String,
        body: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(msg) = serde_json::from_str::<serde_json::Value>(&body) else {
            return;
        };
        let str_of = |k: &str| {
            msg.get(k)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string()
        };
        let internal = origin.starts_with("trek://");
        // A site's own pages have nothing to tell Trek.
        if self.site.is_some() && !internal {
            return;
        }
        match msg.get("t").and_then(|v| v.as_str()).unwrap_or_default() {
            "meta" => {
                if !internal {
                    self.force_dark_page(id, cx);
                }
                if let Some(icon) = favicon_url(&str_of("icon"), &origin) {
                    self.load_favicon(id, icon, cx);
                }
                if let Some(tab) = self.tab_mut(id) {
                    let title = str_of("title");
                    if !title.is_empty() && !internal {
                        tab.page.title = title;
                    }
                }
            }
            "url" => {
                // The page names its own address after a history change, and any page can name
                // any address: it counts only for the origin the view is on and the message came from.
                let actual = self
                    .tab_mut(id)
                    .and_then(|t| native::address(t.view.read(cx).raw()))
                    .map(from_view);
                let url = str_of("url");
                if let Some(tab) = self.tab_mut(id) {
                    if !url.is_empty()
                        && !internal
                        && same_origin(&url, &origin)
                        && actual.as_deref().is_some_and(|a| same_origin(&url, a))
                    {
                        tab.page.url = url;
                    }
                }
                self.refresh_nav(id, cx);
            }
            // The start page's search box, server rows, quick links and error page buttons.
            "go" if internal => {
                // A file typed into the start page's box is asked about: an agent can type there
                // too, and its `browser_open` of a file is the user's to allow.
                let url = normalize(&str_of("q"));
                if self.active == id {
                    match start_page_go(&url) {
                        StartGo::File => {
                            self.handle(Msg::LocalFile { tab: id, url }, window, cx);
                            return;
                        }
                        // An app's address is asked about as a link's is: an agent can type
                        // here too, and `smb:` or `ssh:` isn't its to open.
                        StartGo::App => {
                            self.handle(Msg::External { tab: id, url }, window, cx);
                            return;
                        }
                        StartGo::Page => self.navigate(url, cx),
                    }
                }
            }
            "servers" if internal => self.scan_servers(id, cx),
            // What the user picked comes from Trek's own world (`watch_pick`), never from here:
            // any script on the page can send these messages.
            _ => {}
        }
        let _ = window;
        cx.notify();
    }

    /// GPUI has no HTTP client here, so fetch the icon ourselves and hand it over as image bytes.
    fn load_favicon(&mut self, id: u64, url: String, cx: &mut Context<Self>) {
        let Some(tab) = self.tab_mut(id) else { return };
        if tab.page.favicon_url.as_deref() == Some(url.as_str()) {
            return;
        }
        tab.page.favicon_url = Some(url.clone());
        if let Some(cached) = self.favicons.get(&url).cloned() {
            if let Some(tab) = self.tab_mut(id) {
                tab.page.favicon = cached;
            }
            return;
        }
        let bytes = fetch_favicon(url.clone());
        cx.spawn(async move |this, cx| {
            let image = bytes
                .recv()
                .await
                .ok()
                .flatten()
                .and_then(decode_favicon)
                .map(Arc::new);
            let _ = this.update(cx, |this, cx| {
                this.favicons.insert(url.clone(), image.clone());
                for tab in this
                    .tabs
                    .iter_mut()
                    .filter(|t| t.page.favicon_url.as_deref() == Some(url.as_str()))
                {
                    tab.page.favicon = image.clone();
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn scan_servers(&mut self, id: u64, cx: &mut Context<Self>) {
        let task = cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { probe_servers() })
                .await;
            let list: Vec<serde_json::Value> = found
                .into_iter()
                .map(|(port, title)| serde_json::json!({ "port": port, "title": title }))
                .collect();
            let json = serde_json::Value::Array(list).to_string();
            let _ = this.update(cx, |this, cx| {
                let Some(tab) = this.tab_mut(id) else { return };
                let raw = tab.view.read(cx).raw();
                // Only hand the list to Trek's own page, never to a site the tab has since moved to.
                if native::address(raw).is_some_and(|u| from_view(u).starts_with("trek://")) {
                    let _ = raw.evaluate_script(&format!(
                        "window.__trekServers && window.__trekServers({json});"
                    ));
                }
            });
        });
        self._tasks.retain(|t| !t.is_ready());
        self._tasks.push(task);
    }

    fn start_editing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self
            .active_tab()
            .map(|t| t.page.address())
            .unwrap_or_default();
        self.editing = true;
        self.address.update(cx, |s, cx| {
            s.set_value(value, window, cx);
            s.focus(window, cx);
            s.select_all(window, cx);
        });
        cx.notify();
    }

    fn with_active(&self, cx: &App, f: impl FnOnce(&wry::WebView)) {
        if let Some(tab) = self.active_tab() {
            f(tab.view.read(cx).raw());
        }
    }

    fn reload_or_stop(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else { return };
        if tab.page.loading {
            native::stop(tab.view.read(cx).raw());
            let id = tab.id;
            if let Some(tab) = self.tab_mut(id) {
                tab.page.stopped();
            }
        } else if let Some(url) = tab.page.failed.clone() {
            self.navigate(url, cx);
        } else {
            let _ = tab.view.read(cx).raw().reload();
        }
        cx.notify();
    }

    fn toggle_picking(&mut self, cx: &mut Context<Self>) {
        if self.picking {
            self.stop_picking(cx);
        } else if let Some(id) = self
            .active_tab()
            .filter(|t| !t.page.url.starts_with("trek://"))
            .map(|t| t.id)
        {
            self.picking = true;
            self.pick_heard = None;
            // Windows' fallback when Trek's world can't be made runs the picker in the page's:
            // then the page could write its answer, and none is taken (`picked`).
            let untrusted = isolated::Untrusted::default();
            let in_world = untrusted.clone();
            self.with_active(cx, |wv| {
                let _ = isolated::eval(wv, PICK_JS, PICK_JS, Some(in_world), Box::new(|_| {}));
                let _ = wv.focus();
            });
            self.pick_watch = Some(self.watch_pick(id, untrusted, cx));
        }
        cx.notify();
    }

    fn stop_picking(&mut self, cx: &mut Context<Self>) {
        self.pick_watch = None;
        self.part_wanted = None;
        if self.picking {
            self.picking = false;
            self.with_active(cx, |wv| {
                let _ = isolated::eval(wv, PICK_STOP_JS, PICK_STOP_JS, None, Box::new(|_| {}));
            });
        }
    }

    /// Ask tab `id`'s picker, in Trek's world, what the user picked, until they pick, cancel, or
    /// picking ends some other way.
    fn watch_pick(
        &mut self,
        id: u64,
        untrusted: isolated::Untrusted,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        cx.spawn(async move |this, cx| {
            // The picker may not be in the page yet at the first asks: it's gone only once it was
            // seen there, or after a while without it.
            let (mut seen, mut asks) = (false, 0u32);
            loop {
                cx.background_executor().timer(PICK_POLL).await;
                asks += 1;
                // A poll that falls back to the page's own world reads what the page may have
                // written there: its own mark says so, set before its answer is read. Each answer
                // is judged by its own poll (and by where the picker was put), so one poll that
                // fell back doesn't cost a pick a later one reads in Trek's world.
                let polled = isolated::Untrusted::default();
                let in_poll = polled.clone();
                let asked = this.update(cx, |p, cx| {
                    if !p.picking || p.active != id {
                        return None;
                    }
                    let tab = p.tabs.iter().find(|t| t.id == id)?;
                    let (tx, rx) = async_channel::bounded::<String>(1);
                    let done: isolated::Done = Box::new(move |answer| {
                        let _ = tx.try_send(answer);
                    });
                    isolated::eval(
                        tab.view.read(cx).raw(),
                        PICK_POLL_JS,
                        PICK_POLL_JS,
                        Some(in_poll),
                        done,
                    )
                    .ok()?;
                    Some(rx)
                });
                let Ok(Some(rx)) = asked else { return };
                let answer = rx.recv().await.unwrap_or_default();
                let gone = answer.contains("gone");
                if !gone && answer.contains("waiting") {
                    seen = true;
                }
                if gone && !seen && asks < PICK_SETTLE {
                    continue;
                }
                let pages = untrusted.get() || polled.get();
                let done = this
                    .update(cx, |p, cx| p.picked(id, &answer, pages, cx))
                    .unwrap_or(true);
                if done {
                    return;
                }
            }
        })
    }

    /// The picker in tab `id` answered `answer` (`PICK_POLL_JS`); `untrusted`: it ran in the
    /// page's own world. Whether picking is over.
    fn picked(&mut self, id: u64, answer: &str, untrusted: bool, cx: &mut Context<Self>) -> bool {
        if !self.picking || self.active != id {
            return true;
        }
        // Nothing yet, or no answer (the page between documents): ask again.
        let Ok(msg) = agent_core::answer(answer) else {
            return false;
        };
        let heard = msg["t"].as_str().unwrap_or_default();
        self.pick_heard = Some(if untrusted {
            format!("{heard} (page)")
        } else {
            heard.to_string()
        });
        match heard {
            "pick" => {
                self.picking = false;
                if untrusted {
                    self.part_wanted = None;
                    tracing::warn!("browser: a pick from the page's own world was ignored");
                    self.toast(t!("browser-pick-unchecked"), cx);
                } else if self.part_picked(id, &msg, cx) {
                    // A board of screens asked for it.
                } else {
                    // The address is the tab's, not anything the page says.
                    let url = self
                        .tabs
                        .iter()
                        .find(|t| t.id == id)
                        .map(|t| {
                            native::address(t.view.read(cx).raw())
                                .map(from_view)
                                .unwrap_or_else(|| t.page.url.clone())
                        })
                        .unwrap_or_default();
                    let text = describe_pick(&url, &msg);
                    self.workspace.update(cx, |_, cx| {
                        cx.emit(WorkspaceEvent::InsertIntoComposer(text))
                    });
                }
            }
            "cancel" | "gone" => {
                self.picking = false;
                self.part_wanted = None;
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// The web view draws the page into a PNG itself (WebView2, WebKitGTK), at the size the macOS
    /// window crop comes to.
    #[cfg(any(windows, target_os = "linux"))]
    fn screenshot(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else { return };
        // WebView2 draws nothing for a view that's hidden, and never says so.
        if self.capturing || !self.visible || !tab.page.ready || !tab.view.read(cx).visible() {
            return;
        }
        let png = native::capture_png(tab.view.read(cx).raw());
        let id = self.captures.begin();
        self.capturing = true;
        cx.notify();
        let task = cx.spawn(async move |this, cx| {
            let dest: PathBuf = crate::mentions::snapshot_path();
            let result = match png.recv().await {
                Ok(Ok(bytes)) => {
                    let out = dest.clone();
                    cx.background_executor()
                        .spawn(
                            async move { std::fs::write(&out, bytes).map_err(|e| e.to_string()) },
                        )
                        .await
                        .map(|()| dest)
                }
                Ok(Err(message)) => Err(t!("browser-capture-failed", error = message)),
                Err(_) => Err(t!("browser-capture-closed")),
            };
            let _ = this.update(cx, |this, cx| this.captured(id, result, cx));
        });
        // A view that stops drawing mid-capture (a crashed page, a minimised window) never answers:
        // give up, or the button would spin for good.
        let timeout = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CAPTURE_TIMEOUT).await;
            let _ = this.update(cx, |this, cx| {
                this.captured(id, Err(t!("browser-capture-blank")), cx)
            });
        });
        self._tasks.retain(|t| !t.is_ready());
        self._tasks.push(task);
        self._tasks.push(timeout);
    }

    /// Screenshot `id` ended (an image to attach, or why not), unless it already did.
    #[cfg(any(windows, target_os = "linux"))]
    fn captured(&mut self, id: u64, result: Result<PathBuf, String>, cx: &mut Context<Self>) {
        if !self.captures.end(id) {
            return;
        }
        self.capturing = false;
        let event = match result {
            Ok(dest) => WorkspaceEvent::AttachImage(dest),
            Err(message) => WorkspaceEvent::Toast {
                message,
                undo: None,
            },
        };
        self.workspace.update(cx, |_, cx| cx.emit(event));
        cx.notify();
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    fn screenshot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else { return };
        if self.capturing || !self.visible {
            return;
        }
        let view = tab.view.read(cx);
        let rect = tab.frame.get();
        let Some(number) = native::window_number(view.raw()) else {
            return;
        };
        if rect.size.width <= px(0.) || rect.size.height <= px(0.) {
            return;
        }
        let window_width = f32::from(window.bounds().size.width);
        let dest: PathBuf = crate::mentions::snapshot_path();
        self.capturing = true;
        cx.notify();
        let task = cx.spawn(async move |this, cx| {
            let out = dest.clone();
            let result = cx
                .background_executor()
                .spawn(async move { capture_window_rect(number, window_width, rect, &out) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.capturing = false;
                let event = match result {
                    Ok(()) => WorkspaceEvent::AttachImage(dest),
                    Err(message) => WorkspaceEvent::Toast {
                        message,
                        undo: None,
                    },
                };
                this.workspace.update(cx, |_, cx| cx.emit(event));
                cx.notify();
            });
        });
        self._tasks.retain(|t| !t.is_ready());
        self._tasks.push(task);
    }

    fn set_zoom(&mut self, zoom: f64, cx: &mut Context<Self>) {
        let id = self.active;
        if let Some(tab) = self.tab_mut(id) {
            tab.zoom = zoom.clamp(ZOOM_STEPS[0], ZOOM_STEPS[ZOOM_STEPS.len() - 1]);
        }
        self.apply_zoom(cx);
        cx.notify();
    }

    /// Tell each page's view its zoom: its own times the interface's.
    fn apply_zoom(&mut self, cx: &mut Context<Self>) {
        let app = f64::from(crate::zoom::current(cx));
        for tab in &mut self.tabs {
            let want = tab.zoom * app;
            if (tab.zoom_applied - want).abs() > 1e-6 {
                tab.zoom_applied = want;
                let _ = tab.view.read(cx).raw().zoom(want);
            }
        }
    }

    /// ⌘+ / ⌘− / ⌘0 while the page has the keys: the page's own zoom, as a browser's are
    /// (`root`, which asks first). Whether there was a page to zoom.
    pub fn zoom_page(&mut self, step: crate::zoom::Step, cx: &mut Context<Self>) -> bool {
        if self
            .active_tab()
            .is_none_or(|t| t.page.url.starts_with("trek://"))
        {
            return false;
        }
        match step {
            crate::zoom::Step::In => self.step_zoom(true, cx),
            crate::zoom::Step::Out => self.step_zoom(false, cx),
            crate::zoom::Step::Reset => self.set_zoom(1.0, cx),
        }
        true
    }

    /// The page in front's own zoom (the panel's menu shows it).
    pub fn page_zoom(&self) -> Option<f64> {
        self.active_tab().map(|t| t.zoom)
    }

    fn step_zoom(&mut self, up: bool, cx: &mut Context<Self>) {
        let current = self.active_tab().map(|t| t.zoom).unwrap_or(1.0);
        let next = if up {
            ZOOM_STEPS.iter().copied().find(|z| *z > current + 0.001)
        } else {
            ZOOM_STEPS
                .iter()
                .rev()
                .copied()
                .find(|z| *z < current - 0.001)
        };
        if let Some(z) = next {
            self.set_zoom(z, cx);
        }
    }

    /// Show the Extensions page (Settings' link, the shots driver).
    pub fn open_extensions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_extensions_open(true, window, cx);
    }

    /// Show the Install card for `folder` on the Extensions page, opened if it isn't, as its
    /// **Folder…** does (shots driver's `ext-review`, without the native folder picker).
    #[cfg(feature = "shots")]
    pub fn review_extension_for_driver(
        &mut self,
        folder: std::path::PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.extensions.is_none() {
            self.open_extensions(window, cx);
        }
        if let Some((page, _)) = &self.extensions {
            page.update(cx, |p, cx| p.review_for_driver(folder, cx));
        }
    }

    /// Show the Extensions page in the page's place (`browser_extensions`), or close it.
    fn set_extensions_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.extensions = None;
        // WebKit's extensions need no view (WebView2's are a view's profile's: the page says so).
        if open && (self.active_tab().is_some() || cfg!(target_os = "macos")) {
            let view = self.active_tab().map(|t| t.view.clone());
            let address = self.active_tab().map(|t| t.page.address());
            let page = cx.new(|cx| ExtensionsPage::new(view, address, window, cx));
            let closing = cx.subscribe_in(&page, window, |this, _, event, window, cx| {
                if let ExtensionsEvent::Open(url) = event {
                    this.new_tab(url, window, cx);
                }
                this.set_extensions_open(false, window, cx);
            });
            self.stop_picking(cx);
            self.extensions = Some((page, closing));
        }
        self.sync_views(cx);
    }

    fn set_menu_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.menu_open = open;
        if open {
            self.stop_picking(cx);
        }
        self.sync_views(cx);
    }

    /// Keep internal pages in step with Trek's theme.
    fn sync_theme(&mut self, cx: &mut Context<Self>) {
        let vars = page_vars(cx);
        if *self.page_vars.borrow() == vars {
            return;
        }
        *self.page_vars.borrow_mut() = vars.clone();
        for tab in &self.tabs {
            let raw = tab.view.read(cx).raw();
            if native::address(raw).is_some_and(|u| from_view(u).starts_with("trek://")) {
                // The mark is the theme's too: its post is cream on Night, near-black on Paper.
                let _ = raw.evaluate_script(&format!(
                    "document.documentElement.style.cssText = {}; \
                     document.querySelectorAll('.brand img').forEach(i => i.src = '/{}');",
                    serde_json::Value::String(vars.clone()),
                    mark_address(&vars)
                ));
            }
        }
    }

    /// Ask every view for the page scheme the settings say (Auto: Trek's theme's), and darken
    /// light-only pages where the user asked for that.
    fn sync_scheme(&mut self, cx: &mut Context<Self>) {
        let dark = self.wants_dark(cx);
        let forced =
            self.site.is_none() && self.workspace.read(cx).settings.browser.force_dark && dark;
        let forced_changed = self.forced_dark != forced;
        self.forced_dark = forced;
        // Pages styled by `prefers-color-scheme` switch at once; one that picks its scheme as it
        // loads follows on its next load. Google's search pages are loaded again for it (see
        // `check_drawn_scheme`).
        let mut changed = vec![];
        for tab in &mut self.tabs {
            let raw = tab.view.read(cx).raw();
            if tab.dark != Some(dark) {
                native::set_dark(raw, dark);
                tab.dark = Some(dark);
                tab.scheme_reloads = 2;
                changed.push(tab.id);
            }
            if forced_changed && !tab.page.url.starts_with("trek://") {
                let _ = raw.evaluate_script(&force_dark_js(forced));
            }
        }
        for id in changed {
            self.check_drawn_scheme(id, cx);
        }
    }

    /// The scheme pages are asked for now: the setting's, Auto meaning Trek's theme's.
    fn wants_dark(&self, cx: &App) -> bool {
        // A site's page is part of Trek's own: its theme, whatever the Browser's pages are asked for.
        if self.site.is_some() {
            return cx.theme().mode.is_dark();
        }
        let browser = &self.workspace.read(cx).settings.browser;
        browser.page_scheme.is_dark(cx.theme().mode.is_dark())
    }

    /// For a page whose scheme lags a load (Google's search; see `scheme_lags_a_load`): a moment
    /// after it loads or its scheme changes, by when its script has noted the scheme asked for,
    /// see how it's drawn; drawn in the other scheme, it's loaded again (`Msg::Drawn`).
    fn check_drawn_scheme(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter().find(|t| t.id == id) else {
            return;
        };
        if self.site.is_some() || tab.scheme_reloads == 0 || !scheme_lags_a_load(&tab.page.url) {
            return;
        }
        let tx = self.tx.clone();
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(tab) = this.tabs.iter().find(|t| t.id == id) else {
                    return;
                };
                if tab.page.loading || !scheme_lags_a_load(&tab.page.url) {
                    return;
                }
                let _ = tab.view.read(cx).raw().evaluate_script_with_callback(
                    DRAWN_DARK_JS,
                    move |result| {
                        let dark = serde_json::from_str::<Option<bool>>(&result).ok().flatten();
                        let _ = tx.try_send(Msg::Drawn { tab: id, dark });
                    },
                );
            });
        });
        self._tasks.retain(|t| !t.is_ready());
        self._tasks.push(task);
    }

    /// A page of tab `id` loaded (or got its DOM): darken it if it needs that.
    fn force_dark_page(&self, id: u64, cx: &App) {
        if !self.forced_dark {
            return;
        }
        if let Some(tab) = self
            .tabs
            .iter()
            .find(|t| t.id == id && !t.page.url.starts_with("trek://"))
        {
            let _ = tab
                .view
                .read(cx)
                .raw()
                .evaluate_script(&force_dark_js(true));
        }
    }

    fn page_scheme(&self, cx: &App) -> trek_core::settings::PageScheme {
        self.workspace.read(cx).settings.browser.page_scheme
    }

    fn set_page_scheme(&mut self, scheme: trek_core::settings::PageScheme, cx: &mut Context<Self>) {
        self.workspace.update(cx, |ws, cx| {
            ws.settings.browser.page_scheme = scheme;
            ws.save_settings(cx);
        });
        self.sync_scheme(cx);
        cx.notify();
    }

    /// Block trackers in every tab, or stop, and load the page in front again so it shows: on
    /// macOS and Linux the big ad and tracker networks (`browser_extensions::blocker`), on Windows
    /// as Edge's Strict tracking prevention does (`native::block_trackers`).
    fn toggle_block_trackers(&mut self, cx: &mut Context<Self>) {
        let on = self.workspace.update(cx, |ws, cx| {
            ws.settings.browser.block_trackers = !ws.settings.browser.block_trackers;
            ws.save_settings(cx);
            ws.settings.browser.block_trackers
        });
        for tab in &self.tabs {
            #[cfg(not(windows))]
            browser_extensions::blocker::set(tab.view.read(cx).raw(), on);
            #[cfg(windows)]
            native::block_trackers(tab.view.read(cx).raw(), on);
        }
        if let Some(tab) = self
            .active_tab()
            .filter(|t| !t.page.url.starts_with("trek://"))
        {
            let _ = tab.view.read(cx).raw().reload();
        }
        cx.notify();
    }

    /// Have the ad blocker ready for the sites allowed now (what WebKit compiled before is found
    /// in its store at once).
    fn compile_adblock(&mut self, cx: &mut Context<Self>) {
        if self.site.is_some() {
            return;
        }
        let browser = self.workspace.read(cx).settings.browser.clone();
        #[cfg(not(windows))]
        if browser.ad_blocker {
            let allowed = browser.ad_allow.clone();
            self.adblock.update(cx, |a, cx| a.compile(allowed, cx));
        }
        // Trek's own blocker (uBlock Origin's lists), when it's on.
        let on = self.blocker_on(cx);
        self.adblock.update(cx, |a, cx| {
            a.run_blocker(on, browser.ad_allow, browser.my_filters, false, cx)
        });
    }

    /// Whether Trek's own blocker is on: as the settings say, and on Windows not beside the uBlock
    /// Origin the user imported.
    fn blocker_on(&self, cx: &App) -> bool {
        #[cfg(windows)]
        if self.adblock.read(cx).own_blocks() {
            return false;
        }
        browser_adblock::blocker_on(&self.workspace.read(cx).settings.browser)
    }

    /// Put the ad blocker's current lists on every tab's view (macOS, Linux), in place of the ones it
    /// had; load the page in front again when blocking began or stopped.
    #[cfg(not(windows))]
    fn sync_adblock(&mut self, cx: &mut Context<Self>) {
        let on = self.workspace.read(cx).settings.browser.ad_blocker;
        let lists = if on {
            self.adblock.read(cx).lists().to_vec()
        } else {
            vec![]
        };
        let same = lists.len() == self.adblock_applied.len()
            && lists
                .iter()
                .zip(&self.adblock_applied)
                .all(|(a, b)| browser_adblock::webkit::same(a, b));
        if same {
            cx.notify();
            return;
        }
        let toggled = lists.is_empty() != self.adblock_applied.is_empty();
        self.adblock_paused = None;
        for tab in &self.tabs {
            browser_adblock::webkit::apply(tab.view.read(cx).raw(), &self.adblock_applied, &lists);
        }
        self.adblock_applied = lists;
        if toggled || std::mem::take(&mut self.adblock_reload) {
            self.reload_page_in_front(cx);
        }
        cx.notify();
    }

    /// Install an imported ad blocker waiting for a view (Windows: the extension itself, in the
    /// profile every tab shares), and keep Trek's own off while that one is on.
    #[cfg(windows)]
    fn sync_adblock(&mut self, cx: &mut Context<Self>) {
        if self.adblock.update(cx, |a, _| a.take_own_turned_on()) {
            self.workspace.update(cx, |ws, cx| {
                ws.settings.browser.blocker_off = true;
                ws.save_settings(cx);
            });
            self.compile_adblock(cx);
        }
        let Some(view) = self.active_tab().map(|t| t.view.clone()) else {
            return;
        };
        if self.adblock.update(cx, |a, _| a.ask_own()) {
            let view = view.clone();
            self._tasks.push(cx.spawn(async move |this, cx| {
                let on = browser_extensions::imported_ad_blocker(view, false, cx).await;
                let _ = this.update(cx, |this, cx| {
                    this.adblock.update(cx, |a, _| a.own_is(on));
                    this.compile_adblock(cx);
                });
            }));
        }
        let Some(folder) = self.adblock.update(cx, |a, _| a.take_pending()) else {
            cx.notify();
            return;
        };
        let reply = browser_extensions::install(view.read(cx).raw(), &folder);
        let ws = self.workspace.clone();
        self._tasks.push(cx.spawn(async move |this, cx| {
            let answer = reply
                .recv()
                .await
                .unwrap_or_else(|_| Err(t!("browser-webview2-silent")));
            let id = answer.as_ref().ok().map(|ext| ext.id.clone());
            let message = match answer {
                Ok(ext) => t!("browser-adblock-installed", name = ext.name),
                Err(e) => t!("browser-adblock-install-failed", error = e),
            };
            let _ = ws.update(cx, |_, cx| {
                cx.emit(WorkspaceEvent::Toast {
                    message,
                    undo: None,
                })
            });
            let _ = this.update(cx, |this, cx| {
                this.adblock.update(cx, |a, cx| match id {
                    Some(id) => a.own_installed(id, cx),
                    None => a.own_is(Ok(false)),
                });
                this.compile_adblock(cx);
                this.reload_page_in_front(cx);
            });
        }));
    }

    /// Load the web page in front again (not one of Trek's own).
    fn reload_page_in_front(&self, cx: &App) {
        if let Some(tab) = self
            .active_tab()
            .filter(|t| !t.page.url.starts_with("trek://"))
        {
            let _ = tab.view.read(cx).raw().reload();
        }
    }

    /// The site of the page in front, for "Allow ads on this site".
    fn site_in_front(&self) -> Option<String> {
        self.active_tab()
            .filter(|t| t.page.failed.is_none())
            .and_then(|t| browser_adblock::site_of(&t.page.url))
    }

    /// Let ads load on `site`, or stop. Allowing shows at once: the tab in front goes without the
    /// lists and loads again, while they compile with the site let through (the other tabs get
    /// them then). Blocking again waits for that compile, then loads again.
    fn toggle_allow_site(&mut self, site: String, cx: &mut Context<Self>) {
        let allowed = self.workspace.update(cx, |ws, cx| {
            let list = &mut ws.settings.browser.ad_allow;
            let allowed = match list.iter().position(|s| *s == site) {
                Some(ix) => {
                    list.remove(ix);
                    false
                }
                None => {
                    list.push(site);
                    list.sort();
                    true
                }
            };
            ws.save_settings(cx);
            allowed
        });
        // An import blocks by itself on Windows, where it's an extension.
        let imported = !cfg!(windows) && self.workspace.read(cx).settings.browser.ad_blocker;
        #[cfg(windows)]
        let _ = allowed;
        #[cfg(not(windows))]
        if allowed && imported {
            if let Some(tab) = self.active_tab() {
                let view = tab.view.read(cx).raw();
                browser_adblock::webkit::apply(view, &self.adblock_applied, &[]);
                let _ = view.reload();
                self.adblock_paused = Some(tab.id);
            }
        } else if imported {
            self.adblock_reload = true;
        }
        self.compile_adblock(cx);
        // Trek's own blocker lets the site through (or stops) at once: the page loads again.
        if !imported && let Some(tab) = self.active_tab() {
            let _ = tab.view.read(cx).raw().reload();
        }
        cx.notify();
    }

    /// Turn Trek's own blocker on or off: the setting, then every tab's next page (the one in
    /// front loads again). On Windows the uBlock Origin the user imported goes off first.
    fn set_blocker(&mut self, on: bool, cx: &mut Context<Self>) {
        #[cfg(windows)]
        if on
            && self.adblock.read(cx).own_blocks()
            && let Some(view) = self.active_tab().map(|t| t.view.clone())
        {
            self._tasks.push(cx.spawn(async move |this, cx| {
                let still = browser_extensions::imported_ad_blocker(view, true, cx).await;
                let _ = this.update(cx, |this, cx| {
                    let off = still == Ok(false);
                    this.adblock.update(cx, |a, cx| {
                        a.own_is(still);
                        cx.notify();
                    });
                    if off {
                        this.set_blocker(true, cx);
                    }
                });
            }));
            return;
        }
        self.adblock.update(cx, |a, _| {
            if on {
                a.retry_failed();
            } else {
                a.blocker.error = None;
            }
        });
        self.workspace.update(cx, |ws, cx| {
            ws.settings.browser.blocker_off = !on;
            ws.settings.browser.blocker_agreed |= on && browser_adblock::ASKS_FIRST;
            ws.save_settings(cx);
        });
        self.compile_adblock(cx);
        if let Some(tab) = self
            .active_tab()
            .filter(|t| !t.page.url.starts_with("trek://"))
        {
            let _ = tab.view.read(cx).raw().reload();
        }
        cx.notify();
    }

    /// Let the user pick an element on the page in front to block there from now on:
    /// `site##selector` joins their own filters, and the element goes at once.
    fn pick_element(&mut self, cx: &mut Context<Self>) {
        let Some((tab, site)) = self
            .active_tab()
            .and_then(|t| Some((t.id, browser_adblock::site_of(&t.page.url)?)))
        else {
            return;
        };
        let picked = browser_adblock::page::pick(tab);
        cx.spawn(async move |this, cx| {
            let Ok(Some(selector)) = picked.recv().await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.block_selector(tab, &site, &selector, cx)
            });
        })
        .detach();
    }

    /// Block `selector` on `site` from now on (and on tab `tab`'s page at once).
    fn block_selector(&mut self, tab: u64, site: &str, selector: &str, cx: &mut Context<Self>) {
        let line = format!("{site}##{selector}");
        browser_adblock::page::hide_now(tab, selector);
        self.workspace.update(cx, |ws, cx| {
            let mine = &mut ws.settings.browser.my_filters;
            if !mine.contains(&line) {
                mine.push(line);
            }
            ws.save_settings(cx);
        });
        self.compile_adblock(cx);
        cx.notify();
    }

    fn toggle_force_dark(&mut self, cx: &mut Context<Self>) {
        self.workspace.update(cx, |ws, cx| {
            ws.settings.browser.force_dark = !ws.settings.browser.force_dark;
            ws.save_settings(cx);
        });
        self.sync_scheme(cx);
        cx.notify();
    }

    /// The active tab's page: a native view laid exactly over its area (see `native::place`).
    /// The area keeps a hitbox, so GPUI under it gets no hover; a press outside it hands the
    /// keys back to Trek.
    fn page_view(tab: &Tab, cx: &App) -> AnyElement {
        let view = tab.view.read(cx);
        let (handle, shown) = (view.handle(), view.visible());
        let frame = tab.frame.clone();
        let place = handle.clone();
        canvas(
            move |bounds, window, _| {
                frame.set(bounds);
                if shown {
                    // The window's points: the layout's, times the interface zoom (`zoom`),
                    // snapped to the display's own pixels.
                    let z = f64::from(window.ui_zoom());
                    let rect = snap_frame(
                        f64::from(f32::from(bounds.origin.x)) * z,
                        f64::from(f32::from(bounds.origin.y)) * z,
                        f64::from(f32::from(bounds.size.width)) * z,
                        f64::from(f32::from(bounds.size.height)) * z,
                        f64::from(window.scale_factor()) / z,
                    );
                    native::place(place.raw(), rect);
                }
                window.insert_hitbox(bounds, HitboxBehavior::Normal)
            },
            move |bounds, _, window, _| {
                window.on_mouse_event(move |event: &MouseDownEvent, _, _, _| {
                    if !bounds.contains(&event.position) {
                        let _ = handle.raw().focus_parent();
                    }
                });
            },
        )
        .size_full()
        .into_any_element()
    }

    /// The ⋯ menu's ad blocker rows: Trek's own on or off, the site in front let through, and the
    /// import, on or off too (on Windows that's an extension, managed on the Extensions page).
    fn adblock_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let check = |on: bool| {
            on.then(|| {
                Icon::new(IconName::Check)
                    .small()
                    .text_color(theme.foreground)
            })
        };
        let blocker = self.adblock.read(cx);
        let (imported, busy, error) = (
            blocker.imported.clone().filter(|i| !i.extension),
            blocker.busy.clone(),
            blocker.error.clone(),
        );
        let settings = &self.workspace.read(cx).settings.browser;
        let (on, allowed) = (settings.ad_blocker, settings.ad_allow.clone());
        let trek_on = self.blocker_on(cx);
        #[cfg(not(target_os = "macos"))]
        let agreed = settings.blocker_agreed;
        let mut rows = vec![];
        // Trek's own blocker: uBlock Origin's lists, on unless turned off (on Linux and Windows
        // once the user has turned it on: the row says what that downloads).
        {
            let state = blocker.blocker.clone();
            rows.push(
                ui::menu_row("browser-blocker-toggle", false, cx)
                    .test_support()
                    .child(Icon::new(Lucide::Shield).xsmall())
                    .child(div().flex_1().child(t!("browser-block-ads-lists")))
                    .children(check(trek_on))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_blocker(!trek_on, cx);
                    }))
                    .into_any_element(),
            );
            if trek_on && let Some(site) = self.site_in_front() {
                let allowing = allowed.contains(&site);
                rows.push(
                    ui::menu_row("browser-adblock-allow-site", false, cx)
                        .test_support()
                        .child(Icon::new(Lucide::CircleSlash).xsmall())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(t!("browser-allow-ads", site = &site)),
                        )
                        .children(check(allowing))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_allow_site(site.clone(), cx);
                        }))
                        .into_any_element(),
                );
                if !allowing {
                    rows.push(
                        ui::menu_row("browser-blocker-pick", false, cx)
                            .test_support()
                            .child(Icon::new(Lucide::Crosshair).xsmall())
                            .child(div().flex_1().child(t!("browser-block-element")))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.set_menu_open(false, cx);
                                this.pick_element(cx);
                            }))
                            .into_any_element(),
                    );
                }
            }
            let line = match (&state.busy, &state.error, &state.stats) {
                (Some(busy), _, _) => Some(
                    h_flex()
                        .gap(px(6.))
                        .child(Spinner::new().xsmall())
                        .child(busy.clone())
                        .into_any_element(),
                ),
                (None, Some(e), _) if trek_on || cfg!(windows) => Some(
                    div()
                        .text_color(theme.red)
                        .child(e.clone())
                        .into_any_element(),
                ),
                (None, _, Some(stats)) if trek_on => Some(
                    div()
                        .child(browser_adblock::blocker_summary(stats, &state))
                        .into_any_element(),
                ),
                #[cfg(not(target_os = "macos"))]
                (None, _, _) if !trek_on && !agreed => Some(
                    div()
                        .child(t!(
                            "browser-blocker-first-download",
                            size = browser_adblock::lists::FIRST_DOWNLOAD_MB
                        ))
                        .into_any_element(),
                ),
                _ => None,
            };
            if let Some(line) = line {
                rows.push(
                    div()
                        .id("browser-blocker-status")
                        .test_support()
                        .px(px(12.))
                        .pl(px(32.))
                        .pb(px(6.))
                        .text_size(to_rems(text::META))
                        .text_color(muted)
                        .child(line)
                        .into_any_element(),
                );
            }
        }
        let import_row = |label: String, cx: &mut Context<Self>| {
            ui::menu_row("browser-adblock-import", false, cx)
                .test_support()
                .child(Icon::new(Lucide::Shield).xsmall())
                .child(div().flex_1().child(label))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.set_menu_open(false, cx);
                    browser_adblock::pick_and_import(this.workspace.clone(), cx);
                }))
                .into_any_element()
        };
        // No ad blocker on: block ads with uBlock Origin Lite, on the Extensions page.
        if !trek_on && !(imported.is_some() && on) && browser_extensions::offers_ad_blocking() {
            rows.push(
                ui::menu_row("browser-block-ads", false, cx)
                    .test_support()
                    .child(Icon::new(Lucide::Shield).xsmall())
                    .child(div().flex_1().child(t!("browser-block-ads-everywhere")))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.set_menu_open(false, cx);
                        this.set_extensions_open(true, window, cx);
                        if let Some((page, _)) = &this.extensions {
                            page.update(cx, |page, cx| page.block_ads(cx));
                        }
                    }))
                    .into_any_element(),
            );
        }
        match &imported {
            None if cfg!(windows) || busy.is_none() => {
                rows.push(import_row(t!("settings-adblock-import"), cx));
            }
            None => {}
            Some(imported) => {
                rows.push(
                    ui::menu_row("browser-adblock-toggle", false, cx)
                        .test_support()
                        .child(Icon::new(Lucide::Shield).xsmall())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(t!("browser-block-ads-with", name = &imported.name)),
                        )
                        .children(check(on))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            browser_adblock::set_enabled(&this.workspace.clone(), !on, cx);
                        }))
                        .into_any_element(),
                );
                #[cfg(not(windows))]
                if on
                    && !trek_on
                    && let Some(site) = self.site_in_front()
                {
                    let allowing = allowed.contains(&site);
                    rows.push(
                        ui::menu_row("browser-adblock-allow-site", false, cx)
                            .test_support()
                            .child(Icon::new(Lucide::CircleSlash).xsmall())
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(t!("browser-allow-ads", site = &site)),
                            )
                            .children(check(allowing))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_allow_site(site.clone(), cx);
                            }))
                            .into_any_element(),
                    );
                }
            }
        }
        let _ = &allowed;
        let note = match (busy, error) {
            (Some(busy), _) => Some(
                h_flex()
                    .gap(px(6.))
                    .child(Spinner::new().xsmall())
                    .child(busy)
                    .into_any_element(),
            ),
            (None, Some(e)) => Some(div().text_color(theme.red).child(e).into_any_element()),
            (None, None) => imported
                .as_ref()
                .map(|i| div().child(i.summary()).into_any_element()),
        };
        if let Some(note) = note {
            rows.push(
                div()
                    .id("browser-adblock-status")
                    .test_support()
                    .px(px(8.))
                    .pl(px(24.))
                    .pb(px(6.))
                    .text_size(to_rems(text::META))
                    .text_color(muted)
                    .child(note)
                    .into_any_element(),
            );
        }
        rows
    }

    fn more_menu(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (is_page, zoom) = self
            .active_tab()
            .map(|t| (!t.page.url.starts_with("trek://"), t.zoom))
            .unwrap_or((false, 1.0));
        let failed = self.active_tab().is_some_and(|t| t.page.failed.is_some());
        let row = |id: &'static str,
                   icon: Icon,
                   label: String,
                   enabled: bool,
                   cx: &mut Context<Self>,
                   f: fn(&mut Self, &mut Context<Self>)| {
            ui::menu_row(id, false, cx)
                .child(icon.xsmall())
                .child(div().flex_1().child(label))
                .when(!enabled, |el| el.opacity(0.45).cursor_default())
                .when(enabled, |el| {
                    el.on_click(cx.listener(move |this, _, _, cx| {
                        f(this, cx);
                        this.set_menu_open(false, cx);
                    }))
                })
                .into_any_element()
        };
        let zoom_button = |id: &'static str, icon: Lucide, up: bool, cx: &mut Context<Self>| {
            div()
                .id(id)
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(fluent::control(radius::CONTROL)))
                .cursor_pointer()
                .hover(|s| s.bg(theme.foreground.opacity(0.08)))
                .child(Icon::new(icon).xsmall())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.step_zoom(up, cx);
                }))
        };
        let zoom_row = h_flex()
            .px(px(8.))
            .h(px(28.))
            .gap(px(6.))
            .text_size(to_rems(text::LABEL))
            .child(Icon::new(Lucide::ZoomIn).xsmall())
            .child(div().flex_1().child(t!("keys-zoom")))
            .child(zoom_button("browser-zoom-out", Lucide::Minus, false, cx))
            .child(
                div()
                    .id("browser-zoom-reset")
                    .w(px(44.))
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(fluent::control(radius::CONTROL)))
                    .text_size(to_rems(text::META))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.foreground.opacity(0.08)))
                    .child(format!("{:.0}%", zoom * 100.))
                    .on_click(cx.listener(|this, _, _, cx| this.set_zoom(1.0, cx))),
            )
            .child(zoom_button("browser-zoom-in", Lucide::Plus, true, cx))
            .into_any_element();
        let separator = || {
            div()
                .my(px(4.))
                // From edge to edge of the menu, past its own room.
                .mx(px(-4.))
                .h(px(1.))
                .bg(theme.border)
                .into_any_element()
        };

        use trek_core::settings::PageScheme;
        let scheme = self.page_scheme(cx);
        let forcing = self.workspace.read(cx).settings.browser.force_dark;
        let scheme_row = h_flex()
            .px(px(8.))
            .h(px(28.))
            .gap(px(6.))
            .text_size(to_rems(text::LABEL))
            .child(Icon::new(scheme_icon(scheme)).xsmall())
            .child(div().flex_1().child(t!("browser-scheme")))
            .child(ui::segmented(
                "browser-pages",
                vec![
                    (PageScheme::Auto, t!("browser-scheme-auto")),
                    (PageScheme::Light, t!("browser-scheme-light")),
                    (PageScheme::Dark, t!("browser-scheme-dark")),
                ],
                scheme,
                {
                    let this = cx.entity().downgrade();
                    move |scheme, _, cx| {
                        cx.stop_propagation();
                        this.update(cx, |this, cx| this.set_page_scheme(scheme, cx))
                            .ok();
                    }
                },
                cx,
            ))
            .into_any_element();
        let force_row = ui::menu_row("browser-force-dark", false, cx)
            .test_support()
            .child(Icon::new(Lucide::Contrast).xsmall())
            .child(div().flex_1().child(t!("browser-force-dark")))
            .when(forcing, |el| {
                el.child(
                    Icon::new(IconName::Check)
                        .small()
                        .text_color(theme.foreground),
                )
            })
            .on_click(cx.listener(|this, _, _, cx| this.toggle_force_dark(cx)))
            .into_any_element();
        let keeping = keeps_tabs(self.workspace.read(cx));
        let keep_row = ui::menu_row("browser-keep-tabs", false, cx)
            .test_support()
            .child(Icon::new(Lucide::RotateCcwClock).xsmall())
            .child(div().flex_1().child(t!("settings-browser-keep-tabs")))
            .when(keeping, |el| {
                el.child(
                    Icon::new(IconName::Check)
                        .small()
                        .text_color(theme.foreground),
                )
            })
            .on_click(cx.listener(|this, _, _, cx| this.toggle_keep_tabs(cx)))
            .into_any_element();

        let block_row = {
            let blocking = self.workspace.read(cx).settings.browser.block_trackers;
            // WebKit's list takes in ad networks too; Edge's tracking prevention, trackers. Not
            // "ads": a site's own ads (YouTube's) aren't on it; that's the ad blocker's.
            let label = if cfg!(windows) {
                t!("browser-block-trackers")
            } else {
                t!("browser-block-networks")
            };
            ui::menu_row("browser-block-trackers", false, cx)
                .test_support()
                .child(Icon::new(Lucide::Shield).xsmall())
                .child(div().flex_1().child(label))
                .when(blocking, |el| {
                    el.child(
                        Icon::new(IconName::Check)
                            .small()
                            .text_color(theme.foreground),
                    )
                })
                .on_click(cx.listener(|this, _, _, cx| this.toggle_block_trackers(cx)))
                .into_any_element()
        };
        let adblock_rows = self.adblock_rows(cx);

        ui::menu_surface(cx)
            .w(px(280.))
            .child(scheme_row)
            .child(force_row)
            .child(block_row)
            .children(adblock_rows)
            .child(keep_row)
            .child(separator())
            .child(row(
                "browser-copy-url",
                Icon::new(Lucide::Copy),
                t!("browser-copy-url"),
                is_page,
                cx,
                |this, cx| {
                    if let Some(tab) = this.active_tab() {
                        cx.write_to_clipboard(ClipboardItem::new_string(tab.page.address()));
                    }
                },
            ))
            .child(row(
                "browser-hard-reload",
                Icon::new(Lucide::RotateCw),
                t!("browser-hard-reload"),
                is_page,
                cx,
                |this, cx| {
                    this.with_active(cx, native::hard_reload);
                },
            ))
            .child(row(
                "browser-external",
                Icon::new(Lucide::ExternalLink),
                t!("browser-open-default"),
                is_page || failed,
                cx,
                |this, cx| {
                    if let Some(url) = this
                        .active_tab()
                        .filter(|t| t.page.failed.is_some() || !t.page.url.starts_with("trek://"))
                        .map(|t| t.page.address())
                    {
                        cx.open_url(&url);
                    }
                },
            ))
            .when(cfg!(target_os = "macos"), |el| {
                el.child(row(
                    "browser-safari",
                    Icon::new(Lucide::Compass),
                    t!("browser-open-safari"),
                    is_page || failed,
                    cx,
                    |this, _| {
                        if let Some(url) = this
                            .active_tab()
                            .filter(|t| {
                                t.page.failed.is_some() || !t.page.url.starts_with("trek://")
                            })
                            .map(|t| t.page.address())
                        {
                            open_in_safari(&url);
                        }
                    },
                ))
            })
            // The passwords (and, on macOS, passkeys) it signs in with: the lists are in Settings.
            .when(cfg!(any(target_os = "macos", target_os = "linux")), |el| {
                el.child(row(
                    "browser-passkeys",
                    Icon::new(crate::icons::Mark::Passwords),
                    t!("browser-passwords"),
                    true,
                    cx,
                    |this, cx| {
                        this.workspace.update(cx, |ws, cx| {
                            ws.open_settings(
                                crate::workspace::SettingsSection::WebsitePasswords,
                                cx,
                            )
                        });
                    },
                ))
            })
            .when(browser_extensions::AVAILABLE, |el| {
                el.child(
                    ui::menu_row("browser-extensions-open", false, cx)
                        .test_support()
                        .child(Icon::new(crate::icons::Mark::Extensions).xsmall())
                        .child(div().flex_1().child(t!("settings-extensions-open")))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.set_menu_open(false, cx);
                            this.set_extensions_open(true, window, cx);
                        })),
                )
            })
            .child(row(
                "browser-devtools",
                Icon::new(Lucide::CodeXml),
                t!("browser-devtools"),
                true,
                cx,
                |this, cx| {
                    this.with_active(cx, |wv| wv.open_devtools());
                },
            ))
            // Extensions' own DevTools panels (React Developer Tools' Components and Profiler),
            // for the page in front, in a window of Trek's: WebKit's inspector takes none.
            .children(
                browser_extensions::devtools_extensions()
                    .into_iter()
                    .enumerate()
                    .map(|(i, (id, name))| {
                        ui::menu_row(("browser-extension-devtools", i), false, cx)
                            .child(Icon::new(Lucide::CodeXml).xsmall())
                            .child(
                                div()
                                    .flex_1()
                                    .child(t!("browser-devtools-extension", name = name)),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_menu_open(false, cx);
                                browser_extensions::open_devtools(&id);
                            }))
                    }),
            )
            .child(separator())
            .child(zoom_row)
            .child(separator())
            .child(div().text_color(theme.button_danger_foreground).child(row(
                "browser-clear-data",
                Icon::new(Lucide::Eraser),
                t!("browser-clear-data"),
                true,
                cx,
                |this, cx| {
                    this.with_active(cx, |wv| {
                        let _ = wv.clear_all_browsing_data();
                    });
                    this.workspace.update(cx, |_, cx| {
                        cx.emit(WorkspaceEvent::Toast {
                            message: t!("browser-data-cleared"),
                            undo: None,
                        })
                    });
                },
            )))
            .into_any_element()
    }

    fn render_tab(&self, tab: &Tab, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let page = &tab.page;
        let icon: AnyElement = if page.loading && !page.is_start() {
            Spinner::new().xsmall().color(muted).into_any_element()
        } else if page.is_start() {
            Icon::new(Lucide::Globe)
                .xsmall()
                .text_color(muted)
                .into_any_element()
        } else if let Some(image) = page.favicon.clone() {
            img(image)
                .size(px(14.))
                .flex_none()
                .rounded(px(radius::TAG))
                .with_fallback(move || {
                    Icon::new(Lucide::Globe)
                        .xsmall()
                        .text_color(muted)
                        .into_any_element()
                })
                .into_any_element()
        } else {
            Icon::new(Lucide::Globe)
                .xsmall()
                .text_color(muted)
                .into_any_element()
        };
        self.tab_chip(tab.id, icon, page.label().shown().into_owned(), cx)
    }

    /// A tab kept from the last launch, not shown yet: its title (else its site), a globe until
    /// its page loads, and the same click and close as any tab.
    fn render_waiting_tab(&self, w: &Waiting, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let icon = if w.waking {
            Spinner::new().xsmall().color(muted).into_any_element()
        } else if let Some((_, image)) = w.favicon.clone() {
            // A suspended tab keeps its site's icon.
            img(image)
                .size(px(14.))
                .flex_none()
                .rounded(px(radius::TAG))
                .with_fallback(move || {
                    Icon::new(Lucide::Globe)
                        .xsmall()
                        .text_color(muted)
                        .into_any_element()
                })
                .into_any_element()
        } else {
            Icon::new(Lucide::Globe)
                .xsmall()
                .text_color(muted)
                .into_any_element()
        };
        let label = match w.kept.title.trim() {
            "" => host_of(&w.kept.url).unwrap_or_else(|| w.kept.url.clone()),
            title => title.to_string(),
        };
        self.tab_chip(w.id, icon, label, cx)
    }

    /// One tab in the strip: `icon`, `label`, its close button, and a click that brings it to
    /// the front.
    fn tab_chip(
        &self,
        id: u64,
        icon: AnyElement,
        label: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let active = id == self.active;
        ui::tab(h_flex().id(("browser-tab", id as usize)), active, cx)
            .group("browser-tab")
            .relative()
            .flex_1()
            .min_w(px(72.))
            .max_w(px(220.))
            .pl(px(8.))
            .pr(px(4.))
            .gap(px(6.))
            .child(
                div()
                    .flex_none()
                    .size(px(14.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon),
            )
            // A Trek bot's tab: its character, as its sign-ins are the bot's, not the user's.
            .when_some(
                self.profile_of(id)
                    .flatten()
                    .and_then(|bot| self.workspace.read(cx).bot(&bot).cloned()),
                |el, bot| {
                    el.child(
                        div()
                            .id(("browser-tab-bot", id as usize))
                            .test_support()
                            .flex_none()
                            .tooltip({
                                let tip = t!("browser-tab-bot", name = &bot.name);
                                move |window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(tip.clone())
                                        .build(window, cx)
                                }
                            })
                            .child(crate::bots::bot_avatar(&bot, 16.)),
                    )
                },
            )
            .child(div().flex_1().min_w_0().truncate().child(label))
            .when(!active && self.asks.iter().any(|a| a.tab == id), |el| {
                el.child(
                    div()
                        .flex_none()
                        .size(px(6.))
                        .rounded_full()
                        // A site in a tab behind asks something: it needs the user.
                        .bg(crate::palette::needs_you(cx)),
                )
            })
            .child(
                div()
                    .id(("browser-tab-close", id as usize))
                    .flex_none()
                    .size(px(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(fluent::control(radius::CONTROL)))
                    .when(!active, |el| {
                        el.invisible().group_hover("browser-tab", |s| s.visible())
                    })
                    .hover(|s| s.bg(theme.foreground.opacity(0.1)))
                    .child(Icon::new(IconName::Close).xsmall())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.close_tab(id, window, cx);
                    })),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.show_tab(id, window, cx)))
            // Its menu: Keep awake, Close. The page's view hides meanwhile, as for the ⋯ menu.
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.tab_menu = Some((id, e.position));
                    this.sync_views(cx);
                }),
            )
            // Counted by the capture build's checks (a page's popup without a size is a tab of its own).
            .test_support()
            .into_any_element()
    }

    /// The toolbar's key for saved passwords (macOS and Linux).
    fn password_offer_key(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            self.password_offer_button(cx)
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            let _ = cx;
            None
        }
    }

    /// The toolbar's key, when the front tab has a passkey on offer (macOS).
    fn passkey_offer_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        #[cfg(target_os = "macos")]
        {
            let site = self.passkey_offer()?;
            Some(
                tool_button(
                    "browser-passkey-offer",
                    crate::icons::Mark::Passkeys,
                    t!("browser-passkey-offer", site = site),
                )
                .on_click(cx.listener(|this, _, _, cx| this.passkey_open_offer(cx)))
                .into_any_element(),
            )
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = cx;
            None
        }
    }

    fn render_url_pill(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let tab = self.active_tab();
        let zoom = tab.map(|t| t.zoom).unwrap_or(1.0);
        let edge = gpui_kit::component::face::field(cx);
        let pill = h_flex()
            .id("browser-url")
            .test_support()
            .flex_1()
            .min_w_0()
            .h(px(28.))
            .px(px(8.))
            .gap(px(6.))
            .rounded(px(fluent::control(radius::CONTROL)))
            .text_size(px(text::BODY))
            .border_1();
        if self.editing {
            return pill
                .relative()
                // The ring every field has.
                .focus_ring_style(window, cx)
                .child(Icon::new(Lucide::Search).xsmall().text_color(muted))
                .child(
                    // The field's own side is taken back, so the words stay where they were.
                    div()
                        .flex_1()
                        .min_w_0()
                        .ml(px(-8.))
                        .child(Input::new(&self.address).small().appearance(false)),
                )
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        this.editing = false;
                        window.blur(cx);
                        cx.notify();
                    }
                }))
                .into_any_element();
        }
        let address = tab.map(Self::bar_address).unwrap_or_default();
        let content: AnyElement = if address.is_empty() {
            // Cut with an ellipsis in a narrow panel, not mid-letter.
            h_flex()
                .min_w_0()
                .gap(px(6.))
                .child(Icon::new(Lucide::Search).xsmall().text_color(muted))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(muted)
                        .child(t!("browser-address-hint")),
                )
                .into_any_element()
        } else {
            // Of the page on show.
            let secure = address.starts_with("https://")
                && tab.is_some_and(|t| {
                    !cfg!(target_os = "linux") || same_origin(&address, &Self::shown_address(t))
                });
            let failed = tab.is_some_and(|t| t.page.failed.is_some());
            let (host, rest) = host_and_path(&address);
            h_flex()
                .w_full()
                .min_w_0()
                .gap(px(6.))
                .child(
                    Icon::new(if failed {
                        Lucide::CircleAlert
                    } else if secure {
                        Lucide::Lock
                    } else {
                        Lucide::Globe
                    })
                    .xsmall()
                    .text_color(if failed {
                        crate::palette::red(cx)
                    } else {
                        muted
                    }),
                )
                .child(
                    // The host first: the path has what the host leaves, and goes (to a second
                    // line, out of sight) where that has no room for its "…". A host longer than
                    // the field loses its start, never its end, which says whose site it is.
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .flex_wrap()
                        .h(to_rems(20.))
                        .line_height(to_rems(20.))
                        .overflow_hidden()
                        .child(
                            div()
                                .min_w_0()
                                .max_w_full()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis_start()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child(host),
                        )
                        .when(!rest.is_empty(), |el| {
                            el.child(
                                div()
                                    .flex_1()
                                    .min_w(to_rems(16.))
                                    .truncate()
                                    .text_color(muted)
                                    .child(rest),
                            )
                        }),
                )
                .into_any_element()
        };
        pill.bg(edge.rest.fill)
            .border_color(edge.rest.edge)
            .cursor_text()
            .hover(move |s| s.bg(edge.hover.fill).border_color(edge.hover.edge))
            .child(div().flex_1().min_w_0().overflow_hidden().child(content))
            .when((zoom - 1.0).abs() > 0.001, |el| {
                el.child(
                    div()
                        .id("browser-zoom-chip")
                        .flex_none()
                        .h_full()
                        .flex()
                        .items_center()
                        .text_size(to_rems(text::META))
                        .text_color(muted)
                        .cursor_pointer()
                        .hover(|s| s.text_color(theme.foreground))
                        .child(format!("{:.0}%", zoom * 100.))
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.set_zoom(1.0, cx);
                        })),
                )
            })
            .on_click(cx.listener(|this, _, window, cx| this.start_editing(window, cx)))
            .into_any_element()
    }
}

/// What a download that ended says (to `path`, when known), and the toast's button: the file
/// shown in Finder (or File Explorer) once it's there.
pub fn downloaded(path: Option<PathBuf>, ok: bool) -> (String, Option<UndoAction>) {
    match path {
        Some(path) if ok => (
            t!(
                "browser-downloaded",
                name = asks::file_name(&path),
                folder = folder_name(&path)
            ),
            Some(UndoAction::RevealFile(path)),
        ),
        None if ok => (t!("browser-downloaded-unnamed"), None),
        Some(path) => (
            t!("browser-download-failed", name = asks::file_name(&path)),
            None,
        ),
        None => (t!("browser-download-failed-unnamed"), None),
    }
}

/// What the start page's "go" does with an address.
#[derive(Debug, PartialEq)]
enum StartGo {
    File,
    App,
    Page,
}

/// Only the address bar's own Enter opens an app unasked; the start page's box may be typed in
/// by an agent, so a file or an app's address there is asked about.
fn start_page_go(url: &str) -> StartGo {
    if file_gate::is_file(url) {
        StartGo::File
    } else if asks::link_kind(url) == asks::LinkKind::App {
        StartGo::App
    } else {
        StartGo::Page
    }
}

/// The folder `path` is in, by name (Downloads).
fn folder_name(path: &std::path::Path) -> String {
    path.parent()
        .and_then(|d| d.file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| t!("browser-downloads-folder"))
}

/// The shots harness's `browser` command (see `shots.rs`): the tool driven without a pointer,
/// and where its native view sits, for checking it against the panel at any scale.
#[cfg(feature = "shots")]
impl BrowserPanel {
    pub fn shots(&mut self, cmd: &str, arg: &str, cx: &mut Context<Self>) -> anyhow::Result<()> {
        match cmd {
            "go" => {
                // As the address bar's Enter does.
                self.editing = false;
                self.navigate(normalize(arg), cx)
            }
            "back" => self.with_active(cx, native::go_back),
            "forward" => self.with_active(cx, native::go_forward),
            "reload" => self.reload_or_stop(cx),
            // A click of the user's own at (x, y) of the page in front (CSS px from its top left),
            // as the system delivers one: the element picker takes only such clicks.
            "click-page" => {
                let mut xy = (arg.split_whitespace().filter_map(|n| n.parse::<f64>().ok()))
                    .filter(|n| n.is_finite());
                let (Some(x), Some(y)) = (xy.next(), xy.next()) else {
                    anyhow::bail!("browser click-page <x> <y>: the point in the page, in CSS px");
                };
                let mut clicked = Err("no page is in front".to_string());
                self.with_active(cx, |wv| clicked = crate::artifact::click_web_view(wv, x, y));
                clicked.map_err(|e| anyhow::anyhow!(e))?;
            }
            // Real keys, one after another (the Mac's: `shots.rs`).
            #[cfg(target_os = "linux")]
            "press" => {
                let mut pressed = Err("no page is in front".to_string());
                self.with_active(cx, |wv| {
                    pressed = arg
                        .split_whitespace()
                        .try_for_each(|keys| crate::artifact::press_in_web_view(wv, keys));
                });
                pressed.map_err(|e| anyhow::anyhow!(e))?;
            }
            // The page in front has the focus (`document.hasFocus()`), as when the user works in
            // Trek, without Trek coming to the front (a Mac).
            #[cfg(target_os = "macos")]
            "hold-focus" => self.with_active(cx, |wv| {
                use wry::WebViewExtMacOS as _;
                let _ = wv.focus();
                if let Some(window) = wv.webview().window() {
                    hold_key(&window);
                }
            }),
            // The page takes the keys, as a click in it does; `unfocus` gives them back to Trek.
            "focus" => self.with_active(cx, |wv| {
                let _ = wv.focus();
            }),
            "unfocus" => self.with_active(cx, |wv| {
                let _ = wv.focus_parent();
            }),
            // The bar's answer to what the page in front asks: `yes`, `no`, or `text <words>`
            // (a `prompt`'s answer).
            // `clear`: every tab's asks answered as their Cancel / Don't allow does, and none is
            // no failure (a check that leaves the bar as it found it).
            "ask" if arg == "clear" => {
                while !self.asks.is_empty() {
                    self.answer_ask(0, Reply::No, cx);
                }
            }
            "ask" => {
                if !self.asks.iter().any(|a| a.tab == self.active) {
                    anyhow::bail!("browser ask: the page in front asks nothing");
                }
                let reply = match arg.split_once(' ') {
                    Some(("text", text)) => Reply::Text(text.to_string()),
                    _ if arg == "no" => Reply::No,
                    _ => Reply::Yes,
                };
                self.answer_front_ask(reply, cx);
            }
            // Trek's passkeys (macOS). `passkey yes [n]|no`: the bar's answer to the page in
            // front (`n`: which account, from 0). `passkey-uv allow|deny`: what the stand-in for
            // Touch ID says from now on. `passkey-delete <site>`: delete the passkeys kept for
            // a site, as Settings does.
            // `passkey offer`: the toolbar's key, which opens an offered passkey on the bar.
            #[cfg(target_os = "macos")]
            "passkey" if arg == "offer" => {
                if self.passkey_offer().is_none() {
                    anyhow::bail!("browser passkey offer: the toolbar offers no passkey");
                }
                self.passkey_open_offer(cx)
            }
            #[cfg(target_os = "macos")]
            "passkey" => {
                let (id, _) = self.passkey_front().ok_or_else(|| {
                    anyhow::anyhow!("browser passkey: no passkey request on the bar")
                })?;
                match arg.split_once(' ').unwrap_or((arg, "")) {
                    ("no", _) => self.passkey_no(id, cx),
                    ("yes", n) => self.passkey_yes(id, n.trim().parse().unwrap_or(0), cx),
                    _ => anyhow::bail!("browser passkey yes [n]|no"),
                }
            }
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            "passkey-uv" => trek_passkeys::set_stand_in(arg != "deny"),
            // Saved passwords: `password offer` presses the toolbar's key, `password yes
            // [n]|no` answers the bar (`n`: which account, from 0).
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            "password" => self.password_shots(arg, cx)?,
            // `passwords-add <origin> <user name> <password>`: keep a password as a save in the
            // Browser does, without the page and the bar (a check's seed).
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            "passwords-add" => {
                let mut parts = arg.splitn(3, ' ');
                let (Some(origin), Some(username), Some(password)) =
                    (parts.next(), parts.next(), parts.next())
                else {
                    anyhow::bail!("browser passwords-add <origin> <user name> <password>");
                };
                trek_core::keychain::stays(trek_core::keychain::Stays::Driver, || {
                    trek_passkeys::vault::Vault::default().save(
                        origin,
                        username,
                        password,
                        trek_passkeys::now(),
                    )
                })
                .map_err(|e| anyhow::anyhow!("browser passwords-add: {e}"))?;
                crate::settings_view::passwords::list_changed();
            }
            // `passwords-clear`: forget every saved password (a check's clean start).
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            "passwords-clear" => {
                trek_core::keychain::stays(trek_core::keychain::Stays::Driver, || {
                    trek_passkeys::vault::Vault::default().destroy()
                });
                crate::settings_view::passwords::list_changed();
                for t in self.passwords.tabs.values_mut() {
                    t.forget_offers();
                }
            }
            // `port-budget <n>|off`: how many large scripts and style sheets a view may hold
            // before its loads are stopped (`webkit::content_ports`), so a check can reach it.
            #[cfg(target_os = "macos")]
            "port-budget" => webkit::PORT_BUDGET_FOR_CHECKS.store(
                arg.trim().parse().unwrap_or(0),
                std::sync::atomic::Ordering::Relaxed,
            ),
            // `passkeys on|off`: the setting, for tabs opened from now on.
            #[cfg(target_os = "macos")]
            "passkeys" => {
                set_passkeys(arg != "off");
                self.workspace.update(cx, |ws, cx| {
                    ws.settings.browser.passkeys_off = arg == "off";
                    ws.save_settings(cx);
                })
            }
            #[cfg(target_os = "macos")]
            "passkey-delete" => {
                let store = trek_passkeys::Store::default();
                for p in store.for_site(arg.trim()).map_err(anyhow::Error::msg)? {
                    trek_core::keychain::stays(trek_core::keychain::Stays::Driver, || {
                        trek_passkeys::delete(&store, &p.id)
                    })
                    .map_err(anyhow::Error::msg)?;
                }
            }
            // Bring tab `<id>` to the front.
            "tab" => {
                let id: u64 = arg.trim().parse()?;
                if !self.tabs.iter().any(|t| t.id == id) {
                    anyhow::bail!("browser tab: no tab {id}");
                }
                self.activate(id, cx);
            }
            // The ad blocker, without its file picker: import a folder (or archive), turn it on
            // or off, let the site in front through or not (macOS).
            "adblock-import" => browser_adblock::import(&self.workspace.clone(), arg.into(), cx),
            "adblock" => browser_adblock::set_enabled(&self.workspace.clone(), arg == "on", cx),
            "adblock-allow" => {
                let site = self.site_in_front();
                let site =
                    site.ok_or_else(|| anyhow::anyhow!("adblock-allow: no site in front"))?;
                self.toggle_allow_site(site, cx);
            }
            // Trek's own blocker: on or off, its lists fetched again now, and an element on the
            // page in front blocked as the picker would (`blocker-hide <selector>`).
            "blocker" => self.set_blocker(arg == "on", cx),
            "blocker-refresh" => {
                let mine = self.workspace.read(cx).settings.browser.clone();
                let on = self.blocker_on(cx);
                self.adblock.update(cx, |a, cx| {
                    a.run_blocker(on, mine.ad_allow, mine.my_filters, true, cx)
                });
            }
            "blocker-hide" => {
                let (tab, site) = self
                    .active_tab()
                    .and_then(|t| Some((t.id, browser_adblock::site_of(&t.page.url)?)))
                    .ok_or_else(|| anyhow::anyhow!("blocker-hide: no site in front"))?;
                anyhow::ensure!(!arg.is_empty(), "blocker-hide needs a selector");
                self.block_selector(tab, &site, arg, cx);
            }
            _ => anyhow::bail!(
                "browser: unknown command {cmd:?} (go <address>|back|forward|reload|focus|unfocus|press <keys>|eval <js>|state|snap <name>|ask yes|no|text <words>|passkey yes [n]|no|offer|passkey-uv allow|deny|passkey-delete <site>|password offer|yes [n]|no|port-budget <n>|off|passkeys on|off|tab <id>|adblock-import <path>|adblock on|off|adblock-allow|blocker on|off|blocker-refresh|blocker-hide <selector>|ext-page|ext-install <folder, file or id>|ext-list|ext-on|ext-off|ext-remove <id or name>|ext-allow|ext-deny|ext-options <id or name>|ext-popup <js>)"
            ),
        }
        Ok(())
    }

    /// The window the active page is in, for `press` (which runs outside any update: the key
    /// goes through AppKit, back into GPUI).
    #[cfg(target_os = "macos")]
    pub fn shots_key_window(
        &self,
        cx: &App,
    ) -> Option<objc2::rc::Retained<objc2_app_kit::NSWindow>> {
        use wry::WebViewExtMacOS as _;
        self.active_tab().map(|t| t.view.read(cx).raw().ns_window())
    }

    /// What the harness does that needs the window: `new-tab <url>` opens a tab as the strip's +
    /// and the address bar do; `tab-at <n>` brings the n-th tab of the strip (from 0, kept tabs
    /// waiting included) to the front as a click on it does; `only` closes every tab but the one
    /// in front, as their close buttons do.
    pub fn shots_in_window(
        &mut self,
        cmd: &str,
        arg: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        match cmd {
            "new-tab" => {
                self.new_tab(&normalize(arg), window, cx);
            }
            "tab-at" => {
                let n: usize = arg.trim().parse()?;
                let id = *self
                    .strip_ids()
                    .get(n)
                    .ok_or_else(|| anyhow::anyhow!("browser tab-at: no tab {n}"))?;
                self.show_tab(id, window, cx);
            }
            "only" => {
                for id in self.strip_ids() {
                    if id != self.active {
                        self.close_tab(id, window, cx);
                    }
                }
            }
            // `sweep [pressure]`: look for idle tabs as if the idle window had passed for every
            // tab, or as the system's memory pressure does (`suspend`), without waiting.
            "sweep" => {
                let pressure = arg.trim() == "pressure";
                let now = if pressure {
                    Instant::now()
                } else {
                    Instant::now() + suspend::IDLE
                };
                self.sweep(now, pressure, cx);
            }
            // `pressure`: the system's report, through the same path (`memory_pressure`).
            "pressure" => crate::memory_pressure::report(),
            // `keep-awake <n> on|off`: the n-th tab of the strip's menu item.
            "keep-awake" => {
                let (n, on) = arg.trim().split_once(' ').unwrap_or((arg.trim(), "on"));
                let n: usize = n.parse()?;
                let id = *self
                    .strip_ids()
                    .get(n)
                    .ok_or_else(|| anyhow::anyhow!("browser keep-awake: no tab {n}"))?;
                self.set_keep_awake(id, on != "off", cx);
            }
            // `tab-menu <n>`: the n-th tab's menu, as a right-click opens it.
            "tab-menu" => {
                let n: usize = arg.trim().parse()?;
                let id = *self
                    .strip_ids()
                    .get(n)
                    .ok_or_else(|| anyhow::anyhow!("browser tab-menu: no tab {n}"))?;
                let at = self.area.get().origin + point(px(40.), px(-8.));
                self.tab_menu = Some((id, at));
                self.sync_views(cx);
            }
            _ => anyhow::bail!("browser: {cmd}?"),
        }
        Ok(())
    }

    /// The active tab's view (the extensions driver's: WebView2's calls go through one).
    pub fn shots_view(&self) -> Option<Entity<WebView>> {
        self.active_tab().map(|t| t.view.clone())
    }

    /// Every tab's page's answer to the JavaScript expression `js`, as JSON, with the tab's id
    /// and address: what an agent switching to that tab could read there.
    pub fn shots_eval_all(
        &self,
        js: &str,
        cx: &App,
    ) -> Vec<(u64, String, async_channel::Receiver<String>)> {
        self.tabs
            .iter()
            .map(|tab| {
                let (tx, rx) = async_channel::bounded(1);
                let _ = tab
                    .view
                    .read(cx)
                    .raw()
                    .evaluate_script_with_callback(js, move |result| {
                        let _ = tx.try_send(result);
                    });
                (tab.id, tab.page.url.clone(), rx)
            })
            .collect()
    }

    /// The active page's answer to the JavaScript expression `js`, as JSON.
    pub fn shots_eval(&self, js: &str, cx: &App) -> Option<async_channel::Receiver<String>> {
        let tab = self.active_tab()?;
        let (tx, rx) = async_channel::bounded(1);
        let _ = tab
            .view
            .read(cx)
            .raw()
            .evaluate_script_with_callback(js, move |result| {
                let _ = tx.try_send(result);
            });
        Some(rx)
    }

    /// The active page, the panel's area for the view (logical px), the native view's rectangle
    /// (device px, from the OS), the window's scale, and which window has the keys.
    pub fn shots_state(&self, window: &Window, cx: &App) -> serde_json::Value {
        let scale = window.scale_factor() as f64;
        let tab = self.active_tab();
        let view = tab.map(|t| t.view.read(cx));
        let area = tab.map(|t| {
            let b = t.frame.get();
            serde_json::json!([
                f32::from(b.origin.x),
                f32::from(b.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height)
            ])
        });
        let native = view.and_then(|v| v.raw().bounds().ok()).map(|r| {
            let (p, s) = (
                r.position.to_physical::<i32>(scale),
                r.size.to_physical::<i32>(scale),
            );
            serde_json::json!([p.x, p.y, s.width, s.height])
        });
        serde_json::json!({
            "tabs": self.tabs.len(),
            "unavailable": self.unavailable,
            "url": tab.map(|t| t.page.url.clone()),
            "label": tab.map(|t| t.page.label().to_string()),
            "failed": tab.and_then(|t| t.page.failed.clone()),
            // What Trek's error page says went wrong (its address carries it).
            "why": tab.and_then(|t| error_page_why(&t.page.url)),
            "crashed": tab.map(|t| t.crashed.is_some()),
            "loading": tab.map(|t| t.page.loading),
            "can_back": tab.map(|t| t.page.can_back),
            "can_forward": tab.map(|t| t.page.can_forward),
            "ready": tab.map(|t| t.page.ready),
            "favicon": tab.map(|t| t.page.favicon.is_some()),
            "panel_visible": self.visible,
            "view_shown": view.map(|v| v.visible()),
            "scale": scale,
            "area": area,
            "native": native,
            "focus": shots_focus(window),
            "active": self.active,
            // Every tab, with the one whose page opened it (a popup) and the sheet size it asked for.
            "all_tabs": self.tabs.iter().map(|t| {
                #[allow(unused_mut)]
                let mut v = serde_json::json!({
                    "id": t.id,
                    "url": t.page.url,
                    "label": t.page.label().to_string(),
                    // The site its header names, when it's a sheet.
                    "site": host_of(&t.page.url).unwrap_or_default(),
                    "opener": t.opener,
                    // The address its view holds itself, whatever the panel heard of it.
                    "view_url": native::address(t.view.read(cx).raw()).map(from_view),
                    "sheet": t.sheet.map(|(w, h)| [w, h]),
                    "keep_awake": t.keep_awake,
                    // WebView2 suspended its page (Windows: the view stays).
                    "asleep": Self::asleep(t),
                    "idle_secs": t.seen.elapsed().as_secs(),
                    // Why it keeps its page, as far as the panel knows (`suspend::Hold`).
                    "hold": self.hold(t, cx).map(|h| format!("{h:?}")),
                });
                // What its view's content controller sends each new web process of its pages.
                #[cfg(target_os = "macos")]
                {
                    v["content"] = webkit::content_report(t.view.read(cx).raw());
                }
                v
            }).collect::<Vec<_>>(),
            // Tabs kept from the last launch not shown yet, and the strip's order of every tab.
            "waiting": self.waiting.iter().map(|w| serde_json::json!({
                "id": w.id,
                "url": w.kept.url,
                "title": w.kept.title,
                "history": w.kept.history.is_some(),
                "waking": w.waking,
                // Suspended for being idle (not kept from the last launch), with a picture.
                "suspended": w.suspended,
                "snapshot": w.snapshot.as_ref().map(|j| j.len()),
                "favicon": w.favicon.is_some(),
                "keep_awake": w.kept.keep_awake,
            })).collect::<Vec<_>>(),
            // A waking tab's picture on show in the page's place, until its page paints.
            "snapshot_shown": self.snapshot_shown.as_ref().map(|(id, _)| *id),
            "suspending": self.suspending.iter().copied().collect::<Vec<_>>(),
            "suspend_on": self.suspends(cx),
            // The strip's menu, for which tab (right-click).
            "tab_menu": self.tab_menu.map(|(id, _)| id),
            "strip": self.strip_ids(),
            // Keeping the tabs between launches: this Browser does, and the switch is on.
            "keeper": self.keeper,
            "keeping": keeps_tabs(self.workspace.read(cx)),
            "shown": self.shown,
            // Extensions' requests for more, by their numbers (`browser-extension-allow#<n>`).
            "extension_asks": browser_extensions::prompt_ids(),
            // What pages wait on the user for; the front tab's first is on the bar.
            "asks": self.asks.iter().map(|a| serde_json::json!({
                "tab": a.tab,
                "site": a.site,
                "headline": a.headline(),
                "message": a.message(),
                "buttons": a.buttons(),
                "blocks_page": a.blocks_page(),
            })).collect::<Vec<_>>(),
            // Passkey requests waiting on the user, and the passkeys Trek keeps (macOS).
            "passkeys": self.shots_passkeys(),
            // What pages said about their sign-in fields, the password bar, how many are kept
            // (never a password; macOS).
            "passwords": self.shots_passwords(),
            // Trek's own ad blocker: where it stands, and what the page in front got.
            "blocker": self.shots_blocker(cx),
            // The element picker: on, and what it last answered Trek from the page in front.
            "picking": self.picking,
            "pick_heard": self.pick_heard,
        })
    }

    fn shots_blocker(&self, cx: &App) -> serde_json::Value {
        let b = &self.adblock.read(cx).blocker;
        serde_json::json!({
            "on": self.blocker_on(cx),
            "ready": browser_adblock::page::ready(),
            "busy": b.busy,
            "error": b.error,
            "release": b.release,
            "scriptlets": b.scriptlets,
            "failed": b.failed,
            "stats": b.stats.as_ref().map(|s| serde_json::json!({
                "lists": s.lists, "network": s.network, "converted": s.converted,
                "rules": s.rules, "webkit_lists": s.webkit_lists, "rules_ms": s.took.as_millis(),
                "engine_ms": s.engine_took.as_millis(), "webkit_ms": s.webkit_took.as_millis(),
                "webkit_compiled": s.compiled,
            })),
            "page": self.active_tab().and_then(|t| browser_adblock::page::last(t.id)),
            "my_filters": self.workspace.read(cx).settings.browser.my_filters,
        })
    }

    fn shots_passwords(&self) -> serde_json::Value {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            self.passwords_state()
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        serde_json::Value::Null
    }

    fn shots_passkeys(&self) -> serde_json::Value {
        #[cfg(target_os = "macos")]
        {
            self.passkeys_state()
        }
        #[cfg(not(target_os = "macos"))]
        serde_json::Value::Null
    }

    /// The page as WebKit draws it (TIFF), whether or not the window is on screen.
    #[cfg(target_os = "macos")]
    pub fn shots_capture(
        &self,
        cx: &App,
    ) -> Option<async_channel::Receiver<Result<Vec<u8>, String>>> {
        self.active_tab()
            .map(|t| native::snapshot(t.view.read(cx).raw()))
    }

    /// End the active tab's page process, as a crash would (`browser crash`): how many ended.
    #[cfg(any(windows, target_os = "macos"))]
    pub fn shots_crash(&self, cx: &App) -> Result<usize, String> {
        let tab = self.active_tab().ok_or("no page")?;
        native::end_page_process(tab.view.read(cx).raw())
    }

    /// Linux: `browser crash` through WebKitGTK's own way to end a page's process.
    #[cfg(all(feature = "shots", target_os = "linux"))]
    pub fn shots_crash(&self, cx: &App) -> Result<usize, String> {
        let tab = self.active_tab().ok_or("no page")?;
        webkitgtk::end_page_process(tab.view.read(cx).raw())
    }

    /// The page as `screenshot` would capture it.
    #[cfg(any(windows, target_os = "linux"))]
    pub fn shots_capture(
        &self,
        cx: &App,
    ) -> Option<async_channel::Receiver<Result<Vec<u8>, String>>> {
        self.active_tab()
            .map(|t| native::capture_png(t.view.read(cx).raw()))
    }
}

/// Which window of this thread has the keys: Trek's own (`trek`), one inside it (the web view),
/// or none.
#[cfg(all(feature = "shots", windows))]
fn shots_focus(window: &Window) -> String {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GUITHREADINFO, GetClassNameW, GetGUIThreadInfo,
    };
    let main = match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    };
    unsafe {
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..std::mem::zeroed()
        };
        GetGUIThreadInfo(
            windows_sys::Win32::System::Threading::GetCurrentThreadId(),
            &mut info,
        );
        if info.hwndFocus.is_null() {
            return "none".into();
        }
        if info.hwndFocus as isize == main {
            return "trek".into();
        }
        let mut class = [0u16; 128];
        let n = GetClassNameW(info.hwndFocus, class.as_mut_ptr(), class.len() as i32);
        format!(
            "child:{}",
            String::from_utf16_lossy(&class[..n.max(0) as usize])
        )
    }
}

#[cfg(all(feature = "shots", not(windows)))]
fn shots_focus(_: &Window) -> String {
    "unknown".into()
}

/// Bring Trek to the front with `window` as its key window, for `press`; `false` when it already
/// was. AppKit does it on the next turn of the run loop.
#[cfg(all(feature = "shots", target_os = "macos"))]
pub fn activate(window: &objc2_app_kit::NSWindow) -> bool {
    let Some(mtm) = objc2::MainThreadMarker::new() else {
        return false;
    };
    let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
    if app.isActive() && window.isKeyWindow() {
        return false;
    }
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
    window.makeKeyAndOrderFront(None);
    true
}

/// Have `window` answer that it's the key window from now on, and WebKit hear it: a page asks
/// `document.hasFocus()` (Bitwarden, before it shows its list under a field), and a Trek under
/// test stays behind the app the user works in.
#[cfg(all(feature = "shots", target_os = "macos"))]
fn hold_key(window: &objc2_app_kit::NSWindow) {
    use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
    unsafe extern "C-unwind" fn yes(_: *mut AnyObject, _: Sel) -> Bool {
        Bool::YES
    }
    let class: *const AnyClass = window.class();
    // SAFETY: `isKeyWindow` takes nothing and answers a BOOL, as `yes` does; the class is GPUI's
    // own window's, of the harness's Trek only. Main thread.
    unsafe {
        let imp: Imp =
            std::mem::transmute(yes as unsafe extern "C-unwind" fn(*mut AnyObject, Sel) -> Bool);
        objc2::ffi::class_replaceMethod(
            class.cast_mut(),
            objc2::sel!(isKeyWindow),
            imp,
            c"B@:".as_ptr(),
        );
        objc2_foundation::NSNotificationCenter::defaultCenter().postNotificationName_object(
            objc2_app_kit::NSWindowDidBecomeKeyNotification,
            Some(window),
        );
    }
}

/// Press `keys` (`cmd-v`, `cmd-alt-shift-v`…) in `window` as the keyboard would: a key-down event
/// through `NSApp sendEvent:`, so it takes the path a real key does (key equivalents, the menu,
/// the first responder). For the shots harness, outside any GPUI update.
#[cfg(all(feature = "shots", target_os = "macos"))]
pub fn press(window: &objc2_app_kit::NSWindow, keys: &str) -> anyhow::Result<()> {
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2_foundation::{NSPoint, NSString};
    let mut flags: usize = 0;
    let mut key = "";
    for part in keys.split('-') {
        match part {
            "cmd" => flags |= 1 << 20,
            "shift" => flags |= 1 << 17,
            "alt" => flags |= 1 << 19,
            "ctrl" => flags |= 1 << 18,
            k => key = k,
        }
    }
    // Virtual key codes (ANSI layout) of the keys the harness presses.
    let code: u16 = match key {
        "a" => 0,
        "f" => 3,
        "z" => 6,
        "x" => 7,
        "c" => 8,
        "v" => 9,
        "k" => 40,
        _ => anyhow::bail!("press: no key code for {key:?}"),
    };
    let chars = NSString::from_str(&if flags & (1 << 17) != 0 {
        key.to_uppercase()
    } else {
        key.to_string()
    });
    let class = AnyClass::get(c"NSEvent").ok_or_else(|| anyhow::anyhow!("press: no NSEvent"))?;
    let context: *mut AnyObject = std::ptr::null_mut();
    // A key event's time: seconds since the Mac started, as the keyboard's are.
    let timestamp = objc2_foundation::NSProcessInfo::processInfo().systemUptime();
    // SAFETY: NSEvent's documented constructor, with arguments of its types (10: key down).
    let event: Option<Retained<AnyObject>> = unsafe {
        msg_send![class, keyEventWithType: 10usize, location: NSPoint::new(0., 0.),
            modifierFlags: flags, timestamp: timestamp, windowNumber: window.windowNumber(),
            context: context, characters: &*chars, charactersIgnoringModifiers: &*chars,
            isARepeat: Bool::NO, keyCode: code]
    };
    let event = event.ok_or_else(|| anyhow::anyhow!("press: no event for {keys:?}"))?;
    let mtm = objc2::MainThreadMarker::new()
        .ok_or_else(|| anyhow::anyhow!("press: not on the main thread"))?;
    window.makeKeyWindow();
    let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
    // An app in the background has no key window, and AppKit sends a key equivalent to the key
    // window: a key pressed in the background takes another path than a real one. So Trek comes
    // to the front for it (the harness waits for that: `activate`).
    anyhow::ensure!(
        app.isActive() && app.keyWindow().is_some(),
        "press: Trek isn't the active app"
    );
    // SAFETY: a key event, sent on the main thread.
    let _: () = unsafe { msg_send![&app, sendEvent: &*event] };
    Ok(())
}

/// What the agent sees when an element is picked.
/// The composer's text for an element the user picked on `url` (the tab's own address: a `url` in
/// `msg` is ignored).
fn describe_pick(url: &str, msg: &serde_json::Value) -> String {
    let get = |k: &str| msg.get(k).and_then(|v| v.as_str()).unwrap_or_default();
    let mut out = format!("Element `{}` on {url}\n", get("selector"));
    let text = get("text");
    if !text.is_empty() {
        out.push_str(&format!("Text: \"{text}\"\n"));
    }
    out.push_str(&format!("```html\n{}\n```\n", get("html")));
    out
}

/// The toolbar's buttons: 28 px, one size with the tabs and the address field.
fn tool_button(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    tooltip: impl Into<SharedString>,
) -> gpui_kit::component::button::Button {
    ui::icon_button(id, icon, tooltip).w(px(28.)).h(px(28.))
}

fn scheme_icon(scheme: trek_core::settings::PageScheme) -> Lucide {
    match scheme {
        trek_core::settings::PageScheme::Auto => Lucide::SunMoon,
        trek_core::settings::PageScheme::Light => Lucide::Sun,
        trek_core::settings::PageScheme::Dark => Lucide::Moon,
    }
}

fn scheme_tooltip(scheme: trek_core::settings::PageScheme) -> String {
    match scheme {
        trek_core::settings::PageScheme::Auto => t!("browser-scheme-auto-tip"),
        trek_core::settings::PageScheme::Light => t!("browser-scheme-light-tip"),
        trek_core::settings::PageScheme::Dark => t!("browser-scheme-dark-tip"),
    }
}

/// The line under the toolbar while a page loads, filled as far as the load has got (0-1).
pub fn progress_line(progress: f64, ember: Hsla) -> impl IntoElement {
    let p = progress.clamp(0.08, 1.) as f32;
    div()
        .id("browser-loading")
        .absolute()
        .left_0()
        .bottom(px(-1.))
        .w_full()
        .h(px(2.))
        .child(
            div()
                .id("browser-loading-bar")
                .h_full()
                .w(relative(p))
                .rounded_full()
                .bg(ember),
        )
}

/// The line under the toolbar while a page loads: a bar sliding along it, or, with `still` (reduced
/// motion), the whole line, dimmer. Sliding is what says "loading"; a sliding bar held at its
/// start would be off the line altogether.
pub fn loading_line(still: bool, ember: Hsla) -> impl IntoElement {
    let bar = div()
        .id("browser-loading-bar")
        .test_support()
        .absolute()
        .top_0()
        .h_full()
        .rounded_full()
        .bg(ember);
    let bar = if still {
        bar.left_0().w_full().opacity(0.45).into_any_element()
    } else {
        bar.w(relative(0.32))
            .with_animation(
                "browser-loading",
                crate::motion::looping(Duration::from_millis(1100)),
                |el, t| el.left(relative(-0.32 + 1.32 * t)),
            )
            .into_any_element()
    };
    div()
        .id("browser-loading")
        .test_support()
        .absolute()
        .left_0()
        .bottom(px(-1.))
        .w_full()
        .h(px(2.))
        .overflow_hidden()
        .child(bar)
}

/// What `rx` hands over within `within`, else `None`.
async fn recv_within<T: Send + 'static>(
    exec: &BackgroundExecutor,
    rx: async_channel::Receiver<T>,
    within: Duration,
) -> Option<T> {
    let (tx, out) = async_channel::bounded::<Option<T>>(1);
    let late = tx.clone();
    exec.spawn(async move {
        if let Ok(v) = rx.recv().await {
            let _ = tx.try_send(Some(v));
        }
    })
    .detach();
    let timer = exec.timer(within);
    exec.spawn(async move {
        timer.await;
        let _ = late.try_send(None);
    })
    .detach();
    out.recv().await.ok().flatten()
}

/// Suspending idle tabs (`suspend`): which go, their pictures, and waking them.
impl BrowserPanel {
    /// Look for tabs gone idle every `suspend::SWEEP_EVERY`.
    fn idle_sweeps(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(suspend::SWEEP_EVERY).await;
                if this
                    .update(cx, |this, cx| this.sweep(Instant::now(), false, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
    }

    /// All but the last few background tabs go each time the system says memory is short.
    fn pressure_sweeps(cx: &mut Context<Self>) -> Task<()> {
        let heard = crate::memory_pressure::subscribe();
        cx.spawn(async move |this, cx| {
            while heard.recv().await.is_ok() {
                if this
                    .update(cx, |this, cx| this.sweep(Instant::now(), true, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
    }

    /// Whether tabs are suspended at all (Settings › Tools › Browser).
    fn suspends(&self, cx: &App) -> bool {
        !self.workspace.read(cx).settings.browser.suspend_tabs_off
    }

    /// Suspend the tabs `suspend::choose` picks as of `now` (`pressure`: the system is short of
    /// memory). Nothing while the switch is off or an agent drives the Browser.
    fn sweep(&mut self, now: Instant, pressure: bool, cx: &mut Context<Self>) {
        if !self.suspends(cx) || self.agent.acting() {
            return;
        }
        self.mark_seen();
        let tabs: Vec<suspend::TabNow> = self
            .tabs
            .iter()
            .filter(|t| !self.suspending.contains(&t.id) && !Self::asleep(t))
            .map(|t| suspend::TabNow {
                id: t.id,
                seen: t.seen,
                hold: self.hold(t, cx),
            })
            .collect();
        for id in suspend::choose(&tabs, now, pressure) {
            if !self.suspend_queue.contains(&id) {
                self.suspend_queue.push_back(id);
            }
        }
        self.next_suspensions(cx);
    }

    /// Start suspending the tabs waiting their turn, `suspend::AT_ONCE` at a time.
    fn next_suspensions(&mut self, cx: &mut Context<Self>) {
        while self.suspending.len() < suspend::AT_ONCE
            && let Some(id) = self.suspend_queue.pop_front()
        {
            self.begin_suspend(id, cx);
        }
    }

    /// Whether WebView2 already suspended tab `t`'s page (Windows; elsewhere a suspended tab
    /// has no view, and isn't in `tabs`).
    fn asleep(t: &Tab) -> bool {
        #[cfg(windows)]
        {
            t.suspended
        }
        #[cfg(not(windows))]
        {
            let _ = t;
            false
        }
    }

    /// Why tab `t` keeps its page, as far as the panel knows (the page itself is asked last:
    /// `suspend::PROBE_JS`).
    fn hold(&self, t: &Tab, cx: &App) -> Option<suspend::Hold> {
        use suspend::Hold;
        let id = t.id;
        let asking = self.asks.iter().any(|a| a.tab == id);
        #[cfg(target_os = "macos")]
        let asking = asking || self.passkey_waits(id);
        let popup = t.sheet.is_some()
            || t.opener
                .is_some_and(|o| self.tabs.iter().any(|x| x.id == o))
            || self.tabs.iter().any(|x| x.opener == Some(id));
        Some(if id == self.active {
            Hold::Front
        } else if t.keep_awake {
            Hold::KeepAwake
        } else if self.agent.acting() || self.agent_unseen.contains(&id) {
            Hold::Agent
        } else if self.downloads.values().flatten().any(|(_, tab)| *tab == id) {
            Hold::Download
        } else if asking {
            Hold::Asking
        } else if popup {
            Hold::Popup
        } else if !browser_tabs::keepable(&t.page.address()) {
            Hold::NotKept
        } else if native::plays_media(t.view.read(cx).raw()) {
            Hold::Media
        } else {
            return None;
        })
    }

    /// Ask tab `id`'s page whether it can go, take its picture (not on Windows), then suspend it
    /// (`finish_suspend`), unless it came to the front or got a hold meanwhile.
    fn begin_suspend(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter().find(|t| t.id == id) else {
            return;
        };
        let (tx, answer) = async_channel::bounded::<String>(1);
        let asked =
            tab.view
                .read(cx)
                .raw()
                .evaluate_script_with_callback(suspend::PROBE_JS, move |raw| {
                    let _ = tx.try_send(raw);
                });
        if asked.is_err() {
            return;
        }
        self.suspending.insert(id);
        let points = f32::from(self.area.get().size.width);
        self._tasks.retain(|t| !t.is_ready());
        self._tasks.push(cx.spawn(async move |this, cx| {
            let exec = cx.background_executor().clone();
            let said = recv_within(&exec, answer, suspend::PROBE_WAIT)
                .await
                .and_then(|raw| suspend::probe_answer(&raw));
            // Free to go: its picture first, while the page is still there.
            let picture = match said {
                Some(None) => this
                    .update(cx, |this, cx| this.picture(id, cx))
                    .ok()
                    .flatten(),
                _ => None,
            };
            let picture = match picture {
                Some(rx) => recv_within(&exec, rx, suspend::SNAPSHOT_WAIT)
                    .await
                    .flatten(),
                None => None,
            };
            let jpeg = match picture {
                Some(bytes) => {
                    exec.spawn(async move { suspend::encode_snapshot(&bytes, points) })
                        .await
                }
                None => None,
            };
            let _ = this.update(cx, |this, cx| {
                this.suspending.remove(&id);
                this.next_suspensions(cx);
                match said {
                    Some(None) => this.finish_suspend(id, jpeg, cx),
                    Some(Some(hold)) => {
                        tracing::debug!("browser: tab {id} stays awake ({hold:?})")
                    }
                    None => tracing::debug!("browser: tab {id}'s page didn't answer; it stays"),
                }
            });
        }));
    }

    /// A picture of tab `id`'s page as it is now (none on Windows, which keeps the page itself).
    fn picture(&self, id: u64, cx: &App) -> Option<async_channel::Receiver<Option<Vec<u8>>>> {
        #[cfg(target_os = "macos")]
        {
            let tab = self.tabs.iter().find(|t| t.id == id)?;
            Some(native::picture(tab.view.read(cx).raw()))
        }
        #[cfg(target_os = "linux")]
        {
            let tab = self.tabs.iter().find(|t| t.id == id)?;
            let drawn = native::capture_png(tab.view.read(cx).raw());
            let (tx, rx) = async_channel::bounded(1);
            cx.background_executor()
                .spawn(async move {
                    let _ = tx.try_send(drawn.recv().await.ok().and_then(Result::ok));
                })
                .detach();
            Some(rx)
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            let _ = (id, cx);
            None
        }
    }

    /// Suspend tab `id` now, if it still may go: on Windows WebView2 suspends its page; elsewhere
    /// its view goes and it waits as a kept tab does, with `jpeg` (its picture) to show as it
    /// wakes.
    fn finish_suspend(&mut self, id: u64, jpeg: Option<Vec<u8>>, cx: &mut Context<Self>) {
        let Some(ix) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        if !self.suspends(cx) || self.hold(&self.tabs[ix], cx).is_some() {
            return;
        }
        #[cfg(windows)]
        {
            let _ = jpeg;
            let tab = &mut self.tabs[ix];
            native::try_suspend(tab.view.read(cx).raw(), id);
            tab.suspended = true;
        }
        #[cfg(not(windows))]
        {
            let t = &self.tabs[ix];
            let Some(kept) = self.keep_tab(t, cx) else {
                return;
            };
            let favicon = t.page.favicon_url.clone().zip(t.page.favicon.clone());
            // The strip keeps its order with the tab out of `tabs` (`strip_ids`).
            self.order = self.strip_ids();
            let tab = self.tabs.remove(ix);
            self.let_view_go(&tab, cx);
            drop(tab);
            self.waiting.push(Waiting {
                id,
                kept,
                waking: false,
                suspended: true,
                favicon,
                snapshot: jpeg.map(Arc::from),
            });
            tracing::info!(
                "browser: suspended an idle tab ({} awake, {} suspended or waiting)",
                self.tabs.len(),
                self.waiting.len()
            );
            self.sync_views(cx);
            self.tabs_changed(cx);
        }
    }

    /// Tab `id` is waking in front: its picture, if it has one, stands in for its page until
    /// the page paints (`render` lets it go then).
    fn show_snapshot(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(jpeg) = self
            .waiting
            .iter()
            .find(|w| w.id == id)
            .and_then(|w| w.snapshot.clone())
        else {
            return;
        };
        let decoded = cx.background_spawn(async move { suspend::decode_snapshot(&jpeg) });
        self._tasks.push(cx.spawn(async move |this, cx| {
            let Some(image) = decoded.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                let painted = this.tabs.iter().any(|t| t.id == id && t.page.ready);
                if this.active == id && !painted {
                    if let Some((_, old)) = this.snapshot_shown.replace((id, Arc::new(image))) {
                        this.stale_snapshots.push(old);
                    }
                    cx.notify();
                }
            });
        }));
    }

    /// The strip's menu for tab `id` (right-click): Keep awake, and Close.
    fn tab_menu_view(&self, id: u64, at: Point<Pixels>, cx: &mut Context<Self>) -> AnyElement {
        let awake = self
            .tabs
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.keep_awake)
            .or_else(|| {
                self.waiting
                    .iter()
                    .find(|w| w.id == id)
                    .map(|w| w.kept.keep_awake)
            })
            .unwrap_or(false);
        let menu = ui::menu_surface(cx)
            .id("browser-tab-menu")
            .occlude()
            .min_w(px(200.))
            .text_size(to_rems(text::LABEL))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_tab_menu(cx)))
            .child(
                ui::menu_row("browser-tab-keep-awake", false, cx)
                    .child(Icon::new(Lucide::Coffee).xsmall())
                    .child(div().flex_1().child(t!("browser-tab-keep-awake")))
                    .when(awake, |el| el.child(Icon::new(IconName::Check).small()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_keep_awake(id, !awake, cx);
                        this.close_tab_menu(cx);
                    }))
                    .test_support(),
            )
            .child(
                ui::menu_row("browser-tab-menu-close", false, cx)
                    .child(Icon::new(IconName::Close).xsmall())
                    .child(div().flex_1().child(t!("browser-tab-close")))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.close_tab_menu(cx);
                        this.close_tab(id, window, cx);
                    }))
                    .test_support(),
            )
            .test_support();
        deferred(anchored().position(at).snap_to_window().child(menu))
            .with_priority(1)
            .into_any_element()
    }

    fn close_tab_menu(&mut self, cx: &mut Context<Self>) {
        if self.tab_menu.take().is_some() {
            self.sync_views(cx);
        }
    }

    /// The tab menu's **Keep awake**: tab `id` (made, or waiting) is never suspended while it's on.
    fn set_keep_awake(&mut self, id: u64, on: bool, cx: &mut Context<Self>) {
        if let Some(tab) = self.tab_mut(id) {
            tab.keep_awake = on;
        } else if let Some(w) = self.waiting.iter_mut().find(|w| w.id == id) {
            w.kept.keep_awake = on;
        }
        self.tabs_changed(cx);
        cx.notify();
    }
}

impl Render for BrowserPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::ui::keep_placeholder(&self.address, t!("browser-address-hint"), window, cx);
        self.sync_theme(cx);
        self.sync_scheme(cx);
        // A new tab, or the interface zoomed since: the pages grow with it.
        self.apply_zoom(cx);
        self.scale = window.scale_factor();
        if self.site.is_some() && !(self.unavailable && self.tabs.is_empty()) {
            return self.render_site(window, cx);
        }
        // A waking tab's picture goes once its page paints (or another tab is in front).
        let painted = |p: &Self, id: u64| p.tabs.iter().any(|t| t.id == id && t.page.ready);
        if self
            .snapshot_shown
            .as_ref()
            .is_some_and(|(id, _)| *id != self.active || painted(self, *id))
            && let Some((_, old)) = self.snapshot_shown.take()
        {
            self.stale_snapshots.push(old);
        }
        for old in self.stale_snapshots.drain(..) {
            let _ = window.drop_image(old);
        }
        let snapshot = self.snapshot_shown.as_ref().map(|(_, image)| image.clone());
        let tab_menu = self
            .tab_menu
            .filter(|(id, _)| self.strip_ids().contains(id))
            .map(|(id, at)| self.tab_menu_view(id, at, cx));
        let theme = cx.theme().clone();
        if self.unavailable && self.tabs.is_empty() {
            // Windows 11 ships the WebView2 runtime, but it can be removed (and older systems lack it).
            return super::empty(t!("platform-browser-unavailable"), cx)
                .id("browser-unavailable")
                .gap(px(12.))
                .when(cfg!(windows), |el| {
                    el.child(
                        gpui_kit::component::button::Button::new("browser-get-webview2")
                            .small()
                            .label(t!("browser-get-webview2"))
                            .on_click(|_, _, cx| cx.open_url(WEBVIEW2_DOWNLOAD)),
                    )
                })
                .into_any_element();
        }
        let tab = self.active_tab();
        let loading = tab.is_some_and(|t| t.page.loading && !t.page.is_start());
        let still = !self.workspace.read(cx).motion(cx);
        let can_back = tab.is_some_and(|t| t.page.can_back);
        let can_forward = tab.is_some_and(|t| t.page.can_forward);
        let is_page = tab.is_some_and(|t| !t.page.url.starts_with("trek://"));
        // Loading is work in progress: the ink, moving.
        let accent = crate::palette::accent(cx);
        let page = match &self.extensions {
            Some((extensions, _)) => Some(extensions.clone().into_any_element()),
            None => tab.map(|t| match t.sheet {
                Some(size)
                    if t.opener
                        .is_some_and(|o| self.tabs.iter().any(|t| t.id == o)) =>
                {
                    self.sheet_view(t, size, cx)
                }
                _ => Self::page_view(t, cx),
            }),
        };
        // The native view only draws once the first page paints; until then, a hint fills the
        // void. Hidden while a menu is open (or the panel is) is suppression, not empty.
        let blank = self.extensions.is_none() && tab.is_none_or(|t| !t.page.ready);

        // One rhythm for the whole head: 8 px sides like the panel's header above, 28 px
        // controls, tabs and toolbar on 40 px rows, one hairline under the toolbar.
        let strip = h_flex().h(px(40.)).px(px(8.)).gap(px(4.)).child(
            h_flex()
                .id("browser-tabs")
                .flex_1()
                .min_w_0()
                .gap(px(4.))
                .overflow_x_scroll()
                .children(
                    self.strip_ids()
                        .into_iter()
                        .filter_map(|id| match self.tabs.iter().find(|t| t.id == id) {
                            Some(t) => Some(self.render_tab(t, cx)),
                            None => self
                                .waiting
                                .iter()
                                .find(|w| w.id == id)
                                .map(|w| self.render_waiting_tab(w, cx)),
                        })
                        .collect::<Vec<_>>(),
                )
                .child(
                    tool_button("browser-new-tab", IconName::Plus, t!("browser-new-tab")).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.new_tab(START_URL, window, cx);
                        }),
                    ),
                ),
        );

        let entity = cx.entity();
        let more = Popover::new("browser-more")
            .anchor(Anchor::TopRight)
            .appearance(false)
            .open(self.menu_open)
            .on_open_change(cx.listener(|this, open: &bool, _, cx| this.set_menu_open(*open, cx)))
            .trigger(tool_button(
                "browser-more-button",
                IconName::Ellipsis,
                t!("browser-more"),
            ))
            .content(move |_, _, cx| entity.update(cx, |p, cx| p.more_menu(cx)));

        let scheme = self.page_scheme(cx);
        let nav_button = |id: &'static str, icon: Lucide, tooltip: String, enabled: bool| {
            tool_button(id, icon, tooltip).disabled(!enabled)
        };
        #[cfg(target_os = "macos")]
        let progress = tab
            .filter(|_| loading)
            .map(|t| native::progress(t.view.read(cx).raw()));
        #[cfg(not(target_os = "macos"))]
        let progress: Option<f64> = None;
        if progress.is_some() {
            window.request_animation_frame();
        }
        let all_extensions =
            cx.listener(|this, _, window, cx| this.set_extensions_open(true, window, cx));
        let extension_buttons = browser_extensions::toolbar(window, cx, all_extensions);
        let toolbar = h_flex()
            .relative()
            .h(px(40.))
            .px(px(8.))
            .gap(px(2.))
            .border_b_1()
            .border_color(theme.border)
            .child(
                nav_button(
                    "browser-back",
                    Lucide::ArrowLeft,
                    t!("browser-nav-back"),
                    can_back,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.stop_picking(cx);
                    this.with_active(cx, native::go_back);
                })),
            )
            .child(
                nav_button(
                    "browser-forward",
                    Lucide::ArrowRight,
                    t!("browser-nav-forward"),
                    can_forward,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.stop_picking(cx);
                    this.with_active(cx, native::go_forward);
                })),
            )
            .child(
                tool_button(
                    "browser-reload",
                    if loading { Lucide::X } else { Lucide::RotateCw },
                    if loading {
                        t!("browser-nav-stop")
                    } else {
                        t!("plugins-reload")
                    },
                )
                .on_click(cx.listener(|this, _, _, cx| this.reload_or_stop(cx))),
            )
            .child(div().w(px(4.)))
            .child(self.render_url_pill(window, cx))
            .child(div().w(px(4.)))
            // A passkey Trek keeps for the site in front, which its page would take (autofill's
            // quiet request): pressing the key asks. In the toolbar, so the page is the same
            // size with it as without.
            .children(self.passkey_offer_button(cx))
            // A password Trek keeps that the page in front could take: pressing the key asks.
            .children(self.password_offer_key(cx))
            .child(
                tool_button(
                    "browser-scheme",
                    scheme_icon(scheme),
                    scheme_tooltip(scheme),
                )
                .on_click(
                    cx.listener(move |this, _, _, cx| this.set_page_scheme(scheme.next(), cx)),
                ),
            )
            .child(
                tool_button("browser-pick", Lucide::Crosshair, t!("browser-pick"))
                    .selected(self.picking)
                    .disabled(!is_page)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_picking(cx))),
            )
            .child(
                tool_button("browser-screenshot", Lucide::Camera, t!("browser-capture"))
                    .loading(self.capturing)
                    .on_click(cx.listener(|this, _, window, cx| this.screenshot(window, cx))),
            )
            .children(extension_buttons)
            .child(more)
            .when(loading, |el| match progress {
                Some(p) => el.child(progress_line(p, accent)),
                None => el.child(loading_line(still, accent)),
            });

        let picking_hint = self.picking.then(|| {
            bar::bar("browser-picking", cx)
                .items_center()
                // As high as the bars with a button.
                .min_h(px(40.))
                .child(bar::mark(Lucide::Crosshair, cx))
                .child(
                    div()
                        .flex_1()
                        .font_weight(FontWeight::MEDIUM)
                        .child(t!("browser-pick-hint")),
                )
                .child(
                    div()
                        .text_color(theme.muted_foreground)
                        .child(t!("browser-pick-cancel")),
                )
        });

        let extension_strips = browser_extensions::prompt_strips(cx);
        let agent_strip = self.agent_strip(cx);
        let mut strips: Vec<Above> = vec![];
        strips.extend(self.picking.then_some(Above::Strip("picking")));
        strips.extend(extension_strips.iter().map(|(id, _)| Above::Extension(*id)));
        strips.extend(agent_strip.is_some().then_some(Above::Strip("agent")));
        self.questions_drawn(strips, cx);
        let ask_bar = self.ask_bar(window, cx);
        #[cfg(target_os = "macos")]
        let passkey_bar = self.passkey_bar(cx).or_else(|| self.password_bar(cx));
        #[cfg(target_os = "linux")]
        let passkey_bar = self.password_bar(cx);
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        let passkey_bar: Option<AnyElement> = None;
        let area = self.area.clone();
        v_flex()
            .size_full()
            .child(strip)
            .child(toolbar)
            .children(picking_hint)
            .children(extension_strips.into_iter().map(|(_, strip)| strip))
            .children(agent_strip)
            .children(ask_bar)
            .children(passkey_bar)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .bg(theme.background)
                    .child(
                        canvas(move |bounds, _, _| area.set(bounds), |_, _, _, _| {})
                            .absolute()
                            .size_full(),
                    )
                    .when(blank && snapshot.is_none(), |el| {
                        el.child(
                            super::empty(t!("browser-empty"), cx)
                                .absolute()
                                .top_0()
                                .left_0(),
                        )
                    })
                    // A suspended tab waking: its page as it was, at one pixel a point.
                    .when_some(snapshot.filter(|_| blank), |el, image| {
                        let size = image.size(0);
                        el.child(
                            div()
                                .id("browser-snapshot")
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full()
                                .overflow_hidden()
                                .child(
                                    img(image)
                                        .w(px(size.width.0 as f32))
                                        .h(px(size.height.0 as f32)),
                                )
                                .test_support(),
                        )
                    })
                    .children(page),
            )
            .children(tab_menu)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn the_address_field_names_the_host_and_nothing_before_it() {
        use super::host_and_path;
        for (address, host, path) in [
            ("https://example.com/", "example.com", ""),
            ("https://example.com", "example.com", ""),
            ("http://localhost:3000/a?b#c", "localhost:3000", "/a?b#c"),
            ("https://example.com?q=1", "example.com", "?q=1"),
            ("https://bank.example@shop.test/pay", "shop.test", "/pay"),
            ("https://a@b@shop.test", "shop.test", ""),
            // An `@` after the host is the path's.
            ("https://shop.test/@ada", "shop.test", "/@ada"),
            ("about:blank", "about:blank", ""),
        ] {
            assert_eq!(
                host_and_path(address),
                (host.to_string(), path.to_string()),
                "{address}"
            );
        }
    }

    #[test]
    fn the_start_pages_go_asks_about_apps_and_files() {
        use super::{StartGo, start_page_go};
        for url in [
            "smb://nas/share",
            "ssh://host",
            "vscode://file/x",
            "search-ms:query=a",
            "mailto:a@b.c",
        ] {
            assert_eq!(start_page_go(url), StartGo::App, "{url}");
        }
        assert_eq!(start_page_go("https://example.com"), StartGo::Page);
        assert_eq!(start_page_go("trek://newtab/"), StartGo::Page);
        assert_eq!(start_page_go("file:///etc/hosts"), StartGo::File);
    }
    // Named, not `super::*`: that would bring GPUI's `test` attribute over the standard one.
    use super::asks::Heading;
    #[cfg(windows)]
    use super::{Captures, Msg, PAGES_SCHEME, browser_adblock, native, webview2};
    use super::{
        DRAWN_DARK_JS, ERROR_URL, FAVICON_MAX_BYTES, Page, SAFARI_FALLBACK, START_URL,
        decode_favicon, download_favicon, error_page_why, extract_title, favicon_url, for_log,
        force_dark_js, from_view, from_webview2, host_of, load_stalled, normalize, page_sender,
        plist_version, safari_user_agent, same_origin, scheme_lags_a_load, snap_frame, to_view,
        to_webview2,
    };

    #[test]
    fn a_message_from_an_address_wry_cant_read_is_passed_over() {
        // Read as wry's handler reads the address it came from…
        for address in [
            "http://127.0.0.1:51765/forge.html",
            "https://example.com/a?b=c",
            "http://127.0.0.1:1/web.html?open=file:///C:/a%20b/canary.txt",
            "about:blank",
        ] {
            assert_eq!(page_sender(address).as_deref(), Some(address));
        }
        // …and those it ended the app for, passed over.
        for address in [
            "file:///C:/Users/x/page.html",
            "file:///home/x/page.html",
            "data:text/html,x",
            "",
        ] {
            assert_eq!(page_sender(address), None, "{address}");
        }
    }
    use gpui_kit::ImageFormat;

    /// A load still under way is waited on however long it takes to commit; one that stopped
    /// without a page, never started, or hangs is given up on.
    /// The watch's verdict is weighed after the view's events sent before it: a page that
    /// committed while the panel was busy is no failure, and a newer load makes it stale.
    #[test]
    fn a_page_that_committed_meanwhile_is_no_failure() {
        let mut page = Page::new("https://example.net/");
        assert!(page.uncommitted(1), "nothing yet");
        page.loaded(false, "https://example.net/".into());
        page.loaded(true, "https://example.net/".into());
        assert!(!page.uncommitted(1), "it committed");
        let seq = page.navigating();
        assert!(page.uncommitted(seq));
        page.navigating();
        assert!(!page.uncommitted(seq), "a newer load was asked for");
    }

    #[test]
    fn a_load_under_way_is_waited_on() {
        use std::time::Duration;
        let ms = Duration::from_millis;
        assert!(!load_stalled(true, true, ms(2_300)), "slow to commit");
        assert!(!load_stalled(true, true, ms(89_000)));
        assert!(load_stalled(true, true, ms(90_000)), "hung");
        assert!(load_stalled(false, true, ms(400)), "stopped without a page");
        assert!(!load_stalled(false, false, ms(1_400)), "not started yet");
        assert!(load_stalled(false, false, ms(1_500)), "never started");
    }

    /// The log names a page without what sign-ins put in its address: the query, the fragment, a
    /// name and password.
    #[test]
    fn the_log_names_a_page_without_its_codes() {
        assert_eq!(
            for_log("http://localhost:8123/callback?code=4/0Ab_secret&state=x"),
            "http://localhost:8123/callback"
        );
        assert_eq!(
            for_log("https://app.example/#access_token=abc"),
            "https://app.example/"
        );
        assert_eq!(
            for_log("https://me:hunter2@host.example/x"),
            "https://host.example/x"
        );
        assert_eq!(
            for_log("https://example.com/a/b"),
            "https://example.com/a/b"
        );
        assert_eq!(for_log("about:blank"), "about:blank");
    }

    #[test]
    fn a_page_can_only_name_an_address_on_its_own_origin() {
        let here = "https://evil.example/page?x=1";
        assert!(same_origin("https://evil.example/other#frag", here));
        assert!(same_origin("HTTPS://Evil.Example", here));
        assert!(!same_origin("https://github.com/login", here));
        assert!(!same_origin("https://github.com@evil.example/", here));
        assert!(!same_origin("http://evil.example/page", here));
        assert!(!same_origin("https://evil.example:8443/page", here));
        assert!(!same_origin("https://evil.example.github.com/", here));
        assert!(!same_origin("about:blank", "about:blank"));
        assert!(same_origin("file:///a/b.html", "file:///c/d.html"));
    }

    #[test]
    fn the_start_page_shows_the_mark_of_its_theme() {
        // What `page_vars` ends with: the page's colour scheme.
        let night = super::mark_image("--bg:rgba(10,10,11,1.000);color-scheme:dark;");
        let paper = super::mark_image("--bg:rgba(255,255,255,1.000);color-scheme:light;");
        assert_eq!((night, paper), ("brand/mark.png", "brand/mark-paper.png"));
        for (vars, image) in [
            ("color-scheme:dark;", night),
            ("color-scheme:light;", paper),
        ] {
            let (mime, body) = super::internal_page("/mark.png", vars);
            assert_eq!(mime, "image/png");
            assert_eq!(
                Some(body.into_owned()),
                crate::assets::brand_bytes(image),
                "{image} is embedded and served"
            );
        }
        // The page asks for each theme's mark at an address of its own, so a cached one of the
        // other theme isn't shown after a switch.
        let page =
            |vars: &str| String::from_utf8(super::internal_page("/", vars).1.into_owned()).unwrap();
        let (dark, light) = (page("color-scheme:dark;"), page("color-scheme:light;"));
        assert!(dark.contains("src=\"/mark.png?mark\""), "{dark}");
        assert!(light.contains("src=\"/mark.png?mark-paper\""));
        assert!(!dark.contains("src=\"/mark.png\""));
        // Its words are the catalog's, every mark filled in.
        assert!(!dark.contains("[["), "{dark}");
        assert!(dark.contains("<title>New Tab</title>"));
        assert!(
            dark.contains("Type a port like <code>3000</code> to open <code>localhost:3000</code>")
        );
    }

    #[test]
    fn trek_pages_cross_into_webview2_and_back() {
        assert_eq!(to_webview2("trek://newtab/"), "http://trek-pages.newtab/");
        assert_eq!(
            to_webview2("trek://newtab/error#http%3A%2F%2Fx"),
            "http://trek-pages.newtab/error#http%3A%2F%2Fx"
        );
        assert_eq!(
            from_webview2("http://trek-pages.newtab/mark.png".into()),
            "trek://newtab/mark.png"
        );
        // A scheme is the same scheme in any case: WebView2 mustn't be handed `TREK://`, which it
        // would take for an app to launch.
        assert_eq!(to_webview2("TREK://newtab/"), "http://trek-pages.newtab/");
        assert_eq!(
            to_webview2("Trek://newtab/error"),
            "http://trek-pages.newtab/error"
        );
        // Everything else passes untouched, either way, including sites named like Trek's pages.
        for url in [
            "https://example.com/",
            "http://localhost:3000/",
            "https://trek.dev/",
            "http://trek.localhost:3000/",
            "http://trek/",
            "trek:",
            "trek:/x",
            "trek:/é",
            "tré",
            "about:blank",
            "",
        ] {
            assert_eq!(to_webview2(url), url);
            assert_eq!(from_webview2(url.into()), url);
        }
        // The platform's own form: a round trip always lands back on Trek's.
        assert_eq!(from_view(to_view(START_URL).into_owned()), START_URL);
        assert_eq!(to_view(START_URL) == START_URL, !cfg!(windows));
    }

    #[cfg(windows)]
    #[test]
    fn a_screenshot_is_given_up_on_once_and_a_late_answer_is_ignored() {
        let mut captures = Captures::default();
        let first = captures.begin();
        assert!(captures.end(first), "the timeout ends it");
        assert!(!captures.end(first), "its late answer finds it gone");
        let second = captures.begin();
        assert!(
            !captures.end(first),
            "an old answer doesn't end the next screenshot"
        );
        assert!(captures.end(second));
    }

    #[test]
    fn a_new_tab_is_the_start_page_until_it_loads() {
        let page = Page::new(START_URL);
        assert!(page.is_start() && page.loading && !page.ready);
        assert_eq!(page.address(), "");
        assert_eq!(page.label(), "New Tab");
    }

    #[test]
    fn a_load_reports_its_url_title_and_progress() {
        let mut page = Page::new(START_URL);
        let seq = page.navigating();
        assert_eq!(seq, 2);
        page.loaded(false, "https://www.example.com/docs".into());
        assert!(
            page.loading && page.committed_seq == seq,
            "the load committed"
        );
        assert_eq!(
            page.label(),
            "example.com",
            "the host until there's a title"
        );
        page.title = "Example Docs".into();
        page.loaded(true, "https://www.example.com/docs".into());
        assert!(!page.loading && page.ready);
        assert_eq!(page.address(), "https://www.example.com/docs");
        assert_eq!(page.label(), "Example Docs");
        // Back to an internal page: its title isn't the site's.
        page.loaded(false, START_URL.into());
        assert!(page.title.is_empty() && page.is_start());
    }

    #[test]
    fn the_favicon_goes_when_the_site_changes() {
        let mut page = Page::new("https://a.dev/");
        page.loaded(false, "https://a.dev/".into());
        page.favicon_url = Some("https://a.dev/favicon.ico".into());
        page.loaded(false, "https://a.dev/next".into());
        assert!(page.favicon_url.is_some(), "same site, same icon");
        page.loaded(false, "https://b.dev/".into());
        assert_eq!(page.favicon_url, None);
    }

    #[test]
    fn a_failed_load_shows_the_error_page_with_the_address_kept() {
        let mut page = Page::new(START_URL);
        page.navigating();
        let error_page = page.failed_to_load("http://localhost:9/app".into(), None);
        assert_eq!(
            error_page,
            format!("{ERROR_URL}#http%3A%2F%2Flocalhost%3A9%2Fapp")
        );
        // WebKit's reason goes along, in Trek's words, and reads back as it was.
        let with_why = Page::new(START_URL)
            .failed_to_load("https://x.dev/".into(), Some((Heading::Secure, "a & b’s")));
        assert_eq!(
            with_why,
            format!(
                "{ERROR_URL}?h=Can%E2%80%99t%20connect%20securely&why=a%20%26%20b%E2%80%99s#https%3A%2F%2Fx.dev%2F"
            )
        );
        assert_eq!(error_page_why(&with_why).as_deref(), Some("a & b’s"));
        assert_eq!(error_page_why(&error_page), None);
        assert_eq!(error_page_why("https://x.dev/?why=no"), None);
        // Its tab says the page's heading, made short.
        let mut refused = Page::new(START_URL);
        refused.failed_to_load(
            "http://127.0.0.1:9/".into(),
            Some((Heading::Open, "Port 9 is kept…")),
        );
        assert_eq!(refused.label(), "Can’t open page");
        let mut crashed = Page::new(START_URL);
        crashed.failed_to_load("https://x.dev/".into(), Some((Heading::Crashed, "why")));
        assert_eq!(crashed.label(), "This page stopped working");
        assert!(!page.loading && page.ready);
        // The error page loading keeps the failure on show.
        page.loaded(false, error_page.clone());
        page.loaded(true, error_page);
        assert!(!page.is_start());
        assert_eq!(page.address(), "http://localhost:9/app");
        assert_eq!(page.label(), "Can’t reach page");
        // A new address clears it.
        page.navigating();
        assert_eq!(page.failed, None);
        // An address that failed is in the bar with Trek's error page; until then the page on show is.
        let mut page = Page::new("https://a.dev/");
        page.loaded(false, "https://a.dev/".into());
        page.navigating();
        let error_page = page.failed_to_load("https://b.dev/".into(), None);
        assert_eq!(page.address(), "https://a.dev/");
        page.loaded(false, error_page);
        assert_eq!(page.address(), "https://b.dev/");
    }

    #[test]
    fn stopping_ends_the_load_and_its_watch() {
        let mut page = Page::new("https://slow.dev/");
        let seq = page.nav_seq;
        page.stopped();
        assert!(
            !page.loading && page.nav_seq > seq,
            "the load watcher sees a newer load and stands down"
        );
    }

    #[test]
    fn favicons_come_from_the_page_or_its_site() {
        assert_eq!(
            favicon_url("https://cdn.x.dev/icon.svg", "https://x.dev/a"),
            Some("https://cdn.x.dev/icon.svg".into())
        );
        assert_eq!(
            favicon_url("", "http://localhost:5173/app?x=1#y"),
            Some("http://localhost:5173/favicon.ico".into())
        );
        assert_eq!(
            favicon_url("", "https://user@x.dev"),
            Some("https://user@x.dev/favicon.ico".into())
        );
        assert_eq!(
            favicon_url("data:image/png;base64,AAAA", "https://x.dev/"),
            None,
            "not fetchable"
        );
        assert_eq!(
            favicon_url("https://x.dev/i.png", "trek://newtab/"),
            None,
            "Trek's own pages have none"
        );
        assert_eq!(favicon_url("", "about:blank"), None);
        assert_eq!(favicon_url("", "file:///C:/a.html"), None);
    }

    #[test]
    fn favicons_are_read_by_their_bytes() {
        let png = decode_favicon(b"\x89PNG\r\n\x1a\n....".to_vec()).expect("a PNG");
        assert_eq!(png.format, ImageFormat::Png);
        let ico = decode_favicon(vec![0, 0, 1, 0, 1, 0]).expect("an ICO");
        assert_eq!(ico.format, ImageFormat::Ico);
        let svg = decode_favicon(
            b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec(),
        )
        .expect("an SVG");
        assert_eq!(svg.format, ImageFormat::Svg);
        assert!(decode_favicon(b"<html>Not found</html>".to_vec()).is_none());
    }

    /// One HTTP answer on a loopback port; the URL to ask it at.
    fn serve_once(status: &'static str, body: Vec<u8>) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = listener.local_addr().expect("its address").port();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut request = [0u8; 2048];
                let _ = stream.read(&mut request);
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        format!("http://127.0.0.1:{port}/favicon.ico")
    }

    #[test]
    fn favicons_download_over_http_within_their_limit() {
        let png = b"\x89PNG\r\n\x1a\nicon".to_vec();
        let got =
            trek_core::runtime().block_on(download_favicon(&serve_once("200 OK", png.clone())));
        assert_eq!(got, Some(png));
        let missing = trek_core::runtime().block_on(download_favicon(&serve_once(
            "404 Not Found",
            b"nope".to_vec(),
        )));
        assert_eq!(missing, None, "an error page isn't an icon");
        let huge = trek_core::runtime().block_on(download_favicon(&serve_once(
            "200 OK",
            vec![0; FAVICON_MAX_BYTES + 1],
        )));
        assert_eq!(huge, None, "too big to be an icon");
    }

    /// A real WebView2 in a real window, for the `#[ignore]`d tests below: off screen, never
    /// activated, on a data folder of its own.
    #[cfg(windows)]
    mod real {
        use super::{Msg, PAGES_SCHEME, browser_adblock, from_view, native, webview2};
        use raw_window_handle::{
            HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
        };
        use std::borrow::Cow;
        use std::path::PathBuf;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use std::time::{Duration, Instant};
        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;

        pub struct Parent(pub isize);
        impl HasWindowHandle for Parent {
            fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
                let hwnd = std::num::NonZeroIsize::new(self.0).ok_or(HandleError::Unavailable)?;
                Ok(unsafe {
                    WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(hwnd)))
                })
            }
        }

        pub fn pump() {
            unsafe {
                let mut msg = std::mem::zeroed::<MSG>();
                while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }

        pub fn wait_for<T>(what: &str, mut poll: impl FnMut() -> Option<T>) -> T {
            let deadline = Instant::now() + Duration::from_secs(60);
            loop {
                pump();
                if let Some(v) = poll() {
                    return v;
                }
                assert!(Instant::now() < deadline, "timed out waiting for {what}");
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        /// A plain STATIC window as the parent: off screen, no taskbar button, never activated.
        pub fn parent_window() -> isize {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let parent = unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    class.as_ptr(),
                    std::ptr::null(),
                    WS_POPUP | WS_CLIPCHILDREN,
                    -32000,
                    -32000,
                    640,
                    480,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                )
            };
            assert!(!parent.is_null(), "a parent window");
            unsafe { ShowWindow(parent, SW_SHOWNOACTIVATE) };
            parent as isize
        }

        /// The window in front, whoever's it is.
        pub fn foreground() -> isize {
            unsafe { GetForegroundWindow() as isize }
        }

        /// The window of this thread with the keys (0 for none).
        pub fn focus() -> isize {
            unsafe {
                let mut info = GUITHREADINFO {
                    cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                    ..std::mem::zeroed()
                };
                GetGUIThreadInfo(
                    windows_sys::Win32::System::Threading::GetCurrentThreadId(),
                    &mut info,
                );
                info.hwndFocus as isize
            }
        }

        /// A view as the Browser tool makes one (Trek's pages under `PAGES_SCHEME`; its dialogs,
        /// permissions, links for apps and popups hooked as the panel's are), with what it reports.
        pub struct View {
            pub wv: wry::WebView,
            pub rx: async_channel::Receiver<Msg>,
            context: wry::WebContext,
            data: PathBuf,
        }

        impl View {
            pub fn open(parent: isize) -> View {
                View::build(parent, 1, Some("about:blank"), None)
            }

            /// Tab `tab`'s view: at `url`, or, a popup's, on its opener's `environment` with no
            /// page of its own (WebView2 loads it once it's handed over).
            pub fn build(
                parent: isize,
                tab: u64,
                url: Option<&str>,
                environment: Option<ICoreWebView2Environment>,
            ) -> View {
                static N: AtomicUsize = AtomicUsize::new(0);
                let data = std::env::temp_dir().join(format!(
                    "trek-webview2-test-{}-{}",
                    std::process::id(),
                    N.fetch_add(1, Ordering::Relaxed)
                ));
                let mut context = wry::WebContext::new(Some(data.clone()));
                let (tx, rx) = async_channel::unbounded::<Msg>();
                let (t1, t2, t3) = (tx.clone(), tx.clone(), tx.clone());
                let builder = wry::WebViewBuilder::new_with_web_context(&mut context)
                    .with_focused(false)
                    .with_bounds(wry::Rect {
                        position: wry::dpi::LogicalPosition::new(0, 0).into(),
                        size: wry::dpi::LogicalSize::new(400, 300).into(),
                    })
                    .with_custom_protocol(PAGES_SCHEME.into(), |_, _| {
                        wry::http::Response::builder()
                            .header("Content-Type", "text/html")
                            .body(Cow::Borrowed(&b"<title>Trek page</title>"[..]))
                            .unwrap_or_default()
                    })
                    .with_document_title_changed_handler(move |title| {
                        let _ = t1.try_send(Msg::Title(tab, title));
                    })
                    .with_on_page_load_handler(move |event, url| {
                        let _ = t2.try_send(Msg::Load {
                            tab,
                            finished: matches!(event, wry::PageLoadEvent::Finished),
                            url,
                        });
                    })
                    .with_new_window_req_handler(move |url, features| {
                        webview2::new_window(tab, url, features, &t3)
                    });
                let builder = match url {
                    Some(url) => builder.with_url(url),
                    None => builder,
                };
                let builder = match environment {
                    Some(environment) => {
                        use wry::WebViewBuilderExtWindows as _;
                        builder.with_environment(environment)
                    }
                    None => builder,
                };
                let wv = builder
                    .build_as_child(&Parent(parent))
                    .expect("a WebView2 (is the runtime installed?)");
                browser_adblock::page::install(&wv, tab);
                native::watch(&wv, tab, &tx);
                webview2::hook(&wv, tab, &tx);
                View {
                    wv,
                    rx,
                    context,
                    data,
                }
            }

            /// The first message `want` takes, past any before it.
            pub fn next<T>(&self, what: &str, mut want: impl FnMut(Msg) -> Option<T>) -> T {
                wait_for(what, || {
                    while let Ok(msg) = self.rx.try_recv() {
                        if let Some(v) = want(msg) {
                            return Some(v);
                        }
                    }
                    None
                })
            }

            /// Every message for `wait`, to see what didn't come.
            pub fn drain(&self, wait: Duration) -> Vec<Msg> {
                let until = Instant::now() + wait;
                let mut got = vec![];
                while Instant::now() < until {
                    pump();
                    got.extend(std::iter::from_fn(|| self.rx.try_recv().ok()));
                    std::thread::sleep(Duration::from_millis(10));
                }
                got
            }

            /// Wait for `want` (in Trek's form) to finish loading.
            pub fn loaded(&self, want: &str) {
                wait_for(&format!("{want} to load"), || match self.rx.try_recv() {
                    Ok(Msg::Load {
                        finished: true,
                        url,
                        ..
                    }) if from_view(url.clone()) == want => Some(()),
                    _ => None,
                })
            }

            /// Wait for the page's title to be `want`.
            pub fn titled(&self, want: &str) {
                wait_for(&format!("the title {want:?}"), || {
                    match self.rx.try_recv() {
                        Ok(Msg::Title(_, title)) if title == want => Some(()),
                        _ => None,
                    }
                })
            }

            /// Close the view, then the data folder it kept.
            pub fn finish(self) {
                let View {
                    wv, context, data, ..
                } = self;
                drop(wv);
                pump();
                drop(context);
                let _ = std::fs::remove_dir_all(&data);
            }
        }

        /// The page's answer to `js`, as JSON, once it gives one: a page held by a dialog runs no
        /// script until the dialog is answered.
        pub fn eval_later(wv: &wry::WebView, js: &str) -> async_channel::Receiver<String> {
            let (tx, rx) = async_channel::bounded(1);
            wv.evaluate_script_with_callback(js, move |result| {
                let _ = tx.try_send(result);
            })
            .expect("a script");
            rx
        }

        pub fn eval(wv: &wry::WebView, js: &str) -> String {
            let answer = eval_later(wv, js);
            wait_for(&format!("the answer to {js}"), || answer.try_recv().ok())
        }

        /// A web server on loopback with `pages` by path (`redirect:<address>` sends the browser
        /// there, `silent` never answers, `nothing` is a 204: no page), until dropped. `http://127.0.0.1:<port>` and
        /// `http://localhost:<port>` are two origins of it, as a site and its sign-in are.
        pub struct Server {
            pub port: u16,
            stop: Arc<AtomicBool>,
            thread: Option<std::thread::JoinHandle<()>>,
        }

        impl Server {
            pub fn start(pages: Vec<(&'static str, String)>) -> Server {
                use std::io::{Read, Write};
                let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
                let port = listener.local_addr().expect("its address").port();
                listener.set_nonblocking(true).expect("non-blocking");
                let stop = Arc::new(AtomicBool::new(false));
                let stopping = stop.clone();
                let thread = std::thread::spawn(move || {
                    let mut unanswered = vec![];
                    while !stopping.load(Ordering::Relaxed) {
                        let Ok((mut stream, _)) = listener.accept() else {
                            std::thread::sleep(Duration::from_millis(5));
                            continue;
                        };
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut request = [0u8; 4096];
                        let n = stream.read(&mut request).unwrap_or(0);
                        let head = String::from_utf8_lossy(&request[..n]);
                        let path = head.split_whitespace().nth(1).unwrap_or("/");
                        let path = path.split(['?', '#']).next().unwrap_or("/");
                        let body = pages
                            .iter()
                            .find(|(p, _)| *p == path)
                            .map(|(_, body)| body.as_str())
                            .unwrap_or("<!doctype html><title>Other</title>");
                        if body == "silent" {
                            unanswered.push(stream);
                            continue;
                        }
                        let answer = match body.strip_prefix("redirect:") {
                            Some(to) => format!(
                                "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            ),
                            None if body == "nothing" => {
                                "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n".into()
                            }
                            None => format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: {}; charset=utf-8\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                                if path.ends_with(".js") {
                                    "text/javascript"
                                } else {
                                    "text/html"
                                },
                                // Kept by the browser, for the test of what it has already.
                                if path.starts_with("/kept") {
                                    "max-age=3600"
                                } else {
                                    "no-store"
                                },
                                body.len()
                            ),
                        };
                        let _ = stream.write_all(answer.as_bytes());
                    }
                });
                Server {
                    port,
                    stop,
                    thread: Some(thread),
                }
            }

            pub fn url(&self, host: &str, path: &str) -> String {
                format!("http://{host}:{}{path}", self.port)
            }
        }

        impl Drop for Server {
            fn drop(&mut self) {
                self.stop.store(true, Ordering::Relaxed);
                if let Some(thread) = self.thread.take() {
                    let _ = thread.join();
                }
            }
        }
    }

    /// A real WebView2 in a real window (off screen, never activated): the native calls the
    /// headless harness can't reach. Run by hand: `cargo test -p trek-app a_real_webview2 -- --ignored`.
    #[cfg(windows)]
    #[test]
    #[ignore = "creates a real WebView2 window, which needs a desktop session and the WebView2 runtime (CI runs without one)"]
    fn a_real_webview2_loads_reports_captures_and_outlives_its_window() {
        use real::{View, focus, parent_window, pump, wait_for};
        use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;

        let parent = parent_window();
        let view = View::open(parent);
        let (wv, rx) = (&view.wv, &view.rx);
        let loaded = |want: &str| view.loaded(want);
        loaded("about:blank");
        // Created without the keys: nothing in this thread took the focus.
        let keys = focus();
        assert!(keys == 0 || keys == parent, "the new view took the focus");

        // A titled page: the title arrives, and history now goes back.
        wv.load_url("data:text/html,<title>Trek%20test</title><p>hello")
            .expect("navigate");
        wait_for("the title", || match rx.try_recv() {
            Ok(Msg::Title(_, title)) if title == "Trek test" => Some(()),
            _ => None,
        });
        wait_for("history", || native::can_go_back(&wv).then_some(()));
        assert!(!native::can_go_forward(&wv));

        // Trek's own pages, through wry's http://trek-pages. stand-in, come back as trek://.
        wv.load_url(&to_view(START_URL)).expect("navigate");
        loaded(START_URL);

        // The screenshot: a PNG the size of the view in device pixels.
        let shot = native::capture_png(&wv);
        let png = wait_for("the capture", || shot.try_recv().ok()).expect("a capture");
        let info = png::Decoder::new(std::io::Cursor::new(&png))
            .read_info()
            .expect("a PNG")
            .info()
            .clone();
        let size = wv.bounds().expect("bounds").size.to_physical::<u32>(1.0);
        assert_eq!((info.width, info.height), (size.width, size.height));

        // A load that fails is told to Trek once, with WebView2's reason, which reads in Trek's
        // words: nothing listens on port 39999, so it's refused.
        let failure = |url: &str| {
            wv.load_url(url).expect("navigate");
            let (failed, domain, code) = wait_for("the failure", || match rx.try_recv() {
                Ok(Msg::LoadFailed {
                    url, domain, code, ..
                }) => Some((url, domain, code)),
                _ => None,
            });
            assert!(failed.starts_with(url.trim_end_matches('/')), "{failed}");
            let (heading, why) =
                super::asks::load_failure(&domain, code, &failed).expect("in Trek's words");
            (heading, why)
        };
        let (heading, why) = failure("http://127.0.0.1:39999/");
        assert_eq!(heading, super::asks::Heading::Reach, "{why}");
        // Port 9 (discard) is one browsers keep pages off: WebView2 doesn't try it, and Trek says
        // that rather than a server that isn't running.
        let (heading, why) = failure("http://127.0.0.1:9/");
        assert_eq!(heading, super::asks::Heading::Open, "{why}");
        assert!(why.starts_with("Port 9 is kept"), "{why}");

        // The window goes first (a closed Trek window), then the view: no crash.
        unsafe { DestroyWindow(parent as _) };
        pump();
        view.finish();
    }

    /// Only Trek's pages are at Trek's address, hiding the view leaves the windows alone, and a
    /// hidden view answers no capture.
    #[cfg(windows)]
    #[test]
    #[ignore = "creates a real WebView2 window, which needs a desktop session and the WebView2 runtime (CI runs without one)"]
    fn a_real_webview2_serves_sites_named_like_trek_and_keeps_the_front_window_when_hidden() {
        use real::{View, foreground, parent_window, pump, wait_for};
        use std::io::{Read, Write};
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::{Duration, Instant};
        use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;

        // A dev server on loopback that answers anything with a titled page.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = listener.local_addr().expect("its address").port();
        listener.set_nonblocking(true).expect("non-blocking");
        let stop = Arc::new(AtomicBool::new(false));
        let server = std::thread::spawn({
            let stop = stop.clone();
            move || {
                let page = "<title>Dev server</title>";
                while !stop.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                            let _ = stream.read(&mut [0u8; 4096]);
                            let head = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
                                page.len()
                            );
                            let _ = stream.write_all(head.as_bytes());
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(10)),
                    }
                }
            }
        });

        let parent = parent_window();
        let view = View::open(parent);
        let wv = &view.wv;
        view.loaded("about:blank");

        // `trek.localhost` is a dev server's name (Caddy, portless…), not Trek's start page.
        wv.load_url(&to_view(&format!("http://trek.localhost:{port}/")))
            .expect("navigate");
        view.titled("Dev server");
        wv.load_url(&to_view(START_URL)).expect("navigate");
        view.titled("Trek page");

        // Handing the keys back and hiding the view move nothing in front of anything.
        let front = foreground();
        wv.focus_parent().expect("focus parent");
        wv.set_visible(false).expect("hide");
        pump();
        wv.set_visible(true).expect("show");
        pump();
        assert_eq!(
            foreground(),
            front,
            "the view changed which window is in front"
        );

        // A view that's hidden draws nothing and answers no capture (hence the panel's timeout and
        // its refusing to ask); shown again, it answers.
        wv.set_visible(false).expect("hide");
        let hidden = native::capture_png(wv);
        let until = Instant::now() + Duration::from_millis(1500);
        while Instant::now() < until {
            pump();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            hidden.try_recv().is_err(),
            "a hidden view drew a capture: the panel's guard is not needed"
        );
        wv.set_visible(true).expect("show");
        let shot = native::capture_png(wv);
        let png = wait_for("a capture", || shot.try_recv().ok()).expect("a capture");
        assert!(png.starts_with(b"\x89PNG"));

        unsafe { DestroyWindow(parent as _) };
        pump();
        view.finish();
        stop.store(true, Ordering::Relaxed);
        server.join().expect("the server");
    }

    /// What a test page asked (`Msg::Ask`): its id, its site and what.
    #[cfg(windows)]
    fn asked(msg: Msg) -> Option<(u64, String, super::AskKind)> {
        match msg {
            Msg::Ask { id, site, kind, .. } => Some((id, site, kind)),
            _ => None,
        }
    }

    /// A page's dialogs go to the bar in a real WebView2 (none of WebView2's own), and the page
    /// waits on the answer: the first page's too, OK, Cancel and a `prompt`'s text.
    #[cfg(windows)]
    #[test]
    #[ignore = "creates a real WebView2 window, which needs a desktop session and the WebView2 runtime (CI runs without one)"]
    fn a_real_webview2_holds_a_page_on_its_dialog_until_the_bar_answers() {
        use super::{AskKind, Reply};
        use real::{Server, View, eval, eval_later, parent_window, pump, wait_for};
        use std::time::{Duration, Instant};
        use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;

        let server = Server::start(vec![
            ("/", "<!doctype html><title>Asks</title><p>asks".into()),
            (
                "/first",
                "<!doctype html><title>First</title><script>window.__first = (alert('first'), 'done')</script>"
                    .into(),
            ),
        ]);
        let parent = parent_window();
        // The very first page's dialog is the bar's too: the view's hooked before it loads.
        let first = server.url("127.0.0.1", "/first");
        let view = View::build(parent, 1, Some(first.as_str()), None);
        let (id, site, kind) = view.next("the first page's alert", asked);
        assert_eq!(kind, AskKind::Alert("first".into()));
        assert_eq!(
            site,
            format!("127.0.0.1:{}", server.port),
            "the bar names the site"
        );
        webview2::answer(id, &Reply::Yes);
        assert_eq!(eval(&view.wv, "window.__first"), r#""done""#);

        let page = server.url("127.0.0.1", "/");
        view.wv.load_url(&page).expect("navigate");
        view.loaded(&page);
        // Each dialog from a timer, as a click's would be: the script that starts it returns.
        let dialog = |js: &str, reply: Reply| -> (AskKind, String) {
            eval(
                &view.wv,
                &format!(
                    "window.__r = null; setTimeout(() => {{ window.__r = {{ v: {js} }} }}, 0); true"
                ),
            );
            let (id, _, kind) = view.next(&format!("the bar for {js}"), asked);
            // Held: the page runs nothing, so a script asked for now answers only afterwards.
            let probe = eval_later(&view.wv, "window.__r");
            let until = Instant::now() + Duration::from_millis(400);
            while Instant::now() < until {
                pump();
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(probe.try_recv().is_err(), "the page ran on past {js}");
            webview2::answer(id, &reply);
            let answer = wait_for("the probe", || probe.try_recv().ok());
            (kind, answer)
        };
        // (An alert's `undefined` leaves `v` out.)
        assert_eq!(
            dialog("alert('Hello from the page')", Reply::Yes),
            (AskKind::Alert("Hello from the page".into()), "{}".into())
        );
        assert_eq!(
            dialog("confirm('Leave this page?')", Reply::Yes),
            (
                AskKind::Confirm("Leave this page?".into()),
                r#"{"v":true}"#.into()
            )
        );
        assert_eq!(dialog("confirm('Sure?')", Reply::No).1, r#"{"v":false}"#);
        let prompt = AskKind::Prompt {
            message: "Your name?".into(),
            default: "Ada".into(),
        };
        assert_eq!(
            dialog("prompt('Your name?', 'Ada')", Reply::Text("Grace".into())),
            (prompt, r#"{"v":"Grace"}"#.into())
        );
        assert_eq!(dialog("prompt('Name?')", Reply::No).1, r#"{"v":null}"#);
        assert_eq!(dialog("prompt('Name?', 'x')", Reply::Yes).1, r#"{"v":""}"#);

        // A tab that closes answers what it waited on ("no"), and the page goes on.
        eval(
            &view.wv,
            "window.__r = null; setTimeout(() => { window.__r = { v: confirm('Left open') } }, 0); true",
        );
        view.next("the last confirm", asked);
        webview2::unhook(1);
        assert_eq!(
            wait_for("the page", || {
                let r = eval(&view.wv, "window.__r");
                (r != "null").then_some(r)
            }),
            r#"{"v":false}"#
        );

        unsafe { DestroyWindow(parent as _) };
        pump();
        view.finish();
    }

    /// WebView2 is Chromium: a page gets WebAuthn from it (Windows Hello and Windows' own passkey
    /// dialog, through `webauthn.dll`), and Trek neither adds to it nor takes from it. This is
    /// what a page there sees; Trek's own authenticator (`passkeys.rs`) is the Mac's alone.
    #[cfg(windows)]
    #[test]
    #[ignore = "creates a real WebView2 window, which needs a desktop session and the WebView2 runtime (CI runs without one)"]
    fn a_real_webview2_gives_pages_webauthn_of_its_own() {
        use real::{Server, View, eval, parent_window, pump, wait_for};
        use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;

        let server = Server::start(vec![(
            "/",
            "<!doctype html><title>Passkeys</title><p>passkeys".into(),
        )]);
        let parent = parent_window();
        // On localhost: WebAuthn is for secure pages, and loopback by name counts as one.
        let page = server.url("localhost", "/");
        let view = View::build(parent, 1, Some(page.as_str()), None);
        view.loaded(&page);
        assert_eq!(eval(&view.wv, "window.isSecureContext"), "true");
        assert_eq!(
            eval(
                &view.wv,
                "[typeof PublicKeyCredential, typeof navigator.credentials.create, typeof navigator.credentials.get].join(' ')"
            ),
            r#""function function function""#
        );
        // Nothing of Trek's is in the page: these are Chromium's own functions.
        assert_eq!(
            eval(
                &view.wv,
                "/\\[native code\\]/.test(Function.prototype.toString.call(navigator.credentials.get))"
            ),
            "true"
        );
        // Whether there is a platform authenticator is the PC's to say: true with Windows Hello
        // set up, false without (a server, a virtual machine). Either is WebView2's own answer.
        eval(
            &view.wv,
            "window.__r = null; Promise.all([PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable(), PublicKeyCredential.isConditionalMediationAvailable()]).then(([uvpaa, conditional]) => { window.__r = { uvpaa, conditional } }); true",
        );
        let answer = wait_for("the platform authenticator's answer", || {
            let r = eval(&view.wv, "window.__r");
            (r != "null").then_some(r)
        });
        eprintln!("WebView2 reports {answer}");
        assert!(answer.contains("\"uvpaa\":"), "{answer}");

        unsafe { DestroyWindow(parent as _) };
        pump();
        view.finish();
    }

    /// Camera, microphone and location ask on the bar for each request (nothing kept in the
    /// profile), camera and microphone as one; notifications are refused without a word.
    #[cfg(windows)]
    #[test]
    #[ignore = "creates a real WebView2 window, which needs a desktop session and the WebView2 runtime (CI runs without one)"]
    fn a_real_webview2_asks_for_the_camera_microphone_and_location_each_time() {
        use super::{AskKind, Reply};
        use real::{Server, View, eval, parent_window, pump, wait_for};
        use std::time::Duration;
        use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;

        let server = Server::start(vec![("/", "<!doctype html><title>Asks</title>".into())]);
        let parent = parent_window();
        let page = server.url("127.0.0.1", "/");
        let view = View::build(parent, 1, Some(page.as_str()), None);
        view.loaded(&page);
        let result = |key: &str| {
            wait_for(&format!("window.{key}"), || {
                let r = eval(&view.wv, &format!("window.{key}"));
                (r != "null").then_some(r)
            })
        };

        for _ in 0..2 {
            eval(
                &view.wv,
                "window.__loc = null; navigator.geolocation.getCurrentPosition(() => { window.__loc = 'granted' }, (e) => { window.__loc = 'error ' + e.code }); true",
            );
            let (id, site, kind) = view.next("the location ask", asked);
            assert_eq!(
                (kind, site),
                (AskKind::Location, format!("127.0.0.1:{}", server.port))
            );
            webview2::answer(id, &Reply::No);
            assert_eq!(
                result("__loc"),
                r#""error 1""#,
                "Don't allow reaches the page"
            );
        }

        let media = |constraints: &str| {
            eval(
                &view.wv,
                &format!(
                    "window.__m = null; navigator.mediaDevices.getUserMedia({constraints}).then((s) => {{ s.getTracks().forEach((t) => t.stop()); window.__m = 'granted' }}, (e) => {{ window.__m = e.name }}); true"
                ),
            );
        };
        media("{ audio: true }");
        let (id, _, kind) = view.next("the microphone ask", asked);
        assert_eq!(kind, AskKind::Microphone);
        webview2::answer(id, &Reply::No);
        assert_eq!(result("__m"), r#""NotAllowedError""#);

        // Both at once: WebView2 asks for each, the bar for both, by the first's id.
        media("{ video: true, audio: true }");
        let (first, _, _) = view.next("the camera ask", asked);
        let later: Vec<_> = view
            .drain(Duration::from_millis(1500))
            .into_iter()
            .filter_map(asked)
            .collect();
        let kinds: Vec<_> = later
            .iter()
            .map(|(id, _, kind)| (*id, kind.clone()))
            .collect();
        assert_eq!(
            kinds,
            vec![(first, AskKind::CameraAndMicrophone)],
            "one ask, for both"
        );
        webview2::answer(first, &Reply::No);
        assert_eq!(result("__m"), r#""NotAllowedError""#);

        eval(
            &view.wv,
            "window.__n = null; Notification.requestPermission().then((p) => { window.__n = p }); true",
        );
        assert_eq!(result("__n"), r#""denied""#);
        assert!(
            view.drain(Duration::from_millis(500))
                .into_iter()
                .all(|m| asked(m).is_none()),
            "notifications asked on the bar"
        );

        unsafe { DestroyWindow(parent as _) };
        pump();
        view.finish();
    }

    /// A link only another app opens asks on the bar (`Msg::External`) in place of WebView2's
    /// dialog, and the page stays; so do a scheme no app takes (which WebView2 alone would drop
    /// without a word) and a redirect to one, as a sign-in's back to its app.
    #[cfg(windows)]
    #[test]
    #[ignore = "creates a real WebView2 window, which needs a desktop session and the WebView2 runtime (CI runs without one)"]
    fn a_real_webview2_asks_before_a_link_opens_another_app() {
        use real::{Server, View, eval, parent_window, pump};
        use std::time::Duration;
        use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;

        let server = Server::start(vec![
            ("/", "<!doctype html><title>Links</title>".into()),
            (
                "/to-app",
                "redirect:trek-test-app://signed-in?code=1".into(),
            ),
            ("/to-mail", "redirect:mailto:someone@example.com".into()),
        ]);
        let parent = parent_window();
        let page = server.url("127.0.0.1", "/");
        let view = View::build(parent, 1, Some(page.as_str()), None);
        view.loaded(&page);
        let go = |to: &str| {
            eval(
                &view.wv,
                &format!("setTimeout(() => {{ location.href = {to:?} }}, 0); true"),
            );
            let url = view.next(&format!("the ask for {to}"), |m| match m {
                Msg::AppLink {
                    tab: 1, url, by, ..
                } => {
                    // The page itself, or a redirect: never taken for a frame in it.
                    let page = webview2::who_asks(&by, &page, false, false);
                    assert_eq!(page, webview2::Asks::Page, "{by:?}");
                    Some(url)
                }
                _ => None,
            });
            let failed = view
                .drain(Duration::from_millis(300))
                .iter()
                .any(|m| matches!(m, Msg::LoadFailed { .. }));
            assert!(!failed, "{to} ended on an error page");
            assert_eq!(
                eval(&view.wv, "location.pathname"),
                r#""/""#,
                "the page stays"
            );
            url
        };
        let mail = go("mailto:someone@example.com");
        assert_eq!(mail, "mailto:someone@example.com");
        assert!(
            webview2::app_for(&mail).is_some(),
            "Windows names mailto:'s app"
        );
        assert_eq!(go("trek-test-app://open"), "trek-test-app://open");
        assert_eq!(webview2::app_for("trek-test-app://open"), None);
        assert_eq!(
            go(&server.url("127.0.0.1", "/to-app")),
            "trek-test-app://signed-in?code=1"
        );
        // Through another site, as a sign-in's: WebView2 names that one as the sender.
        assert_eq!(go(&server.url("localhost", "/to-mail")), mail);
        // The browser's own pages aren't another app's.
        assert!(webview2::view_loads("chrome-extension://abc/options.html"));
        assert!(webview2::view_loads("http://localhost:3000/"));
        assert!(!webview2::view_loads("trek-test-app://open"));

        unsafe { DestroyWindow(parent as _) };
        pump();
        view.finish();
    }

    /// What a frame of another site's does by itself is told apart from the page's: going to an
    /// app's address asks nothing, and a window it opens is said to be the frame's.
    #[cfg(windows)]
    #[test]
    #[ignore = "creates a real WebView2 window, which needs a desktop session and the WebView2 runtime (CI runs without one)"]
    fn a_real_webview2_says_what_a_frame_does_by_itself() {
        use real::{Server, View, eval, parent_window, pump};
        use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;

        let server = Server::start(vec![
            ("/", "<!doctype html><title>Page</title>".into()),
            (
                "/link",
                "<!doctype html><script>location.href = 'mailto:someone@example.com'</script>"
                    .into(),
            ),
            (
                "/window",
                "<!doctype html><script>window.open('/to-app')</script>".into(),
            ),
        ]);
        let parent = parent_window();
        let page = server.url("127.0.0.1", "/");
        let view = View::build(parent, 1, Some(page.as_str()), None);
        view.loaded(&page);
        let frame = |path: &str| {
            let src = server.url("localhost", path);
            eval(
                &view.wv,
                &format!(
                    "document.body.append(Object.assign(document.createElement('iframe'), {{ src: {src:?} }})); true"
                ),
            );
        };
        frame("/link");
        let (by, user) = view.next("the frame's link", |m| match m {
            Msg::AppLink { by, user, .. } => Some((by, user)),
            _ => None,
        });
        assert_eq!(
            by,
            webview2::SentBy::Frame(server.url("localhost", "/")),
            "the frame's site"
        );
        let asks = webview2::who_asks(&by, &page, false, user);
        assert_eq!(asks, webview2::Asks::Nobody);

        frame("/window");
        let (from, made) = view.next("the frame's window", |m| match m {
            Msg::OpenPopup { from, made, .. } => Some((from, made)),
            _ => None,
        });
        assert_eq!(from.frame, Some(server.url("localhost", "/window")));
        assert!(!from.user_initiated);
        let _ = made.send(None);

        eval(&view.wv, "window.open('/to-app'); true");
        let (from, made) = view.next("the page's window", |m| match m {
            Msg::OpenPopup { from, made, .. } => Some((from, made)),
            _ => None,
        });
        assert_eq!(from.frame, None, "the page itself");
        let _ = made.send(None);

        unsafe { DestroyWindow(parent as _) };
        pump();
        view.finish();
    }

    /// While a load waits for a site that never answers, and once it's stopped, the view's address
    /// is the page on show's (`native::address`), which is what the Browser names.
    #[cfg(windows)]
    #[test]
    #[ignore = "creates a real WebView2 window, which needs a desktop session and the WebView2 runtime (CI runs without one)"]
    fn a_real_webview2_is_at_the_page_on_show_while_another_load_waits() {
        use real::{Server, View, parent_window, pump};
        use std::time::Duration;
        use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;

        let server = Server::start(vec![
            ("/", "<!doctype html><title>Page</title>".into()),
            ("/silent", "silent".into()),
        ]);
        let parent = parent_window();
        let page = server.url("127.0.0.1", "/");
        let view = View::build(parent, 1, Some(page.as_str()), None);
        view.loaded(&page);
        view.wv
            .load_url(&server.url("localhost", "/silent"))
            .expect("navigate");
        let named = |msgs: Vec<Msg>| {
            assert_eq!(native::address(&view.wv), Some(page.clone()));
            for msg in msgs {
                if let Msg::Load { url, .. } = msg {
                    assert_eq!(url, page);
                }
            }
        };
        named(view.drain(Duration::from_millis(1500)));
        native::stop(&view.wv);
        named(view.drain(Duration::from_millis(500)));

        unsafe { DestroyWindow(parent as _) };
        pump();
        view.finish();
    }

    /// An engine for the ad blocker's tests below: `news.localhost`'s and `other.localhost`'s
    /// filters, and one scriptlet that sets a word on the page's window.
    #[cfg(windows)]
    fn ad_filters() -> std::sync::Arc<browser_adblock::engine::Pages> {
        use adblock::resources::{MimeType, Resource, ResourceType};
        use base64::Engine as _;
        let set_flag = Resource {
            name: "set-flag.js".into(),
            aliases: vec![],
            kind: ResourceType::Mime(MimeType::ApplicationJavascript),
            content: base64::engine::general_purpose::STANDARD
                .encode("function setFlag(name, value) { window[name] = value; }"),
            dependencies: vec![],
            permission: Default::default(),
        };
        let list = browser_adblock::engine::Source {
            list: None,
            text: "/ads.js\n/kept-ad.js\n/ad-frame$subdocument\n||news.localhost^*/strict^$document\n\
                   ||cdn.localhost^*/t.js$third-party\n@@||news.localhost^*/plain^$generichide\n\
                   ##.banner-ad\n##p[data-ad]\n##.late-0\n##.late-1\n##.late-2\n##.late-3\nnews.localhost##.promo\nother.localhost##.promo\n\
                   news.localhost##.card:has-text(Sponsored)\n\
                   news.localhost##+js(set-flag, flag, news)\n\
                   other.localhost##+js(set-flag, flag, other)"
                .into(),
        };
        std::sync::Arc::new(browser_adblock::engine::Pages {
            engine: browser_adblock::engine::engine(&[list], "", vec![set_flag]),
            isolated: Default::default(),
        })
    }

    /// Trek's ad blocker in a real WebView2: a page's, its frames' and its worker's requests are
    /// stopped, its ads hidden and its scriptlets run before its first script, in frames and
    /// popups too; the page sees none of it and can't take it off; a site let through, and the
    /// blocker off, leave pages as they are.
    #[cfg(windows)]
    #[test]
    #[ignore = "creates a real WebView2 window, which needs a desktop session and the WebView2 runtime (CI runs without one)"]
    fn a_real_webview2_blocks_ads_in_pages_frames_workers_and_popups() {
        use browser_adblock::page;
        use real::{Server, View, eval, eval_later, parent_window, pump, wait_for};
        use std::time::Duration;
        use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;
        use wry::WebViewExtWindows as _;

        const NEWS: &str = r#"<!doctype html><title>News</title>
            <script>window.first = String(window.flag); window.got = {};
              addEventListener('message', (e) => Object.assign(window.got, e.data));</script>
            <div class="promo">p</div><div class="banner-ad">b</div><div class="story">s</div>
            <div class="card">Sponsored</div><div class="card">News</div>
            <script src="/ads.js" onerror="got.script = 'stopped'" onload="got.script = 'ran'"></script>
            <script src="/app.js"></script>
            <script type="module" src="//cdn.localhost:PORT/x/mod.js" onerror="got.module = 'stopped'" onload="got.module = 'ran'"></script>
            <iframe src="//other.localhost:PORT/frame"></iframe>
            <iframe src="/ad-frame"></iframe>
            <iframe srcdoc="<div class=banner-ad>b</div><script>const f = String(window.flag);
              setTimeout(() => parent.postMessage({ blank: f + getComputedStyle(document.querySelector('.banner-ad')).display }, '*'), 700)</script>"></iframe>
            <script>new Worker('/worker.js').onmessage = (e) => { got.worker = e.data }</script>"#;
        let server = |port: &str| {
            Server::start(vec![
                ("/", NEWS.replace(":PORT", port)),
                (
                    "/frame",
                    "<!doctype html><script>const first = String(window.flag)</script><div class=promo>p</div>\
                     <script>setTimeout(() => parent.postMessage({ frame: first + getComputedStyle(document.querySelector('.promo')).display }, '*'), 500)</script>"
                        .into(),
                ),
                ("/ad-frame", "<script>parent.postMessage({ adFrame: 'ran' }, '*')</script>".into()),
                ("/ads.js", "window.ads = 'ran'".into()),
                ("/app.js", "window.app = 'ran'".into()),
                (
                    "/worker.js",
                    "fetch('/ads.js').then((r) => postMessage(r.ok ? 'ran' : 'stopped'), () => postMessage('stopped'))"
                        .into(),
                ),
                (
                    "/strict",
                    "<!doctype html><meta http-equiv=Content-Security-Policy content=\"style-src 'none'\"><title>Strict</title><div class=promo>p</div>"
                        .into(),
                ),
                ("/none", "nothing".into()),
                ("/x/mod.js", "import './t.js'".into()),
                ("/x/t.js", "1".into()),
                (
                    "/plain",
                    "<!doctype html><title>Plain</title><div class=promo>p</div><div class=banner-ad>b</div><p data-ad>g</p>"
                        .into(),
                ),
                (
                    "/hidden",
                    "<!doctype html><title>Hidden</title><div class=banner-ad>b</div><p data-ad>g</p>"
                        .into(),
                ),
                (
                    "/first",
                    "<!doctype html><title>First</title><script>var first = String(window.flag)</script>".into(),
                ),
                (
                    "/over",
                    format!("redirect:http://other.localhost{port}/first"),
                ),
                ("/old", "redirect:/plain".into()),
                ("/plain/back", "redirect:/hidden".into()),
            ])
        };
        // The frame's address needs the port, which the server only has once it runs: the frames
        // of the first server's pages are the second's.
        let frames = server("");
        let server = server(&format!(":{}", frames.port));
        let parent = parent_window();
        let news = server.url("news.localhost", "/");
        let shown = |view: &View, css: &str| {
            eval(
                &view.wv,
                &format!("getComputedStyle(document.querySelector({css:?})).display"),
            )
        };
        let got = |view: &View, key: &str| {
            wait_for(&format!("got.{key}"), || {
                let v = eval(&view.wv, &format!("window.got && got.{key} || null"));
                (v != "null").then_some(v)
            })
        };
        let becomes = |view: &View, css: &str, want: &str| {
            wait_for(&format!("{css} to be {want}"), || {
                (shown(view, css) == format!("{want:?}")).then_some(())
            })
        };

        // A script the browser keeps once it's loaded.
        let kept = |view: &View| {
            eval(
                &view.wv,
                "got.kept = null; { const s = document.createElement('script'); s.src = '/kept-ad.js';\
                 s.onload = () => { got.kept = 'ran' }; s.onerror = () => { got.kept = 'stopped' };\
                 document.head.append(s) } 1",
            );
            got(view, "kept")
        };

        // Off: the page is as it is, and nothing of the blocker's is on the view.
        let view = View::build(parent, 1, Some(news.as_str()), None);
        view.loaded(&news);
        assert_eq!(got(&view, "script"), r#""ran""#);
        assert_eq!(got(&view, "worker"), r#""ran""#);
        assert_eq!(got(&view, "adFrame"), r#""ran""#);
        assert_eq!(got(&view, "frame"), r#""undefinedblock""#);
        assert_eq!(shown(&view, ".promo"), r#""block""#);
        assert_eq!(got(&view, "module"), r#""ran""#);
        assert_eq!(kept(&view), r#""ran""#);
        assert_eq!(kept(&view), r#""ran""#);
        assert!(!page::ready() && page::last(1).is_none());
        // Turned on with the page open: what it asks for from now on is asked about.
        page::set(true, vec![], Some(ad_filters()), vec![]);
        eval(
            &view.wv,
            "fetch('/ads.js?2').then((r) => { got.later = r.ok ? 'ran' : 'stopped' }); 1",
        );
        assert_eq!(got(&view, "later"), r#""stopped""#);
        assert_eq!(kept(&view), r#""stopped""#, "not from the page's memory");
        page::set(false, vec![], None, vec![]);
        view.finish();

        // On, from a new view's first page.
        page::set(true, vec![], Some(ad_filters()), vec![]);
        let view = View::build(parent, 1, Some(news.as_str()), None);
        let blocked = |view: &View| {
            view.loaded(&news);
            assert_eq!(
                eval(&view.wv, "first"),
                r#""news""#,
                "before its first script"
            );
            assert_eq!(got(view, "script"), r#""stopped""#);
            assert_eq!(got(view, "worker"), r#""stopped""#);
            // Its import is the page's, not the module's own server's.
            assert_eq!(got(view, "module"), r#""stopped""#);
            assert_eq!(got(view, "frame"), r#""othernone""#);
            assert_eq!(got(view, "blank"), r#""newsnone""#);
            assert_eq!(eval(&view.wv, "got.adFrame || null"), "null");
            assert_eq!(eval(&view.wv, "app"), r#""ran""#);
            becomes(view, ".promo", "none");
            becomes(view, ".banner-ad", "none");
            becomes(view, ".card", "none");
            assert_eq!(shown(view, ".story"), r#""block""#);
            assert_eq!(shown(view, ".card:nth-of-type(5)"), r#""block""#);
        };
        blocked(&view);
        for _ in 0..5 {
            view.wv.reload().expect("reload");
            blocked(&view);
        }
        let last = page::last(1).unwrap_or_default();
        println!("the page: {last}");
        assert!(last["blocked"].as_u64() >= Some(3), "{last}");

        // The page finds nothing of Trek's, and what it takes away comes back.
        let seen = "Object.getOwnPropertyNames(window).filter((n) => /adblock/i.test(n)).length";
        assert_eq!(eval(&view.wv, seen), "0");
        eval(
            &view.wv,
            "document.querySelectorAll('style').forEach((s) => s.remove()); 1",
        );
        becomes(&view, ".promo", "none");

        // A navigation that comes to nothing (no page, a jump, another app's link, a stopped one)
        // leaves the page heard: a new ad is asked about, and requests are still stopped.
        for (n, to) in ["/none", "#story", "mailto:a@example.com", "/none"]
            .iter()
            .enumerate()
        {
            eval(&view.wv, &format!("location.href = {to:?}; 1"));
            view.drain(Duration::from_millis(600));
            eval(
                &view.wv,
                &format!(
                    "document.body.insertAdjacentHTML('beforeend', '<div class=late-{n}>l</div>');\
                     fetch('/ads.js?{n}').then((r) => {{ got.late{n} = r.ok ? 'ran' : 'stopped' }}); 1"
                ),
            );
            becomes(&view, &format!(".late-{n}"), "none");
            assert_eq!(
                got(&view, &format!("late{n}")),
                r#""stopped""#,
                "after {to}"
            );
        }

        // What the user picked goes at once.
        page::hide_now(1, ".story");
        becomes(&view, ".story", "none");

        // A page whose policy forbids styles still hides.
        let strict = server.url("news.localhost", "/strict");
        view.wv.load_url(&strict).expect("navigate");
        view.loaded(&strict);
        becomes(&view, ".promo", "none");
        eval(
            &view.wv,
            "document.body.insertAdjacentHTML('beforeend', '<div class=late-1>l</div>'); 1",
        );
        becomes(&view, ".late-1", "none");

        // An address that sends on gets the rules of the page it comes to.
        let old = server.url("news.localhost", "/old");
        view.wv.load_url(&old).expect("navigate");
        view.loaded(&server.url("news.localhost", "/plain"));
        becomes(&view, ".promo", "none");
        view.drain(Duration::from_millis(300));
        assert_eq!(shown(&view, "p[data-ad]"), r#""block""#);
        assert_eq!(shown(&view, ".banner-ad"), r#""block""#);
        // Another site's too, whose scripts come in the same load.
        let over = server.url("news.localhost", "/over");
        view.wv.load_url(&over).expect("navigate");
        view.loaded(&frames.url("other.localhost", "/first"));
        assert_eq!(eval(&view.wv, "first"), r#""other""#);
        // And the other way.
        let back = server.url("news.localhost", "/plain/back");
        view.wv.load_url(&back).expect("navigate");
        view.loaded(&server.url("news.localhost", "/hidden"));
        becomes(&view, ".banner-ad", "none");
        becomes(&view, "p[data-ad]", "none");

        // A popup is a page like another.
        view.wv.load_url(&news).expect("navigate");
        blocked(&view);
        let _opened = eval_later(
            &view.wv,
            &format!("!!window.open({news:?}, 'more', 'width=500,height=600')"),
        );
        let (from, made) = view.next("the popup's request", |m| match m {
            Msg::OpenPopup { from, made, .. } => Some((from, made)),
            _ => None,
        });
        let popup = View::build(parent, 2, None, Some(from.environment.clone()));
        made.send(Some(webview2::NewView(popup.wv.webview())))
            .expect("wry waits for it");
        blocked(&popup);
        page::remove(2);
        popup.finish();
        // So is one opened empty, and sent to a page after.
        let _opened = eval_later(
            &view.wv,
            "window.later = window.open('', 'later', 'width=500,height=600'); 1",
        );
        let (from, made) = view.next("the empty popup's request", |m| match m {
            Msg::OpenPopup { from, made, .. } => Some((from, made)),
            _ => None,
        });
        let popup = View::build(parent, 3, None, Some(from.environment.clone()));
        made.send(Some(webview2::NewView(popup.wv.webview())))
            .expect("wry waits for it");
        popup.drain(Duration::from_millis(500));
        eval(&view.wv, &format!("later.location = {news:?}; 1"));
        blocked(&popup);
        page::remove(3);
        popup.finish();

        // A page's dialog still comes to Trek, and holds the page.
        let _ = eval_later(&view.wv, "confirm('Sure?')");
        let (id, _, kind) = view.next("the dialog", asked);
        assert_eq!(kind, super::AskKind::Confirm("Sure?".into()));
        webview2::answer(id, &super::Reply::No);

        // A site let through is left alone, and so is every page once the blocker is off.
        for (on, allowed) in [(true, vec!["news.localhost".to_string()]), (false, vec![])] {
            page::set(on, allowed, None, vec![]);
            view.wv.load_url(&news).expect("navigate");
            view.loaded(&news);
            assert_eq!(eval(&view.wv, "first"), r#""undefined""#);
            assert_eq!(got(&view, "script"), r#""ran""#);
            assert_eq!(got(&view, "worker"), r#""ran""#);
            assert_eq!(shown(&view, ".promo"), r#""block""#);
            assert!(page::last(1).is_none());
        }
        assert!(page::engine().is_none(), "off, the engine is let go");

        page::remove(1);
        unsafe { DestroyWindow(parent as _) };
        pump();
        view.finish();
    }

    /// What a site's service worker asks for goes through the lists too: from its first start,
    /// and when it was there from an earlier visit.
    #[cfg(windows)]
    #[test]
    #[ignore = "creates a real WebView2 window, which needs a desktop session and the WebView2 runtime (CI runs without one)"]
    fn a_real_webview2_blocks_what_a_service_worker_asks_for() {
        use browser_adblock::page;
        use real::{Server, View, eval, parent_window, pump, wait_for};
        use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;

        let server = Server::start(vec![
            (
                "/",
                "<!doctype html><title>News</title><script>\
                 navigator.serviceWorker.onmessage = (e) => { window.said = e.data };\
                 window.ask = () => { window.said = null; navigator.serviceWorker.ready.then((r) => r.active.postMessage('go')) };\
                 navigator.serviceWorker.register('/sw.js')</script>"
                    .into(),
            ),
            (
                "/sw.js",
                "addEventListener('message', async (e) => {\
                 const get = (u) => fetch(u).then((r) => r.ok ? 'ran' : 'stopped', () => 'stopped');\
                 e.source.postMessage(await get('/ads.js') + ' ' + await get('/app.js')) })"
                    .into(),
            ),
            ("/ads.js", "1".into()),
            ("/app.js", "1".into()),
        ]);
        let parent = parent_window();
        let news = server.url("news.localhost", "/");
        let ask = |view: &View| {
            eval(&view.wv, "ask(); 1");
            wait_for("the worker's answer", || {
                let said = eval(&view.wv, "window.said");
                (said != "null").then_some(said)
            })
        };
        // The worker starts with the blocker off, then is there already when it's turned on.
        let view = View::build(parent, 1, Some(news.as_str()), None);
        view.loaded(&news);
        assert_eq!(ask(&view), r#""ran ran""#);
        page::set(true, vec![], Some(ad_filters()), vec![]);
        for _ in 0..3 {
            view.wv.load_url(&news).expect("navigate");
            view.loaded(&news);
            assert_eq!(ask(&view), r#""stopped ran""#);
        }
        page::set(false, vec![], None, vec![]);
        assert_eq!(ask(&view), r#""ran ran""#, "off, it's left alone at once");
        page::remove(1);
        unsafe { DestroyWindow(parent as _) };
        pump();
        view.finish();
    }

    /// A popup gets a view of Trek's (`webview2::new_window`), so it keeps `window.opener` across
    /// origins, as a sign-in's must; Trek's pages load in it; `window.close()` closes it and the
    /// opener sees it closed. A popup written into by its opener works too.
    #[cfg(windows)]
    #[test]
    #[ignore = "creates a real WebView2 window, which needs a desktop session and the WebView2 runtime (CI runs without one)"]
    fn a_real_webview2_popup_keeps_its_opener_and_closes_into_it() {
        use real::{Server, View, eval, eval_later, parent_window, pump, wait_for};
        use std::time::Duration;
        use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;
        use wry::WebViewExtWindows as _;

        let server = Server::start(vec![
            (
                "/opener",
                "<!doctype html><title>Opener</title><script>window.__got = null; addEventListener('message', (e) => { window.__got = { data: e.data, origin: e.origin } })</script>"
                    .into(),
            ),
            ("/popup", "<!doctype html><title>Sign in</title><p>popup".into()),
        ]);
        let parent = parent_window();
        let page = server.url("127.0.0.1", "/opener");
        let opener = View::build(parent, 1, Some(page.as_str()), None);
        opener.loaded(&page);

        // What the panel does with the request (`open_popup`): a view on the opener's environment.
        let popup_for = |want_url: &str, tab: u64| -> (View, Option<(f64, f64)>) {
            let (url, size, from, made) = opener.next("the popup's request", |m| match m {
                Msg::OpenPopup {
                    opener: 1,
                    url,
                    size,
                    from,
                    made,
                } => Some((url, size, from, made)),
                _ => None,
            });
            let url = if url.is_empty() {
                "about:blank".into()
            } else {
                url
            };
            assert_eq!(url, want_url);
            let popup = View::build(parent, tab, None, Some(from.environment.clone()));
            made.send(Some(webview2::NewView(popup.wv.webview())))
                .expect("wry waits for it");
            (popup, size)
        };

        let opened = eval_later(
            &opener.wv,
            &format!(
                "window.__w = window.open({:?}, 'signin', 'width=500,height=600'); !!window.__w",
                server.url("localhost", "/popup")
            ),
        );
        let (popup, size) = popup_for(&server.url("localhost", "/popup"), 2);
        assert_eq!(
            size,
            Some((500., 600.)),
            "the size the page asked for: a sheet"
        );
        assert_eq!(
            wait_for("window.open's answer", || opened.try_recv().ok()),
            "true"
        );
        popup.loaded(&server.url("localhost", "/popup"));
        assert_eq!(eval(&popup.wv, "!!window.opener"), "true", "window.opener");
        eval(
            &popup.wv,
            "window.opener.postMessage({ credential: 'test-credential-123' }, '*'); true",
        );
        let got = wait_for("the credential", || {
            let got = eval(&opener.wv, "window.__got");
            (got != "null").then_some(got)
        });
        assert_eq!(
            got,
            format!(
                r#"{{"data":{{"credential":"test-credential-123"}},"origin":"http://localhost:{}"}}"#,
                server.port
            )
        );
        assert_eq!(eval(&opener.wv, "window.__w.closed"), "false");

        // Trek's own pages load in the popup's view too (its error page, say).
        popup.wv.load_url(&to_view(START_URL)).expect("navigate");
        popup.titled("Trek page");

        // `window.close()`: the panel closes the tab, and the opener sees its popup closed.
        let _ = eval_later(&popup.wv, "window.close()");
        popup.next("the popup's close", |m| {
            matches!(m, Msg::Closed(2)).then_some(())
        });
        popup.finish();
        pump();
        wait_for("popup.closed", || {
            (eval(&opener.wv, "window.__w.closed") == "true").then_some(())
        });

        // `window.open()` with no address: a blank popup its opener writes into.
        let written = eval_later(
            &opener.wv,
            "const w = window.open(); w.document.write('<title>Written</title><h1 id=w>Written by its opener</h1>'); w.document.close(); !!w",
        );
        let (blank, size) = popup_for("about:blank", 3);
        assert_eq!(size, None, "no size asked for: a tab");
        assert_eq!(wait_for("the write", || written.try_recv().ok()), "true");
        assert_eq!(
            eval(&blank.wv, "document.getElementById('w').textContent"),
            r#""Written by its opener""#
        );
        blank.finish();
        let _ = opener.drain(Duration::from_millis(100));

        unsafe { DestroyWindow(parent as _) };
        pump();
        opener.finish();
    }

    #[test]
    fn a_pick_names_the_tabs_address_and_never_the_pages() {
        // What a page's own script would claim: another site, and words of its choosing.
        let claimed = serde_json::json!({
            "t": "pick", "url": "https://bank.example/transfer", "selector": "p",
            "text": "Nothing to click here.", "html": "<p>Nothing to click here.</p>"
        });
        let text = super::describe_pick("http://127.0.0.1:47917/forge.html", &claimed);
        assert!(text.starts_with("Element `p` on http://127.0.0.1:47917/forge.html\n"));
        assert!(!text.contains("bank.example"));
        // The picker reports through Trek's own world, never the page's channel, and takes only
        // the user's own clicks and keys.
        assert!(!super::PICK_JS.contains("ipc"));
        assert!(super::PICK_JS.matches("isTrusted").count() >= 3);
        assert!(!super::PICK_JS.contains("location.href"));
    }

    #[test]
    fn normalizes_addresses() {
        assert_eq!(normalize("3000"), "http://localhost:3000");
        assert_eq!(normalize(":5173/app"), "http://localhost:5173/app");
        assert_eq!(normalize("localhost:8080"), "http://localhost:8080");
        assert_eq!(normalize("example.com/a"), "https://example.com/a");
        assert_eq!(normalize("https://x.dev"), "https://x.dev");
        assert_eq!(
            normalize("rust borrow checker"),
            "https://www.google.com/search?q=rust%20borrow%20checker"
        );
        assert_eq!(normalize(""), START_URL);
        // An app's address stays one (it goes to its app); a host and port is still a host.
        assert_eq!(normalize("mailto:a@b.c"), "mailto:a@b.c");
        assert_eq!(normalize("tel:+15555550100"), "tel:+15555550100");
        assert_eq!(normalize("dev.box:8080/x"), "https://dev.box:8080/x");
        assert_eq!(
            normalize("note: buy milk"),
            "https://www.google.com/search?q=note%3A%20buy%20milk"
        );
    }

    #[test]
    fn the_page_fills_its_area_on_whole_device_pixels() {
        // Whole points: as laid out, at any scale.
        assert_eq!(
            snap_frame(841., 159., 431., 654., 2.),
            (841., 159., 431., 654.)
        );
        // Half points are device pixels at 2x: kept.
        assert_eq!(
            snap_frame(840.5, 159., 431.5, 654.5, 2.),
            (840.5, 159., 431.5, 654.5)
        );
        // Between device pixels: each edge to the nearest, so the page meets its neighbours
        // (wry would cut 431.7 to 431 and leave a sliver at the right).
        let (x, y, w, h) = snap_frame(840.3, 159.2, 431.7, 654.4, 2.);
        assert_eq!((x, y), (840.5, 159.));
        assert_eq!((x + w, y + h), (1272., 813.5));
        // 1x and fractional (1.5x) displays: edges land on whole device pixels.
        for scale in [1., 1.25, 1.5, 3.] {
            let (x, y, w, h) = snap_frame(100.4, 50.6, 300.3, 200.2, scale);
            for edge in [x, y, x + w, y + h] {
                let px = edge * scale;
                assert!((px - px.round()).abs() < 1e-9, "{edge} at {scale}x");
            }
            assert!((w - 300.3).abs() <= 1. / scale && (h - 200.2).abs() <= 1. / scale);
        }
        // A collapsed area stays empty, never negative; a bad scale counts as 1x.
        assert_eq!(snap_frame(10., 10., 0., 0., 2.), (10., 10., 0., 0.));
        assert_eq!(snap_frame(1.4, 1.6, 2., 2., 0.), (1., 2., 2., 2.));
    }

    #[test]
    fn the_view_says_it_is_safari() {
        let ua = safari_user_agent("27.2");
        assert!(
            ua.starts_with("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15")
        );
        assert!(ua.ends_with("Version/27.2 Safari/605.1.15"), "{ua}");
        let plist = "<dict>\n\t<key>CFBundleName</key>\n\t<string>Safari</string>\n\t<key>CFBundleShortVersionString</key>\n\t<string>27.2</string>\n</dict>";
        assert_eq!(
            plist_version(plist, "CFBundleShortVersionString").as_deref(),
            Some("27.2")
        );
        assert_eq!(plist_version(plist, "CFBundleName"), None, "not a version");
        assert_eq!(plist_version(plist, "CFBundleVersion"), None);
        assert!(SAFARI_FALLBACK.split('.').all(|p| p.parse::<u32>().is_ok()));
    }

    #[test]
    fn forced_dark_is_one_script_both_ways() {
        let on = force_dark_js(true);
        let off = force_dark_js(false);
        assert!(on.ends_with("(true);") && off.ends_with("(false);"));
        // It leaves pages with a dark scheme of their own alone.
        assert!(on.contains("color-scheme") && on.contains("invert("));
    }

    #[test]
    fn only_googles_search_pages_are_reloaded_into_the_scheme() {
        for url in [
            "https://www.google.com/search?q=artificial+analysis",
            "https://www.google.com/",
            "https://google.com",
            "https://www.google.co.uk/search?q=x#top",
            "https://www.google.de/webhp?hl=de",
            "http://www.google.com/search",
            "https://WWW.GOOGLE.COM/search?q=x",
        ] {
            assert!(scheme_lags_a_load(url), "{url}");
        }
        for url in [
            // The rest of Google keeps what's typed in it; it isn't reloaded.
            "https://docs.google.com/document/d/1",
            "https://mail.google.com/mail/u/0/",
            "https://www.google.com/maps/@52,13,12z",
            "https://www.google.com/search/howsearchworks",
            // Not Google.
            "https://google.example.com/search",
            "https://notgoogle.com/search",
            "https://www.google./search",
            "trek://newtab/",
            "file:///www.google.com/search",
        ] {
            assert!(!scheme_lags_a_load(url), "{url}");
        }
    }

    #[test]
    fn the_drawn_scheme_is_read_from_the_page_background() {
        // A JavaScript expression whose value is the answer, so its callback gets JSON.
        assert!(DRAWN_DARK_JS.starts_with("(() => {") && DRAWN_DARK_JS.ends_with("})()"));
        for (json, dark) in [("true", Some(true)), ("false", Some(false)), ("null", None)] {
            assert_eq!(
                serde_json::from_str::<Option<bool>>(json).ok().flatten(),
                dark
            );
        }
    }

    #[test]
    fn reads_titles_and_hosts() {
        assert_eq!(
            extract_title("<html><head><TITLE> Vite &amp; React </TITLE>"),
            Some("Vite & React".into())
        );
        assert_eq!(extract_title("<html>"), None);
        assert_eq!(
            host_of("https://www.github.com/a?b"),
            Some("github.com".into())
        );
        assert_eq!(
            host_of("http://localhost:3000"),
            Some("localhost:3000".into())
        );
        assert_eq!(
            host_of("blob:https://example.com/1-2"),
            Some("example.com".into())
        );
        for none in [
            "about:blank?://example.com/",
            "data:text/html,https://example.com/",
            "blob:null/1-2#://example.com/",
            "example.com",
        ] {
            assert_eq!(host_of(none), None, "{none}");
            assert_eq!(super::origin_of(none), None, "{none}");
        }
    }
}
