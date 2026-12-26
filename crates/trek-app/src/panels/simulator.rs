//! iOS Simulator: a live mirror of a booted simulator with touch, typing and hardware buttons.
//!
//! With AXe installed, a resident helper (panels/simhid.rs) streams the framebuffer at up to 30 fps
//! and delivers touches, keys and buttons over one open HID session. Without it (or while the
//! helper is being built), frames come from `simctl io screenshot` and input from the AXe CLI.
//!
//! It follows an agent's test runs too: a `sim_test` run live, from the log the simulator server
//! writes as it goes (`runs_dir`), and an `xcodebuild test` the agent ran in a shell from its
//! output once the call returns. Each test shows with its mark (`trek_ipc::simtest`).

use crate::fluent;
use crate::scale::{radius, text, to_rems};
use crate::workspace::{Route, Workspace, WorkspaceEvent};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Selectable as _, Sizable as _,
    StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::Value;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use trek_i18n::{Said, said, t};

use super::simhid::{LinkEvent, SimLink};
use crate::assets::Lucide;

/// Adding, renaming, duplicating, erasing and deleting simulators (the device menu's sheets).
#[cfg(target_os = "macos")]
mod devices;

/// Mirror cadence while the screen is changing and once it has settled. One `simctl` screenshot
/// takes ~0.35 s end to end, so while active two captures overlap (staggered) for ~5–6 fps;
/// once settled it's one at a time.
const FAST_FRAME: Duration = Duration::from_millis(125);
const IDLE_FRAME: Duration = Duration::from_millis(500);
const MAX_IN_FLIGHT: u32 = 2;
/// Unchanged frames in a row before dropping to the idle cadence.
const SETTLE_AFTER: u32 = 12;
const TICK: Duration = Duration::from_millis(40);
const DEVICE_REFRESH: Duration = Duration::from_secs(5);
const TYPE_DEBOUNCE: Duration = Duration::from_millis(220);
const SCROLL_DEBOUNCE: Duration = Duration::from_millis(140);
/// Pointer travel (window px) below which a press is a tap, not a swipe.
const TAP_SLOP: f32 = 6.;
const LONG_PRESS: Duration = Duration::from_millis(450);

/// How long a helper's passing error stays up.
const LINK_ERROR_FOR: Duration = Duration::from_secs(5);
/// How often AXe is looked for while the banner asks for it.
const AXE_LOOK: Duration = Duration::from_secs(3);
/// Where Homebrew is got, for a Mac without it (AXe installs with it).
const HOMEBREW: &str = "https://brew.sh";

/// Whether Homebrew is on this Mac: on the login PATH, or where its installer puts it (a PATH
/// read when Trek started doesn't have one installed since).
fn brew_installed() -> bool {
    trek_core::detect::which_now("brew").is_some()
        || ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"]
            .iter()
            .any(|p| Path::new(p).exists())
}

/// How often the folder of test run logs is looked at.
const RUNS_POLL: Duration = Duration::from_millis(250);
/// A run log untouched for longer isn't picked up (it's an old run's).
const RUN_FRESH: Duration = Duration::from_secs(600);

/// Where the simulator server's `sim_test` writes its run logs, for this panel to follow.
pub fn runs_dir() -> PathBuf {
    trek_core::paths::data_dir().join("sim-runs")
}

/// What an agent did to a simulator, as the workspace saw it in its tool calls.
#[derive(Debug, Clone, PartialEq)]
pub enum SimActivity {
    /// It drove one (Trek's simulator tools, `simctl`, AXe).
    Drove,
    /// Tool call `call` runs `xcodebuild test` in a shell.
    TestStarted { call: String, label: String },
    /// That call returned with its output.
    TestFinished {
        call: String,
        output: String,
        ok: bool,
    },
}

/// Where the test run on show comes from.
#[derive(Debug, Clone, PartialEq)]
enum RunSource {
    /// A `sim_test` run's log, read up to `offset`.
    Log { path: PathBuf, offset: u64 },
    /// A shell call's output, read once it returns.
    Call(String),
}

struct TestView {
    run: trek_ipc::simtest::TestRun,
    source: RunSource,
    started: Instant,
    ended: Option<Instant>,
    /// What's left of the log after its last full line.
    partial: String,
}

impl TestView {
    fn new(label: &str, source: RunSource) -> Self {
        Self {
            run: trek_ipc::simtest::TestRun::new(label),
            source,
            started: Instant::now(),
            ended: None,
            partial: String::new(),
        }
    }

    /// Read what the log gained since the last look; whether anything changed.
    fn read_log(&mut self) -> bool {
        use std::io::{Read as _, Seek as _};
        let RunSource::Log { path, offset } = &mut self.source else {
            return false;
        };
        let Ok(mut file) = std::fs::File::open(&*path) else {
            return false;
        };
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        if len <= *offset || file.seek(std::io::SeekFrom::Start(*offset)).is_err() {
            return false;
        }
        let mut buf = Vec::with_capacity((len - *offset) as usize);
        if file.read_to_end(&mut buf).is_err() {
            return false;
        }
        *offset += buf.len() as u64;
        self.partial.push_str(&String::from_utf8_lossy(&buf));
        let Some(cut) = self.partial.rfind('\n') else {
            return false;
        };
        let complete: String = self.partial.drain(..=cut).collect();
        for line in complete.lines() {
            if trek_ipc::simtest::RunHeader::parse(line).is_some() {
                continue;
            }
            if let Some(code) = trek_ipc::simtest::footer_code(line) {
                self.run.finish(code == 0);
                self.ended = Some(Instant::now());
                continue;
            }
            self.run.feed(line);
        }
        true
    }
}

/// The newest run log in `dir` written to lately.
fn newest_run_log(dir: &Path) -> Option<PathBuf> {
    let newest = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "log"))
        .filter(|e| {
            e.metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().is_ok_and(|d| d < RUN_FRESH))
        })
        .max_by_key(|e| e.file_name())?
        .path();
    Some(newest)
}

/// A run log's header (its first line, read alone: the log can be long).
fn run_header(path: &Path) -> Option<trek_ipc::simtest::RunHeader> {
    use std::io::BufRead as _;
    let mut first = String::new();
    std::io::BufReader::new(std::fs::File::open(path).ok()?)
        .read_line(&mut first)
        .ok()?;
    trek_ipc::simtest::RunHeader::parse(&first)
}

// ---------------------------------------------------------------------------------------------
// simctl / AXe plumbing (all of it runs on background threads)

#[derive(Clone, Debug, PartialEq)]
struct Device {
    name: String,
    udid: String,
    runtime: String,
    state: String,
    device_type: String,
}

/// The kinds of device a simulator can be, in the order the device menu groups them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Family {
    IPhone,
    IPad,
    Watch,
    Tv,
    Vision,
}

impl Family {
    const ALL: [Family; 5] = [
        Family::IPhone,
        Family::IPad,
        Family::Watch,
        Family::Tv,
        Family::Vision,
    ];

    fn label(self) -> &'static str {
        match self {
            Family::IPhone => "iPhone",
            Family::IPad => "iPad",
            Family::Watch => "Apple Watch",
            Family::Tv => "Apple TV",
            Family::Vision => "Apple Vision",
        }
    }

    fn icon(self) -> Icon {
        Icon::new(match self {
            Family::IPhone => Lucide::Smartphone,
            Family::IPad => Lucide::Tablet,
            Family::Watch => Lucide::Watch,
            Family::Tv => Lucide::Tv,
            Family::Vision => Lucide::Glasses,
        })
    }
}

/// The family of a device on `runtime` (as `pretty_runtime` writes it, "watchOS 12.0"), iOS's
/// split by device type. `None` for an OS this tool doesn't show.
fn runtime_family(runtime: &str, device_type: &str, name: &str) -> Option<Family> {
    let os = runtime.split(' ').next().unwrap_or_default();
    Some(match os {
        "iOS" if name.starts_with("iPad") || device_type.contains(".iPad") => Family::IPad,
        "iOS" => Family::IPhone,
        "watchOS" => Family::Watch,
        "tvOS" => Family::Tv,
        "visionOS" | "xrOS" => Family::Vision,
        _ => return None,
    })
}

impl Device {
    fn booted(&self) -> bool {
        self.state == "Booted"
    }

    fn family(&self) -> Family {
        runtime_family(&self.runtime, &self.device_type, &self.name).unwrap_or(Family::IPhone)
    }

    fn is_ipad(&self) -> bool {
        self.family() == Family::IPad
    }

    fn icon(&self) -> Icon {
        self.family().icon()
    }
}

/// What a device is doing, meanwhile neither usable nor to be changed.
// Only a Mac's sheets rename, erase, duplicate and delete.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Doing {
    Booting,
    ShuttingDown,
    Renaming,
    Erasing,
    Duplicating,
    Deleting,
}

impl Doing {
    fn text(self) -> String {
        match self {
            Doing::Booting => t!("simulator-booting"),
            Doing::ShuttingDown => t!("simulator-shutting-down"),
            Doing::Renaming => t!("simulator-renaming"),
            Doing::Erasing => t!("simulator-erasing"),
            Doing::Duplicating => t!("simulator-duplicating"),
            Doing::Deleting => t!("simulator-deleting"),
        }
    }

    /// What takes the place of `device`'s screen while it boots, or is shut down for a while to
    /// be erased or copied.
    fn in_place(self, device: &str) -> Option<String> {
        match self {
            Doing::Booting => Some(t!("simulator-booting-device", device = device)),
            Doing::Erasing => Some(t!("simulator-erasing-device", device = device)),
            Doing::Duplicating => Some(t!("simulator-duplicating-device", device = device)),
            Doing::ShuttingDown | Doing::Renaming | Doing::Deleting => None,
        }
    }
}

/// A header action in flight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Busy {
    Appearance,
    Screenshot,
    OpenUrl,
    Install,
}

impl Busy {
    fn failed(self, e: &Said) -> String {
        let e = e.shown();
        match self {
            Busy::Appearance => t!("simulator-appearance-failed", e = e),
            Busy::Screenshot => t!("android-screenshot-failed", e = e),
            Busy::OpenUrl => t!("simulator-url-failed", e = e),
            Busy::Install => t!("simulator-install-error", e = e),
        }
    }
}

/// `simctl` itself (resolved once through xcrun so each frame skips the lookup).
fn simctl() -> Command {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    let path = PATH.get_or_init(|| {
        let out = Command::new("/usr/bin/xcrun")
            .args(["--find", "simctl"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        let p = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
        (out.status.success() && p.is_file()).then_some(p)
    });
    let mut cmd = match path {
        Some(p) => trek_core::procs::command(p),
        None => {
            let mut c = Command::new("/usr/bin/xcrun");
            c.arg("simctl");
            c
        }
    };
    cmd.stdin(Stdio::null());
    cmd
}

/// What the tool says when simctl couldn't list the simulators: with no Xcode (only the command
/// line tools, or nothing), what to install, rather than xcrun's own words.
fn list_problem(error: impl Into<Said>) -> String {
    let error = error.into();
    // Its English, whatever language it shows in.
    let lower = error.to_lowercase();
    let no_xcode = [
        "unable to find utility",
        "not a developer tool",
        "xcode-select",
        "requires xcode",
        "is xcode installed",
    ]
    .iter()
    .any(|said| lower.contains(said));
    if no_xcode {
        t!("simulator-no-xcode")
    } else {
        t!("simulator-list-failed", e = error.shown())
    }
}

/// The useful line of a simctl / AXe failure.
fn clean_error(stderr: &[u8], fallback: impl Into<Said>) -> Said {
    let text = String::from_utf8_lossy(stderr);
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let Some(line) = lines
        .iter()
        .find(|l| {
            !l.starts_with("An error was encountered")
                && !l.starts_with("Underlying error")
                && !l.starts_with("Detected file type")
        })
        .or(lines.first())
    else {
        return fallback.into();
    };
    let mut line = line.trim_start_matches("Error: ").to_string();
    if line.chars().count() > 220 {
        line = line.chars().take(220).collect::<String>() + "…";
    }
    line.into()
}

fn run_simctl(args: &[&str]) -> Result<String, Said> {
    let out = simctl()
        .args(args)
        .output()
        .map_err(|e| said!("simulator-simctl-not-run", e = e.to_string()))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        Err(clean_error(
            &out.stderr,
            said!(
                "simulator-simctl-failed",
                command = args.first().copied().unwrap_or_default()
            ),
        ))
    }
}

/// "com.apple.CoreSimulator.SimRuntime.iOS-27-0" → "iOS 27.0" (same as trek-mcp's simulator
/// tools); visionOS's runtimes are still "xrOS" to simctl.
fn pretty_runtime(id: &str) -> String {
    let tail = id.rsplit('.').next().unwrap_or(id);
    match tail.split_once('-') {
        Some(("xrOS", ver)) => format!("visionOS {}", ver.replace('-', ".")),
        Some((os, ver)) => format!("{os} {}", ver.replace('-', ".")),
        None => tail.to_string(),
    }
}

fn version_key(runtime: &str) -> Vec<u32> {
    runtime
        .split_once(' ')
        .map(|(_, v)| v)
        .unwrap_or("")
        .split('.')
        .filter_map(|p| p.parse().ok())
        .collect()
}

/// The simulators Xcode knows (iPhone, iPad, Apple Watch, Apple TV, Vision), newest runtime
/// first, then by name; and how many are unavailable (their runtime is gone), which "Delete
/// unavailable devices" clears.
fn parse_devices(json_text: &str) -> Result<(Vec<Device>, usize), Said> {
    let v: Value = serde_json::from_str(json_text)
        .map_err(|e| said!("simulator-simctl-unexpected", e = e.to_string()))?;
    let mut out = Vec::new();
    let mut unavailable = 0;
    for (runtime, list) in v
        .get("devices")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let runtime = pretty_runtime(runtime);
        for d in list.as_array().into_iter().flatten() {
            if d.get("isAvailable").and_then(Value::as_bool) == Some(false) {
                unavailable += 1;
                continue;
            }
            let s = |k: &str| {
                d.get(k)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            let device = Device {
                name: s("name"),
                udid: s("udid"),
                runtime: runtime.clone(),
                state: s("state"),
                device_type: s("deviceTypeIdentifier"),
            };
            if runtime_family(&device.runtime, &device.device_type, &device.name).is_some() {
                out.push(device);
            }
        }
    }
    out.sort_by(|a, b| {
        version_key(&b.runtime)
            .cmp(&version_key(&a.runtime))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok((out, unavailable))
}

fn list_devices() -> Result<(Vec<Device>, usize), Said> {
    parse_devices(&run_simctl(&["list", "devices", "-j"])?)
}

/// Screen scale (points → pixels) for a device type, from its CoreSimulator profile.
/// Mirrors `Simulator::screen_scale` in crates/trek-mcp/src/simulator.rs.
fn screen_scale(device_type: &str) -> Option<f64> {
    let types: Value =
        serde_json::from_str(&run_simctl(&["list", "devicetypes", "-j"]).ok()?).ok()?;
    let bundle = types
        .get("devicetypes")?
        .as_array()?
        .iter()
        .find(|t| t.get("identifier").and_then(Value::as_str) == Some(device_type))?
        .get("bundlePath")?
        .as_str()?
        .to_string();
    let res = PathBuf::from(bundle).join("Contents/Resources");
    let attempts = [
        (
            "capabilities.plist",
            "capabilities.ScreenDimensionsCapability.main-screen-scale",
        ),
        ("profile.plist", "mainScreenScale"),
    ];
    attempts.iter().find_map(|(file, key)| {
        let path = res.join(file);
        let out = Command::new("/usr/bin/plutil")
            .args(["-extract", key, "raw", "-o", "-"])
            .arg(&path)
            .stdin(Stdio::null())
            .output()
            .ok()?;
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|s| *s >= 1.0 && out.status.success())
    })
}

/// `Some(true)` dark, `Some(false)` light, `None` when the runtime can't switch.
fn read_appearance(udid: &str) -> Option<bool> {
    match run_simctl(&["ui", udid, "appearance"]).ok()?.trim() {
        "dark" => Some(true),
        "light" => Some(false),
        _ => None,
    }
}

struct Frame {
    udid: String,
    /// Hash of the encoded bytes, so an unchanged screen isn't decoded again.
    id: u64,
    image: Arc<RenderImage>,
    width: f32,
    height: f32,
}

/// One mirror frame, decoded here rather than on the UI thread. JPEG because simctl encodes it
/// faster than PNG; it goes through a temp file since this simctl writes `-` as a file name.
fn grab_frame(
    udid: &str,
    seq: u64,
    prev: Option<u64>,
    renderer: SvgRenderer,
) -> Result<Option<Frame>, Said> {
    let path = std::env::temp_dir().join(format!("trek-sim-{}-{seq}.jpg", std::process::id()));
    let out = simctl()
        .args(["io", udid, "screenshot", "--type=jpeg"])
        .arg(&path)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| {
            said!(
                "simulator-program-not-run",
                program = "simctl",
                e = e.to_string()
            )
        })?;
    let bytes = std::fs::read(&path).unwrap_or_default();
    let _ = std::fs::remove_file(&path);
    if !out.status.success() || bytes.is_empty() {
        return Err(clean_error(&out.stderr, said!("simulator-no-frame")));
    }
    let image = Image::from_bytes(ImageFormat::Jpeg, bytes);
    let id = image.id();
    if prev == Some(id) {
        return Ok(None);
    }
    let decoded = image
        .to_image_data(renderer)
        .map_err(|e| said!("simulator-frame-undecoded", e = e.to_string()))?;
    let size = decoded.size(0);
    Ok(Some(Frame {
        udid: udid.to_string(),
        id,
        image: decoded,
        width: size.width.0 as f32,
        height: size.height.0 as f32,
    }))
}

struct AxeJob {
    bin: PathBuf,
    args: Vec<String>,
    stdin: Option<String>,
}

fn run_axe(job: &AxeJob) -> Result<(), Said> {
    use std::io::Write as _;
    let mut child = trek_core::procs::command(&job.bin)
        .args(&job.args)
        .stdin(if job.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            said!(
                "simulator-program-not-run",
                program = "AXe",
                e = e.to_string()
            )
        })?;
    if let (Some(text), Some(mut pipe)) = (&job.stdin, child.stdin.take()) {
        let _ = pipe.write_all(text.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|e| said!("simulator-axe-failed", e = e.to_string()))?;
    if out.status.success() {
        Ok(())
    } else {
        let what = job.args.first().map(String::as_str).unwrap_or("command");
        Err(said!(
            "simulator-axe-command-failed",
            command = what,
            e = clean_error(&out.stderr, said!("simulator-axe-no-reason"))
        ))
    }
}

fn coord(v: f64) -> String {
    format!("{:.1}", v.max(0.0))
}

/// "apple.com" → https://apple.com, "localhost:3000" → http://…; deep links (myapp://, tel:) pass through.
fn normalize_url(input: &str) -> String {
    let t = input.trim();
    const BARE: &[&str] = &["tel:", "sms:", "mailto:", "facetime:", "maps:", "data:"];
    if t.contains("://") || BARE.iter().any(|p| t.starts_with(p)) {
        t.to_string()
    } else if t.starts_with("localhost") || t.starts_with("127.0.0.1") {
        format!("http://{t}")
    } else {
        format!("https://{t}")
    }
}

/// `devices` in groups of one runtime each, in the order they come.
fn by_runtime(devices: &[Device]) -> Vec<(&str, Vec<&Device>)> {
    let mut groups: Vec<(&str, Vec<&Device>)> = vec![];
    for d in devices {
        match groups.iter_mut().find(|(r, _)| *r == d.runtime) {
            Some((_, list)) => list.push(d),
            None => groups.push((&d.runtime, vec![d])),
        }
    }
    groups
}

/// How long after a launch the app is looked for again: one that crashes at launch has gone.
const CRASH_LOOK: Duration = Duration::from_millis(1500);

/// The process `simctl launch` started, from what it says ("dev.trek.App: 4242").
fn launched_pid(out: &str) -> Option<u32> {
    out.trim().rsplit(':').next()?.trim().parse().ok()
}

/// Whether process `pid` still runs (a simulator's apps are this Mac's processes).
fn running(pid: u32) -> bool {
    Command::new("/bin/kill")
        .args(["-0", &pid.to_string()])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn bundle_id(app: &Path) -> Option<String> {
    let plist = app.join("Info.plist");
    let out = Command::new("/usr/bin/plutil")
        .args(["-extract", "CFBundleIdentifier", "raw", "-o", "-"])
        .arg(&plist)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !id.is_empty()).then_some(id)
}

// ---------------------------------------------------------------------------------------------
// Layout of the mirrored screen inside the panel

#[derive(Clone, Copy)]
struct ScreenLayout {
    /// The screen image, relative to the mirror area.
    screen: Bounds<Pixels>,
    bezel: Pixels,
    radius: Pixels,
}

/// Fit the screen plus a thin bezel into `area`, keeping the aspect ratio and never growing past
/// the device's size in points.
fn fit(area: Size<Pixels>, w: f32, h: f32, max_w: f32, ipad: bool) -> Option<ScreenLayout> {
    let margin = 20.;
    let (aw, ah) = (
        area.width.as_f32() - 2. * margin,
        area.height.as_f32() - 2. * margin,
    );
    if aw < 60. || ah < 60. || w < 1. || h < 1. {
        return None;
    }
    let k = if ipad { 0.025 } else { 0.035 };
    let s = (aw / (w * (1. + 2. * k)))
        .min(ah / (h + 2. * k * w))
        .min(max_w / w);
    let (sw, sh) = (w * s, h * s);
    let x = (area.width.as_f32() - sw) / 2.;
    let y = (area.height.as_f32() - sh) / 2.;
    let corner = if ipad { 0.03 } else { 0.125 };
    Some(ScreenLayout {
        screen: Bounds {
            origin: point(px(x), px(y)),
            size: size(px(sw), px(sh)),
        },
        bezel: px(k * sw),
        radius: px(corner * sw.min(sh)),
    })
}

/// A window position over the mirrored screen → device points, clamped to the screen.
fn window_to_points(
    screen: Bounds<Pixels>,
    per_px: f64,
    pts: Size<f64>,
    p: Point<Pixels>,
) -> (f64, f64) {
    let x = ((p.x - screen.origin.x).as_f32() as f64 * per_px).clamp(0.0, pts.width);
    let y = ((p.y - screen.origin.y).as_f32() as f64 * per_px).clamp(0.0, pts.height);
    (x, y)
}

struct Gesture {
    start: Point<Pixels>,
    last: Point<Pixels>,
    at: Instant,
}

// ---------------------------------------------------------------------------------------------

pub struct SimulatorPanel {
    workspace: Entity<Workspace>,
    devices: Vec<Device>,
    /// First device listing has come back.
    listed: bool,
    listing: bool,
    last_list: Option<Instant>,
    list_error: Option<Said>,
    selected: Option<String>,
    /// What the devices that can't be used meanwhile are doing, by UDID.
    pending: HashMap<String, Doing>,
    busy: Option<Busy>,
    error: Option<SharedString>,
    axe: Option<PathBuf>,
    axe_checking: bool,
    /// When AXe was last looked for: again every few seconds while the banner asks for it, so
    /// it goes once the install in the terminal is done.
    axe_checked: Option<Instant>,
    /// Homebrew is on this Mac (AXe installs with it); `true` until looked at.
    brew: bool,
    /// Screen scale per device type (0 = unknown, use a heuristic).
    scales: HashMap<String, f64>,
    /// Appearance per UDID (`None` = not supported by the runtime).
    dark: HashMap<String, Option<bool>>,
    info_pending: HashSet<String>,
    visible: bool,
    frame: Option<Frame>,
    /// Replaced frames whose GPU textures still need releasing.
    stale: Vec<Arc<RenderImage>>,
    /// Screenshots running right now, the sequence number of the next one and of the frame on
    /// screen (an older capture finishing late is dropped).
    in_flight: u32,
    next_seq: u64,
    shown_seq: u64,
    last_capture: Instant,
    unchanged: u32,
    capture_error: Option<Said>,
    /// Mirror area bounds in window coordinates, recorded at prepaint.
    area: Rc<Cell<Bounds<Pixels>>>,
    gesture: Option<Gesture>,
    typed: String,
    type_flush: Option<Task<()>>,
    /// How many keys the user has typed here.
    keys: usize,
    scroll: Option<(Point<Pixels>, Point<Pixels>)>,
    scroll_flush: Option<Task<()>>,
    url_input: Entity<InputState>,
    url_open: bool,
    focus: FocusHandle,
    /// What had the keys before a click on the mirror took them: they go back there on Esc or a
    /// click outside the tool.
    keys_before: Option<FocusHandle>,
    axe_tx: async_channel::Sender<AxeJob>,
    /// The resident helper: its binary once built, the open link, and whether streaming is paused.
    helper: Option<Result<std::path::PathBuf, String>>,
    helper_building: bool,
    link: Option<Arc<SimLink>>,
    link_ready: bool,
    link_paused: bool,
    link_retry: Option<Instant>,
    _link_events: Option<Task<()>>,
    /// The test run on show, live or just finished.
    test: Option<TestView>,
    /// The test run the user put away (its log), so it doesn't come back.
    dismissed_log: Option<PathBuf>,
    last_runs_poll: Instant,
    /// An agent drove a simulator: show the one it booted once the list has it.
    follow_booted: bool,
    /// Device types and runtimes, unavailable devices, a runtime downloading: what the device
    /// menu's sheets work from.
    #[cfg(target_os = "macos")]
    manage: devices::Manage,
    _tasks: Vec<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl SimulatorPanel {
    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let url_input = cx.new(|cx| InputState::new(window, cx));
        let sub = cx.subscribe_in(
            &url_input,
            window,
            |this: &mut Self, _, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.open_url(window, cx);
                }
            },
        );

        // AXe calls run one at a time on their own thread, so taps and keystrokes keep their order.
        let (axe_tx, axe_rx) = async_channel::unbounded::<AxeJob>();
        let (err_tx, err_rx) = async_channel::unbounded::<Said>();
        let _ = std::thread::Builder::new()
            .name("trek-axe".into())
            .spawn(move || {
                while let Ok(job) = axe_rx.recv_blocking() {
                    if let Err(e) = run_axe(&job) {
                        let _ = err_tx.send_blocking(e);
                    }
                }
            });
        let errors = cx.spawn(async move |this, cx| {
            while let Ok(e) = err_rx.recv().await {
                if this
                    .update(cx, |this, cx| this.fail(e.shown().into_owned(), cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        // Frames left behind by a capture that outlived its process.
        cx.background_executor()
            .spawn(async move {
                let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
                    return;
                };
                for e in entries.flatten() {
                    let old = e
                        .metadata()
                        .and_then(|m| m.modified())
                        .is_ok_and(|t| t.elapsed().is_ok_and(|d| d > Duration::from_secs(60)));
                    if old && e.file_name().to_string_lossy().starts_with("trek-sim-") {
                        let _ = std::fs::remove_file(e.path());
                    }
                }
            })
            .detach();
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
            devices: vec![],
            listed: false,
            listing: false,
            last_list: None,
            list_error: None,
            selected: None,
            pending: HashMap::new(),
            busy: None,
            error: None,
            axe: None,
            axe_checking: false,
            axe_checked: None,
            brew: true,
            scales: HashMap::new(),
            dark: HashMap::new(),
            info_pending: HashSet::new(),
            visible: false,
            frame: None,
            stale: vec![],
            in_flight: 0,
            next_seq: 1,
            shown_seq: 0,
            last_capture: Instant::now(),
            unchanged: 0,
            capture_error: None,
            area: Rc::new(Cell::new(Bounds::default())),
            gesture: None,
            typed: String::new(),
            type_flush: None,
            keys: 0,
            scroll: None,
            scroll_flush: None,
            url_input,
            url_open: false,
            focus: cx.focus_handle(),
            keys_before: None,
            axe_tx,
            helper: None,
            helper_building: false,
            link: None,
            link_ready: false,
            link_paused: false,
            link_retry: None,
            _link_events: None,
            test: None,
            dismissed_log: None,
            last_runs_poll: Instant::now() - RUNS_POLL,
            follow_booted: false,
            #[cfg(target_os = "macos")]
            manage: Default::default(),
            _tasks: vec![errors, poll],
            _subscriptions: vec![sub],
        }
    }

    /// Called by the right panel when the tab is shown or hidden; polling only runs while shown.
    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        if visible {
            // Pick up AXe installed from the banner, and device changes made elsewhere.
            self.check_axe(cx);
            self.last_list = None;
            self.unchanged = 0;
            // What the device menu's "Add device…" offers, read ahead.
            #[cfg(target_os = "macos")]
            self.load_catalog(cx);
        }
        cx.notify();
    }

    /// The tab is closing: give the frame textures back.
    pub fn release(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.visible = false;
        self.drop_link();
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

    fn current(&self) -> Option<&Device> {
        let id = self.selected.as_ref()?;
        self.devices.iter().find(|d| &d.udid == id)
    }

    /// The selected device when it's booted and ready for input.
    fn live(&self) -> Option<&Device> {
        self.current()
            .filter(|d| d.booted() && !self.pending.contains_key(&d.udid))
    }

    fn on_screen(&self, window: &Window, cx: &App) -> bool {
        // A window kept behind others for screenshots (`TREK_FORCE_ACTIVE`) counts as seen.
        self.visible
            && (window.is_visible() || crate::mascot::force_active())
            && !matches!(
                self.workspace.read(cx).route,
                Route::Settings(_) | Route::Onboarding
            )
    }

    /// What an agent just did to a simulator (see `Workspace` and the root's follow-up).
    pub fn activity(&mut self, activity: SimActivity, cx: &mut Context<Self>) {
        match activity {
            SimActivity::Drove => {
                self.follow_booted = true;
                self.last_list = None;
            }
            SimActivity::TestStarted { call, label } => {
                // A live `sim_test` run has the panel; a shell run shows when there's none.
                let live_log = self.test.as_ref().is_some_and(|t| {
                    matches!(t.source, RunSource::Log { .. }) && !t.run.phase.done()
                });
                if !live_log {
                    self.test = Some(TestView::new(&label, RunSource::Call(call)));
                }
                self.follow_booted = true;
                self.last_list = None;
            }
            SimActivity::TestFinished { call, output, ok } => {
                if let Some(t) = self
                    .test
                    .as_mut()
                    .filter(|t| t.source == RunSource::Call(call.clone()))
                {
                    t.run.feed_all(&output);
                    t.run.finish(ok);
                    t.ended = Some(Instant::now());
                }
            }
        }
        cx.notify();
    }

    /// Follow the newest `sim_test` run log: start on a new one, read what the current one gained.
    fn poll_runs(&mut self, cx: &mut Context<Self>) {
        if self.last_runs_poll.elapsed() < RUNS_POLL {
            return;
        }
        self.last_runs_poll = Instant::now();
        if let Some(path) = newest_run_log(&runs_dir()) {
            let current = matches!(
                self.test.as_ref().map(|t| &t.source),
                Some(RunSource::Log { path: p, .. }) if *p == path
            );
            let header = (!current && self.dismissed_log.as_ref() != Some(&path))
                .then(|| run_header(&path))
                .flatten();
            if let Some(header) = header {
                let mut view = TestView::new(
                    &header.label,
                    RunSource::Log {
                        path: path.clone(),
                        offset: 0,
                    },
                );
                // Its clock from when the run began, not from when this tool saw it.
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or_default();
                let age =
                    Duration::from_millis(now_ms.saturating_sub(header.started_ms).max(0) as u64);
                view.started = Instant::now().checked_sub(age).unwrap_or_else(Instant::now);
                self.test = Some(view);
                // The device the run is on is the one to watch.
                if self.devices.iter().any(|d| d.udid == header.udid) {
                    self.selected = Some(header.udid.clone());
                    self.unchanged = 0;
                } else {
                    self.follow_booted = true;
                    self.last_list = None;
                }
                cx.notify();
            }
        }
        if let Some(t) = self.test.as_mut() {
            if t.read_log() {
                cx.notify();
            } else if t.ended.is_none() {
                // The clock on a run in progress.
                cx.notify();
            }
        }
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.poll_runs(cx);
        // A runtime downloading in the terminal: look for it now and then, shown or not.
        #[cfg(target_os = "macos")]
        self.poll_catalog(window, cx);
        if !self.on_screen(window, cx) {
            if let Some(link) = self.link.as_ref().filter(|_| !self.link_paused) {
                link.send("fps 0");
                self.link_paused = true;
            }
            return;
        }
        // The AXe banner is up: look for it now and then, so it goes once it's installed.
        if self.axe.is_none() && self.axe_checked.is_none_or(|t| t.elapsed() >= AXE_LOOK) {
            self.check_axe(cx);
        }
        self.manage_link(window, cx);
        if self.link_ready {
            if self.link_paused {
                if let Some(link) = &self.link {
                    link.send("fps 30");
                }
                self.link_paused = false;
            }
            if !self.listing && self.last_list.is_none_or(|t| t.elapsed() >= DEVICE_REFRESH) {
                self.refresh_devices(window, cx);
            }
            return;
        }
        if !self.listing && self.last_list.is_none_or(|t| t.elapsed() >= DEVICE_REFRESH) {
            self.refresh_devices(window, cx);
        }
        if self.gesture.is_some() {
            return;
        }
        let Some(udid) = self.live().map(|d| d.udid.clone()) else {
            return;
        };
        let settled = self.unchanged >= SETTLE_AFTER;
        let (interval, max) = if settled {
            (IDLE_FRAME, 1)
        } else {
            (FAST_FRAME, MAX_IN_FLIGHT)
        };
        if self.in_flight < max && self.last_capture.elapsed() >= interval {
            self.capture(udid, window, cx);
        }
    }

    /// Run blocking work off the UI thread, then apply its result.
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

    fn check_axe(&mut self, cx: &mut Context<Self>) {
        if self.axe_checking {
            return;
        }
        self.axe_checking = true;
        self.axe_checked = Some(Instant::now());
        cx.spawn(async move |this, cx| {
            let (found, brew) = cx
                .background_executor()
                .spawn(async move { (crate::integrations::axe_path(), brew_installed()) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.axe_checking = false;
                if this.axe != found || this.brew != brew {
                    this.axe = found;
                    this.brew = brew;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn refresh_devices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.listing = true;
        self.background(window, cx, list_devices, |this, result, window, cx| {
            this.listing = false;
            this.listed = true;
            this.last_list = Some(Instant::now());
            match result {
                Ok((devices, unavailable)) => {
                    this.list_error = None;
                    if devices != this.devices {
                        this.devices = devices;
                        cx.notify();
                    }
                    #[cfg(target_os = "macos")]
                    if this.manage.unavailable != unavailable {
                        this.manage.unavailable = unavailable;
                        cx.notify();
                    }
                    #[cfg(not(target_os = "macos"))]
                    let _ = unavailable;
                }
                Err(e) => {
                    this.list_error = Some(e);
                    cx.notify();
                }
            }
            // A device being booted stays chosen even when a listing from before it was made
            // comes back without it.
            let valid = this.selected.as_ref().is_some_and(|id| {
                this.devices.iter().any(|d| &d.udid == id) || this.pending.contains_key(id)
            });
            // An agent drove a simulator: if the one on show isn't running, show the one that is.
            let follow = std::mem::take(&mut this.follow_booted)
                && !this.current().is_some_and(|d| d.booted());
            if !valid || follow && this.devices.iter().any(|d| d.booted()) {
                this.selected = this
                    .devices
                    .iter()
                    .find(|d| d.booted())
                    .map(|d| d.udid.clone());
                cx.notify();
            }
            this.load_device_info(window, cx);
        });
    }

    /// Screen scale and appearance for the selected booted device, fetched once.
    fn load_device_info(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.live().cloned() else {
            return;
        };
        if !self.scales.contains_key(&d.device_type)
            && self.info_pending.insert(d.device_type.clone())
        {
            let dt = d.device_type.clone();
            self.background(
                window,
                cx,
                move || screen_scale(&dt),
                move |this, scale, _, cx| {
                    this.info_pending.remove(&d.device_type);
                    this.scales
                        .insert(d.device_type.clone(), scale.unwrap_or(0.0));
                    cx.notify();
                },
            );
        }
        let Some(d) = self.live().cloned() else {
            return;
        };
        if !self.dark.contains_key(&d.udid) && self.info_pending.insert(d.udid.clone()) {
            let udid = d.udid.clone();
            self.background(
                window,
                cx,
                move || read_appearance(&udid),
                move |this, dark, _, cx| {
                    this.info_pending.remove(&d.udid);
                    this.dark.insert(d.udid.clone(), dark);
                    cx.notify();
                },
            );
        }
    }

    fn select(&mut self, udid: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.as_ref() != Some(&udid) {
            self.selected = Some(udid);
            self.unchanged = 0;
            self.capture_error = None;
            self.load_device_info(window, cx);
        }
        cx.notify();
    }

    /// Put a decoded frame on screen, releasing the texture it replaces.
    fn show_frame(&mut self, frame: Frame, window: &mut Window, cx: &mut Context<Self>) {
        for old in self.stale.drain(..) {
            cx.drop_image(old, Some(&mut *window));
        }
        if let Some(old) = self.frame.replace(frame) {
            self.stale.push(old.image);
        }
        self.unchanged = 0;
        self.capture_error = None;
        cx.notify();
    }

    /// Build the helper once, then keep one link open to the live device.
    fn manage_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let live = self.live().map(|d| d.udid.clone());
        if self
            .link
            .as_ref()
            .is_some_and(|l| Some(&l.udid) != live.as_ref())
        {
            self.drop_link();
        }
        let Some(udid) = live else { return };
        if self.axe.is_none()
            || self.link.is_some()
            || self
                .link_retry
                .is_some_and(|t| t.elapsed() < Duration::from_secs(3))
        {
            return;
        }
        match &self.helper {
            None if !self.helper_building => {
                self.helper_building = true;
                self.background(
                    window,
                    cx,
                    super::simhid::ensure_helper,
                    |this, result, _, cx| {
                        this.helper_building = false;
                        if let Err(e) = &result {
                            tracing::warn!("simulator link unavailable: {e}");
                        }
                        this.helper = Some(result);
                        cx.notify();
                    },
                );
            }
            Some(Ok(path)) => {
                let path = path.clone();
                match SimLink::start(&path, &udid, cx.svg_renderer()) {
                    Ok((link, events)) => {
                        self.link = Some(link);
                        self.link_ready = false;
                        self.link_paused = false;
                        self._link_events = Some(cx.spawn_in(window, async move |this, cx| {
                            while let Ok(event) = events.recv().await {
                                let done = matches!(event, LinkEvent::Exited);
                                let _ = this.update_in(cx, |this, window, cx| {
                                    this.link_event(event, window, cx)
                                });
                                if done {
                                    break;
                                }
                            }
                        }));
                    }
                    Err(e) => {
                        self.link_retry = Some(Instant::now());
                        tracing::warn!("{e}");
                    }
                }
            }
            _ => {}
        }
    }

    fn link_event(&mut self, event: LinkEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(udid) = self.link.as_ref().map(|l| l.udid.clone()) else {
            return;
        };
        match event {
            LinkEvent::Ready => self.link_ready = true,
            LinkEvent::Frame(f) => {
                if self.selected.as_ref() != Some(&udid) {
                    cx.drop_image(f.image, Some(window));
                    return;
                }
                self.link_ready = true;
                let id = self.next_seq;
                self.next_seq += 1;
                self.show_frame(
                    Frame {
                        udid,
                        id,
                        image: f.image,
                        width: f.width,
                        height: f.height,
                    },
                    window,
                    cx,
                );
            }
            LinkEvent::Error(e) => {
                // Input errors are transient (e.g. the device is mid-boot); show them briefly.
                let message: SharedString = t!("simulator-link-error", e = e).into();
                self.fail(message.clone(), cx);
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(LINK_ERROR_FOR).await;
                    let _ = this.update(cx, |this, cx| {
                        if this.error.as_ref() == Some(&message) {
                            this.error = None;
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            LinkEvent::Exited => {
                self.drop_link();
                self.link_retry = Some(Instant::now());
                cx.notify();
            }
        }
    }

    fn drop_link(&mut self) {
        self.link = None;
        self.link_ready = false;
        self._link_events = None;
    }

    /// The open link when it's ready for input.
    fn ready_link(&self) -> Option<Arc<SimLink>> {
        self.link.clone().filter(|_| self.link_ready)
    }

    fn capture(&mut self, udid: String, window: &mut Window, cx: &mut Context<Self>) {
        self.in_flight += 1;
        self.last_capture = Instant::now();
        let seq = self.next_seq;
        self.next_seq += 1;
        let prev = self.frame.as_ref().filter(|f| f.udid == udid).map(|f| f.id);
        let renderer = cx.svg_renderer();
        self.background(
            window,
            cx,
            move || grab_frame(&udid, seq, prev, renderer),
            move |this, result, window, cx| {
                this.in_flight = this.in_flight.saturating_sub(1);
                match result {
                    Ok(Some(frame)) => {
                        if this.selected.as_ref() != Some(&frame.udid) || seq < this.shown_seq {
                            cx.drop_image(frame.image, Some(window));
                            return;
                        }
                        this.shown_seq = seq;
                        this.show_frame(frame, window, cx);
                    }
                    Ok(None) => this.unchanged = this.unchanged.saturating_add(1),
                    Err(e) => {
                        // Usually the device was shut down elsewhere; the next listing will show it.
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

    /// Boot `udid` and show it.
    fn boot(&mut self, udid: String, window: &mut Window, cx: &mut Context<Self>) {
        self.select(udid.clone(), window, cx);
        self.start_boot(udid, window, cx);
    }

    /// Boot `udid`, leaving the device on show as it is.
    fn start_boot(&mut self, udid: String, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.pending.insert(udid.clone(), Doing::Booting);
        cx.notify();
        let id = udid.clone();
        // `bootstatus -b` boots if needed and returns once SpringBoard is up.
        self.background(
            window,
            cx,
            move || run_simctl(&["bootstatus", &id, "-b"]).map(|_| ()),
            move |this, result, window, cx| {
                this.pending.remove(&udid);
                if let Err(e) = result {
                    this.error = Some(t!("simulator-not-booted", e = e.shown()).into());
                }
                this.refresh_devices(window, cx);
                cx.notify();
            },
        );
    }

    fn shutdown(&mut self, udid: String, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.pending.insert(udid.clone(), Doing::ShuttingDown);
        if self.link.as_ref().is_some_and(|l| l.udid == udid) {
            self.drop_link();
        }
        cx.notify();
        let id = udid.clone();
        self.background(
            window,
            cx,
            move || match run_simctl(&["shutdown", &id]) {
                Err(e) if !e.contains("current state: Shutdown") => Err(e),
                _ => Ok(()),
            },
            move |this, result, window, cx| {
                this.pending.remove(&udid);
                if let Err(e) = result {
                    this.error = Some(t!("simulator-not-shut-down", e = e.shown()).into());
                }
                if this.frame.as_ref().is_some_and(|f| f.udid == udid) {
                    if let Some(f) = this.frame.take() {
                        this.stale.push(f.image);
                    }
                }
                this.refresh_devices(window, cx);
                cx.notify();
            },
        );
    }

    /// A one-off simctl action on the live device, with a notification on success.
    fn action(
        &mut self,
        busy: Busy,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(String) -> Result<String, Said> + Send + 'static,
    ) {
        let Some(udid) = self.live().map(|d| d.udid.clone()) else {
            return;
        };
        self.busy = Some(busy);
        self.error = None;
        cx.notify();
        self.background(
            window,
            cx,
            move || work(udid),
            move |this, result, window, cx| {
                this.busy = None;
                this.unchanged = 0;
                match result {
                    Ok(msg) if !msg.is_empty() => crate::toast::push(window, msg, cx),
                    Ok(_) => {}
                    Err(e) => this.error = Some(busy.failed(&e).into()),
                }
                cx.notify();
            },
        );
    }

    fn toggle_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(udid) = self.live().map(|d| d.udid.clone()) else {
            return;
        };
        let Some(Some(dark)) = self.dark.get(&udid).copied() else {
            return;
        };
        self.dark.insert(udid.clone(), Some(!dark));
        let mode = if dark { "light" } else { "dark" };
        self.action(Busy::Appearance, window, cx, move |u| {
            run_simctl(&["ui", &u, "appearance", mode]).map(|_| String::new())
        });
    }

    fn screenshot_to_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ws = self.workspace.downgrade();
        let Some(udid) = self.live().map(|d| d.udid.clone()) else {
            return;
        };
        self.busy = Some(Busy::Screenshot);
        self.error = None;
        cx.notify();
        let work = move || {
            let dir = trek_core::paths::data_dir().join("snapshots");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let path = dir.join(format!(
                "simulator-{}.png",
                chrono::Local::now().format("%Y%m%d-%H%M%S-%3f")
            ));
            run_simctl(&[
                "io",
                &udid,
                "screenshot",
                "--type=png",
                &path.to_string_lossy(),
            ])?;
            Ok::<PathBuf, Said>(path)
        };
        self.background(window, cx, work, move |this, result, window, cx| {
            this.busy = None;
            match result {
                Ok(path) => {
                    let _ = ws.update(cx, |_, cx| cx.emit(WorkspaceEvent::AttachImage(path)));
                    crate::toast::push(window, t!("device-screenshot-attached"), cx);
                }
                Err(e) => this.error = Some(Busy::Screenshot.failed(&e).into()),
            }
            cx.notify();
        });
    }

    fn open_url(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.url_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        let url = normalize_url(&raw);
        self.url_open = false;
        self.action(Busy::OpenUrl, window, cx, move |u| {
            run_simctl(&["openurl", &u, &url]).map(|_| String::new())
        });
    }

    fn install_app(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: true,
            multiple: false,
            prompt: Some(t!("connections-install").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(app) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| this.install(app, window, cx));
        })
        .detach();
    }

    /// An app dropped on the simulator: installed and launched, as the install button does.
    fn dropped(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(app) = paths.paths().first() {
            self.install(app.clone(), window, cx);
        }
    }

    /// Install a built `.app` on the simulator on show and launch it.
    fn install(&mut self, app: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if app.extension().and_then(|e| e.to_str()) != Some("app") || !app.is_dir() {
            self.fail(t!("simulator-pick-app"), cx);
            return;
        }
        self.action(Busy::Install, window, cx, move |u| {
            let path = app.to_string_lossy().to_string();
            run_simctl(&["install", &u, &path])?;
            let name = app
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            match bundle_id(&app) {
                Some(id) => {
                    let out = run_simctl(&["launch", "--terminate-running-process", &u, &id])?;
                    // An app that crashes at once still launched: look a moment later.
                    if let Some(pid) = launched_pid(&out) {
                        std::thread::sleep(CRASH_LOOK);
                        if !running(pid) {
                            return Err(said!("simulator-app-quit", name = name));
                        }
                    }
                    Ok(t!("simulator-installed-launched", name = name))
                }
                None => Ok(t!("simulator-installed", name = name)),
            }
        });
    }

    fn open_simulator_app(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let udid = self.current().map(|d| d.udid.clone());
        self.background(
            window,
            cx,
            move || {
                let mut cmd = Command::new("/usr/bin/open");
                cmd.args(["-a", "Simulator"]);
                if let Some(u) = udid {
                    cmd.args(["--args", "-CurrentDeviceUDID", &u]);
                }
                cmd.stdin(Stdio::null())
                    .output()
                    .map_err(|e| Said::from(e.to_string()))
                    .and_then(|o| {
                        if o.status.success() {
                            Ok(())
                        } else {
                            Err(clean_error(&o.stderr, said!("simulator-open-failed")))
                        }
                    })
            },
            |this, result, _, cx| {
                if let Err(e) = result {
                    this.fail(t!("simulator-app-not-opened", e = e.shown()), cx);
                }
            },
        );
    }

    // --- AXe input ---------------------------------------------------------------------------

    fn axe_send(&mut self, args: Vec<String>, stdin: Option<String>) {
        let (Some(bin), Some(udid)) = (self.axe.clone(), self.live().map(|d| d.udid.clone()))
        else {
            return;
        };
        let mut args = args;
        args.extend(["--udid".to_string(), udid]);
        self.unchanged = 0;
        let _ = self.axe_tx.try_send(AxeJob { bin, args, stdin });
    }

    fn button(&mut self, name: &str) {
        self.flush_typed();
        if let Some(link) = self.ready_link() {
            link.send(&format!(
                "button {}",
                if name == "side-button" { "side" } else { name }
            ));
            return;
        }
        self.axe_send(vec!["button".into(), name.into()], None);
    }

    fn flush_typed(&mut self) {
        self.type_flush = None;
        if !self.typed.is_empty() {
            let text = std::mem::take(&mut self.typed);
            self.axe_send(vec!["type".into(), "--stdin".into()], Some(text));
        }
    }

    fn queue_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if let Some(link) = self.ready_link() {
            for line in text.split_inclusive('\n') {
                let (body, newline) = line.strip_suffix('\n').map_or((line, false), |b| (b, true));
                if !body.is_empty() {
                    link.send(&format!("text {body}"));
                }
                if newline {
                    link.send("key 40");
                }
            }
            return;
        }
        self.typed.push_str(text);
        self.type_flush = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TYPE_DEBOUNCE).await;
            let _ = this.update(cx, |this, _| this.flush_typed());
        }));
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let m = &k.modifiers;
        if k.key == "escape" && !m.modified() {
            self.give_keys_back(window, cx);
            cx.stop_propagation();
            return;
        }
        if (self.axe.is_none() && self.ready_link().is_none()) || self.live().is_none() {
            return;
        }
        if m.secondary() {
            if k.key == "v" {
                let device = |this: &Self| this.live().map(|d| d.udid.clone());
                let (keys, to) = (self.keys, device(self));
                crate::clipboard::text_in(self, window, cx, move |this, text, window, cx| {
                    // Slow to come, and the user may have gone on, here or elsewhere.
                    let still =
                        this.focus.is_focused(window) && this.keys == keys && device(this) == to;
                    if let Some(text) = text.filter(|_| still) {
                        this.queue_text(&text, cx);
                    }
                });
                cx.stop_propagation();
            }
            return; // other ⌘ shortcuts stay with Trek
        }
        if m.control || m.function {
            return;
        }
        self.keys += 1;
        // HID usage codes for the keys `axe type` can't express.
        let code = match k.key.as_str() {
            "enter" => Some(40),
            "backspace" => Some(42),
            "tab" => Some(43),
            "delete" => Some(76),
            "right" => Some(79),
            "left" => Some(80),
            "down" => Some(81),
            "up" => Some(82),
            _ => None,
        };
        if let Some(code) = code {
            self.flush_typed();
            if let Some(link) = self.ready_link() {
                link.send(&format!("key {code}"));
                cx.stop_propagation();
                return;
            }
            self.axe_send(vec!["key".into(), code.to_string()], None);
            cx.stop_propagation();
            return;
        }
        let text = match k.key.as_str() {
            "space" => Some(" ".to_string()),
            _ => k
                .key_char
                .clone()
                .filter(|s| !s.is_empty() && !s.chars().any(char::is_control)),
        };
        if let Some(text) = text {
            self.queue_text(&text, cx);
            cx.stop_propagation();
        }
    }

    /// The device's screen in window coordinates, and device points per window pixel.
    fn screen_map(&self) -> Option<(Bounds<Pixels>, f64, Size<f64>)> {
        let frame = self.frame.as_ref()?;
        let d = self.live().filter(|d| d.udid == frame.udid)?;
        let scale = self.scale_for(d, frame);
        let area = self.area.get();
        let l = fit(
            area.size,
            frame.width,
            frame.height,
            frame.width / scale as f32,
            d.is_ipad(),
        )?;
        let screen = Bounds {
            origin: area.origin + l.screen.origin,
            size: l.screen.size,
        };
        let per_px = frame.width as f64 / scale / l.screen.size.width.as_f32() as f64;
        Some((
            screen,
            per_px,
            size(frame.width as f64 / scale, frame.height as f64 / scale),
        ))
    }

    fn scale_for(&self, d: &Device, frame: &Frame) -> f64 {
        self.scales
            .get(&d.device_type)
            .copied()
            .filter(|s| *s >= 1.0)
            .unwrap_or(if frame.width.min(frame.height) >= 1000. {
                3.0
            } else {
                2.0
            })
    }

    fn to_points(&self, p: Point<Pixels>) -> Option<(f64, f64)> {
        let (screen, per_px, pts) = self.screen_map()?;
        Some(window_to_points(screen, per_px, pts, p))
    }

    /// The mirror takes the keys, remembering what had them.
    fn take_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.focus.is_focused(window) {
            return;
        }
        self.keys_before = window.focused(cx);
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// The keys go back to what had them before the mirror took them (the composer, say).
    fn give_keys_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(window) {
            return;
        }
        match self.keys_before.take() {
            Some(before) => window.focus(&before, cx),
            None => window.blur(cx),
        }
        cx.notify();
    }

    fn pointer_down(&mut self, p: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.take_keys(window, cx);
        if self.axe.is_none() {
            return;
        }
        if self
            .screen_map()
            .is_some_and(|(screen, _, _)| screen.contains(&p))
        {
            self.flush_typed();
            self.gesture = Some(Gesture {
                start: p,
                last: p,
                at: Instant::now(),
            });
            if let (Some(link), Some((x, y))) = (self.ready_link(), self.to_points(p)) {
                link.touch("down", x, y);
            }
        }
        cx.notify();
    }

    /// Live drag: the finger follows the pointer while the link is open.
    fn pointer_move(&mut self, p: Point<Pixels>) {
        let Some(g) = self.gesture.as_mut() else {
            return;
        };
        g.last = p;
        if let (Some(link), Some((x, y))) = (self.ready_link(), self.to_points(p)) {
            link.touch("move", x, y);
        }
    }

    fn pointer_up(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(mut g) = self.gesture.take() else {
            return;
        };
        g.last = p;
        if let Some(link) = self.ready_link() {
            if let Some((x, y)) = self.to_points(p) {
                link.touch("up", x, y);
            }
            cx.notify();
            return;
        }
        let (Some((ax, ay)), Some((bx, by))) = (self.to_points(g.start), self.to_points(g.last))
        else {
            return;
        };
        let held = g.at.elapsed();
        let moved = (g.last.x - g.start.x)
            .as_f32()
            .hypot((g.last.y - g.start.y).as_f32());
        let args: Vec<String> = if moved < TAP_SLOP {
            if held >= LONG_PRESS {
                let delay = format!("{:.2}", held.as_secs_f64().min(5.0));
                vec![
                    "touch".into(),
                    "-x".into(),
                    coord(ax),
                    "-y".into(),
                    coord(ay),
                    "--down".into(),
                    "--up".into(),
                    "--delay".into(),
                    delay,
                ]
            } else {
                vec!["tap".into(), "-x".into(), coord(ax), "-y".into(), coord(ay)]
            }
        } else {
            let duration = format!("{:.2}", held.as_secs_f64().clamp(0.1, 2.0));
            vec![
                "swipe".into(),
                "--start-x".into(),
                coord(ax),
                "--start-y".into(),
                coord(ay),
                "--end-x".into(),
                coord(bx),
                "--end-y".into(),
                coord(by),
                "--duration".into(),
                duration,
            ]
        };
        self.axe_send(args, None);
        cx.notify();
    }

    /// Trackpad / wheel scrolling over the screen becomes a swipe once the scroll pauses.
    fn scroll(&mut self, event: &ScrollWheelEvent, cx: &mut Context<Self>) {
        if (self.axe.is_none() && self.ready_link().is_none())
            || !self
                .screen_map()
                .is_some_and(|(s, _, _)| s.contains(&event.position))
        {
            return;
        }
        let delta = event.delta.pixel_delta(px(20.));
        let first = self.scroll.is_none();
        let (anchor, total) = self.scroll.unwrap_or((event.position, Point::default()));
        self.scroll = Some((anchor, total + delta));
        // With the link, scrolling is a finger dragging in real time; it lifts once scrolling stops.
        if let Some(link) = self.ready_link() {
            let to = |p: Point<Pixels>| self.to_points(p);
            if first {
                if let Some((x, y)) = to(anchor) {
                    link.touch("down", x, y);
                }
            }
            if let Some((x, y)) = to(anchor + total + delta) {
                link.touch("move", x, y);
            }
        }
        self.scroll_flush = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SCROLL_DEBOUNCE).await;
            let _ = this.update(cx, |this, _| this.flush_scroll());
        }));
        cx.stop_propagation();
    }

    fn flush_scroll(&mut self) {
        self.scroll_flush = None;
        let Some((anchor, total)) = self.scroll.take() else {
            return;
        };
        if let Some(link) = self.ready_link() {
            if let Some((x, y)) = self.to_points(anchor + total) {
                link.touch("up", x, y);
            }
            return;
        }
        let Some((screen, _, _)) = self.screen_map() else {
            return;
        };
        // Start mid-screen so short screens and edges still leave room to travel.
        let start = point(anchor.x, screen.origin.y + screen.size.height / 2.);
        let end = point(start.x + total.x, start.y + total.y);
        let (Some((ax, ay)), Some((bx, by))) = (self.to_points(start), self.to_points(end)) else {
            return;
        };
        if (bx - ax).hypot(by - ay) < 4.0 {
            return;
        }
        let args = [
            "swipe",
            "--start-x",
            &coord(ax),
            "--start-y",
            &coord(ay),
            "--end-x",
            &coord(bx),
            "--end-y",
            &coord(by),
            "--duration",
            "0.25",
        ];
        self.axe_send(args.iter().map(|s| s.to_string()).collect(), None);
    }

    // --- rendering ---------------------------------------------------------------------------

    fn device_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let current = self.current().cloned();
        let label: SharedString = current
            .as_ref()
            .map(|d| d.name.clone())
            .unwrap_or_else(|| t!("simulator-choose"))
            .into();
        let icon = current
            .as_ref()
            .map(|d| d.icon())
            .unwrap_or_else(|| Icon::new(Lucide::Smartphone));
        let devices = self.devices.clone();
        let selected = self.selected.clone();
        let entity = cx.entity().downgrade();
        let green = crate::palette::emerald(cx);
        #[cfg(target_os = "macos")]
        let missing = self.missing_platforms();
        Button::new("sim-device")
            .ghost()
            .small()
            .icon(icon)
            .label(label)
            .dropdown_caret(true)
            // On a Mac the menu also adds devices, so it opens with none.
            .disabled(self.devices.is_empty() && !cfg!(target_os = "macos"))
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |mut menu, _, _| {
                menu = menu.min_w(px(260.)).max_h(px(460.)).scrollable(true);
                // Adding and managing come first: a long device list scrolls.
                #[cfg(target_os = "macos")]
                {
                    menu = devices::menu_entries(menu, &entity, &missing);
                    if !devices.is_empty() {
                        menu = menu.separator();
                    }
                }
                for family in Family::ALL {
                    let list: Vec<&Device> =
                        devices.iter().filter(|d| d.family() == family).collect();
                    if list.is_empty() {
                        continue;
                    }
                    menu = menu.label(family.label());
                    for d in list {
                        let (name, runtime, booted, udid) = (
                            d.name.clone(),
                            d.runtime.clone(),
                            d.booted(),
                            d.udid.clone(),
                        );
                        let entity = entity.clone();
                        menu = menu.item(
                            PopupMenuItem::element(move |_, cx| {
                                let muted = cx.theme().muted_foreground;
                                h_flex()
                                    .w_full()
                                    .gap_2()
                                    .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                                    .child(
                                        div()
                                            .text_size(to_rems(text::META))
                                            .text_color(muted)
                                            .child(runtime.clone()),
                                    )
                                    .child(
                                        div()
                                            .size(px(6.))
                                            .rounded_full()
                                            .when(booted, |el| el.bg(green)),
                                    )
                            })
                            .checked(selected.as_ref() == Some(&d.udid))
                            .on_click(move |_, window, cx| {
                                let udid = udid.clone();
                                let _ = entity.update(cx, |this, cx| this.select(udid, window, cx));
                            }),
                        );
                    }
                }
                menu
            })
            .into_any_element()
    }

    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let current = self.current().cloned();
        let pending = current
            .as_ref()
            .and_then(|d| self.pending.get(&d.udid).copied());
        let power: AnyElement = match (&current, pending) {
            (Some(_), Some(doing)) => h_flex()
                .gap_1()
                .px_2()
                .text_size(to_rems(text::META))
                .text_color(theme.muted_foreground)
                .child(Spinner::new().xsmall())
                .child(doing.text())
                .into_any_element(),
            (Some(d), None) if d.booted() => {
                let udid = d.udid.clone();
                Button::new("sim-shutdown")
                    .ghost()
                    .small()
                    .icon(Lucide::Power)
                    .label(t!("android-shut-down"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.shutdown(udid.clone(), window, cx)
                    }))
                    .into_any_element()
            }
            (Some(d), None) => {
                let udid = d.udid.clone();
                Button::new("sim-boot")
                    .primary()
                    .small()
                    .icon(Lucide::Power)
                    .label(t!("simulator-boot"))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.boot(udid.clone(), window, cx)),
                    )
                    .into_any_element()
            }
            (None, _) => div().into_any_element(),
        };
        h_flex()
            .px_2()
            .h(px(40.))
            .gap_1()
            .border_b_1()
            .border_color(theme.border)
            .child(div().min_w_0().child(self.device_picker(cx)))
            .child(div().flex_1())
            .child(power)
            .child(
                crate::ui::icon_button("sim-open-app", Lucide::AppWindow, t!("simulator-open-app"))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.open_simulator_app(window, cx)),
                    ),
            )
            .into_any_element()
    }

    /// Hardware buttons and device actions for the live device.
    fn toolbar(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let has_axe = self.axe.is_some();
        let udid = self.live().map(|d| d.udid.clone()).unwrap_or_default();
        let dark = self.dark.get(&udid).copied();
        let busy = self.busy;
        let url_input = self.url_input.clone();
        let entity = cx.entity().downgrade();
        let url = Popover::new("sim-url")
            .anchor(Anchor::TopLeft)
            .appearance(false)
            .open(self.url_open)
            .on_open_change(cx.listener(|this, open: &bool, window, cx| {
                this.url_open = *open;
                if *open {
                    let handle = this.url_input.read(cx).focus_handle(cx);
                    handle.focus(window, cx);
                }
                cx.notify();
            }))
            .trigger(
                crate::ui::icon_button("sim-url-btn", Lucide::Link, t!("simulator-url-tip"))
                    .selected(self.url_open),
            )
            .content(move |_, _, cx| {
                let entity = entity.clone();
                crate::ui::menu_surface(cx)
                    .w(px(300.))
                    .p_2()
                    .gap_2()
                    .child(
                        div()
                            .px_1()
                            .text_size(to_rems(text::META))
                            .text_color(cx.theme().muted_foreground)
                            .child(t!("simulator-url-note")),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .child(div().flex_1().child(Input::new(&url_input).small()))
                            .child(
                                Button::new("sim-url-go")
                                    .small()
                                    .primary()
                                    .label(t!("palette-open"))
                                    .on_click(move |_, window, cx| {
                                        let _ =
                                            entity.update(cx, |this, cx| this.open_url(window, cx));
                                    }),
                            ),
                    )
            });
        let appearance = match dark {
            Some(Some(is_dark)) => crate::ui::icon_button(
                "sim-appearance",
                if is_dark { Lucide::Moon } else { Lucide::Sun },
                if is_dark {
                    t!("simulator-appearance-light")
                } else {
                    t!("simulator-appearance-dark")
                },
            )
            .on_click(cx.listener(|this, _, window, cx| this.toggle_appearance(window, cx))),
            Some(None) => crate::ui::icon_button(
                "sim-appearance",
                Lucide::Sun,
                t!("simulator-appearance-fixed"),
            )
            .disabled(true),
            None => crate::ui::icon_button(
                "sim-appearance",
                Lucide::Sun,
                t!("simulator-appearance-reading"),
            )
            .disabled(true),
        };
        h_flex()
            .px_2()
            .h(px(36.))
            .gap_1()
            .border_b_1()
            .border_color(theme.border)
            .child(
                crate::ui::icon_button(
                    "sim-home",
                    Lucide::House,
                    if has_axe {
                        t!("android-home")
                    } else {
                        t!("simulator-needs-axe")
                    },
                )
                .disabled(!has_axe)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.button("home");
                    cx.notify();
                })),
            )
            .child(
                crate::ui::icon_button(
                    "sim-lock",
                    Lucide::Lock,
                    if has_axe {
                        t!("simulator-lock")
                    } else {
                        t!("simulator-needs-axe")
                    },
                )
                .disabled(!has_axe)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.button("lock");
                    cx.notify();
                })),
            )
            .child(appearance)
            .child(crate::ui::divider(cx))
            .child(
                crate::ui::icon_button("sim-shot", Lucide::Camera, t!("simulator-screenshot-tip"))
                    .loading(busy == Some(Busy::Screenshot))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.screenshot_to_chat(window, cx)),
                    ),
            )
            .child(url)
            .child(
                crate::ui::icon_button(
                    "sim-install",
                    Lucide::PackagePlus,
                    t!("simulator-install-tip"),
                )
                .loading(busy == Some(Busy::Install))
                .on_click(cx.listener(|this, _, window, cx| this.install_app(window, cx))),
            )
            .child(div().flex_1())
            .when(self.focus.is_focused(window), |el| {
                el.child(
                    h_flex()
                        .gap_1()
                        .pr_1()
                        .text_size(to_rems(text::META))
                        .text_color(theme.muted_foreground)
                        .child(Icon::new(Lucide::Keyboard).xsmall())
                        .child(if has_axe {
                            t!("simulator-typing")
                        } else {
                            t!("simulator-typing-needs-axe")
                        }),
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

        let device = self.live().cloned();
        let frame = self
            .frame
            .as_ref()
            .filter(|f| device.as_ref().is_some_and(|d| d.udid == f.udid));
        let layout = match (frame, &device) {
            (Some(f), Some(d)) => fit(
                self.area.get().size,
                f.width,
                f.height,
                f.width / self.scale_for(d, f) as f32,
                d.is_ipad(),
            )
            .map(|l| (l, f.image.clone())),
            _ => None,
        };
        let has_axe = self.axe.is_some();
        let waiting = frame.is_none();
        let capture_error = self.capture_error.clone();

        div()
            .id("sim-mirror")
            .key_context("Simulator")
            .track_focus(&self.focus)
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .when(has_axe, |el| el.cursor_pointer())
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    this.pointer_down(e.position, window, cx)
                }),
            )
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, _| {
                if e.pressed_button == Some(MouseButton::Left) {
                    this.pointer_move(e.position);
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
            // A built .app dropped on the screen is installed and launched.
            .drag_over::<ExternalPaths>(|s, _, _, cx| s.bg(cx.theme().foreground.opacity(0.04)))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.dropped(paths, window, cx)
            }))
            .child(measure)
            .when_some(layout, |el, (l, image)| {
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
                                    .child(t!("simulator-display-failed", e = e.shown())),
                            ),
                            None => el
                                .child(Spinner::new().small())
                                .child(t!("simulator-display-connecting")),
                        }),
                )
            })
            .into_any_element()
    }

    fn axe_banner(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let brew = self.brew;
        h_flex()
            .flex_none()
            .mx_2()
            .mt_2()
            .px_3()
            .py(px(6.))
            .gap_2()
            .rounded(px(fluent::surface(radius::CARD)))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .when(!fluent::WINDOWS, |el| el.shadow_md())
            .when(fluent::WINDOWS, |el| {
                el.shadow(fluent::flyout_shadow(Vec::new(), cx))
            })
            .text_size(to_rems(text::LABEL))
            .child(
                Icon::new(Lucide::Hand)
                    .small()
                    .text_color(theme.muted_foreground),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_medium().child(t!("simulator-axe-title")))
                    .child(
                        div()
                            .text_size(to_rems(text::META))
                            .text_color(theme.muted_foreground)
                            .child(if brew {
                                t!("simulator-axe-note")
                            } else {
                                t!("simulator-axe-needs-brew")
                            }),
                    ),
            )
            .child(if brew {
                Button::new("sim-install-axe")
                    .small()
                    .primary()
                    .label(t!("settings-simulator-install-axe"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.workspace.update(cx, |_, cx| {
                            cx.emit(WorkspaceEvent::RunInTerminal {
                                command: crate::integrations::AXE_INSTALL.into(),
                                cwd: None,
                            })
                        });
                    }))
            } else {
                Button::new("sim-get-brew")
                    .small()
                    .primary()
                    .label(t!("simulator-get-brew"))
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.stop_propagation();
                        cx.open_url(HOMEBREW);
                    }))
            })
            .into_any_element()
    }

    fn device_card(&self, d: &Device, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let selected = self.selected.as_ref() == Some(&d.udid);
        let pending = self.pending.get(&d.udid).copied();
        let udid = d.udid.clone();
        let status: AnyElement = match pending {
            Some(doing) => h_flex()
                .gap_1()
                .text_size(to_rems(text::META))
                .text_color(theme.muted_foreground)
                .child(Spinner::new().xsmall())
                .child(doing.text())
                .into_any_element(),
            None if d.booted() => {
                let udid = udid.clone();
                h_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .gap_1()
                            .text_size(to_rems(text::META))
                            .text_color(theme.muted_foreground)
                            .child(
                                div()
                                    .size(px(6.))
                                    .rounded_full()
                                    .bg(crate::palette::emerald(cx)),
                            )
                            .child(t!("simulator-booted")),
                    )
                    .child(
                        Button::new(SharedString::from(format!("sim-show-{udid}")))
                            .small()
                            .outline()
                            .label(t!("connections-show"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.select(udid.clone(), window, cx);
                            })),
                    )
                    .into_any_element()
            }
            None => {
                let udid = udid.clone();
                Button::new(SharedString::from(format!("sim-boot-{udid}")))
                    .small()
                    .outline()
                    .icon(Lucide::Power)
                    .label(t!("simulator-boot"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.boot(udid.clone(), window, cx);
                    }))
                    .into_any_element()
            }
        };
        h_flex()
            .id(SharedString::from(format!("sim-card-{udid}")))
            .px_3()
            .h(px(52.))
            .gap_3()
            .rounded(px(fluent::surface(radius::CARD)))
            .border_1()
            .border_color(if selected {
                theme.ring.opacity(0.5)
            } else {
                theme.border
            })
            .bg(theme
                .foreground
                .opacity(if selected { 0.06 } else { 0.025 }))
            .hover(|s| s.bg(theme.foreground.opacity(0.06)))
            .cursor_pointer()
            .child(d.icon().small().text_color(theme.muted_foreground))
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
                            .child(d.runtime.clone()),
                    ),
            )
            .child(status)
            .on_click(cx.listener(move |this, _, window, cx| this.select(udid.clone(), window, cx)))
            .into_any_element()
    }

    fn device_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let mut col = v_flex()
            .id("sim-devices")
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
                    .child(
                        div()
                            .text_size(to_rems(text::LABEL))
                            .font_medium()
                            .child(t!("settings-simulator")),
                    )
                    .child(
                        div()
                            .text_size(to_rems(text::META))
                            .text_color(theme.muted_foreground)
                            .child(t!("simulator-note")),
                    ),
            );
        for family in Family::ALL {
            let list: Vec<Device> = self
                .devices
                .iter()
                .filter(|d| d.family() == family)
                .cloned()
                .collect();
            if list.is_empty() {
                continue;
            }
            // One heading a runtime (newest first, as listed), so the same names under each
            // read as the versions they are.
            for (runtime, devices) in by_runtime(&list) {
                col = col.child(
                    div()
                        .px_1()
                        .pt_2()
                        .text_size(to_rems(text::META))
                        .font_medium()
                        .text_color(theme.muted_foreground)
                        .child(format!("{} · {runtime}", family.label())),
                );
                for d in devices {
                    col = col.child(self.device_card(d, cx));
                }
            }
        }
        #[cfg(target_os = "macos")]
        {
            col = col.child(self.add_device_card(cx));
        }
        // Seen by the capture build's checks (`count sim-devices 1`).
        col.test_support().into_any_element()
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.listed {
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
                        .child(t!("simulator-looking")),
                )
                .into_any_element();
        }
        if let Some(e) = &self.list_error {
            let text = list_problem(e.clone());
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .px_6()
                .text_size(to_rems(text::LABEL))
                .text_center()
                .text_color(cx.theme().muted_foreground)
                .child(text)
                .into_any_element();
        }
        if self.devices.is_empty() {
            #[cfg(target_os = "macos")]
            return self.no_devices(cx);
            #[cfg(not(target_os = "macos"))]
            return super::empty(t!("simulator-none-found"), cx).into_any_element();
        }
        let Some(d) = self.current().cloned() else {
            return self.device_list(cx);
        };
        let doing = self.pending.get(&d.udid).copied();
        if let Some(label) = doing.and_then(|doing| doing.in_place(&d.name)) {
            let muted = cx.theme().muted_foreground;
            let booting = doing == Some(Doing::Booting);
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .child(Spinner::new().small())
                .child(div().text_size(to_rems(text::LABEL)).child(label))
                .when(booting, |el| {
                    el.child(
                        div()
                            .text_size(to_rems(text::META))
                            .text_color(muted)
                            .child(t!("simulator-first-boot")),
                    )
                })
                .into_any_element();
        }
        if !d.booted() {
            return self.device_list(cx);
        }
        let banner = self.axe.is_none().then(|| self.axe_banner(cx));
        v_flex()
            .size_full()
            .child(self.toolbar(window, cx))
            .children(banner)
            .child(self.mirror(window, cx))
            .into_any_element()
    }
}

impl Render for SimulatorPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::ui::keep_placeholder(&self.url_input, t!("simulator-url-example"), window, cx);
        let theme = cx.theme().clone();
        let error = self.error.clone();
        v_flex()
            .size_full()
            // A click anywhere outside the tool gives the keys back.
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.give_keys_back(window, cx)))
            .child(self.header(cx))
            .when_some(error, |el, e| {
                el.child(
                    h_flex()
                        .px_3()
                        .py(px(6.))
                        .gap_2()
                        .border_b_1()
                        .border_color(theme.border)
                        .bg(crate::palette::red(cx).opacity(0.08))
                        .child(
                            Icon::new(IconName::CircleAlert)
                                .xsmall()
                                .text_color(crate::palette::red(cx)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(to_rems(text::META))
                                .child(e),
                        )
                        .child(
                            crate::ui::icon_button(
                                "sim-error-close",
                                IconName::Close,
                                t!("composer-dismiss"),
                            )
                            .xsmall()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.error = None;
                                cx.notify();
                            })),
                        ),
                )
            })
            .child(div().flex_1().min_h_0().child(self.body(window, cx)))
            .children(self.test_card(cx))
    }
}

impl SimulatorPanel {
    /// The test run on show: how it stands, the test running now, and every test with its mark
    /// (newest first, so the one running is at the top).
    fn test_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use trek_ipc::simtest::{CaseStatus, Phase};
        let t = self.test.as_ref()?;
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let (green, red) = (crate::palette::emerald(cx), crate::palette::red(cx));
        let run = &t.run;
        let (passed, failed, skipped) = run.counts();
        let secs = t
            .ended
            .unwrap_or_else(Instant::now)
            .duration_since(t.started)
            .as_secs();
        let elapsed = if secs >= 60 {
            format!("{}m {:02}s", secs / 60, secs % 60)
        } else {
            format!("{secs}s")
        };
        let status: AnyElement = match run.phase {
            Phase::Building | Phase::Testing => Spinner::new().xsmall().into_any_element(),
            Phase::Passed => Icon::new(Lucide::CircleCheck)
                .xsmall()
                .text_color(green)
                .into_any_element(),
            Phase::Failed => Icon::new(Lucide::CircleX)
                .xsmall()
                .text_color(red)
                .into_any_element(),
        };
        let now = match (run.phase, run.current()) {
            (Phase::Building, _) => Some(t!("asc-building")),
            (_, Some(c)) => Some(t!("simulator-test-running", test = c.title())),
            (Phase::Testing, None) => Some(t!("simulator-testing")),
            (Phase::Passed, _) => Some(
                run.summary
                    .clone()
                    .unwrap_or_else(|| t!("simulator-tests-passed")),
            ),
            (Phase::Failed, _) if run.cases.is_empty() => Some(
                run.errors
                    .first()
                    .cloned()
                    .unwrap_or_else(|| t!("simulator-run-failed")),
            ),
            (Phase::Failed, _) => run.summary.clone(),
        };
        let count = |n: usize, icon: Lucide, color: Hsla| {
            h_flex()
                .gap(px(3.))
                .text_color(color)
                .child(Icon::new(icon).xsmall())
                .child(n.to_string())
        };
        let rows = run.cases.iter().rev().enumerate().map(|(ix, c)| {
            let (icon, color): (AnyElement, Hsla) = match c.status {
                CaseStatus::Running => (Spinner::new().xsmall().into_any_element(), muted),
                CaseStatus::Passed => (
                    Icon::new(Lucide::Check)
                        .xsmall()
                        .text_color(green)
                        .into_any_element(),
                    theme.foreground,
                ),
                CaseStatus::Failed => (
                    Icon::new(Lucide::X)
                        .xsmall()
                        .text_color(red)
                        .into_any_element(),
                    theme.foreground,
                ),
                CaseStatus::Skipped => (
                    Icon::new(Lucide::CircleSlash)
                        .xsmall()
                        .text_color(muted)
                        .into_any_element(),
                    muted,
                ),
            };
            v_flex()
                .id(("sim-test-case", ix))
                .py(px(3.))
                .gap(px(2.))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .text_size(to_rems(text::META))
                        .child(
                            div()
                                .flex_none()
                                .size(px(14.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(color)
                                .child(c.title()),
                        )
                        .children(c.seconds.map(|s| {
                            div()
                                .flex_none()
                                .text_color(muted)
                                .child(format!("{s:.2}s"))
                        })),
                )
                .children(
                    c.message
                        .clone()
                        .filter(|_| c.status == CaseStatus::Failed)
                        .map(|m| {
                            div()
                                .pl(px(22.))
                                .text_size(to_rems(text::META))
                                .text_color(red.opacity(0.9))
                                .line_clamp(2)
                                .child(m.shown().into_owned())
                        }),
                )
        });
        Some(
            v_flex()
                .id("sim-tests")
                .flex_none()
                .border_t_1()
                .border_color(theme.border)
                .px(px(12.))
                .pt(px(8.))
                .pb(px(6.))
                .gap(px(4.))
                .child(
                    h_flex()
                        .h(px(24.))
                        .gap(px(8.))
                        .text_size(to_rems(text::LABEL))
                        .child(status)
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(t!("simulator-tests", label = &run.label)),
                        )
                        .child(div().flex_1())
                        .child(
                            h_flex()
                                .gap(px(10.))
                                .text_size(to_rems(text::META))
                                .child(count(passed, Lucide::Check, green))
                                .when(failed > 0, |el| el.child(count(failed, Lucide::X, red)))
                                .when(skipped > 0, |el| {
                                    el.child(count(skipped, Lucide::CircleSlash, muted))
                                })
                                .child(div().text_color(muted).child(elapsed)),
                        )
                        .child(
                            crate::ui::icon_button(
                                "sim-tests-close",
                                IconName::Close,
                                t!("simulator-tests-hide"),
                            )
                            .xsmall()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(t) = this.test.take() {
                                    if let RunSource::Log { path, .. } = t.source {
                                        this.dismissed_log = Some(path);
                                    }
                                }
                                cx.notify();
                            })),
                        ),
                )
                .children(now.map(|n| {
                    div()
                        .text_size(to_rems(text::META))
                        .text_color(muted)
                        .truncate()
                        .child(n)
                }))
                .when(!run.cases.is_empty(), |el| {
                    el.child(
                        v_flex()
                            .id("sim-test-cases")
                            .max_h(px(168.))
                            .overflow_y_scroll()
                            .children(rows),
                    )
                })
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: GPUI's glob exports its own `test` attribute.
    use super::{
        Family, by_runtime, clean_error, fit, launched_pid, normalize_url, parse_devices,
        window_to_points,
    };
    use gpui_kit::{Bounds, point, px, size};

    #[test]
    fn devices_newest_first_unavailable_counted() {
        let j = r#"{"devices":{
            "com.apple.CoreSimulator.SimRuntime.iOS-26-0":[{"name":"iPhone 16","udid":"A","state":"Shutdown","isAvailable":true,"deviceTypeIdentifier":"com.apple.CoreSimulator.SimDeviceType.iPhone-16"}],
            "com.apple.CoreSimulator.SimRuntime.iOS-27-0":[
                {"name":"iPhone 17","udid":"B","state":"Booted","isAvailable":true},
                {"name":"iPad Air","udid":"C","state":"Shutdown","isAvailable":true,"deviceTypeIdentifier":"com.apple.CoreSimulator.SimDeviceType.iPad-Air"},
                {"name":"Broken","udid":"D","state":"Shutdown","isAvailable":false}],
            "com.apple.CoreSimulator.SimRuntime.watchOS-12-0":[{"name":"Watch","udid":"E","state":"Shutdown","isAvailable":true}],
            "com.apple.CoreSimulator.SimRuntime.xrOS-3-0":[{"name":"Apple Vision Pro","udid":"F","state":"Shutdown","isAvailable":true}],
            "com.apple.CoreSimulator.SimRuntime.DriverKit-25-0":[{"name":"Driver","udid":"G","state":"Shutdown","isAvailable":true}]}}"#;
        let (d, unavailable) = parse_devices(j).unwrap();
        let ids: Vec<_> = d.iter().map(|d| d.udid.as_str()).collect();
        assert_eq!(ids, ["C", "B", "A", "E", "F"]);
        assert_eq!(unavailable, 1);
        assert!(d[0].is_ipad() && !d[1].is_ipad());
        assert!(d[1].booted());
        assert_eq!(d[2].runtime, "iOS 26.0");
        let families: Vec<_> = d.iter().map(|d| d.family()).collect();
        assert_eq!(
            families,
            [
                Family::IPad,
                Family::IPhone,
                Family::IPhone,
                Family::Watch,
                Family::Vision
            ]
        );
        assert_eq!(d[4].runtime, "visionOS 3.0");
    }

    #[test]
    fn devices_are_grouped_by_runtime_in_order() {
        let json = r#"{"devices":{
            "com.apple.CoreSimulator.SimRuntime.iOS-27-2":[{"name":"iPhone 17","udid":"A","state":"Shutdown","isAvailable":true},{"name":"iPhone Air","udid":"B","state":"Shutdown","isAvailable":true}],
            "com.apple.CoreSimulator.SimRuntime.iOS-27-0":[{"name":"iPhone 17","udid":"C","state":"Shutdown","isAvailable":true}]}}"#;
        let (devices, _) = parse_devices(json).unwrap();
        let groups = by_runtime(&devices);
        let shape: Vec<(&str, Vec<&str>)> = groups
            .iter()
            .map(|(r, ds)| (*r, ds.iter().map(|d| d.udid.as_str()).collect()))
            .collect();
        assert_eq!(shape.len(), 2, "{shape:?}");
        assert_eq!(shape[0].1, ["A", "B"]);
        assert_eq!(shape[1].1, ["C"]);
        assert_ne!(shape[0].0, shape[1].0);
    }

    #[test]
    fn a_launch_says_its_process() {
        assert_eq!(launched_pid("dev.trek.App: 4242\n"), Some(4242));
        assert_eq!(launched_pid("com.example.app:  77"), Some(77));
        assert_eq!(launched_pid("An error was encountered"), None);
        assert_eq!(launched_pid(""), None);
    }

    #[test]
    fn urls() {
        assert_eq!(normalize_url("apple.com"), "https://apple.com");
        assert_eq!(normalize_url("localhost:3000"), "http://localhost:3000");
        assert_eq!(normalize_url("myapp://home"), "myapp://home");
        assert_eq!(normalize_url("tel:123"), "tel:123");
    }

    #[test]
    fn fit_keeps_aspect_and_caps_at_points() {
        let l = fit(size(px(400.), px(800.)), 1206., 2622., 402., false).unwrap();
        let ratio = l.screen.size.width.as_f32() / l.screen.size.height.as_f32();
        assert!((ratio - 1206. / 2622.).abs() < 0.001);
        assert!(l.screen.size.width.as_f32() <= 402.);
        let big = fit(size(px(4000.), px(8000.)), 1206., 2622., 402., false).unwrap();
        assert!((big.screen.size.width.as_f32() - 402.).abs() < 0.01);
    }

    #[test]
    fn clicks_map_to_device_points() {
        // iPhone 17: 1206x2622 px @3x = 402x874 pt, shown 201 px wide (half size).
        let screen = Bounds {
            origin: point(px(100.), px(50.)),
            size: size(px(201.), px(437.)),
        };
        let per_px = 1206. / 3. / 201.;
        let pts = size(402., 874.);
        let (x, y) = window_to_points(screen, per_px, pts, point(px(200.5), px(268.5)));
        assert!((x - 201.).abs() < 0.01 && (y - 437.).abs() < 0.01);
        assert_eq!(
            window_to_points(screen, per_px, pts, point(px(0.), px(9999.))),
            (0., 874.)
        );
    }

    #[test]
    fn errors_pick_the_useful_line() {
        let e = b"An error was encountered processing the command (domain=com.apple.CoreSimulator.SimError, code=405):\nUnable to boot device in current state: Booted\n";
        assert_eq!(
            clean_error(e, "x"),
            "Unable to boot device in current state: Booted"
        );
        assert_eq!(clean_error(b"", "fallback"), "fallback");
    }

    /// With no Xcode, the tool says to install it, not xcrun's "unable to find utility".
    #[test]
    fn no_xcode_says_what_to_install() {
        let only_tools = clean_error(
            b"xcrun: error: unable to find utility \"simctl\", not a developer tool or in PATH\n",
            "x",
        );
        assert!(super::list_problem(only_tools).starts_with("The iOS Simulator comes with Xcode"));
        assert!(
            super::list_problem("Couldn't run simctl (is Xcode installed?): No such file")
                .starts_with("The iOS Simulator comes with Xcode")
        );
        assert_eq!(
            super::list_problem("Unable to boot device"),
            "Couldn't list simulators. Unable to boot device"
        );
    }
}
