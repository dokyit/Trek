//! Where each provider stands, and fetching a value from it. Trek runs each provider's own CLI
//! (`op`, `bw`, `bws`) as a child of its own, with no terminal: what a provider asks of the user
//! (1Password's Touch ID, say) it asks itself. Tokens Trek holds for a provider (a 1Password
//! service account, a Bitwarden Secrets Manager access token) live in the build-tied Keychain
//! store under `provider-token:` and nowhere else; Bitwarden's session key, which unlocks the
//! whole vault, lives in Trek's memory alone and goes when Trek quits or the user locks it.
//!
//! The CLIs take those as environment variables, which another program of the user's can read
//! for as long as the CLI runs (`ps -E`; on Linux `/proc/<pid>/environ`). Trek's own rule
//! refuses an agent's command that does (`permission_rules::own_secrets`); a script the agent
//! writes and runs is out of its reach. The master password goes to `bw` in a file instead.
//!
//! Spike (2026-12-10, `op` 2.43.0 with no controlling terminal): `op` doesn't need a tty. With
//! no 1Password app it fails at once (`[ERROR] <date> <time> connecting to desktop app: …`,
//! exit 1), and with a service-account token it never talks to the app. What the app's
//! authorization prompt names for a process with no terminal, and how long it lasts, 1Password
//! doesn't document and couldn't be seen here (no 1Password account on the test Mac): the
//! prompt is 1Password's own gate, and Trek's card comes before it either way.

use super::{Provider, Reference};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

/// The Keychain's name for a Trek secret's value (`keychain://NAME`).
pub fn keychain_account(name: &str) -> String {
    format!("ref:{name}")
}

/// The Keychain's name for 1Password's service-account token.
pub const OP_TOKEN: &str = "provider-token:1password-service-account";
/// The Keychain's name for Bitwarden Secrets Manager's access token.
pub const BWS_TOKEN: &str = "provider-token:bws-access-token";

/// How long a provider gets to hand over a value: 1Password's prompt waits on the user.
const FETCH_TIMEOUT: Duration = Duration::from_secs(180);
/// How long a status check gets.
const STATUS_TIMEOUT: Duration = Duration::from_secs(20);

/// Where a test or the isolated app keeps stand-in CLIs (`op`, `bw`, `bws`): looked in first,
/// and only in an isolated profile, never a user's.
pub const TEST_BIN_ENV: &str = "TREK_SECRETS_BIN";

/// The provider's program, if it's on this computer.
pub fn program(provider: Provider) -> Option<PathBuf> {
    let name = provider.program()?;
    if (cfg!(test) || crate::paths::isolated())
        && let Some(dir) = std::env::var_os(TEST_BIN_ENV)
    {
        let path = PathBuf::from(dir).join(name);
        return path.is_file().then_some(path);
    }
    // Asked again as the system has it now: a CLI winget just installed is on the user's Path
    // before Trek's own PATH has it.
    crate::detect::which_now(name)
}

/// How long an install gets: Homebrew may bring itself up to date first.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(600);

/// A package manager that installs a provider's CLI with no questions: Homebrew on a Mac
/// (1Password's is a cask of the bare `op`, Bitwarden's a formula; neither asks for a password),
/// winget on Windows. Bitwarden Secrets Manager's `bws` is in neither, and Linux's managers
/// want a password in a terminal: those are installed by hand, from the provider's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Installer {
    /// The program, looked for on PATH.
    pub program: &'static str,
    /// As a button names it ("Install with Homebrew").
    pub name: &'static str,
    pub args: &'static [&'static str],
}

/// How `provider`'s CLI is installed on `os` (`std::env::consts::OS`), if Trek can do it.
pub fn installer_on(os: &str, provider: Provider) -> Option<Installer> {
    const BREW: &str = "brew";
    const WINGET: &str = "winget";
    let winget = |id: &'static [&'static str]| Installer {
        program: WINGET,
        name: "winget",
        args: id,
    };
    match (os, provider) {
        ("macos", Provider::OnePassword) => Some(Installer {
            program: BREW,
            name: "Homebrew",
            args: &["install", "--cask", "1password-cli"],
        }),
        ("macos", Provider::Bitwarden) => Some(Installer {
            program: BREW,
            name: "Homebrew",
            args: &["install", "bitwarden-cli"],
        }),
        ("windows", Provider::OnePassword) => Some(winget(&[
            "install",
            "--exact",
            "--id",
            "AgileBits.1Password.CLI",
            "--accept-source-agreements",
            "--accept-package-agreements",
            "--disable-interactivity",
        ])),
        ("windows", Provider::Bitwarden) => Some(winget(&[
            "install",
            "--exact",
            "--id",
            "Bitwarden.CLI",
            "--accept-source-agreements",
            "--accept-package-agreements",
            "--disable-interactivity",
        ])),
        _ => None,
    }
}

/// How `provider`'s CLI is installed here, when its package manager is on this computer.
pub fn installer(provider: Provider) -> Option<Installer> {
    installer_on(std::env::consts::OS, provider)
        .filter(|i| crate::detect::which_now(i.program).is_some())
}

/// Install `provider`'s CLI with its package manager ([`installer`]), and say why not when it
/// didn't go: Homebrew's or winget's own last line.
pub fn install(provider: Provider) -> Result<(), String> {
    let Some(how) = installer_on(std::env::consts::OS, provider) else {
        return Err(format!(
            "Trek can't install {}'s CLI here: get it from {}'s page.",
            provider.name(),
            provider.name()
        ));
    };
    let Some(program) = crate::detect::which_now(how.program) else {
        return Err(format!("{} isn't on this computer.", how.name));
    };
    cli(
        &program,
        how.args,
        &[
            // Neither waits on a question nor stops to bring every formula up to date.
            ("NONINTERACTIVE", "1"),
            ("HOMEBREW_NO_AUTO_UPDATE", "1"),
            ("HOMEBREW_NO_ENV_HINTS", "1"),
        ],
        INSTALL_TIMEOUT,
    )
    .map(|_| ())
    .and_then(|()| match program_of(provider) {
        Some(_) => Ok(()),
        None => Err(format!(
            "{} finished, but {} isn't on the PATH yet. Restart Trek, then check again.",
            how.name,
            provider.program().unwrap_or_default()
        )),
    })
}

/// [`program`], skipping the stand-in folder: whether the real CLI is there now.
fn program_of(provider: Provider) -> Option<PathBuf> {
    provider.program().and_then(crate::detect::which_now)
}

/// What a CLI said: its standard output, or why it failed (its own words, cleaned).
fn cli(
    program: &std::path::Path,
    args: &[&str],
    env: &[(&str, &str)],
    timeout: Duration,
) -> Result<Zeroizing<String>, String> {
    let mut command = crate::procs::command(program);
    command
        .args(args)
        .env("PATH", crate::detect::login_path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in env {
        command.env(k, v);
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("Trek couldn't start {}: {e}", program.display()))?;
    // Each stream on its own thread: one that fills its pipe can't hold up the other.
    let drain = |stream: Option<Box<dyn std::io::Read + Send>>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut s) = stream {
                let _ = s.read_to_end(&mut buf);
            }
            buf
        })
    };
    use std::io::Read as _;
    let out = drain(
        child
            .stdout
            .take()
            .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
    );
    let err = drain(
        child
            .stderr
            .take()
            .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
    );
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{} didn't answer within {} seconds.",
                    name_of(program),
                    timeout.as_secs()
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(40)),
            Err(e) => return Err(e.to_string()),
        }
    };
    let (o, e) = (
        out.join().unwrap_or_default(),
        err.join().unwrap_or_default(),
    );
    let stdout = Zeroizing::new(String::from_utf8_lossy(&o).into_owned());
    if status.success() {
        return Ok(stdout);
    }
    Err(
        said(&String::from_utf8_lossy(&e), &stdout).unwrap_or_else(|| {
            format!(
                "{} stopped with {}.",
                name_of(program),
                status
                    .code()
                    .map_or("a signal".to_string(), |c| format!("code {c}"))
            )
        }),
    )
}

fn name_of(program: &std::path::Path) -> String {
    program
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A CLI's error in its own words, on one line: `op`'s `[ERROR] 2026/12/10 17:35:05 ` prefix
/// and colour codes gone, and anything Trek knows to be secret taken out.
fn said(stderr: &str, stdout: &str) -> Option<String> {
    let text = if stderr.trim().is_empty() {
        stdout
    } else {
        stderr
    };
    let line = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("Using configuration at"))
        .rfind(|l| l.contains("[ERROR]") || l.to_ascii_lowercase().contains("error"))
        .or_else(|| text.lines().map(str::trim).rfind(|l| !l.is_empty()))?;
    let mut line = strip_ansi(line);
    if let Some(rest) = line.strip_prefix("[ERROR]") {
        // `[ERROR] 2026/12/10 17:35:05 message`
        let rest = rest.trim_start();
        let mut words = rest.splitn(3, ' ');
        let (date, time) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
        line = if date.contains('/') && time.contains(':') {
            words.next().unwrap_or("").to_string()
        } else {
            rest.to_string()
        };
    }
    let line: String = line.chars().take(300).collect();
    let line = crate::session_secrets::scrub(&line, &crate::session_secrets::known()).into_owned();
    (!line.is_empty()).then_some(line)
}

fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// A value as a CLI printed it, less the one line break it ends with.
fn value_of(mut text: Zeroizing<String>) -> Zeroizing<String> {
    if text.ends_with('\n') {
        text.pop();
        if text.ends_with('\r') {
            text.pop();
        }
    }
    text
}

// ---- Trek's Keychain ----

/// Save `value` as `keychain://name`.
pub fn keychain_save(name: &str, value: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        crate::session_secrets::valid_name(name),
        "A name is a variable's: letters, digits and _, not starting with a digit."
    );
    anyhow::ensure!(!value.is_empty(), "There's no value to save.");
    crate::keychain::write(&keychain_account(name), value)
}

pub fn keychain_remove(name: &str) {
    let _ = crate::keychain::delete(&keychain_account(name));
}

/// Whether `keychain://name` has a value this build can read: `None` when another build saved
/// it (macOS asks before this one reads it).
pub fn keychain_has(name: &str) -> Option<bool> {
    match crate::keychain::read(&keychain_account(name)) {
        crate::keychain::Lookup::Found(_) => Some(true),
        crate::keychain::Lookup::Missing => Some(false),
        crate::keychain::Lookup::Locked => None,
    }
}

// ---- 1Password ----

/// 1Password as Trek finds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OnePassword {
    NotInstalled,
    /// `op` is here, with a service account's token in Trek: whether 1Password took it.
    ServiceAccount(Result<String, String>),
    /// `op` is here, and the accounts its desktop-app integration offers (none: it's off, or the
    /// app isn't set up).
    DesktopApp(Vec<String>),
    /// The token is in the Keychain but another build saved it.
    TokenLocked,
}

/// Where 1Password stands. Blocking (runs `op`); never prompts: `op account list` doesn't
/// authorize anything.
pub fn one_password() -> OnePassword {
    let Some(op) = program(Provider::OnePassword) else {
        return OnePassword::NotInstalled;
    };
    match crate::keychain::read(OP_TOKEN) {
        crate::keychain::Lookup::Locked => return OnePassword::TokenLocked,
        crate::keychain::Lookup::Found(token) => {
            let token = Zeroizing::new(token);
            let who = cli(
                &op,
                &["whoami", "--format", "json"],
                &[("OP_SERVICE_ACCOUNT_TOKEN", token.as_str())],
                STATUS_TIMEOUT,
            )
            .and_then(|out| {
                let v: serde_json::Value = serde_json::from_str(&out)
                    .map_err(|_| "1Password's answer wasn't JSON.".to_string())?;
                Ok(v["url"]
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| "a service account".into()))
            });
            return OnePassword::ServiceAccount(who);
        }
        crate::keychain::Lookup::Missing => {}
    }
    let accounts = cli(
        &op,
        &["account", "list", "--format", "json"],
        &[],
        STATUS_TIMEOUT,
    )
    .ok()
    .and_then(|out| serde_json::from_str::<Vec<serde_json::Value>>(&out).ok())
    .unwrap_or_default()
    .iter()
    .filter_map(|a| {
        let email = a["email"].as_str().unwrap_or_default();
        let url = a["url"].as_str().unwrap_or_default();
        match (email.is_empty(), url.is_empty()) {
            (true, true) => None,
            (false, false) => Some(format!("{email} on {url}")),
            (false, true) => Some(email.to_string()),
            (true, false) => Some(url.to_string()),
        }
    })
    .collect();
    OnePassword::DesktopApp(accounts)
}

/// Keep a 1Password service account's token, after 1Password takes it.
pub fn one_password_save_token(token: &str) -> Result<(), String> {
    let token = token.trim();
    if !token.starts_with("ops_") {
        return Err("A service account's token starts with ops_.".into());
    }
    let op = program(Provider::OnePassword).ok_or("1Password's CLI (op) isn't installed.")?;
    cli(
        &op,
        &["whoami", "--format", "json"],
        &[("OP_SERVICE_ACCOUNT_TOKEN", token)],
        STATUS_TIMEOUT,
    )
    .map_err(|e| format!("1Password didn't take it: {e}"))?;
    crate::keychain::write(OP_TOKEN, token).map_err(|e| e.to_string())
}

pub fn one_password_forget_token() {
    let _ = crate::keychain::delete(OP_TOKEN);
}

// ---- Bitwarden Password Manager ----

/// Bitwarden's session key for this run (`bw unlock`), in memory alone.
static BW_SESSION: Mutex<Option<Zeroizing<String>>> = Mutex::new(None);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bitwarden {
    NotInstalled,
    /// `bw login` hasn't been run on this computer.
    LoggedOut,
    /// Logged in as this address, and locked (to Trek: unlocked only by the user, for this run).
    Locked(String),
    Unlocked(String),
    Problem(String),
}

pub fn bitwarden() -> Bitwarden {
    let Some(bw) = program(Provider::Bitwarden) else {
        return Bitwarden::NotInstalled;
    };
    let session = BW_SESSION.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut env: Vec<(&str, &str)> = vec![];
    if let Some(s) = &session {
        env.push(("BW_SESSION", s.as_str()));
    }
    let out = match cli(&bw, &["status", "--nointeraction"], &env, STATUS_TIMEOUT) {
        Ok(out) => out,
        Err(e) => return Bitwarden::Problem(e),
    };
    // Its first line of JSON (bw may print an update notice before it).
    let json = out.lines().find(|l| l.trim_start().starts_with('{'));
    let Some(v) = json.and_then(|l| serde_json::from_str::<serde_json::Value>(l).ok()) else {
        return Bitwarden::Problem("Bitwarden's status wasn't JSON.".into());
    };
    let email = v["userEmail"].as_str().unwrap_or_default().to_string();
    match v["status"].as_str() {
        Some("unauthenticated") => Bitwarden::LoggedOut,
        Some("unlocked") if session.is_some() => Bitwarden::Unlocked(email),
        Some(_) => {
            // Unlocked elsewhere is still locked to Trek: it holds no key of its own.
            *BW_SESSION.lock().unwrap_or_else(|e| e.into_inner()) = None;
            Bitwarden::Locked(email)
        }
        None => Bitwarden::Problem("Bitwarden didn't say where it stands.".into()),
    }
}

/// Unlock Bitwarden for this run of Trek with the master password: the session key stays in
/// Trek's memory, the password goes as soon as `bw` has it.
pub fn bitwarden_unlock(master_password: Zeroizing<String>) -> Result<(), String> {
    let bw = program(Provider::Bitwarden).ok_or("Bitwarden's CLI (bw) isn't installed.")?;
    if master_password.is_empty() {
        return Err("Type your master password.".into());
    }
    let key = bw_unlock(&bw, &master_password, &crate::paths::data_dir())?;
    crate::session_secrets::remember("BW_SESSION", &key);
    *BW_SESSION.lock().unwrap_or_else(|e| e.into_inner()) = Some(key);
    Ok(())
}

/// `bw unlock` with `password`: the session key it hands over. `bw` reads the password from a
/// file of the user's alone, in a new folder under `data`'s session secrets (which a launch
/// sweeps), gone as soon as `bw` is done: not from its environment, which another program of the
/// user's can read while `bw` runs (`ps -E`), nor its standard input, which it doesn't read
/// without a terminal.
fn bw_unlock(
    bw: &std::path::Path,
    password: &str,
    data: &std::path::Path,
) -> Result<Zeroizing<String>, String> {
    struct Gone(PathBuf);
    impl Drop for Gone {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let root = data.join("session-secrets");
    let dir = Gone(root.join(format!("bitwarden-{}", uuid::Uuid::new_v4().simple())));
    let file = dir.0.join("password");
    trek_private::create_dir(&root)
        .and_then(|()| trek_private::create_dir(&dir.0))
        .and_then(|()| trek_private::write(&file, password.as_bytes()))
        .map_err(|e| format!("Trek couldn't hand Bitwarden the password ({}).", e.kind()))?;
    let path = file.to_string_lossy();
    let key = cli(
        bw,
        &[
            "unlock",
            "--passwordfile",
            &path,
            "--raw",
            "--nointeraction",
        ],
        &[],
        STATUS_TIMEOUT,
    )
    .map_err(|e| format!("Bitwarden didn't unlock: {e}"))?;
    drop(dir);
    let key = Zeroizing::new(key.trim().to_string());
    if key.is_empty() {
        return Err("Bitwarden didn't hand over a session.".into());
    }
    Ok(key)
}

/// Forget Bitwarden's session key: Trek can't read the vault again until it's unlocked.
pub fn bitwarden_lock() {
    *BW_SESSION.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

// ---- Bitwarden Secrets Manager ----

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BitwardenSecrets {
    NotInstalled,
    NoToken,
    TokenLocked,
    /// Its token, and whether Bitwarden took it: how many projects it reaches.
    Token(Result<usize, String>),
}

pub fn bitwarden_secrets() -> BitwardenSecrets {
    let Some(bws) = program(Provider::BitwardenSecrets) else {
        return BitwardenSecrets::NotInstalled;
    };
    let token = match crate::keychain::read(BWS_TOKEN) {
        crate::keychain::Lookup::Found(t) => Zeroizing::new(t),
        crate::keychain::Lookup::Locked => return BitwardenSecrets::TokenLocked,
        crate::keychain::Lookup::Missing => return BitwardenSecrets::NoToken,
    };
    BitwardenSecrets::Token(bws_projects(&bws, &token))
}

fn bws_projects(bws: &std::path::Path, token: &str) -> Result<usize, String> {
    let out = cli(
        bws,
        &["project", "list", "--output", "json", "--color", "no"],
        &[("BWS_ACCESS_TOKEN", token)],
        STATUS_TIMEOUT,
    )?;
    serde_json::from_str::<Vec<serde_json::Value>>(&out)
        .map(|p| p.len())
        .map_err(|_| "Bitwarden's answer wasn't JSON.".into())
}

/// Keep a Bitwarden Secrets Manager access token, after Bitwarden takes it.
pub fn bitwarden_secrets_save_token(token: &str) -> Result<(), String> {
    let token = token.trim();
    if token.is_empty() || token.chars().any(char::is_whitespace) {
        return Err("Paste the machine account's access token.".into());
    }
    let bws = program(Provider::BitwardenSecrets)
        .ok_or("Bitwarden's Secrets Manager CLI (bws) isn't installed.")?;
    bws_projects(&bws, token).map_err(|e| format!("Bitwarden didn't take it: {e}"))?;
    crate::keychain::write(BWS_TOKEN, token).map_err(|e| e.to_string())
}

pub fn bitwarden_secrets_forget_token() {
    let _ = crate::keychain::delete(BWS_TOKEN);
}

// ---- Fetching ----

/// The value `reference` names, fetched from its provider. Blocking: 1Password may wait on the
/// user's Touch ID. `account`: the 1Password account to use, if the user chose one.
pub fn fetch(reference: &Reference, account: Option<&str>) -> Result<Zeroizing<String>, String> {
    match reference.provider {
        Provider::Trek => {
            let name = reference.keychain_name().unwrap_or_default();
            match crate::keychain::read(&keychain_account(name)) {
                crate::keychain::Lookup::Found(v) => Ok(Zeroizing::new(v)),
                crate::keychain::Lookup::Locked => Err(format!(
                    "Another build of Trek saved {}: the user allows this one in Settings › Connections › {}.",
                    reference.text,
                    Provider::Trek.name()
                )),
                crate::keychain::Lookup::Missing => Err(format!(
                    "Trek has no secret called {name}. The user adds it in Settings › Connections › {}.",
                    Provider::Trek.name()
                )),
            }
        }
        Provider::OnePassword => {
            let op = program(Provider::OnePassword)
                .ok_or("1Password's CLI (op) isn't installed on this computer.")?;
            let token = crate::keychain::read(OP_TOKEN).found().map(Zeroizing::new);
            let mut env: Vec<(&str, &str)> = vec![];
            if let Some(t) = &token {
                env.push(("OP_SERVICE_ACCOUNT_TOKEN", t.as_str()));
            }
            let mut args = vec!["read", "--no-newline"];
            if let Some(account) = account.filter(|_| token.is_none()) {
                args.extend(["--account", account]);
            }
            args.push(&reference.text);
            cli(&op, &args, &env, FETCH_TIMEOUT)
                .map(value_of)
                .map_err(|e| format!("1Password: {e}"))
        }
        Provider::Bitwarden => {
            let bw = program(Provider::Bitwarden)
                .ok_or("Bitwarden's CLI (bw) isn't installed on this computer.")?;
            let session = BW_SESSION
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
                .ok_or("Bitwarden is locked in Trek. The user unlocks it in Settings › Connections › Bitwarden.")?;
            let (item, field) = reference.bitwarden_parts().unwrap_or_default();
            let env = [("BW_SESSION", session.as_str())];
            if super::reference::BW_FIELDS.contains(&field) {
                return cli(
                    &bw,
                    &["get", field, item, "--nointeraction"],
                    &env,
                    FETCH_TIMEOUT,
                )
                .map(value_of)
                .map_err(|e| format!("Bitwarden: {e}"));
            }
            let out = cli(
                &bw,
                &["get", "item", item, "--nointeraction"],
                &env,
                FETCH_TIMEOUT,
            )
            .map_err(|e| format!("Bitwarden: {e}"))?;
            let item_json: serde_json::Value = serde_json::from_str(&out)
                .map_err(|_| "Bitwarden's answer wasn't JSON.".to_string())?;
            let value = item_json["fields"]
                .as_array()
                .and_then(|fields| {
                    fields
                        .iter()
                        .find(|f| f["name"].as_str() == Some(field))
                        .and_then(|f| f["value"].as_str())
                })
                .map(|v| Zeroizing::new(v.to_string()));
            value.ok_or_else(|| format!("Bitwarden's item has no field called {field}."))
        }
        Provider::BitwardenSecrets => {
            let bws = program(Provider::BitwardenSecrets)
                .ok_or("Bitwarden's Secrets Manager CLI (bws) isn't installed on this computer.")?;
            let token = crate::keychain::read(BWS_TOKEN)
                .found()
                .map(Zeroizing::new)
                .ok_or("Trek has no Bitwarden Secrets Manager access token. The user adds one in Settings › Connections.")?;
            let out = cli(
                &bws,
                &[
                    "secret",
                    "get",
                    reference.rest(),
                    "--output",
                    "json",
                    "--color",
                    "no",
                ],
                &[("BWS_ACCESS_TOKEN", token.as_str())],
                FETCH_TIMEOUT,
            )
            .map_err(|e| format!("Bitwarden Secrets Manager: {e}"))?;
            let v: serde_json::Value = serde_json::from_str(&out)
                .map_err(|_| "Bitwarden's answer wasn't JSON.".to_string())?;
            v["value"]
                .as_str()
                .map(|v| Zeroizing::new(v.to_string()))
                .ok_or_else(|| "Bitwarden's answer had no value.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clis_a_package_manager_installs_without_a_question() {
        let mac = installer_on("macos", Provider::OnePassword).unwrap();
        assert_eq!(
            (mac.program, mac.args),
            ("brew", &["install", "--cask", "1password-cli"][..])
        );
        assert_eq!(
            installer_on("macos", Provider::Bitwarden).unwrap().args,
            ["install", "bitwarden-cli"]
        );
        let win = installer_on("windows", Provider::OnePassword).unwrap();
        assert_eq!(win.program, "winget");
        assert!(win.args.contains(&"AgileBits.1Password.CLI"));
        assert!(win.args.contains(&"--accept-package-agreements"));
        // Nothing for bws, Trek's own store, or Linux (its managers ask for a password).
        for os in ["macos", "windows", "linux"] {
            assert_eq!(installer_on(os, Provider::BitwardenSecrets), None);
            assert_eq!(installer_on(os, Provider::Trek), None);
        }
        assert_eq!(installer_on("linux", Provider::OnePassword), None);
    }

    #[test]
    fn a_clis_error_is_its_own_words_on_one_line() {
        let op = "Using configuration at non-standard location \"/x\"\n[ERROR] 2026/12/10 17:35:05 connecting to desktop app: 1Password CLI couldn't connect to the 1Password desktop app.\n";
        assert_eq!(
            said(op, "").as_deref(),
            Some(
                "connecting to desktop app: 1Password CLI couldn't connect to the 1Password desktop app."
            )
        );
        assert_eq!(
            said("\u{1b}[31mInvalid master password.\u{1b}[39m\n", "").as_deref(),
            Some("Invalid master password.")
        );
        assert_eq!(said("", "").as_deref(), None);
    }

    /// `bw unlock` reads the master password from a private file, gone once it's read: never from
    /// its environment, which another program of the user's can read (`ps -E`).
    #[cfg(unix)]
    #[test]
    fn the_master_password_goes_to_bw_in_a_file_that_goes_after() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("trek-bw-unlock-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let password = format!("unit-{}", uuid::Uuid::new_v4().simple());
        let seen = dir.join("seen");
        let bw = dir.join("bw");
        std::fs::write(
            &bw,
            format!(
                r#"#!/bin/sh
[ -n "$TREK_BW_PASSWORD" ] && {{ echo "password in the environment" >&2; exit 2; }}
file=""
while [ $# -gt 0 ]; do case "$1" in --passwordfile) file="$2"; shift;; esac; shift; done
[ -n "$file" ] || {{ echo "no password file" >&2; exit 3; }}
ls -ld "$file" | cut -c1-10 > '{seen}'
ls -ld "$(dirname "$file")" | cut -c1-10 >> '{seen}'
echo "$file" >> '{seen}'
[ "$(head -n 1 "$file")" = '{password}' ] || {{ echo "wrong password" >&2; exit 4; }}
echo unit-session-key
"#,
                seen = seen.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&bw, std::fs::Permissions::from_mode(0o700)).unwrap();
        let data = dir.join("data");
        let key = bw_unlock(&bw, &password, &data).unwrap();
        assert_eq!(key.as_str(), "unit-session-key");
        let seen = std::fs::read_to_string(&seen).unwrap();
        let lines: Vec<&str> = seen.lines().collect();
        assert_eq!(lines[0], "-rw-------", "{seen}");
        assert_eq!(lines[1], "drwx------", "{seen}");
        assert!(
            !std::path::Path::new(lines[2]).exists()
                && !std::path::Path::new(lines[2]).parent().unwrap().exists(),
            "the file and its folder go: {seen}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_value_loses_only_the_line_break_it_ends_with() {
        assert_eq!(value_of(Zeroizing::new("abc\n".into())).as_str(), "abc");
        assert_eq!(value_of(Zeroizing::new("abc\r\n".into())).as_str(), "abc");
        assert_eq!(
            value_of(Zeroizing::new(" abc \n\n".into())).as_str(),
            " abc \n"
        );
    }
}
