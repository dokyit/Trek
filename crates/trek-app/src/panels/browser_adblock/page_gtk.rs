//! Trek's ad blocker in the Browser's pages on Linux: `page.rs`'s work, over WebKitGTK. Each
//! tab's view is told as its page starts to load (WebKit asks Trek about the page's response
//! before its document exists, so what's set by then is there for its first script), and gets:
//!
//! - **The lists' network filters**, as WebKitGTK's content filters (`webkit`), unless the site is
//!   one the user let through.
//! - **The page's own scripts**: uBlock Origin's scriptlets for that site in the page's world, and
//!   Trek's cosmetic script (`cosmetic.js`) in a script world of its own that the page can't see.
//!
//! WebKitGTK takes a script off by the script itself, so each tab's are kept here and nobody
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
    LoadEvent, UserContentInjectedFrames, UserContentManagerExt as _, UserScript,
    UserScriptInjectionTime, WebView, WebViewExt as _,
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
  let n = 0;
  globalThis.__trekAdblockAsk = (message) => new Promise((done) => {
    const id = `${PAGE}-${++n}`;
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
    /// Whether the lists are on it now.
    lists: bool,
    /// Trek's scripts on it, for the page it shows.
    scripts: Vec<UserScript>,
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
    /// Counts pages: each one's questions are told apart by it.
    pages: u64,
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
    let (old, tabs) = with(|s| {
        s.on = on;
        s.allowed = allowed;
        if engine.is_some() {
            s.engine = engine;
        }
        let old = std::mem::replace(&mut s.lists, lists);
        let tabs: Vec<(u64, WebView)> = s
            .tabs
            .iter_mut()
            .filter_map(|(k, t)| {
                t.lists = false;
                Some((*k, t.view.upgrade()?))
            })
            .collect();
        (old, tabs)
    });
    for (tab, view) in tabs {
        // Off the old lists first, then the current ones for its page.
        webkit::apply_to(&view, &old, &[]);
        let url = view.uri().map(|u| u.to_string()).unwrap_or_default();
        lists_for(tab, &view, &url);
    }
}

/// Put the lists on tab `tab`'s view, or take them off, for a page on `url`.
fn lists_for(tab: u64, view: &WebView, url: &str) {
    let (want, has, lists) = with(|s| {
        (
            super::blocks(s.on, &s.allowed, url)
                || (s.on && super::site_of(url).is_none() && !url.is_empty()),
            s.tabs.get(&tab).is_some_and(|t| t.lists),
            s.lists.clone(),
        )
    });
    if want == has {
        return;
    }
    if want {
        webkit::apply_to(view, &[], &lists);
    } else {
        webkit::apply_to(view, &lists, &[]);
    }
    with(|s| {
        if let Some(t) = s.tabs.get_mut(&tab) {
            t.lists = want;
        }
    });
}

/// Give tab `tab`'s view (`wv`) the blocker: its handler, and the lists and scripts for each page
/// it goes to.
pub fn install(wv: &wry::WebView, tab: u64) {
    use wry::WebViewExtUnix as _;
    let view = wv.webview();
    let Some(manager) = view.user_content_manager() else {
        return;
    };
    manager.register_script_message_handler_in_world(HANDLER, WORLD);
    let page = view.downgrade();
    manager.connect_script_message_received(Some(HANDLER), move |_, message| {
        if let (Some(view), Some(body)) = (page.upgrade(), message.js_value()) {
            answered(&view, &body.to_string());
        }
    });
    with(|s| {
        s.tabs.insert(
            tab,
            Tab {
                view: view.downgrade(),
                lists: false,
                scripts: vec![],
            },
        )
    });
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
    with(|s| {
        s.tabs.remove(&tab);
        s.last.remove(&tab);
    });
}

/// Tab `tab`'s view starts to go to `url`: the lists on or off for it, and the page's scripts in
/// place of the last page's.
fn navigating(tab: u64, view: &WebView, url: &str) {
    if !with(|s| s.tabs.contains_key(&tab)) {
        return;
    }
    lists_for(tab, view, url);
    let Some(manager) = view.user_content_manager() else {
        return;
    };
    let old = with(|s| {
        s.tabs
            .get_mut(&tab)
            .map(|t| std::mem::take(&mut t.scripts))
            .unwrap_or_default()
    });
    for script in &old {
        manager.remove_script(script);
    }
    let started = std::time::Instant::now();
    let (on, pages, serial) = with(|s| {
        s.pages += 1;
        (
            super::blocks(s.on, &s.allowed, url),
            s.engine.clone(),
            s.pages,
        )
    });
    let Some(pages) = pages.filter(|_| on) else {
        with(|s| s.last.remove(&tab));
        return;
    };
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
            &[],
            &[],
        ));
    }
    // uBlock Origin's isolated-world scriptlets, in Trek's world, where the page can't see them.
    let isolated = engine::wrap_script(&isolated);
    if !isolated.is_empty() {
        scripts.push(in_world(&isolated));
    }
    let ask = ASK_JS.replace("${PAGE}", &serial.to_string());
    scripts.push(in_world(&format!(
        "globalThis.__trekAdblock = {};\n{ask}{COSMETIC_JS}",
        engine::page_data(&page)
    )));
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
        if let Some(t) = s.tabs.get_mut(&tab) {
            t.scripts = scripts;
        }
    });
}

/// `source` as a script of Trek's world, in the page's own frame, before its document.
fn in_world(source: &str) -> UserScript {
    UserScript::for_world(
        source,
        UserContentInjectedFrames::TopFrame,
        UserScriptInjectionTime::Start,
        WORLD,
        &[],
        &[],
    )
}

/// What tab `tab`'s page got (the shots driver's `state`).
pub fn last(tab: u64) -> Option<Value> {
    with(|s| s.last.get(&tab).cloned())
}

/// Answer a page's question (`ASK_JS`). A page that has gone since doesn't know the id.
fn answered(view: &WebView, body: &str) {
    let Some(js) = with(|s| s.engine.clone()).and_then(|pages| answer(&pages, body)) else {
        return;
    };
    view.evaluate_javascript(&js, Some(WORLD), None, None::<&Cancellable>, |_| {});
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
    use super::{answer, engine};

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
