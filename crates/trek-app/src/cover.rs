//! The painting over the whole window, either side of an update's restart: out of the update card
//! as Trek quits for it (`update_card`), and off the new version's window once it's up
//! ([`Reveal`]), breaking into squares from the top until the app is there.
//!
//! The app is under it all along, loading as it always does. The painting is only ever drawn over
//! it: it takes no click and no key, and the first of either ends it. A launch never waits for it.
//! If it isn't ready for the window's first frame, that launch goes without.

use crate::motion;
use crate::updater::art::{self, Cover, Painting, Pane};
use crate::workspace::Workspace;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use trek_core::settings::Settings;

/// How long the painting stays whole before it starts to clear, and how long that takes.
const HOLD: Duration = Duration::from_millis(180);
const CLEARS: Duration = Duration::from_millis(1100);

/// The window the painting covers as Trek quits, for the version that starts next
/// (`come_back::note`): which painting, that version knows by itself (`backgrounds::update_art`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Covered {
    pub dark: bool,
    pub width: f32,
    pub height: f32,
    pub scale: f32,
}

impl Covered {
    /// `window` as it is now.
    pub fn of(window: &Window, cx: &App) -> Covered {
        let Pane {
            width,
            height,
            scale,
        } = pane(window);
        Covered {
            dark: cx.theme().mode.is_dark(),
            width,
            height,
            scale,
        }
    }

    pub fn pane(&self) -> Pane {
        Pane {
            width: self.width,
            height: self.height,
            scale: self.scale,
        }
    }
}

pub fn pane(window: &Window) -> Pane {
    let size = window.viewport_size();
    Pane {
        width: size.width.into(),
        height: size.height.into(),
        scale: window.scale_factor(),
    }
}

/// A painting made for one window: itself, and the whole of it as one picture.
pub struct Sheet {
    painting: Arc<Painting>,
    dark: bool,
    pane: Pane,
    whole: Arc<RenderImage>,
}

impl Sheet {
    /// `art`, or the `painting` it was read into already. Slow (a file is read and decoded): never
    /// on the main thread. `None`: there's no such art.
    pub fn new(art: &str, painting: Option<Arc<Painting>>, was: &Covered) -> Option<Sheet> {
        let (dark, pane) = (was.dark, was.pane());
        // No window is this big; a note that says so isn't to be believed.
        let sane = |v: f32| (1. ..=16_384.).contains(&v);
        if ![pane.width * pane.scale, pane.height * pane.scale]
            .into_iter()
            .all(sane)
        {
            return None;
        }
        let painting = match painting {
            Some(p) => p,
            None => Arc::new(crate::backgrounds::read_art(art, dark)?),
        };
        let whole = on_screen(art::whole(&painting, pane))?;
        Some(Sheet {
            painting,
            dark,
            pane,
            whole,
        })
    }

    /// Made for `window` as it is now.
    pub fn fits(&self, window: &Window, cx: &App) -> bool {
        self.pane == pane(window) && self.dark == cx.theme().mode.is_dark()
    }

    pub fn forget(self: Arc<Self>, window: &mut Window, cx: &mut App) {
        cx.drop_image(self.whole.clone(), Some(window));
    }
}

/// A picture as GPUI holds one.
pub fn on_screen(p: art::Picture) -> Option<Arc<RenderImage>> {
    let pixels = image::RgbaImage::from_raw(p.width, p.height, p.pixels)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])))
}

/// `sheet` over the window, as far as `cover` has it. It takes nothing: what's under it does.
pub fn laid(sheet: Arc<Sheet>, cover: Cover) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let Sheet {
                painting,
                pane,
                whole,
                ..
            } = &*sheet;
            let over = art::over(painting, *pane, cover);
            let px_at = |v: i32| px(v as f32 / pane.scale);
            let place = |x: i32, y: i32, w: i32, h: i32| {
                Bounds::new(
                    bounds.origin + point(px_at(x), px_at(y)),
                    size(px_at(w), px_at(h)),
                )
            };
            let all = whole.size(0);
            let all = place(0, 0, all.width.0, all.height.0);
            for [x, y, w, h] in over.strips {
                let strip = place(x, y, w, h);
                if let Err(e) =
                    window.paint_image(strip, all, Corners::default(), whole.clone(), 0, false)
                {
                    tracing::debug!("the update's painting: {e}");
                    return;
                }
            }
            for s in over.squares {
                let [r, g, b] = s.colour;
                let colour = rgb(u32::from_be_bytes([0, r, g, b]));
                window.paint_quad(fill(
                    place(s.x, s.y, s.side, s.side),
                    Hsla::from(colour).opacity(s.alpha),
                ));
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A painting being made while the new version starts.
#[derive(Clone, Default)]
pub struct Making(Arc<OnceLock<Option<Arc<Sheet>>>>);

/// The one begun before there was an app to begin it in, and the window it's for.
static AHEAD: Mutex<Option<(Covered, Making)>> = Mutex::new(None);

impl Making {
    /// Begun as the process starts, for [`Making::at_launch`] to find: that's after the system,
    /// the fonts and the database, with too little left before the window's first frame. The
    /// settings are read here too, off the main thread; `ours` says whether it's wanted at all.
    pub fn ahead(
        was: Covered,
        settings: PathBuf,
        ours: impl FnOnce() -> bool + Send + 'static,
    ) -> Making {
        let for_window = was.clone();
        let making = Making::start(move || {
            if !ours() {
                return None;
            }
            // Only looked at: loading them, with what that puts right, is the workspace's.
            let text = std::fs::read(settings).unwrap_or_default();
            let (settings, _) = Settings::parse(&String::from_utf8_lossy(&text));
            let art = Making::art(trek_core::VERSION, &settings)?;
            Sheet::new(&art, None, &was)
        });
        *AHEAD.lock().unwrap_or_else(|e| e.into_inner()) = Some((for_window, making.clone()));
        making
    }

    /// For the launch of `version` that `note` is for, if there's a painting to take off it.
    /// Nothing with motion off, nor when Trek starts behind what the user has gone on to.
    pub fn at_launch(was: Option<&Covered>, version: &str, settings: &Settings) -> Option<Making> {
        let ahead = AHEAD.lock().unwrap_or_else(|e| e.into_inner()).take();
        let art = Making::art(version, settings)?;
        let was = was?.clone();
        match ahead {
            Some((window, making)) if window == was => Some(making),
            _ => Some(Making::start(move || Sheet::new(&art, None, &was))),
        }
    }

    /// What to paint, if anything.
    fn art(version: &str, settings: &Settings) -> Option<String> {
        let look = &settings.appearance;
        let unseen = std::env::var("TREK_BACKGROUND").is_ok_and(|v| v == "1")
            && !crate::system::quiet_test_run();
        if unseen || look.reduce_motion || motion::stills(look.motion_scale) {
            return None;
        }
        let background = look.background.as_deref();
        Some(crate::backgrounds::update_art(background, version))
    }

    /// Start on it at once, beside everything else a launch does.
    fn start(make: impl FnOnce() -> Option<Sheet> + Send + 'static) -> Making {
        let making = Making::default();
        let out = making.clone();
        let made = std::thread::Builder::new()
            .name("update-painting".into())
            .spawn(move || {
                let begun = Instant::now();
                let sheet = make().map(Arc::new);
                tracing::info!(
                    "the update's painting: {} in {} ms",
                    if sheet.is_some() { "made" } else { "none" },
                    begun.elapsed().as_millis()
                );
                let _ = out.0.set(sheet);
            });
        if let Err(e) = made {
            tracing::warn!("the update's painting: {e}");
        }
        making
    }

    /// What there is now, without waiting.
    fn now(&self) -> Option<Arc<Sheet>> {
        self.0.get().cloned().flatten()
    }

    /// Until it's made, for tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn wait(&self) {
        self.0.wait();
    }

    /// The very same one, for tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn is(&self, other: &Making) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// The reveal over the main window after an update. Nothing at any other launch.
pub struct Reveal {
    workspace: Entity<Workspace>,
    state: State,
    /// A key anywhere ends it.
    _keys: Option<Subscription>,
}

enum State {
    /// The window hasn't drawn yet.
    Waiting(Making),
    Showing(Arc<Sheet>, Instant),
    Over,
}

impl Reveal {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        // Only once: a main window opened again later has nothing to reveal.
        let making = workspace.update(cx, |ws, _| ws.came_back.painting.take());
        let mut this = Reveal {
            workspace,
            state: State::Over,
            _keys: None,
        };
        if let Some(making) = making {
            this.begin(making, cx);
        }
        this
    }

    /// `making`, at the window's next frame.
    pub fn begin(&mut self, making: Making, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        self._keys = Some(cx.intercept_keystrokes(move |_, window, cx| {
            let _ = this.update(cx, |this, cx| this.end(window, cx));
        }));
        self.state = State::Waiting(making);
        cx.notify();
    }

    pub fn showing(&self) -> bool {
        matches!(self.state, State::Showing(..))
    }

    /// Gone at once, whatever it was doing. A key or a press that ends it may open something over
    /// the window next, so the window is given back before it does.
    fn end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self._keys = None;
        if let State::Showing(sheet, _) = std::mem::replace(&mut self.state, State::Over) {
            sheet.forget(window, cx);
            self.workspace
                .update(cx, |ws, cx| ws.set_overlay_open(false, cx));
            cx.notify();
        }
    }
}

impl Render for Reveal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = motion::now(cx);
        if let State::Waiting(making) = &self.state {
            // The window's first frame. What isn't ready for it, or was made for another window or
            // the other theme, isn't waited for.
            let sheet = making.now().filter(|s| s.fits(window, cx));
            match sheet.filter(|_| self.workspace.read(cx).motion(cx)) {
                Some(sheet) => {
                    self.state = State::Showing(sheet, now);
                    // Native views (the Browser's page) are drawn over Trek's own: they wait.
                    let this = cx.weak_entity();
                    window.defer(cx, move |_, cx| {
                        let _ = this.update(cx, |this, cx| {
                            if this.showing() {
                                this.workspace
                                    .update(cx, |ws, cx| ws.set_overlay_open(true, cx));
                            }
                        });
                    });
                }
                None => {
                    tracing::info!("the update's painting wasn't ready: this start goes without");
                    self.state = State::Over;
                    self._keys = None;
                }
            }
        }
        let State::Showing(sheet, since) = &self.state else {
            return div().into_any_element();
        };
        let (hold, clears) = (motion::scaled(HOLD), motion::scaled(CLEARS));
        let since = now.saturating_duration_since(*since);
        let t = since.saturating_sub(hold).as_secs_f32() / clears.as_secs_f32().max(f32::EPSILON);
        // The window changed size or theme under it: it was made for the one it opened as.
        if t >= 1. || !sheet.fits(window, cx) {
            let this = cx.weak_entity();
            window.defer(cx, move |window, cx| {
                let _ = this.update(cx, |this, cx| this.end(window, cx));
            });
            return div().into_any_element();
        }
        window.request_animation_frame();
        let this = cx.weak_entity();
        div()
            .id("update-reveal")
            .test_support()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(laid(sheet.clone(), Cover::Clearing(t)))
            .child(
                // A press or a scroll ends it, on its way to what's under it.
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        let end = {
                            let this = this.clone();
                            move |phase: DispatchPhase, window: &mut Window, cx: &mut App| {
                                if phase == DispatchPhase::Capture {
                                    let _ = this.update(cx, |this, cx| this.end(window, cx));
                                }
                            }
                        };
                        let pressed = end.clone();
                        window.on_mouse_event(move |_: &MouseDownEvent, phase, window, cx| {
                            pressed(phase, window, cx)
                        });
                        window.on_mouse_event(move |_: &ScrollWheelEvent, phase, window, cx| {
                            end(phase, window, cx)
                        });
                    },
                )
                .absolute()
                .size_0(),
            )
            .into_any_element()
    }
}
