//! Android: phones and emulators through the Android SDK's `adb` and `emulator`, on every
//! platform. The Windows and Linux counterpart of the Mac's iOS Simulator tool (and a Mac with
//! Android Studio gets it too).
//!
//! The SDK is the one Android Studio installed (`ANDROID_HOME`, its default folder), or Trek's
//! own: with none on the computer, Settings › Tools downloads platform-tools, the emulator and one
//! system image from Google's repository into Trek's local data (`own_sdk_dir`), each checked
//! against the SHA-1 the repository publishes, once the user has accepted Google's licence, and
//! makes one virtual device (an AVD) to run. Nothing here needs Java: the repository is read and
//! the AVD written the way `sdkmanager` and `avdmanager` do.
//!
//! What runs on a device goes through `adb` (`adb -s SERIAL …`): screenshots (`screencap`), the
//! screen's elements (`uiautomator dump`), taps, swipes, text and keys (`input`), installs and
//! launches. A phone plugged in over USB with USB debugging on is a device as an emulator is.

use anyhow::{Context as _, Result, anyhow, bail};
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::{Duration, Instant};

/// The name agents know Trek's Android tools by (`mcp__trek-android__android_tap`).
pub const SERVER: &str = "trek-android";
/// What Trek hands the tool servers it starts: the SDK it found (`find_sdk`), so `trek-mcp
/// android` drives the one Trek shows.
pub const ENV_SDK: &str = "TREK_ANDROID_SDK";

/// Where Google's SDK repository is (the packages' URLs are relative to it).
pub const REPOSITORY: &str = "https://dl.google.com/android/repository/";
/// The index of the SDK's own packages (platform-tools, the emulator).
pub const REPOSITORY_INDEX: &str = "https://dl.google.com/android/repository/repository2-3.xml";
/// The index of the system images with Google's APIs (Play services, Chrome, the Google apps;
/// no Play Store, so no account is needed to use one).
pub const IMAGES_INDEX: &str =
    "https://dl.google.com/android/repository/sys-img/google_apis/sys-img2-3.xml";
/// Where the system images' URLs are relative to.
pub const IMAGES_BASE: &str = "https://dl.google.com/android/repository/sys-img/google_apis/";
/// Google's terms for the SDK, which the user accepts before Trek downloads it.
pub const LICENSE_URL: &str = "https://developer.android.com/studio/terms";

/// The virtual device Trek makes when it installs the SDK.
pub const TREK_AVD: &str = "Trek_Pixel";

/// How long one `adb` call may take (an install of a large APK is the longest).
const ADB_TIMEOUT: Duration = Duration::from_secs(300);
/// How long a quick `adb` question may take.
const ADB_QUICK: Duration = Duration::from_secs(15);

fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// An Android SDK on this computer: its folder, with `platform-tools` (adb) and, if it has it,
/// `emulator`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sdk {
    pub root: PathBuf,
}

impl Sdk {
    pub fn adb(&self) -> PathBuf {
        self.root.join("platform-tools").join(exe("adb"))
    }

    pub fn emulator(&self) -> PathBuf {
        self.root.join("emulator").join(exe("emulator"))
    }

    pub fn has_adb(&self) -> bool {
        self.adb().is_file()
    }

    /// Whether it can run virtual devices (adb alone drives a phone).
    pub fn has_emulator(&self) -> bool {
        self.emulator().is_file()
    }

    /// Whether it's the one Trek downloaded.
    pub fn is_trek_own(&self) -> bool {
        self.root == own_sdk_dir()
    }

    /// A `Command` for one of its programs, with the SDK named in its environment (the emulator
    /// finds its system images through it).
    fn command(&self, program: &Path) -> std::process::Command {
        let mut c = crate::procs::command(program);
        c.env("ANDROID_HOME", &self.root)
            .env("ANDROID_SDK_ROOT", &self.root)
            .stdin(Stdio::null());
        c
    }
}

/// Where Trek puts the SDK it downloads: with what it can download again, which a roaming
/// profile doesn't copy.
pub fn own_sdk_dir() -> PathBuf {
    crate::paths::local_data_dir().join("android-sdk")
}

/// The folders an SDK is looked for in, in order: what Trek was handed (`ENV_SDK`), what the
/// environment names (`ANDROID_HOME`, then the older `ANDROID_SDK_ROOT`), where Android Studio
/// installs it on this platform, and Trek's own.
pub fn sdk_candidates(
    env: &dyn Fn(&str) -> Option<String>,
    home: &Path,
    local_app_data: Option<&Path>,
    own: &Path,
) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = [ENV_SDK, "ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .iter()
        .filter_map(|k| env(k))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .collect();
    if cfg!(windows) {
        if let Some(local) = local_app_data {
            out.push(local.join("Android").join("Sdk"));
        }
    } else if cfg!(target_os = "macos") {
        out.push(home.join("Library/Android/sdk"));
    } else {
        out.push(home.join("Android/Sdk"));
    }
    out.push(own.to_path_buf());
    out.dedup();
    out
}

/// The SDK Trek uses: the first of `sdk_candidates` with adb in it. With none, adb on the PATH
/// (platform-tools installed by a package manager) stands for one, without an emulator.
pub fn find_sdk() -> Option<Sdk> {
    let env = |k: &str| std::env::var(k).ok();
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    sdk_candidates(
        &env,
        &crate::paths::home(),
        local.as_deref(),
        &own_sdk_dir(),
    )
    .into_iter()
    .map(|root| Sdk { root })
    .find(Sdk::has_adb)
    .or_else(|| {
        let adb = crate::detect::which_now("adb")?;
        let root = adb.parent()?.parent()?.to_path_buf();
        Some(Sdk { root }).filter(Sdk::has_adb)
    })
}

/// Whether Android devices can be driven here: an SDK with adb.
pub fn available() -> bool {
    find_sdk().is_some()
}

/// Run `program` with `args`, up to `timeout`; its output whatever its exit.
fn run(mut command: std::process::Command, timeout: Duration) -> Result<Output> {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().context("couldn't start it")?;
    let started = Instant::now();
    // Read both pipes on threads, so a chatty program can't fill one and stall.
    let mut out = child.stdout.take();
    let mut err = child.stderr.take();
    let reading_out = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(o) = out.as_mut() {
            let _ = std::io::Read::read_to_end(o, &mut buf);
        }
        buf
    });
    let reading_err = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(e) = err.as_mut() {
            let _ = std::io::Read::read_to_end(e, &mut buf);
        }
        buf
    });
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            bail!("timed out after {} s", timeout.as_secs());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    Ok(Output {
        status,
        stdout: reading_out.join().unwrap_or_default(),
        stderr: reading_err.join().unwrap_or_default(),
    })
}

/// The useful line of what a failed program said.
fn said(out: &Output) -> String {
    let text =
        String::from_utf8_lossy(&out.stderr).to_string() + &String::from_utf8_lossy(&out.stdout);
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('*'))
        .find(|l| {
            let l = l.to_lowercase();
            l.contains("error") || l.contains("fail") || l.contains("not found")
        })
        .or_else(|| text.lines().map(str::trim).find(|l| !l.is_empty()))
        .unwrap_or("no output")
        .to_string()
}

/// `adb` with `args`, to the device `serial` when one is given; its standard output, raw.
pub fn adb_raw(
    sdk: &Sdk,
    serial: Option<&str>,
    args: &[&str],
    timeout: Duration,
) -> Result<Vec<u8>> {
    let mut c = sdk.command(&sdk.adb());
    if let Some(s) = serial {
        c.args(["-s", s]);
    }
    c.args(args);
    let out = run(c, timeout).with_context(|| format!("adb {}", args.join(" ")))?;
    if !out.status.success() {
        bail!("adb {}: {}", args.join(" "), said(&out));
    }
    Ok(out.stdout)
}

/// `adb_raw` as text.
pub fn adb(sdk: &Sdk, serial: Option<&str>, args: &[&str]) -> Result<String> {
    adb_raw(sdk, serial, args, ADB_TIMEOUT).map(|b| String::from_utf8_lossy(&b).into_owned())
}

fn adb_quick(sdk: &Sdk, serial: &str, args: &[&str]) -> Result<String> {
    adb_raw(sdk, Some(serial), args, ADB_QUICK).map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// What `adb devices` says of a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// A virtual device that isn't running.
    Off,
    /// Running, but Android hasn't finished starting.
    Booting,
    /// Ready to drive.
    Ready,
    /// A phone that hasn't allowed this computer's USB debugging yet (its screen asks).
    Unauthorized,
    /// adb sees it and can't reach it.
    Offline,
}

impl State {
    pub fn words(self) -> &'static str {
        match self {
            State::Off => "off",
            State::Booting => "starting",
            State::Ready => "ready",
            State::Unauthorized => "waiting for USB debugging to be allowed on the phone",
            State::Offline => "offline",
        }
    }
}

/// A phone or virtual device.
#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    /// adb's name for it while it's connected (`emulator-5554`, a phone's serial number).
    pub serial: Option<String>,
    /// The virtual device it is, for an emulator.
    pub avd: Option<String>,
    /// What to call it: the AVD's name with spaces, or the phone's model.
    pub name: String,
    pub state: State,
}

impl Device {
    pub fn is_emulator(&self) -> bool {
        self.avd.is_some()
            || self
                .serial
                .as_deref()
                .is_some_and(|s| s.starts_with("emulator-"))
    }

    /// What a tool's `device` argument matches: its serial or its AVD name.
    pub fn matches(&self, want: &str) -> bool {
        let want = want.trim();
        self.serial
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case(want))
            || self
                .avd
                .as_deref()
                .is_some_and(|a| a.eq_ignore_ascii_case(want))
            || self.name.eq_ignore_ascii_case(want)
    }
}

/// `adb devices -l`, as (serial, state word, model).
pub fn parse_adb_devices(text: &str) -> Vec<(String, String, Option<String>)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("List of devices") && !l.starts_with('*'))
        .filter_map(|l| {
            let mut words = l.split_whitespace();
            let serial = words.next()?.to_string();
            let state = words.next()?.to_string();
            let model = words
                .find_map(|w| w.strip_prefix("model:"))
                .map(|m| m.replace('_', " "));
            Some((serial, state, model))
        })
        .collect()
}

/// `emulator -list-avds`: the virtual devices' names (the emulator says other things on some
/// lines, which aren't names).
pub fn parse_avds(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| {
            !l.is_empty()
                && !l.contains(' ')
                && !l.starts_with("INFO")
                && !l.starts_with("WARNING")
                && !l.starts_with("ERROR")
        })
        .map(str::to_string)
        .collect()
}

/// An AVD's name as it's said: underscores as spaces.
pub fn avd_words(avd: &str) -> String {
    avd.replace('_', " ")
}

/// The virtual devices this SDK can run.
pub fn list_avds(sdk: &Sdk) -> Vec<String> {
    if !sdk.has_emulator() {
        return Vec::new();
    }
    let mut c = sdk.command(&sdk.emulator());
    c.arg("-list-avds");
    run(c, Duration::from_secs(30))
        .map(|o| parse_avds(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default()
}

/// The AVD a running emulator is (`adb emu avd name`).
fn avd_of(sdk: &Sdk, serial: &str) -> Option<String> {
    adb_quick(sdk, serial, &["emu", "avd", "name"])
        .ok()?
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && *l != "OK")
        .map(str::to_string)
}

/// Whether Android on `serial` has finished starting.
pub fn boot_completed(sdk: &Sdk, serial: &str) -> bool {
    adb_quick(sdk, serial, &["shell", "getprop", "sys.boot_completed"])
        .is_ok_and(|s| s.trim() == "1")
}

/// Every phone and virtual device: those adb sees, then the virtual devices that aren't running.
pub fn devices(sdk: &Sdk) -> Result<Vec<Device>> {
    let listed = adb(sdk, None, &["devices", "-l"])?;
    let mut out = Vec::new();
    for (serial, word, model) in parse_adb_devices(&listed) {
        let avd = serial
            .starts_with("emulator-")
            .then(|| avd_of(sdk, &serial))
            .flatten();
        let state = match word.as_str() {
            "device" if boot_completed(sdk, &serial) => State::Ready,
            "device" => State::Booting,
            "unauthorized" => State::Unauthorized,
            _ => State::Offline,
        };
        let name = avd
            .as_deref()
            .map(avd_words)
            .or(model)
            .unwrap_or_else(|| serial.clone());
        out.push(Device {
            serial: Some(serial),
            avd,
            name,
            state,
        });
    }
    for avd in list_avds(sdk) {
        if !out.iter().any(|d| d.avd.as_deref() == Some(avd.as_str())) {
            out.push(Device {
                serial: None,
                name: avd_words(&avd),
                avd: Some(avd),
                state: State::Off,
            });
        }
    }
    Ok(out)
}

/// Whether the emulator can use this computer's hypervisor: `Ok`, or what to do about it.
pub fn acceleration(sdk: &Sdk) -> std::result::Result<(), String> {
    let mut c = sdk.command(&sdk.emulator());
    c.arg("-accel-check");
    let out = run(c, Duration::from_secs(30)).map_err(|e| e.to_string())?;
    let text =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    if text
        .lines()
        .any(|l| l.trim().ends_with("is installed and usable."))
        || out.status.success()
    {
        return Ok(());
    }
    Err(no_acceleration_words(&text))
}

/// What to do when the emulator can't use a hypervisor, from what `-accel-check` said.
pub fn no_acceleration_words(check: &str) -> String {
    let said = check
        .lines()
        .map(str::trim)
        .filter(|l| {
            !l.is_empty() && !l.starts_with("accel") && !l.chars().all(|c| c.is_ascii_digit())
        })
        .collect::<Vec<_>>()
        .join(" ");
    let fix = if cfg!(windows) {
        "Turn on Windows Hypervisor Platform (Settings › System › Optional features › More Windows features, or `Enable-WindowsOptionalFeature -Online -FeatureName HypervisorPlatform` in an administrator PowerShell) and restart the PC."
    } else if cfg!(target_os = "linux") {
        "Turn on virtualization in the firmware and let your user use /dev/kvm (add it to the kvm group)."
    } else {
        "This Mac's hypervisor isn't usable by the emulator."
    };
    if said.is_empty() {
        format!(
            "The emulator can't use this computer's hypervisor, so it would be very slow. {fix}"
        )
    } else {
        format!(
            "The emulator can't use this computer's hypervisor ({said}), so it would be very slow. {fix}"
        )
    }
}

/// Start the virtual device `avd`, without a window of its own (Trek shows its screen). `slow`:
/// without the hypervisor (it works, slowly). Returns once it's started; `wait_ready` waits for
/// Android.
pub fn boot(sdk: &Sdk, avd: &str, slow: bool) -> Result<()> {
    if !sdk.has_emulator() {
        bail!("This Android SDK has no emulator. Install it in Settings › Tools › Android.");
    }
    let log = std::env::temp_dir().join(format!("trek-emulator-{avd}.log"));
    let file = std::fs::File::create(&log)?;
    let mut c = sdk.command(&sdk.emulator());
    c.args(["-avd", avd, "-no-window", "-no-audio", "-no-boot-anim"]);
    if slow {
        c.args(["-accel", "off"]);
    }
    c.stdout(file.try_clone()?).stderr(file);
    let mut child = c.spawn().context("Couldn't start the emulator")?;
    // A start that fails does so at once (a broken AVD, no hypervisor): wait a moment to say why.
    std::thread::sleep(Duration::from_secs(3));
    if let Some(status) = child.try_wait()? {
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        let why = text
            .lines()
            .rev()
            .map(str::trim)
            .find(|l| l.contains("ERROR") || l.contains("FATAL") || l.contains("PANIC"))
            .unwrap_or("it stopped at once")
            .to_string();
        bail!(
            "The emulator didn't start ({why}; exit {status}). Its log: {}",
            log.display()
        );
    }
    // It runs on after Trek: an emulator outlives the tool that started it, as on the Mac.
    std::mem::forget(child);
    Ok(())
}

/// Wait up to `within` for the virtual device `avd` to appear in adb and finish starting; its
/// serial.
pub fn wait_ready(sdk: &Sdk, avd: &str, within: Duration) -> Result<String> {
    let started = Instant::now();
    loop {
        if let Ok(all) = devices(sdk)
            && let Some(d) = all.iter().find(|d| {
                d.avd.as_deref() == Some(avd) && d.serial.is_some() && d.state == State::Ready
            })
        {
            return Ok(d.serial.clone().unwrap_or_default());
        }
        if started.elapsed() > within {
            bail!(
                "{} hasn't finished starting after {} s (it may still be; without the hypervisor it can take many minutes).",
                avd_words(avd),
                within.as_secs()
            );
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// Stop a running emulator.
pub fn shutdown(sdk: &Sdk, serial: &str) -> Result<()> {
    adb_quick(sdk, serial, &["emu", "kill"]).map(|_| ())
}

/// The screen as a PNG.
pub fn screencap(sdk: &Sdk, serial: &str) -> Result<Vec<u8>> {
    let png = adb_raw(
        sdk,
        Some(serial),
        &["exec-out", "screencap", "-p"],
        Duration::from_secs(30),
    )?;
    if !png.starts_with(b"\x89PNG") {
        bail!(
            "The device's screenshot isn't a picture (is the screen locked or the device starting?)"
        );
    }
    Ok(png)
}

/// Text for `adb shell input text`: spaces as `%s`, and what the device's shell would read
/// otherwise escaped. Characters outside ASCII aren't typed by `input text`, so they're left out
/// (and counted by the caller).
pub fn input_text_arg(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            ' ' => out.push_str("%s"),
            '%' => out.push_str("\\%"),
            c if c.is_ascii_alphanumeric() => out.push(c),
            c if c.is_ascii() && !c.is_ascii_control() => {
                out.push('\\');
                out.push(c);
            }
            _ => {}
        }
    }
    out
}

pub fn tap(sdk: &Sdk, serial: &str, x: f64, y: f64) -> Result<()> {
    let (x, y) = (
        format!("{}", x.round() as i64),
        format!("{}", y.round() as i64),
    );
    adb_quick(sdk, serial, &["shell", "input", "tap", &x, &y]).map(|_| ())
}

pub fn long_press(sdk: &Sdk, serial: &str, x: f64, y: f64) -> Result<()> {
    swipe(sdk, serial, (x, y), (x, y), 700)
}

pub fn swipe(sdk: &Sdk, serial: &str, from: (f64, f64), to: (f64, f64), ms: u64) -> Result<()> {
    let n = |v: f64| format!("{}", v.round() as i64);
    adb_quick(
        sdk,
        serial,
        &[
            "shell",
            "input",
            "swipe",
            &n(from.0),
            &n(from.1),
            &n(to.0),
            &n(to.1),
            &ms.to_string(),
        ],
    )
    .map(|_| ())
}

/// Type `s` into what has the focus; how many characters couldn't be typed (outside ASCII).
pub fn type_text(sdk: &Sdk, serial: &str, s: &str) -> Result<usize> {
    let skipped = s
        .chars()
        .filter(|c| !c.is_ascii() || (c.is_ascii_control() && *c != '\n'))
        .count();
    // `input text` types a line at a time; Enter between lines.
    for (i, line) in s.split('\n').enumerate() {
        if i > 0 {
            key(sdk, serial, "KEYCODE_ENTER")?;
        }
        let arg = input_text_arg(line);
        if !arg.is_empty() {
            adb_quick(sdk, serial, &["shell", "input", "text", &arg])?;
        }
    }
    Ok(skipped)
}

/// The key a name means: back, home, recents, enter, delete, power, volume up and down, menu,
/// tab, escape; or a `KEYCODE_…` itself.
pub fn keycode(name: &str) -> Option<&'static str> {
    Some(
        match name.trim().to_lowercase().replace([' ', '-'], "_").as_str() {
            "back" => "KEYCODE_BACK",
            "home" => "KEYCODE_HOME",
            "recents" | "app_switch" | "overview" => "KEYCODE_APP_SWITCH",
            "enter" | "return" => "KEYCODE_ENTER",
            "delete" | "backspace" | "del" => "KEYCODE_DEL",
            "forward_delete" => "KEYCODE_FORWARD_DEL",
            "power" | "lock" => "KEYCODE_POWER",
            "volume_up" => "KEYCODE_VOLUME_UP",
            "volume_down" => "KEYCODE_VOLUME_DOWN",
            "menu" => "KEYCODE_MENU",
            "tab" => "KEYCODE_TAB",
            "escape" | "esc" => "KEYCODE_ESCAPE",
            "up" => "KEYCODE_DPAD_UP",
            "down" => "KEYCODE_DPAD_DOWN",
            "left" => "KEYCODE_DPAD_LEFT",
            "right" => "KEYCODE_DPAD_RIGHT",
            "search" => "KEYCODE_SEARCH",
            _ => return None,
        },
    )
}

/// Press a key (`keycode`'s names, or a `KEYCODE_…`).
pub fn key(sdk: &Sdk, serial: &str, name: &str) -> Result<()> {
    let code = keycode(name)
        .map(str::to_string)
        .or_else(|| {
            let n = name.trim().to_uppercase();
            (n.starts_with("KEYCODE_") && n[8..].chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
                .then_some(n)
        })
        .ok_or_else(|| anyhow!("Unknown key {name:?}: use back, home, recents, enter, delete, power, volume up or down, tab, escape, or a KEYCODE_ name"))?;
    adb_quick(sdk, serial, &["shell", "input", "keyevent", &code]).map(|_| ())
}

/// The screen's elements as `uiautomator` writes them (XML).
pub fn ui_dump(sdk: &Sdk, serial: &str) -> Result<String> {
    let out = adb_raw(
        sdk,
        Some(serial),
        &["exec-out", "uiautomator", "dump", "/dev/tty"],
        Duration::from_secs(30),
    )?;
    let text = String::from_utf8_lossy(&out);
    let start = text
        .find("<?xml")
        .or_else(|| text.find("<hierarchy"))
        .ok_or_else(|| {
            anyhow!(
                "The device didn't give its screen's elements ({})",
                text.trim()
            )
        })?;
    let end = text
        .rfind("</hierarchy>")
        .map(|e| e + "</hierarchy>".len())
        .unwrap_or(text.len());
    Ok(text[start..end].to_string())
}

/// Install an APK (replacing an installed one, test builds allowed).
pub fn install_apk(sdk: &Sdk, serial: &str, apk: &Path) -> Result<()> {
    let apk = apk.to_string_lossy();
    let out = adb(sdk, Some(serial), &["install", "-r", "-t", &apk])?;
    if out.contains("Failure") {
        bail!("{}", out.trim());
    }
    Ok(())
}

/// Launch an installed app by its package name.
pub fn launch(sdk: &Sdk, serial: &str, package: &str) -> Result<()> {
    if !package
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
    {
        bail!("{package:?} isn't a package name (like com.example.app)");
    }
    let out = adb_quick(
        sdk,
        serial,
        &[
            "shell",
            "monkey",
            "-p",
            package,
            "-c",
            "android.intent.category.LAUNCHER",
            "1",
        ],
    )?;
    if out.contains("No activities found") {
        bail!("{package} isn't installed, or has nothing to launch");
    }
    Ok(())
}

/// Open a URL (a web link or an app's own scheme).
pub fn open_url(sdk: &Sdk, serial: &str, url: &str) -> Result<()> {
    if url
        .chars()
        .any(|c| c.is_whitespace() || c == '\'' || c == '"')
    {
        bail!("{url:?} isn't a URL");
    }
    let quoted = format!("'{url}'");
    adb_quick(
        sdk,
        serial,
        &[
            "shell",
            "am",
            "start",
            "-a",
            "android.intent.action.VIEW",
            "-d",
            &quoted,
        ],
    )
    .map(|_| ())
}

/// The screen's size in pixels (`wm size`; an override wins).
pub fn screen_size(sdk: &Sdk, serial: &str) -> Option<(u32, u32)> {
    let text = adb_quick(sdk, serial, &["shell", "wm", "size"]).ok()?;
    let line = text
        .lines()
        .find(|l| l.starts_with("Override size"))
        .or_else(|| text.lines().find(|l| l.starts_with("Physical size")))?;
    let (w, h) = line.split(':').nth(1)?.trim().split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

// ---------- Installing the SDK ----------

/// One archive of a repository package.
#[derive(Debug, Clone, PartialEq)]
pub struct Archive {
    pub host_os: Option<String>,
    pub host_arch: Option<String>,
    pub url: String,
    pub size: u64,
    pub sha1: String,
}

/// A package in one of Google's repository indexes.
#[derive(Debug, Clone, PartialEq)]
pub struct RemotePackage {
    /// `platform-tools`, `emulator`, `system-images;android-35;google_apis;x86_64`.
    pub path: String,
    pub display: String,
    pub revision: Vec<u32>,
    /// `channel-0` is stable.
    pub channel: String,
    pub license: String,
    pub archives: Vec<Archive>,
}

/// The text inside the first `<name>` (or `<name …>`, with attributes) of `block`.
fn tag<'a>(block: &'a str, name: &str) -> Option<&'a str> {
    let close = format!("</{name}>");
    let start = [format!("<{name}>"), format!("<{name} ")]
        .iter()
        .filter_map(|open| block.find(open.as_str()))
        .min()?;
    let start = start + block[start..].find('>')? + 1;
    let end = block[start..].find(&close)? + start;
    Some(block[start..end].trim())
}

fn attr<'a>(block: &'a str, element: &str, name: &str) -> Option<&'a str> {
    let at = block.find(&format!("<{element} "))?;
    let rest = &block[at..];
    let rest = &rest[..rest.find('>')?];
    let key = format!("{name}=\"");
    let start = rest.find(&key)? + key.len();
    let end = rest[start..].find('"')? + start;
    Some(&rest[start..end])
}

/// The packages of a repository index (`repository2-3.xml`, a `sys-img2-3.xml`).
pub fn parse_repository(xml: &str) -> Vec<RemotePackage> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<remotePackage ") {
        let after = &rest[start..];
        let Some(end) = after.find("</remotePackage>") else {
            break;
        };
        let block = &after[..end];
        rest = &after[end..];
        let Some(path) = attr(block, "remotePackage", "path") else {
            continue;
        };
        let revision = tag(block, "revision")
            .map(|r| {
                ["major", "minor", "micro"]
                    .iter()
                    .filter_map(|k| tag(r, k).and_then(|v| v.parse().ok()))
                    .collect()
            })
            .unwrap_or_default();
        let mut archives = Vec::new();
        let mut arest = tag(block, "archives").unwrap_or("");
        while let Some(a) = arest.find("<archive>") {
            let after = &arest[a..];
            let Some(e) = after.find("</archive>") else {
                break;
            };
            let one = &after[..e];
            arest = &after[e..];
            let Some(complete) = tag(one, "complete") else {
                continue;
            };
            let (Some(url), Some(sha1)) = (tag(complete, "url"), tag(complete, "checksum")) else {
                continue;
            };
            archives.push(Archive {
                host_os: tag(one, "host-os").map(str::to_string),
                host_arch: tag(one, "host-arch").map(str::to_string),
                url: url.to_string(),
                size: tag(complete, "size")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0),
                sha1: sha1.to_lowercase(),
            });
        }
        out.push(RemotePackage {
            path: path.to_string(),
            display: tag(block, "display-name").unwrap_or(path).to_string(),
            revision,
            channel: attr(block, "channelRef", "ref")
                .unwrap_or("channel-0")
                .to_string(),
            license: attr(block, "uses-license", "ref").unwrap_or("").to_string(),
            archives,
        });
    }
    out
}

/// A license's text in a repository index.
pub fn license_text(xml: &str, id: &str) -> Option<String> {
    let open = format!("<license id=\"{id}\"");
    let start = xml.find(&open)?;
    let body = &xml[start..];
    let body = &body[body.find('>')? + 1..];
    let end = body.find("</license>")?;
    Some(
        body[..end]
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&")
            .trim()
            .to_string(),
    )
}

/// The repository's name for this computer's system (`std::env::consts::OS`).
fn host_os(os: &str) -> &str {
    match os {
        "macos" => "macosx",
        other => other,
    }
}

/// The repository's name for this computer's processor (`std::env::consts::ARCH`).
fn host_arch(arch: &str) -> &str {
    match arch {
        "x86_64" => "x64",
        other => other,
    }
}

/// The system image's processor for one of this computer's (`std::env::consts::ARCH`).
pub fn image_abi(arch: &str) -> &'static str {
    match arch {
        "aarch64" => "arm64-v8a",
        _ => "x86_64",
    }
}

/// The archive of `p` for this computer, if it has one: one for any computer, or for this one's
/// system (and processor, where they're split by it).
fn archive_for<'a>(p: &'a RemotePackage, os: &str, arch: &str) -> Option<&'a Archive> {
    let (os, arch) = (host_os(os), host_arch(arch));
    p.archives.iter().find(|a| {
        a.host_os.as_deref().is_none_or(|o| o == os)
            && a.host_arch.as_deref().is_none_or(|h| h == arch)
    })
}

/// A download that puts one package in place.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// The package's path (`emulator`), and where it goes in the SDK (`emulator`).
    pub path: String,
    pub display: String,
    pub dest: PathBuf,
    pub url: String,
    pub size: u64,
    pub sha1: String,
    pub license: String,
}

/// What installing takes: the packages, and the system image's API level and processor for the
/// virtual device.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub parts: Vec<Part>,
    pub api: u32,
    pub abi: String,
    /// The licenses the user accepts, as (id, text).
    pub licenses: Vec<(String, String)>,
}

impl Plan {
    pub fn bytes(&self) -> u64 {
        self.parts.iter().map(|p| p.size).sum()
    }

    /// "about 2.2 GB", for the words in front of the button.
    pub fn size_text(&self) -> String {
        size_words(self.bytes())
    }

    /// The system image's folder, relative to the SDK.
    pub fn image_dir(&self) -> String {
        format!(
            "system-images/android-{}/google_apis/{}/",
            self.api, self.abi
        )
    }
}

pub fn size_words(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("about {:.1} GB", bytes as f64 / 1e9)
    } else {
        format!("about {} MB", bytes.div_ceil(1_000_000))
    }
}

/// The newest stable package at `path` with an archive for this computer.
fn newest<'a>(
    pkgs: &'a [RemotePackage],
    path: &str,
    os: &str,
    arch: &str,
) -> Option<&'a RemotePackage> {
    pkgs.iter()
        .filter(|p| {
            p.path == path && p.channel == "channel-0" && archive_for(p, os, arch).is_some()
        })
        .max_by(|a, b| a.revision.cmp(&b.revision))
}

fn part(p: &RemotePackage, base: &str, dest: PathBuf, os: &str, arch: &str) -> Option<Part> {
    let a = archive_for(p, os, arch)?;
    Some(Part {
        path: p.path.clone(),
        display: p.display.clone(),
        dest,
        url: if a.url.starts_with("http") {
            a.url.clone()
        } else {
            format!("{base}{}", a.url)
        },
        size: a.size,
        sha1: a.sha1.clone(),
        license: p.license.clone(),
    })
}

/// The newest stable API level whose Google APIs image runs on this processor, at most `most`
/// (the newest images want more than a computer without much memory has).
fn newest_image<'a>(
    images: &'a [RemotePackage],
    abi: &str,
    most: u32,
) -> Option<(u32, &'a RemotePackage)> {
    images
        .iter()
        .filter(|p| p.channel == "channel-0")
        .filter_map(|p| {
            let mut parts = p.path.split(';');
            let (kind, platform, tag, image_abi) =
                (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
            let api: u32 = platform.strip_prefix("android-")?.parse().ok()?;
            (kind == "system-images" && tag == "google_apis" && image_abi == abi && api <= most)
                .then_some((api, p))
        })
        .max_by(|(a, pa), (b, pb)| a.cmp(b).then(pa.revision.cmp(&pb.revision)))
}

/// The newest API level Trek installs: the one before the newest has had its first fixes, and
/// runs in less memory.
pub const MOST_API: u32 = 35;

/// What installing the SDK into `sdk` takes, from the two indexes: platform-tools and the
/// emulator where they aren't there yet, and the system image. `os` and `arch` are
/// `std::env::consts`'.
pub fn plan_from(repository: &str, images: &str, sdk: &Path, os: &str, arch: &str) -> Result<Plan> {
    let pkgs = parse_repository(repository);
    let imgs = parse_repository(images);
    let mut parts = Vec::new();
    for path in ["platform-tools", "emulator"] {
        let p = newest(&pkgs, path, os, arch)
            .ok_or_else(|| anyhow!("Google's repository has no {path} for this computer"))?;
        if !sdk.join(path).join("source.properties").is_file() {
            parts.push(part(p, REPOSITORY, PathBuf::from(path), os, arch).expect("an archive"));
        }
    }
    let abi = image_abi(arch);
    let (api, img) = newest_image(&imgs, abi, MOST_API).ok_or_else(|| {
        anyhow!("Google's repository has no system image for this computer's processor")
    })?;
    let dest = PathBuf::from(format!("system-images/android-{api}/google_apis/{abi}"));
    if !sdk.join(&dest).join("source.properties").is_file() {
        parts.push(
            part(img, IMAGES_BASE, dest, os, arch)
                .ok_or_else(|| anyhow!("The system image has no download"))?,
        );
    }
    let mut licenses: Vec<(String, String)> = Vec::new();
    for p in &parts {
        if p.license.is_empty() || licenses.iter().any(|(id, _)| *id == p.license) {
            continue;
        }
        let text = license_text(repository, &p.license)
            .or_else(|| license_text(images, &p.license))
            .unwrap_or_default();
        licenses.push((p.license.clone(), text));
    }
    Ok(Plan {
        parts,
        api,
        abi: abi.to_string(),
        licenses,
    })
}

/// How far an install has got.
#[derive(Debug, Clone, PartialEq)]
pub enum Progress {
    Reading,
    Downloading { what: String, done: u64, total: u64 },
    Unpacking { what: String },
    MakingDevice,
}

impl Progress {
    pub fn label(&self) -> String {
        match self {
            Progress::Reading => "Reading Google's repository…".into(),
            Progress::Downloading { what, done, total } if *total > 0 => {
                format!("Downloading {what} · {}%", (done * 100 / total).min(99))
            }
            Progress::Downloading { what, done, .. } => {
                format!("Downloading {what} · {:.0} MB", *done as f64 / 1e6)
            }
            Progress::Unpacking { what } => format!("Unpacking {what}…"),
            Progress::MakingDevice => "Making the virtual device…".into(),
        }
    }
}

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .user_agent(format!("Trek/{}", crate::VERSION))
        .build()?)
}

async fn get_text(client: &reqwest::Client, url: &str) -> Result<String> {
    Ok(client
        .get(url)
        .send()
        .await
        .context("Couldn't reach Google's Android repository. Check your internet connection, then try again.")?
        .error_for_status()?
        .text()
        .await?)
}

/// What installing into `sdk` would take now.
pub async fn plan(sdk: &Path) -> Result<Plan> {
    let client = client()?;
    let repository = get_text(&client, REPOSITORY_INDEX).await?;
    let images = get_text(&client, IMAGES_INDEX).await?;
    plan_from(
        &repository,
        &images,
        sdk,
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
}

/// Install `plan` into the SDK folder `sdk` (each download checked against its SHA-1, unpacked
/// beside where it goes, then moved into place), then make Trek's virtual device in `avd_home`
/// if there's none of that name. Never from a test process unless `sdk` is given by the test.
pub async fn install_sdk(
    sdk: &Path,
    avd_home: &Path,
    plan: &Plan,
    progress: &(dyn Fn(Progress) + Send + Sync),
) -> Result<()> {
    use sha1::Digest as _;
    use tokio::io::AsyncWriteExt as _;
    std::fs::create_dir_all(sdk)?;
    let client = client()?;
    let total = plan.bytes();
    let mut base = 0u64;
    for p in &plan.parts {
        let download = sdk.join(format!(".download-{}", std::process::id()));
        let result: Result<()> = async {
            let mut resp = client
                .get(&p.url)
                .send()
                .await
                .context(
                    "Couldn't reach the download. Check your internet connection, then try again.",
                )?
                .error_for_status()
                .context("The download isn't there")?;
            let mut out = tokio::fs::File::create(&download).await?;
            let mut hasher = sha1::Sha1::new();
            let (mut done, mut shown) = (0u64, 0u64);
            progress(Progress::Downloading {
                what: p.display.clone(),
                done: base,
                total,
            });
            while let Some(chunk) = resp.chunk().await.context("The download was cut off")? {
                done += chunk.len() as u64;
                hasher.update(&chunk);
                out.write_all(&chunk).await?;
                if done - shown >= (total / 200).max(1 << 20) {
                    shown = done;
                    progress(Progress::Downloading {
                        what: p.display.clone(),
                        done: base + done,
                        total: total.max(base + done),
                    });
                }
            }
            out.flush().await?;
            drop(out);
            base += p.size.max(done);
            if !hex::encode(hasher.finalize()).eq_ignore_ascii_case(&p.sha1) {
                bail!(
                    "{} doesn't match its published checksum, so it wasn't installed",
                    p.display
                );
            }
            progress(Progress::Unpacking {
                what: p.display.clone(),
            });
            let (archive, dest) = (download.clone(), sdk.join(&p.dest));
            tokio::task::spawn_blocking(move || unpack_into(&archive, &dest)).await??;
            Ok(())
        }
        .await;
        let _ = std::fs::remove_file(&download);
        result?;
    }
    // The emulator looks for these two folders to call the SDK one.
    std::fs::create_dir_all(sdk.join("platforms"))?;
    std::fs::create_dir_all(sdk.join("platform-tools"))?;
    progress(Progress::MakingDevice);
    if !avd_home.join(format!("{TREK_AVD}.ini")).is_file() {
        create_avd(avd_home, TREK_AVD, plan.api, &plan.abi)?;
    }
    Ok(())
}

/// Unpack a package's zip into `dest`: its one top folder's contents (`emulator/…` into
/// `emulator`), staged beside `dest` and moved into place, replacing what was there.
pub fn unpack_into(archive: &Path, dest: &Path) -> Result<()> {
    let parent = dest
        .parent()
        .ok_or_else(|| anyhow!("no folder for {}", dest.display()))?;
    std::fs::create_dir_all(parent)?;
    let staging = parent.join(format!(
        ".unpack-{}-{}",
        dest.file_name().and_then(|n| n.to_str()).unwrap_or("pkg"),
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&staging);
    let result: Result<()> = (|| {
        let mut zip = zip::ZipArchive::new(std::io::BufReader::new(std::fs::File::open(archive)?))
            .map_err(|_| anyhow!("The download isn't an archive Trek can open"))?;
        for i in 0..zip.len() {
            let mut entry = zip
                .by_index(i)
                .map_err(|e| anyhow!("Couldn't unpack it: {e}"))?;
            let Some(name) = entry.enclosed_name() else {
                continue;
            };
            // Without its top folder.
            let mut parts = name.components();
            parts.next();
            let rel: PathBuf = parts.collect();
            if rel.as_os_str().is_empty() {
                continue;
            }
            let to = staging.join(&rel);
            if entry.is_dir() {
                std::fs::create_dir_all(&to)?;
                continue;
            }
            if let Some(p) = to.parent() {
                std::fs::create_dir_all(p)?;
            }
            let mut file = std::fs::File::create(&to)?;
            std::io::copy(&mut entry, &mut file)?;
            #[cfg(unix)]
            if let Some(mode) = entry.unix_mode() {
                use std::os::unix::fs::PermissionsExt as _;
                std::fs::set_permissions(&to, std::fs::Permissions::from_mode(mode & 0o777))?;
            }
        }
        if dest.exists() {
            std::fs::remove_dir_all(dest)?;
        }
        std::fs::rename(&staging, dest)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    result
}

/// Where virtual devices are kept, as the Android tools read it.
pub fn avd_home() -> PathBuf {
    let var = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    var("ANDROID_AVD_HOME")
        .or_else(|| var("ANDROID_USER_HOME").map(|h| h.join("avd")))
        .or_else(|| var("ANDROID_SDK_HOME").map(|h| h.join(".android").join("avd")))
        .unwrap_or_else(|| crate::paths::home().join(".android").join("avd"))
}

/// The `config.ini` of a virtual device on the system image `api`/`abi`: a phone of a Pixel's
/// size, with a keyboard so a computer's typing reaches it.
pub fn avd_config(name: &str, api: u32, abi: &str) -> String {
    let arch = if abi.starts_with("arm64") {
        "arm64"
    } else {
        abi
    };
    format!(
        "avd.ini.encoding=UTF-8\n\
         AvdId={name}\n\
         avd.ini.displayname={display}\n\
         abi.type={abi}\n\
         hw.cpu.arch={arch}\n\
         image.sysdir.1=system-images/android-{api}/google_apis/{abi}/\n\
         tag.id=google_apis\n\
         tag.display=Google APIs\n\
         target=android-{api}\n\
         hw.lcd.width=1080\n\
         hw.lcd.height=2400\n\
         hw.lcd.density=420\n\
         hw.keyboard=yes\n\
         hw.ramSize=2048\n\
         vm.heapSize=256\n\
         disk.dataPartition.size=6G\n\
         hw.gpu.enabled=yes\n\
         hw.gpu.mode=auto\n\
         fastboot.forceColdBoot=no\n\
         PlayStore.enabled=false\n",
        display = avd_words(name),
    )
}

/// Make the virtual device `name` in `home` (what `avdmanager create avd` writes).
pub fn create_avd(home: &Path, name: &str, api: u32, abi: &str) -> Result<()> {
    let dir = home.join(format!("{name}.avd"));
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("config.ini"), avd_config(name, api, abi))?;
    std::fs::write(
        home.join(format!("{name}.ini")),
        format!(
            "avd.ini.encoding=UTF-8\npath={}\npath.rel=avd/{name}.avd\ntarget=android-{api}\n",
            dir.display()
        ),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPO: &str = r#"<sdk:sdk-repository>
<license id="android-sdk-license" type="text">Terms &amp; conditions.</license>
<channel id="channel-0">stable</channel>
<remotePackage path="platform-tools">
  <revision><major>37</major><minor>0</minor><micro>4</micro></revision>
  <display-name>Android SDK Platform-Tools</display-name>
  <uses-license ref="android-sdk-preview-license"/>
  <channelRef ref="channel-2"/>
  <archives><archive><complete><size>1</size><checksum type="sha1">AA</checksum><url>pt-37.0.4-win.zip</url></complete><host-os>windows</host-os></archive></archives>
</remotePackage>
<remotePackage path="platform-tools">
  <revision><major>37</major><minor>0</minor><micro>3</micro></revision>
  <display-name>Android SDK Platform-Tools</display-name>
  <uses-license ref="android-sdk-license"/>
  <channelRef ref="channel-0"/>
  <archives>
    <archive><complete><size>9</size><checksum type="sha1">bb</checksum><url>pt-37.0.3-linux.zip</url></complete><host-os>linux</host-os></archive>
    <archive><complete><size>8</size><checksum type="sha1">cc</checksum><url>pt-37.0.3-win.zip</url></complete><host-os>windows</host-os></archive>
  </archives>
</remotePackage>
<remotePackage path="emulator">
  <revision><major>36</major><minor>1</minor><micro>2</micro></revision>
  <display-name>Android Emulator</display-name>
  <uses-license ref="android-sdk-license"/>
  <channelRef ref="channel-0"/>
  <archives>
    <archive><complete><size>400</size><checksum type="sha1">dd</checksum><url>emu-win.zip</url></complete><host-os>windows</host-os><host-arch>x64</host-arch></archive>
    <archive><complete><size>300</size><checksum type="sha1">ee</checksum><url>emu-mac-arm.zip</url></complete><host-os>macosx</host-os><host-arch>aarch64</host-arch></archive>
  </archives>
</remotePackage>
</sdk:sdk-repository>"#;

    const IMAGES: &str = r#"<sdk:sdk-sys-img>
<remotePackage path="system-images;android-36;google_apis;x86_64">
  <revision><major>3</major></revision><display-name>36 image</display-name>
  <uses-license ref="android-sdk-license"/><channelRef ref="channel-0"/>
  <archives><archive><complete><size>2000</size><checksum type="sha1">f6</checksum><url>x86_64-36_r03.zip</url></complete></archive></archives>
</remotePackage>
<remotePackage path="system-images;android-35;google_apis;x86_64">
  <revision><major>9</major></revision><display-name>Google APIs Intel x86_64 Atom System Image</display-name>
  <uses-license ref="android-sdk-license"/><channelRef ref="channel-0"/>
  <archives><archive><complete><size>1700</size><checksum type="sha1">f5</checksum><url>x86_64-35_r09.zip</url></complete></archive></archives>
</remotePackage>
<remotePackage path="system-images;android-35;google_apis;arm64-v8a">
  <revision><major>9</major></revision><display-name>arm image</display-name>
  <uses-license ref="android-sdk-license"/><channelRef ref="channel-0"/>
  <archives><archive><complete><size>1600</size><checksum type="sha1">a5</checksum><url>arm64-v8a-35_r09.zip</url></complete></archive></archives>
</remotePackage>
<remotePackage path="system-images;android-Baklava;google_apis;x86_64">
  <revision><major>1</major></revision><display-name>preview</display-name>
  <uses-license ref="android-sdk-preview-license"/><channelRef ref="channel-0"/>
  <archives><archive><complete><size>1</size><checksum type="sha1">00</checksum><url>b.zip</url></complete></archive></archives>
</remotePackage>
</sdk:sdk-sys-img>"#;

    #[test]
    fn a_plan_takes_the_stable_tools_and_the_newest_image_trek_installs_for_this_computer() {
        let sdk = std::env::temp_dir().join(format!("trek-android-plan-{}", std::process::id()));
        let plan = plan_from(REPO, IMAGES, &sdk, "windows", "x86_64").unwrap();
        let urls: Vec<&str> = plan.parts.iter().map(|p| p.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://dl.google.com/android/repository/pt-37.0.3-win.zip",
                "https://dl.google.com/android/repository/emu-win.zip",
                "https://dl.google.com/android/repository/sys-img/google_apis/x86_64-35_r09.zip",
            ],
            "the stable platform-tools (not the newer dev one), Windows' emulator, API 35 (not 36, not a preview)"
        );
        assert_eq!(
            plan.parts[2].dest,
            PathBuf::from("system-images/android-35/google_apis/x86_64")
        );
        assert_eq!(
            plan.image_dir(),
            "system-images/android-35/google_apis/x86_64/"
        );
        assert_eq!(plan.bytes(), 8 + 400 + 1700);
        assert_eq!(
            plan.licenses,
            vec![(
                "android-sdk-license".to_string(),
                "Terms & conditions.".to_string()
            )]
        );
        // An Arm Mac gets its own emulator and image.
        let mac = plan_from(REPO, IMAGES, &sdk, "macos", "aarch64");
        assert!(
            mac.is_err(),
            "no stable platform-tools for a Mac in this index"
        );
        let parsed = parse_repository(REPO);
        let emu = parsed.iter().find(|p| p.path == "emulator").unwrap();
        assert_eq!(
            archive_for(emu, "macos", "aarch64").unwrap().url,
            "emu-mac-arm.zip"
        );
        assert!(archive_for(emu, "linux", "x86_64").is_none());
    }

    #[test]
    fn what_is_installed_already_isnt_downloaded_again() {
        let sdk = std::env::temp_dir().join(format!("trek-android-have-{}", std::process::id()));
        std::fs::create_dir_all(sdk.join("platform-tools")).unwrap();
        std::fs::write(
            sdk.join("platform-tools/source.properties"),
            "Pkg.Revision=37",
        )
        .unwrap();
        let plan = plan_from(REPO, IMAGES, &sdk, "windows", "x86_64").unwrap();
        assert_eq!(
            plan.parts
                .iter()
                .map(|p| p.path.as_str())
                .collect::<Vec<_>>(),
            ["emulator", "system-images;android-35;google_apis;x86_64"]
        );
        let _ = std::fs::remove_dir_all(&sdk);
    }

    #[test]
    fn adb_and_the_emulator_are_read() {
        let devices = parse_adb_devices(
            "* daemon started successfully\nList of devices attached\nemulator-5554          device product:sdk_gphone64_x86_64 model:sdk_gphone64_x86_64 device:emu64xa transport_id:1\nR58M123ABC unauthorized usb:1-1 transport_id:2\n\n",
        );
        assert_eq!(
            devices,
            vec![
                (
                    "emulator-5554".into(),
                    "device".into(),
                    Some("sdk gphone64 x86 64".into())
                ),
                ("R58M123ABC".into(), "unauthorized".into(), None),
            ]
        );
        assert_eq!(
            parse_avds("INFO    | Storing crashdata in: C:\\x\nPixel_8_API_35\nTrek_Pixel\n"),
            ["Pixel_8_API_35", "Trek_Pixel"]
        );
        assert_eq!(avd_words("Pixel_8_API_35"), "Pixel 8 API 35");
    }

    #[test]
    fn typed_text_reaches_the_device_as_its_shell_reads_it() {
        assert_eq!(input_text_arg("hello world"), "hello%sworld");
        assert_eq!(
            input_text_arg("a&b's \"c\" 50%"),
            "a\\&b\\'s%s\\\"c\\\"%s50\\%"
        );
        assert_eq!(
            input_text_arg("héllo"),
            "hllo",
            "what input text can't type is left out"
        );
        assert_eq!(keycode("Back"), Some("KEYCODE_BACK"));
        assert_eq!(keycode("volume up"), Some("KEYCODE_VOLUME_UP"));
        assert_eq!(keycode("nope"), None);
    }

    #[test]
    fn the_sdk_is_looked_for_where_the_environment_and_android_studio_put_it() {
        let env = |k: &str| (k == "ANDROID_HOME").then(|| "D:\\sdk".to_string());
        let found = sdk_candidates(
            &env,
            Path::new("/home/u"),
            Some(Path::new("C:\\Users\\u\\AppData\\Local")),
            Path::new("/own"),
        );
        assert_eq!(found.first(), Some(&PathBuf::from("D:\\sdk")));
        assert_eq!(found.last(), Some(&PathBuf::from("/own")));
        if cfg!(windows) {
            assert!(
                found.contains(
                    &PathBuf::from("C:\\Users\\u\\AppData\\Local")
                        .join("Android")
                        .join("Sdk")
                )
            );
        }
    }

    #[test]
    fn a_virtual_device_is_written_as_avdmanager_writes_one() {
        let home = std::env::temp_dir().join(format!("trek-avd-{}", std::process::id()));
        create_avd(&home, "Trek_Pixel", 35, "x86_64").unwrap();
        let config = std::fs::read_to_string(home.join("Trek_Pixel.avd/config.ini")).unwrap();
        assert!(config.contains("image.sysdir.1=system-images/android-35/google_apis/x86_64/\n"));
        assert!(config.contains("avd.ini.displayname=Trek Pixel\n"));
        assert!(config.contains("hw.keyboard=yes\n"));
        let ini = std::fs::read_to_string(home.join("Trek_Pixel.ini")).unwrap();
        assert!(ini.contains("target=android-35\n"));
        assert!(ini.contains(&format!("path={}", home.join("Trek_Pixel.avd").display())));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_hypervisor_missing_says_how_to_turn_it_on() {
        let words = no_acceleration_words("accel:\n0\nWHPX(10.0.26300) is not installed.\naccel\n");
        assert!(
            words.contains("WHPX(10.0.26300) is not installed."),
            "{words}"
        );
        if cfg!(windows) {
            assert!(words.contains("Windows Hypervisor Platform"), "{words}");
        }
    }

    /// Downloads the real SDK into the folder `TREK_ANDROID_TEST_SDK` names (and its AVD into
    /// `TREK_ANDROID_TEST_AVD`): run by hand, `cargo test -p trek-core android::tests::installs
    /// -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn installs_the_real_sdk_into_a_folder_of_its_own() {
        let sdk =
            PathBuf::from(std::env::var("TREK_ANDROID_TEST_SDK").expect("TREK_ANDROID_TEST_SDK"));
        let avds =
            PathBuf::from(std::env::var("TREK_ANDROID_TEST_AVD").expect("TREK_ANDROID_TEST_AVD"));
        crate::runtime().block_on(async {
            let plan = plan(&sdk).await.unwrap();
            println!("{} parts, {}", plan.parts.len(), plan.size_text());
            install_sdk(&sdk, &avds, &plan, &|p| println!("{}", p.label()))
                .await
                .unwrap();
        });
        let s = Sdk { root: sdk };
        assert!(s.has_adb() && s.has_emulator());
        assert!(avds.join("Trek_Pixel.ini").is_file());
    }
}
