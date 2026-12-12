//! Link (Stripe's agent wallet) through its own CLI, `link-cli`, which Trek runs itself and never
//! hands to an agent (docs/connections-secrets-payments.md, "Phase 2: Link").
//!
//! - **Installing.** Pinned by version and SHA-256 ([`VERSION`], [`asset_for`]), downloaded only
//!   when the user presses Connect: the standalone binary from Stripe's GitHub release, or on an
//!   Intel Mac (which has none) the npm package under Trek's own Node, its integrity checked.
//! - **The sign-in.** Link's device flow (`auth login`, a phrase the user approves in the Link
//!   app), named "Trek" there. Its credential file holds a refresh token that rotates on use, so
//!   Trek keeps the session in the build-tied Keychain ([`SESSION`]) and writes it to a new 0600
//!   file only for the length of one call, reads it back (a refresh rewrote it), saves it, and
//!   deletes the file. Every call goes through one queue ([`ONE`]): two refreshes at once would
//!   leave one session dead.
//! - **What Trek never runs** ([`allowed`]): `auth status` (it prints the start of the access
//!   token), `--mcp` and `serve` (spending in an agent's hands), approval policies and delegated
//!   approval (`approval-policy`, `--use-approval-policy`, `--approve`, `--approval-detail`: each
//!   skips a per-purchase yes), `--verbose`, `--update`, `--force`, and `--include card` without
//!   `--output-file`.
//! - **The environment of each run** starts empty, then gets `PATH`, a private `HOME` and
//!   `NO_UPDATE_NOTIFIER=1` (and a proxy, if the user has one). No `LINK_*` and no agent's
//!   variables (`CLAUDE_CODE_*`, `CODEX_*`), which the CLI reads to describe its caller.

use serde_json::{Value, json};
use std::io::{BufRead as _, Read as _};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

/// The pinned version.
pub const VERSION: &str = "1.7.1";

/// The Keychain's name (build-tied store) for Link's session: the `auth` object of its
/// credential file, as JSON.
pub const SESSION: &str = "provider-token:link-session";

/// The name agents reach Trek's Link tools by (`trek-mcp remote trek-link`).
pub const SERVER: &str = "trek-link";

/// How the user's Link app names Trek's device connection.
pub const CLIENT_NAME: &str = "Trek";

/// Where Link's own wallet is, for adding a card (Trek has no card form).
pub const WALLET_URL: &str = "https://app.link.com/wallet";

/// The release a standalone binary comes from.
const RELEASE: &str =
    "https://github.com/stripe/link-cli/releases/download/%40stripe%2Flink-cli%401.7.1";

/// The npm package for an Intel Mac, and its integrity (`package-lock.json`'s, sha512).
pub const NPM_PACKAGE: &str = "@stripe/link-cli@1.7.1";
pub const NPM_INTEGRITY: &str = "sha512-AbUc5QFpYwe4kWRsAFKZdcffD8j8fVcgmyMgr9q1cJhRph05PJvGOXtMMsSZ9wzqHXRtGjfkAIF9H/uGdc+aOg==";

/// A standalone binary of the release, as its `.sha256` names it (read 2026-12-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asset {
    pub name: &'static str,
    pub sha256: &'static str,
    pub size: u64,
}

/// How Link gets onto this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Install {
    Binary(Asset),
    /// No binary for this computer (an Intel Mac): the npm package under Trek's Node.
    Npm,
}

/// What Trek downloads for `os`/`arch` (`std::env::consts`).
pub fn asset_for(os: &str, arch: &str) -> Option<Install> {
    let a = |name, sha256, size| Some(Install::Binary(Asset { name, sha256, size }));
    match (os, arch) {
        ("macos", "aarch64") => a(
            "link-cli-macos-arm64",
            "afe68a4f2e9f6ed8079a3c17731d63f24e7cdca662a65c1dd3e52297eae00033",
            152_989_936,
        ),
        ("macos", "x86_64") => Some(Install::Npm),
        ("linux", "x86_64") => a(
            "link-cli-linux-x64",
            "0a9bdee17fdb74b2aeca5cf0fd400f44725fc1308dbb4e9eadef7072335a2124",
            157_969_536,
        ),
        ("linux", "aarch64") => a(
            "link-cli-linux-arm64",
            "88c41010c00903d05895822a15931b5d6480160584ed5a45b75fc4fad9f30b6e",
            157_617_280,
        ),
        ("windows", "x86_64") => a(
            "link-cli-win-x64.exe",
            "e2679198ac6df32b73b326ae4213a4766717861b5da24fd1f618d6c3d0e992e4",
            107_505_480,
        ),
        _ => None,
    }
}

/// The download's size as Connect's button says it ("153 MB").
pub fn download_size() -> String {
    match asset_for(std::env::consts::OS, std::env::consts::ARCH) {
        Some(Install::Binary(a)) => format!("{} MB", (a.size + 500_000) / 1_000_000),
        Some(Install::Npm) => "134 MB".into(),
        None => String::new(),
    }
}

/// Trek's folder for this version.
pub fn dir() -> PathBuf {
    crate::paths::data_dir()
        .join("tools")
        .join("link-cli")
        .join(VERSION)
}

/// Link's program and the arguments that come before a command's own (the npm package's
/// script, under Trek's Node).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub exe: PathBuf,
    pub lead: Vec<String>,
}

fn exe_name() -> &'static str {
    if cfg!(windows) {
        "link-cli.exe"
    } else {
        "link-cli"
    }
}

/// The installed program, or a test's stand-in (`secrets::providers::TEST_BIN_ENV`, isolated
/// runs only).
pub fn program() -> Option<Program> {
    if (cfg!(test) || crate::paths::isolated())
        && let Some(dir) = std::env::var_os(crate::secrets::providers::TEST_BIN_ENV)
    {
        let exe = PathBuf::from(dir).join(exe_name());
        return exe.is_file().then_some(Program { exe, lead: vec![] });
    }
    let here = dir();
    let binary = here.join(exe_name());
    if binary.is_file() {
        return Some(Program {
            exe: binary,
            lead: vec![],
        });
    }
    let script = here.join("node_modules/@stripe/link-cli/dist/cli.js");
    let node = crate::node::bin_dir().join(if cfg!(windows) { "node.exe" } else { "node" });
    (script.is_file() && node.is_file()).then(|| Program {
        exe: node,
        lead: vec![script.display().to_string()],
    })
}

pub fn installed() -> bool {
    program().is_some()
}

/// What an install is doing, for the row.
#[derive(Debug, Clone, PartialEq)]
pub enum Progress {
    Downloading { done: u64, total: u64 },
    Finishing,
}

impl Progress {
    pub fn label(&self) -> String {
        match self {
            Progress::Downloading { done, total } if *total > 0 => {
                format!("Downloading Link · {}%", (done * 100 / total).min(99))
            }
            Progress::Downloading { done, .. } => {
                format!("Downloading Link · {:.0} MB", *done as f64 / 1e6)
            }
            Progress::Finishing => "Setting up Link…".into(),
        }
    }
}

/// Download and check the pinned CLI into [`dir`]. Never from a test process.
pub async fn install(progress: &(dyn Fn(Progress) + Send + Sync)) -> Result<(), String> {
    if crate::paths::isolated() {
        return Err("Link isn't downloaded from a test process.".into());
    }
    match asset_for(std::env::consts::OS, std::env::consts::ARCH) {
        Some(Install::Binary(asset)) => install_binary(asset, progress).await,
        Some(Install::Npm) => install_npm(progress).await,
        None => Err("Stripe has no link-cli for this computer.".into()),
    }
}

async fn install_binary(
    asset: Asset,
    progress: &(dyn Fn(Progress) + Send + Sync),
) -> Result<(), String> {
    use sha2::Digest as _;
    use tokio::io::AsyncWriteExt as _;
    let here = dir();
    std::fs::create_dir_all(&here).map_err(|e| e.to_string())?;
    let staged = here.join(format!(".download-{}", std::process::id()));
    let url = format!("{RELEASE}/{}", asset.name);
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(1800))
        .user_agent(format!("Trek/{}", crate::VERSION))
        .build()
        .map_err(|e| e.to_string())?;
    let result: Result<(), String> = async {
        let mut resp = client
            .get(&url)
            .send()
            .await
            .map_err(|_| "Couldn't reach GitHub to download Link. Check your connection, then try again.".to_string())?
            .error_for_status()
            .map_err(|e| format!("The download isn't there ({e})."))?;
        let mut out = tokio::fs::File::create(&staged)
            .await
            .map_err(|e| e.to_string())?;
        let mut hasher = sha2::Sha256::new();
        let mut done = 0u64;
        while let Some(chunk) = resp.chunk().await.map_err(|_| "The download was cut off.".to_string())? {
            done += chunk.len() as u64;
            if done > asset.size + 1_000_000 {
                return Err("The download is larger than Link's.".into());
            }
            hasher.update(&chunk);
            out.write_all(&chunk).await.map_err(|e| e.to_string())?;
            progress(Progress::Downloading {
                done,
                total: asset.size,
            });
        }
        out.flush().await.map_err(|e| e.to_string())?;
        drop(out);
        progress(Progress::Finishing);
        let got = hex::encode(hasher.finalize());
        if got != asset.sha256 {
            return Err(format!(
                "The download isn't the link-cli {VERSION} Trek expects (its checksum differs), so Trek didn't keep it."
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
        std::fs::rename(&staged, here.join(exe_name())).map_err(|e| e.to_string())?;
        Ok(())
    }
    .await;
    if result.is_err() {
        let _ = std::fs::remove_file(&staged);
    }
    result
}

async fn install_npm(progress: &(dyn Fn(Progress) + Send + Sync)) -> Result<(), String> {
    progress(Progress::Downloading { done: 0, total: 0 });
    if !crate::node::installed() {
        crate::node::install(&|_| {})
            .await
            .map_err(|e| format!("Trek couldn't set up its Node for Link: {e:#}"))?;
    }
    let here = dir();
    std::fs::create_dir_all(&here).map_err(|e| e.to_string())?;
    let npm = crate::node::bin_dir().join("npm");
    let here2 = here.clone();
    let out = tokio::task::spawn_blocking(move || {
        crate::procs::command(&npm)
            .args([
                "install",
                "--ignore-scripts",
                "--no-audit",
                "--no-fund",
                "--omit=dev",
                "--prefix",
            ])
            .arg(&here2)
            .arg(NPM_PACKAGE)
            .env("PATH", crate::node::bin_dir())
            .stdin(Stdio::null())
            .output()
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("Trek couldn't run npm: {e}"))?;
    progress(Progress::Finishing);
    if !out.status.success() {
        return Err("npm couldn't install Link.".into());
    }
    // npm checked each tarball against the registry; this checks it's the one Trek pinned.
    let lock = std::fs::read_to_string(here.join("node_modules/.package-lock.json"))
        .map_err(|_| "npm left no lockfile to check Link against.".to_string())?;
    let lock: Value = serde_json::from_str(&lock).map_err(|e| e.to_string())?;
    let entry = &lock["packages"]["node_modules/@stripe/link-cli"];
    if entry["version"] != VERSION || entry["integrity"] != NPM_INTEGRITY {
        let _ = std::fs::remove_dir_all(here.join("node_modules"));
        return Err(format!(
            "npm installed a link-cli other than the {VERSION} Trek pinned, so Trek removed it."
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// The session

/// Where Link's session stands, from the Keychain alone (no CLI runs for it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Session {
    None,
    Kept,
    /// Another build of Trek kept it: the user allows access first.
    Locked,
}

pub fn session() -> Session {
    match crate::keychain::read(SESSION) {
        crate::keychain::Lookup::Found(s) if !s.trim().is_empty() => Session::Kept,
        crate::keychain::Lookup::Locked => Session::Locked,
        _ => Session::None,
    }
}

/// Forget the session (Trek's copy).
pub fn forget_session() {
    forget_status();
    let _ = crate::keychain::delete(SESSION);
}

/// Every Link call, one at a time (refresh tokens rotate).
static ONE: Mutex<()> = Mutex::new(());

/// What went wrong, in Link's words where it gave some.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkError {
    /// Link's code (`NOT_AUTHENTICATED`, `POLLING_TIMEOUT`…), or Trek's (`NOT_INSTALLED`,
    /// `LOCKED`, `REFUSED`, `TIMEOUT`, `CANCELLED`, `FAILED`).
    pub code: String,
    pub message: String,
}

impl LinkError {
    fn trek(code: &str, message: impl Into<String>) -> Self {
        LinkError {
            code: code.into(),
            message: message.into(),
        }
    }

    /// Link signed Trek out (its session is gone).
    pub fn signed_out(&self) -> bool {
        self.code == "NOT_AUTHENTICATED" || self.code == "SIGNED_OUT"
    }
}

impl std::fmt::Display for LinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// Commands Trek runs: (command, subcommand).
const COMMANDS: [(&str, &str); 9] = [
    ("auth", "login"),
    ("auth", "logout"),
    ("user-info", "retrieve"),
    ("payment-methods", "list"),
    ("spend-request", "create"),
    ("spend-request", "retrieve"),
    ("spend-request", "request-approval"),
    ("spend-request", "cancel"),
    ("report", ""),
];

/// Flags Trek never passes, wherever they'd go.
const NEVER_FLAGS: [&str; 10] = [
    "--mcp",
    "--use-approval-policy",
    "--approve",
    "--approval-detail",
    "--verbose",
    "--update",
    "--force",
    "--full-output",
    "--auth",
    "--test",
];

/// Commands Trek never runs (the first two words).
const NEVER_COMMANDS: [&str; 13] = [
    "serve",
    "approval-policy",
    "balances",
    "sources",
    "transactions",
    "insights",
    "identity",
    "mpp",
    "demo",
    "onboard",
    "simulate",
    "status",
    "attestations",
];

/// Whether Trek may run `link-cli args…` (its own `--auth` and the format come after). The
/// reason when not.
pub fn allowed(args: &[&str]) -> Result<(), String> {
    let (a, b) = (
        args.first().copied().unwrap_or_default(),
        args.get(1).copied().unwrap_or_default(),
    );
    let known = COMMANDS
        .iter()
        .any(|(c, s)| *c == a && (s.is_empty() || *s == b));
    if !known {
        return Err(format!("Trek doesn't run `link-cli {a} {b}`."));
    }
    let flag = |w: &&&str| {
        NEVER_FLAGS
            .iter()
            .any(|n| w.eq_ignore_ascii_case(n) || w.starts_with(&format!("{n}=")))
    };
    let command = |w: &&&str| NEVER_COMMANDS.iter().any(|n| w.eq_ignore_ascii_case(n));
    if let Some(bad) = args
        .iter()
        .find(flag)
        .or_else(|| args.iter().take(2).find(command))
    {
        return Err(format!("Trek never runs link-cli with {bad}."));
    }
    let includes_card = args
        .windows(2)
        .any(|w| w[0] == "--include" && w[1].split(',').any(|v| v.trim() == "card"));
    if includes_card && !args.contains(&"--output-file") {
        return Err("Card details only ever go to a private file.".into());
    }
    if a == "spend-request" && b == "create" && !args.contains(&"--no-request-approval") {
        return Err("Trek asks for Link's approval itself, after its own card.".into());
    }
    Ok(())
}

/// The environment of each run (see the module's notes): nothing of the user's or an agent's.
fn environment(home: &Path) -> Vec<(String, String)> {
    let mut env = vec![
        ("PATH".to_string(), crate::detect::login_path().to_string()),
        ("HOME".to_string(), home.display().to_string()),
        ("NO_UPDATE_NOTIFIER".to_string(), "1".to_string()),
    ];
    if cfg!(windows) {
        env.push(("USERPROFILE".into(), home.display().to_string()));
        for v in ["SYSTEMROOT", "WINDIR", "TEMP", "TMP", "COMSPEC"] {
            if let Ok(x) = std::env::var(v) {
                env.push((v.into(), x));
            }
        }
    }
    for v in [
        "HTTPS_PROXY",
        "https_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "NO_PROXY",
        "no_proxy",
    ] {
        if let Ok(x) = std::env::var(v) {
            env.push((v.into(), x));
        }
    }
    env
}

/// Trek's private folder for Link's runs.
fn private_root() -> PathBuf {
    crate::paths::data_dir().join("link")
}

/// A folder for one run (`<root>/<kind>-<random>`, 0700 in a 0700 root) that holds the session
/// or a card only while the CLI runs: its files are overwritten, then it's deleted, however the
/// run ends (done, an error, a timeout, a kill, a panic).
struct Scratch(PathBuf);

impl Scratch {
    fn new(root: &Path, kind: &str) -> std::io::Result<Scratch> {
        trek_private::create_dir(root)?;
        let here = root.join(format!("{kind}-{}", uuid::Uuid::new_v4().simple()));
        trek_private::create_dir(&here)?;
        Ok(Scratch(here))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        for entry in std::fs::read_dir(&self.0).into_iter().flatten().flatten() {
            if let Ok(meta) = entry.metadata()
                && meta.is_file()
            {
                let _ = std::fs::write(entry.path(), vec![0u8; meta.len() as usize]);
            }
        }
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What a file was when Trek last hashed it: one put in its place, or written over, differs.
/// The inode's change time is what makes that so: a process can set a file's modification time
/// back after writing over it, but not its change time, which the kernel moves on every write,
/// rename or chmod.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: (i64, i64),
    changed: (i64, i64),
    inode: u64,
    device: u64,
}

/// `None` where the file system gives no change time a process can't set (Windows' metadata
/// through std has none): there the file is hashed before every run.
fn stamp(path: &Path) -> std::io::Result<Option<Stamp>> {
    let meta = std::fs::metadata(path)?;
    #[cfg(unix)]
    let stamp = {
        use std::os::unix::fs::MetadataExt as _;
        Some(Stamp {
            len: meta.len(),
            modified: (meta.mtime(), meta.mtime_nsec()),
            changed: (meta.ctime(), meta.ctime_nsec()),
            inode: meta.ino(),
            device: meta.dev(),
        })
    };
    #[cfg(not(unix))]
    let stamp = {
        let _ = meta;
        None
    };
    Ok(stamp)
}

/// When Trek last found the pinned binary whole: its path and what the file was then.
type Checked = Mutex<Option<(PathBuf, Stamp)>>;

static CHECKED: Checked = Mutex::new(None);

/// Whether the file at `path` is still the build Trek pinned (`sha256`). It's hashed again
/// whenever its size, modification or change time, or inode changed since Trek last found it
/// whole, so a file put in its place or written over is never run; otherwise that's remembered
/// (it's 153 MB). Where no change time can be read it's hashed every time.
fn pinned(path: &Path, sha256: &str, checked: &Checked) -> Result<(), String> {
    use sha2::Digest as _;
    let before = stamp(path).map_err(|e| e.to_string())?;
    let mut last = checked.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(before) = &before
        && last.as_ref().is_some_and(|(p, s)| p == path && s == before)
    {
        return Ok(());
    }
    *last = None;
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    if hex::encode(hasher.finalize()) != sha256 {
        return Err("its checksum differs".into());
    }
    // Remembered only if nothing changed it while it was read.
    if let Some(before) = before
        && stamp(path).is_ok_and(|s| s.as_ref() == Some(&before))
    {
        *last = Some((path.to_path_buf(), before));
    }
    Ok(())
}

/// Refuse to run Trek's installed binary unless it's still the pinned build; one that isn't is
/// removed, so Connect downloads it afresh.
fn check_pinned(program: &Program) -> Result<(), LinkError> {
    let binary = dir().join(exe_name());
    if program.exe != binary {
        return Ok(());
    }
    let pin = match asset_for(std::env::consts::OS, std::env::consts::ARCH) {
        Some(Install::Binary(asset)) => Some(asset.sha256),
        // No binary is pinned for this computer: one there wasn't put there by Trek.
        _ => None,
    };
    if pin.is_some_and(|sha| pinned(&binary, sha, &CHECKED).is_ok()) {
        return Ok(());
    }
    let _ = std::fs::remove_file(&binary);
    Err(LinkError::trek(
        "TAMPERED",
        "Trek's copy of link-cli isn't the one it downloaded (its checksum differs), so Trek removed it without running it. The user connects Link again in Settings › Connections › Link to download it afresh.",
    ))
}

/// What a run gave.
struct Ran {
    stdout: Zeroizing<String>,
    ok: bool,
}

/// How long a call gets.
const CALL_TIMEOUT: Duration = Duration::from_secs(90);
/// How long a sign-in waits for the user in the Link app.
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(11 * 60);

/// Run `link-cli args…` with the session written out for this call alone, then saved back.
/// `on_line` gets each line of its output as it comes (a sign-in's phrase); `cancel` ends it.
fn run(
    args: &[&str],
    format: &str,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
    mut on_line: Option<&mut dyn FnMut(&str)>,
) -> Result<Ran, LinkError> {
    allowed(args).map_err(|e| LinkError::trek("REFUSED", e))?;
    let program = program().ok_or_else(|| {
        LinkError::trek(
            "NOT_INSTALLED",
            "Link isn't installed in Trek. The user connects it in Settings › Connections › Link.",
        )
    })?;
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    check_pinned(&program)?;
    // Anything but a read may change what `status` would say.
    if !matches!(
        (args.first().copied(), args.get(1).copied()),
        (Some("user-info" | "payment-methods"), _) | (Some("spend-request"), Some("retrieve"))
    ) {
        forget_status();
    }
    let signing_in = args.first() == Some(&"auth") && args.get(1) == Some(&"login");
    let session: Option<Zeroizing<String>> = match crate::keychain::read(SESSION) {
        crate::keychain::Lookup::Found(s) if !s.trim().is_empty() => Some(Zeroizing::new(s)),
        crate::keychain::Lookup::Locked => {
            return Err(LinkError::trek(
                "LOCKED",
                "Trek can't read its Link sign-in until the user allows it (Settings › Connections › Link, Allow access).",
            ));
        }
        _ if signing_in => None,
        _ => {
            return Err(LinkError::trek(
                "SIGNED_OUT",
                "Trek isn't signed in to Link. The user signs in in Settings › Connections › Link.",
            ));
        }
    };
    let root = private_root();
    let here = Scratch::new(&root, "run").map_err(|e| LinkError::trek("FAILED", e.to_string()))?;
    let home = root.join("home");
    trek_private::create_dir(&home).map_err(|e| LinkError::trek("FAILED", e.to_string()))?;
    let auth_file = here.path().join("auth.json");
    let result = (|| {
        let auth: Value = match &session {
            Some(s) => serde_json::from_str(s).unwrap_or(Value::Null),
            None => Value::Null,
        };
        let file =
            Zeroizing::new(json!({ "auth": auth, "pendingDeviceAuth": Value::Null }).to_string());
        trek_private::write(&auth_file, file.as_bytes())
            .map_err(|e| LinkError::trek("FAILED", e.to_string()))?;
        drop(file);
        let mut command = crate::procs::command(&program.exe);
        command
            .env_clear()
            .args(&program.lead)
            .args(args)
            .arg("--auth")
            .arg(&auth_file)
            .args(["--format", format])
            .current_dir(here.path())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (k, v) in environment(&home) {
            command.env(k, v);
        }
        let ran = watch(command, timeout, cancel, &mut on_line)?;
        // The session as the CLI left it: refreshed (a new refresh token), new (a sign-in), or
        // gone (Link signed Trek out).
        let after = std::fs::read(&auth_file)
            .ok()
            .map(|b| Zeroizing::new(String::from_utf8_lossy(&b).into_owned()))
            .and_then(|t| serde_json::from_str::<Value>(&t).ok());
        if let Some(after) = after {
            match &after["auth"] {
                Value::Object(_) => {
                    let text = Zeroizing::new(after["auth"].to_string());
                    if session.as_deref().map(|s| s.as_str()) != Some(text.as_str())
                        && let Err(e) = crate::keychain::write(SESSION, &text)
                    {
                        tracing::warn!("couldn't keep Link's session: {e:#}");
                    }
                }
                Value::Null if session.is_some() => forget_session(),
                _ => {}
            }
        }
        Ok(ran)
    })();
    // The session file goes the moment the CLI is done.
    drop(here);
    result
}

/// Run `command`, its output read as it comes, until it ends, times out or is cancelled.
fn watch(
    mut command: std::process::Command,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
    on_line: &mut Option<&mut dyn FnMut(&str)>,
) -> Result<Ran, LinkError> {
    let mut child = command
        .spawn()
        .map_err(|e| LinkError::trek("FAILED", format!("Trek couldn't start link-cli: {e}")))?;
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let out = child.stdout.take();
    let reader = std::thread::spawn(move || {
        if let Some(out) = out {
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        }
    });
    let err = child.stderr.take();
    let err_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut e) = err {
            let _ = e.read_to_end(&mut buf);
        }
        buf
    });
    let started = Instant::now();
    let mut stdout = Zeroizing::new(String::new());
    let mut take = |line: String, stdout: &mut Zeroizing<String>| {
        if let Some(f) = on_line.as_mut() {
            f(&line);
        }
        stdout.push_str(&line);
        stdout.push('\n');
        let mut line = line;
        zeroize::Zeroize::zeroize(&mut line);
    };
    let status = loop {
        while let Ok(line) = rx.try_recv() {
            take(line, &mut stdout);
        }
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(LinkError::trek("CANCELLED", "Cancelled."));
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(LinkError::trek(
                    "TIMEOUT",
                    format!("Link didn't answer within {} seconds.", timeout.as_secs()),
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(LinkError::trek("FAILED", e.to_string())),
        }
    };
    let _ = reader.join();
    while let Ok(line) = rx.try_recv() {
        take(line, &mut stdout);
    }
    let _ = err_reader.join();
    Ok(Ran {
        stdout,
        ok: status.success(),
    })
}

/// A `--format json` answer: the object (the last of an array, as polling commands print), or
/// Link's error.
fn answer(ran: Ran) -> Result<Value, LinkError> {
    let parsed: Option<Value> = serde_json::from_str(ran.stdout.trim()).ok();
    let value = match parsed {
        Some(Value::Array(mut items)) => items.pop().unwrap_or(Value::Null),
        Some(v) => v,
        None => Value::Null,
    };
    let error = value
        .get("code")
        .and_then(Value::as_str)
        .map(|c| (c, &value))
        .or_else(|| {
            value
                .get("error")
                .and_then(|e| e.get("code").and_then(Value::as_str).map(|c| (c, e)))
        });
    if let Some((code, e)) = error.filter(|_| !ran.ok || value.get("ok") == Some(&json!(false))) {
        return Err(LinkError {
            code: code.to_string(),
            message: tidy(e["message"].as_str().unwrap_or("Link refused.")),
        });
    }
    if !ran.ok {
        return Err(LinkError::trek(
            "FAILED",
            "link-cli failed without saying why.",
        ));
    }
    Ok(value)
}

/// Link's words, cleaned for showing: one line, key-shaped strings taken out.
fn tidy(text: &str) -> String {
    let one: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(400)
        .collect();
    crate::scrub::redact_secrets(one.trim())
}

fn call(args: &[&str]) -> Result<Value, LinkError> {
    answer(run(args, "json", CALL_TIMEOUT, None, None)?)
}

// ---------------------------------------------------------------------------------------------
// Commands

/// What the sign-in shows the user: the phrase and where to approve it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phrase {
    pub phrase: String,
    pub url: String,
}

/// Sign in with Link's device flow: `shown` gets the phrase as soon as Link gives it, and this
/// returns once the user approved it in the Link app (the session is then in the Keychain), or
/// it was cancelled, refused or timed out. The CLI polls for itself (`--interval`), so Trek never
/// runs `auth status`.
pub fn sign_in(cancel: &AtomicBool, shown: &mut dyn FnMut(Phrase)) -> Result<(), LinkError> {
    let mut done = false;
    let mut failed: Option<LinkError> = None;
    let mut on_line = |line: &str| {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return;
        };
        match v["type"].as_str() {
            Some("chunk") => {
                let d = &v["data"];
                if d["authenticated"] == json!(true) {
                    done = true;
                } else if let (Some(p), Some(u)) =
                    (d["phrase"].as_str(), d["verification_url"].as_str())
                    && u.starts_with("https://")
                {
                    shown(Phrase {
                        phrase: p.chars().take(80).collect(),
                        url: u.chars().take(400).collect(),
                    });
                }
            }
            Some("error") => {
                failed = Some(LinkError {
                    code: v["error"]["code"].as_str().unwrap_or("FAILED").into(),
                    message: tidy(v["error"]["message"].as_str().unwrap_or("Link refused.")),
                });
            }
            _ => {}
        }
    };
    let args = [
        "auth",
        "login",
        "--client-name",
        CLIENT_NAME,
        "--no-financial-insights",
        "--interval",
        "5",
        "--max-attempts",
        "130",
    ];
    let ran = run(
        &args,
        "jsonl",
        SIGN_IN_TIMEOUT,
        Some(cancel),
        Some(&mut on_line),
    )?;
    if let Some(e) = failed {
        return Err(e);
    }
    if !done || !ran.ok || session() != Session::Kept {
        return Err(LinkError::trek(
            "FAILED",
            "The sign-in didn't finish in Link. Try again.",
        ));
    }
    Ok(())
}

/// Sign out at Link (its refresh token revoked) and forget Trek's copy, whatever Link says.
pub fn sign_out() {
    if session() == Session::Kept
        && let Err(e) = call(&["auth", "logout"])
    {
        tracing::info!("Link's sign-out: {e}");
    }
    forget_session();
}

/// Link's limits for the agent wallet: (limit, used, remaining) in minor units, `None` where
/// Link sets none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Window {
    pub limit: Option<i64>,
    pub used: Option<i64>,
    pub remaining: Option<i64>,
}

/// What `user-info retrieve` says that Trek shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Account {
    pub email: Option<String>,
    pub per_transaction: Window,
    pub daily: Window,
    pub thirty_day: Window,
    /// Link wants the user to verify (`agent_wallet_verification_requirement`): where.
    pub verify_url: Option<String>,
}

impl Account {
    pub fn from_value(v: &Value) -> Account {
        let w = |k: &str| {
            let x = &v["agent_wallet_spend_limits"][k];
            Window {
                limit: x["limit"].as_i64(),
                used: x["used"].as_i64(),
                remaining: x["remaining"].as_i64(),
            }
        };
        let req = &v["agent_wallet_verification_requirement"];
        let verify_url = match req["status"].as_str() {
            Some(s) if !matches!(s, "verified" | "not_required" | "none") => req["action_url"]
                .as_str()
                .filter(|u| u.starts_with("https://"))
                .map(str::to_string),
            _ => None,
        };
        Account {
            email: v["email"]
                .as_str()
                .or(v["user"]["email"].as_str())
                .map(str::to_string),
            per_transaction: w("per_transaction"),
            daily: w("daily"),
            thirty_day: w("thirty_day"),
            verify_url,
        }
    }
}

pub fn account() -> Result<Account, LinkError> {
    call(&["user-info", "retrieve"]).map(|v| Account::from_value(&v))
}

/// A payment method, as much as Trek ever shows of one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Method {
    pub id: String,
    pub brand: String,
    pub last4: String,
    pub default: bool,
}

pub fn methods_from(v: &Value) -> Vec<Method> {
    let list = v
        .as_array()
        .or_else(|| v["data"].as_array())
        .or_else(|| v["payment_methods"].as_array())
        .cloned()
        .unwrap_or_default();
    list.iter()
        .filter_map(|m| {
            Some(Method {
                id: m["id"].as_str()?.to_string(),
                brand: m["card_details"]["brand"]
                    .as_str()
                    .or(m["type"].as_str())
                    .unwrap_or("card")
                    .to_string(),
                last4: m["card_details"]["last4"]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .filter(char::is_ascii_digit)
                    .take(4)
                    .collect(),
                default: m["is_default"].as_bool().or(m["default"].as_bool()) == Some(true),
            })
        })
        .collect()
}

pub fn methods() -> Result<Vec<Method>, LinkError> {
    // An array prints as itself; `answer` would take its last element.
    let ran = run(
        &["payment-methods", "list"],
        "json",
        CALL_TIMEOUT,
        None,
        None,
    )?;
    let v: Value = serde_json::from_str(ran.stdout.trim()).unwrap_or(Value::Null);
    if !ran.ok {
        return answer(ran).map(|_| vec![]);
    }
    Ok(methods_from(&v))
}

/// How long [`status`] keeps what Link said.
pub const STATUS_FRESH: Duration = Duration::from_secs(60);

type Status = (Instant, Account, Vec<Method>);

static STATUS: Mutex<Option<Status>> = Mutex::new(None);

fn forget_status() {
    *STATUS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Link's limits and payment methods, for an agent's `link_status`: read from Link at most once
/// a [`STATUS_FRESH`] (and again after anything that may change them), so an agent asking over
/// and over doesn't make Trek run the CLI, and write its sign-in out, each time.
pub fn status() -> (Result<Account, LinkError>, Result<Vec<Method>, LinkError>) {
    if let Some((at, account, methods)) = STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone()
        && at.elapsed() < STATUS_FRESH
    {
        return (Ok(account), Ok(methods));
    }
    let (account, methods) = (account(), methods());
    if let (Ok(a), Ok(m)) = (&account, &methods) {
        *STATUS.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((Instant::now(), a.clone(), m.clone()));
    }
    (account, methods)
}

/// What a purchase is for: the credential the checkout takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Credential {
    /// A one-time virtual card, filled into the checkout's card fields.
    Card,
    /// A Link Pay Token, for a Stripe checkout that offers it.
    LinkPayToken,
}

impl Credential {
    pub fn key(self) -> &'static str {
        match self {
            Credential::Card => "card",
            Credential::LinkPayToken => "link_pay_token",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub unit_amount: i64,
    pub quantity: i64,
}

/// What an agent asks to buy (`purchase_request`), checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub merchant_name: String,
    pub merchant_url: String,
    pub amount: i64,
    pub currency: String,
    pub items: Vec<Item>,
    /// (type, display text, amount).
    pub totals: Vec<(String, String, i64)>,
    pub credential: Credential,
    pub merchant_account_id: Option<String>,
    pub why: String,
}

/// The most a purchase may be (Link's own cap is $500).
const MAX_AMOUNT: i64 = 10_000_000;
const TOTAL_TYPES: [&str; 12] = [
    "subtotal",
    "tax",
    "total",
    "items_base_amount",
    "items_discount",
    "discount",
    "fulfillment",
    "shipping",
    "fee",
    "gift_wrap",
    "tip",
    "store_credit",
];

/// One line of text an agent wrote, made safe for a `key:value,…` argument and a card: no
/// commas, colons or control characters, and not too long.
fn plain(s: &str, max: usize) -> String {
    s.chars()
        .map(|c| {
            if c.is_control() || c == ',' || c == ':' {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        // Never read as one of the CLI's flags.
        .trim_start_matches('-')
        .trim()
        .chars()
        .take(max)
        .collect()
}

impl Ask {
    pub fn from_args(a: &Value) -> Result<Ask, String> {
        let text = |k: &str| a[k].as_str().map(str::trim).unwrap_or_default();
        let credential = match text("credential") {
            "" | "card" => Credential::Card,
            "link_pay_token" => Credential::LinkPayToken,
            other => {
                return Err(format!(
                    "credential is card or link_pay_token, not {other}."
                ));
            }
        };
        let merchant_name = plain(text("merchant_name"), 120);
        let merchant_url = text("merchant_url").to_string();
        if merchant_name.is_empty() {
            return Err("merchant_name is needed.".into());
        }
        if super::domain(&merchant_url).is_none() {
            return Err("merchant_url must be the checkout's https address.".into());
        }
        let amount = a["amount"].as_i64().unwrap_or(0);
        if amount <= 0 || amount > MAX_AMOUNT {
            return Err("amount is the total in minor units (cents), above zero.".into());
        }
        let currency = text("currency").to_ascii_lowercase();
        if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_alphabetic()) {
            return Err("currency is a three-letter code (usd).".into());
        }
        let why = plain(text("why"), 400);
        if why.len() < 10 {
            return Err("why says what this purchase is for, for the user.".into());
        }
        let items: Vec<Item> = a["line_items"]
            .as_array()
            .map(|l| {
                l.iter()
                    .take(50)
                    .filter_map(|i| {
                        let name = plain(i["name"].as_str()?, 120);
                        (!name.is_empty()).then(|| Item {
                            name,
                            unit_amount: i["unit_amount"].as_i64().unwrap_or(0).max(0),
                            quantity: i["quantity"].as_i64().unwrap_or(1).clamp(1, 10_000),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut totals: Vec<(String, String, i64)> = a["totals"]
            .as_array()
            .map(|l| {
                l.iter()
                    .take(20)
                    .filter_map(|t| {
                        let kind = t["type"].as_str()?.to_string();
                        TOTAL_TYPES.contains(&kind.as_str()).then(|| {
                            (
                                kind.clone(),
                                plain(t["display_text"].as_str().unwrap_or(&kind), 60),
                                t["amount"].as_i64().unwrap_or(0),
                            )
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        if !totals.iter().any(|t| t.0 == "total") {
            totals.push(("total".into(), "Total".into(), amount));
        }
        let merchant_account_id = Some(text("merchant_account_id"))
            .filter(|s| !s.is_empty())
            .map(|s| plain(s, 80));
        if credential == Credential::LinkPayToken && merchant_account_id.is_none() {
            return Err("A Link Pay Token needs merchant_account_id (the page's data-stripe-merchant-account).".into());
        }
        Ok(Ask {
            merchant_name,
            merchant_url,
            amount,
            currency,
            items,
            totals,
            credential,
            merchant_account_id,
            why,
        })
    }

    /// What Link's approval screen says (at least 100 characters, as Link asks).
    pub fn context(&self) -> String {
        let mut c = format!(
            "{} Bought from {} ({}) for {}, asked by an agent in Trek and approved by the user on Trek's own card first.",
            self.why,
            self.merchant_name,
            super::domain(&self.merchant_url).unwrap_or_default(),
            super::money(self.amount, &self.currency)
        );
        while c.len() < 100 {
            c.push_str(" Trek checks its spending limits before asking Link.");
        }
        c.chars().take(1000).collect()
    }

    /// `spend-request create`'s arguments, with Trek's id as the idempotency key.
    pub fn create_args(&self, id: &str) -> Vec<String> {
        let mut args: Vec<String> = [
            "spend-request",
            "create",
            "--no-request-approval",
            "--idempotency-key",
            id,
            "--credential-type",
            self.credential.key(),
            "--amount",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        args.push(self.amount.to_string());
        args.extend(["--currency".into(), self.currency.clone()]);
        match self.credential {
            Credential::Card => {
                args.extend(["--merchant-name".into(), self.merchant_name.clone()]);
                args.extend(["--merchant-url".into(), self.merchant_url.clone()]);
            }
            Credential::LinkPayToken => {
                args.extend([
                    "--merchant-account-id".into(),
                    self.merchant_account_id.clone().unwrap_or_default(),
                ]);
            }
        }
        args.extend(["--context".into(), self.context()]);
        for i in &self.items {
            args.push("--line-item".into());
            args.push(format!(
                "name:{},unit_amount:{},quantity:{}",
                i.name, i.unit_amount, i.quantity
            ));
        }
        for (kind, shown, amount) in &self.totals {
            args.push("--total".into());
            args.push(format!("type:{kind},display_text:{shown},amount:{amount}"));
        }
        args
    }
}

/// What to do next, from a spend request's status (Stripe says to branch on `resolution`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    /// Created: Trek's own card is up.
    Created,
    /// Waiting on the user in the Link app.
    InLink {
        approval_url: Option<String>,
    },
    /// A 3-D Secure check that resumes by itself.
    BankCheck {
        action_url: Option<String>,
    },
    /// Link needs something only the user can do; this request is over.
    NeedsAction {
        message: String,
        action_url: Option<String>,
    },
    Approved,
    Done,
    Failed {
        code: String,
        decline: String,
    },
    /// Denied, expired or canceled.
    Ended(String),
}

impl Stage {
    pub fn finished(&self) -> bool {
        matches!(
            self,
            Stage::NeedsAction { .. } | Stage::Done | Stage::Failed { .. } | Stage::Ended(_)
        )
    }
}

/// A spend request as Link reports it: what Trek's card shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpendRequest {
    pub id: String,
    pub status: String,
    pub amount: i64,
    /// What Link may charge up to: the amount plus any buffer it added.
    pub ceiling: i64,
    pub currency: String,
    pub merchant_name: String,
    pub merchant_url: String,
    pub credential_type: String,
    pub items: Vec<Item>,
    pub totals: Vec<(String, String, i64)>,
    pub approval_url: Option<String>,
    pub next_action: Option<Value>,
    pub failure: Option<(String, String)>,
    pub card_brand: String,
    pub card_last4: String,
    pub method_id: String,
}

fn https(v: &Value) -> Option<String> {
    v.as_str()
        .filter(|u| u.starts_with("https://"))
        .map(|u| u.chars().take(600).collect())
}

impl SpendRequest {
    pub fn from_value(v: &Value) -> SpendRequest {
        let v = v.get("spend_request").unwrap_or(v);
        let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        let amount = v["amount"].as_i64().unwrap_or(0);
        let buffer = v["buffer_amount"].as_i64().unwrap_or(0).max(0);
        SpendRequest {
            id: s("id"),
            status: s("status"),
            amount,
            ceiling: amount + buffer,
            currency: s("currency"),
            merchant_name: plain(&s("merchant_name"), 120),
            merchant_url: s("merchant_url"),
            credential_type: s("credential_type"),
            items: v["line_items"]
                .as_array()
                .map(|l| {
                    l.iter()
                        .take(50)
                        .map(|i| Item {
                            name: plain(i["name"].as_str().unwrap_or_default(), 120),
                            unit_amount: i["unit_amount"].as_i64().unwrap_or(0),
                            quantity: i["quantity"].as_i64().unwrap_or(1),
                        })
                        .collect()
                })
                .unwrap_or_default(),
            totals: v["totals"]
                .as_array()
                .map(|l| {
                    l.iter()
                        .take(20)
                        .map(|t| {
                            (
                                t["type"].as_str().unwrap_or_default().to_string(),
                                plain(t["display_text"].as_str().unwrap_or_default(), 60),
                                t["amount"].as_i64().unwrap_or(0),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default(),
            approval_url: https(&v["approval_url"]).or_else(|| https(&v["approval_link"])),
            next_action: v.get("next_action").filter(|n| !n.is_null()).cloned(),
            failure: v
                .get("payment_status_details")
                .filter(|d| !d.is_null())
                .map(|d| {
                    (
                        d["code"].as_str().unwrap_or_default().to_string(),
                        d["decline_code"].as_str().unwrap_or_default().to_string(),
                    )
                }),
            card_brand: s("card_brand"),
            card_last4: s("card_last4")
                .chars()
                .filter(char::is_ascii_digit)
                .take(4)
                .collect(),
            method_id: s("payment_method_id"),
        }
    }

    pub fn stage(&self) -> Stage {
        let action = self.next_action.as_ref();
        let resolution = action
            .and_then(|a| a["resolution"].as_str())
            .unwrap_or_default();
        let action_url = action.and_then(|a| https(&a["action_url"]));
        match self.status.as_str() {
            "created" => Stage::Created,
            "pending_approval" => Stage::InLink {
                approval_url: self.approval_url.clone(),
            },
            "requires_action" if resolution == "auto_resume" => Stage::BankCheck { action_url },
            "requires_action" => Stage::NeedsAction {
                message: plain(
                    action
                        .and_then(|a| a["display_message"].as_str())
                        .unwrap_or(
                            "Link needs you to do something before this purchase can go on.",
                        ),
                    300,
                ),
                action_url,
            },
            "approved" => Stage::Approved,
            "submitted" | "succeeded" => Stage::Done,
            "failed" => {
                let (code, decline) = self.failure.clone().unwrap_or_default();
                Stage::Failed { code, decline }
            }
            other => Stage::Ended(if other.is_empty() {
                "unknown".into()
            } else {
                plain(other, 40)
            }),
        }
    }
}

/// Create the spend request, without asking Link's approval yet (Trek's card comes first). A
/// repeat with the same `id` returns the one made before.
pub fn create(ask: &Ask, id: &str) -> Result<SpendRequest, LinkError> {
    let args = ask.create_args(id);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    match call(&refs) {
        Ok(v) => Ok(SpendRequest::from_value(&v)),
        // Made already (Trek retried): Link hands back the original.
        Err(e) if e.code.contains("duplicate_spend_request") => {
            Err(LinkError::trek("DUPLICATE", e.message))
        }
        Err(e) => Err(e),
    }
}

pub fn retrieve(id: &str) -> Result<SpendRequest, LinkError> {
    check_id(id)?;
    call(&["spend-request", "retrieve", id]).map(|v| SpendRequest::from_value(&v))
}

/// Ask Link to push the request to the user's Link app: where they can approve it.
pub fn request_approval(id: &str) -> Result<Option<String>, LinkError> {
    check_id(id)?;
    call(&["spend-request", "request-approval", id])
        .map(|v| https(&v["approval_url"]).or_else(|| https(&v["approval_link"])))
}

pub fn cancel(id: &str) -> Result<(), LinkError> {
    check_id(id)?;
    call(&["spend-request", "cancel", id]).map(|_| ())
}

fn check_id(id: &str) -> Result<(), LinkError> {
    let ok = id.starts_with("lsrq_")
        && id.len() < 100
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    ok.then_some(())
        .ok_or_else(|| LinkError::trek("REFUSED", "That isn't a Link spend request id."))
}

/// A one-time card, in memory only. Its number and CVC are registered for scrubbing the moment
/// they're read.
pub struct Card {
    pub number: Zeroizing<String>,
    pub cvc: Zeroizing<String>,
    pub exp_month: u8,
    pub exp_year: u16,
    pub name: Zeroizing<String>,
    pub postal: Zeroizing<String>,
    pub brand: String,
    pub last4: String,
}

impl std::fmt::Debug for Card {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Card({} ····{})", self.brand, self.last4)
    }
}

impl Card {
    /// `MM / YY`, as most checkouts take it.
    pub fn expiry(&self) -> Zeroizing<String> {
        Zeroizing::new(format!(
            "{:02} / {:02}",
            self.exp_month,
            self.exp_year % 100
        ))
    }

    pub fn from_file_json(text: &str, brand: &str) -> Option<Card> {
        let v: Value = serde_json::from_str(text).ok()?;
        let c = &v["card"];
        let number: String = c["number"]
            .as_str()?
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        if !(12..=19).contains(&number.len()) {
            return None;
        }
        let year = c["exp_year"].as_u64().unwrap_or(0) as u16;
        let last4 = number[number.len() - 4..].to_string();
        let addr = &c["billing_address"];
        Some(Card {
            cvc: Zeroizing::new(
                c["cvc"]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .filter(char::is_ascii_digit)
                    .take(4)
                    .collect(),
            ),
            exp_month: c["exp_month"].as_u64().unwrap_or(0).min(12) as u8,
            exp_year: if year < 100 { 2000 + year } else { year },
            name: Zeroizing::new(
                addr["name"]
                    .as_str()
                    .or(c["name"].as_str())
                    .map(|n| plain(n, 80))
                    .unwrap_or_default(),
            ),
            postal: Zeroizing::new(
                addr["postal_code"]
                    .as_str()
                    .map(|p| plain(p, 12))
                    .unwrap_or_default(),
            ),
            brand: c["brand"].as_str().unwrap_or(brand).to_string(),
            last4,
            number: Zeroizing::new(number),
        })
    }
}

/// The approved request's card: written by the CLI to a private file (0600, a folder of Trek's
/// own), read into memory, the file deleted at once. Stdout keeps only the brand and last four.
pub fn card(id: &str) -> Result<Card, LinkError> {
    check_id(id)?;
    let folder = Scratch::new(&private_root(), "card")
        .map_err(|e| LinkError::trek("FAILED", e.to_string()))?;
    let file = folder.path().join("card.json");
    let path = file.display().to_string();
    let result = (|| {
        let ran = run(
            &[
                "spend-request",
                "retrieve",
                id,
                "--include",
                "card",
                "--output-file",
                &path,
            ],
            "json",
            CALL_TIMEOUT,
            None,
            None,
        )?;
        let shown = answer(ran)?;
        let brand = shown["card_brand"]
            .as_str()
            .or(shown["card"]["brand"].as_str())
            .unwrap_or("card")
            .to_string();
        let text = Zeroizing::new(std::fs::read_to_string(&file).map_err(|_| {
            LinkError::trek(
                "FAILED",
                "Link didn't write the card to Trek's private file.",
            )
        })?);
        let card = Card::from_file_json(&text, &brand).ok_or_else(|| {
            LinkError::trek("FAILED", "Link's card file wasn't one Trek can read.")
        })?;
        crate::secrets::remember_value("LINK_CARD_NUMBER", &card.number);
        if !crate::secrets::too_short_to_scrub(&card.cvc) {
            crate::secrets::remember_value("LINK_CARD_CVC", &card.cvc);
        }
        Ok(card)
    })();
    // Overwritten, then deleted: the number lives on only in Trek's memory.
    drop(folder);
    result
}

/// The approved request's Link Pay Token (valid 30 minutes): read from the CLI's output by Trek
/// alone, registered for scrubbing.
pub fn pay_token(id: &str) -> Result<Zeroizing<String>, LinkError> {
    check_id(id)?;
    let v = call(&[
        "spend-request",
        "retrieve",
        id,
        "--include",
        "link_pay_token",
    ])?;
    let token = v["link_pay_token"]
        .as_str()
        .or(v["link_pay_token"]["token"].as_str())
        .or(v["credential"]["link_pay_token"].as_str())
        .filter(|t| !t.is_empty() && t.len() < 4096)
        .ok_or_else(|| LinkError::trek("FAILED", "Link gave no Pay Token for this request."))?;
    let token = Zeroizing::new(token.to_string());
    crate::secrets::remember_value("LINK_PAY_TOKEN", &token);
    Ok(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "trek-link-{name}-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_pinned_binary_is_checked_before_each_run() {
        use sha2::Digest as _;
        let dir = temp_folder("pin");
        let exe = dir.join("link-cli");
        let pinned_bytes = b"the build Trek pinned";
        let wrapper = b"a wrapper not pinned!";
        assert_eq!(pinned_bytes.len(), wrapper.len());
        std::fs::write(&exe, pinned_bytes).unwrap();
        let want = hex::encode(sha2::Sha256::digest(pinned_bytes));
        let checked = Checked::default();
        assert_eq!(pinned(&exe, &want, &checked), Ok(()));
        assert_eq!(pinned(&exe, &want, &checked), Ok(()), "remembered");
        // Another file moved into its place, the same size.
        let other = dir.join("other");
        std::fs::write(&other, wrapper).unwrap();
        std::fs::rename(&other, &exe).unwrap();
        assert!(pinned(&exe, &want, &checked).is_err());
        // The pinned build back, then written over where it is.
        std::fs::write(&exe, pinned_bytes).unwrap();
        assert_eq!(pinned(&exe, &want, &checked), Ok(()));
        // Written over in place, its modification time then put back as it was: same size,
        // same inode, same mtime. Only the change time (which no process can set) tells.
        let was = std::fs::metadata(&exe).unwrap().modified().unwrap();
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(&exe, wrapper).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&exe)
            .unwrap()
            .set_modified(was)
            .unwrap();
        assert_eq!(std::fs::metadata(&exe).unwrap().modified().unwrap(), was);
        assert!(pinned(&exe, &want, &checked).is_err());
        assert!(pinned(&dir.join("missing"), &want, &checked).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_run_s_folder_goes_however_the_run_ends() {
        let root = temp_folder("scratch");
        let made = std::panic::catch_unwind(|| {
            let run = Scratch::new(&root, "run").unwrap();
            std::fs::write(run.path().join("auth.json"), "{}").unwrap();
            assert!(run.path().join("auth.json").exists());
            panic!("link-cli was killed");
        });
        assert!(made.is_err());
        let left: Vec<_> = std::fs::read_dir(&root).unwrap().flatten().collect();
        assert!(left.is_empty(), "{left:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn trek_runs_only_what_keeps_the_user_in_charge() {
        assert!(allowed(&["spend-request", "retrieve", "lsrq_1"]).is_ok());
        assert!(allowed(&["auth", "login", "--client-name", "Trek"]).is_ok());
        assert!(allowed(&["auth", "logout"]).is_ok());
        // It prints the start of the access token.
        assert!(allowed(&["auth", "status"]).is_err());
        // A merchant called "Demo" is a value, not a command.
        assert!(
            allowed(&[
                "spend-request",
                "create",
                "--no-request-approval",
                "--merchant-name",
                "Demo"
            ])
            .is_ok()
        );
        assert!(allowed(&["auth", "status", "--interval", "5"]).is_err());
        // Spending in an agent's hands, or a yes that isn't the user's.
        for bad in [
            &["--mcp"][..],
            &["serve"],
            &["approval-policy", "set"],
            &[
                "spend-request",
                "create",
                "--no-request-approval",
                "--use-approval-policy",
            ],
            &[
                "spend-request",
                "create",
                "--no-request-approval",
                "--approve",
            ],
            &[
                "spend-request",
                "create",
                "--no-request-approval",
                "--approval-detail",
                "{}",
            ],
            &["spend-request", "retrieve", "lsrq_1", "--verbose"],
            &["spend-request", "retrieve", "lsrq_1", "--include", "card"],
            &[
                "spend-request",
                "retrieve",
                "lsrq_1",
                "--include",
                "card",
                "--output-file",
                "x",
                "--force",
            ],
            &["balances", "list"],
            &["mpp", "pay"],
        ] {
            assert!(allowed(bad).is_err(), "{bad:?}");
        }
        assert!(
            allowed(&["spend-request", "create", "--amount", "100"]).is_err(),
            "Link's approval is asked for after Trek's card"
        );
        assert!(
            allowed(&[
                "spend-request",
                "retrieve",
                "lsrq_1",
                "--include",
                "card",
                "--output-file",
                "/p/card.json"
            ])
            .is_ok()
        );
    }

    #[test]
    fn each_platform_gets_the_pinned_build() {
        let Some(Install::Binary(mac)) = asset_for("macos", "aarch64") else {
            panic!()
        };
        assert_eq!(mac.name, "link-cli-macos-arm64");
        assert_eq!(mac.sha256.len(), 64);
        assert_eq!(asset_for("macos", "x86_64"), Some(Install::Npm));
        assert!(matches!(
            asset_for("windows", "x86_64"),
            Some(Install::Binary(_))
        ));
        assert_eq!(asset_for("windows", "aarch64"), None);
    }

    fn args(v: Value) -> Result<Ask, String> {
        Ask::from_args(&v)
    }

    #[test]
    fn a_purchase_is_checked_before_link_hears_of_it() {
        let ok = args(json!({
            "merchant_name": "Paper, Co: Supplies",
            "merchant_url": "https://paper.example/checkout",
            "amount": 2599, "currency": "USD",
            "line_items": [{"name": "Notebook, A5", "unit_amount": 1299, "quantity": 2}],
            "why": "Notebooks for the team offsite"
        }))
        .unwrap();
        assert_eq!(ok.currency, "usd");
        assert_eq!(
            ok.merchant_name, "Paper Co Supplies",
            "no commas or colons reach the CLI"
        );
        assert_eq!(
            plain("--approve", 40),
            "approve",
            "a value never reads as a flag"
        );
        assert_eq!(ok.totals, vec![("total".into(), "Total".into(), 2599)]);
        let a = ok.create_args("trek_p1");
        assert!(a.contains(&"--no-request-approval".to_string()));
        assert!(a.contains(&"name:Notebook A5,unit_amount:1299,quantity:2".to_string()));
        assert!(ok.context().len() >= 100);
        let refs: Vec<&str> = a.iter().map(String::as_str).collect();
        assert!(allowed(&refs).is_ok());

        assert!(args(json!({"merchant_name": "x", "merchant_url": "http://x.example", "amount": 1, "currency": "usd", "why": "a reason here"})).is_err());
        assert!(args(json!({"merchant_name": "x", "merchant_url": "https://x.example", "amount": 0, "currency": "usd", "why": "a reason here"})).is_err());
        assert!(args(json!({"merchant_name": "x", "merchant_url": "https://x.example", "amount": 5, "currency": "usd", "why": ""})).is_err());
        assert!(args(json!({"merchant_name": "x", "merchant_url": "https://x.example", "amount": 5, "currency": "usd", "why": "a reason here", "credential": "link_pay_token"})).is_err());
    }

    #[test]
    fn each_status_maps_to_what_the_card_says() {
        let at = |status: &str, extra: Value| {
            let mut v =
                json!({"id": "lsrq_1", "status": status, "amount": 1000, "currency": "usd"});
            if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
                o.extend(e.clone());
            }
            SpendRequest::from_value(&v).stage()
        };
        assert_eq!(at("created", json!({})), Stage::Created);
        assert_eq!(
            at(
                "pending_approval",
                json!({"approval_url": "https://app.link.com/a"})
            ),
            Stage::InLink {
                approval_url: Some("https://app.link.com/a".into())
            }
        );
        assert!(matches!(
            at(
                "requires_action",
                json!({"next_action": {"type": "three_d_secure", "resolution": "auto_resume", "action_url": "https://bank.example/3ds"}})
            ),
            Stage::BankCheck { .. }
        ));
        assert!(matches!(
            at("requires_action", json!({"next_action": {"type": "re_authorize", "resolution": "new_request", "display_message": "The total changed."}})),
            Stage::NeedsAction { ref message, .. } if message == "The total changed."
        ));
        assert_eq!(at("approved", json!({})), Stage::Approved);
        assert_eq!(at("succeeded", json!({})), Stage::Done);
        assert_eq!(
            at(
                "failed",
                json!({"payment_status_details": {"code": "card_declined", "decline_code": "insufficient_funds"}})
            ),
            Stage::Failed {
                code: "card_declined".into(),
                decline: "insufficient_funds".into()
            }
        );
        assert_eq!(at("expired", json!({})), Stage::Ended("expired".into()));
        // An approval link that isn't https never shows.
        assert_eq!(
            at(
                "pending_approval",
                json!({"approval_url": "javascript:alert(1)"})
            ),
            Stage::InLink { approval_url: None }
        );
        let buffered = SpendRequest::from_value(&json!({"amount": 1000, "buffer_amount": 150}));
        assert_eq!(buffered.ceiling, 1150);
    }

    #[test]
    fn a_card_file_is_read_and_its_debug_says_nothing() {
        // A test number made from parts, never written whole.
        let number = format!("{}{}{}{}", "4242", "4242", "4242", "4242");
        let text =
            json!({"card": {"number": number, "cvc": "123", "exp_month": 4, "exp_year": 2031,
            "billing_address": {"name": "Pat Doe", "postal_code": "02115"}}})
            .to_string();
        let card = Card::from_file_json(&text, "visa").unwrap();
        assert_eq!(card.last4, "4242");
        assert_eq!(card.expiry().as_str(), "04 / 31");
        let shown = format!("{card:?}");
        assert!(
            !shown.contains(&number) && !shown.contains("123"),
            "{shown}"
        );
        assert!(Card::from_file_json("{\"card\": {\"number\": \"12\"}}", "visa").is_none());
    }

    #[test]
    fn link_errors_are_read_from_its_json() {
        let ran = |s: &str, ok| Ran {
            stdout: Zeroizing::new(s.into()),
            ok,
        };
        let e = answer(ran(
            r#"{"code":"NOT_AUTHENTICATED","message":"Not logged in","cta":"x"}"#,
            false,
        ))
        .unwrap_err();
        assert!(e.signed_out());
        let v = answer(ran(
            r#"[{"id":"lsrq_1"},{"id":"lsrq_1","status":"approved"}]"#,
            true,
        ))
        .unwrap();
        assert_eq!(v["status"], "approved");
        let account = Account::from_value(&json!({"email": "pat@example.com",
            "agent_wallet_spend_limits": {"daily": {"limit": 50000, "used": 1000, "remaining": 49000}, "per_transaction": {"limit": null}},
            "agent_wallet_verification_requirement": {"status": "required", "action_url": "https://app.link.com/verify"}}));
        assert_eq!(account.daily.used, Some(1000));
        assert_eq!(account.per_transaction.limit, None);
        assert_eq!(
            account.verify_url.as_deref(),
            Some("https://app.link.com/verify")
        );
    }
}
