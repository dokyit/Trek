//! Codex via `codex app-server` (JSON-RPC over stdio, newline-delimited, no `jsonrpc` field).
//! Uses the user's own Codex login (ChatGPT plan or API key).

use crate::codex_reads::Reads;
use crate::rules::Ruling;
use crate::{
    AgentEvent, BatchHandOff, Billing, Command, Decision, GroupChild, Prompt, Question,
    SessionConfig, StderrTail, Step, TaskEntry, clip, diff_stat, mcp_servers_json, plan_event,
    plan_row, plan_title,
};
use anyhow::{Context as _, Result, anyhow, bail};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncBufRead, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, ChildStdout};
use trek_core::catalog::ModelInfo;
use trek_core::permission_rules::{self, Call as RuleCall, PermissionRule};
use trek_core::store::{INTERRUPTED, interrupted};
use trek_core::{Effort, HandHolding, TokenUsage, UsageCost, detect};
use trek_i18n::{Said, said};

pub(crate) struct Rpc {
    pub(crate) stdin: ChildStdin,
    pub(crate) next_id: i64,
}

pub(crate) type RpcLines = crate::ProtocolLines<BufReader<ChildStdout>>;

impl Rpc {
    pub(crate) async fn send(&mut self, v: &Value) -> Result<()> {
        let mut s = serde_json::to_string(v)?;
        s.push('\n');
        self.stdin.write_all(s.as_bytes()).await?;
        self.stdin.flush().await?;
        Ok(())
    }

    pub(crate) async fn request(&mut self, method: &str, params: Value) -> Result<i64> {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({ "id": id, "method": method, "params": params }))
            .await?;
        Ok(id)
    }
}

/// Read until the response for `id` arrives, forwarding anything else.
pub(crate) async fn await_response<R: AsyncBufRead + Unpin>(
    lines: &mut crate::ProtocolLines<R>,
    id: i64,
    backlog: &mut Vec<Value>,
) -> Result<Value> {
    while let Some(line) = lines.next_line().await? {
        let Ok(v) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if v["id"].as_i64() == Some(id) && v.get("method").is_none() {
            if let Some(err) = v.get("error") {
                bail!(
                    "codex: {}",
                    err["message"].as_str().unwrap_or("request failed")
                );
            }
            return Ok(v["result"].clone());
        }
        backlog.push(v);
    }
    bail!(said!("usage-exited", agent = "codex app-server"))
}

const RESPONSE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

#[derive(Debug)]
pub(crate) struct ResponseTimeout(pub(crate) Said);

impl std::fmt::Display for ResponseTimeout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ResponseTimeout {}

async fn response_with_timeout<R: AsyncBufRead + Unpin>(
    lines: &mut crate::ProtocolLines<R>,
    id: i64,
    backlog: &mut Vec<Value>,
    method: &str,
    timeout: std::time::Duration,
) -> Result<Value> {
    match tokio::time::timeout(timeout, await_response(lines, id, backlog)).await {
        Ok(response) => response,
        Err(_) => Err(ResponseTimeout(said!(
            "error-no-answer",
            agent = "codex app-server",
            method = method,
            seconds = timeout.as_secs()
        ))
        .into()),
    }
}

async fn startup_response<R: AsyncBufRead + Unpin>(
    lines: &mut crate::ProtocolLines<R>,
    id: i64,
    backlog: &mut Vec<Value>,
    method: &str,
) -> Result<Value> {
    response_with_timeout(lines, id, backlog, method, RESPONSE_TIMEOUT).await
}

/// Notifications a session never reads. Opting out keeps streamed output Trek doesn't show off
/// the pipe. Commands' output it reads: a command can outlive its turn in a background terminal,
/// and its latest lines show while it runs.
const UNUSED_NOTIFICATIONS: &[&str] = &[
    "item/fileChange/outputDelta",
    "command/exec/outputDelta",
    "process/outputDelta",
    "hook/started",
    "hook/completed",
    "mcpServer/startupStatus/updated",
    "thread/status/changed",
];

/// End an app-server: its stdin first, the cue to exit and on Windows the only gentle one (see
/// `GroupChild::terminate`), then the group.
async fn stop(mut child: GroupChild, rpc: Rpc) {
    drop(rpc);
    child.terminate().await;
}

/// Spawn `codex app-server` in `cwd` and complete the initialize handshake. Messages that
/// arrive before the handshake completes are left in `backlog`. The experimental API is on
/// for Plan mode (`collaborationMode`).
pub(crate) async fn start_app_server(
    cwd: &Path,
    opt_out: &[&str],
    backlog: &mut Vec<Value>,
) -> Result<(GroupChild, Rpc, RpcLines, StderrTail)> {
    let bin =
        detect::which("codex").ok_or_else(|| anyhow!(crate::not_installed("Codex", "codex")))?;
    let mut command = trek_core::procs::async_command(bin);
    command
        .arg("app-server")
        .current_dir(cwd)
        .env("PATH", detect::login_path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    crate::strip_channel_env(&mut command);
    crate::sign_in_as_account(&mut command);
    let mut child =
        crate::spawn_group(&mut command).map_err(|e| crate::start_failed("codex app-server", e))?;
    let stderr = StderrTail::capture(child.stderr.take().unwrap(), "codex");
    let mut rpc = Rpc {
        stdin: child.stdin.take().unwrap(),
        next_id: 0,
    };
    let mut lines = crate::ProtocolLines::new(BufReader::new(child.stdout.take().unwrap()));
    let id = rpc
        .request(
            "initialize",
            json!({
                "clientInfo": { "name": "trek", "title": "Trek", "version": trek_core::VERSION },
                "capabilities": { "experimentalApi": true, "optOutNotificationMethods": opt_out },
            }),
        )
        .await?;
    if let Err(e) = startup_response(&mut lines, id, backlog, "initialize").await {
        stop(child, rpc).await;
        return Err(if e.to_string().contains("exited") {
            stderr.exited("Codex")
        } else {
            e
        });
    }
    rpc.send(&json!({ "method": "initialized" })).await?;
    Ok((child, rpc, lines, stderr))
}

/// `turn/start` input: local images first, then the text.
fn user_input(text: &str, images: &[PathBuf]) -> Value {
    let mut input: Vec<Value> = images
        .iter()
        .map(|p| json!({ "type": "localImage", "path": p.display().to_string() }))
        .collect();
    input.push(json!({ "type": "text", "text": text }));
    Value::Array(input)
}

/// `Context` from a `thread/tokenUsage/updated` notification. Matches Codex's own estimate of
/// what's in the window: the last request's input (cached included) plus its visible output;
/// reasoning tokens are dropped from context between turns.
fn context_event(p: &Value) -> Option<AgentEvent> {
    let usage = &p["tokenUsage"];
    let count = trek_core::TokenUsage::count;
    let window = count(&usage["modelContextWindow"])?;
    let last = |k: &str| count(&usage["last"][k]);
    let total = last("totalTokens")
        .unwrap_or_else(|| last("inputTokens").unwrap_or(0) + last("outputTokens").unwrap_or(0));
    let used = total.saturating_sub(last("reasoningOutputTokens").unwrap_or(0));
    Some(AgentEvent::Context { used, window })
}

/// Whether Codex has to check each command with Trek, for the user's rules to hold before it runs.
/// Only at Full access. Left to `on-request`, Codex runs what its sandbox allows without a word,
/// and `untrusted` would have it ask, but an approval there lets that command out of the sandbox
/// (checked against codex-cli 0.166 with a stand-in model: `touch ~/x`, accepted at workspace-write,
/// lands). A rule mustn't cost the user their sandbox, and Full access has none to lose. At the
/// other levels a rule answers what Codex does ask, and hears of the rest once it has run
/// (`after_the_fact`).
fn watches(h: HandHolding, rules: &[PermissionRule]) -> bool {
    h == HandHolding::FullAccess && permission_rules::watches_work(rules)
}

/// The `(approvalPolicy, approvalsReviewer)` for a turn.
fn policy_under(h: HandHolding, rules: &[PermissionRule]) -> (&'static str, &'static str) {
    let (_, approval, reviewer) = h.codex_policy();
    if watches(h, rules) {
        ("untrusted", reviewer)
    } else {
        (approval, reviewer)
    }
}

fn sandbox_policy(h: HandHolding) -> Value {
    match h.codex_policy().0 {
        "read-only" => json!({ "type": "readOnly" }),
        "danger-full-access" => json!({ "type": "dangerFullAccess" }),
        _ => json!({ "type": "workspaceWrite" }),
    }
}

fn effort_str(e: Effort) -> Option<&'static str> {
    // Codex app levels: low(Light) / medium / high / xhigh / max.
    match e {
        Effort::Off | Effort::Minimal | Effort::Low => Some("low"),
        Effort::Medium => Some("medium"),
        Effort::High => Some("high"),
        Effort::XHigh => Some("xhigh"),
        Effort::Max => Some("max"),
    }
}

/// A `TurnError` for a usage limit (or a rate limit Codex gave up retrying).
fn is_limit_error(error: &Value) -> bool {
    matches!(
        error["codexErrorInfo"].as_str(),
        Some("usageLimitExceeded" | "rateLimitExceeded")
    )
}

/// Copy what `update` reports over `into`, leaving what it leaves out (recursively for objects).
fn merge(into: &mut Value, update: &Value) {
    match (into.as_object_mut(), update.as_object()) {
        (Some(base), Some(new)) => {
            for (k, v) in new {
                if v.is_null() {
                    continue;
                }
                match base.get_mut(k) {
                    Some(old) if old.is_object() && v.is_object() => merge(old, v),
                    _ => {
                        base.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        _ if !update.is_null() => *into = update.clone(),
        _ => {}
    }
}

/// The id of the account's main limit (`limitId`); snapshots without one are its.
const MAIN_LIMIT: &str = "codex";

/// When the usage limit a turn failed at resets, from the rate-limit snapshots by limit id: the
/// one for the session's `model` if that's used up (a quota of its own), else the account's main
/// one, else any used up. And which limit that is.
fn limit_reset(
    snapshots: &BTreeMap<String, Value>,
    model: Option<&str>,
) -> (Option<i64>, Option<crate::LimitScope>) {
    let own = snapshots.iter().filter(|(id, s)| {
        *id != MAIN_LIMIT && model.is_some_and(|m| s["normalModelSlug"].as_str() == Some(m))
    });
    let main = snapshots.get_key_value(MAIN_LIMIT);
    let others = snapshots.iter().filter(|(id, _)| *id != MAIN_LIMIT);
    own.chain(main)
        .chain(others)
        .find_map(|(id, s)| snapshot_reset(s, (id != MAIN_LIMIT).then_some(id)))
        .map_or((None, None), |(at, scope)| (Some(at), Some(scope)))
}

/// When one rate-limit snapshot's used-up windows reset (the latest of them), and which limit that
/// is: a limit of its own (`id`, not the account's main one) by its name, else by its window.
fn snapshot_reset(snapshot: &Value, id: Option<&str>) -> Option<(i64, crate::LimitScope)> {
    let (at, mins) = ["primary", "secondary"]
        .iter()
        .map(|k| &snapshot[*k])
        .filter(|w| w["usedPercent"].as_f64().is_some_and(|p| p >= 100.))
        .filter_map(|w| {
            Some((
                trek_core::types::ms_of_secs(w["resetsAt"].as_i64()?),
                w["windowDurationMins"].as_i64(),
            ))
        })
        .max_by_key(|(at, _)| *at)?;
    let scope = match (id, mins) {
        (Some(id), _) => {
            crate::LimitScope::Model(snapshot["limitName"].as_str().unwrap_or(id).to_string())
        }
        (None, Some(300)) => crate::LimitScope::Session,
        (None, Some(10080)) => crate::LimitScope::Weekly,
        _ => crate::LimitScope::Other,
    };
    Some((at, scope))
}

/// How full the windows of one rate-limit snapshot are, for a session on `model`: the account's
/// main limit counts for every model, a limit of its own (`id`) only for the model it names.
/// Windows still without a percentage are left out.
fn windows_used(snapshot: &Value, id: &str, model: Option<&str>) -> Vec<AgentEvent> {
    let own = id != MAIN_LIMIT;
    if own && !model.is_some_and(|m| snapshot["normalModelSlug"].as_str() == Some(m)) {
        return vec![];
    }
    ["primary", "secondary"]
        .iter()
        .map(|k| &snapshot[*k])
        .filter_map(|w| {
            let percent = w["usedPercent"].as_f64()? as f32;
            let scope = match (own, w["windowDurationMins"].as_i64()) {
                (true, _) => crate::LimitScope::Model(
                    snapshot["limitName"].as_str().unwrap_or(id).to_string(),
                ),
                (false, Some(300)) => crate::LimitScope::Session,
                (false, Some(10080)) => crate::LimitScope::Weekly,
                _ => crate::LimitScope::Other,
            };
            Some(AgentEvent::LimitUsed {
                scope,
                percent,
                resets_at: w["resetsAt"].as_i64().map(trek_core::types::ms_of_secs),
            })
        })
        .collect()
}

/// Codex passes provider errors through as raw JSON; pull out the sentence a person can read.
fn readable_error(msg: &str) -> String {
    serde_json::from_str::<Value>(msg)
        .ok()
        .and_then(|v| {
            v["error"]["message"]
                .as_str()
                .or(v["message"].as_str())
                .map(String::from)
        })
        .unwrap_or_else(|| msg.to_string())
}

/// `/bin/zsh -lc 'touch a.txt'` → `touch a.txt`: the command as the model wrote it. On Windows
/// Codex wraps in `powershell.exe -NoProfile -Command <script>` (or `pwsh`, or `cmd.exe /c`).
fn unwrap_shell(cmd: &str) -> String {
    if let Some(script) = unwrap_windows_shell(cmd) {
        return script;
    }
    // Codex quotes the script as one word, in whatever mix of quotes it needs.
    match trek_core::mcp::split_posix_words(cmd).as_deref() {
        Ok([shell, flag, script])
            if matches!(shell.rsplit('/').next(), Some("sh" | "bash" | "zsh"))
                && matches!(flag.as_str(), "-lc" | "-c") =>
        {
            script.clone()
        }
        _ => cmd.to_string(),
    }
}

/// What Codex puts ahead of a PowerShell script so its output comes back as UTF-8: not part of the
/// command the model wrote.
const POWERSHELL_UTF8_PRELUDES: [&str; 2] = [
    "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8",
    "try { [Console]::OutputEncoding=[System.Text.Encoding]::UTF8 } catch {}",
];

/// `powershell.exe -NoProfile -Command 'Get-ChildItem'` → `Get-ChildItem`, and likewise for `pwsh`
/// and `cmd.exe /c`: the program may be a path (quoted when it has spaces), in any case, with or
/// without `.exe`. `None` when `cmd` isn't one of those wrappers.
fn unwrap_windows_shell(cmd: &str) -> Option<String> {
    let (program, mut rest) = next_word(cmd)?;
    let name = program.rsplit(['/', '\\']).next()?.to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    let powershell = matches!(name, "powershell" | "pwsh");
    if !powershell && name != "cmd" {
        return None;
    }
    let script = loop {
        let (word, after) = next_word(rest)?;
        match word.to_ascii_lowercase().as_str() {
            "-command" | "-c" if powershell => break after,
            "/c" if !powershell => break after,
            "-noprofile" | "-nologo" | "-noninteractive" | "-executionpolicybypass" | "-noexit"
                if powershell =>
            {
                rest = after
            }
            "-executionpolicy" | "-ep" if powershell => rest = next_word(after)?.1,
            "/d" | "/s" | "/q" if !powershell => rest = after,
            _ => return None,
        }
    };
    let script = script.trim();
    if script.is_empty() {
        return None;
    }
    let script = if script.len() >= 2 && script.starts_with('\'') && script.ends_with('\'') {
        script[1..script.len() - 1]
            .replace("'\"'\"'", "'")
            .replace("''", "'")
    } else if script.len() >= 2 && script.starts_with('"') && script.ends_with('"') {
        script[1..script.len() - 1]
            .replace("\\\"", "\"")
            .replace("`\"", "\"")
            .replace("\"\"", "\"")
    } else {
        script.to_string()
    };
    let mut script = script.as_str();
    if powershell {
        for prelude in POWERSHELL_UTF8_PRELUDES {
            if let Some(after) = script.strip_prefix(prelude) {
                script = after.trim_start_matches([';', ' ', '\r', '\n']);
            }
        }
    }
    Some(script.to_string())
}

/// The first word of `s` (a quoted one without its quotes) and what follows it.
fn next_word(s: &str) -> Option<(&str, &str)> {
    let s = s.trim_start();
    if let Some(inner) = s.strip_prefix(['\'', '"']) {
        let end = inner.find(&s[..1])?;
        return Some((&inner[..end], &inner[end + 1..]));
    }
    let end = s.find(char::is_whitespace).unwrap_or(s.len());
    (end > 0).then(|| (&s[..end], &s[end..]))
}

fn command_text(v: &Value) -> String {
    unwrap_shell(v["command"].as_str().unwrap_or_default())
}

/// What Codex is told of a command it left running, now over: the output is its to collect, from
/// the session it knows the command by (unnamed for one Codex asked about before it ran).
fn command_end(item: &Value) -> String {
    let session = item["processId"].as_str();
    let session = session.map_or(String::new(), |s| format!(" in session {s}"));
    let code = item["exitCode"].as_i64();
    let code = code.map_or("no exit code".into(), |c| format!("exit code {c}"));
    let command = clip(&command_text(item), 200);
    format!("The command left running{session} has ended with {code}: {command}")
}

fn change_paths(item: &Value) -> Vec<String> {
    item["changes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["path"].as_str())
        .map(String::from)
        .collect()
}

/// Lines a `fileChange` added and removed: a new file's content counts as added, a deleted
/// file's as removed, an update's unified diff line by line.
fn change_lines(item: &Value) -> (u32, u32) {
    item["changes"]
        .as_array()
        .into_iter()
        .flatten()
        .fold((0, 0), |(a, r), c| {
            let diff = c["diff"].as_str().unwrap_or_default();
            let n = diff.lines().count() as u32;
            match c["kind"]["type"].as_str() {
                Some("add") => (a + n, r),
                Some("delete") => (a, r + n),
                _ => {
                    let (a2, r2) = diff_stat(diff);
                    (a + a2 as u32, r + r2 as u32)
                }
            }
        })
}

/// All of a message's text, as Codex gives it back in its `userMessage`.
fn whole_text(input: &Value) -> String {
    message_text(&json!({ "content": input }))
}

/// The messages in `steers` that Codex's `userMessage` of `text` holds, taken out of it. It's one
/// of them, word for word; or some sent together, which may come as one: then it's made of them
/// whole, in the order sent, so one message's words inside another's ("status" in "show status")
/// never count for it. One of images alone is the message without words.
fn take_read(steers: &mut Vec<Value>, text: &str) -> Vec<Value> {
    if let Some(at) = steers
        .iter()
        .position(|s| whole_text(s).trim() == text.trim())
    {
        return vec![steers.remove(at)];
    }
    let words: Vec<String> = (steers.iter())
        .map(|s| whole_text(s).trim().to_string())
        .collect();
    let mut took = vec![];
    if !made_of(text, &words, 0, &mut took) {
        // Not of those alone (something came with them): the ones on lines of their own.
        let mut from = 0;
        for (i, words) in words.iter().enumerate().filter(|(_, w)| !w.is_empty()) {
            if let Some(at) = on_its_own_lines(&text[from..], words) {
                from += at + words.len();
                took.push(i);
            }
        }
    }
    let mut read: Vec<Value> = (took.iter().rev()).map(|i| steers.remove(*i)).collect();
    read.reverse();
    read
}

/// Whether `text` is some of `words`, whole and in their order from `from` on, with only white
/// space between them: which ones, into `took`.
fn made_of(text: &str, words: &[String], from: usize, took: &mut Vec<usize>) -> bool {
    let text = text.trim_start();
    if text.is_empty() {
        return !took.is_empty();
    }
    for (i, word) in words.iter().enumerate().skip(from) {
        let Some(rest) = text
            .strip_prefix(word.as_str())
            .filter(|_| !word.is_empty())
        else {
            continue;
        };
        if rest.is_empty() || rest.starts_with(char::is_whitespace) {
            took.push(i);
            if made_of(rest, words, i + 1, took) {
                return true;
            }
            took.pop();
        }
    }
    false
}

/// Where `words` stand in `text` with nothing else on their lines.
fn on_its_own_lines(text: &str, words: &str) -> Option<usize> {
    text.match_indices(words).map(|(at, _)| at).find(|at| {
        let (before, after) = (&text[..*at], &text[at + words.len()..]);
        (before.is_empty() || before.ends_with('\n'))
            && (after.is_empty() || after.starts_with('\n'))
    })
}

/// A message's text, to name it ("an image" when it's only images).
fn input_text(input: &Value) -> String {
    let text: Vec<&str> = input
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| i["text"].as_str())
        .collect();
    let text = text.join(" ");
    if text.trim().is_empty() {
        "an image".into()
    } else {
        format!("“{}”", clip(text.trim(), 80))
    }
}

/// A sub-agent's name from its path: `/root/pong_agent` → "pong agent".
fn agent_name(path: &str) -> String {
    path.rsplit('/')
        .next()
        .filter(|n| !n.is_empty())
        .unwrap_or("Subagent")
        .replace('_', " ")
}

/// What a sub-agent is doing, from one of its own items.
/// A tool item as its row is titled: (title, detail). `None` for items that aren't tool calls.
fn tool_row(item: &Value) -> Option<(String, String)> {
    Some(match item["type"].as_str()? {
        "commandExecution" => ("Run command".to_string(), command_text(item)),
        "fileChange" => ("Edit".to_string(), change_paths(item).join(", ")),
        "mcpToolCall" | "dynamicToolCall" => (mcp_title(item), String::new()),
        "webSearch" => (
            "Search the web".to_string(),
            item["query"].as_str().unwrap_or_default().to_string(),
        ),
        "imageView" => (
            "Read".to_string(),
            item["path"].as_str().unwrap_or_default().to_string(),
        ),
        _ => return None,
    })
}

fn activity(item: &Value) -> Option<String> {
    let s = match item["type"].as_str()? {
        "commandExecution" => format!("Running {}", command_text(item)),
        "fileChange" => format!("Editing {}", change_paths(item).join(", ")),
        "mcpToolCall" | "dynamicToolCall" => item["tool"].as_str()?.to_string(),
        "webSearch" => "Searching the web".to_string(),
        _ => return None,
    };
    Some(clip(&s, 80))
}

/// An MCP tool row's title: the tool's name, or for Trek's own server Claude's full name for it
/// (`mcp__trek-orchestrate__delegate_task`), so Trek tells its tools from another server's.
fn mcp_title(item: &Value) -> String {
    let tool = item["tool"].as_str().unwrap_or("Tool");
    match item["server"].as_str() {
        Some(server)
            if server == trek_core::orchestrate::SERVER || server == trek_ipc::browser::SERVER =>
        {
            format!("mcp__{server}__{tool}")
        }
        _ => tool.to_string(),
    }
}

/// The MCP servers Codex loads by itself here (its config's, without plugins), by name: a bot's
/// session turns each off. None found (Codex couldn't say in time) leaves none to turn off.
async fn own_server_names(cwd: &Path) -> Vec<String> {
    let Some(bin) = detect::which("codex") else {
        return vec![];
    };
    let mut command = trek_core::procs::async_command(bin);
    command
        .args(["-c", "features.plugins=false", "-c", "features.apps=false"])
        .args(["mcp", "list", "--json"])
        .current_dir(cwd)
        .env("PATH", detect::login_path())
        .stdin(Stdio::null());
    crate::strip_channel_env(&mut command);
    crate::sign_in_as_account(&mut command);
    let listed = tokio::time::timeout(std::time::Duration::from_secs(20), command.output()).await;
    let Ok(Ok(out)) = listed else {
        tracing::warn!("codex: couldn't list its own MCP servers for a bot's session");
        return vec![];
    };
    server_names(&String::from_utf8_lossy(&out.stdout))
}

/// The names in `codex mcp list --json`'s answer.
fn server_names(listed: &str) -> Vec<String> {
    serde_json::from_str::<Value>(listed)
        .ok()
        .and_then(|v| v.as_array().cloned())
        .into_iter()
        .flatten()
        .filter_map(|s| s["name"].as_str().map(String::from))
        .collect()
}

/// How a bot's session may search the web. Codex does that by itself, without asking: not at all
/// where nothing may come from there, and where every fetch is the user's call, or outside text
/// began it, only in OpenAI's own index, whatever the user's config says, so that no search of it
/// reaches a site. `None`: as the user has it.
fn search_mode(bot: &crate::BotSession) -> Option<&'static str> {
    match (bot.offline, bot.asks_all || bot.outside) {
        (true, _) => Some("disabled"),
        (false, true) => Some("cached"),
        _ => None,
    }
}

/// Codex's config for a bot's session (`SessionConfig::only_given_servers`): Trek's servers, every
/// other server of its own config off, and no ChatGPT apps or plugins (each can bring tools of
/// its own). Checked against Codex 0.176: `enabled = false` merges into the user's own entry.
fn bot_config(servers: Value, own: &[String]) -> Value {
    let mut map = servers.as_object().cloned().unwrap_or_default();
    for name in own {
        map.entry(name.clone())
            .or_insert_with(|| json!({ "enabled": false }));
    }
    json!({ "mcp_servers": map, "features": { "apps": false, "plugins": false } })
}

/// The person's hooks don't run, nor the program told of each turn's end. Codex 0.180 has the
/// switch; an earlier one takes no notice of it.
fn no_hooks(config: &mut Value) {
    config["features"]["hooks"] = json!(false);
    config["notify"] = json!([]);
}

/// `mcp_servers` for Codex's config: the shared shape for stdio servers, `url` and
/// `http_headers` for remote ones, with a tool timeout where a server needs longer than Codex's
/// default minute.
///
/// Along with a notice for each server that can't be handed to Codex (left out).
fn codex_mcp_servers(servers: &[crate::McpServer]) -> (Value, Vec<Said>) {
    codex_mcp_servers_with(
        servers,
        mcp_servers_json(servers, BatchHandOff::ResolvedPath),
    )
}

/// `codex_mcp_servers` on top of the servers' JSON as handed over (see `mcp_servers_json_with`).
fn codex_mcp_servers_with(
    servers: &[crate::McpServer],
    (mut out, left_out): (Value, Vec<Said>),
) -> (Value, Vec<Said>) {
    for s in servers {
        let Some(entry) = out.get_mut(&s.name) else {
            continue;
        };
        if let crate::McpTransport::Http { url, headers } = &s.transport {
            let headers: serde_json::Map<String, Value> =
                headers.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
            *entry = json!({ "url": url });
            if !headers.is_empty() {
                entry["http_headers"] = Value::Object(headers);
            }
        }
        if let Some(secs) = s.tool_timeout_secs {
            entry["tool_timeout_sec"] = json!(secs);
        }
    }
    (out, left_out)
}

/// What one of a sub-agent's own items gave back once it completed: (output, ok). `None` for
/// items that aren't calls.
fn sub_item_result(item: &Value) -> Option<(String, bool)> {
    let status = item["status"].as_str().unwrap_or_default();
    Some(match item["type"].as_str()? {
        "commandExecution" => (
            clip(item["aggregatedOutput"].as_str().unwrap_or_default(), 4000),
            status == "completed" && item["exitCode"].as_i64().unwrap_or(0) == 0,
        ),
        "fileChange" => (String::new(), status == "completed"),
        "mcpToolCall" | "dynamicToolCall" => (
            clip(&tool_output(item), 4000),
            status != "failed" && item["success"] != false,
        ),
        "webSearch" | "imageView" => (String::new(), true),
        _ => return None,
    })
}

/// A `userMessage` item's text.
fn message_text(item: &Value) -> String {
    item["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn tool_output(item: &Value) -> String {
    let text: Vec<&str> = item["result"]["content"]
        .as_array()
        .or(item["contentItems"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|c| c["text"].as_str())
        .collect();
    let out = if text.is_empty() {
        item["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    } else {
        text.join("\n")
    };
    clip(&out, 8000)
}

/// One line per requested grant, then the reason.
fn permissions_summary(p: &Value) -> String {
    let perms = &p["permissions"];
    let fs = &perms["fileSystem"];
    let mut lines = vec![];
    if perms["network"]["enabled"] == true {
        lines.push("Network access".to_string());
    }
    for (key, label) in [("write", "Write"), ("read", "Read")] {
        let paths: Vec<&str> = fs[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p.as_str())
            .collect();
        if !paths.is_empty() {
            lines.push(format!("{label}: {}", paths.join(", ")));
        }
    }
    for e in fs["entries"].as_array().into_iter().flatten() {
        let path = &e["path"];
        let target = path["path"]
            .as_str()
            .or(path["pattern"].as_str())
            .map(String::from)
            .unwrap_or_else(|| {
                path["value"]["kind"]
                    .as_str()
                    .unwrap_or("files")
                    .replace('_', " ")
            });
        let access = crate::status::capitalize(e["access"].as_str().unwrap_or("read"));
        lines.push(format!("{access}: {target}"));
    }
    if let Some(r) = p["reason"].as_str().filter(|r| !r.is_empty()) {
        lines.push(r.to_string());
    }
    lines.join("\n")
}

fn approval_decision(d: Decision) -> &'static str {
    match d {
        Decision::Allow => "accept",
        Decision::AllowForSession => "acceptForSession",
        Decision::Deny => "decline",
    }
}

/// Whether an `mcpServer/elicitation/request` is Codex's own check on a tool call, not the
/// server asking the user for something.
fn is_mcp_call_check(p: &Value) -> bool {
    p["_meta"]["codex_approval_kind"] == "mcp_tool_call"
        && p["serverName"].as_str().is_some_and(|s| !s.is_empty())
        && p["_meta"]["tool_name"]
            .as_str()
            .is_some_and(|t| !t.is_empty())
}

/// The answer to `is_mcp_call_check`'s question.
fn mcp_call_answer(d: Decision) -> Value {
    match d {
        Decision::Allow => json!({ "action": "accept", "content": {} }),
        Decision::AllowForSession => {
            json!({ "action": "accept", "content": {}, "_meta": { "persist": "session" } })
        }
        Decision::Deny => json!({ "action": "decline" }),
    }
}

/// What the approval card says of a tool call: the server and tool, then what it's given.
fn mcp_call_detail(server: &str, tool: &str, p: &Value) -> String {
    let given = &p["_meta"]["tool_params"];
    match given.as_object().filter(|o| !o.is_empty()) {
        Some(_) => format!("{server} {tool}\n{given}"),
        None => format!("{server} {tool}"),
    }
}

/// `item/permissions/requestApproval` answer: grant what was asked (this turn or the whole
/// session), or nothing.
fn permissions_grant(requested: &Value, d: Decision) -> Value {
    match d {
        Decision::Allow => json!({ "permissions": requested, "scope": "turn" }),
        Decision::AllowForSession => json!({ "permissions": requested, "scope": "session" }),
        Decision::Deny => json!({ "permissions": {} }),
    }
}

/// `{id: {answers: [..]}}`. Trek answers by question text; answers that name no question are
/// taken in order. Questions left unanswered are left out.
fn question_answers(ids: &[(String, String)], answers: &[(String, String)]) -> Value {
    let mut out = serde_json::Map::new();
    for (i, (question, id)) in ids.iter().enumerate() {
        let by_order = || {
            answers
                .get(i)
                .filter(|(q, _)| !ids.iter().any(|(known, _)| known == q))
        };
        if let Some((_, a)) = answers
            .iter()
            .find(|(q, _)| q == question)
            .or_else(by_order)
            .filter(|(_, a)| !a.is_empty())
        {
            out.insert(id.clone(), json!({ "answers": [a] }));
        }
    }
    Value::Object(out)
}

/// Request ids of plans offered after their turn: `codex-plan-<turn id>`.
const PLAN_REQUEST: &str = "codex-plan-";

/// Trek's id for a server request.
fn request_key(rpc_id: &Value) -> String {
    format!(
        "codex-{}",
        rpc_id
            .as_str()
            .map(String::from)
            .unwrap_or_else(|| rpc_id.to_string())
    )
}

/// What one of our requests was, so its response can be acted on.
enum Call {
    Start,
    /// A steer into turn `turn`; `retried` once it has gone out a second time.
    Steer {
        input: Value,
        turn: String,
        retried: bool,
    },
    /// `account/read`, sent before the session starts: how the login is billed.
    Account,
    /// `thread/backgroundTerminals/terminate` for the command run by item `0`.
    Terminate(String),
    /// `thread/backgroundTerminals/list`: which terminals the commands left running are in.
    Terminals {
        missing: HashSet<String>,
        cursors: HashSet<String>,
        retry: bool,
    },
    /// `turn/steer` (or with `stop`, `turn/interrupt`) into the turn of a sub-agent's own thread.
    SubAgent {
        stop: bool,
    },
    Other,
}

#[derive(Debug, Clone, PartialEq)]
enum Turn {
    Idle,
    /// `turn/start` is out; its id isn't known yet.
    Starting,
    Running(String),
}

/// Something waiting on the user.
enum Pending {
    Approval(Value),
    /// A call to an MCP server's tool (`is_mcp_call_check`).
    McpCall {
        rpc_id: Value,
        /// A rule wants every such call asked about, so a yes is never for the whole session
        /// (Codex would stop asking, and the rule would no longer see them).
        each_time: bool,
    },
    Permissions {
        rpc_id: Value,
        requested: Value,
    },
    /// `(question, id)` pairs, to key the answers.
    Questions {
        rpc_id: Value,
        ids: Vec<(String, String)>,
    },
    /// The plan a Plan-mode turn proposed; approving it starts the work.
    Plan,
}

struct SubAgent {
    /// The tool row (and task id) it shows on. Each run of the same agent gets its own.
    row: String,
    runs: u32,
    tool_uses: u64,
    /// Its latest message: the row's output once it finishes.
    last: String,
    done: bool,
    /// The model it was spawned on, when not the session's.
    model: Option<String>,
    /// The turn its own thread runs now: what a message for it steers, and a stop interrupts.
    turn: Option<String>,
    /// It has said what it was told (its thread's first message).
    prompted: bool,
}

/// What handling one message produced: events for the UI, messages for Codex.
#[derive(Default, Debug)]
struct Out {
    events: Vec<AgentEvent>,
    send: Vec<Value>,
}

/// What's said of messages the turn was stopped before Codex took.
fn unread(inputs: &[Value]) -> Said {
    let texts: Vec<String> = inputs.iter().map(input_text).collect();
    said!("notice-codex-unread", messages = texts.join("\n\n"))
}

/// One Codex thread: app-server messages become events, commands become requests.
struct Session {
    thread_id: String,
    model: Option<String>,
    effort: Effort,
    hand_holding: HandHolding,
    /// The profile that holds commands to the project's files at Supervised (`codex_reads`), once
    /// Codex has taken it.
    reads: Option<String>,
    fast: Option<String>,
    /// Trek's plan mode: turns run in Codex's Plan collaboration mode.
    plan: bool,
    /// The collaboration mode Codex last reported, so leaving Plan mode is said explicitly.
    mode: Option<String>,
    turn: Turn,
    /// A turn has been started in this session.
    started: bool,
    /// Messages sent while `turn/start` was in flight; they steer the turn once its id is known.
    held: Vec<Value>,
    /// Steers Codex refused because the turn was ending: they start the next turn.
    after_turn: Vec<Value>,
    /// Interrupt the starting turn as soon as it has an id.
    interrupt: bool,
    /// The turn last told to stop. A message from before that which it never took doesn't start
    /// one of its own after it: the Stop would be undone.
    stopped: Option<String>,
    /// Messages sent after the Stop, while that turn still ends: they start the next turn.
    after_stop: Vec<Value>,
    /// Messages sent mid-turn that Codex hasn't said it took in (its `userMessage` item), in
    /// order. It ends whatever wait it's in to take one, and leaves the command running.
    steers: Vec<Value>,
    /// The turn last interrupted to have the messages in `steers` read: they start the next one,
    /// as the same turn to the user.
    cut_short: Option<String>,
    /// The first of those, which the turn now starting was given: read once Codex has it.
    handed: Option<Value>,
    calls: HashMap<i64, Call>,
    next_id: i64,
    /// Questions and approvals by Trek request id.
    pending: HashMap<String, Pending>,
    /// The running Plan-mode turn's proposed plan.
    proposed: Option<String>,
    /// The plan as it streams: `(item id, text so far, row shown)`. Its row appears once the
    /// first line (the title) is in.
    drafting: Option<(String, String, bool)>,
    /// A fatal error reported before its `turn/completed`.
    turn_error: Option<String>,
    /// This turn runs under the policy that has Codex ask about everything, so the rules see it
    /// (`watches`): Trek says yes to what they don't name.
    watching: bool,
    /// Items Codex asked about before running them: the rules have had their say.
    asked: HashSet<String>,
    /// Nothing may change here (`SessionConfig::read_only`): no allow rule overrules that.
    read_only: bool,
    /// The rules to go by, in place of the ones in force.
    rules: Option<Vec<PermissionRule>>,
    /// A bot's own rules (`SessionConfig::bot`), tried before the user's.
    bot: Option<crate::BotSession>,
    /// `fileChange` item id → its paths, for the approval card.
    edits: HashMap<String, Vec<String>>,
    /// The thread's folder: edits inside it go ahead at Auto-accept edits.
    cwd: PathBuf,
    /// A recap of the conversation for the first message: the thread couldn't be taken back to
    /// where the conversation now ends, so this is a new one.
    recap: Option<String>,
    /// Sub-agents by their thread id.
    agents: HashMap<String, SubAgent>,
    plan_updates: u32,
    /// The account's rate limits as Codex last reported them (`account/rateLimits/updated`), by
    /// limit id: when a usage limit resets.
    rate_limits: BTreeMap<String, Value>,
    /// The running turn failed at a usage limit (`usageLimitExceeded`).
    limited: bool,
    /// Each Codex thread's token total as last reported (this one's and its sub-agents').
    token_totals: HashMap<String, TokenUsage>,
    /// Tokens the running turn has used so far, by model, and what they cost (priced per
    /// request), sent as `Usage` when it ends.
    turn_tokens: Vec<(Option<String>, TokenUsage, Option<UsageCost>)>,
    /// Commands running in this thread, by item id: the command and the end of its output so far.
    commands: HashMap<String, (String, String)>,
    /// Commands that outlived the turn that started them (Codex's background terminals), in the
    /// order they were left running.
    background: Vec<String>,
    /// One delayed retry if a newly approved terminal wasn't visible yet.
    retry_terminals: Option<tokio::time::Instant>,
    /// Codex's own ids for the terminals commands run in, by item id: what stopping one takes.
    processes: HashMap<String, String>,
    /// Commands that ended in the step the turn is on, as `wake` tells of them.
    ended: Vec<String>,
    /// Those of a step that's over: Codex tells the model of them as its next step begins. With no
    /// next step they start a turn (`wake`), as Codex never starts one by itself.
    untold: Vec<String>,
    /// A normal turn can request one follow-up. A follow-up never arms another.
    wake_request: Option<i64>,
    /// Commands still running when a model step ended. A foreground command that
    /// finishes in the step that launched it cannot justify another turn.
    across_steps: HashSet<String>,
    may_wake: bool,
    /// Windows (a field so both platforms' behaviour is tested on either).
    windows: bool,
    /// The user has been told Codex's Windows sandbox isn't set up.
    sandbox_told: bool,
}

/// A command Codex's Windows sandbox couldn't start: its sandbox hasn't had the one-time setup,
/// and every command under Supervised or Auto fails before it starts, with an output that says
/// the sandbox's "setup refresh had errors" (Codex 0.162.0).
fn sandbox_not_set_up(item: &Value, windows: bool) -> bool {
    windows
        && item["type"] == "commandExecution"
        && item["status"] == "failed"
        && item["aggregatedOutput"]
            .as_str()
            .is_some_and(|o| o.contains("setup refresh had errors"))
}

/// What the user is told when `sandbox_not_set_up`.
pub const SANDBOX_SETUP_NOTICE: &str = "Codex's Windows sandbox needs its one-time setup, so its commands fail before they start. Run codex once in a terminal and accept the sandbox setup it asks for (Set up in Terminal does it in Trek's), or set this thread's access to Full access.";

impl Session {
    fn new(thread_id: String, config: &SessionConfig, opened: &Value, next_id: i64) -> Self {
        Session {
            thread_id,
            model: opened["model"]
                .as_str()
                .map(String::from)
                .or(config.model.clone()),
            effort: config.effort,
            hand_holding: config.hand_holding,
            reads: None,
            watching: watches(config.hand_holding, &config.rules()),
            asked: HashSet::new(),
            read_only: config.read_only,
            rules: None,
            bot: config.bot.clone(),
            fast: config.fast.clone(),
            plan: config.plan,
            mode: opened["collaborationMode"]["mode"]
                .as_str()
                .map(String::from),
            turn: Turn::Idle,
            started: false,
            held: vec![],
            after_turn: vec![],
            stopped: None,
            after_stop: vec![],
            steers: vec![],
            handed: None,
            cut_short: None,
            interrupt: false,
            calls: HashMap::new(),
            next_id,
            pending: HashMap::new(),
            proposed: None,
            drafting: None,
            turn_error: None,
            edits: HashMap::new(),
            cwd: config.cwd.clone(),
            recap: None,
            agents: HashMap::new(),
            plan_updates: 0,
            rate_limits: BTreeMap::new(),
            limited: false,
            token_totals: HashMap::new(),
            turn_tokens: vec![],
            commands: HashMap::new(),
            background: vec![],
            retry_terminals: None,
            processes: HashMap::new(),
            ended: vec![],
            untold: vec![],
            may_wake: false,
            wake_request: None,
            across_steps: HashSet::new(),
            windows: cfg!(windows),
            sandbox_told: false,
        }
    }

    /// The commands left running in the background, as `AgentEvent::Background` lists them.
    /// Those Codex said which terminal they run in can be stopped (`thread/backgroundTerminals/terminate`).
    fn background_event(&self) -> AgentEvent {
        let tasks = self
            .background
            .iter()
            .filter_map(|id| {
                let (command, _) = self.commands.get(id)?;
                let stoppable = self.processes.contains_key(id);
                Some(crate::BackgroundTask {
                    id: id.clone(),
                    kind: crate::BackgroundKind::Shell,
                    title: command.clone(),
                    call: Some(id.clone()),
                    readable: true,
                    stoppable,
                })
            })
            .collect();
        AgentEvent::Background(tasks)
    }

    /// Command `id` is no longer running: off the list of those in the background.
    fn command_gone(&mut self, id: &str, out: &mut Out) {
        self.across_steps.remove(id);
        self.commands.remove(id);
        self.processes.remove(id);
        if let Some(ix) = self.background.iter().position(|b| b == id) {
            self.background.remove(ix);
            out.events.push(self.background_event());
        }
    }

    /// Command `id`, stopped on request, has ended: its row gets the output it had.
    fn command_ended(&mut self, id: &str, out: &mut Out) {
        let Some((_, output)) = self.commands.get(id).cloned() else {
            return;
        };
        self.command_gone(id, out);
        out.events.push(AgentEvent::ToolFinished {
            id: id.to_string(),
            output,
            ok: false,
        });
    }

    /// The workspace decides after it has applied pauses, queued messages and shutdowns.
    /// Completions arriving before the answer share a single request.
    fn wake(&mut self, out: &mut Out) {
        if self.untold.is_empty()
            || !self.may_wake
            || self.busy()
            || !self.pending.is_empty()
            || self.wake_request.is_some()
        {
            return;
        }
        self.next_id += 1;
        self.wake_request = Some(self.next_id);
        out.events.push(AgentEvent::BackgroundWake(self.next_id));
    }

    fn wake_allowed(&mut self, request: i64, out: &mut Out) {
        if self.wake_request != Some(request)
            || !self.may_wake
            || self.busy()
            || !self.pending.is_empty()
            || self.untold.is_empty()
        {
            return;
        }
        let ended = std::mem::take(&mut self.untold);
        let mut m = self.turn_start(json!([]));
        m["params"]["toolOutput"] =
            json!({ "name": "background_command", "output": ended.join("\n") });
        out.send.push(m);
        out.events.push(AgentEvent::TurnBegan);
    }

    fn busy(&self) -> bool {
        self.turn != Turn::Idle
    }

    fn request(&mut self, method: &str, params: Value, call: Call) -> Value {
        self.next_id += 1;
        self.calls.insert(self.next_id, call);
        json!({ "id": self.next_id, "method": method, "params": params })
    }

    /// What the user is told when a Supervised thread's commands can read any file without asking:
    /// this Codex doesn't take the profile that would hold them to the project's.
    fn reads_anywhere(&self) -> Option<AgentEvent> {
        (self.reads.is_none() && !self.windows)
            .then(|| AgentEvent::Notice(said!("notice-codex-reads-anywhere")))
    }

    fn turn_start(&mut self, input: Value) -> Value {
        let rules = self.rules();
        let (approval, reviewer) = policy_under(self.hand_holding, &rules);
        self.watching = watches(self.hand_holding, &rules);
        let mut p = json!({
            "threadId": self.thread_id,
            "input": input,
            "approvalPolicy": approval,
            "approvalsReviewer": reviewer,
            "serviceTier": self.fast.clone().unwrap_or_else(|| "default".into()),
        });
        match &self.reads {
            // Only the project's files are read without asking, planning or not.
            Some(profile) if self.hand_holding == HandHolding::Supervised => {
                p["permissions"] = json!(profile)
            }
            // Planning only reads, whatever the level.
            _ if self.plan => p["sandboxPolicy"] = json!({ "type": "readOnly" }),
            _ => p["sandboxPolicy"] = sandbox_policy(self.hand_holding),
        }
        if let Some(e) = effort_str(self.effort) {
            p["effort"] = json!(e);
        }
        if let Some(m) = &self.model {
            p["model"] = json!(m);
        }
        // Plan mode is a collaboration mode, and it sticks: leaving it is said explicitly too.
        if self.plan || self.mode.as_deref() == Some("plan") {
            let mode = if self.plan { "plan" } else { "default" };
            p["collaborationMode"] = json!({
                "mode": mode,
                "settings": { "model": self.model.clone().unwrap_or_default(), "reasoning_effort": effort_str(self.effort), "developer_instructions": null },
            });
            self.mode = Some(mode.into());
        }
        self.turn = Turn::Starting;
        self.started = true;
        self.turn_error = None;
        self.proposed = None;
        self.drafting = None;
        // Only a normal prompt can arm a follow-up. Tool output has no user input.
        self.may_wake = p["input"].as_array().is_some_and(|items| !items.is_empty());
        self.wake_request = None;
        self.across_steps.clear();
        self.ended.clear();
        self.untold.clear();
        // A plan offered after the last turn is answered by this message instead.
        self.pending.retain(|_, p| !matches!(p, Pending::Plan));
        self.request("turn/start", p, Call::Start)
    }

    /// A user message: starts a turn, or steers the running one.
    fn prompt(&mut self, input: Value, retried: bool, out: &mut Out) {
        // The turn is being cut short for the messages before it: it goes with them.
        if matches!(&self.turn, Turn::Running(id) if self.cut_short.as_ref() == Some(id)) {
            self.steers.push(input);
            return;
        }
        match self.turn.clone() {
            Turn::Idle => {
                let m = self.turn_start(input);
                out.send.push(m);
            }
            Turn::Starting if self.interrupt => self.after_stop.push(input),
            Turn::Starting => self.held.push(input),
            Turn::Running(id) if self.stopped.as_ref() == Some(&id) => self.after_stop.push(input),
            Turn::Running(id) => {
                let params =
                    json!({ "threadId": self.thread_id, "expectedTurnId": id, "input": input });
                self.steers.push(input.clone());
                let m = self.request(
                    "turn/steer",
                    params,
                    Call::Steer {
                        input,
                        turn: id,
                        retried,
                    },
                );
                out.send.push(m);
            }
        }
    }

    /// Codex refused a steer. The message is never dropped: it goes into whatever turn is next.
    fn steer_failed(&mut self, input: Value, turn: String, retried: bool, out: &mut Out) {
        // That turn was cut short for it already: it starts the next one.
        if self.cut_short.as_ref() == Some(&turn) {
            return;
        }
        // Once its turn is over, one that reads the same is a later turn's.
        if matches!(&self.turn, Turn::Running(id) if *id == turn)
            && let Some(at) = self.steers.iter().position(|s| *s == input)
        {
            self.steers.remove(at);
        }
        // It was stopped, rather: the message doesn't go on in whatever runs now.
        if self.stopped.as_ref() == Some(&turn) {
            out.events.push(AgentEvent::Notice(unread(&[input])));
            return;
        }
        match self.turn.clone() {
            // The turn ended first ("no active turn to steer"): the message starts the next one.
            Turn::Idle => self.prompt(input, true, out),
            Turn::Starting => self.held.push(input),
            // A newer turn is running: steer into that one instead.
            Turn::Running(id) if id != turn && !retried => self.prompt(input, true, out),
            // Codex is ending this turn and its `turn/completed` hasn't arrived yet (or the retry
            // was refused too): the message starts the next turn.
            Turn::Running(_) => self.after_turn.push(input),
        }
    }

    /// The turn has an id: send what was held for it.
    fn running(&mut self, id: String, out: &mut Out) {
        self.turn = Turn::Running(id.clone());
        if let Some(first) = self.handed.take() {
            out.events.push(AgentEvent::Read(whole_text(&first)));
        }
        for input in std::mem::take(&mut self.held) {
            self.prompt(input, false, out);
        }
        if std::mem::take(&mut self.interrupt) {
            self.stopped = Some(id.clone());
            let m = self.request(
                "turn/interrupt",
                json!({ "threadId": self.thread_id, "turnId": id }),
                Call::Other,
            );
            out.send.push(m);
        }
    }

    fn command(&mut self, cmd: Command) -> Out {
        let mut out = Out::default();
        match cmd {
            // Codex compacts by request. As a message it would just be words to the model, which
            // would answer them and fill the context a little more.
            Command::Prompt { text, images }
                if text.trim() == "/compact" && images.is_empty() && self.turn == Turn::Idle =>
            {
                self.may_wake = false;
                self.wake_request = None;
                self.turn = Turn::Starting;
                self.turn_error = None;
                let m = self.request(
                    "thread/compact/start",
                    json!({ "threadId": self.thread_id }),
                    Call::Start,
                );
                out.send.push(m);
            }
            Command::Prompt { text, images } => {
                let text = match self.recap.take() {
                    Some(r) => crate::recap_prompt(&r, &text),
                    None => text,
                };
                self.prompt(user_input(&text, &images), false, &mut out)
            }
            // Codex makes way by itself: a message ends the wait it's in, and the command goes on.
            Command::MakeWay | Command::Warm | Command::Transcript(_) => {}
            Command::ReadNow => {
                if let Turn::Running(id) = self.turn.clone()
                    && self.stopped.as_ref() != Some(&id)
                    && self.cut_short.as_ref() != Some(&id)
                    && !self.steers.is_empty()
                {
                    self.cut_short = Some(id.clone());
                    let m = self.request(
                        "turn/interrupt",
                        json!({ "threadId": self.thread_id, "turnId": id }),
                        Call::Other,
                    );
                    out.send.push(m);
                }
            }
            Command::WakeBackground(request) => self.wake_allowed(request, &mut out),
            Command::Interrupt => match self.turn.clone() {
                Turn::Running(id) => {
                    self.cut_short = None;
                    self.stopped = Some(id.clone());
                    let m = self.request(
                        "turn/interrupt",
                        json!({ "threadId": self.thread_id, "turnId": id }),
                        Call::Other,
                    );
                    out.send.push(m);
                }
                Turn::Starting => self.interrupt = true,
                Turn::Idle => self.may_wake = false,
            },
            Command::SetHandHolding(h) => {
                let was = std::mem::replace(&mut self.hand_holding, h);
                if h == HandHolding::Supervised && was != h {
                    out.events.extend(self.reads_anywhere());
                }
            }
            Command::SetModel { model, effort } => {
                self.model = Some(model);
                self.effort = effort;
            }
            // Read per turn (`turn/start`), so the next one runs with them.
            Command::SetModes { plan, fast, effort } => {
                self.plan = plan;
                self.fast = fast;
                self.effort = effort;
            }
            Command::Respond {
                request_id,
                decision,
            } => self.respond(&request_id, decision, &mut out),
            Command::Answer {
                request_id,
                answers,
            } => match self.pending.remove(&request_id) {
                Some(Pending::Questions { rpc_id, ids }) => {
                    out.send.push(json!({ "id": rpc_id, "result": { "answers": question_answers(&ids, &answers) } }));
                }
                Some(other) => {
                    self.pending.insert(request_id, other);
                }
                None => {}
            },
            Command::ReadTask { id } => {
                if let Some((_, output)) = self.commands.get(&id) {
                    out.events.push(AgentEvent::TaskOutput {
                        id,
                        output: output.clone(),
                    });
                }
            }
            Command::StopTask { id } => {
                if let Some(process) = self.processes.get(&id).cloned() {
                    let m = self.request(
                        "thread/backgroundTerminals/terminate",
                        json!({ "threadId": self.thread_id, "processId": process }),
                        Call::Terminate(id),
                    );
                    out.send.push(m);
                } else if let Some((thread, turn)) = self.sub_agent_turn(&id) {
                    // One of its sub-agents, by its row: its own thread's turn is interrupted.
                    let m = self.request(
                        "turn/interrupt",
                        json!({ "threadId": thread, "turnId": turn }),
                        Call::SubAgent { stop: true },
                    );
                    out.send.push(m);
                }
            }
            Command::MessageTask { id, text } => match self.sub_agent_turn(&id) {
                // Steered into the turn its own thread runs, as the parent's own are.
                Some((thread, turn)) => {
                    let m = self.request(
                        "turn/steer",
                        json!({ "threadId": thread, "expectedTurnId": turn, "input": user_input(&text, &[]) }),
                        Call::SubAgent { stop: false },
                    );
                    out.send.push(m);
                }
                None => out
                    .events
                    .push(AgentEvent::Notice(said!("notice-codex-sub-agent-finished"))),
            },
            Command::Replying | Command::Shutdown => {}
        }
        out
    }

    fn respond(&mut self, request_id: &str, decision: Decision, out: &mut Out) {
        let pending = match self.pending.remove(request_id) {
            Some(p) => p,
            // A plan offered by this thread's previous session (it restarted while the plan
            // waited). Nothing has run here since, so it's still the latest plan.
            None if request_id.starts_with(PLAN_REQUEST) && !self.started => Pending::Plan,
            None => return,
        };
        match pending {
            Pending::Approval(rpc_id) => out.send.push(
                json!({ "id": rpc_id, "result": { "decision": approval_decision(decision) } }),
            ),
            Pending::McpCall { rpc_id, each_time } => {
                let decision = match decision {
                    Decision::AllowForSession if each_time => Decision::Allow,
                    d => d,
                };
                out.send
                    .push(json!({ "id": rpc_id, "result": mcp_call_answer(decision) }));
            }
            Pending::Permissions { rpc_id, requested } => out
                .send
                .push(json!({ "id": rpc_id, "result": permissions_grant(&requested, decision) })),
            // Skipped: no answers, and the model carries on without them.
            Pending::Questions { rpc_id, .. } => out
                .send
                .push(json!({ "id": rpc_id, "result": { "answers": {} } })),
            // Codex's own "Implement this plan?": leave Plan mode and start the work. Keeping
            // on planning needs nothing; the user's next message goes to Plan mode.
            Pending::Plan if decision != Decision::Deny => {
                self.plan = false;
                // The plan came from a Plan-mode turn, so the thread is in Plan mode whatever
                // a resumed session reported: leave it explicitly.
                self.mode = Some("plan".into());
                self.prompt(user_input("Implement the plan.", &[]), false, out);
            }
            Pending::Plan => {}
        }
    }

    fn incoming(&mut self, v: &Value) -> Out {
        let mut out = Out::default();
        let Some(method) = v["method"].as_str() else {
            self.response(v, &mut out);
            return out;
        };
        let p = &v["params"];
        if let Some(rpc_id) = v.get("id") {
            self.server_request(method, rpc_id.clone(), p, &mut out);
            return out;
        }
        match p["threadId"].as_str() {
            // Requests are Trek's by request id, whichever thread raised them: a sub-agent's
            // approval that Codex settles must go too.
            _ if method == "serverRequest/resolved" => self.notification(method, p, &mut out),
            Some(t) if t != self.thread_id && method == "thread/tokenUsage/updated" => {
                self.count_tokens(t, p, &mut out)
            }
            Some(t) if t != self.thread_id => self.sub_agent(t, method, p, &mut out),
            _ => {
                // A step ending badly in a turn cut short for the user's message was stopped
                // for it: it didn't fail.
                // (Not a command an earlier turn left running, which ends as it ends.)
                let cut = method == "item/completed"
                    && matches!(&self.turn, Turn::Running(id) if self.cut_short.as_ref() == Some(id)
                        && p["turnId"].as_str().is_none_or(|t| t == id));
                self.notification(method, p, &mut out);
                for ev in out.events.iter_mut().filter(|_| cut) {
                    if let AgentEvent::ToolFinished {
                        ok: false, output, ..
                    } = ev
                    {
                        *output = crate::STOPPED_TO_READ.into();
                    }
                }
            }
        }
        out
    }

    fn response(&mut self, v: &Value, out: &mut Out) {
        let Some(call) = v["id"].as_i64().and_then(|id| self.calls.remove(&id)) else {
            return;
        };
        let error = v
            .get("error")
            .map(|e| readable_error(e["message"].as_str().unwrap_or("Codex error")));
        match (call, error) {
            (Call::Start, None) => {
                if let Some(id) = v["result"]["turn"]["id"].as_str()
                    && self.turn == Turn::Starting
                {
                    self.running(id.to_string(), out);
                }
            }
            // The turn never started: it ends here, failed (an `Error` alone doesn't end a turn).
            (Call::Start, Some(e)) => {
                self.turn = Turn::Idle;
                self.may_wake = false;
                self.interrupt = false;
                // Messages sent while the turn was starting were waiting for it: say which didn't go.
                let unsent: Vec<String> = (self.handed.take().into_iter())
                    .chain(self.held.drain(..))
                    .chain(self.after_stop.drain(..))
                    .map(|i| input_text(&i))
                    .collect();
                let mut error = Said::from(e);
                if !unsent.is_empty() {
                    let unsent = said!("error-codex-not-sent", messages = unsent.join(", "));
                    error = error.and("\n", unsent);
                }
                out.events
                    .push(AgentEvent::TurnComplete { error: Some(error) });
            }
            (
                Call::Steer {
                    input,
                    turn,
                    retried,
                },
                Some(e),
            ) => {
                tracing::debug!("codex refused a steer: {e}");
                self.steer_failed(input, turn, retried, out);
            }
            (Call::Account, None) => out
                .events
                .extend(account_billing(&v["result"]).map(AgentEvent::Billing)),
            // Stopped: it's over now, whether or not Codex says the command completed after.
            (Call::Terminate(id), None) if v["result"]["terminated"] == true => {
                self.command_ended(&id, out)
            }
            (
                Call::Terminals {
                    mut missing,
                    mut cursors,
                    retry,
                },
                None,
            ) => {
                // Only resolve items this request was for. A newer answer or completion wins.
                missing
                    .retain(|id| self.background.contains(id) && !self.processes.contains_key(id));
                let mut found = false;
                for t in v["result"]["data"].as_array().into_iter().flatten() {
                    if let (Some(id), Some(process)) = (
                        t["itemId"].as_str(),
                        t["processId"].as_str().filter(|s| !s.is_empty()),
                    ) && missing.remove(id)
                    {
                        self.processes.insert(id.into(), process.into());
                        found = true;
                    }
                }
                if found {
                    out.events.push(self.background_event());
                }
                if !missing.is_empty() {
                    if let Some(cursor) = v["result"]["nextCursor"].as_str()
                        && !cursor.is_empty()
                        && cursors.insert(cursor.to_owned())
                    {
                        out.send.push(self.request(
                            "thread/backgroundTerminals/list",
                            json!({"threadId": self.thread_id, "cursor": cursor}),
                            Call::Terminals {
                                missing,
                                cursors,
                                retry,
                            },
                        ));
                    } else if retry {
                        self.retry_terminals.get_or_insert_with(|| {
                            tokio::time::Instant::now() + std::time::Duration::from_millis(500)
                        });
                    }
                }
            }
            (Call::Terminate(_), None) => out.events.push(AgentEvent::Notice(said!(
                "notice-codex-command-no-terminal"
            ))),
            (Call::Terminate(_), Some(e)) => out.events.push(AgentEvent::Notice(said!(
                "notice-codex-command-not-stopped",
                why = e
            ))),
            (Call::SubAgent { stop: true }, Some(e)) => out.events.push(AgentEvent::Notice(said!(
                "notice-codex-sub-agent-not-stopped",
                why = e
            ))),
            (Call::SubAgent { stop: false }, Some(e)) => out.events.push(AgentEvent::Notice(
                said!("notice-codex-sub-agent-not-told", why = e),
            )),
            (_, Some(e)) => tracing::debug!("codex request failed: {e}"),
            _ => {}
        }
    }

    fn rules(&self) -> Vec<PermissionRule> {
        match &self.rules {
            Some(rules) => rules.clone(),
            None => crate::rules_for(self.bot.as_ref()).to_vec(),
        }
    }

    /// The rules' answer to an approval Codex asked for, if that settles it: said to Codex and
    /// noted. `false`: it's still open (`Ruling::Ask` or `Ruling::Level`, in `ruling`).
    fn rules_settle(
        &self,
        rpc_id: &Value,
        calls: &[RuleCall],
        ruling: &mut Ruling,
        out: &mut Out,
    ) -> bool {
        // Planning changes nothing yet, so no rule can wave a change through.
        let may_allow = !self.read_only && !self.plan;
        *ruling = crate::rules::ruling(&self.rules(), calls, &self.cwd, may_allow);
        match ruling {
            Ruling::Refuse { note, .. } => {
                out.send
                    .push(json!({ "id": rpc_id, "result": { "decision": "decline" } }));
                out.events.push(AgentEvent::Notice(note.clone()));
                true
            }
            Ruling::Allow => {
                out.send
                    .push(json!({ "id": rpc_id, "result": { "decision": "accept" } }));
                true
            }
            Ruling::Ask | Ruling::Level => false,
        }
    }

    fn server_request(&mut self, method: &str, rpc_id: Value, p: &Value, out: &mut Out) {
        let request_id = request_key(&rpc_id);
        let mut prompt = None;
        let mut call = None;
        let (title, detail) = match method {
            "item/commandExecution/requestApproval" => {
                let host = p["networkApprovalContext"]["host"].as_str();
                let asked = match host {
                    Some(host) => RuleCall::fetch("network", host),
                    None => RuleCall::command("shell", command_text(p)),
                };
                if let Some(item) = p["itemId"].as_str() {
                    self.asked.insert(item.to_string());
                }
                let mut ruling = Ruling::Level;
                if self.rules_settle(&rpc_id, std::slice::from_ref(&asked), &mut ruling, out) {
                    return;
                }
                // Asked only because the rules have Codex ask about everything, at the level
                // that would have run it anyway.
                if ruling == Ruling::Level && self.watching {
                    out.send
                        .push(json!({ "id": rpc_id, "result": { "decision": "accept" } }));
                    return;
                }
                self.pending
                    .insert(request_id.clone(), Pending::Approval(rpc_id));
                call = Some(asked);
                match host {
                    Some(host) => ("Network access".to_string(), host.to_string()),
                    None => ("Run command".to_string(), command_text(p)),
                }
            }
            "item/fileChange/requestApproval" => {
                if let Some(item) = p["itemId"].as_str() {
                    self.asked.insert(item.to_string());
                }
                // Codex only asks for writes its sandbox blocks: outside the project's writable
                // roots, or with more room (`grantRoot`). Above Supervised, edits inside the
                // project go ahead, as with Claude's acceptEdits; the rest are the user's call
                // below Full access.
                let paths = p["itemId"]
                    .as_str()
                    .and_then(|i| self.edits.get(i))
                    .cloned()
                    .unwrap_or_default();
                // Not in a `.git` folder: Codex's sandbox keeps those read-only for a reason (hooks
                // and config that git runs outside it).
                let in_project = p["grantRoot"].is_null()
                    && !paths.is_empty()
                    && paths.iter().all(|f| {
                        crate::acp::within(Path::new(f), &self.cwd)
                            && !crate::direct::in_git_dir(Path::new(f), &self.cwd)
                    });
                let mut targets: Vec<RuleCall> = paths
                    .iter()
                    .map(|f| RuleCall::edit("apply_patch", f.as_str()))
                    .collect();
                if targets.is_empty() {
                    targets.push(RuleCall::edit(
                        "apply_patch",
                        p["grantRoot"].as_str().unwrap_or_default(),
                    ));
                }
                let mut ruling = Ruling::Level;
                if self.rules_settle(&rpc_id, &targets, &mut ruling, out) {
                    return;
                }
                call = targets.into_iter().next();
                let auto = ruling == Ruling::Level
                    && match self.hand_holding {
                        HandHolding::FullAccess => true,
                        HandHolding::Supervised => false,
                        HandHolding::AutoAcceptEdits | HandHolding::Auto => {
                            in_project && !self.plan
                        }
                    };
                if auto {
                    out.send
                        .push(json!({ "id": rpc_id, "result": { "decision": "accept" } }));
                    return;
                }
                self.pending
                    .insert(request_id.clone(), Pending::Approval(rpc_id));
                let detail = Some(paths.join(", "))
                    .filter(|d| !d.is_empty())
                    .or(p["grantRoot"].as_str().map(String::from))
                    .or(p["reason"].as_str().map(String::from))
                    .unwrap_or_default();
                ("Edit".to_string(), detail)
            }
            "item/permissions/requestApproval" => {
                self.pending.insert(
                    request_id.clone(),
                    Pending::Permissions {
                        rpc_id,
                        requested: p["permissions"].clone(),
                    },
                );
                ("Grant permissions".to_string(), permissions_summary(p))
            }
            "item/tool/requestUserInput" => {
                let qs: Vec<&Value> = p["questions"].as_array().into_iter().flatten().collect();
                let ids = qs
                    .iter()
                    .map(|q| {
                        (
                            q["question"].as_str().unwrap_or_default().to_string(),
                            q["id"].as_str().unwrap_or_default().to_string(),
                        )
                    })
                    .collect();
                let questions: Vec<Question> = qs
                    .iter()
                    .map(|q| Question {
                        question: q["question"].as_str().unwrap_or_default().to_string(),
                        header: q["header"].as_str().unwrap_or_default().to_string(),
                        options: q["options"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|o| {
                                (
                                    o["label"].as_str().unwrap_or_default().to_string(),
                                    o["description"].as_str().unwrap_or_default().to_string(),
                                )
                            })
                            .collect(),
                        multi: false,
                        secret: q["isSecret"] == true,
                    })
                    .collect();
                let detail = questions
                    .first()
                    .map(|q| q.question.clone())
                    .unwrap_or_default();
                self.pending
                    .insert(request_id.clone(), Pending::Questions { rpc_id, ids });
                prompt = Some(Prompt::Questions(questions));
                ("Question".to_string(), detail)
            }
            // Codex checking a call to an MCP server's tool: the rules and the thread's level
            // decide, as they do for a command.
            "mcpServer/elicitation/request" if is_mcp_call_check(p) => {
                let server = p["serverName"].as_str().unwrap_or_default();
                let tool = p["_meta"]["tool_name"].as_str().unwrap_or_default();
                let asked = RuleCall::tool(&format!("mcp__{server}__{tool}"));
                let may_allow = !self.read_only && !self.plan;
                let ruling = crate::rules::ruling(
                    &self.rules(),
                    std::slice::from_ref(&asked),
                    &self.cwd,
                    may_allow,
                );
                let answer = match &ruling {
                    Ruling::Refuse { note, .. } => {
                        out.events.push(AgentEvent::Notice(note.clone()));
                        Some(Decision::Deny)
                    }
                    Ruling::Allow => Some(Decision::Allow),
                    Ruling::Ask => None,
                    // Trek's own servers that ask the user themselves need no second question,
                    // and watching a video changes nothing, so it's fine while planning too.
                    Ruling::Level if crate::asks_for_itself(server) => Some(Decision::Allow),
                    Ruling::Level if self.hand_holding == HandHolding::FullAccess => (may_allow
                        || server == trek_core::media::VIDEO_SERVER)
                        .then_some(Decision::Allow),
                    Ruling::Level => None,
                };
                if let Some(decision) = answer {
                    out.send
                        .push(json!({ "id": rpc_id, "result": mcp_call_answer(decision) }));
                    return;
                }
                self.pending.insert(
                    request_id.clone(),
                    Pending::McpCall {
                        rpc_id,
                        each_time: ruling == Ruling::Ask,
                    },
                );
                call = Some(asked);
                ("Use tool".to_string(), mcp_call_detail(server, tool, p))
            }
            // MCP servers asking for input mid-call: Trek has no form for it, so decline.
            "mcpServer/elicitation/request" => {
                let action = json!({ "action": "decline" });
                out.send.push(json!({ "id": rpc_id, "result": action }));
                return;
            }
            "currentTime/read" => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                out.send
                    .push(json!({ "id": rpc_id, "result": { "currentTimeAt": now } }));
                return;
            }
            _ => {
                out.send.push(json!({ "id": rpc_id, "error": { "code": -32601, "message": format!("Trek doesn't handle {method}") } }));
                return;
            }
        };
        out.events.push(AgentEvent::PermissionRequest {
            request_id,
            title,
            detail,
            prompt,
            call,
        });
    }

    fn notification(&mut self, method: &str, p: &Value, out: &mut Out) {
        let ev = match method {
            "thread/closed" | "thread/archived" => {
                self.may_wake = false;
                self.wake_request = None;
                None
            }
            "turn/started" => {
                if let Some(id) = p["turn"]["id"].as_str() {
                    self.running(id.to_string(), out);
                }
                None
            }
            "turn/completed" => {
                self.turn_completed(&p["turn"], out);
                None
            }
            "item/agentMessage/delta" => Some(AgentEvent::TextDelta(
                p["delta"].as_str().unwrap_or_default().into(),
            )),
            "item/commandExecution/outputDelta" => {
                if let Some((_, output)) = p["itemId"]
                    .as_str()
                    .and_then(|id| self.commands.get_mut(id))
                {
                    crate::keep_tail(output, p["delta"].as_str().unwrap_or_default());
                }
                None
            }
            "item/plan/delta" => {
                self.plan_delta(
                    p["itemId"].as_str().unwrap_or_default(),
                    p["delta"].as_str().unwrap_or_default(),
                    out,
                );
                None
            }
            // Codex settled a request itself (auto-resolved, reviewed, or its turn moved on). Ones
            // Trek answered are already gone.
            "serverRequest/resolved" => {
                let request_id = request_key(&p["requestId"]);
                self.pending
                    .remove(&request_id)
                    .map(|_| AgentEvent::PermissionResolved { request_id })
            }
            "item/reasoning/summaryTextDelta" | "item/reasoning/textDelta" => Some(
                AgentEvent::ReasoningDelta(p["delta"].as_str().unwrap_or_default().into()),
            ),
            "item/reasoning/summaryPartAdded" if p["summaryIndex"].as_i64().unwrap_or(0) > 0 => {
                Some(AgentEvent::ReasoningDelta("\n\n".into()))
            }
            "item/started" => {
                self.item_started(&p["item"], out);
                None
            }
            "item/completed" => {
                self.item_completed(&p["item"], out);
                None
            }
            "turn/plan/updated" => {
                self.plan_updated(p, out);
                None
            }
            "thread/tokenUsage/updated" => {
                let main = self.thread_id.clone();
                self.count_tokens(&main, p, out);
                // Reported as each step ends, its tool calls included.
                self.across_steps = self.commands.keys().cloned().collect();
                self.untold.append(&mut self.ended);
                context_event(p)
            }
            "turn/diff/updated" => {
                let (additions, deletions) = diff_stat(p["diff"].as_str().unwrap_or_default());
                Some(AgentEvent::DiffStat {
                    additions,
                    deletions,
                })
            }
            "thread/settings/updated" => {
                if let Some(m) = p["threadSettings"]["collaborationMode"]["mode"].as_str() {
                    self.mode = Some(m.into());
                }
                None
            }
            // Sparse updates, one limit at a time: what's missing stays as last reported.
            "account/rateLimits/updated" => {
                let snapshot = &p["rateLimits"];
                let id = snapshot["limitId"]
                    .as_str()
                    .unwrap_or(MAIN_LIMIT)
                    .to_string();
                let merged = self.rate_limits.entry(id.clone()).or_insert(Value::Null);
                merge(merged, snapshot);
                out.events
                    .extend(windows_used(merged, &id, self.model.as_deref()));
                None
            }
            "error" if p["willRetry"] != true => {
                self.limited |= is_limit_error(&p["error"]);
                let msg = readable_error(p["error"]["message"].as_str().unwrap_or("Codex error"));
                // A turn's fatal error also ends the turn, and `turn/completed` reports it.
                if self.busy() {
                    self.turn_error = Some(msg);
                    None
                } else {
                    Some(AgentEvent::Error(msg.into()))
                }
            }
            _ => None,
        };
        out.events.extend(ev);
    }

    /// A `thread/tokenUsage/updated` for `thread` (this one or a sub-agent's): what it used is how
    /// far its running total moved since the last report (a resumed thread's total carries on
    /// from its history; the first report's `last` is its own request). Counted toward the
    /// running turn, or reported at once when none runs (a background sub-agent).
    fn count_tokens(&mut self, thread: &str, p: &Value, out: &mut Out) {
        let usage = &p["tokenUsage"];
        let total = trek_core::import::codex::tokens(&usage["total"]);
        let used = match self.token_totals.get(thread) {
            Some(before) => total.since(before),
            None => trek_core::import::codex::tokens(&usage["last"]),
        };
        self.token_totals.insert(thread.to_string(), total);
        // A sub-agent spawned on another model counts toward that one.
        let model = self
            .agents
            .get(thread)
            .and_then(|a| a.model.clone())
            .or_else(|| self.model.clone());
        if used.is_empty() {
            return;
        }
        // Each report is one request: its prompt's size sets its tier, and Fast costs more.
        let cost = model.as_deref().and_then(|m| {
            trek_core::pricing::request(
                m,
                &trek_core::AgentId::Codex,
                &used,
                0,
                self.fast.is_some(),
            )
        });
        if self.busy() {
            match self.turn_tokens.iter_mut().find(|(m, _, _)| *m == model) {
                Some((_, t, c)) => {
                    t.add(&used);
                    *c = c.zip(cost).map(|(a, b)| UsageCost::priced(a.usd + b.usd));
                }
                None => self.turn_tokens.push((model, used, cost)),
            }
            if self.bot.as_ref().is_some_and(crate::BotSession::is_bot) {
                let (mut usd, mut unpriced) = (0., 0);
                for (_, tokens, cost) in &self.turn_tokens {
                    match cost {
                        Some(c) => usd += c.usd,
                        None => unpriced += tokens.total(),
                    }
                }
                out.events.push(AgentEvent::Spending { usd, unpriced });
            }
        } else {
            out.events.push(AgentEvent::Usage {
                model,
                tokens: used,
                cost,
            });
        }
    }

    fn find_terminals(&mut self, retry: bool, out: &mut Out) {
        let missing: HashSet<_> = self
            .background
            .iter()
            .filter(|id| !id.is_empty() && !self.processes.contains_key(*id))
            .cloned()
            .collect();
        if !missing.is_empty() {
            out.send.push(self.request(
                "thread/backgroundTerminals/list",
                json!({"threadId": self.thread_id}),
                Call::Terminals {
                    missing,
                    cursors: HashSet::new(),
                    retry,
                },
            ));
        }
    }

    fn turn_completed(&mut self, turn: &Value, out: &mut Out) {
        self.turn = Turn::Idle;
        self.interrupt = false;
        // Codex resolves whatever it was still asking when the turn ends.
        self.pending.clear();
        self.edits.clear();
        let error = match turn["status"].as_str() {
            Some("failed") => Some(
                turn["error"]["message"]
                    .as_str()
                    .map(readable_error)
                    .or(self.turn_error.take())
                    .map_or_else(|| said!("error-turn-failed"), Said::from),
            ),
            Some("interrupted") => Some(interrupted()),
            _ => None,
        };
        self.turn_error = None;
        let steers = std::mem::take(&mut self.steers);
        // Cut short for messages the user wanted read now: the next turn starts with them, and to
        // the user it's the same one going on.
        // One that ended by itself just as it was cut short hands them on all the same: those
        // sent since were never given to Codex, and it turns the others down with the turn over.
        let cut = self.cut_short.is_some()
            && self.cut_short.as_deref() == turn["id"].as_str()
            && !steers.is_empty();
        let goes_on = cut && matches!(error.as_deref(), None | Some(INTERRUPTED));
        // It failed, rather: they aren't sent into the failure, and the user is told.
        if cut && !goes_on {
            out.events.push(AgentEvent::Notice(unread(&steers)));
        }
        let limited = std::mem::take(&mut self.limited) || is_limit_error(&turn["error"]);
        if let Some(message) = error
            .as_ref()
            .filter(|e| limited || (*e != INTERRUPTED && crate::limits::looks_like_limit(e)))
        {
            let (resets_at, scope) = limit_reset(&self.rate_limits, self.model.as_deref());
            let now = trek_core::store::now_ms();
            let scope = scope.unwrap_or_else(|| crate::limits::scope_of(message));
            let resets_at = resets_at.or_else(|| crate::limits::reset_from_text(message, now));
            out.events.push(AgentEvent::LimitReached {
                message: message.to_string(),
                resets_at,
                scope,
            });
        }
        let failed = error.is_some();
        self.may_wake &= turn["status"] == "completed"
            && !limited
            && !self.stopped.as_ref().is_some_and(|id| turn["id"] == *id);
        // A completion can follow the last token update, just before turn/completed.
        self.untold.append(&mut self.ended);
        // Whatever became of it, the turn is in the thread's history: one to cut back to.
        if let Some(id) = turn["id"].as_str().filter(|id| !id.is_empty()) {
            out.events.push(AgentEvent::Mark(id.to_string()));
        }
        for (model, tokens, cost) in std::mem::take(&mut self.turn_tokens) {
            out.events.push(AgentEvent::Usage {
                model,
                tokens,
                cost,
            });
        }
        // Commands still running when their turn ends carry on in the background.
        let left: Vec<String> = self
            .commands
            .keys()
            .filter(|id| !self.background.contains(id))
            .cloned()
            .collect();
        if !left.is_empty() {
            self.background.extend(left);
            out.events.push(self.background_event());
            // One Codex asked about first had no terminal yet when it said that it started.
            self.find_terminals(true, out);
        }
        if !goes_on {
            out.events.push(AgentEvent::TurnComplete { error });
        }
        // Messages that missed this turn start the next one, and answer its plan.
        let mut late = std::mem::take(&mut self.after_turn);
        // They're read as Codex takes each: the first as its turn begins (`running`), the rest
        // steered into it.
        if goes_on {
            self.handed = steers.first().cloned();
            late.splice(0..0, steers);
        }
        // Stopped, only what was sent since does.
        if self.stopped.is_some() && self.stopped.as_deref() == turn["id"].as_str() {
            if !late.is_empty() {
                out.events.push(AgentEvent::Notice(unread(&late)));
            }
            late.clear();
        }
        late.append(&mut self.after_stop);
        let mut late = late.into_iter();
        if let Some(first) = late.next() {
            let m = self.turn_start(first);
            out.send.push(m);
            self.held.extend(late);
            return;
        }
        // After the turn, like Codex's own "Implement this plan?" prompt.
        if let Some(plan) = self
            .proposed
            .take()
            .filter(|p| self.plan && !failed && !p.trim().is_empty())
        {
            let request_id = format!("{PLAN_REQUEST}{}", turn["id"].as_str().unwrap_or_default());
            self.pending.insert(request_id.clone(), Pending::Plan);
            out.events.push(AgentEvent::PermissionRequest {
                request_id,
                title: "Plan".into(),
                detail: String::new(),
                prompt: Some(Prompt::Plan(plan)),
                call: None,
            });
        }
        self.wake(out);
    }

    fn item_started(&mut self, item: &Value, out: &mut Out) {
        let id = item["id"].as_str().unwrap_or_default().to_string();
        // A step has begun, and the model was told of every command over by then. What it's given
        // comes as it begins; anything else after a while, when others may have ended.
        self.untold.clear();
        if matches!(
            item["type"].as_str(),
            Some("userMessage" | "functionCallOutput")
        ) {
            self.ended.clear();
        }
        if item["type"] == "userMessage" {
            for read in take_read(&mut self.steers, &message_text(item)) {
                out.events.push(AgentEvent::Read(whole_text(&read)));
            }
            return;
        }
        let (title, detail) = match item["type"].as_str() {
            Some("commandExecution") => {
                self.commands
                    .insert(id.clone(), (command_text(item), String::new()));
                if let Some(process) = item["processId"].as_str().filter(|p| !p.is_empty()) {
                    self.processes.insert(id.clone(), process.to_string());
                }
                ("Run command".to_string(), command_text(item))
            }
            Some("fileChange") => {
                let paths = change_paths(item);
                let detail = paths.join(", ");
                self.edits.insert(id.clone(), paths);
                ("Edit".to_string(), detail)
            }
            Some("mcpToolCall" | "dynamicToolCall") => {
                let args = &item["arguments"];
                let detail = if args.as_object().is_some_and(|o| !o.is_empty()) {
                    clip(&args.to_string(), 200)
                } else {
                    String::new()
                };
                (mcp_title(item), detail)
            }
            Some("webSearch") => (
                "Search the web".to_string(),
                item["query"].as_str().unwrap_or_default().to_string(),
            ),
            Some("imageView") => (
                "Read".to_string(),
                item["path"].as_str().unwrap_or_default().to_string(),
            ),
            Some("collabAgentToolCall") if item["tool"] == "spawnAgent" => (
                "Subagent".to_string(),
                clip(item["prompt"].as_str().unwrap_or_default(), 200),
            ),
            Some("subAgentActivity") => return self.sub_agent_activity(item, out),
            Some("plan") => {
                self.drafting = Some((id, String::new(), false));
                return;
            }
            _ => return,
        };
        out.events
            .push(AgentEvent::ToolStarted { id, title, detail });
    }

    /// The proposed plan shows as a "Plan" row, like Claude's: its title as the detail, the
    /// whole plan as the output, and the plan card to approve it once the turn ends.
    fn plan_delta(&mut self, item: &str, delta: &str, out: &mut Out) {
        if self.drafting.as_ref().is_none_or(|(id, ..)| id != item) {
            self.drafting = Some((item.to_string(), String::new(), false));
        }
        let Some((id, text, shown)) = self.drafting.as_mut() else {
            return;
        };
        text.push_str(delta);
        if !*shown && text.trim_start().contains('\n') {
            *shown = true;
            out.events.push(AgentEvent::ToolStarted {
                id: id.clone(),
                title: "Plan".into(),
                detail: plan_title(text),
            });
        }
    }

    /// Codex ran something inside its sandbox without asking, and a rule names it. The rule never
    /// had a chance, so the user hears that: and for a deny, the turn stops, for nothing more to
    /// build on it.
    fn after_the_fact(&mut self, item: &Value, calls: &[RuleCall], out: &mut Out) {
        let id = item["id"].as_str().unwrap_or_default();
        if self.asked.remove(id) || self.watching {
            return;
        }
        let rules = self.rules();
        let named = calls.iter().find_map(|call| {
            let v = permission_rules::decide(&rules, call, Some(&self.cwd))?;
            (v.action != permission_rules::RuleAction::Allow).then_some((v, call))
        });
        let Some((verdict, call)) = named else {
            return;
        };
        let rule = &rules[verdict.rule];
        let rule = if rule.is_built_in() {
            rule.said()
        } else {
            said!("notice-rule-yours", rule = rule.said())
        };
        let shown: String = call
            .target
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(120)
            .collect();
        let deny = verdict.action == permission_rules::RuleAction::Deny;
        self.may_wake &= !deny;
        out.events.push(AgentEvent::Notice(if deny {
            said!("notice-codex-ran-stopped", command = shown, rule = rule)
        } else {
            said!("notice-codex-ran", command = shown, rule = rule)
        }));
        if deny && let Turn::Running(turn) = self.turn.clone() {
            let m = self.request(
                "turn/interrupt",
                json!({ "threadId": self.thread_id, "turnId": turn }),
                Call::Other,
            );
            out.send.push(m);
        }
    }

    fn item_completed(&mut self, item: &Value, out: &mut Out) {
        let id = item["id"].as_str().unwrap_or_default().to_string();
        let status = item["status"].as_str().unwrap_or_default();
        let declined = || {
            if status == "declined" {
                "Declined".to_string()
            } else {
                String::new()
            }
        };
        let ev = match item["type"].as_str() {
            Some("agentMessage") => {
                AgentEvent::TextDone(item["text"].as_str().unwrap_or_default().into())
            }
            Some("plan") => {
                // The completed item is authoritative; the deltas may not add up to it.
                let text = item["text"].as_str().unwrap_or_default().to_string();
                let shown = self
                    .drafting
                    .take()
                    .is_some_and(|(row, _, shown)| row == id && shown);
                if !shown {
                    out.events.push(AgentEvent::ToolStarted {
                        id: id.clone(),
                        title: "Plan".into(),
                        detail: plan_title(&text),
                    });
                }
                self.proposed = Some(text.clone());
                AgentEvent::ToolFinished {
                    id,
                    output: text,
                    ok: true,
                }
            }
            Some("commandExecution") => {
                // Not one the user stopped.
                let stopping = |c: &Call| matches!(c, Call::Terminate(stopped) if *stopped == id);
                let tell = self.may_wake
                    && status != "declined"
                    && (self.background.contains(&id) || self.across_steps.contains(&id))
                    && self.commands.contains_key(&id)
                    && !self.calls.values().any(stopping);
                self.command_gone(&id, out);
                let output = item["aggregatedOutput"]
                    .as_str()
                    .map(|o| clip(o, 8000))
                    .unwrap_or_else(declined);
                let ok = status == "completed" && item["exitCode"].as_i64().unwrap_or(0) == 0;
                out.events.push(AgentEvent::ToolFinished { id, output, ok });
                if status != "declined" {
                    let call = RuleCall::command("shell", command_text(item));
                    self.after_the_fact(item, std::slice::from_ref(&call), out);
                }
                // Said once after the first command it hit, not at every one.
                if sandbox_not_set_up(item, self.windows)
                    && !std::mem::replace(&mut self.sandbox_told, true)
                {
                    out.events
                        .push(AgentEvent::Notice(said!("notice-codex-sandbox-setup")));
                }
                if tell && self.busy() {
                    self.ended.push(command_end(item));
                } else if tell {
                    self.untold.push(command_end(item));
                    self.wake(out);
                }
                return;
            }
            Some("fileChange") => {
                if status == "completed" {
                    let paths: Vec<RuleCall> = item["changes"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|c| c["path"].as_str())
                        .map(|path| RuleCall::edit("apply_patch", path))
                        .collect();
                    self.after_the_fact(item, &paths, out);
                }
                let (added, removed) = change_lines(item);
                if status == "completed" && added + removed > 0 {
                    out.events.push(AgentEvent::ToolLines {
                        id: id.clone(),
                        added,
                        removed,
                    });
                }
                AgentEvent::ToolFinished {
                    id,
                    output: declined(),
                    ok: status == "completed",
                }
            }
            Some("mcpToolCall" | "dynamicToolCall") => AgentEvent::ToolFinished {
                id,
                output: tool_output(item),
                ok: status != "failed" && item["success"] != false,
            },
            Some("webSearch" | "imageView") => AgentEvent::ToolFinished {
                id,
                output: String::new(),
                ok: true,
            },
            Some("collabAgentToolCall") => return self.collab_completed(item, out),
            Some("subAgentActivity") => return self.sub_agent_activity(item, out),
            _ => return,
        };
        out.events.push(ev);
    }

    /// `update_plan` (the agent's to-do list) as a tool row, like Claude's TodoWrite.
    fn plan_updated(&mut self, p: &Value, out: &mut Out) {
        let steps: Vec<(String, Step)> = p["plan"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| {
                let step = match s["status"].as_str() {
                    Some("completed") => Step::Done,
                    Some("inProgress") => Step::Active,
                    _ => Step::Pending,
                };
                (s["step"].as_str().unwrap_or_default().to_string(), step)
            })
            .collect();
        if steps.is_empty() {
            out.events.push(plan_event(&steps));
            return;
        }
        self.plan_updates += 1;
        let id = format!(
            "plan-{}-{}",
            p["turnId"].as_str().unwrap_or_default(),
            self.plan_updates
        );
        let (detail, mut output) = plan_row(&steps);
        if let Some(why) = p["explanation"].as_str().filter(|e| !e.trim().is_empty()) {
            output = format!("{}\n\n{output}", why.trim());
        }
        out.events.push(AgentEvent::ToolStarted {
            id: id.clone(),
            title: "Update plan".into(),
            detail,
        });
        out.events.push(AgentEvent::ToolFinished {
            id,
            output,
            ok: true,
        });
        out.events.push(plan_event(&steps));
    }

    /// Multi-agent v2: a sub-agent started, was given more work, finished or was interrupted.
    fn sub_agent_activity(&mut self, item: &Value, out: &mut Out) {
        let Some(thread) = item["agentThreadId"].as_str() else {
            return;
        };
        match item["kind"].as_str() {
            // A finished agent that's given more work runs again, on a row of its own.
            Some("started" | "interacted") if self.agents.get(thread).is_none_or(|a| a.done) => {
                let name = agent_name(item["agentPath"].as_str().unwrap_or_default());
                let runs = self.agents.get(thread).map_or(0, |a| a.runs) + 1;
                // Its earlier run's row, to point here.
                let before = self.agents.get(thread).map(|a| a.row.clone());
                let row = if runs == 1 {
                    thread.to_string()
                } else {
                    format!("{thread}-{runs}")
                };
                let model = item["model"]
                    .as_str()
                    .filter(|m| !m.is_empty())
                    .map(String::from)
                    .or_else(|| self.agents.get(thread).and_then(|a| a.model.clone()));
                self.agents.insert(
                    thread.into(),
                    SubAgent {
                        row: row.clone(),
                        runs,
                        tool_uses: 0,
                        last: String::new(),
                        done: false,
                        model,
                        turn: None,
                        prompted: false,
                    },
                );
                out.events.push(AgentEvent::ToolStarted {
                    id: row.clone(),
                    title: "Subagent".into(),
                    detail: name.clone(),
                });
                out.events.push(AgentEvent::Task {
                    id: row.clone(),
                    description: Some(name),
                    activity: None,
                    tool_uses: None,
                    done: None,
                });
                if before.is_some() {
                    out.events.push(AgentEvent::TaskResumed {
                        id: row,
                        of: before,
                    });
                }
            }
            Some("completed") => self.finish_agent(thread, true, out),
            Some("interrupted") => self.finish_agent(thread, false, out),
            _ => {}
        }
    }

    /// Multi-agent v1: `spawnAgent` names the new threads; any collab call reports agent states.
    fn collab_completed(&mut self, item: &Value, out: &mut Out) {
        let id = item["id"].as_str().unwrap_or_default().to_string();
        let spawn = item["tool"] == "spawnAgent";
        if spawn {
            let description = Some(clip(item["prompt"].as_str().unwrap_or("Subagent"), 200));
            for t in item["receiverThreadIds"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|t| t.as_str())
            {
                if !self.agents.contains_key(t) {
                    let model = item["model"]
                        .as_str()
                        .filter(|m| !m.is_empty())
                        .map(String::from);
                    self.agents.insert(
                        t.into(),
                        SubAgent {
                            row: id.clone(),
                            runs: 1,
                            tool_uses: 0,
                            last: String::new(),
                            done: false,
                            model,
                            turn: None,
                            prompted: false,
                        },
                    );
                    out.events.push(AgentEvent::Task {
                        id: id.clone(),
                        description: description.clone(),
                        activity: None,
                        tool_uses: None,
                        done: None,
                    });
                }
            }
        }
        for (t, state) in item["agentsStates"].as_object().into_iter().flatten() {
            if let Some(m) = state["message"].as_str()
                && let Some(a) = self.agents.get_mut(t)
            {
                a.last = m.to_string();
            }
            match state["status"].as_str() {
                Some("completed" | "shutdown") => self.finish_agent(t, true, out),
                Some("errored" | "interrupted" | "notFound") => self.finish_agent(t, false, out),
                _ => {}
            }
        }
        if spawn {
            out.events.push(AgentEvent::ToolFinished {
                id,
                output: String::new(),
                ok: item["status"] != "failed",
            });
        }
    }

    /// Events from a sub-agent's own thread: progress on its row.
    fn sub_agent(&mut self, thread: &str, method: &str, p: &Value, out: &mut Out) {
        let Some(a) = self.agents.get_mut(thread) else {
            return;
        };
        let log = |row: &str, entry| AgentEvent::TaskLog {
            task: row.to_string(),
            entry,
        };
        match method {
            "turn/started" => a.turn = p["turn"]["id"].as_str().map(String::from),
            // What it was told: its thread's first message (later ones are the messages it was
            // sent, which the parent's transcript has already).
            "item/started" if p["item"]["type"] == "userMessage" => {
                if !std::mem::replace(&mut a.prompted, true) {
                    let text = message_text(&p["item"]);
                    if !text.trim().is_empty() {
                        out.events.push(log(&a.row, TaskEntry::Prompt(text)));
                    }
                }
            }
            "item/completed" if p["item"]["type"] != "agentMessage" => {
                if let Some((output, ok)) = sub_item_result(&p["item"]) {
                    out.events.push(log(
                        &a.row,
                        TaskEntry::Result {
                            id: p["item"]["id"].as_str().unwrap_or_default().to_string(),
                            output,
                            ok,
                        },
                    ));
                }
            }
            "item/started" => {
                if let Some((title, detail)) = tool_row(&p["item"]) {
                    out.events.push(log(
                        &a.row,
                        TaskEntry::Call {
                            id: p["item"]["id"].as_str().unwrap_or_default().to_string(),
                            title,
                            detail,
                        },
                    ));
                }
                if let Some(activity) = activity(&p["item"]) {
                    a.tool_uses += 1;
                    out.events.push(AgentEvent::Task {
                        id: a.row.clone(),
                        description: None,
                        activity: Some(activity),
                        tool_uses: Some(a.tool_uses),
                        done: None,
                    });
                }
                if let Some((title, detail)) = tool_row(&p["item"]) {
                    out.events.push(AgentEvent::TaskStep {
                        task: a.row.clone(),
                        title,
                        detail,
                    });
                }
            }
            "item/completed" if p["item"]["type"] == "agentMessage" => {
                a.last = p["item"]["text"].as_str().unwrap_or_default().to_string();
                if !a.last.trim().is_empty() {
                    out.events
                        .push(log(&a.row, TaskEntry::Text(a.last.trim().to_string())));
                }
            }
            "turn/completed" => {
                a.turn = None;
                let ok = p["turn"]["status"] == "completed";
                self.finish_agent(thread, ok, out);
            }
            _ => {}
        }
    }

    /// The thread and running turn of the sub-agent on row `row`, while it works.
    fn sub_agent_turn(&self, row: &str) -> Option<(String, String)> {
        self.agents
            .iter()
            .find(|(_, a)| a.row == row && !a.done)
            .and_then(|(thread, a)| Some((thread.clone(), a.turn.clone()?)))
    }

    fn finish_agent(&mut self, thread: &str, ok: bool, out: &mut Out) {
        let Some(a) = self.agents.get_mut(thread).filter(|a| !a.done) else {
            return;
        };
        a.done = true;
        out.events.push(AgentEvent::Task {
            id: a.row.clone(),
            description: None,
            activity: None,
            tool_uses: None,
            done: Some(ok),
        });
        out.events.push(AgentEvent::ToolFinished {
            id: a.row.clone(),
            output: clip(&a.last, 8000),
            ok,
        });
    }
}

pub async fn run(
    config: SessionConfig,
    commands: async_channel::Receiver<Command>,
    events: async_channel::Sender<AgentEvent>,
) -> Result<()> {
    let mut backlog = Vec::new();
    let (child, mut rpc, mut lines, stderr) =
        start_app_server(&config.cwd, UNUSED_NOTIFICATIONS, &mut backlog).await?;
    // Which login the session uses (ChatGPT plan or API key); answered alongside thread/start.
    let account_req = rpc.request("account/read", json!({})).await?;

    let (sandbox, _, _) = config.hand_holding.codex_policy();
    let (approval, reviewer) = policy_under(config.hand_holding, &config.rules());
    let mut params = json!({
        "cwd": config.cwd.display().to_string(), "sandbox": sandbox, "approvalPolicy": approval, "approvalsReviewer": reviewer,
    });
    if let Some(m) = &config.model {
        params["model"] = json!(m);
    }
    if !config.mcp_servers.is_empty() || config.only_given_servers() {
        // Config overrides merge with the user's own `mcp_servers` (verified against 0.160).
        let (servers, left_out) = codex_mcp_servers(&config.mcp_servers);
        for notice in left_out {
            let _ = events.send(AgentEvent::Notice(notice)).await;
        }
        params["config"] = match config.only_given_servers() {
            true => bot_config(servers, &own_server_names(&config.cwd).await),
            false => json!({ "mcp_servers": servers }),
        };
    }
    if let Some(mode) = config.bot.as_ref().and_then(search_mode) {
        params["config"]["web_search"] = json!(mode);
    }
    if config.ignore_project_config {
        no_hooks(&mut params["config"]);
    }
    // A Codex that won't start with the profile starts without it, as it's then told and as
    // `reads_anywhere` tells the user.
    let mut reads = Reads::new(&config, &crate::claude::message_id());
    let opened = loop {
        let mut p = params.clone();
        if let Some(reads) = &reads {
            reads.choose(&mut p);
        }
        match open(&config, p, &mut rpc, &mut lines, &mut backlog).await {
            Ok(opened) if reads.as_ref().is_some_and(|r| !r.taken(&opened.0)) => {
                tracing::warn!("codex: this version doesn't take a permission profile");
                reads = None;
                break opened;
            }
            Ok(opened) => break opened,
            Err(e) if reads.is_some() && e.downcast_ref::<ResponseTimeout>().is_none() => {
                tracing::warn!("codex didn't start with its permission profile: {e:#}");
                reads = None;
            }
            Err(e) => {
                stop(child, rpc).await;
                return Err(e);
            }
        }
    };
    let (opened, lost, cut_off) = opened;
    let thread_id = opened["thread"]["id"]
        .as_str()
        .context("no thread id")?
        .to_string();
    let mut s = Session::new(thread_id.clone(), &config, &opened, rpc.next_id);
    s.reads = reads.map(|r| r.id);
    s.calls.insert(account_req, Call::Account);
    events
        .send(AgentEvent::Started {
            native_id: thread_id,
            model: s.model.clone(),
        })
        .await?;
    if s.hand_holding == HandHolding::Supervised
        && let Some(told) = s.reads_anywhere()
    {
        events.send(told).await?;
    }
    if (lost || cut_off) && config.recap.is_some() {
        s.recap = config.recap.clone();
        events
            .send(AgentEvent::Notice(said!("notice-codex-not-cut-back")))
            .await?;
    } else if lost {
        events.send(crate::lost_session("Codex")).await?;
    } else if let Some(at) = config.resume_at.clone().filter(|_| config.resume.is_some()) {
        // Taken back (or forked) to just after that turn: it's the latest point now.
        events.send(AgentEvent::Mark(at)).await?;
    }

    let mut out = Out::default();
    for v in std::mem::take(&mut backlog) {
        let o = s.incoming(&v);
        out.events.extend(o.events);
        out.send.extend(o.send);
    }
    loop {
        for msg in std::mem::take(&mut out.send) {
            rpc.send(&msg).await?;
        }
        for ev in std::mem::take(&mut out.events) {
            if events.send(ev).await.is_err() {
                stop(child, rpc).await;
                return Ok(());
            }
        }
        let retry = s.retry_terminals;
        tokio::select! {
            _ = async { if let Some(at) = retry { tokio::time::sleep_until(at).await } }, if retry.is_some() => {
                s.retry_terminals = None;
                s.find_terminals(false, &mut out);
            }
            cmd = commands.recv() => {
                match cmd {
                    Ok(Command::Shutdown) | Err(_) => break,
                    Ok(cmd) => out = s.command(cmd),
                }
            }
            line = lines.next_line() => {
                let Some(line) = line? else {
                    if s.busy() {
                        return Err(stderr.exited("Codex"));
                    }
                    break;
                };
                let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                out = s.incoming(&v);
            }
        }
    }
    stop(child, rpc).await;
    Ok(())
}

/// Open the session's thread with `params`: the one it goes on from, else a new one. With it,
/// whether the one it was to go on from is gone, and whether it couldn't be cut back or forked
/// where asked.
async fn open(
    config: &SessionConfig,
    params: Value,
    rpc: &mut Rpc,
    lines: &mut RpcLines,
    backlog: &mut Vec<Value>,
) -> Result<(Value, bool, bool)> {
    let mut lost = false;
    // The thread couldn't be cut back or forked where asked: a new one, with the recap.
    let mut cut_off = false;
    let resumed = match opening(config, &params) {
        Some((method, p)) => {
            let id = rpc.request(method, p).await?;
            match startup_response(lines, id, backlog, method).await {
                Ok(r) if method == "thread/resume" && config.resume_at.is_some() => {
                    let (thread, at) = (
                        r["thread"]["id"].as_str().unwrap_or_default().to_string(),
                        config.resume_at.clone().unwrap_or_default(),
                    );
                    match cut_back(rpc, lines, backlog, &thread, &at).await {
                        Ok(()) => Some(r),
                        Err(e) if e.downcast_ref::<ResponseTimeout>().is_some() => return Err(e),
                        Err(e) => {
                            tracing::warn!(
                                "codex couldn't cut thread {thread} back to turn {at}, starting a new one: {e:#}"
                            );
                            cut_off = true;
                            None
                        }
                    }
                }
                Ok(r) => Some(r),
                Err(e) if e.downcast_ref::<ResponseTimeout>().is_some() => return Err(e),
                // Codex no longer has the thread (its rollout was deleted): carry on in a new one.
                Err(e) if e.to_string().contains("no rollout found") => {
                    tracing::warn!("codex resume failed, starting a new thread: {e:#}");
                    lost = true;
                    None
                }
                Err(e) if method == "thread/fork" || config.resume_at.is_some() => {
                    tracing::warn!("codex fork failed, starting a new thread: {e:#}");
                    cut_off = true;
                    None
                }
                Err(e) => return Err(e),
            }
        }
        None => None,
    };
    let opened = match resumed {
        Some(r) => r,
        None => {
            let id = rpc.request("thread/start", params).await?;
            startup_response(lines, id, backlog, "thread/start").await?
        }
    };
    Ok((opened, lost, cut_off))
}

/// The request that opens an existing thread: a fork (through `resume_at` when given), or a
/// resume. `None` for a new thread. `params`: the session's settings, as `thread/start` takes them.
fn opening(config: &SessionConfig, params: &Value) -> Option<(&'static str, Value)> {
    let thread = config.resume.as_ref()?;
    let mut p = params.clone();
    p["threadId"] = json!(thread);
    p["excludeTurns"] = json!(true);
    if !config.fork {
        return Some(("thread/resume", p));
    }
    if let Some(at) = &config.resume_at {
        p["lastTurnId"] = json!(at);
    }
    Some(("thread/fork", p))
}

/// Scanning a thread's turns newest first (one `thread/turns/list` page at a time) for turn `at`:
/// `Some(next)` once it's found, with the turn that followed it (`None`: it's the latest).
/// `newer` carries the last turn seen from page to page.
fn turn_after(page: &Value, at: &str, newer: &mut Option<String>) -> Option<Option<String>> {
    for turn in page["data"].as_array().into_iter().flatten() {
        let id = turn["id"].as_str().unwrap_or_default();
        if id == at {
            return Some(newer.clone());
        }
        *newer = Some(id.to_string());
    }
    None
}

/// Take `thread` back to just after turn `at`: the turns after it leave its history (files are
/// Trek's business, not Codex's).
async fn cut_back(
    rpc: &mut Rpc,
    lines: &mut RpcLines,
    backlog: &mut Vec<Value>,
    thread: &str,
    at: &str,
) -> Result<()> {
    let mut cursor: Option<String> = None;
    let mut newer = None;
    let next = loop {
        let mut p = json!({ "threadId": thread, "limit": 50, "sortDirection": "desc", "itemsView": "notLoaded" });
        if let Some(c) = &cursor {
            p["cursor"] = json!(c);
        }
        let id = rpc.request("thread/turns/list", p).await?;
        let page = startup_response(lines, id, backlog, "thread/turns/list").await?;
        if let Some(next) = turn_after(&page, at, &mut newer) {
            break next;
        }
        cursor = page["nextCursor"].as_str().map(String::from);
        if cursor.is_none() {
            bail!("turn {at} isn't in thread {thread}");
        }
    };
    // `at` is the latest turn: nothing to drop.
    let Some(next) = next else { return Ok(()) };
    let id = rpc
        .request(
            "thread/revert",
            json!({ "threadId": thread, "beforeTurnId": next }),
        )
        .await?;
    startup_response(lines, id, backlog, "thread/revert")
        .await
        .map(|_| ())
}

/// How the login is billed, from an `account/read` result. Older Codex builds without the
/// method answer with an error, which leaves billing unknown.
pub(crate) fn account_billing(r: &Value) -> Option<Billing> {
    let a = &r["account"];
    match a["type"].as_str()? {
        "chatgpt" => Some(Billing::Plan(
            a["planType"].as_str().map(crate::status::codex_plan_name),
        )),
        "apiKey" | "amazonBedrock" => Some(Billing::Metered),
        _ => None,
    }
}

/// Live model list from the user's Codex setup (includes custom providers), with efforts.
pub async fn list_models() -> Result<Vec<ModelInfo>> {
    let mut backlog = Vec::new();
    let (mut child, mut rpc, mut lines, _) =
        start_app_server(&trek_core::paths::home(), &[], &mut backlog).await?;
    let out = fetch_models(&mut rpc, &mut lines, &mut backlog).await;
    // A probe that opened no thread: Codex has nothing to save.
    child.kill_now().await;
    out
}

/// `model/list` (all pages) on an initialized app-server.
pub(crate) async fn fetch_models(
    rpc: &mut Rpc,
    lines: &mut RpcLines,
    backlog: &mut Vec<Value>,
) -> Result<Vec<ModelInfo>> {
    let mut out = Vec::new();
    let mut default: Option<String> = None;
    let mut cursor: Option<String> = None;
    for _ in 0..8 {
        let mut params = json!({});
        if let Some(c) = &cursor {
            params["cursor"] = json!(c);
        }
        let id = rpc.request("model/list", params).await?;
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(15),
            await_response(lines, id, backlog),
        )
        .await??;
        add_page(&result, &mut out, &mut default);
        cursor = result["nextCursor"].as_str().map(String::from);
        if cursor.is_none() {
            break;
        }
    }
    // Once every page is in: a line's newest may be on another one.
    trek_core::catalog::mark_older_codex(&mut out, default.as_deref());
    Ok(out)
}

/// The models on one page of `model/list`, added to `out`, and the one Codex starts on.
fn add_page(result: &Value, out: &mut Vec<ModelInfo>, default: &mut Option<String>) {
    for m in result["data"].as_array().into_iter().flatten() {
        // Codex in Trek means OpenAI's models; `provider/model` ids come from custom routing.
        if m["hidden"] == true
            || m["id"]
                .as_str()
                .or(m["model"].as_str())
                .is_some_and(|id| id.contains('/'))
        {
            continue;
        }
        let efforts: Vec<Effort> = m["supportedReasoningEfforts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| {
                e["reasoningEffort"].as_str().and_then(|s| {
                    if s == "none" {
                        Some(Effort::Off)
                    } else {
                        Effort::parse(s)
                    }
                })
            })
            .collect();
        let fast = m["serviceTiers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t["id"].as_str())
            .find(|t| *t != "default")
            .map(String::from);
        let id = m["id"]
            .as_str()
            .or(m["model"].as_str())
            .unwrap_or_default()
            .to_string();
        if m["isDefault"] == true {
            *default = Some(id.clone());
        }
        let name = m["displayName"]
            .as_str()
            .map(trek_core::catalog::codex_model_name)
            .unwrap_or_else(|| id.clone());
        out.push(ModelInfo {
            about: m["description"]
                .as_str()
                .and_then(|d| trek_core::catalog::maker_words(d, &name)),
            name,
            id,
            efforts,
            tier: out.len().min(255) as u8,
            fast,
            context: None,
            caps: None,
            older: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use trek_core::AgentId;

    /// Recorded app-server output (codex-cli 0.160, gpt-5.6-luna), one message per line.
    fn fixture(text: &str) -> Vec<Value> {
        text.lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn session(thread: &str, plan: bool) -> Session {
        let config = SessionConfig {
            agent: AgentId::Codex,
            cwd: "/tmp/trek-agents-e2e".into(),
            model: Some("gpt-5.6-luna".into()),
            effort: Effort::Low,
            hand_holding: HandHolding::Supervised,
            plan,
            read_only: false,
            resume: None,
            resume_at: None,
            fork: false,
            recap: None,
            fast: None,
            mcp_servers: vec![],
            instructions: None,
            read_dirs: vec![],
            claude_extra_tools: false,
            compact_claude_at: None,
            script: false,
            transcript: None,
            bot: None,
            ignore_project_config: false,
        };
        Session::new(
            thread.into(),
            &config,
            &json!({ "model": "gpt-5.6-luna" }),
            2,
        )
    }

    fn feed(s: &mut Session, lines: &[Value]) -> Out {
        let mut out = Out::default();
        for v in lines {
            let o = s.incoming(v);
            out.events.extend(o.events);
            out.send.extend(o.send);
        }
        out
    }

    fn prompt(text: &str) -> Command {
        Command::Prompt {
            text: text.into(),
            images: vec![],
        }
    }

    fn turn_completes(events: &[AgentEvent]) -> usize {
        events
            .iter()
            .filter(|e| matches!(e, AgentEvent::TurnComplete { .. }))
            .count()
    }

    /// `codex_mcp_servers` where nothing is handed over differently: not Windows.
    fn as_written(servers: &[crate::McpServer]) -> Value {
        let (out, left_out) = codex_mcp_servers_with(
            servers,
            crate::mcp_servers_json_with(servers, BatchHandOff::ResolvedPath, false, |_| {
                Some("C:\\n\\npx.cmd".into())
            }),
        );
        assert!(left_out.is_empty());
        out
    }

    /// Recorded from codex-cli 0.180.0, over two pages.
    #[test]
    fn codexs_list_says_what_each_model_is_for() {
        let (mut models, mut default) = (vec![], None);
        for page in [
            json!({"data":[
                {"id":"gpt-6.3-astra","displayName":"GPT-6.3-Astra","description":"Our most capable and intuitive model.","isDefault":true},
                {"id":"gpt-6.1-sol","displayName":"GPT-6.1-Sol","description":"Previous generation model for coding and everyday work."},
                {"id":"gpt-hidden","displayName":"Hidden","hidden":true}
            ]}),
            json!({"data":[{"id":"gpt-6.2-sol","displayName":"GPT-6.2-Sol"}]}),
        ] {
            add_page(&page, &mut models, &mut default);
        }
        assert_eq!(default.as_deref(), Some("gpt-6.3-astra"));
        let said: Vec<_> = (models.iter())
            .map(|m| (m.name.as_str(), m.about.as_deref()))
            .collect();
        assert_eq!(
            said,
            [
                (
                    "GPT-6.3 Astra",
                    Some("Our most capable and intuitive model")
                ),
                (
                    "GPT-6.1 Sol",
                    Some("Previous generation model for coding and everyday work")
                ),
                ("GPT-6.2 Sol", None),
            ]
        );
    }

    #[test]
    fn a_held_bots_search_reaches_no_site() {
        let bot = |offline, asks_all, outside| crate::BotSession {
            offline,
            asks_all,
            outside,
            ..Default::default()
        };
        assert_eq!(search_mode(&bot(false, false, false)), None);
        assert_eq!(search_mode(&bot(false, true, false)), Some("cached"));
        assert_eq!(search_mode(&bot(false, false, true)), Some("cached"));
        assert_eq!(search_mode(&bot(true, true, false)), Some("disabled"));
    }

    #[test]
    fn slow_mcp_tools_get_a_longer_timeout() {
        let server = |name: &str, timeout| crate::McpServer {
            tool_timeout_secs: timeout,
            ..crate::McpServer::stdio(name, "trek-mcp", vec![], vec![])
        };
        let out = as_written(&[server("trek-orchestrate", Some(1900)), server("fs", None)]);
        assert_eq!(out["trek-orchestrate"]["tool_timeout_sec"], 1900);
        assert!(
            out["fs"].get("tool_timeout_sec").is_none(),
            "others keep Codex's default"
        );
    }

    #[test]
    fn a_boards_session_runs_no_hooks_of_the_persons() {
        // Beside what a thread's config has anyway, or where it has none.
        let mut config = json!({ "mcp_servers": { "trek": {} }, "features": { "apps": false } });
        no_hooks(&mut config);
        assert_eq!(config["features"], json!({ "apps": false, "hooks": false }));
        assert!(config["mcp_servers"]["trek"].is_object());
        let mut none = json!({ "cwd": "/p" });
        no_hooks(&mut none["config"]);
        assert_eq!(
            none["config"],
            json!({ "features": { "hooks": false }, "notify": [] })
        );
    }

    #[test]
    fn a_bots_session_turns_off_codexs_own_servers_apps_and_plugins() {
        let listed =
            r#"[{"name":"node_repl","enabled":true},{"name":"trek-orchestrate","enabled":true}]"#;
        let own = server_names(listed);
        assert_eq!(own, ["node_repl", "trek-orchestrate"]);
        let trek = json!({ "trek-orchestrate": { "command": "trek-mcp" } });
        let config = bot_config(trek, &own);
        assert_eq!(
            config["mcp_servers"]["node_repl"],
            json!({ "enabled": false })
        );
        assert_eq!(
            config["mcp_servers"]["trek-orchestrate"]["command"],
            "trek-mcp"
        );
        assert_eq!(
            config["features"],
            json!({ "apps": false, "plugins": false })
        );
        assert!(server_names("not json").is_empty());
    }

    #[test]
    fn remote_mcp_servers_use_codexs_url_keys() {
        let out = as_written(&[
            crate::McpServer::http("figma-desktop", "http://127.0.0.1:3845/mcp", vec![]),
            crate::McpServer::http(
                "linear",
                "https://mcp.linear.app/mcp",
                vec![("Authorization".into(), "Bearer t".into())],
            ),
            // A command's environment (its tokens) goes in `env`, as Codex's config has it.
            crate::McpServer::stdio(
                "fs",
                "npx",
                vec!["srv".into()],
                vec![("GITHUB_TOKEN".into(), "ghp_1".into())],
            ),
        ]);
        assert_eq!(
            out,
            json!({
                "figma-desktop": {"url":"http://127.0.0.1:3845/mcp"},
                "linear": {"url":"https://mcp.linear.app/mcp","http_headers":{"Authorization":"Bearer t"}},
                "fs": {"command":"npx","args":["srv"],"env":{"GITHUB_TOKEN":"ghp_1"}},
            })
        );
    }

    #[test]
    fn permission_access_names_are_unicode_safe() {
        let request = |access: &str| json!({"permissions":{"fileSystem":{"entries":[{"path":{"path":"/tmp/x"},"access":access}]}}});
        assert_eq!(permissions_summary(&request("")), ": /tmp/x");
        assert_eq!(permissions_summary(&request("écrire")), "Écrire: /tmp/x");
    }

    #[tokio::test]
    async fn startup_responses_have_a_timeout() {
        let (_write, read) = tokio::io::duplex(64);
        let mut lines = crate::ProtocolLines::new(BufReader::new(read));
        let e = response_with_timeout(
            &mut lines,
            1,
            &mut vec![],
            "thread/start",
            std::time::Duration::from_millis(10),
        )
        .await
        .unwrap_err();
        assert!(
            e.to_string().contains("didn't answer thread/start"),
            "{e:#}"
        );
        assert!(
            e.downcast_ref::<ResponseTimeout>().is_some(),
            "timeouts must not fall back to a new thread"
        );
    }

    #[test]
    fn background_commands_are_listed_before_the_turn_closes() {
        let mut s = session("t", false);
        s.turn = Turn::Running("u".into());
        s.commands
            .insert("c".into(), ("sleep 300".into(), String::new()));
        let out = s.incoming(&json!({"method":"turn/completed","params":{"threadId":"t","turn":{"id":"u","status":"completed"}}}));
        let background = out
            .events
            .iter()
            .position(|e| matches!(e, AgentEvent::Background(_)))
            .unwrap();
        let complete = out
            .events
            .iter()
            .position(|e| matches!(e, AgentEvent::TurnComplete { .. }))
            .unwrap();
        assert!(background < complete, "{:?}", out.events);
    }

    #[test]
    fn trek_s_own_tools_are_named_with_their_server() {
        assert_eq!(
            mcp_title(&json!({ "server": "trek-orchestrate", "tool": "delegate_task" })),
            "mcp__trek-orchestrate__delegate_task"
        );
        assert_eq!(
            mcp_title(&json!({ "server": "trek-browser", "tool": "browser_click" })),
            "mcp__trek-browser__browser_click"
        );
        assert_eq!(
            mcp_title(&json!({ "server": "t3-code", "tool": "delegate_task" })),
            "delegate_task",
            "another server's tool keeps its name"
        );
        assert!(!trek_core::orchestrate::is_delegate_call(&mcp_title(
            &json!({ "server": "t3-code", "tool": "delegate_task" })
        )));
    }

    #[test]
    fn rewinds_and_forks_open_the_thread_where_asked() {
        let params = json!({ "cwd": "/tmp/x", "sandbox": "read-only", "approvalPolicy": "on-request", "approvalsReviewer": "user", "model": "gpt-5.6-luna" });
        let mut config = session_config(None);
        assert_eq!(opening(&config, &params), None, "a new thread starts");
        config.resume = Some("t1".into());
        let (method, p) = opening(&config, &params).unwrap();
        assert_eq!(method, "thread/resume");
        assert_eq!(
            (
                p["threadId"].as_str(),
                p["model"].as_str(),
                p["excludeTurns"].as_bool()
            ),
            (Some("t1"), Some("gpt-5.6-luna"), Some(true))
        );
        // Cut back in place: resumed, then reverted (`cut_back`).
        config.resume_at = Some("turn-1".into());
        assert_eq!(opening(&config, &params).unwrap().0, "thread/resume");
        // A fork through a turn keeps the session's settings.
        config.fork = true;
        let (method, p) = opening(&config, &params).unwrap();
        assert_eq!(method, "thread/fork");
        assert_eq!(
            (
                p["threadId"].as_str(),
                p["lastTurnId"].as_str(),
                p["sandbox"].as_str(),
                p["cwd"].as_str()
            ),
            (
                Some("t1"),
                Some("turn-1"),
                Some("read-only"),
                Some("/tmp/x")
            )
        );
        config.resume_at = None;
        assert!(
            opening(&config, &params)
                .unwrap()
                .1
                .get("lastTurnId")
                .is_none(),
            "a whole fork"
        );
    }

    #[test]
    fn the_turn_after_a_point_is_found_page_by_page() {
        // Recorded `thread/turns/list` (newest first, two a page) over three turns, and the
        // thread after `thread/revert` dropped the last two.
        let pages = fixture(include_str!("../fixtures/codex-turns-pages.jsonl"));
        let (first, second, third) = (
            "01a100af-e7ff-7e13-9471-146425462502",
            "01a100b0-190f-7d31-9329-a1b44ce180d0",
            "01a100b0-28bc-7fb2-8882-ec579ddc4ccd",
        );
        // The first turn is on the second page; the turn after it is on the first.
        let mut newer = None;
        assert_eq!(turn_after(&pages[0]["result"], first, &mut newer), None);
        assert!(pages[0]["result"]["nextCursor"].is_string());
        assert_eq!(
            turn_after(&pages[1]["result"], first, &mut newer),
            Some(Some(second.to_string()))
        );
        // The latest turn has nothing after it.
        assert_eq!(
            turn_after(&pages[0]["result"], third, &mut None),
            Some(None)
        );
        assert_eq!(
            turn_after(&pages[0]["result"], second, &mut None),
            Some(Some(third.to_string()))
        );
        // Reverting before the second turn left only the first.
        let left: Vec<&str> = pages[2]["result"]["data"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["id"].as_str())
            .collect();
        assert_eq!(left, [first]);
    }

    #[test]
    fn a_thread_that_couldnt_be_cut_back_gets_the_recap_with_its_first_message() {
        let mut s = session("t", false);
        s.recap = Some("User: remember APPLE\n\nAssistant: OK".into());
        let first = s.command(prompt("which word?"));
        let text = first.send[0]["params"]["input"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["text"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(
            text.contains("<recap>\nUser: remember APPLE") && text.ends_with("which word?"),
            "{text}"
        );
        s.incoming(&json!({"method":"turn/completed","params":{"threadId":"t","turn":{"id":"turn-1","status":"completed","items":[]}}}));
        let next = s.command(prompt("and now?"));
        assert_eq!(
            next.send[0]["params"]["input"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()["text"],
            "and now?",
            "only the first message carries it"
        );
    }

    fn session_config(resume: Option<&str>) -> SessionConfig {
        SessionConfig {
            agent: AgentId::Codex,
            cwd: "/tmp/x".into(),
            model: Some("gpt-5.6-luna".into()),
            effort: Effort::Low,
            hand_holding: HandHolding::Supervised,
            plan: false,
            read_only: false,
            resume: resume.map(String::from),
            resume_at: None,
            fork: false,
            recap: None,
            fast: None,
            mcp_servers: vec![],
            instructions: None,
            read_dirs: vec![],
            claude_extra_tools: false,
            compact_claude_at: None,
            script: false,
            transcript: None,
            bot: None,
            ignore_project_config: false,
        }
    }

    #[test]
    fn token_usage_becomes_context() {
        let p = json!({"threadId":"t","turnId":"u","tokenUsage":{
            "total":{"inputTokens":90000,"cachedInputTokens":5000,"outputTokens":900,"reasoningOutputTokens":400,"totalTokens":90900},
            "last":{"inputTokens":84099,"cachedInputTokens":3328,"outputTokens":105,"reasoningOutputTokens":100,"totalTokens":84204},
            "modelContextWindow":258400}});
        assert_eq!(
            context_event(&p),
            Some(AgentEvent::Context {
                used: 84104,
                window: 258400
            })
        );
        let no_window =
            json!({"tokenUsage":{"last":{"totalTokens":1},"total":{},"modelContextWindow":null}});
        assert_eq!(context_event(&no_window), None);
    }

    #[test]
    fn billing_from_account_read() {
        let plus = json!({"account":{"type":"chatgpt","email":"me@example.com","planType":"plus"},"requiresOpenaiAuth":true});
        assert_eq!(
            account_billing(&plus),
            Some(Billing::Plan(Some("ChatGPT Plus".into())))
        );
        assert_eq!(
            account_billing(&json!({"account":{"type":"chatgpt","email":null}})),
            Some(Billing::Plan(None))
        );
        assert_eq!(
            account_billing(&json!({"account":{"type":"apiKey"}})),
            Some(Billing::Metered)
        );
        assert_eq!(
            account_billing(&json!({"account":null,"requiresOpenaiAuth":true})),
            None
        );
        assert_eq!(account_billing(&Value::Null), None);

        // The answer reaches the session by its request id, whenever it arrives; a server request
        // that reuses the number isn't mistaken for it.
        let mut s = session("t", false);
        s.calls.insert(1, Call::Account);
        let reused = feed(
            &mut s,
            &[
                json!({"id":1,"method":"item/commandExecution/requestApproval","params":{"threadId":"t","itemId":"c","command":"ls"}}),
            ],
        );
        assert!(
            !reused
                .events
                .iter()
                .any(|e| matches!(e, AgentEvent::Billing(_)))
        );
        let out = feed(&mut s, &[json!({"id":1,"result":plus})]);
        assert_eq!(
            out.events,
            vec![AgentEvent::Billing(Billing::Plan(Some(
                "ChatGPT Plus".into()
            )))]
        );
        // Older builds without the method: an error, and billing stays unknown.
        s.calls.insert(2, Call::Account);
        assert!(
            feed(
                &mut s,
                &[json!({"id":2,"error":{"code":-32601,"message":"unknown method"}})]
            )
            .events
            .is_empty()
        );
    }

    #[test]
    fn user_input_lists_local_images_then_text() {
        assert_eq!(
            user_input("hi", &[PathBuf::from("/tmp/a.png")]),
            json!([{"type":"localImage","path":"/tmp/a.png"},{"type":"text","text":"hi"}])
        );
    }

    #[test]
    fn shell_wrappers_are_unwrapped() {
        assert_eq!(unwrap_shell("/bin/zsh -lc 'touch a.txt'"), "touch a.txt");
        assert_eq!(unwrap_shell("/bin/zsh -lc ls"), "ls");
        // Quoted piece by piece, as Codex does a script with both a `'` and a `$`.
        assert_eq!(
            unwrap_shell(r#"/bin/zsh -lc 'echo $A '"it's"' $B; git push'"#),
            "echo $A it's $B; git push"
        );
        assert_eq!(
            unwrap_shell(r#"/bin/zsh -lc 'git push $A '"it's""#),
            "git push $A it's"
        );
        assert_eq!(unwrap_shell("bash -c \"echo \\\"hi\\\"\""), "echo \"hi\"");
        assert_eq!(unwrap_shell("/bin/zsh -lc 'echo '\\''x'\\'''"), "echo 'x'");
        assert_eq!(unwrap_shell("ls -c foo"), "ls -c foo");
    }

    #[test]
    fn windows_shell_wrappers_are_unwrapped() {
        // Codex's own flags: `-NoProfile -Command`, the script as one argument.
        assert_eq!(
            unwrap_shell("powershell.exe -NoProfile -Command 'Get-ChildItem'"),
            "Get-ChildItem"
        );
        assert_eq!(
            unwrap_shell("powershell.exe -Command Get-ChildItem -Force"),
            "Get-ChildItem -Force"
        );
        assert_eq!(
            unwrap_shell("pwsh -NoLogo -NoProfile -Command \"Get-Content a.txt\""),
            "Get-Content a.txt"
        );
        assert_eq!(unwrap_shell("PowerShell -c 'ls'"), "ls");
        assert_eq!(
            unwrap_shell("powershell -ExecutionPolicy Bypass -NoProfile -Command 'ls'"),
            "ls"
        );
        // A full path, quoted when it has spaces.
        assert_eq!(
            unwrap_shell(
                r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe -NoProfile -Command 'dir'"
            ),
            "dir"
        );
        assert_eq!(
            unwrap_shell(r"'C:\Program Files\PowerShell\7\pwsh.exe' -NoProfile -Command 'dir'"),
            "dir"
        );
        assert_eq!(
            unwrap_shell(r#""C:\Program Files\PowerShell\7\pwsh.exe" -Command dir"#),
            "dir"
        );
        // Quotes inside: `''` in single quotes (and the POSIX spelling), `\"` and `""` in double quotes.
        assert_eq!(
            unwrap_shell("powershell.exe -Command 'Write-Output ''hi'''"),
            "Write-Output 'hi'"
        );
        assert_eq!(
            unwrap_shell("powershell.exe -Command 'Write-Output '\"'\"'hi'\"'\"''"),
            "Write-Output 'hi'"
        );
        assert_eq!(
            unwrap_shell(r#"powershell.exe -Command "Write-Output \"hi\"""#),
            "Write-Output \"hi\""
        );
        assert_eq!(
            unwrap_shell(r#"powershell.exe -Command "Write-Output ""hi""""#),
            "Write-Output \"hi\""
        );
        // The UTF-8 line Codex puts ahead of the script isn't the model's.
        assert_eq!(
            unwrap_shell(
                "powershell.exe -NoProfile -Command '[Console]::OutputEncoding=[System.Text.Encoding]::UTF8;\nGet-Date'"
            ),
            "Get-Date"
        );
        assert_eq!(
            unwrap_shell(
                "powershell.exe -Command '[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; Get-Date'"
            ),
            "Get-Date"
        );
        // cmd.exe.
        assert_eq!(unwrap_shell("cmd.exe /c dir /b"), "dir /b");
        assert_eq!(unwrap_shell("cmd /d /s /c \"echo hi\""), "echo hi");
        assert_eq!(
            unwrap_shell(r"C:\Windows\System32\cmd.exe /C type a.txt"),
            "type a.txt"
        );
        // Not wrappers: another program, or PowerShell running a file.
        assert_eq!(
            unwrap_shell("powershell.exe -File a.ps1"),
            "powershell.exe -File a.ps1"
        );
        assert_eq!(unwrap_shell("cargo test -c foo"), "cargo test -c foo");
        assert_eq!(unwrap_shell("powershell.exe"), "powershell.exe");
        assert_eq!(unwrap_shell("cmd.exe /c"), "cmd.exe /c");
    }

    #[test]
    fn turn_start_carries_policy_model_and_effort() {
        let mut s = session("t", false);
        s.command(Command::SetModel {
            model: "gpt-6-luna".into(),
            effort: Effort::High,
        });
        s.command(Command::SetHandHolding(HandHolding::AutoAcceptEdits));
        let out = s.command(prompt("hi"));
        let p = &out.send[0]["params"];
        assert_eq!(out.send[0]["method"], "turn/start");
        assert_eq!(
            (p["model"].as_str(), p["effort"].as_str()),
            (Some("gpt-6-luna"), Some("high"))
        );
        assert_eq!(p["sandboxPolicy"], json!({"type":"workspaceWrite"}));
        assert_eq!(p["approvalPolicy"], "on-request");
        // Not in Plan mode, never was: no collaboration mode is sent.
        assert!(p.get("collaborationMode").is_none());
    }

    #[test]
    fn a_supervised_turn_reads_by_the_projects_profile() {
        let mut s = session("t", false);
        s.hand_holding = HandHolding::Supervised;
        s.reads = Some("trek-1".into());
        let start = s.turn_start(json!([]));
        assert_eq!(start["params"]["permissions"], "trek-1");
        assert!(start["params"].get("sandboxPolicy").is_none(), "never both");
        // Above it, the level's own sandbox.
        s.hand_holding = HandHolding::AutoAcceptEdits;
        let start = s.turn_start(json!([]));
        assert_eq!(
            start["params"]["sandboxPolicy"],
            json!({"type":"workspaceWrite"})
        );
        assert!(start["params"].get("permissions").is_none());
        // Codex didn't take the profile: the level's sandbox at Supervised too.
        s.hand_holding = HandHolding::Supervised;
        s.reads = None;
        let start = s.turn_start(json!([]));
        assert!(start["params"].get("sandboxPolicy").is_some());
        assert!(start["params"].get("permissions").is_none());
    }

    #[test]
    fn plan_turn_asks_a_question_streams_the_plan_and_offers_to_implement_it() {
        let lines = fixture(include_str!("../fixtures/codex-plan-question.jsonl"));
        let mut s = session("01a0fe4b-3a5d-7cd2-bda4-95b0523e3695", true);
        let start = s.command(prompt("Plan adding a file hello.txt")).send;
        assert_eq!(start[0]["params"]["collaborationMode"]["mode"], "plan");
        assert_eq!(
            start[0]["params"]["collaborationMode"]["settings"]["model"],
            "gpt-5.6-luna"
        );

        // The question becomes a Questions prompt; the answer goes back keyed by question id.
        let out = feed(&mut s, &lines[..2]);
        let AgentEvent::PermissionRequest {
            request_id,
            prompt: Some(Prompt::Questions(qs)),
            ..
        } = &out.events[0]
        else {
            panic!("{:?}", out.events)
        };
        assert_eq!(request_id, "codex-0");
        assert_eq!(
            (
                qs[0].question.as_str(),
                qs[0].header.as_str(),
                qs[0].options.len()
            ),
            ("What should hello.txt contain?", "File content", 3)
        );
        assert_eq!(qs[0].options[0].0, "Hello, world! (Recommended)");
        let answer = s.command(Command::Answer {
            request_id: "codex-0".into(),
            answers: vec![(qs[0].question.clone(), qs[0].options[0].0.clone())],
        });
        assert_eq!(
            answer.send,
            vec![
                json!({"id":0,"result":{"answers":{"content":{"answers":["Hello, world! (Recommended)"]}}}})
            ]
        );

        // The plan shows as a "Plan" row once its title is in (not as the reply too), then waits
        // for approval once the turn is over.
        let out = feed(&mut s, &lines[2..]);
        let row = "01a0fe4b-3b8c-7841-b156-902ccc923692-plan";
        assert!(
            !out.events
                .iter()
                .any(|e| matches!(e, AgentEvent::TextDelta(_) | AgentEvent::TextDone(_)))
        );
        assert_eq!(
            out.events[0],
            AgentEvent::ToolStarted {
                id: row.into(),
                title: "Plan".into(),
                detail: "Add `hello.txt`".into()
            }
        );
        let n = out.events.len();
        assert_eq!(n, 5);
        assert!(
            matches!(&out.events[n - 4], AgentEvent::ToolFinished { id, output, ok: true } if id == row && output.starts_with("# Add `hello.txt`\n\n## Summary"))
        );
        assert!(
            matches!(&out.events[n - 3], AgentEvent::Mark(_)),
            "the finished turn is a point to cut back to"
        );
        assert_eq!(out.events[n - 2], AgentEvent::TurnComplete { error: None });
        let AgentEvent::PermissionRequest {
            request_id,
            prompt: Some(Prompt::Plan(plan)),
            ..
        } = &out.events[n - 1]
        else {
            panic!()
        };
        assert!(plan.contains("Hello, world!"));

        // Approving leaves Plan mode explicitly and starts the work.
        let go = s
            .command(Command::Respond {
                request_id: request_id.clone(),
                decision: Decision::Allow,
            })
            .send;
        assert_eq!(go[0]["method"], "turn/start");
        assert_eq!(go[0]["params"]["collaborationMode"]["mode"], "default");
        assert_eq!(go[0]["params"]["input"][0]["text"], "Implement the plan.");
    }

    #[test]
    fn keep_planning_stays_in_plan_mode() {
        let lines = fixture(include_str!("../fixtures/codex-plan-question.jsonl"));
        let mut s = session("01a0fe4b-3a5d-7cd2-bda4-95b0523e3695", true);
        s.command(prompt("Plan it"));
        let out = feed(&mut s, &lines[2..]);
        let Some(AgentEvent::PermissionRequest { request_id, .. }) = out.events.last() else {
            panic!()
        };
        assert!(
            s.command(Command::Respond {
                request_id: request_id.clone(),
                decision: Decision::Deny
            })
            .send
            .is_empty()
        );
        let next = s.command(prompt("Make it say hi instead")).send;
        assert_eq!(next[0]["params"]["collaborationMode"]["mode"], "plan");
    }

    #[test]
    fn a_resumed_plan_mode_thread_is_taken_out_of_plan_mode() {
        let config = SessionConfig {
            agent: AgentId::Codex,
            cwd: "/tmp".into(),
            model: None,
            effort: Effort::Medium,
            hand_holding: HandHolding::Supervised,
            plan: false,
            read_only: false,
            resume: Some("t".into()),
            resume_at: None,
            fork: false,
            recap: None,
            fast: None,
            mcp_servers: vec![],
            instructions: None,
            read_dirs: vec![],
            claude_extra_tools: false,
            compact_claude_at: None,
            script: false,
            transcript: None,
            bot: None,
            ignore_project_config: false,
        };
        let opened = json!({"model":"gpt-5.6-luna","collaborationMode":{"mode":"plan","settings":{"model":"gpt-5.6-luna"}}});
        let mut s = Session::new("t".into(), &config, &opened, 2);
        let p = &s.command(prompt("go")).send[0]["params"];
        assert_eq!(p["collaborationMode"]["mode"], "default");
        assert_eq!(
            p["collaborationMode"]["settings"],
            json!({"model":"gpt-5.6-luna","reasoning_effort":"medium","developer_instructions":null})
        );
        // Said once; Codex keeps it from there.
        s.turn = Turn::Idle;
        assert!(
            s.command(prompt("again")).send[0]["params"]
                .get("collaborationMode")
                .is_none()
        );
    }

    #[test]
    fn questions_take_free_text_and_can_be_skipped() {
        let lines = fixture(include_str!("../fixtures/codex-plan-question.jsonl"));
        let mut s = session("01a0fe4b-3a5d-7cd2-bda4-95b0523e3695", true);
        feed(&mut s, &lines[..2]);
        let typed = s.command(Command::Answer {
            request_id: "codex-0".into(),
            answers: vec![(
                "What should hello.txt contain?".into(),
                "Just: hi there".into(),
            )],
        });
        assert_eq!(
            typed.send[0]["result"]["answers"]["content"]["answers"],
            json!(["Just: hi there"])
        );

        let mut s = session("01a0fe4b-3a5d-7cd2-bda4-95b0523e3695", true);
        feed(&mut s, &lines[..2]);
        let skipped = s.command(Command::Respond {
            request_id: "codex-0".into(),
            decision: Decision::Deny,
        });
        assert_eq!(skipped.send, vec![json!({"id":0,"result":{"answers":{}}})]);
    }

    /// The approval Codex asks for a command, as it comes (codex-cli 0.166).
    fn ask_command(id: u64, command: &str, reason: Option<&str>) -> Value {
        json!({"id": id, "method": "item/commandExecution/requestApproval", "params": {
            "threadId": "t", "turnId": "u", "itemId": "e", "command": command, "reason": reason,
        }})
    }

    fn rule(
        kind: permission_rules::RuleKind,
        pattern: &str,
        action: permission_rules::RuleAction,
    ) -> PermissionRule {
        PermissionRule::new(kind, pattern, action)
    }

    fn deny_rm() -> PermissionRule {
        rule(
            permission_rules::RuleKind::Command,
            "rm",
            permission_rules::RuleAction::Deny,
        )
    }

    #[test]
    fn only_full_access_has_codex_ask_about_everything() {
        use permission_rules::{RuleAction::*, RuleKind};
        for h in HandHolding::ALL {
            let (_, approval, reviewer) = h.codex_policy();
            assert_eq!(
                policy_under(h, &[]),
                (approval, reviewer),
                "no rules: as ever"
            );
            let allow_only = [rule(RuleKind::Command, "git status", Allow)];
            assert_eq!(policy_under(h, &allow_only), (approval, reviewer));
            for watching in [
                rule(RuleKind::Command, "rm", Deny),
                rule(RuleKind::Command, "rm", Ask),
                rule(RuleKind::Edit, "*.lock", Deny),
                rule(RuleKind::Tool, "Bash", Deny),
            ] {
                let expected = if h == HandHolding::FullAccess {
                    ("untrusted", reviewer)
                } else {
                    // An approval under `untrusted` would let the command out of the sandbox.
                    (approval, reviewer)
                };
                assert_eq!(policy_under(h, &[watching]), expected, "{h:?}");
            }
        }
        let turn = |h| {
            let mut s = session("t", false);
            s.rules = Some(vec![deny_rm()]);
            s.command(Command::SetHandHolding(h));
            let out = s.command(Command::Prompt {
                text: "go".into(),
                images: vec![],
            });
            (out.send[0]["params"].clone(), s.watching)
        };
        let (p, watching) = turn(HandHolding::FullAccess);
        assert_eq!(p["approvalPolicy"], "untrusted");
        assert_eq!(p["sandboxPolicy"], json!({"type":"dangerFullAccess"}));
        assert!(watching);
        let (p, watching) = turn(HandHolding::AutoAcceptEdits);
        assert_eq!(p["approvalPolicy"], "on-request", "the sandbox holds");
        assert_eq!(p["sandboxPolicy"], json!({"type":"workspaceWrite"}));
        assert!(!watching);
    }

    #[test]
    fn a_deny_rule_declines_at_every_level_and_says_so() {
        for h in HandHolding::ALL {
            let mut s = session("t", false);
            s.rules = Some(vec![deny_rm()]);
            s.command(Command::SetHandHolding(h));
            let out = s.incoming(&ask_command(7, "/bin/zsh -lc 'echo hi && rm -rf x'", None));
            assert_eq!(
                out.send,
                vec![json!({"id":7,"result":{"decision":"decline"}})],
                "{h:?}"
            );
            assert!(
                matches!(&out.events[..], [AgentEvent::Notice(n)] if n.contains("Deny command `rm`")),
                "{:?}",
                out.events
            );
        }
    }

    #[test]
    fn at_full_access_what_the_rules_dont_name_runs_unasked() {
        let mut s = session("t", false);
        s.rules = Some(vec![deny_rm()]);
        s.command(Command::SetHandHolding(HandHolding::FullAccess));
        s.watching = true;
        for (id, reason) in [(8, None), (9, Some("I need to write outside"))] {
            let out = s.incoming(&ask_command(id, "/bin/zsh -lc 'git status'", reason));
            assert_eq!(
                out.send,
                vec![json!({"id":id,"result":{"decision":"accept"}})]
            );
            assert!(out.events.is_empty(), "no card: {:?}", out.events);
        }
    }

    #[test]
    fn asking_for_more_than_the_sandbox_is_still_a_question_below_full_access() {
        for h in [HandHolding::Supervised, HandHolding::AutoAcceptEdits] {
            let mut s = session("t", false);
            s.rules = Some(vec![deny_rm()]);
            s.command(Command::SetHandHolding(h));
            let out = s.incoming(&ask_command(
                9,
                "touch ~/x",
                Some("I need to write outside"),
            ));
            assert!(out.send.is_empty(), "{h:?}: {:?}", out.send);
            assert!(matches!(
                &out.events[..],
                [AgentEvent::PermissionRequest { .. }]
            ));
            // What it asks to run with a rule against it doesn't get as far as a card.
            let out = s.incoming(&ask_command(10, "rm ~/x", Some("I need to delete outside")));
            assert_eq!(
                out.send,
                vec![json!({"id":10,"result":{"decision":"decline"}})]
            );
        }
    }

    /// A command Codex ran without asking, as it reports it.
    fn ran(id: &str, command: &str, status: &str) -> Value {
        json!({"method": "item/completed", "params": {"threadId": "t", "turnId": "u", "item": {
            "type": "commandExecution", "id": id, "command": command, "status": status,
            "exitCode": 0, "aggregatedOutput": "",
        }}})
    }

    #[test]
    fn a_denied_command_codex_ran_in_its_sandbox_is_owned_up_to_and_stops_the_turn() {
        let mut s = session("t", false);
        s.rules = Some(vec![deny_rm()]);
        s.command(Command::SetHandHolding(HandHolding::AutoAcceptEdits));
        s.turn = Turn::Running("u".into());
        let out = s.incoming(&ran("c1", "/bin/zsh -lc 'rm x'", "completed"));
        let note = out.events.iter().find_map(|e| match e {
            AgentEvent::Notice(n) => Some(n.clone()),
            _ => None,
        });
        let note = note.expect("the user hears");
        assert!(
            note.contains("couldn't stop it") && note.contains("Deny command `rm`"),
            "{note}"
        );
        assert!(
            out.send.iter().any(|m| m["method"] == "turn/interrupt"),
            "{:?}",
            out.send
        );
        // What no rule names, or what it was asked about, says nothing.
        let out = s.incoming(&ran("c2", "ls", "completed"));
        assert!(
            out.send.is_empty()
                && !out
                    .events
                    .iter()
                    .any(|e| matches!(e, AgentEvent::Notice(_)))
        );
        let out = s.incoming(&ran("c3", "rm y", "declined"));
        assert!(out.send.is_empty(), "it didn't run");
        s.rules = Some(vec![rule(
            permission_rules::RuleKind::Command,
            "git push",
            permission_rules::RuleAction::Ask,
        )]);
        s.incoming(&ask_command(5, "git push", None));
        let asked = json!({"id": 6, "method": "item/commandExecution/requestApproval", "params": {
            "threadId": "t", "turnId": "u", "itemId": "c4", "command": "git push",
        }});
        s.incoming(&asked);
        let out = s.incoming(&ran("c4", "git push", "completed"));
        assert!(
            !out.events
                .iter()
                .any(|e| matches!(e, AgentEvent::Notice(_))),
            "the card asked: {:?}",
            out.events
        );
        // An ask rule can only say it didn't get to ask; the turn goes on.
        let out = s.incoming(&ran("c5", "git push", "completed"));
        assert!(
            out.events
                .iter()
                .any(|e| matches!(e, AgentEvent::Notice(n) if n.contains("couldn't ask first")))
        );
        assert!(out.send.is_empty(), "{:?}", out.send);
    }

    #[test]
    fn a_denied_patch_codex_applied_in_its_sandbox_is_owned_up_to_too() {
        use permission_rules::{RuleAction::*, RuleKind};
        let mut s = session("t", false);
        s.rules = Some(vec![rule(RuleKind::Edit, "*.lock", Deny)]);
        s.command(Command::SetHandHolding(HandHolding::AutoAcceptEdits));
        s.turn = Turn::Running("u".into());
        let patch = |id: &str, path: &str| {
            json!({"method": "item/completed", "params": {"threadId": "t", "turnId": "u", "item": {
                "type": "fileChange", "id": id, "status": "completed",
                "changes": [{ "path": path, "kind": { "type": "add" }, "diff": "" }],
            }}})
        };
        let out = s.incoming(&patch("p1", "/p/Cargo.lock"));
        assert!(
            out.events
                .iter()
                .any(|e| matches!(e, AgentEvent::Notice(_))),
            "{:?}",
            out.events
        );
        assert!(out.send.iter().any(|m| m["method"] == "turn/interrupt"));
        let out = s.incoming(&patch("p2", "/p/a.rs"));
        assert!(
            !out.events
                .iter()
                .any(|e| matches!(e, AgentEvent::Notice(_)))
        );
    }

    #[test]
    fn without_a_watching_rule_a_command_codex_asks_about_still_gets_a_card() {
        let mut s = session("t", false);
        s.rules = Some(vec![]);
        s.watching = false;
        let out = s.incoming(&ask_command(3, "touch a", None));
        assert!(out.send.is_empty());
        assert!(matches!(
            &out.events[..],
            [AgentEvent::PermissionRequest { call: Some(c), .. }] if c.target == "touch a"
        ));
    }

    #[test]
    fn an_ask_rule_puts_up_a_card_even_at_full_access_and_an_allow_rule_takes_one_down() {
        use permission_rules::{RuleAction::*, RuleKind};
        let mut s = session("t", false);
        s.rules = Some(vec![
            rule(RuleKind::Command, "git push", Ask),
            rule(RuleKind::Command, "git status", Allow),
        ]);
        s.command(Command::SetHandHolding(HandHolding::FullAccess));
        s.watching = true;
        let out = s.incoming(&ask_command(1, "git push", None));
        assert!(out.send.is_empty());
        assert!(matches!(
            &out.events[..],
            [AgentEvent::PermissionRequest { .. }]
        ));
        let mut s = session("t", false);
        s.rules = Some(vec![rule(RuleKind::Command, "git status", Allow)]);
        let out = s.incoming(&ask_command(2, "git status", Some("may I")));
        assert_eq!(
            out.send,
            vec![json!({"id":2,"result":{"decision":"accept"}})]
        );
        // No allow rule overrules a session that only advises.
        s.read_only = true;
        let out = s.incoming(&ask_command(3, "git status", Some("may I")));
        assert!(out.send.is_empty(), "{:?}", out.send);
    }

    #[test]
    fn file_rules_answer_a_patch_by_each_of_its_files() {
        use permission_rules::{RuleAction::*, RuleKind};
        let ask_patch = |id: u64, item: &str| {
            json!({"id": id, "method": "item/fileChange/requestApproval", "params": {
                "threadId": "t", "turnId": "u", "itemId": item, "reason": null, "grantRoot": null,
            }})
        };
        let mut s = session("t", false);
        s.rules = Some(vec![rule(RuleKind::Edit, "*.lock", Deny)]);
        s.command(Command::SetHandHolding(HandHolding::FullAccess));
        s.edits
            .insert("e".into(), vec!["/p/a.rs".into(), "/p/Cargo.lock".into()]);
        s.edits.insert("f".into(), vec!["/p/a.rs".into()]);
        let out = s.incoming(&ask_patch(1, "e"));
        assert_eq!(
            out.send,
            vec![json!({"id":1,"result":{"decision":"decline"}})]
        );
        assert!(matches!(&out.events[..], [AgentEvent::Notice(_)]));
        // What no rule names goes by the level (Full access: yes).
        let out = s.incoming(&ask_patch(2, "f"));
        assert_eq!(
            out.send,
            vec![json!({"id":2,"result":{"decision":"accept"}})]
        );
        // An ask rule puts up a card where the level would have gone ahead.
        s.rules = Some(vec![rule(RuleKind::Edit, "a.rs", Ask)]);
        let out = s.incoming(&ask_patch(3, "f"));
        assert!(out.send.is_empty());
        assert!(matches!(
            &out.events[..],
            [AgentEvent::PermissionRequest { .. }]
        ));
    }

    #[test]
    fn writes_into_git_and_while_planning_ask() {
        let ask_patch = |id: u64, item: &str| {
            json!({"id": id, "method": "item/fileChange/requestApproval", "params": {
                "threadId": "t", "turnId": "u", "itemId": item, "reason": null, "grantRoot": null,
            }})
        };
        let mut s = session("t", false);
        s.rules = Some(vec![]);
        s.cwd = PathBuf::from("/p");
        s.command(Command::SetHandHolding(HandHolding::AutoAcceptEdits));
        s.edits.insert("a".into(), vec!["/p/a.rs".into()]);
        s.edits
            .insert("g".into(), vec!["/p/.git/hooks/pre-commit".into()]);
        let out = s.incoming(&ask_patch(1, "a"));
        assert_eq!(
            out.send,
            vec![json!({"id":1,"result":{"decision":"accept"}})]
        );
        let out = s.incoming(&ask_patch(2, "g"));
        assert!(out.send.is_empty(), "{:?}", out.send);
        assert!(matches!(
            &out.events[..],
            [AgentEvent::PermissionRequest { .. }]
        ));
        s.plan = true;
        let out = s.incoming(&ask_patch(3, "a"));
        assert!(out.send.is_empty(), "planning: {:?}", out.send);
        let start = s.turn_start(json!([]));
        assert_eq!(start["params"]["sandboxPolicy"], json!({"type":"readOnly"}));
        s.plan = false;
        let start = s.turn_start(json!([]));
        assert_eq!(
            start["params"]["sandboxPolicy"],
            json!({"type":"workspaceWrite"})
        );
    }

    #[test]
    fn command_approvals_map_each_decision() {
        let lines = fixture(include_str!("../fixtures/codex-approvals.jsonl"));
        let mut s = session("01a0fe4d-09c7-77c0-b896-912482b6fdd8", false);
        let mut sent = vec![];
        let mut events = vec![];
        let mut decisions =
            vec![Decision::Allow, Decision::Deny, Decision::AllowForSession].into_iter();
        for v in &lines {
            let out = s.incoming(v);
            for ev in &out.events {
                if let AgentEvent::PermissionRequest {
                    request_id,
                    title,
                    detail,
                    ..
                } = ev
                {
                    assert_eq!(title, "Run command");
                    assert!(detail.starts_with("touch "), "{detail}");
                    sent.extend(
                        s.command(Command::Respond {
                            request_id: request_id.clone(),
                            decision: decisions.next().unwrap(),
                        })
                        .send,
                    );
                }
            }
            events.extend(out.events);
        }
        assert_eq!(
            sent,
            vec![
                json!({"id":0,"result":{"decision":"accept"}}),
                json!({"id":1,"result":{"decision":"decline"}}),
                json!({"id":2,"result":{"decision":"acceptForSession"}}),
            ]
        );
        let started: Vec<&str> = events
            .iter()
            .filter_map(|e| {
                if let AgentEvent::ToolStarted { detail, .. } = e {
                    Some(detail.as_str())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(started, vec!["touch a.txt", "touch b.txt", "touch c.txt"]);
        let finished: Vec<bool> = events
            .iter()
            .filter_map(|e| {
                if let AgentEvent::ToolFinished { ok, .. } = e {
                    Some(*ok)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(finished, vec![true, false, true]);
        assert!(events.contains(&AgentEvent::ToolFinished {
            id: "exec-cb1e614a-b651-40ef-ae77-d085904383ce".into(),
            output: "Declined".into(),
            ok: false
        }));
        assert_eq!(turn_completes(&events), 1);
    }

    #[test]
    fn file_changes_count_their_lines() {
        let item = json!({"changes":[
            {"path":"/p/new.md","kind":{"type":"add"},"diff":"# New\n\nhi\n"},
            {"path":"/p/a.rs","kind":{"type":"update","move_path":null},"diff":"@@ -1,2 +1,2 @@\n-old\n+new\n same\n"},
            {"path":"/p/gone.txt","kind":{"type":"delete"},"diff":"x\ny\n"}
        ]});
        assert_eq!(change_lines(&item), (4, 3));
        assert_eq!(change_lines(&json!({})), (0, 0));
    }

    #[test]
    fn file_change_approval_names_the_files() {
        let lines = fixture(include_str!("../fixtures/codex-file-change.jsonl"));
        let mut s = session("01a0fe61-b5ad-7aa2-ade8-be4ef1741959", false);
        let out = feed(&mut s, &lines[..3]);
        assert_eq!(
            out.events[0],
            AgentEvent::ToolStarted {
                id: "exec-0fe3013c-9d31-44b2-936e-e82ea3758de3".into(),
                title: "Edit".into(),
                detail: "/tmp/trek-agents-e2e/d.txt".into()
            }
        );
        assert_eq!(
            out.events[1],
            AgentEvent::PermissionRequest {
                request_id: "codex-0".into(),
                title: "Edit".into(),
                detail: "/tmp/trek-agents-e2e/d.txt".into(),
                prompt: None,
                call: Some(RuleCall::edit("apply_patch", "/tmp/trek-agents-e2e/d.txt")),
            }
        );
        let ok = s.command(Command::Respond {
            request_id: "codex-0".into(),
            decision: Decision::Allow,
        });
        assert_eq!(
            ok.send,
            vec![json!({"id":0,"result":{"decision":"accept"}})]
        );
        let out = feed(&mut s, &lines[3..]);
        assert!(out.events.contains(&AgentEvent::ToolFinished {
            id: "exec-0fe3013c-9d31-44b2-936e-e82ea3758de3".into(),
            output: String::new(),
            ok: true
        }));
        // A new one-line file.
        assert!(out.events.contains(&AgentEvent::ToolLines {
            id: "exec-0fe3013c-9d31-44b2-936e-e82ea3758de3".into(),
            added: 1,
            removed: 0
        }));
        assert!(out.events.contains(&AgentEvent::DiffStat {
            additions: 1,
            deletions: 0
        }));

        // Above Supervised, Codex's sandbox decides; Trek doesn't ask again.
        let mut s = session("01a0fe61-b5ad-7aa2-ade8-be4ef1741959", false);
        s.command(Command::SetHandHolding(HandHolding::AutoAcceptEdits));
        let out = feed(&mut s, &lines[..3]);
        assert!(
            !out.events
                .iter()
                .any(|e| matches!(e, AgentEvent::PermissionRequest { .. }))
        );
        assert_eq!(
            out.send,
            vec![json!({"id":0,"result":{"decision":"accept"}})]
        );

        // A write outside the project (or one asking for more room) is the user's call below
        // Full access: Codex asks only because its sandbox blocks it.
        let outside: Vec<Value> = lines[..3]
            .iter()
            .map(|v| {
                serde_json::from_str(
                    &v.to_string()
                        .replace("/tmp/trek-agents-e2e/d.txt", "/Users/someone/.zshrc"),
                )
                .unwrap()
            })
            .collect();
        let mut wider = lines[..3].to_vec();
        wider[2]["params"]["grantRoot"] = json!("/Users/someone");
        for (h, ask) in [
            (HandHolding::AutoAcceptEdits, true),
            (HandHolding::Auto, true),
            (HandHolding::FullAccess, false),
        ] {
            for lines in [&outside, &wider] {
                let mut s = session("01a0fe61-b5ad-7aa2-ade8-be4ef1741959", false);
                s.command(Command::SetHandHolding(h));
                let out = feed(&mut s, lines);
                assert_eq!(
                    out.events
                        .iter()
                        .any(|e| matches!(e, AgentEvent::PermissionRequest { .. })),
                    ask,
                    "{h:?}"
                );
                assert_eq!(out.send.is_empty(), ask, "{h:?}");
            }
        }
    }

    #[test]
    fn a_sub_agents_settled_request_goes() {
        let mut s = session("main", false);
        let ask = json!({"method":"item/commandExecution/requestApproval","id":7,"params":{"threadId":"kid","turnId":"k","itemId":"e1","command":"ls"}});
        assert!(
            matches!(&s.incoming(&ask).events[..], [AgentEvent::PermissionRequest { request_id, .. }] if request_id == "codex-7")
        );
        let resolved =
            json!({"method":"serverRequest/resolved","params":{"threadId":"kid","requestId":7}});
        assert_eq!(
            s.incoming(&resolved).events,
            vec![AgentEvent::PermissionResolved {
                request_id: "codex-7".into()
            }]
        );
        // Answering it now sends nothing.
        assert!(
            s.command(Command::Respond {
                request_id: "codex-7".into(),
                decision: Decision::Allow
            })
            .send
            .is_empty()
        );
    }

    #[test]
    fn permission_requests_grant_what_was_asked() {
        let lines = fixture(include_str!("../fixtures/codex-permissions.jsonl"));
        let reply = |d| {
            let mut s = session("01a0fe60-583d-7771-b22d-9a4adf57fb28", false);
            let out = feed(&mut s, &lines);
            assert_eq!(
                out.events,
                vec![AgentEvent::PermissionRequest {
                    request_id: "codex-0".into(),
                    title: "Grant permissions".into(),
                    detail:
                        "Network access\nThe requested workflow asks me to request network access."
                            .into(),
                    prompt: None,
                    call: None,
                }]
            );
            s.command(Command::Respond {
                request_id: "codex-0".into(),
                decision: d,
            })
            .send
            .remove(0)
        };
        let asked = json!({"network":{"enabled":true},"fileSystem":null});
        assert_eq!(
            reply(Decision::Allow),
            json!({"id":0,"result":{"permissions":asked,"scope":"turn"}})
        );
        assert_eq!(
            reply(Decision::AllowForSession),
            json!({"id":0,"result":{"permissions":asked,"scope":"session"}})
        );
        assert_eq!(
            reply(Decision::Deny),
            json!({"id":0,"result":{"permissions":{}}})
        );
    }

    #[test]
    fn sub_agents_show_progress_on_their_row() {
        let lines = fixture(include_str!("../fixtures/codex-subagents.jsonl"));
        let main = "01a0fe4e-092b-70a0-9bf1-acaf9895b554";
        let child = "01a0fe4e-1f2d-7f20-a1e8-b5a58b5a5126";
        let mut s = session(main, false);
        let out = feed(&mut s, &lines);
        let ev = &out.events;
        assert_eq!(
            ev[0],
            AgentEvent::ToolStarted {
                id: child.into(),
                title: "Subagent".into(),
                detail: "pong agent".into()
            }
        );
        assert_eq!(
            ev[1],
            AgentEvent::Task {
                id: child.into(),
                description: Some("pong agent".into()),
                activity: None,
                tool_uses: None,
                done: None
            }
        );
        // Finished once, with its reply on the row.
        let done: Vec<&AgentEvent> = ev
            .iter()
            .filter(|e| matches!(e, AgentEvent::Task { done: Some(_), .. }))
            .collect();
        assert_eq!(
            done,
            vec![&AgentEvent::Task {
                id: child.into(),
                description: None,
                activity: None,
                tool_uses: None,
                done: Some(true)
            }]
        );
        assert!(ev.contains(&AgentEvent::ToolFinished {
            id: child.into(),
            output: "pong".into(),
            ok: true
        }));
        // The sub-agent's own text, context and turn stay off the main transcript.
        assert_eq!(
            ev.iter()
                .filter(|e| matches!(e, AgentEvent::TextDelta(_)))
                .count(),
            1
        );
        assert!(!ev.iter().any(
            |e| matches!(e, AgentEvent::Context { used, .. } if *used > 23000 && *used < 23200)
        ));
        assert_eq!(turn_completes(ev), 1);
        assert!(ev.iter().any(|e| matches!(e, AgentEvent::Context { .. })));
    }

    #[test]
    fn sub_agent_commands_count_as_steps() {
        let mut s = session("main", false);
        let start = json!({"method":"item/started","params":{"threadId":"main","turnId":"t","item":{"type":"subAgentActivity","id":"c1","kind":"started","agentThreadId":"kid","agentPath":"/root/sleep_task"}}});
        let cmd = json!({"method":"item/started","params":{"threadId":"kid","turnId":"k","item":{"type":"commandExecution","id":"e1","command":"/bin/zsh -lc 'sleep 15'","cwd":"/tmp","status":"inProgress","commandActions":[]}}});
        let out = feed(&mut s, &[start, cmd]);
        assert_eq!(
            out.events[out.events.len() - 2..],
            [
                AgentEvent::Task {
                    id: "kid".into(),
                    description: None,
                    activity: Some("Running sleep 15".into()),
                    tool_uses: Some(1),
                    done: None
                },
                AgentEvent::TaskStep {
                    task: "kid".into(),
                    title: "Run command".into(),
                    detail: "sleep 15".into()
                },
            ]
        );
        assert!(
            !out.events
                .iter()
                .any(|e| matches!(e, AgentEvent::ToolStarted { id, .. } if id == "e1"))
        );
    }

    #[test]
    fn steer_follows_the_running_turn_and_never_drops_a_message() {
        let lines = fixture(include_str!("../fixtures/codex-steer.jsonl"));
        let turn = "01a0fe4d-9675-7061-935d-d8b249eb41d6";
        let mut s = session("01a0fe4d-9485-79e2-8d9e-a4847ef074fc", false);
        let first = s.command(prompt("Run sleep 5")).send;
        assert_eq!(
            (first[0]["id"].as_i64(), first[0]["method"].as_str()),
            (Some(3), Some("turn/start"))
        );
        // Typed before the turn has an id: held, then steered into it.
        assert!(s.command(prompt("Also say BANANA")).send.is_empty());
        let out = feed(&mut s, &lines[..1]);
        assert_eq!(out.send[0]["method"], "turn/steer");
        assert_eq!(out.send[0]["params"]["expectedTurnId"], turn);
        assert_eq!(out.send[0]["params"]["input"][0]["text"], "Also say BANANA");
        assert_eq!(out.send[0]["id"], 4);
        // Codex refuses the steer before this turn's `turn/completed` is read (it clears the
        // active turn first): the message waits, then starts the next turn.
        let out = feed(&mut s, &lines[1..3]);
        assert!(out.send.is_empty() && out.events.is_empty());
        let out = feed(&mut s, &lines[4..5]);
        assert_eq!(turn_completes(&out.events), 1);
        assert_eq!(out.send[0]["method"], "turn/start");
        assert_eq!(out.send[0]["params"]["input"][0]["text"], "Also say BANANA");
        assert_eq!(s.turn, Turn::Starting);

        // The other order: the turn ended while the steer was in flight.
        let mut s = session("01a0fe4d-9485-79e2-8d9e-a4847ef074fc", false);
        s.next_id = 5;
        s.turn = Turn::Running(turn.into());
        assert_eq!(s.command(prompt("late")).send[0]["id"], 6);
        feed(&mut s, &lines[4..5]);
        let out = feed(&mut s, &lines[5..]);
        assert_eq!(out.send[0]["method"], "turn/start");
        assert_eq!(out.send[0]["params"]["input"][0]["text"], "late");
        assert!(out.events.is_empty());

        // A newer turn is already running: the refused steer goes into that one, once.
        let mut s = session("t", false);
        s.turn = Turn::Running("old".into());
        let id = s.command(prompt("more")).send[0]["id"].clone();
        s.turn = Turn::Running("new".into());
        let refused = |id: &Value| json!({"id":id,"error":{"code":-32600,"message":"expected active turn id `old` but found `new`"}});
        let out = s.incoming(&refused(&id));
        assert_eq!(
            (
                out.send[0]["method"].as_str(),
                out.send[0]["params"]["expectedTurnId"].as_str()
            ),
            (Some("turn/steer"), Some("new"))
        );
        // Refused again: it starts the next turn rather than being lost.
        let out = s.incoming(&refused(&out.send[0]["id"]));
        assert!(out.send.is_empty() && out.events.is_empty());
        let out = s.incoming(&json!({"method":"turn/completed","params":{"threadId":"t","turn":{"id":"new","status":"completed","items":[]}}}));
        assert_eq!(out.send[0]["params"]["input"][0]["text"], "more");
    }

    /// Codex 0.178 ends its own wait for a steer, and says it took it in with a `userMessage`.
    /// One that hasn't is had out of the way by Send now: the turn is cut short, and the next
    /// starts with the message, as the same turn to the user.
    #[test]
    fn a_steer_is_read_when_codex_says_so_and_send_now_cuts_the_turn_short_for_it() {
        let item = |text: &str| json!({"method":"item/started","params":{"threadId":"t","turnId":"one","item":{"type":"userMessage","id":"i","content":[{"type":"text","text":text,"text_elements":[]}]}}});
        let ended = |status: &str| json!({"method":"turn/completed","params":{"threadId":"t","turn":{"id":"one","status":status,"items":[]}}});
        let running = || {
            let mut s = session("t", false);
            s.turn = Turn::Running("one".into());
            s
        };
        let mut s = running();
        assert!(s.command(Command::ReadNow).send.is_empty(), "none waits");
        s.command(prompt("what is 2+3?"));
        assert!(
            s.command(Command::MakeWay).send.is_empty(),
            "it does by itself"
        );
        // The turn's own first message isn't one of them.
        assert!(s.incoming(&item("watch the checks")).events.is_empty());
        assert_eq!(
            s.incoming(&item("what is 2+3?")).events,
            [AgentEvent::Read("what is 2+3?".into())]
        );
        assert!(s.command(Command::ReadNow).send.is_empty(), "read already");

        let mut s = running();
        let steer = s.command(prompt("what is 2+3?")).send[0]["id"].clone();
        let out = s.command(Command::ReadNow);
        assert_eq!(out.send[0]["method"], "turn/interrupt");
        assert!(s.command(Command::ReadNow).send.is_empty(), "asked already");
        assert!(
            s.command(prompt("and 3+4?")).send.is_empty(),
            "it goes along"
        );
        // The call it was in ends as stopped for the message, not as failed.
        let call = |turn: &str, id: &str, status: &str| json!({"method":format!("item/{}", if status == "inProgress" { "started" } else { "completed" }),"params":{"threadId":"t","turnId":turn,"item":{"id":id,"type":"mcpToolCall","server":"linear","tool":"wait_for_issue","status":status,"arguments":{},"error":{"message":"cancelled"}}}});
        let stopped = |out: &Out| {
            out.events.iter().any(|e| matches!(e, AgentEvent::ToolFinished { ok: false, output, .. } if output == crate::STOPPED_TO_READ))
        };
        s.incoming(&call("one", "mcp-1", "inProgress"));
        let out = s.incoming(&call("one", "mcp-1", "failed"));
        assert!(stopped(&out), "{:?}", out.events);
        // One an earlier turn left going fails as it fails.
        s.incoming(&call("zero", "mcp-0", "inProgress"));
        let out = s.incoming(&call("zero", "mcp-0", "failed"));
        assert!(!stopped(&out) && !out.events.is_empty(), "{:?}", out.events);
        let out = s.incoming(&ended("interrupted"));
        assert_eq!(turn_completes(&out.events), 0, "{:?}", out.events);
        let read = |out: &Out, text: &str| out.events.contains(&AgentEvent::Read(text.into()));
        assert!(!read(&out, "what is 2+3?"), "Codex hasn't got it yet");
        assert_eq!(out.send[0]["method"], "turn/start");
        assert_eq!(out.send[0]["params"]["input"][0]["text"], "what is 2+3?");
        assert_eq!(s.held.len(), 1, "the other steers the new turn");
        let start = out.send[0]["id"].clone();
        // The steer's refusal, late: it's with the model already.
        let late = s.incoming(
            &json!({"id":steer,"error":{"code":-32600,"message":"no active turn to steer"}}),
        );
        assert!(late.send.is_empty() && late.events.is_empty() && s.held.len() == 1);
        // The turn begins: the first is with Codex, the other once Codex says so.
        let out = s.incoming(&json!({"id":start,"result":{"turn":{"id":"two"}}}));
        assert!(
            read(&out, "what is 2+3?") && !read(&out, "and 3+4?"),
            "{:?}",
            out.events
        );
        assert_eq!(out.send[0]["method"], "turn/steer");
        assert!(read(&s.incoming(&item("and 3+4?")), "and 3+4?"));

        // It never begins: neither was read, and the user is told of both.
        let mut s = running();
        s.command(prompt("what is 2+3?"));
        s.command(Command::ReadNow);
        s.command(prompt("and 3+4?"));
        let start = s.incoming(&ended("interrupted")).send[0]["id"].clone();
        let out = s.incoming(&json!({"id":start,"error":{"code":-32000,"message":"overloaded"}}));
        assert!(!out.events.iter().any(|e| matches!(e, AgentEvent::Read(_))));
        assert!(
            out.events.iter().any(|e| matches!(e, AgentEvent::TurnComplete { error: Some(e) } if e.contains("what is 2+3?") && e.contains("and 3+4?"))),
            "{:?}",
            out.events
        );

        // A stopped turn's refusal, late, takes nothing from the turn that's running now.
        let mut s = running();
        let old = s.command(prompt("status")).send[0]["id"].clone();
        s.command(Command::Interrupt);
        s.incoming(&ended("interrupted"));
        // Nor after another turn has ended since.
        s.turn = Turn::Running("two".into());
        s.incoming(&json!({"method":"turn/completed","params":{"threadId":"t","turn":{"id":"two","status":"completed","items":[]}}}));
        s.turn = Turn::Running("three".into());
        s.command(prompt("status"));
        s.incoming(&json!({"id":old,"error":{"code":-32600,"message":"no active turn to steer"}}));
        assert_eq!(
            s.command(Command::ReadNow).send[0]["method"],
            "turn/interrupt",
            "the second still waits"
        );

        // A Stop after it is a Stop.
        let mut s = running();
        s.command(prompt("what is 2+3?"));
        s.command(Command::ReadNow);
        s.command(Command::Interrupt);
        let out = s.incoming(&ended("interrupted"));
        assert_eq!(turn_completes(&out.events), 1);
        assert!(out.send.is_empty());

        // The turn ended by itself just as it was cut short: what it never read, and what was
        // sent since (never given to Codex), start the next one all the same.
        let mut s = running();
        s.command(prompt("what is 2+3?"));
        s.command(Command::ReadNow);
        s.command(prompt("and 3+4?"));
        let out = s.incoming(&ended("completed"));
        assert_eq!(turn_completes(&out.events), 0, "{:?}", out.events);
        assert_eq!(out.send[0]["method"], "turn/start");
        assert_eq!(out.send[0]["params"]["input"][0]["text"], "what is 2+3?");
        assert_eq!(s.held.len(), 1, "{:?}", s.held);
        // It failed: they aren't sent into the failure, and the user is told which.
        let mut s = running();
        s.command(prompt("what is 2+3?"));
        s.command(Command::ReadNow);
        let out = s.incoming(&ended("failed"));
        assert_eq!(turn_completes(&out.events), 1);
        assert!(
            out.events
                .iter()
                .any(|e| matches!(e, AgentEvent::Notice(n) if n.contains("what is 2+3?"))),
            "{:?}",
            out.events
        );
    }

    #[test]
    fn a_message_codex_took_in_is_the_one_it_names() {
        let input = |text: &str| json!([{ "type": "text", "text": text }]);
        let texts = |v: &[Value]| v.iter().map(whole_text).collect::<Vec<_>>();
        // One message's words inside another's don't count for both, whichever came first.
        for sent in [["status", "show status"], ["show status", "status"]] {
            let mut steers: Vec<Value> = sent.iter().map(|t| input(t)).collect();
            assert_eq!(
                texts(&take_read(&mut steers, "show status")),
                ["show status"]
            );
            assert_eq!(texts(&steers), ["status"]);
        }
        // Two sent together come as one.
        let mut steers = vec![input("first"), input("second"), input("third")];
        assert_eq!(
            texts(&take_read(&mut steers, "first\nsecond")),
            ["first", "second"]
        );
        assert_eq!(texts(&steers), ["third"]);
        // And then too it's made of whole messages: "status" isn't the end of "show status".
        let mut steers = vec![input("status"), input("show status"), input("more")];
        assert_eq!(
            texts(&take_read(&mut steers, "show status\nmore")),
            ["show status", "more"]
        );
        assert_eq!(texts(&steers), ["status"]);
        // With something of Codex's own around them, the ones on lines of their own.
        let mut steers = vec![input("status"), input("show status"), input("more")];
        assert_eq!(
            texts(&take_read(
                &mut steers,
                "The user added:\nshow status\nmore"
            )),
            ["show status", "more"]
        );
        assert_eq!(texts(&steers), ["status"]);
        // One of images alone isn't in every message: it's the one without words.
        let image = json!([{ "type": "localImage", "path": "/tmp/a.png" }]);
        let mut steers = vec![image.clone(), input("words")];
        assert_eq!(texts(&take_read(&mut steers, "words")), ["words"]);
        assert_eq!(take_read(&mut steers, ""), [image]);
        assert!(steers.is_empty());
    }

    /// A message Codex refused because its turn was ending would start the next one: not after a
    /// Stop, which came later. One sent after the Stop does.
    #[test]
    fn a_stop_holds_what_the_turn_never_took_and_not_what_comes_after_it() {
        let done = json!({"method":"turn/completed","params":{"threadId":"t","turn":{"id":"turn-1","status":"interrupted","items":[]}}});
        let refused = |id: &Value| json!({"id":id,"error":{"code":-32600,"message":"no active turn to steer"}});
        let says = |out: &Out| {
            (out.events.iter()).any(|e| matches!(e, AgentEvent::Notice(n) if n.contains("before")))
        };
        for stopped_first in [true, false] {
            let mut s = session("t", false);
            s.turn = Turn::Running("turn-1".into());
            let steer = s.command(prompt("before")).send[0]["id"].clone();
            s.command(Command::Interrupt);
            let outs = if stopped_first {
                [s.incoming(&done), s.incoming(&refused(&steer))]
            } else {
                [s.incoming(&refused(&steer)), s.incoming(&done)]
            };
            assert!(outs.iter().all(|o| o.send.is_empty()), "nothing starts");
            assert!(outs.iter().any(says), "and it says what wasn't read");
            assert_eq!(s.turn, Turn::Idle);
        }

        // Nor does it go into the next turn, when Codex refuses it as late as that.
        for started in [false, true] {
            let mut s = session("t", false);
            s.turn = Turn::Running("turn-1".into());
            let steer = s.command(prompt("before")).send[0]["id"].clone();
            s.command(Command::Interrupt);
            s.incoming(&done);
            let start = s.command(prompt("something else")).send[0]["id"].clone();
            if started {
                s.incoming(
                    &json!({"id":start,"result":{"turn":{"id":"turn-2","status":"inProgress","items":[]}}}),
                );
                assert_eq!(s.turn, Turn::Running("turn-2".into()));
            }
            let out = s.incoming(&refused(&steer));
            assert!(out.send.is_empty() && s.held.is_empty(), "{out:?}");
            assert!(says(&out), "and it says so");
        }

        let mut s = session("t", false);
        s.turn = Turn::Running("turn-1".into());
        s.command(Command::Interrupt);
        assert!(s.command(prompt("do this instead")).send.is_empty());
        let out = s.incoming(&done);
        assert_eq!(out.send[0]["method"], "turn/start");
        assert_eq!(out.send[0]["params"]["input"][0]["text"], "do this instead");
    }

    #[test]
    fn interrupt_waits_for_the_turn_id() {
        let mut s = session("t", false);
        s.command(prompt("go"));
        assert!(s.command(Command::Interrupt).send.is_empty());
        let out = s.incoming(
            &json!({"id":3,"result":{"turn":{"id":"turn-1","status":"inProgress","items":[]}}}),
        );
        assert_eq!(
            out.send,
            vec![
                json!({"id":4,"method":"turn/interrupt","params":{"threadId":"t","turnId":"turn-1"}})
            ]
        );
        let done = s.incoming(&json!({"method":"turn/completed","params":{"threadId":"t","turn":{"id":"turn-1","status":"interrupted","items":[]}}}));
        assert_eq!(
            done.events,
            vec![
                AgentEvent::Mark("turn-1".into()),
                AgentEvent::TurnComplete {
                    error: Some(interrupted())
                }
            ]
        );
    }

    #[test]
    fn a_usage_limit_ends_the_turn_with_one_limit_event() {
        // Shapes per the app-server schema (codex-cli 0.160.0: `TurnError.codexErrorInfo`,
        // `account/rateLimits/updated`), in the envelope of a recorded failed turn; the message
        // as the CLI words it.
        let lines = fixture(include_str!("../fixtures/codex-limit.jsonl"));
        let mut s = session("01a0fe5b-ce3d-7420-b4af-d01f2ab43c6b", false);
        s.command(prompt("keep going"));
        let out = feed(&mut s, &lines);
        let message = lines[2]["params"]["error"]["message"]
            .as_str()
            .unwrap()
            .to_string();
        // The reset comes from the used-up window of the snapshot, not the words. (The snapshot
        // itself says how full each window is, before the limit does.)
        let used = |scope, percent, at: i64| AgentEvent::LimitUsed {
            scope,
            percent,
            resets_at: Some(at),
        };
        assert_eq!(
            out.events,
            vec![
                used(crate::LimitScope::Session, 100.0, 1_791_007_800_000),
                used(crate::LimitScope::Weekly, 61.0, 1_791_065_371_000),
                AgentEvent::LimitReached {
                    message: message.clone(),
                    resets_at: Some(1_791_007_800_000),
                    scope: crate::LimitScope::Session
                },
                AgentEvent::Mark("01a0fe5c-0a11-7c2e-9d41-5b7f0e2d1a90".into()),
                AgentEvent::TurnComplete {
                    error: Some(message.into())
                },
            ]
        );
        // The next turn starts clean: an ordinary failure is no limit.
        s.command(prompt("again"));
        let other = fixture(include_str!("../fixtures/codex-turn-error.jsonl"));
        assert!(
            !feed(&mut s, &other)
                .events
                .iter()
                .any(|e| matches!(e, AgentEvent::LimitReached { .. }))
        );
    }

    #[test]
    fn rate_limit_updates_are_merged_and_read() {
        let mut v = json!({"primary":{"usedPercent":20,"windowDurationMins":300,"resetsAt":10},"planType":"plus"});
        merge(
            &mut v,
            &json!({"primary":{"usedPercent":100},"secondary":{"usedPercent":100,"windowDurationMins":10080,"resetsAt":99},"planType":null}),
        );
        assert_eq!(
            v["primary"],
            json!({"usedPercent":100,"windowDurationMins":300,"resetsAt":10})
        );
        assert_eq!(v["planType"], "plus");
        // Both windows used up: the later reset, the weekly one.
        let one = |v: Value| BTreeMap::from([(MAIN_LIMIT.to_string(), v)]);
        assert_eq!(
            limit_reset(&one(v), None),
            (Some(99_000), Some(crate::LimitScope::Weekly))
        );
        assert_eq!(
            limit_reset(
                &one(json!({"primary":{"usedPercent":40,"resetsAt":10}})),
                None
            ),
            (None, None)
        );
    }

    #[test]
    fn each_limit_keeps_its_own_snapshot() {
        // As the app-server reports them: the account's main limit, and a model's quota of its own.
        let update = |s: &mut Session, snapshot: Value| {
            let line =
                json!({"method":"account/rateLimits/updated","params":{"rateLimits":snapshot}});
            feed(s, &[line]);
        };
        let mut s = session("01a0fe5b-ce3d-7420-b4af-d01f2ab43c6b", false);
        update(
            &mut s,
            json!({"limitId":"codex","limitName":null,"primary":{"usedPercent":100,"windowDurationMins":300,"resetsAt":50},"secondary":{"usedPercent":30,"windowDurationMins":10080,"resetsAt":900}}),
        );
        update(
            &mut s,
            json!({"limitId":"base_model_inference","limitName":"gpt-reserve","normalModelSlug":"gpt-5.6-luna","primary":{"usedPercent":100,"windowDurationMins":10080,"resetsAt":700}}),
        );
        // A sparse update without an id is the main limit's, and leaves the other alone.
        update(
            &mut s,
            json!({"limitId":null,"primary":{"usedPercent":100}}),
        );
        assert_eq!(
            s.rate_limits["codex"]["primary"],
            json!({"usedPercent":100,"windowDurationMins":300,"resetsAt":50})
        );
        assert_eq!(
            s.rate_limits["base_model_inference"]["limitName"],
            "gpt-reserve"
        );
        assert!(s.rate_limits["codex"]["limitName"].is_null());
        // The main limit's reset, as the main limit, for any model but the one with a quota of its own.
        assert_eq!(
            limit_reset(&s.rate_limits, Some("gpt-5.6-sol")),
            (Some(50_000), Some(crate::LimitScope::Session))
        );
        assert_eq!(
            limit_reset(&s.rate_limits, Some("gpt-5.6-luna")),
            (
                Some(700_000),
                Some(crate::LimitScope::Model("gpt-reserve".into()))
            )
        );
        // Main limit clear: the used-up one is the other's.
        update(
            &mut s,
            json!({"limitId":"codex","primary":{"usedPercent":10}}),
        );
        assert_eq!(
            limit_reset(&s.rate_limits, None),
            (
                Some(700_000),
                Some(crate::LimitScope::Model("gpt-reserve".into()))
            )
        );
    }

    #[test]
    fn rate_limit_updates_say_how_full_the_windows_are() {
        let update = |s: &mut Session, snapshot: Value| {
            feed(
                s,
                &[json!({"method":"account/rateLimits/updated","params":{"rateLimits":snapshot}})],
            )
            .events
        };
        let used = |scope, percent, at: i64| AgentEvent::LimitUsed {
            scope,
            percent,
            resets_at: Some(at),
        };
        let mut s = session("01a0fe5b-ce3d-7420-b4af-d01f2ab43c6b", false);
        let ev = update(
            &mut s,
            json!({"limitId":"codex","limitName":null,"primary":{"usedPercent":94,"windowDurationMins":300,"resetsAt":50},"secondary":{"usedPercent":30,"windowDurationMins":10080,"resetsAt":900}}),
        );
        assert_eq!(
            ev,
            [
                used(crate::LimitScope::Session, 94.0, 50_000),
                used(crate::LimitScope::Weekly, 30.0, 900_000)
            ]
        );
        // A sparse update: the window it's about is the one remembered.
        let ev = update(&mut s, json!({"limitId":null,"primary":{"usedPercent":96}}));
        assert_eq!(ev[0], used(crate::LimitScope::Session, 96.0, 50_000));
        // A model's own quota is news only to a session on that model.
        let reserve = json!({"limitId":"base_model_inference","limitName":"gpt-reserve","normalModelSlug":"gpt-5.6-luna","primary":{"usedPercent":99,"windowDurationMins":10080,"resetsAt":700}});
        s.model = Some("gpt-5.6-sol".into());
        assert!(update(&mut s, reserve.clone()).is_empty());
        s.model = Some("gpt-5.6-luna".into());
        assert_eq!(
            update(&mut s, reserve),
            [used(
                crate::LimitScope::Model("gpt-reserve".into()),
                99.0,
                700_000
            )]
        );
    }

    #[test]
    fn turn_errors_are_reported_once_and_readable() {
        let lines = fixture(include_str!("../fixtures/codex-turn-error.jsonl"));
        let mut s = session("01a0fe5b-ce3d-7420-b4af-d01f2ab43c6b", false);
        s.command(prompt("hi"));
        let out = feed(&mut s, &lines);
        assert_eq!(
            out.events,
            vec![AgentEvent::Mark("01a0fe5b-cec1-72d0-a342-0bdf8326949a".into()), AgentEvent::TurnComplete {
                error: Some("The 'gpt-nope-9' model is not supported when using Codex with a ChatGPT account.".into())
            }]
        );
        // With no turn to end, the error is reported on its own.
        let out = s.incoming(&lines[1]);
        assert!(
            matches!(&out.events[..], [AgentEvent::Error(e)] if e.starts_with("The 'gpt-nope-9' model"))
        );
        // A refused turn/start ends that turn, failed, and the session can start the next one.
        let mut s = session("t", false);
        s.command(prompt("hi"));
        let out =
            s.incoming(&json!({"id":3,"error":{"code":-32600,"message":"thread not loaded"}}));
        assert_eq!(
            out.events,
            vec![AgentEvent::TurnComplete {
                error: Some("thread not loaded".into())
            }]
        );
        assert_eq!(s.command(prompt("again")).send[0]["method"], "turn/start");
        // Messages sent while it was starting waited for it: the error names them.
        s.command(prompt("and this"));
        s.command(Command::Prompt {
            text: String::new(),
            images: vec![PathBuf::from("/tmp/a.png")],
        });
        let out =
            s.incoming(&json!({"id":4,"error":{"code":-32600,"message":"thread not loaded"}}));
        assert!(
            matches!(&out.events[..], [AgentEvent::TurnComplete { error: Some(e) }] if e == "thread not loaded\nNot sent to Codex: “and this”, an image"),
            "{:?}",
            out.events
        );
        assert!(s.held.is_empty());
    }

    /// As a message it would be words to the model. It's a request, and the turn it starts is
    /// followed like any other.
    #[test]
    fn compact_is_a_request_not_a_message() {
        let mut s = session("t", false);
        let out = s.command(prompt("/compact"));
        assert_eq!(out.send.len(), 1);
        assert_eq!(out.send[0]["method"], "thread/compact/start");
        assert_eq!(out.send[0]["params"]["threadId"], "t");
        assert_eq!(s.turn, Turn::Starting);
        let id = out.send[0]["id"].clone();
        // Its answer has no turn in it: the turn arrives by notification.
        let out = s.incoming(&json!({ "id": id, "result": {} }));
        assert!(out.events.is_empty());
        s.incoming(&json!({
            "method": "turn/started",
            "params": { "threadId": "t", "turn": { "id": "c1", "items": [] } }
        }));
        assert_eq!(s.turn, Turn::Running("c1".into()));
    }

    #[test]
    fn compact_that_fails_ends_its_turn_with_the_reason() {
        let mut s = session("t", false);
        let out = s.command(prompt("/compact"));
        let id = out.send[0]["id"].clone();
        let out = s.incoming(&json!({ "id": id, "error": { "code": -32600, "message": "no" } }));
        assert_eq!(
            out.events,
            vec![AgentEvent::TurnComplete {
                error: Some("no".into())
            }]
        );
        assert_eq!(s.turn, Turn::Idle);
    }

    /// While a turn runs it's a message like any other: it steers, and the app holds it back in
    /// the first place.
    #[test]
    fn compact_only_means_a_request_when_nothing_is_running() {
        let mut s = session("t", false);
        s.turn = Turn::Running("r".into());
        let out = s.command(prompt("/compact"));
        assert_ne!(out.send[0]["method"], "thread/compact/start");
    }

    #[test]
    fn plan_updates_become_checklist_rows() {
        use trek_core::steps::Change;
        // Shape from the app-server schema (TurnPlanUpdatedNotification).
        let mut s = session("t", false);
        let out = s.incoming(&json!({"method":"turn/plan/updated","params":{"threadId":"t","turnId":"u","explanation":null,"plan":[
            {"step":"List files","status":"completed"},{"step":"Count files","status":"inProgress"},{"step":"Report","status":"pending"}]}}));
        assert_eq!(
            out.events,
            vec![
                AgentEvent::ToolStarted {
                    id: "plan-u-1".into(),
                    title: "Update plan".into(),
                    detail: "Count files".into()
                },
                AgentEvent::ToolFinished {
                    id: "plan-u-1".into(),
                    output: "✓ List files\n→ Count files\n○ Report".into(),
                    ok: true
                },
                AgentEvent::Steps(Change::All(vec![
                    said("List files", Step::Done),
                    said("Count files", Step::Active),
                    said("Report", Step::Pending),
                ])),
            ]
        );
        // A plan dropped has no row, and there's no list any more.
        let out = s.incoming(
            &json!({"method":"turn/plan/updated","params":{"threadId":"t","turnId":"u","plan":[]}}),
        );
        assert_eq!(out.events, vec![AgentEvent::Steps(Change::All(vec![]))]);
        // A sub-agent's plan is its own.
        let out = s.incoming(
            &json!({"method":"turn/plan/updated","params":{"threadId":"kid","turnId":"k","plan":[
            {"step":"Look","status":"inProgress"}]}}),
        );
        assert!(!out.events.iter().any(|e| matches!(e, AgentEvent::Steps(_))));
    }

    fn said(text: &str, state: Step) -> trek_core::steps::Said {
        trek_core::steps::Said {
            id: None,
            text: text.into(),
            state,
        }
    }

    /// What Codex 0.177.3 sends before it runs an MCP tool.
    fn ask_tool(id: u64, server: &str, tool: &str) -> Value {
        json!({"id":id,"method":"mcpServer/elicitation/request","params":{
            "threadId":"t","turnId":"u","serverName":server,"mode":"form",
            "_meta":{"codex_approval_kind":"mcp_tool_call","persist":["session","always"],
                "tool_name":tool,"tool_params":{"source":"clip.mp4"}},
            "message":"Allow it?","requestedSchema":{"type":"object","properties":{}}}})
    }

    fn at(h: HandHolding) -> Session {
        let mut s = session("t", false);
        s.rules = Some(permission_rules::built_in());
        s.command(Command::SetHandHolding(h));
        s
    }

    #[test]
    fn at_full_access_every_mcp_tool_runs_unasked() {
        for server in [
            "trek-video",
            "trek-computer",
            "trek-phone",
            "trek-simulator",
            "sentry",
        ] {
            let out = at(HandHolding::FullAccess).incoming(&ask_tool(4, server, "a_tool"));
            assert_eq!(
                out.send,
                vec![json!({"id":4,"result":{"action":"accept","content":{}}})],
                "{server}"
            );
            assert!(out.events.is_empty(), "{server}: {:?}", out.events);
        }
    }

    #[test]
    fn below_full_access_an_mcp_tool_gets_a_card_and_the_answer_reaches_codex() {
        for h in [
            HandHolding::Supervised,
            HandHolding::AutoAcceptEdits,
            HandHolding::Auto,
        ] {
            for (decision, result) in [
                (Decision::Allow, json!({"action":"accept","content":{}})),
                (
                    Decision::AllowForSession,
                    json!({"action":"accept","content":{},"_meta":{"persist":"session"}}),
                ),
                (Decision::Deny, json!({"action":"decline"})),
            ] {
                let mut s = at(h);
                let out = s.incoming(&ask_tool(4, "trek-video", "watch_video"));
                assert!(out.send.is_empty(), "{h:?}: {:?}", out.send);
                let [
                    AgentEvent::PermissionRequest {
                        request_id,
                        title,
                        detail,
                        ..
                    },
                ] = &out.events[..]
                else {
                    panic!("{h:?}: {:?}", out.events)
                };
                assert_eq!(title, "Use tool");
                assert_eq!(detail, "trek-video watch_video\n{\"source\":\"clip.mp4\"}");
                let mut out = Out::default();
                s.respond(request_id, decision, &mut out);
                assert_eq!(out.send, vec![json!({"id":4,"result":result})]);
            }
            // Trek's own that ask the user themselves aren't asked about twice.
            for server in ["trek-orchestrate", "trek-browser"] {
                let out = at(h).incoming(&ask_tool(4, server, "a_tool"));
                assert_eq!(out.send[0]["result"]["action"], "accept", "{h:?} {server}");
            }
        }
    }

    #[test]
    fn a_rule_against_an_mcp_tool_holds_at_full_access() {
        let mut s = at(HandHolding::FullAccess);
        s.rules = Some(vec![PermissionRule::new(
            permission_rules::RuleKind::Tool,
            "mcp__trek-video__*",
            permission_rules::RuleAction::Deny,
        )]);
        let out = s.incoming(&ask_tool(4, "trek-video", "watch_video"));
        assert_eq!(
            out.send,
            vec![json!({"id":4,"result":{"action":"decline"}})]
        );
        assert!(matches!(&out.events[..], [AgentEvent::Notice(_)]));
    }

    #[test]
    fn an_mcp_tool_a_rule_asks_about_is_never_allowed_for_the_session() {
        let mut s = at(HandHolding::FullAccess);
        s.rules = Some(vec![PermissionRule::new(
            permission_rules::RuleKind::Tool,
            "mcp__mail__send",
            permission_rules::RuleAction::Ask,
        )]);
        let asked = s.incoming(&ask_tool(4, "mail", "send"));
        let [AgentEvent::PermissionRequest { request_id, .. }] = &asked.events[..] else {
            panic!("no card: {asked:?}")
        };
        let mut out = Out::default();
        s.respond(request_id, Decision::AllowForSession, &mut out);
        assert_eq!(
            out.send,
            vec![json!({"id":4,"result":{"action":"accept","content":{}}})]
        );
    }

    #[test]
    fn while_planning_at_full_access_a_video_plays_and_other_tools_are_asked_about() {
        let mut s = at(HandHolding::FullAccess);
        s.plan = true;
        let out = s.incoming(&ask_tool(4, "trek-video", "watch_video"));
        assert_eq!(out.send[0]["result"]["action"], "accept");
        let out = s.incoming(&ask_tool(5, "trek-computer", "click"));
        assert!(out.send.is_empty());
        assert!(matches!(
            &out.events[..],
            [AgentEvent::PermissionRequest { .. }]
        ));
    }

    #[test]
    fn unhandled_server_requests_get_an_answer() {
        let mut s = session("t", false);
        let out = s.incoming(
            &json!({"id":7,"method":"mcpServer/elicitation/request","params":{"threadId":"t"}}),
        );
        assert_eq!(
            out.send,
            vec![json!({"id":7,"result":{"action":"decline"}})]
        );
        let out = s.incoming(&json!({"id":8,"method":"item/tool/call","params":{"threadId":"t"}}));
        assert_eq!(out.send[0]["error"]["code"], -32601);
        assert!(out.events.is_empty());
    }

    #[test]
    fn a_plan_offered_by_the_previous_session_can_still_be_approved() {
        // The app-server restarted while the plan card waited (plan mode toggled, or it quit);
        // the new session resumes the thread and was started with plan on. Leaving Plan mode is
        // said even if the resumed thread didn't report its mode.
        let config = SessionConfig {
            agent: AgentId::Codex,
            cwd: "/tmp".into(),
            model: Some("gpt-5.6-luna".into()),
            effort: Effort::Low,
            hand_holding: HandHolding::Supervised,
            plan: true,
            read_only: false,
            resume: Some("t".into()),
            resume_at: None,
            fork: false,
            recap: None,
            fast: None,
            mcp_servers: vec![],
            instructions: None,
            read_dirs: vec![],
            claude_extra_tools: false,
            compact_claude_at: None,
            script: false,
            transcript: None,
            bot: None,
            ignore_project_config: false,
        };
        let opened = json!({"model":"gpt-5.6-luna"});
        let mut s = Session::new("t".into(), &config, &opened, 2);
        let go = s
            .command(Command::Respond {
                request_id: "codex-plan-turn-1".into(),
                decision: Decision::Allow,
            })
            .send;
        assert_eq!(go[0]["params"]["collaborationMode"]["mode"], "default");
        assert_eq!(go[0]["params"]["input"][0]["text"], "Implement the plan.");
        // Keep planning needs nothing.
        let mut s = Session::new("t".into(), &config, &opened, 2);
        assert!(
            s.command(Command::Respond {
                request_id: "codex-plan-turn-1".into(),
                decision: Decision::Deny
            })
            .send
            .is_empty()
        );
    }

    #[test]
    fn a_newer_message_answers_the_plan_instead() {
        let lines = fixture(include_str!("../fixtures/codex-plan-question.jsonl"));
        let mut s = session("01a0fe4b-3a5d-7cd2-bda4-95b0523e3695", true);
        s.command(prompt("Plan it"));
        let out = feed(&mut s, &lines[2..]);
        let Some(AgentEvent::PermissionRequest { request_id, .. }) = out.events.last() else {
            panic!()
        };
        // The user wrote back instead of approving: a new Plan-mode turn.
        let next = s.command(prompt("Make it say hi instead")).send;
        assert_eq!(next[0]["params"]["collaborationMode"]["mode"], "plan");
        // The old card can't start the work any more (it would steer into the planning turn).
        assert!(
            s.command(Command::Respond {
                request_id: request_id.clone(),
                decision: Decision::Allow
            })
            .send
            .is_empty()
        );
        assert!(s.plan);
    }

    #[test]
    fn requests_codex_settles_itself_lose_their_card() {
        let lines = fixture(include_str!("../fixtures/codex-plan-question.jsonl"));
        let mut s = session("01a0fe4b-3a5d-7cd2-bda4-95b0523e3695", true);
        let out = feed(&mut s, &lines[..3]);
        assert_eq!(
            out.events.last(),
            Some(&AgentEvent::PermissionResolved {
                request_id: "codex-0".into()
            })
        );
        // A late answer goes nowhere.
        assert!(
            s.command(Command::Answer {
                request_id: "codex-0".into(),
                answers: vec![("q".into(), "a".into())]
            })
            .send
            .is_empty()
        );
        // Ones Trek answered itself are already settled: no event.
        let lines = fixture(include_str!("../fixtures/codex-approvals.jsonl"));
        let mut s = session("01a0fe4d-09c7-77c0-b896-912482b6fdd8", false);
        let asked = feed(&mut s, &lines[..5]);
        assert!(matches!(
            asked.events.last(),
            Some(AgentEvent::PermissionRequest { .. })
        ));
        s.command(Command::Respond {
            request_id: "codex-0".into(),
            decision: Decision::Allow,
        });
        assert!(feed(&mut s, &lines[5..6]).events.is_empty());
    }

    #[test]
    fn secret_and_free_text_questions() {
        // Shape from the app-server schema (ToolRequestUserInputParams).
        let mut s = session("t", false);
        let out = s.incoming(&json!({"id":4,"method":"item/tool/requestUserInput","params":{"threadId":"t","turnId":"u","itemId":"i","isBlocking":true,"questions":[
            {"id":"name","header":"Name","question":"What should the service be called?","options":null},
            {"id":"token","header":"Token","question":"Paste the deploy token","isSecret":true,"options":null}]}}));
        let AgentEvent::PermissionRequest {
            prompt: Some(Prompt::Questions(qs)),
            ..
        } = &out.events[0]
        else {
            panic!("{:?}", out.events)
        };
        assert_eq!(
            qs.iter()
                .map(|q| (q.options.len(), q.secret))
                .collect::<Vec<_>>(),
            vec![(0, false), (0, true)]
        );
        let answer = s
            .command(Command::Answer {
                request_id: "codex-4".into(),
                answers: vec![(qs[1].question.clone(), "s3cr3t".into())],
            })
            .send;
        assert_eq!(
            answer,
            vec![json!({"id":4,"result":{"answers":{"token":{"answers":["s3cr3t"]}}}})]
        );
    }

    #[test]
    fn current_time_and_network_approvals() {
        let mut s = session("t", false);
        let out =
            s.incoming(&json!({"id":"r1","method":"currentTime/read","params":{"threadId":"t"}}));
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert_eq!(out.send[0]["id"], "r1");
        assert!(
            out.send[0]["result"]["currentTimeAt"]
                .as_u64()
                .is_some_and(|t| t.abs_diff(now) < 5)
        );
        // Shape from CommandExecutionRequestApprovalParams.
        let out = s.incoming(&json!({"id":5,"method":"item/commandExecution/requestApproval","params":{"threadId":"t","turnId":"u","itemId":"e",
            "command":null,"networkApprovalContext":{"host":"pypi.org","protocol":"https"}}}));
        assert_eq!(
            out.events,
            vec![AgentEvent::PermissionRequest {
                request_id: "codex-5".into(),
                title: "Network access".into(),
                detail: "pypi.org".into(),
                prompt: None,
                call: Some(RuleCall::fetch("network", "pypi.org")),
            }]
        );
        let ok = s
            .command(Command::Respond {
                request_id: "codex-5".into(),
                decision: Decision::AllowForSession,
            })
            .send;
        assert_eq!(
            ok,
            vec![json!({"id":5,"result":{"decision":"acceptForSession"}})]
        );
    }

    #[test]
    fn settings_updates_are_followed() {
        // Plan mode turned on outside Trek's control (shape from ThreadSettingsUpdatedNotification):
        // Trek's next turn, with plan mode off, says so.
        let mut s = session("t", false);
        s.incoming(&json!({"method":"thread/settings/updated","params":{"threadId":"t","threadSettings":{"collaborationMode":{"mode":"plan","settings":{"model":"gpt-5.6-luna"}},
            "approvalPolicy":"on-request","approvalsReviewer":"user","cwd":"/tmp","model":"gpt-5.6-luna","modelProvider":"openai","sandboxPolicy":{"type":"workspaceWrite"}}}}));
        assert_eq!(
            s.command(prompt("go")).send[0]["params"]["collaborationMode"]["mode"],
            "default"
        );
    }

    #[test]
    fn image_views_are_read_rows() {
        let mut s = session("t", false);
        let item = json!({"type":"imageView","id":"img1","path":"/tmp/shot.png"});
        let out = feed(
            &mut s,
            &[
                json!({"method":"item/started","params":{"threadId":"t","turnId":"u","item":item}}),
                json!({"method":"item/completed","params":{"threadId":"t","turnId":"u","item":item}}),
            ],
        );
        assert_eq!(
            out.events,
            vec![
                AgentEvent::ToolStarted {
                    id: "img1".into(),
                    title: "Read".into(),
                    detail: "/tmp/shot.png".into()
                },
                AgentEvent::ToolFinished {
                    id: "img1".into(),
                    output: String::new(),
                    ok: true
                },
            ]
        );
    }

    #[test]
    fn multi_agent_v1_spawns_show_on_the_spawn_row() {
        // Shapes from the app-server schema (collabAgentToolCall, CollabAgentState).
        let mut s = session("main", false);
        let spawn = |status: &str, states: Value| {
            json!({"type":"collabAgentToolCall","id":"call1","tool":"spawnAgent","status":status,
            "senderThreadId":"main","receiverThreadIds":["kid"],"prompt":"Count the files","agentsStates":states})
        };
        let out = feed(
            &mut s,
            &[
                json!({"method":"item/started","params":{"threadId":"main","turnId":"u","item":spawn("inProgress", json!({}))}}),
                json!({"method":"item/completed","params":{"threadId":"main","turnId":"u","item":spawn("completed", json!({"kid":{"status":"running","message":null}}))}}),
                json!({"method":"item/started","params":{"threadId":"kid","turnId":"k","item":{"type":"commandExecution","id":"e1","command":"ls","cwd":"/tmp","status":"inProgress","commandActions":[]}}}),
            ],
        );
        assert_eq!(
            out.events,
            vec![
                AgentEvent::ToolStarted {
                    id: "call1".into(),
                    title: "Subagent".into(),
                    detail: "Count the files".into()
                },
                AgentEvent::Task {
                    id: "call1".into(),
                    description: Some("Count the files".into()),
                    activity: None,
                    tool_uses: None,
                    done: None
                },
                AgentEvent::ToolFinished {
                    id: "call1".into(),
                    output: String::new(),
                    ok: true
                },
                AgentEvent::TaskLog {
                    task: "call1".into(),
                    entry: TaskEntry::Call {
                        id: "e1".into(),
                        title: "Run command".into(),
                        detail: "ls".into()
                    }
                },
                AgentEvent::Task {
                    id: "call1".into(),
                    description: None,
                    activity: Some("Running ls".into()),
                    tool_uses: Some(1),
                    done: None
                },
                AgentEvent::TaskStep {
                    task: "call1".into(),
                    title: "Run command".into(),
                    detail: "ls".into()
                },
            ]
        );
        // A later collab call (here `wait`) reports it finished, with its reply.
        let wait = json!({"type":"collabAgentToolCall","id":"call2","tool":"wait","status":"completed","senderThreadId":"main","receiverThreadIds":["kid"],
            "agentsStates":{"kid":{"status":"completed","message":"3 files"}}});
        let out = s.incoming(&json!({"method":"item/completed","params":{"threadId":"main","turnId":"u","item":wait}}));
        assert_eq!(
            out.events,
            vec![
                AgentEvent::Task {
                    id: "call1".into(),
                    description: None,
                    activity: None,
                    tool_uses: None,
                    done: Some(true)
                },
                AgentEvent::ToolFinished {
                    id: "call1".into(),
                    output: "3 files".into(),
                    ok: true
                },
            ]
        );
    }

    #[test]
    fn a_sub_agent_given_more_work_gets_a_new_row() {
        let mut s = session("main", false);
        let activity = |kind: &str| json!({"method":"item/completed","params":{"threadId":"main","turnId":"u","item":{"type":"subAgentActivity","id":format!("a-{kind}"),"kind":kind,"agentThreadId":"kid","agentPath":"/root/pong_agent"}}});
        feed(&mut s, &[activity("started"), activity("completed")]);
        let out = feed(&mut s, &[activity("interacted")]);
        assert_eq!(
            out.events,
            vec![
                AgentEvent::ToolStarted {
                    id: "kid-2".into(),
                    title: "Subagent".into(),
                    detail: "pong agent".into()
                },
                AgentEvent::Task {
                    id: "kid-2".into(),
                    description: Some("pong agent".into()),
                    activity: None,
                    tool_uses: None,
                    done: None
                },
                // Its earlier run's row points here.
                AgentEvent::TaskResumed {
                    id: "kid-2".into(),
                    of: Some("kid".into())
                },
            ]
        );
        let out = feed(&mut s, &[activity("completed")]);
        assert_eq!(
            out.events[0],
            AgentEvent::Task {
                id: "kid-2".into(),
                description: None,
                activity: None,
                tool_uses: None,
                done: Some(true)
            }
        );
        // While it's still running, more work is the same run.
        feed(&mut s, &[activity("interacted")]);
        assert!(feed(&mut s, &[activity("interacted")]).events.is_empty());
    }

    #[test]
    fn a_turn_reports_the_tokens_it_and_its_sub_agents_used() {
        // A real turn: the main thread reports three times (running totals), its sub-agent once.
        let lines = fixture(include_str!("../fixtures/codex-subagents.jsonl"));
        let mut s = session("01a0fe4e-092b-70a0-9bf1-acaf9895b554", false);
        let out = feed(&mut s, &lines);
        let used: Vec<&AgentEvent> = out
            .events
            .iter()
            .filter(|e| matches!(e, AgentEvent::Usage { .. }))
            .collect();
        let tokens = TokenUsage {
            input: (51982 - 28928) + (23158 - 6912),
            output: 90 + 5,
            cache_read: 28928 + 6912,
            cache_write: 0,
        };
        // Priced request by request; none was long, so it's the turn's tokens at standard rates.
        let (luna, _) = trek_core::pricing::price("gpt-5.6-luna", &AgentId::Codex).unwrap();
        let [
            AgentEvent::Usage {
                model,
                tokens: got,
                cost: Some(cost),
            },
        ] = used[..]
        else {
            panic!("{used:?}")
        };
        assert_eq!((model.as_deref(), *got), (Some("gpt-5.6-luna"), tokens));
        assert!((cost.usd - luna.rates.cost(&tokens, 0)).abs() < 1e-12 && !cost.reported);
        // Reported as the turn ends, just before it.
        let at = out
            .events
            .iter()
            .position(|e| matches!(e, AgentEvent::Usage { .. }))
            .unwrap();
        assert!(matches!(
            out.events[at + 1],
            AgentEvent::TurnComplete { .. }
        ));
        // A background sub-agent reporting between turns is counted at once.
        let late = json!({"method":"thread/tokenUsage/updated","params":{"threadId":"01a0fe4e-1f2d-7f20-a1e8-b5a58b5a5126","tokenUsage":{"total":{"inputTokens":24158,"cachedInputTokens":6912,"outputTokens":15},"last":{},"modelContextWindow":258400}}});
        let out = feed(&mut s, &[late]);
        // 1,000 × $0.20 + 10 × $1.20, per million.
        assert_eq!(
            out.events,
            vec![AgentEvent::Usage {
                model: Some("gpt-5.6-luna".into()),
                tokens: TokenUsage {
                    input: 1000,
                    output: 10,
                    cache_read: 0,
                    cache_write: 0
                },
                cost: Some(UsageCost::priced(0.000212))
            }]
        );
    }

    #[test]
    fn fast_requests_cost_what_fast_processing_does() {
        let mut s = session("main", false);
        s.model = Some("gpt-5.6-luna".into());
        s.fast = Some("priority".into());
        let report = json!({"method":"thread/tokenUsage/updated","params":{"threadId":"main","tokenUsage":{"total":{"inputTokens":1000,"cachedInputTokens":0,"outputTokens":10},"last":{"inputTokens":1000,"cachedInputTokens":0,"outputTokens":10}}}});
        let out = feed(&mut s, &[report]);
        // Between turns it's reported at once: twice (1,000 × $0.20 + 10 × $1.20) per million.
        let [AgentEvent::Usage { cost: Some(c), .. }] = &out.events[..] else {
            panic!("{:?}", out.events)
        };
        assert!((c.usd - 2.0 * 0.000212).abs() < 1e-12);
    }

    #[test]
    fn a_sub_agent_on_another_model_counts_toward_it() {
        let mut s = session("main", false);
        s.model = Some("gpt-5.6-luna".into());
        let spawn = json!({"type":"collabAgentToolCall","id":"call1","tool":"spawnAgent","status":"completed","senderThreadId":"main",
            "receiverThreadIds":["kid"],"prompt":"Count the files","model":"gpt-5.6-mini","agentsStates":{"kid":{"status":"running","message":null}}});
        let tokens = |thread: &str, input: u64| json!({"method":"thread/tokenUsage/updated","params":{"threadId":thread,"tokenUsage":{"total":{"inputTokens":input,"cachedInputTokens":0,"outputTokens":5},"last":{"inputTokens":input,"cachedInputTokens":0,"outputTokens":5}}}});
        let out = feed(
            &mut s,
            &[
                json!({"method":"turn/started","params":{"threadId":"main","turn":{"id":"u","items":[],"status":"inProgress"}}}),
                json!({"method":"item/completed","params":{"threadId":"main","turnId":"u","item":spawn}}),
                tokens("kid", 300),
                tokens("main", 1000),
                json!({"method":"turn/completed","params":{"threadId":"main","turn":{"id":"u","items":[],"status":"completed","error":null}}}),
            ],
        );
        let used: Vec<(Option<String>, u64)> = out
            .events
            .iter()
            .filter_map(|e| {
                if let AgentEvent::Usage { model, tokens, .. } = e {
                    Some((model.clone(), tokens.input))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            used,
            vec![
                (Some("gpt-5.6-mini".into()), 300),
                (Some("gpt-5.6-luna".into()), 1000)
            ]
        );
    }

    #[test]
    fn commands_that_outlive_their_turn_run_in_the_background() {
        // Recorded (Codex 0.160.0, gpt-5.6-luna): a command started in a background terminal; the
        // turn ends while it runs, and it completes on its own later.
        let mut s = session("t", false);
        let command = "/bin/zsh -lc 'for i in 1 2 3; do sleep 5; echo tick $i; done'";
        let item = |method: &str, status: &str, output: Value| {
            let exit = if output.is_null() {
                Value::Null
            } else {
                json!(0)
            };
            json!({"method":method,"params":{"threadId":"t","turnId":"u","item":{"type":"commandExecution","id":"exec-1","command":command,"cwd":"/tmp","processId":"46444","source":"unifiedExecStartup","status":status,"commandActions":[],"aggregatedOutput":output,"exitCode":exit}}})
        };
        let delta = |d: &str| json!({"method":"item/commandExecution/outputDelta","params":{"threadId":"t","turnId":"u","itemId":"exec-1","delta":d}});
        feed(
            &mut s,
            &[
                json!({"method":"turn/started","params":{"threadId":"t","turn":{"id":"u"}}}),
                item("item/started", "inProgress", Value::Null),
                delta("tick 1\r\n"),
            ],
        );
        let out = feed(
            &mut s,
            &[
                json!({"method":"turn/completed","params":{"threadId":"t","turn":{"id":"u","status":"completed","items":[]}}}),
            ],
        );
        let Some(AgentEvent::Background(b)) = out.events.get(out.events.len() - 2) else {
            panic!("{:?}", out.events)
        };
        assert!(matches!(
            out.events.last(),
            Some(AgentEvent::TurnComplete { error: None })
        ));
        let title = command_text(&json!({ "command": command }));
        assert_eq!(
            b[..],
            [crate::BackgroundTask {
                id: "exec-1".into(),
                kind: crate::BackgroundKind::Shell,
                title,
                call: Some("exec-1".into()),
                readable: true,
                stoppable: true
            }]
        );
        // Its output so far can be read while it runs, without a turn.
        feed(&mut s, &[delta("tick 2\r\n")]);
        let read = s.command(Command::ReadTask {
            id: "exec-1".into(),
        });
        assert_eq!(
            read.events,
            [AgentEvent::TaskOutput {
                id: "exec-1".into(),
                output: "tick 1\r\ntick 2\r\n".into()
            }]
        );
        assert!(read.send.is_empty(), "nothing asked of Codex");
        // It ends: off the list, and its row gets its output.
        let out = feed(
            &mut s,
            &[item(
                "item/completed",
                "completed",
                json!("tick 1\r\ntick 2\r\ntick 3\r\n"),
            )],
        );
        assert_eq!(out.events[0], AgentEvent::Background(vec![]));
        assert!(
            matches!(&out.events[1], AgentEvent::ToolFinished { id, ok: true, .. } if id == "exec-1")
        );
        assert!(s.commands.is_empty() && s.background.is_empty());
    }

    /// Command `id` as Codex reports it (0.180.0), in session `id`.
    fn left_running(method: &str, id: &str, exit: Option<i64>) -> Value {
        let status = match exit {
            None => "inProgress",
            Some(0) => "completed",
            Some(_) => "failed",
        };
        json!({"method":method,"params":{"threadId":"t","turnId":"u","item":{"type":"commandExecution","id":id,"command":format!("build {id}"),"cwd":"/tmp","processId":id,"source":"unifiedExecStartup","status":status,"commandActions":[],"aggregatedOutput":null,"exitCode":exit}}})
    }

    fn turn_event(method: &str, id: &str, status: &str) -> Value {
        json!({"method":method,"params":{"threadId":"t","turn":{"id":id,"status":status,"items":[]}}})
    }

    fn begun(kind: &str) -> Value {
        json!({"method":"item/started","params":{"threadId":"t","turnId":"u","item":{"type":kind,"id":"i","text":"","content":[]}}})
    }

    fn step_over() -> Value {
        json!({"method":"thread/tokenUsage/updated","params":{"threadId":"t","tokenUsage":{}}})
    }

    /// A session whose turn `u` ended as `status` with commands `a` and `b` left running.
    fn resting(status: &str) -> Session {
        let mut s = session("t", false);
        s.command(prompt("start"));
        let lines = [
            turn_event("turn/started", "u", "inProgress"),
            left_running("item/started", "a", None),
            left_running("item/started", "b", None),
            step_over(),
            begun("agentMessage"),
            step_over(),
            turn_event("turn/completed", "u", status),
        ];
        let out = feed(&mut s, &lines);
        assert!(out.send.is_empty(), "{:?}", out.send);
        s
    }

    /// Play the workspace granting a request after processing the event batch.
    fn grant(s: &mut Session, out: Out) -> Out {
        assert!(out.send.is_empty());
        let Some(AgentEvent::BackgroundWake(request)) = out.events.last() else {
            panic!("{out:?}")
        };
        s.command(Command::WakeBackground(*request))
    }

    /// What a turn started for commands that ended says of them.
    fn woken(out: &Out) -> &str {
        let [m] = &out.send[..] else {
            panic!("{:?}", out.send)
        };
        assert_eq!(m["method"], "turn/start");
        assert_eq!(m["params"]["input"], json!([]));
        assert_eq!(out.events.last(), Some(&AgentEvent::TurnBegan));
        m["params"]["toolOutput"]["output"].as_str().unwrap()
    }

    #[test]
    fn a_command_that_ends_between_turns_starts_one() {
        let mut s = resting("completed");
        let out = feed(&mut s, &[left_running("item/completed", "a", Some(3))]);
        assert_eq!(
            woken(&grant(&mut s, out)),
            "The command left running in session a has ended with exit code 3: build a"
        );
        let mut unnamed = left_running("item/completed", "a", None);
        unnamed["params"]["item"]["processId"] = Value::Null;
        assert_eq!(
            command_end(&unnamed["params"]["item"]),
            "The command left running has ended with no exit code: build a"
        );
        // Another over before that turn's first step, which tells of it, and a message sent
        // meanwhile start none of their own.
        let out = feed(&mut s, &[left_running("item/completed", "b", Some(0))]);
        assert!(out.send.is_empty(), "{:?}", out.send);
        assert!(s.command(prompt("and?")).send.is_empty());
        let out = feed(
            &mut s,
            &[
                turn_event("turn/started", "u2", "inProgress"),
                begun("functionCallOutput"),
                begun("agentMessage"),
                step_over(),
                turn_event("turn/completed", "u2", "completed"),
            ],
        );
        let sent: Vec<&Value> = out.send.iter().map(|m| &m["method"]).collect();
        assert_eq!(sent, ["turn/steer"]);
    }

    #[test]
    fn a_command_that_ends_in_a_turns_last_step_starts_another() {
        // Recorded: it ends as the model writes its last message, and is never told.
        let mut s = session("t", false);
        let turn = |last: &[Value]| {
            let mut lines = vec![
                turn_event("turn/started", "u", "inProgress"),
                left_running("item/started", "a", None),
            ];
            lines.extend_from_slice(last);
            lines.extend([step_over(), turn_event("turn/completed", "u", "completed")]);
            lines
        };
        let ended = || left_running("item/completed", "a", Some(0));
        let writing = [step_over(), begun("agentMessage"), ended()];
        s.command(prompt("start"));
        let out = feed(&mut s, &turn(&writing));
        assert!(woken(&grant(&mut s, out)).ends_with("exit code 0: build a"));
        // Over by the time the step begins, though its first item came after.
        let mut s = session("t", false);
        let thinking = [
            step_over(),
            ended(),
            begun("reasoning"),
            begun("agentMessage"),
        ];
        s.command(prompt("start"));
        let out = feed(&mut s, &turn(&thinking));
        woken(&grant(&mut s, out));
        // One that was waited for, or whose end a later step told of, is known.
        let mut s = session("t", false);
        let waited = [ended(), step_over(), begun("agentMessage")];
        s.command(prompt("start"));
        assert!(
            !feed(&mut s, &turn(&waited))
                .events
                .iter()
                .any(|e| matches!(e, AgentEvent::BackgroundWake(_)))
        );
        // A turn that reports no steps leaves it unsaid.
        let mut s = session("t", false);
        let mut silent = turn(&[ended(), begun("agentMessage")]);
        silent.retain(|l| *l != step_over());
        s.command(prompt("start"));
        assert!(
            !feed(&mut s, &silent)
                .events
                .iter()
                .any(|e| matches!(e, AgentEvent::BackgroundWake(_)))
        );
    }

    #[test]
    fn a_commands_end_undoes_no_stop_and_answers_no_plan() {
        let ended = || left_running("item/completed", "a", Some(0));
        let quiet = |s: &mut Session| {
            let out = feed(s, &[ended()]);
            assert!(out.send.is_empty(), "{:?}", out.send);
            assert!(!out.events.contains(&AgentEvent::TurnBegan));
            assert!(
                !out.events
                    .iter()
                    .any(|e| matches!(e, AgentEvent::BackgroundWake(_)))
            );
        };
        quiet(&mut resting("interrupted"));
        quiet(&mut resting("failed"));
        let mut s = resting("completed");
        s.command(Command::Interrupt);
        quiet(&mut s);
        let mut s = resting("completed");
        s.pending.insert("codex-plan-u".into(), Pending::Plan);
        quiet(&mut s);
        assert!(s.pending.contains_key("codex-plan-u"));
        // Stopped by the user, whichever Codex says first.
        for answer_first in [true, false] {
            let mut s = resting("completed");
            let stop = s.command(Command::StopTask { id: "a".into() });
            let answer = json!({ "id": stop.send[0]["id"], "result": { "terminated": true } });
            let mut lines = [answer, left_running("item/completed", "a", Some(143))];
            if !answer_first {
                lines.reverse();
            }
            let out = feed(&mut s, &lines);
            assert!(out.send.is_empty(), "{:?}", out.send);
            // The other one still may.
            let out = feed(&mut s, &[left_running("item/completed", "b", Some(0))]);
            woken(&grant(&mut s, out));
        }
    }

    #[test]
    fn a_foreground_command_in_the_last_step_does_not_request_a_turn() {
        let mut s = session("t", false);
        s.command(prompt("start"));
        let out = feed(
            &mut s,
            &[
                turn_event("turn/started", "u", "inProgress"),
                step_over(),
                left_running("item/started", "a", None),
                left_running("item/completed", "a", Some(0)),
                step_over(),
                turn_event("turn/completed", "u", "completed"),
            ],
        );
        assert!(out.send.is_empty());
        assert!(
            !out.events
                .iter()
                .any(|e| matches!(e, AgentEvent::BackgroundWake(_)))
        );
    }

    #[test]
    fn a_background_wake_is_one_shot_and_uses_the_current_turn_policy() {
        for level in HandHolding::ALL {
            let mut s = resting("completed");
            s.hand_holding = level;
            s.reads = Some("project".into());
            let out = feed(
                &mut s,
                &[
                    left_running("item/completed", "a", Some(0)),
                    left_running("item/completed", "b", Some(1)),
                ],
            );
            assert!(out.send.is_empty());
            let requests: Vec<_> = out
                .events
                .iter()
                .filter_map(|e| match e {
                    AgentEvent::BackgroundWake(n) => Some(*n),
                    _ => None,
                })
                .collect();
            assert_eq!(requests.len(), 1);
            let started = s.command(Command::WakeBackground(requests[0]));
            let text = woken(&started);
            assert!(text.contains("session a") && text.contains("session b"));
            let mut normal = session("t", false);
            normal.hand_holding = level;
            normal.reads = s.reads.clone();
            let expected = normal.command(prompt("start"));
            let mut params = started.send[0]["params"].clone();
            params.as_object_mut().unwrap().remove("toolOutput");
            params["input"] = expected.send[0]["params"]["input"].clone();
            assert_eq!(params, expected.send[0]["params"]);
            let out = feed(
                &mut s,
                &[
                    turn_event("turn/started", "v", "inProgress"),
                    left_running("item/started", "c", None),
                    step_over(),
                    turn_event("turn/completed", "v", "completed"),
                    left_running("item/completed", "c", Some(0)),
                ],
            );
            assert!(
                !out.events
                    .iter()
                    .any(|e| matches!(e, AgentEvent::BackgroundWake(_)))
            );
            assert!(out.send.is_empty());
            assert!(
                s.command(Command::WakeBackground(requests[0]))
                    .send
                    .is_empty()
            );
        }
    }

    #[test]
    fn a_late_completion_cannot_undo_stop_limit_or_close() {
        for reason in ["stop", "limit", "thread/closed", "thread/archived", "ok"] {
            let mut s = session("t", false);
            s.command(prompt("start"));
            feed(
                &mut s,
                &[
                    turn_event("turn/started", "u", "inProgress"),
                    left_running("item/started", "a", None),
                    step_over(),
                    begun("agentMessage"),
                    step_over(),
                    left_running("item/completed", "a", Some(0)),
                ],
            );
            match reason {
                "stop" => {
                    s.command(Command::Interrupt);
                }
                "limit" => s.limited = true,
                "ok" => {}
                method => {
                    s.incoming(&json!({"method":method, "params":{"threadId":"t"}}));
                }
            }
            let out = feed(&mut s, &[turn_event("turn/completed", "u", "completed")]);
            assert!(out.send.is_empty());
            assert_eq!(
                out.events
                    .iter()
                    .any(|e| matches!(e, AgentEvent::BackgroundWake(_))),
                reason == "ok",
                "{reason}"
            );
        }
    }

    #[test]
    fn a_pending_wake_lapses_on_stop_close_or_a_new_prompt() {
        for reason in ["stop", "thread/closed", "prompt"] {
            let mut s = resting("completed");
            let out = feed(&mut s, &[left_running("item/completed", "a", Some(0))]);
            let Some(AgentEvent::BackgroundWake(request)) = out.events.last() else {
                panic!("{out:?}")
            };
            match reason {
                "stop" => {
                    s.command(Command::Interrupt);
                }
                "prompt" => {
                    s.command(prompt("new"));
                }
                method => {
                    s.incoming(&json!({"method":method, "params":{"threadId":"t"}}));
                }
            }
            assert!(s.command(Command::WakeBackground(*request)).send.is_empty());
        }
    }

    #[test]
    fn a_windows_sandbox_without_its_setup_is_explained_once() {
        // Recorded (Codex 0.162.0, Windows, Auto): every command fails before it starts.
        let said =
            "Failed to create unified exec process: helper_unknown_error: setup refresh had errors";
        let done = |id: &str, status: &str, output: &str| json!({"method":"item/completed","params":{"threadId":"t","turnId":"u","item":{"type":"commandExecution","id":id,"command":"Get-Content -Raw -LiteralPath .\\hello.txt","cwd":"C:\\p","status":status,"commandActions":[],"aggregatedOutput":output,"exitCode":-1}}});
        let notices = |out: &Out| {
            out.events
                .iter()
                .filter(|e| matches!(e, AgentEvent::Notice(_)))
                .count()
        };
        let mut s = session("t", false);
        s.windows = true;
        let out = feed(&mut s, &[done("e1", "failed", said)]);
        assert!(
            matches!(&out.events[..], [AgentEvent::ToolFinished { ok: false, .. }, AgentEvent::Notice(n)] if n == SANDBOX_SETUP_NOTICE && n.contains("one-time setup") && n.contains("Full access")),
            "{:?}",
            out.events
        );
        // Once per session, however many commands hit it.
        let out = feed(&mut s, &[done("e2", "failed", said)]);
        assert!(
            matches!(
                &out.events[..],
                [AgentEvent::ToolFinished { ok: false, .. }]
            ),
            "{:?}",
            out.events
        );
        // Narrowly: other failures, and other output, are Codex's own business.
        let mut s = session("t", false);
        s.windows = true;
        let out = feed(
            &mut s,
            &[
                done("e3", "failed", "command not found"),
                done("e4", "completed", "setup refresh had errors"),
                done("e5", "declined", ""),
            ],
        );
        assert_eq!(notices(&out), 0, "{:?}", out.events);
        // Not the same words from another item, nor on macOS and Linux.
        assert!(!sandbox_not_set_up(
            &json!({"type":"agentMessage","status":"failed","aggregatedOutput":said}),
            true
        ));
        let item = done("e6", "failed", said)["params"]["item"].clone();
        assert!(sandbox_not_set_up(&item, true) && !sandbox_not_set_up(&item, false));
        let mut s = session("t", false);
        s.windows = false;
        assert_eq!(notices(&feed(&mut s, &[done("e7", "failed", said)])), 0);
    }

    #[test]
    fn a_command_codex_asked_about_can_be_stopped_in_the_background_too() {
        // Recorded (Codex 0.180.0): it's said to start before it's approved, in no terminal yet.
        let item = |id: &str, process: Value| json!({"method":"item/started","params":{"threadId":"t","turnId":"u","item":{"type":"commandExecution","id":id,"command":"npm run dev","cwd":"/tmp","processId":process,"source":"agent","status":"inProgress","commandActions":[]}}});
        let over = json!({"method":"turn/completed","params":{"threadId":"t","turn":{"id":"u","status":"completed","items":[]}}});
        let stoppable = |out: &Out| match out.events.first() {
            Some(AgentEvent::Background(b)) => b.iter().map(|b| b.stoppable).collect(),
            _ => vec![],
        };
        let mut s = session("t", false);
        let out = feed(&mut s, &[item("e1", Value::Null), over.clone()]);
        let [ask] = &out.send[..] else {
            panic!("{:?}", out.send)
        };
        assert_eq!(ask["method"], "thread/backgroundTerminals/list");
        // One that isn't in the background is none of the list's business.
        let list = json!({ "id": ask["id"], "result": { "data": [
            { "itemId": "e1", "processId": "84360" }, { "itemId": "other", "processId": "1" }
        ] } });
        assert_eq!(stoppable(&feed(&mut s, &[list])), [true]);
        let stop = s.command(Command::StopTask { id: "e1".into() });
        assert_eq!(stop.send[0]["params"]["processId"], "84360");
        assert!(!s.processes.contains_key("other"));
        // Codex isn't asked where it had said.
        let mut s = session("t", false);
        let out = feed(&mut s, &[item("e2", json!("7")), over]);
        assert!(out.send.is_empty(), "{:?}", out.send);
    }

    #[test]
    fn terminal_discovery_follows_pages_and_never_replaces_a_known_terminal() {
        let mut s = session("t", false);
        s.background = vec!["known".into(), "late".into(), "gone".into()];
        s.processes.insert("known".into(), "11".into());
        let mut out = Out::default();
        s.find_terminals(true, &mut out);
        let ask = &out.send[0];
        assert_eq!(ask["params"], json!({"threadId":"t"}));
        s.command_gone("gone", &mut Out::default());
        let page = json!({"id":ask["id"],"result":{"data":[
            {"itemId":"known","processId":"22"},{"itemId":"late","processId":""},
            {"itemId":"gone","processId":"33"}
        ],"nextCursor":"more"}});
        let next = feed(&mut s, &[page]);
        assert_eq!(
            next.send[0]["params"],
            json!({"threadId":"t","cursor":"more"})
        );
        assert_eq!(s.processes.len(), 1);
        assert_eq!(s.processes["known"], "11");
        let last =
            json!({"id":next.send[0]["id"],"result":{"data":[{"itemId":"late","processId":"44"}]}});
        assert!(feed(&mut s, &[last]).send.is_empty());
        let stop = s.command(Command::StopTask { id: "late".into() });
        assert_eq!(
            stop.send[0]["params"],
            json!({"threadId":"t","processId":"44"})
        );
    }

    #[test]
    fn empty_terminal_lists_get_one_retry_and_no_stop() {
        let mut s = session("t", false);
        s.background.push("a".into());
        for first in [true, false] {
            let mut out = Out::default();
            s.find_terminals(first, &mut out);
            let empty = json!({"id":out.send[0]["id"],"result":{"data":[]}});
            assert!(feed(&mut s, &[empty]).send.is_empty());
            assert_eq!(s.retry_terminals.take().is_some(), first);
            assert!(
                s.command(Command::StopTask { id: "a".into() })
                    .send
                    .is_empty()
            );
        }
    }

    #[test]
    fn a_background_command_is_stopped_through_its_terminal() {
        let mut s = session("t", false);
        let started = json!({"method":"item/started","params":{"threadId":"t","turnId":"u","item":{"type":"commandExecution","id":"exec-1","command":"npm run dev","cwd":"/tmp","processId":"46444","source":"unifiedExecStartup","status":"inProgress","commandActions":[]}}});
        let delta = json!({"method":"item/commandExecution/outputDelta","params":{"threadId":"t","turnId":"u","itemId":"exec-1","delta":"ready on :5173\n"}});
        feed(
            &mut s,
            &[
                json!({"method":"turn/started","params":{"threadId":"t","turn":{"id":"u"}}}),
                started,
                delta,
            ],
        );
        feed(
            &mut s,
            &[
                json!({"method":"turn/completed","params":{"threadId":"t","turn":{"id":"u","status":"completed","items":[]}}}),
            ],
        );
        let stop = s.command(Command::StopTask {
            id: "exec-1".into(),
        });
        let [req] = &stop.send[..] else {
            panic!("{:?}", stop.send)
        };
        assert_eq!(req["method"], "thread/backgroundTerminals/terminate");
        assert_eq!(
            req["params"],
            json!({ "threadId": "t", "processId": "46444" })
        );
        // Codex says it's stopped: off the list, its row ends with the output it had.
        let out = feed(
            &mut s,
            &[json!({ "id": req["id"], "result": { "terminated": true } })],
        );
        assert_eq!(out.events[0], AgentEvent::Background(vec![]));
        assert_eq!(
            out.events[1],
            AgentEvent::ToolFinished {
                id: "exec-1".into(),
                output: "ready on :5173\n".into(),
                ok: false
            }
        );
        assert!(s.commands.is_empty() && s.processes.is_empty());
        // Its completion, if Codex reports one after, finds nothing left to take off.
        let done = json!({"method":"item/completed","params":{"threadId":"t","turnId":"u","item":{"type":"commandExecution","id":"exec-1","command":"npm run dev","cwd":"/tmp","processId":"46444","status":"failed","commandActions":[],"aggregatedOutput":"ready on :5173\n","exitCode":143}}});
        assert!(
            !feed(&mut s, &[done])
                .events
                .iter()
                .any(|e| matches!(e, AgentEvent::Background(_)))
        );
        // One that had ended by then: Codex says so, and Trek says it couldn't.
        let mut s = session("t", false);
        s.processes.insert("exec-2".into(), "7".into());
        let stop = s.command(Command::StopTask {
            id: "exec-2".into(),
        });
        let out = feed(
            &mut s,
            &[json!({ "id": stop.send[0]["id"], "result": { "terminated": false } })],
        );
        assert!(
            matches!(&out.events[..], [AgentEvent::Notice(n)] if n.contains("couldn't stop")),
            "{:?}",
            out.events
        );
    }

    #[test]
    fn a_sub_agent_s_tool_calls_are_its_steps() {
        let mut s = session("t", false);
        s.agents.insert(
            "kid".into(),
            SubAgent {
                row: "kid".into(),
                runs: 1,
                tool_uses: 0,
                last: String::new(),
                done: false,
                model: None,
                turn: None,
                prompted: false,
            },
        );
        let out = feed(
            &mut s,
            &[
                json!({"method":"item/started","params":{"threadId":"kid","turnId":"k","item":{"type":"commandExecution","id":"e1","command":"ls","cwd":"/tmp","status":"inProgress","commandActions":[]}}}),
            ],
        );
        assert!(
            out.events.contains(&AgentEvent::TaskStep {
                task: "kid".into(),
                title: "Run command".into(),
                detail: "ls".into()
            }),
            "{:?}",
            out.events
        );
        // The sub-agent's commands aren't the session's: they never run in its background.
        assert!(s.commands.is_empty());
    }

    /// A sub-agent's own thread reads as its transcript (what it was told, its calls and their
    /// output, what it said), and a message for it steers its thread's turn, a stop interrupts it.
    #[test]
    fn a_sub_agent_s_thread_is_its_transcript_and_takes_a_message_and_a_stop() {
        let mut s = session("t", false);
        s.agents.insert(
            "kid".into(),
            SubAgent {
                row: "kid".into(),
                runs: 1,
                tool_uses: 0,
                last: String::new(),
                done: false,
                model: None,
                turn: None,
                prompted: false,
            },
        );
        let out = feed(
            &mut s,
            &[
                json!({"method":"turn/started","params":{"threadId":"kid","turn":{"id":"k1"}}}),
                json!({"method":"item/started","params":{"threadId":"kid","turnId":"k1","item":{"type":"userMessage","id":"u1","content":[{"type":"text","text":"Map the routes"}]}}}),
                json!({"method":"item/started","params":{"threadId":"kid","turnId":"k1","item":{"type":"commandExecution","id":"e1","command":"ls","cwd":"/tmp","status":"inProgress","commandActions":[]}}}),
                json!({"method":"item/completed","params":{"threadId":"kid","turnId":"k1","item":{"type":"commandExecution","id":"e1","command":"ls","cwd":"/tmp","status":"completed","exitCode":0,"aggregatedOutput":"src\n","commandActions":[]}}}),
                json!({"method":"item/completed","params":{"threadId":"kid","turnId":"k1","item":{"type":"agentMessage","id":"m1","text":"Two routes."}}}),
            ],
        );
        let log: Vec<&TaskEntry> = out
            .events
            .iter()
            .filter_map(|e| match e {
                AgentEvent::TaskLog { task, entry } if task == "kid" => Some(entry),
                _ => None,
            })
            .collect();
        assert_eq!(
            log,
            [
                &TaskEntry::Prompt("Map the routes".into()),
                &TaskEntry::Call {
                    id: "e1".into(),
                    title: "Run command".into(),
                    detail: "ls".into()
                },
                &TaskEntry::Result {
                    id: "e1".into(),
                    output: "src\n".into(),
                    ok: true
                },
                &TaskEntry::Text("Two routes.".into()),
            ]
        );
        let out = s.command(Command::MessageTask {
            id: "kid".into(),
            text: "Only the public ones".into(),
        });
        assert_eq!(out.send[0]["method"], "turn/steer");
        assert_eq!(out.send[0]["params"]["threadId"], "kid");
        assert_eq!(out.send[0]["params"]["expectedTurnId"], "k1");
        let out = s.command(Command::StopTask { id: "kid".into() });
        assert_eq!(out.send[0]["method"], "turn/interrupt");
        assert_eq!(out.send[0]["params"]["turnId"], "k1");
        // Its turn over, there's nothing to steer: it says so instead.
        feed(
            &mut s,
            &[
                json!({"method":"turn/completed","params":{"threadId":"kid","turn":{"id":"k1","status":"completed"}}}),
            ],
        );
        let out = s.command(Command::MessageTask {
            id: "kid".into(),
            text: "And?".into(),
        });
        assert!(out.send.is_empty());
        assert!(matches!(&out.events[..], [AgentEvent::Notice(_)]));
    }
}

/// Against the real Codex: a message sent mid-turn steers the running turn. Costs a few cents of
/// the user's plan, so it only runs on request:
/// `cargo test -p trek-agents codex_live -- --ignored --nocapture` (Codex must be signed in;
/// `TREK_LIVE_CODEX_ACCESS=full` runs it without Codex's sandbox).
#[cfg(test)]
mod live {
    use crate::{AgentEvent, Command, SessionConfig, start};
    use std::time::Duration;
    use trek_core::{AgentId, Effort, HandHolding};

    fn session() -> crate::SessionHandle {
        let cwd = std::env::temp_dir().join("trek-verify-e2e");
        std::fs::create_dir_all(&cwd).unwrap();
        start(SessionConfig {
            agent: AgentId::Codex,
            cwd,
            model: Some(
                std::env::var("TREK_LIVE_CODEX_MODEL").unwrap_or_else(|_| "gpt-5.6-luna".into()),
            ),
            effort: Effort::Low,
            // Codex's sandbox on Windows needs its own one-time setup; where that hasn't been done
            // every command fails before it starts ("setup refresh had errors"). `full` skips it.
            hand_holding: if std::env::var("TREK_LIVE_CODEX_ACCESS").as_deref() == Ok("full") {
                HandHolding::FullAccess
            } else {
                HandHolding::Auto
            },
            plan: false,
            read_only: false,
            resume: None,
            resume_at: None,
            fork: false,
            recap: None,
            fast: None,
            mcp_servers: vec![],
            instructions: None,
            read_dirs: vec![],
            claude_extra_tools: false,
            compact_claude_at: None,
            script: false,
            transcript: None,
            bot: None,
            ignore_project_config: false,
        })
    }

    #[test]
    #[ignore = "talks to the real Codex"]
    fn codex_live_goes_on_when_a_command_it_left_running_ends() {
        let session = session();
        let events = trek_core::runtime().block_on(async {
            let text = "Run `sleep 14; exit 3` with exec_command (yield_time_ms 1000) so that it \
                stays running in its session, and end your turn at once, without polling it, with \
                the word: started. I want to know the exit code once it is over.";
            let prompt = Command::Prompt {
                text: text.into(),
                images: vec![],
            };
            session.commands.send(prompt).await.unwrap();
            let mut seen = vec![];
            let deadline = tokio::time::Instant::now() + Duration::from_secs(90);
            while let Ok(ev) = tokio::time::timeout_at(deadline, session.events.recv()).await {
                println!("{ev:?}");
                let ev = ev.expect("open");
                if let AgentEvent::BackgroundWake(request) = &ev {
                    session
                        .commands
                        .send(Command::WakeBackground(*request))
                        .await
                        .unwrap();
                }
                seen.push(ev);
                let over = |e: &&AgentEvent| matches!(e, AgentEvent::TurnComplete { .. });
                if seen.iter().filter(over).count() == 2 {
                    break;
                }
            }
            let _ = session.commands.send(Command::Shutdown).await;
            seen
        });
        let woke = events.iter().position(|e| *e == AgentEvent::TurnBegan);
        let after = &events[woke.expect("a turn of its own")..];
        assert!(
            (after.iter()).any(|e| matches!(e, AgentEvent::TextDone(t) if t.contains('3'))),
            "it tells of the failure"
        );
    }

    #[test]
    #[ignore = "talks to the real Codex"]
    fn codex_live_steer_joins_the_running_turn() {
        let session = session();
        let events = trek_core::runtime().block_on(async {
            let prompt = |text: &str| Command::Prompt {
                text: text.into(),
                images: vec![],
            };
            session
                .commands
                .send(prompt(
                    "Run the shell command `sleep 6` and then reply with exactly the word: done",
                ))
                .await
                .unwrap();
            let mut seen = vec![];
            let mut steered = false;
            let deadline = tokio::time::Instant::now() + Duration::from_secs(180);
            loop {
                let ev = tokio::time::timeout_at(deadline, session.events.recv())
                    .await
                    .expect("in time")
                    .expect("open");
                println!("{ev:?}");
                // Once the command is running, steer.
                if !steered && matches!(ev, AgentEvent::ToolStarted { .. }) {
                    steered = true;
                    session
                        .commands
                        .send(prompt(
                            "After that, also add the word banana on its own line.",
                        ))
                        .await
                        .unwrap();
                }
                let done = matches!(
                    ev,
                    AgentEvent::TurnComplete { .. } | AgentEvent::Error(_) | AgentEvent::Exited
                );
                seen.push(ev);
                if done {
                    break;
                }
            }
            let _ = session.commands.send(Command::Shutdown).await;
            seen
        });
        assert!(
            events
                .iter()
                .any(|e| matches!(e, AgentEvent::ToolStarted { .. })),
            "the command ran"
        );
        let turns: Vec<&AgentEvent> = events
            .iter()
            .filter(|e| matches!(e, AgentEvent::TurnComplete { .. }))
            .collect();
        assert!(
            matches!(turns[..], [AgentEvent::TurnComplete { error: None, .. }]),
            "one turn, finished: {turns:?}"
        );
        let said: String = events
            .iter()
            .filter_map(|e| {
                if let AgentEvent::TextDone(t) = e {
                    Some(t.as_str())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            said.to_lowercase().contains("banana"),
            "the steer reached the running turn: {said}"
        );
    }
}
