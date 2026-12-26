//! Trek's ad blocker in the Browser's pages on Linux: `page.rs`'s work, over WebKitGTK. Each
//! tab's view is told as its page starts to load (WebKit asks Trek about the page's response
//! before its document exists, so what's set by then is there for its first script), and gets:
//!
//! - **The lists' network filters**, as WebKitGTK's content filters (`webkit`), unless the site is
//!   one the user let through.
//! - **The page's own scripts**: uBlock Origin's scriptlets for that site in the page's world, and
//!   Trek's cosmetic script (`cosmetic.js`) in a script world of its own that the page can't see.
//!
//! A popup's page has its opener's content manager, so what's set goes by manager. Each script
//! says which site's pages it's for, and is there while a tab of the manager is on that site. The
//! network filters are the manager's as a whole: a page and its popups go without them while one
//! of them is on a site the user let through (its sign-in window, mostly).
//!
//! WebKitGTK takes a script off by the script itself, so each manager's are kept here and nobody
//! else's are touched. Everything here is GTK's main thread's.

use super::engine;
use super::webkit::{self, List};
use gtk::gio::Cancellable;
use gtk::glib;
use gtk::glib::prelude::ObjectExt as _;
use javascriptcore::ValueExt as _;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use webkit2gtk::{
    LoadEvent, UserContentInjectedFrames, UserContentManager, UserContentManagerExt as _,
    UserScript, UserScriptInjectionTime, WebView, WebViewExt as _,
};

/// The script world Trek's cosmetic script runs in, and its handler's name there.
const WORLD: &str = "TrekAdblock";
const HANDLER: &str = "trekAdblock";
const COSMETIC_JS: &str = include_str!("cosmetic.js");

/// How `cosmetic.js` asks Trek here: a message with an id of its own, which `answered` answers in
/// the same world.
const ASK_JS: &str = r#"(() => {
  if (globalThis.__trekAdblockAsk) return;
  const waiting = new Map();
  // This document's own: the answer goes to every page that shares its content manager.
  const me = Math.random().toString(36).slice(2);
  let n = 0;
  globalThis.__trekAdblockAsk = (message) => new Promise((done) => {
    const id = `${me}-${++n}`;
    waiting.set(id, done);
    webkit.messageHandlers.trekAdblock.postMessage(JSON.stringify({ id, message }));
  });
  globalThis.__trekAdblockAnswer = (id, answer) => {
    const done = waiting.get(id);
    waiting.delete(id);
    if (done) done(answer);
  };
})();
"#;

struct Tab {
    view: glib::WeakRef<WebView>,
    /// The page it shows, or is going to.
    url: String,
}

/// A content manager: a tab's own, and that of the popups it opened.
struct Manager {
    of: glib::WeakRef<UserContentManager>,
    /// Whether the lists are on it now.
    lists: bool,
    /// Trek's scripts on it, by the host whose pages they run in.
    scripts: HashMap<String, Vec<UserScript>>,
}

#[derive(Default)]
struct State {
    /// The blocker is on.
    on: bool,
    /// Sites let through (`site_of`).
    allowed: Vec<String>,
    engine: Option<Arc<engine::Pages>>,
    lists: Vec<List>,
    tabs: HashMap<u64, Tab>,
    managers: Vec<Manager>,
    /// What the last pages got, for the shots driver (tab: site, hide, procedural, script bytes).
    last: HashMap<u64, Value>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with_borrow_mut(f)
}

fn view_of(tab: u64) -> Option<WebView> {
    with(|s| s.tabs.get(&tab).and_then(|t| t.view.upgrade()))
}

impl State {
    fn manager(&mut self, of: &UserContentManager) -> Option<&mut Manager> {
        self.managers
            .iter_mut()
            .find(|m| m.of.upgrade().as_ref() == Some(of))
    }

    /// The tabs on manager `of`: their views, and the page each shows.
    fn tabs_on(&self, of: &UserContentManager) -> Vec<(WebView, String)> {
        let tabs = self.tabs.values();
        tabs.filter_map(|t| Some((t.view.upgrade()?, t.url.clone())))
            .filter(|(view, _)| view.user_content_manager().as_ref() == Some(of))
            .collect()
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

/// What the blocker works with now: on or off, the sites let through, the engine and the
/// compiled lists. The views take the lists (or lose them) at once; their pages' scripts follow
/// from their next page.
pub fn set(on: bool, allowed: Vec<String>, engine: Option<Arc<engine::Pages>>, lists: Vec<List>) {
    let (old, managers) = with(|s| {
        s.on = on;
        s.allowed = allowed;
        if engine.is_some() {
            s.engine = engine;
        }
        let old = std::mem::replace(&mut s.lists, lists);
        let managers: Vec<UserContentManager> = s
            .managers
            .iter_mut()
            .filter_map(|m| {
                m.lists = false;
                m.of.upgrade()
            })
            .collect();
        (old, managers)
    });
    for manager in managers {
        // Off the old lists first, then the current ones for its pages.
        webkit::apply_on(&manager, &old, &[]);
        lists_for(&manager);
    }
}

/// Put the lists on `manager`, or take them off, for the pages its tabs show.
fn lists_for(manager: &UserContentManager) {
    let (want, has, lists) = with(|s| {
        let pages = s.tabs_on(manager);
        let urls = pages.iter().map(|(_, url)| url.as_str());
        (
            wants_lists(s.on, &s.allowed, urls),
            s.manager(manager).is_some_and(|m| m.lists),
            s.lists.clone(),
        )
    });
    if want == has {
        return;
    }
    if want {
        webkit::apply_on(manager, &[], &lists);
    } else {
        webkit::apply_on(manager, &lists, &[]);
    }
    with(|s| {
        if let Some(m) = s.manager(manager) {
            m.lists = want;
        }
    });
}

/// Whether pages at `urls`, which share a content manager, get the lists: when one of them is a
/// page at all, and none is on a site let through.
fn wants_lists<'a>(on: bool, allowed: &[String], urls: impl Iterator<Item = &'a str>) -> bool {
    let mut some = false;
    for url in urls.filter(|url| !url.is_empty()) {
        if !super::blocks(on, allowed, url) && super::site_of(url).is_some() {
            return false;
        }
        some = true;
    }
    on && some
}

/// Give tab `tab`'s view (`wv`) the blocker: its handler, and the lists and scripts for each page
/// it goes to.
pub fn install(wv: &wry::WebView, tab: u64) {
    use wry::WebViewExtUnix as _;
    let view = wv.webview();
    let Some(manager) = view.user_content_manager() else {
        return;
    };
    let new = with(|s| {
        s.managers.retain(|m| m.of.upgrade().is_some());
        s.tabs.insert(
            tab,
            Tab {
                view: view.downgrade(),
                url: String::new(),
            },
        );
        let new = s.manager(&manager).is_none();
        if new {
            s.managers.push(Manager {
                of: manager.downgrade(),
                lists: false,
                scripts: HashMap::new(),
            });
        }
        new
    });
    if new {
        manager.register_script_message_handler_in_world(HANDLER, WORLD);
        manager.connect_script_message_received(Some(HANDLER), |manager, message| {
            if let Some(body) = message.js_value() {
                answered(manager, &body.to_string());
            }
        });
    }
    view.connect_load_changed(move |view, event| {
        // A redirect goes on to another address, maybe another site's.
        if matches!(event, LoadEvent::Started | LoadEvent::Redirected) {
            let url = view.uri().map(|u| u.to_string()).unwrap_or_default();
            navigating(tab, view, &url);
        }
    });
}

/// Tab `tab` is gone.
pub fn remove(tab: u64) {
    let manager = view_of(tab).and_then(|v| v.user_content_manager());
    with(|s| {
        s.tabs.remove(&tab);
        s.last.remove(&tab);
    });
    // The page it leaves behind on its manager may want the lists again.
    if let Some(manager) = manager.filter(|m| !with(|s| s.tabs_on(m)).is_empty()) {
        lists_for(&manager);
    }
}

/// Tab `tab`'s view starts to go to `url`: the lists on or off for it, and its page's scripts in
/// place of the last page's.
fn navigating(tab: u64, view: &WebView, url: &str) {
    let known = with(|s| {
        s.tabs
            .get_mut(&tab)
            .map(|t| t.url = url.to_string())
            .is_some()
    });
    let Some(manager) = view.user_content_manager().filter(|_| known) else {
        return;
    };
    lists_for(&manager);
    let host = host_of(url);
    // Off: this page's from before, and those of the sites no tab of the manager is on now.
    let old = with(|s| {
        let on: Vec<String> = s
            .tabs_on(&manager)
            .iter()
            .filter_map(|(_, url)| host_of(url))
            .collect();
        let Some(m) = s.manager(&manager) else {
            return vec![];
        };
        let gone = |h: &String| Some(h) == host.as_ref() || !on.contains(h);
        let gone: Vec<String> = m.scripts.keys().filter(|h| gone(h)).cloned().collect();
        gone.iter().filter_map(|h| m.scripts.remove(h)).collect()
    });
    for script in old.iter().flatten() {
        manager.remove_script(script);
    }
    let started = std::time::Instant::now();
    let (on, pages) = with(|s| (super::blocks(s.on, &s.allowed, url), s.engine.clone()));
    let (Some(pages), Some(host)) = (pages.filter(|_| on), host) else {
        with(|s| s.last.remove(&tab));
        return;
    };
    let on_host = format!("*://{host}/*");
    let (page, isolated) = engine::page_split(&pages, url);
    let lookup = started.elapsed();
    let mut scripts = vec![];
    let scriptlets = engine::wrap_script(&page.script);
    if !scriptlets.is_empty() {
        // The site's scriptlets are the main frame's: a frame of another site has its own.
        scripts.push(UserScript::new(
            &scriptlets,
            UserContentInjectedFrames::TopFrame,
            UserScriptInjectionTime::Start,
            &[&on_host],
            &[],
        ));
    }
    // uBlock Origin's isolated-world scriptlets, in Trek's world, where the page can't see them.
    let isolated = engine::wrap_script(&isolated);
    if !isolated.is_empty() {
        scripts.push(in_world(&isolated, &on_host));
    }
    scripts.push(in_world(
        &format!(
            "globalThis.__trekAdblock = {};\n{ASK_JS}{COSMETIC_JS}",
            engine::page_data(&page)
        ),
        &on_host,
    ));
    for script in &scripts {
        manager.add_script(script);
    }
    with(|s| {
        s.last.insert(
            tab,
            json!({
                "url": url,
                "hide": page.hide.len(),
                "procedural": page.procedural.len(),
                "generichide": page.generichide,
                "scriptlets_bytes": scriptlets.len(),
                "isolated_bytes": isolated.len(),
                // What the engine took for this page, and setting its scripts.
                "lookup_us": lookup.as_micros(),
                "trek_scripts": scripts.len(),
                "total_us": started.elapsed().as_micros(),
            }),
        );
        if let Some(m) = s.manager(&manager) {
            m.scripts.insert(host, scripts);
        }
    });
}

/// The host of a web page's address, as WebKit matches a script's by (no port).
fn host_of(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit('@').next()?;
    let host = match host.split_once(']') {
        Some((address, _)) => format!("{address}]"),
        None => host.split(':').next()?.to_ascii_lowercase(),
    };
    (!host.is_empty()).then_some(host)
}

/// `source` as a script of Trek's world for the pages `on_host`, in the page's own frame, before its
/// document.
fn in_world(source: &str, on_host: &str) -> UserScript {
    UserScript::for_world(
        source,
        UserContentInjectedFrames::TopFrame,
        UserScriptInjectionTime::Start,
        WORLD,
        &[on_host],
        &[],
    )
}

/// What tab `tab`'s page got (the shots driver's `state`).
pub fn last(tab: u64) -> Option<Value> {
    with(|s| s.last.get(&tab).cloned())
}

/// Answer a page's question (`ASK_JS`), asked through `manager`. The other pages on it, and one that
/// has gone since, don't know the id.
fn answered(manager: &UserContentManager, body: &str) {
    let Some(js) = with(|s| s.engine.clone()).and_then(|pages| answer(&pages, body)) else {
        return;
    };
    for (view, _) in with(|s| s.tabs_on(manager)) {
        view.evaluate_javascript(&js, Some(WORLD), None, None::<&Cancellable>, |_| {});
    }
}

/// The script that answers `body`, a question from `ASK_JS`; none for what isn't one.
fn answer(pages: &engine::Pages, body: &str) -> Option<String> {
    let asked: Value = serde_json::from_str(body).ok()?;
    let id = asked["id"].as_str()?;
    let answer = engine::answer(&pages.engine, &asked["message"]);
    Some(format!(
        "globalThis.__trekAdblockAnswer && globalThis.__trekAdblockAnswer({}, {answer})",
        json!(id)
    ))
}

/// Let the user pick an element on tab `tab`'s page (`cosmetic.js`'s picker): the selector they
/// picked, or `None` when they stopped.
pub fn pick(tab: u64) -> async_channel::Receiver<Option<String>> {
    let (tx, rx) = async_channel::bounded(1);
    let Some(view) = view_of(tab) else {
        let _ = tx.try_send(None);
        return rx;
    };
    view.call_async_javascript_function(
        "return globalThis.__trekAdblockPick ? await globalThis.__trekAdblockPick() : null;",
        None,
        Some(WORLD),
        None,
        None::<&Cancellable>,
        move |value| {
            let picked = value
                .ok()
                .filter(|v| v.is_string())
                .map(|v| v.to_str().to_string())
                .filter(|s| !s.is_empty());
            let _ = tx.try_send(picked);
        },
    );
    rx
}

/// Hide `selector` on tab `tab`'s page at once (what the user just picked).
pub fn hide_now(tab: u64, selector: &str) {
    let Some(view) = view_of(tab) else {
        return;
    };
    let js = format!(
        "globalThis.__trekAdblockHide && globalThis.__trekAdblockHide({})",
        json!(selector)
    );
    view.evaluate_javascript(&js, Some(WORLD), None, None::<&Cancellable>, |_| {});
}

/// Evaluate `script` (a plain script that ends in a JSON string) in an unseen view of its own,
/// with nothing of the user's in it (no website data kept): its answer. For uBlock Origin's
/// scriptlets (`scriptlets::bundle`), which only a JavaScript engine can read.
pub fn evaluate(script: String) -> async_channel::Receiver<Result<String, String>> {
    let (tx, rx) = async_channel::bounded(1);
    if !crate::linux_gtk::is_ready() {
        let _ = tx.try_send(Err("GTK isn't running.".into()));
        return rx;
    }
    let view = WebView::builder()
        .web_context(&webkit2gtk::WebContext::new_ephemeral())
        .build();
    let keep = view.clone();
    view.evaluate_javascript(&script, None, None, None::<&Cancellable>, move |value| {
        // The view, until it has answered.
        let _keep = keep;
        let _ = tx.try_send(match value {
            Err(e) => Err(e.to_string()),
            Ok(v) if v.is_string() => Ok(v.to_str().to_string()),
            Ok(_) => Err("It didn't answer with text.".to_string()),
        });
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::{answer, engine, host_of, wants_lists};

    #[test]
    fn a_page_and_its_popups_go_without_the_lists_together() {
        let allowed = vec!["example.com".to_string()];
        let wants = |on, urls: &[&str]| wants_lists(on, &allowed, urls.iter().copied());
        assert!(wants(true, &["https://news.example/"]));
        assert!(!wants(false, &["https://news.example/"]));
        assert!(!wants(true, &["https://www.example.com/"]));
        assert!(!wants(
            true,
            &["https://login.example/", "https://example.com/"]
        ));
        // Trek's own page and a file take them, a view with no page yet doesn't count.
        assert!(wants(true, &["trek://newtab/", ""]));
        assert!(!wants(true, &[""]));
    }

    #[test]
    fn a_pages_scripts_are_for_its_host() {
        assert_eq!(
            host_of("https://www.Example.com:8443/a").as_deref(),
            Some("www.example.com")
        );
        assert_eq!(host_of("http://[::1]:3000/").as_deref(), Some("[::1]"));
        assert_eq!(host_of("file:///tmp/a.html"), None);
        assert_eq!(host_of("trek://newtab/"), None);
    }

    #[test]
    fn a_pages_question_is_answered_by_its_id() {
        let pages = engine::Pages {
            engine: engine::engine(
                &[engine::Source {
                    list: None,
                    text: "##.ad-banner\n##.kept".into(),
                }],
                "",
                vec![],
            ),
            isolated: Default::default(),
        };
        let asked = r#"{"id":"7-1","message":{"kind":"generic","classes":["ad-banner","kept"],"ids":[],"exceptions":[".kept"]}}"#;
        assert_eq!(
            answer(&pages, asked).as_deref(),
            Some(
                r#"globalThis.__trekAdblockAnswer && globalThis.__trekAdblockAnswer("7-1", [".ad-banner"])"#
            )
        );
        // Not a question of Trek's: nothing runs. An id is only ever a string there.
        assert_eq!(answer(&pages, "not json"), None);
        assert_eq!(answer(&pages, r#"{"message":{"kind":"generic"}}"#), None);
        let odd = r#"{"id":"\"); alert(1); (\"","message":{}}"#;
        assert_eq!(
            answer(&pages, odd).as_deref(),
            Some(
                r#"globalThis.__trekAdblockAnswer && globalThis.__trekAdblockAnswer("\"); alert(1); (\"", null)"#
            )
        );
    }
}
