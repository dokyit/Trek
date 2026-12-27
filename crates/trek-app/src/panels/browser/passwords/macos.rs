//! Saved passwords in the Browser, the Mac's part: how `passwords.js` gets into a page, how what it
//! says comes out, and how Trek runs a line in it. WebKit's content worlds and script messages.
//! What is kept, offered and asked is `passwords.rs`'s, the same wherever a page can be reached.

use super::super::{Msg, frames};
use super::{HANDLER, WORLD, frame_key};
use async_channel::{Receiver, Sender};
use block2::{Block, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSDictionary, NSError, NSString};
use objc2_web_kit::{
    WKContentWorld, WKFrameInfo, WKScriptMessage, WKScriptMessageHandlerWithReply,
    WKUserContentController, WKUserScript, WKUserScriptInjectionTime,
};
use wry::WebViewExtMacOS as _;
use zeroize::Zeroizing;

/// A frame of a page, to fill in: WebKit's own name for it.
pub type Frame = Retained<WKFrameInfo>;

pub struct Ivars {
    tab: u64,
    tx: Sender<Msg>,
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
            let body = Zeroizing::new(
                unsafe { message.body() }
                    .downcast::<NSString>()
                    .map(|s| s.to_string())
                    .unwrap_or_default(),
            );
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
            // A frame names its document by a key of its own making (`passwords.js`), kept with
            // WebKit's frame for a fill into that document. Only Trek's script posts here (the
            // handler is in Trek's world alone), but the key goes into what Trek runs: it is
            // that script's shape, or the message is dropped.
            let key = match unsafe { frame.isMainFrame() } {
                true => None,
                false => {
                    let Some(key) = frame_key(&body) else {
                        return;
                    };
                    stash_frame(v.tab, &key, frame);
                    Some(key)
                }
            };
            let _ = v.tx.try_send(Msg::Password {
                tab: v.tab,
                origin: origin.serialize(),
                frame: key,
                body,
            });
        }
    }
);

type Stashed = ((u64, String), Frame);

thread_local! {
    /// WebKit's frame for each frame document that last spoke, by tab and the document's key,
    /// until the panel takes it with the message (`take_frame`), the oldest first.
    static FRAMES: std::cell::RefCell<std::collections::VecDeque<Stashed>> =
        std::cell::RefCell::default();
}

/// The most frames waiting to be taken: the panel takes each as its message arrives, so only a
/// burst fills it, and then the oldest goes.
const STASHED: usize = 256;

fn stash_frame(tab: u64, key: &str, info: Frame) {
    FRAMES.with(|f| {
        let mut f = f.borrow_mut();
        f.retain(|((t, k), _)| !(*t == tab && k == key));
        if f.len() >= STASHED {
            f.pop_front();
        }
        f.push_back(((tab, key.to_string()), info));
    });
}

pub fn take_frame(tab: u64, key: &str) -> Option<Frame> {
    FRAMES.with(|f| {
        let mut f = f.borrow_mut();
        let at = f.iter().position(|((t, k), _)| *t == tab && k == key)?;
        f.remove(at).map(|(_, info)| info)
    })
}

/// Run `sources` in every document of view `wv` (tab `tab`) and of its frames, in Trek's world, and
/// hand what they say to the panel.
pub fn install(wv: &wry::WebView, tab: u64, sources: [&str; 2], tx: Sender<Msg>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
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
        // In every frame: a sign-in box is often a frame from another site (Apple's, inside App
        // Store Connect). A frame's sign-in is saved and filled for the frame's own origin, as
        // WebKit gives it with each message, and an agent's fill goes into that frame too
        // (`in_agents_frame`).
        for source in sources {
            controller.addUserScript(
                &WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                    WKUserScript::alloc(mtm),
                    &NSString::from_str(source),
                    WKUserScriptInjectionTime::AtDocumentStart,
                    false,
                    &world,
                ),
            );
        }
    }
}

/// Run `script` (with `args` as its named arguments) in Trek's passwords world, in `frame` (none:
/// the top frame); its answer as text ("" when there was none, or the frame has gone).
pub fn in_world(
    wv: &wry::WebView,
    frame: Option<&Frame>,
    script: &str,
    args: &[(&str, &str)],
) -> Receiver<String> {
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
                frame.map(|f| &**f),
                &world,
                Some(&done),
            );
    }
    rx
}

/// `in_world`, in the frame from another site an agent is filling a field of.
pub fn in_agents_frame(
    wv: &wry::WebView,
    frame: &frames::Frame,
    script: &str,
    args: &[(&str, &str)],
) -> Receiver<String> {
    let Some(mtm) = MainThreadMarker::new() else {
        let (tx, rx) = async_channel::bounded(1);
        let _ = tx.try_send(String::new());
        return rx;
    };
    // SAFETY: on the main thread, which `mtm` says this is.
    let world = unsafe { WKContentWorld::worldWithName(&NSString::from_str(WORLD), mtm) };
    frames::in_passwords_world(wv, frame, &world, script, args)
}
