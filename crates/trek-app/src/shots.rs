//! Design review without Screen Recording: a build with the `shots` feature watches
//! `$TREK_SHOT_DIR/cmd` and runs the commands it finds there, one per line, against the main
//! window, then deletes the file. `shot <name>` draws the window's current frame to
//! `<name>.png` in that folder; see-through areas (liquid glass) are laid over `$TREK_SHOT_UNDER`,
//! blurred, as macOS would show the desktop. Run it with `TREK_FORCE_ACTIVE=1` so a window kept
//! behind others still draws. When `TREK_SHOT_DIR` is set the process is isolated (see
//! `trek_core::paths::isolate`): the Keychain stays untouched and only the mock agent runs, so a
//! manifest can never reach a real agent or a real account.
//!
//! A batch ends by writing `done` in the same folder: `ok`, or one `err <line>: <message>` per
//! command that failed. Drivers must remove a stale `done` before writing `cmd`, and write `cmd`
//! atomically (a temp file renamed into place) so a half-written batch is never run.
//!
//! Commands: `route draft|no-project|basecamp|notes|appearance|settings:<page>|thread:<id>|title:<q>|project:<path>|first`,
//! `send <prompt>`, `attach <path>[|<path>…]` (into the main composer, as a drop: images as thumbnails, other files as tiles), `note text <markdown>|image <path>…|mode write|split|preview` (Notes; see `run`), `project <folder>` (added, and a draft in it), `diff` (the latest turn's changes in the Git tool),
//! `pair` (a pairing code, its link written to `pair.txt`), `pair-phone [name]|leave` (a stand-in iPhone paired over the protocol, connected or gone), `heic-demo` (an iPhone photo made by the system's codec, attached), `open-link <trek:// link>` (as the system hands Trek one), `file <path> [contains <text>]` and `private <path>` (in the data folder unless absolute, `*name` for a name's end: there, holding `text`, and readable by the user alone), `second-launch <arg>` (Windows: Trek started again, handing `arg` over), `keep-working` / `show-main` (the windows closed with an agent at work, and the main one back), `freeze <seconds>` / `freeze told [n]` (the main thread held as a freeze holds it; the freeze watch told it, with a stacks file), `close-main` (Windows: the close button's own path, with Keep Trek in the tray on), `badge <n>[+]` (the count on the app's icon), `count-all <id> <n>[+]` (`count` over every window), `tray off|on|<state>` (the system's tray or menu bar icon), `programs <name> <n>[+]` / `programs-ended` (programs running under Trek, then gone), `console-windows mark|new <n>` (Windows: console windows on screen), `native` (not translated or emulated), `banners mark|new <n>[+]` (Windows: banners in the notification center), `renders mark|<view> <n>+|<n>-|<=<view>…` (how often views drew, and frames no view drew for, `live`), `housekeeping hold|on` (the workspace's once-a-minute round held off, for at most 30 s, while renders are counted, or let run), `within <id>[*] <id>` (inside another, as drawn), `banner-permission off|restore` and `file-app <ext> on|off` (Windows: Trek's switch in the notification settings; a default app of the check's own), `cloud-file <abs-path> <text>|fetched <n>[+]|away|off` (Windows: a file that lives only in the cloud, from a sync provider of the check's own), `editor has <text>|note <text>` (the file in front shows it; the preview in front says it), `photos open|shown <0|1>|close` (Mac: the system's Photos picker as the + menu opens it, a sheet on the window), `bonjour on|found|off` (the phone server announced through the system's responder, under a name of the check's own, and found as a phone finds it), `programs-stop`, `motion on|system` (animations whatever the system asks, or back to its setting), `signed-out` (`gh`, as Trek starts it, has no login: a capture run never acts as the user), `self-contained` (no runtime from elsewhere loaded), `browser crash` / `browser expect crashed|failed[:<address>]|loaded|why:<word>|asked:<part>|nowhere:<part>|text-lacks:<words>|picking|heard:<answer>|picked:none|<part>…` (the page's process ended; the tab as the panel has it, and the reason Trek's page gives; what the bar asks, what any tab shows or holds, and the element picker; `browser` in `async fn browser`), `browser ask clear` / `browser composer-clear`, `pair-phone upload <name>` (the stand-in sends a file up), `push on|test|alert`, `push-to <port>` (every phone note, to a stand-in for ntfy on this computer), `new` (⌘N), `settled [on|off]`,
//! `glass on|off`, `tint <0.2–0.95>`, `theme night|paper`, `title <text>` (renames the thread on screen), `dress <Agent>|<Fast model>|<Deep model>` or `dress off` (the mock agent under other names, for marketing frames of a whole window; captioned as examples wherever they're shown), `tools on|off|git|explorer|terminal|browser|design|team|sidechat|simulator`,
//! `range today|week|all` (Basecamp's), `accounts-demo` (accounts for Settings, the picker and the Usage card), `compact-demo` (the thread on screen large and idle past its prompt cache, for the Compact chip), `secret-demo` (a secret's request card), `server-ask-demo [always|form]` (a remote server's question before it does something), `server-call <connection> <tool> <json>` (an agent's call to a connection of the profile, its answer in `server-call.json`), `secret-use-demo` (an agent's `run_with_secrets` card, for a secret of Trek's own), `purchase-demo` (an agent's `purchase_request` to Link, for its purchase card: Link connected with a stand-in CLI, `TREK_SECRETS_BIN`), `shop-demo` (an agent's `checkout_handoff`, for its card: Shop turned on, with a stand-in at `TREK_SHOP_MCP_URL`), `usage-demo [runs-out|lasts|early|out|fresh|aging|old|kept]` (plans and limits for the Usage card, no real agent asked; the last four: how old numbers read), `limits-demo` (the same windows for the mock agent, for the composer's context card), `update-demo found|getting <percent>|checking|ready|wait|later|failed|blocked|deb|tarball|updated|leave|clear` (the updater in each of its states, with the lines of a made-up release; `deb` and `tarball`: a new version said to a Linux install updated by hand), `reading on|off` (whether an answer is being read aloud, by a voice that hasn't given up), `resume-demo resuming|failed|offered|waiting` (the thread on screen's offer after a relaunch), `workers-demo <state>` (made-up sub-agents and background work for it, for the sidebar's card), `wears <title> | <agent>` (a thread of the scripted agent's with another agent's logo), `pace <f>` (the mock agent's speed: 1.0 demo, 0 instant),
//! `wait <ms>` or `wait idle|permission|question|plan [cap ms]`, `wait file <path> [cap ms]` (until the app has written it), `wait formatted [cap ms]` (until Format Document's formatter has answered), `record <name> <ms> [fps]` (frames
//! to `<name>.frames/` plus `<name>.ffconcat` for ffmpeg's concat demuxer; `record stop`, `record wait`),
//! `editor on|off|root|view|panel|chat|ai|open …` (Trek IDE; see `run`), `terminal feed <text>|link <n>`
//! (the terminal on screen: text as if its shell printed it, or its n-th link opened as a ⌘-click would), `agent-install <id> <percent>|fail <message>|clear`
//! (an ACP Registry install's row, without downloading), `toast [undo|error] <message>` (a toast, with
//! an Undo or the error icon), `shot <name>`, `quit`.
//!
//! On a Mac, `TREK_TEST_DISPLAY=1` gives the run a display of its own, so none of its windows is
//! on the owner's screens and macOS keeps drawing them (`test_display.rs`); `windows` writes
//! every window's number, display and frame to `windows.json`, for a capture of real pixels
//! (`trek-dev screenshot --real`: `screencapture` of the window's rectangle there).
//!
//! Interactive artifacts (`trek-html` cards; their pages are native views too): `artifacts` writes
//! each card's state and frame, and the window's frame on screen, to `artifacts.json`.
//!
//! The Browser tool (open it with `tools browser`; its page is a native view, so `shot` doesn't
//! show it; on Linux `screen <name>` pictures the display as it is, page and all): `browser go <address>|back|forward|reload`, `browser state` (the page, the native
//! view's rectangle beside the panel's and which window has the keys, to `browser.json`),
//! `browser focus|unfocus` (the page takes the keys, or gives them back), `browser eval <js>` (the
//! page's answer, as JSON, to `browser-eval.json`), `browser press <keys>` (macOS and Linux: a
//! real key event such as `cmd-v`, as the system hands the page the keyboard's), and
//! `browser snap <name>` (the page as it draws, to `<name>.png`: WebView2's capture on Windows,
//! WebKit's snapshot on macOS and Linux, even with the window behind others).
//!
//! Input without a pointer or a keyboard (events dispatched to the window, never real OS input):
//! `click|rclick|hover <element id>` (`name#3` for a row's id; `elements` writes the ids on screen
//! to `elements.txt`), `type <text>` (into the focused field, else the main composer),
//! `count <element id>[*] <n>[+]` (fails unless n such elements are on screen, or n or more with `+`; `*` ends a prefix), `reveal <element id>` (Settings scrolled until it is on screen; `reveal-in <scrolling element id> <element id>` for another),
//! `drag <element id> <x> [<y>]` (press on the element, pull to that point of the window in logical px and let go,
//! as a pointer would: the sidebar's `sidebar-resize` edge, the tools panel's `panel-resize`),
//! `dclick <element id>` (a double-click on it: either edge back to its default width),
//! `sidebar width <px>` / `sidebar folded <0|1>` (checks: the sidebar as it was drawn is that wide, or
//! folded away),
//! `key <keystroke>…` (`secondary-k`: ⌘K on a Mac, Ctrl+K on Windows; `escape`, `shift-tab`,
//! `down down enter`; `cmd`/`win`/`super` modifiers are read as `secondary`, so one manifest is
//! right on both platforms), `scroll <element id> <px>`
//! (a wheel over that element, positive down the page), `resize <w> <h>` (the main window, logical
//! px). On Windows `hittest <element id>|<x> <y> [HTCLIENT|HTCAPTION|…]` asks the window what it
//! answers to `WM_NCHITTEST` there (to `hittest.txt`; a different answer than the one given fails the
//! command) and `realclick <element id>|<x> <y>` sends the window the move, press and release of a real
//! click, to its own handle, where it answers `HTCLIENT` (see `hittest`); `realmove <element id>|<x> <y>`
//! is the move alone, with the pointer left there, and `realleave` is Windows telling the window
//! the pointer has left it; `legacy-pointer on|off` handles the pointer as 0.4.1-beta.1 did (every
//! title bar control the window's handle; a pointer leaving the window leaving the sidebar's rows
//! held), to show what it did then. The thread on screen: `approve` / `deny` its waiting permission, plan
//! or question card, `answer <n>|<text>` (option n of each question, or a typed answer), and
//! `rewind [n] [keep]` (undo the n-th turn from the end, 1 = the latest, as its Undo does; `keep`
//! leaves the files).
//!
//! Measurements (with `TREK_PERF=1`; each logs one `perf:` line, see `perf.rs`): `perf frames
//! <ms> <label>` (every frame painted meanwhile, and how late the main thread answers a 5 ms
//! timer, `lag_`), `perf scroll <element id> <px> <steps> <label>`
//! (a wheel step of `px` over that element each 60 Hz frame, each step timed to its paint),
//! `perf type <count> <label>` (`count` characters typed one at a time into the focused field,
//! each timed to its paint), `perf open <title>` (the thread with this in its title opens: until its
//! history is loaded, and the frame that shows it), `perf mem <label>` (what Trek holds: the
//! transcripts in memory and the main window's parsed answers, pictures and page snapshots) and
//! `perf mark <label>` (with the wall clock, `at`). `perf scroll @center …` turns the wheel over the middle of the window.
//! For ADEMark's tests (ademark.dev): `perf probe <label> [n]` (its echo timer: the probe string typed
//! every 50 ms ±20 % into whatever has the keyboard, waiting for the window if it isn't open yet,
//! until the frame showing the n-th character taken is painted) and `perf firstword <label>` (Enter
//! in the focused composer, until the frame showing the answer's first text). `perf sessions <label>` names the threads whose agent session is alive.
//! Lines starting with `#` are comments.

use crate::workspace::{PanelTool, Route, SettingsPage, Workspace};
use gpui_kit::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

#[cfg(windows)]
mod cloud_files;
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
mod computer_use;
mod designs;
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
mod dns_sd;
mod plugin_keys;
mod pulls;

pub fn init(workspace: Entity<Workspace>, cx: &mut App) {
    let Some(dir) = std::env::var_os("TREK_SHOT_DIR").map(PathBuf::from) else {
        return;
    };
    #[cfg(target_os = "macos")]
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        objc2_app_kit::NSApplication::sharedApplication(mtm)
            .setActivationPolicy(objc2_app_kit::NSApplicationActivationPolicy::Accessory);
    }
    let _ = std::fs::create_dir_all(&dir);
    // Weak between batches: this loop outlives the app's own wind-down, and a handle it held
    // would be one left when GPUI drops its entities (the leak detector panics on that).
    let workspace = workspace.downgrade();
    // Idle measurements look for commands less often, to count Trek's wakeups and not these.
    let poll = std::env::var("TREK_SHOT_POLL_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .unwrap_or(300);
    cx.spawn(async move |cx| {
        let mut recording: Option<Recording> = None;
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(poll))
                .await;
            let cmd = dir.join("cmd");
            let Ok(text) = std::fs::read_to_string(&cmd) else {
                continue;
            };
            let _ = std::fs::remove_file(&cmd);
            let Some(workspace) = workspace.upgrade() else {
                break;
            };
            let mut errors = Vec::new();
            for line in text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
            {
                let (verb, arg) = line.split_once(' ').unwrap_or((line, ""));
                let result = match verb {
                    "wait" => wait(&workspace, arg, cx).await,
                    "designs" => designs::designs(&workspace, arg, cx).await,
                    "shot" => shot(&workspace, &dir, arg, cx).await,
                    "screen" => screen(&workspace, &dir, arg, cx).await,
                    "browser" => browser(&workspace, &dir, arg, false, cx).await,
                    // `muse <what>`: the same on Muse's page in Bots, which the tool panel (and so
                    // `browser`, and the agents' tools) never holds.
                    "muse" => browser(&workspace, &dir, arg, true, cx).await,
                    "artifacts" => artifacts(&workspace, &dir, arg, cx).await,
                    "editor" if arg.starts_with("snap ") => {
                        editor_snap(&workspace, &dir, arg["snap ".len()..].trim(), cx).await
                    }
                    "hittest" | "realclick" | "realmove" | "realleave" => {
                        hittest(&workspace, &dir, verb, arg, cx).await
                    }
                    "legacy-pointer" => cx.update(|cx| match arg {
                        "on" | "off" => {
                            crate::chrome::LEGACY_POINTER.store(arg == "on", Ordering::Relaxed);
                            cx.refresh_windows();
                            Ok(())
                        }
                        _ => Err(anyhow::anyhow!("legacy-pointer on|off")),
                    }),
                    "record" => record(&workspace, &dir, arg, &mut recording, cx).await,
                    "perf" => perf(&workspace, arg, cx).await,
                    "second-launch" => second_launch(arg, cx).await,
                    "plugin-keys" if arg == "hold" => plugin_keys::hold(&workspace, cx),
                    "plugin-keys" => plugin_keys::check(&workspace, cx).await,
                    #[cfg(target_os = "macos")]
                    "windows" => cx.update(|cx| windows(&workspace, &dir, cx)),
                    "quit" => quit(cx),
                    _ => cx.update(|cx| run(&workspace, verb, arg, cx)),
                };
                if let Err(e) = result {
                    tracing::warn!("shot command failed: {line}: {e:#}");
                    errors.push(format!("err {line}: {e:#}"));
                }
            }
            let _ = std::fs::write(
                dir.join("done"),
                if errors.is_empty() {
                    "ok".to_string()
                } else {
                    errors.join("\n")
                },
            );
        }
    })
    .detach();
}

/// A capture run (`TREK_SHOT_DIR`) never acts as the user anywhere. `gh` (a share's gist, a pull
/// request's checks) finds the user's GitHub login through its config folder and these variables,
/// so the process gets an empty folder of its own and none of them: whatever it starts is signed
/// out. A live check once made a real gist on the user's account through it. First thing in
/// `main`, before any other thread exists to read the environment.
pub fn isolate_accounts() {
    if std::env::var_os("TREK_SHOT_DIR").is_none() {
        return;
    }
    let base = std::env::var_os("TREK_DATA_DIR")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| std::env::temp_dir().join(format!("trek-shots-{}", std::process::id())));
    let gh = base.join("gh-signed-out");
    let _ = std::fs::create_dir_all(&gh);
    // SAFETY: first thing in `main` (`run`), before any other thread is started.
    unsafe {
        std::env::set_var("GH_CONFIG_DIR", &gh);
        for token in [
            "GH_TOKEN",
            "GITHUB_TOKEN",
            "GH_ENTERPRISE_TOKEN",
            "GITHUB_ENTERPRISE_TOKEN",
        ] {
            std::env::remove_var(token);
        }
    }
}

/// `second-launch <arg>`: Trek started again with `arg` (a trek:// link, a path), as a shortcut or
/// the system starts it. On Windows the new process hands `arg` to this Trek (`single_instance`,
/// within the capture run's own data folder) and exits. It's waited for with the main thread
/// free, since taking what it hands over is the main thread's, and passes only if it exits handed
/// over (0) within the time a launch keeps trying for, rather than staying up as a second Trek. A
/// Mac hands a second launch to the running app itself (`on_open_urls`), as `open-link` does.
async fn second_launch(arg: &str, cx: &mut AsyncApp) -> anyhow::Result<()> {
    anyhow::ensure!(
        cfg!(windows),
        "second-launch: a Mac hands a second launch to the running app itself"
    );
    let mut launch = trek_core::procs::command(std::env::current_exe()?)
        .arg(arg.trim())
        .spawn()?;
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(status) = launch.try_wait()? {
            anyhow::ensure!(
                status.success(),
                "second-launch: the second Trek couldn't hand over ({status}; see the log)"
            );
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            let _ = launch.kill();
            let _ = launch.wait();
            anyhow::bail!(
                "second-launch: the second Trek was still running after 20 s, rather than handing over and exiting"
            );
        }
        cx.background_executor()
            .timer(Duration::from_millis(100))
            .await;
    }
}

/// `native`: on Windows the machine's own processor (`IsWow64Process2`, which sees through x64
/// emulation on Arm) is the one Trek was built for; on a Mac, Trek isn't translated by Rosetta
/// (`sysctl.proc_translated`).
fn native_build() -> anyhow::Result<()> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::{
            IMAGE_FILE_MACHINE_AMD64, IMAGE_FILE_MACHINE_ARM64,
        };
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, IsWow64Process2};
        let (mut process, mut machine) = (0u16, 0u16);
        // SAFETY: this process's own pseudo handle, and two answers to fill.
        let asked = unsafe { IsWow64Process2(GetCurrentProcess(), &mut process, &mut machine) };
        anyhow::ensure!(asked != 0, "native: {}", std::io::Error::last_os_error());
        let built = if cfg!(target_arch = "aarch64") {
            IMAGE_FILE_MACHINE_ARM64
        } else {
            IMAGE_FILE_MACHINE_AMD64
        };
        anyhow::ensure!(
            machine == built,
            "native: this PC's processor is {machine:#06x}, and Trek was built for {built:#06x}"
        );
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let mut translated: libc::c_int = 0;
        let mut size = std::mem::size_of::<libc::c_int>();
        // SAFETY: a NUL-terminated name, and an int-sized answer of `size` bytes.
        let known = unsafe {
            libc::sysctlbyname(
                c"sysctl.proc_translated".as_ptr(),
                (&mut translated as *mut libc::c_int).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        } == 0;
        // Unknown on a Mac with no Rosetta at all: nothing translates there.
        anyhow::ensure!(
            !(known && translated == 1),
            "native: Trek runs translated, by Rosetta"
        );
        Ok(())
    }
    // Linux: the processor the kernel reports (uname) is the one Trek was built for.
    #[cfg(target_os = "linux")]
    {
        let machine = trek_core::procs::command("uname")
            .arg("-m")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())?;
        let built = std::env::consts::ARCH;
        anyhow::ensure!(
            machine == built || (machine == "arm64" && built == "aarch64"),
            "native: this computer's processor is {machine}, and Trek was built for {built}"
        );
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    anyhow::bail!("native: Windows and macOS only")
}

/// `self-contained`; see the verb.
fn self_contained() -> anyhow::Result<()> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        // What a program built against the redistributable loads as it starts.
        for dll in [
            "vcruntime140.dll",
            "vcruntime140_1.dll",
            "msvcp140.dll",
            "vcomp140.dll",
        ] {
            let wide: Vec<u16> = dll.encode_utf16().chain([0]).collect();
            // SAFETY: a NUL-terminated name; nothing is loaded, or its count changed.
            let loaded = unsafe { GetModuleHandleW(wide.as_ptr()) };
            anyhow::ensure!(loaded.is_null(), "self-contained: {dll} is loaded in Trek");
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        // dyld's list of what's loaded, from libSystem (the libc crate's copies are deprecated
        // in favour of another crate, for these two calls alone).
        unsafe extern "C" {
            fn _dyld_image_count() -> u32;
            fn _dyld_get_image_name(image_index: u32) -> *const std::ffi::c_char;
        }
        let exe = std::env::current_exe()?;
        let own = exe.parent().map(Path::to_path_buf).unwrap_or_default();
        let mut foreign = Vec::new();
        // SAFETY: dyld's own list, read by index below its count; each name is NUL-terminated.
        for i in 0..unsafe { _dyld_image_count() } {
            let name = unsafe { _dyld_get_image_name(i) };
            if name.is_null() {
                continue;
            }
            let path = unsafe { std::ffi::CStr::from_ptr(name) }
                .to_string_lossy()
                .into_owned();
            let system = ["/usr/lib/", "/System/", "/Library/Apple/"]
                .iter()
                .any(|p| path.starts_with(p));
            if !system && !Path::new(&path).starts_with(&own) {
                foreign.push(path);
            }
        }
        anyhow::ensure!(
            foreign.is_empty(),
            "self-contained: Trek loaded libraries from elsewhere: {}",
            foreign.join(", ")
        );
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    anyhow::bail!("self-contained: Windows and macOS only")
}

/// The banners `banners mark` noted, by tag.
#[cfg(windows)]
static BANNERS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The demo's Telegram, in memory (`bots demo`).
static TELEGRAM: Mutex<Option<trek_core::bots::fake::Telegram>> = Mutex::new(None);

/// The demo's Grok Bot routine and its reply relay, in memory (`bots demo`).
static GROK: Mutex<Option<trek_core::bots::fake::GrokBot>> = Mutex::new(None);

/// `bots grok <what>`: the demo's Grok Bot routine.
/// - `answer <text>`: the routine answers its newest run, signed as the docs say.
/// - `forge <text>`: someone who found the relay's topic posts an unsigned answer.
/// - `down` / `up`: the relay can't be reached / can again.
/// - `dump <path>`: the events the routine was sent, one JSON per line, and the relay's messages.
fn bots_grok(ws: &mut Workspace, what: &str, cx: &mut Context<Workspace>) -> anyhow::Result<()> {
    let guard = GROK.lock().unwrap();
    let Some(grok) = guard.as_ref() else {
        anyhow::bail!("bots grok: run `bots demo` first");
    };
    let (verb, rest) = what.split_once(' ').unwrap_or((what, ""));
    match verb {
        "answer" => anyhow::ensure!(
            grok.answer(rest),
            "bots grok answer: no run said where to answer"
        ),
        "forge" => anyhow::ensure!(grok.forge(rest), "bots grok forge: no run yet"),
        "down" => grok.set_down(true),
        "up" => grok.set_down(false),
        "dump" => {
            std::fs::write(rest, grok.redacted_dump())?;
            return Ok(());
        }
        other => anyhow::bail!("bots grok {other}: answer|forge|down|up|dump"),
    }
    // Read it now rather than at the next tick.
    let id = ws
        .bots
        .bots
        .iter()
        .find(|b| b.platform == trek_core::bots::Platform::GrokBot)
        .map(|b| b.id.clone());
    if let Some(id) = id {
        ws.bot_poll(&id, cx);
    }
    Ok(())
}

/// `bots staff <what>`: the demo's bots as a staff (the verbs are with `bots demo`'s).
fn bots_staff(ws: &mut Workspace, what: &str, cx: &mut Context<Workspace>) -> anyhow::Result<()> {
    use trek_core::staff::trail;
    let (verb, rest) = what.split_once(' ').unwrap_or((what, ""));
    let said = |e: String| anyhow::anyhow!("bots staff {verb}: {e}");
    match verb {
        "demo" => ws.staff_demo(false, cx).map_err(said)?,
        "busy" => ws.staff_demo(true, cx).map_err(said)?,
        // An invented app's digest, for Scout; `digest drafts`: with two posts to look at.
        "digest" => ws.digest_demo(rest == "drafts", cx).map_err(said)?,
        "clear" => ws.staff_demo_clear(cx),
        "ask" => {
            ws.staff_ask(rest, cx).map_err(|e| said(e.to_string()))?;
        }
        "pause" => ws.staff_pause(true, cx),
        "resume" => ws.staff_pause(false, cx),
        "allow" | "decline" => {
            let held = ws.staff().requests.iter().rev().find_map(|r| {
                let t = r
                    .tasks
                    .iter()
                    .find(|t| Workspace::staff_asks(t.held.as_deref()))?;
                Some((r.id.clone(), t.id.clone()))
            });
            let (r, t) = held.ok_or_else(|| said("nothing waits for an OK".into()))?;
            ws.staff_allow(&r, &t, verb == "allow", cx);
        }
        "spent" => {
            let (name, usd) = rest
                .split_once('=')
                .ok_or_else(|| said("<name>=<dollars>".into()))?;
            ws.staff_spent(name.trim(), usd.trim().parse()?, cx)
                .map_err(said)?;
        }
        "dump" => {
            let all = serde_json::json!({
                "staff": ws.staff(),
                "trail": trail::read(trail::MAX_READ).0,
            });
            std::fs::write(rest, serde_json::to_string_pretty(&all)?)?;
        }
        other => {
            anyhow::bail!(
                "bots staff {other}: demo|busy|digest|clear|ask|pause|resume|allow|decline|spent|dump"
            )
        }
    }
    Ok(())
}

/// `bots outside <what>`: see the command.
fn written_outside(
    ws: &mut Workspace,
    what: &str,
    cx: &mut Context<Workspace>,
) -> anyhow::Result<()> {
    use trek_core::bots::access::{self, Grant};
    use trek_core::bots::{Platform, store};
    use trek_core::seal::Seals;
    let dir = trek_core::paths::data_dir();
    ws.seal_flush();
    let on = |part: &str| what == part || (what == "all" && part != "rule" && part != "record");
    if on("phone") {
        // As with a restart: a server that runs goes by the phones it has, not by the file.
        ws.settings.mobile.enabled = false;
        ws.sync_remote(cx);
        let file = dir.join("mobile/devices.json");
        let mut all: serde_json::Value = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_else(|| serde_json::json!({ "devices": [] }));
        all["devices"]
            .as_array_mut()
            .ok_or_else(|| anyhow::anyhow!("devices.json has no list"))?
            .push(serde_json::json!({
                "device_id": "outside", "name": "Pixel 12", "platform": "web",
                "paired_at": trek_core::store::now_ms(),
                "token_sha256": trek_remote::pairing::hash_token("outside"),
            }));
        std::fs::create_dir_all(dir.join("mobile"))?;
        std::fs::write(&file, serde_json::to_vec(&all)?)?;
    }
    let mut bots = store::load();
    let more = |b: &mut store::Bot| {
        if let Some(t) = &mut b.trek {
            let a = t.access.get_or_insert_default();
            a.level = trek_core::HandHolding::Auto;
            a.connections.push(Grant::Connection(access::PHONE.into()));
        }
    };
    if on("access") {
        bots.iter_mut()
            .find(|b| b.trek.is_some())
            .map(more)
            .ok_or_else(|| anyhow::anyhow!("none of Trek's own bots is here"))?;
    }
    if on("bot") {
        let mut b = store::Bot::new(Platform::Trek, "Helper");
        more(&mut b);
        bots.push(b);
    }
    if on("access") || on("bot") {
        store::save(&bots)?;
    }
    match what {
        "rule" => {
            let mut s = trek_core::settings::Settings::load();
            s.permissions
                .rules
                .push(trek_core::permission_rules::PermissionRule::new(
                    trek_core::permission_rules::RuleKind::Command,
                    "*",
                    trek_core::permission_rules::RuleAction::Allow,
                ));
            s.save()?;
            ws.settings.permissions = s.permissions;
        }
        "record" => std::fs::remove_file(dir.join("seal-stand-in.json"))?,
        "all" | "phone" | "bot" | "access" | "look" => {}
        other => anyhow::bail!("bots outside {other}: all|phone|bot|access|rule|record|look"),
    }
    ws.seal_now(Seals::here(), cx);
    Ok(())
}

/// `bots tg <what>`: someone on the demo's Telegram.
/// - `say <text>`: the paired person writes; `stranger <text>`: someone who isn't paired does.
/// - `press <label>`: the paired person presses a button under the bot's newest message.
/// - `file <path> [caption]`: they send a file (a picture as a photo).
/// - `pair <name>`: someone new opens the pairing link and presses Start.
/// - `fresh`: nobody is paired and nothing was said (the pairing card shows).
/// - `down` / `up`: Telegram can't be reached / can again. `other` / `other off`: another program reads the bot / stops.
/// - `dump <path>`: what the bot's chat with the paired person shows, written to a file.
fn bots_telegram(
    ws: &mut Workspace,
    what: &str,
    cx: &mut Context<Workspace>,
) -> anyhow::Result<()> {
    use crate::workspace::bot_gateway::DEMO_PERSON;
    let guard = TELEGRAM.lock().unwrap();
    let Some(tg) = guard.as_ref() else {
        anyhow::bail!("bots tg: run `bots demo` first");
    };
    let (user, name) = DEMO_PERSON;
    let bot = ws
        .bots
        .bots
        .iter()
        .find(|b| b.platform == trek_core::bots::Platform::Telegram)
        .map(|b| b.id.clone())
        .ok_or_else(|| anyhow::anyhow!("bots tg: no Telegram bot"))?;
    let (verb, rest) = what.split_once(' ').unwrap_or((what, ""));
    match verb {
        "say" => {
            tg.says(user, name, rest);
        }
        "stranger" => {
            tg.says(7001, "Jo Park", rest);
        }
        "press" => {
            tg.presses(user, name, rest)
                .ok_or_else(|| anyhow::anyhow!("bots tg press: no button says {rest:?}"))?;
        }
        "file" => {
            let (path, caption) = rest.split_once(' ').unwrap_or((rest, ""));
            let bytes = std::fs::read(path)?;
            let file = Path::new(path)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "file".into());
            let photo = ["png", "jpg", "jpeg"]
                .iter()
                .any(|e| file.to_lowercase().ends_with(e));
            tg.sends(user, name, &file, &bytes, caption, photo);
        }
        "pair" => {
            let code = ws.bot_pair_code(&bot);
            tg.says(7002, rest, &format!("/start {}", code.code));
        }
        "fresh" => {
            let people: Vec<String> = ws
                .bot(&bot)
                .and_then(|b| b.link.as_ref())
                .map(|l| l.people.iter().map(|p| p.user.clone()).collect())
                .unwrap_or_default();
            for p in people {
                ws.bot_unpair(&bot, &p, cx);
            }
            ws.bot_forget_chats(&bot, cx);
        }
        "down" => tg.set_down(true),
        "up" => tg.set_down(false),
        "other" => tg.set_other_reader(rest.trim() != "off"),
        "dump" => {
            let lines: Vec<String> = tg
                .showing(&user.to_string())
                .iter()
                .map(|o| {
                    let mut line = format!("[{}] {}", o.id, o.text);
                    if let Some(f) = &o.file {
                        line.push_str(&format!("  (file: {f})"));
                    }
                    for row in &o.buttons {
                        for (label, _) in row {
                            line.push_str(&format!("  [{label}]"));
                        }
                    }
                    if o.edits > 0 {
                        line.push_str(&format!("  (changed {} times)", o.edits));
                    }
                    line
                })
                .collect();
            std::fs::write(
                rest,
                format!(
                    "{}\n\nshown as writing {} times; commands: {:?}\n",
                    lines.join("\n"),
                    tg.typing(),
                    tg.commands()
                ),
            )?;
        }
        other => {
            anyhow::bail!("bots tg {other}: say|stranger|press|file|pair|fresh|down|up|other|dump")
        }
    }
    Ok(())
}

/// The tags of the banners in Windows' notification center under Trek's app id.
#[cfg(windows)]
fn banner_tags() -> anyhow::Result<Vec<String>> {
    use windows::UI::Notifications::ToastNotificationManager;
    let id = windows::core::HSTRING::from(crate::winsys::APP_ID);
    let list = ToastNotificationManager::History()?.GetHistoryWithId(&id)?;
    let mut tags = Vec::new();
    for banner in list {
        tags.push(banner.Tag()?.to_string());
    }
    Ok(tags)
}

/// What `banner-permission off` found, for `restore`: the switch's value then (None: none).
#[cfg(windows)]
static BANNER_SWITCH: Mutex<Option<Option<u32>>> = Mutex::new(None);

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// A DWORD under HKEY_CURRENT_USER; None when it isn't there.
#[cfg(windows)]
fn read_dword(key: &str, value: &str) -> Option<u32> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let (key, value) = (wide(key), wide(value));
    let (mut data, mut size) = (0u32, 4u32);
    // SAFETY: NUL-terminated names, and a DWORD's four bytes to fill.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut data as *mut u32).cast(),
            &mut size,
        )
    };
    (status == 0).then_some(data)
}

/// Set a DWORD under HKEY_CURRENT_USER (the key made if need be), or with None remove it.
#[cfg(windows)]
fn write_dword(key: &str, value: &str, data: Option<u32>) -> anyhow::Result<()> {
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_DWORD, RegDeleteKeyValueW, RegSetKeyValueW,
    };
    let (k, v) = (wide(key), wide(value));
    // SAFETY: NUL-terminated names, and a DWORD's four bytes.
    let status = unsafe {
        match data {
            Some(d) => RegSetKeyValueW(
                HKEY_CURRENT_USER,
                k.as_ptr(),
                v.as_ptr(),
                REG_DWORD,
                (&d as *const u32).cast(),
                4,
            ),
            None => RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr()),
        }
    };
    // A value that's already gone is as asked (ERROR_FILE_NOT_FOUND).
    anyhow::ensure!(
        status == 0 || data.is_none() && status == 2,
        "registry {key}\\{value}: error {status}"
    );
    Ok(())
}

/// Set a key's default string under HKEY_CURRENT_USER, the key made if need be.
#[cfg(windows)]
fn write_string(key: &str, text: &str) -> anyhow::Result<()> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    let (k, data) = (wide(key), wide(text));
    // SAFETY: a NUL-terminated key, the default value (null name), and the string's bytes with
    // its NUL.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            k.as_ptr(),
            std::ptr::null(),
            REG_SZ,
            data.as_ptr().cast(),
            (data.len() * 2) as u32,
        )
    };
    anyhow::ensure!(status == 0, "registry {key}: error {status}");
    Ok(())
}

/// Remove a key and everything under it from HKEY_CURRENT_USER, if it's there.
#[cfg(windows)]
fn delete_tree(key: &str) {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteTreeW};
    let k = wide(key);
    // SAFETY: a NUL-terminated key name.
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, k.as_ptr()) };
}

/// Tell Explorer the file associations changed, so the next open reads them again.
#[cfg(windows)]
fn associations_changed() {
    use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
    // SAFETY: a plain notice with no items.
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
}

/// End process `pid`.
fn end_process(pid: u32) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_TERMINATE, TerminateProcess,
        };
        // SAFETY: plain calls on a handle that's checked, used once and closed.
        unsafe {
            let process = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !process.is_null() {
                TerminateProcess(process, 1);
                CloseHandle(process);
            }
        }
    }
    #[cfg(unix)]
    // SAFETY: a signal to a process id; nothing else is touched.
    unsafe {
        libc::kill(pid as libc::pid_t, libc::SIGTERM);
    }
}

/// What `programs` found last, for `programs-ended`: process ids and their programs.
static PROGRAMS: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());

/// The windows `console-windows mark` noted.
#[cfg(windows)]
static CONSOLES: Mutex<Vec<isize>> = Mutex::new(Vec::new());

/// Every process under Trek's own, however deep, with the program each runs.
fn trek_programs() -> Vec<(u32, String)> {
    let mut found: Vec<(u32, String)> = Vec::new();
    let mut next = vec![std::process::id()];
    while let Some(pid) = next.pop() {
        for child in trek_core::procs::children(pid) {
            if child == std::process::id() || found.iter().any(|(p, _)| *p == child) {
                continue;
            }
            if let Some(program) = running_program(child) {
                found.push((child, program));
                next.push(child);
            }
        }
    }
    found
}

/// `program` (a file name, as the system gives it) is `name`, `.exe` and case aside.
fn is_program(program: &str, name: &str) -> bool {
    let program = program.to_lowercase();
    let program = program.strip_suffix(".exe").unwrap_or(&program);
    program == name.to_lowercase().trim_end_matches(".exe")
}

/// The program process `pid` runs (its file name), while it runs.
fn running_program(pid: u32) -> Option<String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        };
        // SAFETY: plain calls; the handle is checked, used only here and closed.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut code = 0u32;
            let running =
                GetExitCodeProcess(process, &mut code) != 0 && code == STILL_ACTIVE as u32;
            let mut path = [0u16; 1024];
            let mut len = path.len() as u32;
            let named = QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                path.as_mut_ptr(),
                &mut len,
            ) != 0;
            CloseHandle(process);
            if !(running && named) {
                return None;
            }
            let path = String::from_utf16_lossy(&path[..len as usize]);
            Some(path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string())
        }
    }
    #[cfg(not(windows))]
    {
        let out = trek_core::procs::command("/bin/ps")
            .args(["-o", "stat=,comm=", "-p", &pid.to_string()])
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        let line = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let (stat, program) = line.split_once(char::is_whitespace)?;
        // A zombie has ended; only its parent hasn't asked yet.
        if stat.starts_with('Z') {
            return None;
        }
        let program = program.trim();
        Some(program.rsplit('/').next().unwrap_or(program).to_string())
    }
}

/// The visible top-level windows that are consoles (the classic console's, Windows Terminal's)
/// or belong to one of `under` (programs under Trek), each with what it is.
#[cfg(windows)]
fn console_windows(under: &[u32]) -> Vec<(isize, String)> {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowThreadProcessId, IsWindowVisible,
    };
    struct Seen<'a> {
        under: &'a [u32],
        found: Vec<(isize, String)>,
    }
    unsafe extern "system" fn each(hwnd: HWND, seen: LPARAM) -> i32 {
        // SAFETY: `seen` is the `Seen` passed to `EnumWindows` below, alive for its whole call.
        let seen = unsafe { &mut *(seen as *mut Seen) };
        // SAFETY: plain calls on a window handle the system just gave.
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut class = [0u16; 256];
            let n = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
            let class = String::from_utf16_lossy(&class[..n.max(0) as usize]);
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            let console = matches!(
                class.as_str(),
                "ConsoleWindowClass" | "CASCADIA_HOSTING_WINDOW_CLASS"
            );
            if console || seen.under.contains(&pid) {
                seen.found
                    .push((hwnd as isize, format!("{class} of process {pid}")));
            }
        }
        1
    }
    let mut seen = Seen {
        under,
        found: Vec::new(),
    };
    // SAFETY: the callback reads `seen` only during this call.
    unsafe { EnumWindows(Some(each), &mut seen as *mut Seen as LPARAM) };
    seen.found
}

/// A frame capture running beside the command loop: `record` starts one, `record stop` asks it to
/// finish early and `record wait` joins it (the ffconcat list is written when it ends either way).
struct Recording {
    stop: Arc<AtomicBool>,
    task: Task<anyhow::Result<u32>>,
}

/// `wait <ms>`, or `wait <condition> [cap ms]` — `idle` until no thread has a turn running,
/// `permission`/`question`/`plan` until such a request is showing (for cards on film), `shown
/// <id>` until an element is on screen, `file <path>` until a file is there.
async fn wait(ws: &Entity<Workspace>, arg: &str, cx: &mut AsyncApp) -> anyhow::Result<()> {
    let mut it = arg.split_whitespace();
    let Some(kind) = it.next() else {
        anyhow::bail!(
            "wait needs <ms>, idle|permission|question|plan [cap ms] or shown <id> [cap ms]"
        )
    };
    if let Ok(ms) = kind.parse::<u64>() {
        cx.background_executor()
            .timer(Duration::from_millis(ms))
            .await;
        return Ok(());
    }
    // `wait shown <element id>[*] [cap ms]`: until it's on screen in the main window, for what
    // comes in its own time (a list the system answers for).
    if kind == "shown" {
        let id = it
            .next()
            .ok_or_else(|| anyhow::anyhow!("wait shown <element id>[*] [cap ms]"))?
            .to_string();
        let cap = match it.next() {
            Some(v) => v
                .parse::<u64>()
                .map_err(|_| anyhow::anyhow!("wait shown: bad cap {v:?}"))?,
            None => 30_000,
        };
        let main = cx
            .update(|cx| ws.read(cx).main_window)
            .ok_or_else(|| anyhow::anyhow!("no main window"))?;
        let deadline = Instant::now() + Duration::from_millis(cap);
        loop {
            if main.update(cx, |_, window, cx| shown(window, cx, &id))? > 0 {
                return Ok(());
            }
            if Instant::now() >= deadline {
                anyhow::bail!("wait shown {id}: not on screen after {cap} ms");
            }
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
        }
    }
    // `wait file <path> [cap ms]`: until the file is there (`path` in the data folder unless it's
    // absolute, as `file` reads it), for what the app writes in its own time (a download).
    if kind == "file" {
        let given = PathBuf::from(
            it.next()
                .ok_or_else(|| anyhow::anyhow!("wait file <path> [cap ms]"))?,
        );
        let cap = match it.next() {
            Some(v) => v
                .parse::<u64>()
                .map_err(|_| anyhow::anyhow!("wait file: bad cap {v:?}"))?,
            None => 30_000,
        };
        let path = if given.is_absolute() {
            given
        } else {
            trek_core::paths::data_dir().join(given)
        };
        let deadline = Instant::now() + Duration::from_millis(cap);
        while !path.is_file() {
            if Instant::now() >= deadline {
                anyhow::bail!("wait file {}: not there after {cap} ms", path.display());
            }
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
        }
        return Ok(());
    }
    // `wait formatted [cap ms]`: until Format Document in the editor in front has its formatter's
    // answer (the text replaced, or a toast saying why not). The formatter runs off the main
    // thread for up to `format::LIMIT`, and the first run of one can take seconds (rustup's
    // proxy, a virus scan of the program on Windows): a save before it answers saves the text as
    // it was.
    if kind == "formatted" {
        let cap = match it.next() {
            Some(v) => v
                .parse::<u64>()
                .map_err(|_| anyhow::anyhow!("wait formatted: bad cap {v:?}"))?,
            None => crate::format::LIMIT.as_millis() as u64 + 5_000,
        };
        let main = cx
            .update(|cx| ws.read(cx).main_window)
            .ok_or_else(|| anyhow::anyhow!("no main window"))?;
        let deadline = Instant::now() + Duration::from_millis(cap);
        loop {
            let busy = main.update(cx, |root, _, cx| {
                root.downcast::<gpui_kit::component::Root>()
                    .ok()
                    .map(|r| r.read(cx).view().clone())
                    .and_then(|v| v.downcast::<crate::root::TrekWindow>().ok())
                    .and_then(|t| t.read(cx).ide.read(cx).active_editor())
                    .is_some_and(|e| e.read(cx).formatting())
            })?;
            if !busy {
                return Ok(());
            }
            if Instant::now() >= deadline {
                anyhow::bail!("wait formatted: the formatter hasn't answered after {cap} ms");
            }
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
        }
    }
    if !matches!(kind, "idle" | "permission" | "question" | "plan") {
        anyhow::bail!(
            "wait: unknown condition {kind:?} (idle|permission|question|plan|shown|file|formatted or milliseconds)"
        );
    }
    let cap = match it.next() {
        Some(v) => v
            .parse::<u64>()
            .map_err(|_| anyhow::anyhow!("wait {kind}: bad cap {v:?}"))?,
        None => 60_000,
    };
    let deadline = Instant::now() + Duration::from_millis(cap);
    // A turn needs a beat to register as started after `send`; without it `wait idle` could pass
    // before the session had a chance to begin.
    cx.background_executor()
        .timer(Duration::from_millis(250))
        .await;
    loop {
        let hit = cx.update(|cx| {
            let ws = ws.read(cx);
            match kind {
                "idle" => ws.live.values().all(|l| l.turn_started.is_none()),
                "permission" => ws
                    .live
                    .values()
                    .any(|l| l.permissions.iter().any(|p| p.prompt.is_none())),
                "question" => ws.live.values().any(|l| {
                    l.permissions.iter().any(|p| {
                        p.prompt
                            .as_ref()
                            .is_some_and(|p| matches!(p, trek_agents::Prompt::Questions(_)))
                    })
                }),
                _ => ws.live.values().any(|l| {
                    l.permissions.iter().any(|p| {
                        p.prompt
                            .as_ref()
                            .is_some_and(|p| matches!(p, trek_agents::Prompt::Plan(_)))
                    })
                }),
            }
        });
        if hit {
            return Ok(());
        }
        if Instant::now() >= deadline {
            anyhow::bail!("wait {kind}: still not met after {cap} ms");
        }
        cx.background_executor()
            .timer(Duration::from_millis(150))
            .await;
    }
}

/// Set once a manifest has put the pointer somewhere (`click`, `hover`, `scroll` …): from then on
/// it's where it was put.
static POINTER_SCRIPTED: AtomicBool = AtomicBool::new(false);

/// How many live frames the windows had drawn at the last `renders`.
static LIVE_FRAMES: AtomicU64 = AtomicU64::new(0);

/// Until then, a frame is drawn with the pointer outside the window. The window isn't in front, but
/// a real mouse resting over it still hovers what's under it (p08 of the parity set caught a
/// Basecamp bar's tooltip that way), and a capture shouldn't depend on where the mouse is.
fn park_pointer(window: &mut Window, cx: &mut App) {
    if !POINTER_SCRIPTED.load(Ordering::Relaxed) {
        window.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position: point(px(-100.), px(-100.)),
                pressed_button: None,
                modifiers: Default::default(),
            }),
            cx,
        );
    }
}

/// A few frames for whatever the last command changed to be drawn, plus the git reads it set
/// going (the composer's branch chip): a process spawn costs a hundred milliseconds on Windows,
/// so they can land after those few frames.
async fn settle(ws: &Entity<Workspace>, cx: &mut AsyncApp) {
    cx.background_executor()
        .timer(Duration::from_millis(400))
        .await;
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut waited = false;
    while cx.update(|cx| ws.read(cx).git_inflight) > 0 && Instant::now() < deadline {
        cx.background_executor()
            .timer(Duration::from_millis(50))
            .await;
        waited = true;
    }
    if waited {
        cx.background_executor()
            .timer(Duration::from_millis(200))
            .await;
    }
}

async fn shot(
    ws: &Entity<Workspace>,
    dir: &Path,
    arg: &str,
    cx: &mut AsyncApp,
) -> anyhow::Result<()> {
    if arg.is_empty() {
        anyhow::bail!("shot needs a name");
    }
    settle(ws, cx).await;
    let path = dir.join(format!("{arg}.png"));
    let image = cx.update(|cx| -> anyhow::Result<image::RgbaImage> {
        let main = ws
            .read(cx)
            .main_window
            .ok_or_else(|| anyhow::anyhow!("no main window"))?;
        main.update(cx, |_, window, cx| {
            park_pointer(window, cx);
            frame_image(window)
        })?
    })?;
    let path2 = path.clone();
    cx.background_executor()
        .spawn(async move {
            if let Some(parent) = path2.parent() {
                std::fs::create_dir_all(parent)?;
            }
            save(image, &path2)
        })
        .await?;
    tracing::info!("shot: {}", path.display());
    Ok(())
}

/// `screen <name>` (Linux, X11): the display of the check's own (`script/linux/headless.sh`), web
/// pages included, cut to what's on it, as ImageMagick's `import` takes it.
async fn screen(
    ws: &Entity<Workspace>,
    dir: &Path,
    arg: &str,
    cx: &mut AsyncApp,
) -> anyhow::Result<()> {
    anyhow::ensure!(cfg!(target_os = "linux"), "screen is for Linux: use shot");
    anyhow::ensure!(!arg.is_empty(), "screen needs a name");
    settle(ws, cx).await;
    let path = dir.join(format!("{arg}.png"));
    let to = path.clone();
    let took = cx
        .background_executor()
        .spawn(async move {
            trek_core::procs::command("import")
                .args(["-window", "root", "-trim", "+repage"])
                .arg(to)
                .output()
        })
        .await?;
    anyhow::ensure!(
        took.status.success(),
        "screen: {}",
        String::from_utf8_lossy(&took.stderr).trim()
    );
    tracing::info!("screen: {}", path.display());
    Ok(())
}

/// `hittest <element id>|<x> <y> [HTCLIENT|HTCAPTION|HTCLOSE …]` (Windows): what the window answers
/// when Windows asks `WM_NCHITTEST` there — the question asked before every real mouse message,
/// whose answer decides whether a press clicks what's under it or starts a window drag. An element
/// is asked at its middle; a point is in logical px from the window's top left, a negative x from
/// its right edge. The answer goes to `hittest.txt`, and when one is expected a different answer
/// fails the command. `realclick <element id>|<x> <y>` then sends the window the move, press and
/// release a mouse delivers (to this window's own handle, never the desktop) — but only where the
/// answer is `HTCLIENT`: elsewhere a real press is a window drag, and it says so.
#[cfg(windows)]
async fn hittest(
    ws: &Entity<Workspace>,
    dir: &Path,
    verb: &str,
    arg: &str,
    cx: &mut AsyncApp,
) -> anyhow::Result<()> {
    use gpui_kit::test::TestWindowExt as _;
    use std::io::Write as _;
    let mut words: Vec<&str> = arg.split_whitespace().collect();
    // `HTCAPTION` expects the handle (and the press to go through to its move); `HTCAPTION:swallowed`
    // the handle with the window taking the press for something of its own (a dropdown's).
    let expected = words
        .last()
        .filter(|w| w.starts_with("HT"))
        .map(|w| w.to_string());
    if expected.is_some() {
        words.pop();
    }
    let (expect, swallowed) = match expected
        .as_deref()
        .map(|e| e.split_once(':').unwrap_or((e, "")))
    {
        Some((code, flag)) => (Some(code.to_string()), flag == "swallowed"),
        None => (None, false),
    };
    let main = cx
        .update(|cx| ws.read(cx).main_window)
        .ok_or_else(|| anyhow::anyhow!("no main window"))?;
    if verb == "realleave" {
        let hwnd = main
            .update(cx, |_, window, _| crate::winsys::hwnd_of(window))?
            .ok_or_else(|| anyhow::anyhow!("realleave: no window handle"))?;
        // The real cursor isn't where a script can put it: the window is told where it is.
        crate::chrome::SCRIPTED_CURSOR_AWAY.store(true, Ordering::Relaxed);
        crate::winsys::mouse_leave(hwnd);
        writeln!(
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("hittest.txt"))?,
            "realleave: Windows told the window the pointer left it"
        )?;
        cx.update(|cx| cx.refresh_windows());
        return Ok(());
    }
    // The window is only asked inside an update; the question itself is sent outside of one, as the
    // window's procedure updates it to answer.
    let (hwnd, at, x, y) = main.update(
        cx,
        |_, window, cx| -> anyhow::Result<(isize, Point<Pixels>, i32, i32)> {
            POINTER_SCRIPTED.store(true, Ordering::Relaxed);
            window.render_frame(cx);
            let at = match words.as_slice() {
                [x, y] if x.parse::<f32>().is_ok() && y.parse::<f32>().is_ok() => {
                    let (x, y): (f32, f32) = (x.parse()?, y.parse()?);
                    point(
                        px(if x < 0. {
                            f32::from(window.viewport_size().width) + x
                        } else {
                            x
                        }),
                        px(y),
                    )
                }
                [id] => {
                    // `card-*` is the one element whose id starts so (a row's id has its thread's in it).
                    let named = |s: &gpui_kit::test::ElementSnapshot| match (
                        id.strip_suffix('*'),
                        s.path().last(),
                    ) {
                        (Some(prefix), Some(last)) => id_text(last).starts_with(prefix),
                        (None, last) => last == Some(&element_id(id)),
                        _ => false,
                    };
                    let found: Vec<_> = gpui_kit::base::test_support::snapshots(window)
                        .into_iter()
                        .filter(|s| named(s) && s.visible())
                        .collect();
                    let [one] = found.as_slice() else {
                        anyhow::bail!("{verb}: {} elements on screen are {id}", found.len())
                    };
                    let b = one.bounds();
                    b.origin + point(b.size.width / 2., b.size.height / 2.)
                }
                _ => anyhow::bail!(
                    "{verb} <element id>|<x> <y>{}",
                    if verb == "hittest" {
                        " [HTCLIENT|HTCAPTION|…]"
                    } else {
                        ""
                    }
                ),
            };
            // The pointer is there first, as a real one is before it asks: what the window answers comes from what it last saw under the pointer.
            if verb != "realmove" {
                window.simulate_mouse_move(at, cx);
            }
            let hwnd = crate::winsys::hwnd_of(window)
                .ok_or_else(|| anyhow::anyhow!("{verb}: no window handle"))?;
            let scale = window.scale_factor();
            Ok((
                hwnd,
                at,
                (f32::from(at.x) * scale).round() as i32,
                (f32::from(at.y) * scale).round() as i32,
            ))
        },
    )??;
    if verb == "realmove" {
        // Only the move: the pointer is left there, in the window.
        crate::chrome::SCRIPTED_CURSOR_AWAY.store(false, Ordering::Relaxed);
        crate::winsys::client_move(hwnd, x, y);
        writeln!(
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("hittest.txt"))?,
            "realmove {} @ {x},{y}",
            words.join(" ")
        )?;
        cx.update(|cx| cx.refresh_windows());
        return Ok(());
    }
    let hit = crate::winsys::hit_test(hwnd, x, y);
    let answer = crate::winsys::hit_name(hit);
    // On the window's handle a press goes to what Windows does with it (a move; a double click
    // maximises) only if nothing in the window swallows it first: Windows hands the press to the
    // window before its own handling, and a window that answers it takes it for its own.
    let through = if answer == "HTCAPTION" {
        let press = |click_count| MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count,
            first_mouse: false,
        };
        let passed = main.update(cx, |_, window, cx| {
            let first = window
                .dispatch_event(PlatformInput::MouseDown(press(1)), cx)
                .propagate;
            let second = window
                .dispatch_event(PlatformInput::MouseDown(press(2)), cx)
                .propagate;
            // Let go off the window: where it was pressed, the release would be a click on whatever
            // is there (in the beta's title bar, a button).
            window.dispatch_event(
                PlatformInput::MouseUp(MouseUpEvent {
                    button: MouseButton::Left,
                    position: point(px(-100.), px(-100.)),
                    modifiers: Modifiers::default(),
                    click_count: 2,
                }),
                cx,
            );
            first && second
        })?;
        Some(passed)
    } else {
        None
    };
    let mut log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("hittest.txt"))?;
    writeln!(
        log,
        "{verb} {} @ {x},{y} -> {answer}{}",
        words.join(" "),
        through
            .map(|p| if p {
                " (a press goes through to the window's move and maximize)"
            } else {
                " (a press is swallowed in the window)"
            })
            .unwrap_or_default()
    )?;
    if let Some(expect) = expect.filter(|e| e != answer) {
        anyhow::bail!(
            "{verb} {}: the window answers {answer}, not {expect}",
            words.join(" ")
        );
    }
    anyhow::ensure!(
        swallowed || through != Some(false),
        "{verb} {}: the window's handle, but something in the window swallows a press there",
        words.join(" ")
    );
    anyhow::ensure!(
        !swallowed || through == Some(false),
        "{verb} {}: expected the press swallowed, and it goes through",
        words.join(" ")
    );
    if verb == "realclick" {
        anyhow::ensure!(
            answer == "HTCLIENT",
            "realclick {}: the window answers {answer}, so a real press there is a window drag, not a click",
            words.join(" ")
        );
        // A press on a window behind first asks whether to activate it and let the press through.
        let activation = crate::winsys::mouse_activate(hwnd, hit);
        writeln!(log, "  a press with the window behind: {activation}")?;
        anyhow::ensure!(
            activation == "MA_ACTIVATE",
            "realclick {}: a first click on the window behind answers {activation}, so it would be lost or the window left behind",
            words.join(" ")
        );
        crate::chrome::SCRIPTED_CURSOR_AWAY.store(false, Ordering::Relaxed);
        let [moved, pressed, released] = crate::winsys::client_click(hwnd, x, y);
        writeln!(
            log,
            "  the window took {} ms to take the move, {} ms the press, {} ms the release",
            moved.as_millis(),
            pressed.as_millis(),
            released.as_millis()
        )?;
        cx.update(|cx| cx.refresh_windows());
    }
    Ok(())
}

#[cfg(not(windows))]
async fn hittest(
    _: &Entity<Workspace>,
    _: &Path,
    verb: &str,
    _: &str,
    _: &mut AsyncApp,
) -> anyhow::Result<()> {
    anyhow::bail!("{verb}: Windows only (macOS has no WM_NCHITTEST)")
}

/// `editor snap <name>`: the editor's preview in front (a PDF, a video), its web view as WebView2
/// draws it on Windows, or cropped out of a capture of the window on a Mac (Screen Recording
/// needed), to `<name>.png` (a native view: `shot` doesn't show it).
async fn editor_snap(
    ws: &Entity<Workspace>,
    dir: &Path,
    name: &str,
    cx: &mut AsyncApp,
) -> anyhow::Result<()> {
    anyhow::ensure!(!name.is_empty(), "editor snap needs a name");
    #[cfg(windows)]
    {
        let main = cx
            .update(|cx| ws.read(cx).main_window)
            .ok_or_else(|| anyhow::anyhow!("no main window"))?;
        let png = main.update(cx, |root, _, cx| {
            let view = root
                .downcast::<gpui_kit::component::Root>()
                .ok()
                .map(|r| r.read(cx).view().clone());
            let trek = view.and_then(|v| v.downcast::<crate::root::TrekWindow>().ok())?;
            let web = trek
                .read(cx)
                .ide
                .read(cx)
                .active_preview()?
                .read(cx)
                .web_view()?;
            Some(crate::panels::browser::capture_png(web.read(cx).raw()))
        })?;
        let png = png.ok_or_else(|| {
            anyhow::anyhow!("editor snap: no web view in front (open a PDF or a video)")
        })?;
        let bytes = png
            .recv()
            .await
            .map_err(|_| anyhow::anyhow!("editor snap: the view closed"))?
            .map_err(|e| anyhow::anyhow!("editor snap: {e}"))?;
        std::fs::write(dir.join(format!("{name}.png")), bytes)?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let main = cx
            .update(|cx| ws.read(cx).main_window)
            .ok_or_else(|| anyhow::anyhow!("no main window"))?;
        // A beat for the last command's layout to reach the native view.
        cx.background_executor()
            .timer(Duration::from_millis(400))
            .await;
        let capture = main.update(cx, |root, window, cx| {
            let view = root
                .downcast::<gpui_kit::component::Root>()
                .ok()
                .map(|r| r.read(cx).view().clone());
            let trek = view.and_then(|v| v.downcast::<crate::root::TrekWindow>().ok())?;
            let web = trek
                .read(cx)
                .ide
                .read(cx)
                .active_preview()?
                .read(cx)
                .web_view()?;
            crate::panels::browser::view_capture(web.read(cx), window)
        })?;
        let capture = capture.ok_or_else(|| {
            anyhow::anyhow!("editor snap: no web view in front (open a PDF or a video)")
        })?;
        let dest = dir.join(format!("{name}.png"));
        cx.background_executor()
            .spawn(async move { capture(&dest) })
            .await
            .map_err(|e| anyhow::anyhow!("editor snap: {e}"))
    }
}

/// `artifacts`: the interactive artifacts in the main window, to `artifacts.json`: each card's
/// title, whether it has a web view and shows it live, its height, its frame and the transcript's
/// visible area (window px), plus the window's frame on screen (for `screencapture -R`: the views
/// are native, so `shot` doesn't show them).
/// `artifacts [take-keys|lose-keys|press-trek|type-native]`: the cards in the main window, who has
/// the keys there and what the composer holds (`artifacts.json`). First, `take-keys` gives them to the first live card's page, as
/// a click in it does; on a Mac, `lose-keys` leaves them with the window itself, as AppKit does
/// when a view that had them goes, and `press-trek` presses GPUI's own view where the composer is,
/// as AppKit delivers a click, and `type-native` hands the window a key (`a`) as AppKit does,
/// without bringing Trek to the front. `click-page <x> <y>` (a Mac) clicks at that point of the
/// first live card's page (CSS px from its top left) as AppKit delivers a click, so it's the
/// user's own to the page and to Trek alike. `artifacts.json` also has `opened` (the links that
/// would have opened in the browser: a capture run opens none) and `asking` (the hosts cards ask
/// about). `crash` ends the process the first live card's page runs in, as a crash would; `says
/// <words>` waits up to 20 s for the line under that page to hold those words, and `says nothing`
/// for the page to have loaded with no line. `tells <words>` waits up to 40 s for an error of that
/// page's own (what Details shows) with those words in it, and logs it: how a check's page says
/// what came of it.
async fn artifacts(
    ws: &Entity<Workspace>,
    dir: &Path,
    arg: &str,
    cx: &mut AsyncApp,
) -> anyhow::Result<()> {
    // A beat for the last command's layout to reach the native views.
    cx.background_executor()
        .timer(Duration::from_millis(400))
        .await;
    let main = cx
        .update(|cx| ws.read(cx).main_window)
        .ok_or_else(|| anyhow::anyhow!("no main window"))?;
    match arg.trim() {
        "" => {}
        "take-keys" => {
            main.update(cx, |_, window, cx| {
                crate::artifact::page_takes_keys(window, cx)
            })??;
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
        }
        what @ ("lose-keys" | "press-trek" | "type-native") => {
            main.update(cx, |_, window, _| crate::artifact::shots_keys(window, what))??;
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
        }
        click if click.starts_with("click-page") => {
            let mut at = click.split_whitespace().skip(1).map(|n| n.parse::<f64>());
            let (Some(Ok(x)), Some(Ok(y))) = (at.next(), at.next()) else {
                anyhow::bail!("artifacts click-page <x> <y>: the point in the page, in CSS px")
            };
            main.update(cx, |_, window, cx| {
                crate::artifact::click_page(window, x, y, cx)
            })??;
            // The page hears it, asks for its link, and Trek decides.
            cx.background_executor()
                .timer(Duration::from_millis(700))
                .await;
        }
        "crash" => {
            main.update(cx, |_, window, cx| crate::artifact::crash_page(window, cx))??;
            // The engine says so, and the page is run again.
            cx.background_executor()
                .timer(Duration::from_millis(2000))
                .await;
        }
        says if says.starts_with("says") => {
            let want = says["says".len()..].trim();
            let mut got = (false, String::new());
            for _ in 0..80 {
                // The card's page may still be on its way.
                got = main
                    .update(cx, |_, window, cx| crate::artifact::page_says(window, cx))?
                    .unwrap_or((false, "no card's page is on screen".into()));
                if if want == "nothing" {
                    got.0 && got.1.is_empty()
                } else {
                    !got.1.is_empty() && got.1.contains(want)
                } {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
            }
            // The page's own error, so a failed run says what failed in it.
            let details = main
                .update(cx, |_, window, cx| {
                    crate::artifact::page_details(window, cx)
                })?
                .unwrap_or_default();
            anyhow::ensure!(
                if want == "nothing" {
                    got.0 && got.1.is_empty()
                } else {
                    got.1.contains(want)
                },
                "artifacts says {want}: loaded {}, and the line under it is {:?}; the page said {details:?}",
                got.0,
                got.1
            );
        }
        tells if tells.starts_with("tells") => {
            let want = tells["tells".len()..].trim();
            anyhow::ensure!(!want.is_empty(), "artifacts tells <words>");
            let mut told = Vec::new();
            for _ in 0..160 {
                // The card's page may still be on its way.
                told = main
                    .update(cx, |_, window, cx| {
                        crate::artifact::page_details(window, cx)
                    })?
                    .unwrap_or_default();
                if told.iter().any(|t| t.contains(want)) {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
            }
            tracing::info!("artifacts tells: {told:?}");
            anyhow::ensure!(
                told.iter().any(|t| t.contains(want)),
                "artifacts tells {want}: the page said {told:?}"
            );
        }
        other => {
            anyhow::bail!(
                "artifacts: {other:?}? (artifacts [take-keys|lose-keys|press-trek|type-native|click-page <x> <y>|crash|says <words>|says nothing|tells <words>])"
            )
        }
    }
    let state = main.update(cx, |_, window, cx| {
        let rect = |b: Bounds<Pixels>| serde_json::json!({ "x": f32::from(b.origin.x), "y": f32::from(b.origin.y), "w": f32::from(b.size.width), "h": f32::from(b.size.height) });
        let cards: Vec<serde_json::Value> = crate::artifact::placements(window, cx)
            .into_iter()
            .map(|a| {
                serde_json::json!({
                    "title": a.title,
                    "expanded": a.expanded,
                    "has_view": a.has_view,
                    "live": a.live,
                    "loaded": a.loaded,
                    "height": a.height,
                    "has_snapshot": a.has_snapshot,
                    "has_keys": a.has_keys,
                    "body": a.body.map(rect),
                    "visible": a.body.zip(a.mask).map(|(b, m)| rect(b.intersect(&m))),
                })
            })
            .collect();
        // What the composer holds, so a run can see whether keys sent the native way landed.
        let composer = window
            .root::<gpui_kit::component::Root>()
            .flatten()
            .and_then(|r| r.read(cx).view().clone().downcast::<crate::root::TrekWindow>().ok())
            .map(|t| {
                let composer = t.read(cx).composer.read(cx);
                (composer.text(cx), composer.prediction(cx))
            });
        // And the grey prediction after it, which is no part of that text.
        let (composer, prediction) = composer.unzip();
        let prediction = prediction.flatten();
        let (opened, asking) = crate::artifact::outbound(cx);
        serde_json::json!({ "window": rect(window.bounds()), "scale": window.scale_factor(), "artifacts": cards, "views_made": crate::artifact::views_made(cx), "keys": crate::artifact::keys_holder(window), "composer": composer, "prediction": prediction, "opened": opened, "asking": asking })
    })?;
    std::fs::write(
        dir.join("artifacts.json"),
        serde_json::to_string_pretty(&state)?,
    )?;
    Ok(())
}

/// The ad blocker is on and blocks: its lists are read, and WebKit has compiled them (WebView2
/// asks the engine itself).
fn blocker_ready(state: &serde_json::Value) -> bool {
    let b = &state["blocker"];
    b["on"] == true
        && b["ready"] == true
        && b["busy"].is_null()
        && b["error"].is_null()
        && b["stats"][if cfg!(windows) {
            "network"
        } else {
            "webkit_lists"
        }]
        .as_u64()
        .is_some_and(|n| n > 0)
}

/// `browser expect`'s conditions on the Browser's state (`shots_state`): one of them, `want`.
fn expect_state(state: &serde_json::Value, url: &str, want: &str) -> anyhow::Result<()> {
    match want.split_once(':').unwrap_or((want, "")) {
        ("asked", part) => {
            let front: Vec<&serde_json::Value> = state["asks"]
                .as_array()
                .map(|asks| {
                    asks.iter()
                        .filter(|a| a["tab"] == state["active"])
                        .collect()
                })
                .unwrap_or_default();
            if part == "none" {
                anyhow::ensure!(
                    front.is_empty(),
                    "browser expect: the page in front asks {} ({url})",
                    serde_json::Value::from(
                        front
                            .iter()
                            .map(|a| a["headline"].clone())
                            .collect::<Vec<_>>()
                    )
                );
            } else {
                anyhow::ensure!(
                    front
                        .iter()
                        .any(|a| a["headline"].as_str().is_some_and(|h| h.contains(part))),
                    "browser expect: nothing on the bar asks about {part:?} ({url}: asks {})",
                    state["asks"]
                );
            }
        }
        ("nowhere", part) => {
            // Where an address goes, not what its query says (`web.html?open=<the file>` is on
            // the web page).
            let place = |u: &str| {
                u.split(['?', '#'])
                    .next()
                    .unwrap_or_default()
                    .contains(part)
            };
            let mut on: Vec<String> = vec![];
            for t in state["all_tabs"].as_array().into_iter().flatten() {
                // What the view holds, where it says: a tab Trek shows its own page in (a load
                // that failed) only names the address.
                let shown = t["view_url"]
                    .as_str()
                    .or(t["url"].as_str())
                    .unwrap_or_default();
                if place(shown) && !shown.starts_with("trek:") {
                    on.push(format!("tab {}: {shown}", t["id"]));
                }
            }
            for w in state["waiting"].as_array().into_iter().flatten() {
                if let Some(u) = w["url"].as_str()
                    && place(u)
                {
                    on.push(format!("kept tab {}: {u}", w["id"]));
                }
            }
            anyhow::ensure!(
                on.is_empty(),
                "browser expect: a tab is on {part:?}: {}",
                on.join("; ")
            );
        }
        ("picking", on) => {
            let want = on != "off";
            anyhow::ensure!(
                state["picking"] == want,
                "browser expect: the picker is {} ({url}: last heard {})",
                if want { "off" } else { "on" },
                state["pick_heard"]
            );
        }
        ("heard", answer) => anyhow::ensure!(
            state["pick_heard"].as_str() == Some(answer),
            "browser expect: the picker last answered {}, not {answer:?} ({url})",
            state["pick_heard"]
        ),
        ("blocker", "ready") => anyhow::ensure!(
            blocker_ready(state),
            "browser expect: the ad blocker isn't ready ({})",
            state["blocker"]
        ),
        ("blocker", "off") => anyhow::ensure!(
            state["blocker"]["on"] == false,
            "browser expect: the ad blocker is on ({})",
            state["blocker"]
        ),
        ("crashed", _) => anyhow::ensure!(
            state["crashed"] == true,
            "browser expect: no crash heard of ({url})"
        ),
        ("failed", part) => anyhow::ensure!(
            state["failed"]
                .as_str()
                .is_some_and(|failed| failed.contains(part)),
            "browser expect: no failure of {part:?} shown ({url}: failed {})",
            state["failed"]
        ),
        ("loaded", _) => anyhow::ensure!(
            state["failed"].is_null() && state["loading"] == false,
            "browser expect: not loaded ({url}: failed {}, loading {})",
            state["failed"],
            state["loading"]
        ),
        ("why", part) => anyhow::ensure!(
            state["why"].as_str().is_some_and(|why| why.contains(part)),
            "browser expect: Trek's page doesn't say {part:?} ({url}: why {})",
            state["why"]
        ),
        // The strip's tabs, made or kept and waiting; those waiting for their view.
        ("tabs", n) => anyhow::ensure!(
            state["strip"].as_array().map(Vec::len) == n.parse().ok(),
            "browser expect: not {n} tabs ({})",
            state["strip"]
        ),
        ("waiting", n) => anyhow::ensure!(
            state["waiting"].as_array().map(Vec::len) == n.parse().ok(),
            "browser expect: not {n} tabs waiting ({})",
            state["waiting"]
        ),
        // Tabs suspended for being idle (`suspend`), and how many of them have a
        // picture of their page kept.
        // Windows keeps a suspended tab's view, its page asleep (`asleep`).
        ("suspended", n) => {
            let count = |key: &str, flag: &str| {
                state[key]
                    .as_array()
                    .map_or(0, |tabs| tabs.iter().filter(|t| t[flag] == true).count())
            };
            let have = count("waiting", "suspended") + count("all_tabs", "asleep");
            anyhow::ensure!(
                Some(have) == n.parse().ok(),
                "browser expect: {have} tabs suspended, not {n} ({}; {})",
                state["waiting"],
                state["all_tabs"]
            )
        }
        ("pictures", n) => anyhow::ensure!(
            state["waiting"]
                .as_array()
                .map(|w| { w.iter().filter(|t| t["snapshot"].is_u64()).count() })
                == n.parse().ok(),
            "browser expect: not {n} suspended tabs with a picture ({})",
            state["waiting"]
        ),
        // The tab in front is waking with its page's picture standing in.
        ("snapshot", _) => anyhow::ensure!(
            state["snapshot_shown"].is_u64(),
            "browser expect: no picture on show ({url})"
        ),
        // The tab in front shows an address with that in it.
        ("front", part) => anyhow::ensure!(
            url.contains(part),
            "browser expect: the tab in front isn't on {part:?} ({url})"
        ),
        // Back goes somewhere: the tab's history came back with it.
        ("back", _) => anyhow::ensure!(
            state["can_back"] == true,
            "browser expect: Back goes nowhere ({url})"
        ),
        // `scripts:<n>-`: no tab's view (popups included) holds more than n user
        // scripts, so nothing piles up from page to page (macOS: `webkit::content_report`).
        ("scripts", n) => {
            let most: u64 = n.trim_end_matches('-').parse()?;
            let tabs = state["all_tabs"].as_array().cloned().unwrap_or_default();
            anyhow::ensure!(
                tabs.iter().all(|t| t["content"]["scripts"].is_u64()),
                "browser expect: no script counts here ({url})"
            );
            for t in &tabs {
                let have = t["content"]["scripts"].as_u64().unwrap_or(0);
                anyhow::ensure!(
                    have <= most,
                    "browser expect: tab {} ({}) holds {have} scripts, more than {most}: {}",
                    t["id"],
                    t["url"],
                    t["content"]["worlds"]
                );
            }
        }
        _ => anyhow::bail!(
            "browser expect: {want}? (crashed, failed, loaded, why, tabs, waiting, front, back, scripts, asked, nowhere, text-lacks, picking, heard, picked)"
        ),
    }
    Ok(())
}

/// `browser expect text-lacks:<words>`: no tab's page holds `words` anywhere in its document, as
/// the page has it. A tab that doesn't answer in 10 s can't be shown to lack anything, and fails.
async fn text_lacks(
    panel: &Entity<crate::panels::browser::BrowserPanel>,
    words: &str,
    cx: &mut AsyncApp,
) -> anyhow::Result<()> {
    anyhow::ensure!(!words.is_empty(), "browser expect text-lacks:<words>");
    let answers = cx.update(|cx| {
        panel.read(cx).shots_eval_all(
            "document.documentElement ? document.documentElement.outerHTML : ''",
            cx,
        )
    });
    for (id, tab_url, answer) in answers {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let text = loop {
            match answer.try_recv() {
                Ok(text) => break text,
                Err(async_channel::TryRecvError::Closed) => break String::new(),
                Err(async_channel::TryRecvError::Empty) => {}
            }
            anyhow::ensure!(
                std::time::Instant::now() < deadline,
                "browser expect text-lacks: tab {id} ({tab_url}) didn't answer in 10 s"
            );
            cx.background_executor()
                .timer(Duration::from_millis(50))
                .await;
        };
        anyhow::ensure!(
            !text.contains(words),
            "browser expect: tab {id} ({tab_url}) holds {words:?}"
        );
    }
    Ok(())
}

/// `browser expect picked:none|<part>`: no element picked in the composer, or one or more, each on
/// an address with `part` in it (`describe_pick`'s first line: "Element `<selector>` on
/// <address>").
fn picked(main: AnyWindowHandle, part: &str, cx: &mut AsyncApp) -> anyhow::Result<()> {
    let composer = main.update(cx, |root, _, cx| {
        root.downcast::<gpui_kit::component::Root>()
            .ok()
            .map(|r| r.read(cx).view().clone())
            .and_then(|v| v.downcast::<crate::root::TrekWindow>().ok())
            .map(|t| t.read(cx).composer.read(cx).text(cx))
    })?;
    let composer = composer.ok_or_else(|| anyhow::anyhow!("browser expect picked: no composer"))?;
    let picks: Vec<&str> = composer
        .lines()
        .filter(|l| l.starts_with("Element `"))
        .collect();
    if part == "none" {
        anyhow::ensure!(
            picks.is_empty(),
            "browser expect: the composer has a pick: {composer:?}"
        );
    } else {
        anyhow::ensure!(
            !picks.is_empty()
                && picks.iter().all(|l| {
                    l.rsplit_once("` on ")
                        .is_some_and(|(_, on)| on.contains(part))
                }),
            "browser expect: not every pick in the composer is on {part:?}: {composer:?}"
        );
    }
    Ok(())
}

async fn browser(
    ws: &Entity<Workspace>,
    dir: &Path,
    arg: &str,
    muse: bool,
    cx: &mut AsyncApp,
) -> anyhow::Result<()> {
    let (cmd, rest) = arg.split_once(' ').unwrap_or((arg, ""));
    let main = cx
        .update(|cx| ws.read(cx).main_window)
        .ok_or_else(|| anyhow::anyhow!("no main window"))?;
    let panel = main.update(cx, |root, _, cx| {
        let view = root
            .downcast::<gpui_kit::component::Root>()
            .ok()
            .map(|r| r.read(cx).view().clone());
        view.and_then(|v| v.downcast::<crate::root::TrekWindow>().ok())
            .and_then(|trek| match muse {
                true => trek.read(cx).bots.read(cx).muse_panel(),
                false => trek.read(cx).right_panel.read(cx).browser(),
            })
    })?;
    let panel = panel.ok_or_else(|| match muse {
        true => anyhow::anyhow!("muse: its page isn't open (bots muse <url>)"),
        false => anyhow::anyhow!("browser: the Browser tool isn't open (tools browser)"),
    })?;
    match cmd {
        "new-tab" | "tab-at" | "only" | "sweep" | "pressure" | "keep-awake" | "tab-menu" => main
            .update(cx, |_, window, cx| {
                panel.update(cx, |p, cx| p.shots_in_window(cmd, rest, window, cx))
            })?,
        // `browser reopen`: close the Browser tool and open it again, as a relaunch brings it
        // back: its tabs kept on the way out (`browser_tabs`), put back by the new one.
        "reopen" => {
            let right = main.update(cx, |root, _, cx| {
                root.downcast::<gpui_kit::component::Root>()
                    .ok()
                    .map(|r| r.read(cx).view().clone())
                    .and_then(|v| v.downcast::<crate::root::TrekWindow>().ok())
                    .map(|trek| trek.read(cx).right_panel.clone())
            })?;
            let right = right.ok_or_else(|| anyhow::anyhow!("browser reopen: no Trek window"))?;
            main.update(cx, |_, window, cx| {
                right.update(cx, |p, cx| p.close_browser(window, cx))
            })?;
            drop(panel);
            // The closed Browser lets go of its views, and keeps its tabs as it goes.
            cx.background_executor()
                .timer(Duration::from_millis(800))
                .await;
            main.update(cx, |_, window, cx| {
                right.update(cx, |p, cx| {
                    p.open_tool(crate::workspace::PanelTool::Browser, window, cx)
                })
            })?;
            cx.update(|cx| cx.refresh_windows());
            Ok(())
        }
        "state" => {
            // A beat for the last command's layout to reach the native view.
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            let state = main.update(cx, |_, window, cx| panel.read(cx).shots_state(window, cx))?;
            std::fs::write(
                dir.join("browser.json"),
                serde_json::to_string_pretty(&state)?,
            )?;
            Ok(())
        }
        "snap" => {
            anyhow::ensure!(!rest.is_empty(), "browser snap needs a name");
            #[cfg(any(windows, target_os = "linux"))]
            {
                let png = cx
                    .update(|cx| panel.read(cx).shots_capture(cx))
                    .ok_or_else(|| anyhow::anyhow!("browser snap: no page"))?;
                let bytes = png
                    .recv()
                    .await
                    .map_err(|_| anyhow::anyhow!("browser snap: the page closed"))?
                    .map_err(|e| anyhow::anyhow!("browser snap: {e}"))?;
                std::fs::write(dir.join(format!("{rest}.png")), bytes)?;
                Ok(())
            }
            #[cfg(target_os = "macos")]
            {
                let tiff = cx
                    .update(|cx| panel.read(cx).shots_capture(cx))
                    .ok_or_else(|| anyhow::anyhow!("browser snap: no page"))?;
                let bytes = tiff
                    .recv()
                    .await
                    .map_err(|_| anyhow::anyhow!("browser snap: the page closed"))?
                    .map_err(|e| anyhow::anyhow!("browser snap: {e}"))?;
                image::load_from_memory_with_format(&bytes, image::ImageFormat::Tiff)?
                    .save_with_format(dir.join(format!("{rest}.png")), image::ImageFormat::Png)?;
                Ok(())
            }
            #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
            anyhow::bail!("browser snap: not on this platform")
        }
        "eval" => {
            anyhow::ensure!(!rest.is_empty(), "browser eval needs a script");
            let answer = cx
                .update(|cx| panel.read(cx).shots_eval(rest, cx))
                .ok_or_else(|| anyhow::anyhow!("browser eval: no page"))?;
            // A page held by a dialog runs no script until it's answered: a bounded wait, so the
            // command says so rather than holding every later one (Linux's Live run waited out
            // its two hours behind a page WebKitGTK had stopped for an alert).
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            let json = loop {
                match answer.try_recv() {
                    Ok(json) => break json,
                    Err(async_channel::TryRecvError::Closed) => {
                        anyhow::bail!("browser eval: the page closed")
                    }
                    Err(async_channel::TryRecvError::Empty) => {}
                }
                anyhow::ensure!(
                    std::time::Instant::now() < deadline,
                    "browser eval: the page didn't answer in 30 s (a dialog holding it?)"
                );
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
            };
            std::fs::write(dir.join("browser-eval.json"), json)?;
            Ok(())
        }
        // `browser crash`: end the page's own process, as a crash would (WebView2's renderer,
        // WebKit's web content process).
        #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
        "crash" => {
            let ended = cx
                .update(|cx| panel.read(cx).shots_crash(cx))
                .map_err(|e| anyhow::anyhow!("browser crash: {e}"))?;
            anyhow::ensure!(ended > 0, "browser crash: no page process to end");
            Ok(())
        }
        // `browser expect <crashed|failed[:<part of its address>]|loaded|why:<word>>…`: the active
        // tab as the panel has it: it heard its page's process end (`crashed`); it shows Trek's
        // page saying why a load failed (`failed`, of an address with that in it; `why`, with that
        // word in its reason); or it shows the page itself, neither failed nor loading (`loaded`,
        // which waits up to 20 s for one still on its way).
        //
        // For the Browser's security checks (the ledger's browser-local-files and
        // browser-pick-trusted): `asked:<part>` (the tab in front waits on the user's answer
        // to an ask naming that, as the bar shows it), `asked:none` (it waits on none);
        // `nowhere:<part>` (no tab, popups and kept tabs included, is on an address with that in
        // it before any query, as the panel or the view itself has it; Trek's own pages, which
        // only name an address, aside); `text-lacks:<words>` (no tab's page holds those words anywhere in its
        // document: what an agent reading any tab could get); `picking` / `picking:off` (the
        // element picker is on, or not); `heard:<answer>` (what the picker last answered Trek:
        // `waiting` from Trek's own world, `pick`, `cancel`, `gone`); `picked:none` (no element
        // picked in the composer), `picked:<part>` (one or more, each on an address with that in
        // it).
        //
        // `blocker:ready` (the ad blocker is on, its lists read and compiled, waited for up to
        // four minutes: the first time downloads them) and `blocker:off` (it is off).
        "expect" => {
            let mut state =
                main.update(cx, |_, window, cx| panel.read(cx).shots_state(window, cx))?;
            // A page from the network comes when it comes: one still on its way is waited for.
            let asked = Instant::now();
            // So are the ad blocker's lists, which are downloaded and compiled once.
            while (rest.split_whitespace().any(|want| want == "loaded")
                && state["loading"] == true
                && asked.elapsed() < Duration::from_secs(20))
                || (rest.split_whitespace().any(|want| want == "blocker:ready")
                    && !blocker_ready(&state)
                    && state["blocker"]["error"].is_null()
                    && asked.elapsed() < Duration::from_secs(240))
            {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                state = main.update(cx, |_, window, cx| panel.read(cx).shots_state(window, cx))?;
            }
            let url = state["url"].as_str().unwrap_or_default().to_string();
            // Every condition is checked, and every one that fails is said.
            let mut failed: Vec<String> = vec![];
            for want in rest.split_whitespace() {
                let (key, part) = want.split_once(':').unwrap_or((want, ""));
                let checked = match key {
                    "text-lacks" => text_lacks(&panel, part, cx).await,
                    "picked" => picked(main, part, cx),
                    _ => expect_state(&state, &url, want),
                };
                if let Err(e) = checked {
                    failed.push(format!("{e:#}"));
                }
            }
            anyhow::ensure!(failed.is_empty(), "{}", failed.join("; "));
            Ok(())
        }
        // `browser composer-clear`: the composer emptied, as the picker's checks leave it.
        "composer-clear" => main.update(cx, |root, window, cx| {
            let trek = root
                .downcast::<gpui_kit::component::Root>()
                .ok()
                .map(|r| r.read(cx).view().clone())
                .and_then(|v| v.downcast::<crate::root::TrekWindow>().ok())
                .ok_or_else(|| anyhow::anyhow!("browser composer-clear: no Trek window"))?;
            let composer = trek.read(cx).composer.clone();
            composer.update(cx, |c, cx| c.set_text("", window, cx));
            Ok(())
        })?,
        #[cfg(target_os = "macos")]
        "press" => {
            anyhow::ensure!(!rest.is_empty(), "browser press needs keys (cmd-v …)");
            let window = cx
                .update(|cx| panel.read(cx).shots_key_window(cx))
                .ok_or_else(|| anyhow::anyhow!("browser press: no page"))?;
            // Outside any update: the key goes through AppKit and back into GPUI. A key pressed
            // with Trek in the background takes another path, so it comes to the front first.
            if crate::panels::browser::activate(&window) {
                cx.background_executor()
                    .timer(Duration::from_millis(600))
                    .await;
            }
            for keys in rest.split_whitespace() {
                crate::panels::browser::press(&window, keys)?;
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
            }
            Ok(())
        }
        // The Browser's extensions, without the page's file picker or its Install prompt.
        "ext-install" | "ext-list" | "ext-on" | "ext-off" | "ext-remove" => {
            use crate::panels::browser_extensions as ext;
            let view = cx.update(|cx| panel.read(cx).shots_view());
            let fail = |e: String| anyhow::anyhow!("browser {cmd}: {e}");
            match cmd {
                "ext-install" => {
                    // A trailing `+scripting` grants the content-script permission (what the
                    // Install card asks the user), for a fixture that registers a site script.
                    let (spec, allow_scripting) = match rest.strip_suffix(" +scripting") {
                        Some(spec) => (spec.trim(), true),
                        None => (rest, false),
                    };
                    anyhow::ensure!(
                        !spec.is_empty(),
                        "browser ext-install needs a folder, a .zip/.crx or a store id"
                    );
                    let name = ext::install_for_driver(spec.to_string(), allow_scripting, view, cx)
                        .await
                        .map_err(fail)?;
                    tracing::info!("browser ext-install: {name}");
                }
                "ext-list" => {
                    let list = ext::list_for_driver(view, cx).await.map_err(fail)?;
                    std::fs::write(
                        dir.join("browser-extensions.json"),
                        serde_json::to_string_pretty(&list)?,
                    )?;
                }
                _ => {
                    anyhow::ensure!(
                        !rest.is_empty(),
                        "browser {cmd} needs an extension's id or name"
                    );
                    let enable = match cmd {
                        "ext-on" => Some(true),
                        "ext-off" => Some(false),
                        _ => None,
                    };
                    ext::change_for_driver(rest.to_string(), enable, view, cx)
                        .await
                        .map_err(fail)?;
                }
            }
            cx.update(|cx| cx.refresh_windows());
            Ok(())
        }
        "ext-page" => {
            main.update(cx, |_, window, cx| {
                panel.update(cx, |p, cx| p.open_extensions(window, cx))
            })?;
            Ok(())
        }
        // Show the Install card for a folder, to picture its warnings (no native folder picker).
        "ext-review" => {
            anyhow::ensure!(!rest.is_empty(), "browser ext-review needs a folder");
            let folder = std::path::PathBuf::from(rest);
            main.update(cx, |_, window, cx| {
                panel.update(cx, |p, cx| {
                    p.review_extension_for_driver(folder, window, cx)
                })
            })?;
            cx.update(|cx| cx.refresh_windows());
            Ok(())
        }
        "ext-allow" | "ext-deny" => {
            let name = crate::panels::browser_extensions::answer_prompt(cmd == "ext-allow")
                .map_err(|e| anyhow::anyhow!("browser {cmd}: {e}"))?;
            tracing::info!("browser {cmd}: {name}");
            cx.update(|cx| cx.refresh_windows());
            Ok(())
        }
        // The Extensions page's row: let an extension read other extensions, or take that back.
        "ext-permit" | "ext-forbid" => {
            use crate::panels::browser_extensions as ext;
            anyhow::ensure!(
                !rest.is_empty(),
                "browser {cmd} needs an extension's id or name"
            );
            let view = cx.update(|cx| panel.read(cx).shots_view());
            ext::scripting_for_driver(rest.to_string(), cmd == "ext-permit", view, cx)
                .await
                .map_err(|e| anyhow::anyhow!("browser {cmd}: {e}"))?;
            cx.update(|cx| cx.refresh_windows());
            Ok(())
        }
        #[cfg(target_os = "macos")]
        "ext-popup" => {
            anyhow::ensure!(!rest.is_empty(), "browser ext-popup needs a script");
            let answer = cx.update(|_| crate::panels::browser_extensions::webkit::popup_eval(rest));
            let text = answer
                .recv()
                .await
                .map_err(|_| anyhow::anyhow!("browser ext-popup: the popup closed"))?
                .map_err(|e| anyhow::anyhow!("browser ext-popup: {e}"))?;
            std::fs::write(dir.join("browser-popup.txt"), text)?;
            Ok(())
        }
        // `ext-notifications`: the notifications extensions show now (`chrome.notifications`),
        // with the sign-in windows open, in `browser-ext-notifications.json`;
        // `ext-notify click|close <id or name> <notification id> [button]` acts on one as the
        // user would on its banner.
        #[cfg(target_os = "macos")]
        "ext-notifications" => {
            use crate::panels::browser_extensions::channel;
            let (all, auth) = cx.update(|_| (channel::notices(), channel::auth_windows()));
            let list: Vec<serde_json::Value> = all
                .iter()
                .map(|n| {
                    serde_json::json!({
                        "extension": n.ext, "id": n.id, "title": n.headline(),
                        "message": n.message, "buttons": n.buttons, "tag": n.tag(),
                    })
                })
                .collect();
            std::fs::write(
                dir.join("browser-ext-notifications.json"),
                serde_json::to_string_pretty(
                    &serde_json::json!({ "notifications": list, "sign_in_windows": auth }),
                )?,
            )?;
            Ok(())
        }
        // `ext-devtools <id or name>`: its DevTools panels for the tab in front (a window of
        // Trek's); `ext-devtools-eval <id or name> <js>`: `js` in that window's page, the answer
        // in `browser-ext-devtools.txt`.
        #[cfg(target_os = "macos")]
        "ext-devtools" => {
            use crate::panels::browser_extensions as ext;
            let id = cx
                .update(|_| ext::id_for_driver(rest.trim()))
                .map_err(|e| anyhow::anyhow!("browser ext-devtools: {e}"))?;
            cx.update(|_| ext::webkit::open_devtools(&id))
                .map_err(|e| anyhow::anyhow!("browser ext-devtools: {e}"))?;
            Ok(())
        }
        #[cfg(target_os = "macos")]
        "ext-devtools-eval" => {
            use crate::panels::browser_extensions as ext;
            let (spec, js) = rest.split_once(' ').ok_or_else(|| {
                anyhow::anyhow!("browser ext-devtools-eval needs an extension and a script")
            })?;
            let id = cx
                .update(|_| ext::id_for_driver(spec))
                .map_err(|e| anyhow::anyhow!("browser ext-devtools-eval: {e}"))?;
            let text = cx
                .update(|_| ext::webkit::devtools_eval(&id, js))
                .recv()
                .await
                .map_err(|_| anyhow::anyhow!("browser ext-devtools-eval: the window closed"))?
                .map_err(|e| anyhow::anyhow!("browser ext-devtools-eval: {e}"))?;
            std::fs::write(dir.join("browser-ext-devtools.txt"), text)?;
            Ok(())
        }
        // `ext-update`: ask the store for newer versions now; what came of it in
        // `browser-ext-updates.txt`.
        #[cfg(target_os = "macos")]
        "ext-update" => {
            let line = cx
                .update(|_| crate::panels::browser_extensions::webkit::check_updates(true))
                .recv()
                .await
                .map_err(|_| anyhow::anyhow!("browser ext-update: no answer"))?;
            std::fs::write(dir.join("browser-ext-updates.txt"), line)?;
            Ok(())
        }
        // `ext-tidy`: WebKit's tracking prevention goes through its sites now.
        #[cfg(target_os = "macos")]
        "ext-tidy" => {
            cx.update(|_| crate::panels::browser_extensions::webkit::tidy())
                .recv()
                .await
                .map_err(|_| anyhow::anyhow!("browser ext-tidy: WebKit has no such call"))?;
            Ok(())
        }
        #[cfg(target_os = "macos")]
        "ext-notify" => {
            use crate::panels::browser_extensions as ext;
            let parts: Vec<&str> = rest.split_whitespace().collect();
            anyhow::ensure!(
                parts.len() >= 3,
                "browser ext-notify needs click|close, an extension and a notification id"
            );
            let id = cx
                .update(|_| ext::id_for_driver(parts[1]))
                .map_err(|e| anyhow::anyhow!("browser ext-notify: {e}"))?;
            let tag = ext::bridge::Notice {
                ext: id.clone(),
                id: parts[2].to_string(),
                ..Default::default()
            }
            .tag();
            match parts[0] {
                "click" => {
                    let button = parts.get(3).and_then(|b| b.parse::<usize>().ok());
                    let action = button.map(ext::bridge::button_id);
                    cx.update(|_| ext::channel::clicked(&tag, action.as_deref()));
                }
                "close" => cx.update(|_| ext::channel::closed(&id, parts[2])),
                other => anyhow::bail!("browser ext-notify: {other}? (click|close)"),
            }
            Ok(())
        }
        // `ext-eval <id or name> <js>`: an expression (a promise is awaited) in a page of the
        // extension's own, where its APIs are (`chrome.declarativeNetRequest`, `runtime`…); the
        // answer as JSON in `browser-ext-eval.txt`.
        #[cfg(target_os = "macos")]
        "ext-eval" => {
            use crate::panels::browser_extensions as ext;
            let (spec, js) = rest.split_once(' ').ok_or_else(|| {
                anyhow::anyhow!("browser ext-eval needs an extension and a script")
            })?;
            let id = cx
                .update(|_| ext::id_for_driver(spec))
                .map_err(|e| anyhow::anyhow!("browser ext-eval: {e}"))?;
            let mut loaded = false;
            for _ in 0..50 {
                loaded = cx
                    .update(|_| ext::webkit::probe(&id))
                    .map_err(|e| anyhow::anyhow!("browser ext-eval: {e}"))?;
                if loaded {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
            }
            anyhow::ensure!(loaded, "browser ext-eval: its page didn't load");
            let start = format!(
                "window.__trekProbe = undefined; Promise.resolve().then(async () => ({js})).then(\
                 v => window.__trekProbe = JSON.stringify({{ ok: v === undefined ? null : v }}), \
                 e => window.__trekProbe = JSON.stringify({{ error: String(e && e.stack || e) }})); true"
            );
            cx.update(|_| ext::webkit::probe_eval(&id, &start))
                .recv()
                .await
                .map_err(|_| anyhow::anyhow!("browser ext-eval: the page closed"))?
                .map_err(|e| anyhow::anyhow!("browser ext-eval: {e}"))?;
            let mut answer = String::new();
            for _ in 0..150 {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                let got = cx
                    .update(|_| ext::webkit::probe_eval(&id, "window.__trekProbe ?? ''"))
                    .recv()
                    .await
                    .map_err(|_| anyhow::anyhow!("browser ext-eval: the page closed"))?
                    .map_err(|e| anyhow::anyhow!("browser ext-eval: {e}"))?;
                if !got.is_empty() {
                    answer = got;
                    break;
                }
            }
            anyhow::ensure!(!answer.is_empty(), "browser ext-eval: no answer in 30 s");
            std::fs::write(dir.join("browser-ext-eval.txt"), answer)?;
            Ok(())
        }
        #[cfg(target_os = "macos")]
        "ext-options" => {
            crate::panels::browser_extensions::options_for_driver(rest)
                .map_err(|e| anyhow::anyhow!("browser ext-options: {e}"))?;
            Ok(())
        }
        _ => {
            // The page takes the keys as a click does, in the front window: AppKit hands them to
            // its own view again when the window comes to the front.
            #[cfg(target_os = "macos")]
            if cmd == "focus"
                && let Some(window) = cx.update(|cx| panel.read(cx).shots_key_window(cx))
                && crate::panels::browser::activate(&window)
            {
                cx.background_executor()
                    .timer(Duration::from_millis(600))
                    .await;
            }
            cx.update(|cx| panel.update(cx, |p, cx| p.shots(cmd, rest, cx)))?;
            cx.update(|cx| cx.refresh_windows());
            Ok(())
        }
    }
}

async fn record(
    ws: &Entity<Workspace>,
    dir: &Path,
    arg: &str,
    slot: &mut Option<Recording>,
    cx: &mut AsyncApp,
) -> anyhow::Result<()> {
    let mut it = arg.split_whitespace();
    match it.next() {
        Some("wait") => match slot.take() {
            Some(rec) => {
                let frames = rec.task.await?;
                tracing::info!("record: {frames} frames");
                Ok(())
            }
            None => anyhow::bail!("record wait: nothing is recording"),
        },
        Some("stop") => match slot.take() {
            Some(rec) => {
                rec.stop.store(true, Ordering::Relaxed);
                let frames = rec.task.await?;
                tracing::info!("record: {frames} frames (stopped early)");
                Ok(())
            }
            None => anyhow::bail!("record stop: nothing is recording"),
        },
        Some(name) => {
            if slot.is_some() {
                anyhow::bail!(
                    "record {name}: already recording (record wait or record stop first)"
                );
            }
            let ms = it
                .next()
                .map(str::parse::<u64>)
                .transpose()
                .map_err(|_| anyhow::anyhow!("record {name}: bad duration"))?
                .ok_or_else(|| anyhow::anyhow!("record {name}: needs <ms>"))?;
            let fps = match it.next() {
                Some(v) => v
                    .parse::<u32>()
                    .map_err(|_| anyhow::anyhow!("record {name}: bad fps {v:?}"))?,
                None => 15,
            };
            anyhow::ensure!(
                fps > 0 && fps <= 60,
                "record {name}: fps {fps} out of range 1–60"
            );
            *slot = Some(start_recording(
                ws.clone(),
                dir.to_path_buf(),
                name.to_string(),
                ms,
                fps,
                cx,
            ));
            Ok(())
        }
        None => anyhow::bail!("record needs <name> <ms> [fps] | stop | wait"),
    }
}

/// Render a frame every `1000/fps` ms for `ms` ms, writing `f%05d.png` files under
/// `<name>.frames/`. The real capture instant goes into `<name>.ffconcat` as each frame's
/// duration, so a frame that took long still plays for as long as it was on screen — dropped
/// frames don't speed the clip up. Runs beside the command loop: the `send`/`route`/`wait` lines
/// after `record` are what gets filmed.
fn start_recording(
    ws: Entity<Workspace>,
    dir: PathBuf,
    name: String,
    ms: u64,
    fps: u32,
    cx: &mut AsyncApp,
) -> Recording {
    let frames_dir = dir.join(format!("{name}.frames"));
    let concat_path = dir.join(format!("{name}.ffconcat"));
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let task = cx.spawn(async move |cx| {
        std::fs::create_dir_all(&frames_dir)?;
        let started = Instant::now();
        let interval = Duration::from_secs_f64(1. / fps as f64);
        let mut times = Vec::new();
        let mut index: u32 = 0;
        while started.elapsed() < Duration::from_millis(ms) && !flag.load(Ordering::Relaxed) {
            let image = cx.update(|cx| -> anyhow::Result<image::RgbaImage> {
                let main = ws
                    .read(cx)
                    .main_window
                    .ok_or_else(|| anyhow::anyhow!("no main window"))?;
                main.update(cx, |_, window, cx| {
                    park_pointer(window, cx);
                    frame_image(window)
                })?
            })?;
            times.push(started.elapsed().as_secs_f64());
            let path = frames_dir.join(format!("f{index:05}.png"));
            index += 1;
            cx.background_executor()
                .spawn(async move { save(image, &path) })
                .await?;
            let spent = started.elapsed().as_secs_f64() - times.last().copied().unwrap_or(0.);
            let left = interval.as_secs_f64() - spent;
            if left > 0. {
                cx.background_executor()
                    .timer(Duration::from_secs_f64(left))
                    .await;
            }
        }
        if let Some(parent) = concat_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut concat = String::from("ffconcat version 1.0\n");
        for (i, &t) in times.iter().enumerate() {
            let till = times
                .get(i + 1)
                .copied()
                .unwrap_or(t + interval.as_secs_f64());
            concat.push_str(&format!(
                "file '{name}.frames/f{i:05}.png'\nduration {:.4}\n",
                till - t
            ));
        }
        std::fs::write(&concat_path, concat)?;
        Ok(times.len() as u32)
    });
    Recording { stop, task }
}

/// What `perf type` types, over and over: words and spaces, as prose is typed.
const TYPED: &str =
    "the quick brown fox jumps over the lazy dog while the agent reads the build log ";

/// `perf frames|scroll|type|mark …` (see the header): input dispatched as events, never real OS
/// input, and each step waits for the frame that shows it.
async fn perf(ws: &Entity<Workspace>, arg: &str, cx: &mut AsyncApp) -> anyhow::Result<()> {
    use crate::perf::{BUDGET, ms, summarize};
    anyhow::ensure!(crate::perf::on(), "perf: launch with TREK_PERF=1");
    // Before the main window is looked for: a probe written before launch waits for it.
    if arg.split_whitespace().next() == Some("probe") {
        return perf_probe(ws, arg, cx).await;
    }
    let main = cx
        .update(|cx| ws.read(cx).main_window)
        .ok_or_else(|| anyhow::anyhow!("no main window"))?;
    let args: Vec<&str> = arg.split_whitespace().collect();
    let num = |i: usize, what: &str| -> anyhow::Result<u64> {
        args.get(i)
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| anyhow::anyhow!("perf: {arg:?}: bad or missing {what}"))
    };
    let frame_pairs = |frames: &[crate::perf::Frame]| {
        let took: Vec<Duration> = frames.iter().map(crate::perf::Frame::took).collect();
        let s = summarize(&took, BUDGET);
        format!("frames={} {}", s.n, s.pairs("frame_"))
    };
    match args.first().copied() {
        Some("mark") => tracing::info!(
            "perf: mark label={} at={}",
            args.get(1).unwrap_or(&"-"),
            chrono::Utc::now().timestamp_millis()
        ),
        // Enter in the focused composer, then the first frame painted with an answer's text in
        // the thread on screen (ADEMark's First Word, with the mock in place of its replay
        // server): `turn` is when the turn began, as the request would go out.
        Some("firstword") => {
            let label = args.get(1).unwrap_or(&"firstword");
            let assistant = |cx: &mut AsyncApp| {
                cx.update(|cx| {
                    let ws = ws.read(cx);
                    let Route::Thread(id) = &ws.route else {
                        return (None, false, 0, false);
                    };
                    let Some(live) = ws.live.get(id) else {
                        return (Some(id.clone()), false, 0, false);
                    };
                    let answers = live
                        .items
                        .iter()
                        .filter(|i| {
                            matches!(i, trek_core::store::Item::Assistant { text } if !text.trim().is_empty())
                        })
                        .count();
                    (
                        Some(id.clone()),
                        live.turn_started.is_some(),
                        answers,
                        !live.queued.is_empty(),
                    )
                })
            };
            let (before_id, _, before, _) = assistant(cx);
            // The wall clock too: a stand-in server says when the request reached it by that.
            let at = chrono::Utc::now().timestamp_micros() as f64 / 1000.;
            let began = Instant::now();
            let typed = main.update(cx, |_, window, cx| {
                window.focused(cx).is_some()
                    && window
                        .dispatch_keystroke(Keystroke::parse("enter").expect("enter parses"), cx)
            })?;
            anyhow::ensure!(typed, "perf firstword: nothing has the keyboard");
            // How long the key's own handling took, and when the thread and its turn were there
            // (a message held, as one is while its history loads, shows as `held`).
            let dispatched = began.elapsed();
            let (mut turn, mut thread, mut held) = (None, None, false);
            // The first frame painted once the turn is there: the message and the working bar.
            let (_keep, frames) = crate::perf::next_frame();
            let mut shown = None;
            loop {
                if shown.is_none()
                    && let Ok(Some(f)) = frames.try_recv()
                {
                    shown = Some(f.painted.saturating_duration_since(began));
                }
                let (id, running, answers, queued) = assistant(cx);
                if id != before_id && thread.is_none() {
                    thread = Some(began.elapsed());
                }
                held |= queued;
                if running && turn.is_none() {
                    turn = Some(began.elapsed());
                }
                let base = if id.is_some() && id == before_id {
                    before
                } else {
                    0
                };
                if answers > base {
                    break;
                }
                anyhow::ensure!(
                    began.elapsed() < Duration::from_secs(30),
                    "perf firstword: no answer within 30 s"
                );
                cx.background_executor()
                    .timer(Duration::from_millis(1))
                    .await;
            }
            let answered = began.elapsed();
            let (tx, rx) = crate::perf::next_frame();
            let frame = painted_within(tx, rx, Duration::from_secs(2), cx).await;
            tracing::info!(
                "perf: firstword label={label} ms={} turn={} answered={} dispatched={} thread={} held={held} shown={} at={at:.1}",
                ms(frame.map_or(began.elapsed(), |f| f
                    .painted
                    .saturating_duration_since(began))),
                turn.map_or("-".into(), ms),
                ms(answered),
                ms(dispatched),
                thread.map_or("-".into(), ms),
                shown.map_or("-".into(), ms)
            );
        }
        // Which threads have an agent session alive (`reap_idle_sessions` ends the idle ones),
        // by title, as `|`-separated words with spaces made `_`.
        Some("sessions") => {
            let label = args.get(1).unwrap_or(&"sessions");
            let alive = cx.update(|cx| {
                let ws = ws.read(cx);
                let mut titles: Vec<String> = ws
                    .live
                    .iter()
                    .filter(|(_, l)| l.commands.is_some())
                    .filter_map(|(id, _)| ws.thread(id).map(|t| t.title.replace(' ', "_")))
                    .collect();
                titles.sort();
                titles
            });
            tracing::info!(
                "perf: sessions label={label} alive={} titles={}",
                alive.len(),
                alive.join("|")
            );
        }
        // What Trek itself holds: transcripts in memory, and the main window's parsed answers.
        Some("mem") => {
            let label = args.get(1).unwrap_or(&"mem");
            let held = main.update(cx, |root, _, cx| {
                let view = root
                    .downcast::<gpui_kit::component::Root>()
                    .ok()
                    .map(|r| r.read(cx).view().clone());
                let md = view
                    .and_then(|v| v.downcast::<crate::root::TrekWindow>().ok())
                    .map(|trek| trek.read(cx).thread_view.read(cx).held(cx))
                    .unwrap_or_default();
                let ws = ws.read(cx);
                let loaded = ws.live.values().filter(|l| l.loaded);
                let (threads, items, bytes) = loaded.fold((0, 0, 0), |(t, n, b), l| {
                    let text: usize = l.items.iter().map(item_bytes).sum();
                    (t + 1, n + l.items.len(), b + text)
                });
                // Shaped text kept for the next frame, and how much of it is of text that's gone.
                let (layouts, alive) = gpui_kit::base::text::retained_layouts();
                format!(
                    "live_threads={threads} live_items={items} live_text_kb={} {md} layouts={layouts} layouts_dead={} {} {}",
                    bytes / 1024,
                    layouts - alive,
                    crate::pictures::held(cx),
                    crate::artifact::held(cx)
                )
            })?;
            tracing::info!("perf: mem label={label} {held}");
        }
        Some("frames") => {
            let span = num(1, "<ms>")?;
            let label = args.get(2).unwrap_or(&"frames");
            crate::perf::record();
            // Beside the frames, how late the main thread comes back to a 5 ms timer: work done
            // outside a frame (a save, a parse) shows there and not in frame times.
            let stop = Arc::new(AtomicBool::new(false));
            let sampler = {
                let stop = stop.clone();
                cx.spawn(async move |cx| {
                    let mut lags = vec![];
                    while !stop.load(Ordering::Relaxed) {
                        let asked = Instant::now();
                        cx.background_executor()
                            .timer(Duration::from_millis(5))
                            .await;
                        lags.push(asked.elapsed().saturating_sub(Duration::from_millis(5)));
                    }
                    lags
                })
            };
            cx.background_executor()
                .timer(Duration::from_millis(span))
                .await;
            stop.store(true, Ordering::Relaxed);
            let lags = sampler.await;
            let frames = crate::perf::take_recorded();
            tracing::info!(
                "perf: frames label={label} ms={span} {} {}",
                frame_pairs(&frames),
                summarize(&lags, BUDGET).pairs("lag_")
            );
        }
        Some("board") => designs::perf(ws, &args[1..], cx).await?,
        Some("scroll") => {
            let id = *args
                .get(1)
                .ok_or_else(|| anyhow::anyhow!("perf scroll <element id> <px> <steps> <label>"))?;
            let dy: f32 = args
                .get(2)
                .and_then(|v| v.parse().ok())
                .ok_or_else(|| anyhow::anyhow!("perf scroll: bad or missing <px>"))?;
            let steps = num(3, "<steps>")?;
            let label = args.get(4).unwrap_or(&"scroll");
            // The pointer goes over the element once, as a hand on a wheel stays put: over the
            // middle of what's on screen of it (a tall row's own middle can be off the window).
            let position =
                main.update(cx, |_, window, cx| -> anyhow::Result<Point<Pixels>> {
                    // `@center`: the middle of the window, which is over the transcript whatever
                    // rows it shows (a long answer's later parts have no id of their own to aim at).
                    if id == "@center" {
                        POINTER_SCRIPTED.store(true, Ordering::Relaxed);
                        let size = window.viewport_size();
                        let position = point(size.width / 2., size.height / 2.);
                        window.dispatch_event(
                            PlatformInput::MouseMove(MouseMoveEvent {
                                position,
                                pressed_button: None,
                                modifiers: Default::default(),
                            }),
                            cx,
                        );
                        return Ok(position);
                    }
                    pointer(window, "hover", id, cx)?;
                    let id = element_id(id);
                    let found = gpui_kit::base::test_support::snapshots(window)
                        .into_iter()
                        .find(|s| s.path().last() == Some(&id));
                    let bounds = found
                        .ok_or_else(|| anyhow::anyhow!("perf scroll: {id:?} went away"))?
                        .bounds();
                    Ok(bounds
                        .intersect(&Bounds::new(point(px(0.), px(0.)), window.viewport_size()))
                        .center())
                })??;
            crate::perf::record();
            let (mut latency, mut unpainted) = (vec![], 0);
            for _ in 0..steps {
                let began = Instant::now();
                let (tx, rx) = crate::perf::next_frame();
                main.update(cx, |_, window, cx| {
                    let event = ScrollWheelEvent {
                        position,
                        delta: ScrollDelta::Pixels(point(px(0.), px(-dy))),
                        ..Default::default()
                    };
                    window.dispatch_event(event.to_platform_input(), cx);
                })?;
                match painted_within(tx, rx, Duration::from_millis(500), cx).await {
                    Some(f) => latency.push(f.painted.saturating_duration_since(began)),
                    // Nothing to draw (the end of the list), or no frame in time.
                    None => unpainted += 1,
                }
                let spent = began.elapsed();
                if spent < BUDGET {
                    cx.background_executor().timer(BUDGET - spent).await;
                }
            }
            let frames = crate::perf::take_recorded();
            let l = summarize(&latency, BUDGET);
            tracing::info!(
                "perf: scroll label={label} steps={steps} unpainted={unpainted} {} {}",
                frame_pairs(&frames),
                l.pairs("latency_")
            );
        }
        Some("type") => {
            let count = num(1, "<count>")? as usize;
            let label = args.get(2).unwrap_or(&"type");
            crate::perf::record();
            let (mut latency, mut unpainted) = (vec![], 0);
            for c in TYPED.chars().cycle().take(count) {
                let began = Instant::now();
                let (tx, rx) = crate::perf::next_frame();
                let typed = main.update(cx, |_, window, cx| {
                    window.focused(cx).is_some()
                        && window.dispatch_keystroke(
                            Keystroke {
                                modifiers: Modifiers::default(),
                                key: String::new(),
                                key_char: Some(c.to_string()),
                            },
                            cx,
                        )
                })?;
                anyhow::ensure!(
                    typed,
                    "perf type: nothing has the keyboard (focus a field first)"
                );
                match painted_within(tx, rx, Duration::from_millis(500), cx).await {
                    Some(f) => latency.push(f.painted.saturating_duration_since(began)),
                    None => unpainted += 1,
                }
                // About 20 keys a second, a fast typist's pace.
                let spent = began.elapsed();
                if spent < Duration::from_millis(50) {
                    cx.background_executor()
                        .timer(Duration::from_millis(50) - spent)
                        .await;
                }
            }
            let frames = crate::perf::take_recorded();
            let l = summarize(&latency, BUDGET);
            tracing::info!(
                "perf: type label={label} keys={count} unpainted={unpainted} {} {} latency_mean={}",
                frame_pairs(&frames),
                l.pairs("latency_"),
                ms(latency.iter().sum::<Duration>() / latency.len().max(1) as u32)
            );
        }
        // The thread with this in its title opens, as a click on it does: how long until its
        // history is in memory, and until the frame showing it is painted.
        Some("open") => {
            let wanted = args[1..].join(" ").to_lowercase();
            let began = Instant::now();
            let id = cx.update(|cx| {
                ws.update(cx, |ws, cx| {
                    let id = ws
                        .threads
                        .iter()
                        .find(|t| t.title.to_lowercase().contains(&wanted))
                        .map(|t| t.id.clone())?;
                    ws.navigate(Route::Thread(id.clone()), cx);
                    Some(id)
                })
            });
            let id = id.ok_or_else(|| anyhow::anyhow!("perf open: no title has {wanted:?}"))?;
            let items = loop {
                let loaded = cx.update(|cx| {
                    let ws = ws.read(cx);
                    let live = ws.live.get(&id).filter(|l| l.loaded);
                    live.map(|l| l.items.len())
                });
                if let Some(items) = loaded {
                    break items;
                }
                anyhow::ensure!(
                    began.elapsed() < Duration::from_secs(120),
                    "perf open: its history didn't load"
                );
                cx.background_executor()
                    .timer(Duration::from_millis(1))
                    .await;
            };
            let loaded = began.elapsed();
            let (tx, rx) = crate::perf::next_frame();
            let frame = painted_within(tx, rx, Duration::from_secs(5), cx).await;
            tracing::info!(
                "perf: open items={items} loaded={} painted={}",
                ms(loaded),
                ms(frame.map_or(began.elapsed(), |f| f
                    .painted
                    .saturating_duration_since(began)))
            );
        }
        // Above other apps' windows, without the keyboard: macOS takes a moment to say whether
        // it's visible, and the display link runs only if it is.
        Some("front") => {
            main.update(cx, |_, window, _| {
                crate::system::order_front_quietly(window)
            })?;
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            let visible = main.update(cx, |_, window, _| {
                crate::system::order_front_quietly(window)
            })?;
            tracing::info!("perf: front visible={visible}");
        }
        _ => anyhow::bail!(
            "perf frames <ms> <label> | scroll <element id>|@center <px> <steps> <label> | type <count> <label> | open <title> | front | mark <label> | mem <label> | probe <label> [n] | firstword <label> | sessions <label>"
        ),
    }
    Ok(())
}

/// The probe string of ADEMark's echo timer (ademark.dev, TESTS.md §1.3).
const PROBE: &str = "ademarkqz";

/// `perf probe <label> [n]`: ADEMark's echo timer, in the process. Its probe string goes in one
/// character every 50 ms ±20 % into whatever has the keyboard (one sent while nothing has it is
/// lost, as a real key is), from the moment the command runs, waiting for the main window if
/// there is none yet; `ready` is the paint of the frame that shows the `n`-th character taken
/// (default 2: ADEMark's Ready is the first frame where OCR reads two). The field is cleared
/// after. Logs wall-clock `started_at` and `ready_at` (unix ms) for a driver timing a launch.
async fn perf_probe(ws: &Entity<Workspace>, arg: &str, cx: &mut AsyncApp) -> anyhow::Result<()> {
    use crate::perf::ms;
    let args: Vec<&str> = arg.split_whitespace().collect();
    let label = args.get(1).copied().unwrap_or("probe");
    let want: usize = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(2).max(1);
    let began = Instant::now();
    let began_at = chrono::Utc::now().timestamp_millis();
    let (mut taken, mut sent) = (0usize, 0usize);
    let mut seed = began_at as u64 | 1;
    let ready = loop {
        anyhow::ensure!(
            began.elapsed() < Duration::from_secs(60),
            "perf probe: {taken} of {want} characters taken in 60 s"
        );
        let slot = Instant::now();
        let main = cx.update(|cx| ws.read(cx).main_window);
        let c = PROBE.chars().nth(sent % PROBE.len()).expect("probe char");
        sent += 1;
        let (tx, rx) = crate::perf::next_frame();
        let typed = main.is_some_and(|main| {
            main.update(cx, |_, window, cx| {
                window.focused(cx).is_some()
                    && window.dispatch_keystroke(
                        Keystroke {
                            modifiers: Modifiers::default(),
                            key: String::new(),
                            key_char: Some(c.to_string()),
                        },
                        cx,
                    )
            })
            .unwrap_or(false)
        });
        if typed {
            taken += 1;
            if taken >= want {
                break painted_within(tx, rx, Duration::from_secs(2), cx).await;
            }
        }
        // 50 ms ±20 %, uniform (xorshift), so the cadence can't lock to the display's.
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let wait = Duration::from_micros(40_000 + seed % 20_001);
        let spent = slot.elapsed();
        if spent < wait {
            cx.background_executor().timer(wait - spent).await;
        }
    };
    let ready = ready.map_or(began.elapsed(), |f| {
        f.painted.saturating_duration_since(began)
    });
    if let Some(main) = cx.update(|cx| ws.read(cx).main_window) {
        let _ = main.update(cx, |_, window, cx| {
            for k in ["secondary-a", "backspace"] {
                window.dispatch_keystroke(Keystroke::parse(k).expect("parses"), cx);
            }
        });
    }
    tracing::info!(
        "perf: probe label={label} ready={} started_at={began_at} ready_at={} taken={taken} sent={sent}",
        ms(ready),
        began_at + ready.as_millis() as i64
    );
    Ok(())
}

/// The text a transcript item keeps in memory, in bytes (`perf mem`).
fn item_bytes(item: &trek_core::store::Item) -> usize {
    use trek_core::store::Item;
    match item {
        Item::User { text, images, .. } => {
            text.len() + images.iter().map(String::len).sum::<usize>()
        }
        Item::Assistant { text } | Item::Reasoning { text } | Item::Limit { text, .. } => {
            text.len()
        }
        Item::Notice { text } | Item::Error { text } => text.len(),
        Item::Tool {
            id,
            title,
            detail,
            output,
            ..
        } => id.len() + title.len() + detail.len() + output.len(),
        Item::TurnEnd { .. } | Item::Handoff { .. } => 0,
    }
}

/// The frame `perf::next_frame` was armed for, or `None` after `limit`.
async fn painted_within(
    tx: async_channel::Sender<Option<crate::perf::Frame>>,
    rx: async_channel::Receiver<Option<crate::perf::Frame>>,
    limit: Duration,
    cx: &mut AsyncApp,
) -> Option<crate::perf::Frame> {
    let executor = cx.background_executor().clone();
    let timeout = cx.background_executor().spawn(async move {
        executor.timer(limit).await;
        let _ = tx.try_send(None);
    });
    let frame = rx.recv().await.ok().flatten();
    drop(timeout);
    frame
}

fn quit(cx: &mut AsyncApp) -> anyhow::Result<()> {
    // As the Quit menu item does.
    cx.update(crate::root::quit);
    Ok(())
}

/// `windows`: every window of the app as the window server has it, to `windows.json`: its
/// number (what `screencapture -l` takes), the display it's on, its frame on the desktop and
/// whether macOS is drawing it. The main window is marked.
#[cfg(target_os = "macos")]
fn windows(ws: &Entity<Workspace>, dir: &Path, cx: &mut App) -> anyhow::Result<()> {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let main = ws.read(cx).main_window.and_then(|main| {
        main.update(cx, |_, window, _| {
            let handle = HasWindowHandle::window_handle(&*window).ok()?;
            let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
                return None;
            };
            // SAFETY: `ns_view` is the live NSView GPUI created for this window; `window` is a
            // plain AppKit getter, on the main thread.
            let ns_window: *mut AnyObject =
                unsafe { msg_send![appkit.ns_view.as_ptr().cast::<AnyObject>(), window] };
            (!ns_window.is_null()).then_some(ns_window.cast_const().cast())
        })
        .ok()
        .flatten()
    });
    let list = crate::test_display::windows(main);
    std::fs::write(dir.join("windows.json"), format!("{list:#}\n"))?;
    Ok(())
}

/// The `freeze` command's hold on the main thread: its own frame, so a stacks file names it.
#[inline(never)]
fn hold_the_main_thread_for_a_freeze_check(how_long: Duration) {
    std::thread::sleep(std::hint::black_box(how_long));
}

fn run(ws: &Entity<Workspace>, verb: &str, arg: &str, cx: &mut App) -> anyhow::Result<()> {
    // The picture-in-picture window of background computer use, as its buttons and the menu
    // bar icon drive it.
    if verb == "background-use" {
        let b = ws.read(cx).background_use.clone();
        if arg == "stop" {
            crate::background_use::BackgroundUse::stop_current(&b, cx);
            return Ok(());
        }
        return b.update(cx, |b, cx| {
            match arg {
                "fold" => b.set_folded(true, cx),
                "unfold" => b.set_folded(false, cx),
                "hide" => b.tuck(cx),
                "show" => b.show(cx),
                "toggle" => b.toggle(cx),
                "next" => b.next(cx),
                _ => anyhow::bail!("background-use fold|unfold|hide|show|toggle|next|stop"),
            }
            Ok(())
        });
    }
    if verb == "accounts-demo" {
        usage_demo(ws, cx);
        accounts_demo(ws, cx);
        return Ok(());
    }
    if verb == "usage-demo" {
        usage_demo(ws, cx);
        if !arg.is_empty() {
            usage_demo_in_use(ws, arg, cx)?;
        }
        return Ok(());
    }
    if verb == "basecamp-demo" {
        usage_demo(ws, cx);
        return basecamp_demo(ws, cx);
    }
    // `google-agents-demo`: Antigravity CLI, the registry's Google Antigravity (added) and
    // Gemini CLI, signed in with models; `google-agents-demo registry-only`: without the CLI.
    if verb == "google-agents-demo" {
        google_agents_demo(ws, arg == "registry-only", cx);
        return Ok(());
    }
    // `grok-build-demo none|old|new|same|both`: which of Grok Build's two CLIs detection found.
    if verb == "grok-build-demo" {
        return ws.update(cx, |ws, cx| ws.pretend_grok_build(arg, cx));
    }
    if verb == "models-demo" && arg == "site" {
        return site_demo(ws, cx);
    }
    if verb == "models-demo" {
        match arg.trim() {
            "off" => models_demo_off(ws, cx),
            _ => models_demo(ws, cx),
        }
        return Ok(());
    }
    if verb == "limits-demo" {
        limits_demo(ws, cx);
        return Ok(());
    }
    if verb == "compact-demo" {
        compact_demo(ws, cx);
        return Ok(());
    }
    if verb == "update-demo" {
        return update_demo(ws, arg, cx);
    }
    if verb == "reading" {
        let on = crate::speech::playing(cx).is_some();
        match arg.trim() {
            "on" => anyhow::ensure!(on, "reading: nothing is being read aloud"),
            "off" => anyhow::ensure!(!on, "reading: an answer is still being read aloud"),
            other => anyhow::bail!("reading {other}? (on|off)"),
        }
        return Ok(());
    }
    if verb == "resume-demo" {
        return resume_demo(ws, arg, cx);
    }
    if verb == "workers-demo" {
        return workers_demo(ws, arg, cx);
    }
    if verb == "secret-demo" {
        return secret_demo(ws, cx);
    }
    if verb == "secret-use-demo" {
        return secret_use_demo(ws, cx);
    }
    if verb == "server-ask-demo" {
        return server_ask_demo(ws, arg, cx);
    }
    if verb == "server-call" {
        return server_call(ws, arg, cx);
    }
    if verb == "purchase-demo" {
        return purchase_demo(ws, cx);
    }
    if verb == "shop-demo" {
        return shop_demo(ws, cx);
    }
    if verb == "privacy-demo" {
        return privacy_demo(ws, arg, cx);
    }
    // `bots away ask`: the question another computer's schedule waits on, now. By itself it waits
    // for Trek's window to be in front, which the isolated app's never is.
    if (verb, arg.trim()) == ("bots", "away ask") {
        let w = ws.read(cx);
        let (Some(main), Some(q)) = (w.main_window, w.schedule_question()) else {
            anyhow::bail!("bots away ask: no schedule waits for a yes here");
        };
        return main.update(cx, |_, window, cx| {
            crate::bots::runs_on::question(ws, q, window, cx)
        });
    }
    if verb == "pr-demo" {
        pr_demo(ws, arg, cx);
        return Ok(());
    }
    if verb == "import-demo" {
        return import_demo(ws, cx);
    }
    if verb == "checks-demo" {
        return checks_demo(ws, arg, cx);
    }
    if verb == "pulls-demo" {
        return pulls::run(ws, arg, cx);
    }
    // `update-task registered|gone` (Windows): the scheduled task that updates Trek while it's
    // closed, as Task Scheduler has it (the capture build's own name: never the installed Trek's).
    if verb == "update-task" {
        anyhow::ensure!(cfg!(windows), "update-task: Windows' alone");
        #[cfg(windows)]
        {
            let there =
                trek_core::update::closed::task::registered(crate::workspace::update_task_name());
            match arg.trim() {
                "registered" => anyhow::ensure!(there, "update-task: no task in Task Scheduler"),
                "gone" => anyhow::ensure!(!there, "update-task: the task is still there"),
                other => anyhow::bail!("update-task {other}? (registered|gone)"),
            }
        }
        return Ok(());
    }
    // `opencode-history <n>`: OpenCode 1.x's and 2's sessions read as one history, as Trek reads
    // OpenCode's folder: a database both wrote (sessions in 1.x's tables, 2's, and both:
    // trek-core's fixture), in a folder of the check's own, holds `n` threads, each once.
    if verb == "opencode-history" {
        let n: usize = arg.trim().parse()?;
        let dir = trek_core::paths::data_dir().join("opencode-demo");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        let db = rusqlite::Connection::open(dir.join("opencode.db"))?;
        db.execute_batch("PRAGMA foreign_keys = OFF;")?;
        db.execute_batch(include_str!(
            "../../trek-core/fixtures/opencode-v1-and-v2.sql"
        ))?;
        drop(db);
        let threads =
            trek_core::import::opencode::scan_dir(&dir, 0, &std::collections::HashSet::new());
        let mut ids: Vec<&str> = threads.iter().map(|t| t.native_id.as_str()).collect();
        ids.sort_unstable();
        let all = ids.len();
        ids.dedup();
        anyhow::ensure!(
            all == n && ids.len() == all,
            "opencode-history: {all} threads ({ids:?}), not {n} once each"
        );
        return Ok(());
    }
    // `toasts <n>`: how many toasts are up in the main window (ones on their way out included);
    // `toasts clear`: all of them taken down, so none sits over the next check.
    if verb == "toasts" {
        let main = ws
            .read(cx)
            .main_window
            .ok_or_else(|| anyhow::anyhow!("no main window"))?;
        match arg.trim() {
            "clear" => main.update(cx, |_, window, cx| {
                for key in crate::toast::keys(window, cx) {
                    crate::toast::dismiss(window, &key, cx);
                }
            })?,
            n => {
                let n: usize = n.parse().map_err(|_| anyhow::anyhow!("toasts <n>|clear"))?;
                let up = main.update(cx, |_, window, cx| crate::toast::count(window, cx))?;
                anyhow::ensure!(up == n, "toasts: {up} up, not {n}");
            }
        }
        return Ok(());
    }
    if verb == "toast" {
        anyhow::ensure!(!arg.is_empty(), "toast [undo|error|guarded] <message>");
        let (kind, rest) = arg.split_once(' ').unwrap_or((arg, ""));
        match kind {
            // The offer Trek makes at launch from a folder Windows' ransomware protection guards
            // (`relocate::guarded_offer`), as from `rest`: its words, and Move Trek. Where the
            // running Trek is can't change mid-run; finding the guard is update.rs's tests'.
            "guarded" => {
                use trek_core::update::{Blocker, KnownFolder};
                let folder = match rest.trim() {
                    "Documents" => KnownFolder::Documents,
                    "Desktop" => KnownFolder::Desktop,
                    other => anyhow::bail!("toast guarded {other}? (Documents|Desktop)"),
                };
                let (message, undo) = crate::workspace::relocate::guarded_offer(
                    Some(Blocker::GuardedFolder(folder)),
                    true,
                )
                .ok_or_else(|| anyhow::anyhow!("toast guarded: no offer"))?;
                ws.update(cx, |_, cx| {
                    cx.emit(crate::workspace::WorkspaceEvent::Toast {
                        message,
                        undo: Some(undo),
                    })
                });
            }
            "undo" => ws.update(cx, |_, cx| {
                cx.emit(crate::workspace::WorkspaceEvent::Toast {
                    message: rest.into(),
                    undo: Some(crate::workspace::UndoAction::Unsettle(String::new())),
                })
            }),
            "error" => {
                let main = ws
                    .read(cx)
                    .main_window
                    .ok_or_else(|| anyhow::anyhow!("no main window"))?;
                main.update(cx, |_, window, cx| {
                    crate::toast::push(window, crate::toast::Toast::error(rest.to_string()), cx)
                })?;
            }
            _ => ws.update(cx, |_, cx| {
                cx.emit(crate::workspace::WorkspaceEvent::Toast {
                    message: arg.into(),
                    undo: None,
                })
            }),
        }
        return Ok(());
    }
    if verb == "range" {
        use trek_core::basecamp::Range;
        let range = match arg {
            "today" => Range::Today,
            "week" => Range::Week,
            "month" => Range::Month,
            "all" => Range::All,
            // `custom:2026-11-01..2026-11-14`
            a if a.starts_with("custom:") => {
                let (from, to) = a["custom:".len()..]
                    .split_once("..")
                    .ok_or_else(|| anyhow::anyhow!("range: custom:<from>..<to>"))?;
                let day = |d: &str| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d");
                Range::custom(day(from)?, day(to)?)
            }
            _ => anyhow::bail!(
                "range: unknown range {arg:?} (today|week|month|all|custom:YYYY-MM-DD..YYYY-MM-DD)"
            ),
        };
        let main = ws
            .read(cx)
            .main_window
            .ok_or_else(|| anyhow::anyhow!("no main window"))?;
        main.update(cx, |root, _, cx| {
            let view = root
                .downcast::<gpui_kit::component::Root>()
                .ok()
                .map(|r| r.read(cx).view().clone());
            if let Some(trek) = view.and_then(|v| v.downcast::<crate::root::TrekWindow>().ok()) {
                let basecamp = trek.read(cx).basecamp.clone();
                basecamp.update(cx, |b, cx| b.set_range(range, cx));
            }
        })?;
        cx.refresh_windows();
        return Ok(());
    }
    // Basecamp's trend measure, and the drawer of threads behind a figure: `metric time|tokens|
    // cost|turns`, `pick all|failed|finished|stopped|waited|approvals|subagents|lines|prs|cached|
    // none`.
    if verb == "metric" || verb == "pick" {
        use crate::basecamp::Metric;
        use trek_core::basecamp::insights::Pick;
        let main = ws
            .read(cx)
            .main_window
            .ok_or_else(|| anyhow::anyhow!("no main window"))?;
        enum Do {
            Metric(Metric),
            Pick(Option<(Pick, String)>),
        }
        let what = if verb == "metric" {
            Do::Metric(match arg {
                "time" => Metric::AgentTime,
                "tokens" => Metric::Tokens,
                "cost" => Metric::Cost,
                "turns" => Metric::Turns,
                _ => anyhow::bail!("metric: unknown {arg:?} (time|tokens|cost|turns)"),
            })
        } else {
            Do::Pick(
                match arg {
                    "none" => None,
                    "all" => Some((Pick::All, "Threads")),
                    "failed" => Some((Pick::Failed, "Failed turns")),
                    "finished" => Some((Pick::Finished, "Finished turns")),
                    "stopped" => Some((Pick::Stopped, "Stopped turns")),
                    "waited" => Some((Pick::Waited, "Waited on you")),
                    "approvals" => Some((Pick::Approvals, "Approvals")),
                    "subagents" => Some((Pick::SubAgents, "Sub-agents")),
                    "lines" => Some((Pick::Lines, "Lines changed")),
                    "prs" => Some((Pick::PrsOpened, "Pull requests opened")),
                    "cached" => Some((Pick::Cached, "Cache reads")),
                    _ => anyhow::bail!("pick: unknown {arg:?}"),
                }
                .map(|(p, t)| (p, t.to_string())),
            )
        };
        main.update(cx, |root, _, cx| {
            let view = root
                .downcast::<gpui_kit::component::Root>()
                .ok()
                .map(|r| r.read(cx).view().clone());
            if let Some(trek) = view.and_then(|v| v.downcast::<crate::root::TrekWindow>().ok()) {
                let basecamp = trek.read(cx).basecamp.clone();
                basecamp.update(cx, |b, cx| match what {
                    Do::Metric(m) => b.set_metric(m, cx),
                    Do::Pick(Some((p, t))) => b.show_threads(p, t, cx),
                    Do::Pick(None) => b.close_threads(cx),
                });
            }
        })?;
        cx.refresh_windows();
        return Ok(());
    }
    // The web remote's pairing link, for a browser to open: the phone server on the loopback (as
    // for `pair-phone`), with the web remote beside it, and a pairing code shown for a phone's
    // browser, its link written to `pair-web.txt`. The page it opens is trekdesktop.com's, or the
    // copy `TREK_WEB_REMOTE_PAGE` names (`script/site/serve.mjs`), which a live check drives.
    if verb == "pair-web" {
        let url = ws.update(cx, |ws, cx| -> anyhow::Result<String> {
            ws.start_loopback_remote(cx)?;
            ws.offer_pairing(cx);
            ws.remote
                .as_ref()
                .and_then(|r| r.offer.as_ref())
                .and_then(|o| o.web_url.clone())
                .ok_or_else(|| {
                    anyhow::anyhow!("pair-web: no link for a browser (is the web remote off?)")
                })
        })?;
        if let Some(dir) = std::env::var_os("TREK_SHOT_DIR") {
            std::fs::write(Path::new(&dir).join("pair-web.txt"), url)?;
        }
        cx.refresh_windows();
        return Ok(());
    }
    // A stand-in iPhone pairs with this Trek as the iPhone app does: Trek's own client, pinned to
    // the phone server's certificate, says `pair` with the code Settings shows and `ios` as its
    // platform, and stays connected. An isolated run starts no phone server, so one starts on the
    // loopback alone (`Workspace::start_loopback_remote`). `pair-phone [name]`; `pair-phone leave`
    // disconnects it (the sidebar then says when it was last seen).
    // `pair-self`: this Trek pairs with its own phone server on the loopback as another machine
    // would ("machine B", under its own name), and the draft on screen starts its thread there,
    // so what a thread on another machine does can be checked in one isolated app
    // (`machine-files`). Pairing answers a moment later: wait before what needs it. `pair-self
    // leave` undoes it all, as forgetting the machine in Settings does and its revoking this
    // computer as a device: no machine in Devices, no draft set to start there, no pairing left
    // on the phone server (the steps after start where these found the app).
    // `pair-self sleep`: that machine says it's going to sleep and stops answering, `pair-self wake`:
    // it answers again, and `pair-self wont-wake`: it says it's set not to be woken. `power
    // standby|standby-battery|mains|battery`: this computer's power, as the system would say it
    // (`standby`: one that pauses Trek while it sleeps).
    /// When `pair-self` paired (ms; 0: it isn't), for `leave` to know what it started.
    static PAIRED_SELF_AT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
    if verb == "pair-self" && arg == "leave" {
        ws.update(cx, |ws, cx| {
            let host = crate::remote::host_info().id;
            // What was started "there" since is this app's own threads: archived, out of the
            // sidebar (every thread here is the machine's too, so only those).
            let since = PAIRED_SELF_AT.load(std::sync::atomic::Ordering::Relaxed);
            let started: Vec<String> = ws
                .threads
                .iter()
                .filter(|t| since > 0 && t.created_at >= since)
                .map(|t| t.id.clone())
                .collect();
            PAIRED_SELF_AT.store(0, std::sync::atomic::Ordering::Relaxed);
            ws.forget_machine(&host, cx);
            for id in started {
                ws.archive(&id, cx);
            }
            let me = ws.machines.device_id.clone();
            ws.revoke_device(&me, cx);
            ws.cancel_pairing(cx);
        });
        cx.refresh_windows();
        return Ok(());
    }
    if verb == "pair-self" && matches!(arg, "sleep" | "wake" | "wont-wake") {
        return ws.update(cx, |ws, cx| {
            if arg == "wake" {
                return ws.start_loopback_remote(cx);
            }
            let host = crate::remote::host_info().id;
            ws.shot_machine_wakes(&host, arg == "sleep", cx)?;
            if arg == "sleep" {
                ws.loopback_sleeps(cx);
            }
            Ok(())
        });
    }
    if verb == "power" {
        let (pauses, plugged_in) = match arg {
            "standby" => (true, true),
            "standby-battery" => (true, false),
            "mains" => (false, true),
            "battery" => (false, false),
            _ => anyhow::bail!("power standby|standby-battery|mains|battery"),
        };
        let now = crate::power::Power { plugged_in, pauses };
        ws.update(cx, |ws, cx| ws.power_is(now, cx));
        return Ok(());
    }
    if verb == "pair-self" {
        ws.update(cx, |ws, cx| -> anyhow::Result<()> {
            ws.start_loopback_remote(cx)?;
            ws.offer_pairing(cx);
            let offer = ws
                .remote
                .as_ref()
                .and_then(|r| r.offer.clone())
                .ok_or_else(|| anyhow::anyhow!("pair-self: no pairing code"))?;
            let link = crate::machines::PairLink::parse(&offer.url).map_err(anyhow::Error::msg)?;
            PAIRED_SELF_AT.store(
                trek_core::store::now_ms(),
                std::sync::atomic::Ordering::Relaxed,
            );
            ws.pair_machine(link, cx);
            Ok(())
        })?;
        return Ok(());
    }
    // `machine-draft`: the draft on screen starts its thread on the machine `pair-self` made
    // (`machine-draft off`: on this computer again).
    if verb == "machine-draft" {
        ws.update(cx, |ws, cx| -> anyhow::Result<()> {
            let host = crate::remote::host_info().id;
            anyhow::ensure!(
                arg == "off" || ws.machines.get(&host).is_some_and(|m| m.reachable()),
                "machine-draft: pair-self first, and wait for it"
            );
            let crate::workspace::Route::Draft { project } = ws.route.clone() else {
                anyhow::bail!("machine-draft: open a draft first");
            };
            let host = (arg != "off").then_some(host);
            ws.set_draft_machine(project.as_deref(), host, cx);
            Ok(())
        })?;
        cx.refresh_windows();
        return Ok(());
    }
    // A real iPhone pairs with this isolated Trek: the phone server on the local network at the
    // port given (never the owner's 7420), a pairing code offered, and what to type on the phone
    // written to `pair-device.txt` in the shot folder (address, code, short fingerprint, and the
    // link). The phone lists it as "Trek test (isolated)", one more machine beside the owner's;
    // its threads are this run's mock ones. `pair-device <port>`.
    if verb == "pair-device" {
        let port: u16 = arg
            .parse()
            .map_err(|_| anyhow::anyhow!("pair-device: a port, e.g. 7437"))?;
        let offer = ws.update(cx, |ws, cx| -> anyhow::Result<trek_remote::PairingOffer> {
            ws.start_device_remote(port, cx)?;
            ws.offer_pairing(cx);
            ws.remote
                .as_ref()
                .and_then(|r| r.offer.clone())
                .ok_or_else(|| anyhow::anyhow!("pair-device: no pairing code"))
        })?;
        let link = crate::machines::PairLink::parse(&offer.url).map_err(anyhow::Error::msg)?;
        if let Some(dir) = std::env::var_os("TREK_SHOT_DIR") {
            std::fs::write(
                Path::new(&dir).join("pair-device.txt"),
                format!(
                    "address {}\ncode {}\nfingerprint {}\nlink {}\n",
                    link.routes.first().cloned().unwrap_or_default(),
                    offer.code,
                    offer.fingerprint.clone().unwrap_or_default(),
                    offer.url,
                ),
            )?;
        }
        cx.refresh_windows();
        return Ok(());
    }
    if verb == "pair-phone" {
        static STAND_IN: std::sync::Mutex<Option<Arc<trek_remote::client::Client>>> =
            std::sync::Mutex::new(None);
        let mut held = STAND_IN.lock().unwrap_or_else(|e| e.into_inner());
        if arg == "leave" {
            if let Some(phone) = held.take() {
                phone.close();
            }
            return Ok(());
        }
        // `pair-phone upload <name>`: the stand-in sends a small file up as the iPhone app does
        // (`upload_part`, the whole file in one piece), and this Trek keeps it in the data
        // folder's `uploads/` once its free space was checked (`file uploads/*<name>`). The
        // answer comes on this thread later, so the piece goes and isn't waited for here.
        if let Some(name) = arg.strip_prefix("upload ") {
            let phone = held
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("pair-phone upload: pair a stand-in first"))?
                .clone();
            let bytes = format!("Sent up by a stand-in iPhone: {name}\n").into_bytes();
            let part = trek_remote::UploadPart {
                upload_id: uuid::Uuid::new_v4().to_string(),
                name: name.trim().to_string(),
                total: bytes.len() as u64,
                offset: 0,
                data: {
                    use base64::Engine as _;
                    base64::engine::general_purpose::STANDARD.encode(&bytes)
                },
                from: None,
                image: false,
            };
            trek_core::runtime().spawn(async move {
                let answer = phone
                    .request(trek_remote::ClientMessage::UploadPart(part))
                    .await;
                tracing::info!("pair-phone upload: {answer:?}");
            });
            return Ok(());
        }
        let link = ws.update(cx, |ws, cx| -> anyhow::Result<crate::machines::PairLink> {
            ws.start_loopback_remote(cx)?;
            ws.offer_pairing(cx);
            let offer = ws
                .remote
                .as_ref()
                .and_then(|r| r.offer.clone())
                .ok_or_else(|| anyhow::anyhow!("pair-phone: no pairing code"))?;
            crate::machines::PairLink::parse(&offer.url).map_err(anyhow::Error::msg)
        })?;
        let _runtime = trek_core::runtime().enter();
        let phone = trek_remote::client::Client::connect_with(
            link.routes,
            &link.fingerprint,
            trek_remote::client::Auth::Pair {
                code: link.code,
                device_id: "stand-in-iphone".into(),
                device_name: if arg.is_empty() {
                    "Stand-in iPhone"
                } else {
                    arg
                }
                .into(),
            },
            trek_remote::client::ClientOptions {
                platform: Some("ios".into()),
                can: vec![trek_remote::can::ALLOW_MUSE.into()],
                ..Default::default()
            },
        )
        .map_err(|e| anyhow::anyhow!("pair-phone: {e:?}"))?;
        // What the machine sends it (snapshots, rows) is read and let go.
        if let Some(mut events) = phone.events() {
            trek_core::runtime().spawn(async move { while events.recv().await.is_some() {} });
        }
        *held = Some(Arc::new(phone));
        return Ok(());
    }
    // The iPhone tool with a made-up phone (an isolated run never touches the real one): opens the
    // tool, then `phone::PhonePanel::demo` puts it in `arg`'s situation (a PC's has its own).
    #[cfg(any(target_os = "macos", windows))]
    if verb == "phone" {
        let main = ws
            .read(cx)
            .main_window
            .ok_or_else(|| anyhow::anyhow!("no main window"))?;
        main.update(cx, |root, window, cx| -> anyhow::Result<()> {
            let view = root
                .downcast::<gpui_kit::component::Root>()
                .ok()
                .map(|r| r.read(cx).view().clone());
            let Some(trek) = view.and_then(|v| v.downcast::<crate::root::TrekWindow>().ok()) else {
                anyhow::bail!("phone: no Trek window");
            };
            let panel = trek.read(cx).right_panel.clone();
            // `call <method> <json>`: an agent's tool call, its answer written to
            // `$TREK_SHOT_DIR/phone-reply.json` (with `real`, on the user's real phone).
            if let Some(rest) = arg.strip_prefix("call ") {
                let (method, params) = rest.split_once(' ').unwrap_or((rest, "{}"));
                let params: serde_json::Value = serde_json::from_str(params)?;
                let (call, rx) = crate::workspace::phone_use::PhoneCall::probe(method, params);
                let out = std::env::var_os("TREK_SHOT_DIR")
                    .map(PathBuf::from)
                    .ok_or_else(|| anyhow::anyhow!("phone call: no TREK_SHOT_DIR"))?
                    .join("phone-reply.json");
                let _ = std::fs::remove_file(&out);
                std::thread::spawn(move || {
                    let reply = match rx.recv_blocking() {
                        Ok(crate::ipc::Reply::Done(Ok(v))) => serde_json::json!({ "ok": v }),
                        Ok(crate::ipc::Reply::Done(Err(e))) => serde_json::json!({ "error": e }),
                        _ => serde_json::json!({ "error": "no answer" }),
                    };
                    let _ = std::fs::write(&out, reply.to_string());
                });
                panel.update(cx, |p, cx| p.phone_call(call, window, cx));
                return Ok(());
            }
            panel.update(cx, |p, cx| p.open_tool(PanelTool::Phone, window, cx));
            let phone = panel
                .read(cx)
                .phone()
                .ok_or_else(|| anyhow::anyhow!("phone: the iPhone tool didn't open"))?;
            phone.update(cx, |p, cx| p.demo(arg, window, cx))
        })??;
        cx.refresh_windows();
        return Ok(());
    }
    if verb == "tools" {
        let main = ws
            .read(cx)
            .main_window
            .ok_or_else(|| anyhow::anyhow!("no main window"))?;
        main.update(cx, |root, window, cx| -> anyhow::Result<()> {
            let view = root.downcast::<gpui_kit::component::Root>().ok().map(|r| r.read(cx).view().clone());
            let Some(trek) = view.and_then(|v| v.downcast::<crate::root::TrekWindow>().ok()) else {
                anyhow::bail!("tools: no Trek window");
            };
            let panel = trek.read(cx).right_panel.clone();
            match arg {
                "on" => panel.update(cx, |p, cx| {
                    if !p.open {
                        p.toggle(cx);
                    }
                }),
                "off" => panel.update(cx, |p, cx| {
                    if p.open {
                        p.toggle(cx);
                    }
                }),
                // The terminal is the dock under the chat, not a tab of the panel.
                "terminal" => trek.read(cx).terminal_dock.clone().update(cx, |d, cx| d.show(window, cx)),
                "git" | "explorer" | "browser" | "design" | "team" | "sidechat" | "simulator" | "android" | "iphone" => {
                    let tool = match arg {
                        "git" => PanelTool::Git,
                        "explorer" => PanelTool::Explorer,
                        "browser" => PanelTool::Browser,
                        "sidechat" => PanelTool::SideChat,
                        "design" => PanelTool::Design,
                        "team" => PanelTool::Team,
                        "iphone" => PanelTool::Phone,
                        "android" => PanelTool::Android,
                        _ => PanelTool::Simulator,
                    };
                    panel.update(cx, |p, cx| p.open_tool(tool, window, cx));
                }
                _ => anyhow::bail!("tools: unknown argument {arg:?} (on|off|git|explorer|terminal|browser|design|sidechat|simulator|android|iphone)"),
            }
            Ok(())
        })??;
        cx.refresh_windows();
        return Ok(());
    }
    if verb == "terminal" {
        // The terminal on screen without a shell (an isolated Trek starts none): `terminal feed
        // <text>` writes text into its screen as if the shell printed it (`\n` a new line, `\e`
        // an escape, `\a` the bell, `\\` a backslash), and `terminal link <n>` opens the n-th
        // link on it (from 1, top to bottom) as ⌘-clicking it does. `terminal stop` is what's
        // left when reading its output failed.
        let (sub, rest) = arg.split_once(' ').unwrap_or((arg, ""));
        let main = ws
            .read(cx)
            .main_window
            .ok_or_else(|| anyhow::anyhow!("no main window"))?;
        let in_editor = ws.read(cx).ide();
        main.update(cx, |root, window, cx| -> anyhow::Result<()> {
            let view = root
                .downcast::<gpui_kit::component::Root>()
                .ok()
                .map(|r| r.read(cx).view().clone());
            let Some(trek) = view.and_then(|v| v.downcast::<crate::root::TrekWindow>().ok()) else {
                anyhow::bail!("terminal: no Trek window");
            };
            let term = front_terminal(&trek, in_editor, window, cx).ok_or_else(|| {
                anyhow::anyhow!("terminal: none on screen (`tools terminal` shows the dock)")
            })?;
            match sub {
                "feed" => term.update(cx, |t, cx| t.print(unescape(rest).as_bytes(), cx)),
                "stop" => term.update(cx, |t, cx| t.stop(cx)),
                "link" => {
                    let n: usize = rest
                        .trim()
                        .parse()
                        .map_err(|_| anyhow::anyhow!("terminal link <n>: n counts from 1"))?;
                    term.update(cx, |t, cx| t.open_nth_link(n, window, cx))?;
                }
                _ => anyhow::bail!("terminal feed <text>|link <n>|stop"),
            }
            Ok(())
        })??;
        cx.refresh_windows();
        return Ok(());
    }
    if verb == "note" {
        // Notes without a pointer: `note text <markdown>` (the note on screen's whole text, `\n`
        // for a new line; one is started when there's none), `note image <path>…` / `note attach <path>…` (files
        // put in at the cursor, as dropping them does) and `note mode write|split|preview`.
        let (sub, rest) = arg.split_once(' ').unwrap_or((arg, ""));
        let main = ws
            .read(cx)
            .main_window
            .ok_or_else(|| anyhow::anyhow!("no main window"))?;
        main.update(cx, |root, window, cx| -> anyhow::Result<()> {
            let view = root
                .downcast::<gpui_kit::component::Root>()
                .ok()
                .map(|r| r.read(cx).view().clone());
            let Some(trek) = view.and_then(|v| v.downcast::<crate::root::TrekWindow>().ok()) else {
                anyhow::bail!("note: no Trek window");
            };
            let notes = trek.read(cx).notes.clone();
            match sub {
                "text" => notes.update(cx, |n, cx| {
                    n.set_text(rest.replace("\\n", "\n"), window, cx)
                }),
                "image" | "attach" => {
                    anyhow::ensure!(!rest.is_empty(), "note image|attach <path>…");
                    let paths: Vec<PathBuf> = rest.split_whitespace().map(PathBuf::from).collect();
                    notes.update(cx, |n, cx| n.add_files(paths, window, cx));
                }
                "mode" => {
                    let mode = match rest {
                        "write" => crate::notes::Mode::Write,
                        "split" => crate::notes::Mode::Split,
                        "preview" => crate::notes::Mode::Preview,
                        _ => anyhow::bail!("note mode write|split|preview"),
                    };
                    notes.update(cx, |n, cx| n.set_mode(mode, cx));
                }
                _ => anyhow::bail!("note text <markdown>|image <path>…|mode write|split|preview"),
            }
            Ok(())
        })??;
        cx.refresh_windows();
        return Ok(());
    }
    if verb == "predict" {
        // The composer's prediction. This app looks for no model until asked: `predict stand-in
        // [ending]` finishes the word being typed with `ending` ("ing" unless given) and goes on
        // " and show me the result", as a model does (only the word's end is kept), `predict
        // device` asks Apple's on-device model as an installed Trek does, `predict off` neither. `predict server
        // <provider> <url> <model>…` stages a model server (`ollama`, `lmstudio`) answering at
        // `url` with those models, the scripted model answering in its place, so Settings can
        // be seen naming a server that isn't this computer. `predict shows <text>` and
        // `predict wrote <text>` check the grey text and the prompt's own.
        let (sub, rest) = arg.split_once(' ').unwrap_or((arg, ""));
        let rest = rest.trim();
        let scripted = |ending: String| {
            trek_predict::Scripted::new(move |asked| {
                let typed = asked
                    .prompt
                    .rsplit_once("Unfinished message: ")
                    .and_then(|(_, typed)| typed.strip_suffix("\nFinished message:"))?;
                Some(format!("{typed}{ending} and show me the result"))
            })
        };
        let example = "ing".to_string();
        match sub {
            "stand-in" => {
                let ending = if rest.is_empty() {
                    example
                } else {
                    rest.to_string()
                };
                let model = scripted(ending);
                ws.update(cx, |ws, cx| {
                    ws.predicting.stand_in = Some(std::sync::Arc::new(model));
                    cx.notify();
                });
            }
            "server" => {
                let mut words = rest.split_whitespace();
                let (Some(id), Some(url)) = (words.next(), words.next()) else {
                    anyhow::bail!("predict server <provider> <url> <model>…");
                };
                let models: Vec<String> = words.map(String::from).collect();
                let provider = trek_core::catalog::direct_provider(id)
                    .filter(|p| p.local)
                    .ok_or_else(|| anyhow::anyhow!("predict server: {id} is no model server"))?;
                anyhow::ensure!(!models.is_empty(), "predict server: name a model");
                let model = scripted(example);
                ws.update(cx, |ws, cx| {
                    let agent = trek_core::AgentId::Direct(id.to_string());
                    ws.agents.retain(|a| a.agent != agent);
                    ws.agents.push(trek_core::detect::DetectedAgent {
                        agent,
                        name: provider.name.to_string(),
                        path: None,
                        version: None,
                        availability: trek_core::detect::Availability::Ready,
                        models,
                        install_hint: None,
                    });
                    ws.predicting.stand_in = None;
                    ws.forget_on_device_model();
                    ws.predicting
                        .served_at
                        .insert(id.to_string(), url.to_string());
                    ws.predicting.server_stand_in = Some(std::sync::Arc::new(model));
                    cx.notify();
                });
            }
            "device" => ws.update(cx, |ws, cx| {
                ws.predicting.stand_in = None;
                ws.look_for_on_device_model(true, cx);
                cx.notify();
            }),
            "off" => ws.update(cx, |ws, cx| {
                ws.predicting.stand_in = None;
                ws.predicting.server_stand_in = None;
                ws.predicting.served_at.clear();
                ws.forget_on_device_model();
                cx.notify();
            }),
            "shows" | "wrote" => {
                let main = ws
                    .read(cx)
                    .main_window
                    .ok_or_else(|| anyhow::anyhow!("no main window"))?;
                main.update(cx, |root, _, cx| -> anyhow::Result<()> {
                    let view = root
                        .downcast::<gpui_kit::component::Root>()
                        .ok()
                        .map(|r| r.read(cx).view().clone());
                    let Some(trek) =
                        view.and_then(|v| v.downcast::<crate::root::TrekWindow>().ok())
                    else {
                        anyhow::bail!("predict: no Trek window");
                    };
                    let composer = trek.read(cx).composer.read(cx);
                    let is = if sub == "shows" {
                        composer.prediction(cx).unwrap_or_default()
                    } else {
                        composer.text(cx)
                    };
                    // A command's words carry no space before or after them, and neither does
                    // the end of a word.
                    anyhow::ensure!(is.trim() == rest, "predict {sub} {rest:?}: it's {is:?}");
                    Ok(())
                })??;
            }
            _ => anyhow::bail!(
                "predict stand-in [ending]|device|server <provider> <url> <model>…|off|shows <text>|wrote <text>"
            ),
        }
        cx.refresh_windows();
        return Ok(());
    }
    if verb == "dictate" || verb == "dictate-file" || verb == "dictate-demo" {
        // Voice input without a pointer: `dictate` runs the mic button's real path (permission
        // prompts included); `dictate-file <path>` skips the mic and transcribes the file;
        // `dictate-demo [text]` opens voice mode with neither (`text` as heard so far).
        // `dictate has <word>…` checks a take's words are in the composer, whatever their capitals
        // and stops, and empties it.
        let main = ws
            .read(cx)
            .main_window
            .ok_or_else(|| anyhow::anyhow!("no main window"))?;
        main.update(cx, |root, window, cx| -> anyhow::Result<()> {
            let view = root
                .downcast::<gpui_kit::component::Root>()
                .ok()
                .map(|r| r.read(cx).view().clone());
            let Some(trek) = view.and_then(|v| v.downcast::<crate::root::TrekWindow>().ok()) else {
                anyhow::bail!("{verb}: no Trek window");
            };
            let composer = trek.read(cx).composer.clone();
            if let Some(words) = arg.strip_prefix("has ").filter(|_| verb == "dictate") {
                let text = composer.read(cx).text(cx);
                let said = text.to_lowercase();
                let missing: Vec<&str> = words
                    .split_whitespace()
                    .filter(|w| !said.contains(&w.to_lowercase()))
                    .collect();
                anyhow::ensure!(
                    missing.is_empty(),
                    "dictate has: no {missing:?} in what was heard: {text:?}"
                );
                composer.update(cx, |c, cx| c.set_text("", window, cx));
            } else if verb == "dictate" {
                composer.update(cx, |c, cx| c.dictate(window, cx));
            } else if verb == "dictate-demo" {
                composer.update(cx, |c, cx| c.dictate_demo(arg, window, cx));
            } else {
                composer.update(cx, |c, cx| c.dictate_file(PathBuf::from(arg), window, cx));
            }
            Ok(())
        })??;
        return Ok(());
    }
    if verb == "editor" {
        // The editor without a pointer: `editor on|off` (Editor mode), `editor root <folder>`,
        // `editor view explorer|search|scm`, `editor panel terminal|problems|output|tasks|off`,
        // `editor chat new|send <prompt>|<n>`, `editor ai on|off`, and `editor [open] <abs-path> [line]`
        // (a tab in Editor mode, the center surface in the harness). The AI side bar:
        // `editor send <prompt>` (through its input, chips and mode included), `editor type <text>`
        // (typed, not sent), `editor select <first> <last>` (lines in the editor), `editor add`
        // (⌘⇧L), `editor mode agent|plan|ask`, `editor review`, `editor keep|undo all|<path>`.
        // The editor and the chat together: `editor inline [text]` (⌘K's card, typed into),
        // `editor inline-run <text>` (and run), `editor hunk keep|undo|next|prev`,
        // `editor diag <abs-path> <line> <message>` (a problem, as a language server would say),
        // `editor fix` (Fix with Agent on the first problem), `editor term-chat`, and
        // `editor rclick|hover <element id>` (a context menu, a hover, without a pointer; `name#3`
        // for a row's id). `editor snap <name>`: the preview's web view (see `editor_snap`).
        let (sub, rest) = arg.split_once(' ').unwrap_or((arg, ""));
        let main = ws
            .read(cx)
            .main_window
            .ok_or_else(|| anyhow::anyhow!("no main window"))?;
        main.update(cx, |root, window, cx| -> anyhow::Result<()> {
            let view = root.downcast::<gpui_kit::component::Root>().ok().map(|r| r.read(cx).view().clone());
            let Some(trek) = view.and_then(|v| v.downcast::<crate::root::TrekWindow>().ok()) else {
                anyhow::bail!("editor: no Trek window");
            };
            let ide = trek.read(cx).ide.clone();
            let ws = ws.clone();
            match (sub, rest) {
                ("on", _) => ws.update(cx, |ws, cx| ws.set_mode(crate::workspace::Mode::Editor, cx)),
                ("off", _) => ws.update(cx, |ws, cx| ws.set_mode(crate::workspace::Mode::Agents, cx)),
                ("root", path) => ws.update(cx, |ws, cx| ws.set_ide_root(PathBuf::from(path), cx)),
                ("view", v) => {
                    let v = match v {
                        "explorer" => crate::ide::SideView::Explorer,
                        "search" => crate::ide::SideView::Search,
                        "scm" => crate::ide::SideView::Scm,
                        other => anyhow::bail!("editor view: unknown view {other:?} (explorer|search|scm)"),
                    };
                    ide.update(cx, |ide, cx| ide.show_view(v, window, cx));
                }
                ("panel", "off") => ide.update(cx, |ide, cx| {
                    if ide.layout.panel_open {
                        ide.toggle_panel(window, cx);
                    }
                }),
                ("panel", p) => {
                    let tab = match p {
                        "terminal" => crate::ide::PanelTab::Terminal,
                        "problems" => crate::ide::PanelTab::Problems,
                        "output" => crate::ide::PanelTab::Output,
                        "tasks" => crate::ide::PanelTab::Tasks,
                        other => anyhow::bail!("editor panel: unknown tab {other:?} (terminal|problems|output|tasks|off)"),
                    };
                    ide.update(cx, |ide, cx| ide.show_panel(tab, window, cx));
                }
                ("ai", on) => ide.update(cx, |ide, cx| {
                    if ide.layout.ai_open != (on == "on") {
                        ide.toggle_ai(window, cx);
                    }
                }),
                ("send", text) => {
                    let input = ide.read(cx).ai.read(cx).input.clone();
                    input.update(cx, |i, cx| i.send_text(text, window, cx));
                }
                ("type", text) => {
                    let input = ide.read(cx).ai.read(cx).input.clone();
                    input.update(cx, |i, cx| i.insert_text(text, window, cx));
                }
                ("select", lines) => {
                    let (a, b) = lines.split_once(' ').ok_or_else(|| anyhow::anyhow!("editor select <first> <last>"))?;
                    let (a, b): (usize, usize) = (a.parse()?, b.parse()?);
                    let editor = ide.read(cx).active_editor().ok_or_else(|| anyhow::anyhow!("editor select: no file open"))?;
                    let state = editor.read(cx).text_state();
                    state.update(cx, |s, cx| {
                        use gpui_kit::base::input::{Point, RopeExt};
                        let text = s.text().clone();
                        let from = text.point_to_offset(Point::new(a.saturating_sub(1), 0));
                        let to = text.point_to_offset(Point::new(b, 0)).saturating_sub(1).max(from);
                        s.set_selected_range(from..to, cx);
                    });
                }
                ("add", _) => ide.update(cx, |ide, cx| ide.add_selection(false, window, cx)),
                (verb @ ("inline" | "inline-run"), text) => {
                    let editor = ide.read(cx).active_editor().ok_or_else(|| anyhow::anyhow!("editor inline: no file open"))?;
                    editor.update(cx, |e, cx| e.type_inline(text, verb == "inline-run", window, cx));
                }
                ("hunk", what) => {
                    let editor = ide.read(cx).active_editor().ok_or_else(|| anyhow::anyhow!("editor hunk: no file open"))?;
                    editor.update(cx, |e, cx| match what {
                        "keep" => e.act_on_hunk(true, cx),
                        "undo" => e.act_on_hunk(false, cx),
                        "prev" => e.step_hunk(-1, window, cx),
                        _ => e.step_hunk(1, window, cx),
                    });
                }
                ("diag", rest) => {
                    let mut it = rest.splitn(3, ' ');
                    let (Some(path), Some(line), Some(message)) = (it.next(), it.next(), it.next()) else { anyhow::bail!("editor diag <abs-path> <line> <message>") };
                    let line: u32 = line.parse::<u32>()?.saturating_sub(1);
                    let at = lsp_types::Position { line, character: 0 };
                    let d = lsp_types::Diagnostic { range: lsp_types::Range { start: at, end: at }, severity: Some(lsp_types::DiagnosticSeverity::ERROR), message: message.to_string(), source: Some("rustc".into()), ..Default::default() };
                    let path = PathBuf::from(path);
                    ws.update(cx, |ws, cx| {
                        let mut all = ws.diagnostics.get(&path).cloned().unwrap_or_default();
                        all.push(d);
                        ws.set_diagnostics(path, all, cx);
                    });
                }
                ("fix", _) => {
                    let first = ws.read(cx).diagnostics.iter().next().map(|(p, d)| (p.clone(), d[0].clone()));
                    let (path, d) = first.ok_or_else(|| anyhow::anyhow!("editor fix: no problems"))?;
                    ide.update(cx, |ide, cx| ide.fix_problem(path, d, window, cx));
                }
                ("term-chat", _) => ide.update(cx, |ide, cx| ide.terminal_to_chat(window, cx)),
                (verb @ ("rclick" | "hover"), id) => pointer(window, verb, id, cx)?,
                ("mode", m) => {
                    let mode = match m {
                        "agent" => crate::workspace::ChatMode::Agent,
                        "plan" => crate::workspace::ChatMode::Plan,
                        "ask" => crate::workspace::ChatMode::Ask,
                        other => anyhow::bail!("editor mode: unknown mode {other:?} (agent|plan|ask)"),
                    };
                    ws.update(cx, |ws, cx| ws.set_chat_mode_in(&crate::workspace::Scope::Ide, mode, cx));
                }
                ("review", _) => ws.update(cx, |ws, cx| {
                    if let Some(id) = ws.ide_chat.active_thread().map(str::to_string) {
                        ws.open_review(&id, cx);
                    }
                }),
                (verb @ ("keep" | "undo"), which) => ws.update(cx, |ws, cx| {
                    let Some(id) = ws.ide_chat.active_thread().map(str::to_string) else { return };
                    let paths = (which != "all").then(|| vec![which.to_string()]);
                    if verb == "keep" { ws.keep_files(&id, paths, cx) } else { ws.undo_files(&id, paths, cx) }
                }),
                // `editor diff <rel> [staged]`: a file's changes in a diff tab, as Source Control
                // opens them; `editor split on|off`: the diff in front side by side.
                ("diff", rest) => {
                    let (rel, staged) = match rest.strip_suffix(" staged") {
                        Some(r) => (r, true),
                        None => (rest, false),
                    };
                    let root = ws.read(cx).ide_root.clone().ok_or_else(|| anyhow::anyhow!("editor diff: no folder"))?;
                    let top = crate::ide::git::top(&root).ok_or_else(|| anyhow::anyhow!("editor diff: not a repository"))?;
                    let source = crate::ide::diff_view::DiffSource::Git { top, rel: rel.to_string(), staged };
                    ide.update(cx, |ide, cx| _ = ide.open_diff_view(source, false, window, cx));
                }
                ("split", on) => {
                    let diff = ide.read(cx).tabs.get(ide.read(cx).active).and_then(|t| t.diff().cloned()).ok_or_else(|| anyhow::anyhow!("editor split: no diff in front"))?;
                    diff.update(cx, |d, cx| d.set_split(on == "on", cx));
                }
                // `editor new-file`: the Explorer's name input for a new file; `editor rename-chat`:
                // the chat tab's; `editor edit-last`: the chat's last message back to edit;
                // `editor undo-turn`: the last turn's Undo, asking.
                ("new-file", _) => {
                    let explorer = ide.read(cx).explorer.clone();
                    explorer.update(cx, |e, cx| {
                        if let Some(dir) = e.target_dir() {
                            e.begin_new(dir, false, window, cx);
                        }
                    });
                }
                ("rename-chat", _) => {
                    let active = ws.read(cx).ide_chat.active;
                    let ai = ide.read(cx).ai.clone();
                    ai.update(cx, |a, cx| a.begin_rename(active, window, cx));
                }
                ("edit-last", _) => ws.update(cx, |ws, cx| {
                    let Some(id) = ws.ide_chat.active_thread().map(str::to_string) else { return };
                    let Some(live) = ws.live.get(&id) else { return };
                    let last = live.items.iter().enumerate().rev().find_map(|(i, it)| match it {
                        trek_core::store::Item::User { text, aside: false, .. } => Some((live.items.id_at(i).map(str::to_string), text.clone())),
                        _ => None,
                    });
                    if let Some((Some(item), text)) = last {
                        cx.emit(crate::workspace::WorkspaceEvent::ComposeIn { scope: crate::workspace::Scope::Ide, thread: id, text, images: vec![], edit: Some(item) });
                    }
                }),
                ("undo-turn", _) => {
                    let transcript = ide.read(cx).ai.read(cx).transcript.clone();
                    transcript.update(cx, |t, cx| t.confirm_last_undo(cx));
                }
                // `editor has <text>`: the file in front shows `text`; `editor note <text>`: the
                // preview in front says it (a file being fetched, or why one can't be shown).
                ("has", text) => {
                    let editor = ide.read(cx).active_editor().ok_or_else(|| anyhow::anyhow!("editor has: no file in front"))?;
                    let shown = editor.read(cx).text_state().read(cx).text().to_string();
                    anyhow::ensure!(shown.contains(text), "editor has: {text:?} isn't in the file in front ({} bytes)", shown.len());
                }
                ("note", text) => {
                    let preview = ide.read(cx).active_preview().ok_or_else(|| anyhow::anyhow!("editor note: no preview in front"))?;
                    let note = preview.read(cx).note_text().unwrap_or_default();
                    anyhow::ensure!(note.contains(text), "editor note: the preview says {note:?}, not {text:?}");
                }
                // On a Mac, `editor crash-preview`: the process the preview's page runs in ends, as
                // in a crash; `editor preview-runs`: it has one (WebKit starts it again by itself).
                #[cfg(target_os = "macos")]
                (verb @ ("crash-preview" | "preview-runs"), _) => {
                    let web = ide
                        .read(cx)
                        .active_preview()
                        .and_then(|p| p.read(cx).web_view())
                        .ok_or_else(|| anyhow::anyhow!("editor {verb}: no web view in front (open a PDF, a video or a song)"))?;
                    let web = web.read(cx);
                    if verb == "crash-preview" {
                        crate::panels::browser::end_page_process(web.raw()).map_err(|e| anyhow::anyhow!("editor crash-preview: {e}"))?;
                    } else {
                        anyhow::ensure!(crate::panels::browser::page_process(web.raw()) > 0, "editor preview-runs: the preview's page has no process, so it's blank");
                        // Every view but the Browser's and a card's has wry's delegate as it is:
                        // with this method on its class, WebKit would leave their pages dead.
                        let touched = objc2::runtime::AnyClass::get(c"WryNavigationDelegate")
                            .is_some_and(|c| c.responds_to(objc2::sel!(webViewWebContentProcessDidTerminate:)));
                        anyhow::ensure!(!touched, "editor preview-runs: wry's own delegate class was changed");
                    }
                }
                ("chat", "new") => ws.update(cx, |ws, cx| ws.ide_new_chat(cx)),
                ("chat", r) if r.starts_with("send ") => ws.update(cx, |ws, cx| ws.send_in(&crate::workspace::Scope::Ide, r["send ".len()..].to_string(), vec![], cx)),
                ("chat", n) => {
                    let n: usize = n.parse().map_err(|_| anyhow::anyhow!("editor chat: new|send <prompt>|<tab number>"))?;
                    ws.update(cx, |ws, cx| ws.ide_select_chat(n, cx));
                }
                _ => {
                    // `editor [open] <abs-path> [line]`.
                    let target = if sub == "open" { rest } else { arg };
                    let (path, line) = match target.rsplit_once(' ') {
                        Some((p, n)) if n.parse::<u32>().is_ok() => (p, n.parse().ok()),
                        _ => (target, None),
                    };
                    let path = PathBuf::from(path);
                    trek.update(cx, |t, cx| t.open_editor(path, line, window, cx));
                }
            }
            Ok(())
        })??;
        cx.refresh_windows();
        return Ok(());
    }
    if matches!(
        verb,
        "click"
            | "rclick"
            | "hover"
            | "scroll"
            | "reveal"
            | "reveal-in"
            | "type"
            | "key"
            | "resize"
            | "elements"
            | "count"
            | "within"
            | "drag"
            | "dclick"
            | "sidebar"
    ) {
        let main = ws
            .read(cx)
            .main_window
            .ok_or_else(|| anyhow::anyhow!("no main window"))?;
        main.update(cx, |root, window, cx| -> anyhow::Result<()> {
            match verb {
                "click" | "rclick" | "hover" => pointer(window, verb, arg, cx),
                // `dclick <element id>`: a double-click on it, as `click` finds it.
                "dclick" => {
                    use gpui_kit::test::TestWindowExt as _;
                    pointer(window, "hover", arg, cx)?;
                    window.double_click(element_id(arg), cx);
                    Ok(())
                }
                "drag" => {
                    use gpui_kit::test::TestWindowExt as _;
                    let mut parts = arg.split_whitespace();
                    let id = parts.next().unwrap_or_default();
                    let x: f32 = parts
                        .next()
                        .and_then(|x| x.parse().ok())
                        .ok_or_else(|| anyhow::anyhow!("drag <element id> <x> [<y>]"))?;
                    let y: Option<f32> = parts.next().and_then(|y| y.parse().ok());
                    // Looked at as `click` does: one element, on screen.
                    pointer(window, "hover", id, cx)?;
                    let at = window
                        .try_find(element_id(id))
                        .map(|e| e.bounds().center())
                        .ok_or_else(|| anyhow::anyhow!("drag: nothing on screen is {id}"))?;
                    window.drag(at, point(px(x), y.map_or(at.y, px)), cx);
                    Ok(())
                }
                // `sidebar width <px>`, `sidebar folded <0|1>`: what the last frame drew.
                "sidebar" => {
                    use gpui_kit::test::TestWindowExt as _;
                    window.render_frame(cx);
                    let drawn = window
                        .try_find(element_id("sidebar"))
                        .filter(|e| e.visible())
                        .map(|e| e.bounds().size.width.as_f32());
                    let (what, want) = arg
                        .split_once(' ')
                        .ok_or_else(|| anyhow::anyhow!("sidebar width <px> | folded <0|1>"))?;
                    match what {
                        "width" => {
                            let want: f32 = want.trim().parse()?;
                            anyhow::ensure!(
                                drawn.is_some_and(|w| (w - want).abs() <= 1.5),
                                "sidebar width {want}: it is {drawn:?}"
                            );
                        }
                        "folded" => anyhow::ensure!(
                            drawn.is_none() == (want.trim() == "1"),
                            "sidebar folded {want}: it is drawn {drawn:?}"
                        ),
                        _ => anyhow::bail!("sidebar width <px> | folded <0|1>"),
                    }
                    Ok(())
                }
                "type" => {
                    anyhow::ensure!(!arg.is_empty(), "type needs text");
                    type_text(root, window, arg, cx)
                }
                "key" => {
                    use gpui_kit::test::TestWindowExt as _;
                    anyhow::ensure!(
                        !arg.is_empty(),
                        "key needs a keystroke (secondary-k, escape, shift-tab …)"
                    );
                    // Manifests write the Mac's keys (`cmd-k`); Trek's bindings read a Mac ⌘ as
                    // Ctrl on Windows, so the harness does too — `secondary` is gpui's spelling
                    // of exactly that, keeping one manifest right on both platforms.
                    let keys: Vec<String> = arg.split_whitespace().map(manifest_key).collect();
                    // All of them parse before any is pressed: a typo doesn't leave half a sequence done.
                    for k in &keys {
                        Keystroke::parse(k)
                            .map_err(|e| anyhow::anyhow!("key: bad keystroke {k:?}: {e}"))?;
                    }
                    for k in &keys {
                        window.press(k, cx);
                    }
                    Ok(())
                }
                "scroll" => {
                    use gpui_kit::test::TestWindowExt as _;
                    let (id, dy) = arg
                        .rsplit_once(' ')
                        .ok_or_else(|| anyhow::anyhow!("scroll <element id> <px>"))?;
                    let dy: f32 = dy.trim().parse()?;
                    pointer(window, "hover", id, cx)?;
                    // Positive is down the page, as a wheel turned towards you.
                    window.scroll(
                        element_id(id),
                        ScrollDelta::Pixels(point(px(0.), px(-dy))),
                        cx,
                    );
                    Ok(())
                }
                // `reveal <element id>`: Settings scrolled from its top, a wheel's turn at a time, until
                // the element is on screen (`count` counts only what is); `reveal-in <scrolling
                // element id> <element id>` scrolls another.
                "reveal" | "reveal-in" => {
                    use gpui_kit::test::TestWindowExt as _;
                    let (within, id) = if verb == "reveal-in" {
                        arg.split_once(' ').ok_or_else(|| {
                            anyhow::anyhow!("reveal-in <scrolling element id> <element id>")
                        })?
                    } else {
                        ("settings-content", arg)
                    };
                    let id = id.trim();
                    anyhow::ensure!(!id.is_empty(), "{verb} needs an element id");
                    // As `count` reads one: `name*` is any id that starts so.
                    let on_screen = |window: &mut Window, cx: &mut App| {
                        window.render_frame(cx);
                        gpui_kit::base::test_support::snapshots(window)
                            .into_iter()
                            .filter(|s| s.visible())
                            .any(|s| match (id.strip_suffix('*'), s.path().last()) {
                                (Some(prefix), Some(last)) => id_text(last).starts_with(prefix),
                                (None, last) => last == Some(&element_id(id)),
                                _ => false,
                            })
                    };
                    pointer(window, "hover", within, cx)?;
                    let wheel = |window: &mut Window, cx: &mut App, dy: f32| {
                        window.scroll(
                            element_id(within),
                            ScrollDelta::Pixels(point(px(0.), px(dy))),
                            cx,
                        )
                    };
                    // Where the first match and the scroller are drawn, once it's on screen.
                    let bounds = |window: &mut Window, cx: &mut App| {
                        window.render_frame(cx);
                        let snapshots: Vec<_> = gpui_kit::base::test_support::snapshots(window)
                            .into_iter()
                            .filter(|s| s.visible())
                            .collect();
                        let of = |want: &str| {
                            snapshots
                                .iter()
                                .find(|s| match (want.strip_suffix('*'), s.path().last()) {
                                    (Some(prefix), Some(last)) => id_text(last).starts_with(prefix),
                                    (None, last) => last == Some(&element_id(want)),
                                    _ => false,
                                })
                                .map(|s| s.bounds())
                        };
                        of(id).zip(of(within))
                    };
                    wheel(window, cx, 100_000.);
                    for _ in 0..40 {
                        if on_screen(window, cx) {
                            // It came in at the bottom edge, maybe a sliver whose middle (where a
                            // click lands) is still below: bring the rest of it up, keeping its top
                            // in view when it's taller than the scroller.
                            if let Some((it, port)) = bounds(window, cx) {
                                let below = it.bottom() - port.bottom();
                                let room = it.top() - port.top();
                                let up = (below + px(8.)).min(room);
                                if below > px(0.) && up > px(0.) {
                                    wheel(window, cx, -f32::from(up));
                                }
                            }
                            return Ok(());
                        }
                        wheel(window, cx, -250.);
                    }
                    anyhow::ensure!(
                        on_screen(window, cx),
                        "{verb}: {id} isn't on screen anywhere in {within}"
                    );
                    Ok(())
                }
                "count" => {
                    let (id, n) = arg
                        .rsplit_once(' ')
                        .ok_or_else(|| anyhow::anyhow!("count <element id>[*] <n>[+]"))?;
                    // `3+`: three or more.
                    let (n, more) = match n.trim().strip_suffix('+') {
                        Some(n) => (n, true),
                        None => (n.trim(), false),
                    };
                    let n: usize = n.parse()?;
                    let found = shown(window, cx, id);
                    anyhow::ensure!(
                        found == n || more && found > n,
                        "count {id}: {found} on screen, not {n}{}",
                        if more { " or more" } else { "" }
                    );
                    Ok(())
                }
                // `within <element id>[*] <element id>`: each element the first names (one at
                // least) lies inside the second, as drawn (half a pixel's leeway).
                "within" => {
                    use gpui_kit::test::TestWindowExt as _;
                    let (inner, outer) = arg
                        .trim()
                        .split_once(' ')
                        .ok_or_else(|| anyhow::anyhow!("within <element id>[*] <element id>"))?;
                    window.render_frame(cx);
                    let snapshots: Vec<_> = gpui_kit::base::test_support::snapshots(window)
                        .into_iter()
                        .filter(|s| s.visible())
                        .collect();
                    let outer_id = element_id(outer.trim());
                    let outer_bounds = snapshots
                        .iter()
                        .find(|s| s.path().last() == Some(&outer_id))
                        .map(|s| s.bounds())
                        .ok_or_else(|| anyhow::anyhow!("within: no {outer} on screen"))?;
                    let inside: Vec<_> = snapshots
                        .iter()
                        .filter(|s| match (inner.strip_suffix('*'), s.path().last()) {
                            (Some(prefix), Some(last)) => id_text(last).starts_with(prefix),
                            (None, last) => last == Some(&element_id(inner)),
                            _ => false,
                        })
                        .collect();
                    anyhow::ensure!(!inside.is_empty(), "within: no {inner} on screen");
                    let slack = px(0.5);
                    let out: Vec<String> = inside
                        .iter()
                        .filter(|s| {
                            let b = s.bounds();
                            b.left() < outer_bounds.left() - slack
                                || b.right() > outer_bounds.right() + slack
                                || b.top() < outer_bounds.top() - slack
                                || b.bottom() > outer_bounds.bottom() + slack
                        })
                        .map(|s| {
                            let id = s.path().last().map(id_text).unwrap_or_default();
                            format!("{id} at {:?}", s.bounds())
                        })
                        .collect();
                    anyhow::ensure!(
                        out.is_empty(),
                        "within: outside {outer} ({outer_bounds:?}): {}",
                        out.join(", ")
                    );
                    Ok(())
                }
                "resize" => {
                    let (w, h) = arg
                        .split_once(' ')
                        .ok_or_else(|| anyhow::anyhow!("resize <width> <height>"))?;
                    let (w, h): (f32, f32) = (w.trim().parse()?, h.trim().parse()?);
                    anyhow::ensure!(w >= 100. && h >= 100., "resize: {w}×{h} is too small");
                    window.resize(size(px(w), px(h)));
                    Ok(())
                }
                _ => elements(window, cx),
            }
        })??;
        cx.refresh_windows();
        return Ok(());
    }
    // Files in the composer, as a drop puts them there: images as thumbnails, the rest (videos,
    // PDFs, folders) as tiles. Paths are separated by `|` (they may have spaces).
    // `open-link <trek:// link>`: the link as the system hands it to Trek (a browser button, an
    // editor extension, a banner clicked), through `deep_link::open`.
    if verb == "open-link" {
        anyhow::ensure!(
            arg.starts_with("trek://"),
            "open-link takes a trek:// link, not {arg:?}"
        );
        crate::deep_link::open(arg, cx);
        cx.refresh_windows();
        return Ok(());
    }
    // `file <path> [contains <text>]` and `private <path>`, `path` in the data folder unless it's
    // absolute, and `*name` as its last part any file there whose name ends with `name`: it's
    // there (holding `text`); and the user alone can read it (`trek_private::is_private`), as
    // written by the app.
    if verb == "file" || verb == "private" {
        let (path, text) = match arg.split_once(" contains ") {
            Some((path, text)) => (path.trim(), Some(text)),
            None => (arg.trim(), None),
        };
        let given = PathBuf::from(path);
        let path = if given.is_absolute() {
            given
        } else {
            trek_core::paths::data_dir().join(given)
        };
        let ending = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_prefix('*'))
            .map(str::to_string);
        let path = match ending {
            Some(end) => {
                let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
                std::fs::read_dir(&dir)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| e.path())
                    .find(|p| {
                        p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.ends_with(&end))
                    })
                    .ok_or_else(|| {
                        anyhow::anyhow!("{verb}: nothing in {} ends with {end:?}", dir.display())
                    })?
            }
            None => path,
        };
        anyhow::ensure!(path.exists(), "{verb}: {} isn't there", path.display());
        if let Some(text) = text {
            let held = std::fs::read_to_string(&path)?;
            anyhow::ensure!(
                held.contains(text),
                "file: {} doesn't hold {text:?}",
                path.display()
            );
        }
        if verb == "private" {
            anyhow::ensure!(
                trek_private::is_private(&path)?,
                "private: others can read {}",
                path.display()
            );
        }
        return Ok(());
    }
    // `keep-working`: the main window's close button with an agent at work, answered Keep Working
    // (`root::keep_working`): every window goes, and Trek carries on until the work is done;
    // `show-main` brings the main window back, as the tray or the Dock does.
    if verb == "keep-working" {
        crate::root::keep_working(Duration::from_secs(120), cx);
        return Ok(());
    }
    if verb == "show-main" {
        crate::root::show_main(ws.clone(), cx);
        return Ok(());
    }
    // `freeze <seconds>`: the main thread held that long (at most a minute), as a freeze holds it,
    // for the freeze watch (`trek_logging::freeze`) to tell; `freeze told [n]`: it told n (1) or
    // more this run, and a stacks file is in the log folder (on Windows and Linux, with the main
    // thread's frames in Trek's executable).
    if verb == "freeze" {
        let arg = arg.trim();
        if let Some(n) = arg.strip_prefix("told") {
            let want: usize = n.trim().parse().unwrap_or(1);
            let told = crate::logging::freeze::told();
            anyhow::ensure!(told >= want, "freeze told: {told} freezes told, not {want}");
            if cfg!(any(target_os = "macos", windows, target_os = "linux")) {
                let file = crate::logging::freeze::newest_file(&crate::logging::log_dir());
                anyhow::ensure!(
                    file.is_some(),
                    "freeze told: no freeze-*.txt in the log folder"
                );
                if cfg!(any(windows, target_os = "linux")) {
                    // Written once its two seconds of samples are in.
                    let path = file.unwrap_or_default();
                    let mut text = String::new();
                    for _ in 0..40 {
                        text = std::fs::read_to_string(&path).unwrap_or_default();
                        if !text.is_empty() {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    let exe = std::env::current_exe()?;
                    let exe = exe.file_name().unwrap_or_default().to_string_lossy();
                    anyhow::ensure!(
                        text.contains(&format!("{exe}+0x")) && text.contains("Trek: "),
                        "freeze told: {} has no frames in Trek: {text:?}",
                        path.display()
                    );
                }
            }
            return Ok(());
        }
        let secs: f64 = arg
            .parse()
            .map_err(|_| anyhow::anyhow!("freeze <seconds>|told [n]: bad {arg:?}"))?;
        anyhow::ensure!(
            (0.0..=60.0).contains(&secs),
            "freeze: 0 to 60 seconds, not {secs}"
        );
        hold_the_main_thread_for_a_freeze_check(Duration::from_secs_f64(secs));
        return Ok(());
    }
    // `close-main`: the main window's close button by its own path (`root::close_main`), where
    // the app ends with that window (Windows): with Keep Trek in the tray and the tray icon on, the
    // windows close and Trek stays. Refused otherwise, as it would quit the run.
    if verb == "close-main" {
        let stays = {
            let settings = &ws.read(cx).settings;
            settings.general.stay_in_tray && settings.notifications.menu_bar_icon
        };
        anyhow::ensure!(
            stays,
            "close-main: only with Keep Trek in the tray and the tray icon on (else it would quit the run)"
        );
        let main = ws
            .read(cx)
            .main_window
            .ok_or_else(|| anyhow::anyhow!("no main window"))?;
        main.update(cx, |_, window, cx| crate::root::close_main(window, cx))?;
        return Ok(());
    }
    // `icloud status <unknown|unavailable|no-account|no-phone|ready>`: iCloud as this run sees it,
    // asked afresh (`crate::icloud`; a build with the iCloud entitlement, else `unavailable`).
    // `icloud send`: a test note saved straight to the user's iCloud, whether or not a phone
    // listens (the record, and the zone the first time); `icloud tidy`: settle the waiting notes.
    // `icloud whoami`: this Mac's iCloud user, the phone's "here" record and whether its
    // subscription can be seen, logged, to compare with the phone's own (its Through iCloud row,
    // held down).
    if verb == "icloud" {
        let (sub, want) = arg.trim().split_once(' ').unwrap_or((arg.trim(), ""));
        let (tx, rx) = std::sync::mpsc::channel();
        let job = match sub {
            "status" => trek_core::runtime().spawn(async move {
                let _ = tx.send(Ok(format!("{:?}", crate::icloud::refresh().await)));
            }),
            "send" => trek_core::runtime().spawn(async move {
                let host = crate::remote::host_info().id;
                let mut note =
                    crate::push::note_for("", "Finished: iCloud check", None, None, true, &host);
                note.title = "Trek is connected".into();
                note.kind = "test";
                let cloud = crate::icloud::CloudNote::of(&note, None, &host, true);
                let _ = tx.send(crate::icloud::send(cloud, 1).await.map(|()| "sent".into()));
            }),
            "tidy" => trek_core::runtime().spawn(async move {
                crate::icloud::tidy().await;
                let _ = tx.send(Ok("tidied".into()));
            }),
            "whoami" => trek_core::runtime().spawn(async move {
                let _ = tx.send(Ok(crate::icloud::whoami().await));
            }),
            other => anyhow::bail!("icloud: status, send, tidy or whoami, not {other:?}"),
        };
        let said = rx
            .recv_timeout(Duration::from_secs(60))
            .map_err(|_| anyhow::anyhow!("icloud {sub}: no answer in a minute"))?;
        drop(job);
        let said = said.map_err(|e| anyhow::anyhow!("icloud {sub}: {e}"))?;
        tracing::info!("icloud {sub}: {said}");
        if sub == "status" && !want.is_empty() {
            let have = said.to_lowercase();
            anyhow::ensure!(
                have == want.replace('-', ""),
                "icloud status: {said}, not {want}"
            );
        }
        return Ok(());
    }
    // `badge <n>[+]`: the count on the app's icon as last put up, the system having taken it
    // (`system::SHOWN_BADGE`): n, or n or more.
    if verb == "badge" {
        let (n, more) = match arg.trim().strip_suffix('+') {
            Some(n) => (n, true),
            None => (arg.trim(), false),
        };
        let n: usize = n.parse()?;
        let shown = crate::system::SHOWN_BADGE.load(Ordering::Relaxed);
        anyhow::ensure!(
            shown == n || more && shown > n,
            "badge: {shown} on the app's icon, not {n}{}",
            if more { " or more" } else { "" }
        );
        return Ok(());
    }
    // `tray off|on|idle|working|attention`: the icon in the system's tray (the menu bar on a
    // Mac): none; or one the system has on screen, showing any state or the one named.
    if verb == "tray" {
        let want = arg.trim();
        match (want, crate::tray::shown(cx)) {
            ("off", None) => {}
            ("off", Some((glyph, _, _))) => anyhow::bail!("tray: the icon is up ({glyph})"),
            (_, None) => anyhow::bail!("tray: no icon"),
            (want, Some((glyph, on_screen, status))) => {
                anyhow::ensure!(
                    on_screen,
                    "tray: the system has no icon on screen ({glyph}: {status})"
                );
                anyhow::ensure!(
                    want == "on" || want == glyph,
                    "tray: {glyph} ({status}), not {want}"
                );
            }
        }
        return Ok(());
    }
    // `native`: Trek runs as this processor's own code, not translated or emulated.
    if verb == "native" {
        return native_build();
    }
    // `self-contained`: Trek runs with nothing installed beside it: none of the Visual C++
    // redistributable's libraries is loaded in it on Windows, and on a Mac each library loaded
    // is the system's or Trek's own.
    if verb == "self-contained" {
        return self_contained();
    }
    // `banners mark` | `banners new <n>[+]`: the banners in Windows' notification center under
    // Trek's app id, as the system lists them (`ToastNotificationHistory`). `mark` notes those
    // there now (an installed Trek's share the id); `new` counts the others, and takes them away
    // again, so a check leaves none behind. A Mac's banners need the installed app.
    if verb == "banners" {
        anyhow::ensure!(
            cfg!(windows),
            "banners: Windows' alone (a Mac's banners need the installed app)"
        );
        #[cfg(windows)]
        {
            let now = banner_tags()?;
            let mut marked = BANNERS.lock().unwrap_or_else(|e| e.into_inner());
            match arg.trim().split_once(' ').unwrap_or((arg.trim(), "")) {
                ("mark", _) => *marked = now,
                ("new", n) => {
                    let (n, more) = match n.trim().strip_suffix('+') {
                        Some(n) => (n, true),
                        None => (n.trim(), false),
                    };
                    let n: usize = n.parse()?;
                    let new: Vec<String> =
                        now.into_iter().filter(|t| !marked.contains(t)).collect();
                    // Taken away by the Trek that posted them, as GPUI takes its own banners
                    // away: Windows won't take one with no group away by its tag.
                    let ids: Vec<String> =
                        ws.read(cx).threads.iter().map(|t| t.id.clone()).collect();
                    for id in &ids {
                        cx.dismiss_system_notification(&crate::root::attention_tag(id));
                    }
                    let left = banner_tags()?.iter().filter(|t| new.contains(t)).count();
                    anyhow::ensure!(
                        left == 0,
                        "banners: {left} of the check's still in the notification center"
                    );
                    anyhow::ensure!(
                        new.len() == n || more && new.len() > n,
                        "banners: {} new in the notification center, not {n}{}",
                        new.len(),
                        if more { " or more" } else { "" }
                    );
                }
                _ => anyhow::bail!("banners mark | new <n>[+]"),
            }
        }
        return Ok(());
    }
    // `motion on|system`: animations go whatever the system asks (as the render tests turn them
    // on; a CI runner's system has them off), or follow the system's own setting again.
    if verb == "motion" {
        let forced = match arg.trim() {
            "on" => true,
            "system" => false,
            other => anyhow::bail!("motion {other}? (on|system)"),
        };
        crate::system::MOTION_FORCED.store(forced, Ordering::Relaxed);
        crate::system::apply_reduce_motion(ws, cx);
        return Ok(());
    }
    // `media-demo install ffmpeg|yt-dlp` has Trek download its own copy for real, as Settings ›
    // Tools › Video's Install button does (into the run's data folder), showing its progress;
    // `media-demo failed ffmpeg|yt-dlp` shows the row of a download that couldn't be made.
    if verb == "media-demo" {
        use crate::workspace::MediaSetup;
        use trek_core::media_tools::Tool;
        let (sub, name) = arg.split_once(' ').unwrap_or((arg, ""));
        let tool = match name.trim() {
            "ffmpeg" => Tool::Ffmpeg,
            "yt-dlp" => Tool::YtDlp,
            _ => anyhow::bail!("media-demo install|failed ffmpeg|yt-dlp"),
        };
        ws.update(cx, |ws, cx| match sub {
            "install" => {
                ws.install_media_tool_in(tool, Some(trek_core::media_tools::dir()), cx);
                Ok(())
            }
            "failed" => {
                ws.media_setup = Some(MediaSetup::Failed {
                    tool,
                    error: "Couldn't reach the download. Check your internet connection or proxy, then try again.".into(),
                });
                cx.notify();
                Ok(())
            }
            _ => anyhow::bail!("media-demo install|failed ffmpeg|yt-dlp"),
        })?;
        return Ok(());
    }
    // `sign-in-demo start|done`: Droid (a login that's its own TUI, and never ends) installed and
    // signed out, its sign-in opened in the terminal dock as Settings' Sign in opens it (the capture
    // run starts no program); then, as the probe Trek's recheck starts would find it, signed in. The
    // recheck loop is Trek's own: within seconds a toast, the dock's strip and Settings' row say so.
    // (`sign-in-demo claude-code|codex`, a thread whose turn failed on a lost login, is below.)
    if verb == "sign-in-demo" && matches!(arg, "start" | "done") {
        use trek_core::AgentId;
        use trek_core::detect::{Availability, DetectedAgent};
        let signed_out = arg == "start";
        ws.update(cx, |ws, cx| {
            if signed_out {
                ws.agents.retain(|a| a.agent != AgentId::Droid);
                ws.agents.push(DetectedAgent {
                    name: AgentId::Droid.display_name(),
                    agent: AgentId::Droid,
                    path: None,
                    version: None,
                    availability: Availability::Ready,
                    models: vec![],
                    install_hint: None,
                });
                ws.login_recheck = Duration::from_secs(1);
            }
            ws.acp_info.insert(
                AgentId::Droid.key(),
                Ok(trek_agents::AcpInfo {
                    needs_auth: signed_out,
                    ..Default::default()
                }),
            );
            if signed_out {
                let line = trek_core::catalog::agent_setup("droid")
                    .map(|s| s.login.to_string())
                    .unwrap_or_default();
                cx.emit(crate::workspace::WorkspaceEvent::RunInTerminal {
                    command: line,
                    cwd: None,
                });
            }
            cx.notify();
        });
        return Ok(());
    }
    // `signed-out`: the capture run is signed out of the user's GitHub account: `gh`, started as
    // Trek starts it, has no login (`isolate_accounts`). Passes where there's no `gh` at all.
    if verb == "signed-out" {
        let Some(gh) = trek_core::detect::which("gh") else {
            return Ok(());
        };
        let status = trek_core::procs::command(gh)
            .args(["auth", "status"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()?;
        anyhow::ensure!(
            !status.success(),
            "signed-out: gh is signed in to an account from inside the capture run"
        );
        return Ok(());
    }
    // `housekeeping hold|on`: the workspace's once-a-minute round (`hold_housekeeping`) held off,
    // for at most 30 s, or let run again (a round due meanwhile runs then). A check counting
    // renders holds it from its first step: a round redraws views on its own clock, and work it
    // starts (usage read off the UI thread) lands after it.
    if verb == "housekeeping" {
        match arg.trim() {
            "hold" => crate::workspace::hold_housekeeping(Some(Duration::from_secs(30))),
            "on" => crate::workspace::hold_housekeeping(None),
            other => anyhow::bail!("housekeeping hold|on, not {other:?}"),
        }
        return Ok(());
    }
    // `renders mark` | `renders <view> <bound>…`: how often each view drew since `mark`, counted
    // as the render tests count them (`test_support::rendered`): at least n (`n+`), at most n
    // (`n-`), or no more often than another view (`<=<view>`). `live` counts the frames no view
    // drew for: what moves by itself, painted over the rest again (`Window::paint_live`).
    if verb == "renders" {
        let arg = arg.trim();
        let mut counts = crate::test_support::take_renders();
        let mut live = 0;
        for window in cx.windows() {
            let _ = window.update(cx, |_, window, _| live += window.live_frames());
        }
        let before = LIVE_FRAMES.swap(live, Ordering::Relaxed);
        if arg == "mark" {
            return Ok(());
        }
        counts.insert("live", live.saturating_sub(before) as usize);
        let words: Vec<&str> = arg.split_whitespace().collect();
        anyhow::ensure!(
            !words.is_empty() && words.len() % 2 == 0,
            "renders mark | <view> <n>+|<n>-|<=<view>…"
        );
        let mut wrong = Vec::new();
        for pair in words.chunks(2) {
            let (view, bound) = (pair[0], pair[1]);
            let drew = counts.get(view).copied().unwrap_or(0);
            let ok = if let Some(other) = bound.strip_prefix("<=") {
                drew <= counts.get(other).copied().unwrap_or(0)
            } else {
                match (bound.strip_suffix('+'), bound.strip_suffix('-')) {
                    (Some(n), _) => drew >= n.parse::<usize>()?,
                    (_, Some(n)) => drew <= n.parse::<usize>()?,
                    _ => anyhow::bail!("renders: {bound}? (n+, n- or <=view)"),
                }
            };
            if !ok {
                wrong.push(format!("{view} drew {drew} times, not {bound}"));
            }
        }
        anyhow::ensure!(
            wrong.is_empty(),
            "renders: {} (all: {counts:?})",
            wrong.join("; ")
        );
        return Ok(());
    }
    // `banner-permission off|restore` (Windows): Trek's switch in Windows' notification settings,
    // where Settings › System › Notifications keeps it, as the user flips it: off, then back to
    // exactly what was there (the installed Trek shares the app id).
    if verb == "banner-permission" {
        anyhow::ensure!(cfg!(windows), "banner-permission: Windows' alone");
        #[cfg(windows)]
        {
            let key = format!(
                r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\{}",
                crate::winsys::APP_ID
            );
            let mut saved = BANNER_SWITCH.lock().unwrap_or_else(|e| e.into_inner());
            match arg.trim() {
                "off" => {
                    if saved.is_none() {
                        *saved = Some(read_dword(&key, "Enabled"));
                    }
                    write_dword(&key, "Enabled", Some(0))?;
                }
                "restore" => {
                    let before = saved.take().ok_or_else(|| {
                        anyhow::anyhow!("banner-permission restore: it wasn't turned off")
                    })?;
                    write_dword(&key, "Enabled", before)?;
                }
                _ => anyhow::bail!("banner-permission off|restore"),
            }
        }
        return Ok(());
    }
    // `file-app <ext> on|off` (Windows): a program of the check's own as Windows' default for
    // `.<ext>`, in the user's classes and gone again with `off`. Opening such a file copies it to
    // `opened.<ext>` in the data folder (a console with no window, `conhost --headless`), so
    // `file opened.<ext>` sees what Trek handed to the file's app.
    if verb == "file-app" {
        anyhow::ensure!(cfg!(windows), "file-app: Windows' alone");
        #[cfg(windows)]
        {
            let (ext, on) = arg
                .trim()
                .split_once(' ')
                .ok_or_else(|| anyhow::anyhow!("file-app <ext> on|off"))?;
            anyhow::ensure!(
                !ext.is_empty() && ext.chars().all(|c| c.is_ascii_alphanumeric()),
                "file-app: {ext:?} isn't an extension"
            );
            let class = format!("TrekLiveCheck.{ext}");
            match on.trim() {
                "on" => {
                    let copy = trek_core::paths::data_dir().join(format!("opened.{ext}"));
                    let _ = std::fs::remove_file(&copy);
                    let system =
                        std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
                    let command = format!(
                        r#""{system}\System32\conhost.exe" --headless "{system}\System32\cmd.exe" /d /s /c "copy /y "%1" "{}"""#,
                        copy.display()
                    );
                    write_string(&format!(r"Software\Classes\.{ext}"), &class)?;
                    write_string(
                        &format!(r"Software\Classes\{class}\shell\open\command"),
                        &command,
                    )?;
                }
                "off" => {
                    delete_tree(&format!(r"Software\Classes\.{ext}"));
                    delete_tree(&format!(r"Software\Classes\{class}"));
                }
                other => anyhow::bail!("file-app {ext} {other}? (on|off)"),
            }
            associations_changed();
        }
        return Ok(());
    }
    // `bonjour on|found|off`: the stand-in phone server announced on the local network as Trek
    // announces its own on Wi-Fi (`remote::bonjour::Advert`, through the system's own responder),
    // under a name of the check's own and never this computer's (the user's own Trek may be
    // announcing that), with this Trek's lasting id; found as a phone finds it (`shots/dns_sd.rs`:
    // resolved through the system's DNS-SD, its port the server's and its TXT record this Trek's
    // id and that name); and taken off the network again.
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    if verb == "bonjour" {
        static ADVERT: Mutex<Option<(crate::remote::bonjour::Advert, u16)>> = Mutex::new(None);
        const NAME: &str = "Trek live check";
        let mut advert = ADVERT.lock().unwrap_or_else(|e| e.into_inner());
        match arg.trim() {
            "on" => {
                let port = ws.update(cx, |ws, cx| -> anyhow::Result<u16> {
                    ws.start_loopback_remote(cx)?;
                    Ok(ws.settings.mobile.port)
                })?;
                let id = crate::remote::host_info().id;
                let made =
                    crate::remote::bonjour::Advert::new(NAME, &id, port).ok_or_else(|| {
                        anyhow::anyhow!("bonjour on: the system's responder took no record")
                    })?;
                *advert = Some((made, port));
            }
            "found" => {
                let port = advert.as_ref().map(|(_, port)| *port).ok_or_else(|| {
                    anyhow::anyhow!("bonjour found: nothing announced (`bonjour on`)")
                })?;
                let found = dns_sd::resolve(NAME, Duration::from_secs(10))?;
                let id = format!("id={}", crate::remote::host_info().id);
                anyhow::ensure!(
                    found.port == port,
                    "bonjour found: port {}, not the server's {port}",
                    found.port
                );
                anyhow::ensure!(
                    found.entries.contains(&id) && found.entries.contains(&format!("name={NAME}")),
                    "bonjour found: its record says {:?}, not this Trek's {id}",
                    found.entries
                );
            }
            "off" => *advert = None,
            other => anyhow::bail!("bonjour {other}? (on|found|off)"),
        }
        return Ok(());
    }
    // `phone-server reach`: the phone server (turned on in Settings, listening on the network as
    // it does for phones) reached at this computer's address on its network, as a phone on the
    // Wi-Fi dials it: a connection to its port there (what's said over it is the server's tests').
    // CI's machines alone (the ledger's `live_ci`): on someone's own, Windows Firewall would ask.
    if verb == "phone-server" {
        match arg.trim() {
            "network" => {
                ws.update(cx, |ws, cx| ws.network_remote(true, cx));
                return Ok(());
            }
            "off" => {
                ws.update(cx, |ws, cx| ws.network_remote(false, cx));
                return Ok(());
            }
            "reach" => {}
            other => anyhow::bail!("phone-server {other}? (network|reach|off)"),
        }
        // The server comes up in the background: the steps wait for it first.
        let w = ws.read(cx);
        let lan = w
            .remote
            .as_ref()
            .and_then(|r| r.addresses.lan)
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "phone-server reach: the phone server isn't on a network (on: {})",
                    w.remote.is_some()
                )
            })?;
        let port = w.settings.mobile.port;
        let at = std::net::SocketAddr::from((lan, port));
        std::net::TcpStream::connect_timeout(&at, Duration::from_secs(5))
            .map_err(|e| anyhow::anyhow!("phone-server reach: {at}: {e}"))?;
        return Ok(());
    }
    // `window front` (Windows): Trek's window in front of the others for real, with the keyboard,
    // as a click on it puts it (Windows lets a program come forward only right after input: a
    // press of Alt is that input). `share asked <n>[+]`: how often Windows asked Trek for a share's
    // data, which it does only when its share window opens. `share close`: Escape, as the user
    // presses it, to the share window in front. CI's machines alone (the ledger's `live_ci`).
    if verb == "window" || verb == "share" {
        anyhow::ensure!(cfg!(windows), "{verb}: Windows' alone");
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
                INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_ESCAPE,
                VK_MENU,
            };
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId,
                SetForegroundWindow,
            };
            let press = |key: u16| {
                let input = |flags| INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: key,
                            wScan: 0,
                            dwFlags: flags,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                };
                let both = [input(0), input(KEYEVENTF_KEYUP)];
                // SAFETY: two keyboard inputs, of the size given.
                unsafe { SendInput(2, both.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
            };
            match (verb, arg.trim()) {
                ("window", "front") => {
                    let main = ws
                        .read(cx)
                        .main_window
                        .ok_or_else(|| anyhow::anyhow!("window front: no main window"))?;
                    let hwnd = main
                        .update(cx, |_, window, _| crate::winsys::hwnd_of(window))?
                        .ok_or_else(|| anyhow::anyhow!("window front: no window handle"))?;
                    press(VK_MENU);
                    // SAFETY: this process's own top-level window, from its own (UI) thread; the
                    // front window's input is shared only while it's brought forward, as Windows
                    // lets a program come forward when it shares the input of the one in front.
                    let front = unsafe {
                        let ours = GetCurrentThreadId();
                        let theirs =
                            GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
                        let shared = theirs != 0
                            && theirs != ours
                            && AttachThreadInput(ours, theirs, 1) != 0;
                        SetForegroundWindow(hwnd as _);
                        BringWindowToTop(hwnd as _);
                        if shared {
                            AttachThreadInput(ours, theirs, 0);
                        }
                        GetForegroundWindow() as isize == hwnd
                    };
                    anyhow::ensure!(front, "window front: Windows kept another window in front");
                }
                ("share", "close") => press(VK_ESCAPE),
                ("share", n) if n.starts_with("asked ") => {
                    let n = n.trim_start_matches("asked ").trim();
                    let (n, more) = match n.strip_suffix('+') {
                        Some(n) => (n, true),
                        None => (n, false),
                    };
                    let n: usize = n.parse()?;
                    let asked = crate::share::SHARE_ASKED.load(Ordering::Relaxed);
                    anyhow::ensure!(
                        asked == n || more && asked > n,
                        "share asked: Windows asked {asked} times, not {n}{}",
                        if more { " or more" } else { "" }
                    );
                }
                (verb, other) => anyhow::bail!(
                    "{verb} {other}? (window front | share asked <n>[+] | share close)"
                ),
            }
        }
        return Ok(());
    }
    // `computer open <program>`, `computer elements <window> expect <text>`, `computer click
    // <target>`, `computer type <text> [into <target>]`, `computer press <target> [action]`,
    // `computer key <combo>`, `computer shot <name>`, `computer close`: computer use, live
    // (`shots/computer_use.rs`): another app opened for the check, driven and read through Trek's
    // own computer tools as an agent does (its outline must hold `text`; a target is a ref like
    // e12, `"a name"` or `field`), and closed. On CI's machines alone (the ledger's `live_ci`).
    if verb == "computer" {
        match arg.trim().split_once(' ').unwrap_or((arg.trim(), "")) {
            ("open", app) => computer_use::open(app.trim())?,
            ("close", "") => computer_use::close(),
            ("elements", rest) => {
                let (window, want) = rest
                    .split_once(" expect ")
                    .ok_or_else(|| anyhow::anyhow!("computer elements <window> expect <text>"))?;
                let outline = computer_use::elements(window.trim())?;
                anyhow::ensure!(
                    outline.contains(want.trim()),
                    "computer elements: {window}'s outline holds no {want:?}:\n{outline}"
                );
            }
            ("click", target) => computer_use::click(target.trim())?,
            ("type", rest) => computer_use::type_text(rest.trim())?,
            ("press", rest) => computer_use::press(rest.trim())?,
            ("key", combo) => computer_use::key(combo.trim())?,
            ("shot", name) => computer_use::shot(name.trim())?,
            (other, _) => {
                anyhow::bail!("computer {other}? (open|elements|click|type|press|key|shot|close)")
            }
        }
        return Ok(());
    }
    // `cloud-file <abs-path> <text…>` (Windows): a file that lives only in the cloud, as OneDrive's
    // online-only files do: a placeholder whose data, `text`, comes from a sync provider of the
    // check's own (`shots/cloud_files.rs`), its folder the provider's sync root. Windows asks the
    // provider for the data when something reads the file, and it answers after a moment.
    // `cloud-file fetched <n>[+]`: how often it was asked; `cloud-file away`: it stops answering,
    // as OneDrive not running does; `cloud-file off`: the folder an ordinary one again.
    if verb == "cloud-file" {
        anyhow::ensure!(cfg!(windows), "cloud-file: Windows' alone");
        #[cfg(windows)]
        {
            match arg.trim().split_once(' ').unwrap_or((arg.trim(), "")) {
                ("away", "") => cloud_files::away()?,
                ("off", "") => cloud_files::off()?,
                ("fetched", n) => {
                    let (n, more) = match n.trim().strip_suffix('+') {
                        Some(n) => (n, true),
                        None => (n.trim(), false),
                    };
                    let n: usize = n.parse()?;
                    let fetched = cloud_files::fetched();
                    anyhow::ensure!(
                        fetched == n || more && fetched > n,
                        "cloud-file fetched: asked {fetched} times, not {n}{}",
                        if more { " or more" } else { "" }
                    );
                }
                (path, text) => cloud_files::file(Path::new(path), text.trim())?,
            }
        }
        return Ok(());
    }
    // `programs-stop`: end the programs `programs` found that still run (a preview window a check
    // opened, say).
    if verb == "programs-stop" {
        let found = PROGRAMS.lock().unwrap_or_else(|e| e.into_inner()).clone();
        for (pid, program) in &found {
            if running_program(*pid).is_some_and(|now| now == *program) {
                end_process(*pid);
            }
        }
        return Ok(());
    }
    // `programs <name> <n>[+]`: running processes of program `name` (`ping`, `sleep`; `.exe` and
    // case aside) anywhere under Trek's own, as the system lists them; remembered for
    // `programs-ended`, which passes once every one of them has ended.
    if verb == "programs" {
        let (name, n) = arg
            .trim()
            .rsplit_once(' ')
            .ok_or_else(|| anyhow::anyhow!("programs <name> <n>[+]"))?;
        let (n, more) = match n.strip_suffix('+') {
            Some(n) => (n, true),
            None => (n, false),
        };
        let n: usize = n.parse()?;
        let found: Vec<(u32, String)> = trek_programs()
            .into_iter()
            .filter(|(_, program)| is_program(program, name.trim()))
            .collect();
        anyhow::ensure!(
            found.len() == n || more && found.len() > n,
            "programs: {} {name} under Trek, not {n}{}",
            found.len(),
            if more { " or more" } else { "" }
        );
        *PROGRAMS.lock().unwrap_or_else(|e| e.into_inner()) = found;
        return Ok(());
    }
    if verb == "programs-ended" {
        let found = std::mem::take(&mut *PROGRAMS.lock().unwrap_or_else(|e| e.into_inner()));
        anyhow::ensure!(
            !found.is_empty(),
            "programs-ended: no programs to watch (`programs` finds them)"
        );
        let left: Vec<String> = found
            .iter()
            .filter(|(pid, program)| running_program(*pid).is_some_and(|now| now == *program))
            .map(|(pid, program)| format!("{program} ({pid})"))
            .collect();
        anyhow::ensure!(
            left.is_empty(),
            "programs-ended: still running: {}",
            left.join(", ")
        );
        return Ok(());
    }
    // `console-windows mark` | `console-windows new <n>`: console windows on screen (the classic
    // console's, and Windows Terminal's, which Windows opens for a console program started without
    // `CREATE_NO_WINDOW`), and any window of a program under Trek: `mark` notes those there now,
    // `new` counts the others.
    if verb == "console-windows" {
        anyhow::ensure!(cfg!(windows), "console-windows: Windows' alone");
        #[cfg(windows)]
        {
            let under: Vec<u32> = trek_programs().into_iter().map(|(pid, _)| pid).collect();
            let now = console_windows(&under);
            let mut marked = CONSOLES.lock().unwrap_or_else(|e| e.into_inner());
            match arg.trim().split_once(' ').unwrap_or((arg.trim(), "")) {
                ("mark", _) => *marked = now.iter().map(|(hwnd, _)| *hwnd).collect(),
                ("new", n) => {
                    let n: usize = n.trim().parse()?;
                    let new: Vec<&String> = now
                        .iter()
                        .filter(|(hwnd, _)| !marked.contains(hwnd))
                        .map(|(_, what)| what)
                        .collect();
                    anyhow::ensure!(
                        new.len() == n,
                        "console-windows: {} new, not {n}: {new:?}",
                        new.len()
                    );
                }
                _ => anyhow::bail!("console-windows mark | new <n>"),
            }
        }
        return Ok(());
    }
    // `a11y-dump <file>`: the main window's accessibility tree as its last frame built it, as
    // JSON with where in the code each node was made (debug builds), into `file` in the shot
    // folder; it builds one from the next frame on, as a screen reader asking for it does. For
    // finding a control a screen reader can't name (the Screen readers page of the feature map).
    if verb == "a11y-dump" {
        let name = arg.trim();
        anyhow::ensure!(
            !name.is_empty() && !name.contains(['/', '\\']),
            "a11y-dump <file>"
        );
        let dir = std::env::var_os("TREK_SHOT_DIR")
            .map(std::path::PathBuf::from)
            .ok_or_else(|| anyhow::anyhow!("a11y-dump: no TREK_SHOT_DIR"))?;
        let window = *cx
            .windows()
            .first()
            .ok_or_else(|| anyhow::anyhow!("a11y-dump: no window"))?;
        let json = window.update(cx, |_, window, cx| {
            if !window.is_a11y_active() {
                window.activate_a11y();
            }
            window.refresh();
            let _ = cx;
            window.debug_a11y_tree_json()
        })?;
        std::fs::write(dir.join(name), json.unwrap_or_else(|| "null".into()))?;
        return Ok(());
    }
    // `count-all <element id>[*] <n>[+]`: `count` over every one of Trek's windows (a thread's own,
    // the background use picture), not the main window alone.
    if verb == "count-all" {
        let (id, n) = arg
            .rsplit_once(' ')
            .ok_or_else(|| anyhow::anyhow!("count-all <element id>[*] <n>[+]"))?;
        let (n, more) = match n.trim().strip_suffix('+') {
            Some(n) => (n, true),
            None => (n.trim(), false),
        };
        let n: usize = n.parse()?;
        let mut found = 0;
        for window in cx.windows() {
            found += window
                .update(cx, |_, window, cx| shown(window, cx, id))
                .unwrap_or(0);
        }
        anyhow::ensure!(
            found == n || more && found > n,
            "count-all {id}: {found} on screen, not {n}{}",
            if more { " or more" } else { "" }
        );
        return Ok(());
    }
    // `heic-demo`: a photo as an iPhone writes one (HEIC), made by the system's own codec in the
    // data folder (`attachments::heic_photo`), then attached as `attach` does, going in as a
    // picture agents can read.
    if verb == "heic-demo" {
        let photo = trek_core::paths::data_dir()
            .join("heic-demo")
            .join("IMG_0001.HEIC");
        crate::attachments::heic_photo(&photo)?;
        return run(ws, "attach", &photo.to_string_lossy(), cx);
    }
    // `photos open|shown <0|1>|close` (Mac): the system's Photos picker, as the + menu's Photos
    // Library opens it (`Composer::attach_photos`), a sheet on Trek's window; whether that sheet
    // is up, as AppKit has it; and closed as its Cancel does. No open panel in its stead, as the
    // menu has where there's no picker: one left up would hold the rest of the run.
    #[cfg(target_os = "macos")]
    if verb == "photos" {
        use crate::photos::picker::{self, Opened};
        match arg.trim() {
            "open" => {
                let main = ws
                    .read(cx)
                    .main_window
                    .ok_or_else(|| anyhow::anyhow!("no main window"))?;
                main.update(cx, |root, window, cx| -> anyhow::Result<()> {
                    let trek = root
                        .downcast::<gpui_kit::component::Root>()
                        .ok()
                        .and_then(|r| {
                            r.read(cx)
                                .view()
                                .clone()
                                .downcast::<crate::root::TrekWindow>()
                                .ok()
                        })
                        .ok_or_else(|| anyhow::anyhow!("photos: no Trek window"))?;
                    let composer = trek.read(cx).composer.clone();
                    match picker::open(window, crate::photos::dir()) {
                        Opened::Showing(picked) => {
                            composer.update(cx, |c, cx| c.take_photos(picked, window, cx))
                        }
                        Opened::AlreadyShowing => {}
                        Opened::Unavailable => anyhow::bail!("photos open: no Photos picker here"),
                    }
                    Ok(())
                })??;
            }
            "close" => picker::cancel(),
            other => {
                let want = match other.strip_prefix("shown").map(str::trim) {
                    Some("1") => true,
                    Some("0") => false,
                    _ => anyhow::bail!("photos open|shown <0|1>|close"),
                };
                let up = picker::showing();
                anyhow::ensure!(
                    up == want,
                    "photos shown: the picker's sheet {} up",
                    if up { "is" } else { "isn't" }
                );
            }
        }
        return Ok(());
    }
    if verb == "attach" && !arg.is_empty() {
        let main = ws
            .read(cx)
            .main_window
            .ok_or_else(|| anyhow::anyhow!("no main window"))?;
        let paths: Vec<PathBuf> = arg.split('|').map(|p| PathBuf::from(p.trim())).collect();
        main.update(cx, |root, window, cx| -> anyhow::Result<()> {
            let trek = root
                .downcast::<gpui_kit::component::Root>()
                .ok()
                .and_then(|r| {
                    r.read(cx)
                        .view()
                        .clone()
                        .downcast::<crate::root::TrekWindow>()
                        .ok()
                })
                .ok_or_else(|| anyhow::anyhow!("attach: no Trek window"))?;
            // The box on show: a board has one of its own.
            let composer = match ws.read(cx).route {
                Route::Designs => {
                    let designs = trek.read(cx).designs.clone();
                    designs.update(cx, |d, cx| d.composer(window, cx))
                }
                _ => trek.read(cx).composer.clone(),
            };
            composer.update(cx, |c, cx| c.add_paths(&paths, window, cx));
            Ok(())
        })??;
        cx.refresh_windows();
        return Ok(());
    }
    if verb == "agent-install" {
        // How an install from the ACP Registry looks under way or failed, without downloading:
        // `agent-install <id> <percent>|fail <message>|clear`.
        use trek_core::registry::Progress;
        let (id, what) = arg
            .split_once(' ')
            .ok_or_else(|| anyhow::anyhow!("agent-install <id> <percent>|fail <message>|clear"))?;
        let state = match what.split_once(' ').map_or((what, ""), |(a, b)| (a, b)) {
            ("clear", _) => None,
            ("fail", why) => Some(crate::workspace::AgentInstall::Failed(why.to_string())),
            (pct, _) => {
                let pct: u64 = pct
                    .parse()
                    .map_err(|_| anyhow::anyhow!("agent-install: bad percent {pct:?}"))?;
                Some(crate::workspace::AgentInstall::Running(Some(
                    Progress::Downloading {
                        done: pct * 1_000_000,
                        total: Some(100_000_000),
                    },
                )))
            }
        };
        ws.update(cx, |ws, cx| {
            match state {
                Some(s) => ws.added_agents.installs.insert(id.to_string(), s),
                None => ws.added_agents.installs.remove(id),
            };
            cx.notify();
        });
        cx.refresh_windows();
        return Ok(());
    }
    if verb == "rewind" {
        // The n-th turn from the end (1 = the latest), undone as its Undo button does: the files
        // too when there's a checkpoint for them (the confirmation's default), and the message
        // back in the composer. `rewind <n> keep` leaves the files alone.
        let (n, files) = arg.split_once(' ').unwrap_or((arg, ""));
        let n: usize = if n.is_empty() {
            1
        } else {
            n.parse()
                .map_err(|_| anyhow::anyhow!("rewind [n] [keep]: bad n {n:?}"))?
        };
        anyhow::ensure!(n >= 1, "rewind: n starts at 1 (the latest turn)");
        ws.update(cx, |ws, cx| -> anyhow::Result<()> {
            let id = ws
                .focused_thread()
                .map(str::to_string)
                .ok_or_else(|| anyhow::anyhow!("rewind: no thread on screen"))?;
            let live = ws
                .live
                .get(&id)
                .ok_or_else(|| anyhow::anyhow!("rewind: the thread isn't loaded"))?;
            let ends: Vec<usize> = live
                .items
                .iter()
                .enumerate()
                .filter(|(_, i)| matches!(i, trek_core::store::Item::TurnEnd { .. }))
                .map(|(ix, _)| ix)
                .collect();
            let ix = *ends.iter().rev().nth(n - 1).ok_or_else(|| {
                anyhow::anyhow!("rewind {n}: the thread has {} finished turns", ends.len())
            })?;
            let end = live
                .items
                .id_at(ix)
                .ok_or_else(|| anyhow::anyhow!("rewind {n}: the turn has no id"))?
                .to_string();
            let start = ws
                .turn_start_item(&id, &end)
                .ok_or_else(|| anyhow::anyhow!("rewind {n}: no message starts that turn"))?;
            let restore = files != "keep" && ws.restorable_checkpoint(&id, &start).is_some();
            let (text, images) = ws
                .undo_turn(&id, &end, restore, cx)
                .ok_or_else(|| anyhow::anyhow!("rewind {n}: refused (see the toast)"))?;
            cx.emit(crate::workspace::WorkspaceEvent::ComposeIn {
                scope: ws.focused_scope(),
                thread: id,
                text,
                images,
                edit: None,
            });
            Ok(())
        })?;
        cx.refresh_windows();
        return Ok(());
    }
    if matches!(verb, "approve" | "deny" | "answer") {
        ws.update(cx, |ws, cx| card(ws, verb, arg, cx))?;
        cx.refresh_windows();
        return Ok(());
    }
    // Plugins: `plugin install <folder | example:<name>>` (as `trek plugin install`, then read at
    // once), `plugin on|off <id>` (as Settings' switch: on allows what it asks for), `plugin
    // reread`, `plugin focus start|pause|stop|at <seconds>` (the focus timer, `at` as if it had
    // started that long ago), `plugin delete <id>` (as Delete confirms), and checks: `plugin running
    // <id>`, `plugin listed|stopped|gone <id>`, `plugin problems <n>`.
    if verb == "plugin" {
        let (what, rest) = arg.split_once(' ').unwrap_or((arg, ""));
        let rest = rest.trim();
        use trek_core::keychain;
        match what {
            "install" => {
                let dir = trek_core::plugins::dir();
                let mut out = Vec::new();
                // With the key read first, the folder is read again here and now, so that the step
                // after this one finds the plugin.
                let code = keychain::stays(keychain::Stays::Driver, || {
                    crate::plugins::read_key();
                    trek_core::plugins::cli::run(
                        &["install".into(), rest.to_string()],
                        &dir,
                        &mut out,
                    )
                });
                anyhow::ensure!(
                    code == 0,
                    "plugin install {rest}: {}",
                    String::from_utf8_lossy(&out)
                );
                crate::plugins::reread(&ws, cx);
            }
            // `plugin page <plugin> <page>` opens a page; `plugin page-view <0|1>` checks whether
            // a page's web view exists (it should only while a page is open).
            "page" => {
                let (plugin, page) = rest.split_once(' ').unwrap_or((rest, rest));
                anyhow::ensure!(
                    crate::plugins::page::page_of(plugin, page.trim(), cx).is_some(),
                    "plugin page {rest}: no such page of a running plugin"
                );
                crate::plugins::open_page(plugin, page.trim(), &ws, cx);
            }
            "page-view" => {
                let main = ws
                    .read(cx)
                    .main_window
                    .ok_or_else(|| anyhow::anyhow!("no main window"))?;
                let has = main.update(cx, |root, _, cx| {
                    root.downcast::<gpui_kit::component::Root>()
                        .ok()
                        .map(|r| r.read(cx).view().clone())
                        .and_then(|v| v.downcast::<crate::root::TrekWindow>().ok())
                        .is_some_and(|trek| trek.read(cx).page_host.read(cx).has_view())
                })?;
                anyhow::ensure!(
                    rest == if has { "1" } else { "0" },
                    "plugin page-view {rest}: a page's web view {}",
                    if has { "exists" } else { "doesn't exist" }
                );
            }
            // `plugin state <id> <key>=<value>` sets a key of a plugin's state, as its `set:`
            // actions do; `plugin state-is <id> <key>=<value>` checks one; `plugin command <id>
            // <command>` runs a command as the palette does.
            "state" | "state-is" => {
                let (id, pair) = rest.split_once(' ').unwrap_or((rest, ""));
                let (key, value) = pair
                    .split_once('=')
                    .ok_or_else(|| anyhow::anyhow!("plugin {what} <id> <key>=<value>"))?;
                if what == "state" {
                    crate::plugins::set_state(id, serde_json::json!({ key: value }), &ws, cx);
                } else {
                    let got = cx
                        .try_global::<crate::plugins::Plugins>()
                        .and_then(|p| p.states.get(id))
                        .and_then(|s| s.get(key))
                        .map(trek_core::plugins::ui::display)
                        .unwrap_or_default();
                    anyhow::ensure!(got == value, "plugin state-is {rest}: it's {got:?}");
                }
            }
            "command" => {
                let (id, command) = rest.split_once(' ').unwrap_or((rest, ""));
                let main = ws
                    .read(cx)
                    .main_window
                    .ok_or_else(|| anyhow::anyhow!("no main window"))?;
                let ws2 = ws.clone();
                let (id, command) = (id.to_string(), command.trim().to_string());
                main.update(cx, |_, window, cx| {
                    crate::plugins::run_command(&id, &command, &ws2, window, cx)
                })?;
            }
            "panel" => {
                let (plugin, panel) = rest.split_once(' ').unwrap_or((rest, rest));
                anyhow::ensure!(
                    crate::plugins::page::page_of(plugin, panel.trim(), cx).is_some(),
                    "plugin panel {rest}: no such panel of a running plugin"
                );
                crate::plugins::open_panel(plugin, panel.trim(), &ws, cx);
            }
            // As the user allowing what it asks, read out.
            "on" => match crate::plugins::Shown::now(rest, cx) {
                Some(shown) => crate::plugins::allow_shown(rest, &shown, &ws, cx),
                None => crate::plugins::set_on(rest, true, &ws, cx),
            },
            "off" => crate::plugins::set_on(rest, false, &ws, cx),
            "reread" => {
                keychain::stays(keychain::Stays::Driver, crate::plugins::read_key);
                crate::plugins::reread(&ws, cx);
            }
            "running" => anyhow::ensure!(
                crate::plugins::running(rest, cx),
                "plugin running {rest}: it isn't"
            ),
            // `plugin listed <id>` (in Settings › Plugins, on or off), `plugin stopped <id>` (listed
            // and off), `plugin gone <id>` (not there), `plugin delete <id>` (as Delete confirms).
            "listed" | "stopped" | "gone" => {
                let listed = cx
                    .try_global::<crate::plugins::Plugins>()
                    .is_some_and(|p| p.find(rest).is_some());
                match what {
                    "listed" => anyhow::ensure!(listed, "plugin listed {rest}: it isn't"),
                    "gone" => anyhow::ensure!(!listed, "plugin gone {rest}: it's listed"),
                    _ => anyhow::ensure!(
                        listed && !crate::plugins::running(rest, cx),
                        "plugin stopped {rest}: it's not listed, or it's running"
                    ),
                }
            }
            "delete" => crate::plugins::remove(rest, &ws, cx).map_err(|e| anyhow::anyhow!(e))?,
            "problems" => {
                let n = cx
                    .try_global::<crate::plugins::Plugins>()
                    .map_or(0, |p| p.problems.len());
                anyhow::ensure!(
                    rest.parse::<usize>().ok() == Some(n),
                    "plugin problems {rest}: there are {n}"
                );
            }
            "focus" => match rest.strip_prefix("at ") {
                Some(secs) => crate::plugins::focus::jump(
                    secs.trim()
                        .parse()
                        .map_err(|_| anyhow::anyhow!("plugin focus at <seconds>"))?,
                    &ws,
                    cx,
                ),
                None => crate::plugins::focus::control(rest, &ws, cx),
            },
            _ => anyhow::bail!("plugin: install, on, off, reread, running, problems or focus"),
        }
        cx.refresh_windows();
        return Ok(());
    }
    // A Trek theme, as the palette's "Use … theme" switches to it (`look <id>`), and the themes
    // folder read again now rather than on its next look (`look reread`).
    if verb == "look" {
        if arg == "reread" {
            crate::themes::reread(&ws, cx);
        } else if let Some(want) = arg.strip_prefix("is ") {
            // A check: that theme on screen and in the settings, its switch over.
            let shown = crate::themes::shown_id(cx);
            let set = ws.read(cx).settings.appearance.trek_theme.clone();
            anyhow::ensure!(
                shown == want.trim() && set == want.trim() && !crate::themes::switching(cx),
                "look is {want}: {shown} is on screen, the settings name {set}"
            );
        } else {
            anyhow::ensure!(
                crate::themes::find(arg, cx).is_some(),
                "look: no theme {arg:?} (one of {})",
                crate::themes::list(cx)
                    .iter()
                    .map(|t| t.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            crate::themes::switch_to(arg, &ws, cx);
        }
        cx.refresh_windows();
        return Ok(());
    }
    ws.update(cx, |ws, cx| -> anyhow::Result<()> {
        match (verb, arg) {
            ("ide", _) => ws.toggle_ide(cx),
            ("route", "draft") => ws.new_thread(cx),
            ("route", "no-project") => ws.navigate(Route::Draft { project: None }, cx),
            ("route", "basecamp") => ws.navigate(Route::Basecamp, cx),
            ("route", "notes") => ws.navigate(Route::Notes, cx),
            ("route", "designs") => ws.navigate(Route::Designs, cx),
            ("route", "study") => ws.navigate(Route::Study, cx),
            ("route", "bots") => ws.open_bots(cx),
            // `bots demo`: sample bots of every kind, none with a real credential; `bots pick
            // <n>`. Its Telegram bot lives on a Telegram in memory, answered by Quill, with one
            // person paired: `bots tg …` is that person (and others) on their phone.
            ("bots", "demo") => {
                ws.bots_demo(cx);
                *TELEGRAM.lock().unwrap() = ws.gateway_demo(cx);
                *GROK.lock().unwrap() = ws.grok_demo(cx);
            }
            // `bots muse-key <file>`: the key Muse would be given, written where a check's MCP
            // client reads it (only an isolated Trek gets here, and its keys open nothing else).
            ("bots", n) if n.starts_with("muse-key ") => {
                let key = ws.muse_key();
                let key = key.ok_or_else(|| anyhow::anyhow!("muse-key: Muse has none yet"))?;
                std::fs::write(n["muse-key ".len()..].trim(), key)?;
            }
            // `bots muse [url]`: Muse, its page a fixture's at `url` (none: muse.ai itself).
            ("bots", n) if n == "muse" || n.starts_with("muse ") => {
                ws.muse_demo(&n["muse".len()..], cx)?;
                ws.open_bots(cx);
            }
            // `bots accounts`: two sample Gmail sign-ins and a Google Calendar in Settings ›
            // Connections (none reachable), for a bot's Access by account and by kind.
            ("bots", "accounts") => {
                use trek_core::settings::McpServerConfig;
                for (name, url, who) in [
                    (
                        "gmail",
                        "https://gmailmcp.googleapis.com/mcp/v1",
                        "sam.work@example.com",
                    ),
                    (
                        "gmail-home",
                        "https://gmailmcp.googleapis.com/mcp/v1",
                        "sam@example.com",
                    ),
                    (
                        "google-calendar",
                        "https://calendarmcp.googleapis.com/mcp/v1",
                        "sam@example.com",
                    ),
                ] {
                    if ws.settings.tools.mcp_servers.iter().any(|s| s.name == name) {
                        continue;
                    }
                    let mut server = McpServerConfig::http(name, url, vec![]);
                    server.signed_in = true;
                    server.signed_in_as = who.into();
                    ws.settings.tools.mcp_servers.push(server);
                }
                ws.save_settings(cx);
            }
            // `connections …`: accounts in Settings › Connections, none of them real
            // (`Workspace::accounts_demo` has the verbs).
            ("connections", n) => ws.accounts_demo(n, cx)?,
            ("bots", n) if n.starts_with("tg ") => bots_telegram(ws, n["tg ".len()..].trim(), cx)?,
            ("bots", n) if n.starts_with("grok ") => bots_grok(ws, n["grok ".len()..].trim(), cx)?,
            // `bots staff`: open Staff. `bots staff demo`: the demo's bots as a staff, nothing
            // asked; `busy`: with requests made up; `clear`: none again. `ask <text>`: the owner asks (the mock lead
            // reads `mock:staff Name=task | Name=task`). `pause` / `resume`; `allow` / `decline`:
            // answer the task that waits to leave this Mac; `spent <name>=<dollars>`: that much
            // was used today by that bot; `dump <path>`: the state and the trail, as JSON.
            ("bots", "staff") => ws.open_staff(cx),
            ("bots", n) if n.starts_with("staff ") => {
                bots_staff(ws, n["staff ".len()..].trim(), cx)?
            }
            // `bots outside …`: another program writes in Trek's files, and Trek looks at them as it
            // does when it starts. `all`: a phone of its own, a bot of its own and more for the
            // first bot; `phone` / `bot` / `access`: one of those; `rule`: allow everything;
            // `record`: Trek's own record is deleted; `look`: nothing, only look again.
            ("bots", n) if n.starts_with("outside ") => {
                written_outside(ws, n["outside ".len()..].trim(), cx)?
            }
            // `bots day …`: the demo's Wren with the owner's day, none of it real
            // (`Workspace::day_demo` has the verbs).
            ("bots", n) if n.starts_with("day ") => ws.day_demo(n["day ".len()..].trim(), cx)?,
            // `bots desk …`: the demo's Juniper with its owner's CV, profile and job search, all
            // made up (`Workspace::desk_demo` has the verbs).
            ("bots", n) if n.starts_with("desk ") => ws.desk_demo(n["desk ".len()..].trim(), cx)?,
            // `bots events …`: the demo's Wren started by what happens, all made up
            // (`Workspace::events_demo` has the verbs).
            ("bots", n) if n.starts_with("events ") => {
                ws.events_demo(n["events ".len()..].trim(), cx)?
            }
            // `bots away …`: a made-up bot whose schedule can go to a paired computer
            // (`Workspace::schedules_demo` has the verbs).
            ("bots", n) if n.starts_with("away ") => {
                ws.schedules_demo(n["away ".len()..].trim(), cx)?
            }
            // `bots connect-telegram <file>`: connect a real Telegram bot whose token is the
            // file's contents, for a check against Telegram itself. The token is never on a
            // command line or in a log; the isolated app keeps it in memory only.
            ("bots", n) if n.starts_with("connect-telegram ") => {
                let path = n["connect-telegram ".len()..].trim();
                let secret = std::fs::read_to_string(path)?.trim().to_string();
                anyhow::ensure!(
                    !secret.is_empty(),
                    "bots connect-telegram: the file is empty"
                );
                ws.bots_ensure(cx);
                ws.bots_stand_in_clear(trek_core::bots::Platform::Telegram);
                let check = ws.bot_validate(
                    trek_core::bots::Platform::Telegram,
                    secret.clone(),
                    None,
                    cx,
                );
                cx.spawn(async move |this, cx| {
                    let account = check.await;
                    let _ = this.update(cx, |ws, cx| match account {
                        Ok(account) => {
                            for remote in account.bots {
                                if let Err(e) = ws.bot_add(
                                    trek_core::bots::Platform::Telegram,
                                    &secret,
                                    None,
                                    Some(remote),
                                    "",
                                    None,
                                    cx,
                                ) {
                                    tracing::warn!("bots connect-telegram: {e}");
                                }
                            }
                        }
                        Err(e) => tracing::warn!("bots connect-telegram: {e}"),
                    });
                })
                .detach();
            }
            // `bots conflict`: the bot on screen is read by something else (Telegram's 409).
            ("bots", "conflict") => {
                if let Some(id) = ws.bots.selected.clone() {
                    ws.bots.conflicts.insert(id, false);
                    cx.notify();
                }
            }
            // `bots group`: the demo's group chat.
            ("bots", "group") => {
                if let Some(id) = ws.bots.groups.first().map(|g| g.id.clone()) {
                    ws.select_group(&id, cx);
                }
            }
            ("bots", n) if n.starts_with("pick ") => {
                let n: usize = n["pick ".len()..]
                    .trim()
                    .parse()
                    .map_err(|_| anyhow::anyhow!("bots pick <n>"))?;
                let id = ws.bots.bots.get(n).map(|b| b.id.clone());
                ws.select_bot(id, cx);
            }
            ("route", "appearance") => ws.navigate(Route::Settings(SettingsPage::Appearance), cx),
            ("route", "onboarding") => ws.open_onboarding(None, cx),
            // Onboarding from a step (`onboarding agents`), or with what a set-up Mac would show
            // (`onboarding demo`: agents signed in on plans, a model server, some permissions on).
            ("onboarding", "demo") => onboarding_demo(ws, cx),
            // The new-thread screen with no agent ready (`no-agent`), with an agent as a computer
            // may have it (`signed-out`, `turned-off`), each step of a setup and its failures,
            // or as it is (`off`). The buttons rehearse in the isolated app and run nothing.
            ("setup-demo", mode) => {
                use crate::setup::{Connect, Stage};
                use trek_core::{AgentId, detect::Availability};
                ws.no_agent_demo = mode != "off";
                // The agents an earlier mode made up (they have no path), and Codex turned off.
                ws.agents.retain(|a| {
                    a.path.is_some()
                        || !matches!(
                            a.agent,
                            AgentId::ClaudeCode | AgentId::Codex | AgentId::OpenCode
                        )
                });
                let codex = AgentId::Codex.key();
                ws.settings.disabled_agents.retain(|k| *k != codex);
                let mut made_up = |agent: AgentId, availability| {
                    ws.agents.retain(|a| a.agent != agent);
                    ws.agents.push(trek_core::detect::DetectedAgent {
                        name: agent.display_name(),
                        agent,
                        path: None,
                        version: None,
                        availability,
                        models: vec![],
                        install_hint: None,
                    });
                };
                match mode {
                    "signed-out" => made_up(AgentId::ClaudeCode, Availability::NeedsLogin),
                    "signed-in" => made_up(AgentId::ClaudeCode, Availability::Ready),
                    "turned-off" => {
                        made_up(AgentId::Codex, Availability::Ready);
                        ws.settings.disabled_agents.push(codex);
                    }
                    _ => {}
                }
                // `others`: with the other ways to start shown.
                ws.connect_others = mode == "others";
                let claude = |stage, installed, line: &str| Connect {
                    agent: AgentId::ClaudeCode,
                    stage,
                    installed,
                    line: line.into(),
                    url: None,
                };
                let free = |stage, installed, line: &str| Connect {
                    agent: crate::setup::free_agent(),
                    ..claude(stage, installed, line)
                };
                let openrouter = |stage| Connect {
                    agent: crate::setup::openrouter_agent(),
                    url: Some("https://openrouter.ai/auth".into()),
                    ..claude(stage, true, "")
                };
                let free_models = |ids: &[&str]| {
                    let of = trek_agents::opencode_free::FreeModel::of;
                    ids.iter().map(|id| of(id)).collect::<Vec<_>>()
                };
                ws.connect = match mode {
                    "no-agent" | "signed-out" | "signed-in" | "turned-off" | "others" | "off" => {
                        None
                    }
                    "installing" => Some(claude(
                        Stage::Installing,
                        false,
                        "Downloading the installer…",
                    )),
                    "install-failed" => Some(claude(
                        Stage::Failed("The install stopped: it exited with code 1.".into()),
                        false,
                        "",
                    )),
                    // Installed: its sign-in waits to be pressed, waits on the browser, or failed.
                    "sign-in" => Some(claude(Stage::ToSignIn, true, "")),
                    "signing-in" => Some(Connect {
                        url: Some("https://claude.ai/oauth".into()),
                        ..claude(Stage::SigningIn, true, "")
                    }),
                    "failed" => Some(claude(
                        Stage::Failed(
                            "It ended, but Claude Code still says it isn't signed in.".into(),
                        ),
                        true,
                        "",
                    )),
                    // "Start free": installing OpenCode, asking it what's free, the choice when
                    // Trek has no pick, and nothing free there.
                    "free-installing" => Some(free(
                        Stage::Installing,
                        false,
                        "Downloading the installer…",
                    )),
                    "free" => Some(free(
                        Stage::Choosing,
                        true,
                        "Asking OpenCode which models are free…",
                    )),
                    "free-choose" => Some(free(
                        Stage::Choose(free_models(&[
                            "opencode/muse-ember-1.1-free",
                            "opencode/big-pickle",
                            // One Trek doesn't know, of a family it knows.
                            "opencode/deepseek-v5-free",
                        ])),
                        true,
                        "",
                    )),
                    "free-install-failed" => Some(free(
                        Stage::Failed("The install stopped: it exited with code 1.".into()),
                        false,
                        "",
                    )),
                    "free-failed" => Some(free(
                        Stage::Failed(
                            "OpenCode has no free model right now, and Trek won't start you on a paid one."
                                .into(),
                        ),
                        true,
                        "",
                    )),
                    // OpenRouter's sign-in waiting on the browser, and given up on.
                    "openrouter" => Some(openrouter(Stage::SigningIn)),
                    "openrouter-failed" => Some(openrouter(Stage::Failed(
                        "The sign-in page was closed before it finished.".into(),
                    ))),
                    other => anyhow::bail!(
                        "setup-demo {other}: no-agent|signed-out|signed-in|turned-off|others|\
                         installing|install-failed|sign-in|signing-in|failed|free|free-installing|\
                         free-choose|free-install-failed|free-failed|openrouter|\
                         openrouter-failed|off"
                    ),
                };
                if mode != "off" {
                    ws.new_thread(cx);
                }
                cx.notify();
            }
            // A thread on Claude Code (`sign-in-demo claude-code`, or `codex`) whose turn failed
            // because its login is gone, as the agent says it: its Sign in button. Nothing runs.
            // A thread whose turn failed on one of OpenCode's free models: another one to retry on,
            // and the other ways to start. The model is gone, or (`limit`) the free limit is reached.
            ("free-model-demo", mode) => {
                let why = match mode {
                    "limit" => crate::setup::FreeHelp::Limited,
                    "none" => crate::setup::FreeHelp::NoModel,
                    _ => crate::setup::FreeHelp::Stopped,
                };
                ws.free_model_demo(why, cx)?
            }
            ("sign-in-demo", key) => ws.sign_in_demo(&trek_core::AgentId::from_key(key), cx)?,
            // A feature's permissions asked for in context, as its first use asks
            // (`ask computer-use|dictation|banners|protected-folder`; `ask off` puts it away).
            // `ask off` also gives back what the permissions really are.
            ("ask", "off") => {
                if let Some(feature) = ws.permission_ask.clone() {
                    for p in feature.needs() {
                        crate::permissions::demo_clear(*p);
                    }
                }
                ws.dismiss_permission_ask(cx)
            }
            ("ask", key) => {
                let Some(feature) = crate::setup::Feature::from_key(key) else {
                    anyhow::bail!("ask: computer-use|dictation|banners|protected-folder|off");
                };
                // As a Mac that hasn't allowed them yet: this unbundled process can't ask for
                // some of them at all.
                for p in feature.needs() {
                    crate::permissions::demo_set(*p, crate::permissions::Status::NotYet);
                }
                ws.ask_for(feature, false, cx);
            }
            // A made-up project with a Claude Code setup of its own, on a Claude Code draft
            // (`project-setup demo`), then with one more hook (`change`). No agent runs.
            ("project-setup", what) => ws.project_setup_demo(what, cx)?,
            // The Agents step with Node.js missing for Pi's npm install, being installed by Trek,
            // or failed to install (`node-missing`, `node-installing`, `node-failed`).
            ("onboarding", node) if node.starts_with("node-") => {
                use crate::workspace::NodeSetup;
                let then = trek_core::catalog::install_hint("pi")
                    .map(|h| h.here().to_string())
                    .unwrap_or_default();
                ws.node_setup = Some(match node {
                    "node-missing" => NodeSetup::Missing { then },
                    "node-installing" => NodeSetup::Installing {
                        progress: Some(trek_core::node::Progress::Downloading {
                            version: "v24.22.1".into(),
                            done: 21_000_000,
                            total: Some(50_000_000),
                        }),
                        then: Some(then),
                    },
                    "node-failed" => NodeSetup::Failed {
                        error: "Couldn't reach nodejs.org".into(),
                        then: Some(then),
                    },
                    other => anyhow::bail!(
                        "onboarding {other}: node-missing|node-installing|node-failed"
                    ),
                });
                ws.open_onboarding(crate::onboarding::Step::from_key("agents"), cx)
            }
            ("onboarding", "") => ws.open_onboarding(None, cx),
            ("onboarding", key) => {
                let Some(step) = crate::onboarding::Step::from_key(key) else {
                    anyhow::bail!(
                        "onboarding: no step {key:?} ({})",
                        crate::onboarding::Step::ALL.map(|s| s.key()).join("|")
                    );
                };
                // The welcome is a first run's, which has all of setup ahead of it.
                if step == crate::onboarding::Step::Welcome {
                    ws.settings.onboarding.setup_over = false;
                }
                ws.open_onboarding(Some(step), cx)
            }
            ("route", "first") => {
                let Some(id) = ws
                    .threads
                    .iter()
                    .find(|t| t.side_of.is_none() && t.parent_id.is_none())
                    .map(|t| t.id.clone())
                else {
                    anyhow::bail!("route first: no threads");
                };
                ws.navigate(Route::Thread(id), cx)
            }
            ("route", other) if other.starts_with("settings:") => {
                let Some(place) = crate::settings_view::place_named(&other["settings:".len()..])
                else {
                    anyhow::bail!("route {other}: no such settings page");
                };
                ws.open_settings(place, cx)
            }
            ("route", other) if other.starts_with("title:") => {
                let q = other["title:".len()..].to_lowercase();
                let Some(id) = ws
                    .threads
                    .iter()
                    .find(|t| t.title.to_lowercase().contains(&q))
                    .map(|t| t.id.clone())
                else {
                    anyhow::bail!("route {other}: no thread title matches");
                };
                ws.navigate(Route::Thread(id), cx)
            }
            ("route", other) if other.starts_with("project:") => ws.navigate(
                Route::Draft {
                    project: Some(PathBuf::from(&other["project:".len()..])),
                },
                cx,
            ),
            ("route", other) if other.starts_with("thread:") => {
                ws.navigate(Route::Thread(other["thread:".len()..].to_string()), cx)
            }
            ("route", other) => anyhow::bail!("route: unknown route {other:?}"),
            // Files in the composer: handled above, with the window.
            ("attach", _) => anyhow::bail!("attach needs a path (several: a|b)"),
            ("send", "") => anyhow::bail!("send needs a prompt"),
            ("send", text) => ws.send(text.to_string(), vec![], cx),
            ("project", "") => anyhow::bail!("project needs a folder"),
            ("project", path) => {
                let path = std::path::PathBuf::from(path);
                ws.add_project(path.clone(), cx);
                ws.navigate(
                    Route::Draft {
                        project: Some(path),
                    },
                    cx,
                );
            }
            ("push", "on") => ws.set_push(true, cx),
            // Phone notes to a stand-in on this computer, whether or not the user is away.
            ("push-to", port) => {
                let Ok(port) = port.parse::<u16>() else {
                    anyhow::bail!("push-to needs a port, not {port:?}");
                };
                let m = &mut ws.settings.mobile;
                m.push_server = format!("http://127.0.0.1:{port}");
                m.push_topic = "trek-stand-in".into();
                m.push_when = trek_core::settings::PushWhen::Always;
                m.push_names = true;
                ws.set_push(true, cx);
            }
            ("push", "test") => ws.test_push(cx),
            ("push", "alert") => {
                let Some(id) = ws.threads.first().map(|t| t.id.clone()) else {
                    anyhow::bail!("push alert: no threads to alert on");
                };
                ws.settings.mobile.push_when = trek_core::settings::PushWhen::Always;
                ws.push_alert("Needs your approval: Run ./scripts/migrate.sh --apply", &id);
            }
            ("push", other) => anyhow::bail!("push: unknown argument {other:?} (on|test|alert)"),
            ("pair", _) => {
                ws.offer_pairing(cx);
                let Some(offer) = ws.remote.as_ref().and_then(|r| r.offer.clone()) else {
                    anyhow::bail!(
                        "pair: no pairing offer (isolated processes don't run the remote)"
                    );
                };
                if let Some(dir) = std::env::var_os("TREK_SHOT_DIR") {
                    let _ = std::fs::write(Path::new(&dir).join("pair.txt"), offer.url);
                }
            }
            ("settled", "") => ws.settled_open = !ws.settled_open,
            ("settled", "on") => ws.settled_open = true,
            ("settled", "off") => ws.settled_open = false,
            ("settled", other) => anyhow::bail!("settled: unknown argument {other:?} (on|off)"),
            ("diff", _) => {
                // The latest turn's changes on screen, in the Git tool.
                let end = ws.current_thread().map(|t| t.id.clone()).and_then(|id| {
                    let items = &ws.live.get(&id)?.items;
                    let ix = items
                        .iter()
                        .rposition(|i| matches!(i, trek_core::store::Item::TurnEnd { .. }))?;
                    Some((id, items.id_at(ix)?.to_string()))
                });
                let Some((thread, end)) = end else {
                    anyhow::bail!("diff: the current thread has no finished turn");
                };
                cx.emit(crate::workspace::WorkspaceEvent::ShowTurnDiff {
                    thread,
                    end,
                    path: None,
                });
            }
            ("new", _) => ws.new_thread(cx),
            ("glass", "on") => {
                ws.settings.appearance.glass = true;
                ws.save_settings(cx);
            }
            ("glass", "off") => {
                ws.settings.appearance.glass = false;
                ws.save_settings(cx);
            }
            ("glass", other) => anyhow::bail!("glass: unknown argument {other:?} (on|off)"),
            // `background <id|none> [new-thread|chat|sidebar] [dim]`: art as the gallery picks it
            // (`dawn`, `paintings/oxbow`, `ascii/braille`…), then where it shows and its Dim.
            ("background", args) => {
                let mut words = args.split_whitespace();
                let id = words.next().unwrap_or("none");
                let a = &mut ws.settings.appearance;
                if id == "none" {
                    a.background = None;
                } else {
                    let spec = format!("builtin:{id}");
                    let piece = crate::backgrounds::piece_for(&spec)
                        .ok_or_else(|| anyhow::anyhow!("background: no piece {id:?}"))?;
                    if let Some(place) = piece.collection.placement() {
                        a.background_placement = place;
                        a.background_dim = 0.0;
                    }
                    a.background = Some(piece.spec());
                }
                if let Some(place) = words.next() {
                    a.background_placement = match place {
                        "new-thread" => trek_core::settings::BackgroundPlacement::NewThread,
                        "chat" => trek_core::settings::BackgroundPlacement::Chat,
                        "sidebar" => trek_core::settings::BackgroundPlacement::Everywhere,
                        other => anyhow::bail!(
                            "background: unknown placement {other:?} (new-thread|chat|sidebar)"
                        ),
                    };
                }
                if let Some(dim) = words.next() {
                    a.background_dim = dim
                        .parse()
                        .map_err(|_| anyhow::anyhow!("background: bad dim {dim:?} (0–0.9)"))?;
                }
                ws.save_settings(cx);
            }
            ("tint", t) => {
                ws.settings.appearance.glass_tint = t
                    .parse()
                    .map_err(|_| anyhow::anyhow!("tint: bad value {t:?} (0.2–0.95)"))?;
                ws.save_settings(cx);
            }
            ("theme", t @ ("night" | "paper")) => {
                let choice = if t == "paper" {
                    trek_core::settings::ThemeChoice::Paper
                } else {
                    trek_core::settings::ThemeChoice::Night
                };
                ws.settings.appearance.theme = choice;
                ws.save_settings(cx);
                cx.defer(move |cx| crate::apply_theme(choice, None, cx));
            }
            ("theme", other) => anyhow::bail!("theme: unknown theme {other:?} (night|paper)"),
            // The scripted agent under other names, for a whole window with no "Mock" in it
            // (`trek_core::catalog::DemoDress`). Put it on before the threads are made.
            ("dress", "off") => trek_core::catalog::set_demo_dress(None),
            // The thread on screen, renamed as its owner would rename it (a thread still on its
            // first turn is otherwise titled with its whole prompt, script keywords and all).
            ("title", text) => {
                let Route::Thread(id) = ws.route.clone() else {
                    anyhow::bail!("title: no thread on screen");
                };
                anyhow::ensure!(!text.trim().is_empty(), "title: needs a title");
                ws.rename(&id, text.to_string(), cx);
            }
            // `wears <title> | <agent>`: a thread of the scripted agent's with another's logo, so a
            // job of several kinds of agents can be pictured. Nothing but the logo changes.
            ("wears", what) => {
                let (title, agent) = (what.split_once('|'))
                    .ok_or_else(|| anyhow::anyhow!("wears <title> | <agent>"))?;
                let agent = trek_core::AgentId::from_key(agent.trim());
                let thread = (ws.threads.iter_mut())
                    .find(|t| t.title == title.trim())
                    .ok_or_else(|| anyhow::anyhow!("wears: no thread {title:?}"))?;
                thread.agent = agent;
                cx.notify();
            }
            ("dress", names) => {
                let dress = trek_core::catalog::parse_demo_dress(names).ok_or_else(|| {
                    anyhow::anyhow!(
                        "dress: {names:?} isn't `Agent|Fast model|Deep model` (or `off`)"
                    )
                })?;
                trek_core::catalog::set_demo_dress(Some(dress));
            }
            ("pace", v) => {
                let pace: f32 = v.parse().map_err(|_| {
                    anyhow::anyhow!("pace: bad value {v:?} (0 = instant, 1 = demo speed)")
                })?;
                trek_agents::mock::set_pace(pace);
            }
            _ => anyhow::bail!("command not understood: {verb} {arg}"),
        }
        Ok(())
    })?;
    cx.refresh_windows();
    Ok(())
}

/// What onboarding shows on a Mac that's set up, for screenshots of the isolated app (which
/// looks for no agents and has no permissions of its own): two agents signed in on plans, one to
/// sign in to, Ollama with models, and some of the permissions on.
fn onboarding_demo(ws: &mut Workspace, cx: &mut Context<Workspace>) {
    use trek_core::AgentId;
    use trek_core::detect::{Availability, DetectedAgent};
    let found = |agent: AgentId, availability: Availability, version: &str, models: &[&str]| {
        DetectedAgent {
            name: agent.display_name(),
            agent,
            path: None,
            version: Some(version.into()),
            availability,
            models: models.iter().map(|m| m.to_string()).collect(),
            install_hint: None,
        }
    };
    ws.agents = vec![
        found(
            AgentId::ClaudeCode,
            Availability::Ready,
            "2.1.287 (Claude Code)",
            &[],
        ),
        found(AgentId::Codex, Availability::Ready, "codex-cli 0.98.0", &[]),
        found(AgentId::OpenCode, Availability::NeedsLogin, "1.4.2", &[]),
        found(
            AgentId::Direct("ollama".into()),
            Availability::Ready,
            "",
            &["qwen3-coder:30b", "gpt-oss:20b", "llama3.2"],
        ),
    ];
    let status = |account: &str, plan: &str| trek_agents::AgentStatus {
        account: Some(account.into()),
        plan: Some(plan.into()),
        logged_in: true,
        billing: Some(trek_agents::Billing::Plan(Some(plan.into()))),
        ..Default::default()
    };
    ws.agent_status.insert(
        AgentId::ClaudeCode.key(),
        status("ada@example.com", "Claude Max"),
    );
    ws.agent_status.insert(
        AgentId::Codex.key(),
        status("ada@example.com", "ChatGPT Plus"),
    );
    crate::permissions::demo();
    ws.open_onboarding(Some(crate::onboarding::Step::Agents), cx);
}

/// An element id as written in a command: `name#3` is a row, ("name", 3).
/// The terminal on screen: the one with the keys, else (in the editor) the editor's, else the
/// dock's, else the tools panel's.
fn front_terminal(
    trek: &Entity<crate::root::TrekWindow>,
    in_editor: bool,
    window: &Window,
    cx: &App,
) -> Option<Entity<crate::panels::terminal::TerminalPanel>> {
    let t = trek.read(cx);
    let (ide, dock, panel) = (
        t.ide.read(cx).shown_terminal(),
        t.terminal_dock.read(cx).shown(cx),
        t.right_panel.read(cx).shown_terminal(),
    );
    let shown: Vec<_> = if in_editor {
        [ide, dock, panel]
    } else {
        [dock, panel, ide]
    }
    .into_iter()
    .flatten()
    .collect();
    shown
        .iter()
        .find(|t| t.read(cx).focus_handle().contains_focused(window, cx))
        .or(shown.first())
        .cloned()
}

/// `terminal feed`'s text as bytes for the screen: `\n` a new line (CR LF, as a shell's output
/// has it), `\r`, `\t`, `\e` an escape, `\a` the bell, `\\` a backslash. One pair of quotes
/// around it all is the manifest's, not the text's.
fn unescape(text: &str) -> String {
    let text = text
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .unwrap_or(text);
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push_str("\r\n"),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('e') => out.push('\x1b'),
            Some('a') => out.push('\x07'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// How many elements `id` names are on screen in `window` as of a fresh frame (`name*`: any
/// whose id starts with `name`).
fn shown(window: &mut Window, cx: &mut App, id: &str) -> usize {
    use gpui_kit::test::TestWindowExt as _;
    window.render_frame(cx);
    gpui_kit::base::test_support::snapshots(window)
        .into_iter()
        .filter(|s| s.visible())
        .filter(|s| match (id.strip_suffix('*'), s.path().last()) {
            (Some(prefix), Some(last)) => id_text(last).starts_with(prefix),
            (None, last) => last == Some(&element_id(id)),
            _ => false,
        })
        .count()
}

fn element_id(id: &str) -> ElementId {
    match id
        .rsplit_once('#')
        .and_then(|(n, i)| Some((n, i.parse::<u64>().ok()?)))
    {
        Some((name, ix)) => ElementId::NamedInteger(name.to_string().into(), ix),
        None => ElementId::Name(id.to_string().into()),
    }
}

/// How `elements` writes an id, the way `click` reads it back.
fn id_text(id: &ElementId) -> String {
    match id {
        ElementId::Name(n) => n.to_string(),
        ElementId::NamedInteger(n, i) => format!("{n}#{i}"),
        other => format!("{other:?}"),
    }
}

/// `usage-demo`: plans and limits for the Usage card as Claude Code, Codex and Devin report them
/// (Devin's as kept from an earlier run), without asking any real agent.
/// The model menu with long lists, as real agents name them, for screenshots of the isolated app
/// (which has the mock alone): an OpenCode-style ACP agent ("Abliteration") whose names carry
/// their provider ("Google/Gemini 3.1 Pro Preview"), OpenRouter's ("Google: …", long ids, a
/// context size each), Ollama's, Claude Code's and Codex's.
fn google_agents_demo(ws: &Entity<Workspace>, registry_only: bool, cx: &mut App) {
    use trek_core::AgentId;
    use trek_core::catalog::ModelInfo;
    use trek_core::detect::{Availability, DetectedAgent};
    let models = |n: usize| -> Vec<ModelInfo> {
        (1..=n)
            .map(|i| ModelInfo {
                id: format!("model-{i}"),
                name: format!("Model {i}"),
                efforts: vec![],
                tier: 1,
                fast: None,
                context: None,
                caps: None,
                about: None,
                older: false,
            })
            .collect()
    };
    let mut agents = vec![
        ("antigravity-acp", "Google Antigravity", 3),
        ("gemini", "Gemini CLI", 2),
    ];
    if !registry_only {
        agents.insert(0, ("antigravity", "Antigravity CLI", 4));
    }
    ws.update(cx, |ws, cx| {
        ws.agents.retain(|a| {
            !matches!(&a.agent, AgentId::Acp(id) if id.contains("antigravity") || id == "gemini")
        });
        for (id, name, n) in agents {
            let agent = AgentId::Acp(id.into());
            ws.agents.push(DetectedAgent {
                agent: agent.clone(),
                name: name.into(),
                path: None,
                version: None,
                availability: Availability::Ready,
                models: vec![],
                install_hint: None,
            });
            ws.acp_info.insert(
                agent.key(),
                Ok(trek_agents::AcpInfo {
                    models: models(n),
                    ..Default::default()
                }),
            );
        }
        if !ws
            .settings
            .added_agents
            .iter()
            .any(|a| a.id == "antigravity-acp")
        {
            ws.settings
                .added_agents
                .push(trek_core::registry::AddedAgent {
                    id: "antigravity-acp".into(),
                    name: "Google Antigravity".into(),
                    command: "agy_acp_server".into(),
                    source: trek_core::registry::AgentSource::Registry,
                    version: Some("1.5.0".into()),
                    ..Default::default()
                });
        }
        cx.notify();
    });
}

/// What `models-demo` put its own in place of, for `models-demo off`.
struct BeforeModelsDemo {
    agents: Vec<trek_core::detect::DetectedAgent>,
    claude: Option<trek_agents::AgentStatus>,
    codex: Vec<trek_core::catalog::ModelInfo>,
    openrouter: Option<Vec<trek_core::catalog::ModelInfo>>,
    added: Vec<trek_core::registry::AddedAgent>,
}

impl gpui_kit::Global for BeforeModelsDemo {}

/// `models-demo off`: the agents and lists from before it, for what runs next in the same app.
fn models_demo_off(ws: &Entity<Workspace>, cx: &mut App) {
    use trek_core::AgentId;
    if !cx.has_global::<BeforeModelsDemo>() {
        return;
    }
    let before = cx.remove_global::<BeforeModelsDemo>();
    trek_core::catalog::set_added_agents(&before.added);
    ws.update(cx, |ws, cx| {
        ws.agents = before.agents;
        ws.codex_models = before.codex;
        ws.acp_info
            .remove(&AgentId::Acp("abliteration".into()).key());
        let claude = AgentId::ClaudeCode.key();
        match before.claude {
            Some(status) => ws.agent_status.insert(claude, status),
            None => ws.agent_status.remove(&claude),
        };
        match before.openrouter {
            Some(models) => ws.direct_models.insert("openrouter".into(), models),
            None => ws.direct_models.remove("openrouter"),
        };
        cx.notify();
    });
}

fn models_demo(ws: &Entity<Workspace>, cx: &mut App) {
    use trek_core::AgentId;
    use trek_core::catalog::ModelInfo;
    use trek_core::detect::{Availability, DetectedAgent};
    let model = |id: &str, name: &str, context: Option<u64>| ModelInfo {
        id: id.into(),
        name: name.into(),
        efforts: vec![],
        tier: 1,
        fast: None,
        context,
        caps: None,
        about: None,
        older: false,
    };
    let abliteration: Vec<ModelInfo> = [
        (
            "abliteration-ai/abliterated-model",
            "abliteration.ai/Abliterated Model",
        ),
        (
            "abliteration-ai/abliterated-model-large",
            "abliteration.ai/Abliterated Model Large",
        ),
        (
            "abliteration-ai/abliterated-model-large-flash",
            "abliteration.ai/Abliterated Model Large Flash",
        ),
        (
            "abliteration-ai/abliterated-model-large-v2",
            "abliteration.ai/Abliterated Model Large V2",
        ),
        (
            "google/deep-research-max-preview-04-2026",
            "Google/Deep Research Max Preview (Apr-21-2026)",
        ),
        (
            "google/deep-research-preview-04-2026",
            "Google/Deep Research Preview (Apr-21-2026)",
        ),
        (
            "google/gemini-2.5-flash-lite",
            "Google/Gemini 2.5 Flash-Lite",
        ),
        (
            "google/gemini-3-flash-preview",
            "Google/Gemini 3 Flash Preview",
        ),
        (
            "google/gemini-3.1-flash-live-preview",
            "Google/Gemini 3.1 Flash Live Preview",
        ),
        (
            "google/gemini-3.1-pro-preview",
            "Google/Gemini 3.1 Pro Preview",
        ),
        (
            "google/gemini-3.1-pro-preview-customtools",
            "Google/Gemini 3.1 Pro Preview Custom Tools",
        ),
        (
            "google/gemini-3.5-flash-lite",
            "Google/Gemini 3.5 Flash Lite",
        ),
        (
            "google/gemini-3.5-live-translate-preview",
            "Google/Gemini 3.5 Live Translate Preview",
        ),
        ("google/gemini-3.6-flash", "Google/Gemini 3.6 Flash"),
        ("google/gemma-4-26b-a4b-it", "Google/Gemma 4 26B A4B IT"),
        (
            "groq/canopylabs/orpheus-arabic-saudi",
            "Groq/Canopy Labs Orpheus Arabic Saudi",
        ),
        ("groq/openai/gpt-oss-120b", "Groq/GPT OSS 120B"),
        ("groq/whisper-large-v3-turbo", "Groq/Whisper Large V3 Turbo"),
        (
            "opencode-go/deepseek-v4.1-flash",
            "OpenCode Go/DeepSeek V4.1 Flash 1017",
        ),
        (
            "opencode-go/muse-spark-1.3-contributor",
            "OpenCode Go/Muse Spark 1.3 Contributor",
        ),
    ]
    .iter()
    .map(|(id, name)| model(id, name, None))
    .collect();
    let openrouter: Vec<ModelInfo> = [
        (
            "google/gemini-3-pro-image",
            "Google: Nano Banana Pro (Gemini 3 Pro Image)",
            65_536,
        ),
        (
            "google/gemini-3.1-pro-preview-customtools",
            "Google: Gemini 3.1 Pro Preview Custom Tools",
            1_048_576,
        ),
        (
            "google/gemini-3.1-pro-preview",
            "Google: Gemini 3.1 Pro Preview",
            1_048_576,
        ),
        (
            "google/gemini-3.1-pro-preview:batch",
            "Google: Gemini 3.1 Pro Preview (batch)",
            1_048_576,
        ),
        (
            "deepseek/deepseek-v4.1-flash-1017:batch",
            "DeepSeek: DeepSeek V4.1 Flash 1017 (batch)",
            163_840,
        ),
        (
            "deepseek/deepseek-v4-flash-vision-exp",
            "DeepSeek: DeepSeek V4 Flash Vision Exp",
            163_840,
        ),
        (
            "thinkingmachines/inkling-small:batch",
            "Thinking Machines: Inkling Small (batch)",
            131_072,
        ),
        (
            "anthropic/claude-opus-5.5",
            "Anthropic: Claude Opus 5.5",
            1_000_000,
        ),
        ("openai/gpt-5.6-sol", "OpenAI: GPT-5.6 Sol", 400_000),
    ]
    .iter()
    .map(|(id, name, ctx)| model(id, name, Some(*ctx)))
    .collect();
    // What Claude Code 2.1.358 and codex-cli 0.180.0 list, with their words for each.
    let said = |id: &str, name: &str, about: &str| ModelInfo {
        about: trek_core::catalog::maker_words(about, name),
        efforts: {
            use trek_core::Effort::*;
            vec![Low, Medium, High, XHigh, Max]
        },
        ..model(id, name, None)
    };
    let claude: Vec<ModelInfo> = [
        (
            "claude-opus-5-6",
            "Opus 5.6",
            "For complex work and everyday tasks",
        ),
        (
            "claude-fable-5-2",
            "Fable 5.2",
            "For your toughest challenges",
        ),
        (
            "claude-sonnet-5-6",
            "Sonnet 5.6",
            "Most efficient for simpler tasks",
        ),
        ("claude-haiku-5-5", "Haiku 5.5", "Fastest for quick answers"),
    ]
    .iter()
    .map(|(id, name, about)| said(id, name, about))
    .collect();
    let mut codex: Vec<ModelInfo> = [
        (
            "gpt-6.3-astra",
            "GPT-6.3 Astra",
            "Our most capable and intuitive model.",
        ),
        (
            "gpt-6.2-astra",
            "GPT-6.2 Astra",
            "Previous generation model for complex coding and professional work.",
        ),
        (
            "gpt-6.2-sol",
            "GPT-6.2 Sol",
            "Fast, go-to model for coding and everyday work.",
        ),
        (
            "gpt-6.1-terra",
            "GPT-6.1 Terra",
            "Efficient model that excels at visual understanding and computer use.",
        ),
        (
            "gpt-6.1-sol",
            "GPT-6.1 Sol",
            "Previous generation model for coding and everyday work.",
        ),
        (
            "gpt-6-astra",
            "GPT-6 Astra",
            "Previous generation model for complex coding and professional work.",
        ),
        (
            "gpt-6-sol",
            "GPT-6 Sol",
            "Legacy model for coding and everyday work.",
        ),
        (
            "gpt-6-luna",
            "GPT-6 Luna",
            "Fast and affordable model for easier tasks.",
        ),
        (
            "gpt-5.6-luna",
            "GPT-5.6 Luna",
            "Legacy fast model for simpler tasks.",
        ),
    ]
    .iter()
    .map(|(id, name, about)| said(id, name, about))
    .collect();
    trek_core::catalog::mark_older_codex(&mut codex, Some("gpt-6.3-astra"));
    let found = |agent: AgentId, models: &[&str]| DetectedAgent {
        name: agent.display_name(),
        agent,
        path: None,
        version: Some("1.0.0".into()),
        availability: Availability::Ready,
        models: models.iter().map(|m| m.to_string()).collect(),
        install_hint: None,
    };
    if !cx.has_global::<BeforeModelsDemo>() {
        let now = ws.read(cx);
        let before = BeforeModelsDemo {
            agents: now.agents.clone(),
            claude: now.agent_status.get(&AgentId::ClaudeCode.key()).cloned(),
            codex: now.codex_models.clone(),
            openrouter: now.direct_models.get("openrouter").cloned(),
            added: trek_core::catalog::added_agents(),
        };
        cx.set_global(before);
    }
    trek_core::catalog::set_added_agents(&[trek_core::registry::AddedAgent {
        id: "abliteration".into(),
        name: "Abliteration".into(),
        command: "true".into(),
        ..Default::default()
    }]);
    ws.update(cx, |ws, cx| {
        let ablit = AgentId::Acp("abliteration".into());
        ws.agents = vec![
            found(AgentId::ClaudeCode, &[]),
            found(AgentId::Codex, &[]),
            found(ablit.clone(), &[]),
            found(AgentId::Direct("openrouter".into()), &["x"]),
            found(
                AgentId::Direct("ollama".into()),
                &[
                    "qwen3-coder:30b",
                    "hf.co/unsloth/Qwen3-Coder-30B-A3B-Instruct-GGUF:Q4_K_M",
                    "huihui_ai/qwen3-abliterated:8b",
                    "llama3.2",
                ],
            ),
        ];
        ws.acp_info.insert(
            ablit.key(),
            Ok(trek_agents::AcpInfo {
                models: abliteration,
                auth_methods: vec![],
                needs_auth: false,
                plan: Some(true),
            }),
        );
        ws.direct_models.insert("openrouter".into(), openrouter);
        let status = trek_agents::AgentStatus {
            models: claude,
            logged_in: true,
            ..Default::default()
        };
        ws.agent_status.insert(AgentId::ClaudeCode.key(), status);
        ws.codex_models = codex;
        cx.notify();
    });
}

/// Give already scripted site fixtures their on-screen identities. No provider is
/// launched. Only the mock-only shots profile and explicitly tagged threads qualify.
fn site_demo(ws: &Entity<Workspace>, cx: &mut App) -> anyhow::Result<()> {
    use trek_core::AgentId;
    use trek_core::store::Item;
    use trek_core::transcript::Transcript;

    anyhow::ensure!(
        trek_core::paths::isolated() && !trek_core::paths::real_agents(),
        "site captures require a mock-only profile"
    );
    let store = ws.read(cx).store.clone();
    let mut fixtures = store.threads()?;
    fixtures.retain(|t| t.agent == AgentId::Direct("mock".into()) && t.title.starts_with("site:"));
    for t in &mut fixtures {
        let Some((agent, title)) = t.title[5..].split_once(':') else {
            continue;
        };
        // `site:claude=claude-opus-5-5:<title>` names the model too.
        let (agent, named) = match agent.split_once('=') {
            Some((agent, model)) => (agent, Some(model)),
            None => (agent, None),
        };
        let (id, model) = match agent {
            "codex" => (AgentId::Codex, "gpt-5.6-luna"),
            "claude" => (AgentId::ClaudeCode, "claude-sonnet-5-5"),
            _ => continue,
        };
        let model = named.unwrap_or(model).to_owned();
        t.title = title.to_owned();
        t.agent = id;
        t.model = Some(model);
        t.native_id = None;
        let mut items = Transcript::stored(store.items_with_ids(&t.id)?);
        if let Some(Item::User { text, .. }) = items.get_mut(0)
            && let Some((prompt, _)) = text.split_once(" mock:")
        {
            *text = prompt.to_owned();
        }
        store.save_transcript(&t.id, &mut items)?;
        store.save_thread(t)?;
        ws.update(cx, |ws, _| {
            if let Some(live) = ws.live.get_mut(&t.id) {
                live.items = items;
            }
        });
    }
    ws.update(cx, |ws, cx| {
        ws.agents = [AgentId::ClaudeCode, AgentId::Codex]
            .into_iter()
            .map(|agent| trek_core::detect::DetectedAgent {
                name: agent.display_name(),
                agent,
                path: None,
                version: None,
                availability: trek_core::detect::Availability::Ready,
                models: Vec::new(),
                install_hint: None,
            })
            .collect();
        ws.reload(cx);
    });
    Ok(())
}

/// Five weeks of made-up work for Basecamp's analytics: three agents on five models across three
/// projects, turns with tool calls, edits that changed lines, pull request cards (some merged),
/// waits on the user, failed and stopped turns, a sub-agent, one thread running and one that
/// needs the user. The same every run (a fixed sequence, not random).
fn basecamp_demo(ws: &Entity<Workspace>, cx: &mut App) -> anyhow::Result<()> {
    use trek_core::store::{Item, ToolStatus, WaitKind, WaitOutcome};
    use trek_core::{AgentId, Effort, HandHolding, RunState, TokenUsage};
    let store = ws.read(cx).store.clone();
    let now = trek_core::store::now_ms();
    let root = trek_core::paths::data_dir().join("basecamp-demo");
    let projects: Vec<std::path::PathBuf> = ["trailhead", "switchback", "summit"]
        .iter()
        .map(|n| root.join(n))
        .collect();
    for p in &projects {
        std::fs::create_dir_all(p)?;
    }
    let agents = [
        (AgentId::ClaudeCode, "claude-opus-5-5"),
        (AgentId::ClaudeCode, "claude-sonnet-5-5"),
        (AgentId::Codex, "gpt-6-astra"),
        (AgentId::Codex, "gpt-5.6-luna"),
        (AgentId::OpenCode, "anthropic/claude-haiku-4-5"),
    ];
    let titles = [
        "Parse the trail file format",
        "Fix the sync race on resume",
        "Add the elevation chart",
        "Speed up cold start",
        "Write the release notes",
        "Tidy the settings page",
        "Port the map tiles cache",
        "Audit the auth flow",
        "Make the importer resumable",
        "Review the onboarding copy",
    ];
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n.max(1)
    };
    let day = 86_400_000i64;
    let today = trek_core::basecamp::Range::Today
        .window(&chrono::Local::now())
        .start;
    for n in 0..64usize {
        // Busier lately: most threads in the last fortnight, a few weeks back.
        let days_ago = match n % 4 {
            0 | 1 => next(6) as i64,
            2 => next(14) as i64,
            _ => next(36) as i64,
        };
        let (agent, model) = agents[(n + next(2) as usize) % agents.len()].clone();
        let project = &projects[n % projects.len()];
        let mut t = store.create_thread(
            Some(project),
            agent.clone(),
            Some(model.to_string()),
            Effort::High,
            HandHolding::Auto,
        )?;
        // Mornings and afternoons on weekdays, a little in the evening.
        let hour = [9, 10, 11, 14, 15, 16, 20][next(7) as usize] as i64;
        let mut at = today - days_ago * day + hour * 3_600_000 + next(50) as i64 * 60_000;
        if at > now - 600_000 {
            at = now - 600_000 - next(4) as i64 * 3_600_000;
        }
        let started = at;
        let mut items = vec![];
        let turns = 1 + next(4) as usize;
        let mut lines = vec![];
        for k in 0..turns {
            items.push(Item::User {
                text: format!("Step {k}"),
                images: vec![],
                at: Some(at),
                resume: None,
                aside: false,
            });
            let calls = 2 + next(7) as usize;
            for c in 0..calls {
                let (title, detail) = match next(6) {
                    0 | 1 => ("Read src/lib.rs", "src/lib.rs".to_string()),
                    2 => ("Run command", "cargo test".to_string()),
                    3 => ("Search files", "fn resume".to_string()),
                    4 => (
                        "Edit",
                        format!(
                            "src/{}.rs",
                            ["sync", "chart", "parse", "auth"][next(4) as usize]
                        ),
                    ),
                    _ => ("Fetch", "https://docs.rs".to_string()),
                };
                let id = format!("demo-{n}-{k}-{c}");
                if title == "Edit" {
                    lines.push((id.clone(), (5 + next(120) as u32, next(40) as u32)));
                }
                let status = match next(20) {
                    0 => ToolStatus::Failed,
                    1 => ToolStatus::Denied,
                    _ => ToolStatus::Done,
                };
                items.push(Item::Tool {
                    id,
                    title: title.into(),
                    detail,
                    output: "ok".into(),
                    status,
                });
            }
            if n % 9 == 0 && k == 0 {
                let merged = n % 18 == 0;
                items.push(Item::Tool {
                    id: format!("trek-pr:demo-{n}"),
                    title: "Pull request".into(),
                    detail: serde_json::json!({
                        "kind": "pr", "title": titles[n % titles.len()], "number": 100 + n,
                        "url": format!("https://github.com/example/trail/pull/{}", 100 + n),
                        "phase": if merged { "merged" } else { "open" },
                        "created_ms": at + 60_000, "phase_at_ms": at + 3_600_000 })
                    .to_string(),
                    output: String::new(),
                    status: ToolStatus::Done,
                });
            }
            let took = 60 + next(1_500) as u32;
            items.push(Item::Assistant {
                text: "Done.".into(),
            });
            let end = (at + took as i64 * 1000).min(now - 60_000);
            let stopped = n % 11 == 3 && k + 1 == turns;
            let failed = n % 13 == 5 && k + 1 == turns;
            if stopped || failed {
                // Failures say why, as Basecamp's failures list shows them.
                const WHY: [&str; 3] = [
                    "Your organization has disabled Claude subscription access for Claude Code · Use an Anthropic API key instead, or ask your admin to enable access",
                    "API Error: Can't reach the API server — check your internet or DNS (ENOTFOUND). Trek kept trying and gave up; send a message to try again.",
                    "This API key has expired. Create a new API key in OpenCode Console and replace it in your client or secret store.",
                ];
                let why = if failed {
                    WHY[n % WHY.len()]
                } else {
                    "Interrupted"
                };
                store.record_stop_why(&t.id, end, took, failed, Some(why))?;
            } else {
                items.push(Item::TurnEnd {
                    at: end,
                    took_secs: took,
                });
            }
            let input = 2_000 + next(30_000);
            store.record_usage(
                &t.id,
                end,
                &agent,
                Some(model),
                &TokenUsage {
                    input,
                    output: 1_000 + next(12_000),
                    cache_read: input * (4 + next(20)),
                    cache_write: next(8_000),
                },
                None,
            )?;
            // It waited on the user now and then.
            if next(3) == 0 {
                let kind = [
                    WaitKind::Approval,
                    WaitKind::Approval,
                    WaitKind::Question,
                    WaitKind::Plan,
                ][next(4) as usize];
                let outcome = match kind {
                    WaitKind::Question => WaitOutcome::Answered,
                    _ if next(5) == 0 => WaitOutcome::Denied,
                    _ => WaitOutcome::Allowed,
                };
                let asked = at + 30_000;
                store.record_wait(
                    &t.id,
                    asked,
                    asked + (5 + next(600) as i64) * 1000,
                    kind,
                    outcome,
                )?;
            }
            at = end + (2 + next(40) as i64) * 60_000;
        }
        store.save_transcript(
            &t.id,
            &mut trek_core::transcript::Transcript::unsaved(items),
        )?;
        for (id, l) in lines {
            store.set_tool_lines(&t.id, &id, Some(l))?;
        }
        t = store.thread(&t.id)?.unwrap_or(t);
        t.title = titles[n % titles.len()].to_string();
        t.created_at = started;
        t.updated_at = at.min(now);
        t.last_seen_at = t.updated_at;
        t.run_state = match n {
            1 => RunState::Working,
            2 => RunState::NeedsYou,
            _ if n % 13 == 5 => RunState::Failed,
            _ => RunState::Idle,
        };
        store.save_thread(&t)?;
        // A sub-agent of the first thread.
        if n == 0 {
            let mut sub = store.create_thread(
                Some(project),
                AgentId::ClaudeCode,
                Some("claude-sonnet-5-5".into()),
                Effort::Low,
                HandHolding::Auto,
            )?;
            sub.parent_id = Some(t.id.clone());
            sub.title = "Read the trail spec".into();
            sub.created_at = started + 120_000;
            sub.updated_at = started + 600_000;
            store.save_thread(&sub)?;
            store.save_transcript(
                &sub.id,
                &mut trek_core::transcript::Transcript::unsaved(vec![Item::TurnEnd {
                    at: started + 600_000,
                    took_secs: 420,
                }]),
            )?;
            store.record_usage(
                &sub.id,
                started + 600_000,
                &AgentId::ClaudeCode,
                Some("claude-sonnet-5-5"),
                &TokenUsage {
                    input: 8_000,
                    output: 3_000,
                    cache_read: 60_000,
                    cache_write: 2_000,
                },
                None,
            )?;
        }
    }
    ws.update(cx, |ws, cx| ws.reload(cx));
    Ok(())
}

fn usage_demo(ws: &Entity<Workspace>, cx: &mut App) {
    use trek_agents::{AgentStatus, UsageLimit};
    use trek_core::AgentId;
    ws.update(cx, |ws, cx| {
        let now = ws.now();
        let limit = |label: &str, window: &str, percent: f32, hours: i64| UsageLimit {
            label: label.into(),
            percent,
            resets_at: Some(now + hours * 3_600_000 + 1_380_000),
            window: window.into(),
        };
        for (agent, name) in [
            (AgentId::ClaudeCode, "Claude Code"),
            (AgentId::Codex, "Codex"),
        ] {
            if !ws.agents.iter().any(|a| a.agent == agent) {
                let availability = trek_core::detect::Availability::Ready;
                ws.agents.push(trek_core::detect::DetectedAgent {
                    agent,
                    name: name.into(),
                    path: None,
                    version: None,
                    availability,
                    models: vec![],
                    install_hint: None,
                });
            }
        }
        // (What a demo before this one read, and when.)
        for agent in [AgentId::ClaudeCode, AgentId::Codex] {
            ws.usage_unknown(&agent);
        }
        let claude = vec![
            limit("5-hour limit", "5h", 42., 2),
            limit("Weekly limit", "7d", 68., 50),
            limit("Weekly · Opus", "7d", 91., 50),
        ];
        ws.agent_status.insert(
            AgentId::ClaudeCode.key(),
            AgentStatus {
                plan: Some("Claude Max".into()),
                logged_in: true,
                limits: claude,
                ..Default::default()
            },
        );
        let codex = vec![
            limit("5-hour limit", "5h", 12., 3),
            limit("Weekly limit", "7d", 35., 120),
        ];
        ws.agent_status.insert(
            AgentId::Codex.key(),
            AgentStatus {
                plan: Some("ChatGPT Plus".into()),
                logged_in: true,
                limits: codex,
                ..Default::default()
            },
        );
        let devin = crate::workspace::usage::Snapshot {
            read_at: now - 25 * 60_000,
            plan: Some("Devin Pro".into()),
            limits: vec![limit("Daily quota", "24h", 55., 6)],
            ..Default::default()
        };
        ws.usage_cached
            .insert(crate::workspace::devin_agent().key(), devin);
        cx.notify();
    });
}

/// `usage-demo runs-out|lasts|early|out` (and `usage_demo_read`'s): `usage-demo`, with Claude Code the agent in use and its
/// 5-hour limit that far along, for what the card says under its title.
fn usage_demo_in_use(ws: &Entity<Workspace>, state: &str, cx: &mut App) -> anyhow::Result<()> {
    use trek_core::AgentId;
    const MINUTE: i64 = 60_000;
    let (percent, left) = match state {
        "runs-out" => (81., 91),
        "lasts" => (42., 142),
        "early" => (3., 291),
        "out" => (100., 72),
        "fresh" | "aging" | "old" | "kept" => return usage_demo_read(ws, state, cx),
        other => {
            anyhow::bail!("usage-demo {other}: runs-out|lasts|early|out|fresh|aging|old|kept")
        }
    };
    ws.update(cx, |ws, cx| {
        let now = ws.now();
        let mut set = |agent: &AgentId, limits: &[(f32, i64)]| {
            let Some(st) = ws.agent_status.get_mut(&agent.key()) else {
                return;
            };
            st.limits.truncate(limits.len());
            for (l, (percent, left)) in st.limits.iter_mut().zip(limits) {
                l.percent = *percent;
                l.resets_at = Some(now + left * MINUTE + 40_000);
            }
        };
        set(&AgentId::ClaudeCode, &[(percent, left), (41., 76 * 60)]);
        set(&AgentId::Codex, &[(12., 202), (18., 120 * 60)]);
        for agent in [AgentId::ClaudeCode, AgentId::Codex] {
            ws.limits_read(&agent, None, now, cx);
        }
        ws.draft_prefs.agent = AgentId::ClaudeCode;
        ws.draft_prefs.model = Some("claude-opus-5-6".into());
        cx.notify();
    });
    Ok(())
}

/// `usage-demo fresh|aging|old|kept`: Claude Code alone on the card, its answers gone wrong since it
/// was read: just now, 12 minutes ago, 3 hours ago, and with a list of limits 3 hours ago and none
/// since. Taken in as a real answer is.
fn usage_demo_read(ws: &Entity<Workspace>, state: &str, cx: &mut App) -> anyhow::Result<()> {
    use crate::workspace::Clock;
    use trek_agents::{AgentStatus, UsageLimit};
    use trek_core::AgentId;
    const MINUTE: i64 = 60_000;
    let now = trek_core::store::now_ms();
    let week = |label: &str, percent: f32| UsageLimit {
        label: label.into(),
        percent,
        resets_at: Some(now + 133 * 60 * MINUTE),
        window: "7d".into(),
    };
    let answer = |limits: Vec<UsageLimit>, partial: bool| AgentStatus {
        account: Some("me@example.com".into()),
        plan: Some("Claude Max".into()),
        logged_in: true,
        error: limits.is_empty().then(|| trek_agents::USAGE_LATE.into()),
        limits,
        partial,
        ..Default::default()
    };
    let ago = match state {
        "fresh" => 1,
        "aging" => 12,
        _ => 180,
    };
    ws.update(cx, |ws, cx| {
        ws.settings.usage.shown = Some(vec![AgentId::ClaudeCode.key()]);
        ws.draft_prefs.agent = AgentId::ClaudeCode;
        ws.draft_prefs.model = Some("claude-fable-5-2".into());
        let mut said = |ago: i64, st: AgentStatus| {
            let at = now - ago * MINUTE;
            ws.clock = Clock::new(move || at);
            ws.usage_answered(&AgentId::ClaudeCode, st, cx);
        };
        said(
            ago,
            answer(
                vec![week("Weekly limit", 22.), week("Weekly · Fable", 12.)],
                false,
            ),
        );
        match state {
            "fresh" => {}
            "kept" => said(1, answer(vec![week("Weekly limit", 25.)], true)),
            _ => {
                said(2, answer(vec![], false));
                said(1, answer(vec![], false));
            }
        }
        ws.clock = Clock::default();
        cx.notify();
    });
    Ok(())
}

/// `accounts-demo`: `usage-demo`, and a second account of Claude Code and of Codex: one signed in
/// with its windows, one not signed in. The mock agent gets a signed-in one too, so a thread can
/// be moved between them. No real agent is asked.
fn accounts_demo(ws: &Entity<Workspace>, cx: &mut App) {
    use trek_agents::{AgentStatus, UsageLimit};
    use trek_core::AgentId;
    ws.update(cx, |ws, cx| {
        let now = ws.now();
        let limit = |label: &str, window: &str, percent: f32, hours: i64| UsageLimit {
            label: label.into(),
            percent,
            resets_at: Some(now + hours * 3_600_000 + 1_380_000),
            window: window.into(),
        };
        let mock = AgentId::Direct("mock".into());
        for (agent, label, signed_in) in [
            (AgentId::ClaudeCode, "Work", true),
            (AgentId::Codex, "Personal", false),
            (mock.clone(), "Work", true),
        ] {
            let Some(id) = ws.add_account(&agent, cx) else {
                continue;
            };
            ws.rename_account(&id, label, cx);
            if signed_in {
                ws.accounts.status.insert(
                    id,
                    AgentStatus {
                        account: Some("work@example.com".into()),
                        plan: Some("Claude Pro".into()),
                        logged_in: true,
                        limits: vec![
                            limit("5-hour limit", "5h", 8., 4),
                            limit("Weekly limit", "7d", 22., 96),
                        ],
                        ..Default::default()
                    },
                );
            }
        }
        cx.notify();
    });
}

/// `pr-demo <state>`: a PR/release card with made-up contents appended to the thread on
/// screen (`pr_card::demo`), so its states can be shot without a real `gh`. States: open,
/// creating, pushing, opening, fetching, checking, conflicted, resolving, resolved, ready,
/// cancelled (its checks were), merging, merged, closed, failed, release, release-published, release-failed, run,
/// run-running, run-passed, run-failed, run-nameless (nothing shows), and a workspace's 40 checks at work: checks-running,
/// checks-failed (one, while others run), checks-waiting (none begun), checks-passed, checks-five, checks-one.
fn pr_demo(ws: &Entity<Workspace>, arg: &str, cx: &mut App) {
    ws.update(cx, |ws, cx| {
        let Some(id) = ws
            .thread_id_in(&crate::workspace::Scope::Main)
            .map(str::to_string)
        else {
            return;
        };
        let card = crate::pr_card::demo(arg);
        let mut fx = crate::pr_card::Effects::default();
        if let Some(live) = ws.live.get_mut(&id) {
            let key = format!("demo-{}", arg);
            live.items.push(trek_core::store::Item::Tool {
                id: crate::pr_card::row_id(&key),
                title: "Pull request".into(),
                detail: serde_json::to_string(&card).unwrap_or_default(),
                output: String::new(),
                status: trek_core::store::ToolStatus::Done,
            });
            live.revision += 1;
            if let Some(item) = live.items.id_at(live.items.len() - 1) {
                fx.changed.push(item.to_string());
            }
        }
        for item in fx.changed {
            cx.emit(crate::workspace::WorkspaceEvent::CardChanged {
                id: id.to_string(),
                item,
            });
        }
        cx.emit(crate::workspace::WorkspaceEvent::Transcript {
            id: id.to_string(),
            appended: false,
        });
        // The composer's status chip reads the newest card: redraw it too.
        cx.notify();
    });
}

/// `import-demo`: a made-up home folder in the disposable data folder, with what Conductor and T3
/// Code leave on disk (real git worktrees, a database with Conductor's tables, Claude Code
/// sessions), which Settings › Import Threads and onboarding then offer. Bringing it over runs the
/// real thing, on that folder alone.
fn import_demo(ws: &Entity<Workspace>, cx: &mut App) -> anyhow::Result<()> {
    use trek_core::worktree::git;
    let home = trek_core::paths::data_dir().join("import-demo");
    if home.exists() {
        std::fs::remove_dir_all(&home)?;
    }
    let repo = |name: &str| -> anyhow::Result<std::path::PathBuf> {
        let path = home.join("code").join(name);
        std::fs::create_dir_all(&path)?;
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["config", "user.email", "demo@example.com"],
            &["config", "user.name", "Demo"],
            &["commit", "-q", "--allow-empty", "-m", "First"],
        ] {
            git(&path, args)?;
        }
        Ok(path)
    };
    let worktree =
        |repo: &std::path::Path, at: &str, branch: &str| -> anyhow::Result<std::path::PathBuf> {
            let path = home.join(at);
            std::fs::create_dir_all(path.parent().unwrap_or(&home))?;
            git(
                repo,
                &[
                    "worktree",
                    "add",
                    "-q",
                    "-b",
                    branch,
                    &path.to_string_lossy(),
                ],
            )?;
            Ok(std::fs::canonicalize(&path)?)
        };
    let session = |id: &str, cwd: &std::path::Path, title: &str| -> anyhow::Result<()> {
        let name: String = cwd
            .to_string_lossy()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let folder = home.join(".claude/projects").join(name);
        std::fs::create_dir_all(&folder)?;
        let line = |role: &str, text: &str| {
            serde_json::json!({
                "type": role, "cwd": cwd, "sessionId": id, "entrypoint": "cli",
                "uuid": uuid::Uuid::now_v7().to_string(),
                "timestamp": "2026-11-03T09:30:00Z",
                "message": { "role": role, "content": text },
            })
            .to_string()
        };
        std::fs::write(
            folder.join(format!("{id}.jsonl")),
            format!(
                "{}\n{}\n{}\n{}\n",
                line("user", title),
                line("assistant", "Done."),
                line("user", "And the tests"),
                line("assistant", "They pass."),
            ),
        )?;
        Ok(())
    };
    let acme = repo("acme-web")?;
    let api = repo("billing-api")?;
    let kyoto = worktree(
        &acme,
        "conductor/workspaces/acme-web/kyoto",
        "jordan/refresh-tokens",
    )?;
    let osaka = worktree(
        &acme,
        "conductor/workspaces/acme-web/osaka",
        "jordan/nav-tidy",
    )?;
    worktree(
        &acme,
        "conductor/workspaces/acme-web/nara",
        "jordan/onboarding-copy",
    )?;
    let lima = worktree(
        &api,
        "conductor/workspaces/billing-api/lima",
        "jordan/invoice-export",
    )?;
    session(
        "9a1f6f3e-0b6f-4a9e-8d11-1a2b3c4d5e01",
        &kyoto,
        "Refresh the login token before it expires",
    )?;
    session(
        "9a1f6f3e-0b6f-4a9e-8d11-1a2b3c4d5e02",
        &kyoto,
        "Add a test for the expired token path",
    )?;
    session(
        "9a1f6f3e-0b6f-4a9e-8d11-1a2b3c4d5e03",
        &lima,
        "Export invoices as CSV",
    )?;
    session(
        "9a1f6f3e-0b6f-4a9e-8d11-1a2b3c4d5e04",
        &osaka,
        "Tidy the navigation",
    )?;
    let db = trek_core::import::worktree_apps::conductor_db(&home);
    std::fs::create_dir_all(db.parent().unwrap_or(&home))?;
    let sql = format!(
        "CREATE TABLE repos (id TEXT, name TEXT, default_branch TEXT, root_path TEXT, storage_version INTEGER);
         CREATE TABLE workspaces (repository_id TEXT, directory_name TEXT, branch TEXT, state TEXT, pr_title TEXT, workspace_name TEXT, intended_target_branch TEXT, hosting_server_url TEXT);
         CREATE TABLE sessions (agent_type TEXT, claude_session_id TEXT, is_hidden INTEGER);
         CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT);
         INSERT INTO repos VALUES ('a', 'acme-web', 'main', '{}', 3), ('b', 'billing-api', 'main', '{}', 3);
         INSERT INTO workspaces VALUES
           ('a', 'kyoto', 'jordan/refresh-tokens', 'ready', 'Refresh login tokens', NULL, 'main', NULL),
           ('a', 'nara', 'jordan/onboarding-copy', 'ready', NULL, 'Rewrite the onboarding copy', 'main', NULL),
           ('a', 'kobe', 'jordan/old-thing', 'archived', NULL, NULL, 'main', NULL),
           ('b', 'tokyo', 'jordan/cloud', 'ready', NULL, NULL, 'main', 'https://cloud.example');
         INSERT INTO sessions VALUES ('cursor', 'c1', 0);",
        acme.display(),
        api.display(),
    );
    // With the SQLite Trek links, not the sqlite3 program: a Mac has one, Windows doesn't.
    rusqlite::Connection::open(&db)?.execute_batch(&sql)?;
    let t3 = repo("notes-app")?;
    worktree(
        &t3,
        ".t3/worktrees/notes-app/calm-river",
        "t3code/calm-river",
    )?;
    // As git writes it, so paths under it read as `~/…`.
    let home = std::fs::canonicalize(&home)?;
    ws.update(cx, |ws, cx| {
        ws.worktree_apps.fixture_home = Some(home);
        ws.worktree_apps.plans.clear();
        ws.scan_worktree_apps(cx);
    });
    Ok(())
}

/// `checks-demo <state>`: the thread on screen has a pull request whose checks say `state`, from a
/// made-up `gh` in the disposable data folder, so the real look, the row, the bar, the card and
/// Send to agent can be seen with nothing going to GitHub. States: failed, failed-more (another
/// check fails on the commit), again (a new commit fails, each time), cancelled (the run was, its
/// summary failing), cancelled-failed (after a check had failed), pending, passing, auto (the
/// project sends by itself), off (it doesn't), offline. looked: passing, on a pull request the
/// thread only looked at. merged: someone merged it on GitHub, and nothing tells Trek.
fn checks_demo(ws: &Entity<Workspace>, arg: &str, cx: &mut App) -> anyhow::Result<()> {
    let dir = trek_core::paths::data_dir().join("checks-demo");
    std::fs::create_dir_all(&dir)?;
    // A batch file on Windows, which starts no `#!` script: Rust runs a `.cmd` through cmd.exe,
    // its arguments quoted for it.
    let gh = dir.join(if cfg!(windows) { "gh.cmd" } else { "gh" });
    let arg = arg.trim();
    // A new commit each time `again` is asked for: each is a failure of its own.
    let fresh = format!("{:07x}", crate::pr_card::now_ms() % 0x0fff_ffff);
    let oid_after = if arg == "again" {
        fresh.as_str()
    } else {
        "c0ffee0"
    };
    let check = |name: &str, conclusion: &str, job: u32| {
        serde_json::json!({
            "__typename": "CheckRun", "name": name, "status": "COMPLETED", "conclusion": conclusion,
            "detailsUrl": format!("https://github.com/acme/web/actions/runs/1001/job/{job}"),
        })
    };
    let running = serde_json::json!({
        "__typename": "CheckRun", "name": "test (macos)", "status": "IN_PROGRESS", "conclusion": "",
        "detailsUrl": "https://github.com/acme/web/actions/runs/1002/job/3",
    });
    // A check of a run that was cancelled, with when it began and ended.
    let stopped = |name: &str, conclusion: &str, job: u32, from: &str, to: &str| {
        serde_json::json!({
            "__typename": "CheckRun", "name": name, "workflowName": "CI", "status": "COMPLETED",
            "conclusion": conclusion,
            "startedAt": format!("2026-11-05T{from}Z"), "completedAt": format!("2026-11-05T{to}Z"),
            "detailsUrl": format!("https://github.com/acme/web/actions/runs/1003/job/{job}"),
        })
    };
    let (oid, checks) = match arg {
        "cancelled" | "cancelled-failed" => {
            let lint = if arg == "cancelled" {
                "SUCCESS"
            } else {
                "FAILURE"
            };
            (
                oid_after,
                vec![
                    stopped("clippy", lint, 1, "10:00:00", "10:04:00"),
                    stopped("test (macos)", "CANCELLED", 2, "10:00:00", "10:09:30"),
                    stopped("test (windows)", "CANCELLED", 3, "10:00:00", "10:09:35"),
                    stopped("CI result", "FAILURE", 4, "10:09:47", "10:09:51"),
                ],
            )
        }
        "failed-more" => (
            "abc1234",
            vec![
                check("clippy", "FAILURE", 1),
                check("test (macos)", "FAILURE", 2),
            ],
        ),
        "again" => (
            oid_after,
            vec![
                check("clippy", "FAILURE", 1),
                check("test (macos)", "SUCCESS", 2),
            ],
        ),
        "pending" => (oid_after, vec![running]),
        "passing" | "looked" | "merged" => (
            oid_after,
            vec![
                check("clippy", "SUCCESS", 1),
                check("test (macos)", "SUCCESS", 2),
            ],
        ),
        _ => (
            "abc1234",
            vec![
                check("clippy", "FAILURE", 1),
                check("test (macos)", "SUCCESS", 2),
            ],
        ),
    };
    let view = serde_json::json!({
        "number": 128, "title": "Refresh sessions in the auth middleware",
        "url": "https://github.com/acme/web/pull/128", "state": "OPEN",
        "mergeable": "MERGEABLE", "mergeStateStatus": "UNSTABLE",
        "headRefName": "feat/refresh-sessions", "baseRefName": "main", "headRefOid": oid,
        "additions": 42, "deletions": 7, "statusCheckRollup": checks,
        "commits": [],
    });
    // What `pr view` says once the made-up `gh` has been asked to merge (the card's Merge).
    let mut merged = view.clone();
    merged["state"] = "MERGED".into();
    std::fs::write(dir.join("merged.json"), merged.to_string())?;
    if arg == "merged" {
        std::fs::write(dir.join("view.json"), merged.to_string())?;
        return Ok(());
    }
    std::fs::write(dir.join("view.json"), view.to_string())?;
    std::fs::write(
        dir.join("log.txt"),
        "clippy\tRun clippy\t2026-11-05T10:00:00.1234567Z ##[group]Run cargo clippy -- -D warnings\n         clippy\tRun clippy\t2026-11-05T10:00:41.1234567Z error: this `if` has identical blocks\n         clippy\tRun clippy\t2026-11-05T10:00:41.2234567Z   --> crates/auth/src/session.rs:88:5\n         clippy\tRun clippy\t2026-11-05T10:00:41.3234567Z error: could not compile `auth` (lib)\n         clippy\tRun clippy\t2026-11-05T10:00:41.4234567Z ##[error]Process completed with exit code 101.\n",
    )?;
    std::fs::write(
        dir.join("rate_limit.json"),
        r#"{"resources":{"graphql":{"limit":5000,"remaining":4900,"reset":9999999999},"core":{"limit":5000,"remaining":4900,"reset":9999999999}}}"#,
    )?;
    let script = if cfg!(windows) {
        format!(
            "@echo off\r\nset \"dir={}\"\r\nif exist \"%dir%\\offline\" (\r\n  echo error connecting to api.github.com 1>&2\r\n  exit /b 1\r\n)\r\nif \"%~1 %~2\"==\"pr view\" type \"%dir%\\view.json\"\r\nif \"%~1 %~2\"==\"run view\" type \"%dir%\\log.txt\"\r\nif \"%~1 %~3\"==\"api --hostname\" echo The run was canceled by @someone.\r\nif \"%~1 %~2\"==\"api rate_limit\" type \"%dir%\\rate_limit.json\"\r\nif \"%~1 %~2\"==\"pr merge\" copy /y \"%dir%\\merged.json\" \"%dir%\\view.json\" >nul\r\n",
            dir.display()
        )
    } else {
        format!(
            "#!/bin/sh\ndir='{}'\nif [ -e \"$dir/offline\" ]; then echo 'error connecting to api.github.com' >&2; exit 1; fi\ncase \"$1 $2\" in\n  'pr view') cat \"$dir/view.json\" ;;\n  'run view') cat \"$dir/log.txt\" ;;\n  api\\ *annotations) echo 'The run was canceled by @someone.' ;;\n  'api rate_limit') cat \"$dir/rate_limit.json\" ;;\n  'pr merge') cp \"$dir/merged.json\" \"$dir/view.json\" ;;\nesac\n",
            dir.display()
        )
    };
    std::fs::write(&gh, script)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755))?;
    }
    let offline = dir.join("offline");
    if arg == "offline" {
        std::fs::write(&offline, "")?;
    } else {
        let _ = std::fs::remove_file(&offline);
    }
    ws.update(cx, |ws, cx| {
        ws.pr_checks.set_gh_path(Some(gh.clone()));
        let Some(id) = ws
            .thread_id_in(&crate::workspace::Scope::Main)
            .map(str::to_string)
        else {
            return;
        };
        if matches!(arg, "auto" | "off") {
            if let Some(project) = ws.thread(&id).and_then(|t| ws.project_dir(t)) {
                ws.update_project_prefs(&project, |p| p.send_failed_checks = arg == "auto", cx);
            }
        }
        // A card in the transcript, as `gh pr create` leaves it, the first time.
        let url = "https://github.com/acme/web/pull/128";
        // One it opened is known by its address, one it looked at by its number.
        let opened = arg != "looked";
        let row = crate::pr_card::row_id(if opened { url } else { "128" });
        if let Some(live) = ws.live.get_mut(&id) {
            let has = live
                .items
                .iter()
                .any(|i| matches!(i, trek_core::store::Item::Tool { id, .. } if *id == row));
            if !has {
                let card = crate::pr_card::Card {
                    kind: crate::pr_card::Kind::Pr,
                    title: "Refresh sessions in the auth middleware".into(),
                    url: Some(url.into()),
                    number: Some(128),
                    head: "feat/refresh-sessions".into(),
                    base: "main".into(),
                    repo_dir: dir.display().to_string(),
                    phase: crate::pr_card::Phase::Open,
                    opened,
                    created_ms: crate::pr_card::now_ms(),
                    ..Default::default()
                };
                live.items.push(trek_core::store::Item::Tool {
                    id: row.clone(),
                    title: "Pull request".into(),
                    detail: serde_json::to_string(&card).unwrap_or_default(),
                    output: String::new(),
                    status: trek_core::store::ToolStatus::Done,
                });
                live.revision += 1;
                let card = card.clone();
                ws.pr_checks_saw(&id, &row, &card, cx);
            }
        }
        if !opened {
            ws.watch_pr(&id, &row, cx);
        }
        ws.pr_checks_look_now(&id, url, cx);
        cx.emit(crate::workspace::WorkspaceEvent::Transcript {
            id: id.to_string(),
            appended: false,
        });
        cx.notify();
    });
    Ok(())
}

/// `update-demo found|getting <percent>|checking|ready|wait|later|failed|blocked|deb|tarball|updated|leave|clear
/// [version]`: an update in any state, as this build couldn't get one any other way (a dev build
/// can't update itself), to look at what the updater says. The staged path names nothing: Install
/// now only fails, as this isn't an app bundle anyway. `deb` and `tarball`: what a Linux install
/// that updates by hand says of a new version. `updated`: just after an update. `leave`: what an
/// update's restart leaves for the version after it, which is this one started again.
/// The version is 9.9.9 unless one is given.
fn update_demo(ws: &Entity<Workspace>, arg: &str, cx: &mut App) -> anyhow::Result<()> {
    use crate::updater::card::Failure;
    use crate::workspace::{UpdateAction, UpdateStatus};
    use trek_core::update::Blocker;
    let mut words = arg.split_whitespace();
    let state = words.next().unwrap_or_default().to_string();
    let percent = match state.as_str() {
        "getting" => words.next().unwrap_or("58").parse::<f32>()? / 100.,
        _ => 0.,
    };
    let version = words.next().unwrap_or("9.9.9").to_string();
    if state == "leave" {
        let mut note = crate::come_back::here(ws, trek_core::VERSION.into(), cx);
        note.from = "0.1.0".into();
        crate::come_back::note::write(&crate::come_back::note::path(), &note)?;
        return Ok(());
    }
    ws.update(cx, |ws, cx| {
        ws.blocked = Some(None);
        ws.updater.offer = Some(trek_core::update::AvailableUpdate {
            version: version.parse()?,
            built: None,
            notes: "## New\n\n\
                - **Say what you want and an agent draws it on a board.** Change it by asking.\n\
                - **Continue a thread on another of your computers.** It picks up where it was.\n\
                - **Select text in a conversation to quote it in your next message.**\n\n\
                ## Improved\n\n\
                - **Correct yourself as you dictate.**\n\n\
                ## Fixed\n\n\
                - **Bots can start on an email you're waiting for.**"
                .into(),
            pub_date: String::new(),
            artifact: trek_core::update::Artifact {
                url: String::new(),
                sha256: String::new(),
                signature: String::new(),
            },
        });
        let staged = trek_core::paths::data_dir().join("no-such-update/Trek.app");
        let available = UpdateStatus::Available {
            version: version.clone(),
        };
        let getting = |progress| UpdateStatus::Downloading {
            version: version.clone(),
            progress,
        };
        let ready = UpdateStatus::Ready {
            version: version.clone(),
            staged,
        };
        if state != "later" {
            ws.updater.later = None;
        }
        match state.as_str() {
            "found" => ws.updater.status = available,
            "getting" => ws.updater.status = getting(percent),
            "checking" => ws.updater.status = getting(1.),
            "ready" => ws.updater.status = ready,
            "wait" => {
                ws.updater.status = ready;
                ws.run_update_action(UpdateAction::Restart, cx);
            }
            "later" => {
                ws.updater.status = ready;
                ws.run_update_action(UpdateAction::Later, cx);
            }
            "failed" => {
                ws.updater.failure = Failure::Download(0.31);
                ws.updater.status = UpdateStatus::Failed(trek_i18n::said!(
                    "updater-update-failed",
                    version = version,
                    error = trek_i18n::said!("update-error-connect", host = "github.com")
                ));
            }
            "blocked" => {
                ws.blocked = Some(Some(Blocker::ReadOnlyLocation));
                ws.updater.offer = None;
                ws.updater.status = UpdateStatus::Idle;
            }
            by_hand @ ("deb" | "tarball") => {
                ws.blocked = Some(Some(match by_hand {
                    "deb" => Blocker::Packaged,
                    _ => Blocker::NotAppImage,
                }));
                ws.updater.status = available;
            }
            // As the version running now finds things after an update from 0.1.0.
            "updated" => {
                ws.updater.status = UpdateStatus::Idle;
                let running = trek_core::update::current_version();
                if ws.updater.installed_release().is_none()
                    && let Some(offer) = ws.updater.offer.take()
                {
                    ws.updater.changelog = vec![trek_core::changelog::Release {
                        version: running,
                        notes: offer.notes,
                        date: String::new(),
                        url: String::new(),
                        prerelease: false,
                    }];
                }
                ws.settings.updates.seen_notes = "0.1.0".into();
                ws.settings.updates.updated = Some(trek_core::settings::Updated {
                    from: "0.1.0".into(),
                    to: trek_core::VERSION.into(),
                    at: trek_core::store::now_ms(),
                });
            }
            "clear" => {
                ws.blocked = None;
                ws.updater.offer = None;
                ws.updater.status = UpdateStatus::Idle;
            }
            other => anyhow::bail!(
                "update-demo: unknown state {other:?} (found|getting|checking|ready|wait|later|failed|blocked|deb|tarball|updated|leave|clear)"
            ),
        }
        cx.notify();
        Ok(())
    })
}

/// `secret-demo`: a secret's request card on the thread on screen, as an agent's `request_secret`
/// would put it up (the mock has no MCP tools to call). What's typed goes to the disposable
/// profile's own data folder.
fn secret_demo(ws: &Entity<Workspace>, cx: &mut App) -> anyhow::Result<()> {
    ws.update(cx, |ws, cx| {
        let Route::Thread(id) = ws.route.clone() else {
            anyhow::bail!("secret-demo: no thread on screen");
        };
        // A thread on the machine `pair-self` made: that machine is this app, so its agent asks
        // in the thread's own copy here, and the card on screen is the other computer's.
        let id = match crate::machines::split_id(&id) {
            Some((_, theirs)) => theirs.to_string(),
            None => id,
        };
        let (reply, _nobody) = async_channel::bounded(1);
        ws.ask_for_secret(
            &id,
            "GITHUB_TOKEN",
            "To open the pull request for this branch.",
            reply,
            cx,
        );
        Ok(())
    })
}

/// `server-ask-demo [always|form]`: what a remote server asks before it does something, on the
/// thread on screen: Gmail's once or not, with the choices it would keep, or a general form.
/// Nothing is asked and nothing done: the people and places are made up.
fn server_ask_demo(ws: &Entity<Workspace>, arg: &str, cx: &mut App) -> anyhow::Result<()> {
    use trek_core::server_form::ServerForm;
    let (from, account, tool, message, schema) = match arg {
        "form" => (
            "Hut bookings",
            None,
            "book_bunks",
            "Two nights at Glacier Hut, 18 to 20 July.",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "contact": { "type": "string", "title": "Contact", "format": "email" },
                    "bunks": { "type": "integer", "title": "Bunks", "default": 2 },
                    "room": { "type": "string", "title": "Room", "oneOf": [
                        { "const": "attic", "title": "The attic" },
                        { "const": "hall", "title": "The hall" },
                    ] },
                    "quiet": { "type": "boolean", "title": "Quiet hours", "default": true },
                },
                "required": ["contact", "room"],
            }),
        ),
        "" | "always" => {
            let mut choices =
                vec![serde_json::json!({ "const": "ALLOW_ONCE", "title": "Allow once" })];
            if arg == "always" {
                choices.extend([
                    serde_json::json!({ "const": "ALLOW_AUDIENCE_ALWAYS", "title": "Always allow for these recipients" }),
                    serde_json::json!({ "const": "ALLOW_TOOL_ALWAYS", "title": "Always allow this tool" }),
                ]);
            }
            choices.push(serde_json::json!({ "const": "DENY_ONCE", "title": "Don’t allow" }));
            (
                "Gmail",
                Some("maya@example.com"),
                "send_message",
                "To: huts@example.com\nSubject: Two bunks, 18 to 20 July\n\nHello, could we have two \
                 bunks at Glacier Hut for the nights of 18 and 19 July? We arrive around 4 pm.\n\nMaya",
                serde_json::json!({
                    "type": "object",
                    "properties": { "approval_choice": {
                        "type": "string", "title": "Allow Trek to send this message?", "oneOf": choices,
                    } },
                    "required": ["approval_choice"],
                }),
            )
        }
        other => anyhow::bail!("server-ask-demo: always or form, not {other}"),
    };
    let params =
        serde_json::json!({ "mode": "form", "message": message, "requestedSchema": schema });
    let (message, fields) =
        trek_core::server_form::read(&params).map_err(|why| anyhow::anyhow!("{why}"))?;
    let form = ServerForm {
        from: from.into(),
        account: account.map(Into::into),
        tool: tool.into(),
        label: trek_core::server_form::tool_words(tool, None),
        message,
        fields,
        again: false,
    };
    ws.update(cx, |ws, cx| {
        let Route::Thread(id) = ws.route.clone() else {
            anyhow::bail!("server-ask-demo: no thread on screen");
        };
        // As `secret-demo` has it: on a thread of the machine `pair-self` made, the agent is here.
        let id = match crate::machines::split_id(&id) {
            Some((_, theirs)) => theirs.to_string(),
            None => id,
        };
        ws.show_server_ask(&id, form, cx)
    })
}

/// `server-call <connection> <tool> <arguments as JSON>`: an agent's call to one of the profile's
/// own connections from the thread on screen (the mock has no MCP tools to call). It goes the
/// whole way, the server's question included; what the agent would read of it is written to
/// `server-call.json`, which is taken away as the call begins.
fn server_call(ws: &Entity<Workspace>, arg: &str, cx: &mut App) -> anyhow::Result<()> {
    let mut parts = arg.splitn(3, ' ');
    let (Some(server), Some(tool)) = (parts.next().filter(|s| !s.is_empty()), parts.next()) else {
        anyhow::bail!("server-call: a connection, a tool and its arguments");
    };
    let arguments: serde_json::Value = serde_json::from_str(parts.next().unwrap_or("{}"))?;
    let Route::Thread(thread) = ws.read(cx).route.clone() else {
        anyhow::bail!("server-call: no thread on screen");
    };
    let dir = std::env::var_os("TREK_SHOT_DIR").map(PathBuf::from);
    let dir = dir.ok_or_else(|| anyhow::anyhow!("server-call: no TREK_SHOT_DIR"))?;
    let file = dir.join("server-call.json");
    let _ = std::fs::remove_file(&file);
    let (reply, answer) = async_channel::unbounded();
    let call = crate::ipc::Call {
        thread,
        method: trek_ipc::remote::CALL.into(),
        params: serde_json::json!({ "server": server, "name": tool, "arguments": arguments }),
        reply,
    };
    ws.update(cx, |ws, cx| ws.handle_call(call, cx));
    cx.spawn(async move |_| {
        while let Ok(reply) = answer.recv().await {
            let crate::ipc::Reply::Done(said) = reply else {
                continue;
            };
            let said = match said {
                Ok(said) => said,
                Err(why) => serde_json::json!({ "error": why }),
            };
            let _ = std::fs::write(&file, format!("{said:#}\n"));
            break;
        }
    })
    .detach();
    Ok(())
}

/// `secret-use-demo`: the card an agent's `run_with_secrets` puts up on the thread on screen, for
/// a secret of Trek's own (`keychain://`, always connected), as the mock has no MCP tools to
/// call. Nothing is fetched unless it's allowed, and the profile's store is a throwaway one.
fn secret_use_demo(ws: &Entity<Workspace>, cx: &mut App) -> anyhow::Result<()> {
    ws.update(cx, |ws, cx| {
        let Route::Thread(id) = ws.route.clone() else {
            anyhow::bail!("secret-use-demo: no thread on screen");
        };
        let (reply, _nobody) = async_channel::bounded(1);
        ws.handle_call(
            crate::ipc::Call {
                thread: id,
                method: trek_ipc::RUN_WITH_SECRETS.into(),
                params: serde_json::json!({
                    "command": "curl -sS -u \"$STRIPE_KEY:\" https://api.stripe.com/v1/balance",
                    "env": { "STRIPE_KEY": "keychain://STRIPE_TEST_KEY" },
                    "why": "Check the test key still works before the checkout tests run.",
                }),
                reply,
            },
            cx,
        );
        Ok(())
    })
}

/// `purchase-demo`: an agent's `purchase_request` to Trek's Link tools on the thread on screen, as
/// the mock has no MCP tools to call. It goes the whole way: Trek's limits, Link (the stand-in CLI
/// of an isolated profile, `TREK_SECRETS_BIN`), then the purchase card. Nothing is bought.
fn purchase_demo(ws: &Entity<Workspace>, cx: &mut App) -> anyhow::Result<()> {
    ws.update(cx, |ws, cx| {
        let Route::Thread(id) = ws.route.clone() else {
            anyhow::bail!("purchase-demo: no thread on screen");
        };
        let (reply, _nobody) = async_channel::bounded(1);
        ws.handle_call(
            crate::ipc::Call {
                thread: id,
                method: trek_ipc::remote::CALL.into(),
                params: serde_json::json!({
                    "server": trek_core::payments::link::SERVER,
                    "name": "purchase_request",
                    "arguments": {
                        "merchant_name": "Trailhead Maps",
                        "merchant_url": "https://shop.example.com/checkout",
                        "amount": 2_450,
                        "currency": "usd",
                        "line_items": [
                            { "name": "Printed trail map", "unit_amount": 1_800, "quantity": 1 },
                            { "name": "Map case", "unit_amount": 650, "quantity": 1 }
                        ],
                        "why": "The printed map of the Ridge trail you asked me to order before Saturday.",
                    },
                }),
                reply,
            },
            cx,
        );
        Ok(())
    })
}

/// `shop-demo`: an agent puts together a checkout through Trek's Shop tools on the thread on
/// screen and asks for it to be opened, for its card. Shop is the stand-in of an isolated profile
/// (`TREK_SHOP_MCP_URL`, `fixtures/shop_stand_in.py`), never the real one: nothing is bought.
fn shop_demo(ws: &Entity<Workspace>, cx: &mut App) -> anyhow::Result<()> {
    use trek_core::payments::shop;
    if std::env::var(shop::TEST_ADDRESS_ENV).is_err() {
        anyhow::bail!("shop-demo: start Trek with {}", shop::TEST_ADDRESS_ENV);
    }
    let Route::Thread(id) = ws.read(cx).route.clone() else {
        anyhow::bail!("shop-demo: no thread on screen");
    };
    let ws = ws.clone();
    cx.spawn(async move |cx| {
        let call = |name: &str, arguments: serde_json::Value| {
            let (reply, answer) = async_channel::bounded(1);
            let call = crate::ipc::Call {
                thread: id.clone(),
                method: trek_ipc::remote::CALL.into(),
                params: serde_json::json!({
                    "server": shop::SERVER, "name": name, "arguments": arguments,
                }),
                reply,
            };
            (call, answer)
        };
        let (made, answer) = call(
            "create_checkout",
            serde_json::json!({
                "shop": "mugs.example",
                "items": [{ "id": "gid://shopify/ProductVariant/7", "quantity": 2 }],
            }),
        );
        ws.update(cx, |ws, cx| ws.handle_call(made, cx));
        let said = match answer.recv().await {
            Ok(crate::ipc::Reply::Done(Ok(v))) => v["content"][0]["text"].to_string(),
            Ok(crate::ipc::Reply::Done(Err(why))) => {
                tracing::warn!("shop-demo: no checkout: {why}");
                return;
            }
            _ => return,
        };
        // Its handle: `checkout:1`.
        let Some(handle) = said.match_indices("checkout:").find_map(|(at, _)| {
            let n: String = said[at + 9..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            (!n.is_empty()).then(|| format!("checkout:{n}"))
        }) else {
            return;
        };
        let (open, _nobody) = call(
            "checkout_handoff",
            serde_json::json!({
                "checkout": handle,
                "why": "The two blue mugs you asked me to find for under $30.",
            }),
        );
        ws.update(cx, |ws, cx| ws.handle_call(open, cx));
        // The card goes when nobody waits for its answer.
        cx.background_executor()
            .timer(std::time::Duration::from_secs(600))
            .await;
        drop(_nobody);
    })
    .detach();
    Ok(())
}

/// `privacy-demo card|card-yes|card-no|feedback|nokey|failed|sent`: the card asking about usage
/// data, which a capture run never puts up by itself, as someone new gets it or someone who said
/// yes or no to an earlier list, or the feedback sheet as a build with a PostHog key draws
/// it (`feedback`), one without (`nokey`), after a failed send, or once sent. Nothing is sent: a
/// capture run is a test profile.
fn privacy_demo(ws: &Entity<Workspace>, arg: &str, cx: &mut App) -> anyhow::Result<()> {
    use crate::feedback::Stage;
    use trek_telemetry::NotSent;
    let main = ws
        .read(cx)
        .main_window
        .ok_or_else(|| anyhow::anyhow!("no main window"))?;
    let ws = ws.clone();
    let arg = arg.trim().to_string();
    main.update(cx, |_, window, cx| match arg.as_str() {
        "" | "card" => {
            crate::privacy::open_card(window, cx);
            Ok(())
        }
        "card-yes" => {
            crate::privacy::open_card_for(trek_telemetry::Consent::Yes, window, cx);
            Ok(())
        }
        "card-no" => {
            crate::privacy::open_card_for(trek_telemetry::Consent::No, window, cx);
            Ok(())
        }
        "feedback" | "nokey" | "failed" | "sent" => {
            let sheet = crate::feedback::open(ws, window, cx);
            sheet.update(cx, |s, cx| {
                s.set_message(
                    "The sidebar froze after I opened a long thread.",
                    window,
                    cx,
                );
                s.destination = match arg.as_str() {
                    "nokey" => Err(NotSent::NoKey),
                    _ => Ok(trek_telemetry::config::DEFAULT_HOST
                        .trim_start_matches("https://")
                        .to_string()),
                };
                s.stage = match arg.as_str() {
                    "failed" => Stage::NotSent(NotSent::Failed("no connection".into())),
                    "sent" => Stage::Sent,
                    _ => Stage::Writing,
                };
                cx.notify();
            });
            Ok(())
        }
        _ => Err(anyhow::anyhow!(
            "privacy-demo card|totals|feedback|nokey|failed|sent"
        )),
    })?
}

/// `workers-demo <state>`: the thread on screen with made-up sub-agents and background work, for
/// the sidebar's card (`workspace::workers_demo::STATES`; `clear` takes them away).
fn workers_demo(ws: &Entity<Workspace>, arg: &str, cx: &mut App) -> anyhow::Result<()> {
    ws.update(cx, |ws, cx| {
        let Route::Thread(id) = ws.route.clone() else {
            anyhow::bail!("workers-demo: no thread on screen");
        };
        anyhow::ensure!(
            ws.workers_demo(&id, arg.trim(), cx),
            "workers-demo: unknown state {arg:?} ({})",
            crate::workspace::workers_demo::STATES.join("|")
        );
        Ok(())
    })
}

/// `resume-demo resuming|failed|offered|waiting`: the thread on screen's offer in that state, for
/// the states a mock turn passes through too fast to catch. In memory only.
fn resume_demo(ws: &Entity<Workspace>, arg: &str, cx: &mut App) -> anyhow::Result<()> {
    use crate::workspace::resume::{Offer, ResumeState};
    ws.update(cx, |ws, cx| {
        let Route::Thread(id) = ws.route.clone() else {
            anyhow::bail!("resume-demo: no thread on screen");
        };
        let (state, waiting) = match arg.trim() {
            "resuming" => (ResumeState::Resuming, false),
            "failed" => (
                ResumeState::Failed("Claude Code isn't signed in.".into()),
                false,
            ),
            "offered" => (ResumeState::Offered, false),
            "waiting" => (ResumeState::Offered, true),
            other => {
                anyhow::bail!(
                    "resume-demo: unknown state {other:?} (resuming|failed|offered|waiting)"
                )
            }
        };
        ws.interrupted.insert(
            id.clone(),
            Offer {
                turn: trek_core::interrupted::Interrupted {
                    thread: id,
                    waiting,
                    asked: waiting.then(|| "Bash npm publish --tag latest".to_string()),
                    at: ws.now(),
                    tries: 0,
                },
                state,
            },
        );
        cx.notify();
        Ok(())
    })
}

/// `compact-demo`: the thread on screen as if it were large, billed per token and left alone
/// long enough for its prompt cache to go: the composer's Compact chip, with no wait and no bill.
fn compact_demo(ws: &Entity<Workspace>, cx: &mut App) {
    ws.update(cx, |ws, cx| {
        let Some(id) = ws
            .thread_id_in(&crate::workspace::Scope::Main)
            .map(str::to_string)
        else {
            return;
        };
        let live = ws.live.entry(id).or_default();
        live.context = Some((124_000, 200_000));
        live.billing = Some(trek_agents::Billing::Metered);
        let later = 2 * 60 * 60 * 1_000;
        ws.clock = crate::workspace::Clock::new(move || trek_core::store::now_ms() + later);
        cx.notify();
    });
}

/// `limits-demo`: a plan's usage windows for the mock agent the isolated app runs threads on, as
/// Claude Code reports them, so the composer's context card has limits to draw (and hover) without
/// asking any real agent.
fn limits_demo(ws: &Entity<Workspace>, cx: &mut App) {
    use trek_agents::{AgentStatus, CommandKind, SlashCommand, UsageLimit};
    ws.update(cx, |ws, cx| {
        let now = ws.now();
        let limit = |label: &str, window: &str, percent: f32, hours: i64| UsageLimit {
            label: label.into(),
            percent,
            resets_at: Some(now + hours * 3_600_000 + 1_380_000),
            window: window.into(),
        };
        ws.agent_status.insert(
            trek_core::AgentId::Direct(trek_core::catalog::MOCK_PROVIDER.into()).key(),
            AgentStatus {
                plan: Some("Max".into()),
                logged_in: true,
                limits: vec![
                    limit("5-hour limit", "5h", 68., 2),
                    limit("Weekly limit", "7d", 24., 50),
                    limit("Weekly · Opus", "7d", 17., 50),
                    limit("Weekly · Sonnet", "7d", 7., 50),
                ],
                // A few skills, so the context card has their share to estimate too.
                commands: ["verify-trek", "trek-bug-finder", "emil-design-eng", "higs"]
                    .into_iter()
                    .map(|name| SlashCommand {
                        name: name.into(),
                        description: String::new(),
                        kind: CommandKind::Skill,
                    })
                    .collect(),
                ..Default::default()
            },
        );
        // Three servers for the MCP row's breakdown, and a context report plus a long
        // transcript for the card to divide up: messages the bulk, as a real thread has.
        if ws.settings.tools.mcp_servers.is_empty() {
            for name in ["Figma", "Linear", "GitHub"] {
                ws.settings
                    .tools
                    .mcp_servers
                    .push(trek_core::settings::McpServerConfig::stdio(
                        name,
                        "npx",
                        vec![format!("mcp-{name}")],
                    ));
            }
        }
        if let Some(id) = ws
            .thread_id_in(&crate::workspace::Scope::Main)
            .map(str::to_string)
        {
            let live = ws.live.entry(id).or_default();
            live.context = Some((120_400, 200_000));
            if live.items.is_empty() {
                for _ in 0..30 {
                    live.items.push(trek_core::store::Item::Assistant {
                        text: "The agent's answer, worked through step by step. ".repeat(200),
                    });
                }
            }
        }
        cx.notify();
    });
}

/// A manifest's `key` keystroke as this platform means it: `cmd`/`win`/`super` name the Mac's ⌘,
/// which Trek's bindings read as Ctrl off the Mac — gpui's `secondary` is exactly that mapping.
/// Anything else (a bare `ctrl-`, `shift-`, a key) passes through.
fn manifest_key(key: &str) -> String {
    let mut parts: Vec<&str> = key.split('-').collect();
    let modifiers = parts.len().saturating_sub(1);
    for part in parts.iter_mut().take(modifiers) {
        if matches!(part.to_ascii_lowercase().as_str(), "cmd" | "win" | "super") {
            *part = "secondary";
        }
    }
    parts.join("-")
}

/// `click|rclick|hover <id>`: the pointer on the one element on screen with that id, as events
/// dispatched to the window (no real input). The kit's lookup panics on a missing or ambiguous id,
/// so both are checked first.
fn pointer(window: &mut Window, verb: &str, id: &str, cx: &mut App) -> anyhow::Result<()> {
    use gpui_kit::test::TestWindowExt as _;
    anyhow::ensure!(
        !id.is_empty(),
        "{verb} needs an element id (see `elements`)"
    );
    POINTER_SCRIPTED.store(true, Ordering::Relaxed);
    window.render_frame(cx);
    // `open-terminal in split-pane-right`: the one inside that element, for a control drawn
    // more than once (each pane of a split has a composer of its own).
    let (id, scope) = match id.split_once(" in ") {
        Some((id, scope)) => (id.trim(), Some(element_id(scope.trim()))),
        None => (id, None),
    };
    let inside = |s: &gpui_kit::test::ElementSnapshot| {
        scope.as_ref().is_none_or(|scope| {
            let path = s.path();
            path[..path.len().saturating_sub(1)].contains(scope)
        })
    };
    // `tool-group#*`: the first element on screen whose id starts so, for a row whose index
    // depends on what came before it in the thread.
    let id = match id.strip_suffix('*') {
        Some(prefix) => gpui_kit::base::test_support::snapshots(window)
            .into_iter()
            .filter(|s| s.visible() && inside(s))
            .filter_map(|s| s.path().last().cloned())
            .find(|last| id_text(last).starts_with(prefix))
            .ok_or_else(|| anyhow::anyhow!("{verb}: nothing on screen starts with {prefix}"))?,
        None => element_id(id),
    };
    let found: Vec<_> = gpui_kit::base::test_support::snapshots(window)
        .into_iter()
        .filter(|s| s.path().last() == Some(&id) && inside(s))
        .collect();
    match found.as_slice() {
        [] if scope.is_some() => anyhow::bail!(
            "{verb}: nothing on screen is {} inside {}",
            id_text(&id),
            scope.as_ref().map(id_text).unwrap_or_default()
        ),
        [] => anyhow::bail!("{verb}: nothing on screen is {}", id_text(&id)),
        [one] if !one.visible() => {
            anyhow::bail!("{verb}: {} is hidden or scrolled away", id_text(&id))
        }
        [_] => {}
        many => anyhow::bail!(
            "{verb}: {} elements are {}; name one by an element it's inside, as `{verb} {} in \
             split-pane-right`: {:?}",
            many.len(),
            id_text(&id),
            id_text(&id),
            many.iter().map(|s| s.path().to_vec()).collect::<Vec<_>>()
        ),
    }
    match scope {
        Some(scope) => {
            let mut within = window.within(scope);
            match verb {
                "rclick" => within.right_click(id, cx),
                "hover" => within.hover(id, cx),
                _ => within.click(id, cx),
            }
        }
        None => match verb {
            "rclick" => window.right_click(id, cx),
            "hover" => window.hover(id, cx),
            _ => window.click(id, cx),
        },
    }
    Ok(())
}

/// `type <text>`: into the focused field as typed text, or into the main composer when no field
/// has the keyboard.
fn type_text(root: AnyView, window: &mut Window, text: &str, cx: &mut App) -> anyhow::Result<()> {
    let typed = window.focused(cx).is_some()
        && window.dispatch_keystroke(
            Keystroke {
                modifiers: Modifiers::default(),
                key: String::new(),
                key_char: Some(text.to_string()),
            },
            cx,
        );
    if typed {
        return Ok(());
    }
    // Typing the platform's way reached nothing (no focus, or no text field took the key): said
    // in the log, so a run checking that keys land isn't fooled by the fallback below.
    tracing::warn!(
        "shots type: no text input took the keys (anything focused: {}); put into the composer directly",
        window.focused(cx).is_some()
    );
    let view = root
        .downcast::<gpui_kit::component::Root>()
        .ok()
        .map(|r| r.read(cx).view().clone());
    let trek = view
        .and_then(|v| v.downcast::<crate::root::TrekWindow>().ok())
        .ok_or_else(|| anyhow::anyhow!("type: no Trek window"))?;
    let composer = trek.read(cx).composer.clone();
    composer.update(cx, |c, cx| {
        c.focus(window, cx);
        c.insert_text(text, window, cx);
    });
    Ok(())
}

/// `elements`: every visible element `click` can name, one per line, to `elements.txt` — its id,
/// then its role and label when it has them, then where it is.
fn elements(window: &mut Window, cx: &mut App) -> anyhow::Result<()> {
    use gpui_kit::test::TestWindowExt as _;
    window.render_frame(cx);
    let mut lines: Vec<String> = gpui_kit::base::test_support::snapshots(window)
        .into_iter()
        .filter(|s| s.visible())
        .filter_map(|s| {
            let id = id_text(s.path().last()?);
            let b = s.bounds();
            let role = s.role().map(|r| format!(" {r:?}")).unwrap_or_default();
            let label = s.label().map(|l| format!(" {l:?}")).unwrap_or_default();
            Some(format!(
                "{id}{role}{label} @ {:.0},{:.0} {:.0}×{:.0}",
                f32::from(b.origin.x),
                f32::from(b.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height)
            ))
        })
        .collect();
    lines.sort();
    let dir = std::env::var_os("TREK_SHOT_DIR")
        .ok_or_else(|| anyhow::anyhow!("elements: no TREK_SHOT_DIR"))?;
    std::fs::write(
        Path::new(&dir).join("elements.txt"),
        lines.join("\n") + "\n",
    )?;
    Ok(())
}

/// `run`, for tests: what `control usage-demo <state>` does.
#[cfg(any(test, feature = "test-support"))]
pub fn control_usage_demo(ws: &Entity<Workspace>, state: &str, cx: &mut App) -> anyhow::Result<()> {
    run(ws, "usage-demo", state, cx)
}

/// `card`, for tests: what `control approve|deny|answer` does.
#[cfg(any(test, feature = "test-support"))]
pub fn control_card(
    ws: &mut Workspace,
    verb: &str,
    arg: &str,
    cx: &mut Context<Workspace>,
) -> anyhow::Result<()> {
    card(ws, verb, arg, cx)
}

/// `approve`, `deny`, `answer <text|n>`: the thread on screen's waiting card, through what its
/// buttons call. `approve` allows a permission or starts a plan; `deny` is Deny, Keep planning or
/// Skip; `answer <n>` picks option n (from 1) of every question and sends, `answer <text>` is the
/// answer typed in the composer.
fn card(
    ws: &mut Workspace,
    verb: &str,
    arg: &str,
    cx: &mut Context<Workspace>,
) -> anyhow::Result<()> {
    use trek_agents::{Decision, Prompt};
    let id = ws
        .focused_thread()
        .map(str::to_string)
        .ok_or_else(|| anyhow::anyhow!("{verb}: no thread on screen"))?;
    let p = ws
        .live
        .get(&id)
        .and_then(|l| l.permissions.first())
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("{verb}: nothing is waiting on the thread"))?;
    match (verb, &p.prompt) {
        ("approve", None) => ws.respond(&id, &p.request_id, Decision::Allow, cx),
        ("approve", Some(Prompt::Plan(_))) => ws.approve_plan(&id, &p.request_id, cx),
        ("approve", Some(Prompt::Questions(_))) => {
            anyhow::bail!("approve: it's a question (answer <text|n>, or deny to skip)")
        }
        // A secret only ever goes in through its card, never a command: there's no yes to give.
        ("approve" | "answer", Some(Prompt::Secret { .. })) => {
            anyhow::bail!("{verb}: it's asking for a secret (type it in the card, or deny)")
        }
        // Nor is a server's question answered by anything but its card.
        ("approve" | "answer", Some(Prompt::Server(_))) => {
            anyhow::bail!("{verb}: a server asks the person (click its card, or deny)")
        }
        ("deny", _) => ws.respond(&id, &p.request_id, Decision::Deny, cx),
        ("answer", Some(Prompt::Questions(questions))) => {
            anyhow::ensure!(!arg.is_empty(), "answer needs <text> or an option number");
            match arg.parse::<usize>() {
                Ok(n) => {
                    let mut answers = vec![];
                    for (qi, q) in questions.iter().enumerate() {
                        let (label, _) = q.options.get(n.wrapping_sub(1)).ok_or_else(|| {
                            anyhow::anyhow!(
                                "answer {n}: “{}” has {} options",
                                q.question,
                                q.options.len()
                            )
                        })?;
                        if let Some(live) = ws.live.get_mut(&id) {
                            live.picks
                                .insert((p.request_id.clone(), qi), vec![label.clone()]);
                        }
                        answers.push((q.question.clone(), label.clone()));
                    }
                    ws.answer(&id, &p.request_id, answers, cx);
                }
                Err(_) => {
                    let scope = ws.focused_scope();
                    ws.send_in(&scope, arg.to_string(), vec![], cx);
                }
            }
        }
        ("answer", _) => anyhow::bail!(
            "answer: the thread is waiting on a {}, not a question (approve or deny)",
            if p.prompt.is_some() {
                "plan"
            } else {
                "permission"
            }
        ),
        _ => unreachable!(),
    }
    Ok(())
}

/// The see-through part of a frame is laid over `$TREK_SHOT_UNDER` (else a dusky gradient),
/// blurred once per (source, size) — recording calls [`save`] for every frame, so the 30-sigma
/// blur must not run per frame.
static UNDERLAY: LazyLock<Mutex<Option<Underlay>>> = LazyLock::new(|| Mutex::new(None));

struct Underlay {
    source: Option<PathBuf>,
    w: u32,
    h: u32,
    image: image::RgbaImage,
}

fn underlay(w: u32, h: u32) -> image::RgbaImage {
    let source = std::env::var_os("TREK_SHOT_UNDER").map(PathBuf::from);
    let mut cached = UNDERLAY.lock().unwrap();
    if let Some(u) = cached.as_ref() {
        if u.w == w && u.h == h && u.source == source {
            return u.image.clone();
        }
    }
    let raw = source
        .as_ref()
        .and_then(|p| image::open(p).ok())
        .map(|i| {
            image::imageops::resize(&i.to_rgba8(), w, h, image::imageops::FilterType::Triangle)
        })
        .unwrap_or_else(|| {
            image::RgbaImage::from_fn(w, h, |x, y| {
                let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
                image::Rgba([
                    (40. + 160. * fx) as u8,
                    (70. + 60. * fy) as u8,
                    (150. - 60. * fx) as u8,
                    255,
                ])
            })
        });
    let image = image::imageops::blur(&raw, 30.);
    *cached = Some(Underlay {
        source,
        w,
        h,
        image: image.clone(),
    });
    image
}

/// The window's last frame as an image. macOS and Windows draw the frame's scene again offscreen;
/// GPUI's renderer on Linux (wgpu) can't, so there it's the window's pixels as the X server has
/// them: what's on screen, the web views inside it included (as `trek-dev screenshot --real`
/// is on a Mac). A Wayland window can't be read from outside: run the capture build on X11.
fn frame_image(window: &Window) -> anyhow::Result<image::RgbaImage> {
    #[cfg(target_os = "linux")]
    {
        x11_window_image(window)
    }
    #[cfg(not(target_os = "linux"))]
    {
        window.render_to_image()
    }
}

#[cfg(target_os = "linux")]
fn x11_window_image(window: &Window) -> anyhow::Result<image::RgbaImage> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat};
    let id = match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xcb(h)) => h.window.get(),
        Ok(RawWindowHandle::Xlib(h)) => h.window as u32,
        _ => anyhow::bail!(
            "shot: Linux captures X11 windows only (start Trek with DISPLAY set and WAYLAND_DISPLAY unset)"
        ),
    };
    let (conn, _) = x11rb::connect(None)?;
    let geometry = conn.get_geometry(id)?.reply()?;
    let (w, h) = (u32::from(geometry.width), u32::from(geometry.height));
    let reply = conn
        .get_image(
            ImageFormat::Z_PIXMAP,
            id,
            0,
            0,
            geometry.width,
            geometry.height,
            !0,
        )?
        .reply()?;
    let setup = conn.setup();
    let bits = setup
        .pixmap_formats
        .iter()
        .find(|f| f.depth == reply.depth)
        .map(|f| f.bits_per_pixel)
        .unwrap_or(32);
    anyhow::ensure!(
        bits == 32 && setup.image_byte_order == x11rb::protocol::xproto::ImageOrder::LSB_FIRST,
        "shot: an X server with {bits}-bit pixels in another byte order"
    );
    // Little-endian 32-bit pixels: blue, green, red, then alpha (or padding at depth 24). What
    // shows on screen is opaque either way: X has no compositor here to blend it.
    let mut rgba = reply.data;
    anyhow::ensure!(rgba.len() >= (w * h * 4) as usize, "shot: a short image");
    rgba.truncate((w * h * 4) as usize);
    for px in rgba.chunks_exact_mut(4) {
        px.swap(0, 2);
        px[3] = 255;
    }
    image::RgbaImage::from_raw(w, h, rgba).ok_or_else(|| anyhow::anyhow!("shot: a bad image"))
}

/// Write `image`, with its see-through parts over the blurred `$TREK_SHOT_UNDER` (else a
/// dusky gradient), as the desktop would show through glass.
fn save(mut image: image::RgbaImage, path: &Path) -> anyhow::Result<()> {
    let (w, h) = image.dimensions();
    if image.pixels().any(|p| p[3] < 255) {
        let under = underlay(w, h);
        for (x, y, p) in image.enumerate_pixels_mut() {
            if p[3] == 255 {
                continue;
            }
            let a = p[3] as f32 / 255.;
            let u = under.get_pixel(x, y);
            for c in 0..3 {
                // The frame is premultiplied by alpha.
                p[c] = (p[c] as f32 + u[c] as f32 * (1. - a)).min(255.) as u8;
            }
            p[3] = 255;
        }
    }
    image.save(path)?;
    Ok(())
}
