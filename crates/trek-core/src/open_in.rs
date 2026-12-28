//! "Open in…" on Windows: which of Windows Terminal and the editors are installed, and how each is
//! started on a folder. (On a Mac the menu hands the app's name to `open -a`; this is the part
//! that has no such thing. The file manager needs no lookup: the system opens a folder itself.)
//!
//! Lookup is a pure function over three questions (the App Paths registry, the PATH, whether a
//! file exists) so a test answers them without a registry; `windows_targets` asks the real ones.

use crate::detect;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// What one entry of the menu starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum App {
    /// Windows Terminal, started in the folder with `-d`.
    Terminal(PathBuf),
    /// An editor that takes the folder as its argument.
    Editor(PathBuf),
}

/// One row of the menu, after the file manager's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub label: &'static str,
    pub app: App,
}

/// A program to start: the path and its arguments, each one argument (never a joined string).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

/// What to look for, for one program.
struct Spec {
    label: &'static str,
    /// Its name under `...\CurrentVersion\App Paths`, which is also the exe's own name.
    exe: &'static str,
    /// Its name on the PATH, without an extension (`PATHEXT` supplies it).
    command: &'static str,
    terminal: bool,
    /// Ask the PATH before App Paths. Windows Terminal's App Paths entry points inside
    /// `C:\Program Files\WindowsApps`, which only its execution alias on the PATH may start.
    path_first: bool,
}

/// The editor that was Cursor until its 3.36. Renamed, it kept its exe (`Cursor.exe`), its folder
/// and its `cursor` command, and added this one beside that: where it is, it's Grok Build.
const GROK_BUILD: &str = "Grok Build";
const GROK_BUILD_COMMAND: &str = "grok-build";

/// In the order the Mac's menu has them (after the file manager): Terminal, then Zed, Cursor, VS
/// Code and the JetBrains IDEs (JetBrains Toolbox puts a script for each on the PATH: `idea.cmd`),
/// then Visual Studio. Ghostty and Xcode are Mac programs.
const SPECS: [Spec; 12] = [
    Spec {
        label: "Windows Terminal",
        exe: "wt.exe",
        command: "wt",
        terminal: true,
        path_first: true,
    },
    Spec {
        label: "Zed",
        exe: "Zed.exe",
        command: "zed",
        terminal: false,
        path_first: false,
    },
    Spec {
        label: "Cursor",
        exe: "Cursor.exe",
        command: "cursor",
        terminal: false,
        path_first: false,
    },
    Spec {
        label: "VS Code",
        exe: "Code.exe",
        command: "code",
        terminal: false,
        path_first: false,
    },
    Spec {
        label: "IntelliJ IDEA",
        exe: "idea64.exe",
        command: "idea",
        terminal: false,
        path_first: false,
    },
    Spec {
        label: "PyCharm",
        exe: "pycharm64.exe",
        command: "pycharm",
        terminal: false,
        path_first: false,
    },
    Spec {
        label: "WebStorm",
        exe: "webstorm64.exe",
        command: "webstorm",
        terminal: false,
        path_first: false,
    },
    Spec {
        label: "Rider",
        exe: "rider64.exe",
        command: "rider",
        terminal: false,
        path_first: false,
    },
    Spec {
        label: "GoLand",
        exe: "goland64.exe",
        command: "goland",
        terminal: false,
        path_first: false,
    },
    Spec {
        label: "CLion",
        exe: "clion64.exe",
        command: "clion",
        terminal: false,
        path_first: false,
    },
    Spec {
        label: "RustRover",
        exe: "rustrover64.exe",
        command: "rustrover",
        terminal: false,
        path_first: false,
    },
    Spec {
        label: "Visual Studio",
        exe: "devenv.exe",
        command: "devenv",
        terminal: false,
        path_first: false,
    },
];

/// How many folders up from a `.cmd`'s own to look for the editor's exe: VS Code's `code.cmd` is in
/// `<root>\bin`, Cursor's in `<root>\resources\app\bin`.
const ROOT_SEARCH: usize = 4;

/// The Mac's Open in apps after the file manager, in its menu's order: the label and the app's name
/// for `open -a`. One list for every Open in menu.
pub const MAC_APPS: &[(&str, &str)] = &[
    ("Terminal", "Terminal"),
    ("Ghostty", "Ghostty"),
    ("Zed", "Zed"),
    ("Grok Build", "Grok Build"),
    // Until it's renamed on this Mac too (`mac_apps_with`).
    ("Cursor", "Cursor"),
    ("VS Code", "Visual Studio Code"),
    ("IntelliJ IDEA", "IntelliJ IDEA"),
    ("PyCharm", "PyCharm"),
    ("WebStorm", "WebStorm"),
    ("Rider", "Rider"),
    ("GoLand", "GoLand"),
    ("CLion", "CLion"),
    ("RustRover", "RustRover"),
    ("Xcode", "Xcode"),
];

/// Those of `MAC_APPS` this Mac has: Terminal always (it comes with macOS), the rest when installed.
/// As last found (`Kept`); Terminal alone until the first look is done.
pub fn mac_apps() -> Vec<(&'static str, &'static str)> {
    MAC_KEPT.get(find_mac_apps).unwrap_or_else(|| {
        let terminal = MAC_APPS.iter().copied().filter(|(_, a)| *a == "Terminal");
        terminal.collect()
    })
}

static MAC_KEPT: Kept<Vec<(&'static str, &'static str)>> = Kept::new();

fn find_mac_apps() -> Vec<(&'static str, &'static str)> {
    looked();
    mac_apps_with(&crate::paths::home(), |p| p.exists())
}

/// `mac_apps` with the home folder and the lookup given. The editor that was Cursor updates in
/// place, so a `Cursor.app` may hold Grok Build: it's called what it calls itself, unless a
/// `Grok Build.app` is there too and the two have to be told apart.
fn mac_apps_with(home: &Path, exists: impl Fn(&Path) -> bool) -> Vec<(&'static str, &'static str)> {
    let mut out: Vec<(&'static str, &'static str)> = vec![];
    for (label, app) in MAC_APPS.iter().copied() {
        if app != "Terminal" && !mac_app_installed_in(app, home, &exists) {
            continue;
        }
        let renamed = app == "Cursor"
            && out.iter().all(|(l, _)| *l != GROK_BUILD)
            && mac_bundles(app, home)
                .iter()
                .find(|p| exists(p))
                .is_some_and(|p| {
                    exists(
                        &p.join("Contents/Resources/app/bin")
                            .join(GROK_BUILD_COMMAND),
                    )
                });
        out.push((if renamed { GROK_BUILD } else { label }, app));
    }
    out
}

/// Find this machine's Open in programs now, on the caller's thread, and keep them for the menus
/// and the hub (Trek does it at launch, off the UI thread). Linux's are the app's to find.
pub fn warm() {
    if cfg!(windows) {
        WINDOWS_KEPT.look(find_windows_targets);
    } else if cfg!(target_os = "macos") {
        MAC_KEPT.look(find_mac_apps);
    }
}

/// How many times this thread has looked for the Open in programs (`warm`): a test holds a window's
/// frames to none. A look again once an answer is old happens on a thread of its own.
pub fn lookups_on_this_thread() -> usize {
    LOOKED.with(std::cell::Cell::get)
}

thread_local! {
    static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Count a look for the Open in programs on this thread (`lookups_on_this_thread`).
pub fn looked() {
    LOOKED.with(|n| n.set(n.get() + 1));
}

/// How long a lookup's answer is used before it's looked for again.
const KEEP_FOR: std::time::Duration = std::time::Duration::from_secs(60);

/// A lookup's answer, kept. The Open in menus are drawn with their window, the hub's on every frame
/// while it's pinned open, and finding the programs reads the registry and searches the PATH for a
/// dozen of them on Windows, thousands of file checks with a long PATH (it was most of each frame's
/// time, and typing and scrolling waited on it), looks for each app's bundle on a Mac, or searches
/// the PATH on Linux, where one slow folder (a network's, Windows' own under WSL) held the window
/// still for seconds. So an ask never looks and never waits: before the first look is done (`look`)
/// it has no answer. One older than `KEEP_FOR` is used while it's looked for again on a thread of
/// its own, so a program installed meanwhile shows within a minute.
pub struct Kept<T> {
    found: std::sync::Mutex<Option<(std::time::Instant, T)>>,
    looking: std::sync::atomic::AtomicBool,
}

impl<T: Clone + Send + 'static> Kept<T> {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Self {
            found: std::sync::Mutex::new(None),
            looking: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// What was last found; `None` before the first `look` is done.
    pub fn get(&'static self, find: fn() -> T) -> Option<T> {
        let found = self.found.lock().unwrap_or_else(|e| e.into_inner());
        let (at, value) = found.as_ref()?;
        if at.elapsed() > KEEP_FOR {
            self.look_again(find);
        }
        Some(value.clone())
    }

    /// `find` now, on the caller's thread, and keep what it says.
    pub fn look(&self, find: fn() -> T) {
        self.keep(find());
    }

    /// `find` on a thread of its own, unless it's already being looked for.
    fn look_again(&'static self, find: fn() -> T) {
        use std::sync::atomic::Ordering;
        if self.looking.swap(true, Ordering::AcqRel) {
            return;
        }
        std::thread::spawn(move || {
            self.keep(find());
            self.looking.store(false, Ordering::Release);
        });
    }

    fn keep(&self, value: T) {
        *self.found.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((std::time::Instant::now(), value));
    }
}

/// Whether the Mac app `name` (`Zed`, `Visual Studio Code`) is installed where `open -a` finds
/// one: /Applications, or the user's own ~/Applications (JetBrains Toolbox puts its IDEs there,
/// and an app dragged in without an administrator's password goes there too).
pub fn mac_app_installed(name: &str) -> bool {
    mac_app_installed_in(name, &crate::paths::home(), |p| p.exists())
}

/// `mac_app_installed` with the home folder and the lookup given, for tests on either platform.
pub fn mac_app_installed_in(name: &str, home: &Path, exists: impl Fn(&Path) -> bool) -> bool {
    mac_bundles(name, home).iter().any(|p| exists(p))
}

/// Where the Mac app `name` may be.
fn mac_bundles(name: &str, home: &Path) -> [PathBuf; 2] {
    let bundle = format!("{name}.app");
    [
        Path::new("/Applications").join(&bundle),
        home.join("Applications").join(&bundle),
    ]
}

/// The menu's rows for this machine (after the file manager's): each program found, as
/// `windows_targets_with` answers them from the machine's registry and PATH. As last found
/// (`Kept`); none until the first look is done.
pub fn windows_targets() -> Vec<Target> {
    WINDOWS_KEPT.get(find_windows_targets).unwrap_or_default()
}

static WINDOWS_KEPT: Kept<Vec<Target>> = Kept::new();

fn find_windows_targets() -> Vec<Target> {
    looked();
    windows_targets_with(
        app_path,
        |name| detect::which_in(detect::login_path(), name),
        |p| p.is_file(),
    )
}

/// `windows_targets` with the three lookups given: `app_path` a program's registered path (App
/// Paths) from its exe name, `on_path` a command's place on the PATH, `exists` whether a file is
/// there. A registered path whose file is gone (an uninstalled editor leaves its entry behind) is
/// as good as none. A program found as a `.cmd` shim is started through the exe beside it when
/// there is one: `code.cmd` runs through cmd.exe, which makes every argument a hazard.
pub fn windows_targets_with(
    app_path: impl Fn(&str) -> Option<PathBuf>,
    on_path: impl Fn(&str) -> Option<PathBuf>,
    exists: impl Fn(&Path) -> bool,
) -> Vec<Target> {
    let registered = |spec: &Spec| app_path(spec.exe).filter(|p| exists(p));
    let mut out = vec![];
    for spec in &SPECS {
        let found = if spec.path_first {
            on_path(spec.command).or_else(|| registered(spec))
        } else {
            registered(spec).or_else(|| on_path(spec.command))
        };
        let Some(found) = found else { continue };
        let program = if is_batch(&found) {
            exe_beside(&found, spec.exe, &exists).unwrap_or(found)
        } else {
            found
        };
        let renamed = spec.label == "Cursor"
            && program.parent().is_some_and(|root| {
                let command = format!("{GROK_BUILD_COMMAND}.cmd");
                exists(&root.join("resources").join("app").join("bin").join(command))
            });
        out.push(Target {
            label: if renamed { GROK_BUILD } else { spec.label },
            app: if spec.terminal {
                App::Terminal(program)
            } else {
                App::Editor(program)
            },
        });
    }
    out
}

/// A `.cmd` or `.bat`, which Windows starts through cmd.exe.
fn is_batch(program: &Path) -> bool {
    program
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
}

/// `exe` in the folder of `shim` or one of the few above it.
fn exe_beside(shim: &Path, exe: &str, exists: &impl Fn(&Path) -> bool) -> Option<PathBuf> {
    shim.parent()?
        .ancestors()
        .take(ROOT_SEARCH)
        .map(|dir| dir.join(exe))
        .find(|p| exists(p))
}

impl Target {
    /// What to start to open `folder` with this; `None` for one that isn't an absolute path (a
    /// name that began with `-` would be taken for an option).
    pub fn launch(&self, folder: &Path) -> Option<Launch> {
        if !folder.is_absolute() {
            return None;
        }
        Some(match &self.app {
            App::Terminal(program) => Launch {
                program: program.clone(),
                args: vec!["-d".into(), folder.into()],
            },
            App::Editor(program) => Launch {
                program: program.clone(),
                args: vec![folder.into()],
            },
        })
    }
}

/// Start `launch` and leave it running: no console window, no input, and nothing waited for.
pub fn spawn(launch: &Launch) -> std::io::Result<()> {
    if let Some(problem) = detect::batch_args_problem(&launch.program, &launch.args) {
        return Err(std::io::Error::other(problem));
    }
    let mut command = crate::procs::command(&launch.program);
    command
        .args(&launch.args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    // Reaped when it exits, so a long-lived editor doesn't leave a zombie on the Mac or Linux.
    let mut child = command.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// `exe`'s registered path: the default value of `...\CurrentVersion\App Paths\<exe>`, the user's
/// before the machine's, as the shell looks.
#[cfg(windows)]
fn app_path(exe: &str) -> Option<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
    let key = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{exe}");
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .find_map(|hive| {
            let raw: String = winreg::RegKey::predef(hive)
                .open_subkey_with_flags(&key, KEY_READ)
                .ok()?
                .get_value("")
                .ok()?;
            registered_value(&raw)
        })
}

#[cfg(not(windows))]
fn app_path(_: &str) -> Option<PathBuf> {
    None
}

/// The path an App Paths value names: it may be quoted, and may hold `%VAR%`s.
#[cfg(any(windows, test))]
fn registered_value(raw: &str) -> Option<PathBuf> {
    let value = detect::expand_env_refs(raw.trim().trim_matches('"'), |name| {
        std::env::var(name).ok()
    });
    (!value.is_empty()).then(|| PathBuf::from(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    /// An ask before the first look is done has no answer and doesn't look itself: a window drawn
    /// then never waits for a slow PATH.
    #[test]
    fn an_ask_before_the_first_answer_neither_looks_nor_waits() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        fn find() -> usize {
            CALLS.fetch_add(1, Ordering::SeqCst) + 1
        }
        static KEPT: Kept<usize> = Kept::new();
        for _ in 0..3 {
            assert_eq!(KEPT.get(find), None);
        }
        assert_eq!(CALLS.load(Ordering::SeqCst), 0, "no ask looked");
        // The first look, slow and on a thread of its own: an ask meanwhile isn't held by it.
        static LET_GO: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let held = LET_GO.lock().unwrap();
        let look = std::thread::spawn(|| {
            KEPT.look(|| {
                drop(LET_GO.lock());
                find()
            })
        });
        assert_eq!(KEPT.get(find), None, "still looking");
        drop(held);
        look.join().unwrap();
        assert_eq!(KEPT.get(find), Some(1));
        assert_eq!(CALLS.load(Ordering::SeqCst), 1);
    }

    /// The programs are looked for once, and the answer used from then on; once it's old it's still
    /// used while they're looked for again off the caller's thread, once.
    #[test]
    fn a_lookup_is_kept_and_looked_for_again_once_old() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::{Duration, Instant};
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        fn find() -> usize {
            CALLS.fetch_add(1, Ordering::SeqCst) + 1
        }
        static KEPT: Kept<usize> = Kept::new();
        KEPT.look(find);
        assert_eq!(KEPT.get(find), Some(1));
        assert_eq!(KEPT.get(find), Some(1), "kept");
        assert_eq!(CALLS.load(Ordering::SeqCst), 1);
        let Some(long_ago) = Instant::now().checked_sub(KEEP_FOR * 2) else {
            return;
        };
        *KEPT.found.lock().unwrap() = Some((long_ago, 1));
        assert_eq!(
            KEPT.get(find),
            Some(1),
            "the old answer, while it's looked for again"
        );
        let deadline = Instant::now() + Duration::from_secs(10);
        while KEPT.get(find) != Some(2) {
            assert!(Instant::now() < deadline, "looked for again");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(CALLS.load(Ordering::SeqCst), 2, "once");
    }

    #[test]
    fn a_mac_app_is_found_in_either_applications_folder() {
        let home = Path::new("/Users/me");
        let there = |found: &'static [&'static str]| {
            move |p: &Path| found.iter().any(|f| Path::new(f) == p)
        };
        assert!(mac_app_installed_in(
            "Zed",
            home,
            there(&["/Applications/Zed.app"])
        ));
        // JetBrains Toolbox, or an app dragged in without an administrator.
        assert!(mac_app_installed_in(
            "IntelliJ IDEA",
            home,
            there(&["/Users/me/Applications/IntelliJ IDEA.app"])
        ));
        assert!(!mac_app_installed_in(
            "Cursor",
            home,
            there(&["/Applications/Zed.app"])
        ));
    }

    /// A machine: its registered programs (by exe name), its PATH commands, and the files that exist.
    #[derive(Default)]
    struct Machine {
        registered: HashMap<&'static str, &'static str>,
        path: HashMap<&'static str, &'static str>,
        files: HashSet<&'static str>,
    }

    impl Machine {
        fn targets(&self) -> Vec<(&'static str, App)> {
            let found = windows_targets_with(
                |exe| self.registered.get(exe).map(PathBuf::from),
                |name| self.path.get(name).map(PathBuf::from),
                |p| self.files.iter().any(|f| Path::new(f) == p),
            );
            found.into_iter().map(|t| (t.label, t.app)).collect()
        }
    }

    fn labels(targets: &[(&'static str, App)]) -> Vec<&'static str> {
        targets.iter().map(|(label, _)| *label).collect()
    }

    #[test]
    fn a_bare_machine_offers_nothing() {
        assert_eq!(Machine::default().targets(), []);
    }

    #[test]
    fn what_is_installed_is_listed_in_the_order_of_the_mac_menu() {
        let m = Machine {
            registered: HashMap::from([
                ("Code.exe", "C:/vs/Code.exe"),
                ("Cursor.exe", "C:/cur/Cursor.exe"),
            ]),
            path: HashMap::from([("zed", "C:/zed/zed.exe"), ("wt", "C:/apps/wt.exe")]),
            files: HashSet::from(["C:/vs/Code.exe", "C:/cur/Cursor.exe"]),
        };
        let got = m.targets();
        assert_eq!(
            labels(&got),
            ["Windows Terminal", "Zed", "Cursor", "VS Code"]
        );
        assert_eq!(got[0].1, App::Terminal("C:/apps/wt.exe".into()));
        assert_eq!(got[1].1, App::Editor("C:/zed/zed.exe".into()));
        assert_eq!(got[3].1, App::Editor("C:/vs/Code.exe".into()));
    }

    /// JetBrains Toolbox's scripts on the PATH (`idea.cmd`, kept: there's no exe near them) and
    /// Visual Studio from App Paths come after VS Code, as on the Mac's menu.
    #[test]
    fn the_jetbrains_ides_and_visual_studio_are_offered() {
        let toolbox = "C:/Users/me/AppData/Local/JetBrains/Toolbox/scripts";
        let m = Machine {
            registered: HashMap::from([(
                "devenv.exe",
                "C:/Program Files/Microsoft Visual Studio/2022/Community/Common7/IDE/devenv.exe",
            )]),
            path: HashMap::from([
                ("code", "C:/vs/Code.exe"),
                (
                    "idea",
                    "C:/Users/me/AppData/Local/JetBrains/Toolbox/scripts/idea.cmd",
                ),
                (
                    "rider",
                    "C:/Users/me/AppData/Local/JetBrains/Toolbox/scripts/rider.cmd",
                ),
            ]),
            files: HashSet::from([
                "C:/Program Files/Microsoft Visual Studio/2022/Community/Common7/IDE/devenv.exe",
            ]),
        };
        let got = m.targets();
        assert_eq!(
            labels(&got),
            ["VS Code", "IntelliJ IDEA", "Rider", "Visual Studio"]
        );
        assert_eq!(
            got[1].1,
            App::Editor(PathBuf::from(format!("{toolbox}/idea.cmd")))
        );
        // The Mac's list has them too, in the same order, and Terminal is always offered.
        let mac: Vec<_> = MAC_APPS.iter().map(|(label, _)| *label).collect();
        let at = |l: &str| mac.iter().position(|m| *m == l).unwrap();
        assert!(at("VS Code") < at("IntelliJ IDEA") && at("RustRover") < at("Xcode"));
    }

    #[test]
    fn only_what_is_installed_appears() {
        let m = Machine {
            path: HashMap::from([("code", "C:/vs/Code.exe")]),
            ..Machine::default()
        };
        assert_eq!(labels(&m.targets()), ["VS Code"]);
    }

    #[test]
    fn the_registered_path_is_asked_before_the_path_for_an_editor() {
        let m = Machine {
            registered: HashMap::from([("Code.exe", "C:/system/Code.exe")]),
            path: HashMap::from([("code", "C:/other/Code.exe")]),
            files: HashSet::from(["C:/system/Code.exe"]),
        };
        assert_eq!(m.targets()[0].1, App::Editor("C:/system/Code.exe".into()));
    }

    #[test]
    fn a_registered_path_whose_file_is_gone_falls_back_to_the_path() {
        // An uninstalled editor leaves its App Paths entry behind.
        let m = Machine {
            registered: HashMap::from([("Cursor.exe", "C:/gone/Cursor.exe")]),
            ..Machine::default()
        };
        assert_eq!(m.targets(), [], "nothing is found");
        let m = Machine {
            path: HashMap::from([("cursor", "C:/cur/Cursor.exe")]),
            ..m
        };
        assert_eq!(m.targets()[0].1, App::Editor("C:/cur/Cursor.exe".into()));
    }

    #[test]
    fn windows_terminal_is_started_through_its_alias_not_its_package_folder() {
        // App Paths names the file inside WindowsApps, which a program that isn't packaged may not start.
        let package = "C:/Program Files/WindowsApps/Microsoft.WindowsTerminal_1/wt.exe";
        let alias = "C:/Users/me/AppData/Local/Microsoft/WindowsApps/wt.exe";
        let m = Machine {
            registered: HashMap::from([("wt.exe", package)]),
            path: HashMap::from([("wt", alias)]),
            files: HashSet::from([package]),
        };
        assert_eq!(m.targets()[0].1, App::Terminal(alias.into()));
        // With no alias on the PATH, the registered one is better than nothing.
        let m = Machine {
            path: HashMap::new(),
            ..m
        };
        assert_eq!(m.targets()[0].1, App::Terminal(package.into()));
    }

    #[test]
    fn a_cmd_shim_is_started_through_the_exe_beside_it() {
        let m = Machine {
            path: HashMap::from([
                ("code", "C:/vs/bin/code.cmd"),
                ("cursor", "C:/cur/resources/app/bin/cursor.cmd"),
            ]),
            files: HashSet::from(["C:/vs/Code.exe", "C:/cur/Cursor.exe"]),
            ..Machine::default()
        };
        let got = m.targets();
        assert_eq!(got[0], ("Cursor", App::Editor("C:/cur/Cursor.exe".into())));
        assert_eq!(got[1], ("VS Code", App::Editor("C:/vs/Code.exe".into())));
    }

    /// Cursor's editor is Grok Build now, in the same `Cursor.exe`: one row, with the name of the
    /// one that's installed.
    #[test]
    fn the_editor_that_was_cursor_has_the_name_of_the_one_installed() {
        let old = Machine {
            registered: HashMap::from([("Cursor.exe", "C:/cur/Cursor.exe")]),
            files: HashSet::from(["C:/cur/Cursor.exe"]),
            ..Machine::default()
        };
        assert_eq!(labels(&old.targets()), ["Cursor"]);
        let new = Machine {
            files: HashSet::from([
                "C:/cur/Cursor.exe",
                "C:/cur/resources/app/bin/grok-build.cmd",
            ]),
            ..old
        };
        let app = App::Editor("C:/cur/Cursor.exe".into());
        assert_eq!(new.targets(), [("Grok Build", app)]);
    }

    #[test]
    fn a_mac_shows_the_editor_that_was_cursor_by_its_own_name() {
        let home = Path::new("/Users/me");
        let apps = |there: &[&str]| {
            let mut found = mac_apps_with(home, |p| there.iter().any(|f| Path::new(f) == p));
            assert_eq!(found.remove(0), ("Terminal", "Terminal"));
            found
        };
        let (old, new) = ("/Applications/Cursor.app", "/Applications/Grok Build.app");
        let updated = "/Applications/Cursor.app/Contents/Resources/app/bin/grok-build";
        assert_eq!(apps(&[old]), [("Cursor", "Cursor")]);
        assert_eq!(apps(&[new]), [("Grok Build", "Grok Build")]);
        // Updated in place: opened by its file's name, shown by its own.
        assert_eq!(apps(&[old, updated]), [("Grok Build", "Cursor")]);
        let both = [("Grok Build", "Grok Build"), ("Cursor", "Cursor")];
        assert_eq!(apps(&[old, new]), both);
        assert_eq!(apps(&[old, updated, new]), both);
    }

    #[test]
    fn a_cmd_shim_with_no_exe_near_it_is_kept() {
        let m = Machine {
            path: HashMap::from([("code", "C:/vs/bin/CODE.CMD")]),
            ..Machine::default()
        };
        assert_eq!(m.targets()[0].1, App::Editor("C:/vs/bin/CODE.CMD".into()));
    }

    #[test]
    fn a_folder_goes_to_each_program_as_one_argument() {
        let folder = Path::new(if cfg!(windows) {
            r"C:\My Projects\a;b"
        } else {
            "/My Projects/a;b"
        });
        let term = Target {
            label: "Windows Terminal",
            app: App::Terminal("wt.exe".into()),
        };
        let edit = Target {
            label: "VS Code",
            app: App::Editor("Code.exe".into()),
        };
        assert_eq!(
            term.launch(folder),
            Some(Launch {
                program: "wt.exe".into(),
                args: vec!["-d".into(), folder.into()]
            })
        );
        assert_eq!(
            edit.launch(folder),
            Some(Launch {
                program: "Code.exe".into(),
                args: vec![folder.into()]
            })
        );
    }

    #[test]
    fn a_folder_that_could_be_an_option_is_refused() {
        let edit = Target {
            label: "VS Code",
            app: App::Editor("Code.exe".into()),
        };
        assert_eq!(edit.launch(Path::new("--remote=evil")), None);
        assert_eq!(edit.launch(Path::new("relative")), None);
    }

    #[test]
    fn an_app_paths_value_may_be_quoted_or_name_an_environment_variable() {
        assert_eq!(
            registered_value(r#""C:/vs/Code.exe""#),
            Some("C:/vs/Code.exe".into())
        );
        assert_eq!(
            registered_value("  C:/vs/Code.exe "),
            Some("C:/vs/Code.exe".into())
        );
        assert_eq!(registered_value(""), None);
        assert_eq!(registered_value(r#""""#), None);
        // A reference to a variable that isn't set stays as written.
        assert_eq!(
            registered_value("%TREK_OPEN_IN_NOT_SET%/Code.exe"),
            Some("%TREK_OPEN_IN_NOT_SET%/Code.exe".into())
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_program_that_is_not_there_does_not_start() {
        let launch = Launch {
            program: PathBuf::from(r"C:\definitely\not\here\editor.exe"),
            args: vec![],
        };
        assert!(spawn(&launch).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn a_batch_script_that_cannot_take_the_folder_is_refused_before_it_starts() {
        let launch = Launch {
            program: PathBuf::from(r"C:\x\code.cmd"),
            args: vec!["a\nb".into()],
        };
        let err = spawn(&launch).unwrap_err();
        assert!(err.to_string().contains("line break"), "{err}");
    }

    #[cfg(windows)]
    #[test]
    fn this_machines_rows_are_each_listed_once() {
        warm();
        let targets = windows_targets();
        let mut seen = HashSet::new();
        assert!(
            targets.iter().all(|t| seen.insert(t.label)),
            "each row once: {targets:?}"
        );
    }
}
