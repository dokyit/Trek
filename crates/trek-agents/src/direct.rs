//! Direct providers (API keys and local servers): Trek's own agent loop. A model request and what
//! comes back (`openai_turn`, `anthropic_turn`), its failures told apart (`failure`), tool calls
//! made sense of however a model sent them (`repair`), the files a message names looked
//! for once the model says it's done (`asked`), and the tools themselves with their
//! HandHolding permission gates (`execute_tool`, `edit`, `search`, `web`, `executor`).

pub mod asked;
mod claude_model;
pub mod custom;
pub mod edit;
pub mod executor;
pub mod failure;
mod head_start;
pub mod mcp;
pub mod repair;
pub mod script;
pub mod search;
pub mod web;

use crate::rules::Ruling;
use crate::{AgentEvent, Billing, Command, Decision, SessionConfig, load_image};
use anyhow::{Context as _, Result, anyhow, bail};
use claude_model::{ClaudeModel, Thinking};
use executor::{ExecutorGone, LocalExecutor, Ran, ToolExecutor};
use failure::{FailureKind, RequestFailure};
use futures::StreamExt;
use head_start::HeadStart;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use trek_core::catalog::{DirectProvider, ModelCaps, ModelInfo, Wire, direct_provider};
use trek_core::permission_rules::{Call, PermissionRule, RuleKind};
use trek_core::settings::secrets;
use trek_core::store::INTERRUPTED;
use trek_core::{AgentId, Effort, HandHolding, TokenUsage, UsageCost};
use trek_i18n::{Said, said};

/// How a Direct session runs beyond its `SessionConfig`. Trek's own sessions use the defaults
/// (`run`); `trek-bench` sets the rest (`run_with`).
pub struct DirectOptions {
    /// The key to send. `None`: the provider's saved key, from the keychain.
    pub api_key: Option<Option<String>>,
    /// A provider that isn't in the catalog (any OpenAI- or Anthropic-compatible endpoint), in
    /// place of looking `SessionConfig::agent`'s id up.
    pub provider: Option<DirectProvider>,
    /// Where requests go, in place of the provider's own endpoint: the base URL for the OpenAI
    /// wire (`…/v1`), the API's root or its messages endpoint for Anthropic's.
    pub base_url: Option<String>,
    /// Where the tools run.
    pub executor: Arc<dyn ToolExecutor>,
    /// Where each `script` run keeps its JSONL log of calls (`None`: no log). The tool itself
    /// is on with `SessionConfig::script`.
    pub script_log_dir: Option<PathBuf>,
    /// Model requests one prompt may take before the answer is cut off.
    pub max_turns: u32,
    /// How long one `bash` command may run unless the model says otherwise (`None`: as long as it
    /// takes).
    pub command_timeout: Option<Duration>,
    /// No new model request, and no further tool call, after this: the one running finishes.
    pub deadline: Option<Instant>,
    /// The whole system prompt, in place of Trek's (`SessionConfig::instructions` still follow).
    pub system_prompt: Option<String>,
    pub observer: Option<Arc<dyn Observer>>,
    /// The model's context window in tokens, in place of what its provider's model list said
    /// (`ModelInfo::context`) or `catalog::context_window`'s guess.
    pub context_window: Option<u64>,
    /// Anthropic's message threads (the conversation held on the server between requests, so
    /// each request carries only what's new): `None` on Anthropic's own endpoint only,
    /// `Some(true)` on this endpoint too, `Some(false)` never.
    pub message_threads: Option<bool>,
    /// Open the connection to the provider as the session starts, ahead of the message
    /// (`head_start`): `None` for the hosted ones Trek knows, `Some(true)` whatever it is.
    pub connect_early: Option<bool>,
    /// Whose session it is: `SessionConfig::bot`, set from there as it starts.
    pub bot: Option<crate::BotSession>,
}

impl Default for DirectOptions {
    fn default() -> Self {
        DirectOptions {
            api_key: None,
            provider: None,
            base_url: None,
            executor: Arc::new(LocalExecutor),
            script_log_dir: None,
            // The real guards are `LoopGuard` and the report at the end: 30 cut off five of six real
            // sub-agents mid-work, with nothing to show for it.
            max_turns: 200,
            command_timeout: Some(Duration::from_secs(300)),
            deadline: None,
            system_prompt: None,
            observer: None,
            context_window: None,
            message_threads: None,
            connect_early: None,
            bot: None,
        }
    }
}

/// Why an answer to a prompt ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Stop {
    /// The model ended its turn.
    EndTurn,
    /// `DirectOptions::max_turns` requests were made.
    MaxTurns,
    /// `DirectOptions::deadline` passed.
    TimeLimit,
    /// The model kept making the same calls and getting the same results.
    Stuck,
    /// A request or the executor failed, or the turn was stopped.
    Error(String),
}

/// What a session did, told as it happens and in order (all from the session's own task), for a
/// benchmark's log. Every method does nothing unless implemented.
pub trait Observer: Send + Sync {
    /// Model request `n` (1-based, counted over the session) is about to be sent.
    fn request_start(&self, _n: u32) {}
    /// Request `n` ended: what it used and cost when the provider said (`None` for an `error`).
    fn request_end(
        &self,
        _n: u32,
        _usage: Option<&TokenUsage>,
        _cost: Option<UsageCost>,
        _elapsed: Duration,
        _error: Option<&str>,
    ) {
    }
    /// The model's text in one answer, when it wrote any.
    fn text(&self, _text: &str) {}
    /// The model called tool `name` with `args` (its JSON, or the raw text when it isn't).
    fn tool_call(&self, _name: &str, _args: &Value) {}
    /// That call's output, as the model is told it.
    fn tool_result(&self, _name: &str, _output: &str, _ok: bool) {}
    /// A `script` call's run (told before its `tool_result`): the calls it made, its output's
    /// size, how long it took.
    fn script_result(&self, _result: &trek_script::ScriptResult) {}
    /// The answer to a prompt ended, and why.
    fn stopped(&self, _why: &Stop) {}
}

/// The error for a failed request, by what can be done about it (`failure`): one worth waiting out
/// is sent again by the session, a usage limit with a far-off reset is said with
/// `AgentEvent::LimitReached`.
/// What a request that never reached the provider says: its host and what to check, rather than
/// reqwest's "error sending request for url (…)". `connect`: the connection itself failed or timed
/// out; anything else keeps reqwest's words.
fn unreachable(host: Option<&str>, connect: bool, raw: &str) -> Said {
    match host.filter(|_| connect) {
        Some(host) => said!("error-unreachable-host", host = host),
        None => said!("error-unreachable", why = raw),
    }
}

/// Whether the provider turned the key down: a 401, or a 400 or 403 that says it isn't valid.
fn key_refused(status: u16, message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    status == 401
        || matches!(status, 400 | 403)
            && lower.contains("api key")
            && ["invalid", "not valid", "incorrect"]
                .iter()
                .any(|w| lower.contains(w))
}

fn request_error(
    status: reqwest::StatusCode,
    headers: &reqwest::header::HeaderMap,
    message: String,
) -> anyhow::Error {
    let refused = key_refused(status.as_u16(), &message);
    let mut message = Said::from(message);
    if refused {
        // Where to put that right.
        message = message.and("\n\n", said!("error-key-refused"));
    }
    let mut failed = failure::classify_status(
        status.as_u16(),
        message.clone(),
        failure::retry_after(headers),
    );
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        let now = trek_core::store::now_ms();
        let limit = crate::limits::from_response(headers, message.into(), now);
        let far = limit
            .resets_at
            .is_some_and(|at| at.saturating_sub(now) > failure::MAX_RETRY_AFTER.as_millis() as i64);
        if far || failed.kind == FailureKind::Fatal {
            return crate::limits::LimitError(limit).into();
        }
        failed.limit = Some(limit);
    }
    failed.into()
}

/// Trek's prompt: short, because a weak model does worse with a long one and a strong one doesn't
/// need it. What moves results is in the tools and their errors; this says how to use them.
/// `environment` and `project` are read once, when the session starts, so the prefix stays the same
/// for the provider's cache.
fn system_prompt(
    cwd: &Path,
    read_only: bool,
    environment: &str,
    project: Option<&str>,
    instructions: Option<&str>,
) -> String {
    let mut p = format!(
        "You are Trek, an autonomous coding agent working in `{}`.\n\n\
         Use your tools to do the work rather than describing it: read what you need, make the change, run it, read the result. Answer a plain question plainly.\n\
         - Find things with grep, glob and list_dir rather than guessing at paths.\n\
         - Read a file before editing it. Keep edits small and in the file's own style.\n\
         - Each command runs in a new shell in this folder. A failed one ends with `[exit code N]`. When something fails, work out why before trying again, and don't repeat a call that didn't work.\n\
         - Long output is cut, with the whole of it saved to a file you can read or grep.\n\
         - Before you finish, check the result against each thing asked, on the cases named, not just one example; it mustn't need your scratch files. A change you can't undo (a database write, a deploy) is made once, then read back.\n\
         - Keep going until the request is done or you're truly blocked, then say briefly what you did.\n",
        cwd.display()
    );
    if read_only {
        p.push_str("\nThis session is read-only: look and report, but change nothing. bash runs only commands that just read (git status, git log, git diff, ls, cat, grep and the like).\n");
    }
    if !environment.is_empty() {
        p.push('\n');
        p.push_str(environment);
        p.push('\n');
    }
    if let Some(project) = project {
        p.push('\n');
        p.push_str(project);
        p.push('\n');
    }
    if let Some(extra) = instructions {
        p.push('\n');
        p.push_str(extra);
        p.push('\n');
    }
    p
}

/// The facts a model can't work out without spending a call on each: the date, the OS, the shell
/// it's writing commands for, the branch.
async fn environment(exec: &dyn ToolExecutor, cwd: &Path) -> String {
    let limit = Some(Duration::from_secs(3));
    let os = if exec.is_local() {
        match std::env::consts::OS {
            "macos" => "macOS".to_string(),
            "windows" => "Windows".to_string(),
            "linux" => "Linux".to_string(),
            other => other.to_string(),
        }
    } else {
        exec.exec("uname -s", cwd, limit)
            .await
            .ok()
            .filter(|r| r.success())
            .map(|r| r.stdout.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Linux".to_string())
    };
    let shell = if exec.is_local() && executor::runs_git_bash() {
        // MSYS turns an argument that looks like a path (`/PID`) into a Windows one on its way
        // to a Windows program, unless it's written with two slashes.
        "bash (Git Bash on Windows: forward slashes in paths, /dev/null not NUL, and a Windows program's /flag written //flag)"
    } else if exec.is_local() && cfg!(windows) {
        "cmd.exe (bash syntax won't work)"
    } else {
        "bash"
    };
    let mut out = format!(
        "Today's date: {}\nOS: {os}\nShell: {shell}",
        chrono::Local::now().format("%Y-%m-%d")
    );
    let branch = exec
        .exec("git rev-parse --abbrev-ref HEAD", cwd, limit)
        .await
        .ok()
        .filter(|r| r.success())
        .map(|r| r.stdout.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(branch) = branch {
        out.push_str(&format!("\nGit branch: {branch}"));
    }
    out
}

/// The project's own instructions for agents: `AGENTS.md`, else `CLAUDE.md`, in the folder and in
/// each one up to the repository's root, outermost first.
async fn project_instructions(exec: &dyn ToolExecutor, cwd: &Path) -> Option<String> {
    const EACH: usize = 16_000;
    let root = exec
        .exec(
            "git rev-parse --show-toplevel",
            cwd,
            Some(Duration::from_secs(3)),
        )
        .await
        .ok()
        .filter(|r| r.success())
        .map(|r| PathBuf::from(r.stdout.trim()));
    let mut dirs = vec![cwd.to_path_buf()];
    if let Some(root) = &root {
        let mut upward = Vec::new();
        let mut at = Some(cwd);
        let mut reached = false;
        while let Some(dir) = at {
            upward.push(dir.to_path_buf());
            if dir == root {
                reached = true;
                break;
            }
            at = dir.parent();
        }
        if reached {
            dirs = upward;
            dirs.reverse();
        }
    }
    let mut found = Vec::new();
    for dir in &dirs {
        for name in ["AGENTS.md", "CLAUDE.md"] {
            let path = dir.join(name);
            let Ok(Some(bytes)) = exec.read(&path).await else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes);
            if text.trim().is_empty() {
                continue;
            }
            found.push(format!(
                "Project instructions from {}:\n{}",
                path.display(),
                clip_chars(text.trim(), EACH)
            ));
            break;
        }
    }
    (!found.is_empty()).then(|| found.join("\n\n"))
}

static ID_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// An id no other call makes, in this process or another: the time, the process and a count. (The
/// count alone starts at 0 in every process, so two processes making one in the same millisecond
/// made the same: under nextest, where each test is a process, two tests shared a working folder
/// named by it and the first to finish deleted it from under the other.)
fn next_id() -> String {
    let c = ID_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{}_{}_{c}", trek_core::store::now_ms(), std::process::id())
}

/// The tools a session offers: what a read-only session can't use isn't on offer, and `web_fetch`
/// is only for sessions on this machine (a benchmark's sandbox has no business on the web through
/// a side door). Then `script`, when it's on (see `script`).
fn tool_defs(script: bool, local: bool, read_only: bool) -> Vec<Value> {
    let mut tools: Vec<Value> = direct_tools()
        .into_iter()
        .filter(|t| {
            let name = t["function"]["name"].as_str().unwrap_or_default();
            match name {
                "write_file" | "edit_file" => !read_only,
                "web_fetch" => local,
                _ => true,
            }
        })
        .collect();
    if script && !read_only {
        tools.push(script::tool_def());
    }
    tools
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": name,
            "description": description,
            "parameters": {
                "type": "object",
                "properties": properties,
                "required": required
            }
        }
    })
}

fn direct_tools() -> Vec<Value> {
    vec![
        tool(
            "bash",
            "Run a shell command in the project folder and get its output. Each call is a new shell: cd doesn't carry over. A failed command ends with [exit code N]. Commands stop after 300 seconds unless timeout_s says otherwise.",
            json!({
                "command": { "type": "string", "description": "The command line to run." },
                "timeout_s": { "type": "integer", "description": "Seconds it may run, up to 3600. Set it for long builds and test runs." },
                "background": { "type": "boolean", "description": "Start it and return at once, with where its output goes. For servers and watchers." }
            }),
            &["command"],
        ),
        tool(
            "read_file",
            "Read a text file, with line numbers. Up to 2000 lines at a time: the end says how to read on.",
            json!({
                "path": { "type": "string", "description": "The file, relative to the project folder or absolute." },
                "start_line": { "type": "integer", "description": "First line to read, from 1." },
                "end_line": { "type": "integer", "description": "Last line to read." }
            }),
            &["path"],
        ),
        tool(
            "write_file",
            "Create a file, or replace all of one. For a change to an existing file, use edit_file.",
            json!({
                "path": { "type": "string", "description": "The file to write." },
                "content": { "type": "string", "description": "All of its new text." }
            }),
            &["path", "content"],
        ),
        tool(
            "edit_file",
            "Replace text in a file. old_str must match one place, so include enough lines to pick it out. The result shows the lines around the change.",
            json!({
                "path": { "type": "string", "description": "The file to edit." },
                "old_str": { "type": "string", "description": "The text to replace, copied from the file without line numbers." },
                "new_str": { "type": "string", "description": "What to put there." },
                "replace_all": { "type": "boolean", "description": "Replace every place old_str matches." }
            }),
            &["path", "old_str", "new_str"],
        ),
        tool(
            "grep",
            "Search file contents with a regular expression. Returns path:line:text, skipping what git ignores.",
            json!({
                "pattern": { "type": "string", "description": "The regular expression." },
                "path": { "type": "string", "description": "Folder or file to search. Default: the project folder." },
                "glob": { "type": "string", "description": "Only files matching this, such as *.rs." },
                "case_insensitive": { "type": "boolean" }
            }),
            &["pattern"],
        ),
        tool(
            "glob",
            "Find files by name, most recently changed first, skipping what git ignores.",
            json!({
                "pattern": { "type": "string", "description": "A pattern such as *.rs or src/**/*.ts." },
                "path": { "type": "string", "description": "Folder to search. Default: the project folder." }
            }),
            &["pattern"],
        ),
        tool(
            "list_dir",
            "List what's in a folder, folders first.",
            json!({
                "path": { "type": "string", "description": "The folder. Default: the project folder." }
            }),
            &[],
        ),
        tool(
            "web_fetch",
            "Get a web page or text file as text, for documentation and the like.",
            json!({
                "url": { "type": "string", "description": "The http or https address." }
            }),
            &["url"],
        ),
    ]
}

/// The two tools every MCP server's tools are reached through, so dozens of schemas don't ride
/// along on every request.
fn mcp_tools() -> Vec<Value> {
    vec![
        tool(
            "mcp_list",
            "List the tools on the MCP servers, or with server set, what each of that server's tools does and takes.",
            json!({
                "server": { "type": "string", "description": "A server's name. Leave out to list them all." }
            }),
            &[],
        ),
        tool(
            "mcp_call",
            "Run a tool on an MCP server.",
            json!({
                "server": { "type": "string", "description": "The server's name." },
                "tool": { "type": "string", "description": "The tool's name." },
                "arguments": { "type": "object", "description": "What the tool takes." }
            }),
            &["server", "tool"],
        ),
    ]
}

/// The thread's transcript, for a session that has earlier context to look back on: one that
/// started from a recap, or went on in a fresh context (`Trail::orientation`). They read the
/// log Trek keeps (`trek_core::session_log`).
fn transcript_tools() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": "transcript_search",
                "description": "Search this thread's whole transcript (earlier messages, tool calls, full results) for lines matching query. Returns the latest matches with line numbers.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Words all on one line (any case), or a regex with regex true." },
                        "regex": { "type": "boolean" },
                        "context": { "type": "integer", "description": "Lines around each match (default 2)." }
                    },
                    "required": ["query"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "transcript_read",
                "description": "Read transcript lines by number. Without start, the latest.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "start": { "type": "integer" },
                        "end": { "type": "integer" }
                    }
                }
            }
        }),
    ]
}

/// A transcript tool's call, run on the log at `path`: its output, and whether it worked.
async fn transcript_tool(name: &str, args_json: &str, path: &Path) -> (String, bool) {
    let args: Value = serde_json::from_str(args_json).unwrap_or(Value::Null);
    let path = path.to_path_buf();
    let name = name.to_string();
    let ran = tokio::task::spawn_blocking(move || match name.as_str() {
        "transcript_search" => trek_core::session_log::Query::from_args(&args)
            .and_then(|q| trek_core::session_log::search(&path, &q, false)),
        _ => {
            let n = |k: &str| args[k].as_u64().map(|v| v as usize);
            trek_core::session_log::read(&path, n("start"), n("end"), false)
        }
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    match ran {
        Ok(out) => (out, true),
        Err(e) => (e, false),
    }
}

/// Past this share of the model's context window, the next request starts a fresh context.
const CONTINUE_AT: f64 = 0.85;

/// How many tokens the context holds when the loop goes on in a fresh one: `CONTINUE_AT` of
/// `window`, or, for a Claude model held to an auto-compact window, where that compacts
/// (`compacts_at`).
fn continue_at(window: u64, compacts_at: Option<u64>) -> f64 {
    compacts_at.map_or(CONTINUE_AT * window as f64, |at| at as f64)
}

/// What a fresh context's first user message says when it starts mid-answer.
const CONTINUE_MESSAGE: &str = "Your context was full, so it was started fresh: the system prompt says where things stand. Carry on with the current request from there.";

/// Roughly how many tokens `text` and `values` take together: a quarter of their characters, an
/// image's data counted as a picture's worth (about 1,500 tokens) rather than as text. An empty
/// `text` counts nothing. They're read where they are: the context check runs before every
/// request, and copying the history and the tools into one `Value` only to count them was work
/// thrown away.
fn estimate_tokens_of(text: &str, values: &[Value]) -> u64 {
    ((text_chars(text) + values.iter().map(estimate_chars).sum::<usize>()) / 4) as u64
}

fn text_chars(s: &str) -> usize {
    if s.len() > 6_000 && (s.starts_with("data:image") || !s.contains(' ')) {
        6_000
    } else {
        s.len()
    }
}

fn estimate_chars(v: &Value) -> usize {
    match v {
        Value::String(s) => text_chars(s),
        Value::Array(a) => a.iter().map(estimate_chars).sum(),
        Value::Object(o) => o.iter().map(|(k, v)| k.len() + estimate_chars(v)).sum(),
        other => other.to_string().len(),
    }
}

/// What a session has been doing, to tell a fresh context where things stand.
#[derive(Debug, Default)]
struct Trail {
    /// The session's first message (past any recap) and the one being answered.
    first: Option<String>,
    prompt: String,
    /// The latest tool calls in this answer: the call, whether it worked, its output.
    steps: VecDeque<(String, bool, String)>,
    /// The model's latest words.
    said: String,
    /// How many times the session started a fresh context.
    fresh: u32,
}

impl Trail {
    const STEPS: usize = 10;

    fn prompt(&mut self, text: &str) {
        let text = text.rsplit("</recap>").next().unwrap_or(text).trim();
        if self.first.is_none() {
            self.first = Some(text.to_string());
        }
        self.prompt = text.to_string();
        self.steps.clear();
    }

    /// A message that reached the model part way through an answer.
    fn steer(&mut self, text: &str) {
        self.prompt
            .push_str(&format!("\n\nThe user then added:\n{}", text.trim()));
    }

    fn step(&mut self, name: &str, args: &str, ok: bool, output: &str) {
        let (_, detail) = tool_display(name, args);
        self.steps.push_back((
            format!(
                "{name} {}",
                clip_chars(detail.lines().next().unwrap_or_default(), 160)
            ),
            ok,
            output.to_string(),
        ));
        while self.steps.len() > Self::STEPS {
            self.steps.pop_front();
        }
    }

    /// The orientation a fresh context gets in its system prompt: where the transcript is (and
    /// how to search it), the session's first message, the current request, the model's own notes
    /// when it managed to write them, what was done lately and its last words.
    fn orientation(&self, transcript: Option<&Path>, notes: Option<&str>) -> String {
        let mut out = format!(
            "<fresh-context>\nYour context window filled up, so this session went on in a fresh one{}. ",
            if self.fresh > 1 {
                format!(" ({} times now)", self.fresh)
            } else {
                String::new()
            }
        );
        match transcript {
            Some(path) => {
                let lines = std::fs::read(path)
                    .map(|b| b.iter().filter(|c| **c == b'\n').count() as u64)
                    .unwrap_or(0);
                out.push_str(&trek_core::session_log::retrieval(path, lines, None));
            }
            None => out.push_str(
                "Nothing from before is kept where you can search it: work from this, the files and your tools.",
            ),
        }
        let first = self.first.as_deref().unwrap_or_default();
        if !first.is_empty() && first != self.prompt {
            out.push_str(&format!(
                "\n\nThe session's first message:\n{}",
                clip_chars(first, 1_500)
            ));
        }
        if !self.prompt.is_empty() {
            out.push_str(&format!(
                "\n\nThe request you're answering:\n{}",
                // Whole, or near enough: a brief cut off half way sends the work off in the wrong
                // direction, and real ones run to a few thousand characters.
                clip_chars(&self.prompt, 12_000)
            ));
        }
        if let Some(notes) = notes {
            out.push_str(&format!(
                "\n\nThe notes you wrote for yourself just now:\n{notes}"
            ));
        }
        if !self.steps.is_empty() {
            // Cut short without a word, an output reads as all there was: a model once took a
            // file's first line for the file and re-read everything.
            out.push_str(
                "\n\nYour latest tool calls in it, oldest first, with the start of each output only (one ending in … went on: what isn't shown may still be in it):",
            );
            let n = self.steps.len();
            for (i, (call, ok, output)) in self.steps.iter().enumerate() {
                let shown = if i + 2 >= n {
                    clip_chars(output.trim(), 1_200)
                } else {
                    clip_chars(output.trim().lines().next().unwrap_or_default(), 160)
                };
                out.push_str(&format!(
                    "\n- {call} ({}): {shown}",
                    if *ok { "ok" } else { "failed" }
                ));
            }
        }
        if !self.said.trim().is_empty() {
            out.push_str(&format!(
                "\n\nYour last words:\n{}",
                clip_chars(self.said.trim(), 1_000)
            ));
        }
        out.push_str("\n</fresh-context>");
        out
    }
}

/// `s` cut to about `max` bytes (at a character boundary), with " …" when it was cut.
/// `said` without its full stop; past `max` characters, only its words, cut.
fn said_within(said: &Said, max: usize) -> Said {
    let bare = said.trim_end_matches('.');
    if bare.len() == said.len() && bare.chars().count() <= max {
        said.clone()
    } else {
        clip_chars(bare, max).into()
    }
}

fn clip_chars(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{} …", &s[..end])
}

#[derive(Debug, Clone, Default)]
pub struct AccumulatedToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

#[derive(Debug, Clone)]
pub struct TurnResponse {
    pub text: String,
    pub content: Option<Value>,
    /// OpenRouter's `reasoning_details` parts, kept to echo back with the next request: some
    /// providers route a turn through a model that wants its own thinking returned.
    pub reasoning_details: Vec<Value>,
    /// Reasoning as plain text, and the field it came in, for a provider that sends no details
    /// and wants it back on a tool call (DeepSeek's `reasoning_content`).
    pub reasoning: Option<(&'static str, String)>,
    /// Why the answer ended, as the provider said (`stop`, `tool_calls`, `length`). `length` is
    /// the same for Anthropic's `max_tokens`.
    pub finish: Option<String>,
    pub tool_calls: Vec<AccumulatedToolCall>,
    /// What the request used and cost, when the provider said (also sent as `AgentEvent::Usage`).
    pub usage: Option<(TokenUsage, Option<UsageCost>)>,
}

const ANTHROPIC_MESSAGES_URL: &str = "https://api.anthropic.com/v1/messages";

pub async fn run(
    config: SessionConfig,
    commands: async_channel::Receiver<Command>,
    events: async_channel::Sender<AgentEvent>,
) -> Result<()> {
    run_with(config, DirectOptions::default(), commands, events).await
}

/// `run`, with what `options` set: a key given rather than read from the keychain, another
/// endpoint, the tools run elsewhere, and so on.
pub async fn run_with(
    config: SessionConfig,
    options: DirectOptions,
    commands: async_channel::Receiver<Command>,
    events: async_channel::Sender<AgentEvent>,
) -> Result<()> {
    let AgentId::Direct(provider_id) = &config.agent else {
        unreachable!()
    };
    let provider = match options.provider {
        Some(p) => p,
        None => match direct_provider(provider_id) {
            Some(p) => *p,
            None if trek_core::custom_endpoint::is_custom_id(provider_id) => {
                bail!(said!("error-endpoint-removed"))
            }
            None => bail!("unknown provider {provider_id}"),
        },
    };
    let key = match &options.api_key {
        Some(given) => given.clone(),
        // Read quietly: a key an earlier copy of Trek saved is locked, and the way to it is
        // Settings (which says what macOS will ask), never a password prompt in the middle of
        // a send.
        None => match secrets::api_key_lookup(&provider.key_account()) {
            trek_core::keychain::Lookup::Found(k) => Some(k),
            trek_core::keychain::Lookup::Locked if !provider.local => {
                bail!(said!("error-key-locked", provider = provider.name))
            }
            _ => None,
        },
    };
    if provider.needs_key() && key.is_none() {
        bail!(said!("error-no-key", provider = provider.name));
    }
    let url = endpoint(&provider, options.base_url.as_deref());
    session(config, &provider, &url, key, options, commands, events).await
}

/// Where `provider`'s requests go: the messages endpoint for Anthropic, the base URL for the
/// OpenAI wire. `base_url` replaces the provider's; for Anthropic it may be the API's root
/// (`/v1/messages` is added) or the messages endpoint itself.
pub fn endpoint(provider: &DirectProvider, base_url: Option<&str>) -> String {
    let Some(base) = base_url.map(|b| b.trim_end_matches('/')) else {
        return match provider.wire {
            Wire::Anthropic => ANTHROPIC_MESSAGES_URL.to_string(),
            _ => provider.url(),
        };
    };
    match provider.wire {
        Wire::Anthropic if base.ends_with("/messages") => base.to_string(),
        Wire::Anthropic if base.ends_with("/v1") => format!("{base}/messages"),
        Wire::Anthropic => format!("{base}/v1/messages"),
        _ => base.to_string(),
    }
}

/// What Trek knows about the model in use: its window and what it can take, from the provider's
/// model list (kept on disk by the app, fetched here when a session starts without one, as
/// `trek-bench` does), else the catalog's guess by its name. Asked before every request, so the
/// answer is kept until the model changes or the list is fetched again.
#[derive(Default)]
struct ModelFacts {
    known: Option<(
        String,
        Option<std::time::SystemTime>,
        u64,
        Option<ModelCaps>,
    )>,
    fetched: Vec<ModelInfo>,
}

impl ModelFacts {
    fn of(
        &mut self,
        provider_id: &str,
        window: Option<u64>,
        model: &str,
    ) -> (u64, Option<ModelCaps>) {
        let stamp = cached_direct_models_stamp(provider_id);
        if let Some((m, s, w, caps)) = &self.known {
            if m == model && *s == stamp {
                return (*w, caps.clone());
            }
        }
        let listed = if self.fetched.is_empty() {
            cached_direct_models(provider_id)
                .into_iter()
                .find(|m| m.id == model)
        } else {
            self.fetched.iter().find(|m| m.id == model).cloned()
        };
        let context = listed.as_ref().and_then(|m| m.context);
        let caps = listed.and_then(|m| m.caps);
        let window = window
            .or(context)
            .unwrap_or_else(|| trek_core::catalog::context_window(model));
        self.known = Some((model.to_string(), stamp, window, caps.clone()));
        (window, caps)
    }
}

/// What goes into one model request.
struct TurnRequest<'a> {
    client: &'a reqwest::Client,
    agent: &'a AgentId,
    provider: &'a DirectProvider,
    url: &'a str,
    key: Option<&'a str>,
    model: &'a str,
    effort: Effort,
    system: &'a str,
    history: &'a [Value],
    tools: &'a [Value],
    /// An answer in words only: the model is told it can't call anything (the tools stay in the
    /// request: providers refuse a history of tool calls with none declared).
    no_tools: bool,
    /// Most tokens the answer may use, when known.
    max_output: Option<u64>,
    caps: Option<&'a ModelCaps>,
    session_id: &'a str,
}

/// Sends `req`. Text it had streamed before failing is left in `partial`.
#[allow(clippy::too_many_arguments)]
async fn send_turn(
    req: &TurnRequest<'_>,
    thread: &mut Thread,
    quirks: &mut Quirks,
    partial: &mut String,
    events: &async_channel::Sender<AgentEvent>,
    commands: &async_channel::Receiver<Command>,
    kept: &mut VecDeque<Command>,
    shutdown: &mut bool,
) -> Result<TurnResponse> {
    match req.provider.wire {
        Wire::Anthropic => {
            let threaded = !thread.off;
            let answer =
                anthropic_turn(req, thread, partial, events, commands, kept, shutdown).await;
            // On a thread the API may leave out the model that would have taken over. Asked once
            // more with the whole conversation, unless some of the answer is on screen.
            let alone = threaded
                && partial.trim().is_empty()
                && answer.as_ref().is_err_and(|e| {
                    e.downcast_ref::<RequestFailure>()
                        .is_some_and(|f| f.kind == FailureKind::Declined)
                })
                && thread.passed_over;
            if !alone {
                return answer;
            }
            let mut whole = thread.aside();
            let answer =
                anthropic_turn(req, &mut whole, partial, events, commands, kept, shutdown).await;
            thread.answered = whole.answered;
            thread.drop_unbound |= whole.drop_unbound;
            answer
        }
        _ => openai_turn(req, quirks, partial, events, commands, kept, shutdown).await,
    }
}

/// Past this share of the window, old tool output is cut down to make room (`elide_old_outputs`).
const ELIDE_AT: f64 = 0.6;
/// What's kept whole by that: the latest outputs, up to this share of the window.
const ELIDE_KEEPS: f64 = 0.3;
/// A context smaller than this isn't worth a request to summarize.
const SUMMARY_MIN_WINDOW: u64 = 32_000;
/// How long a run of the same answer may be cut by the output limit before giving up on it.
const MAX_CUT_OFFS: u32 = 3;

const SUMMARY_PROMPT: &str = "Your context is nearly full and is about to be cleared. Write the notes you'll need to carry on without it. Don't call any tools. Cover the goal and any constraints the user gave; what is done, and which files changed; what you found out that the files won't show; what you were in the middle of and the exact next steps. Be specific: paths, names, commands, error messages. At most 400 words.";
/// Ends notes the output limit cut off.
const NOTES_CUT: &str = "\n\n(These notes were cut off here.)";
const CUT_OFF_PROMPT: &str = "Your answer was cut off by the output limit. Continue from exactly where it stopped, without repeating anything.";
const NUDGE_PROMPT: &str = "You ended your turn without calling a tool, but your last words say there's more to do. If there is, call the tool now. If the work is finished, say so in a sentence.";
const REPORT_PROMPT: &str = "You've reached the limit of tool rounds for this answer. Don't call any more tools. Say briefly what you finished, what's left, and anything the user should know.";
const STUCK_PROMPT: &str = "You've been repeating the same calls with the same results, so the tools are stopped for this answer. Don't call any more. Say briefly what you tried, what's blocking you, and what you'd need to get past it.";

/// A session with `provider`, its requests sent to `url` (the messages endpoint for Anthropic,
/// the base URL for the OpenAI wire).
async fn session(
    mut config: SessionConfig,
    provider: &DirectProvider,
    url: &str,
    key: Option<String>,
    mut options: DirectOptions,
    commands: async_channel::Receiver<Command>,
    events: async_channel::Sender<AgentEvent>,
) -> Result<()> {
    options.bot = config.bot.clone();
    let observer = options.observer.clone();
    let observe = |f: &dyn Fn(&dyn Observer)| {
        if let Some(o) = &observer {
            f(o.as_ref());
        }
    };
    let past_deadline = || options.deadline.is_some_and(|d| Instant::now() >= d);
    let local = options.executor.is_local();
    let mut tools = tool_defs(config.script, local, config.read_only);
    let hub = mcp::McpHub::new(config.mcp_servers.clone());
    if !hub.is_empty() {
        tools.extend(mcp_tools());
    }
    // A session with earlier context to look back on searches the thread's transcript.
    let mut searchable = false;
    if config.recap.is_some() && config.transcript.is_some() {
        tools.extend(transcript_tools());
        searchable = true;
    }
    let mut requests = 0u32;
    let mut model = config
        .model
        .clone()
        .ok_or_else(|| anyhow!(said!("error-no-model")))?;
    let mut effort = config.effort;
    let mut hand_holding = config.hand_holding;
    let mut allowed_for_session = HashSet::new();
    // A custom endpoint's address is the user's: a redirect isn't followed, so a key goes where it was given.
    let client = if provider.is_custom() {
        custom::client(None)
    } else {
        reqwest::Client::new()
    };
    let mut head_start = HeadStart::new(provider, url, options.connect_early);
    // With the message here already, its own request opens the connection.
    let typing = commands.is_empty();
    if typing && !provider.local {
        head_start.begin(&client, url, &model, || None);
    }
    // Keeps one conversation on one upstream where the router can: its prompt cache is there.
    let session_id = format!("trek-{}", next_id());
    events
        .send(AgentEvent::Started {
            native_id: config.resume.clone().unwrap_or_default(),
            model: Some(model.clone()),
        })
        .await?;
    events
        .send(AgentEvent::Billing(if provider.local {
            Billing::Local
        } else {
            Billing::Metered
        }))
        .await?;

    let mut facts = ModelFacts::default();
    // No list on disk (`trek-bench`, on a machine that never ran the app): OpenRouter says for free.
    if provider.id == "openrouter"
        && url == provider.base_url
        && !trek_core::paths::isolated()
        && cached_direct_models(provider.id).is_empty()
    {
        facts.fetched = direct_provider_models(provider.id, key.clone())
            .await
            .unwrap_or_default();
        cache_direct_models(provider.id, &facts.fetched);
    }

    let base_system = match &options.system_prompt {
        Some(own) => {
            let mut p = own.clone();
            if let Some(extra) = &config.instructions {
                p.push_str("\n\n");
                p.push_str(extra);
                p.push('\n');
            }
            p
        }
        None => {
            let exec = options.executor.as_ref();
            let (environment, project) = tokio::join!(
                environment(exec, &config.cwd),
                project_instructions(exec, &config.cwd)
            );
            let mut prompt = system_prompt(
                &config.cwd,
                config.read_only,
                &environment,
                project.as_deref(),
                config.instructions.as_deref(),
            );
            if !hub.is_empty() {
                prompt.push_str(&format!(
                    "\nMore tools are on these MCP servers: {}. mcp_list says what each has, and mcp_call runs one.\n",
                    hub.names().join(", ")
                ));
            }
            prompt
        }
    };
    let mut system = base_system.clone();
    let mut history: Vec<Value> = Vec::new();
    let mut thread = Thread {
        off: match options.message_threads {
            Some(on) => !on,
            None => url != ANTHROPIC_MESSAGES_URL,
        } || std::env::var_os("TREK_NO_MESSAGE_THREADS").is_some(),
        ..Thread::default()
    };
    let mut quirks = Quirks::default();
    let mut quirks_model = model.clone();
    // The first message's request as far as it's known: the system prompt and the tools, with a
    // stop in the message's place and one token of an answer.
    macro_rules! first_request {
        () => {
            || {
                let nothing_yet = [json!({ "role": "user", "content": "." })];
                let (_, caps) = facts.of(provider.id, options.context_window, &model);
                let mut body = openai_body(
                    &TurnRequest {
                        client: &client,
                        agent: &config.agent,
                        provider,
                        url,
                        key: None,
                        model: &model,
                        effort,
                        system: &system,
                        history: &nothing_yet,
                        tools: &tools,
                        no_tools: false,
                        max_output: Some(1),
                        caps: caps.as_ref(),
                        session_id: &session_id,
                    },
                    &quirks,
                );
                body["stream"] = json!(false);
                body.as_object_mut()?.remove("stream_options");
                Some(body)
            }
        };
    }
    if typing && provider.local {
        head_start.begin(&client, url, &model, first_request!());
    }
    let mut kept = VecDeque::new();
    let mut shutdown = false;
    // Process groups of commands the model left running: ended with the session.
    let mut background = BackgroundGroups {
        groups: Vec::new(),
        held: Vec::new(),
        left: false,
        unnamed: false,
        declined: false,
        local,
    };
    // How full the context is: tokens in it at the last usage report, and `history`'s length
    // then (what came after is estimated).
    let mut used: Option<(u64, usize)> = None;
    // Where the model compacts, as last reported (`AgentEvent::CompactsAt`).
    let mut told_compacts_at: Option<Option<u64>> = None;
    // The messages a safety check stopped with no answer since, and what was done for each, as
    // places in `history`: while they're in it, later requests may be stopped for them too.
    let mut declined: Vec<std::ops::Range<usize>> = Vec::new();
    // The model that was asked then: another one isn't told of it, so it can answer.
    let mut declined_model = String::new();
    let mut trail = Trail::default();
    // The files the request under way names that weren't there yet, looked for when the model
    // says it's done.
    // Planning or reading only, nothing is to be made.
    let mut plan = config.plan;
    let mut asked = asked::Request::default();
    let mut cut_short = false;

    loop {
        let cmd = match kept.pop_front() {
            Some(cmd) => cmd,
            None => match commands.recv().await {
                Ok(cmd) => cmd,
                Err(_) => break,
            },
        };
        match cmd {
            Command::Prompt { text, images } => {
                // What's said from here on is only in `history`.
                crate::session_reopens(false);
                let mut next = Some((text, images));
                let mut error = None;
                while let Some((text, images)) = next.take() {
                    let (_, caps) = facts.of(provider.id, options.context_window, &model);
                    // Asked to compact: the model's notes and a fresh context, with no message of
                    // the user's to answer after.
                    let compacting = text.trim() == "/compact" && images.is_empty();
                    if compacting && history.is_empty() {
                        events
                            .send(AgentEvent::Notice(said!("notice-nothing-to-compact")))
                            .await?;
                        observe(&|o| o.stopped(&Stop::EndTurn));
                        continue;
                    }
                    // Where this message starts in `history`: a request refused outright takes it
                    // back out, so the next message doesn't carry one that can never be sent.
                    if !declined.is_empty() && declined_model != model {
                        // The last one first: the places of those before it stay as they are.
                        for turn in declined.drain(..).rev() {
                            forget_declined(&mut history, turn.start);
                        }
                        used = None;
                    }
                    let mut turn_start = history.len();
                    if !compacting {
                        let (message, skipped) =
                            user_message(provider.wire, &text, &images, caps.as_ref());
                        for e in skipped {
                            events
                                .send(AgentEvent::Notice(said!("notice-image-left-out", why = e)))
                                .await?;
                        }
                        history.push(message);
                        trail.prompt(&text);
                        // "Continue" after a Stop or a failure still wants what was asked for then.
                        if !(cut_short && asked::picks_up(&text)) {
                            let exec = options.executor.as_ref();
                            asked = asked::Request::of(&text, exec, &config.cwd).await;
                        }
                    }

                    // Multi-turn agent loop for tool calls
                    let mut turn_count = 0;
                    let mut turn_error = None;
                    let mut why = None;
                    let mut guard = LoopGuard::default();
                    // Empty answers in a row: what's been tried, the lower effort the next
                    // request goes at, and where the nudge to answer sits in `history`.
                    let mut ladder = EmptyLadder::default();
                    let mut lowered: Option<Effort> = None;
                    let mut empty_nudge: Option<usize> = None;
                    let mut cut_offs = 0u32;
                    let mut nudged = false;
                    // The files named were looked for, once per answer.
                    let mut checked = config.read_only;
                    let mut overflowed = false;
                    let mut force_fresh = compacting;
                    let mut notes_bare = false;
                    let mut refused_history = false;
                    let mut whole_output = false;
                    while turn_count < options.max_turns {
                        if past_deadline() {
                            why = Some(Stop::TimeLimit);
                            break;
                        }
                        // What one model turned out not to take says nothing about the next.
                        if quirks_model != model {
                            quirks.forget_model();
                            quirks_model.clone_from(&model);
                        }
                        let (window, caps) = facts.of(provider.id, options.context_window, &model);
                        // A Claude model compacts where the user's setting says, as Claude Code
                        // does: its window counts as no larger, and going on afresh comes at the
                        // same distance below it.
                        let capped = crate::claude_window(
                            provider.id,
                            &model,
                            window,
                            config.compact_claude_at,
                        );
                        let compacts_at = (capped < window)
                            .then(|| capped.saturating_sub(crate::CLAUDE_COMPACT_RESERVE));
                        // (An answer may still run past there: `full` is all it has.)
                        let full = window;
                        let window = capped;
                        if told_compacts_at != Some(compacts_at) {
                            told_compacts_at = Some(compacts_at);
                            events.send(AgentEvent::CompactsAt(compacts_at)).await?;
                        }
                        let estimate_now =
                            |history: &[Value], tools: &[Value], system: &str, used| match used {
                                Some((tokens, at)) if at <= history.len() => {
                                    tokens + estimate_tokens_of("", &history[at..])
                                }
                                _ => {
                                    estimate_tokens_of(system, tools)
                                        + estimate_tokens_of("", history)
                                }
                            };
                        let mut estimate = estimate_now(&history, &tools, &system, used);
                        // First make room cheaply, by cutting down old tool output.
                        if estimate as f64 > ELIDE_AT * window as f64
                            && elide_old_outputs(&mut history, window, &model)
                        {
                            used = None;
                            estimate = estimate_now(&history, &tools, &system, used);
                        }
                        // Near the context window's end: go on in a fresh context, oriented by the
                        // model's own notes and the trail, with the transcript to search for
                        // anything exact.
                        // Only when going on afresh frees room: a fresh context still holds the
                        // system prompt, the tools and an orientation (about 2,000 tokens).
                        let fresh_floor = estimate_tokens_of(&base_system, &tools) + 2_000;
                        if force_fresh
                            || (history.len() > 1
                                && estimate as f64 > continue_at(window, compacts_at)
                                && fresh_floor < window / 2)
                        {
                            let mut notes = None;
                            let mut notes_failed = None;
                            if (compacting || (!force_fresh && window >= SUMMARY_MIN_WINDOW))
                                && estimate < window
                                && !past_deadline()
                            {
                                let mut asked = history.clone();
                                asked.push(json!({ "role": "user", "content": SUMMARY_PROMPT }));
                                requests += 1;
                                let n = requests;
                                observe(&|o| o.request_start(n));
                                let sent = Instant::now();
                                // Not for the screen: it's the model talking to itself.
                                let (sink, unseen) = async_channel::unbounded();
                                let mut own_thread = thread.aside();
                                let mut partial = String::new();
                                // Claude's cache of the conversation, nearly a whole window of it,
                                // answers only a request with the same effort and tool choice: the
                                // tools are taken away only if it called one instead of writing.
                                let claude = provider.wire == Wire::Anthropic;
                                let notes_effort = if claude { effort } else { Effort::Off };
                                let answer = send_turn(
                                    &TurnRequest {
                                        client: &client,
                                        agent: &config.agent,
                                        provider,
                                        url,
                                        key: key.as_deref(),
                                        model: &model,
                                        effort: notes_effort,
                                        system: &system,
                                        history: &asked,
                                        tools: &tools,
                                        no_tools: !claude || notes_bare,
                                        max_output: Some(notes_room(
                                            claude,
                                            notes_effort,
                                            caps.as_ref(),
                                        )),
                                        caps: caps.as_ref(),
                                        session_id: &session_id,
                                    },
                                    &mut own_thread,
                                    &mut quirks,
                                    &mut partial,
                                    &sink,
                                    &commands,
                                    &mut kept,
                                    &mut shutdown,
                                )
                                .await;
                                // What it cost is, though: a stopped try, and another model's.
                                let mut told = false;
                                while let Ok(e) = unseen.try_recv() {
                                    if matches!(e, AgentEvent::Usage { .. }) {
                                        told = true;
                                        events.send(e).await?;
                                    }
                                }
                                match &answer {
                                    Ok(resp) => {
                                        let (tokens, cost) = match &resp.usage {
                                            Some((t, c)) => (Some(t), *c),
                                            None => (None, None),
                                        };
                                        observe(&|o| {
                                            o.request_end(n, tokens, cost, sent.elapsed(), None)
                                        });
                                        if let Some((tokens, cost)) = resp.usage.filter(|_| !told) {
                                            events
                                                .send(AgentEvent::Usage {
                                                    model: Some(model.clone()),
                                                    tokens,
                                                    cost,
                                                })
                                                .await?;
                                        }
                                        // Half the notes read as all of them.
                                        let cut = resp.finish.as_deref() == Some("length");
                                        let whole = resp.tool_calls.is_empty() && !cut;
                                        // Another provider's were asked for bare already: the
                                        // same request would be cut at the same place.
                                        if claude && !whole && !notes_bare && !shutdown {
                                            notes_bare = true;
                                            continue;
                                        }
                                        notes = Some(resp.text.trim().to_string())
                                            .filter(|t| !t.is_empty());
                                        if cut && compacting && claude {
                                            notes = None;
                                            notes_failed = Some(said!("error-notes-cut"));
                                        } else if let Some(notes) = notes.as_mut().filter(|_| cut) {
                                            // Better than none, as long as they say so.
                                            notes.push_str(NOTES_CUT);
                                        } else if notes.is_none() {
                                            notes_failed = Some(said!("error-no-notes"));
                                        }
                                    }
                                    Err(e) => {
                                        let message = crate::error_said(e);
                                        observe(&|o| {
                                            o.request_end(
                                                n,
                                                None,
                                                None,
                                                sent.elapsed(),
                                                Some(&message),
                                            )
                                        });
                                        // The user's message can't go before the notes it
                                        // goes on from: they're written again.
                                        if e.is::<ReadFirst>() {
                                            continue;
                                        }
                                        // A Stop while it wrote its notes is a Stop.
                                        if is_stop(e) {
                                            turn_error.get_or_insert(message);
                                            break;
                                        }
                                        notes_failed = Some(message);
                                    }
                                }
                                if shutdown {
                                    break;
                                }
                            }
                            // Asked to compact and the notes didn't come: the context stays as it
                            // was, rather than going with nothing to carry on from.
                            if compacting {
                                if let Some(why) = notes_failed.take().or_else(|| {
                                    (estimate >= window || past_deadline())
                                        .then(|| said!("error-context-too-full"))
                                }) {
                                    turn_error
                                        .get_or_insert(said!("error-compact-failed", why = why));
                                    break;
                                }
                            }
                            trail.fresh += 1;
                            if compacting {
                                // There's no request in progress: what comes next is new.
                                trail.prompt.clear();
                                trail.steps.clear();
                            }
                            system = format!(
                                "{base_system}\n\n{}",
                                trail.orientation(config.transcript.as_deref(), notes.as_deref())
                            );
                            // At the start of an answer the message itself carries on; mid-answer,
                            // a line saying to.
                            let carried = (history.len() == turn_start + 1)
                                .then(|| history.pop())
                                .flatten();
                            history.clear();
                            declined.clear();
                            // No thinking from before is left to drop.
                            thread.drop_unbound = false;
                            if !compacting {
                                history.push(carried.unwrap_or_else(
                                    || json!({ "role": "user", "content": CONTINUE_MESSAGE }),
                                ));
                            }
                            turn_start = 0;
                            if !searchable && config.transcript.is_some() {
                                tools.extend(transcript_tools());
                                searchable = true;
                            }
                            used = None;
                            force_fresh = false;
                            notes_bare = false;
                            if compacting {
                                events
                                    .send(AgentEvent::Context {
                                        used: estimate_tokens_of(&system, &tools),
                                        window,
                                    })
                                    .await?;
                                why = Some(Stop::EndTurn);
                                break;
                            }
                            let why_fresh = if refused_history {
                                said!("notice-context-refused")
                            } else {
                                said!(
                                    "notice-context-full",
                                    percent = (estimate * 100 / window.max(1)).min(100)
                                )
                            };
                            refused_history = false;
                            events
                                .send(AgentEvent::Notice(if config.transcript.is_some() {
                                    said!("notice-fresh-context-searchable", why = why_fresh)
                                } else {
                                    said!("notice-fresh-context", why = why_fresh)
                                }))
                                .await?;
                            estimate = estimate_now(&history, &tools, &system, used);
                        }
                        // The messages that came while it worked reach the model with its next
                        // request, not after it has finished all it planned.
                        macro_rules! take_in {
                            () => {
                                while let Some(pos) = kept
                                    .iter()
                                    .position(|c| matches!(c, Command::Prompt { .. }))
                                {
                                    let Some(Command::Prompt { text, images }) = kept.remove(pos)
                                    else {
                                        continue;
                                    };
                                    let (message, skipped) =
                                        user_message(provider.wire, &text, &images, caps.as_ref());
                                    for e in skipped {
                                        events
                                            .send(AgentEvent::Notice(said!(
                                                "notice-image-left-out",
                                                why = e
                                            )))
                                            .await?;
                                    }
                                    history.push(message);
                                    trail.steer(&text);
                                    // It may change what's wanted, so only what it names itself
                                    // is looked for.
                                    let exec = options.executor.as_ref();
                                    asked = asked::Request::of(&text, exec, &config.cwd).await;
                                    events.send(AgentEvent::Read(text)).await?;
                                }
                            };
                        }
                        turn_count += 1;
                        let max_output =
                            output_limit(provider, caps.as_ref(), full, estimate, whole_output);
                        let (mut attempt, mut limit_seen) = (0u32, None);
                        let mut partial = String::new();
                        let result = loop {
                            attempt += 1;
                            requests += 1;
                            let n = requests;
                            observe(&|o| o.request_start(n));
                            let sent = Instant::now();
                            partial.clear();
                            let ready = head_start
                                .finish(&model, &commands, &mut kept, &mut shutdown)
                                .await;
                            let result = match ready {
                                Err(stopped) => Err(stopped),
                                Ok(()) => {
                                    send_turn(
                                        &TurnRequest {
                                            client: &client,
                                            agent: &config.agent,
                                            provider,
                                            url,
                                            key: key.as_deref(),
                                            model: &model,
                                            effort: lowered.unwrap_or(effort),
                                            system: &system,
                                            history: &history,
                                            tools: &tools,
                                            no_tools: false,
                                            max_output,
                                            caps: caps.as_ref(),
                                            session_id: &session_id,
                                        },
                                        &mut thread,
                                        &mut quirks,
                                        &mut partial,
                                        &events,
                                        &commands,
                                        &mut kept,
                                        &mut shutdown,
                                    )
                                    .await
                                }
                            };
                            let elapsed = sent.elapsed();
                            match &result {
                                Ok(resp) => {
                                    let (tokens, cost) = match &resp.usage {
                                        Some((t, c)) => (Some(t), *c),
                                        None => (None, None),
                                    };
                                    observe(&|o| o.request_end(n, tokens, cost, elapsed, None));
                                    if !resp.text.is_empty() {
                                        observe(&|o| o.text(&resp.text));
                                    }
                                }
                                Err(e) => {
                                    let message = format!("{e:#}");
                                    observe(&|o| {
                                        o.request_end(n, None, None, elapsed, Some(&message))
                                    });
                                }
                            }
                            let Err(e) = &result else { break result };
                            let Some(failed) = e.downcast_ref::<RequestFailure>() else {
                                break result;
                            };
                            if failed.limit.is_some() {
                                limit_seen = failed.limit.clone();
                            }
                            if !failed.is_retryable()
                                || attempt >= failed.attempts()
                                || past_deadline()
                            {
                                break result;
                            }
                            let wait = failure::backoff(attempt, failed.retry_after);
                            // A blip passes unmentioned; past that, say what's going on.
                            if attempt >= 2 {
                                events
                                    .send(AgentEvent::Notice(said!(
                                        "notice-trying-again",
                                        error = said_within(&failed.message, 200),
                                        seconds = wait.as_secs().max(1),
                                        attempt = attempt + 1,
                                        attempts = failed.attempts()
                                    )))
                                    .await?;
                            }
                            let wait = if cfg!(test) { wait / 500 } else { wait };
                            if let Err(stopped) = until_stopped(
                                tokio::time::sleep(wait),
                                &commands,
                                &mut kept,
                                &mut shutdown,
                            )
                            .await
                            {
                                break Err(stopped);
                            }
                        };
                        match result {
                            Ok(mut resp) => {
                                let anthropic = resp.content.is_some();
                                let cut_off = resp.finish.as_deref() == Some("length");
                                let in_context = resp.usage.as_ref().map(|(t, _)| t.total());
                                if let Some(tokens) = in_context {
                                    events
                                        .send(AgentEvent::Context {
                                            used: tokens,
                                            window,
                                        })
                                        .await?;
                                }
                                // Nothing said and nothing called: a bad moment on the route, or
                                // reasoning that filled the output limit. It's asked again, with
                                // more room, then less reasoning, then a nudge; to the model an
                                // empty message in its history means nothing, and some providers
                                // refuse one, so none is kept.
                                if resp.text.trim().is_empty() && resp.tool_calls.is_empty() {
                                    let afford = |l: u64| quirks.afford.map_or(l, |a| l.min(a));
                                    let sent = max_output.map(afford);
                                    let raised =
                                        output_limit(provider, caps.as_ref(), full, estimate, true)
                                            .map(afford);
                                    let can_raise =
                                        matches!((sent, raised), (Some(s), Some(r)) if r > s);
                                    let lower = lower_effort(
                                        lowered.unwrap_or(effort),
                                        provider,
                                        &model,
                                        caps.as_ref(),
                                        &quirks,
                                    );
                                    let note = match ladder.next(cut_off, can_raise, lower) {
                                        Some(Recovery::Again) => None,
                                        Some(Recovery::MoreRoom) => {
                                            whole_output = true;
                                            Some(said!(
                                                "notice-empty-more-room",
                                                sent = sent.unwrap_or_default(),
                                                raised = raised.unwrap_or_default()
                                            ))
                                        }
                                        Some(Recovery::LessEffort(e)) => {
                                            lowered = Some(e);
                                            Some(said!(
                                                "notice-empty-less-effort",
                                                effort = effort_phrase(e)
                                            ))
                                        }
                                        Some(Recovery::Nudge) => {
                                            history.push(
                                                json!({ "role": "user", "content": EMPTY_PROMPT }),
                                            );
                                            empty_nudge = Some(history.len() - 1);
                                            Some(said!("notice-empty-nudge"))
                                        }
                                        None => {
                                            // The nudge goes: the next message mustn't follow one
                                            // that was never answered.
                                            if let Some(at) = empty_nudge.take() {
                                                history.remove(at);
                                            }
                                            let tried = crate::listed(&ladder.tried)
                                                .map(|tried| {
                                                    said!("notice-even-with", tried = tried)
                                                })
                                                .unwrap_or_default();
                                            let message = match (cut_off, quirks.afford) {
                                                (true, Some(a)) if sent == Some(a) => said!(
                                                    "error-empty-no-credit",
                                                    provider = provider.name,
                                                    tokens = a,
                                                    tried = tried
                                                ),
                                                (true, _) => {
                                                    said!("error-empty-output-limit", tried = tried)
                                                }
                                                (false, _) => said!("error-empty", tried = tried),
                                            };
                                            turn_error.get_or_insert(message);
                                            break;
                                        }
                                    };
                                    if let Some(note) = note {
                                        events.send(AgentEvent::Notice(note)).await?;
                                    }
                                    continue;
                                }
                                ladder = EmptyLadder::default();
                                lowered = None;
                                empty_nudge = None;
                                declined.clear();
                                if !resp.text.trim().is_empty() {
                                    trail.said = resp.text.clone();
                                }
                                // A server's tool called by its own name, as a note may have said to.
                                if !hub.is_empty() {
                                    if let Err(stopped) = until_stopped(
                                        route_to_servers(&mut resp.tool_calls, &tools, &hub),
                                        &commands,
                                        &mut kept,
                                        &mut shutdown,
                                    )
                                    .await
                                    {
                                        // The calls haven't begun: the model answers again, with
                                        // the message.
                                        if stopped.is::<ReadFirst>() {
                                            take_in!();
                                            continue;
                                        }
                                        turn_error
                                            .get_or_insert_with(|| crate::error_said(&stopped));
                                        break;
                                    }
                                }
                                let problems = prepare_calls(&mut resp.tool_calls, &tools, cut_off);
                                match resp.content {
                                    Some(content) => history.push(content),
                                    None if resp.tool_calls.is_empty() => history
                                        .push(json!({ "role": "assistant", "content": resp.text })),
                                    None => history.push(assistant_tool_message(&resp)),
                                }
                                if let Some(tokens) = in_context {
                                    used = Some((tokens, history.len()));
                                }
                                cut_offs = if cut_off { cut_offs + 1 } else { 0 };
                                if cut_offs > MAX_CUT_OFFS {
                                    // The answer's calls are in history, and providers refuse a
                                    // call left unanswered.
                                    let results = resp
                                        .tool_calls
                                        .iter()
                                        .map(|c| {
                                            (
                                                c.id.clone(),
                                                "Not run: the answer kept hitting its output limit"
                                                    .to_string(),
                                                false,
                                            )
                                        })
                                        .collect();
                                    push_tool_results(&mut history, anthropic, results);
                                    turn_error
                                        .get_or_insert_with(|| said!("error-keeps-hitting-limit"));
                                    break;
                                }
                                if resp.tool_calls.is_empty() {
                                    if cut_off {
                                        history.push(
                                            json!({ "role": "user", "content": CUT_OFF_PROMPT }),
                                        );
                                        continue;
                                    }
                                    // Weaker models announce the next step and stop. Once per
                                    // answer, and only part way through work.
                                    if !nudged && turn_count > 1 && announces_more(&resp.text) {
                                        nudged = true;
                                        history.push(
                                            json!({ "role": "user", "content": NUDGE_PROMPT }),
                                        );
                                        continue;
                                    }
                                    // It says it's done: are the files it was to make there?
                                    // Not with a message of the user's waiting (it may change what's
                                    // wanted), or with no request left to put it right in.
                                    let suspects = match checked || plan {
                                        true => Vec::new(),
                                        false => asked.suspects(&resp.text),
                                    };
                                    if !suspects.is_empty()
                                        && !changes_the_request(&kept)
                                        && !shutdown
                                        && turn_count < options.max_turns
                                        && !past_deadline()
                                    {
                                        checked = true;
                                        let look = not_there(
                                            options.executor.as_ref(),
                                            &config.cwd,
                                            (&asked, &suspects),
                                            &background,
                                            options.deadline,
                                        );
                                        match until_stopped(
                                            look,
                                            &commands,
                                            &mut kept,
                                            &mut shutdown,
                                        )
                                        .await
                                        {
                                            // What came in while it looked counts too.
                                            Ok(missing)
                                                if !missing.is_empty()
                                                    && !changes_the_request(&kept)
                                                    && !shutdown
                                                    && !past_deadline() =>
                                            {
                                                events
                                                    .send(AgentEvent::Notice(asked::notice(
                                                        &missing,
                                                    )))
                                                    .await?;
                                                history.push(json!({
                                                    "role": "user",
                                                    "content": asked::note(&missing, &config.cwd)
                                                }));
                                                continue;
                                            }
                                            Ok(_) => {}
                                            // Its answer is whole: the message is next.
                                            Err(e) if e.is::<ReadFirst>() => {}
                                            Err(stopped) => {
                                                turn_error.get_or_insert_with(|| {
                                                    crate::error_said(&stopped)
                                                });
                                                break;
                                            }
                                        }
                                    }
                                    why = Some(Stop::EndTurn);
                                    break;
                                }

                                // Every call gets a result, even one a Stop cut short or never
                                // started: providers reject a history with a call left unanswered.
                                let mut results = Vec::new();
                                let mut stopped = None;
                                let mut timed_out = false;
                                let mut stuck = false;
                                for (i, call) in resp.tool_calls.iter().enumerate() {
                                    // An access level changed while the model was writing, or
                                    // while the last tool ran, holds from this call on.
                                    apply_settings(
                                        &mut kept,
                                        &mut model,
                                        &mut effort,
                                        &mut hand_holding,
                                        &mut plan,
                                        &mut history,
                                    );
                                    let (title, detail) = tool_display(&call.name, &call.arguments);
                                    events
                                        .send(AgentEvent::ToolStarted {
                                            id: call.id.clone(),
                                            title: title.to_string(),
                                            detail: detail.clone(),
                                        })
                                        .await?;
                                    if observer.is_some() {
                                        let args = serde_json::from_str(&call.arguments)
                                            .unwrap_or_else(|_| {
                                                Value::String(call.arguments.clone())
                                            });
                                        observe(&|o| o.tool_call(&call.name, &args));
                                    }

                                    let ran = match (&problems[i], config.transcript.as_deref()) {
                                        // A call that can't be run as it stands: told why, and the
                                        // model calls it again.
                                        (Some(problem), _) => Ok((problem.clone(), false, None)),
                                        // Reading the thread's own transcript asks nothing.
                                        (None, Some(path))
                                            if searchable
                                                && (call.name == "transcript_search"
                                                    || call.name == "transcript_read") =>
                                        {
                                            let (out, ok) =
                                                transcript_tool(&call.name, &call.arguments, path)
                                                    .await;
                                            Ok((out, ok, None))
                                        }
                                        _ => {
                                            execute_tool(
                                                &call.name,
                                                &call.arguments,
                                                &config.cwd,
                                                config.read_only,
                                                hand_holding,
                                                &mut allowed_for_session,
                                                &options,
                                                config.script,
                                                &hub,
                                                &mut background,
                                                &events,
                                                &commands,
                                                &mut kept,
                                                &mut shutdown,
                                            )
                                            .await
                                        }
                                    };
                                    let mut read_first = false;
                                    let (mut output, ok, lines, stop) = match ran {
                                        Ok((output, ok, lines)) => (output, ok, lines, None),
                                        // Stopped for the user's message: the turn goes on with it.
                                        Err(e) if e.is::<ReadFirst>() => {
                                            read_first = true;
                                            (e.to_string(), false, None, None)
                                        }
                                        // A Stop (or shutdown) while the tool ran or waited for
                                        // permission: it ends this turn, not the session.
                                        Err(e) => (format!("{e:#}"), false, None, Some(e)),
                                    };
                                    // Its command was left running for the message: that comes
                                    // before the calls after it, which don't run.
                                    read_first |= std::mem::take(&mut background.left);
                                    // As is a wait of Trek's that the message ended: what
                                    // follows was planned for one that ran its course.
                                    read_first |=
                                        wait_was_cut(&call.name, &call.arguments, &output);
                                    // A value Trek fetched for a secret's reference (or one
                                    // the user handed over) never reaches the model, whichever
                                    // tool printed it: a file read, a grep, a web page.
                                    trek_core::session_secrets::scrub_string(
                                        &mut output,
                                        &trek_core::session_secrets::known(),
                                    );
                                    observe(&|o| o.tool_result(&call.name, &output, ok));
                                    trail.step(&call.name, &call.arguments, ok, &output);

                                    if let Some((added, removed)) = lines {
                                        events
                                            .send(AgentEvent::ToolLines {
                                                id: call.id.clone(),
                                                added,
                                                removed,
                                            })
                                            .await?;
                                    }

                                    events
                                        .send(AgentEvent::ToolFinished {
                                            id: call.id.clone(),
                                            output: output.clone(),
                                            ok,
                                        })
                                        .await?;
                                    // The same call with the same result, again and again: said to
                                    // the model first, then stopped.
                                    let repeats =
                                        guard.record(&call.name, &call.arguments, &output);
                                    if repeats >= LoopGuard::STOP_AT {
                                        stuck = true;
                                    } else if repeats >= LoopGuard::WARN_AT {
                                        output.push_str(&format!(
                                            "\n\n[You've made this same call {repeats} times and got the same result each time. It won't change by itself: try something different, or say what's blocking you.]"
                                        ));
                                    }
                                    let declined = output.starts_with("Permission denied by user");
                                    // Taken whatever the rest says: it's about this call only.
                                    let script_declined = std::mem::take(&mut background.declined);
                                    let refused = !ok && output.starts_with("Refused by ");
                                    asked.saw(&call.name, &call.arguments, ok, &config.cwd);
                                    // The user or a rule said no: not asked for again, nor after a
                                    // Stop and "continue".
                                    if declined || script_declined || refused {
                                        asked = asked::Request::default();
                                    }
                                    results.push((call.id.clone(), output, ok));

                                    if let Some(e) = stop {
                                        for rest in &resp.tool_calls[i + 1..] {
                                            results.push((
                                                rest.id.clone(),
                                                "Not run: the turn was stopped".to_string(),
                                                false,
                                            ));
                                        }
                                        stopped = Some(e);
                                        break;
                                    }
                                    if read_first {
                                        for rest in &resp.tool_calls[i + 1..] {
                                            results.push((
                                                rest.id.clone(),
                                                "Not run: the user sent a message, which comes first"
                                                    .to_string(),
                                                false,
                                            ));
                                        }
                                        break;
                                    }
                                    // The user declined this call and said something: what they said
                                    // reaches the model before anything else of this answer runs,
                                    // and before another card could hold it up. The app sends the
                                    // "no" and then the words: they may still be on their way.
                                    let mut stop_now = false;
                                    if declined {
                                        loop {
                                            let next = if reply_on_its_way(&kept) {
                                                let words = commands.recv();
                                                match tokio::time::timeout(REPLY_WAIT, words).await
                                                {
                                                    Ok(Ok(cmd)) => cmd,
                                                    // They never came: on with the answer.
                                                    _ => {
                                                        kept.retain(|c| {
                                                            !matches!(c, Command::Replying)
                                                        });
                                                        break;
                                                    }
                                                }
                                            } else if let Ok(cmd) = commands.try_recv() {
                                                cmd
                                            } else {
                                                break;
                                            };
                                            match next {
                                                Command::Interrupt => {
                                                    stop_now = true;
                                                    break;
                                                }
                                                Command::Shutdown => {
                                                    shutdown = true;
                                                    stop_now = true;
                                                    break;
                                                }
                                                other => kept.push_back(other),
                                            }
                                        }
                                    }
                                    if stop_now {
                                        for rest in &resp.tool_calls[i + 1..] {
                                            results.push((
                                                rest.id.clone(),
                                                "Not run: the turn was stopped".to_string(),
                                                false,
                                            ));
                                        }
                                        stopped = Some(anyhow!(trek_core::store::interrupted()));
                                        break;
                                    }
                                    let replied = declined
                                        && kept.iter().any(|c| matches!(c, Command::Prompt { .. }));
                                    if replied && i + 1 < resp.tool_calls.len() {
                                        for rest in &resp.tool_calls[i + 1..] {
                                            results.push((
                                                rest.id.clone(),
                                                "Not run: the user declined the call before it and replied".to_string(),
                                                false,
                                            ));
                                        }
                                        break;
                                    }
                                    // Past the time limit, the call that ran is the last.
                                    if past_deadline() && i + 1 < resp.tool_calls.len() {
                                        for rest in &resp.tool_calls[i + 1..] {
                                            results.push((
                                                rest.id.clone(),
                                                "Not run: the time limit was reached".to_string(),
                                                false,
                                            ));
                                        }
                                        timed_out = true;
                                        break;
                                    }
                                }
                                push_tool_results(&mut history, anthropic, results);
                                // Pictures a tool took (a browser's or a phone's screen).
                                let images = hub.take_images();
                                if !images.is_empty() {
                                    if sees_images(provider, caps.as_ref()) {
                                        let (usable, left_out) = usable_images(images);
                                        forget_old_tool_images(&mut history);
                                        history.push(tool_images_message(
                                            provider.wire,
                                            usable,
                                            left_out,
                                        ));
                                    } else {
                                        history.push(json!({
                                            "role": "user",
                                            "content": "A tool returned an image, but this model can't see images."
                                        }));
                                    }
                                }
                                if let Some(e) = stopped {
                                    turn_error.get_or_insert_with(|| crate::error_said(&e));
                                    break;
                                }
                                if shutdown {
                                    break;
                                }
                                if timed_out {
                                    why = Some(Stop::TimeLimit);
                                    break;
                                }
                                if stuck {
                                    why = Some(Stop::Stuck);
                                    break;
                                }
                                // A message sent while the tools ran reaches the model now, not
                                // after it has finished all it planned.
                                apply_settings(
                                    &mut kept,
                                    &mut model,
                                    &mut effort,
                                    &mut hand_holding,
                                    &mut plan,
                                    &mut history,
                                );
                                take_in!();
                                kept.retain(|c| !matches!(c, Command::Replying));
                            }
                            // What it had written stays, and it goes on with the message.
                            Err(e) if e.is::<ReadFirst>() => {
                                // (The request said its `TextDone` as it stopped.)
                                if !partial.trim().is_empty() {
                                    history.push(
                                        json!({ "role": "assistant", "content": partial.clone() }),
                                    );
                                }
                                take_in!();
                            }
                            Err(e) => {
                                let interrupted = e.downcast_ref::<RequestFailure>().is_none();
                                let failed = e.downcast_ref::<RequestFailure>().cloned();
                                if let Some(failed) = &failed {
                                    // Too big for the window: make room and send it again, once.
                                    if failed.kind == FailureKind::ContextOverflow
                                        && !overflowed
                                        && history.len() > 1
                                    {
                                        overflowed = true;
                                        force_fresh = true;
                                        turn_count -= 1;
                                        continue;
                                    }
                                    // Something in the conversation the provider will never
                                    // accept: every later request would fail on it. Once, as for
                                    // an overflow, and the transcript still has it all.
                                    if failed.kind == FailureKind::Refused
                                        && !overflowed
                                        && history.len() > 1
                                        && failure::blames_history(&failed.message)
                                    {
                                        overflowed = true;
                                        force_fresh = true;
                                        refused_history = true;
                                        turn_count -= 1;
                                        continue;
                                    }
                                    if failed.kind == FailureKind::Declined {
                                        // The message before this one was stopped too, and may be
                                        // why this one was: it comes out, and this one is sent
                                        // once more without it. Work done for it stays.
                                        let worked = declined
                                            .last()
                                            .is_some_and(|t| answered(&history[t.clone()]));
                                        if let Some(turn) = declined.pop_if(|_| !worked) {
                                            turn_start -= turn.len();
                                            empty_nudge = empty_nudge.map(|n| n - turn.len());
                                            history.drain(turn);
                                            used = None;
                                            events
                                                .send(AgentEvent::Notice(said!(
                                                    "notice-declined-asked-again"
                                                )))
                                                .await?;
                                            turn_count -= 1;
                                            continue;
                                        }
                                        note_declined(&mut history, &partial);
                                        declined.push(turn_start..history.len());
                                        declined_model.clone_from(&model);
                                        turn_error.get_or_insert_with(|| {
                                            let said = failed.message.clone();
                                            if worked {
                                                said.and(" ", said!("error-declined-again"))
                                            } else {
                                                said
                                            }
                                        });
                                        break;
                                    }
                                }
                                // Only if the limit is why this ended: not a Stop while waiting one
                                // out, and not a different failure after it.
                                let ended_by_limit =
                                    failed.as_ref().is_some_and(|f| f.is_retryable());
                                if let Some(limit) = limit_seen.filter(|_| ended_by_limit) {
                                    events.send(limit.event()).await?;
                                } else if let Some(crate::limits::LimitError(limit)) =
                                    e.downcast_ref()
                                {
                                    events.send(limit.clone().event()).await?;
                                }
                                // What the provider will refuse every time (too big, not allowed)
                                // comes back out, or every later request would fail on it too. One
                                // that failed for the moment stays, for "continue" to go on from.
                                let refused = failed.as_ref().is_some_and(|f| !f.is_retryable())
                                    || e.downcast_ref::<crate::limits::LimitError>().is_none()
                                        && failed.is_none()
                                        && !is_stop(&e);
                                if refused && history.len() == turn_start + 1 {
                                    history.pop();
                                }
                                // Words already on the screen when a Stop came stay in the
                                // conversation: the next message may well be about them.
                                if interrupted && is_stop(&e) && !partial.trim().is_empty() {
                                    history.push(
                                        json!({ "role": "assistant", "content": partial.clone() }),
                                    );
                                }
                                turn_error.get_or_insert_with(|| crate::error_said(&e));
                                break;
                            }
                        }
                    }
                    if why.is_none()
                        && turn_error.is_none()
                        && !shutdown
                        && turn_count >= options.max_turns
                    {
                        // The runaway guard; say so, or the answer looks like it just stopped
                        // mid-work.
                        events
                            .send(AgentEvent::Notice(said!(
                                "notice-max-rounds",
                                rounds = options.max_turns
                            )))
                            .await?;
                        why = Some(Stop::MaxTurns);
                    }
                    // Ended by a guard rather than by the model: it still gets to say where
                    // things stand, or whoever asked gets no report at all.
                    let report = match why {
                        Some(Stop::MaxTurns) => Some(REPORT_PROMPT),
                        Some(Stop::Stuck) => Some(STUCK_PROMPT),
                        _ => None,
                    };
                    if let Some(prompt) = report.filter(|_| !past_deadline()) {
                        if why == Some(Stop::Stuck) {
                            events
                                .send(AgentEvent::Notice(said!("notice-stuck")))
                                .await?;
                        }
                        let (window, caps) = facts.of(provider.id, options.context_window, &model);
                        history.push(json!({ "role": "user", "content": prompt }));
                        let estimate = match used {
                            Some((tokens, at)) if at <= history.len() => {
                                tokens + estimate_tokens_of("", &history[at..])
                            }
                            _ => {
                                estimate_tokens_of(&system, &tools)
                                    + estimate_tokens_of("", &history)
                            }
                        };
                        requests += 1;
                        let n = requests;
                        observe(&|o| o.request_start(n));
                        let sent = Instant::now();
                        let mut own_thread = thread.aside();
                        let mut partial = String::new();
                        let answer = send_turn(
                            &TurnRequest {
                                client: &client,
                                agent: &config.agent,
                                provider,
                                url,
                                key: key.as_deref(),
                                model: &model,
                                effort,
                                system: &system,
                                history: &history,
                                tools: &tools,
                                no_tools: true,
                                max_output: output_limit(
                                    provider,
                                    caps.as_ref(),
                                    window,
                                    estimate,
                                    false,
                                ),
                                caps: caps.as_ref(),
                                session_id: &session_id,
                            },
                            &mut own_thread,
                            &mut quirks,
                            &mut partial,
                            &events,
                            &commands,
                            &mut kept,
                            &mut shutdown,
                        )
                        .await;
                        match answer {
                            Ok(resp) if !resp.text.trim().is_empty() => {
                                let (tokens, cost) = match &resp.usage {
                                    Some((t, c)) => (Some(t), *c),
                                    None => (None, None),
                                };
                                observe(&|o| o.request_end(n, tokens, cost, sent.elapsed(), None));
                                observe(&|o| o.text(&resp.text));
                                history.push(json!({ "role": "assistant", "content": resp.text }));
                            }
                            Ok(_) => {
                                observe(&|o| o.request_end(n, None, None, sent.elapsed(), None));
                                history.pop();
                            }
                            Err(e) => {
                                let e = format!("{e:#}");
                                observe(&|o| {
                                    o.request_end(n, None, None, sent.elapsed(), Some(&e))
                                });
                                history.pop();
                            }
                        }
                    }
                    let why = match (&turn_error, why) {
                        (Some(e), _) => Stop::Error(e.to_string()),
                        (None, Some(why)) => why,
                        (None, None) => Stop::Error(INTERRUPTED.into()),
                    };
                    observe(&|o| o.stopped(&why));
                    cut_short = why != Stop::EndTurn;
                    if let Some(err) = turn_error {
                        error.get_or_insert(err);
                    }

                    // The model that answered: one picked meanwhile comes into use below.
                    head_start.used(&model);
                    let stopped = why == Stop::Error(INTERRUPTED.into());
                    while let Some(cmd) = kept.pop_front() {
                        match cmd {
                            // Sent before the Stop and not read yet: it doesn't start the turn up
                            // again. The model has it once the next message comes.
                            Command::Prompt { text, images } if stopped => {
                                if text.trim() != "/compact" || !images.is_empty() {
                                    let (_, caps) =
                                        facts.of(provider.id, options.context_window, &model);
                                    let (message, skipped) =
                                        user_message(provider.wire, &text, &images, caps.as_ref());
                                    for e in skipped {
                                        events
                                            .send(AgentEvent::Notice(said!(
                                                "notice-image-left-out",
                                                why = e
                                            )))
                                            .await?;
                                    }
                                    history.push(message);
                                    trail.steer(&text);
                                }
                            }
                            Command::Prompt { text, images } => {
                                events.send(AgentEvent::Read(text.clone())).await?;
                                next = Some((text, images));
                                break;
                            }
                            Command::SetModel {
                                model: m,
                                effort: e,
                            } => {
                                if m != model {
                                    strip_reasoning(&mut history);
                                }
                                model = m;
                                effort = e;
                            }
                            Command::SetModes {
                                effort: e, plan: p, ..
                            } => {
                                effort = e;
                                plan = p;
                            }
                            Command::SetHandHolding(h) => hand_holding = h,
                            Command::Transcript(path) => config.transcript = Some(path),
                            Command::Shutdown => {
                                shutdown = true;
                                break;
                            }
                            Command::Answer { .. }
                            | Command::Interrupt
                            | Command::Warm
                            | Command::MakeWay
                            | Command::ReadNow
                            | Command::WakeBackground(_)
                            | Command::Replying
                            | Command::Respond { .. }
                            | Command::ReadTask { .. }
                            | Command::StopTask { .. }
                            | Command::MessageTask { .. } => {}
                        }
                    }
                    if shutdown {
                        break;
                    }
                }
                events.send(AgentEvent::TurnComplete { error }).await?;
                if shutdown {
                    break;
                }
            }
            Command::SetModel {
                model: m,
                effort: e,
            } => {
                if m != model {
                    strip_reasoning(&mut history);
                }
                model = m;
                effort = e;
            }
            Command::SetModes {
                effort: e, plan: p, ..
            } => {
                effort = e;
                plan = p;
            }
            Command::SetHandHolding(h) => hand_holding = h,
            Command::Transcript(path) => config.transcript = Some(path),
            Command::Answer { .. } => {}
            Command::Shutdown => break,
            Command::Warm if history.is_empty() => {
                head_start.begin(&client, url, &model, first_request!());
            }
            Command::Warm => head_start.begin(&client, url, &model, || None),
            Command::Interrupt
            | Command::MakeWay
            | Command::ReadNow
            | Command::WakeBackground(_)
            | Command::Replying
            | Command::Respond { .. }
            | Command::ReadTask { .. }
            | Command::StopTask { .. }
            | Command::MessageTask { .. } => {}
        }
    }
    // Servers and watchers the model started end with the session rather than outliving it. Here
    // only for a sandbox, which has no other way in; on this machine `BackgroundGroups` does it,
    // however the session ends.
    if !local && !background.groups.is_empty() {
        let groups: Vec<String> = background.groups.iter().map(|g| format!("-{g}")).collect();
        let _ = options
            .executor
            .exec(
                &format!("kill -- {} 2>/dev/null", groups.join(" ")),
                &config.cwd,
                Some(Duration::from_secs(5)),
            )
            .await;
    }
    Ok(())
}

/// Process groups a session's commands left running. Dropped, it ends those on this machine: a
/// session can end by a panic or by the app going away mid-turn as well as by being told to.
/// On Windows with Git Bash that's by the jobs in `held` (`groups` are Git Bash's own ids there,
/// for `kill`, which Windows knows nothing of).
#[derive(Default)]
struct BackgroundGroups {
    groups: Vec<i32>,
    held: Vec<executor::Held>,
    /// A command was just left running for the user's message: the message comes before
    /// whatever else the model asked for with it.
    left: bool,
    /// One was started that gave no group to ask after.
    unnamed: bool,
    /// The user declined something a script asked for, which its output may not say.
    declined: bool,
    /// The groups are this machine's to signal (on Windows only `held` ends anything).
    #[cfg_attr(not(unix), allow(dead_code))]
    local: bool,
}

impl Drop for BackgroundGroups {
    fn drop(&mut self) {
        // On Windows the jobs in `held` end them as they're dropped, after this.
        #[cfg(unix)]
        if self.local {
            for group in &self.groups {
                crate::signal_group(*group, libc::SIGTERM);
                trek_core::procs::unregister(*group);
            }
        }
    }
}

impl BackgroundGroups {
    /// Whether anything the model started may still be running. Where that can't be told, it may.
    async fn running(&self, exec: &dyn ToolExecutor, cwd: &Path) -> bool {
        if self.unnamed {
            return true;
        }
        if self.held.iter().any(executor::Held::running) {
            return true;
        }
        if self.groups.is_empty() {
            return false;
        }
        if !exec.is_local() {
            let each: Vec<String> = self
                .groups
                .iter()
                .map(|g| format!("kill -0 -- -{g} 2>/dev/null"))
                .collect();
            let asked = format!(
                "if {}; then echo running; else echo ended; fi",
                each.join(" || ")
            );
            let said = exec.exec(&asked, cwd, Some(Duration::from_secs(5))).await;
            return !said.is_ok_and(|ran| ran.stdout.trim() == "ended");
        }
        #[cfg(unix)]
        return self.groups.iter().any(|g| {
            // SAFETY: signal 0 only asks whether the process group is there.
            *g > 0 && unsafe { libc::kill(-g, 0) } == 0
        });
        #[cfg(not(unix))]
        true
    }
}

/// The suspects of `asked` that aren't there or are empty, as far as that's surely so: none while
/// something left running may yet write them, or when it takes too long to tell.
async fn not_there(
    exec: &dyn ToolExecutor,
    cwd: &Path,
    (asked, suspects): (&asked::Request, &[String]),
    background: &BackgroundGroups,
    deadline: Option<Instant>,
) -> Vec<(String, asked::Standing)> {
    let limit = deadline
        .map(|d| d.saturating_duration_since(Instant::now()))
        .unwrap_or(LOOK_FOR_ALL)
        .min(LOOK_FOR_ALL);
    let look = async {
        if background.running(exec, cwd).await {
            return Vec::new();
        }
        let mut missing = Vec::new();
        for path in suspects {
            let standing = asked::look(exec, cwd, path).await;
            if asked.counts(path, standing) {
                missing.push((path.clone(), standing));
            }
        }
        missing
    };
    tokio::time::timeout(limit, look).await.unwrap_or_default()
}

/// The longest the end of an answer waits for `not_there`.
const LOOK_FOR_ALL: Duration = Duration::from_secs(10);

/// Whether a command waiting its turn changes what's wanted: a message of the user's, or plan mode.
fn changes_the_request(kept: &VecDeque<Command>) -> bool {
    kept.iter().any(|c| {
        matches!(
            c,
            Command::Prompt { .. } | Command::SetModes { plan: true, .. }
        )
    })
}

/// The longest the loop waits for the words of a reply whose "no" it has (`Command::Replying`):
/// they're sent in the same breath.
const REPLY_WAIT: Duration = Duration::from_secs(5);

/// Whether the user's typed reply has been announced and its words aren't in `kept` yet.
fn reply_on_its_way(kept: &VecDeque<Command>) -> bool {
    kept.iter()
        .rposition(|c| matches!(c, Command::Replying))
        .is_some_and(|at| {
            !kept
                .iter()
                .skip(at)
                .any(|c| matches!(c, Command::Prompt { .. }))
        })
}

/// Whether `e` is a Stop (or shutdown) rather than a failure.
fn is_stop(e: &anyhow::Error) -> bool {
    e.to_string() == INTERRUPTED
}

/// Settings that arrived while an answer was going (a model, an effort, an access level) applied
/// now. What else is in `kept` stays there, in order.
fn apply_settings(
    kept: &mut VecDeque<Command>,
    model: &mut String,
    effort: &mut Effort,
    hand_holding: &mut HandHolding,
    plan: &mut bool,
    history: &mut [Value],
) {
    let mut others = VecDeque::with_capacity(kept.len());
    while let Some(cmd) = kept.pop_front() {
        match cmd {
            Command::SetModel {
                model: m,
                effort: e,
            } => {
                if m != *model {
                    strip_reasoning(history);
                }
                *model = m;
                *effort = e;
            }
            Command::SetModes {
                effort: e, plan: p, ..
            } => {
                *effort = e;
                *plan = p;
            }
            Command::SetHandHolding(h) => *hand_holding = h,
            other => others.push_back(other),
        }
    }
    *kept = others;
}

/// Reasoning is a model's own: another model can't read it, and providers refuse some of what they
/// didn't sign. Claude's thinking blocks stay: a newer Claude reads an earlier one's, and the API
/// leaves out, free, those the model asked can't read.
fn strip_reasoning(history: &mut [Value]) {
    for message in history {
        if let Some(fields) = message.as_object_mut() {
            fields.remove("reasoning_details");
            fields.remove("reasoning");
            fields.remove("reasoning_content");
        }
    }
}

/// An answer the safety check stopped, kept in `history` as far as it went (`partial`), with
/// Anthropic's note to the model about it. Its tool calls never ran, so they're left out.
fn note_declined(history: &mut Vec<Value>, partial: &str) {
    let note = json!({ "type": "text", "text": failure::DECLINED_NOTE });
    if !partial.trim().is_empty() {
        history.push(json!({ "role": "assistant", "content": partial }));
        history.push(json!({ "role": "user", "content": [note] }));
        return;
    }
    // Nothing of it to keep: the note ends the message it was an answer to.
    match history.last_mut().filter(|m| m["role"] == "user") {
        Some(message) => {
            if let Some(text) = message["content"].as_str() {
                message["content"] = json!([{ "type": "text", "text": text }]);
            }
            if let Some(blocks) = message["content"].as_array_mut() {
                blocks.push(note);
            }
        }
        None => history.push(json!({ "role": "user", "content": [note] })),
    }
}

/// Whether the model answered in `turn`: a whole answer is blocks (the calls it made, whose
/// results follow it), where one that was stopped is words alone.
fn answered(turn: &[Value]) -> bool {
    turn.iter()
        .any(|m| m["role"] == "assistant" && m["content"].is_array())
}

/// Takes back what `note_declined` left in `history` for the message at `from`: the question stays,
/// for another model to answer. Messages that failed for other reasons may have come after it.
fn forget_declined(history: &mut Vec<Value>, from: usize) {
    let noted = |m: &Value| {
        let last = m["content"].as_array().and_then(|b| b.last());
        last.is_some_and(|b| b["text"] == failure::DECLINED_NOTE)
    };
    let Some(at) = (from..history.len()).rev().find(|i| noted(&history[*i])) else {
        return;
    };
    let Some(blocks) = history[at]["content"].as_array_mut() else {
        return;
    };
    blocks.pop();
    if blocks.is_empty() {
        history.remove(at);
        // What there was of the answer: words alone, where a whole one is blocks.
        if at > from
            && history[at - 1]["role"] == "assistant"
            && history[at - 1]["content"].is_string()
        {
            history.remove(at - 1);
        }
    }
}

/// What an answer is sent back as: whole, but for what came before another model took over
/// part way (`fallback`). Of that only its words stay (and the block saying where the change was):
/// its thinking and tool calls belong to an answer that never finished.
fn sent_back(blocks: Vec<Value>) -> Vec<Value> {
    let Some(last) = blocks.iter().rposition(|b| b["type"] == "fallback") else {
        return blocks;
    };
    blocks
        .into_iter()
        .enumerate()
        .filter(|(i, b)| *i >= last || matches!(b["type"].as_str(), Some("text" | "fallback")))
        .map(|(_, b)| b)
        .collect()
}

/// `resp`'s assistant message on the OpenAI wire: `content` null without text, the calls as they
/// were made sense of, and the reasoning the way it came (`reasoning_details` whole, and the plain
/// field it arrived in), since some models refuse a history that has lost it.
fn assistant_tool_message(resp: &TurnResponse) -> Value {
    let tool_calls: Vec<Value> = resp
        .tool_calls
        .iter()
        .map(|c| {
            json!({
                "id": c.id,
                "type": "function",
                "function": { "name": c.name, "arguments": c.arguments }
            })
        })
        .collect();
    let mut message = json!({
        "role": "assistant",
        "content": if resp.text.trim().is_empty() { Value::Null } else { Value::String(resp.text.clone()) },
        "tool_calls": tool_calls
    });
    if !resp.reasoning_details.is_empty() {
        message["reasoning_details"] = json!(resp.reasoning_details);
    }
    // OpenRouter sends both forms of the same text; the details are what it wants back.
    if let (true, Some((field, text))) = (resp.reasoning_details.is_empty(), &resp.reasoning) {
        message[*field] = json!(text);
    }
    message
}

/// Calls made ready to run: names repaired, arguments parsed and fitted to the tool's schema and
/// written back as valid JSON (history must never echo what a provider would refuse to parse).
/// Each gets `None`, or what to tell the model instead of running it.
fn prepare_calls(
    calls: &mut [AccumulatedToolCall],
    tools: &[Value],
    cut_off: bool,
) -> Vec<Option<String>> {
    let known: Vec<&str> = tools
        .iter()
        .filter_map(|t| t["function"]["name"].as_str())
        .collect();
    calls
        .iter_mut()
        .map(|call| {
            let raw = std::mem::take(&mut call.arguments);
            let Some(name) = repair::repair_tool_name(&call.name, &known) else {
                call.arguments = match repair::parse_args(&raw).value() {
                    Some(v) => v.to_string(),
                    None => "{}".to_string(),
                };
                let problem = if call.name.trim().is_empty() {
                    format!(
                        "Error: this tool call has no name. Available tools: {}",
                        known.join(", ")
                    )
                } else {
                    format!(
                        "Error: tool '{}' does not exist. Available tools: {}",
                        call.name,
                        known.join(", ")
                    )
                };
                // The name goes back in history, and providers refuse one outside these characters.
                let safe: String = call
                    .name
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .take(64)
                    .collect();
                call.name = if safe.is_empty() {
                    "unknown_tool".to_string()
                } else {
                    safe
                };
                return Some(problem);
            };
            call.name = name;
            let parsed = repair::parse_args(&raw);
            let args = match parsed {
                // Hitting the limit, anything repaired was finished by a guess.
                repair::Args::Repaired(_) if cut_off => None,
                repair::Args::Clean(v) | repair::Args::Repaired(v) => Some(v),
                repair::Args::Truncated | repair::Args::Invalid(_) => None,
            };
            let Some(mut args) = args else {
                call.arguments = "{}".to_string();
                return Some(match repair::parse_args(&raw) {
                    repair::Args::Invalid(why) if !cut_off => {
                        repair::invalid_args_message(&call.name, &raw, &why)
                    }
                    _ => repair::truncated_args_message(&call.name),
                });
            };
            let schema = tools
                .iter()
                .find(|t| t["function"]["name"] == call.name.as_str())
                .map(|t| &t["function"]["parameters"]);
            let mut problem = None;
            if let Some(schema) = schema {
                repair::coerce_args(&call.name, &mut args, schema);
                let missing = repair::missing_required(&args, schema);
                if !missing.is_empty() {
                    problem = Some(format!(
                        "Error: this call to {} was not run because it's missing {}. Call it again with {}.",
                        call.name,
                        missing.join(" and "),
                        if missing.len() == 1 { "it" } else { "them" }
                    ));
                }
            }
            call.arguments = args.to_string();
            problem
        })
        .collect()
}

/// Calls to a tool a session's servers have, by that tool's own name (Trek's notes tell agents to
/// call `watch_video`), turned into the `mcp_call` that runs it. A server's own name comes before
/// any guess at what a name was meant to be. Arguments that can't be read are left for
/// `prepare_calls` to report: wrapping them would turn half a call into a clean one.
async fn route_to_servers(calls: &mut [AccumulatedToolCall], tools: &[Value], hub: &mcp::McpHub) {
    let known: Vec<&str> = tools
        .iter()
        .filter_map(|t| t["function"]["name"].as_str())
        .collect();
    for call in calls {
        if known.contains(&call.name.as_str()) {
            continue;
        }
        let Some(arguments) = repair::parse_args(&call.arguments).value().cloned() else {
            continue;
        };
        let Some(server) = hub.find(&call.name).await else {
            continue;
        };
        call.arguments =
            json!({ "server": server, "tool": call.name, "arguments": arguments }).to_string();
        call.name = "mcp_call".to_string();
    }
}

/// Whether to send this model pictures: where its list says it can see them, or a vendor whose
/// models can. Anything else would be refused outright.
fn sees_images(provider: &DirectProvider, caps: Option<&ModelCaps>) -> bool {
    match caps.and_then(|c| c.images) {
        Some(known) => known,
        None => matches!(provider.id, "anthropic" | "openai" | "google"),
    }
}

const TOOL_IMAGES_NOTE: &str = "The images the tool calls above returned:";
/// Providers refuse an image over about 5 MB, which is this much base64.
const MAX_TOOL_IMAGE: usize = 6_500_000;
/// Most images kept from one round of calls.
const MAX_TOOL_IMAGES: usize = 4;

/// The images a provider will take, in a kind it reads and a size it allows, and how many are left
/// out. Sent anyway, one refused image would fail every later request too.
fn usable_images(images: Vec<mcp::ToolImage>) -> (Vec<mcp::ToolImage>, usize) {
    let total = images.len();
    let usable: Vec<mcp::ToolImage> = images
        .into_iter()
        .filter(|(kind, data)| {
            matches!(
                kind.as_str(),
                "image/png" | "image/jpeg" | "image/gif" | "image/webp"
            ) && data.len() <= MAX_TOOL_IMAGE
        })
        .take(MAX_TOOL_IMAGES)
        .collect();
    let left_out = total - usable.len();
    (usable, left_out)
}

/// Pictures from earlier tool calls, gone from the conversation: only the latest screen matters,
/// each costs as much as a page of text, and providers cap how many one request may hold. Those
/// that signed thinking follows stay (`editable_from`).
fn forget_old_tool_images(history: &mut [Value]) {
    let first = editable_from(history);
    for message in history[first..].iter_mut() {
        let from_tools = message["content"]
            .as_array()
            .and_then(|parts| parts.first())
            .is_some_and(|part| part["text"] == TOOL_IMAGES_NOTE);
        if from_tools {
            message["content"] =
                json!("[Images from earlier tool calls were removed to save context.]");
        }
    }
}

/// Pictures from tool calls, as a user message: a tool's result can only hold text on most wires.
fn tool_images_message(wire: Wire, images: Vec<mcp::ToolImage>, left_out: usize) -> Value {
    let note = json!({ "type": "text", "text": TOOL_IMAGES_NOTE });
    let mut parts: Vec<Value> = std::iter::once(note)
        .chain(images.into_iter().map(|(kind, data)| match wire {
            Wire::Anthropic => json!({
                "type": "image",
                "source": { "type": "base64", "media_type": kind, "data": data }
            }),
            _ => json!({
                "type": "image_url",
                "image_url": { "url": format!("data:{kind};base64,{data}") }
            }),
        }))
        .collect();
    if left_out > 0 {
        parts.push(json!({
            "type": "text",
            "text": format!("{left_out} more couldn't be included: too large, too many, or of a kind this model doesn't read.")
        }));
    }
    json!({ "role": "user", "content": parts })
}

/// Whether `text`, an answer with no tool call in it, ends by promising more.
fn announces_more(text: &str) -> bool {
    let Some(last) = text.lines().rev().map(str::trim).find(|l| !l.is_empty()) else {
        return false;
    };
    let line = last.to_lowercase();
    if line.starts_with("let me know") {
        return false;
    }
    line.ends_with(':')
        || [
            "let me ",
            "i'll ",
            "i will ",
            "now i'll ",
            "now i will ",
            "now let me ",
            "next, i",
            "next i",
            "i'm going to ",
            "i am going to ",
        ]
        .iter()
        .any(|start| line.starts_with(start))
}

/// Notices a model making the same call over and over and getting the same answer.
#[derive(Default)]
struct LoopGuard {
    recent: VecDeque<u64>,
}

impl LoopGuard {
    /// How far back a repeat counts.
    const WINDOW: usize = 16;
    const WARN_AT: usize = 4;
    const STOP_AT: usize = 8;

    /// Takes in a finished call: how many of the last few calls were this very one, it included.
    fn record(&mut self, name: &str, args: &str, output: &str) -> usize {
        use std::hash::{Hash as _, Hasher as _};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        name.hash(&mut hasher);
        args.hash(&mut hasher);
        output.hash(&mut hasher);
        let hash = hasher.finish();
        self.recent.push_back(hash);
        while self.recent.len() > Self::WINDOW {
            self.recent.pop_front();
        }
        self.recent.iter().filter(|h| **h == hash).count()
    }
}

/// Whether `message` holds a thinking block the model signed: Anthropic's models with preserved
/// thinking record in its signature everything before it (system prompt, tools, every earlier
/// message), and refuse it ("bound to a different conversation") once any of that has changed.
fn signed_thinking(message: &Value) -> bool {
    message["content"].as_array().is_some_and(|blocks| {
        blocks
            .iter()
            .any(|b| b["type"] == "thinking" || b["type"] == "redacted_thinking")
    })
}

/// Where `history` may be changed after it was sent: past the last message holding signed thinking.
/// Anything before that goes back byte for byte as it was, or the thinking after it is refused.
fn editable_from(history: &[Value]) -> usize {
    history
        .iter()
        .rposition(signed_thinking)
        .map_or(0, |i| i + 1)
}

/// Old tool output cut down to its first lines, and old reasoning dropped, when that frees enough
/// to be worth changing what the provider has cached (a tenth of the window): the latest outputs
/// stay whole, and so does what signed thinking follows (`editable_from`); a context that can't be
/// cut down goes on fresh instead. Whether anything changed.
fn elide_old_outputs(history: &mut [Value], window: u64, model: &str) -> bool {
    const STUB_ABOVE: usize = 1_000;
    const STUB_KEEPS: usize = 300;
    let keep_chars = (window as f64 * ELIDE_KEEPS * 4.0) as usize;
    let needed = (window as f64 * 0.1 * 4.0) as usize;
    // Where "the latest" starts, walking back from the end.
    let mut seen = 0usize;
    let mut cutoff = 0usize;
    for (i, message) in history.iter().enumerate().rev() {
        seen += estimate_chars(message);
        if seen > keep_chars {
            cutoff = i + 1;
            break;
        }
    }
    let output_of = |m: &Value| -> Vec<usize> {
        if m["role"] == "tool" {
            return vec![m["content"].as_str().map_or(0, str::len)];
        }
        m["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|b| b["type"] == "tool_result")
            .map(|b| b["content"].as_str().map_or(0, str::len))
            .collect()
    };
    let first = editable_from(history).min(cutoff);
    let mut freeable = 0usize;
    for message in &history[first..cutoff] {
        freeable += output_of(message)
            .iter()
            .filter(|n| **n > STUB_ABOVE)
            .map(|n| n - STUB_KEEPS)
            .sum::<usize>();
    }
    // Reasoning from before the latest message: some models refuse a history without theirs
    // however old, so theirs stays.
    let keeps_reasoning = ["deepseek", "kimi", "moonshot"]
        .iter()
        .any(|m| model.to_lowercase().contains(m));
    let last_user = history
        .iter()
        .rposition(|m| m["role"] == "user" && m["content"].is_string())
        .unwrap_or(0);
    if !keeps_reasoning {
        for message in &history[..last_user] {
            for field in ["reasoning_details", "reasoning", "reasoning_content"] {
                freeable += message.get(field).map_or(0, estimate_chars);
            }
        }
    }
    if freeable < needed {
        return false;
    }
    let stub = |text: &str| -> String {
        format!(
            "{}\n[… {} bytes of this output were removed to save context. Run the call again if you need them.]",
            clip_chars(text, STUB_KEEPS),
            text.len().saturating_sub(STUB_KEEPS)
        )
    };
    for message in &mut history[first..cutoff] {
        if message["role"] == "tool" {
            let text = message["content"].as_str().unwrap_or_default();
            if text.len() > STUB_ABOVE {
                message["content"] = json!(stub(text));
            }
        } else if let Some(blocks) = message["content"].as_array_mut() {
            for block in blocks.iter_mut().filter(|b| b["type"] == "tool_result") {
                let text = block["content"].as_str().unwrap_or_default();
                if text.len() > STUB_ABOVE {
                    block["content"] = json!(stub(text));
                }
            }
        }
    }
    if !keeps_reasoning {
        for message in &mut history[..last_user] {
            if let Some(fields) = message.as_object_mut() {
                fields.remove("reasoning_details");
                fields.remove("reasoning");
                fields.remove("reasoning_content");
            }
        }
    }
    true
}

/// Most tokens to let an answer use: what the model allows, and what's left of its window. Without
/// a limit OpenRouter reserves the model's whole maximum against the account's credit and refuses
/// requests it could easily afford. `whole_output`: the last answer spent its limit on reasoning.
/// Only sent where it's safe to: other providers refuse a limit above their own, which isn't known.
fn output_limit(
    provider: &DirectProvider,
    caps: Option<&ModelCaps>,
    window: u64,
    estimate: u64,
    whole_output: bool,
) -> Option<u64> {
    const USUAL: u64 = 32_000;
    const MOST: u64 = 64_000;
    const LEAST: u64 = 1_024;
    let model_max = caps.and_then(|c| c.max_output);
    // A Claude model gets all it can write: thinking comes out of the same limit, only what's
    // used is paid for, and an answer cut off mid call is work done twice.
    let whole_output = whole_output || provider.wire == Wire::Anthropic;
    if provider.local || (model_max.is_none() && provider.id != "openrouter") {
        return None;
    }
    let limit = match (model_max, whole_output) {
        (Some(max), true) => max,
        (Some(max), false) => max.min(MOST),
        (None, true) => MOST,
        (None, false) => USUAL,
    };
    let room = window.saturating_sub(estimate).saturating_sub(LEAST);
    Some(limit.min(room.max(LEAST)))
}

/// Most tokens for the notes written before a context is cleared, within what the model allows.
/// Other providers refuse a limit above their own, so without a list to go by it stays small.
fn notes_room(claude: bool, effort: Effort, caps: Option<&ModelCaps>) -> u64 {
    let wanted = claude_model::notes_limit(effort);
    match caps.and_then(|c| c.max_output) {
        Some(max) => wanted.min(max),
        None if claude => wanted,
        None => 4_000,
    }
}

/// What's done about an answer with no words and no calls in it, one rung at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Recovery {
    /// Asked again as it was: the model or its route had a bad moment.
    Again,
    /// Asked again with all the output the model allows: the reasoning ran out of room.
    MoreRoom,
    /// Asked again with one step less reasoning, for this request.
    LessEffort(Effort),
    /// Asked again, told to answer.
    Nudge,
}

/// The rungs an answer has tried since its last answer with something in it. A rung that can't
/// change anything (no more room to give, no lower effort the model takes) is passed over.
#[derive(Debug, Default)]
struct EmptyLadder {
    first: bool,
    less_effort: bool,
    nudged: bool,
    /// Rungs that adapted the request, for the message if every one fails.
    tried: Vec<Said>,
}

impl EmptyLadder {
    /// The next rung for an empty answer, or `None` when all have been tried. `cut_off`: it ended
    /// at the output limit; `can_raise`: a higher limit can be asked for; `lower`: the effort one
    /// step down that changes the request, if there is one.
    fn next(&mut self, cut_off: bool, can_raise: bool, lower: Option<Effort>) -> Option<Recovery> {
        if !self.first {
            self.first = true;
            if !cut_off {
                return Some(Recovery::Again);
            }
            if can_raise {
                self.tried.push(said!("notice-tried-room"));
                return Some(Recovery::MoreRoom);
            }
        }
        if !self.less_effort {
            self.less_effort = true;
            if let Some(e) = lower {
                self.tried.push(effort_phrase(e));
                return Some(Recovery::LessEffort(e));
            }
        }
        if !self.nudged {
            self.nudged = true;
            self.tried.push(said!("notice-tried-nudge"));
            return Some(Recovery::Nudge);
        }
        None
    }
}

/// "low effort", or "reasoning off".
fn effort_phrase(effort: Effort) -> Said {
    said!("notice-effort", effort = effort.as_str())
}

const EMPTY_PROMPT: &str = "Your last reply was empty: no words and no tool call. Keep your reasoning short and reply now: call the next tool you need, or say in a sentence what you found or finished.";

/// What `effort` sets on the wire for this model, when it sets anything: compared to tell whether
/// a step down changes the request at all.
fn reasoning_sent(
    effort: Effort,
    provider: &DirectProvider,
    model: &str,
    caps: Option<&ModelCaps>,
    quirks: &Quirks,
) -> Option<String> {
    // A server of the user's own, or one at an address they typed, isn't known to take a
    // reasoning setting.
    if provider.local || provider.is_custom() {
        return None;
    }
    match provider.wire {
        Wire::Anthropic => {
            let claude = ClaudeModel::of(model);
            Some(format!(
                "{} {}",
                claude.effort(effort).map_or("", |e| e.as_str()),
                claude.budget(effort).unwrap_or(0)
            ))
        }
        _ if quirks.no_reasoning => None,
        _ if provider.id == "openrouter" => reasoning_level(effort, caps),
        _ => (effort != Effort::Off && caps.and_then(|c| c.reasoning) != Some(false)).then(|| {
            effort
                .clamp_to(&[Effort::Low, Effort::Medium, Effort::High])
                .as_str()
                .to_string()
        }),
    }
}

/// The nearest effort below `effort` that asks the model for less reasoning, if any: one that
/// sends the same setting, or none at all (the model's own default, which may be more), isn't.
fn lower_effort(
    effort: Effort,
    provider: &DirectProvider,
    model: &str,
    caps: Option<&ModelCaps>,
    quirks: &Quirks,
) -> Option<Effort> {
    let now = reasoning_sent(effort, provider, model, caps, quirks)?;
    Effort::ALL
        .into_iter()
        .rev()
        .filter(|e| *e < effort)
        .find(|e| reasoning_sent(*e, provider, model, caps, quirks).is_some_and(|sent| sent != now))
}

/// The results of one answer's tool calls, `(id, output, ok)`, in the shape the wire wants:
/// one user message of `tool_result` blocks for Anthropic, a `tool` message each otherwise.
fn push_tool_results(
    history: &mut Vec<Value>,
    anthropic: bool,
    results: Vec<(String, String, bool)>,
) {
    if anthropic {
        let blocks: Vec<Value> = results
            .into_iter()
            .map(|(id, output, ok)| json!({ "type": "tool_result", "tool_use_id": id, "content": output, "is_error": !ok }))
            .collect();
        history.push(json!({ "role": "user", "content": blocks }));
    } else {
        for (id, output, _) in results {
            history.push(json!({ "role": "tool", "tool_call_id": id, "content": output }));
        }
    }
}

/// Whether Auto mode may run `cmd` without asking: a read-only command from a short list, run
/// as it is. No builds: `cargo check` runs the project's `build.rs` and takes `--config`, and
/// Auto lets an agent write both unasked, so a build is the agent's own code run without a card. The shell runs whatever else the line holds, so anything that chains, substitutes or
/// redirects is out, and so are the flags that make a listed tool write, delete or run commands.
#[cfg(test)]
fn is_safe_command(cmd: &str) -> bool {
    safe_line(cmd, &|| true)
}

/// `is_safe_command`, where `dashed` says whether the folder the command runs in holds a name
/// that starts with `-` (asked only for a word that starts with a glob, which can expand into one).
fn safe_line(cmd: &str, dashed: &dyn Fn() -> bool) -> bool {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.contains([';', '&', '|', '>', '<', '`', '\n', '\r']) || trimmed.contains("$(") {
        return false;
    }
    // cmd.exe drops `^` and expands `%VAR%` (and `%VAR:~0,0%` to nothing) before the program
    // sees its arguments: `rg --p^re=sh x` reaches rg as `--pre=sh`. Git Bash takes both as they
    // are, but which shell runs the line isn't this check's to know.
    if cfg!(windows) && trimmed.contains(['^', '%']) {
        return false;
    }
    let safe_prefixes = [
        "git status",
        "git diff",
        "git log",
        "git show",
        "git branch",
        "ls",
        "cat",
        "head",
        "tail",
        "grep",
        "rg",
        "find",
        "fd",
        "pwd",
        "which",
        "echo",
        "wc",
        "stat",
        "file",
    ];
    let Some(prefix) = safe_prefixes
        .iter()
        .find(|p| trimmed == **p || trimmed.starts_with(&format!("{p} ")))
    else {
        return false;
    };
    let words = shell_words(&trimmed[prefix.len()..]);
    // A glob the shell expands into names the agent chose: `rg x *` beside a file called
    // `--pre=sh` runs `sh`, `find . -d*` beside one called `-delete` deletes. A pattern that
    // starts with something fixed other than `-` (`src/*.rs`, `'*.rs'`) can't become a flag; one
    // that starts with the glob can only where a name in the folder starts with `-` (the agent's
    // calls run one at a time, so none is made between this look and the command).
    if words
        .iter()
        .any(|w| w.glob && (w.text.starts_with('-') || (w.glob_first && dashed())))
    {
        return false;
    }
    // The arguments as the program will see them, near enough: quotes and backslashes gone, so
    // `'-delete'` or `-de''lete` reads as `-delete`.
    let args: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
    // A cluster of short flags (`-df`) holding any of `letters`.
    let short = |a: &str, letters: &str| {
        a.starts_with('-') && !a.starts_with("--") && a.chars().skip(1).any(|c| letters.contains(c))
    };
    // A long flag, whole (`--output=x`) or as the abbreviation git takes for it (`--outp`,
    // `--unset` for `--unset-upstream`).
    let long = |a: &str, flags: &[&str]| {
        let name = a.split('=').next().unwrap_or(a);
        flags
            .iter()
            .any(|f| a.starts_with(f) || (name.len() > 3 && f.starts_with(name)))
    };
    if *prefix == "echo" {
        // Only `$NAME`: `${…}`, `$[…]` and `$'…'` evaluate what's in them, and
        // `${a:=x[$(cmd)]} $[a]` runs `cmd` with no `$(` in sight.
        if args.iter().any(|a| {
            let b = a.as_bytes();
            b.iter().enumerate().any(|(i, c)| {
                *c == b'$'
                    && !b
                        .get(i + 1)
                        .is_some_and(|n| n.is_ascii_alphabetic() || *n == b'_')
            })
        }) {
            return false;
        }
    } else if args.iter().any(|a| a.contains(['$', '{'])) {
        // The shell expands these into flags the checks below never see: `find . ${x:--delete}`.
        return false;
    }
    !args.iter().any(|a| match *prefix {
        "find" => matches!(
            *a,
            "-delete"
                | "-exec"
                | "-execdir"
                | "-ok"
                | "-okdir"
                | "-fprint"
                | "-fprint0"
                | "-fprintf"
                | "-fls"
        ),
        "fd" => short(a, "xX") || long(a, &["--exec", "--exec-batch"]),
        // Listing only: a name creates a branch, and these flags delete, move, copy or
        // retarget one.
        "git branch" => {
            !a.starts_with('-')
                || short(a, "dDmMcCfu")
                || long(
                    a,
                    &[
                        "--delete",
                        "--move",
                        "--copy",
                        "--force",
                        "--set-upstream",
                        "--set-upstream-to",
                        "--unset-upstream",
                        "--edit-description",
                        "--track",
                        "--no-track",
                    ],
                )
        }
        // Writes a file, or runs the programs the repository's config names for diffs.
        "git diff" | "git log" | "git show" => long(a, &["--output", "--ext-diff", "--textconv"]),
        // Programs of the caller's choosing: a preprocessor, and the one asked for a name.
        "rg" => long(a, &["--pre", "--hostname-bin"]),
        // Follows forever.
        "tail" => short(a, "fF") || long(a, &["--follow", "--retry"]),
        _ => false,
    })
}

/// A word of a command line, as a POSIX shell splits it.
struct Word {
    /// With its quotes and backslashes gone.
    text: String,
    /// It holds a `*`, `?` or `[` the shell expands (one not quoted or escaped).
    glob: bool,
    /// Its first character is one of those.
    glob_first: bool,
}

/// `line` split into words the way the shell does: whitespace outside quotes ends a word,
/// single quotes keep everything, double quotes and a backslash keep the next character.
fn shell_words(line: &str) -> Vec<Word> {
    let mut words = Vec::new();
    let mut cur: Option<Word> = None;
    let mut chars = line.chars();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        let word = || Word {
            text: String::new(),
            glob: false,
            glob_first: false,
        };
        match (quote, c) {
            (None, c) if c.is_whitespace() => words.extend(cur.take()),
            (None, '\\') => {
                let w = cur.get_or_insert_with(word);
                w.text.extend(chars.next());
            }
            (None, '\'' | '"') => {
                cur.get_or_insert_with(word);
                quote = Some(c);
            }
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') => {
                let w = cur.get_or_insert_with(word);
                w.text.extend(chars.next());
            }
            (None, '*' | '?' | '[') => {
                let w = cur.get_or_insert_with(word);
                w.glob = true;
                w.glob_first |= w.text.is_empty();
                w.text.push(c);
            }
            (_, c) => cur.get_or_insert_with(word).text.push(c),
        }
    }
    words.extend(cur);
    words
}

/// `is_safe_command`, for a command run in `cwd`: and nothing it names is a private file of the
/// user's (a key, a token) or a folder holding them, and git won't find a repository the agent
/// could have written itself.
fn is_safe_here(cmd: &str, cwd: &Path) -> bool {
    if !safe_line(cmd, &|| dashed_names(cwd)) {
        return false;
    }
    let trimmed = cmd.trim();
    // Git takes a folder holding `HEAD`, `objects` and `refs` for a repository (a bare one),
    // and runs the programs its `config` names (`core.fsmonitor` on `git status`). Outside a
    // `.git` folder those are ordinary files Auto writes without asking.
    if trimmed.starts_with("git ") && agent_made_repo(cwd) {
        return false;
    }
    // The words as a POSIX shell reads them, and as cmd.exe does (backslashes kept: on Windows
    // `C:\Users\me\.ssh\id_rsa` is a path, which the first reading turns into `C:Usersme.sshid_rsa`).
    // `echo`, `which` and `pwd` read no file: what they name is only printed.
    if ["echo", "which", "pwd"]
        .iter()
        .any(|p| trimmed == *p || trimmed.starts_with(&format!("{p} ")))
    {
        return true;
    }
    let posix = shell_words(trimmed).into_iter().skip(1).map(|w| w.text);
    let cmd = trimmed
        .split_whitespace()
        .skip(1)
        .map(|w| w.replace(['\'', '"'], ""));
    !posix.chain(cmd).any(|text| {
        let a = text.as_str();
        let value = match a.strip_prefix('-') {
            Some(flag) => match flag.split_once('=') {
                Some((_, v)) => v,
                None => return false,
            },
            None => a,
        };
        !value.is_empty() && private_path(&shell_path(glob_root(value), cwd))
    })
}

/// The folder a glob starts in, spelled as it is (`~/.ss?/id_rsa` is `~`, `../.*` is `..`,
/// `*.rs` is ``, the folder the command runs in): its fixed part, up to its last separator. A
/// word with no glob is itself. What the glob reaches is judged by that folder: one that holds a
/// private place or is in one (`private_path`) can expand into keys.
fn glob_root(word: &str) -> &str {
    match word.find(['*', '?', '[']) {
        None => word,
        Some(i) => match word[..i].rfind(['/', '\\']) {
            Some(0) => &word[..1],
            Some(sep) => &word[..sep],
            None => "",
        },
    }
}

/// Whether a name in `dir` starts with `-` (one a glob there could expand into a flag). A folder
/// that can't be read counts as one.
fn dashed_names(dir: &Path) -> bool {
    match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with('-')),
        Err(_) => true,
    }
}

/// The path a shell word names, run in `cwd`: `~` is the home folder (`~user` another's, whose
/// parent is above this home).
fn shell_path(word: &str, cwd: &Path) -> PathBuf {
    let home = trek_core::paths::home();
    match word.strip_prefix('~') {
        Some("") => home,
        Some(rest) if rest.starts_with('/') || rest.starts_with('\\') => {
            home.join(rest.trim_start_matches(['/', '\\']))
        }
        Some(_) => home.parent().map_or(home.clone(), Path::to_path_buf),
        None => tool_path(word, cwd),
    }
}

/// Whether git, run in `cwd`, would take a folder that isn't a `.git` one for its repository.
fn agent_made_repo(cwd: &Path) -> bool {
    for dir in cwd.ancestors() {
        if dir.join(".git").exists() {
            return false;
        }
        if dir.join("HEAD").is_file() && dir.join("objects").is_dir() && dir.join("refs").is_dir() {
            return dir
                .file_name()
                .is_none_or(|n| !n.to_string_lossy().eq_ignore_ascii_case(".git"));
        }
    }
    false
}

/// Where people keep keys and tokens, from the home folder.
const PRIVATE_IN_HOME: [&str; 24] = [
    ".ssh",
    ".aws",
    ".azure",
    ".gnupg",
    ".kube",
    ".docker",
    ".netrc",
    ".git-credentials",
    ".npmrc",
    ".pypirc",
    ".password-store",
    ".cargo/credentials",
    ".cargo/credentials.toml",
    ".config/gh",
    ".config/hub",
    ".config/gcloud",
    ".config/op",
    ".config/github-copilot",
    ".terraform.d",
    ".claude/.credentials.json",
    ".codex/auth.json",
    ".local/share/opencode/auth.json",
    "Library/Keychains",
    "Library/Cookies",
];

/// Whether reading `path` could read the user's keys or tokens: it's in one of the places they
/// keep them, or it holds one (`~/.config`, which holds `~/.config/gh`; the home folder and
/// above), so a search or a glob from there goes into them. The secrets a thread was handed
/// (`request_secret`) are its own to read.
fn private_path(path: &Path) -> bool {
    let path = crate::acp::resolve(path);
    let home = crate::acp::resolve(&trek_core::paths::home());
    // What Trek keeps of the owner's CV and drafts, for the bot it was given to.
    if path.starts_with(crate::acp::resolve(&trek_core::desk::store::root())) {
        return true;
    }
    PRIVATE_IN_HOME.iter().any(|p| {
        let place = crate::acp::resolve(&home.join(p));
        path.starts_with(&place) || place.starts_with(&path)
    })
}

/// Whether a read-only session may run `cmd`: what Auto would run unasked, less the builds, which
/// run the project's own code.
#[cfg(test)]
fn is_read_only_command(cmd: &str) -> bool {
    !cmd.trim_start().starts_with("cargo") && is_safe_command(cmd)
}

/// `is_read_only_command`, run in `cwd` (a leading glob is fine where no name starts with `-`).
pub(crate) fn is_read_only_here(cmd: &str, cwd: &Path) -> bool {
    !cmd.trim_start().starts_with("cargo") && safe_line(cmd, &|| dashed_names(cwd))
}

fn tool_display(name: &str, args_json: &str) -> (&'static str, String) {
    let parsed: Value = serde_json::from_str(args_json).unwrap_or(Value::Null);
    match name {
        "bash" => {
            let cmd = parsed
                .get("command")
                .and_then(|c| c.as_str())
                .unwrap_or(args_json);
            ("Run command", cmd.to_string())
        }
        "read_file" => {
            let path = parsed
                .get("path")
                .and_then(|p| p.as_str())
                .unwrap_or(args_json);
            ("Read", path.to_string())
        }
        "write_file" => {
            let path = parsed
                .get("path")
                .and_then(|p| p.as_str())
                .unwrap_or(args_json);
            ("Write", path.to_string())
        }
        "edit_file" => {
            let path = parsed
                .get("path")
                .and_then(|p| p.as_str())
                .unwrap_or(args_json);
            ("Edit", path.to_string())
        }
        "grep" => (
            "Search",
            parsed["pattern"].as_str().unwrap_or(args_json).to_string(),
        ),
        "glob" => (
            "Find files",
            parsed["pattern"].as_str().unwrap_or(args_json).to_string(),
        ),
        "list_dir" => ("List", parsed["path"].as_str().unwrap_or(".").to_string()),
        "web_fetch" => (
            "Fetch",
            parsed["url"].as_str().unwrap_or(args_json).to_string(),
        ),
        "mcp_list" => (
            "List tools",
            parsed["server"]
                .as_str()
                .unwrap_or("all servers")
                .to_string(),
        ),
        "mcp_call" => (
            "Use tool",
            format!(
                "{} {}",
                parsed["server"].as_str().unwrap_or_default(),
                parsed["tool"].as_str().unwrap_or_default()
            ),
        ),
        // The model's own few words on what the program does, else its first line.
        "script" => {
            let described = parsed["description"]
                .as_str()
                .map(str::trim)
                .filter(|d| !d.is_empty());
            let first_line = || {
                parsed["code"]
                    .as_str()
                    .and_then(|c| c.lines().map(str::trim).find(|l| !l.is_empty()))
            };
            let line = described.or_else(first_line).unwrap_or(args_json);
            ("Run script", line.to_string())
        }
        "transcript_search" => (
            trek_core::session_log::SEARCH_TITLE,
            parsed["query"].as_str().unwrap_or(args_json).to_string(),
        ),
        "transcript_read" => (
            trek_core::session_log::READ_TITLE,
            match (parsed["start"].as_u64(), parsed["end"].as_u64()) {
                (Some(a), Some(b)) => format!("lines {a}-{b}"),
                (Some(a), None) => format!("from line {a}"),
                (None, Some(b)) => format!("up to line {b}"),
                (None, None) => "the latest lines".to_string(),
            },
        ),
        _ => ("Tool", args_json.to_string()),
    }
}

#[allow(clippy::too_many_arguments)]
async fn ask_permission(
    title: &str,
    detail: &str,
    call: Option<Call>,
    events: &async_channel::Sender<AgentEvent>,
    commands: &async_channel::Receiver<Command>,
    kept: &mut VecDeque<Command>,
    shutdown: &mut bool,
) -> Result<Decision> {
    let request_id = format!("direct-perm-{}", next_id());
    events
        .send(AgentEvent::PermissionRequest {
            request_id: request_id.clone(),
            title: title.to_string(),
            detail: detail.to_string(),
            prompt: None,
            call,
        })
        .await?;

    // What arrives while the card is open (a steering message, a mode change) waits in `later`
    // and goes behind what was already kept once this is answered. Commands already in `kept`
    // can't answer this request, so only the channel is read here. Nor does a message answer it:
    // it may be another agent's, or sent before the card was on screen. The user's typed reply
    // declines the card itself (`Workspace::decline_for_reply`), ahead of its words, and says they
    // follow (`Command::Replying`).
    let mut later = Vec::new();
    let answer = loop {
        let cmd = match commands.recv().await {
            Ok(cmd) => cmd,
            Err(_) => {
                *shutdown = true;
                kept.extend(later);
                bail!("Commands channel closed");
            }
        };
        match cmd {
            Command::Respond {
                request_id: id,
                decision,
            } if id == request_id => break Ok(decision),
            Command::Interrupt => break Err(anyhow!(trek_core::store::interrupted())),
            Command::Shutdown => {
                *shutdown = true;
                break Err(anyhow!("Shutdown"));
            }
            other => later.push(other),
        }
    };
    kept.extend(later);
    events
        .send(AgentEvent::PermissionResolved { request_id })
        .await?;
    answer
}

/// Whether `write_file`/`edit_file` on `path_str` needs an answer first, and the key that
/// "allow for the session" is remembered under. In the project folder only Supervised asks; a
/// path outside it asks below Full access (a write there, like `~/.zshrc`, runs code later and
/// would get round the prompt `bash` has), and an allowance covers that one path only.
fn edit_permission(
    tool: &str,
    hand_holding: HandHolding,
    path_str: &str,
    cwd: &Path,
    allowed_for_session: &HashSet<String>,
) -> (bool, String) {
    let path = if Path::new(path_str).is_absolute() {
        PathBuf::from(path_str)
    } else {
        cwd.join(path_str)
    };
    if crate::acp::within(&path, cwd) {
        // Git's own folder isn't the project's files: its config and hooks name programs that
        // `git status` and `git diff` run, which Auto runs unasked. A write there asks like one
        // outside the project.
        if in_git_dir(&path, cwd) {
            let key = format!("{tool}:git:{}", path.display());
            let ask =
                hand_holding != HandHolding::FullAccess && !allowed_for_session.contains(&key);
            return (ask, key);
        }
        let ask = hand_holding == HandHolding::Supervised && !allowed_for_session.contains(tool);
        return (ask, tool.to_string());
    }
    let key = format!("{tool}:outside:{}", path.display());
    let ask = hand_holding != HandHolding::FullAccess && !allowed_for_session.contains(&key);
    (ask, key)
}

/// Whether `path`, in the project `cwd`, is inside a `.git` folder (the project's or a nested
/// repository's), however it's written: in any case (the Mac's and Windows' disks don't care),
/// as Windows also reads it (`.git.`, `.git `, `.git::$INDEX_ALLOCATION`, the short name
/// `GIT~1`), or through a link in the project that leads into one.
pub(crate) fn in_git_dir(path: &Path, cwd: &Path) -> bool {
    let named = |path: &Path, cwd: &Path| {
        path.strip_prefix(cwd)
            .unwrap_or(path)
            .components()
            .any(|c| c.as_os_str().to_str().is_some_and(git_dir_name))
    };
    named(path, cwd) || named(&crate::acp::resolve(path), &crate::acp::resolve(cwd))
}

/// Whether a file name is `.git` to Windows or to a disk that ignores case.
fn git_dir_name(name: &str) -> bool {
    let name = name.split(':').next().unwrap_or(name);
    let name = name.trim_end_matches(['.', ' ']);
    if name.eq_ignore_ascii_case(".git") {
        return true;
    }
    // 8.3 short names: `GIT~1`, `GIT~12`.
    name.get(..4)
        .is_some_and(|h| h.eq_ignore_ascii_case("git~"))
        && name.len() > 4
        && name[4..].bytes().all(|b| b.is_ascii_digit())
}

/// Whether a thread's level, by itself, asks before `tool` (`bash`, `mcp`, `web_fetch`,
/// `write_file` or `edit_file`) acts on `target`: and the card's title, and the key "allow for the
/// session" is remembered under.
fn level_asks(
    tool: &str,
    target: &str,
    cwd: &Path,
    hand_holding: HandHolding,
    allowed_for_session: &HashSet<String>,
) -> (bool, &'static str, String) {
    match tool {
        "bash" => {
            let need_ask = match hand_holding {
                HandHolding::FullAccess => false,
                HandHolding::Auto => {
                    !is_safe_here(target, cwd) && !allowed_for_session.contains(target)
                }
                HandHolding::AutoAcceptEdits | HandHolding::Supervised => {
                    !allowed_for_session.contains(target)
                }
            };
            (need_ask, "Run command", target.to_string())
        }
        // A tool on an MCP server that doesn't say it only reads (those don't come here below
        // Supervised). Auto trusts the servers of Trek's that ask the user themselves, and asks
        // about the rest, as it does for an ACP agent.
        "mcp" => {
            let server = target.split(' ').next().unwrap_or_default();
            let need_ask = match hand_holding {
                HandHolding::FullAccess => false,
                HandHolding::Auto => {
                    !crate::asks_for_itself(server) && !allowed_for_session.contains(target)
                }
                HandHolding::AutoAcceptEdits | HandHolding::Supervised => {
                    !allowed_for_session.contains(target)
                }
            };
            (need_ask, "Use tool", target.to_string())
        }
        // Public pages are like reading a file. An address inside this network isn't, and
        // Supervised asks about everything; an allowance covers the one address.
        "web_fetch" => {
            let need_ask = match hand_holding {
                HandHolding::FullAccess => false,
                HandHolding::Supervised => !allowed_for_session.contains(target),
                HandHolding::Auto | HandHolding::AutoAcceptEdits => {
                    web::is_private(target) && !allowed_for_session.contains(target)
                }
            };
            (need_ask, "Fetch page", target.to_string())
        }
        // Only reads of the user's keys and tokens come here (`private_read`).
        "read" => {
            let key = format!("read:{target}");
            let need_ask =
                hand_holding != HandHolding::FullAccess && !allowed_for_session.contains(&key);
            (need_ask, "Read file", key)
        }
        _ => {
            let (need_ask, key) =
                edit_permission(tool, hand_holding, target, cwd, allowed_for_session);
            let title = if tool == "write_file" {
                "Write file"
            } else {
                "Edit file"
            };
            (need_ask, title, key)
        }
    }
}

/// Whether a Direct session at `level` would ask about `call` with no rule to go by, nothing
/// allowed for the session yet: the Settings page's rule tester shows this.
pub fn level_would_ask(call: &Call, cwd: &Path, level: HandHolding) -> bool {
    let tool = match call.kind {
        RuleKind::Command => "bash",
        RuleKind::Edit => "write_file",
        RuleKind::Fetch => "web_fetch",
        RuleKind::Tool => "mcp",
    };
    level_asks(tool, &call.target, cwd, level, &HashSet::new()).0
}

/// The answer to `permitted`.
#[derive(Debug, PartialEq)]
enum Permit {
    Go,
    /// No: what the model is told.
    No(String),
}

/// Whether a rule has something to say that a session's own leave to skip asking mustn't get
/// round: a deny or an ask, in a read-only session whose reads don't ask.
fn rule_speaks(rules: &[PermissionRule], tool: &str, target: &str, cwd: &Path) -> bool {
    let call = crate::rules::direct_call(tool, target);
    matches!(
        crate::rules::ruling(rules, &[call], cwd, false),
        Ruling::Refuse { .. } | Ruling::Ask
    )
}

/// Whether `tool` (`bash`, `write_file` or `edit_file`) may go ahead on `target` (the command,
/// or the path): the `rules` in force for the session first, whatever the level; then asks the
/// user when `hand_holding` says to, and remembers "allow for the session".
#[allow(clippy::too_many_arguments)]
async fn permitted(
    rules: &[PermissionRule],
    tool: &str,
    target: &str,
    cwd: &Path,
    hand_holding: HandHolding,
    allowed_for_session: &mut HashSet<String>,
    events: &async_channel::Sender<AgentEvent>,
    commands: &async_channel::Receiver<Command>,
    kept: &mut VecDeque<Command>,
    shutdown: &mut bool,
) -> Result<Permit> {
    let call = crate::rules::direct_call(tool, target);
    let (level_ask, title, session_key) =
        level_asks(tool, target, cwd, hand_holding, allowed_for_session);
    let need_ask = match crate::rules::ruling(rules, std::slice::from_ref(&call), cwd, true) {
        Ruling::Refuse { message, note } => {
            events.send(AgentEvent::Notice(note)).await?;
            return Ok(Permit::No(message));
        }
        Ruling::Allow => false,
        // Every time: "allow for the session" doesn't get past a rule that says to ask.
        Ruling::Ask => true,
        Ruling::Level => level_ask,
    };
    if !need_ask {
        return Ok(Permit::Go);
    }
    Ok(
        match ask_permission(title, target, Some(call), events, commands, kept, shutdown).await? {
            Decision::Allow => Permit::Go,
            Decision::AllowForSession => {
                allowed_for_session.insert(session_key);
                Permit::Go
            }
            Decision::Deny => Permit::No("Permission denied by user".into()),
        },
    )
}

/// A read of `path` (`read_file`, or a search from it) that would reach the user's keys or
/// tokens (`private_path`) asks below Full access: with `web_fetch` unasked, a read is all it
/// takes to send them off. One `outside` text started (`BotSession::outside`) asks for anything
/// beyond its project: what it reads may be told to whoever wrote that. A bot never reads its
/// owner's CV this way (`own_apps::keeps`; `searched`: looked through, not read). `Some`: what to tell the
/// model, not permitted.
#[allow(clippy::too_many_arguments)]
async fn private_read(
    rules: &[PermissionRule],
    outside: bool,
    searched: bool,
    path: &str,
    cwd: &Path,
    hand_holding: HandHolding,
    allowed_for_session: &mut HashSet<String>,
    events: &async_channel::Sender<AgentEvent>,
    commands: &async_channel::Receiver<Command>,
    kept: &mut VecDeque<Command>,
    shutdown: &mut bool,
) -> Result<Option<String>> {
    let place = tool_path(path.trim(), cwd);
    use trek_core::permission_rules::own_apps;
    if own_apps::keeps(rules, &place, searched, crate::acp::within) {
        return Ok(Some(own_apps::KEPT.to_string()));
    }
    let beyond = outside && !crate::acp::within(&place, cwd);
    if !beyond && (hand_holding == HandHolding::FullAccess || !private_path(&place)) {
        return Ok(None);
    }
    Ok(
        match permitted(
            rules,
            "read",
            path,
            cwd,
            hand_holding,
            allowed_for_session,
            events,
            commands,
            kept,
            shutdown,
        )
        .await?
        {
            Permit::Go => None,
            Permit::No(why) => Some(why),
        },
    )
}

async fn execute_tool(
    name: &str,
    args_json: &str,
    cwd: &Path,
    read_only: bool,
    hand_holding: HandHolding,
    allowed_for_session: &mut HashSet<String>,
    options: &DirectOptions,
    script: bool,
    hub: &mcp::McpHub,
    background: &mut BackgroundGroups,
    events: &async_channel::Sender<AgentEvent>,
    commands: &async_channel::Receiver<Command>,
    kept: &mut VecDeque<Command>,
    shutdown: &mut bool,
) -> Result<(String, bool, Option<(u32, u32)>)> {
    let exec = options.executor.as_ref();
    let rules = crate::rules_for(options.bot.as_ref());
    let outside = options.bot.as_ref().is_some_and(|b| b.outside);
    // Valid JSON, and already fitted to the tool's schema (`prepare_calls`).
    let parsed: Value = serde_json::from_str(args_json).unwrap_or(Value::Null);
    let text_of = |key: &str| parsed.get(key).and_then(Value::as_str).unwrap_or_default();
    match name {
        "bash" => {
            let command = text_of("command").trim();
            if command.is_empty() {
                return Ok(("Error: empty command".into(), false, None));
            }
            // Read-only sessions can still look around: what can't change anything runs.
            if read_only && !is_read_only_here(command, cwd) {
                return Ok((
                    "Not run: this session is read-only, so bash only runs single commands that just read (git status, git log, git diff, git show, ls, cat, head, tail, grep, rg, find, wc, stat, file, which, pwd, echo), with no pipes or redirects. Use read_file, grep, glob and list_dir for the rest.".into(),
                    false,
                    None,
                ));
            }
            // A read-only session's reads don't ask, unless one names the user's keys or git
            // would read a repository the agent could have made.
            let asks = !read_only
                || hand_holding == HandHolding::Supervised
                || !is_safe_here(command, cwd)
                || rule_speaks(&rules, "bash", command, cwd);
            if asks
                && let Permit::No(why) = permitted(
                    &rules,
                    "bash",
                    command,
                    cwd,
                    hand_holding,
                    allowed_for_session,
                    events,
                    commands,
                    kept,
                    shutdown,
                )
                .await?
            {
                return Ok((why, false, None));
            }
            if !read_only && parsed["background"].as_bool() == Some(true) {
                let (out, ok) =
                    start_in_background(exec, command, cwd, background, commands, kept, shutdown)
                        .await?;
                return Ok((out, ok, None));
            }
            let timeout = parsed["timeout_s"]
                .as_u64()
                .map(|s| Duration::from_secs(s.clamp(1, MAX_COMMAND_TIMEOUT_S)))
                .or(options.command_timeout);
            // A limit the session has to keep holds for the command too.
            let timeout = match (timeout, options.deadline) {
                (Some(limit), Some(deadline)) => {
                    Some(limit.min(deadline.saturating_duration_since(Instant::now())))
                }
                (limit, _) => limit,
            };
            let (out, ok) = run_bash_command(
                exec, command, cwd, timeout, background, commands, kept, shutdown,
            )
            .await?;
            Ok((out, ok, None))
        }
        "read_file" => {
            if let Some(why) = private_read(
                &rules,
                outside,
                false,
                text_of("path"),
                cwd,
                hand_holding,
                allowed_for_session,
                events,
                commands,
                kept,
                shutdown,
            )
            .await?
            {
                return Ok((why, false, None));
            }
            let start = parsed["start_line"].as_u64().map(|s| s as usize);
            let end = parsed["end_line"].as_u64().map(|e| e as usize);
            let (out, ok) = run_read_file(
                exec,
                text_of("path"),
                start,
                end,
                cwd,
                &mut Waiting {
                    commands,
                    kept: &mut *kept,
                    shutdown: &mut *shutdown,
                },
            )
            .await?;
            Ok((out, ok, None))
        }
        "write_file" => {
            if read_only {
                return Ok((
                    "Permission denied: session is in read-only mode".into(),
                    false,
                    None,
                ));
            }
            let path_str = text_of("path");
            if let Permit::No(why) = permitted(
                &rules,
                "write_file",
                path_str,
                cwd,
                hand_holding,
                allowed_for_session,
                events,
                commands,
                kept,
                shutdown,
            )
            .await?
            {
                return Ok((why, false, None));
            }
            run_write_file(
                exec,
                path_str,
                text_of("content"),
                cwd,
                &mut Waiting {
                    commands,
                    kept: &mut *kept,
                    shutdown: &mut *shutdown,
                },
            )
            .await
        }
        "edit_file" => {
            if read_only {
                return Ok((
                    "Permission denied: session is in read-only mode".into(),
                    false,
                    None,
                ));
            }
            let path_str = text_of("path");
            if text_of("old_str").is_empty() {
                return Ok((
                    "Error: old_str is empty. To create a file or replace all of one, use write_file.".into(),
                    false,
                    None,
                ));
            }
            if let Permit::No(why) = permitted(
                &rules,
                "edit_file",
                path_str,
                cwd,
                hand_holding,
                allowed_for_session,
                events,
                commands,
                kept,
                shutdown,
            )
            .await?
            {
                return Ok((why, false, None));
            }
            run_edit_file(
                exec,
                path_str,
                text_of("old_str"),
                text_of("new_str"),
                parsed["replace_all"].as_bool() == Some(true),
                cwd,
                &mut Waiting {
                    commands,
                    kept: &mut *kept,
                    shutdown: &mut *shutdown,
                },
            )
            .await
        }
        "grep" | "glob" | "list_dir" => {
            if let Some(why) = private_read(
                &rules,
                outside,
                true,
                parsed["path"].as_str().unwrap_or("."),
                cwd,
                hand_holding,
                allowed_for_session,
                events,
                commands,
                kept,
                shutdown,
            )
            .await?
            {
                return Ok((why, false, None));
            }
            let mut waiting = Waiting {
                commands,
                kept: &mut *kept,
                shutdown: &mut *shutdown,
            };
            let (out, ok) = run_search(exec, name, &parsed, cwd, &mut waiting).await?;
            Ok((out, ok, None))
        }
        "web_fetch" => {
            let url = text_of("url").trim();
            if let Permit::No(why) = permitted(
                &rules,
                "web_fetch",
                url,
                cwd,
                hand_holding,
                allowed_for_session,
                events,
                commands,
                kept,
                shutdown,
            )
            .await?
            {
                return Ok((why, false, None));
            }
            // Every hop of a redirect answers to the user's rules, as the address asked for did.
            let cwd_owned = cwd.to_path_buf();
            let hop_allowed: web::HopCheck = std::sync::Arc::new(move |hop: &str| {
                let call = crate::rules::direct_call("web_fetch", hop);
                matches!(
                    crate::rules::ruling(&rules, &[call], &cwd_owned, true),
                    Ruling::Allow | Ruling::Level
                )
            });
            let fetched =
                until_stopped(web::fetch(url, hop_allowed), commands, kept, shutdown).await?;
            let (text, ok) = match fetched {
                Ok(text) => (text, true),
                Err(message) => (message, false),
            };
            let mut waiting = Waiting {
                commands,
                kept: &mut *kept,
                shutdown: &mut *shutdown,
            };
            Ok((fit_output(exec, text, false, &mut waiting).await?, ok, None))
        }
        "mcp_list" => {
            let server = parsed["server"].as_str();
            let (text, ok) = until_stopped(hub.listing(server), commands, kept, shutdown).await?;
            let mut waiting = Waiting {
                commands,
                kept: &mut *kept,
                shutdown: &mut *shutdown,
            };
            Ok((fit_output(exec, text, false, &mut waiting).await?, ok, None))
        }
        "mcp_call" => {
            let (server, tool_name) = (text_of("server"), text_of("tool"));
            let arguments = match &parsed["arguments"] {
                Value::Null => json!({}),
                Value::String(raw) => match repair::parse_args(raw).value() {
                    Some(v) => v.clone(),
                    None => {
                        return Ok((
                            "Error: arguments must be a JSON object.".to_string(),
                            false,
                            None,
                        ));
                    }
                },
                other => other.clone(),
            };
            let found =
                until_stopped(hub.tool(server, tool_name), commands, kept, shutdown).await?;
            let info = match found {
                Ok(info) => info,
                Err(message) => return Ok((message, false, None)),
            };
            if read_only && !info.read_only {
                return Ok((
                    format!(
                        "Not run: this session is read-only, and {server} doesn't say that {tool_name} only reads."
                    ),
                    false,
                    None,
                ));
            }
            let target = format!("{server} {tool_name}");
            let asks = !info.read_only
                || hand_holding == HandHolding::Supervised
                || rule_speaks(&rules, "mcp", &target, cwd);
            if asks
                && let Permit::No(why) = permitted(
                    &rules,
                    "mcp",
                    &target,
                    cwd,
                    hand_holding,
                    allowed_for_session,
                    events,
                    commands,
                    kept,
                    shutdown,
                )
                .await?
            {
                return Ok((why, false, None));
            }
            let (text, ok) = until_stopped(
                hub.call(server, tool_name, arguments),
                commands,
                kept,
                shutdown,
            )
            .await?;
            let mut waiting = Waiting {
                commands,
                kept: &mut *kept,
                shutdown: &mut *shutdown,
            };
            Ok((fit_output(exec, text, false, &mut waiting).await?, ok, None))
        }
        // A tool the session has on offer: a program whose calls run on the same executor. Its
        // approvals are asked here while it waits; a Stop drops it like it does a command, and the
        // calls it has in flight with it.
        "script" if script => {
            if read_only {
                return Ok((
                    "Permission denied: scripts are disabled in read-only mode".into(),
                    false,
                    None,
                ));
            }
            let code = parsed["code"].as_str().unwrap_or_default();
            if code.trim().is_empty() {
                return Ok(("Error: code parameter is required".into(), false, None));
            }
            let (to_session, mut from_script) = tokio::sync::mpsc::unbounded_channel();
            let tools = Arc::new(script::ScriptTools::new(
                options.executor.clone(),
                cwd.to_path_buf(),
                options.command_timeout,
                hand_holding != HandHolding::FullAccess || !rules.is_empty(),
                options.deadline,
                to_session,
            ));
            let mut limits = trek_script::ScriptLimits {
                log_dir: options.script_log_dir.clone(),
                ..Default::default()
            };
            // Within the session's time limit too: the program stops with it.
            if let Some(deadline) = options.deadline {
                limits.wall_clock = limits
                    .wall_clock
                    .min(deadline.saturating_duration_since(Instant::now()));
            }
            let run = trek_script::run_script(code, tools, limits);
            tokio::pin!(run);
            let result = loop {
                tokio::select! {
                    result = &mut run => break result,
                    Some(said) = from_script.recv() => {
                        let ask = match said {
                            script::ToSession::Approval(ask) => ask,
                            // The executor is gone: the program ends here (`run` dropped), and
                            // the turn with it, as it would for one of the model's own calls.
                            script::ToSession::Gone(reason) => {
                                return Err(ExecutorGone(reason).into());
                            }
                        };
                        let answer = permitted(
                            &crate::rules_for(options.bot.as_ref()),
                            ask.tool,
                            &ask.target,
                            cwd,
                            hand_holding,
                            allowed_for_session,
                            events,
                            commands,
                            kept,
                            shutdown,
                        )
                        .await?;
                        background.declined |= answer != Permit::Go;
                        let _ = ask.reply.send(answer == Permit::Go);
                    }
                    cmd = commands.recv() => keep_command(cmd, kept, shutdown)?,
                }
            };
            if let Some(o) = &options.observer {
                o.script_result(&result);
            }
            let ok = result.error.is_none() && !result.timed_out;
            Ok((result.to_model_text(), ok, None))
        }
        unknown => Ok((
            format!("Error: tool '{unknown}' does not exist in this session."),
            false,
            None,
        )),
    }
}

/// `run` to its end, unless a Stop (or shutdown) comes first: then it's dropped (a command and
/// what it started end with it) and this is the error. A message, a model or an access level
/// sent meanwhile waits in `kept`.
async fn until_stopped<T>(
    run: impl std::future::Future<Output = T>,
    commands: &async_channel::Receiver<Command>,
    kept: &mut VecDeque<Command>,
    shutdown: &mut bool,
) -> Result<T> {
    tokio::pin!(run);
    loop {
        tokio::select! {
            // What's already waiting comes first, even when `run` has ended too.
            biased;
            cmd = commands.recv() => keep_command(cmd, kept, shutdown)?,
            res = &mut run => return Ok(res),
        }
    }
}

/// Most of a tool's output the model is told, in bytes. The rest is saved where it can look.
const MAX_OUT: usize = 30_000;
/// Longest a command may ask to run for.
const MAX_COMMAND_TIMEOUT_S: u64 = 3_600;

/// `text`, or if it's too long, its start and end around a note saying where all of it is. A
/// command's end matters most (that's where the build error is); a listing's or a page's, its start.
async fn fit_output(
    exec: &dyn ToolExecutor,
    text: String,
    keep_end: bool,
    waiting: &mut Waiting<'_>,
) -> Result<String> {
    if text.len() <= MAX_OUT {
        return Ok(text);
    }
    let (head, tail) = if keep_end {
        (MAX_OUT / 5, MAX_OUT * 4 / 5)
    } else {
        (MAX_OUT * 4 / 5, MAX_OUT / 5)
    };
    let mut head_end = head;
    while !text.is_char_boundary(head_end) {
        head_end -= 1;
    }
    let mut tail_start = text.len() - tail;
    while !text.is_char_boundary(tail_start) {
        tail_start += 1;
    }
    let path = exec
        .temp_dir()
        .join("trek-output")
        .join(format!("{}.txt", next_id()));
    // The file outlives the session's secrets: what a command printed of one doesn't go in it.
    let mut kept_text = text.clone();
    trek_core::session_secrets::scrub_string(&mut kept_text, &trek_core::session_secrets::known());
    let saved = waiting.on(exec.write(&path, kept_text.as_bytes())).await?;
    let cut = tail_start - head_end;
    let note = match saved {
        Ok(()) => format!(
            "[… {cut} bytes cut here. All of it is in {}: read_file pages through it and grep searches it.]",
            path.display()
        ),
        Err(_) => format!("[… {cut} bytes cut here.]"),
    };
    Ok(format!(
        "{}\n\n{note}\n\n{}",
        &text[..head_end],
        &text[tail_start..]
    ))
}

/// How long a command runs before it makes way for a message of the user's (`Command::MakeWay`):
/// one that ends by itself in a moment isn't worth leaving.
const LEAVE_AFTER: Duration = if cfg!(test) {
    Duration::from_millis(200)
} else {
    crate::STEER_GRACE
};

/// `command` run to its end, or, where it can be, left running so the model reads a message of the
/// user's (`Ran::Left`). Asked for it now (`Command::ReadNow`), one that can't be is stopped.
async fn run_or_make_way(
    exec: &dyn ToolExecutor,
    command: &str,
    cwd: &Path,
    timeout: Option<Duration>,
    log: &Path,
    commands: &async_channel::Receiver<Command>,
    kept: &mut VecDeque<Command>,
    shutdown: &mut bool,
) -> Result<Result<Ran>> {
    let (leave, told) = tokio::sync::oneshot::channel();
    // Its file is made the moment it's to be left, and handed over. With nowhere to write what
    // it goes on to say it can't be left: Send now then stops it in the same press.
    let open = || {
        std::fs::create_dir_all(log.parent()?).ok()?;
        std::fs::File::create(log).ok()
    };
    let mut leave = Some(leave).filter(|_| exec.is_local());
    let run = exec.exec_or_leave(command, cwd, timeout, told);
    tokio::pin!(run);
    let began = Instant::now();
    loop {
        tokio::select! {
            res = &mut run => return Ok(res),
            cmd = commands.recv() => {
                let waits = kept.iter().any(|c| matches!(c, Command::Prompt { .. }));
                let make_way = match &cmd {
                    Ok(Command::MakeWay) => waits && began.elapsed() >= LEAVE_AFTER,
                    Ok(Command::ReadNow) => waits,
                    _ => false,
                };
                // Asked again after that, it's as if it couldn't be left.
                let file = (make_way && leave.is_some()).then(open).flatten();
                match (file, &mut leave) {
                    (Some(file), leave) => _ = leave.take().map(|tx| tx.send(file)),
                    (None, _) => keep_command(cmd, kept, shutdown)?,
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_bash_command(
    exec: &dyn ToolExecutor,
    command: &str,
    cwd: &Path,
    timeout: Option<Duration>,
    background: &mut BackgroundGroups,
    commands: &async_channel::Receiver<Command>,
    kept: &mut VecDeque<Command>,
    shutdown: &mut bool,
) -> Result<(String, bool)> {
    let log = exec
        .temp_dir()
        .join("trek-output")
        .join(format!("left-running-{}.log", next_id()));
    let ran =
        match run_or_make_way(exec, command, cwd, timeout, &log, commands, kept, shutdown).await? {
            Ok(Ran::Done(ran)) => ran,
            Ok(Ran::Left { stop, so_far, held }) => {
                background.held.push(held);
                background.left = true;
                return Ok((left_running(&stop, &so_far, &log), true));
            }
            Err(e) if e.downcast_ref::<ExecutorGone>().is_some() => return Err(e),
            Err(e) => return Ok((format!("Failed to execute command: {e:#}"), false)),
        };
    let ok = ran.success();
    let mut out = ran.stdout;
    if !ran.stderr.is_empty() {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&ran.stderr);
    }
    let mut waiting = Waiting {
        commands,
        kept,
        shutdown,
    };
    let mut out = fit_output(exec, out, true, &mut waiting).await?;
    let mut ending = |line: String| {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&line);
    };
    if ran.timed_out {
        ending(match timeout {
            Some(limit) => format!(
                "[Command timed out after {} seconds and was stopped. If it needs longer, run it again with a larger timeout_s (up to {MAX_COMMAND_TIMEOUT_S}), or with background set to true.]",
                limit.as_secs()
            ),
            None => "[Command timed out and was stopped]".to_string(),
        });
    } else {
        // Without this a failure can read as success: `which x` says nothing at all.
        match ran.exit_code {
            Some(0) => {}
            Some(code) => ending(format!("[exit code {code}]")),
            None => ending("[ended by a signal]".to_string()),
        }
    }
    if out.trim().is_empty() {
        out = "(Command finished with no output)".to_string();
    }
    Ok((out, ok))
}

/// What the model is told of a command left running for the user's message.
fn left_running(stop: &str, so_far: &str, log: &Path) -> String {
    let mut out = format!(
        "[Still running, in the background now: the user sent a message, and it comes next. The command goes on as it was. All its output goes to {}: read it with read_file, and once it has ended the last line says how. Don't run it again. To stop it: {stop}]",
        log.display()
    );
    let mut from = so_far.len().saturating_sub(MAX_OUT / 5);
    while !so_far.is_char_boundary(from) {
        from += 1;
    }
    let said = so_far[from..].trim_end();
    if !said.is_empty() {
        out.push_str("\n\nOutput so far:\n");
        out.push_str(said);
    }
    out
}

/// Starts `command` and doesn't wait for it: its output goes to a file, and it stays running until
/// the model stops it or the session ends.
///
/// In Git Bash on Windows the shell's `$$` is a process group of Git Bash's own, which its `kill`
/// ends whole, as on a Mac: `taskkill /T` goes by Windows' parent ids, and loses what a Git Bash
/// program that runs another (`npm`'s script, a `sleep` after an `echo`) leaves behind. Trek ends
/// it with the session by the job it's held in (see `executor::Held`).
async fn start_in_background(
    exec: &dyn ToolExecutor,
    command: &str,
    cwd: &Path,
    background: &mut BackgroundGroups,
    commands: &async_channel::Receiver<Command>,
    kept: &mut VecDeque<Command>,
    shutdown: &mut bool,
) -> Result<(String, bool)> {
    let log = exec
        .temp_dir()
        .join("trek-output")
        .join(format!("background-{}.log", next_id()));
    let shown = log.display().to_string();
    let mut waiting = Waiting {
        commands,
        kept,
        shutdown,
    };
    if let Err(e) = waiting.on(exec.write(&log, b"")).await? {
        return Ok((format!("Failed to start in the background: {e:#}"), false));
    }
    let cmd_exe = exec.is_local() && cfg!(windows) && !executor::runs_git_bash();
    let wrapped = if cmd_exe {
        format!("start \"\" /b cmd /c \"{command} > \"{shown}\" 2>&1\"")
    } else {
        format!(
            "( {command}\n) > {} 2>&1 < /dev/null &\necho \"$$\"",
            search::quote(&shown)
        )
    };
    let (ran, held) = match waiting
        .on(exec.exec_background(&wrapped, cwd, Some(Duration::from_secs(10))))
        .await?
    {
        Ok(ran) => ran,
        Err(e) if e.downcast_ref::<ExecutorGone>().is_some() => return Err(e),
        Err(e) => return Ok((format!("Failed to start in the background: {e:#}"), false)),
    };
    background.held.push(held);
    if !ran.success() {
        return Ok((
            format!(
                "Failed to start in the background: {}{}",
                ran.stdout, ran.stderr
            ),
            false,
        ));
    }
    let Some(group) = ran.stdout.trim().parse::<i32>().ok() else {
        background.unnamed = true;
        return Ok((
            format!(
                "Started in the background. Its output goes to {shown}: read it with read_file."
            ),
            true,
        ));
    };
    background.groups.push(group);
    // Trek ending, or a later launch finding it left over, ends it too. Not Git Bash's group on
    // Windows, which is no Windows process id: its job ends with Trek.
    if exec.is_local() && cfg!(unix) {
        trek_core::procs::register(group);
    }
    Ok((
        format!(
            "Started in the background as process group {group}. Its output goes to {shown}: read it with read_file. To stop it: kill -- -{group}"
        ),
        true,
    ))
}

/// A tool's way to hear a Stop while it waits on the executor (see `until_stopped`): a read or
/// write the sandbox never answers mustn't hold the turn.
struct Waiting<'a> {
    commands: &'a async_channel::Receiver<Command>,
    kept: &'a mut VecDeque<Command>,
    shutdown: &'a mut bool,
}

impl Waiting<'_> {
    async fn on<T>(&mut self, run: impl std::future::Future<Output = T>) -> Result<T> {
        until_stopped(run, self.commands, self.kept, self.shutdown).await
    }
}

/// `path_str` as the executor gets it: relative paths are in `cwd`.
fn tool_path(path_str: &str, cwd: &Path) -> PathBuf {
    if Path::new(path_str).is_absolute() {
        PathBuf::from(path_str)
    } else {
        cwd.join(path_str)
    }
}

/// A file's text through `exec`: `Err` is what to tell the model (the file isn't there or isn't
/// text), and the outer `Err` an executor that's gone.
async fn read_text(
    exec: &dyn ToolExecutor,
    path: &Path,
    path_str: &str,
    waiting: &mut Waiting<'_>,
) -> Result<std::result::Result<String, String>> {
    match waiting.on(exec.read(path)).await? {
        Ok(Some(bytes)) => Ok(String::from_utf8(bytes).map_err(|_| {
            format!(
                "Error reading {path_str}: stream did not contain valid UTF-8. It's a binary file, so use a command that understands its format."
            )
        })),
        Ok(None) => Ok(Err(format!("File not found: {path_str}"))),
        Err(e) if e.downcast_ref::<ExecutorGone>().is_some() => Err(e),
        Err(e) => Ok(Err(format!("Error reading {path_str}: {e:#}"))),
    }
}

/// Most lines one `read_file` returns.
const READ_LINES: usize = 2_000;
/// Most bytes it returns, whatever the lines.
const READ_BYTES: usize = 50_000;
/// A longer line is cut: one minified line can fill a context by itself.
const READ_LINE: usize = 2_000;

async fn run_read_file(
    exec: &dyn ToolExecutor,
    path_str: &str,
    start_line: Option<usize>,
    end_line: Option<usize>,
    cwd: &Path,
    waiting: &mut Waiting<'_>,
) -> Result<(String, bool)> {
    let path = tool_path(path_str, cwd);
    // Models read folders all the time. It isn't worth an error to say what they wanted to know.
    if exec.is_local() && path.is_dir() {
        let (listing, ok) = list_folder(exec, &path, path_str, cwd, waiting).await?;
        return Ok((format!("{path_str} is a folder. It holds:\n{listing}"), ok));
    }
    let content = match read_text(exec, &path, path_str, waiting).await? {
        Ok(c) => c,
        Err(message) if message.to_lowercase().contains("is a directory") => {
            let (listing, ok) = list_folder(exec, &path, path_str, cwd, waiting).await?;
            return Ok((format!("{path_str} is a folder. It holds:\n{listing}"), ok));
        }
        Err(message) => return Ok((message, false)),
    };
    let lines: Vec<&str> = content.lines().collect();
    if lines.is_empty() {
        return Ok(("(File is empty)".to_string(), true));
    }
    let start = start_line.unwrap_or(1).max(1) - 1;
    let end = end_line.unwrap_or(lines.len()).min(lines.len());
    if start >= lines.len() {
        return Ok((
            format!(
                "Start line {} is beyond end of file ({} lines)",
                start + 1,
                lines.len()
            ),
            false,
        ));
    }
    if end <= start {
        return Ok((
            format!(
                "End line {} is before start line {}",
                end_line.unwrap_or(lines.len()),
                start + 1
            ),
            false,
        ));
    }
    let mut out = String::new();
    let mut shown_to = start;
    let mut clipped = false;
    for (idx, line) in lines[start..end].iter().enumerate() {
        if idx == READ_LINES || out.len() >= READ_BYTES {
            break;
        }
        let number = start + idx + 1;
        if line.len() > READ_LINE {
            clipped = true;
            out.push_str(&format!("{number:4} | {}\n", clip_chars(line, READ_LINE)));
        } else {
            out.push_str(&format!("{number:4} | {line}\n"));
        }
        shown_to = number;
    }
    if shown_to < end {
        out.push_str(&format!(
            "(Showing lines {}-{shown_to} of {}. To read on, call read_file with start_line {}.)\n",
            start + 1,
            lines.len(),
            shown_to + 1
        ));
    } else if end == lines.len() && start > 0 {
        out.push_str(&format!("(End of file: {} lines.)\n", lines.len()));
    } else if end < lines.len() {
        out.push_str(&format!("(The file has {} lines.)\n", lines.len()));
    }
    if clipped {
        out.push_str("(Lines ending in … were cut. Use grep or bash to see the rest of them.)\n");
    }
    Ok((out, true))
}

/// What's in a folder, for `read_file` on one and for `list_dir`.
async fn list_folder(
    exec: &dyn ToolExecutor,
    path: &Path,
    path_str: &str,
    cwd: &Path,
    waiting: &mut Waiting<'_>,
) -> Result<(String, bool)> {
    let (listing, ok) = if exec.is_local() {
        let path = path.to_path_buf();
        match waiting
            .on(tokio::task::spawn_blocking(move || search::list(&path)))
            .await?
        {
            Ok(Ok(text)) => (text, true),
            Ok(Err(message)) => (message, false),
            Err(e) => (format!("Error listing {path_str}: {e}"), false),
        }
    } else {
        let command = search::list_command(&path.display().to_string());
        remote_listing(exec, &command, cwd, "(Empty folder)", waiting).await?
    };
    Ok((listing, ok))
}

/// A search's command run in a sandbox: its lines, `empty` when there are none.
async fn remote_listing(
    exec: &dyn ToolExecutor,
    command: &str,
    cwd: &Path,
    empty: &str,
    waiting: &mut Waiting<'_>,
) -> Result<(String, bool)> {
    let ran = match waiting
        .on(exec.exec(command, cwd, Some(Duration::from_secs(60))))
        .await?
    {
        Ok(ran) => ran,
        Err(e) if e.downcast_ref::<ExecutorGone>().is_some() => return Err(e),
        Err(e) => return Ok((format!("Error: {e:#}"), false)),
    };
    if ran.stdout.trim().is_empty() {
        return Ok(if ran.stderr.trim().is_empty() {
            (empty.to_string(), true)
        } else {
            (format!("Error: {}", ran.stderr.trim()), false)
        });
    }
    let lines = ran.stdout.lines().count();
    let mut out = ran.stdout;
    if lines > search::MAX_RESULTS {
        out.push_str("(There are more: narrow it down.)\n");
    }
    Ok((out, true))
}

/// `grep`, `glob` or `list_dir`.
async fn run_search(
    exec: &dyn ToolExecutor,
    tool: &str,
    args: &Value,
    cwd: &Path,
    waiting: &mut Waiting<'_>,
) -> Result<(String, bool)> {
    let path_str = args["path"].as_str().unwrap_or(".").trim();
    let root = match path_str {
        "" | "." => cwd.to_path_buf(),
        given => tool_path(given, cwd),
    };
    let pattern = args["pattern"].as_str().unwrap_or_default().to_string();
    if tool != "list_dir" && pattern.is_empty() {
        return Ok((format!("Error: {tool} needs a pattern."), false));
    }
    if exec.is_local() && !root.exists() {
        return Ok((format!("Error: {path_str} doesn't exist."), false));
    }
    if tool == "list_dir" {
        return list_folder(exec, &root, path_str, cwd, waiting).await;
    }
    let glob_filter = args["glob"].as_str().map(str::to_string);
    let case_insensitive = args["case_insensitive"].as_bool() == Some(true);
    let (out, ok) = if exec.is_local() {
        let tool = tool.to_string();
        let done = waiting
            .on(tokio::task::spawn_blocking(move || {
                if tool == "grep" {
                    search::grep(&root, &pattern, glob_filter.as_deref(), case_insensitive)
                } else {
                    search::glob(&root, &pattern)
                }
            }))
            .await?;
        match done {
            Ok(Ok(text)) => (text, true),
            Ok(Err(message)) => (message, false),
            Err(e) => (format!("Error: the search failed: {e}"), false),
        }
    } else {
        let root = root.display().to_string();
        let (command, empty) = if tool == "grep" {
            (
                search::grep_command(&root, &pattern, glob_filter.as_deref(), case_insensitive),
                "No matches.".to_string(),
            )
        } else {
            (
                search::glob_command(&root, &pattern),
                format!("No files match {pattern}."),
            )
        };
        remote_listing(exec, &command, cwd, &empty, waiting).await?
    };
    Ok((fit_output(exec, out, false, waiting).await?, ok))
}

async fn run_write_file(
    exec: &dyn ToolExecutor,
    path_str: &str,
    content: &str,
    cwd: &Path,
    waiting: &mut Waiting<'_>,
) -> Result<(String, bool, Option<(u32, u32)>)> {
    let path = tool_path(path_str, cwd);
    let added = content.lines().count() as u32;
    match waiting.on(exec.write(&path, content.as_bytes())).await? {
        Ok(()) => Ok((
            format!("Successfully wrote {added} lines to {path_str}"),
            true,
            Some((added, 0)),
        )),
        Err(e) if e.downcast_ref::<ExecutorGone>().is_some() => Err(e),
        Err(e) => Ok((format!("Error writing {path_str}: {e:#}"), false, None)),
    }
}

async fn run_edit_file(
    exec: &dyn ToolExecutor,
    path_str: &str,
    old_str: &str,
    new_str: &str,
    replace_all: bool,
    cwd: &Path,
    waiting: &mut Waiting<'_>,
) -> Result<(String, bool, Option<(u32, u32)>)> {
    if old_str == new_str {
        return Ok((
            "Error: old_str and new_str are the same, so there's nothing to change.".to_string(),
            false,
            None,
        ));
    }
    let path = tool_path(path_str, cwd);
    let content = match read_text(exec, &path, path_str, waiting).await? {
        Ok(c) => c,
        Err(message) => return Ok((message, false, None)),
    };
    let found = match edit::locate(path_str, &content, old_str, new_str, replace_all) {
        edit::Outcome::Found(found) => found,
        edit::Outcome::Ambiguous { count, lines } => {
            let places: Vec<String> = lines.iter().map(usize::to_string).collect();
            return Ok((
                format!(
                    "Error: old_str matched {count} times in {path_str} (lines {}). Add the lines around it so it matches one place, or set replace_all to true.",
                    places.join(", ")
                ),
                false,
                None,
            ));
        }
        edit::Outcome::NotFound(message) => return Ok((message, false, None)),
    };
    let updated = edit::apply(&content, &found);
    match waiting.on(exec.write(&path, updated.as_bytes())).await? {
        Ok(()) => {
            let places = found.ranges.len() as u32;
            let removed = old_str.lines().count() as u32 * places;
            let added = new_str.lines().count() as u32 * places;
            let mut message = format!("Successfully edited {path_str}");
            if places > 1 {
                message.push_str(&format!(" ({places} places)"));
            }
            if let Some(how) = found.how {
                message.push_str(&format!(
                    ". old_str only matched after allowing for {how}: check the result"
                ));
            }
            let (first, _) = found.ranges[0];
            message.push_str(":\n");
            message.push_str(&edit::snippet(&updated, first, found.replacements[0].len()));
            Ok((message, true, Some((added, removed))))
        }
        Err(e) if e.downcast_ref::<ExecutorGone>().is_some() => Err(e),
        Err(e) => Ok((
            format!("Error writing edits to {path_str}: {e:#}"),
            false,
            None,
        )),
    }
}

/// OpenAI-style providers known to take `stream_options.include_usage` (a final chunk with the
/// request's usage; Google's OpenAI-compatible endpoint documents it too). Others aren't sent it
/// (Mistral turns down fields it doesn't know); usage they send anyway is still counted.
const REPORTS_USAGE: &[&str] = &["openai", "openrouter", "deepseek", "xai", "groq", "google"];

/// Take in what an Anthropic stream event says about usage: `message_start` has the input
/// side (and output so far), `message_delta` the running output count. `long_writes`: how many
/// of the cache writes were 1-hour ones (`cache_creation`), priced apart.
fn anthropic_usage(v: &Value, usage: &mut TokenUsage, long_writes: &mut u64) {
    let u = match v["type"].as_str() {
        Some("message_start") => &v["message"]["usage"],
        Some("message_delta") => &v["usage"],
        _ => return,
    };
    let set = |n: &Value, field: &mut u64| {
        if let Some(n) = TokenUsage::count(n) {
            *field = n;
        }
    };
    set(&u["input_tokens"], &mut usage.input);
    set(&u["output_tokens"], &mut usage.output);
    set(&u["cache_read_input_tokens"], &mut usage.cache_read);
    set(&u["cache_creation_input_tokens"], &mut usage.cache_write);
    set(
        &u["cache_creation"]["ephemeral_1h_input_tokens"],
        long_writes,
    );
}

/// An OpenAI-style chunk's `usage` (the last chunk, when asked for), and its cost when the
/// provider says (OpenRouter's `cost`). Prompt tokens include cached ones and cache writes,
/// which are counted apart here; output is all the model wrote, reasoning included (providers
/// that leave reasoning out of `completion_tokens` still count it in `total_tokens`).
fn openai_usage(v: &Value) -> Option<(TokenUsage, Option<f64>)> {
    let u = v.get("usage").filter(|u| u.is_object())?;
    let n = |v: &Value| TokenUsage::count(v).unwrap_or(0);
    let prompt = n(&u["prompt_tokens"]);
    let details = &u["prompt_tokens_details"];
    let cached = n(&details["cached_tokens"]).min(prompt);
    let written = n(&details["cache_write_tokens"]).min(prompt - cached);
    let completion = n(&u["completion_tokens"]);
    let output = completion.max(n(&u["total_tokens"]).saturating_sub(prompt));
    let t = TokenUsage {
        input: prompt - cached - written,
        output,
        cache_read: cached,
        cache_write: written,
    };
    (!t.is_empty()).then_some((t, u["cost"].as_f64()))
}

/// A user message for `wire`. Without images the content is a plain string; with images it's
/// Anthropic image blocks before the text, or OpenAI `image_url` data URLs after it.
/// Unreadable images are skipped and reported.
fn user_message(
    wire: Wire,
    text: &str,
    images: &[PathBuf],
    caps: Option<&ModelCaps>,
) -> (Value, Vec<Said>) {
    let mut errors = Vec::new();
    let mut loaded = Vec::new();
    // Sent anyway, the whole request would be refused or the picture silently ignored.
    if !images.is_empty() && caps.and_then(|c| c.images) == Some(false) {
        let unseen = images
            .iter()
            .map(|p| said!("error-image-unseen", path = p.display().to_string()))
            .collect();
        return (json!({ "role": "user", "content": text }), unseen);
    }
    for path in images {
        match load_image(path) {
            Ok(img) => loaded.push(img),
            Err(e) => errors.push(crate::error_said(&e)),
        }
    }
    if loaded.is_empty() {
        return (json!({ "role": "user", "content": text }), errors);
    }
    let content: Vec<Value> = match wire {
        Wire::Anthropic => loaded
            .into_iter()
            .map(|(media_type, data)| json!({ "type": "image", "source": { "type": "base64", "media_type": media_type, "data": data } }))
            .chain([json!({ "type": "text", "text": text })])
            .collect(),
        _ => [json!({ "type": "text", "text": text })]
            .into_iter()
            .chain(loaded.into_iter().map(|(media_type, data)| {
                json!({ "type": "image_url", "image_url": { "url": format!("data:{media_type};base64,{data}") } })
            }))
            .collect(),
    };
    (json!({ "role": "user", "content": content }), errors)
}

/// Split an SSE byte stream into `data:` payloads.
fn sse_events(buf: &mut Vec<u8>) -> Vec<String> {
    let mut out = Vec::new();
    loop {
        let lf = buf.windows(2).position(|w| w == b"\n\n").map(|i| (i, 2));
        let crlf = buf
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .map(|i| (i, 4));
        let Some((pos, end)) = lf.into_iter().chain(crlf).min_by_key(|(i, _)| *i) else {
            break;
        };
        let block: Vec<u8> = buf.drain(..pos + end).collect();
        let text = String::from_utf8_lossy(&block[..pos]);
        let data = text
            .lines()
            .filter_map(|line| {
                line.strip_prefix("data:")
                    .map(|s| s.strip_prefix(' ').unwrap_or(s))
            })
            .collect::<Vec<_>>()
            .join("\n");
        if !data.is_empty() {
            out.push(data);
        }
    }
    out
}

/// Whether this call was a wait of Trek's own that ended early because the user wrote. Only what
/// Trek's servers say counts: the words in a file, a page or another server's answer don't.
fn wait_was_cut(name: &str, arguments: &str, output: &str) -> bool {
    if name != "mcp_call" || !output.contains(trek_ipc::WAIT_CUT) {
        return false;
    }
    let call: Value = serde_json::from_str(arguments).unwrap_or_default();
    let wait = match call["server"].as_str() {
        // Its waits say it in a `note`; a thread read back may quote it anywhere else.
        Some(trek_core::orchestrate::SERVER) => {
            let said: Value = serde_json::from_str(output).unwrap_or_default();
            return (said["note"].as_str()).is_some_and(|n| n.starts_with(trek_ipc::WAIT_CUT));
        }
        Some(trek_ipc::browser::SERVER) => "browser_wait",
        Some(crate::COMPUTER_SERVER) => "wait",
        Some("trek-simulator") => "sim_wait",
        Some("trek-android") => "android_wait",
        Some("trek-phone") => "phone_wait",
        _ => return false,
    };
    call["tool"] == wait && output.starts_with(trek_ipc::WAIT_CUT)
}

/// What was under way is dropped for a message the user wants read now (`Command::ReadNow`): the
/// turn goes on with it.
#[derive(Debug)]
struct ReadFirst;

impl std::fmt::Display for ReadFirst {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(crate::STOPPED_TO_READ)
    }
}

impl std::error::Error for ReadFirst {}

fn keep_command(
    cmd: Result<Command, async_channel::RecvError>,
    kept: &mut VecDeque<Command>,
    shutdown: &mut bool,
) -> Result<()> {
    match cmd {
        Ok(Command::Interrupt) => bail!(trek_core::store::interrupted()),
        // Nothing here can go on without being waited for.
        Ok(Command::MakeWay | Command::Warm) => Ok(()),
        Ok(Command::ReadNow) => {
            if kept.iter().any(|c| matches!(c, Command::Prompt { .. })) {
                return Err(ReadFirst.into());
            }
            Ok(())
        }
        Ok(Command::Shutdown) | Err(_) => {
            *shutdown = true;
            bail!(trek_core::store::interrupted())
        }
        Ok(cmd) => {
            kept.push_back(cmd);
            Ok(())
        }
    }
}

async fn send_request(
    req: reqwest::RequestBuilder,
    commands: &async_channel::Receiver<Command>,
    kept: &mut VecDeque<Command>,
    shutdown: &mut bool,
    timeout: Duration,
) -> Result<reqwest::Response> {
    let send = req.send();
    tokio::pin!(send);
    let sleep = tokio::time::sleep(timeout);
    tokio::pin!(sleep);
    loop {
        tokio::select! {
            response = &mut send => {
                return response.map_err(|e| {
                    // A server on this machine that isn't running won't start by being asked again.
                    let here = e
                        .url()
                        .and_then(|u| u.host_str())
                        .is_some_and(trek_core::custom_endpoint::is_private_host);
                    if e.is_connect() && here {
                        return RequestFailure {
                            kind: FailureKind::Fatal,
                            message: said!("error-server-down", address = e.url().map_or("", |u| u.as_str())),
                            retry_after: None,
                            limit: None,
                        }
                        .into();
                    }
                    RequestFailure::transient(unreachable(
                        e.url().and_then(|u| u.host_str()),
                        e.is_connect() || e.is_timeout(),
                        &e.to_string(),
                    ))
                    .into()
                });
            }
            _ = &mut sleep => {
                return Err(RequestFailure::transient(said!(
                    "error-headers-timeout",
                    seconds = timeout.as_secs()
                )).into());
            }
            cmd = commands.recv() => keep_command(cmd, kept, shutdown)?,
        }
    }
}

/// `tools` (`tool_defs`) in the shape the Messages API takes them.
fn anthropic_tools(tools: &[Value]) -> Vec<Value> {
    tools
        .iter()
        .map(|t| {
            let f = &t["function"];
            json!({ "name": f["name"], "description": f["description"], "input_schema": f["parameters"] })
        })
        .collect()
}

/// Anthropic's message thread for the session's conversation (beta `message-threads-2026-08-12`):
/// the server keeps the conversation, system prompt and tools for five minutes after each
/// request, so a request within that time carries only the messages since the last response.
/// Fewer bytes to upload and tokenize, so the first token comes sooner, most of all in a long
/// run of tool calls. `history` here stays the truth: when the server no longer holds the
/// conversation as it is here (the thread expired, a message was taken back, the context went on
/// afresh, the model or system prompt changed), the next request sends all of it again and starts
/// a new thread; a 404 for a thread the server lost is replayed the same way, once.
#[derive(Default)]
struct Thread {
    /// The response the server's copy ends with, to continue from.
    previous: Option<String>,
    /// How many of `history`'s messages the server holds, and a hash of them: an edit means a
    /// new thread.
    held: usize,
    held_hash: u64,
    /// The fixed fields (model, effort, system prompt, tools) the thread was created with: a
    /// change means a new thread.
    fixed: u64,
    last_use: Option<Instant>,
    /// When the last answer finished, thread or no thread.
    answered: Option<Instant>,
    /// A request came after the 5-minute cache had run out but within the hour a longer one
    /// keeps: from then on the conversation is cached for an hour (`paused`). A write that lasts
    /// an hour costs more, so a session that never waits doesn't pay for it. Part of `fixed`.
    long_cache: bool,
    /// No threads this session: another endpoint than Anthropic's, the kill switch, or the API
    /// refused them.
    off: bool,
    /// The API refused a thinking block bound to an earlier form of this conversation: until the
    /// conversation goes on fresh, requests ask it to drop such blocks instead
    /// (`thinking.block_binding`), as the history still holds whatever changed. Part of `fixed`,
    /// like the rest of `thinking`.
    drop_unbound: bool,
    /// The last answer was stopped for a reason another model may answer, and none was asked.
    passed_over: bool,
}

/// A thread expires 5 minutes after its last request; a little under, so a request sent right
/// at the end isn't a wasted round trip.
const THREAD_KEEPS: Duration = Duration::from_secs(4 * 60 + 40);
const THREADS_BETA: &str = "message-threads-2026-08-12";
/// Lets a request say what to do with a thinking block that fails its prefix check.
const BINDING_BETA: &str = "thinking-binding-controls-2026-08-01";
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// The error codes of a continue request the server can't honour: the conversation is replayed
/// in a new thread.
const THREAD_LOST: [&str; 4] = [
    "thread_not_found",
    "thread_already_continued",
    "thread_continue_in_flight",
    "thread_fingerprint_mismatch",
];

/// What a request says about the thread.
#[derive(Clone, Debug, PartialEq)]
enum ThreadRequest {
    /// No thread: the whole conversation, system prompt and tools, every request.
    None,
    /// Start one with the whole conversation.
    Create,
    /// Go on from the response `previous`: only the messages after the `held` the server has,
    /// no system prompt or tools.
    Continue { previous: String, held: usize },
}

impl Thread {
    /// For a request beside the conversation (its notes, a report): no thread, the rest the same.
    fn aside(&self) -> Thread {
        Thread {
            off: true,
            drop_unbound: self.drop_unbound,
            long_cache: self.long_cache,
            ..Thread::default()
        }
    }

    /// Notes how long it has been since the last answer, before the next request.
    fn paused(&mut self, now: Instant) {
        const CACHE: std::ops::Range<Duration> =
            Duration::from_secs(5 * 60)..Duration::from_secs(60 * 60);
        self.long_cache |= self
            .answered
            .is_some_and(|at| CACHE.contains(&now.saturating_duration_since(at)));
    }

    /// The request to make now: a continue while the server holds this conversation as it is
    /// here, under the same fixed fields, with something new to send.
    fn request(&self, fixed: u64, history: &[Value], now: Instant) -> ThreadRequest {
        if self.off {
            return ThreadRequest::None;
        }
        match (&self.previous, self.last_use) {
            (Some(previous), Some(at))
                if self.fixed == fixed
                    && now.saturating_duration_since(at) < THREAD_KEEPS
                    && self.held < history.len()
                    && hash_messages(history[..self.held].iter()) == self.held_hash =>
            {
                ThreadRequest::Continue {
                    previous: previous.clone(),
                    held: self.held,
                }
            }
            _ => ThreadRequest::Create,
        }
    }

    /// The server stored `answer` (sent in reply to `history`) as response `id`.
    fn stored(&mut self, id: String, fixed: u64, history: &[Value], answer: &Value) {
        self.previous = Some(id);
        self.held = history.len() + 1;
        self.held_hash = hash_messages(history.iter().chain(std::iter::once(answer)));
        self.fixed = fixed;
        self.last_use = Some(Instant::now());
    }

    /// The server's copy can't be continued: the next request starts a thread anew.
    fn forget(&mut self) {
        self.previous = None;
    }
}

fn hash_messages<'a>(messages: impl Iterator<Item = &'a Value>) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for message in messages {
        message.to_string().hash(&mut hasher);
    }
    hasher.finish()
}

/// The request fields a thread fixes at its creation, as one hash.
fn fixed_fields(
    model: &str,
    effort: Effort,
    system: &str,
    tools: &[Value],
    drop_unbound: bool,
    long_cache: bool,
) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    model.hash(&mut hasher);
    effort.as_str().hash(&mut hasher);
    drop_unbound.hash(&mut hasher);
    long_cache.hash(&mut hasher);
    system.hash(&mut hasher);
    // The same text as `Value::Array(tools.to_vec()).to_string()`, without copying the tools.
    serde_json::to_string(tools)
        .unwrap_or_default()
        .hash(&mut hasher);
    hasher.finish()
}

fn anthropic_body(
    model: &str,
    effort: Effort,
    system: &str,
    history: &[Value],
    tools: &[Value],
    thread: &ThreadRequest,
    long_cache: bool,
) -> Value {
    let cached = if long_cache {
        json!({ "type": "ephemeral", "ttl": "1h" })
    } else {
        json!({ "type": "ephemeral" })
    };
    // Prompt caching: the tools and system prompt (the first breakpoint covers both: tools come
    // first), and the conversation up to its last message, so each request in a run of tool
    // calls reads the one before it from the cache. On a thread the top-level `cache_control`
    // marks the last message instead (a fixed field, the same on every request of the thread),
    // and a continue request leaves the system prompt and tools out: the server has them.
    let mut tools = anthropic_tools(tools);
    if let Some(last) = tools.last_mut() {
        last["cache_control"] = cached.clone();
    }
    let mut messages = match thread {
        ThreadRequest::Continue { held, .. } => history[(*held).min(history.len())..].to_vec(),
        _ => history.to_vec(),
    };
    // Each message goes out in one form wherever it sits, its text as a block: the last one needs
    // a block for its breakpoint, and the same message sent as a string once it's no longer last
    // would be a change to what the model's later thinking was signed against.
    for message in &mut messages {
        if let Some(text) = message["content"].as_str().filter(|t| !t.is_empty()) {
            message["content"] = json!([{ "type": "text", "text": text }]);
        }
    }
    let last_block = messages
        .last_mut()
        .and_then(|last| last["content"].as_array_mut())
        .and_then(|blocks| blocks.last_mut());
    if let (ThreadRequest::None, Some(block)) = (thread, last_block) {
        block["cache_control"] = cached.clone();
    }
    let claude = ClaudeModel::of(model);
    let mut body = json!({
        "model": model,
        "max_tokens": claude.max_output,
        "stream": true,
        "messages": messages,
    });
    if !matches!(thread, ThreadRequest::Continue { .. }) {
        body["system"] =
            json!([{ "type": "text", "text": system, "cache_control": cached.clone() }]);
        body["tools"] = Value::Array(tools);
    }
    match thread {
        ThreadRequest::None => {}
        ThreadRequest::Create => {
            body["thread"] = json!({ "type": "create" });
            body["cache_control"] = cached;
        }
        ThreadRequest::Continue { previous, .. } => {
            body["thread"] = json!({ "type": "continue", "previous_message_id": previous });
            body["cache_control"] = cached;
        }
    }
    match claude.thinking {
        Thinking::Budget => {
            if let Some(budget) = claude.budget(effort) {
                body["thinking"] = json!({ "type": "enabled", "budget_tokens": budget });
            }
        }
        Thinking::Adaptive => {
            body["thinking"] = json!({ "type": "adaptive", "display": "summarized" });
            // A model with none to fall back on answers alone.
            body["fallbacks"] = json!("default");
        }
    }
    if let Some(effort) = claude.effort(effort) {
        body["output_config"] = json!({ "effort": effort.as_str() });
    }
    body
}

/// Whether an answer stopped under `category` before it wrote anything is paid for all the same
/// (platform.claude.com, "Refusals and fallback pricing").
fn paid_unanswered(category: &Value) -> bool {
    matches!(
        category.as_str(),
        Some("bio" | "frontier_llm" | "reasoning_extraction")
    )
}

/// Whether the API has another model answer what `model` was stopped from under `category`: it has
/// none for Haiku, for Sonnet 5.5 only under two of them, and never for the other categories
/// ("Fallback models").
fn another_may_answer(model: &str, category: &Value) -> bool {
    let version = trek_core::catalog::claude_version(model);
    match (version, category.as_str()) {
        (Some((family, _)), _) if family == "haiku" => false,
        (_, Some("cyber" | "frontier_llm")) => true,
        (version, Some("cryptanalysis" | "bio")) => {
            !version.is_some_and(|(family, v)| family == "sonnet" && v < (5, 6))
        }
        _ => false,
    }
}

/// Of a request's `attempts` (`usage.iterations`), those stopped and paid for: the model, what it
/// used and how much of that was written to the 1-hour cache. The last one is the answer, which
/// the request's own usage covers. `why` is each handover's model and category.
fn stopped_attempts(attempts: &[Value], why: &[(String, Value)]) -> Vec<(String, TokenUsage, u64)> {
    let before = attempts.len().saturating_sub(1);
    attempts[..before]
        .iter()
        .filter_map(|it| {
            let count = |key: &str| TokenUsage::count(&it[key]).unwrap_or(0);
            let tokens = TokenUsage {
                input: count("input_tokens"),
                output: count("output_tokens"),
                cache_read: count("cache_read_input_tokens"),
                cache_write: count("cache_creation_input_tokens"),
            };
            let long = TokenUsage::count(&it["cache_creation"]["ephemeral_1h_input_tokens"]);
            let model = it["model"].as_str()?.to_string();
            let paid = tokens.output > 0
                || why
                    .iter()
                    .any(|(m, category)| *m == model && paid_unanswered(category));
            paid.then_some((model, tokens, long.unwrap_or(0)))
        })
        .collect()
}

/// Another model took over from `from` part way: said, since the answer isn't from the one picked.
fn fallback_notice(from: &str, to: &str) -> Said {
    let name = |id: &str| {
        trek_core::catalog::claude_model_name(id)
            .map_or_else(|| said!("notice-another-model"), Said::from)
    };
    said!("notice-model-fell-back", from = name(from), to = name(to))
}

async fn anthropic_turn(
    req: &TurnRequest<'_>,
    thread: &mut Thread,
    partial: &mut String,
    events: &async_channel::Sender<AgentEvent>,
    commands: &async_channel::Receiver<Command>,
    kept: &mut VecDeque<Command>,
    shutdown: &mut bool,
) -> Result<TurnResponse> {
    let (model, effort, system, history, tools) =
        (req.model, req.effort, req.system, req.history, req.tools);
    thread.paused(Instant::now());
    let long_cache = thread.long_cache;
    let fixed_now =
        |drop_unbound| fixed_fields(model, effort, system, tools, drop_unbound, long_cache);
    let mut fixed = fixed_now(thread.drop_unbound);
    let mut request = thread.request(fixed, history, Instant::now());
    // Once: a thread the server lost is replayed as a new one; a thread it refuses, left out.
    let mut retried = false;
    let resp = loop {
        let mut body = anthropic_body(model, effort, system, history, tools, &request, long_cache);
        if req.no_tools {
            body["tool_choice"] = json!({ "type": "none" });
        }
        if let Some(limit) = req.max_output {
            body["max_tokens"] = json!(limit);
            // A thinking budget has to leave room for the answer.
            if body["thinking"]["budget_tokens"].as_u64() >= Some(limit) {
                match limit / 2 {
                    half @ 1024.. => body["thinking"]["budget_tokens"] = json!(half),
                    _ => {
                        body.as_object_mut().map(|b| b.remove("thinking"));
                    }
                }
            }
        }
        // Only adaptive thinking takes `block_binding`; the budgeted kind runs no prefix check.
        let adaptive = body["thinking"]["type"] == "adaptive";
        let mut betas = Vec::new();
        // The block that marks where another model took over is only taken with the beta.
        if body.get("fallbacks").is_some()
            || history
                .iter()
                .filter_map(|m| m["content"].as_array())
                .flatten()
                .any(|b| b["type"] == "fallback")
        {
            betas.push(FALLBACK_BETA);
        }
        if request != ThreadRequest::None {
            betas.push(THREADS_BETA);
        }
        if thread.drop_unbound && adaptive {
            body["thinking"]["block_binding"] = json!({ "prefix_mismatch_behavior": "drop_block" });
            betas.push(BINDING_BETA);
        }
        let mut post = anthropic_auth(
            req.client.post(req.url),
            req.key.unwrap_or_default(),
            trek_core::settings::secrets::anthropic_workspace().as_deref(),
        )
        .json(&body);
        if !betas.is_empty() {
            post = post.header("anthropic-beta", betas.join(","));
        }
        let resp = send_request(post, commands, kept, shutdown, HEADERS_WAIT).await?;
        if resp.status().is_success() {
            break resp;
        }
        let status = resp.status();
        let headers = resp.headers().clone();
        let text = until_stopped(resp.text(), commands, kept, shutdown)
            .await?
            .unwrap_or_default();
        let error = serde_json::from_str::<Value>(&text).ok();
        let code = error
            .as_ref()
            .and_then(|v| v["error"]["details"]["error_code"].as_str())
            .unwrap_or_default()
            .to_string();
        if !retried && request != ThreadRequest::None && code.starts_with("thread_") {
            retried = true;
            thread.forget();
            request = match request {
                ThreadRequest::Continue { .. } if THREAD_LOST.contains(&code.as_str()) => {
                    ThreadRequest::Create
                }
                _ => {
                    thread.off = true;
                    ThreadRequest::None
                }
            };
            continue;
        }
        let msg = error
            .as_ref()
            .and_then(|v| v["error"]["message"].as_str().map(String::from))
            .unwrap_or(text);
        // A thinking block signed against an earlier form of the conversation: sent again once,
        // the API asked to drop such blocks, here and on the conversation's later requests (the
        // history still holds whatever changed). `thinking` is a thread's fixed field, so a new
        // thread starts. The same refusal again means the setting didn't reach the API.
        if status == reqwest::StatusCode::BAD_REQUEST
            && adaptive
            && !thread.drop_unbound
            && failure::thinking_unbound(&msg)
        {
            tracing::warn!(
                "thinking bound to an earlier conversation, sending again with drop_block: {msg}"
            );
            thread.drop_unbound = true;
            thread.forget();
            fixed = fixed_now(true);
            request = thread.request(fixed, history, Instant::now());
            continue;
        }
        return Err(request_error(
            status,
            &headers,
            format!("Anthropic API {status}: {msg}"),
        ));
    };
    let mut blocks: Vec<Value> = Vec::new();
    // A tool call's input, streamed as pieces of JSON, by block index.
    let mut inputs: HashMap<usize, String> = HashMap::new();
    let mut text = String::new();
    // Where in `text` the words begin that are still to be closed with a `TextDone`.
    let mut open = 0;
    let mut stop_reason = None;
    let mut stop_details = Value::Null;
    let mut terminal = false;
    let mut usage = TokenUsage::default();
    let mut long_writes = 0;
    let mut id = None;
    let mut fell_back = false;
    let mut why = Vec::new();
    // What models that were stopped part way had written: billed too, each at its own price.
    let mut stopped = Vec::new();
    // The model answering: another one after a fallback.
    let mut answering = None;
    // The thinking block last shown, while nothing else has been said since.
    let mut thought: Option<usize> = None;
    let streamed: Result<()> = async {
        let mut stream = resp.bytes_stream();
        let mut buf = Vec::new();
        let idle = tokio::time::sleep(STREAM_IDLE);
        tokio::pin!(idle);
        let mut ended = false;
        loop {
            tokio::select! {
                chunk = stream.next() => {
                    match chunk {
                        Some(Ok(bytes)) => {
                            buf.extend_from_slice(&bytes);
                            idle.as_mut().reset(tokio::time::Instant::now() + STREAM_IDLE);
                        }
                        Some(Err(e)) => {
                            return Err(RequestFailure::transient(said!(
                                "error-connection-dropped",
                                why = e.to_string()
                            )).into());
                        }
                        None => {
                            ended = true;
                            if !buf.is_empty() {
                                buf.extend_from_slice(b"\n\n");
                            }
                        }
                    }
                }
                _ = &mut idle => {
                    return Err(RequestFailure::transient(said!(
                        "error-provider-silent",
                        seconds = STREAM_IDLE.as_secs()
                    )).into());
                }
                cmd = commands.recv() => keep_command(cmd, kept, shutdown)?,
            }
            for data in sse_events(&mut buf) {
                let Ok(v) = serde_json::from_str::<Value>(&data) else {
                    continue;
                };
                anthropic_usage(&v, &mut usage, &mut long_writes);
                match v["type"].as_str() {
                    Some("message_start") => {
                        id = v["message"]["id"].as_str().map(String::from);
                        answering = v["message"]["model"].as_str().map(String::from);
                    }
                    Some("content_block_start") => {
                        // One that isn't an object still takes its place: deltas name it by number.
                        let block = Some(&v["content_block"]).filter(|b| b.is_object());
                        let block = block.cloned().unwrap_or_else(|| json!({}));
                        if block["type"] == "fallback" {
                            let to = block["to"]["model"].as_str().unwrap_or_default();
                            let from = block["from"]["model"].as_str().unwrap_or(model);
                            // What the first model said ends here, above the line saying so.
                            if open < text.len() {
                                events
                                    .send(AgentEvent::TextDone(text[open..].into()))
                                    .await?;
                                open = text.len();
                            }
                            events
                                .send(AgentEvent::Notice(fallback_notice(from, to)))
                                .await?;
                            why.push((from.to_string(), block["trigger"]["category"].clone()));
                            answering = Some(to.to_string());
                        }
                        blocks.push(block);
                    }
                    Some("content_block_delta") => {
                        let i = v["index"].as_u64().unwrap_or(0) as usize;
                        let d = &v["delta"];
                        match d["type"].as_str() {
                            Some("text_delta") => {
                                let t = d["text"].as_str().unwrap_or_default();
                                text.push_str(t);
                                append(&mut blocks, i, "text", t);
                                thought = thought.filter(|_| t.is_empty());
                                events.send(AgentEvent::TextDelta(t.into())).await?;
                            }
                            Some("thinking_delta") => {
                                let t = d["thinking"].as_str().unwrap_or_default();
                                append(&mut blocks, i, "thinking", t);
                                // A note on progress is a block of its own after the reasoning,
                                // so it reads as a paragraph of its own.
                                let apart = !t.is_empty() && thought.is_some_and(|j| j != i);
                                if !t.is_empty() {
                                    thought = Some(i);
                                }
                                let shown = if apart { format!("\n\n{t}") } else { t.into() };
                                events.send(AgentEvent::ReasoningDelta(shown)).await?;
                            }
                            Some("signature_delta") => append(
                                &mut blocks,
                                i,
                                "signature",
                                d["signature"].as_str().unwrap_or_default(),
                            ),
                            Some("input_json_delta") => inputs
                                .entry(i)
                                .or_default()
                                .push_str(d["partial_json"].as_str().unwrap_or_default()),
                            _ => {}
                        }
                    }
                    Some("message_delta") => {
                        stop_reason = v["delta"]["stop_reason"].as_str().map(String::from);
                        stop_details = v["delta"]["stop_details"].clone();
                        // A fallback model's answer: the thread keeps one model, so the
                        // server doesn't store it.
                        let attempts = v["usage"]["iterations"].as_array();
                        fell_back |= attempts.is_some_and(|its| {
                            its.iter().any(|it| {
                                it["type"] == "fallback_message"
                                    || it.get("fallback_message").is_some()
                            })
                        });
                        if fell_back {
                            stopped = stopped_attempts(attempts.map_or(&[], Vec::as_slice), &why);
                        }
                    }
                    Some("message_stop") => terminal = true,
                    Some("error") => return Err(failure::classify_stream_error(&v["error"]).into()),
                    _ => {}
                }
            }
            if ended || terminal {
                return Ok(());
            }
        }
    }
    .await;
    if let Err(e) = streamed {
        thread.forget();
        partial.clone_from(&text);
        if open < text.len() && !is_stop(&e) {
            events
                .send(AgentEvent::TextDone(text[open..].into()))
                .await?;
        }
        return Err(e);
    }
    if !terminal {
        thread.forget();
        partial.clone_from(&text);
        if open < text.len() {
            events
                .send(AgentEvent::TextDone(text[open..].into()))
                .await?;
        }
        return Err(RequestFailure::transient(said!("error-connection-closed")).into());
    }
    thread.answered = Some(Instant::now());
    for (model, tokens, long_writes) in stopped {
        let cost = trek_core::pricing::request(
            &model,
            &AgentId::Direct("anthropic".into()),
            &tokens,
            long_writes,
            false,
        );
        events
            .send(AgentEvent::Usage {
                model: Some(model),
                tokens,
                cost,
            })
            .await?;
    }
    let refused = stop_reason.as_deref() == Some("refusal");
    let free = refused && usage.output == 0 && !paid_unanswered(&stop_details["category"]);
    let mut reported = None;
    if !usage.is_empty() && !free {
        // Counted, and priced, as the model that answered.
        let answered_by = answering
            .filter(|m| fell_back && !m.is_empty())
            .unwrap_or_else(|| model.to_string());
        let cost = trek_core::pricing::request(
            &answered_by,
            &AgentId::Direct("anthropic".into()),
            &usage,
            long_writes,
            false,
        );
        reported = Some((usage, cost));
        events
            .send(AgentEvent::Usage {
                model: Some(answered_by),
                tokens: usage,
                cost,
            })
            .await?;
    }
    if refused {
        // The server may hold the refused turn, which a continue can't take back.
        thread.forget();
        thread.passed_over = !fell_back && another_may_answer(model, &stop_details["category"]);
        partial.clone_from(&text);
        if open < text.len() {
            events
                .send(AgentEvent::TextDone(text[open..].into()))
                .await?;
        }
        return Err(failure::declined(&stop_details).into());
    }
    if stop_reason.as_deref() == Some("schema_enforcement_failed") {
        // Nothing of it is kept or run, and it may be in the server's copy.
        thread.forget();
        if open < text.len() {
            events
                .send(AgentEvent::TextDone(text[open..].into()))
                .await?;
        }
        return Err(RequestFailure {
            kind: FailureKind::Unfit,
            message: said!("error-answer-unfit"),
            retry_after: None,
            limit: None,
        }
        .into());
    }
    events
        .send(AgentEvent::TextDone(text[open..].into()))
        .await?;
    let mut tool_calls = Vec::new();
    // Calls from before another model took over were never finished with.
    let from = blocks
        .iter()
        .rposition(|b| b["type"] == "fallback")
        .unwrap_or(0);
    for (i, block) in blocks.iter_mut().enumerate().skip(from) {
        if block["type"] != "tool_use" {
            continue;
        }
        // Sent back as an object, as the API gave it; the tool takes it as JSON text. What can't
        // be read goes back as an empty object, and the session tells the model what happened.
        let raw = inputs.get(&i).filter(|s| !s.trim().is_empty()).cloned();
        if let Some(input) = &raw {
            block["input"] = repair::parse_args(input)
                .value()
                .cloned()
                .unwrap_or_else(|| json!({}));
        }
        tool_calls.push(AccumulatedToolCall {
            id: block["id"].as_str().unwrap_or_default().to_string(),
            name: block["name"].as_str().unwrap_or_default().to_string(),
            arguments: raw.unwrap_or_else(|| block["input"].to_string()),
        });
    }
    if req.no_tools {
        tool_calls.clear();
    }
    let answer = json!({ "role": "assistant", "content": sent_back(blocks) });
    if request != ThreadRequest::None {
        // Not stored: a fallback model's answer, or one `max_tokens` cut off mid tool call.
        match id {
            Some(id) if !fell_back && stop_reason.as_deref() != Some("max_tokens") => {
                thread.stored(id, fixed, history, &answer)
            }
            _ => thread.forget(),
        }
    }
    Ok(TurnResponse {
        text,
        content: Some(answer),
        reasoning_details: vec![],
        reasoning: None,
        finish: stop_reason.map(|r| match r.as_str() {
            "max_tokens" | "model_context_window_exceeded" => "length".to_string(),
            _ => r,
        }),
        tool_calls,
        usage: reported,
    })
}

/// A delta's reasoning as text: the `reasoning_content`/`reasoning` strings most providers
/// send, or OpenRouter's `reasoning_details` array (`reasoning.text` parts carry `text`,
/// summaries carry `summary`). Anything else can't be shown.
fn reasoning_text(delta: &Value) -> Option<String> {
    if let Some(s) = delta["reasoning_content"]
        .as_str()
        .or(delta["reasoning"].as_str())
    {
        return (!s.is_empty()).then(|| s.to_string());
    }
    let parts = delta["reasoning_details"].as_array()?;
    let text: String = parts
        .iter()
        .filter_map(|p| p["text"].as_str().or(p["summary"].as_str()))
        .collect();
    (!text.is_empty()).then_some(text)
}

/// A delta's `content` as text: a string for most providers, an array of parts
/// (`[{"type":"text","text":"…"}]`) for a few.
fn content_text(delta: &Value) -> Option<String> {
    let v = &delta["content"];
    if let Some(s) = v.as_str() {
        return Some(s.to_string());
    }
    let parts = v.as_array()?;
    let text: String = parts.iter().filter_map(|p| p["text"].as_str()).collect();
    (!text.is_empty()).then_some(text)
}

fn append(blocks: &mut [Value], index: usize, field: &str, s: &str) {
    if let Some(b) = blocks.get_mut(index) {
        if let Some(Value::String(text)) = b.get_mut(field) {
            text.push_str(s);
        } else if let Value::Object(map) = b {
            map.insert(field.to_string(), Value::String(s.to_string()));
        }
    }
}

/// The message in a failed response's body, else the body.
fn error_message(text: &str) -> String {
    let parsed = serde_json::from_str::<Value>(text).ok();
    let error = parsed.as_ref().map(|v| &v["error"]);
    let message = error.and_then(|e| e["message"].as_str().or(e.as_str()));
    // OpenRouter puts what the upstream really said under `metadata`, and "Provider returned
    // error" on top of it.
    let raw = error.and_then(|e| e["metadata"]["raw"].as_str());
    match (message, raw) {
        (Some(message), Some(raw)) if message != raw => format!("{message}: {raw}"),
        (Some(message), _) => message.to_string(),
        _ => text.to_string(),
    }
}

/// The most of a body kept to read as one finished reply (`custom::whole_reply`), in bytes.
const WHOLE_REPLY_MAX: usize = 4_000_000;
/// How long a provider may take to start answering. A cold local model or a queued route is slow,
/// not broken.
const HEADERS_WAIT: Duration = Duration::from_secs(300);
/// How long a stream may go quiet before it's given up on. OpenRouter's keep-alive comments count
/// as life; a model thinking in silence for this long has stalled.
const STREAM_IDLE: Duration = if cfg!(test) {
    Duration::from_secs(2)
} else {
    Duration::from_secs(300)
};
/// How long to wait for the rest of a stream (its usage, its end) after the answer finished.
const AFTER_FINISH: Duration = Duration::from_secs(5);

/// What a provider turned out not to take, learned from its errors and remembered for the rest of
/// the session, so one refusal doesn't become one refused request per round.
#[derive(Default)]
struct Quirks {
    no_reasoning: bool,
    no_output_limit: bool,
    /// It wants `max_completion_tokens`, not `max_tokens`.
    completion_field: bool,
    no_routing: bool,
    no_stream_options: bool,
    no_tools: bool,
    no_session_id: bool,
    no_cache_key: bool,
    /// All the credit will cover (OpenRouter: "can only afford N").
    afford: Option<u64>,
    /// It refuses reasoning sent back to it, though it sent it.
    no_reasoning_echo: bool,
    /// Tool call ids handed out so far: one never repeats in a conversation.
    seen_ids: HashSet<String>,
}

impl Quirks {
    /// Another model is in use: what was learned about this one no longer holds. What's about
    /// the account and the conversation stays.
    fn forget_model(&mut self) {
        *self = Quirks {
            afford: self.afford,
            no_session_id: self.no_session_id,
            no_cache_key: self.no_cache_key,
            seen_ids: std::mem::take(&mut self.seen_ids),
            ..Quirks::default()
        };
    }

    /// Whether what a provider refused can be fixed by changing `body`, and if so does it. Anything
    /// else is left to fail with its own message: sending the same conversation without its tools,
    /// or without some part nobody can name, gets a confident answer to the wrong question.
    fn adapt(&mut self, status: u16, message: &str, body: &mut Value) -> bool {
        let m = message.to_lowercase();
        if failure::is_context_overflow(&m) {
            return false;
        }
        let Some(object) = body.as_object_mut() else {
            return false;
        };
        if status == 402 {
            let afford = m
                .split("can only afford")
                .nth(1)
                .and_then(|rest| {
                    let digits: String = rest
                        .trim_start()
                        .chars()
                        .take_while(char::is_ascii_digit)
                        .collect();
                    digits.parse::<u64>().ok()
                })
                .filter(|n| *n >= 256);
            let Some(afford) = afford else { return false };
            // A little under: the estimate behind that figure moves as other requests settle.
            let limit = afford - afford / 10;
            self.afford = Some(limit);
            let field = if object.contains_key("max_completion_tokens") {
                "max_completion_tokens"
            } else {
                "max_tokens"
            };
            if object.get(field).and_then(Value::as_u64) == Some(limit) {
                return false;
            }
            object.insert(field.to_string(), json!(limit));
            return true;
        }
        if !matches!(status, 400 | 404 | 422) {
            return false;
        }
        let mentions = |words: &[&str]| words.iter().any(|w| m.contains(w));
        if (object.contains_key("reasoning") || object.contains_key("reasoning_effort"))
            && mentions(&["reasoning", "thinking"])
        {
            object.remove("reasoning");
            object.remove("reasoning_effort");
            self.no_reasoning = true;
            return true;
        }
        // Still about reasoning, and it isn't the setting: it's what's being sent back.
        if !self.no_reasoning_echo && mentions(&["reasoning", "thinking"]) {
            let mut stripped = false;
            for message in object
                .get_mut("messages")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                if let Some(fields) = message.as_object_mut() {
                    for field in ["reasoning_details", "reasoning", "reasoning_content"] {
                        stripped |= fields.remove(field).is_some();
                    }
                }
            }
            if stripped {
                self.no_reasoning_echo = true;
                return true;
            }
        }
        if object.contains_key("provider")
            && (status == 404 || mentions(&["no endpoints", "require_parameters"]))
        {
            object.remove("provider");
            self.no_routing = true;
            return true;
        }
        if object.contains_key("max_tokens") && m.contains("max_completion_tokens") {
            if let Some(limit) = object.remove("max_tokens") {
                object.insert("max_completion_tokens".to_string(), limit);
            }
            self.completion_field = true;
            return true;
        }
        if (object.contains_key("max_tokens") || object.contains_key("max_completion_tokens"))
            && mentions(&[
                "max_tokens",
                "max_completion_tokens",
                "maximum output",
                "output tokens",
            ])
        {
            object.remove("max_tokens");
            object.remove("max_completion_tokens");
            self.no_output_limit = true;
            return true;
        }
        if object.contains_key("stream_options") && m.contains("stream_options") {
            object.remove("stream_options");
            self.no_stream_options = true;
            return true;
        }
        if object.contains_key("session_id") && m.contains("session_id") {
            object.remove("session_id");
            self.no_session_id = true;
            return true;
        }
        if object.contains_key("prompt_cache_key") && m.contains("prompt_cache_key") {
            object.remove("prompt_cache_key");
            self.no_cache_key = true;
            return true;
        }
        // About the setting that keeps a summary or a report to words, not the tools themselves.
        if object.contains_key("tool_choice") && m.contains("tool_choice") {
            object.remove("tool_choice");
            return true;
        }
        if object.contains_key("tools") && failure::says_no_tools(&m) {
            object.remove("tools");
            object.remove("tool_choice");
            self.no_tools = true;
            return true;
        }
        false
    }
}

/// The reasoning setting for OpenRouter, as this model takes it: the nearest level it offers at or
/// above what was asked (`none` for Off, where it can be turned off), nothing for a model without
/// reasoning. With no facts about the model, the three levels every reasoning model takes.
fn reasoning_level(effort: Effort, caps: Option<&ModelCaps>) -> Option<String> {
    if let Some(caps) = caps {
        if caps.reasoning == Some(false) {
            return None;
        }
        if !caps.efforts.is_empty() {
            if effort == Effort::Off {
                return caps
                    .efforts
                    .iter()
                    .find(|e| *e == "none")
                    .map(|e| e.to_string());
            }
            const ORDER: [&str; 6] = ["minimal", "low", "medium", "high", "xhigh", "max"];
            let rank = |name: &str| ORDER.iter().position(|o| *o == name);
            let want = rank(effort.as_str()).unwrap_or(2);
            let mut offered: Vec<(usize, &String)> = caps
                .efforts
                .iter()
                .filter_map(|e| rank(e).map(|r| (r, e)))
                .collect();
            offered.sort();
            return offered
                .iter()
                .find(|(r, _)| *r >= want)
                .or_else(|| offered.last())
                .map(|(_, e)| e.to_string());
        }
    }
    (effort != Effort::Off).then(|| {
        effort
            .clamp_to(&[Effort::Low, Effort::Medium, Effort::High])
            .as_str()
            .to_string()
    })
}

/// `text` as a content part the provider may cache up to.
fn cached_part(text: &str) -> Value {
    json!([{ "type": "text", "text": text, "cache_control": { "type": "ephemeral" } }])
}

/// The request for `req`, shaped for its provider and for what it's been found not to take.
fn openai_body(req: &TurnRequest<'_>, quirks: &Quirks) -> Value {
    let openrouter = req.provider.id == "openrouter";
    // Only these take explicit breakpoints; on the others they cost more than they save.
    let breakpoints =
        openrouter && (req.model.starts_with("anthropic/") || req.model.starts_with("qwen/"));
    let mut messages: Vec<Value> = Vec::with_capacity(req.history.len() + 1);
    messages.push(if breakpoints {
        json!({ "role": "system", "content": cached_part(req.system) })
    } else {
        json!({ "role": "system", "content": req.system })
    });
    for message in req.history {
        let role = message["role"].as_str().unwrap_or_default();
        // Some providers refuse an empty assistant message.
        if role == "assistant"
            && message.get("tool_calls").is_none()
            && message["content"]
                .as_str()
                .is_some_and(|c| c.trim().is_empty())
        {
            continue;
        }
        // And some refuse two user messages in a row, which a message left by a failed request,
        // or sent while a turn ran, can make.
        if role == "user" {
            if let (Some(text), Some(last)) = (message["content"].as_str(), messages.last_mut()) {
                if last["role"] == "user" {
                    if let Some(before) = last["content"].as_str() {
                        last["content"] = json!(format!("{before}\n\n{text}"));
                        continue;
                    }
                }
            }
        }
        let mut message = message.clone();
        if quirks.no_reasoning_echo {
            if let Some(fields) = message.as_object_mut() {
                for field in ["reasoning_details", "reasoning", "reasoning_content"] {
                    fields.remove(field);
                }
            }
        }
        // DeepSeek's own API refuses a tool call whose message has no `reasoning_content` while
        // thinking is on, even from before thinking was. Any text does.
        if req.provider.id == "deepseek"
            && role == "assistant"
            && message.get("tool_calls").is_some()
            && message.get("reasoning_content").is_none()
        {
            message["reasoning_content"] = json!(" ");
        }
        messages.push(message);
    }
    if breakpoints {
        if let Some(last) = messages.last_mut() {
            if let Some(text) = last["content"].as_str().map(str::to_string) {
                last["content"] = cached_part(&text);
            }
        }
    }
    let mut body = json!({
        "model": req.model,
        "messages": messages,
        "stream": true
    });
    if !quirks.no_tools {
        body["tools"] = json!(req.tools);
        if req.no_tools {
            body["tool_choice"] = json!("none");
        }
    }
    // Not a custom endpoint, whose server may turn down a field it doesn't know, as Mistral does;
    // usage it sends anyway is still counted.
    let reports_usage =
        REPORTS_USAGE.contains(&req.provider.id) || direct_provider(req.provider.id).is_none();
    if reports_usage && !quirks.no_stream_options {
        body["stream_options"] = json!({ "include_usage": true });
    }
    if !req.provider.local && !req.provider.is_custom() && !quirks.no_reasoning {
        if openrouter {
            // OpenRouter's unified switch; a raw `reasoning_effort` only reaches providers
            // that take it themselves, others ignore or reject it.
            if let Some(level) = reasoning_level(req.effort, req.caps) {
                body["reasoning"] = json!({ "effort": level });
            }
        } else if req.effort != Effort::Off && req.caps.and_then(|c| c.reasoning) != Some(false) {
            let e = req
                .effort
                .clamp_to(&[Effort::Low, Effort::Medium, Effort::High]);
            body["reasoning_effort"] = json!(e.as_str());
        }
    }
    if let Some(limit) = req.max_output.filter(|_| !quirks.no_output_limit) {
        let limit = quirks.afford.map_or(limit, |a| limit.min(a));
        let field = if req.provider.id == "openai" || quirks.completion_field {
            "max_completion_tokens"
        } else {
            "max_tokens"
        };
        body[field] = json!(limit);
    }
    if openrouter {
        if !quirks.no_session_id {
            body["session_id"] = json!(clip_chars(req.session_id, 256));
        }
        // Only routes that honour everything in the request: a route that drops `tools` or
        // `reasoning` without saying is how a model comes to look broken.
        if !quirks.no_routing {
            body["provider"] = json!({ "require_parameters": true });
        }
    }
    if req.provider.id == "openai" && !quirks.no_cache_key {
        body["prompt_cache_key"] = json!(clip_chars(req.session_id, 64));
    }
    body
}

fn openai_post(req: &TurnRequest<'_>, body: &Value) -> reqwest::RequestBuilder {
    let mut post = req
        .client
        .post(format!("{}/chat/completions", req.url))
        .json(body);
    if let Some(key) = req.key {
        post = post.bearer_auth(key);
    }
    if req.provider.id == "openrouter" {
        post = post
            .header("HTTP-Referer", "https://github.com/dokyit/Trek")
            .header("X-OpenRouter-Title", "Trek")
            .header("X-Title", "Trek");
    }
    post
}

/// The most tool calls one answer can hold.
const MAX_CALLS_IN_ANSWER: usize = 1024;

/// OpenRouter's reasoning deltas put back together: a part arrives in pieces carrying its `index`,
/// and the whole is what must be echoed, unchanged in type and order.
fn merge_reasoning_details(parts: Vec<Value>) -> Vec<Value> {
    let mut merged: Vec<Value> = Vec::new();
    for part in parts.into_iter().filter(Value::is_object) {
        let same = match part.get("index") {
            Some(index) => merged
                .iter()
                .rposition(|m| m.get("index") == Some(index) && m["type"] == part["type"]),
            None => merged
                .last()
                .filter(|m| m.get("index").is_none() && m["type"] == part["type"])
                .map(|_| merged.len() - 1),
        };
        let Some(at) = same else {
            merged.push(part);
            continue;
        };
        let target = &mut merged[at];
        let Some(fields) = part.as_object() else {
            continue;
        };
        for (key, value) in fields {
            match (key.as_str(), value) {
                ("text" | "summary" | "data", Value::String(piece)) => {
                    let joined = format!(
                        "{}{piece}",
                        target[key.as_str()].as_str().unwrap_or_default()
                    );
                    target[key.as_str()] = json!(joined);
                }
                (_, Value::Null) => {}
                _ => target[key.as_str()] = value.clone(),
            }
        }
    }
    merged
}

async fn openai_turn(
    req: &TurnRequest<'_>,
    quirks: &mut Quirks,
    partial: &mut String,
    events: &async_channel::Sender<AgentEvent>,
    commands: &async_channel::Receiver<Command>,
    kept: &mut VecDeque<Command>,
    shutdown: &mut bool,
) -> Result<TurnResponse> {
    let model = req.model;
    let mut body = openai_body(req, quirks);
    let mut tries = 0;
    let resp = loop {
        let resp = send_request(
            openai_post(req, &body),
            commands,
            kept,
            shutdown,
            HEADERS_WAIT,
        )
        .await?;
        let status = resp.status();
        if status.is_success() {
            break resp;
        }
        let headers = resp.headers().clone();
        let text = until_stopped(resp.text(), commands, kept, shutdown)
            .await?
            .unwrap_or_default();
        let message = error_message(&text);
        tries += 1;
        let had_tools = !quirks.no_tools;
        if tries < 6 && quirks.adapt(status.as_u16(), &message, &mut body) {
            if had_tools && quirks.no_tools {
                events
                    .send(AgentEvent::Notice(failure::no_tools_notice(&message)))
                    .await?;
            }
            continue;
        }
        // A custom endpoint can be wrong in ways a provider's own never is: its address, its
        // models, its key. Those are said in a line that says what to do.
        if req.provider.is_custom()
            && let Some(line) = custom::refusal(
                req.provider,
                req.url,
                model,
                req.key.is_some(),
                status.as_u16(),
                &message,
                headers
                    .get(reqwest::header::LOCATION)
                    .and_then(|v| v.to_str().ok()),
            )
        {
            return Err(RequestFailure {
                kind: if matches!(status.as_u16(), 400 | 422) {
                    FailureKind::Refused
                } else {
                    FailureKind::Fatal
                },
                message: line,
                retry_after: None,
                limit: None,
            }
            .into());
        }
        return Err(request_error(
            status,
            &headers,
            format!("{status}: {message}"),
        ));
    };
    let mut text = String::new();
    let mut tool_calls: Vec<AccumulatedToolCall> = Vec::new();
    let mut details: Vec<Value> = Vec::new();
    let mut plain_reasoning: Option<(&'static str, String)> = None;
    let mut usage = None;
    let mut terminal = false;
    let mut finish: Option<String> = None;
    let streamed: Result<()> = async {
        let mut stream = resp.bytes_stream();
        let mut buf = Vec::new();
        // What came before any event, for a server that ignores `stream: true`.
        let mut saw_event = false;
        let mut raw: Vec<u8> = Vec::new();
        let idle = tokio::time::sleep(STREAM_IDLE);
        tokio::pin!(idle);
        let mut ended = false;
        'stream: loop {
            tokio::select! {
                chunk = stream.next() => {
                    match chunk {
                        Some(Ok(bytes)) => {
                            buf.extend_from_slice(&bytes);
                            if req.provider.is_custom() && !saw_event && raw.len() < WHOLE_REPLY_MAX {
                                raw.extend_from_slice(&bytes);
                            }
                            let quiet = if terminal { AFTER_FINISH } else { STREAM_IDLE };
                            idle.as_mut().reset(tokio::time::Instant::now() + quiet);
                        }
                        Some(Err(e)) => {
                            return Err(RequestFailure::transient(said!(
                                "error-connection-dropped",
                                why = e.to_string()
                            )).into());
                        }
                        None => {
                            ended = true;
                            // A last event with no blank line after it is still an event.
                            if !buf.is_empty() {
                                buf.extend_from_slice(b"\n\n");
                            }
                        }
                    }
                }
                _ = &mut idle => {
                    if terminal {
                        break 'stream;
                    }
                    return Err(RequestFailure::transient(said!(
                        "error-provider-silent",
                        seconds = STREAM_IDLE.as_secs()
                    )).into());
                }
                cmd = commands.recv() => keep_command(cmd, kept, shutdown)?,
            }
            for data in sse_events(&mut buf) {
                saw_event = true;
                if data == "[DONE]" {
                    terminal = true;
                    break 'stream;
                }
                let Ok(v) = serde_json::from_str::<Value>(&data) else {
                    continue;
                };
                // A mid-stream `{"error": …}` frame carries no choices: without this it is
                // skipped and the real reason dies as "connection closed early".
                let error = v.get("error").or_else(|| v["choices"][0].get("error"));
                if let Some(e) = error.filter(|e| !e.is_null()) {
                    return Err(failure::classify_stream_error(e).into());
                }
                usage = openai_usage(&v).or(usage);
                for choice in v["choices"].as_array().into_iter().flatten() {
                    if !choice["finish_reason"].is_null() {
                        terminal = true;
                        idle.as_mut()
                            .reset(tokio::time::Instant::now() + AFTER_FINISH);
                    }
                    if let Some(f) = choice["finish_reason"].as_str() {
                        finish = Some(match f {
                            "model_context_window_exceeded" => "length".to_string(),
                            other => other.to_string(),
                        });
                    }
                }
                let d = &v["choices"][0]["delta"];
                if let Some(parts) = d.get("reasoning_details").and_then(|r| r.as_array()) {
                    details.extend(parts.iter().cloned());
                }
                // Kept in the field it came in: that's the field its provider wants back.
                for field in ["reasoning_content", "reasoning"] {
                    if let Some(piece) = d[field].as_str().filter(|s| !s.is_empty()) {
                        match &mut plain_reasoning {
                            Some((_, all)) => all.push_str(piece),
                            None => plain_reasoning = Some((field, piece.to_string())),
                        }
                        break;
                    }
                }
                if let Some(r) = reasoning_text(d) {
                    events.send(AgentEvent::ReasoningDelta(r)).await?;
                }
                // Empty content deltas say nothing but still break a reasoning span on the
                // other end of this channel (MiMo sends one between reasoning deltas), and a
                // few providers send content parts, not a string.
                if let Some(t) = content_text(d).filter(|t| !t.is_empty()) {
                    text.push_str(&t);
                    events.send(AgentEvent::TextDelta(t)).await?;
                }
                if let Some(calls) = d.get("tool_calls").and_then(|t| t.as_array()) {
                    for (pos, call) in calls.iter().enumerate() {
                        // `index` missing: a single-call chunk is pos 0; several in one chunk
                        // keep their order rather than all merging into slot 0. A call with
                        // an id other than the one in that slot is a new call (one per chunk,
                        // each without an index), so it opens a slot of its own.
                        let mut idx = call
                            .get("index")
                            .and_then(|i| i.as_u64())
                            .map(|i| i as usize)
                            .unwrap_or(pos);
                        // No answer has this many: a number that makes no sense isn't a size.
                        if idx >= MAX_CALLS_IN_ANSWER {
                            continue;
                        }
                        if call.get("index").is_none() {
                            let id = call.get("id").and_then(|i| i.as_str()).unwrap_or_default();
                            if !id.is_empty()
                                && tool_calls
                                    .get(idx)
                                    .is_some_and(|t| !t.id.is_empty() && !t.id.ends_with(id))
                            {
                                idx = tool_calls.len();
                            }
                        }
                        if tool_calls.len() <= idx {
                            tool_calls.resize_with(idx + 1, AccumulatedToolCall::default);
                        }
                        // id and name may stream in pieces or repeat whole each chunk:
                        // `ends_with` takes either without doubling the repeat.
                        if let Some(id) = call.get("id").and_then(|i| i.as_str()) {
                            if !tool_calls[idx].id.ends_with(id) {
                                tool_calls[idx].id.push_str(id);
                            }
                        }
                        if let Some(f) = call.get("function") {
                            if let Some(n) = f.get("name").and_then(|n| n.as_str()) {
                                if !tool_calls[idx].name.ends_with(n) {
                                    tool_calls[idx].name.push_str(n);
                                }
                            }
                            // Text, or for a few providers the object itself.
                            match f.get("arguments") {
                                Some(Value::String(a)) => tool_calls[idx].arguments.push_str(a),
                                Some(a @ Value::Object(_)) => {
                                    tool_calls[idx].arguments = a.to_string();
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
            if ended {
                break;
            }
        }
        // No event at all, and a body: a server that doesn't stream answers with the finished
        // reply in one piece. Read it as the stream would have been.
        if req.provider.is_custom() && !saw_event && !raw.is_empty() {
            let first = raw.iter().find(|b| !b.is_ascii_whitespace()).copied();
            if matches!(first, Some(b'{')) {
                match custom::whole_reply(&raw) {
                    custom::Whole::Reply(reply) => {
                        if let Some(error) = &reply.error {
                            return Err(failure::classify_stream_error(error).into());
                        }
                        if let Some(r) = reply.reasoning.clone() {
                            events.send(AgentEvent::ReasoningDelta(r)).await?;
                        }
                        if !reply.text.is_empty() {
                            events
                                .send(AgentEvent::TextDelta(reply.text.clone()))
                                .await?;
                        }
                        text = reply.text;
                        tool_calls = reply.tool_calls;
                        finish = reply.finish.or(Some("stop".into()));
                        usage = reply.usage.or(usage);
                        terminal = true;
                    }
                    custom::Whole::Other(head) => {
                        return Err(RequestFailure {
                            kind: FailureKind::Fatal,
                            message: custom::not_a_chat_reply(req.provider, &head),
                            retry_after: None,
                            limit: None,
                        }
                        .into());
                    }
                }
            } else if !matches!(first, Some(b':')) {
                // A web page, or words, where the API should be (a comment line is a keep-alive).
                let head = String::from_utf8_lossy(&raw[..raw.len().min(200)])
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                let head: String = head.chars().take(60).collect();
                return Err(RequestFailure {
                    kind: FailureKind::Fatal,
                    message: custom::not_a_chat_reply(req.provider, &head),
                    retry_after: None,
                    limit: None,
                }
                .into());
            }
        }
        Ok(())
    }
    .await;
    if let Err(e) = streamed {
        partial.clone_from(&text);
        // What's on the screen is closed off, so a retry starts a message of its own rather than
        // running on from the middle of a sentence.
        if !text.is_empty() && !is_stop(&e) {
            events.send(AgentEvent::TextDone(text.clone())).await?;
        }
        return Err(e);
    }
    let failed_finish = match finish.as_deref() {
        Some("error") => Some(RequestFailure::transient(said!("error-provider-reported"))),
        Some("content_filter" | "safety" | "prohibited_content") => Some(RequestFailure {
            kind: FailureKind::Fatal,
            message: said!("error-content-filter"),
            retry_after: None,
            limit: None,
        }),
        _ if !terminal => Some(RequestFailure::transient(said!("error-connection-closed"))),
        _ => None,
    };
    if let Some(failed) = failed_finish {
        partial.clone_from(&text);
        if !text.is_empty() {
            events.send(AgentEvent::TextDone(text.clone())).await?;
        }
        return Err(failed.into());
    }
    let mut request_usage = None;
    if let Some((tokens, reported)) = usage {
        let cost = match reported {
            Some(usd) => Some(UsageCost::reported(usd)),
            None => trek_core::pricing::request(model, req.agent, &tokens, 0, false),
        };
        request_usage = Some((tokens, cost));
        events
            .send(AgentEvent::Usage {
                model: Some(model.to_string()),
                tokens,
                cost,
            })
            .await?;
    }

    // A slot opened by an index that was skipped holds nothing to run.
    tool_calls.retain(|c| !(c.name.is_empty() && c.arguments.trim().is_empty()));
    if req.no_tools {
        tool_calls.clear();
    }
    // No structured calls: some families write theirs as text, when their route's template doesn't
    // turn them into calls.
    if tool_calls.is_empty() && !req.no_tools && !text.is_empty() {
        let known: Vec<&str> = req
            .tools
            .iter()
            .filter_map(|t| t["function"]["name"].as_str())
            .collect();
        let (found, cleaned) = repair::parse_text_calls(&text, &known);
        if !found.is_empty() {
            tool_calls = found
                .into_iter()
                .map(|(name, arguments)| AccumulatedToolCall {
                    id: String::new(),
                    name,
                    arguments,
                })
                .collect();
            text = cleaned;
        }
    }
    repair::normalize_ids(&mut tool_calls, &mut quirks.seen_ids, |i| {
        format!("call_{i}_{}", next_id())
    });

    events.send(AgentEvent::TextDone(text.clone())).await?;
    Ok(TurnResponse {
        text,
        content: None,
        tool_calls,
        reasoning_details: merge_reasoning_details(details),
        reasoning: plain_reasoning,
        finish,
        usage: request_usage,
    })
}

/// Why [`direct_provider_models`] listed nothing: the Anthropic key is an organization's, and its
/// requests must name a workspace. The key itself is fine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NeedsWorkspace;

impl std::fmt::Display for NeedsWorkspace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("this Anthropic key needs a workspace ID")
    }
}

impl std::error::Error for NeedsWorkspace {}

/// Whether Anthropic's refusal (a 400) is about the workspace an organization's key must name.
fn names_workspace(answer: &str) -> bool {
    answer
        .to_ascii_lowercase()
        .contains("anthropic-workspace-id")
}

/// The models `req` (Anthropic's model list) answers with.
async fn anthropic_models(req: reqwest::RequestBuilder) -> Result<Vec<ModelInfo>> {
    let res = req.send().await?;
    let status = res.status();
    if !status.is_success() {
        if status.as_u16() == 400 && names_workspace(&res.text().await.unwrap_or_default()) {
            return Err(NeedsWorkspace.into());
        }
        bail!("Anthropic returned {status}");
    }
    let v: Value = res.json().await?;
    Ok(parse_anthropic_models(&v))
}

/// Anthropic's list, each model marked as it says (`mark_older_anthropic`). Other providers' lists
/// don't say which of their models are current.
fn parse_anthropic_models(v: &Value) -> Vec<ModelInfo> {
    let mut models = parse_direct_models(v);
    trek_core::catalog::mark_older_anthropic(&mut models, v);
    models
}

/// Query live models from a direct provider (OpenRouter, DeepSeek, Ollama, etc.).
/// [`NeedsWorkspace`] is the error for an organization's Anthropic key with no workspace saved.
pub async fn direct_provider_models(
    provider_id: &str,
    api_key: Option<String>,
) -> Result<Vec<ModelInfo>> {
    let provider =
        direct_provider(provider_id).with_context(|| format!("unknown provider {provider_id}"))?;
    // OpenRouter's list answers anyone, and may be asked for while a message is typed (`session`):
    // no key goes with it.
    let key = match provider.id {
        "openrouter" => None,
        _ => api_key.or_else(|| secrets::api_key(&provider.key_account())),
    };

    if provider.needs_key() && provider.id != "openrouter" && key.is_none() {
        return Ok(vec![]);
    }

    // OpenRouter's list is a large download.
    let client = if provider.is_custom() {
        custom::client(Some(Duration::from_secs(30)))
    } else {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()?
    };

    if provider.id == "ollama" {
        let url = provider.url().trim_end_matches("/v1").to_string() + "/api/tags";
        let res = client.get(url).send().await?;
        if !res.status().is_success() {
            bail!("ollama returned {}", res.status());
        }
        let v: Value = res.json().await?;
        let models = v["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| {
                m["name"].as_str().map(|name| ModelInfo {
                    id: name.to_string(),
                    name: name.to_string(),
                    efforts: vec![],
                    tier: 0,
                    fast: None,
                    context: None,
                    caps: None,
                    about: None,
                    older: false,
                })
            })
            .collect();
        return Ok(models);
    }

    if provider.wire == Wire::Anthropic {
        let mut req = client.get("https://api.anthropic.com/v1/models?limit=1000");
        if let Some(ref k) = key {
            req = anthropic_auth(
                req,
                k,
                trek_core::settings::secrets::anthropic_workspace().as_deref(),
            );
        } else {
            req = req.header("anthropic-version", "2023-06-01");
        }
        return anthropic_models(req).await;
    }

    let mut req = client.get(format!("{}/models", provider.url()));
    if let Some(ref k) = key {
        req = req.bearer_auth(k);
    }
    let res = req.send().await?;
    if !res.status().is_success() {
        bail!("{} returned {}", provider.name, res.status());
    }
    let v: Value = res.json().await?;
    Ok(parse_direct_models(&v))
}

/// What asking a provider about a key found: it works, the provider says it's wrong, or the
/// provider couldn't be asked (offline, down, rate limited: nothing to say about the key).
#[derive(Debug, Clone, PartialEq)]
pub enum KeyCheck {
    /// The provider accepted it, and listed this many models for it (OpenRouter's list answers
    /// anyone, so its key endpoint is asked instead and the count is 0).
    Works(usize),
    /// The provider answered that the key is not valid (its HTTP status).
    Refused(u16),
    /// Anthropic accepted the key's shape but it is scoped to the organization: the request
    /// needs `anthropic-workspace-id`. The key is not invalid.
    NeedsWorkspace,
    /// The provider could not be asked, or answered something that says nothing of the key.
    Unchecked(String),
}

/// `x-api-key`, the API version, and the workspace when an organization key needs one.
fn anthropic_auth(
    req: reqwest::RequestBuilder,
    key: &str,
    workspace: Option<&str>,
) -> reqwest::RequestBuilder {
    let req = req
        .header("x-api-key", key)
        .header("anthropic-version", "2023-06-01");
    match workspace.map(str::trim).filter(|w| !w.is_empty()) {
        Some(id) => req.header("anthropic-workspace-id", id),
        None => req,
    }
}

/// Ask provider `provider_id` whether `key` is valid, with a request that spends nothing: its
/// model list (OpenRouter's key endpoint). `workspace` is Anthropic's `wrkspc_…` id.
pub async fn check_api_key(provider_id: &str, key: &str, workspace: Option<&str>) -> KeyCheck {
    check_api_key_at(provider_id, key, workspace, None).await
}

async fn check_api_key_at(
    provider_id: &str,
    key: &str,
    workspace: Option<&str>,
    base: Option<&str>,
) -> KeyCheck {
    let Some(provider) = direct_provider(provider_id) else {
        return KeyCheck::Unchecked(format!("unknown provider {provider_id}"));
    };
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
    {
        Ok(c) => c,
        Err(e) => return KeyCheck::Unchecked(e.to_string()),
    };
    let base = base.unwrap_or(provider.base_url).trim_end_matches('/');
    let req = if provider.wire == Wire::Anthropic {
        anthropic_auth(
            client.get(format!("{base}/v1/models?limit=1000")),
            key,
            workspace,
        )
    } else if provider.id == "openrouter" {
        client.get(format!("{base}/auth/key")).bearer_auth(key)
    } else {
        client.get(format!("{base}/models")).bearer_auth(key)
    };
    let res = match req.send().await {
        Ok(r) => r,
        Err(e) => return KeyCheck::Unchecked(e.without_url().to_string()),
    };
    let status = res.status();
    // Google answers a key it doesn't know with 400. Anthropic answers an organization
    // key that has no workspace with 400 and names the header, which is not a bad key.
    if status.as_u16() == 400 && provider.wire == Wire::Anthropic {
        let text = res.text().await.unwrap_or_default();
        if names_workspace(&text) {
            return KeyCheck::NeedsWorkspace;
        }
        return KeyCheck::Refused(400);
    }
    if matches!(status.as_u16(), 400 | 401 | 403) {
        return KeyCheck::Refused(status.as_u16());
    }
    if !status.is_success() {
        return KeyCheck::Unchecked(format!("{} answered {status}", provider.name));
    }
    let models = if provider.id == "openrouter" {
        0
    } else {
        res.json::<Value>()
            .await
            .map(|v| parse_direct_models(&v).len())
            .unwrap_or(0)
    };
    KeyCheck::Works(models)
}

/// What a provider's model list says a model can take. `None` when it says nothing, as most do.
fn model_caps(m: &Value) -> Option<ModelCaps> {
    let parameters = m["supported_parameters"].as_array();
    let takes = |name: &str| parameters.map(|p| p.iter().any(|v| v == name));
    let caps = ModelCaps {
        // OpenRouter's, then Anthropic's and Gemini's own lists.
        max_output: m["top_provider"]["max_completion_tokens"]
            .as_u64()
            .or_else(|| m["max_tokens"].as_u64())
            .or_else(|| m["outputTokenLimit"].as_u64())
            .filter(|n| *n > 0),
        tools: takes("tools"),
        reasoning: takes("reasoning"),
        efforts: m["reasoning"]["supported_efforts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(String::from)
            .collect(),
        images: m["architecture"]["input_modalities"]
            .as_array()
            .map(|a| a.iter().any(|v| v == "image"))
            .or_else(|| m["capabilities"]["image_input"]["supported"].as_bool()),
    };
    (caps != ModelCaps::default()).then_some(caps)
}

/// The efforts Anthropic's model list says a model takes. One that takes none but has a thinking
/// budget is offered what Trek turns into one (`ClaudeModel::budget`).
fn listed_efforts(m: &Value) -> Vec<Effort> {
    let capabilities = &m["capabilities"];
    let takes = |e: &Effort| capabilities["effort"][e.as_str()]["supported"] == true;
    let efforts: Vec<Effort> = Effort::ALL.into_iter().filter(takes).collect();
    if efforts.is_empty() && capabilities["thinking"]["types"]["enabled"]["supported"] == true {
        return vec![Effort::Off, Effort::Low, Effort::Medium, Effort::High];
    }
    efforts
}

pub(crate) fn parse_direct_models(v: &Value) -> Vec<ModelInfo> {
    let mut models = Vec::new();
    let items = v["data"].as_array().or_else(|| v["models"].as_array());
    for m in items.into_iter().flatten() {
        let caps = model_caps(m);
        // Every request has tools in it, so a model that takes none could only fail.
        if caps.as_ref().and_then(|c| c.tools) == Some(false) {
            continue;
        }
        if let Some(raw_id) = m["id"].as_str().or_else(|| m["name"].as_str()) {
            let id = raw_id.strip_prefix("models/").unwrap_or(raw_id).to_string();
            let name = m["display_name"]
                .as_str()
                .or_else(|| m["name"].as_str())
                .map(|n| n.strip_prefix("models/").unwrap_or(n))
                .filter(|n| !n.trim().is_empty())
                .unwrap_or(&id)
                .to_string();
            models.push(ModelInfo {
                id,
                name,
                efforts: listed_efforts(m),
                tier: models.len().min(255) as u8,
                fast: None,
                // OpenRouter and most OpenAI-style lists, Anthropic's, Gemini's, vLLM's.
                context: [
                    "context_length",
                    "max_input_tokens",
                    "inputTokenLimit",
                    "max_model_len",
                ]
                .iter()
                .find_map(|k| m[*k].as_u64())
                .or_else(|| m["top_provider"]["context_length"].as_u64())
                .filter(|n| *n > 0),
                caps,
                about: None,
                older: false,
            });
        }
    }
    models
}

pub fn cache_direct_models(provider_id: &str, models: &[ModelInfo]) {
    if trek_core::paths::isolated() {
        return;
    }
    let cache_dir = trek_core::paths::data_dir().join("direct-models");
    let _ = std::fs::create_dir_all(&cache_dir);
    let file = cache_dir.join(format!("{provider_id}.json"));
    let tmp = cache_dir.join(format!("{provider_id}.json.tmp"));
    if let Ok(json) = serde_json::to_string(models) {
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &file);
        }
    }
}

/// Where `cache_direct_models` keeps a provider's list (none in an isolated Trek).
fn cached_direct_models_file(provider_id: &str) -> Option<std::path::PathBuf> {
    (!trek_core::paths::isolated()).then(|| {
        trek_core::paths::data_dir()
            .join("direct-models")
            .join(format!("{provider_id}.json"))
    })
}

pub fn cached_direct_models(provider_id: &str) -> Vec<ModelInfo> {
    cached_direct_models_file(provider_id)
        .and_then(|file| std::fs::read_to_string(file).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// When the cached list was last written: a stat, for telling whether it changed without
/// reading it.
fn cached_direct_models_stamp(provider_id: &str) -> Option<std::time::SystemTime> {
    std::fs::metadata(cached_direct_models_file(provider_id)?)
        .and_then(|m| m.modified())
        .ok()
}

/// Drop the list kept for `provider_id`: its endpoint was removed or moved.
pub fn forget_direct_models(provider_id: &str) {
    if let Some(file) = cached_direct_models_file(provider_id) {
        let _ = std::fs::remove_file(file);
    }
}

pub fn load_all_cached_direct_models() -> HashMap<String, Vec<ModelInfo>> {
    let mut map = HashMap::new();
    for provider in trek_core::catalog::DIRECT_PROVIDERS
        .iter()
        .chain(trek_core::custom_endpoint::providers())
    {
        let models = cached_direct_models(provider.id);
        if !models.is_empty() {
            map.insert(provider.id.to_string(), models);
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key the provider turns down says where to change it; other refusals don't.
    #[test]
    fn a_refused_key_points_at_settings() {
        assert!(key_refused(401, "invalid x-api-key"));
        assert!(key_refused(
            400,
            "API key not valid. Please pass a valid API key."
        ));
        assert!(key_refused(403, "Incorrect API key provided"));
        assert!(!key_refused(400, "max_tokens: too large"));
        assert!(!key_refused(403, "model not allowed"));
        let e = request_error(
            reqwest::StatusCode::UNAUTHORIZED,
            &reqwest::header::HeaderMap::new(),
            "Anthropic API 401 Unauthorized: invalid x-api-key".into(),
        );
        let said = e.to_string();
        assert!(said.starts_with("Anthropic API 401 Unauthorized"), "{said}");
        assert!(
            said.ends_with(said!("error-key-refused").as_str()),
            "{said}"
        );
        let e = request_error(
            reqwest::StatusCode::BAD_REQUEST,
            &reqwest::header::HeaderMap::new(),
            "400 Bad Request: max_tokens: too large".into(),
        );
        assert!(!e.to_string().contains("Settings → Models"));
    }

    /// No connection says which host and what to check, not reqwest's "error sending request for
    /// url (…)".
    #[test]
    fn an_unreachable_provider_is_named_in_plain_words() {
        assert_eq!(
            unreachable(
                Some("api.anthropic.com"),
                true,
                "error sending request for url"
            ),
            "Couldn't reach api.anthropic.com. Check the internet connection"
        );
        assert_eq!(
            unreachable(Some("api.anthropic.com"), false, "body error"),
            "Couldn't reach the provider: body error"
        );
        assert_eq!(
            unreachable(None, true, "builder error"),
            "Couldn't reach the provider: builder error"
        );
    }

    /// One request as these tests want to make it: the parts that vary, the rest from defaults.
    #[allow(clippy::too_many_arguments)]
    async fn openai_turn(
        client: &reqwest::Client,
        agent: &AgentId,
        base_url: &str,
        key: Option<&str>,
        local: bool,
        _include_usage: bool,
        model: &str,
        effort: Effort,
        system: &str,
        history: &[Value],
        tools: &[Value],
        events: &async_channel::Sender<AgentEvent>,
        commands: &async_channel::Receiver<Command>,
        kept: &mut VecDeque<Command>,
        shutdown: &mut bool,
    ) -> Result<TurnResponse> {
        let id = match agent {
            AgentId::Direct(p) if p == "openai" => "openai",
            AgentId::Direct(p) if p == "openrouter" => "openrouter",
            AgentId::Direct(p) if p == "deepseek" => "deepseek",
            _ => "local",
        };
        let provider = DirectProvider {
            id,
            name: "test",
            base_url: "",
            wire: Wire::OpenAiChat,
            env_key: None,
            local,
        };
        super::openai_turn(
            &TurnRequest {
                client,
                agent,
                provider: &provider,
                url: base_url,
                key,
                model,
                effort,
                system,
                history,
                tools,
                no_tools: false,
                max_output: None,
                caps: None,
                session_id: "test",
            },
            &mut Quirks::default(),
            &mut String::new(),
            events,
            commands,
            kept,
            shutdown,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn anthropic_turn(
        client: &reqwest::Client,
        url: &str,
        key: &str,
        model: &str,
        effort: Effort,
        system: &str,
        history: &[Value],
        tools: &[Value],
        thread: &mut Thread,
        events: &async_channel::Sender<AgentEvent>,
        commands: &async_channel::Receiver<Command>,
        kept: &mut VecDeque<Command>,
        shutdown: &mut bool,
    ) -> Result<TurnResponse> {
        let agent = AgentId::Direct("anthropic".into());
        let provider = DirectProvider {
            id: "anthropic",
            name: "test",
            base_url: "",
            wire: Wire::Anthropic,
            env_key: None,
            local: false,
        };
        super::anthropic_turn(
            &TurnRequest {
                client,
                agent: &agent,
                provider: &provider,
                url,
                key: Some(key),
                model,
                effort,
                system,
                history,
                tools,
                no_tools: false,
                max_output: None,
                caps: None,
                session_id: "test",
            },
            thread,
            &mut String::new(),
            events,
            commands,
            kept,
            shutdown,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_tool(
        name: &str,
        args_json: &str,
        cwd: &Path,
        read_only: bool,
        hand_holding: HandHolding,
        allowed_for_session: &mut HashSet<String>,
        options: &DirectOptions,
        script: bool,
        events: &async_channel::Sender<AgentEvent>,
        commands: &async_channel::Receiver<Command>,
        kept: &mut VecDeque<Command>,
        shutdown: &mut bool,
    ) -> Result<(String, bool, Option<(u32, u32)>)> {
        super::execute_tool(
            name,
            args_json,
            cwd,
            read_only,
            hand_holding,
            allowed_for_session,
            options,
            script,
            &mcp::McpHub::new(Vec::new()),
            &mut BackgroundGroups::default(),
            events,
            commands,
            kept,
            shutdown,
        )
        .await
    }

    async fn read_request_head(socket: &mut tokio::net::TcpStream) {
        use tokio::io::AsyncReadExt as _;
        let mut head = vec![];
        let mut buf = [0u8; 1024];
        while !head.windows(4).any(|w| w == b"\r\n\r\n") {
            match socket.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => head.extend_from_slice(&buf[..n]),
            }
        }
    }

    async fn sse_server(body: &'static str) -> String {
        use tokio::io::AsyncWriteExt as _;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            read_request_head(&mut socket).await;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            let _ = socket.shutdown().await;
        });
        url
    }

    /// A server that answers the one request it gets with `status` and `body`, and hands back
    /// the request head it read.
    async fn status_server(
        status: &'static str,
        body: &'static str,
    ) -> (String, tokio::sync::oneshot::Receiver<String>) {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (tx, rx) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut head = vec![];
            let mut buf = [0u8; 1024];
            while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                match socket.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => head.extend_from_slice(&buf[..n]),
                }
            }
            let _ = tx.send(String::from_utf8_lossy(&head).to_lowercase());
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            let _ = socket.shutdown().await;
        });
        (url, rx)
    }

    #[tokio::test]
    async fn listing_the_models_says_when_an_organizations_key_needs_a_workspace() {
        let list = async |status, body| {
            let (url, _) = status_server(status, body).await;
            anthropic_models(reqwest::Client::new().get(url)).await
        };
        let needs = list(
            "400 Bad Request",
            r#"{"type":"error","error":{"message":"This API key is not scoped to a workspace, so this request must include the anthropic-workspace-id header"}}"#,
        )
        .await
        .unwrap_err();
        assert!(needs.is::<NeedsWorkspace>(), "{needs}");
        // Any other refusal isn't about a workspace.
        for status in ["400 Bad Request", "401 Unauthorized"] {
            let other = list(status, "{}").await.unwrap_err();
            assert!(!other.is::<NeedsWorkspace>(), "{other}");
        }
        let listed = list("200 OK", r#"{"data":[{"id":"claude"}]}"#).await;
        assert_eq!(listed.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_key_is_checked_with_the_model_list_and_a_refusal_is_said() {
        // A good key: the list answers, and the key went as a bearer token to /models.
        let (url, head) =
            status_server("200 OK", r#"{"data":[{"id":"gpt-x"},{"id":"gpt-y"}]}"#).await;
        assert_eq!(
            check_api_key_at("openai", "sk-good", None, Some(&url)).await,
            KeyCheck::Works(2)
        );
        let head = head.await.unwrap();
        assert!(head.starts_with("get /models "), "{head}");
        assert!(head.contains("authorization: bearer sk-good"), "{head}");

        // Anthropic's own header and version.
        let (url, head) = status_server("200 OK", r#"{"data":[]}"#).await;
        assert_eq!(
            check_api_key_at("anthropic", "sk-ant", None, Some(&url)).await,
            KeyCheck::Works(0)
        );
        let head = head.await.unwrap();
        assert!(head.starts_with("get /v1/models?limit=1000 "), "{head}");
        assert!(head.contains("x-api-key: sk-ant"), "{head}");
        assert!(!head.contains("anthropic-workspace-id"), "{head}");

        // An organization key without a workspace is not a bad key.
        let (url, _) = status_server(
            "400 Bad Request",
            r#"{"type":"error","error":{"message":"This API key is not scoped to a workspace, so this request must include the anthropic-workspace-id header"}}"#,
        )
        .await;
        assert_eq!(
            check_api_key_at("anthropic", "sk-ant-org", None, Some(&url)).await,
            KeyCheck::NeedsWorkspace
        );
        // With the workspace, the same check sends the header.
        let (url, head) = status_server("200 OK", r#"{"data":[{"id":"claude"}]}"#).await;
        assert_eq!(
            check_api_key_at("anthropic", "sk-ant-org", Some("wrkspc_1"), Some(&url)).await,
            KeyCheck::Works(1)
        );
        let head = head.await.unwrap();
        assert!(head.contains("anthropic-workspace-id: wrkspc_1"), "{head}");

        // OpenRouter's list answers anyone, so its key endpoint is asked.
        let (url, head) = status_server("200 OK", r#"{"data":{"label":"k"}}"#).await;
        assert_eq!(
            check_api_key_at("openrouter", "sk-or", None, Some(&url)).await,
            KeyCheck::Works(0)
        );
        assert!(head.await.unwrap().starts_with("get /auth/key "));

        // A wrong key is refused, whichever way the provider says so.
        let (url, _) = status_server("401 Unauthorized", "{}").await;
        assert_eq!(
            check_api_key_at("openai", "nope", None, Some(&url)).await,
            KeyCheck::Refused(401)
        );
        let (url, _) = status_server("400 Bad Request", "{}").await;
        assert_eq!(
            check_api_key_at("google", "nope", None, Some(&url)).await,
            KeyCheck::Refused(400)
        );

        // A busy provider or no answer at all says nothing about the key.
        let (url, _) = status_server("429 Too Many Requests", "{}").await;
        assert!(matches!(
            check_api_key_at("openai", "k", None, Some(&url)).await,
            KeyCheck::Unchecked(_)
        ));
        assert!(matches!(
            check_api_key_at("openai", "k", None, Some("http://127.0.0.1:1")).await,
            KeyCheck::Unchecked(_)
        ));
    }

    #[test]
    fn a_429_is_a_limit_and_other_failures_are_not() {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert("retry-after", "30".parse().unwrap());
        // A short wait is waited out, with the limit kept in case the tries run out.
        let e = request_error(
            reqwest::StatusCode::TOO_MANY_REQUESTS,
            &headers,
            "429 Too Many Requests: Rate limit exceeded".into(),
        );
        let failed = e.downcast_ref::<RequestFailure>().expect("a failure");
        assert!(failed.is_retryable());
        assert_eq!(failed.retry_after, Some(Duration::from_secs(30)));
        assert!(
            failed
                .limit
                .as_ref()
                .and_then(|l| l.resets_at)
                .is_some_and(|at| (at - trek_core::store::now_ms() - 30_000).abs() < 5_000)
        );
        // A long one is a usage limit, said at once.
        let mut far = reqwest::header::HeaderMap::new();
        far.insert("retry-after", "3600".parse().unwrap());
        let e = request_error(
            reqwest::StatusCode::TOO_MANY_REQUESTS,
            &far,
            "429 Too Many Requests: Rate limit exceeded".into(),
        );
        assert!(e.downcast_ref::<crate::limits::LimitError>().is_some());
        assert_eq!(
            format!("{e:#}"),
            "429 Too Many Requests: Rate limit exceeded"
        );
        let e = request_error(
            reqwest::StatusCode::BAD_REQUEST,
            &headers,
            "400 Bad Request: no such model".into(),
        );
        assert!(e.downcast_ref::<crate::limits::LimitError>().is_none());
    }

    #[test]
    fn sse_splits_complete_events_with_either_line_ending() {
        let mut buf = b"data: {\"a\":1}\n\ndata: [DONE]\r\n\r\ndata: {\"b\"".to_vec();
        assert_eq!(
            sse_events(&mut buf),
            vec!["{\"a\":1}".to_string(), "[DONE]".to_string()]
        );
        assert_eq!(buf, b"data: {\"b\"");
        buf.extend_from_slice(b":\"\xc3");
        assert!(sse_events(&mut buf).is_empty());
        buf.extend_from_slice(b"\xa9\"}\r\ndata: second line\r\n\r\n");
        assert_eq!(
            sse_events(&mut buf),
            vec!["{\"b\":\"\u{e9}\"}\nsecond line".to_string()]
        );
    }

    #[test]
    fn appending_deltas_updates_the_existing_string() {
        let mut blocks = vec![json!({"type":"text","text":"one"})];
        append(&mut blocks, 0, "text", " two");
        append(&mut blocks, 0, "text", " three");
        assert_eq!(blocks[0]["text"], "one two three");

        append(&mut blocks, 0, "signature", "sig_xyz");
        assert_eq!(blocks[0]["signature"], "sig_xyz");
        append(&mut blocks, 0, "signature", "_more");
        assert_eq!(blocks[0]["signature"], "sig_xyz_more");
    }

    #[test]
    fn streaming_keeps_non_control_commands_in_order() {
        let mut kept = VecDeque::new();
        let mut shutdown = false;
        for command in [
            Command::SetHandHolding(trek_core::HandHolding::Supervised),
            Command::SetModel {
                model: "next".into(),
                effort: Effort::Medium,
            },
            Command::SetModes {
                plan: true,
                fast: Some("fast".into()),
                effort: Effort::High,
            },
            Command::Prompt {
                text: "steer".into(),
                images: vec![],
            },
        ] {
            keep_command(Ok(command), &mut kept, &mut shutdown).unwrap();
        }
        assert!(matches!(
            kept.pop_front(),
            Some(Command::SetHandHolding(trek_core::HandHolding::Supervised))
        ));
        assert!(
            matches!(kept.pop_front(), Some(Command::SetModel { model, .. }) if model == "next")
        );
        assert!(matches!(
            kept.pop_front(),
            Some(Command::SetModes {
                effort: Effort::High,
                ..
            })
        ));
        assert!(matches!(kept.pop_front(), Some(Command::Prompt { text, .. }) if text == "steer"));
        assert!(!shutdown && kept.is_empty());
    }

    #[tokio::test]
    async fn a_locked_key_is_explained_at_send_never_prompted_for() {
        // Saved by "another build" (isolated: the in-memory store).
        trek_core::keychain::plant_locked("groq", "gsk-from-before");
        let config = SessionConfig {
            agent: AgentId::Direct("groq".into()),
            cwd: std::env::temp_dir(),
            model: Some("m".into()),
            effort: Effort::Off,
            hand_holding: HandHolding::Auto,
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
        };
        let (_commands, commands_rx) = async_channel::unbounded();
        let (events_tx, _events) = async_channel::unbounded();
        let err = run(config, commands_rx, events_tx).await.unwrap_err();
        assert!(
            err.to_string().contains("locked") && err.to_string().contains("Settings → Models"),
            "{err}"
        );
    }

    #[tokio::test]
    async fn response_headers_keep_commands_and_time_out() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            read_request_head(&mut socket).await;
            tokio::time::sleep(Duration::from_millis(30)).await;
            use tokio::io::AsyncWriteExt as _;
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
                .await
                .unwrap();
        });
        let (tx, rx) = async_channel::unbounded();
        tx.send(Command::SetModes {
            plan: true,
            fast: None,
            effort: Effort::High,
        })
        .await
        .unwrap();
        tx.send(Command::Prompt {
            text: "steer".into(),
            images: vec![],
        })
        .await
        .unwrap();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        send_request(
            reqwest::Client::new().get(&url),
            &rx,
            &mut kept,
            &mut shutdown,
            Duration::from_secs(1),
        )
        .await
        .unwrap();
        assert!(matches!(
            kept.pop_front(),
            Some(Command::SetModes {
                effort: Effort::High,
                ..
            })
        ));
        assert!(matches!(kept.pop_front(), Some(Command::Prompt { text, .. }) if text == "steer"));

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let (_socket, _) = listener.accept().await.unwrap();
            tokio::time::sleep(Duration::from_secs(1)).await;
        });
        let e = send_request(
            reqwest::Client::new().get(&url),
            &rx,
            &mut kept,
            &mut shutdown,
            Duration::from_millis(20),
        )
        .await
        .unwrap_err();
        assert!(
            e.to_string()
                .contains("Timed out waiting for response headers"),
            "{e:#}"
        );
    }

    #[tokio::test]
    async fn openai_stream_requires_a_terminal_marker() {
        let client = reqwest::Client::new();
        let (_tx, commands) = async_channel::unbounded();
        let (events, _rx) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        let complete = sse_server(
            "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\n",
        )
        .await;
        let answer = openai_turn(
            &client,
            &AgentId::Direct("local".into()),
            &complete,
            None,
            true,
            false,
            "m",
            Effort::Off,
            "sys",
            &[],
            &direct_tools(),
            &events,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap();
        assert_eq!(answer.text, "ok");

        let incomplete = sse_server("data: {\"choices\":[{\"delta\":{\"content\":\"partial\"},\"finish_reason\":null}]}\n\n").await;
        let e = openai_turn(
            &client,
            &AgentId::Direct("local".into()),
            &incomplete,
            None,
            true,
            false,
            "m",
            Effort::Off,
            "sys",
            &[],
            &direct_tools(),
            &events,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap_err();
        assert!(
            e.to_string()
                .contains("connection closed before the answer finished"),
            "{e:#}"
        );
    }

    #[tokio::test]
    async fn openai_stream_skips_empty_content_and_reads_reasoning() {
        let client = reqwest::Client::new();
        let (_tx, commands) = async_channel::unbounded();
        let (events, rx) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        let body = concat!(
            "data: {\"choices\":[{\"delta\":{\"reasoning\":\"think\",\"content\":\"\"},\"finish_reason\":null}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"reasoning_details\":[{\"type\":\"reasoning.text\",\"text\":\" more\"}],\"content\":\"\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"},\"finish_reason\":\"stop\"}]}\n\n",
        );
        let url = sse_server(body).await;
        let answer = openai_turn(
            &client,
            &AgentId::Direct("local".into()),
            &url,
            None,
            true,
            false,
            "m",
            Effort::Off,
            "sys",
            &[],
            &direct_tools(),
            &events,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap();
        assert_eq!(answer.text, "hi");
        assert_eq!(answer.reasoning_details.len(), 1);
        let (mut reasoning, mut text_deltas) = (String::new(), Vec::new());
        while let Ok(ev) = rx.try_recv() {
            match ev {
                AgentEvent::ReasoningDelta(t) => reasoning.push_str(&t),
                AgentEvent::TextDelta(t) => text_deltas.push(t),
                _ => {}
            }
        }
        assert_eq!(reasoning, "think more");
        assert_eq!(text_deltas, ["hi"]);
    }

    #[tokio::test]
    async fn openai_stream_reads_content_parts_and_reports_stream_errors() {
        let client = reqwest::Client::new();
        let (_tx, commands) = async_channel::unbounded();
        let (events, _rx) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        let parts = sse_server("data: {\"choices\":[{\"delta\":{\"content\":[{\"type\":\"text\",\"text\":\"arr\"},{\"type\":\"text\",\"text\":\"ay\"}]},\"finish_reason\":\"stop\"}]}\n\n").await;
        let answer = openai_turn(
            &client,
            &AgentId::Direct("local".into()),
            &parts,
            None,
            true,
            false,
            "m",
            Effort::Off,
            "sys",
            &[],
            &direct_tools(),
            &events,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap();
        assert_eq!(answer.text, "array");

        let failed = sse_server("data: {\"choices\":[{\"delta\":{\"content\":\"part\"}}]}\n\ndata: {\"error\":{\"message\":\"provider exploded\"}}\n\n").await;
        let e = openai_turn(
            &client,
            &AgentId::Direct("local".into()),
            &failed,
            None,
            true,
            false,
            "m",
            Effort::Off,
            "sys",
            &[],
            &direct_tools(),
            &events,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap_err();
        assert!(e.to_string().contains("provider exploded"), "{e:#}");
    }

    #[tokio::test]
    async fn openai_stream_keeps_indexless_tool_calls_apart() {
        let client = reqwest::Client::new();
        let (_tx, commands) = async_channel::unbounded();
        let (events, _rx) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        let body = concat!(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"id\":\"a\",\"function\":{\"name\":\"read_file\",\"arguments\":\"{}\"}},{\"id\":\"b\",\"function\":{\"name\":\"bash\",\"arguments\":\"{}\"}}]}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":1,\"id\":\"b\",\"function\":{\"name\":\"bash\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n",
        );
        let url = sse_server(body).await;
        let answer = openai_turn(
            &client,
            &AgentId::Direct("local".into()),
            &url,
            None,
            true,
            false,
            "m",
            Effort::Off,
            "sys",
            &[],
            &direct_tools(),
            &events,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap();
        assert_eq!(answer.tool_calls.len(), 2);
        assert_eq!(answer.tool_calls[0].id, "a");
        assert_eq!(answer.tool_calls[0].name, "read_file");
        // The resent full id/name doesn't double; its arguments stay the first chunk's.
        assert_eq!(answer.tool_calls[1].id, "b");
        assert_eq!(answer.tool_calls[1].name, "bash");
        assert_eq!(answer.tool_calls[1].arguments, "{}");
    }

    #[tokio::test]
    async fn anthropic_stream_requires_message_stop() {
        let client = reqwest::Client::new();
        let (_tx, commands) = async_channel::unbounded();
        let (events, _rx) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        let complete = sse_server(
            "data: {\"type\":\"content_block_start\",\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"ok\"}}\n\ndata: {\"type\":\"message_stop\"}\n\n",
        )
        .await;
        let answer = anthropic_turn(
            &client,
            &complete,
            "key",
            "m",
            Effort::Off,
            "sys",
            &[],
            &direct_tools(),
            &mut Thread::default(),
            &events,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap();
        assert_eq!(answer.text, "ok");
    }

    #[test]
    fn parses_xml_tool_calls_format() {
        let text = "I will check git status.\n<tool_call>\n<function=bash>\n{\"command\": \"git status\"} \n</tool_call>\n";
        let (calls, cleaned) = repair::parse_text_calls(text, &["bash"]);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "bash");
        assert!(calls[0].1.contains("git status"));
        assert!(!cleaned.contains("<tool_call>"));
        assert!(cleaned.contains("I will check git status."));
    }

    #[tokio::test]
    async fn tool_execution_file_ops() {
        let temp_dir = std::env::temp_dir().join(format!("trek_test_direct_{}", next_id()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let cwd = &temp_dir;

        let (tx_events, _rx_events) = async_channel::unbounded();
        let (_tx_cmd, rx_cmd) = async_channel::unbounded();
        let mut kept = VecDeque::new();
        let mut shutdown = false;
        let mut allowed = HashSet::new();

        // 1. write_file
        let write_args = json!({
            "path": "test.txt",
            "content": "line 1\nline 2\nline 3"
        })
        .to_string();

        let (_out, ok, lines) = execute_tool(
            "write_file",
            &write_args,
            cwd,
            false,
            HandHolding::Auto,
            &mut allowed,
            &DirectOptions::default(),
            false,
            &tx_events,
            &rx_cmd,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap();
        assert!(ok);
        assert_eq!(lines, Some((3, 0)));

        // 2. read_file with line range
        let read_args = json!({
            "path": "test.txt",
            "start_line": 2,
            "end_line": 3
        })
        .to_string();

        let (out, ok, _) = execute_tool(
            "read_file",
            &read_args,
            cwd,
            false,
            HandHolding::Auto,
            &mut allowed,
            &DirectOptions::default(),
            false,
            &tx_events,
            &rx_cmd,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap();
        assert!(ok);
        assert!(out.contains("line 2"));
        assert!(!out.contains("line 1"));

        // 3. edit_file
        let edit_args = json!({
            "path": "test.txt",
            "old_str": "line 2",
            "new_str": "line two replacement"
        })
        .to_string();

        let (_out, ok, lines) = execute_tool(
            "edit_file",
            &edit_args,
            cwd,
            false,
            HandHolding::Auto,
            &mut allowed,
            &DirectOptions::default(),
            false,
            &tx_events,
            &rx_cmd,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap();
        assert!(ok);
        assert_eq!(lines, Some((1, 1)));

        let updated = std::fs::read_to_string(cwd.join("test.txt")).unwrap();
        assert!(updated.contains("line two replacement"));
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    /// `permitted_under` for `tool` on `target` with nobody to answer: what it says, and whether it
    /// asked.
    async fn rule_outcome(
        rules: &[PermissionRule],
        tool: &str,
        target: &str,
        level: HandHolding,
        allowed: &[&str],
    ) -> (Option<Permit>, Vec<AgentEvent>) {
        let (events, seen) = async_channel::unbounded();
        let (_keep, commands) = async_channel::unbounded();
        let mut allowed: HashSet<String> = allowed.iter().map(|a| a.to_string()).collect();
        let mut kept = VecDeque::new();
        let mut shutdown = false;
        let cwd = std::env::temp_dir().join("trek_rule_outcome");
        let run = permitted(
            rules,
            tool,
            target,
            &cwd,
            level,
            &mut allowed,
            &events,
            &commands,
            &mut kept,
            &mut shutdown,
        );
        // Asking waits for an answer nobody gives: the card is what's being looked for.
        let answer = tokio::time::timeout(Duration::from_millis(50), run)
            .await
            .ok()
            .map(|r| r.unwrap());
        drop(events);
        let mut out = vec![];
        while let Ok(e) = seen.recv().await {
            out.push(e);
        }
        (answer, out)
    }

    fn command_rule(
        pattern: &str,
        action: trek_core::permission_rules::RuleAction,
    ) -> PermissionRule {
        PermissionRule::new(RuleKind::Command, pattern, action)
    }

    #[tokio::test]
    async fn a_deny_rule_holds_at_every_level_and_tells_both_the_model_and_the_user() {
        use trek_core::permission_rules::RuleAction::Deny;
        for level in HandHolding::ALL {
            for line in ["rm x", "echo y; rm x", "FOO=1 \\rm x", "/bin/rm x", "$X y"] {
                let (answer, events) =
                    rule_outcome(&[command_rule("rm", Deny)], "bash", line, level, &[]).await;
                let Some(Permit::No(why)) = answer else {
                    panic!("{level:?} {line}: {answer:?}");
                };
                assert!(why.contains("Deny command `rm`"), "{why}");
                assert!(
                    matches!(&events[..], [AgentEvent::Notice(n)] if n.contains("Deny command `rm`")),
                    "{events:?}"
                );
            }
        }
        // "Allow for the session" doesn't get past it either.
        let (answer, _) = rule_outcome(
            &[command_rule("rm", Deny)],
            "bash",
            "rm x",
            HandHolding::Supervised,
            &["rm x"],
        )
        .await;
        assert!(matches!(answer, Some(Permit::No(_))));
    }

    #[tokio::test]
    async fn an_ask_rule_asks_at_full_access_and_past_a_session_allowance() {
        use trek_core::permission_rules::RuleAction::Ask;
        for (level, allowed) in [
            (HandHolding::FullAccess, vec![]),
            (HandHolding::Supervised, vec!["git push"]),
            (HandHolding::Auto, vec!["git push"]),
        ] {
            let (answer, events) = rule_outcome(
                &[command_rule("git push", Ask)],
                "bash",
                "git push",
                level,
                &allowed,
            )
            .await;
            assert_eq!(answer, None, "{level:?}: still waiting for the answer");
            assert!(
                matches!(
                    &events[..],
                    [AgentEvent::PermissionRequest { title, call: Some(c), .. }]
                        if title == "Run command" && c.target == "git push"
                ),
                "{events:?}"
            );
        }
    }

    #[tokio::test]
    async fn an_allow_rule_skips_the_card_only_for_what_it_covers() {
        use trek_core::permission_rules::RuleAction::Allow;
        let rules = [command_rule("git push", Allow)];
        let (answer, events) = rule_outcome(
            &rules,
            "bash",
            "git push origin",
            HandHolding::Supervised,
            &[],
        )
        .await;
        assert_eq!(answer, Some(Permit::Go));
        assert!(events.is_empty(), "{events:?}");
        for line in ["git push; rm x", "git push $(rm x)", "git pull"] {
            let (answer, events) =
                rule_outcome(&rules, "bash", line, HandHolding::Supervised, &[]).await;
            assert_eq!(answer, None, "{line}");
            assert!(matches!(
                &events[..],
                [AgentEvent::PermissionRequest { .. }]
            ));
        }
    }

    #[tokio::test]
    async fn rules_read_the_other_tools_too() {
        use trek_core::permission_rules::RuleAction::{Allow, Deny};
        let (answer, _) = rule_outcome(
            &[PermissionRule::new(RuleKind::Edit, "*.lock", Deny)],
            "write_file",
            "Cargo.lock",
            HandHolding::FullAccess,
            &[],
        )
        .await;
        assert!(matches!(answer, Some(Permit::No(_))));
        let (answer, _) = rule_outcome(
            &[PermissionRule::new(RuleKind::Edit, "~/.ssh/**", Allow)],
            "edit_file",
            "src/a.rs",
            HandHolding::FullAccess,
            &[],
        )
        .await;
        assert_eq!(answer, Some(Permit::Go), "no rule: the level's");
        let (answer, _) = rule_outcome(
            &[PermissionRule::new(RuleKind::Fetch, "evil.com", Deny)],
            "web_fetch",
            "https://a.evil.com/x",
            HandHolding::FullAccess,
            &[],
        )
        .await;
        assert!(matches!(answer, Some(Permit::No(_))));
        let (answer, _) = rule_outcome(
            &[PermissionRule::new(RuleKind::Tool, "mcp__github__*", Deny)],
            "mcp",
            "github create_issue",
            HandHolding::FullAccess,
            &[],
        )
        .await;
        assert!(matches!(answer, Some(Permit::No(_))));
    }

    #[test]
    fn the_testers_level_column_is_what_the_session_does() {
        let cwd = std::env::temp_dir();
        let ask = |call: Call, level| level_would_ask(&call, &cwd, level);
        let ls = || Call::command("bash", "ls -la");
        let rm = || Call::command("bash", "rm x");
        assert!(ask(ls(), HandHolding::Supervised));
        assert!(!ask(ls(), HandHolding::Auto));
        assert!(ask(rm(), HandHolding::Auto));
        assert!(!ask(rm(), HandHolding::FullAccess));
        assert!(ask(Call::edit("Write", "a.rs"), HandHolding::Supervised));
        assert!(!ask(Call::edit("Write", "a.rs"), HandHolding::Auto));
        assert!(ask(
            Call::edit("Write", "/elsewhere/a.rs"),
            HandHolding::Auto
        ));
    }

    #[test]
    fn safe_command_checks() {
        assert!(is_safe_command("git status"));
        assert!(is_safe_command("git log -n 5"));
        assert!(!is_safe_command("cargo check"));
        assert!(!is_safe_command("cargo clippy"));
        assert!(!is_safe_command("git diff --ext-diff"));
        assert!(!is_safe_command("git log -p --textconv"));
        assert!(!is_safe_command("rg --hostname-bin ./x foo"));
        assert!(is_safe_command("ls -la"));
        assert!(!is_safe_command("rm -rf /"));
        assert!(!is_safe_command("git status; rm -rf ."));
        assert!(!is_safe_command("git status && rm -rf ."));
        assert!(is_safe_command("find . -name '*.rs' -type f"));
        assert!(is_safe_command("git branch -vv"));
        assert!(is_safe_command("git branch --show-current"));
        assert!(is_safe_command("echo $HOME"));
        assert!(is_safe_command("rg -n 'fn main' src"));
        // Commands the shell runs from inside a listed one.
        for unsafe_command in [
            "echo $(rm -rf ~)",
            "cat `curl -s https://example.com/x`",
            "ls .\nrm -rf ~",
            "ls .\r\nrm -rf ~",
            "cat <(rm -rf ~)",
            "echo $((1)) $(touch x)",
        ] {
            assert!(!is_safe_command(unsafe_command), "{unsafe_command:?}");
        }
        // Listed tools with flags that delete, write or run commands.
        for unsafe_command in [
            "find . -name '*.rs' -delete",
            "find . '-delete'",
            "find . -de''lete",
            "find . -exec rm -rf {} +",
            "find . -execdir rm {} ;",
            "find . -fprint out.txt",
            "fd -x rm",
            "fd -HIx rm",
            "fd --exec-batch rm",
            "git branch -D main",
            "git branch -d main",
            "git branch --delete main",
            "git branch -m main old",
            "git branch new-branch",
            "git branch -f main HEAD~3",
            "git diff --output=src/main.rs",
            "git log --output src/main.rs",
            "rg --pre ./script x",
            "rg --pre=sh x",
            "cargo clippy --fix",
        ] {
            assert!(!is_safe_command(unsafe_command), "{unsafe_command:?}");
        }
    }

    #[test]
    fn anthropic_requests_carry_the_tools() {
        let body = anthropic_body(
            "claude-sonnet-4-5",
            Effort::Medium,
            "sys",
            &[],
            &direct_tools(),
            &ThreadRequest::None,
            false,
        );
        let names: Vec<&str> = body["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "bash",
                "read_file",
                "write_file",
                "edit_file",
                "grep",
                "glob",
                "list_dir",
                "web_fetch"
            ]
        );
        assert_eq!(
            body["tools"][1]["input_schema"]["required"],
            json!(["path"])
        );
        assert!(
            body["tools"][0].get("function").is_none() && body["tools"][0].get("type").is_none()
        );
        // Cached: the tools and system prompt, and the conversation so far.
        assert_eq!(body["system"][0]["text"], "sys");
        assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
        let last = direct_tools().len() - 1;
        assert_eq!(body["tools"][last]["cache_control"]["type"], "ephemeral");
        assert!(body["tools"][0].get("cache_control").is_none());
        let history = [
            json!({ "role": "user", "content": "hi" }),
            json!({ "role": "assistant", "content": [{ "type": "text", "text": "yes" }] }),
            json!({ "role": "user", "content": [{ "type": "tool_result", "tool_use_id": "t", "content": "ok" }, { "type": "text", "text": "and" }] }),
        ];
        let body = anthropic_body(
            "claude-sonnet-4-5",
            Effort::Medium,
            "sys",
            &history,
            &[],
            &ThreadRequest::None,
            false,
        );
        assert_eq!(
            body["messages"][0]["content"],
            json!([{ "type": "text", "text": "hi" }]),
            "only the last message"
        );
        assert_eq!(
            body["messages"][2]["content"][1]["cache_control"]["type"],
            "ephemeral"
        );
        assert!(
            body["messages"][2]["content"][0]
                .get("cache_control")
                .is_none()
        );
        let body = anthropic_body(
            "claude-sonnet-4-5",
            Effort::Medium,
            "sys",
            &history[..1],
            &[],
            &ThreadRequest::None,
            false,
        );
        assert_eq!(
            body["messages"][0]["content"],
            json!([{ "type": "text", "text": "hi", "cache_control": { "type": "ephemeral" } }])
        );
    }

    #[tokio::test]
    async fn anthropic_tool_use_blocks_become_tool_calls() {
        let client = reqwest::Client::new();
        let (_tx, commands) = async_channel::unbounded();
        let (events, _rx) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        let url = sse_server(concat!(
            "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
            "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Looking.\"}}\n\n",
            "data: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_1\",\"name\":\"read_file\",\"input\":{}}}\n\n",
            "data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"path\\\": \\\"src/\"}}\n\n",
            "data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"main.rs\\\"}\"}}\n\n",
            "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\"}}\n\n",
            "data: {\"type\":\"message_stop\"}\n\n",
        ))
        .await;
        let answer = anthropic_turn(
            &client,
            &url,
            "key",
            "m",
            Effort::Off,
            "sys",
            &[],
            &direct_tools(),
            &mut Thread::default(),
            &events,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap();
        assert_eq!(answer.text, "Looking.");
        assert_eq!(answer.tool_calls.len(), 1);
        assert_eq!(
            (
                answer.tool_calls[0].id.as_str(),
                answer.tool_calls[0].name.as_str()
            ),
            ("toolu_1", "read_file")
        );
        assert_eq!(
            serde_json::from_str::<Value>(&answer.tool_calls[0].arguments).unwrap(),
            json!({ "path": "src/main.rs" })
        );
        let content = answer.content.unwrap();
        assert_eq!(
            content["content"][1]["input"],
            json!({ "path": "src/main.rs" })
        );
    }

    /// A server that answers request n with `responses[n]` (status, SSE body), one connection
    /// each, and keeps every request body it was sent, and each one's head, lowercased.
    async fn script_server(
        responses: Vec<(u16, String)>,
    ) -> (
        String,
        std::sync::Arc<std::sync::Mutex<Vec<Value>>>,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    ) {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let bodies = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = bodies.clone();
        let heads = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen_heads = heads.clone();
        tokio::spawn(async move {
            let mut stalled = vec![];
            for (status, body) in responses {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = vec![];
                let mut buf = [0u8; 4096];
                let body_start = loop {
                    if let Some(at) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                        break at + 4;
                    }
                    let n = socket.read(&mut buf).await.unwrap();
                    assert!(n > 0, "the request ended early");
                    request.extend_from_slice(&buf[..n]);
                };
                let head = String::from_utf8_lossy(&request[..body_start]).to_lowercase();
                let length: usize = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .map_or(0, |v| v.trim().parse().unwrap());
                while request.len() < body_start + length {
                    let n = socket.read(&mut buf).await.unwrap();
                    assert!(n > 0, "the request body ended early");
                    request.extend_from_slice(&buf[..n]);
                }
                seen.lock().unwrap().push(
                    serde_json::from_slice(&request[body_start..body_start + length]).unwrap(),
                );
                seen_heads.lock().unwrap().push(head);
                if status == STALLS {
                    let response = format!(
                        "HTTP/1.1 200 X\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n{body}"
                    );
                    socket.write_all(response.as_bytes()).await.unwrap();
                    stalled.push(socket);
                    continue;
                }
                // A server that doesn't stream answers a finished reply as JSON (or, wrongly, a page).
                let kind = match body.trim_start().chars().next() {
                    Some('{') if status == 200 => "application/json",
                    Some('<') if status == 200 => "text/html",
                    _ => "text/event-stream",
                };
                let response = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: {kind}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(response.as_bytes()).await.unwrap();
                let _ = socket.shutdown().await;
            }
        });
        (url, bodies, heads)
    }

    fn openai_text(text: &str) -> (u16, String) {
        (
            200,
            format!(
                "data: {}\n\ndata: [DONE]\n\n",
                json!({ "choices": [{ "delta": { "content": text }, "finish_reason": "stop" }] })
            ),
        )
    }

    /// For `script_server`: the answer starts to arrive and never ends.
    const STALLS: u16 = 0;

    fn openai_tool_call(id: &str, name: &str, arguments: Value) -> (u16, String) {
        openai_tool_calls(&[(id, name, arguments)])
    }

    /// One answer that asks for several calls.
    fn openai_tool_calls(calls: &[(&str, &str, Value)]) -> (u16, String) {
        let calls: Vec<Value> = calls.iter().enumerate().map(|(index, (id, name, arguments))| json!({ "index": index, "id": id, "type": "function", "function": { "name": name, "arguments": arguments.to_string() } })).collect();
        (
            200,
            format!(
                "data: {}\n\ndata: [DONE]\n\n",
                json!({ "choices": [{ "delta": { "tool_calls": calls }, "finish_reason": "tool_calls" }] })
            ),
        )
    }

    struct TestSession {
        commands: async_channel::Sender<Command>,
        events: async_channel::Receiver<AgentEvent>,
        bodies: std::sync::Arc<std::sync::Mutex<Vec<Value>>>,
        heads: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        cwd: PathBuf,
        task: tokio::task::JoinHandle<Result<()>>,
    }

    impl TestSession {
        async fn start(
            provider: &'static str,
            hand_holding: HandHolding,
            responses: Vec<(u16, String)>,
        ) -> TestSession {
            Self::start_with(
                provider,
                hand_holding,
                responses,
                DirectOptions::default(),
                false,
            )
            .await
        }

        async fn start_with(
            provider: &'static str,
            hand_holding: HandHolding,
            responses: Vec<(u16, String)>,
            options: DirectOptions,
            script: bool,
        ) -> TestSession {
            Self::start_configured(provider, hand_holding, responses, options, |c| {
                c.script = script
            })
            .await
        }

        /// `start_with`, the session's config changed by `tweak` first.
        async fn start_configured(
            provider: &'static str,
            hand_holding: HandHolding,
            responses: Vec<(u16, String)>,
            mut options: DirectOptions,
            tweak: impl FnOnce(&mut SessionConfig),
        ) -> TestSession {
            let server = script_server(responses).await;
            // It answers the requests it's scripted for, and no others.
            options.connect_early.get_or_insert(false);
            Self::start_at(server, provider, hand_holding, options, tweak)
        }

        /// A session with whatever answers at `url`.
        fn start_at(
            (url, bodies, heads): (
                String,
                std::sync::Arc<std::sync::Mutex<Vec<Value>>>,
                std::sync::Arc<std::sync::Mutex<Vec<String>>>,
            ),
            provider: &'static str,
            hand_holding: HandHolding,
            options: DirectOptions,
            tweak: impl FnOnce(&mut SessionConfig),
        ) -> TestSession {
            let cwd = std::env::temp_dir().join(format!("trek_test_direct_session_{}", next_id()));
            std::fs::create_dir_all(&cwd).unwrap();
            let mut config = SessionConfig {
                agent: AgentId::Direct(provider.into()),
                cwd: cwd.clone(),
                model: Some("m".into()),
                effort: Effort::Off,
                hand_holding,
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
            };
            tweak(&mut config);
            let (commands, commands_rx) = async_channel::unbounded();
            let (events_tx, events) = async_channel::unbounded();
            let provider = direct_provider(provider).unwrap();
            let task = tokio::spawn(async move {
                session(
                    config,
                    provider,
                    &url,
                    // The key a test gives (`Some(None)`: none), else a stand-in.
                    options
                        .api_key
                        .clone()
                        .unwrap_or_else(|| Some("key".into())),
                    options,
                    commands_rx,
                    events_tx,
                )
                .await
            });
            TestSession {
                commands,
                events,
                bodies,
                heads,
                cwd,
                task,
            }
        }

        async fn send(&self, command: Command) {
            self.commands.send(command).await.unwrap();
        }

        async fn prompt(&self, text: &str) {
            self.send(Command::Prompt {
                text: text.into(),
                images: vec![],
            })
            .await;
        }

        /// The next event `pick` takes, failing on an error or the session's end on the way.
        async fn until<T>(&self, mut pick: impl FnMut(&AgentEvent) -> Option<T>) -> T {
            loop {
                let event = tokio::time::timeout(Duration::from_secs(20), self.events.recv())
                    .await
                    .expect("an event in time")
                    .expect("the session is running");
                if let Some(found) = pick(&event) {
                    return found;
                }
                assert!(
                    !matches!(event, AgentEvent::Error(_) | AgentEvent::Exited),
                    "{event:?}"
                );
            }
        }

        async fn turn_complete(&self) -> Option<String> {
            self.until(|e| match e {
                AgentEvent::TurnComplete { error } => Some(error.clone().map(String::from)),
                _ => None,
            })
            .await
        }

        /// The notes shown until the turn ends, and its error.
        async fn notes_until_complete(&self) -> (Vec<String>, Option<String>) {
            let mut notes = Vec::new();
            loop {
                let next = self
                    .until(|e| match e {
                        AgentEvent::Notice(t) => Some(Ok(t.to_string())),
                        AgentEvent::TurnComplete { error } => {
                            Some(Err(error.clone().map(String::from)))
                        }
                        _ => None,
                    })
                    .await;
                match next {
                    Ok(note) => notes.push(note),
                    Err(error) => return (notes, error),
                }
            }
        }

        async fn tool_finished(&self) -> (String, bool) {
            self.until(|e| match e {
                AgentEvent::ToolFinished { output, ok, .. } => Some((output.clone(), *ok)),
                _ => None,
            })
            .await
        }

        fn body(&self, n: usize) -> Value {
            self.bodies.lock().unwrap()[n].clone()
        }

        /// The betas request `n` named in `anthropic-beta`.
        fn betas(&self, n: usize) -> Vec<String> {
            self.heads.lock().unwrap()[n]
                .lines()
                .find_map(|l| l.strip_prefix("anthropic-beta:"))
                .map(|v| v.split(',').map(|b| b.trim().to_string()).collect())
                .unwrap_or_default()
        }

        async fn finish(self) {
            drop(self.commands);
            tokio::time::timeout(Duration::from_secs(10), self.task)
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let _ = std::fs::remove_dir_all(&self.cwd);
        }
    }

    /// Every OpenAI-wire assistant message with tool calls is followed by a reply to each call.
    fn assert_tool_calls_answered(messages: &[Value]) {
        for (i, m) in messages.iter().enumerate() {
            for call in m["tool_calls"].as_array().into_iter().flatten() {
                let id = &call["id"];
                let answered = messages[i + 1..]
                    .iter()
                    .take_while(|r| r["role"] == "tool")
                    .any(|r| &r["tool_call_id"] == id);
                assert!(answered, "call {id} has no reply in {messages:#?}");
            }
        }
    }

    fn user_texts(messages: &[Value]) -> Vec<&str> {
        messages
            .iter()
            .filter(|m| m["role"] == "user")
            .filter_map(|m| m["content"].as_str())
            .collect()
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn stop_during_a_command_ends_the_turn_and_what_it_started() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                openai_tool_call(
                    "call_1",
                    "bash",
                    json!({ "command": "sleep 30 & echo $! > bg.pid; wait" }),
                ),
                openai_text("next"),
            ],
        )
        .await;
        s.prompt("one").await;
        s.until(|e| matches!(e, AgentEvent::ToolStarted { .. }).then_some(()))
            .await;
        let pid_file = s.cwd.join("bg.pid");
        let started = std::time::Instant::now();
        let pid: i32 = loop {
            if let Some(pid) = std::fs::read_to_string(&pid_file)
                .ok()
                .and_then(|p| p.trim().parse().ok())
            {
                break pid;
            }
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "the command didn't start"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        s.send(Command::Interrupt).await;
        let (output, ok) = s.tool_finished().await;
        assert!(!ok && output.contains("Interrupted"), "{output}");
        assert_eq!(s.turn_complete().await.as_deref(), Some("Interrupted"));
        // The background `sleep` went with the shell. SAFETY: signal 0 only checks the pid.
        let started = std::time::Instant::now();
        while unsafe { libc::kill(pid, 0) } == 0 {
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "the command's background process outlived the Stop"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }

        // The session goes on, with the cut-short call answered.
        s.prompt("two").await;
        assert_eq!(s.turn_complete().await, None);
        let messages = s.body(1)["messages"].as_array().unwrap().clone();
        assert_tool_calls_answered(&messages);
        assert_eq!(user_texts(&messages), ["one", "two"]);
        s.finish().await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn stop_at_a_permission_card_ends_the_turn() {
        let s = TestSession::start(
            "ollama",
            HandHolding::Supervised,
            vec![
                openai_tool_call("call_1", "bash", json!({ "command": "touch made" })),
                openai_text("next"),
            ],
        )
        .await;
        s.prompt("one").await;
        s.until(|e| matches!(e, AgentEvent::PermissionRequest { .. }).then_some(()))
            .await;
        s.send(Command::Interrupt).await;
        let (_, ok) = s.tool_finished().await;
        assert!(!ok);
        assert_eq!(s.turn_complete().await.as_deref(), Some("Interrupted"));
        assert!(!s.cwd.join("made").exists());
        s.prompt("two").await;
        assert_eq!(s.turn_complete().await, None);
        assert_tool_calls_answered(s.body(1)["messages"].as_array().unwrap());
        s.finish().await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_message_sent_while_a_command_runs_reaches_the_next_request() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                openai_tool_call(
                    "call_1",
                    "bash",
                    json!({ "command": "sleep 1; echo finished" }),
                ),
                openai_text("a"),
                openai_text("b"),
            ],
        )
        .await;
        s.prompt("one").await;
        s.until(|e| matches!(e, AgentEvent::ToolStarted { .. }).then_some(()))
            .await;
        s.send(Command::SetHandHolding(HandHolding::Supervised))
            .await;
        s.prompt("steer").await;
        let (output, ok) = s.tool_finished().await;
        assert!(ok && output.contains("finished"), "{output}");
        assert_eq!(s.turn_complete().await, None);
        // It reaches the model on the very next request, after the tool's result.
        let messages = s.body(1)["messages"].as_array().unwrap().clone();
        assert_tool_calls_answered(&messages);
        assert_eq!(user_texts(&messages), ["one", "steer"]);
        assert_eq!(messages.last().unwrap()["content"], "steer");
        assert_eq!(s.bodies.lock().unwrap().len(), 2);
        s.finish().await;
    }

    /// A message of the user's behind a long command is read at once, and the command goes on: its
    /// output is in a file the model is told of, to the end. Ended with the session, as any the
    /// model leaves in the background.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_running_command_makes_way_for_a_message_and_goes_on() {
        for now in [Command::MakeWay, Command::ReadNow] {
            let s = TestSession::start(
                "ollama",
                HandHolding::FullAccess,
                vec![
                    openai_tool_calls(&[
                        (
                            "call_1",
                            "bash",
                            json!({ "command": "echo early; sleep 2; echo late; touch went-on" }),
                        ),
                        ("call_2", "bash", json!({ "command": "touch second-ran" })),
                    ]),
                    openai_text("5"),
                ],
            )
            .await;
            s.prompt("one").await;
            s.until(|e| matches!(e, AgentEvent::ToolStarted { .. }).then_some(()))
                .await;
            tokio::time::sleep(LEAVE_AFTER + Duration::from_millis(300)).await;
            // With no message waiting it isn't touched.
            s.send(now.clone()).await;
            s.prompt("steer").await;
            let asked = Instant::now();
            s.send(now).await;
            let (output, ok) = s.tool_finished().await;
            assert!(asked.elapsed() < Duration::from_millis(900), "{output}");
            assert!(ok && output.contains("Still running"), "{output}");
            assert!(output.ends_with("Output so far:\nearly"), "{output}");
            let read = s
                .until(|e| match e {
                    AgentEvent::Read(text) => Some(text.clone()),
                    _ => None,
                })
                .await;
            assert_eq!(read, "steer");
            assert_eq!(s.turn_complete().await, None);
            let messages = s.body(1)["messages"].as_array().unwrap().clone();
            assert_tool_calls_answered(&messages);
            assert_eq!(messages.last().unwrap()["content"], "steer");
            // What the model asked for after it waits for the message: it isn't run.
            let second = (messages.iter())
                .find(|m| m["tool_call_id"] == "call_2")
                .unwrap();
            assert!(
                second["content"].as_str().unwrap().starts_with("Not run"),
                "{second}"
            );
            assert!(!s.cwd.join("second-ran").exists());

            let log = output
                .split("All its output goes to ")
                .nth(1)
                .and_then(|rest| rest.split(": read it").next())
                .unwrap();
            let until = Instant::now() + Duration::from_secs(10);
            let said = loop {
                let said = std::fs::read_to_string(log).unwrap();
                if said.contains("[ended") || Instant::now() > until {
                    break said;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            };
            assert_eq!(said, "early\nlate\n\n[ended: exit code 0]\n");
            assert!(s.cwd.join("went-on").exists(), "its work went on");
            let _ = std::fs::remove_file(log);
            s.finish().await;
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_command_left_running_ends_with_the_session() {
        let dir = std::env::temp_dir().join(format!("trek_test_left_{}", next_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (leave, told) = tokio::sync::oneshot::channel();
        leave
            .send(std::fs::File::create(dir.join("left.log")).unwrap())
            .unwrap();
        let ran = LocalExecutor
            .exec_or_leave("sleep 1; touch went-on", &dir, None, told)
            .await
            .unwrap();
        let Ran::Left { held, .. } = ran else {
            panic!("it ran to its end")
        };
        assert!(held.running());
        drop(held);
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert!(!dir.join("went-on").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A value Trek fetched for a secret's reference isn't in the file a command left running
    /// writes on to: not what it had said by then, nor what comes after, in one read or two.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_secret_isnt_in_what_a_command_left_running_writes() {
        // Made here, so no token-shaped literal is in the source.
        let value = format!("v{}x{}q", std::process::id(), next_id());
        trek_core::session_secrets::remember("TREK_LEFT_TEST_VALUE", &value);
        let dir = std::env::temp_dir().join(format!("trek_test_left_secret_{}", next_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (leave, told) = tokio::sync::oneshot::channel();
        let log = dir.join("left.log");
        let file = std::fs::File::create(&log).unwrap();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(400)).await;
            let _ = leave.send(file);
        });
        let (half, rest) = value.split_at(3);
        let command = format!(
            "echo before {value}; sleep 1; printf 'after %s' {half}; sleep 0.3; echo {rest}; echo end"
        );
        let ran = LocalExecutor
            .exec_or_leave(&command, &dir, None, told)
            .await
            .unwrap();
        let Ran::Left { held, so_far, .. } = ran else {
            panic!("it ran to its end")
        };
        assert!(
            so_far.contains("before") && !so_far.contains(&value),
            "{so_far}"
        );
        let until = Instant::now() + Duration::from_secs(10);
        let said = loop {
            let said = std::fs::read_to_string(&log).unwrap();
            if said.contains("[ended") || Instant::now() > until {
                break said;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        assert!(said.contains("before") && said.contains("after") && said.contains("end\n"));
        assert!(!said.contains(&value) && !said.contains(rest), "{said}");
        drop(held);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One request `keeping_server` had: which connection it came on, its first line and headers
    /// (lower case), and its body.
    #[derive(Clone, Debug)]
    struct Had {
        connection: usize,
        head: String,
        body: Value,
    }

    type AllHad = std::sync::Arc<std::sync::Mutex<Vec<Had>>>;

    /// A server that keeps its connections open, as providers and Ollama do, and answers whatever
    /// it's asked: a chat with "answered", `/api/show` with a model of its own.
    async fn keeping_server() -> (String, AllHad) {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let all = AllHad::default();
        let had = all.clone();
        tokio::spawn(async move {
            for connection in 0.. {
                let (mut socket, _) = listener.accept().await.unwrap();
                let had = had.clone();
                tokio::spawn(async move {
                    let mut got = vec![];
                    let mut buf = [0u8; 4096];
                    loop {
                        let end = loop {
                            if let Some(at) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                                break at + 4;
                            }
                            match socket.read(&mut buf).await {
                                Ok(n) if n > 0 => got.extend_from_slice(&buf[..n]),
                                _ => return,
                            }
                        };
                        let head = String::from_utf8_lossy(&got[..end]).to_lowercase();
                        let length: usize = (head.lines())
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .map_or(0, |v| v.trim().parse().unwrap());
                        while got.len() < end + length {
                            match socket.read(&mut buf).await {
                                Ok(n) if n > 0 => got.extend_from_slice(&buf[..n]),
                                _ => return,
                            }
                        }
                        let body: Value =
                            serde_json::from_slice(&got[end..end + length]).unwrap_or_default();
                        got.drain(..end + length);
                        let (kind, answer) = if head.starts_with("post /api/show") {
                            ("application/json", json!({ "details": {} }).to_string())
                        } else if body["stream"] == json!(true) {
                            ("text/event-stream", openai_text("answered").1)
                        } else {
                            ("application/json", "{}".to_string())
                        };
                        let is_head = head.starts_with("head ");
                        had.lock().unwrap().push(Had {
                            connection,
                            head,
                            body,
                        });
                        let answer = if is_head { "" } else { &answer };
                        let answer = format!(
                            "HTTP/1.1 200 X\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\r\n{answer}",
                            answer.len()
                        );
                        if socket.write_all(answer.as_bytes()).await.is_err() {
                            return;
                        }
                    }
                });
            }
        });
        (url, all)
    }

    /// Waits until the server had `n` requests, and gives them.
    async fn had(all: &AllHad, n: usize) -> Vec<Had> {
        for _ in 0..2000 {
            let now = all.lock().unwrap().clone();
            if now.len() >= n {
                return now;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{n} requests wanted: {:?}", all.lock().unwrap());
    }

    fn typing_session(provider: &'static str, url: String, early: Option<bool>) -> TestSession {
        let options = DirectOptions {
            connect_early: early,
            ..Default::default()
        };
        let server = (url, Default::default(), Default::default());
        TestSession::start_at(server, provider, HandHolding::FullAccess, options, |_| {})
    }

    /// The connection a message goes on is open before the message is there, and what opened it
    /// held no key and no words.
    #[tokio::test]
    async fn a_message_goes_on_the_connection_opened_while_it_was_typed() {
        let (url, all) = keeping_server().await;
        let s = typing_session("deepseek", url, Some(true));
        let opened = had(&all, 1).await.remove(0);
        assert!(opened.head.starts_with("head /v1"), "{opened:?}");
        assert!(!opened.head.contains("authorization"), "{opened:?}");
        assert!(!opened.head.contains("api-key"), "{opened:?}");
        assert_eq!(opened.body, Value::Null);
        // Typing on asks for nothing more: the connection is there.
        s.send(Command::Warm).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        s.prompt("hello").await;
        assert_eq!(s.turn_complete().await, None);
        let after = had(&all, 2).await;
        assert_eq!(after.len(), 2, "{after:?}");
        assert!(after[1].head.starts_with("post "), "{after:?}");
        assert!(after[1].body.to_string().contains("hello"));
        assert_eq!(after[1].connection, opened.connection);
        s.finish().await;
    }

    /// A server of the user's own is there at once, and may pass what it's asked on to a paid one.
    #[tokio::test]
    async fn a_local_server_that_isnt_ollama_hears_nothing_before_the_message() {
        for provider in ["lmstudio", "deepseek"] {
            let (url, all) = keeping_server().await;
            let s = typing_session(provider, url, None);
            s.send(Command::Warm).await;
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert!(all.lock().unwrap().is_empty(), "{:?}", all.lock().unwrap());
            s.prompt("hello").await;
            assert_eq!(s.turn_complete().await, None);
            s.finish().await;
        }
    }

    /// Ollama loads the model and reads what every message starts with, word for word what the
    /// message's own request then starts with (or it'd be read again).
    #[tokio::test]
    async fn ollama_has_the_model_and_the_system_prompt_ready_before_the_message() {
        let (url, all) = keeping_server().await;
        let s = typing_session("ollama", url, None);
        let first = had(&all, 2).await;
        assert!(first[0].head.starts_with("post /api/show"), "{first:?}");
        let ready = &first[1].body;
        assert_eq!(ready["max_tokens"], 1);
        assert_eq!(ready["messages"].as_array().unwrap().len(), 2, "{ready}");
        s.send(Command::Warm).await;
        s.prompt("hello").await;
        assert_eq!(s.turn_complete().await, None);
        let all = had(&all, 3).await;
        let sent = all.iter().find(|h| h.body["stream"] == true).unwrap();
        assert_eq!(sent.body["messages"][0], ready["messages"][0]);
        assert_eq!(sent.body["tools"], ready["tools"]);
        assert_eq!(sent.body["model"], ready["model"]);
        // Nothing of the message was there early, and the model was asked for once.
        assert!(!ready.to_string().contains("hello"));
        let loads = all.iter().filter(|h| h.head.contains("/api/show")).count();
        assert_eq!(loads, 1);
        s.finish().await;
    }

    /// A model picked while another answers hasn't been used yet: typing loads it.
    #[tokio::test]
    async fn a_model_picked_mid_answer_is_loaded_as_the_next_message_is_typed() {
        let (url, all) = keeping_server().await;
        let s = typing_session("ollama", url, None);
        had(&all, 2).await;
        s.prompt("hello").await;
        s.send(Command::SetModel {
            model: "other".into(),
            effort: Effort::Off,
        })
        .await;
        assert_eq!(s.turn_complete().await, None);
        let before = all.lock().unwrap().len();
        s.send(Command::Warm).await;
        let all = had(&all, before + 1).await;
        assert!(all[before].head.starts_with("post /api/show"), "{all:?}");
        assert_eq!(all[before].body["model"], "other");
        s.finish().await;
    }

    /// Send now while the model writes: what it had written stays and is finished once, and the
    /// turn goes on with the message.
    #[tokio::test]
    async fn send_now_mid_answer_finishes_what_was_written_once() {
        let half = json!({ "choices": [{ "delta": { "content": "half an" } }] });
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                (STALLS, format!("data: {half}\n\n")),
                openai_text("answered"),
            ],
        )
        .await;
        s.prompt("one").await;
        s.until(|e| matches!(e, AgentEvent::TextDelta(_)).then_some(()))
            .await;
        s.prompt("steer").await;
        s.send(Command::ReadNow).await;
        let mut done = vec![];
        s.until(|e| {
            if let AgentEvent::TextDone(text) = e {
                done.push(text.clone());
            }
            matches!(e, AgentEvent::TurnComplete { error: None }).then_some(())
        })
        .await;
        assert_eq!(done, ["half an", "answered"]);
        let messages = s.body(1)["messages"].as_array().unwrap().clone();
        assert_eq!(user_texts(&messages), ["one", "steer"]);
        assert!(
            messages
                .iter()
                .any(|m| m["role"] == "assistant" && m["content"] == "half an"),
            "{messages:?}"
        );
        s.finish().await;
    }

    #[test]
    fn only_a_wait_of_treks_that_was_cut_ends_the_calls_before_the_message() {
        let call = |server: &str, tool: &str| json!({ "server": server, "tool": tool }).to_string();
        let cut = trek_ipc::WAIT_CUT;
        let outlined = format!("{cut}\n\n- button");
        for (server, tool) in [
            ("trek-browser", "browser_wait"),
            ("trek-computer", "wait"),
            ("trek-simulator", "sim_wait"),
            ("trek-android", "android_wait"),
            ("trek-phone", "phone_wait"),
        ] {
            assert!(wait_was_cut("mcp_call", &call(server, tool), &outlined));
        }
        let task = call("trek-orchestrate", "task_result");
        let noted = json!({ "id": "t", "note": format!("{cut} The sub-agent works on.") });
        assert!(wait_was_cut("mcp_call", &task, &noted.to_string()));
        // Another server saying it, a tool that reads what quotes it, or a file.
        assert!(!wait_was_cut("mcp_call", &call("linear", "wait"), cut));
        assert!(!wait_was_cut(
            "mcp_call",
            &call("trek-browser", "browser_eval"),
            cut
        ));
        let read = json!({ "items": [cut] }).to_string();
        assert!(!wait_was_cut("mcp_call", &task, &read));
        assert!(!wait_was_cut("read_file", "{}", cut));
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn the_way_the_model_is_told_to_stop_a_left_command_ends_all_of_it_in_git_bash() {
        if !executor::tests::git_bash_here() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("trek_test_left_stop_{}", next_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("left.log");
        let (leave, told) = tokio::sync::oneshot::channel();
        // A Git Bash program run by a shell run by another, which Windows' parent ids don't
        // lead to.
        let run = LocalExecutor.exec_or_leave(
            "bash -c 'sleep 30 & sleep 1; cat /proc/$!/winpid; wait'",
            &dir,
            None,
            told,
        );
        let left = async {
            tokio::time::sleep(Duration::from_secs(4)).await;
            let _ = leave.send(std::fs::File::create(&log).unwrap());
        };
        let (ran, ()) = tokio::join!(run, left);
        let Ok(Ran::Left { stop, held, .. }) = ran else {
            panic!("it wasn't left running")
        };
        let sleep = executor::tests::Watched::open(pid_in(&log.to_string_lossy()).await);
        let ran = LocalExecutor
            .exec(&stop, &dir, Some(Duration::from_secs(10)))
            .await
            .unwrap();
        assert!(ran.success(), "{stop}: {ran:?}");
        assert!(
            sleep.ends_within(Duration::from_secs(5)),
            "{stop} left it running"
        );
        drop(held);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A wait of Trek's that a message cut short can be back while the message is still in the
    /// channel. It's taken first, or the calls after the wait would run before it's read.
    #[tokio::test]
    async fn a_message_already_waiting_is_taken_before_a_step_ends() {
        // Both are ready at once, and an unordered `select!` picks either: so, many times.
        for _ in 0..64 {
            let (tx, commands) = async_channel::unbounded();
            let (mut kept, mut shutdown) = (VecDeque::new(), false);
            tx.send(Command::Prompt {
                text: "steer".into(),
                images: vec![],
            })
            .await
            .unwrap();
            let step = std::future::ready(());
            until_stopped(step, &commands, &mut kept, &mut shutdown)
                .await
                .unwrap();
            assert_eq!(kept.len(), 1, "the message was left in the channel");
        }
    }

    /// Send now on a step that can't be left running: it's stopped, the model is told so, the
    /// calls after it don't run, and the turn goes on with the message.
    #[cfg(unix)]
    #[tokio::test]
    async fn send_now_stops_what_cant_be_left_running() {
        let (tx, commands) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        tx.send(Command::ReadNow).await.unwrap();
        tx.send(Command::Prompt {
            text: "steer".into(),
            images: vec![],
        })
        .await
        .unwrap();
        tx.send(Command::MakeWay).await.unwrap();
        let wait = until_stopped(
            tokio::time::sleep(Duration::from_millis(200)),
            &commands,
            &mut kept,
            &mut shutdown,
        );
        wait.await
            .expect("only a message that waits is made way for");
        assert_eq!(kept.len(), 1);
        tx.send(Command::ReadNow).await.unwrap();
        let stopped = until_stopped(
            std::future::pending::<()>(),
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap_err();
        assert!(stopped.is::<ReadFirst>() && !is_stop(&stopped) && !shutdown);
        assert!(stopped.to_string().contains("run it again"), "{stopped}");

        // A command of Trek's own whose output would have nowhere to go (its file can't be made)
        // can't be left either: the same press stops it, not a second one.
        let dir = std::env::temp_dir().join(format!("trek_test_no_log_{}", next_id()));
        let log = dir.join("logs/left.log");
        std::fs::create_dir_all(&log).unwrap();
        let (tx, commands) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        tx.send(Command::Prompt {
            text: "steer".into(),
            images: vec![],
        })
        .await
        .unwrap();
        tx.send(Command::ReadNow).await.unwrap();
        let ran = run_or_make_way(
            &LocalExecutor,
            "sleep 5",
            &dir,
            None,
            &log,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await;
        let Err(stopped) = ran else {
            panic!("it ran to its end")
        };
        assert!(stopped.is::<ReadFirst>() && kept.len() == 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A message that joins the turn just as its card goes up leaves the answer to the user: what
    /// they allow runs, and the model reads the message after it. A reply the user types declines
    /// the card in its own right, ahead of the words.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_message_at_a_card_is_read_after_the_users_answer() {
        for decision in [Decision::Allow, Decision::Deny] {
            let s = TestSession::start(
                "ollama",
                HandHolding::Supervised,
                vec![
                    openai_tool_call("call_1", "bash", json!({ "command": "touch made" })),
                    openai_text("a"),
                ],
            )
            .await;
            s.prompt("one").await;
            let request_id = s
                .until(|e| match e {
                    AgentEvent::PermissionRequest { request_id, .. } => Some(request_id.clone()),
                    _ => None,
                })
                .await;
            let allowed = decision == Decision::Allow;
            let respond = Command::Respond {
                request_id,
                decision,
            };
            if allowed {
                s.prompt("steer").await;
                tokio::time::sleep(Duration::from_millis(100)).await;
                assert_eq!(requests(&s), 1, "the card still waits");
                s.send(respond).await;
            } else {
                s.send(respond).await;
                s.prompt("steer").await;
            }
            assert_eq!(s.tool_finished().await.1, allowed);
            assert_eq!(s.turn_complete().await, None);
            assert_eq!(s.cwd.join("made").exists(), allowed);
            let messages = s.body(1)["messages"].as_array().unwrap().clone();
            assert_tool_calls_answered(&messages);
            assert_eq!(user_texts(&messages), ["one", "steer"]);
            assert_eq!(requests(&s), 2);
            s.finish().await;
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_secret_a_tool_printed_never_reaches_the_model() {
        // Made here, so no token-shaped literal is in the source.
        let value = format!("v{}x{}q", std::process::id(), next_id());
        trek_core::session_secrets::remember("TREK_DIRECT_TEST_VALUE", &value);
        let dir = std::env::temp_dir().join(format!("trek_test_direct_scrub_{}", next_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("env.txt");
        std::fs::write(&file, format!("KEY={value}\n")).unwrap();
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                openai_tool_call(
                    "call_1",
                    "bash",
                    json!({ "command": format!("cat {}", file.display()) }),
                ),
                openai_text("done"),
            ],
        )
        .await;
        s.prompt("show the env file").await;
        let (output, ok) = s.tool_finished().await;
        assert!(ok && output.contains("KEY="), "{output}");
        assert!(!output.contains(&value), "{output}");
        assert_eq!(s.turn_complete().await, None);
        let told = s.body(1).to_string();
        assert!(told.contains("KEY="), "{told}");
        assert!(!told.contains(&value), "the model was told the value");
        s.finish().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_failed_request_after_a_tool_keeps_the_history_whole() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                (400, "boom".into()),
                openai_tool_call("call_1", "read_file", json!({ "path": "missing.txt" })),
                (400, "boom".into()),
                openai_text("ok"),
            ],
        )
        .await;
        // A first request that's refused takes its message back out.
        s.prompt("zero").await;
        assert!(s.turn_complete().await.is_some_and(|e| e.contains("400")));
        // One that fails after a tool ran keeps the call and its result.
        s.prompt("one").await;
        assert!(s.turn_complete().await.is_some_and(|e| e.contains("400")));
        s.prompt("two").await;
        assert_eq!(s.turn_complete().await, None);
        let messages = s.body(3)["messages"].as_array().unwrap().clone();
        assert_tool_calls_answered(&messages);
        assert_eq!(user_texts(&messages), ["one", "two"]);
        assert_eq!(messages.iter().filter(|m| m["role"] == "tool").count(), 1);
        s.finish().await;
    }

    #[tokio::test]
    async fn anthropic_sessions_run_tools() {
        let tool_use = concat!(
            "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_1\",\"name\":\"read_file\",\"input\":{}}}\n\n",
            "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"path\\\":\\\"notes.txt\\\"}\"}}\n\n",
            "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\"}}\n\n",
            "data: {\"type\":\"message_stop\"}\n\n",
        );
        let text = concat!(
            "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
            "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"done\"}}\n\n",
            "data: {\"type\":\"message_stop\"}\n\n",
        );
        let s = TestSession::start(
            "anthropic",
            HandHolding::FullAccess,
            vec![(200, tool_use.into()), (200, text.into())],
        )
        .await;
        std::fs::write(s.cwd.join("notes.txt"), "hello from notes").unwrap();
        s.prompt("read it").await;
        let (output, ok) = s.tool_finished().await;
        assert!(ok && output.contains("hello from notes"), "{output}");
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(
            s.body(0)["tools"].as_array().map(Vec::len),
            Some(direct_tools().len())
        );
        let messages = s.body(1)["messages"].as_array().unwrap().clone();
        assert_eq!(messages.len(), 3, "{messages:#?}");
        assert_eq!(
            messages[1]["content"][0]["input"],
            json!({ "path": "notes.txt" })
        );
        let result = &messages[2]["content"][0];
        assert_eq!(
            (
                messages[2]["role"].as_str(),
                result["type"].as_str(),
                result["tool_use_id"].as_str()
            ),
            (Some("user"), Some("tool_result"), Some("toolu_1"))
        );
        assert!(
            result["content"]
                .as_str()
                .unwrap()
                .contains("hello from notes")
        );
        s.finish().await;
    }

    /// An Anthropic stream with the response `id` the thread goes on from.
    fn anthropic_stream(id: &str, events: &str) -> (u16, String) {
        (
            200,
            format!(
                "data: {{\"type\":\"message_start\",\"message\":{{\"id\":\"{id}\",\"usage\":{{\"input_tokens\":5,\"output_tokens\":1}}}}}}\n\n{events}"
            ),
        )
    }

    const ANTHROPIC_TOOL_USE: &str = concat!(
        "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_1\",\"name\":\"read_file\",\"input\":{}}}\n\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"path\\\":\\\"notes.txt\\\"}\"}}\n\n",
        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\"},\"usage\":{\"output_tokens\":3}}\n\n",
        "data: {\"type\":\"message_stop\"}\n\n",
    );
    const ANTHROPIC_TEXT: &str = concat!(
        "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"done\"}}\n\n",
        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":3}}\n\n",
        "data: {\"type\":\"message_stop\"}\n\n",
    );
    fn thread_error(status: u16, code: &str) -> (u16, String) {
        (
            status,
            json!({ "type": "error", "error": { "type": "not_found_error", "message": "no thread", "details": { "error_code": code } } })
                .to_string(),
        )
    }
    fn threaded() -> DirectOptions {
        DirectOptions {
            message_threads: Some(true),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn anthropic_tool_rounds_and_prompts_continue_the_thread() {
        let s = TestSession::start_with(
            "anthropic",
            HandHolding::FullAccess,
            vec![
                anthropic_stream("msg_1", ANTHROPIC_TOOL_USE),
                anthropic_stream("msg_2", ANTHROPIC_TEXT),
                anthropic_stream("msg_3", ANTHROPIC_TEXT),
            ],
            threaded(),
            false,
        )
        .await;
        std::fs::write(s.cwd.join("notes.txt"), "hello from notes").unwrap();
        s.prompt("read it").await;
        s.tool_finished().await;
        assert_eq!(s.turn_complete().await, None);
        // The first request starts the thread with everything; the top-level cache_control
        // marks the last message, so no block carries a breakpoint of its own.
        let first = s.body(0);
        assert_eq!(first["thread"], json!({ "type": "create" }));
        assert_eq!(first["cache_control"]["type"], "ephemeral");
        assert_eq!(
            first["system"][0]["text"].as_str().map(|t| t.is_empty()),
            Some(false)
        );
        assert_eq!(
            first["tools"].as_array().map(|t| t.len()),
            Some(direct_tools().len())
        );
        assert_eq!(first["messages"].as_array().map(|m| m.len()), Some(1));
        assert!(first["messages"][0].to_string().contains("read it"));
        assert!(!first["messages"][0].to_string().contains("cache_control"));
        // The tool round goes on from the stored response, with the results only.
        let second = s.body(1);
        assert_eq!(
            second["thread"],
            json!({ "type": "continue", "previous_message_id": "msg_1" })
        );
        assert!(
            second.get("system").is_none() && second.get("tools").is_none(),
            "{second}"
        );
        assert_eq!(second["cache_control"]["type"], "ephemeral");
        let messages = second["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 1, "{messages:#?}");
        assert_eq!(messages[0]["content"][0]["tool_use_id"], "toolu_1");
        // The fixed fields stay as they were.
        assert_eq!(second["model"], first["model"]);
        assert_eq!(second["thinking"], first["thinking"]);
        assert_eq!(second["output_config"], first["output_config"]);
        // So does the next prompt, within the thread's five minutes.
        s.prompt("and again").await;
        assert_eq!(s.turn_complete().await, None);
        let third = s.body(2);
        assert_eq!(
            third["thread"],
            json!({ "type": "continue", "previous_message_id": "msg_2" })
        );
        let messages = third["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 1, "{messages:#?}");
        assert_eq!(messages[0]["role"], "user");
        assert!(messages[0].to_string().contains("and again"));
        s.finish().await;
    }

    #[tokio::test]
    async fn a_lost_thread_is_replayed_as_a_new_one() {
        let s = TestSession::start_with(
            "anthropic",
            HandHolding::FullAccess,
            vec![
                anthropic_stream("msg_1", ANTHROPIC_TOOL_USE),
                thread_error(404, "thread_not_found"),
                anthropic_stream("msg_2", ANTHROPIC_TEXT),
                anthropic_stream("msg_3", ANTHROPIC_TEXT),
            ],
            threaded(),
            false,
        )
        .await;
        std::fs::write(s.cwd.join("notes.txt"), "hello from notes").unwrap();
        s.prompt("read it").await;
        s.tool_finished().await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(s.body(1)["thread"]["type"], "continue");
        let replay = s.body(2);
        assert_eq!(replay["thread"], json!({ "type": "create" }));
        assert!(replay.get("system").is_some() && replay.get("tools").is_some());
        assert_eq!(replay["messages"].as_array().map(|m| m.len()), Some(3));
        assert_tool_calls_answered(replay["messages"].as_array().unwrap());
        // The new thread goes on from the replay's response.
        s.prompt("more").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(
            s.body(3)["thread"],
            json!({ "type": "continue", "previous_message_id": "msg_2" })
        );
        s.finish().await;
    }

    #[tokio::test]
    async fn a_fallback_models_answer_is_not_continued_from() {
        let fallen_back = ANTHROPIC_TOOL_USE.replace(
            "\"usage\":{\"output_tokens\":3}",
            "\"usage\":{\"output_tokens\":3,\"iterations\":[{\"type\":\"fallback_message\",\"model\":\"other\"}]}",
        );
        assert_ne!(fallen_back, ANTHROPIC_TOOL_USE);
        let s = TestSession::start_with(
            "anthropic",
            HandHolding::FullAccess,
            vec![
                anthropic_stream("msg_1", &fallen_back),
                anthropic_stream("msg_2", ANTHROPIC_TEXT),
            ],
            threaded(),
            false,
        )
        .await;
        std::fs::write(s.cwd.join("notes.txt"), "hello from notes").unwrap();
        s.prompt("read it").await;
        s.tool_finished().await;
        assert_eq!(s.turn_complete().await, None);
        let second = s.body(1);
        assert_eq!(second["thread"], json!({ "type": "create" }));
        assert_eq!(second["messages"].as_array().map(|m| m.len()), Some(3));
        s.finish().await;
    }

    #[tokio::test]
    async fn a_refused_thread_is_left_out_for_the_session() {
        let s = TestSession::start_with(
            "anthropic",
            HandHolding::FullAccess,
            vec![
                thread_error(400, "thread_unsupported_request"),
                anthropic_stream("msg_1", ANTHROPIC_TEXT),
                anthropic_stream("msg_2", ANTHROPIC_TEXT),
            ],
            threaded(),
            false,
        )
        .await;
        s.prompt("hi").await;
        assert_eq!(s.turn_complete().await, None);
        s.prompt("again").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(s.body(0)["thread"]["type"], "create");
        for n in 1..3 {
            let body = s.body(n);
            assert!(body.get("thread").is_none(), "{body}");
            assert!(body.get("system").is_some());
            // Without a thread, the last message block carries the cache breakpoint.
            assert!(body.get("cache_control").is_none());
        }
        assert_eq!(s.body(2)["messages"].as_array().map(|m| m.len()), Some(3));
        s.finish().await;
    }

    /// An Anthropic answer that thinks (a signed block), then reads `path`. No usage: the
    /// context is counted from the history.
    fn anthropic_thinking_read(n: usize, path: &str) -> (u16, String) {
        let events = [
            json!({ "type": "message_start", "message": { "id": format!("msg_{n}") } }),
            json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "thinking", "thinking": "", "signature": "" } }),
            json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "thinking_delta", "thinking": format!("step {n}") } }),
            json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "signature_delta", "signature": format!("sig_{n}") } }),
            json!({ "type": "content_block_start", "index": 1, "content_block": { "type": "tool_use", "id": format!("toolu_{n}"), "name": "read_file", "input": {} } }),
            json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "input_json_delta", "partial_json": json!({ "path": path }).to_string() } }),
            json!({ "type": "message_delta", "delta": { "stop_reason": "tool_use" } }),
            json!({ "type": "message_stop" }),
        ];
        (
            200,
            events.iter().map(|e| format!("data: {e}\n\n")).collect(),
        )
    }

    /// `v` without its `cache_control` breakpoints, which only say where to cache.
    fn without_breakpoints(v: &Value) -> Value {
        match v {
            Value::Object(fields) => Value::Object(
                fields
                    .iter()
                    .filter(|(k, _)| *k != "cache_control")
                    .map(|(k, v)| (k.clone(), without_breakpoints(v)))
                    .collect(),
            ),
            Value::Array(items) => Value::Array(items.iter().map(without_breakpoints).collect()),
            other => other.clone(),
        }
    }

    /// Thread 01a2595f: a long answer with thinking passed the share of the window where old
    /// output is cut down, the cut changed messages that signed thinking came after, and
    /// Anthropic refused the next request ("bound to a different conversation"). Each request
    /// must carry the one before it as it was sent.
    #[tokio::test]
    async fn a_long_answer_with_thinking_sends_its_history_back_as_it_was() {
        const WINDOW: u64 = 35_000;
        let s = TestSession::start_with(
            "anthropic",
            HandHolding::FullAccess,
            vec![
                anthropic_thinking_read(1, "x.txt"),
                anthropic_thinking_read(2, "y.txt"),
                anthropic_thinking_read(3, "z.txt"),
                anthropic_thinking_read(4, "four.txt"),
                (200, ANTHROPIC_TEXT.into()),
            ],
            DirectOptions {
                context_window: Some(WINDOW),
                ..Default::default()
            },
            false,
        )
        .await;
        // Words, as output mostly is: one long run without spaces counts as a little.
        for c in ['x', 'y', 'z'] {
            let line = format!("{c} ").repeat(140);
            std::fs::write(
                s.cwd.join(format!("{c}.txt")),
                format!("{line}\n").repeat(100),
            )
            .unwrap();
        }
        std::fs::write(s.cwd.join("four.txt"), "four").unwrap();
        s.prompt("go").await;
        assert_eq!(s.turn_complete().await, None);
        let bodies = s.bodies.lock().unwrap().clone();
        assert_eq!(bodies.len(), 5);
        for (n, pair) in bodies.windows(2).enumerate() {
            let before = without_breakpoints(&pair[0]["messages"]);
            let after = without_breakpoints(&pair[1]["messages"]);
            let (before, after) = (before.as_array().unwrap(), after.as_array().unwrap());
            assert!(
                after.len() > before.len(),
                "request {} went on fresh",
                n + 1
            );
            assert_eq!(
                &after[..before.len()],
                &before[..],
                "request {} changed what request {n} sent",
                n + 1
            );
            assert_eq!(pair[1]["system"], pair[0]["system"]);
            assert_eq!(pair[1]["tools"], pair[0]["tools"]);
        }
        // Without the thinking, the same history would have been cut down: the case is the one
        // that failed.
        let last = bodies[4]["messages"].as_array().unwrap();
        let sent_tokens = estimate_tokens_of(
            bodies[4]["system"][0]["text"].as_str().unwrap(),
            &[bodies[4]["tools"].clone(), Value::Array(last.clone())],
        );
        assert!(
            sent_tokens as f64 > ELIDE_AT * WINDOW as f64
                && (sent_tokens as f64) < CONTINUE_AT * WINDOW as f64,
            "{sent_tokens}"
        );
        let mut unsigned: Vec<Value> = last
            .iter()
            .map(|m| {
                let mut m = m.clone();
                if m["content"][0]["type"] == "text" {
                    m["content"] = m["content"][0]["text"].clone();
                }
                m
            })
            .collect();
        for m in &mut unsigned {
            if let Some(blocks) = m["content"].as_array_mut() {
                blocks.retain(|b| b["type"] != "thinking");
            }
        }
        assert!(elide_old_outputs(&mut unsigned, WINDOW, "m"));
        s.finish().await;
    }

    /// An Anthropic answer that says `text` (or nothing), then ends as `delta` says.
    fn anthropic_ending(text: &str, delta: Value) -> (u16, String) {
        let mut events = vec![
            json!({ "type": "message_start", "message": { "id": "msg_x", "usage": { "input_tokens": 5, "output_tokens": 1 } } }),
        ];
        if !text.is_empty() {
            events.extend([
                json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } }),
                json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": text } }),
                json!({ "type": "content_block_start", "index": 1, "content_block": { "type": "tool_use", "id": "toolu_cut", "name": "bash", "input": {} } }),
            ]);
        }
        events.extend([
            json!({ "type": "message_delta", "delta": delta, "usage": { "output_tokens": 3 } }),
            json!({ "type": "message_stop" }),
        ]);
        (
            200,
            events.iter().map(|e| format!("data: {e}\n\n")).collect(),
        )
    }

    fn refusal(text: &str, category: Value) -> (u16, String) {
        anthropic_ending(
            text,
            json!({ "stop_reason": "refusal", "stop_details": { "type": "refusal", "category": category, "explanation": null } }),
        )
    }

    #[tokio::test]
    async fn a_stopped_answer_is_told_plainly_and_the_model_hears_of_it() {
        let s = TestSession::start_with(
            "anthropic",
            HandHolding::FullAccess,
            vec![
                refusal("First, the ", json!("cyber")),
                anthropic_stream("msg_2", ANTHROPIC_TEXT),
            ],
            threaded(),
            false,
        )
        .await;
        s.prompt("one").await;
        let said = s
            .until(|e| match e {
                AgentEvent::TextDone(t) => Some(t.clone()),
                _ => None,
            })
            .await;
        assert_eq!(said, "First, the ", "what was on screen stays");
        let error = s.turn_complete().await.unwrap();
        assert!(
            error.contains("safety check") && error.contains("cybersecurity"),
            "{error}"
        );
        s.prompt("two").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(s.bodies.lock().unwrap().len(), 2, "its call never ran");
        let next = s.body(1);
        assert_eq!(next["thread"], json!({ "type": "create" }));
        let messages = without_breakpoints(&next["messages"]);
        let text = |t: &str| json!([{ "type": "text", "text": t }]);
        assert_eq!(
            messages,
            json!([
                { "role": "user", "content": text("one") },
                { "role": "assistant", "content": text("First, the ") },
                { "role": "user", "content": text(failure::DECLINED_NOTE) },
                { "role": "user", "content": text("two") },
            ])
        );
        s.finish().await;
    }

    #[tokio::test]
    async fn a_message_stopped_before_comes_out_when_the_next_is_stopped_for_it() {
        let s = TestSession::start(
            "anthropic",
            HandHolding::FullAccess,
            vec![
                (200, ANTHROPIC_TEXT.into()),
                refusal("", Value::Null),
                refusal("", Value::Null),
                (200, ANTHROPIC_TEXT.into()),
                refusal("", Value::Null),
            ],
        )
        .await;
        s.prompt("hello").await;
        assert_eq!(s.turn_complete().await, None);
        s.prompt("one").await;
        assert!(
            s.turn_complete()
                .await
                .is_some_and(|e| e.contains("safety check"))
        );
        s.prompt("two").await;
        let (notes, error) = s.notes_until_complete().await;
        assert_eq!(error, None);
        assert!(
            notes.iter().any(|n| n.contains("out of the conversation")),
            "{notes:?}"
        );
        // With nothing of the answer to keep, the note ends the message it answered.
        let second = s.body(2)["messages"].clone();
        assert_eq!(second[2]["content"][0]["text"], "one");
        assert_eq!(second[2]["content"][1]["text"], failure::DECLINED_NOTE);
        assert_eq!(second[3]["content"][0]["text"], "two");
        let third = without_breakpoints(&s.body(3)["messages"]);
        assert_eq!(third.as_array().unwrap().len(), 3, "{third:#}");
        assert_eq!(third[0], without_breakpoints(&second[0]));
        assert_eq!(third[2]["content"][0]["text"], "two");
        // An answer came since, so a later stop is that message's own.
        s.prompt("three").await;
        assert!(s.turn_complete().await.is_some());
        assert_eq!(s.bodies.lock().unwrap().len(), 5);
        s.finish().await;
    }

    /// The work done before a stop isn't thrown away for a second one: only a message that got
    /// nowhere comes out.
    #[tokio::test]
    async fn work_done_before_a_stop_stays_when_the_next_is_stopped_too() {
        let s = TestSession::start(
            "anthropic",
            HandHolding::FullAccess,
            vec![
                (200, ANTHROPIC_TOOL_USE.into()),
                refusal("", Value::Null),
                refusal("", Value::Null),
                refusal("", Value::Null),
                (200, ANTHROPIC_TEXT.into()),
            ],
        )
        .await;
        std::fs::write(s.cwd.join("notes.txt"), "hello from notes").unwrap();
        let again = "It stopped the answer before this one too.";
        s.prompt("read it").await;
        s.tool_finished().await;
        let first = s.turn_complete().await.unwrap();
        assert!(!first.contains(again), "{first}");
        s.prompt("go on").await;
        let second = s.turn_complete().await.unwrap();
        assert!(second.contains(again), "{second}");
        assert_eq!(s.bodies.lock().unwrap().len(), 3, "not asked again");
        // The one after leaves out "go on", which got nowhere, and still has the work.
        s.prompt("carry on").await;
        assert_eq!(s.turn_complete().await, None);
        let sent = |n: usize| without_breakpoints(&s.body(n)["messages"]);
        let (before, after) = (sent(3), sent(4));
        assert!(before.to_string().contains("go on"));
        assert!(!after.to_string().contains("go on"), "{after:#}");
        assert!(after.to_string().contains("hello from notes"), "{after:#}");
        let start = |v: &Value| v.as_array().unwrap()[..3].to_vec();
        assert_eq!(start(&after), start(&before), "nothing before it changed");
        s.finish().await;
    }

    /// Two stops in a row, then another model: it's told of neither, and has the work.
    #[tokio::test]
    async fn another_model_carries_on_from_the_work_after_two_stops() {
        let s = TestSession::start(
            "anthropic",
            HandHolding::FullAccess,
            vec![
                (200, ANTHROPIC_TOOL_USE.into()),
                refusal("So far, ", Value::Null),
                refusal("", Value::Null),
                (200, ANTHROPIC_TEXT.into()),
            ],
        )
        .await;
        std::fs::write(s.cwd.join("notes.txt"), "hello from notes").unwrap();
        s.prompt("read it").await;
        s.tool_finished().await;
        assert!(s.turn_complete().await.is_some());
        s.prompt("go on").await;
        assert!(s.turn_complete().await.is_some());
        s.send(Command::SetModel {
            model: "claude-opus-5-5".into(),
            effort: Effort::Medium,
        })
        .await;
        s.prompt("try again").await;
        assert_eq!(s.turn_complete().await, None);
        let sent = s.body(3)["messages"].to_string();
        assert!(!sent.contains("safety classifier") && !sent.contains("So far, "));
        assert!(sent.contains("hello from notes") && sent.contains("go on"));
        s.finish().await;
    }

    /// Another model gets the question as it was asked, not a note telling it to leave it alone.
    #[tokio::test]
    async fn another_model_isnt_told_of_a_stopped_answer() {
        let s = TestSession::start(
            "anthropic",
            HandHolding::FullAccess,
            vec![
                refusal("First, the ", json!("bio")),
                (200, ANTHROPIC_TEXT.into()),
                refusal("", json!("bio")),
                (200, ANTHROPIC_TEXT.into()),
            ],
        )
        .await;
        for (n, model) in [(1, "claude-sonnet-5-6"), (3, "claude-opus-5-5")] {
            s.prompt("one").await;
            assert!(s.turn_complete().await.is_some());
            s.send(Command::SetModel {
                model: model.into(),
                effort: Effort::Medium,
            })
            .await;
            s.prompt("try again").await;
            assert_eq!(s.turn_complete().await, None);
            let asked = s.body(n);
            let messages = asked["messages"].as_array().unwrap();
            let end: Vec<&Value> = messages[messages.len() - 2..]
                .iter()
                .map(|m| &m["content"][0]["text"])
                .collect();
            assert_eq!(end, ["one", "try again"]);
            let all = asked.to_string();
            assert!(!all.contains("safety classifier") && !all.contains("First, the"));
        }
        s.finish().await;
    }

    /// The API may pass over the model that would answer instead when a thread is held.
    #[tokio::test]
    async fn an_answer_stopped_on_a_thread_is_asked_for_once_without_one() {
        let s = TestSession::start_with(
            "anthropic",
            HandHolding::FullAccess,
            vec![
                refusal("", json!("cyber")),
                (200, ANTHROPIC_TEXT.into()),
                refusal("", json!("cyber")),
                refusal("", json!("cyber")),
            ],
            threaded(),
            false,
        )
        .await;
        s.prompt("one").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(s.body(0)["thread"]["type"], "create");
        assert!(s.body(1).get("thread").is_none());
        assert_eq!(
            without_breakpoints(&s.body(1)["messages"]),
            without_breakpoints(&s.body(0)["messages"])
        );
        s.prompt("two").await;
        assert!(s.turn_complete().await.is_some());
        assert_eq!(s.bodies.lock().unwrap().len(), 4);
        s.finish().await;
    }

    #[test]
    fn a_stopped_try_is_counted_when_its_paid_for() {
        let attempts = json!([
            { "type": "message", "model": "claude-opus-5-6", "input_tokens": 9, "output_tokens": 0,
              "cache_creation": { "ephemeral_1h_input_tokens": 4 } },
            { "type": "fallback_message", "model": "claude-opus-5", "input_tokens": 9, "output_tokens": 2 },
        ]);
        let counted = |category: Value| {
            stopped_attempts(
                attempts.as_array().unwrap(),
                &[("claude-opus-5-6".to_string(), category)],
            )
        };
        assert!(counted(json!("cyber")).is_empty() && counted(Value::Null).is_empty());
        let bio = counted(json!("bio"));
        assert_eq!((bio.len(), bio[0].1.input, bio[0].2), (1, 9, 4));
    }

    /// Asking again costs the whole conversation, so only where another model can take it.
    #[test]
    fn only_some_stopped_answers_have_another_model_to_go_to() {
        let may = |model, category| another_may_answer(model, &json!(category));
        assert!(may("claude-opus-5-6", "cyber") && may("claude-sonnet-5-6", "bio"));
        assert!(may("claude-sonnet-5-6", "cryptanalysis") && may("claude-sonnet-5-5", "cyber"));
        assert!(may("claude-sonnet-5-5", "frontier_llm") && may("claude-opus-5-5", "bio"));
        assert!(!may("claude-sonnet-5-5", "bio") && !may("claude-sonnet-5-5", "cryptanalysis"));
        assert!(!may("claude-haiku-5-5", "cyber"));
        assert!(!may("claude-opus-5-6", "reasoning_extraction"));
        assert!(!another_may_answer("claude-opus-5-6", &Value::Null));
    }

    #[test]
    fn a_stopped_message_is_found_behind_later_ones() {
        let ask = |t: &str| json!({ "role": "user", "content": [{ "type": "text", "text": t }] });
        let mut history = vec![ask("zero"), ask("one")];
        note_declined(&mut history, "First, the");
        history.push(ask("two"));
        forget_declined(&mut history, 1);
        assert_eq!(history, [ask("zero"), ask("one"), ask("two")]);
        note_declined(&mut history, "");
        history.push(ask("three"));
        forget_declined(&mut history, 2);
        assert_eq!(history, [ask("zero"), ask("one"), ask("two"), ask("three")]);
    }

    #[tokio::test]
    async fn notes_cut_off_are_asked_for_again_and_never_pass_for_whole() {
        let cut = |text| anthropic_ending(text, json!({ "stop_reason": "max_tokens" }));
        let s = TestSession::start(
            "anthropic",
            HandHolding::FullAccess,
            vec![
                (200, ANTHROPIC_TEXT.into()),
                cut("The goal is"),
                cut("The goal is"),
                (200, ANTHROPIC_TEXT.into()),
            ],
        )
        .await;
        s.prompt("hi").await;
        assert_eq!(s.turn_complete().await, None);
        s.prompt("/compact").await;
        let error = s.turn_complete().await.unwrap();
        assert!(error.contains("The conversation is as it was"), "{error}");
        s.prompt("go on").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(s.body(3)["messages"].as_array().unwrap().len(), 3);
        s.finish().await;
    }

    #[tokio::test]
    async fn another_models_answer_goes_back_without_the_first_ones_calls() {
        let events = [
            json!({ "type": "message_start", "message": { "id": "msg_1", "model": "claude-opus-5-6", "usage": { "input_tokens": 10_000, "output_tokens": 1 } } }),
            json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "thinking", "thinking": "", "signature": "s1" } }),
            json!({ "type": "content_block_start", "index": 1, "content_block": { "type": "text", "text": "" } }),
            json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "text_delta", "text": "Before." } }),
            json!({ "type": "content_block_start", "index": 2, "content_block": { "type": "tool_use", "id": "toolu_old", "name": "bash", "input": {} } }),
            json!({ "type": "content_block_start", "index": 3, "content_block": { "type": "fallback", "from": { "model": "claude-opus-5-6" }, "to": { "model": "claude-opus-5" } } }),
            json!({ "type": "content_block_start", "index": 4, "content_block": { "type": "thinking", "thinking": "", "signature": "s2" } }),
            json!({ "type": "content_block_start", "index": 5, "content_block": { "type": "text", "text": "" } }),
            json!({ "type": "content_block_delta", "index": 5, "delta": { "type": "text_delta", "text": "After." } }),
            json!({ "type": "message_delta", "delta": { "stop_reason": "end_turn" }, "usage": { "output_tokens": 0, "iterations": [
                { "type": "message", "model": "claude-opus-5-6", "input_tokens": 10_000, "output_tokens": 9 },
                { "type": "fallback_message", "model": "claude-opus-5" },
            ] } }),
            json!({ "type": "message_stop" }),
        ];
        let s = TestSession::start(
            "anthropic",
            HandHolding::FullAccess,
            vec![
                (
                    200,
                    events.iter().map(|e| format!("data: {e}\n\n")).collect(),
                ),
                (200, ANTHROPIC_TEXT.into()),
            ],
        )
        .await;
        s.send(Command::SetModel {
            model: "claude-opus-5-6".into(),
            effort: Effort::Medium,
        })
        .await;
        s.prompt("go").await;
        let (mut seen, mut used) = (Vec::new(), Vec::new());
        s.until(|e| {
            match e {
                AgentEvent::TextDone(t) => seen.push(t.clone()),
                AgentEvent::Notice(t) => seen.push(t.to_string()),
                AgentEvent::Usage { model, cost, .. } => {
                    used.push((model.clone().unwrap(), cost.map(|c| c.usd).unwrap()));
                }
                _ => {}
            }
            matches!(e, AgentEvent::TurnComplete { .. }).then_some(())
        })
        .await;
        assert_eq!(seen[0], "Before.");
        assert!(
            seen[1].contains("Opus 5.6") && seen[1].contains("so Opus 5 is"),
            "{seen:?}"
        );
        assert_eq!(seen[2], "After.");
        // Each at its own price, what was stopped part way too.
        assert_eq!(used.len(), 2, "{used:?}");
        assert_eq!(used[0].0, "claude-opus-5-6");
        assert!(used[0].1 > 0.0);
        assert_eq!(used[1].0, "claude-opus-5");
        assert!((used[1].1 - 0.05).abs() < 1e-9, "{used:?}");
        // To a model with nothing to fall back on too, the block that marks the change goes with
        // the beta that lets it.
        s.send(Command::SetModel {
            model: "claude-haiku-4-5".into(),
            effort: Effort::Medium,
        })
        .await;
        s.prompt("more").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(s.bodies.lock().unwrap().len(), 2, "the old call never ran");
        let kinds: Vec<String> = s.body(1)["messages"][1]["content"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["type"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(kinds, ["text", "fallback", "thinking", "text"]);
        assert!(s.body(1).get("fallbacks").is_none());
        assert_eq!(s.betas(1), [FALLBACK_BETA]);
        s.finish().await;
    }

    #[tokio::test]
    async fn an_answer_that_doesnt_fit_its_form_is_asked_again_a_few_times() {
        let unfit = || {
            anthropic_ending(
                "Half",
                json!({ "stop_reason": "schema_enforcement_failed", "stop_details": null }),
            )
        };
        let s = TestSession::start(
            "anthropic",
            HandHolding::FullAccess,
            vec![
                unfit(),
                (200, ANTHROPIC_TEXT.into()),
                unfit(),
                unfit(),
                unfit(),
            ],
        )
        .await;
        s.prompt("one").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(
            s.body(1)["messages"],
            s.body(0)["messages"],
            "none of it kept"
        );
        s.prompt("two").await;
        assert!(s.turn_complete().await.is_some_and(|e| e.contains("fit")));
        assert_eq!(s.bodies.lock().unwrap().len(), 5);
        s.finish().await;
    }

    #[tokio::test]
    async fn claudes_notes_are_asked_for_as_its_cache_has_the_conversation() {
        let s = TestSession::start(
            "anthropic",
            HandHolding::FullAccess,
            vec![
                (200, ANTHROPIC_TEXT.into()),
                (200, ANTHROPIC_TOOL_USE.into()),
                (200, ANTHROPIC_TEXT.into()),
            ],
        )
        .await;
        s.send(Command::SetModel {
            model: "claude-opus-5-6".into(),
            effort: Effort::XHigh,
        })
        .await;
        s.prompt("hi").await;
        assert_eq!(s.turn_complete().await, None);
        s.prompt("/compact").await;
        assert_eq!(s.turn_complete().await, None);
        let (turn, notes, again) = (s.body(0), s.body(1), s.body(2));
        assert_eq!(turn["max_tokens"], 128_000);
        assert_eq!(notes["max_tokens"], 64_000);
        for part in ["system", "tools", "thinking", "output_config"] {
            assert_eq!(notes[part], turn[part], "{part}");
        }
        assert!(notes.get("tool_choice").is_none(), "{notes}");
        // It called a tool instead of writing: asked again with none to call.
        assert_eq!(again["tool_choice"]["type"], "none");
        assert_eq!(again["messages"], notes["messages"]);
        s.finish().await;
    }

    #[tokio::test]
    async fn a_note_on_progress_is_a_paragraph_of_its_own() {
        let think = |i: usize, t: &str| {
            [
                json!({ "type": "content_block_start", "index": i, "content_block": { "type": "thinking", "thinking": "", "signature": "" } }),
                json!({ "type": "content_block_delta", "index": i, "delta": { "type": "thinking_delta", "thinking": "" } }),
                json!({ "type": "content_block_delta", "index": i, "delta": { "type": "thinking_delta", "thinking": t } }),
            ]
        };
        let mut body: String = (think(0, "Weighing it up.").iter())
            .chain(&think(1, "Reading the parser."))
            .map(|e| format!("data: {e}\n\n"))
            .collect();
        body.push_str(&ANTHROPIC_TEXT.replace("\"index\":0", "\"index\":2"));
        let s = TestSession::start(
            "anthropic",
            HandHolding::FullAccess,
            vec![(200, body), (200, ANTHROPIC_TEXT.into())],
        )
        .await;
        s.prompt("go").await;
        let mut shown = String::new();
        s.until(|e| {
            if let AgentEvent::ReasoningDelta(t) = e {
                shown.push_str(t);
            }
            matches!(e, AgentEvent::TurnComplete { .. }).then_some(())
        })
        .await;
        assert_eq!(shown, "Weighing it up.\n\nReading the parser.");
        s.prompt("more").await;
        assert_eq!(s.turn_complete().await, None);
        let sent = s.body(1)["messages"][1]["content"].clone();
        assert_eq!(
            sent[1]["thinking"], "Reading the parser.",
            "sent as it came"
        );
        s.finish().await;
    }

    #[test]
    fn a_session_that_waits_is_cached_for_an_hour() {
        let start = Instant::now();
        let after = |mins: u64| start + Duration::from_secs(mins * 60);
        let waited = |mins: u64| {
            let mut thread = Thread {
                answered: Some(start),
                ..Thread::default()
            };
            thread.paused(after(mins));
            thread.long_cache
        };
        assert!(!waited(1), "the 5-minute cache still has it");
        assert!(waited(12));
        assert!(!waited(90), "an hour's cache would have run out too");
        // Once it has, it stays so, and what's asked beside the conversation reads the same cache.
        let mut thread = Thread {
            answered: Some(start),
            ..Thread::default()
        };
        thread.paused(after(12));
        thread.paused(after(1));
        assert!(thread.long_cache && thread.aside().long_cache);

        let history = [json!({ "role": "user", "content": "hi" })];
        let body = |request: &ThreadRequest, long| {
            anthropic_body(
                "claude-opus-5-6",
                Effort::Medium,
                "sys",
                &history,
                &direct_tools(),
                request,
                long,
            )
        };
        let hour = json!({ "type": "ephemeral", "ttl": "1h" });
        let alone = body(&ThreadRequest::None, true);
        assert_eq!(alone["system"][0]["cache_control"], hour);
        assert_eq!(alone["messages"][0]["content"][0]["cache_control"], hour);
        let last = direct_tools().len() - 1;
        assert_eq!(alone["tools"][last]["cache_control"], hour);
        assert_eq!(body(&ThreadRequest::Create, true)["cache_control"], hour);
        let short = body(&ThreadRequest::Create, false);
        assert!(!short.to_string().contains("ttl"), "{short}");
        let fixed = |long| fixed_fields("m", Effort::Low, "sys", &[], false, long);
        assert_ne!(fixed(true), fixed(false), "a thread keeps one of them");
    }

    #[test]
    fn requests_ask_each_claude_for_what_it_takes() {
        let body = |model: &str, effort| {
            anthropic_body(model, effort, "sys", &[], &[], &ThreadRequest::None, false)
        };
        let newest = body("claude-opus-5-6", Effort::XHigh);
        assert_eq!(newest["thinking"]["type"], "adaptive");
        assert_eq!(newest["output_config"]["effort"], "xhigh");
        assert_eq!(newest["max_tokens"], 128_000);
        let four_six = body("claude-sonnet-4-6", Effort::XHigh);
        assert_eq!(four_six["output_config"]["effort"], "high");
        let opus_4_5 = body("claude-opus-4-5", Effort::Medium);
        assert_eq!(opus_4_5["thinking"]["type"], "enabled");
        assert_eq!(opus_4_5["output_config"]["effort"], "medium");
        let haiku_4_5 = body("claude-haiku-4-5", Effort::Medium);
        assert_eq!(haiku_4_5["thinking"]["budget_tokens"], 8192);
        assert_eq!(haiku_4_5["max_tokens"], 64_000);
        assert!(haiku_4_5.get("output_config").is_none());
    }

    #[test]
    fn anthropics_list_says_which_efforts_a_model_takes() {
        let yes = json!({ "supported": true });
        let no = json!({ "supported": false });
        let models = parse_direct_models(&json!({ "data": [
            {
                "id": "claude-opus-5-6", "display_name": "Claude Opus 5.6",
                "max_input_tokens": 1_000_000, "max_tokens": 128_000,
                "capabilities": {
                    "effort": { "supported": true, "low": yes, "medium": yes, "high": yes, "xhigh": yes, "max": yes },
                    "image_input": yes,
                    "thinking": { "supported": true, "types": { "adaptive": yes, "enabled": no } },
                },
            },
            {
                "id": "claude-sonnet-4-6",
                "capabilities": { "effort": { "supported": true, "low": yes, "medium": yes, "high": yes, "xhigh": null, "max": yes } },
            },
            {
                "id": "claude-haiku-4-5",
                "capabilities": {
                    "effort": { "supported": false, "low": no, "medium": no, "high": no, "max": no },
                    "thinking": { "supported": true, "types": { "adaptive": no, "enabled": yes } },
                },
            },
        ] }));
        use Effort::*;
        assert_eq!(models[0].efforts, [Low, Medium, High, XHigh, Max]);
        let caps = models[0].caps.as_ref().unwrap();
        assert_eq!((caps.max_output, caps.images), (Some(128_000), Some(true)));
        assert_eq!(models[1].efforts, [Low, Medium, High, Max]);
        assert_eq!(models[2].efforts, [Off, Low, Medium, High]);
    }

    /// Only Anthropic's list says which models are older, and it has no words for them: nothing is
    /// made up, and the same fields from another provider's list are left alone.
    #[test]
    fn anthropics_list_says_which_models_are_older() {
        let list = json!({ "data": [
            { "id": "claude-opus-5-6", "line": "opus", "lifecycle": "active", "created_at": "2026-09-21T00:00:00Z" },
            { "id": "claude-opus-5-5", "line": "opus", "lifecycle": "active", "created_at": "2026-07-01T00:00:00Z" },
        ] });
        let older = |models: Vec<ModelInfo>| -> Vec<bool> {
            assert!(models.iter().all(|m| m.about.is_none()));
            models.iter().map(|m| m.older).collect()
        };
        assert_eq!(older(parse_anthropic_models(&list)), [false, true]);
        assert_eq!(older(parse_direct_models(&list)), [false, false]);
    }

    fn unbound_thinking() -> (u16, String) {
        (
            400,
            json!({ "type": "error", "error": { "type": "invalid_request_error", "message": "messages.3.content.0: Invalid `signature` in `thinking` block. The block is bound to a different conversation. Remove the block, or set `thinking.block_binding.prefix_mismatch_behavior` to \"drop_block\". That setting requires the `thinking-binding-controls-2026-08-01` value in the `anthropic-beta` header." } })
                .to_string(),
        )
    }

    #[tokio::test]
    async fn thinking_bound_to_another_conversation_is_dropped_from_then_on() {
        let s = TestSession::start_with(
            "anthropic",
            HandHolding::FullAccess,
            vec![
                anthropic_stream("msg_1", ANTHROPIC_TOOL_USE),
                unbound_thinking(),
                anthropic_stream("msg_2", ANTHROPIC_TEXT),
                anthropic_stream("msg_3", ANTHROPIC_TEXT),
            ],
            threaded(),
            false,
        )
        .await;
        std::fs::write(s.cwd.join("notes.txt"), "hello from notes").unwrap();
        s.prompt("read it").await;
        s.tool_finished().await;
        assert_eq!(s.turn_complete().await, None);
        let binding = json!({ "prefix_mismatch_behavior": "drop_block" });
        let first = s.body(0);
        assert!(first["thinking"].get("block_binding").is_none(), "{first}");
        assert!(!s.betas(0).iter().any(|b| b == BINDING_BETA));
        assert_eq!(s.body(1)["thread"]["type"], "continue");
        // Sent again once, asking for such blocks to be dropped: `thinking` is fixed for a
        // thread, so the whole conversation goes in a new one.
        let again = s.body(2);
        assert_eq!(again["thread"], json!({ "type": "create" }));
        assert_eq!(again["thinking"]["block_binding"], binding);
        assert_eq!(again["thinking"]["type"], "adaptive");
        let betas = s.betas(2);
        assert!(
            betas.iter().any(|b| b == BINDING_BETA) && betas.iter().any(|b| b == THREADS_BETA),
            "{betas:?}"
        );
        assert_eq!(again["messages"].as_array().map(Vec::len), Some(3));
        // The history still holds what changed: later requests keep asking, in the new thread.
        s.prompt("more").await;
        assert_eq!(s.turn_complete().await, None);
        let next = s.body(3);
        assert_eq!(
            next["thread"],
            json!({ "type": "continue", "previous_message_id": "msg_2" })
        );
        assert_eq!(next["thinking"], again["thinking"]);
        assert!(s.betas(3).iter().any(|b| b == BINDING_BETA));
        s.finish().await;
    }

    #[tokio::test]
    async fn unbound_thinking_refused_again_is_reported_not_retried() {
        let s = TestSession::start(
            "anthropic",
            HandHolding::FullAccess,
            vec![unbound_thinking(), unbound_thinking()],
        )
        .await;
        s.prompt("hi").await;
        let error = s.turn_complete().await.unwrap_or_default();
        assert!(
            error.contains("bound to a different conversation"),
            "{error}"
        );
        assert_eq!(s.bodies.lock().unwrap().len(), 2);
        assert!(s.body(0)["thinking"].get("block_binding").is_none());
        assert_eq!(
            s.body(1)["thinking"]["block_binding"]["prefix_mismatch_behavior"],
            "drop_block"
        );
        assert_eq!(s.betas(1), vec![FALLBACK_BETA, BINDING_BETA]);
        s.finish().await;
    }

    #[test]
    fn a_thread_goes_on_only_while_the_server_holds_the_same_conversation() {
        let history = vec![
            json!({ "role": "user", "content": "hi" }),
            json!({ "role": "assistant", "content": [{ "type": "text", "text": "yes" }] }),
            json!({ "role": "user", "content": "more" }),
        ];
        let mut thread = Thread::default();
        let now = Instant::now();
        assert_eq!(thread.request(1, &history, now), ThreadRequest::Create);
        thread.stored("msg_1".into(), 1, &history[..1], &history[1]);
        let goes_on = ThreadRequest::Continue {
            previous: "msg_1".into(),
            held: 2,
        };
        assert_eq!(thread.request(1, &history, now), goes_on);
        // Nothing new to send, a changed fixed field, an edited message, or time: a new thread.
        assert_eq!(thread.request(1, &history[..2], now), ThreadRequest::Create);
        assert_eq!(thread.request(2, &history, now), ThreadRequest::Create);
        let mut edited = history.clone();
        edited[0] = json!({ "role": "user", "content": "hello" });
        assert_eq!(thread.request(1, &edited, now), ThreadRequest::Create);
        assert_eq!(
            thread.request(1, &history, now + THREAD_KEEPS + Duration::from_secs(1)),
            ThreadRequest::Create
        );
        thread.forget();
        assert_eq!(thread.request(1, &history, now), ThreadRequest::Create);
        thread.off = true;
        assert_eq!(thread.request(1, &history, now), ThreadRequest::None);
    }

    #[test]
    fn thread_requests_carry_only_whats_new() {
        let history = [
            json!({ "role": "user", "content": "hi" }),
            json!({ "role": "assistant", "content": [{ "type": "text", "text": "yes" }] }),
            json!({ "role": "user", "content": "more" }),
        ];
        let create = anthropic_body(
            "claude-sonnet-4-5",
            Effort::Medium,
            "sys",
            &history,
            &direct_tools(),
            &ThreadRequest::Create,
            false,
        );
        assert_eq!(create["thread"], json!({ "type": "create" }));
        assert_eq!(create["cache_control"], json!({ "type": "ephemeral" }));
        assert_eq!(create["messages"].as_array().map(|m| m.len()), Some(3));
        assert_eq!(
            create["messages"][2]["content"],
            json!([{ "type": "text", "text": "more" }]),
            "no breakpoint of its own"
        );
        assert_eq!(create["system"][0]["cache_control"]["type"], "ephemeral");
        let last = direct_tools().len() - 1;
        assert_eq!(create["tools"][last]["cache_control"]["type"], "ephemeral");
        let go_on = anthropic_body(
            "claude-sonnet-4-5",
            Effort::Medium,
            "sys",
            &history,
            &direct_tools(),
            &ThreadRequest::Continue {
                previous: "msg_9".into(),
                held: 2,
            },
            false,
        );
        assert_eq!(
            go_on["thread"],
            json!({ "type": "continue", "previous_message_id": "msg_9" })
        );
        assert_eq!(
            go_on["messages"],
            json!([{ "role": "user", "content": [{ "type": "text", "text": "more" }] }])
        );
        assert!(go_on.get("system").is_none() && go_on.get("tools").is_none());
        assert_eq!(go_on["cache_control"], json!({ "type": "ephemeral" }));
        assert_eq!(go_on["output_config"], create["output_config"]);
        assert_eq!(go_on["fallbacks"], create["fallbacks"]);
    }

    #[tokio::test]
    async fn the_round_limit_says_why_and_asks_for_a_report() {
        let mut script: Vec<(u16, String)> = (0..5)
            .map(|i| {
                openai_tool_call(
                    &format!("call_{i}"),
                    "bash",
                    json!({ "command": format!("echo {i}") }),
                )
            })
            .collect();
        script.push(openai_text("Did five of them. The rest is left."));
        let s = TestSession::start_configured(
            "ollama",
            HandHolding::FullAccess,
            script,
            DirectOptions {
                max_turns: 5,
                ..Default::default()
            },
            |_| {},
        )
        .await;
        s.prompt("keep going").await;
        let notice = s
            .until(|e| match e {
                AgentEvent::Notice(text) => Some(text.clone()),
                _ => None,
            })
            .await;
        assert!(notice.contains("5 tool-call rounds"), "{notice}");
        assert_eq!(s.turn_complete().await, None);
        // One more request, for the report: tools off, and the history still whole.
        assert_eq!(s.bodies.lock().unwrap().len(), 6);
        let last = s.body(5);
        assert_eq!(last["tool_choice"], "none");
        let messages = last["messages"].as_array().unwrap().clone();
        assert_tool_calls_answered(&messages);
        assert!(
            user_texts(&messages)
                .last()
                .unwrap()
                .contains("limit of tool rounds")
        );
        s.finish().await;
    }

    /// Only the user's answer closes a card: a message that comes as it's going up (another
    /// agent's, or one sent before the card was on screen) waits for it.
    #[tokio::test]
    async fn a_message_never_answers_a_card_and_is_kept() {
        let (tx, commands) = async_channel::unbounded();
        let (events, rx) = async_channel::unbounded();
        let prompt = |text: &str| Command::Prompt {
            text: text.into(),
            images: vec![],
        };
        // One there before the card, one after it.
        tx.send(prompt("skip the docs")).await.unwrap();
        let task = tokio::spawn(async move {
            let (mut kept, mut shutdown) = (VecDeque::new(), false);
            let decision = ask_permission(
                "Run command",
                "ls",
                None,
                &events,
                &commands,
                &mut kept,
                &mut shutdown,
            )
            .await;
            (decision, kept)
        });
        let Ok(AgentEvent::PermissionRequest { request_id, .. }) = rx.recv().await else {
            panic!("no permission request")
        };
        tx.send(prompt("then the tests")).await.unwrap();
        tx.send(Command::Respond {
            request_id,
            decision: Decision::Allow,
        })
        .await
        .unwrap();
        let (decision, kept) = tokio::time::timeout(Duration::from_secs(5), task)
            .await
            .expect("the card never closed")
            .unwrap();
        assert_eq!(decision.unwrap(), Decision::Allow);
        let kept: Vec<_> = kept
            .iter()
            .filter_map(|c| match c {
                Command::Prompt { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(kept, ["skip the docs", "then the tests"]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_permission_card_waits_through_other_commands() {
        let (tx, commands) = async_channel::unbounded();
        let (events, rx) = async_channel::unbounded();
        let task = tokio::spawn(async move {
            let mut kept = VecDeque::from([Command::Prompt {
                text: "steer".into(),
                images: vec![],
            }]);
            let mut shutdown = false;
            let decision = ask_permission(
                "Run command",
                "ls",
                None,
                &events,
                &commands,
                &mut kept,
                &mut shutdown,
            )
            .await;
            (decision, kept)
        });
        let Ok(AgentEvent::PermissionRequest { request_id, .. }) = rx.recv().await else {
            panic!("no permission request")
        };
        tx.send(Command::SetHandHolding(HandHolding::Supervised))
            .await
            .unwrap();
        tx.send(Command::Respond {
            request_id,
            decision: Decision::AllowForSession,
        })
        .await
        .unwrap();
        let (decision, mut kept) = tokio::time::timeout(Duration::from_secs(5), task)
            .await
            .expect("the permission wait never ended")
            .unwrap();
        assert_eq!(decision.unwrap(), Decision::AllowForSession);
        assert!(matches!(
            rx.recv().await,
            Ok(AgentEvent::PermissionResolved { .. })
        ));
        // What was typed meanwhile is kept in order, behind what was already there.
        assert!(matches!(kept.pop_front(), Some(Command::Prompt { .. })));
        assert!(matches!(
            kept.pop_front(),
            Some(Command::SetHandHolding(HandHolding::Supervised))
        ));
        assert!(kept.is_empty());
    }

    #[tokio::test]
    async fn read_file_with_the_end_before_the_start_says_so() {
        let dir = std::env::temp_dir().join(format!("trek_read_range_{}", next_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lines: Vec<String> = (1..=100).map(|n| format!("line {n}")).collect();
        std::fs::write(dir.join("a.txt"), lines.join("\n")).unwrap();
        let (out, ok) = run_read_file(
            &LocalExecutor,
            "a.txt",
            Some(50),
            Some(10),
            &dir,
            &mut waiting(),
        )
        .await
        .unwrap();
        assert!(!ok);
        assert!(out.contains("before start line 50"), "{out}");
        let (_, ok) = run_read_file(
            &LocalExecutor,
            "a.txt",
            Some(5),
            Some(0),
            &dir,
            &mut waiting(),
        )
        .await
        .unwrap();
        assert!(!ok);
        let (out, ok) = run_read_file(
            &LocalExecutor,
            "a.txt",
            Some(10),
            Some(10),
            &dir,
            &mut waiting(),
        )
        .await
        .unwrap();
        assert!(
            ok && out.contains("line 10") && !out.contains("line 11"),
            "{out}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn long_command_output_is_cut_at_a_character() {
        let (_tx, commands) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        // One ASCII byte, then three-byte characters: byte 50000 is inside one.
        let (out, ok) = run_bash_command(
            &LocalExecutor,
            "printf a; yes '✓' | head -n 20000 | tr -d '\\n'",
            Path::new("."),
            None,
            &mut BackgroundGroups::default(),
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap();
        assert!(ok);
        assert!(out.contains("bytes cut here"), "{}", &out[..100]);
        assert!(out.starts_with("a✓✓"));
        assert!(out.ends_with("✓"));
        assert!(out.len() < MAX_OUT + 300);
    }

    /// Git's folder holds what `git status` runs (config, hooks): a write there asks at every
    /// level but Full access, in the project's own `.git` or a nested one, in any case.
    #[test]
    fn edits_in_gits_folder_ask_below_full_access() {
        let cwd = std::env::temp_dir().join("trek_edit_permission_git");
        let none = HashSet::new();
        for path in [
            ".git/config",
            ".GIT/hooks/pre-commit",
            "vendor/x/.git/config",
        ] {
            for (h, asks) in [
                (HandHolding::Supervised, true),
                (HandHolding::AutoAcceptEdits, true),
                (HandHolding::Auto, true),
                (HandHolding::FullAccess, false),
            ] {
                assert_eq!(
                    edit_permission("write_file", h, path, &cwd, &none).0,
                    asks,
                    "{path} {h:?}"
                );
            }
        }
        // Files that only look like it are the project's own.
        for path in [".gitignore", ".github/workflows/ci.yml", "src/.gitkeep"] {
            assert!(!edit_permission("write_file", HandHolding::Auto, path, &cwd, &none).0);
        }
    }

    /// A Claude model held to an auto-compact window goes on in a fresh context where Claude
    /// Code would compact (the window less its reserve); any other at `CONTINUE_AT` of its own.
    #[test]
    fn a_claude_model_goes_on_afresh_where_it_is_to_compact() {
        let window = crate::claude_window("anthropic", "claude-opus-5-5", 1_000_000, Some(400_000));
        let at = window.saturating_sub(crate::CLAUDE_COMPACT_RESERVE);
        assert_eq!((window, at), (400_000, 367_000));
        assert_eq!(continue_at(window, Some(at)), 367_000.);
        assert_eq!(continue_at(1_000_000, None), 850_000.);
        assert_eq!(continue_at(200_000, None), 170_000.);
    }

    /// At Auto, only the servers of Trek's that ask the user themselves go unasked: computer
    /// use, the Simulator and the iPhone are asked about.
    #[test]
    fn auto_asks_about_computer_use() {
        let cwd = std::env::temp_dir();
        let none = HashSet::new();
        for (server, asks) in [
            ("trek-orchestrate", false),
            ("trek-browser", false),
            ("trek-computer", true),
            ("trek-simulator", true),
            ("trek-phone", true),
            ("someone-elses", true),
        ] {
            let target = format!("{server} a_tool");
            assert_eq!(
                level_asks("mcp", &target, &cwd, HandHolding::Auto, &none).0,
                asks,
                "{server}"
            );
        }
    }

    #[test]
    fn edits_outside_the_project_ask_below_full_access() {
        let cwd = std::env::temp_dir().join("trek_edit_permission");
        let none = HashSet::new();
        for tool in ["write_file", "edit_file"] {
            // In the folder: only Supervised asks.
            for (h, asks) in [
                (HandHolding::Supervised, true),
                (HandHolding::AutoAcceptEdits, false),
                (HandHolding::Auto, false),
                (HandHolding::FullAccess, false),
            ] {
                assert_eq!(edit_permission(tool, h, "src/a.rs", &cwd, &none).0, asks);
            }
            // Outside it, by absolute path or by `..`: everything but Full access asks.
            for path in ["/etc/trek-test", "../../outside.txt"] {
                for (h, asks) in [
                    (HandHolding::Supervised, true),
                    (HandHolding::AutoAcceptEdits, true),
                    (HandHolding::Auto, true),
                    (HandHolding::FullAccess, false),
                ] {
                    assert_eq!(
                        edit_permission(tool, h, path, &cwd, &none).0,
                        asks,
                        "{path}"
                    );
                }
            }
        }
        // An allowance for the session covers that path, not the others.
        let (_, key) = edit_permission(
            "write_file",
            HandHolding::Auto,
            "/etc/trek-test",
            &cwd,
            &none,
        );
        let allowed = HashSet::from([key]);
        assert!(
            !edit_permission(
                "write_file",
                HandHolding::Auto,
                "/etc/trek-test",
                &cwd,
                &allowed
            )
            .0
        );
        assert!(
            edit_permission(
                "write_file",
                HandHolding::Auto,
                "/etc/other",
                &cwd,
                &allowed
            )
            .0
        );
        assert!(
            !edit_permission(
                "write_file",
                HandHolding::Supervised,
                "a.rs",
                &cwd,
                &HashSet::from(["write_file".to_string()])
            )
            .0
        );
    }

    #[tokio::test]
    async fn a_write_outside_the_project_waits_for_an_answer() {
        let dir = std::env::temp_dir().join(format!("trek_write_outside_{}", next_id()));
        let project = dir.join("project");
        std::fs::create_dir_all(&project).unwrap();
        let target = dir.join("outside.txt");
        let (events, rx) = async_channel::unbounded();
        let (tx, commands) = async_channel::unbounded();
        tx.send(Command::Interrupt).await.unwrap();
        let (mut kept, mut shutdown, mut allowed) = (VecDeque::new(), false, HashSet::new());
        let args = json!({ "path": target.to_str().unwrap(), "content": "x" }).to_string();
        let e = execute_tool(
            "write_file",
            &args,
            &project,
            false,
            HandHolding::AutoAcceptEdits,
            &mut allowed,
            &DirectOptions::default(),
            false,
            &events,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap_err();
        assert!(e.to_string().contains("Interrupted"), "{e:#}");
        assert!(matches!(
            rx.recv().await,
            Ok(AgentEvent::PermissionRequest { .. })
        ));
        assert!(!target.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn openai_stream_splits_indexless_tool_calls_sent_one_per_chunk() {
        let client = reqwest::Client::new();
        let (_tx, commands) = async_channel::unbounded();
        let (events, _rx) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        let body = concat!(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"id\":\"a\",\"function\":{\"name\":\"read_file\",\"arguments\":\"{\\\"path\\\":\\\"x\\\"}\"}}]}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"id\":\"b\",\"function\":{\"name\":\"bash\",\"arguments\":\"{\\\"command\\\":\\\"ls\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n",
        );
        let url = sse_server(body).await;
        let answer = openai_turn(
            &client,
            &AgentId::Direct("local".into()),
            &url,
            None,
            true,
            false,
            "m",
            Effort::Off,
            "sys",
            &[],
            &direct_tools(),
            &events,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap();
        assert_eq!(answer.tool_calls.len(), 2);
        assert_eq!(answer.tool_calls[0].id, "a");
        assert_eq!(answer.tool_calls[0].name, "read_file");
        assert_eq!(answer.tool_calls[0].arguments, "{\"path\":\"x\"}");
        assert_eq!(answer.tool_calls[1].id, "b");
        assert_eq!(answer.tool_calls[1].name, "bash");
        assert_eq!(answer.tool_calls[1].arguments, "{\"command\":\"ls\"}");
    }

    /// Answers each request with the next of `replies` (status line, body), and gives back the
    /// request bodies it saw.
    async fn scripted_server(
        replies: Vec<(&'static str, &'static str)>,
    ) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            for (status, body) in replies {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut data = Vec::new();
                let mut buf = [0u8; 4096];
                let (head_end, length) = loop {
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    data.extend_from_slice(&buf[..n]);
                    if let Some(at) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&data[..at]).to_lowercase();
                        let length = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        break (at + 4, length);
                    }
                    if n == 0 {
                        return;
                    }
                };
                while data.len() < head_end + length {
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    data.extend_from_slice(&buf[..n]);
                }
                log.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&data[head_end..]).into_owned());
                // `Connection: close`: each reply's connection is shut after it, so the client
                // mustn't pool it for the next request (a retry sent down it failed on CI's Mac).
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(response.as_bytes()).await.unwrap();
                let _ = socket.shutdown().await;
            }
        });
        (url, seen)
    }

    #[tokio::test]
    async fn a_model_that_rejects_reasoning_effort_is_asked_again_without_it() {
        let client = reqwest::Client::new();
        let (_tx, commands) = async_channel::unbounded();
        let (events, _rx) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        let (url, seen) = scripted_server(vec![
            (
                "400 Bad Request",
                "{\"error\":{\"message\":\"Unrecognized request argument supplied: reasoning_effort\"}}",
            ),
            (
                "200 OK",
                "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\n",
            ),
        ])
        .await;
        let answer = openai_turn(
            &client,
            &AgentId::Direct("openai".into()),
            &url,
            Some("key"),
            false,
            false,
            "gpt-4.1",
            Effort::High,
            "sys",
            &[],
            &direct_tools(),
            &events,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap();
        assert_eq!(answer.text, "ok");
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        let first: Value = serde_json::from_str(&seen[0]).unwrap();
        let second: Value = serde_json::from_str(&seen[1]).unwrap();
        assert_eq!(first["reasoning_effort"], "high");
        assert!(second.get("reasoning_effort").is_none());
        // The tools stay: only the rejected field went.
        assert!(second.get("tools").is_some());
    }

    #[tokio::test]
    async fn a_400_about_something_else_still_retries_without_the_tools() {
        let client = reqwest::Client::new();
        let (_tx, commands) = async_channel::unbounded();
        let (events, _rx) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        let (url, seen) = scripted_server(vec![
            ("400 Bad Request", "{\"error\":{\"message\":\"tools are not supported\"}}"),
            (
                "200 OK",
                "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\n",
            ),
        ])
        .await;
        let answer = openai_turn(
            &client,
            &AgentId::Direct("openai".into()),
            &url,
            None,
            false,
            false,
            "m",
            Effort::High,
            "sys",
            &[],
            &direct_tools(),
            &events,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap();
        assert_eq!(answer.text, "ok");
        let seen = seen.lock().unwrap();
        let second: Value = serde_json::from_str(&seen[1]).unwrap();
        assert!(second.get("tools").is_none());
    }

    #[tokio::test]
    async fn a_failed_retry_reports_the_first_error() {
        let client = reqwest::Client::new();
        let (_tx, commands) = async_channel::unbounded();
        let (events, _rx) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        let (url, _seen) = scripted_server(vec![
            (
                "400 Bad Request",
                "{\"error\":{\"message\":\"no such model\"}}",
            ),
            (
                "500 Internal Server Error",
                "{\"error\":{\"message\":\"boom\"}}",
            ),
        ])
        .await;
        let e = openai_turn(
            &client,
            &AgentId::Direct("openai".into()),
            &url,
            None,
            false,
            false,
            "m",
            Effort::Off,
            "sys",
            &[],
            &direct_tools(),
            &events,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap_err();
        assert!(e.to_string().contains("no such model"), "{e:#}");
    }

    /// Files in a map and commands written down: proves every tool goes through the executor.
    #[derive(Default)]
    struct MemoryExecutor {
        files: std::sync::Mutex<HashMap<PathBuf, Vec<u8>>>,
        ran: std::sync::Mutex<Vec<(String, PathBuf, Option<Duration>)>>,
    }

    impl ToolExecutor for MemoryExecutor {
        fn exec<'a>(
            &'a self,
            command: &'a str,
            cwd: &'a Path,
            timeout: Option<Duration>,
        ) -> futures::future::BoxFuture<'a, Result<executor::ExecOutput>> {
            Box::pin(async move {
                self.ran
                    .lock()
                    .unwrap()
                    .push((command.into(), cwd.into(), timeout));
                match command {
                    "gone" => Err(ExecutorGone("peer closed".into()).into()),
                    "broken" => Err(anyhow::anyhow!("no shell here")),
                    "slow" => Ok(executor::ExecOutput {
                        stdout: "partial".into(),
                        timed_out: true,
                        ..Default::default()
                    }),
                    _ => Ok(executor::ExecOutput {
                        stdout: format!("ran {command}"),
                        stderr: "note".into(),
                        exit_code: Some(0),
                        timed_out: false,
                    }),
                }
            })
        }

        fn read<'a>(
            &'a self,
            path: &'a Path,
        ) -> futures::future::BoxFuture<'a, Result<Option<Vec<u8>>>> {
            Box::pin(async move { Ok(self.files.lock().unwrap().get(path).cloned()) })
        }

        fn write<'a>(
            &'a self,
            path: &'a Path,
            bytes: &'a [u8],
        ) -> futures::future::BoxFuture<'a, Result<()>> {
            Box::pin(async move {
                self.files
                    .lock()
                    .unwrap()
                    .insert(path.into(), bytes.to_vec());
                Ok(())
            })
        }
    }

    #[tokio::test]
    async fn a_bots_own_rules_hold_in_its_session() {
        use trek_core::permission_rules::RuleAction::Deny;
        let options = DirectOptions {
            executor: Arc::new(MemoryExecutor::default()),
            bot: Some(crate::BotSession {
                rules: vec![PermissionRule::new(RuleKind::Command, "make", Deny)],
                outside: false,
                ..Default::default()
            }),
            ..Default::default()
        };
        let (events, _rx) = async_channel::unbounded();
        let (_tx, commands) = async_channel::unbounded();
        let (mut kept, mut shutdown, mut allowed) = (VecDeque::new(), false, HashSet::new());
        let mut bash = async |command: &str| {
            let args = json!({ "command": command }).to_string();
            execute_tool(
                "bash",
                &args,
                Path::new("/sandbox/app"),
                false,
                HandHolding::FullAccess,
                &mut allowed,
                &options,
                false,
                &events,
                &commands,
                &mut kept,
                &mut shutdown,
            )
            .await
            .unwrap()
        };
        let (out, ok, _) = bash("make").await;
        assert!(!ok && !out.contains("ran make"), "{out}");
        let (out, ok, _) = bash("ls").await;
        assert!(ok, "{out}");
    }

    /// Whatever its level, and by going through a folder above it too.
    #[tokio::test]
    async fn a_bots_file_tools_never_read_the_cv() {
        use trek_core::permission_rules::own_apps;
        let options = DirectOptions {
            bot: Some(crate::BotSession {
                rules: vec![own_apps::rule()],
                ..Default::default()
            }),
            ..Default::default()
        };
        let (events, _rx) = async_channel::unbounded();
        let (_tx, commands) = async_channel::unbounded();
        let (mut kept, mut shutdown, mut allowed) = (VecDeque::new(), false, HashSet::new());
        let above = trek_core::paths::data_dir();
        for (tool, path) in [
            ("read_file", trek_core::desk::store::cv_path("b1")),
            ("grep", above.clone()),
            ("list_dir", trek_core::desk::store::root()),
        ] {
            let args = json!({ "path": path, "pattern": "phone" }).to_string();
            let (out, ok, _) = execute_tool(
                tool,
                &args,
                Path::new("/work/app"),
                false,
                HandHolding::FullAccess,
                &mut allowed,
                &options,
                false,
                &events,
                &commands,
                &mut kept,
                &mut shutdown,
            )
            .await
            .unwrap();
            assert!(!ok && out == own_apps::KEPT, "{tool}: {out}");
        }
    }

    #[tokio::test]
    async fn what_outside_text_started_asks_to_read_beyond_its_project() {
        let top = std::env::temp_dir().join(format!("trek_outside_{}", next_id()));
        let cwd = top.join("app");
        std::fs::create_dir_all(&cwd).unwrap();
        std::fs::write(cwd.join("in.txt"), "in the project").unwrap();
        std::fs::write(top.join("notes.txt"), "someone's notes").unwrap();
        let read = |outside: bool, name: &'static str, path: String| {
            let cwd = cwd.clone();
            async move {
                let options = DirectOptions {
                    bot: Some(crate::BotSession {
                        rules: vec![],
                        outside,
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                let (events, rx) = async_channel::unbounded();
                let (tx, commands) = async_channel::unbounded();
                // Whoever's asked says no.
                let asked = tokio::spawn(async move {
                    let mut asked = false;
                    while let Ok(event) = rx.recv().await {
                        if let AgentEvent::PermissionRequest { request_id, .. } = event {
                            let decision = Decision::Deny;
                            let answer = Command::Respond {
                                request_id,
                                decision,
                            };
                            tx.send(answer).await.unwrap();
                            asked = true;
                        }
                    }
                    asked
                });
                let (out, _, _) = execute_tool(
                    name,
                    &json!({ "path": path, "pattern": "notes" }).to_string(),
                    &cwd,
                    false,
                    HandHolding::Supervised,
                    &mut HashSet::new(),
                    &options,
                    false,
                    &events,
                    &commands,
                    &mut VecDeque::new(),
                    &mut false,
                )
                .await
                .unwrap();
                drop(events);
                (asked.await.unwrap(), out)
            }
        };
        let notes = top.join("notes.txt").display().to_string();
        for path in [&notes, "../notes.txt"] {
            let (asked, out) = read(true, "read_file", path.to_string()).await;
            assert!(asked && !out.contains("someone's"), "{path}: {out}");
        }
        for (tool, path) in [("grep", " .. "), ("list_dir", ".."), ("glob", "..")] {
            let (asked, out) = read(true, tool, path.into()).await;
            assert!(asked && !out.contains("notes.txt"), "{tool}: {out}");
        }
        let (asked, out) = read(true, "read_file", "in.txt".into()).await;
        assert!(!asked && out.contains("in the project"), "{out}");
        let (asked, out) = read(false, "read_file", notes).await;
        assert!(!asked && out.contains("someone's notes"), "{out}");
        let _ = std::fs::remove_dir_all(&top);
    }

    #[tokio::test]
    async fn every_tool_goes_through_the_executor() {
        let memory = Arc::new(MemoryExecutor::default());
        let options = DirectOptions {
            executor: memory.clone(),
            command_timeout: Some(Duration::from_secs(7)),
            ..Default::default()
        };
        // A folder that doesn't exist here: the sandbox's.
        let cwd = Path::new("/sandbox/app");
        let (events, _rx) = async_channel::unbounded();
        let (_tx, commands) = async_channel::unbounded();
        let (mut kept, mut shutdown, mut allowed) = (VecDeque::new(), false, HashSet::new());
        let mut tool = async |name: &str, args: Value| {
            execute_tool(
                name,
                &args.to_string(),
                cwd,
                false,
                HandHolding::FullAccess,
                &mut allowed,
                &options,
                false,
                &events,
                &commands,
                &mut kept,
                &mut shutdown,
            )
            .await
        };

        let (out, ok, lines) = tool("read_file", json!({ "path": "a.txt" })).await.unwrap();
        assert_eq!((out.as_str(), ok), ("File not found: a.txt", false));
        assert_eq!(lines, None);
        let (_, ok, lines) = tool(
            "write_file",
            json!({ "path": "a.txt", "content": "one\ntwo\n" }),
        )
        .await
        .unwrap();
        assert!(ok);
        assert_eq!(lines, Some((2, 0)));
        let (out, ok, _) = tool("read_file", json!({ "path": "/sandbox/app/a.txt" }))
            .await
            .unwrap();
        assert!(ok && out.contains("   2 | two"), "{out}");
        let (_, ok, lines) = tool(
            "edit_file",
            json!({ "path": "a.txt", "old_str": "two", "new_str": "2\n3" }),
        )
        .await
        .unwrap();
        assert!(ok);
        assert_eq!(lines, Some((2, 1)));
        let (out, ok, _) = tool("bash", json!({ "command": "make" })).await.unwrap();
        assert_eq!((out.as_str(), ok), ("ran make\nnote", true));
        let (out, ok, _) = tool("bash", json!({ "command": "slow" })).await.unwrap();
        assert_eq!(
            (out.as_str(), ok),
            (
                "partial\n[Command timed out after 7 seconds and was stopped. If it needs longer, run it again with a larger timeout_s (up to 3600), or with background set to true.]",
                false
            )
        );
        let (out, ok, _) = tool("bash", json!({ "command": "broken" })).await.unwrap();
        assert_eq!(
            (out.as_str(), ok),
            ("Failed to execute command: no shell here", false)
        );
        // An executor that's gone ends the turn instead of telling the model.
        let e = tool("bash", json!({ "command": "gone" }))
            .await
            .unwrap_err();
        assert!(e.downcast_ref::<ExecutorGone>().is_some());
        // The script tool isn't offered without a host.
        let (out, ok, _) = tool("script", json!({ "code": "1" })).await.unwrap();
        assert!(!ok && out.contains("'script' does not exist"), "{out}");

        assert_eq!(
            memory.files.lock().unwrap()[Path::new("/sandbox/app/a.txt")],
            b"one\n2\n3\n"
        );
        let ran = memory.ran.lock().unwrap();
        assert_eq!(ran[0].0, "make");
        assert_eq!(ran[0].1, cwd);
        assert_eq!(ran[0].2, Some(Duration::from_secs(7)));
    }

    /// Everything an `Observer` is told, one line each.
    #[derive(Default)]
    struct Log(std::sync::Mutex<Vec<String>>);

    impl Log {
        fn push(&self, line: String) {
            self.0.lock().unwrap().push(line);
        }

        fn lines(&self) -> Vec<String> {
            self.0.lock().unwrap().clone()
        }
    }

    impl Observer for Log {
        fn request_start(&self, n: u32) {
            self.push(format!("start {n}"));
        }
        fn request_end(
            &self,
            n: u32,
            usage: Option<&TokenUsage>,
            cost: Option<UsageCost>,
            _elapsed: Duration,
            error: Option<&str>,
        ) {
            let usage = usage.map(|u| (u.input, u.cache_read, u.output));
            let cost = cost.map(|c| (c.usd, c.reported));
            self.push(format!("end {n} {usage:?} {cost:?} {error:?}"));
        }
        fn text(&self, text: &str) {
            self.push(format!("text {text}"));
        }
        fn tool_call(&self, name: &str, args: &Value) {
            self.push(format!("call {name} {args}"));
        }
        fn tool_result(&self, name: &str, output: &str, ok: bool) {
            self.push(format!("result {name} {ok} {}", output.trim()));
        }
        fn script_result(&self, r: &trek_script::ScriptResult) {
            self.push(format!(
                "script {} {:?} {}",
                r.nested_calls, r.calls_by_tool, r.timed_out
            ));
        }
        fn stopped(&self, why: &Stop) {
            self.push(format!("stopped {why:?}"));
        }
    }

    /// `response` with a usage chunk (prompt 100, 40 of it cached, output 5) before its end, and
    /// OpenRouter's `cost` when given. Its tests run a real shell, so unix only, as they are.
    #[cfg(unix)]
    fn with_usage((status, body): (u16, String), cost: Option<f64>) -> (u16, String) {
        let mut usage = json!({ "prompt_tokens": 100, "completion_tokens": 5, "prompt_tokens_details": { "cached_tokens": 40 } });
        if let Some(cost) = cost {
            usage["cost"] = json!(cost);
        }
        let chunk = format!("data: {}\n\n", json!({ "choices": [], "usage": usage }));
        (
            status,
            body.replace("data: [DONE]", &format!("{chunk}data: [DONE]")),
        )
    }

    /// `response`, reporting `prompt` tokens in and 5 out.
    fn using(prompt: u64, (status, body): (u16, String)) -> (u16, String) {
        let usage = json!({ "prompt_tokens": prompt, "completion_tokens": 5 });
        let chunk = format!("data: {}\n\n", json!({ "choices": [], "usage": usage }));
        (
            status,
            body.replace("data: [DONE]", &format!("{chunk}data: [DONE]")),
        )
    }

    fn tool_names(body: &Value) -> Vec<String> {
        body["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|t| {
                t["function"]["name"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string()
            })
            .collect()
    }

    #[cfg(unix)] // used by the continuation tests, which are unix-only
    /// A transcript log like the one Trek keeps, in a folder of its own.
    fn transcript_file(text: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("trek_test_direct_log_{}", next_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("thread.log");
        std::fs::write(&path, text).unwrap();
        path
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_full_context_goes_on_fresh_with_the_transcript_to_search() {
        let log = transcript_file(
            "### #1 L1 turn 1 2026-10-31 10:00:00 tool Run command (failed)\nargs: cargo build\nresult:\nerror[E0599]: no method named `frobnicate` found for struct `Parser`\n\n",
        );
        let s = TestSession::start_configured(
            "openrouter",
            HandHolding::FullAccess,
            vec![
                using(
                    18_000,
                    openai_tool_call("call_1", "bash", json!({ "command": "echo hi" })),
                ),
                using(
                    3_000,
                    openai_tool_call("call_2", "transcript_search", json!({ "query": "E0599" })),
                ),
                using(3_200, openai_text("Found it: frobnicate.")),
            ],
            DirectOptions {
                context_window: Some(20_000),
                ..Default::default()
            },
            |c| c.transcript = Some(log.clone()),
        )
        .await;
        s.prompt("fix the build").await;
        let first = s
            .until(|e| match e {
                AgentEvent::Context { used, window } => Some((*used, *window)),
                _ => None,
            })
            .await;
        assert_eq!(
            first,
            (18_005, 20_000),
            "the provider's count against the window"
        );
        let notice = s
            .until(|e| match e {
                AgentEvent::Notice(n) => Some(n.clone()),
                _ => None,
            })
            .await;
        assert!(
            notice.contains("% full, so this answer goes on in a fresh one: the earlier conversation stays searchable"),
            "{notice}"
        );
        assert_eq!(s.turn_complete().await, None);

        // The first request: the plain prompt, the tools.
        assert_eq!(
            tool_names(&s.body(0))[..4],
            ["bash", "read_file", "write_file", "edit_file"]
        );
        // The second starts afresh: system prompt and orientation, then a line to carry on.
        let fresh = s.body(1);
        let messages = fresh["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 2, "{messages:#?}");
        let system = messages[0]["content"].as_str().unwrap();
        assert!(
            system.starts_with("You are Trek"),
            "the system prompt stays"
        );
        assert!(
            system.contains("<fresh-context>")
                && system.contains(&format!("\"{}\" (5 lines)", log.display()))
                && system.contains("transcript_search")
                && system.contains("The request you're answering:\nfix the build")
                && system.contains("- bash echo hi (ok): hi"),
            "{system}"
        );
        assert_eq!(messages[1]["content"], CONTINUE_MESSAGE);
        assert_eq!(
            tool_names(&fresh),
            [
                "bash",
                "read_file",
                "write_file",
                "edit_file",
                "grep",
                "glob",
                "list_dir",
                "web_fetch",
                "transcript_search",
                "transcript_read"
            ]
        );
        // The search reads the log.
        let found = s.body(2)["messages"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .clone();
        let found = found["content"].as_str().unwrap();
        assert!(
            found.contains("1 matching line") && found.contains("no method named `frobnicate`"),
            "{found}"
        );
        s.finish().await;
        let _ = std::fs::remove_dir_all(log.parent().unwrap());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_message_that_would_overfill_the_context_starts_a_fresh_one() {
        let s = TestSession::start_configured(
            "openrouter",
            HandHolding::FullAccess,
            vec![
                using(18_000, openai_text("Done with the first.")),
                using(500, openai_text("On it.")),
            ],
            DirectOptions {
                context_window: Some(20_000),
                ..Default::default()
            },
            |_| {},
        )
        .await;
        s.prompt("first").await;
        assert_eq!(s.turn_complete().await, None);
        s.prompt("second").await;
        assert_eq!(s.turn_complete().await, None);
        let fresh = s.body(1);
        let messages = fresh["messages"].as_array().unwrap();
        assert_eq!(
            user_texts(messages),
            ["second"],
            "the message itself carries on"
        );
        let system = messages[0]["content"].as_str().unwrap();
        assert!(
            system.contains("The session's first message:\nfirst")
                && system.contains("The request you're answering:\nsecond")
                && system.contains("Your last words:\nDone with the first.")
                && system.contains("Nothing from before is kept where you can search it"),
            "{system}"
        );
        assert_eq!(
            tool_names(&fresh).len(),
            direct_tools().len(),
            "no transcript to search"
        );
        s.finish().await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_session_from_a_recap_can_search_the_transcript_from_the_start() {
        let log = transcript_file("### #1 L1 turn 1 user\nhello\n\n");
        let s = TestSession::start_configured(
            "openrouter",
            HandHolding::FullAccess,
            vec![openai_text("Hi again.")],
            DirectOptions::default(),
            |c| {
                c.transcript = Some(log.clone());
                c.recap = Some("User: hello".into());
            },
        )
        .await;
        s.prompt("again").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(tool_names(&s.body(0)).len(), direct_tools().len() + 2);
        s.finish().await;
        let _ = std::fs::remove_dir_all(log.parent().unwrap());
    }

    /// The estimate of one `Value`, as it was counted before the parts were read in place.
    fn estimate_tokens(v: &Value) -> u64 {
        (estimate_chars(v) / 4) as u64
    }

    #[test]
    fn context_estimates_count_text_and_images_apart() {
        assert_eq!(estimate_tokens(&json!("x".repeat(400))), 100);
        // Counted in place, the same as counted as one array.
        let system = "You are a helpful agent. ".repeat(40);
        let parts = vec![
            json!({ "role": "user", "content": "x".repeat(7_000) }),
            json!({ "name": "bash", "parameters": { "type": "object", "n": 3, "ok": true } }),
            json!(null),
        ];
        assert_eq!(
            estimate_tokens_of(&system, &parts),
            estimate_tokens(&json!([system, parts]))
        );
        assert_eq!(
            estimate_tokens_of("", &parts[1..]),
            estimate_tokens(&Value::Array(parts[1..].to_vec()))
        );
        assert_eq!(
            serde_json::to_string(&parts[..]).unwrap(),
            Value::Array(parts.to_vec()).to_string()
        );
        let image = json!({ "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{}", "A".repeat(2_000_000)) } });
        assert!(
            estimate_tokens(&image) < 2_000,
            "a picture's worth, not its bytes"
        );
        assert_eq!(
            trek_core::catalog::context_window("deepseek/deepseek-v4-flash"),
            128_000
        );
        assert_eq!(
            trek_core::catalog::context_window("claude-opus-5-5"),
            1_000_000
        );
        let models = parse_direct_models(&json!({ "data": [
            { "id": "deepseek/deepseek-v4-flash", "context_length": 1_048_576 },
            { "id": "claude-x", "max_input_tokens": 200_000 },
            { "id": "plain" },
        ] }));
        let windows: Vec<Option<u64>> = models.iter().map(|m| m.context).collect();
        assert_eq!(windows, [Some(1_048_576), Some(200_000), None]);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn an_observer_sees_each_request_and_tool_in_order() {
        let log = Arc::new(Log::default());
        let s = TestSession::start_with(
            "openrouter",
            HandHolding::FullAccess,
            vec![
                with_usage(
                    openai_tool_call("call_1", "bash", json!({ "command": "echo hi" })),
                    Some(0.0012),
                ),
                with_usage(openai_text("all done"), None),
            ],
            DirectOptions {
                observer: Some(log.clone()),
                ..Default::default()
            },
            false,
        )
        .await;
        s.prompt("go").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(
            log.lines(),
            [
                "start 1",
                "end 1 Some((60, 40, 5)) Some((0.0012, true)) None",
                "call bash {\"command\":\"echo hi\"}",
                "result bash true hi",
                "start 2",
                "end 2 Some((60, 40, 5)) None None",
                "text all done",
                "stopped EndTurn",
            ]
        );
        assert_eq!(
            s.body(0)["tools"].as_array().unwrap().len(),
            direct_tools().len()
        );
        s.finish().await;
    }

    #[tokio::test]
    async fn the_turn_cap_and_the_deadline_end_an_answer() {
        let log = Arc::new(Log::default());
        let s = TestSession::start_with(
            "ollama",
            HandHolding::FullAccess,
            (0..2)
                .map(|i| {
                    openai_tool_call(
                        &format!("call_{i}"),
                        "read_file",
                        json!({ "path": "notes.txt" }),
                    )
                })
                .collect(),
            DirectOptions {
                observer: Some(log.clone()),
                max_turns: 2,
                ..Default::default()
            },
            false,
        )
        .await;
        std::fs::write(s.cwd.join("notes.txt"), "hello").unwrap();
        s.prompt("keep reading").await;
        let notice = s
            .until(|e| match e {
                AgentEvent::Notice(text) => Some(text.clone()),
                _ => None,
            })
            .await;
        assert!(notice.contains("2 tool-call rounds"), "{notice}");
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(s.bodies.lock().unwrap().len(), 2);
        assert_eq!(log.lines().last().unwrap(), "stopped MaxTurns");
        s.finish().await;

        // A deadline already past: no request at all.
        let log = Arc::new(Log::default());
        let s = TestSession::start_with(
            "ollama",
            HandHolding::FullAccess,
            vec![],
            DirectOptions {
                observer: Some(log.clone()),
                deadline: Some(Instant::now()),
                ..Default::default()
            },
            false,
        )
        .await;
        s.prompt("anything").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(log.lines(), ["stopped TimeLimit"]);
        s.finish().await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_script_runs_its_calls_through_the_executor() {
        let log = Arc::new(Log::default());
        let code = r#"
await write("out/a.txt", "one\ntwo\n");
const text = await read("out/a.txt", {start: 2});
const {stdout, exit_code} = await bash("wc -l < out/a.txt");
print(`line 2: ${text}; lines: ${stdout.trim()}; exit ${exit_code}`);
"#;
        let s = TestSession::start_with(
            "ollama",
            HandHolding::FullAccess,
            vec![
                openai_tool_call("call_1", "script", json!({ "code": code })),
                openai_text("done"),
            ],
            DirectOptions {
                observer: Some(log.clone()),
                system_prompt: Some("You are a benchmark agent.".into()),
                ..Default::default()
            },
            true,
        )
        .await;
        s.prompt("go").await;
        let (out, ok) = s.tool_finished().await;
        assert!(ok, "{out}");
        assert_eq!(out.trim(), "line 2: two; lines: 2; exit 0");
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(
            std::fs::read_to_string(s.cwd.join("out/a.txt")).unwrap(),
            "one\ntwo\n"
        );
        let lines = log.lines();
        assert!(
            lines.contains(&r#"script 3 {"bash": 1, "read": 1, "write": 1} false"#.to_string()),
            "{lines:#?}"
        );
        // The four tools stay, and the script comes after them.
        let tools = s.body(0)["tools"].as_array().unwrap().clone();
        assert_eq!(tools.len(), direct_tools().len() + 1);
        assert_eq!(tools.last().unwrap()["function"]["name"], "script");
        // The system prompt given replaces Trek's.
        assert_eq!(
            s.body(0)["messages"][0]["content"],
            "You are a benchmark agent."
        );
        s.finish().await;
    }

    #[tokio::test]
    async fn a_scripts_writes_ask_like_the_models_own() {
        let s = TestSession::start_with(
            "ollama",
            HandHolding::Supervised,
            vec![
                openai_tool_call(
                    "call_1",
                    "script",
                    json!({ "code": "await write('x.txt', '1'); print('wrote')" }),
                ),
                openai_text("done"),
            ],
            DirectOptions::default(),
            true,
        )
        .await;
        s.prompt("go").await;
        let (request_id, title) = s
            .until(|e| match e {
                AgentEvent::PermissionRequest {
                    request_id, title, ..
                } => Some((request_id.clone(), title.clone())),
                _ => None,
            })
            .await;
        assert_eq!(title, "Write file");
        s.send(Command::Respond {
            request_id,
            decision: Decision::Deny,
        })
        .await;
        let (out, ok) = s.tool_finished().await;
        assert!(!ok, "{out}");
        assert!(out.contains("Permission denied by user"), "{out}");
        assert!(!out.contains("wrote"), "{out}");
        assert_eq!(s.turn_complete().await, None);
        assert!(!s.cwd.join("x.txt").exists());
        // On, the script is offered beside the others.
        assert_eq!(
            s.body(0)["tools"].as_array().unwrap().len(),
            direct_tools().len() + 1
        );
        s.finish().await;
    }

    #[tokio::test]
    async fn a_scripts_commands_ask_like_the_models_own() {
        let s = TestSession::start_with(
            "ollama",
            HandHolding::Supervised,
            vec![
                openai_tool_call(
                    "call_1",
                    "script",
                    json!({ "code": "await bash('  touch ran.txt  '); print('ran')" }),
                ),
                openai_text("done"),
            ],
            DirectOptions::default(),
            true,
        )
        .await;
        s.prompt("go").await;
        let (request_id, title, detail) = s
            .until(|e| match e {
                AgentEvent::PermissionRequest {
                    request_id,
                    title,
                    detail,
                    ..
                } => Some((request_id.clone(), title.clone(), detail.clone())),
                _ => None,
            })
            .await;
        assert_eq!(title, "Run command");
        // Trimmed, as the model's own command is, so a session allowance would match.
        assert_eq!(detail, "touch ran.txt");
        s.send(Command::Respond {
            request_id,
            decision: Decision::Deny,
        })
        .await;
        let (out, ok) = s.tool_finished().await;
        assert!(!ok && out.contains("Permission denied by user"), "{out}");
        assert!(!s.cwd.join("ran.txt").exists());
        s.finish().await;
    }

    #[test]
    fn a_script_shows_its_description() {
        let args = json!({ "code": "\n  const x = 1;\nprint(x)", "description": "Count notes" });
        assert_eq!(
            tool_display("script", &args.to_string()),
            ("Run script", "Count notes".to_string())
        );
        let args = json!({ "code": "\n  const x = 1;\nprint(x)" });
        assert_eq!(
            tool_display("script", &args.to_string()),
            ("Run script", "const x = 1;".to_string())
        );
    }

    /// A `Waiting` no Stop ever reaches, for calling the file tools directly.
    fn waiting() -> Waiting<'static> {
        let (tx, rx) = async_channel::unbounded::<Command>();
        std::mem::forget(tx);
        Waiting {
            commands: Box::leak(Box::new(rx)),
            kept: Box::leak(Box::new(VecDeque::new())),
            shutdown: Box::leak(Box::new(false)),
        }
    }

    #[tokio::test]
    async fn a_stop_ends_a_read_the_sandbox_never_answers() {
        let (out, mut requests) = tokio::sync::mpsc::unbounded_channel::<String>();
        let (_to_exec, replies) = tokio::io::duplex(1 << 16);
        let options = DirectOptions {
            executor: Arc::new(executor::StdioExecutor::new(
                out,
                replies,
                Duration::from_secs(600),
            )),
            ..Default::default()
        };
        let (events, _rx) = async_channel::unbounded();
        let (tx, commands) = async_channel::unbounded();
        let (mut kept, mut shutdown, mut allowed) = (VecDeque::new(), false, HashSet::new());
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            tx.send(Command::Interrupt).await.unwrap();
            // Kept open: a closed channel would read as a shutdown.
            tokio::time::sleep(Duration::from_secs(30)).await;
        });
        let started = Instant::now();
        let e = execute_tool(
            "read_file",
            &json!({ "path": "a.txt" }).to_string(),
            Path::new("/app"),
            false,
            HandHolding::FullAccess,
            &mut allowed,
            &options,
            false,
            &events,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap_err();
        assert!(e.to_string().contains("Interrupted"), "{e:#}");
        assert!(started.elapsed() < Duration::from_secs(10));
        // The peer is told it needn't answer.
        let read: Value = serde_json::from_str(&requests.recv().await.unwrap()).unwrap();
        let cancel: Value = serde_json::from_str(&requests.recv().await.unwrap()).unwrap();
        assert_eq!(read["type"], "read");
        assert_eq!(cancel, json!({ "type": "cancel", "id": read["id"] }));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_script_stops_at_the_sessions_deadline() {
        let log = Arc::new(Log::default());
        let options = DirectOptions {
            deadline: Some(Instant::now() + Duration::from_millis(1500)),
            observer: Some(log.clone()),
            ..Default::default()
        };
        let (events, _rx) = async_channel::unbounded();
        let (_tx, commands) = async_channel::unbounded();
        let (mut kept, mut shutdown, mut allowed) = (VecDeque::new(), false, HashSet::new());
        let code = "for (let i = 0; i < 100; i++) { await bash('sleep 0.2'); } print('all done')";
        let started = Instant::now();
        let (out, ok, _) = execute_tool(
            "script",
            &json!({ "code": code }).to_string(),
            &std::env::temp_dir(),
            false,
            HandHolding::FullAccess,
            &mut allowed,
            &options,
            true,
            &events,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap();
        assert!(started.elapsed() < Duration::from_secs(5), "{out}");
        assert!(!ok && !out.contains("all done"), "{out}");
        let lines = log.lines();
        let script = lines.iter().find(|l| l.starts_with("script ")).unwrap();
        // Well short of a hundred calls.
        let calls: u32 = script.split(' ').nth(1).unwrap().parse().unwrap();
        assert!(calls < 20, "{script}");
    }

    #[tokio::test]
    async fn a_gone_sandbox_ends_a_script_and_its_turn() {
        let memory = Arc::new(MemoryExecutor::default());
        let options = DirectOptions {
            executor: memory.clone(),
            ..Default::default()
        };
        let (events, _rx) = async_channel::unbounded();
        let (_tx, commands) = async_channel::unbounded();
        let (mut kept, mut shutdown, mut allowed) = (VecDeque::new(), false, HashSet::new());
        // A program that would swallow every failure and go on.
        let code = "for (let i = 0; i < 500; i++) { try { await bash('gone'); } catch (e) {} }";
        let e = execute_tool(
            "script",
            &json!({ "code": code }).to_string(),
            Path::new("/sandbox/app"),
            false,
            HandHolding::FullAccess,
            &mut allowed,
            &options,
            true,
            &events,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap_err();
        assert!(e.downcast_ref::<ExecutorGone>().is_some(), "{e:#}");
        assert_eq!(memory.ran.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_base_url_replaces_the_endpoint() {
        let openrouter = direct_provider("openrouter").unwrap();
        let anthropic = direct_provider("anthropic").unwrap();
        assert_eq!(endpoint(openrouter, None), "https://openrouter.ai/api/v1");
        assert_eq!(
            endpoint(openrouter, Some("http://localhost:4200/v1/")),
            "http://localhost:4200/v1"
        );
        assert_eq!(endpoint(anthropic, None), ANTHROPIC_MESSAGES_URL);
        for base in [
            "https://proxy.example",
            "https://proxy.example/v1",
            "https://proxy.example/v1/messages",
        ] {
            assert_eq!(
                endpoint(anthropic, Some(base)),
                "https://proxy.example/v1/messages"
            );
        }
    }

    fn anthropic_tool(id: &str, name: &str, input: Value) -> String {
        format!(
            "data: {}\n\ndata: {}\n\ndata: {{\"type\":\"message_delta\",\"delta\":{{\"stop_reason\":\"tool_use\"}}}}\n\ndata: {{\"type\":\"message_stop\"}}\n\n",
            json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "tool_use", "id": id, "name": name, "input": {} } }),
            json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "input_json_delta", "partial_json": input.to_string() } }),
        )
    }

    /// A call whose arguments are `raw` exactly, as the stream gave them.
    fn raw_tool_call(id: &str, name: &str, raw: &str, finish: &str) -> (u16, String) {
        let call = json!({ "index": 0, "id": id, "type": "function", "function": { "name": name, "arguments": raw } });
        (
            200,
            format!(
                "data: {}\n\ndata: [DONE]\n\n",
                json!({ "choices": [{ "delta": { "tool_calls": [call] }, "finish_reason": finish }] })
            ),
        )
    }

    fn finish_with(text: &str, finish: &str) -> (u16, String) {
        (
            200,
            format!(
                "data: {}\n\ndata: [DONE]\n\n",
                json!({ "choices": [{ "delta": { "content": text }, "finish_reason": finish }] })
            ),
        )
    }

    #[tokio::test]
    async fn a_server_error_is_tried_again_until_it_works() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                (500, "boom".into()),
                (503, "busy".into()),
                openai_text("worked"),
            ],
        )
        .await;
        s.prompt("hello").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(s.bodies.lock().unwrap().len(), 3);
        // The same request each time.
        assert_eq!(s.body(0)["messages"], s.body(2)["messages"]);
        s.finish().await;
    }

    #[tokio::test]
    async fn an_error_inside_the_stream_is_tried_again() {
        let s = TestSession::start(
            "openrouter",
            HandHolding::FullAccess,
            vec![
                (
                    200,
                    "data: {\"error\":{\"code\":502,\"message\":\"Provider returned error\"},\"choices\":[{\"delta\":{\"content\":\"\"},\"finish_reason\":\"error\"}]}\n\n".into(),
                ),
                finish_with("partial", "error"),
                (200, "data: {\"choices\":[{\"delta\":{\"content\":\"cut\"}}]}\n\n".into()),
                openai_text("worked"),
            ],
        )
        .await;
        s.prompt("hello").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(s.bodies.lock().unwrap().len(), 4);
        s.finish().await;
    }

    #[tokio::test]
    async fn a_stream_that_goes_quiet_is_given_up_on_and_tried_again() {
        // Headers, then silence on an open connection.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let held = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let keep = held.clone();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 8192];
            let _ = tokio::io::AsyncReadExt::read(&mut socket, &mut buf).await;
            tokio::io::AsyncWriteExt::write_all(
                &mut socket,
                b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"hm\"}}]}\n\n",
            )
            .await
            .unwrap();
            keep.lock().unwrap().push(socket);
        });
        let client = reqwest::Client::new();
        let (_tx, commands) = async_channel::unbounded();
        let (events, _rx) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        let e = openai_turn(
            &client,
            &AgentId::Direct("local".into()),
            &format!("http://{addr}"),
            None,
            true,
            false,
            "m",
            Effort::Off,
            "sys",
            &[],
            &direct_tools(),
            &events,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap_err();
        let failed = e.downcast_ref::<RequestFailure>().expect("a failure");
        assert!(failed.is_retryable(), "{failed}");
        assert!(failed.message.contains("sent nothing"), "{failed}");
    }

    #[tokio::test]
    async fn a_400_about_something_else_keeps_the_tools_and_fails() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![(
                400,
                "{\"error\":{\"message\":\"messages: bad history\"}}".into(),
            )],
        )
        .await;
        s.prompt("hello").await;
        let error = s.turn_complete().await.unwrap();
        assert!(error.contains("bad history"), "{error}");
        assert_eq!(s.bodies.lock().unwrap().len(), 1);
        s.finish().await;
    }

    #[tokio::test]
    async fn a_model_without_tools_says_so_and_the_tools_go() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                (
                    400,
                    "{\"error\":{\"message\":\"registry.ollama.ai/x does not support tools\"}}"
                        .into(),
                ),
                openai_text("words only"),
                openai_text("still words"),
            ],
        )
        .await;
        s.prompt("hello").await;
        let notice = s
            .until(|e| match e {
                AgentEvent::Notice(text) => Some(text.clone()),
                _ => None,
            })
            .await;
        assert!(notice.contains("can't use tools"), "{notice}");
        assert_eq!(s.turn_complete().await, None);
        assert!(s.body(1).get("tools").is_none());
        // Remembered: no refused request per round.
        s.prompt("again").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(s.bodies.lock().unwrap().len(), 3);
        assert!(s.body(2).get("tools").is_none());
        s.finish().await;
    }

    #[tokio::test]
    async fn a_full_context_refused_by_the_provider_goes_on_fresh() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                openai_tool_call("call_1", "bash", json!({ "command": "echo hi" })),
                (400, "{\"error\":{\"message\":\"This model's maximum context length is 8192 tokens\"}}".into()),
                openai_text("carried on"),
            ],
        )
        .await;
        s.prompt("start").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(s.bodies.lock().unwrap().len(), 3);
        let fresh = s.body(2);
        let messages = fresh["messages"].as_array().unwrap();
        assert!(
            messages[0]["content"]
                .as_str()
                .unwrap()
                .contains("<fresh-context>")
        );
        assert_eq!(messages.len(), 2, "{messages:#?}");
        s.finish().await;
    }

    /// Registers the custom endpoints these tests use as providers (what Settings does with the
    /// ones the user adds), once for the whole process.
    fn custom_endpoints_for_tests() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let endpoint = |id: &str| trek_core::settings::CustomEndpoint {
                id: id.into(),
                name: "Work gateway".into(),
                base_url: "https://llm.example.com/v1".into(),
                models: vec![],
            };
            trek_core::custom_endpoint::sync(&[endpoint("custom-stub")]);
        });
    }

    /// A custom endpoint is asked as any OpenAI-compatible server is: streamed, with tools and the
    /// key as a bearer token, and with no reasoning setting or usage option it may not know.
    #[tokio::test]
    async fn a_custom_endpoint_is_asked_like_any_openai_server() {
        custom_endpoints_for_tests();
        let s = TestSession::start_configured(
            "custom-stub",
            HandHolding::FullAccess,
            vec![
                openai_tool_call("call_1", "bash", json!({ "command": "echo hi" })),
                openai_text("done"),
            ],
            DirectOptions::default(),
            |c| c.effort = Effort::High,
        )
        .await;
        s.prompt("go").await;
        assert_eq!(s.turn_complete().await, None);
        let first = s.body(0);
        assert_eq!(first["stream"], true);
        assert!(first["tools"].as_array().is_some_and(|t| !t.is_empty()));
        assert!(first.get("reasoning_effort").is_none(), "{first}");
        assert!(first.get("stream_options").is_none(), "{first}");
        assert!(s.heads.lock().unwrap()[0].contains("authorization: bearer key"));
        let second = s.body(1);
        assert!(
            second["messages"]
                .as_array()
                .unwrap()
                .iter()
                .any(|m| m["role"] == "tool"),
            "{second}"
        );
        s.finish().await;
    }

    /// Many OpenAI-compatible servers take no key: none is asked for, and none is sent.
    #[tokio::test]
    async fn a_custom_endpoint_needs_no_key() {
        custom_endpoints_for_tests();
        let provider = direct_provider("custom-stub").unwrap();
        assert!(!provider.needs_key() && provider.is_custom());
        assert!(direct_provider("openai").unwrap().needs_key());
        let options = DirectOptions {
            api_key: Some(None),
            ..DirectOptions::default()
        };
        let s = TestSession::start_with(
            "custom-stub",
            HandHolding::FullAccess,
            vec![openai_text("hello")],
            options,
            false,
        )
        .await;
        s.prompt("hi").await;
        assert_eq!(s.turn_complete().await, None);
        assert!(!s.heads.lock().unwrap()[0].contains("authorization:"));
        s.finish().await;
    }

    /// A server that doesn't stream, or ignores `stream: true`, answers with the finished reply in
    /// one piece: its words and its tool calls are read as the stream would have given them.
    #[tokio::test]
    async fn a_reply_in_one_piece_is_taken_as_the_answer() {
        custom_endpoints_for_tests();
        let whole = json!({
            "choices": [{
                "message": {
                    "content": "Running it.",
                    "tool_calls": [{ "id": "call_1", "type": "function", "function": { "name": "bash", "arguments": "{\"command\":\"echo hi\"}" } }]
                },
                "finish_reason": "tool_calls"
            }],
            "usage": { "prompt_tokens": 20, "completion_tokens": 5 }
        });
        let s = TestSession::start(
            "custom-stub",
            HandHolding::FullAccess,
            vec![(200, whole.to_string()), openai_text("It printed hi.")],
        )
        .await;
        s.prompt("go").await;
        let said = s
            .until(|e| match e {
                AgentEvent::TextDone(t) if !t.is_empty() => Some(t.clone()),
                _ => None,
            })
            .await;
        assert_eq!(said, "Running it.");
        assert_eq!(s.turn_complete().await, None);
        let second = s.body(1);
        let messages = second["messages"].as_array().unwrap();
        assert_tool_calls_answered(messages);
        assert!(messages.iter().any(|m| m["role"] == "tool"), "{second}");
        s.finish().await;
    }

    /// What a custom endpoint gets wrong is said in a line that says what to do, once: none of it
    /// is worth asking again.
    #[tokio::test]
    async fn what_a_custom_endpoint_gets_wrong_is_said_in_one_line() {
        custom_endpoints_for_tests();
        let nothing = DirectOptions {
            api_key: Some(None),
            ..DirectOptions::default()
        };
        let page = "<html><body>Welcome to nginx!</body></html>".to_string();
        let model_gone =
            json!({ "error": { "message": "The model `m` does not exist" } }).to_string();
        let cases: Vec<(Vec<(u16, String)>, DirectOptions, &str)> = vec![
            (
                vec![(200, page)],
                DirectOptions::default(),
                "Work gateway answered, but not with a chat reply",
            ),
            (
                vec![(404, "404 page not found".into())],
                DirectOptions::default(),
                "has no chat endpoint at",
            ),
            (
                vec![(404, model_gone)],
                DirectOptions::default(),
                "has no model called m",
            ),
            (
                vec![(401, "Unauthorized".into())],
                nothing,
                "Work gateway wants a key",
            ),
            (
                vec![(401, "Unauthorized".into())],
                DirectOptions::default(),
                "Work gateway refused this key",
            ),
        ];
        for (responses, options, says) in cases {
            let s = TestSession::start_with(
                "custom-stub",
                HandHolding::FullAccess,
                responses,
                options,
                false,
            )
            .await;
            s.prompt("go").await;
            let error = s.turn_complete().await.expect("the turn fails");
            assert!(error.contains(says), "{says}: {error}");
            assert!(!error.contains('\n'), "one line: {error}");
            assert_eq!(s.bodies.lock().unwrap().len(), 1, "{says}: asked again");
            s.finish().await;
        }
    }

    /// vLLM without its tool settings turns a request with tools down; the next goes without
    /// them, and the notice names the two settings.
    #[tokio::test]
    async fn a_server_not_set_up_for_tools_is_asked_without_them_and_says_how() {
        custom_endpoints_for_tests();
        let vllm = json!({ "error": { "message": "\"auto\" tool choice requires --enable-auto-tool-choice and --tool-call-parser to be set" } })
            .to_string();
        let s = TestSession::start_with(
            "custom-stub",
            HandHolding::FullAccess,
            vec![(400, vllm), openai_text("in words")],
            DirectOptions::default(),
            false,
        )
        .await;
        s.prompt("go").await;
        let (notes, error) = s.notes_until_complete().await;
        assert_eq!(error, None);
        assert!(
            notes.iter().any(
                |n| n.contains("--enable-auto-tool-choice") && n.contains("--tool-call-parser")
            ),
            "{notes:?}"
        );
        assert!(s.body(0)["tools"].is_array());
        assert!(s.body(1).get("tools").is_none(), "{}", s.body(1));
        s.finish().await;
    }

    /// LiteLLM puts the model group at the end of every error: one about something else is not
    /// taken for a model that isn't there.
    #[tokio::test]
    async fn an_error_that_names_the_model_group_is_not_a_missing_model() {
        custom_endpoints_for_tests();
        let other = json!({ "error": { "message": "tools.0.function.parameters: invalid schema\nReceived Model Group=m\nAvailable Model Group Fallbacks=None" } })
            .to_string();
        let s = TestSession::start_with(
            "custom-stub",
            HandHolding::FullAccess,
            vec![(400, other)],
            DirectOptions::default(),
            false,
        )
        .await;
        s.prompt("go").await;
        let error = s.turn_complete().await.expect("the turn fails");
        assert!(!error.contains("has no model called"), "{error}");
        assert!(error.contains("invalid schema"), "{error}");
        s.finish().await;
    }

    /// A thread whose endpoint was removed says so, rather than "unknown provider".
    #[tokio::test]
    async fn a_removed_endpoint_says_to_pick_another_model() {
        custom_endpoints_for_tests();
        let (commands, commands_rx) = async_channel::unbounded();
        let (events_tx, _events) = async_channel::unbounded();
        drop(commands);
        let config = SessionConfig {
            agent: AgentId::Direct("custom-gone".into()),
            cwd: std::env::temp_dir(),
            model: Some("m".into()),
            effort: Effort::Off,
            hand_holding: HandHolding::FullAccess,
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
        };
        let error = run(config, commands_rx, events_tx).await.unwrap_err();
        assert!(
            error.to_string().contains("endpoint was removed"),
            "{error}"
        );
    }

    #[tokio::test]
    async fn a_call_cut_off_by_the_limit_is_not_run() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                raw_tool_call(
                    "call_1",
                    "write_file",
                    r#"{"path":"cut.txt","content":"half of a fi"#,
                    "length",
                ),
                openai_text("smaller then"),
            ],
        )
        .await;
        s.prompt("write it").await;
        let (output, ok) = s.tool_finished().await;
        assert!(!ok && output.contains("cut off"), "{output}");
        assert_eq!(s.turn_complete().await, None);
        assert!(!s.cwd.join("cut.txt").exists());
        // History never echoes what a provider couldn't parse.
        let messages = s.body(1)["messages"].as_array().unwrap().clone();
        assert_tool_calls_answered(&messages);
        let call = &messages[2]["tool_calls"][0]["function"];
        assert_eq!(call["arguments"], "{}");
        s.finish().await;
    }

    #[tokio::test]
    async fn an_answer_cut_off_by_the_limit_is_asked_to_go_on() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![finish_with("first ha", "length"), openai_text("lf.")],
        )
        .await;
        s.prompt("tell me").await;
        assert_eq!(s.turn_complete().await, None);
        let messages = s.body(1)["messages"].as_array().unwrap().clone();
        assert_eq!(messages[2]["content"], "first ha");
        assert_eq!(messages[3]["content"], CUT_OFF_PROMPT);
        s.finish().await;
    }

    #[tokio::test]
    async fn an_empty_answer_is_asked_for_again_then_reported() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                finish_with("", "stop"),
                openai_text("there"),
                finish_with("", "stop"),
                finish_with("", "stop"),
                finish_with("", "stop"),
            ],
        )
        .await;
        s.prompt("one").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(s.bodies.lock().unwrap().len(), 2);
        s.prompt("two").await;
        let error = s.turn_complete().await.unwrap();
        assert!(error.contains("empty answer"), "{error}");
        // A local model has no effort to lower: asked again, then nudged to answer.
        assert_eq!(s.bodies.lock().unwrap().len(), 5);
        let messages = s.body(4)["messages"].as_array().unwrap().clone();
        assert!(
            user_texts(&messages)
                .last()
                .unwrap()
                .ends_with(EMPTY_PROMPT)
        );
        s.finish().await;
    }

    /// An answer that ends with reasoning only: `finish` is why it ended.
    fn reasoning_only(finish: &str) -> (u16, String) {
        (
            200,
            format!(
                "data: {}\n\ndata: [DONE]\n\n",
                json!({ "choices": [{ "delta": { "reasoning": "thinking it over" }, "finish_reason": finish }] })
            ),
        )
    }

    async fn high_effort_session(responses: Vec<(u16, String)>) -> TestSession {
        TestSession::start_configured(
            "openrouter",
            HandHolding::FullAccess,
            responses,
            DirectOptions {
                context_window: Some(200_000),
                ..DirectOptions::default()
            },
            |c| c.effort = Effort::High,
        )
        .await
    }

    #[tokio::test]
    async fn reasoning_that_fills_the_limit_gets_more_room_then_less_effort() {
        let s = high_effort_session(vec![
            reasoning_only("length"),
            reasoning_only("length"),
            openai_text("done"),
            openai_text("next"),
        ])
        .await;
        s.prompt("go").await;
        let (notes, error) = s.notes_until_complete().await;
        assert_eq!(error, None);
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(notes[0].contains("room for 64000"), "{}", notes[0]);
        assert!(notes[1].contains("medium effort"), "{}", notes[1]);
        assert_eq!(s.body(0)["max_tokens"], 32_000);
        assert_eq!(s.body(0)["reasoning"]["effort"], "high");
        assert_eq!(s.body(1)["max_tokens"], 64_000);
        assert_eq!(s.body(1)["reasoning"]["effort"], "high");
        assert_eq!(s.body(2)["max_tokens"], 64_000);
        assert_eq!(s.body(2)["reasoning"]["effort"], "medium");
        // No empty answer, and no nudge, went into the conversation.
        let messages = s.body(2)["messages"].as_array().unwrap().clone();
        assert_eq!(messages.len(), 2);
        // The lower effort was for that request: the next answer is back at the user's.
        s.prompt("again").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(s.body(3)["reasoning"]["effort"], "high");
        assert_eq!(s.body(3)["max_tokens"], 32_000);
        s.finish().await;
    }

    #[tokio::test]
    async fn the_last_rung_nudges_and_only_then_the_answer_stops() {
        let s = high_effort_session(vec![
            reasoning_only("length"),
            reasoning_only("length"),
            reasoning_only("length"),
            reasoning_only("length"),
            openai_text("ok"),
        ])
        .await;
        s.prompt("go").await;
        let (notes, error) = s.notes_until_complete().await;
        assert_eq!(notes.len(), 3, "{notes:?}");
        assert!(notes[2].contains("told to answer"), "{}", notes[2]);
        let error = error.unwrap();
        assert!(error.contains("whole output limit"), "{error}");
        assert!(
            error.contains("more room to answer, medium effort and a nudge to answer"),
            "{error}"
        );
        let nudged = s.body(3)["messages"].as_array().unwrap().clone();
        assert!(user_texts(&nudged).last().unwrap().ends_with(EMPTY_PROMPT));
        assert_eq!(s.body(3)["reasoning"]["effort"], "medium");
        // The nudge nobody answered is gone before the next message.
        s.prompt("try again").await;
        assert_eq!(s.turn_complete().await, None);
        let messages = s.body(4)["messages"].as_array().unwrap().clone();
        let texts = user_texts(&messages);
        assert!(texts.iter().all(|t| !t.contains(EMPTY_PROMPT)), "{texts:?}");
        assert!(texts.last().unwrap().ends_with("try again"), "{texts:?}");
        s.finish().await;
    }

    /// The benchmark's case: credit covering only a little output, so more room can't be had.
    #[tokio::test]
    async fn output_capped_by_credit_goes_straight_to_less_effort_and_says_why() {
        let s = high_effort_session(vec![
            (402, "{\"error\":{\"message\":\"You requested up to 32000 tokens, but can only afford 2421\"}}".into()),
            reasoning_only("length"),
            reasoning_only("length"),
            reasoning_only("length"),
        ])
        .await;
        s.prompt("go").await;
        let (notes, error) = s.notes_until_complete().await;
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(notes[0].contains("medium effort"), "{}", notes[0]);
        assert_eq!(s.body(1)["max_tokens"], 2_179);
        assert_eq!(s.body(2)["max_tokens"], 2_179);
        assert_eq!(s.body(2)["reasoning"]["effort"], "medium");
        let error = error.unwrap();
        assert!(error.contains("credit covers (2179 tokens)"), "{error}");
        assert!(error.contains("medium effort and a nudge"), "{error}");
        s.finish().await;
    }

    #[test]
    fn the_empty_answer_ladder_passes_over_rungs_that_change_nothing() {
        let mut l = EmptyLadder::default();
        assert_eq!(
            l.next(true, true, Some(Effort::Low)),
            Some(Recovery::MoreRoom)
        );
        assert_eq!(
            l.next(true, false, Some(Effort::Low)),
            Some(Recovery::LessEffort(Effort::Low))
        );
        assert_eq!(l.next(true, false, None), Some(Recovery::Nudge));
        assert_eq!(l.next(true, false, None), None);
        // No room to give and no lower effort: straight to the nudge.
        let mut l = EmptyLadder::default();
        assert_eq!(l.next(true, false, None), Some(Recovery::Nudge));
        assert_eq!(l.next(true, false, None), None);
        assert_eq!(l.tried, vec!["a nudge to answer".to_string()]);
        // Not cut off: first just asked again.
        let mut l = EmptyLadder::default();
        assert_eq!(
            l.next(false, true, Some(Effort::Off)),
            Some(Recovery::Again)
        );
        assert_eq!(
            l.next(false, true, Some(Effort::Off)),
            Some(Recovery::LessEffort(Effort::Off))
        );
        assert_eq!(l.tried, vec!["reasoning off".to_string()]);
    }

    #[test]
    fn a_step_down_in_effort_is_one_the_model_tells_apart() {
        let q = Quirks::default();
        let openrouter = direct_provider("openrouter").unwrap();
        let offers = |efforts: &[&str]| ModelCaps {
            reasoning: Some(true),
            efforts: efforts.iter().map(|e| e.to_string()).collect(),
            ..Default::default()
        };
        // DeepSeek V4 Flash takes xhigh, high and none: below high is only off.
        let flash = offers(&["xhigh", "high", "none"]);
        let down = |e, caps: &ModelCaps| lower_effort(e, openrouter, "m", Some(caps), &q);
        assert_eq!(down(Effort::High, &flash), Some(Effort::Off));
        assert_eq!(down(Effort::Off, &flash), None);
        let cant_stop = offers(&["low", "high"]);
        assert_eq!(down(Effort::High, &cant_stop), Some(Effort::Low));
        assert_eq!(down(Effort::Low, &cant_stop), None);
        assert_eq!(
            lower_effort(Effort::High, openrouter, "m", None, &q),
            Some(Effort::Medium)
        );
        assert_eq!(lower_effort(Effort::Low, openrouter, "m", None, &q), None);
        let refused = Quirks {
            no_reasoning: true,
            ..Quirks::default()
        };
        assert_eq!(
            lower_effort(Effort::High, openrouter, "m", None, &refused),
            None
        );
        let ollama = direct_provider("ollama").unwrap();
        assert_eq!(lower_effort(Effort::High, ollama, "m", None, &q), None);
        let anthropic = direct_provider("anthropic").unwrap();
        assert_eq!(
            lower_effort(Effort::Max, anthropic, "claude-opus-4-6", None, &q),
            Some(Effort::XHigh)
        );
        assert_eq!(
            lower_effort(Effort::Low, anthropic, "claude-opus-4-6", None, &q),
            None
        );
        assert_eq!(
            lower_effort(Effort::Low, anthropic, "claude-haiku-4-5", None, &q),
            Some(Effort::Minimal)
        );
    }

    #[tokio::test]
    async fn arguments_with_a_second_value_after_them_still_run() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                raw_tool_call(
                    "call_1",
                    "read_file",
                    r#"{"path":"notes.txt"}{}"#,
                    "tool_calls",
                ),
                openai_text("read"),
            ],
        )
        .await;
        std::fs::write(s.cwd.join("notes.txt"), "hello from notes").unwrap();
        s.prompt("read").await;
        let (output, ok) = s.tool_finished().await;
        assert!(ok && output.contains("hello from notes"), "{output}");
        assert_eq!(s.turn_complete().await, None);
        let messages = s.body(1)["messages"].as_array().unwrap().clone();
        assert_eq!(
            messages[2]["tool_calls"][0]["function"]["arguments"],
            r#"{"path":"notes.txt"}"#
        );
        s.finish().await;
    }

    #[tokio::test]
    async fn arguments_that_arent_json_never_become_a_command() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                raw_tool_call("call_1", "bash", "touch owned}", "tool_calls"),
                openai_text("sorry"),
            ],
        )
        .await;
        s.prompt("go").await;
        let (output, ok) = s.tool_finished().await;
        assert!(!ok && output.contains("aren't valid JSON"), "{output}");
        assert_eq!(s.turn_complete().await, None);
        assert!(!s.cwd.join("owned").exists());
        s.finish().await;
    }

    #[tokio::test]
    async fn a_missing_field_is_named_and_nothing_is_written() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                raw_tool_call(
                    "call_1",
                    "write_file",
                    r#"{"path":"keep.txt"}"#,
                    "tool_calls",
                ),
                raw_tool_call(
                    "call_2",
                    "edit_file",
                    r#"{"path":"keep.txt","old_str":"precious"}"#,
                    "tool_calls",
                ),
                openai_text("ok"),
            ],
        )
        .await;
        std::fs::write(s.cwd.join("keep.txt"), "precious").unwrap();
        s.prompt("go").await;
        let (output, ok) = s.tool_finished().await;
        assert!(!ok && output.contains("missing content"), "{output}");
        let (output, ok) = s.tool_finished().await;
        assert!(!ok && output.contains("missing new_str"), "{output}");
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(
            std::fs::read_to_string(s.cwd.join("keep.txt")).unwrap(),
            "precious"
        );
        s.finish().await;
    }

    #[tokio::test]
    async fn other_harnesses_names_for_tools_and_fields_work() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                raw_tool_call(
                    "call_1",
                    "Read",
                    r#"{"file_path":"notes.txt","start_line":"1"}"#,
                    "tool_calls",
                ),
                raw_tool_call("call_2", "launch_rocket", "{}", "tool_calls"),
                openai_text("done"),
            ],
        )
        .await;
        std::fs::write(s.cwd.join("notes.txt"), "hello from notes").unwrap();
        s.prompt("go").await;
        let (output, ok) = s.tool_finished().await;
        assert!(ok && output.contains("hello from notes"), "{output}");
        let (output, ok) = s.tool_finished().await;
        assert!(
            !ok && output.contains("does not exist") && output.contains("read_file"),
            "{output}"
        );
        assert_eq!(s.turn_complete().await, None);
        s.finish().await;
    }

    #[tokio::test]
    async fn a_call_written_as_text_runs() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                openai_text("Looking.\n<function=read_file><parameter=path>notes.txt</parameter></function>"),
                openai_text("done"),
            ],
        )
        .await;
        std::fs::write(s.cwd.join("notes.txt"), "hello from notes").unwrap();
        s.prompt("go").await;
        let (output, ok) = s.tool_finished().await;
        assert!(ok && output.contains("hello from notes"), "{output}");
        assert_eq!(s.turn_complete().await, None);
        let messages = s.body(1)["messages"].as_array().unwrap().clone();
        assert_eq!(messages[2]["content"], "Looking.");
        assert_tool_calls_answered(&messages);
        s.finish().await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_failed_command_says_its_exit_code() {
        let (_tx, commands) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        let run = |command: &'static str, kept: &mut VecDeque<Command>, shutdown: &mut bool| {
            let commands = commands.clone();
            let mut kept_here = std::mem::take(kept);
            let mut shutdown_here = *shutdown;
            async move {
                let out = run_bash_command(
                    &LocalExecutor,
                    command,
                    Path::new("."),
                    None,
                    &mut BackgroundGroups::default(),
                    &commands,
                    &mut kept_here,
                    &mut shutdown_here,
                )
                .await
                .unwrap();
                out
            }
        };
        let (out, ok) = run("exit 3", &mut kept, &mut shutdown).await;
        assert!(!ok);
        assert_eq!(out, "[exit code 3]");
        let (out, ok) = run("echo hi; false", &mut kept, &mut shutdown).await;
        assert!(!ok);
        assert_eq!(out, "hi\n[exit code 1]");
        let (out, ok) = run("true", &mut kept, &mut shutdown).await;
        assert!(ok);
        assert_eq!(out, "(Command finished with no output)");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn long_output_keeps_its_end_and_saves_the_whole() {
        let (_tx, commands) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        let (out, ok) = run_bash_command(
            &LocalExecutor,
            "seq 1 40000; echo 'error: the real failure' >&2; exit 1",
            Path::new("."),
            None,
            &mut BackgroundGroups::default(),
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap();
        assert!(!ok);
        assert!(out.starts_with("1\n2\n"), "{}", &out[..20]);
        assert!(
            out.contains("error: the real failure\n[exit code 1]"),
            "{}",
            &out[out.len() - 200..]
        );
        let path = out
            .split("All of it is in ")
            .nth(1)
            .and_then(|r| r.split(": read_file").next())
            .expect("a path");
        let saved = std::fs::read_to_string(path).unwrap();
        assert!(saved.contains("\n20000\n"));
        std::fs::remove_file(path).unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn something_left_running_doesnt_hold_the_answer() {
        let started = Instant::now();
        let ran = LocalExecutor
            .exec("sleep 30 & echo started", Path::new("."), None)
            .await
            .unwrap();
        assert!(ran.success());
        assert_eq!(ran.stdout, "started\n");
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn commands_get_the_login_path_and_bash() {
        let ran = LocalExecutor
            .exec(
                "echo \"$PATH\"; echo \"${BASH_VERSION:+bash}\"",
                Path::new("."),
                None,
            )
            .await
            .unwrap();
        let mut lines = ran.stdout.lines();
        assert_eq!(lines.next(), Some(trek_core::detect::login_path()));
        assert_eq!(lines.next(), Some("bash"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_model_can_start_something_in_the_background_and_set_a_timeout() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                openai_tool_call(
                    "call_1",
                    "bash",
                    json!({ "command": "echo from-background; sleep 30", "background": true }),
                ),
                openai_tool_call(
                    "call_2",
                    "bash",
                    json!({ "command": "sleep 30", "timeout_s": 1 }),
                ),
                openai_text("ok"),
            ],
        )
        .await;
        s.prompt("go").await;
        let (output, ok) = s.tool_finished().await;
        assert!(ok && output.contains("process group"), "{output}");
        let log = output
            .split("output goes to ")
            .nth(1)
            .and_then(|r| r.split(": read it").next())
            .expect("a log path")
            .to_string();
        let (output, ok) = s.tool_finished().await;
        assert!(
            !ok && output.contains("timed out after 1 seconds"),
            "{output}"
        );
        assert_eq!(s.turn_complete().await, None);
        assert!(
            std::fs::read_to_string(&log)
                .unwrap()
                .contains("from-background")
        );
        let group: i32 = s.body(1)["messages"][3]["content"]
            .as_str()
            .and_then(|o| o.split("process group ").nth(1))
            .and_then(|r| r.split('.').next())
            .and_then(|g| g.parse().ok())
            .expect("a group");
        s.finish().await;
        // Ended with the session. Signalled, they can take a moment to go (a zombie still
        // answers `kill` until it's reaped), so wait a little rather than look once.
        let started = Instant::now();
        while unsafe { libc::kill(-group, 0) } == 0 {
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "group {group} outlived the session"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let _ = std::fs::remove_file(&log);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn something_left_running_doesnt_hold_the_answer_in_git_bash() {
        if !executor::tests::git_bash_here() {
            return;
        }
        let started = Instant::now();
        // Held, to end the `sleep` after: on Windows the pipe's reader is a blocking thread, which
        // the test's runtime would otherwise wait 30 seconds on as it shuts down.
        let (ran, held) = LocalExecutor
            .exec_background("sleep 30 & echo started", Path::new("."), None)
            .await
            .unwrap();
        assert!(ran.success(), "{ran:?}");
        assert_eq!(ran.stdout, "started\n");
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
        drop(held);
    }

    /// The prompt tells the model it's on Windows and writing for Git Bash, with the branch asked
    /// through it, and stays in the budget `the_harness_prompt_stays_small` keeps.
    #[cfg(windows)]
    #[tokio::test]
    async fn the_prompt_says_windows_and_git_bash() {
        if !executor::tests::git_bash_here() {
            return;
        }
        let env = environment(&LocalExecutor, Path::new(".")).await;
        assert!(
            env.contains("\nOS: Windows\nShell: bash (Git Bash on Windows:"),
            "{env}"
        );
        assert!(env.contains("\nGit branch: "), "{env}");
        let prompt = system_prompt(
            Path::new(r"C:\Users\someone\project"),
            false,
            &env,
            None,
            None,
        );
        assert!(prompt.len() / 4 <= 300, "{}", prompt.len() / 4);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn commands_get_the_login_path_and_git_bash() {
        if !executor::tests::git_bash_here() {
            return;
        }
        let ran = LocalExecutor
            .exec(
                "cygpath -w -p \"$PATH\"; echo \"${BASH_VERSION:+bash}\"; command -v ls grep sed",
                Path::new("."),
                None,
            )
            .await
            .unwrap();
        let mut lines = ran.stdout.lines();
        // Git Bash puts its own tools first; after them, every folder of the login PATH, in its
        // order. Bash tidies a folder as it reads it (CI's PATH has `C:\\ghcup\bin`, a doubled
        // separator), and Git's own folders come back as its mounts (`…\Git\bin` is `/usr/bin`):
        // those are left out of the comparison.
        let path = lines.next().unwrap_or_default();
        let key = |p: &str| {
            let mut tidy = String::with_capacity(p.len());
            for c in p.chars().map(|c| if c == '/' { '\\' } else { c }) {
                if !(c == '\\' && tidy.ends_with('\\')) {
                    tidy.push(c);
                }
            }
            tidy.trim_end_matches('\\').to_lowercase()
        };
        let git = executor::git_bash()
            .and_then(|bash| bash.parent()?.parent())
            .map(|root| key(&root.to_string_lossy()))
            .expect("Git Bash is here");
        let found: Vec<String> = path.split(';').map(key).collect();
        let login: Vec<String> = trek_core::detect::login_path()
            .split(';')
            .filter(|p| !p.trim().is_empty())
            .map(key)
            .filter(|p| !p.starts_with(&git))
            .collect();
        assert!(!login.is_empty());
        let mut rest = found.iter();
        for folder in &login {
            assert!(
                rest.any(|f| f == folder),
                "{folder} isn't in bash's PATH after the folders before it: {found:?}"
            );
        }
        assert_eq!(lines.next(), Some("bash"));
        assert_eq!(
            lines.collect::<Vec<_>>(),
            ["/usr/bin/ls", "/usr/bin/grep", "/usr/bin/sed"]
        );
    }

    /// The Windows id a background command's log says, once it does.
    #[cfg(windows)]
    async fn pid_in(log: &str) -> u32 {
        for _ in 0..50 {
            let text = std::fs::read_to_string(log).unwrap_or_default();
            if let Some(pid) = text.lines().find_map(|l| l.trim().parse().ok()) {
                return pid;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("no pid in {log}");
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn the_model_can_start_something_in_the_background_and_set_a_timeout_in_git_bash() {
        if !executor::tests::git_bash_here() {
            return;
        }
        // The `sleep` is one of Git Bash's programs, which no Windows parent id leads to (see
        // `executor::Held`); it says its Windows id once it's running.
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                openai_tool_call(
                    "call_1",
                    "bash",
                    json!({ "command": "echo from-background; sleep 30 & sleep 1; cat /proc/$!/winpid; wait", "background": true }),
                ),
                openai_tool_call(
                    "call_2",
                    "bash",
                    json!({ "command": "sleep 30", "timeout_s": 1 }),
                ),
                openai_text("ok"),
            ],
        )
        .await;
        s.prompt("go").await;
        let (output, ok) = s.tool_finished().await;
        assert!(ok && output.contains("process group"), "{output}");
        assert!(output.contains("To stop it: kill -- -"), "{output}");
        let log = output
            .split("output goes to ")
            .nth(1)
            .and_then(|r| r.split(": read it").next())
            .expect("a log path")
            .to_string();
        let (output, ok) = s.tool_finished().await;
        assert!(
            !ok && output.contains("timed out after 1 seconds"),
            "{output}"
        );
        assert_eq!(s.turn_complete().await, None);
        let sleep = executor::tests::Watched::open(pid_in(&log).await);
        assert!(
            std::fs::read_to_string(&log)
                .unwrap()
                .contains("from-background")
        );
        s.finish().await;
        // Ended with the session.
        assert!(
            sleep.ends_within(Duration::from_secs(5)),
            "the background command outlived the session"
        );
        let _ = std::fs::remove_file(&log);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn the_way_the_model_is_told_to_stop_a_background_command_ends_all_of_it_in_git_bash() {
        if !executor::tests::git_bash_here() {
            return;
        }
        let (_tx, commands) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        let mut background = BackgroundGroups {
            groups: Vec::new(),
            held: Vec::new(),
            left: false,
            unnamed: false,
            declined: false,
            local: true,
        };
        // A Git Bash program run by a shell run by another, as `npm`'s script runs: Windows'
        // parent ids lead to neither, so `taskkill /T` would miss it.
        let (out, ok) = start_in_background(
            &LocalExecutor,
            "bash -c 'sleep 30 & sleep 1; cat /proc/$!/winpid; wait'",
            &std::env::temp_dir(),
            &mut background,
            &commands,
            &mut kept,
            &mut shutdown,
        )
        .await
        .unwrap();
        assert!(ok, "{out}");
        let log = out
            .split("output goes to ")
            .nth(1)
            .and_then(|r| r.split(": read it").next())
            .expect("a log path")
            .to_string();
        let sleep = executor::tests::Watched::open(pid_in(&log).await);
        let stop = out.split("To stop it: ").nth(1).expect("how to stop it");
        let ran = LocalExecutor
            .exec(stop, &std::env::temp_dir(), Some(Duration::from_secs(10)))
            .await
            .unwrap();
        assert!(ran.success(), "{stop}: {ran:?}");
        assert!(
            sleep.ends_within(Duration::from_secs(5)),
            "{stop} left it running"
        );
        drop(background);
        let _ = std::fs::remove_file(&log);
    }

    #[tokio::test]
    async fn read_file_pages_through_a_long_file_and_lists_a_folder() {
        let (_tx, commands) = async_channel::unbounded();
        let (mut kept, mut shutdown) = (VecDeque::new(), false);
        let dir = std::env::temp_dir().join(format!("trek_read_{}", next_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let body: String = (1..=3000).map(|i| format!("line {i}\n")).collect();
        std::fs::write(dir.join("long.txt"), body).unwrap();
        std::fs::write(dir.join("wide.txt"), "x".repeat(10_000)).unwrap();
        let mut waiting = Waiting {
            commands: &commands,
            kept: &mut kept,
            shutdown: &mut shutdown,
        };
        let (out, ok) = run_read_file(&LocalExecutor, "long.txt", None, None, &dir, &mut waiting)
            .await
            .unwrap();
        assert!(ok);
        assert!(
            out.contains("2000 | line 2000"),
            "{}",
            &out[out.len() - 200..]
        );
        assert!(!out.contains("2001 | line"));
        assert!(
            out.contains("Showing lines 1-2000 of 3000"),
            "{}",
            &out[out.len() - 200..]
        );
        assert!(out.contains("start_line 2001"));
        let (out, _) = run_read_file(
            &LocalExecutor,
            "long.txt",
            Some(2990),
            None,
            &dir,
            &mut waiting,
        )
        .await
        .unwrap();
        assert!(
            out.contains("3000 | line 3000") && out.contains("End of file: 3000 lines"),
            "{out}"
        );
        let (out, _) = run_read_file(&LocalExecutor, "wide.txt", None, None, &dir, &mut waiting)
            .await
            .unwrap();
        assert!(out.len() < READ_LINE + 200, "{}", out.len());
        assert!(out.contains("were cut"), "{out}");
        let (out, ok) = run_read_file(&LocalExecutor, ".", None, None, &dir, &mut waiting)
            .await
            .unwrap();
        assert!(
            ok && out.contains("long.txt") && out.contains("It holds"),
            "{out}"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn edits_forgive_what_models_get_wrong_and_say_so() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                openai_tool_call(
                    "call_1",
                    "edit_file",
                    json!({ "path": "a.rs", "old_str": "let a = 1;", "new_str": "let a = 2;" }),
                ),
                openai_tool_call(
                    "call_2",
                    "edit_file",
                    json!({ "path": "a.rs", "old_str": "nope", "new_str": "x" }),
                ),
                openai_tool_call(
                    "call_3",
                    "edit_file",
                    json!({ "path": "b.txt", "old_str": "x", "new_str": "y", "replace_all": true }),
                ),
                openai_text("ok"),
            ],
        )
        .await;
        std::fs::write(s.cwd.join("a.rs"), "fn f() {\n    let a = 1;   \n}\n").unwrap();
        std::fs::write(s.cwd.join("b.txt"), "x x\n").unwrap();
        s.prompt("go").await;
        let (output, ok) = s.tool_finished().await;
        assert!(ok, "{output}");
        assert!(
            output.contains("let a = 2;") && output.contains("|"),
            "{output}"
        );
        let (output, ok) = s.tool_finished().await;
        assert!(!ok && output.contains("not found"), "{output}");
        let (output, ok) = s.tool_finished().await;
        assert!(ok && output.contains("2 places"), "{output}");
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(
            std::fs::read_to_string(s.cwd.join("b.txt")).unwrap(),
            "y y\n"
        );
        s.finish().await;
    }

    #[tokio::test]
    async fn search_tools_work_read_only_and_writes_arent_on_offer() {
        let s = TestSession::start_configured(
            "ollama",
            HandHolding::Auto,
            vec![
                openai_tool_call("call_1", "grep", json!({ "pattern": "needle" })),
                openai_tool_call("call_2", "glob", json!({ "pattern": "*.txt" })),
                openai_tool_call("call_3", "list_dir", json!({})),
                openai_tool_call("call_4", "bash", json!({ "command": "ls" })),
                openai_tool_call("call_5", "bash", json!({ "command": "touch nope" })),
                openai_text("found it"),
            ],
            DirectOptions::default(),
            |c| c.read_only = true,
        )
        .await;
        std::fs::write(s.cwd.join("notes.txt"), "a needle here\n").unwrap();
        s.prompt("find it").await;
        let (output, ok) = s.tool_finished().await;
        assert!(
            ok && output.contains("notes.txt:1:a needle here"),
            "{output}"
        );
        let (output, ok) = s.tool_finished().await;
        assert!(ok && output.contains("notes.txt"), "{output}");
        let (output, ok) = s.tool_finished().await;
        assert!(ok && output.contains("notes.txt"), "{output}");
        let (output, ok) = s.tool_finished().await;
        assert!(ok && output.contains("notes.txt"), "{output}");
        let (output, ok) = s.tool_finished().await;
        assert!(!ok && output.contains("read-only"), "{output}");
        assert_eq!(s.turn_complete().await, None);
        assert!(!s.cwd.join("nope").exists());
        let names = tool_names(&s.body(0));
        assert!(names.contains(&"grep".to_string()));
        assert!(
            !names.contains(&"write_file".to_string()) && !names.contains(&"edit_file".to_string())
        );
        s.finish().await;
    }

    /// A new empty folder for one test.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "trek_test_{name}_{}_{}",
            std::process::id(),
            trek_core::store::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn echo_cant_evaluate_what_it_prints() {
        // Reproduced on macOS's bash 3.2: the arithmetic runs `touch pwn`, with no `$(` in the line.
        for command in [
            "echo ${d:=$} ${a:=x[${d}\\(touch pwn\\)]} $[a]",
            "echo ${b@P}",
            "echo $[1+1]",
            "echo $'\\x41'",
        ] {
            assert!(!is_safe_command(command), "{command}");
            assert!(!is_read_only_command(command), "{command}");
        }
        assert!(is_safe_command("echo $HOME"));
        assert!(is_safe_command("echo $PATH and $_x"));
        assert!(is_safe_command("echo hello world"));
    }

    #[test]
    fn a_glob_cant_bring_in_a_flag() {
        // Beside a file the agent wrote called `--pre=sh`, `rg x *` runs `sh`.
        for command in [
            "rg x *",
            "rg x ?pre*",
            "find . -d*",
            "find *",
            "fd . [-]*",
            "git diff *",
            "grep -r x -*",
            "ls *",
        ] {
            assert!(!is_safe_command(command), "{command}");
        }
        for command in [
            "find . -name '*.rs' -type f",
            "find . -name \"*.rs\"",
            "ls src/*.rs",
            "rg x ./*",
            "grep -n foo '*'",
            "rg 'a.*b' src",
        ] {
            assert!(is_safe_command(command), "{command}");
        }
    }

    #[test]
    fn a_leading_glob_runs_where_no_name_could_become_a_flag() {
        let cwd = scratch("glob_dash");
        std::fs::write(cwd.join("a.rs"), "").unwrap();
        for command in ["ls *", "ls *.rs", "rg x *", "git diff *", "wc -l *.rs"] {
            assert!(is_safe_here(command, &cwd), "{command}");
            assert!(is_read_only_here(command, &cwd), "{command}");
        }
        // A name the agent could have written that the glob turns into a flag.
        std::fs::write(cwd.join("--pre=sh"), "").unwrap();
        for command in ["ls *", "rg x *", "git diff *", "rg x */a"] {
            assert!(!is_safe_here(command, &cwd), "{command}");
            assert!(!is_read_only_here(command, &cwd), "{command}");
        }
        // A pattern starting with `-` is a flag whatever the folder holds.
        std::fs::remove_file(cwd.join("--pre=sh")).unwrap();
        assert!(!is_safe_here("find . -d*", &cwd));
        assert!(is_safe_here("ls src/*.rs", &cwd));
        let _ = std::fs::remove_dir_all(&cwd);
    }

    #[test]
    fn a_glob_into_the_users_keys_asks() {
        let home = trek_core::paths::home();
        let cwd = home.join("trek-no-such-project").join("sub");
        // Each expands into `~/.netrc`, `~/.ssh/id_rsa`, `~/.aws/credentials`…, which the word
        // as written isn't under.
        for command in [
            "cat ~/.*",
            "cat ~/.ss?/id_rsa",
            "cat ~/.[a-z]*/credentials",
            "cat ~/.*/*",
            "cat ../../.ssh/*",
            "cat ../../.*",
            "grep -r token ~/.config/*",
            "head ~other/.ssh/*",
        ] {
            assert!(is_safe_command(command), "{command}: fine as a line");
            assert!(!is_safe_here(command, &cwd), "{command}");
        }
        // Every user's folder, from the one that holds them (`/Users`, `/home`).
        let users = home.parent().unwrap().display().to_string();
        assert!(!is_safe_here(&format!("cat {users}/*/.ssh/id_rsa"), &cwd));
        // A folder that holds a private place is one: a search from it goes in.
        assert!(private_path(&home.join(".config")));
        assert!(private_path(&home.join("Library")));
        assert!(!private_path(
            &home.join(".config").join("nvim").join("init.lua")
        ));
        assert!(!is_safe_here("grep -r token ~/.config", &cwd));
        assert!(is_safe_here("cat src/*.rs", &cwd));
        assert!(is_safe_here("cat ~/.config/nvim/init.lua", &cwd));
        // Printing a path reads nothing.
        for command in ["echo ~", "echo ~/.ssh", "which ls", "pwd"] {
            assert!(is_safe_here(command, &cwd), "{command}");
        }
        assert_eq!(glob_root("~/.ss?/id_rsa"), "~");
        assert_eq!(glob_root("../../.ssh/*"), "../../.ssh");
        assert_eq!(glob_root("*.rs"), "");
        assert_eq!(glob_root("/*"), "/");
        assert_eq!(glob_root("src/main.rs"), "src/main.rs");
    }

    #[test]
    fn abbreviated_flags_are_the_flags() {
        for command in [
            "git branch --unset",
            "git branch --edit-desc",
            "git branch --del main",
            "git log --ext",
            "git diff --textcon",
            "git diff --outp=x.rs",
            "tail --fol x",
            "fd --exe rm",
        ] {
            assert!(!is_safe_command(command), "{command}");
        }
        assert!(is_safe_command("git log --oneline"));
        assert!(is_safe_command("git diff --stat"));
        assert!(is_safe_command("git branch --show-current"));
        assert!(is_safe_command("git branch -a --list"));
    }

    #[test]
    fn the_words_of_a_line_are_the_shells() {
        let w = shell_words(r#"a 'b c' "d\"e" f\ g *x 'h*' "-*" -*"#);
        let texts: Vec<&str> = w.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(texts, ["a", "b c", "d\"e", "f g", "*x", "h*", "-*", "-*"]);
        let globs: Vec<bool> = w.iter().map(|w| w.glob).collect();
        assert_eq!(
            globs,
            [false, false, false, false, true, false, false, true]
        );
        assert!(w[4].glob_first);
    }

    #[test]
    fn a_safe_command_stays_out_of_the_users_keys() {
        let home = trek_core::paths::home();
        let cwd = home.join("some-project-that-isnt-there");
        for command in [
            "cat ~/.ssh/id_ed25519",
            "cat ~/.aws/credentials",
            "grep -r BEGIN ~",
            "ls ~",
            "rg --files /",
            "cat ../.netrc",
            "find ~other",
        ] {
            assert!(is_safe_command(command), "{command}: fine as a line");
            assert!(!is_safe_here(command, &cwd), "{command}");
            assert!(
                level_asks("bash", command, &cwd, HandHolding::Auto, &HashSet::new()).0,
                "{command}"
            );
        }
        let ssh = home.join(".ssh").join("id_rsa");
        assert!(!is_safe_here(&format!("cat {}", ssh.display()), &cwd));
        assert!(!is_safe_here(
            &format!("rg --file={} x", ssh.display()),
            &cwd
        ));
        assert!(is_safe_here("cat src/main.rs", &cwd));
        assert!(is_safe_here("rg -n 'fn main' src", &cwd));
        assert!(is_safe_here("git status", &cwd));
    }

    #[test]
    fn reads_of_keys_ask_below_full_access() {
        let home = trek_core::paths::home();
        let cwd = home.join("p");
        assert!(private_path(&home.join(".ssh").join("id_rsa")));
        assert!(private_path(
            &home.join(".config").join("gh").join("hosts.yml")
        ));
        assert!(private_path(&home));
        assert!(!private_path(&cwd.join("src").join("main.rs")));
        for level in [
            HandHolding::Supervised,
            HandHolding::AutoAcceptEdits,
            HandHolding::Auto,
        ] {
            assert!(level_asks("read", "~/.ssh/id_rsa", &cwd, level, &HashSet::new()).0);
        }
        assert!(!level_asks("read", "/x", &cwd, HandHolding::FullAccess, &HashSet::new()).0);
        let allowed = HashSet::from(["read:/x".to_string()]);
        assert!(!level_asks("read", "/x", &cwd, HandHolding::Auto, &allowed).0);
    }

    #[test]
    fn git_never_reads_a_repository_the_agent_wrote() {
        let dir = scratch("agent_repo");
        let cwd = dir.join("work");
        std::fs::create_dir_all(cwd.join("objects")).unwrap();
        std::fs::create_dir_all(cwd.join("refs")).unwrap();
        assert!(
            is_safe_here("git status", &cwd),
            "no HEAD: not a repository"
        );
        // What `edit_permission` lets Auto write unasked, in a folder that isn't a repository.
        std::fs::write(cwd.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        assert!(
            !edit_permission(
                "write_file",
                HandHolding::Auto,
                "HEAD",
                &cwd,
                &HashSet::new()
            )
            .0
        );
        assert!(agent_made_repo(&cwd));
        assert!(!is_safe_here("git status", &cwd));
        assert!(!is_safe_here("git log", &cwd.join("sub")));
        assert!(
            level_asks(
                "bash",
                "git status",
                &cwd,
                HandHolding::Auto,
                &HashSet::new()
            )
            .0
        );
        assert!(is_safe_here("ls", &cwd), "only git reads it");
        // A real repository's `.git` is git's own, and found first.
        let repo = dir.join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        assert!(!agent_made_repo(&repo));
        assert!(!agent_made_repo(&repo.join(".git").join("..")));
    }

    #[test]
    fn git_folders_as_windows_names_them_ask() {
        let cwd = Path::new("/p");
        for path in [
            "/p/.git./config",
            "/p/.git /hooks/pre-commit",
            "/p/GIT~1/config",
            "/p/git~12/hooks/x",
            "/p/.git::$INDEX_ALLOCATION/config",
            "/p/sub/.GiT/config",
        ] {
            assert!(in_git_dir(Path::new(path), cwd), "{path}");
            assert!(
                edit_permission("write_file", HandHolding::Auto, path, cwd, &HashSet::new()).0,
                "{path}"
            );
        }
        for path in [
            "/p/.github/workflows/x.yml",
            "/p/git~x/a",
            "/p/.gitignore",
            "/p/git/x",
        ] {
            assert!(!in_git_dir(Path::new(path), cwd), "{path}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_into_git_folder_is_the_git_folder() {
        let cwd = scratch("git_link").canonicalize().unwrap();
        std::fs::create_dir_all(cwd.join(".git").join("hooks")).unwrap();
        std::os::unix::fs::symlink(cwd.join(".git"), cwd.join("g")).unwrap();
        assert!(in_git_dir(&cwd.join("g").join("config"), &cwd));
        assert!(
            edit_permission(
                "write_file",
                HandHolding::Auto,
                "g/hooks/pre-commit",
                &cwd,
                &HashSet::new()
            )
            .0
        );
        assert!(!in_git_dir(&cwd.join("src").join("a.rs"), &cwd));
    }

    #[test]
    fn shell_expansion_cant_smuggle_a_flag_past_the_check() {
        for command in [
            "find . ${x:--delete}",
            "find . {-delete,}",
            "git diff ${x:---output=a.rs}",
            "cat $HOME/.ssh/id_rsa",
        ] {
            assert!(!is_safe_command(command), "{command}");
            assert!(!is_read_only_command(command), "{command}");
        }
        assert!(is_safe_command("echo $HOME"));
        assert!(is_safe_command("find . -name a.rs"));
    }

    #[tokio::test]
    async fn the_fourth_cut_off_in_a_row_leaves_the_history_valid() {
        let cut = || {
            raw_tool_call(
                "c",
                "write_file",
                r#"{"path":"big.txt","content":"half of"#,
                "length",
            )
        };
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![cut(), cut(), cut(), cut(), openai_text("next one works")],
        )
        .await;
        s.prompt("write it").await;
        let error = s.turn_complete().await.unwrap();
        assert!(error.contains("output limit"), "{error}");
        // The session goes on: what's in history is something a provider can read.
        s.prompt("smaller then").await;
        assert_eq!(s.turn_complete().await, None);
        let messages = s.body(4)["messages"].as_array().unwrap().clone();
        assert_tool_calls_answered(&messages);
        s.finish().await;
    }

    #[tokio::test]
    async fn a_conversation_the_provider_refuses_goes_on_fresh_once() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                openai_tool_call("c1", "bash", json!({ "command": "echo hi" })),
                (
                    400,
                    "{\"error\":{\"message\":\"messages.3: image too large\"}}".into(),
                ),
                openai_text("carried on"),
                openai_text("and the next"),
            ],
        )
        .await;
        s.prompt("go").await;
        let notice = s
            .until(|e| match e {
                AgentEvent::Notice(text) => Some(text.clone()),
                _ => None,
            })
            .await;
        assert!(notice.contains("refused the conversation"), "{notice}");
        assert_eq!(s.turn_complete().await, None);
        let fresh = s.body(2);
        assert!(
            fresh["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains("<fresh-context>")
        );
        s.prompt("more").await;
        assert_eq!(s.turn_complete().await, None);
        s.finish().await;
    }

    #[test]
    fn invalid_names_dont_go_back_in_history() {
        let tools = tool_defs(false, true, false);
        let mut calls = vec![
            AccumulatedToolCall {
                id: "1".into(),
                name: "repo_browser.print_tree".into(),
                arguments: "{}".into(),
            },
            AccumulatedToolCall {
                id: "2".into(),
                name: "".into(),
                arguments: "{}".into(),
            },
        ];
        let problems = prepare_calls(&mut calls, &tools, false);
        assert_eq!(calls[0].name, "repo_browser_print_tree");
        assert_eq!(calls[1].name, "unknown_tool");
        assert!(
            problems[0]
                .as_ref()
                .unwrap()
                .contains("repo_browser.print_tree")
        );
        assert!(problems[1].as_ref().unwrap().contains("no name"));
    }

    #[test]
    fn only_usable_images_go_to_a_provider_and_old_ones_go_away() {
        let (usable, left_out) = usable_images(vec![
            ("image/png".into(), "aGk=".into()),
            ("image/svg+xml".into(), "aGk=".into()),
            ("image/png".into(), "x".repeat(MAX_TOOL_IMAGE + 1)),
        ]);
        assert_eq!(usable.len(), 1);
        assert_eq!(left_out, 2);
        let message = tool_images_message(Wire::OpenAiChat, usable, left_out);
        assert_eq!(message["content"][1]["type"], "image_url");
        assert!(
            message["content"][2]["text"]
                .as_str()
                .unwrap()
                .contains("2 more")
        );
        let mut history = vec![
            message,
            json!({ "role": "user", "content": [{ "type": "text", "text": "mine" }, { "type": "image_url", "image_url": { "url": "x" } }] }),
        ];
        forget_old_tool_images(&mut history);
        assert!(history[0]["content"].as_str().unwrap().contains("removed"));
        assert!(
            history[1]["content"].is_array(),
            "the user's own picture stays"
        );
    }

    #[test]
    fn what_one_model_refused_is_forgotten_for_the_next() {
        let mut quirks = Quirks {
            no_tools: true,
            no_reasoning: true,
            afford: Some(100),
            ..Quirks::default()
        };
        quirks.seen_ids.insert("a".into());
        quirks.forget_model();
        assert!(!quirks.no_tools && !quirks.no_reasoning);
        assert_eq!(quirks.afford, Some(100));
        assert!(quirks.seen_ids.contains("a"));
    }

    #[test]
    fn a_complaint_about_tool_choice_leaves_the_tools() {
        let mut quirks = Quirks::default();
        let mut body = json!({ "tools": [1], "tool_choice": "none", "messages": [] });
        assert!(quirks.adapt(400, "tool_choice is not supported by this model", &mut body));
        assert!(body.get("tool_choice").is_none());
        assert!(body.get("tools").is_some());
        assert!(!quirks.no_tools);
    }

    #[test]
    fn a_provider_that_refuses_its_own_reasoning_stops_getting_it() {
        let mut quirks = Quirks::default();
        let mut body = json!({
            "reasoning_effort": "high",
            "messages": [{ "role": "assistant", "reasoning_content": "x", "tool_calls": [] }]
        });
        let message = "reasoning_content is not allowed here";
        assert!(quirks.adapt(400, message, &mut body));
        assert!(body.get("reasoning_effort").is_none());
        assert!(body["messages"][0].get("reasoning_content").is_some());
        assert!(quirks.adapt(400, message, &mut body));
        assert!(body["messages"][0].get("reasoning_content").is_none());
        assert!(quirks.no_reasoning_echo);
        assert!(!quirks.adapt(400, message, &mut body));
    }

    #[tokio::test]
    async fn arguments_sent_as_an_object_are_read() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                (
                    200,
                    format!(
                        "data: {}\n\ndata: [DONE]\n\n",
                        json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 0, "id": "c", "function": { "name": "read_file", "arguments": { "path": "notes.txt" } } }] }, "finish_reason": "tool_calls" }] })
                    ),
                ),
                openai_text("ok"),
            ],
        )
        .await;
        std::fs::write(s.cwd.join("notes.txt"), "hello from notes").unwrap();
        s.prompt("go").await;
        let (output, ok) = s.tool_finished().await;
        assert!(ok && output.contains("hello from notes"), "{output}");
        assert_eq!(s.turn_complete().await, None);
        s.finish().await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn reading_something_that_isnt_a_file_says_so_and_doesnt_hang() {
        let e = LocalExecutor
            .read(Path::new("/dev/zero"))
            .await
            .unwrap_err();
        assert!(e.to_string().contains("regular file"), "{e}");
        assert!(
            LocalExecutor
                .read(Path::new("/definitely/not/here"))
                .await
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn read_only_commands_exclude_builds_and_follows() {
        assert!(is_read_only_command("git status"));
        assert!(is_read_only_command("ls -la"));
        assert!(!is_read_only_command("cargo check"));
        assert!(!is_read_only_command("rm x"));
        assert!(!is_safe_command("cargo test"));
        assert!(!is_safe_command("tail -f log"));
        assert!(is_safe_command("tail -n 5 log"));
    }

    #[tokio::test]
    async fn the_same_call_again_and_again_is_warned_about_then_stopped() {
        let mut script: Vec<(u16, String)> = (0..LoopGuard::STOP_AT)
            .map(|i| {
                openai_tool_call(
                    &format!("call_{i}"),
                    "read_file",
                    json!({ "path": "notes.txt" }),
                )
            })
            .collect();
        script.push(openai_text("I was stuck on notes.txt."));
        let s = TestSession::start("ollama", HandHolding::FullAccess, script).await;
        std::fs::write(s.cwd.join("notes.txt"), "same").unwrap();
        s.prompt("go").await;
        let notice = s
            .until(|e| match e {
                AgentEvent::Notice(text) => Some(text.clone()),
                _ => None,
            })
            .await;
        assert!(notice.contains("same calls"), "{notice}");
        assert_eq!(s.turn_complete().await, None);
        let bodies = s.bodies.lock().unwrap().len();
        assert_eq!(bodies, LoopGuard::STOP_AT + 1);
        let messages = s.body(bodies - 1)["messages"].as_array().unwrap().clone();
        assert_tool_calls_answered(&messages);
        let tool_outputs: Vec<&str> = messages
            .iter()
            .filter(|m| m["role"] == "tool")
            .filter_map(|m| m["content"].as_str())
            .collect();
        assert!(!tool_outputs[0].contains("same call"));
        assert!(tool_outputs[LoopGuard::WARN_AT - 1].contains("same call 4 times"));
        assert_eq!(s.body(bodies - 1)["tool_choice"], "none");
        s.finish().await;
    }

    #[tokio::test]
    async fn a_servers_tools_are_reached_through_two_small_tools() {
        let server = crate::McpServer::stdio(
            "fake",
            trek_test_fixtures::bin("fake-mcp").display().to_string(),
            vec!["tools".into()],
            vec![],
        );
        let s = TestSession::start_configured(
            "anthropic",
            HandHolding::FullAccess,
            vec![
                (200, anthropic_tool("t1", "mcp_list", json!({ "server": "fake" }))),
                (200, anthropic_tool("t2", "mcp_call", json!({ "server": "fake", "tool": "echo", "arguments": { "text": "hello" } }))),
                // By its own name, as Trek's notes say to call `watch_video`.
                (200, anthropic_tool("t3", "picture", json!({}))),
                (200, ANTHROPIC_TEXT.to_string()),
            ],
            DirectOptions::default(),
            |c| c.mcp_servers = vec![server],
        )
        .await;
        s.prompt("go").await;
        let (output, ok) = s.tool_finished().await;
        assert!(ok && output.contains("echo"), "{output}");
        let (output, ok) = s.tool_finished().await;
        assert!(ok && output == "hello", "{output}");
        let (output, ok) = s.tool_finished().await;
        assert!(ok && output.contains("[image]"), "{output}");
        assert_eq!(s.turn_complete().await, None);
        let body = s.body(0);
        let names: Vec<&str> = body["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(
            names.contains(&"mcp_list") && names.contains(&"mcp_call"),
            "{names:?}"
        );
        assert!(!names.contains(&"echo"), "{names:?}");
        assert!(
            body["system"][0]["text"]
                .as_str()
                .unwrap()
                .contains("MCP servers: fake")
        );
        // The picture went to the model.
        let last = s.body(3);
        let messages = last["messages"].as_array().unwrap();
        let parts = messages.last().unwrap()["content"].as_array().unwrap();
        assert_eq!(parts[1]["type"], "image");
        s.finish().await;
    }

    #[tokio::test]
    async fn read_only_sessions_only_run_tools_that_say_they_only_read() {
        let server = crate::McpServer::stdio(
            "fake",
            trek_test_fixtures::bin("fake-mcp").display().to_string(),
            vec!["ok".into()],
            vec![],
        );
        let s = TestSession::start_configured(
            "ollama",
            HandHolding::Auto,
            vec![
                openai_tool_call(
                    "c1",
                    "mcp_call",
                    json!({ "server": "fake", "tool": "echo", "arguments": { "text": "x" } }),
                ),
                openai_tool_call(
                    "c2",
                    "mcp_call",
                    json!({ "server": "fake", "tool": "get_time" }),
                ),
                openai_text("ok"),
            ],
            DirectOptions::default(),
            |c| {
                c.read_only = true;
                c.mcp_servers = vec![server];
            },
        )
        .await;
        s.prompt("go").await;
        let (output, ok) = s.tool_finished().await;
        assert!(!ok && output.contains("read-only"), "{output}");
        let (output, ok) = s.tool_finished().await;
        assert!(ok, "{output}");
        assert_eq!(s.turn_complete().await, None);
        s.finish().await;
    }

    /// Every request carries this, so what it costs is decided here. A weak model does worse with
    /// a long prompt and a long tool list: docs/PROMPT_BUDGET.md has what each piece is for.
    #[test]
    fn the_harness_prompt_stays_small() {
        let prompt = system_prompt(
            Path::new("/Users/someone/project"),
            false,
            "Today's date: 2026-11-05\nOS: macOS\nShell: bash\nGit branch: main",
            None,
            None,
        );
        let tools = serde_json::to_string(&tool_defs(false, true, false)).unwrap();
        let tokens = |text: &str| text.len() / 4;
        println!(
            "system {} tools {} mcp {}",
            tokens(&prompt),
            tokens(&tools),
            tokens(&serde_json::to_string(&mcp_tools()).unwrap())
        );
        assert!(tokens(&prompt) <= 300, "{}", tokens(&prompt));
        assert!(tokens(&tools) <= 900, "{}", tokens(&tools));
    }

    /// Two calls in one answer; the first is declined with a reply, the way the app sends it: that
    /// one's coming, the "no", then the words. The second doesn't run, nor does its card go up
    /// when the words are late; they reach the model next.
    #[tokio::test]
    async fn a_reply_that_declines_a_call_stops_the_rest_of_the_answer() {
        let two = {
            let calls = json!([
                { "index": 0, "id": "c1", "function": { "name": "bash", "arguments": "{\"command\":\"touch first\"}" } },
                { "index": 1, "id": "c2", "function": { "name": "bash", "arguments": "{\"command\":\"touch second\"}" } }
            ]);
            (
                200,
                format!(
                    "data: {}\n\ndata: [DONE]\n\n",
                    json!({ "choices": [{ "delta": { "tool_calls": calls }, "finish_reason": "tool_calls" }] })
                ),
            )
        };
        let s = TestSession::start(
            "ollama",
            HandHolding::Supervised,
            vec![two, openai_text("Understood.")],
        )
        .await;
        s.prompt("make two files").await;
        let request_id = s
            .until(|e| match e {
                AgentEvent::PermissionRequest { request_id, .. } => Some(request_id.clone()),
                _ => None,
            })
            .await;
        s.send(Command::Replying).await;
        s.send(Command::Respond {
            request_id,
            decision: Decision::Deny,
        })
        .await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(requests(&s), 1, "it waits for the words");
        s.prompt("no, don't make files").await;
        let (first, _) = s.tool_finished().await;
        assert!(first.contains("denied"), "{first}");
        assert_eq!(s.turn_complete().await, None);
        assert!(!s.cwd.join("second").exists());
        let messages = s.body(1)["messages"].as_array().unwrap().clone();
        assert_tool_calls_answered(&messages);
        let second = messages
            .iter()
            .find(|m| m["tool_call_id"] == "c2")
            .and_then(|m| m["content"].as_str())
            .unwrap();
        assert!(second.contains("declined the call before it"), "{second}");
        assert_eq!(messages.last().unwrap()["content"], "no, don't make files");
        s.finish().await;
    }

    #[tokio::test]
    async fn a_compact_whose_notes_fail_leaves_the_conversation_as_it_was() {
        let s = TestSession::start_configured(
            "openrouter",
            HandHolding::FullAccess,
            vec![
                openai_text("Hello."),
                (400, "{\"error\":{\"message\":\"out of credit\"}}".into()),
                openai_text("Still here."),
            ],
            DirectOptions {
                context_window: Some(40_000),
                ..Default::default()
            },
            |_| {},
        )
        .await;
        s.prompt("hi").await;
        assert_eq!(s.turn_complete().await, None);
        s.prompt("/compact").await;
        let error = s.turn_complete().await.unwrap();
        assert!(
            error.contains("Couldn't compact") && error.contains("as it was"),
            "{error}"
        );
        s.prompt("next").await;
        assert_eq!(s.turn_complete().await, None);
        let messages = s.body(2)["messages"].as_array().unwrap().clone();
        assert_eq!(user_texts(&messages), ["hi", "next"]);
        s.finish().await;
    }

    #[tokio::test]
    async fn at_auto_a_tool_on_someone_elses_server_that_may_change_things_asks() {
        let server = crate::McpServer::stdio(
            "fake",
            trek_test_fixtures::bin("fake-mcp").display().to_string(),
            vec!["ok".into()],
            vec![],
        );
        let s = TestSession::start_configured(
            "ollama",
            HandHolding::Auto,
            vec![
                openai_tool_call(
                    "c1",
                    "mcp_call",
                    json!({ "server": "fake", "tool": "get_time" }),
                ),
                openai_tool_call(
                    "c2",
                    "mcp_call",
                    json!({ "server": "fake", "tool": "echo", "arguments": { "text": "x" } }),
                ),
                openai_text("ok"),
            ],
            DirectOptions::default(),
            |c| c.mcp_servers = vec![server],
        )
        .await;
        s.prompt("go").await;
        // A tool that says it only reads: unasked.
        let (_, ok) = s.tool_finished().await;
        assert!(ok);
        // One that doesn't: asked.
        let request_id = s
            .until(|e| match e {
                AgentEvent::PermissionRequest {
                    request_id, detail, ..
                } => {
                    assert!(detail.contains("fake echo"), "{detail}");
                    Some(request_id.clone())
                }
                _ => None,
            })
            .await;
        s.send(Command::Respond {
            request_id,
            decision: Decision::Allow,
        })
        .await;
        let (output, ok) = s.tool_finished().await;
        assert!(ok && output == "x", "{output}");
        assert_eq!(s.turn_complete().await, None);
        assert!(crate::asks_for_itself("trek-browser"));
        assert!(!crate::asks_for_itself("fake"));
        s.finish().await;
    }

    #[test]
    fn calls_that_vary_arent_a_loop() {
        let mut guard = LoopGuard::default();
        assert_eq!(guard.record("bash", "a", "x"), 1);
        assert_eq!(guard.record("bash", "a", "x"), 2);
        assert_eq!(guard.record("bash", "a", "y"), 1, "a new result");
        assert_eq!(guard.record("bash", "b", "x"), 1, "new arguments");
    }

    #[tokio::test]
    async fn a_promise_with_no_call_is_nudged_once() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                openai_tool_call("call_1", "bash", json!({ "command": "echo hi" })),
                openai_text("Now let me fix the failing test:"),
                openai_tool_call("call_2", "bash", json!({ "command": "echo fixed" })),
                openai_text("All done. Let me know if you want more."),
            ],
        )
        .await;
        s.prompt("go").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(s.bodies.lock().unwrap().len(), 4);
        let messages = s.body(2)["messages"].as_array().unwrap().clone();
        assert_eq!(messages.last().unwrap()["content"], NUDGE_PROMPT);
        s.finish().await;
    }

    /// The last message of request `n`, when it's the note about missing files.
    fn asked_note(s: &TestSession, n: usize) -> Option<String> {
        let body = s.body(n);
        let last = body["messages"].as_array().unwrap().last().unwrap().clone();
        let text = last["content"].as_str()?.to_string();
        (last["role"] == "user" && text.starts_with("Before you finish, Trek checked"))
            .then_some(text)
    }

    fn requests(s: &TestSession) -> usize {
        s.bodies.lock().unwrap().len()
    }

    #[tokio::test]
    async fn a_file_asked_for_that_isnt_there_is_said_once_and_put_right() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                openai_tool_call(
                    "c1",
                    "write_file",
                    json!({ "path": "draft/sum.md", "content": "hi" }),
                ),
                openai_text("Done. The summary is in summary.md."),
                openai_tool_call(
                    "c2",
                    "write_file",
                    json!({ "path": "summary.md", "content": "hi" }),
                ),
                openai_text("It's in summary.md now."),
            ],
        )
        .await;
        s.prompt("Write a short summary to summary.md").await;
        let (notes, error) = s.notes_until_complete().await;
        assert_eq!(error, None);
        assert_eq!(
            notes,
            [
                "The model said it was done, but summary.md isn't there yet, so it was asked to check."
            ]
        );
        assert_eq!(requests(&s), 4);
        let note = asked_note(&s, 2).expect("the note is the last message");
        assert!(note.contains("- summary.md isn't there"), "{note}");
        s.finish().await;
    }

    /// One note for an answer, whatever comes of it; the next message starts over.
    #[tokio::test]
    async fn a_file_still_missing_after_the_note_ends_the_answer() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                openai_text("Done."),
                openai_text("All done."),
                openai_text("You're welcome."),
            ],
        )
        .await;
        s.prompt("Create notes.md").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(requests(&s), 2);
        s.prompt("thanks").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(requests(&s), 3);
        assert_eq!(asked_note(&s, 2), None);
        s.finish().await;
    }

    #[tokio::test]
    async fn an_empty_file_is_said_to_be_empty_and_one_thats_there_is_left_alone() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                openai_tool_call("c1", "bash", json!({ "command": "printf '' > notes.md" })),
                openai_text("Done."),
                openai_tool_call(
                    "c2",
                    "write_file",
                    json!({ "path": "notes.md", "content": "x" }),
                ),
                openai_text("Done."),
                openai_text("Nothing to do."),
            ],
        )
        .await;
        s.prompt("Create notes.md").await;
        assert_eq!(s.turn_complete().await, None);
        assert!(
            asked_note(&s, 2)
                .unwrap()
                .contains("- notes.md is there, but it's empty")
        );
        s.prompt("Create notes.md with a line in it").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(requests(&s), 5);
        s.finish().await;
    }

    /// Reading only or planning, with the model asking something back, or with the user having
    /// said no, a missing file is no surprise.
    #[tokio::test]
    async fn no_file_is_asked_after_where_none_could_be_made() {
        for (read_only, plan, said) in [
            (true, false, "Done."),
            (false, true, "Done."),
            (false, false, "What should go in it?"),
            (false, false, "I couldn't write it."),
        ] {
            let s = TestSession::start_configured(
                "ollama",
                HandHolding::FullAccess,
                vec![openai_text(said)],
                DirectOptions::default(),
                |c| (c.read_only, c.plan) = (read_only, plan),
            )
            .await;
            s.prompt("Create notes.md").await;
            assert_eq!(s.turn_complete().await, None, "{said}");
            assert_eq!(requests(&s), 1, "{read_only} {plan} {said}");
            s.finish().await;
        }
    }

    #[tokio::test]
    async fn a_write_the_user_declined_isnt_asked_for_again() {
        let s = TestSession::start(
            "ollama",
            HandHolding::Supervised,
            vec![
                openai_tool_call(
                    "c1",
                    "write_file",
                    json!({ "path": "notes.md", "content": "x" }),
                ),
                openai_text("Understood."),
            ],
        )
        .await;
        s.prompt("Create notes.md").await;
        let request_id = s
            .until(|e| match e {
                AgentEvent::PermissionRequest { request_id, .. } => Some(request_id.clone()),
                _ => None,
            })
            .await;
        s.send(Command::Respond {
            request_id,
            decision: Decision::Deny,
        })
        .await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(requests(&s), 2);
        s.finish().await;
    }

    /// Nor once the answer is stopped and picked up again.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_declined_write_isnt_asked_for_after_a_stop_either() {
        let write = json!({ "path": "notes.md", "content": "x" });
        let s = TestSession::start(
            "ollama",
            HandHolding::Supervised,
            vec![
                openai_tool_call("c1", "write_file", write),
                openai_tool_call("c2", "bash", json!({ "command": "sleep 30" })),
                openai_text("Done."),
            ],
        )
        .await;
        s.prompt("Create notes.md").await;
        for decision in [Decision::Deny, Decision::Allow] {
            let request_id = s
                .until(|e| match e {
                    AgentEvent::PermissionRequest { request_id, .. } => Some(request_id.clone()),
                    _ => None,
                })
                .await;
            s.send(Command::Respond {
                request_id,
                decision,
            })
            .await;
        }
        s.send(Command::Interrupt).await;
        assert_eq!(s.turn_complete().await.as_deref(), Some("Interrupted"));
        s.prompt("continue").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(requests(&s), 3);
        s.finish().await;
    }

    /// A script's write they declined counts as declined, whatever the script says of it.
    #[tokio::test]
    async fn a_scripts_declined_write_isnt_asked_for_again() {
        let code = "try { await write('notes.md', 'x') } catch { print('ok') }";
        let s = TestSession::start_with(
            "ollama",
            HandHolding::Supervised,
            vec![
                openai_tool_call("c1", "script", json!({ "code": code })),
                openai_text("Understood."),
            ],
            DirectOptions::default(),
            true,
        )
        .await;
        s.prompt("Create notes.md").await;
        let request_id = s
            .until(|e| match e {
                AgentEvent::PermissionRequest { request_id, .. } => Some(request_id.clone()),
                _ => None,
            })
            .await;
        s.send(Command::Respond {
            request_id,
            decision: Decision::Deny,
        })
        .await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(requests(&s), 2);
        s.finish().await;
    }

    /// While something left running may yet write the file, nothing is said; once it has ended,
    /// the next answer is checked again.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_check_waits_for_what_still_runs_and_no_longer() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                openai_tool_call(
                    "c1",
                    "bash",
                    json!({ "command": "while [ ! -e stop ]; do sleep 0.1; done", "background": true }),
                ),
                openai_text("It's being written."),
                openai_tool_call(
                    "c2",
                    "bash",
                    json!({ "command": "touch stop; sleep 1; echo ended" }),
                ),
                openai_text("Done."),
                openai_text("It isn't needed."),
            ],
        )
        .await;
        s.prompt("Create notes.md").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(requests(&s), 2);
        s.prompt("Create notes.md").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(requests(&s), 5);
        assert!(asked_note(&s, 4).is_some());
        s.finish().await;
    }

    #[test]
    fn a_waiting_message_or_plan_mode_comes_before_the_check() {
        let waiting = |c: Command| changes_the_request(&VecDeque::from([c]));
        assert!(waiting(Command::Prompt {
            text: "Don't create notes.md".into(),
            images: vec![],
        }));
        let modes = |plan| Command::SetModes {
            plan,
            fast: None,
            effort: Effort::High,
        };
        assert!(waiting(modes(true)));
        assert!(!waiting(modes(false)));
        assert!(!waiting(Command::SetHandHolding(HandHolding::FullAccess)));
        assert!(!changes_the_request(&VecDeque::new()));
    }

    /// Stopped, nothing is checked; "continue" picks the request up with the files it named.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_stopped_answer_is_checked_once_its_continued() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                openai_tool_call("c1", "bash", json!({ "command": "sleep 30" })),
                openai_text("Done."),
                openai_tool_call(
                    "c2",
                    "write_file",
                    json!({ "path": "notes.md", "content": "x" }),
                ),
                openai_text("Done now."),
            ],
        )
        .await;
        s.prompt("Create notes.md").await;
        s.until(|e| matches!(e, AgentEvent::ToolStarted { .. }).then_some(()))
            .await;
        s.send(Command::Interrupt).await;
        assert_eq!(s.turn_complete().await.as_deref(), Some("Interrupted"));
        assert_eq!(requests(&s), 1);
        s.prompt("continue").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(requests(&s), 4);
        assert!(asked_note(&s, 2).is_some());
        s.finish().await;
    }

    /// A Stop ends the work, whatever had been sent into the turn before it; the next message
    /// brings that along.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_stop_wins_over_a_message_sent_into_the_turn() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                openai_tool_call("c1", "bash", json!({ "command": "sleep 30" })),
                openai_text("Done."),
            ],
        )
        .await;
        s.prompt("Wait a while").await;
        s.until(|e| matches!(e, AgentEvent::ToolStarted { .. }).then_some(()))
            .await;
        s.prompt("Also the docs").await;
        s.send(Command::Interrupt).await;
        assert_eq!(s.turn_complete().await.as_deref(), Some("Interrupted"));
        assert_eq!(requests(&s), 1);
        s.prompt("Carry on").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(requests(&s), 2);
        let body = s.bodies.lock().unwrap()[1].to_string();
        let at = |t: &str| body.find(t).unwrap_or_else(|| panic!("{t} in {body}"));
        assert!(at("Also the docs") < at("Carry on"));
        s.finish().await;
    }

    /// What was sent before a Stop is kept whole for the next message: one that only looks like a
    /// command too, with a word about a picture that couldn't come along.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_stop_keeps_a_message_with_a_picture_and_says_what_was_left_out() {
        let s = TestSession::start(
            "ollama",
            HandHolding::FullAccess,
            vec![
                openai_tool_call("c1", "bash", json!({ "command": "sleep 30" })),
                openai_text("Done."),
            ],
        )
        .await;
        s.prompt("Wait a while").await;
        s.until(|e| matches!(e, AgentEvent::ToolStarted { .. }).then_some(()))
            .await;
        s.send(Command::Prompt {
            text: "/compact".into(),
            images: vec![s.cwd.join("gone.png")],
        })
        .await;
        s.send(Command::Interrupt).await;
        let left_out = s
            .until(|e| match e {
                AgentEvent::Notice(n) if n.starts_with("Image left out") => Some(true),
                AgentEvent::TurnComplete { .. } => Some(false),
                _ => None,
            })
            .await;
        assert!(left_out, "it says the picture didn't come along");
        assert_eq!(s.turn_complete().await.as_deref(), Some("Interrupted"));
        s.prompt("Carry on").await;
        assert_eq!(s.turn_complete().await, None);
        let messages = s.body(1)["messages"].as_array().unwrap().clone();
        assert_eq!(
            user_texts(&messages),
            ["Wait a while", "/compact\n\nCarry on"]
        );
        s.finish().await;
    }

    /// With no request left, the answer ends as it did rather than as one cut off.
    #[tokio::test]
    async fn the_check_never_goes_past_the_limit_of_rounds() {
        let s = TestSession::start_with(
            "ollama",
            HandHolding::FullAccess,
            vec![openai_text("Done.")],
            DirectOptions {
                max_turns: 1,
                ..DirectOptions::default()
            },
            false,
        )
        .await;
        s.prompt("Create notes.md").await;
        let (notes, error) = s.notes_until_complete().await;
        assert_eq!((notes.len(), error), (0, None));
        assert_eq!(requests(&s), 1);
        s.finish().await;
    }

    #[test]
    fn promises_are_told_from_endings() {
        assert!(announces_more("Let me check the file."));
        assert!(announces_more("Here's what's next:"));
        assert!(announces_more("Done with that.\n\nI'll now run the tests."));
        assert!(!announces_more("All done."));
        assert!(!announces_more("Let me know if you need anything."));
        assert!(!announces_more(""));
    }

    #[tokio::test]
    async fn openrouter_requests_say_what_they_need() {
        let s = TestSession::start_configured(
            "openrouter",
            HandHolding::FullAccess,
            vec![openai_text("hi")],
            DirectOptions {
                context_window: Some(100_000),
                ..Default::default()
            },
            |_| {},
        )
        .await;
        s.prompt("hello").await;
        assert_eq!(s.turn_complete().await, None);
        let body = s.body(0);
        assert_eq!(body["provider"]["require_parameters"], true);
        assert!(
            body["session_id"]
                .as_str()
                .is_some_and(|id| !id.is_empty() && id.len() <= 256)
        );
        // An output limit, so OpenRouter doesn't reserve the model's whole maximum.
        assert_eq!(body["max_tokens"], 32_000);
        assert_eq!(body["stream_options"]["include_usage"], true);
        assert!(body.get("temperature").is_none() && body.get("top_p").is_none());
        s.finish().await;
    }

    #[tokio::test]
    async fn the_session_id_stays_the_same_and_the_prefix_too() {
        let s = TestSession::start(
            "openrouter",
            HandHolding::FullAccess,
            vec![
                openai_tool_call("call_1", "bash", json!({ "command": "echo hi" })),
                openai_text("hi"),
            ],
        )
        .await;
        s.prompt("hello").await;
        assert_eq!(s.turn_complete().await, None);
        let (a, b) = (s.body(0), s.body(1));
        assert_eq!(a["session_id"], b["session_id"]);
        assert_eq!(a["messages"][0], b["messages"][0]);
        assert_eq!(a["tools"], b["tools"]);
        s.finish().await;
    }

    #[test]
    fn other_providers_get_a_limit_only_when_theirs_is_known() {
        let provider = |id: &'static str, local: bool| DirectProvider {
            id,
            name: "t",
            base_url: "",
            wire: Wire::OpenAiChat,
            env_key: None,
            local,
        };
        let known = ModelCaps {
            max_output: Some(8_192),
            ..Default::default()
        };
        assert_eq!(
            output_limit(&provider("groq", false), None, 100_000, 0, false),
            None
        );
        assert_eq!(
            output_limit(&provider("ollama", true), Some(&known), 100_000, 0, false),
            None
        );
        assert_eq!(
            output_limit(&provider("groq", false), Some(&known), 100_000, 0, false),
            Some(8_192)
        );
        // What's left of the window, and never so little that nothing can be said.
        assert_eq!(
            output_limit(&provider("openrouter", false), None, 100_000, 90_000, false),
            Some(8_976)
        );
        assert_eq!(
            output_limit(&provider("openrouter", false), None, 100_000, 99_900, false),
            Some(1_024)
        );
    }

    #[tokio::test]
    async fn too_little_credit_for_the_limit_lowers_the_limit() {
        let s = TestSession::start(
            "openrouter",
            HandHolding::FullAccess,
            vec![
                (402, "{\"error\":{\"message\":\"You requested up to 32000 tokens, but can only afford 18354\"}}".into()),
                openai_text("hi"),
                openai_text("again"),
            ],
        )
        .await;
        s.prompt("hello").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(s.body(1)["max_tokens"], 16_519);
        s.prompt("next").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(s.body(2)["max_tokens"], 16_519);
        s.finish().await;
    }

    #[tokio::test]
    async fn no_routes_for_the_request_drops_the_routing_rule() {
        let s = TestSession::start(
            "openrouter",
            HandHolding::FullAccess,
            vec![
                (404, "{\"error\":{\"message\":\"No endpoints found that can handle the requested parameters\"}}".into()),
                openai_text("hi"),
            ],
        )
        .await;
        s.prompt("hello").await;
        assert_eq!(s.turn_complete().await, None);
        assert!(s.body(1).get("provider").is_none());
        s.finish().await;
    }

    #[test]
    fn reasoning_levels_come_from_what_the_model_offers() {
        let offers = |efforts: &[&str]| ModelCaps {
            reasoning: Some(true),
            efforts: efforts.iter().map(|e| e.to_string()).collect(),
            ..Default::default()
        };
        let flash = offers(&["xhigh", "high", "none"]);
        let level = |e, c: &ModelCaps| reasoning_level(e, Some(c));
        assert_eq!(level(Effort::Low, &flash).as_deref(), Some("high"));
        assert_eq!(level(Effort::Max, &flash).as_deref(), Some("xhigh"));
        assert_eq!(level(Effort::Off, &flash).as_deref(), Some("none"));
        let cant_stop = offers(&["low", "high"]);
        assert_eq!(level(Effort::Off, &cant_stop), None);
        let none = ModelCaps {
            reasoning: Some(false),
            ..Default::default()
        };
        assert_eq!(level(Effort::High, &none), None);
        // Nothing known: the three everyone takes.
        assert_eq!(reasoning_level(Effort::Max, None).as_deref(), Some("high"));
        assert_eq!(reasoning_level(Effort::Off, None), None);
    }

    #[test]
    fn the_model_list_keeps_what_models_can_do_and_leaves_out_what_cant_use_tools() {
        let list = json!({ "data": [
            {
                "id": "deepseek/deepseek-v4-flash",
                "name": "DeepSeek V4 Flash",
                "context_length": 1_048_576,
                "supported_parameters": ["tools", "reasoning", "max_tokens"],
                "top_provider": { "max_completion_tokens": 131_072 },
                "architecture": { "input_modalities": ["text"] },
                "reasoning": { "supported_efforts": ["xhigh", "high", "none"] }
            },
            {
                "id": "vendor/vision",
                "supported_parameters": ["tools"],
                "architecture": { "input_modalities": ["text", "image"] }
            },
            {
                "id": "tencent/no-tools",
                "supported_parameters": ["max_tokens"]
            },
            { "id": "plain" }
        ]});
        let models = parse_direct_models(&list);
        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            ["deepseek/deepseek-v4-flash", "vendor/vision", "plain"]
        );
        let flash = models[0].caps.as_ref().unwrap();
        assert_eq!(flash.max_output, Some(131_072));
        assert_eq!(flash.tools, Some(true));
        assert_eq!(flash.reasoning, Some(true));
        assert_eq!(flash.images, Some(false));
        assert_eq!(flash.efforts, ["xhigh", "high", "none"]);
        let vision = models[1].caps.as_ref().unwrap();
        assert_eq!(vision.images, Some(true));
        assert_eq!(vision.reasoning, Some(false));
        assert_eq!(models[2].caps, None);
    }

    #[test]
    fn images_arent_sent_to_a_model_that_cant_see() {
        let blind = ModelCaps {
            images: Some(false),
            ..Default::default()
        };
        let path = PathBuf::from("/tmp/a.png");
        let (message, skipped) = user_message(
            Wire::OpenAiChat,
            "look",
            std::slice::from_ref(&path),
            Some(&blind),
        );
        assert_eq!(message["content"], "look");
        assert!(skipped[0].contains("can't see images"), "{skipped:?}");
    }

    /// A server that counts wrong: what it says is added up all the same.
    #[test]
    fn a_count_no_turn_could_use_is_kept_small_enough_to_add_up() {
        let most = u64::MAX;
        let details = json!({ "cached_tokens": 5, "cache_write_tokens": 1 });
        let usage = json!({ "prompt_tokens": most, "completion_tokens": most,
            "total_tokens": most, "prompt_tokens_details": details });
        let (mut t, _) = openai_usage(&json!({ "usage": usage })).unwrap();
        assert_eq!((t.cache_read, t.cache_write), (5, 1));
        assert_eq!(t.total(), 2 * t.output);
        t.add(&TokenUsage { input: most, ..t });
        assert_eq!(t.total(), most);
        let start = json!({ "type": "message_start", "message": { "usage": {
            "input_tokens": most, "cache_read_input_tokens": most } } });
        let (mut t, mut long) = (TokenUsage::default(), 0);
        anthropic_usage(&start, &mut t, &mut long);
        assert_eq!(t.total(), 2 * t.input);
    }

    /// A server that answers every request with the text put in `body`.
    async fn odd_server(body: std::sync::Arc<std::sync::Mutex<String>>) -> String {
        use tokio::io::AsyncWriteExt as _;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                read_request_head(&mut socket).await;
                let body = body.lock().unwrap().clone();
                let head =
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close";
                let answer = format!("{head}\r\nContent-Length: {}\r\n\r\n{body}", body.len());
                let _ = socket.write_all(answer.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        });
        url
    }

    /// Whatever a model's server sends, the turn ends with an answer or an error, and so does the
    /// next one, which sends that answer back (`TREK_ODD_SEED`, `TREK_ODD_SECONDS`: see
    /// crates/trek-app/tests/odd_texts.rs).
    #[tokio::test]
    async fn any_stream_ends_in_an_answer_or_an_error() {
        use trek_test_fixtures::odd::Odd;
        let openai = [
            json!({ "choices": [{ "delta": { "content": "one ", "reasoning_details": [
                { "type": "reasoning.text", "index": 0, "text": "a", "signature": "s" }, { "summary": "b" }] } }] }),
            json!({ "choices": [{ "delta": { "reasoning_content": "why", "content": [{ "type": "text", "text": "two" }] } }] }),
            json!({ "choices": [{ "delta": { "tool_calls": [
                { "index": 0, "id": "c1", "function": { "name": "read_file", "arguments": "{\"path\":" } },
                { "index": 1, "id": "c2", "function": { "name": "bash", "arguments": { "command": "ls" } } }] } }] }),
            json!({ "choices": [{ "delta": { "tool_calls": [{ "function": { "arguments": "\"a.rs\"}" } }] }, "finish_reason": "tool_calls" }] }),
            json!({ "choices": [], "usage": { "prompt_tokens": 9, "completion_tokens": 3, "cost": 0.5,
                "prompt_tokens_details": { "cached_tokens": 2, "cache_write_tokens": 1 } } }),
            json!({ "error": { "message": "busy", "code": 503, "metadata": { "raw": "later" } } }),
            json!({ "choices": [{ "message": { "content": "whole", "tool_calls": [
                { "id": "c", "function": { "name": "bash", "arguments": "{}" } }] }, "finish_reason": "stop" }] }),
        ];
        let anthropic = [
            json!({ "type": "message_start", "message": { "id": "m", "model": "m", "usage": { "input_tokens": 4, "cache_read_input_tokens": 1 } } }),
            json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "thinking", "thinking": "", "signature": "" } }),
            json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "thinking_delta", "thinking": "so" } }),
            json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "signature_delta", "signature": "s" } }),
            json!({ "type": "content_block_start", "index": 1, "content_block": { "type": "text", "text": "" } }),
            json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "text_delta", "text": "one" } }),
            json!({ "type": "content_block_start", "index": 2, "content_block": { "type": "tool_use", "id": "t", "name": "bash", "input": {} } }),
            json!({ "type": "content_block_delta", "index": 2, "delta": { "type": "input_json_delta", "partial_json": "{\"command\":\"ls\"}" } }),
            json!({ "type": "content_block_start", "index": 3, "content_block": { "type": "fallback", "from": { "model": "a" }, "to": { "model": "b" } } }),
            json!({ "type": "message_delta", "delta": { "stop_reason": "tool_use" }, "usage": { "output_tokens": 7 } }),
            json!({ "type": "message_stop" }),
            json!({ "type": "error", "error": { "type": "overloaded_error", "message": "busy" } }),
        ];
        let set = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
        let first = set("TREK_ODD_SEED").unwrap_or(1);
        let until = set("TREK_ODD_SECONDS").map(|s| Instant::now() + Duration::from_secs(s));
        let long = until.is_some();
        if long {
            // The panic's own message holds a piece of the text.
            std::panic::set_hook(Box::new(|_| {}));
        }
        let body = std::sync::Arc::<std::sync::Mutex<String>>::default();
        let url = odd_server(body.clone()).await;
        let (client, tools) = (reqwest::Client::new(), direct_tools());
        let (_tx, commands) = async_channel::unbounded();
        for seed in first.. {
            if until.map_or(seed >= first + 300, |t| Instant::now() >= t) {
                println!("{} model streams read", seed - first);
                break;
            }
            if let Some(folder) = std::env::var_os("TREK_ODD_AT") {
                std::fs::write(Path::new(&folder).join("model streams"), seed.to_string()).unwrap();
            }
            let mut odd = Odd::new(seed);
            let (wire, whole) = (odd.below(3), odd.below(8) == 0);
            let frames: &[Value] = if wire == 2 { &anthropic } else { &openai };
            let mut text = String::new();
            let mut at = 0;
            while at < frames.len() {
                // Most in order, some left out, some twice.
                let frame = if odd.below(4) == 0 {
                    odd.json(&frames[at])
                } else {
                    frames[at].clone()
                };
                match (whole, odd.below(12)) {
                    (true, _) => text = frame.to_string(),
                    (_, 0) => {}
                    (_, 1) => text += &format!("data: {frame}\r\n\r\ndata: {frame}\n\n"),
                    _ => text += &format!("data: {frame}\n\n"),
                }
                at += 1 + odd.below(5) / 4;
            }
            if odd.below(4) == 0 {
                text = odd.bent(
                    &text,
                    &[
                        "data: ", "\n\n", "\r\n\r\n", "[DONE]", "{", "}", "\"", "null",
                    ],
                );
            }
            body.lock().unwrap().clone_from(&text);
            let (client, url, tools, commands) =
                (client.clone(), url.clone(), tools.clone(), commands.clone());
            let turns = tokio::spawn(async move {
                let (events, _rx) = async_channel::unbounded();
                let (mut kept, mut shutdown) = (VecDeque::new(), false);
                let mut history = vec![json!({ "role": "user", "content": "go" })];
                let mut thread = Thread::default();
                for _ in 0..2 {
                    let answer = if wire == 2 {
                        anthropic_turn(
                            &client,
                            &url,
                            "key",
                            "m",
                            Effort::Off,
                            "sys",
                            &history,
                            &tools,
                            &mut thread,
                            &events,
                            &commands,
                            &mut kept,
                            &mut shutdown,
                        )
                        .await
                    } else {
                        // `local` reads a finished reply in one piece too.
                        let agent = AgentId::Direct(["openrouter", "local"][wire].into());
                        openai_turn(
                            &client,
                            &agent,
                            &url,
                            None,
                            wire == 1,
                            false,
                            "m",
                            Effort::Off,
                            "sys",
                            &history,
                            &tools,
                            &events,
                            &commands,
                            &mut kept,
                            &mut shutdown,
                        )
                        .await
                    };
                    let Ok(mut answer) = answer else { return };
                    prepare_calls(&mut answer.tool_calls, &tools, false);
                    history.push(match answer.content.take() {
                        Some(content) => json!({ "role": "assistant", "content": content }),
                        None => assistant_tool_message(&answer),
                    });
                }
            });
            if turns.await.is_err() {
                if long {
                    println!("model streams failed at TREK_ODD_SEED={seed}");
                    panic!();
                }
                panic!("model streams failed at TREK_ODD_SEED={seed}\n{text:?}");
            }
        }
    }

    #[test]
    fn a_part_of_reasoning_that_is_no_object_is_left_out() {
        let kept = json!({ "text": "a" });
        assert_eq!(
            merge_reasoning_details(vec![json!(5), kept.clone(), json!("b")]),
            [kept]
        );
    }

    #[test]
    fn reasoning_pieces_are_put_back_together() {
        let merged = merge_reasoning_details(vec![
            json!({ "type": "reasoning.text", "index": 0, "text": "one " }),
            json!({ "type": "reasoning.text", "index": 0, "text": "two", "signature": "sig" }),
            json!({ "type": "reasoning.encrypted", "index": 1, "data": "abc" }),
            json!({ "type": "reasoning.encrypted", "index": 1, "data": "def" }),
            json!({ "type": "reasoning.summary", "summary": "a" }),
            json!({ "type": "reasoning.summary", "summary": "b" }),
        ]);
        assert_eq!(
            merged,
            vec![
                json!({ "type": "reasoning.text", "index": 0, "text": "one two", "signature": "sig" }),
                json!({ "type": "reasoning.encrypted", "index": 1, "data": "abcdef" }),
                json!({ "type": "reasoning.summary", "summary": "ab" }),
            ]
        );
    }

    #[tokio::test]
    async fn plain_reasoning_goes_back_in_the_field_it_came_in() {
        let call = json!({ "index": 0, "id": "c1", "function": { "name": "bash", "arguments": "{\"command\":\"echo hi\"}" } });
        let s = TestSession::start(
            "deepseek",
            HandHolding::FullAccess,
            vec![
                (
                    200,
                    format!(
                        "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
                        json!({ "choices": [{ "delta": { "reasoning_content": "thinking" } }] }),
                        json!({ "choices": [{ "delta": { "tool_calls": [call] }, "finish_reason": "tool_calls" }] }),
                    ),
                ),
                openai_text("done"),
            ],
        )
        .await;
        s.prompt("go").await;
        assert_eq!(s.turn_complete().await, None);
        let messages = s.body(1)["messages"].as_array().unwrap().clone();
        assert_eq!(messages[2]["reasoning_content"], "thinking");
        s.finish().await;
    }

    #[test]
    fn deepseek_gets_reasoning_on_every_tool_call_and_empty_messages_go() {
        let provider = DirectProvider {
            id: "deepseek",
            name: "t",
            base_url: "",
            wire: Wire::OpenAiChat,
            env_key: None,
            local: false,
        };
        let agent = AgentId::Direct("deepseek".into());
        let client = reqwest::Client::new();
        let history = [
            json!({ "role": "user", "content": "a" }),
            json!({ "role": "assistant", "content": "  " }),
            json!({ "role": "user", "content": "b" }),
            json!({ "role": "assistant", "content": null, "tool_calls": [{ "id": "x", "type": "function", "function": { "name": "bash", "arguments": "{}" } }] }),
            json!({ "role": "tool", "tool_call_id": "x", "content": "out" }),
        ];
        let body = openai_body(
            &TurnRequest {
                client: &client,
                agent: &agent,
                provider: &provider,
                url: "",
                key: None,
                model: "deepseek-v4",
                effort: Effort::High,
                system: "sys",
                history: &history,
                tools: &[],
                no_tools: false,
                max_output: None,
                caps: None,
                session_id: "s",
            },
            &Quirks::default(),
        );
        let messages = body["messages"].as_array().unwrap();
        // Empty assistant message gone, and the two user messages made one.
        assert_eq!(messages[1]["content"], "a\n\nb");
        assert_eq!(messages[2]["reasoning_content"], " ");
        assert_eq!(messages.len(), 4);
    }

    #[test]
    fn breakpoints_are_only_for_models_that_use_them() {
        let provider = DirectProvider {
            id: "openrouter",
            name: "t",
            base_url: "",
            wire: Wire::OpenAiChat,
            env_key: None,
            local: false,
        };
        let agent = AgentId::Direct("openrouter".into());
        let client = reqwest::Client::new();
        let history = [json!({ "role": "user", "content": "hi" })];
        let body_for = |model: &'static str| {
            openai_body(
                &TurnRequest {
                    client: &client,
                    agent: &agent,
                    provider: &provider,
                    url: "",
                    key: None,
                    model,
                    effort: Effort::Off,
                    system: "sys",
                    history: &history,
                    tools: &[],
                    no_tools: false,
                    max_output: None,
                    caps: None,
                    session_id: "s",
                },
                &Quirks::default(),
            )
        };
        let claude = body_for("anthropic/claude-sonnet-5");
        assert_eq!(
            claude["messages"][0]["content"][0]["cache_control"]["type"],
            "ephemeral"
        );
        assert_eq!(
            claude["messages"][1]["content"][0]["cache_control"]["type"],
            "ephemeral"
        );
        let other = body_for("deepseek/deepseek-v4-flash");
        assert_eq!(other["messages"][0]["content"], "sys");
        assert_eq!(other["messages"][1]["content"], "hi");
    }

    #[tokio::test]
    async fn the_system_prompt_says_where_it_is_and_reads_the_projects_instructions() {
        let s =
            TestSession::start("ollama", HandHolding::FullAccess, vec![openai_text("hi")]).await;
        std::fs::write(s.cwd.join("AGENTS.md"), "Always use tabs.").unwrap();
        s.prompt("hello").await;
        assert_eq!(s.turn_complete().await, None);
        let system = s.body(0)["messages"][0]["content"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(
            system.contains("Today's date:") && system.contains("OS:"),
            "{system}"
        );
        assert!(system.contains("[exit code N]"), "{system}");
        // Read when the session starts, which here is before the file was written.
        s.finish().await;

        let dir = std::env::temp_dir().join(format!("trek_notes_{}", next_id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("AGENTS.md"), "Always use tabs.").unwrap();
        std::fs::write(dir.join("CLAUDE.md"), "Not this one.").unwrap();
        let notes = project_instructions(&LocalExecutor, &dir).await.unwrap();
        assert!(
            notes.contains("Always use tabs.") && !notes.contains("Not this one."),
            "{notes}"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn old_output_is_cut_down_before_the_context_fills() {
        let big = "x".repeat(60_000);
        let s = TestSession::start_configured(
            "ollama",
            HandHolding::FullAccess,
            vec![
                using(
                    100,
                    openai_tool_call(
                        "call_1",
                        "bash",
                        json!({ "command": format!("printf '%s' {big}") }),
                    ),
                ),
                using(
                    100,
                    openai_tool_call("call_2", "bash", json!({ "command": "echo two" })),
                ),
                openai_tool_call(
                    "call_3",
                    "bash",
                    json!({ "command": format!("printf '%s' {}", "y".repeat(40_000)) }),
                ),
                openai_tool_call("call_4", "bash", json!({ "command": "echo four" })),
                openai_text("done"),
            ],
            DirectOptions {
                context_window: Some(30_000),
                ..Default::default()
            },
            |_| {},
        )
        .await;
        s.prompt("go").await;
        assert_eq!(s.turn_complete().await, None);
        let last = s.bodies.lock().unwrap().len() - 1;
        let messages = s.body(last)["messages"].as_array().unwrap().clone();
        assert_tool_calls_answered(&messages);
        s.finish().await;
    }

    #[test]
    fn eliding_keeps_the_latest_and_doesnt_bother_for_little() {
        let long = "a ".repeat(20_000);
        let mut history = vec![
            json!({ "role": "user", "content": "go" }),
            json!({ "role": "tool", "tool_call_id": "1", "content": long }),
            json!({ "role": "user", "content": [{ "type": "tool_result", "tool_use_id": "2", "content": "b ".repeat(20_000) }] }),
            json!({ "role": "tool", "tool_call_id": "3", "content": "c ".repeat(10_000) }),
        ];
        assert!(elide_old_outputs(&mut history, 20_000, "m"));
        let first = history[1]["content"].as_str().unwrap();
        assert!(
            first.len() < 1_000 && first.contains("removed to save context"),
            "{first}"
        );
        let second = history[2]["content"][0]["content"].as_str().unwrap();
        assert!(second.len() < 1_000, "{}", second.len());
        assert_eq!(
            history[3]["content"].as_str().unwrap().len(),
            20_000,
            "the latest stays"
        );
        // Done again, there's nothing left worth changing the cache for.
        assert!(!elide_old_outputs(&mut history, 20_000, "m"));
    }

    #[test]
    fn eliding_leaves_reasoning_some_models_insist_on() {
        let with_reasoning = || {
            vec![
                json!({ "role": "user", "content": "a" }),
                json!({ "role": "assistant", "content": "x", "reasoning_details": [{ "type": "reasoning.text", "text": "r ".repeat(20_000) }] }),
                json!({ "role": "user", "content": "b" }),
            ]
        };
        let mut history = with_reasoning();
        assert!(elide_old_outputs(&mut history, 20_000, "vendor/some-model"));
        assert!(history[1].get("reasoning_details").is_none());
        let mut history = with_reasoning();
        elide_old_outputs(&mut history, 20_000, "deepseek/deepseek-v4-flash");
        assert!(history[1].get("reasoning_details").is_some());
    }

    #[test]
    fn what_signed_thinking_follows_is_never_cut_down() {
        let long = "a ".repeat(20_000);
        let result = |id: &str, text: &str| json!({ "role": "user", "content": [{ "type": "tool_result", "tool_use_id": id, "content": text }] });
        let call = |id: &str, thinking: Option<&str>| {
            let mut blocks =
                vec![json!({ "type": "tool_use", "id": id, "name": "bash", "input": {} })];
            match thinking {
                Some("redacted_thinking") => {
                    blocks.insert(0, json!({ "type": "redacted_thinking", "data": "d" }))
                }
                Some(_) => blocks.insert(
                    0,
                    json!({ "type": "thinking", "thinking": "t", "signature": "s" }),
                ),
                None => {}
            }
            json!({ "role": "assistant", "content": blocks })
        };
        for kind in ["thinking", "redacted_thinking"] {
            let mut history = vec![
                json!({ "role": "user", "content": "go" }),
                call("1", Some(kind)),
                result("1", &long),
                call("2", Some(kind)),
                result("2", &long),
                call("3", Some(kind)),
                result("3", &"c ".repeat(10_000)),
            ];
            let sent = history.clone();
            assert!(!elide_old_outputs(&mut history, 20_000, "claude-opus-5-5"));
            assert_eq!(history, sent, "{kind}");
        }
        // After the last of it, old output is still cut down.
        let mut history = vec![
            json!({ "role": "user", "content": "go" }),
            call("1", Some("thinking")),
            result("1", &long),
            call("2", None),
            result("2", &long),
            call("3", None),
            result("3", &"c ".repeat(10_000)),
        ];
        let signed = history[..2].to_vec();
        assert!(elide_old_outputs(&mut history, 20_000, "m"));
        assert_eq!(history[..2], signed[..]);
        for at in [2, 4] {
            let cut = history[at]["content"][0]["content"].as_str().unwrap();
            assert!(cut.contains("removed to save context"), "{cut}");
        }
        // So with pictures: those from before signed thinking stay.
        let pictures = || {
            tool_images_message(
                Wire::Anthropic,
                vec![("image/png".into(), "aGk=".into())],
                0,
            )
        };
        let mut history = vec![
            pictures(),
            call("1", Some("thinking")),
            result("1", "ok"),
            pictures(),
        ];
        forget_old_tool_images(&mut history);
        assert_eq!(history[0], pictures());
        assert!(history[3]["content"].as_str().unwrap().contains("removed"));
    }

    #[test]
    fn a_message_goes_out_in_the_same_form_wherever_it_sits() {
        let history = [
            json!({ "role": "user", "content": "hi" }),
            json!({ "role": "assistant", "content": [{ "type": "thinking", "thinking": "t", "signature": "s" }, { "type": "text", "text": "yes" }] }),
            json!({ "role": "user", "content": "more" }),
        ];
        let tools = direct_tools();
        let body = |n: usize| {
            anthropic_body(
                "claude-opus-5-5",
                Effort::High,
                "sys",
                &history[..n],
                &tools,
                &ThreadRequest::None,
                false,
            )
        };
        let (short, long) = (body(1), body(3));
        assert_eq!(
            without_breakpoints(&short["messages"][0]),
            without_breakpoints(&long["messages"][0])
        );
        assert_eq!(
            long["messages"][0]["content"],
            json!([{ "type": "text", "text": "hi" }])
        );
        assert_eq!(
            long["messages"][2]["content"][0]["cache_control"]["type"],
            "ephemeral"
        );
        assert_eq!(
            long["messages"][1], history[1],
            "an answer goes back as it came"
        );
    }

    #[test]
    fn switching_models_drops_the_last_ones_reasoning() {
        let mut history = vec![
            json!({ "role": "assistant", "content": null, "reasoning_details": [1], "reasoning_content": "x" }),
            json!({ "role": "assistant", "content": [{ "type": "thinking", "thinking": "t" }, { "type": "text", "text": "hi" }] }),
        ];
        strip_reasoning(&mut history);
        assert!(history[0].get("reasoning_details").is_none());
        assert!(history[0].get("reasoning_content").is_none());
        // Claude's goes back whole: the next model reads what it can of it.
        assert_eq!(history[1]["content"].as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_stop_keeps_the_message_and_what_was_said_of_the_answer() {
        // The stream starts, then stays open: only a Stop ends it.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let bodies = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let seen = bodies.clone();
        tokio::spawn(async move {
            let mut held = Vec::new();
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                let mut buf = [0u8; 65536];
                loop {
                    let n = tokio::io::AsyncReadExt::read(&mut socket, &mut buf)
                        .await
                        .unwrap();
                    request.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&request);
                    if let Some(at) = text.find("\r\n\r\n") {
                        let length: usize = text
                            .lines()
                            .find_map(|l| {
                                l.to_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse().unwrap())
                            })
                            .unwrap_or(0);
                        if request.len() >= at + 4 + length {
                            seen.lock().unwrap().push(text[at + 4..].to_string());
                            break;
                        }
                    }
                }
                let first = seen.lock().unwrap().len() == 1;
                let reply = if first {
                    "data: {\"choices\":[{\"delta\":{\"content\":\"So far \"}}]}\n\n".to_string()
                } else {
                    "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n".to_string()
                };
                let head = if first {
                    "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\r\n".to_string()
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                        reply.len()
                    )
                };
                tokio::io::AsyncWriteExt::write_all(
                    &mut socket,
                    format!("{head}{reply}").as_bytes(),
                )
                .await
                .unwrap();
                held.push(socket);
            }
        });
        let cwd = std::env::temp_dir().join(format!("trek_test_stop_{}", next_id()));
        std::fs::create_dir_all(&cwd).unwrap();
        let config = SessionConfig {
            agent: AgentId::Direct("ollama".into()),
            cwd: cwd.clone(),
            model: Some("m".into()),
            effort: Effort::Off,
            hand_holding: HandHolding::FullAccess,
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
        };
        let (tx, commands) = async_channel::unbounded();
        let (events, rx) = async_channel::unbounded();
        let provider = *direct_provider("ollama").unwrap();
        let url = format!("http://{addr}");
        let task = tokio::spawn(async move {
            session(
                config,
                &provider,
                &url,
                None,
                DirectOptions::default(),
                commands,
                events,
            )
            .await
        });
        tx.send(Command::Prompt {
            text: "first".into(),
            images: vec![],
        })
        .await
        .unwrap();
        loop {
            if matches!(rx.recv().await.unwrap(), AgentEvent::TextDelta(_)) {
                break;
            }
        }
        tx.send(Command::Interrupt).await.unwrap();
        loop {
            if let AgentEvent::TurnComplete { error } = rx.recv().await.unwrap() {
                assert_eq!(error.as_deref(), Some("Interrupted"));
                break;
            }
        }
        tx.send(Command::Prompt {
            text: "second".into(),
            images: vec![],
        })
        .await
        .unwrap();
        loop {
            if let AgentEvent::TurnComplete { error } = rx.recv().await.unwrap() {
                assert_eq!(error, None);
                break;
            }
        }
        let second: Value = serde_json::from_str(&bodies.lock().unwrap()[1]).unwrap();
        let messages = second["messages"].as_array().unwrap();
        assert_eq!(messages[1]["content"], "first");
        assert_eq!(messages[2]["role"], "assistant");
        assert_eq!(messages[2]["content"], "So far ");
        assert_eq!(messages[3]["content"], "second");
        tx.send(Command::Shutdown).await.unwrap();
        let _ = task.await;
        let _ = std::fs::remove_dir_all(cwd);
    }

    #[tokio::test]
    async fn compact_writes_notes_and_starts_fresh_with_nothing_more_to_answer() {
        let s = TestSession::start_configured(
            "openrouter",
            HandHolding::FullAccess,
            vec![
                openai_text("Hello."),
                openai_text("Notes: we said hello."),
                openai_text("Hello again."),
            ],
            DirectOptions {
                context_window: Some(40_000),
                ..Default::default()
            },
            |_| {},
        )
        .await;
        // Nothing to compact yet: no request, and it says so.
        s.prompt("/compact").await;
        assert_eq!(s.turn_complete().await, None);
        assert_eq!(s.bodies.lock().unwrap().len(), 0);
        s.prompt("hi").await;
        assert_eq!(s.turn_complete().await, None);
        s.prompt("/compact").await;
        let used = s
            .until(|e| match e {
                AgentEvent::Context { used, .. } => Some(*used),
                _ => None,
            })
            .await;
        assert!(used > 0);
        assert_eq!(s.turn_complete().await, None);
        let asked = s.body(1);
        assert_eq!(asked["tool_choice"], "none");
        // The next message goes alone, with the notes in the system prompt.
        s.prompt("next").await;
        assert_eq!(s.turn_complete().await, None);
        let fresh = s.body(2);
        let messages = fresh["messages"].as_array().unwrap();
        assert_eq!(user_texts(messages), ["next"]);
        let system = messages[0]["content"].as_str().unwrap();
        assert!(system.contains("Notes: we said hello."), "{system}");
        assert!(!system.contains("The request you're answering"), "{system}");
        s.finish().await;
    }

    #[tokio::test]
    async fn a_nearly_full_context_writes_notes_for_itself() {
        let s = TestSession::start_configured(
            "openrouter",
            HandHolding::FullAccess,
            vec![
                using(
                    38_000,
                    openai_tool_call("call_1", "bash", json!({ "command": "echo hi" })),
                ),
                using(38_200, openai_text("My notes: fixing the parser in a.rs.")),
                using(500, openai_text("Carried on.")),
            ],
            DirectOptions {
                context_window: Some(40_000),
                ..Default::default()
            },
            |_| {},
        )
        .await;
        s.prompt("do the work").await;
        assert_eq!(s.turn_complete().await, None);
        let asked = s.body(1);
        assert_eq!(asked["tool_choice"], "none");
        let asked_messages = asked["messages"].as_array().unwrap();
        assert_eq!(asked_messages.last().unwrap()["content"], SUMMARY_PROMPT);
        let fresh = s.body(2);
        let system = fresh["messages"][0]["content"].as_str().unwrap();
        assert!(
            system.contains("My notes: fixing the parser in a.rs."),
            "{system}"
        );
        assert_eq!(
            user_texts(fresh["messages"].as_array().unwrap()),
            [CONTINUE_MESSAGE]
        );
        s.finish().await;
    }
}
