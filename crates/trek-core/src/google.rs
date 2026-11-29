//! Google's agents on a personal plan: Gemini CLI or Antigravity signed in with a Google account
//! rather than an API key. Google's terms let the user drive one themselves, in an ACP client, and
//! nothing else: not another agent (Claude, Codex) delegating to it, not a schedule, a bot, a
//! plugin or a loop. People have had their Google accounts suspended for it. So Trek runs these
//! only in threads the user drives, and refuses every other path with `check` (why, with sources:
//! docs/google-agents.md).
//!
//! On an API key (Gemini CLI set to `gemini-api-key` or `vertex-ai`) none of this applies: that's
//! pay-as-you-go use under the Gemini API's or Google Cloud's terms. Trek counts an agent as on an
//! API key only when it can tell for sure (`sign_in`); otherwise the limits apply.
//!
//! Trek never reads, copies or forwards a Google sign-in. Sign-in is the agent's own browser flow
//! (ACP `authenticate`). The one file of Google's Trek reads is Gemini CLI's `settings.json`, and
//! of it only which way it signs in (`security.auth.selectedType`); the test at the bottom fails
//! if any code names one of the files that hold the tokens.

use crate::types::AgentId;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Where Trek explains this, for messages and Settings.
pub const DOC_URL: &str = "https://github.com/dokyit/Trek/blob/main/docs/google-agents.md";

/// The line the agent picker and Settings show on Gemini and Antigravity.
pub const NOTE: &str = "Personal Google plans: use these yourself, in a thread. Google doesn't allow other agents, schedules or bots to drive them.";

/// Which of Google's agents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Gemini CLI (`gemini --experimental-acp`, the ACP Registry's `gemini`).
    GeminiCli,
    /// Antigravity CLI (`agy acp`) or the registry's Google Antigravity (`antigravity-acp`).
    Antigravity,
}

/// How a Google agent signs in, as far as Trek can tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignIn {
    /// A Google account (a personal plan, free or paid), or Trek can't tell.
    Personal,
    /// A Gemini API key or Vertex AI: pay-as-you-go.
    ApiKey,
}

/// What would drive a Google agent, other than the user in a thread of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Driver {
    /// Another agent's `delegate_task`, a sub-agent.
    SubAgent,
    /// A consult or arena: other models asked by the thread's agent.
    Consult,
    /// Another agent's `start_thread`.
    StartThread,
    /// Another agent's `send_to_thread`.
    SendToThread,
    /// An agent's `handoff` to a fresh thread with its brief.
    Handoff,
    /// A Google thread starting sub-agents or threads: their reports would wake it by themselves.
    Orchestrator,
    /// A schedule: a resume at a usage limit's reset, a routine.
    Schedule,
    /// Trek's own bots.
    Bot,
    /// A Trek plugin.
    Plugin,
    /// Resuming by itself after a quit or crash.
    AutoResume,
}

impl Driver {
    /// Who's doing the driving, for the refusal.
    fn who(self) -> &'static str {
        match self {
            Driver::SubAgent => "another agent to hand it work as a sub-agent",
            Driver::Consult => "another agent to consult it",
            Driver::StartThread => "another agent to start a thread on it",
            Driver::SendToThread => "another agent to send it messages",
            Driver::Handoff => "an agent to hand work off to it",
            Driver::Orchestrator => "Trek to wake it with sub-agents' and started threads' reports",
            Driver::Schedule => "a schedule to run it",
            Driver::Bot => "a bot to run it",
            Driver::Plugin => "a plugin to send it messages",
            Driver::AutoResume => "Trek to resume it by itself",
        }
    }
}

/// Which of Google's agents `agent` is, if any: the built-in Antigravity CLI, the registry's
/// Google Antigravity and Gemini CLI, or an agent the user added that runs one of their programs.
pub fn kind(agent: &AgentId) -> Option<Kind> {
    let AgentId::Acp(id) = agent else {
        return None;
    };
    if let Some(k) = kind_of_id(id) {
        return Some(k);
    }
    let added = crate::catalog::added_agent(id)?;
    kind_of_command(&added.command, &added.args)
}

fn kind_of_id(id: &str) -> Option<Kind> {
    match id {
        "antigravity" | "antigravity-acp" | "google-antigravity" => Some(Kind::Antigravity),
        "gemini" | "gemini-cli" | "google-gemini" => Some(Kind::GeminiCli),
        _ => None,
    }
}

/// What a command runs: `agy`, `gemini`, `npx @google/gemini-cli`, a full path to one of them.
fn kind_of_command(command: &str, args: &[String]) -> Option<Kind> {
    // Its last part, whichever way the path's slashes go (a Windows path read anywhere).
    let program = command
        .trim()
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_lowercase();
    let program = program
        .trim_end_matches(".exe")
        .trim_end_matches(".cmd")
        .trim_end_matches(".ps1");
    match program {
        "agy" | "antigravity" | "antigravity-acp" => return Some(Kind::Antigravity),
        "gemini" | "gemini-cli" => return Some(Kind::GeminiCli),
        _ => {}
    }
    // A package runner's package (`npx -y @google/gemini-cli`), or a wrapper's argument.
    args.iter().find_map(|a| {
        let a = a.to_lowercase();
        if a.contains("antigravity") {
            Some(Kind::Antigravity)
        } else if a.contains("gemini-cli") {
            Some(Kind::GeminiCli)
        } else {
            None
        }
    })
}

/// How `kind` signs in for a session in `cwd`. Antigravity signs in with a Google account only.
/// Gemini CLI is on an API key when its settings say so (`gemini-api-key`, `vertex-ai`) in every
/// settings file that says how it signs in, and at least one does: one that says otherwise, or
/// can't be read, and it may be the user's Google account.
pub fn sign_in(kind: Kind, cwd: Option<&Path>) -> SignIn {
    match kind {
        Kind::Antigravity => SignIn::Personal,
        Kind::GeminiCli => cached(cwd, || gemini_sign_in(&gemini_settings_files(cwd))),
    }
}

/// Whether `agent` is one of Google's agents signed in to a personal plan (or maybe: Trek can't
/// tell), which only the user may drive.
pub fn personal(agent: &AgentId, cwd: Option<&Path>) -> bool {
    kind(agent).is_some_and(|k| sign_in(k, cwd) == SignIn::Personal)
}

/// `Ok` when `by` may drive `agent` (in `cwd`); else the refusal to show or return to the agent
/// that asked.
pub fn check(agent: &AgentId, cwd: Option<&Path>, by: Driver) -> Result<(), String> {
    if personal(agent, cwd) {
        Err(refusal(&agent.display_name(), by))
    } else {
        Ok(())
    }
}

/// The refusal for `name` (an agent's display name) driven `by`: why, what to use instead, where
/// it's explained.
pub fn refusal(name: &str, by: Driver) -> String {
    format!(
        "{name} is on a personal Google plan, and Google doesn't allow {who}: only you, in a thread of your own. Use Gemini with an API key instead (Trek's Gemini API agent, or Gemini CLI set to an API key), or another agent. Why: {DOC_URL}",
        who = by.who()
    )
}

// ---------------------------------------------------------------------------------------------
// Gemini CLI's settings

/// Where Gemini CLI's own settings are read from instead of `~/.gemini` (and with no system
/// settings), for tests: they mustn't depend on the computer's Gemini CLI.
static SETTINGS_DIR: std::sync::RwLock<Option<PathBuf>> = std::sync::RwLock::new(None);

/// Read Gemini CLI's user settings from `dir` (holding `settings.json`) rather than `~/.gemini`,
/// and no system settings: for tests.
pub fn use_gemini_settings_dir(dir: PathBuf) {
    *SETTINGS_DIR.write().unwrap_or_else(|e| e.into_inner()) = Some(dir);
    READINGS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// The settings files Gemini CLI reads for a session in `cwd`: the system's, the user's, the
/// project's.
fn gemini_settings_files(cwd: Option<&Path>) -> Vec<PathBuf> {
    let mut out = vec![];
    if let Some(dir) = SETTINGS_DIR
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
    {
        out.push(dir.join("settings.json"));
        if let Some(cwd) = cwd {
            out.push(cwd.join(".gemini").join("settings.json"));
        }
        return out;
    }
    if let Some(p) = std::env::var_os("GEMINI_CLI_SYSTEM_SETTINGS_PATH") {
        out.push(PathBuf::from(p));
    } else if cfg!(target_os = "macos") {
        out.push(PathBuf::from(
            "/Library/Application Support/GeminiCli/settings.json",
        ));
    } else if cfg!(windows) {
        out.push(PathBuf::from(r"C:\ProgramData\gemini-cli\settings.json"));
    } else {
        out.push(PathBuf::from("/etc/gemini-cli/settings.json"));
    }
    if let Some(p) = std::env::var_os("GEMINI_CLI_SYSTEM_DEFAULTS_PATH") {
        out.push(PathBuf::from(p));
    }
    out.push(crate::paths::home().join(".gemini").join("settings.json"));
    if let Some(cwd) = cwd {
        out.push(cwd.join(".gemini").join("settings.json"));
    }
    out
}

/// `sign_in` for Gemini CLI from `files`.
fn gemini_sign_in(files: &[PathBuf]) -> SignIn {
    let mut said = false;
    for f in files {
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        match selected_auth(&text) {
            Ok(None) => {}
            Ok(Some(t)) if matches!(t.as_str(), "gemini-api-key" | "vertex-ai") => said = true,
            // A Google account, the machine's Google Cloud login, or a file Trek can't read.
            _ => return SignIn::Personal,
        }
    }
    if said {
        SignIn::ApiKey
    } else {
        SignIn::Personal
    }
}

/// How a Gemini CLI settings file says it signs in: `security.auth.selectedType`, or the older
/// top-level `selectedAuthType`. `Ok(None)`: it doesn't say. `Err`: not JSON Trek can read.
fn selected_auth(text: &str) -> Result<Option<String>, ()> {
    let v: Value = serde_json::from_str(&strip_comments(text)).map_err(|_| ())?;
    let t = v
        .pointer("/security/auth/selectedType")
        .or_else(|| v.get("selectedAuthType"));
    match t {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.trim().to_string())),
        Some(_) => Err(()),
    }
}

/// `text` without `//` and `/* */` comments (Gemini CLI's settings may have them), strings kept.
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            match c {
                '\\' => {
                    if let Some(n) = chars.next() {
                        out.push(n);
                    }
                }
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                in_string = true;
                out.push(c);
            }
            ('/', Some('/')) => {
                for n in chars.by_ref() {
                    if n == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut last = ' ';
                for n in chars.by_ref() {
                    if last == '*' && n == '/' {
                        break;
                    }
                    last = n;
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// How long a reading of the settings holds: the picker and menus ask as they draw.
const FRESH: Duration = Duration::from_secs(5);

type Reading = (Instant, Option<PathBuf>, SignIn);
static READINGS: Mutex<Vec<Reading>> = Mutex::new(Vec::new());

fn cached(cwd: Option<&Path>, read: impl FnOnce() -> SignIn) -> SignIn {
    let key = cwd.map(Path::to_path_buf);
    let now = Instant::now();
    {
        let mut r = READINGS.lock().unwrap_or_else(|e| e.into_inner());
        r.retain(|(at, _, _)| now.duration_since(*at) < FRESH);
        if let Some((_, _, s)) = r.iter().find(|(_, k, _)| *k == key) {
            return *s;
        }
    }
    let s = read();
    let mut r = READINGS.lock().unwrap_or_else(|e| e.into_inner());
    r.retain(|(_, k, _)| *k != key);
    r.push((now, key, s));
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, text).unwrap();
        p
    }

    #[test]
    fn googles_agents_are_known_by_id_and_by_what_they_run() {
        for id in ["antigravity", "antigravity-acp"] {
            assert_eq!(kind(&AgentId::Acp(id.into())), Some(Kind::Antigravity));
        }
        assert_eq!(kind(&AgentId::Acp("gemini".into())), Some(Kind::GeminiCli));
        for agent in [
            AgentId::ClaudeCode,
            AgentId::Codex,
            AgentId::Direct("gemini".into()),
            AgentId::Acp("github-copilot".into()),
        ] {
            assert_eq!(kind(&agent), None, "{agent:?}");
        }
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            kind_of_command("/opt/homebrew/bin/gemini", &args(&["--experimental-acp"])),
            Some(Kind::GeminiCli)
        );
        assert_eq!(
            kind_of_command("npx", &args(&["-y", "@google/gemini-cli", "--acp"])),
            Some(Kind::GeminiCli)
        );
        assert_eq!(
            kind_of_command(r"C:\Users\x\agy.exe", &args(&["acp"])),
            Some(Kind::Antigravity)
        );
        assert_eq!(
            kind_of_command("npx", &args(&["@google/antigravity-acp"])),
            Some(Kind::Antigravity)
        );
        assert_eq!(kind_of_command("my-agent", &args(&["--acp"])), None);
    }

    #[test]
    fn antigravity_is_always_a_personal_plan() {
        assert_eq!(sign_in(Kind::Antigravity, None), SignIn::Personal);
        assert!(personal(&AgentId::Acp("antigravity".into()), None));
    }

    #[test]
    fn gemini_cli_is_on_an_api_key_only_when_its_settings_say_so() {
        let dir = std::env::temp_dir().join(format!("trek-google-tests-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let d = dir.as_path();
        let key = write(
            d,
            "key.json",
            r#"{ "security": { "auth": { "selectedType": "gemini-api-key" } } }"#,
        );
        let vertex = write(d, "vertex.json", r#"{"selectedAuthType": "vertex-ai"}"#);
        let google = write(
            d,
            "google.json",
            r#"{"security":{"auth":{"selectedType":"oauth-personal"}}}"#,
        );
        let silent = write(d, "silent.json", r#"{"ui":{"theme":"Dracula"}}"#);
        let broken = write(d, "broken.json", "{ not json");
        let commented = write(
            d,
            "commented.json",
            "{\n  // signs in with a key\n  \"security\": {\"auth\": {/* here */ \"selectedType\": \"gemini-api-key\"}},\n  \"url\": \"http://x//y\"\n}",
        );
        let missing = d.join("missing.json");

        assert_eq!(gemini_sign_in(&[key.clone()]), SignIn::ApiKey);
        assert_eq!(gemini_sign_in(&[vertex.clone()]), SignIn::ApiKey);
        assert_eq!(gemini_sign_in(&[commented]), SignIn::ApiKey);
        assert_eq!(
            gemini_sign_in(&[missing.clone(), silent.clone(), key.clone()]),
            SignIn::ApiKey
        );
        // Nothing says: Gemini CLI asks, and Google's login is its first way.
        assert_eq!(gemini_sign_in(&[silent, missing.clone()]), SignIn::Personal);
        assert_eq!(gemini_sign_in(&[missing]), SignIn::Personal);
        // Any file that says a Google account, or that can't be read, and it may be one.
        assert_eq!(gemini_sign_in(&[key.clone(), google]), SignIn::Personal);
        assert_eq!(gemini_sign_in(&[key, broken]), SignIn::Personal);
        assert_eq!(gemini_sign_in(&[vertex.clone(), vertex]), SignIn::ApiKey);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_refusal_says_why_what_instead_and_where() {
        let r = refusal("Antigravity CLI", Driver::SubAgent);
        assert!(
            r.starts_with("Antigravity CLI is on a personal Google plan"),
            "{r}"
        );
        assert!(r.contains("another agent"), "{r}");
        assert!(r.contains("API key"), "{r}");
        assert!(r.contains(DOC_URL), "{r}");
        let agent = AgentId::Acp("antigravity".into());
        for by in [
            Driver::SubAgent,
            Driver::Consult,
            Driver::StartThread,
            Driver::SendToThread,
            Driver::Handoff,
            Driver::Orchestrator,
            Driver::Schedule,
            Driver::Bot,
            Driver::Plugin,
            Driver::AutoResume,
        ] {
            assert!(check(&agent, None, by).is_err(), "{by:?}");
            assert!(check(&AgentId::ClaudeCode, None, by).is_ok(), "{by:?}");
        }
    }

    /// No code of Trek's names a file Google keeps a sign-in in, so none reads, copies or sends
    /// one. Only this test names them.
    #[test]
    fn no_code_reads_googles_sign_in_files() {
        let forbidden = [
            ["oauth", "_creds"].concat(),
            ["google", "_accounts.json"].concat(),
            ["mcp-oauth", "-tokens"].concat(),
            ["application", "_default_credentials"].concat(),
            ["gemini-credentials", ".json"].concat(),
            ["antigravity", "/credentials"].concat(),
        ];
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut found = vec![];
        let mut dirs = vec![crates];
        while let Some(dir) = dirs.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().to_string();
                if p.is_dir() {
                    if !matches!(name.as_str(), "target" | "node_modules" | ".git") {
                        dirs.push(p);
                    }
                } else if matches!(
                    p.extension().and_then(|x| x.to_str()),
                    Some("rs" | "swift" | "ts" | "js" | "toml" | "json")
                ) && let Ok(text) = std::fs::read_to_string(&p)
                {
                    for f in &forbidden {
                        if text.contains(f.as_str()) {
                            found.push(format!("{} names {f}", p.display()));
                        }
                    }
                }
            }
        }
        assert!(found.is_empty(), "{found:#?}");
    }
}
