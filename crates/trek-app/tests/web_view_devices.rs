//! A web view of Trek's own (a card, a plugin's page, the editor's preview) uses no camera and no
//! microphone, nor does a frame in one. Real WebKit views, as `wry` builds them for all three, with
//! WebKit's stand-in devices, so nothing real is ever turned on.
//!
//! The same page in a view that says yes gets both: a no is the view's, not a missing device's.
//!
//! In the same kind of view, what Trek does to a page for its picture (`trek_core::designs::still`)
//! and what it measures of it (`style::LEARN_JS`): only an engine can say whether those hold.

#[cfg(not(target_os = "macos"))]
fn main() {}

/// The tests, for `cargo test` and `cargo nextest` alike: nextest asks for the list first, then
/// runs a test by its name.
#[cfg(target_os = "macos")]
fn main() {
    const TESTS: [(&str, fn()); 5] = [
        (
            "a_web_view_uses_no_camera_and_no_microphone",
            mac::check as fn(),
        ),
        (
            "a_real_page_comes_to_rest_for_its_picture",
            mac::comes_to_rest,
        ),
        (
            "a_page_keeps_its_sizes_in_a_window_as_tall_as_itself",
            mac::keeps_its_sizes,
        ),
        (
            "a_page_has_no_scrollbars_in_its_picture",
            mac::has_no_scrollbars,
        ),
        ("what_a_page_lies_on_is_measured", mac::lies_on),
    ];
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);
    if has("--list") {
        if !has("--ignored") {
            for (name, _) in TESTS {
                println!("{name}: test");
            }
        }
        return;
    }
    let names: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
    for (name, test) in TESTS {
        let named = names.iter().any(|n| match has("--exact") {
            true => *n == name,
            false => name.contains(n.as_str()),
        });
        if !has("--ignored") && (named || names.is_empty()) {
            test();
            println!("test {name} ... ok");
        }
    }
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
    use trek_core::designs::still::{BARE_JS, CALM_JS, KEEP_JS, STILL_JS, UNBARE_JS};
    use trek_core::designs::style::LEARN_JS;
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

    /// A window off every screen: nothing is seen, and nobody's window loses the keys.
    fn window((w, h): (f64, f64), mtm: MainThreadMarker) -> Parent {
        let at = NSRect::new(NSPoint::new(-9000., -9000.), NSSize::new(w, h));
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
        Parent(window)
    }

    /// Whatever comes for the app in the next moment.
    fn a_moment(mtm: MainThreadMarker) {
        let app = NSApplication::sharedApplication(mtm);
        let soon = NSDate::dateWithTimeIntervalSinceNow(0.02);
        // SAFETY: the main thread's own run loop, which WebKit answers on.
        let event = app.nextEventMatchingMask_untilDate_inMode_dequeue(
            objc2_app_kit::NSEventMask::Any,
            Some(&soon),
            unsafe { objc2_foundation::NSDefaultRunLoopMode },
            true,
        );
        if let Some(event) = event {
            app.sendEvent(&event);
        }
    }

    /// Whether WebKit draws the view though nobody sees it.
    fn counts_as_seen(web: &wry::WebView) {
        let view = web.webview();
        let unseen = sel!(_setWindowOcclusionDetectionEnabled:);
        // SAFETY: the live view, on the main thread; WebKit's SPI is checked for first.
        unsafe {
            let has: bool = msg_send![&*view, respondsToSelector: unseen];
            assert!(has, "this WebKit can't count a hidden page as seen");
            let _: () = msg_send![&*view, _setWindowOcclusionDetectionEnabled: false];
        }
    }

    /// What the page says in a view `wry` built, with its own delegate or one that says yes.
    fn said(yes: bool, mtm: MainThreadMarker) -> String {
        let parent = window((320., 200.), mtm);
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
        }
        // A page nobody sees isn't given a device: this one counts as seen.
        counts_as_seen(&web);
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
            a_moment(mtm);
        };
        drop(web);
        parent.0.close();
        said
    }

    fn begin() -> MainThreadMarker {
        let mtm = MainThreadMarker::new().expect("the main thread");
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| app.finishLaunching());
        mtm
    }

    const FAR: &str = "#far{width:clamp(100px,calc((100svh - 340px)*2.1),700px);aspect-ratio:2}";

    /// A page that's there, to be asked things.
    struct Page {
        web: wry::WebView,
        parent: Parent,
        mtm: MainThreadMarker,
    }

    impl Page {
        fn open(html: &str, first: &str, mtm: MainThreadMarker) -> Page {
            let parent = window((800., 600.), mtm);
            let html = format!("<!doctype html><meta charset=utf-8>{html}").into_bytes();
            let (tx, rx) = std::sync::mpsc::channel();
            let web = wry::WebViewBuilder::new()
                .with_incognito(true)
                .with_initialization_script(first)
                .with_custom_protocol("trek-page".into(), move |_, asked| {
                    // A sheet of another server's, which no script here may read.
                    if asked.uri().path().ends_with(".css") {
                        return wry::http::Response::builder()
                            .header("Content-Type", "text/css")
                            .body(FAR.as_bytes().into())
                            .unwrap();
                    }
                    wry::http::Response::builder()
                        .header("Content-Type", "text/html")
                        // As strict as a page's own policy gets with a stylesheet of Trek's.
                        .header(
                            "Content-Security-Policy",
                            "style-src 'unsafe-inline' trek-page:; script-src 'unsafe-inline'",
                        )
                        .body(html.clone().into())
                        .unwrap()
                })
                .with_on_page_load_handler(move |event, _| {
                    if matches!(event, wry::PageLoadEvent::Finished) {
                        let _ = tx.send(());
                    }
                })
                .build_as_child(&parent)
                .expect("a web view");
            counts_as_seen(&web);
            parent.0.orderBack(None);
            web.load_url("trek-page://page/").unwrap();
            let page = Page { web, parent, mtm };
            page.until("the page never loaded", || rx.try_recv().ok());
            page
        }

        fn until<T>(&self, or: &str, mut there: impl FnMut() -> Option<T>) -> T {
            let until = Instant::now() + Duration::from_secs(60);
            loop {
                if let Some(there) = there() {
                    return there;
                }
                assert!(Instant::now() < until, "{or}");
                a_moment(self.mtm);
            }
        }

        /// In a window this large.
        fn sized(&self, wide: f64, high: f64) {
            let size = wry::dpi::LogicalSize::new(wide, high).into();
            let position = wry::dpi::LogicalPosition::new(0., 0.).into();
            self.web.set_bounds(wry::Rect { position, size }).unwrap();
            self.until("it never grew", || {
                (self.ask("innerHeight") == high).then_some(())
            });
        }

        /// What `js` comes to: JSON, where it's a string that is some.
        fn ask(&self, js: &str) -> serde_json::Value {
            let (tx, rx) = std::sync::mpsc::channel();
            let done = move |said| drop(tx.send(said));
            self.web.evaluate_script_with_callback(js, done).unwrap();
            let said = self.until("the page never answered", || rx.try_recv().ok());
            let said: serde_json::Value = serde_json::from_str(&said).unwrap_or_default();
            let inner = said.as_str().and_then(|s| serde_json::from_str(s).ok());
            inner.unwrap_or(said)
        }

        /// Looks at it as `designs::live` does, until it rests. How many looks that took, if it did.
        fn rests(&self) -> Option<usize> {
            let mut still = 0;
            for n in 1..=12 {
                let moves = self.ask(STILL_JS)["moves"].as_bool().expect("an answer");
                still = if moves { 0 } else { still + 1 };
                self.until("no frame was drawn", || {
                    (self.ask("globalThis.__trekDrawn") == 1).then_some(())
                });
                if still == 2 {
                    return Some(n);
                }
            }
            None
        }
    }

    impl Drop for Page {
        fn drop(&mut self) {
            self.parent.0.close();
        }
    }

    pub fn comes_to_rest() {
        let mtm = begin();
        // What arrives only once it's been reached, then one after the other; a slide fading over
        // another; and what never ends.
        let page = Page::open(
            "<style>.in{opacity:1!important}#rise{opacity:0;transition:opacity 20s}\
             @keyframes turn{to{transform:rotate(1turn)}}#turn{animation:turn 1s linear infinite}\
             @media (prefers-reduced-motion:no-preference){#wild{margin-left:7px}}</style>\
             <i id=wild>a</i><p id=rise>Rises</p><p id=late style='opacity:0'>Late</p><p id=turn>Turns</p>\
             <script>new IntersectionObserver((es, io) => { if (!es[0].isIntersecting) return; io.disconnect();\
               rise.classList.add('in');\
               late.animate([{ opacity: 0, filter: 'blur(8px)' }, { opacity: 1, filter: 'blur(0)' }],\
                 { duration: 9000, delay: 4000, fill: 'both' }); }).observe(rise);</script>",
            "",
            mtm,
        );
        assert!(page.rests().is_some(), "though something on it never ends");
        let look = "JSON.stringify([rise, late].map((e) => getComputedStyle(e).opacity))";
        assert_eq!(page.ask(look), serde_json::json!(["1", "1"]));
        let wild = "getComputedStyle(wild).marginLeft";
        assert_eq!(page.ask(wild), "0px", "its own rules for less motion");
        // A script that moves it for ever is no reason to wait for ever.
        let page = Page::open(
            "<p id=a style='left:0'>a</p><script>let n = 0; const go = () => {\
             a.style.left = ++n + 'px'; requestAnimationFrame(go); }; go();</script>",
            "",
            mtm,
        );
        assert_eq!(page.rests(), None);
        // And its scripts hear that less motion is wanted, however they ask.
        let asks = "<script>const m = (q) => matchMedia(q).matches; said = JSON.stringify([\
             m('(prefers-reduced-motion: reduce)'), m('(prefers-reduced-motion)'),\
             m('(prefers-reduced-motion: no-preference)'), m('(min-width: 10px)')]);</script>";
        let page = Page::open(asks, CALM_JS, mtm);
        assert_eq!(
            page.ask("said"),
            serde_json::json!([true, true, false, true])
        );
    }

    pub fn keeps_its_sizes() {
        let mtm = begin();
        // Every way a size goes by the window's height; the last three stay what they are.
        let page = Page::open(
            "<link rel=stylesheet href='trek-page://elsewhere/far.css'>\
             <style>:root{--tall:100vh;--part:calc(var(--tall)/4)}body{margin:0}\
             #demo{width:clamp(min(100%,200px),calc((100svh - 340px)*2.1),min(100%,700px));aspect-ratio:16/9}\
             #demo>i{display:block;width:100%;height:100%}\
             #most{max-width:50dvh}#ratio{height:20lvh;aspect-ratio:3}#own{width:var(--part);height:9px}\
             #short{--by:2;padding:calc(1vh*var(--by)) 0}#type{font-size:5vmax}#turn{transform:translateX(10vb)}\
             @media (min-height:900px){#asks{width:33px}}@media (orientation:portrait){#asks{height:77px}}\
             @supports (height:1svh){@media (max-height:700px) and (min-width:10px){#asks{height:22px}}}\
             #name::before{content:'100vh'}#says{width:300px;height:10px}#wide{width:50vw;height:5px}</style>\
             <div id=demo><i></i></div><div id=most><p>Most</p></div><div id=ratio></div><div id=own></div>\
             <div id=short>Short</div><p id=type>Type</p><div id=turn>Turned</div><div id=asks></div>\
             <div id=inline style='width:30vh;height:8px'></div><div id=far><b></b></div>\
             <p id=name></p><div id=says></div><div id=wide></div><div style='height:2000px'></div>\
             <p id=shade></p><script>shade.attachShadow({mode:'open'}).innerHTML=\
               '<style>u{display:block;width:40vh;height:4px}</style><u></u>';</script>",
            "",
            mtm,
        );
        page.sized(800., 600.);
        page.ask(BARE_JS);
        let look = "JSON.stringify([...['demo','most','ratio','own','short','type','turn','asks','inline',\
               'far','name','says','wide'].map((i) => document.getElementById(i)), shade.shadowRoot.querySelector('u')]\
             .map((e) => { const s = getComputedStyle(e), r = e.getBoundingClientRect(); return [e.id, Math.round(r.width),\
               Math.round(r.height), Math.round(r.x), s.fontSize, getComputedStyle(e, '::before').content]; }))";
        let usual = page.ask(look);
        assert_eq!(usual[0][1], 546, "(600 - 340) * 2.1: {usual}");
        assert_eq!(usual[9][1], 546, "the far sheet is there: {usual}");
        page.ask(KEEP_JS);
        assert_eq!(page.ask(look), usual, "nothing has changed yet");
        page.sized(800., 3000.);
        assert!(page.rests().is_some());
        assert_eq!(page.ask(look), usual, "in a window five times as tall");
        // And where a scrollbar took room beside it, which the tall window has none of: what's as
        // wide as the page keeps its shape.
        let page = Page::open(
            "<style>::-webkit-scrollbar{width:15px;background:red}body{margin:0}\
             #shot{width:100%;aspect-ratio:2}</style><div id=shot></div><div style='height:2000px'></div>",
            "",
            mtm,
        );
        page.sized(800., 600.);
        let shot = "JSON.stringify([shot.offsetWidth, shot.offsetHeight])";
        assert_eq!(page.ask(shot)[0], 785, "there was one");
        page.ask(BARE_JS);
        page.ask(KEEP_JS);
        page.sized(800., 3000.);
        assert!(page.rests().is_some());
        assert_eq!(page.ask(shot), serde_json::json!([800, 400]));
    }

    pub fn has_no_scrollbars() {
        let mtm = begin();
        // The page's own, which take room whatever this Mac shows elsewhere, as Windows' do.
        let page = Page::open(
            "<style>::-webkit-scrollbar{width:15px;height:15px;background:red}</style>\
             <body style='margin:0;width:3000px;height:5000px'>Long and wide",
            "",
            mtm,
        );
        let bars = "JSON.stringify([innerWidth - document.documentElement.clientWidth, \
             innerHeight - document.documentElement.clientHeight])";
        let before = page.ask(bars);
        page.ask("scrollTo(0, 40)");
        assert_eq!(page.ask(BARE_JS)["y"], 40);
        assert_eq!(page.ask(bars), serde_json::json!([0, 0]));
        // Asked twice, they're back all the same.
        page.ask(BARE_JS);
        page.ask(UNBARE_JS);
        assert_eq!(page.ask(bars), before);
        assert_ne!(before, serde_json::json!([0, 0]), "there were some");
        assert_eq!(page.ask("document.adoptedStyleSheets.length"), 0);
    }

    /// What `learn.js` goes by when it looks for what a page lies on: the window, the page, and each
    /// element on the way down, how large it is, where, and its colour.
    const WALK_JS: &str = "(() => { const d = document.documentElement, r = (n) => Math.round(n * 100) / 100; \
        const of = (e) => { const at = e.getBoundingClientRect(); \
          return `${e.localName} ${r(at.width)}x${r(at.height)} at ${r(at.left)},${r(at.top)} ${getComputedStyle(e).backgroundColor}`; }; \
        const walk = [of(d)]; for (let e = document.body; e && walk.length < 8; \
          e = [...e.children].sort((a, b) => b.offsetHeight - a.offsetHeight)[0]) walk.push(of(e)); \
        return JSON.stringify({ inner: [innerWidth, innerHeight], client: [d.clientWidth, d.clientHeight], \
          page: [d.scrollWidth, d.scrollHeight], sharp: devicePixelRatio, engine: navigator.userAgent, walk }); })()";

    pub fn lies_on() {
        let mtm = begin();
        // And why, for one that fails where nobody can look.
        let ground = |html: &str| {
            let page = Page::open(html, "", mtm);
            let said = page.ask(LEARN_JS)["ground"].clone();
            let is = said[0]["is"].as_str().unwrap().to_string();
            let why = format!("{html}\nmeasured {said}\nof {:#}", page.ask(WALK_JS));
            (is, why)
        };
        let lies = |html: &str, on: &str| {
            let (is, why) = ground(html);
            assert_eq!(is, on, "{why}");
        };
        let words = "<p>Words on it</p>";
        lies(
            &format!("<body style='background:#0a101c'>{words}"),
            "#0A101C",
        );
        lies(
            &format!("<style>html{{background:#123456}}</style><body>{words}"),
            "#123456",
        );
        // A gradient in place of a colour: what it has most of.
        lies(
            &format!(
                "<body style='background:linear-gradient(#0a101c 14px,#172033 60px,#0a101c 90px)'>{words}"
            ),
            "#0A101C",
        );
        // All of it stands in one that has the colour.
        lies(
            &format!(
                "<body style='margin:0'><div><main style='background:#101820;min-height:100vh'>{words}"
            ),
            "#101820",
        );
        // Some engines let the last margin out through a `min-height`, others don't: here it's out in
        // all of them, and in this low window it's much of the page.
        lies(
            &format!(
                "<body style='margin:0'><main style='background:#101820;min-height:100vh;margin-bottom:16px'>{words}"
            ),
            "#101820",
        );
        // A first section as tall as the window is no ground of what's under it.
        lies(
            &format!(
                "<body style='margin:0'><header style='background:#101820;height:100vh'>{words}</header><div style='height:900px'>{words}</div>"
            ),
            "#FFFFFF",
        );
        // So too where a scrollbar takes room beside it, as Windows' do. The page's own bar does
        // whatever this Mac shows elsewhere.
        let bar = "<style>::-webkit-scrollbar{width:15px;background:red}</style>";
        lies(
            &format!(
                "{bar}<body style='margin:0'><main style='background:#101820;min-height:100vh'>{words}"
            ),
            "#101820",
        );
        // A light glow over nothing is no ground, and neither is a card.
        let card = "<div style='background:#aa0000;width:200px;height:90px'>Card</div>";
        lies(&format!("<body>{words}{card}"), "#FFFFFF");
        // Dark by its colour scheme alone: whatever dark is here, it isn't white.
        let (dark, why) = ground(&format!(
            "<style>:root{{color-scheme:dark}}</style><body>{words}"
        ));
        let light = i64::from_str_radix(&dark[1..3], 16).unwrap();
        assert!(light < 0x40, "{dark}: {why}");
    }

    pub fn check() {
        let mtm = begin();
        assert_eq!(
            said(true, mtm),
            "given given given | given given given",
            "the stand-in devices work, and a view that says yes gives them"
        );
        let no = ["NotAllowedError"; 3].join(" ");
        assert_eq!(said(false, mtm), format!("{no} | {no}"));
    }
}
