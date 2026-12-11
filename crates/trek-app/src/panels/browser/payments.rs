//! Filling an approved Link purchase into a checkout (`browser_fill_payment`,
//! `workspace::purchase`). macOS only for now: Windows and Linux have neither the isolated script
//! world nor the message channel yet (the parity ledger's `browser-passwords` row).
//!
//! `payments.js` runs in a content world of Trek's own (`TrekPayments`) in every frame, so it can
//! reach a payment processor's card fields, which sit in a frame of the processor's (Stripe
//! Elements, Shopify's checkout, Adyen). Each frame says once that it has card fields; WebKit
//! tells Trek that frame's origin (`WKFrameInfo`), which no page can forge. Trek fills:
//!
//! - the top frame, only while it is at the approved merchant's origin (the agent's field refs
//!   are used there);
//! - a frame whose origin is on [`PROCESSORS`], only while the top frame is at the approved
//!   merchant's origin;
//! - a Link Pay Token only into Stripe's own frame (`js.stripe.com`), never the top page, which
//!   could fake Link's field.
//!
//! The values go in as the call's arguments, never into a script's text, and are dropped after.
//! The page is then marked filled (an agent's `browser_eval` and `browser_screenshot` there ask
//! every time) and the values are taken out of every agent tool's answer (`passwords`). A page an
//! agent ran a script in is refused until it reloads.

// The origin rules are shared; only macOS's Browser fills with them so far.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use super::BrowserPanel;
use crate::workspace::purchase::PaymentFill;
use gpui_kit::Context;

/// The payment processors whose card-field frames Trek fills into (the owner's decision 8:
/// Stripe, Shopify and Adyen), by exact origin.
pub const PROCESSORS: [&str; 7] = [
    // Stripe Elements and Link's Pay Token field.
    "https://js.stripe.com",
    // Shopify checkout's card fields.
    "https://checkout.pci.shopifyinc.com",
    // Adyen's secured fields, by region.
    "https://checkoutshopper-live.adyen.com",
    "https://checkoutshopper-live-us.adyen.com",
    "https://checkoutshopper-live-au.adyen.com",
    "https://checkoutshopper-live-apse.adyen.com",
    "https://checkoutshopper-live-in.adyen.com",
];

/// Where a Link Pay Token may go.
pub const TOKEN_FRAME: &str = "https://js.stripe.com";

/// Whether a frame at `frame` (main or not) may be filled while the top page is at `top`, for a
/// purchase approved at `approved` (all origins as WebKit reports them).
pub fn may_fill(approved: &str, top: Option<&str>, frame: &str, main: bool, token: bool) -> bool {
    if top != Some(approved) {
        return false;
    }
    match (main, token) {
        (true, false) => frame == approved,
        (true, true) => false,
        (false, false) => PROCESSORS.contains(&frame),
        (false, true) => frame == TOKEN_FRAME,
    }
}

#[cfg(target_os = "macos")]
pub(super) use mac::install;

#[cfg(target_os = "macos")]
mod mac {
    use block2::{Block, RcBlock};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send};
    use objc2_foundation::{NSDictionary, NSError, NSString};
    use objc2_web_kit::{
        WKContentWorld, WKFrameInfo, WKScriptMessage, WKScriptMessageHandlerWithReply,
        WKUserContentController, WKUserScript, WKUserScriptInjectionTime,
    };
    use std::cell::RefCell;
    use std::collections::HashMap;
    use wry::WebViewExtMacOS as _;

    const JS: &str = include_str!("payments.js");
    pub(super) const WORLD: &str = "TrekPayments";
    const HANDLER: &str = "trekPayments";
    /// The most frames kept for a tab.
    const MAX_FRAMES: usize = 24;

    /// A frame that said it has card fields (or the top frame), with WebKit's word for its
    /// origin.
    pub(super) struct Frame {
        pub info: Retained<WKFrameInfo>,
        pub origin: String,
        pub main: bool,
    }

    thread_local! {
        /// Each tab's frames, newest last; the top frame's first message starts the list again.
        pub(super) static FRAMES: RefCell<HashMap<u64, Vec<Frame>>> = RefCell::new(HashMap::new());
    }

    pub struct Ivars {
        tab: u64,
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements; the ivars are dropped with the object.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "TrekBrowserPaymentHandler"]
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
                done.call((std::ptr::null_mut(), std::ptr::null_mut()));
                let body = unsafe { message.body() }
                    .downcast::<NSString>()
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                if body.len() > 1024 {
                    return;
                }
                let info = unsafe { message.frameInfo() };
                let main = unsafe { info.isMainFrame() };
                let o = unsafe { info.securityOrigin() };
                let port = u16::try_from(unsafe { o.port() }).unwrap_or(0);
                let origin = trek_passkeys::Origin::new(
                    &unsafe { o.protocol() }.to_string(),
                    &unsafe { o.host() }.to_string(),
                    port,
                )
                .serialize();
                let top = body.contains("\"top\"");
                let tab = self.ivars().tab;
                FRAMES.with(|f| {
                    let mut f = f.borrow_mut();
                    let frames = f.entry(tab).or_default();
                    if main && top {
                        frames.clear();
                    }
                    frames.retain(|x| !(x.main && main));
                    frames.push(Frame { info, origin, main });
                    if frames.len() > MAX_FRAMES {
                        frames.remove(usize::from(!frames[0].main));
                    }
                });
            }
        }
    );

    /// Give view `wv` (tab `tab`) the payment world, before it loads its first page.
    pub fn install(wv: &wry::WebView, tab: u64) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let controller = unsafe { wv.webview().configuration().userContentController() };
        let handler: Retained<Handler> = {
            let this = mtm.alloc::<Handler>().set_ivars(Ivars { tab });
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
                    false,
                    &world,
                ),
            );
        }
    }

    /// Fill `frame` of `wv`: what it filled (the script's JSON list), "" when nothing answered.
    pub(super) fn fill_frame(
        wv: &wry::WebView,
        frame: &WKFrameInfo,
        top: bool,
        refs: &str,
        values: &str,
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
        let keys = [
            NSString::from_str("top"),
            NSString::from_str("refs"),
            NSString::from_str("v"),
        ];
        let vals = [
            NSString::from_str(if top { "yes" } else { "no" }),
            NSString::from_str(refs),
            NSString::from_str(values),
        ];
        let key_refs: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
        let value_refs: Vec<&AnyObject> = vals.iter().map(|v| -> &AnyObject { v }).collect();
        let args = NSDictionary::<NSString, AnyObject>::from_slices(&key_refs, &value_refs);
        unsafe {
            let world = WKContentWorld::worldWithName(&NSString::from_str(WORLD), mtm);
            wv.webview()
                .callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                    &NSString::from_str(
                        "return globalThis.__trekPayFill ? globalThis.__trekPayFill(top === 'yes', JSON.parse(refs || 'null'), JSON.parse(v)) : '[]';",
                    ),
                    Some(&args),
                    Some(frame),
                    &world,
                    Some(&done),
                );
        }
        rx
    }
}

impl BrowserPanel {
    /// Fill an approved purchase into the front tab's checkout (see the module's notes).
    pub fn payment_fill(&mut self, fill: PaymentFill, cx: &mut Context<Self>) {
        #[cfg(not(target_os = "macos"))]
        {
            let _ = cx;
            let _ = fill.reply.try_send(Err(
                "Filling a payment in Trek's Browser is on a Mac only for now.".into(),
            ));
        }
        #[cfg(target_os = "macos")]
        self.payment_fill_mac(fill, cx);
    }

    #[cfg(target_os = "macos")]
    fn payment_fill_mac(&mut self, fill: PaymentFill, cx: &mut Context<Self>) {
        use zeroize::Zeroizing;
        let reply = fill.reply.clone();
        let refuse = |why: &str| {
            let _ = reply.try_send(Err(why.to_string()));
        };
        let tab = self.active;
        if self.tabs.iter().all(|t| t.id != tab) {
            return refuse("Open the checkout in Trek's Browser first.");
        }
        if self.password_scripted(tab) {
            return refuse(
                "An agent ran a script in this page, so Trek won't fill a card into it until it reloads. Reload the checkout (browser_reload), then ask again.",
            );
        }
        let token = fill.token.is_some();
        // The frames to fill, as WebKit named them.
        let chosen: Vec<(objc2::rc::Retained<objc2_web_kit::WKFrameInfo>, bool)> = mac::FRAMES
            .with(|f| {
                let f = f.borrow();
                let frames = f.get(&tab).map(Vec::as_slice).unwrap_or_default();
                let top = frames.iter().find(|x| x.main).map(|x| x.origin.as_str());
                let mut out: Vec<_> = frames
                    .iter()
                    .filter(|x| may_fill(&fill.origin, top, &x.origin, x.main, token))
                    .map(|x| (x.info.clone(), x.main))
                    .collect();
                out.sort_by_key(|(_, main)| !*main);
                out
            });
        let top_ok = mac::FRAMES.with(|f| {
            f.borrow()
                .get(&tab)
                .and_then(|v| v.iter().find(|x| x.main).map(|x| x.origin == fill.origin))
                .unwrap_or(false)
        });
        if !top_ok {
            return refuse(&format!(
                "The Browser's front tab isn't at {} (the merchant the user approved), so Trek won't fill a card there.",
                fill.origin
            ));
        }
        if chosen.is_empty() {
            return refuse(
                "Trek found no card fields it may fill: on the merchant's page, or in Stripe's, Shopify's or Adyen's card fields.",
            );
        }
        let values: Zeroizing<String> = Zeroizing::new(match (&fill.card, &fill.token) {
            (_, Some(t)) => serde_json::json!({ "token": t.as_str() }).to_string(),
            (Some(c), None) => serde_json::json!({
                "number": c.number.as_str(),
                "exp": c.expiry().as_str(),
                "month": format!("{:02}", c.exp_month),
                "year": c.exp_year.to_string(),
                "cvc": c.cvc.as_str(),
                "name": c.name.as_str(),
                "postal": c.postal.as_str(),
            })
            .to_string(),
            (None, None) => return refuse("This purchase has nothing to fill."),
        });
        let refs = if fill.refs.is_object() {
            fill.refs.to_string()
        } else {
            String::new()
        };
        let Some(view) = self
            .tabs
            .iter()
            .find(|t| t.id == tab)
            .map(|t| t.view.clone())
        else {
            return;
        };
        let answers: Vec<async_channel::Receiver<String>> = chosen
            .iter()
            .map(|(info, main)| mac::fill_frame(view.read(cx).raw(), info, *main, &refs, &values))
            .collect();
        drop(values);
        // What's filled is kept only to take it out of agents' answers, and the page is marked.
        let secrets: Vec<Zeroizing<String>> = match &fill.card {
            Some(c) => vec![c.number.clone(), c.cvc.clone(), c.expiry()],
            None => fill.token.iter().map(|t| (**t).clone()).collect(),
        };
        cx.spawn(async move |this, cx| {
            let mut filled: Vec<String> = vec![];
            for rx in answers {
                let said = rx.recv().await.unwrap_or_default();
                if let Ok(list) = serde_json::from_str::<Vec<String>>(&said) {
                    filled.extend(list);
                }
            }
            filled.sort();
            filled.dedup();
            let _ = this.update(cx, |p, _| p.password_payment_filled(tab, secrets));
            let _ = reply.try_send(if filled.is_empty() {
                Err("Trek found the checkout's frames but couldn't fill any field.".into())
            } else {
                Ok(format!(
                    "Filled {} on the checkout. Check the page, then place the order.",
                    filled.join(", ")
                ))
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_goes_only_to_the_merchant_and_its_processors_frames() {
        let shop = "https://shop.example";
        // The merchant's own page, and Stripe's card fields inside it.
        assert!(may_fill(shop, Some(shop), shop, true, false));
        assert!(may_fill(
            shop,
            Some(shop),
            "https://js.stripe.com",
            false,
            false
        ));
        assert!(may_fill(
            shop,
            Some(shop),
            "https://checkout.pci.shopifyinc.com",
            false,
            false
        ));
        // Another site's frame, or a frame of the merchant's own, takes nothing.
        assert!(!may_fill(
            shop,
            Some(shop),
            "https://evil.example",
            false,
            false
        ));
        assert!(!may_fill(shop, Some(shop), shop, false, false));
        // The top page moved elsewhere: nothing at all, not even Stripe's frame.
        assert!(!may_fill(
            shop,
            Some("https://evil.example"),
            "https://js.stripe.com",
            false,
            false
        ));
        assert!(!may_fill(shop, None, shop, true, false));
        // http, or a look-alike, isn't the approved origin.
        assert!(!may_fill(
            shop,
            Some(shop),
            "http://js.stripe.com",
            false,
            false
        ));
        assert!(!may_fill(
            shop,
            Some(shop),
            "https://js.stripe.com.evil.example",
            false,
            false
        ));
        // A Pay Token only into Stripe's frame, never the top page (it could fake Link's field).
        assert!(may_fill(shop, Some(shop), TOKEN_FRAME, false, true));
        assert!(!may_fill(shop, Some(shop), shop, true, true));
        assert!(!may_fill(
            shop,
            Some(shop),
            "https://checkoutshopper-live.adyen.com",
            false,
            true
        ));
    }
}
