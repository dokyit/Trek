//! Frames that are pages: the picture made from one, and the page itself, running.
//!
//! On the board a page is its picture, like every other frame. It runs twice only: for a moment
//! out of sight, when its picture is made (`still`), and while its frame is open (`Live`). A page
//! is someone else's code; what holds it is in `artifact::native` (`NativeSurface::page`) and
//! `trek_core::designs::page`.

use super::said_by;
use crate::artifact::down::{self, Down};
use crate::artifact::native::{Event, NativeSurface, PageSpec, SiteSpec};
use crate::artifact::weight;
use gpui_kit::*;
use image::RgbaImage;
use std::rc::Rc;
use std::time::{Duration, Instant};
use trek_core::designs::faults::{FAULTS_JS, Faults};
use trek_core::designs::page::Files;
use trek_core::designs::still::{BARE_JS, KEEP_JS, STILL_JS};
use trek_core::designs::style::{LEARN_JS, Measured};
use trek_i18n::{Said, said, t};

/// The window a page is first laid out in is this tall.
pub const TALL: f32 = 900.;
/// A page is pictured this many points long at most.
const LONGEST: f32 = 12_000.;
/// How long a page has, from start to picture. One that never ends is stopped here.
pub const LIMIT: Duration = Duration::from_secs(10);
/// How long its fonts and pictures are waited for: without them it's drawn as it is.
const FILLS: Duration = Duration::from_secs(3);
const LOOKS: Duration = Duration::from_millis(15);

/// Whether the page has what it draws with, and how large it is.
const STATE_JS: &str = "(() => { const d = document, b = d.body; return JSON.stringify({ \
    full: d.fonts.status === 'loaded' && [...d.images].every((i) => i.complete \
      || (i.loading === 'lazy' && i.getBoundingClientRect().top > innerHeight)), \
    tall: innerHeight, scale: devicePixelRatio, drawn: !!globalThis.__trekDrawn, \
    long: Math.max(d.documentElement.scrollHeight, b ? b.scrollHeight : 0) }); })()";

/// In a window as tall as the page: what grew with it goes back to the height it had, and what
/// moves is where it ends up. Then the frame after next.
const SETTLE_JS: &str = "(() => { for (const [e, tall] of globalThis.__trekTall || []) \
      if (tall && e.offsetHeight > tall + 1) { const s = e.style; \
        s.setProperty('box-sizing', 'border-box', 'important'); \
        s.setProperty('min-height', '0', 'important'); s.setProperty('height', tall + 'px', 'important'); } \
    for (const a of document.getAnimations()) { try { a.finish(); } catch { a.pause(); } } \
    requestAnimationFrame(() => requestAnimationFrame(() => { globalThis.__trekDrawn = 1; })); \
    return '1'; })()";

/// How long a real site's page has, all in all, and until it has loaded. One that loads for ever,
/// as many do, is taken as it is then: what's waited for below comes to 30 s, and its picture takes
/// a few more.
const SITE: Duration = Duration::from_secs(40);
const SITE_LOADS: Duration = Duration::from_secs(12);
/// How long its pictures and fonts are waited for, and how much of it is pictured: a few are
/// looked at at a time.
const SITE_FILLS: Duration = Duration::from_secs(5);
/// As much as of a page an agent drew. On a very sharp display it's less: `longest`.
const SITE_LONGEST: f32 = 12_000.;
/// How long what moves on it has to come to rest.
const SITE_STILLS: Duration = Duration::from_secs(3);

/// Whether there's anything on the page yet: many draw themselves once they've loaded.
const THERE_JS: &str = "(() => { const b = document.body; return location.protocol.startsWith('http') && b \
    && (b.innerText.trim().length > 40 || document.images.length > 1) ? '1' : ''; })()";

/// What asks about cookies stands in front of the page and isn't it.
const QUIET_JS: &str = "(() => { const named = /cookie|consent|gdpr|onetrust|didomi|usercentrics|cmp-/i; \
    for (const e of document.querySelectorAll('body *')) { \
      const at = getComputedStyle(e).position; if (at !== 'fixed' && at !== 'sticky') continue; \
      const words = (e.innerText || '').slice(0, 2000); \
      const says = [e.id, e.getAttribute('class'), e.getAttribute('aria-label')].join(' '); \
      const asks = /cookie/i.test(words) && words.length < 1600 && !e.querySelector('nav') \
        && e.querySelector('button, a, [role=button]'); \
      if (named.test(says) || asks) e.style.setProperty('display', 'none', 'important'); } \
    for (const e of [document.documentElement, document.body]) \
      if (getComputedStyle(e).overflowY === 'hidden') e.style.setProperty('overflow', 'visible', 'important'); \
    return '1'; })()";

/// A real page, looked at once.
pub struct Site {
    pub pixels: RgbaImage,
    pub style: Option<Measured>,
    /// What's on it (`real::REAL_JS`).
    pub said: String,
    /// Where it was, once it had sent us on.
    pub at: String,
}

/// Where the time of one picture went.
#[derive(Debug, Clone, Copy, Default)]
pub struct Took {
    /// Making the view, on the main thread.
    pub made: Duration,
    /// Until the page and what it draws with was there.
    pub loaded: Duration,
    /// Laid out at its whole length and drawn.
    pub laid_out: Duration,
    /// The engine's picture of it, and its pixels.
    pub pictured: Duration,
    /// Written into the board, its small copy too: off the main thread.
    pub kept: Duration,
}

pub struct Still {
    pub pixels: RgbaImage,
    /// How it looks, and what's wrong with it, measured where that was asked for.
    pub style: Option<Measured>,
    pub faults: Option<Faults>,
    pub said: Option<String>,
    pub took: Took,
}

/// What's measured of a page while it's being pictured.
#[derive(Debug, Clone, Default)]
pub struct Asks {
    /// How it looks (`style::Measured`).
    pub style: bool,
    /// What's wrong with it (`faults::Faults`).
    pub faults: bool,
    /// What this has to say of it (`part::around_js`).
    pub said: Option<String>,
}

/// Trek's window, which a page's view needs to be in to be drawn.
pub fn window(
    workspace: &Entity<crate::workspace::Workspace>,
    cx: &AsyncApp,
) -> Result<raw_window_handle::RawWindowHandle, Said> {
    let main = cx.read_entity(workspace, |ws, _| ws.main_window);
    let main = main.ok_or_else(|| said!("designs-cause-window"))?;
    let mut cx = cx.clone();
    main.update(&mut cx, |_, window, _| {
        let handle = raw_window_handle::HasWindowHandle::window_handle(window);
        handle.map(|h| h.as_raw()).map_err(|e| e.to_string().into())
    })
    .map_err(|e| said_by(&e))?
}

/// An origin for one run of a page.
fn origin() -> String {
    let id = uuid::Uuid::new_v4().as_u128() as u64;
    trek_core::artifact::origin(id, cfg!(windows))
}

/// A page of `files`, laid out `width` points wide out of sight, and what's heard of it. Never
/// inside an update (`ArtifactState::make` says why).
pub fn run(
    files: Rc<Files>,
    width: f32,
    #[cfg(feature = "shots")] loose: bool,
    window: raw_window_handle::RawWindowHandle,
    cx: &AsyncApp,
) -> Result<(NativeSurface, async_channel::Receiver<Event>), Said> {
    let (tx, rx) = async_channel::unbounded();
    let weighed = tx.downgrade();
    let spec = PageSpec {
        origin: origin(),
        files,
        hosts: vec![],
        size: (width, TALL),
        #[cfg(feature = "shots")]
        loose,
        events: tx,
    };
    let mut page = NativeSurface::page(spec, window).map_err(|why| down::said(&why))?;
    page.aside(width, TALL);
    let scales = page.scales();
    cx.spawn(async move |cx| weight::watch(scales, weighed, cx).await)
        .detach();
    Ok((page, rx))
}

/// What became of a page whose process has ended.
fn ended() -> Said {
    match weight::lately() {
        true => said!("designs-cause-memory", gigabytes = weight::MOST >> 30),
        false => said!("designs-cause-page-stopped"),
    }
}

/// `wait`, or an error once `until` has passed.
async fn by<T>(until: Instant, wait: async_channel::Receiver<T>, cx: &AsyncApp) -> Result<T, Said> {
    let late = cx
        .background_executor()
        .timer(until.saturating_duration_since(Instant::now()));
    futures::pin_mut!(late);
    let wait = wait.recv();
    futures::pin_mut!(wait);
    match futures::future::select(wait, late).await {
        futures::future::Either::Left((Ok(got), _)) => Ok(got),
        futures::future::Either::Left((Err(_), _)) => Err(ended()),
        // Stopped while it was asked something, it never answers.
        futures::future::Either::Right(_) if weight::lately() => Err(ended()),
        futures::future::Either::Right(_) => Err(said!("designs-cause-loading")),
    }
}

/// The page has loaded, by `until`.
pub async fn loaded(
    heard: &async_channel::Receiver<Event>,
    until: Instant,
    cx: &AsyncApp,
) -> Result<(), Said> {
    loop {
        match by(until, heard.clone(), cx).await? {
            Event::Loaded => return Ok(()),
            Event::Ended => return Err(ended()),
            _ => {}
        }
    }
}

/// Its picture: the whole page, `width` points wide, laid out first in a window `tall` points
/// tall, where it's measured too.
pub async fn still(
    files: Rc<Files>,
    (width, tall): (f32, f32),
    asks: Asks,
    window: raw_window_handle::RawWindowHandle,
    cx: &AsyncApp,
) -> Result<Still, Said> {
    let began = Instant::now();
    let until = began + LIMIT;
    let mut took = Took::default();
    let (mut page, heard) = run(
        files,
        width,
        #[cfg(feature = "shots")]
        false,
        window,
        cx,
    )?;
    if tall != TALL {
        page.aside(width, tall);
    }
    took.made = began.elapsed();
    loaded(&heard, until, cx).await?;
    // As wide, and so as long, in its usual window as in the tall one, which has nothing to scroll.
    by(until, page.ask(BARE_JS), cx).await?;
    let full = |s: &State| s.full && (s.tall - tall).abs() < 2.;
    let state = settled(&page, &heard, until, FILLS, full, cx).await?;
    took.loaded = began.elapsed() - took.made;
    let at = Instant::now();
    let style = match asks.style {
        true => Measured::read(&by(until, page.ask(LEARN_JS), cx).await?),
        false => None,
    };
    let faults = match asks.faults {
        true => Faults::read(&by(until, page.ask(FAULTS_JS), cx).await?),
        false => None,
    };
    let said = match &asks.said {
        Some(js) => Some(by(until, page.ask(js), cx).await?),
        None => None,
    };
    by(until, page.ask(KEEP_JS), cx).await?;
    let long = state.long.clamp(tall.min(state.long).max(1.), LONGEST);
    if long > tall {
        page.aside(width, long);
        // The new size reaches the page's own process a moment later.
        // Pictures left for when they come into view load now.
        let grown = |s: &State| s.full && (s.tall - long).abs() < 2.;
        settled(&page, &heard, until, FILLS, grown, cx).await?;
    }
    by(until, page.ask(SETTLE_JS), cx).await?;
    settled(&page, &heard, until, FILLS, |s| s.drawn, cx).await?;
    took.laid_out = at.elapsed();
    let at = Instant::now();
    let picture = page
        .picture()
        .ok_or_else(|| said!("designs-cause-no-pictures"))?;
    let pixels = by(until, picture, cx).await??;
    took.pictured = at.elapsed();
    Ok(Still {
        pixels,
        style,
        faults,
        said,
        took,
    })
}

/// What's wrong with a page, without its picture. None: it couldn't be run.
pub async fn faults(
    files: Rc<Files>,
    size: (f32, f32),
    window: raw_window_handle::RawWindowHandle,
    cx: &AsyncApp,
) -> Option<Faults> {
    Faults::read(&said(files, size, FAULTS_JS, window, cx).await.ok()?)
}

/// What `js` has to say of a page, laid out as for its picture.
pub async fn said(
    files: Rc<Files>,
    (width, tall): (f32, f32),
    js: &str,
    window: raw_window_handle::RawWindowHandle,
    cx: &AsyncApp,
) -> Result<String, Said> {
    let until = Instant::now() + LIMIT;
    let (mut page, heard) = run(
        files,
        width,
        #[cfg(feature = "shots")]
        false,
        window,
        cx,
    )?;
    page.aside(width, tall);
    loaded(&heard, until, cx).await?;
    by(until, page.ask(BARE_JS), cx).await?;
    let full = |s: &State| s.full && (s.tall - tall).abs() < 2.;
    settled(&page, &heard, until, FILLS, full, cx).await?;
    by(until, page.ask(js), cx).await
}

/// The page of a real site at `address`: its picture, its style and what's on it. It's opened out
/// of sight, by a view that's signed in nowhere and forgets it (`NativeSurface::site`).
pub async fn site(
    address: &str,
    (width, tall): (f32, f32),
    window: raw_window_handle::RawWindowHandle,
    cx: &AsyncApp,
) -> Result<Site, Said> {
    let began = Instant::now();
    let until = began + SITE;
    let (tx, heard) = async_channel::unbounded();
    let weighed = tx.downgrade();
    let spec = SiteSpec {
        address: address.to_string(),
        size: (width, tall),
        events: tx,
    };
    let mut page = NativeSurface::site(spec, window).map_err(|why| down::said(&why))?;
    page.aside(width, tall);
    let scales = page.scales();
    cx.spawn(async move |cx| weight::watch(scales, weighed, cx).await)
        .detach();
    let came = loaded(&heard, began + SITE_LOADS, cx).await;
    // Drawn by its own code, it may be empty for a moment more.
    let there_by = Instant::now() + SITE_FILLS;
    loop {
        let soon = Instant::now() + Duration::from_secs(4);
        let there = by(soon.min(until), page.ask(THERE_JS), cx).await;
        if there.is_ok_and(|t| !t.is_empty()) {
            break;
        }
        came.clone()?;
        if Instant::now() > there_by {
            break;
        }
        cx.background_executor()
            .timer(Duration::from_millis(120))
            .await;
    }
    let full = |s: &State| s.full && (s.tall - tall).abs() < 2.;
    settled(&page, &heard, until, SITE_FILLS, full, cx).await?;
    by(until, page.ask(QUIET_JS), cx).await?;
    // As wide in its usual window as in the tall one, which has nothing to scroll.
    by(until, page.ask(BARE_JS), cx).await?;
    let style = Measured::read(&by(until, page.ask(LEARN_JS), cx).await?);
    by(until, page.ask(KEEP_JS), cx).await?;
    let state = settled(&page, &heard, until, FILLS, full, cx).await?;
    let long = state
        .long
        .clamp(tall, longest(width, state.scale).max(tall));
    if long > tall {
        page.aside(width, long);
        let grown = |s: &State| s.full && (s.tall - long).abs() < 2.;
        settled(&page, &heard, until, SITE_FILLS, grown, cx).await?;
    }
    // What comes in as it's scrolled to comes in now, and takes a moment over it.
    cx.background_executor()
        .timer(Duration::from_millis(400))
        .await;
    stilled(&page, &heard, until, cx).await?;
    let said = by(until, page.ask(trek_core::designs::real::REAL_JS), cx).await?;
    let picture = page
        .picture()
        .ok_or_else(|| said!("designs-cause-no-pictures"))?;
    let pixels = by(until, picture, cx).await??;
    let at = page.at().unwrap_or_else(|| address.to_string());
    tracing::info!("perf: board site ms={}", began.elapsed().as_millis());
    Ok(Site {
        pixels,
        style,
        said,
        at,
    })
}

/// How long a real page `width` points wide may be at `scale` pixels a point, for its picture to be
/// no larger than one that's brought in.
fn longest(width: f32, scale: f32) -> f32 {
    let scale = if scale.is_finite() { scale.max(1.) } else { 1. };
    let row = width * scale * scale;
    SITE_LONGEST.min((trek_core::designs::PIXEL_CAP as f32 * 0.99 / row).floor())
}

/// A real page at rest: what comes in as it's reached is there, and what moves is where it ends up.
/// It's looked at until nothing has moved twice in a row. One that never rests is taken as it is.
async fn stilled(
    page: &NativeSurface,
    heard: &async_channel::Receiver<Event>,
    until: Instant,
    cx: &AsyncApp,
) -> Result<(), Said> {
    #[derive(serde::Deserialize)]
    struct Look {
        moves: bool,
    }
    let enough = Instant::now() + SITE_STILLS;
    let mut rests = 0;
    loop {
        let answer = by(until, page.ask(STILL_JS), cx).await?;
        let look: Look =
            serde_json::from_str(&answer).map_err(|_| said!("designs-cause-silent"))?;
        rests = if look.moves { 0 } else { rests + 1 };
        settled(page, heard, until, FILLS, |s| s.drawn, cx).await?;
        if rests == 2 || Instant::now() > enough {
            return Ok(());
        }
        cx.background_executor()
            .timer(Duration::from_millis(120))
            .await;
    }
}

#[derive(serde::Deserialize)]
struct State {
    full: bool,
    scale: f32,
    tall: f32,
    drawn: bool,
    long: f32,
}

/// The page once `done` says so, or as it is when it has taken too long over it.
async fn settled(
    page: &NativeSurface,
    heard: &async_channel::Receiver<Event>,
    until: Instant,
    fills: Duration,
    done: impl Fn(&State) -> bool,
    cx: &AsyncApp,
) -> Result<State, Said> {
    let enough = Instant::now() + fills;
    loop {
        while let Ok(event) = heard.try_recv() {
            if matches!(event, Event::Ended) {
                return Err(ended());
            }
        }
        let answer = by(until, page.ask(STATE_JS), cx).await?;
        let state: State =
            serde_json::from_str(&answer).map_err(|_| said!("designs-cause-silent"))?;
        if done(&state) || Instant::now() > enough {
            return Ok(state);
        }
        cx.background_executor().timer(LOOKS).await;
    }
}

/// The page of the open frame, running over its picture.
pub struct Live {
    pub id: String,
    pub page: NativeSurface,
    /// The zoom it was last given.
    pub zoom: f32,
}

impl super::DesignsView {
    /// The frame that's open is a page: have it running. Any other one's page goes.
    pub(super) fn run_open(&mut self, cx: &mut Context<Self>) {
        let open = (self.at())
            .filter(|f| self.open.is_some() && f.page && self.shown(cx))
            // While its parts are pointed at it's a picture: a click is Trek's.
            .filter(|_| self.pointing.is_none())
            .map(|f| (f.id.clone(), f.w));
        // Running already, or about to be: what starts it also hears that it stopped.
        if (self.running.as_ref().map(|(id, _)| id)) == open.as_ref().map(|(id, _)| id) {
            return;
        }
        (self.live, self.running, self.ended) = (None, None, None);
        let Some((id, width)) = open else {
            return;
        };
        let Some(dir) = self.kept.as_ref().map(|k| k.dir.clone()) else {
            return;
        };
        let workspace = self.workspace.clone();
        let runs = id.clone();
        let task = cx.spawn(async move |this, cx| {
            let asked = Instant::now();
            let read = cx.background_spawn({
                let id = id.clone();
                async move { Files::kept(&dir, &id) }
            });
            // Making a view takes the main thread for longer than a frame of the glide has.
            cx.background_executor()
                .timer(crate::motion::scaled(super::GLIDE))
                .await;
            let made = async {
                let files = Rc::new(read.await.map_err(|e| said_by(&e))?);
                let window = window(&workspace, cx)?;
                let at = Instant::now();
                let (page, heard) = run(
                    files,
                    width,
                    #[cfg(feature = "shots")]
                    false,
                    window,
                    cx,
                )?;
                let made = at.elapsed();
                loaded(&heard, at + LIMIT, cx).await?;
                settled(&page, &heard, at + LIMIT, FILLS, |s| s.full, cx).await?;
                Ok::<_, Said>((page, heard, made))
            };
            let (page, heard, made) = match made.await {
                Ok(made) => made,
                Err(why) => {
                    let _ = this.update(cx, |this, cx| {
                        let why = match Down::of(&why) {
                            Some(_) => why.shown().into_owned(),
                            None => t!("designs-page-not-run", why = why.shown()),
                        };
                        this.page_ended(id, why, cx)
                    });
                    return;
                }
            };
            tracing::info!(
                "perf: board live made_ms={:.1} ready_ms={:.1}",
                made.as_secs_f32() * 1000.,
                asked.elapsed().as_secs_f32() * 1000.
            );
            let there = this.update(cx, |this, cx| {
                this.live = Some(Live { id, page, zoom: 1. });
                cx.notify();
            });
            // Its process ended while it was open: its picture is there, as before.
            while there.is_ok()
                && let Ok(event) = heard.recv().await
            {
                match event {
                    Event::Ended => {
                        let _ = this.update(cx, |this, cx| {
                            let id = this.live.take().map(|live| live.id);
                            let why = match weight::lately() {
                                true => t!(
                                    "designs-page-stopped-memory",
                                    gigabytes = weight::MOST >> 30
                                ),
                                false => t!("designs-page-stopped"),
                            };
                            this.page_ended(id.unwrap_or_default(), why, cx);
                        });
                        return;
                    }
                    Event::Escape => {
                        let _ = this.update(cx, |this, cx| {
                            if let Some(live) = &this.live {
                                crate::artifact::surface::Surface::release_keys(&live.page);
                            }
                            this.close_frame(cx);
                        });
                    }
                    _ => {}
                }
            }
        });
        self.running = Some((runs, task));
    }

    /// The open frame's page `id` runs no more, or never did: its picture is there, with why, and
    /// a way to run it again.
    pub fn page_ended(&mut self, id: String, why: String, cx: &mut Context<Self>) {
        self.say(why.clone(), cx);
        self.ended = Some((id, why));
    }

    /// Why the page of the frame that's open isn't running, if it was to.
    pub(super) fn why_ended(&self) -> Option<&str> {
        let at = (self.at()).filter(|_| self.open.is_some() && self.pointing.is_none())?;
        let (_, why) = self.ended.as_ref().filter(|(id, _)| *id == at.id)?;
        Some(why)
    }

    pub(super) fn run_again(&mut self, cx: &mut Context<Self>) {
        (self.ended, self.running) = (None, None);
        self.run_open(cx);
        cx.notify();
    }

    /// The capture build's `designs click <x> <y>`: a click in the running page, as AppKit makes one.
    #[cfg(feature = "shots")]
    pub fn click_live(&self, x: f64, y: f64) -> Result<(), String> {
        use crate::artifact::surface::Surface as _;
        (self.live.as_ref().ok_or("no page is running")?.page).click_at(x, y)
    }

    /// The running page over its picture, once the view stands still; away otherwise, and while
    /// anything of Trek's is drawn over the board, which a native view would cover.
    pub(super) fn place_live(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &App) {
        use crate::artifact::surface::{Placement, Surface as _, analyze};
        if self.live.is_none() {
            return;
        }
        let still = self.glide.is_none() && self.fading.is_none() && self.settle.is_none();
        let clear = self.menu.is_none()
            && !self.sheet
            && self.asking.is_none()
            && !self.workspace.read(cx).overlay_open;
        let at = (self.at().filter(|_| self.open.is_some() && still && clear))
            .map(|f| (f.id.clone(), super::Area::of(f)));
        let (z, [top, _, bottom, _]) = (self.cam.z, super::OPEN);
        let place = at.and_then(|(id, area)| {
            self.live.as_ref().filter(|l| l.id == id)?;
            let mut body = self.on_screen(area, bounds);
            body.size.height = (body.size.height).min(bounds.size.height - px(top + bottom));
            let clip = body.intersect(&bounds);
            // A message, a panel or a dialog over it, as of the frame on screen.
            let hit = self.hit.as_ref()?;
            let seen = analyze(clip, |p| hit.is_hovered_at(p, window));
            let clip = seen.clip.filter(|_| !seen.covered)?;
            Some(Placement {
                body,
                clip,
                round_bottom: false,
            })
        });
        // What covers it now is only known in the next frame: every other one asks for one more.
        self.asked = !self.asked;
        if self.asked {
            window.request_animation_frame();
        }
        if let Some(live) = &mut self.live {
            // The view is as large as the interface's zoom makes it, and so is what's in it.
            let z = z * window.ui_zoom();
            if place.is_some() && live.zoom != z {
                live.page.zoom(z);
                live.zoom = z;
            }
            live.page.place(place, window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SITE_LONGEST, longest};

    /// A long page is there to its end, and its picture is never more than can be kept.
    #[test]
    fn a_long_page_is_as_long_as_its_picture_may_be() {
        assert_eq!(longest(1440., 2.), SITE_LONGEST);
        assert_eq!(longest(1440., 1.), SITE_LONGEST);
        assert_eq!(longest(390., 3.), SITE_LONGEST);
        for (width, scale) in [(1440., 3.), (2560., 2.), (1440., f32::NAN)] {
            let long = longest(width, scale);
            let scale = if scale.is_nan() { 1. } else { scale };
            let pixels = (width * scale) as f64 * (long * scale) as f64;
            assert!(pixels <= trek_core::designs::PIXEL_CAP as f64, "{pixels}");
            assert!(long > 4000., "{long}");
        }
    }
}
