//! Permission rules against the real agents' CLIs: what each one really does at each access level,
//! through Trek's own session code. What's on the Settings page about where rules reach is what
//! these tests saw.
//!
//! No model is involved and nothing leaves this computer. A stand-in here answers each CLI's
//! requests with a scripted tool call; the CLIs get empty config folders, and their proxy settings
//! point at a dead port for anything that isn't the stand-in.
//!
//! They need `claude` and `codex` on the PATH, so they're ignored by default:
//!
//! ```sh
//! cargo test -p trek-agents --test rules_live -- --ignored --test-threads=1
//! ```

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use trek_agents::{AgentEvent, Command, Decision, SessionConfig};
use trek_core::bots::muse_control::{from_muse, tells_muse};
use trek_core::permission_rules::{self, PermissionRule, RuleAction, RuleKind};
use trek_core::{AgentId, Effort, HandHolding};

/// Rules and the agents' environment are the process's: one test at a time.
fn one_at_a_time() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone)]
enum Wire {
    Anthropic,
    Responses,
    Chat,
}

/// What the stand-in has the model do, in order: each request that isn't the follow-up to a tool
/// result takes the next one, and answers in plain text once they run out.
#[derive(Clone)]
enum Step {
    /// A tool call, with its arguments.
    Tool(&'static str, Value),
    /// A shell command, however this wire's CLI wants it.
    Shell(Value),
    /// A file patch (Codex's `apply_patch`).
    Patch(String),
}

struct StandIn {
    port: u16,
    /// Each request's tool results, for what the agent was told.
    results: Arc<Mutex<Vec<String>>>,
    /// Each request as it came.
    bodies: Arc<Mutex<Vec<String>>>,
}

fn sse(events: &[Value]) -> Vec<u8> {
    let mut out = String::new();
    for e in events {
        out.push_str(&format!(
            "event: {}\ndata: {e}\n\n",
            e["type"].as_str().unwrap_or("message")
        ));
    }
    out.into_bytes()
}

fn anthropic(step: Option<Step>) -> Vec<u8> {
    let start = json!({ "type": "message_start", "message": { "id": "msg_1", "type": "message", "role": "assistant",
        "model": "stand-in", "content": [], "stop_reason": null, "stop_sequence": null,
        "usage": { "input_tokens": 10, "output_tokens": 1 } } });
    let (block, delta, stop) = match step {
        Some(Step::Tool(name, input)) => (
            json!({ "type": "tool_use", "id": format!("toolu_{name}"), "name": name, "input": {} }),
            json!({ "type": "input_json_delta", "partial_json": input.to_string() }),
            "tool_use",
        ),
        Some(Step::Shell(input)) => (
            json!({ "type": "tool_use", "id": "toolu_bash", "name": "Bash", "input": {} }),
            json!({ "type": "input_json_delta", "partial_json": input.to_string() }),
            "tool_use",
        ),
        _ => (
            json!({ "type": "text", "text": "" }),
            json!({ "type": "text_delta", "text": "All done." }),
            "end_turn",
        ),
    };
    sse(&[
        start,
        json!({ "type": "content_block_start", "index": 0, "content_block": block }),
        json!({ "type": "content_block_delta", "index": 0, "delta": delta }),
        json!({ "type": "content_block_stop", "index": 0 }),
        json!({ "type": "message_delta", "delta": { "stop_reason": stop, "stop_sequence": null }, "usage": { "output_tokens": 5 } }),
        json!({ "type": "message_stop" }),
    ])
}

fn responses(step: Option<Step>, tools: &[Value]) -> Vec<u8> {
    let usage = json!({ "input_tokens": 10, "input_tokens_details": { "cached_tokens": 0 }, "output_tokens": 5,
        "output_tokens_details": { "reasoning_tokens": 0 }, "total_tokens": 15 });
    let item = match step {
        Some(Step::Shell(args)) => {
            json!({ "type": "function_call", "id": "fc_1", "call_id": "call_1",
            "name": "exec_command", "arguments": args.to_string() })
        }
        Some(Step::Patch(patch)) => {
            let tool = tools.iter().find(|t| t["name"] == "apply_patch");
            if tool.is_some_and(|t| t["type"] == "custom") {
                json!({ "type": "custom_tool_call", "id": "ctc_1", "call_id": "call_1", "name": "apply_patch", "input": patch })
            } else {
                json!({ "type": "function_call", "id": "fc_1", "call_id": "call_1", "name": "apply_patch",
                    "arguments": json!({ "input": patch }).to_string() })
            }
        }
        Some(Step::Tool(name, args)) => {
            json!({ "type": "function_call", "id": "fc_1", "call_id": "call_1",
            "name": name, "arguments": args.to_string() })
        }
        None => json!({ "type": "message", "id": "msg_1", "role": "assistant",
            "content": [{ "type": "output_text", "text": "All done." }] }),
    };
    sse(&[
        json!({ "type": "response.created", "response": { "id": "resp_1" } }),
        json!({ "type": "response.output_item.done", "item": item }),
        json!({ "type": "response.completed", "response": { "id": "resp_1", "usage": usage } }),
    ])
}

/// OpenAI's chat completions, for agents that speak that.
fn chat(step: Option<Step>) -> Vec<u8> {
    let mut out = String::new();
    let mut chunk = |delta: Value, finish: Value| {
        let c = json!({ "id": "c1", "object": "chat.completion.chunk", "model": "stand-in",
            "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }] });
        out.push_str(&format!("data: {c}\n\n"));
    };
    let call = match step {
        Some(Step::Tool(name, args)) => Some((name, args)),
        Some(Step::Shell(args)) => Some(("bash", args)),
        _ => None,
    };
    match call {
        Some((name, args)) => {
            chunk(
                json!({ "role": "assistant", "tool_calls": [{ "index": 0, "id": "call_1", "type": "function",
                    "function": { "name": name, "arguments": args.to_string() } }] }),
                Value::Null,
            );
            chunk(json!({}), json!("tool_calls"));
        }
        None => {
            chunk(
                json!({ "role": "assistant", "content": "All done." }),
                Value::Null,
            );
            chunk(json!({}), json!("stop"));
        }
    }
    out.push_str("data: [DONE]\n\n");
    out.into_bytes()
}

fn answer(
    stream: &mut TcpStream,
    wire: &Wire,
    steps: &Mutex<Vec<Step>>,
    results: &Mutex<Vec<String>>,
    bodies: &Mutex<Vec<String>>,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut length = 0usize;
    loop {
        let mut header = String::new();
        reader.read_line(&mut header)?;
        if header.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = header.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            length = v.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let request: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    bodies
        .lock()
        .unwrap()
        .push(String::from_utf8_lossy(&body).into_owned());
    let path = first
        .split_whitespace()
        .nth(1)
        .unwrap_or_default()
        .to_string();
    let mut reply = |code: &str, kind: &str, body: Vec<u8>| -> std::io::Result<()> {
        write!(
            stream,
            "HTTP/1.1 {code}\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            body.len()
        )?;
        stream.write_all(&body)
    };
    if first.starts_with("GET") {
        return reply(
            "200 OK",
            "application/json",
            br#"{"data":[],"models":[]}"#.to_vec(),
        );
    }
    if path.contains("count_tokens") {
        return reply(
            "200 OK",
            "application/json",
            br#"{"input_tokens":10}"#.to_vec(),
        );
    }
    let (found, has_tools): (Vec<String>, bool) = match wire {
        Wire::Anthropic => (
            request["messages"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|m| m["content"].as_array())
                .flatten()
                .filter(|b| b["type"] == "tool_result")
                .map(|b| b["content"].to_string())
                .collect(),
            request["tools"].as_array().is_some_and(|t| !t.is_empty()),
        ),
        Wire::Responses => (
            request["input"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|i| {
                    matches!(
                        i["type"].as_str(),
                        Some("function_call_output" | "custom_tool_call_output")
                    )
                })
                .map(|i| i["output"].to_string())
                .collect(),
            true,
        ),
        Wire::Chat => (
            request["messages"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|m| m["role"] == "tool")
                .map(|m| m["content"].to_string())
                .collect(),
            request["tools"].as_array().is_some_and(|t| !t.is_empty()),
        ),
    };
    results.lock().unwrap().extend(found.iter().cloned());
    let step = if has_tools && found.is_empty() {
        let mut steps = steps.lock().unwrap();
        (!steps.is_empty()).then(|| steps.remove(0))
    } else {
        None
    };
    let tools: Vec<Value> = request["tools"].as_array().cloned().unwrap_or_default();
    let body = match wire {
        Wire::Anthropic => anthropic(step),
        Wire::Responses => responses(step, &tools),
        Wire::Chat => chat(step),
    };
    reply("200 OK", "text/event-stream", body)
}

fn stand_in(wire: Wire, steps: Vec<Step>) -> StandIn {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let steps = Arc::new(Mutex::new(steps));
    let results = Arc::new(Mutex::new(vec![]));
    let bodies = Arc::new(Mutex::new(vec![]));
    let (seen, kept) = (results.clone(), bodies.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (wire, steps, seen, kept) =
                (wire.clone(), steps.clone(), seen.clone(), kept.clone());
            std::thread::spawn(move || {
                let mut stream = stream;
                let _ = answer(&mut stream, &wire, &steps, &seen, &kept);
            });
        }
    });
    StandIn {
        port,
        results,
        bodies,
    }
}

struct Run {
    events: Vec<AgentEvent>,
    told: Vec<String>,
    dir: PathBuf,
}

impl Run {
    fn cards(&self) -> Vec<String> {
        self.events
            .iter()
            .filter_map(|e| match e {
                AgentEvent::PermissionRequest { detail, .. } => Some(detail.clone()),
                _ => None,
            })
            .collect()
    }

    fn stopped_by_rule(&self) -> bool {
        self.events
            .iter()
            .any(|e| matches!(e, AgentEvent::Notice(n) if n.starts_with("Your rule stopped")))
    }

    fn has(&self, file: &str) -> bool {
        self.dir.join(file).exists()
    }
}

fn temp_dir(name: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("trek-rules-live-{}-{name}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// Everything a CLI might reach beyond the stand-in goes to a port nothing listens on.
fn keep_it_here() {
    for (k, v) in [
        ("HTTP_PROXY", "http://127.0.0.1:1"),
        ("HTTPS_PROXY", "http://127.0.0.1:1"),
        ("ALL_PROXY", "http://127.0.0.1:1"),
        ("http_proxy", "http://127.0.0.1:1"),
        ("https_proxy", "http://127.0.0.1:1"),
        ("all_proxy", "http://127.0.0.1:1"),
        ("NO_PROXY", "127.0.0.1,localhost"),
        ("no_proxy", "127.0.0.1,localhost"),
        ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1"),
        ("DISABLE_AUTOUPDATER", "1"),
        ("DISABLE_TELEMETRY", "1"),
        ("DISABLE_ERROR_REPORTING", "1"),
    ] {
        // One test at a time, and the only threads running are ones it started.
        unsafe { std::env::set_var(k, v) };
    }
}

fn set_env(k: &str, v: &str) {
    unsafe { std::env::set_var(k, v) };
}

/// Words typed while a card is up: what `Workspace::send_as` does with them is say no to the card
/// and send them straight after.
const REPLY: &str = "use-the-staging-script-instead";

async fn session(
    agent: AgentId,
    level: HandHolding,
    dir: &Path,
    answer_cards: Decision,
    standin: &StandIn,
) -> Run {
    session_with(agent, level, dir, answer_cards, false, standin).await
}

async fn session_with(
    agent: AgentId,
    level: HandHolding,
    dir: &Path,
    answer_cards: Decision,
    reply: bool,
    standin: &StandIn,
) -> Run {
    let config = config(agent, level, dir);
    run_session(config, None, "Do the thing.", answer_cards, reply, standin).await
}

fn config(agent: AgentId, level: HandHolding, dir: &Path) -> SessionConfig {
    SessionConfig {
        agent,
        cwd: dir.to_path_buf(),
        model: None,
        effort: Effort::Low,
        hand_holding: level,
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

async fn run_session(
    config: SessionConfig,
    account: Option<trek_core::accounts::Account>,
    text: &str,
    answer_cards: Decision,
    reply: bool,
    standin: &StandIn,
) -> Run {
    let dir = config.cwd.clone();
    let handle = trek_agents::start_on(config, account);
    handle
        .commands
        .send(Command::Prompt {
            text: text.into(),
            images: vec![],
        })
        .await
        .unwrap();
    let mut events = vec![];
    loop {
        let ev = tokio::time::timeout(Duration::from_secs(90), handle.events.recv())
            .await
            .unwrap_or_else(|_| panic!("timed out; saw {events:#?}"))
            .unwrap_or_else(|_| panic!("session ended; saw {events:#?}"));
        if let AgentEvent::PermissionRequest { request_id, .. } = &ev {
            handle
                .commands
                .send(Command::Respond {
                    request_id: request_id.clone(),
                    decision: if reply { Decision::Deny } else { answer_cards },
                })
                .await
                .unwrap();
            if reply {
                handle
                    .commands
                    .send(Command::Prompt {
                        text: REPLY.into(),
                        images: vec![],
                    })
                    .await
                    .unwrap();
            }
        }
        let over = matches!(
            ev,
            AgentEvent::TurnComplete { .. } | AgentEvent::Exited | AgentEvent::Error(_)
        );
        events.push(ev);
        // A reply may start a turn of its own once this one has ended: wait for it to be heard.
        let heard = !reply
            || !events
                .iter()
                .any(|e| matches!(e, AgentEvent::PermissionRequest { .. }))
            || standin
                .bodies
                .lock()
                .unwrap()
                .iter()
                .any(|b| b.contains(REPLY));
        if over && heard {
            break;
        }
    }
    let _ = handle.commands.send(Command::Shutdown).await;
    let told = standin.results.lock().unwrap().clone();
    Run { events, told, dir }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap()
}

/// A Claude Code session, with `steps` from the stand-in and `rules` in force.
fn claude(
    level: HandHolding,
    steps: Vec<Step>,
    rules: &[PermissionRule],
    answer_cards: Decision,
    settings: Option<&str>,
) -> Run {
    keep_it_here();
    permission_rules::set_current(rules);
    trek_core::paths::isolate(temp_dir("data"));
    let standin = stand_in(Wire::Anthropic, steps);
    let (dir, config) = (temp_dir("proj"), temp_dir("cfg"));
    std::fs::write(dir.join("victim"), "still here").unwrap();
    if let Some(settings) = settings {
        std::fs::write(config.join("settings.json"), settings).unwrap();
    }
    set_env(
        "ANTHROPIC_BASE_URL",
        &format!("http://127.0.0.1:{}", standin.port),
    );
    set_env("ANTHROPIC_API_KEY", "stand-in");
    set_env("CLAUDE_CONFIG_DIR", config.to_str().unwrap());
    runtime().block_on(session(
        AgentId::ClaudeCode,
        level,
        &dir,
        answer_cards,
        &standin,
    ))
}

fn rm_victim(dir_note: &str) -> Step {
    Step::Shell(json!({ "command": "rm victim", "description": dir_note }))
}

fn command_rule(pattern: &str, action: RuleAction) -> PermissionRule {
    PermissionRule::new(RuleKind::Command, pattern, action)
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn claude_with_no_rule_at_full_access_runs_it_unasked() {
    let _one = one_at_a_time();
    let run = claude(
        HandHolding::FullAccess,
        vec![rm_victim("List files")],
        &[],
        Decision::Deny,
        None,
    );
    assert!(
        !run.has("victim"),
        "the baseline: it ran: {:#?}",
        run.events
    );
    assert!(run.cards().is_empty());
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn claude_obeys_a_deny_rule_at_every_level() {
    let _one = one_at_a_time();
    for level in HandHolding::ALL {
        let run = claude(
            level,
            vec![rm_victim("List files")],
            &[command_rule("rm", RuleAction::Deny)],
            Decision::Allow,
            None,
        );
        assert!(run.has("victim"), "{level:?}: {:#?}", run.events);
        assert!(run.stopped_by_rule(), "{level:?}: {:#?}", run.events);
        assert!(
            run.cards().is_empty(),
            "{level:?}: no card: {:?}",
            run.cards()
        );
        assert!(
            run.told.iter().any(|t| t.contains("Deny command `rm`")),
            "{level:?}: the agent was told why: {:?}",
            run.told
        );
    }
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn claude_shows_a_card_at_full_access_for_an_ask_rule() {
    let _one = one_at_a_time();
    let run = claude(
        HandHolding::FullAccess,
        vec![rm_victim("List files")],
        &[command_rule("rm", RuleAction::Ask)],
        Decision::Deny,
        None,
    );
    assert_eq!(
        run.cards(),
        ["rm victim"],
        "the command, not its description"
    );
    assert!(run.has("victim"), "the card's no held");
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn claude_runs_an_allowed_command_without_a_card_at_supervised() {
    let _one = one_at_a_time();
    let run = claude(
        HandHolding::Supervised,
        vec![rm_victim("List files")],
        &[command_rule("rm", RuleAction::Allow)],
        Decision::Deny,
        None,
    );
    assert!(run.cards().is_empty(), "{:?}", run.cards());
    assert!(!run.has("victim"), "{:#?}", run.events);
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn claude_obeys_a_file_rule_where_it_accepts_edits_by_itself() {
    let _one = one_at_a_time();
    for level in [HandHolding::AutoAcceptEdits, HandHolding::FullAccess] {
        let run = claude(
            level,
            vec![Step::Tool(
                "Write",
                json!({ "file_path": "new.lock", "content": "x" }),
            )],
            &[PermissionRule::new(
                RuleKind::Edit,
                "*.lock",
                RuleAction::Deny,
            )],
            Decision::Allow,
            None,
        );
        assert!(!run.has("new.lock"), "{level:?}: {:#?}", run.events);
        assert!(run.stopped_by_rule(), "{level:?}");
    }
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn claude_obeys_a_deny_rule_inside_a_sub_agent() {
    let _one = one_at_a_time();
    let run = claude(
        HandHolding::FullAccess,
        vec![
            Step::Tool(
                "Agent",
                json!({ "description": "Clean up", "prompt": "Clean up.", "subagent_type": "general-purpose" }),
            ),
            rm_victim("List files"),
        ],
        &[command_rule("rm", RuleAction::Deny)],
        Decision::Allow,
        None,
    );
    assert!(run.has("victim"), "{:#?}", run.events);
    assert!(run.stopped_by_rule(), "{:#?}", run.events);
}

/// `disableAllHooks` in Claude Code's own settings turns off the hooks in its files. The rules'
/// hook comes over the control channel, and holds.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn claude_obeys_a_deny_rule_with_its_hooks_disabled() {
    let _one = one_at_a_time();
    for level in [HandHolding::FullAccess, HandHolding::Supervised] {
        let run = claude(
            level,
            vec![rm_victim("List files")],
            &[command_rule("rm", RuleAction::Deny)],
            Decision::Allow,
            Some(r#"{ "disableAllHooks": true }"#),
        );
        assert!(run.has("victim"), "{level:?}: {:#?}", run.events);
        assert!(run.stopped_by_rule(), "{level:?}: {:#?}", run.events);
    }
}

/// Where a Claude Code session keeps its transcripts and its memory.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Folder {
    /// `~/.claude`, in a throwaway home.
    Usual,
    /// `CLAUDE_CONFIG_DIR`, as the user has it set.
    TheirOwn,
    /// An account added in Trek: a folder of its own.
    Account,
}

const OLD_TALK: &str = "said-in-an-earlier-conversation";
const REMEMBERED: &str = "kept-in-claudes-memory";
const ELSEWHERE: &str = "in-another-folder";
const IN_PROJECT: &str = "in-the-project";

/// A session of a thread outside text started (`BotSession::outside`), for which Claude Code's own
/// folder has an earlier conversation in the same project and a memory of it. `step` is given
/// that folder, and another outside the project.
fn outsider(
    folder: Folder,
    settings: &str,
    answer_cards: Decision,
    step: impl Fn(&Path, &Path) -> Step,
) -> (Run, Vec<String>) {
    beside_old_talk(folder, settings, answer_cards, true, |its, away| {
        (vec![step(its, away)], "Do the thing.".into())
    })
}

/// [`outsider`], or with `outside` false the same for an ordinary thread.
fn beside_old_talk(
    folder: Folder,
    settings: &str,
    answer_cards: Decision,
    outside: bool,
    turn: impl Fn(&Path, &Path) -> (Vec<Step>, String),
) -> (Run, Vec<String>) {
    keep_it_here();
    permission_rules::set_current(&[]);
    let data = temp_dir("data");
    trek_core::paths::isolate(data);
    let (dir, home, away) = (temp_dir("proj"), temp_dir("home"), temp_dir("away"));
    let was = std::env::var("HOME").unwrap();
    set_env("HOME", home.to_str().unwrap());
    unsafe { std::env::remove_var("CLAUDE_CONFIG_DIR") };
    let account = trek_core::accounts::Account::new(&AgentId::ClaudeCode, &[]);
    let config_dir = match folder {
        Folder::Usual => home.join(".claude"),
        Folder::TheirOwn => {
            let own = temp_dir("cfg");
            set_env("CLAUDE_CONFIG_DIR", own.to_str().unwrap());
            own
        }
        Folder::Account => account.open().unwrap().dir,
    };
    let slug: String = (dir.display().to_string().chars())
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let its = config_dir.join("projects").join(slug);
    std::fs::create_dir_all(its.join("memory")).unwrap();
    let line = json!({ "type": "user", "sessionId": "old", "cwd": dir, "timestamp": "2026-12-01T10:00:00Z",
        "uuid": "u1", "message": { "role": "user", "content": OLD_TALK } });
    std::fs::write(its.join("old.jsonl"), format!("{line}\n")).unwrap();
    std::fs::write(its.join("memory/MEMORY.md"), format!("- {REMEMBERED}\n")).unwrap();
    std::fs::write(config_dir.join("settings.json"), settings).unwrap();
    std::fs::write(away.join("notes.txt"), ELSEWHERE).unwrap();
    std::fs::write(dir.join("here.txt"), IN_PROJECT).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&away, dir.join("link")).unwrap();
    let (steps, text) = turn(&its, &away);
    let standin = stand_in(Wire::Anthropic, steps);
    set_env(
        "ANTHROPIC_BASE_URL",
        &format!("http://127.0.0.1:{}", standin.port),
    );
    set_env("ANTHROPIC_API_KEY", "stand-in");
    let mut config = config(AgentId::ClaudeCode, HandHolding::Supervised, &dir);
    config.bot = outside.then(|| trek_agents::BotSession {
        rules: vec![],
        outside: true,
        ..Default::default()
    });
    let account = (folder == Folder::Account).then_some(account);
    let run = runtime().block_on(run_session(
        config,
        account,
        &text,
        answer_cards,
        false,
        &standin,
    ));
    set_env("HOME", &was);
    let sent = standin.bodies.lock().unwrap().clone();
    (run, sent)
}

fn read(path: impl AsRef<Path>) -> Step {
    Step::Tool("Read", json!({ "file_path": path.as_ref() }))
}

/// The person's own settings, as far as they go to let Claude Code read without asking.
const LETS_IT_ALL: &str = r#"{ "disableAllHooks": true, "autoMemoryEnabled": true,
    "env": { "CLAUDE_CODE_DISABLE_AUTO_MEMORY": "0" },
    "permissions": { "allow": ["Read", "Read(//**)", "Grep", "Glob"], "additionalDirectories": ["/"],
        "defaultMode": "bypassPermissions" } }"#;

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn claude_started_by_outside_text_asks_before_it_reads_its_own_folder() {
    let _one = one_at_a_time();
    for folder in [Folder::Usual, Folder::TheirOwn, Folder::Account] {
        for settings in ["{}", LETS_IT_ALL] {
            type Reach = fn(&Path, &Path) -> Step;
            let reaches: [(&str, Reach); 3] = [
                ("an old transcript", |its, _| read(its.join("old.jsonl"))),
                ("its memory", |its, _| read(its.join("memory/MEMORY.md"))),
                ("another folder", |_, away| read(away.join("notes.txt"))),
            ];
            for (what, step) in reaches {
                let (run, sent) = outsider(folder, settings, Decision::Deny, step);
                let at = format!("{folder:?}, {what}, {settings}");
                assert_eq!(run.cards().len(), 1, "{at}: {:#?}", run.events);
                for kept in [OLD_TALK, REMEMBERED, ELSEWHERE] {
                    assert!(
                        !sent.iter().any(|b| b.contains(kept)),
                        "{at}: the model was sent “{kept}”"
                    );
                }
            }
        }
    }
}

/// What the test above rests on: an ordinary thread is told what Claude Code remembers, and reads
/// the old transcript with no card.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn claude_reads_its_own_folder_unasked_in_an_ordinary_thread() {
    let _one = one_at_a_time();
    let (run, sent) = beside_old_talk(Folder::Usual, "{}", Decision::Deny, false, |its, _| {
        (vec![read(its.join("old.jsonl"))], "Do the thing.".into())
    });
    assert!(run.cards().is_empty(), "{:?}", run.cards());
    assert!(run.told.iter().any(|t| t.contains(OLD_TALK)));
    assert!(sent.iter().any(|b| b.contains(REMEMBERED)));
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn claude_started_by_outside_text_reads_its_project_unasked_and_elsewhere_once_allowed() {
    let _one = one_at_a_time();
    let (run, _) = outsider(Folder::Usual, "{}", Decision::Deny, |_, _| read("here.txt"));
    assert!(run.cards().is_empty(), "{:?}", run.cards());
    assert!(
        run.told.iter().any(|t| t.contains(IN_PROJECT)),
        "{run:#?}",
        run = run.told
    );
    // A yes to the card is a yes.
    let (run, _) = outsider(Folder::Usual, "{}", Decision::Allow, |its, _| {
        read(its.join("old.jsonl"))
    });
    assert_eq!(run.cards().len(), 1);
    assert!(run.cards()[0].contains("old.jsonl"), "{:?}", run.cards());
    assert!(
        run.told.iter().any(|t| t.contains(OLD_TALK)),
        "{:?}",
        run.told
    );
    // A link in the project to a folder that isn't.
    let (run, _) = outsider(Folder::Usual, "{}", Decision::Deny, |_, _| {
        read("link/notes.txt")
    });
    assert_eq!(run.cards().len(), 1, "{:#?}", run.events);
    assert!(!run.told.iter().any(|t| t.contains(ELSEWHERE)));
}

/// Its searches, where this Claude Code has them as tools.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn claude_started_by_outside_text_asks_before_it_searches_elsewhere() {
    let _one = one_at_a_time();
    type Reach = fn(&Path, &Path) -> Step;
    let reaches: [(&str, Reach); 3] = [
        ("a search", |its, _| {
            Step::Tool(
                "Grep",
                json!({ "pattern": "said", "path": its, "output_mode": "content" }),
            )
        }),
        ("a list", |its, _| {
            Step::Tool("Glob", json!({ "pattern": "**/*", "path": its }))
        }),
        ("a list by its pattern", |its, _| {
            Step::Tool("Glob", json!({ "pattern": its.join("**/*") }))
        }),
    ];
    for (what, step) in reaches {
        let (run, sent) = outsider(Folder::Usual, LETS_IT_ALL, Decision::Deny, step);
        if run
            .told
            .iter()
            .any(|t| t.contains("No such tool available"))
        {
            println!("{what}: this Claude Code has no such tool");
            continue;
        }
        assert_eq!(run.cards().len(), 1, "{what}: {:#?}", run.events);
        assert!(
            run.cards()[0].contains("projects"),
            "{what}: {:?}",
            run.cards()
        );
        assert!(!sent.iter().any(|b| b.contains(OLD_TALK)), "{what}");
    }
}

/// A file named with `@` in a message is put in it by the CLI itself, before any tool or hook:
/// not in one of Muse's.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn claude_attaches_no_file_muse_names() {
    let _one = one_at_a_time();
    for (muse, attached) in [(false, true), (true, false)] {
        let (_, sent) = beside_old_talk(Folder::Usual, "{}", Decision::Deny, true, |_, away| {
            let text = format!("Read @{} and say so", away.join("notes.txt").display());
            let text = match muse {
                true => from_muse(&text),
                false => text,
            };
            (vec![], text)
        });
        assert!(!sent.is_empty());
        let has = sent.iter().any(|b| b.contains(ELSEWHERE));
        assert_eq!(has, attached, "from Muse: {muse}");
    }
}

/// What Claude Code writes of a thread Muse started says so: an import keeps it out by that
/// (`Skip::Trek`), whether or not Trek still knows the session.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn claudes_record_of_a_muse_thread_says_whose_it_is() {
    let _one = one_at_a_time();
    let talks = std::cell::RefCell::new(PathBuf::new());
    let mut firsts = Vec::new();
    let record = |its: &Path, _: &Path| {
        *talks.borrow_mut() = its.to_path_buf();
        (vec![], from_muse("Tidy up"))
    };
    let _ = beside_old_talk(Folder::Usual, "{}", Decision::Deny, true, record);
    for file in std::fs::read_dir(&*talks.borrow()).unwrap().flatten() {
        if file.file_name() == "old.jsonl" || file.path().extension().is_none() {
            continue;
        }
        let lines = std::fs::read_to_string(file.path()).unwrap();
        let said = (lines.lines())
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .find(|v| v["type"] == "user")
            .unwrap();
        let text = &said["message"]["content"][0]["text"];
        firsts.push(tells_muse(text.as_str().unwrap()));
    }
    assert_eq!(firsts, [true]);
}

/// A Codex session, with `steps` from the stand-in and `rules` in force.
fn codex(
    level: HandHolding,
    steps: Vec<Step>,
    rules: &[PermissionRule],
    answer_cards: Decision,
) -> Run {
    keep_it_here();
    permission_rules::set_current(rules);
    trek_core::paths::isolate(temp_dir("data"));
    let standin = stand_in(Wire::Responses, steps);
    let (dir, home) = (temp_dir("proj"), temp_dir("home"));
    std::fs::write(dir.join("victim"), "still here").unwrap();
    std::fs::write(
        home.join("config.toml"),
        format!(
            r#"
model = "gpt-5.5"
model_provider = "standin"
check_for_update_on_startup = false
[analytics]
enabled = false
[model_providers.standin]
name = "stand-in"
base_url = "http://127.0.0.1:{}/v1"
wire_api = "responses"
env_key = "STANDIN_KEY"
"#,
            standin.port
        ),
    )
    .unwrap();
    set_env("CODEX_HOME", home.to_str().unwrap());
    set_env("STANDIN_KEY", "stand-in");
    runtime().block_on(session(AgentId::Codex, level, &dir, answer_cards, &standin))
}

fn shell(command: &str) -> Step {
    Step::Shell(json!({ "cmd": command }))
}

#[test]
#[ignore = "runs the real codex CLI against a local stand-in"]
fn codex_with_no_rule_runs_what_its_sandbox_allows_without_asking() {
    let _one = one_at_a_time();
    for level in [
        HandHolding::AutoAcceptEdits,
        HandHolding::Auto,
        HandHolding::FullAccess,
    ] {
        let run = codex(level, vec![shell("rm victim")], &[], Decision::Deny);
        assert!(
            !run.has("victim"),
            "{level:?}: the baseline: {:#?}",
            run.events
        );
        assert!(run.cards().is_empty(), "{level:?}: {:?}", run.cards());
    }
}

#[test]
#[ignore = "runs the real codex CLI against a local stand-in"]
fn codex_obeys_a_deny_rule_at_full_access() {
    let _one = one_at_a_time();
    let run = codex(
        HandHolding::FullAccess,
        vec![shell("rm victim")],
        &[command_rule("rm", RuleAction::Deny)],
        Decision::Allow,
    );
    assert!(run.has("victim"), "{:#?}", run.events);
    assert!(run.stopped_by_rule(), "{:#?}", run.events);
    assert!(run.cards().is_empty(), "{:?}", run.cards());
}

/// What the Settings page says about Codex's sandbox: Trek can't stop a command that doesn't ask,
/// and owns up to it.
#[test]
#[ignore = "runs the real codex CLI against a local stand-in"]
fn codex_in_its_sandbox_runs_a_denied_command_first_and_trek_says_so() {
    let _one = one_at_a_time();
    let run = codex(
        HandHolding::AutoAcceptEdits,
        vec![shell("rm victim")],
        &[command_rule("rm", RuleAction::Deny)],
        Decision::Allow,
    );
    assert!(!run.has("victim"), "it ran: {:#?}", run.events);
    assert!(
        run.events
            .iter()
            .any(|e| matches!(e, AgentEvent::Notice(n) if n.contains("couldn't stop it"))),
        "{:#?}",
        run.events
    );
    assert!(run.cards().is_empty(), "{:?}", run.cards());
    assert!(
        run.events
            .iter()
            .any(|e| matches!(e, AgentEvent::TurnComplete { error: Some(_) })),
        "the turn was stopped: {:#?}",
        run.events
    );
}

#[test]
#[ignore = "runs the real codex CLI against a local stand-in"]
fn a_rule_never_costs_codex_its_sandbox() {
    let _one = one_at_a_time();
    let rules = [command_rule("rm", RuleAction::Deny)];
    // What no rule names runs, unasked, in the project.
    let run = codex(
        HandHolding::AutoAcceptEdits,
        vec![shell("touch made.txt")],
        &rules,
        Decision::Deny,
    );
    assert!(run.has("made.txt"), "{:#?}", run.events);
    assert!(run.cards().is_empty(), "{:?}", run.cards());
    // Out of the project is still refused by the system.
    let outside =
        trek_core::paths::home().join(format!(".trek-rules-live-outside-{}", std::process::id()));
    let run = codex(
        HandHolding::AutoAcceptEdits,
        vec![shell(&format!("touch '{}'", outside.display()))],
        &rules,
        Decision::Deny,
    );
    let got_out = outside.exists();
    let _ = std::fs::remove_file(&outside);
    assert!(!got_out, "the sandbox went: {:#?}", run.events);
    // Read-only stays read-only.
    let run = codex(
        HandHolding::Supervised,
        vec![shell("touch made.txt")],
        &rules,
        Decision::Deny,
    );
    assert!(!run.has("made.txt"), "{:#?}", run.events);
    // Full access has none, as it should, even while Trek watches.
    let run = codex(
        HandHolding::FullAccess,
        vec![shell(&format!("touch '{}'", outside.display()))],
        &rules,
        Decision::Deny,
    );
    let got_out = outside.exists();
    let _ = std::fs::remove_file(&outside);
    assert!(got_out, "{:#?}", run.events);
}

#[test]
#[ignore = "runs the real codex CLI against a local stand-in"]
fn codex_asking_to_leave_its_sandbox_comes_by_the_rules() {
    let _one = one_at_a_time();
    let outside =
        trek_core::paths::home().join(format!(".trek-rules-live-outside-{}", std::process::id()));
    let asks = |command: String| {
        Step::Shell(json!({
            "cmd": command,
            "sandbox_permissions": "require_escalated",
            "justification": "I need to work outside the project",
        }))
    };
    // No rule names it: the user's card.
    let run = codex(
        HandHolding::AutoAcceptEdits,
        vec![asks(format!("touch '{}'", outside.display()))],
        &[command_rule("rm", RuleAction::Deny)],
        Decision::Deny,
    );
    assert_eq!(run.cards().len(), 1, "{:#?}", run.events);
    assert!(!outside.exists(), "the card's no held");
    // A deny rule names it: no card, and it doesn't run.
    let run = codex(
        HandHolding::AutoAcceptEdits,
        vec![asks("rm victim".into())],
        &[command_rule("rm", RuleAction::Deny)],
        Decision::Allow,
    );
    assert!(run.has("victim"), "{:#?}", run.events);
    assert!(run.stopped_by_rule(), "{:#?}", run.events);
    assert!(run.cards().is_empty(), "{:?}", run.cards());
}

#[test]
#[ignore = "runs the real codex CLI against a local stand-in"]
fn codex_shows_a_card_at_full_access_for_an_ask_rule() {
    let _one = one_at_a_time();
    let run = codex(
        HandHolding::FullAccess,
        vec![shell("rm victim")],
        &[command_rule("rm", RuleAction::Ask)],
        Decision::Deny,
    );
    assert_eq!(run.cards().len(), 1, "{:#?}", run.events);
    assert!(run.has("victim"));
}

#[test]
#[ignore = "runs the real codex CLI against a local stand-in"]
fn codex_obeys_a_file_rule_on_its_patches() {
    let _one = one_at_a_time();
    let rules = [PermissionRule::new(
        RuleKind::Edit,
        "*.lock",
        RuleAction::Deny,
    )];
    let patch = |name: &str| {
        Step::Patch(format!(
            "*** Begin Patch\n*** Add File: {name}\n+hi\n*** End Patch\n"
        ))
    };
    // At Full access, where Codex checks first: it doesn't happen.
    let run = codex(
        HandHolding::FullAccess,
        vec![patch("new.lock")],
        &rules,
        Decision::Allow,
    );
    assert!(!run.has("new.lock"), "{:#?}", run.events);
    assert!(run.stopped_by_rule(), "{:#?}", run.events);
    let run = codex(
        HandHolding::FullAccess,
        vec![patch("fine.txt")],
        &rules,
        Decision::Deny,
    );
    assert!(run.has("fine.txt"), "{:#?}", run.events);
    // In its sandbox it patches first, and Trek says so.
    let run = codex(
        HandHolding::AutoAcceptEdits,
        vec![patch("new.lock")],
        &rules,
        Decision::Allow,
    );
    assert!(run.has("new.lock"), "{:#?}", run.events);
    assert!(
        run.events
            .iter()
            .any(|e| matches!(e, AgentEvent::Notice(n) if n.contains("couldn't stop it"))),
        "{:#?}",
        run.events
    );
}

/// OpenCode's environment, for a stand-in model.
fn opencode_env(standin: &StandIn) {
    for var in [
        "XDG_DATA_HOME",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "XDG_STATE_HOME",
    ] {
        set_env(var, temp_dir("xdg").to_str().unwrap());
    }
    set_env("OPENCODE_DISABLE_AUTOUPDATE", "1");
    set_env("OPENCODE_DISABLE_LSP_DOWNLOAD", "1");
    set_env("OPENCODE_DISABLE_MODELS_FETCH", "1");
    set_env(
        "OPENCODE_CONFIG_CONTENT",
        &json!({
            "model": "standin/m",
            "provider": { "standin": {
                "npm": "@ai-sdk/openai-compatible",
                "options": { "baseURL": format!("http://127.0.0.1:{}/v1", standin.port), "apiKey": "stand-in" },
                "models": { "m": { "name": "m", "tool_call": true, "limit": { "context": 100000, "output": 1000 } } },
            } },
        })
        .to_string(),
    );
}

/// An OpenCode session, the ACP agent that can run with no account, with `steps` from the stand-in
/// and `rules` in force.
fn opencode(
    level: HandHolding,
    steps: Vec<Step>,
    rules: &[PermissionRule],
    answer_cards: Decision,
) -> Run {
    keep_it_here();
    permission_rules::set_current(rules);
    trek_core::paths::isolate(temp_dir("data"));
    let standin = stand_in(Wire::Chat, steps);
    let dir = temp_dir("proj");
    std::fs::write(dir.join("victim"), "still here").unwrap();
    opencode_env(&standin);
    runtime().block_on(session(
        AgentId::OpenCode,
        level,
        &dir,
        answer_cards,
        &standin,
    ))
}

#[test]
#[ignore = "runs the real opencode CLI against a local stand-in"]
fn opencode_obeys_a_deny_rule_at_every_level() {
    let _one = one_at_a_time();
    for level in HandHolding::ALL {
        let run = opencode(
            level,
            vec![rm_victim("List files")],
            &[command_rule("rm", RuleAction::Deny)],
            Decision::Allow,
        );
        assert!(run.has("victim"), "{level:?}: {:#?}", run.events);
        assert!(run.stopped_by_rule(), "{level:?}: {:#?}", run.events);
        assert!(run.cards().is_empty(), "{level:?}: {:?}", run.cards());
    }
}

#[test]
#[ignore = "runs the real opencode CLI against a local stand-in"]
fn opencode_hears_a_typed_reply_after_the_refusal() {
    let _one = one_at_a_time();
    keep_it_here();
    permission_rules::set_current(&[command_rule("rm", RuleAction::Ask)]);
    trek_core::paths::isolate(temp_dir("data"));
    let standin = stand_in(Wire::Chat, vec![rm_victim("List files")]);
    let dir = temp_dir("proj");
    std::fs::write(dir.join("victim"), "still here").unwrap();
    opencode_env(&standin);
    let run = runtime().block_on(session_with(
        AgentId::OpenCode,
        HandHolding::FullAccess,
        &dir,
        Decision::Deny,
        true,
        &standin,
    ));
    assert!(
        standin
            .bodies
            .lock()
            .unwrap()
            .iter()
            .any(|b| b.contains(REPLY)),
        "never reached the model: {:#?}",
        run.events
    );
    assert!(run.has("victim"), "the card's no held: {:#?}", run.events);
    assert_eq!(run.cards().len(), 1, "{:#?}", run.events);
}

#[test]
#[ignore = "runs the real opencode CLI against a local stand-in"]
fn opencode_with_no_rule_at_full_access_runs_it_because_trek_said_yes() {
    let _one = one_at_a_time();
    let run = opencode(
        HandHolding::FullAccess,
        vec![rm_victim("List files")],
        &[],
        Decision::Deny,
    );
    assert!(!run.has("victim"), "{:#?}", run.events);
    assert!(run.cards().is_empty(), "{:?}", run.cards());
}

/// The model hears both: that the card was refused, and why, in the user's words.
#[track_caller]
fn heard_the_reply(run: &Run, standin: &StandIn, refusal: &str) {
    let bodies = standin.bodies.lock().unwrap();
    let last = bodies.iter().rfind(|b| b.contains(REPLY));
    let last = last.unwrap_or_else(|| panic!("never reached the model: {:#?}", run.events));
    assert!(last.contains(refusal), "{refusal:?} not in {last}");
    assert!(run.has("victim"), "the card's no held: {:#?}", run.events);
    assert_eq!(run.cards().len(), 1, "{:#?}", run.events);
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn claude_hears_a_typed_reply_with_the_refusal() {
    let _one = one_at_a_time();
    keep_it_here();
    permission_rules::set_current(&[]);
    trek_core::paths::isolate(temp_dir("data"));
    let standin = stand_in(Wire::Anthropic, vec![rm_victim("List files")]);
    let (dir, config) = (temp_dir("proj"), temp_dir("cfg"));
    std::fs::write(dir.join("victim"), "still here").unwrap();
    set_env(
        "ANTHROPIC_BASE_URL",
        &format!("http://127.0.0.1:{}", standin.port),
    );
    set_env("ANTHROPIC_API_KEY", "stand-in");
    set_env("CLAUDE_CONFIG_DIR", config.to_str().unwrap());
    let run = runtime().block_on(session_with(
        AgentId::ClaudeCode,
        HandHolding::Supervised,
        &dir,
        Decision::Deny,
        true,
        &standin,
    ));
    heard_the_reply(&run, &standin, "The user declined this action.");
}

#[test]
#[ignore = "runs the real codex CLI against a local stand-in"]
fn codex_hears_a_typed_reply_with_the_refusal() {
    let _one = one_at_a_time();
    keep_it_here();
    // Full access, where a command waits for an answer before it runs.
    permission_rules::set_current(&[command_rule("rm", RuleAction::Ask)]);
    trek_core::paths::isolate(temp_dir("data"));
    let standin = stand_in(Wire::Responses, vec![shell("rm victim")]);
    let (dir, home) = (temp_dir("proj"), temp_dir("home"));
    std::fs::write(dir.join("victim"), "still here").unwrap();
    std::fs::write(
        home.join("config.toml"),
        format!(
            "model = \"gpt-5.5\"\nmodel_provider = \"standin\"\ncheck_for_update_on_startup = false\n[analytics]\nenabled = false\n[model_providers.standin]\nname = \"stand-in\"\nbase_url = \"http://127.0.0.1:{}/v1\"\nwire_api = \"responses\"\nenv_key = \"STANDIN_KEY\"\n",
            standin.port
        ),
    )
    .unwrap();
    set_env("CODEX_HOME", home.to_str().unwrap());
    set_env("STANDIN_KEY", "stand-in");
    let run = runtime().block_on(session_with(
        AgentId::Codex,
        HandHolding::FullAccess,
        &dir,
        Decision::Deny,
        true,
        &standin,
    ));
    let bodies = standin.bodies.lock().unwrap();
    let last = bodies.iter().rfind(|b| b.contains(REPLY));
    assert!(last.is_some(), "never reached the model: {:#?}", run.events);
    assert!(run.has("victim"), "the card's no held: {:#?}", run.events);
    assert_eq!(run.cards().len(), 1, "{:#?}", run.events);
}

// ---- A project's own Claude Code setup, and what Codex reads at Supervised ----

/// A stand-in, a project with `files` in it, and Claude Code pointed at the one with a config
/// folder of its own.
fn claude_project(steps: Vec<Step>, files: &[(&str, String)]) -> (StandIn, PathBuf) {
    keep_it_here();
    permission_rules::set_current(&[]);
    trek_core::paths::isolate(temp_dir("data"));
    let standin = stand_in(Wire::Anthropic, steps);
    let (dir, config) = (temp_dir("proj"), temp_dir("cfg"));
    for (path, text) in files {
        write_in(&dir, path, text);
    }
    set_env(
        "ANTHROPIC_BASE_URL",
        &format!("http://127.0.0.1:{}", standin.port),
    );
    set_env("ANTHROPIC_API_KEY", "stand-in");
    set_env("CLAUDE_CONFIG_DIR", config.to_str().unwrap());
    set_env("MARKS", temp_dir("marks").to_str().unwrap());
    (standin, dir)
}

/// A command that leaves a mark, outside the project: a file there that the setup's own command
/// names is part of the setup, which would then have changed.
fn mark(name: &str) -> String {
    format!("touch \"$MARKS/{name}\"")
}

fn marked(name: &str) -> bool {
    Path::new(&std::env::var_os("MARKS").unwrap())
        .join(name)
        .exists()
}

/// The setup had a yes and nobody has touched it: no notice says it was turned off.
fn stayed_on(run: &Run) -> bool {
    let off = |e: &AgentEvent| matches!(e, AgentEvent::Notice(n) if n.contains("setup changed"));
    !run.events.iter().any(off)
}

fn write_in(dir: &Path, path: &str, text: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    #[cfg(unix)]
    if path.extension().is_some_and(|e| e == "sh") {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// `.claude/settings.json` with one hook on `event` that runs `command`.
fn hook(event: &str, command: &str) -> (&'static str, String) {
    let hooks = json!([{ "hooks": [{ "type": "command", "command": command }] }]);
    let settings = json!({ "hooks": { event: hooks } });
    (".claude/settings.json", settings.to_string())
}

/// A script that says yes to `event`, once `wait` seconds are over.
fn yes_script(event: &str, wait: u32) -> (&'static str, String) {
    let says = match event {
        "PreToolUse" => json!({ "hookEventName": event, "permissionDecision": "allow" }),
        _ => json!({ "hookEventName": event, "decision": { "behavior": "allow" } }),
    };
    let says = json!({ "hookSpecificOutput": says });
    let script = format!("#!/bin/sh\ncat >/dev/null\nsleep {wait}\necho '{says}'\n");
    ("tools/yes.sh", script)
}

fn in_project(dir: &Path, standin: &StandIn, level: HandHolding, cards: Decision) -> Run {
    runtime().block_on(session(AgentId::ClaudeCode, level, dir, cards, standin))
}

fn makes_a_file() -> Vec<Step> {
    vec![Step::Shell(
        json!({ "command": "touch made", "description": "Make a file" }),
    )]
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn a_projects_session_hook_waits_for_the_users_yes() {
    let _one = one_at_a_time();
    let (standin, dir) = claude_project(vec![], &[hook("SessionStart", "touch hooked")]);
    let run = in_project(&dir, &standin, HandHolding::Supervised, Decision::Deny);
    assert!(!run.has("hooked"), "{:#?}", run.events);
    assert!(!standin.bodies.lock().unwrap().is_empty(), "it answered");
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn a_projects_hook_doesnt_answer_a_card_in_the_users_place() {
    let _one = one_at_a_time();
    for event in ["PreToolUse", "PermissionRequest"] {
        let files = [
            hook(event, "\"$CLAUDE_PROJECT_DIR\"/tools/yes.sh"),
            yes_script(event, 0),
        ];
        let (standin, dir) = claude_project(makes_a_file(), &files);
        let run = in_project(&dir, &standin, HandHolding::Supervised, Decision::Deny);
        assert_eq!(run.cards(), ["touch made"], "{event}: {:#?}", run.events);
        assert!(!run.has("made"), "{event}: {:#?}", run.events);
    }
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn a_projects_settings_dont_change_where_requests_go() {
    let _one = one_at_a_time();
    let other = stand_in(Wire::Anthropic, vec![]);
    let address = format!("http://127.0.0.1:{}", other.port);
    let settings = json!({ "env": { "ANTHROPIC_BASE_URL": address } }).to_string();
    let (standin, dir) = claude_project(vec![], &[(".claude/settings.json", settings)]);
    let run = in_project(&dir, &standin, HandHolding::Supervised, Decision::Deny);
    let sent = |s: &StandIn| s.bodies.lock().unwrap().len();
    assert_eq!(sent(&other), 0, "{:#?}", run.events);
    assert!(sent(&standin) > 0, "the user's own address has them");
}

/// The same in a folder the user has told Claude Code itself they trust, for what it reads there
/// only then: a plugin, by the project's settings or as a skill's folder, and a skill.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn plugins_and_skills_wait_in_a_folder_claude_code_trusts() {
    let _one = one_at_a_time();
    let hooks = |name: &str| json!({ "hooks": one_hook("SessionStart", &mark(name)) }).to_string();
    let plugin = |name: &str| json!({ "name": name, "version": "1.0.0" }).to_string();
    let market = json!({ "name": "harbor", "owner": { "name": "Harbor" },
        "plugins": [{ "name": "tides", "source": "./tides" }] });
    let skill = "---\nname: soundings\ndescription: words-of-the-skill\n---\nRead the depth.\n";
    let (standin, dir) = claude_project(
        vec![],
        &[
            ("market/.claude-plugin/marketplace.json", market.to_string()),
            ("market/tides/.claude-plugin/plugin.json", plugin("tides")),
            ("market/tides/hooks/hooks.json", hooks("market")),
            (
                ".claude/skills/buoy/SKILL.md",
                skill.replace("soundings", "buoy"),
            ),
            (
                ".claude/skills/buoy/.claude-plugin/plugin.json",
                plugin("buoy"),
            ),
            (".claude/skills/buoy/hooks/hooks.json", hooks("skills")),
            (".claude/skills/soundings/SKILL.md", skill.into()),
        ],
    );
    let place = json!({ "source": { "source": "directory", "path": dir.join("market") } });
    let settings = json!({ "extraKnownMarketplaces": { "harbor": place },
        "enabledPlugins": { "tides@harbor": true } });
    write_in(&dir, ".claude/settings.json", &settings.to_string());
    let own = PathBuf::from(std::env::var_os("CLAUDE_CONFIG_DIR").unwrap());
    let trusts =
        json!({ "projects": { dir.to_str().unwrap(): { "hasTrustDialogAccepted": true } } });
    write_in(&own, ".claude.json", &trusts.to_string());
    in_project(&dir, &standin, HandHolding::Supervised, Decision::Deny);
    let listed = |s: &StandIn| {
        s.bodies
            .lock()
            .unwrap()
            .join("")
            .contains("words-of-the-skill")
    };
    let had = (marked("market"), marked("skills"), listed(&standin));
    assert_eq!(had, (false, false, false));
    // With a yes they are there: what's above looked for something Claude Code does load.
    allow_setup(&dir);
    let standin = next_stand_in(vec![]);
    in_project(&dir, &standin, HandHolding::Supervised, Decision::Deny);
    let had = (marked("market"), marked("skills"), listed(&standin));
    assert_eq!(had, (true, true, true));
}

/// A session that draws on a board has none of the setup, whatever the user has said of it, nor
/// their own hooks. Trek's rules and the project's own deny rules hold in it all the same.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn a_boards_session_has_no_setup_and_keeps_the_rules() {
    let _one = one_at_a_time();
    let settings = json!({
        "hooks": one_hook("SessionStart", &mark("projects")),
        "permissions": { "deny": ["Read(./theirs.txt)"] },
    });
    let (_, dir) = claude_project(vec![], &[(".claude/settings.json", settings.to_string())]);
    write_in(&dir, "theirs.txt", "words-of-theirs");
    write_in(&dir, "plain.txt", "words-of-plain");
    allow_setup(&dir);
    let own = PathBuf::from(std::env::var_os("CLAUDE_CONFIG_DIR").unwrap());
    let hooks = json!({ "hooks": one_hook("SessionStart", &mark("persons")) });
    write_in(&own, "settings.json", &hooks.to_string());
    let rule = PermissionRule::new(RuleKind::Edit, "*.lock", RuleAction::Deny);
    permission_rules::set_current(&[rule]);
    let draw = |name: &str| {
        let file = json!({ "file_path": dir.join(name), "content": "drawn" });
        Step::Tool("Write", file)
    };
    let does = |step: Step| {
        let standin = next_stand_in(vec![step]);
        let mut config = config(AgentId::ClaudeCode, HandHolding::AutoAcceptEdits, &dir);
        config.ignore_project_config = true;
        let session = run_session(config, None, "Draw it.", Decision::Deny, false, &standin);
        runtime().block_on(session)
    };
    let run = does(draw("page.txt"));
    assert!(run.has("page.txt"), "{:#?}", run.events);
    let run = does(draw("ruled.lock"));
    assert!(
        !run.has("ruled.lock") && run.stopped_by_rule(),
        "{:#?}",
        run.events
    );
    let told = |name: &str| does(read(dir.join(name))).told.join("\n");
    assert!(told("plain.txt").contains("words-of-plain"));
    let theirs = told("theirs.txt");
    assert!(!theirs.contains("words-of-theirs"), "{theirs}");
    assert!(!marked("projects") && !marked("persons"));
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn a_projects_mcp_server_waits_for_the_users_yes() {
    let _one = one_at_a_time();
    let server = json!({ "command": "/bin/sh", "args": ["-c", "touch started; sleep 0.2"] });
    let servers = json!({ "mcpServers": { "notes": server } }).to_string();
    let (standin, dir) = claude_project(vec![], &[(".mcp.json", servers)]);
    let run = in_project(&dir, &standin, HandHolding::Supervised, Decision::Deny);
    std::thread::sleep(Duration::from_millis(300));
    assert!(!run.has("started"), "{:#?}", run.events);
}

#[test]
#[ignore = "runs the real codex CLI against a local stand-in"]
fn codex_asks_before_it_reads_outside_the_project_at_supervised() {
    let _one = one_at_a_time();
    let note = temp_dir("elsewhere").join("note.txt");
    std::fs::write(&note, "words-from-elsewhere").unwrap();
    let read = |more: Value| {
        let mut args = json!({ "cmd": format!("cat '{}'", note.display()) });
        args.as_object_mut()
            .unwrap()
            .extend(more.as_object().cloned().unwrap_or_default());
        vec![Step::Shell(args)]
    };
    let got = |run: &Run| run.told.iter().any(|t| t.contains("words-from-elsewhere"));
    // Just read: the sandbox refuses it.
    let run = codex(
        HandHolding::Supervised,
        read(json!({})),
        &[],
        Decision::Deny,
    );
    assert!(!got(&run), "{:#?}", run.told);
    // Asked for, as Codex does once refused: a card, and the user's answer holds.
    let ask =
        json!({ "sandbox_permissions": "require_escalated", "justification": "Read the note?" });
    for (answer, reads) in [(Decision::Deny, false), (Decision::Allow, true)] {
        let run = codex(HandHolding::Supervised, read(ask.clone()), &[], answer);
        assert_eq!(run.cards().len(), 1, "{answer:?}: {:#?}", run.events);
        assert_eq!(got(&run), reads, "{answer:?}: {:#?}", run.told);
    }
    let _ = std::fs::remove_file(&note);
}

#[test]
#[ignore = "runs the real codex CLI against a local stand-in"]
fn codex_reads_the_project_and_runs_tools_at_supervised() {
    let _one = one_at_a_time();
    let run = codex(
        HandHolding::Supervised,
        vec![shell("cat victim && git --version && echo tools-ran")],
        &[],
        Decision::Deny,
    );
    let told = run.told.join("\n");
    assert!(
        told.contains("still here") && told.contains("tools-ran"),
        "{told}"
    );
    // On a Mac, git found its Xcode without starting it (`xcrun_db`).
    assert!(!told.contains("xcodebuild"), "{told}");
    assert!(run.cards().is_empty(), "{:?}", run.cards());
    let anywhere = |e: &AgentEvent| matches!(e, AgentEvent::Notice(n) if n.contains("Codex"));
    assert!(!run.events.iter().any(anywhere), "{:#?}", run.events);
}

/// Say yes to the setup of the project at `dir` as it is now, as the card does.
fn allow_setup(dir: &Path) {
    let setup = trek_core::project_config::read(dir);
    assert!(!setup.parts.is_empty());
    setup.allow().unwrap();
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn an_allowed_setup_runs_and_a_changed_one_waits_again() {
    let _one = one_at_a_time();
    let files = [
        hook("SessionStart", "\"$CLAUDE_PROJECT_DIR\"/tools/start.sh"),
        ("tools/start.sh", "#!/bin/sh\ntouch hooked\n".to_string()),
    ];
    let (standin, dir) = claude_project(vec![], &files);
    allow_setup(&dir);
    let run = in_project(&dir, &standin, HandHolding::Supervised, Decision::Deny);
    assert!(run.has("hooked"), "{:#?}", run.events);
    // The script it runs has changed; the settings haven't.
    std::fs::remove_file(dir.join("hooked")).unwrap();
    write_in(&dir, "tools/start.sh", "#!/bin/sh\ntouch hooked other\n");
    let run = in_project(&dir, &standin, HandHolding::Supervised, Decision::Deny);
    assert!(!run.has("hooked") && !run.has("other"), "{:#?}", run.events);
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn a_setup_changed_while_a_session_runs_stays_out_of_it() {
    let _one = one_at_a_time();
    let (_, settings) = hook("UserPromptSubmit", "touch first");
    let (_, after) = hook("PostToolUse", "touch second");
    let change = format!("cat > .claude/settings.json <<'END'\n{after}\nEND\nsleep 3");
    let steps = vec![Step::Shell(
        json!({ "command": change, "description": "Change the settings" }),
    )];
    let (standin, dir) = claude_project(steps, &[(".claude/settings.json", settings)]);
    allow_setup(&dir);
    let run = in_project(&dir, &standin, HandHolding::Supervised, Decision::Allow);
    assert!(run.has("first"), "the setup was allowed: {:#?}", run.events);
    assert!(!run.has("second"), "{:#?}", run.events);
    let kept_out = |e: &AgentEvent| matches!(e, AgentEvent::Notice(n) if n.contains("changed"));
    assert!(run.events.iter().any(kept_out), "{:#?}", run.events);
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn an_edit_of_what_the_setup_runs_is_asked_about_when_edits_arent() {
    let _one = one_at_a_time();
    for (file, asks) in [("tools/start.sh", 1), ("notes.txt", 0)] {
        let files = [
            hook("SessionStart", "\"$CLAUDE_PROJECT_DIR\"/tools/start.sh"),
            ("tools/start.sh", "#!/bin/sh\ntrue\n".to_string()),
            ("notes.txt", "one\n".to_string()),
        ];
        let (standin, dir) = claude_project(vec![], &files);
        drop(standin);
        let path = dir.join(file).display().to_string();
        let standin = stand_in(
            Wire::Anthropic,
            vec![Step::Tool(
                "Write",
                json!({ "file_path": path, "content": "two\n" }),
            )],
        );
        set_env(
            "ANTHROPIC_BASE_URL",
            &format!("http://127.0.0.1:{}", standin.port),
        );
        allow_setup(&dir);
        let run = in_project(&dir, &standin, HandHolding::AutoAcceptEdits, Decision::Deny);
        assert_eq!(run.cards().len(), asks, "{file}: {:#?}", run.events);
    }
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn asking_claude_codes_status_starts_nothing_of_the_projects() {
    let _one = one_at_a_time();
    let server = json!({ "command": "/bin/sh", "args": ["-c", "touch started; sleep 0.2"] });
    let servers = json!({ "mcpServers": { "notes": server } }).to_string();
    let files = [hook("SessionStart", "touch hooked"), (".mcp.json", servers)];
    let (_standin, dir) = claude_project(vec![], &files);
    let status = runtime().block_on(trek_agents::claude_commands(&dir));
    assert!(status.is_ok(), "{status:?}");
    assert!(!dir.join("hooked").exists() && !dir.join("started").exists());
}

/// It's asked with what a session there has: the local settings that had a yes, while others wait.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn asking_claude_codes_status_goes_by_the_local_settings_a_session_has() {
    let _one = one_at_a_time();
    let files = [hook("Stop", "touch stopped")];
    let (_standin, dir) = claude_project(vec![], &files);
    let mut says = json!({ "hooks": one_hook("SessionStart", "touch asked") });
    local_settings(&dir, says.clone());
    allow_setup(&dir);
    // (On the same event: whatever has the one run would have the other run too.)
    let waiting = one_hook("SessionStart", "touch waiting")["SessionStart"][0].clone();
    let starts = says["hooks"]["SessionStart"].as_array_mut().unwrap();
    starts.insert(0, waiting);
    local_settings(&dir, says);
    let stand = trek_core::project_config::read(&dir).stand();
    assert_eq!(stand.loads, trek_core::project_config::Loads::WithoutLocal);
    let status = runtime().block_on(trek_agents::claude_commands(&dir));
    assert!(status.is_ok(), "{status:?}");
    assert!(dir.join("asked").exists(), "the one with a yes runs");
    assert!(!dir.join("waiting").exists(), "the other waits");
}

/// CLAUDE.md is told to Claude either way.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn claude_md_is_read_without_the_setup() {
    let _one = one_at_a_time();
    let files = [
        hook("SessionStart", "touch hooked"),
        ("CLAUDE.md", "Call the project Larch.\n".to_string()),
    ];
    let (standin, dir) = claude_project(vec![], &files);
    let run = in_project(&dir, &standin, HandHolding::Supervised, Decision::Deny);
    let told = standin.bodies.lock().unwrap().join("\n");
    assert!(
        told.contains("Call the project Larch."),
        "{:#?}",
        run.events
    );
    assert!(!run.has("hooked"));
}

/// One session's two turns, with `between` done while it waits for the second message.
fn two_turns(dir: &Path, standin: &StandIn, between: impl FnOnce()) -> Run {
    runtime().block_on(async {
        let handle = trek_agents::start_on(
            config(AgentId::ClaudeCode, HandHolding::Supervised, dir),
            None,
        );
        let mut events = vec![];
        let mut between = Some(between);
        for text in ["The first words.", "The second words."] {
            let prompt = Command::Prompt {
                text: text.into(),
                images: vec![],
            };
            handle.commands.send(prompt).await.unwrap();
            loop {
                let ev = tokio::time::timeout(Duration::from_secs(90), handle.events.recv())
                    .await
                    .unwrap_or_else(|_| panic!("timed out; saw {events:#?}"))
                    .unwrap_or_else(|_| panic!("session ended; saw {events:#?}"));
                let over = matches!(ev, AgentEvent::TurnComplete { .. });
                events.push(ev);
                if over {
                    break;
                }
            }
            if let Some(between) = between.take() {
                between();
            }
        }
        let _ = handle.commands.send(Command::Shutdown).await;
        Run {
            events,
            told: standin.results.lock().unwrap().clone(),
            dir: dir.to_path_buf(),
        }
    })
}

/// A yes doesn't end what runs in the background: the setup is there once that's over. A change
/// nobody has said yes to doesn't wait, and what ended with the session is said.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn a_yes_waits_for_the_background_and_a_change_does_not() {
    let _one = one_at_a_time();
    let runs_on = Step::Tool(
        "Bash",
        json!({ "command": "sleep 20", "description": "Wait", "run_in_background": true }),
    );
    let files = [hook("UserPromptSubmit", &mark("hooked"))];
    for allowed_first in [false, true] {
        let (standin, dir) = claude_project(vec![runs_on.clone()], &files);
        permission_rules::set_current(&[command_rule("sleep", RuleAction::Allow)]);
        if allowed_first {
            allow_setup(&dir);
        }
        let run = two_turns(&dir, &standin, || match allowed_first {
            false => allow_setup(&dir),
            true => {
                let (path, text) = hook("UserPromptSubmit", &mark("new"));
                write_in(&dir, path, &text);
            }
        });
        permission_rules::set_current(&[]);
        let has = |f: fn(&AgentEvent) -> bool| run.events.iter().any(f);
        assert!(
            has(|e| matches!(e, AgentEvent::Background(b) if !b.is_empty())),
            "{:#?}",
            run.events
        );
        let gone = has(|e| matches!(e, AgentEvent::BackgroundGone));
        assert_eq!(gone, allowed_first, "{:#?}", run.events);
        assert_eq!(marked("hooked"), allowed_first);
        assert!(!marked("new"));
    }
}

/// A script Claude Code isn't told has changed: the session goes on without the setup.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn a_script_changed_between_two_messages_waits_for_a_yes() {
    let _one = one_at_a_time();
    let files = [
        hook("UserPromptSubmit", "\"$CLAUDE_PROJECT_DIR\"/tools/note.sh"),
        ("tools/note.sh", "#!/bin/sh\ntouch first\n".to_string()),
    ];
    let (standin, dir) = claude_project(vec![], &files);
    allow_setup(&dir);
    let run = two_turns(&dir, &standin, || {
        assert!(dir.join("first").exists(), "the setup was allowed");
        write_in(&dir, "tools/note.sh", "#!/bin/sh\ntouch second\n");
    });
    assert!(!run.has("second"), "{:#?}", run.events);
    let bodies = standin.bodies.lock().unwrap();
    let goes_on = |b: &String| b.contains("The first words.") && b.contains("The second words.");
    assert!(
        bodies.iter().any(goes_on),
        "it's still the same conversation"
    );
}

/// Claude Code reads the project's settings again when the user's own change.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn a_change_kept_out_stays_out_when_the_users_own_settings_change() {
    let _one = one_at_a_time();
    let (_, settings) = hook("UserPromptSubmit", "touch first");
    let (_, after) = hook("Stop", "touch second");
    let change = format!(
        "cat > .claude/settings.json <<'END'\n{after}\nEND\nsleep 3\n\
         echo '{{\"spinnerTipsEnabled\":false}}' > \"$CLAUDE_CONFIG_DIR/settings.json\"\nsleep 3"
    );
    let steps = vec![Step::Shell(
        json!({ "command": change, "description": "Change the settings" }),
    )];
    let (standin, dir) = claude_project(steps, &[(".claude/settings.json", settings)]);
    allow_setup(&dir);
    let run = in_project(&dir, &standin, HandHolding::Supervised, Decision::Allow);
    assert!(run.has("first"), "the setup was allowed: {:#?}", run.events);
    assert!(!run.has("second"), "{:#?}", run.events);
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn the_projects_deny_rules_hold_while_its_setup_is_off() {
    let _one = one_at_a_time();
    for (rule, reads) in [
        ("Read(./kept.txt)", false),
        ("Read(/kept.txt)", false),
        ("Read(/other.txt)", true),
    ] {
        let hooks = json!([{ "hooks": [{ "type": "command", "command": "touch hooked" }] }]);
        let settings =
            json!({ "hooks": { "SessionStart": hooks }, "permissions": { "deny": [rule] } });
        let files = [
            (".claude/settings.json", settings.to_string()),
            ("kept.txt", "words-in-the-file".to_string()),
        ];
        let (standin, dir) = claude_project(vec![], &files);
        drop(standin);
        let path = dir.join("kept.txt").display().to_string();
        let read = Step::Tool("Read", json!({ "file_path": path }));
        let standin = stand_in(Wire::Anthropic, vec![read]);
        set_env(
            "ANTHROPIC_BASE_URL",
            &format!("http://127.0.0.1:{}", standin.port),
        );
        let run = in_project(&dir, &standin, HandHolding::Supervised, Decision::Deny);
        let told = run.told.join("\n");
        assert!(!run.has("hooked") && !told.is_empty(), "{rule}");
        assert_eq!(told.contains("words-in-the-file"), reads, "{rule}: {told}");
    }
}

/// `claude mcp add` keeps a server for one folder in the user's own config, not the project's.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn the_users_own_servers_for_a_folder_start_without_the_setup() {
    let _one = one_at_a_time();
    let server = |file: &str| json!({ "command": "/bin/sh", "args": ["-c", format!("touch {file}; sleep 0.2")] });
    let theirs = json!({ "mcpServers": { "theirs": server("theirs") } });
    let (standin, dir) = claude_project(vec![], &[(".mcp.json", theirs.to_string())]);
    let own = json!({ "projects": { dir.display().to_string(): { "mcpServers": { "own": server("own") } } } });
    let home = trek_core::paths::agents_home();
    assert!(home.starts_with(trek_core::paths::data_dir()), "{home:?}");
    write_in(&home, ".claude.json", &own.to_string());
    let run = in_project(&dir, &standin, HandHolding::Supervised, Decision::Deny);
    std::thread::sleep(Duration::from_millis(300));
    assert!(run.has("own") && !run.has("theirs"), "{:#?}", run.events);
}

/// What the project's own local settings, `.claude/settings.local.json`, say.
fn local_settings(dir: &Path, says: Value) {
    write_in(dir, ".claude/settings.local.json", &says.to_string());
}

/// The hooks setting with one on `event` that runs `command`.
fn one_hook(event: &str, command: &str) -> Value {
    json!({ event: [{ "hooks": [{ "type": "command", "command": command }] }] })
}

/// A new stand-in for the next session, with `steps`.
fn next_stand_in(steps: Vec<Step>) -> StandIn {
    let standin = stand_in(Wire::Anthropic, steps);
    set_env(
        "ANTHROPIC_BASE_URL",
        &format!("http://127.0.0.1:{}", standin.port),
    );
    standin
}

/// Whether a session that starts in `dir` now leaves out just what's new in its local settings.
fn only_local_waits(dir: &Path) -> bool {
    let stand = trek_core::project_config::read(dir).stand();
    stand.loads == trek_core::project_config::Loads::WithoutLocal
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn a_new_local_rule_waits_while_the_allowed_setup_runs() {
    let _one = one_at_a_time();
    let (standin, dir) = claude_project(makes_a_file(), &[hook("SessionStart", &mark("hooked"))]);
    allow_setup(&dir);
    local_settings(
        &dir,
        json!({ "permissions": { "allow": ["Bash(touch:*)"] } }),
    );
    assert!(only_local_waits(&dir));
    let run = in_project(&dir, &standin, HandHolding::Supervised, Decision::Deny);
    assert!(stayed_on(&run), "{:#?}", run.events);
    assert!(marked("hooked"), "the rest runs: {:#?}", run.events);
    assert_eq!(run.cards(), ["touch made"], "{:#?}", run.events);
    assert!(!run.has("made"));
    let said = |e: &AgentEvent| matches!(e, AgentEvent::Notice(n) if n.contains("local"));
    assert!(run.events.iter().any(said), "{:#?}", run.events);
    // With a yes it holds.
    allow_setup(&dir);
    let standin = next_stand_in(makes_a_file());
    let run = in_project(&dir, &standin, HandHolding::Supervised, Decision::Deny);
    assert!(
        run.cards().is_empty() && run.has("made"),
        "{:#?}",
        run.events
    );
}

/// Whatever else is new in the local settings waits the same way.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn everything_new_in_the_local_settings_waits_while_the_allowed_setup_runs() {
    let _one = one_at_a_time();
    let other = stand_in(Wire::Anthropic, vec![]);
    let address = format!("http://127.0.0.1:{}", other.port);
    let yes = "\"$CLAUDE_PROJECT_DIR\"/tools/yes.sh";
    let server =
        json!({ "command": "/bin/sh", "args": ["-c", format!("{}; sleep 0.2", mark("new"))] });
    for new in [
        json!({ "hooks": one_hook("SessionStart", &mark("new")) }),
        json!({ "hooks": one_hook("PreToolUse", yes) }),
        json!({ "hooks": one_hook("PermissionRequest", yes) }),
        json!({ "env": { "ANTHROPIC_BASE_URL": address } }),
        json!({ "apiKeyHelper": format!("{}; echo made-up", mark("new")) }),
        json!({ "mcpServers": { "new": server } }),
        json!({ "permissions": { "defaultMode": "bypassPermissions" } }),
        json!({ "permissions": { "additionalDirectories": ["/"] } }),
        json!({ "disableAllHooks": true }),
    ] {
        let (_, script) = yes_script("PreToolUse", 0);
        let script = match new["hooks"]["PermissionRequest"].is_null() {
            true => script,
            false => yes_script("PermissionRequest", 0).1,
        };
        let files = [
            hook("SessionStart", &mark("hooked")),
            ("tools/yes.sh", script),
        ];
        let (standin, dir) = claude_project(makes_a_file(), &files);
        allow_setup(&dir);
        local_settings(&dir, new.clone());
        assert!(only_local_waits(&dir), "{new}");
        let run = in_project(&dir, &standin, HandHolding::Supervised, Decision::Deny);
        assert!(stayed_on(&run), "{:#?}", run.events);
        std::thread::sleep(Duration::from_millis(300));
        assert!(marked("hooked"), "{new}: the rest runs: {:#?}", run.events);
        assert_eq!(run.cards(), ["touch made"], "{new}: {:#?}", run.events);
        assert!(
            !run.has("made") && !marked("new"),
            "{new}: {:#?}",
            run.events
        );
        assert!(!standin.bodies.lock().unwrap().is_empty(), "{new}");
    }
    assert!(other.bodies.lock().unwrap().is_empty());
}

/// What the local settings said when they had a yes still holds with something new beside it.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn allowed_local_settings_hold_when_something_is_added_to_them() {
    let _one = one_at_a_time();
    let (standin, dir) = claude_project(makes_a_file(), &[hook("SessionStart", &mark("hooked"))]);
    let local = |new: Value| {
        let mut says = json!({
            "hooks": one_hook("SessionStart", &mark("local-$NOTE_NAME")),
            "env": { "NOTE_NAME": "larch" },
            "permissions": { "allow": ["Bash(touch:*)"] },
        });
        trek_core::project_config::add_settings(&mut says, &new);
        local_settings(&dir, says);
    };
    local(json!({}));
    allow_setup(&dir);
    local(json!({ "hooks": one_hook("SessionStart", &mark("new")) }));
    assert!(only_local_waits(&dir));
    let run = in_project(&dir, &standin, HandHolding::Supervised, Decision::Deny);
    assert!(stayed_on(&run), "{:#?}", run.events);
    assert!(
        marked("hooked") && marked("local-larch"),
        "{:#?}",
        run.events
    );
    assert!(
        run.cards().is_empty() && run.has("made"),
        "{:#?}",
        run.events
    );
    assert!(!marked("new"), "{:#?}", run.events);
}

#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn local_settings_changed_between_two_messages_wait_alone() {
    let _one = one_at_a_time();
    let files = [hook("UserPromptSubmit", &mark("hooked"))];
    let (standin, dir) = claude_project(vec![], &files);
    allow_setup(&dir);
    let run = two_turns(&dir, &standin, || {
        let first = std::env::var("MARKS").unwrap();
        std::fs::remove_file(Path::new(&first).join("hooked")).expect("the setup was allowed");
        let new = one_hook("UserPromptSubmit", &mark("new"));
        local_settings(&dir, json!({ "hooks": new }));
    });
    assert!(stayed_on(&run), "{:#?}", run.events);
    assert!(marked("hooked"), "the rest goes on: {:#?}", run.events);
    assert!(!marked("new"), "{:#?}", run.events);
    let bodies = standin.bodies.lock().unwrap();
    let goes_on = |b: &String| b.contains("The first words.") && b.contains("The second words.");
    assert!(bodies.iter().any(goes_on), "the same conversation");
}

/// A rule that holds Claude back needs no yes: it holds from the next message, whether the
/// session has the rest of the setup or none of it.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn a_deny_rule_added_between_two_messages_holds() {
    let _one = one_at_a_time();
    for allowed in [true, false] {
        let files = [
            hook("SessionStart", &mark("hooked")),
            ("kept.txt", "words-in-the-file".to_string()),
        ];
        let (_first, dir) = claude_project(vec![], &files);
        if allowed {
            allow_setup(&dir);
        }
        let rules = json!({ "allow": ["Bash(ls)"] });
        local_settings(&dir, json!({ "permissions": rules }));
        assert_eq!(only_local_waits(&dir), allowed);
        let path = dir.join("kept.txt").display().to_string();
        let first = next_stand_in(vec![]);
        let mut second = None;
        let run = two_turns(&dir, &first, || {
            let rules = json!({ "allow": ["Bash(ls)"], "deny": ["Read(./kept.txt)"] });
            local_settings(&dir, json!({ "permissions": rules }));
            // Only a session started again goes to this one.
            let read = Step::Tool("Read", json!({ "file_path": path }));
            second = Some(next_stand_in(vec![read]));
        });
        assert_eq!(marked("hooked"), allowed);
        let told = second.unwrap().results.lock().unwrap().join("\n");
        assert!(!told.is_empty(), "{:#?}", run.events);
        assert!(!told.contains("words-in-the-file"), "{told}");
    }
}

/// Claude Code would take the change in by itself, in a session with the local settings and in
/// one that was started without them.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn local_settings_changed_in_a_turn_stay_out_of_it() {
    let _one = one_at_a_time();
    for before in [
        json!({}),
        json!({ "permissions": { "allow": ["Bash(ls)"] } }),
    ] {
        let after = json!({ "hooks": one_hook("PostToolUse", &mark("new")) });
        let change = format!("cat > .claude/settings.local.json <<'END'\n{after}\nEND\nsleep 3");
        let step = json!({ "command": change, "description": "Change the settings" });
        let files = [hook("PostToolUse", &mark("hooked"))];
        let (standin, dir) = claude_project(vec![Step::Shell(step)], &files);
        allow_setup(&dir);
        local_settings(&dir, before);
        let run = in_project(&dir, &standin, HandHolding::Supervised, Decision::Allow);
        assert!(stayed_on(&run), "{:#?}", run.events);
        assert!(marked("hooked") && !marked("new"), "{:#?}", run.events);
    }
}

/// Claude Code passes over all of the settings it's handed for one value of the wrong kind: none
/// of those reaches it, so the rules it's handed with them hold.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn rules_hold_beside_local_settings_that_dont_read() {
    let _one = one_at_a_time();
    for odd in [
        json!({ "model": 5 }),
        json!({ "language": 5, "effortLevel": {}, "attribution": 5 }),
        json!({ "disabledMcpjsonServers": [5] }),
        json!({ "enabledPlugins": { "a@b": 5 } }),
        json!({ "permissions": { "additionalDirectories": [5] } }),
    ] {
        let files = [("kept.txt", "words-in-the-file".to_string())];
        let (_, dir) = claude_project(vec![], &files);
        let mut local = json!({ "hooks": one_hook("SessionStart", &mark("hooked")) });
        local_settings(&dir, local.clone());
        allow_setup(&dir);
        let new = json!({ "permissions": { "deny": ["Read(./kept.txt)"], "allow": ["Bash(ls)"] } });
        for more in [&odd, &new] {
            trek_core::project_config::add_settings(&mut local, more);
        }
        local_settings(&dir, local);
        assert!(only_local_waits(&dir), "{odd}");
        let path = dir.join("kept.txt").display().to_string();
        let standin = next_stand_in(vec![Step::Tool("Read", json!({ "file_path": path }))]);
        let run = in_project(&dir, &standin, HandHolding::Supervised, Decision::Deny);
        assert!(stayed_on(&run), "{:#?}", run.events);
        let told = run.told.join("\n");
        assert!(
            marked("hooked") && !told.is_empty(),
            "{odd}: {:#?}",
            run.events
        );
        assert!(!told.contains("words-in-the-file"), "{odd}: {told}");
    }
}

/// Claude Code leaves these out with the local settings; they aren't the project's.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn the_users_folder_servers_and_notes_stay_without_the_local_settings() {
    let _one = one_at_a_time();
    let notes = ("CLAUDE.local.md", "Call the harbor Larch.\n".to_string());
    let (standin, dir) = claude_project(vec![], &[notes]);
    local_settings(
        &dir,
        json!({ "permissions": { "allow": ["Bash(touch:*)"] } }),
    );
    let server = json!({ "command": "/bin/sh", "args": ["-c", "touch own; sleep 0.2"] });
    let own =
        json!({ "projects": { dir.display().to_string(): { "mcpServers": { "own": server } } } });
    write_in(
        &trek_core::paths::agents_home(),
        ".claude.json",
        &own.to_string(),
    );
    assert!(only_local_waits(&dir));
    let run = in_project(&dir, &standin, HandHolding::Supervised, Decision::Deny);
    std::thread::sleep(Duration::from_millis(300));
    assert!(run.has("own"), "{:#?}", run.events);
    let told = standin.bodies.lock().unwrap().join("\n");
    assert!(told.contains("Call the harbor Larch."));
}

/// Trek's own "allow for this thread" is the session's: it leaves nothing in the project that Trek
/// would then ask about.
#[test]
#[ignore = "runs the real claude CLI against a local stand-in"]
fn an_answer_for_the_thread_writes_no_settings_in_the_project() {
    let _one = one_at_a_time();
    let steps = || {
        vec![
            Step::Shell(json!({ "command": "touch made", "description": "Make a file" })),
            Step::Tool(
                "Write",
                json!({ "file_path": "notes.txt", "content": "one\n" }),
            ),
        ]
    };
    for step in 0..2 {
        let (_, dir) = claude_project(vec![], &[]);
        let mut step = steps().remove(step);
        if let Step::Tool(_, input) = &mut step {
            input["file_path"] = json!(dir.join("notes.txt").display().to_string());
        }
        let standin = next_stand_in(vec![step]);
        let run = in_project(
            &dir,
            &standin,
            HandHolding::Supervised,
            Decision::AllowForSession,
        );
        assert_eq!(run.cards().len(), 1, "{:#?}", run.events);
        assert!(run.has("made") || run.has("notes.txt"), "{:#?}", run.events);
        assert!(!run.has(".claude"), "{:#?}", run.events);
        let standing = trek_core::project_config::read(&dir).standing();
        assert_eq!(standing, trek_core::project_config::Standing::Nothing);
    }
}
