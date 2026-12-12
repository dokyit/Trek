//! "Trek runs it" (`run_with_secrets`): the agent's command, run by Trek in the thread's folder
//! with each secret in that process's environment alone, and its output handed back with every
//! value taken out (in each form `encodings` knows). The value never passes through the agent's
//! own process or its tool output, so it can't reach the model even when the command prints it.
//! That is `op run`'s masking, with the same limit: a value the command changes before printing
//! (reversed, hashed, split) isn't recognised.
//!
//! Spike (2026-12-10): a tool call can't stream, so the output comes back once, cut to its first
//! and last parts when long. The call has a time limit (`MAX_TIMEOUT`, inside the 1,900 seconds
//! Trek gives its tool server under Claude Code and Codex, approval included). On a Mac or Linux
//! the command runs in a process group of its own, and the whole group ends with the call: a
//! process left running in the background would outlive the user's yes. A command Trek runs is
//! outside Codex's sandbox, so under Codex below Full access a grant doesn't skip its card
//! (the workspace decides that).

use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

/// How long a command may run when the agent doesn't say.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);
/// The longest an agent may ask for.
pub const MAX_TIMEOUT: Duration = Duration::from_secs(600);
/// How much of each stream comes back: its start and its end.
const KEEP_HEAD: usize = 8 * 1024;
const KEEP_TAIL: usize = 24 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub stdout: String,
    pub stderr: String,
    /// `None`: ended by a signal, or by Trek at the time limit.
    pub code: Option<i32>,
    pub timed_out: bool,
}

impl Output {
    /// What the agent is told.
    pub fn report(&self) -> String {
        let mut out = String::new();
        match (self.timed_out, self.code) {
            (true, _) => out.push_str("Stopped at the time limit.\n"),
            (false, Some(c)) => out.push_str(&format!("Exit code {c}.\n")),
            (false, None) => out.push_str("Ended by a signal.\n"),
        }
        if !self.stdout.is_empty() {
            out.push_str("stdout:\n");
            out.push_str(&self.stdout);
            if !self.stdout.ends_with('\n') {
                out.push('\n');
            }
        }
        if !self.stderr.is_empty() {
            out.push_str("stderr:\n");
            out.push_str(&self.stderr);
        }
        out
    }
}

/// `text`'s first and last parts when it's long, with what was left out said between them.
fn keep_ends(text: &str) -> String {
    if text.len() <= KEEP_HEAD + KEEP_TAIL {
        return text.to_string();
    }
    let head_end = (0..=KEEP_HEAD)
        .rev()
        .find(|i| text.is_char_boundary(*i))
        .unwrap_or(0);
    let tail_start = (text.len() - KEEP_TAIL..text.len())
        .find(|i| text.is_char_boundary(*i))
        .unwrap_or(text.len());
    format!(
        "{}\n[… {} bytes left out …]\n{}",
        &text[..head_end],
        tail_start - head_end,
        &text[tail_start..]
    )
}

/// The shell Trek runs `command` in: the user's own zsh or bash where that's theirs, else `sh`
/// (macOS and Linux); `cmd.exe` on Windows.
fn shell(command: &str) -> std::process::Command {
    #[cfg(unix)]
    {
        let theirs = std::env::var("SHELL").unwrap_or_default();
        let shell = if ["zsh", "bash"]
            .iter()
            .any(|s| theirs.ends_with(&format!("/{s}")))
            && Path::new(&theirs).is_file()
        {
            theirs
        } else {
            "/bin/sh".to_string()
        };
        let mut c = crate::procs::command(shell);
        c.arg("-c").arg(command);
        c
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // By its path, and told not to look in the folder first: a `curl.bat` the agent left
        // there isn't the `curl` the card and the grant were about.
        let mut c = crate::procs::command(crate::elevated::cmd_exe());
        c.raw_arg(format!("/D /S /C \"{command}\""))
            .env("NoDefaultCurrentDirectoryInExePath", "1");
        c
    }
}

/// `command` as the user's permission rules read it: in the grammar of the shell `shell` runs it
/// in (cmd.exe's on Windows, where `'` quotes nothing and `^` escapes).
pub fn rules_call(command: &str) -> crate::permission_rules::Call {
    use crate::permission_rules::Call;
    if cfg!(windows) {
        Call::command_in_cmd("run_with_secrets", command)
    } else {
        Call::command("run_with_secrets", command)
    }
}

/// Run `command` in `cwd` with `env` set for it alone, for at most `timeout`, and hand back what
/// it printed with every known secret taken out. Blocking.
pub fn run(
    command: &str,
    env: &[(String, Zeroizing<String>)],
    cwd: &Path,
    timeout: Duration,
) -> Result<Output, String> {
    let timeout = timeout.min(MAX_TIMEOUT);
    let mut c = shell(command);
    c.current_dir(cwd)
        .env("PATH", crate::detect::login_path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, value) in env {
        c.env(name, value.as_str());
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        c.process_group(0);
    }
    let mut child = c
        .spawn()
        .map_err(|e| format!("Trek couldn't start the command: {e}"))?;
    #[cfg(unix)]
    let group = child.id() as i32;
    // Windows' stand-in for the group: a job, which ends what cmd.exe started too (the program
    // that holds the output pipes open, which ending cmd.exe alone would leave running).
    #[cfg(windows)]
    trek_job::adopt(&child);
    let drain = |stream: Option<Box<dyn std::io::Read + Send>>| {
        std::thread::spawn(move || {
            use std::io::Read as _;
            let mut buf = Vec::new();
            if let Some(mut s) = stream {
                let _ = s.read_to_end(&mut buf);
            }
            buf
        })
    };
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
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() > timeout => {
                timed_out = true;
                #[cfg(unix)]
                unsafe {
                    libc::killpg(group, libc::SIGTERM);
                }
                std::thread::sleep(Duration::from_millis(500));
                #[cfg(windows)]
                trek_job::terminate(child.id());
                let _ = child.kill();
                break child.wait().ok();
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(25)),
            Err(e) => return Err(e.to_string()),
        }
    };
    // Whatever it left running goes with it.
    #[cfg(unix)]
    unsafe {
        libc::killpg(group, libc::SIGKILL);
    }
    #[cfg(windows)]
    trek_job::terminate(child.id());
    let (o, e) = (
        out.join().unwrap_or_default(),
        err.join().unwrap_or_default(),
    );
    // Every value it was given, in each form, whatever else Trek knows: the list Trek keeps
    // can be cleared meanwhile (a launch's sweep), and these must come out regardless.
    let mut known: Vec<(String, String)> = crate::session_secrets::known().as_ref().clone();
    for (name, value) in env {
        for form in super::encodings(value) {
            known.push((name.clone(), form));
        }
    }
    // Longest first: a value inside a longer form doesn't leave the rest of that form behind.
    known.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    let clean = |bytes: Vec<u8>| {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        // Scrubbed whole, then cut: a value split by the cut can't slip through in halves.
        let text = crate::session_secrets::scrub(&text, &known).into_owned();
        keep_ends(&text)
    };
    Ok(Output {
        stdout: clean(o),
        stderr: clean(e),
        code: status.and_then(|s| s.code()),
        timed_out,
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn env(name: &str, value: &str) -> Vec<(String, Zeroizing<String>)> {
        vec![(name.to_string(), Zeroizing::new(value.to_string()))]
    }

    #[test]
    fn the_value_is_in_the_commands_environment_and_never_in_what_comes_back() {
        let value = "unit-run-value-Q7xZ";
        let out = run(
            "echo \"got $UNIT_RUN\"; printf %s \"$UNIT_RUN\" | base64; echo oops >&2; exit 3",
            &env("UNIT_RUN", value),
            &std::env::temp_dir(),
            Duration::from_secs(20),
        )
        .unwrap();
        assert_eq!(out.code, Some(3));
        assert!(out.stdout.contains("got [UNIT_RUN hidden]"), "{out:?}");
        assert!(!out.report().contains(value), "{out:?}");
        assert!(
            !out.report().contains("dW5pdC1ydW4tdmFsdWUtUTd4Wg"),
            "base64 too: {out:?}"
        );
        assert_eq!(out.stderr.trim(), "oops");
    }

    #[test]
    fn the_value_in_a_basic_auth_header_or_hex_doesnt_come_back() {
        let value = "unit-run-value-Q7xZ-basic";
        let out = run(
            "printf 'Authorization: Basic %s\\n' \"$(printf 'bob:%s' \"$UNIT_RUN\" | base64)\"; printf %s \"$UNIT_RUN\" | xxd -p",
            &env("UNIT_RUN", value),
            &std::env::temp_dir(),
            Duration::from_secs(20),
        )
        .unwrap();
        use base64::Engine as _;
        let basic = base64::engine::general_purpose::STANDARD.encode(format!("bob:{value}"));
        assert!(!out.report().contains(&basic), "{out:?}");
        assert!(!out.report().contains(&hex::encode(value)), "{out:?}");
        assert!(out.stdout.contains("Authorization: Basic "), "{out:?}");
    }

    #[test]
    fn a_command_ends_at_its_limit_with_everything_it_started() {
        let marker = std::env::temp_dir().join(format!("trek-run-{}", uuid::Uuid::new_v4()));
        let started = Instant::now();
        let out = run(
            &format!("(sleep 3; touch '{}') & sleep 30", marker.display()),
            &[],
            &std::env::temp_dir(),
            Duration::from_secs(1),
        )
        .unwrap();
        assert!(
            out.timed_out && started.elapsed() < Duration::from_secs(10),
            "{out:?}"
        );
        std::thread::sleep(Duration::from_secs(4));
        assert!(
            !marker.exists(),
            "what it left in the background ended with it"
        );
    }

    #[test]
    fn a_long_output_keeps_its_ends() {
        let long = format!("{}MIDDLE{}", "a".repeat(40_000), "z".repeat(40_000));
        let kept = keep_ends(&long);
        assert!(kept.starts_with("aaa") && kept.ends_with("zzz") && !kept.contains("MIDDLE"));
        assert!(kept.contains("bytes left out"));
    }
}

#[cfg(test)]
mod rules_tests {
    use crate::permission_rules::{Call, PermissionRule, RuleAction, RuleKind, decide};

    #[test]
    fn the_users_rules_read_the_line_as_its_shell_does() {
        let deny_del = [PermissionRule::new(
            RuleKind::Command,
            "del",
            RuleAction::Deny,
        )];
        let line = "echo 'x & del /s /q notes & echo '";
        assert_eq!(super::rules_call(line).in_cmd, cfg!(windows));
        // cmd.exe quotes nothing with `'`: `del` runs, and the rule sees it.
        let in_cmd = decide(
            &deny_del,
            &Call::command_in_cmd("run_with_secrets", line),
            None,
        );
        assert_eq!(in_cmd.map(|v| v.action), Some(RuleAction::Deny));
        assert_eq!(
            decide(
                &deny_del,
                &Call::command_in_cmd("run_with_secrets", "d^el /q notes"),
                None
            )
            .map(|v| v.action),
            Some(RuleAction::Deny)
        );
        // sh reads it as one `echo`.
        assert_eq!(
            decide(&deny_del, &Call::command("run_with_secrets", line), None),
            None
        );
    }
}

/// The same on Windows, where the line goes through cmd.exe.
#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    fn env(name: &str, value: &str) -> Vec<(String, Zeroizing<String>)> {
        vec![(name.to_string(), Zeroizing::new(value.to_string()))]
    }

    #[test]
    fn the_value_is_in_a_cmd_lines_environment_and_never_in_what_comes_back() {
        let value = "unit-run-value-Q7xZ";
        let out = run(
            "echo got %UNIT_RUN% & echo oops 1>&2 & exit /b 3",
            &env("UNIT_RUN", value),
            &std::env::temp_dir(),
            Duration::from_secs(20),
        )
        .unwrap();
        assert_eq!(out.code, Some(3));
        assert!(out.stdout.contains("got [UNIT_RUN hidden]"), "{out:?}");
        assert!(!out.report().contains(value), "{out:?}");
        assert_eq!(out.stderr.trim(), "oops");
    }

    #[test]
    fn powershell_reads_it_as_env_name_and_its_base64_is_taken_out_too() {
        let value = "unit-run-value-Q7xZ";
        let out = run(
            "powershell -NoProfile -NonInteractive -Command \"[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($env:UNIT_RUN)); 'len ' + $env:UNIT_RUN.Length\"",
            &env("UNIT_RUN", value),
            &std::env::temp_dir(),
            Duration::from_secs(60),
        )
        .unwrap();
        assert!(out.stdout.contains("len 19"), "it got the value: {out:?}");
        assert!(
            !out.report().contains("dW5pdC1ydW4tdmFsdWUtUTd4Wg"),
            "base64 too: {out:?}"
        );
    }

    #[test]
    fn a_cmd_line_ends_at_its_limit() {
        let started = Instant::now();
        let out = run(
            "ping -n 30 127.0.0.1 >nul",
            &[],
            &std::env::temp_dir(),
            Duration::from_secs(1),
        )
        .unwrap();
        assert!(
            out.timed_out && started.elapsed() < Duration::from_secs(10),
            "{out:?}"
        );
    }
}
