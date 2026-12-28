//! What WebKit needs from a browser that wry leaves out (macOS). Each view's UI and navigation
//! delegates are wrapped in Trek's own, which answer what they know and pass every other call to
//! wry's (`forwardingTargetForSelector:`):
//!
//! - `window.open` and `target=_blank` get a real view, made from the configuration WebKit hands
//!   over (same website data, and the page that opened it as `window.opener`), so a sign-in popup
//!   can post its answer back. wry's own answer is a separate window, or none.
//! - `window.close()` from a page its opener opened closes its tab.
//! - `alert`, `confirm`, `prompt`, camera, microphone and location go to the bar above the page
//!   (`asks.rs`); WebKit waits on the handler kept here until the user answers (`answer`).
//! - A link only another app opens (`mailto:`, `zoommtg:`…) is asked about rather than failing;
//!   ⌘-click and middle-click open a link in a new tab.
//! - A load that fails says why (`Msg::LoadFailed`), and a page whose process ends says so.
//!
//! WebKit reads which methods a delegate has when it's set, so the wrappers are set after wry's,
//! as each view is made (`hook`).

use super::Msg;
use super::asks::{AskKind, LinkKind, Reply, link_kind, restricted_port, scheme_of};
use super::owed::Owed;
use block2::{Block, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{
    DefinedClass as _, MainThreadMarker, MainThreadOnly, Message as _, define_class, msg_send,
};
use objc2_app_kit::NSEventModifierFlags;
use objc2_foundation::{NSError, NSString, NSURL};
use objc2_web_kit::{
    WKFrameInfo, WKNavigation, WKNavigationAction, WKNavigationDelegate, WKSecurityOrigin,
    WKUIDelegate, WKUserContentController, WKWebView, WKWebViewConfiguration, WKWindowFeatures,
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use wry::WebViewExtMacOS as _;

/// Makes the view a page opens (`window.open`): its URL, WebKit's configuration for it, and the
/// size the page asked for, the site of the frame in it that asked (`Msg::Popup`), and whether that
/// frame did so by itself. `None` refuses it (the page's `window.open` returns `null`).
pub type MakePopup = Box<
    dyn Fn(
        String,
        Retained<WKWebViewConfiguration>,
        Option<(f64, f64)>,
        Option<String>,
        bool,
    ) -> Option<Retained<WKWebView>>,
>;

/// WebKit's `WKPermissionDecision` and `WKNavigationActionPolicy` (both `NSInteger`).
const GRANT: isize = 1;
const DENY: isize = 2;
const POLICY_CANCEL: isize = 0;
const POLICY_ALLOW: isize = 1;

/// A WebKit handler waiting for the user's answer, by the ask's id. One let go of unanswered
/// (Trek exiting with a dialog up) says no first: WebKit raises an exception otherwise (`owed`).
enum Waiting {
    Alert(Owed<dyn Fn()>),
    Confirm(Owed<dyn Fn(Bool)>),
    Prompt(Owed<dyn Fn(*mut NSString)>),
    Permission(Owed<dyn Fn(isize)>),
}

impl Waiting {
    fn alert(done: &Block<dyn Fn()>) -> Self {
        Self::Alert(Owed::new(done.copy(), |done| done.call(())))
    }

    fn confirm(done: &Block<dyn Fn(Bool)>) -> Self {
        Self::Confirm(Owed::new(done.copy(), |done| done.call((Bool::NO,))))
    }

    fn prompt(done: &Block<dyn Fn(*mut NSString)>) -> Self {
        Self::Prompt(Owed::new(done.copy(), |done| {
            done.call((std::ptr::null_mut(),));
        }))
    }

    fn permission(decide: &Block<dyn Fn(isize)>) -> Self {
        Self::Permission(Owed::new(decide.copy(), |decide| decide.call((DENY,))))
    }
}

thread_local! {
    static WAITING: RefCell<HashMap<u64, (u64, Waiting)>> = RefCell::default();
    /// Each tab's wrappers: WebKit holds a delegate weakly, so they're kept here while the tab is.
    static HOOKS: RefCell<HashMap<u64, (Retained<TrekUiDelegate>, Retained<TrekNavigationDelegate>)>> =
        RefCell::default();
    /// Popups a frame opened by itself (`opened_by_itself`), while they're open.
    static BY_ITSELF: RefCell<HashSet<u64>> = RefCell::default();
}

static NEXT_ASK: AtomicU64 = AtomicU64::new(1);

/// Answer ask `id` (a no-op once answered: WebKit's handler is called exactly once).
pub fn answer(id: u64, reply: &Reply) {
    let Some((_, waiting)) = WAITING.with(|w| w.borrow_mut().remove(&id)) else {
        return;
    };
    let yes = !matches!(reply, Reply::No);
    match waiting {
        Waiting::Alert(done) => done.pay().call(()),
        Waiting::Confirm(done) => done.pay().call((Bool::new(yes),)),
        Waiting::Prompt(done) => match (done.pay(), reply) {
            (done, Reply::No) => done.call((std::ptr::null_mut(),)),
            (done, Reply::Yes) => {
                let text = NSString::new();
                done.call((Retained::as_ptr(&text).cast_mut(),));
            }
            (done, Reply::Text(t)) => {
                let text = NSString::from_str(t);
                done.call((Retained::as_ptr(&text).cast_mut(),));
            }
        },
        Waiting::Permission(done) => done.pay().call((if yes { GRANT } else { DENY },)),
    }
}

/// Answer everything tab `tab` still waits on with "no" (its tab closed, or its page is going).
pub fn answer_all(tab: u64) {
    let ids: Vec<u64> = WAITING.with(|w| {
        w.borrow()
            .iter()
            .filter(|(_, (t, _))| *t == tab)
            .map(|(id, _)| *id)
            .collect()
    });
    for id in ids {
        answer(id, &Reply::No);
    }
}

/// Answer everything every tab still waits on with "no": Trek is quitting. Each page gets its
/// answer while WebKit is all there, not as the app's last memory goes (`Waiting`).
pub fn answer_everything() {
    let ids: Vec<u64> = WAITING.with(|w| w.borrow().keys().copied().collect());
    for id in ids {
        answer(id, &Reply::No);
    }
}

/// Keep `waiting` for the user and tell the panel; if the panel's gone, the answer is "no" now.
fn ask(tab: u64, tx: &async_channel::Sender<Msg>, site: String, kind: AskKind, waiting: Waiting) {
    let id = NEXT_ASK.fetch_add(1, Ordering::Relaxed);
    WAITING.with(|w| w.borrow_mut().insert(id, (tab, waiting)));
    if tx
        .try_send(Msg::Ask {
            tab,
            id,
            site,
            kind,
        })
        .is_err()
    {
        answer(id, &Reply::No);
    }
}

/// The site a frame's page is on, as the bar names it: its host (and port, when it has one of
/// its own), or its scheme (`file`).
fn site_of(origin: &WKSecurityOrigin) -> String {
    let host = unsafe { origin.host() }.to_string();
    let port = unsafe { origin.port() };
    match (host.is_empty(), port) {
        (true, _) => unsafe { origin.protocol() }.to_string(),
        (false, 0) => host,
        (false, port) => format!("{host}:{port}"),
    }
}

/// The address a navigation action asks for ("" when WebKit gives none: `window.open()`).
fn action_url(action: &WKNavigationAction) -> String {
    unsafe { action.request().URL() }
        .and_then(|u| u.absoluteString())
        .map(|s| s.to_string())
        .unwrap_or_default()
}

/// Whether WebKit shows `url` itself: the schemes `link_kind` names, any WebKit handles, and
/// Trek's own pages.
fn view_loads(url: &str, mtm: MainThreadMarker) -> bool {
    link_kind(url) == LinkKind::View
        || scheme_of(url).is_some_and(|s| {
            !s.eq_ignore_ascii_case("trek")
                && unsafe { WKWebView::handlesURLScheme(&NSString::from_str(s), mtm) }
        })
}

/// How many of the Mach ports a message may carry (`IPC_KMSG_MAX_OOL_PORT_COUNT`, 16,383) a
/// view's content may take before its loads are stopped: room is left for its content rule
/// lists and the rest of what WebKit sends with it.
const PORT_BUDGET: usize = 12_000;

/// The budget a check set (`browser port-budget <n>`, shots builds), 0 for `PORT_BUDGET`.
#[cfg(feature = "shots")]
pub static PORT_BUDGET_FOR_CHECKS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

fn port_budget() -> usize {
    #[cfg(feature = "shots")]
    {
        let set = PORT_BUDGET_FOR_CHECKS.load(Ordering::Relaxed);
        if set > 0 {
            return set;
        }
    }
    PORT_BUDGET
}

/// How many shared-memory handles (one Mach port each) WebKit sends with view `webview`'s
/// content to each new web process its pages get (`WebProcess::CreateWebPage`: a new tab, a
/// popup, a cross-site process swap): every user script and style sheet of 16 KB or more
/// (`IPC::TransferString`). The kernel refuses a message with more than 16,383 ports, whatever
/// its size, and WebKit then stops the app from its IPC thread, where nothing of Trek's can
/// catch it: the only guard is not to send it. Counted from the sources' lengths alone (a
/// string of UTF-16 units takes two bytes each, so a long one is counted large either way).
pub fn content_ports(webview: &WKWebView) -> usize {
    const LARGE: usize = 16384;
    let large = |s: &NSString| s.length() * 2 >= LARGE;
    // SAFETY: main thread (the delegate's); a live view. `_userStyleSheets` is WebKit's SPI,
    // asked for only where the controller answers it.
    unsafe {
        let controller = webview.configuration().userContentController();
        let mut ports = controller
            .userScripts()
            .iter()
            .filter(|s| large(&s.source()))
            .count();
        let sel = objc2::sel!(_userStyleSheets);
        let has_sheets: bool = msg_send![&*controller, respondsToSelector: sel];
        if has_sheets {
            let sheets: Retained<objc2_foundation::NSArray<NSObject>> =
                msg_send![&*controller, _userStyleSheets];
            for sheet in sheets.iter() {
                let source: Retained<NSString> = msg_send![&*sheet, source];
                if large(&source) {
                    ports += 1;
                }
            }
        }
        ports
    }
}

/// Whether `url` is a form submission to a site other than the page `webview` shows.
fn foreign_to_page(webview: &WKWebView, url: &str) -> bool {
    let current = page_url(webview);
    match (super::origin_of(url), super::origin_of(&current)) {
        (Some(a), Some(b)) => !a.eq_ignore_ascii_case(b),
        _ => false,
    }
}

/// Whether `url` is on another site than the document whose form `action` sends there: the
/// frame the form is in, by WebKit's word for its origin (a sign-in box in a frame from another
/// site sends its form home, which isn't "away" for it), or the page when WebKit names no frame.
/// It's the document `agent.js` probed: an agent's action in a frame is checked in that frame.
fn foreign_to_form(action: &WKNavigationAction, webview: &WKWebView, url: &str) -> bool {
    // WebKit's header says there's always a source frame; a navigation without one has been seen.
    let from: Option<Retained<WKFrameInfo>> = unsafe { msg_send![action, sourceFrame] };
    // A popup that has shown no page yet has its opener's origin, and no address to go by.
    let Some(from) = from.filter(|f| !unsafe { f.isMainFrame() } || shown(webview).is_none())
    else {
        return foreign_to_page(webview, url);
    };
    // A frame with an origin all its own (sandboxed, or made from a `data:` address) names no
    // site: as the page around it.
    let origin = super::frames::origin_of(&from);
    match (super::origin_of(url), super::origin_of(&origin)) {
        (Some(a), Some(b)) if !origin.is_empty() => !a.eq_ignore_ascii_case(b),
        _ => foreign_to_page(webview, url),
    }
}

pub struct Ivars {
    tab: u64,
    tx: async_channel::Sender<Msg>,
    /// wry's delegate, which gets every call this one doesn't answer.
    inner: Retained<AnyObject>,
    popup: Option<MakePopup>,
}

impl Ivars {
    /// `respondsToSelector:` for the pair: this class's own methods, then wry's.
    fn inner_responds(&self, sel: Sel) -> bool {
        unsafe { msg_send![&*self.inner, respondsToSelector: sel] }
    }
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; the ivars are dropped with the object.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "TrekBrowserUIDelegate"]
    #[ivars = Ivars]
    pub struct TrekUiDelegate;

    impl TrekUiDelegate {
        #[unsafe(method(respondsToSelector:))]
        fn responds_to(&self, sel: Sel) -> bool {
            let own: bool = unsafe { msg_send![super(self), respondsToSelector: sel] };
            own || self.ivars().inner_responds(sel)
        }

        #[unsafe(method(forwardingTargetForSelector:))]
        fn forwarding_target(&self, _sel: Sel) -> *mut AnyObject {
            Retained::as_ptr(&self.ivars().inner).cast_mut()
        }

        /// Location (WebKit's own SPI: the public delegate has no such method on macOS).
        #[unsafe(method(_webView:requestGeolocationPermissionForOrigin:initiatedByFrame:decisionHandler:))]
        fn location(
            &self,
            _webview: &WKWebView,
            origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            decide: &Block<dyn Fn(isize)>,
        ) {
            let v = self.ivars();
            tracing::info!("browser: {} asks for the location", site_of(origin));
            ask(v.tab, &v.tx, site_of(origin), AskKind::Location, Waiting::permission(decide));
        }
    }

    unsafe impl NSObjectProtocol for TrekUiDelegate {}

    unsafe impl WKUIDelegate for TrekUiDelegate {
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn create_web_view(
            &self,
            webview: &WKWebView,
            configuration: &WKWebViewConfiguration,
            action: &WKNavigationAction,
            features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            self.popup(webview, configuration, action, features)
        }

        #[unsafe(method(webViewDidClose:))]
        fn did_close(&self, _webview: &WKWebView) {
            let _ = self.ivars().tx.try_send(Msg::Closed(self.ivars().tab));
        }

        #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn alert(
            &self,
            _webview: &WKWebView,
            message: &NSString,
            frame: &WKFrameInfo,
            done: &Block<dyn Fn()>,
        ) {
            let v = self.ivars();
            let site = site_of(&*unsafe { frame.securityOrigin() });
            ask(v.tab, &v.tx, site, AskKind::Alert(message.to_string()), Waiting::alert(done));
        }

        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn confirm(
            &self,
            _webview: &WKWebView,
            message: &NSString,
            frame: &WKFrameInfo,
            done: &Block<dyn Fn(Bool)>,
        ) {
            let v = self.ivars();
            let site = site_of(&*unsafe { frame.securityOrigin() });
            ask(v.tab, &v.tx, site, AskKind::Confirm(message.to_string()), Waiting::confirm(done));
        }

        #[unsafe(method(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:))]
        fn prompt(
            &self,
            _webview: &WKWebView,
            message: &NSString,
            default: Option<&NSString>,
            frame: &WKFrameInfo,
            done: &Block<dyn Fn(*mut NSString)>,
        ) {
            let v = self.ivars();
            let site = site_of(&*unsafe { frame.securityOrigin() });
            let kind = AskKind::Prompt {
                message: message.to_string(),
                default: default.map(|d| d.to_string()).unwrap_or_default(),
            };
            ask(v.tab, &v.tx, site, kind, Waiting::prompt(done));
        }

        /// Camera and microphone: Trek's bar asks (Trek's other web views answer no by
        /// themselves: "Trek:" in vendor/lb-wry's UI delegate).
        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn media(
            &self,
            _webview: &WKWebView,
            origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            kind: isize,
            decide: &Block<dyn Fn(isize)>,
        ) {
            let v = self.ivars();
            tracing::info!("browser: {} asks for capture device {kind}", site_of(origin));
            let kind = match kind {
                0 => AskKind::Camera,
                1 => AskKind::Microphone,
                _ => AskKind::CameraAndMicrophone,
            };
            ask(v.tab, &v.tx, site_of(origin), kind, Waiting::permission(decide));
        }
    }
);

impl TrekUiDelegate {
    /// The view for a page's `window.open` (`createWebView…`): one `MakePopup` makes, or none
    /// for an address another app opens (the bar asks about that instead).
    fn popup(
        &self,
        webview: &WKWebView,
        configuration: &WKWebViewConfiguration,
        action: &WKNavigationAction,
        features: &WKWindowFeatures,
    ) -> Option<Retained<WKWebView>> {
        let v = self.ivars();
        let url = action_url(action);
        if !url.is_empty() && !view_loads(&url, self.mtm()) {
            open_app(v.tab, &v.tx, webview, action, url);
            return None;
        }
        // A file of this computer's opens in no popup: the user is asked in the opener's tab,
        // and a yes opens it there (`file_gate`).
        if super::file_gate::is_file(&url) {
            tracing::info!(
                "browser: tab {}'s page tried to open a local file in a popup",
                v.tab
            );
            if !frame_by_itself(v.tab, webview, action) {
                let _ = v.tx.try_send(Msg::LocalFile { tab: v.tab, url });
            }
            return None;
        }
        let size = unsafe { features.width().zip(features.height()) }
            .map(|(w, h)| (w.doubleValue(), h.doubleValue()));
        // A link out of a site's page that its script opens (`window.open`) goes to the person's
        // own browser; one that asks for a size is a sign-in window, and stays.
        if size.is_none() && super::site::leaves(v.tab, &page_url(webview), &url) {
            let _ = v.tx.try_send(Msg::Outside(url));
            return None;
        }
        let url = if url.is_empty() {
            "about:blank".into()
        } else {
            url
        };
        // WebKit checks the view was made from this very configuration (its opener is in it).
        let by = from_frame(webview, action).map(|f| super::frames::origin_of(&f));
        let itself = frame_by_itself(v.tab, webview, action);
        (v.popup.as_ref()?)(url, configuration.retain(), size, by, itself)
    }
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; the ivars are dropped with the object.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "TrekBrowserNavigationDelegate"]
    #[ivars = Ivars]
    pub struct TrekNavigationDelegate;

    impl TrekNavigationDelegate {
        #[unsafe(method(respondsToSelector:))]
        fn responds_to(&self, sel: Sel) -> bool {
            let own: bool = unsafe { msg_send![super(self), respondsToSelector: sel] };
            own || self.ivars().inner_responds(sel)
        }

        #[unsafe(method(forwardingTargetForSelector:))]
        fn forwarding_target(&self, _sel: Sel) -> *mut AnyObject {
            Retained::as_ptr(&self.ivars().inner).cast_mut()
        }
    }

    unsafe impl NSObjectProtocol for TrekNavigationDelegate {}

    unsafe impl WKNavigationDelegate for TrekNavigationDelegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide_action(
            &self,
            webview: &WKWebView,
            action: &WKNavigationAction,
            decide: &Block<dyn Fn(isize)>,
        ) {
            let v = self.ivars();
            let url = action_url(action);
            // wry reads every action's URL as there; one without (WebKit's own) is let through.
            if url.is_empty() {
                decide.call((POLICY_ALLOW,));
                return;
            }
            let main = unsafe { action.targetFrame() }.is_none_or(|f| unsafe { f.isMainFrame() });
            // A file of this computer's that Trek didn't load in this tab for the user, whatever
            // asked for it (a link, the page's script, a frame): refused, and for the page
            // itself the user is asked (`file_gate`).
            if !super::file_gate::allows(v.tab, &url) {
                decide.call((POLICY_CANCEL,));
                if main && !frame_by_itself(v.tab, webview, action) {
                    let _ = v.tx.try_send(Msg::LocalFile { tab: v.tab, url });
                } else {
                    tracing::info!("browser: tab {}'s frame was kept from a local file", v.tab);
                }
                return;
            }
            if !view_loads(&url, self.mtm()) {
                decide.call((POLICY_CANCEL,));
                // A frame inside the page opening an app is how pages spring apps on people:
                // one going there itself never asks (`open_app` has the rest).
                if main {
                    open_app(v.tab, &v.tx, webview, action, url);
                }
                return;
            }
            // ⌘-click and middle-click open a link beside the page, as in Safari (no opener).
            let link = unsafe { action.navigationType() } == objc2_web_kit::WKNavigationType::LinkActivated;
            // A link out of a site's page goes to the person's own browser (`site`).
            if main && link && super::site::leaves(v.tab, &page_url(webview), &url) {
                decide.call((POLICY_CANCEL,));
                let _ = v.tx.try_send(Msg::Outside(url));
                return;
            }
            let command = unsafe { action.modifierFlags() }.contains(NSEventModifierFlags::Command);
            let middle = unsafe { action.buttonNumber() } == 2;
            if main && link && (command || middle) && url.starts_with("http") {
                decide.call((POLICY_CANCEL,));
                let _ = v.tx.try_send(Msg::NewWindow {
                    from: Some(v.tab),
                    url,
                });
                return;
            }
            // A port browsers keep pages off: WebKit stops the load before it starts, and an
            // older WebKit (macOS 15's, seen in CI) then shows an empty page and reports nothing,
            // leaving a blank tab. Said here as a newer one says it ("restricted port", 103), so
            // Trek's page explains. Only for the tab's own page: one opening a window gets its
            // own view, which says it there.
            let own_page = unsafe { action.targetFrame() }.is_some_and(|f| unsafe { f.isMainFrame() });
            if own_page && restricted_port(&url).is_some() {
                decide.call((POLICY_CANCEL,));
                let _ = v.tx.try_send(Msg::LoadFailed {
                    tab: v.tab,
                    url,
                    domain: "WebKitErrorDomain".into(),
                    code: 103,
                });
                return;
            }
            // A view whose content WebKit can no longer hand to a new web process: stopped here,
            // with Trek's page saying so, rather than letting WebKit stop the whole app as it
            // sends it (`content_ports`). Trek's own pages (that one among them) aren't stopped.
            if main && url.starts_with("http") {
                let ports = content_ports(webview);
                if ports > port_budget() {
                    tracing::warn!(
                        "browser: tab {} holds {ports} large page scripts and style sheets; its load of {} is stopped",
                        v.tab,
                        super::host_of(&url).unwrap_or_default()
                    );
                    decide.call((POLICY_CANCEL,));
                    let _ = v.tx.try_send(Msg::LoadFailed {
                        tab: v.tab,
                        url,
                        domain: super::asks::TREK_DOMAIN.into(),
                        code: super::asks::TOO_MUCH_CONTENT,
                    });
                    return;
                }
            }
            // While an agent's action that wasn't approved as a submission runs in this tab, a
            // form submission to another site is refused: `agent.js` checks the element again
            // before it acts, but the page's own handlers can still move the form in between.
            if super::form_guarded(v.tab)
                && matches!(
                    unsafe { action.navigationType() },
                    objc2_web_kit::WKNavigationType::FormSubmitted
                        | objc2_web_kit::WKNavigationType::FormResubmitted
                )
                && foreign_to_form(action, webview, &url)
            {
                decide.call((POLICY_CANCEL,));
                let _ = v.tx.try_send(Msg::SubmitBlocked {
                    tab: v.tab,
                    url,
                });
                return;
            }
            // Trek's ad blocker readies the page the tab goes to (its lists, its scripts) once
            // the navigation is allowed (wry's policy, below, answers first), before the document
            // exists: one that's cancelled, or turns into a download, leaves the page as it was.
            let decide: RcBlock<dyn Fn(isize)> = if own_page {
                let inner = decide.copy();
                let (tab, view, to) = (v.tab, webview.retain(), url.clone());
                RcBlock::new(move |policy: isize| {
                    if policy == POLICY_ALLOW {
                        crate::panels::browser_adblock::page::navigating(tab, &view, &to);
                    }
                    inner.call((policy,));
                })
            } else {
                decide.copy()
            };
            unsafe {
                let _: () = msg_send![
                    &*v.inner,
                    webView: webview,
                    decidePolicyForNavigationAction: action,
                    decisionHandler: &*decide
                ];
            }
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn failed(&self, webview: &WKWebView, _navigation: Option<&WKNavigation>, error: &NSError) {
            let v = self.ivars();
            let url = failing_url(error).or_else(|| {
                unsafe { webview.URL() }
                    .and_then(|u| u.absoluteString())
                    .map(|s| s.to_string())
            });
            let _ = v.tx.try_send(Msg::LoadFailed {
                tab: v.tab,
                url: url.unwrap_or_default(),
                domain: error.domain().to_string(),
                code: error.code() as i64,
            });
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn crashed(&self, _webview: &WKWebView) {
            let _ = self.ivars().tx.try_send(Msg::Crashed(self.ivars().tab));
        }
    }
);

/// The address of the page `webview` shows: of its last load that committed, or `None` before a
/// popup's first. (`URL` is that of the load under way.)
pub fn shown_url(webview: &WKWebView) -> Option<Retained<NSURL>> {
    let sel = objc2::sel!(_committedURL);
    // SAFETY: a live view, on the main thread. WebKit's SPI, asked for only where it has it.
    unsafe {
        if msg_send![webview, respondsToSelector: sel] {
            msg_send![webview, _committedURL]
        } else {
            webview.URL()
        }
    }
}

/// `shown_url`, as text.
pub fn shown(webview: &WKWebView) -> Option<String> {
    let url = shown_url(webview)?.absoluteString()?.to_string();
    (!url.is_empty()).then_some(url)
}

/// The address of the page `webview` shows (empty: none yet).
fn page_url(webview: &WKWebView) -> String {
    shown(webview).unwrap_or_default()
}

/// The frame inside `webview`'s page that `action` comes from (`None`: the page itself, or, for a
/// popup's own load, whoever opened it).
fn from_frame(webview: &WKWebView, action: &WKNavigationAction) -> Option<Retained<WKFrameInfo>> {
    // WebKit's header says there's always a source frame; a navigation without one has been seen.
    let from: Option<Retained<WKFrameInfo>> = unsafe { msg_send![action, sourceFrame] };
    from.filter(|f| unsafe {
        !f.isMainFrame() && f.webView().is_none_or(|v| std::ptr::eq(&*v, webview))
    })
}

/// Whether the user's own click or key led to `action`.
fn users_own(action: &WKNavigationAction) -> bool {
    let sel = objc2::sel!(_isUserInitiated);
    // SAFETY: WebKit's own object, on the main thread; its SPI, asked for only where it has it.
    unsafe {
        let has: bool = msg_send![action, respondsToSelector: sel];
        has && msg_send![action, _isUserInitiated]
    }
}

/// Whether a frame inside a page made `action` with no click or key of the user's: in the page of
/// `webview` (tab `tab`) or, for a popup's own load, in its opener's.
fn frame_by_itself(tab: u64, webview: &WKWebView, action: &WKNavigationAction) -> bool {
    if from_frame(webview, action).is_some() {
        return !users_own(action);
    }
    // As in `from_frame`, there may be none.
    let from: Option<Retained<WKFrameInfo>> = unsafe { msg_send![action, sourceFrame] };
    from.is_some_and(|f| unsafe { !f.isMainFrame() })
        && BY_ITSELF.with(|t| t.borrow().contains(&tab))
        && !users_own(action)
}

/// Tab `tab` is a popup a frame opened with no click or key of the user's: WebKit says so as it
/// opens, and not of its load's redirects.
pub fn opened_by_itself(tab: u64) {
    BY_ITSELF.with(|t| t.borrow_mut().insert(tab));
}

/// Tab `tab`'s page, or a window it opens, went to `url`, another app's address: the bar asks.
/// For a frame inside the page (a link to the whole tab or a new one, a popup of its own) only
/// when the user led there, and a link in the name of the frame's site.
fn open_app(
    tab: u64,
    tx: &async_channel::Sender<Msg>,
    webview: &WKWebView,
    action: &WKNavigationAction,
    url: String,
) {
    let frame = from_frame(webview, action);
    if frame_by_itself(tab, webview, action) {
        tracing::info!("browser: tab {tab}'s frame went to an app's address by itself: not asked");
        // Its popup's own load, which ends here.
        if frame.is_none() {
            let _ = tx.try_send(Msg::NotAsked(tab));
        }
        return;
    }
    let Some(frame) = frame else {
        let _ = tx.try_send(Msg::External { tab, url });
        return;
    };
    let _ = tx.try_send(Msg::Ask {
        tab,
        // Its own number: nothing of WebKit's waits on it.
        id: NEXT_ASK.fetch_add(1, Ordering::Relaxed),
        site: site_of(&*unsafe { frame.securityOrigin() }),
        kind: AskKind::OpenApp {
            app: app_for(&url),
            url,
        },
    });
}

/// The address a load failed on, from its error (`NSURLErrorFailingURLErrorKey`, an NSURL; or
/// the older string key).
fn failing_url(error: &NSError) -> Option<String> {
    let info = error.userInfo();
    let value = |key: &str| -> Option<Retained<AnyObject>> {
        let key = NSString::from_str(key);
        unsafe { msg_send![&*info, objectForKey: &*key] }
    };
    if let Some(url) = value("NSErrorFailingURLKey").and_then(|v| v.downcast::<NSURL>().ok()) {
        return url.absoluteString().map(|s| s.to_string());
    }
    value("NSErrorFailingURLStringKey")
        .and_then(|v| v.downcast::<NSString>().ok())
        .map(|s| s.to_string())
}

/// An isolated capture run uses WebKit's stand-in camera and microphone in view `wv`: a check must
/// not turn on the real ones, nor wait on macOS's own question.
#[cfg(feature = "shots")]
pub fn stand_in_devices(wv: &wry::WebView) {
    if !trek_core::paths::isolated() {
        return;
    }
    let sel = objc2::sel!(_setMockCaptureDevicesEnabled:);
    // SAFETY: main thread, a live view's settings; WebKit's SPI, used only where it has it.
    unsafe {
        let settings = wv.webview().configuration().preferences();
        if msg_send![&*settings, respondsToSelector: sel] {
            let _: () = msg_send![&*settings, _setMockCaptureDevicesEnabled: true];
        }
    }
}

/// Wrap the delegates wry gave view `wv` (tab `tab`) in Trek's. `popup` makes the views its pages
/// open; `None` refuses them.
pub fn hook(wv: &wry::WebView, tab: u64, tx: async_channel::Sender<Msg>, popup: Option<MakePopup>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let view = wv.webview();
    #[cfg(feature = "shots")]
    stand_in_devices(wv);
    let (Some(ui), Some(nav)) = (unsafe { view.UIDelegate() }, unsafe {
        view.navigationDelegate()
    }) else {
        return;
    };
    let ivars = |inner: Retained<AnyObject>, popup| Ivars {
        tab,
        tx: tx.clone(),
        inner,
        popup,
    };
    let ui: Retained<TrekUiDelegate> = {
        let this = mtm
            .alloc::<TrekUiDelegate>()
            .set_ivars(ivars(into_object(ui), popup));
        unsafe { msg_send![super(this), init] }
    };
    let nav: Retained<TrekNavigationDelegate> = {
        let this = mtm
            .alloc::<TrekNavigationDelegate>()
            .set_ivars(ivars(into_object(nav), None));
        unsafe { msg_send![super(this), init] }
    };
    unsafe {
        view.setUIDelegate(Some(ProtocolObject::from_ref(&*ui)));
        view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*nav)));
    }
    HOOKS.with(|h| h.borrow_mut().insert(tab, (ui, nav)));
}

fn into_object<T: objc2::Message>(p: Retained<T>) -> Retained<AnyObject> {
    // SAFETY: a protocol object is an Objective-C object.
    unsafe { Retained::cast_unchecked(p) }
}

/// Tab `tab` is gone: let go of its wrappers, and answer what it waited on.
pub fn unhook(tab: u64) {
    answer_all(tab);
    HOOKS.with(|h| h.borrow_mut().remove(&tab));
    BY_ITSELF.with(|t| t.borrow_mut().remove(&tab));
}

/// Give a popup's configuration (WebKit's copy of its opener's) a content controller of its own.
/// The copy shares the opener's, and wry fills a view's controller with its scripts and its
/// `ipc` handler: shared, the opener's pages would run every script twice, its messages would
/// come in as the popup's, and closing the popup would take the opener's handler with it. The
/// website data (cookies, storage) stays shared: that's the configuration's data store.
pub fn own_scripts(config: &WKWebViewConfiguration) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    unsafe { config.setUserContentController(&WKUserContentController::new(mtm)) };
}

/// A view's WKWebView, for WebKit's `createWebView…` answer.
pub fn web_view(wv: &wry::WebView) -> Retained<WKWebView> {
    Retained::into_super(wv.webview())
}

/// A view's back and forward list as WebKit hands it out (`interactionState`, macOS 12 and
/// later), raw: `browser_tabs::clean_webkit_history` takes out what forms sent before it's kept.
pub fn history(wv: &wry::WebView) -> Option<Vec<u8>> {
    // SAFETY: main thread (the panel's); the view is live.
    let state = unsafe { wv.webview().interactionState() }?;
    let data = state.downcast_ref::<objc2_foundation::NSData>()?;
    Some(data.to_vec())
}

/// Put a kept back and forward list into a view that hasn't loaded anything: WebKit loads its
/// page in front, and Back and Forward go where they went. Whether it took: WebKit leaves the
/// view without an address when it can't read the state, and the caller loads one instead.
pub fn restore_history(wv: &wry::WebView, state: &[u8]) -> bool {
    let data = objc2_foundation::NSData::with_bytes(state);
    let view = wv.webview();
    // SAFETY: main thread; the view is new and live, and WebKit checks the state it's given.
    // (wry's own `url()` unwraps the address, which a view that loaded nothing hasn't got.)
    unsafe {
        view.setInteractionState(Some(&data));
        view.URL().is_some()
    }
}

/// The app that opens `url` on this Mac, by its name.
pub fn app_for(url: &str) -> Option<String> {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSFileManager, NSURL};
    let url = NSURL::URLWithString(&NSString::from_str(url))?;
    let app = NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&url)?;
    let path = app.path()?;
    let name = NSFileManager::defaultManager()
        .displayNameAtPath(&path)
        .to_string();
    Some(name.strip_suffix(".app").unwrap_or(&name).to_string())
}

/// What view `wv`'s content controller holds, as WebKit sends it to each web process the view's
/// pages get (`WebProcess::CreateWebPage`, on every new tab, popup and cross-site process swap):
/// its user scripts and style sheets by content world, their bytes, and how many are large
/// enough (`IPC::TransferString`'s 16 KB) to go as a shared-memory handle, one Mach port each.
/// The kernel refuses a message with more than 16,383 ports (`IPC_KMSG_MAX_OOL_PORT_COUNT`),
/// whatever WebKit does about its size, and WebKit stops the app when that happens.
#[cfg(feature = "shots")]
pub fn content_report(wv: &wry::WebView) -> serde_json::Value {
    use objc2_foundation::NSArray;
    let view = wv.webview();
    // SAFETY: main thread (the panel's); a live view. `_userStyleSheets` is WebKit's SPI, asked
    // for only where the controller answers it.
    unsafe {
        let controller = view.configuration().userContentController();
        let mut worlds: std::collections::BTreeMap<String, (usize, usize, usize)> =
            Default::default();
        let (mut count, mut bytes, mut large) = (0usize, 0usize, 0usize);
        for s in controller.userScripts().iter() {
            let len = s.source().len();
            let has_world: bool = msg_send![&*s, respondsToSelector: objc2::sel!(_contentWorld)];
            let name = if has_world {
                let world: Retained<objc2_web_kit::WKContentWorld> = msg_send![&*s, _contentWorld];
                world
                    .name()
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "page".into())
            } else {
                "?".into()
            };
            let w = worlds.entry(name).or_default();
            w.0 += 1;
            w.1 += len;
            count += 1;
            bytes += len;
            if len >= TRANSFER_AS_MAPPING {
                w.2 += 1;
                large += 1;
            }
        }
        let sel = objc2::sel!(_userStyleSheets);
        let responds: bool = msg_send![&*controller, respondsToSelector: sel];
        let (mut sheets, mut sheet_bytes, mut sheet_large) = (0usize, 0usize, 0usize);
        if responds {
            let list: Retained<NSArray<NSObject>> = msg_send![&*controller, _userStyleSheets];
            for sheet in list.iter() {
                let source: Retained<NSString> = msg_send![&*sheet, source];
                let len = source.len();
                sheets += 1;
                sheet_bytes += len;
                if len >= TRANSFER_AS_MAPPING {
                    sheet_large += 1;
                }
            }
        }
        serde_json::json!({
            "scripts": count,
            "script_bytes": bytes,
            "large_scripts": large,
            "worlds": worlds.iter().map(|(k, (n, b, l))| (k.clone(), serde_json::json!({"scripts": n, "bytes": b, "large": l}))).collect::<serde_json::Map<_, _>>(),
            "style_sheets": if responds { serde_json::json!(sheets) } else { serde_json::Value::Null },
            "style_sheet_bytes": sheet_bytes,
            "large_style_sheets": sheet_large,
            "ports_from_content": large + sheet_large,
        })
    }
}

/// `IPC::TransferString::transferAsMappingSize`: a string this long or longer goes as shared
/// memory of its own.
#[cfg(feature = "shots")]
const TRANSFER_AS_MAPPING: usize = 16384;

/// `config` (or a new configuration) with Trek bot `bot`'s own website data: its cookies and
/// sign-ins, apart from the user's and every other bot's. macOS 14 keeps a data store per
/// identifier (`dataStoreForIdentifier:`); on macOS 13 the bot's tab gets one that lasts until
/// Trek quits, rather than the user's.
pub fn profile_configuration(
    config: Option<Retained<objc2_web_kit::WKWebViewConfiguration>>,
    bot: &str,
) -> Option<Retained<objc2_web_kit::WKWebViewConfiguration>> {
    use objc2::MainThreadMarker;
    use objc2_web_kit::{WKWebViewConfiguration, WKWebsiteDataStore};
    let mtm = MainThreadMarker::new()?;
    // SAFETY: on the main thread, with a live configuration that no view was made from yet.
    unsafe {
        let config = config.unwrap_or_else(|| WKWebViewConfiguration::new(mtm));
        let store = if objc2::available!(macos = 14.0) {
            let id = objc2_foundation::NSUUID::from_bytes(trek_core::bots::browser_profile(bot));
            WKWebsiteDataStore::dataStoreForIdentifier(&id, mtm)
        } else {
            WKWebsiteDataStore::nonPersistentDataStore(mtm)
        };
        config.setWebsiteDataStore(&store);
        Some(config)
    }
}

/// Forget bot `bot`'s website data (it was removed), and tell `done` whether it's gone. WebKit
/// deletes a data store only once nothing has it open, which can be until Trek quits: till then
/// it's emptied, so no sign-in is left in it. macOS 14 and later; before, none is kept.
pub fn remove_profile(bot: &str, done: impl FnOnce(bool) + Send + 'static) {
    use objc2_web_kit::WKWebsiteDataStore;
    if !objc2::available!(macos = 14.0) {
        return done(true);
    }
    let Some(mtm) = MainThreadMarker::new() else {
        return done(false);
    };
    let id = trek_core::bots::browser_profile(bot);
    let done = std::cell::Cell::new(Some(done));
    let answer = RcBlock::new(move |error: *mut NSError| {
        // SAFETY: WebKit's error, or null when the store is gone.
        if let Some(error) = unsafe { error.as_ref() } {
            let why = error.localizedDescription();
            tracing::info!("a removed bot's browser data is still open: {why}");
            empty_profile(&id);
        }
        if let Some(done) = done.take() {
            done(error.is_null());
        }
    });
    // WebKit answers only with its network process up, which no page may have started yet: asking
    // which sites have cookies in the Browser's own data starts it.
    let up = RcBlock::new(move |_| {
        // SAFETY: on the main thread, where WebKit answers; macOS 14, checked above.
        unsafe {
            WKWebsiteDataStore::removeDataStoreForIdentifier_completionHandler(
                &objc2_foundation::NSUUID::from_bytes(id),
                &answer,
                mtm,
            );
        }
    });
    // SAFETY: on the main thread; the handler takes the records, which it leaves alone.
    unsafe {
        let store = WKWebsiteDataStore::defaultDataStore(mtm);
        let cookies =
            objc2_foundation::NSSet::setWithObject(objc2_web_kit::WKWebsiteDataTypeCookies);
        store.fetchDataRecordsOfTypes_completionHandler(&cookies, &up);
    }
}

/// Take everything out of data store `id`, which is open.
fn empty_profile(id: &[u8; 16]) {
    use objc2_web_kit::WKWebsiteDataStore;
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let emptied = RcBlock::new(|| tracing::info!("a removed bot's browser data is emptied"));
    // SAFETY: on the main thread, with an identifier that names a store (macOS 14, which the
    // caller checked).
    unsafe {
        let id = objc2_foundation::NSUUID::from_bytes(*id);
        WKWebsiteDataStore::dataStoreForIdentifier(&id, mtm)
            .removeDataOfTypes_modifiedSince_completionHandler(
                &WKWebsiteDataStore::allWebsiteDataTypes(mtm),
                &objc2_foundation::NSDate::distantPast(),
                &emptied,
            );
    }
}
