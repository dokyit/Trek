//! Signing in to an MCP server that runs on this computer and keeps its own sign-in (Softeria's
//! `ms-365-mcp-server`): Trek runs the server's command with `--login`, which prints a page and a
//! code to enter there (OAuth's device flow, RFC 8628) and ends once the user has; and with
//! `--verify-login`, which says whether it's signed in. The tokens stay the server's (it keeps
//! them in its own cache), never Trek's or an agent's.

use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt as _, BufReader};

/// How long the code is good for at Microsoft (fifteen minutes), and so the sign-in.
pub const LOGIN_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const VERIFY_TIMEOUT: Duration = Duration::from_secs(60);

/// The page to open and the code to enter there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceCode {
    pub url: String,
    pub code: String,
}

/// The page and code in a line of the server's, as Microsoft's sign-in words it: "To sign in,
/// use a web browser to open the page https://login.microsoft.com/device and enter the code
/// ABCD1234 to authenticate."
pub fn device_code(line: &str) -> Option<DeviceCode> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let url = words
        .iter()
        .find(|w| w.starts_with("https://"))?
        .trim_end_matches(['.', ',', ')']);
    let at = words.iter().position(|w| w.eq_ignore_ascii_case("code"))?;
    let code = words
        .get(at + 1)?
        .trim_end_matches(['.', ',', ')'])
        .trim_matches(['"', '\'']);
    let code_like = !code.is_empty()
        && code.len() <= 16
        && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    code_like.then(|| DeviceCode {
        url: url.to_string(),
        code: code.to_string(),
    })
}

fn command(
    program: &str,
    args: &[String],
    extra: &str,
    env: &[(String, String)],
) -> tokio::process::Command {
    let mut cmd = trek_core::procs::async_command(crate::mcp_check::program_for(program, env));
    cmd.args(args)
        .arg(extra)
        .env("PATH", trek_core::detect::login_path())
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

fn not_started(program: &str, e: std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => {
            format!("{program} isn't installed, or isn't on your PATH (it comes with Node.js).")
        }
        _ => format!("{program} couldn't start: {e}"),
    }
}

/// Sign the server started by `program args` in: run it with `--login`, hand `code` the page
/// and code as soon as it prints them, and wait for the user to finish (the command ends well).
pub async fn login(
    program: &str,
    args: &[String],
    env: &[(String, String)],
    code: tokio::sync::oneshot::Sender<DeviceCode>,
) -> Result<(), String> {
    let mut child = crate::spawn_group(&mut command(program, args, "--login", env))
        .map_err(|e| not_started(program, e))?;
    let tail = crate::StderrTail::capture(child.stderr.take().expect("piped"), "mcp-login");
    let stdout = child.stdout.take().expect("piped");
    let run = async {
        let mut lines = BufReader::new(stdout).lines();
        let mut code = Some(code);
        let mut said = vec![];
        while let Ok(Some(line)) = lines.next_line().await {
            if let Some(found) = device_code(&line)
                && let Some(code) = code.take()
            {
                let _ = code.send(found);
            } else if !line.trim().is_empty() {
                said.push(line);
            }
        }
        let status = child.wait().await.map_err(|e| e.to_string())?;
        let last = said
            .into_iter()
            .chain(tail.lines())
            .filter(|l| !l.trim().is_empty())
            .next_back();
        match (status.success(), code.is_some(), last) {
            (true, false, _) => Ok(()),
            (true, true, _) => Err("It finished without giving a code to sign in with.".into()),
            (false, _, Some(line)) => Err(format!("The sign-in didn't finish: {}", line.trim())),
            (false, _, None) => Err("The sign-in didn't finish.".into()),
        }
    };
    let out = tokio::time::timeout(LOGIN_TIMEOUT, run).await;
    child.terminate().await;
    out.unwrap_or_else(|_| Err("The code wasn't entered within fifteen minutes.".into()))
}

/// Whether the server started by `program args` is signed in (`--verify-login`, which prints
/// `{"success": …}`), and who as where it says.
pub async fn signed_in(
    program: &str,
    args: &[String],
    env: &[(String, String)],
) -> Result<Option<String>, String> {
    let mut child = crate::spawn_group(&mut command(program, args, "--verify-login", env))
        .map_err(|e| not_started(program, e))?;
    let _tail = crate::StderrTail::capture(child.stderr.take().expect("piped"), "mcp-verify");
    let stdout = child.stdout.take().expect("piped");
    let read = async {
        let mut lines = BufReader::new(stdout).lines();
        let mut answer = None;
        while let Ok(Some(line)) = lines.next_line().await {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(line.trim())
                && v.get("success").is_some()
            {
                answer = Some(v);
            }
        }
        answer
    };
    let answer = tokio::time::timeout(VERIFY_TIMEOUT, read).await;
    child.terminate().await;
    let Ok(Some(v)) = answer else {
        return Err("It didn't say whether it's signed in.".into());
    };
    Ok(verified(&v))
}

/// What `--verify-login` said: who's signed in (an empty name when it doesn't say), or `None`.
fn verified(v: &serde_json::Value) -> Option<String> {
    if v["success"] != true {
        return None;
    }
    let user = &v["userData"];
    Some(
        ["userPrincipalName", "mail", "displayName"]
            .iter()
            .find_map(|k| user[k].as_str())
            .unwrap_or_default()
            .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_and_code_are_read_from_microsofts_line() {
        assert_eq!(
            device_code(
                "To sign in, use a web browser to open the page https://login.microsoft.com/device and enter the code AB12CD34E to authenticate."
            ),
            Some(DeviceCode {
                url: "https://login.microsoft.com/device".into(),
                code: "AB12CD34E".into()
            })
        );
        assert_eq!(device_code("Starting the server"), None);
        assert_eq!(device_code("see https://example.com"), None);
    }

    #[test]
    fn verify_login_says_who_or_nobody() {
        let no =
            serde_json::json!({"success": false, "message": "Login failed: No valid token found"});
        assert_eq!(verified(&no), None);
        let yes = serde_json::json!({"success": true, "userData": {"displayName": "Pat", "userPrincipalName": "pat@example.com"}});
        assert_eq!(verified(&yes).as_deref(), Some("pat@example.com"));
        let bare = serde_json::json!({"success": true});
        assert_eq!(verified(&bare).as_deref(), Some(""));
    }

    /// A stand-in for the server (a shell script): prints the code, then ends as the user
    /// finishing would; and says it's signed in.
    #[cfg(unix)]
    #[tokio::test]
    async fn login_hands_over_the_code_and_waits_for_the_end() {
        let dir = std::env::temp_dir().join(format!("trek-fake-ms365-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("fake-ms365");
        std::fs::write(
            &script,
            "#!/bin/sh\ncase \"$*\" in\n*--login*) echo 'To sign in, use a web browser to open the page https://login.microsoft.com/device and enter the code QWERTY12 to authenticate.'; sleep 0.2; echo 'Login successful'; exit 0;;\n*--verify-login*) echo '{\"success\":true,\"userData\":{\"mail\":\"pat@example.com\"}}';;\nesac\n",
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let program = script.display().to_string();
        let args = vec!["--preset".to_string(), "outlook".to_string()];
        let (tx, rx) = tokio::sync::oneshot::channel();
        login(&program, &args, &[], tx).await.unwrap();
        assert_eq!(rx.await.unwrap().code, "QWERTY12");
        assert_eq!(
            signed_in(&program, &args, &[]).await.unwrap().as_deref(),
            Some("pat@example.com")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
