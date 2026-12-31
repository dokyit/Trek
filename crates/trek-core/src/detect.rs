//! Finds agents and model servers already on this machine.

use crate::catalog::{ACP_AGENTS, DIRECT_PROVIDERS};
use crate::types::AgentId;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;
use trek_i18n::{Said, said};

#[derive(Debug, Clone, PartialEq)]
pub enum Availability {
    Ready,
    NotInstalled,
    /// Installed but the vendor CLI reports no login.
    NeedsLogin,
    /// Local server not running.
    Offline,
}

#[derive(Debug, Clone)]
pub struct DetectedAgent {
    pub agent: AgentId,
    pub name: String,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
    pub availability: Availability,
    /// For local servers: models found.
    pub models: Vec<String>,
    pub install_hint: Option<String>,
}

/// How long the login shell gets to say its PATH: a slow or stuck rc file mustn't hold up every
/// agent start (and the UI thread waiting on it).
#[cfg(unix)]
const LOGIN_SHELL_TIMEOUT: Duration = Duration::from_secs(4);

/// The PATH child processes get, as a string in the platform's own format (`:`-separated on Unix,
/// `;` on Windows). Apps launched from Finder or the Start menu get a minimal PATH, so this is
/// what the user's terminal would have (see `base_path`) plus the folders agent CLIs install into
/// (see `extra_dirs`), the folder Trek downloads ffmpeg and yt-dlp into (`media_tools::dir`), and
/// last the folder of the Node.js Trek installs for npm-only agents (`node::bin_dir`, where their
/// commands land too), worked out once.
pub fn login_path() -> &'static str {
    static PATH: OnceLock<String> = OnceLock::new();
    PATH.get_or_init(|| whole_path(base_path().as_deref()))
}

/// `login_path` as it would be worked out now, for a terminal: on Windows the registry is read
/// again, so a program installed since launch (winget puts its folder on the user's Path) runs by
/// name without restarting Trek. Elsewhere it's `login_path`, asked of the login shell once.
pub fn login_path_now() -> String {
    if cfg!(windows) {
        whole_path(base_path().as_deref())
    } else {
        login_path().to_string()
    }
}

/// `base` with every folder of `login_path`'s own after it.
fn whole_path(base: Option<&str>) -> String {
    let path = compose_path(base, &crate::paths::home());
    // The tools Trek downloaded (ffmpeg, yt-dlp), then its own Node.js, which stays last.
    with_last(
        &with_last(&path, &crate::media_tools::dir()),
        &crate::node::bin_dir(),
    )
}

/// `path` (a PATH string) with `dir` added at the end, unless it's on it already.
fn with_last(path: &str, dir: &Path) -> String {
    let mut parts: Vec<PathBuf> = std::env::split_paths(path).collect();
    if !parts.iter().any(|p| dedup_key(p) == dedup_key(dir)) {
        parts.push(dir.to_path_buf());
    }
    std::env::join_paths(parts)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.to_string())
}

/// PATH as a login shell sees it: ask the user's shell once (giving up after a few seconds, then
/// `$PATH`).
#[cfg(unix)]
fn base_path() -> Option<String> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    shell_output(
        crate::procs::command(shell).args(["-ilc", "printf %s \"$PATH\""]),
        LOGIN_SHELL_TIMEOUT,
    )
    .and_then(|o| String::from_utf8(o).ok())
    .map(|s| s.lines().last().unwrap_or_default().to_string())
    .filter(|s| !s.is_empty())
    .or_else(|| std::env::var("PATH").ok())
}

/// Windows has no login shell. A GUI app gets the PATH of whatever started it, which can be older
/// than the user's settings, so add what a fresh terminal would have: the machine PATH, then the
/// user's, from the registry. Trek's own PATH stays first. A failure just leaves those out.
#[cfg(windows)]
fn base_path() -> Option<String> {
    let process = std::env::var("PATH").ok();
    let registry = [registry_path(true), registry_path(false)];
    Some(
        process
            .into_iter()
            .chain(registry.into_iter().flatten())
            .collect::<Vec<_>>()
            .join(";"),
    )
}

/// The `Path` value of the machine's or the user's environment, with its `%VAR%`s expanded.
#[cfg(windows)]
fn registry_path(machine: bool) -> Option<String> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
    let (hive, key) = if machine {
        (
            HKEY_LOCAL_MACHINE,
            r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
        )
    } else {
        (HKEY_CURRENT_USER, "Environment")
    };
    let raw: String = winreg::RegKey::predef(hive)
        .open_subkey_with_flags(key, KEY_READ)
        .ok()?
        .get_value("Path")
        .ok()?;
    Some(expand_env_refs(&raw, |name| std::env::var(name).ok()))
}

/// `value` with each `%NAME%` that `lookup` knows replaced (what a `REG_EXPAND_SZ` value means);
/// the rest, a lone `%` included, is left as written.
#[cfg(any(windows, test))]
pub(crate) fn expand_env_refs(value: &str, lookup: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(open) = rest.find('%') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let known = after
            .find('%')
            .filter(|&len| len > 0)
            .and_then(|len| Some((lookup(&after[..len])?, len)));
        match known {
            Some((found, len)) => {
                out.push_str(&found);
                rest = &after[len + 1..];
            }
            // Not a reference: keep this `%`; the next one may open a real reference.
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Folders agent CLIs install into that a minimal PATH lacks.
#[cfg(unix)]
fn extra_dirs(home: &Path) -> Vec<PathBuf> {
    let relative = [
        ".local/bin",
        ".bun/bin",
        ".cargo/bin",
        ".npm-global/bin",
        ".opencode/bin",
        ".factory/bin",
        // Kimi Code's installer (`code.kimi.com/kimi-code/install.sh`).
        ".kimi-code/bin",
    ];
    let absolute = ["/opt/homebrew/bin", "/usr/local/bin"];
    relative
        .iter()
        .map(|d| home.join(d))
        .chain(absolute.iter().map(PathBuf::from))
        .collect()
}

#[cfg(windows)]
fn extra_dirs(home: &Path) -> Vec<PathBuf> {
    windows_dirs(home, |name| std::env::var_os(name))
}

/// Windows' install folders, `var` reading the environment. Where a tool names its folder with a
/// variable of its own (`SCOOP`, `PNPM_HOME`, `VOLTA_HOME`, `NVM_SYMLINK`, ...), that comes first;
/// its default otherwise. A variable that isn't an absolute path is ignored.
///
/// Vendors' own installers come first, then the package managers whose shims are `.exe`s, then
/// Node's, whose are `.cmd`s: when a CLI is in more than one and neither is on the PATH, the one
/// that takes its arguments without cmd.exe is found (`claude.exe` from Claude's installer before
/// npm's `claude.cmd`; see `which`).
#[cfg(windows)]
const WINGET_SOURCE: &str = "Microsoft.Winget.Source_8wekyb3d8bbwe";

#[cfg(windows)]
fn windows_dirs(home: &Path, var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Vec<PathBuf> {
    let dir = |name: &str| var(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let local = dir("LOCALAPPDATA").unwrap_or_else(|| home.join(r"AppData\Local"));
    let roaming = dir("APPDATA").unwrap_or_else(|| home.join(r"AppData\Roaming"));
    let program_data = dir("ProgramData").unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    let program_files = dir("ProgramFiles").unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
    let mut dirs: Vec<PathBuf> = [
        r".local\bin",
        r".bun\bin",
        r".cargo\bin",
        r".opencode\bin",
        r".factory\bin",
        r".kimi-code\bin",
        // Grok Build's (`irm https://x.ai/cli/unified/install.ps1 | iex`), which only a new session's PATH has.
        r".grok\bin",
    ]
    .iter()
    .map(|d| home.join(d))
    .collect();
    // The vendor installers that add a folder of their own to the user's PATH: Trek's PATH is
    // worked out once, so one installed while Trek runs is found here on the next check.
    // Devin's (`irm https://cli.devin.ai/install.ps1 | iex`), Cursor's (`cursor-agent`), Factory's (`~\bin`),
    // Codex's and Qwen Code's.
    dirs.extend([
        local.join(r"devin\cli\bin"),
        local.join("cursor-agent"),
        home.join("bin"),
        local.join(r"Programs\OpenAI\Codex\bin"),
        local.join(r"qwen-code\bin"),
    ]);
    dirs.extend([
        // Scoop's shims, for the user and for the machine (`scoop install -g`).
        dir("SCOOP")
            .unwrap_or_else(|| home.join("scoop"))
            .join("shims"),
        dir("SCOOP_GLOBAL")
            .unwrap_or_else(|| program_data.join("scoop"))
            .join("shims"),
        // WinGet's links to the portable packages it installs, for the user and for the machine.
        local.join(r"Microsoft\WinGet\Links"),
        program_files.join(r"WinGet\Links"),
    ]);
    // A portable package WinGet can't link (a link needs Developer Mode, or an administrator)
    // has its own folder put on the PATH instead, which Trek's PATH, read at launch, lacks after
    // an install while it runs (Trek's own `winget install GitHub.Copilot`, say). The folder is
    // named after the package and the source it came from.
    for id in crate::agent_update::HARNESSES
        .iter()
        .flat_map(|h| h.winget())
    {
        let folder = format!(r"WinGet\Packages\{id}_{WINGET_SOURCE}");
        dirs.push(local.join(r"Microsoft").join(&folder));
        dirs.push(program_files.join(&folder));
    }
    dirs.extend([
        dir("ChocolateyInstall")
            .unwrap_or_else(|| program_data.join("chocolatey"))
            .join("bin"),
        // npm's global prefix, where `claude.cmd` and `codex.cmd` land.
        roaming.join("npm"),
        dir("PNPM_HOME").unwrap_or_else(|| local.join("pnpm")),
        dir("VOLTA_HOME")
            .unwrap_or_else(|| local.join("Volta"))
            .join("bin"),
        // nvm for Windows: the active Node's folder, where its global packages' shims land.
        dir("NVM_SYMLINK").unwrap_or_else(|| PathBuf::from(r"C:\nvm4w\nodejs")),
    ]);
    dirs
}

/// `from` (a PATH string) followed by the `extra_dirs` of `home`, without empty or repeated
/// entries (Windows paths repeat in any letter case), as one PATH string.
fn compose_path(from: Option<&str>, home: &Path) -> String {
    let mut parts: Vec<PathBuf> = from
        .map(|p| std::env::split_paths(p).collect())
        .unwrap_or_default();
    parts.extend(extra_dirs(home));
    let mut seen = std::collections::HashSet::new();
    // An entry `join_paths` can't hold (a `"` on Windows) would lose the whole PATH.
    parts.retain(|p| {
        !p.as_os_str().is_empty() && std::env::join_paths([p]).is_ok() && seen.insert(dedup_key(p))
    });
    std::env::join_paths(parts)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(unix)]
fn dedup_key(dir: &Path) -> std::ffi::OsString {
    dir.as_os_str().to_owned()
}

#[cfg(windows)]
fn dedup_key(dir: &Path) -> std::ffi::OsString {
    dir.to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_lowercase()
        .into()
}

/// `command`'s stdout, if it's done within `timeout`; otherwise it (and what it started) is killed.
#[cfg(unix)]
fn shell_output(command: &mut std::process::Command, timeout: Duration) -> Option<Vec<u8>> {
    use std::io::Read as _;
    std::os::unix::process::CommandExt::process_group(command, 0);
    let mut child = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = stdout.read_to_end(&mut out);
        let _ = tx.send(out);
    });
    // Done once stdout closes: the shell has exited, or handed it to nothing still running.
    let out = rx.recv_timeout(timeout).ok();
    if out.is_none() {
        tracing::warn!("the login shell didn't say its PATH within {timeout:?}; using Trek's own");
        #[cfg(target_os = "macos")]
        // SAFETY: a negative pid signals the process group the shell leads.
        unsafe {
            libc::kill(-(child.id() as i32), libc::SIGKILL)
        };
        let _ = child.kill();
    }
    let _ = child.wait();
    out
}

/// Where `binary` is installed, found on `login_path()`.
///
/// On Windows a name without an extension is looked for with each of `PATHEXT`'s (`claude` finds
/// `claude.cmd`, which npm installs next to an extensionless shell script Windows can't run), and
/// the result keeps the extension it was found under. In one folder the order is `PATHEXT`'s,
/// `.EXE` before `.CMD` by default, so a vendor's own `.exe` wins over a shim beside it; across
/// folders the first wins, as in a terminal (`extra_dirs` puts `.exe` folders first).
///
/// On Windows, `std::process::Command` runs a `.cmd` or `.bat` result through `cmd.exe` (see
/// `runs_through_cmd`): every argument still arrives exactly as given, quotes, `%VAR%`, `&` and
/// all, except that one with a line break can't be passed at all and the whole command line has
/// a limit (see `batch_args_problem`, and trek-agents' `tests_cmd_args` for the full table).
pub fn which(binary: &str) -> Option<PathBuf> {
    which_in(login_path(), binary)
}

/// `which`, and then, on Windows, the machine's and the user's Path as the registry has them now:
/// `login_path` is composed once a launch, so a program installed since (winget puts ffmpeg's
/// folder on the user's Path) is found without restarting Trek. A Mac's login PATH is asked once
/// a launch, as a terminal opened then would have it.
pub fn which_now(binary: &str) -> Option<PathBuf> {
    which(binary).or_else(|| path_now().and_then(|path| which_in(&path, binary)))
}

/// The machine's Path then the user's, as the registry has them now.
#[cfg(windows)]
fn path_now() -> Option<String> {
    let parts: Vec<String> = [registry_path(true), registry_path(false)]
        .into_iter()
        .flatten()
        .collect();
    (!parts.is_empty()).then(|| parts.join(";"))
}

#[cfg(not(windows))]
fn path_now() -> Option<String> {
    None
}

/// Whether this machine has the iOS Simulator's `simctl`: Xcode itself, not just its command line
/// tools. Trek's simulator tools (`trek-mcp simulator`) do nothing without it, so a session isn't
/// handed them there. Read from the files, without starting `xcrun`: the folder `DEVELOPER_DIR`
/// names, else the one `xcode-select` chose, else Xcode's usual place. Never on Windows.
pub fn has_simulator() -> bool {
    let chosen = std::env::var_os("DEVELOPER_DIR")
        .map(PathBuf::from)
        .or_else(|| std::fs::read_link("/var/db/xcode_select_link").ok());
    simctl_in(chosen.as_deref())
}

/// `has_simulator`'s reading: `simctl` in the developer folder `chosen`, or, with none chosen, in
/// `/Applications/Xcode.app`'s.
fn simctl_in(chosen: Option<&Path>) -> bool {
    let developer = chosen
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("/Applications/Xcode.app/Contents/Developer"));
    developer.join("usr/bin/simctl").is_file()
}

/// `which`, on another PATH (`path`, in the platform's own format).
pub fn which_in(path: &str, binary: &str) -> Option<PathBuf> {
    find_in(path, binary, &std::env::var("PATHEXT").unwrap_or_default())
}

/// Whether Windows starts `program` through `cmd.exe`: a `.cmd` or `.bat` (npm's `claude.cmd` and
/// `codex.cmd`), which `std::process::Command` runs as `cmd.exe /c`. Never on macOS.
pub fn runs_through_cmd(program: &Path) -> bool {
    cfg!(windows)
        && program
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
}

/// cmd.exe's limit on the command line it's given, in UTF-16 units.
const CMD_LINE_MAX: usize = 8191;

/// Why `args` can't reach `program`, in words for the user; `None` when they can, as they always
/// can but through cmd.exe (see `runs_through_cmd`). Through cmd.exe, std escapes every argument
/// so it arrives exactly as given, but it refuses to start one with a line break in an argument
/// (cmd.exe would end the command there), and cmd.exe gives up on a command line over 8191
/// characters. This says which, before anything starts, without repeating the argument (it may be
/// a secret). The length is what the arguments need at least: a line just short of the limit can
/// still fail once std's quotes and the shim's own words are added, and then the program's output
/// is cmd.exe's "The command line is too long."
pub fn batch_args_problem(
    program: &Path,
    args: impl IntoIterator<Item = impl AsRef<std::ffi::OsStr>>,
) -> Option<Said> {
    if !runs_through_cmd(program) {
        return None;
    }
    batch_script_problem(program, args)
}

/// A batch script's file name (`npx.cmd` from `C:\Program Files\nodejs\npx.cmd`), as the user is
/// told it. Split on either slash: the path is a Windows one whichever platform asks.
pub fn script_name(program: &Path) -> String {
    let text = program.to_string_lossy();
    text.rsplit(['/', '\\'])
        .find(|s| !s.is_empty())
        .unwrap_or(&text)
        .to_string()
}

/// `batch_args_problem` without asking whether this platform runs `program` through cmd.exe: for a
/// caller that has decided it will (a command handed to an agent as `cmd /c`), and for tests on
/// every platform.
pub fn batch_script_problem(
    program: &Path,
    args: impl IntoIterator<Item = impl AsRef<std::ffi::OsStr>>,
) -> Option<Said> {
    let name = script_name(program);
    let mut len = program.as_os_str().to_string_lossy().encode_utf16().count();
    for (n, arg) in args.into_iter().enumerate() {
        let arg = arg.as_ref().to_string_lossy();
        if arg.contains(['\r', '\n']) {
            return Some(said!(
                "error-batch-line-break",
                script = name,
                argument = n + 1
            ));
        }
        len += 1 + arg.encode_utf16().count();
    }
    (len > CMD_LINE_MAX).then(|| {
        said!(
            "error-batch-too-long",
            script = name,
            length = len,
            limit = CMD_LINE_MAX
        )
    })
}

/// Whether `command` is a bare name to look up on the PATH (`npx`, `my-agent`), rather than a path
/// to use as written (`/opt/x/agent`, `.\agent.exe`, `C:\tools\agent.exe`, `D:/x/agent`). A
/// backslash and a drive colon only make a path on Windows; on macOS they are file-name characters.
pub fn is_bare_name(command: &str) -> bool {
    is_bare_name_on(command, cfg!(windows))
}

/// `is_bare_name` for Windows (`windows`) or for macOS and Linux, whichever platform this is.
pub fn is_bare_name_on(command: &str, windows: bool) -> bool {
    !command.contains('/') && !(windows && command.contains(['\\', ':']))
}

/// The first file in `path`'s folders that is one of `candidate_names(binary, pathext)`.
fn find_in(path: &str, binary: &str, pathext: &str) -> Option<PathBuf> {
    let names = candidate_names(binary, pathext);
    std::env::split_paths(path)
        .filter(|dir| !dir.as_os_str().is_empty() && !launcher_dir(dir))
        .find_map(|dir| names.iter().map(|n| dir.join(n)).find(|p| p.is_file()))
}

/// A folder of programs that stand in for others and aren't them: VS Code's `copilot-shim`
/// (`…\Microsoft VS Code\bin\copilot-shim`, on the machine's PATH), whose `copilot.exe` runs the
/// Copilot CLI it finds further along the PATH, or offers to install one in a terminal. What it
/// stands for is found instead: that's the CLI Trek runs, asks its version and updates. With
/// none behind it, there's no Copilot to run.
fn launcher_dir(dir: &Path) -> bool {
    dir.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("copilot-shim"))
}

/// The file names to try for `binary` in one folder, best first. Unix has just the name.
#[cfg(unix)]
fn candidate_names(binary: &str, _pathext: &str) -> Vec<String> {
    vec![binary.to_string()]
}

/// A name already ending in one of `pathext`'s extensions (`.COM;.EXE;...`, the default if it has
/// none) is tried as given. Any other is tried with each extension (in lower case, as npm names its
/// shims), in order, and never bare: Windows can't run a file with no extension.
#[cfg(windows)]
fn candidate_names(binary: &str, pathext: &str) -> Vec<String> {
    let exts: Vec<&str> = pathext
        .split(';')
        .map(str::trim)
        .filter(|e| e.len() > 1 && e.starts_with('.'))
        .collect();
    let exts = if exts.is_empty() {
        vec![".COM", ".EXE", ".BAT", ".CMD"]
    } else {
        exts
    };
    let lower = binary.to_ascii_lowercase();
    if exts
        .iter()
        .any(|e| lower.ends_with(&e.to_ascii_lowercase()))
    {
        return vec![binary.to_string()];
    }
    exts.iter()
        .map(|e| format!("{binary}{}", e.to_ascii_lowercase()))
        .collect()
}

/// OpenCode's command.
pub const OPENCODE: &str = "opencode";

/// OpenCode: `opencode`, else `opencode2`, the name OpenCode 2's beta package installs it under
/// so it can sit beside 1.x (its later packages and installers install `opencode` as well).
pub fn opencode() -> Option<PathBuf> {
    which(OPENCODE).or_else(|| which("opencode2"))
}

/// The first line `path --version` prints, within a few seconds: what detection waits for.
pub async fn version_of(path: &Path) -> Option<String> {
    version_within(path, Duration::from_secs(4)).await
}

/// `version_of`, waiting up to `limit` for the line. It's taken as soon as it's printed: a CLI
/// that leaves a helper running keeps its output open, and waiting for the end of it would
/// wait out `limit` and lose the line. On Windows a probe that doesn't answer in time ends with
/// all it started (a `.cmd` shim's `node.exe`, a CLI's workers): ending the program alone would
/// leave them holding its files open, and an update couldn't replace them. One that answers
/// is let go with whatever it left running.
pub async fn version_within(path: &Path, limit: Duration) -> Option<String> {
    use tokio::io::AsyncBufReadExt as _;
    let mut child = crate::procs::async_command(path)
        .arg("--version")
        .env("PATH", login_path())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .ok()?;
    #[cfg(windows)]
    let job = trek_job::hold(&child).ok();
    let stdout = child.stdout.take()?;
    let first_line = async {
        let mut reader = tokio::io::BufReader::new(stdout);
        let mut line = Vec::new();
        loop {
            line.clear();
            if reader.read_until(b'\n', &mut line).await.ok()? == 0 {
                return None;
            }
            let text = String::from_utf8_lossy(&line).trim().to_string();
            if !text.is_empty() {
                return Some(text);
            }
        }
    };
    let line = tokio::time::timeout(limit, first_line).await.ok().flatten();
    if line.is_some() {
        // It ends as it would have, not cut off as it goes: a CLI may still be writing its own
        // files (Claude Code its `.claude.json`) after the line.
        let _ = tokio::time::timeout(EXIT_GRACE, child.wait()).await;
        #[cfg(windows)]
        if let Some(job) = job {
            job.release();
        }
    }
    line
}

/// How long a CLI that has said its version is given to exit before it's ended.
const EXIT_GRACE: Duration = Duration::from_secs(2);

async fn cli_agent(agent: AgentId, binary: &str, hint: &str) -> DetectedAgent {
    let name = agent.display_name();
    let found = if agent == AgentId::OpenCode {
        opencode()
    } else {
        which(binary)
    };
    match found {
        Some(path) => {
            let version = version_of(&path).await;
            DetectedAgent {
                agent,
                name,
                path: Some(path),
                version,
                availability: Availability::Ready,
                models: vec![],
                install_hint: None,
            }
        }
        None => DetectedAgent {
            agent,
            name,
            path: None,
            version: None,
            availability: Availability::NotInstalled,
            models: vec![],
            install_hint: Some(hint.into()),
        },
    }
}

/// How long Claude Code is given to say whether it's signed in.
const CLAUDE_SIGN_IN_LIMIT: Duration = Duration::from_secs(4);

/// Whether Claude Code at `path` is signed in, in its own word: `claude auth status --json`,
/// which reads only what Claude Code keeps on this computer (its sign-in, an API key it's given,
/// a cloud provider it's set to use), with no network call, and names none of them but by kind.
/// Nothing of a credential is read here. `None` when it can't be told (a Claude Code from before
/// the command, or no answer in time): Trek then takes it as signed in, as it did before it
/// asked.
pub async fn claude_signed_in(path: &Path) -> Option<bool> {
    let mut command = crate::procs::async_command(path);
    command
        .args(["auth", "status", "--json"])
        .env("PATH", login_path());
    auth_status(command, CLAUDE_SIGN_IN_LIMIT).await
}

/// What `command`, a `claude auth status --json`, says of the sign-in, given `limit` to say it.
async fn auth_status(mut command: tokio::process::Command, limit: Duration) -> Option<bool> {
    command
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    let out = tokio::time::timeout(limit, command.output())
        .await
        .ok()?
        .ok()?;
    // Signed out, it exits with 1 and says so on stdout: the words count, not the code.
    claude_auth_said(&String::from_utf8_lossy(&out.stdout))
}

/// The sign-in `claude auth status --json` printed: its `loggedIn`. A line it printed before the
/// JSON (a warning) doesn't count; anything else, an older CLI's "unknown option" among them,
/// says nothing.
fn claude_auth_said(stdout: &str) -> Option<bool> {
    let json = stdout.get(stdout.find('{')?..=stdout.rfind('}')?)?;
    serde_json::from_str::<serde_json::Value>(json)
        .ok()?
        .get("loggedIn")?
        .as_bool()
}

async fn codex_logged_in(path: &Path) -> bool {
    let out = tokio::time::timeout(
        Duration::from_secs(4),
        crate::procs::async_command(path)
            .args(["login", "status"])
            .env("PATH", login_path())
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await;
    match out {
        Ok(Ok(o)) => o.status.success(),
        _ => true, // Unknown: don't block the user.
    }
}

/// Where Ollama answers: `OLLAMA_HOST` as Ollama's own client reads it (a bare `host`, `host:port`,
/// `:port` or a URL; `0.0.0.0` means this computer), else its usual port here. A Mac app doesn't
/// get a shell's exports, so the login shell is asked once, as for PATH.
pub fn ollama_base() -> String {
    static HOST: OnceLock<Option<String>> = OnceLock::new();
    let host = HOST.get_or_init(|| login_var("OLLAMA_HOST"));
    ollama_base_from(host.as_deref())
}

/// `ollama_base` for the value `host` of `OLLAMA_HOST`.
pub fn ollama_base_from(host: Option<&str>) -> String {
    let Some(host) = host.map(str::trim).filter(|h| !h.is_empty()) else {
        return "http://127.0.0.1:11434/v1".into();
    };
    let (scheme, rest) = match host.split_once("://") {
        Some((scheme, rest)) => (scheme.to_ascii_lowercase(), rest),
        None => ("http".to_string(), host),
    };
    let (hostport, path) = match rest.split_once('/') {
        Some((hostport, path)) => (hostport, path.trim_end_matches('/')),
        None => (rest, ""),
    };
    let (name, port) = match hostport.rsplit_once(':') {
        Some((name, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => {
            (name, port.to_string())
        }
        _ => (
            hostport,
            if scheme == "https" { "443" } else { "11434" }.to_string(),
        ),
    };
    // Where a server listens, not where to ask it.
    let name = match name {
        "" | "0.0.0.0" | "::" | "[::]" => "127.0.0.1",
        name => name,
    };
    let path = if path.is_empty() {
        String::new()
    } else {
        format!("/{path}")
    };
    format!("{scheme}://{name}:{port}{path}/v1")
}

/// The environment variable `name` as a terminal would have it: this process's, else the login
/// shell's (asked once a launch by the caller's cache). Never on Windows, whose apps inherit it.
fn login_var(name: &str) -> Option<String> {
    if let Some(v) = std::env::var(name).ok().filter(|v| !v.trim().is_empty()) {
        return Some(v);
    }
    login_shell_var(name)
}

#[cfg(unix)]
fn login_shell_var(name: &str) -> Option<String> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    shell_output(
        crate::procs::command(shell).args(["-ilc", &format!("printf %s \"${name}\"")]),
        LOGIN_SHELL_TIMEOUT,
    )
    .and_then(|o| String::from_utf8(o).ok())
    .map(|s| s.lines().last().unwrap_or_default().trim().to_string())
    .filter(|s| !s.is_empty())
}

#[cfg(not(unix))]
fn login_shell_var(_: &str) -> Option<String> {
    None
}

/// The models in Ollama's own listing (`/api/tags`), and those of them it says run somewhere
/// else: a hosted model is listed beside the ones on disk, with the host it's asked at
/// (`remote_host`) and its name there (`remote_model`).
pub fn ollama_listing(listing: &serde_json::Value) -> (Vec<String>, Vec<String>) {
    let said = |m: &serde_json::Value, key: &str| m[key].as_str().is_some_and(|v| !v.is_empty());
    let mut names = Vec::new();
    let mut elsewhere = Vec::new();
    for m in listing["models"].as_array().into_iter().flatten() {
        let Some(name) = m["name"].as_str() else {
            continue;
        };
        names.push(name.to_string());
        if said(m, "remote_host") || said(m, "remote_model") {
            elsewhere.push(name.to_string());
        }
    }
    (names, elsewhere)
}

/// The models each local server's own listing says run somewhere else, by the server's id. Kept
/// beside `DetectedAgent::models`, which names them like any other: an agent may be given one,
/// but nothing that must stay on this computer may (`listed_elsewhere`).
static ELSEWHERE: std::sync::Mutex<BTreeMap<String, Vec<String>>> =
    std::sync::Mutex::new(BTreeMap::new());

/// Keep what `server`'s listing said runs elsewhere, in place of what it said before.
pub fn note_listed_elsewhere(server: &str, models: Vec<String>) {
    let mut noted = ELSEWHERE.lock().unwrap_or_else(|e| e.into_inner());
    if models.is_empty() {
        noted.remove(server);
    } else {
        noted.insert(server.to_string(), models);
    }
}

/// Whether `server`'s own listing said `model` runs somewhere else, when it was last read.
pub fn listed_elsewhere(server: &str, model: &str) -> bool {
    ELSEWHERE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(server)
        .is_some_and(|models| models.iter().any(|m| m == model))
}

async fn local_server(id: &str) -> DetectedAgent {
    let provider = crate::catalog::direct_provider(id).expect("known provider");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(1500))
        .build()
        .unwrap();
    let models: Option<Vec<String>> = if id == "ollama" {
        let url = provider.url().trim_end_matches("/v1").to_string() + "/api/tags";
        match client.get(url).send().await {
            Ok(r) if r.status().is_success() => r.json::<serde_json::Value>().await.ok().map(|v| {
                let (names, elsewhere) = ollama_listing(&v);
                note_listed_elsewhere(id, elsewhere);
                names
            }),
            _ => None,
        }
    } else {
        match client
            .get(format!("{}/models", provider.url()))
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r.json::<serde_json::Value>().await.ok().map(|v| {
                v["data"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|m| m["id"].as_str().map(String::from))
                    .collect()
            }),
            _ => None,
        }
    };
    DetectedAgent {
        agent: AgentId::Direct(id.into()),
        name: provider.name.into(),
        path: None,
        version: None,
        availability: if models.is_some() {
            Availability::Ready
        } else {
            Availability::Offline
        },
        models: models.unwrap_or_default(),
        install_hint: None,
    }
}

/// Scan everything in parallel. Takes ~1–4 s.
pub async fn detect_all() -> Vec<DetectedAgent> {
    use futures::future::join_all;

    // The install line `catalog` has for this platform, so it and the install chip agree.
    let hint = |agent: &AgentId| {
        crate::catalog::install_hint(&agent.key())
            .map(|h| h.here())
            .unwrap_or_default()
    };
    // Claude Code's and Codex's sign-ins are asked once they're found; nothing else waits for
    // that, nor for each other: the ACP agents and the local servers are looked for alongside,
    // not after (a sign-in check alone can take 4 s, a local server 1.5 s). A Claude Code that
    // says it's signed out needs signing in, as a Codex that does: it's not ready to answer.
    let claude = async {
        let mut claude = cli_agent(AgentId::ClaudeCode, "claude", hint(&AgentId::ClaudeCode)).await;
        if let (Availability::Ready, Some(path)) = (&claude.availability, &claude.path) {
            if claude_signed_in(path).await == Some(false) {
                claude.availability = Availability::NeedsLogin;
            }
        }
        claude
    };
    let codex = async {
        let mut codex = cli_agent(AgentId::Codex, "codex", hint(&AgentId::Codex)).await;
        if let (Availability::Ready, Some(path)) = (&codex.availability, &codex.path) {
            if !codex_logged_in(path).await {
                codex.availability = Availability::NeedsLogin;
            }
        }
        codex
    };
    let acp = join_all(
        ACP_AGENTS
            .iter()
            .map(|a| cli_agent(AgentId::Acp(a.id.into()), a.binary, a.install_hint)),
    );
    let local = join_all(
        DIRECT_PROVIDERS
            .iter()
            .filter(|p| p.local)
            .map(|p| local_server(p.id)),
    );
    let (claude, codex, opencode, droid, acp, local) = tokio::join!(
        claude,
        codex,
        cli_agent(AgentId::OpenCode, OPENCODE, hint(&AgentId::OpenCode)),
        cli_agent(AgentId::Droid, "droid", hint(&AgentId::Droid)),
        acp,
        local,
    );

    let mut all = vec![claude, codex, opencode, droid];
    all.extend(acp);
    all.extend(crate::catalog::added_agents().iter().map(added_agent));
    all.extend(local);
    crate::grok_build::settle(&mut all);
    crate::grok_build::note(&all);
    all
}

/// Whether an agent the user added can start. Never runs it: its program is only looked for
/// (`--version` means nothing to an arbitrary command, and `npx` would fetch the package).
pub fn added_agent(a: &crate::registry::AddedAgent) -> DetectedAgent {
    let path = a.resolve();
    DetectedAgent {
        agent: AgentId::Acp(a.id.clone()),
        name: a.name.clone(),
        availability: if path.is_some() {
            Availability::Ready
        } else {
            Availability::NotInstalled
        },
        install_hint: path.is_none().then(|| a.missing().into()),
        path,
        version: a.version.clone(),
        models: vec![],
    }
}

// Unix only: the one test runs `/bin/sh` as a login shell; Phase 2 rewrites PATH detection for Windows.
#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_slow_login_shell_is_given_up_on() {
        // Found (and built, when the checkout is newer than it: CI's every run) before the clock
        // starts: only giving up on the shell is timed.
        let bin = trek_test_fixtures::bin("fixture");
        let fixture = || std::process::Command::new(&bin);
        let started = std::time::Instant::now();
        let out = shell_output(fixture().args(["sleep", "30"]), Duration::from_millis(200));
        assert_eq!(out, None);
        assert!(started.elapsed() < Duration::from_secs(5));
        let out = shell_output(
            fixture().args(["print", "/usr/bin"]),
            Duration::from_secs(5),
        );
        assert_eq!(out.as_deref(), Some(&b"/usr/bin"[..]));
    }
}

// Platform-neutral: what a local server's own listing says of its models.
#[cfg(test)]
mod tests_listing {
    use super::*;

    /// Ollama lists a hosted model beside the ones on disk. Its name needn't say so (a tag can be
    /// anything); the listing does, with the host it's asked at.
    #[test]
    fn ollama_s_listing_says_which_models_run_elsewhere() {
        let listing = serde_json::json!({ "models": [
            { "name": "qwen2.5:3b", "model": "qwen2.5:3b", "size": 1929912432u64 },
            { "name": "deepseek-v3.1:671b", "model": "deepseek-v3.1:671b",
              "remote_model": "deepseek-v3.1:671b", "remote_host": "https://ollama.com:443", "size": 384 },
            { "name": "mine:latest", "remote_model": "", "remote_host": "" },
            { "size": 1 },
        ] });
        let (names, elsewhere) = ollama_listing(&listing);
        assert_eq!(names, ["qwen2.5:3b", "deepseek-v3.1:671b", "mine:latest"]);
        assert_eq!(elsewhere, ["deepseek-v3.1:671b"]);
        assert_eq!(
            ollama_listing(&serde_json::json!({ "error": "no" })),
            (vec![], vec![])
        );

        // Kept by the server's id, and replaced by its next listing.
        let server = "listing-test-server";
        assert!(!listed_elsewhere(server, "deepseek-v3.1:671b"));
        note_listed_elsewhere(server, elsewhere);
        assert!(listed_elsewhere(server, "deepseek-v3.1:671b"));
        assert!(!listed_elsewhere(server, "qwen2.5:3b"));
        assert!(!listed_elsewhere("another-server", "deepseek-v3.1:671b"));
        note_listed_elsewhere(server, vec![]);
        assert!(!listed_elsewhere(server, "deepseek-v3.1:671b"));
    }
}

// Platform-neutral: whether Claude Code says it's signed in.
#[cfg(test)]
mod tests_claude_sign_in {
    use super::*;

    /// What `claude auth status --json` prints signed out (it exits with 1 then).
    const SIGNED_OUT: &str = r#"{
  "loggedIn": false,
  "authMethod": "none",
  "apiProvider": "firstParty"
}"#;

    /// Claude Code's answer is read from what it prints: signed in to an account, with an API
    /// key, or through a cloud provider; signed out; or, when it can't be told, nothing.
    #[test]
    fn claude_code_s_own_word_on_its_sign_in_is_read() {
        assert_eq!(claude_auth_said(SIGNED_OUT), Some(false));
        for signed_in in [
            r#"{"loggedIn": true, "authMethod": "claude.ai", "apiProvider": "firstParty"}"#,
            r#"{"loggedIn": true, "authMethod": "api_key", "apiKeySource": "ANTHROPIC_API_KEY"}"#,
            r#"{"loggedIn": true, "authMethod": "third_party", "apiProvider": "bedrock"}"#,
        ] {
            assert_eq!(claude_auth_said(signed_in), Some(true), "{signed_in}");
        }
        // A warning before the JSON doesn't hide it.
        assert_eq!(
            claude_auth_said(&format!("Note: a newer version is out\n{SIGNED_OUT}\n")),
            Some(false)
        );
        // Unknown: an older Claude Code, no answer, or one that doesn't say.
        for unknown in [
            "",
            "error: unknown option '--json'",
            "{}",
            r#"{"loggedIn": "yes"}"#,
            "{ not json }",
        ] {
            assert_eq!(claude_auth_said(unknown), None, "{unknown}");
        }
    }

    /// The command itself: its answer is taken whatever the exit code; an older Claude Code
    /// that fails on the flag, or one that doesn't answer in time, is "can't tell", and the
    /// wait for it is cut short.
    #[test]
    fn claude_code_is_asked_and_a_silent_one_is_given_up_on() {
        let bin = trek_test_fixtures::bin("fixture");
        let ask = |args: &[&str], limit: Duration| {
            let mut command = crate::procs::async_command(&bin);
            command.args(args);
            crate::runtime().block_on(auth_status(command, limit))
        };
        let enough = Duration::from_secs(20);
        assert_eq!(ask(&["print", SIGNED_OUT], enough), Some(false));
        // As Claude Code says it: signed out, and exit 1.
        assert_eq!(ask(&["say-exit", "1", SIGNED_OUT], enough), Some(false));
        assert_eq!(
            ask(
                &["print", r#"{"loggedIn": true, "authMethod": "claude.ai"}"#],
                enough
            ),
            Some(true)
        );
        assert_eq!(
            ask(&["fail", "1", "error: unknown option '--json'"], enough),
            None
        );
        let started = std::time::Instant::now();
        assert_eq!(ask(&["sleep", "30"], Duration::from_millis(300)), None);
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}

// Platform-neutral: PATH composition and lookup on any OS, the pure parts of `login_path` and `which`.
#[cfg(test)]
mod tests_paths {
    use super::*;

    #[test]
    fn ollama_is_found_where_ollama_host_says() {
        let at = |host: Option<&str>| ollama_base_from(host);
        assert_eq!(at(None), "http://127.0.0.1:11434/v1");
        assert_eq!(at(Some("  ")), "http://127.0.0.1:11434/v1");
        assert_eq!(at(Some("gpu-box")), "http://gpu-box:11434/v1");
        assert_eq!(at(Some("gpu-box:8080")), "http://gpu-box:8080/v1");
        assert_eq!(at(Some(":9000")), "http://127.0.0.1:9000/v1");
        assert_eq!(at(Some("0.0.0.0:11500")), "http://127.0.0.1:11500/v1");
        assert_eq!(
            at(Some("http://10.0.0.5:11434/")),
            "http://10.0.0.5:11434/v1"
        );
        assert_eq!(
            at(Some("https://ollama.example.com")),
            "https://ollama.example.com:443/v1"
        );
        assert_eq!(at(Some("[::1]:11434")), "http://[::1]:11434/v1");
        assert_eq!(at(Some("http://host:1/api")), "http://host:1/api/v1");
    }

    /// A folder of its own, removed when dropped (trek-core has no `tempfile`).
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("trek-detect-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Xcode's developer folder has `simctl`; the command line tools' doesn't.
    #[test]
    fn the_simulator_is_there_only_with_xcode() {
        let xcode = TempDir::new();
        std::fs::create_dir_all(xcode.path().join("usr/bin")).unwrap();
        std::fs::write(xcode.path().join("usr/bin/simctl"), "").unwrap();
        assert!(simctl_in(Some(xcode.path())));
        let tools = TempDir::new();
        std::fs::create_dir_all(tools.path().join("usr/bin")).unwrap();
        std::fs::write(tools.path().join("usr/bin/git"), "").unwrap();
        assert!(!simctl_in(Some(tools.path())));
        assert!(!simctl_in(Some(&tools.path().join("gone"))));
    }

    fn join(dirs: &[&Path]) -> String {
        std::env::join_paths(dirs)
            .unwrap()
            .to_string_lossy()
            .into_owned()
    }

    fn entries(path: &str) -> Vec<PathBuf> {
        std::env::split_paths(path).collect()
    }

    #[test]
    fn the_given_path_comes_first_then_the_extras_in_order() {
        let home = TempDir::new();
        let (a, b) = (home.path().join("a"), home.path().join("b"));
        let path = compose_path(Some(&join(&[&a, &b])), home.path());
        let got = entries(&path);
        assert_eq!(&got[..2], [a, b]);
        let extras = extra_dirs(home.path());
        assert_eq!(&got[2..], extras);
        assert!(extras.contains(&home.path().join(".bun").join("bin")));
        assert!(extras.contains(&home.path().join(".cargo").join("bin")));
    }

    /// Trek's own Node.js (`node::bin_dir`) ends the login PATH: where agents installed with
    /// its npm are found and get their `node`, after any Node of the user's own.
    #[test]
    fn trek_s_own_node_folder_comes_last_and_once() {
        let home = TempDir::new();
        let (a, node) = (home.path().join("a"), home.path().join("node").join("bin"));
        let path = with_last(&join(&[&a]), &node);
        assert_eq!(entries(&path), [a.clone(), node.clone()]);
        assert_eq!(with_last(&path, &node), path);
        assert!(entries(login_path()).last() == Some(&crate::node::bin_dir()));
        // The folder Trek downloads ffmpeg and yt-dlp into is on it too, before Node's.
        let on = entries(login_path());
        assert!(on.contains(&crate::media_tools::dir()), "{on:?}");
    }

    /// A folder an installer put on the Path since launch is on a new terminal's, before Trek's
    /// own Node.js.
    #[test]
    fn a_path_worked_out_again_has_what_was_installed_since() {
        let home = TempDir::new();
        let (old, new) = (home.path().join("old"), home.path().join("new"));
        assert!(!entries(&whole_path(Some(&join(&[&old])))).contains(&new));
        let on = entries(&whole_path(Some(&join(&[&old, &new]))));
        assert_eq!(on[..2], [old, new]);
        assert_eq!(on.last(), Some(&crate::node::bin_dir()));
        assert_eq!(
            entries(&login_path_now()).last(),
            Some(&crate::node::bin_dir())
        );
    }

    #[test]
    fn no_path_leaves_just_the_extras() {
        let home = TempDir::new();
        assert_eq!(
            entries(&compose_path(None, home.path())),
            extra_dirs(home.path())
        );
    }

    #[test]
    fn empty_and_repeated_entries_are_dropped() {
        let home = TempDir::new();
        let (a, b) = (home.path().join("a"), home.path().join("b"));
        let sep = if cfg!(windows) { ";" } else { ":" };
        let messy = format!(
            "{sep}{}{sep}{sep}{}{sep}{}{sep}",
            a.display(),
            b.display(),
            a.display()
        );
        let got = entries(&compose_path(Some(&messy), home.path()));
        assert_eq!(&got[..2], [a, b]);
        assert_eq!(got.len(), 2 + extra_dirs(home.path()).len());
    }

    #[cfg(unix)]
    #[test]
    fn a_unix_path_is_kept_as_colon_separated_text() {
        let home = Path::new("/home/me");
        assert_eq!(
            compose_path(Some("a:b"), home),
            "a:b:/home/me/.local/bin:/home/me/.bun/bin:/home/me/.cargo/bin:/home/me/.npm-global/bin:/home/me/.opencode/bin:/home/me/.factory/bin:/home/me/.kimi-code/bin:/opt/homebrew/bin:/usr/local/bin"
        );
        // A folder already on it isn't added again.
        assert_eq!(
            compose_path(Some("/usr/local/bin:a"), home)
                .matches("/usr/local/bin")
                .count(),
            1
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_windows_path_is_semicolon_separated_and_ignores_case() {
        let home = Path::new(r"C:\Users\me");
        let got = compose_path(Some(r"C:\Tools;c:\tools\;C:\Users\ME\.CARGO\BIN"), home);
        assert!(got.starts_with(r"C:\Tools;"), "{got}");
        assert_eq!(got.to_lowercase().matches(r"c:\tools").count(), 1, "{got}");
        assert_eq!(
            got.to_lowercase().matches(r".cargo\bin").count(),
            1,
            "{got}"
        );
        for dir in [
            r".local\bin",
            r".bun\bin",
            r".opencode\bin",
            r".factory\bin",
        ] {
            assert!(
                got.contains(&format!(r"C:\Users\me\{dir}")),
                "{dir} in {got}"
            );
        }
        assert!(!got.contains(";;") && !got.ends_with(';'), "{got}");
    }

    /// `windows_dirs` with only these variables set.
    #[cfg(windows)]
    fn windows_dirs_with(vars: &[(&str, &str)]) -> Vec<String> {
        let lookup = |name: &str| {
            vars.iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| std::ffi::OsString::from(v))
        };
        windows_dirs(Path::new(r"C:\Users\me"), lookup)
            .iter()
            .map(|d| d.display().to_string())
            .collect()
    }

    #[cfg(windows)]
    #[test]
    fn windows_install_folders_default_to_where_each_tool_puts_them() {
        let got = windows_dirs_with(&[
            ("APPDATA", r"C:\Users\me\AppData\Roaming"),
            ("LOCALAPPDATA", r"C:\Users\me\AppData\Local"),
            ("ProgramData", r"C:\ProgramData"),
            ("ProgramFiles", r"C:\Program Files"),
        ]);
        assert_eq!(
            got,
            [
                r"C:\Users\me\.local\bin",
                r"C:\Users\me\.bun\bin",
                r"C:\Users\me\.cargo\bin",
                r"C:\Users\me\.opencode\bin",
                r"C:\Users\me\.factory\bin",
                r"C:\Users\me\.kimi-code\bin",
                r"C:\Users\me\.grok\bin",
                r"C:\Users\me\AppData\Local\devin\cli\bin",
                r"C:\Users\me\AppData\Local\cursor-agent",
                r"C:\Users\me\bin",
                r"C:\Users\me\AppData\Local\Programs\OpenAI\Codex\bin",
                r"C:\Users\me\AppData\Local\qwen-code\bin",
                r"C:\Users\me\scoop\shims",
                r"C:\ProgramData\scoop\shims",
                r"C:\Users\me\AppData\Local\Microsoft\WinGet\Links",
                r"C:\Program Files\WinGet\Links",
                r"C:\Users\me\AppData\Local\Microsoft\WinGet\Packages\Anthropic.ClaudeCode_Microsoft.Winget.Source_8wekyb3d8bbwe",
                r"C:\Program Files\WinGet\Packages\Anthropic.ClaudeCode_Microsoft.Winget.Source_8wekyb3d8bbwe",
                r"C:\Users\me\AppData\Local\Microsoft\WinGet\Packages\GitHub.Copilot_Microsoft.Winget.Source_8wekyb3d8bbwe",
                r"C:\Program Files\WinGet\Packages\GitHub.Copilot_Microsoft.Winget.Source_8wekyb3d8bbwe",
                r"C:\ProgramData\chocolatey\bin",
                r"C:\Users\me\AppData\Roaming\npm",
                r"C:\Users\me\AppData\Local\pnpm",
                r"C:\Users\me\AppData\Local\Volta\bin",
                r"C:\nvm4w\nodejs",
            ]
        );
        // With nothing set, the profile folders are found under home.
        let bare = windows_dirs_with(&[]);
        assert!(
            bare.contains(&r"C:\Users\me\AppData\Roaming\npm".to_string()),
            "{bare:?}"
        );
        assert!(
            bare.contains(&r"C:\Users\me\AppData\Local\Microsoft\WinGet\Links".to_string()),
            "{bare:?}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_tool_s_own_variable_moves_its_folder() {
        let got = windows_dirs_with(&[
            ("LOCALAPPDATA", r"D:\Local"),
            ("SCOOP", r"D:\scoop"),
            ("SCOOP_GLOBAL", r"E:\scoop-global"),
            ("ChocolateyInstall", r"D:\choco"),
            ("PNPM_HOME", r"D:\pnpm-home"),
            ("VOLTA_HOME", r"D:\volta"),
            ("NVM_SYMLINK", r"D:\nodejs"),
        ]);
        for want in [
            r"D:\scoop\shims",
            r"E:\scoop-global\shims",
            r"D:\choco\bin",
            r"D:\pnpm-home",
            r"D:\volta\bin",
            r"D:\nodejs",
            r"D:\Local\Microsoft\WinGet\Links",
        ] {
            assert!(got.contains(&want.to_string()), "{want} in {got:?}");
        }
        for default in [
            r"C:\Users\me\scoop\shims",
            r"C:\ProgramData\chocolatey\bin",
            r"C:\nvm4w\nodejs",
        ] {
            assert!(!got.contains(&default.to_string()), "{default} in {got:?}");
        }
        // A relative value isn't a folder to trust: the default stands.
        let got = windows_dirs_with(&[("SCOOP", r"scoop"), ("NVM_SYMLINK", "")]);
        assert!(
            got.contains(&r"C:\Users\me\scoop\shims".to_string())
                && got.contains(&r"C:\nvm4w\nodejs".to_string()),
            "{got:?}"
        );
    }

    /// Where Claude's own installer puts `claude.exe` comes before npm's `claude.cmd`.
    #[cfg(windows)]
    #[test]
    fn an_installer_s_exe_folder_comes_before_npm_s() {
        let got = windows_dirs_with(&[]);
        let at = |d: &str| got.iter().position(|g| g.ends_with(d)).unwrap();
        assert!(at(r".local\bin") < at(r"Roaming\npm"), "{got:?}");
        assert!(
            at(r"scoop\shims") < at(r"Roaming\npm") && at(r"chocolatey\bin") < at(r"Roaming\npm"),
            "{got:?}"
        );
    }

    #[test]
    fn only_batch_scripts_on_windows_run_through_cmd() {
        for (name, batch) in [
            ("claude.cmd", true),
            ("x.BAT", true),
            (r"C:\a b\Codex.Cmd", true),
            ("claude.exe", false),
            ("claude", false),
            ("cmd", false),
            ("x.cmd.exe", false),
        ] {
            assert_eq!(
                runs_through_cmd(Path::new(name)),
                cfg!(windows) && batch,
                "{name}"
            );
        }
    }

    #[test]
    fn arguments_any_program_but_a_batch_script_takes() {
        let long = "x".repeat(20_000);
        let awkward = ["line\nbreak", "cr\r", long.as_str(), "\" & %PATH% ^"];
        assert_eq!(batch_args_problem(Path::new("claude.exe"), awkward), None);
        assert_eq!(batch_args_problem(Path::new("claude"), awkward), None);
        assert_eq!(
            batch_args_problem(Path::new("claude.cmd"), ["\" & %PATH% ^", "", "日本語"]),
            None
        );
    }

    #[test]
    fn a_name_is_not_a_path() {
        for name in ["npx", "my-agent", "agent.exe", "npx.cmd"] {
            assert!(
                is_bare_name_on(name, true) && is_bare_name_on(name, false),
                "{name}"
            );
        }
        for path in ["/opt/x/agent", "./agent", "bin/agent", "D:/x/agent"] {
            assert!(
                !is_bare_name_on(path, true) && !is_bare_name_on(path, false),
                "{path}"
            );
        }
        // These are paths only where `\` and a drive colon mean something.
        for path in [
            r"C:\tools\agent.exe",
            r".\agent.exe",
            r"\\server\share\agent",
            r"C:agent",
            "C:agent.exe",
        ] {
            assert!(!is_bare_name_on(path, true), "{path}");
        }
        assert!(is_bare_name_on(r"odd\name", false));
        assert_eq!(is_bare_name("npx"), true);
        assert_eq!(is_bare_name(r"C:\x"), !cfg!(windows));
    }

    #[test]
    fn the_batch_check_can_be_asked_on_any_platform() {
        let said = batch_script_problem(Path::new("npx.cmd"), ["-y", "a\nb"]).unwrap();
        assert!(
            said.starts_with("npx.cmd is a batch script") && said.contains("argument 2"),
            "{said}"
        );
        // Named by its file name on every platform, even where `\` isn't a separator.
        let said =
            batch_script_problem(Path::new(r"C:\Program Files\nodejs\npx.cmd"), ["a\nb"]).unwrap();
        assert!(said.starts_with("npx.cmd is a batch script"), "{said}");
        assert_eq!(script_name(Path::new("D:/tools/run.cmd")), "run.cmd");
        assert_eq!(script_name(Path::new("npx.cmd")), "npx.cmd");
        assert_eq!(
            batch_script_problem(Path::new("npx.cmd"), ["-y", "ok"]),
            None
        );
        assert_eq!(
            batch_args_problem(Path::new("npx.cmd"), ["-y", "a\nb"]).is_some(),
            cfg!(windows)
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_batch_script_can_t_take_a_line_break_or_a_line_over_cmd_s_limit() {
        let cmd = Path::new(r"C:\Users\me\AppData\Roaming\npm\claude.cmd");
        let said = batch_args_problem(
            cmd,
            ["-p", "--append-system-prompt", "secret one\nsecret two"],
        )
        .unwrap();
        assert!(
            said.starts_with("claude.cmd is a batch script") && said.contains("argument 3"),
            "{said}"
        );
        assert!(
            !said.contains("secret"),
            "the argument isn't repeated: {said}"
        );
        assert!(batch_args_problem(cmd, ["a\rb"]).is_some());
        let said = batch_args_problem(cmd, ["-p", "x".repeat(9000).as_str()]).unwrap();
        assert!(said.contains("over cmd.exe's limit of 8191"), "{said}");
        assert_eq!(
            batch_args_problem(cmd, ["-p", "x".repeat(4000).as_str()]),
            None
        );
        // `.bat` too, in any case.
        assert!(batch_args_problem(Path::new("run.BAT"), ["\n"]).is_some());
    }

    #[cfg(windows)]
    #[test]
    fn a_quoted_windows_entry_with_a_semicolon_survives() {
        let got = compose_path(Some(r#""C:\a;b";C:\c"#), Path::new(r"C:\Users\me"));
        let got = entries(&got);
        assert_eq!(
            &got[..2],
            [PathBuf::from(r"C:\a;b"), PathBuf::from(r"C:\c")]
        );
    }

    #[test]
    fn env_references_expand_where_known() {
        let lookup = |name: &str| match name {
            "SystemRoot" => Some(r"C:\Windows".to_string()),
            "A" => Some("x".to_string()),
            _ => None,
        };
        assert_eq!(
            expand_env_refs(r"%SystemRoot%\system32;%SystemRoot%", lookup),
            r"C:\Windows\system32;C:\Windows"
        );
        // Unknown names, lone and empty `%`s stay as written; a failed reference doesn't swallow the next.
        assert_eq!(
            expand_env_refs("%NOPE%;100%;%%;%A%", lookup),
            "%NOPE%;100%;%%;x"
        );
        assert_eq!(expand_env_refs("%NOPE%A%", lookup), "%NOPEx");
        assert_eq!(expand_env_refs("plain", lookup), "plain");
    }

    #[cfg(unix)]
    fn tool_name() -> &'static str {
        "tool"
    }
    #[cfg(windows)]
    fn tool_name() -> &'static str {
        "tool.cmd"
    }

    fn touch_executable(dir: &Path, name: &str) -> PathBuf {
        let file = dir.join(name);
        std::fs::write(&file, "").unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        file
    }

    /// What the login PATH has is found as by `which`; on Windows the registry's Path is read as
    /// it is now (the machine's has System32, expanded), and a program missing everywhere isn't.
    #[test]
    fn which_now_reads_the_path_as_it_is_now() {
        assert!(which_now("trek-no-such-tool-anywhere").is_none());
        #[cfg(windows)]
        {
            let now = path_now().expect("the registry's Path");
            assert!(
                now.to_lowercase().contains(r"\system32") && !now.contains("%SystemRoot%"),
                "{now}"
            );
            assert!(which_now("cmd").is_some());
        }
        #[cfg(not(windows))]
        assert_eq!(path_now(), None);
    }

    #[test]
    fn which_finds_a_tool_in_a_folder_of_the_path() {
        let (first, second) = (TempDir::new(), TempDir::new());
        let tool = touch_executable(second.path(), tool_name());
        let path = join(&[first.path(), second.path()]);
        assert_eq!(
            find_in(&path, "tool", ".COM;.EXE;.BAT;.CMD"),
            Some(tool.clone())
        );
        assert_eq!(
            find_in(&path, "tool", "").unwrap().file_name(),
            tool.file_name()
        );
        assert_eq!(find_in(&path, "missing", ".COM;.EXE;.BAT;.CMD"), None);
        assert_eq!(find_in("", "tool", ""), None);
    }

    #[test]
    fn the_first_folder_of_the_path_wins() {
        let (first, second) = (TempDir::new(), TempDir::new());
        let wanted = touch_executable(first.path(), tool_name());
        touch_executable(second.path(), tool_name());
        assert_eq!(
            find_in(&join(&[first.path(), second.path()]), "tool", ""),
            Some(wanted)
        );
    }

    #[test]
    fn vs_codes_copilot_launcher_is_passed_over_for_the_cli_behind_it() {
        // VS Code puts `bin\copilot-shim` on the machine's PATH, ahead of the user's folders
        // where WinGet's Copilot is: Trek finds that one.
        let (vscode, winget) = (TempDir::new(), TempDir::new());
        let shim = vscode.path().join(r"bin").join("copilot-shim");
        std::fs::create_dir_all(&shim).unwrap();
        touch_executable(&shim, tool_name());
        let cli = touch_executable(winget.path(), tool_name());
        assert_eq!(
            find_in(&join(&[shim.as_path(), winget.path()]), "tool", ""),
            Some(cli)
        );
        // With no CLI behind it, there's none to run.
        assert_eq!(find_in(&join(&[shim.as_path()]), "tool", ""), None);
    }

    #[cfg(windows)]
    #[test]
    fn pathext_decides_between_extensions_and_case_does_not_matter() {
        let dir = TempDir::new();
        let path = join(&[dir.path()]);
        let name =
            |p: Option<PathBuf>| p.map(|p| p.file_name().unwrap().to_string_lossy().to_lowercase());
        let pathext = ".COM;.EXE;.BAT;.CMD";

        touch_executable(dir.path(), "tool.cmd");
        assert_eq!(
            name(find_in(&path, "tool", pathext)),
            Some("tool.cmd".into())
        );
        assert_eq!(
            name(find_in(&path, "TOOL", pathext)),
            Some("tool.cmd".into())
        );
        assert_eq!(
            name(find_in(&path, "tool", ".cmd")),
            Some("tool.cmd".into())
        );
        // An explicit extension is tried as given, in any case.
        assert_eq!(
            name(find_in(&path, "tool.cmd", pathext)),
            Some("tool.cmd".into())
        );
        assert_eq!(
            name(find_in(&path, "Tool.CMD", pathext)),
            Some("tool.cmd".into())
        );
        assert_eq!(find_in(&path, "tool.exe", pathext), None);

        // npm's extensionless shell script beside `claude.cmd` isn't something Windows can run.
        touch_executable(dir.path(), "shim");
        assert_eq!(find_in(&path, "shim", pathext), None);
        touch_executable(dir.path(), "shim.cmd");
        assert_eq!(
            name(find_in(&path, "shim", pathext)),
            Some("shim.cmd".into())
        );

        // PATHEXT order, not the folder's: `.exe` before `.cmd`, and the reverse order reverses it.
        touch_executable(dir.path(), "tool.exe");
        assert_eq!(
            name(find_in(&path, "tool", pathext)),
            Some("tool.exe".into())
        );
        assert_eq!(
            name(find_in(&path, "tool", ".CMD;.EXE")),
            Some("tool.cmd".into())
        );
        // No usable PATHEXT falls back to the default four.
        assert_eq!(name(find_in(&path, "tool", "")), Some("tool.exe".into()));
        assert_eq!(
            name(find_in(&path, "tool", ";;nonsense")),
            Some("tool.exe".into())
        );
    }
}
