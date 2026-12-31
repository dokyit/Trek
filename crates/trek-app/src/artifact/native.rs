//! The web view an artifact runs in: WKWebView on macOS, WebView2 on Windows, through wry.
//!
//! It sits in a container of its own laid over the window (an `NSView` that clips its subviews; a
//! child window on Windows, whose children Windows clips to it): the container's frame is the part
//! of the card a reader can see (`Placement::clip`) and the web view keeps the card's whole frame
//! inside it, offset, so scrolling moves the page under the transcript's edges without reflowing it.
//!
//! The sandbox: the document is served under a scheme and origin of its own with Trek's CSP
//! (`trek_core::artifact::net`: loads from the open sources and the hosts the user allowed, no
//! others), the frame may not navigate away, new windows and downloads are refused, website data
//! isn't kept (each view a non-persistent store on macOS, InPrivate on Windows), WebRTC is off
//! where the engine has a switch for it, and there's no devtools outside debug builds. The page's
//! one channel to Trek is the bootstrap's messages.
//!
//! A link or window the page asks for is reported with its address (`Event::Wants`) and never
//! followed here. Whether the user clicked for it is for the app to see, not for the page to say:
//!
//! - macOS: every mouse button AppKit hands the app is noted before it's dispatched (a
//!   local event monitor: `platform::Clip::clicked` says when one last went to this view). A
//!   page's script can't make one. Keys don't count: the page's own script could spend a "click"
//!   on an address the key had nothing to do with.
//! - Linux: GTK's own button signals on the web view's widget, likewise.
//! - Windows: the page's view takes its input in WebView2's own processes, where the app sees
//!   none of it. WebView2 says of each new window and each navigation whether a user gesture
//!   started it (`IsUserInitiated`): that is what's reported (`Event::Wants`'s `engine`).

use super::surface::{Placement, Shot, Surface};
use gpui_kit::*;
use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;
use trek_i18n::{Said, said};

/// What a view reports, bridged to the card's task.
pub enum Event {
    /// A message from the page (unchecked: `trek_core::artifact::parse_message` checks it).
    Message(String),
    /// The document finished loading.
    Loaded,
    /// The page asked to go somewhere else: a link the user clicked, a new window (a link with
    /// `target=_blank`, `window.open`), or a script sending the frame away. It went nowhere;
    /// `url` is where. `engine`: what the engine itself says about a user gesture having started
    /// it (Windows); `None` where the app watches the clicks itself (`Surface::clicked`).
    Wants { url: String, engine: Option<bool> },
    /// The process the page runs in ended (it crashed, or ran out of memory): nothing is drawn
    /// until it's loaded again.
    Ended,
    /// Esc was pressed in a frame's page (Windows, Linux): it's Trek's, and the page never saw it.
    /// On a Mac the key itself goes to Trek (`give_escape_back`).
    Escape,
}

/// What a view is made with.
pub struct Spec {
    /// Its document's origin (`trek_core::artifact::origin`).
    pub origin: String,
    /// The document as served; replaced in place (a theme switch), it's what a reload gets.
    pub document: Rc<RefCell<String>>,
    /// The policy it's served under; replaced in place when the user allows it a host (a reload
    /// then gets the new one).
    pub csp: Rc<RefCell<String>>,
    /// The `Connection-Allowlist` header it's served with (`net::connection_allowlist`), kept in
    /// step with the policy; empty for none.
    pub connections: Rc<RefCell<String>>,
    /// A video file a note plays: served, in pieces as the player asks, at `MEDIA_PATH`.
    pub media: Option<std::path::PathBuf>,
    /// The bootstrap script, with the view's secret.
    pub bootstrap: String,
    /// The card's colour: what shows where the page draws nothing (Windows; macOS is see-through).
    pub background: (u8, u8, u8),
    pub events: async_channel::Sender<Event>,
}

/// Serve the document at `/` and nothing anywhere else, with the CSP and the list of what it
/// may connect to (`connections`, if any), never cached.
fn respond(
    document: &str,
    csp: &str,
    connections: &str,
    media: Option<&std::path::Path>,
    path: &str,
    range: Option<&str>,
) -> wry::http::Response<Cow<'static, [u8]>> {
    let base = wry::http::Response::builder()
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff");
    if path == "/" || path.is_empty() {
        let base = if connections.is_empty() {
            base
        } else {
            base.header("Connection-Allowlist", connections)
        };
        base.header("Content-Type", "text/html; charset=utf-8")
            .header("Content-Security-Policy", csp)
            .header("Referrer-Policy", "no-referrer")
            .body(Cow::Owned(document.as_bytes().to_vec()))
            .unwrap_or_default()
    } else if let (Some(file), true) = (media, path == trek_core::artifact::MEDIA_PATH) {
        crate::ide::preview::serve(file, range).map(Cow::Owned)
    } else if let Some((kind, bytes)) = path
        .strip_prefix(trek_core::artifact::KATEX_PATH)
        .and_then(trek_assets::assets::katex_file)
    {
        // The KaTeX a study card draws its formulas with: bundled, nothing fetched.
        base.header("Content-Type", kind)
            .body(bytes)
            .unwrap_or_default()
    } else {
        base.status(404)
            .body(Cow::Borrowed(&[][..]))
            .unwrap_or_default()
    }
}

/// A native artifact view and its container.
pub struct NativeSurface {
    // Declared (and so dropped) before the container it sits in.
    web: wry::WebView,
    clip: platform::Clip,
    shown: Option<Placement>,
    /// Where the page's document is served from (`origin`): `run_again` goes there.
    home: String,
    /// What hears the page's process end: the view holds it weakly.
    #[cfg(target_os = "macos")]
    _ending: Option<objc2::rc::Retained<platform::Ending>>,
    /// Linux: the zoom that was asked for, and how much larger the window's scale is than GTK's,
    /// which is a whole number: a page in a window at 125 % is zoomed by that much more.
    #[cfg(target_os = "linux")]
    zoomed: std::cell::Cell<(f32, f32)>,
    /// Linux: when GTK last handed the view a button or a key.
    #[cfg(target_os = "linux")]
    clicked: Rc<std::cell::Cell<Option<std::time::Instant>>>,
}

impl NativeSurface {
    /// A view for `spec` over the window whose handle is `handle`, hidden until placed. Never
    /// from inside an update (see `ArtifactState::make`).
    pub fn new(spec: Spec, handle: raw_window_handle::RawWindowHandle) -> Result<Self, Said> {
        let clip = platform::Clip::new(handle).ok_or_else(|| said!("artifact-no-container"))?;
        let parent = clip.handle();
        let Spec {
            origin,
            document,
            csp,
            connections,
            media,
            bootstrap,
            background,
            events,
        } = spec;
        #[cfg(windows)]
        let watched = (origin.clone(), events.clone());
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        let ended = events.clone();
        let (t1, t2, t3, t4) = (events.clone(), events.clone(), events.clone(), events);
        let nav_origin = origin.clone();
        let home = format!("{origin}/");
        // A profile of the artifacts' own, beside the Browser panel's and not in it: a page an
        // agent wrote shares no cookies, logins or storage with the user's own browsing.
        #[cfg(windows)]
        let mut context = wry::WebContext::new(Some(
            crate::panels::browser::webview_data_dir().with_file_name("WebView2-pages"),
        ));
        // It mustn't take the keys from Trek: a click on it does.
        #[cfg(windows)]
        let builder = wry::WebViewBuilder::new_with_web_context(&mut context)
            .with_focused(false)
            .with_background_color((background.0, background.1, background.2, 255))
            // A link that leads out is asked for as a new window, which is refused and opens in
            // the user's browser by the same rule. Begun in the page and refused, WebView2 would
            // put an error page of its own in the page's place.
            .with_initialization_script(
                "addEventListener('click', e => { \
                   const a = e.target.closest?.('a[href], area[href]'); \
                   if (/^(https?|mailto):$/.test(a?.protocol) && a.origin !== location.origin) \
                     a.target = '_blank'; \
                 }, true);",
            );
        #[cfg(target_os = "macos")]
        let builder = {
            let _ = background;
            wry::WebViewBuilder::new().with_transparent(true)
        };
        // Linux: an X11 window inside GPUI's shows nothing of GPUI's through it, so the page
        // stands on the card's colour, as on Windows.
        #[cfg(not(any(target_os = "macos", windows)))]
        let builder = wry::WebViewBuilder::new()
            .with_focused(false)
            .with_background_color((background.0, background.1, background.2, 255));
        let web = builder
            .with_url(&home)
            .with_visible(true)
            .with_devtools(cfg!(debug_assertions))
            .with_incognito(true)
            .with_accept_first_mouse(true)
            .with_back_forward_navigation_gestures(false)
            .with_autoplay(false)
            .with_hotkeys_zoom(false)
            .with_initialization_script_for_main_only(bootstrap, true)
            .with_custom_protocol(trek_core::artifact::SCHEME.into(), move |_, request| {
                respond(
                    &document.borrow(),
                    &csp.borrow(),
                    &connections.borrow(),
                    media.as_deref(),
                    request.uri().path(),
                    request.headers().get("range").and_then(|r| r.to_str().ok()),
                )
            })
            .with_ipc_handler(move |request| {
                let _ = t1.try_send(Event::Message(request.into_body()));
            })
            .with_navigation_handler(move |url| {
                let ok = trek_core::artifact::navigation_allowed(&url, &nav_origin);
                if !ok {
                    tracing::debug!("artifact: navigation refused");
                    // On Windows the engine reports it, with what it knows of a gesture
                    // (`platform::watch`).
                    if !cfg!(windows) {
                        let _ = t4.try_send(Event::Wants { url, engine: None });
                    }
                }
                ok
            })
            .with_new_window_req_handler(move |url, _| {
                if !cfg!(windows) {
                    let _ = t2.try_send(Event::Wants { url, engine: None });
                }
                wry::NewWindowResponse::Deny
            })
            .with_download_started_handler(|_, _| false)
            .with_on_page_load_handler(move |event, _| {
                if matches!(event, wry::PageLoadEvent::Finished) {
                    let _ = t3.try_send(Event::Loaded);
                }
            })
            .build_as_child(&parent)
            .map_err(|e| e.to_string())?;
        // Before the page's first script: its own load is still on its way.
        platform::harden(&web);
        #[cfg(feature = "shots")]
        crate::panels::browser::stand_in_devices(&web);
        #[cfg(windows)]
        platform::watch(&web, watched.0, watched.1);
        #[cfg(target_os = "macos")]
        let _ending = platform::watch_end(&web, ended);
        #[cfg(target_os = "linux")]
        platform::watch_end(&web, ended);
        #[cfg(target_os = "linux")]
        let clicked = platform::watch_clicks(&web);
        Ok(Self {
            web,
            clip,
            shown: None,
            home,
            #[cfg(target_os = "macos")]
            _ending,
            #[cfg(target_os = "linux")]
            zoomed: std::cell::Cell::new((1., 1.)),
            #[cfg(target_os = "linux")]
            clicked,
        })
    }
}

/// `width` by `height` points, from the corner of what holds it.
fn rect(width: f32, height: f32) -> wry::Rect {
    wry::Rect {
        position: wry::dpi::LogicalPosition::new(0., 0.).into(),
        size: wry::dpi::LogicalSize::new(width as f64, height as f64).into(),
    }
}

/// What a frame's page is run with (`crate::designs`): an artifact's sandbox, held closer.
pub struct PageSpec {
    /// Made up for this one run (`trek_core::artifact::origin`): what a page stores under it is
    /// nobody's afterwards, and no two frames share one.
    pub origin: String,
    /// The page and its files, read already: the view is served from here and never from the disk.
    pub files: Rc<trek_core::designs::page::Files>,
    /// The hosts the user allowed it.
    pub hosts: Vec<String>,
    /// How large it's laid out, in points: its scripts ask as they begin.
    pub size: (f32, f32),
    /// The capture build's control run: no policy and nothing switched off, so a way out that
    /// is stopped is seen to be one that works.
    #[cfg(feature = "shots")]
    pub loose: bool,
    pub events: async_channel::Sender<Event>,
}

impl NativeSurface {
    /// What finds this page's process, to weigh it.
    pub fn scales(&self) -> super::weight::Scales {
        super::weight::Scales::of(&self.web)
    }

    /// A view for a frame's page. It has no channel to Trek at all: no message handler is made,
    /// so nothing the page says is heard. What Trek wants to know of it, it asks in a script
    /// world of its own (`ask`).
    pub fn page(
        spec: PageSpec,
        handle: raw_window_handle::RawWindowHandle,
    ) -> Result<Self, String> {
        use trek_core::designs::page;
        #[cfg(target_os = "linux")]
        platform::sandbox_starts()?;
        let clip = platform::Clip::new(handle)
            .ok_or_else(|| said!("artifact-no-container").to_string())?;
        let parent = clip.handle();
        let PageSpec {
            origin,
            files,
            hosts,
            size: (width, height),
            events,
            ..
        } = spec;
        #[cfg(feature = "shots")]
        let loose = spec.loose;
        #[cfg(not(feature = "shots"))]
        let loose = false;
        let (policy, connections) = (page::policy(&hosts), page::connections(&hosts));
        // WebView2 has no event to refuse printing with: a sandboxed page has no dialogs at all,
        // whichever way it asks for one.
        #[cfg(windows)]
        let policy = format!("{policy}; sandbox allow-scripts allow-same-origin");
        let home = format!("{origin}/");
        let (nav_origin, theirs) = (origin, files.clone());
        let ended = events.clone();
        // Its files are handed over on Trek's own thread: a page that asks for them without end
        // is stopped, and gets nothing more until it is.
        let stopped = events.clone();
        #[cfg(any(windows, target_os = "linux"))]
        let escaped = events.clone();
        let left = std::cell::Cell::new((page::ASKS, page::SERVED));
        // With no host allowed the engine itself has no way to the network, whatever a policy
        // leaves open.
        #[cfg(any(windows, target_os = "linux"))]
        let shut = hosts.is_empty() && !loose;
        // WebView2 takes its arguments once for each data folder: those that are shut have one that
        // nothing else uses. Asked for a folder that runs with other arguments, it never answers.
        #[cfg(windows)]
        let mut context = wry::WebContext::new(Some(
            crate::panels::browser::webview_data_dir().with_file_name(match shut {
                true => "WebView2-frames",
                false => "WebView2-pages-open",
            }),
        ));
        #[cfg(windows)]
        let builder = {
            use wry::WebViewBuilderExtWindows as _;
            // It goes to its address once what it may do is settled (`harden_page`). Printing
            // would put up a dialog of the system's own, over whatever is in front.
            let builder = wry::WebViewBuilder::new_with_web_context(&mut context)
                .with_url("about:blank")
                // Over the page, as on a Mac: beside it, it would be laid out narrower than in its
                // picture.
                .with_scroll_bar_style(wry::ScrollBarStyle::FluentOverlay)
                .with_initialization_script("window.print = () => {};")
                // Nor is a link that leads out begun: refused, WebView2 would put an error page
                // of its own in the design's place.
                .with_initialization_script(
                    "addEventListener('click', e => { \
                       const a = e.target.closest?.('a[href]'); \
                       if (a?.origin && a.origin !== location.origin) e.preventDefault(); \
                     }, true);",
                );
            match shut {
                true => builder.with_additional_browser_args(platform::SHUT),
                false => builder,
            }
        };
        #[cfg(target_os = "linux")]
        let builder = {
            use wry::WebViewBuilderExtUnix as _;
            let builder = wry::WebViewBuilder::new()
                .with_url(&home)
                .with_sandbox(true);
            match shut {
                // Nothing listens there.
                true => builder.with_proxy_config(wry::ProxyConfig::Http(wry::ProxyEndpoint {
                    host: "127.0.0.1".into(),
                    port: "9".into(),
                })),
                false => builder,
            }
        };
        #[cfg(not(any(windows, target_os = "linux")))]
        let builder = wry::WebViewBuilder::new().with_url(&home);
        let web = builder
            // Else it begins at a size of wry's own, and hears of this one a moment later.
            .with_bounds(rect(width, height))
            .with_visible(true)
            .with_focused(false)
            .with_background_color((255, 255, 255, 255))
            .with_devtools(cfg!(debug_assertions))
            .with_incognito(true)
            .with_accept_first_mouse(true)
            .with_back_forward_navigation_gestures(false)
            .with_autoplay(false)
            .with_hotkeys_zoom(false)
            // Its picture is made while nobody looks at it.
            .with_background_throttling(wry::BackgroundThrottlingPolicy::Disabled)
            .with_custom_protocol(trek_core::artifact::SCHEME.into(), move |_, request| {
                let base = wry::http::Response::builder()
                    .header("Cache-Control", "no-store")
                    .header("X-Content-Type-Options", "nosniff")
                    .header("Referrer-Policy", "no-referrer")
                    .header("Permissions-Policy", page::PERMISSIONS);
                let base = match loose {
                    true => base,
                    false => base
                        .header("Content-Security-Policy", &policy)
                        .header("Connection-Allowlist", &connections),
                };
                let found = files.at(request.uri().path());
                let (asks, bytes) = left.get();
                let weighs = found.map_or(0, |(_, bytes)| bytes.len() as u64);
                let next = asks.checked_sub(1).zip(bytes.checked_sub(weighs));
                if next.is_none() && asks > 0 {
                    let _ = stopped.try_send(Event::Ended);
                }
                left.set(next.unwrap_or((0, 0)));
                match found.filter(|_| next.is_some()) {
                    Some((kind, bytes)) => base
                        .header("Content-Type", kind)
                        .body(Cow::Owned(bytes.to_vec())),
                    None => base.status(404).body(Cow::Borrowed(&[][..])),
                }
                .unwrap_or_default()
            })
            .with_navigation_handler(move |url| loose || theirs.goes(&url, &nav_origin))
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_download_started_handler(|_, _| false)
            .with_on_page_load_handler(move |event, url| {
                if matches!(event, wry::PageLoadEvent::Finished) && url != "about:blank" {
                    let _ = events.try_send(Event::Loaded);
                }
            })
            .build_as_child(&parent)
            .map_err(|e| e.to_string())?;
        if !loose {
            platform::harden_page(&web)?;
        }
        #[cfg(windows)]
        web.load_url(&home).map_err(|e| e.to_string())?;
        #[cfg(target_os = "macos")]
        let _ending = platform::watch_end(&web, ended);
        #[cfg(any(windows, target_os = "linux"))]
        {
            platform::watch_end(&web, ended);
            platform::watch_escape(&web, escaped);
        }
        #[cfg(target_os = "macos")]
        clip.give_escape_back();
        Ok(Self {
            web,
            clip,
            shown: None,
            home,
            #[cfg(target_os = "macos")]
            _ending,
            #[cfg(target_os = "linux")]
            zoomed: std::cell::Cell::new((1., 1.)),
            #[cfg(target_os = "linux")]
            clicked: Rc::new(std::cell::Cell::new(None)),
        })
    }

    /// Lay the page out `width` by `height` points large, out of the window: it's drawn, and
    /// nobody sees or touches it.
    pub fn aside(&mut self, width: f32, height: f32) {
        let body = Bounds {
            origin: point(px(-20_000.), px(0.)),
            size: size(px(width), px(height)),
        };
        self.clip.place(
            &Placement {
                body,
                clip: body,
                round_bottom: false,
            },
            1.,
        );
        self.shown = None;
        #[cfg(all(windows, feature = "shots"))]
        if platform::aside_at_test_scale(&self.web, width, height) {
            return;
        }
        let _ = self.web.set_bounds(rect(width, height));
    }

    /// Everything of the page this much larger or smaller, as the engine's own zoom does it.
    pub fn zoom(&self, k: f32) {
        #[cfg(target_os = "linux")]
        let k = {
            let (_, more) = self.zoomed.get();
            self.zoomed.set((k, more));
            k * more
        };
        let _ = self.web.zoom(k as f64);
    }

    /// Run `js` in Trek's own script world of the page, where nothing of the page's stands in
    /// for what it calls, and hear its answer, a string.
    pub fn ask(&self, js: &str) -> async_channel::Receiver<String> {
        let (tx, rx) = async_channel::bounded(1);
        let done = Box::new(move |answer| {
            let _ = tx.try_send(answer);
        });
        if let Err(why) = crate::panels::browser::ask_page(&self.web, js, done) {
            tracing::warn!("frame page: {why}");
        }
        rx
    }

    /// The page's whole view as a picture, at the display's sharpness.
    pub fn picture(&self) -> Option<async_channel::Receiver<Result<image::RgbaImage, String>>> {
        platform::picture(&self.web)
    }

    /// The page has its keys itself: tests of what comes back from it.
    #[cfg(feature = "shots")]
    pub fn web(&self) -> &wry::WebView {
        &self.web
    }
}

/// A real page of somebody's site, looked at once for a design that starts from it
/// (`crate::designs::real`). It's opened as a stranger would: nobody is signed in, and nothing of
/// it stays.
pub struct SiteSpec {
    pub address: String,
    pub size: (f32, f32),
    pub events: async_channel::Sender<Event>,
}

impl NativeSurface {
    /// A view for a real page, out of sight. It may load what it loads anywhere; what it could
    /// ask of the person or the machine is refused as a frame's page is (`harden_page`), it opens
    /// no windows and leaves no files, and from the web it's sent on only to the web.
    pub fn site(
        spec: SiteSpec,
        handle: raw_window_handle::RawWindowHandle,
    ) -> Result<Self, String> {
        #[cfg(target_os = "linux")]
        platform::sandbox_starts()?;
        let clip = platform::Clip::new(handle).ok_or("Couldn't make the web view's container.")?;
        let parent = clip.handle();
        let SiteSpec {
            address,
            size: (width, height),
            events,
        } = spec;
        let ended = events.clone();
        #[cfg(any(windows, target_os = "linux"))]
        let escaped = events.clone();
        #[cfg(windows)]
        let mut context = wry::WebContext::new(Some(
            crate::panels::browser::webview_data_dir().with_file_name("WebView2-pages-open"),
        ));
        #[cfg(windows)]
        let builder = {
            use wry::WebViewBuilderExtWindows as _;
            wry::WebViewBuilder::new_with_web_context(&mut context)
                .with_url("about:blank")
                .with_scroll_bar_style(wry::ScrollBarStyle::FluentOverlay)
                .with_initialization_script("window.print = () => {};")
        };
        #[cfg(target_os = "linux")]
        let builder = {
            use wry::WebViewBuilderExtUnix as _;
            wry::WebViewBuilder::new()
                .with_url(&address)
                .with_sandbox(true)
        };
        #[cfg(not(any(windows, target_os = "linux")))]
        let builder = wry::WebViewBuilder::new().with_url(&address);
        #[cfg(target_os = "macos")]
        let builder = builder.with_user_agent(crate::panels::browser::user_agent());
        let from = address.clone();
        let web = builder
            .with_bounds(rect(width, height))
            .with_visible(true)
            .with_focused(false)
            .with_background_color((255, 255, 255, 255))
            .with_initialization_script(trek_core::designs::still::CALM_JS)
            .with_devtools(false)
            .with_incognito(true)
            .with_back_forward_navigation_gestures(false)
            .with_autoplay(false)
            .with_hotkeys_zoom(false)
            .with_background_throttling(wry::BackgroundThrottlingPolicy::Disabled)
            .with_navigation_handler(move |url| {
                // Its own frames are asked about here too.
                url.starts_with("about:")
                    || url.starts_with("blob:")
                    || trek_core::designs::seek::may_go(&from, &url)
            })
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_download_started_handler(|_, _| false)
            .with_on_page_load_handler(move |event, url| {
                if matches!(event, wry::PageLoadEvent::Finished) && url != "about:blank" {
                    let _ = events.try_send(Event::Loaded);
                }
            })
            .build_as_child(&parent)
            .map_err(|e| e.to_string())?;
        platform::harden_page(&web)?;
        #[cfg(windows)]
        web.load_url(&address).map_err(|e| e.to_string())?;
        #[cfg(target_os = "macos")]
        let _ending = platform::watch_end(&web, ended);
        #[cfg(any(windows, target_os = "linux"))]
        {
            platform::watch_end(&web, ended);
            platform::watch_escape(&web, escaped);
        }
        #[cfg(target_os = "macos")]
        clip.give_escape_back();
        Ok(Self {
            web,
            clip,
            shown: None,
            home: address,
            #[cfg(target_os = "macos")]
            _ending,
            #[cfg(target_os = "linux")]
            zoomed: std::cell::Cell::new((1., 1.)),
            #[cfg(target_os = "linux")]
            clicked: Rc::new(std::cell::Cell::new(None)),
        })
    }

    /// The address the view is at now, as the engine says and not the page.
    pub fn at(&self) -> Option<String> {
        self.web.url().ok().filter(|u| !u.is_empty())
    }
}

impl Surface for NativeSurface {
    fn place(&mut self, at: Option<Placement>, window: &Window) {
        if self.shown == at {
            return;
        }
        match at {
            Some(p) => {
                // The window's points (the layout's times the interface zoom) and the display's
                // own scale: what a native view is placed in.
                let z = window.ui_zoom();
                let p = Placement {
                    body: window.zoom_bounds(p.body),
                    clip: window.zoom_bounds(p.clip),
                    round_bottom: p.round_bottom,
                };
                let s = window.scale_factor() / z;
                self.clip.place(&p, s);
                #[cfg(target_os = "linux")]
                {
                    let (k, before) = self.zoomed.get();
                    let more = s / platform::engine_scale(&self.web);
                    if more != before {
                        self.zoomed.set((k, more));
                        self.zoom(k);
                    }
                }
                let inner = p.body.origin - p.clip.origin;
                let rect = if cfg!(any(windows, target_os = "linux")) {
                    wry::Rect {
                        position: wry::dpi::Position::Physical(wry::dpi::PhysicalPosition::new(
                            (f32::from(inner.x) * s).round() as i32,
                            (f32::from(inner.y) * s).round() as i32,
                        )),
                        size: wry::dpi::Size::Physical(wry::dpi::PhysicalSize::new(
                            (f32::from(p.body.size.width) * s).round() as u32,
                            (f32::from(p.body.size.height) * s).round() as u32,
                        )),
                    }
                } else {
                    wry::Rect {
                        position: wry::dpi::Position::Logical(wry::dpi::LogicalPosition::new(
                            f32::from(inner.x) as f64,
                            f32::from(inner.y) as f64,
                        )),
                        size: wry::dpi::Size::Logical(wry::dpi::LogicalSize::new(
                            f32::from(p.body.size.width) as f64,
                            f32::from(p.body.size.height) as f64,
                        )),
                    }
                };
                let _ = self.web.set_bounds(rect);
            }
            None => self.clip.hide(),
        }
        self.shown = at;
    }

    fn eval(&self, js: &str) {
        let _ = self.web.evaluate_script(js);
    }

    fn reload(&self) {
        let _ = self.web.reload();
    }

    fn run_again(&self) {
        // To its address, not a reload: a page whose process ended before it had loaded leaves
        // the engine with nothing to reload.
        let _ = self.web.load_url(&self.home);
    }

    fn snapshot(&self) -> Option<async_channel::Receiver<Result<Vec<u8>, String>>> {
        platform::snapshot(&self.web)
    }

    fn release_keys(&self) {
        self.clip.release_keys();
    }

    #[cfg(any(test, feature = "test-support", feature = "shots"))]
    fn take_keys(&self) {
        let _ = self.web.focus();
    }

    fn set_background(&self, rgb: (u8, u8, u8)) {
        if !cfg!(target_os = "macos") {
            let _ = self.web.set_background_color((rgb.0, rgb.1, rgb.2, 255));
        }
    }

    fn clicked(&self) -> Option<std::time::Instant> {
        #[cfg(target_os = "macos")]
        {
            self.clip.clicked()
        }
        #[cfg(target_os = "linux")]
        {
            self.clicked.get()
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            None
        }
    }

    #[cfg(feature = "shots")]
    fn click_at(&self, x: f64, y: f64) -> Result<(), String> {
        platform::click_at(&self.web, x, y)
    }

    #[cfg(feature = "shots")]
    fn end_process(&self) -> Result<usize, String> {
        crate::panels::browser::end_page_process(&self.web)
    }
}

impl Drop for NativeSurface {
    fn drop(&mut self) {
        self.clip.hide();
    }
}

/// Decode an image a platform gave (TIFF, PNG) into BGRA rows.
pub fn decode(bytes: &[u8]) -> Result<Shot, String> {
    let picture = image::load_from_memory(bytes)
        .map_err(|e| e.to_string())?
        .into_rgba8();
    let (width, height) = picture.dimensions();
    let mut bgra = picture.into_raw();
    for px in bgra.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    Ok(Shot {
        width,
        height,
        bgra,
    })
}

/// A raw handle (the container's) as wry wants a parent.
struct Parent(raw_window_handle::RawWindowHandle);

impl raw_window_handle::HasWindowHandle for Parent {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        // SAFETY: the handle is the container's, which outlives the borrow (it's built with it).
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(self.0) })
    }
}

#[cfg(feature = "shots")]
pub use platform::{keys_holder, shots_keys};

/// Whether a native view inside `window` (a web page: the Browser's, a card's) has the keys,
/// rather than Trek's own view.
pub fn page_has_keys(window: &gpui_kit::Window) -> bool {
    platform::page_has_keys(window)
}

#[cfg(target_os = "macos")]
mod platform {
    use super::{Parent, Placement};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, Sel};
    use objc2::{
        AnyThread as _, DefinedClass as _, MainThreadMarker, MainThreadOnly as _, define_class,
        msg_send,
    };
    use objc2_app_kit::NSView;
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use std::ptr::NonNull;

    /// kCALayerMinXMinYCorner | kCALayerMaxXMinYCorner: the bottom corners of a layer in a view
    /// that isn't flipped.
    const BOTTOM_CORNERS: usize = 1 | 2;
    /// The card's corner radius, less its 1 px edge.
    // scale: ok, as in `super`
    const RADIUS: f64 = (crate::scale::radius::CARD - 1.) as f64;

    /// An `NSView` over the window's GPUI view that clips the web view in it to its frame.
    pub struct Clip {
        view: Retained<NSView>,
        host: Retained<NSView>,
    }

    /// A mouse button or a key the user pressed, as AppKit handed it to the app: in which
    /// window, where (a button, in the window's coordinates) and when.
    #[derive(Clone, Copy)]
    struct Press {
        window: isize,
        at: Option<NSPoint>,
        when: std::time::Instant,
    }

    thread_local! {
        static WATCHING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        static PRESSED: std::cell::Cell<Option<Press>> = const { std::cell::Cell::new(None) };
    }

    /// NSEventType: left, right and other buttons going down and up. Keys aren't here: a key
    /// the user presses in the page isn't a click on anything (the page's own script can spend
    /// a "click" the gate counts on an address the key had nothing to do with), so only a mouse
    /// button opens a link (`Clip::clicked`).
    const LEFT_DOWN: usize = 1;
    const LEFT_UP: usize = 2;
    const RIGHT_DOWN: usize = 3;
    const RIGHT_UP: usize = 4;
    const OTHER_DOWN: usize = 25;
    const OTHER_UP: usize = 26;

    /// Note every mouse button AppKit hands the app, before it's dispatched (once, for the
    /// app's life): what `Clip::clicked` answers from. These are the system's events; nothing a
    /// page runs can make one, or reach this.
    fn watch_presses() {
        if WATCHING.replace(true) {
            return;
        }
        let mask: u64 = [
            LEFT_DOWN, LEFT_UP, RIGHT_DOWN, RIGHT_UP, OTHER_DOWN, OTHER_UP,
        ]
        .iter()
        .fold(0, |m, t| m | (1u64 << t));
        let note = block2::RcBlock::new(
            |event: NonNull<objc2_app_kit::NSEvent>| -> *mut objc2_app_kit::NSEvent {
                // SAFETY: AppKit's own event, valid for the call.
                let e = unsafe { event.as_ref() };
                PRESSED.set(Some(Press {
                    window: e.windowNumber(),
                    at: Some(e.locationInWindow()),
                    when: std::time::Instant::now(),
                }));
                event.as_ptr()
            },
        );
        // SAFETY: AppKit copies the block and keeps the monitor until it's removed (never).
        unsafe {
            let _: *mut AnyObject = msg_send![objc2::class!(NSEvent), addLocalMonitorForEventsMatchingMask: mask, handler: &*note];
        }
    }

    impl Clip {
        pub fn new(handle: raw_window_handle::RawWindowHandle) -> Option<Self> {
            let raw_window_handle::RawWindowHandle::AppKit(h) = handle else {
                return None;
            };
            let mtm = MainThreadMarker::new()?;
            watch_presses();
            // SAFETY: GPUI's view, alive as long as its window (which outlives every card in it).
            let host: Retained<NSView> = unsafe { Retained::retain(h.ns_view.as_ptr().cast())? };
            let view = NSView::initWithFrame(
                NSView::alloc(mtm),
                NSRect::new(NSPoint::new(0., 0.), NSSize::new(0., 0.)),
            );
            view.setWantsLayer(true);
            // SAFETY: a layer-backed view has a CALayer; these are its documented properties.
            unsafe {
                let layer: *mut AnyObject = msg_send![&*view, layer];
                if let Some(layer) = layer.as_ref() {
                    let _: () = msg_send![layer, setMasksToBounds: true];
                }
            }
            view.setHidden(true);
            host.addSubview(&view);
            Some(Self { view, host })
        }

        pub fn handle(&self) -> Parent {
            let ptr = NonNull::from(&*self.view).cast();
            Parent(raw_window_handle::RawWindowHandle::AppKit(
                raw_window_handle::AppKitWindowHandle::new(ptr),
            ))
        }

        /// Frame the visible part (window px, from the top left) and show it.
        pub fn place(&self, p: &Placement, _scale: f32) {
            let host = self.host.frame();
            let (x, w, h) = (
                f32::from(p.clip.origin.x) as f64,
                f32::from(p.clip.size.width) as f64,
                f32::from(p.clip.size.height) as f64,
            );
            let top = f32::from(p.clip.origin.y) as f64;
            let y = if self.host.isFlipped() {
                top
            } else {
                host.size.height - top - h
            };
            self.view
                .setFrame(NSRect::new(NSPoint::new(x, y), NSSize::new(w, h)));
            // SAFETY: as in `new`.
            unsafe {
                let layer: *mut AnyObject = msg_send![&*self.view, layer];
                if let Some(layer) = layer.as_ref() {
                    let radius = if p.round_bottom { RADIUS } else { 0. };
                    let _: () = msg_send![layer, setCornerRadius: radius];
                    let _: () = msg_send![layer, setMaskedCorners: BOTTOM_CORNERS];
                }
            }
            if self.view.isHidden() {
                self.view.setHidden(false);
            }
        }

        pub fn hide(&self) {
            if !self.view.isHidden() {
                self.give_back_held_keys();
                self.view.setHidden(true);
            }
        }

        /// When the user last pressed a mouse button over this view, as AppKit handed it to the
        /// app (`watch_presses`). `None`: the last press went elsewhere, or there was none.
        pub fn clicked(&self) -> Option<std::time::Instant> {
            let press = PRESSED.get()?;
            let window = self.host.window()?;
            if window.windowNumber() != press.window || self.view.isHidden() {
                return None;
            }
            let at = press.at?;
            let frame = self.view.convertRect_toView(self.view.bounds(), None);
            let ours = at.x >= frame.origin.x
                && at.x <= frame.origin.x + frame.size.width
                && at.y >= frame.origin.y
                && at.y <= frame.origin.y + frame.size.height;
            ours.then_some(press.when)
        }

        /// Make GPUI's view the window's first responder again.
        pub fn release_keys(&self) {
            if let Some(window) = self.host.window() {
                window.makeFirstResponder(Some(&self.host));
            }
        }

        /// The keys back to GPUI's view if the page (or anything else in the container) has
        /// them, whatever the card thought: AppKit leaves a hidden or removed first responder's
        /// keys with the window itself, which beeps at every key, and GPUI's view doesn't take
        /// them back when it's clicked.
        fn give_back_held_keys(&self) {
            let Some(window) = self.host.window() else {
                return;
            };
            if holds_keys(&self.view, &window) {
                window.makeFirstResponder(Some(&self.host));
            }
        }
    }

    impl Drop for Clip {
        fn drop(&mut self) {
            self.give_back_held_keys();
            let _ = ESCAPES.try_with(|e| e.borrow_mut().retain(|(view, _)| *view != self.view));
            self.view.removeFromSuperview();
        }
    }

    thread_local! {
        /// The containers whose page gives the keys back at Esc: each view and GPUI's own.
        static ESCAPES: std::cell::RefCell<Vec<(Retained<NSView>, Retained<NSView>)>> =
            const { std::cell::RefCell::new(vec![]) };
    }

    impl Clip {
        /// Esc in this one's page is Trek's: before AppKit hands the key on, GPUI's view has the
        /// keys again, so it goes there. The page can neither see it nor keep it.
        pub fn give_escape_back(&self) {
            const KEY_DOWN: u64 = 1 << 10;
            const ESCAPE: u16 = 53;
            let ours = (self.view.clone(), self.host.clone());
            let first = ESCAPES.with_borrow_mut(|e| {
                e.push(ours);
                e.len() == 1
            });
            thread_local! {
                static HEARS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
            }
            if !first || HEARS.replace(true) {
                return;
            }
            let hear = block2::RcBlock::new(
                |event: NonNull<objc2_app_kit::NSEvent>| -> *mut objc2_app_kit::NSEvent {
                    // SAFETY: AppKit's own event, valid for the call.
                    if unsafe { event.as_ref() }.keyCode() == ESCAPE {
                        let here = ESCAPES.with_borrow(|e| e.clone());
                        for (view, host) in here {
                            let clip = Holds { view, host };
                            clip.give_back();
                        }
                    }
                    event.as_ptr()
                },
            );
            // SAFETY: AppKit copies the block and keeps the monitor until it's removed (never).
            unsafe {
                let _: *mut AnyObject = msg_send![objc2::class!(NSEvent), addLocalMonitorForEventsMatchingMask: KEY_DOWN, handler: &*hear];
            }
        }
    }

    /// A container and GPUI's view beside it, without being the one that takes it away.
    struct Holds {
        view: Retained<NSView>,
        host: Retained<NSView>,
    }

    impl Holds {
        fn give_back(&self) {
            let Some(window) = self.host.window() else {
                return;
            };
            if holds_keys(&self.view, &window) {
                window.makeFirstResponder(Some(&self.host));
            }
        }
    }

    /// Whether `view`, or a view inside it, is the window's first responder.
    fn holds_keys(view: &NSView, window: &objc2_app_kit::NSWindow) -> bool {
        // SAFETY: plain AppKit getters on the main thread; the responder is the window's own,
        // alive for the call.
        unsafe {
            let responder: *mut AnyObject = msg_send![window, firstResponder];
            let Some(r) = responder.as_ref() else {
                return false;
            };
            let is_view: bool = msg_send![r, isKindOfClass: objc2::class!(NSView)];
            is_view && msg_send![r, isDescendantOf: view]
        }
    }

    /// Whether a view inside the window's own has the keys (a web view), not GPUI's view.
    pub fn page_has_keys(window: &gpui_kit::Window) -> bool {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return false;
        };
        let RawWindowHandle::AppKit(h) = handle.as_raw() else {
            return false;
        };
        let view: *mut AnyObject = h.ns_view.as_ptr().cast();
        // SAFETY: GPUI's live view and its window; plain AppKit getters on the main thread.
        unsafe {
            let ns_window: *mut AnyObject = msg_send![view, window];
            if ns_window.is_null() {
                return false;
            }
            let responder: *mut AnyObject = msg_send![ns_window, firstResponder];
            if responder.is_null() || responder == view {
                return false;
            }
            let is_view: bool = msg_send![responder, isKindOfClass: objc2::class!(NSView)];
            let content: *mut AnyObject = msg_send![ns_window, contentView];
            if !is_view || content.is_null() {
                return false;
            }
            msg_send![responder, isDescendantOf: content]
        }
    }

    /// Who has the keys in `window`: `trek` (GPUI's view), the class of a native view inside it
    /// (`WKWebView`), the class of anything else (the window itself), or `nothing`.
    #[cfg(feature = "shots")]
    pub fn keys_holder(window: &gpui_kit::Window) -> String {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return "nothing".into();
        };
        let RawWindowHandle::AppKit(h) = handle.as_raw() else {
            return "nothing".into();
        };
        let view: *mut AnyObject = h.ns_view.as_ptr().cast();
        // SAFETY: GPUI's live view and its window; plain AppKit getters on the main thread.
        unsafe {
            let ns_window: *mut AnyObject = msg_send![view, window];
            if ns_window.is_null() {
                return "nothing".into();
            }
            let responder: *mut AnyObject = msg_send![ns_window, firstResponder];
            if responder.is_null() {
                return "nothing".into();
            }
            if responder == view {
                return "trek".into();
            }
            (*responder).class().name().to_string_lossy().into_owned()
        }
    }

    /// The capture build's `artifacts lose-keys`: the window takes the keys itself, as AppKit
    /// leaves them when a view that had them goes; `artifacts press-trek`: a press on GPUI's own
    /// view where the composer is, delivered as AppKit delivers one (`mouseDown:`, `mouseUp:`);
    /// `type-native`: a key (`a`) handed to the window as AppKit hands one; `designs escape`: Esc,
    /// handed to the app.
    #[cfg(feature = "shots")]
    pub fn shots_keys(window: &gpui_kit::Window, what: &str) -> Result<(), String> {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let handle = HasWindowHandle::window_handle(window).map_err(|e| e.to_string())?;
        let RawWindowHandle::AppKit(h) = handle.as_raw() else {
            return Err("not an AppKit window".into());
        };
        let view: *mut AnyObject = h.ns_view.as_ptr().cast();
        // SAFETY: GPUI's live view and its window, on the main thread; the events are made with
        // AppKit's own constructor and handed to the view as AppKit hands them.
        unsafe {
            let ns_window: *mut AnyObject = msg_send![view, window];
            if ns_window.is_null() {
                return Err("no window".into());
            }
            match what {
                "lose-keys" => {
                    let none: *mut AnyObject = std::ptr::null_mut();
                    let _: bool = msg_send![ns_window, makeFirstResponder: none];
                }
                "press-trek" => {
                    let frame: NSRect = msg_send![view, frame];
                    // The composer's text, a little above the window's bottom edge.
                    let at = NSPoint::new(frame.size.width / 2., 110.);
                    let number: isize = msg_send![ns_window, windowNumber];
                    let context: *mut AnyObject = std::ptr::null_mut();
                    let class = objc2::class!(NSEvent);
                    for kind in [1usize, 2] {
                        let event: *mut AnyObject = msg_send![class, mouseEventWithType: kind, location: at, modifierFlags: 0usize, timestamp: 0f64, windowNumber: number, context: context, eventNumber: 0isize, clickCount: 1isize, pressure: 1f32];
                        if event.is_null() {
                            return Err("AppKit made no event".into());
                        }
                        if kind == 1 {
                            let _: () = msg_send![view, mouseDown: event];
                        } else {
                            let _: () = msg_send![view, mouseUp: event];
                        }
                    }
                }
                "escape" => {
                    // Esc, to the app as AppKit hands it one: past its event monitors first.
                    let chars = objc2_foundation::NSString::from_str("\u{1b}");
                    let number: isize = msg_send![ns_window, windowNumber];
                    let none: *mut AnyObject = std::ptr::null_mut();
                    let class = objc2::class!(NSEvent);
                    let app: *mut AnyObject =
                        msg_send![objc2::class!(NSApplication), sharedApplication];
                    for kind in [10usize, 11] {
                        let event: *mut AnyObject = msg_send![class, keyEventWithType: kind, location: NSPoint::new(0., 0.), modifierFlags: 0usize, timestamp: 0f64, windowNumber: number, context: none, characters: &*chars, charactersIgnoringModifiers: &*chars, isARepeat: false, keyCode: 53u16];
                        if event.is_null() {
                            return Err("AppKit made no event".into());
                        }
                        let _: () = msg_send![app, sendEvent: event];
                    }
                }
                "type-native" => {
                    // `a`, down and up, to the window as AppKit hands it a key: to its first
                    // responder, or the window itself when no view has the keys.
                    let chars = objc2_foundation::NSString::from_str("a");
                    let number: isize = msg_send![ns_window, windowNumber];
                    let context: *mut AnyObject = std::ptr::null_mut();
                    let class = objc2::class!(NSEvent);
                    for kind in [10usize, 11] {
                        let event: *mut AnyObject = msg_send![class, keyEventWithType: kind, location: NSPoint::new(0., 0.), modifierFlags: 0usize, timestamp: 0f64, windowNumber: number, context: context, characters: &*chars, charactersIgnoringModifiers: &*chars, isARepeat: false, keyCode: 0u16];
                        if event.is_null() {
                            return Err("AppKit made no event".into());
                        }
                        let _: () = msg_send![ns_window, sendEvent: event];
                    }
                }
                other => return Err(format!("{other}?")),
            }
        }
        Ok(())
    }

    /// What a page's view does without that no policy directive stops in WebKit, by WebKit's own
    /// name for each switch: WebRTC (a peer connection reaches whatever server it's given), and
    /// `<link rel="preconnect">` and its kin (a connection, and a DNS lookup, to any host named).
    /// DNS prefetching too: WebKit dropped the privacy-invasive kinds itself, and the
    /// `<link rel="dns-prefetch">` switch (`LinkDNSPrefetchEnabled`, gone again in WebKit's
    /// 2026 releases, where the feature is simply on) is named under both names it had.
    const OFF: &[&str] = &[
        "PeerConnectionEnabled",
        "LinkPreconnect",
        "LinkPreconnectEarlyHintsEnabled",
        "LinkPrefetchEnabled",
        "SpeculationRulesPrefetchEnabled",
        "LinkDNSPrefetchEnabled",
        "DNSPrefetchingEnabled",
    ];
    const PAGE_OFF: &[&str] = &[
        "MediaDevicesEnabled",
        "ScreenCaptureEnabled",
        "SpeechRecognitionEnabled",
        "GeolocationAPIEnabled",
        "NotificationsEnabled",
        "WebAuthenticationEnabled",
        "WebShareEnabled",
        "ServiceWorkersEnabled",
        "StorageAccessAPIEnabled",
        "ScreenWakeLockAPIEnabled",
        // A picture on the page is drawn when its place is, never a moment later: later is too
        // late for the page's own picture, which is then taken with an empty place in it.
        "LargeImageAsyncDecodingEnabled",
        "AnimatedImageAsyncDecodingEnabled",
    ];

    /// What `Ending` answers with, and what it stands in front of.
    pub struct EndingIvars {
        events: async_channel::Sender<super::Event>,
        /// The view's own delegate, which gets every call but the one answered here.
        inner: Retained<AnyObject>,
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements; the ivars are dropped with the object.
        #[unsafe(super(NSObject))]
        #[name = "TrekArtifactNavigationDelegate"]
        #[ivars = EndingIvars]
        /// One page's navigation delegate: wry's own, which it passes every call on to, with a
        /// word to the card when the page's process ends. An object of its own for each page,
        /// and wry's class left alone: WebKit loads a page again by itself after its process
        /// ends unless its delegate has this method, so the method on wry's class would leave
        /// every other view made with it (a file's preview, a plugin's page) blank.
        pub struct Ending;

        impl Ending {
            #[unsafe(method(respondsToSelector:))]
            fn responds_to(&self, sel: Sel) -> bool {
                // SAFETY: NSObject's own method, with its own types.
                let own: bool = unsafe { msg_send![super(self), respondsToSelector: sel] };
                own || unsafe { msg_send![&*self.ivars().inner, respondsToSelector: sel] }
            }

            #[unsafe(method(forwardingTargetForSelector:))]
            fn forwarding_target(&self, _sel: Sel) -> *mut AnyObject {
                Retained::as_ptr(&self.ivars().inner).cast_mut()
            }

            #[unsafe(method(webViewWebContentProcessDidTerminate:))]
            fn ended(&self, _view: *mut AnyObject) {
                let _ = self.ivars().events.try_send(super::Event::Ended);
            }
        }

        unsafe impl NSObjectProtocol for Ending {}
    );

    impl Ending {
        /// In front of `inner`, telling `events` when the page's process ends.
        pub fn new(
            inner: Retained<AnyObject>,
            events: async_channel::Sender<super::Event>,
        ) -> Retained<Self> {
            let this = Self::alloc().set_ivars(EndingIvars { events, inner });
            // SAFETY: NSObject's `init`.
            unsafe { msg_send![super(this), init] }
        }
    }

    /// Report the page's process ending: the view's delegate is put behind one of Trek's
    /// (`Ending`). WebKit holds a delegate weakly, so what this returns is kept with the view.
    pub fn watch_end(
        web: &wry::WebView,
        events: async_channel::Sender<super::Event>,
    ) -> Option<Retained<Ending>> {
        use wry::WebViewExtMacOS as _;
        let view = web.webview();
        // SAFETY: the live view's own delegate, on the main thread; WebKit notes which methods a
        // delegate has as it's set, and `Ending` answers for wry's as well as its own.
        unsafe {
            let inner: Option<Retained<AnyObject>> = msg_send![&*view, navigationDelegate];
            let ending = Ending::new(inner?, events);
            let _: () = msg_send![&*view, setNavigationDelegate: &*ending];
            Some(ending)
        }
    }

    /// Turn `OFF` off in this view (its preferences are its own: the Browser's pages keep
    /// theirs). The switches are WebKit's own, not in its public headers, so each is used only
    /// if this WebKit has it; one it lacks is logged, and for WebRTC the bootstrap's removal of
    /// the constructors still stands.
    pub fn harden(web: &wry::WebView) {
        switch_off(web, OFF);
    }

    /// What a frame's page has no use for, off as well, and all it could ask for refused.
    pub fn harden_page(web: &wry::WebView) -> Result<(), String> {
        switch_off(web, OFF);
        switch_off(web, PAGE_OFF);
        shut(web);
        holds(&still_on(web))
    }

    /// Whether a page can be held by a WebKit that still has `on` on after all that: one with a
    /// way out no policy covers, or to a camera, runs no page.
    fn holds(on: &[&str]) -> Result<(), String> {
        match on {
            [] => Ok(()),
            _ => Err(format!(
                "WebKit can’t hold a page here ({}).",
                on.join(", ")
            )),
        }
    }

    /// Which of the two that matter most a page of this view would have, as WebKit itself says.
    /// Not to be asked is to be on.
    fn still_on(web: &wry::WebView) -> Vec<&'static str> {
        use wry::WebViewExtMacOS as _;
        let view = web.webview();
        let mut on = vec!["PeerConnectionEnabled", "MediaDevicesEnabled"];
        // SAFETY: as `switch_off`; both getters give a BOOL.
        unsafe {
            let config: *mut AnyObject = msg_send![&*view, configuration];
            let prefs: *mut AnyObject = match config.is_null() {
                true => return on,
                false => msg_send![config, preferences],
            };
            let Some(prefs) = prefs.as_ref() else {
                return on;
            };
            let asks: bool =
                msg_send![prefs, respondsToSelector: objc2::sel!(_peerConnectionEnabled)];
            if asks && !msg_send![prefs, _peerConnectionEnabled] {
                on.retain(|n| *n != "PeerConnectionEnabled");
            }
            let asks: bool =
                msg_send![prefs, respondsToSelector: objc2::sel!(_mediaDevicesEnabled)];
            if asks && !msg_send![prefs, _mediaDevicesEnabled] {
                on.retain(|n| *n != "MediaDevicesEnabled");
            }
        }
        on
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and there are no ivars.
        #[unsafe(super(NSObject))]
        #[name = "TrekPageUIDelegate"]
        /// What a frame's page asks the system for is refused here, in the place of wry's
        /// delegate: a file to choose (whose panel would stand over all of Trek until it's
        /// answered), a camera or a microphone. What this doesn't answer, WebKit takes for a no:
        /// another window, and a dialog.
        pub struct Shut;

        impl Shut {
            #[unsafe(method(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:))]
            fn open_panel(
                &self,
                _view: *mut AnyObject,
                _asked: *mut AnyObject,
                _frame: *mut AnyObject,
                done: &block2::Block<dyn Fn(*mut AnyObject)>,
            ) {
                done.call((std::ptr::null_mut(),));
            }

            #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
            fn capture(
                &self,
                _view: *mut AnyObject,
                _origin: *mut AnyObject,
                _frame: *mut AnyObject,
                _kind: isize,
                done: &block2::Block<dyn Fn(isize)>,
            ) {
                /// `WKPermissionDecisionDeny`.
                const DENY: isize = 2;
                done.call((DENY,));
            }
        }

        unsafe impl NSObjectProtocol for Shut {}
    );

    impl Shut {
        fn new() -> Retained<Self> {
            // SAFETY: NSObject's `init`.
            unsafe { msg_send![super(Self::alloc().set_ivars(())), init] }
        }
    }

    /// The view's page asks `Shut` from now on. WebKit holds a delegate weakly, so the view keeps
    /// it itself.
    fn shut(web: &wry::WebView) {
        use wry::WebViewExtMacOS as _;
        static KEPT: u8 = 0;
        let view = web.webview();
        let shut = Shut::new();
        // SAFETY: the live view, on the main thread; the key is a place of this module's own.
        unsafe {
            let of: *const AnyObject = Retained::as_ptr(&view).cast();
            objc2::ffi::objc_setAssociatedObject(
                of.cast_mut(),
                (&raw const KEPT).cast(),
                Retained::as_ptr(&shut).cast_mut().cast(),
                objc2::ffi::OBJC_ASSOCIATION_RETAIN_NONATOMIC,
            );
            let _: () = msg_send![&*view, setUIDelegate: &*shut];
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_page_that_asks_for_a_file_gets_none_and_no_panel() {
            let got = std::rc::Rc::new(std::cell::Cell::new(None));
            let hears = got.clone();
            let done = block2::RcBlock::new(move |urls: *mut AnyObject| {
                hears.set(Some(urls.is_null()));
            });
            let none: *mut AnyObject = std::ptr::null_mut();
            let shut = Shut::new();
            // SAFETY: `Shut`'s own method, which looks at none of what it's given but the block.
            unsafe {
                let _: () = msg_send![&*shut, webView: none, runOpenPanelWithParameters: none, initiatedByFrame: none, completionHandler: &*done];
            }
            assert_eq!(got.get(), Some(true));
        }

        #[test]
        fn a_webkit_that_cant_be_told_runs_no_page() {
            assert!(holds(&[]).is_ok());
            assert!(holds(&["PeerConnectionEnabled"]).is_err());
        }
    }

    fn switch_off(web: &wry::WebView, names: &[&str]) {
        use wry::WebViewExtMacOS as _;
        let view = web.webview();
        let mut off: Vec<String> = Vec::new();
        // SAFETY: the view's own configuration and preferences, on the main thread; each
        // selector is called only if WebKit answers to it, with the types its headers give.
        unsafe {
            let config: *mut AnyObject = msg_send![&*view, configuration];
            if config.is_null() {
                return;
            }
            let prefs: *mut AnyObject = msg_send![config, preferences];
            let Some(prefs) = prefs.as_ref() else {
                return;
            };
            let has: bool =
                msg_send![prefs, respondsToSelector: objc2::sel!(_setPeerConnectionEnabled:)];
            if has && names.contains(&"PeerConnectionEnabled") {
                let _: () = msg_send![prefs, _setPeerConnectionEnabled: false];
                off.push("PeerConnectionEnabled".to_string());
            }
            let has: bool =
                msg_send![prefs, respondsToSelector: objc2::sel!(_setMediaDevicesEnabled:)];
            if has && names.contains(&"MediaDevicesEnabled") {
                let _: () = msg_send![prefs, _setMediaDevicesEnabled: false];
                off.push("MediaDevicesEnabled".to_string());
            }
            let class = objc2::class!(WKPreferences);
            let lists: bool = msg_send![class, respondsToSelector: objc2::sel!(_features)];
            let sets: bool =
                msg_send![prefs, respondsToSelector: objc2::sel!(_setEnabled:forFeature:)];
            if lists && sets {
                let features: *mut AnyObject = msg_send![class, _features];
                let count: usize = if features.is_null() {
                    0
                } else {
                    msg_send![features, count]
                };
                for i in 0..count {
                    let feature: *mut AnyObject = msg_send![features, objectAtIndex: i];
                    let key: *mut objc2_foundation::NSString = msg_send![feature, key];
                    let Some(key) = key.as_ref().map(|k| k.to_string()) else {
                        continue;
                    };
                    if names.contains(&key.as_str()) {
                        let _: () = msg_send![prefs, _setEnabled: false, forFeature: feature];
                        if !off.contains(&key) {
                            off.push(key);
                        }
                    }
                }
            }
        }
        for name in names.iter().filter(|n| !off.iter().any(|o| o == *n)) {
            tracing::warn!("artifact: this WebKit has no switch named {name}");
        }
    }

    /// The capture build's `artifacts click-page x y`: a click at (`x`, `y`) of the page (CSS px
    /// from its top left), made as AppKit makes one and handed to the app as AppKit hands one
    /// (`sendEvent:`), so it passes the event monitor and reaches the page as the user's own.
    #[cfg(feature = "shots")]
    pub fn click_at(web: &wry::WebView, x: f64, y: f64) -> Result<(), String> {
        use wry::WebViewExtMacOS as _;
        let view = web.webview();
        // SAFETY: the live view and its window on the main thread; the events are made with
        // AppKit's own constructor.
        unsafe {
            let window: *mut AnyObject = msg_send![&*view, window];
            if window.is_null() {
                return Err("the page's view is in no window".into());
            }
            let flipped: bool = msg_send![&*view, isFlipped];
            let bounds: NSRect = msg_send![&*view, bounds];
            let local = NSPoint::new(x, if flipped { y } else { bounds.size.height - y });
            let none: *mut AnyObject = std::ptr::null_mut();
            let at: NSPoint = msg_send![&*view, convertPoint: local, toView: none];
            let number: isize = msg_send![window, windowNumber];
            let app: *mut AnyObject = msg_send![objc2::class!(NSApplication), sharedApplication];
            for kind in [LEFT_DOWN, LEFT_UP] {
                let event: *mut AnyObject = msg_send![objc2::class!(NSEvent), mouseEventWithType: kind, location: at, modifierFlags: 0usize, timestamp: 0f64, windowNumber: number, context: none, eventNumber: 0isize, clickCount: 1isize, pressure: 1f32];
                if event.is_null() {
                    return Err("AppKit made no event".into());
                }
                let _: () = msg_send![app, sendEvent: event];
            }
        }
        Ok(())
    }

    /// The page as WebKit draws it: a TIFF.
    pub fn snapshot(
        web: &wry::WebView,
    ) -> Option<async_channel::Receiver<Result<Vec<u8>, String>>> {
        use objc2_app_kit::NSImage;
        use objc2_foundation::NSError;
        use wry::WebViewExtMacOS as _;
        let (tx, rx) = async_channel::bounded(1);
        let done = block2::RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
            // SAFETY: WebKit hands a valid image or nil.
            let tiff = unsafe { image.as_ref() }
                .and_then(|i| i.TIFFRepresentation())
                .map(|d| d.to_vec());
            let _ = tx.try_send(tiff.ok_or_else(|| "WebKit took no snapshot".to_string()));
        });
        let view = web.webview();
        // SAFETY: called on the main thread with a live view; WebKit copies the block.
        unsafe { view.takeSnapshotWithConfiguration_completionHandler(None, &done) };
        Some(rx)
    }

    /// A picture of the engine's, on its way to another thread.
    struct Taken(core_graphics::image::CGImage);
    // SAFETY: a CGImage never changes once made, and Core Graphics reads one on any thread.
    unsafe impl Send for Taken {}

    /// The view as pixels (RGBA, sRGB). They're copied out on a thread of their own: a long
    /// page's are a hundred megabytes, which on the main thread is a visible stop.
    pub fn picture(
        web: &wry::WebView,
    ) -> Option<async_channel::Receiver<Result<image::RgbaImage, String>>> {
        use core_graphics::image::CGImage;
        use foreign_types::ForeignType as _;
        use objc2_app_kit::NSImage;
        use objc2_foundation::NSError;
        use wry::WebViewExtMacOS as _;
        let (tx, rx) = async_channel::bounded(1);
        let done = block2::RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
            let none = std::ptr::null_mut::<AnyObject>();
            // SAFETY: WebKit hands a valid image or nil; the CGImage it answers with is the
            // image's own, so it's retained before it's kept.
            let taken = unsafe {
                image.as_ref().and_then(|image| {
                    let cg: *mut std::ffi::c_void = msg_send![image, CGImageForProposedRect: std::ptr::null_mut::<NSRect>(), context: none, hints: none];
                    (!cg.is_null()).then(|| {
                        core_foundation::base::CFRetain(cg);
                        Taken(CGImage::from_ptr(cg.cast()))
                    })
                })
            };
            let tx = tx.clone();
            let copy = move || {
                let pixels = taken.ok_or("WebKit took no picture").and_then(pixels);
                let _ = tx.try_send(pixels.map_err(str::to_string));
            };
            if let Err(why) = std::thread::Builder::new()
                .name("frame-picture".into())
                .spawn(copy)
            {
                tracing::warn!("frame page: {why}");
            }
        });
        let view = web.webview();
        // SAFETY: called on the main thread with a live view; WebKit copies the block.
        unsafe { view.takeSnapshotWithConfiguration_completionHandler(None, &done) };
        Some(rx)
    }

    fn pixels(taken: Taken) -> Result<image::RgbaImage, &'static str> {
        use core_graphics::base::kCGImageAlphaPremultipliedLast;
        use core_graphics::color_space::{CGColorSpace, kCGColorSpaceSRGB};
        use core_graphics::context::CGContext;
        use core_graphics::geometry::{CGPoint, CGRect, CGSize};
        use foreign_types::ForeignType as _;
        let Taken(image) = taken;
        let (w, h) = (image.width(), image.height());
        if w == 0 || h == 0 || (w * h) as u64 > trek_core::designs::PIXEL_CAP {
            return Err("the page is too large.");
        }
        // SAFETY: a constant of the system's.
        let space = CGColorSpace::create_with_name(unsafe { kCGColorSpaceSRGB })
            .ok_or("no colour space")?;
        unsafe extern "C" {
            fn CGImageGetBitmapInfo(image: *mut std::ffi::c_void) -> u32;
        }
        /// Blue, green, red, alpha, a byte each (`kCGBitmapByteOrder32Little`, alpha first).
        const BGRA: u32 = 2 << 12 | 2;
        // SAFETY: both live as long as `image` and `space` do.
        let plain = unsafe {
            CGImageGetBitmapInfo(image.as_ptr().cast()) == BGRA
                && core_foundation::base::CFEqual(
                    image.color_space().as_ptr().cast(),
                    space.as_ptr().cast(),
                ) != 0
        };
        // Its bytes as they are: Core Graphics keeps a copy of every picture it draws, hundreds
        // of megabytes for a board of pages, and no longer needed by anyone.
        if plain && image.bits_per_pixel() == 32 {
            let (row, data) = (image.bytes_per_row(), image.data());
            let mut out = Vec::with_capacity(w * h * 4);
            for line in data.bytes().chunks(row).take(h) {
                let line = line.get(..w * 4).ok_or("the picture is cut short.")?;
                for px in line.as_chunks::<4>().0 {
                    out.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
                }
            }
            return image::RgbaImage::from_raw(w as u32, h as u32, out).ok_or("no picture");
        }
        let mut out = vec![0u8; w * h * 4];
        let context = CGContext::create_bitmap_context(
            Some(out.as_mut_ptr().cast()),
            w,
            h,
            8,
            w * 4,
            &space,
            kCGImageAlphaPremultipliedLast,
        );
        let all = CGRect::new(&CGPoint::new(0., 0.), &CGSize::new(w as f64, h as f64));
        context.draw_image(all, &image);
        drop(context);
        image::RgbaImage::from_raw(w as u32, h as u32, out).ok_or("no picture")
    }
}

/// `keys` pressed in web view `web`, as the system delivers them (the capture build's `browser
/// press` on Linux; the Mac's goes through its window).
#[cfg(all(feature = "shots", target_os = "linux"))]
pub fn press_in_web_view(web: &wry::WebView, keys: &str) -> Result<(), String> {
    platform::press(web, keys)
}

/// Pages out of sight are laid out at `scale` per cent from now on, whatever the display's is (the
/// capture build's `designs scale`); 0: the display's again.
#[cfg(all(feature = "shots", windows))]
pub fn test_scale(scale: u32) {
    platform::TEST_SCALE.store(scale, std::sync::atomic::Ordering::Relaxed);
}

/// A click of the user's own at (`x`, `y`) of web view `web`, as the system delivers one (the
/// capture build's `browser click-page`).
#[cfg(feature = "shots")]
pub fn click_web_view(web: &wry::WebView, x: f64, y: f64) -> Result<(), String> {
    platform::click_at(web, x, y)
}

#[cfg(windows)]
mod platform {
    use super::{Parent, Placement};
    use std::num::NonZeroIsize;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, GetParent, HWND_TOP, IsChild, IsWindowVisible, SW_HIDE,
        SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow, WS_CHILD, WS_CLIPCHILDREN,
        WS_CLIPSIBLINGS,
    };

    /// A child window over GPUI's that clips the web view in it (Windows clips a child window's
    /// children to it).
    pub struct Clip {
        hwnd: HWND,
    }

    impl Clip {
        pub fn new(handle: raw_window_handle::RawWindowHandle) -> Option<Self> {
            let raw_window_handle::RawWindowHandle::Win32(h) = handle else {
                return None;
            };
            let parent = h.hwnd.get() as HWND;
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            // SAFETY: a plain child window of GPUI's, on its thread; destroyed in `drop`.
            let hwnd = unsafe {
                CreateWindowExW(
                    0,
                    class.as_ptr(),
                    std::ptr::null(),
                    WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                    0,
                    0,
                    0,
                    0,
                    parent,
                    std::ptr::null_mut(),
                    GetModuleHandleW(std::ptr::null()),
                    std::ptr::null(),
                )
            };
            (!hwnd.is_null()).then_some(Self { hwnd })
        }

        pub fn handle(&self) -> Parent {
            let hwnd = NonZeroIsize::new(self.hwnd as isize).expect("a window");
            Parent(raw_window_handle::RawWindowHandle::Win32(
                raw_window_handle::Win32WindowHandle::new(hwnd),
            ))
        }

        /// Frame the visible part (window px from the top left, in GPUI's logical px) and show it.
        pub fn place(&self, p: &Placement, scale: f32) {
            let at = |v: gpui_kit::Pixels| (f32::from(v) * scale).round() as i32;
            let (x, y) = (at(p.clip.origin.x), at(p.clip.origin.y));
            let (w, h) = (
                at(p.clip.origin.x + p.clip.size.width) - x,
                at(p.clip.origin.y + p.clip.size.height) - y,
            );
            // SAFETY: our own child window.
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    HWND_TOP,
                    x,
                    y,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )
            };
        }

        pub fn hide(&self) {
            // SAFETY: our own child window.
            unsafe {
                if IsWindowVisible(self.hwnd) != 0 {
                    self.give_back_held_keys();
                    ShowWindow(self.hwnd, SW_HIDE);
                }
            }
        }

        /// The keys back to GPUI's window if the page (or anything else in the container) has
        /// them, whatever the card thought: a hidden window keeps the keys, and a destroyed one
        /// leaves them with no window at all, so nothing types until something takes them.
        fn give_back_held_keys(&self) {
            // SAFETY: plain queries of our own child window and the thread's focus.
            unsafe {
                let focus = GetFocus();
                if !focus.is_null() && (focus == self.hwnd || IsChild(self.hwnd, focus) != 0) {
                    self.release_keys();
                }
            }
        }

        /// The keys back to GPUI's window.
        pub fn release_keys(&self) {
            // SAFETY: our parent, GPUI's window, on its thread.
            unsafe {
                let parent = GetParent(self.hwnd);
                if !parent.is_null() {
                    SetFocus(parent);
                }
            }
        }
    }

    impl Drop for Clip {
        fn drop(&mut self) {
            self.give_back_held_keys();
            // SAFETY: our own child window; the web view in it went first.
            unsafe { DestroyWindow(self.hwnd) };
        }
    }

    /// Whether a window inside GPUI's has the keys (a page), not GPUI's own.
    pub fn page_has_keys(window: &gpui_kit::Window) -> bool {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return false;
        };
        let RawWindowHandle::Win32(h) = handle.as_raw() else {
            return false;
        };
        let hwnd = h.hwnd.get() as HWND;
        // SAFETY: queries of the thread's focus and GPUI's own window.
        unsafe {
            let focus = GetFocus();
            !focus.is_null() && focus != hwnd && IsChild(hwnd, focus) != 0
        }
    }

    /// Who has the keys in `window`: `trek` (GPUI's window), `child` (a window inside it, a
    /// page), `other`, or `nothing`.
    #[cfg(feature = "shots")]
    pub fn keys_holder(window: &gpui_kit::Window) -> String {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return "nothing".into();
        };
        let RawWindowHandle::Win32(h) = handle.as_raw() else {
            return "nothing".into();
        };
        let hwnd = h.hwnd.get() as HWND;
        // SAFETY: queries of the thread's focus and GPUI's own window.
        unsafe {
            let focus = GetFocus();
            if focus.is_null() {
                "nothing".into()
            } else if focus == hwnd {
                "trek".into()
            } else if IsChild(hwnd, focus) != 0 {
                "child".into()
            } else {
                "other".into()
            }
        }
    }

    #[cfg(feature = "shots")]
    pub fn shots_keys(_: &gpui_kit::Window, what: &str) -> Result<(), String> {
        Err(format!("{what}: macOS only"))
    }

    /// Nothing to switch off here: WebView2 has no setting for WebRTC. The policy's `webrtc`
    /// directive and the bootstrap's removal of the constructors are what stand.
    pub fn harden(_: &wry::WebView) {}

    /// The scale pages out of sight are laid out at in a capture run, in per cent (`designs scale`);
    /// 0: the display's.
    #[cfg(feature = "shots")]
    pub static TEST_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    /// `web` at `TEST_SCALE`, as WebView2 has it on a display of that scale. False: there's none.
    #[cfg(feature = "shots")]
    pub fn aside_at_test_scale(web: &wry::WebView, width: f32, height: f32) -> bool {
        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller3;
        use windows_61::core::Interface as _;
        use wry::WebViewExtWindows as _;
        let scale = TEST_SCALE.load(std::sync::atomic::Ordering::Relaxed);
        if scale == 0 {
            return false;
        }
        let k = f64::from(scale) / 100.;
        let Ok(controller) = web.controller().cast::<ICoreWebView2Controller3>() else {
            return false;
        };
        // SAFETY: COM calls on the view's own thread.
        let set = unsafe {
            controller
                .SetShouldDetectMonitorScaleChanges(false)
                .and_then(|()| controller.SetRasterizationScale(k))
        };
        set.is_ok()
            && web
                .set_bounds(wry::Rect {
                    position: wry::dpi::PhysicalPosition::new(0, 0).into(),
                    size: wry::dpi::PhysicalSize::new(
                        (f64::from(width) * k).round() as u32,
                        (f64::from(height) * k).round() as u32,
                    )
                    .into(),
                })
                .is_ok()
    }

    /// The arguments of the engine that runs frames' pages with no host allowed: no name or
    /// address leads anywhere, what is sent goes to a proxy that isn't there (this computer's own
    /// servers too), and WebRTC has no way of its own past it. The first is wry's own default,
    /// which arguments of ours replace.
    pub const SHUT: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
        --host-resolver-rules=\"MAP * ~NOTFOUND\" --proxy-server=http://127.0.0.1:9 \
        --proxy-bypass-list=<-loopback> --dns-prefetch-disable --disable-background-networking \
        --force-webrtc-ip-handling-policy=disable_non_proxied_udp \
        --webrtc-ip-handling-policy=disable_non_proxied_udp";

    /// A frame's page has no word with Trek (no messages, no objects of Trek's), puts up no
    /// dialogs, opens no apps, is offered nothing the user typed elsewhere, and is refused whatever
    /// it asks for. A WebView2 that can't do all of it runs no page.
    pub fn harden_page(web: &wry::WebView) -> Result<(), String> {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_PERMISSION_STATE_DENY, ICoreWebView2_18, ICoreWebView2Settings4,
        };
        use webview2_com::{
            LaunchingExternalUriSchemeEventHandler, PermissionRequestedEventHandler,
        };
        use windows_61::core::{Interface as _, Result as Done};
        use wry::WebViewExtWindows as _;
        let webview = web.webview();
        let mut token = 0;
        // SAFETY: COM calls on the view's own thread, which WebView2 calls the handlers back on.
        let mut shut = || -> Done<()> {
            unsafe {
                let settings = webview.Settings()?;
                settings.SetIsWebMessageEnabled(false)?;
                settings.SetAreHostObjectsAllowed(false)?;
                settings.SetAreDefaultScriptDialogsEnabled(false)?;
                let filling = settings.cast::<ICoreWebView2Settings4>()?;
                filling.SetIsGeneralAutofillEnabled(false)?;
                filling.SetIsPasswordAutosaveEnabled(false)?;
                webview.add_PermissionRequested(
                    &PermissionRequestedEventHandler::create(Box::new(|_, args| match args {
                        Some(args) => args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY),
                        None => Ok(()),
                    })),
                    &mut token,
                )?;
                (webview.cast::<ICoreWebView2_18>()?).add_LaunchingExternalUriScheme(
                    &LaunchingExternalUriSchemeEventHandler::create(Box::new(
                        |_, args| match args {
                            Some(args) => args.SetCancel(true),
                            None => Ok(()),
                        },
                    )),
                    &mut token,
                )
            }
        };
        shut().map_err(|why| format!("WebView2 can’t hold a page here: {why}"))
    }

    /// Report the page's process ending.
    pub fn watch_end(web: &wry::WebView, events: async_channel::Sender<super::Event>) {
        use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_PROCESS_FAILED_KIND;
        use webview2_com::ProcessFailedEventHandler;
        use wry::WebViewExtWindows as _;
        let mut token = 0;
        // SAFETY: as `harden_page`.
        unsafe {
            let _ = web.webview().add_ProcessFailed(
                &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                    args.ProcessFailedKind(&mut kind)?;
                    // The browser's process (0) takes the page with it; the page's own is 1.
                    if kind.0 <= 1 {
                        let _ = events.try_send(super::Event::Ended);
                    }
                    Ok(())
                })),
                &mut token,
            );
        }
    }

    /// Esc is Trek's: WebView2 asks here before it hands the page the key.
    pub fn watch_escape(web: &wry::WebView, events: async_channel::Sender<super::Event>) {
        use webview2_com::AcceleratorKeyPressedEventHandler;
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
        };
        use wry::WebViewExtWindows as _;
        const ESCAPE: u32 = 0x1B;
        let mut token = 0;
        // SAFETY: as `harden_page`.
        unsafe {
            let _ = web.controller().add_AcceleratorKeyPressed(
                &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    let (mut key, mut kind) = (0, COREWEBVIEW2_KEY_EVENT_KIND::default());
                    args.VirtualKey(&mut key)?;
                    args.KeyEventKind(&mut kind)?;
                    if key == ESCAPE {
                        args.SetHandled(true)?;
                        if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN {
                            let _ = events.try_send(super::Event::Escape);
                        }
                    }
                    Ok(())
                })),
                &mut token,
            );
        }
    }

    /// Report what the page asks to open, with what WebView2 says of a user gesture: a new
    /// window (`NewWindowRequested`; never made, whoever else hears the event) and a navigation
    /// away from the document at `origin` (`NavigationStarting`; cancelled here as wry's own
    /// handler cancels it).
    pub fn watch(web: &wry::WebView, origin: String, events: async_channel::Sender<super::Event>) {
        use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_PROCESS_FAILED_KIND;
        use webview2_com::{
            NavigationStartingEventHandler, NewWindowRequestedEventHandler,
            ProcessFailedEventHandler,
        };
        use windows_61::core::{BOOL, PWSTR};
        use wry::WebViewExtWindows as _;
        fn text(get: impl FnOnce(*mut PWSTR) -> windows_61::core::Result<()>) -> String {
            let mut s = PWSTR::null();
            match get(&mut s) {
                Ok(()) => webview2_com::take_pwstr(s),
                Err(_) => String::new(),
            }
        }
        let webview = web.webview();
        let mut token = 0;
        let (opened, away, ended) = (events.clone(), events.clone(), events);
        // SAFETY: COM calls on the view's own thread, which WebView2 calls the handlers back
        // on; the arguments are each event's own.
        unsafe {
            let _ = webview.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    let _ = args.SetHandled(true);
                    let mut user = BOOL::default();
                    let said = args.IsUserInitiated(&mut user).is_ok();
                    let url = text(|p| args.Uri(p));
                    let _ = opened.try_send(super::Event::Wants {
                        url,
                        engine: Some(said && user.as_bool()),
                    });
                    Ok(())
                })),
                &mut token,
            );
            let _ = webview.add_ProcessFailed(
                &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                    args.ProcessFailedKind(&mut kind)?;
                    // The page's own process exited. One that only stopped responding (2) may be
                    // hard at work, and its page isn't taken from it.
                    if kind.0 == 1 {
                        let _ = ended.try_send(super::Event::Ended);
                    }
                    Ok(())
                })),
                &mut token,
            );
            let _ = webview.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    let url = text(|p| args.Uri(p));
                    if trek_core::artifact::navigation_allowed(&url, &origin) {
                        return Ok(());
                    }
                    let _ = args.SetCancel(true);
                    let mut user = BOOL::default();
                    let said = args.IsUserInitiated(&mut user).is_ok();
                    let _ = away.try_send(super::Event::Wants {
                        url,
                        engine: Some(said && user.as_bool()),
                    });
                    Ok(())
                })),
                &mut token,
            );
        }
    }

    /// A click of the user's own at (`x`, `y`) of the page (CSS px from its top left): WebView2
    /// takes it as the mouse's, in a frame too.
    #[cfg(feature = "shots")]
    pub fn click_at(web: &wry::WebView, x: f64, y: f64) -> Result<(), String> {
        use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
        use windows_61::core::{HSTRING, w};
        use wry::WebViewExtWindows as _;
        for kind in ["mousePressed", "mouseReleased"] {
            let click = serde_json::json!({
                "type": kind, "x": x, "y": y, "button": "left", "clickCount": 1
            });
            let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
            // SAFETY: a COM call on the view's own thread.
            unsafe {
                web.webview().CallDevToolsProtocolMethod(
                    w!("Input.dispatchMouseEvent"),
                    &HSTRING::from(click.to_string()),
                    &done,
                )
            }
            .map_err(|e| e.message())?;
        }
        Ok(())
    }

    /// The page as WebView2 draws it (CapturePreview): a PNG.
    pub fn snapshot(
        web: &wry::WebView,
    ) -> Option<async_channel::Receiver<Result<Vec<u8>, String>>> {
        Some(crate::panels::browser::capture_png(web))
    }

    /// The view as pixels.
    pub fn picture(
        web: &wry::WebView,
    ) -> Option<async_channel::Receiver<Result<image::RgbaImage, String>>> {
        let (tx, rx) = async_channel::bounded(1);
        let taken = snapshot(web)?;
        std::thread::spawn(move || {
            let png = taken.recv_blocking().unwrap_or_else(|e| Err(e.to_string()));
            let _ = tx.try_send(png.and_then(|png| {
                let picture = image::load_from_memory(&png).map_err(|e| e.to_string())?;
                Ok(picture.into_rgba8())
            }));
        });
        Some(rx)
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::{Parent, Placement};
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xproto::{
        ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, InputFocus, WindowClass,
    };
    use x11rb::rust_connection::RustConnection;

    /// An X11 child window over GPUI's that clips the web view in it (X clips a child window's
    /// children to it), as Windows' child window does. Made on a connection of its own, which
    /// lives as long as it: X destroys a client's windows when its connection closes.
    pub struct Clip {
        conn: RustConnection,
        window: u32,
        parent: u32,
    }

    impl Clip {
        pub fn new(handle: raw_window_handle::RawWindowHandle) -> Option<Self> {
            let raw_window_handle::RawWindowHandle::Xlib(h) =
                crate::linux_gtk::web_view_parent(handle)?
            else {
                return None;
            };
            let parent = u32::try_from(h.window).ok()?;
            let (conn, _) = x11rb::connect(None).ok()?;
            // GPUI's window may be 32 bits deep (see-through): the child takes its depth, visual
            // and colormap, or X refuses it.
            let attrs = conn.get_window_attributes(parent).ok()?.reply().ok()?;
            let depth = conn.get_geometry(parent).ok()?.reply().ok()?.depth;
            let window = conn.generate_id().ok()?;
            conn.create_window(
                depth,
                window,
                parent,
                0,
                0,
                1,
                1,
                0,
                WindowClass::INPUT_OUTPUT,
                attrs.visual,
                &CreateWindowAux::new()
                    .colormap(attrs.colormap)
                    .border_pixel(0)
                    .background_pixel(0),
            )
            .ok()?;
            // A round trip, so the server has made it before wry (on GTK's connection) puts the
            // web view's window inside it.
            conn.get_input_focus().ok()?.reply().ok()?;
            Some(Self {
                conn,
                window,
                parent,
            })
        }

        pub fn handle(&self) -> Parent {
            Parent(raw_window_handle::RawWindowHandle::Xlib(
                raw_window_handle::XlibWindowHandle::new(std::ffi::c_ulong::from(self.window)),
            ))
        }

        /// Frame the visible part (window px from the top left, in GPUI's logical px) and show it.
        pub fn place(&self, p: &Placement, scale: f32) {
            let at = |v: gpui_kit::Pixels| (f32::from(v) * scale).round() as i32;
            let (x, y) = (at(p.clip.origin.x), at(p.clip.origin.y));
            let (w, h) = (
                at(p.clip.origin.x + p.clip.size.width) - x,
                at(p.clip.origin.y + p.clip.size.height) - y,
            );
            let _ = self.conn.configure_window(
                self.window,
                &ConfigureWindowAux::new()
                    .x(x)
                    .y(y)
                    .width(w.max(1) as u32)
                    .height(h.max(1) as u32)
                    .stack_mode(x11rb::protocol::xproto::StackMode::ABOVE),
            );
            let _ = self.conn.map_window(self.window);
            let _ = self.conn.flush();
        }

        pub fn hide(&self) {
            let _ = self.conn.unmap_window(self.window);
            let _ = self.conn.flush();
        }

        /// The keys back to GPUI's window.
        pub fn release_keys(&self) {
            let _ = self
                .conn
                .set_input_focus(InputFocus::PARENT, self.parent, x11rb::CURRENT_TIME);
            let _ = self.conn.flush();
        }
    }

    impl Drop for Clip {
        fn drop(&mut self) {
            let _ = self.conn.destroy_window(self.window);
            let _ = self.conn.flush();
        }
    }

    pub fn page_has_keys(_: &gpui_kit::Window) -> bool {
        false
    }

    /// How many of the display's pixels GTK takes for one of the view's points.
    pub fn engine_scale(web: &wry::WebView) -> f32 {
        use gtk::prelude::WidgetExt as _;
        wry::WebViewExtUnix::webview(web).scale_factor().max(1) as f32
    }

    /// What a page's view does without that no policy directive stops in WebKit, by WebKit's own
    /// name for each switch (as on the Mac): WebRTC, and `<link rel="preconnect">` and its kin.
    const OFF: &[&str] = &[
        "PeerConnectionEnabled",
        "LinkPreconnect",
        "LinkPreconnectEarlyHintsEnabled",
        "LinkPrefetchEnabled",
        "SpeculationRulesPrefetchEnabled",
    ];

    /// What a frame's page is without besides, as on the Mac.
    const PAGE_OFF: &[&str] = &[
        "MediaDevicesEnabled",
        "ScreenCaptureEnabled",
        "SpeechRecognitionEnabled",
        "GeolocationAPIEnabled",
        "NotificationsEnabled",
        "WebAuthenticationEnabled",
        "WebShareEnabled",
        "ServiceWorkersEnabled",
        "StorageAccessAPIEnabled",
        "ScreenWakeLockAPIEnabled",
        "LargeImageAsyncDecodingEnabled",
        "AnimatedImageAsyncDecodingEnabled",
    ];

    /// A frame's page is without all that, has no word with Trek (wry hears every page's
    /// messages, whether or not anyone wants them), puts up no windows of the system's (a dialog,
    /// a file to choose, paper, a note), and is refused whatever it asks for.
    pub fn harden_page(web: &wry::WebView) -> Result<(), String> {
        use webkit2gtk::{
            FileChooserRequestExt as _, PermissionRequestExt as _, SettingsExt as _,
            UserContentManagerExt as _, WebViewExt as _,
        };
        harden(web);
        let view = wry::WebViewExtUnix::webview(web);
        let (Some(settings), Some(manager)) = (view.settings(), view.user_content_manager()) else {
            return Err("WebKitGTK can’t hold a page here.".into());
        };
        settings.set_enable_media_stream(false);
        settings.set_enable_fullscreen(false);
        settings.set_javascript_can_access_clipboard(false);
        let off = features_off(&settings, PAGE_OFF);
        for name in PAGE_OFF.iter().filter(|n| !off.iter().any(|o| o == *n)) {
            tracing::info!("frame page: this WebKitGTK has no switch named {name}");
        }
        manager.unregister_script_message_handler("ipc");
        view.connect_permission_request(|_, request| {
            request.deny();
            true
        });
        view.connect_script_dialog(|_, _| true);
        view.connect_print(|_, _| true);
        view.connect_show_notification(|_, _| true);
        view.connect_run_file_chooser(|_, request| {
            request.cancel();
            true
        });
        Ok(())
    }

    /// Whether WebKitGTK can run a page in its sandbox here: looked at as WebKitGTK looks for it,
    /// because it ends the whole app when it can't, and once it can not again. Without it a page's
    /// process would have the user's own rights, so none is run.
    pub fn sandbox_starts() -> Result<(), String> {
        use super::super::down;
        static STARTS: std::sync::OnceLock<()> = std::sync::OnceLock::new();
        if STARTS.get().is_some() {
            return Ok(());
        }
        // In these WebKitGTK leaves its own sandbox off.
        let boxed = ["/.dockerenv", "/run/.containerenv", "/.flatpak-info"]
            .iter()
            .any(|p| std::path::Path::new(p).exists());
        let there = std::path::Path::new("/usr/bin/xdg-dbus-proxy").exists();
        let made = std::process::Command::new("/usr/bin/bwrap")
            .args(["--unshare-all", "--ro-bind", "/", "/", "--proc", "/proc"])
            .args(["--dev", "/dev", "/usr/bin/true"])
            .stdin(std::process::Stdio::null())
            .output();
        let made = made.is_ok_and(|o| o.status.success());
        tracing::info!("frame page: sandbox boxed={boxed} proxy={there} made={made}");
        if boxed {
            return Err(down::BOXED.into());
        }
        if !(there && made) {
            return Err(down::NO_SANDBOX.into());
        }
        let _ = STARTS.set(());
        Ok(())
    }

    /// Esc is Trek's: GTK asks here before the page is handed the key.
    pub fn watch_escape(web: &wry::WebView, events: async_channel::Sender<super::Event>) {
        use gtk::prelude::WidgetExt as _;
        use wry::WebViewExtUnix as _;
        let view = web.webview();
        view.connect_key_press_event(move |_, key| {
            if key.keyval() != gtk::gdk::keys::constants::Escape {
                return gtk::glib::Propagation::Proceed;
            }
            let _ = events.try_send(super::Event::Escape);
            gtk::glib::Propagation::Stop
        });
    }

    /// No WebRTC in a page's view, no window a script opens by itself (both WebKitGTK's
    /// defaults, set here so they don't depend on it), no DNS prefetching, and `OFF` switched
    /// off where this WebKitGTK has its feature switches.
    pub fn harden(web: &wry::WebView) {
        use webkit2gtk::{SettingsExt as _, WebViewExt as _};
        use wry::WebViewExtUnix as _;
        let Some(settings) = web.webview().settings() else {
            return;
        };
        settings.set_enable_webrtc(false);
        settings.set_javascript_can_open_windows_automatically(false);
        settings.set_enable_dns_prefetching(false);
        let off = features_off(&settings, OFF);
        for name in OFF.iter().skip(1).filter(|n| !off.iter().any(|o| o == *n)) {
            tracing::warn!("artifact: this WebKitGTK has no switch named {name}");
        }
    }

    /// Switch `names` off in `settings` through WebKitGTK's feature list (2.42 and later), and
    /// say which were found. The bindings Trek builds with stop at 2.40, so the six functions
    /// are looked up in the running library by name: an older WebKitGTK has none of them, and
    /// nothing is called.
    fn features_off(settings: &webkit2gtk::Settings, names: &[&str]) -> Vec<String> {
        use gtk::glib::object::ObjectType as _;
        use std::ffi::{CStr, c_char, c_int, c_void};
        /// The function named `name` in the running process, as a pointer to cast.
        fn find(name: &CStr) -> Option<*mut c_void> {
            // SAFETY: a lookup by name among the libraries already loaded; no call is made.
            let found = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
            (!found.is_null()).then_some(found)
        }
        type All = unsafe extern "C" fn() -> *mut c_void;
        type Length = unsafe extern "C" fn(*mut c_void) -> usize;
        type Get = unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void;
        type Identifier = unsafe extern "C" fn(*mut c_void) -> *const c_char;
        type Set = unsafe extern "C" fn(*mut c_void, *mut c_void, c_int);
        type Unref = unsafe extern "C" fn(*mut c_void);
        let (Some(all), Some(length), Some(get), Some(identifier), Some(set), Some(unref)) = (
            find(c"webkit_settings_get_all_features"),
            find(c"webkit_feature_list_get_length"),
            find(c"webkit_feature_list_get"),
            find(c"webkit_feature_get_identifier"),
            find(c"webkit_settings_set_feature_enabled"),
            find(c"webkit_feature_list_unref"),
        ) else {
            return Vec::new();
        };
        let mut off = Vec::new();
        // SAFETY: WebKitGTK's own functions, found by their documented names and called with
        // their documented signatures (`WebKitFeatureList* webkit_settings_get_all_features(void)`,
        // `gsize webkit_feature_list_get_length(WebKitFeatureList*)`, `WebKitFeature*
        // webkit_feature_list_get(WebKitFeatureList*, gsize)`, `const char*
        // webkit_feature_get_identifier(WebKitFeature*)`, `void
        // webkit_settings_set_feature_enabled(WebKitSettings*, WebKitFeature*, gboolean)`, `void
        // webkit_feature_list_unref(WebKitFeatureList*)`), on GTK's thread, with the view's own
        // settings; the list is held until the loop is done, and each name is copied out.
        unsafe {
            let all: All = std::mem::transmute(all);
            let length: Length = std::mem::transmute(length);
            let get: Get = std::mem::transmute(get);
            let identifier: Identifier = std::mem::transmute(identifier);
            let set: Set = std::mem::transmute(set);
            let unref: Unref = std::mem::transmute(unref);
            let list = all();
            if list.is_null() {
                return off;
            }
            for i in 0..length(list) {
                let feature = get(list, i);
                if feature.is_null() {
                    continue;
                }
                let name = identifier(feature);
                if name.is_null() {
                    continue;
                }
                let name = CStr::from_ptr(name).to_string_lossy().into_owned();
                if names.contains(&name.as_str()) {
                    set(settings.as_ptr().cast(), feature, 0);
                    off.push(name);
                }
            }
            unref(list);
        }
        off
    }

    /// Report the page's process ending.
    pub fn watch_end(web: &wry::WebView, events: async_channel::Sender<super::Event>) {
        use webkit2gtk::WebViewExt as _;
        use wry::WebViewExtUnix as _;
        web.webview().connect_web_process_terminated(move |_, _| {
            let _ = events.try_send(super::Event::Ended);
        });
    }

    /// Note when GTK hands the page's view a mouse button: the system's own events, which
    /// nothing a page runs can make. Keys aren't clicks (as on the Mac): the page's own script
    /// could spend one on an address the key had nothing to do with.
    pub fn watch_clicks(
        web: &wry::WebView,
    ) -> std::rc::Rc<std::cell::Cell<Option<std::time::Instant>>> {
        use gtk::prelude::WidgetExt as _;
        use wry::WebViewExtUnix as _;
        let clicked = std::rc::Rc::new(std::cell::Cell::new(None));
        let view = web.webview();
        let (down, up) = (clicked.clone(), clicked.clone());
        view.connect_button_press_event(move |_, _| {
            down.set(Some(std::time::Instant::now()));
            gtk::glib::Propagation::Proceed
        });
        view.connect_button_release_event(move |_, _| {
            up.set(Some(std::time::Instant::now()));
            gtk::glib::Propagation::Proceed
        });
        clicked
    }

    /// Press and let go of `keys` (`a`, `cmd-a`: Ctrl here) in `web`, as GTK hands the view the X
    /// server's.
    #[cfg(feature = "shots")]
    pub fn press(web: &wry::WebView, keys: &str) -> Result<(), String> {
        use gtk::gdk::{self, ffi, glib::translate::ToGlibPtr as _, prelude::*};
        use gtk::prelude::WidgetExt as _;
        use wry::WebViewExtUnix as _;
        let view = web.webview();
        let window = view.window().ok_or("the page has no window")?;
        let display = gdk::Display::default().ok_or("no display")?;
        let keyboard = display
            .default_seat()
            .and_then(|s| s.keyboard())
            .ok_or("no keyboard")?;
        let (held, key) = match keys.rsplit_once('-') {
            None => (0, keys),
            Some(("cmd" | "ctrl", key)) => (ffi::GDK_CONTROL_MASK, key),
            Some(_) => return Err(format!("press: no such keys {keys:?}")),
        };
        let mut letters = key.chars();
        let (Some(letter), None) = (letters.next(), letters.next()) else {
            return Err(format!("press: no such key {key:?}"));
        };
        // SAFETY: takes a character, gives a number.
        let value = unsafe { ffi::gdk_unicode_to_keyval(letter as u32) };
        let on_board = gdk::Keymap::for_display(&display)
            .and_then(|map| map.entries_for_keyval(value).into_iter().next())
            .ok_or_else(|| format!("press: no key for {key:?}"))?;
        view.grab_focus();
        for (kind, held) in [(ffi::GDK_KEY_PRESS, held), (ffi::GDK_KEY_RELEASE, held)] {
            // SAFETY: as `click_at`, with a key event's fields.
            unsafe {
                let event = ffi::gdk_event_new(kind);
                let pressed = &mut (*event).key;
                pressed.window = window.to_glib_full();
                pressed.time = ffi::GDK_CURRENT_TIME as u32;
                pressed.state = held;
                pressed.keyval = value;
                pressed.hardware_keycode = on_board.keycode() as u16;
                pressed.group = on_board.group() as u8;
                ffi::gdk_event_set_device(event, keyboard.to_glib_none().0);
                let widget: &gtk::Widget = view.upcast_ref();
                gtk::ffi::gtk_widget_event(widget.to_glib_none().0, event);
                ffi::gdk_event_free(event);
            }
        }
        Ok(())
    }

    /// A press and a release of the first button, as GTK hands the view the X server's.
    #[cfg(feature = "shots")]
    pub fn click_at(web: &wry::WebView, x: f64, y: f64) -> Result<(), String> {
        use gtk::gdk::{self, ffi, glib::translate::ToGlibPtr as _, prelude::*};
        use gtk::prelude::WidgetExt as _;
        use wry::WebViewExtUnix as _;
        let window = web.webview().window().ok_or("the page has no window")?;
        let pointer = gdk::Display::default()
            .and_then(|d| d.default_seat())
            .and_then(|s| s.pointer())
            .ok_or("no pointer")?;
        let (_, left, top) = window.origin();
        for (kind, held) in [
            (ffi::GDK_BUTTON_PRESS, 0),
            (ffi::GDK_BUTTON_RELEASE, ffi::GDK_BUTTON1_MASK),
        ] {
            // SAFETY: on GTK's thread; the event is GDK's own, its button fields are the ones its
            // kind has, and `gdk_event_free` lets go of the reference it takes to the window.
            unsafe {
                let event = ffi::gdk_event_new(kind);
                let button = &mut (*event).button;
                button.window = window.to_glib_full();
                button.time = ffi::GDK_CURRENT_TIME as u32;
                (button.x, button.y) = (x, y);
                (button.x_root, button.y_root) = (x + f64::from(left), y + f64::from(top));
                button.state = held;
                button.button = 1;
                ffi::gdk_event_set_device(event, pointer.to_glib_none().0);
                gtk::ffi::gtk_main_do_event(event);
                ffi::gdk_event_free(event);
            }
        }
        Ok(())
    }

    #[cfg(feature = "shots")]
    pub fn keys_holder(_: &gpui_kit::Window) -> String {
        "trek".into()
    }

    #[cfg(feature = "shots")]
    pub fn shots_keys(_: &gpui_kit::Window, what: &str) -> Result<(), String> {
        Err(format!("{what}: macOS only"))
    }

    pub fn snapshot(_: &wry::WebView) -> Option<async_channel::Receiver<Result<Vec<u8>, String>>> {
        None
    }

    /// The view as pixels.
    pub fn picture(
        web: &wry::WebView,
    ) -> Option<async_channel::Receiver<Result<image::RgbaImage, String>>> {
        Some(crate::panels::browser::capture_pixels(web))
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod platform {
    use super::{Parent, Placement};

    pub struct Clip;

    impl Clip {
        pub fn new(_: raw_window_handle::RawWindowHandle) -> Option<Self> {
            None
        }
        pub fn handle(&self) -> Parent {
            unreachable!("no container is made here")
        }
        pub fn place(&self, _: &Placement, _: f32) {}
        pub fn hide(&self) {}
        pub fn release_keys(&self) {}
    }

    pub fn page_has_keys(_: &gpui_kit::Window) -> bool {
        false
    }

    pub fn harden(_: &wry::WebView) {}

    pub fn harden_page(_: &wry::WebView) -> Result<(), String> {
        Err("pages can’t be run here.".into())
    }

    #[cfg(feature = "shots")]
    pub fn click_at(_: &wry::WebView, _: f64, _: f64) -> Result<(), String> {
        Err("click-page: not on this system".into())
    }

    #[cfg(feature = "shots")]
    pub fn keys_holder(_: &gpui_kit::Window) -> String {
        "trek".into()
    }

    #[cfg(feature = "shots")]
    pub fn shots_keys(_: &gpui_kit::Window, what: &str) -> Result<(), String> {
        Err(format!("{what}: macOS only"))
    }

    pub fn snapshot(_: &wry::WebView) -> Option<async_channel::Receiver<Result<Vec<u8>, String>>> {
        None
    }
}

#[cfg(all(test, target_os = "macos"))]
mod delegate_tests {
    use super::{Event, platform::Ending};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
    use objc2::{AnyThread as _, ClassType as _, DefinedClass as _, define_class, msg_send, sel};
    use std::cell::Cell;

    define_class!(
        // SAFETY: NSObject has no subclassing requirements.
        #[unsafe(super(NSObject))]
        #[name = "TrekTestSharedNavigationDelegate"]
        #[ivars = Cell<usize>]
        /// A delegate as wry's is: one class for every view, with no word for a process ending.
        struct Shared;

        impl Shared {
            #[unsafe(method(webView:didFinishNavigation:))]
            fn finished(&self, _view: *mut AnyObject, _navigation: *mut AnyObject) {
                self.ivars().set(self.ivars().get() + 1);
            }
        }

        unsafe impl NSObjectProtocol for Shared {}
    );

    /// A page's delegate hears its process end and passes everything else on, and the class it
    /// stands in front of is left as it was: WebKit loads a page again by itself only if its
    /// delegate's class has no such method, and every other view shares wry's.
    #[test]
    fn a_pages_end_is_heard_without_touching_the_class_other_views_share() {
        let ends = sel!(webViewWebContentProcessDidTerminate:);
        let shared = Shared::alloc().set_ivars(Cell::new(0));
        // SAFETY: NSObject's `init`.
        let shared: Retained<Shared> = unsafe { msg_send![super(shared), init] };
        let (tx, rx) = async_channel::unbounded();
        // SAFETY: an instance of a class of this module's is an object.
        let inner: Retained<AnyObject> = unsafe { Retained::cast_unchecked(shared.clone()) };
        let ending = Ending::new(inner, tx);

        assert!(ending.respondsToSelector(ends));
        assert!(ending.respondsToSelector(sel!(webView:didFinishNavigation:)));
        assert!(!ending.respondsToSelector(sel!(webView:didCommitNavigation:)));
        let none: *mut AnyObject = std::ptr::null_mut();
        // SAFETY: both take objects, which may be nil here, and return nothing.
        unsafe {
            let _: () = msg_send![&*ending, webView: none, didFinishNavigation: none];
            let _: () = msg_send![&*ending, webViewWebContentProcessDidTerminate: none];
        }
        assert_eq!(shared.ivars().get(), 1);
        assert!(matches!(rx.try_recv(), Ok(Event::Ended)));

        assert!(!shared.respondsToSelector(ends));
        assert!(!Shared::class().responds_to(ends));
    }
}

#[cfg(test)]
mod tests {
    use super::respond;

    #[test]
    fn the_document_is_served_at_its_root_with_the_csp_and_nothing_else_is() {
        let page = respond(
            "<p>hi</p>",
            &trek_core::artifact::net::page_csp(&[]),
            "",
            None,
            "/",
            None,
        );
        assert_eq!(page.status(), 200);
        assert_eq!(
            page.headers()["content-security-policy"],
            &trek_core::artifact::net::page_csp(&[])
        );
        assert_eq!(page.headers()["content-type"], "text/html; charset=utf-8");
        assert_eq!(page.headers()["cache-control"], "no-store");
        assert_eq!(&page.body()[..], b"<p>hi</p>");
        for other in [
            "/favicon.ico",
            "/../../etc/passwd",
            "/x.js",
            "/_trek/katex/../../secret",
            "/_trek/katex/fonts/../katex.min.js",
            "/_trek/katex/nothing.js",
        ] {
            let r = respond(
                "<p>hi</p>",
                &trek_core::artifact::net::page_csp(&[]),
                "",
                None,
                other,
                None,
            );
            assert_eq!(r.status(), 404, "{other}");
            assert!(r.body().is_empty());
        }
    }

    #[test]
    fn the_bundled_katex_is_served_from_the_documents_own_origin() {
        let path = |rel: &str| format!("{}{rel}", trek_core::artifact::KATEX_PATH);
        for (rel, kind) in [
            ("katex.min.js", "text/javascript"),
            ("auto-render.min.js", "text/javascript"),
            ("katex.min.css", "text/css"),
            ("fonts/KaTeX_Main-Regular.woff2", "font/woff2"),
        ] {
            let r = respond(
                "<p>hi</p>",
                &trek_core::artifact::net::study_csp(&[]),
                "",
                None,
                &path(rel),
                None,
            );
            assert_eq!(r.status(), 200, "{rel}");
            assert!(r.body().len() > 1000, "{rel}");
            assert_eq!(r.headers()["content-type"], kind);
        }
    }

    #[test]
    fn a_notes_video_is_served_in_pieces_at_its_path_and_nothing_else() {
        let file = std::env::temp_dir().join(format!("trek-media-{}.mp4", std::process::id()));
        std::fs::write(&file, (0..=255u8).collect::<Vec<u8>>()).unwrap();
        let csp = trek_core::artifact::VIDEO_CSP;
        let media = trek_core::artifact::MEDIA_PATH;
        let part = respond("<video>", csp, "", Some(&file), media, Some("bytes=10-19"));
        assert_eq!(part.status(), 206);
        assert_eq!(&part.body()[..], &(10..20u8).collect::<Vec<u8>>()[..]);
        assert_eq!(part.headers()["content-range"], "bytes 10-19/256");
        assert_eq!(part.headers()["content-type"], "video/mp4");
        assert_eq!(
            respond("<video>", csp, "", Some(&file), media, None).status(),
            200
        );
        // The page carries the video policy; another path, or a document with no file, is a 404.
        assert_eq!(
            respond("<video>", csp, "", Some(&file), "/", None).headers()["content-security-policy"],
            csp
        );
        assert_eq!(
            respond("<video>", csp, "", Some(&file), "/other.mp4", None).status(),
            404
        );
        assert_eq!(
            respond(
                "<p>hi</p>",
                &trek_core::artifact::net::page_csp(&[]),
                "",
                None,
                media,
                Some("bytes=0-1")
            )
            .status(),
            404
        );
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn pictures_are_handed_on_as_bgra() {
        let mut png = Vec::new();
        let picture =
            image::RgbaImage::from_raw(2, 1, vec![10, 20, 30, 255, 1, 2, 3, 128]).unwrap();
        picture
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let shot = super::decode(&png).unwrap();
        assert_eq!((shot.width, shot.height), (2, 1));
        assert_eq!(shot.bgra, vec![30, 20, 10, 255, 3, 2, 1, 128]);
    }
}
