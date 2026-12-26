//! What WebView2 needs from a browser that wry leaves out (Windows), as `webkit.rs` is for WebKit.
//! Each view's events are hooked as it's made (`hook`), before its first page:
//!
//! - `alert`, `confirm` and `prompt` go to the bar above the page (`asks.rs`) in place of WebView2's
//!   own dialogs; the page waits on the dialog's deferral, kept here, until the user answers
//!   (`answer`). "Leave this page?" lets the page go, as WebKit does without asking.
//! - Camera, microphone and location ask on the bar too, for that request only (WebView2 would keep
//!   an answer in the profile for good); notifications are refused quietly, as WebKit refuses them.
//! - A link only another app opens is asked about (`LaunchingExternalUriScheme`), in place of
//!   WebView2's own dialog; one no app on the PC takes, which WebView2 drops without a word, says
//!   so (`NavigationStarting`). A frame's asks only when the user clicked it, in the frame's name
//!   (`who_asks`).
//! - `window.open` and `target=_blank` get a real view (`new_window`): wry asks for it on a thread of
//!   its own while WebView2 waits, the panel makes it on the opener's environment, and wry hands it
//!   to WebView2 (`SetNewWindow`), so the popup keeps `window.opener` and a sign-in can post its
//!   answer back. `window.close()` closes the tab.
//! - A load that fails (`NavigationCompleted` without success) gets Trek's page saying why, in
//!   place of WebView2's, and a page whose own process ends (`ProcessFailed`) is reloaded, then
//!   explained if it ends again: the panel does both from `Msg`, as for WebKit.

use super::Msg;
use super::asks::{
    AskKind, LinkKind, Reply, UNEXPLAINED, WEBVIEW2, link_kind, scheme_of, site_of_url,
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_CAMERA,
    COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION, COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
    COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS, COREWEBVIEW2_PERMISSION_STATE_ALLOW,
    COREWEBVIEW2_PERMISSION_STATE_DENY, COREWEBVIEW2_PROCESS_FAILED_KIND,
    COREWEBVIEW2_SCRIPT_DIALOG_KIND, COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT,
    COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM, COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT,
    COREWEBVIEW2_WEB_ERROR_STATUS, ICoreWebView2, ICoreWebView2_18, ICoreWebView2Deferral,
    ICoreWebView2LaunchingExternalUriSchemeEventHandler,
    ICoreWebView2NavigationCompletedEventHandler, ICoreWebView2NavigationStartingEventArgs,
    ICoreWebView2NavigationStartingEventArgs2, ICoreWebView2NavigationStartingEventHandler,
    ICoreWebView2PermissionRequestedEventArgs, ICoreWebView2PermissionRequestedEventArgs3,
    ICoreWebView2PermissionRequestedEventHandler, ICoreWebView2ProcessFailedEventHandler,
    ICoreWebView2ScriptDialogOpeningEventArgs, ICoreWebView2ScriptDialogOpeningEventHandler,
    ICoreWebView2WebMessageReceivedEventHandler,
};
use webview2_com::{
    LaunchingExternalUriSchemeEventHandler, NavigationCompletedEventHandler,
    NavigationStartingEventHandler, PermissionRequestedEventHandler, ProcessFailedEventHandler,
    ScriptDialogOpeningEventHandler, WebMessageReceivedEventHandler,
    WindowCloseRequestedEventHandler,
};
use windows_61::core::{BOOL, HSTRING, Interface as _, PCWSTR, PWSTR};
use wry::WebViewExtWindows as _;

/// A page's request waiting for the user's answer: what to answer, and the deferral that holds
/// the page (a dialog) or the request (a permission) until then.
enum Waiting {
    Dialog(
        ICoreWebView2ScriptDialogOpeningEventArgs,
        ICoreWebView2Deferral,
    ),
    /// One or two requests (camera and microphone come one right after the other: one ask).
    Permission {
        site: String,
        kind: AskKind,
        requests: Vec<(
            ICoreWebView2PermissionRequestedEventArgs,
            ICoreWebView2Deferral,
        )>,
    },
}

thread_local! {
    /// What each ask waits on, by its id, with its tab.
    static WAITING: RefCell<HashMap<u64, (u64, Waiting)>> = RefCell::default();
}

static NEXT_ASK: AtomicU64 = AtomicU64::new(1);

/// A number for an ask nothing of WebView2's waits on.
pub fn next_ask() -> u64 {
    NEXT_ASK.fetch_add(1, Ordering::Relaxed)
}

thread_local! {
    /// The app's address each tab itself is on its way to, by its navigation, and whether a
    /// server's redirect sent it: a frame in the page going to one has no such navigation.
    static GOING: RefCell<HashMap<u64, (u64, String, bool)>> = RefCell::default();
    /// Popups a frame opened by itself (`opened_by_itself`), while they're open.
    static BY_ITSELF: RefCell<HashSet<u64>> = RefCell::default();
}

/// Tab `tab` is a popup a frame opened with no click or key of the user's: WebView2 says so as it
/// opens, and not of its load's redirects.
pub fn opened_by_itself(tab: u64) {
    BY_ITSELF.with(|t| t.borrow_mut().insert(tab));
}

/// Whether tab `tab` is one (`opened_by_itself`).
pub fn by_itself(tab: u64) -> bool {
    BY_ITSELF.with(|t| t.borrow().contains(&tab))
}

/// What sent a tab to another app's address.
#[derive(Clone, Debug, PartialEq)]
pub enum SentBy {
    /// The tab's own load or page: a redirect, a link, its script. (WebView2 calls the site that
    /// redirected its initiator, which needn't be the page's: a sign-in's last step.)
    Load,
    /// A link or script that moved the whole tab, of a document at this address: the page's own,
    /// a frame's in it, or its opener's.
    Document(String),
    /// A frame inside the page, at this address (none for one of no site, a sandboxed one): going
    /// there itself, or in a new window.
    Frame(String),
}

/// In whose name the bar asks to open an app.
#[derive(Debug, PartialEq)]
pub enum Asks<'a> {
    Page,
    /// The site at this address.
    Site(&'a str),
    Nobody,
}

/// Who asks to open an app when `by` sent a tab showing `page` to its address, `user`: by the
/// user's own click or key. A frame going there by itself doesn't, nor does a popup one opened by
/// itself (`popup`: it is one, with no page of its own yet). A page that does is the last step of
/// many a sign-in, and asks.
pub fn who_asks<'a>(by: &'a SentBy, page: &str, popup: bool, user: bool) -> Asks<'a> {
    let elsewhere = |from: &str| super::origin_of(from) != super::origin_of(page);
    match by {
        SentBy::Frame(_) if !user => Asks::Nobody,
        SentBy::Load | SentBy::Document(_) if popup && !user => Asks::Nobody,
        SentBy::Document(from) if from.is_empty() || page.is_empty() => Asks::Page,
        SentBy::Document(from) | SentBy::Frame(from) if elsewhere(from) => Asks::Site(from),
        _ => Asks::Page,
    }
}

/// Answer ask `id` (a no-op once answered: a deferral is completed exactly once).
pub fn answer(id: u64, reply: &Reply) {
    let Some((_, waiting)) = WAITING.with(|w| w.borrow_mut().remove(&id)) else {
        return;
    };
    let yes = !matches!(reply, Reply::No);
    // SAFETY: COM calls on the thread WebView2 handed the arguments over on (the views'); a
    // request whose page has gone answers with an error, which changes nothing.
    unsafe {
        match waiting {
            Waiting::Dialog(args, deferral) => {
                if yes {
                    // A `prompt`'s answer, "" for a plain OK (as WebKit's); other dialogs ignore it.
                    let text = match reply {
                        Reply::Text(t) => t.as_str(),
                        _ => "",
                    };
                    let _ = args.SetResultText(&HSTRING::from(text));
                    let _ = args.Accept();
                }
                let _ = deferral.Complete();
            }
            Waiting::Permission { requests, .. } => {
                let state = if yes {
                    COREWEBVIEW2_PERMISSION_STATE_ALLOW
                } else {
                    COREWEBVIEW2_PERMISSION_STATE_DENY
                };
                for (args, deferral) in requests {
                    let _ = args.SetState(state);
                    let _ = deferral.Complete();
                }
            }
        }
    }
}

/// Tab `tab` is gone: answer everything it still waits on with "no".
pub fn unhook(tab: u64) {
    GOING.with(|g| g.borrow_mut().remove(&tab));
    BY_ITSELF.with(|t| t.borrow_mut().remove(&tab));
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

/// Keep `waiting` for the user and tell the panel; if the panel's gone, the answer is "no" now.
fn ask(tab: u64, tx: &async_channel::Sender<Msg>, site: String, kind: AskKind, waiting: Waiting) {
    let id = next_ask();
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

/// A permission request for the bar: one more ask, or the second half of one already waiting
/// (the microphone right after the camera), which the bar then asks as one.
fn ask_permission(
    tab: u64,
    tx: &async_channel::Sender<Msg>,
    site: String,
    kind: AskKind,
    request: (
        ICoreWebView2PermissionRequestedEventArgs,
        ICoreWebView2Deferral,
    ),
) {
    let joined = WAITING.with(|w| {
        let mut w = w.borrow_mut();
        w.iter_mut().find_map(|(id, (t, waiting))| match waiting {
            Waiting::Permission {
                site: s,
                kind: k,
                requests,
            } if *t == tab && *s == site => {
                let both = k.joined(&kind)?;
                *k = both.clone();
                requests.push(request.clone());
                Some((*id, both))
            }
            _ => None,
        })
    });
    match joined {
        // The bar's ask by that id now asks for both.
        Some((id, kind)) => {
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
        None => ask(
            tab,
            tx,
            site.clone(),
            kind.clone(),
            Waiting::Permission {
                site,
                kind,
                requests: vec![request],
            },
        ),
    }
}

/// A string WebView2 hands back through `get` ("" when it gives none).
fn text(get: impl FnOnce(*mut PWSTR) -> windows_61::core::Result<()>) -> String {
    let mut s = PWSTR::null();
    match get(&mut s) {
        Ok(()) => webview2_com::take_pwstr(s),
        Err(_) => String::new(),
    }
}

/// Feed view `wv` (tab `tab`) to the panel: its page's messages (`window.ipc`), its dialogs,
/// permission requests and links for other apps (the bar), and its `window.close()`. Called as
/// the view is made: WebView2 reads whether to draw its own dialogs as each page loads, and a
/// popup's settings must be in place before it's handed over.
pub fn hook(wv: &wry::WebView, tab: u64, tx: &async_channel::Sender<Msg>) {
    let webview = wv.webview();
    let mut token = 0;
    // SAFETY: COM calls on the view's own thread, which WebView2 calls the handlers back on; an
    // older runtime without an interface answers with an error and keeps its own behaviour.
    unsafe {
        if webview
            .add_ScriptDialogOpening(&dialogs(tab, tx.clone()), &mut token)
            .is_ok()
            && let Ok(settings) = webview.Settings()
        {
            let _ = settings.SetAreDefaultScriptDialogsEnabled(false);
        }
        let _ = webview.add_PermissionRequested(&permissions(tab, tx.clone()), &mut token);
        let _ = webview.add_WebMessageReceived(&messages(tab, tx.clone()), &mut token);
        // wry's own handler destroys the view's window; the panel closes its tab.
        let closed = tx.clone();
        let _ = webview.add_WindowCloseRequested(
            &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                let _ = closed.try_send(Msg::Closed(tab));
                Ok(())
            })),
            &mut token,
        );
        if let Ok(webview) = webview.cast::<ICoreWebView2_18>() {
            let _ = webview.add_LaunchingExternalUriScheme(&apps(tab, tx.clone()), &mut token);
        }
        let _ =
            webview.add_NavigationStarting(&no_app(tab, webview.clone(), tx.clone()), &mut token);
        // A frame's navigation to a file of this computer's the tab wasn't allowed is refused
        // without a word, as WebKit's frames are (`file_gate`); the page's own asks.
        let _ = webview.add_FrameNavigationStarting(&frame_files(tab), &mut token);
        // A failed load gets Trek's page saying why, and a page whose process ended is reloaded
        // (then explained, if it ends again), as WebKit's do: the panel does both (`Msg`).
        let _ = webview.add_NavigationCompleted(&failed_loads(tab, tx.clone()), &mut token);
        let _ = webview.add_ProcessFailed(&crashes(tab, tx.clone()), &mut token);
    }
}

/// The page's messages (`window.ipc.postMessage`, which wry defines on every page) for the
/// panel, from the address WebView2 says sent each, as wry's own handler would hand them over
/// but without ending the app (`page_sender`). One that isn't a string is passed over, as wry
/// does.
fn messages(
    tab: u64,
    tx: async_channel::Sender<Msg>,
) -> ICoreWebView2WebMessageReceivedEventHandler {
    WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut body = PWSTR::null();
        // SAFETY: the event's own arguments, on the view's thread, during the event.
        if unsafe { args.TryGetWebMessageAsString(&mut body) }.is_err() {
            return Ok(());
        }
        let body = webview2_com::take_pwstr(body);
        // SAFETY: as above.
        let source = text(|s| unsafe { args.Source(s) });
        if let Some(origin) = super::page_sender(&source) {
            let _ = tx.try_send(Msg::Ipc { tab, origin, body });
        }
        Ok(())
    }))
}

thread_local! {
    /// The navigations that ended on WebView2's own error page (`ContentLoading` says so, before
    /// the navigation completes), until their `NavigationCompleted` says why.
    static ERROR_PAGES: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
}

/// Navigation `id` is showing WebView2's own error page (`native::watch`).
pub fn error_page_shown(id: u64) {
    ERROR_PAGES.with(|pages| pages.borrow_mut().insert(id));
}

/// A load that failed: one message to the panel, with WebView2's reason, which Trek's page puts
/// in words (`asks::load_failure`). A failure is a load WebView2 put its own error page up for:
/// one it only stopped (a newer load, a link handed to another app, a download) reports failing
/// too, with a reason, but the page it was on stays, and a server's own 404 page shows as it is.
/// WebView2 calls some failures "unknown" (a refused connection): said as unreachable
/// (`UNEXPLAINED`).
fn failed_loads(
    tab: u64,
    tx: async_channel::Sender<Msg>,
) -> ICoreWebView2NavigationCompletedEventHandler {
    NavigationCompletedEventHandler::create(Box::new(move |view, args| {
        let (Some(view), Some(args)) = (view, args) else {
            return Ok(());
        };
        let mut ok = BOOL::default();
        let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
        let mut navigation = 0u64;
        // SAFETY: the event's own view and arguments, on the thread it's raised on.
        unsafe {
            args.NavigationId(&mut navigation)?;
            args.IsSuccess(&mut ok)?;
        }
        // WebView2 drops an app's address without a word in a popup a frame opened by itself:
        // the panel closes the empty popup.
        let dropped = GOING.with(|g| {
            let mut going = g.borrow_mut();
            let own = going.get(&tab).is_some_and(|(id, ..)| *id == navigation);
            own.then(|| going.remove(&tab)).flatten()
        });
        if let Some((_, url, _)) = dropped
            && by_itself(tab)
        {
            let _ = tx.try_send(Msg::AppLink {
                tab,
                url,
                by: SentBy::Load,
                user: false,
            });
        }
        let error_page = ERROR_PAGES.with(|pages| pages.borrow_mut().remove(&navigation));
        if ok.as_bool() || !error_page {
            return Ok(());
        }
        unsafe { args.WebErrorStatus(&mut status)? };
        let url = text(|p| unsafe { view.Source(p) });
        let code = i64::from(status.0);
        let code = if super::asks::load_failure(WEBVIEW2, code, &url).is_some() {
            code
        } else {
            UNEXPLAINED
        };
        let _ = tx.try_send(Msg::LoadFailed {
            tab,
            url,
            domain: WEBVIEW2.into(),
            code,
        });
        Ok(())
    }))
}

/// The page's own process ending (it exited, or stopped responding): to the panel as a crash.
fn crashes(tab: u64, tx: async_channel::Sender<Msg>) -> ICoreWebView2ProcessFailedEventHandler {
    ProcessFailedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        // SAFETY: the event's own arguments, on the thread it's raised on.
        unsafe { args.ProcessFailedKind(&mut kind)? };
        if page_process_ended(kind) {
            let _ = tx.try_send(Msg::Crashed(tab));
        }
        Ok(())
    }))
}

/// WebView2's process failure is the page's own process ending, as WebKit's web content process
/// does: it exited (`RENDER_PROCESS_EXITED`, 1), or stopped responding (`…_UNRESPONSIVE`, 2). A
/// frame's, the GPU's or a helper's ending leaves the page as it is.
fn page_process_ended(kind: COREWEBVIEW2_PROCESS_FAILED_KIND) -> bool {
    matches!(kind.0, 1 | 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_is_asked_about_in_the_name_of_who_went_there() {
        let (shop, sign_in) = ("https://shop.example/pay?1", "https://id.example/");
        let (load, page, frame) = (
            SentBy::Load,
            SentBy::Document("https://shop.example/".into()),
            SentBy::Frame(sign_in.into()),
        );
        // The page, by a click or by itself, or a sign-in that ends in a redirect.
        for by in [&load, &page] {
            for user in [true, false] {
                assert_eq!(who_asks(by, shop, false, user), Asks::Page);
                // A new tab, before its first page.
                assert_eq!(who_asks(by, "", false, user), Asks::Page);
            }
        }
        // A frame, only when the user clicked there; WebView2 doesn't say so of its link to the
        // whole tab, which Chromium lets it follow only then.
        assert_eq!(who_asks(&frame, shop, false, true), Asks::Site(sign_in));
        assert_eq!(who_asks(&frame, shop, false, false), Asks::Nobody);
        let top = SentBy::Document(sign_in.into());
        assert_eq!(who_asks(&top, shop, false, false), Asks::Site(sign_in));
        // One of the page's own site is the page, but still not by itself.
        let own = SentBy::Frame("https://shop.example/frame".into());
        assert_eq!(who_asks(&own, shop, false, true), Asks::Page);
        assert_eq!(who_asks(&own, shop, false, false), Asks::Nobody);
        // One of no site isn't the page either.
        let sandboxed = SentBy::Frame(String::new());
        assert_eq!(who_asks(&sandboxed, shop, false, true), Asks::Site(""));
        // A popup a frame opened by itself, before its page.
        assert_eq!(who_asks(&load, sign_in, true, false), Asks::Nobody);
        assert_eq!(who_asks(&load, sign_in, true, true), Asks::Page);
    }

    #[test]
    fn only_the_pages_own_process_ending_is_a_crash() {
        let kind = COREWEBVIEW2_PROCESS_FAILED_KIND;
        assert!(page_process_ended(kind(1)) && page_process_ended(kind(2)));
        for other in [0, 3, 4, 5, 6, 7, 8, 9] {
            assert!(!page_process_ended(kind(other)), "{other}");
        }
    }
}

/// `alert`, `confirm`, `prompt` to the bar; "Leave this page?" says yes.
fn dialogs(
    tab: u64,
    tx: async_channel::Sender<Msg>,
) -> ICoreWebView2ScriptDialogOpeningEventHandler {
    ScriptDialogOpeningEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        let mut kind = COREWEBVIEW2_SCRIPT_DIALOG_KIND::default();
        // SAFETY: the event's own arguments, on the thread it's raised on.
        unsafe { args.Kind(&mut kind)? };
        let message = text(|p| unsafe { args.Message(p) });
        let kind = match kind {
            COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT => AskKind::Alert(message),
            COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM => AskKind::Confirm(message),
            COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT => AskKind::Prompt {
                message,
                default: text(|p| unsafe { args.DefaultText(p) }),
            },
            // `beforeunload`: WebKit leaves without asking, and so does Trek here.
            _ => return unsafe { args.Accept() },
        };
        let site = site_of_url(&text(|p| unsafe { args.Uri(p) }));
        let deferral = unsafe { args.GetDeferral()? };
        ask(tab, &tx, site, kind, Waiting::Dialog(args, deferral));
        Ok(())
    }))
}

/// Camera, microphone and location to the bar, for this request only; notifications refused.
/// The rest (clipboard, MIDI, …) as WebView2 decides.
fn permissions(
    tab: u64,
    tx: async_channel::Sender<Msg>,
) -> ICoreWebView2PermissionRequestedEventHandler {
    PermissionRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
        // SAFETY: the event's own arguments, on the thread it's raised on.
        unsafe { args.PermissionKind(&mut kind)? };
        let kind = match kind {
            COREWEBVIEW2_PERMISSION_KIND_CAMERA => AskKind::Camera,
            COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => AskKind::Microphone,
            COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => AskKind::Location,
            // As WebKit answers them: the site carries on without.
            COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => {
                this_time_only(&args);
                return unsafe { args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY) };
            }
            _ => return Ok(()),
        };
        this_time_only(&args);
        let site = site_of_url(&text(|p| unsafe { args.Uri(p) }));
        let deferral = unsafe { args.GetDeferral()? };
        ask_permission(tab, &tx, site, kind, (args, deferral));
        Ok(())
    }))
}

/// The answer holds for this request alone, as WebKit's does: WebView2 would otherwise keep it in
/// the profile and never ask again.
fn this_time_only(args: &ICoreWebView2PermissionRequestedEventArgs) {
    if let Ok(args) = args.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
        // SAFETY: the event's own arguments, on the thread it's raised on.
        let _ = unsafe { args.SetSavesInProfile(false) };
    }
}

/// A link only another app opens, the page's or a frame's in it: the bar asks (`Msg::AppLink`),
/// and opens it itself.
fn apps(
    tab: u64,
    tx: async_channel::Sender<Msg>,
) -> ICoreWebView2LaunchingExternalUriSchemeEventHandler {
    LaunchingExternalUriSchemeEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        // SAFETY: the event's own arguments, on the thread it's raised on.
        unsafe { args.SetCancel(true)? };
        let url = text(|p| unsafe { args.Uri(p) });
        let from = text(|p| unsafe { args.InitiatingOrigin(p) });
        let mut user = BOOL::default();
        unsafe { args.IsUserInitiated(&mut user)? };
        // The tab itself says so first (`no_app`), a frame doesn't.
        let by = match GOING.with(|g| g.borrow_mut().remove(&tab)) {
            Some((_, to, redirected)) if to == url => match redirected {
                true => SentBy::Load,
                false => SentBy::Document(from),
            },
            _ => SentBy::Frame(from),
        };
        let user = user.as_bool();
        let _ = tx.try_send(Msg::AppLink { tab, url, by, user });
        Ok(())
    }))
}

/// The page itself (not a frame in it: those are WebView2's `FrameNavigationStarting`) going to
/// an address no app on this PC opens, a link or a redirect: WebView2 would drop it without a word
/// (it raises `LaunchingExternalUriScheme` only for a scheme an app took), so the bar says so, as
/// on the Mac.
fn no_app(
    tab: u64,
    webview: ICoreWebView2,
    tx: async_channel::Sender<Msg>,
) -> ICoreWebView2NavigationStartingEventHandler {
    NavigationStartingEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        // SAFETY: the event's own arguments, on the thread it's raised on.
        let url = text(|p| unsafe { args.Uri(p) });
        // A file of this computer's that Trek didn't load in this tab for the user, whatever
        // asked for it (a link, the page's script): refused, and the user asked (`file_gate`).
        if !super::file_gate::allows(tab, &url) {
            unsafe { args.SetCancel(true)? };
            let _ = tx.try_send(Msg::LocalFile { tab, url });
            return Ok(());
        }
        let mut started = BOOL::default();
        let mut redirected = BOOL::default();
        unsafe {
            args.IsUserInitiated(&mut started)?;
            args.IsRedirected(&mut redirected)?;
        }
        if !view_loads(&url) {
            if app_for(&url).is_none() {
                unsafe { args.SetCancel(true)? };
                let _ = tx.try_send(Msg::AppLink {
                    tab,
                    url,
                    by: SentBy::Load,
                    user: started.as_bool(),
                });
                return Ok(());
            }
            // `LaunchingExternalUriScheme` follows, and says who sent the tab there (`apps`).
            let mut navigation = 0u64;
            unsafe { args.NavigationId(&mut navigation)? };
            let going = (navigation, url.clone(), redirected.as_bool());
            GOING.with(|g| g.borrow_mut().insert(tab, going));
        }
        // A link out of a site's page goes to the person's own browser (`site`). WebView2 doesn't
        // say a link was followed, only that the user started it: a redirect isn't, nor is a
        // form.
        if started.as_bool()
            && !redirected.as_bool()
            && !posts(&args)
            && super::site::leaves(tab, &text(|p| unsafe { webview.Source(p) }), &url)
        {
            unsafe { args.SetCancel(true)? };
            let _ = tx.try_send(Msg::Outside(url));
            return Ok(());
        }
        // While an agent's action that wasn't approved as a submission runs in this tab, a form
        // POST to another site is refused: `agent.js` checks the element again before it acts,
        // but the page's own handlers can still move the form in between. WebView2 doesn't say
        // a navigation came from a form, so only a request with a body is caught here; a GET
        // from one can't be told apart from a link.
        if super::form_guarded(tab) && posts(&args) && foreign_to_page(&webview, &url) {
            unsafe { args.SetCancel(true)? };
            let _ = tx.try_send(Msg::SubmitBlocked { tab, url });
        }
        Ok(())
    }))
}

/// A frame's navigation in tab `tab`: one to a file the tab wasn't allowed is refused.
fn frame_files(tab: u64) -> ICoreWebView2NavigationStartingEventHandler {
    NavigationStartingEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        // SAFETY: the event's own arguments, on the thread it's raised on.
        let url = text(|p| unsafe { args.Uri(p) });
        if !super::file_gate::allows(tab, &url) {
            tracing::info!("browser: tab {tab}'s frame was kept from a local file");
            unsafe { args.SetCancel(true)? };
        }
        Ok(())
    }))
}

/// Whether navigation `args` carries a request body (a form's POST).
fn posts(args: &ICoreWebView2NavigationStartingEventArgs) -> bool {
    let Ok(args) = args.cast::<ICoreWebView2NavigationStartingEventArgs2>() else {
        return false;
    };
    let Ok(headers) = (unsafe { args.RequestHeaders() }) else {
        return false;
    };
    ["Content-Length", "Transfer-Encoding"].iter().any(|name| {
        let mut yes = BOOL::default();
        unsafe { headers.Contains(&HSTRING::from(*name), &mut yes) }.is_ok() && yes.as_bool()
    })
}

/// Whether `url` is on a site other than the page `webview` shows.
fn foreign_to_page(webview: &ICoreWebView2, url: &str) -> bool {
    let current = text(|p| unsafe { webview.Source(p) });
    match (super::origin_of(url), super::origin_of(&current)) {
        (Some(a), Some(b)) => !a.eq_ignore_ascii_case(b),
        _ => false,
    }
}

/// A popup's view on its way from the panel to wry's thread, which hands it back to WebView2 on
/// the views' thread (`SetNewWindow`).
pub struct NewView(pub ICoreWebView2);

// SAFETY: only carried across: WebView2 is called on the thread that made the view.
unsafe impl Send for NewView {}

/// How long a page's `window.open` waits for the panel to make the popup's view (the page is held
/// meanwhile); past it, the page gets no popup.
const POPUP_WAIT: Duration = Duration::from_secs(20);

/// wry's call, on a thread of its own while WebView2 holds the request, for the view a page in tab
/// `opener` opens: the panel makes it (`Msg::OpenPopup`) and sends it back here. No view (the
/// opener's gone, an address another app opens, no answer in time) refuses it: the page's
/// `window.open` gets `null`.
pub fn new_window(
    opener: u64,
    url: String,
    features: wry::NewWindowFeatures,
    tx: &async_channel::Sender<Msg>,
) -> wry::NewWindowResponse {
    let size = features.size.map(|s| (s.width, s.height));
    let (made, view) = std::sync::mpsc::sync_channel(1);
    let asked = tx.try_send(Msg::OpenPopup {
        opener,
        url,
        size,
        from: features.opener,
        made,
    });
    if asked.is_err() {
        return wry::NewWindowResponse::Deny;
    }
    match view.recv_timeout(POPUP_WAIT) {
        Ok(Some(NewView(webview))) => wry::NewWindowResponse::Create { webview },
        _ => wry::NewWindowResponse::Deny,
    }
}

/// Whether WebView2 shows `url` itself: the schemes `link_kind` names, and WebView2's own (an
/// extension's pages, its developer tools, a page's source).
pub fn view_loads(url: &str) -> bool {
    const OWN: [&str; 4] = ["chrome-extension", "devtools", "edge", "view-source"];
    link_kind(url) == LinkKind::View
        || scheme_of(url).is_some_and(|s| OWN.iter().any(|own| s.eq_ignore_ascii_case(own)))
}

/// The app that opens `url` on this PC, by its name (its scheme's association); `None` when none
/// does (Windows would only offer to look for one).
pub fn app_for(url: &str) -> Option<String> {
    use windows_61::Win32::UI::Shell::{
        ASSOCF_IS_PROTOCOL, ASSOCSTR, ASSOCSTR_EXECUTABLE, ASSOCSTR_FRIENDLYAPPNAME,
        AssocQueryStringW,
    };
    let scheme = HSTRING::from(scheme_of(url)?);
    let query = |what: ASSOCSTR| -> Option<String> {
        let mut len = 0u32;
        // SAFETY: a length query, then a buffer of that length.
        let _ = unsafe {
            AssocQueryStringW(
                ASSOCF_IS_PROTOCOL,
                what,
                &scheme,
                PCWSTR::null(),
                None,
                &mut len,
            )
        };
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        let got = unsafe {
            AssocQueryStringW(
                ASSOCF_IS_PROTOCOL,
                what,
                &scheme,
                PCWSTR::null(),
                Some(PWSTR(buf.as_mut_ptr())),
                &mut len,
            )
        };
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let text = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        (got.is_ok() && !text.is_empty()).then_some(text)
    };
    // "Pick an app": an association to Windows' app picker is no app.
    let exe = query(ASSOCSTR_EXECUTABLE);
    if exe
        .as_deref()
        .is_some_and(|e| e.to_ascii_lowercase().ends_with("\\openwith.exe"))
    {
        return None;
    }
    query(ASSOCSTR_FRIENDLYAPPNAME).or_else(|| exe.map(|_| "its app".to_string()))
}
