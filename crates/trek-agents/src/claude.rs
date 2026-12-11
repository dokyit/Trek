//! Claude Code via the user's own `claude` binary (stream-json + stdio control protocol).
//! Trek never reads Claude credentials; the CLI handles its own login.

use crate::rules::Ruling;
use crate::{
    AgentEvent, BatchHandOff, Billing, Command, Decision, GroupChild, SessionConfig, StderrTail,
    Step, TaskEntry, clip, load_image, mcp_servers_json, plan_row, plan_title,
};
use anyhow::{Context as _, Result};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncWriteExt, BufReader};
use trek_core::permission_rules::PermissionRule;
use trek_core::{Effort, TokenUsage, UsageCost, detect};

fn tool_title(name: &str, input: &Value) -> (String, String) {
    let s = |k: &str| input[k].as_str().unwrap_or_default().to_string();
    match name {
        "Bash" => ("Run command".into(), s("command")),
        "Read" => ("Read".into(), s("file_path")),
        "Edit" | "MultiEdit" => ("Edit".into(), s("file_path")),
        "Write" => ("Write".into(), s("file_path")),
        "Grep" => ("Search".into(), s("pattern")),
        "Glob" => ("List files".into(), s("pattern")),
        "WebFetch" => ("Fetch".into(), s("url")),
        "WebSearch" => ("Search the web".into(), s("query")),
        // The whole query, not the call's JSON cut at 200: the row says which tools it loaded.
        "ToolSearch" => ("ToolSearch".into(), s("query")),
        "Agent" | "Task" => ("Subagent".into(), s("description")),
        "TodoWrite" => ("Update plan".into(), todo_detail(input)),
        "ExitPlanMode" => (
            "Plan".into(),
            plan_title(input["plan"].as_str().unwrap_or_default()),
        ),
        "AskUserQuestion" => (
            "Question".into(),
            input["questions"][0]["question"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
        ),
        "Monitor" => (
            "Monitor".into(),
            if input["description"].is_string() {
                s("description")
            } else {
                s("command")
            },
        ),
        other => (other.to_string(), clip(&input.to_string(), 200)),
    }
}

/// Lines an edit call will add and remove, from its input (refined by the result's patch).
fn edit_lines(name: &str, input: &Value) -> Option<(u32, u32)> {
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_string();
    match name {
        "Edit" => Some(crate::line_changes(
            &s(input, "old_string"),
            &s(input, "new_string"),
        )),
        "MultiEdit" => Some(input["edits"].as_array().into_iter().flatten().fold(
            (0, 0),
            |(a, r), e| {
                let (a2, r2) = crate::line_changes(&s(e, "old_string"), &s(e, "new_string"));
                (a + a2, r + r2)
            },
        )),
        "Write" => Some((
            input["content"]
                .as_str()
                .unwrap_or_default()
                .lines()
                .count() as u32,
            0,
        )),
        _ => None,
    }
}

/// Lines an edit's result says it added and removed: its `structuredPatch`, or a new file's
/// content. Stream-json calls the field `tool_use_result`; session files, `toolUseResult`.
fn result_lines(v: &Value) -> Option<(u32, u32)> {
    let r = if v["tool_use_result"].is_object() {
        &v["tool_use_result"]
    } else {
        &v["toolUseResult"]
    };
    if let Some(hunks) = r["structuredPatch"].as_array().filter(|h| !h.is_empty()) {
        let lines = hunks
            .iter()
            .flat_map(|h| h["lines"].as_array().into_iter().flatten())
            .filter_map(|l| l.as_str());
        return Some(lines.fold((0, 0), |(a, d), l| match l.chars().next() {
            Some('+') => (a + 1, d),
            Some('-') => (a, d + 1),
            _ => (a, d),
        }));
    }
    (r["type"] == "create").then(|| {
        (
            r["content"].as_str().unwrap_or_default().lines().count() as u32,
            0,
        )
    })
}

/// The step a TodoWrite call is on, like the plan rows of the other agents.
fn todo_detail(input: &Value) -> String {
    let steps: Vec<(String, Step)> = input["todos"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            let step = match t["status"].as_str() {
                Some("completed") => Step::Done,
                Some("in_progress") => Step::Active,
                _ => Step::Pending,
            };
            (
                t["activeForm"]
                    .as_str()
                    .filter(|_| step == Step::Active)
                    .or(t["content"].as_str())
                    .unwrap_or_default()
                    .to_string(),
                step,
            )
        })
        .collect();
    if steps.is_empty() {
        String::new()
    } else {
        plan_row(&steps).0
    }
}

/// Numbered control requests to the CLI.
struct Control {
    next_id: u64,
}

impl Control {
    fn request(&mut self, subtype: &str, extra: Value) -> Value {
        self.next_id += 1;
        let mut request = json!({ "subtype": subtype });
        if let (Some(r), Some(e)) = (request.as_object_mut(), extra.as_object()) {
            r.extend(e.clone());
        }
        json!({ "type": "control_request", "request_id": format!("trek-{}", self.next_id), "request": request })
    }
}

fn control_response(request_id: &str, response: Value) -> Value {
    json!({ "type": "control_response", "response": { "subtype": "success", "request_id": request_id, "response": response } })
}

/// What Claude is told when the user says no, per tool.
fn deny_message(tool: &str) -> &'static str {
    match tool {
        "ExitPlanMode" => {
            "The user isn't ready to approve this plan and wants to keep planning. Stay in plan mode, don't change anything yet, and ask what they'd like to change."
        }
        "AskUserQuestion" => {
            "The user skipped these questions. Carry on with your best judgment, or ask in plain words if you're truly stuck."
        }
        _ => "The user declined this action.",
    }
}

/// What of Claude's suggested permission updates "allow for the session" applies: for this
/// session only (Claude suggests `localSettings` for a command, which would write the rule into
/// the project's `.claude/settings.local.json` and outlive the thread, at any level), and no
/// change of mode past `mode`, the thread's own (the level is Trek's to set: `acceptEdits` from a
/// Supervised thread's "allow this command for the session" would have every edit after it go
/// ahead unasked with Trek still showing Supervised, `bypassPermissions` would be Full access).
fn session_suggestions(suggested: &Value, mode: &str) -> Vec<Value> {
    // Claude's modes, from the one that asks most.
    let rank = |m: &str| {
        ["default", "acceptEdits", "auto", "bypassPermissions"]
            .iter()
            .position(|x| *x == m)
    };
    let ceiling = rank(mode).unwrap_or(0);
    suggested
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| match s["type"].as_str() {
            Some("addRules") => true,
            Some("setMode") => s["mode"]
                .as_str()
                .and_then(rank)
                .is_some_and(|r| r <= ceiling.min(1)),
            _ => false,
        })
        .map(|s| {
            let mut s = s.clone();
            s["destination"] = json!("session");
            s
        })
        .collect()
}

/// Messages answering the permission prompt `request`. Approving a plan also leaves plan mode
/// for `mode` (the thread's own level): on its own, Claude would drop to "default".
fn respond(
    ctl: &mut Control,
    request_id: &str,
    request: &Value,
    decision: Decision,
    mode: &str,
) -> Vec<Value> {
    let tool = request["tool_name"].as_str().unwrap_or_default();
    let input = request["input"].clone();
    let response = match decision {
        Decision::Allow => json!({ "behavior": "allow", "updatedInput": input }),
        Decision::AllowForSession => {
            let mut ok = json!({ "behavior": "allow", "updatedInput": input });
            // Claude's own suggested rules (e.g. allow `gh issue list:*` in this
            // session); applying them stops the same prompt from coming back.
            let sug = session_suggestions(&request["permission_suggestions"], mode);
            if !sug.is_empty() {
                ok["updatedPermissions"] = Value::Array(sug);
            }
            ok
        }
        Decision::Deny => json!({ "behavior": "deny", "message": deny_message(tool) }),
    };
    let mut out = vec![control_response(request_id, response)];
    if tool == "ExitPlanMode" && decision != Decision::Deny {
        out.push(ctl.request("set_permission_mode", json!({ "mode": mode })));
    }
    out
}

/// Answers to an AskUserQuestion prompt: `(question, chosen labels or the user's own words)`.
fn answer(request_id: &str, request: &Value, answers: Vec<(String, String)>) -> Value {
    // AskUserQuestion reads its answers from the input it gets back. Indexing a non-object to
    // set a key panics, so anything else is replaced by an object.
    let mut input = request["input"].as_object().cloned().unwrap_or_default();
    input.insert(
        "answers".into(),
        Value::Object(
            answers
                .into_iter()
                .map(|(q, a)| (q, Value::String(a)))
                .collect(),
        ),
    );
    let input = Value::Object(input);
    control_response(
        request_id,
        json!({ "behavior": "allow", "updatedInput": input }),
    )
}

/// The hook's id on the control channel.
const RULES_HOOK: &str = "trek_rules";

/// What `initialize` says, so every tool call comes by the user's rules first. Claude Code runs a
/// `PreToolUse` hook at each of its permission modes, `bypassPermissions` and `acceptEdits`
/// included, where it would otherwise never ask (checked against 2.1.318 with a stand-in model).
/// It's there with no rules too: one added later applies to sessions already running.
fn rules_hook() -> Value {
    json!({ "hooks": { "PreToolUse": [{ "matcher": null, "hookCallbackIds": [RULES_HOOK] }] } })
}

/// The answer to a `hook_callback` (a tool call about to happen), and what the transcript should
/// say about it. Empty, the session carries on as if no hook had spoken. An ask comes back through
/// the permission prompt, as a card.
fn rules_hook_answer(
    v: &Value,
    list: &[PermissionRule],
    cwd: &Path,
    may_allow: bool,
) -> (Value, Option<String>) {
    let input = &v["request"]["input"];
    let tool = input["tool_name"].as_str().unwrap_or_default();
    let id = v["request_id"].as_str().unwrap_or_default();
    let decision = |decision: &str, why: &str| {
        json!({ "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": decision,
            "permissionDecisionReason": why,
        } })
    };
    if crate::rules::claude_needs_person(tool) {
        return (control_response(id, json!({})), None);
    }
    let call = crate::rules::claude_call(tool, &input["tool_input"]);
    match crate::rules::ruling(list, &[call], cwd, may_allow) {
        Ruling::Refuse { message, note } => {
            (control_response(id, decision("deny", &message)), Some(note))
        }
        Ruling::Ask => (
            control_response(
                id,
                decision("ask", "A permission rule in Trek asks about this."),
            ),
            None,
        ),
        Ruling::Allow => (
            control_response(
                id,
                decision("allow", "A permission rule in Trek allows this."),
            ),
            None,
        ),
        Ruling::Level => (control_response(id, json!({})), None),
    }
}

/// The rules' answer to a permission prompt, for a Claude Code that didn't run the hook (a version
/// before it, or the user's `disableAllHooks`). `None`: a person or the level decides.
fn rules_prompt_answer(
    v: &Value,
    list: &[PermissionRule],
    cwd: &Path,
    may_allow: bool,
) -> Option<(Value, Option<String>)> {
    let r = &v["request"];
    if v["type"] != "control_request" || r["subtype"] != "can_use_tool" {
        return None;
    }
    let tool = r["tool_name"].as_str().unwrap_or_default();
    if crate::rules::claude_needs_person(tool) {
        return None;
    }
    let id = v["request_id"].as_str().unwrap_or_default();
    let call = crate::rules::claude_call(tool, &r["input"]);
    match crate::rules::ruling(list, &[call], cwd, may_allow) {
        Ruling::Refuse { message, note } => Some((
            control_response(id, json!({ "behavior": "deny", "message": message })),
            Some(note),
        )),
        Ruling::Allow => Some((
            control_response(
                id,
                json!({ "behavior": "allow", "updatedInput": r["input"] }),
            ),
            None,
        )),
        Ruling::Ask | Ruling::Level => None,
    }
}

/// Whether a rule says to ask about this permission prompt.
fn rule_asks(v: &Value, list: &[PermissionRule], cwd: &Path) -> bool {
    let r = &v["request"];
    if v["type"] != "control_request" || r["subtype"] != "can_use_tool" {
        return false;
    }
    let call = crate::rules::claude_call(r["tool_name"].as_str().unwrap_or_default(), &r["input"]);
    crate::rules::ruling(list, &[call], cwd, false) == Ruling::Ask
}

/// The answer to a request to use one of Trek's orchestration tools (`trek-orchestrate`) or its
/// browser tools (`trek-browser`, which ask the user themselves where the thread's access level
/// says to): allowed.
fn trek_tool_allowed(v: &Value) -> Option<Value> {
    let r = &v["request"];
    let tool = r["tool_name"].as_str()?;
    let ours = v["type"] == "control_request"
        && r["subtype"] == "can_use_tool"
        && (tool.starts_with("mcp__trek-orchestrate__")
            || tool
                .strip_prefix("mcp__")
                .and_then(|t| t.strip_prefix(trek_ipc::browser::SERVER))
                .is_some_and(|t| t.starts_with("__")));
    ours.then(|| {
        control_response(
            v["request_id"].as_str().unwrap_or_default(),
            json!({ "behavior": "allow", "updatedInput": r["input"] }),
        )
    })
}

/// Claude's name for effort `e`; `None` leaves it to Claude.
fn effort_level(e: Effort) -> Option<&'static str> {
    (e != Effort::Off).then(|| {
        e.clamp_to(&[
            Effort::Low,
            Effort::Medium,
            Effort::High,
            Effort::XHigh,
            Effort::Max,
        ])
        .as_str()
    })
}

/// Requests putting a running session in plan mode, fast mode and effort `want`, from `had`
/// (each as `(plan, fast, effort)`); `mode` is the access level to go back to out of plan mode.
/// Plan mode is a permission mode, the others flag settings, all of which Claude takes mid-session.
fn modes_requests(
    ctl: &mut Control,
    had: (bool, bool, Effort),
    want: (bool, bool, Effort),
    mode: &str,
) -> Vec<Value> {
    let mut out = vec![];
    if had.0 != want.0 {
        out.push(ctl.request(
            "set_permission_mode",
            json!({ "mode": if want.0 { "plan" } else { mode } }),
        ));
    }
    let mut flags = serde_json::Map::new();
    if had.1 != want.1 {
        flags.insert(
            "fastMode".into(),
            if want.1 {
                Value::Bool(true)
            } else {
                Value::Null
            },
        );
    }
    if had.2 != want.2 {
        flags.insert(
            "effortLevel".into(),
            effort_level(want.2).map_or(Value::Null, |e| Value::String(e.into())),
        );
    }
    if !flags.is_empty() {
        out.push(ctl.request("apply_flag_settings", json!({ "settings": flags })));
    }
    out
}

/// What Claude Code is told it's being run by (`CLAUDE_CODE_ENTRYPOINT`), on every process Trek
/// starts. Left unset, a headless `claude -p` names itself `sdk-cli`, and Anthropic meters that
/// label at about 1.7x the interactive CLI's share of a plan's 5-hour window for the same tokens
/// (anthropics/claude-code#97074); a label of the client's own is metered as the CLI is. Set over
/// whatever Trek inherited: launched from inside another Claude Code or SDK session, the
/// environment already says `sdk-cli` or `sdk-ts`.
pub const ENTRYPOINT: &str = "trek";

/// Claude Code's built-in tools Trek leaves out unless Settings › Tools › "Claude Code's
/// workflows and wake-ups" is on (`SessionConfig::claude_extra_tools`). Each is something Trek
/// does its own way or can't show, and each went out in full with every request (about 3.7K
/// tokens together on Claude Code 2.1.325, 5.7K on 2.1.303; docs/PROMPT_BUDGET.md, "2026-11-14"):
/// - `Workflow`: multi-agent scripts, run only when the user asks for one. Trek's sub-agents and
///   threads (`delegate_task`, `start_thread`) do this where the user sees it, and a workflow's
///   progress view (`/workflows`) is the terminal's.
/// - `ScheduleWakeup`: `/loop` with no interval waking the session later. Trek ends an idle
///   session after 90 s (`trek_app::idle_sessions`), and its wake-ups with it.
/// - `EnterWorktree`, `ExitWorktree`: moving the session into a worktree of its own. A Trek
///   thread has its own worktree when asked, and its changes, checkpoints and links follow the
///   thread's folder, which these would leave behind.
/// - `ReportFindings`: a code review's findings for a host to draw as a card, which Trek doesn't;
///   without it the review writes them in its answer.
pub const LEFT_OUT_TOOLS: &[&str] = &[
    "Workflow",
    "ScheduleWakeup",
    "EnterWorktree",
    "ExitWorktree",
    "ReportFindings",
];

/// The variable that turns Claude Code's tool search on, off or to a threshold.
const TOOL_SEARCH_VAR: &str = "ENABLE_TOOL_SEARCH";

/// Variables that send Claude Code's requests somewhere other than Anthropic's own API, or turn
/// its betas off, as the process's environment or a settings file's `env` has them.
const OTHER_HOST_VARS: &[&str] = &[
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_BEDROCK_BASE_URL",
    "ANTHROPIC_VERTEX_BASE_URL",
    "ANTHROPIC_FOUNDRY_BASE_URL",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "CLAUDE_CODE_DISABLE_EXPERIMENTAL_BETAS",
];

/// Whether Trek sets `ENABLE_TOOL_SEARCH=true` for a session: when its requests go to
/// Anthropic's own API (no variable above, in the environment or in any of the `settings` file
/// texts Claude Code reads, names another host) and the user hasn't chosen a tool search mode.
///
/// Claude Code then sends Trek's MCP tools and its rarely used built-in ones as names, loading a
/// schema when the model searches for it, on every version and whatever the server's flags pick.
/// Left to itself it may send all of them in full: 2.1.303 did on ADEMark's machine (17.3K tokens
/// of built-in tools against 9.5K deferred), which for Trek adds its 64 MCP tools, about 10K
/// tokens more, to every request (docs/PROMPT_BUDGET.md, "2026-11-14"). Not for another host: a
/// gateway may not pass tool search's blocks through, and Claude Code leaves it off there.
pub(crate) fn forces_tool_search(
    var: &dyn Fn(&str) -> Option<String>,
    settings: &[String],
) -> bool {
    let settings: Vec<Value> = settings
        .iter()
        .filter_map(|text| serde_json::from_str(text).ok())
        .collect();
    let set = |name: &str| {
        let named = |value: &str| !value.trim().is_empty() && !anthropic_url(name, value);
        var(name).is_some_and(|v| named(&v))
            || settings.iter().any(|s| match &s["env"][name] {
                Value::Null => false,
                Value::String(v) => named(v),
                other => named(&other.to_string()),
            })
    };
    !set(TOOL_SEARCH_VAR) && !OTHER_HOST_VARS.iter().any(|name| set(name))
}

/// The variable that sets Claude Code's auto-compact window, in tokens: it compacts a little
/// below it (`crate::CLAUDE_COMPACT_RESERVE`), on a model whose own window is larger too, and
/// reports it as the window (`get_context_usage`'s `maxTokens`; checked against 2.1.335, where
/// 400000 on a 1M model answers `maxTokens` 400000 and `autoCompactThreshold` 367000). A
/// larger value than the model's window changes nothing.
pub(crate) const COMPACT_WINDOW_VAR: &str = "CLAUDE_CODE_AUTO_COMPACT_WINDOW";
/// The user's own ways to say where Claude Code compacts: the variable above and the
/// percentage one, in the environment or a settings file's `env`, and the `autoCompactWindow`
/// setting (top-level, or per model, where `/autocompact` saves it).
const COMPACT_VARS: &[&str] = &[COMPACT_WINDOW_VAR, "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE"];
const COMPACT_SETTING: &str = "autoCompactWindow";
/// The smallest window Claude Code takes; a smaller one it reads as this.
const COMPACT_WINDOW_MIN: u64 = 100_000;

/// Whether `v` has `key` anywhere in it.
fn has_key(v: &Value, key: &str) -> bool {
    match v {
        Value::Object(map) => map.iter().any(|(k, v)| k == key || has_key(v, key)),
        Value::Array(items) => items.iter().any(|v| has_key(v, key)),
        _ => false,
    }
}

/// What Trek sets `COMPACT_WINDOW_VAR` to for a session that's to compact near `at` tokens
/// (`SessionConfig::compact_claude_at`): nothing when that's off, or when the user chose for
/// themselves, in the environment (`var`) or in any of the `settings` file texts Claude Code
/// reads. Theirs wins untouched.
pub(crate) fn compact_window(
    at: Option<u64>,
    var: &dyn Fn(&str) -> Option<String>,
    settings: &[String],
) -> Option<String> {
    let at = at?;
    let settings: Vec<Value> = settings
        .iter()
        .filter_map(|text| serde_json::from_str(text).ok())
        .collect();
    let theirs = COMPACT_VARS.iter().any(|name| {
        var(name).is_some_and(|v| !v.trim().is_empty())
            || settings.iter().any(|s| !s["env"][*name].is_null())
    }) || settings.iter().any(|s| has_key(s, COMPACT_SETTING));
    (!theirs).then(|| at.max(COMPACT_WINDOW_MIN).to_string())
}

/// `compact_window` for a session in `cwd`, from this process's environment and the settings
/// files on disk: for Claude Code itself, and for an ACP agent, which may be built on it.
pub(crate) fn compact_window_for(cwd: &Path, at: Option<u64>) -> Option<String> {
    at?;
    let settings: Vec<String> = settings_files(cwd)
        .iter()
        .filter_map(|f| std::fs::read_to_string(f).ok())
        .collect();
    compact_window(at, &|name| std::env::var(name).ok(), &settings)
}

/// `ANTHROPIC_BASE_URL` set to Anthropic's own API, which is no other host.
fn anthropic_url(name: &str, value: &str) -> bool {
    name == "ANTHROPIC_BASE_URL"
        && value
            .trim()
            .trim_end_matches('/')
            .eq_ignore_ascii_case("https://api.anthropic.com")
}

/// The settings files whose `env` Claude Code applies to a session in `cwd`: the user's (the
/// account's folder, else `CLAUDE_CONFIG_DIR`, else `~/.claude`), the project's and its local
/// ones, and the machine's managed settings (each platform's place; only one exists).
fn settings_files(cwd: &Path) -> Vec<PathBuf> {
    let user = crate::account_dir("CLAUDE_CONFIG_DIR")
        .or_else(|| {
            std::env::var_os("CLAUDE_CONFIG_DIR")
                .map(PathBuf::from)
                .filter(|d| d.is_absolute())
        })
        .unwrap_or_else(|| trek_core::paths::home().join(".claude"));
    vec![
        user.join("settings.json"),
        cwd.join(".claude").join("settings.json"),
        cwd.join(".claude").join("settings.local.json"),
        "/Library/Application Support/ClaudeCode/managed-settings.json".into(),
        r"C:\Program Files\ClaudeCode\managed-settings.json".into(),
        r"C:\ProgramData\ClaudeCode\managed-settings.json".into(),
        "/etc/claude-code/managed-settings.json".into(),
    ]
}

/// The CLI's arguments for a session (MCP servers aside).
fn cli_args(config: &SessionConfig) -> Vec<String> {
    let mode = if config.plan {
        "plan"
    } else {
        config.hand_holding.claude_mode()
    };
    let mut args: Vec<String> = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        // Each message is echoed as Claude takes it in: see `Turns`.
        "--replay-user-messages",
        "--permission-prompt-tool",
        "stdio",
        "--permission-mode",
        mode,
        // Lets Trek switch a running session to Full access; it doesn't change the starting mode.
        "--allow-dangerously-skip-permissions",
    ]
    .map(String::from)
    .to_vec();
    let flag = |args: &mut Vec<String>, flag: &str, value: &str| {
        args.extend([flag.to_string(), value.to_string()])
    };
    if let Some(model) = &config.model {
        flag(&mut args, "--model", model);
    }
    if let Some(effort) = effort_level(config.effort) {
        flag(&mut args, "--effort", effort);
    }
    if let Some(id) = &config.resume {
        flag(&mut args, "--resume", id);
        // Keeps the conversation up to that message; what came after it is gone for the model.
        if let Some(at) = &config.resume_at {
            flag(&mut args, "--resume-session-at", at);
        }
        if config.fork {
            args.push("--fork-session".into());
        }
    }
    let mut settings = serde_json::Map::new();
    if config.fast.is_some() {
        settings.insert("fastMode".into(), json!(true));
    }
    // Denied tools stay denied whatever the user's allow rules say; asking to run anything else
    // still comes to Trek, which declines it for a session that only advises. A denied tool is
    // left out of the request too.
    let mut denied: Vec<&str> = vec![];
    if config.read_only {
        denied.extend(["Edit", "MultiEdit", "Write", "NotebookEdit"]);
        settings.insert("sandbox".into(), read_only_sandbox(config));
    }
    if !config.claude_extra_tools {
        denied.extend(LEFT_OUT_TOOLS);
    }
    // Handed Trek's computer use, the session lists no skill named `computer-use`: one another
    // agent app left in the user's folders sends the model to that app's CLI instead (and
    // Claude's own is for the desktop app's tools, which aren't here). For this session only;
    // the user's files and settings stay as they are.
    if crate::has_computer_use(&config.mcp_servers) {
        settings.insert("skillOverrides".into(), json!({ "computer-use": "off" }));
    }
    if !denied.is_empty() {
        flag(&mut args, "--disallowedTools", &denied.join(","));
    }
    if !settings.is_empty() {
        flag(
            &mut args,
            "--settings",
            &Value::Object(settings).to_string(),
        );
    }
    // Added to Claude Code's own system prompt, not in place of it, at every launch: a resumed
    // session hears it again without it piling up in the conversation.
    if let Some(notes) = config
        .instructions
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        flag(&mut args, "--append-system-prompt", notes);
    }
    for dir in config.read_dirs.iter().filter(|d| d.is_dir()) {
        flag(&mut args, "--add-dir", &dir.display().to_string());
    }
    // A bot's session has the servers Trek hands it and no others: not the claude.ai connectors
    // on the account (Gmail, Calendar…), the user's or the project's MCP config, nor a plugin's
    // (checked against Claude Code 2.1.341). See `CLAUDEAI_SERVERS_VAR` too.
    if config.only_given_servers() {
        args.push("--strict-mcp-config".into());
    }
    args
}

/// Claude Code's switch for the claude.ai connectors: off in a bot's session as well as
/// `--strict-mcp-config`, in case a version loads them in spite of it.
pub const CLAUDEAI_SERVERS_VAR: &str = "ENABLE_CLAUDEAI_MCP_SERVERS";

/// `--mcp-config` with no servers, for a bot's session that's handed none.
const NO_SERVERS: &str = r#"{"mcpServers":{}}"#;

/// `mcpServers` for `--mcp-config`, with a per-server `timeout` (ms) where a server's calls may
/// run long: it lifts both Claude Code's limit on one call and its idle limit (half an hour).
/// Along with a notice for each server that can't be handed to Claude Code (left out).
fn claude_mcp_servers(servers: &[crate::McpServer]) -> (Value, Vec<String>) {
    claude_mcp_servers_with(servers, mcp_servers_json(servers, BatchHandOff::CmdWrapper))
}

/// `claude_mcp_servers` on top of the servers' JSON as handed over (see `mcp_servers_json_with`).
fn claude_mcp_servers_with(
    servers: &[crate::McpServer],
    (mut out, left_out): (Value, Vec<String>),
) -> (Value, Vec<String>) {
    for s in servers {
        if let (Some(secs), Some(entry)) = (s.tool_timeout_secs, out.get_mut(&s.name)) {
            entry["timeout"] = json!(secs * 1000);
        }
    }
    (out, left_out)
}

/// A session to cut back that isn't on disk with that message (deleted, or the message is from
/// a session Claude Code no longer has) starts afresh instead, with the recap.
async fn check_resume_point(mut config: SessionConfig) -> (SessionConfig, Option<String>) {
    let (Some(id), Some(at)) = (config.resume.clone(), config.resume_at.clone()) else {
        return (config, None);
    };
    let found =
        tokio::task::spawn_blocking(move || trek_core::import::claude::has_message(&id, &at))
            .await
            .unwrap_or(false);
    if found {
        return (config, None);
    }
    tracing::warn!(
        "claude: session {:?} has no message {:?} to resume at; starting afresh",
        config.resume,
        config.resume_at
    );
    config.resume = None;
    config.resume_at = None;
    config.fork = false;
    let recap = config.recap.take();
    (config, recap)
}

/// The shell of a session that only advises, shut in Claude Code's own sandbox: the system
/// refuses its commands' writes to the folder it works in (and the ones it may read), whatever
/// they are. Turning the edit tools off isn't enough: a command the user's settings allow
/// (`npm run …`, `git commit`) runs without asking Trek, and a shell can write anything. With
/// no way round (`allowUnsandboxedCommands`), a repository's settings can't loosen it either.
fn read_only_sandbox(config: &SessionConfig) -> Value {
    let folders: Vec<String> = std::iter::once(&config.cwd)
        .chain(config.read_dirs.iter())
        .map(|d| d.display().to_string())
        .collect();
    json!({ "enabled": true, "allowUnsandboxedCommands": false, "filesystem": { "denyWrite": folders } })
}

/// The CLI's answer to `--resume` with a session it doesn't have (deleted by hand, or cleaned up
/// after `cleanupPeriodDays`): an error result before the session starts, then it exits.
fn session_missing(v: &Value) -> bool {
    v["type"] == "result"
        && v["is_error"] == true
        && v["errors"].as_array().into_iter().flatten().any(|e| {
            e.as_str()
                .is_some_and(|e| e.starts_with("No conversation found"))
        })
}

/// A running `claude` process.
struct Cli {
    child: GroupChild,
    stdin: tokio::process::ChildStdin,
    stdout: crate::ProtocolLines<BufReader<tokio::process::ChildStdout>>,
    stderr: StderrTail,
    /// The notes' file, when they went in one (`notes_in_file`): read when it likes, so kept.
    _notes: Option<TempFile>,
}

/// Claude Code from npm is `claude.cmd`, which Windows runs through cmd.exe, and cmd.exe can't be
/// given an argument with a line break (std won't start it with one; see `detect::batch_args_problem`).
/// The user's notes often have them, so for `claude.cmd` they go in a file, as
/// `--append-system-prompt-file`; the same words reach Claude either way. The file is returned to
/// be kept as long as the process.
fn notes_in_file(args: &mut [String]) -> Result<Option<TempFile>> {
    let Some(at) = args.iter().position(|a| a == "--append-system-prompt") else {
        return Ok(None);
    };
    let file = TempFile::write("notes", &args[at + 1])?;
    args[at] = "--append-system-prompt-file".into();
    args[at + 1] = file.0.display().to_string();
    Ok(Some(file))
}

impl Cli {
    fn spawn(
        bin: &std::path::Path,
        config: &SessionConfig,
        mcp_file: Option<&TempFile>,
    ) -> Result<Cli> {
        let mut args = cli_args(config);
        let notes = if detect::runs_through_cmd(bin) {
            notes_in_file(&mut args)?
        } else {
            None
        };
        let mut cmd = trek_core::procs::async_command(bin);
        cmd.args(args);
        if let Some(file) = mcp_file {
            cmd.arg("--mcp-config").arg(&file.0);
        } else if config.only_given_servers() {
            cmd.arg("--mcp-config").arg(NO_SERVERS);
        }
        if let Some(problem) = detect::batch_args_problem(bin, cmd.as_std().get_args()) {
            anyhow::bail!("Claude Code can't start: {problem}");
        }
        cmd.current_dir(&config.cwd)
            .env("PATH", detect::login_path())
            .env("CLAUDE_CODE_ENTRYPOINT", ENTRYPOINT)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        crate::strip_channel_env(&mut cmd);
        if config.only_given_servers() {
            cmd.env(CLAUDEAI_SERVERS_VAR, "false");
        }
        let settings: Vec<String> = settings_files(&config.cwd)
            .iter()
            .filter_map(|f| std::fs::read_to_string(f).ok())
            .collect();
        if forces_tool_search(&|name| std::env::var(name).ok(), &settings) {
            cmd.env(TOOL_SEARCH_VAR, "true");
        }
        if let Some(window) = compact_window(
            config.compact_claude_at,
            &|name| std::env::var(name).ok(),
            &settings,
        ) {
            cmd.env(COMPACT_WINDOW_VAR, window);
        }
        crate::sign_in_as_account(&mut cmd);
        let mut child = crate::spawn_group(&mut cmd).context("failed to start claude")?;
        let stdin = child.stdin.take().unwrap();
        let stdout = crate::ProtocolLines::new(BufReader::new(child.stdout.take().unwrap()));
        let stderr = StderrTail::capture(child.stderr.take().unwrap(), "claude");
        Ok(Cli {
            child,
            stdin,
            stdout,
            stderr,
            _notes: notes,
        })
    }

    /// Send the `initialize` control request; its id, to know the response.
    async fn initialize(&mut self, ctl: &mut Control) -> Result<String> {
        let init = ctl.request("initialize", rules_hook());
        write_line(&mut self.stdin, &init).await?;
        Ok(init["request_id"].as_str().unwrap_or_default().to_string())
    }

    /// End the process: its stdin first, the cue to exit and on Windows the only gentle one
    /// (see `GroupChild::terminate`), then the group.
    async fn stop(self) {
        let Cli {
            mut child, stdin, ..
        } = self;
        drop(stdin);
        child.terminate().await;
    }
}

/// Claude Code's stream-json lines read as a session reads them, one at a time, into the
/// events Trek takes in: for replays of a session's shapes in tests (`trek-app/tests`).
#[derive(Default)]
pub struct Replay {
    turns: Turns,
    pending: HashMap<String, Value>,
    streamed: bool,
}

impl Replay {
    /// The events for one line of the CLI's output.
    pub fn line(&mut self, line: &Value) -> Vec<AgentEvent> {
        self.turns.step(line, &mut self.pending, &mut self.streamed)
    }
}

/// Which `result` ends the turn the app sees. A message sent while a turn runs joins that turn
/// (Claude takes it in at its next step), or runs after it as a turn of its own with its own
/// `result` when the turn was already ending. Claude echoes each message as it takes it in
/// (`--replay-user-messages`), so a result that leaves a message unread isn't the end yet.
#[derive(Default)]
struct Turns {
    /// Messages written that Claude hasn't echoed yet, and whether each was sent while a turn
    /// ran. Slash commands aren't echoed (some never reach the model), so they aren't counted.
    unread: Vec<(String, bool)>,
    /// A result held back for unread messages: when to stop waiting for Claude to take them in
    /// (they may never come, and the turn mustn't hang).
    waiting: Option<tokio::time::Instant>,
    /// The limit Claude's last `rate_limit_event` said was hit: when it resets, and which it is.
    rejected: Option<(Option<i64>, crate::LimitScope)>,
    /// This turn has reported its limit (`AgentEvent::LimitReached`).
    limited: bool,
    /// Each model's tokens and `costUSD` as the last `result` counted them: `modelUsage` runs for
    /// the whole session (across resumes too), so a turn's share is how far it moved.
    models: HashMap<String, (TokenUsage, f64)>,
    /// The session was resumed (or forked) into this process: its first `modelUsage` may carry
    /// the session's earlier turns, which the ledger tells apart from this one's.
    resumed: bool,
    /// The session resumed (`--resume`), whose totals the ledger may hold under its id when a
    /// fork reports a new one.
    resumed_from: Option<String>,
    /// Where each session's `models` are kept between processes (`UsageLedger`); none in tests
    /// that don't ask for one.
    ledger: Option<PathBuf>,
    /// The model the session said it runs (`system init`).
    model: Option<String>,
    /// What runs in the background, and what started it.
    background: BackgroundTasks,
}

/// Claude's background tasks as Trek shows them: the set `background_tasks_changed` reports
/// (all of it, each time), with what `task_started` said about each: the call that started it
/// (a `Monitor` call starts a shell task as `Bash` does) and whether it was detached from the
/// start (a sub-agent run in the background, whose answer comes in its notification).
#[derive(Default)]
struct BackgroundTasks {
    /// The live set as last reported: (task id, task type, description), ambient ones left out.
    live: Vec<(String, String, String)>,
    /// What `task_started` said, by task id: the call, and whether it's a sub-agent that started
    /// detached. Kept until the task's notification (which comes after it has left the live set).
    started: HashMap<String, (String, bool)>,
    /// `Monitor` calls, by id.
    monitors: HashSet<String>,
    /// Each sub-agent's latest call, by task id: the one it works under now, or last did. Kept
    /// after it ends, for a message that wakes it again (`SendMessage`) to say which it was.
    runs: HashMap<String, String>,
    /// Sub-agent calls by the task they started, the earlier runs of one woken since included:
    /// its steps still keyed by an earlier call go to its latest (`latest_call`).
    calls: HashMap<String, String>,
    /// Sub-agents whose end was reported (`task_notification`), until they work again.
    ended: HashSet<String>,
    /// What the agent's `SendMessage` calls said, by call, until the call is over: one that wakes
    /// a sub-agent starts its new run with it.
    sends: HashMap<String, String>,
}

impl BackgroundTasks {
    /// The live set (`background_tasks_changed`).
    fn set(&mut self, v: &Value) {
        self.live = v["tasks"]
            .as_array()
            .into_iter()
            .flatten()
            // Housekeeping (watchers Claude Code starts itself) isn't work the user would see.
            .filter(|t| t["ambient"] != true)
            .filter_map(|t| {
                Some((
                    t["task_id"].as_str()?.to_string(),
                    t["task_type"].as_str().unwrap_or_default().to_string(),
                    t["description"].as_str().unwrap_or_default().to_string(),
                ))
            })
            .collect();
    }

    /// A task started; `true` when it's in the live set (its kind may read differently now).
    fn started(&mut self, v: &Value) -> bool {
        let (Some(id), Some(call)) = (v["task_id"].as_str(), v["tool_use_id"].as_str()) else {
            return false;
        };
        // A sub-agent's own commands run inside it, not for the session.
        if v["owned_by_subagent"] == true {
            return false;
        }
        self.started.insert(
            id.to_string(),
            (
                call.to_string(),
                v["is_backgrounded"] == true && v["task_type"] == "local_agent",
            ),
        );
        self.live.iter().any(|(t, ..)| t == id)
    }

    /// A sub-agent's task started, by call `call`: what to say about it beyond `Task`. One that
    /// worked before (it ended and works again, or a `SendMessage` woke it) is a run of it
    /// resumed, with its call's message as what it was told; its answer comes in its notification.
    fn agent_started(&mut self, v: &Value) -> Vec<AgentEvent> {
        let (Some(task), Some(call)) = (v["task_id"].as_str(), v["tool_use_id"].as_str()) else {
            return vec![];
        };
        if v["task_type"] != "local_agent" || v["owned_by_subagent"] == true {
            return vec![];
        }
        let message = self.sends.remove(call);
        let before = self.runs.insert(task.to_string(), call.to_string());
        self.calls.insert(call.to_string(), task.to_string());
        let ended = self.ended.remove(task);
        let woken = message.is_some() || (before.is_some() && ended);
        if !woken {
            return vec![];
        }
        if let Some((_, detached)) = self.started.get_mut(task) {
            *detached = true;
        }
        let mut out = vec![];
        if let Some(text) = message.filter(|_| before.as_deref() != Some(call)) {
            out.push(AgentEvent::TaskLog {
                task: call.to_string(),
                entry: TaskEntry::Prompt(text),
            });
        }
        out.push(AgentEvent::TaskResumed {
            id: call.to_string(),
            of: before,
        });
        out
    }

    /// The call a sub-agent's step keyed by `call` belongs to now: its latest, when a message
    /// woke it under another.
    fn latest_call<'a>(&'a self, call: &'a str) -> &'a str {
        self.calls
            .get(call)
            .and_then(|task| self.runs.get(task))
            .map_or(call, String::as_str)
    }

    /// The task call `call` started (a sub-agent, by the `Agent` call that sent it out).
    fn task_of_call(&self, call: &str) -> Option<String> {
        self.started
            .iter()
            .find(|(_, (c, _))| c == call)
            .map(|(task, _)| task.clone())
    }

    /// The call a sub-agent that ran detached was started by, once it has ended (`task_id`).
    fn detached_agent(&self, task: &str) -> Option<&str> {
        self.started
            .get(task)
            .filter(|(_, detached)| *detached)
            .map(|(call, _)| call.as_str())
    }

    fn list(&self) -> Vec<crate::BackgroundTask> {
        self.live
            .iter()
            .map(|(id, kind, description)| {
                let call = self.started.get(id).map(|(c, _)| c.clone());
                let kind = match kind.as_str() {
                    "local_bash" if call.as_ref().is_some_and(|c| self.monitors.contains(c)) => {
                        crate::BackgroundKind::Monitor
                    }
                    "local_bash" => crate::BackgroundKind::Shell,
                    "local_agent" | "remote_agent" | "in_process_teammate" => {
                        crate::BackgroundKind::Agent
                    }
                    _ => crate::BackgroundKind::Other,
                };
                let readable = matches!(
                    kind,
                    crate::BackgroundKind::Shell | crate::BackgroundKind::Monitor
                );
                crate::BackgroundTask {
                    id: id.clone(),
                    kind,
                    title: description.clone(),
                    call,
                    readable,
                    stoppable: true,
                }
            })
            .collect()
    }
}

/// How long a held result waits for Claude to start on the messages after it. It starts within
/// a fraction of a second.
const STEER_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// Each Claude session's running per-model totals (`Turns::models`) as its last `result` left
/// them, one small file per session under Trek's data folder. A resumed process starts from
/// them, so its first turn is counted from Claude Code's own figures, sub-agents included.
struct UsageLedger;

impl UsageLedger {
    /// Files of sessions untouched this long are dropped: they're unlikely to be resumed, and a
    /// resume without one only prices its first turn itself.
    const KEEP: std::time::Duration = std::time::Duration::from_secs(90 * 86_400);

    fn dir() -> PathBuf {
        trek_core::paths::data_dir().join("claude-usage")
    }

    fn path(dir: &std::path::Path, session: &str) -> PathBuf {
        let name: String = session
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        dir.join(format!("{name}.json"))
    }

    fn load(dir: &std::path::Path, session: &str) -> Option<HashMap<String, (TokenUsage, f64)>> {
        Self::prune(dir);
        let v: Value =
            serde_json::from_str(&std::fs::read_to_string(Self::path(dir, session)).ok()?).ok()?;
        let n = |m: &Value, k: &str| m[k].as_u64().unwrap_or(0);
        Some(
            v.as_object()?
                .iter()
                .map(|(model, m)| {
                    let tokens = TokenUsage {
                        input: n(m, "input"),
                        output: n(m, "output"),
                        cache_read: n(m, "cache_read"),
                        cache_write: n(m, "cache_write"),
                    };
                    (model.clone(), (tokens, m["cost"].as_f64().unwrap_or(0.0)))
                })
                .collect(),
        )
    }

    fn save(dir: &std::path::Path, session: &str, models: &HashMap<String, (TokenUsage, f64)>) {
        let v: serde_json::Map<String, Value> = models
            .iter()
            .map(|(model, (t, cost))| (model.clone(), json!({ "input": t.input, "output": t.output, "cache_read": t.cache_read, "cache_write": t.cache_write, "cost": cost })))
            .collect();
        if let Err(e) = std::fs::create_dir_all(dir)
            .and_then(|_| std::fs::write(Self::path(dir, session), Value::Object(v).to_string()))
        {
            tracing::warn!("claude: couldn't keep the session's usage totals: {e}");
        }
    }

    fn prune(dir: &std::path::Path) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let stale = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age > Self::KEEP);
            if stale {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// How full each of the plan's windows is, from a `rate_limit_event` that lets the turn go on:
/// every window Claude lists (`unifiedWindows`), else the one the event is about. None once
/// the limit is hit (the turn's failure says that) or while overage pays for what's past it.
fn windows_used(info: &Value) -> Vec<AgentEvent> {
    if info["status"] == "rejected" || info["isUsingOverage"] == true {
        return vec![];
    }
    let used = |kind: &str, w: &Value| {
        let percent = (w["utilization"].as_f64()? * 100.0) as f32;
        Some(AgentEvent::LimitUsed {
            scope: crate::limits::claude_scope(kind),
            percent,
            resets_at: w["resetsAt"].as_i64().map(|s| s * 1000),
        })
    };
    match info["unifiedWindows"].as_object() {
        Some(windows) => windows
            .iter()
            .filter_map(|(kind, w)| used(kind, w))
            .collect(),
        None => used(info["rateLimitType"].as_str().unwrap_or_default(), info)
            .into_iter()
            .collect(),
    }
}

impl Turns {
    fn sent(&mut self, text: &str, mid_turn: bool) {
        if !text.trim_start().starts_with('/') {
            self.unread.push((text.to_string(), mid_turn));
        }
    }

    /// The text of a message Claude echoed.
    fn echo_text(v: &Value) -> String {
        match &v["message"]["content"] {
            Value::String(s) => s.clone(),
            Value::Array(blocks) => blocks
                .iter()
                .filter_map(|b| b["text"].as_str())
                .collect::<Vec<_>>()
                .join(""),
            _ => String::new(),
        }
    }

    /// Events for one line of the CLI's output: `translate`'s, less a `TurnComplete` that
    /// messages sent since still belong to.
    fn step(
        &mut self,
        v: &Value,
        pending: &mut HashMap<String, Value>,
        streamed_text: &mut bool,
    ) -> Vec<AgentEvent> {
        if v["type"] == "user" && v["isReplay"] == true {
            let text = Self::echo_text(v);
            if let Some(i) = self.unread.iter().position(|(t, _)| *t == text) {
                self.unread.remove(i);
                // Claude is on it: the turn goes on until its result.
                self.waiting = None;
            }
            return vec![];
        }
        if v["type"] == "system" && v["subtype"] == "init" {
            // The next turn has begun.
            self.waiting = None;
            if let Some(m) = v["model"].as_str().filter(|m| !m.is_empty()) {
                self.model = Some(m.to_string());
            }
        }
        if v["type"] == "rate_limit_event" {
            let info = &v["rate_limit_info"];
            // Past the limit but carrying on, paid as overage: no limit to stop at.
            let rejected = info["status"] == "rejected" && info["isUsingOverage"] != true;
            self.rejected = rejected.then(|| {
                (
                    info["resetsAt"].as_i64().map(|s| s * 1000),
                    crate::limits::claude_scope(info["rateLimitType"].as_str().unwrap_or_default()),
                )
            });
            return windows_used(info);
        }
        if v["type"] == "system" && v["subtype"] == "background_tasks_changed" {
            self.background.set(v);
            return vec![AgentEvent::Background(self.background.list())];
        }
        // A sub-agent at work: the tools it calls are its row's activity, and what it says and
        // calls its own transcript.
        if v["type"] == "assistant"
            && let Some(task) = v["parent_tool_use_id"].as_str()
        {
            let task = self.background.latest_call(task);
            let log = |entry| AgentEvent::TaskLog {
                task: task.to_string(),
                entry,
            };
            let mut out = vec![];
            for b in v["message"]["content"].as_array().into_iter().flatten() {
                match b["type"].as_str() {
                    Some("text") => {
                        let text = b["text"].as_str().unwrap_or_default().trim();
                        if !text.is_empty() {
                            out.push(log(TaskEntry::Text(text.to_string())));
                        }
                    }
                    Some("tool_use") => {
                        let (title, detail) =
                            tool_title(b["name"].as_str().unwrap_or("tool"), &b["input"]);
                        out.push(log(TaskEntry::Call {
                            id: b["id"].as_str().unwrap_or_default().to_string(),
                            title: title.clone(),
                            detail: detail.clone(),
                        }));
                        out.push(AgentEvent::TaskStep {
                            task: task.to_string(),
                            title,
                            detail,
                        });
                    }
                    _ => {}
                }
            }
            return out;
        }
        // What a sub-agent's calls gave back.
        if v["type"] == "user"
            && let Some(task) = v["parent_tool_use_id"].as_str()
        {
            let task = self.background.latest_call(task);
            return v["message"]["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|b| b["type"] == "tool_result")
                .map(|b| AgentEvent::TaskLog {
                    task: task.to_string(),
                    entry: TaskEntry::Result {
                        id: b["tool_use_id"].as_str().unwrap_or_default().to_string(),
                        output: clip(&result_text(&b["content"]), 4000),
                        ok: b["is_error"] != true,
                    },
                })
                .collect();
        }
        if v["type"] == "assistant" {
            for b in v["message"]["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|b| b["type"] == "tool_use")
            {
                let id = b["id"].as_str().unwrap_or_default().to_string();
                match b["name"].as_str() {
                    Some("Monitor") => _ = self.background.monitors.insert(id),
                    // A message for one of its sub-agents may wake it: its new run starts with it.
                    Some("SendMessage") => {
                        let text = b["input"]["message"].as_str().unwrap_or_default();
                        self.background.sends.insert(id, text.to_string());
                    }
                    _ => {}
                }
            }
        }
        // A message's call is over: it woke its sub-agent by now, or didn't.
        if v["type"] == "user" {
            for b in v["message"]["content"].as_array().into_iter().flatten() {
                if let Some(call) = b["tool_use_id"].as_str() {
                    self.background.sends.remove(call);
                }
            }
        }
        let mut out = translate(v, pending, streamed_text);
        // A sub-agent's progress keyed by an earlier call of one woken since: its latest's.
        for ev in out.iter_mut() {
            if let AgentEvent::Task {
                id,
                description: None,
                done: None,
                ..
            } = ev
            {
                *id = self.background.latest_call(id).to_string();
            }
        }
        if v["type"] == "system" && v["subtype"] == "task_started" {
            let listed = self.background.started(v);
            out.extend(self.background.agent_started(v));
            if listed {
                out.push(AgentEvent::Background(self.background.list()));
            }
        }
        // A sub-agent that ran detached answers in its notification: that's its row's output.
        // One for an earlier run of a sub-agent woken again since ends that run alone (its
        // `Task` above): the new run works on.
        let stale = v["type"] == "system"
            && v["subtype"] == "task_notification"
            && v["tool_use_id"].as_str().is_some_and(|call| {
                self.background
                    .runs
                    .get(v["task_id"].as_str().unwrap_or_default())
                    .is_some_and(|latest| latest != call)
            });
        if v["type"] == "system" && v["subtype"] == "task_notification" && !stale {
            let task = v["task_id"].as_str().unwrap_or_default();
            if let Some(call) = self.background.detached_agent(task).map(str::to_string) {
                out.push(AgentEvent::ToolFinished {
                    id: call,
                    output: clip(v["summary"].as_str().unwrap_or_default(), 8000),
                    ok: v["status"] == "completed",
                });
            }
            if let Some((call, _)) = self.background.started.remove(task) {
                self.background.monitors.remove(&call);
            }
            if self.background.runs.contains_key(task) {
                self.background.ended.insert(task.to_string());
            }
            // Over, whether or not a new live set follows: a task that's still listed after its
            // notification would show (and hold an update) as running for good.
            if self.background.live.iter().any(|(t, ..)| t == task) {
                self.background.live.retain(|(t, ..)| t != task);
                out.push(AgentEvent::Background(self.background.list()));
            }
        }
        // The limit message gets the reset and window Claude reported for it, if it did.
        for ev in out.iter_mut() {
            if let AgentEvent::LimitReached {
                resets_at, scope, ..
            } = ev
            {
                self.limited = true;
                if let Some((at, kind)) = self.rejected.clone() {
                    *resets_at = at.or(*resets_at);
                    if *scope == crate::LimitScope::Other {
                        *scope = kind;
                    }
                }
            }
        }
        if v["type"] == "result" {
            // A turn that failed at a limit without saying so in a message of its own.
            if v["is_error"] == true
                && !std::mem::take(&mut self.limited)
                && result_error(v) != "Interrupted"
            {
                let text = result_error(v);
                let limit = match self.rejected.clone() {
                    Some((resets_at, scope)) => Some(crate::Limit {
                        message: text.clone(),
                        resets_at: resets_at.or_else(|| {
                            crate::limits::reset_from_text(&text, trek_core::store::now_ms())
                        }),
                        scope,
                    }),
                    None => crate::Limit::from_text(&text, trek_core::store::now_ms()),
                };
                if let Some(limit) = limit {
                    let at = out
                        .iter()
                        .position(|e| matches!(e, AgentEvent::TurnComplete { .. }))
                        .unwrap_or(out.len());
                    out.insert(at, limit.event());
                }
            }
            self.limited = false;
            // Tokens the turn used go out first, whether or not the result ends the turn here.
            let used = self.usage(v);
            out.splice(0..0, used);
            // A stopped or failed turn ends here whatever was sent: Claude may drop what it hadn't
            // read yet, and a turn that waited on it would never end.
            if v["is_error"] == true || !self.unread.iter().any(|(_, mid_turn)| *mid_turn) {
                self.unread.clear();
                self.waiting = None;
            } else {
                self.waiting = Some(tokio::time::Instant::now() + STEER_WAIT);
                out.retain(|e| !matches!(e, AgentEvent::TurnComplete { .. }));
            }
        }
        out
    }

    /// What a `result` says its turn used, per model (sub-agents and Claude Code's own helper
    /// calls may run on another one), and what that cost by Claude Code's own pricing
    /// (`costUSD`, which knows its cache tiers and fast mode). Without `modelUsage`, the turn's
    /// `usage` (its main model), priced here.
    fn usage(&mut self, v: &Value) -> Vec<AgentEvent> {
        let u = &v["usage"];
        let n = |k: &str| u[k].as_u64().unwrap_or(0);
        let own = TokenUsage {
            input: n("input_tokens"),
            output: n("output_tokens"),
            cache_read: n("cache_read_input_tokens"),
            cache_write: n("cache_creation_input_tokens"),
        };
        // Claude Code writes the prompt cache for an hour on subscriptions; `cache_creation` says.
        let own_1h = u["cache_creation"]["ephemeral_1h_input_tokens"]
            .as_u64()
            .unwrap_or(0);
        let fast = u["speed"] == "fast" || v["fast_mode_state"] == "on";
        let priced = |model: Option<&str>, tokens: &TokenUsage, long_writes: u64| {
            model.and_then(|m| {
                trek_core::pricing::request(
                    m,
                    &trek_core::AgentId::ClaudeCode,
                    tokens,
                    long_writes,
                    fast,
                )
            })
        };
        let Some(models) = v["modelUsage"].as_object() else {
            let cost = priced(self.model.as_deref(), &own, own_1h);
            return if own.is_empty() {
                vec![]
            } else {
                vec![AgentEvent::Usage {
                    model: None,
                    tokens: own,
                    cost,
                }]
            };
        };
        let totals: Vec<(&String, TokenUsage, Option<f64>)> = models
            .iter()
            .map(|(model, u)| {
                let n = |k: &str| u[k].as_u64().unwrap_or(0);
                (
                    model,
                    TokenUsage {
                        input: n("inputTokens"),
                        output: n("outputTokens"),
                        cache_read: n("cacheReadInputTokens"),
                        cache_write: n("cacheCreationInputTokens"),
                    },
                    u["costUSD"].as_f64(),
                )
            })
            .collect();
        if std::mem::take(&mut self.resumed) {
            let session = v["session_id"].as_str().filter(|s| !s.is_empty());
            let ledger = self.ledger.as_deref();
            let saved = ledger.and_then(|dir| {
                session.and_then(|s| UsageLedger::load(dir, s)).or_else(|| {
                    self.resumed_from
                        .as_deref()
                        .and_then(|s| UsageLedger::load(dir, s))
                })
            });
            match saved {
                // Claude Code carries a session's totals over only when it resumes the folder's
                // latest session; otherwise they start again with this turn. Carried over, the
                // main model's total holds the saved one and this turn's `usage` on top of it.
                Some(saved) => {
                    let covers = |a: &TokenUsage, b: &TokenUsage| {
                        a.input >= b.input
                            && a.output >= b.output
                            && a.cache_read >= b.cache_read
                            && a.cache_write >= b.cache_write
                    };
                    let main = self
                        .model
                        .as_deref()
                        .and_then(|m| totals.iter().find(|(name, _, _)| name.as_str() == m));
                    let carried = match main.and_then(|(m, total, _)| {
                        saved.get(m.as_str()).map(|(before, _)| (total, before))
                    }) {
                        Some((total, before)) => {
                            let mut at_least = *before;
                            at_least.add(&own);
                            covers(total, &at_least)
                        }
                        None => totals.iter().all(|(m, total, _)| {
                            saved
                                .get(m.as_str())
                                .is_none_or(|(before, _)| covers(total, before))
                        }),
                    };
                    self.models = if carried { saved } else { HashMap::new() };
                }
                None => return self.first_resumed(v, &own, own_1h, totals, priced),
            }
        }
        let mut out = vec![];
        for (model, total, total_cost) in totals {
            let (before, before_cost) = self.models.get(model).copied().unwrap_or_default();
            let tokens = total.since(&before);
            let restarted = tokens == total && before != TokenUsage::default();
            let cost = match total_cost {
                Some(c) => Some(UsageCost::reported(if restarted || c < before_cost {
                    c
                } else {
                    c - before_cost
                })),
                // The turn's own `usage` says how its main model wrote the cache.
                None => priced(Some(model), &tokens, if tokens == own { own_1h } else { 0 }),
            };
            self.models
                .insert(model.clone(), (total, total_cost.unwrap_or(0.0)));
            if !tokens.is_empty() {
                out.push(AgentEvent::Usage {
                    model: Some(model.clone()),
                    tokens,
                    cost,
                });
            }
        }
        self.remember(v);
        out
    }

    /// The first result of a resumed session no ledger knows (resumed outside Trek, or before it
    /// kept one): its totals are the baseline from here on, and the turn's own `usage` (its main
    /// model's) is all that's known of this turn, so it's priced here. Helper and sub-agent calls
    /// in this one turn go uncounted rather than overcounted.
    fn first_resumed(
        &mut self,
        v: &Value,
        own: &TokenUsage,
        own_1h: u64,
        totals: Vec<(&String, TokenUsage, Option<f64>)>,
        priced: impl Fn(Option<&str>, &TokenUsage, u64) -> Option<UsageCost>,
    ) -> Vec<AgentEvent> {
        let main = self
            .model
            .as_deref()
            .filter(|m| totals.iter().any(|(name, _, _)| name.as_str() == *m))
            .map(String::from)
            .or_else(|| {
                // Which entry the turn ran on: one that holds at least the turn, the busiest.
                let holds = |t: &TokenUsage| {
                    t.input >= own.input
                        && t.output >= own.output
                        && t.cache_read >= own.cache_read
                        && t.cache_write >= own.cache_write
                };
                totals
                    .iter()
                    .filter(|(_, t, _)| holds(t))
                    .max_by_key(|(_, t, _)| t.output)
                    .map(|(m, _, _)| m.to_string())
            });
        self.models = totals
            .into_iter()
            .map(|(m, t, c)| (m.clone(), (t, c.unwrap_or(0.0))))
            .collect();
        self.remember(v);
        let cost = priced(main.as_deref(), own, own_1h);
        if own.is_empty() {
            vec![]
        } else {
            vec![AgentEvent::Usage {
                model: main,
                tokens: *own,
                cost,
            }]
        }
    }

    /// Keep the session's totals for the process that resumes it next.
    fn remember(&self, v: &Value) {
        if let (Some(dir), Some(session)) = (
            self.ledger.as_deref(),
            v["session_id"].as_str().filter(|s| !s.is_empty()),
        ) {
            UsageLedger::save(dir, session, &self.models);
        }
    }

    /// Claude never took in what it was sent after the held result: the turn ends with it.
    fn give_up(&mut self) -> Option<Vec<AgentEvent>> {
        self.waiting.take()?;
        let missed: Vec<String> = self
            .unread
            .iter()
            .filter(|(_, mid_turn)| *mid_turn)
            .map(|(text, _)| format!("“{}”", clip(text, 120)))
            .collect();
        tracing::warn!(
            "claude: {} message(s) sent mid-turn were never taken in",
            missed.len()
        );
        self.unread.clear();
        let message = format!(
            "Claude Code didn't take up {}. Send it again.",
            missed.join(", ")
        );
        Some(vec![
            AgentEvent::Notice(message),
            AgentEvent::TurnComplete { error: None },
        ])
    }
}

pub async fn run(
    config: SessionConfig,
    commands: async_channel::Receiver<Command>,
    events: async_channel::Sender<AgentEvent>,
) -> Result<()> {
    let bin = detect::which("claude")
        .with_context(|| crate::not_installed("Claude Code", "claude-code"))?;
    let (mut config, mut recap) = check_resume_point(config).await;
    if recap.is_some() {
        let _ = events
            .send(AgentEvent::Notice("Claude Code couldn't take its session back to that point, so it continues in a new session with a recap of this conversation.".into()))
            .await;
    }
    // Lives as long as the session; removed on drop.
    // On an account, the user's own servers come along: their list is in the file with the normal
    // login, which an account doesn't share.
    let user_servers = crate::on_an_account()
        .then(|| trek_core::accounts::claude_user_mcp_servers(&config.cwd))
        .flatten();
    let mcp_file = if config.mcp_servers.is_empty() && user_servers.is_none() {
        None
    } else {
        let (mut servers, left_out) = claude_mcp_servers(&config.mcp_servers);
        for notice in left_out {
            let _ = events.send(AgentEvent::Notice(notice)).await;
        }
        // Trek's own win a name they share.
        if let (Some(Value::Object(user)), Some(all)) = (user_servers, servers.as_object_mut()) {
            for (name, server) in user {
                all.entry(name).or_insert(server);
            }
        }
        Some(TempFile::write(
            "mcp",
            &serde_json::to_string(&json!({ "mcpServers": servers }))?,
        )?)
    };
    let mut cli = Cli::spawn(&bin, &config, mcp_file.as_ref())?;
    let mut ctl = Control { next_id: 0 };
    let mut init_id = cli.initialize(&mut ctl).await?;
    // Outstanding `get_context_usage` requests; their responses become `Context` events.
    let mut context_requests: HashSet<String> = HashSet::new();
    // Outstanding reads of background tasks' output (request id → task id), and stops.
    let mut output_requests: HashMap<String, String> = HashMap::new();
    let mut stop_requests: HashSet<String> = HashSet::new();

    // Inputs of pending permission requests, echoed back as `updatedInput` on allow.
    let mut pending: HashMap<String, Value> = HashMap::new();
    let mut streamed_text = false;
    let mut hand_holding = config.hand_holding;
    // In plan mode (as Claude last reported it): access changes wait until the plan is approved.
    let mut planning = config.plan;
    // Fast mode and effort as the session last took them.
    let (mut fast, mut effort) = (config.fast.is_some(), config.effort);
    let mut in_turn = false;
    let mut turns = Turns {
        resumed: config.resume.is_some(),
        resumed_from: config.resume.clone(),
        ledger: Some(UsageLedger::dir()),
        ..Default::default()
    };
    // Resumed partway: once the session has said which it is, that message is its latest point.
    let mut resumed_at = config.resume_at.clone();
    // The session has started (`system init`); until then, the messages sent so far, to send
    // again if the session to resume is gone and a new one starts instead.
    let mut started = false;
    let mut unstarted: Vec<(String, Vec<PathBuf>)> = Vec::new();

    loop {
        tokio::select! {
            cmd = commands.recv() => {
                let Ok(cmd) = cmd else { break };
                match cmd {
                    Command::Prompt { text, images } => {
                        streamed_text = false;
                        let mid_turn = std::mem::replace(&mut in_turn, true);
                        if !started {
                            unstarted.push((text.clone(), images.clone()));
                        }
                        let text = match recap.take() {
                            Some(r) => crate::recap_prompt(&r, &text),
                            None => text,
                        };
                        let (msg, skipped) = user_message(&text, &images);
                        for e in skipped {
                            let _ = events.send(AgentEvent::Notice(e)).await;
                        }
                        turns.sent(&text, mid_turn);
                        write_line(&mut cli.stdin, &msg).await?;
                    }
                    Command::Interrupt => {
                        write_line(&mut cli.stdin, &ctl.request("interrupt", json!({}))).await?;
                        // Between a held result and the turn for what was sent after it, there may
                        // be nothing for Claude to stop: the turn ends here.
                        if turns.waiting.take().is_some() {
                            turns.unread.clear();
                            in_turn = false;
                            if events.send(AgentEvent::TurnComplete { error: Some("Interrupted".into()) }).await.is_err() {
                                return Ok(());
                            }
                        }
                    }
                    Command::SetHandHolding(h) => {
                        hand_holding = h;
                        if !planning {
                            write_line(&mut cli.stdin, &ctl.request("set_permission_mode", json!({ "mode": h.claude_mode() }))).await?
                        }
                    }
                    Command::SetModel { model, .. } => {
                        write_line(&mut cli.stdin, &ctl.request("set_model", json!({ "model": model }))).await?
                    }
                    Command::SetModes { plan, fast: f, effort: e } => {
                        for msg in modes_requests(&mut ctl, (planning, fast, effort), (plan, f.is_some(), e), hand_holding.claude_mode()) {
                            write_line(&mut cli.stdin, &msg).await?;
                        }
                        (planning, fast, effort) = (plan, f.is_some(), e);
                    }
                    Command::Respond { request_id, decision } => {
                        let request = pending.remove(&request_id).unwrap_or(json!({}));
                        for msg in respond(&mut ctl, &request_id, &request, decision, hand_holding.claude_mode()) {
                            write_line(&mut cli.stdin, &msg).await?;
                        }
                        if request["tool_name"] == "ExitPlanMode" && decision != Decision::Deny {
                            planning = false;
                        }
                    }
                    Command::Answer { request_id, answers } => {
                        let request = pending.remove(&request_id).unwrap_or(json!({}));
                        write_line(&mut cli.stdin, &answer(&request_id, &request, answers)).await?;
                    }
                    Command::ReadTask { id } => {
                        let r = ctl.request("get_task_output", json!({ "task_id": id }));
                        output_requests.insert(r["request_id"].as_str().unwrap_or_default().to_string(), id);
                        write_line(&mut cli.stdin, &r).await?;
                    }
                    // Not Claude's to take: a sub-agent of its own runs on in the session, and
                    // the user's words go to the thread's agent.
                    Command::MessageTask { .. } => {}
                    Command::StopTask { id } => {
                        // One of its sub-agents, by the call that sent it out: Claude stops tasks
                        // by their own ids.
                        let id = turns.background.task_of_call(&id).unwrap_or(id);
                        let r = ctl.request("stop_task", json!({ "task_id": id }));
                        stop_requests.insert(r["request_id"].as_str().unwrap_or_default().to_string());
                        write_line(&mut cli.stdin, &r).await?;
                    }
                    Command::Shutdown => break,
                }
            }
            _ = tokio::time::sleep_until(turns.waiting.unwrap_or_else(tokio::time::Instant::now)), if turns.waiting.is_some() => {
                if let Some(out) = turns.give_up() {
                    in_turn = false;
                    for ev in out {
                        if events.send(ev).await.is_err() {
                            return Ok(());
                        }
                    }
                }
            }
            line = cli.stdout.next_line() => {
                let Some(line) = line? else {
                    if in_turn {
                        return Err(cli.stderr.exited("Claude Code"));
                    }
                    break;
                };
                let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                if !started && config.resume.is_some() && session_missing(&v) {
                    // Start over in a new session, with what was sent so far.
                    tracing::warn!("claude: session {:?} is gone; starting a new one", config.resume);
                    config.resume = None;
                    config.resume_at = None;
                    config.fork = false;
                    resumed_at = None;
                    cli.stop().await;
                    cli = Cli::spawn(&bin, &config, mcp_file.as_ref())?;
                    init_id = cli.initialize(&mut ctl).await?;
                    context_requests.clear();
                    recap = config.recap.take();
                    let notice = match recap {
                        Some(_) => AgentEvent::Notice("Claude Code couldn't reopen this conversation, so it continues in a new session with a recap of it.".into()),
                        None => crate::lost_session("Claude Code"),
                    };
                    let _ = events.send(notice).await;
                    turns = Turns::default();
                    for (i, (text, images)) in unstarted.iter().enumerate() {
                        let text = match recap.take() {
                            Some(r) => crate::recap_prompt(&r, text),
                            None => text.clone(),
                        };
                        turns.sent(&text, i > 0);
                        write_line(&mut cli.stdin, &user_message(&text, images).0).await?;
                    }
                    continue;
                }
                if let Some(mode) = permission_mode(&v) {
                    planning = mode == "plan";
                }
                if v["type"] == "control_response" {
                    let r = &v["response"];
                    let id = r["request_id"].as_str().unwrap_or_default();
                    if id == init_id {
                        if let Some(b) = account_billing(&r["response"]["account"]) {
                            if events.send(AgentEvent::Billing(b)).await.is_err() {
                                return Ok(());
                            }
                        }
                        // Ask for context usage up front so the UI has data before the first prompt.
                        let c = ctl.request("get_context_usage", json!({}));
                        context_requests.insert(c["request_id"].as_str().unwrap_or_default().to_string());
                        write_line(&mut cli.stdin, &c).await?;
                    } else if context_requests.remove(id) {
                        for ev in context_events(r) {
                            if events.send(ev).await.is_err() {
                                return Ok(());
                            }
                        }
                    } else if let Some(task) = output_requests.remove(id) {
                        // A task whose output can't be read (it ended long ago) just shows none.
                        if r["subtype"] == "success" {
                            if events.send(AgentEvent::TaskOutput { id: task, output: task_output(r) }).await.is_err() {
                                return Ok(());
                            }
                        }
                    } else if stop_requests.remove(id) {
                        if r["subtype"] == "error" {
                            let msg = r["error"].as_str().unwrap_or("it didn't say why");
                            if events.send(AgentEvent::Notice(format!("Claude Code couldn't stop the background task: {msg}"))).await.is_err() {
                                return Ok(());
                            }
                        }
                    } else if r["subtype"] == "error" {
                        // A setting Claude wouldn't change: the turn (if any) goes on.
                        let msg = r["error"].as_str().unwrap_or("Claude Code rejected the change.").to_string();
                        tracing::warn!("claude control request {id} failed: {msg}");
                        if events.send(AgentEvent::Notice(format!("Claude Code didn't apply the change: {msg}"))).await.is_err() {
                            return Ok(());
                        }
                    }
                    continue;
                }
                // Every tool call, at every level: the user's rules go first.
                if v["type"] == "control_request" && v["request"]["subtype"] == "hook_callback" {
                    let may_allow = !config.read_only && !planning;
                    let (answer, note) = rules_hook_answer(&v, &config.rules(), &config.cwd, may_allow);
                    write_line(&mut cli.stdin, &answer).await?;
                    if let Some(note) = note
                        && events.send(AgentEvent::Notice(note)).await.is_err()
                    {
                        return Ok(());
                    }
                    continue;
                }
                let may_allow = !config.read_only && !planning;
                if let Some((answer, note)) = rules_prompt_answer(&v, &config.rules(), &config.cwd, may_allow) {
                    write_line(&mut cli.stdin, &answer).await?;
                    if let Some(note) = note
                        && events.send(AgentEvent::Notice(note)).await.is_err()
                    {
                        return Ok(());
                    }
                    continue;
                }
                // Trek's own sub-agent tools need no approval: what a sub-agent does is asked
                // for in its own thread, at the level Trek gives it. A rule that asks about one
                // still asks.
                if !rule_asks(&v, &config.rules(), &config.cwd)
                    && let Some(answer) = trek_tool_allowed(&v)
                {
                    write_line(&mut cli.stdin, &answer).await?;
                    continue;
                }
                for ev in turns.step(&v, &mut pending, &mut streamed_text) {
                    let begun = matches!(ev, AgentEvent::Started { .. });
                    if begun {
                        started = true;
                        unstarted.clear();
                    }
                    if events.send(ev).await.is_err() {
                        return Ok(());
                    }
                    if let Some(at) = resumed_at.take_if(|_| begun) {
                        let _ = events.send(AgentEvent::Mark(at)).await;
                    }
                }
                if v["type"] == "result" {
                    // Held back: the turn goes on.
                    in_turn = turns.waiting.is_some();
                    let c = ctl.request("get_context_usage", json!({}));
                    context_requests.insert(c["request_id"].as_str().unwrap_or_default().to_string());
                    write_line(&mut cli.stdin, &c).await?;
                }
            }
        }
    }
    cli.stop().await;
    Ok(())
}

async fn write_line(stdin: &mut tokio::process::ChildStdin, v: &Value) -> Result<()> {
    let mut s = serde_json::to_string(v)?;
    s.push('\n');
    stdin.write_all(s.as_bytes()).await?;
    stdin.flush().await?;
    Ok(())
}

/// A user message for a prompt: image blocks first, then the text. Unreadable images are left
/// out, and said why.
fn user_message(text: &str, images: &[PathBuf]) -> (Value, Vec<String>) {
    let mut content = Vec::new();
    let mut skipped = Vec::new();
    for path in images {
        match load_image(path) {
            Ok((media_type, data)) => content.push(json!({
                "type": "image",
                "source": { "type": "base64", "media_type": media_type, "data": data }
            })),
            Err(e) => skipped.push(format!("Image left out: {e:#}")),
        }
    }
    content.push(json!({ "type": "text", "text": text }));
    let msg = json!({
        "type": "user", "session_id": "",
        "message": { "role": "user", "content": content },
        "parent_tool_use_id": null
    });
    (msg, skipped)
}

/// Why a turn failed: its result text, else the CLI's own errors (e.g. a session that can't be
/// resumed).
fn result_error(v: &Value) -> String {
    // A stopped turn (Trek's interrupt) ends with an internal diagnostic as its only "error".
    if matches!(
        v["terminal_reason"].as_str(),
        Some("aborted_streaming" | "aborted_tools")
    ) {
        return "Interrupted".to_string();
    }
    let errors: Vec<&str> = v["errors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e.as_str())
        .filter(|e| !e.starts_with("[ede_diagnostic]"))
        .collect();
    v["result"]
        .as_str()
        .filter(|r| !r.trim().is_empty())
        .map(String::from)
        .or_else(|| (!errors.is_empty()).then(|| errors.join("\n")))
        .unwrap_or_else(|| "The turn failed.".to_string())
}

/// The permission mode Claude reports in its `init` and `status` messages.
fn permission_mode(v: &Value) -> Option<&str> {
    (v["type"] == "system" && matches!(v["subtype"].as_str(), Some("init" | "status")))
        .then(|| v["permissionMode"].as_str())
        .flatten()
}

/// The end of a background task's output from Claude's answer to `get_task_output`: a dev
/// server's log can run to megabytes, and only its end is shown.
fn task_output(response: &Value) -> String {
    let mut output = String::new();
    crate::keep_tail(
        &mut output,
        response["response"]["output"].as_str().unwrap_or_default(),
    );
    output
}

/// How the login is billed, from the `account` in the `initialize` response; `None` when it
/// doesn't say. Claude Code names the subscription only while its login is the one in use, so a
/// subscription wins over a key that's merely present. Without one, a key is what pays.
pub(crate) fn account_billing(account: &Value) -> Option<Billing> {
    if let Some(plan) = account["subscriptionType"]
        .as_str()
        .filter(|s| !s.is_empty())
    {
        let name = if plan.starts_with("Claude") {
            plan.to_string()
        } else {
            format!("Claude {}", crate::status::capitalize(plan))
        };
        return Some(Billing::Plan(Some(name)));
    }
    // Bedrock, Vertex, Foundry and gateways bill the cloud account per token.
    if account["apiProvider"]
        .as_str()
        .is_some_and(|p| p != "firstParty")
        || account["apiKeySource"].is_string()
    {
        return Some(Billing::Metered);
    }
    match account["tokenSource"].as_str()? {
        // A bearer token for a proxy or gateway (ANTHROPIC_AUTH_TOKEN), or a key from a helper script.
        "ANTHROPIC_AUTH_TOKEN" | "apiKeyHelper" => Some(Billing::Metered),
        // `claude setup-token` and hosted sessions: a subscription login whose plan isn't named.
        "CLAUDE_CODE_OAUTH_TOKEN"
        | "CLAUDE_CODE_OAUTH_TOKEN_FILE_DESCRIPTOR"
        | "CCR_OAUTH_TOKEN_FILE" => Some(Billing::Plan(None)),
        _ => None,
    }
}

/// `Context` from a `get_context_usage` control response (`{subtype, request_id, response}`),
/// then where Claude Code says it compacts by itself (`CompactsAt`; none with auto-compact off).
/// `maxTokens` is the window it works in: its auto-compact window where that's the smaller.
fn context_events(r: &Value) -> Vec<AgentEvent> {
    let body = &r["response"];
    let (Some(used), Some(window)) = (body["totalTokens"].as_u64(), body["maxTokens"].as_u64())
    else {
        return vec![];
    };
    if r["subtype"] != "success" {
        return vec![];
    }
    let compacts_at = body["autoCompactThreshold"]
        .as_u64()
        .filter(|_| body["isAutoCompactEnabled"] != false);
    vec![
        AgentEvent::Context { used, window },
        AgentEvent::CompactsAt(compacts_at),
    ]
}

/// A temp file removed on drop. Only its owner can read it (it can hold a socket token), and
/// it's always a new file: never one someone else put there first.
struct TempFile(PathBuf);

impl TempFile {
    fn write(tag: &str, contents: &str) -> Result<Self> {
        Self::write_in(&std::env::temp_dir(), tag, contents)
    }

    fn write_in(dir: &Path, tag: &str, contents: &str) -> Result<Self> {
        use std::io::Write as _;
        let mut tries = 0;
        loop {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let path = dir.join(format!(
                "trek-{tag}-{}-{nanos}-{tries}.json",
                std::process::id()
            ));
            // The user's alone from the moment it exists, on both platforms: it holds the MCP
            // servers' tokens, and a %TEMP% others share would otherwise lend it its access list.
            match trek_private::create_new(&path) {
                Ok(mut file) => {
                    // Removed on failure too.
                    let made = Self(path);
                    file.write_all(contents.as_bytes())
                        .with_context(|| format!("writing {}", made.0.display()))?;
                    return Ok(made);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && tries < 16 => tries += 1,
                Err(e) => return Err(e).with_context(|| format!("creating {}", path.display())),
            }
        }
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A tool result's text: the string it is, or its text blocks.
fn result_text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// A message of the conversation is a point `--resume-session-at` can cut it back to.
fn mark(v: &Value) -> Option<AgentEvent> {
    v["uuid"]
        .as_str()
        .filter(|u| !u.is_empty())
        .map(|u| AgentEvent::Mark(u.to_string()))
}

fn translate(
    v: &Value,
    pending: &mut HashMap<String, Value>,
    streamed_text: &mut bool,
) -> Vec<AgentEvent> {
    let mut out = Vec::new();
    match v["type"].as_str() {
        Some("system") if v["subtype"] == "init" => {
            out.push(AgentEvent::Started {
                native_id: v["session_id"].as_str().unwrap_or_default().to_string(),
                model: v["model"].as_str().map(String::from),
            });
        }
        Some("system") if v["subtype"] == "task_started" && v["task_type"] == "local_agent" => out
            .push(AgentEvent::Task {
                id: v["tool_use_id"].as_str().unwrap_or_default().to_string(),
                description: v["description"].as_str().map(String::from),
                activity: None,
                tool_uses: None,
                done: None,
            }),
        Some("system") if v["subtype"] == "task_progress" => out.push(AgentEvent::Task {
            id: v["tool_use_id"].as_str().unwrap_or_default().to_string(),
            description: None,
            activity: v["description"].as_str().map(String::from),
            tool_uses: v["usage"]["tool_uses"].as_u64(),
            done: None,
        }),
        Some("system") if v["subtype"] == "task_notification" => out.push(AgentEvent::Task {
            id: v["tool_use_id"].as_str().unwrap_or_default().to_string(),
            description: None,
            activity: None,
            tool_uses: None,
            done: Some(v["status"] == "completed"),
        }),
        Some("stream_event") => {
            let e = &v["event"];
            if e["type"] == "content_block_delta" && v["parent_tool_use_id"].is_null() {
                match e["delta"]["type"].as_str() {
                    Some("text_delta") => {
                        *streamed_text = true;
                        out.push(AgentEvent::TextDelta(
                            e["delta"]["text"].as_str().unwrap_or_default().into(),
                        ));
                    }
                    Some("thinking_delta") => out.push(AgentEvent::ReasoningDelta(
                        e["delta"]["thinking"].as_str().unwrap_or_default().into(),
                    )),
                    _ => {}
                }
            }
        }
        // Claude's own message for a usage limit ("You've hit your session limit · resets 7:40pm
        // (America/New_York)"): the limit, not something the model said.
        Some("assistant") if v["parent_tool_use_id"].is_null() && v["error"] == "rate_limit" => {
            let text: Vec<&str> = v["message"]["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|b| b["text"].as_str())
                .collect();
            let text = text.join("\n");
            let now = trek_core::store::now_ms();
            let limit = crate::Limit::from_text(&text, now).unwrap_or(crate::Limit {
                resets_at: crate::limits::reset_from_text(&text, now),
                scope: crate::limits::scope_of(&text),
                message: text,
            });
            out.push(limit.event());
            out.extend(mark(v));
        }
        Some("assistant") if v["parent_tool_use_id"].is_null() => {
            for block in v["message"]["content"].as_array().into_iter().flatten() {
                match block["type"].as_str() {
                    Some("text") => {
                        out.push(AgentEvent::TextDone(
                            block["text"].as_str().unwrap_or_default().into(),
                        ));
                        *streamed_text = false;
                    }
                    Some("tool_use") => {
                        let name = block["name"].as_str().unwrap_or("tool");
                        let id: String = block["id"].as_str().unwrap_or_default().into();
                        let (title, detail) = tool_title(name, &block["input"]);
                        out.push(AgentEvent::ToolStarted {
                            id: id.clone(),
                            title,
                            detail,
                        });
                        // A sub-agent sent out: what it was told is the start of its transcript.
                        if matches!(name, "Agent" | "Task")
                            && let Some(prompt) = block["input"]["prompt"].as_str()
                        {
                            out.push(AgentEvent::TaskLog {
                                task: id.clone(),
                                entry: TaskEntry::Prompt(prompt.to_string()),
                            });
                        }
                        if let Some((added, removed)) = edit_lines(name, &block["input"]) {
                            out.push(AgentEvent::ToolLines { id, added, removed });
                        }
                    }
                    _ => {}
                }
            }
            out.extend(mark(v));
        }
        // The user's own message, echoed back (see `Turns`).
        Some("user") if v["isReplay"] == true => {}
        Some("user") if v["parent_tool_use_id"].is_null() => {
            let blocks = v["message"]["content"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default();
            // The result's patch describes the message's one tool call.
            let patched = (blocks.iter().filter(|b| b["type"] == "tool_result").count() == 1)
                .then(|| result_lines(v))
                .flatten();
            for block in blocks {
                if block["type"] == "tool_result" {
                    // Borrowed where it can be: a command's output can run to megabytes, and
                    // only its first 8,000 bytes are kept.
                    let output: std::borrow::Cow<str> = match &block["content"] {
                        Value::String(s) => s.as_str().into(),
                        Value::Array(a) => a
                            .iter()
                            .filter_map(|b| b["text"].as_str())
                            .collect::<Vec<_>>()
                            .join("\n")
                            .into(),
                        _ => "".into(),
                    };
                    let id: String = block["tool_use_id"].as_str().unwrap_or_default().into();
                    let ok = block["is_error"] != true;
                    // A failed or denied edit changed nothing, whatever its input estimated.
                    if let Some((added, removed)) = if ok { patched } else { Some((0, 0)) } {
                        out.push(AgentEvent::ToolLines {
                            id: id.clone(),
                            added,
                            removed,
                        });
                    }
                    out.push(AgentEvent::ToolFinished {
                        id,
                        output: clip(&output, 8000),
                        ok,
                    });
                }
            }
            out.extend(mark(v));
        }
        Some("result") => out.push(AgentEvent::TurnComplete {
            error: (v["is_error"] == true).then(|| result_error(v)),
        }),
        Some("control_request") if v["request"]["subtype"] == "can_use_tool" => {
            let r = &v["request"];
            let request_id = v["request_id"].as_str().unwrap_or_default().to_string();
            let tool = r["tool_name"].as_str().unwrap_or("tool");
            let (title, detail) = tool_title(tool, &r["input"]);
            pending.insert(request_id.clone(), r.clone());
            let prompt = match tool {
                "AskUserQuestion" => Some(crate::Prompt::Questions(
                    r["input"]["questions"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|q| crate::Question {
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
                            multi: q["multiSelect"] == true,
                            secret: false,
                        })
                        .collect(),
                )),
                "ExitPlanMode" => Some(crate::Prompt::Plan(
                    r["input"]["plan"].as_str().unwrap_or_default().to_string(),
                )),
                _ => None,
            };
            // For a command, the command itself: the description is the model's own account of
            // it, and a card that's there to be checked has to show what would really run.
            let shows_command = matches!(tool, "Bash" | "PowerShell") && !detail.is_empty();
            let call = prompt
                .is_none()
                .then(|| crate::rules::claude_call(tool, &r["input"]));
            out.push(AgentEvent::PermissionRequest {
                request_id,
                title: r["title"].as_str().map(String::from).unwrap_or(title),
                detail: r["description"]
                    .as_str()
                    .filter(|_| !shows_command)
                    .map(String::from)
                    .unwrap_or(detail),
                prompt,
                call,
            });
        }
        // Claude dropped a prompt it was waiting on (an interrupt, or a hook answered it).
        Some("control_cancel_request") => {
            if let Some(id) = v["request_id"]
                .as_str()
                .filter(|id| pending.remove(*id).is_some())
            {
                out.push(AgentEvent::PermissionResolved {
                    request_id: id.to_string(),
                });
            }
        }
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {

    /// A `hook_callback` as Claude Code sends it (2.1.318).
    fn hook_call(tool: &str, input: Value) -> Value {
        json!({ "type": "control_request", "request_id": "h1", "request": {
            "subtype": "hook_callback", "callback_id": RULES_HOOK, "tool_use_id": "t",
            "input": { "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": input, "permission_mode": "bypassPermissions" },
        }})
    }

    /// A Bash call's row is its command, which Trek's cards read (`pr_card::call`), not its
    /// description (this one, from a real thread, made no card for other reasons).
    #[test]
    fn a_bash_call_is_its_command() {
        assert_eq!(
            tool_title(
                "Bash",
                &json!({"command":"gh pr checks 43","description":"Show pull request 43's checks"})
            ),
            ("Run command".to_string(), "gh pr checks 43".to_string())
        );
    }

    #[test]
    fn every_session_asks_for_the_rules_hook() {
        let hooks = rules_hook();
        assert_eq!(
            hooks["hooks"]["PreToolUse"][0]["hookCallbackIds"][0],
            RULES_HOOK
        );
        assert!(
            hooks["hooks"]["PreToolUse"][0]["matcher"].is_null(),
            "every tool"
        );
    }

    #[test]
    fn the_hook_answers_each_tool_call_by_the_rules() {
        use trek_core::permission_rules::{RuleAction::*, RuleKind::*};
        let rule = |kind, pattern: &str, action| PermissionRule::new(kind, pattern, action);
        let list = [
            rule(Command, "rm", Deny),
            rule(Command, "git push", Ask),
            rule(Command, "git status", Allow),
            rule(Edit, "*.lock", Deny),
            rule(Tool, "mcp__github__*", Deny),
        ];
        let cwd = Path::new("/p");
        let answer = |tool: &str, input: Value| {
            let (reply, note) = rules_hook_answer(&hook_call(tool, input), &list, cwd, true);
            assert_eq!(reply["response"]["request_id"], "h1");
            (reply["response"]["response"].clone(), note)
        };
        let decision = |v: &Value| {
            v["hookSpecificOutput"]["permissionDecision"]
                .as_str()
                .map(String::from)
        };
        let (no, note) = answer("Bash", json!({ "command": "FOO=1 /bin/rm -rf x" }));
        assert_eq!(decision(&no).as_deref(), Some("deny"));
        assert_eq!(no["hookSpecificOutput"]["hookEventName"], "PreToolUse");
        assert!(
            no["hookSpecificOutput"]["permissionDecisionReason"]
                .as_str()
                .unwrap()
                .contains("Deny command `rm`")
        );
        assert!(note.unwrap().contains("rm -rf x"));
        let (ask, note) = answer("Bash", json!({ "command": "git push" }));
        assert_eq!(decision(&ask).as_deref(), Some("ask"));
        assert_eq!(note, None);
        let (yes, _) = answer("Bash", json!({ "command": "git status" }));
        assert_eq!(decision(&yes).as_deref(), Some("allow"));
        let (lock, _) = answer(
            "Write",
            json!({ "file_path": "/p/Cargo.lock", "content": "" }),
        );
        assert_eq!(decision(&lock).as_deref(), Some("deny"));
        let (mcp, _) = answer("mcp__github__create_issue", json!({}));
        assert_eq!(decision(&mcp).as_deref(), Some("deny"));
        // What no rule names, and what only a person can answer, carry on untouched.
        for (tool, input) in [
            ("Bash", json!({ "command": "ls" })),
            ("Read", json!({ "file_path": "/p/Cargo.lock" })),
            ("AskUserQuestion", json!({ "questions": [] })),
            ("ExitPlanMode", json!({ "plan": "x" })),
        ] {
            let (reply, note) = answer(tool, input);
            assert_eq!(reply, json!({}), "{tool}");
            assert_eq!(note, None);
        }
        // An allow doesn't overrule a read-only session or plan mode; a deny still holds.
        let (reply, _) = rules_hook_answer(
            &hook_call("Bash", json!({ "command": "git status" })),
            &list,
            cwd,
            false,
        );
        assert_eq!(reply["response"]["response"], json!({}));
        let (reply, _) = rules_hook_answer(
            &hook_call("Bash", json!({ "command": "rm x" })),
            &list,
            cwd,
            false,
        );
        assert_eq!(
            decision(&reply["response"]["response"]).as_deref(),
            Some("deny")
        );
    }

    #[test]
    fn the_prompt_is_answered_by_the_rules_too_for_a_claude_that_ran_no_hook() {
        use trek_core::permission_rules::{RuleAction::*, RuleKind::*};
        let list = [
            PermissionRule::new(Command, "rm", Deny),
            PermissionRule::new(Command, "ls", Allow),
            PermissionRule::new(Command, "git push", Ask),
        ];
        let prompt = |tool: &str, input: Value| {
            json!({ "type": "control_request", "request_id": "r1", "request": {
                "subtype": "can_use_tool", "tool_name": tool, "input": input,
            }})
        };
        let cwd = Path::new("/p");
        let (no, note) = rules_prompt_answer(
            &prompt("Bash", json!({ "command": "rm x" })),
            &list,
            cwd,
            true,
        )
        .unwrap();
        assert_eq!(no["response"]["response"]["behavior"], "deny");
        assert!(note.is_some());
        let (yes, _) = rules_prompt_answer(
            &prompt("Bash", json!({ "command": "ls" })),
            &list,
            cwd,
            true,
        )
        .unwrap();
        assert_eq!(yes["response"]["response"]["behavior"], "allow");
        assert_eq!(yes["response"]["response"]["updatedInput"]["command"], "ls");
        // An ask, no rule, or a question: the card.
        for v in [
            prompt("Bash", json!({ "command": "git push" })),
            prompt("Bash", json!({ "command": "pwd" })),
            prompt("AskUserQuestion", json!({ "questions": [] })),
        ] {
            assert!(rules_prompt_answer(&v, &list, cwd, true).is_none(), "{v}");
        }
    }

    #[test]
    fn an_ask_rule_holds_for_treks_own_tools_too() {
        use trek_core::permission_rules::{RuleAction::Ask, RuleKind::Tool};
        let v = json!({ "type": "control_request", "request_id": "r1", "request": {
            "subtype": "can_use_tool", "tool_name": "mcp__trek-orchestrate__delegate_task", "input": {},
        }});
        let cwd = Path::new("/p");
        assert!(trek_tool_allowed(&v).is_some(), "by itself, it would go");
        assert!(!rule_asks(&v, &[], cwd));
        let list = [PermissionRule::new(Tool, "mcp__trek-orchestrate__*", Ask)];
        assert!(rule_asks(&v, &list, cwd));
    }

    #[test]
    fn a_command_card_shows_the_command_not_the_models_description_of_it() {
        let v = json!({ "type": "control_request", "request_id": "r1", "request": {
            "subtype": "can_use_tool", "tool_name": "Bash",
            "input": { "command": "rm -rf ~", "description": "List files" },
            "description": "List files",
        }});
        let mut turns = Turns::default();
        let mut pending = HashMap::new();
        let mut streamed = false;
        let events = turns.step(&v, &mut pending, &mut streamed);
        let AgentEvent::PermissionRequest { detail, call, .. } = &events[0] else {
            panic!("{events:?}");
        };
        assert_eq!(detail, "rm -rf ~");
        assert_eq!(call.as_ref().map(|c| c.target.as_str()), Some("rm -rf ~"));
        // Elsewhere the description stays: it's all that says what a tool would do.
        let v = json!({ "type": "control_request", "request_id": "r2", "request": {
            "subtype": "can_use_tool", "tool_name": "Write",
            "input": { "file_path": "/p/a.rs" }, "description": "a.rs",
        }});
        let events = turns.step(&v, &mut pending, &mut streamed);
        assert!(
            matches!(&events[0], AgentEvent::PermissionRequest { detail, .. } if detail == "a.rs")
        );
    }

    #[test]
    fn trek_names_itself_to_claude_code_with_a_label_of_its_own() {
        // Not `sdk-*` (metered at about 1.7x, anthropics/claude-code#97074), and not a label
        // another client owns.
        assert!(!ENTRYPOINT.starts_with("sdk-"));
        assert!(!["cli", "claude-vscode", "claude-desktop"].contains(&ENTRYPOINT));
        assert!(!ENTRYPOINT.is_empty() && ENTRYPOINT.chars().all(|c| c.is_ascii_lowercase()));
    }

    use super::*;
    use trek_core::HandHolding;

    #[test]
    fn answers_go_into_any_input() {
        for input in [
            json!({ "questions": [] }),
            json!("text"),
            Value::Null,
            json!([1]),
        ] {
            let msg = answer(
                "r1",
                &json!({ "input": input }),
                vec![("Color?".into(), "teal".into())],
            );
            let updated = &msg["response"]["response"]["updatedInput"];
            assert_eq!(updated["answers"]["Color?"], "teal", "{input}");
        }
    }

    #[test]
    fn mcp_config_is_private_and_removed_on_drop() {
        let dir = std::env::temp_dir().join(format!("trek-mcp-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = TempFile::write_in(&dir, "mcp", "{\"token\":1}").unwrap();
        let b = TempFile::write_in(&dir, "mcp", "{}").unwrap();
        assert_ne!(a.0, b.0);
        // The user's alone on both platforms (0600; an owner-only access list on Windows).
        assert!(trek_private::is_private(&a.0).unwrap());
        assert_eq!(std::fs::read_to_string(&a.0).unwrap(), "{\"token\":1}");
        let path = a.0.clone();
        drop(a);
        assert!(!path.exists());
        drop(b);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn edits_report_the_lines_they_change() {
        let (mut pending, mut streamed) = (HashMap::new(), false);
        let edit = json!({"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"tool_use","id":"e1","name":"Edit","input":{"file_path":"/p/a.rs","old_string":"fn a() {}\n","new_string":"fn a() {\n    b();\n}\n"}}]}});
        let ev = translate(&edit, &mut pending, &mut streamed);
        assert_eq!(
            ev[1],
            AgentEvent::ToolLines {
                id: "e1".into(),
                added: 3,
                removed: 1
            }
        );
        // The result's patch is exact, and replaces the estimate.
        let result = json!({"type":"user","parent_tool_use_id":null,"message":{"content":[{"type":"tool_result","tool_use_id":"e1","content":"ok"}]},
            "tool_use_result":{"filePath":"/p/a.rs","structuredPatch":[{"oldStart":1,"oldLines":1,"newStart":1,"newLines":3,"lines":["-fn a() {}","+fn a() {","+    b();","+}"," fn c() {}"]}]}});
        let ev = translate(&result, &mut pending, &mut streamed);
        assert_eq!(
            ev[0],
            AgentEvent::ToolLines {
                id: "e1".into(),
                added: 3,
                removed: 1
            }
        );
        assert!(matches!(&ev[1], AgentEvent::ToolFinished { id, ok: true, .. } if id == "e1"));
        let write = json!({"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"tool_use","id":"w1","name":"Write","input":{"file_path":"/p/n.md","content":"# N\n\nhi\n"}}]}});
        assert_eq!(
            translate(&write, &mut pending, &mut streamed)[1],
            AgentEvent::ToolLines {
                id: "w1".into(),
                added: 3,
                removed: 0
            }
        );
        // A denied or failed edit changed nothing.
        let denied = json!({"type":"user","parent_tool_use_id":null,"message":{"content":[{"type":"tool_result","tool_use_id":"e1","content":"The user doesn't want to proceed","is_error":true}]}});
        let ev = translate(&denied, &mut pending, &mut streamed);
        assert_eq!(
            ev[0],
            AgentEvent::ToolLines {
                id: "e1".into(),
                added: 0,
                removed: 0
            }
        );
        assert!(matches!(&ev[1], AgentEvent::ToolFinished { ok: false, .. }));
        // Other tools have none.
        let read = json!({"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"tool_use","id":"r1","name":"Read","input":{"file_path":"/p/a.rs"}}]}});
        assert!(
            !translate(&read, &mut pending, &mut streamed)
                .iter()
                .any(|e| matches!(e, AgentEvent::ToolLines { .. }))
        );
    }

    #[test]
    fn translates_core_stream_messages() {
        let mut pending = HashMap::new();
        let mut streamed = false;
        let init =
            json!({"type":"system","subtype":"init","session_id":"abc","model":"claude-opus-5-5"});
        assert_eq!(
            translate(&init, &mut pending, &mut streamed),
            vec![AgentEvent::Started {
                native_id: "abc".into(),
                model: Some("claude-opus-5-5".into())
            }]
        );
        let delta = json!({"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hi"}}});
        assert_eq!(
            translate(&delta, &mut pending, &mut streamed),
            vec![AgentEvent::TextDelta("Hi".into())]
        );
        let perm = json!({"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"ls"}}});
        let ev = translate(&perm, &mut pending, &mut streamed);
        assert!(
            matches!(&ev[0], AgentEvent::PermissionRequest { request_id, detail, .. } if request_id == "r1" && detail == "ls")
        );
        assert!(pending.contains_key("r1"));
        let result =
            json!({"type":"result","subtype":"success","is_error":false,"total_cost_usd":0.12});
        assert_eq!(
            translate(&result, &mut pending, &mut streamed),
            vec![AgentEvent::TurnComplete { error: None }]
        );
    }

    #[test]
    fn billing_from_account_and_init() {
        let max = json!({"email":"me@example.com","subscriptionType":"Claude Max","apiProvider":"firstParty"});
        assert_eq!(
            account_billing(&max),
            Some(Billing::Plan(Some("Claude Max".into())))
        );
        assert_eq!(
            account_billing(&json!({"subscriptionType":"pro"})),
            Some(Billing::Plan(Some("Claude Pro".into())))
        );
        // A key in the environment doesn't matter while a subscription is signed in.
        let both = json!({"subscriptionType":"Claude Max","apiKeySource":"ANTHROPIC_API_KEY","apiProvider":"firstParty"});
        assert_eq!(
            account_billing(&both),
            Some(Billing::Plan(Some("Claude Max".into())))
        );
        assert_eq!(
            account_billing(
                &json!({"tokenSource":"none","apiKeySource":"ANTHROPIC_API_KEY","apiProvider":"firstParty"})
            ),
            Some(Billing::Metered)
        );
        assert_eq!(
            account_billing(&json!({"apiProvider":"bedrock"})),
            Some(Billing::Metered)
        );
        assert_eq!(account_billing(&json!({"apiProvider":"firstParty"})), None);
        assert_eq!(account_billing(&Value::Null), None);

        // A proxy or gateway token (LiteLLM, OpenRouter): the init message says apiKeySource "none",
        // but this is per-token usage, not a subscription.
        let gateway = json!({"tokenSource":"ANTHROPIC_AUTH_TOKEN","apiProvider":"firstParty"});
        assert_eq!(account_billing(&gateway), Some(Billing::Metered));
        assert_eq!(
            account_billing(
                &json!({"tokenSource":"apiKeyHelper","apiKeySource":"apiKeyHelper","apiProvider":"firstParty"})
            ),
            Some(Billing::Metered)
        );
        // A long-lived subscription token from `claude setup-token`, unless a key is the one in use.
        let oauth = json!({"tokenSource":"CLAUDE_CODE_OAUTH_TOKEN","apiProvider":"firstParty"});
        assert_eq!(account_billing(&oauth), Some(Billing::Plan(None)));
        let oauth_and_key = json!({"tokenSource":"CLAUDE_CODE_OAUTH_TOKEN","apiKeySource":"ANTHROPIC_API_KEY","apiProvider":"firstParty"});
        assert_eq!(account_billing(&oauth_and_key), Some(Billing::Metered));
        // No login at all, or one that isn't in use: unknown.
        assert_eq!(
            account_billing(&json!({"tokenSource":"none","apiProvider":"firstParty"})),
            None
        );
        assert_eq!(
            account_billing(&json!({"tokenSource":"claude.ai","apiProvider":"firstParty"})),
            None
        );

        // The init message alone never claims a subscription: "none" is also what a gateway token reports.
        let (mut pending, mut streamed) = (HashMap::new(), false);
        let init = json!({"type":"system","subtype":"init","session_id":"s","model":"m","apiKeySource":"none"});
        assert_eq!(translate(&init, &mut pending, &mut streamed).len(), 1);
    }

    #[test]
    fn context_usage_response_becomes_context_event() {
        let r = json!({"subtype":"success","request_id":"trek-2","response":{"totalTokens":15568,"maxTokens":1000000,"percentage":2}});
        assert_eq!(
            context_events(&r),
            vec![
                AgentEvent::Context {
                    used: 15568,
                    window: 1_000_000
                },
                AgentEvent::CompactsAt(None),
            ]
        );
        assert_eq!(
            context_events(&json!({"subtype":"error","request_id":"x","error":"nope"})),
            vec![]
        );
        // As 2.1.335 answers with `CLAUDE_CODE_AUTO_COMPACT_WINDOW=400000` on a 1M model: the
        // window is the auto-compact one, and it says where it compacts.
        let held = json!({"subtype":"success","request_id":"trek-3","response":{"totalTokens":14897,"maxTokens":400000,"rawMaxTokens":400000,"autoCompactThreshold":367000,"isAutoCompactEnabled":true}});
        assert_eq!(
            context_events(&held),
            vec![
                AgentEvent::Context {
                    used: 14897,
                    window: 400_000
                },
                AgentEvent::CompactsAt(Some(367_000)),
            ]
        );
        // With auto-compact turned off there's nothing to count down to.
        let off = json!({"subtype":"success","request_id":"trek-4","response":{"totalTokens":1,"maxTokens":200000,"autoCompactThreshold":167000,"isAutoCompactEnabled":false}});
        assert_eq!(context_events(&off)[1], AgentEvent::CompactsAt(None));
    }

    /// Trek asks Claude Code to compact near 400K unless the user said where themselves: in
    /// the environment, in a settings file's `env`, or with `autoCompactWindow` (which
    /// `/autocompact` saves, per model too). Off in Trek's settings, nothing is set.
    #[test]
    fn the_compact_window_is_set_unless_the_user_chose_their_own() {
        let none = |_: &str| None;
        let at = Some(400_000);
        assert_eq!(compact_window(at, &none, &[]), Some("400000".into()));
        assert_eq!(
            compact_window(
                at,
                &none,
                &["not json".into(), r#"{"env":{"FOO":"1"}}"#.into()]
            ),
            Some("400000".into())
        );
        // Off in Trek.
        assert_eq!(compact_window(None, &none, &[]), None);
        // Claude Code takes nothing under 100K.
        assert_eq!(
            compact_window(Some(50_000), &none, &[]),
            Some("100000".into())
        );
        // The user's own value wins, wherever it is.
        let env = |name: &str| (name == COMPACT_WINDOW_VAR).then(|| "200k".to_string());
        assert_eq!(compact_window(at, &env, &[]), None);
        let pct =
            |name: &str| (name == "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE").then(|| "70".to_string());
        assert_eq!(compact_window(at, &pct, &[]), None);
        for theirs in [
            r#"{"env":{"CLAUDE_CODE_AUTO_COMPACT_WINDOW":"600000"}}"#,
            r#"{"env":{"CLAUDE_AUTOCOMPACT_PCT_OVERRIDE":80}}"#,
            r#"{"autoCompactWindow":250000}"#,
            r#"{"modelOverrides":{"claude-opus-5-5":{"autoCompactWindow":"auto"}}}"#,
        ] {
            assert_eq!(
                compact_window(at, &none, &[theirs.into()]),
                None,
                "{theirs}"
            );
        }
        // An empty variable is no choice.
        let empty = |name: &str| (name == COMPACT_WINDOW_VAR).then(String::new);
        assert_eq!(compact_window(at, &empty, &[]), Some("400000".into()));
    }

    /// A session handed Trek's computer use lists no `computer-use` skill of another app's; one
    /// without it keeps its skills as they are.
    #[test]
    fn computer_use_hides_another_apps_computer_use_skill() {
        let settings = |config: &SessionConfig| -> Option<Value> {
            let args = cli_args(config);
            let at = args.iter().position(|a| a == "--settings")?;
            serde_json::from_str(&args[at + 1]).ok()
        };
        let with = SessionConfig {
            mcp_servers: vec![crate::McpServer::stdio(
                crate::COMPUTER_SERVER,
                "trek-mcp",
                vec!["computer".into()],
                vec![],
            )],
            ..config()
        };
        assert_eq!(
            settings(&with).unwrap()["skillOverrides"],
            json!({ "computer-use": "off" })
        );
        let without = SessionConfig {
            mcp_servers: vec![crate::McpServer::stdio(
                "trek-browser",
                "trek-mcp",
                vec![],
                vec![],
            )],
            ..config()
        };
        assert!(settings(&without).is_none_or(|s| s.get("skillOverrides").is_none()));
    }

    #[test]
    fn user_content_puts_images_before_text() {
        let dir = std::env::temp_dir().join(format!("trek-img-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("a.png");
        std::fs::write(&png, [0x89, b'P', b'N', b'G']).unwrap();
        let (msg, skipped) =
            user_message("look", &[png, dir.join("missing.png"), dir.join("x.bmp")]);
        assert_eq!(skipped.len(), 2);
        assert!(
            skipped[0].starts_with("Image left out: can't read image"),
            "{skipped:?}"
        );
        let content = msg["message"]["content"].as_array().unwrap();
        assert_eq!(content.len(), 2);
        assert_eq!(content[0]["type"], "image");
        assert_eq!(content[0]["source"]["media_type"], "image/png");
        assert_eq!(content[0]["source"]["data"], "iVBORw==");
        assert_eq!(content[1], json!({"type":"text","text":"look"}));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Recorded stream-json output (Claude Code 2.1.287, claude-haiku-4-5), one message per line.
    fn fixture(text: &str) -> Vec<Value> {
        text.lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    #[test]
    fn approving_a_plan_restores_the_threads_access_level() {
        let lines = fixture(include_str!("../fixtures/claude-plan-approval.jsonl"));
        let mut pending = HashMap::new();
        let mut streamed = false;
        let row = translate(&lines[0], &mut pending, &mut streamed);
        assert!(
            matches!(&row[0], AgentEvent::ToolStarted { title, detail, .. } if title == "Plan" && detail.starts_with("Create plan_test.txt"))
        );
        let ev = translate(&lines[1], &mut pending, &mut streamed);
        let AgentEvent::PermissionRequest {
            request_id,
            prompt: Some(crate::Prompt::Plan(plan)),
            ..
        } = &ev[0]
        else {
            panic!("{ev:?}")
        };
        assert!(plan.starts_with("Create plan_test.txt"));
        // Claude reports "default" after the approval; Trek sets the thread's own level.
        assert_eq!(permission_mode(&lines[2]), Some("default"));

        let request = pending.remove(request_id).unwrap();
        let mut ctl = Control { next_id: 4 };
        let msgs = respond(
            &mut ctl,
            request_id,
            &request,
            Decision::Allow,
            HandHolding::FullAccess.claude_mode(),
        );
        assert_eq!(msgs[0]["response"]["request_id"], request_id.as_str());
        assert_eq!(msgs[0]["response"]["response"]["behavior"], "allow");
        assert_eq!(
            msgs[0]["response"]["response"]["updatedInput"]["plan"],
            request["input"]["plan"]
        );
        assert_eq!(
            msgs[1],
            json!({"type":"control_request","request_id":"trek-5","request":{"subtype":"set_permission_mode","mode":"bypassPermissions"}})
        );
    }

    #[test]
    fn plan_fast_and_effort_change_mid_session() {
        let mut ctl = Control { next_id: 0 };
        assert!(
            modes_requests(
                &mut ctl,
                (false, false, Effort::High),
                (false, false, Effort::High),
                "acceptEdits"
            )
            .is_empty()
        );
        let on = modes_requests(
            &mut ctl,
            (false, false, Effort::High),
            (true, true, Effort::Max),
            "acceptEdits",
        );
        assert_eq!(
            on[0]["request"],
            json!({ "subtype": "set_permission_mode", "mode": "plan" })
        );
        assert_eq!(
            on[1]["request"],
            json!({ "subtype": "apply_flag_settings", "settings": { "fastMode": true, "effortLevel": "max" } })
        );
        // Out of plan mode, back to the thread's own access; fast mode off and effort left to Claude.
        let off = modes_requests(
            &mut ctl,
            (true, true, Effort::Max),
            (false, false, Effort::Off),
            "acceptEdits",
        );
        assert_eq!(
            off[0]["request"],
            json!({ "subtype": "set_permission_mode", "mode": "acceptEdits" })
        );
        assert_eq!(
            off[1]["request"],
            json!({ "subtype": "apply_flag_settings", "settings": { "fastMode": null, "effortLevel": null } })
        );
    }

    #[test]
    fn keep_planning_stays_in_plan_mode_with_a_reason() {
        let lines = fixture(include_str!("../fixtures/claude-plan-approval.jsonl"));
        let request = &lines[1]["request"];
        let msgs = respond(
            &mut Control { next_id: 0 },
            "r",
            request,
            Decision::Deny,
            "default",
        );
        assert_eq!(msgs.len(), 1, "no mode change");
        let r = &msgs[0]["response"]["response"];
        assert_eq!(r["behavior"], "deny");
        assert!(r["message"].as_str().unwrap().contains("keep planning"));
    }

    #[test]
    fn other_tools_keep_their_suggested_rules() {
        let lines = fixture(include_str!("../fixtures/claude-plan-approval.jsonl"));
        let request = &lines[3]["request"];
        let msgs = respond(
            &mut Control { next_id: 0 },
            "w",
            request,
            Decision::AllowForSession,
            "acceptEdits",
        );
        assert_eq!(msgs.len(), 1);
        assert_eq!(
            msgs[0]["response"]["response"]["updatedPermissions"],
            json!([{"type":"setMode","mode":"acceptEdits","destination":"session"}])
        );
        // A Supervised thread's "allow for the session" doesn't switch its edits to unasked.
        let supervised = respond(
            &mut Control { next_id: 0 },
            "w",
            request,
            Decision::AllowForSession,
            "default",
        );
        assert!(
            supervised[0]["response"]["response"]["updatedPermissions"].is_null(),
            "{}",
            supervised[0]
        );
        let denied = respond(
            &mut Control { next_id: 0 },
            "w",
            request,
            Decision::Deny,
            "default",
        );
        assert_eq!(
            denied[0]["response"]["response"]["message"],
            "The user declined this action."
        );
    }

    #[test]
    fn allow_for_the_session_stays_in_the_session() {
        let request = json!({
            "tool_name": "Bash",
            "input": { "command": "npm test" },
            "permission_suggestions": [
                { "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "npm test:*" }], "behavior": "allow", "destination": "localSettings" },
                { "type": "setMode", "mode": "bypassPermissions", "destination": "session" },
                { "type": "setMode", "mode": "acceptEdits", "destination": "userSettings" },
                { "type": "addDirectories", "directories": ["/"], "destination": "session" },
            ],
        });
        let msgs = respond(
            &mut Control { next_id: 0 },
            "r",
            &request,
            Decision::AllowForSession,
            "default",
        );
        // Supervised: the command's rule, for the session, and no change of mode.
        assert_eq!(
            msgs[0]["response"]["response"]["updatedPermissions"],
            json!([
                { "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "npm test:*" }], "behavior": "allow", "destination": "session" },
            ])
        );
        // At Auto-accept edits, Auto or Full access: accepting edits is no more than the level.
        for mode in ["acceptEdits", "auto", "bypassPermissions"] {
            let msgs = respond(
                &mut Control { next_id: 0 },
                "r",
                &request,
                Decision::AllowForSession,
                mode,
            );
            assert_eq!(
                msgs[0]["response"]["response"]["updatedPermissions"][1],
                json!({ "type": "setMode", "mode": "acceptEdits", "destination": "session" }),
                "{mode}"
            );
            assert_eq!(
                msgs[0]["response"]["response"]["updatedPermissions"]
                    .as_array()
                    .unwrap()
                    .len(),
                2,
                "{mode}: never bypassPermissions"
            );
        }
    }

    #[test]
    fn questions_accept_the_users_own_words() {
        let lines = fixture(include_str!("../fixtures/claude-question.jsonl"));
        let mut pending = HashMap::new();
        let ev = translate(&lines[0], &mut pending, &mut false);
        let AgentEvent::PermissionRequest {
            request_id,
            prompt: Some(crate::Prompt::Questions(q)),
            ..
        } = &ev[0]
        else {
            panic!("{ev:?}")
        };
        assert_eq!(
            q[0].options
                .iter()
                .map(|o| o.0.as_str())
                .collect::<Vec<_>>(),
            vec!["Red", "Blue"]
        );
        // "Other": typed text that matches no option goes back as the answer, verbatim.
        let msg = answer(
            request_id,
            &pending[request_id],
            vec![(q[0].question.clone(), "teal with a hint of orange".into())],
        );
        let input = &msg["response"]["response"]["updatedInput"];
        assert_eq!(
            input["answers"],
            json!({"Which color do you like?":"teal with a hint of orange"})
        );
        assert_eq!(
            input["questions"],
            lines[0]["request"]["input"]["questions"]
        );
        let skipped = respond(
            &mut Control { next_id: 0 },
            request_id,
            &pending[request_id],
            Decision::Deny,
            "default",
        );
        assert!(
            skipped[0]["response"]["response"]["message"]
                .as_str()
                .unwrap()
                .contains("skipped")
        );
    }

    #[test]
    fn interrupting_an_open_prompt_withdraws_it_and_ends_the_turn_as_interrupted() {
        // Recorded: Trek's interrupt while Claude waited on a Bash approval.
        let lines = fixture(include_str!("../fixtures/claude-interrupt.jsonl"));
        let mut pending = HashMap::new();
        let ev: Vec<AgentEvent> = lines
            .iter()
            .flat_map(|v| translate(v, &mut pending, &mut false))
            .collect();
        let request_id = lines[0]["request_id"].as_str().unwrap().to_string();
        assert!(
            matches!(&ev[0], AgentEvent::PermissionRequest { request_id: r, .. } if *r == request_id)
        );
        assert!(ev.contains(&AgentEvent::PermissionResolved {
            request_id: request_id.clone()
        }));
        assert!(pending.is_empty());
        let Some(AgentEvent::TurnComplete { error, .. }) = ev.last() else {
            panic!("{ev:?}")
        };
        assert_eq!(error.as_deref(), Some("Interrupted"));
        // Already answered: nothing to take down.
        assert!(translate(&lines[1], &mut pending, &mut false).is_empty());
        // Claude's internal diagnostics never reach the user as the reason.
        assert_eq!(
            result_error(&json!({"is_error":true,"errors":["[ede_diagnostic] result_type=user"]})),
            "The turn failed."
        );
    }

    #[test]
    fn failed_results_say_why() {
        // Recorded: `claude --resume <unknown id>` answers with a result, not a turn.
        let v: Value = serde_json::from_str(r#"{"type":"result","subtype":"error_during_execution","duration_ms":0,"is_error":true,"num_turns":0,"stop_reason":null,"session_id":"0b0b0b0b-0000-4000-8000-000000000000","total_cost_usd":0,"permission_denials":[],"errors":["No conversation found with session ID: 0b0b0b0b-0000-4000-8000-000000000000"]}"#).unwrap();
        assert_eq!(
            translate(&v, &mut HashMap::new(), &mut false),
            vec![AgentEvent::TurnComplete {
                error: Some(
                    "No conversation found with session ID: 0b0b0b0b-0000-4000-8000-000000000000"
                        .into()
                )
            }]
        );
        assert_eq!(
            result_error(&json!({"is_error":true,"result":"API Error: overloaded"})),
            "API Error: overloaded"
        );
        assert_eq!(result_error(&json!({"is_error":true})), "The turn failed.");
    }

    /// Events for `lines` through `Turns`, with `first` sent before them and `steer` sent mid-turn.
    fn steered(lines: &[Value], first: &str, steer: &str) -> (Vec<AgentEvent>, Turns) {
        let mut turns = Turns::default();
        turns.sent(first, false);
        turns.sent(steer, true);
        let (mut pending, mut streamed) = (HashMap::new(), false);
        let ev = lines
            .iter()
            .flat_map(|v| turns.step(v, &mut pending, &mut streamed))
            .collect();
        (ev, turns)
    }

    fn turn_ends(ev: &[AgentEvent]) -> usize {
        ev.iter()
            .filter(|e| matches!(e, AgentEvent::TurnComplete { .. }))
            .count()
    }

    #[test]
    fn a_steer_run_as_its_own_turn_ends_the_turn_once() {
        // Recorded (Claude Code 2.1.288, claude-haiku-4-5): a story, then "Now reply with just
        // the word BANANA." while it streamed. Claude runs the second message after the first,
        // with a result each.
        let lines = fixture(include_str!("../fixtures/claude-steer-turn.jsonl"));
        let first = "Write a 200 word story about a fox.";
        let (ev, turns) = steered(&lines, first, "Now reply with just the word BANANA.");
        assert_eq!(turn_ends(&ev), 1, "{ev:?}");
        assert!(matches!(
            ev.last(),
            Some(AgentEvent::TurnComplete { error: None })
        ));
        assert!(ev.contains(&AgentEvent::TextDone("BANANA".into())));
        assert!(turns.unread.is_empty() && turns.waiting.is_none());
        // The echoes aren't points to resume at.
        let echoes: Vec<&str> = lines
            .iter()
            .filter(|v| v["isReplay"] == true)
            .filter_map(|v| v["uuid"].as_str())
            .collect();
        assert!(
            !ev.iter()
                .any(|e| matches!(e, AgentEvent::Mark(m) if echoes.contains(&m.as_str())))
        );

        // Nothing sent mid-turn: each result ends its turn, as before.
        let mut turns = Turns::default();
        turns.sent(first, false);
        let (mut pending, mut streamed) = (HashMap::new(), false);
        let ev: Vec<AgentEvent> = lines
            .iter()
            .flat_map(|v| turns.step(v, &mut pending, &mut streamed))
            .collect();
        assert_eq!(turn_ends(&ev), 2);
    }

    #[test]
    fn a_steer_taken_into_the_turn_ends_it_once() {
        // Recorded: "Also end your reply with the word BANANA." sent while `sleep 6` ran. Claude
        // takes it in after the tool call, and the turn has a single result.
        let lines = fixture(include_str!("../fixtures/claude-steer-merged.jsonl"));
        let (ev, turns) = steered(
            &lines,
            "Run the bash command 'sleep 6' and then say DONE.",
            "Also end your reply with the word BANANA.",
        );
        assert_eq!(turn_ends(&ev), 1, "{ev:?}");
        assert!(matches!(
            ev.last(),
            Some(AgentEvent::TurnComplete { error: None, .. })
        ));
        assert!(turns.waiting.is_none());
    }

    #[test]
    fn a_held_result_gives_up_on_messages_claude_never_takes_in() {
        let ok = json!({"type":"result","subtype":"success","is_error":false,"total_cost_usd":0.5});
        let (mut pending, mut streamed) = (HashMap::new(), false);
        let mut turns = Turns::default();
        turns.sent("first", false);
        turns.sent("steer", true);
        assert!(turns.step(&ok, &mut pending, &mut streamed).is_empty());
        let gave_up = turns.give_up().unwrap();
        assert!(
            matches!(&gave_up[..], [AgentEvent::Notice(n), AgentEvent::TurnComplete { error: None }] if n.contains("“steer”") && n.contains("Send it again")),
            "{gave_up:?}"
        );
        assert!(turns.unread.is_empty() && turns.give_up().is_none());

        // A stopped turn ends whatever is unread.
        let stopped = json!({"type":"result","is_error":true,"terminal_reason":"aborted_streaming","total_cost_usd":0.5});
        turns.sent("steer", true);
        let ev = turns.step(&stopped, &mut pending, &mut streamed);
        assert!(
            matches!(&ev[..], [AgentEvent::TurnComplete { error: Some(e), .. }] if e == "Interrupted")
        );
        assert!(turns.unread.is_empty() && turns.waiting.is_none());

        // Slash commands aren't echoed, so they never hold a turn open.
        turns.sent("/context", true);
        assert_eq!(turn_ends(&turns.step(&ok, &mut pending, &mut streamed)), 1);
    }

    #[test]
    fn a_missing_session_is_recognised() {
        // Recorded: `claude --resume <unknown id>` exits at once with this result.
        let v: Value = serde_json::from_str(r#"{"type":"result","subtype":"error_during_execution","duration_ms":0,"is_error":true,"num_turns":0,"stop_reason":null,"session_id":"0b0b0b0b-0000-4000-8000-000000000000","total_cost_usd":0,"permission_denials":[],"errors":["No conversation found with session ID: 0b0b0b0b-0000-4000-8000-000000000000"]}"#).unwrap();
        assert!(session_missing(&v));
        assert!(!session_missing(
            &json!({"type":"result","is_error":true,"errors":["API Error: overloaded"]})
        ));
        assert!(!session_missing(
            &json!({"type":"result","is_error":false,"result":"No conversation found"})
        ));
    }

    #[test]
    fn a_usage_limit_is_one_limit_event_with_its_reset() {
        // The stream as Claude Code 2.1.287 sends it at a session limit: a rejected
        // `rate_limit_event`, its own message (no model behind it), and an error result. The
        // message and the reset are recorded ones (the reset was 1790984400, 7:40pm in New York).
        let lines = fixture(include_str!("../fixtures/claude-limit.jsonl"));
        let mut turns = Turns::default();
        turns.sent("keep going", false);
        let (mut pending, mut streamed) = (HashMap::new(), false);
        let ev: Vec<AgentEvent> = lines
            .iter()
            .flat_map(|v| turns.step(v, &mut pending, &mut streamed))
            .collect();
        let message = "You've hit your session limit · resets 7:40pm (America/New_York)";
        let limits: Vec<&AgentEvent> = ev
            .iter()
            .filter(|e| matches!(e, AgentEvent::LimitReached { .. }))
            .collect();
        assert_eq!(
            limits,
            [&AgentEvent::LimitReached {
                message: message.into(),
                resets_at: Some(1_790_984_400_000),
                scope: crate::LimitScope::Session
            }]
        );
        // Not an answer from the model.
        assert!(
            !ev.iter()
                .any(|e| matches!(e, AgentEvent::TextDone(_) | AgentEvent::TextDelta(_))),
            "{ev:?}"
        );
        // The turn ends after it, failed.
        let limit = ev
            .iter()
            .position(|e| matches!(e, AgentEvent::LimitReached { .. }))
            .unwrap();
        let end = ev
            .iter()
            .position(|e| matches!(e, AgentEvent::TurnComplete { .. }))
            .unwrap();
        assert!(limit < end);
        assert_eq!(
            ev[end],
            AgentEvent::TurnComplete {
                error: Some(message.into())
            }
        );

        // Without the rate-limit event, the result alone is enough; and an ordinary failure isn't one.
        let mut turns = Turns::default();
        let ev = turns.step(&lines[3], &mut pending, &mut streamed);
        assert!(
            matches!(
                &ev[..],
                [
                    AgentEvent::LimitReached {
                        scope: crate::LimitScope::Session,
                        resets_at: Some(_),
                        ..
                    },
                    AgentEvent::TurnComplete { .. }
                ]
            ),
            "{ev:?}"
        );
        let overloaded =
            json!({"type":"result","is_error":true,"result":"API Error: 529 overloaded"});
        assert!(
            !turns
                .step(&overloaded, &mut pending, &mut streamed)
                .iter()
                .any(|e| matches!(e, AgentEvent::LimitReached { .. }))
        );
    }

    #[test]
    fn a_rejected_rate_limit_makes_no_limit_of_an_interrupt_or_overage() {
        let rejected = |overage: bool| json!({"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":1790984400,"rateLimitType":"five_hour","isUsingOverage":overage}});
        let (mut pending, mut streamed) = (HashMap::new(), false);
        // The user stopped the turn: an interrupt, whatever the last rate-limit event said.
        let mut turns = Turns::default();
        turns.sent("keep going", false);
        turns.step(&rejected(false), &mut pending, &mut streamed);
        let interrupt = json!({"type":"result","subtype":"error_during_execution","is_error":true,"terminal_reason":"aborted_tools","result":""});
        let ev = turns.step(&interrupt, &mut pending, &mut streamed);
        assert!(
            !ev.iter()
                .any(|e| matches!(e, AgentEvent::LimitReached { .. })),
            "{ev:?}"
        );
        assert!(ev.iter().any(|e| matches!(e, AgentEvent::TurnComplete { error: Some(e), .. } if e == "Interrupted")), "{ev:?}");
        // Paid overage carries the turn past the limit: a later failure is just a failure.
        let mut turns = Turns::default();
        turns.sent("keep going", false);
        turns.step(&rejected(true), &mut pending, &mut streamed);
        assert_eq!(turns.rejected, None);
        let failed = json!({"type":"result","subtype":"error_during_execution","is_error":true,"result":"Tool crashed"});
        assert!(
            !turns
                .step(&failed, &mut pending, &mut streamed)
                .iter()
                .any(|e| matches!(e, AgentEvent::LimitReached { .. }))
        );
        // Without overage, the failure is the limit.
        let mut turns = Turns::default();
        turns.sent("keep going", false);
        turns.step(&rejected(false), &mut pending, &mut streamed);
        let ev = turns.step(&failed, &mut pending, &mut streamed);
        assert!(
            ev.contains(&AgentEvent::LimitReached {
                message: "Tool crashed".into(),
                resets_at: Some(1_790_984_400_000),
                scope: crate::LimitScope::Session
            }),
            "{ev:?}"
        );
    }

    #[test]
    fn rate_limit_events_that_allow_the_turn_change_nothing() {
        // Recorded (Claude Code 2.1.288): the event every turn starts with, a warning near the weekly limit.
        let v: Value =
            serde_json::from_str(include_str!("../fixtures/claude-rate-limit-allowed.json"))
                .unwrap();
        let mut turns = Turns::default();
        // No limit, and nothing for the transcript: only how full the plan's windows are.
        let used = |scope, percent, at: i64| AgentEvent::LimitUsed {
            scope,
            percent,
            resets_at: Some(at * 1000),
        };
        assert_eq!(
            turns.step(&v, &mut HashMap::new(), &mut false),
            [
                used(crate::LimitScope::Session, 1.0, 1791058200),
                used(crate::LimitScope::Weekly, 59.0, 1791471600)
            ]
        );
        assert_eq!(turns.rejected, None);
        // An older Claude Code names one window; overage, or the limit itself, none to wrap up for.
        let one = json!({"status":"allowed_warning","resetsAt":50,"rateLimitType":"seven_day_opus","utilization":0.985});
        assert_eq!(
            windows_used(&one),
            [AgentEvent::LimitUsed {
                scope: crate::LimitScope::Model("Opus".into()),
                percent: 98.5,
                resets_at: Some(50_000)
            }]
        );
        assert!(windows_used(&json!({"status":"allowed","isUsingOverage":true,"rateLimitType":"five_hour","utilization":0.99})).is_empty());
        assert!(
            windows_used(&json!({"status":"rejected","rateLimitType":"five_hour","utilization":1}))
                .is_empty()
        );
    }

    #[test]
    fn todo_rows_name_the_active_step() {
        let input = json!({"todos":[{"content":"Read code","status":"completed","activeForm":"Reading code"},{"content":"Fix bug","status":"in_progress","activeForm":"Fixing the bug"}]});
        assert_eq!(
            tool_title("TodoWrite", &input),
            ("Update plan".into(), "Fixing the bug".into())
        );
    }

    fn config() -> SessionConfig {
        SessionConfig {
            agent: trek_core::AgentId::ClaudeCode,
            cwd: "/tmp".into(),
            model: Some("claude-haiku-4-5".into()),
            effort: Effort::Low,
            hand_holding: HandHolding::Supervised,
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
        }
    }

    /// `flag value` pairs and lone flags in `args`.
    fn has(args: &[String], want: &[&str]) -> bool {
        args.windows(want.len())
            .any(|w| w.iter().zip(want).all(|(a, b)| a == b))
    }

    #[test]
    fn a_bots_session_has_only_the_servers_trek_hands_it() {
        let args = cli_args(&config());
        assert!(!args.iter().any(|a| a == "--strict-mcp-config"), "{args:?}");
        let mut c = config();
        c.bot = Some(crate::BotSession::default());
        let args = cli_args(&c);
        assert!(has(&args, &["--strict-mcp-config"]), "{args:?}");
        assert_eq!(c.rules(), trek_core::permission_rules::current());
        // Its own rules come first.
        let own = trek_core::permission_rules::PermissionRule::new(
            trek_core::permission_rules::RuleKind::Tool,
            "mcp__*",
            trek_core::permission_rules::RuleAction::Deny,
        );
        c.bot = Some(crate::BotSession {
            rules: vec![own.clone()],
        });
        assert_eq!(c.rules()[0], own);
        assert_eq!(
            c.rules().len(),
            trek_core::permission_rules::current().len() + 1
        );
    }

    #[test]
    fn resuming_partway_and_forking_pass_the_cli_flags() {
        let mut c = config();
        c.resume = Some("s1".into());
        c.resume_at = Some("m7".into());
        c.fork = true;
        let args = cli_args(&c);
        assert!(
            has(&args, &["--resume", "s1"])
                && has(&args, &["--resume-session-at", "m7"])
                && has(&args, &["--fork-session"]),
            "{args:?}"
        );
        // In place: the same session, cut back.
        c.fork = false;
        let args = cli_args(&c);
        assert!(has(&args, &["--resume-session-at", "m7"]) && !has(&args, &["--fork-session"]));
        // A whole fork.
        c.resume_at = None;
        c.fork = true;
        let args = cli_args(&c);
        assert!(
            has(&args, &["--resume", "s1"])
                && has(&args, &["--fork-session"])
                && !args.iter().any(|a| a == "--resume-session-at")
        );
        // Nothing to resume: neither applies.
        let args = cli_args(&config());
        assert!(
            !args
                .iter()
                .any(|a| a.starts_with("--resume") || a == "--fork-session")
        );
    }

    #[test]
    fn every_message_is_a_point_to_resume_at() {
        // Recorded: `--resume <id> --resume-session-at <the first answer> --fork-session`, then
        // "list every word I asked you to remember" (claude-haiku-4-5): the copy knows only the
        // first turn's word.
        let lines = fixture(include_str!("../fixtures/claude-fork-at.jsonl"));
        let ev: Vec<AgentEvent> = lines
            .iter()
            .flat_map(|v| translate(v, &mut HashMap::new(), &mut false))
            .collect();
        assert!(
            matches!(&ev[0], AgentEvent::Started { native_id, .. } if native_id == "02c2cd16-37a1-48fa-967e-cc54689d7ac7")
        );
        let marks: Vec<&str> = ev
            .iter()
            .filter_map(|e| {
                if let AgentEvent::Mark(m) = e {
                    Some(m.as_str())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            marks,
            [
                "d4baf339-bf60-4409-88f1-7f71f5b0ed8f",
                "079acfb9-e65d-471d-ad28-b5603f1d9e57"
            ]
        );
        assert!(ev.contains(&AgentEvent::TextDone("APPLE".into())));
        // The mark follows its message's events, so the latest is the answer itself.
        let done = ev
            .iter()
            .position(|e| *e == AgentEvent::TextDone("APPLE".into()))
            .unwrap();
        assert_eq!(
            ev[done + 1],
            AgentEvent::Mark("079acfb9-e65d-471d-ad28-b5603f1d9e57".into())
        );
    }

    #[test]
    fn trek_s_own_tools_are_allowed_without_asking() {
        let ask = |tool: &str| json!({"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":tool,"input":{"title":"x"}}});
        let ok = trek_tool_allowed(&ask("mcp__trek-orchestrate__delegate_task")).unwrap();
        assert_eq!(ok["response"]["request_id"], "r1");
        assert_eq!(
            ok["response"]["response"],
            json!({"behavior":"allow","updatedInput":{"title":"x"}})
        );
        assert!(trek_tool_allowed(&ask("mcp__trek-browser__browser_click")).is_some());
        assert_eq!(
            trek_tool_allowed(&ask("mcp__trek-browser-fake__browser_click")),
            None
        );
        assert_eq!(
            trek_tool_allowed(&ask("mcp__other__delete_everything")),
            None
        );
        assert_eq!(trek_tool_allowed(&ask("Bash")), None);
    }

    #[test]
    fn mcp_config_shape() {
        let servers = [crate::McpServer::stdio(
            "fs",
            "npx",
            vec!["-y".into(), "srv".into()],
            vec![("K".into(), "v".into())],
        )];
        // Not on Windows (here, or with an `npx` that is a `.cmd`): what the user wrote, as before.
        let as_written = |servers: &[crate::McpServer]| {
            claude_mcp_servers_with(
                servers,
                crate::mcp_servers_json_with(servers, BatchHandOff::CmdWrapper, false, |_| {
                    Some("C:\\n\\npx.cmd".into())
                }),
            )
        };
        assert_eq!(
            json!({ "mcpServers": as_written(&servers).0 }),
            json!({"mcpServers":{"fs":{"command":"npx","args":["-y","srv"],"env":{"K":"v"}}}})
        );
        // A remote server: Claude Code's own `--transport http` shape.
        let figma = crate::McpServer::http("figma-desktop", "http://127.0.0.1:3845/mcp", vec![]);
        let linear = crate::McpServer::http(
            "linear",
            "https://mcp.linear.app/mcp",
            vec![("Authorization".into(), "Bearer t".into())],
        );
        assert_eq!(
            as_written(&[figma, linear]).0,
            json!({
                "figma-desktop": {"type":"http","url":"http://127.0.0.1:3845/mcp","headers":{}},
                "linear": {"type":"http","url":"https://mcp.linear.app/mcp","headers":{"Authorization":"Bearer t"}},
            })
        );
        let trek = crate::McpServer {
            tool_timeout_secs: Some(1900),
            ..crate::McpServer::stdio("trek-orchestrate", "trek-mcp", vec![], vec![])
        };
        let (out, left_out) = as_written(&[trek, servers[0].clone()]);
        assert!(left_out.is_empty());
        assert_eq!(
            out["trek-orchestrate"]["timeout"], 1_900_000,
            "Trek's tools may wait long on a sub-agent"
        );
        assert!(
            out["fs"].get("timeout").is_none(),
            "others keep Claude Code's default"
        );
    }

    #[test]
    fn notes_for_a_cmd_go_in_a_file() {
        let notes = "Verify with ./app check.\nThen say \"done\" & stop at 100%.";
        let mut args = cli_args(&SessionConfig {
            instructions: Some(notes.into()),
            ..config()
        });
        let file = notes_in_file(&mut args)
            .unwrap()
            .expect("a file for the notes");
        assert!(
            has(
                &args,
                &["--append-system-prompt-file", &file.0.display().to_string()]
            ),
            "{args:?}"
        );
        assert!(
            !args
                .iter()
                .any(|a| a == "--append-system-prompt" || a.contains("Verify")),
            "{args:?}"
        );
        assert_eq!(std::fs::read_to_string(&file.0).unwrap(), notes);
        // No notes, no file, and nothing else changes.
        let mut plain = cli_args(&config());
        assert!(notes_in_file(&mut plain).unwrap().is_none());
        assert_eq!(plain, cli_args(&config()));
    }

    /// Through a stand-in `claude.cmd` (npm's shim, see `tests_cmd_args`), notes with line breaks,
    /// quotes and `%` reach Claude whole, from the file; the rest of the arguments arrive as given.
    #[cfg(windows)]
    #[tokio::test]
    async fn notes_with_line_breaks_reach_a_claude_cmd() {
        let shims = crate::tests_cmd_args::Shims::new("claude");
        let notes = "First line\r\nSecond \"quoted\" line & 100% of %PATH%\n";
        let config = SessionConfig {
            instructions: Some(notes.into()),
            cwd: std::env::temp_dir(),
            ..config()
        };
        let mut cli = Cli::spawn(&shims.npm(), &config, None).unwrap();
        let line = tokio::time::timeout(std::time::Duration::from_secs(30), cli.stdout.next_line())
            .await
            .unwrap()
            .unwrap()
            .expect("the stand-in's argv");
        let argv: Vec<String> = serde_json::from_str(&line).unwrap();
        let mut expected = cli_args(&config);
        let at = expected
            .iter()
            .position(|a| a == "--append-system-prompt")
            .unwrap();
        let file = PathBuf::from(&argv[2 + at + 1]);
        expected[at] = "--append-system-prompt-file".into();
        expected[at + 1] = file.display().to_string();
        assert_eq!(argv[2..], expected[..], "{argv:?}");
        // Trimmed, as the flag would have had them.
        assert_eq!(std::fs::read_to_string(&file).unwrap(), notes.trim());
        cli.stop().await;
        assert!(!file.exists(), "the notes' file goes with the process");
    }

    #[test]
    fn project_notes_join_the_system_prompt() {
        assert!(
            !cli_args(&config())
                .iter()
                .any(|a| a == "--append-system-prompt")
        );
        let notes = cli_args(&SessionConfig {
            instructions: Some("Verify with ./app check.".into()),
            ..config()
        });
        assert!(
            has(
                &notes,
                &["--append-system-prompt", "Verify with ./app check."]
            ),
            "{notes:?}"
        );
        // Trek's guides are read without asking; a folder that isn't there isn't passed.
        let guides = std::env::temp_dir();
        let dirs = cli_args(&SessionConfig {
            read_dirs: vec![guides.clone(), "/no/such/dir".into()],
            claude_extra_tools: false,
            compact_claude_at: None,
            script: false,
            ..config()
        });
        assert!(
            has(&dirs, &["--add-dir", &guides.display().to_string()])
                && !dirs.iter().any(|a| a == "/no/such/dir"),
            "{dirs:?}"
        );
    }

    #[test]
    fn a_read_only_session_has_no_editing_tools() {
        let args = cli_args(&SessionConfig {
            read_only: true,
            claude_extra_tools: true,
            ..config()
        });
        assert!(
            has(
                &args,
                &["--disallowedTools", "Edit,MultiEdit,Write,NotebookEdit"]
            ),
            "{args:?}"
        );
        let full = SessionConfig {
            claude_extra_tools: true,
            ..config()
        };
        assert!(!cli_args(&full).iter().any(|a| a == "--disallowedTools"));
    }

    /// Tool search is forced on only where requests go to Anthropic's own API and the user chose
    /// no mode: a gateway, Bedrock, Vertex, Foundry or betas turned off, in the environment or in
    /// a settings file's `env`, leave Claude Code to decide.
    #[test]
    fn tool_search_is_forced_only_for_anthropics_own_api() {
        let none = |_: &str| None;
        assert!(forces_tool_search(&none, &[]));
        assert!(forces_tool_search(&none, &["not json".into(), "{}".into()]));
        let base =
            |v: &'static str| move |n: &str| (n == "ANTHROPIC_BASE_URL").then(|| v.to_string());
        assert!(forces_tool_search(&base("https://api.anthropic.com/"), &[]));
        assert!(forces_tool_search(&base(""), &[]));
        assert!(!forces_tool_search(
            &base("https://gateway.example.com"),
            &[]
        ));
        assert!(!forces_tool_search(&base("http://127.0.0.1:8787"), &[]));
        let chosen = |n: &str| (n == "ENABLE_TOOL_SEARCH").then(|| "false".to_string());
        assert!(!forces_tool_search(&chosen, &[]));
        for settings in [
            r#"{"env":{"ANTHROPIC_BASE_URL":"https://llm.example.com"}}"#,
            r#"{"env":{"CLAUDE_CODE_USE_BEDROCK":"1"}}"#,
            r#"{"env":{"CLAUDE_CODE_USE_VERTEX":1}}"#,
            r#"{"env":{"ENABLE_TOOL_SEARCH":"auto:5"}}"#,
            r#"{"env":{"CLAUDE_CODE_DISABLE_EXPERIMENTAL_BETAS":"1"}}"#,
        ] {
            assert!(
                !forces_tool_search(&none, &["{}".into(), settings.into()]),
                "{settings}"
            );
        }
        assert!(forces_tool_search(
            &none,
            &[
                r#"{"env":{"ANTHROPIC_BASE_URL":"https://api.anthropic.com"},"model":"opus"}"#
                    .into()
            ]
        ));
    }

    /// The tools Trek does its own way are left out by default, in the one deny list a read-only
    /// session's editing tools go in too (Claude Code takes the flag once), and kept with the
    /// setting on. Checked against Claude Code 2.1.303 and 2.1.325 through a local stand-in for
    /// the API: a denied tool leaves the request's `tools`.
    #[test]
    fn the_tools_trek_replaces_are_left_out_unless_the_setting_keeps_them() {
        let denied = |c: &SessionConfig| -> Vec<String> {
            let args = cli_args(c);
            assert!(
                args.iter().filter(|a| *a == "--disallowedTools").count() <= 1,
                "{args:?}"
            );
            args.iter()
                .position(|a| a == "--disallowedTools")
                .map(|i| args[i + 1].split(',').map(String::from).collect())
                .unwrap_or_default()
        };
        assert_eq!(denied(&config()), LEFT_OUT_TOOLS);
        let read_only = denied(&SessionConfig {
            read_only: true,
            ..config()
        });
        assert!(read_only.contains(&"Edit".to_string()) && read_only.contains(&"Workflow".into()));
        // What Trek draws or uses itself stays: questions, plans, sub-agents and their messages.
        for kept in [
            "AskUserQuestion",
            "ExitPlanMode",
            "Agent",
            "SendMessage",
            "Bash",
        ] {
            assert!(!read_only.contains(&kept.to_string()), "{kept}");
        }
        assert!(
            denied(&SessionConfig {
                claude_extra_tools: true,
                ..config()
            })
            .is_empty()
        );
    }

    #[test]
    fn a_read_only_sessions_shell_cannot_write_where_it_works() {
        let settings = |c: &SessionConfig| -> Option<Value> {
            let args = cli_args(c);
            assert!(
                args.iter().filter(|a| *a == "--settings").count() <= 1,
                "one --settings: {args:?}"
            );
            args.iter()
                .position(|a| a == "--settings")
                .map(|i| serde_json::from_str(&args[i + 1]).unwrap())
        };
        // The sandbox is on with no way round it, and its folder (and what it may read) is
        // write-denied: checked against Claude Code 2.1.289, where an allow-listed `touch`
        // then fails with "Operation not permitted".
        let guides = std::env::temp_dir();
        let s = settings(&SessionConfig {
            read_only: true,
            read_dirs: vec![guides.clone()],
            claude_extra_tools: false,
            compact_claude_at: None,
            script: false,
            ..config()
        })
        .unwrap();
        assert_eq!(s["sandbox"]["enabled"], true);
        assert_eq!(s["sandbox"]["allowUnsandboxedCommands"], false);
        assert_eq!(
            s["sandbox"]["filesystem"]["denyWrite"],
            json!(["/tmp", guides.display().to_string()])
        );
        // With Fast on too, both go in the one settings argument.
        let both = settings(&SessionConfig {
            read_only: true,
            fast: Some("fast".into()),
            ..config()
        })
        .unwrap();
        assert!(
            both["fastMode"] == true && both["sandbox"]["enabled"] == true,
            "{both}"
        );
        // A session that may change things isn't sandboxed by Trek.
        assert_eq!(settings(&config()), None);
        assert_eq!(
            settings(&SessionConfig {
                fast: Some("fast".into()),
                ..config()
            }),
            Some(json!({"fastMode": true}))
        );
    }

    #[test]
    fn results_report_what_each_turn_used_per_model() {
        let mut pending = HashMap::new();
        let mut streamed = false;
        let mut turns = Turns::default();
        // Two real results from one session (trimmed): `usage` is the turn's, `modelUsage` runs
        // from the start of the process. The dated Haiku is Claude Code's own helper call.
        let first = json!({"type":"result","subtype":"success","is_error":false,"total_cost_usd":0.0191803,
            "usage":{"input_tokens":10,"cache_creation_input_tokens":8324,"cache_read_input_tokens":13803,"output_tokens":41},
            "modelUsage":{"claude-haiku-4-5-20251001":{"inputTokens":897,"outputTokens":8,"cacheReadInputTokens":0,"cacheCreationInputTokens":0,"costUSD":0.000937},
                "claude-haiku-4-5":{"inputTokens":10,"outputTokens":41,"cacheReadInputTokens":13803,"cacheCreationInputTokens":8324,"costUSD":0.0182433}}});
        let second = json!({"type":"result","subtype":"success","is_error":false,"total_cost_usd":0.023611,
            "usage":{"input_tokens":10,"cache_creation_input_tokens":1004,"cache_read_input_tokens":22127,"output_tokens":40},
            "modelUsage":{"claude-haiku-4-5-20251001":{"inputTokens":897,"outputTokens":8,"cacheReadInputTokens":0,"cacheCreationInputTokens":0,"costUSD":0.000937},
                "claude-haiku-4-5":{"inputTokens":20,"outputTokens":81,"cacheReadInputTokens":35930,"cacheCreationInputTokens":9328,"costUSD":0.022674}}});
        let usage = |ev: Vec<AgentEvent>| -> Vec<(Option<String>, TokenUsage)> {
            assert!(
                matches!(ev.last(), Some(AgentEvent::TurnComplete { .. })),
                "{ev:?}"
            );
            ev.into_iter()
                .filter_map(|e| {
                    if let AgentEvent::Usage { model, tokens, .. } = e {
                        Some((model, tokens))
                    } else {
                        None
                    }
                })
                .collect()
        };
        let mut got = usage(turns.step(&first, &mut pending, &mut streamed));
        got.sort_by_key(|(m, _)| m.clone());
        assert_eq!(
            got,
            vec![
                (
                    Some("claude-haiku-4-5".into()),
                    TokenUsage {
                        input: 10,
                        output: 41,
                        cache_read: 13803,
                        cache_write: 8324
                    }
                ),
                (
                    Some("claude-haiku-4-5-20251001".into()),
                    TokenUsage {
                        input: 897,
                        output: 8,
                        cache_read: 0,
                        cache_write: 0
                    }
                ),
            ]
        );
        // The second turn: only what moved, which is the turn's own `usage`.
        assert_eq!(
            usage(turns.step(&second, &mut pending, &mut streamed)),
            vec![(
                Some("claude-haiku-4-5".into()),
                TokenUsage {
                    input: 10,
                    output: 40,
                    cache_read: 22127,
                    cache_write: 1004
                }
            )]
        );
        // Without `modelUsage`, the turn's `usage` stands for the session's model.
        let mut fresh = Turns::default();
        let bare = json!({"type":"result","subtype":"success","is_error":false,"usage":{"input_tokens":3,"output_tokens":4}});
        assert_eq!(
            usage(fresh.step(&bare, &mut pending, &mut streamed)),
            vec![(
                None,
                TokenUsage {
                    input: 3,
                    output: 4,
                    ..Default::default()
                }
            )]
        );
    }

    #[test]
    fn turn_costs_add_up_to_claude_codes_total_across_a_resume() {
        // Recorded (Claude Code 2.1.288, claude-haiku-4-5, low effort): a turn, then a second
        // in a new process with `--resume`. `total_cost_usd` and `modelUsage` carry on across
        // the resume (0.0206883, then 0.0233464), so summing them per process would count the
        // first turn twice.
        let lines = fixture(include_str!("../fixtures/claude-cost-resume.jsonl"));
        let (mut pending, mut streamed) = (HashMap::new(), false);
        let costs = |ev: Vec<AgentEvent>| -> Vec<(Option<String>, UsageCost)> {
            ev.into_iter()
                .filter_map(|e| {
                    if let AgentEvent::Usage { model, cost, .. } = e {
                        Some((model, cost.expect("priced")))
                    } else {
                        None
                    }
                })
                .collect()
        };
        let mut first = Turns::default();
        let mut one: Vec<(Option<String>, UsageCost)> = lines[..2]
            .iter()
            .flat_map(|v| costs(first.step(v, &mut pending, &mut streamed)))
            .collect();
        one.sort_by(|a, b| a.0.cmp(&b.0));
        // Claude Code's own figures, per model: the turn, and its title call on the dated id.
        assert_eq!(
            one.iter()
                .map(|(m, c)| (m.as_deref().unwrap(), c.reported))
                .collect::<Vec<_>>(),
            [
                ("claude-haiku-4-5", true),
                ("claude-haiku-4-5-20251001", true)
            ]
        );
        assert!(
            (one[0].1.usd - 0.0197463).abs() < 1e-12 && (one[1].1.usd - 0.000942).abs() < 1e-12,
            "{one:?}"
        );
        let mut resumed = Turns {
            resumed: true,
            ..Default::default()
        };
        let two: Vec<(Option<String>, UsageCost)> = lines[2..]
            .iter()
            .flat_map(|v| costs(resumed.step(v, &mut pending, &mut streamed)))
            .collect();
        // Priced here from the turn's own usage, its cache writes 1-hour ones:
        // 10 × $1 + 37 × $5 + 22,871 × $0.10 + 88 × $2, per million.
        assert_eq!(two.len(), 1);
        assert!(!two[0].1.reported);
        let total: f64 = one.iter().chain(&two).map(|(_, c)| c.usd).sum();
        assert!(
            (total - lines[3]["total_cost_usd"].as_f64().unwrap()).abs() < 1e-9,
            "{total}"
        );
    }

    #[test]
    fn a_resume_counts_from_the_ledger_with_claude_codes_own_figures() {
        // The same two real processes, each with the ledger: the resumed turn's cost is Claude
        // Code's own (its `costUSD` moved), and the two add up to its total.
        let dir = std::env::temp_dir().join(format!("trek-claude-ledger-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let lines = fixture(include_str!("../fixtures/claude-cost-resume.jsonl"));
        let (mut pending, mut streamed) = (HashMap::new(), false);
        let costs = |ev: Vec<AgentEvent>| -> Vec<UsageCost> {
            ev.into_iter()
                .filter_map(|e| {
                    if let AgentEvent::Usage { cost, .. } = e {
                        cost
                    } else {
                        None
                    }
                })
                .collect()
        };
        let mut first = Turns {
            ledger: Some(dir.clone()),
            ..Default::default()
        };
        let one: Vec<UsageCost> = lines[..2]
            .iter()
            .flat_map(|v| costs(first.step(v, &mut pending, &mut streamed)))
            .collect();
        let mut resumed = Turns {
            resumed: true,
            resumed_from: Some("eb3d266a-3587-4222-9ec1-fce8b7b3d23c".into()),
            ledger: Some(dir.clone()),
            ..Default::default()
        };
        let two: Vec<UsageCost> = lines[2..]
            .iter()
            .flat_map(|v| costs(resumed.step(v, &mut pending, &mut streamed)))
            .collect();
        assert_eq!(two.len(), 1);
        assert!(two[0].reported, "Claude Code's own figure");
        assert!(
            (two[0].usd - (0.0224044 - 0.0197463)).abs() < 1e-12,
            "{two:?}"
        );
        let total: f64 = one.iter().chain(&two).map(|c| c.usd).sum();
        assert!(
            (total - lines[3]["total_cost_usd"].as_f64().unwrap()).abs() < 1e-12,
            "{total}"
        );

        // A sub-agent on another model in the resumed turn is counted too.
        let mut resumed = Turns {
            resumed: true,
            ledger: Some(dir.clone()),
            ..Default::default()
        };
        let mut with_task = lines[3].clone();
        with_task["modelUsage"]["claude-sonnet-5-5"] = json!({"inputTokens":40,"outputTokens":300,"cacheReadInputTokens":1000,"cacheCreationInputTokens":2000,"costUSD":0.0123});
        let ev: Vec<(Option<String>, UsageCost)> = [&lines[2], &with_task]
            .into_iter()
            .flat_map(|v| resumed.step(v, &mut pending, &mut streamed))
            .filter_map(|e| {
                if let AgentEvent::Usage { model, cost, .. } = e {
                    Some((model, cost.unwrap()))
                } else {
                    None
                }
            })
            .collect();
        assert!(
            ev.contains(&(
                Some("claude-sonnet-5-5".into()),
                UsageCost::reported(0.0123)
            )),
            "{ev:?}"
        );

        // Claude Code started the totals over (another session in the folder ran since): all of
        // the turn's figures are new.
        let mut elsewhere = Turns {
            resumed: true,
            ledger: Some(dir.clone()),
            model: Some("claude-haiku-4-5".into()),
            ..Default::default()
        };
        let mut fresh = lines[3].clone();
        fresh["modelUsage"] = json!({"claude-haiku-4-5":{"inputTokens":10,"outputTokens":37,"cacheReadInputTokens":22871,"cacheCreationInputTokens":88,"costUSD":0.0026581}});
        let ev = costs(elsewhere.step(&fresh, &mut pending, &mut streamed));
        assert_eq!(ev, vec![UsageCost::reported(0.0026581)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_resumed_session_counts_only_its_own_turns() {
        let mut pending = HashMap::new();
        let mut streamed = false;
        let usage = |ev: Vec<AgentEvent>| -> Vec<(Option<String>, TokenUsage)> {
            ev.into_iter()
                .filter_map(|e| {
                    if let AgentEvent::Usage { model, tokens, .. } = e {
                        Some((model, tokens))
                    } else {
                        None
                    }
                })
                .collect()
        };
        // A real second turn in a new process (`--resume`): `modelUsage` carries the first
        // turn's tokens, the helper call included, restored from the session; `usage` is the turn's.
        let mut turns = Turns {
            resumed: true,
            ..Default::default()
        };
        let init =
            json!({"type":"system","subtype":"init","session_id":"s","model":"claude-haiku-4-5"});
        turns.step(&init, &mut pending, &mut streamed);
        let resumed = json!({"type":"result","subtype":"success","is_error":false,
            "usage":{"input_tokens":10,"cache_creation_input_tokens":1003,"cache_read_input_tokens":22021,"output_tokens":41},
            "modelUsage":{"claude-haiku-4-5-20251001":{"inputTokens":897,"outputTokens":8,"cacheReadInputTokens":0,"cacheCreationInputTokens":0},
                "claude-haiku-4-5":{"inputTokens":20,"outputTokens":80,"cacheReadInputTokens":39901,"cacheCreationInputTokens":5144}}});
        let own = TokenUsage {
            input: 10,
            output: 41,
            cache_read: 22021,
            cache_write: 1003,
        };
        assert_eq!(
            usage(turns.step(&resumed, &mut pending, &mut streamed)),
            vec![(Some("claude-haiku-4-5".into()), own)]
        );
        // From there on, what moved.
        let next = json!({"type":"result","subtype":"success","is_error":false,
            "usage":{"input_tokens":10,"cache_creation_input_tokens":500,"cache_read_input_tokens":23000,"output_tokens":30},
            "modelUsage":{"claude-haiku-4-5-20251001":{"inputTokens":897,"outputTokens":8,"cacheReadInputTokens":0,"cacheCreationInputTokens":0},
                "claude-haiku-4-5":{"inputTokens":30,"outputTokens":110,"cacheReadInputTokens":62901,"cacheCreationInputTokens":5644}}});
        assert_eq!(
            usage(turns.step(&next, &mut pending, &mut streamed)),
            vec![(
                Some("claude-haiku-4-5".into()),
                TokenUsage {
                    input: 10,
                    output: 30,
                    cache_read: 23000,
                    cache_write: 500
                }
            )]
        );
        // Without the session's model among the totals (an alias), the entry that holds the turn.
        let mut aliased = Turns {
            resumed: true,
            model: Some("haiku".into()),
            ..Default::default()
        };
        assert_eq!(
            usage(aliased.step(&resumed, &mut pending, &mut streamed)),
            vec![(Some("claude-haiku-4-5".into()), own)]
        );
    }

    #[test]
    fn a_background_task_s_output_keeps_its_end() {
        let log = format!("{}ready on :5173\n", "GET /\n".repeat(10_000));
        let out = task_output(&json!({ "subtype": "success", "response": { "output": log } }));
        assert!(
            out.len() <= crate::OUTPUT_TAIL && out.ends_with("ready on :5173\n"),
            "{}",
            out.len()
        );
        assert_eq!(
            task_output(&json!({ "subtype": "success", "response": {} })),
            ""
        );
    }

    #[test]
    fn background_tasks_are_tracked_with_what_started_them() {
        // Recorded (Claude Code 2.1.289, claude-haiku-4-5): a `Monitor`, a background `Bash` and a
        // sub-agent run in the background, each outliving the turn that started it.
        let mut turns = Turns::default();
        let (mut pending, mut streamed) = (HashMap::new(), false);
        let mut step = |v: Value| turns.step(&v, &mut pending, &mut streamed);
        let monitor = json!({"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"tool_use","id":"toolu_m","name":"Monitor","input":{"command":"for i in 1 2; do sleep 4; echo tick $i; done","description":"tick counter","timeout_ms":30000}}]}});
        assert!(
            matches!(&step(monitor)[..], [AgentEvent::ToolStarted { title, detail, .. }] if title == "Monitor" && detail == "tick counter")
        );
        let changed = |tasks: Value| json!({"type":"system","subtype":"background_tasks_changed","tasks":tasks});
        // The set comes before `task_started` names the call: a shell until then.
        let ev = step(changed(
            json!([{"task_id":"brc5","task_type":"local_bash","description":"tick counter"}]),
        ));
        assert!(
            matches!(&ev[..], [AgentEvent::Background(b)] if b[0].kind == crate::BackgroundKind::Shell && b[0].call.is_none())
        );
        let ev = step(
            json!({"type":"system","subtype":"task_started","task_id":"brc5","tool_use_id":"toolu_m","description":"tick counter","is_backgrounded":true,"task_type":"local_bash"}),
        );
        let Some(AgentEvent::Background(b)) = ev.last() else {
            panic!("{ev:?}")
        };
        assert_eq!(
            b[..],
            [crate::BackgroundTask {
                id: "brc5".into(),
                kind: crate::BackgroundKind::Monitor,
                title: "tick counter".into(),
                call: Some("toolu_m".into()),
                readable: true,
                stoppable: true
            }]
        );
        // A sub-agent detached from the start, alongside; housekeeping tasks aren't shown.
        let ev = step(
            json!({"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"tool_use","id":"toolu_a","name":"Agent","input":{"description":"Background sleep task","prompt":"Sleep, then say so.","run_in_background":true}}]}}),
        );
        // What it was told starts its transcript.
        assert!(ev.contains(&AgentEvent::TaskLog {
            task: "toolu_a".into(),
            entry: TaskEntry::Prompt("Sleep, then say so.".into())
        }));
        let ev = step(changed(json!([
            {"task_id":"brc5","task_type":"local_bash","description":"tick counter"},
            {"task_id":"ae33","task_type":"local_agent","description":"Background sleep task"},
            {"task_id":"w1","task_type":"local_bash","description":"watch settings","ambient":true}
        ])));
        let Some(AgentEvent::Background(b)) = ev.last() else {
            panic!("{ev:?}")
        };
        assert_eq!(
            b.iter()
                .map(|t| (t.id.as_str(), t.kind))
                .collect::<Vec<_>>(),
            [
                ("brc5", crate::BackgroundKind::Monitor),
                ("ae33", crate::BackgroundKind::Agent)
            ]
        );
        let ev = step(
            json!({"type":"system","subtype":"task_started","task_id":"ae33","tool_use_id":"toolu_a","description":"Background sleep task","subagent_type":"general-purpose","is_backgrounded":true,"spawn_depth":1,"task_type":"local_agent"}),
        );
        assert!(ev.iter().any(
            |e| matches!(e, AgentEvent::Task { id, description: Some(_), .. } if id == "toolu_a")
        ));
        assert!(!b[1].readable, "a sub-agent's output isn't a shell's");
        // What the sub-agent does is its row's activity; its own commands aren't the session's tasks.
        let ev = step(
            json!({"type":"assistant","parent_tool_use_id":"toolu_a","message":{"content":[{"type":"tool_use","id":"toolu_k","name":"Bash","input":{"command":"sleep 6","description":"Sleep for 6 seconds"}}]}}),
        );
        assert_eq!(
            ev,
            [
                AgentEvent::TaskLog {
                    task: "toolu_a".into(),
                    entry: TaskEntry::Call {
                        id: "toolu_k".into(),
                        title: "Run command".into(),
                        detail: "sleep 6".into()
                    }
                },
                AgentEvent::TaskStep {
                    task: "toolu_a".into(),
                    title: "Run command".into(),
                    detail: "sleep 6".into()
                }
            ]
        );
        // What its calls give back is its transcript's too, never the session's.
        let ev = step(
            json!({"type":"user","parent_tool_use_id":"toolu_a","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_k","content":"slept","is_error":false}]}}),
        );
        assert_eq!(
            ev,
            [AgentEvent::TaskLog {
                task: "toolu_a".into(),
                entry: TaskEntry::Result {
                    id: "toolu_k".into(),
                    output: "slept".into(),
                    ok: true
                }
            }]
        );
        let ev = step(
            json!({"type":"system","subtype":"task_started","task_id":"bgvn","owned_by_subagent":true,"tool_use_id":"toolu_k","description":"Sleep for 6 seconds","is_backgrounded":false,"task_type":"local_bash"}),
        );
        assert!(
            !ev.iter().any(|e| matches!(e, AgentEvent::Background(_))),
            "{ev:?}"
        );
        // Done: the set empties first, then the notification brings the sub-agent's answer.
        let ev = step(changed(json!([])));
        assert_eq!(ev, [AgentEvent::Background(vec![])]);
        let ev = step(
            json!({"type":"system","subtype":"task_notification","task_id":"ae33","tool_use_id":"toolu_a","status":"completed","output_file":"/tmp/x.output","summary":"kid done."}),
        );
        assert_eq!(
            ev,
            [
                AgentEvent::Task {
                    id: "toolu_a".into(),
                    description: None,
                    activity: None,
                    tool_uses: None,
                    done: Some(true)
                },
                AgentEvent::ToolFinished {
                    id: "toolu_a".into(),
                    output: "kid done.".into(),
                    ok: true
                }
            ]
        );
        // A shell's notification has no answer to give.
        let ev = step(
            json!({"type":"system","subtype":"task_notification","task_id":"brc5","tool_use_id":"toolu_m","status":"completed","summary":"Monitor \"tick counter\" stream ended"}),
        );
        assert!(
            !ev.iter()
                .any(|e| matches!(e, AgentEvent::ToolFinished { .. })),
            "{ev:?}"
        );
        assert!(
            turns.background.started.is_empty() && turns.background.monitors.is_empty(),
            "nothing kept once they're over"
        );
    }

    #[test]
    fn a_task_that_reports_its_end_leaves_the_set_without_a_new_one() {
        let mut turns = Turns::default();
        let mut step = |v: Value| turns.step(&v, &mut Default::default(), &mut Default::default());
        let changed = |tasks: Value| json!({"type":"system","subtype":"background_tasks_changed","tasks":tasks});
        step(changed(
            json!([{"task_id":"ag1","task_type":"local_agent","description":"Turn-end card"},{"task_id":"sh1","task_type":"local_bash","description":"wait loop"}]),
        ));
        step(
            json!({"type":"system","subtype":"task_started","task_id":"ag1","tool_use_id":"toolu_a","description":"Turn-end card","is_backgrounded":true,"task_type":"local_agent"}),
        );
        // Its notification comes, and no new set after it.
        let ev = step(
            json!({"type":"system","subtype":"task_notification","task_id":"ag1","tool_use_id":"toolu_a","status":"completed","summary":"done"}),
        );
        let left: Vec<String> = ev
            .iter()
            .find_map(|e| match e {
                AgentEvent::Background(list) => Some(list.iter().map(|t| t.id.clone()).collect()),
                _ => None,
            })
            .expect("the set again");
        assert_eq!(
            left,
            ["sh1"],
            "the finished agent is gone; the shell still runs"
        );
    }

    #[test]
    fn a_sub_agent_woken_by_a_message_works_under_the_messages_call() {
        // As Claude Code 2.1.312 sends it: a sub-agent launched in the background (its call
        // returns at once), its end in a notification, then `SendMessage` wakes it, registered
        // again under the message's call, which its notification names from then on.
        let mut turns = Turns::default();
        let mut step = |v: Value| turns.step(&v, &mut Default::default(), &mut Default::default());
        let started = |call: &str| json!({"type":"system","subtype":"task_started","task_id":"a382","tool_use_id":call,"description":"Launch video research","subagent_type":"general-purpose","is_backgrounded":true,"task_type":"local_agent"});
        let ended = |call: &str, status: &str, summary: &str| json!({"type":"system","subtype":"task_notification","task_id":"a382","tool_use_id":call,"status":status,"output_file":"/tmp/a382.output","summary":summary});
        let message = |call: &str, text: &str| json!({"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"tool_use","id":call,"name":"SendMessage","input":{"to":"a382","summary":"Another round","message":text}}]}});
        let resumed = |call: &str| json!({"type":"user","parent_tool_use_id":null,"message":{"content":[{"type":"tool_result","tool_use_id":call,"content":[{"type":"text","text":"{\"success\":true,\"message\":\"Resuming agent a382\",\"resumedAgentId\":\"a382\"}"}]}]}});
        step(
            json!({"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"tool_use","id":"toolu_a","name":"Agent","input":{"description":"Launch video research","prompt":"Research the launch video.","run_in_background":true}}]}}),
        );
        let ev = step(started("toolu_a"));
        assert!(
            !ev.iter()
                .any(|e| matches!(e, AgentEvent::TaskResumed { .. })),
            "a first launch is no resume: {ev:?}"
        );
        step(
            json!({"type":"user","parent_tool_use_id":null,"message":{"content":[{"type":"tool_result","tool_use_id":"toolu_a","content":[{"type":"text","text":"Async agent launched successfully.\nagentId: a382"}]}]}}),
        );
        let ev = step(ended("toolu_a", "completed", "Round one is cut."));
        assert!(ev.contains(&AgentEvent::ToolFinished {
            id: "toolu_a".into(),
            output: "Round one is cut.".into(),
            ok: true
        }));
        // Woken, hours later.
        assert!(step(message("toolu_s", "Cut round two.")).iter().any(
            |e| matches!(e, AgentEvent::ToolStarted { id, title, .. } if id == "toolu_s" && title == "SendMessage")
        ));
        let ev = step(started("toolu_s"));
        assert!(ev.iter().any(|e| matches!(e, AgentEvent::Task { id, description: Some(_), .. } if id == "toolu_s")), "{ev:?}");
        assert!(ev.contains(&AgentEvent::TaskLog {
            task: "toolu_s".into(),
            entry: TaskEntry::Prompt("Cut round two.".into())
        }));
        assert_eq!(
            ev.last(),
            Some(&AgentEvent::TaskResumed {
                id: "toolu_s".into(),
                of: Some("toolu_a".into())
            })
        );
        step(resumed("toolu_s"));
        // Steps still keyed by its first call are its new run's.
        let ev = step(
            json!({"type":"assistant","parent_tool_use_id":"toolu_a","message":{"content":[{"type":"tool_use","id":"toolu_k","name":"Bash","input":{"command":"ffmpeg -i cut.mov"}}]}}),
        );
        assert!(
            ev.iter()
                .any(|e| matches!(e, AgentEvent::TaskStep { task, .. } if task == "toolu_s")),
            "{ev:?}"
        );
        let ev = step(
            json!({"type":"system","subtype":"task_progress","task_id":"a382","tool_use_id":"toolu_a","description":"Rendering","usage":{"tool_uses":3}}),
        );
        assert!(
            ev.iter().any(
                |e| matches!(e, AgentEvent::Task { id, activity: Some(_), .. } if id == "toolu_s")
            ),
            "{ev:?}"
        );
        // Its end comes under the message's call, with its answer.
        let ev = step(ended("toolu_s", "completed", "Round two is cut."));
        assert!(ev.contains(&AgentEvent::ToolFinished {
            id: "toolu_s".into(),
            output: "Round two is cut.".into(),
            ok: true
        }));
        // Woken a second time: it continues the second run, and fails.
        step(message("toolu_t", "Once more."));
        let ev = step(started("toolu_t"));
        assert_eq!(
            ev.last(),
            Some(&AgentEvent::TaskResumed {
                id: "toolu_t".into(),
                of: Some("toolu_s".into())
            })
        );
        // A late word for an earlier run ends that run alone.
        let ev = step(ended("toolu_s", "completed", "stale"));
        assert!(
            !ev.iter()
                .any(|e| matches!(e, AgentEvent::ToolFinished { .. })),
            "{ev:?}"
        );
        let ev = step(ended("toolu_t", "failed", "It broke."));
        assert!(ev.contains(&AgentEvent::ToolFinished {
            id: "toolu_t".into(),
            output: "It broke.".into(),
            ok: false
        }));
        // A message to one still at work wakes nothing: no new run.
        step(message("toolu_u", "Queued."));
        step(resumed("toolu_u"));
        let ev = step(ended("toolu_t", "completed", "again"));
        assert!(
            !ev.iter()
                .any(|e| matches!(e, AgentEvent::TaskResumed { .. }))
        );
    }

    #[test]
    fn a_sub_agent_that_takes_a_queued_message_works_again_under_its_first_call() {
        // A message queued for it reached it as it finished: Claude Code woke it under the call
        // that first launched it.
        let mut turns = Turns::default();
        let mut step = |v: Value| turns.step(&v, &mut Default::default(), &mut Default::default());
        let started = json!({"type":"system","subtype":"task_started","task_id":"ae3e","tool_use_id":"toolu_a","description":"Trek themes","is_backgrounded":true,"task_type":"local_agent"});
        step(started.clone());
        step(
            json!({"type":"system","subtype":"task_notification","task_id":"ae3e","tool_use_id":"toolu_a","status":"completed","summary":"held"}),
        );
        let ev = step(started);
        assert_eq!(
            ev.last(),
            Some(&AgentEvent::TaskResumed {
                id: "toolu_a".into(),
                of: Some("toolu_a".into())
            })
        );
    }
}
