//! Where each provider stands, and fetching a value from it. Trek runs each provider's own CLI
//! (`op`, `bw`, `bws`, `doppler`, `infisical`) as a child of its own, with no terminal: what a provider asks of the user
//! (1Password's Touch ID, say) it asks itself. Tokens Trek holds for a provider (a 1Password
//! service account, a Bitwarden Secrets Manager access token, Doppler's service tokens, an
//! Infisical machine identity) live in the build-tied Keychain store under `provider-token:` and
//! nowhere else, each with the server it's for: a token kept in the Keychain beside a server
//! named in the settings file could be sent to any server an agent wrote there. Bitwarden's
//! session key, which unlocks the
//! whole vault, lives in Trek's memory alone and goes when Trek quits or the user locks it.
//!
//! The CLIs take those as environment variables, which another program of the user's can read
//! for as long as the CLI runs (`ps -E`; on Linux `/proc/<pid>/environ`). Trek's own rule
//! refuses an agent's command that does (`permission_rules::own_secrets`); a script the agent
//! writes and runs is out of its reach. The master password goes to `bw` in a file instead.
//!
//! `bws`, `doppler` and `infisical` each run in a folder made for that one run ([`Alone`]), as
//! their home and their configuration folder: the user's own sign-ins there are neither read nor
//! changed, and no file left on disk can point one of Trek's tokens at another server.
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
use trek_i18n::{Said, said};
use zeroize::Zeroizing;

/// The Keychain's name for a Trek secret's value (`keychain://NAME`).
pub fn keychain_account(name: &str) -> String {
    format!("ref:{name}")
}

/// The Keychain's name for 1Password's service-account token.
pub const OP_TOKEN: &str = "provider-token:1password-service-account";
pub use super::bws::{
    ACCOUNT as BWS_TOKEN, BitwardenSecrets, forget as bitwarden_secrets_forget_token,
    save as bitwarden_secrets_save_token, status as bitwarden_secrets,
};

/// How long a provider gets to hand over a value: 1Password's prompt waits on the user.
pub(super) const FETCH_TIMEOUT: Duration = Duration::from_secs(180);
/// How long a status check gets.
pub(super) const STATUS_TIMEOUT: Duration = Duration::from_secs(20);

/// Where a test or the isolated app keeps stand-in CLIs (`op`, `bw`, `bws`): looked in first,
/// and only in an isolated profile, never a user's.
pub const TEST_BIN_ENV: &str = "TREK_SECRETS_BIN";

/// The provider's program, if it's on this computer.
pub fn program(provider: Provider) -> Option<PathBuf> {
    let name = provider.program()?;
    if (cfg!(test) || crate::paths::isolated())
        && let Some(dir) = std::env::var_os(TEST_BIN_ENV)
    {
        // On Windows a stand-in is `op.exe` or a script, `op.cmd`: a file named `op` won't run.
        let dir = PathBuf::from(dir);
        let names: &[&str] = if cfg!(windows) {
            &[".exe", ".cmd"]
        } else {
            &[""]
        };
        return names
            .iter()
            .map(|ext| dir.join(format!("{name}{ext}")))
            .find(|p| p.is_file());
    }
    // These run with a token in their environment, some with no card first (their names, their
    // rows in Settings), and an agent can put a program of its own on PATH: only the copy Trek
    // downloaded and checked is ever run.
    if super::tools::ours(provider) {
        return super::tools::program(provider);
    }
    // Asked again as the system has it now: a CLI winget just installed is on the user's Path
    // before Trek's own PATH has it.
    crate::detect::which_now(name)
}

/// How long an install gets: Homebrew may bring itself up to date first.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(600);

/// A package manager that installs a provider's CLI with no questions: Homebrew on a Mac
/// (1Password's is a cask of the bare `op`, Bitwarden's a formula; neither asks for a password),
/// winget on Windows. `bws`, `doppler` and `infisical` Trek downloads itself, a pinned version of
/// the maker's own release (`tools`). Linux's managers want a password in a terminal: 1Password's
/// and Bitwarden's CLIs are installed by hand there, from the provider's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Installer {
    /// The program, looked for on PATH; empty for Trek's own download.
    pub program: &'static str,
    /// As a button names it ("Install with Homebrew"); for Trek's own download, where from.
    pub name: &'static str,
    pub args: &'static [&'static str],
    /// Trek downloads it itself: the version and the download's size in bytes.
    pub download: Option<(&'static str, u64)>,
}

impl Installer {
    /// The install button's words.
    pub fn button(&self) -> String {
        match self.download {
            Some((_, size)) => format!("Install · {} MB", (size + 500_000) / 1_000_000),
            None => format!("Install with {}", self.name),
        }
    }

    /// What installing does, in a sentence's end ("Install … ").
    pub fn how(&self) -> String {
        match self.download {
            Some((version, _)) => format!("downloads version {version} from {}", self.name),
            None => format!(
                "installs it with {} ({} {})",
                self.name,
                self.program,
                self.args.join(" ")
            ),
        }
    }
}

/// How `provider`'s CLI is installed on `os` (`std::env::consts::OS`), if Trek can do it.
pub fn installer_on(os: &str, provider: Provider) -> Option<Installer> {
    const BREW: &str = "brew";
    const WINGET: &str = "winget";
    let winget = |id: &'static [&'static str]| Installer {
        program: WINGET,
        name: "winget",
        args: id,
        download: None,
    };
    if let Some((tool, pin)) = super::tools::pin_on(os, std::env::consts::ARCH, provider) {
        return Some(Installer {
            program: "",
            name: match provider {
                Provider::Doppler => "Doppler's releases on GitHub",
                Provider::Infisical => "Infisical's releases on GitHub",
                _ => "Bitwarden's releases on GitHub",
            },
            args: &[],
            download: Some((tool.version, pin.size)),
        });
    }
    match (os, provider) {
        ("macos", Provider::OnePassword) => Some(Installer {
            program: BREW,
            name: "Homebrew",
            args: &["install", "--cask", "1password-cli"],
            download: None,
        }),
        ("macos", Provider::Bitwarden) => Some(Installer {
            program: BREW,
            name: "Homebrew",
            args: &["install", "bitwarden-cli"],
            download: None,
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
        .filter(|i| i.download.is_some() || crate::detect::which_now(i.program).is_some())
}

/// Install `provider`'s CLI with its package manager ([`installer`]), and say why not when it
/// didn't go: Homebrew's or winget's own last line.
pub fn install(provider: Provider) -> Result<(), Said> {
    let Some(how) = installer_on(std::env::consts::OS, provider) else {
        return Err(said!("managers-err-no-install", name = provider.name()));
    };
    if how.download.is_some() {
        return super::tools::install(provider);
    }
    let Some(program) = crate::detect::which_now(how.program) else {
        return Err(said!("managers-err-no-installer", installer = how.name));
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
        None => Err(said!(
            "managers-err-not-on-path",
            installer = how.name,
            program = provider.program().unwrap_or_default()
        )),
    })
}

/// [`program`], skipping the stand-in folder: whether the real CLI is there now.
fn program_of(provider: Provider) -> Option<PathBuf> {
    provider.program().and_then(crate::detect::which_now)
}

/// A folder one run of a CLI has to itself, as its home, its configuration and where it runs:
/// private, under the session secrets (which a launch sweeps), gone with the run.
pub(super) struct Alone {
    home: PathBuf,
}

impl Alone {
    pub(super) fn new(what: &str) -> Result<Alone, Said> {
        let root = crate::paths::data_dir().join("session-secrets");
        let home = root.join(format!("{what}-{}", uuid::Uuid::new_v4().simple()));
        trek_private::create_dir(&root)
            .and_then(|()| trek_private::create_dir(&home))
            .map_err(|e| said!("managers-err-folder", error = e.kind().to_string()))?;
        Ok(Alone { home })
    }

    pub(super) fn home(&self) -> &std::path::Path {
        &self.home
    }

    /// Run `program` here with only `env` of the variables it reads (`prefix`, as `DOPPLER_`).
    pub(super) fn run(
        &self,
        program: &std::path::Path,
        prefix: &str,
        args: &[&str],
        env: &[(&str, &str)],
        timeout: Duration,
    ) -> Result<Zeroizing<String>, Said> {
        if !super::tools::still_whole(program) {
            return Err(said!("managers-err-copy-changed"));
        }
        let mut command = crate::procs::command(program);
        for (name, _) in std::env::vars_os() {
            if name
                .to_string_lossy()
                .to_ascii_uppercase()
                .starts_with(prefix)
            {
                command.env_remove(&name);
            }
        }
        for name in ["HOME", "USERPROFILE", "XDG_CONFIG_HOME", "XDG_CACHE_HOME"] {
            command.env(name, &self.home);
        }
        command.current_dir(&self.home);
        started(command, program, args, env, timeout)
    }
}

impl Drop for Alone {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

/// What a CLI said: its standard output, or why it failed (its own words, cleaned).
fn cli(
    program: &std::path::Path,
    args: &[&str],
    env: &[(&str, &str)],
    timeout: Duration,
) -> Result<Zeroizing<String>, Said> {
    started(crate::procs::command(program), program, args, env, timeout)
}

fn started(
    mut command: std::process::Command,
    program: &std::path::Path,
    args: &[&str],
    env: &[(&str, &str)],
    timeout: Duration,
) -> Result<Zeroizing<String>, Said> {
    command
        .args(args)
        .env("PATH", crate::detect::login_path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in env {
        command.env(k, v);
    }
    let mut child = command.spawn().map_err(|e| {
        said!(
            "managers-err-not-started",
            program = program.display().to_string(),
            error = e.to_string()
        )
    })?;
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
                return Err(said!(
                    "managers-err-silent",
                    program = name_of(program),
                    seconds = timeout.as_secs()
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(40)),
            Err(e) => return Err(e.to_string().into()),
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
        match (
            its_words(&String::from_utf8_lossy(&e), &stdout),
            status.code(),
        ) {
            (Some(words), _) => words.into(),
            (None, Some(code)) => said!(
                "managers-err-stopped",
                program = name_of(program),
                code = code
            ),
            (None, None) => said!("managers-err-stopped-signal", program = name_of(program)),
        },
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
fn its_words(stderr: &str, stdout: &str) -> Option<String> {
    let text = if stderr.trim().is_empty() {
        stdout
    } else {
        stderr
    };
    let text = strip_ansi(text);
    let lines = || text.lines().map(str::trim).filter(|l| !l.is_empty());
    // `bws` puts what went wrong on its line `0:`, Infisical on one that starts `Message:`.
    let line = lines()
        .find_map(|l| {
            l.strip_prefix("0: ")
                .or_else(|| l.strip_prefix("Message: "))
        })
        .or_else(|| {
            lines()
                .filter(|l| !l.starts_with("Using configuration at"))
                .rfind(|l| l.contains("[ERROR]") || l.to_ascii_lowercase().contains("error"))
        })
        .or_else(|| lines().next_back())?;
    let mut line = line.to_string();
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
    // Scrubbed whole, then cut: half a token at the cut would be no known value any more.
    let line = crate::session_secrets::scrub(&line, &crate::session_secrets::known()).into_owned();
    let line: String = line.chars().take(300).collect();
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
pub(super) fn value_of(mut text: Zeroizing<String>) -> Zeroizing<String> {
    if text.ends_with('\n') {
        text.pop();
        if text.ends_with('\r') {
            text.pop();
        }
    }
    text
}

// ---- Trek's own ("Saved in Trek") ----

/// Save `value` as `keychain://name`.
pub fn keychain_save(name: &str, value: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        crate::session_secrets::valid_name(name),
        said!("managers-err-key-name")
    );
    anyhow::ensure!(!value.is_empty(), said!("managers-err-key-empty"));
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
    ServiceAccount(Result<Said, Said>),
    /// `op` is here, and the accounts its desktop-app integration offers (none: it's off, or the
    /// app isn't set up).
    DesktopApp(Vec<Said>),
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
            // A CLI that repeats what it was given doesn't get it onto a card or into a log.
            super::remember_value("OP_SERVICE_ACCOUNT_TOKEN", &token);
            let who = cli(
                &op,
                &["whoami", "--format", "json"],
                &[("OP_SERVICE_ACCOUNT_TOKEN", token.as_str())],
                STATUS_TIMEOUT,
            )
            .and_then(|out| {
                let v: serde_json::Value = serde_json::from_str(&out)
                    .map_err(|_| said!("managers-err-not-json", name = "1Password"))?;
                Ok(v["url"]
                    .as_str()
                    .map_or_else(|| said!("managers-service-account"), Said::from))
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
            (false, false) => Some(said!("managers-account-on", email = email, server = url)),
            (false, true) => Some(email.into()),
            (true, false) => Some(url.into()),
        }
    })
    .collect();
    OnePassword::DesktopApp(accounts)
}

/// Keep a 1Password service account's token, after 1Password takes it.
pub fn one_password_save_token(token: &str) -> Result<(), Said> {
    let token = token.trim();
    if !token.starts_with("ops_") {
        return Err(said!("managers-err-1password-token"));
    }
    let op = program(Provider::OnePassword).ok_or_else(|| {
        said!(
            "managers-err-no-program",
            name = "1Password",
            program = "op"
        )
    })?;
    super::remember_value("OP_SERVICE_ACCOUNT_TOKEN", token);
    cli(
        &op,
        &["whoami", "--format", "json"],
        &[("OP_SERVICE_ACCOUNT_TOKEN", token)],
        STATUS_TIMEOUT,
    )
    .map_err(|e| said!("managers-err-not-taken", name = "1Password", why = e))?;
    crate::keychain::write(OP_TOKEN, token).map_err(|e| Said::of(&*e))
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
    Problem(Said),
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
        return Bitwarden::Problem(said!("managers-err-bitwarden-status"));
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
        None => Bitwarden::Problem(said!("managers-err-bitwarden-unclear")),
    }
}

/// Unlock Bitwarden for this run of Trek with the master password: the session key stays in
/// Trek's memory, the password goes as soon as `bw` has it.
pub fn bitwarden_unlock(master_password: Zeroizing<String>) -> Result<(), Said> {
    let bw = program(Provider::Bitwarden).ok_or_else(|| {
        said!(
            "managers-err-no-program",
            name = "Bitwarden",
            program = "bw"
        )
    })?;
    if master_password.is_empty() {
        return Err(said!("managers-err-bitwarden-empty"));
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
) -> Result<Zeroizing<String>, Said> {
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
        .map_err(|e| {
            said!(
                "managers-err-bitwarden-password",
                error = e.kind().to_string()
            )
        })?;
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
    .map_err(|e| said!("managers-err-bitwarden-locked", why = e))?;
    drop(dir);
    let key = Zeroizing::new(key.trim().to_string());
    if key.is_empty() {
        return Err(said!("managers-err-bitwarden-session"));
    }
    Ok(key)
}

/// Forget Bitwarden's session key: Trek can't read the vault again until it's unlocked.
pub fn bitwarden_lock() {
    *BW_SESSION.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

// ---- What the services' modules share ----

/// A server's address as the user typed it: `https://host[:port][/path]`, without a slash at its
/// end. Nothing but https: a token goes there.
pub(super) fn server(text: &str) -> Result<String, Said> {
    let text = text.trim().trim_end_matches('/');
    let bad = || said!("managers-err-server");
    let url = reqwest::Url::parse(text).map_err(|_| bad())?;
    let here = cfg!(test) && url.host_str() == Some("127.0.0.1");
    if (url.scheme() != "https" && !here)
        || url.host_str().is_none_or(str::is_empty)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(bad());
    }
    Ok(url.as_str().trim_end_matches('/').to_string())
}

/// What the Keychain holds for a provider, for a fetch: its value, or who can put that right.
pub(super) fn held(account: &str, provider: Provider) -> Result<Zeroizing<String>, String> {
    match crate::keychain::read(account) {
        crate::keychain::Lookup::Found(v) => Ok(Zeroizing::new(v)),
        crate::keychain::Lookup::Locked => Err(format!(
            "Another build of Trek saved {}'s sign-in: the user allows this one in Settings › Passwords & Keys.",
            provider.name()
        )),
        crate::keychain::Lookup::Missing => Err(format!(
            "{} isn't connected in Trek. The user connects it in Settings › Passwords & Keys.",
            provider.name()
        )),
    }
}

// ---- Fetching ----

/// `op item get` for `item` in `vault`. The item comes last, after a `--`: one whose name begins
/// with `-` is an item all the same, never an option.
fn item_args<'a>(vault: &'a str, item: &'a str, account: Option<&'a str>) -> Vec<&'a str> {
    let mut args = vec!["item", "get", "--vault", vault, "--format", "json"];
    if let Some(account) = account {
        args.extend(["--account", account]);
    }
    args.extend(["--", item]);
    args
}

/// Run `op` with the arguments `args` makes for the account to name, if any: signed in as Trek is.
fn one_password_cli<'a>(
    args: impl FnOnce(Option<&'a str>) -> Vec<&'a str>,
    account: Option<&'a str>,
) -> Result<Zeroizing<String>, String> {
    let op = program(Provider::OnePassword)
        .ok_or("1Password's CLI (op) isn't installed on this computer.")?;
    let token = crate::keychain::read(OP_TOKEN).found().map(Zeroizing::new);
    let mut env: Vec<(&str, &str)> = vec![];
    if let Some(t) = &token {
        super::remember_value("OP_SERVICE_ACCOUNT_TOKEN", t);
        env.push(("OP_SERVICE_ACCOUNT_TOKEN", t.as_str()));
    }
    let args = args(account.filter(|_| token.is_none()));
    cli(&op, &args, &env, FETCH_TIMEOUT).map_err(|e| format!("1Password: {e}"))
}

/// `bw get <what> <item>`, in Trek's unlocked session.
fn bitwarden_get(what: &str, item: &str) -> Result<Zeroizing<String>, String> {
    let bw = program(Provider::Bitwarden)
        .ok_or("Bitwarden's CLI (bw) isn't installed on this computer.")?;
    let session = BW_SESSION
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .ok_or(
            "Bitwarden is locked in Trek. The user unlocks it in Settings › Passwords & Keys.",
        )?;
    cli(
        &bw,
        &["get", what, item, "--nointeraction"],
        &[("BW_SESSION", session.as_str())],
        FETCH_TIMEOUT,
    )
    .map_err(|e| format!("Bitwarden: {e}"))
}

/// Whether `provider`'s items say which websites they're for ([`websites`]).
pub fn keeps_websites(provider: Provider) -> bool {
    matches!(provider, Provider::OnePassword | Provider::Bitwarden)
}

/// The websites `reference`'s item is saved for, as the manager has them (an address or a bare
/// host; none when it lists none, or keeps none for anything: [`keeps_websites`]). Blocking.
pub fn websites(reference: &Reference, account: Option<&str>) -> Result<Vec<String>, String> {
    let out = match reference.provider {
        Provider::OnePassword => {
            let mut parts = reference.rest().split('/');
            let (vault, item) = (
                parts.next().unwrap_or_default(),
                parts.next().unwrap_or_default(),
            );
            one_password_cli(|account| item_args(vault, item, account), account)?
        }
        Provider::Bitwarden => {
            bitwarden_get("item", reference.bitwarden_parts().unwrap_or_default().0)?
        }
        _ => return Ok(vec![]),
    };
    websites_in(reference.provider, &out)
}

/// The websites an item's JSON lists. Nothing else of it is read.
fn websites_in(provider: Provider, json: &str) -> Result<Vec<String>, String> {
    #[derive(serde::Deserialize, Default)]
    #[serde(default)]
    struct Item {
        urls: Vec<OpUrl>,
        login: Option<Login>,
    }
    #[derive(serde::Deserialize, Default)]
    #[serde(default)]
    struct OpUrl {
        href: String,
    }
    #[derive(serde::Deserialize, Default)]
    #[serde(default)]
    struct Login {
        uris: Option<Vec<BwUri>>,
    }
    #[derive(serde::Deserialize, Default)]
    #[serde(default)]
    struct BwUri {
        uri: Option<String>,
    }
    let item: Item = serde_json::from_str(json)
        .map_err(|_| format!("{}'s answer wasn't an item.", provider.name()))?;
    let mut out: Vec<String> = item.urls.into_iter().map(|u| u.href).collect();
    out.extend(
        item.login
            .and_then(|l| l.uris)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|u| u.uri),
    );
    out.retain(|u| !u.trim().is_empty());
    Ok(out)
}

/// The value `reference` names, fetched from its provider. Blocking: 1Password may wait on the
/// user's Touch ID. `account`: the 1Password account to use, if the user chose one.
pub fn fetch(reference: &Reference, account: Option<&str>) -> Result<Zeroizing<String>, String> {
    match reference.provider {
        Provider::Trek => {
            let name = reference.keychain_name().unwrap_or_default();
            match crate::keychain::read(&keychain_account(name)) {
                crate::keychain::Lookup::Found(v) => Ok(Zeroizing::new(v)),
                crate::keychain::Lookup::Locked => Err(format!(
                    "Another build of Trek saved {}: the user allows this one in Settings › Passwords & Keys.",
                    reference.text
                )),
                crate::keychain::Lookup::Missing => Err(format!(
                    "Trek has no key called {name}. The user adds it in Settings › Passwords & Keys."
                )),
            }
        }
        Provider::OnePassword => one_password_cli(
            |account| {
                let mut args = vec!["read", "--no-newline", reference.text.as_str()];
                if let Some(account) = account {
                    args.extend(["--account", account]);
                }
                args
            },
            account,
        )
        .map(value_of),
        Provider::Bitwarden => {
            let (item, field) = reference.bitwarden_parts().unwrap_or_default();
            if super::reference::BW_FIELDS.contains(&field) {
                return bitwarden_get(field, item).map(value_of);
            }
            let out = bitwarden_get("item", item)?;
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
        Provider::BitwardenSecrets => super::bws::fetch(reference.rest()),
        Provider::Doppler => super::doppler::fetch(reference),
        Provider::Infisical => super::infisical::fetch(reference),
        // `Reference::parse` refuses these, so only a fill has one; and a fill takes it from the
        // Browser's vault itself.
        Provider::Vault => Err(
            "A password saved in Trek's Browser is only ever filled into the page it was saved for."
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_items_websites_are_read_and_nothing_else() {
        let op = r#"{"id":"x","title":"GitHub","urls":[{"label":"website","primary":true,"href":"https://github.com/login"},{"href":""}],"fields":[{"id":"password","value":"made-up"}]}"#;
        assert_eq!(
            websites_in(Provider::OnePassword, op).unwrap(),
            ["https://github.com/login"]
        );
        let bw = r#"{"name":"GitHub","login":{"username":"a","password":"made-up","uris":[{"match":null,"uri":"github.com"},{"uri":null}]}}"#;
        assert_eq!(
            websites_in(Provider::Bitwarden, bw).unwrap(),
            ["github.com"]
        );
        for none in [
            r#"{"title":"x"}"#,
            r#"{"login":null}"#,
            r#"{"login":{"uris":null}}"#,
        ] {
            assert!(websites_in(Provider::Bitwarden, none).unwrap().is_empty());
        }
        // What it couldn't read is said without it.
        let why = websites_in(Provider::OnePassword, "made-up").unwrap_err();
        assert!(!why.contains("made-up"), "{why}");
    }

    #[test]
    fn an_item_named_like_an_option_is_still_an_item() {
        let r = Reference::parse("op://Vault/--account=x/password").unwrap();
        let mut parts = r.rest().split('/');
        let (vault, item) = (parts.next().unwrap(), parts.next().unwrap());
        for account in [None, Some("my.1password.com")] {
            let args = item_args(vault, item, account);
            let end = args.iter().position(|a| *a == "--").expect("a --");
            assert_eq!(args[end + 1..], ["--account=x"], "{args:?}");
            // The account the user chose is an option still, ahead of it.
            let chosen = args[..end].windows(2).find(|w| w[0] == "--account");
            assert_eq!(chosen.map(|w| w[1]), account, "{args:?}");
        }
    }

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
        // Trek fetches these itself, the same way everywhere.
        for os in ["macos", "windows", "linux"] {
            for p in [
                Provider::BitwardenSecrets,
                Provider::Doppler,
                Provider::Infisical,
            ] {
                let i = installer_on(os, p).unwrap();
                assert!(i.download.is_some() && i.button().ends_with(" MB"), "{i:?}");
                assert!(i.how().starts_with("downloads version "), "{i:?}");
            }
            assert_eq!(installer_on(os, Provider::Trek), None);
        }
        assert_eq!(installer_on("linux", Provider::OnePassword), None);
    }

    #[test]
    fn a_clis_error_is_its_own_words_on_one_line() {
        let op = "Using configuration at non-standard location \"/x\"\n[ERROR] 2026/12/10 17:35:05 connecting to desktop app: 1Password CLI couldn't connect to the 1Password desktop app.\n";
        assert_eq!(
            its_words(op, "").as_deref(),
            Some(
                "connecting to desktop app: 1Password CLI couldn't connect to the 1Password desktop app."
            )
        );
        assert_eq!(
            its_words("\u{1b}[31mInvalid master password.\u{1b}[39m\n", "").as_deref(),
            Some("Invalid master password.")
        );
        assert_eq!(its_words("", "").as_deref(), None);
        let bws = "Error: \n   0: \u{1b}[91mMissing access token\u{1b}[0m\n\nLocation:\n   crates/bws/src/main.rs:71\n";
        assert_eq!(its_words(bws, "").as_deref(), Some("Missing access token"));
        let infisical = "Request: GET https://app.infisical.com/api/v4/secrets\nResponse Code: 403 Forbidden\nMessage: The provided access token is malformed.\nContext: \n\nIf this issue continues, get support at https://infisical.com/slack\n";
        assert_eq!(
            its_words(infisical, "").as_deref(),
            Some("The provided access token is malformed.")
        );
        let doppler = "Using DOPPLER_CONFIG_DIR from the environment. To disable this, use --no-read-env.\nUnable to fetch secrets\nDoppler Error: Invalid Auth token\n";
        assert_eq!(
            its_words(doppler, "").as_deref(),
            Some("Doppler Error: Invalid Auth token")
        );
    }

    #[test]
    fn a_server_is_an_https_address_and_nothing_else() {
        assert_eq!(
            server(" https://eu.infisical.com/ ").unwrap(),
            "https://eu.infisical.com"
        );
        assert_eq!(
            server("https://secrets.example.com:8443/x").unwrap(),
            "https://secrets.example.com:8443/x"
        );
        for bad in [
            "",
            "example.com",
            "http://secrets.example.com",
            "https://user:pw@example.com",
            "https://example.com/?to=evil",
            "file:///etc/passwd",
        ] {
            assert!(server(bad).is_err(), "{bad}");
        }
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
