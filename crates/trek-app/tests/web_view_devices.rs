//! A web view of Trek's own (a card, a plugin's page, the editor's preview) uses no camera and no
//! microphone, nor does a frame in one. Real WebKit views, as `wry` builds them for all three, with
//! WebKit's stand-in devices, so nothing real is ever turned on.
//!
//! The same page in a view that says yes gets both: a no is the view's, not a missing device's.

#[cfg(not(target_os = "macos"))]
fn main() {}

/// The one test, for `cargo test` and `cargo nextest` alike: nextest asks for the list first, then
/// runs a test by its name.
#[cfg(target_os = "macos")]
fn main() {
    const NAME: &str = "a_web_view_uses_no_camera_and_no_microphone";
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);
    if has("--list") {
        if !has("--ignored") {
            println!("{NAME}: test");
        }
        return;
    }
    let mut names = args.iter().filter(|a| !a.starts_with('-'));
    let named = match has("--exact") {
        true => names.any(|n| n == NAME),
        false => names.any(|n| NAME.contains(n.as_str())),
    };
    let asked = named || args.iter().all(|a| a.starts_with('-'));
    if has("--ignored") || !asked {
        return;
    }
    mac::check();
    println!("test {NAME} ... ok");
}

#[cfg(target_os = "macos")]
mod mac {
    use block2::Block;
    use objc2::rc::Retained;
    use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSWindow,
        NSWindowStyleMask,
    };
    use objc2_foundation::{NSDate, NSPoint, NSRect, NSSize};
    use objc2_web_kit::{WKFrameInfo, WKSecurityOrigin, WKUIDelegate, WKWebView};
    use std::ptr::NonNull;
    use std::time::{Duration, Instant};
    use wry::WebViewExtMacOS as _;
    use wry::raw_window_handle::{
        AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle,
    };

    /// Asks for the microphone, the camera and both, itself and from a frame in it, and says what
    /// came of it. What it's given it lets go of at once.
    const PAGE: &str = r#"<!doctype html><title>Asks</title><body><script>
const ask = async (w) => {
  const got = [];
  for (const want of [{ audio: true }, { video: true }, { audio: true, video: true }]) {
    try {
      const s = await w.navigator.mediaDevices.getUserMedia(want);
      s.getTracks().forEach((t) => t.stop());
      got.push('given');
    } catch (e) { got.push(e.name); }
  }
  return got.join(' ');
};
const frame = document.createElement('iframe');
frame.allow = 'camera; microphone';
frame.srcdoc = '<p>A frame</p>';
frame.onload = async () => {
  const page = await ask(window);
  window.ipc.postMessage(page + ' | ' + await ask(frame.contentWindow));
};
document.body.append(frame);
</script>"#;

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and there's no `Drop`.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "TrekTestSaysYes"]
        struct SaysYes;

        unsafe impl NSObjectProtocol for SaysYes {}

        unsafe impl WKUIDelegate for SaysYes {
            #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
            fn media(
                &self,
                _view: &WKWebView,
                _origin: &WKSecurityOrigin,
                _frame: &WKFrameInfo,
                _kind: isize,
                decide: &Block<dyn Fn(isize)>,
            ) {
                // WKPermissionDecisionGrant.
                decide.call((1,));
            }
        }
    );

    struct Parent(Retained<NSWindow>);

    impl HasWindowHandle for Parent {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let view = self.0.contentView().ok_or(HandleError::Unavailable)?;
            let raw = AppKitWindowHandle::new(NonNull::from(&*view).cast());
            // SAFETY: the window, which outlives the borrow, holds the view.
            Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::AppKit(raw)) })
        }
    }

    /// What the page says in a view `wry` built, with its own delegate or one that says yes.
    fn said(yes: bool, mtm: MainThreadMarker) -> String {
        // Off every screen: nothing is seen, and nobody's window loses the keys.
        let at = NSRect::new(NSPoint::new(-9000., -9000.), NSSize::new(320., 200.));
        // SAFETY: a new window on the main thread, kept until it's closed below.
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                at,
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        // SAFETY: the window is let go of by its `Retained`.
        unsafe { window.setReleasedWhenClosed(false) };
        let parent = Parent(window);
        let (tx, rx) = std::sync::mpsc::channel();
        let web = wry::WebViewBuilder::new()
            .with_incognito(true)
            .with_custom_protocol("trek-devices".into(), |_, _| {
                wry::http::Response::builder()
                    .header("Content-Type", "text/html")
                    .body(PAGE.as_bytes().into())
                    .unwrap()
            })
            .with_ipc_handler(move |said| {
                let _ = tx.send(said.into_body());
            })
            .build_as_child(&parent)
            .expect("a web view");
        let view = web.webview();
        // SAFETY: the live view and its settings, on the main thread; WebKit's SPI is checked for
        // first. Without the stand-ins nothing is asked for at all.
        unsafe {
            let settings = view.configuration().preferences();
            let stand_ins = sel!(_setMockCaptureDevicesEnabled:);
            let has: bool = msg_send![&*settings, respondsToSelector: stand_ins];
            assert!(has, "this WebKit has no stand-in devices");
            let _: () = msg_send![&*settings, _setMockCaptureDevicesEnabled: true];
            // A page nobody sees isn't given a device: this one counts as seen.
            let unseen = sel!(_setWindowOcclusionDetectionEnabled:);
            let has: bool = msg_send![&*view, respondsToSelector: unseen];
            assert!(has, "this WebKit can't count a hidden page as seen");
            let _: () = msg_send![&*view, _setWindowOcclusionDetectionEnabled: false];
        }
        let says_yes: Retained<SaysYes> = unsafe { msg_send![SaysYes::alloc(mtm), init] };
        if yes {
            // SAFETY: the view on the main thread; `says_yes` outlives it.
            unsafe { view.setUIDelegate(Some(ProtocolObject::from_ref(&*says_yes))) };
        }
        parent.0.orderBack(None);
        web.load_url("trek-devices://page/").unwrap();
        let until = Instant::now() + Duration::from_secs(60);
        let said = loop {
            if let Ok(said) = rx.try_recv() {
                break said;
            }
            assert!(Instant::now() < until, "the page never said");
            // SAFETY: the main thread's own run loop, which WebKit answers on.
            let app = NSApplication::sharedApplication(mtm);
            let soon = NSDate::dateWithTimeIntervalSinceNow(0.02);
            let event = app.nextEventMatchingMask_untilDate_inMode_dequeue(
                objc2_app_kit::NSEventMask::Any,
                Some(&soon),
                unsafe { objc2_foundation::NSDefaultRunLoopMode },
                true,
            );
            if let Some(event) = event {
                app.sendEvent(&event);
            }
        };
        drop(web);
        parent.0.close();
        said
    }

    pub fn check() {
        let mtm = MainThreadMarker::new().expect("the main thread");
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
        app.finishLaunching();
        assert_eq!(
            said(true, mtm),
            "given given given | given given given",
            "the stand-in devices work, and a view that says yes gives them"
        );
        let no = ["NotAllowedError"; 3].join(" ");
        assert_eq!(said(false, mtm), format!("{no} | {no}"));
    }
}
