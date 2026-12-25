//! Android: a phone or emulator's screen, live, with touch, typing and its Back, Home and Recents
//! keys, through the Android SDK's adb (`trek_core::android`). The Windows and Linux
//! counterpart of the Mac's iOS Simulator tool, there on a Mac too.
//!
//! With no SDK on the computer the tool offers to install one: Google's platform-tools, the
//! emulator and one system image, into Trek's own folder, once the user has accepted Google's
//! licence; then a virtual device to start. A phone plugged in over USB with USB debugging on
//! shows beside the virtual devices.
//!
//! Frames come from `adb exec-out screencap -p`, one at a time: quicker while the screen
//! changes, slower once it settles. Input goes to the device in order on a thread of its own.

use crate::fluent;
use crate::scale::{radius, text, to_rems};
use crate::workspace::{Route, Workspace, WorkspaceEvent};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use trek_core::android::{self as droid, Device, Sdk, State};

use crate::assets::Lucide;

/// How often the panel looks at what to do next.
const TICK: Duration = Duration::from_millis(50);
/// Frames while the screen is changing, and once it has settled.
const FAST_FRAME: Duration = Duration::from_millis(150);
const IDLE_FRAME: Duration = Duration::from_millis(700);
/// Unchanged frames in a row before the slower pace.
const SETTLE_AFTER: u32 = 8;
const DEVICE_REFRESH: Duration = Duration::from_secs(4);
const TYPE_DEBOUNCE: Duration = Duration::from_millis(200);
/// Pointer travel (window px) under which a press is a tap.
const TAP_SLOP: f32 = 6.;
const LONG_PRESS: Duration = Duration::from_millis(500);

/// What goes to the device, in order.
enum Input {
    Tap(f64, f64),
    LongPress(f64, f64),
    Swipe((f64, f64), (f64, f64), u64),
    Text(String),
    Key(&'static str),
}

struct Job {
    sdk: Sdk,
    serial: String,
    input: Input,
}

fn send(job: &Job) -> Result<(), String> {
    let (sdk, s) = (&job.sdk, job.serial.as_str());
    match &job.input {
        Input::Tap(x, y) => droid::tap(sdk, s, *x, *y),
        Input::LongPress(x, y) => droid::long_press(sdk, s, *x, *y),
        Input::Swipe(a, b, ms) => droid::swipe(sdk, s, *a, *b, *ms),
        Input::Text(t) => droid::type_text(sdk, s, t).map(|_| ()),
        Input::Key(k) => droid::key(sdk, s, k),
    }
    .map_err(|e| format!("{e:#}"))
}

struct Frame {
    serial: String,
    /// The encoded bytes' hash, so an unchanged screen isn't decoded again.
    id: u64,
    image: Arc<RenderImage>,
    width: f32,
    height: f32,
}

fn grab_frame(
    sdk: &Sdk,
    serial: &str,
    prev: Option<u64>,
    renderer: SvgRenderer,
) -> Result<Option<Frame>, String> {
    let png = droid::screencap(sdk, serial).map_err(|e| format!("{e:#}"))?;
    let image = Image::from_bytes(ImageFormat::Png, png);
    let id = image.id();
    if prev == Some(id) {
        return Ok(None);
    }
    let decoded = image
        .to_image_data(renderer)
        .map_err(|e| format!("Couldn't decode the screen: {e}"))?;
    let size = decoded.size(0);
    Ok(Some(Frame {
        serial: serial.to_string(),
        id,
        image: decoded,
        width: size.width.0 as f32,
        height: size.height.0 as f32,
    }))
}

/// Where the screen is drawn in the panel: fitted, its corners rounded as a phone's are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenLayout {
    pub screen: Bounds<Pixels>,
    pub radius: Pixels,
    pub bezel: Pixels,
}

/// The screen of `w`×`h` pixels fitted into `area`, with room for its bezel.
pub fn fit(area: Size<Pixels>, w: f32, h: f32) -> Option<ScreenLayout> {
    let bezel = 10.;
    let pad = 16.;
    let (aw, ah) = (
        area.width.as_f32() - (pad + bezel) * 2.,
        area.height.as_f32() - (pad + bezel) * 2.,
    );
    if aw <= 20. || ah <= 20. || w <= 0. || h <= 0. {
        return None;
    }
    let scale = (aw / w).min(ah / h);
    let (sw, sh) = (w * scale, h * scale);
    let x = (area.width.as_f32() - sw) / 2.;
    let y = (area.height.as_f32() - sh) / 2.;
    Some(ScreenLayout {
        screen: Bounds::new(point(px(x), px(y)), size(px(sw), px(sh))),
        radius: px((sw.min(sh) * 0.06).clamp(6., 28.)),
        bezel: px(bezel),
    })
}

/// A point in the panel (relative to the area) as the device's pixels, if it's on the screen.
pub fn to_device(
    l: &ScreenLayout,
    frame_w: f32,
    frame_h: f32,
    p: Point<Pixels>,
) -> Option<(f64, f64)> {
    let s = l.screen;
    let (x, y) = ((p.x - s.origin.x).as_f32(), (p.y - s.origin.y).as_f32());
    let (w, h) = (s.size.width.as_f32(), s.size.height.as_f32());
    if x < 0. || y < 0. || x > w || y > h {
        return None;
    }
    Some(((x / w * frame_w) as f64, (y / h * frame_h) as f64))
}

/// The key a key press sends to the device, when it isn't text.
fn device_key(key: &str) -> Option<&'static str> {
    Some(match key {
        "backspace" => "delete",
        "delete" => "forward_delete",
        "enter" => "enter",
        "escape" => "back",
        "tab" => "tab",
        "up" => "up",
        "down" => "down",
        "left" => "left",
        "right" => "right",
        _ => return None,
    })
}

struct Gesture {
    start: Point<Pixels>,
    at: Point<Pixels>,
    since: Instant,
}

/// The SDK's install, as it goes.
enum Setup {
    /// Not started; the plan once read (what it downloads, its size, the licence).
    Idle(Option<Result<droid::Plan, String>>),
    Installing(String),
    Failed(String),
}

pub struct AndroidPanel {
    workspace: Entity<Workspace>,
    sdk: Option<Sdk>,
    /// The SDK has been looked for (it's read off the UI thread).
    looked: bool,
    devices: Vec<Device>,
    listed: bool,
    listing: bool,
    last_list: Option<Instant>,
    /// The device shown: its serial while it runs, its AVD while it starts.
    selected: Option<String>,
    starting: Option<String>,
    frame: Option<Frame>,
    stale: Vec<Arc<RenderImage>>,
    in_flight: bool,
    last_capture: Instant,
    unchanged: u32,
    capture_error: Option<String>,
    area: Rc<Cell<Bounds<Pixels>>>,
    gesture: Option<Gesture>,
    typed: String,
    type_flush: Option<Instant>,
    error: Option<SharedString>,
    busy: Option<&'static str>,
    setup: Setup,
    /// Whether the emulator can use the hypervisor (`None` until asked).
    accelerated: Option<Result<(), String>>,
    visible: bool,
    focus: FocusHandle,
    input_tx: async_channel::Sender<Job>,
    _tasks: Vec<Task<()>>,
}

impl AndroidPanel {
    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (input_tx, input_rx) = async_channel::unbounded::<Job>();
        let (err_tx, err_rx) = async_channel::unbounded::<String>();
        let _ = std::thread::Builder::new()
            .name("trek-adb-input".into())
            .spawn(move || {
                while let Ok(job) = input_rx.recv_blocking() {
                    if let Err(e) = send(&job) {
                        let _ = err_tx.send_blocking(e);
                    }
                }
            });
        let errors = cx.spawn(async move |this, cx| {
            while let Ok(e) = err_rx.recv().await {
                if this.update(cx, |this, cx| this.fail(e, cx)).is_err() {
                    break;
                }
            }
        });
        let poll = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                if this
                    .update_in(cx, |this, window, cx| this.tick(window, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        Self {
            workspace,
            sdk: None,
            looked: false,
            devices: vec![],
            listed: false,
            listing: false,
            last_list: None,
            selected: None,
            starting: None,
            frame: None,
            stale: vec![],
            in_flight: false,
            last_capture: Instant::now(),
            unchanged: 0,
            capture_error: None,
            area: Rc::new(Cell::new(Bounds::default())),
            gesture: None,
            typed: String::new(),
            type_flush: None,
            error: None,
            busy: None,
            setup: Setup::Idle(None),
            accelerated: None,
            visible: false,
            focus: cx.focus_handle(),
            input_tx,
            _tasks: vec![errors, poll],
        }
    }

    /// Called by the right panel when the tab is shown or hidden: it only polls while shown.
    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        if visible {
            self.last_list = None;
            self.unchanged = 0;
        }
        cx.notify();
    }

    /// The tab is closing: give the frame textures back.
    pub fn release(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.visible = false;
        for image in self
            .stale
            .drain(..)
            .chain(self.frame.take().map(|f| f.image))
        {
            cx.drop_image(image, Some(&mut *window));
        }
    }

    fn fail(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.error = Some(message.into());
        cx.notify();
    }

    fn on_screen(&self, window: &Window, cx: &App) -> bool {
        self.visible
            && (window.is_visible() || crate::mascot::force_active())
            && !matches!(
                self.workspace.read(cx).route,
                Route::Settings(_) | Route::Onboarding
            )
    }

    /// The device shown, while it's ready.
    fn live(&self) -> Option<&Device> {
        let want = self.selected.as_ref()?;
        self.devices
            .iter()
            .find(|d| d.serial.as_ref() == Some(want) && d.state == State::Ready)
    }

    fn background<R: Send + 'static>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> R + Send + 'static,
        done: impl FnOnce(&mut Self, R, &mut Window, &mut Context<Self>) + 'static,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_executor().spawn(async move { work() }).await;
            let _ = this.update_in(cx, |this, window, cx| done(this, result, window, cx));
        })
        .detach();
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.on_screen(window, cx) {
            return;
        }
        if self
            .type_flush
            .is_some_and(|t| t.elapsed() >= TYPE_DEBOUNCE)
        {
            self.flush_typed();
        }
        if !self.listing && self.last_list.is_none_or(|t| t.elapsed() >= DEVICE_REFRESH) {
            self.refresh(window, cx);
        }
        if self.gesture.is_some() || self.in_flight {
            return;
        }
        let (Some(sdk), Some(serial)) =
            (self.sdk.clone(), self.live().and_then(|d| d.serial.clone()))
        else {
            return;
        };
        let interval = if self.unchanged >= SETTLE_AFTER {
            IDLE_FRAME
        } else {
            FAST_FRAME
        };
        if self.last_capture.elapsed() >= interval {
            self.capture(sdk, serial, window, cx);
        }
    }

    /// Look for the SDK (it may have been installed since) and list its devices.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.listing = true;
        let ask_accel = self.accelerated.is_none();
        self.background(
            window,
            cx,
            move || {
                let sdk = droid::find_sdk();
                let devices = sdk.as_ref().map(droid::devices);
                let accel = (ask_accel && sdk.as_ref().is_some_and(Sdk::has_emulator))
                    .then(|| droid::acceleration(sdk.as_ref().expect("an SDK")));
                (sdk, devices, accel)
            },
            |this, (sdk, devices, accel), _, cx| {
                this.listing = false;
                this.looked = true;
                this.listed = true;
                this.last_list = Some(Instant::now());
                if accel.is_some() {
                    this.accelerated = accel;
                }
                this.sdk = sdk;
                match devices {
                    Some(Ok(list)) => {
                        // A virtual device that was starting is shown once it's running.
                        if let Some(avd) = this.starting.clone()
                            && let Some(d) = list.iter().find(|d| {
                                d.avd.as_deref() == Some(avd.as_str()) && d.state == State::Ready
                            })
                        {
                            this.starting = None;
                            this.selected = d.serial.clone();
                        }
                        // One device running and nothing picked: show it.
                        if this.selected.is_none() && this.starting.is_none() {
                            let ready: Vec<_> =
                                list.iter().filter(|d| d.state == State::Ready).collect();
                            if ready.len() == 1 {
                                this.selected = ready[0].serial.clone();
                            }
                        }
                        this.devices = list;
                    }
                    Some(Err(e)) => this.error = Some(format!("{e:#}").into()),
                    None => this.devices.clear(),
                }
                cx.notify();
            },
        );
    }

    fn capture(&mut self, sdk: Sdk, serial: String, window: &mut Window, cx: &mut Context<Self>) {
        self.in_flight = true;
        self.last_capture = Instant::now();
        let prev = self
            .frame
            .as_ref()
            .filter(|f| f.serial == serial)
            .map(|f| f.id);
        let renderer = cx.svg_renderer();
        self.background(
            window,
            cx,
            move || grab_frame(&sdk, &serial, prev, renderer),
            |this, result, window, cx| {
                this.in_flight = false;
                match result {
                    Ok(Some(frame)) => {
                        if this.selected.as_ref() != Some(&frame.serial) {
                            cx.drop_image(frame.image, Some(window));
                            return;
                        }
                        for old in this.stale.drain(..) {
                            cx.drop_image(old, Some(&mut *window));
                        }
                        if let Some(old) = this.frame.replace(frame) {
                            this.stale.push(old.image);
                        }
                        this.unchanged = 0;
                        this.capture_error = None;
                        cx.notify();
                    }
                    Ok(None) => this.unchanged = this.unchanged.saturating_add(1),
                    Err(e) => {
                        this.last_list = None;
                        if this.frame.is_none() {
                            this.capture_error = Some(e);
                            cx.notify();
                        }
                    }
                }
            },
        );
    }

    fn input(&mut self, input: Input) {
        let (Some(sdk), Some(serial)) =
            (self.sdk.clone(), self.live().and_then(|d| d.serial.clone()))
        else {
            return;
        };
        self.unchanged = 0;
        // Typing waiting to go goes first, so what's typed and pressed keep their order.
        if !matches!(input, Input::Text(_)) && !self.typed.is_empty() {
            self.flush_typed();
        }
        let _ = self.input_tx.send_blocking(Job { sdk, serial, input });
    }

    fn flush_typed(&mut self) {
        self.type_flush = None;
        if self.typed.is_empty() {
            return;
        }
        let text = std::mem::take(&mut self.typed);
        self.input(Input::Text(text));
    }

    fn start(&mut self, avd: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sdk) = self.sdk.clone() else { return };
        self.starting = Some(avd.clone());
        self.selected = None;
        self.error = None;
        let slow = self.accelerated.as_ref().is_some_and(Result::is_err);
        cx.notify();
        self.background(
            window,
            cx,
            move || droid::boot(&sdk, &avd, slow).map_err(|e| format!("{e:#}")),
            |this, result, _, cx| {
                if let Err(e) = result {
                    this.starting = None;
                    this.error = Some(e.into());
                }
                this.last_list = None;
                cx.notify();
            },
        );
    }

    fn stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(sdk), Some(d)) = (self.sdk.clone(), self.live().cloned()) else {
            return;
        };
        let Some(serial) = d.serial.clone() else {
            return;
        };
        self.busy = Some("Stopping");
        cx.notify();
        self.background(
            window,
            cx,
            move || droid::shutdown(&sdk, &serial).map_err(|e| format!("{e:#}")),
            |this, result, window, cx| {
                this.busy = None;
                if let Err(e) = result {
                    this.error = Some(e.into());
                }
                this.selected = None;
                if let Some(f) = this.frame.take() {
                    cx.drop_image(f.image, Some(window));
                }
                this.last_list = None;
                cx.notify();
            },
        );
    }

    fn screenshot_to_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(sdk), Some(serial)) =
            (self.sdk.clone(), self.live().and_then(|d| d.serial.clone()))
        else {
            return;
        };
        let ws = self.workspace.downgrade();
        self.busy = Some("Screenshot");
        cx.notify();
        let work = move || {
            let dir = trek_core::paths::data_dir().join("snapshots");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let path = dir.join(format!(
                "android-{}.png",
                chrono::Local::now().format("%Y%m%d-%H%M%S-%3f")
            ));
            let png = droid::screencap(&sdk, &serial).map_err(|e| format!("{e:#}"))?;
            std::fs::write(&path, png).map_err(|e| e.to_string())?;
            Ok::<PathBuf, String>(path)
        };
        self.background(window, cx, work, move |this, result, window, cx| {
            this.busy = None;
            match result {
                Ok(path) => {
                    let _ = ws.update(cx, |_, cx| cx.emit(WorkspaceEvent::AttachImage(path)));
                    crate::toast::push(window, "Screenshot attached to your next message", cx);
                }
                Err(e) => this.error = Some(format!("Screenshot: {e}").into()),
            }
            cx.notify();
        });
    }

    /// An APK dropped on the screen is installed.
    fn dropped(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        let Some(apk) = paths.paths().first().cloned() else {
            return;
        };
        if apk
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_lowercase)
            .as_deref()
            != Some("apk")
        {
            self.fail("Drop a built .apk to install it.", cx);
            return;
        }
        let (Some(sdk), Some(serial)) =
            (self.sdk.clone(), self.live().and_then(|d| d.serial.clone()))
        else {
            return;
        };
        self.busy = Some("Installing");
        cx.notify();
        self.background(
            window,
            cx,
            move || droid::install_apk(&sdk, &serial, &apk).map_err(|e| format!("{e:#}")),
            |this, result, window, cx| {
                this.busy = None;
                match result {
                    Ok(()) => crate::toast::push(window, "Installed", cx),
                    Err(e) => this.error = Some(format!("Install: {e}").into()),
                }
                cx.notify();
            },
        );
    }

    /// Read what installing would take, for the words in front of the button.
    fn read_plan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sdk_dir = self
            .sdk
            .as_ref()
            .map(|s| s.root.clone())
            .unwrap_or_else(droid::own_sdk_dir);
        self.setup = Setup::Installing("Reading Google's repository…".into());
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let plan = trek_core::runtime()
                .spawn(async move { droid::plan(&sdk_dir).await.map_err(|e| format!("{e:#}")) })
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |this, cx| {
                this.setup = Setup::Idle(Some(plan));
                cx.notify();
            });
        })
        .detach();
    }

    /// Install what the plan says (the user accepted the licence by pressing the button).
    fn install(&mut self, plan: droid::Plan, window: &mut Window, cx: &mut Context<Self>) {
        let sdk_dir = self
            .sdk
            .as_ref()
            .map(|s| s.root.clone())
            .unwrap_or_else(droid::own_sdk_dir);
        let (tx, rx) = async_channel::unbounded::<String>();
        self.setup = Setup::Installing(droid::Progress::Reading.label());
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(label) = rx.recv().await {
                if this
                    .update(cx, |this, cx| {
                        this.setup = Setup::Installing(label);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            let result = trek_core::runtime()
                .spawn(async move {
                    droid::install_sdk(&sdk_dir, &droid::avd_home(), &plan, &move |p| {
                        let _ = tx.try_send(p.label());
                    })
                    .await
                    .map_err(|e| format!("{e:#}"))
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |this, cx| {
                this.setup = match result {
                    Ok(()) => Setup::Idle(None),
                    Err(e) => Setup::Failed(e),
                };
                this.accelerated = None;
                this.last_list = None;
                cx.notify();
            });
        })
        .detach();
    }

    // ---------- Pointer and keys ----------

    fn layout(&self) -> Option<(ScreenLayout, f32, f32)> {
        let f = self.frame.as_ref()?;
        Some((
            fit(self.area.get().size, f.width, f.height)?,
            f.width,
            f.height,
        ))
    }

    fn device_point(&self, p: Point<Pixels>) -> Option<(f64, f64)> {
        let (l, w, h) = self.layout()?;
        to_device(&l, w, h, p - self.area.get().origin)
    }

    fn pointer_down(&mut self, p: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        if self.device_point(p).is_some() {
            self.gesture = Some(Gesture {
                start: p,
                at: p,
                since: Instant::now(),
            });
        }
    }

    fn pointer_up(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(g) = self.gesture.take() else { return };
        let moved =
            ((p.x - g.start.x).as_f32().powi(2) + (p.y - g.start.y).as_f32().powi(2)).sqrt();
        let (Some(from), to) = (
            self.device_point(g.start),
            self.device_point(p).or(self.device_point(g.at)),
        ) else {
            return;
        };
        if moved < TAP_SLOP {
            if g.since.elapsed() >= LONG_PRESS {
                self.input(Input::LongPress(from.0, from.1));
            } else {
                self.input(Input::Tap(from.0, from.1));
            }
        } else if let Some(to) = to {
            let ms = g.since.elapsed().as_millis().clamp(80, 1500) as u64;
            self.input(Input::Swipe(from, to, ms));
        }
        cx.notify();
    }

    fn scroll(&mut self, e: &ScrollWheelEvent, _cx: &mut Context<Self>) {
        let Some(from) = self.device_point(e.position) else {
            return;
        };
        let dy = match e.delta {
            ScrollDelta::Pixels(d) => d.y.as_f32(),
            ScrollDelta::Lines(d) => d.y * 40.,
        };
        if dy.abs() < 1. {
            return;
        }
        let (_, _, h) = match self.layout() {
            Some(l) => l,
            None => return,
        };
        let travel = (dy as f64 * 3.).clamp(-(h as f64) / 3., h as f64 / 3.);
        self.input(Input::Swipe(from, (from.0, from.1 + travel), 150));
    }

    fn key(&mut self, e: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if k.modifiers.control || k.modifiers.platform || k.modifiers.alt {
            return;
        }
        if let Some(name) = device_key(k.key.as_str()) {
            self.input(Input::Key(name));
            cx.stop_propagation();
            return;
        }
        if let Some(ch) = k.key_char.as_ref().filter(|c| !c.is_empty()) {
            self.typed.push_str(ch);
            self.type_flush = Some(Instant::now());
            cx.stop_propagation();
        }
    }

    // ---------- Drawing ----------

    fn toolbar(&self, d: &Device, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let button = |id: &'static str, icon: Lucide, tip: &'static str| {
            Button::new(id)
                .ghost()
                .small()
                .icon(Icon::new(icon))
                .tooltip(tip)
        };
        h_flex()
            .h(px(40.))
            .px_2()
            .gap_1()
            .border_b_1()
            .border_color(theme.border)
            .child(
                Button::new("android-devices")
                    .ghost()
                    .small()
                    .icon(Icon::new(Lucide::ArrowLeft))
                    .tooltip("All devices")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.selected = None;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(to_rems(text::LABEL))
                    .font_medium()
                    .child(d.name.clone()),
            )
            .when_some(self.busy, |el, b| {
                el.child(
                    h_flex()
                        .gap_1()
                        .text_size(to_rems(text::META))
                        .text_color(theme.muted_foreground)
                        .child(Spinner::new().xsmall())
                        .child(b),
                )
            })
            .child(
                button("android-back", Lucide::Undo2, "Back")
                    .on_click(cx.listener(|this, _, _, _| this.input(Input::Key("back")))),
            )
            .child(
                button("android-home", Lucide::House, "Home")
                    .on_click(cx.listener(|this, _, _, _| this.input(Input::Key("home")))),
            )
            .child(
                button("android-recents", Lucide::Layers, "Recent apps")
                    .on_click(cx.listener(|this, _, _, _| this.input(Input::Key("recents")))),
            )
            .child(
                button(
                    "android-shot",
                    Lucide::Camera,
                    "Screenshot into the message",
                )
                .on_click(cx.listener(|this, _, window, cx| this.screenshot_to_chat(window, cx))),
            )
            .when(d.is_emulator(), |el| {
                el.child(
                    button("android-stop", Lucide::Power, "Shut down")
                        .on_click(cx.listener(|this, _, window, cx| this.stop(window, cx))),
                )
            })
            .into_any_element()
    }

    fn mirror(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let focused = self.focus.is_focused(window);
        let area = self.area.clone();
        let entity = cx.entity().downgrade();
        let measure = canvas(
            move |bounds, _, cx| {
                let before = area.get();
                area.set(bounds);
                if before.size != bounds.size {
                    let entity = entity.clone();
                    cx.defer(move |cx| {
                        let _ = entity.update(cx, |_, cx| cx.notify());
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let layout = self
            .layout()
            .zip(self.frame.as_ref().map(|f| f.image.clone()));
        let waiting = self.frame.is_none();
        let capture_error = self.capture_error.clone();
        div()
            .id("android-mirror")
            .key_context("Android")
            .track_focus(&self.focus)
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .cursor_pointer()
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    this.pointer_down(e.position, window, cx)
                }),
            )
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, _| {
                if let Some(g) = this.gesture.as_mut() {
                    g.at = e.position;
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, e: &MouseUpEvent, _, cx| this.pointer_up(e.position, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, e: &MouseUpEvent, _, cx| this.pointer_up(e.position, cx)),
            )
            .on_scroll_wheel(cx.listener(|this, e: &ScrollWheelEvent, _, cx| this.scroll(e, cx)))
            .drag_over::<ExternalPaths>(|s, _, _, cx| s.bg(cx.theme().foreground.opacity(0.04)))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.dropped(paths, window, cx)
            }))
            .child(measure)
            .when_some(layout, |el, ((l, _, _), image)| {
                let s = l.screen;
                el.child(
                    div()
                        .absolute()
                        .left(s.origin.x - l.bezel)
                        .top(s.origin.y - l.bezel)
                        .w(s.size.width + l.bezel * 2.)
                        .h(s.size.height + l.bezel * 2.)
                        .rounded(l.radius + l.bezel)
                        .bg(rgb(0x0B0B0D))
                        .border_1()
                        .border_color(if focused {
                            theme.ring.opacity(0.7)
                        } else {
                            theme.border
                        })
                        .when(!fluent::WINDOWS, |el| el.shadow_lg())
                        .when(fluent::WINDOWS, |el| {
                            el.shadow(fluent::flyout_shadow(Vec::new(), cx))
                        }),
                )
                .child(
                    img(image)
                        .absolute()
                        .left(s.origin.x)
                        .top(s.origin.y)
                        .w(s.size.width)
                        .h(s.size.height)
                        .rounded(l.radius),
                )
            })
            .when(waiting, |el| {
                el.child(
                    v_flex()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .text_size(to_rems(text::LABEL))
                        .text_color(theme.muted_foreground)
                        .map(|el| match capture_error {
                            Some(e) => el.child(
                                div()
                                    .px_6()
                                    .text_center()
                                    .child(format!("Can't show this device's screen: {e}")),
                            ),
                            None => el
                                .child(Spinner::new().small())
                                .child("Connecting to the screen…"),
                        }),
                )
            })
            .into_any_element()
    }

    fn device_card(&self, d: &Device, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let key = d
            .serial
            .clone()
            .or_else(|| d.avd.clone())
            .unwrap_or_default();
        let starting = d.avd.is_some() && self.starting == d.avd;
        let status: AnyElement = match d.state {
            _ if starting => h_flex()
                .gap_1()
                .text_size(to_rems(text::META))
                .text_color(theme.muted_foreground)
                .child(Spinner::new().xsmall())
                .child("Starting…")
                .into_any_element(),
            State::Ready => {
                let serial = d.serial.clone();
                Button::new(SharedString::from(format!("android-show-{key}")))
                    .small()
                    .outline()
                    .label("Show")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.selected = serial.clone();
                        cx.notify();
                    }))
                    .into_any_element()
            }
            State::Off => {
                let avd = d.avd.clone().unwrap_or_default();
                Button::new(SharedString::from(format!("android-start-{key}")))
                    .small()
                    .outline()
                    .icon(Icon::new(Lucide::Power))
                    .label("Start")
                    .disabled(self.starting.is_some())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.start(avd.clone(), window, cx);
                    }))
                    .into_any_element()
            }
            other => div()
                .text_size(to_rems(text::META))
                .text_color(theme.muted_foreground)
                .child(other.words())
                .into_any_element(),
        };
        let detail = if d.is_emulator() {
            "Virtual device"
        } else {
            "Phone over USB"
        };
        h_flex()
            .id(SharedString::from(format!("android-card-{key}")))
            .px_2()
            .h(px(44.))
            .gap_2()
            .child(
                Icon::new(Lucide::Tablet)
                    .small()
                    .text_color(theme.muted_foreground),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(to_rems(text::LABEL))
                            .truncate()
                            .child(d.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(to_rems(text::META))
                            .text_color(theme.muted_foreground)
                            .child(detail),
                    ),
            )
            .child(status)
            .into_any_element()
    }

    fn device_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let mut col = v_flex()
            .id("android-devices")
            .test_support()
            .size_full()
            .overflow_y_scroll()
            .px_3()
            .py_4()
            .gap_2()
            .child(
                v_flex()
                    .px_1()
                    .pb_2()
                    .gap_1()
                    .child(div().text_size(to_rems(text::LABEL)).font_medium().child("Android"))
                    .child(
                        div()
                            .text_size(to_rems(text::META))
                            .text_color(theme.muted_foreground)
                            .child("Start a virtual device, or plug in a phone with USB debugging on. Click to tap, drag to swipe, type straight into the app, and drop an .apk to install it."),
                    ),
            );
        if let Some(Err(why)) = &self.accelerated {
            col = col.child(
                div()
                    .px_3()
                    .py_2()
                    .rounded(px(fluent::surface(radius::CARD)))
                    .bg(crate::palette::caution(cx).opacity(0.12))
                    .text_size(to_rems(text::META))
                    .child(why.clone()),
            );
        }
        for d in &self.devices {
            col = col.child(self.device_card(d, cx));
        }
        if self.devices.iter().all(|d| !d.is_emulator()) {
            col = col.child(self.setup_card(cx));
        }
        col.into_any_element()
    }

    /// Install the SDK (or what it lacks to run a virtual device) after the user accepts the
    /// licence.
    fn setup_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let has_sdk = self.sdk.is_some();
        let title = if has_sdk {
            "Make a virtual device"
        } else {
            "Install Android's emulator"
        };
        let mut body = v_flex()
            .id("android-setup")
            .test_support()
            .p_3()
            .gap_2()
            .rounded(px(fluent::surface(radius::CARD)))
            .border_1()
            .border_color(theme.border)
            .child(
                div()
                    .text_size(to_rems(text::LABEL))
                    .font_medium()
                    .child(title),
            );
        match &self.setup {
            Setup::Installing(label) => {
                body = body.child(
                    h_flex()
                        .gap_2()
                        .text_size(to_rems(text::META))
                        .text_color(theme.muted_foreground)
                        .child(Spinner::new().xsmall())
                        .child(label.clone()),
                );
            }
            Setup::Failed(e) => {
                body = body
                    .child(
                        div()
                            .text_size(to_rems(text::META))
                            .text_color(crate::palette::failed(cx))
                            .child(e.clone()),
                    )
                    .child(
                        Button::new("android-setup-retry")
                            .self_start()
                            .small()
                            .outline()
                            .label("Try again")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.read_plan(window, cx)),
                            ),
                    );
            }
            Setup::Idle(None) => {
                body = body
                    .child(
                        div()
                            .text_size(to_rems(text::META))
                            .text_color(theme.muted_foreground)
                            .child(if has_sdk {
                                "Trek downloads the emulator and an Android system image from Google into your Android SDK, and makes a phone-sized virtual device."
                            } else {
                                "Trek downloads Google's Android SDK (adb, the emulator and an Android system image) into its own folder, and makes a phone-sized virtual device. Android Studio isn't needed."
                            }),
                    )
                    .child(
                        Button::new("android-setup-read")
                            .self_start()
                            .small()
                            .outline()
                            .icon(Icon::new(Lucide::Download))
                            .label("Set up…")
                            .on_click(cx.listener(|this, _, window, cx| this.read_plan(window, cx))),
                    );
            }
            Setup::Idle(Some(Err(e))) => {
                body = body
                    .child(
                        div()
                            .text_size(to_rems(text::META))
                            .text_color(crate::palette::failed(cx))
                            .child(e.clone()),
                    )
                    .child(
                        Button::new("android-setup-retry")
                            .self_start()
                            .small()
                            .outline()
                            .label("Try again")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.read_plan(window, cx)),
                            ),
                    );
            }
            Setup::Idle(Some(Ok(plan))) => {
                let what: Vec<String> = plan.parts.iter().map(|p| p.display.clone()).collect();
                let plan_for_click = plan.clone();
                body = body
                    .child(
                        div()
                            .text_size(to_rems(text::META))
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "{} ({}), from dl.google.com. Downloading them means you accept the Android SDK License.",
                                what.join(", "),
                                plan.size_text()
                            )),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("android-setup-accept")
                                    .self_start()
                                    .small()
                                    .primary()
                                    .label("Accept and install")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.install(plan_for_click.clone(), window, cx)
                                    })),
                            )
                            .child(
                                Button::new("android-setup-license")
                                    .self_start()
                                    .small()
                                    .ghost()
                                    .icon(Icon::new(Lucide::ExternalLink))
                                    .label("Read the license")
                                    .on_click(|_, _, cx| cx.open_url(droid::LICENSE_URL)),
                            ),
                    );
            }
        }
        body.into_any_element()
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.looked {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .child(Spinner::new().small())
                .child(
                    div()
                        .text_size(to_rems(text::LABEL))
                        .text_color(cx.theme().muted_foreground)
                        .child("Looking for Android devices…"),
                )
                .into_any_element();
        }
        if let Some(avd) = self.starting.clone() {
            let slow = self.accelerated.as_ref().is_some_and(Result::is_err);
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .child(Spinner::new().small())
                .child(
                    div()
                        .text_size(to_rems(text::LABEL))
                        .child(format!("Starting {}…", droid::avd_words(&avd))),
                )
                .child(
                    div()
                        .px_6()
                        .text_center()
                        .text_size(to_rems(text::META))
                        .text_color(cx.theme().muted_foreground)
                        .child(if slow {
                            "Without the hypervisor this can take several minutes."
                        } else {
                            "The first start of a device takes about a minute."
                        }),
                )
                .into_any_element();
        }
        match self.live().cloned() {
            Some(d) => v_flex()
                .size_full()
                .child(self.toolbar(&d, cx))
                .child(self.mirror(window, cx))
                .into_any_element(),
            None => self.device_list(cx),
        }
    }
}

impl Render for AndroidPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let error = self.error.clone();
        v_flex()
            .id("android-panel")
            .size_full()
            .child(div().flex_1().min_h_0().child(self.body(window, cx)))
            .when_some(error, |el, e| {
                el.child(
                    h_flex()
                        .px_3()
                        .py_2()
                        .gap_2()
                        .border_t_1()
                        .border_color(theme.border)
                        .text_size(to_rems(text::META))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_color(crate::palette::failed(cx))
                                .child(e),
                        )
                        .child(
                            Button::new("android-error-close")
                                .ghost()
                                .xsmall()
                                .label("Dismiss")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.error = None;
                                    cx.notify();
                                })),
                        ),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: GPUI's glob exports its own `test` attribute.
    use super::{device_key, droid, fit, to_device};
    use gpui_kit::{point, px, size};

    #[test]
    fn the_screen_fits_the_panel_and_clicks_land_on_the_devices_pixels() {
        let l = fit(size(px(400.), px(900.)), 1080., 2400.).unwrap();
        let s = l.screen;
        assert!(
            (s.size.width.as_f32() / s.size.height.as_f32() - 0.45).abs() < 0.001,
            "it keeps its shape"
        );
        assert!(s.origin.x.as_f32() >= 0. && s.origin.y.as_f32() >= 0.);
        let centre = point(
            s.origin.x + s.size.width / 2.,
            s.origin.y + s.size.height / 2.,
        );
        let (x, y) = to_device(&l, 1080., 2400., centre).unwrap();
        assert!((x - 540.).abs() < 1. && (y - 1200.).abs() < 1., "{x},{y}");
        assert_eq!(
            to_device(&l, 1080., 2400., point(px(1.), px(1.))),
            None,
            "off the screen"
        );
        assert!(fit(size(px(30.), px(30.)), 1080., 2400.).is_none());
    }

    #[test]
    fn keys_that_arent_text_are_the_devices_own() {
        assert_eq!(device_key("backspace"), Some("delete"));
        assert_eq!(device_key("escape"), Some("back"));
        assert_eq!(device_key("a"), None);
        for k in [
            "delete",
            "forward_delete",
            "enter",
            "back",
            "tab",
            "up",
            "down",
            "left",
            "right",
        ] {
            assert!(droid::keycode(k).is_some(), "{k}");
        }
    }
}
