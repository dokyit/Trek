//! `trek-mcp computer` — computer use on macOS, Windows and Linux (X11): screenshots, the mouse
//! and keyboard, the window list and app launch. The tools, their arguments and what they answer
//! are the same on each; the platform does the work behind `desktop::Desktop`.

use std::time::Duration;

use serde_json::{Value, json};

use crate::desktop::{
    self, AppBundle, Button, Desktop, Input, Performed, Reading, RunningApp, Whereabouts,
    WindowInfo,
};
use crate::keys;
use crate::outline::{self, Action, Checked, Frame, Node, Refs, View};
use crate::rpc::{
    self, ToolDef, ToolResult, arg_f64, arg_point, arg_str, opt_f64, opt_str, point_schema, text,
    timing,
};
use crate::util::{MAX_IMAGE_SIDE, fmt_num};

const ACCESSIBILITY_ERROR: &str = "Accessibility permission is missing, so trek-mcp cannot control the mouse or keyboard. \
macOS may be showing a permission prompt for trek-mcp now — allow it in System Settings ▸ Privacy & Security ▸ Accessibility and try again \
(no restart needed). If nothing asked, grant it to the app that launched the agent (Trek, or your terminal) in that same list.";

const INSTRUCTIONS: &str = if cfg!(windows) {
    "Use these tools for apps on this computer, not another app's computer-use skill or CLI. Windows computer use for the primary display. Read the window in front with `elements` first: an outline \
whose controls carry refs (e12) that `press`, `click` and `type_text` act on (a ref lasts while its element stays; read \
again after the window changes); `wait` waits for text or an element. Take a `screenshot` when looks matter: it returns \
an image plus the coordinate scale. All x/y arguments to click, move_mouse, drag and scroll are pixel coordinates in the \
most recent full-screen screenshot (origin top-left), as frames are; trek-mcp converts them to screen pixels. Prefer \
`key` shortcuts (ctrl+c, alt+tab, win+r) and `open_app` over hunting for UI. Trek's own windows are off limits: clicks, \
drags and scrolls in them are refused, and so are keys while Trek is in front (bring the app you mean forward first)."
} else if cfg!(target_os = "linux") {
    "Use these tools for apps on this computer, not another app's computer-use skill or CLI. Linux computer use for the X11 screen. Read the window in front with `elements` first: an outline whose \
controls carry refs (e12) that `press`, `click` and `type_text` act on (a ref lasts while its element stays; read \
again after the window changes); `wait` waits for text or an element. Take a `screenshot` when looks matter: it returns \
an image plus the coordinate scale. All x/y arguments to click, move_mouse, drag and scroll are pixel coordinates in the \
most recent full-screen screenshot (origin top-left), as frames are; trek-mcp converts them to screen pixels. Prefer \
`key` shortcuts (ctrl+c, alt+tab) and `open_app` over hunting for UI. Trek's own windows are off limits: clicks, drags \
and scrolls in them are refused, and so are keys while Trek is in front (bring the app you mean forward first). In a \
Wayland session the screen, pointer and keys are refused, and the tool says so."
} else {
    "Use these tools for apps on this computer, not another app's computer-use skill or CLI. macOS computer use for the main display. Read the window in front with `elements` first: an outline whose \
controls carry refs (e12) that `press`, `click` and `type_text` act on (a ref lasts while its element stays; read \
again after the window changes); `wait` waits for text or an element. Take a `screenshot` when looks matter: it \
returns an image plus the coordinate scale. All x/y arguments to click, move_mouse, drag and scroll are pixel \
coordinates in the most recent full-screen screenshot (origin top-left), as frames are; trek-mcp converts them to \
screen points. Prefer `key` shortcuts and `open_app` over hunting for UI when possible. Trek's own windows are off \
limits: clicks, drags and scrolls in them are refused, and so are keys while Trek is in front (bring the app you mean \
forward first)."
};

/// Background use (macOS): the agent works in one window of its own, behind the user's.
const BACKGROUND_INSTRUCTIONS: &str = "Use these tools for apps on this computer, not another app's computer-use skill or CLI. macOS computer use in the background: you work in one app window of your own while the \
user keeps working in theirs. Your clicks, keys and scrolls reach only that window (the user's pointer and keyboard stay \
theirs, so never ask them to keep off the mouse). Pick the window first: open_app (it answers with its elements), or \
elements or screenshot with a window_id from list_windows. Elements are an outline whose controls carry refs (e12) for \
press, click and type_text; a ref lasts while its element stays. A press, click, key or typing answers with what it \
changed, so don't read elements again after one; send steps you already know together in one message. wait waits for \
text or an element. Take a screenshot when looks matter: it shows just that window, even when others cover it; x/y for \
click, move_mouse, drag and scroll are pixels in its latest screenshot (origin top-left), as frames are. Trek's own \
windows are off limits. Work only in apps the user isn't using: the app in front is theirs while they're at the Mac, \
if only reading, and acting there is refused until they switch. While they're away (screen locked or asleep, or 5 \
minutes idle) any app will do. Some apps (games, canvases) ignore input not from the real mouse: if one doesn't \
respond, say so rather than retrying; the user can switch computer use to work in front in Trek's settings.";

/// The screen is measured in pixels (Windows, per-monitor DPI aware, and Linux's X11) rather
/// than in the Mac's points.
const IN_PIXELS: bool = cfg!(any(windows, target_os = "linux"));

/// What a screen coordinate is: macOS moves the mouse in points, Windows and X11 in pixels.
const SCREEN_UNITS: &str = if IN_PIXELS { "pixels" } else { "points" };

const KEY_DESCRIPTION: &str = if cfg!(target_os = "linux") {
    "Press a key or shortcut, e.g. \"return\", \"escape\", \"tab\", \"up\", \"ctrl+shift+t\", \"ctrl+c\", \
\"alt+tab\", \"super+d\", \"f5\". Modifiers: ctrl, shift, alt, super (cmd is taken as ctrl). Keys: letters, digits, punctuation, \
return, tab, space, delete (backspace), forwarddelete, escape, up/down/left/right, home, end, pageup, pagedown, insert, \
f1-f24, numpad0-numpad9 (and numpadadd, numpadsubtract, numpadmultiply, numpaddivide, numpaddecimal, numpadenter), \
printscreen, pause, scrolllock, numlock, apps (the menu key), win (the Super key alone)."
} else if cfg!(windows) {
    "Press a key or shortcut, e.g. \"return\", \"escape\", \"tab\", \"up\", \"ctrl+shift+t\", \"ctrl+c\", \
\"alt+tab\", \"win+r\", \"f5\". Modifiers: ctrl, shift, alt, win (cmd is taken as ctrl). Keys: letters, digits, punctuation, \
return, tab, space, delete (backspace), forwarddelete, escape, up/down/left/right, home, end, pageup, pagedown, insert, \
f1-f24, numpad0-numpad9 (and numpadadd, numpadsubtract, numpadmultiply, numpaddivide, numpaddecimal), printscreen, pause, \
scrolllock, numlock, apps (the menu key), win (the Windows key alone)."
} else {
    "Press a key or shortcut, e.g. \"return\", \"escape\", \"tab\", \"up\", \"cmd+shift+t\", \"cmd+c\", \
\"alt+left\", \"f5\". Modifiers: cmd, shift, alt/option, ctrl, fn. Keys: letters, digits, punctuation, return, tab, space, \
delete (backspace), forwarddelete, escape, up/down/left/right, home, end, pageup, pagedown, f1-f20, numpad0-numpad9 (and \
numpadadd, numpadsubtract, numpadmultiply, numpaddivide, numpaddecimal, numpadequals, numpadenter)."
};

const BACKGROUND_KEY_DESCRIPTION: &str = "Press a key or shortcut in the window you work in, in the background (the user's \
front app keeps the keyboard), e.g. \"return\", \"escape\", \"tab\", \"up\", \"cmd+shift+t\", \"cmd+c\", \"alt+left\", \"f5\". \
Modifiers: cmd, shift, alt/option, ctrl, fn. Keys: letters, digits, punctuation, return, tab, space, delete (backspace), \
forwarddelete, escape, up/down/left/right, home, end, pageup, pagedown, f1-f20, numpad0-numpad9 (and numpadadd, \
numpadsubtract, numpadmultiply, numpaddivide, numpaddecimal, numpadequals, numpadenter).";

const OPEN_APP_DESCRIPTION: &str = if cfg!(target_os = "linux") {
    "Launch a Linux app by name, e.g. \"Files\", \"Firefox\", \"Text Editor\" (as its desktop entry names it), or \
by program name or path, e.g. \"gedit\", \"/usr/bin/xterm\". An app that's already running is brought forward instead."
} else if cfg!(windows) {
    "Launch a Windows app by name, e.g. \"Notepad\", \"Microsoft Edge\", \"Visual Studio Code\" (as named in the \
Start menu), or by program name or path, e.g. \"calc\", \"msedge\"."
} else {
    "Launch or activate a macOS app by name (like `open -a`), e.g. \"Safari\", \"Notes\", \"Xcode\"."
};

/// Maps full-screen screenshot pixels to logical screen points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mapping {
    /// Logical points per screenshot pixel.
    pub scale: f64,
    pub image_w: u32,
    pub image_h: u32,
    pub logical_w: f64,
    pub logical_h: f64,
}

impl Mapping {
    /// The mapping a full-screen screenshot of a `logical_w`×`logical_h`
    /// display would get (longest side ≤ `MAX_IMAGE_SIDE`, never upscaled).
    pub fn for_display(logical_w: f64, logical_h: f64) -> Self {
        let long = logical_w.max(logical_h).max(1.0);
        let target = long.round().min(MAX_IMAGE_SIDE as f64);
        let scale = long / target;
        Self {
            scale,
            image_w: (logical_w / scale).round() as u32,
            image_h: (logical_h / scale).round() as u32,
            logical_w,
            logical_h,
        }
    }

    pub fn from_image(logical_w: f64, logical_h: f64, image_w: u32, image_h: u32) -> Self {
        Self {
            scale: logical_w / image_w.max(1) as f64,
            image_w,
            image_h,
            logical_w,
            logical_h,
        }
    }

    /// Screenshot pixel → logical point, clamped onto the display.
    /// Errors if the point is clearly outside the screenshot.
    pub fn to_points(self, x: f64, y: f64) -> Result<(f64, f64), String> {
        let slack = 2.0;
        if !(x.is_finite() && y.is_finite())
            || x < -slack
            || y < -slack
            || x > self.image_w as f64 + slack
            || y > self.image_h as f64 + slack
        {
            return Err(format!(
                "Point ({}, {}) is outside the screenshot ({}x{}). Use pixel coordinates from the latest screenshot.",
                fmt_num(x),
                fmt_num(y),
                self.image_w,
                self.image_h
            ));
        }
        let px = (x * self.scale).clamp(0.0, (self.logical_w - 1.0).max(0.0));
        let py = (y * self.scale).clamp(0.0, (self.logical_h - 1.0).max(0.0));
        Ok((px, py))
    }
}

/// How the agent works the computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The real pointer and keyboard, on the whole screen.
    Front,
    /// In one window of its own, behind the user's (macOS): see `BACKGROUND_INSTRUCTIONS`.
    Background,
}

pub struct Computer {
    last: Option<Mapping>,
    /// Does the work: the real screen, mouse and keyboard, or in tests a fake that only records.
    desktop: Box<dyn Desktop>,
    mode: Mode,
    /// In the background: the window the agent works in, and how its latest screenshot maps to it.
    target: Option<Target>,
    /// Tells Trek what it's doing in the background, for its picture-in-picture window.
    report: Option<Reporter>,
    /// The user's messages end a wait.
    user: trek_ipc::UserWrote,
    /// When input was last posted behind, and how idle the user was just before (`user_idle`).
    posted: Option<(std::time::Instant, Option<Duration>)>,
    /// When a click or drag was last posted behind: the system may count it as a mouse press of
    /// the user's (`users_doing`).
    clicked: Option<std::time::Instant>,
    /// The window in front when a click or key was last posted behind, and the pid of the app it
    /// went to: a window of that app in front of it since, while the user did nothing, came up
    /// because of that input (`put_back_in_front`).
    front: Option<(WindowInfo, i64)>,
    /// The refs `elements` has given out, and the window they're of: another window's start
    /// afresh.
    refs: Refs,
    listed: Option<i64>,
    /// In the background: the window whose elements a reply last gave whole and unfiltered, and
    /// the lines it gave, for saying what an action changed since (`changed`).
    seen: Option<(i64, Vec<String>)>,
    /// The watches on apps just opened that are still to be kept, after the reply
    /// (`after_reply`).
    unsettled: Vec<Unsettled>,
    /// The last input or action behind that a reply is still to be written for.
    acted: Option<Acted>,
    /// What such a watch saw after its reply went out, for the next reply.
    late: String,
    /// What this call did that the agent didn't ask for in so many words (read x/y without a
    /// screenshot, scaled them to a resized window, found a reopened window), said with its reply.
    noted: Vec<String>,
    /// Windows seen by id (listed or worked in): their app and title, to find one again when its
    /// app closes it and opens it anew under another id.
    known: std::collections::HashMap<i64, (String, String)>,
    /// How long an app that was launched, or asked for one more window, is watched in all
    /// (`LAUNCH_SETTLE`, `SETTLE`); a test sets its own.
    launch_settle: Duration,
    window_settle: Duration,
    /// How long an app is watched after each input (`AFTER_INPUT`); a test sets its own.
    after_input: Duration,
    /// When the last call that failed was answered, or one sent with it (`TOGETHER`).
    failed: Option<std::time::Instant>,
    /// What this call did may not have been done, or not all of it (its reply says so).
    doubtful: bool,
    /// How soon after another a call was sent with it, not decided on after its answer.
    together: Duration,
    /// Until when the app last acted in is looked at every `LOOK`, whatever else there is to do:
    /// it may come in front of the user's window (`finish_looking`).
    looking: Option<std::time::Instant>,
}

/// An input or action behind, until its reply is written.
#[derive(Clone, Copy)]
struct Acted {
    at: std::time::Instant,
    /// Its app is listened to (`Desktop::listen`).
    listening: bool,
    /// What was acted on reads differently since: it did something, whatever else shows.
    shown: bool,
}

/// A watch on an app the agent has just opened that goes on after `open_app` has answered: the
/// app showed its window and stayed behind for `FIRST_SETTLE`, so the agent isn't kept waiting
/// for the rest of the watch (`Computer::after_reply`).
struct Unsettled {
    watch: Watch,
    /// The app, as a reply names it.
    app: String,
    /// When the whole watch began being timed, and the least it lasts from then.
    started: std::time::Instant,
    least: Duration,
    /// What the watch had seen when `open_app` answered, which that reply said.
    said: String,
}

/// The window background use works in. An app with no window yet has `id` 0: keys reach it,
/// nothing else does.
struct Target {
    window: WindowInfo,
    /// Window points per pixel of its latest screenshot; `None` until it has one.
    shot: Option<Mapping>,
    /// Where it was when last looked up.
    place: Place,
}

/// Where the window background use works in was at its last lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Place {
    /// On screen, on a Space that's showing.
    #[default]
    Here,
    /// On a Space that isn't showing: `full_screen` for an app's own full-screen Space.
    OtherSpace { full_screen: bool },
}

impl Place {
    /// How a sentence says where it is: "is on another Space".
    fn said(self) -> &'static str {
        match self {
            Place::Here => "is on screen",
            Place::OtherSpace { full_screen: false } => "is on another Space",
            Place::OtherSpace { full_screen: true } => "is full screen, on a Space of its own",
        }
    }
}

/// The watch kept on an app the agent opens, or has just clicked or typed in, so that it doesn't
/// take the front from the user (`Computer::look`): their window, the app, and what's been seen
/// of it so far.
struct Watch {
    /// The user's window: the one in front before the app could come forward.
    front: WindowInfo,
    /// The agent's app: its pid (0 until it's known, for one just launched) and its name.
    pid: i64,
    name: String,
    /// It was the active app before the watch began: staying so takes nothing from the user.
    was_active: bool,
    /// The app is being opened (else it was clicked or typed in): the reply says which.
    opening: bool,
    started: std::time::Instant,
    /// The windows as they lay when the app was last seen behind.
    behind: Vec<WindowInfo>,
    /// In front since (as far as it was seen), and whether with a window over the user's or
    /// only as the active app.
    since: Option<std::time::Instant>,
    by_window: bool,
    /// The put-backs asked for since it came forward: how many in a row with nothing to show
    /// for them, how many in all, what was in front at the last (a window over the user's,
    /// the app active), when that was, and the looks since.
    tries: u32,
    asks: u32,
    asked: (bool, bool),
    tried: Option<std::time::Instant>,
    looks: u32,
    /// How many times it came forward, and how long it was in front in all before it was
    /// seen behind again.
    came: u32,
    in_front: Duration,
    /// When it was last seen in front, and the looks that have found it behind since.
    last: Option<std::time::Instant>,
    quiet: u32,
    /// The app switcher's keys, as the looks find them on the keyboard: Command is held and
    /// Tab or ` went down during the hold (or the hold began before the watch could see), and
    /// when such a hold was last seen.
    switching: bool,
    switched: Option<std::time::Instant>,
    /// When it was last looked at.
    looked: std::time::Instant,
    /// Why the watch ended before its time.
    end: Option<End>,
}

/// How the user brought an app forward themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum By {
    /// A click on one of its windows.
    Window,
    /// A click in the Dock.
    Dock,
    /// The app switcher's keys: Command with Tab, or with ` for the next window.
    Keys,
}

/// How a `Watch` ended, when not with the app behind and quiet.
enum End {
    /// The user brought the app forward themselves: it's theirs now.
    Users(By),
    /// Put back `TRIES` times and still in front: with a window `above` the user's or only as
    /// the active app, and with the keyboard the user's app's again or not (`None`: unknown).
    Stays {
        above: bool,
        users_keyboard: Option<bool>,
    },
    /// Putting the user's window back failed.
    Failed(String),
    /// Still coming forward when the watch ran out (`WATCH_MAX`): put back each time so far.
    Keeps,
}

impl Watch {
    /// Whether `w` is a window of the agent's app (and not the user's own window, when the app
    /// is one and the same).
    fn is_apps(&self, w: &WindowInfo) -> bool {
        w.id != self.front.id
            && !is_trek(w)
            && if self.pid > 0 {
                w.pid == self.pid
            } else {
                is_app(&w.owner, &self.name)
            }
    }

    /// What the watch saw, for the reply, of the app called `app`: nothing when it never came
    /// forward.
    fn said(&self, app: &str) -> String {
        let theirs = &self.front.owner;
        let opened = if self.opening { " when it opened" } else { "" };
        match &self.end {
            Some(End::Users(by)) => {
                let how = match by {
                    By::Window => format!("clicked {app}'s window forward themselves"),
                    By::Dock => format!("clicked in the Dock and brought {app} forward themselves"),
                    By::Keys => format!("switched to {app} themselves, with Command-Tab"),
                };
                format!(" The user {how}, so it was left in front: it's theirs to use now.")
            }
            Some(End::Failed(e)) => format!(
                " Note: {app}'s window came to the front{opened}, in front of the user's {theirs} window, and couldn't be put back ({e}). Tell the user it's in their way."
            ),
            Some(End::Stays {
                above: true,
                users_keyboard,
            }) => {
                let keyboard = match users_keyboard {
                    Some(true) => {
                        format!(
                            " ({app} isn't the active app, so the keyboard is still the user's)"
                        )
                    }
                    Some(false) => {
                        format!(" ({app} is the active app too, so what the user types goes to it)")
                    }
                    None => String::new(),
                };
                format!(
                    " Note: {app}'s window came to the front{opened} and stays there, in front of the user's {theirs} window rather than behind it{keyboard}. Tell the user it's in their way."
                )
            }
            Some(End::Stays { above: false, .. }) => format!(
                " Note: {app} made itself the active app{opened} and stays so: what the user types goes to it, not to their {theirs} window. Tell the user."
            ),
            None | Some(End::Keeps) if self.came == 0 => String::new(),
            end => {
                let (did, undone, was) = if self.by_window {
                    (
                        "brought its window forward",
                        format!("it was put back behind the user's {theirs} window"),
                        "in front",
                    )
                } else {
                    (
                        "made itself the active app",
                        format!("the user's {theirs} window was made active again"),
                        "the active app",
                    )
                };
                let time = about(self.in_front);
                let mut said = match self.came {
                    1 => format!(" {app} {did}; {undone}. It was {was} for {time}."),
                    n => format!(
                        " {app} {did} {n} times; each time {undone}. It was {was} for {time} in all."
                    ),
                };
                if matches!(end, Some(End::Keeps)) {
                    said.push_str(" It may do so again: tell the user if it stays in their way.");
                }
                said
            }
        }
    }
}

/// A short time as a reply says it: "about 40 ms", "under 10 ms".
fn about(time: Duration) -> String {
    match time.as_millis() {
        0..10 => "under 10 ms".into(),
        ms => format!("about {} ms", (ms + 5) / 10 * 10),
    }
}

/// Sleep, unless for no time at all (as tests have it).
fn sleep(time: Duration) {
    if !time.is_zero() {
        std::thread::sleep(time);
    }
}

impl Default for Computer {
    fn default() -> Self {
        let desktop: Box<dyn Desktop> = Box::new(desktop::Native::default());
        let refs = Refs::new("elements").wary(desktop.works_behind());
        let asked = std::env::var(trek_ipc::ENV_COMPUTER_MODE)
            .is_ok_and(|m| m == trek_ipc::COMPUTER_BACKGROUND);
        let mode = if asked && desktop.works_behind() {
            Mode::Background
        } else {
            Mode::Front
        };
        let report = (mode == Mode::Background)
            .then(trek_ipc::Client::from_env)
            .flatten()
            .map(Reporter::start);
        Self {
            last: None,
            desktop,
            mode,
            target: None,
            report,
            user: trek_ipc::UserWrote::from_env(),
            posted: None,
            clicked: None,
            front: None,
            refs,
            listed: None,
            seen: None,
            unsettled: vec![],
            acted: None,
            late: String::new(),
            noted: vec![],
            known: Default::default(),
            launch_settle: LAUNCH_SETTLE,
            window_settle: SETTLE,
            after_input: AFTER_INPUT,
            looking: None,
            failed: None,
            doubtful: false,
            together: TOGETHER,
        }
    }
}

impl Computer {
    /// Computer use as a session given it in the background sees it (`prompt_budget`).
    #[cfg(all(test, target_os = "macos"))]
    pub(crate) fn in_background() -> Self {
        Self {
            mode: Mode::Background,
            ..Self::default()
        }
    }
}

/// Tells Trek what background use is doing (`trek_ipc::COMPUTER_ACTIVITY`), on a thread of its
/// own and best effort: a Trek that's slow or gone never holds up or fails a tool call. When
/// reports pile up only the latest is sent.
struct Reporter {
    tx: std::sync::mpsc::Sender<Value>,
}

impl Reporter {
    fn start(client: trek_ipc::Client) -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<Value>();
        std::thread::spawn(move || {
            let mut conn: Option<trek_ipc::Connection> = None;
            while let Ok(mut activity) = rx.recv() {
                while let Ok(newer) = rx.try_recv() {
                    activity = newer;
                }
                if conn.is_none() {
                    conn = client.connect().ok();
                }
                if conn
                    .as_mut()
                    .is_some_and(|c| c.call(trek_ipc::COMPUTER_ACTIVITY, &activity).is_err())
                {
                    conn = None;
                }
            }
        });
        Self { tx }
    }
}

/// A report of one step in window `w`: `point` (and a drag's `from`) in its own coordinates.
fn activity(
    action: &str,
    detail: String,
    w: &WindowInfo,
    point: Option<(f64, f64)>,
    from: Option<(f64, f64)>,
) -> Value {
    let at = |p: Option<(f64, f64)>| p.map(|(x, y)| json!({"x": x, "y": y}));
    json!({
        "action": action,
        "detail": detail,
        "window": {"id": w.id, "pid": w.pid, "app": w.owner, "title": w.title, "x": w.x, "y": w.y, "width": w.w, "height": w.h},
        "point": at(point),
        "from": at(from),
    })
}

/// What's typed, as the picture-in-picture window says it: the start of it, on one line.
fn typing(text: &str) -> String {
    const SHOWN: usize = 32;
    let one_line: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let one_line = one_line.trim();
    let mut shown: String = one_line.chars().take(SHOWN).collect();
    if one_line.chars().count() > SHOWN {
        shown.push('…');
    }
    format!("Typing “{shown}”")
}

/// Whether window owner `owner` is the app the agent named (`Safari`, `/Applications/Safari.app`,
/// `chrome` for Google Chrome).
fn is_app(owner: &str, name: &str) -> bool {
    let name = name.trim().trim_end_matches('/');
    let name = name.rsplit('/').next().unwrap_or(name);
    let name = name.strip_suffix(".app").unwrap_or(name).to_lowercase();
    let owner = owner.to_lowercase();
    !name.is_empty() && (owner == name || (name.chars().count() >= 4 && owner.contains(&name)))
}

/// How long `open_app` waits in the background for the app's window to appear.
const WINDOW_WAIT: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 8000 });

/// Said when an agent points at Trek itself.
const OWN_WINDOW: &str = "That's in Trek's own window. Agents don't operate Trek itself: its approvals, questions and settings are the user's to answer. Ask the user, or work in another app's window.";

/// Said when the agent asks to open Trek itself.
const OWN_OPEN: &str = "That's Trek itself. Agents don't operate Trek: its approvals, questions and settings are the user's to answer. Ask the user, or work in another app.";

/// Said when the agent picks one of Trek's windows to work in, in the background.
const OWN_WINDOW_BEHIND: &str = "That's one of Trek's own windows. Agents don't operate Trek itself: its approvals, questions and settings are the user's to answer. Ask the user, or work in another app's window.";

/// Said when an action in the background has no window to go to.
const NO_WINDOW: &str = "No window picked yet. In the background you work in one window of your own: call open_app, or list_windows and then screenshot with a window_id.";

/// Said when the window background use works in has changed size since its screenshot.
const RESIZED: &str = "The window changed size since your last screenshot of it, so those coordinates may be off. Take a new screenshot first.";

/// Whether window `w` is another size than the screenshot `m` was taken of.
fn resized(m: Mapping, w: &WindowInfo) -> bool {
    (m.logical_w - w.w).abs() > 1.0 || (m.logical_h - w.h).abs() > 1.0
}

/// How far a window may grow or shrink, in points each way, and its points still be where its
/// last screenshot showed them: content stays put from the top left.
const NUDGE: f64 = 4.0;

/// The mapping for x/y from screenshot `m` on window `w`, which changed size since, where that's
/// safe, and what to tell the agent: a nudge of a few points keeps every point where it was
/// (pinned to the top left); a change of scale alone (the same shape, larger or smaller, as an
/// app that scales what it draws does) scales the points with it. Any other change moves things
/// in ways x/y can't follow: `None`.
fn rescaled(m: Mapping, w: &WindowInfo) -> Option<(Mapping, String)> {
    let (was_w, was_h) = (m.logical_w, m.logical_h);
    let said = |how: &str| {
        format!(
            "(The window changed size since your last screenshot, from {}x{} to {}x{} points: {how}. Take a new screenshot if it missed.)",
            fmt_num(was_w),
            fmt_num(was_h),
            fmt_num(w.w),
            fmt_num(w.h)
        )
    };
    if (was_w - w.w).abs() <= NUDGE && (was_h - w.h).abs() <= NUDGE {
        let now = Mapping {
            logical_w: w.w,
            logical_h: w.h,
            ..m
        };
        return Some((now, said("x/y were kept, a few points either way")));
    }
    // The shape x/y were read in: the screenshot's own.
    let (iw, ih) = (m.image_w as f64, m.image_h as f64);
    if iw <= 0.0 || ih <= 0.0 || w.w <= 0.0 || w.h <= 0.0 {
        return None;
    }
    if ((w.w / w.h) / (iw / ih) - 1.0).abs() <= 0.005 {
        let now = Mapping::from_image(w.w, w.h, m.image_w, m.image_h);
        return Some((now, said("the same shape, so x/y were scaled with it")));
    }
    None
}

/// Said when the keys would go to Trek itself.
const OWN_KEYS: &str = "Trek's own window is in front, so the keys would go to Trek. Agents don't operate Trek itself. Bring the app you mean forward first (open_app, or a click in its window).";

/// Whether an app is Trek: the app's name on macOS, `trek.exe` on Windows, or a build run from
/// the repository. Or one this session may not use either (`trek_ipc::ENV_COMPUTER_KEEP_OFF`):
/// it's kept off both the same way.
fn is_trek_app(owner: &str) -> bool {
    owner.eq_ignore_ascii_case("trek") || kept_off(owner)
}

/// Whether app `owner` is one Trek keeps this session off, a bot's off Messages.
fn kept_off(owner: &str) -> bool {
    static APPS: std::sync::LazyLock<Vec<String>> = std::sync::LazyLock::new(|| match cfg!(test) {
        true => off_limits("Kept Off/ com.example.KeptOff/"),
        false => off_limits(&std::env::var(trek_ipc::ENV_COMPUTER_KEEP_OFF).unwrap_or_default()),
    });
    APPS.iter().any(|a| *a == owner.to_lowercase())
}

/// The apps in [`trek_ipc::ENV_COMPUTER_KEEP_OFF`]'s value.
fn off_limits(value: &str) -> Vec<String> {
    (value.split('/').map(|a| a.trim().to_lowercase()))
        .filter(|a| !a.is_empty())
        .collect()
}

/// What's said for a window of `owner`'s that's off limits: `own` when it's Trek's.
fn off_words(owner: &str, own: &str) -> String {
    match kept_off(owner) {
        true => kept_off_words(owner),
        false => own.to_string(),
    }
}

/// Whether `open_app`'s `name`, a path or a bundle id of it too, is an app this session is kept
/// off.
fn names_kept_off(name: &str) -> bool {
    let base = name.trim().trim_end_matches('/');
    let base = base.rsplit('/').next().unwrap_or(base).to_lowercase();
    kept_off(base.strip_suffix(".app").unwrap_or(&base))
}

/// Said when a session asks for an app Trek keeps it off.
fn kept_off_words(app: &str) -> String {
    format!(
        "{app} is off limits to this session: what's in it is only for the tools the owner gave you, which ask them first. Nothing was done."
    )
}

/// Whether `open_app`'s `name` asks for Trek itself: `Trek` in any case, `trek.exe`, or a path
/// whose last part is one of those or `Trek.app`.
fn names_trek(name: &str) -> bool {
    let name = name.trim().trim_end_matches(['/', '\\']);
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let lower = base.to_ascii_lowercase();
    let stem = lower.strip_suffix(".app").unwrap_or(&lower);
    stem == "trek" || lower == "trek.exe"
}

fn is_trek(w: &WindowInfo) -> bool {
    is_trek_app(&w.owner)
}

/// The window a click at (`x`, `y`) in screen points would land in: the frontmost holding it.
fn window_at(windows: &[WindowInfo], x: f64, y: f64) -> Option<&WindowInfo> {
    windows
        .iter()
        .find(|w| x >= w.x && x < w.x + w.w && y >= w.y && y < w.y + w.h)
}

impl Computer {
    /// Refuses a mouse action at any of `points` (screen points) that would land in a window
    /// of Trek's. An agent with the mouse could otherwise approve its own requests there, or
    /// give itself Full access in Settings. When the windows can't be listed, nothing is done:
    /// better no click than one nobody checked.
    fn keep_off_trek(&self, points: &[(f64, f64)]) -> Result<(), String> {
        let windows = self.desktop.windows().map_err(|e| {
            format!("Couldn't check which window that is ({e}), so nothing was done.")
        })?;
        let in_trek = |&(x, y): &(f64, f64)| {
            window_at(&windows, x, y).is_some_and(is_trek)
                || self.desktop.owner_at(x, y).is_some_and(|o| is_trek_app(&o))
        };
        if points.iter().any(in_trek) {
            return Err(OWN_WINDOW.into());
        }
        Ok(())
    }

    /// Refuses keys while Trek's own window is the one in front (they'd be typed into Trek).
    fn keep_keys_off_trek(&self) -> Result<(), String> {
        let front = self.desktop.key_window().map_err(|e| {
            format!("Couldn't check which window is in front ({e}), so nothing was typed.")
        })?;
        if front.as_ref().is_some_and(is_trek) {
            return Err(OWN_KEYS.into());
        }
        Ok(())
    }
}

/// The app `open_app` is asked for: its `name`, or what an agent that guessed at the argument
/// called it. Answering "missing `name`" costs it a whole turn to say the same thing again.
fn app_named(args: &Value) -> Result<&str, String> {
    [
        "name",
        "app",
        "app_name",
        "application",
        "bundle_id",
        "path",
    ]
    .into_iter()
    .find_map(|key| opt_str(args, key))
    .map_or_else(|| arg_str(args, "name"), Ok)
}

/// Tools that post mouse or keyboard events or read a window's elements, and so need
/// Accessibility (`wait` only when it waits on the elements). Screenshots need Screen Recording
/// instead (checked when capturing); the rest need nothing.
fn needs_accessibility(tool: &str, args: &Value) -> bool {
    matches!(
        tool,
        "click" | "move_mouse" | "drag" | "scroll" | "type_text" | "key" | "elements" | "press"
    ) || (tool == "wait" && waits_on_elements(args))
}

/// Whether a `wait` is for text or an element rather than for a time.
fn waits_on_elements(args: &Value) -> bool {
    ["text", "element"]
        .iter()
        .any(|k| args.get(k).is_some_and(|v| !v.is_null()))
}

/// Longest side of a full-screen screenshot: the display's size in points (so one screenshot
/// pixel is one point where it fits), capped at `MAX_IMAGE_SIDE`. A Retina capture comes back at
/// twice that and is scaled down to it.
fn full_side(logical_w: f64, logical_h: f64) -> u32 {
    logical_w.max(logical_h).round().min(MAX_IMAGE_SIDE as f64) as u32
}

/// What the model is told with a full-screen screenshot.
fn full_info(
    iw: u32,
    ih: u32,
    lw: f64,
    lh: f64,
    physical: Option<(u64, u64)>,
    m: Mapping,
    note: &str,
) -> String {
    let physical = physical
        .map(|(pw, ph)| format!(", {pw}x{ph} physical pixels"))
        .unwrap_or_default();
    let units = if IN_PIXELS {
        "pixels"
    } else {
        "logical points"
    };
    format!(
        "Screenshot of the main display: {iw}x{ih} px. Screen: {}x{} {units}{physical}. \
Scale: 1 screenshot px = {} {SCREEN_UNITS}. Pass screenshot pixel coordinates (origin top-left) to click, move_mouse, drag \
and scroll; trek-mcp converts them to screen {SCREEN_UNITS}.{note}",
        fmt_num(lw),
        fmt_num(lh),
        fmt_num(m.scale),
    )
}

/// What the model is told with a zoom: the region `(x0, y0, rw, rh)` in screen points, rendered
/// at `iw`×`ih`, and how to map a point in the zoom back to full-screenshot pixels.
fn region_info(
    region_pts: (f64, f64, f64, f64),
    iw: u32,
    ih: u32,
    m: Mapping,
    note: &str,
) -> String {
    let (x0, y0, rw, rh) = region_pts;
    let (sx, sy, sw, sh) = (x0 / m.scale, y0 / m.scale, rw / m.scale, rh / m.scale);
    format!(
        "Zoomed view of screenshot region x={} y={} width={} height={} (screen {SCREEN_UNITS} {},{} {}x{}), \
rendered at {iw}x{ih} px. This is for reading detail only: click/drag/scroll coordinates still use the full-screen \
screenshot space. A point (u, v) in this image is at full-screenshot ({} + u*{}, {} + v*{}).{note}",
        fmt_num(sx),
        fmt_num(sy),
        fmt_num(sw),
        fmt_num(sh),
        fmt_num(x0),
        fmt_num(y0),
        fmt_num(rw),
        fmt_num(rh),
        fmt_num(sx),
        fmt_num(sw / iw.max(1) as f64),
        fmt_num(sy),
        fmt_num(sh / ih.max(1) as f64),
    )
}

/// A zoom's area in screen points from a region in full-screenshot pixels.
fn region_points(
    m: Mapping,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) -> Result<(f64, f64, f64, f64), String> {
    if w <= 0.0 || h <= 0.0 {
        return Err("region width and height must be positive".into());
    }
    let (x0, y0) = m.to_points(x, y)?;
    let (x1, y1) = m.to_points(x + w, y + h)?;
    Ok((x0, y0, (x1 - x0).max(1.0), (y1 - y0).max(1.0)))
}

impl Computer {
    fn mapping(&self) -> Mapping {
        self.last.unwrap_or_else(|| {
            let d = self.desktop.display();
            Mapping::for_display(d.width, d.height)
        })
    }

    fn screenshot(&mut self, args: &Value) -> ToolResult {
        let display = self.desktop.display();
        let (lw, lh) = (display.width, display.height);

        let region = match args.get("region") {
            None | Some(Value::Null) => None,
            Some(r) => Some((
                arg_f64(r, "x")?,
                arg_f64(r, "y")?,
                arg_f64(r, "width")?,
                arg_f64(r, "height")?,
            )),
        };

        match region {
            None => {
                let shot = self.desktop.capture(None, full_side(lw, lh))?;
                let m = Mapping::from_image(lw, lh, shot.width, shot.height);
                self.last = Some(m);
                let info = full_info(
                    shot.width,
                    shot.height,
                    lw,
                    lh,
                    display.physical,
                    m,
                    shot.note,
                );
                Ok(vec![rpc::image_png(shot.png_base64), text(info)])
            }
            // Region → screen points, through the full-screen mapping.
            Some((x, y, w, h)) => {
                let region = region_points(self.mapping(), x, y, w, h)?;
                let shot = self.desktop.capture(Some(region), MAX_IMAGE_SIDE)?;
                let info = region_info(region, shot.width, shot.height, self.mapping(), shot.note);
                Ok(vec![rpc::image_png(shot.png_base64), text(info)])
            }
        }
    }

    fn click(&mut self, args: &Value) -> ToolResult {
        let (x, y) = (arg_f64(args, "x")?, arg_f64(args, "y")?);
        let button = args.get("button").and_then(Value::as_str).unwrap_or("left");
        let count = opt_f64(args, "count")?.unwrap_or(1.0) as i64;
        if !(1..=3).contains(&count) {
            return Err("count must be 1 (single), 2 (double) or 3 (triple)".into());
        }
        let btn = match button {
            "left" => Button::Left,
            "right" => Button::Right,
            other => {
                return Err(format!(
                    "Unknown button {other:?}; use \"left\" or \"right\""
                ));
            }
        };
        let (px, py) = self.mapping().to_points(x, y)?;
        self.keep_off_trek(&[(px, py)])?;
        self.desktop.click(px, py, btn, count as u32)?;
        let what = match count {
            2 => "Double-clicked",
            3 => "Triple-clicked",
            _ => "Clicked",
        };
        Ok(vec![text(format!(
            "{what} {button} at ({}, {}) (screen {SCREEN_UNITS} {}, {}).",
            fmt_num(x),
            fmt_num(y),
            fmt_num(px),
            fmt_num(py)
        ))])
    }

    fn move_mouse(&mut self, args: &Value) -> ToolResult {
        let (x, y) = (arg_f64(args, "x")?, arg_f64(args, "y")?);
        let (px, py) = self.mapping().to_points(x, y)?;
        self.desktop.move_to(px, py)?;
        Ok(vec![text(format!(
            "Moved mouse to ({}, {}).",
            fmt_num(x),
            fmt_num(y)
        ))])
    }

    fn drag(&mut self, args: &Value) -> ToolResult {
        let (fx, fy) = arg_point(args, "from")?;
        let (tx, ty) = arg_point(args, "to")?;
        let m = self.mapping();
        let a = m.to_points(fx, fy)?;
        let b = m.to_points(tx, ty)?;
        self.keep_off_trek(&[a, b])?;
        self.desktop.drag(a, b)?;
        self.refs.scrolled();
        Ok(vec![text(format!(
            "Dragged from ({}, {}) to ({}, {}).",
            fmt_num(fx),
            fmt_num(fy),
            fmt_num(tx),
            fmt_num(ty)
        ))])
    }

    fn scroll(&mut self, args: &Value) -> ToolResult {
        let (x, y) = (arg_f64(args, "x")?, arg_f64(args, "y")?);
        let dx = opt_f64(args, "dx")?.unwrap_or(0.0).round() as i32;
        let dy = opt_f64(args, "dy")?.unwrap_or(0.0).round() as i32;
        if dx == 0 && dy == 0 {
            return Err("scroll needs a non-zero dx or dy".into());
        }
        let (px, py) = self.mapping().to_points(x, y)?;
        self.keep_off_trek(&[(px, py)])?;
        self.desktop.scroll(px, py, dx, dy)?;
        self.refs.scrolled();
        Ok(vec![text(format!(
            "Scrolled dx={dx} dy={dy} lines at ({}, {}).",
            fmt_num(x),
            fmt_num(y)
        ))])
    }

    fn type_text(&mut self, args: &Value) -> ToolResult {
        let s = arg_str(args, "text")?;
        if s.is_empty() {
            return Err("text is empty".into());
        }
        self.keep_keys_off_trek()?;
        self.desktop.type_text(s)?;
        Ok(vec![text(format!(
            "Typed {} characters.",
            s.chars().count()
        ))])
    }

    fn key(&mut self, args: &Value) -> ToolResult {
        let combo = arg_str(args, "combo")?;
        let parsed = keys::parse(combo)?;
        self.keep_keys_off_trek()?;
        self.desktop.key(&parsed)?;
        if scrolls(combo) {
            self.refs.scrolled();
        }
        Ok(vec![text(format!("Pressed {combo}."))])
    }

    fn open_app(&mut self, args: &Value) -> ToolResult {
        let name = app_named(args)?.trim();
        if name.is_empty() {
            return Err("name is empty".into());
        }
        if names_trek(name) {
            return Err(OWN_OPEN.into());
        }
        if names_kept_off(name) {
            return Err(kept_off_words(name));
        }
        self.desktop
            .open_app(name)
            .map_err(|e| format!("Could not open {name:?}: {e}"))?;
        Ok(vec![text(format!(
            "Opened {name}. Take a screenshot to see it (it may take a moment to appear)."
        ))])
    }

    fn list_windows(&mut self) -> ToolResult {
        let mut windows = self.desktop.windows()?;
        // Their titles say who the owner is writing to.
        windows.retain(|w| !kept_off(&w.owner));
        for w in &windows {
            self.known.insert(w.id, (w.owner.clone(), w.title.clone()));
        }
        let m = self.mapping();
        let working_in = self
            .target
            .as_ref()
            .map(|t| t.window.id)
            .filter(|_| self.mode == Mode::Background);
        let list: Vec<Value> = windows
            .iter()
            .map(|w| {
                let mut v = json!({
                    "app": w.owner,
                    "title": w.title,
                    "pid": w.pid,
                    "window_id": w.id,
                    "bounds_points": {"x": w.x, "y": w.y, "width": w.w, "height": w.h},
                    "bounds_screenshot": {
                        "x": (w.x / m.scale).round(),
                        "y": (w.y / m.scale).round(),
                        "width": (w.w / m.scale).round(),
                        "height": (w.h / m.scale).round(),
                    },
                });
                if working_in == Some(w.id) {
                    v["working_in"] = json!(true);
                }
                v
            })
            .collect();
        // Only the Mac asks for a permission before it gives titles.
        let titles = if cfg!(target_os = "macos") {
            " Window titles are empty without Screen Recording permission."
        } else {
            ""
        };
        let units = if IN_PIXELS {
            " bounds_points is in screen pixels."
        } else {
            ""
        };
        let header = match self.mode {
            Mode::Front => format!(
                "{} on-screen windows, front to back. bounds_screenshot uses screenshot pixel coordinates (scale {}).{units}{titles}",
                list.len(),
                fmt_num(m.scale)
            ),
            Mode::Background => format!(
                "{} on-screen windows, front to back. In the background you work in one of them: pass its window_id to screenshot (working_in marks the one you're in). Trek's windows are off limits.{titles}{}",
                list.len(),
                self.unlisted(&windows)
            ),
        };
        let lines: Vec<String> = list.iter().map(Value::to_string).collect();
        Ok(vec![text(format!("{header}\n{}", lines.join("\n")))])
    }

    /// For the window list's header: the window the agent works in, when it's open on another
    /// Space and so not among `listed`.
    fn unlisted(&self, listed: &[WindowInfo]) -> String {
        let Some(t) = self.target.as_ref().filter(|t| t.window.id != 0) else {
            return String::new();
        };
        if listed.iter().any(|w| w.id == t.window.id) {
            return String::new();
        }
        match self.desktop.whereabouts(t.window.id) {
            Ok(Whereabouts::OtherSpace { full_screen, .. }) => format!(
                " The window you work in, {}'s window_id {}, {}, so it isn't listed; it's still yours.",
                t.window.owner,
                t.window.id,
                Place::OtherSpace { full_screen }.said()
            ),
            _ => String::new(),
        }
    }
}

/// Background use: one window, behind the user's.
impl Computer {
    fn tell(&self, activity: Value) {
        if let Some(r) = &self.report {
            let _ = r.tx.send(activity);
        }
    }

    /// The window being worked in, as it is now: on screen, or on another Space (still the
    /// target; `place` says which). Closed, minimised or hidden: it's forgotten, and the agent is
    /// told what became of it and to pick another.
    fn working_window(&mut self) -> Result<WindowInfo, String> {
        let Some(t) = &self.target else {
            return Err(NO_WINDOW.into());
        };
        if t.window.id == 0 {
            return Err(format!(
                "{} has no window yet, so there's nothing to point at: keys reach it (cmd+n opens a window in most apps), then list_windows and screenshot with its window_id.",
                t.window.owner
            ));
        }
        let (id, owner, title) = (t.window.id, t.window.owner.clone(), t.window.title.clone());
        let (w, place) = match self.find(id)? {
            Whereabouts::OnScreen(w) => (w, Place::Here),
            Whereabouts::OtherSpace {
                window,
                full_screen,
            } => (window, Place::OtherSpace { full_screen }),
            Whereabouts::Closed => match self.reopened(id) {
                // Its screenshot still holds where it's the same size.
                Some(w) => {
                    let shot = self
                        .target
                        .as_ref()
                        .and_then(|t| t.shot)
                        .filter(|m| !resized(*m, &w));
                    self.target = Some(Target {
                        window: w.clone(),
                        shot,
                        place: Place::Here,
                    });
                    (w, Place::Here)
                }
                None => {
                    self.target = None;
                    return Err(gone(&owner, &title, &Whereabouts::Closed));
                }
            },
            other => {
                self.target = None;
                return Err(gone(&owner, &title, &other));
            }
        };
        if is_trek(&w) {
            return Err(off_words(&w.owner, OWN_WINDOW_BEHIND));
        }
        if let Some(t) = &mut self.target {
            t.window = w.clone();
            t.place = place;
        }
        Ok(w)
    }

    /// Window `id`, wherever it is. One the system lists but doesn't show gets `OPENING` to come
    /// on screen before it's taken for gone: a window just opened can be off screen for a few
    /// seconds.
    fn find(&mut self, id: i64) -> Result<Whereabouts, String> {
        let deadline = std::time::Instant::now() + OPENING;
        loop {
            let found = self.desktop.whereabouts(id)?;
            if !matches!(found, Whereabouts::NotShowing(_)) || std::time::Instant::now() >= deadline
            {
                return Ok(found);
            }
            self.pause(OPENING_POLL);
        }
    }

    /// Where the working window is, for the end of a reply: nothing when it's on screen.
    fn elsewhere(&self) -> String {
        match self.target.as_ref() {
            Some(t) if t.place != Place::Here => format!(
                " {}'s window {}, out of the user's sight.",
                t.window.owner,
                t.place.said()
            ),
            _ => String::new(),
        }
    }

    /// The working window and the mapping of its latest screenshot, for a pointer action.
    ///
    /// Without a screenshot of the window yet (picked by `window_id` or `elements`, or the
    /// server started again), x/y are read as pixels of the screenshot it would get: the pixels
    /// its elements' frames are in. A window that changed size since its screenshot gets x/y
    /// scaled to it where that's safe (`rescaled`), and refused where it isn't.
    fn pointing(&mut self) -> Result<(WindowInfo, Mapping), String> {
        let w = self.working_window()?;
        let m = match self.target.as_ref().and_then(|t| t.shot) {
            None => {
                let m = Mapping::for_display(w.w, w.h);
                self.noted.push(format!(
                    "(There was no screenshot of {}'s window yet, so x/y were taken as pixels of the {}x{} screenshot it gets, the pixels its elements' frames are in. Take a screenshot if that wasn't where you meant.)",
                    w.owner, m.image_w, m.image_h
                ));
                m
            }
            Some(m) if resized(m, &w) => {
                let Some((now, how)) = rescaled(m, &w) else {
                    return Err(RESIZED.into());
                };
                self.noted.push(how);
                now
            }
            Some(m) => m,
        };
        if let Some(t) = &mut self.target {
            t.shot = Some(m);
        }
        self.keep_out_of_users_app(&w)?;
        Ok((w, m))
    }

    /// Work in window `id` from now on (a `window_id` given to `screenshot` or `elements`):
    /// refused for Trek's own, and for one that's closed or put away.
    fn pick_window(&mut self, id: i64) -> Result<(), String> {
        let found = self.find(id)?;
        let w = match &found {
            Whereabouts::OnScreen(w) | Whereabouts::OtherSpace { window: w, .. } => w.clone(),
            Whereabouts::Closed => match self.reopened(id) {
                Some(w) => w,
                None => return Err(format!("No window {id} is open.{}", self.suggest(id))),
            },
            Whereabouts::Minimised(w) | Whereabouts::Hidden(w) | Whereabouts::NotShowing(w) => {
                if is_trek(w) {
                    return Err(off_words(&w.owner, OWN_WINDOW_BEHIND));
                }
                return Err(gone(&w.owner, &w.title, &found));
            }
        };
        if is_trek(&w) {
            return Err(off_words(&w.owner, OWN_WINDOW_BEHIND));
        }
        self.known.insert(w.id, (w.owner.clone(), w.title.clone()));
        if self.target.as_ref().is_none_or(|t| t.window.id != w.id) {
            self.target = Some(Target {
                window: w,
                shot: None,
                place: Place::Here,
            });
        }
        Ok(())
    }

    /// The window that took over from window `id`, now closed: the one window of its app with
    /// its title (an app that closes a window and opens it again gives it a new id). Said in the
    /// reply. `None` when `id` was never seen, or there's no one such window.
    fn reopened(&mut self, id: i64) -> Option<WindowInfo> {
        let (owner, title) = self.known.get(&id).cloned()?;
        let windows = self.desktop.windows().ok()?;
        let mut same = windows
            .iter()
            .filter(|w| w.id != id && w.owner == owner && w.title == title && !is_trek(w));
        let w = same.next()?.clone();
        if same.next().is_some() {
            return None;
        }
        self.known.insert(w.id, (owner.clone(), title));
        self.noted.push(format!(
            "(Window {id} had closed; {owner}'s window{} that took its place is window_id {}, and you work in that now.)",
            titled(&w),
            w.id
        ));
        Some(w)
    }

    /// For a window `id` that isn't open: the windows that might be meant instead.
    fn suggest(&self, id: i64) -> String {
        let Ok(windows) = self.desktop.windows() else {
            return " list_windows shows the windows there are.".into();
        };
        let owner = self.known.get(&id).map(|(o, _)| o.as_str());
        let theirs: Vec<&WindowInfo> = windows
            .iter()
            .filter(|w| !is_trek(w) && owner.is_none_or(|o| w.owner == o))
            .take(6)
            .collect();
        let list = theirs
            .iter()
            .map(|w| format!("{}'s window{} (window_id {})", w.owner, titled(w), w.id))
            .collect::<Vec<_>>()
            .join(", ");
        match (owner, theirs.is_empty()) {
            (Some(o), false) => format!(" It was {o}'s; {o}'s windows now: {list}."),
            (Some(o), true) => {
                format!(" It was {o}'s, which has no window on screen now: open_app opens it.")
            }
            (None, false) => format!(" Windows on screen: {list}."),
            (None, true) => " No app window is on screen: open_app opens one.".into(),
        }
    }

    fn bg_screenshot(&mut self, args: &Value) -> ToolResult {
        let region = match args.get("region") {
            None | Some(Value::Null) => None,
            Some(r) => Some((
                arg_f64(r, "x")?,
                arg_f64(r, "y")?,
                arg_f64(r, "width")?,
                arg_f64(r, "height")?,
            )),
        };
        if let Some(id) = opt_f64(args, "window_id")? {
            self.pick_window(id as i64)?;
        }
        // Nothing picked yet: the whole screen, for finding the way.
        if self.target.as_ref().is_none_or(|t| t.window.id == 0) {
            if region.is_some() {
                return Err(NO_WINDOW.into());
            }
            let mut shot = self.screenshot(args)?;
            shot.push(text("Background use: this is the whole screen, to find your way. To act, work in one window: open_app, or list_windows and then screenshot with its window_id."));
            return Ok(shot);
        }
        let w = self.working_window()?;
        let title = if w.title.is_empty() {
            String::new()
        } else {
            format!(" “{}”", w.title)
        };
        let place = self.target.as_ref().map_or(Place::Here, |t| t.place);
        match region {
            None => {
                let shot = timing::part("picture", || {
                    self.desktop.capture_window(&w, None, full_side(w.w, w.h))
                })
                .map_err(|e| unseen(&w, place, e))?;
                let m = Mapping::from_image(w.w, w.h, shot.width, shot.height);
                if let Some(t) = &mut self.target {
                    t.shot = Some(m);
                }
                let theirs = self.users_window().is_some_and(|f| f.pid == w.pid);
                let (doing, mut note) = if theirs {
                    (
                        waiting(&w.owner),
                        format!(
                            " {} is the app the user is using right now (it's in front and they're at the Mac): clicks and keys there are refused until they switch to another app or step away (ask them, or wait).",
                            w.owner
                        ),
                    )
                } else {
                    ("Looking".to_string(), String::new())
                };
                if place != Place::Here {
                    note.push_str(&format!(
                        " The window {}, out of the user's sight: this is how it was last drawn there. Clicks, keys and scrolls go to it as usual, but some apps (browsers especially) stop drawing a window that isn't showing, so a screenshot can lag behind what you did; if nothing seems to change, say so rather than repeat it.",
                        place.said()
                    ));
                }
                self.tell(activity("screenshot", doing, &w, None, None));
                let info = format!(
                    "Screenshot of {}'s window{title} (window_id {}), worked in the background: {}x{} px. The window is {}x{} points. \
Scale: 1 screenshot px = {} points. Pass pixel coordinates in this screenshot (origin at the window's top-left) to click, \
move_mouse, drag and scroll: they go to this window alone, behind the user's, without moving their pointer.{}{note}",
                    w.owner,
                    w.id,
                    shot.width,
                    shot.height,
                    fmt_num(w.w),
                    fmt_num(w.h),
                    fmt_num(m.scale),
                    shot.note
                );
                Ok(vec![rpc::image_png(shot.png_base64), text(info)])
            }
            Some((x, y, rw, rh)) => {
                let (_, m) = self.pointing()?;
                let region = region_points(m, x, y, rw, rh)?;
                let shot = self
                    .desktop
                    .capture_window(&w, Some(region), MAX_IMAGE_SIDE)
                    .map_err(|e| unseen(&w, place, e))?;
                self.tell(activity(
                    "screenshot",
                    "Looking closer".into(),
                    &w,
                    Some((region.0 + region.2 / 2.0, region.1 + region.3 / 2.0)),
                    None,
                ));
                let info = region_info(region, shot.width, shot.height, m, shot.note)
                    .replace("full-screen screenshot", "window's screenshot")
                    .replace("full-screenshot", "window-screenshot")
                    .replace(
                        &format!("(screen {SCREEN_UNITS}"),
                        &format!("(window {SCREEN_UNITS}"),
                    );
                Ok(vec![rpc::image_png(shot.png_base64), text(info)])
            }
        }
    }

    fn bg_click(&mut self, args: &Value) -> ToolResult {
        let (x, y) = (arg_f64(args, "x")?, arg_f64(args, "y")?);
        let button = args.get("button").and_then(Value::as_str).unwrap_or("left");
        let count = opt_f64(args, "count")?.unwrap_or(1.0) as i64;
        if !(1..=3).contains(&count) {
            return Err("count must be 1 (single), 2 (double) or 3 (triple)".into());
        }
        let btn = match button {
            "left" => Button::Left,
            "right" => Button::Right,
            other => {
                return Err(format!(
                    "Unknown button {other:?}; use \"left\" or \"right\""
                ));
            }
        };
        let (w, m) = self.pointing()?;
        let (px, py) = m.to_points(x, y)?;
        let raised = self.post_watched(
            &w,
            &Input::Click {
                x: px,
                y: py,
                button: btn,
                count: count as u32,
            },
        )?;
        let what = match (count, btn) {
            (_, Button::Right) => "Right-clicked",
            (2, _) => "Double-clicked",
            (3, _) => "Triple-clicked",
            _ => "Clicked",
        };
        let doing = match (count, btn) {
            (_, Button::Right) => "Right-clicking",
            (2, _) => "Double-clicking",
            (3, _) => "Triple-clicking",
            _ => "Clicking",
        };
        self.tell(activity("click", doing.into(), &w, Some((px, py)), None));
        Ok(vec![text(format!(
            "{what} at ({}, {}) in {}'s window (window {SCREEN_UNITS} {}, {}), in the background.{raised}{}{}",
            fmt_num(x),
            fmt_num(y),
            w.owner,
            fmt_num(px),
            fmt_num(py),
            self.elsewhere(),
            self.changed()
        ))])
    }

    fn bg_move(&mut self, args: &Value) -> ToolResult {
        let (x, y) = (arg_f64(args, "x")?, arg_f64(args, "y")?);
        let (w, m) = self.pointing()?;
        let (px, py) = m.to_points(x, y)?;
        self.post(&w, &Input::Move(px, py))?;
        self.tell(activity(
            "move",
            "Pointing".into(),
            &w,
            Some((px, py)),
            None,
        ));
        Ok(vec![text(format!(
            "Moved the pointer to ({}, {}) in {}'s window, in the background (the user's pointer stays put).{}",
            fmt_num(x),
            fmt_num(y),
            w.owner,
            self.elsewhere()
        ))])
    }

    fn bg_drag(&mut self, args: &Value) -> ToolResult {
        let (fx, fy) = arg_point(args, "from")?;
        let (tx, ty) = arg_point(args, "to")?;
        let (w, m) = self.pointing()?;
        let a = m.to_points(fx, fy)?;
        let b = m.to_points(tx, ty)?;
        let raised = self.post_watched(&w, &Input::Drag { from: a, to: b })?;
        self.refs.scrolled();
        self.tell(activity("drag", "Dragging".into(), &w, Some(b), Some(a)));
        Ok(vec![text(format!(
            "Dragged from ({}, {}) to ({}, {}) in {}'s window, in the background.{raised}{}{}",
            fmt_num(fx),
            fmt_num(fy),
            fmt_num(tx),
            fmt_num(ty),
            w.owner,
            self.elsewhere(),
            self.changed()
        ))])
    }

    fn bg_scroll(&mut self, args: &Value) -> ToolResult {
        let (x, y) = (arg_f64(args, "x")?, arg_f64(args, "y")?);
        let dx = opt_f64(args, "dx")?.unwrap_or(0.0).round() as i32;
        let dy = opt_f64(args, "dy")?.unwrap_or(0.0).round() as i32;
        if dx == 0 && dy == 0 {
            return Err("scroll needs a non-zero dx or dy".into());
        }
        let (w, m) = self.pointing()?;
        let (px, py) = m.to_points(x, y)?;
        let raised = self.post_watched(
            &w,
            &Input::Scroll {
                x: px,
                y: py,
                dx,
                dy,
            },
        )?;
        self.refs.scrolled();
        let way = match (dy.signum(), dx.signum()) {
            (1, _) => "down",
            (-1, _) => "up",
            (_, 1) => "right",
            _ => "left",
        };
        self.tell(activity(
            "scroll",
            format!("Scrolling {way}"),
            &w,
            Some((px, py)),
            None,
        ));
        Ok(vec![text(format!(
            "Scrolled dx={dx} dy={dy} lines at ({}, {}) in {}'s window, in the background.{raised}{}{}",
            fmt_num(x),
            fmt_num(y),
            w.owner,
            self.elsewhere(),
            self.changed()
        ))])
    }

    /// The window (or windowless app) keys go to.
    fn keyed(&mut self) -> Result<WindowInfo, String> {
        let w = match &self.target {
            None => Err(NO_WINDOW.into()),
            Some(t) if t.window.id == 0 => Ok(t.window.clone()),
            Some(_) => self.working_window(),
        }?;
        self.keep_out_of_users_app(&w)?;
        Ok(w)
    }

    fn bg_type(&mut self, args: &Value) -> ToolResult {
        let s = arg_str(args, "text")?;
        if s.is_empty() {
            return Err("text is empty".into());
        }
        let w = self.keyed()?;
        let raised = self.post_watched(&w, &Input::Type(s.to_string()))?;
        self.tell(activity("type", typing(s), &w, None, None));
        Ok(vec![text(format!(
            "Typed {} characters into {}, in the background.{raised}{}{}",
            s.chars().count(),
            w.owner,
            self.elsewhere(),
            self.changed()
        ))])
    }

    fn bg_key(&mut self, args: &Value) -> ToolResult {
        let combo = arg_str(args, "combo")?;
        let parsed = keys::parse(combo)?;
        let w = self.keyed()?;
        let raised = self.post_watched(&w, &Input::Key(parsed))?;
        if scrolls(combo) {
            self.refs.scrolled();
        }
        self.tell(activity("key", format!("Pressing {combo}"), &w, None, None));
        Ok(vec![text(format!(
            "Pressed {combo} in {}, in the background.{raised}{}{}",
            w.owner,
            self.elsewhere(),
            self.changed()
        ))])
    }

    /// The window the user is at right now: the front window (not Trek's), for as long as it's in
    /// front and they're at the Mac, whether they're typing in it or only reading it. `None`
    /// while they're away (`user_away`).
    fn users_window(&self) -> Option<WindowInfo> {
        if self.user_away() {
            return None;
        }
        self.desktop
            .key_window()
            .ok()
            .flatten()
            .filter(|w| !is_trek(w))
    }

    /// The user isn't at the Mac: the screen is locked, asleep or showing its screen saver, or
    /// they've given no input for `AWAY_AFTER`. A platform that can't say how long they've been
    /// idle counts them as there, so their front app stays theirs.
    fn user_away(&self) -> bool {
        self.desktop.screen_locked()
            || self.desktop.screen_dark()
            || self.user_idle().is_some_and(|idle| idle >= AWAY_AFTER)
    }

    /// How long since the user's own last input. The system's count can include the events this
    /// agent posts (measured on macOS 27: a key sent behind sometimes resets it), so a last event
    /// that falls when ours did counts as ours, and the user's idle time is what it was then
    /// plus the time since.
    fn user_idle(&self) -> Option<Duration> {
        let raw = self.desktop.user_idle()?;
        match self.posted {
            Some((at, before)) => {
                let since = at.elapsed();
                let ours = raw + Duration::from_millis(50) >= since
                    && raw <= since + Duration::from_millis(500);
                if ours {
                    before.map(|b| b + since)
                } else {
                    Some(raw)
                }
            }
            None => Some(raw),
        }
    }

    /// Deliver `input` behind, noting when (and how idle the user was just before) for
    /// `user_idle`.
    fn post(&mut self, w: &WindowInfo, input: &Input) -> Result<(), String> {
        let before = self.user_idle();
        self.desktop.behind(w, input)?;
        self.note_posted(input, before);
        Ok(())
    }

    /// Input was posted behind just now: when, for `user_idle` and `users_doing`.
    fn note_posted(&mut self, input: &Input, idle_before: Option<Duration>) {
        let now = std::time::Instant::now();
        self.posted = Some((now, idle_before));
        if matches!(input, Input::Click { .. } | Input::Drag { .. }) {
            self.clicked = Some(now);
        }
    }

    /// `post` a click, key or typing, which can make the app raise itself over the user's window:
    /// what came up since the last one, and what this one brings up, is put back behind the
    /// window the user has in front. What was put back, for the reply.
    fn post_watched(&mut self, w: &WindowInfo, input: &Input) -> Result<String, String> {
        self.post_when(w, input, &mut |_| Ok(()))
    }

    /// `post_watched`, once `still` has found that what it's for is still there.
    fn post_when(&mut self, w: &WindowInfo, input: &Input, still: Still) -> Result<String, String> {
        let clicks = matches!(input, Input::Click { .. } | Input::Drag { .. });
        self.watched(w, clicks, still, |desktop| desktop.behind(w, input))
            .map(|((), said)| said)
    }

    /// Do `act` to `w`'s app behind (input posted to it, or an element's own action), watching
    /// for the app raising itself over the user's window. What had come up since the last
    /// input is put back first, if the user did nothing meanwhile (`put_back_in_front`). Then
    /// the app is watched from before `act` until `AFTER_INPUT` after it (an app that
    /// activates itself does within that; a slower one is caught at the next input): a window
    /// it brings forward goes back behind the user's within a moment, whether they're typing
    /// in their own app or not. What `act` answered, and what was put back. `clicks`: `act`
    /// posts a click or drag. `still` is asked last of all before `act`: getting ready takes long
    /// enough for what was found to have changed.
    fn watched<T>(
        &mut self,
        w: &WindowInfo,
        clicks: bool,
        still: Still,
        act: impl FnOnce(&dyn Desktop) -> Result<T, String>,
    ) -> Result<(T, String), String> {
        self.finish_looking();
        let mut said = self.put_back_in_front();
        self.keep_watching(&mut || true);
        let front = self.in_front_of(w);
        let before = self.user_idle();
        // Nothing to watch for when the window in front is the app's own.
        let theirs = front.clone().filter(|f| f.pid != w.pid);
        let mut watch = self.watch(theirs, w.pid, &w.owner, false);
        let listening = self.desktop.listen(w);
        let mut ready = still(self);
        self.look(watch.as_mut());
        // The app has come forward by itself meanwhile: it goes back first, which takes a while.
        if ready.is_ok() && watch.as_ref().is_some_and(|x| x.since.is_some()) {
            self.settle(watch.as_mut(), SETTLE);
            ready = still(self);
        }
        // And the user may have come to it.
        if let Err(e) = ready.and_then(|()| self.keep_out_of_users_app(w)) {
            if let Some(watch) = watch {
                self.watch_on(watch, std::time::Instant::now(), self.after_input);
            }
            return Err(format!("{e}{said}"));
        }
        let started = std::time::Instant::now();
        let done = timing::part("act", || act(self.desktop.as_ref()))?;
        let now = std::time::Instant::now();
        self.posted = Some((now, before));
        if clicks {
            self.clicked = Some(now);
        }
        self.front = front.map(|f| (f, w.pid));
        self.acted = Some(Acted {
            at: now,
            listening,
            shown: false,
        });
        if listening {
            // The rest of the watch goes on while the reply is written, and after it.
            if let Some(watch) = watch {
                self.watch_on(watch, now, self.after_input);
                self.looking = Some(now + self.after_input);
            }
            timing::part("watch", || self.quieten(started, now + self.after_input));
            said.push_str(&self.forward_finished());
            return Ok((done, said));
        }
        timing::part("watch", || self.settle(watch.as_mut(), self.after_input));
        said.push_str(&watch.map(|x| x.said(&w.owner)).unwrap_or_default());
        Ok((done, said))
    }

    /// The window in front of `w`'s app: the user's still when that app has just come forward and
    /// is on its way back.
    fn in_front_of(&self, w: &WindowInfo) -> Option<WindowInfo> {
        let front = self.desktop.key_window().ok().flatten();
        if front.as_ref().is_none_or(|f| f.pid != w.pid) {
            return front;
        }
        let theirs = |u: &Unsettled| {
            (u.watch.pid == w.pid && u.watch.end.is_none()).then(|| u.watch.front.clone())
        };
        self.unsettled.iter().find_map(theirs).or(front)
    }

    /// Ask an element of `w` for something that's no input (the focus, to scroll into view), which
    /// can bring its app forward all the same: that's looked out for while other things are done.
    fn nudged<T>(&mut self, w: &WindowInfo, act: impl FnOnce(&dyn Desktop) -> T) -> T {
        if self.mode != Mode::Background {
            return act(self.desktop.as_ref());
        }
        let theirs = self.in_front_of(w).filter(|f| f.pid != w.pid);
        let watch = self.watch(theirs, w.pid, &w.owner, false);
        let done = act(self.desktop.as_ref());
        if let Some(watch) = watch {
            self.watch_on(watch, std::time::Instant::now(), self.after_input);
            self.keep_watching(&mut || true);
        }
        done
    }

    /// Look out for the app last acted in until `AFTER_INPUT` after it was: before anything that
    /// takes a while with nothing looking (a picture, an app that's slow to answer).
    fn finish_looking(&mut self) {
        while self
            .looking
            .is_some_and(|until| std::time::Instant::now() < until)
            && !self.unsettled.is_empty()
        {
            self.keep_watching(&mut || true);
            sleep(LOOK);
        }
        self.looking = None;
    }

    /// Ask an app something that can be asked twice. While it's still to be looked out for, it
    /// has only a moment to answer in; one that doesn't is asked again once it no longer is.
    fn ask<T>(&mut self, mut ask: impl FnMut(&mut Self) -> T) -> T {
        if self
            .looking
            .is_none_or(|until| std::time::Instant::now() >= until)
            || self.unsettled.is_empty()
        {
            return ask(self);
        }
        self.desktop.hurry(true);
        let said = ask(self);
        if !self.desktop.hurry(false) {
            return said;
        }
        self.finish_looking();
        ask(self)
    }

    /// Keep `watch`, of an app acted in at `now`, for `least` from then, beside what else is done
    /// (`Unsettled`). One kept on that app already (it was only just opened, or acted in) is kept
    /// longer instead: two would each put the user's window back.
    fn watch_on(&mut self, watch: Watch, now: std::time::Instant, least: Duration) {
        let same = |u: &&mut Unsettled| {
            u.watch.pid == watch.pid && u.watch.front.id == watch.front.id && u.watch.end.is_none()
        };
        if let Some(kept) = self.unsettled.iter_mut().find(same) {
            // Timed afresh, so that one input after another doesn't add up to `WATCH_MAX`.
            kept.least = (kept.started + kept.least)
                .saturating_duration_since(now)
                .max(least);
            kept.started = now;
            return;
        }
        self.unsettled.push(Unsettled {
            app: watch.name.clone(),
            watch,
            started: now,
            least,
            said: String::new(),
        });
    }

    /// Wait for the app listened to (`Desktop::listen`) to say that something changed after
    /// `since`, and then nothing more for `HUSH`: until `latest` at most, keeping the watches on
    /// meanwhile. Whether it said anything.
    fn quieten(&mut self, since: std::time::Instant, latest: std::time::Instant) -> bool {
        loop {
            self.keep_watching(&mut || true);
            let now = std::time::Instant::now();
            let heard = self.spoke(since);
            if heard.is_some_and(|ago| ago >= HUSH) || now >= latest {
                return heard.is_some();
            }
            sleep((now + LOOK).saturating_duration_since(std::time::Instant::now()));
        }
    }

    /// How long ago the app listened to last said something changed, where that was after `since`.
    fn spoke(&self, since: std::time::Instant) -> Option<Duration> {
        let now = std::time::Instant::now();
        self.desktop
            .heard()
            .filter(|ago| now.checked_sub(*ago).is_some_and(|at| at >= since))
    }

    /// When a window of the app the agent works in has come in front of another app's window
    /// that was in front at its last click or key (`self.front`), and the user has given no input
    /// since, the agent's input raised it, too late for `watched` to see: the user's window
    /// goes back in front. Nothing else is touched: apps reorder their own windows, other
    /// apps' windows come and go, and once the user has acted, what's in front is theirs.
    fn put_back_in_front(&mut self) -> String {
        let (Some((front, agents)), Some((at, _))) = (self.front.clone(), self.posted) else {
            return String::new();
        };
        if front.pid == agents {
            return String::new();
        }
        if self.user_idle().is_some_and(|idle| idle < at.elapsed()) {
            self.front = None;
            return String::new();
        }
        let order = self.desktop.windows().unwrap_or_default();
        let Some(first) = order
            .first()
            .filter(|f| f.pid == agents && f.id != front.id && !is_trek(f))
            .cloned()
        else {
            return String::new();
        };
        if !order.iter().any(|x| x.id == front.id) {
            return String::new();
        }
        let mut watch = self.watch(Some(front), agents, &first.owner, false);
        self.settle(watch.as_mut(), SETTLE);
        watch.map(|w| w.said(&first.owner)).unwrap_or_default()
    }

    /// Refuses to drive `w` while it belongs to the app the user is using right now: their
    /// typing and the agent's would land in the same app. Tells Trek it's waiting.
    fn keep_out_of_users_app(&self, w: &WindowInfo) -> Result<(), String> {
        let Some(front) = self.users_window().filter(|f| f.pid == w.pid) else {
            return Ok(());
        };
        let shown = if w.id == 0 { &front } else { w };
        self.tell(activity("waiting", waiting(&w.owner), shown, None, None));
        Err(in_use(&w.owner))
    }

    /// Starts a watch on the app the agent is opening (`opening`) or has just acted in, for the
    /// sake of `front`, the window the user has in front; with none there's nothing to keep in
    /// front, and no watch. What putting their window back takes is got ready now, before the
    /// app can be in its way. `pid` 0: an app just launched, known by `name` until its pid is.
    fn watch(
        &self,
        front: Option<WindowInfo>,
        pid: i64,
        name: &str,
        opening: bool,
    ) -> Option<Watch> {
        let front = front?;
        self.desktop.ready_front(&front);
        let now = std::time::Instant::now();
        // Command held already: the app switcher may be up, its Tab pressed before this began.
        let held = self
            .desktop
            .switch_keys()
            .is_some_and(|(command, _)| command);
        Some(Watch {
            switching: held,
            switched: held.then_some(now),
            // An app that's active already takes nothing by staying so.
            was_active: pid > 0 && self.desktop.is_active(pid) == Some(true),
            front,
            pid,
            name: name.to_string(),
            opening,
            started: now,
            looked: now,
            behind: self.desktop.windows().unwrap_or_default(),
            since: None,
            by_window: false,
            tries: 0,
            asks: 0,
            asked: (false, false),
            tried: None,
            looks: 0,
            came: 0,
            in_front: Duration::ZERO,
            last: None,
            quiet: 0,
            end: None,
        })
    }

    /// One look at the windows while `watch` is kept. When a window of the agent's app has come
    /// in front of the user's window, or the app has made itself the active one in their app's
    /// place, the user's window is put back (`Desktop::bring_forward`, or `raise` when the
    /// keyboard wasn't taken): at once, then again when a moment later (`SHOWS`) that doesn't
    /// show, `TRIES` times in all before it's taken to stay. The windows as they are, front to
    /// back.
    fn look(&self, watch: Option<&mut Watch>) -> Vec<WindowInfo> {
        let order = self.desktop.windows().unwrap_or_default();
        let Some(watch) = watch.filter(|w| w.end.is_none()) else {
            return order;
        };
        let now = std::time::Instant::now();
        let gap = now.saturating_duration_since(watch.looked);
        watch.looked = now;
        // The app switcher's keys, read at every look: it brings an app forward only when
        // Command is let go, which may be between two looks.
        match self.desktop.switch_keys() {
            Some((true, tab)) => {
                watch.switching |= tab;
                if watch.switching {
                    watch.switched = Some(now);
                }
            }
            Some((false, _)) => watch.switching = false,
            None => {}
        }
        let theirs = order.iter().position(|x| x.id == watch.front.id);
        let above = theirs.is_some_and(|at| order[..at].iter().any(|x| watch.is_apps(x)));
        // Whether the agent's app has the keyboard, asked at every look (`None`: it can't be
        // told). Not of an app whose own window the user's is: there the windows' order is all
        // there is to it.
        let keyboard = (watch.pid > 0 && watch.pid != watch.front.pid)
            .then(|| self.desktop.is_active(watch.pid))
            .flatten();
        let active = !watch.was_active && keyboard == Some(true);
        if !above && !active {
            if let Some(since) = watch.since.take() {
                let was = now.saturating_duration_since(since);
                watch.in_front += was;
                eprintln!(
                    "trek-mcp computer: {} came in front of the user's {} window; put back after {} ms",
                    watch.name,
                    watch.front.owner,
                    was.as_millis()
                );
            }
            watch.tries = 0;
            watch.asks = 0;
            watch.asked = (false, false);
            watch.tried = None;
            watch.quiet += 1;
            watch.behind = order.clone();
            return order;
        }
        // The user's own switch is never undone: asked at every look that finds the app in
        // front, since they may switch to it while a put-back of its own grab is under way.
        if let Some(by) = self.users_doing(watch, gap) {
            watch.end = Some(End::Users(by));
            return order;
        }
        watch.quiet = 0;
        watch.last = Some(now);
        if watch.since.is_none() {
            watch.since = Some(now);
            watch.came += 1;
        }
        watch.by_window |= above;
        // More has come forward than when their window was last asked back: the app's window
        // gets on top a moment after the app turned active (by when their app has the keyboard
        // again), or the app turns active once more while its window is still on top. That's
        // answered at once, not waited out as a put-back that hasn't shown yet.
        let more = (above && !watch.asked.0) || (active && !watch.asked.1);
        // Where the keyboard is, when the window won't go back: the agent's app has it, or
        // not (the window server gave it back to the user's).
        let stays = End::Stays {
            above,
            users_keyboard: keyboard.map(|agents| !agents),
        };
        if let Some(tried) = watch.tried.filter(|_| !more) {
            watch.looks += 1;
            if tried.elapsed() < SHOWS || watch.looks < SHOWS_LOOKS {
                return order;
            }
            if watch.tries >= TRIES {
                watch.end = Some(stays);
                return order;
            }
        }
        if watch.asks >= ASKS {
            watch.end = Some(stays);
            return order;
        }
        // Who has the keyboard decides how it's put back. The agent's app took it (or that
        // can't be told): the user's app is made the active one again, and their window key and
        // on top. It didn't (their app is still active, or a third is: an alert, a launcher's
        // panel): their window is raised and nothing else, so whoever is active stays so.
        let took = keyboard != Some(false);
        let put_back = if took {
            self.desktop.bring_forward(&watch.front)
        } else {
            self.desktop.raise(&watch.front)
        };
        match put_back {
            Ok(()) => {
                // An asking that answers something new is the first for it; one made because
                // the last didn't show counts on towards `TRIES`.
                watch.tries = if more { 1 } else { watch.tries + 1 };
                watch.asks += 1;
                watch.asked = (above, active);
                watch.tried = Some(std::time::Instant::now());
                watch.looks = 0;
            }
            Err(e) => watch.end = Some(End::Failed(e)),
        }
        order
    }

    /// Whether the user brought the watched app forward themselves, and how. Then it's theirs,
    /// and never put back:
    /// - with the app switcher: Command was held a moment ago with Tab or ` pressed during the
    ///   hold (the app comes forward as Command is let go);
    /// - with a click, a moment ago and since the watch began, on one of the app's windows as
    ///   they lay behind theirs, or in the Dock.
    ///
    /// What they do in their own app says nothing of the kind, a Command shortcut included: an
    /// app that takes the front while they click or type there is put back all the same. A
    /// click that falls when the agent's own last click did may be that click, as the system
    /// counts it (`user_idle`), and isn't taken for theirs.
    ///
    /// "A moment ago" counts back from the look before this one, `gap` ago: a slow app can hold
    /// up the looks while it's read.
    fn users_doing(&self, watch: &Watch, gap: Duration) -> Option<By> {
        if watch
            .switched
            .is_some_and(|at| at.elapsed() < SWITCHED + gap)
        {
            return Some(By::Keys);
        }
        let (ago, (x, y)) = self.desktop.last_click()?;
        let ours = self.clicked.is_some_and(|at| {
            let since = at.elapsed();
            ago + Duration::from_millis(50) >= since && ago <= since + Duration::from_millis(500)
        });
        if ours || ago >= CLICKED + gap || ago >= watch.started.elapsed() {
            return None;
        }
        if window_at(&watch.behind, x, y).is_some_and(|w| watch.is_apps(w)) {
            return Some(By::Window);
        }
        self.desktop.on_dock(x, y).then_some(By::Dock)
    }

    /// Keeps `watch` for at least `least`, and until the app has stayed behind for `QUIET`
    /// since it last came forward (an app can come forward more than once as it starts: Chrome
    /// does), `WATCH_MAX` at most.
    fn settle(&self, watch: Option<&mut Watch>, least: Duration) {
        if let Some(watch) = watch {
            self.settle_from(watch, std::time::Instant::now(), least);
        }
    }

    /// `settle`, timed from `started`.
    fn settle_from(&self, watch: &mut Watch, started: std::time::Instant, least: Duration) {
        while !self.settled(watch, started, least) {
            sleep(LOOK);
        }
    }

    /// One look at the windows for `watch`, kept since `started` for `least` at least: whether
    /// the watch is over.
    fn settled(&self, watch: &mut Watch, started: std::time::Instant, least: Duration) -> bool {
        self.look(Some(watch));
        if watch.end.is_some() {
            return true;
        }
        let now = std::time::Instant::now();
        let until = watch
            .last
            .map_or(started + least, |last| (last + QUIET).max(started + least));
        if watch.since.is_none() {
            if now >= until && watch.quiet >= QUIET_LOOKS {
                return true;
            }
            if now >= started + WATCH_MAX {
                watch.end = Some(End::Keeps);
                return true;
            }
        }
        false
    }

    /// The watches on apps just opened, kept on now that `open_app` has answered: each to its
    /// end, or until the agent's next call is `waiting` while every app is behind (they go on
    /// after that call's reply). What one sees from here on is said with the next reply
    /// (`late`).
    fn keep_watching(&mut self, waiting: &mut dyn FnMut() -> bool) {
        let mut kept = std::mem::take(&mut self.unsettled);
        while !kept.is_empty() {
            let mut i = 0;
            while i < kept.len() {
                let one = &mut kept[i];
                if !self.settled(&mut one.watch, one.started, one.least) {
                    i += 1;
                    continue;
                }
                let over = kept.remove(i);
                let said = over.watch.said(&over.app);
                if said != over.said {
                    self.late.push_str(&said);
                }
            }
            if kept.is_empty() {
                break;
            }
            let waits = waiting();
            if waits && kept.iter().all(|k| k.watch.since.is_none()) {
                break;
            }
            sleep(LOOK);
        }
        self.unsettled = kept;
    }

    /// Once an app that was opened has shown its window and stayed behind it for `FIRST_SETTLE`
    /// (`watch` has seen that much), `open_app` answers, and the rest of `least` is watched
    /// after the reply. An app that came forward meanwhile is watched to the end first, as
    /// before, so the reply says what it did.
    fn settle_or_defer(&mut self, mut watch: Option<Watch>, least: Duration, app: &str) -> String {
        let Some(mut seen) = watch.take() else {
            return String::new();
        };
        let started = std::time::Instant::now();
        if least <= FIRST_SETTLE {
            self.settle_from(&mut seen, started, least);
            return seen.said(app);
        }
        timing::part("watch", || {
            self.settle_from(&mut seen, started, FIRST_SETTLE)
        });
        if seen.came > 0 || seen.end.is_some() {
            if seen.end.is_none() {
                self.settle_from(&mut seen, started, least);
            }
            return seen.said(app);
        }
        let said = seen.said(app);
        self.unsettled.push(Unsettled {
            watch: seen,
            app: app.to_string(),
            started,
            least,
            said: said.clone(),
        });
        said
    }

    /// Waits up to `wait` for a window of process `pid` that isn't one of `before` (`pid` 0: any
    /// window of an app called `name`), keeping `watch` all the while: the window can come up
    /// in front of the user's the moment it appears.
    fn new_window_of(
        &self,
        watch: &mut Option<Watch>,
        pid: i64,
        name: &str,
        before: &[i64],
        wait: Duration,
    ) -> Option<WindowInfo> {
        let deadline = std::time::Instant::now() + wait;
        loop {
            let found = self
                .look(watch.as_mut())
                .into_iter()
                .filter(|w| !is_trek(w) && !before.contains(&w.id))
                .find(|w| {
                    if pid > 0 {
                        w.pid == pid
                    } else {
                        is_app(&w.owner, name)
                    }
                });
            if found.is_some() || std::time::Instant::now() >= deadline {
                return found;
            }
            sleep(LOOK);
        }
    }

    /// Work in `w` from now on.
    fn work_in(&mut self, w: WindowInfo) {
        self.tell(activity(
            "open_app",
            format!("Opening {}", w.owner),
            &w,
            None,
            None,
        ));
        self.target = Some(Target {
            window: w,
            shot: None,
            place: Place::Here,
        });
    }

    /// An app that's open with no window: keys reach it, nothing else does.
    fn work_in_windowless(&mut self, owner: &str, pid: i64) {
        self.target = Some(Target {
            window: WindowInfo {
                owner: owner.to_string(),
                title: String::new(),
                pid,
                id: 0,
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 0.0,
            },
            shot: None,
            place: Place::Here,
        });
    }

    /// Open the app behind the user's windows and work in a window of it. Never a second
    /// instance: a running app's own window is used (or it's asked for one); only an app that
    /// isn't running is launched, from the copy `pick` chooses, by its path.
    fn bg_open_app(&mut self, args: &Value) -> ToolResult {
        let name = app_named(args)?.trim();
        if name.is_empty() {
            return Err("name is empty".into());
        }
        if names_trek(name) {
            return Err(OWN_WINDOW_BEHIND.into());
        }
        if names_kept_off(name) {
            return Err(kept_off_words(name));
        }
        let new_window = args
            .get("new_window")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let windows = self.desktop.windows().unwrap_or_default();
        let running = self.desktop.running_apps();
        match pick(name, &running, &windows, || {
            self.desktop.installed_apps(name)
        }) {
            Pick::Running(app) => self.open_running(app, new_window, &windows, &running),
            Pick::Launch(copy) => self.launch(name, copy, &windows),
            Pick::Missing => Err(format!(
                "No app called {name:?} is running or installed. list_windows shows what's open; pass an app's name as the Dock shows it, its bundle id or its path."
            )),
        }
    }

    /// `open_app` for an app that's already running: its window, or one more of it.
    fn open_running(
        &mut self,
        app: RunningApp,
        new_window: bool,
        windows: &[WindowInfo],
        running: &[RunningApp],
    ) -> ToolResult {
        let theirs: Vec<WindowInfo> = windows
            .iter()
            .filter(|w| w.pid == app.pid && !is_trek(w))
            .cloned()
            .collect();
        let from = app
            .path
            .as_deref()
            .map(|p| format!(", {p}"))
            .unwrap_or_default();
        let was = format!("{} was already running (pid {}{from})", app.name, app.pid);
        // One more window of it is no way round this: within one app, the window the agent made
        // key would take the user's typing.
        let users = self.users_window();
        if let Some(front) = users.as_ref().filter(|f| f.pid == app.pid) {
            self.tell(activity("waiting", waiting(&app.name), front, None, None));
            return Err(format!("{} {was}.", in_use(&app.name)));
        }
        if !new_window && let Some(w) = theirs.first().cloned() {
            let working = format!(
                "{was}, so nothing was launched. Working in its window{} (window_id {}), behind the user's",
                titled(&w),
                w.id
            );
            self.work_in(w);
            return Ok(vec![text(self.opened(working, "", false))]);
        }
        // Ask the running app for a window: a reopen when it has none (as a click on its Dock
        // icon does), else its own New Window (cmd+n), sent to it alone.
        let front = self.desktop.key_window().ok().flatten();
        let before: Vec<i64> = theirs.iter().map(|w| w.id).collect();
        // Watched from before it's asked: the new window can come up in front at once.
        let mut watch = self.watch(front, app.pid, &app.name, true);
        let asked = if theirs.is_empty() {
            self.desktop
                .reopen_behind(&app)
                .map(|()| "asked it for a window")
        } else {
            let keys = WindowInfo {
                owner: app.name.clone(),
                title: String::new(),
                pid: app.pid,
                id: 0,
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 0.0,
            };
            let cmd_n = keys::parse("cmd+n")?;
            self.post(&keys, &Input::Key(cmd_n))
                .map(|()| "pressed cmd+n in it for one more window")
        }
        .map_err(|e| format!("{was}, but asking it for a window failed: {e}"))?;
        let found = self.new_window_of(&mut watch, app.pid, &app.name, &before, WINDOW_WAIT);
        let order = if found.is_some() {
            self.settle_or_defer(watch, self.window_settle, &app.name)
        } else {
            watch.map(|w| w.said(&app.name)).unwrap_or_default()
        };
        // Never a second instance: say so if the system started one anyway.
        let others = |apps: &[RunningApp]| -> Vec<i64> {
            apps.iter()
                .filter(|a| a.pid != app.pid && same_app(a, &app))
                .map(|a| a.pid)
                .collect()
        };
        let (had, has) = (others(running), others(&self.desktop.running_apps()));
        let second = has
            .iter()
            .find(|p| !had.contains(p))
            .map(|p| {
                format!(
                    " Warning: macOS started a second copy of {} (pid {p}); tell the user.",
                    app.name
                )
            })
            .unwrap_or_default();
        match found {
            Some(w) => {
                let working = format!(
                    "{was}, so nothing was launched: {asked}. Working in its new window{} (window_id {})",
                    titled(&w),
                    w.id
                );
                self.work_in(w);
                Ok(vec![text(self.opened(
                    working,
                    &format!("{order}{second}"),
                    true,
                ))])
            }
            None => {
                self.work_in_windowless(&app.name, app.pid);
                Ok(vec![text(format!(
                    "{was}, so nothing was launched: {asked}, but no new window has appeared. {NO_WINDOW_YET}{order}{second}"
                ))])
            }
        }
    }

    /// `open_app` for an app that isn't running: launch the chosen copy, behind.
    fn launch(&mut self, name: &str, copy: AppBundle, windows: &[WindowInfo]) -> ToolResult {
        let front = self.desktop.key_window().ok().flatten();
        let before: Vec<i64> = windows.iter().map(|w| w.id).collect();
        // Watched from before it starts: an app can take the front a tenth of a second into
        // its launch, and again as it goes on.
        let mut watch = self.watch(front, 0, name, true);
        self.desktop
            .launch_behind(&copy)
            .map_err(|e| format!("Could not launch {}: {e}", copy.path))?;
        let id = copy
            .bundle_id
            .as_deref()
            .map(|b| format!(", {b}"))
            .unwrap_or_default();
        let launched = format!(
            "{name} wasn't running: launched {}{id} behind the user's windows",
            copy.path
        );
        let started = self
            .desktop
            .running_apps()
            .into_iter()
            .find(|a| a.path.as_deref() == Some(copy.path.as_str()));
        let pid = started.as_ref().map_or(0, |a| a.pid);
        if let (Some(watch), Some(app)) = (watch.as_mut(), &started) {
            watch.pid = app.pid;
            watch.name = app.name.clone();
        }
        // Launched behind, some apps open no window until asked (TextEdit skips its Open panel):
        // ask the new process once, as a click on its icon would.
        let mut found = self.new_window_of(&mut watch, pid, name, &before, WINDOW_WAIT / 2);
        if found.is_none()
            && let Some(app) = &started
            && self.desktop.reopen_behind(app).is_ok()
        {
            found = self.new_window_of(&mut watch, pid, name, &before, WINDOW_WAIT / 2);
        }
        let called = found
            .as_ref()
            .map_or(name, |w| w.owner.as_str())
            .to_string();
        let order = match &found {
            Some(w) => {
                if let Some(watch) = watch.as_mut() {
                    watch.pid = w.pid;
                    watch.name = w.owner.clone();
                }
                self.settle_or_defer(watch, self.launch_settle, &called)
            }
            None => watch.map(|w| w.said(&called)).unwrap_or_default(),
        };
        match found {
            Some(w) => {
                let working = format!(
                    "{launched}. Working in its window{} (window_id {})",
                    titled(&w),
                    w.id
                );
                self.work_in(w);
                Ok(vec![text(self.opened(working, &order, true))])
            }
            None if pid > 0 => {
                self.work_in_windowless(name, pid);
                Ok(vec![text(format!(
                    "{launched}. It shows no window yet. {NO_WINDOW_YET}{order}"
                ))])
            }
            None => Err(format!(
                "{launched}, but no window of it has appeared yet. Call list_windows in a moment, then screenshot with its window_id.{order}"
            )),
        }
    }
}

/// What a reply says of the window's elements after something was done in it.
impl Computer {
    /// The window worked in, read whole in the default view: its id, the line that says whose
    /// elements they are, and the outline's lines. They're what the next `changed` compares with.
    fn look_at(&mut self) -> Result<(i64, String, Vec<String>), String> {
        let scope = self.scope()?;
        let read = self.read(&scope, false)?;
        let view = Self::view(&scope, None, false, outline::DEFAULT_MAX);
        let said = self.outlined(&scope, &read, &view);
        let header = said.lines().next().unwrap_or_default().to_string();
        Ok((scope.w.id, header, body_lines(&said)))
    }

    /// Wait `time`, keeping the watch on an app just opened meanwhile.
    fn pause(&mut self, time: Duration) {
        timing::part("wait", || {
            let until = std::time::Instant::now() + time;
            if !self.unsettled.is_empty() {
                self.keep_watching(&mut || std::time::Instant::now() >= until);
            }
            // The watches can be over before the time is.
            sleep(until.saturating_duration_since(std::time::Instant::now()));
        });
    }

    /// The watches kept for after the reply that have since seen their app come forward,
    /// watched now until it has stayed behind for `QUIET`: a reply that's still to be written says
    /// what the app did, as it would have had it come forward a moment sooner. What's left of a
    /// watch's time then goes on after the reply. Answers with what's new to say.
    fn forward_finished(&mut self) -> String {
        let mut said = String::new();
        let mut i = 0;
        while i < self.unsettled.len() {
            let one = &self.unsettled[i];
            if one.watch.came == 0 && one.watch.end.is_none() {
                i += 1;
                continue;
            }
            let mut over = self.unsettled.remove(i);
            if over.watch.end.is_none() {
                self.settle_from(&mut over.watch, over.started, Duration::ZERO);
            }
            let now = over.watch.said(&over.app);
            if now != over.said {
                said.push_str(&now);
                over.said = now;
            }
            if over.watch.end.is_none() && over.started.elapsed() < over.least {
                self.unsettled.insert(i, over);
                i += 1;
            }
        }
        said
    }

    /// `open_app`'s reply: `working` (what was opened and the window worked in) and `order`
    /// (what the watch saw), then that window's elements, so the agent needn't ask for them. A
    /// window that's `fresh` (it has only just opened) gets `READY` to fill in first. Where the
    /// elements can't be read, the reply says to read them or to look, as it always did.
    fn opened(&mut self, working: String, order: &str, fresh: bool) -> String {
        let deadline = std::time::Instant::now() + READY;
        let mut last: Option<Vec<String>> = None;
        loop {
            let late = std::time::Instant::now() >= deadline;
            match self.look_at() {
                Ok((id, header, body)) => {
                    // A window with nothing in it yet reads as its own line alone.
                    let steady = body.len() > 1 && last.as_ref() == Some(&body);
                    if !fresh || steady || late {
                        let order = format!("{order}{}", self.forward_finished());
                        let said = format!("{working}.{order}\n\n{header}\n\n{}", body.join("\n"));
                        self.seen = Some((id, body));
                        return said;
                    }
                    last = Some(body);
                }
                Err(_) if fresh && !late && self.desktop.has_elements() => {}
                Err(_) => {
                    let order = format!("{order}{}", self.forward_finished());
                    return format!(
                        "{working}: read it with elements, or take a screenshot to see it.{order}"
                    );
                }
            }
            self.pause(READY_POLL);
        }
    }

    /// For the reply to an action behind (a press, click, key or typing): what it changed in the
    /// window's elements, so the agent needn't read them again to go on. The lines that are new
    /// or read differently (`+`) and those that went (`-`), against what a reply last gave; the
    /// whole outline when that's most of it, or when none was given yet. Nothing where the
    /// window has no elements to read. A window the action closed is said as such.
    fn changed(&mut self) -> String {
        let changed = self.changes_said();
        // What the app did to the front meanwhile, where it's still being watched.
        format!("{}{changed}", self.forward_finished())
    }

    fn changes_said(&mut self) -> String {
        if self.mode != Mode::Background
            || !self.desktop.has_elements()
            || self.target.as_ref().is_none_or(|t| t.window.id == 0)
        {
            return String::new();
        }
        let before = self.seen.take();
        let same = |now: &(i64, String, Vec<String>)| {
            before
                .as_ref()
                .is_some_and(|(id, lines)| *id == now.0 && *lines == now.2)
        };
        let acted = self.acted.take();
        let looked = std::time::Instant::now();
        let mut now = self.look_at();
        // Nothing yet: some changes take a moment to show. An app that's listened to says when
        // one does, so it's given longer.
        if now.as_ref().is_ok_and(same) {
            match acted {
                Some(Acted {
                    at,
                    listening: true,
                    shown: false,
                }) => {
                    timing::part("wait", || self.quieten(looked, at + SLOW));
                }
                _ => self.pause(RELOOK),
            }
            now = self.look_at();
        } else if let (
            Some(Acted {
                at,
                listening: true,
                ..
            }),
            Ok((id, _, body)),
        ) = (acted, &now)
        {
            // The first of several changes, perhaps: the app was at it again while it was read, or
            // only the focus or the selection has moved, which comes before what a press does.
            let latest = at + self.after_input;
            let only_marked = before
                .as_ref()
                .is_some_and(|(was, lines)| was == id && unmarked(lines) == unmarked(body));
            let more = if only_marked {
                timing::part("wait", || self.quieten(looked, latest));
                true
            } else {
                self.spoke(looked).is_some()
                    && timing::part("wait", || {
                        self.quieten(looked, latest.max(std::time::Instant::now() + HUSH))
                    })
            };
            if more && let Ok(again) = self.look_at() {
                now = Ok(again);
            }
        }
        let (id, header, body) = match now {
            Ok(now) => now,
            // The window went with the action: what became of it, and what to do.
            Err(e) if self.target.is_none() => return format!(" {e}"),
            Err(_) => {
                self.seen = before;
                return String::new();
            }
        };
        let said = match before.filter(|(was, _)| *was == id) {
            None => format!("\n\n{header}\n\n{}", body.join("\n")),
            Some((_, was)) => {
                let (added, removed) = changes(&was, &body);
                if added.is_empty() && removed.is_empty() {
                    match acted {
                        Some(Acted { shown: true, .. }) => {
                            " Nothing else in the window's elements changed.".to_string()
                        }
                        Some(Acted {
                            at,
                            listening: true,
                            ..
                        }) => format!(
                            " Nothing in the window's elements changed in {:.1} s. Don't take it as done, and don't repeat it yet: a slow app may still be at it. wait for what should show, or take a screenshot.",
                            at.elapsed().as_secs_f32()
                        ),
                        _ => " Nothing in the window's elements changed.".to_string(),
                    }
                } else if added.len() + removed.len() > CHANGES_MAX
                    || (added.len() + removed.len()) * 2 > was.len() + body.len()
                {
                    format!(
                        "\n\nMuch of the window changed. {header}\n\n{}",
                        body.join("\n")
                    )
                } else {
                    let mut said = String::from(
                        "\n\nChanged in the window's elements (+ as it reads now, - gone; the rest and their refs stay):",
                    );
                    for (mark, lines) in [("+", added), ("-", removed)] {
                        for line in lines {
                            let line = line.trim_start();
                            said.push_str(&format!(
                                "\n{mark} {}",
                                line.strip_prefix("- ").unwrap_or(line)
                            ));
                        }
                    }
                    said
                }
            }
        };
        self.seen = Some((id, body));
        said
    }
}

/// A menu's or a menu item's name as a `menu` path is matched against it: whatever its case, and
/// without the dots a name that opens a dialog ends in.
fn menu_name(name: &str) -> String {
    name.trim()
        .trim_end_matches(['…', '.'])
        .trim()
        .to_lowercase()
}

/// Whether `combo` is one that scrolls what has the focus.
fn scrolls(combo: &str) -> bool {
    let key = combo.rsplit('+').next().unwrap_or_default().trim();
    let key = key.to_lowercase().replace(['_', '-', ' '], "");
    ["up", "down", "left", "right", "home", "end", "space", ""]
        .contains(&key.trim_start_matches("arrow").trim_end_matches("arrow"))
        || key.starts_with("page")
}

/// The nearest menu or menu item below `node` called `wanted` (as `menu_name` has it): its own
/// children first, then theirs through whatever holds them without a name of its own to go by
/// (the group a menu's items are in). The names passed on the way are noted in `named`.
/// Several called that are refused where `strict`: `Err` names them.
fn named_below<'a>(
    node: &'a Node,
    part: &str,
    strict: bool,
    named: &mut Vec<String>,
) -> Result<Option<&'a Node>, String> {
    let wanted = menu_name(part);
    let mut level: Vec<&Node> = node.children.iter().collect();
    // A menu's items sit a level or two down, inside the menu's own group.
    for _ in 0..4 {
        let found: Vec<&Node> = level
            .iter()
            .copied()
            .filter(|n| n.role.starts_with("menu") && menu_name(&n.name) == wanted)
            .collect();
        // "Delete" and "Delete…" can both be there, and one of them asks first: with the dots
        // it's that one, and without them they may have been left out.
        let mut exact = found
            .iter()
            .filter(|n| n.name.trim() == part && part.ends_with(['…', '.']) && strict);
        let exact = exact.next().filter(|_| exact.next().is_none());
        if let Some(found) = exact.or(found.first().filter(|_| !strict || found.len() == 1)) {
            return Ok(Some(found));
        }
        if !found.is_empty() {
            let all: Vec<String> = found.iter().map(|n| quoted(n.name.trim())).collect();
            return Err(format!(
                "Menu item {part:?} may be any of {}. Nothing was done. Read them (elements with menu_bar) and press the one that's meant by its ref.",
                all.join(" and ")
            ));
        }
        let items: Vec<&Node> = level
            .iter()
            .copied()
            .filter(|n| n.role.starts_with("menu") && !n.name.trim().is_empty())
            .collect();
        if !items.is_empty() {
            named.extend(items.iter().map(|n| n.name.trim().to_string()));
            return Ok(None);
        }
        level = level.iter().flat_map(|n| n.children.iter()).collect();
        if level.is_empty() {
            break;
        }
    }
    Ok(None)
}

/// An outline as `Computer::outlined` says it, without the line that says whose it is: the lines
/// one reading is compared with the next by.
fn body_lines(outlined: &str) -> Vec<String> {
    outlined
        .lines()
        .skip(1)
        .filter(|l| !l.trim().is_empty())
        .map(str::to_string)
        .collect()
}

/// `lines` without what says which element has the focus or is selected.
fn unmarked(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter(|l| !l.starts_with("Focused: "))
        .map(|l| l.replace(" [focused]", "").replace(" [selected]", ""))
        .collect()
}

/// The lines of `now` that aren't in `was` and those of `was` that aren't in `now`, each in its
/// order, keeping the longest run of lines the two share (as a diff does).
fn changes<'a>(was: &'a [String], now: &'a [String]) -> (Vec<&'a str>, Vec<&'a str>) {
    // Longest common subsequence, by length from each pair of ends on.
    let (n, m) = (was.len(), now.len());
    let mut common = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            common[i][j] = if was[i] == now[j] {
                common[i + 1][j + 1] + 1
            } else {
                common[i + 1][j].max(common[i][j + 1])
            };
        }
    }
    let (mut added, mut removed) = (vec![], vec![]);
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if was[i] == now[j] {
            i += 1;
            j += 1;
        } else if common[i + 1][j] >= common[i][j + 1] {
            removed.push(was[i].as_str());
            i += 1;
        } else {
            added.push(now[j].as_str());
            j += 1;
        }
    }
    removed.extend(was[i..].iter().map(String::as_str));
    added.extend(now[j..].iter().map(String::as_str));
    (added, removed)
}

/// The window whose elements are read and acted on, and how its frames map to the pixels the
/// x/y tools take.
struct Scope {
    w: WindowInfo,
    /// Where the window's corner is in the screenshot those pixels are of, in screen units:
    /// nowhere in the background (the screenshot is of the window), its place on screen in front.
    origin: (f64, f64),
    /// Screen units per screenshot pixel.
    scale: f64,
    /// The screenshot's size in pixels.
    image: (u32, u32),
}

/// A click's button and count from its arguments, and the word for the button.
fn click_kind(args: &Value) -> Result<(Button, i64), String> {
    let count = opt_f64(args, "count")?.unwrap_or(1.0) as i64;
    if !(1..=3).contains(&count) {
        return Err("count must be 1 (single), 2 (double) or 3 (triple)".into());
    }
    match args.get("button").and_then(Value::as_str).unwrap_or("left") {
        "left" => Ok((Button::Left, count)),
        "right" => Ok((Button::Right, count)),
        other => Err(format!(
            "Unknown button {other:?}; use \"left\" or \"right\""
        )),
    }
}

/// `e`, a refusal, once its element had been scrolled into view.
fn only_scrolled(e: String) -> String {
    let did = "It was scrolled into view first, and nothing was clicked.";
    if e.contains("Nothing was done.") {
        e.replace("Nothing was done.", did)
    } else {
        format!("{e} {did}")
    }
}

/// How a reply says a click was done.
fn clicked(count: i64, button: Button) -> &'static str {
    match (count, button) {
        (_, Button::Right) => "Right-clicked",
        (2, _) => "Double-clicked",
        (3, _) => "Triple-clicked",
        _ => "Clicked",
    }
}

/// Text as a reply quotes it: on one line, cut when long.
fn quoted(s: &str) -> String {
    Value::from(outline::clip(s, 200)).to_string()
}

/// What an element reads as after its own action, where that differs from `before`: for the
/// reply. Empty when nothing it says about itself changed. `after` is what's at its place now:
/// another object with another name isn't it, renamed, but something that moved up there.
/// `listed`: the reply goes on to list what changed in the window. `known`: the platform tells one
/// object from another there.
fn after_action(before: &Node, after: Option<&Node>, listed: bool, known: bool) -> String {
    let other = |a: &&Node| known && a.identity.is_some() && a.identity != before.identity;
    // One made anew, or the one beside it: what it says isn't about this one.
    if after.is_some_and(|a| other(&a) && a.role == before.role && a.name == before.name) {
        return String::new();
    }
    let after = after.filter(|a| !other(a));
    let Some(after) = after.filter(|a| a.role == before.role) else {
        return if listed {
            " It's no longer where it was (the window changed).".into()
        } else {
            " It's no longer where it was (the window changed): read the elements again before using a ref.".into()
        };
    };
    if after.name != before.name {
        return format!(" It's now {}.", after.describe());
    }
    if after.checked != before.checked {
        return match after.checked {
            Some(Checked::Yes) => " It's now checked.".into(),
            Some(Checked::No) => " It's now unchecked.".into(),
            Some(Checked::Mixed) => " It's now mixed.".into(),
            // A menu item's check mark, taken off.
            None => " It's no longer checked.".into(),
        };
    }
    if after.expanded != before.expanded {
        return match after.expanded {
            Some(true) => " It's now expanded.".into(),
            Some(false) => " It's now collapsed.".into(),
            None => String::new(),
        };
    }
    if after.selected != before.selected {
        return if after.selected {
            " It's now selected.".into()
        } else {
            " It's no longer selected.".into()
        };
    }
    if after.value != before.value && !after.secure {
        return format!(
            " It now reads {}.",
            quoted(after.value.as_deref().unwrap_or_default())
        );
    }
    String::new()
}

/// How often `wait` looks again for the text or element it waits for, and how long a field
/// clicked for the focus gets to say it has it.
/// The longest a plain `wait` pauses, and the longest one waits for text or an element: more is
/// waited up to these (and said so) rather than refused.
const WAIT_MOST_MS: f64 = 10_000.0;
const TIMEOUT_MOST_MS: f64 = 60_000.0;
const WAIT_POLL: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 400 });
const FOCUS_SETTLE: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 200 });

/// Elements: the window read as an outline, and its controls acted on by ref.
impl Computer {
    /// The window elements are read from and acted in: in the background the one worked in, in
    /// front the one in front (never Trek's).
    fn scope(&mut self) -> Result<Scope, String> {
        if !self.desktop.has_elements() {
            return Err(desktop::NO_ELEMENTS.into());
        }
        match self.mode {
            Mode::Background => {
                let w = self.working_window()?;
                // Its latest screenshot's pixels, or those a screenshot of it would have.
                let m = self
                    .target
                    .as_ref()
                    .and_then(|t| t.shot)
                    .filter(|m| {
                        (m.logical_w - w.w).abs() <= 1.0 && (m.logical_h - w.h).abs() <= 1.0
                    })
                    .unwrap_or_else(|| Mapping::for_display(w.w, w.h));
                Ok(Scope {
                    origin: (0.0, 0.0),
                    scale: m.scale,
                    image: (m.image_w, m.image_h),
                    w,
                })
            }
            Mode::Front => {
                let w = self
                    .desktop
                    .key_window()
                    .map_err(|e| {
                        format!(
                            "Couldn't check which window is in front ({e}), so nothing was done."
                        )
                    })?
                    .ok_or("No window is in front to read.")?;
                if is_trek(&w) {
                    return Err(off_words(&w.owner, OWN_WINDOW));
                }
                let m = self.mapping();
                Ok(Scope {
                    origin: (w.x, w.y),
                    scale: m.scale,
                    image: (m.image_w, m.image_h),
                    w,
                })
            }
        }
    }

    /// Read `scope`'s elements. Refs given for another window are dropped first: a ref names an
    /// element of the window it was read from.
    fn read(&mut self, scope: &Scope, menu_bar: bool) -> Result<desktop::Elements, String> {
        self.read_for(scope, menu_bar, None)
    }

    /// `read`, and in lists the rows that don't show whose words contain `find`.
    fn read_for(
        &mut self,
        scope: &Scope,
        menu_bar: bool,
        find: Option<&str>,
    ) -> Result<desktop::Elements, String> {
        if self.listed != Some(scope.w.id) {
            self.refs.clear();
            self.listed = Some(scope.w.id);
        }
        let reading = Reading {
            menu_bar,
            find: find.map(str::to_string),
            ..Reading::default()
        };
        // What came forward while a slow app is read still goes back at once.
        timing::part("read", || {
            self.ask(|c| {
                let mut watching = std::mem::take(&mut c.unsettled);
                let read = c.desktop.elements_with(&scope.w, &reading, &mut || {
                    for one in &mut watching {
                        c.look(Some(&mut one.watch));
                    }
                });
                c.unsettled = watching;
                read
            })
        })
    }

    /// How `scope`'s elements are written: frames in the pixels x/y tools take.
    fn view<'a>(
        scope: &Scope,
        filter: Option<&'a str>,
        interactive_only: bool,
        max: usize,
    ) -> View<'a> {
        View {
            filter,
            interactive_only,
            max,
            scale: scope.scale,
            origin: scope.origin,
            shows: Some(Frame {
                x: 0.0,
                y: 0.0,
                w: scope.w.w,
                h: scope.w.h,
            }),
        }
    }

    /// What `elements` answers: whose they are and how a frame reads, then the outline.
    fn outlined(&mut self, scope: &Scope, read: &desktop::Elements, view: &View) -> String {
        self.refs.cut = read.cut.is_some();
        let out = self.refs.outline(&read.roots, view);
        let w = &scope.w;
        let mut said = match self.mode {
            Mode::Background => format!(
                "Elements of {}'s window{} (window_id {}). frame=x,y,width,height in pixels of its screenshot ({}x{}).\n",
                w.owner,
                titled(w),
                w.id,
                scope.image.0,
                scope.image.1
            ),
            Mode::Front => format!(
                "Elements of {}'s window{}, the one in front. frame=x,y,width,height in pixels of the full-screen screenshot.\n",
                w.owner,
                titled(w)
            ),
        };
        if let Some(focused) = &out.focused {
            said.push_str(&format!("Focused: {focused}\n"));
        }
        said.push('\n');
        match (out.shown + out.more, view.filter) {
            (0, Some(filter)) => said.push_str(&format!(
                "(No element's role or name contains {filter:?}.)\n"
            )),
            (0, None) => said.push_str(
                "(Nothing here to read or act on: the app may draw everything itself. A screenshot shows it.)\n",
            ),
            _ => said.push_str(&out.text),
        }
        if let Some(cut) = read.cut {
            said.push_str(&format!(
                "… (There's more: the reading stopped early because {cut}.)\n"
            ));
        }
        said
    }

    fn elements(&mut self, args: &Value) -> ToolResult {
        if self.mode == Mode::Background
            && let Some(id) = opt_f64(args, "window_id")?
        {
            self.pick_window(id as i64)?;
        }
        let flag = |key: &str| args.get(key).and_then(Value::as_bool).unwrap_or(false);
        let max = opt_f64(args, "max")?.map_or(outline::DEFAULT_MAX, |m| {
            (m.max(1.0) as usize).min(outline::MOST)
        });
        let scope = self.scope()?;
        let read = self.read_for(&scope, flag("menu_bar"), opt_str(args, "filter"))?;
        let view = Self::view(
            &scope,
            opt_str(args, "filter"),
            flag("interactive_only"),
            max,
        );
        let mut said = self.outlined(&scope, &read, &view);
        if self.mode == Mode::Background {
            let whole = view.filter.is_none()
                && !view.interactive_only
                && max == outline::DEFAULT_MAX
                && !flag("menu_bar");
            if whole {
                self.seen = Some((scope.w.id, body_lines(&said)));
            }
            let w = &scope.w;
            if self.users_window().is_some_and(|f| f.pid == w.pid) {
                said.push_str(&format!(
                    "{} is the app the user is using right now (it's in front and they're at the Mac): acting there is refused until they switch to another app or step away (ask them, or wait).\n",
                    w.owner
                ));
            }
            said.push_str(self.elsewhere().trim_start());
            self.tell(activity("elements", "Reading".into(), w, None, None));
        }
        Ok(vec![text(said.trim_end())])
    }

    /// The element ref `r` names, found again in the window its elements were read from and
    /// proven the same one (`Refs::prove`), or followed to where it is now where there's no doubt
    /// which it is (`Refs::follow`): nothing is done to anything else.
    fn found_again(&mut self, r: &str) -> Result<(Scope, Node), String> {
        let scope = self.scope()?;
        if self.listed.is_some_and(|id| id != scope.w.id) {
            return Err(format!(
                "Ref {r} is from another window's elements; {}'s window{} is the one {} now. Read its elements and use a ref from that. Nothing was done.",
                scope.w.owner,
                titled(&scope.w),
                match self.mode {
                    Mode::Background => "you work in",
                    Mode::Front => "in front",
                }
            ));
        }
        self.refs.good(r)?;
        let place = self.refs.get(r)?.place.clone();
        let now = timing::part("find", || self.desktop.element_at(&scope.w, &place))?;
        let refused = match (self.refs.prove(r, now.as_ref()), now) {
            // Others read the same: which one it is, only the whole window says.
            (Ok(_), Some(_)) if self.refs.alike(r) => None,
            (Ok(_), Some(now)) => {
                self.still_says(r, &scope, &now)?;
                return Ok((scope, now));
            }
            (Ok(_), None) => {
                Some("That element isn't there any more. Read the elements again.".to_string())
            }
            (Err(e), _) => Some(e),
        };
        if !self.desktop.works_behind()
            && let Some(refused) = refused
        {
            return Err(refused);
        }
        let refuse = |c: &Self, why: &str| match &refused {
            Some(refused) => Err(format!("{refused} {why}").trim_end().to_string()),
            None => Err(c.refs.doubted(r, why)),
        };
        // Its own place says it isn't that one: the whole window is looked through for it.
        let read = self.read(&scope, place.first() == Some(&1))?;
        if read.cut.is_some() {
            return refuse(self, "");
        }
        match self.refs.follow(r, &read.roots) {
            Ok(None) => refuse(self, ""),
            Err(why) => refuse(self, &why),
            // As it is now that it's about to be acted on, with the actions it says it has.
            Ok(Some(found)) => match self.desktop.element_at(&scope.w, &found.place)? {
                Some(now) if self.refs.prove(r, Some(&now)).is_ok() => {
                    self.still_says(r, &scope, &now)?;
                    Ok((scope, now))
                }
                _ => refuse(self, ""),
            },
        }
    }

    /// Refuses when what `now`, the element ref `r` names, is in and goes by (a list's row, the
    /// question it answers) says something else than it did (`Refs::prove_held`).
    fn still_says(&self, r: &str, scope: &Scope, now: &Node) -> Result<(), String> {
        if !self.desktop.works_behind() {
            return Ok(());
        }
        for held in self.refs.get(r)?.held() {
            // The element was just found at its place, so what it's in is what that goes through.
            let Some(at) = now.place.len().checked_sub(held.up) else {
                continue;
            };
            let whole = timing::part("find", || {
                self.desktop
                    .whole_at(&scope.w, &now.place[..at], held.lists)
            })?;
            self.refs.prove_held(r, held, whole.as_ref())?;
        }
        Ok(())
    }

    /// Asked right before `was`, found by ref `r` in `w`, is acted on: whether it's still the one
    /// (`found_again`), can still be used, and is where it was.
    fn still_that(&mut self, r: &str, w: &WindowInfo, was: &Node) -> Result<(), String> {
        if !self.desktop.works_behind() {
            return Ok(());
        }
        let (scope, now) = self.found_again(r)?;
        let at = |w: &WindowInfo| (w.id, w.x, w.y, w.w, w.h);
        let same = (now.identity, now.frame, &now.place) == (was.identity, was.frame, &was.place);
        if at(&scope.w) != at(w) || !same {
            return Err(self
                .refs
                .doubted(r, "It changed while it was about to be used."));
        }
        if now.disabled {
            return Err(self.refs.doubted(r, "It's disabled now."));
        }
        Ok(())
    }

    /// How a reply names `now`, the element ref `r` names: a row by the first of its words.
    fn called(&self, r: Option<&str>, now: &Node) -> String {
        r.filter(|_| now.role == "row" && now.name.is_empty())
            .and_then(|r| self.refs.get(r).ok())
            .map_or_else(|| now.describe(), outline::Seen::describe)
    }

    /// Whether the centre of `frame` (an element's, in the window's own coordinates) is within
    /// the window: where a click on it goes.
    fn centre_in(w: &WindowInfo, frame: Option<Frame>) -> Option<(f64, f64)> {
        let window = Frame {
            x: 0.0,
            y: 0.0,
            w: w.w,
            h: w.h,
        };
        frame.map(Frame::centre).filter(|c| window.holds(*c))
    }

    /// `centre_in`, for the element ref `r` names: also within the scroll area it's in, past whose
    /// edge something else of the window shows.
    fn centre_of(&self, r: &str, w: &WindowInfo, frame: Option<Frame>) -> Option<(f64, f64)> {
        let within = self.refs.get(r).ok().and_then(|seen| seen.within);
        Self::centre_in(w, frame).filter(|c| within.is_none_or(|f| f.holds(*c)))
    }

    /// Whether a click at `at` lands in what the scroll area that `now`, ref `r`'s element, is in
    /// shows by now: a bar opened beside it makes it smaller, with nothing in it moved.
    fn shows_still(
        &self,
        r: &str,
        w: &WindowInfo,
        now: &Node,
        at: (f64, f64),
    ) -> Result<bool, String> {
        if !self.desktop.works_behind() || self.refs.get(r)?.within.is_none() {
            return Ok(true);
        }
        let within = self.desktop.shown_in(w, &now.place)?;
        Ok(within.is_none_or(|f| f.holds(at)))
    }

    /// Click at (`cx`, `cy`) in `w`'s own coordinates, the way the mode clicks: behind, or with
    /// the real pointer where no other window is over the point, once `still` has found that what's
    /// there is still what's meant. What was put back, for the reply.
    #[allow(clippy::too_many_arguments)]
    fn click_in(
        &mut self,
        w: &WindowInfo,
        (cx, cy): (f64, f64),
        button: Button,
        count: i64,
        what: &str,
        still: Still,
    ) -> Result<String, String> {
        match self.mode {
            Mode::Background => self.post_when(
                w,
                &Input::Click {
                    x: cx,
                    y: cy,
                    button,
                    count: count as u32,
                },
                still,
            ),
            Mode::Front => {
                let (sx, sy) = (w.x + cx, w.y + cy);
                let clear = |c: &Self| {
                    c.keep_off_trek(&[(sx, sy)])?;
                    let windows = c.desktop.windows().unwrap_or_default();
                    if window_at(&windows, sx, sy).is_some_and(|top| top.id != w.id) {
                        return Err(format!(
                            "Another window covers {what} now, so the click would land there. Nothing was done."
                        ));
                    }
                    Ok(())
                };
                clear(self)?;
                still(self)?;
                // Another window may have come over it while it was looked at again.
                if self.desktop.works_behind() {
                    clear(self)?;
                }
                self.desktop.click(sx, sy, button, count as u32)?;
                Ok(String::new())
            }
        }
    }

    /// `press`: an element's own accessibility action, by ref. No pointer or key event is made
    /// and nothing is given the focus.
    fn press(&mut self, args: &Value) -> ToolResult {
        let menu = opt_str(args, "menu").filter(|m| !m.trim().is_empty());
        let action = match opt_str(args, "action") {
            None => Action::Press,
            Some(a) => Action::parse(a).ok_or_else(|| {
                format!(
                    "Unknown action {a:?}; use press, show_menu, increment, decrement, confirm or cancel"
                )
            })?,
        };
        let (scope, now) = match (menu, opt_str(args, "ref")) {
            (Some(_), Some(_)) => return Err("Give ref or menu, not both.".into()),
            (Some(path), None) => self.menu_item(path)?,
            (None, _) => self.found_again(arg_str(args, "ref")?)?,
        };
        let w = scope.w.clone();
        if self.mode == Mode::Background {
            self.keep_out_of_users_app(&w)?;
        }
        let what = self.called(opt_str(args, "ref"), &now);
        if now.disabled {
            return Err(format!("{what} is disabled, so nothing was done."));
        }
        let identity = now.identity.filter(|_| now.actions.contains(&action));
        let Some(identity) = identity else {
            let has: Vec<&str> = now.actions.iter().map(|a| a.name()).collect();
            return Err(format!(
                "{what} has no {} action of its own ({}). Nothing was done: click it instead (click with its ref).",
                action.name(),
                if has.is_empty() {
                    "it has none".to_string()
                } else {
                    format!("it has {}", has.join(", "))
                }
            ));
        };
        let perform = |desktop: &dyn Desktop| {
            desktop
                .perform(&w, identity, action)
                .map_err(|e| format!("{what} wasn't acted on: {e} Nothing was done."))
        };
        let mut still = |c: &mut Self| match opt_str(args, "ref") {
            Some(r) => c.still_that(r, &w, &now),
            // A menu can fill in again while it's read.
            None => match c.desktop.element_at(&w, &now.place)? {
                Some(n)
                    if (&n.role, &n.name, n.identity, n.disabled)
                        == (&now.role, &now.name, now.identity, false) =>
                {
                    Ok(())
                }
                _ => Err(format!(
                    "The menu changed while {what} was about to be pressed. Nothing was done. Look again (elements with menu_bar)."
                )),
            },
        };
        let (done, raised) = match self.mode {
            Mode::Background => self.watched(&w, false, &mut still, perform)?,
            Mode::Front => {
                if self.desktop.works_behind() {
                    still(self)?;
                }
                (perform(self.desktop.as_ref())?, String::new())
            }
        };
        if self.mode == Mode::Background {
            let at = now.frame.map(Frame::centre);
            self.tell(activity(
                "press",
                format!("Pressing {}", outline::clip(&now.name, 32)),
                &w,
                at,
                None,
            ));
        }
        let place = self.elsewhere();
        // An open menu's item: what it does shows once the menu has closed.
        let closed =
            now.role == "menu item" && now.place.first() == Some(&0) && self.menu_closed(&w, &now);
        match done {
            Performed::Done => {
                let after = if closed {
                    " Its menu has closed.".to_string()
                } else {
                    // An app that doesn't answer has said nothing about it.
                    match self.ask(|c| c.desktop.element_at(&w, &now.place)) {
                        Ok(after) => after_action(
                            &now,
                            after.as_ref(),
                            self.mode == Mode::Background,
                            self.desktop.works_behind(),
                        ),
                        Err(_) if self.desktop.works_behind() => String::new(),
                        Err(_) => after_action(&now, None, self.mode == Mode::Background, false),
                    }
                };
                if let Some(acted) = &mut self.acted {
                    acted.shown = !after.is_empty();
                }
                let changed = self.changed();
                Ok(vec![text(format!(
                    "{} {what} by its own accessibility action: no pointer or key was sent.{after}{raised}{place}{changed}",
                    action.did(),
                ))])
            }
            // Not an error and not retried: whether it happened is for the agent to look at.
            Performed::Unknown(why) => {
                self.doubtful = true;
                let changed = self.changed();
                Ok(vec![text(format!(
                    "Outcome unknown: {what} was asked to {} by its own accessibility action, but {why}, so it may or may not have happened (an action that opens a dialog often ends this way). It was not tried again: read the elements, or take a screenshot, to see what happened before doing anything more.{raised}{place}{changed}",
                    action.name()
                ))])
            }
        }
    }

    /// Wait for the menu open in `w` that `item` was pressed in to close, for `SLOW` at most and
    /// only where the app is listened to; then for the app to go quiet again. Whether it closed.
    fn menu_closed(&mut self, w: &WindowInfo, item: &Node) -> bool {
        let Some(Acted {
            at,
            listening: true,
            ..
        }) = self.acted
        else {
            return false;
        };
        timing::part("wait", || {
            loop {
                let looked = std::time::Instant::now();
                // Another object at its place is something else of the window. An app that doesn't
                // answer hasn't said either way.
                let closed = match self.ask(|c| c.desktop.element_at(w, &item.place)) {
                    Ok(None) => true,
                    Ok(Some(n)) => n.role != item.role || n.identity != item.identity,
                    Err(_) => false,
                };
                if closed {
                    self.quieten(looked, looked + HUSH);
                    return true;
                }
                if looked >= at + SLOW {
                    return false;
                }
                self.quieten(looked, (at + SLOW).min(looked + RELOOK));
            }
        })
    }

    /// The menu item `path` names in the app's menu bar ("View > Scientific"), read without
    /// opening a menu: `press` then asks the item itself, as it does one named by a ref from
    /// `elements` with `menu_bar`. Each part is a menu's or an item's name, whatever its case and
    /// with or without the "…" a name ends in. Where a part isn't found, what there is at that
    /// level is said, so the next call can name it.
    fn menu_item(&mut self, path: &str) -> Result<(Scope, Node), String> {
        let scope = self.scope()?;
        let read = self.read(&scope, true)?;
        let Some(bar) = read.roots.get(1) else {
            return Err(format!(
                "{} has no menu bar to read. Nothing was done.",
                scope.w.owner
            ));
        };
        let mut at = bar;
        let mut under = "the menu bar".to_string();
        for part in path.split('>').map(str::trim).filter(|p| !p.is_empty()) {
            let mut named = vec![];
            let strict = self.desktop.works_behind();
            let Some(found) = named_below(at, part, strict, &mut named)? else {
                named.dedup();
                return Err(format!(
                    "No menu item {part:?} in {under}. It has: {}. Nothing was done.",
                    if named.is_empty() {
                        "nothing that can be read".to_string()
                    } else {
                        named.join(", ")
                    }
                ));
            };
            at = found;
            under = format!("{}", found.describe());
        }
        if std::ptr::eq(at, bar) {
            return Err("menu is empty: give the item's path, e.g. \"File > Save\".".into());
        }
        Ok((scope, at.clone()))
    }

    /// `click` with a ref: the element's centre, for a control that ignores `press`.
    fn click_ref(&mut self, args: &Value, r: &str) -> ToolResult {
        if ["x", "y"]
            .iter()
            .any(|k| args.get(k).is_some_and(|v| !v.is_null()))
        {
            return Err("Give ref, or x and y, not both.".into());
        }
        let (button, count) = click_kind(args)?;
        let (scope, now) = self.found_again(r)?;
        let w = scope.w.clone();
        if self.mode == Mode::Background {
            self.keep_out_of_users_app(&w)?;
        }
        let what = self.called(Some(r), &now);
        let Some(mut frame) = now.frame else {
            return Err(format!(
                "{what} doesn't say where it is, so there's nowhere to click. Nothing was done: use press with its ref."
            ));
        };
        // Scrolled out of view: where the element can be scrolled into view (Windows' ScrollItem
        // pattern, the Mac's scroll bars), it is, and found again where it is then, the same object.
        // Not one of several that read the same: which is which can't be told once it's scrolled.
        let mut now = now;
        let mut revealed = "";
        let scrolled = match now.identity {
            Some(identity)
                if self.centre_of(r, &w, Some(frame)).is_none() && !self.refs.alike(r) =>
            {
                self.nudged(&w, |desktop| desktop.reveal(&w, identity))
            }
            _ => Ok(false),
        };
        if let Err(e) = &scrolled
            && self.desktop.works_behind()
        {
            self.refs.scrolled();
            return Err(format!(
                "{what} is out of view. It was asked to scroll into view, but {e} Nothing was clicked. Read the elements again."
            ));
        }
        if scrolled == Ok(true) {
            self.refs.scrolled();
            self.pause(FOCUS_SETTLE);
            revealed = " (scrolled into view first)";
            let gone = || {
                format!(
                    "{what} was out of view, so it was asked to scroll itself into view; it isn't where it was among the window's elements now, so nothing was clicked. Read the elements again and click it by the ref it has then."
                )
            };
            if self.desktop.works_behind() {
                // Scrolling can make a list show another row in the same objects.
                now = self.found_again(r).map_err(only_scrolled)?.1;
                frame = now.frame.ok_or_else(gone)?;
            } else {
                frame = self
                    .desktop
                    .element_at(&w, &now.place)?
                    .filter(|a| {
                        a.identity == now.identity && a.role == now.role && a.name == now.name
                    })
                    .and_then(|a| a.frame)
                    .ok_or_else(gone)?;
            }
        }
        let outside = || {
            format!(
                "{what} is outside what the window shows (scrolled out of view), so there's nowhere to click. Nothing was done: scroll it into view and read the elements again, or use press with its ref."
            )
        };
        let Some((cx, cy)) = self.centre_of(r, &w, Some(frame)) else {
            return Err(match revealed {
                "" => outside(),
                _ if !self.desktop.works_behind() => outside(),
                _ => format!(
                    "{what} was asked to scroll into view, and its middle still doesn't show, so nothing was clicked. Read the elements again, or use press with its ref."
                ),
            });
        };
        let raised = self
            .click_in(&w, (cx, cy), button, count, &what, &mut |c| {
                if !c.shows_still(r, &w, &now, (cx, cy))? {
                    return Err(outside());
                }
                c.still_that(r, &w, &now)
            })
            .map_err(|e| match revealed {
                "" => e,
                _ if !self.desktop.works_behind() => e,
                _ => only_scrolled(e),
            })?;
        let (px, py) = (
            ((scope.origin.0 + cx) / scope.scale).round(),
            ((scope.origin.1 + cy) / scope.scale).round(),
        );
        let did = clicked(count, button);
        match self.mode {
            Mode::Background => {
                self.tell(activity(
                    "click",
                    "Clicking".into(),
                    &w,
                    Some((cx, cy)),
                    None,
                ));
                Ok(vec![text(format!(
                    "{did} {what} at its centre ({}, {}) in {}'s window, in the background{revealed}.{raised}{}{}",
                    fmt_num(px),
                    fmt_num(py),
                    w.owner,
                    self.elsewhere(),
                    self.changed()
                ))])
            }
            Mode::Front => Ok(vec![text(format!(
                "{did} {what} at its centre ({}, {}){revealed}.",
                fmt_num(px),
                fmt_num(py)
            ))]),
        }
    }

    /// `type_text` with a ref: the field is given the focus first (asked through accessibility,
    /// else by a click in it), and only once it says it has it is anything typed.
    fn type_ref(&mut self, args: &Value, r: &str) -> ToolResult {
        let s = arg_str(args, "text")?;
        if s.is_empty() {
            return Err("text is empty".into());
        }
        let (scope, now) = self.found_again(r)?;
        let w = scope.w.clone();
        match self.mode {
            Mode::Background => self.keep_out_of_users_app(&w)?,
            Mode::Front => self.keep_keys_off_trek()?,
        }
        let what = now.describe();
        if now.disabled {
            return Err(format!("{what} is disabled, so nothing was typed."));
        }
        let mut raised = String::new();
        let mut how = "";
        let mut focused = now.focused;
        if !focused && let Some(identity) = now.identity {
            focused = self
                .nudged(&w, |desktop| desktop.focus(&w, identity))
                .unwrap_or(false);
        }
        if !focused && let Some(centre) = self.centre_of(r, &w, now.frame) {
            raised = self.click_in(&w, centre, Button::Left, 1, &what, &mut |c| {
                if !c.shows_still(r, &w, &now, centre)? {
                    return Err(format!("{what} is out of view now. Nothing was done."));
                }
                c.still_that(r, &w, &now)
            })?;
            self.pause(FOCUS_SETTLE);
            focused = self
                .ask(|c| c.desktop.element_at(&w, &now.place))
                .map_err(|e| match self.desktop.works_behind() {
                    false => e,
                    true => format!(
                        "{what} was clicked for the keyboard focus, and nothing was typed: {e}"
                    ),
                })?
                .is_some_and(|n| {
                    n.focused && (!self.desktop.works_behind() || n.identity == now.identity)
                });
            how = " (it took the focus from a click in it, not when asked)";
        }
        // A field that won't take the focus may still take the text as its own value, through
        // accessibility (Windows' Value pattern): after what it holds, with no key sent. Never a
        // secure field's, nor text with a Return or a Tab in it, which typing would press.
        let mut added = false;
        if !focused {
            self.finish_looking();
            let tried = match now.identity {
                Some(identity) if !now.secure && !s.chars().any(char::is_control) => {
                    self.desktop.add_text(&w, identity, s)
                }
                _ => Err(desktop::NO_ELEMENTS.into()),
            };
            if let Err(e) = tried {
                let either = if e == desktop::NO_ELEMENTS {
                    String::new()
                } else {
                    format!(" Nor could the text be added to its value through accessibility: {e}")
                };
                return Err(format!(
                    "{what} didn't take the keyboard focus (asked through accessibility, then by a click in it), so nothing was typed: the text could have gone somewhere else. Read the elements to see what's [focused]; to type where the focus is, call type_text without ref.{either}"
                ));
            }
            added = true;
        }
        // Asked right before the keys go: they land wherever the focus is by then.
        let clicked = !how.is_empty();
        let mut still = |c: &mut Self| {
            let why = match c.found_again(r) {
                Ok((_, n)) if n.focused && n.identity == now.identity => return Ok(()),
                Ok(_) => format!("{what} doesn't have the keyboard focus any more."),
                Err(e) => e.replace(" Nothing was done.", ""),
            };
            let clicked = if clicked {
                "It was clicked for the focus, and nothing was typed."
            } else {
                "Nothing was typed."
            };
            Err(format!("{why} {clicked}"))
        };
        if added {
            how = " through accessibility, after what it held (it didn't take the keyboard focus, so no key was sent)";
        } else {
            match self.mode {
                Mode::Background => {
                    raised.push_str(&self.post_when(
                        &w,
                        &Input::Type(s.to_string()),
                        &mut still,
                    )?);
                    self.tell(activity("type", typing(s), &w, None, None));
                }
                Mode::Front => {
                    if self.desktop.works_behind() {
                        still(self)?;
                    }
                    self.desktop.type_text(s)?;
                    std::thread::sleep(AFTER_INPUT);
                }
            }
        }
        let after = self
            .ask(|c| c.desktop.element_at(&w, &now.place))
            .ok()
            .flatten();
        let known = self.desktop.works_behind();
        let after = after.filter(|a| {
            a.role == now.role && a.name == now.name && (!known || a.identity == now.identity)
        });
        // The text may not have got there: what was sent to come after it isn't done.
        self.doubtful = after
            .as_ref()
            .is_none_or(|a| !now.secure && a.value == now.value);
        if after.is_some() && self.refs.in_row(r) {
            // Reading its list can take a while, with nothing looking.
            self.finish_looking();
            let desktop = &self.desktop;
            self.refs.typed(r, now.value.as_deref(), s, &mut |at| {
                desktop.whole_at(&w, at, true).ok().flatten()
            });
        }
        let reads = match after {
            _ if now.secure && (after.is_some() || !known) => ". It's a secure field, so what it holds isn't read.".to_string(),
            None => ". It's no longer where it was (the window changed), so what it holds now isn't known: read the elements again.".to_string(),
            Some(a) if a.value == now.value => format!(
                ", but it reads as it did before ({}): the text may not have reached it. It wasn't typed again: look (elements, or a screenshot) before retrying.",
                quoted(a.value.as_deref().unwrap_or_default())
            ),
            Some(a) => format!(
                "; it now reads {}.",
                quoted(a.value.as_deref().unwrap_or_default())
            ),
        };
        Ok(vec![text(format!(
            "{} {} characters {} {what}{how}{reads}{raised}{}{}",
            if added { "Added" } else { "Typed" },
            s.chars().count(),
            if added { "to" } else { "into" },
            if self.mode == Mode::Background {
                self.elsewhere()
            } else {
                String::new()
            },
            self.changed()
        ))])
    }

    /// `wait`: for a time, or until text or an element shows (or goes) in the window, answered
    /// with its fresh elements either way.
    fn wait(&mut self, args: &Value) -> ToolResult {
        if !waits_on_elements(args) {
            let asked = arg_f64(args, "ms")?;
            let ms = asked.clamp(0.0, WAIT_MOST_MS);
            let until = std::time::Instant::now() + Duration::from_millis(ms as u64);
            loop {
                let left = until.saturating_duration_since(std::time::Instant::now());
                self.pause(left.min(WAIT_POLL));
                if left <= WAIT_POLL {
                    break;
                }
                if self.user.wrote() {
                    return Ok(vec![text(trek_ipc::WAIT_CUT)]);
                }
            }
            return Ok(vec![text(if ms < asked {
                format!(
                    "Waited {} ms, the most one wait takes (you asked for {}): call wait again to wait longer, or wait for text or an element to show.",
                    ms as u64,
                    fmt_num(asked)
                )
            } else {
                format!("Waited {} ms.", ms as u64)
            })]);
        }
        let (needle, by_text) = match (opt_str(args, "text"), opt_str(args, "element")) {
            (Some(t), None) => (t, true),
            (None, Some(e)) => (e, false),
            (Some(_), Some(_)) => return Err("Give text or element, not both.".into()),
            (None, None) => return Err("text or element is empty".into()),
        };
        let what = if by_text {
            format!("the text {needle:?}")
        } else {
            format!("an element matching {needle:?}")
        };
        let gone = args.get("gone").and_then(Value::as_bool).unwrap_or(false);
        let within = opt_f64(args, "timeout_ms")?
            .unwrap_or(10_000.0)
            .clamp(0.0, TIMEOUT_MOST_MS);
        let within = Duration::from_millis(within as u64);
        let started = std::time::Instant::now();
        let listening = self.mode == Mode::Background
            && self.working_window().is_ok_and(|w| self.desktop.listen(&w));
        loop {
            let looked = std::time::Instant::now();
            let scope = self.scope()?;
            let read = match self.read(&scope, false) {
                Ok(read) => read,
                // An app too busy to answer has said nothing either way: it's asked again
                // until the time is up.
                // The user wrote meanwhile: the wait ends for the message, with no window to show.
                Err(_) if started.elapsed() < within && self.user.wrote() => {
                    return Ok(vec![text(format!(
                        "{}\n\nThe window couldn't be read just now.",
                        trek_ipc::WAIT_CUT
                    ))]);
                }
                Err(_) if started.elapsed() < within => {
                    self.pause(WAIT_POLL);
                    continue;
                }
                Err(e) => return Err(e),
            };
            let there = if by_text {
                outline::has_text(&read.roots, needle)
            } else {
                outline::has_element(&read.roots, needle)
            };
            // Only a reading that got to the end shows that something has gone.
            let met = if gone {
                !there && read.cut.is_none()
            } else {
                there
            };
            let waited = started.elapsed();
            let cut = !met && waited < within && self.user.wrote();
            if met || cut || waited >= within {
                let view = Self::view(&scope, None, false, outline::DEFAULT_MAX);
                let outlined = self.outlined(&scope, &read, &view);
                if self.mode == Mode::Background {
                    self.seen = Some((scope.w.id, body_lines(&outlined)));
                }
                let outlined = outlined.trim_end();
                return if cut {
                    Ok(vec![text(format!("{}\n\n{outlined}", trek_ipc::WAIT_CUT))])
                } else if met {
                    Ok(vec![text(format!(
                        "{} after {:.1} s.\n\n{outlined}",
                        if gone {
                            format!("Gone: {what}")
                        } else {
                            format!("Found {what}")
                        },
                        waited.as_secs_f32()
                    ))])
                } else {
                    Err(format!(
                        "Waited {:.0} s, and {what} {}.\n\n{outlined}",
                        within.as_secs_f32(),
                        match (gone, there) {
                            (true, true) => "is still there",
                            (true, false) =>
                                "wasn't in what could be read, but the window couldn't be read to its end, so whether it has gone isn't known",
                            (false, _) => "never showed",
                        }
                    ))
                };
            }
            // An app that's listened to says when there's something new to read.
            if listening {
                timing::part("wait", || {
                    self.quieten(looked, std::time::Instant::now() + WAIT_POLL)
                });
            } else {
                self.pause(WAIT_POLL);
            }
        }
    }
}

/// How long without a key, click, scroll or pointer movement from the user before they count as
/// away from the Mac. Until then the app in front is theirs, though they may only be reading it: a
/// long page read without touching anything is still in use. The screen says so sooner when it
/// locks, sleeps or starts its screen saver, which the user's own settings time.
const AWAY_AFTER: Duration = Duration::from_secs(5 * 60);

/// How long a window that's listed but not on screen has to come on screen before it's taken
/// for gone (a window just opened can be off screen for a few seconds), and how often it's
/// looked for meanwhile.
const OPENING: Duration = Duration::from_millis(if cfg!(test) { 100 } else { 3000 });
const OPENING_POLL: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 150 });

/// How long an app is watched for bringing its window forward, once it has opened one more
/// window or a click or key has brought one up…
const SETTLE: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 1500 });
/// …and once an app that was launched shows its window: a cold start goes on for a while, and
/// can take the front more than once (Chrome does).
const LAUNCH_SETTLE: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 3000 });
/// How much of that watch `open_app` waits out before it answers, when the app has stayed behind
/// so far: the rest is kept after the reply (`Computer::after_reply`), while the agent reads it.
const FIRST_SETTLE: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 250 });
/// How long a window just opened gets to fill in before `open_app` answers with its elements
/// (until two readings a `READY_POLL` apart agree), and how long an action's reply waits to look
/// once more when the first look found nothing changed.
const READY: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 1200 });
const READY_POLL: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 100 });
const RELOOK: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 150 });
/// How long an app that said something changed has to say nothing more before what it did is
/// read, and how long after an action one that says nothing gets before a reply says so.
const HUSH: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 40 });
const SLOW: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 900 });
/// The most changed lines an action's reply lists before it gives the whole outline instead.
const CHANGES_MAX: usize = 40;
/// After the app last came forward it's watched this much longer, and for this many looks at
/// least (tests go by the looks: their time is no time), but never longer than `WATCH_MAX`.
const QUIET: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 1500 });
const QUIET_LOOKS: u32 = 8;
const WATCH_MAX: Duration = Duration::from_secs(10);
/// How often the windows are looked at while an app is watched. A window that comes forward is
/// seen within this, and its app is in front for about this long more than putting the user's
/// back takes (15 to 60 ms, measured on macOS 27).
const LOOK: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 6 });
/// How long the window server gets to show the user's window back in front (and how many looks
/// at least) before it's asked again; asked `TRIES` times to no effect, the app's window is
/// taken to stay.
const SHOWS: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 150 });
const SHOWS_LOOKS: u32 = 6;
const TRIES: u32 = 3;
/// The most askings one coming-forward gets, each new thing the app does answered at once: an
/// app that does something new at every look isn't asked back for ever.
const ASKS: u32 = 12;
/// How long ago a click of the user's can be and still be what brought a window forward, and
/// how long ago they can have let go of the app switcher's keys.
const CLICKED: Duration = Duration::from_millis(400);
const SWITCHED: Duration = Duration::from_millis(400);

/// How long after a click or key behind the windows are looked at for one it brought forward
/// (an app activating itself does within this; slower ones are caught at the next input).
const AFTER_INPUT: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 250 });

/// Said when the agent would drive the app the user is using. Not even in a window of its own:
/// within one app, the window the agent clicks or types in takes the keyboard from the user's.
fn in_use(app: &str) -> String {
    format!(
        "{app} is the app the user is using right now (it's in front and they're at the Mac, if only reading); ask them whether to work in it (they switch to another app, then you go on), or wait and try again. Nothing was done."
    )
}

/// Said when the window the agent worked in can't be worked in any more: what became of it.
fn gone(owner: &str, title: &str, how: &Whereabouts) -> String {
    let title = if title.is_empty() {
        String::new()
    } else {
        format!(" “{title}”")
    };
    let other =
        "work in another window: call list_windows and screenshot another window_id, or open_app.";
    match how {
        Whereabouts::Minimised(_) => format!(
            "{owner}'s window{title} is minimised. Restoring it would put it in front of the user's windows, so ask them to restore it, or {other}"
        ),
        Whereabouts::Hidden(_) => format!(
            "{owner}'s window{title} is hidden, with the rest of {owner}. Showing it would put {owner} in front of the user's windows, so ask them to show it, or {other}"
        ),
        Whereabouts::NotShowing(_) => format!(
            "{owner}'s window{title} isn't on screen any more: {owner} closed it or put it away. Call list_windows and screenshot another window_id, or open_app."
        ),
        Whereabouts::Closed | Whereabouts::OnScreen(_) | Whereabouts::OtherSpace { .. } => {
            format!(
                "{owner}'s window{title} has closed. Call list_windows and screenshot another window_id, or open_app."
            )
        }
    }
}

/// Said when the window the agent works in couldn't be captured (`e`): on another Space that's
/// what's in the way, and the user can bring it back.
fn unseen(w: &WindowInfo, place: Place, e: String) -> String {
    if place == Place::Here {
        return e;
    }
    format!(
        "{}'s window{} {} and can't be seen from here ({e}). Ask the user to bring it to the desktop they're on (or out of full screen), or work in another window: call list_windows and screenshot another window_id, or open_app.",
        w.owner,
        titled(w),
        place.said()
    )
}

/// Said when the app the agent opened shows no window: keys reach it, nothing else does.
const NO_WINDOW_YET: &str = "Keys go to it now, to whatever it has focused: a document app may hold its Open dialog out of sight (it shows only in front), and typing or Return would go there. Press cmd+n first for a new window (in most apps; in Notes or Calendar it makes a new item instead), then call list_windows and screenshot with the window's window_id.";

/// What Trek shows while the agent waits for the user's app.
fn waiting(app: &str) -> String {
    format!("Waiting: you're using {app}")
}

/// ` “Title”`, or nothing for an untitled window.
fn titled(w: &WindowInfo) -> String {
    if w.title.is_empty() {
        String::new()
    } else {
        format!(" “{}”", w.title)
    }
}

/// The app `open_app` works in.
#[derive(Debug, PartialEq)]
enum Pick {
    /// Running: its own windows are used, it isn't launched again.
    Running(RunningApp),
    /// Not running: this copy is launched.
    Launch(AppBundle),
    Missing,
}

/// Whether running app `a` is the one `name` (a name, bundle id or path) means, exactly.
fn names(a: &RunningApp, name: &str) -> bool {
    let name = name.trim().trim_end_matches('/');
    if name.contains('/') {
        return a.path.as_deref().map(|p| p.trim_end_matches('/')) == Some(name);
    }
    let stem = name.strip_suffix(".app").unwrap_or(name);
    a.name.eq_ignore_ascii_case(stem)
        || a.bundle_id
            .as_deref()
            .is_some_and(|b| b.eq_ignore_ascii_case(name))
        || a.path.as_deref().is_some_and(|p| {
            let file = p
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or_default();
            file.strip_suffix(".app")
                .unwrap_or(file)
                .eq_ignore_ascii_case(stem)
        })
}

/// Two running processes of one app (by bundle id, else by name).
fn same_app(a: &RunningApp, b: &RunningApp) -> bool {
    match (&a.bundle_id, &b.bundle_id) {
        (Some(x), Some(y)) => x == y,
        _ => a.name == b.name,
    }
}

/// How good a place a copy of an app is to launch it from: /Applications first, then the
/// system's, the user's own Applications folder, anywhere else; build output, caches and the
/// Trash last (a debug build there shares the name and bundle id of the real app).
fn rank(path: &str) -> u8 {
    const BUILDS: [&str; 9] = [
        "/DerivedData/",
        "/.build/",
        "/build/",
        "/target/",
        "/.Trash/",
        "/Caches/",
        "/tmp/",
        "/private/",
        "/Volumes/",
    ];
    if BUILDS.iter().any(|b| path.contains(b)) {
        4
    } else if path.starts_with("/Applications/") {
        0
    } else if path.starts_with("/System/") {
        1
    } else if path.starts_with("/Users/") && path.contains("/Applications/") {
        2
    } else {
        3
    }
}

/// Which app `open_app` means by `name`: one that's running first (two copies running: the one
/// with a window in front), and only when none is, the best-placed copy on disk (`installed`,
/// asked for only then).
fn pick(
    name: &str,
    running: &[RunningApp],
    windows: &[WindowInfo],
    installed: impl FnOnce() -> Vec<AppBundle>,
) -> Pick {
    let mut apps: Vec<&RunningApp> = running
        .iter()
        .filter(|a| !is_trek_app(&a.name) && names(a, name))
        .collect();
    if apps.is_empty() {
        apps = running
            .iter()
            .filter(|a| !is_trek_app(&a.name) && is_app(&a.name, name))
            .collect();
    }
    let front = windows
        .iter()
        .find_map(|w| apps.iter().find(|a| a.pid == w.pid));
    if let Some(app) = front.or(apps.first()) {
        return Pick::Running((*app).clone());
    }
    let mut copies = installed();
    copies.retain(|c| !names_kept_off(&c.path) && !c.bundle_id.as_deref().is_some_and(kept_off));
    copies.sort_by(|a, b| (rank(&a.path), &a.path).cmp(&(rank(&b.path), &b.path)));
    copies
        .into_iter()
        .next()
        .map_or(Pick::Missing, Pick::Launch)
}

impl rpc::ToolSet for Computer {
    fn family(&self) -> &'static str {
        "computer"
    }

    fn instructions(&self) -> &'static str {
        match self.mode {
            Mode::Front => INSTRUCTIONS,
            Mode::Background => BACKGROUND_INSTRUCTIONS,
        }
    }

    fn tools(&self) -> Vec<ToolDef> {
        let xy = |what: &str| {
            json!({
                "x": {"type": "number", "description": format!("{what} x, in screenshot pixels")},
                "y": {"type": "number", "description": format!("{what} y, in screenshot pixels")},
            })
        };
        let mut click_props = xy("Click").as_object().cloned().unwrap_or_default();
        click_props.insert(
            "button".into(),
            json!({"type": "string", "enum": ["left", "right"], "default": "left"}),
        );
        click_props.insert(
            "count".into(),
            json!({"type": "integer", "enum": [1, 2, 3], "default": 1, "description": "1 = click, 2 = double-click, 3 = triple-click"}),
        );
        let mut scroll_props = xy("Pointer").as_object().cloned().unwrap_or_default();
        scroll_props.insert(
            "dx".into(),
            json!({"type": "integer", "default": 0, "description": "Horizontal scroll in lines; positive scrolls right"}),
        );
        scroll_props.insert(
            "dy".into(),
            json!({"type": "integer", "default": 0, "description": "Vertical scroll in lines; positive scrolls down (reveals content below)"}),
        );
        let behind = self.mode == Mode::Background;
        // Where windows have elements to read, `click` and `type_text` take a ref as well.
        let elements = self.desktop.has_elements();
        let mut type_props = json!({"text": {"type": "string", "description": "Text to type"}});
        let mut wait_props = json!({"ms": {"type": "integer", "minimum": 0, "maximum": 10000}});
        if elements {
            click_props.insert(
                "ref".into(),
                json!({"type": "string", "description": "An element's ref, instead of x and y"}),
            );
            type_props["ref"] = json!({"type": "string", "description": "The field's ref"});
            wait_props["text"] =
                json!({"type": "string", "description": "In an element's name or value"});
            wait_props["element"] =
                json!({"type": "string", "description": "In an element's role or name"});
            wait_props["gone"] = json!({"type": "boolean"});
            wait_props["timeout_ms"] =
                json!({"type": "integer", "description": "Default 10000, at most 60000"});
        }
        let mut shot_props = json!({
            "region": {
                "type": "object",
                "description": if behind { "Optional area to zoom into, in pixel coordinates of the window's latest screenshot" } else { "Optional area to zoom into, in full-screenshot pixel coordinates" },
                "properties": {
                    "x": {"type": "number"}, "y": {"type": "number"},
                    "width": {"type": "number"}, "height": {"type": "number"},
                },
                "required": ["x", "y", "width", "height"],
            },
        });
        if behind {
            shot_props["window_id"] = json!({"type": "integer", "description": "The window to work in, from list_windows; it stays the one you work in until you pick another"});
        }
        let pick =
            |front: &'static str, background: &'static str| if behind { background } else { front };
        // What a tool says where there are elements, and where there aren't.
        let with =
            |plain: &'static str, by_ref: &'static str| if elements { by_ref } else { plain };
        let mut tools = vec![
            ToolDef {
                name: "screenshot",
                description: pick(
                    "Capture the main display as a PNG (longest side ≤ 1568 px) plus the screen size and \
coordinate scale. Coordinates in this image are what click/move_mouse/drag/scroll expect. Pass `region` (in \
screenshot pixels) to get a higher-detail zoom of part of the screen; zooms don't change the click coordinate space.",
                    "Capture the window you work in as a PNG (longest side ≤ 1568 px), as it looks under whatever covers \
it, plus its size and coordinate scale. Pass `window_id` (from list_windows) to work in that window from now on. \
Coordinates in this image are what click/move_mouse/drag/scroll expect. Pass `region` (in screenshot pixels) for a \
higher-detail zoom; zooms don't change the click coordinate space. With no window picked yet it shows the whole screen, \
for finding your way.",
                ),
                input_schema: json!({"type": "object", "properties": shot_props}),
            },
            ToolDef {
                name: "click",
                description: pick(
                    with(
                        "Move the pointer to (x, y) in screenshot pixels and click. Supports right-click and double/triple-click.",
                        "Move the pointer to (x, y) in screenshot pixels, or to the centre of the element `ref` names, and click. Supports right-click and double/triple-click.",
                    ),
                    with(
                        "Click at (x, y) in pixels of the window's screenshot, in the background: the user's pointer doesn't move. Supports right-click and double/triple-click.",
                        "Click at (x, y) in pixels of the window's screenshot, or at the centre of the element `ref` names, in the background: the user's pointer doesn't move. Supports right-click and double/triple-click.",
                    ),
                ),
                input_schema: if elements {
                    json!({"type": "object", "properties": click_props})
                } else {
                    json!({"type": "object", "properties": click_props, "required": ["x", "y"]})
                },
            },
            ToolDef {
                name: "move_mouse",
                description: pick(
                    "Move the pointer to (x, y) in screenshot pixels without clicking (e.g. to reveal hover UI).",
                    "Point at (x, y) in pixels of the window's screenshot without clicking (e.g. to reveal hover UI), in the background.",
                ),
                input_schema: json!({"type": "object", "properties": xy("Target"), "required": ["x", "y"]}),
            },
            ToolDef {
                name: "drag",
                description: pick(
                    "Press the left button at `from`, move smoothly to `to`, and release. Coordinates in screenshot pixels.",
                    "Press the left button at `from`, move smoothly to `to`, and release, in the window, in the background. Coordinates in screenshot pixels.",
                ),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "from": point_schema("Start point in screenshot pixels"),
                        "to": point_schema("End point in screenshot pixels"),
                    },
                    "required": ["from", "to"],
                }),
            },
            ToolDef {
                name: "scroll",
                description: pick(
                    "Move the pointer to (x, y) in screenshot pixels and scroll by dx/dy lines (positive dy = down, positive dx = right).",
                    "Scroll by dx/dy lines at (x, y) in pixels of the window's screenshot (positive dy = down, positive dx = right), in the background.",
                ),
                input_schema: json!({"type": "object", "properties": scroll_props, "required": ["x", "y"]}),
            },
            ToolDef {
                name: "type_text",
                description: pick(
                    with(
                        "Type text into the focused element as keyboard input (Unicode-safe; newlines press Return, tabs press Tab). Click the field first to focus it.",
                        "Type text into the focused element as keyboard input (Unicode-safe; newlines press Return, tabs press Tab). Pass a field's `ref` to focus it first, or click it first.",
                    ),
                    with(
                        "Type text into the focused element of the window you work in (Unicode-safe; newlines press Return, tabs press Tab), in the background: the user's own typing isn't affected. Click the field first to focus it.",
                        "Type text into the focused element of the window you work in (Unicode-safe; newlines press Return, tabs press Tab), in the background: the user's own typing isn't affected. Pass a field's `ref` to focus it first, or click it first.",
                    ),
                ),
                input_schema: json!({
                    "type": "object",
                    "properties": type_props,
                    "required": ["text"],
                }),
            },
            ToolDef {
                name: "key",
                description: pick(KEY_DESCRIPTION, BACKGROUND_KEY_DESCRIPTION),
                input_schema: json!({
                    "type": "object",
                    "properties": {"combo": {"type": "string", "description": if IN_PIXELS { "Key combo joined with '+', e.g. \"ctrl+shift+t\"" } else { "Key combo joined with '+', e.g. \"cmd+shift+t\"" }}},
                    "required": ["combo"],
                }),
            },
            ToolDef {
                name: "open_app",
                description: pick(
                    OPEN_APP_DESCRIPTION,
                    "Work in a macOS app, by name, e.g. \"Safari\", \"Notes\", \"TextEdit\", behind the user's windows. Running already: its frontmost window is used and nothing is launched. Not running: it's launched behind (never brought forward). Refused while it's the app the user is using. Answers with the window's elements.",
                ),
                input_schema: if behind {
                    json!({
                        "type": "object",
                        "properties": {
                            "name": {"type": "string", "description": "Application name, bundle id or path"},
                            "new_window": {"type": "boolean", "default": false, "description": "Ask the running app for one more window to work in (it opens a window, not another copy of the app), so the user's own windows of it stay as they are. It presses cmd+n in the app, which in some (Notes, Calendar) makes a new item instead"},
                        },
                        "required": ["name"],
                    })
                } else {
                    json!({
                        "type": "object",
                        "properties": {"name": {"type": "string", "description": "Application name or path"}},
                        "required": ["name"],
                    })
                },
            },
            ToolDef {
                name: "zoom",
                description: "Part of the latest screenshot (region in its pixels), captured afresh at full detail.",
                input_schema: {
                    let mut props =
                        json!({"region": {"type": "object", "description": "As screenshot's"}});
                    if behind {
                        props["window_id"] = json!({"type": "integer"});
                    }
                    json!({"type": "object", "properties": props, "required": ["region"]})
                },
            },
            ToolDef {
                name: "list_windows",
                description: "List on-screen app windows front to back with owner app, title, pid and bounds (in screen points and screenshot pixels).",
                input_schema: json!({"type": "object", "properties": {}}),
            },
            ToolDef {
                name: "wait",
                description: with(
                    "Pause for `ms` milliseconds (max 10000), e.g. to let an app finish loading before the next screenshot.",
                    "Wait until `text` or an `element` shows in the window (`gone`: until it goes), answered with the window's fresh elements; or pause for `ms` milliseconds (max 10000).",
                ),
                input_schema: if elements {
                    json!({"type": "object", "properties": wait_props})
                } else {
                    json!({"type": "object", "properties": wait_props, "required": ["ms"]})
                },
            },
        ];
        if elements {
            let mut props = json!({
                "filter": {"type": "string", "description": "Only elements whose role or name contains this"},
                "interactive_only": {"type": "boolean", "description": "Only those you can act on"},
                "menu_bar": {"type": "boolean", "description": "Also the app's menus and their items (press an item by ref: no menu opens)"},
                "max": {"type": "integer", "description": "Most elements shown (default 150)"},
            });
            if behind {
                props["window_id"] = json!({"type": "integer", "description": "The window to work in, from list_windows"});
            }
            tools.push(ToolDef {
                name: "elements",
                description: pick(
                    "The window in front as an outline, one element a line: role, name, value, state and frame (x,y,width,height in screenshot pixels), with a ref like [ref=e12] on each one you can act on. Read it before a screenshot: names and places are exact.",
                    "The window you work in as an outline, one element a line: role, name, value, state and frame (x,y,width,height in pixels of its screenshot), with a ref like [ref=e12] on each one you can act on. Read it before a screenshot: names and places are exact.",
                ),
                input_schema: json!({"type": "object", "properties": props}),
            });
            let mut props = json!({
                "ref": {"type": "string", "description": "From elements, e.g. \"e12\""},
                "action": {"type": "string", "enum": ["press", "show_menu", "increment", "decrement", "confirm", "cancel"], "default": "press", "description": "show_menu: its context menu. The rest: for an element whose line lists them"},
            });
            if behind {
                props["menu"] = json!({"type": "string", "description": "Instead of ref: a menu bar item by its path, e.g. \"View > Enter Full Screen\" (no menu opens)"});
            }
            tools.push(ToolDef {
                name: "press",
                description: pick(
                    "An element's own action (a button's press), by its ref: no pointer or key is sent and nothing takes the focus. Refused if the element changed since you read it. If a control ignores it, click with its ref.",
                    "An element's own action (a button's press), by its ref, or a menu bar item's by its `menu` path: no pointer or key is sent and nothing takes the focus. Refused if the element changed since you read it. If a control ignores it, click with its ref.",
                ),
                input_schema: if behind {
                    json!({"type": "object", "properties": props})
                } else {
                    json!({"type": "object", "properties": props, "required": ["ref"]})
                },
            });
        }
        tools
    }

    fn call(&mut self, name: &str, args: &Value) -> ToolResult {
        self.noted.clear();
        let sent_with = self.desktop.works_behind()
            && self.failed.is_some_and(|at| at.elapsed() < self.together);
        let takes_a_window = TAKES_A_WINDOW.contains(&name) && name != "wait";
        // Sent together with an input: that one's app is looked out for first; `elements` looks
        // out while it reads (`ask`).
        if name != "elements" {
            self.finish_looking();
        }
        let taken = match self.mode {
            Mode::Background => self.user.took_computer(),
            _ => Some(false),
        };
        let result = if taken != Some(false) {
            Err(match taken {
                Some(_) => trek_ipc::COMPUTER_TAKEN_BACK,
                None => trek_ipc::COMPUTER_UNKNOWN,
            }
            .into())
        } else if sent_with && takes_a_window {
            Err(SENT_WITH.into())
        } else {
            self.dispatch(name, args)
        };
        let doubtful = std::mem::take(&mut self.doubtful);
        self.failed = (sent_with || doubtful || result.is_err()).then(std::time::Instant::now);
        let mut notes: Vec<String> = std::mem::take(&mut self.noted);
        // What the watch on an app just opened saw after `open_app` had answered: since the
        // last reply, or while this call waited.
        let late = std::mem::take(&mut self.late);
        if !late.is_empty() {
            notes.push(format!("Since your last call:{late}"));
        }
        if notes.is_empty() {
            return result;
        }
        let note = notes.join("\n\n");
        match result {
            Ok(mut content) => {
                content.push(text(note));
                Ok(content)
            }
            Err(e) => Err(format!("{e}\n\n{note}")),
        }
    }

    fn after_reply(&mut self, waiting: &mut dyn FnMut() -> bool) {
        // No longer listening can take an app a moment, with nothing looking.
        self.finish_looking();
        self.desktop.stop_listening();
        // That took a while, which the next step sent with it has waited out.
        let answered = std::time::Instant::now();
        let together = self.together;
        // Asked first: a look at the windows can take a while too.
        let mut sent_with = waiting();
        self.keep_watching(&mut || {
            let waits = waiting();
            sent_with |= waits && answered.elapsed() < together;
            waits
        });
        // So may putting an app back, which one that's here already waits out as well.
        let from = if sent_with {
            std::time::Instant::now()
        } else {
            answered
        };
        self.failed = self.failed.map(|_| from);
    }
}

/// Actions that take the `window_id` agents pass along with them, in the background, to work in
/// that window (`screenshot`, `elements` and `zoom` read it themselves).
const TAKES_A_WINDOW: &[&str] = &[
    "click",
    "move_mouse",
    "drag",
    "scroll",
    "type_text",
    "key",
    "press",
    "wait",
];

/// Asked right before something is acted on, whether it's still what was found: `Err` says why
/// not, and that nothing was done.
type Still<'a> = &'a mut dyn FnMut(&mut Computer) -> Result<(), String>;

/// What a call is answered that was sent with one that failed.
const SENT_WITH: &str = "The step sent before this one, in the same message, wasn't done or may not have been, and this one may have counted on it. Nothing was done. Read what that one was answered, then send this again if it's still right.";

/// How soon after another a call was sent in the same message: whoever sent it hadn't read that
/// one's answer, which takes a model a second or more.
const TOGETHER: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 600 });

/// The part of the latest screenshot a `zoom` asks for, as `screenshot`'s `region`: given as a
/// region (`{x, y, width, height}`, or corners `[x0, y0, x1, y1]`), or as x, y, width and height
/// themselves. `None`: the whole screenshot.
fn zoom_region(args: &Value) -> Result<Option<Value>, String> {
    match args.get("region") {
        Some(Value::Array(c)) => {
            let n: Vec<f64> = c.iter().filter_map(Value::as_f64).collect();
            let [x0, y0, x1, y1] = n[..] else {
                return Err("region as a list is its corners: [x0, y0, x1, y1]".into());
            };
            let (x, y) = (x0.min(x1), y0.min(y1));
            Ok(Some(
                json!({"x": x, "y": y, "width": (x1 - x0).abs(), "height": (y1 - y0).abs()}),
            ))
        }
        Some(r @ Value::Object(_)) => Ok(Some(r.clone())),
        Some(Value::Null) | None => {
            let keys = ["x", "y", "width", "height"];
            if keys
                .iter()
                .all(|k| args.get(k).is_some_and(Value::is_number))
            {
                Ok(Some(json!({
                    "x": args["x"], "y": args["y"], "width": args["width"], "height": args["height"],
                })))
            } else {
                Ok(None)
            }
        }
        Some(_) => Err("region is {x, y, width, height} in screenshot pixels".into()),
    }
}

impl Computer {
    /// `zoom`: a closer look at part of the latest screenshot, captured afresh at full detail
    /// (what `screenshot` gives with a `region`); with no region, the screenshot itself.
    fn zoom(&mut self, args: &Value) -> ToolResult {
        let mut shot = json!({});
        if let Some(id) = args.get("window_id").filter(|v| !v.is_null()) {
            shot["window_id"] = id.clone();
        }
        if let Some(region) = zoom_region(args)? {
            shot["region"] = region;
        }
        match self.mode {
            Mode::Background => self.bg_screenshot(&shot),
            Mode::Front => self.screenshot(&shot),
        }
    }

    fn dispatch(&mut self, name: &str, args: &Value) -> ToolResult {
        if needs_accessibility(name, args) && !self.desktop.may_post_input() {
            self.desktop.ask_to_post_input();
            return Err(format!(
                "{ACCESSIBILITY_ERROR}{}",
                self.desktop.permissions_note()
            ));
        }
        // A window_id on an action (agents pass the one they mean): work in that window.
        if self.mode == Mode::Background
            && TAKES_A_WINDOW.contains(&name)
            && let Some(id) = opt_f64(args, "window_id")?
            && self
                .target
                .as_ref()
                .is_none_or(|t| t.window.id != id as i64)
        {
            self.pick_window(id as i64)?;
        }
        if name == "zoom" {
            return self.zoom(args);
        }
        // By ref, in either mode: the element's own window, found again first.
        let by_ref = opt_str(args, "ref");
        match (name, by_ref) {
            ("elements", _) => return self.elements(args),
            ("press", _) => return self.press(args),
            ("click", Some(r)) => return self.click_ref(args, r),
            ("type_text", Some(r)) => return self.type_ref(args, r),
            ("wait", _) => return self.wait(args),
            _ => {}
        }
        if self.mode == Mode::Background {
            match name {
                "screenshot" => return self.bg_screenshot(args),
                "click" => return self.bg_click(args),
                "move_mouse" => return self.bg_move(args),
                "drag" => return self.bg_drag(args),
                "scroll" => return self.bg_scroll(args),
                "type_text" => return self.bg_type(args),
                "key" => return self.bg_key(args),
                "open_app" => return self.bg_open_app(args),
                _ => {}
            }
        }
        match name {
            "screenshot" => self.screenshot(args),
            "click" => self.click(args),
            "move_mouse" => self.move_mouse(args),
            "drag" => self.drag(args),
            "scroll" => self.scroll(args),
            "type_text" => self.type_text(args),
            "key" => self.key(args),
            "open_app" => self.open_app(args),
            "list_windows" => self.list_windows(),
            other => Err(format!("Unknown tool {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::Display;
    use crate::desktop::fake::{Event, Recording};

    /// A computer on `fake`, as if its last screenshot was of a 1512x982 display.
    fn on(fake: &Recording) -> Computer {
        Computer {
            last: Some(Mapping::for_display(1512.0, 982.0)),
            desktop: Box::new(fake.clone()),
            mode: Mode::Front,
            target: None,
            report: None,
            user: Default::default(),
            posted: None,
            clicked: None,
            front: None,
            refs: Refs::new("elements").wary(fake.behind),
            listed: None,
            seen: None,
            unsettled: vec![],
            acted: None,
            late: String::new(),
            noted: vec![],
            known: Default::default(),
            launch_settle: LAUNCH_SETTLE,
            window_settle: SETTLE,
            after_input: AFTER_INPUT,
            looking: None,
            failed: None,
            doubtful: false,
            together: TOGETHER,
        }
    }

    /// A computer on `fake` working in the background, with nothing picked yet.
    fn behind(fake: &Recording) -> Computer {
        Computer {
            mode: Mode::Background,
            ..on(fake)
        }
    }

    #[test]
    fn mapping_for_small_display_is_identity() {
        let m = Mapping::for_display(1512.0, 982.0);
        assert_eq!(m.scale, 1.0);
        assert_eq!((m.image_w, m.image_h), (1512, 982));
        assert_eq!(m.to_points(100.0, 200.0).unwrap(), (100.0, 200.0));
    }

    #[test]
    fn mapping_for_large_display_downscales() {
        let m = Mapping::for_display(2560.0, 1440.0);
        assert_eq!((m.image_w, m.image_h), (1568, 882));
        let (x, y) = m.to_points(1568.0, 882.0).unwrap();
        assert_eq!((x, y), (2559.0, 1439.0)); // clamped onto the display
        let (x, _) = m.to_points(784.0, 0.0).unwrap();
        assert!((x - 1280.0).abs() < 0.01);
        assert!(m.to_points(2000.0, 10.0).is_err());
        assert!(m.to_points(-50.0, 10.0).is_err());
    }

    use crate::rpc::ToolSet as _;

    /// Arguments each input tool would act on. Only ever passed to a `Computer` that isn't
    /// trusted, so nothing reaches the real mouse or keyboard.
    fn acting_args(tool: &str) -> Value {
        match tool {
            "click" | "move_mouse" => json!({"x": 10, "y": 10}),
            "drag" => json!({"from": {"x": 10, "y": 10}, "to": {"x": 20, "y": 20}}),
            "scroll" => json!({"x": 10, "y": 10, "dy": 3}),
            "type_text" => json!({"text": "hi"}),
            "key" => json!({"combo": "cmd+c"}),
            other => panic!("{other} posts no events"),
        }
    }

    #[test]
    fn input_tools_need_accessibility_and_do_nothing_without_it() {
        let fake = Recording {
            trusted: false,
            ..Recording::new()
        };
        let mut c = on(&fake);
        for tool in ["click", "move_mouse", "drag", "scroll", "type_text", "key"] {
            assert!(needs_accessibility(tool, &json!({})));
            assert_eq!(
                c.call(tool, &acting_args(tool)),
                Err(ACCESSIBILITY_ERROR.to_string()),
                "{tool}"
            );
        }
        assert_eq!(fake.events(), vec![], "nothing was posted");
        // Looking, launching and waiting need no Accessibility.
        for tool in ["screenshot", "list_windows", "open_app", "wait"] {
            assert!(!needs_accessibility(tool, &json!({"ms": 0})), "{tool}");
        }
        assert_eq!(
            c.call("wait", &json!({"ms": 0})),
            Ok(vec![text("Waited 0 ms.")])
        );
    }

    /// A window as `Desktop::windows` lists one.
    fn window(owner: &str, x: f64, y: f64, w: f64, h: f64) -> WindowInfo {
        WindowInfo {
            owner: owner.into(),
            title: String::new(),
            pid: 1,
            id: 1,
            x,
            y,
            w,
            h,
        }
    }

    #[test]
    fn the_mouse_and_keys_stay_out_of_treks_own_windows() {
        // Trek's window in front, covering the left of the screen; a browser behind it.
        let trek_in_front = vec![
            window("Trek", 0.0, 0.0, 800.0, 900.0),
            window("Safari", 0.0, 0.0, 1512.0, 982.0),
        ];
        let fake = Recording {
            windows: Ok(trek_in_front.clone()),
            ..Recording::new()
        };
        let mut c = on(&fake);
        // Every action that would land in it (or type into it) is refused before any event.
        assert_eq!(
            c.call("click", &json!({"x": 10, "y": 10})),
            Err(OWN_WINDOW.to_string())
        );
        assert_eq!(
            c.call("scroll", &json!({"x": 400, "y": 300, "dy": 3})),
            Err(OWN_WINDOW.to_string())
        );
        // A drag that starts outside and ends inside is refused too.
        assert_eq!(
            c.call(
                "drag",
                &json!({"from": {"x": 1200, "y": 500}, "to": {"x": 100, "y": 100}})
            ),
            Err(OWN_WINDOW.to_string())
        );
        assert_eq!(
            c.call("type_text", &json!({"text": "y"})),
            Err(OWN_KEYS.to_string())
        );
        assert_eq!(
            c.call("key", &json!({"combo": "return"})),
            Err(OWN_KEYS.to_string())
        );
        assert_eq!(fake.events(), vec![], "nothing reached the desktop");
        // Outside Trek's window the click goes through, to the point it was given.
        assert!(c.call("click", &json!({"x": 1200, "y": 500})).is_ok());
        assert_eq!(
            fake.events(),
            vec![Event::Click {
                x: 1200.0,
                y: 500.0,
                button: Button::Left,
                count: 1
            }]
        );
        // The window a point is in is the frontmost one holding it; a dev build counts as Trek.
        assert_eq!(
            window_at(&trek_in_front, 10.0, 10.0).map(|w| w.owner.as_str()),
            Some("Trek")
        );
        assert_eq!(
            window_at(&trek_in_front, 1200.0, 500.0).map(|w| w.owner.as_str()),
            Some("Safari")
        );
        assert_eq!(
            window_at(&trek_in_front, 5000.0, 5000.0).map(|w| w.owner.as_str()),
            None
        );
        assert!(
            is_trek(&window("trek", 0.0, 0.0, 1.0, 1.0))
                && !is_trek(&window("Trekking Maps", 0.0, 0.0, 1.0, 1.0))
        );
        // An app the session is kept off is as far out of reach, whatever it's asked for by.
        assert!(is_trek(&window("kept off", 0.0, 0.0, 1.0, 1.0)));
        for name in [
            "Kept Off",
            "com.example.KeptOff",
            "/System/Applications/Kept Off.app/",
        ] {
            assert!(names_kept_off(name), "{name}");
        }
        assert!(!names_kept_off("Kept Offline") && !names_kept_off(""));
        assert!(off_words("Kept Off", OWN_WINDOW).contains("Kept Off is off limits"));
        assert_eq!(off_words("Trek", OWN_WINDOW), OWN_WINDOW);
        // Nor is it told of that app's windows, whose titles say who the owner writes to.
        let messages = Recording {
            windows: Ok(vec![
                window("Kept Off", 0.0, 0.0, 700.0, 900.0),
                window("Safari", 0.0, 0.0, 700.0, 900.0),
            ]),
            ..Recording::new()
        };
        let listed = on(&messages).call("list_windows", &json!({})).unwrap();
        let listed = serde_json::to_string(&listed).unwrap();
        assert!(
            listed.contains("Safari") && !listed.contains("Kept Off"),
            "{listed}"
        );
        // The windows can't be listed: nothing is done unchecked.
        let blind = Recording {
            windows: Err("no window list".into()),
            ..Recording::new()
        };
        let mut c = on(&blind);
        assert!(
            c.call("click", &json!({"x": 10, "y": 10}))
                .is_err_and(|e| e.contains("nothing was done"))
        );
        assert!(
            c.call("key", &json!({"combo": "return"}))
                .is_err_and(|e| e.contains("nothing was typed"))
        );
        assert_eq!(blind.events(), vec![]);
    }

    #[test]
    fn the_system_saying_a_point_is_treks_is_enough_to_refuse() {
        // The list's frontmost window there is an overlay covering the whole screen (NVIDIA's is,
        // on Windows, without being marked click-through), but the system's own hit test says the
        // click would reach Trek beneath it: refused.
        let fake = Recording {
            windows: Ok(vec![
                window("NVIDIA Overlay", 0.0, 0.0, 1512.0, 982.0),
                window("trek", 0.0, 0.0, 800.0, 900.0),
            ]),
            owner_at: Some("trek".into()),
            ..Recording::new()
        };
        let mut c = on(&fake);
        assert_eq!(
            c.call("click", &json!({"x": 10, "y": 10})),
            Err(OWN_WINDOW.to_string())
        );
        assert_eq!(fake.events(), vec![]);
        // Keys go by the window in front, whatever is under the mouse.
        assert!(c.call("key", &json!({"combo": "escape"})).is_ok());
    }

    #[test]
    fn keys_go_by_the_window_that_takes_them_not_the_front_of_the_list() {
        // On Windows an always-on-top window (the taskbar, an overlay) leads the list whichever
        // app has the focus; the desktop says who does.
        let taskbar = window("Explorer", 0.0, 940.0, 1512.0, 42.0);
        let on_top = vec![
            taskbar.clone(),
            window("Notepad", 0.0, 0.0, 800.0, 900.0),
            window("trek", 0.0, 0.0, 1512.0, 982.0),
        ];
        // Trek has the focus: refused, though the list leads with the taskbar.
        let fake = Recording {
            windows: Ok(on_top),
            key_window: Some(Ok(Some(window("trek", 0.0, 0.0, 1512.0, 982.0)))),
            ..Recording::new()
        };
        let mut c = on(&fake);
        assert_eq!(
            c.call("type_text", &json!({"text": "y"})),
            Err(OWN_KEYS.to_string())
        );
        assert_eq!(
            c.call("key", &json!({"combo": "return"})),
            Err(OWN_KEYS.to_string())
        );
        assert_eq!(fake.events(), vec![]);
        // Trek is high in the list but another app has the focus: the keys go to that app.
        let fake = Recording {
            windows: Ok(vec![window("trek", 0.0, 0.0, 1512.0, 982.0), taskbar]),
            key_window: Some(Ok(Some(window("Notepad", 0.0, 0.0, 800.0, 900.0)))),
            ..Recording::new()
        };
        let mut c = on(&fake);
        assert!(c.call("key", &json!({"combo": "ctrl+s"})).is_ok());
        assert_eq!(
            fake.events(),
            vec![Event::Key(keys::parse("ctrl+s").unwrap())]
        );
        // The focus can't be read: nothing is typed unchecked.
        let blind = Recording {
            key_window: Some(Err("no foreground".into())),
            ..Recording::new()
        };
        let mut c = on(&blind);
        assert!(
            c.call("type_text", &json!({"text": "y"}))
                .is_err_and(|e| e.contains("nothing was typed"))
        );
        assert!(
            c.call("key", &json!({"combo": "return"}))
                .is_err_and(|e| e.contains("nothing was typed"))
        );
        assert_eq!(blind.events(), vec![]);
    }

    #[test]
    fn the_systems_hit_test_guards_every_pointer_action() {
        // Whatever the window list says (nothing here), the system's own answer that the point
        // is Trek's is enough to refuse a click, a scroll, or a drag starting or ending there.
        let fake = Recording {
            owner_at: Some("Trek".into()),
            ..Recording::new()
        };
        let mut c = on(&fake);
        assert_eq!(
            c.call("click", &json!({"x": 100, "y": 100, "button": "right"})),
            Err(OWN_WINDOW.to_string())
        );
        assert_eq!(
            c.call("scroll", &json!({"x": 100, "y": 100, "dy": 3})),
            Err(OWN_WINDOW.to_string())
        );
        assert_eq!(
            c.call(
                "drag",
                &json!({"from": {"x": 1, "y": 1}, "to": {"x": 100, "y": 100}})
            ),
            Err(OWN_WINDOW.to_string())
        );
        assert_eq!(fake.events(), vec![]);
        // Another app's answer lets them through.
        let fake = Recording {
            owner_at: Some("Notepad".into()),
            ..Recording::new()
        };
        assert!(
            on(&fake)
                .call("click", &json!({"x": 100, "y": 100}))
                .is_ok()
        );
    }

    #[test]
    fn bad_arguments_are_refused_before_any_event() {
        // Trusted, but every call here fails its checks before posting anything.
        let fake = Recording::new();
        let mut c = on(&fake);
        let refused =
            |c: &mut Computer, tool: &str, args: Value| c.call(tool, &args).expect_err(tool);
        assert!(refused(&mut c, "click", json!({})).contains("`x`"));
        assert!(
            refused(&mut c, "click", json!({"x": 10, "y": 10, "count": 4}))
                .contains("count must be")
        );
        assert!(
            refused(
                &mut c,
                "click",
                json!({"x": 10, "y": 10, "button": "middle"})
            )
            .contains("Unknown button")
        );
        assert!(
            refused(&mut c, "click", json!({"x": 5000, "y": 10}))
                .contains("outside the screenshot (1512x982)")
        );
        assert!(
            refused(&mut c, "move_mouse", json!({"x": 10, "y": -40}))
                .contains("outside the screenshot")
        );
        assert!(refused(&mut c, "drag", json!({"from": {"x": 10, "y": 10}})).contains("`to`"));
        assert!(
            refused(
                &mut c,
                "drag",
                json!({"from": {"x": 10, "y": 10}, "to": {"x": 10, "y": 9000}})
            )
            .contains("outside the screenshot")
        );
        assert!(refused(&mut c, "scroll", json!({"x": 10, "y": 10})).contains("non-zero dx or dy"));
        assert!(refused(&mut c, "type_text", json!({"text": ""})).contains("empty"));
        assert!(refused(&mut c, "key", json!({"combo": "cmd+nope"})).contains("nope"));
        assert!(refused(&mut c, "open_app", json!({"name": "  "})).contains("empty"));
        // A wait longer than one takes is waited up to that, and said so: not refused.
        let waited = reply(c.call("wait", &json!({"ms": 20_000})));
        assert!(
            waited.starts_with("Waited 10000 ms, the most one wait takes (you asked for 20000)"),
            "{waited}"
        );
        assert!(refused(&mut c, "teleport", json!({})).contains("Unknown tool"));
        assert_eq!(fake.events(), vec![]);
    }

    #[test]
    fn every_tool_has_an_object_schema_and_a_handler() {
        let fake = Recording {
            trusted: false,
            ..Recording::new()
        };
        let mut c = on(&fake);
        let tools = c.tools();
        let mut names: Vec<&str> = tools.iter().map(|t| t.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), tools.len(), "names are unique");
        // The same tools on every platform.
        assert_eq!(
            names,
            vec![
                "click",
                "drag",
                "key",
                "list_windows",
                "move_mouse",
                "open_app",
                "screenshot",
                "scroll",
                "type_text",
                "wait",
                "zoom"
            ]
        );
        for t in &tools {
            let schema = t.to_json()["inputSchema"].clone();
            assert_eq!(schema["type"], "object", "{}", t.name);
            let props = schema["properties"]
                .as_object()
                .unwrap_or_else(|| panic!("{} has properties", t.name));
            for req in schema["required"].as_array().into_iter().flatten() {
                assert!(
                    props.contains_key(req.as_str().unwrap()),
                    "{} requires {req}, which it doesn't describe",
                    t.name
                );
            }
            assert!(!t.description.is_empty());
            // Every listed tool is handled (screenshots, zooms and the window list are answered below).
            if !matches!(t.name, "screenshot" | "list_windows" | "zoom") {
                let err = c.call(t.name, &json!({})).expect_err(t.name);
                assert!(!err.contains("Unknown tool"), "{}: {err}", t.name);
            }
        }
        // The coordinates every pointer tool takes are screenshot pixels.
        for name in ["click", "move_mouse", "scroll"] {
            let t = tools.iter().find(|t| t.name == name).unwrap();
            assert_eq!(t.input_schema["required"], json!(["x", "y"]));
            assert!(
                t.input_schema["properties"]["x"]["description"]
                    .as_str()
                    .unwrap()
                    .contains("screenshot pixels")
            );
        }
        // Each platform's text names only its own keys and apps.
        let key = tools.iter().find(|t| t.name == "key").unwrap().description;
        let open = tools
            .iter()
            .find(|t| t.name == "open_app")
            .unwrap()
            .description;
        if cfg!(windows) {
            assert!(
                key.contains("ctrl+c") && key.contains("win") && !key.contains("fn"),
                "{key}"
            );
            assert!(
                !open.contains("macOS") && !INSTRUCTIONS.contains("macOS"),
                "{open}"
            );
        } else if cfg!(target_os = "linux") {
            assert!(
                key.contains("ctrl+c") && key.contains("super") && !key.contains("fn"),
                "{key}"
            );
            assert!(
                open.contains("desktop entry")
                    && !open.contains("macOS")
                    && !open.contains("Windows"),
                "{open}"
            );
            assert!(
                INSTRUCTIONS.contains("X11")
                    && INSTRUCTIONS.contains("Wayland")
                    && !INSTRUCTIONS.contains("macOS")
                    && !INSTRUCTIONS.contains("Windows"),
                "{INSTRUCTIONS}"
            );
        } else {
            assert!(key.contains("cmd+c") && open.contains("macOS"));
        }
    }

    #[test]
    fn retina_screenshots_map_back_to_screen_points() {
        // 14" MacBook Pro at its default size: 1512x982 points, captured at 3024x1964 pixels and
        // scaled to 1512 wide, so a screenshot pixel is a point.
        assert_eq!(full_side(1512.0, 982.0), 1512);
        let m = Mapping::from_image(1512.0, 982.0, 1512, 982);
        assert_eq!(m.scale, 1.0);
        assert_eq!(m.to_points(756.0, 491.0), Ok((756.0, 491.0)));
        // 16" at 1728x1117 points (3456x2234 pixels): capped at 1568, aspect kept by `sips`.
        assert_eq!(full_side(1728.0, 1117.0), 1568);
        let m = Mapping::from_image(1728.0, 1117.0, 1568, 1014);
        assert_eq!(
            (m.image_w, m.image_h),
            (
                Mapping::for_display(1728.0, 1117.0).image_w,
                Mapping::for_display(1728.0, 1117.0).image_h
            )
        );
        let (x, y) = m.to_points(784.0, 507.0).unwrap();
        assert!(
            (x - 864.0).abs() < 0.5 && (y - 558.5).abs() < 1.0,
            "the centre maps to the centre: {x}, {y}"
        );
        assert_eq!(m.to_points(0.0, 0.0), Ok((0.0, 0.0)));
        assert_eq!(
            m.to_points(1568.0, 1014.0),
            Ok((1727.0, 1116.0)),
            "far corner stays on the display"
        );
        // A portrait display: its height is the long side.
        assert_eq!(full_side(1080.0, 1920.0), 1568);
        let m = Mapping::for_display(1080.0, 1920.0);
        assert_eq!((m.image_w, m.image_h), (882, 1568));
        // A display smaller than the cap is never upscaled.
        assert_eq!(full_side(1024.0, 768.0), 1024);
    }

    #[test]
    fn zooms_say_how_to_map_back_and_reject_bad_regions() {
        let m = Mapping::from_image(1728.0, 1117.0, 1568, 1014);
        let region = region_points(m, 100.0, 200.0, 300.0, 150.0).unwrap();
        assert!(
            (region.0 - 100.0 * m.scale).abs() < 1e-9 && (region.2 - 300.0 * m.scale).abs() < 1e-9,
            "{region:?}"
        );
        // Captured on a Retina display: twice the points, in pixels.
        let (iw, ih) = (
            (region.2 * 2.0).round() as u32,
            (region.3 * 2.0).round() as u32,
        );
        let info = region_info(region, iw, ih, m, "");
        assert!(info.contains("x=100 y=200 width=300 height=150"), "{info}");
        assert!(
            info.contains(&format!(
                "(100 + u*{}, 200 + v*{})",
                fmt_num(300.0 / iw as f64),
                fmt_num(150.0 / ih as f64)
            )),
            "{info}"
        );
        assert!(
            region_points(m, 10.0, 10.0, 0.0, 5.0)
                .unwrap_err()
                .contains("positive")
        );
        assert!(
            region_points(m, 1500.0, 10.0, 400.0, 5.0)
                .unwrap_err()
                .contains("outside")
        );
        let full = full_info(1568, 1014, 1728.0, 1117.0, Some((3456, 2234)), m, "");
        assert!(
            full.contains("1568x1014 px") && full.contains("3456x2234 physical pixels"),
            "{full}"
        );
        assert!(full.contains(&format!(
            "1 screenshot px = {} {SCREEN_UNITS}",
            fmt_num(m.scale)
        )));
    }

    #[test]
    fn a_1080p_pc_screen_maps_screenshot_pixels_to_screen_pixels() {
        // Windows reports the primary display in physical pixels (trek-mcp is per-monitor DPI
        // aware): a 1920x1080 screen at any scaling is shot at 1568x882.
        let fake = Recording {
            display: Display {
                width: 1920.0,
                height: 1080.0,
                physical: None,
            },
            ..Recording::new()
        };
        let mut c = Computer {
            last: None,
            ..on(&fake)
        };
        let shot = c.call("screenshot", &json!({})).unwrap();
        assert_eq!(
            fake.events(),
            vec![Event::Capture {
                region: None,
                max_side: 1568
            }]
        );
        assert_eq!(
            shot[0],
            json!({"type": "image", "data": "UE5H", "mimeType": "image/png"})
        );
        let info = shot[1]["text"].as_str().unwrap();
        assert!(
            info.starts_with("Screenshot of the main display: 1568x882 px."),
            "{info}"
        );
        // The screenshot's centre is the screen's; its far corner stays on it.
        c.call("click", &json!({"x": 784, "y": 441})).unwrap();
        c.call("move_mouse", &json!({"x": 1568, "y": 882})).unwrap();
        let events = fake.events();
        let Event::Click { x, y, .. } = events[1] else {
            panic!("{events:?}")
        };
        assert!(
            (x - 960.0).abs() <= 1.0 && (y - 540.0).abs() <= 1.0,
            "{x}, {y}"
        );
        let Event::Move(x, y) = events[2] else {
            panic!("{events:?}")
        };
        assert!(
            (x - 1919.0).abs() <= 1.0 && (y - 1079.0).abs() <= 1.0,
            "{x}, {y}"
        );
    }

    #[test]
    fn tools_answer_in_the_same_shapes_everywhere() {
        let fake = Recording {
            windows: Ok(vec![WindowInfo {
                owner: "Notepad".into(),
                title: "notes.txt".into(),
                pid: 42,
                id: 7,
                x: 100.0,
                y: 50.0,
                w: 800.0,
                h: 600.0,
            }]),
            ..Recording::new()
        };
        let mut c = on(&fake);
        let points = SCREEN_UNITS;
        assert_eq!(
            Value::Array(
                c.call(
                    "click",
                    &json!({"x": 10, "y": 20, "button": "right", "count": 2})
                )
                .unwrap()
            ),
            json!([{"type": "text", "text": format!("Double-clicked right at (10, 20) (screen {points} 10, 20).")}])
        );
        assert_eq!(
            Value::Array(
                c.call(
                    "drag",
                    &json!({"from": {"x": 1000, "y": 10}, "to": {"x": 1100, "y": 20}})
                )
                .unwrap()
            ),
            json!([{"type": "text", "text": "Dragged from (1000, 10) to (1100, 20)."}])
        );
        assert_eq!(
            Value::Array(
                c.call("scroll", &json!({"x": 1000, "y": 10, "dy": -3}))
                    .unwrap()
            ),
            json!([{"type": "text", "text": "Scrolled dx=0 dy=-3 lines at (1000, 10)."}])
        );
        assert_eq!(
            Value::Array(c.call("type_text", &json!({"text": "héllo\n"})).unwrap()),
            json!([{"type": "text", "text": "Typed 6 characters."}])
        );
        assert_eq!(
            Value::Array(c.call("key", &json!({"combo": "ctrl+shift+t"})).unwrap()),
            json!([{"type": "text", "text": "Pressed ctrl+shift+t."}])
        );
        assert_eq!(
            Value::Array(c.call("open_app", &json!({"name": " Notepad "})).unwrap()),
            json!([{"type": "text", "text": "Opened Notepad. Take a screenshot to see it (it may take a moment to appear)."}])
        );
        assert_eq!(
            fake.events(),
            vec![
                Event::Click {
                    x: 10.0,
                    y: 20.0,
                    button: Button::Right,
                    count: 2
                },
                Event::Drag {
                    from: (1000.0, 10.0),
                    to: (1100.0, 20.0)
                },
                Event::Scroll {
                    x: 1000.0,
                    y: 10.0,
                    dx: 0,
                    dy: -3
                },
                Event::Type("héllo\n".into()),
                Event::Key(keys::parse("ctrl+shift+t").unwrap()),
                Event::OpenApp("Notepad".into()),
            ]
        );
        // The window list: a header, then one JSON object per window.
        let listed = c.call("list_windows", &json!({})).unwrap();
        let body = listed[0]["text"].as_str().unwrap();
        let mut lines = body.lines();
        assert!(
            lines
                .next()
                .unwrap()
                .starts_with("1 on-screen windows, front to back.")
        );
        let w: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
        assert_eq!(
            w,
            json!({
                "app": "Notepad", "title": "notes.txt", "pid": 42, "window_id": 7,
                "bounds_points": {"x": 100.0, "y": 50.0, "width": 800.0, "height": 600.0},
                "bounds_screenshot": {"x": 100.0, "y": 50.0, "width": 800.0, "height": 600.0},
            })
        );
        // A zoom: the region in screen units, at most 1568 on its long side.
        let zoom = c
            .call(
                "screenshot",
                &json!({"region": {"x": 100, "y": 200, "width": 300, "height": 150}}),
            )
            .unwrap();
        assert_eq!(zoom[0]["type"], "image");
        assert!(
            zoom[1]["text"]
                .as_str()
                .unwrap()
                .starts_with("Zoomed view of screenshot region x=100 y=200 width=300 height=150")
        );
        assert_eq!(
            fake.events().last(),
            Some(&Event::Capture {
                region: Some((100.0, 200.0, 300.0, 150.0)),
                max_side: 1568
            })
        );
    }

    /// Safari's window, half covered by the user's own; Trek's beside it.
    fn behind_the_users() -> Recording {
        Recording {
            windows: Ok(vec![
                window("Notes", 0.0, 0.0, 700.0, 900.0),
                WindowInfo {
                    owner: "Safari".into(),
                    title: "Docs".into(),
                    pid: 42,
                    id: 7,
                    x: 400.0,
                    y: 100.0,
                    w: 800.0,
                    h: 600.0,
                },
                WindowInfo {
                    owner: "Trek".into(),
                    title: "Trek".into(),
                    pid: 9,
                    id: 3,
                    x: 0.0,
                    y: 0.0,
                    w: 1512.0,
                    h: 982.0,
                },
            ]),
            ..Recording::new()
        }
    }

    #[test]
    fn in_the_background_it_works_in_one_window_in_its_own_coordinates() {
        let fake = behind_the_users();
        let mut c = behind(&fake);
        // Nothing picked: actions are refused, a screenshot is of the whole screen and says how to pick.
        assert_eq!(
            c.call("click", &json!({"x": 10, "y": 10})),
            Err(NO_WINDOW.to_string())
        );
        assert_eq!(
            c.call("type_text", &json!({"text": "hi"})),
            Err(NO_WINDOW.to_string())
        );
        let whole = c.call("screenshot", &json!({})).unwrap();
        assert!(
            whole.last().unwrap()["text"]
                .as_str()
                .unwrap()
                .contains("window_id")
        );
        assert_eq!(
            fake.events(),
            vec![Event::Capture {
                region: None,
                max_side: 1512
            }]
        );
        // Picked: the window alone, at its own size (twice that in pixels, fitted to it).
        let shot = c.call("screenshot", &json!({"window_id": 7})).unwrap();
        let info = shot[1]["text"].as_str().unwrap();
        assert!(
            info.contains("Safari's window “Docs” (window_id 7)") && info.contains("800x600 px"),
            "{info}"
        );
        assert_eq!(
            fake.events()[1],
            Event::CaptureWindow {
                id: 7,
                region: None,
                max_side: 800
            }
        );
        // Clicks, keys and scrolls go to it, in its own points, however it's covered.
        c.call("click", &json!({"x": 100, "y": 50, "count": 2}))
            .unwrap();
        c.call("scroll", &json!({"x": 400, "y": 300, "dy": 3}))
            .unwrap();
        c.call(
            "drag",
            &json!({"from": {"x": 10, "y": 10}, "to": {"x": 20, "y": 30}}),
        )
        .unwrap();
        c.call("move_mouse", &json!({"x": 5, "y": 6})).unwrap();
        c.call("type_text", &json!({"text": "héllo"})).unwrap();
        c.call("key", &json!({"combo": "cmd+l"})).unwrap();
        let to_safari = |input| Event::Behind { window: 7, input };
        assert_eq!(
            fake.events()[2..],
            [
                to_safari(Input::Click {
                    x: 100.0,
                    y: 50.0,
                    button: Button::Left,
                    count: 2
                }),
                to_safari(Input::Scroll {
                    x: 400.0,
                    y: 300.0,
                    dx: 0,
                    dy: 3
                }),
                to_safari(Input::Drag {
                    from: (10.0, 10.0),
                    to: (20.0, 30.0)
                }),
                to_safari(Input::Move(5.0, 6.0)),
                to_safari(Input::Type("héllo".into())),
                to_safari(Input::Key(keys::parse("cmd+l").unwrap())),
            ]
        );
        // Points past the window's screenshot are refused; a zoom is cut from the window.
        assert!(
            c.call("click", &json!({"x": 900, "y": 10}))
                .unwrap_err()
                .contains("outside the screenshot (800x600)")
        );
        let zoom = c
            .call(
                "screenshot",
                &json!({"region": {"x": 0, "y": 0, "width": 200, "height": 100}}),
            )
            .unwrap();
        assert!(
            zoom[1]["text"]
                .as_str()
                .unwrap()
                .contains(&format!("window {SCREEN_UNITS}")),
            "{}",
            zoom[1]
        );
        assert_eq!(
            fake.events().last(),
            Some(&Event::CaptureWindow {
                id: 7,
                region: Some((0.0, 0.0, 200.0, 100.0)),
                max_side: 1568
            })
        );
        // The list says which window it works in.
        let listed = c.call("list_windows", &json!({})).unwrap();
        let body = listed[0]["text"].as_str().unwrap();
        assert!(
            body.lines().nth(2).unwrap().contains("\"working_in\":true")
                && !body.lines().nth(1).unwrap().contains("working_in"),
            "{body}"
        );
        assert_eq!(c.instructions(), BACKGROUND_INSTRUCTIONS);
        assert!(
            c.tools()[0].input_schema["properties"]
                .get("window_id")
                .is_some()
        );
        assert!(
            on(&fake).tools()[0].input_schema["properties"]
                .get("window_id")
                .is_none(),
            "in front, there's no window to pick"
        );
    }

    #[test]
    fn in_front_trek_itself_is_never_opened() {
        let fake = Recording::new();
        let mut c = on(&fake);
        for name in [
            "Trek",
            "trek",
            "/Applications/Trek.app",
            "/Applications/Trek.app/",
            "/Applications/TREK.APP",
            "trek.exe",
            r"C:\Tools\trek.exe",
        ] {
            assert_eq!(
                c.call("open_app", &json!({"name": name})),
                Err(OWN_OPEN.to_string()),
                "{name}"
            );
        }
        assert!(
            fake.events()
                .iter()
                .all(|e| !matches!(e, Event::OpenApp(_))),
            "the desktop was never asked: {:?}",
            fake.events()
        );
        // Another app's name that only starts like Trek's still opens.
        c.call("open_app", &json!({"name": "Trekking Maps"}))
            .unwrap();
        assert!(matches!(
            fake.events().last(),
            Some(Event::OpenApp(n)) if n == "Trekking Maps"
        ));
    }

    #[test]
    fn in_the_background_trek_stays_off_limits_and_a_closed_window_is_let_go() {
        let fake = behind_the_users();
        let mut c = behind(&fake);
        assert_eq!(
            c.call("screenshot", &json!({"window_id": 3})),
            Err(OWN_WINDOW_BEHIND.to_string())
        );
        assert_eq!(
            c.call("open_app", &json!({"name": "Trek"})),
            Err(OWN_WINDOW_BEHIND.to_string())
        );
        assert!(
            c.call("screenshot", &json!({"window_id": 99}))
                .unwrap_err()
                .contains("No window 99")
        );
        // A pick needs a screenshot before anything is pointed at.
        c.call("screenshot", &json!({"window_id": 7})).unwrap();
        let mut gone = behind_the_users();
        gone.windows = Ok(vec![]);
        c.desktop = Box::new(gone.clone());
        let err = c.call("click", &json!({"x": 1, "y": 1})).unwrap_err();
        assert!(err.contains("Safari's window “Docs” has closed"), "{err}");
        assert_eq!(
            c.call("key", &json!({"combo": "return"})),
            Err(NO_WINDOW.to_string()),
            "and it's forgotten"
        );
        assert!(
            gone.events()
                .iter()
                .all(|e| !matches!(e, Event::Behind { .. }))
        );
        // Resized since its screenshot: the coordinates are stale.
        let mut c = behind(&fake);
        c.call("screenshot", &json!({"window_id": 7})).unwrap();
        let mut bigger = behind_the_users();
        if let Ok(ws) = &mut bigger.windows {
            ws[1].w = 1000.0;
        }
        c.desktop = Box::new(bigger);
        assert_eq!(
            c.call("click", &json!({"x": 1, "y": 1})),
            Err(RESIZED.to_string())
        );
    }

    #[test]
    fn open_app_in_the_background_works_in_the_window_that_appears() {
        let fake = Recording {
            installed: vec![copy(
                "/System/Applications/TextEdit.app",
                "com.apple.TextEdit",
            )],
            ..behind_the_users()
        };
        fake.opens.borrow_mut().push(textedit_window(50, 11));
        let mut c = behind(&fake);
        let opened = reply(c.call("open_app", &json!({"name": "TextEdit"})));
        assert!(
            opened.contains("window “Untitled” (window_id 11)"),
            "{opened}"
        );
        assert_eq!(
            fake.events(),
            vec![Event::Launch("/System/Applications/TextEdit.app".into())]
        );
        c.call("type_text", &json!({"text": "x"})).unwrap();
        assert_eq!(
            fake.events().last(),
            Some(&Event::Behind {
                window: 11,
                input: Input::Type("x".into())
            })
        );
        // Launched behind, it shows a window only when asked: it's asked, once.
        let fake = Recording {
            installed: vec![copy(
                "/System/Applications/TextEdit.app",
                "com.apple.TextEdit",
            )],
            shy: true,
            ..behind_the_users()
        };
        fake.opens.borrow_mut().push(textedit_window(50, 11));
        let mut c = behind(&fake);
        assert!(reply(c.call("open_app", &json!({"name": "TextEdit"}))).contains("(window_id 11)"));
        assert_eq!(
            fake.events(),
            vec![
                Event::Launch("/System/Applications/TextEdit.app".into()),
                Event::Reopen(50)
            ]
        );
        // An app with no window, that shows none when asked: keys go to it, pointing doesn't.
        let fake = behind_the_users();
        fake.running
            .borrow_mut()
            .push(running("Mail", "com.apple.mail", 77));
        let mut c = behind(&fake);
        assert!(
            reply(c.call("open_app", &json!({"name": "Mail"})))
                .contains("no new window has appeared")
        );
        assert_eq!(fake.events(), vec![Event::Reopen(77)]);
        c.call("key", &json!({"combo": "cmd+n"})).unwrap();
        assert_eq!(
            fake.events().last(),
            Some(&Event::Behind {
                window: 0,
                input: Input::Key(keys::parse("cmd+n").unwrap())
            })
        );
        assert!(
            c.call("click", &json!({"x": 1, "y": 1}))
                .unwrap_err()
                .contains("no window yet")
        );
        // Nothing to find at all.
        let mut c = behind(&behind_the_users());
        assert!(
            c.call("open_app", &json!({"name": "Nope"}))
                .unwrap_err()
                .contains("is running or installed")
        );
        assert!(
            is_app("Google Chrome", "chrome")
                && is_app("Safari", "safari.app")
                && !is_app("Safari", "")
                && !is_app("Notes", "no")
        );
    }

    fn reply(r: ToolResult) -> String {
        match r {
            Ok(parts) => parts
                .iter()
                .filter_map(|p| p["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            Err(e) => panic!("refused: {e}"),
        }
    }

    fn copy(path: &str, id: &str) -> AppBundle {
        AppBundle {
            path: path.into(),
            bundle_id: Some(id.into()),
        }
    }

    fn running(name: &str, id: &str, pid: i64) -> RunningApp {
        RunningApp {
            name: name.into(),
            bundle_id: Some(id.into()),
            path: Some(format!("/Applications/{name}.app")),
            pid,
        }
    }

    fn textedit_window(pid: i64, id: i64) -> WindowInfo {
        WindowInfo {
            owner: "TextEdit".into(),
            title: "Untitled".into(),
            pid,
            id,
            x: 0.0,
            y: 0.0,
            w: 600.0,
            h: 400.0,
        }
    }

    #[test]
    fn which_app_open_app_works_in() {
        let none = || -> Vec<AppBundle> { panic!("a running app isn't looked for on disk") };
        let textedit = running("TextEdit", "com.apple.TextEdit", 50);
        // Running: that one, by name, bundle id, path or a loose name; nothing on disk is asked.
        for name in [
            "TextEdit",
            "textedit.app",
            "com.apple.TextEdit",
            "/Applications/TextEdit.app",
        ] {
            assert_eq!(
                pick(name, std::slice::from_ref(&textedit), &[], none),
                Pick::Running(textedit.clone()),
                "{name}"
            );
        }
        let chrome = running("Google Chrome", "com.google.Chrome", 60);
        assert_eq!(
            pick("chrome", std::slice::from_ref(&chrome), &[], none),
            Pick::Running(chrome)
        );
        // Two running copies (a debug build beside the real one): the one with a window in front.
        let debug = RunningApp {
            path: Some(
                "/Users/me/Library/Developer/Xcode/DerivedData/T/Build/Touchline 27.app".into(),
            ),
            pid: 71,
            ..running("Touchline 27", "local.touchline", 0)
        };
        let real = running("Touchline 27", "local.touchline", 70);
        let mut w = textedit_window(70, 5);
        w.owner = "Touchline 27".into();
        assert_eq!(
            pick("Touchline 27", &[debug.clone(), real.clone()], &[w], none),
            Pick::Running(real)
        );
        assert_eq!(
            pick("Touchline 27", std::slice::from_ref(&debug), &[], none),
            Pick::Running(debug),
            "a running copy is used, wherever it's from"
        );
        // Not running: the best-placed copy on disk, never a build's.
        let copies = || {
            vec![
                copy(
                    "/Users/me/Library/Developer/Xcode/DerivedData/T/Build/Products/Debug/TextEdit.app",
                    "com.apple.TextEdit",
                ),
                copy("/Users/me/Applications/TextEdit.app", "com.apple.TextEdit"),
                copy("/System/Applications/TextEdit.app", "com.apple.TextEdit"),
            ]
        };
        assert_eq!(
            pick("TextEdit", &[], &[], copies),
            Pick::Launch(copy(
                "/System/Applications/TextEdit.app",
                "com.apple.TextEdit"
            ))
        );
        assert_eq!(pick("TextEdit", &[], &[], Vec::new), Pick::Missing);
        // Trek is never the app.
        let trek = running("Trek", "dev.trek.Trek", 9);
        assert_eq!(pick("Trek", &[trek], &[], Vec::new), Pick::Missing);
        assert!(
            rank("/Applications/Safari.app") < rank("/System/Applications/Notes.app")
                && rank("/System/Applications/Notes.app") < rank("/Users/me/Applications/X.app")
                && rank("/Users/me/Applications/X.app") < rank("/Users/me/Code/X.app")
                && rank("/Users/me/Code/X.app") < rank("/Users/me/Code/.build/X.app")
        );
    }

    #[test]
    fn a_running_app_is_never_launched_again() {
        // Running with a window: that window, and no launch, reopen or keys.
        let fake = behind_the_users();
        fake.running
            .borrow_mut()
            .push(running("Safari", "com.apple.Safari", 42));
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "Safari"})));
        assert!(
            said.contains("Safari was already running (pid 42, /Applications/Safari.app), so nothing was launched")
                && said.contains("window “Docs” (window_id 7)"),
            "{said}"
        );
        assert_eq!(fake.events(), vec![]);
        c.call("screenshot", &json!({})).unwrap();
        c.call("click", &json!({"x": 10, "y": 10})).unwrap();
        // Running with no window: it's asked for one (a reopen, not a launch).
        let fake = behind_the_users();
        fake.running
            .borrow_mut()
            .push(running("TextEdit", "com.apple.TextEdit", 50));
        fake.opens.borrow_mut().push(textedit_window(50, 11));
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "TextEdit"})));
        assert!(
            said.contains("nothing was launched: asked it for a window")
                && said.contains("(window_id 11)"),
            "{said}"
        );
        assert_eq!(fake.events(), vec![Event::Reopen(50)]);
    }

    #[test]
    fn an_app_that_comes_forward_is_put_back_behind() {
        let fake = Recording {
            installed: vec![copy(
                "/System/Applications/TextEdit.app",
                "com.apple.TextEdit",
            )],
            jumps_forward: true,
            ..behind_the_users()
        };
        fake.opens.borrow_mut().push(textedit_window(50, 11));
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "TextEdit"})));
        // Notes (window 1) was in front: it's brought back.
        assert_eq!(
            fake.events(),
            vec![
                Event::Launch("/System/Applications/TextEdit.app".into()),
                Event::BringForward(1)
            ]
        );
        assert!(
            said.contains("TextEdit brought its window forward; it was put back behind the user's Notes window."),
            "{said}"
        );
        // One that won't go back: said so, not passed off as behind.
        let fake = Recording {
            installed: vec![copy(
                "/System/Applications/TextEdit.app",
                "com.apple.TextEdit",
            )],
            jumps_forward: true,
            stubborn: true,
            ..behind_the_users()
        };
        fake.opens.borrow_mut().push(textedit_window(50, 11));
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "TextEdit"})));
        assert!(
            said.contains("Note: TextEdit's window came to the front when it opened and stays there, in front of the user's Notes window rather than behind it."),
            "{said}"
        );
        assert_eq!(
            fake.events()
                .iter()
                .filter(|e| matches!(e, Event::BringForward(1)))
                .count(),
            3
        );
    }

    /// TextEdit on disk, to be launched behind Notes; its window (11, pid 50) is what appears.
    fn launching_textedit(fake: Recording) -> Recording {
        let fake = Recording {
            installed: vec![copy(
                "/System/Applications/TextEdit.app",
                "com.apple.TextEdit",
            )],
            ..fake
        };
        fake.opens.borrow_mut().push(textedit_window(50, 11));
        fake
    }

    fn put_backs(fake: &Recording) -> usize {
        fake.events()
            .iter()
            .filter(|e| matches!(e, Event::BringForward(1)))
            .count()
    }

    #[test]
    fn an_app_that_comes_forward_again_is_put_back_each_time() {
        // As Chrome does while it starts: in front when its window appears, and twice more, each
        // a few looks after it was put back.
        let fake = launching_textedit(Recording {
            jumps_forward: true,
            regrab_after: 3,
            ..behind_the_users()
        });
        *fake.regrabs.borrow_mut() = 2;
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "TextEdit"})));
        assert_eq!(put_backs(&fake), 3, "{said}");
        assert!(
            said.contains("TextEdit brought its window forward 3 times; each time it was put back behind the user's Notes window. It was in front for ")
                && !said.contains("stays there"),
            "{said}"
        );
        assert_eq!(c.desktop.windows().unwrap()[0].owner, "Notes");
        // One more window of a running app that does the same.
        let fake = Recording {
            jumps_forward: true,
            regrab_after: 5,
            ..using_textedit(600)
        };
        fake.opens.borrow_mut().push(WindowInfo {
            owner: "Safari".into(),
            id: 70,
            ..textedit_window(42, 70)
        });
        *fake.regrabs.borrow_mut() = 1;
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "Safari", "new_window": true})));
        assert!(
            said.contains("Safari brought its window forward 2 times; each time it was put back behind the user's TextEdit window."),
            "{said}"
        );
        assert_eq!(
            fake.events()
                .iter()
                .filter(|e| matches!(e, Event::BringForward(11)))
                .count(),
            2
        );
    }

    #[test]
    fn an_app_that_takes_the_active_status_gives_it_back() {
        // Its window comes forward and its app becomes the active one, as Chrome's does: the
        // user's window goes back in front and their app is the active one again.
        let fake = launching_textedit(Recording {
            jumps_forward: true,
            takes_active: true,
            ..behind_the_users()
        });
        *fake.active.borrow_mut() = Some(1);
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "TextEdit"})));
        assert_eq!(put_backs(&fake), 1);
        assert_eq!(*fake.active.borrow(), Some(1), "Notes is active again");
        assert_eq!(c.desktop.windows().unwrap()[0].owner, "Notes");
        assert!(
            said.contains("TextEdit brought its window forward; it was put back behind the user's Notes window."),
            "{said}"
        );
        // It takes the active status with its window left behind (the menu bar and the keys
        // are its app's, though nothing covers the user's window): given back too.
        let fake = launching_textedit(Recording {
            takes_active: true,
            ..behind_the_users()
        });
        *fake.active.borrow_mut() = Some(1);
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "TextEdit"})));
        assert_eq!(put_backs(&fake), 1);
        assert_eq!(*fake.active.borrow(), Some(1));
        assert!(
            said.contains("TextEdit made itself the active app; the user's Notes window was made active again. It was the active app for "),
            "{said}"
        );
        // The user's window isn't among the windows on screen (it's full screen, on a Space the
        // system left when the app took the front): the active app alone tells, and theirs is
        // made active again.
        let keynote = WindowInfo {
            owner: "Keynote".into(),
            ..textedit_window(77, 90)
        };
        let fake = launching_textedit(Recording {
            takes_active: true,
            key_window: Some(Ok(Some(keynote))),
            ..behind_the_users()
        });
        *fake.active.borrow_mut() = Some(77);
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "TextEdit"})));
        assert_eq!(
            fake.events().last(),
            Some(&Event::BringForward(90)),
            "{said}"
        );
        assert_eq!(*fake.active.borrow(), Some(77));
        // An app that was the active one already (it has no window; the user's away) takes
        // nothing by staying so when it's asked for one.
        let fake = Recording {
            takes_active: true,
            idle: Some(Duration::from_secs(600)),
            ..behind_the_users()
        };
        fake.running
            .borrow_mut()
            .push(running("TextEdit", "com.apple.TextEdit", 50));
        fake.opens.borrow_mut().push(textedit_window(50, 11));
        *fake.active.borrow_mut() = Some(50);
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "TextEdit"})));
        assert_eq!(fake.events(), vec![Event::Reopen(50)], "{said}");
        // A window that won't go back while the keyboard does: said as it is. (The keyboard is
        // given back once; after that the window is only asked to go behind.)
        let fake = launching_textedit(Recording {
            jumps_forward: true,
            takes_active: true,
            stubborn: true,
            ..behind_the_users()
        });
        *fake.active.borrow_mut() = Some(1);
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "TextEdit"})));
        assert_eq!(
            fake.events()[1..],
            [Event::BringForward(1), Event::Raise(1), Event::Raise(1)]
        );
        assert_eq!(*fake.active.borrow(), Some(1));
        assert!(
            said.contains("Note: TextEdit's window came to the front when it opened and stays there, in front of the user's Notes window rather than behind it (TextEdit isn't the active app, so the keyboard is still the user's). Tell the user it's in their way."),
            "{said}"
        );
        // Its window comes forward while a third app has the keyboard (an alert, a launcher's
        // panel): the user's window is raised over it and that's all. The third app stays the
        // active one.
        let fake = launching_textedit(Recording {
            jumps_forward: true,
            ..behind_the_users()
        });
        *fake.active.borrow_mut() = Some(99);
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "TextEdit"})));
        assert_eq!(
            fake.events(),
            vec![
                Event::Launch("/System/Applications/TextEdit.app".into()),
                Event::Raise(1)
            ]
        );
        assert_eq!(*fake.active.borrow(), Some(99));
        assert!(
            said.contains("TextEdit brought its window forward; it was put back behind the user's Notes window."),
            "{said}"
        );
    }

    #[test]
    fn a_window_that_lands_after_its_app_turned_active_is_put_back_at_once() {
        // Its app turns active, and its window gets on top two looks later, while the first
        // put-back hasn't shown yet (a slow window server): the user's window is asked back
        // again there and then, not once the first asking has been waited out.
        let fake = launching_textedit(Recording {
            jumps_forward: true,
            takes_active: true,
            lands_after: Some(2),
            slow: SHOWS_LOOKS - 1,
            ..behind_the_users()
        });
        *fake.active.borrow_mut() = Some(1);
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "TextEdit"})));
        assert_eq!(put_backs(&fake), 2, "{said}");
        assert!(
            said.contains("TextEdit brought its window forward; it was put back behind the user's Notes window."),
            "{said}"
        );
        assert_eq!(*fake.active.borrow(), Some(1));
        assert_eq!(c.desktop.windows().unwrap()[0].owner, "Notes");
        // The window lands when the user's app has the keyboard again and the first put-back
        // has shown: a second coming-forward, answered by raising their window and no more.
        let fake = launching_textedit(Recording {
            jumps_forward: true,
            takes_active: true,
            lands_after: Some(3),
            ..behind_the_users()
        });
        *fake.active.borrow_mut() = Some(1);
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "TextEdit"})));
        assert_eq!(
            fake.events()[1..],
            [Event::BringForward(1), Event::Raise(1)],
            "{said}"
        );
        assert!(
            said.contains("2 times; each time it was put back"),
            "{said}"
        );
        assert_eq!(*fake.active.borrow(), Some(1));
        assert_eq!(c.desktop.windows().unwrap()[0].owner, "Notes");
    }

    #[test]
    fn a_slow_window_server_isnt_taken_for_a_window_that_stays() {
        // The order changes only a few looks after the user's window is put back: it's asked
        // for once, and waited for, not asked three times in a millisecond and given up on.
        let fake = launching_textedit(Recording {
            jumps_forward: true,
            slow: SHOWS_LOOKS - 2,
            ..behind_the_users()
        });
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "TextEdit"})));
        assert_eq!(put_backs(&fake), 1, "{said}");
        assert!(
            said.contains("it was put back behind the user's Notes window")
                && !said.contains("stays there"),
            "{said}"
        );
        assert_eq!(c.desktop.windows().unwrap()[0].owner, "Notes");
        // Slower than it's waited for: asked again, and still not given up on.
        let fake = launching_textedit(Recording {
            jumps_forward: true,
            slow: SHOWS_LOOKS + 3,
            ..behind_the_users()
        });
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "TextEdit"})));
        assert_eq!(put_backs(&fake), 2, "{said}");
        assert!(
            said.contains("TextEdit brought its window forward; it was put back")
                && !said.contains("stays there"),
            "{said}"
        );
    }

    #[test]
    fn a_window_the_user_clicks_forward_themselves_is_theirs() {
        // Safari's new window opens behind, beside the user's Notes window; a moment later it's
        // in front, and the user has just clicked with the pointer on it: left there.
        let beside = || WindowInfo {
            owner: "Safari".into(),
            x: 800.0,
            y: 100.0,
            ..textedit_window(42, 70)
        };
        let clicked = |at: (f64, f64)| {
            let fake = Recording {
                jumps_forward: true,
                comes_after: Some(2),
                last_click: Some((Duration::ZERO, at)),
                ..behind_the_users()
            };
            fake.running
                .borrow_mut()
                .push(running("Safari", "com.apple.Safari", 42));
            fake.opens.borrow_mut().push(beside());
            fake
        };
        // (Its right edge, which neither Notes nor Safari's other window reaches.)
        let fake = clicked((1300.0, 200.0));
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "Safari", "new_window": true})));
        assert!(
            said.contains(
                "The user clicked Safari's window forward themselves, so it was left in front"
            ),
            "{said}"
        );
        assert_eq!(put_backs(&fake), 0);
        assert_eq!(c.desktop.windows().unwrap()[0].id, 70);
        // The same click in their own Notes window, as the new window comes forward by
        // itself: that's not their doing, and their window goes back in front.
        let fake = clicked((300.0, 300.0));
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "Safari", "new_window": true})));
        assert!(
            said.contains(
                "Safari brought its window forward; it was put back behind the user's Notes window."
            ),
            "{said}"
        );
        assert_eq!(put_backs(&fake), 1);
        // A window that's in front the moment it appears can't have been clicked: nothing of
        // Safari's lay under the pointer before.
        let fake = Recording {
            comes_after: None,
            ..clicked((1300.0, 200.0))
        };
        let mut c = behind(&fake);
        reply(c.call("open_app", &json!({"name": "Safari", "new_window": true})));
        assert_eq!(put_backs(&fake), 1);
        // A click on the window Safari had already brings its app forward just as well.
        let fake = Recording {
            comes_after: None,
            ..clicked((900.0, 600.0))
        };
        let mut c = behind(&fake);
        reply(c.call("open_app", &json!({"name": "Safari", "new_window": true})));
        assert_eq!(put_backs(&fake), 0);
        // A press the system counted when the agent's own click went out may be that click:
        // it isn't taken for the user's. One from before or after is.
        let fake = clicked((900.0, 200.0));
        let mut c = behind(&fake);
        let notes = c.desktop.windows().unwrap().remove(0);
        let watch = c.watch(Some(notes), 42, "Safari", false).unwrap();
        assert_eq!(
            c.users_doing(&watch, Duration::ZERO),
            Some(By::Window),
            "on Safari's window, behind Notes"
        );
        c.clicked = Some(std::time::Instant::now());
        assert_eq!(c.users_doing(&watch, Duration::ZERO), None);
        c.clicked = Some(std::time::Instant::now() - Duration::from_secs(5));
        assert_eq!(c.users_doing(&watch, Duration::ZERO), Some(By::Window));
    }

    /// Safari, running, asked for one more window: it opens behind the user's Notes window
    /// and five looks later it's in front, its app the active one. `keys`: what the keyboard
    /// says at each asking (Command down, Tab or ` down), the first as the watch begins.
    fn safari_comes_forward(keys: &[(bool, bool)], fake: Recording) -> (Recording, String) {
        let fake = Recording {
            jumps_forward: true,
            takes_active: true,
            comes_after: Some(4),
            ..fake
        };
        *fake.active.borrow_mut() = Some(1);
        fake.running
            .borrow_mut()
            .push(running("Safari", "com.apple.Safari", 42));
        fake.opens.borrow_mut().push(WindowInfo {
            owner: "Safari".into(),
            ..textedit_window(42, 70)
        });
        fake.keys.borrow_mut().extend(keys.iter().copied());
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "Safari", "new_window": true})));
        (fake, said)
    }

    #[test]
    fn the_users_own_switch_to_the_app_is_never_undone() {
        const UP: (bool, bool) = (false, false);
        const COMMAND: (bool, bool) = (true, false);
        const COMMAND_TAB: (bool, bool) = (true, true);
        // Command-Tab: Command goes down, Tab is tapped, Command is let go, and Safari is in
        // front at the next look. It's left there, and it's the active app.
        let (fake, said) = safari_comes_forward(
            &[UP, COMMAND, COMMAND_TAB, COMMAND, COMMAND, UP, UP],
            behind_the_users(),
        );
        assert!(
            said.contains("The user switched to Safari themselves, with Command-Tab, so it was left in front: it's theirs to use now."),
            "{said}"
        );
        assert_eq!(put_backs(&fake), 0);
        assert_eq!(*fake.active.borrow(), Some(42));
        // The switcher was up before the watch began (Command already held, its Tab pressed
        // unseen): theirs just the same.
        let (fake, said) = safari_comes_forward(
            &[COMMAND, COMMAND, COMMAND, COMMAND, COMMAND, UP, UP],
            behind_the_users(),
        );
        assert!(said.contains("with Command-Tab"), "{said}");
        assert_eq!(put_backs(&fake), 0);
        // A Command shortcut in their own app (Command held, no Tab) as Safari takes the front
        // is no switch: Safari is put back, and Notes has the keyboard again.
        let (fake, said) = safari_comes_forward(
            &[UP, UP, COMMAND, COMMAND, COMMAND, COMMAND, COMMAND, UP],
            behind_the_users(),
        );
        assert!(
            said.contains(
                "Safari brought its window forward; it was put back behind the user's Notes window."
            ),
            "{said}"
        );
        assert_eq!(put_backs(&fake), 1);
        assert_eq!(*fake.active.borrow(), Some(1));
        // A click in the Dock (on Safari's icon): theirs. The pointer isn't on a window of
        // Safari's, and the Dock says it's on it.
        let on_the_dock = |on_dock| Recording {
            on_dock,
            last_click: Some((Duration::ZERO, (800.0, 950.0))),
            ..behind_the_users()
        };
        let (fake, said) = safari_comes_forward(&[], on_the_dock(true));
        assert!(
            said.contains("The user clicked in the Dock and brought Safari forward themselves, so it was left in front: it's theirs to use now."),
            "{said}"
        );
        assert_eq!(put_backs(&fake), 0);
        assert_eq!(*fake.active.borrow(), Some(42));
        // The same click anywhere else that isn't Safari's (in Trek's window, here) as Safari
        // takes the front: put back.
        let (fake, said) = safari_comes_forward(&[], on_the_dock(false));
        assert!(said.contains("it was put back behind"), "{said}");
        assert_eq!(put_backs(&fake), 1);
        // Typing in their own app (a key 80 ms ago, no Command, no click) as Safari takes
        // the front: put back, and Notes has the keyboard again.
        let (fake, said) = safari_comes_forward(
            &[UP],
            Recording {
                idle: Some(Duration::from_millis(80)),
                last_click: Some((Duration::from_secs(40), (300.0, 300.0))),
                ..behind_the_users()
            },
        );
        assert!(
            said.contains(
                "Safari brought its window forward; it was put back behind the user's Notes window."
            ),
            "{said}"
        );
        assert_eq!(put_backs(&fake), 1);
        assert_eq!(*fake.active.borrow(), Some(1));
    }

    #[test]
    fn short_times_as_a_reply_says_them() {
        assert_eq!(about(Duration::from_millis(3)), "under 10 ms");
        assert_eq!(about(Duration::from_millis(44)), "about 40 ms");
        assert_eq!(about(Duration::from_millis(236)), "about 240 ms");
    }

    /// TextEdit in front, being typed in; Safari behind it.
    fn using_textedit(idle_secs: u64) -> Recording {
        let mut fake = behind_the_users();
        let mut windows = fake.windows.clone().unwrap();
        windows.insert(0, textedit_window(50, 11));
        fake.windows = Ok(windows);
        fake.idle = Some(Duration::from_secs(idle_secs));
        fake.running.borrow_mut().extend([
            running("TextEdit", "com.apple.TextEdit", 50),
            running("Safari", "com.apple.Safari", 42),
        ]);
        fake
    }

    #[test]
    fn the_app_the_user_is_using_is_left_to_them() {
        // In front and typed in 5 s ago: refused, and Trek is told it's waiting.
        let fake = using_textedit(5);
        let mut c = behind(&fake);
        assert_eq!(
            c.call("open_app", &json!({"name": "TextEdit"})),
            Err(format!(
                "{} TextEdit was already running (pid 50, /Applications/TextEdit.app).",
                in_use("TextEdit")
            ))
        );
        assert_eq!(fake.events(), vec![]);
        assert!(c.target.is_none());
        // Another app is fine meanwhile.
        assert!(reply(c.call("open_app", &json!({"name": "Safari"}))).contains("window_id 7"));
        // Picked by its window_id: looking is fine, acting waits.
        let said = reply(c.call("screenshot", &json!({"window_id": 11})));
        assert!(
            said.contains("TextEdit is the app the user is using right now"),
            "{said}"
        );
        assert_eq!(
            c.call("click", &json!({"x": 5, "y": 5})),
            Err(in_use("TextEdit"))
        );
        assert_eq!(
            c.call("type_text", &json!({"text": "hi"})),
            Err(in_use("TextEdit"))
        );
        assert!(
            !fake
                .events()
                .iter()
                .any(|e| matches!(e, Event::Behind { .. })),
            "nothing reached the user's app"
        );
        // Away for ten minutes, the screen locked, or the screen asleep: it's fine.
        for fake in [
            using_textedit(600),
            Recording {
                locked: true,
                ..using_textedit(1)
            },
            Recording {
                dark: true,
                ..using_textedit(1)
            },
        ] {
            let mut c = behind(&fake);
            let said = reply(c.call("open_app", &json!({"name": "TextEdit"})));
            assert!(
                said.contains("Working in its window “Untitled” (window_id 11)"),
                "{said}"
            );
            c.call("type_text", &json!({"text": "hi"})).unwrap();
        }
        // Nor in a window of its own: no cmd+n reaches the app they're typing in (the new window
        // would take their keys).
        let fake = Recording {
            jumps_forward: true,
            ..using_textedit(5)
        };
        fake.opens.borrow_mut().push(textedit_window(50, 12));
        let mut c = behind(&fake);
        assert_eq!(
            c.call("open_app", &json!({"name": "TextEdit", "new_window": true})),
            Err(format!(
                "{} TextEdit was already running (pid 50, /Applications/TextEdit.app).",
                in_use("TextEdit")
            ))
        );
        assert_eq!(fake.events(), vec![]);
        // Once they're away it gets one: cmd+n to the app alone (no new process), and the
        // window in front put back over the new one.
        let fake = Recording {
            jumps_forward: true,
            ..using_textedit(600)
        };
        fake.opens.borrow_mut().push(textedit_window(50, 12));
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "TextEdit", "new_window": true})));
        assert!(
            said.contains("nothing was launched: pressed cmd+n in it for one more window")
                && said.contains("(window_id 12)")
                && said.contains("it was put back behind the user's TextEdit window"),
            "{said}"
        );
        assert_eq!(
            fake.events(),
            vec![
                Event::Behind {
                    window: 0,
                    input: Input::Key(keys::parse("cmd+n").unwrap())
                },
                Event::BringForward(11)
            ]
        );
    }

    #[test]
    fn a_window_a_click_brings_forward_is_put_back_behind_the_users() {
        // A click in Safari behind raises a window of it over the user's Notes.
        let mut popup = textedit_window(42, 70);
        popup.owner = "Safari".into();
        let fake = Recording {
            raises: true,
            jumps_forward: true,
            idle: Some(Duration::from_secs(300)),
            ..behind_the_users()
        };
        fake.opens.borrow_mut().push(popup.clone());
        let mut c = behind(&fake);
        c.call("screenshot", &json!({"window_id": 7})).unwrap();
        let said = reply(c.call("click", &json!({"x": 10, "y": 10})));
        assert!(
            said.contains(
                "Safari brought its window forward; it was put back behind the user's Notes window."
            ),
            "{said}"
        );
        assert_eq!(fake.events().last(), Some(&Event::BringForward(1)));
        assert_eq!(c.desktop.windows().unwrap()[0].owner, "Notes");
        // While the user types in their own app, too (a key 80 ms ago): their typing is no wish
        // for Safari, whose window goes back and whose app gives the keyboard back.
        let fake = Recording {
            raises: true,
            jumps_forward: true,
            takes_active: true,
            idle: Some(Duration::from_millis(80)),
            ..behind_the_users()
        };
        *fake.active.borrow_mut() = Some(1);
        fake.opens.borrow_mut().push(popup.clone());
        let mut c = behind(&fake);
        c.call("screenshot", &json!({"window_id": 7})).unwrap();
        let said = reply(c.call("click", &json!({"x": 10, "y": 10})));
        assert!(
            said.contains(
                "Safari brought its window forward; it was put back behind the user's Notes window."
            ),
            "{said}"
        );
        assert_eq!(
            *fake.active.borrow(),
            Some(1),
            "Notes has the keyboard again"
        );
        assert_eq!(c.desktop.windows().unwrap()[0].owner, "Notes");
        // The user's own doing is theirs: a window in front after their input since the agent's
        // last click (10 s ago) is left there.
        let fake = Recording {
            jumps_forward: true,
            idle: Some(Duration::from_secs(1)),
            ..behind_the_users()
        };
        fake.opens.borrow_mut().push(popup);
        *fake.opened.borrow_mut() = true;
        let mut c = behind(&fake);
        c.posted = Some((
            std::time::Instant::now() - Duration::from_secs(10),
            Some(Duration::from_secs(300)),
        ));
        let notes = c.desktop.windows().unwrap().into_iter().nth(1).unwrap();
        assert_eq!(notes.id, 1, "Notes was in front");
        c.front = Some((notes.clone(), 42));
        assert_eq!(c.put_back_in_front(), "");
        assert!(c.front.is_none(), "and it's theirs from then on");
        assert!(
            !fake
                .events()
                .iter()
                .any(|e| matches!(e, Event::BringForward(_)))
        );
        // Had they done nothing since, it would have gone back.
        let mut away = fake.clone();
        away.idle = Some(Duration::from_secs(400));
        c.desktop = Box::new(away.clone());
        c.front = Some((notes.clone(), 42));
        assert!(c.put_back_in_front().contains("put back"));
        assert_eq!(fake.events(), vec![Event::BringForward(1)]);
        // Only the agent's app is ever put back: another app's window that comes forward (the
        // user's app reordering its own, a notice) is left where it is, the user idle or not.
        let mut theirs = textedit_window(1, 80);
        theirs.owner = "Notes".into();
        let fake = Recording {
            jumps_forward: true,
            idle: Some(Duration::from_secs(400)),
            ..behind_the_users()
        };
        fake.opens.borrow_mut().push(theirs);
        *fake.opened.borrow_mut() = true;
        c.desktop = Box::new(fake.clone());
        // (The agent in Safari, or in Notes itself, where there's no one else's window to keep.)
        for agents in [42, 1] {
            c.front = Some((notes.clone(), agents));
            assert_eq!(c.put_back_in_front(), "");
        }
        assert_eq!(fake.events(), vec![]);
    }

    #[test]
    fn the_agents_own_input_isnt_taken_for_the_users() {
        // The user is away, TextEdit in front; macOS counts the agent's keys as input.
        let fake = Recording {
            posts_count: true,
            ..using_textedit(600)
        };
        let mut c = behind(&fake);
        reply(c.call("open_app", &json!({"name": "TextEdit"})));
        for _ in 0..3 {
            c.call("type_text", &json!({"text": "hi"})).unwrap();
        }
        assert!(c.user_idle().unwrap() >= Duration::from_secs(600));
        assert!(c.user_away(), "its own typing doesn't bring the user back");
        // Input that came after the agent's is the user's.
        let mut c = behind(&using_textedit(300));
        c.posted = Some((
            std::time::Instant::now() - Duration::from_secs(10),
            Some(Duration::from_secs(300)),
        ));
        assert_eq!(
            c.user_idle(),
            Some(Duration::from_secs(300)),
            "nothing since: as the system says"
        );
        let mut fake = using_textedit(2);
        fake.idle = Some(Duration::from_secs(2));
        let mut c = behind(&fake);
        c.posted = Some((
            std::time::Instant::now() - Duration::from_secs(10),
            Some(Duration::from_secs(300)),
        ));
        assert_eq!(c.user_idle(), Some(Duration::from_secs(2)));
    }

    #[test]
    fn what_the_agent_is_told_when_the_user_is_using_the_app() {
        assert_eq!(
            in_use("Touchline 27"),
            "Touchline 27 is the app the user is using right now (it's in front and they're at the Mac, if only reading); ask them whether to work in it (they switch to another app, then you go on), or wait and try again. Nothing was done."
        );
        // No way round it is offered: a second window of the same app is still theirs.
        assert!(!in_use("Safari").contains("new_window"));
        // The rule as the agent is told it: reading counts, and away is the screen or 5 minutes.
        assert!(BACKGROUND_INSTRUCTIONS.contains(
            "the app in front is theirs while they're at the Mac, if only reading, and acting there is refused until they switch."
        ));
        assert!(BACKGROUND_INSTRUCTIONS.contains("(screen locked or asleep, or 5 minutes idle)"));
        assert_eq!(AWAY_AFTER, Duration::from_secs(5 * 60));
        assert!(!BACKGROUND_INSTRUCTIONS.contains("30 seconds"));
        assert_eq!(
            waiting("Touchline 27"),
            "Waiting: you're using Touchline 27"
        );
        assert!(BACKGROUND_INSTRUCTIONS.contains("Work only in apps the user isn't using"));
    }

    #[test]
    fn reading_the_app_in_front_counts_as_using_it() {
        // TextEdit in front, the user reading it: no key, click or movement for a while. Half a
        // minute, four minutes, just under five: still theirs.
        for idle in [31, 240, 299] {
            let fake = using_textedit(idle);
            let mut c = behind(&fake);
            c.call("screenshot", &json!({"window_id": 11})).unwrap();
            assert_eq!(
                c.call("type_text", &json!({"text": "hi"})),
                Err(in_use("TextEdit")),
                "idle {idle} s"
            );
            assert!(
                !fake
                    .events()
                    .iter()
                    .any(|e| matches!(e, Event::Behind { .. })),
                "idle {idle} s: nothing reached their app"
            );
        }
        // Five minutes without input: they're away.
        let mut c = behind(&using_textedit(300));
        c.call("screenshot", &json!({"window_id": 11})).unwrap();
        c.call("type_text", &json!({"text": "hi"})).unwrap();
        // The screen saver, or the display asleep, says so at once.
        let fake = Recording {
            dark: true,
            ..using_textedit(2)
        };
        let mut c = behind(&fake);
        c.call("screenshot", &json!({"window_id": 11})).unwrap();
        c.call("click", &json!({"x": 5, "y": 5})).unwrap();
        // A platform that can't say how long they've been idle leaves the front app theirs.
        let mut fake = using_textedit(0);
        fake.idle = None;
        let mut c = behind(&fake);
        assert_eq!(
            c.call("open_app", &json!({"name": "TextEdit"})),
            Err(format!(
                "{} TextEdit was already running (pid 50, /Applications/TextEdit.app).",
                in_use("TextEdit")
            ))
        );
        // Another app, behind, is fine while they read.
        let mut c = behind(&using_textedit(240));
        c.call("screenshot", &json!({"window_id": 7})).unwrap();
        c.call("click", &json!({"x": 5, "y": 5})).unwrap();
        // The screenshot of their app says why acting there waits.
        let mut c = behind(&using_textedit(240));
        let said = reply(c.call("screenshot", &json!({"window_id": 11})));
        assert!(
            said.contains("(it's in front and they're at the Mac)")
                && said.contains("until they switch to another app or step away"),
            "{said}"
        );
    }

    /// Safari's window 7, on another Space now (a full-screen one with `full_screen`); the user's
    /// Notes and Trek on the one showing.
    fn on_another_space(full_screen: bool) -> Recording {
        let mut fake = behind_the_users();
        let mut windows = fake.windows.clone().unwrap();
        let safari = windows.remove(1);
        fake.windows = Ok(windows);
        fake.elsewhere = vec![(
            7,
            Whereabouts::OtherSpace {
                window: safari,
                full_screen,
            },
        )];
        fake
    }

    #[test]
    fn a_window_on_another_space_is_still_the_one_worked_in() {
        let fake = on_another_space(false);
        let mut c = behind(&fake);
        // It can be picked, and it's seen and worked in where it is.
        let said = reply(c.call("screenshot", &json!({"window_id": 7})));
        assert!(
            said.contains("Safari's window “Docs” (window_id 7)")
                && said.contains("The window is on another Space, out of the user's sight: this is how it was last drawn there.")
                && said.contains("so a screenshot can lag behind what you did"),
            "{said}"
        );
        assert!(!said.contains("closed"), "{said}");
        let clicked = reply(c.call("click", &json!({"x": 100, "y": 50})));
        assert!(
            clicked.ends_with(" Safari's window is on another Space, out of the user's sight."),
            "{clicked}"
        );
        let typed = reply(c.call("type_text", &json!({"text": "hi"})));
        assert!(typed.contains("on another Space"), "{typed}");
        assert_eq!(
            fake.events()[1..],
            [
                Event::Behind {
                    window: 7,
                    input: Input::Click {
                        x: 100.0,
                        y: 50.0,
                        button: Button::Left,
                        count: 1
                    }
                },
                Event::Behind {
                    window: 7,
                    input: Input::Type("hi".into())
                },
            ]
        );
        // It isn't in the on-screen list, and the list says where it is.
        let listed = reply(c.call("list_windows", &json!({})));
        assert!(
            listed.contains("The window you work in, Safari's window_id 7, is on another Space, so it isn't listed; it's still yours."),
            "{listed}"
        );
        // A full-screen Space says so.
        let mut c = behind(&on_another_space(true));
        let said = reply(c.call("screenshot", &json!({"window_id": 7})));
        assert!(
            said.contains(
                "The window is full screen, on a Space of its own, out of the user's sight"
            ),
            "{said}"
        );
        // It was on screen when picked, then the user moved it to another Space: still the one.
        let mut c = behind(&behind_the_users());
        c.call("screenshot", &json!({"window_id": 7})).unwrap();
        let moved = on_another_space(true);
        c.desktop = Box::new(moved.clone());
        let scrolled = reply(c.call("scroll", &json!({"x": 10, "y": 10, "dy": 2})));
        assert!(
            scrolled.contains("Safari's window is full screen, on a Space of its own"),
            "{scrolled}"
        );
        assert!(matches!(
            moved.events()[..],
            [Event::Behind { window: 7, .. }]
        ));
        // Back on the Space showing: nothing more is said.
        c.desktop = Box::new(behind_the_users());
        let clicked = reply(c.call("click", &json!({"x": 10, "y": 10})));
        assert!(clicked.ends_with("in the background."), "{clicked}");
    }

    #[test]
    fn a_window_on_another_space_that_cant_be_seen_says_so() {
        let fake = Recording {
            blind_off_space: true,
            ..on_another_space(true)
        };
        let mut c = behind(&fake);
        let err = c.call("screenshot", &json!({"window_id": 7})).unwrap_err();
        assert!(
            err.starts_with("Safari's window “Docs” is full screen, on a Space of its own and can't be seen from here")
                && err.contains("Ask the user to bring it to the desktop they're on (or out of full screen), or work in another window"),
            "{err}"
        );
        assert!(!err.contains("closed"), "{err}");
        // It's still the window: what's true is said again, not "pick a window".
        let err = c.call("screenshot", &json!({})).unwrap_err();
        assert!(err.contains("can't be seen from here"), "{err}");
        assert_eq!(c.target.as_ref().map(|t| t.window.id), Some(7));
        assert!(
            !fake
                .events()
                .iter()
                .any(|e| matches!(e, Event::Behind { .. }))
        );
    }

    #[test]
    fn a_window_just_opened_gets_a_moment_to_come_on_screen() {
        // TextEdit's new window, listed but not on screen for its first few lookups.
        let fake = behind_the_users();
        fake.opening.borrow_mut().push((textedit_window(50, 11), 3));
        let mut c = behind(&fake);
        let said = reply(c.call("screenshot", &json!({"window_id": 11})));
        assert!(
            said.contains("TextEdit's window “Untitled” (window_id 11)"),
            "{said}"
        );
        assert!(!said.contains("another Space"), "{said}");
        c.call("type_text", &json!({"text": "x"})).unwrap();
        // One that never shows within the grace is let go, said as it is.
        let fake = behind_the_users();
        fake.opening
            .borrow_mut()
            .push((textedit_window(50, 11), u32::MAX));
        let mut c = behind(&fake);
        let started = std::time::Instant::now();
        let err = c.call("screenshot", &json!({"window_id": 11})).unwrap_err();
        assert!(started.elapsed() >= OPENING, "it was given the grace");
        assert_eq!(
            err,
            "TextEdit's window “Untitled” isn't on screen any more: TextEdit closed it or put it away. Call list_windows and screenshot another window_id, or open_app."
        );
    }

    #[test]
    fn a_minimised_hidden_or_closed_window_is_let_go_and_said_as_it_is() {
        let safari = behind_the_users().windows.unwrap().remove(1);
        let cases = [
            (
                Whereabouts::Minimised(safari.clone()),
                "Safari's window “Docs” is minimised. Restoring it would put it in front of the user's windows, so ask them to restore it, or work in another window: call list_windows and screenshot another window_id, or open_app.",
            ),
            (
                Whereabouts::Hidden(safari.clone()),
                "Safari's window “Docs” is hidden, with the rest of Safari. Showing it would put Safari in front of the user's windows, so ask them to show it, or work in another window: call list_windows and screenshot another window_id, or open_app.",
            ),
            (
                Whereabouts::Closed,
                "Safari's window “Docs” has closed. Call list_windows and screenshot another window_id, or open_app.",
            ),
        ];
        for (place, said) in cases {
            let mut c = behind(&behind_the_users());
            c.call("screenshot", &json!({"window_id": 7})).unwrap();
            let mut gone = behind_the_users();
            let mut windows = gone.windows.clone().unwrap();
            windows.remove(1);
            gone.windows = Ok(windows);
            gone.elsewhere = vec![(7, place.clone())];
            c.desktop = Box::new(gone.clone());
            assert_eq!(c.call("click", &json!({"x": 1, "y": 1})), Err(said.into()));
            assert!(c.target.is_none(), "{place:?}: forgotten");
            assert_eq!(gone.events(), vec![]);
            // Picked by its id, the same is said.
            if place != Whereabouts::Closed {
                assert_eq!(
                    c.call("screenshot", &json!({"window_id": 7})),
                    Err(said.into())
                );
            }
        }
        let mut c = behind(&behind_the_users());
        // One never seen: the windows there are instead.
        let err = c.call("screenshot", &json!({"window_id": 99})).unwrap_err();
        assert!(
            err.starts_with("No window 99 is open. Windows on screen: "),
            "{err}"
        );
        assert!(
            err.contains("Safari's window “Docs” (window_id 7)"),
            "{err}"
        );
    }

    #[test]
    fn an_action_before_any_screenshot_takes_the_pixels_a_screenshot_would_have() {
        let fake = behind_the_users();
        let mut c = behind(&fake);
        // Picked by the window_id on the click itself, with no screenshot of it: x/y are pixels
        // of the 800x600 screenshot it gets (its elements' frames are in those too).
        let said = reply(c.call("click", &json!({"window_id": 7, "x": 100, "y": 50})));
        assert!(
            said.contains("There was no screenshot of Safari's window yet")
                && said.contains("800x600"),
            "{said}"
        );
        assert_eq!(
            fake.events(),
            vec![Event::Behind {
                window: 7,
                input: Input::Click {
                    x: 100.0,
                    y: 50.0,
                    button: Button::Left,
                    count: 1
                }
            }]
        );
        // It's said once: the next action uses the same pixels, quietly.
        let said = reply(c.call("scroll", &json!({"x": 10, "y": 10, "dy": 2})));
        assert!(!said.contains("no screenshot"), "{said}");
        // A zoom before any screenshot of a window is of those pixels too.
        let mut c = behind(&behind_the_users());
        let zoomed = c.call(
            "screenshot",
            &json!({"window_id": 7, "region": {"x": 0, "y": 0, "width": 100, "height": 50}}),
        );
        assert!(zoomed.is_ok(), "{zoomed:?}");
    }

    /// `behind_the_users`, with Safari's window `w`×`h` points.
    fn safari_sized(w: f64, h: f64) -> Recording {
        let fake = behind_the_users();
        let mut windows = fake.windows.clone().unwrap();
        windows[1].w = w;
        windows[1].h = h;
        Recording {
            windows: Ok(windows),
            ..fake
        }
    }

    #[test]
    fn a_window_that_changed_size_has_its_points_scaled_where_thats_safe() {
        let click_at = |x: f64, y: f64| Event::Behind {
            window: 7,
            input: Input::Click {
                x,
                y,
                button: Button::Left,
                count: 1,
            },
        };
        let shot_then = |w: f64, h: f64| {
            let mut c = behind(&behind_the_users());
            c.call("screenshot", &json!({"window_id": 7})).unwrap();
            let now = safari_sized(w, h);
            c.desktop = Box::new(now.clone());
            let said = c.call("click", &json!({"x": 100, "y": 50}));
            (said, now.events())
        };
        // A few points either way: everything is where it was.
        let (said, events) = shot_then(802.0, 597.0);
        assert!(reply(said).contains("x/y were kept"));
        assert_eq!(events, vec![click_at(100.0, 50.0)]);
        // Twice the size, the same shape (an app that scales what it draws): scaled with it.
        let (said, events) = shot_then(1600.0, 1200.0);
        let said = reply(said);
        assert!(
            said.contains("from 800x600 to 1600x1200 points") && said.contains("scaled"),
            "{said}"
        );
        assert_eq!(events, vec![click_at(200.0, 100.0)]);
        // Another shape: where things went can't be known, so nothing is sent.
        let (said, events) = shot_then(1000.0, 600.0);
        assert_eq!(said, Err(RESIZED.to_string()));
        assert_eq!(events, vec![]);
    }

    #[test]
    fn a_window_its_app_opened_again_under_a_new_id_is_worked_in_still() {
        // Safari closes “Docs” and opens it again as window 70, the same size.
        let reopened = || {
            let fake = behind_the_users();
            let mut windows = fake.windows.clone().unwrap();
            windows[1].id = 70;
            Recording {
                windows: Ok(windows),
                ..fake
            }
        };
        let mut c = behind(&behind_the_users());
        c.call("screenshot", &json!({"window_id": 7})).unwrap();
        let again = reopened();
        c.desktop = Box::new(again.clone());
        let said = reply(c.call("click", &json!({"x": 100, "y": 50})));
        assert!(
            said.contains(
                "Window 7 had closed; Safari's window “Docs” that took its place is window_id 70"
            ),
            "{said}"
        );
        // Its screenshot still holds: it's the same size.
        assert!(!said.contains("no screenshot"), "{said}");
        assert_eq!(c.target.as_ref().map(|t| t.window.id), Some(70));
        assert!(matches!(
            again.events()[..],
            [Event::Behind { window: 70, .. }]
        ));
        // Asked for by its old id, after list_windows saw it: the same.
        let mut c = behind(&behind_the_users());
        c.call("list_windows", &json!({})).unwrap();
        c.desktop = Box::new(reopened());
        let said = reply(c.call("screenshot", &json!({"window_id": 7})));
        assert!(said.contains("window_id 70"), "{said}");
        // Two such windows: which is meant can't be told, so the app's windows are offered.
        let mut c = behind(&behind_the_users());
        c.call("list_windows", &json!({})).unwrap();
        let fake = behind_the_users();
        let mut windows = fake.windows.clone().unwrap();
        let mut second = windows[1].clone();
        windows[1].id = 70;
        second.id = 71;
        windows.push(second);
        c.desktop = Box::new(Recording {
            windows: Ok(windows),
            ..fake
        });
        let err = c.call("screenshot", &json!({"window_id": 7})).unwrap_err();
        assert_eq!(
            err,
            "No window 7 is open. It was Safari's; Safari's windows now: Safari's window “Docs” (window_id 70), Safari's window “Docs” (window_id 71)."
        );
    }

    #[test]
    fn zoom_is_a_screenshot_of_a_region_however_the_region_is_given() {
        for args in [
            json!({"region": {"x": 10, "y": 20, "width": 100, "height": 50}}),
            json!({"region": [10, 20, 110, 70]}),
            json!({"x": 10, "y": 20, "width": 100, "height": 50}),
        ] {
            let fake = Recording::new();
            let mut c = on(&fake);
            let zoomed = c.call("zoom", &args).unwrap();
            assert_eq!(zoomed[0]["type"], "image", "{args}");
            assert_eq!(
                fake.events(),
                vec![Event::Capture {
                    region: Some((10.0, 20.0, 100.0, 50.0)),
                    max_side: MAX_IMAGE_SIDE
                }],
                "{args}"
            );
        }
        // No region: the screenshot itself.
        let fake = Recording::new();
        on(&fake).call("zoom", &json!({})).unwrap();
        assert!(matches!(
            fake.events()[..],
            [Event::Capture { region: None, .. }]
        ));
        // In the background, of the window worked in (or the one named).
        let fake = behind_the_users();
        let mut c = behind(&fake);
        c.call("zoom", &json!({"window_id": 7, "region": [0, 0, 400, 300]}))
            .unwrap();
        assert!(matches!(
            fake.events()[..],
            [Event::CaptureWindow {
                id: 7,
                region: Some(_),
                ..
            }]
        ));
        assert!(
            on(&Recording::new())
                .call("zoom", &json!({"region": [1, 2, 3]}))
                .unwrap_err()
                .contains("[x0, y0, x1, y1]")
        );
    }

    #[test]
    fn what_the_picture_in_picture_window_is_told() {
        let w = WindowInfo {
            owner: "Safari".into(),
            title: "Docs".into(),
            pid: 42,
            id: 7,
            x: 400.0,
            y: 100.0,
            w: 800.0,
            h: 600.0,
        };
        let a = activity(
            "drag",
            "Dragging".into(),
            &w,
            Some((20.0, 30.0)),
            Some((1.0, 2.0)),
        );
        assert_eq!(
            a["window"],
            json!({"id": 7, "pid": 42, "app": "Safari", "title": "Docs", "x": 400.0, "y": 100.0, "width": 800.0, "height": 600.0})
        );
        assert_eq!(
            (a["point"].clone(), a["from"].clone()),
            (json!({"x": 20.0, "y": 30.0}), json!({"x": 1.0, "y": 2.0}))
        );
        assert_eq!(
            activity("key", "Pressing return".into(), &w, None, None)["point"],
            Value::Null
        );
        assert_eq!(typing("hi\nthere"), "Typing “hi there”");
        assert_eq!(
            typing(&"a".repeat(40)),
            format!("Typing “{}…”", "a".repeat(32))
        );
    }

    #[test]
    fn each_step_in_the_background_is_told_to_trek() {
        let (path, trek) = a_trek(false, 2);
        let fake = behind_the_users();
        let mut c = behind(&fake);
        c.report = Some(Reporter::start(client(&path)));
        c.call("screenshot", &json!({"window_id": 7})).unwrap();
        // Let the first go before the next, so neither is folded into the other.
        std::thread::sleep(Duration::from_millis(300));
        c.call("click", &json!({"x": 100, "y": 50})).unwrap();
        let told = trek.join().unwrap();
        assert!(told.iter().all(|(m, _)| m == trek_ipc::COMPUTER_ACTIVITY));
        assert_eq!(told[0].1["action"], "screenshot");
        let click = &told[1].1;
        assert_eq!(
            (&click["action"], &click["detail"], &click["point"]),
            (
                &json!("click"),
                &json!("Clicking"),
                &json!({"x": 100.0, "y": 50.0})
            )
        );
        assert_eq!(click["window"]["app"], "Safari");
        let _ = std::fs::remove_file(path);
    }

    /// Stop on the background window: the next call does nothing, and says why.
    #[test]
    fn a_computer_the_user_took_back_isnt_used() {
        let (path, trek) = a_trek(true, 1);
        let fake = behind_the_users();
        let mut c = behind(&fake);
        c.user = trek_ipc::UserWrote::new(Some(client(&path)));
        let said = c.call("screenshot", &json!({"window_id": 7})).unwrap_err();
        assert!(said.starts_with(trek_ipc::COMPUTER_TAKEN_BACK), "{said}");
        assert_eq!(trek.join().unwrap()[0].0, trek_ipc::COMPUTER_STOPPED);
        let _ = std::fs::remove_file(path);
    }

    fn client(path: &std::path::Path) -> trek_ipc::Client {
        trek_ipc::Client {
            socket: path.to_path_buf(),
            token: "t".into(),
            session: "s".into(),
        }
    }

    /// A listener like Trek's, for one connection and `calls` calls, which it gives back: the
    /// hello, then an answer to each, the computer being taken back or not.
    #[allow(clippy::type_complexity)]
    fn a_trek(
        stopped: bool,
        calls: usize,
    ) -> (
        std::path::PathBuf,
        std::thread::JoinHandle<Vec<(String, Value)>>,
    ) {
        use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _};
        #[cfg(unix)]
        let path = std::env::temp_dir().join(format!(
            "trek-mcp-behind-{}-{stopped}.sock",
            std::process::id()
        ));
        #[cfg(windows)]
        let path = trek_ipc::pipe_name(1 + usize::from(stopped)).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let mut listener = {
            let _enter = rt.enter();
            trek_ipc::server::Listener::bind(&path).unwrap()
        };
        let trek = std::thread::spawn(move || {
            rt.block_on(async {
                let (rd, mut w) = tokio::io::split(listener.accept().await.unwrap());
                let mut r = tokio::io::BufReader::new(rd);
                let mut line = String::new();
                r.read_line(&mut line).await.unwrap();
                assert!(line.contains("\"hello\""), "{line}");
                w.write_all(trek_ipc::encode(&json!({"ok": true})).as_bytes())
                    .await
                    .unwrap();
                let mut told = vec![];
                while told.len() < calls {
                    line.clear();
                    if r.read_line(&mut line).await.unwrap() == 0 {
                        break;
                    }
                    let req: Value = serde_json::from_str(&line).unwrap();
                    let answer = trek_ipc::reply(&req["id"], Ok(json!({"stopped": stopped})));
                    w.write_all(trek_ipc::encode(&answer).as_bytes())
                        .await
                        .unwrap();
                    let method = req["method"].as_str().unwrap().to_string();
                    told.push((method, req["params"].clone()));
                }
                told
            })
        });
        (path, trek)
    }

    /// A control as a platform reads it: something to press, known by `identity`.
    fn control(role: &str, name: &str, identity: u64, (x, y, w, h): (f64, f64, f64, f64)) -> Node {
        Node {
            role: role.into(),
            name: name.into(),
            identity: Some(identity),
            acts: true,
            actions: vec![Action::Press],
            frame: Some(Frame { x, y, w, h }),
            ..Node::default()
        }
    }

    /// What a window 800x600 points reads as (a form), and its app's menu bar.
    fn form() -> Vec<Node> {
        let mut name = control("text field", "Name", 1, (20.0, 40.0, 200.0, 22.0));
        name.actions = vec![Action::Confirm];
        name.value = Some("Ada".into());
        let mut agree = control("checkbox", "Agree", 2, (20.0, 80.0, 100.0, 18.0));
        agree.checked = Some(Checked::No);
        let save = control("button", "Save", 3, (700.0, 560.0, 80.0, 24.0));
        let mut publish = control("button", "Publish", 4, (600.0, 560.0, 80.0, 24.0));
        publish.disabled = true;
        let mut password = control("text field", "Password", 5, (20.0, 120.0, 200.0, 22.0));
        password.secure = true;
        password.actions = vec![];
        let far = control("button", "Far down", 6, (20.0, 900.0, 80.0, 24.0));
        let status = Node {
            role: "text".into(),
            name: "Saved 2 minutes ago".into(),
            frame: Some(Frame {
                x: 20.0,
                y: 570.0,
                w: 200.0,
                h: 16.0,
            }),
            ..Node::default()
        };
        let window = Node {
            role: "window".into(),
            name: "Docs".into(),
            frame: Some(Frame {
                x: 0.0,
                y: 0.0,
                w: 800.0,
                h: 600.0,
            }),
            children: vec![name, agree, save, publish, password, far, status],
            ..Node::default()
        };
        let mut item = control("menu item", "Save…", 10, (0.0, 0.0, 1.0, 1.0));
        item.frame = None;
        let menu = Node {
            role: "menu".into(),
            name: "File".into(),
            children: vec![item],
            ..Node::default()
        };
        let bar = Node {
            role: "menu bar".into(),
            children: vec![menu],
            ..Node::default()
        };
        vec![window, bar]
    }

    /// Safari's window behind the user's, reading as the form, picked and read once.
    fn reading_the_form() -> (Recording, Computer, String) {
        let fake = behind_the_users().with_elements(form());
        let mut c = behind(&fake);
        let read = reply(c.call("elements", &json!({"window_id": 7})));
        (fake, c, read)
    }

    /// What the desktop was asked to do to an element or post to a window.
    fn acted(fake: &Recording) -> Vec<Event> {
        fake.events()
            .into_iter()
            .filter(|e| {
                matches!(
                    e,
                    Event::Behind { .. }
                        | Event::Perform { .. }
                        | Event::Focus { .. }
                        | Event::Click { .. }
                        | Event::Type(_)
                )
            })
            .collect()
    }

    #[test]
    fn elements_read_the_window_worked_in_as_an_outline() {
        let fake = behind_the_users().with_elements(form());
        let mut c = behind(&fake);
        // No window picked: there's nothing to read.
        assert_eq!(c.call("elements", &json!({})), Err(NO_WINDOW.to_string()));
        // Picked by its id, as a screenshot picks it: no screenshot is needed first.
        let read = reply(c.call("elements", &json!({"window_id": 7})));
        assert_eq!(
            read,
            "Elements of Safari's window “Docs” (window_id 7). frame=x,y,width,height in pixels of its screenshot (800x600).

- window \"Docs\" [frame=0,0,800,600]:
  - text field \"Name\" [ref=e1] [actions=confirm] [frame=20,40,200,22]: Ada
  - checkbox \"Agree\" [ref=e2] [unchecked] [frame=20,80,100,18]
  - button \"Save\" [ref=e3] [frame=700,560,80,24]
  - button \"Publish\" [ref=e4] [disabled] [frame=600,560,80,24]
  - text field \"Password\" [ref=e5] [secure] [frame=20,120,200,22]
  - button \"Far down\" [ref=e6] [offscreen] [frame=20,900,80,24]
  - text \"Saved 2 minutes ago\" [frame=20,570,200,16]"
        );
        // Reading posts nothing and asks no element to do anything.
        assert_eq!(acted(&fake), vec![]);
        // Narrowed, capped, and with the app's menus when asked.
        let read = reply(c.call("elements", &json!({"filter": "SAVE"})));
        assert!(
            read.ends_with(
                "\n\n- button \"Save\" [ref=e3] [frame=700,560,80,24]\n- text \"Saved 2 minutes ago\" [frame=20,570,200,16]"
            ),
            "{read}"
        );
        let read = reply(c.call("elements", &json!({"interactive_only": true, "max": 2})));
        assert!(
            read.contains("[ref=e2]") && !read.contains("[ref=e3]"),
            "{read}"
        );
        assert!(read.contains("… (4 more not shown"), "{read}");
        let read = reply(c.call("elements", &json!({"menu_bar": true, "filter": "menu"})));
        assert!(
            read.ends_with("- menu bar\n- menu \"File\"\n- menu item \"Save…\" [ref=e7]"),
            "{read}"
        );
        assert!(
            reply(c.call("elements", &json!({"filter": "nothing like it"})))
                .ends_with("(No element's role or name contains \"nothing like it\".)")
        );
        // A reading that stopped early says so, and why.
        let mut cut = behind_the_users().with_elements(form());
        cut.cut = Some("its app was slow to answer");
        c.desktop = Box::new(cut);
        assert!(reply(c.call("elements", &json!({}))).ends_with(
            "… (There's more: the reading stopped early because its app was slow to answer.)"
        ));
        // Trek's own windows aren't read.
        assert_eq!(
            c.call("elements", &json!({"window_id": 3})),
            Err(OWN_WINDOW_BEHIND.to_string())
        );
        // A window larger than a screenshot's pixels: frames are in the screenshot's.
        let mut big = behind_the_users().with_elements(form());
        if let Ok(ws) = &mut big.windows {
            (ws[1].w, ws[1].h) = (3136.0, 2000.0);
        }
        let mut c = behind(&big);
        let read = reply(c.call("elements", &json!({"window_id": 7})));
        assert!(
            read.contains("in pixels of its screenshot (1568x1000)"),
            "{read}"
        );
        assert!(
            read.contains("button \"Save\" [ref=e3] [frame=350,280,40,12]"),
            "{read}"
        );
    }

    #[test]
    fn elements_need_accessibility_and_a_platform_that_has_them() {
        let mut blind = behind_the_users().with_elements(form());
        blind.trusted = false;
        let mut c = behind(&blind);
        for (tool, args) in [
            ("elements", json!({"window_id": 7})),
            ("press", json!({"ref": "e1"})),
            ("wait", json!({"text": "Saved"})),
        ] {
            assert_eq!(
                c.call(tool, &args),
                Err(ACCESSIBILITY_ERROR.to_string()),
                "{tool}"
            );
        }
        // Where windows have no elements to read the tools aren't offered, and a ref is refused.
        let none = behind_the_users();
        let mut c = behind(&none);
        let names: Vec<&str> = c.tools().iter().map(|t| t.name).collect();
        assert!(!names.contains(&"elements") && !names.contains(&"press"));
        c.call("screenshot", &json!({"window_id": 7})).unwrap();
        assert_eq!(
            c.call("click", &json!({"ref": "e1"})),
            Err(desktop::NO_ELEMENTS.to_string())
        );
        // Where they have, the tools are there, and click, type_text and wait take a ref or a
        // condition in place of what they needed before.
        let c = behind(&behind_the_users().with_elements(form()));
        let tools = c.tools();
        let tool = |name: &str| tools.iter().find(|t| t.name == name).unwrap();
        // In the background `press` takes a ref or a menu item's path, so neither is required.
        assert!(tool("press").input_schema["properties"]["menu"].is_object());
        assert!(tool("press").input_schema["required"].is_null());
        assert!(tool("elements").input_schema["properties"]["window_id"].is_object());
        let in_front = on(&behind_the_users().with_elements(form()));
        let press = in_front
            .tools()
            .into_iter()
            .find(|t| t.name == "press")
            .unwrap();
        assert_eq!(press.input_schema["required"], json!(["ref"]));
        assert!(press.input_schema["properties"]["menu"].is_null());
        for (name, takes) in [("click", "ref"), ("type_text", "ref"), ("wait", "text")] {
            assert!(
                tool(name).input_schema["properties"][takes].is_object(),
                "{name}"
            );
        }
        assert!(tool("click").input_schema.get("required").is_none());
        assert!(tool("wait").input_schema.get("required").is_none());
        // In front there's no window to pick.
        let c = on(&behind_the_users().with_elements(form()));
        let tools = c.tools();
        let elements = tools.iter().find(|t| t.name == "elements").unwrap();
        assert!(
            elements.input_schema["properties"]
                .get("window_id")
                .is_none()
        );
        // Both modes' instructions point at elements before screenshots, on both platforms.
        for said in [INSTRUCTIONS, BACKGROUND_INSTRUCTIONS] {
            assert!(
                said.contains("elements") && said.contains("refs (e12)"),
                "{said}"
            );
        }
    }

    #[test]
    fn press_asks_the_element_itself_and_sends_no_pointer_or_key() {
        let (fake, mut c, _) = reading_the_form();
        let said = reply(c.call("press", &json!({"ref": "e2"})));
        assert_eq!(
            said,
            "Pressed checkbox \"Agree\" by its own accessibility action: no pointer or key was sent. It's now checked.

Changed in the window's elements (+ as it reads now, - gone; the rest and their refs stay):
+ checkbox \"Agree\" [ref=e2] [checked] [frame=20,80,100,18]
- checkbox \"Agree\" [ref=e2] [unchecked] [frame=20,80,100,18]"
        );
        // The element's own action and nothing else: no input was posted, nothing was focused.
        assert_eq!(
            acted(&fake),
            vec![Event::Perform {
                window: 7,
                identity: 2,
                action: Action::Press
            }]
        );
        // Another of its actions, when it has it.
        let said = reply(c.call("press", &json!({"ref": "[ref=e1]", "action": "confirm"})));
        assert!(
            said.starts_with("Confirmed text field \"Name\" by its own"),
            "{said}"
        );
        assert_eq!(
            acted(&fake).last(),
            Some(&Event::Perform {
                window: 7,
                identity: 1,
                action: Action::Confirm
            })
        );
        // A menu item, read with the menu bar: pressed without a menu opening.
        reply(c.call("elements", &json!({"menu_bar": true})));
        let said = reply(c.call("press", &json!({"ref": "e7"})));
        assert!(said.starts_with("Pressed menu item \"Save…\""), "{said}");
        // What can't be done is said, and nothing is done.
        let before = acted(&fake).len();
        let refused = |c: &mut Computer, args: Value| c.call("press", &args).unwrap_err();
        assert_eq!(
            refused(&mut c, json!({"ref": "e4"})),
            "button \"Publish\" is disabled, so nothing was done."
        );
        assert_eq!(
            refused(&mut c, json!({"ref": "e3", "action": "increment"})),
            "button \"Save\" has no increment action of its own (it has press). Nothing was done: click it instead (click with its ref)."
        );
        assert!(
            refused(&mut c, json!({"ref": "e5"}))
                .contains("has no press action of its own (it has none)")
        );
        assert!(
            refused(&mut c, json!({"ref": "e3", "action": "smash"})).contains("Unknown action")
        );
        assert!(refused(&mut c, json!({"ref": "e99"})).contains("No element with ref \"e99\""));
        assert!(refused(&mut c, json!({})).contains("`ref`"));
        assert_eq!(acted(&fake).len(), before);
    }

    #[test]
    fn a_ref_is_acted_on_only_once_its_element_is_found_again_and_proven_the_same() {
        let again =
            "Nothing was done. Read the elements again (elements) and use the ref it has now.";
        // Renamed, gone, or now one of two: refused, each for what changed, and for every tool
        // that takes a ref.
        let changes: [(&str, &str, fn(&mut Vec<Node>)); 4] = [
            (
                "Where button \"Save\" was there's now button \"Saved\".",
                "",
                |roots| roots[0].children[2].name = "Saved".into(),
            ),
            (
                "button \"Save\" isn't where it was any more: what's there has changed.",
                "",
                |roots| roots[0].children.truncate(2),
            ),
            (
                "Another button \"Save\" is where the one you read was (things have moved).",
                " There are 2 like it now, so which one was meant can't be told.",
                |roots| {
                    roots[0].children[2].identity = Some(33);
                    let twin = control("button", "Save", 34, (500.0, 560.0, 80.0, 24.0));
                    roots[0].children.push(twin);
                },
            ),
            // The only one, but another object: another question's "Save", perhaps.
            (
                "Another button \"Save\" is where the one you read was (things have moved).",
                " The one there now is another, so it may not be the one meant.",
                |roots| roots[0].children[2].identity = Some(33),
            ),
        ];
        for (why, more, change) in changes {
            let (fake, mut c, _) = reading_the_form();
            fake.redraw(change);
            for (tool, args) in [
                ("press", json!({"ref": "e3"})),
                ("click", json!({"ref": "e3"})),
                ("type_text", json!({"ref": "e3", "text": "hi"})),
            ] {
                assert_eq!(
                    c.call(tool, &args),
                    Err(format!("{why} {again}{more}")),
                    "{tool}"
                );
            }
            assert_eq!(acted(&fake), vec![], "{why}");
        }
        // A ref belongs to the window it was read from.
        let (fake, mut c, _) = reading_the_form();
        c.call("screenshot", &json!({"window_id": 1})).unwrap();
        let err = c.call("press", &json!({"ref": "e3"})).unwrap_err();
        assert!(
            err.starts_with("Ref e3 is from another window's elements; Notes's window is the one you work in now."),
            "{err}"
        );
        // …and that window's elements start afresh: no old ref names one of them.
        let read = reply(c.call("elements", &json!({})));
        assert!(
            read.contains("\"Name\" [ref=e7]") && !read.contains("[ref=e1]"),
            "{read}"
        );
        assert_eq!(acted(&fake), vec![]);
    }

    #[test]
    fn a_ref_follows_its_element_where_theres_no_doubt_which_it_is() {
        let changes: [(&str, fn(&mut Vec<Node>), (f64, f64)); 2] = [
            // It moved.
            (
                "moved",
                |roots| roots[0].children[2].frame.as_mut().unwrap().y -= 100.0,
                (740.0, 472.0),
            ),
            // Something that says nothing came before it, so another element is at its place.
            (
                "pushed along",
                |roots| {
                    let busy = control("busy indicator", "", 50, (0.0, 0.0, 80.0, 24.0));
                    roots[0].children.insert(0, busy);
                },
                (740.0, 572.0),
            ),
        ];
        for (what, change, (x, y)) in changes {
            let (fake, mut c, _) = reading_the_form();
            fake.redraw(change);
            reply(c.call("click", &json!({"ref": "e3"})));
            assert_eq!(
                acted(&fake),
                vec![Event::Behind {
                    window: 7,
                    input: Input::Click {
                        x,
                        y,
                        button: Button::Left,
                        count: 1
                    }
                }],
                "{what}"
            );
        }
    }

    /// A list of files, each row with a button of its own.
    fn files(names: &[(&str, &str, u64)]) -> Vec<Node> {
        let rows = names.iter().enumerate().map(|(i, (name, size, id))| {
            let y = 40.0 + 24.0 * i as f64;
            let words = |s: &str| Node {
                role: "text".into(),
                name: s.into(),
                ..Node::default()
            };
            Node {
                children: vec![
                    words(name),
                    words(size),
                    control("button", "Delete", id + 100, (300.0, y, 60.0, 20.0)),
                ],
                ..control("row", "", *id, (0.0, y, 400.0, 24.0))
            }
        });
        vec![Node {
            role: "window".into(),
            name: "Docs".into(),
            children: vec![Node {
                role: "table".into(),
                children: rows.collect(),
                ..Node::default()
            }],
            ..Node::default()
        }]
    }

    #[test]
    fn a_rows_ref_is_good_only_while_the_row_says_what_it_said() {
        let read = |fake: &Recording| {
            let mut c = behind(fake);
            let said = reply(c.call("elements", &json!({"window_id": 7})));
            assert!(said.contains("row [ref=e3]"), "{said}");
            c
        };
        let before = [("notes.txt", "4 KB", 1), ("taxes.pdf", "2 MB", 2)];
        // The list went down by one and shows other files in the same objects, in place.
        let fake = behind_the_users().with_elements(files(&before));
        let mut c = read(&fake);
        fake.redraw(|roots| *roots = files(&[("taxes.pdf", "2 MB", 1), ("will.pdf", "1 MB", 2)]));
        for (tool, r, what, it) in [
            ("press", "e4", "button \"Delete\"", "The row it's in"),
            ("click", "e4", "button \"Delete\"", "The row it's in"),
            ("press", "e3", "row \"taxes.pdf\"", "It"),
        ] {
            assert_eq!(
                c.call(tool, &json!({"ref": r})),
                Err(format!(
                    "{what} may not be the one you read. {it} reads \"will.pdf | 1 MB | Delete\" now. Nothing was done. Read the elements again (elements) and use the ref it has now."
                )),
            );
        }
        assert_eq!(acted(&fake), vec![]);
        // The same file, further down since: it's followed.
        let fake = behind_the_users().with_elements(files(&before));
        let mut c = read(&fake);
        let said = reply(c.call("press", &json!({"ref": "e3"})));
        assert!(said.contains("row \"taxes.pdf\""), "{said}");
        fake.redraw(|roots| {
            *roots = files(&[
                ("new.txt", "1 KB", 9),
                ("notes.txt", "4 KB", 1),
                ("taxes.pdf", "2 MB", 2),
            ]);
        });
        reply(c.call("press", &json!({"ref": "e4"})));
        let pressed: Vec<u64> = acted(&fake)
            .iter()
            .filter_map(|e| match e {
                Event::Perform { identity, .. } => Some(*identity),
                _ => None,
            })
            .collect();
        assert_eq!(pressed, vec![2, 102]);
        // Moved, and another file's now: refused.
        let fake = behind_the_users().with_elements(files(&before));
        let mut c = read(&fake);
        fake.redraw(|roots| {
            *roots = files(&[
                ("new.txt", "1 KB", 9),
                ("notes.txt", "4 KB", 1),
                ("will.pdf", "1 MB", 2),
            ]);
        });
        let err = c.call("press", &json!({"ref": "e4"})).unwrap_err();
        assert!(
            err.contains("Nothing was done.")
                && err.ends_with("The row it's in reads \"will.pdf | 1 MB | Delete\" now."),
            "{err}"
        );
        assert_eq!(acted(&fake), vec![]);
    }

    /// The files `before`, read behind the user's window: e1 and e2 are the first row and its
    /// Delete, e3 and e4 the second's.
    fn reading_files(before: &[(&str, &str, u64)]) -> (Recording, Computer) {
        let fake = behind_the_users().with_elements(files(before));
        let mut c = behind(&fake);
        let said = reply(c.call("elements", &json!({"window_id": 7})));
        assert!(said.contains("button \"Delete\" [ref=e4]"), "{said}");
        (fake, c)
    }

    /// What was asked of an element, by its identity.
    fn pressed(fake: &Recording) -> Vec<u64> {
        acted(fake)
            .iter()
            .filter_map(|e| match e {
                Event::Perform { identity, .. } => Some(*identity),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_ref_never_moves_on_to_what_its_object_shows_next() {
        let before = [("notes.txt", "4 KB", 1), ("taxes.pdf", "2 MB", 2)];
        let steps = [
            ("scroll", json!({"x": 50, "y": 50, "dy": 1})),
            (
                "drag",
                json!({"from": {"x": 50, "y": 50}, "to": {"x": 50, "y": 90}}),
            ),
            ("key", json!({"combo": "down"})),
            ("type_text", json!({"text": "x"})),
            ("click", json!({"x": 50, "y": 50})),
            ("elements", json!({})),
        ];
        for (tool, args) in steps {
            // Sent together with what comes before it: the list shows the next files in the same
            // objects, and that step's reply reads them again.
            let (fake, mut c) = reading_files(&before);
            fake.redraw(|roots| {
                *roots = files(&[("taxes.pdf", "2 MB", 1), ("will.pdf", "1 MB", 2)]);
            });
            let said = reply(c.call(tool, &args));
            for act in ["press", "click"] {
                let err = c.call(act, &json!({"ref": "e4"})).unwrap_err();
                assert!(
                    err.contains("will.pdf | 1 MB | Delete") && err.contains("Nothing was done."),
                    "{tool}, {act}: {err}"
                );
            }
            assert!(pressed(&fake).is_empty(), "{tool}");
            // The reply has the ref that row's button has now.
            let mut lines = said.lines().filter(|l| !l.starts_with("- "));
            let line = lines.rfind(|l| l.contains("Delete")).expect(&said);
            let now = &line[line.find("[ref=").unwrap() + 5..];
            let now = now.split(']').next().unwrap();
            assert_ne!(now, "e4", "{tool}: {said}");
            reply(c.call("press", &json!({"ref": now})));
            assert_eq!(pressed(&fake), vec![102], "{tool}");
        }
        // Rows that say the same are told apart by those around them.
        let drafts = |names: [&'static str; 4]| {
            files(&[
                (names[0], "", 1),
                (names[1], "", 2),
                (names[2], "", 3),
                (names[3], "", 4),
            ])
        };
        let fake = behind_the_users().with_elements(drafts(["a", "Draft", "Draft", "b"]));
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        fake.redraw(|roots| *roots = drafts(["Draft", "Draft", "b", "c"]));
        reply(c.call("scroll", &json!({"x": 50, "y": 50, "dy": 1})));
        let err = c.call("press", &json!({"ref": "e4"})).unwrap_err();
        assert!(err.contains("Nothing was done."), "{err}");
        assert!(pressed(&fake).is_empty());
    }

    #[test]
    fn what_changes_while_an_act_is_got_ready_isnt_acted_on() {
        let before = [("notes.txt", "4 KB", 1), ("taxes.pdf", "2 MB", 2)];
        // The row shows another file once its button had been found, and before it's pressed.
        for tool in ["press", "click"] {
            let (fake, mut c) = reading_files(&before);
            *fake.meanwhile.borrow_mut() =
                Some(|roots| *roots = files(&[("a", "", 1), ("will.pdf", "1 MB", 2)]));
            let err = c.call(tool, &json!({"ref": "e4"})).unwrap_err();
            assert!(err.contains("will.pdf | 1 MB | Delete"), "{tool}: {err}");
            assert_eq!(err.matches("Nothing was done.").count(), 1, "{tool}: {err}");
            assert_eq!(acted(&fake), vec![], "{tool}");
        }
        // The same with the real pointer.
        let fake = the_form_in_front().with_elements(files(&before));
        let mut c = on(&fake);
        reply(c.call("elements", &json!({})));
        *fake.meanwhile.borrow_mut() =
            Some(|roots| *roots = files(&[("a", "", 1), ("will.pdf", "1 MB", 2)]));
        let err = c.call("click", &json!({"ref": "e4"})).unwrap_err();
        assert!(err.contains("will.pdf | 1 MB | Delete"), "{err}");
        assert_eq!(acted(&fake), vec![]);
        // A menu fills in again.
        let fake = behind_the_users().with_elements(form());
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        *fake.meanwhile.borrow_mut() =
            Some(|roots| roots[1].children[0].children[0].name = "Erase All…".into());
        let err = c
            .call("press", &json!({"menu": "File > Save"}))
            .unwrap_err();
        assert!(err.contains("Nothing was done."), "{err}");
        assert_eq!(acted(&fake), vec![]);
        // Another field has the focus by the time there's typing to do.
        *fake.meanwhile.borrow_mut() = Some(|roots| {
            roots[0].children[0].focused = false;
            roots[0].children[4].focused = true;
        });
        let err = c
            .call("type_text", &json!({"ref": "e1", "text": "x"}))
            .unwrap_err();
        assert!(err.contains("othing was typed"), "{err}");
        let typed = |e: &Event| matches!(e, Event::Behind { .. });
        assert!(!acted(&fake).iter().any(typed));
    }

    #[test]
    fn a_row_like_another_is_never_guessed_at() {
        let drafts = |names: [&'static str; 4]| {
            files(&[
                (names[0], "", 1),
                (names[1], "", 2),
                (names[2], "", 3),
                (names[3], "", 4),
            ])
        };
        // Nothing is read between: the second Draft's row shows what was the third's.
        let fake = behind_the_users().with_elements(drafts(["a", "Draft", "Draft", "b"]));
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        fake.redraw(|roots| *roots = drafts(["Draft", "Draft", "b", "c"]));
        let err = c.call("press", &json!({"ref": "e4"})).unwrap_err();
        assert!(err.contains("can't be told"), "{err}");
        // All that shows reads the same after a scroll: only the scroll bar has moved, or the
        // list has none.
        for bar in [true, false] {
            let all = || {
                let mut roots = drafts(["Draft"; 4]);
                if bar {
                    roots[0].children.push(Node {
                        role: "scroll bar".into(),
                        name: "vertical".into(),
                        value: Some("10%".into()),
                        ..Node::default()
                    });
                }
                roots
            };
            let fake = behind_the_users().with_elements(all());
            let mut c = behind(&fake);
            reply(c.call("elements", &json!({"window_id": 7})));
            if bar {
                fake.redraw(|roots| roots[0].children[1].value = Some("20%".into()));
            } else {
                reply(c.call("scroll", &json!({"x": 50, "y": 50, "dy": 1})));
            }
            for _ in 0..2 {
                let err = c.call("press", &json!({"ref": "e4"})).unwrap_err();
                assert!(err.contains("can't be told"), "{bar}: {err}");
            }
            assert!(pressed(&fake).is_empty());
        }
        // While nothing that's said has changed, each is the one at its place.
        let fake = behind_the_users().with_elements(drafts(["Draft"; 4]));
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        fake.redraw(|roots| {
            roots[0].children.push(Node {
                role: "group".into(),
                ..Node::default()
            });
        });
        reply(c.call("press", &json!({"ref": "e4"})));
        assert_eq!(pressed(&fake), vec![102]);
        // One of the rows that don't show reads the same: the list's numbers tell them apart.
        let long = |nth: Option<usize>| {
            let mut roots = files(&[("a", "", 1), ("Draft", "", 2)]);
            let table = &mut roots[0].children[0];
            table.hint = Some("2 of 90 rows show; filter finds the others".into());
            table.children[1].nth = nth;
            roots
        };
        for (was, now, right) in [
            (Some(4), Some(4), true),
            (Some(4), Some(40), false),
            (Some(4), None, false),
        ] {
            let fake = behind_the_users().with_elements(long(was));
            let mut c = behind(&fake);
            reply(c.call("elements", &json!({"window_id": 7})));
            fake.redraw(|roots| *roots = long(now));
            assert_eq!(c.call("press", &json!({"ref": "e4"})).is_ok(), right);
            assert_eq!(pressed(&fake).len(), usize::from(right));
        }
    }

    #[test]
    fn what_was_sent_with_a_refused_step_isnt_done() {
        let before = [("notes.txt", "4 KB", 1), ("taxes.pdf", "2 MB", 2)];
        for (waits, right) in [(false, 0), (true, 1)] {
            let (fake, mut c) = reading_files(&before);
            c.together = Duration::from_millis(250);
            fake.redraw(|roots| {
                *roots = files(&[("notes.txt", "4 KB", 1), ("will.pdf", "1 MB", 2)]);
            });
            // Refused, then a look, then a step that would have been right after the first.
            c.call("press", &json!({"ref": "e4"})).unwrap_err();
            reply(c.call("elements", &json!({"filter": "notes"})));
            if waits {
                std::thread::sleep(Duration::from_millis(300));
            }
            let said = c.call("key", &json!({"combo": "return"}));
            assert_eq!(said.is_ok(), waits, "{said:?}");
            if let Err(e) = said {
                assert!(e.contains("Nothing was done."), "{e}");
            }
            assert_eq!(acted(&fake).len(), right);
        }
        // Where nothing is worked in behind, each call stands by itself, as it did.
        let mut fake = the_form_in_front();
        fake.behind = false;
        let mut c = on(&fake);
        c.together = Duration::from_secs(9);
        c.call("press", &json!({"ref": "e99"})).unwrap_err();
        reply(c.call("key", &json!({"combo": "return"})));
    }

    #[test]
    fn a_menu_item_is_the_one_meant() {
        let mut roots = form();
        let mut other = roots[1].children[0].children[0].clone();
        (other.name, other.identity) = ("Save".into(), Some(11));
        roots[1].children[0].children.push(other);
        let fake = behind_the_users().with_elements(roots);
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        // "Save" may be the one that asks first, its dots left out.
        let err = c
            .call("press", &json!({"menu": "File > Save"}))
            .unwrap_err();
        assert!(
            err.contains("\"Save…\" and \"Save\"") && err.contains("Nothing was done."),
            "{err}"
        );
        assert!(pressed(&fake).is_empty());
        reply(c.call("press", &json!({"menu": "File > Save…"})));
        assert_eq!(pressed(&fake), vec![10]);
        // Two that read the same, dots and all: nothing says which.
        fake.redraw(|roots| roots[1].children[0].children[1].name = "Save…".into());
        c.call("press", &json!({"menu": "File > Save…"}))
            .unwrap_err();
        assert_eq!(pressed(&fake), vec![10]);
    }

    #[test]
    fn the_person_coming_to_the_app_or_its_window_moving_is_seen_right_before_an_act() {
        for (tool, args) in [
            ("press", json!({"ref": "e3"})),
            ("click", json!({"ref": "e3"})),
            ("click", json!({"x": 50, "y": 50})),
            ("type_text", json!({"ref": "e1", "text": "x"})),
            ("key", json!({"combo": "return"})),
        ] {
            let fake = behind_the_users().with_elements(form());
            let mut c = behind(&fake);
            reply(c.call("elements", &json!({"window_id": 7})));
            let theirs = fake.windows.as_ref().unwrap()[1].clone();
            *fake.comes_meanwhile.borrow_mut() = Some(theirs);
            let err = c.call(tool, &args).unwrap_err();
            assert!(err.contains("is using"), "{tool}: {err}");
            let sent = |e: &Event| matches!(e, Event::Behind { .. } | Event::Perform { .. });
            assert!(!acted(&fake).iter().any(sent), "{tool}");
        }
        let fake = the_form_in_front();
        let mut c = on(&fake);
        reply(c.call("elements", &json!({})));
        let mut moved = fake.windows.as_ref().unwrap()[0].clone();
        moved.x += 200.0;
        *fake.comes_meanwhile.borrow_mut() = Some(moved);
        let err = c.call("click", &json!({"ref": "e3"})).unwrap_err();
        assert!(err.contains("Nothing was done."), "{err}");
        assert_eq!(acted(&fake), vec![]);
    }

    #[test]
    fn a_step_that_may_not_have_been_done_holds_up_those_sent_with_it() {
        for typing in [false, true] {
            let mut fake = behind_the_users().with_elements(form());
            fake.performs = Ok(Performed::Unknown("it didn't answer in time".into()));
            fake.deaf = true;
            let mut c = behind(&fake);
            c.together = Duration::from_millis(250);
            reply(c.call("elements", &json!({"window_id": 7})));
            if typing {
                reply(c.call("type_text", &json!({"ref": "e1", "text": "x"})));
            } else {
                reply(c.call("press", &json!({"ref": "e3"})));
            }
            // What's still to be done after the reply can take longer than that.
            std::thread::sleep(Duration::from_millis(300));
            c.after_reply(&mut || true);
            let done = acted(&fake).len();
            let err = c.call("key", &json!({"combo": "return"})).unwrap_err();
            assert!(err.contains("Nothing was done."), "{typing}: {err}");
            assert_eq!(acted(&fake).len(), done);
        }
    }

    #[test]
    fn a_step_waiting_while_an_app_is_put_back_is_still_held_up() {
        // The user's window takes longer to be back in front than what counts as sent together.
        let mut fake = jumping_up_after_a_click();
        (fake.comes_after, fake.idle, fake.slow) = (None, None, 12);
        fake.look_takes = Duration::from_millis(30);
        let mut c = behind(&fake);
        c.together = Duration::from_millis(250);
        reply(c.call("elements", &json!({"window_id": 7})));
        c.call("press", &json!({"ref": "e99"})).unwrap_err();
        let front = c.desktop.key_window().unwrap().unwrap();
        let watch = c.watch(Some(front), 42, "Safari", false).unwrap();
        c.watch_on(watch, std::time::Instant::now(), Duration::ZERO);
        *fake.opened.borrow_mut() = true;
        let started = std::time::Instant::now();
        c.after_reply(&mut || true);
        assert!(started.elapsed() > c.together);
        let err = c.call("key", &json!({"combo": "return"})).unwrap_err();
        assert!(err.contains("sent before this one"), "{err}");
    }

    #[test]
    fn a_password_field_gone_as_its_typed_in_holds_up_what_was_sent_with_it() {
        let mut fake = behind_the_users().with_elements(form());
        fake.when_typed = Some(|roots| {
            roots[0].children.retain(|n| !n.secure);
        });
        let mut c = behind(&fake);
        c.together = Duration::from_secs(5);
        reply(c.call("elements", &json!({"window_id": 7})));
        let said = reply(c.call("type_text", &json!({"ref": "e5", "text": "hunter2"})));
        assert!(said.contains("no longer where it was"), "{said}");
        let err = c.call("key", &json!({"combo": "return"})).unwrap_err();
        assert!(err.contains("Nothing was done."), "{err}");
    }

    #[test]
    fn a_question_is_also_what_it_lists_and_the_choices_in_it() {
        let ask = |file: &str, account: &str, typed: &str| {
            let mut roots = form();
            let mut sheet = asking("sheet", "Remove these items?", 300.0);
            sheet.children.extend(files(&[(file, "", 80)]));
            let mut account_is = control("pop-up button", "From", 72, (300.0, 380.0, 80.0, 24.0));
            account_is.value = Some(account.into());
            let mut field = control("text field", "Note", 73, (300.0, 420.0, 80.0, 24.0));
            field.value = Some(typed.into());
            sheet.children.extend([account_is, field]);
            roots[0].children.push(sheet);
            roots
        };
        for (file, account, typed, right) in [
            ("b.txt", "Savings", "", false),
            ("a.txt", "Checking", "", false),
            ("a.txt", "Savings", "for tax", true),
        ] {
            let fake = behind_the_users().with_elements(ask("a.txt", "Savings", ""));
            let mut c = behind(&fake);
            let read = reply(c.call("elements", &json!({"window_id": 7})));
            assert!(read.contains("\"Cancel\" [ref=e8]"), "{read}");
            fake.redraw(|roots| *roots = ask(file, account, typed));
            let said = c.call("press", &json!({"ref": "e8"}));
            assert_eq!(said.is_ok(), right, "{file}, {account}: {said:?}");
            assert_eq!(pressed(&fake).len(), usize::from(right));
        }
    }

    #[test]
    fn a_number_in_a_controls_own_name_counts() {
        let clean = |days: &str| {
            let mut roots = form();
            roots[0].children[2].name = format!("Delete all older than {days} days");
            roots
        };
        let fake = behind_the_users().with_elements(clean("30"));
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        fake.redraw(|roots| *roots = clean("7"));
        let err = c.call("press", &json!({"ref": "e3"})).unwrap_err();
        assert!(err.contains("7 days"), "{err}");
        assert!(pressed(&fake).is_empty());
    }

    #[test]
    fn fields_of_one_row_are_filled_in_one_after_another() {
        let guests = |ids: [u64; 2]| {
            let row = |id: u64, y: f64| {
                let field = |name: &str, id: u64, x: f64| {
                    let mut f = control("text field", name, id, (x, y, 100.0, 20.0));
                    f.value = Some(String::new());
                    f
                };
                Node {
                    children: vec![
                        field("First", id + 1, 10.0),
                        field("Last", id + 2, 120.0),
                        control("button", "Save", id + 3, (300.0, y, 60.0, 20.0)),
                    ],
                    ..control("row", "", id, (0.0, y, 400.0, 24.0))
                }
            };
            let mut roots = files(&[]);
            roots[0].children[0].children = vec![row(ids[0], 40.0), row(ids[1], 64.0)];
            roots[0].children[0].children[1].children[0].value = Some("Bo".into());
            roots
        };
        let fake = behind_the_users().with_elements(guests([10, 20]));
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        let said = reply(c.call("type_text", &json!({"ref": "e2", "text": "Ann"})));
        assert!(said.contains("it now reads \"Ann\""), "{said}");
        reply(c.call("type_text", &json!({"ref": "e3", "text": "Lee"})));
        reply(c.call("press", &json!({"ref": "e4"})));
        assert_eq!(pressed(&fake), vec![13]);
        // Not where more than what was typed has changed; and what's read back is that field's.
        let mut fake = behind_the_users().with_elements(guests([10, 20]));
        fake.when_typed = Some(|roots| roots[0].children[0].children.swap(0, 1));
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        let said = reply(c.call("type_text", &json!({"ref": "e2", "text": "Ann"})));
        assert!(
            !said.contains("Bo\"") && said.contains("no longer where it was"),
            "{said}"
        );
    }

    #[test]
    fn a_row_typed_in_is_only_the_same_row_where_what_was_typed_is_all_that_changed() {
        let table = |names: [&str; 2]| {
            let mut roots = files(&[("", "", 1), ("", "", 2)]);
            for (row, name) in roots[0].children[0].children.iter_mut().zip(names) {
                let y = row.frame.unwrap().y;
                let mut field = control("text field", "Name", 0, (10.0, y, 90.0, 20.0));
                field.identity = row.identity.map(|id| id + 50);
                field.value = Some(name.into());
                row.children[0] = field;
            }
            roots
        };
        // Return puts the rows in another order: the same objects show the other row by then.
        let mut fake = behind_the_users().with_elements(table(["", "Bob"]));
        fake.when_typed = Some(|roots| {
            let rows = &mut roots[0].children[0].children;
            rows[0].children[0].value = Some("Bob".into());
            rows[1].children[0].value = Some("Ann".into());
        });
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        reply(c.call("type_text", &json!({"ref": "e2", "text": "Ann\n"})));
        let said = c.call("press", &json!({"ref": "e3"}));
        assert!(said.is_err(), "{said:?}");
        assert!(pressed(&fake).is_empty());
        // Or the row now reads as another does, which can take its place unseen.
        let mut fake = the_form_in_front().with_elements(table(["", "Ann"]));
        fake.when_typed = Some(|roots| {
            let rows = &mut roots[0].children[0].children;
            rows[0].children[0].value = Some("Ann".into());
        });
        let mut c = on(&fake);
        reply(c.call("elements", &json!({})));
        reply(c.call("type_text", &json!({"ref": "e2", "text": "Ann"})));
        let said = c.call("press", &json!({"ref": "e3"}));
        assert!(said.is_err(), "{said:?}");
        assert!(pressed(&fake).is_empty());
    }

    #[test]
    fn what_a_field_holds_not_being_known_holds_up_what_was_sent_with_it() {
        let mut fake = behind_the_users().with_elements(form());
        fake.when_typed = Some(|roots| {
            roots[0].children.remove(0);
        });
        let mut c = behind(&fake);
        c.together = Duration::from_secs(5);
        reply(c.call("elements", &json!({"window_id": 7})));
        let said = reply(c.call("type_text", &json!({"ref": "e1", "text": "x"})));
        assert!(said.contains("isn't known"), "{said}");
        let err = c.call("key", &json!({"combo": "return"})).unwrap_err();
        assert!(err.contains("Nothing was done."), "{err}");
    }

    #[test]
    fn a_stepper_in_a_question_can_be_pressed_again() {
        let ask = |count: &str| {
            let mut roots = form();
            let mut sheet = asking("sheet", "How many copies?", 300.0);
            let mut stepper = control("stepper", "Copies", 72, (300.0, 380.0, 20.0, 24.0));
            stepper.value = Some(count.into());
            sheet.children.push(stepper);
            roots[0].children.push(sheet);
            roots
        };
        let fake = behind_the_users().with_elements(ask("1"));
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        fake.redraw(|roots| *roots = ask("2"));
        reply(c.call("press", &json!({"ref": "e9"})));
        assert_eq!(pressed(&fake), vec![72]);
    }

    #[test]
    fn an_app_that_comes_forward_while_an_act_is_got_ready_is_put_back_first() {
        let mut fake = jumping_up_after_a_click();
        (fake.comes_after, fake.idle) = (None, None);
        // Their own window takes a few looks to be back in front.
        (fake.opens_meanwhile, fake.slow) = (true, 3);
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        reply(c.call("press", &json!({"ref": "e3"})));
        assert_eq!(pressed(&fake), vec![3]);
        assert!(put_back_before(&fake, |e| matches!(
            e,
            Event::Perform { .. }
        )));
    }

    #[test]
    fn what_scrolling_into_view_did_is_said() {
        let before = [("notes.txt", "4 KB", 1), ("taxes.pdf", "2 MB", 2)];
        for hangs in [true, false] {
            let mut fake = behind_the_users().with_elements(files(&before));
            fake.redraw(|roots| {
                let delete = &mut roots[0].children[0].children[1].children[2];
                delete.frame.as_mut().unwrap().y = 900.0;
            });
            fake.reveal_hangs = hangs;
            fake.reveals = Some(Frame {
                x: 300.0,
                y: 700.0,
                w: 60.0,
                h: 20.0,
            });
            let mut c = behind(&fake);
            reply(c.call("elements", &json!({"window_id": 7})));
            let err = c.call("click", &json!({"ref": "e4"})).unwrap_err();
            assert!(!err.contains("Nothing was done"), "{err}");
            assert!(err.contains("othing was clicked"), "{err}");
            assert_eq!(err.contains("may have scrolled"), hangs, "{err}");
        }
    }

    #[test]
    fn an_app_that_comes_forward_as_a_field_takes_the_focus_is_put_back() {
        let mut fake = jumping_up_after_a_click();
        fake.comes_after = Some(0);
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        reply(c.call("type_text", &json!({"ref": "e1", "text": "x"})));
        let typed = |e: &Event| matches!(e, Event::Behind { .. });
        assert!(put_back_before(&fake, typed), "{:?}", fake.events());
    }

    #[test]
    fn a_click_stays_in_what_the_scroll_area_shows_by_then() {
        let list = |h: f64| {
            let mut roots = files(&[("notes.txt", "4 KB", 1), ("taxes.pdf", "2 MB", 2)]);
            let table = roots[0].children.remove(0);
            roots[0].children.push(Node {
                role: "scroll area".into(),
                frame: Some(Frame {
                    x: 0.0,
                    y: 0.0,
                    w: 400.0,
                    h,
                }),
                children: vec![table],
                ..Node::default()
            });
            roots
        };
        let fake = behind_the_users().with_elements(list(500.0));
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        // A bar has opened over the lower part of it.
        fake.redraw(|roots| *roots = list(50.0));
        let err = c.call("click", &json!({"ref": "e4"})).unwrap_err();
        assert!(err.contains("outside what the window shows"), "{err}");
        assert_eq!(acted(&fake), vec![]);
    }

    #[test]
    fn a_ref_is_for_what_its_element_was_called() {
        let (fake, mut c, _) = reading_the_form();
        fake.redraw(|roots| roots[0].children[2].name = "Delete".into());
        let said = reply(c.call("key", &json!({"combo": "tab"})));
        assert!(said.contains("+ button \"Delete\" [ref=e7]"), "{said}");
        let err = c.call("press", &json!({"ref": "e3"})).unwrap_err();
        assert!(err.contains("Nothing was done."), "{err}");
        assert!(pressed(&fake).is_empty());
        reply(c.call("press", &json!({"ref": "e7"})));
        assert_eq!(pressed(&fake), vec![3]);
    }

    #[test]
    fn a_row_is_checked_in_front_as_it_is_behind() {
        let before = [("notes.txt", "4 KB", 1), ("taxes.pdf", "2 MB", 2)];
        let mut fake = behind_the_users().with_elements(files(&before));
        if let Ok(ws) = &mut fake.windows {
            ws.remove(0);
        }
        let mut c = on(&fake);
        reply(c.call("elements", &json!({})));
        fake.redraw(|roots| *roots = files(&[("taxes.pdf", "2 MB", 1), ("notes.txt", "4 KB", 2)]));
        for tool in ["press", "click"] {
            let err = c.call(tool, &json!({"ref": "e4"})).unwrap_err();
            assert!(
                err.contains("notes.txt | 4 KB | Delete") && err.contains("Nothing was done."),
                "{tool}: {err}"
            );
        }
        assert_eq!(acted(&fake), vec![]);
    }

    #[test]
    fn a_row_scrolled_into_view_is_checked_again_before_its_clicked() {
        let before = [("notes.txt", "4 KB", 1), ("taxes.pdf", "2 MB", 2)];
        let mut fake = behind_the_users().with_elements(files(&before));
        fake.redraw(|roots| {
            let delete = &mut roots[0].children[0].children[1].children[2];
            delete.frame.as_mut().unwrap().y = 900.0;
        });
        fake.reveals = Some(Frame {
            x: 300.0,
            y: 300.0,
            w: 60.0,
            h: 20.0,
        });
        // Scrolling makes the list show another file in that row.
        fake.when_revealed = Some(|roots| {
            roots[0].children[0].children[1].children[0].name = "will.pdf".into();
        });
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        let err = c.call("click", &json!({"ref": "e4"})).unwrap_err();
        assert!(err.contains("will.pdf | 2 MB | Delete"), "{err}");
        assert!(err.contains("scrolled into view"), "{err}");
        assert_eq!(acted(&fake), vec![]);
    }

    #[test]
    fn rows_that_differ_only_by_a_number_are_different_rows() {
        for (was, now) in [
            ("120.00", "9500.00"),
            ("2 MB", "3 MB"),
            ("30 days", "90 days"),
        ] {
            let (fake, mut c) = reading_files(&[("Rent", "1", 1), ("Transfer", was, 2)]);
            fake.redraw(|roots| *roots = files(&[("Rent", "1", 1), ("Transfer", now, 2)]));
            let err = c.call("press", &json!({"ref": "e4"})).unwrap_err();
            assert!(
                err.contains(&format!("Transfer | {now} | Delete"))
                    && err.contains("Nothing was done."),
                "{err}"
            );
            assert!(pressed(&fake).is_empty(), "{was}");
        }
    }

    /// A question over the form, asked in a `role`: its words, and its Delete (e7) and Cancel.
    fn asking(role: &str, question: &str, y: f64) -> Node {
        Node {
            role: role.into(),
            children: vec![
                Node {
                    role: "text".into(),
                    name: question.into(),
                    ..Node::default()
                },
                control("button", "Delete", 70, (300.0, y, 80.0, 24.0)),
                control("button", "Cancel", 71, (400.0, y, 80.0, 24.0)),
            ],
            ..Node::default()
        }
    }

    #[test]
    fn a_questions_button_is_only_for_the_question_that_was_read() {
        for (role, y) in [("group", 330.0), ("sheet", 330.0), ("sheet", 300.0)] {
            for again in [false, true] {
                let ask = |question: &str, y: f64| {
                    let mut roots = form();
                    roots[0].children.push(asking(role, question, y));
                    roots
                };
                let fake = behind_the_users().with_elements(ask("Delete draft?", 300.0));
                let mut c = behind(&fake);
                let read = reply(c.call("elements", &json!({"window_id": 7})));
                assert!(read.contains("\"Delete\" [ref=e7]"), "{read}");
                fake.redraw(|roots| *roots = ask("Delete 240 photos?", y));
                if again {
                    reply(c.call("key", &json!({"combo": "tab"})));
                }
                let err = c.call("press", &json!({"ref": "e7"})).unwrap_err();
                assert!(
                    err.contains("Delete 240 photos?") && err.contains("Nothing was done."),
                    "{role}, {y}, {again}: {err}"
                );
                assert!(pressed(&fake).is_empty());
            }
        }
        // Moved with its question: followed.
        let fake = behind_the_users().with_elements({
            let mut roots = form();
            roots[0]
                .children
                .push(asking("group", "Delete draft?", 300.0));
            roots
        });
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        fake.redraw(|roots| {
            roots[0].children.pop();
            let moved = asking("group", "Delete draft?", 200.0);
            roots[0].children.insert(0, moved);
        });
        reply(c.call("press", &json!({"ref": "e7"})));
        assert_eq!(pressed(&fake), vec![70]);
    }

    #[test]
    fn where_nothing_is_worked_in_behind_refs_and_lists_are_as_they_were() {
        // Moved: refused as ever, with nothing looked for.
        let mut fake = the_form_in_front();
        fake.behind = false;
        let mut c = on(&fake);
        reply(c.call("elements", &json!({})));
        fake.redraw(|roots| roots[0].children[2].frame.as_mut().unwrap().y -= 100.0);
        assert_eq!(
            c.call("click", &json!({"ref": "e3"})),
            Err("button \"Save\" has moved since you read it. Nothing was done. Read the elements again (elements) and use the ref it has now.".into())
        );
        // A list's rows read as they did, and what's past a scroll area's edge is clicked.
        let before = [("notes.txt", "4 KB", 1), ("taxes.pdf", "2 MB", 2)];
        fake.redraw(|roots| {
            *roots = files(&before);
            let table = roots[0].children.remove(0);
            roots[0].children.push(Node {
                role: "scroll area".into(),
                frame: Some(Frame {
                    x: 0.0,
                    y: 0.0,
                    w: 400.0,
                    h: 50.0,
                }),
                children: vec![table],
                ..Node::default()
            });
        });
        let read = reply(c.call("elements", &json!({"filter": "taxes"})));
        assert!(read.ends_with("- text \"taxes.pdf\""), "{read}");
        let read = reply(c.call("elements", &json!({"interactive_only": true})));
        assert!(
            read.contains("- row [ref=e2] [frame=400,164,400,24]\n") && !read.contains("offscreen"),
            "{read}"
        );
        // The row says something else in place: the same object, role and name are what counts.
        fake.redraw(|roots| {
            let row = &mut roots[0].children[0].children[0].children[1];
            row.children[0].name = "will.pdf".into();
        });
        reply(c.call("click", &json!({"ref": "e8"})));
        assert_eq!(acted(&fake).len(), 1);
    }

    /// Safari, listened to, whose window comes in front of the user's a while after a click in it.
    fn jumping_up_after_a_click() -> Recording {
        let mut popup = textedit_window(42, 70);
        popup.owner = "Safari".into();
        let fake = Recording {
            jumps_forward: true,
            comes_after: Some(60),
            raises: true,
            idle: Some(Duration::from_secs(300)),
            listens: true,
            ..behind_the_users()
        }
        .with_elements(form());
        fake.opens.borrow_mut().push(popup);
        fake
    }

    /// Whether the user's window was put back before the first event `is`.
    fn put_back_before(fake: &Recording, is: fn(&Event) -> bool) -> bool {
        let events = fake.events();
        let at = events.iter().position(is).unwrap_or(events.len());
        events[..at]
            .iter()
            .any(|e| matches!(e, Event::BringForward(1)))
    }

    #[test]
    fn an_app_is_looked_for_after_each_input_before_anything_else_is_begun() {
        let watched_for = |fake: &Recording| Computer {
            after_input: Duration::from_millis(120),
            ..behind(fake)
        };
        // The next call, sent with the click: a picture takes a while, and nothing looks then.
        let fake = jumping_up_after_a_click();
        let mut c = watched_for(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        reply(c.call("click", &json!({"ref": "e3"})));
        assert_eq!(put_backs(&fake), 0, "it hasn't come forward yet");
        c.call("screenshot", &json!({})).unwrap();
        let picture = |e: &Event| matches!(e, Event::CaptureWindow { .. });
        assert!(put_back_before(&fake, picture), "{:?}", fake.events());
        // A field clicked for the focus, before it's typed in.
        let mut fake = jumping_up_after_a_click();
        (fake.focuses, fake.click_focuses) = (false, true);
        let mut c = watched_for(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        reply(c.call("type_text", &json!({"ref": "e1", "text": "x"})));
        let typed = |e: &Event| {
            matches!(
                e,
                Event::Behind {
                    input: Input::Type(_),
                    ..
                }
            )
        };
        assert!(put_back_before(&fake, typed), "{:?}", fake.events());
        // The app doesn't answer about the field just clicked: it isn't waited for with nothing
        // looking, and is asked again.
        let mut fake = jumping_up_after_a_click();
        (fake.focuses, fake.click_focuses) = (false, true);
        let mut c = watched_for(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        *fake.stuck.borrow_mut() = 1;
        reply(c.call("type_text", &json!({"ref": "e1", "text": "x"})));
        assert_eq!(*fake.stuck.borrow(), 0);
        let stuck = |e: &Event| matches!(e, Event::Stuck);
        assert!(!fake.events().iter().any(stuck));
        assert!(put_back_before(&fake, typed), "{:?}", fake.events());
    }

    #[test]
    fn an_app_that_comes_forward_while_it_is_read_is_put_back_meanwhile() {
        let mut popup = textedit_window(42, 70);
        popup.owner = "Safari".into();
        let mut fake = Recording {
            jumps_forward: true,
            idle: Some(Duration::from_secs(300)),
            listens: true,
            ..behind_the_users()
        }
        .with_elements(form());
        fake.opens.borrow_mut().push(popup);
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        let during = std::rc::Rc::new(std::cell::Cell::new(0));
        let seen = during.clone();
        fake.while_reading = Some(std::rc::Rc::new(move |fake: &Recording, between| {
            *fake.opened.borrow_mut() = true;
            between();
            seen.set(put_backs(fake));
        }));
        c.desktop = Box::new(fake.clone());
        let front = c.desktop.key_window().unwrap().unwrap();
        let watch = c.watch(Some(front), 42, "Safari", false).unwrap();
        c.watch_on(watch, std::time::Instant::now(), Duration::from_secs(1));
        reply(c.call("elements", &json!({})));
        assert_eq!(during.get(), 1, "put back before the reading was over");
    }

    #[test]
    fn an_app_that_stops_answering_after_a_press_isnt_said_to_have_changed() {
        let mut fake = behind_the_users().with_elements(form());
        fake.mutes = true;
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        let said = reply(c.call("press", &json!({"ref": "e3"})));
        assert!(
            said.contains("Nothing in the window's elements changed.")
                && !said.contains("no longer"),
            "{said}"
        );
        // Nor is an open menu taken to have closed.
        let mut fake = behind_the_users().with_elements(form());
        (fake.mutes, fake.listens) = (true, true);
        fake.redraw(|roots| {
            let item = control("menu item", "Enterprise", 60, (78.0, 142.0, 200.0, 24.0));
            roots[0].children.push(item);
        });
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7, "filter": "Enterprise"})));
        let said = reply(c.call("press", &json!({"ref": "e1"})));
        assert!(!said.contains("menu has closed"), "{said}");
    }

    #[test]
    fn an_app_that_says_when_it_changed_is_waited_for_and_a_dead_press_is_said_plainly() {
        let mut fake = behind_the_users().with_elements(form());
        fake.listens = true;
        let mut c = behind(&fake);
        reply(c.call("elements", &json!({"window_id": 7})));
        let said = reply(c.call("press", &json!({"ref": "e3"})));
        assert!(
            said.contains("Nothing in the window's elements changed in 0.0 s. Don't take it as done, and don't repeat it yet"),
            "{said}"
        );
        // One that did something says what, as ever.
        let said = reply(c.call("press", &json!({"ref": "e2"})));
        assert!(
            said.contains("checked") && !said.contains("Nothing in"),
            "{said}"
        );
        // Listened to only while a reply is written.
        assert!(*fake.listening.borrow());
        c.after_reply(&mut || true);
        assert!(!*fake.listening.borrow());
        // An app that jumps in front is still put back, though the reply didn't wait for it.
        assert!(c.unsettled.len() <= 1, "one watch on one app");
    }

    #[test]
    fn a_pressed_element_that_goes_isnt_taken_for_what_moves_into_its_place() {
        let before = control("button", "Remove", 1, (300.0, 135.0, 90.0, 32.0));
        let zoom = control("button", "zoom", 2, (54.0, 8.0, 16.0, 16.0));
        assert_eq!(
            after_action(&before, Some(&zoom), true, true),
            " It's no longer where it was (the window changed)."
        );
        // Without a list of what changed, the reply says how to find out.
        assert!(after_action(&before, None, false, true).contains("read the elements again"));
        // The same object under another name was renamed.
        let mut renamed = before.clone();
        renamed.name = "Undo".into();
        assert_eq!(
            after_action(&before, Some(&renamed), true, true),
            " It's now button \"Undo\"."
        );
    }

    #[test]
    fn an_open_menus_item_is_answered_once_its_menu_has_closed() {
        let mut fake = behind_the_users().with_elements(form());
        fake.listens = true;
        fake.redraw(|roots| {
            let item = control("menu item", "Enterprise", 60, (78.0, 142.0, 200.0, 24.0));
            roots[0].children.push(item);
        });
        let mut c = behind(&fake);
        let read = reply(c.call("elements", &json!({"window_id": 7, "filter": "Enterprise"})));
        assert!(read.contains("menu item \"Enterprise\" [ref=e1]"), "{read}");
        // The menu stays open: it isn't waited for past `SLOW`, and isn't said to have closed.
        let said = reply(c.call("press", &json!({"ref": "e1"})));
        assert!(!said.contains("Its menu has closed"), "{said}");
        fake.closes_menu = true;
        c.desktop = Box::new(fake.clone());
        let said = reply(c.call("press", &json!({"ref": "e1"})));
        assert!(
            said.contains("Its menu has closed.") && !said.contains("read the elements again"),
            "{said}"
        );
    }

    #[test]
    fn an_outcome_that_cant_be_known_is_said_so_and_never_tried_again() {
        let (mut fake, mut c, _) = reading_the_form();
        fake.performs = Ok(Performed::Unknown("its app didn't answer in time".into()));
        c.desktop = Box::new(fake.clone());
        // Not an error: the press may have happened.
        let said = reply(c.call("press", &json!({"ref": "e3"})));
        assert!(
            said.starts_with("Outcome unknown: button \"Save\" was asked to press by its own accessibility action, but its app didn't answer in time, so it may or may not have happened")
                && said.contains("It was not tried again"),
            "{said}"
        );
        assert_eq!(acted(&fake).len(), 1, "asked once");
        // A refusal by the app is an error, with nothing done.
        fake.performs = Err("It's gone from its window.".into());
        c.desktop = Box::new(fake.clone());
        assert_eq!(
            c.call("press", &json!({"ref": "e3"})),
            Err(
                "button \"Save\" wasn't acted on: It's gone from its window. Nothing was done."
                    .into()
            )
        );
        assert_eq!(acted(&fake).len(), 2);
    }

    #[test]
    fn open_app_takes_the_name_under_what_an_agent_calls_it() {
        assert_eq!(app_named(&json!({"name": "Notes"})), Ok("Notes"));
        assert_eq!(app_named(&json!({"app": "Notes"})), Ok("Notes"));
        assert_eq!(
            app_named(&json!({"bundle_id": "com.apple.Notes"})),
            Ok("com.apple.Notes")
        );
        // `name` wins, and nothing else is taken for it.
        assert_eq!(
            app_named(&json!({"name": "Notes", "app": "Mail"})),
            Ok("Notes")
        );
        assert_eq!(
            app_named(&json!({"new_window": true})),
            Err("Missing or non-string argument `name`".into())
        );
    }

    #[test]
    fn changes_are_the_lines_that_differ_in_their_order() {
        let lines = |text: &str| text.lines().map(str::to_string).collect::<Vec<_>>();
        let was = lines("a\nb\nc\nd");
        assert_eq!(changes(&was, &was), (vec![], vec![]));
        // One line reads differently, one is new, one went.
        let now = lines("a\nB\nc\ne\nf");
        assert_eq!(changes(&was, &now), (vec!["B", "e", "f"], vec!["b", "d"]));
        // From nothing, and to nothing.
        assert_eq!(changes(&[], &was), (vec!["a", "b", "c", "d"], vec![]));
        assert_eq!(changes(&was, &[]), (vec![], vec!["a", "b", "c", "d"]));
        // A line that moved is said once as gone and once as it reads now.
        let moved = lines("b\nc\nd\na");
        assert_eq!(changes(&was, &moved), (vec!["a"], vec!["a"]));
    }

    #[test]
    fn open_app_answers_with_the_windows_elements() {
        // Running already: its window is worked in, and the reply reads it.
        let fake = behind_the_users().with_elements(form());
        fake.running
            .borrow_mut()
            .push(running("Safari", "com.apple.Safari", 42));
        let mut c = behind(&fake);
        let said = reply(c.call("open_app", &json!({"name": "Safari"})));
        assert_eq!(
            said,
            "Safari was already running (pid 42, /Applications/Safari.app), so nothing was launched. Working in its window “Docs” (window_id 7), behind the user's.

Elements of Safari's window “Docs” (window_id 7). frame=x,y,width,height in pixels of its screenshot (800x600).

- window \"Docs\" [frame=0,0,800,600]:
  - text field \"Name\" [ref=e1] [actions=confirm] [frame=20,40,200,22]: Ada
  - checkbox \"Agree\" [ref=e2] [unchecked] [frame=20,80,100,18]
  - button \"Save\" [ref=e3] [frame=700,560,80,24]
  - button \"Publish\" [ref=e4] [disabled] [frame=600,560,80,24]
  - text field \"Password\" [ref=e5] [secure] [frame=20,120,200,22]
  - button \"Far down\" [ref=e6] [offscreen] [frame=20,900,80,24]
  - text \"Saved 2 minutes ago\" [frame=20,570,200,16]"
        );
        // Its refs are good at once, with no `elements` call between, and the press's reply
        // says what it changed against that first reading.
        let said = reply(c.call("press", &json!({"ref": "e2"})));
        assert!(
            said.ends_with(
                "+ checkbox \"Agree\" [ref=e2] [checked] [frame=20,80,100,18]\n- checkbox \"Agree\" [ref=e2] [unchecked] [frame=20,80,100,18]"
            ),
            "{said}"
        );
        // A window with no elements to read: the reply says to read or look, as before.
        let fake = behind_the_users();
        fake.running
            .borrow_mut()
            .push(running("Safari", "com.apple.Safari", 42));
        let mut c = behind(&fake);
        assert_eq!(
            reply(c.call("open_app", &json!({"name": "Safari"}))),
            "Safari was already running (pid 42, /Applications/Safari.app), so nothing was launched. Working in its window “Docs” (window_id 7), behind the user's: read it with elements, or take a screenshot to see it."
        );
    }

    #[test]
    fn an_action_behind_answers_with_what_it_changed() {
        let (fake, mut c, _) = reading_the_form();
        // A key that changes nothing says so, so the agent needn't read to find out.
        assert_eq!(
            reply(c.call("key", &json!({"combo": "tab"}))),
            "Pressed tab in Safari, in the background. Nothing in the window's elements changed."
        );
        // What appeared since, whatever brought it: the new line, with a ref that's good at once.
        fake.redraw(|roots| {
            roots[0]
                .children
                .push(control("button", "Undo", 7, (500.0, 560.0, 80.0, 24.0)));
        });
        let said = reply(c.call("click", &json!({"ref": "e3"})));
        assert_eq!(
            said,
            "Clicked button \"Save\" at its centre (740, 572) in Safari's window, in the background.

Changed in the window's elements (+ as it reads now, - gone; the rest and their refs stay):
+ button \"Undo\" [ref=e7] [frame=500,560,80,24]"
        );
        c.call("press", &json!({"ref": "e7"})).unwrap();
        // Most of the window different: the whole outline, as `elements` gives it.
        fake.redraw(|roots| {
            roots[0].children = vec![
                control("button", "Back", 20, (20.0, 20.0, 80.0, 24.0)),
                control("button", "Done", 21, (120.0, 20.0, 80.0, 24.0)),
            ];
        });
        let said = reply(c.call("type_text", &json!({"text": "x"})));
        assert_eq!(
            said,
            "Typed 1 characters into Safari, in the background.

Much of the window changed. Elements of Safari's window “Docs” (window_id 7). frame=x,y,width,height in pixels of its screenshot (800x600).

- window \"Docs\" [frame=0,0,800,600]:
  - button \"Back\" [ref=e8] [frame=20,20,80,24]
  - button \"Done\" [ref=e9] [frame=120,20,80,24]"
        );
        // A filtered reading isn't what the next reply compares with: the whole one still is.
        c.call("elements", &json!({"filter": "Done"})).unwrap();
        assert!(
            reply(c.call("key", &json!({"combo": "tab"})))
                .ends_with("Nothing in the window's elements changed.")
        );
    }

    #[test]
    fn an_action_before_any_reading_answers_with_the_whole_outline() {
        let fake = behind_the_users().with_elements(form());
        let mut c = behind(&fake);
        c.call("screenshot", &json!({"window_id": 7})).unwrap();
        let said = reply(c.call("key", &json!({"combo": "tab"})));
        assert!(
            said.starts_with(
                "Pressed tab in Safari, in the background.\n\nElements of Safari's window “Docs” (window_id 7)."
            ),
            "{said}"
        );
        assert!(said.contains("- button \"Save\" [ref=e3]"), "{said}");
        // Where a window has no elements to read, an action's reply is as it was.
        let fake = behind_the_users();
        let mut c = behind(&fake);
        c.call("screenshot", &json!({"window_id": 7})).unwrap();
        assert_eq!(
            reply(c.call("key", &json!({"combo": "tab"}))),
            "Pressed tab in Safari, in the background."
        );
    }

    #[test]
    fn press_takes_a_menu_item_by_its_path() {
        let (fake, mut c, _) = reading_the_form();
        // Whatever its case, and without the dots its name ends in: no menu opens, the item is
        // asked itself.
        let said = reply(c.call("press", &json!({"menu": "file > save"})));
        assert!(
            said.starts_with(
                "Pressed menu item \"Save…\" by its own accessibility action: no pointer or key was sent."
            ),
            "{said}"
        );
        assert_eq!(
            acted(&fake),
            vec![Event::Perform {
                window: 7,
                identity: 10,
                action: Action::Press
            }]
        );
        // A part that isn't there: what there is at that level, and nothing done.
        assert_eq!(
            c.call("press", &json!({"menu": "File > Export"})),
            Err(
                "No menu item \"Export\" in menu \"File\". It has: Save…. Nothing was done.".into()
            )
        );
        assert_eq!(
            c.call("press", &json!({"menu": "Edit > Copy"})),
            Err("No menu item \"Edit\" in the menu bar. It has: File. Nothing was done.".into())
        );
        assert_eq!(
            c.call("press", &json!({"menu": "File > Save", "ref": "e3"})),
            Err("Give ref or menu, not both.".into())
        );
        assert_eq!(acted(&fake).len(), 1);
    }

    #[test]
    fn the_watch_on_an_opened_app_goes_on_after_open_app_answers() {
        // TextEdit comes forward a few looks after its window shows: later than `open_app`
        // waits before it answers, when the whole watch is longer than that.
        let fake = launching_textedit(Recording {
            jumps_forward: true,
            comes_after: Some(40),
            ..behind_the_users()
        });
        let mut c = behind(&fake);
        c.launch_settle = Duration::from_millis(20);
        let said = reply(c.call("open_app", &json!({"name": "TextEdit"})));
        // The reply didn't wait for it, and says nothing of it.
        assert!(!said.contains("brought its window forward"), "{said}");
        assert_eq!(c.unsettled.len(), 1);
        // The next request already waiting: the watch is left for after that one's answer.
        c.after_reply(&mut || true);
        assert_eq!(c.unsettled.len(), 1);
        // Nothing waiting: watched to its end, the window put back behind the user's.
        c.after_reply(&mut || false);
        assert!(c.unsettled.is_empty());
        assert!(
            fake.events()
                .iter()
                .any(|e| matches!(e, Event::BringForward(_) | Event::Raise(_))),
            "{:?}",
            fake.events()
        );
        // What it saw is said with the next reply, once.
        let said = c
            .call("list_windows", &json!({}))
            .unwrap()
            .iter()
            .filter_map(|c| c["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            said.contains("Since your last call: TextEdit brought its window forward; it was put back behind the user's Notes window."),
            "{said}"
        );
        let again = c.call("list_windows", &json!({})).unwrap();
        assert_eq!(again.len(), 1);
    }

    #[test]
    fn a_wait_keeps_the_watch_on_an_app_just_opened() {
        let fake = launching_textedit(Recording {
            jumps_forward: true,
            comes_after: Some(40),
            ..behind_the_users()
        });
        let mut c = behind(&fake);
        c.launch_settle = Duration::from_millis(400);
        reply(c.call("open_app", &json!({"name": "TextEdit"})));
        assert_eq!(c.unsettled.len(), 1);
        let put_back = |fake: &Recording| {
            fake.events()
                .iter()
                .any(|e| matches!(e, Event::BringForward(_) | Event::Raise(_)))
        };
        assert!(!put_back(&fake));
        // TextEdit comes forward while the agent waits: it's put back then, not when the wait
        // is over, and the wait still takes its time.
        let started = std::time::Instant::now();
        assert_eq!(reply(c.call("wait", &json!({"ms": 60}))), "Waited 60 ms.");
        assert!(started.elapsed() >= Duration::from_millis(60));
        assert!(put_back(&fake), "{:?}", fake.events());
    }

    #[test]
    fn click_by_ref_clicks_the_elements_centre_behind() {
        let (fake, mut c, _) = reading_the_form();
        assert_eq!(
            reply(c.call("click", &json!({"ref": "e3", "count": 2}))),
            "Double-clicked button \"Save\" at its centre (740, 572) in Safari's window, in the background. Nothing in the window's elements changed."
        );
        // Through the same path as a click at x and y: to the window, in its own points.
        assert_eq!(
            acted(&fake),
            vec![Event::Behind {
                window: 7,
                input: Input::Click {
                    x: 740.0,
                    y: 572.0,
                    button: Button::Left,
                    count: 2
                }
            }]
        );
        let refused = |c: &mut Computer, args: Value| c.call("click", &args).unwrap_err();
        assert_eq!(
            refused(&mut c, json!({"ref": "e3", "x": 1, "y": 1})),
            "Give ref, or x and y, not both."
        );
        assert!(
            refused(&mut c, json!({"ref": "e3", "button": "middle"})).contains("Unknown button")
        );
        // Scrolled out of what the window shows: there's nowhere to click.
        assert!(refused(&mut c, json!({"ref": "e6"})).starts_with(
            "button \"Far down\" is outside what the window shows (scrolled out of view)"
        ));
        assert_eq!(acted(&fake).len(), 1);
        // In a window pictured smaller than it is, the reply's point is in the picture's pixels
        // and the click in the window's points.
        let mut big = behind_the_users().with_elements(form());
        if let Ok(ws) = &mut big.windows {
            (ws[1].w, ws[1].h) = (3136.0, 2000.0);
        }
        let mut c = behind(&big);
        reply(c.call("elements", &json!({"window_id": 7})));
        assert!(reply(c.call("click", &json!({"ref": "e3"}))).contains("at its centre (370, 286)"));
        assert_eq!(
            acted(&big),
            vec![Event::Behind {
                window: 7,
                input: Input::Click {
                    x: 740.0,
                    y: 572.0,
                    button: Button::Left,
                    count: 1
                }
            }]
        );
    }

    #[test]
    fn type_text_by_ref_types_only_once_the_field_has_the_focus() {
        let (fake, mut c, _) = reading_the_form();
        assert_eq!(
            reply(c.call("type_text", &json!({"ref": "e1", "text": " L."}))),
            "Typed 3 characters into text field \"Name\"; it now reads \"Ada L.\".

Changed in the window's elements (+ as it reads now, - gone; the rest and their refs stay):
+ Focused: text field \"Name\" [ref=e1]
+ text field \"Name\" [ref=e1] [focused] [actions=confirm] [frame=20,40,200,22]: Ada L.
- text field \"Name\" [ref=e1] [actions=confirm] [frame=20,40,200,22]: Ada"
        );
        // Asked for the focus through accessibility (no click), then typed to its window.
        assert_eq!(
            acted(&fake),
            vec![
                Event::Focus {
                    window: 7,
                    identity: 1
                },
                Event::Behind {
                    window: 7,
                    input: Input::Type(" L.".into())
                },
            ]
        );
        // It has the focus already: nothing more is asked.
        reply(c.call("type_text", &json!({"ref": "e1", "text": "!"})));
        assert_eq!(acted(&fake).len(), 3);
        // A secure field's value is never read back.
        let said = reply(c.call("type_text", &json!({"ref": "e5", "text": "hunter2"})));
        assert!(
            said.starts_with(
                "Typed 7 characters into text field \"Password\". It's a secure field, so what it holds isn't read.\n\nChanged in the window's elements"
            ),
            "{said}"
        );
        // Nor does what changed say it: the field's line holds no value.
        assert!(
            said.contains(
                "+ text field \"Password\" [ref=e5] [focused] [secure] [frame=20,120,200,22]\n"
            ) && !said.contains("hunter2"),
            "{said}"
        );
        assert!(
            c.call("type_text", &json!({"ref": "e1", "text": ""}))
                .is_err()
        );

        // A field that doesn't take the focus when asked is clicked, as a person would.
        let (mut fake, mut c, _) = reading_the_form();
        fake.focuses = false;
        fake.click_focuses = true;
        c.desktop = Box::new(fake.clone());
        let said = reply(c.call("type_text", &json!({"ref": "e1", "text": "x"})));
        assert!(
            said.starts_with(
                "Typed 1 characters into text field \"Name\" (it took the focus from a click in it, not when asked); it now reads \"Adax\".\n\nChanged in the window's elements"
            ),
            "{said}"
        );
        assert_eq!(
            acted(&fake)[1],
            Event::Behind {
                window: 7,
                input: Input::Click {
                    x: 120.0,
                    y: 51.0,
                    button: Button::Left,
                    count: 1
                }
            }
        );
        // One that never says it has the focus is typed nothing: the text could land elsewhere.
        let (mut fake, mut c, _) = reading_the_form();
        fake.focuses = false;
        c.desktop = Box::new(fake.clone());
        let err = c
            .call("type_text", &json!({"ref": "e1", "text": "x"}))
            .unwrap_err();
        assert!(
            err.starts_with("text field \"Name\" didn't take the keyboard focus")
                && err.contains("nothing was typed"),
            "{err}"
        );
        assert!(!acted(&fake).iter().any(|e| matches!(
            e,
            Event::Behind {
                input: Input::Type(_),
                ..
            }
        )));
        // Typed, but the field reads as before (an app that takes no keys posted behind): said,
        // and not typed again.
        let (mut fake, mut c, _) = reading_the_form();
        fake.deaf = true;
        c.desktop = Box::new(fake.clone());
        let said = reply(c.call("type_text", &json!({"ref": "e1", "text": "x"})));
        assert!(
            said.starts_with("Typed 1 characters into text field \"Name\", but it reads as it did before (\"Ada\"): the text may not have reached it. It wasn't typed again"),
            "{said}"
        );
        assert_eq!(
            acted(&fake)
                .iter()
                .filter(|e| matches!(
                    e,
                    Event::Behind {
                        input: Input::Type(_),
                        ..
                    }
                ))
                .count(),
            1
        );
    }

    #[test]
    fn the_users_own_app_is_read_but_not_acted_in_by_ref() {
        // TextEdit in front, typed in 5 s ago, its window picked by id.
        let fake = using_textedit(5).with_elements(form());
        let mut c = behind(&fake);
        let read = reply(c.call("elements", &json!({"window_id": 11})));
        assert!(read.contains("button \"Save\" [ref=e3]"), "{read}");
        assert!(
            read.ends_with("TextEdit is the app the user is using right now (it's in front and they're at the Mac): acting there is refused until they switch to another app or step away (ask them, or wait)."),
            "{read}"
        );
        for (tool, args) in [
            ("press", json!({"ref": "e3"})),
            ("click", json!({"ref": "e3"})),
            ("type_text", json!({"ref": "e1", "text": "hi"})),
        ] {
            assert_eq!(c.call(tool, &args), Err(in_use("TextEdit")), "{tool}");
        }
        assert_eq!(acted(&fake), vec![], "nothing reached the user's app");
        // Once they're away, it's the agent's to work in.
        let away = Recording {
            idle: Some(Duration::from_secs(600)),
            ..fake.clone()
        };
        c.desktop = Box::new(away.clone());
        assert!(c.call("press", &json!({"ref": "e3"})).is_ok());
    }

    #[test]
    fn wait_answers_with_the_fresh_elements_when_text_or_an_element_shows_or_goes() {
        let (fake, mut c, _) = reading_the_form();
        // There already.
        let said = reply(c.call("wait", &json!({"text": "saved 2 MINUTES"})));
        assert!(said.starts_with("Found the text \"saved 2 MINUTES\" after 0.0 s.\n\nElements of Safari's window “Docs” (window_id 7)."), "{said}");
        assert!(
            said.contains("- button \"Save\" [ref=e3]"),
            "the outline, with the refs as they were: {said}"
        );
        // Shows a few readings later.
        *fake.shows_later.borrow_mut() = Some((
            3,
            control("sheet", "Save as", 20, (100.0, 100.0, 400.0, 300.0)),
        ));
        let said = reply(c.call("wait", &json!({"element": "sheet"})));
        assert!(
            said.starts_with("Found an element matching \"sheet\" after"),
            "{said}"
        );
        assert!(said.contains("- sheet \"Save as\" [ref=e7]"), "{said}");
        // Goes: here it never does, and the wait gives up, with what there is instead.
        let err = c
            .call(
                "wait",
                &json!({"element": "sheet", "gone": true, "timeout_ms": 20}),
            )
            .unwrap_err();
        assert!(
            err.starts_with("Waited 0 s, and an element matching \"sheet\" is still there.\n\nElements of Safari's window"),
            "{err}"
        );
        fake.redraw(|roots| roots[0].children.truncate(7));
        assert!(
            reply(c.call("wait", &json!({"element": "sheet", "gone": true})))
                .starts_with("Gone: an element matching \"sheet\" after")
        );
        let err = c
            .call("wait", &json!({"text": "Never", "timeout_ms": 0}))
            .unwrap_err();
        assert!(
            err.starts_with("Waited 0 s, and the text \"Never\" never showed."),
            "{err}"
        );
        // A time alone is still just a pause.
        assert_eq!(
            c.call("wait", &json!({"ms": 0})),
            Ok(vec![text("Waited 0 ms.")])
        );
        let refused = |c: &mut Computer, args: Value| c.call("wait", &args).unwrap_err();
        assert_eq!(
            refused(&mut c, json!({"text": "a", "element": "b"})),
            "Give text or element, not both."
        );
        // A longer timeout is the longest there is, not a refusal.
        assert!(
            reply(c.call("wait", &json!({"text": "a", "timeout_ms": 90_000})))
                .starts_with("Found the text \"a\"")
        );
        // An app too busy to answer has said nothing either way: it's asked again, and only
        // when the time is up is its silence the answer.
        *fake.busy.borrow_mut() = 3;
        assert!(reply(c.call("wait", &json!({"text": "Saved"}))).starts_with("Found the text"));
        *fake.busy.borrow_mut() = 1000;
        assert_eq!(
            c.call("wait", &json!({"text": "Saved", "timeout_ms": 5})),
            Err("Safari didn't answer when asked for its elements.".into())
        );
        *fake.busy.borrow_mut() = 0;
        // A reading that stopped early can show that something is there, never that it's gone.
        let mut cut = fake.clone();
        cut.cut = Some("its app was slow to answer");
        c.desktop = Box::new(cut);
        assert!(reply(c.call("wait", &json!({"text": "Saved"}))).starts_with("Found the text"));
        let err = c
            .call(
                "wait",
                &json!({"element": "sheet", "gone": true, "timeout_ms": 5}),
            )
            .unwrap_err();
        assert!(
            err.starts_with("Waited 0 s, and an element matching \"sheet\" wasn't in what could be read, but the window couldn't be read to its end, so whether it has gone isn't known."),
            "{err}"
        );
        assert_eq!(acted(&fake), vec![], "waiting only reads");
    }

    #[test]
    fn in_front_elements_are_of_the_window_in_front_in_full_screen_pixels() {
        // Safari in front at (400, 100); the screenshot is of the whole screen, a point a pixel.
        let mut fake = behind_the_users().with_elements(form());
        if let Ok(ws) = &mut fake.windows {
            ws.remove(0);
        }
        let mut c = on(&fake);
        let read = reply(c.call("elements", &json!({})));
        assert!(
            read.starts_with("Elements of Safari's window “Docs”, the one in front. frame=x,y,width,height in pixels of the full-screen screenshot."),
            "{read}"
        );
        assert!(
            read.contains("button \"Save\" [ref=e3] [frame=1100,660,80,24]"),
            "{read}"
        );
        // press is the element's own action; click by ref is the real pointer at its centre;
        // type_text by ref asks for the focus, then types with the real keyboard.
        reply(c.call("press", &json!({"ref": "e2"})));
        assert_eq!(
            reply(c.call("click", &json!({"ref": "e3"}))),
            "Clicked button \"Save\" at its centre (1140, 672)."
        );
        assert_eq!(
            reply(c.call("type_text", &json!({"ref": "e1", "text": "hi"}))),
            "Typed 2 characters into text field \"Name\", but it reads as it did before (\"Ada\"): the text may not have reached it. It wasn't typed again: look (elements, or a screenshot) before retrying."
        );
        assert_eq!(
            acted(&fake),
            vec![
                Event::Perform {
                    window: 7,
                    identity: 2,
                    action: Action::Press
                },
                Event::Click {
                    x: 1140.0,
                    y: 672.0,
                    button: Button::Left,
                    count: 1
                },
                Event::Focus {
                    window: 7,
                    identity: 1
                },
                Event::Type("hi".into()),
            ]
        );
        // Another window in front since: the refs aren't its.
        let mut other = fake.clone();
        if let Ok(ws) = &mut other.windows {
            ws.insert(0, window("Notes", 0.0, 0.0, 700.0, 900.0));
        }
        c.desktop = Box::new(other);
        assert!(
            c.call("press", &json!({"ref": "e3"}))
                .unwrap_err()
                .starts_with("Ref e3 is from another window's elements; Notes's window is the one in front now.")
        );
        // Trek in front: its elements aren't read.
        let trek = Recording {
            windows: Ok(vec![window("Trek", 0.0, 0.0, 800.0, 900.0)]),
            ..Recording::new().with_elements(form())
        };
        assert_eq!(
            on(&trek).call("elements", &json!({})),
            Err(OWN_WINDOW.to_string())
        );
        // A window over the element would take the click: refused.
        let mut covered = fake.clone();
        covered.key_window = Some(Ok(covered.windows.clone().unwrap().first().cloned()));
        if let Ok(ws) = &mut covered.windows {
            ws.insert(0, window("Notes", 1000.0, 600.0, 400.0, 300.0));
        }
        let mut c = on(&covered);
        reply(c.call("elements", &json!({})));
        assert_eq!(
            c.call("click", &json!({"ref": "e3"})),
            Err("Another window covers button \"Save\" now, so the click would land there. Nothing was done.".into())
        );
    }

    /// Safari in front at (400, 100), reading as the form.
    fn the_form_in_front() -> Recording {
        let mut fake = behind_the_users().with_elements(form());
        if let Ok(ws) = &mut fake.windows {
            ws.remove(0);
        }
        fake
    }

    #[test]
    fn a_field_that_wont_take_the_focus_is_given_the_text_as_its_value_where_it_can_be() {
        // Its fields take the focus neither when asked nor when clicked; the platform can add to
        // a value through accessibility (as Windows' Value pattern does).
        let mut fake = the_form_in_front();
        fake.focuses = false;
        fake.adds_text = true;
        let mut c = on(&fake);
        reply(c.call("elements", &json!({})));
        assert_eq!(
            reply(c.call("type_text", &json!({"ref": "e1", "text": " Lovelace"}))),
            "Added 9 characters to text field \"Name\" through accessibility, after what it held (it didn't take the keyboard focus, so no key was sent); it now reads \"Ada Lovelace\"."
        );
        // Asked for the focus, clicked in as a person would, then given the text: nothing typed.
        assert_eq!(
            acted(&fake),
            vec![
                Event::Focus {
                    window: 7,
                    identity: 1
                },
                Event::Click {
                    x: 520.0,
                    y: 151.0,
                    button: Button::Left,
                    count: 1
                },
            ]
        );
        let added = |fake: &Recording| {
            fake.events()
                .into_iter()
                .filter(|e| matches!(e, Event::AddText { .. }))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            added(&fake),
            vec![Event::AddText {
                window: 7,
                identity: 1,
                text: " Lovelace".into()
            }]
        );
        // Never a secure field's, nor text with a Return or a Tab in it (typing would press
        // them): refused as before, with nothing typed or added.
        for (r, text) in [("e5", "hunter2"), ("e1", "Ada\n"), ("e1", "a\tb")] {
            let err = c
                .call("type_text", &json!({"ref": r, "text": text}))
                .unwrap_err();
            assert!(
                err.starts_with("text field") && err.contains("didn't take the keyboard focus"),
                "{err}"
            );
        }
        assert_eq!(added(&fake).len(), 1);
        // A field that does take the focus is typed into, as ever.
        let mut typed = the_form_in_front();
        typed.adds_text = true;
        let mut c = on(&typed);
        reply(c.call("elements", &json!({})));
        assert!(
            reply(c.call("type_text", &json!({"ref": "e1", "text": "x"})))
                .starts_with("Typed 1 characters into")
        );
        assert!(added(&typed).is_empty());
    }

    #[test]
    fn an_element_scrolled_out_of_view_is_scrolled_into_view_for_its_click_where_it_can_be() {
        // "Far down" is below the window (y 900 of 600); asked, it scrolls itself up to y 500.
        let mut fake = the_form_in_front();
        fake.reveals = Some(Frame {
            x: 20.0,
            y: 500.0,
            w: 80.0,
            h: 24.0,
        });
        let mut c = on(&fake);
        reply(c.call("elements", &json!({})));
        assert_eq!(
            reply(c.call("click", &json!({"ref": "e6"}))),
            "Clicked button \"Far down\" at its centre (460, 612) (scrolled into view first)."
        );
        assert_eq!(
            acted(&fake),
            vec![Event::Click {
                x: 460.0,
                y: 612.0,
                button: Button::Left,
                count: 1
            }]
        );
        assert!(fake.events().contains(&Event::Reveal {
            window: 7,
            identity: 6
        }));
        // One in view isn't asked to move.
        reply(c.call("click", &json!({"ref": "e3"})));
        let reveals = fake
            .events()
            .into_iter()
            .filter(|e| matches!(e, Event::Reveal { .. }))
            .count();
        assert_eq!(reveals, 1);
    }

    /// The real desktop's elements, of a window of the test's own taken to be the one in front.
    /// Input is recorded, never sent, and nothing is given the focus (that could bring the
    /// window in front of the user's): nothing reaches the user's windows.
    #[cfg(windows)]
    struct OwnWindow {
        real: desktop::Native,
        window: WindowInfo,
        sent: std::rc::Rc<std::cell::RefCell<Vec<String>>>,
    }

    #[cfg(windows)]
    impl OwnWindow {
        fn sent(&self, what: String) -> Result<(), String> {
            self.sent.borrow_mut().push(what);
            Ok(())
        }
    }

    #[cfg(windows)]
    impl Desktop for OwnWindow {
        fn may_post_input(&self) -> bool {
            true
        }
        fn display(&self) -> Display {
            self.real.display()
        }
        fn windows(&self) -> Result<Vec<WindowInfo>, String> {
            Ok(vec![self.window.clone()])
        }
        fn key_window(&self) -> Result<Option<WindowInfo>, String> {
            Ok(Some(self.window.clone()))
        }
        fn capture(
            &self,
            _region: Option<desktop::Rect>,
            _max_side: u32,
        ) -> Result<desktop::Capture, String> {
            Err("No pictures of the user's screen in tests.".into())
        }
        fn move_to(&self, x: f64, y: f64) -> Result<(), String> {
            self.sent(format!("move {x},{y}"))
        }
        fn click(&self, x: f64, y: f64, _button: Button, count: u32) -> Result<(), String> {
            self.sent(format!("click {x},{y} x{count}"))
        }
        fn drag(&self, from: (f64, f64), to: (f64, f64)) -> Result<(), String> {
            self.sent(format!("drag {from:?} {to:?}"))
        }
        fn scroll(&self, x: f64, y: f64, dx: i32, dy: i32) -> Result<(), String> {
            self.sent(format!("scroll {x},{y} {dx},{dy}"))
        }
        fn type_text(&self, text: &str) -> Result<(), String> {
            self.sent(format!("type {text}"))
        }
        fn key(&self, combo: &keys::Combo) -> Result<(), String> {
            self.sent(format!("key {combo:?}"))
        }
        fn open_app(&self, name: &str) -> Result<(), String> {
            self.sent(format!("open {name}"))
        }
        fn has_elements(&self) -> bool {
            self.real.has_elements()
        }
        fn elements(&self, w: &WindowInfo, r: &Reading) -> Result<desktop::Elements, String> {
            self.real.elements(w, r)
        }
        fn element_at(&self, w: &WindowInfo, place: &[usize]) -> Result<Option<Node>, String> {
            self.real.element_at(w, place)
        }
        fn perform(&self, w: &WindowInfo, id: u64, action: Action) -> Result<Performed, String> {
            self.real.perform(w, id, action)
        }
        fn focus(&self, _w: &WindowInfo, _identity: u64) -> Result<bool, String> {
            Ok(false)
        }
        fn add_text(&self, w: &WindowInfo, identity: u64, text: &str) -> Result<(), String> {
            self.real.add_text(w, identity, text)
        }
        fn reveal(&self, w: &WindowInfo, identity: u64) -> Result<bool, String> {
            self.real.reveal(w, identity)
        }
    }

    /// The ref on the outline's line that holds `what`.
    #[cfg(windows)]
    fn ref_in(outline: &str, what: &str) -> String {
        outline
            .lines()
            .find(|l| l.contains(what))
            .and_then(|l| l.split("[ref=").nth(1))
            .and_then(|r| r.split(']').next())
            .unwrap_or_else(|| panic!("no ref for {what} in {outline}"))
            .to_string()
    }

    /// On Windows the tools work a real window by its elements, through UI Automation, as they
    /// work a Mac's: a window of the test's own (never the user's), read, pressed, typed into
    /// and waited on, with nothing sent to the real pointer or keyboard.
    #[cfg(windows)]
    #[test]
    fn on_windows_a_real_window_is_worked_by_its_elements() {
        let real = desktop::Native::default();
        let window = desktop::TestWindow::open("Trek computer test");
        let sent = std::rc::Rc::default();
        let mut c = Computer {
            desktop: Box::new(OwnWindow {
                real,
                window: window.info.clone(),
                sent: std::rc::Rc::clone(&sent),
            }),
            last: None,
            ..on(&Recording::new())
        };
        // The tools are the Mac's in front: elements and press, with click, type_text and wait
        // taking a ref or a condition. trek-mcp's own desktop here offers the same.
        let names = |c: &Computer| c.tools().iter().map(|t| t.name).collect::<Vec<_>>();
        assert_eq!(
            names(&c),
            [
                "screenshot",
                "click",
                "move_mouse",
                "drag",
                "scroll",
                "type_text",
                "key",
                "open_app",
                "zoom",
                "list_windows",
                "wait",
                "elements",
                "press"
            ]
        );
        assert_eq!(names(&Computer::default()), names(&c));
        let read = reply(c.call("elements", &json!({})));
        eprintln!("{read}");
        assert!(
            read.starts_with(&format!(
                "Elements of {}'s window “Trek computer test”, the one in front.",
                window.info.owner
            )),
            "{read}"
        );
        let name = ref_in(&read, "text field \"Name:\"");
        let remember = ref_in(&read, "checkbox \"Remember me\"");
        let hello = ref_in(&read, "button \"Say hello\"");
        assert_eq!(
            reply(c.call("press", &json!({"ref": remember}))),
            "Pressed checkbox \"Remember me\" by its own accessibility action: no pointer or key was sent. It's now checked."
        );
        assert_eq!(
            reply(c.call("type_text", &json!({"ref": name, "text": " Lovelace"}))),
            "Added 9 characters to text field \"Name:\" through accessibility, after what it held (it didn't take the keyboard focus, so no key was sent); it now reads \"Ada Lovelace\"."
        );
        assert_eq!(
            reply(c.call("press", &json!({"ref": hello}))),
            "Pressed button \"Say hello\" by its own accessibility action: no pointer or key was sent."
        );
        let said = reply(c.call(
            "wait",
            &json!({"text": "Hello, Ada Lovelace!", "timeout_ms": 5000}),
        ));
        eprintln!("{said}");
        assert!(
            said.starts_with("Found the text \"Hello, Ada Lovelace!\" after"),
            "{said}"
        );
        assert!(
            said.contains("- text \"Hello, Ada Lovelace!\" [frame="),
            "{said}"
        );
        // What was read at first keeps its refs.
        assert!(
            said.contains(&format!("- button \"Say hello\" [ref={hello}]")),
            "{said}"
        );
        // Its menus, read with menu_bar as the Mac's are, and an item pressed by its ref: no
        // menu opens.
        let menus = reply(c.call("elements", &json!({"menu_bar": true, "filter": "greet"})));
        let greet = ref_in(&menus, "- menu item \"Greet\"");
        assert_eq!(
            reply(c.call("press", &json!({"ref": greet}))),
            "Pressed menu item \"Greet\" by its own accessibility action: no pointer or key was sent."
        );
        assert!(
            reply(c.call(
                "wait",
                &json!({"text": "Greeted from the menu", "timeout_ms": 5000}),
            ))
            .starts_with("Found the text")
        );
        // Nothing reached the real pointer or keyboard: the one click (in the field, for the
        // focus) was only recorded.
        let sent = sent.borrow();
        assert!(sent.len() == 1 && sent[0].starts_with("click "), "{sent:?}");
    }
}
