//! Linux: what WebKitGTK tells about a tab's page, as `webkit.rs` hears WebKit on the Mac and
//! `webview2.rs` WebView2 on Windows. wry covers navigation, titles, IPC and downloads; this
//! adds the rest:
//!
//! - A page's `alert`, `confirm` and `prompt` (and its "leave this page?") go to Trek's bar.
//!   Left to itself WebKitGTK draws its own dialog inside the page, and the page runs nothing (an
//!   agent's scripts included) until someone clicks it. WebKitGTK lets a `script-dialog` handler
//!   keep the dialog and close it later with the answer, so the page waits for the bar as it
//!   waits for its own dialog.
//! - A load that fails says why, on Trek's page (`Msg::LoadFailed`): WebKitGTK's GLib errors
//!   (GIO's, the resolver's, WebKit's own) given as the Mac's codes they mean, so `asks::load_failure`
//!   words them once for both.
//! - A page whose web process ends says so (`Msg::Crashed`).
//! - Camera, microphone and location ask on the bar too, and Trek keeps no answer. WebKit does:
//!   a camera or microphone allowed stays so for that site in that tab until the tab leaves it,
//!   without another question. WebKitGTK refuses a request nobody takes, without a word; the ones
//!   the bar has no question for (notifications, the screen) are still left to it.
//! - `window.open` and `target=_blank` get a real view, made inside WebKitGTK's `create` signal and
//!   related to the page that asked (`MakePopup`), so the popup keeps `window.opener` and a sign-in
//!   can post its answer back. `window.close()` closes the tab. The popup's page runs on its
//!   opener's content manager.
//! - What a page is (its title, icon and address) is read by Trek's script in a world of its own
//!   (`PAGE_WORLD`), which says where it is, so a message on a content manager several pages share
//!   goes to the page it came from (`heard`). Trek's own pages reach Trek through it too.
//! - What Trek says of a page (the site that asks, where a message is from, a popup's header) goes
//!   by the page the view shows (`address`).
//! - A link only another app opens is asked about when the user led there, by a click, a key or an
//!   address Trek loads for them (`Msg::External`): WebKitGTK would fail the load.
//! - A download says which tab it came from (`downloads`).
//! - A picture of the page is WebKitGTK's own snapshot (`capture_png`).

use super::Msg;
use super::asks::{AskKind, LinkKind, Reply, link_kind, scheme_of};
use gtk::glib;
use gtk::glib::prelude::ObjectExt as _;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use webkit2gtk::{
    MediaCaptureState, PermissionRequest, PermissionRequestExt as _, ScriptDialog,
    ScriptDialogType, WebViewExt as _,
};

/// Makes the view a page opens (`window.open`), from its address and the view of the page that
/// asked. `None` refuses it (the page's `window.open` returns `null`).
pub type MakePopup = Box<dyn Fn(String, &webkit2gtk::WebView) -> Option<webkit2gtk::WebView>>;

/// What a page waits on the user for.
enum Waiting {
    Dialog(ScriptDialog),
    /// Let go of unanswered, WebKitGTK refuses it.
    Permission(PermissionRequest),
}

/// Ask ids: their own numbers, as each platform's are.
static NEXT_ASK: AtomicU64 = AtomicU64::new(1);

/// A tab's page.
struct Page {
    tab: u64,
    view: glib::WeakRef<webkit2gtk::WebView>,
    /// The address of the document the view shows: of its last load that committed. Before a
    /// popup's first, its opener's, whose blank document it is.
    at: String,
    /// Whether a load has committed here: `at` is this view's own.
    loaded: bool,
    /// The address Trek is loading here for the user, until a page commits.
    loading: Option<String>,
    tx: async_channel::Sender<Msg>,
}

thread_local! {
    /// What pages wait on, by ask id. GTK's: the main thread's alone.
    static WAITING: RefCell<HashMap<u64, Waiting>> = RefCell::new(HashMap::new());
    /// Every tab's page.
    static PAGES: RefCell<Vec<Page>> = const { RefCell::new(vec![]) };
}

/// The address of the page tab `tab` shows; "" before its first.
pub fn address(tab: u64) -> String {
    PAGES.with_borrow(|p| {
        let page = p.iter().find(|p| p.tab == tab);
        page.map(|p| p.at.clone()).unwrap_or_default()
    })
}

fn went_to(tab: u64, at: String) {
    PAGES.with_borrow_mut(|p| {
        if let Some(page) = p.iter_mut().find(|p| p.tab == tab) {
            page.at = at;
        }
    });
}

/// Whether tab `tab` shows a page it loaded itself, not the blank one a popup begins with.
pub fn has_loaded(tab: u64) -> bool {
    PAGES.with_borrow(|p| p.iter().any(|p| p.tab == tab && p.loaded))
}

/// Trek loads `url` in tab `tab` for the user.
pub fn loading(tab: u64, url: &str) {
    set_loading(tab, Some(url.to_string()));
}

fn set_loading(tab: u64, url: Option<String>) {
    PAGES.with_borrow_mut(|p| {
        if let Some(page) = p.iter_mut().find(|p| p.tab == tab) {
            page.loading = url;
        }
    });
}

/// Whether the user led tab `tab` to `target`, another app's address: by their own click or key,
/// or with an address Trek is loading for them (itself, or what it redirects to).
fn users_own(tab: u64, target: &str, action: &mut webkit2gtk::NavigationAction) -> bool {
    let loading = PAGES.with_borrow(|p| {
        let page = p.iter().find(|p| p.tab == tab);
        page.and_then(|p| p.loading.clone())
    });
    let own = action.is_user_gesture()
        || loading.is_some_and(|url| url == target || action.is_redirect());
    if !own {
        tracing::info!("browser: tab {tab}'s page went to an app's address by itself: not asked");
    }
    own
}

/// The address of the page a load just put in `view`, from the page's own request.
fn committed(view: &webkit2gtk::WebView) -> String {
    use webkit2gtk::WebResourceExt as _;
    let page = view.main_resource().and_then(|page| page.uri());
    landed(
        page.as_deref(),
        view.uri().map(|u| u.to_string()).unwrap_or_default(),
    )
}

/// `committed`, from the page's request (none: a page the view kept) and the view's address, which
/// is the fuller one where they agree (it has the fragment).
fn landed(page: Option<&str>, view: String) -> String {
    match page {
        Some(page) if !super::same_origin(page, &view) => page.to_string(),
        _ => view,
    }
}

/// The address tab `tab`'s load put there, where the view said `url`: the page's own, unless the
/// two are on one site (a page may have given itself another address there).
pub fn loaded_address(tab: u64, url: String) -> String {
    let at = address(tab);
    landed((!at.is_empty()).then_some(at.as_str()), url)
}

/// Popup `tab` holds its opener's blank document until its first page.
pub fn opened_by(tab: u64, opener: u64) {
    went_to(tab, address(opener));
}

/// Each tab whose page runs on `manager`: the tab, its view, the address of the page it shows, and
/// its panel.
pub fn pages_on(
    manager: &webkit2gtk::UserContentManager,
) -> Vec<(u64, webkit2gtk::WebView, String, async_channel::Sender<Msg>)> {
    PAGES.with_borrow(|p| {
        p.iter()
            .filter_map(|p| {
                let view = p.view.upgrade()?;
                (view.user_content_manager().as_ref() == Some(manager))
                    .then(|| (p.tab, view, p.at.clone(), p.tx.clone()))
            })
            .collect()
    })
}

/// Tab `tab`'s view is gone.
pub fn forget(tab: u64) {
    PAGES.with_borrow_mut(|p| p.retain(|p| p.tab != tab));
}

/// Trek's script world for what a page is, and its message handler there. The page's own scripts
/// have neither.
const PAGE_WORLD: &str = "trek-page";
const PAGE_HANDLER: &str = "trekPage";

/// In Trek's world of each page: `window.ipc` for the scripts Trek runs there, an address the page
/// gave itself (`MOVED_JS`), and what Trek's own pages say (`browser_start.html`'s `post`).
const PAGE_WORLD_JS: &str = r#"(() => {
  if (window.ipc) return;
  const say = (text) => { try { window.webkit.messageHandlers.trekPage.postMessage(text); } catch (_) {} };
  Object.defineProperty(window, 'ipc', { value: Object.freeze({ postMessage: say }) });
  document.addEventListener('trek-moved', () => say(JSON.stringify({ t: 'url', url: location.href })));
  if (location.protocol !== 'trek:') return;
  document.addEventListener('trek-says', () => {
    try {
      const { t, q } = JSON.parse(document.documentElement.getAttribute('data-trek-says'));
      say(JSON.stringify({ t, q, url: location.href }));
    } catch (_) {}
  });
})();
"#;

/// In the page's own world, where its script calls `history`: has Trek's world look again.
const MOVED_JS: &str = r#"(() => {
  for (const k of ['pushState', 'replaceState']) {
    const orig = history[k];
    history[k] = function () { const r = orig.apply(this, arguments); document.dispatchEvent(new Event('trek-moved')); return r; };
  }
})();"#;

/// Have the pages on `manager` say what they are, with `init` (Trek's script for the user's own
/// pages; a site's panel has none) in Trek's world.
fn listen(manager: &webkit2gtk::UserContentManager, init: Option<&str>) {
    use webkit2gtk::{
        UserContentInjectedFrames::TopFrame, UserContentManagerExt as _, UserScript,
        UserScriptInjectionTime::Start,
    };
    manager.connect_script_message_received(Some(PAGE_HANDLER), |manager, message| {
        if let Some(body) = message.js_value() {
            heard(manager, &body.to_string());
        }
    });
    manager.register_script_message_handler_in_world(PAGE_HANDLER, PAGE_WORLD);
    let world = format!("{PAGE_WORLD_JS}{}", init.unwrap_or_default());
    manager.add_script(&UserScript::for_world(
        &world,
        TopFrame,
        Start,
        PAGE_WORLD,
        &[],
        &[],
    ));
    if init.is_some() {
        manager.add_script(&UserScript::new(MOVED_JS, TopFrame, Start, &[], &[]));
    }
}

/// A message from Trek's script in a page on `manager`, which a page shares with the popups it
/// opened: to the panel, as from the tab it came from.
fn heard(manager: &webkit2gtk::UserContentManager, body: &str) {
    let pages: Vec<(u64, String, String, async_channel::Sender<Msg>)> = pages_on(manager)
        .into_iter()
        .map(|(tab, view, at, tx)| {
            let uri = view.uri().map(|u| u.to_string()).unwrap_or_default();
            (tab, uri, at, tx)
        })
        .collect();
    let addresses: Vec<(&str, &str)> = pages
        .iter()
        .map(|(_, uri, at, _)| (uri.as_str(), at.as_str()))
        .collect();
    for ix in senders(&addresses, body) {
        let (tab, _, at, tx) = &pages[ix];
        if let Some(origin) = super::page_sender(at) {
            let _ = tx.try_send(Msg::Ipc {
                tab: *tab,
                origin,
                body: body.to_string(),
            });
        }
    }
}

/// Which of the pages (each the view's address and that of the page it shows) message `body` is
/// from: the one at the address Trek's script says it's at, which is on Trek's own pages only for
/// a page of Trek's. A page alone has its messages whatever its address has become since.
fn senders(pages: &[(&str, &str)], body: &str) -> Vec<usize> {
    let said: Option<serde_json::Value> = serde_json::from_str(body).ok();
    let Some(url) = said.as_ref().and_then(|m| m["url"].as_str()) else {
        return vec![];
    };
    let treks = |url: &str| url.starts_with("trek://");
    (0..pages.len())
        .filter(|ix| {
            let (view, page) = pages[*ix];
            treks(page) == treks(url) && (pages.len() == 1 || view == url)
        })
        .collect()
}

thread_local! {
    /// Downloads that started and haven't been given a place yet: their address and tab.
    static STARTED: RefCell<Vec<(u64, String, u64)>> = const { RefCell::new(vec![]) };
    /// The contexts whose downloads are heard: every view on one shares its downloads.
    static HEARD: RefCell<Vec<webkit2gtk::WebContext>> = const { RefCell::new(vec![]) };
}

/// Note which tab each download of `view`'s context comes from.
fn downloads(view: &webkit2gtk::WebView) {
    use webkit2gtk::{DownloadExt as _, URIRequestExt as _, WebContextExt as _};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let Some(context) = view.context() else {
        return;
    };
    if HEARD.with_borrow(|h| h.contains(&context)) {
        return;
    }
    HEARD.with_borrow_mut(|h| h.push(context.clone()));
    context.connect_download_started(|_, download| {
        let Some(url) = download.request().and_then(|r| r.uri()) else {
            return;
        };
        let from = download.web_view();
        let tab = PAGES.with_borrow(|p| {
            let page = p.iter().find(|p| p.view.upgrade() == from);
            page.filter(|_| from.is_some()).map_or(0, |p| p.tab)
        });
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        STARTED.with_borrow_mut(|s| s.push((id, url.to_string(), tab)));
        // One that fails before it's given a place is asked about no more.
        download.connect_failed(move |_, _| STARTED.with_borrow_mut(|s| s.retain(|d| d.0 != id)));
    });
}

/// The tab the download of `url`, now given its place, came from; 0 when WebKitGTK didn't say.
pub fn download_from(url: &str) -> u64 {
    STARTED.with_borrow_mut(|s| {
        let ix = s.iter().position(|(_, u, _)| u == url);
        ix.map_or(0, |ix| s.remove(ix).2)
    })
}

/// Keep `waiting` for the user and tell the panel. Whether there was a panel to ask.
fn ask(
    tab: u64,
    tx: &async_channel::Sender<Msg>,
    site: String,
    kind: AskKind,
    waiting: Waiting,
) -> bool {
    let id = NEXT_ASK.fetch_add(1, Ordering::Relaxed);
    WAITING.with(|w| w.borrow_mut().insert(id, waiting));
    let asked = tx
        .try_send(Msg::Ask {
            tab,
            id,
            site,
            kind,
        })
        .is_ok();
    if !asked {
        WAITING.with(|w| w.borrow_mut().remove(&id));
    }
    asked
}

/// An isolated capture run uses WebKitGTK's stand-in camera and microphone in view `built`: a check
/// must not turn on the real ones, and CI's machine has none. `navigator.mediaDevices` with it: some
/// versions have it off, and a check of the engine's answer needs it asked.
#[cfg(feature = "shots")]
pub fn stand_in_devices(built: &wry::WebView) {
    use webkit2gtk::SettingsExt as _;
    use wry::WebViewExtUnix as _;
    if !trek_core::paths::isolated() {
        return;
    }
    if let Some(settings) = webkit2gtk::WebViewExt::settings(&built.webview()) {
        settings.set_enable_media_stream(true);
        settings.set_enable_mock_capture_devices(true);
    }
}

/// Tell the panel what tab `tab`'s page does that wry doesn't say, and open its popups with
/// `popup`. `init` is Trek's script for the user's own pages (`listen`). Before the first page.
pub fn hook(
    built: &wry::WebView,
    tab: u64,
    tx: async_channel::Sender<Msg>,
    init: Option<&str>,
    popup: MakePopup,
) {
    use wry::WebViewExtUnix as _;
    let view = built.webview();
    if let Some(settings) = webkit2gtk::WebViewExt::settings(&view) {
        use webkit2gtk::SettingsExt as _;
        // A page's `window.open` reaches `create` (below), as WKWebView's does on the Mac:
        // WebKitGTK otherwise drops one no click started.
        settings.set_javascript_can_open_windows_automatically(true);
        // `navigator.mediaDevices`: off unless asked for in some versions.
        settings.set_enable_media_stream(true);
    }
    #[cfg(feature = "shots")]
    stand_in_devices(built);
    let manager = view.user_content_manager();
    let shared = PAGES.with_borrow_mut(|pages| {
        pages.retain(|p| p.tab != tab && p.view.upgrade().is_some());
        let shared = pages.iter().filter_map(|p| p.view.upgrade());
        let shared = shared
            .into_iter()
            .any(|v| v.user_content_manager() == manager);
        pages.push(Page {
            tab,
            view: view.downgrade(),
            at: String::new(),
            loaded: false,
            loading: None,
            tx: tx.clone(),
        });
        shared
    });
    view.connect_load_changed(move |view, event| {
        if event == webkit2gtk::LoadEvent::Committed {
            went_to(tab, committed(view));
            PAGES.with_borrow_mut(|p| {
                if let Some(page) = p.iter_mut().find(|p| p.tab == tab) {
                    page.loaded = true;
                }
            });
            set_loading(tab, None);
        }
    });
    let opens = tx.clone();
    view.connect_create(move |view, action| {
        use webkit2gtk::{URIRequestExt as _, glib::Cast as _};
        let url = action
            .request()
            .and_then(|r| r.uri())
            .map(|u| u.to_string())
            .unwrap_or_default();
        match popup_goes(&url) {
            // An address another app opens gets no view: the bar asks about it.
            PopupGoes::App => {
                if users_own(tab, &url, &mut action.clone()) {
                    let _ = opens.try_send(Msg::External { tab, url });
                }
                return None;
            }
            // A file of this computer's opens in no popup: the user is asked in the opener's tab,
            // and a yes opens it there (`file_gate`).
            PopupGoes::File => {
                let _ = opens.try_send(Msg::LocalFile { tab, url });
                return None;
            }
            PopupGoes::View => {}
        }
        // A link out of a site's page, in a window of its own, goes to the person's own browser.
        // One the page's script opened may be a sign-in window, which stays: that shows by the
        // size it asks for, which WebKitGTK says as the window is to show (`Msg::Popup`).
        let here = address(tab);
        if action.navigation_type() == webkit2gtk::NavigationType::LinkClicked
            && super::site::leaves(tab, &here, &url)
        {
            let _ = opens.try_send(Msg::Outside(url));
            return None;
        }
        let url = if url.is_empty() {
            "about:blank".to_string()
        } else {
            url
        };
        popup(url, view).map(|made| made.upcast::<gtk::Widget>())
    });
    // wry took this signal by destroying the view, which left the tab empty and unheard of
    // (vendor/lb-wry, "Trek:").
    let closes = tx.clone();
    view.connect_close(move |_| {
        let _ = closes.try_send(Msg::Closed(tab));
    });
    let requests = tx.clone();
    view.connect_permission_request(move |view, request| {
        use webkit2gtk::glib::object::Cast as _;
        let kind = if request.is::<webkit2gtk::GeolocationPermissionRequest>() {
            Some(AskKind::Location)
        } else if let Some(media) = request.downcast_ref::<webkit2gtk::UserMediaPermissionRequest>()
        {
            use webkit2gtk::UserMediaPermissionRequestExt as _;
            media_kind(
                media.is_for_video_device(),
                media.is_for_audio_device(),
                for_screen(media),
            )
        } else if request.is::<webkit2gtk::DeviceInfoPermissionRequest>() {
            // The names of the cameras and microphones, for a page that uses one the user
            // allowed (a call's list of devices); any other page gets none.
            if !captures(view) {
                return false;
            }
            request.allow();
            return true;
        } else {
            None
        };
        // The rest as WebKitGTK decides: no, but for holding the pointer.
        let Some(kind) = kind else {
            return false;
        };
        ask(
            tab,
            &requests,
            site_of(&address(tab)),
            kind,
            Waiting::Permission(request.clone()),
        )
    });
    // Once for each manager: a popup has its opener's.
    if let Some(manager) = manager.filter(|_| !shared) {
        listen(&manager, init);
    }
    downloads(&view);
    let dialogs = tx.clone();
    view.connect_script_dialog(move |_, dialog| {
        let message = dialog.message().map(|m| m.to_string()).unwrap_or_default();
        let kind = match dialog.dialog_type() {
            ScriptDialogType::Alert => AskKind::Alert(message),
            ScriptDialogType::Prompt => AskKind::Prompt {
                message,
                default: dialog
                    .prompt_get_default_text()
                    .map(|d| d.to_string())
                    .unwrap_or_default(),
            },
            // A confirm, and the page asking to be let go of.
            _ => AskKind::Confirm(message),
        };
        let site = site_of(&address(tab));
        // No panel to ask: WebKitGTK's own dialog, as before.
        ask(tab, &dialogs, site, kind, Waiting::Dialog(dialog.clone()))
    });
    // A file of this computer's the tab wasn't allowed is refused (below). And while an agent's
    // action that wasn't approved as a submission runs in this tab, a form submission to another
    // site is refused: `agent.js` checks the element again before it acts, but the page's own
    // handlers can still move the form in between.
    let guarded = tx.clone();
    view.connect_decide_policy(move |_, decision, kind| {
        use webkit2gtk::{
            NavigationPolicyDecisionExt as _, NavigationType, PolicyDecisionExt as _,
            PolicyDecisionType, URIRequestExt as _, glib::Cast as _,
        };
        if kind != PolicyDecisionType::NavigationAction {
            return false;
        }
        let Some(mut action) = decision
            .downcast_ref::<webkit2gtk::NavigationPolicyDecision>()
            .and_then(|d| d.navigation_action())
        else {
            return false;
        };
        // A file of this computer's that Trek didn't load in this tab for the user, whatever
        // asked for it (a link, the page's script, a frame): refused, and the user asked
        // (`file_gate`). A page's `window.open` of one is asked about the same (`create`, above).
        let target = action
            .request()
            .and_then(|r| r.uri())
            .map(|u| u.to_string())
            .unwrap_or_default();
        if !super::file_gate::allows(tab, &target) {
            decision.ignore();
            let _ = guarded.try_send(Msg::LocalFile { tab, url: target });
            return true;
        }
        // An address another app opens (`mailto:`): the bar asks, when the user led there (a
        // sign-in's redirects included).
        if link_kind(&target) == LinkKind::App {
            decision.ignore();
            if users_own(tab, &target, &mut action) {
                let _ = guarded.try_send(Msg::External { tab, url: target });
            }
            return true;
        }
        // A link out of a site's page goes to the person's own browser (`site`).
        let here = address(tab);
        if action.navigation_type() == NavigationType::LinkClicked
            && super::site::leaves(tab, &here, &target)
        {
            decision.ignore();
            let _ = guarded.try_send(Msg::Outside(target));
            return true;
        }
        if !super::form_guarded(tab) {
            return false;
        }
        if !matches!(
            action.navigation_type(),
            NavigationType::FormSubmitted | NavigationType::FormResubmitted
        ) {
            return false;
        }
        let url = action
            .request()
            .and_then(|r| r.uri())
            .map(|u| u.to_string())
            .unwrap_or_default();
        let current = address(tab);
        let foreign = match (super::origin_of(&url), super::origin_of(&current)) {
            (Some(a), Some(b)) => !a.eq_ignore_ascii_case(b),
            _ => false,
        };
        if !foreign {
            return false;
        }
        decision.ignore();
        let _ = guarded.try_send(Msg::SubmitBlocked { tab, url });
        true
    });
    let failures = tx.clone();
    view.connect_load_failed(move |_, _, url, error| {
        let (domain, code) = as_webkit_error(error.domain().as_str(), error_code(error));
        PAGES.with_borrow_mut(|p| {
            let page = p.iter_mut().find(|p| p.tab == tab);
            // One cancelled may have made way for the load Trek has since begun.
            if let Some(page) = page.filter(|p| code != -999 || p.loading.as_deref() == Some(url)) {
                page.loading = None;
            }
        });
        // WebKitGTK's own error page stays away: Trek's says why instead (or nothing, for a load
        // that was only cancelled or replaced).
        failures
            .try_send(Msg::LoadFailed {
                tab,
                url: url.to_string(),
                domain: domain.to_string(),
                code,
            })
            .is_ok()
    });
    view.connect_web_process_terminated(move |_, reason| {
        tracing::warn!("browser: tab {tab}'s web process ended ({reason:?})");
        let _ = tx.try_send(Msg::Crashed(tab));
    });
}

/// Where a page's `window.open` of an address goes.
#[derive(Debug, PartialEq, Eq)]
enum PopupGoes {
    View,
    App,
    File,
}

fn popup_goes(url: &str) -> PopupGoes {
    if super::file_gate::is_file(url) {
        PopupGoes::File
    } else if link_kind(url) == LinkKind::App {
        PopupGoes::App
    } else {
        PopupGoes::View
    }
}

/// What the bar asks for a page's `getUserMedia`. `None` for the screen (`getDisplayMedia`), which
/// it has no question for, and for a request that names no device.
fn media_kind(video: bool, audio: bool, screen: bool) -> Option<AskKind> {
    match (screen, video, audio) {
        (true, ..) | (false, false, false) => None,
        (false, true, true) => Some(AskKind::CameraAndMicrophone),
        (false, true, false) => Some(AskKind::Camera),
        (false, false, true) => Some(AskKind::Microphone),
    }
}

/// Whether a media request is for the screen or a window of it.
fn for_screen(request: &webkit2gtk::UserMediaPermissionRequest) -> bool {
    use gtk::glib::translate::ToGlibPtr as _;
    // SAFETY: a live request of the type asked for; the function only reads it.
    unsafe {
        webkit2gtk::ffi::webkit_user_media_permission_is_for_display_device(
            request.to_glib_none().0,
        ) != 0
    }
}

/// Whether the page uses the camera or microphone (muted ones included).
fn captures(view: &webkit2gtk::WebView) -> bool {
    view.camera_capture_state() != MediaCaptureState::None
        || view.microphone_capture_state() != MediaCaptureState::None
}

/// Whether the page plays sound, or uses the camera or microphone: a tab that does isn't
/// suspended (`suspend`).
pub fn plays_media(built: &wry::WebView) -> bool {
    use wry::WebViewExtUnix as _;
    let view = built.webview();
    view.is_playing_audio() || captures(&view)
}

/// Call `show` once popup `view` is to show, with the size its page asked for, if it did. Call
/// inside `create`: WebKitGTK puts the size asked for on the view as that signal returns, and by
/// the time the view is to show it has put one there whether or not one was.
pub fn when_ready(view: &webkit2gtk::WebView, show: impl Fn(Option<(f64, f64)>) + 'static) {
    let asked = Rc::new(Cell::new(None));
    let (kept, made) = (asked.clone(), view.downgrade());
    // Ahead of WebKit's own work, which comes at a lower priority.
    glib::idle_add_local_full(glib::Priority::HIGH, move || {
        use webkit2gtk::WindowPropertiesExt as _;
        if let Some(properties) = made.upgrade().and_then(|v| v.window_properties()) {
            let size = properties.geometry();
            kept.set(asked_size(size.width(), size.height()));
        }
        glib::ControlFlow::Break
    });
    view.connect_ready_to_show(move |_| show(asked.get()));
}

/// A window's size as WebKitGTK gives it: nothing where the page asked for none.
fn asked_size(width: i32, height: i32) -> Option<(f64, f64)> {
    (width > 0 && height > 0).then_some((f64::from(width), f64::from(height)))
}

/// The app that opens `url` in this desktop session, by its name; `None` when none does.
pub fn app_for(url: &str) -> Option<String> {
    use gtk::gio::prelude::AppInfoExt as _;
    let scheme = scheme_of(url)?.to_ascii_lowercase();
    gtk::gio::AppInfo::default_for_uri_scheme(&scheme).map(|app| app.name().to_string())
}

/// The page as WebKitGTK draws it, as a PNG at the view's size in device pixels, whether or not
/// the view is on screen.
pub fn capture_png(built: &wry::WebView) -> async_channel::Receiver<Result<Vec<u8>, String>> {
    use wry::WebViewExtUnix as _;
    let (tx, rx) = async_channel::bounded(1);
    built.webview().snapshot(
        webkit2gtk::SnapshotRegion::Visible,
        webkit2gtk::SnapshotOptions::NONE,
        None::<&gtk::gio::Cancellable>,
        move |drawn| match drawn.map_err(|e| e.to_string()).and_then(pixels) {
            // Encoded off the main thread, which has only copied the pixels.
            Ok(picture) => {
                std::thread::spawn(move || {
                    let _ = tx.try_send(png_of(&picture));
                });
            }
            Err(e) => {
                let _ = tx.try_send(Err(e));
            }
        },
    );
    rx
}

/// The same as pixels.
pub fn capture_pixels(
    built: &wry::WebView,
) -> async_channel::Receiver<Result<image::RgbaImage, String>> {
    use wry::WebViewExtUnix as _;
    let (tx, rx) = async_channel::bounded(1);
    built.webview().snapshot(
        webkit2gtk::SnapshotRegion::Visible,
        webkit2gtk::SnapshotOptions::NONE,
        None::<&gtk::gio::Cancellable>,
        move |drawn| {
            let _ = tx.try_send(drawn.map_err(|e| e.to_string()).and_then(pixels));
        },
    );
    rx
}

/// A cairo surface's pixels.
fn pixels(surface: gtk::cairo::Surface) -> Result<image::RgbaImage, String> {
    let surface = gtk::cairo::ImageSurface::try_from(surface)
        .map_err(|_| "WebKitGTK's picture isn't an image")?;
    let (Ok(w), Ok(h), Ok(stride)) = (
        u32::try_from(surface.width()),
        u32::try_from(surface.height()),
        usize::try_from(surface.stride()),
    ) else {
        return Err("The page didn't draw.".into());
    };
    if !matches!(
        surface.format(),
        gtk::cairo::Format::ARgb32 | gtk::cairo::Format::Rgb24
    ) {
        return Err(format!("WebKitGTK's picture is {:?}", surface.format()));
    }
    let mut picture = None;
    surface
        .with_data(|data| picture = rgba_of(data, w, h, stride))
        .map_err(|e| e.to_string())?;
    picture.ok_or_else(|| "The page didn't draw.".into())
}

/// Cairo's pixels (a native-endian `u32` each: alpha, red, green, blue, the colours multiplied by
/// the alpha) as plain RGBA over white, which is what a page without a background is drawn on.
/// `None` for an empty picture, or fewer bytes than its size says.
fn rgba_of(data: &[u8], w: u32, h: u32, stride: usize) -> Option<image::RgbaImage> {
    let row = w as usize * 4;
    if w == 0 || h == 0 || stride < row || data.len() < stride * (h as usize - 1) + row {
        return None;
    }
    let mut out = Vec::with_capacity(row * h as usize);
    for line in data.chunks(stride).take(h as usize) {
        for px in line[..row].chunks_exact(4) {
            let [a, r, g, b] = u32::from_ne_bytes([px[0], px[1], px[2], px[3]]).to_be_bytes();
            let over = |c: u8| c.saturating_add(255 - a);
            out.extend([over(r), over(g), over(b), 255]);
        }
    }
    image::RgbaImage::from_raw(w, h, out)
}

fn png_of(picture: &image::RgbaImage) -> Result<Vec<u8>, String> {
    let mut out = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// Answer ask `id`, and let its page go on.
pub fn answer(id: u64, reply: &Reply) {
    let dialog = match WAITING.with(|w| w.borrow_mut().remove(&id)) {
        Some(Waiting::Dialog(dialog)) => dialog,
        Some(Waiting::Permission(request)) => {
            return match reply {
                Reply::No => request.deny(),
                _ => request.allow(),
            };
        }
        None => return,
    };
    match dialog.dialog_type() {
        ScriptDialogType::Alert => {}
        ScriptDialogType::Prompt => match reply {
            // Not set: the page's `prompt` returns null.
            Reply::No => {}
            Reply::Yes => dialog.prompt_set_text(""),
            Reply::Text(t) => dialog.prompt_set_text(t),
        },
        _ => dialog.confirm_set_confirmed(!matches!(reply, Reply::No)),
    }
    dialog.close();
}

/// End the page's web process, as a crash would (the capture build's `browser crash`).
#[cfg(feature = "shots")]
pub fn end_page_process(built: &wry::WebView) -> Result<usize, String> {
    use wry::WebViewExtUnix as _;
    built.webview().terminate_web_process();
    Ok(1)
}

/// A GLib error's code, which glib's `Error` keeps to itself (it compares one against a known
/// domain's enum only).
fn error_code(error: &gtk::glib::Error) -> i32 {
    use gtk::glib::translate::ToGlibPtr as _;
    let raw: *const gtk::glib::ffi::GError = error.to_glib_none().0;
    // SAFETY: a pointer to the error's own GError, valid while `error` is borrowed.
    unsafe { (*raw).code }
}

/// A WebKitGTK load error (a GLib error's domain and code) as the error WebKit gives on the Mac
/// for the same failure, which `asks::load_failure` puts in Trek's words. Unknown ones go as they
/// are: Trek's page then says the page couldn't be reached.
fn as_webkit_error(domain: &str, code: i32) -> (&str, i64) {
    const NS: &str = "NSURLErrorDomain";
    const WEBKIT: &str = "WebKitErrorDomain";
    match (domain, code) {
        // WebKitNetworkError: CANCELLED.
        ("WebKitNetworkError", 302) => (NS, -999),
        // WebKitPolicyError: FRAME_LOAD_INTERRUPTED_BY_POLICY_CHANGE (a download, a link handed
        // to another app), CANNOT_SHOW_URI, CANNOT_SHOW_MIME_TYPE, CANNOT_USE_RESTRICTED_PORT:
        // the codes WebKit has on the Mac too.
        ("WebKitPolicyError", code @ (100 | 101 | 102 | 103)) => (WEBKIT, i64::from(code)),
        // WebKitNetworkError: UNKNOWN_PROTOCOL; FILE_DOES_NOT_EXIST.
        ("WebKitNetworkError", 301) => (NS, -1002),
        ("WebKitNetworkError", 303) => (NS, -1100),
        // GResolverError: NOT_FOUND, TEMPORARY_FAILURE.
        ("g-resolver-error-quark", 0 | 1) => (NS, -1003),
        // GIOError: CONNECTION_REFUSED, TIMED_OUT, HOST_UNREACHABLE, NETWORK_UNREACHABLE.
        ("g-io-error-quark", 39) => (NS, -1004),
        ("g-io-error-quark", 24) => (NS, -1001),
        ("g-io-error-quark", 37 | 38) => (NS, -1009),
        // GTlsError: the certificate (WebKitGTK says most of these through its own signal, which
        // shows its page).
        ("g-tls-error-quark", _) => (NS, -1202),
        (domain, code) => (domain, i64::from(code)),
    }
}

/// The site a page is on, as the bar names it: its host (and port, when it has one of its own),
/// or its scheme (`file`), as `webkit.rs` names it from WebKit's origin.
fn site_of(url: &str) -> String {
    let (scheme, rest) = url.split_once(':').unwrap_or((url, ""));
    // A document a page made has that page's site in its address (`blob:https://…`).
    if scheme.eq_ignore_ascii_case("blob") {
        return site_of(rest);
    }
    // No host (`about:blank`, `data:`): whatever else is in there isn't one.
    let Some(rest) = rest.strip_prefix("//") else {
        return scheme.to_string();
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    if host.is_empty() {
        scheme.to_string()
    } else {
        host.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::super::asks::AskKind;
    use super::{
        PAGE_HANDLER, PAGE_WORLD_JS, PopupGoes, as_webkit_error, asked_size, landed, media_kind,
        png_of, popup_goes, rgba_of, senders, site_of,
    };

    #[test]
    fn the_bar_asks_for_the_devices_a_page_named() {
        assert_eq!(
            media_kind(true, true, false),
            Some(AskKind::CameraAndMicrophone)
        );
        assert_eq!(media_kind(true, false, false), Some(AskKind::Camera));
        assert_eq!(media_kind(false, true, false), Some(AskKind::Microphone));
        // The screen is never asked for as if it were the camera.
        assert_eq!(media_kind(true, false, true), None);
        assert_eq!(media_kind(false, false, false), None);
    }

    #[test]
    fn a_popup_gets_a_view_only_for_what_the_view_shows() {
        assert_eq!(popup_goes(""), PopupGoes::View);
        assert_eq!(popup_goes("about:blank"), PopupGoes::View);
        assert_eq!(popup_goes("https://example.com/"), PopupGoes::View);
        assert_eq!(popup_goes("mailto:a@example.com"), PopupGoes::App);
        assert_eq!(popup_goes("file:///etc/hosts"), PopupGoes::File);
    }

    #[test]
    fn only_a_popup_that_asked_for_a_size_has_one() {
        assert_eq!(asked_size(420, 320), Some((420., 320.)));
        assert_eq!(asked_size(0, 0), None);
        assert_eq!(asked_size(420, 0), None);
    }

    #[test]
    fn a_page_picture_keeps_its_colours_and_drops_the_padding() {
        let px = |argb: u32| argb.to_ne_bytes();
        // Two pixels a line and four bytes of padding, two lines.
        let mut data = vec![];
        data.extend(px(0xff10_2030));
        data.extend(px(0xffff_0000));
        data.extend([9; 4]);
        // Half see-through black, and nothing at all: over white.
        data.extend(px(0x8000_0000));
        data.extend(px(0x0000_0000));
        let picture = rgba_of(&data, 2, 2, 12).expect("a picture");
        assert_eq!(picture.get_pixel(0, 0).0, [0x10, 0x20, 0x30, 255]);
        assert_eq!(picture.get_pixel(1, 0).0, [255, 0, 0, 255]);
        assert_eq!(picture.get_pixel(0, 1).0, [127, 127, 127, 255]);
        assert_eq!(picture.get_pixel(1, 1).0, [255, 255, 255, 255]);
        let back = image::load_from_memory(&png_of(&picture).expect("a PNG")).expect("read");
        assert_eq!(back.to_rgba8(), picture);
        assert!(rgba_of(&data, 2, 3, 12).is_none(), "too few bytes");
        assert!(rgba_of(&[], 0, 0, 0).is_none());
    }

    #[test]
    fn a_dialog_names_the_site_its_page_is_on() {
        assert_eq!(site_of("https://example.com/a?b#c"), "example.com");
        assert_eq!(site_of("http://localhost:3000/"), "localhost:3000");
        assert_eq!(site_of("https://user@host.dev/x"), "host.dev");
        assert_eq!(site_of("file:///tmp/a.html"), "file");
        assert_eq!(site_of("blob:https://example.com/1-2"), "example.com");
        assert_eq!(site_of("data:text/html,https://example.com/"), "data");
        assert_eq!(site_of("about:blank"), "about");
        assert_eq!(site_of(""), "");
    }

    #[test]
    fn a_message_on_a_shared_manager_is_its_own_pages() {
        let same = |url| (url, url);
        let (a, b) = ("https://example.com/", "https://login.example.org/?a=1");
        let from = |pages: &[(&str, &str)], url: &str| {
            senders(pages, &format!(r#"{{"t":"meta","url":"{url}"}}"#))
        };
        let two = [same(a), same(b)];
        assert_eq!(from(&two, b), [1]);
        assert_eq!(from(&two, a), [0]);
        assert!(from(&two, "https://example.net/").is_empty());
        // A page alone may have given itself another address since.
        assert_eq!(from(&two[..1], "https://example.com/later"), [0]);
        // Trek's own pages, and only they, are at Trek's addresses.
        let start = "trek://newtab/";
        assert_eq!(from(&[same(start), same(b)], start), [0]);
        assert!(from(&[same(a)], start).is_empty());
        assert!(from(&[same(start)], a).is_empty());
        assert_eq!(from(&[(b, start), same(b)], b), [1]);
        // One that doesn't say where it is is nobody's.
        assert!(senders(&two, r#"{"t":"servers"}"#).is_empty());
        assert!(senders(&two[..1], r#"{"t":"servers"}"#).is_empty());
        assert!(senders(&two[..1], "anything").is_empty());
    }

    #[test]
    fn a_page_is_at_the_address_its_own_load_asked_for() {
        let view = || "https://example.com/a#part".to_string();
        assert_eq!(landed(Some("https://example.com/a"), view()), view());
        assert_eq!(
            landed(Some("https://example.org/b"), view()),
            "https://example.org/b"
        );
        assert_eq!(landed(Some("about:blank"), view()), "about:blank");
        // A page the view kept (Back) made no request.
        assert_eq!(landed(None, view()), view());
    }

    #[test]
    fn treks_script_posts_to_the_handler_trek_registers() {
        assert!(PAGE_WORLD_JS.contains(&format!("messageHandlers.{PAGE_HANDLER}.")));
        assert!(
            include_str!("../browser_start.html").contains("dataset.trekSays")
                && PAGE_WORLD_JS.contains("data-trek-says")
        );
    }

    #[test]
    fn a_failed_load_says_why_in_the_words_it_has_on_the_mac() {
        let words = |domain: &str, code: i32, url: &str| {
            let (domain, code) = as_webkit_error(domain, code);
            super::super::asks::load_failure(domain, code, url).map(|(_, why)| why)
        };
        assert!(
            words("g-io-error-quark", 39, "http://127.0.0.1:39999/")
                .is_some_and(|w| w.contains("running")),
            "a refused connection: is the server running"
        );
        assert!(
            words("WebKitPolicyError", 103, "http://127.0.0.1:9/")
                .is_some_and(|w| w.contains("kept")),
            "a port browsers keep pages off"
        );
        assert!(words("g-resolver-error-quark", 0, "https://nowhere.invalid/").is_some());
        assert_eq!(
            words("WebKitNetworkError", 302, "https://example.com/"),
            None,
            "cancelled"
        );
        assert_eq!(
            words("WebKitPolicyError", 102, "https://example.com/"),
            None,
            "a download"
        );
    }
}
