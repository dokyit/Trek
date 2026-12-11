//! Saved passwords in the Browser (macOS): Trek offers to fill the passwords it keeps
//! (`trek_passkeys::vault`) and to save the ones the user signs in with.
//!
//! `passwords.js` runs in a content world of Trek's own (`TrekPasswords`), the only place its
//! native handler (`trekPasswords`) exists, in the top frame only: it says when the page has a
//! sign-in's fields, and what the user sent. The origin of every message is WebKit's
//! (`WKFrameInfo`), and a frame's messages are dropped, so a password is never offered to, or
//! taken from, a frame of any origin.
//!
//! Nothing is filled by itself. When Trek keeps a password the page may take
//! (`vault::fills`: the exact origin, or the same site over https), a key shows in the toolbar
//! (`browser-password-offer`); pressing it opens Trek's bar with the accounts, and the one picked
//! is filled after Touch ID or the account password confirms it, and only if the page is still
//! at the origin it was offered for. The toolbar and the bar are Trek's own: a page can't see or
//! press them, and neither can an agent's browser tools. While a password Trek filled is in a
//! page, an agent's `browser_eval` there asks the user every time, whatever the thread's access
//! (`agent.rs`).
//!
//! After the user sends a password Trek doesn't keep (or keeps another for that account), the
//! bar offers to save or update it. Not while an agent is driving the Browser: what it types is
//! the agent's, not the user's to keep.

use super::BrowserPanel;
use super::passkeys::{BAR_HEIGHT, BAR_SETTLES};
use crate::assets::Lucide;
use crate::scale::{text, to_rems};
use block2::{Block, RcBlock};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSDictionary, NSError, NSString};
use objc2_web_kit::{
    WKContentWorld, WKScriptMessage, WKScriptMessageHandlerWithReply, WKUserContentController,
    WKUserScript, WKUserScriptInjectionTime,
};
use serde_json::Value;
#[cfg(feature = "shots")]
use serde_json::json;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use trek_passkeys::vault::{Entry, Fill, Saved, Vault};
use wry::WebViewExtMacOS as _;
use zeroize::Zeroizing;

const JS: &str = include_str!("passwords.js");
const WORLD: &str = "TrekPasswords";
const HANDLER: &str = "trekPasswords";

/// How long a sign-in's first step (the account alone) is remembered for its second.
const USERNAME_KEPT: Duration = Duration::from_secs(300);

/// Whether new views offer to save and fill passwords: the user's setting.
static ENABLED: AtomicBool = AtomicBool::new(true);

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub struct Ivars {
    tab: u64,
    tx: async_channel::Sender<super::Msg>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; the ivars are dropped with the object.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "TrekBrowserPasswordHandler"]
    #[ivars = Ivars]
    struct Handler;

    unsafe impl NSObjectProtocol for Handler {}

    unsafe impl WKScriptMessageHandlerWithReply for Handler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:replyHandler:))]
        fn received(
            &self,
            _controller: &WKUserContentController,
            message: &WKScriptMessage,
            done: &Block<dyn Fn(*mut AnyObject, *mut NSString)>,
        ) {
            // Nothing goes back to the page.
            done.call((std::ptr::null_mut(), std::ptr::null_mut()));
            let frame = unsafe { message.frameInfo() };
            if !unsafe { frame.isMainFrame() } {
                return;
            }
            let body = unsafe { message.body() }
                .downcast::<NSString>()
                .map(|s| s.to_string())
                .unwrap_or_default();
            if body.len() > 64 * 1024 {
                return;
            }
            let origin = unsafe { frame.securityOrigin() };
            let port = u16::try_from(unsafe { origin.port() }).unwrap_or(0);
            let origin = trek_passkeys::Origin::new(
                &unsafe { origin.protocol() }.to_string(),
                &unsafe { origin.host() }.to_string(),
                port,
            );
            let v = self.ivars();
            let _ = v.tx.try_send(super::Msg::Password {
                tab: v.tab,
                origin: origin.serialize(),
                body: Zeroizing::new(body),
            });
        }
    }
);

/// Give view `wv` (tab `tab`) Trek's saved passwords, before it loads its first page.
pub fn install(wv: &wry::WebView, tab: u64, tx: async_channel::Sender<super::Msg>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let controller = unsafe { wv.webview().configuration().userContentController() };
    let handler: Retained<Handler> = {
        let this = mtm.alloc::<Handler>().set_ivars(Ivars { tab, tx });
        unsafe { msg_send![super(this), init] }
    };
    unsafe {
        let world = WKContentWorld::worldWithName(&NSString::from_str(WORLD), mtm);
        let name = NSString::from_str(HANDLER);
        controller.removeScriptMessageHandlerForName_contentWorld(&name, &world);
        controller.addScriptMessageHandlerWithReply_contentWorld_name(
            ProtocolObject::from_ref(&*handler),
            &world,
            &name,
        );
        controller.addUserScript(
            &WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                WKUserScript::alloc(mtm),
                &NSString::from_str(JS),
                WKUserScriptInjectionTime::AtDocumentStart,
                true,
                &world,
            ),
        );
    }
}

/// Fill `username` and `password` into the page `wv` shows, in Trek's world, if it is still at
/// `origin`. The script's answer: `filled`, `username` (a first step: the account only),
/// `moved` (the page went elsewhere) or `none` (no field to fill).
fn fill(
    wv: &wry::WebView,
    origin: &str,
    username: &str,
    password: &str,
) -> async_channel::Receiver<String> {
    // The values go as the call's arguments, never into the script's text.
    in_world(
        wv,
        "return globalThis.__trekFill ? globalThis.__trekFill(o, u, p) : 'none';",
        &[("o", origin), ("u", username), ("p", password)],
    )
}

/// Tell tab `wv`'s page script that an agent ran a script in this document.
fn mark_scripted(wv: &wry::WebView) {
    let _ = in_world(
        wv,
        "return globalThis.__trekScripted ? globalThis.__trekScripted() : 'none';",
        &[],
    );
}

/// Run `script` (with `args` as its named arguments) in Trek's passwords world, top frame;
/// its answer as text ("" when there was none).
fn in_world(
    wv: &wry::WebView,
    script: &str,
    args: &[(&str, &str)],
) -> async_channel::Receiver<String> {
    let (tx, rx) = async_channel::bounded(1);
    let Some(mtm) = MainThreadMarker::new() else {
        let _ = tx.try_send(String::new());
        return rx;
    };
    let done = RcBlock::new(move |value: *mut AnyObject, _error: *mut NSError| {
        let answer = unsafe { value.as_ref() }
            .and_then(|v| v.downcast_ref::<NSString>())
            .map(|s| s.to_string())
            .unwrap_or_default();
        let _ = tx.try_send(answer);
    });
    let keys: Vec<Retained<NSString>> = args.iter().map(|(k, _)| NSString::from_str(k)).collect();
    let values: Vec<Retained<NSString>> = args.iter().map(|(_, v)| NSString::from_str(v)).collect();
    let key_refs: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    let value_refs: Vec<&AnyObject> = values.iter().map(|v| -> &AnyObject { v }).collect();
    let args = NSDictionary::<NSString, AnyObject>::from_slices(&key_refs, &value_refs);
    unsafe {
        let world = WKContentWorld::worldWithName(&NSString::from_str(WORLD), mtm);
        wv.webview()
            .callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(script),
                Some(&args),
                None,
                &world,
                Some(&done),
            );
    }
    rx
}

/// What a tab's page said about its fields, and what Trek could fill there.
#[derive(Default)]
pub(super) struct TabPasswords {
    /// The page's origin, as WebKit gave it with the last message.
    origin: String,
    password_field: bool,
    username_field: bool,
    /// The passwords Trek keeps that this page may take.
    pub(super) offers: Vec<(Entry, Fill)>,
    /// A sign-in's first step: the account, its origin, and when.
    username: Option<(String, String, Instant)>,
    /// Trek filled a password into this page (until it navigates): an agent's script there
    /// asks the user every time.
    pub(super) filled: bool,
    /// An agent ran a script in this page: it could have left a listener for what Trek fills
    /// in, so Trek fills only after a reload.
    scripted: bool,
}

/// The bar's question.
pub(super) enum BarAsk {
    /// Which account to fill (`offers`, as the tab had them when the key was pressed).
    Fill {
        tab: u64,
        origin: String,
        offers: Vec<(Entry, Fill)>,
    },
    /// Save the password the user just sent (`update`: Trek keeps another for that account).
    Save {
        tab: u64,
        origin: String,
        username: String,
        password: Zeroizing<String>,
        update: bool,
    },
    /// The user said yes: Touch ID is up (filling), or the save is under way.
    Busy { tab: u64, origin: String },
    /// An agent ran a script in the page: fill after a reload.
    Reload { tab: u64, origin: String },
}

impl BarAsk {
    fn tab(&self) -> u64 {
        match self {
            BarAsk::Fill { tab, .. }
            | BarAsk::Save { tab, .. }
            | BarAsk::Busy { tab, .. }
            | BarAsk::Reload { tab, .. } => *tab,
        }
    }

    fn origin(&self) -> &str {
        match self {
            BarAsk::Fill { origin, .. }
            | BarAsk::Save { origin, .. }
            | BarAsk::Busy { origin, .. }
            | BarAsk::Reload { origin, .. } => origin,
        }
    }
}

/// The panel's saved-password state.
#[derive(Default)]
pub(super) struct State {
    pub(super) tabs: HashMap<u64, TabPasswords>,
    bar: Option<(BarAsk, Instant)>,
    /// The passwords Trek filled into each tab, kept until the tab closes: no agent tool's
    /// answer carries one (`password_redact`), whatever page the tab is on by then.
    filled_secrets: HashMap<u64, Vec<Zeroizing<String>>>,
}

/// A site as the bar names it: the origin without `https://`.
fn shown(origin: &str) -> &str {
    origin.strip_prefix("https://").unwrap_or(origin)
}

/// An account's name as the bar shows it: the site wrote it (or an import, in earlier versions), so it is one short
/// line with nothing invisible in it (`trek_passkeys::store::named`).
fn account(name: &str) -> String {
    trek_passkeys::store::named(name, "").unwrap_or_else(|| "no user name".into())
}

/// What the bar says: headline, note, its no and its yes buttons.
pub(super) struct BarWords {
    pub headline: String,
    pub note: String,
    pub no: Option<&'static str>,
    pub yes: Vec<String>,
}

fn words(ask: &BarAsk) -> BarWords {
    let here = crate::words::words().this_computer;
    match ask {
        BarAsk::Fill { origin, offers, .. } => BarWords {
            headline: if offers.len() == 1 {
                format!("On {}: fill “{}”?", shown(origin), account(&offers[0].0.username))
            } else {
                format!("On {}: fill which password?", shown(origin))
            },
            note: "Touch ID or your password confirms it. Trek fills this page itself, never a frame inside it.".into(),
            no: Some("Not Now"),
            yes: if offers.len() == 1 {
                vec!["Fill".into()]
            } else {
                offers
                    .iter()
                    .map(|(e, f)| match f {
                        Fill::Exact => account(&e.username),
                        Fill::SameSite => format!("{} ({})", account(&e.username), e.site()),
                    })
                    .collect()
            },
        },
        BarAsk::Save {
            origin,
            username,
            update,
            ..
        } => BarWords {
            headline: if *update {
                format!("On {}: update “{}”?", shown(origin), account(username))
            } else {
                format!("On {}: save “{}”?", shown(origin), account(username))
            },
            note: format!(
                "Trek keeps it on {here}, sealed under a key in your login keychain, and offers it only on this site. Settings › Passwords & Passkeys has everything it keeps."
            ),
            no: Some("Not Now"),
            yes: vec![if *update { "Update" } else { "Save" }.into()],
        },
        BarAsk::Reload { origin, .. } => BarWords {
            headline: format!("On {}: reload the page, then fill", shown(origin)),
            note: "An agent ran a script on this page, and it could read a password Trek fills in. Reloading starts the page afresh; the key fills it then.".into(),
            no: Some("Not Now"),
            yes: vec!["Reload".into()],
        },
        BarAsk::Busy { origin, .. } => BarWords {
            headline: format!("On {}: confirm it’s you", shown(origin)),
            note: "Touch ID or your Mac’s password, in the system’s own prompt.".into(),
            no: None,
            yes: vec![],
        },
    }
}

impl BrowserPanel {
    /// A message from tab `tab`'s page (its top frame, at `origin` by WebKit's account).
    pub(super) fn password_message(
        &mut self,
        tab: u64,
        origin: String,
        body: Zeroizing<String>,
        cx: &mut Context<Self>,
    ) {
        let Ok(msg) = serde_json::from_str::<Value>(&body) else {
            return;
        };
        let text = |k: &str| msg[k].as_str().unwrap_or_default().to_string();
        match msg["kind"].as_str() {
            Some("fields") => {
                let entry = self.passwords.tabs.entry(tab).or_default();
                if entry.origin != origin {
                    // An agent's script marked before the page's first word still counts.
                    let scripted = entry.scripted && entry.origin.is_empty();
                    *entry = TabPasswords {
                        origin: origin.clone(),
                        scripted,
                        ..TabPasswords::default()
                    };
                }
                entry.password_field = msg["password"].as_bool() == Some(true);
                entry.username_field = msg["username"].as_bool() == Some(true);
                // What the page's script world remembers of this document (one the back/forward
                // cache brought back has both still).
                entry.scripted |= msg["scripted"].as_bool() == Some(true);
                entry.filled |= msg["filled"].as_bool() == Some(true);
                self.password_offers_refresh(tab, cx);
            }
            Some("username") => {
                let name = trek_passkeys::text::one_line(&text("username"));
                if let Some(t) = self.passwords.tabs.get_mut(&tab)
                    && !name.is_empty()
                {
                    t.username = Some((origin, name, Instant::now()));
                }
            }
            Some("submitted") => {
                if self.passkey_agent(cx).is_some() || self.agent.acting() {
                    return;
                }
                let password = Zeroizing::new(text("password"));
                if password.is_empty() || password.len() > trek_passkeys::text::MAX_VALUE {
                    return;
                }
                // The page wrote it: one line, nothing invisible in it.
                let mut username = trek_passkeys::text::one_line(&text("username"));
                if username.is_empty()
                    && let Some((o, name, at)) = self
                        .passwords
                        .tabs
                        .get(&tab)
                        .and_then(|t| t.username.clone())
                    && o == origin
                    && at.elapsed() < USERNAME_KEPT
                {
                    username = name;
                }
                if trek_passkeys::text::web_origin(&origin).as_deref() != Some(origin.as_str()) {
                    return;
                }
                let (o, u, p) = (origin.clone(), username.clone(), password.clone());
                cx.spawn(async move |this, cx| {
                    let saved = cx
                        .background_spawn(async move { Vault::default().same_as_saved(&o, &u, &p) })
                        .await;
                    let update = match saved {
                        Ok(None) => false,
                        Ok(Some(false)) => true,
                        // The same password, or a list that can't be read: nothing to offer.
                        Ok(Some(true)) | Err(_) => return,
                    };
                    let _ = this.update(cx, |p, cx| {
                        p.passwords.bar = Some((
                            BarAsk::Save {
                                tab,
                                origin,
                                username,
                                password,
                                update,
                            },
                            Instant::now(),
                        ));
                        cx.notify();
                    });
                })
                .detach();
            }
            _ => {}
        }
    }

    /// Read again what tab `tab`'s page may be offered, off the main thread.
    fn password_offers_refresh(&mut self, tab: u64, cx: &mut Context<Self>) {
        let Some(t) = self.passwords.tabs.get(&tab) else {
            return;
        };
        if !t.password_field && !t.username_field {
            if let Some(t) = self.passwords.tabs.get_mut(&tab) {
                t.offers.clear();
            }
            cx.notify();
            return;
        }
        let origin = t.origin.clone();
        cx.spawn(async move |this, cx| {
            let o = origin.clone();
            let offers = cx
                .background_spawn(async move { Vault::default().for_page(&o).unwrap_or_default() })
                .await;
            let _ = this.update(cx, |p, cx| {
                if let Some(t) = p.passwords.tabs.get_mut(&tab)
                    && t.origin == origin
                {
                    t.offers = offers;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Tab `tab`'s page is going: what Trek knew of it goes, and an offer to fill it. An offer
    /// to save what the user just sent stays (a sign-in moves on to the next page), unless the
    /// tab itself `closed`.
    pub(super) fn passwords_gone(&mut self, tab: u64, closed: bool, cx: &mut Context<Self>) {
        self.passwords.tabs.remove(&tab);
        if closed {
            self.passwords.filled_secrets.remove(&tab);
        }
        if self
            .passwords
            .bar
            .as_ref()
            .is_some_and(|(a, _)| a.tab() == tab && (closed || matches!(a, BarAsk::Fill { .. })))
        {
            self.passwords.bar = None;
        }
        cx.notify();
    }

    /// Whether a password Trek filled is in tab `tab`'s page.
    pub(super) fn password_filled(&self, tab: u64) -> bool {
        self.passwords.tabs.get(&tab).is_some_and(|t| t.filled)
    }

    /// An agent is about to run a script in tab `tab`'s page: Trek won't fill that page until
    /// it reloads (the script could leave a listener for the password, or point the form
    /// elsewhere).
    pub(super) fn password_agent_script(&mut self, tab: u64, cx: &mut Context<Self>) {
        self.passwords.tabs.entry(tab).or_default().scripted = true;
        if let Some(t) = self.tabs.iter().find(|t| t.id == tab) {
            mark_scripted(t.view.read(cx).raw());
        }
    }

    /// Whether an agent ran a script in tab `tab`'s page since it loaded (`payments` won't fill
    /// it until it reloads either).
    pub(super) fn password_scripted(&self, tab: u64) -> bool {
        self.passwords.tabs.get(&tab).is_some_and(|t| t.scripted)
    }

    /// A purchase Trek filled into tab `tab` (`payments`): the page counts as filled, as after a
    /// password, and `values` are taken out of every agent tool's answer from now on.
    pub(super) fn password_payment_filled(&mut self, tab: u64, values: Vec<Zeroizing<String>>) {
        self.passwords.tabs.entry(tab).or_default().filled = true;
        let kept = self.passwords.filled_secrets.entry(tab).or_default();
        for v in values {
            if !kept.iter().any(|k| k.as_str() == v.as_str()) {
                kept.push(v);
            }
        }
    }

    /// Take every password Trek filled in (in any tab) out of an agent tool's answer.
    pub(super) fn password_redact(&self, result: &mut Result<Value, String>) {
        let secrets: Vec<&str> = self
            .passwords
            .filled_secrets
            .values()
            .flatten()
            .map(|s| s.as_str())
            .filter(|s| s.chars().count() >= 4)
            .collect();
        if secrets.is_empty() {
            return;
        }
        match result {
            Ok(v) => redact_value(v, &secrets),
            Err(e) => redact_text(e, &secrets),
        }
    }

    /// The site the toolbar's key offers passwords for, when the front tab has some.
    pub(super) fn password_offer(&self) -> Option<&str> {
        if self.passwords.bar.is_some() {
            return None;
        }
        let t = self.passwords.tabs.get(&self.active)?;
        (!t.offers.is_empty() && (t.password_field || t.username_field)).then(|| shown(&t.origin))
    }

    /// The toolbar's key was pressed (or "Use a saved password" on the passkey bar): the front
    /// tab's accounts open on the bar.
    pub(super) fn password_open_offer(&mut self, tab: u64, cx: &mut Context<Self>) -> bool {
        let Some(t) = self.passwords.tabs.get(&tab) else {
            return false;
        };
        if t.offers.is_empty() {
            return false;
        }
        let ask = if t.scripted {
            BarAsk::Reload {
                tab,
                origin: t.origin.clone(),
            }
        } else {
            BarAsk::Fill {
                tab,
                origin: t.origin.clone(),
                offers: t.offers.clone(),
            }
        };
        self.passwords.bar = Some((ask, Instant::now()));
        cx.notify();
        true
    }

    /// Whether tab `tab` has passwords Trek could fill on its page now.
    pub(super) fn password_fillable(&self, tab: u64) -> bool {
        self.passwords
            .tabs
            .get(&tab)
            .is_some_and(|t| !t.offers.is_empty() && t.password_field)
    }

    fn password_unsettled(&self) -> bool {
        self.passwords
            .bar
            .as_ref()
            .is_some_and(|(_, since)| since.elapsed() < BAR_SETTLES)
    }

    pub(super) fn password_no(&mut self, cx: &mut Context<Self>) {
        if self
            .passwords
            .bar
            .as_ref()
            .is_some_and(|(a, _)| !matches!(a, BarAsk::Busy { .. }))
        {
            self.passwords.bar = None;
            cx.notify();
        }
    }

    /// The bar's yes: button `choice` (the account, for a fill with several).
    pub(super) fn password_yes(&mut self, choice: usize, cx: &mut Context<Self>) {
        let Some((ask, _)) = self.passwords.bar.take() else {
            return;
        };
        let (tab, origin) = (ask.tab(), ask.origin().to_string());
        match ask {
            BarAsk::Busy { .. } => {
                self.passwords.bar = Some((ask, Instant::now()));
            }
            BarAsk::Reload { .. } => {
                if let Some(t) = self.tabs.iter().find(|t| t.id == tab) {
                    let _ = t.view.read(cx).raw().reload();
                }
                cx.notify();
            }
            BarAsk::Save {
                username, password, ..
            } => {
                let o = origin.clone();
                cx.spawn(async move |this, cx| {
                    let saved = cx
                        .background_spawn(async move {
                            Vault::default().save(&o, &username, &password, trek_passkeys::now())
                        })
                        .await;
                    if matches!(saved, Ok(Saved::Added | Saved::Updated)) {
                        // Settings' list, if it's open, reads again.
                        crate::settings_view::passwords::list_changed();
                    }
                    let _ = this.update(cx, |p, cx| {
                        let message = match saved {
                            Ok(Saved::Added) => "Password saved".to_string(),
                            Ok(Saved::Updated) => "Password updated".to_string(),
                            Ok(Saved::Unchanged) => return,
                            Err(e) => e.to_string(),
                        };
                        p.workspace.update(cx, |_, cx| {
                            cx.emit(crate::workspace::WorkspaceEvent::Toast {
                                message,
                                undo: None,
                            })
                        });
                        p.password_offers_refresh(tab, cx);
                    });
                })
                .detach();
                cx.notify();
            }
            BarAsk::Fill { offers, .. } => {
                let Some((entry, _)) = offers.get(choice).cloned() else {
                    return;
                };
                let Some(auth) = trek_passkeys::platform() else {
                    return;
                };
                self.passwords.bar = Some((
                    BarAsk::Busy {
                        tab,
                        origin: origin.clone(),
                    },
                    Instant::now(),
                ));
                cx.notify();
                let reason = format!(
                    "fill your password for {} on {}",
                    account(&entry.username),
                    shown(&origin)
                );
                let id = entry.id.clone();
                // Touch ID is waited for on a thread of its own.
                let (tx, rx) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let got = auth
                        .verify(&reason)
                        .map_err(|_| ())
                        .and_then(|()| Vault::default().password(&id).map_err(|_| ()))
                        .ok()
                        .flatten();
                    let _ = tx.send_blocking(got);
                });
                cx.spawn(async move |this, cx| {
                    let password = rx.recv().await.ok().flatten();
                    let answer = this.update(cx, |p, cx| {
                        p.passwords.bar = None;
                        cx.notify();
                        let password = password?;
                        // The page must still be the one the user picked the account for.
                        let tab_now = p.tabs.iter().find(|t| t.id == tab)?;
                        let here = p.passwords.tabs.get(&tab).map(|t| t.origin.clone());
                        if here.as_deref() != Some(origin.as_str()) {
                            return None;
                        }
                        // An agent ran a script in it while Touch ID was up.
                        if p.passwords.tabs.get(&tab).is_some_and(|t| t.scripted) {
                            p.passwords.bar = Some((
                                BarAsk::Reload {
                                    tab,
                                    origin: origin.clone(),
                                },
                                Instant::now(),
                            ));
                            return None;
                        }
                        let secrets = p.passwords.filled_secrets.entry(tab).or_default();
                        if !secrets.iter().any(|s| s.as_str() == password.as_str()) {
                            secrets.push(password.clone());
                        }
                        Some(fill(
                            tab_now.view.read(cx).raw(),
                            &origin,
                            &entry.username,
                            &password,
                        ))
                    });
                    let Ok(Some(rx)) = answer else { return };
                    let said = rx.recv().await.unwrap_or_default();
                    if matches!(said.as_str(), "filled" | "username") {
                        let id = entry.id.clone();
                        let _ = this.update(cx, |p, _| {
                            if let Some(t) = p.passwords.tabs.get_mut(&tab) {
                                t.filled |= said == "filled";
                            }
                        });
                        cx.background_spawn(async move {
                            let _ = Vault::default().used(&id, trek_passkeys::now());
                        })
                        .detach();
                    }
                })
                .detach();
            }
        }
    }

    /// The toolbar's key, when the front tab's page could take a password Trek keeps.
    pub(super) fn password_offer_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let site = self.password_offer()?.to_string();
        Some(
            super::tool_button(
                "browser-password-offer",
                Lucide::KeyRound,
                format!("Fill a password Trek keeps for {site}"),
            )
            .selected(true)
            .on_click(cx.listener(|this, _, _, cx| {
                let tab = this.active;
                this.password_open_offer(tab, cx);
            }))
            .into_any_element(),
        )
    }

    /// The bar for the front tab's password question, if it has one (and no passkey question,
    /// which goes first).
    pub(super) fn password_bar(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (ask, _) = self.passwords.bar.as_ref()?;
        if ask.tab() != self.active || self.passkey_front().is_some() {
            return None;
        }
        let words = words(ask);
        let theme = cx.theme().clone();
        let accent = crate::palette::accent(cx);
        let several = words.yes.len() > 1;
        let yes = |ix: usize, label: &str, cx: &mut Context<Self>| {
            let button = Button::new(("browser-password-yes", ix))
                .xsmall()
                .label(label.to_string())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.password_unsettled() {
                        this.password_yes(ix, cx)
                    }
                }));
            if several {
                button.outline().icon(Lucide::KeyRound)
            } else {
                button.primary()
            }
        };
        let no = words.no.map(|label| {
            Button::new("browser-password-no")
                .xsmall()
                .outline()
                .label(label)
                .on_click(cx.listener(|this, _, _, cx| {
                    if !this.password_unsettled() {
                        this.password_no(cx)
                    }
                }))
        });
        let beside = (!several)
            .then(|| words.yes.first().map(|label| yes(0, label, cx)))
            .flatten();
        let accounts = several.then(|| {
            h_flex().gap(px(6.)).flex_wrap().children(
                words
                    .yes
                    .iter()
                    .enumerate()
                    .map(|(ix, label)| yes(ix, label, cx))
                    .collect::<Vec<_>>(),
            )
        });
        Some(
            v_flex()
                .id("browser-password")
                .flex_none()
                .h(px(BAR_HEIGHT))
                .overflow_hidden()
                .px(px(12.))
                .py(px(7.))
                .gap(px(4.))
                .text_size(to_rems(text::META))
                .bg(accent.opacity(0.08))
                .border_b_1()
                .border_color(theme.border)
                .child(
                    h_flex()
                        .flex_none()
                        .h(px(24.))
                        .gap(px(8.))
                        .child(Icon::new(Lucide::KeyRound).xsmall().text_color(accent))
                        .child(
                            div()
                                .id("browser-password-headline")
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(words.headline.clone()),
                        )
                        .child(
                            h_flex()
                                .flex_none()
                                .gap(px(6.))
                                .children(no)
                                .children(beside),
                        ),
                )
                .child(
                    v_flex()
                        .id("browser-password-note")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .pl(px(20.))
                        .gap(px(4.))
                        .children(accounts)
                        .child(
                            div()
                                .whitespace_normal()
                                .text_color(theme.muted_foreground)
                                .child(words.note),
                        ),
                )
                .into_any_element(),
        )
    }

    /// What the Browser knows of passwords, for the capture harness's `state`: never a
    /// password.
    #[cfg(feature = "shots")]
    pub(super) fn passwords_state(&self) -> Value {
        json!({
            "tabs": self.passwords.tabs.iter().map(|(id, t)| json!({
                "tab": id,
                "origin": t.origin,
                "password_field": t.password_field,
                "username_field": t.username_field,
                "offers": t.offers.iter().map(|(e, f)| json!({
                    "username": e.username,
                    "site": e.site(),
                    "fill": format!("{f:?}"),
                })).collect::<Vec<_>>(),
                "filled": t.filled,
            })).collect::<Vec<_>>(),
            "bar": self.passwords.bar.as_ref().map(|(a, _)| {
                let w = words(a);
                json!({
                    "tab": a.tab(),
                    "kind": match a { BarAsk::Fill { .. } => "fill", BarAsk::Save { .. } => "save", BarAsk::Busy { .. } => "busy", BarAsk::Reload { .. } => "reload" },
                    "headline": w.headline,
                    "note": w.note,
                    "no": w.no,
                    "yes": w.yes,
                })
            }),
            "kept": Vault::default().list().map(|l| l.len()).ok(),
            "list": Vault::default().list().unwrap_or_default().iter().take(50).map(|e| json!({
                "site": e.site(),
                "origin": e.origin,
                "username": e.username,
                "source": e.source,
                "used": e.last_used.is_some(),
            })).collect::<Vec<_>>(),
        })
    }

    /// The capture harness's `password yes [n]|no|offer`.
    #[cfg(feature = "shots")]
    pub(super) fn password_shots(
        &mut self,
        arg: &str,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        match arg.split_once(' ').unwrap_or((arg, "")) {
            ("offer", _) => {
                let tab = self.active;
                anyhow::ensure!(
                    self.password_offer().is_some() && self.password_open_offer(tab, cx),
                    "browser password offer: the toolbar offers no password"
                );
            }
            ("no", _) => {
                anyhow::ensure!(self.passwords.bar.is_some(), "browser password: no bar");
                self.password_no(cx)
            }
            ("yes", n) => {
                anyhow::ensure!(self.passwords.bar.is_some(), "browser password: no bar");
                self.password_yes(n.trim().parse().unwrap_or(0), cx)
            }
            _ => anyhow::bail!("browser password offer|yes [n]|no"),
        }
        Ok(())
    }
}

/// `text` with each of `secrets` in it put as dots.
fn redact_text(text: &mut String, secrets: &[&str]) {
    for s in secrets {
        if text.contains(s) {
            *text = text.replace(s, "••••••••");
        }
    }
}

fn redact_value(v: &mut Value, secrets: &[&str]) {
    match v {
        Value::String(t) => redact_text(t, secrets),
        Value::Array(a) => a.iter_mut().for_each(|v| redact_value(v, secrets)),
        Value::Object(o) => o.values_mut().for_each(|v| redact_value(v, secrets)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    // Named one by one: the panel's glob of GPUI brings its own `test` attribute with it.
    use super::{BarAsk, Entry, Fill, JS, Value, Zeroizing, redact_text, redact_value, words};

    #[test]
    fn a_filled_password_never_reaches_an_agent() {
        // Made at run time: no test holds anything shaped like a real secret.
        let pw = format!(
            "pw{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        );
        let text = format!("Typed: {pw}");
        let mut inner = serde_json::Map::new();
        inner.insert("value".into(), Value::String(pw.clone()));
        let mut outer = serde_json::Map::new();
        outer.insert("text".into(), Value::String(text));
        outer.insert("list".into(), Value::Array(vec![Value::Object(inner)]));
        let mut v = Value::Object(outer);
        redact_value(&mut v, &[pw.as_str()]);
        assert!(!v.to_string().contains(&pw), "{v}");
        assert_eq!(v["text"], "Typed: ••••••••");
        let mut e = format!("failed near {pw}");
        redact_text(&mut e, &[pw.as_str()]);
        assert!(!e.contains(&pw));
    }

    fn entry(user: &str, origin: &str) -> Entry {
        Entry {
            id: "id".into(),
            origin: origin.into(),
            username: user.into(),
            title: String::new(),
            has_note: false,
            created: 0,
            updated: 0,
            last_used: None,
            source: String::new(),
        }
    }

    #[test]
    fn the_bar_names_the_site_and_each_account() {
        let one = BarAsk::Fill {
            tab: 1,
            origin: "https://example.com".into(),
            offers: vec![(entry("alice", "https://example.com"), Fill::Exact)],
        };
        let w = words(&one);
        assert_eq!(w.headline, "On example.com: fill “alice”?");
        assert_eq!(w.yes, vec!["Fill"]);
        let two = BarAsk::Fill {
            tab: 1,
            origin: "https://login.example.com".into(),
            offers: vec![
                (entry("alice", "https://login.example.com"), Fill::Exact),
                (
                    entry("bob\u{202e}x\n", "https://example.com"),
                    Fill::SameSite,
                ),
            ],
        };
        let w = words(&two);
        assert_eq!(w.yes, vec!["alice", "bobx (example.com)"]);
        let save = BarAsk::Save {
            tab: 1,
            origin: "http://localhost:3000".into(),
            username: String::new(),
            password: Zeroizing::new("x".into()),
            update: true,
        };
        let w = words(&save);
        assert_eq!(
            w.headline,
            "On http://localhost:3000: update “no user name”?"
        );
        assert_eq!(w.yes, vec!["Update"]);
    }

    #[test]
    fn the_script_is_whole() {
        assert!(JS.contains("__trekFill") && JS.contains("isTrusted"));
        assert!(!JS.contains("eval("));
    }
}
