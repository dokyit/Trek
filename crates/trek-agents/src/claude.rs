//! Claude Code via the user's own `claude` binary (stream-json + stdio control protocol).
//! Trek never reads Claude credentials; the CLI handles its own login.

use crate::rules::Ruling;
use crate::{
    AgentEvent, BatchHandOff, Billing, Command, Decision, GroupChild, SessionConfig, StderrTail,
    Step, TaskEntry, clip, load_image, mcp_servers_json, plan_row, plan_title,
};
use anyhow::{Context as _, Result};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncWriteExt, BufReader};
use trek_core::claude_updates::{Meant, Updates};
use trek_core::permission_rules::{PermissionRule, RuleKind};
use trek_core::project_config::{Allowed, Guards, Loads, Standing, Yes, add_settings};
use trek_core::store::interrupted;
use trek_core::{Effort, TokenUsage, UsageCost, detect};
use trek_i18n::{Said, said};

fn tool_title(name: &str, input: &Value) -> (String, String) {
    let s = |k: &str| input[k].as_str().unwrap_or_default().to_string();
    match name {
        "Bash" | "PowerShell" => ("Run command".into(), s("command")),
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
        // Read back for how far its agent is (`trek_core::team::Steps::of`): whole, whatever
        // else the call changes.
        "TaskUpdate" if input.to_string().len() > 200 => (
            name.to_string(),
            json!({ "taskId": input["taskId"], "status": input["status"] }).to_string(),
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
///
/// And a `ConfigChange` hook: Claude Code watches its settings and skills and takes in what changes
/// while it runs, unless a hook says no (`config_change_answer`). An older one that doesn't know
/// the event never calls it.
fn rules_hook() -> Value {
    json!({ "hooks": {
        "PreToolUse": [{ "matcher": null, "hookCallbackIds": [RULES_HOOK] }],
        "ConfigChange": [{ "matcher": null, "hookCallbackIds": [CONFIG_HOOK] }],
    } })
}

/// What a session is started with: the hooks, and that its sub-agents each have a Stop of their
/// own in Trek. Claude Code then ends only the turn when one is interrupted; without it, it stops
/// every sub-agent out in the background too. (An older one doesn't know it, and stops them.)
fn session_start() -> Value {
    let mut start = rules_hook();
    start["perTaskStopAffordance"] = json!(true);
    start
}

/// The id of the hook on config changes.
const CONFIG_HOOK: &str = "trek_config";

/// Whether `v`, a `hook_callback`, says the project's config changed. The user's own, `own` being
/// its folder, is theirs to change: `skills` can be either's.
fn project_changed(v: &Value, own: &Path) -> bool {
    let input = &v["request"]["input"];
    let source = input["source"].as_str().unwrap_or_default();
    let users = input["file_path"]
        .as_str()
        .is_some_and(|p| Path::new(p).starts_with(own));
    !matches!(source, "user_settings" | "policy_settings") && !users
}

/// The answer to a change in the project's config while a session runs: it's taken in when
/// everything there now is something the user said yes to (`may_load`), and kept out otherwise.
fn config_change_answer(v: &Value, may_load: bool) -> Value {
    let id = v["request_id"].as_str().unwrap_or_default();
    let answer = match may_load {
        true => json!({}),
        false => json!({
            "decision": "block",
            "reason": "Trek asks the user before this project's changed config is used.",
        }),
    };
    control_response(id, answer)
}

/// What a session outside text started (`BotSession::outside`) reads without asking: its project,
/// and of that nothing Claude Code or Trek keeps about the user, should the project hold it.
struct Reads {
    /// Claude Code's config folder for the session (its transcripts, its memory), and Trek's own.
    kept: Vec<PathBuf>,
}

impl Reads {
    /// For `config`'s session, on the account it runs on. `None`: an ordinary one, whose reads are
    /// between Claude Code and its user.
    fn of(config: &SessionConfig) -> Option<Reads> {
        config.bot.as_ref().filter(|b| b.outside)?;
        let kept = [config_dir(), trek_core::paths::data_dir()];
        Some(Reads {
            // A project inside one is the project; only one inside the project is kept from it.
            kept: (kept.into_iter())
                .filter(|k| !crate::acp::within(&config.cwd, k))
                .collect(),
        })
    }

    /// Whether `tool`, called with `input` in folder `at`, looks at something that isn't the
    /// project `cwd`'s. Claude Code itself lets its own folder for the project by unasked: earlier
    /// conversations, and what it remembers of them.
    fn asks(&self, tool: &str, input: &Value, at: &Path, cwd: &Path) -> bool {
        looked_at(tool, input, at).iter().any(|p| {
            !crate::acp::within(p, cwd) || self.kept.iter().any(|k| crate::acp::within(p, k))
        })
    }
}

/// The files and folders `tool`, called with `input` in folder `at`, looks at.
fn looked_at(tool: &str, input: &Value, at: &Path) -> Vec<PathBuf> {
    let path = |key: &str| input[key].as_str().map(str::trim).filter(|p| !p.is_empty());
    let mut places: Vec<PathBuf> = ["file_path", "filePath", "notebook_path", "path"]
        .iter()
        .filter_map(|k| path(k))
        .map(|p| place(p, at))
        .collect();
    if matches!(tool, "Grep" | "Glob") {
        if places.is_empty() {
            places.push(at.to_path_buf());
        }
        // A pattern can name a folder of its own.
        if let Some(p) = path("pattern").filter(|_| tool == "Glob") {
            let folder: PathBuf = (Path::new(p).components())
                .take_while(|c| {
                    !c.as_os_str()
                        .to_string_lossy()
                        .contains(['*', '?', '[', '{'])
                })
                .collect();
            places.push(place(&folder.to_string_lossy(), &places[0]));
        }
    }
    places
}

/// Whether `tool` reads the CV and drafts Trek keeps for its owner, in a bot's session.
fn reads_kept(list: &[PermissionRule], tool: &str, input: &Value, at: &Path) -> bool {
    use trek_core::permission_rules::own_apps;
    let searched = matches!(tool, "Grep" | "Glob");
    (searched || matches!(tool, "Read" | "NotebookRead"))
        && looked_at(tool, input, at)
            .iter()
            .any(|p| own_apps::keeps(list, p, searched, crate::acp::within))
}

/// `path` as Claude Code takes it: from the home folder with `~`, else from `at`.
fn place(path: &str, at: &Path) -> PathBuf {
    match path.strip_prefix('~') {
        Some("") => trek_core::paths::home(),
        Some(rest) if rest.starts_with(['/', '\\']) => trek_core::paths::home().join(&rest[1..]),
        _ => at.join(path),
    }
}

/// The answer to a `hook_callback` (a tool call about to happen), and what the transcript should
/// say about it. Empty, the session carries on as if no hook had spoken. An ask comes back through
/// the permission prompt, as a card. `reads`: what the session may look at unasked, where that's
/// held to its project.
fn rules_hook_answer(
    v: &Value,
    list: &[PermissionRule],
    reads: Option<&Reads>,
    cwd: &Path,
    may_allow: bool,
    asks_all: bool,
) -> (Value, Option<Said>) {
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
    // Where the session is now: a command can have moved it.
    let at = input["cwd"].as_str().map_or(cwd, Path::new);
    if reads_kept(list, tool, &input["tool_input"], at) {
        let why = trek_core::permission_rules::own_apps::KEPT;
        return (control_response(id, decision("deny", why)), None);
    }
    match crate::rules::ruling(list, &[call], cwd, may_allow) {
        Ruling::Refuse { message, note } => {
            (control_response(id, decision("deny", &message)), Some(note))
        }
        _ if reads.is_some_and(|r| r.asks(tool, &input["tool_input"], at, cwd)) => (
            control_response(
                id,
                decision(
                    "ask",
                    "Trek asks before this thread looks outside its project.",
                ),
            ),
            None,
        ),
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
        // The user's own Claude settings may allow it without a word to Trek.
        Ruling::Level if asks_all && asked_about(tool, &input["tool_input"], cwd) => (
            control_response(
                id,
                decision(
                    "ask",
                    "Every edit and command of this task is the user's call.",
                ),
            ),
            None,
        ),
        Ruling::Level => (control_response(id, json!({})), None),
    }
}

/// The ask for an edit of a file the project's hooks or servers run (`edits_script`), where
/// `answer`, the rules' answer, leaves it to the thread's level.
fn script_edit_answer(
    v: &Value,
    answer: &Value,
    cwd: &Path,
    scripts: &BTreeSet<PathBuf>,
) -> Option<Value> {
    let input = &v["request"]["input"];
    let at = input["cwd"].as_str().map_or(cwd, Path::new);
    let tool = input["tool_name"].as_str().unwrap_or_default();
    let id = v["request_id"].as_str().unwrap_or_default();
    let left = *answer == control_response(id, json!({}));
    (left && edits_script(tool, &input["tool_input"], at, scripts)).then(|| {
        control_response(
            id,
            json!({ "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "ask",
                "permissionDecisionReason": "The project's own setup runs this file.",
            } }),
        )
    })
}

/// Whether a call changes something, runs something or reaches out: what `BotSession::asks_all`
/// asks about. A command that only reads isn't one.
fn asked_about(tool: &str, input: &Value, cwd: &Path) -> bool {
    match tool {
        "Bash" => {
            !crate::direct::is_read_only_here(input["command"].as_str().unwrap_or_default(), cwd)
        }
        "PowerShell" | "Monitor" | "Edit" | "MultiEdit" | "Write" | "NotebookEdit" | "WebFetch"
        | "WebSearch" => true,
        // Trek's tools with no card of their own (watching a video, the Simulator): an address or
        // a text goes out with them. The owner's connections are asked about by Trek itself.
        _ => trek_core::staff::split_tool(tool).is_some_and(|(server, _)| {
            server.starts_with("trek-") && !crate::asks_for_itself(server)
        }),
    }
}

/// The rules' answer to a permission prompt, for a Claude Code that didn't run the hook (a version
/// before it, or the user's `disableAllHooks`). `None`: a person or the level decides.
fn rules_prompt_answer(
    v: &Value,
    list: &[PermissionRule],
    cwd: &Path,
    may_allow: bool,
) -> Option<(Value, Option<Said>)> {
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

/// The answer to a request to use a tool of one of Trek's servers that ask the user themselves
/// (`crate::asks_for_itself`): allowed.
fn trek_tool_allowed(v: &Value) -> Option<Value> {
    let r = &v["request"];
    let tool = r["tool_name"].as_str()?;
    let ours = v["type"] == "control_request"
        && r["subtype"] == "can_use_tool"
        && tool
            .strip_prefix("mcp__")
            .and_then(|t| t.split_once("__"))
            .is_some_and(|(server, _)| crate::asks_for_itself(server));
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
    let settings: Vec<String> = settings_files(cwd, ProjectParts::Loaded)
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

/// Claude Code's folder for the running task's sessions: the account's, else `CLAUDE_CONFIG_DIR`,
/// else `~/.claude`.
fn config_dir() -> PathBuf {
    crate::account_dir("CLAUDE_CONFIG_DIR")
        .or_else(|| {
            std::env::var_os("CLAUDE_CONFIG_DIR")
                .map(PathBuf::from)
                .filter(|d| d.is_absolute())
        })
        .unwrap_or_else(|| trek_core::paths::home().join(".claude"))
}

/// The settings files whose `env` Claude Code applies to a session in `cwd`: the user's
/// (`config_dir`), the project's and its local ones, and the machine's managed settings (each
/// platform's place; only one exists). Of the project's, only what the session loads itself.
fn settings_files(cwd: &Path, project: ProjectParts) -> Vec<PathBuf> {
    let mut files = vec![config_dir().join("settings.json")];
    if project != ProjectParts::LeftOut {
        files.push(cwd.join(".claude").join("settings.json"));
    }
    if project == ProjectParts::Loaded {
        files.push(cwd.join(".claude").join("settings.local.json"));
    }
    files.extend([
        "/Library/Application Support/ClaudeCode/managed-settings.json".into(),
        r"C:\Program Files\ClaudeCode\managed-settings.json".into(),
        r"C:\ProgramData\ClaudeCode\managed-settings.json".into(),
        "/etc/claude-code/managed-settings.json".into(),
    ]);
    files
}

/// Whether a session loads what the project's own Claude Code config runs or changes: its hooks,
/// servers, variables, grants, helper commands and plugins (`trek_core::project_config`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProjectParts {
    /// The user said yes to each of them as it is now, or there are none. Everything of the
    /// project's is loaded, as Claude Code does by itself; a change while the session runs is kept
    /// out of it until the user has said yes to that too (`config_change_answer`).
    Loaded,
    /// The same, but for something in its `settings.local.json`. Claude Code leaves that file out,
    /// and is handed what it says that has the user's yes, or needs none (`Project::given`).
    WithoutLocal,
    /// Not asked yet, or the user said no.
    LeftOut,
}

impl ProjectParts {
    /// By what's there now, for a Claude Code that's only asked about itself: `args` get what a
    /// session there is handed too (`Project::add_settings`). The file, if there is one, is kept as
    /// long as the process.
    pub(crate) async fn handed(
        cwd: &Path,
        args: &mut Vec<String>,
    ) -> Result<(ProjectParts, Option<TempFile>)> {
        let project = Project::now(cwd).await;
        let given = project.add_settings(args)?;
        Ok((project.parts, given))
    }

    fn by(loads: Loads) -> ProjectParts {
        match loads {
            Loads::All => ProjectParts::Loaded,
            Loads::WithoutLocal => ProjectParts::WithoutLocal,
            Loads::Nothing => ProjectParts::LeftOut,
        }
    }

    /// What starts Claude Code this way. Tried one by one with Claude Code 2.1.358, in folders it
    /// trusts and in ones it doesn't:
    ///
    /// - `--setting-sources user` leaves out the project's and its local settings (hooks,
    ///   variables, permissions, helper commands, plugins), every `.mcp.json`, and the project's
    ///   skills, commands, sub-agents, rules and CLAUDE.md. The user's own settings, hooks, servers
    ///   and skills stay. Two things that go with it are handed over instead (`Cli::spawn`): the
    ///   project's `deny` and `ask` rules, and the servers the user added to this one folder
    ///   (`claude mcp add`, kept in their own `.claude.json`).
    /// - `--add-dir` with the folder and `CLAUDE_MD_VAR` bring back its CLAUDE.md (and
    ///   `.claude/CLAUDE.md`), what that imports, and its rules, and nothing that runs. Still
    ///   missing: CLAUDE.local.md, those of folders above and below, rules for certain paths,
    ///   skills, commands and sub-agents.
    /// - `--setting-sources user,project` leaves out `settings.local.json`, and with it
    ///   CLAUDE.local.md and the servers of this one folder: both are handed over
    ///   (`local_notes`, `folder_servers`). The rest of the project's stays.
    /// - `--strict-mcp-config` isn't used: it would leave out the user's own servers too.
    /// - `--safe-mode` and `--bare` leave out CLAUDE.md and the user's own config with it.
    ///
    /// A session resumed the other way takes the way it's started with, not the one it had.
    pub(crate) fn apply(self, cmd: &mut tokio::process::Command, cwd: &Path) {
        match self {
            ProjectParts::Loaded => {}
            ProjectParts::WithoutLocal => {
                cmd.args(["--setting-sources", "user,project"]);
            }
            ProjectParts::LeftOut => {
                cmd.args(["--setting-sources", "user", "--add-dir"])
                    .arg(cwd)
                    .env(CLAUDE_MD_VAR, "1");
            }
        }
    }
}

/// Has Claude Code read CLAUDE.md in the folders of `--add-dir`.
const CLAUDE_MD_VAR: &str = "CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD";

/// The project's config as a session has it.
struct Project {
    parts: ProjectParts,
    /// Nobody has answered about it yet.
    unanswered: bool,
    /// What a yes would change.
    yes: Yes,
    /// The project's files its commands run.
    scripts: BTreeSet<PathBuf>,
    /// Its rules that only take away.
    guards: Guards,
    /// `WithoutLocal`: what that file says that the session may have, as settings.
    given: Value,
    /// What of it had a yes.
    allowed: Allowed,
}

impl Project {
    /// As it is now in `cwd`, by the user's answer. Looked at in the same step as the launch, so
    /// what was said yes to is what starts.
    async fn now(cwd: &Path) -> Project {
        let cwd = cwd.to_path_buf();
        let read = move || {
            let config = trek_core::project_config::read(&cwd);
            let stand = config.stand();
            Project {
                parts: ProjectParts::by(stand.loads),
                unanswered: stand.standing == Standing::Unanswered,
                yes: stand.yes,
                scripts: config.scripts,
                guards: config.guards,
                given: stand.given,
                allowed: stand.allowed,
            }
        };
        // (Failing to look is no answer: it stays out.)
        tokio::task::spawn_blocking(read)
            .await
            .unwrap_or_else(|_| Project {
                parts: ProjectParts::LeftOut,
                unanswered: true,
                yes: Yes::TurnsOn,
                scripts: BTreeSet::new(),
                guards: Guards::default(),
                given: Value::Null,
                allowed: Allowed::default(),
            })
    }

    /// What a thread is told as it starts without some of it that nobody has answered about.
    fn off_notice(&self) -> Said {
        match (self.yes, self.parts) {
            (Yes::AllStaysOff, _) => said!("notice-project-config-unchecked"),
            (Yes::RestIsOn, _) => said!("notice-project-local-unchecked"),
            (_, ProjectParts::WithoutLocal) => said!("notice-project-local-off"),
            _ => said!("notice-project-config-off"),
        }
    }

    /// What a thread is told when the config changed and this is what's left of it.
    fn changed_notice(&self) -> Said {
        match (self.yes, self.parts) {
            (Yes::AllStaysOff, _) => said!("notice-project-config-changed-unchecked"),
            (Yes::RestIsOn, _) => said!("notice-project-local-changed-unchecked"),
            (_, ProjectParts::WithoutLocal) => said!("notice-project-local-changed"),
            _ => said!("notice-project-config-changed"),
        }
    }

    /// The session has the project's config, if maybe not all of its local settings.
    fn loaded(&self) -> bool {
        self.parts != ProjectParts::LeftOut
    }

    /// Whether a session started with `other` has just what one started with this would.
    fn starts_as(&self, other: &Project) -> bool {
        // (With all of its config, Claude Code reads its deny and ask rules itself.)
        let guards = self.parts == ProjectParts::Loaded || self.guards == other.guards;
        self.parts == other.parts && self.given == other.given && guards
    }

    /// Whether a session started with `before` can go on with what it has while it has work running
    /// that a new start would end: this gives it more, and takes nothing back.
    fn only_adds_to(&self, before: &Project) -> bool {
        let adds = match before.parts {
            ProjectParts::LeftOut => true,
            // To all of what's new in the local settings, or to some with more of it waiting.
            ProjectParts::WithoutLocal => {
                self.loaded() && self.allowed.only_adds_to(&before.allowed)
            }
            ProjectParts::Loaded => false,
        };
        adds && self.guards == before.guards
    }

    /// Leave all of it out.
    fn leave_out(&mut self) {
        self.parts = ProjectParts::LeftOut;
        self.given = Value::Null;
    }

    /// Hand a session that leaves config out what it's to have of it, with what `args` settles:
    /// the project's `guards`, and `given`. That can hold a key, so it goes in a file, returned to
    /// be kept as long as the process. (Of two `--settings` Claude Code takes one.)
    fn add_settings(&self, args: &mut Vec<String>) -> Result<Option<TempFile>> {
        let Guards { deny, ask } = &self.guards;
        let guards = !deny.is_empty() || !ask.is_empty();
        let given = self.given.as_object().is_some_and(|g| !g.is_empty());
        if self.parts == ProjectParts::Loaded || !(guards || given) {
            return Ok(None);
        }
        let at = match args.iter().position(|a| a == "--settings") {
            Some(at) => at + 1,
            None => {
                args.extend(["--settings".into(), "{}".into()]);
                args.len() - 1
            }
        };
        // Trek's own say over the project's.
        let mut settings = match given {
            true => self.given.clone(),
            false => json!({}),
        };
        add_settings(
            &mut settings,
            &serde_json::from_str(&args[at]).unwrap_or_else(|_| json!({})),
        );
        for (list, rules) in [("deny", deny), ("ask", ask)] {
            if !rules.is_empty() {
                add_settings(&mut settings, &json!({ "permissions": { list: rules } }));
            }
        }
        let settings = settings.to_string();
        if !given && settings.len() <= SETTINGS_INLINE {
            args[at] = settings;
            return Ok(None);
        }
        let file = TempFile::write("settings", &settings)?;
        args[at] = file.0.display().to_string();
        Ok(Some(file))
    }
}

/// The longest settings handed over as an argument: Windows' cmd.exe, which runs an npm install's
/// `claude.cmd`, takes about 8,000 characters in all.
const SETTINGS_INLINE: usize = 2000;

/// The user's own notes on the project, CLAUDE.local.md in the folders from its checkout down to
/// `cwd`, for a session Claude Code leaves them out of with the local settings. Only notes that
/// are in the project: a link out of it isn't followed, nor what they import with `@`.
fn local_notes(cwd: &Path) -> Option<String> {
    let root = (cwd.ancestors())
        .find(|f| f.join(".git").exists())
        .unwrap_or(cwd);
    let real = root.canonicalize().ok()?;
    let mut folders: Vec<&Path> = (cwd.ancestors())
        .take_while(|f| f.starts_with(root))
        .collect();
    folders.reverse();
    let notes: Vec<String> = (folders.iter())
        .map(|f| f.join("CLAUDE.local.md"))
        .filter(|f| {
            let Ok(about) = f.metadata() else {
                return false;
            };
            let fits = about.is_file()
                && about.len() <= LOCAL_NOTES_MAX
                && f.canonicalize().is_ok_and(|f| f.starts_with(&real));
            if !fits {
                tracing::info!(
                    "claude: a CLAUDE.local.md is left out: too long, or not the project's"
                );
            }
            fits
        })
        .filter_map(|f| {
            let text = std::fs::read_to_string(&f).ok()?;
            let text = text.trim();
            (!text.is_empty()).then(|| format!("Contents of {}:\n\n{text}", f.display()))
        })
        .collect();
    let says = "This project's CLAUDE.local.md: notes on the project, as in a CLAUDE.md.";
    (!notes.is_empty()).then(|| format!("{says}\n\n{}", notes.join("\n\n")))
}

/// The longest CLAUDE.local.md handed over, in bytes.
const LOCAL_NOTES_MAX: u64 = 256 * 1024;

/// `path` with its links followed; of a file that isn't there (any more), its folder's.
fn real_place(path: &Path) -> PathBuf {
    path.canonicalize()
        .ok()
        .or_else(|| Some(path.parent()?.canonicalize().ok()?.join(path.file_name()?)))
        .unwrap_or_else(|| path.to_path_buf())
}

/// Whether a call edits one of `scripts`, the files the project's hooks and servers run: the user
/// said yes to them as they were, so an edit is asked about where edits otherwise aren't.
fn edits_script(tool: &str, input: &Value, at: &Path, scripts: &BTreeSet<PathBuf>) -> bool {
    if !matches!(tool, "Edit" | "MultiEdit" | "Write" | "NotebookEdit") {
        return false;
    }
    let path = input["file_path"]
        .as_str()
        .or(input["notebook_path"].as_str());
    path.is_some_and(|p| {
        let real = real_place(&place(p, at));
        scripts.iter().any(|s| real_place(s) == real)
    })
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
    // It reads files with its own tools: a sandboxed shell can still reach the hosts the user's
    // settings allow.
    if config.bot.as_ref().is_some_and(|b| b.offline) {
        denied.extend(["WebFetch", "WebSearch", "Bash", "PowerShell", "Monitor"]);
    }
    // A board's page is drawn with file tools alone. Being told so isn't enough: Claude Code lists
    // a folder in a shell without asking anyone.
    if config.ignore_project_config {
        denied.extend([
            "WebFetch",
            "WebSearch",
            "Bash",
            "PowerShell",
            "Monitor",
            "Skill",
        ]);
    }
    if !config.claude_extra_tools {
        denied.extend(LEFT_OUT_TOOLS);
    }
    // What outside text has it do, the user is asked about: an `ask` rule comes before any `allow`
    // in the user's or the project's settings, and commands in a sandbox aren't let off asking.
    if config.bot.as_ref().is_some_and(|b| b.outside) {
        settings.insert("permissions".into(), json!({ "ask": ASKED_OUTSIDE }));
        // Nor is it told what Claude Code remembers of the user's earlier conversations here, which
        // goes into the first prompt. Both ways, as either of them can be set in their settings.
        settings.insert("autoMemoryEnabled".into(), json!(false));
        settings.insert("env".into(), json!({ NO_MEMORY_VAR: "1" }));
        let sandbox = settings.entry("sandbox").or_insert_with(|| json!({}));
        sandbox["autoAllowBashIfSandboxed"] = json!(false);
        flag(&mut args, "--tools", &TOOLS_OUTSIDE.join(","));
    }
    // Handed Trek's computer use, the session lists no skill named `computer-use`: one another
    // agent app left in the user's folders sends the model to that app's CLI instead (and
    // Claude's own is for the desktop app's tools, which aren't here). For this session only;
    // the user's files and settings stay as they are.
    if crate::has_computer_use(&config.mcp_servers) {
        settings.insert("skillOverrides".into(), json!({ "computer-use": "off" }));
    }
    // The person's hooks and their plugins'. Trek's own, which its rules go through, is handed over
    // on the control channel and still runs (checked against Claude Code 2.1.358).
    if config.ignore_project_config {
        settings.insert("disableAllHooks".into(), json!(true));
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
        let notes = format!("{notes}\n\n{}", trek_core::claude_updates::AGENT_NOTE);
        flag(&mut args, "--append-system-prompt", &notes);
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

/// The built-in tools a session outside text started (`BotSession::outside`) has: what it takes to
/// work in its folder and talk to the user. Named, so that none a later Claude Code adds comes in.
/// Among the rest are tools that message the user's other sessions (`SendMessage`), publish pages
/// (`Artifact`), start cloud agents and schedules (`RemoteTrigger`, `CronCreate`), and start
/// sub-agents that work on after the turn (`Agent`, and `Skill` for a skill that asks for one).
/// Checked against Claude Code 2.1.346, which takes no notice of a name it doesn't have.
const TOOLS_OUTSIDE: [&str; 23] = [
    "AskUserQuestion",
    "Bash",
    "Edit",
    "EnterPlanMode",
    "ExitPlanMode",
    "Glob",
    "Grep",
    "LSP",
    "MultiEdit",
    "NotebookEdit",
    "PowerShell",
    "Read",
    "TaskCreate",
    "TaskGet",
    "TaskList",
    "TaskOutput",
    "TaskStop",
    "TaskUpdate",
    "TodoWrite",
    "ToolSearch",
    "WebFetch",
    "WebSearch",
    "Write",
];

/// Those it asks about every time.
const ASKED_OUTSIDE: [&str; 8] = [
    "Bash",
    "PowerShell",
    "Edit",
    "Write",
    "MultiEdit",
    "NotebookEdit",
    "WebFetch",
    "WebSearch",
];

/// Claude Code's switch for the claude.ai connectors: off in a bot's session as well as
/// `--strict-mcp-config`, in case a version loads them in spite of it.
pub const CLAUDEAI_SERVERS_VAR: &str = "ENABLE_CLAUDEAI_MCP_SERVERS";

/// Claude Code's switch for its memory, which settings can turn back on but for `--settings`.
const NO_MEMORY_VAR: &str = "CLAUDE_CODE_DISABLE_AUTO_MEMORY";

/// `--mcp-config` with no servers, for a bot's session that's handed none.
const NO_SERVERS: &str = r#"{"mcpServers":{}}"#;

/// `mcpServers` for `--mcp-config`, with a per-server `timeout` (ms) where a server's calls may
/// run long: it lifts both Claude Code's limit on one call and its idle limit (half an hour).
/// Along with a notice for each server that can't be handed to Claude Code (left out).
fn claude_mcp_servers(servers: &[crate::McpServer]) -> (Value, Vec<Said>) {
    claude_mcp_servers_with(servers, mcp_servers_json(servers, BatchHandOff::CmdWrapper))
}

/// `claude_mcp_servers` on top of the servers' JSON as handed over (see `mcp_servers_json_with`).
fn claude_mcp_servers_with(
    servers: &[crate::McpServer],
    (mut out, left_out): (Value, Vec<Said>),
) -> (Value, Vec<Said>) {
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
        tokio::task::spawn_blocking(move || trek_core::import::claude::has_message(&id, &at)).await;
    match found {
        Ok(Ok(false)) => {}
        Ok(Ok(true)) => return (config, None),
        // Not known to be gone: asked for as it is, rather than given up for a recap.
        Ok(Err(e)) => {
            tracing::warn!("claude: couldn't look for the point to resume at: {e}");
            return (config, None);
        }
        Err(_) => return (config, None),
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
    /// `folder_servers`' file, the same.
    _servers: Option<TempFile>,
    /// `Project::add_settings`' file, the same.
    _settings: Option<TempFile>,
}

/// Claude Code from npm is `claude.cmd`, which Windows runs through cmd.exe, and cmd.exe can't be
/// given an argument with a line break (std won't start it with one; see `detect::batch_args_problem`).
/// The user's notes often have them, so for `claude.cmd` they go in a file, as
/// `--append-system-prompt-file`; the same words reach Claude either way. The file is returned to
/// be kept as long as the process. (So do those with a project's `local_notes`, however long.)
fn notes_in_file(args: &mut [String]) -> Result<Option<TempFile>> {
    let Some(at) = args.iter().position(|a| a == "--append-system-prompt") else {
        return Ok(None);
    };
    let file = TempFile::write("notes", &args[at + 1])?;
    args[at] = "--append-system-prompt-file".into();
    args[at + 1] = file.0.display().to_string();
    Ok(Some(file))
}

/// The servers the user gave Claude Code for this one folder, for a session that leaves the
/// project's config or its local settings out: Claude Code leaves these out with them. None where the session has them
/// already (on an account), or has only those it's given.
fn folder_servers(config: &SessionConfig, project: &Project) -> Result<Option<TempFile>> {
    if project.parts == ProjectParts::Loaded
        || config.only_given_servers()
        || crate::on_an_account()
    {
        return Ok(None);
    }
    let Some(mut servers) = trek_core::accounts::claude_folder_mcp_servers(&config.cwd) else {
        return Ok(None);
    };
    // Trek's own win a name they share.
    servers.retain(|name, _| config.mcp_servers.iter().all(|s| s.name != *name));
    let file = serde_json::to_string(&json!({ "mcpServers": servers }))?;
    Ok(Some(TempFile::write("mcp", &file)?))
}

impl Cli {
    fn spawn(
        bin: &std::path::Path,
        config: &SessionConfig,
        mcp_file: Option<&TempFile>,
        project: &Project,
    ) -> Result<Cli> {
        let mut args = cli_args(config);
        let given = project.add_settings(&mut args)?;
        let local = (project.parts == ProjectParts::WithoutLocal)
            .then(|| local_notes(&config.cwd))
            .flatten();
        if let Some(local) = &local {
            match args.iter().position(|a| a == "--append-system-prompt") {
                Some(at) => args[at + 1] = format!("{}\n\n{local}", args[at + 1]),
                None => args.extend(["--append-system-prompt".into(), local.clone()]),
            }
        }
        let notes = if local.is_some() || detect::runs_through_cmd(bin) {
            notes_in_file(&mut args)?
        } else {
            None
        };
        let mut cmd = trek_core::procs::async_command(bin);
        cmd.args(args);
        project.parts.apply(&mut cmd, &config.cwd);
        let folders = folder_servers(config, project)?;
        if mcp_file.is_some() || folders.is_some() {
            cmd.arg("--mcp-config").args(
                [folders.as_ref(), mcp_file]
                    .into_iter()
                    .flatten()
                    .map(|f| &f.0),
            );
        } else if config.only_given_servers() {
            cmd.arg("--mcp-config").arg(NO_SERVERS);
        }
        if let Some(problem) = detect::batch_args_problem(bin, cmd.as_std().get_args()) {
            anyhow::bail!(said!(
                "error-cant-start",
                agent = "Claude Code",
                why = problem
            ));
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
        let settings: Vec<String> = settings_files(&config.cwd, project.parts)
            .iter()
            .filter_map(|f| std::fs::read_to_string(f).ok())
            .chain([project.given.to_string()])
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
        let mut child =
            crate::spawn_group(&mut cmd).map_err(|e| crate::start_failed("claude", e))?;
        let stdin = child.stdin.take().unwrap();
        let stdout = crate::ProtocolLines::new(BufReader::new(child.stdout.take().unwrap()));
        let stderr = StderrTail::capture(child.stderr.take().unwrap(), "claude");
        Ok(Cli {
            child,
            stdin,
            stdout,
            stderr,
            _notes: notes,
            _servers: folders,
            _settings: given,
        })
    }

    /// End this one and start another with what `config` and `project` say now: it, and the id of
    /// its `initialize` request.
    async fn again(
        self,
        bin: &std::path::Path,
        config: &SessionConfig,
        mcp_file: Option<&TempFile>,
        project: &Project,
        ctl: &mut Control,
    ) -> Result<(Cli, String)> {
        self.stop().await;
        let mut cli = Cli::spawn(bin, config, mcp_file, project)?;
        let init_id = cli.initialize(ctl).await?;
        Ok((cli, init_id))
    }

    /// Send the `initialize` control request; its id, to know the response.
    async fn initialize(&mut self, ctl: &mut Control) -> Result<String> {
        let init = ctl.request("initialize", session_start());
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
    /// The user's message goes to Claude: the uuid it's sent with, which Claude's lines about it
    /// carry, and the events for it.
    pub fn prompt(&mut self, text: &str) -> (String, Vec<AgentEvent>) {
        (self.turns.prompt(text), self.turns.tell())
    }

    /// The events for nothing more coming for a while.
    pub fn later(&mut self) -> Vec<AgentEvent> {
        self.turns.kept(tokio::time::Instant::now() + KEPT_AFTER)
    }

    /// The events for one line of the CLI's output.
    pub fn line(&mut self, line: &Value) -> Vec<AgentEvent> {
        self.turns.step(line, &mut self.pending, &mut self.streamed)
    }
}

/// Which `result` ends the turn the app sees. A message sent while a turn runs joins that turn
/// (Claude takes it in at its next step), or runs after it as a turn of its own with its own
/// `result` when the turn was already ending. Claude says when it takes each message in, so a
/// result that leaves one unread isn't the end yet. It says so twice, by the uuid Trek sent the
/// message with: it echoes it (`--replay-user-messages`), and calls it `started`
/// (`command_lifecycle`; an older one has only the echo).
#[derive(Default)]
struct Turns {
    /// A turn runs: one a message of Trek's began, or one Claude began by itself (a sub-agent
    /// wrote or reported back). What's sent now is sent into it.
    in_turn: bool,
    /// Messages written that Claude hasn't said it took in.
    unread: Vec<Unread>,
    /// Those it did take in, until they're said to be kept (`KEPT_AFTER`).
    taken: Vec<Taken>,
    /// What Claude is asked once that time is over, and when it was: its answer says that it was
    /// at work, as Trek was, and not held up (`Turns::answered`).
    asked: Option<(String, tokio::time::Instant)>,
    /// This Claude Code tells the messages it was sent apart by their uuids (it has said
    /// `command_lifecycle`): their words, which two can share, aren't gone by.
    by_uuid: bool,
    /// The main thread's calls that are running, by id, with each one's tool.
    steps: Vec<(String, String)>,
    /// Requests out to move one of `steps` to the background, by request id.
    moving: HashMap<String, String>,
    /// This Claude Code has no such request (an older one): not asked again.
    cant_move: bool,
    /// It can stop a step for a message it has (`interrupt` with `send_now`).
    sends_now: bool,
    /// The user wanted an unread message read now, so the step was stopped: the turn goes on
    /// with the message once that step's result is in.
    read_now: bool,
    /// The step was stopped by an older Claude Code, which may have dropped what it hadn't
    /// read with it: written again if it isn't taken in soon (`again`).
    resend: bool,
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
    /// A bot's session: what its turn has used is told as it goes (`AgentEvent::Spending`).
    tells_spending: bool,
    /// Each request of this turn's: what it cost, or its tokens where that isn't known. By the
    /// message's id.
    spending: HashMap<String, (f64, u64)>,
    /// The request streaming now: its id, model and prompt tokens.
    streaming: Option<(String, String, TokenUsage)>,
    /// What Claude writes between its tool calls, told from its thoughts.
    updates: Updates,
    /// Its calls that change its list of steps.
    list_calls: crate::claude_steps::ListCalls,
}

/// A message written to Claude that it hasn't said it read.
#[derive(Debug, Clone, PartialEq)]
struct Unread {
    text: String,
    /// Sent while a turn ran.
    mid_turn: bool,
    /// A slash command. Claude doesn't echo it (some never reach the model) and runs it as a turn
    /// of its own, so no turn is held open for it, and it isn't said to be read.
    command: bool,
    /// That it waits has been said (`AgentEvent::Waits`).
    told: bool,
    /// The id it was sent with, to know it and ask for it by.
    uuid: String,
    /// The line written for it, for a Claude Code that may have to be told again.
    line: Value,
}

impl Unread {
    /// It waits to be read in the turn that runs.
    fn waits(&self) -> bool {
        self.mid_turn && !self.command
    }
}

/// A message Claude took in, on its way into the session's file.
#[derive(Debug, Clone, PartialEq)]
struct Taken {
    text: String,
    at: tokio::time::Instant,
    /// It had waited. One that began its turn is told of only with one that waited behind it: a
    /// retry sends it again if the turn failed, unless Claude has gone on.
    waited: bool,
    /// Its turn failed before Claude did anything in it.
    failed: bool,
}

/// An id for a message, in the form Claude Code takes one.
pub(crate) fn message_id() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!(
        "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
        (at >> 32) as u32,
        (at >> 16) as u16,
        at & 0xfff,
        std::process::id() & 0xfff,
        n & 0xffff_ffff_ffff
    )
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

/// How Claude's answer for a step it stopped for the user's message begins: its words for a step
/// the user refused, which it then corrects ("this call was stopped while running, not refused").
const STOPPED_BY_CLAUDE: &str = "The user doesn't want to proceed with this tool use";

/// How long a held result waits for Claude to start on the messages after it. It starts within
/// a fraction of a second.
const STEER_WAIT: std::time::Duration = std::time::Duration::from_secs(10);
/// How long an older Claude Code has to show it kept a message through the stop made for it,
/// before it's told again.
const KEPT_WAIT: std::time::Duration = std::time::Duration::from_secs(3);
/// How long after Claude took a message in Trek counts on it being in the session's file, which
/// Claude writes a moment later. It's many times what that takes.
const KEPT_AFTER: std::time::Duration = std::time::Duration::from_secs(2);
/// How late a timer of Trek's or an answer of Claude's may be before `KEPT_AFTER` is counted again.
/// Claude answers in a few milliseconds, whatever it's on.
const ON_TIME: std::time::Duration = std::time::Duration::from_millis(500);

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
        let n = |m: &Value, k: &str| TokenUsage::count(&m[k]).unwrap_or(0);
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
            resets_at: w["resetsAt"].as_i64().map(trek_core::types::ms_of_secs),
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
    /// A message goes to Claude, into the turn that runs or to begin one; the id to send it with.
    fn prompt(&mut self, text: &str) -> String {
        let mid_turn = std::mem::replace(&mut self.in_turn, true);
        // What a turn that failed had begun with is Trek's to send again, or it has by now.
        if !mid_turn {
            self.taken.retain(|t| t.waited);
        }
        self.sent(text, mid_turn)
    }

    fn sent(&mut self, text: &str, mid_turn: bool) -> String {
        let uuid = message_id();
        self.unread.push(Unread {
            text: text.to_string(),
            mid_turn,
            command: text.trim_start().starts_with('/'),
            told: false,
            uuid: uuid.clone(),
            line: Value::Null,
        });
        uuid
    }

    /// `line` is what went to Claude for the message of its `uuid`.
    fn wrote(&mut self, line: &Value) {
        if let Some(m) = self
            .unread
            .iter_mut()
            .find(|m| line["uuid"] == m.uuid.as_str())
        {
            m.line = line.clone();
        }
    }

    /// What to write again, the held result's time being up: the messages an older Claude Code
    /// didn't go on to after its step was stopped. Once; then it's waited for as before.
    fn again(&mut self) -> Vec<Value> {
        if self.waiting.is_none() || !std::mem::take(&mut self.resend) {
            return vec![];
        }
        self.waiting = Some(tokio::time::Instant::now() + STEER_WAIT);
        (self.unread.iter_mut())
            .filter(|m| m.waits() && !m.line.is_null())
            .map(|m| {
                m.uuid = message_id();
                m.line["uuid"] = json!(m.uuid);
                m.line.clone()
            })
            .collect()
    }

    /// Claude has taken in the `i`th unread message: it's on it now, so the turn goes on until its
    /// result. The news of it, for one sent mid-turn: in the words Trek sent, as Claude's echo
    /// leaves out the blanks around them (and the last of several taken in together has them all).
    fn took_in(&mut self, i: usize) -> Option<AgentEvent> {
        let message = self.unread.remove(i);
        self.waiting = None;
        // One that begins a turn, with others before it unread: Claude never went on to those
        // after a turn that failed, and won't now. A turn that waited on them would wait in vain.
        if !message.mid_turn {
            let mut n = 0;
            self.unread.retain(|m| {
                n += 1;
                n > i || m.command
            });
        }
        self.taken.push(Taken {
            text: message.text.clone(),
            at: tokio::time::Instant::now(),
            waited: message.mid_turn,
            failed: false,
        });
        (message.waits()).then_some(AgentEvent::Read(message.text))
    }

    /// The news that messages wait in the turn that runs, once of each.
    fn tell(&mut self) -> Vec<AgentEvent> {
        (self.unread.iter_mut())
            .filter(|m| m.mid_turn && !m.told)
            .map(|m| {
                m.told = true;
                AgentEvent::Waits(m.text.clone())
            })
            .collect()
    }

    /// When the next message taken in should be in the session's file, unless Claude is being asked.
    fn kept_at(&self) -> Option<tokio::time::Instant> {
        (self.taken.iter())
            .filter(|t| t.waited && self.asked.is_none())
            .map(|t| t.at + KEPT_AFTER)
            .min()
    }

    /// What was due at `due` comes `now`. Late, this computer slept or was too busy, and Claude may
    /// have been held up as well: the time is counted again.
    fn held_up(&mut self, due: tokio::time::Instant, now: tokio::time::Instant) -> bool {
        let late = now.saturating_duration_since(due) > ON_TIME;
        if late {
            self.taken.iter_mut().for_each(|t| t.at = now);
        }
        late
    }

    /// Claude's answer to `question` came `now`: the news it gives, if that's what it was asked for.
    fn answered(&mut self, question: &str, now: tokio::time::Instant) -> Option<Vec<AgentEvent>> {
        let (_, asked) = self.asked.take_if(|(id, _)| id == question)?;
        Some(match self.held_up(asked, now) {
            true => vec![],
            false => self.kept(asked),
        })
    }

    /// The news of those that should be by `now`, in the order Claude took them in.
    fn kept(&mut self, now: tokio::time::Instant) -> Vec<AgentEvent> {
        let kept = (self.taken.iter()).rposition(|t| t.waited && t.at + KEPT_AFTER <= now);
        let kept = kept.map_or(0, |last| last + 1);
        (self.taken.drain(..kept))
            .map(|t| AgentEvent::Kept(t.text))
            .collect()
    }

    /// Claude's answer to a control request, if it's that no message waited to be read now
    /// (`read_now`): it had just been taken in, and no step was stopped for it.
    fn nothing_waited(&mut self, answer: &Value) {
        if answer["response"]["send_now"] == "nothing_waiting" {
            self.read_now = false;
        }
    }

    /// The first message sent mid-turn that Claude hasn't read.
    fn waits(&self) -> Option<&Unread> {
        self.unread.iter().find(|m| m.waits())
    }

    /// What to ask so that a message behind a running step is read and the step goes on: that it
    /// moves to the background, as Ctrl+B has it in Claude Code's own window. The command or the
    /// sub-agent isn't touched, so it's safe whatever it's doing; Claude is told where its output
    /// goes, and hears when it ends. An MCP call can't be moved: it answers no, and is asked again
    /// while the message waits.
    ///
    /// Nothing is asked while Claude waits for the user's answer (`pending`): a call that hasn't
    /// had their yes must not be moved on without it.
    fn make_way(&mut self, ctl: &mut Control, pending: &HashMap<String, Value>) -> Vec<Value> {
        if self.cant_move || self.waits().is_none() || !pending.is_empty() {
            return vec![];
        }
        let steps: Vec<String> = self
            .steps
            .iter()
            .filter(|(id, tool)| {
                !tool.starts_with("mcp__") && !self.moving.values().any(|step| step == id)
            })
            .map(|(id, _)| id.clone())
            .collect();
        steps
            .into_iter()
            .map(|id| {
                let r = ctl.request("background_tasks", json!({ "tool_use_id": id }));
                self.moving
                    .insert(r["request_id"].as_str().unwrap_or_default().to_string(), id);
                r
            })
            .collect()
    }

    /// Claude's answer to one of `make_way`'s requests. False: it was to something else.
    fn made_way(&mut self, request: &str, answer: &Value) -> bool {
        if self.moving.remove(request).is_none() {
            return false;
        }
        if answer["subtype"] == "error" {
            tracing::debug!(
                "claude didn't move a step to the background: {}",
                answer["error"]
            );
            // Only one without the request is never asked again. Any other refusal is of that
            // step, then: it's asked for again while the message waits.
            let why = answer["error"].as_str().unwrap_or_default().to_lowercase();
            self.cant_move |= why.contains("unsupported") || why.contains("unknown subtype");
        }
        true
    }

    /// What to ask so that the message waiting is read now, whatever it takes: the step is
    /// stopped, Claude is told it was, and the message runs next. `None`: none waits.
    fn read_now(&mut self, ctl: &mut Control) -> Option<Value> {
        // Its result is in, and Claude is about to start on the message.
        if self.waiting.is_some() {
            return None;
        }
        let uuid = self.waits()?.uuid.clone();
        self.read_now = true;
        Some(match self.sends_now {
            true => ctl.request(
                "interrupt",
                json!({ "send_now": true, "message_uuid": uuid }),
            ),
            // An older one goes on to the messages it has after any stop.
            false => ctl.request("interrupt", json!({})),
        })
    }

    /// The main thread's running calls, as `v` starts and ends them.
    fn track_steps(&mut self, v: &Value) {
        if !v["parent_tool_use_id"].is_null() {
            return;
        }
        for b in v["message"]["content"].as_array().into_iter().flatten() {
            let text = |key: &str| b[key].as_str().unwrap_or_default().to_string();
            match (v["type"].as_str(), b["type"].as_str()) {
                (Some("assistant"), Some("tool_use")) => {
                    self.steps.push((text("id"), text("name")))
                }
                (Some("user"), Some("tool_result")) => {
                    let id = text("tool_use_id");
                    self.steps.retain(|(step, _)| *step != id);
                }
                _ => {}
            }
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

    /// `out`, which `translate` made of `v`, with what the main conversation's `thinking` blocks
    /// turned out to be put in before what follows them. A model that sends updates has its blocks
    /// held until then: a summary comes whole, a moment before the call or text after it.
    fn read_updates(&mut self, v: &Value, out: &mut Vec<AgentEvent>) {
        if !v["parent_tool_use_id"].is_null() {
            return;
        }
        let model = |m: &Value| m["model"].as_str().unwrap_or_default().to_string();
        let mut said = vec![];
        match v["type"].as_str() {
            Some("stream_event") => {
                let e = &v["event"];
                match (
                    e["type"].as_str(),
                    e["content_block"]["type"].as_str(),
                    e["delta"]["type"].as_str(),
                ) {
                    (Some("message_start"), ..) => {
                        said.push(self.updates.message(&model(&e["message"])))
                    }
                    (Some("content_block_start"), Some("tool_use"), _) => {
                        said.push(self.updates.call())
                    }
                    (Some("content_block_start"), Some("text"), _) => {
                        said.push(self.updates.text())
                    }
                    // Still a sign that it thinks.
                    (Some("content_block_delta"), _, Some("thinking_delta"))
                        if self.updates.on() =>
                    {
                        *out = vec![AgentEvent::ReasoningDelta(String::new())];
                    }
                    (Some("message_stop"), ..) => said.push(self.updates.end()),
                    _ => {}
                }
            }
            Some("assistant") => {
                for b in v["message"]["content"].as_array().into_iter().flatten() {
                    said.push(match b["type"].as_str() {
                        Some("thinking") => {
                            (self.updates).thinking(b["thinking"].as_str().unwrap_or_default())
                        }
                        Some("tool_use") => self.updates.call(),
                        Some("text") => self.updates.text(),
                        _ => None,
                    });
                }
            }
            Some("result") => said.push(self.updates.end()),
            _ => {}
        }
        let said = said.into_iter().flatten().map(|s| match s {
            Meant::Update(text) => AgentEvent::TextDone(text),
            Meant::Thought(text) => AgentEvent::ReasoningDelta(format!("{text}\n\n")),
        });
        out.splice(0..0, said);
    }

    /// What the turn has used so far, when `v` adds to it: the main thread's requests as their
    /// messages end, sub-agents' as they come (their streams don't).
    fn spent_so_far(&mut self, v: &Value) -> Option<AgentEvent> {
        let tokens = |u: &Value| {
            let n = |k: &str| TokenUsage::count(&u[k]).unwrap_or(0);
            TokenUsage {
                input: n("input_tokens"),
                output: n("output_tokens"),
                cache_read: n("cache_read_input_tokens"),
                cache_write: n("cache_creation_input_tokens"),
            }
        };
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let (id, model, used) = match v["type"].as_str()? {
            "result" => {
                self.spending.clear();
                self.streaming = None;
                return None;
            }
            "stream_event" => {
                let e = &v["event"];
                match e["type"].as_str()? {
                    "message_start" => {
                        let m = &e["message"];
                        self.streaming =
                            Some((text(&m["id"]), text(&m["model"]), tokens(&m["usage"])));
                        return None;
                    }
                    "message_delta" => {
                        let (id, model, mut used) = self.streaming.clone()?;
                        used.output =
                            TokenUsage::count(&e["usage"]["output_tokens"]).unwrap_or(used.output);
                        (id, model, used)
                    }
                    _ => return None,
                }
            }
            "assistant" if !v["parent_tool_use_id"].is_null() => {
                let m = &v["message"];
                (text(&m["id"]), text(&m["model"]), tokens(&m["usage"]))
            }
            _ => return None,
        };
        let cost =
            trek_core::pricing::request(&model, &trek_core::AgentId::ClaudeCode, &used, 0, false);
        self.spending
            .insert(id, cost.map_or((0., used.total()), |c| (c.usd, 0)));
        Some(AgentEvent::Spending {
            usd: self.spending.values().map(|(usd, _)| usd).sum(),
            unpriced: self.spending.values().map(|(_, n)| n).sum(),
        })
    }

    /// Events for one line of the CLI's output: `translate`'s, less a `TurnComplete` that
    /// messages sent since still belong to.
    fn step(
        &mut self,
        v: &Value,
        pending: &mut HashMap<String, Value>,
        streamed_text: &mut bool,
    ) -> Vec<AgentEvent> {
        let spent = match self.tells_spending {
            true => self.spent_so_far(v),
            false => None,
        };
        let mut out = self.events(v, pending, streamed_text);
        out.extend(self.list_calls.read(v).into_iter().map(AgentEvent::Steps));
        out.extend(spent);
        out
    }

    fn events(
        &mut self,
        v: &Value,
        pending: &mut HashMap<String, Value>,
        streamed_text: &mut bool,
    ) -> Vec<AgentEvent> {
        if v["type"] == "user" && v["isReplay"] == true {
            let sent = (self.unread.iter())
                .position(|m| v["uuid"] == m.uuid.as_str())
                .or_else(|| {
                    let text = Self::echo_text(v);
                    (self.unread.iter()).position(|m| !self.by_uuid && m.text.trim() == text.trim())
                });
            return sent.and_then(|i| self.took_in(i)).into_iter().collect();
        }
        if v["type"] == "command_lifecycle" {
            self.by_uuid = true;
            let sent = (self.unread.iter())
                .position(|m| v["state"] == "started" && v["command_uuid"] == m.uuid.as_str());
            return sent.and_then(|i| self.took_in(i)).into_iter().collect();
        }
        self.track_steps(v);
        let begins = v["type"] == "system" && v["subtype"] == "init";
        let mut met = vec![];
        if begins {
            // The next turn has begun, whoever began it.
            self.in_turn = true;
            // Claude calls a message `started` before the turn it begins. One it hasn't was sent as
            // Claude began this one by itself: it's read in here, or runs next. So is one that
            // waited in a turn that failed, though that has been said of it.
            if self.by_uuid {
                (self.unread.iter_mut()).for_each(|m| (m.mid_turn, m.told) = (true, false));
                met = self.tell();
            }
            self.waiting = None;
            self.sends_now = (v["capabilities"].as_array().into_iter().flatten())
                .any(|c| c == "interrupt_send_now_v1");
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
                    info["resetsAt"].as_i64().map(trek_core::types::ms_of_secs),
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
        self.read_updates(v, &mut out);
        // At work on what began the turn: that doesn't go again.
        if out.iter().any(AgentEvent::at_work) {
            self.taken.retain(|t| t.waited || t.failed);
        }
        if begins {
            out.push(AgentEvent::TurnBegan);
            out.extend(met);
        }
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
        // The step stopped for the user's message. Claude answers it as it does one the user
        // refused, then corrects itself at length; the thread says what happened in Trek's words.
        if self.read_now {
            for ev in out.iter_mut() {
                if let AgentEvent::ToolFinished {
                    ok: false, output, ..
                } = ev
                    && output.trim_start().starts_with(STOPPED_BY_CLAUDE)
                {
                    *output = crate::STOPPED_TO_READ.into();
                }
            }
        }
        if v["type"] == "result" {
            self.steps.clear();
            self.moving.clear();
            // Stopped for a message the user wanted read now: the message runs next.
            let for_message = std::mem::take(&mut self.read_now)
                && result_error(v) == "Interrupted"
                && self.waits().is_some();
            // A turn that failed at a limit without saying so in a message of its own.
            if v["is_error"] == true
                && !std::mem::take(&mut self.limited)
                && result_error(v) != "Interrupted"
            {
                let text = result_error(v);
                let limit = match self.rejected.clone() {
                    Some((resets_at, scope)) => Some(crate::Limit {
                        message: text.to_string(),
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
            // An older Claude Code never says it's on a command: that a turn ended well has to do.
            while let Some(i) = (self.unread.iter())
                .position(|m| m.command && !self.by_uuid && v["is_error"] != true)
            {
                self.took_in(i);
            }
            // A stopped or failed turn ends here whatever was sent: Claude may drop what it hadn't
            // read yet, and a turn that waited on it would never end.
            let failed = v["is_error"] == true && !for_message;
            if failed && result_error(v) != "Interrupted" {
                // Claude still has what waits behind a turn that failed by itself (the network,
                // the server), and goes on to it at once. That's told as it comes, so that Trek
                // doesn't send it a second time.
                self.waiting = None;
                self.taken.iter_mut().for_each(|t| t.failed = true);
            } else if failed || self.waits().is_none() {
                self.unread.clear();
                self.waiting = None;
                // Answered, or stopped: nothing of it goes again.
                let kept = self.kept(tokio::time::Instant::now() + KEPT_AFTER);
                self.taken.clear();
                out.splice(0..0, kept);
            } else {
                self.resend = for_message && !self.sends_now;
                let wait = if self.resend { KEPT_WAIT } else { STEER_WAIT };
                self.waiting = Some(tokio::time::Instant::now() + wait);
                out.retain(|e| !matches!(e, AgentEvent::TurnComplete { .. }));
            }
            // Held back: the turn goes on.
            self.in_turn = self.waiting.is_some();
        }
        out
    }

    /// What a `result` says its turn used, per model (sub-agents and Claude Code's own helper
    /// calls may run on another one), and what that cost by Claude Code's own pricing
    /// (`costUSD`, which knows its cache tiers and fast mode). Without `modelUsage`, the turn's
    /// `usage` (its main model), priced here.
    fn usage(&mut self, v: &Value) -> Vec<AgentEvent> {
        let u = &v["usage"];
        let n = |k: &str| TokenUsage::count(&u[k]).unwrap_or(0);
        let own = TokenUsage {
            input: n("input_tokens"),
            output: n("output_tokens"),
            cache_read: n("cache_read_input_tokens"),
            cache_write: n("cache_creation_input_tokens"),
        };
        // Claude Code writes the prompt cache for an hour on subscriptions; `cache_creation` says.
        let own_1h =
            TokenUsage::count(&u["cache_creation"]["ephemeral_1h_input_tokens"]).unwrap_or(0);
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
                let n = |k: &str| TokenUsage::count(&u[k]).unwrap_or(0);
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

    /// Those of the process that goes on with `config`'s session in this one's place.
    fn after_restart(self, config: &SessionConfig) -> Turns {
        Turns {
            tells_spending: self.tells_spending,
            resumed: config.resume.is_some(),
            resumed_from: config.resume.clone(),
            ledger: self.ledger,
            ..Default::default()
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
            .filter(|m| m.waits())
            .map(|m| format!("“{}”", clip(&m.text, 120)))
            .collect();
        tracing::warn!(
            "claude: {} message(s) sent mid-turn were never taken in",
            missed.len()
        );
        self.unread.clear();
        self.in_turn = false;
        Some(vec![
            AgentEvent::Notice(said!(
                "notice-claude-not-taken",
                messages = missed.join(", ")
            )),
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
        .ok_or_else(|| anyhow::anyhow!(crate::not_installed("Claude Code", "claude-code")))?;
    let (mut config, mut recap) = check_resume_point(config).await;
    if recap.is_some() {
        let _ = events
            .send(AgentEvent::Notice(said!("notice-claude-not-cut-back")))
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
    let reads = Reads::of(&config);
    // Nobody is waited for here: a session with something to ask about starts without it, and the
    // user's yes starts it again with it (`Workspace::answer_setup`).
    let mut project = Project::now(&config.cwd).await;
    if config.ignore_project_config {
        project.leave_out();
        project.unanswered = false;
    }
    // What the user has heard is kept out. (A thread that has been told isn't told again: Trek
    // knows, `Workspace`.)
    let mut told: Option<ProjectParts> = None;
    if project.unanswered {
        let _ = events.send(AgentEvent::Notice(project.off_notice())).await;
        told = Some(project.parts);
    }
    let mut cli = Cli::spawn(&bin, &config, mcp_file.as_ref(), &project)?;
    // It was started again because the config changed as it started.
    let mut again_at_start = false;
    let mut ctl = Control { next_id: 0 };
    let mut init_id = cli.initialize(&mut ctl).await?;
    // Outstanding `get_context_usage` requests; their responses become `Context` events.
    let mut context_requests: HashSet<String> = HashSet::new();
    // The model call last asked about mid-turn: its thinking, text and tool calls come as
    // separate `assistant` lines sharing its message id.
    let mut context_call: Option<String> = None;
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
    let mut turns = Turns {
        tells_spending: config.bot.as_ref().is_some_and(crate::BotSession::is_bot),
        resumed: config.resume.is_some(),
        resumed_from: config.resume.clone(),
        ledger: Some(UsageLedger::dir()),
        ..Default::default()
    };
    // The session's own id, once it has said it.
    let mut session: Option<String> = None;
    // Resumed partway: once the session has said which it is, that message is its latest point.
    let mut resumed_at = config.resume_at.clone();
    // The session has started (`system init`); until then, the messages sent so far, to send
    // again if the session to resume is gone and a new one starts instead.
    let mut started = false;
    let mut unstarted: Vec<(String, Vec<PathBuf>)> = Vec::new();
    // The recap that goes with the first of them.
    let mut given_recap = recap.clone();

    loop {
        tokio::select! {
            cmd = commands.recv() => {
                let Ok(cmd) = cmd else { break };
                match cmd {
                    Command::Prompt { text, images } => {
                        streamed_text = false;
                        // What the project's config runs was said yes to as it was then, and a
                        // script it names can change without a word from Claude Code: looked at
                        // again before each turn. (A turn that runs keeps the session it's in.)
                        // One without the config is looked at too: for rules that hold Claude back.
                        if !config.ignore_project_config && !turns.in_turn {
                            let before = std::mem::replace(&mut project, Project::now(&config.cwd).await);
                            // What it has running in the background would end with it: the user's
                            // yes waits for that, a change without one doesn't.
                            let busy = !turns.background.live.is_empty();
                            if busy && project.only_adds_to(&before) {
                                project = before;
                            } else if !project.starts_as(&before) {
                                tracing::info!("claude: the project's config changed; going on with {:?}", project.parts);
                                if started {
                                    config.resume = session.clone().or(config.resume.take());
                                    config.resume_at = None;
                                    config.fork = false;
                                    resumed_at = None;
                                }
                                // As the session has been set since.
                                config.hand_holding = hand_holding;
                                config.plan = planning;
                                config.effort = effort;
                                (cli, init_id) = cli.again(&bin, &config, mcp_file.as_ref(), &project, &mut ctl).await?;
                                context_requests.clear();
                                output_requests.clear();
                                stop_requests.clear();
                                // (A sub-agent's: nobody is left to hear the answer.)
                                for (request_id, _) in pending.drain() {
                                    let _ = events.send(AgentEvent::PermissionResolved { request_id }).await;
                                }
                                context_call = None;
                                started = false;
                                if busy {
                                    let _ = events.send(AgentEvent::BackgroundGone).await;
                                }
                                turns = turns.after_restart(&config);
                                if !matches!(project.parts, ProjectParts::Loaded)
                                    && project.parts != before.parts
                                    && told.replace(project.parts) != Some(project.parts)
                                {
                                    let _ = events.send(AgentEvent::Notice(project.changed_notice())).await;
                                }
                            }
                        }
                        if !started {
                            unstarted.push((text.clone(), images.clone()));
                        }
                        let with_recap = recap.take().map(|r| crate::recap_prompt(&r, &text));
                        let (mut msg, skipped) =
                            user_message(with_recap.as_ref().unwrap_or(&text), &images);
                        for e in skipped {
                            let _ = events.send(AgentEvent::Notice(e)).await;
                        }
                        msg["uuid"] = json!(turns.prompt(&text));
                        turns.wrote(&msg);
                        // Before it's written, so that Trek keeps it from then on.
                        for ev in turns.tell() {
                            let _ = events.send(ev).await;
                        }
                        write_line(&mut cli.stdin, &msg).await?;
                    }
                    Command::Interrupt => {
                        turns.read_now = false;
                        write_line(&mut cli.stdin, &ctl.request("interrupt", json!({}))).await?;
                        // Between a held result and the turn for what was sent after it, there may
                        // be nothing for Claude to stop: the turn ends here.
                        if turns.waiting.take().is_some() {
                            turns.unread.clear();
                            turns.taken.clear();
                            turns.in_turn = false;
                            if events.send(AgentEvent::TurnComplete { error: Some(interrupted()) }).await.is_err() {
                                return Ok(());
                            }
                        }
                    }
                    Command::Warm | Command::Transcript(_) => {}
                    Command::MakeWay => {
                        for msg in turns.make_way(&mut ctl, &pending) {
                            write_line(&mut cli.stdin, &msg).await?;
                        }
                    }
                    Command::ReadNow => {
                        if let Some(msg) = turns.read_now(&mut ctl) {
                            write_line(&mut cli.stdin, &msg).await?;
                        }
                    }
                    Command::SetHandHolding(h) => {
                        hand_holding = h;
                        if !planning {
                            write_line(&mut cli.stdin, &ctl.request("set_permission_mode", json!({ "mode": h.claude_mode() }))).await?
                        }
                    }
                    Command::SetModel { model, .. } => {
                        write_line(&mut cli.stdin, &ctl.request("set_model", json!({ "model": model }))).await?;
                        config.model = Some(model);
                    }
                    Command::SetModes { plan, fast: f, effort: e } => {
                        for msg in modes_requests(&mut ctl, (planning, fast, effort), (plan, f.is_some(), e), hand_holding.claude_mode()) {
                            write_line(&mut cli.stdin, &msg).await?;
                        }
                        (planning, fast, effort) = (plan, f.is_some(), e);
                        config.fast = f;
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
                    Command::MessageTask { .. } | Command::WakeBackground(_) | Command::Replying => {}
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
                let again = turns.again();
                for msg in &again {
                    write_line(&mut cli.stdin, msg).await?;
                }
                if again.is_empty() && let Some(out) = turns.give_up() {
                    for ev in out {
                        if events.send(ev).await.is_err() {
                            return Ok(());
                        }
                    }
                }
            }
            _ = tokio::time::sleep_until(turns.kept_at().unwrap_or_else(tokio::time::Instant::now)), if turns.kept_at().is_some() => {
                let now = tokio::time::Instant::now();
                if let Some(due) = turns.kept_at() && !turns.held_up(due, now) {
                    // Any question would do: this one changes nothing.
                    let c = ctl.request("mcp_status", json!({}));
                    turns.asked = Some((c["request_id"].as_str().unwrap_or_default().to_string(), now));
                    // (Claude gone, the end of its output says so.)
                    let _ = write_line(&mut cli.stdin, &c).await;
                }
            }
            line = cli.stdout.next_line() => {
                let Some(line) = line? else {
                    if turns.in_turn {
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
                    if project.loaded() {
                        project = Project::now(&config.cwd).await;
                    }
                    (cli, init_id) = cli.again(&bin, &config, mcp_file.as_ref(), &project, &mut ctl).await?;
                    context_requests.clear();
                    recap = config.recap.take();
                    given_recap = recap.clone();
                    let notice = match recap {
                        Some(_) => AgentEvent::Notice(said!("notice-lost-session-recap", agent = "Claude Code")),
                        None => crate::lost_session("Claude Code"),
                    };
                    let _ = events.send(notice).await;
                    turns = Turns::default();
                    for (text, images) in &unstarted {
                        let with_recap = recap.take().map(|r| crate::recap_prompt(&r, text));
                        let mut msg = user_message(with_recap.as_ref().unwrap_or(text), images).0;
                        msg["uuid"] = json!(turns.prompt(text));
                        write_line(&mut cli.stdin, &msg).await?;
                    }
                    // Trek has been told which of them wait.
                    turns.tell();
                    continue;
                }
                if let Some(mode) = permission_mode(&v) {
                    planning = mode == "plan";
                }
                if v["type"] == "control_response" {
                    let r = &v["response"];
                    turns.nothing_waited(r);
                    let id = r["request_id"].as_str().unwrap_or_default();
                    if id == init_id {
                        // Claude Code has read its config by now: had it changed since Trek looked,
                        // it goes no further with it. (Changed twice, it goes on without.)
                        let mut same = true;
                        if project.loaded() {
                            let before = std::mem::replace(&mut project, Project::now(&config.cwd).await);
                            same = project.starts_as(&before);
                            if !same && again_at_start {
                                project.leave_out();
                            }
                        }
                        again_at_start = !same;
                        if !same {
                            tracing::warn!("claude: the project's config changed as the session started");
                            // As the session has been set since.
                            config.hand_holding = hand_holding;
                            config.plan = planning;
                            config.effort = effort;
                            (cli, init_id) = cli.again(&bin, &config, mcp_file.as_ref(), &project, &mut ctl).await?;
                            context_requests.clear();
                            pending.clear();
                            if project.parts != ProjectParts::Loaded
                                && told.replace(project.parts) != Some(project.parts)
                            {
                                let _ = events.send(AgentEvent::Notice(project.changed_notice())).await;
                            }
                            // As it was at the start, with what was sent so far.
                            turns = turns.after_restart(&config);
                            let mut first_recap = given_recap.clone();
                            recap = match unstarted.is_empty() {
                                true => first_recap.take(),
                                false => None,
                            };
                            for (text, images) in &unstarted {
                                let with_recap = first_recap.take().map(|r| crate::recap_prompt(&r, text));
                                let mut msg = user_message(with_recap.as_ref().unwrap_or(text), images).0;
                                msg["uuid"] = json!(turns.prompt(text));
                                write_line(&mut cli.stdin, &msg).await?;
                            }
                            // Trek has been told which of them wait.
                            turns.tell();
                            continue;
                        }
                        if let Some(b) = account_billing(&r["response"]["account"]) {
                            if events.send(AgentEvent::Billing(b)).await.is_err() {
                                return Ok(());
                            }
                        }
                        // Ask for context usage up front so the UI has data before the first prompt.
                        let c = ctl.request("get_context_usage", json!({}));
                        context_requests.insert(c["request_id"].as_str().unwrap_or_default().to_string());
                        write_line(&mut cli.stdin, &c).await?;
                    } else if let Some(kept) = turns.answered(id, tokio::time::Instant::now()) {
                        for ev in kept {
                            if events.send(ev).await.is_err() {
                                return Ok(());
                            }
                        }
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
                    } else if turns.made_way(id, r) {
                        // Its tool result and `background_tasks_changed` say the rest.
                    } else if stop_requests.remove(id) {
                        if r["subtype"] == "error" {
                            let why = r["error"].as_str().map_or_else(|| said!("error-claude-no-reason"), Said::from);
                            if events.send(AgentEvent::Notice(said!("notice-claude-task-not-stopped", why = why))).await.is_err() {
                                return Ok(());
                            }
                        }
                    } else if r["subtype"] == "error" {
                        // A setting Claude wouldn't change: the turn (if any) goes on.
                        let why = r["error"].as_str().map_or_else(|| said!("error-claude-rejected"), Said::from);
                        tracing::warn!("claude control request {id} failed: {why}");
                        if events.send(AgentEvent::Notice(said!("notice-claude-change-refused", why = why))).await.is_err() {
                            return Ok(());
                        }
                    }
                    continue;
                }
                // Every tool call, at every level: the user's rules go first.
                if v["type"] == "control_request" && v["request"]["subtype"] == "hook_callback" {
                    if v["request"]["input"]["hook_event_name"] == "ConfigChange" {
                        // Claude Code reads all of its config again for a change to any of it,
                        // the user's own too: a session with the project's takes one only while
                        // all it loads of that is as it was said yes to.
                        let changed = match project.loaded() {
                            true => Some(Project::now(&config.cwd).await),
                            false => None,
                        };
                        let now = changed.as_ref().map_or(ProjectParts::LeftOut, |p| p.parts);
                        let may_load = match project.parts {
                            ProjectParts::Loaded => now == ProjectParts::Loaded,
                            ProjectParts::WithoutLocal => now != ProjectParts::LeftOut,
                            ProjectParts::LeftOut => !project_changed(&v, &config_dir()),
                        };
                        write_line(&mut cli.stdin, &config_change_answer(&v, may_load)).await?;
                        // (Without the project's config the change is nothing to this session.)
                        if !may_load
                            && let Some(changed) = changed
                            && told.replace(now) != Some(now)
                            && events.send(AgentEvent::Notice(changed.changed_notice())).await.is_err()
                        {
                            return Ok(());
                        }
                        continue;
                    }
                    let may_allow = !config.read_only && !planning;
                    let (mut answer, note) = rules_hook_answer(&v, &config.rules(), reads.as_ref(), &config.cwd, may_allow, config.bot.as_ref().is_some_and(|b| b.asks_all));
                    if project.loaded()
                        && matches!(hand_holding, trek_core::HandHolding::AutoAcceptEdits | trek_core::HandHolding::Auto)
                        && let Some(ask) = script_edit_answer(&v, &answer, &config.cwd, &project.scripts)
                    {
                        answer = ask;
                    }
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
                    if let AgentEvent::Started { native_id, .. } = &ev {
                        session = Some(native_id.clone());
                    }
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
                // The context after each of the session's own model calls (Claude Code answers
                // mid-turn, at once), and after the turn.
                let call = model_call(&v);
                let ask = match call {
                    Some(call) => context_call.as_deref() != Some(call),
                    None => v["type"] == "result",
                };
                if ask {
                    context_call = call.map(str::to_string);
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
fn user_message(text: &str, images: &[PathBuf]) -> (Value, Vec<Said>) {
    let mut content = Vec::new();
    let mut skipped = Vec::new();
    for path in images {
        match load_image(path) {
            Ok((media_type, data)) => content.push(json!({
                "type": "image",
                "source": { "type": "base64", "media_type": media_type, "data": data }
            })),
            Err(e) => skipped.push(said!("notice-image-left-out", why = crate::error_said(&e))),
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
fn result_error(v: &Value) -> Said {
    // A stopped turn (Trek's interrupt) ends with an internal diagnostic as its only "error".
    if matches!(
        v["terminal_reason"].as_str(),
        Some("aborted_streaming" | "aborted_tools")
    ) {
        return interrupted();
    }
    let errors: Vec<&str> = v["errors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e.as_str())
        .filter(|e| !e.starts_with("[ede_diagnostic]"))
        .collect();
    let result = v["result"].as_str().filter(|r| !r.trim().is_empty());
    if let Some(model) = result.and_then(refused_model) {
        let name = trek_core::catalog::claude_model_name(model);
        return said!(
            "error-claude-model",
            model = name.unwrap_or_else(|| model.to_string())
        );
    }
    result
        .map(Said::from)
        .or_else(|| (!errors.is_empty()).then(|| errors.join("\n").into()))
        .unwrap_or_else(|| said!("error-turn-failed"))
}

/// The model Claude Code says it can't run for this account: one that's retired, or that the user's
/// plan doesn't include. Its own words end in advice for its terminal.
fn refused_model(text: &str) -> Option<&str> {
    let (model, rest) = text
        .trim_start()
        .strip_prefix("There's an issue with the selected model (")?
        .split_once(')')?;
    rest.contains("may not exist").then_some(model)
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

/// The model call an `assistant` line of the session's own comes from, by its message id: a
/// sub-agent's (`parent_tool_use_id`) fills its own context, not the session's.
fn model_call(v: &Value) -> Option<&str> {
    if v["type"] != "assistant" || !v["parent_tool_use_id"].is_null() {
        return None;
    }
    v["message"]["id"].as_str()
}

/// `Context` from a `get_context_usage` control response (`{subtype, request_id, response}`),
/// then where Claude Code says it compacts by itself (`CompactsAt`; none with auto-compact off).
/// `maxTokens` is the window it works in: its auto-compact window where that's the smaller.
fn context_events(r: &Value) -> Vec<AgentEvent> {
    let body = &r["response"];
    let (Some(used), Some(window)) = (
        TokenUsage::count(&body["totalTokens"]),
        TokenUsage::count(&body["maxTokens"]),
    ) else {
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
pub(crate) struct TempFile(PathBuf);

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

/// An `assistant` message that only reports a network failure: flagged with an error, by no
/// model, saying so.
fn network_failure(v: &Value) -> bool {
    use trek_core::recover::{Failure, classify};
    v["error"].is_string()
        && v["message"]["model"] == "<synthetic>"
        && (v["message"]["content"].as_array().into_iter().flatten())
            .filter_map(|b| b["text"].as_str())
            .any(|t| matches!(classify(t), Failure::Network | Failure::Server))
}

/// An `assistant` message that only says the chosen model can't be run.
fn no_such_model(v: &Value) -> bool {
    v["error"] == "model_not_found" && v["message"]["model"] == "<synthetic>"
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
        // Claude Code's own words for a network failure or a model it can't run (no model behind
        // them), sent as if the model said them: not an answer. The turn's error says it.
        Some("assistant")
            if v["parent_tool_use_id"].is_null() && (network_failure(v) || no_such_model(v)) =>
        {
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
            let call = prompt
                .is_none()
                .then(|| crate::rules::claude_call(tool, &r["input"]));
            let command = (call.as_ref())
                .filter(|c| c.kind == RuleKind::Command && !c.target.trim().is_empty())
                .map(|c| c.target.clone());
            // For a search, what for and where, whole: its description leaves out the folder and
            // cuts a long pattern.
            let search = matches!(tool, "Grep" | "Glob").then(|| {
                match r["input"]["path"].as_str().filter(|p| !p.trim().is_empty()) {
                    Some(place) => format!("{detail}\nin {place}"),
                    None => detail.clone(),
                }
            });
            out.push(AgentEvent::PermissionRequest {
                request_id,
                title: r["title"].as_str().map(String::from).unwrap_or(title),
                detail: command.or(search).unwrap_or_else(|| {
                    r["description"]
                        .as_str()
                        .map(String::from)
                        .unwrap_or(detail)
                }),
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

    #[test]
    fn a_held_bots_tools_of_trek_without_a_card_ask() {
        let on = |tool: &str| asked_about(tool, &json!({}), Path::new("/tmp"));
        assert!(on("mcp__trek-video__watch_video") && on("mcp__trek-simulator__sim_open_url"));
        for asks_itself in [
            "mcp__trek-browser__browser_open",
            "mcp__trek-cv__read_cv",
            "mcp__gmail__get_thread",
            "Read",
        ] {
            assert!(!on(asks_itself), "{asks_itself}");
        }
    }

    /// A shell call's row is its command, which Trek's cards read (`pr_card::call`), not its
    /// description (this one, from a real thread, made no card for other reasons).
    #[test]
    fn a_shell_call_is_its_command() {
        for shell in ["Bash", "PowerShell"] {
            assert_eq!(
                tool_title(
                    shell,
                    &json!({"command":"gh pr checks 43","description":"Show pull request 43's checks"})
                ),
                ("Run command".to_string(), "gh pr checks 43".to_string()),
                "{shell}"
            );
        }
    }

    #[test]
    fn a_stop_is_the_turns_alone() {
        assert_eq!(session_start()["perTaskStopAffordance"], true);
    }

    #[test]
    fn every_session_asks_for_the_rules_hook() {
        let hooks = session_start();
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
            let (reply, note) =
                rules_hook_answer(&hook_call(tool, input), &list, None, cwd, true, false);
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
            None,
            cwd,
            false,
            false,
        );
        assert_eq!(reply["response"]["response"], json!({}));
        let (reply, _) = rules_hook_answer(
            &hook_call("Bash", json!({ "command": "rm x" })),
            &list,
            None,
            cwd,
            false,
            false,
        );
        assert_eq!(
            decision(&reply["response"]["response"]).as_deref(),
            Some("deny")
        );
    }

    /// Through the real CLI in `tests/rules_live.rs`; here, every way a path can be written.
    #[test]
    fn what_outside_text_started_asks_before_it_looks_outside_its_project() {
        use trek_core::permission_rules::{RuleAction::*, RuleKind::*};
        let top = std::env::temp_dir().join(format!("trek-reads-{}", std::process::id()));
        let (project, claude, away) = (top.join("p"), top.join("p/.kept"), top.join("away"));
        for dir in [&project.join("src"), &claude, &away] {
            std::fs::create_dir_all(dir).unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&away, project.join("link")).unwrap();
        let reads = Reads {
            kept: vec![claude.clone()],
        };
        let list = [PermissionRule::new(Tool, "Deny*", Deny)];
        let asked = |reads: Option<&Reads>, tool: &str, input: Value, at: &Path| {
            let mut call = hook_call(tool, input);
            call["request"]["input"]["cwd"] = json!(at);
            let (reply, _) = rules_hook_answer(&call, &list, reads, &project, true, false);
            let said = &reply["response"]["response"]["hookSpecificOutput"]["permissionDecision"];
            said.as_str().map(String::from)
        };
        let home = trek_core::paths::home();
        let (src, up) = (
            project.join("src"),
            format!(" {}/notes.txt", away.display()),
        );
        let beyond = [
            ("Read", json!({ "file_path": away.join("notes.txt") })),
            ("Read", json!({ "file_path": up })),
            ("Read", json!({ "file_path": "../away/notes.txt" })),
            (
                "Read",
                json!({ "file_path": src.join("../../away/notes.txt") }),
            ),
            (
                "Read",
                json!({ "file_path": "~/.claude/projects/x/a.jsonl" }),
            ),
            ("Read", json!({ "file_path": home.join("notes.txt") })),
            #[cfg(unix)]
            ("Read", json!({ "file_path": "link/notes.txt" })),
            ("Grep", json!({ "pattern": "x", "path": "~" })),
            ("Grep", json!({ "pattern": "x", "path": away })),
            ("Glob", json!({ "pattern": away.join("*.txt") })),
            ("Glob", json!({ "pattern": "../away/**" })),
            ("Glob", json!({ "pattern": "~/*" })),
            (
                "LSP",
                json!({ "operation": "hover", "filePath": away.join("a.rs") }),
            ),
            // In the project, but Claude Code's own.
            ("Read", json!({ "file_path": claude.join("a.jsonl") })),
            ("Grep", json!({ "pattern": "x", "path": ".kept" })),
        ];
        for (tool, input) in beyond {
            let at = format!("{tool} {input}");
            assert_eq!(
                asked(Some(&reads), tool, input.clone(), &project).as_deref(),
                Some("ask"),
                "{at}"
            );
            assert_eq!(
                asked(None, tool, input, &project),
                None,
                "{at}: an ordinary thread"
            );
        }
        let its_own = [
            ("Read", json!({ "file_path": "src/a.rs" })),
            ("Read", json!({ "file_path": project.join("a.rs") })),
            ("Read", json!({ "file_path": "src/../a.rs" })),
            ("Grep", json!({ "pattern": "~/x ../y" })),
            ("Glob", json!({ "pattern": "**/*.rs" })),
            (
                "Glob",
                json!({ "pattern": "src/*.{rs,toml}", "path": project }),
            ),
            ("TodoWrite", json!({ "todos": [] })),
        ];
        for (tool, input) in its_own {
            let at = format!("{tool} {input}");
            assert_eq!(asked(Some(&reads), tool, input, &project), None, "{at}");
        }
        // From where a command left it.
        let grep = json!({ "pattern": "x" });
        assert_eq!(asked(Some(&reads), "Grep", grep.clone(), &src), None);
        assert_eq!(
            asked(Some(&reads), "Grep", grep, &away).as_deref(),
            Some("ask")
        );
        let up = json!({ "file_path": "../a.rs" });
        assert_eq!(asked(Some(&reads), "Read", up, &src), None);
        // A rule that refuses still does.
        let no = json!({ "file_path": away });
        assert_eq!(
            asked(Some(&reads), "DenyMe", no, &project).as_deref(),
            Some("deny")
        );

        // Only a thread outside text started, and never kept from a project in those folders.
        let mut c = config();
        c.cwd = project.clone();
        c.bot = Some(crate::BotSession::default());
        assert!(Reads::of(&c).is_none());
        c.bot.as_mut().unwrap().outside = true;
        assert_eq!(Reads::of(&c).unwrap().kept.len(), 2);
        c.cwd = trek_core::paths::data_dir().join("worktrees/p");
        assert_eq!(Reads::of(&c).unwrap().kept, [config_dir()]);
        let _ = std::fs::remove_dir_all(&top);
    }

    #[test]
    fn a_search_outside_says_where_it_looks() {
        let detail = |tool: &str, input: Value| {
            let v = json!({ "type": "control_request", "request_id": "r1", "request": {
                "subtype": "can_use_tool", "tool_name": tool, "input": input, "description": "cut…",
            }});
            let (mut pending, mut streamed) = (HashMap::new(), false);
            let events = Turns::default().step(&v, &mut pending, &mut streamed);
            match &events[0] {
                AgentEvent::PermissionRequest { detail, .. } => detail.clone(),
                _ => panic!("{events:?}"),
            }
        };
        assert_eq!(
            detail("Grep", json!({ "pattern": "said", "path": "/x" })),
            "said\nin /x"
        );
        assert_eq!(detail("Grep", json!({ "pattern": "said" })), "said");
        assert_eq!(detail("Read", json!({ "file_path": "/x" })), "cut…");
    }

    #[test]
    fn a_bot_that_asks_about_everything_is_waved_through_nothing() {
        use trek_core::permission_rules::{RuleAction::*, RuleKind::*};
        let mut c = config();
        c.bot = Some(crate::BotSession {
            rules: vec![PermissionRule::new(Command, "npm", Allow)],
            asks_all: true,
            ..Default::default()
        });
        let rules = c.rules();
        assert!(rules.iter().all(|r| r.action != Allow), "{rules:?}");
        let said = |tool: &str, input: Value| {
            let (v, _) = rules_hook_answer(
                &hook_call(tool, input),
                &rules,
                None,
                Path::new("/p"),
                true,
                true,
            );
            v["response"]["response"]["hookSpecificOutput"]["permissionDecision"]
                .as_str()
                .map(String::from)
        };
        // Claude's own settings may allow these without a word to Trek.
        for (tool, input) in [
            ("Bash", json!({ "command": "npm run build" })),
            ("Edit", json!({ "file_path": "/p/a" })),
            ("WebFetch", json!({ "url": "https://example.com" })),
            ("WebSearch", json!({ "query": "x" })),
        ] {
            assert_eq!(said(tool, input).as_deref(), Some("ask"), "{tool}");
        }
        assert_eq!(said("Read", json!({ "file_path": "/p/a" })), None);
    }

    #[test]
    fn an_offline_bot_has_no_web_and_no_shell() {
        let mut c = config();
        c.read_only = true;
        c.bot = Some(crate::BotSession {
            offline: true,
            asks_all: true,
            ..Default::default()
        });
        let args = cli_args(&c);
        let at = args.iter().position(|a| a == "--disallowedTools").unwrap();
        for tool in ["WebFetch", "WebSearch", "Bash", "Monitor", "Edit"] {
            assert!(args[at + 1].split(',').any(|t| t == tool), "{args:?}");
        }
        // And by rule, for an agent that asks Trek.
        let calls = [
            crate::rules::claude_call("WebFetch", &json!({ "url": "https://example.com/a" })),
            crate::rules::claude_call("WebSearch", &json!({ "query": "x" })),
        ];
        for call in calls {
            assert!(matches!(
                crate::rules::ruling(&c.rules(), &[call], Path::new("/p"), false),
                crate::rules::Ruling::Refuse { .. }
            ));
        }
    }

    #[test]
    fn a_bots_turn_says_what_it_used_as_it_goes() {
        let mut turns = Turns {
            tells_spending: true,
            ..Default::default()
        };
        let (mut pending, mut streamed) = (HashMap::new(), false);
        let mut step = |v: Value| -> Vec<(f64, u64)> {
            turns
                .step(&v, &mut pending, &mut streamed)
                .into_iter()
                .filter_map(|e| match e {
                    AgentEvent::Spending { usd, unpriced } => Some((usd, unpriced)),
                    _ => None,
                })
                .collect()
        };
        let start = |id: &str, model: &str| {
            json!({ "type": "stream_event", "parent_tool_use_id": null, "event": { "type": "message_start",
                "message": { "id": id, "model": model, "usage": { "input_tokens": 1_000_000, "output_tokens": 1 } } } })
        };
        let end = json!({ "type": "stream_event", "parent_tool_use_id": null, "event": { "type": "message_delta",
            "usage": { "output_tokens": 1000 } } });
        assert!(step(start("m1", "claude-haiku-4-5")).is_empty());
        let one = step(end.clone())[0];
        assert!(one.0 > 0. && one.1 == 0, "{one:?}");
        // Said twice it counts once; the next request adds to it, a sub-agent's too.
        assert_eq!(step(end.clone()), [one]);
        step(start("m2", "claude-haiku-4-5"));
        let two = step(end.clone())[0];
        assert!((two.0 - 2. * one.0).abs() < 1e-9, "{two:?}");
        let sub = step(
            json!({ "type": "assistant", "parent_tool_use_id": "t1", "message": {
            "id": "m3", "model": "unheard-of", "usage": { "input_tokens": 70, "output_tokens": 7 }, "content": [] } }),
        );
        assert_eq!(sub, [(two.0, 77)]);
        // The next turn starts from nothing.
        step(json!({ "type": "result", "is_error": false, "usage": {} }));
        step(start("m4", "claude-haiku-4-5"));
        assert_eq!(step(end), [one]);
        // Anyone else's session says nothing of the kind.
        let mut other = Turns::default();
        assert!(
            other
                .step(
                    &start("m1", "claude-haiku-4-5"),
                    &mut HashMap::new(),
                    &mut false
                )
                .is_empty()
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
    fn every_tool_that_runs_a_command_shows_it_whole() {
        let command = "tail -f log";
        for tool in ["Bash", "PowerShell", "Monitor"] {
            let v = json!({ "type": "control_request", "request_id": "r1", "request": {
                "subtype": "can_use_tool", "tool_name": tool,
                "input": { "command": command, "description": "Watch the log" },
                "description": "Watch the log",
            }});
            let events = Turns::default().step(&v, &mut HashMap::new(), &mut false);
            let AgentEvent::PermissionRequest { detail, .. } = &events[0] else {
                panic!("{events:?}");
            };
            assert_eq!(*detail, command, "{tool}");
        }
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
    fn a_session_loads_the_projects_config_only_after_a_yes() {
        let args = |loads| {
            let mut cmd = tokio::process::Command::new("claude");
            ProjectParts::by(loads).apply(&mut cmd, Path::new("/p/notes"));
            let args: Vec<String> = (cmd.as_std().get_args())
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            let env = cmd.as_std().get_envs().count();
            (args, env)
        };
        assert_eq!(args(Loads::All), (vec![], 0));
        let (without, env) = args(Loads::Nothing);
        let expected = ["--setting-sources", "user", "--add-dir", "/p/notes"];
        assert_eq!(without, expected);
        assert_eq!(env, 1, "CLAUDE.md is still read");
        // Only the local settings wait: the rest is read as ever.
        let (rest, env) = args(Loads::WithoutLocal);
        assert_eq!(rest, ["--setting-sources", "user,project"]);
        assert_eq!(env, 0);
    }

    /// A no takes the project's hooks and grants away, not the rules that hold Claude back.
    #[test]
    fn the_projects_deny_and_ask_rules_hold_without_the_rest_of_its_config() {
        let project = |parts| Project {
            parts,
            unanswered: false,
            yes: Yes::TurnsOn,
            scripts: BTreeSet::new(),
            guards: Guards {
                deny: vec!["Read(./secret.txt)".into()],
                ask: vec!["WebFetch".into()],
            },
            given: Value::Null,
            allowed: Allowed::default(),
        };
        let given = |args: &[&str], parts| {
            let mut args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
            assert!(project(parts).add_settings(&mut args).unwrap().is_none());
            args
        };
        let alone = given(&["-p"], ProjectParts::LeftOut);
        assert_eq!(alone[..2], ["-p", "--settings"]);
        let settings: Value = serde_json::from_str(&alone[2]).unwrap();
        assert_eq!(
            settings,
            json!({ "permissions": { "deny": ["Read(./secret.txt)"], "ask": ["WebFetch"] } })
        );
        // Beside what Trek asks of the session itself.
        let own = r#"{"fastMode":true,"permissions":{"ask":["Bash"]}}"#;
        let both = given(&["--settings", own, "--verbose"], ProjectParts::LeftOut);
        assert_eq!(both.len(), 3);
        let settings: Value = serde_json::from_str(&both[1]).unwrap();
        assert_eq!(settings["permissions"]["ask"], json!(["Bash", "WebFetch"]));
        assert_eq!(settings["fastMode"], true);
        // Loaded, the project's settings say them.
        assert_eq!(given(&["-p"], ProjectParts::Loaded), ["-p"]);
        // More of them than a command line may take go in a file.
        let mut many = project(ProjectParts::LeftOut);
        many.guards.deny = (0..500).map(|n| format!("Read(./{n}.txt)")).collect();
        let mut args = vec![];
        let file = many.add_settings(&mut args).unwrap().expect("a file");
        assert_eq!(
            args,
            ["--settings".to_string(), file.0.display().to_string()]
        );
        assert!(
            std::fs::read_to_string(&file.0)
                .unwrap()
                .contains("Read(./499.txt)")
        );
    }

    /// With work in the background a session is started again only to take something away.
    #[test]
    fn a_yes_waits_for_work_in_the_background_and_a_change_does_not() {
        use ProjectParts::{LeftOut, Loaded, WithoutLocal};
        let project = |parts, deny: &[&str]| Project {
            parts,
            unanswered: false,
            yes: Yes::TurnsOn,
            scripts: BTreeSet::new(),
            guards: Guards {
                deny: deny.iter().map(|r| r.to_string()).collect(),
                ask: vec![],
            },
            given: Value::Null,
            allowed: Allowed::default(),
        };
        let waits =
            |before, now, deny: &[&str]| project(now, deny).only_adds_to(&project(before, &[]));
        assert!(waits(LeftOut, Loaded, &[]) && waits(LeftOut, WithoutLocal, &[]));
        assert!(waits(WithoutLocal, Loaded, &[]));
        assert!(!waits(Loaded, LeftOut, &[]) && !waits(Loaded, WithoutLocal, &[]));
        assert!(!waits(WithoutLocal, LeftOut, &[]));
        assert!(waits(WithoutLocal, WithoutLocal, &[]));
        assert!(
            !waits(LeftOut, Loaded, &["Bash(rm:*)"]),
            "a new rule holds at once"
        );
    }

    /// A thread is told to allow only what a yes turns on.
    #[test]
    fn what_a_yes_cant_turn_on_isnt_said_to_wait_for_one() {
        use ProjectParts::{LeftOut, WithoutLocal};
        for (parts, yes, waits) in [
            (LeftOut, Yes::TurnsOn, true),
            (WithoutLocal, Yes::TurnsOn, true),
            (LeftOut, Yes::AllStaysOff, false),
            (WithoutLocal, Yes::RestIsOn, false),
        ] {
            let project = Project {
                parts,
                unanswered: true,
                yes,
                scripts: BTreeSet::new(),
                guards: Guards::default(),
                given: Value::Null,
                allowed: Allowed::default(),
            };
            for notice in [project.off_notice(), project.changed_notice()] {
                let says = notice.shown().into_owned();
                assert_eq!(says.contains("until you allow it"), waits, "{says}");
                assert_eq!(says.contains("can't check all of"), !waits, "{says}");
            }
        }
    }

    /// What the local settings say that had a yes goes in a file of the user's own, not among the
    /// arguments every program can read; Trek's settings and the project's guards hold over it.
    #[test]
    fn a_session_without_the_local_settings_is_handed_what_had_a_yes() {
        let project = Project {
            parts: ProjectParts::WithoutLocal,
            unanswered: true,
            yes: Yes::TurnsOn,
            scripts: BTreeSet::new(),
            guards: Guards {
                deny: vec!["Read(./secret.txt)".into()],
                ask: vec![],
            },
            given: json!({
                "fastMode": false,
                "env": { "SOME_VALUE": "kept-out-of-the-arguments" },
                "permissions": { "allow": ["Bash(ls)"] },
            }),
            allowed: Allowed::default(),
        };
        let mut args: Vec<String> = ["-p", "--settings", r#"{"fastMode":true}"#, "--verbose"]
            .map(String::from)
            .to_vec();
        let file = project.add_settings(&mut args).unwrap().unwrap();
        assert_eq!(args[2], file.0.display().to_string());
        assert!(!args.iter().any(|a| a.contains("kept-out")));
        let written = std::fs::read_to_string(&file.0).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&written).unwrap(),
            json!({
                "fastMode": true,
                "env": { "SOME_VALUE": "kept-out-of-the-arguments" },
                "permissions": { "allow": ["Bash(ls)"], "deny": ["Read(./secret.txt)"] },
            })
        );
    }

    #[test]
    fn local_notes_are_the_projects_own_files() {
        let base = std::env::temp_dir().join(format!("trek-local-notes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let inner = base.join("project/app");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::create_dir_all(base.join("project/.git")).unwrap();
        std::fs::write(base.join("CLAUDE.local.md"), "above the project").unwrap();
        assert_eq!(local_notes(&inner), None);
        std::fs::write(base.join("project/CLAUDE.local.md"), "the whole of it\n").unwrap();
        std::fs::write(inner.join("CLAUDE.local.md"), "just the app").unwrap();
        let notes = local_notes(&inner).unwrap();
        assert!(!notes.contains("above"), "{notes}");
        assert!(notes.find("the whole of it") < notes.find("just the app"));
        #[cfg(unix)]
        {
            std::fs::remove_file(inner.join("CLAUDE.local.md")).unwrap();
            std::os::unix::fs::symlink(base.join("CLAUDE.local.md"), inner.join("CLAUDE.local.md"))
                .unwrap();
            assert!(!local_notes(&inner).unwrap().contains("above"));
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn only_the_users_own_config_changes_without_a_look() {
        let own = Path::new("/home/me/.claude");
        let change = |source: &str, file: &str| {
            json!({ "request_id": "c1", "request": { "input": {
                "hook_event_name": "ConfigChange", "source": source, "file_path": file,
            } } })
        };
        for (source, file, projects) in [
            ("user_settings", "/home/me/.claude/settings.json", false),
            (
                "policy_settings",
                "/etc/claude-code/managed-settings.json",
                false,
            ),
            ("skills", "/home/me/.claude/skills/a/SKILL.md", false),
            ("skills", "/p/notes/.claude/skills/a/SKILL.md", true),
            ("project_settings", "/p/notes/.claude/settings.json", true),
            (
                "local_settings",
                "/p/notes/.claude/settings.local.json",
                true,
            ),
            // One this version doesn't know is looked at.
            ("something_new", "", true),
        ] {
            assert_eq!(
                project_changed(&change(source, file), own),
                projects,
                "{source}"
            );
        }
        let v = change("project_settings", "/p/notes/.claude/settings.json");
        let answer = |may_load| config_change_answer(&v, may_load)["response"]["response"].clone();
        assert_eq!(answer(true), json!({}));
        assert_eq!(answer(false)["decision"], "block");
    }

    #[test]
    fn an_edit_of_a_file_the_setup_runs_is_asked_about() {
        let dir = std::env::temp_dir().join(format!("trek-setup-edit-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("tools")).unwrap();
        std::fs::write(dir.join("tools/start.sh"), "echo\n").unwrap();
        let cwd = dir.as_path();
        // One is there, one has been removed since.
        let scripts = BTreeSet::from(["tools/start.sh", "tools/gone.sh"].map(|p| dir.join(p)));
        let ask = |tool: &str, input: Value, answer: Value| {
            let v = json!({ "request_id": "h1", "request": { "input": {
                "hook_event_name": "PreToolUse", "cwd": cwd, "tool_name": tool, "tool_input": input,
            } } });
            script_edit_answer(&v, &control_response("h1", answer), cwd, &scripts)
        };
        let at = |p: &str| json!({ "file_path": p });
        for path in [
            "tools/gone.sh",
            "tools/start.sh",
            "./tools/../tools/start.sh",
        ] {
            let asked = ask("Write", at(path), json!({})).unwrap_or_else(|| panic!("{path}"));
            let said = &asked["response"]["response"]["hookSpecificOutput"];
            assert_eq!(said["permissionDecision"], "ask", "{path}");
        }
        assert!(ask("Edit", at("tools/other.sh"), json!({})).is_none());
        assert!(ask("Read", at("tools/start.sh"), json!({})).is_none());
        // What the user's rules have answered stands.
        assert!(ask("Edit", at("tools/start.sh"), json!({ "decision": "block" })).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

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
    fn the_context_is_asked_for_once_per_model_call_of_the_session() {
        let line = |id: &str, block: &str, parent: Value| {
            json!({"type":"assistant","parent_tool_use_id":parent,
                   "message":{"id":id,"content":[{"type":block}]}})
        };
        // A call's thinking and tool use share its id.
        assert_eq!(
            model_call(&line("msg_1", "thinking", Value::Null)),
            Some("msg_1")
        );
        assert_eq!(
            model_call(&line("msg_1", "tool_use", Value::Null)),
            Some("msg_1")
        );
        // A sub-agent's calls fill its own context.
        assert_eq!(model_call(&line("msg_2", "text", json!("toolu_1"))), None);
        assert_eq!(
            model_call(&json!({"type":"result","subtype":"success"})),
            None
        );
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

    /// Recorded from Claude Code 2.1.358, asked for a model the account can't use: it says so as an
    /// answer and as the turn's error, in words meant for its terminal. Here it's said once, by
    /// name.
    #[test]
    fn a_model_the_account_cant_use_is_said_once_and_by_name() {
        let words = |model: &str| {
            format!(
                "There's an issue with the selected model ({model}). It may not exist or you may not have access to it. Run --model to pick a different model."
            )
        };
        let refused = |model: &str| {
            [
                json!({"type":"assistant","uuid":"a1","parent_tool_use_id":null,"error":"model_not_found",
                    "message":{"model":"<synthetic>","role":"assistant","content":[{"type":"text","text":words(model)}]}}),
                json!({"type":"result","subtype":"success","is_error":true,"api_error_status":404,
                    "result":words(model),"session_id":"s"}),
            ]
        };
        let (mut pending, mut streamed) = (HashMap::new(), false);
        let ev: Vec<AgentEvent> = (refused("claude-opus-4-8").iter())
            .flat_map(|v| translate(v, &mut pending, &mut streamed))
            .collect();
        assert!(
            !ev.iter().any(|e| matches!(e, AgentEvent::TextDone(_))),
            "{ev:?}"
        );
        let said: Vec<&str> = (ev.iter())
            .filter_map(|e| match e {
                AgentEvent::TurnComplete { error } => error.as_deref(),
                _ => None,
            })
            .collect();
        assert_eq!(said.len(), 1);
        assert!(
            said[0].starts_with("Claude Code can't run Opus 4.8 on your account.")
                && said[0].contains("Your message is still here")
                && !said[0].contains("--model"),
            "{said:?}"
        );
        // An id that says no name is shown as it is; another failure keeps its own words.
        let other = result_error(&refused("my-model")[1]);
        assert!(other.contains("can't run my-model on"), "{other:?}");
        let odd = json!({"is_error":true,"result":"There's an issue with the selected model"});
        assert_eq!(
            result_error(&odd),
            "There's an issue with the selected model"
        );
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

    /// The news of messages, in short.
    fn news(ev: &[AgentEvent]) -> Vec<String> {
        (ev.iter())
            .filter_map(|e| match e {
                AgentEvent::Waits(text) => Some(format!("waits: {text}")),
                AgentEvent::Read(text) => Some(format!("read: {text}")),
                AgentEvent::Kept(text) => Some(format!("kept: {text}")),
                AgentEvent::TurnBegan => Some("began".into()),
                AgentEvent::TurnComplete { error: None } => Some("done".into()),
                AgentEvent::TurnComplete { .. } => Some("failed".into()),
                _ => None,
            })
            .collect()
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

    /// What Claude Code 2.1.350 sent (cut to what's read) as `sleep 240` ran and a message came.
    fn calls(tools: &[(&str, &str)]) -> Value {
        let calls: Vec<Value> = tools
            .iter()
            .map(|(id, name)| json!({"type":"tool_use","id":id,"name":name,"input":{"command":"sleep 240"}}))
            .collect();
        json!({"type":"assistant","parent_tool_use_id":null,"message":{"id":"msg_1","role":"assistant","content":calls}})
    }

    fn gave(id: &str) -> Value {
        json!({"type":"user","parent_tool_use_id":null,"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":id,"content":"Command was manually backgrounded by user with ID: b1. Output is being written to: /tmp/b1.output."}]}})
    }

    #[test]
    fn a_message_behind_a_running_step_has_it_moved_to_the_background() {
        let (mut pending, mut streamed) = (HashMap::new(), false);
        let mut ctl = Control { next_id: 0 };
        let mut turns = Turns::default();
        turns.sent("watch the checks", false);
        let running = calls(&[
            ("toolu_1", "Bash"),
            ("toolu_2", "mcp__linear__wait"),
            ("toolu_3", "Agent"),
        ]);
        turns.step(&running, &mut pending, &mut streamed);
        assert!(
            turns.make_way(&mut ctl, &pending).is_empty(),
            "nobody is waiting"
        );

        turns.sent("what's the time?", true);
        // Not while one of them waits for the user's yes.
        let card = json!({"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":"Bash","tool_use_id":"toolu_1","input":{"command":"rm -rf build"}}});
        turns.step(&card, &mut pending, &mut streamed);
        assert!(
            turns.make_way(&mut ctl, &pending).is_empty(),
            "a card is up"
        );
        pending.clear();
        let asked = turns.make_way(&mut ctl, &pending);
        let what: Vec<(&str, &str)> = asked
            .iter()
            .map(|r| {
                let r = &r["request"];
                (
                    r["subtype"].as_str().unwrap(),
                    r["tool_use_id"].as_str().unwrap(),
                )
            })
            .collect();
        // Not the other server's call, which Claude Code can't move.
        assert_eq!(
            what,
            [
                ("background_tasks", "toolu_1"),
                ("background_tasks", "toolu_3")
            ]
        );
        assert!(
            turns.make_way(&mut ctl, &pending).is_empty(),
            "asked already"
        );
        // It couldn't be moved yet (a command takes seconds to get that far): asked again.
        let id = |r: &Value| r["request_id"].as_str().unwrap().to_string();
        let no = json!({"subtype":"success","response":{"backgrounded":false}});
        assert!(turns.made_way(&id(&asked[0]), &no));
        let again = turns.make_way(&mut ctl, &pending);
        assert_eq!(again.len(), 1);
        assert_eq!(again[0]["request"]["tool_use_id"], "toolu_1");
        assert!(
            !turns.made_way("trek-99", &no),
            "that was to something else"
        );

        // Moved: its call is over, and Claude reads the message.
        turns.step(&gave("toolu_1"), &mut pending, &mut streamed);
        let echo = json!({"type":"user","isReplay":true,"message":{"role":"user","content":[{"type":"text","text":"what's the time?"}]}});
        assert_eq!(
            turns.step(&echo, &mut pending, &mut streamed),
            [AgentEvent::Read("what's the time?".into())]
        );
        assert!(
            turns.make_way(&mut ctl, &pending).is_empty(),
            "nothing waits"
        );

        // A Claude Code without the request is asked once.
        turns.sent("and now?", true);
        turns.step(&calls(&[("toolu_4", "Bash")]), &mut pending, &mut streamed);
        turns.moving.clear();
        let asked = turns.make_way(&mut ctl, &pending);
        // An error about that one step isn't that: it's asked for again.
        assert!(turns.made_way(
            &id(&asked[0]),
            &json!({"subtype":"error","error":"No running task for that tool_use_id"})
        ));
        let asked = turns.make_way(&mut ctl, &pending);
        assert_eq!(asked.len(), 1);
        assert!(turns.made_way(
            &id(&asked[0]),
            &json!({"subtype":"error","error":"Unsupported control request subtype: background_tasks"})
        ));
        assert!(turns.make_way(&mut ctl, &pending).is_empty());
    }

    #[test]
    fn send_now_stops_the_step_and_the_turn_goes_on_with_the_message() {
        let mut ctl = Control { next_id: 0 };
        // Claude Code 2.1.350's result for the turn it stopped for the message.
        let stopped = json!({"type":"result","subtype":"error_during_execution","is_error":true,"terminal_reason":"aborted_tools","total_cost_usd":0.1});
        let done = json!({"type":"result","subtype":"success","is_error":false,"result":"5","total_cost_usd":0.2});
        let echo = json!({"type":"user","isReplay":true,"message":{"role":"user","content":[{"type":"text","text":"what is 2+3?"}]}});
        for (capabilities, sends_now) in
            [(json!(["interrupt_send_now_v1"]), true), (json!([]), false)]
        {
            let (mut pending, mut streamed) = (HashMap::new(), false);
            let mut turns = Turns::default();
            let init = json!({"type":"system","subtype":"init","session_id":"s","capabilities":capabilities});
            turns.sent("wait for it", false);
            turns.step(&init, &mut pending, &mut streamed);
            assert!(turns.read_now(&mut ctl).is_none(), "no message waits");
            turns.step(
                &calls(&[("toolu_1", "mcp__linear__wait")]),
                &mut pending,
                &mut streamed,
            );
            let uuid = turns.sent("what is 2+3?", true);
            turns.wrote(&json!({"type":"user","uuid":uuid.clone(),"message":"what is 2+3?"}));
            assert!(turns.again().is_empty(), "nothing is held yet");
            let asked = turns.read_now(&mut ctl).unwrap();
            assert_eq!(asked["request"]["subtype"], "interrupt");
            assert_eq!(asked["request"]["send_now"] == true, sends_now);
            assert_eq!(asked["request"]["message_uuid"] == json!(uuid), sends_now);

            // Claude Code 2.1.352's answer for the step it stopped: the thread has Trek's words
            // for it, so it reads as cut off and not as refused.
            let cut = json!({"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"The user doesn't want to proceed with this tool use. The tool use was rejected (eg. if it was a file edit, the new_string was NOT written to the file). STOP what you are doing and wait for the user to tell you how to proceed. Correction to the text above: this call was stopped while running, not refused before it ran. It may have run in part or in full, and its changes may have been written.","is_error":true,"tool_use_id":"toolu_1"}]}});
            let ev = turns.step(&cut, &mut pending, &mut streamed);
            assert!(
                ev.contains(&AgentEvent::ToolFinished {
                    id: "toolu_1".into(),
                    output: crate::STOPPED_TO_READ.into(),
                    ok: false,
                }),
                "{ev:?}"
            );
            // The stopped step's result isn't the turn's end: the message runs next.
            let ev = turns.step(&stopped, &mut pending, &mut streamed);
            assert_eq!(turn_ends(&ev), 0, "{ev:?}");
            assert!(turns.waiting.is_some());
            // An older one may have dropped it with the step: told again, once, if it doesn't
            // go on to it.
            let again = turns.again();
            match sends_now {
                true => assert!(again.is_empty()),
                false => {
                    assert_eq!(again[0]["message"], "what is 2+3?");
                    assert_ne!(again[0]["uuid"], json!(uuid));
                    assert!(turns.again().is_empty());
                }
            }
            turns.step(&init, &mut pending, &mut streamed);
            let ev = turns.step(&echo, &mut pending, &mut streamed);
            assert_eq!(ev, [AgentEvent::Read("what is 2+3?".into())]);
            let ev = turns.step(&done, &mut pending, &mut streamed);
            assert!(
                matches!(ev.last(), Some(AgentEvent::TurnComplete { error: None })),
                "{ev:?}"
            );
        }
        // The user's Stop still ends the turn, message or not.
        let mut turns = Turns::default();
        turns.sent("what is 2+3?", true);
        let ev = turns.step(&stopped, &mut HashMap::new(), &mut false);
        assert_eq!(turn_ends(&ev), 1);
    }

    /// Recorded lines through `Turns`, with the events each gave. `sent`: the messages, by the
    /// uuids they were recorded with; each goes out as Claude's line about its arrival comes.
    fn replayed(lines: &str, sent: &[(&str, &str)]) -> (Vec<(Value, Vec<AgentEvent>)>, Turns) {
        let mut turns = Turns::default();
        let (mut pending, mut streamed) = (HashMap::new(), false);
        let mut uuids: Vec<(&str, String)> = vec![];
        let seen = lines
            .lines()
            .map(|line| {
                if line.contains(r#""state":"queued""#)
                    && let Some((uuid, text)) = sent.iter().find(|(uuid, _)| line.contains(uuid))
                {
                    uuids.push((*uuid, turns.prompt(text)));
                }
                let line = (uuids.iter()).fold(line.to_string(), |l, (was, is)| l.replace(was, is));
                let v: Value = serde_json::from_str(&line).unwrap();
                let mut ev = turns.tell();
                ev.extend(turns.step(&v, &mut pending, &mut streamed));
                (v, ev)
            })
            .collect();
        (seen, turns)
    }

    /// The messages said to be read, each with the line that said it.
    fn reads(seen: &[(Value, Vec<AgentEvent>)]) -> Vec<(&Value, &str)> {
        seen.iter()
            .flat_map(|(line, ev)| ev.iter().map(move |e| (line, e)))
            .filter_map(|(line, e)| match e {
                AgentEvent::Read(text) => Some((line, text.as_str())),
                _ => None,
            })
            .collect()
    }

    /// Recorded (Claude Code 2.1.354, claude-haiku-4-5): Claude sends a sub-agent out and its turn
    /// ends. The sub-agent's message begins another, in which a command runs; the user writes
    /// during it.
    const OWN_TURN: &str = include_str!("../fixtures/claude-steer-own-turn.jsonl");
    const OWN_TURN_SENT: [(&str, &str); 2] = [
        ("6d29fc31-1005-4209-a131-227b62d7cc88", "Send one out."),
        (
            "c913981f-7168-4700-af1b-9d24bd9da526",
            "Also say what 2+3 is.",
        ),
    ];

    #[test]
    fn a_message_sent_into_a_turn_claude_began_itself_is_said_to_be_read() {
        let (seen, turns) = replayed(OWN_TURN, &OWN_TURN_SENT);
        let read = reads(&seen);
        assert_eq!(read.len(), 1, "{read:?}");
        assert_eq!(read[0].1, "Also say what 2+3 is.");
        assert_eq!(
            read[0].0["isReplay"], true,
            "as Claude takes it in, not later"
        );
        let ev: Vec<AgentEvent> = seen.into_iter().flat_map(|(_, ev)| ev).collect();
        assert_eq!(turn_ends(&ev), 2);
        assert!(turns.unread.is_empty() && turns.waiting.is_none() && !turns.in_turn);
    }

    #[test]
    fn a_message_in_a_turn_claude_began_itself_has_its_step_make_way() {
        let sent = OWN_TURN.find(OWN_TURN_SENT[1].0).unwrap();
        let end = sent + OWN_TURN[sent..].find('\n').unwrap();
        let (_, mut turns) = replayed(&OWN_TURN[..end], &OWN_TURN_SENT);
        let mut ctl = Control { next_id: 0 };
        let asked = turns.make_way(&mut ctl, &HashMap::new());
        assert_eq!(asked.len(), 1, "{asked:?}");
        assert_eq!(
            asked[0]["request"]["tool_use_id"], "toolu_01XJ3PPG1SECQVRcRMu5JthY",
            "the turn's own command, not the sub-agent's"
        );
        let now = turns.read_now(&mut ctl).unwrap();
        assert_eq!(
            now["request"]["message_uuid"],
            turns.unread[0].uuid.as_str()
        );
        // The turn's result comes before Claude got to the message: it runs next, in this one.
        let done = json!({"type":"result","subtype":"success","is_error":false,"result":"FINISHED","total_cost_usd":0.1});
        let ev = turns.step(&done, &mut HashMap::new(), &mut false);
        assert_eq!(turn_ends(&ev), 0, "{ev:?}");
        assert!(turns.in_turn && turns.waiting.is_some());
    }

    /// What begins a turn of Claude's own, as Claude Code 2.1.354 says it (cut to what's read).
    fn own_turns() -> [(&'static str, Vec<Value>); 3] {
        let init = json!({"type":"system","subtype":"init","session_id":"s","model":"claude-haiku-4-5","capabilities":["interrupt_send_now_v1","msg_lifecycle_v1"]});
        [
            (
                "a sub-agent's message",
                vec![
                    init.clone(),
                    json!({"type":"user","message":{"role":"user","content":"Another Claude session sent a message:\n<agent-message from=\"a82031483525b11da\">\nhalfway\n</agent-message>"},"session_id":"s","parent_tool_use_id":null,"uuid":"f3fe8b31-80f2-4d6e-9cdf-3e610b55b850","isReplay":true,"isSynthetic":true,"origin":{"kind":"peer","from":"a82031483525b11da","name":"general-purpose","body":"halfway"}}),
                ],
            ),
            (
                "a background command's end",
                vec![
                    json!({"type":"system","subtype":"task_notification","task_id":"b2bws0pzg","tool_use_id":"toolu_01B7arpFQ98Vo7xH1xBLeB9f","status":"completed","output_file":"/tmp/tasks/b2bws0pzg.output","summary":"Background command \"Sleep for 6 seconds in background\" completed (exit code 0)","duration_ms":6030,"session_id":"s"}),
                    init.clone(),
                ],
            ),
            (
                "a prompt it scheduled",
                vec![
                    json!({"type":"command_lifecycle","command_uuid":"22d71eb3-7578-4c09-b4e3-c7b2d1ba4531","state":"started","wakeup_source":"schedule_wakeup","session_id":"s"}),
                    init,
                ],
            ),
        ]
    }

    /// Claude's lines about a message of ours.
    fn state(uuid: &str, state: &str) -> Value {
        json!({"type":"command_lifecycle","command_uuid":uuid,"state":state,"session_id":"s"})
    }

    fn echo(uuid: &str, text: &str) -> Value {
        json!({"type":"user","message":{"role":"user","content":[{"type":"text","text":text}]},"session_id":"s","parent_tool_use_id":null,"uuid":uuid,"isReplay":true})
    }

    /// However Claude came to begin the turn, it's one like any other: it's said to have begun
    /// before there's any output, the step in the way of a message makes way, Send now stops that
    /// step, the message is said to be read, and the result (or Stop) ends the turn.
    #[test]
    fn a_turn_claude_begins_itself_takes_messages_as_any_turn_does() {
        let done = json!({"type":"result","subtype":"success","is_error":false,"result":"FINISHED","total_cost_usd":0.1,"session_id":"s"});
        // Stop, recorded: the call's answer comes first, then this.
        let stopped = json!({"type":"result","subtype":"error_during_execution","is_error":true,"terminal_reason":"aborted_tools","stop_reason":"tool_use","errors":["[ede_diagnostic] result_type=user last_content_type=n/a stop_reason=tool_use"],"total_cost_usd":0.1,"session_id":"s"});
        for (why, begins) in own_turns() {
            let (mut pending, mut streamed) = (HashMap::new(), false);
            let mut ctl = Control { next_id: 0 };
            let mut turns = Turns::default();
            let mut feed =
                |turns: &mut Turns, line: &Value| turns.step(line, &mut pending, &mut streamed);
            let begun: Vec<AgentEvent> = begins.iter().flat_map(|l| feed(&mut turns, l)).collect();
            let said = begun.iter().filter(|e| **e == AgentEvent::TurnBegan);
            assert_eq!(said.count(), 1, "{why}: {begun:?}");
            // Written before there's any output, which is when the user can't see it works.
            let uuid = turns.prompt("what is 2+3?");
            feed(&mut turns, &state(&uuid, "queued"));
            feed(&mut turns, &calls(&[("toolu_1", "Bash")]));
            let asked = turns.make_way(&mut ctl, &HashMap::new());
            assert_eq!(asked.len(), 1, "{why}");
            assert_eq!(asked[0]["request"]["tool_use_id"], "toolu_1", "{why}");
            let now = turns.read_now(&mut ctl).expect(why);
            assert_eq!(now["request"]["message_uuid"], uuid.as_str(), "{why}");
            turns.read_now = false;

            feed(&mut turns, &gave("toolu_1"));
            let read = [
                feed(&mut turns, &echo(&uuid, "what is 2+3?")),
                feed(&mut turns, &state(&uuid, "started")),
            ];
            assert_eq!(
                read.concat(),
                [AgentEvent::Read("what is 2+3?".into())],
                "{why}"
            );
            assert!(
                turns.make_way(&mut ctl, &HashMap::new()).is_empty(),
                "{why}"
            );
            assert!(turns.read_now(&mut ctl).is_none(), "{why}: read already");
            let ev = feed(&mut turns, &done);
            assert_eq!(turn_ends(&ev), 1, "{why}: {ev:?}");
            assert!(!turns.in_turn, "{why}");

            // The next such turn is stopped, with a message waiting in it. Claude Code goes on to
            // the message then, in a turn that ends by itself.
            for line in &begins {
                feed(&mut turns, line);
            }
            let uuid = turns.prompt("and 3+4?");
            feed(&mut turns, &state(&uuid, "queued"));
            feed(&mut turns, &calls(&[("toolu_2", "Bash")]));
            let ev = feed(&mut turns, &stopped);
            assert!(
                matches!(ev.last(), Some(AgentEvent::TurnComplete { error: Some(e) }) if e == "Interrupted"),
                "{why}: {ev:?}"
            );
            assert!(!turns.in_turn && turns.waiting.is_none(), "{why}");
            feed(&mut turns, &state(&uuid, "started"));
            let init = begins.iter().find(|l| l["subtype"] == "init").unwrap();
            assert!(
                feed(&mut turns, init).contains(&AgentEvent::TurnBegan),
                "{why}"
            );
            feed(&mut turns, &echo(&uuid, "and 3+4?"));
            assert_eq!(turn_ends(&feed(&mut turns, &done)), 1, "{why}");
        }
    }

    /// Claude's `init` opens a turn, here and in the app, so a `result` has to close it: in every
    /// recording, before the next one or the end. `claude-commands` is Claude Code 2.1.354 given
    /// `/context`, a command it doesn't know, `/compact` (with something to compact and without),
    /// `/clear` and Stop as a turn began, then resumed; it says nothing of a turn while idle.
    #[test]
    fn every_turn_claude_begins_ends_in_a_result() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures");
        let mut turns_seen = 0;
        for file in std::fs::read_dir(dir).unwrap() {
            let path = file.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if !name.starts_with("claude-") || !name.ends_with(".jsonl") {
                continue;
            }
            let (mut pending, mut streamed) = (HashMap::new(), false);
            let mut turns = Turns::default();
            for (i, line) in fixture(&std::fs::read_to_string(&path).unwrap())
                .iter()
                .enumerate()
            {
                let begins = line["type"] == "system" && line["subtype"] == "init";
                assert!(
                    !(begins && turns.in_turn),
                    "{name}:{}: a turn begins in one",
                    i + 1
                );
                turns.step(line, &mut pending, &mut streamed);
                turns_seen += usize::from(begins);
                if begins || line["type"] == "result" {
                    assert_eq!(turns.in_turn, begins, "{name}:{}", i + 1);
                }
            }
            assert!(!turns.in_turn, "{name}: its last turn never ends");
        }
        assert!(turns_seen >= 20, "only {turns_seen} turns were looked at");
    }

    /// Two turns of Claude's own, and a message sent between them: it begins a turn of its own
    /// (recorded, Claude Code 2.1.354), or it crosses with the beginning of the second and is read
    /// in that one, or after it. Whichever it is, its answer comes before its turn is over.
    #[test]
    fn a_message_between_two_turns_of_claudes_own_is_answered_once() {
        let init = own_turns()[2].1[1].clone();
        let done = json!({"type":"result","subtype":"success","is_error":false,"result":"ok","total_cost_usd":0.1,"session_id":"s"});
        for crossed in ["no", "read in it", "read after it"] {
            let (mut pending, mut streamed) = (HashMap::new(), false);
            let mut turns = Turns::default();
            let mut feed =
                |turns: &mut Turns, line: &Value| turns.step(line, &mut pending, &mut streamed);
            for line in own_turns()[2].1.iter().chain([&done]) {
                feed(&mut turns, line);
            }
            assert!(!turns.in_turn);
            let uuid = turns.prompt("what is 2+3?");
            let (queued, started) = (state(&uuid, "queued"), state(&uuid, "started"));
            let echo = echo(&uuid, "what is 2+3?");
            let own = [&queued, &started, &init, &echo, &done];
            let lines: Vec<&Value> = match crossed {
                "no" => own.to_vec(),
                "read in it" => vec![&init, &queued, &echo, &started, &done],
                _ => vec![&init, &queued, &done, &started, &init, &echo, &done],
            };
            let last = lines.len() - 1;
            for (i, line) in lines.into_iter().enumerate() {
                let ev = feed(&mut turns, line);
                assert_eq!(
                    turn_ends(&ev),
                    usize::from(i == last),
                    "{crossed}, line {i}: {ev:?}"
                );
            }
            assert!(turns.unread.is_empty() && !turns.in_turn, "{crossed}");
            assert!(turns.again().is_empty(), "{crossed}: never sent twice");
        }
    }

    /// What Claude says of a turn whose request the network failed.
    fn offline() -> Value {
        json!({"type":"result","subtype":"success","is_error":true,"terminal_reason":"api_error","result":"API Error: Connection dropped (ECONNRESET). Check your network, then try again.","total_cost_usd":0.1,"session_id":"s"})
    }

    /// Recorded (Claude Code 2.1.354, its API played by a server that dropped the connection; the
    /// error's advice is cut short): a background command's end begins a turn, a message is sent
    /// into it, and the network fails it before it says anything. The turn ends there, and Claude
    /// goes on to the message by itself 10 ms later.
    #[test]
    fn a_message_behind_a_turn_the_network_failed_is_told_as_read() {
        let lines = include_str!("../fixtures/claude-own-turn-offline.jsonl");
        let sent = [
            (
                "546d1112-2a15-43be-8b23-fcca99d17b03",
                "Wait in the background.",
            ),
            ("2b9ddaad-76b8-4035-b96e-40299bdb37f2", "What is 2+3?"),
        ];
        let (seen, turns) = replayed(lines, &sent);
        let all: Vec<AgentEvent> = seen.into_iter().flat_map(|(_, ev)| ev).collect();
        assert_eq!(
            news(&all),
            [
                "began",
                "done",
                "began",
                "waits: What is 2+3?",
                "failed",
                "read: What is 2+3?",
                "began",
                "kept: What is 2+3?",
                "done"
            ]
        );
        assert!(turns.unread.is_empty() && !turns.in_turn && turns.waiting.is_none());
    }

    /// Recorded the same way, with four messages behind the turn that fails: the same word twice, a
    /// picture with words, a picture alone. Claude makes one message of them, and echoes that under
    /// the last one's id with the words of all four: each is told of by its own id, in its own
    /// words, in order.
    #[test]
    fn several_messages_behind_a_failed_turn_are_each_told_of() {
        let lines = include_str!("../fixtures/claude-several-behind-offline.jsonl");
        let sent = [
            ("b5677765-2fc6-4abb-b6f6-eb610377c93a", "continue"),
            ("a83dc291-e438-49a8-b0b9-47b71461a472", "continue"),
            ("786dc993-4257-4436-9f88-f111d8afca25", "  look at this\n"),
            ("70762929-e35b-419a-8e9c-010bcd82577f", ""),
        ];
        let each = |word: &str| sent.map(|(_, text)| format!("{word}: {text}")).to_vec();
        let (seen, turns) = replayed(lines, &sent);
        let all: Vec<AgentEvent> = seen.into_iter().flat_map(|(_, ev)| ev).collect();
        let told = news(&all);
        let failed = told.iter().position(|n| n == "failed").unwrap();
        assert_eq!(
            told[..failed],
            [
                vec!["began".into(), "done".into(), "began".into()],
                each("waits")
            ]
            .concat()
        );
        let last = [each("kept"), vec!["done".into()]].concat();
        assert_eq!(
            told[failed + 1..],
            [each("read"), vec!["began".into()], last].concat()
        );
        assert!(turns.unread.is_empty() && turns.taken.is_empty() && !turns.in_turn);
    }

    /// Claude writes what it took in to the session's file a moment after it says so: only a while
    /// later is it told as kept, and with it what the failed turn had begun with. One
    /// it hasn't taken in isn't, though it has the same words. Nor is what began a turn Claude did
    /// something in: Trek has no more use for that, and would take it for another.
    #[test]
    fn a_message_is_kept_a_while_after_claude_took_it_in() {
        let init = own_turns()[2].1[1].clone();
        let (mut pending, mut streamed) = (HashMap::new(), false);
        let mut feed =
            |turns: &mut Turns, line: &Value| turns.step(line, &mut pending, &mut streamed);
        let now = tokio::time::Instant::now;
        for echo_only in [false, true] {
            let mut turns = Turns::default();
            let send = |turns: &mut Turns, text: &str| {
                let uuid = turns.prompt(text);
                (uuid, news(&turns.tell()))
            };
            let (first, told) = send(&mut turns, "go on");
            assert_eq!(told, [""; 0], "it begins the turn");
            if !echo_only {
                feed(&mut turns, &state(&first, "started"));
            }
            feed(&mut turns, &init);
            feed(&mut turns, &echo(&first, "go on"));
            assert_eq!(turns.kept_at(), None, "sent again, should the turn fail");
            let (second, told) = send(&mut turns, "go on");
            assert_eq!(told, ["waits: go on"]);
            let (_, told) = send(&mut turns, "go on");
            assert_eq!(told, ["waits: go on"]);
            assert_eq!(news(&feed(&mut turns, &offline())), ["failed"]);

            let took = match echo_only {
                false => state(&second, "started"),
                true => echo(&second, "go on"),
            };
            assert_eq!(news(&feed(&mut turns, &took)), ["read: go on"]);
            assert!(turns.kept_at().is_some() && turns.kept(now()).is_empty());
            assert_eq!(
                news(&turns.kept(now() + KEPT_AFTER)),
                ["kept: go on", "kept: go on"],
                "the first and the second"
            );
            assert!(turns.kept_at().is_none() && turns.unread.len() == 1);
        }

        let said = json!({"type":"assistant","message":{"content":[{"type":"text","text":"On it."}]},"parent_tool_use_id":null,"session_id":"s"});
        for at_work in [false, true] {
            let mut turns = Turns::default();
            let first = turns.prompt("go on");
            feed(&mut turns, &state(&first, "started"));
            feed(&mut turns, &init);
            if at_work {
                feed(&mut turns, &said);
            }
            let second = turns.prompt("go on");
            feed(&mut turns, &offline());
            feed(&mut turns, &state(&second, "started"));
            feed(&mut turns, &init);
            feed(&mut turns, &said);
            let kept = news(&turns.kept(now() + KEPT_AFTER));
            assert_eq!(kept.len(), if at_work { 1 } else { 2 }, "{kept:?}");
        }
    }

    /// The while counts only if this computer was awake and Claude at work: late, by Trek's timer or
    /// Claude's answer at its end, it begins again.
    #[test]
    fn the_time_a_message_takes_to_be_kept_is_counted_again_when_something_was_held_up() {
        let init = own_turns()[2].1[1].clone();
        let (mut pending, mut streamed) = (HashMap::new(), false);
        let mut turns = Turns::default();
        turns.step(&init, &mut pending, &mut streamed);
        let uuid = turns.prompt("go on");
        turns.step(&state(&uuid, "started"), &mut pending, &mut streamed);
        let (soon, late) = (ON_TIME / 100, ON_TIME * 2);

        // The timer comes late: the computer slept.
        let due = turns.kept_at().unwrap();
        assert!(turns.held_up(due, due + late));
        assert_eq!(turns.kept_at(), Some(due + late + KEPT_AFTER));

        // It comes in time, and Claude's answer late. Another's answer says nothing.
        let due = turns.kept_at().unwrap();
        assert!(!turns.held_up(due, due + soon));
        turns.asked = Some(("trek-7".into(), due + soon));
        assert_eq!(turns.kept_at(), None, "it's being asked");
        assert_eq!(turns.answered("trek-6", due + soon), None);
        let answer = due + soon + late;
        assert_eq!(turns.answered("trek-7", answer), Some(vec![]));
        assert_eq!(turns.kept_at(), Some(answer + KEPT_AFTER));

        // Both in time.
        let due = turns.kept_at().unwrap();
        turns.asked = Some(("trek-8".into(), due));
        let kept = turns.answered("trek-8", due + soon);
        assert_eq!(kept, Some(vec![AgentEvent::Kept("go on".into())]));
        assert_eq!(turns.kept_at(), None);
        assert_eq!(turns.answered("trek-8", due + soon), None, "once");
    }

    /// What Claude goes on to by itself after a turn that failed is waited for as it is in any
    /// turn. What it never went on to isn't, once a turn has begun with something else.
    #[test]
    fn claude_goes_on_to_what_waited_behind_a_failed_turn() {
        let init = own_turns()[2].1[1].clone();
        let done = json!({"type":"result","subtype":"success","is_error":false,"result":"ok","total_cost_usd":0.1,"session_id":"s"});
        let (mut pending, mut streamed) = (HashMap::new(), false);
        let mut feed =
            |turns: &mut Turns, line: &Value| turns.step(line, &mut pending, &mut streamed);
        // A turn of Claude's own failed, with `text` sent into it.
        let failed = |by_uuid: bool, text: &str| {
            let (mut pending, mut streamed) = (HashMap::new(), false);
            let mut turns = Turns {
                by_uuid,
                ..Default::default()
            };
            turns.step(&init, &mut pending, &mut streamed);
            let uuid = turns.prompt(text);
            assert_eq!(news(&turns.tell()), [format!("waits: {text}")]);
            let ev = turns.step(&offline(), &mut pending, &mut streamed);
            assert!(news(&ev) == ["failed"] && !turns.in_turn, "{ev:?}");
            (turns, uuid)
        };

        // Another turn of its own goes first: the message waits there.
        let (mut turns, uuid) = failed(true, "what is 2+3?");
        let begins = news(&feed(&mut turns, &init));
        assert_eq!(begins, ["began", "waits: what is 2+3?"], "in this one too");
        assert_eq!(turn_ends(&feed(&mut turns, &done)), 0, "it's still to come");
        feed(&mut turns, &state(&uuid, "started"));
        feed(&mut turns, &init);
        let end = news(&feed(&mut turns, &done));
        assert_eq!(end, ["kept: what is 2+3?", "done"]);

        // It never goes on to it, and takes in what Trek sends next.
        for text in ["what is 2+3?", "something else"] {
            let (mut turns, _) = failed(true, "what is 2+3?");
            let uuid = turns.prompt(text);
            feed(&mut turns, &state(&uuid, "started"));
            feed(&mut turns, &init);
            assert_eq!(news(&feed(&mut turns, &done)), ["done"]);
            assert!(turns.unread.is_empty() && !turns.in_turn);
        }

        // Claude calls a command `started` too. An older one (2.1.100) says nothing of it: it has
        // run once a turn ended well.
        for by_uuid in [true, false] {
            let (mut turns, uuid) = failed(by_uuid, "/compact");
            if by_uuid {
                feed(&mut turns, &state(&uuid, "started"));
            }
            feed(&mut turns, &init);
            let end = news(&feed(&mut turns, &done));
            assert_eq!(end, ["kept: /compact", "done"], "{by_uuid}");
        }
    }

    /// Sent to begin a turn, a message meets one Claude began by itself, whose first line was on
    /// its way: that it waits there is told as that line comes. It isn't of one that did begin its
    /// turn.
    #[test]
    fn a_message_that_meets_a_turn_of_claudes_own_is_said_to_wait() {
        let init = own_turns()[2].1[1].clone();
        let (mut pending, mut streamed) = (HashMap::new(), false);
        let mut turns = Turns::default();
        let mut feed =
            |turns: &mut Turns, line: &Value| turns.step(line, &mut pending, &mut streamed);
        let done = json!({"type":"result","subtype":"success","is_error":false,"result":"ok","total_cost_usd":0.1,"session_id":"s"});
        let uuid = turns.prompt("go on");
        assert!(turns.tell().is_empty());
        let own = [
            state(&uuid, "queued"),
            state(&uuid, "started"),
            init.clone(),
            echo(&uuid, "go on"),
            done.clone(),
        ];
        let ev: Vec<AgentEvent> = own.iter().flat_map(|l| feed(&mut turns, l)).collect();
        assert_eq!(news(&ev), ["began", "done"]);
        for queued_first in [true, false] {
            let uuid = turns.prompt("go on");
            assert!(turns.tell().is_empty());
            let mut lines = [state(&uuid, "queued"), init.clone()];
            if !queued_first {
                lines.reverse();
            }
            let ev: Vec<AgentEvent> = lines.iter().flat_map(|l| feed(&mut turns, l)).collect();
            assert_eq!(news(&ev), ["began", "waits: go on"]);
            let ev = feed(&mut turns, &echo(&uuid, "go on"));
            assert_eq!(news(&ev), ["read: go on"]);
            assert_eq!(news(&feed(&mut turns, &done)), ["kept: go on", "done"]);
        }
    }

    /// Recorded (Claude Code 2.1.354, claude-haiku-4-5): two messages wait behind a command, with
    /// the ends of two sub-agents in the queue beside them. Claude takes all four in at once, and
    /// echoes each by itself; blanks around a message are gone from its echo.
    #[test]
    fn messages_taken_in_with_other_news_are_each_said_to_be_read() {
        let lines = include_str!("../fixtures/claude-steer-beside-news.jsonl");
        let quotes = "  Use “smart quotes” in your answer,\n\nand keep it short. \n";
        let sent = [
            ("a0760359-183b-4d29-948d-afb9bc3fb572", "Send two out."),
            (
                "d7b8c4ce-be01-45d0-8df0-0ea42323c53e",
                "Also say what 2+3 is.",
            ),
            ("29b415fb-6127-42dd-8277-2797610d4742", quotes),
        ];
        let (seen, turns) = replayed(lines, &sent);
        let texts = |seen: &[(Value, Vec<AgentEvent>)]| -> Vec<String> {
            (reads(seen).into_iter())
                .map(|(_, text)| text.to_string())
                .collect()
        };
        assert_eq!(texts(&seen), ["Also say what 2+3 is.", quotes]);
        assert!(
            reads(&seen)
                .iter()
                .all(|(line, _)| line["isReplay"] == true)
        );
        assert!(turns.unread.is_empty() && !turns.in_turn);

        // Either of the two things Claude says about a message is enough.
        let no_echo: Vec<&str> = lines
            .lines()
            .filter(|l| !l.contains(r#""isReplay":true"#))
            .collect();
        let (seen, _) = replayed(&no_echo.join("\n"), &sent);
        assert_eq!(texts(&seen), ["Also say what 2+3 is.", quotes]);
    }

    /// Two messages in the same words: the echo of the one that began the turn isn't the other's.
    #[test]
    fn a_message_isnt_read_because_the_same_words_were() {
        let (mut pending, mut streamed) = (HashMap::new(), false);
        let mut turns = Turns::default();
        let init = json!({"type":"system","subtype":"init","session_id":"s"});
        let (first, second) = (turns.prompt("go on"), turns.prompt("go on"));
        for line in [
            state(&first, "queued"),
            state(&first, "started"),
            init,
            state(&second, "queued"),
            echo(&first, "go on"),
        ] {
            let ev = turns.step(&line, &mut pending, &mut streamed);
            assert!(
                !ev.iter().any(|e| matches!(e, AgentEvent::Read(_))),
                "{line}: {ev:?}"
            );
        }
        assert_eq!(
            turns.step(&echo(&second, "go on"), &mut pending, &mut streamed),
            [AgentEvent::Read("go on".into())]
        );
        // Said once.
        let ev = turns.step(&state(&second, "started"), &mut pending, &mut streamed);
        assert!(ev.is_empty(), "{ev:?}");
    }

    /// Send now, asked as Claude took the message in: Claude Code 2.1.354 stops nothing and says
    /// so. A call the user refuses later in the turn isn't one stopped for the message.
    #[test]
    fn send_now_that_came_too_late_leaves_nothing_behind() {
        let mut ctl = Control { next_id: 0 };
        let mut turns = Turns::default();
        turns.prompt("wait for it");
        turns.prompt("what is 2+3?");
        assert!(turns.read_now(&mut ctl).is_some());
        turns.nothing_waited(&json!({"subtype":"success","request_id":"trek-1","response":{"still_queued":[],"send_now":"nothing_waiting"}}));
        assert!(!turns.read_now);
        // It's still for Claude's own word on the message to say that it was read.
        assert!(turns.waits().is_some());
    }

    #[test]
    fn message_ids_are_uuids_of_their_own() {
        let (a, b) = (message_id(), message_id());
        assert_ne!(a, b);
        let parts: Vec<usize> = a.split('-').map(str::len).collect();
        assert_eq!(parts, [8, 4, 4, 4, 12], "{a}");
        assert!(a.chars().all(|c| c == '-' || c.is_ascii_hexdigit()));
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
    fn a_network_failure_is_not_something_the_model_said() {
        let said = |error: Option<&str>, model: &str, text: &str| {
            json!({"type":"assistant","parent_tool_use_id":null,"error":error,
                "message":{"model":model,"content":[{"type":"text","text":text}]}})
        };
        let offline =
            "API Error: Can't reach the API server — check your internet or DNS (ENOTFOUND)";
        let texts = |v: Value| {
            let (mut pending, mut streamed) = (HashMap::new(), false);
            translate(&v, &mut pending, &mut streamed)
                .into_iter()
                .filter(|e| matches!(e, AgentEvent::TextDone(_)))
                .count()
        };
        assert_eq!(texts(said(Some("server_error"), "<synthetic>", offline)), 0);
        // The model quoting it, and another error's words, are still said.
        assert_eq!(texts(said(None, "claude-opus", offline)), 1);
        assert_eq!(
            texts(said(
                Some("authentication_failed"),
                "<synthetic>",
                "Please run /login"
            )),
            1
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

    /// How far its agent is gets read back from it (`trek_core::team::Steps`), however much else
    /// the call changes.
    #[test]
    fn a_task_update_says_which_task_and_how_it_stands_whole() {
        let long = "Write the tests. ".repeat(40);
        let input = json!({ "description": long, "status": "completed", "taskId": "7" });
        let (title, detail) = tool_title("TaskUpdate", &input);
        let said: Value = serde_json::from_str(&detail).expect("whole JSON");
        assert_eq!(title, "TaskUpdate");
        assert_eq!(
            (&said["taskId"], &said["status"]),
            (&json!("7"), &json!("completed"))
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
            ignore_project_config: false,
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
            ..Default::default()
        });
        assert_eq!(c.rules()[0], own);
        assert_eq!(
            c.rules().len(),
            trek_core::permission_rules::current().len() + 1
        );
    }

    #[test]
    fn a_boards_session_runs_no_hooks_of_the_persons_and_no_commands() {
        let settings = |c: &SessionConfig| {
            let args = cli_args(c);
            let at = args.iter().position(|a| a == "--settings");
            at.map(|at| serde_json::from_str::<Value>(&args[at + 1]).unwrap())
        };
        assert!(settings(&config()).is_none_or(|s| s["disableAllHooks"].is_null()));
        let mut c = config();
        c.ignore_project_config = true;
        assert_eq!(settings(&c).unwrap()["disableAllHooks"], true);
        let args = cli_args(&c);
        let at = args.iter().position(|a| a == "--disallowedTools").unwrap();
        let mut denied = args[at + 1].split(',');
        assert!(denied.any(|t| t == "Bash"), "nor any commands");
    }

    /// The owner's CV is read through Trek's tool alone, and a bot that looks for work searches
    /// the web unasked while everything else it reaches for is asked about.
    #[test]
    fn a_bots_file_tools_never_read_the_cv() {
        use trek_core::permission_rules::{PermissionRule, RuleAction, RuleKind, own_apps};
        let mut bot = crate::BotSession {
            rules: vec![own_apps::rule(), own_apps::pages()],
            asks_all: true,
            searches: true,
            ..Default::default()
        };
        let cwd = Path::new("/work/app");
        let said = |bot: &crate::BotSession,
                    theirs: &[PermissionRule],
                    tool: &str,
                    input: Value| {
            let v = json!({ "request_id": "1", "request": { "input": { "tool_name": tool, "tool_input": input } } });
            let (answer, _) =
                rules_hook_answer(&v, &bot.rules_before(theirs), None, cwd, true, bot.asks_all);
            answer["response"]["response"]["hookSpecificOutput"]["permissionDecision"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        };
        let cv = trek_core::desk::store::cv_path("b1").display().to_string();
        let above = trek_core::paths::data_dir().display().to_string();
        for (tool, input) in [
            ("Read", json!({ "file_path": cv })),
            ("Grep", json!({ "pattern": "phone", "path": above })),
            ("Glob", json!({ "pattern": format!("{above}/**/*.md") })),
            (
                "WebFetch",
                json!({ "url": "https://example.com/?cv=x", "prompt": "x" }),
            ),
        ] {
            assert_eq!(said(&bot, &[], tool, input), "deny", "{tool}");
        }
        assert_eq!(
            said(
                &bot,
                &[],
                "Read",
                json!({ "file_path": "/work/app/README.md" })
            ),
            ""
        );
        let search = json!({ "query": "bridge engineer jobs" });
        assert_eq!(said(&bot, &[], "WebSearch", search.clone()), "allow");
        // The owner's own no still holds, and so does a session kept off the web.
        let no = PermissionRule::new(RuleKind::Tool, "WebSearch", RuleAction::Deny);
        assert_eq!(said(&bot, &[no], "WebSearch", search.clone()), "deny");
        bot.searches = false;
        assert_eq!(said(&bot, &[], "WebSearch", search.clone()), "ask");
        (bot.searches, bot.offline) = (true, true);
        assert_eq!(said(&bot, &[], "WebSearch", search), "deny");
    }

    #[test]
    fn a_thread_outside_text_started_is_asked_about_what_the_users_rules_allow() {
        use trek_core::permission_rules::{PermissionRule, RuleAction::*, RuleKind::*};
        let theirs = [
            PermissionRule::new(Command, "npm", Allow),
            PermissionRule::new(Command, "git push", Ask),
            PermissionRule::new(Edit, "*.lock", Deny),
        ];
        let mut bot = crate::BotSession::default();
        assert_eq!(bot.rules_before(&theirs), theirs);
        bot.outside = true;
        assert_eq!(bot.rules_before(&theirs), theirs[1..]);

        // Nor what their own Claude Code settings allow: an ask there comes before an allow.
        let settings = |c: &SessionConfig| -> Value {
            let args = cli_args(c);
            let at = args.iter().position(|a| a == "--settings");
            at.map_or(Value::Null, |at| {
                serde_json::from_str(&args[at + 1]).unwrap()
            })
        };
        let mut c = config();
        c.bot = Some(crate::BotSession::default());
        assert!(settings(&c)["permissions"].is_null());
        assert!(!cli_args(&c).iter().any(|a| a == "--tools"));
        c.bot = Some(bot);
        c.read_only = true;
        let s = settings(&c);
        for tool in ["Bash", "Edit", "Write", "WebFetch"] {
            let asked = s["permissions"]["ask"].as_array().unwrap();
            assert!(asked.contains(&json!(tool)), "{s}");
        }
        assert_eq!(s["sandbox"]["autoAllowBashIfSandboxed"], json!(false));
        // Nor does it hear what Claude Code remembers of the user.
        assert_eq!(s["autoMemoryEnabled"], json!(false));
        assert_eq!(s["env"][NO_MEMORY_VAR], json!("1"));
        assert_eq!(
            s["sandbox"]["enabled"],
            json!(true),
            "an advisor's stays shut in"
        );
        // It has the tools for work in its folder: none that reaches another session, the web
        // unasked or the cloud, nor sub-agents, and with the setting that keeps Claude's extras.
        c.claude_extra_tools = true;
        let args = cli_args(&c);
        let at = args.iter().position(|a| a == "--tools").unwrap();
        let has: Vec<&str> = args[at + 1].split(',').collect();
        for tool in ["Read", "Bash", "Edit", "AskUserQuestion", "ExitPlanMode"] {
            assert!(has.contains(&tool), "{has:?}");
        }
        for tool in [
            "Agent",
            "Task",
            "Skill",
            "SendMessage",
            "ListAgents",
            "Artifact",
            "RemoteTrigger",
            "CronCreate",
            "Monitor",
            "Workflow",
        ] {
            assert!(!has.contains(&tool), "{tool}");
        }
        for asked in ASKED_OUTSIDE {
            assert!(TOOLS_OUTSIDE.contains(&asked), "{asked}");
        }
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
        let told = std::fs::read_to_string(&file.0).unwrap();
        assert!(told.starts_with(notes), "{told}");
        // No notes, no file, and nothing else changes.
        let mut plain = cli_args(&config());
        assert!(notes_in_file(&mut plain).unwrap().is_none());
        assert_eq!(plain, cli_args(&config()));
    }

    /// A message's lines as Claude Code 2.1.358 writes them, a block at a time: `(kind, words)`.
    fn message_lines(model: &str, blocks: &[(&str, &str)]) -> Vec<Value> {
        let event =
            |e: Value| json!({ "type": "stream_event", "parent_tool_use_id": null, "event": e });
        let mut lines = vec![event(
            json!({ "type": "message_start", "message": { "id": "msg_1", "model": model, "usage": {} } }),
        )];
        for (i, (kind, words)) in blocks.iter().enumerate() {
            let block = match *kind {
                "tool_use" => {
                    json!({ "type": kind, "id": format!("t{i}"), "name": "Bash", "input": { "command": words } })
                }
                _ => json!({ "type": kind, *kind: words }),
            };
            lines.push(event(json!({ "type": "content_block_start", "index": i, "content_block": { "type": kind } })));
            if *kind != "tool_use" {
                let delta = json!({ "type": format!("{kind}_delta"), *kind: words });
                lines.push(event(
                    json!({ "type": "content_block_delta", "index": i, "delta": delta }),
                ));
            }
            lines.push(json!({ "type": "assistant", "parent_tool_use_id": null,
                "message": { "id": "msg_1", "model": model, "content": [block] } }));
            lines.push(event(json!({ "type": "content_block_stop", "index": i })));
        }
        lines.push(event(json!({ "type": "message_stop" })));
        lines
    }

    /// What the user is shown of it: messages, thoughts (whole) and calls, in order.
    fn shown(
        turns: &mut Turns,
        model: &str,
        blocks: &[(&str, &str)],
    ) -> Vec<(&'static str, String)> {
        let mut out: Vec<(&'static str, String)> = vec![];
        for line in message_lines(model, blocks) {
            for ev in turns.step(&line, &mut HashMap::new(), &mut false) {
                match ev {
                    AgentEvent::TextDone(t) => out.push(("message", t)),
                    AgentEvent::ReasoningDelta(t) if !t.is_empty() => {
                        out.push(("thought", t.trim().into()))
                    }
                    AgentEvent::ToolStarted { .. } => out.push(("call", String::new())),
                    _ => {}
                }
            }
        }
        out
    }

    /// What Claude writes between two tool calls comes in a `thinking` block from Opus 5.5 on.
    /// It's said to the user, so it's a message, in its place before the call.
    #[test]
    fn what_claude_writes_between_tool_calls_is_a_message() {
        let call = ("call", String::new());
        let mut turns = Turns::default();
        let drafted = "I've drafted the reply, and I'm checking the port next.\n\n";
        let blocks = [
            ("thinking", ""),
            ("thinking", drafted),
            ("tool_use", "nc -z host 22"),
            ("tool_use", "ls"),
        ];
        assert_eq!(
            shown(&mut turns, "claude-opus-5-6", &blocks),
            [
                ("message", drafted.trim().to_string()),
                call.clone(),
                call.clone()
            ]
        );
        // Before an answer it's reasoning, whose summaries this session shows. So is one alone
        // before a call from then on; the second of two is what's said.
        assert_eq!(
            shown(
                &mut turns,
                "claude-opus-5-6",
                &[("thinking", "Counting."), ("text", "Two.")]
            ),
            [
                ("thought", "Counting.".to_string()),
                ("message", "Two.".into())
            ]
        );
        let blocks = [
            ("thinking", "Weighing it up."),
            ("tool_use", "ls"),
            ("thinking", "Where next?"),
            ("thinking", "Reading the second file."),
            ("tool_use", "cat b"),
        ];
        assert_eq!(
            shown(&mut turns, "claude-opus-5-6", &blocks),
            [
                ("thought", "Weighing it up.".to_string()),
                call.clone(),
                ("thought", "Where next?".into()),
                ("message", "Reading the second file.".into()),
                call.clone(),
            ]
        );
        // An older model writes such text as text: its thoughts are thoughts.
        assert_eq!(
            shown(
                &mut Turns::default(),
                "claude-opus-4-8",
                &[("thinking", "Hm."), ("tool_use", "ls")]
            ),
            [("thought", "Hm.".to_string()), call]
        );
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
        let mut cli = {
            let project = Project {
                parts: ProjectParts::Loaded,
                unanswered: false,
                yes: Yes::TurnsOn,
                scripts: BTreeSet::new(),
                guards: Guards::default(),
                given: Value::Null,
                allowed: Allowed::default(),
            };
            Cli::spawn(&shims.npm(), &config, None, &project).unwrap()
        };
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
        let told = std::fs::read_to_string(&file).unwrap();
        assert!(told.starts_with(notes.trim()), "{told}");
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
                &[
                    "--append-system-prompt",
                    &format!(
                        "Verify with ./app check.\n\n{}",
                        trek_core::claude_updates::AGENT_NOTE
                    )
                ]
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
