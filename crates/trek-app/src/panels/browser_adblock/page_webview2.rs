//! Trek's ad blocker in the Browser's pages on Windows: `page.rs`'s work, over WebView2.
//!
//! - **The lists' network filters.** WebView2 asks about each request before it's sent
//!   (`WebResourceRequested`): the page's, its frames' in whatever process they run, its workers',
//!   and the shared workers' of any page. Brave's engine answers here, on the views' thread, in
//!   a fraction of a millisecond (docs/PERFORMANCE.md). What a site's service worker asks for is asked over the DevTools
//!   protocol instead (`Fetch`), since WebView2 leaves out a worker kept from an earlier visit.
//! - **The page's own scripts**, as on the other systems: uBlock Origin's scriptlets for the site
//!   in the page's world, and Trek's cosmetic script (`cosmetic.js`) in a world of its own that
//!   the page can't see. A frame gets its own site's.
//!
//! **Scripts before the page's first.** Chromium holds back what a DevTools session says to a page
//! from the moment the page starts to go elsewhere until it's there, too late for scripts that
//! must run first (WebView2's own `AddScriptToExecuteOnDocumentCreated` waits the same way). A
//! session attached meanwhile isn't held back. So each page gets a session of its own as it
//! starts to load, its document's request waits until the scripts are set there (`LONGEST` at
//! most), and the last page's session, with its scripts, goes.
//!
//! The cosmetic script asks Trek for the lists' generic hiding. It doesn't call Trek: Trek waits
//! on a promise in the script's own world (`listen`), so there's no function or message a page
//! could find, and `Runtime.enable`, which pages can notice, isn't used.
//!
//! While the blocker is off nothing of this is on any view, and the engine is let go.
//!
//! Everything here is the views' thread's. `STATE` is never held over a call to WebView2.

use super::engine::{self, Verdict};
use super::webkit::List;
use crate::panels::browser::{cdp_in, from_view, is_app_link};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    ContentLoadingEventHandler, CreateCoreWebView2ControllerCompletedHandler,
    DevToolsProtocolEventReceivedEventHandler, ExecuteScriptCompletedHandler,
    NavigationCompletedEventHandler, NavigationStartingEventHandler,
    WebResourceRequestedEventHandler,
};
use windows_61::Win32::Foundation::HWND;
use windows_61::Win32::System::Com::IStream;
use windows_61::Win32::UI::Shell::SHCreateMemStream;
use windows_61::core::{HSTRING, Interface as _, PWSTR, w};
use wry::WebViewExtWindows as _;

/// The script world Trek's cosmetic script runs in.
const WORLD: &str = "TrekAdblock";
const COSMETIC_JS: &str = include_str!("cosmetic.js");

/// How `cosmetic.js` asks Trek here: its questions wait until Trek, which holds the promise
/// `__trekAdblockNext` gave it, has one, and come back answered in Trek's next call. A blank
/// frame's go through the page it's in.
const ASK_JS: &str = r#"(() => {
  if (globalThis.__trekAdblockNext) return;
  if (location.protocol === 'about:') {
    try {
      const above = parent !== globalThis && parent.__trekAdblockAsk;
      if (above) { globalThis.__trekAdblockAsk = above; return; }
    } catch {}
  }
  const queue = [];
  let asked = null;
  let waiting = null;
  const give = () => {
    if (!waiting || (!asked && !queue.length)) return;
    asked = asked || queue.shift();
    const next = waiting;
    waiting = null;
    next(asked.message);
  };
  globalThis.__trekAdblockAsk = (message) => new Promise((done) => {
    queue.push({ message: JSON.stringify(message), done });
    give();
  });
  // With an answer to the last question; without one, that question comes again.
  globalThis.__trekAdblockNext = (...answer) => {
    if (asked && answer.length) {
      const { done } = asked;
      asked = null;
      done(answer[0]);
    }
    return new Promise((next) => { waiting = next; give(); });
  };
})();
"#;

/// The host whose page a document is, for the scripts to compare: its own, or for a blank frame
/// (`about:blank`, `srcdoc`) that of the page it's in.
const HOST_JS: &str = r#"(() => {
  if (location.host) return location.host;
  const above = location.protocol === 'about:' && location.ancestorOrigins[0];
  try { return above ? new URL(above).host : ''; } catch { return ''; }
})()"#;

/// The host a new window's blank page is of, in `HOST_JS`'s place: the opener's.
const BLANK_HOST_JS: &str = r#"(location.href === 'about:blank' && self === top
  ? self.origin.split('//')[1] : '')"#;

/// What a page's session attaches to by itself: its frames in other processes, before their
/// documents, and its site's service worker, each held until its scripts are set (`attached`). Its
/// workers too, only to let them go: in a popup Chromium holds them even when they're left out.
const ATTACH: &str = r#"{"autoAttach":true,"waitForDebuggerOnStart":true,"flatten":true,"filter":[{"type":"iframe"},{"type":"service_worker"},{"type":"worker"},{"exclude":true}]}"#;

/// A document's request waits for its scripts at most this long.
const LONGEST: Duration = Duration::from_millis(1500);

/// The times kept of a page's requests (`last`).
const TIMES: usize = 4096;

/// What a page's session was set up with.
#[derive(Default)]
struct Session {
    id: String,
    /// Its scripts are set: documents needn't wait.
    ready: bool,
    /// The hosts whose scripts it has, or (`false`) is being given.
    hosts: HashMap<String, bool>,
    /// Those scripts, for a frame's session that comes later.
    scripts: Vec<Script>,
    /// The sessions of its frames in other processes, and theirs.
    frames: Vec<String>,
    workers: Vec<String>,
    /// Its page's document came with it there, and is listened to.
    heard: bool,
}

#[derive(Clone)]
struct Script {
    source: String,
    /// In Trek's world, not the page's.
    isolated: bool,
}

/// A document's request, waiting for its scripts.
struct Held {
    /// The page load it's part of (`Tab::load`), and the host it waits for.
    load: u64,
    host: String,
    until: Instant,
    deferral: ICoreWebView2Deferral,
}

/// What's on a view while the blocker is on.
struct Hooks {
    navigation: i64,
    loading: i64,
    navigated: i64,
    frame_navigation: i64,
    request: i64,
    events: Vec<(ICoreWebView2DevToolsProtocolEventReceiver, i64)>,
}

struct Tab {
    webview: ICoreWebView2,
    hooks: Option<Hooks>,
    /// The page it shows, or is going to (WebView2's form of the address).
    url: String,
    /// Goes up with each page it goes to.
    load: u64,
    /// WebView2's own number of that navigation.
    navigation: u64,
    /// That navigation's document came; or it ended without one, and the page there before stays.
    came: bool,
    stayed: bool,
    /// The page's DevTools target, once known.
    target: Option<String>,
    session: Option<Session>,
    /// The session of the page before, until this one's scripts are set.
    before: Option<String>,
    held: Vec<Held>,
    counts: Counts,
}

/// What a page's requests came to.
#[derive(Default)]
struct Counts {
    page: Value,
    requests: usize,
    blocked: usize,
    stand_ins: usize,
    service_worker: usize,
    /// How long the answers took, in microseconds, and the engine's part of that together.
    took: Vec<u32>,
    engine: Duration,
}

type Answered = async_channel::Sender<Result<String, String>>;

#[derive(Default)]
struct State {
    on: bool,
    /// Sites let through (`site_of`).
    allowed: Vec<String>,
    engine: Option<Arc<engine::Pages>>,
    tabs: HashMap<u64, Tab>,
    /// Scripts to evaluate once there's a view to borrow an environment from (`evaluate`).
    waiting: Vec<(String, Answered)>,
    /// The timer that lets documents go after `LONGEST`, while any wait.
    timer: usize,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with_borrow_mut(f)
}

/// `f` on tab `tab`, if it's there.
fn on_tab<R>(tab: u64, f: impl FnOnce(&mut Tab) -> R) -> Option<R> {
    with(|s| s.tabs.get_mut(&tab).map(f))
}

/// A string WebView2 hands back through `get` ("" when it gives none).
fn text(get: impl FnOnce(*mut PWSTR) -> windows_61::core::Result<()>) -> String {
    let mut s = PWSTR::null();
    match get(&mut s) {
        Ok(()) => webview2_com::take_pwstr(s),
        Err(_) => String::new(),
    }
}

/// Whether the blocker is on and has its engine.
pub fn ready() -> bool {
    with(|s| s.on && s.engine.is_some())
}

/// The engine, for the driver.
pub fn engine() -> Option<Arc<engine::Pages>> {
    with(|s| s.engine.clone())
}

/// What the blocker works with now: on or off, the sites let through, the engine (`None`: the one
/// it has). Every view is asked about its requests from here on, or no more; pages' scripts
/// follow from their next load. Off, the engine is let go.
pub fn set(on: bool, allowed: Vec<String>, engine: Option<Arc<engine::Pages>>, _: Vec<List>) {
    let (hook, more, tabs, _old) = with(|s| {
        // Something is blocked that wasn't: begun, other lists, or a site no longer let through.
        let kept = s.allowed.iter().all(|site| allowed.contains(site));
        let more = on && (!s.on || engine.is_some() || !kept);
        s.on = on;
        s.allowed = allowed;
        let old = match engine {
            _ if !on => s.engine.take(),
            Some(engine) => s.engine.replace(engine),
            None => None,
        };
        let tabs: Vec<u64> = s.tabs.keys().copied().collect();
        (on && s.engine.is_some(), more, tabs, old)
    });
    for tab in tabs {
        if hook {
            self::hook(tab);
            if more {
                forget_loaded(tab);
            }
        } else {
            unhook(tab)
        }
    }
}

/// Have tab `tab`'s page process forget the scripts and pictures it keeps in memory: it takes
/// them from there without asking, those loaded before they were blocked too. (Turning the cache
/// off empties it; it goes straight on again.)
fn forget_loaded(tab: u64) {
    if let Some(webview) = on_tab(tab, |t| t.webview.clone()) {
        for off in [true, false] {
            let params = json!({ "cacheDisabled": off }).to_string();
            cdp_in(
                &webview,
                None,
                "Network.setCacheDisabled",
                params,
                Box::new(|_| {}),
            );
        }
    }
}

/// Give tab `tab`'s view (`wv`) the blocker, before its first page.
pub fn install(wv: &wry::WebView, tab: u64) {
    let webview = wv.webview();
    let waiting = with(|s| {
        s.tabs.insert(
            tab,
            Tab {
                webview: webview.clone(),
                hooks: None,
                url: String::new(),
                load: 0,
                navigation: 0,
                came: false,
                stayed: false,
                target: None,
                session: None,
                before: None,
                held: vec![],
                counts: Counts::default(),
            },
        );
        std::mem::take(&mut s.waiting)
    });
    if ready() {
        hook(tab);
    }
    for (script, tx) in waiting {
        evaluate_beside(&webview, script, tx);
    }
}

/// Tab `tab` is gone.
pub fn remove(tab: u64) {
    unhook(tab);
    with(|s| s.tabs.remove(&tab));
}

/// Whether DevTools session `session` is one of the blocker's: its frames aren't Browser use's
/// (`browser/frames.rs`).
pub fn owns(session: &str) -> bool {
    !session.is_empty() && with(|s| s.tabs.values().any(|t| t.has(session)))
}

impl Tab {
    /// The document that makes a request, by what the request says (its `Referer`, its `Origin`):
    /// the first that names the page or one of its frames, else the page. A `Referer` may name
    /// the style sheet or module that asked, wherever that's from.
    fn document<'a, const N: usize>(&'a self, says: [&'a String; N]) -> &'a String {
        let page = host_of(&self.url);
        let ours = |said: &&String| {
            host_of(said).is_some_and(|host| {
                let session = self.session.as_ref();
                Some(&host) == page.as_ref() || session.is_some_and(|s| s.hosts.contains_key(&host))
            })
        };
        says.into_iter().find(ours).unwrap_or(&self.url)
    }

    fn has(&self, session: &str) -> bool {
        self.before.as_deref() == Some(session)
            || self.session.as_ref().is_some_and(|s| s.has(session))
    }
}

impl Session {
    fn has(&self, session: &str) -> bool {
        let mut all = Some(&self.id)
            .into_iter()
            .chain(&self.frames)
            .chain(&self.workers);
        // "" is the view's own session, which is Browser use's too.
        !session.is_empty() && all.any(|s| s == session)
    }
}

/// Have WebView2 ask Trek about tab `tab`'s requests, and say where it goes.
fn hook(tab: u64) {
    let Some(webview) = on_tab(tab, |t| t.hooks.is_none().then(|| t.webview.clone())).flatten()
    else {
        return;
    };
    let mut hooks = Hooks {
        navigation: 0,
        loading: 0,
        navigated: 0,
        frame_navigation: 0,
        request: 0,
        events: vec![],
    };
    let going = NavigationStartingEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            navigating(tab, &args)?;
        }
        Ok(())
    }));
    let loading = ContentLoadingEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            let mut navigation = 0u64;
            // SAFETY: the event's own arguments, on the thread it's raised on.
            unsafe { args.NavigationId(&mut navigation)? };
            on_tab(tab, |t| t.came |= t.navigation == navigation);
        }
        Ok(())
    }));
    let gone = NavigationCompletedEventHandler::create(Box::new(move |webview, args| {
        if let (Some(webview), Some(args)) = (webview, args) {
            let mut navigation = 0u64;
            // SAFETY: the event's own arguments, on the thread it's raised on.
            unsafe { args.NavigationId(&mut navigation)? };
            navigated(tab, &webview, navigation);
        }
        Ok(())
    }));
    let frame_going = NavigationStartingEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            // SAFETY: the event's own arguments, on the thread it's raised on.
            let url = text(|p| unsafe { args.Uri(p) });
            // As early as can be: its document's request comes next, and waits for them.
            if blocked_on(tab) {
                scripts_for(tab, &url);
            }
        }
        Ok(())
    }));
    let asked = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            requested(tab, &args)?;
        }
        Ok(())
    }));
    // SAFETY: COM calls on the view's own thread, which WebView2 calls the handlers back on; an
    // older runtime without an interface answers with an error.
    unsafe {
        let _ = webview.add_NavigationStarting(&going, &mut hooks.navigation);
        let _ = webview.add_ContentLoading(&loading, &mut hooks.loading);
        let _ = webview.add_NavigationCompleted(&gone, &mut hooks.navigated);
        let _ = webview.add_FrameNavigationStarting(&frame_going, &mut hooks.frame_navigation);
        let _ = webview.add_WebResourceRequested(&asked, &mut hooks.request);
        let filtered = match webview.cast::<ICoreWebView2_22>() {
            Ok(webview) => webview.AddWebResourceRequestedFilterWithRequestSourceKinds(
                w!("*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                KINDS,
            ),
            // An older runtime: the page's own requests, and those of frames in its process.
            Err(_) => webview
                .AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL),
        };
        if let Err(e) = filtered {
            tracing::warn!("adblock: WebView2 won't ask about tab {tab}'s requests: {e}");
        }
    }
    type Heard = fn(u64, &ICoreWebView2, String, Value);
    let events: [(&str, Heard); 4] = [
        ("Target.attachedToTarget", attached),
        ("Target.detachedFromTarget", detached),
        ("Page.frameNavigated", frame_came),
        ("Fetch.requestPaused", worker_asked),
    ];
    for (event, heard) in events {
        let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(
            // The view comes with the event: a handler that held it would keep it from going.
            move |webview, args| {
                let (Some(webview), Some(args)) = (webview, args) else {
                    return Ok(());
                };
                // SAFETY: the event's own arguments, on the view's thread, during the event.
                let said = text(|p| unsafe { args.ParameterObjectAsJson(p) });
                let on = args
                    .cast::<ICoreWebView2DevToolsProtocolEventReceivedEventArgs2>()
                    .map(|a| text(|p| unsafe { a.SessionId(p) }))
                    .unwrap_or_default();
                if let Ok(said) = serde_json::from_str(&said) {
                    heard(tab, &webview, on, said);
                }
                Ok(())
            },
        ));
        let mut token = 0i64;
        // SAFETY: as above.
        unsafe {
            if let Ok(receiver) = webview.GetDevToolsProtocolEventReceiver(&HSTRING::from(event))
                && receiver
                    .add_DevToolsProtocolEventReceived(&handler, &mut token)
                    .is_ok()
            {
                hooks.events.push((receiver, token));
            }
        }
    }
    // The page there already has its requests asked about, if no scripts until its next load.
    // SAFETY: as above.
    let url = text(|p| unsafe { webview.Source(p) });
    on_tab(tab, |t| {
        t.hooks = Some(hooks);
        t.url = url;
    });
}

/// Whose requests WebView2 asks about: a view's documents' (its frames' and dedicated workers'
/// too), and shared workers' (which every view hears, whichever page they're of).
const KINDS: COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS =
    COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS(
        COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_DOCUMENT.0
            | COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_SHARED_WORKER.0,
    );

/// Take everything of the blocker's off tab `tab`'s view.
fn unhook(tab: u64) {
    let gone = on_tab(tab, |t| {
        let hooks = t.hooks.take()?;
        let sessions: Vec<String> = t
            .session
            .take()
            .map(|s| s.id)
            .into_iter()
            .chain(t.before.take())
            .collect();
        t.load += 1;
        t.counts = Counts::default();
        Some((
            t.webview.clone(),
            hooks,
            sessions,
            std::mem::take(&mut t.held),
        ))
    });
    let Some((webview, hooks, sessions, held)) = gone.flatten() else {
        return;
    };
    // SAFETY: COM calls on the view's own thread; a view that has gone answers with an error.
    unsafe {
        let _ = webview.remove_NavigationStarting(hooks.navigation);
        let _ = webview.remove_ContentLoading(hooks.loading);
        let _ = webview.remove_NavigationCompleted(hooks.navigated);
        let _ = webview.remove_FrameNavigationStarting(hooks.frame_navigation);
        let _ = webview.remove_WebResourceRequested(hooks.request);
        let _ = match webview.cast::<ICoreWebView2_22>() {
            Ok(webview) => webview.RemoveWebResourceRequestedFilterWithRequestSourceKinds(
                w!("*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                KINDS,
            ),
            Err(_) => webview
                .RemoveWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL),
        };
        for (receiver, token) in hooks.events {
            let _ = receiver.remove_DevToolsProtocolEventReceived(token);
        }
    }
    let_go(held);
    for id in sessions {
        detach(&webview, id);
    }
}

fn detach(webview: &ICoreWebView2, session: String) {
    // One that was never attached.
    if session.is_empty() {
        return;
    }
    let params = json!({ "sessionId": session }).to_string();
    cdp_in(
        webview,
        None,
        "Target.detachFromTarget",
        params,
        Box::new(|_| {}),
    );
}

/// Detach `session`, which `on` attached to by itself.
fn detach_under(webview: &ICoreWebView2, on: &str, session: &str) {
    let params = json!({ "sessionId": session }).to_string();
    call(webview, on, "Target.detachFromTarget", params);
}

fn let_go(held: Vec<Held>) {
    for h in held {
        // SAFETY: a deferral of this thread's, completed once.
        let _ = unsafe { h.deferral.Complete() };
    }
}

/// The page address `url` without its fragment, as a request has it.
fn without_fragment(url: &str) -> &str {
    url.split('#').next().unwrap_or(url)
}

/// The host of a web page's address, with its port, as `location.host` has it.
fn host_of(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

impl State {
    /// Whether the page at `url` (WebView2's form) is blocked on.
    fn blocks(&self, url: &str) -> bool {
        super::blocks(self.on, &self.allowed, &from_view(url.to_string()))
    }
}

/// Whether the page tab `tab` shows, or is going to, is blocked on.
fn blocked_on(tab: u64) -> bool {
    with(|s| s.tabs.get(&tab).is_some_and(|t| s.blocks(&t.url)))
}

/// Tab `tab`'s view starts to go to a page: a session for it, with its site's scripts, unless
/// ads are allowed there.
fn navigating(
    tab: u64,
    args: &ICoreWebView2NavigationStartingEventArgs,
) -> windows_61::core::Result<()> {
    // SAFETY: the event's own arguments, on the thread it's raised on.
    let url = text(|p| unsafe { args.Uri(p) });
    let mut cancelled = windows_61::core::BOOL::default();
    // SAFETY: as above.
    if unsafe { args.Cancel(&mut cancelled) }.is_ok() && cancelled.as_bool() {
        return Ok(());
    }
    // The page stays, and another app opens.
    if is_app_link(&url) {
        return Ok(());
    }
    // A redirect goes on within the load, maybe to another site.
    let mut redirected = windows_61::core::BOOL::default();
    let mut navigation = 0u64;
    // SAFETY: as above.
    unsafe {
        let _ = args.IsRedirected(&mut redirected);
        let _ = args.NavigationId(&mut navigation);
    }
    let blocks = with(|s| s.blocks(&url));
    let started = Instant::now();
    let going = on_tab(tab, |t| {
        t.url = url.clone();
        // The load goes on in the session it has. What another address of the same site hides,
        // the script asks (`page` in `engine::answer`).
        if blocks && redirected.as_bool() && t.session.is_some() {
            t.counts.page["url"] = json!(url);
            return None;
        }
        t.load += 1;
        t.navigation = navigation;
        t.came = false;
        t.stayed = false;
        t.counts = Counts::default();
        // The page it leaves keeps its session until this one's scripts are set.
        let old = t.session.take().map(|s| s.id).filter(|id| !id.is_empty());
        let older = match old {
            Some(old) => t.before.replace(old),
            None => None,
        };
        let held = std::mem::take(&mut t.held);
        if blocks {
            t.session = Some(Session::default());
        }
        let done = (!blocks).then(|| t.before.take()).flatten();
        Some((
            t.webview.clone(),
            t.load,
            t.target.clone(),
            [older, done],
            held,
        ))
    });
    let Some(Some((webview, load, target, gone, held))) = going else {
        // The same load, sent on: the next site's scripts join the session.
        scripts_for(tab, &url);
        return Ok(());
    };
    let_go(held);
    for id in gone.into_iter().flatten() {
        detach(&webview, id);
    }
    if !blocks {
        return Ok(());
    }
    // Known before the session is there, so `attach` finds them.
    scripts_for(tab, &url);
    on_tab(tab, |t| {
        t.counts.page["lookup_us"] = json!(started.elapsed().as_micros() as u64);
    });
    attach(webview, tab, load, target, started);
    Ok(())
}

/// Navigation `navigation` of tab `tab`'s view ended. When no page came of it (a download, a
/// stopped load, a jump within the page), the page there before stays: its questions are heard
/// again, and its frames get its scripts, through the session made for the one that didn't come
/// (`set_up`, when that isn't there yet), or a new one when that page was to have none.
fn navigated(tab: u64, webview: &ICoreWebView2, navigation: u64) {
    let stays = on_tab(tab, |t| {
        t.stayed = t.navigation == navigation && !t.came;
        t.stayed
    });
    if stays != Some(true) {
        return;
    }
    // SAFETY: a COM call on the view's own thread.
    let url = text(|p| unsafe { webview.Source(p) });
    on_tab(tab, |t| t.url = url.clone());
    if !blocked_on(tab) {
        let gone = on_tab(tab, |t| {
            let sessions = t.session.take().map(|s| s.id).into_iter();
            let sessions: Vec<String> = sessions.chain(t.before.take()).collect();
            (sessions, std::mem::take(&mut t.held))
        });
        let (sessions, held) = gone.unwrap_or_default();
        let_go(held);
        for id in sessions {
            detach(webview, id);
        }
        return;
    }
    let now = on_tab(tab, |t| {
        let new = t.session.is_none();
        let session = t.session.get_or_insert_default();
        let ready = session.ready && !session.id.is_empty();
        let id = ready.then(|| session.id.clone());
        (new, id, t.load, t.target.clone())
    });
    let Some((new, ready, load, target)) = now else {
        return;
    };
    scripts_for(tab, &url);
    if new {
        attach(webview.clone(), tab, load, target, Instant::now());
    } else if let Some(session) = ready {
        listen_all(tab, webview, session);
    }
}

/// Attach a session to tab `tab`'s page for load `load`, and set it up. `target` is what the
/// page's was; none: WebView2 is asked.
fn attach(webview: ICoreWebView2, tab: u64, load: u64, target: Option<String>, started: Instant) {
    let Some(target) = target else {
        let again = webview.clone();
        return cdp_in(
            &webview,
            None,
            "Target.getTargetInfo",
            "{}".into(),
            Box::new(move |said| {
                let id = said.and_then(|s| Some(s["targetInfo"]["targetId"].as_str()?.to_string()));
                match id {
                    Some(id) => {
                        on_tab(tab, |t| t.target = Some(id.clone()));
                        attach_to(again, tab, load, id, false, started);
                    }
                    None => set_up(tab, load, &[], started, false),
                }
            }),
        );
    };
    attach_to(webview, tab, load, target, true, started);
}

/// `attach` to `target`, which may have been another page's (`stale`).
fn attach_to(
    webview: ICoreWebView2,
    tab: u64,
    load: u64,
    target: String,
    stale: bool,
    started: Instant,
) {
    let params = json!({ "targetId": target, "flatten": true }).to_string();
    let again = webview.clone();
    cdp_in(
        &webview,
        None,
        "Target.attachToTarget",
        params,
        Box::new(move |said| {
            let id = said.and_then(|s| Some(s["sessionId"].as_str()?.to_string()));
            let Some(id) = id else {
                // The page has another target now (one Chromium loaded ahead took its place).
                on_tab(tab, |t| t.target = None);
                if stale {
                    return attach(again, tab, load, None, started);
                }
                return set_up(tab, load, &[], started, false);
            };
            // This load's, unless the tab has gone on to another page since.
            let scripts = on_tab(tab, |t| {
                let now = t.load == load;
                let session = t.session.as_mut().filter(|_| now)?;
                session.id = id.clone();
                let hosts: Vec<String> = session.hosts.keys().cloned().collect();
                Some((session.scripts.clone(), hosts))
            });
            let Some((scripts, hosts)) = scripts.flatten() else {
                return detach(&again, id);
            };
            // A popup of the opener's own site keeps its blank page's window, where scripts for
            // new documents don't run any more: the site's scriptlets go there now. The cosmetic
            // script comes with the page (`listen`).
            // SAFETY: a COM call on the view's own thread.
            let from = text(|p| unsafe { again.Source(p) });
            if from.is_empty() || from == "about:blank" {
                for script in scripts.iter().filter(|s| !s.isolated) {
                    let there = script.source.replacen(HOST_JS, BLANK_HOST_JS, 1);
                    let params = json!({ "expression": there }).to_string();
                    call(&again, &id, "Runtime.evaluate", params);
                }
            }
            prepare(
                &again,
                &id,
                &scripts,
                Box::new(move |ok| set_up(tab, load, &hosts, started, ok)),
            );
        }),
    );
}

/// Set session `id` up: its page's events, the frames and workers it's to attach to, and
/// `scripts`. `then` once they're all set.
fn prepare(webview: &ICoreWebView2, id: &str, scripts: &[Script], then: Box<dyn FnOnce(bool)>) {
    call(webview, id, "Page.enable", "{}".into());
    for script in scripts {
        add_script(webview, id, script, Box::new(|_| {}));
    }
    // Answered in turn: after this one the scripts are there.
    cdp_in(
        webview,
        Some(id),
        "Target.setAutoAttach",
        ATTACH.into(),
        Box::new(move |said| then(said.is_some())),
    );
}

/// A call on `session` whose answer says nothing.
fn call(webview: &ICoreWebView2, session: &str, method: &str, params: String) {
    cdp_in(webview, Some(session), method, params, Box::new(|_| {}));
}

fn add_script(webview: &ICoreWebView2, id: &str, script: &Script, then: Box<dyn FnOnce(bool)>) {
    let mut params = json!({ "source": script.source });
    if script.isolated {
        params["worldName"] = json!(WORLD);
    }
    cdp_in(
        webview,
        Some(id),
        "Page.addScriptToEvaluateOnNewDocument",
        params.to_string(),
        Box::new(move |said| then(said.is_some())),
    );
}

/// Load `load`'s session is set up with the scripts of `hosts` (or couldn't be): the last page's
/// goes, then the documents that wait go on.
fn set_up(tab: u64, load: u64, hosts: &[String], started: Instant, ok: bool) {
    let done = on_tab(tab, |t| {
        let session = t.session.as_mut().filter(|_| t.load == load)?;
        session.ready = true;
        for host in hosts {
            session.hosts.insert(host.clone(), true);
        }
        t.counts.page["set_us"] = json!(started.elapsed().as_micros() as u64);
        t.counts.page["set"] = json!(ok);
        // The page there before is the one that's there; or this one came without waiting.
        let there = t.stayed || (t.came && !session.heard);
        let there = (ok && there).then(|| session.id.clone());
        Some((
            t.webview.clone(),
            t.before.take(),
            std::mem::take(&mut t.held),
            there,
        ))
    });
    let Some((webview, before, held, there)) = done.flatten() else {
        return;
    };
    if !ok {
        tracing::warn!("adblock: tab {tab}'s page goes without the blocker's scripts");
    }
    // First: the new page would run its scripts too.
    if let Some(before) = before {
        detach(&webview, before);
    }
    let_go(held);
    if let Some(session) = there {
        listen_all(tab, &webview, session);
    }
}

/// The scripts of pages on `url`'s host, in tab `tab`'s session from now on. Whether they're
/// there: `false` while the session is being given them.
fn scripts_for(tab: u64, url: &str) -> bool {
    let Some(host) = host_of(url) else {
        return true;
    };
    let pages = with(|s| {
        let pages = s.engine.clone().ok_or(true)?;
        let session = s.tabs.get_mut(&tab).and_then(|t| t.session.as_mut());
        let session = session.ok_or(true)?;
        match session.hosts.get(&host) {
            // Without an id there's nothing to wait for but `set_up`.
            Some(set) => Err(*set || session.id.is_empty()),
            None => {
                session.hosts.insert(host.clone(), false);
                Ok(pages)
            }
        }
    });
    let pages = match pages {
        Ok(pages) => pages,
        Err(set) => return set,
    };
    let (page, isolated) = engine::page_split(&pages, url);
    let scripts = scripts(url, &host, &page, &isolated);
    let sessions = on_tab(tab, |t| {
        let mut facts = json!({
            "hide": page.hide.len(),
            "procedural": page.procedural.len(),
            "generichide": page.generichide,
            "scriptlets_bytes": page.script.len(),
            "isolated_bytes": isolated.len(),
        });
        if without_fragment(&t.url) == without_fragment(url) {
            facts["url"] = json!(url);
            // A site the load was sent on to: how long the setting up took stays.
            for (key, value) in facts.as_object().into_iter().flatten() {
                t.counts.page[key] = value.clone();
            }
        } else {
            t.counts.page["frames"][&host] = facts;
        }
        let load = t.load;
        let session = t.session.as_mut()?;
        session.scripts.extend(scripts.iter().cloned());
        // Before it has an id, `attach` sets them.
        let ids: Vec<String> = Some(&session.id)
            .filter(|id| !id.is_empty())
            .into_iter()
            .chain(&session.frames)
            .cloned()
            .collect();
        Some((t.webview.clone(), load, ids))
    });
    let Some((webview, load, ids)) = sessions.flatten() else {
        return true;
    };
    if ids.is_empty() {
        return true;
    }
    for (nth, id) in ids.iter().enumerate() {
        for (i, script) in scripts.iter().enumerate() {
            let last = nth == 0 && i + 1 == scripts.len();
            let host = host.clone();
            // The page's own session has them: that host's documents go on.
            let then: Box<dyn FnOnce(bool)> = if last {
                Box::new(move |_| {
                    let held = on_tab(tab, |t| {
                        if t.load == load
                            && let Some(session) = &mut t.session
                        {
                            session.hosts.insert(host.clone(), true);
                        }
                        let waited = |h: &mut Held| h.load == load && h.host == host;
                        t.held.extract_if(.., waited).collect::<Vec<_>>()
                    });
                    let_go(held.unwrap_or_default());
                })
            } else {
                Box::new(|_| {})
            };
            add_script(&webview, id, script, then);
        }
    }
    false
}

/// The scripts of `host`'s pages, `url` the one `page` is for: the site's scriptlets in the page's world, and in Trek's its
/// isolated ones and the cosmetic script with what it hides. Each runs in documents of that host
/// alone.
fn scripts(url: &str, host: &str, page: &engine::Page, isolated: &str) -> Vec<Script> {
    let host = json!(host);
    let only_there = |body: String| format!("if ({HOST_JS} === {host}) {{\n{body}\n}}");
    let mut scripts = vec![];
    let scriptlets = engine::wrap_script(&page.script);
    if !scriptlets.is_empty() {
        scripts.push(Script {
            source: only_there(scriptlets),
            isolated: false,
        });
    }
    let isolated = engine::wrap_script(isolated);
    let mut data = engine::page_data(page);
    data["url"] = json!(without_fragment(url));
    scripts.push(Script {
        source: only_there(format!(
            "globalThis.__trekAdblock = {data};\n{isolated}{ASK_JS}{COSMETIC_JS}"
        )),
        isolated: true,
    });
    scripts
}

/// A session attached to something under `on`: a frame in another process gets the page's
/// scripts, a service worker is asked about its requests. Both wait for that.
fn attached(tab: u64, webview: &ICoreWebView2, on: String, said: Value) {
    let Some(id) = said["sessionId"].as_str() else {
        return;
    };
    // Held only by the blocker's own sessions (`ATTACH`); one whose page is on its way out is
    // let go too.
    let waits = said["waitingForDebugger"].as_bool() == Some(true);
    // The page's own worker, whose requests come with the page's.
    if said["targetInfo"]["type"].as_str() == Some("worker") {
        if waits || owns(&on) {
            call(webview, id, "Runtime.runIfWaitingForDebugger", "{}".into());
            detach_under(webview, &on, id);
        }
        return;
    }
    let worker = said["targetInfo"]["type"].as_str() == Some("service_worker");
    let ours = on_tab(tab, |t| {
        let session = t.session.as_mut().filter(|s| s.has(&on))?;
        if worker {
            session.workers.push(id.to_string());
        } else {
            session.frames.push(id.to_string());
        }
        Some(session.scripts.clone())
    });
    match ours.flatten() {
        Some(_) if worker => {
            call(
                webview,
                id,
                "Fetch.enable",
                r#"{"patterns":[{"urlPattern":"*"}]}"#.into(),
            );
        }
        Some(scripts) => {
            prepare(webview, id, &scripts, Box::new(|_| {}));
            // One there before its page's session: its document has come already.
            if !waits {
                listen_all(tab, webview, id.to_string());
            }
        }
        None => {}
    }
    if waits {
        call(webview, id, "Runtime.runIfWaitingForDebugger", "{}".into());
    }
}

fn detached(tab: u64, _: &ICoreWebView2, _: String, said: Value) {
    if let Some(id) = said["sessionId"].as_str() {
        on_tab(tab, |t| {
            if let Some(session) = &mut t.session {
                session.frames.retain(|s| s != id);
                session.workers.retain(|s| s != id);
            }
        });
    }
}

/// A document came in one of session `on`'s frames: hear what its cosmetic script asks.
fn frame_came(tab: u64, webview: &ICoreWebView2, on: String, said: Value) {
    let Some(frame) = said["frame"]["id"].as_str() else {
        return;
    };
    let ours = on_tab(tab, |t| {
        let session = t.session.as_mut().filter(|s| s.has(&on));
        session.is_some_and(|s| {
            let own = s.id == on && said["frame"]["parentId"].is_null();
            s.heard |= own;
            t.came |= own;
            true
        })
    });
    if ours == Some(true) {
        listen(tab, webview, on, frame.to_string());
    }
}

/// `listen` to every frame `session` has now.
fn listen_all(tab: u64, webview: &ICoreWebView2, session: String) {
    fn frames(tree: &Value, into: &mut Vec<String>) {
        into.extend(tree["frame"]["id"].as_str().map(str::to_string));
        for child in tree["childFrames"].as_array().into_iter().flatten() {
            frames(child, into);
        }
    }
    let (again, id) = (webview.clone(), session.clone());
    cdp_in(
        webview,
        Some(&session),
        "Page.getFrameTree",
        "{}".into(),
        Box::new(move |said| {
            let mut all = vec![];
            frames(&said.unwrap_or_default()["frameTree"], &mut all);
            for frame in all {
                listen(tab, &again, id.clone(), frame);
            }
        }),
    );
}

/// Trek's world in `frame` of `session`, for `then`.
fn world(
    webview: &ICoreWebView2,
    session: &str,
    frame: &str,
    then: Box<dyn FnOnce(ICoreWebView2, Value)>,
) {
    let params = json!({ "frameId": frame, "worldName": WORLD }).to_string();
    let again = webview.clone();
    cdp_in(
        webview,
        Some(session),
        "Page.createIsolatedWorld",
        params,
        Box::new(move |said| {
            if let Some(said) = said.filter(|s| s["executionContextId"].is_i64()) {
                then(again, said["executionContextId"].clone());
            }
        }),
    );
}

/// Run `script` in world `context` of `session`, waiting for its promise; `then` gets its value.
fn run(
    webview: &ICoreWebView2,
    session: &str,
    context: &Value,
    script: String,
    then: Box<dyn FnOnce(Option<Value>)>,
) {
    let params = json!({
        "expression": script,
        "contextId": context,
        "awaitPromise": true,
        "returnByValue": true,
    });
    cdp_in(
        webview,
        Some(session),
        "Runtime.evaluate",
        params.to_string(),
        Box::new(move |said| then(said.map(|mut s| s["result"]["value"].take()))),
    );
}

/// The next question of a frame's cosmetic script; `LATE` from a document without the blocker's
/// scripts; nothing from a blank frame that asks through the page it's in.
const NEXT_JS: &str = "globalThis.__trekAdblockNext ? __trekAdblockNext() \
     : globalThis.__trekAdblockRan === document ? null : 'late'";
const LATE: &str = "late";

/// Answer the questions of `frame`'s cosmetic script (`ASK_JS`) as they come, until its document
/// goes. One that came without the script (a page Chromium loaded ahead, one that waited too
/// long) gets it now.
fn listen(tab: u64, webview: &ICoreWebView2, session: String, frame: String) {
    let id = session.clone();
    let then: Box<dyn FnOnce(ICoreWebView2, Value)> = Box::new(move |webview, context| {
        let (again, on, at) = (webview.clone(), id.clone(), context.clone());
        let first = Box::new(move |asked: Option<Value>| {
            if asked.as_ref().and_then(Value::as_str) != Some(LATE) {
                return heard(tab, again, on, at, asked);
            }
            let scripts = on_tab(tab, |t| {
                let session = t.session.as_ref().filter(|s| s.has(&on))?;
                let ours = session.scripts.iter().filter(|s| s.isolated);
                let ours: Vec<&str> = ours.map(|s| s.source.as_str()).collect();
                Some(format!("{}\n{NEXT_JS}", ours.join("\n")))
            });
            if let Some(scripts) = scripts.flatten() {
                next_question(tab, again, on, at, scripts);
            }
        });
        run(&webview, &id, &context, NEXT_JS.into(), first);
    });
    world(webview, &session, &frame, then);
}

/// Run `script`, which gives a frame's next question, and answer that.
fn next_question(
    tab: u64,
    webview: ICoreWebView2,
    session: String,
    context: Value,
    script: String,
) {
    let (again, id, at) = (webview.clone(), session.clone(), context.clone());
    let then = Box::new(move |asked| heard(tab, again, id, at, asked));
    run(&webview, &session, &context, script, then);
}

/// Answer `asked`, what world `context` of `session` said, and hear the next.
fn heard(tab: u64, webview: ICoreWebView2, session: String, context: Value, asked: Option<Value>) {
    // Its document has gone, or has no script of Trek's.
    let Some(asked) = asked
        .as_ref()
        .and_then(Value::as_str)
        .filter(|a| *a != LATE)
    else {
        return;
    };
    let pages = with(|s| {
        let t = s.tabs.get(&tab)?;
        t.has(&session).then(|| s.engine.clone()).flatten()
    });
    let Some(pages) = pages else {
        return;
    };
    let next = format!("__trekAdblockNext({})", answer(&pages, asked));
    next_question(tab, webview, session, context, next);
}

/// The answer to `asked`, a question of `cosmetic.js`'s.
fn answer(pages: &engine::Pages, asked: &str) -> Value {
    serde_json::from_str(asked)
        .map(|asked| engine::answer(&pages.engine, &asked))
        .unwrap_or_default()
}

/// What a request is for, in the lists' words.
fn kind_of(context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
    match context {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "subdocument",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
        | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH
        | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE => "xmlhttprequest",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT => "csp_report",
        _ => "other",
    }
}

/// The same for the DevTools protocol's words (`Fetch.requestPaused`).
fn kind_named(resource: &str) -> &'static str {
    match resource {
        "Document" => "subdocument",
        "Stylesheet" => "stylesheet",
        "Image" => "image",
        "Media" => "media",
        "Font" => "font",
        "Script" => "script",
        "XHR" | "Fetch" | "EventSource" => "xmlhttprequest",
        "WebSocket" => "websocket",
        "Ping" => "ping",
        "CSPViolationReport" => "csp_report",
        _ => "other",
    }
}

/// Tab `tab`'s view is about to send a request: let it go, answer in its place, or, a document's,
/// hold it until its scripts are set.
fn requested(
    tab: u64,
    args: &ICoreWebView2WebResourceRequestedEventArgs,
) -> windows_61::core::Result<()> {
    let started = Instant::now();
    let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
    let mut source = COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_DOCUMENT;
    // SAFETY: the event's own arguments, on the thread it's raised on.
    let request = unsafe {
        args.ResourceContext(&mut context)?;
        if let Ok(args) = args.cast::<ICoreWebView2WebResourceRequestedEventArgs2>() {
            let _ = args.RequestedSourceKind(&mut source);
        }
        args.Request()?
    };
    // SAFETY: as above.
    let url = text(|p| unsafe { request.Uri(p) });
    if host_of(&url).is_none() {
        return Ok(());
    }
    let header = |name: &str| {
        // SAFETY: as above.
        unsafe { request.Headers() }
            .map(|h| text(|p| unsafe { h.GetHeader(&HSTRING::from(name), p) }))
            .unwrap_or_default()
    };
    let document = context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT;
    let worker = source == COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_SHARED_WORKER;
    if document && !worker {
        // The page's own: what the user opens opens, ad server or not, as on the other systems.
        let own = on_tab(tab, |t| {
            let own = without_fragment(&t.url) == without_fragment(&url);
            // Until its scripts are set: the session's, or the ones of a site it was sent on to.
            let host = host_of(&url);
            let waits = t.session.as_ref().is_some_and(|s| {
                let coming = |host: String| s.hosts.get(&host) == Some(&false);
                // One that couldn't be attached gets none.
                !s.ready || (!s.id.is_empty() && host.is_some_and(coming))
            });
            (own, waits)
        });
        if let Some((true, waits)) = own {
            return if waits { hold(tab, args, &url) } else { Ok(()) };
        }
    }
    let (referer, origin) = (header("Referer"), header("Origin"));
    // Whose page it's part of, and the document that asks. A shared worker's request comes to
    // every view, whichever page is its own: it goes by the site it's from.
    let asked = with(|s| {
        let t = s.tabs.get(&tab)?;
        let from = if worker {
            Some(&referer).filter(|r| !r.is_empty()).unwrap_or(&origin)
        } else {
            t.document([&referer, &origin])
        };
        let page = if worker { from } else { &t.url };
        if !s.blocks(page) {
            return None;
        }
        Some((s.engine.clone()?, from.clone()))
    });
    let Some((pages, from)) = asked else {
        return Ok(());
    };
    // SAFETY: as above.
    let method = text(|p| unsafe { request.Method(p) });
    let engine = Instant::now();
    let verdict = engine::verdict(&pages.engine, &url, &from, kind_of(context), &method);
    let engine = engine.elapsed();
    count(tab, started, &verdict, false);
    on_tab(tab, |t| t.counts.engine += engine);
    match verdict {
        Verdict::Pass if document => {
            if scripts_for(tab, &url) {
                Ok(())
            } else {
                hold(tab, args, &url)
            }
        }
        Verdict::Pass => Ok(()),
        // An empty page: a blocked frame would show Chromium's error page.
        Verdict::Block if document => respond(tab, args, "text/html", b"<!doctype html>", None),
        Verdict::Block => respond(tab, args, "", b"", None),
        Verdict::Instead(kind, body) => respond(tab, args, &kind, &body, Some(&origin)),
    }
}

fn count(tab: u64, started: Instant, verdict: &Verdict, service_worker: bool) {
    on_tab(tab, |t| {
        let c = &mut t.counts;
        c.requests += 1;
        c.blocked += usize::from(*verdict == Verdict::Block);
        c.stand_ins += usize::from(matches!(verdict, Verdict::Instead(..)));
        c.service_worker += usize::from(service_worker);
        if c.took.len() < TIMES {
            let us = u32::try_from(started.elapsed().as_micros()).unwrap_or(u32::MAX);
            c.took.push(us);
        }
    });
}

/// Hold the document request `args` until its host's scripts are set, `LONGEST` at most.
fn hold(
    tab: u64,
    args: &ICoreWebView2WebResourceRequestedEventArgs,
    url: &str,
) -> windows_61::core::Result<()> {
    let Some(host) = host_of(url) else {
        return Ok(());
    };
    // SAFETY: the event's own arguments, on the thread it's raised on.
    let deferral = unsafe { args.GetDeferral()? };
    let until = Instant::now() + LONGEST;
    on_tab(tab, |t| {
        t.held.push(Held {
            load: t.load,
            host,
            until,
            deferral,
        });
    });
    if with(|s| s.timer) == 0 {
        use windows_sys::Win32::UI::WindowsAndMessaging::SetTimer;
        // SAFETY: a timer of this thread's own, which its message loop calls (`overdue`).
        let timer = unsafe { SetTimer(std::ptr::null_mut(), 0, 100, Some(overdue)) };
        with(|s| s.timer = timer);
    }
    Ok(())
}

/// Documents that have waited long enough go on without.
unsafe extern "system" fn overdue(
    _: windows_sys::Win32::Foundation::HWND,
    _: u32,
    timer: usize,
    _: u32,
) {
    let now = Instant::now();
    let (late, more) = with(|s| {
        let mut late = vec![];
        for t in s.tabs.values_mut() {
            late.extend(t.held.extract_if(.., |h| h.until <= now));
        }
        let more = s.tabs.values().any(|t| !t.held.is_empty());
        if !more {
            s.timer = 0;
        }
        (late, more)
    });
    if !more {
        // SAFETY: the timer that called.
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(std::ptr::null_mut(), timer)
        };
    }
    if !late.is_empty() {
        tracing::warn!(
            "adblock: {} page(s) went on without their scripts",
            late.len()
        );
    }
    let_go(late);
}

/// Answer request `args` with `body` in the server's place: as blocked, or (`origin`, the
/// request's) as the stand-in the page may read.
fn respond(
    tab: u64,
    args: &ICoreWebView2WebResourceRequestedEventArgs,
    kind: &str,
    body: &[u8],
    origin: Option<&str>,
) -> windows_61::core::Result<()> {
    let Some(webview) = on_tab(tab, |t| t.webview.clone()) else {
        return Ok(());
    };
    // Never kept: the site may be let through next.
    let mut headers = "Cache-Control: no-store".to_string();
    if !kind.is_empty() {
        headers.push_str(&format!("\r\nContent-Type: {kind}"));
    }
    if let Some(origin) = origin {
        let origin = if origin.is_empty() { "*" } else { origin };
        headers.push_str(&format!("\r\nAccess-Control-Allow-Origin: {origin}"));
        if origin != "*" {
            headers.push_str("\r\nAccess-Control-Allow-Credentials: true");
        }
    }
    let (status, reason) = match origin {
        Some(_) => (200, w!("OK")),
        None => (403, w!("Blocked")),
    };
    // SAFETY: COM calls on the view's own thread; the stream has a copy of the bytes.
    unsafe {
        let stream: Option<IStream> = match body {
            b"" => None,
            body => SHCreateMemStream(Some(body)),
        };
        let response = webview
            .cast::<ICoreWebView2_2>()?
            .Environment()?
            .CreateWebResourceResponse(
                stream.as_ref(),
                status,
                reason,
                &HSTRING::from(headers.as_str()),
            )?;
        args.SetResponse(&response)
    }
}

/// A service worker of tab `tab`'s page is about to send a request (`Fetch.requestPaused`): it
/// goes on, or fails as blocked.
fn worker_asked(tab: u64, webview: &ICoreWebView2, on: String, said: Value) {
    let started = Instant::now();
    let Some(id) = said["requestId"].as_str() else {
        return;
    };
    let asked = with(|s| {
        let t = s.tabs.get(&tab)?;
        let session = t.session.as_ref()?;
        (session.workers.contains(&on) && s.blocks(&t.url)).then(|| {
            let referer = said["request"]["headers"]["Referer"].as_str();
            let referer = referer.unwrap_or_default().to_string();
            let from = t.document([&referer]);
            Some((s.engine.clone()?, from.clone()))
        })?
    });
    let verdict = asked.map(|(pages, from)| {
        let request = &said["request"];
        let word = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let kind = kind_named(said["resourceType"].as_str().unwrap_or_default());
        engine::verdict(
            &pages.engine,
            &word(&request["url"]),
            &from,
            kind,
            &word(&request["method"]),
        )
    });
    if let Some(verdict) = &verdict {
        count(tab, started, verdict, true);
    }
    match verdict {
        None | Some(Verdict::Pass) => {
            let params = json!({ "requestId": id }).to_string();
            call(webview, &on, "Fetch.continueRequest", params);
        }
        Some(_) => {
            let params = json!({ "requestId": id, "errorReason": "BlockedByClient" }).to_string();
            call(webview, &on, "Fetch.failRequest", params);
        }
    }
}

/// What tab `tab`'s page got, and what its requests came to (the shots driver's `state`).
pub fn last(tab: u64) -> Option<Value> {
    on_tab(tab, |t| {
        t.session.as_ref()?;
        let c = &t.counts;
        let mut last = c.page.clone();
        let mut took = c.took.clone();
        took.sort_unstable();
        let at = |part: usize| took.get(took.len() * part / 100).copied();
        last["requests"] = json!(c.requests);
        last["blocked"] = json!(c.blocked);
        last["stand_ins"] = json!(c.stand_ins);
        last["service_worker"] = json!(c.service_worker);
        last["request_us"] = json!({
            "median": at(50), "p99": at(99), "most": took.last(),
            "all": took.iter().map(|us| u64::from(*us)).sum::<u64>(),
            "engine": c.engine.as_micros() as u64,
        });
        Some(last)
    })
    .flatten()
}

/// Trek's world in the page tab `tab` shows (its own frame), for `then`; not called when the page
/// has none of the blocker's scripts.
fn in_page(tab: u64, then: Box<dyn FnOnce(ICoreWebView2, String, Value)>) {
    let page = on_tab(tab, |t| {
        let session = t.session.as_ref().filter(|s| !s.id.is_empty())?;
        Some((t.webview.clone(), session.id.clone()))
    });
    let Some((webview, session)) = page.flatten() else {
        return;
    };
    let again = webview.clone();
    let id = session.clone();
    cdp_in(
        &webview,
        Some(&session),
        "Page.getFrameTree",
        "{}".into(),
        Box::new(move |said| {
            let frame =
                said.and_then(|s| Some(s["frameTree"]["frame"]["id"].as_str()?.to_string()));
            if let Some(frame) = frame {
                let on = id.clone();
                world(
                    &again,
                    &id,
                    &frame,
                    Box::new(move |webview, context| then(webview, on, context)),
                );
            }
        }),
    );
}

/// Let the user pick an element on tab `tab`'s page (`cosmetic.js`'s picker): the selector they
/// picked, or `None` when they stopped (a page that goes, or has no picker, closes the channel).
pub fn pick(tab: u64) -> async_channel::Receiver<Option<String>> {
    let (tx, rx) = async_channel::bounded(1);
    in_page(
        tab,
        Box::new(move |webview, session, context| {
            let script = "globalThis.__trekAdblockPick ? __trekAdblockPick() : null".to_string();
            let picked = Box::new(move |value: Option<Value>| {
                let picked = value.as_ref().and_then(Value::as_str).map(str::to_string);
                let _ = tx.try_send(picked.filter(|s| !s.is_empty()));
            });
            run(&webview, &session, &context, script, picked);
        }),
    );
    rx
}

/// Hide `selector` on tab `tab`'s page at once (what the user just picked).
pub fn hide_now(tab: u64, selector: &str) {
    let script = format!(
        "globalThis.__trekAdblockHide && __trekAdblockHide({}); null",
        json!(selector)
    );
    in_page(
        tab,
        Box::new(move |webview, session, context| {
            run(&webview, &session, &context, script, Box::new(|_| {}));
        }),
    );
}

/// Evaluate `script` (a plain script that ends in a JSON string) in an unseen view of its own,
/// with nothing of the user's in it (a private profile): its answer. For uBlock Origin's
/// scriptlets (`scriptlets::bundle`), which only a JavaScript engine can read. The view is made
/// beside one of the Browser's, once there's one.
pub fn evaluate(script: String) -> async_channel::Receiver<Result<String, String>> {
    let (tx, rx) = async_channel::bounded(1);
    match with(|s| s.tabs.values().next().map(|t| t.webview.clone())) {
        Some(webview) => evaluate_beside(&webview, script, tx),
        None => with(|s| s.waiting.push((script, tx))),
    }
    rx
}

fn evaluate_beside(webview: &ICoreWebView2, script: String, tx: Answered) {
    let failed = tx.clone();
    let made = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
        move |result, controller| {
            let started = result.and_then(|()| {
                let controller = controller.ok_or_else(windows_61::core::Error::empty)?;
                let (view, done) = (controller.clone(), tx.clone());
                let answered =
                    ExecuteScriptCompletedHandler::create(Box::new(move |result, json| {
                        let _ = done.try_send(match result {
                            Err(e) => Err(e.message()),
                            Ok(()) => serde_json::from_str::<String>(&json)
                                .map_err(|_| "It didn't answer with text.".to_string()),
                        });
                        // SAFETY: the view made for this, on its own thread.
                        unsafe { view.Close() }
                    }));
                // SAFETY: as above.
                unsafe {
                    controller
                        .CoreWebView2()?
                        .ExecuteScript(&HSTRING::from(script.as_str()), &answered)
                }
            });
            if let Err(e) = started {
                let _ = tx.try_send(Err(e.message()));
            }
            Ok(())
        },
    ));
    // SAFETY: COM calls on the views' thread; the view's parent is Windows' own for windows that
    // are never shown.
    let started = unsafe {
        (|| {
            let environment = webview
                .cast::<ICoreWebView2_2>()?
                .Environment()?
                .cast::<ICoreWebView2Environment10>()?;
            let options = environment.CreateCoreWebView2ControllerOptions()?;
            options.SetIsInPrivateModeEnabled(true)?;
            let unseen = HWND(windows_sys::Win32::UI::WindowsAndMessaging::HWND_MESSAGE);
            environment.CreateCoreWebView2ControllerWithOptions(unseen, &options, &made)
        })()
    };
    if let Err(e) = started {
        let _ = failed.try_send(Err(e.message()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_documents_host_is_its_locations() {
        assert_eq!(
            host_of("https://www.Example.com:8443/a").as_deref(),
            Some("www.example.com:8443")
        );
        assert_eq!(
            host_of("http://u:p@[::1]:3000/").as_deref(),
            Some("[::1]:3000")
        );
        assert_eq!(host_of("file:///C:/a.html"), None);
        assert_eq!(host_of("about:blank"), None);
        assert_eq!(
            without_fragment("https://a.test/x?y#z"),
            "https://a.test/x?y"
        );
    }

    #[test]
    fn a_site_s_scripts_run_in_its_own_documents_and_worlds() {
        let page = engine::Page {
            hide: vec![".ad".into()],
            script: "one()".into(),
            ..Default::default()
        };
        let all = scripts("https://news.test/a#b", "news.test", &page, "two()");
        assert_eq!(all.len(), 2);
        let of = |isolated: bool| all.iter().find(|s| s.isolated == isolated).unwrap();
        for script in &all {
            assert!(
                script.source.contains(r#"=== "news.test""#),
                "{}",
                script.source
            );
        }
        // The page's world gets the site's scriptlets and nothing Trek asks or answers with.
        let theirs = &of(false).source;
        assert!(theirs.contains("one()") && !theirs.contains("__trek"));
        let ours = &of(true).source;
        assert!(ours.contains("two()") && ours.contains(r#"".ad""#) && !ours.contains("one()"));
        // And the address that's for, for a page at another one to ask about its own.
        assert!(ours.contains(r#""url":"https://news.test/a""#));
        // A site with nothing of its own still gets the generic hiding.
        let plain = engine::Page::default();
        assert_eq!(
            scripts("https://plain.test/", "plain.test", &plain, "").len(),
            1
        );
    }

    #[test]
    fn a_question_is_answered_and_nothing_else_is() {
        let list = engine::Source {
            list: None,
            text: "##.ad-banner\n##.kept\n##div[data-ad]\n@@||a.test/app^$generichide".into(),
        };
        let pages = engine::Pages {
            engine: engine::engine(&[list], "", vec![]),
            isolated: Default::default(),
        };
        let asked =
            r#"{"kind":"generic","classes":["ad-banner","kept"],"ids":[],"exceptions":[".kept"]}"#;
        assert_eq!(answer(&pages, asked), json!([".ad-banner"]));
        // A page at another address than its scripts are for: what it hides, if that's different.
        let page = |url: &str, generichide: bool| {
            let asked = json!({ "kind": "page", "url": url, "generichide": generichide });
            answer(&pages, &asked.to_string())
        };
        assert_eq!(page("https://a.test/app/", true), Value::Null);
        assert_eq!(page("https://a.test/", false), Value::Null);
        assert_eq!(
            page("https://a.test/app/", false),
            json!({ "hide": [], "generichide": true })
        );
        assert_eq!(
            page("https://a.test/", true),
            json!({ "hide": ["div[data-ad]"], "generichide": false })
        );
        assert_eq!(answer(&pages, "not json"), Value::Null);
        assert_eq!(answer(&pages, "{}"), Value::Null);
    }
}
