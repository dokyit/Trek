//! First-token time of a Claude Code session that is still running, against one Trek ended for
//! being idle (`trek_app::idle_sessions`) and opened again on the same conversation.
//!
//!     cargo run -p trek-agents --example reopen_latency -- [rounds] [--trek-mcp <path>] [--model <id>]
//!
//! Each round starts a session and sends a first message (the session starts cold), sends a
//! second one while the process lives (the live path), ends the process, then:
//!   - opens the conversation again with `resume` and sends the message at once (what a message
//!     sent to an idle thread does), and
//!   - opens it again, waits for the process to be up (what typing a message does: `warm_thread`),
//!     and sends the message then.
//! Every time is from the moment the message (or the start, where a row says so) is sent to the
//! first streamed text, in milliseconds. `--trek-mcp` gives each session the tool servers a Trek
//! thread has (the same binary in each of its modes), which a reopened process starts again.
//!
//! This runs real Claude Code on the login of whoever runs it: a few one-word turns a round.
use std::time::{Duration, Instant};
use trek_agents::{AgentEvent, Command, McpServer, SessionConfig, SessionHandle, start};
use trek_core::{AgentId, Effort, HandHolding};

const MODES: [&str; 6] = [
    "orchestrate",
    "browser",
    "phone",
    "computer",
    "video",
    "android",
];

fn config(
    resume: Option<String>,
    model: &str,
    cwd: &std::path::Path,
    mcp: Option<&str>,
) -> SessionConfig {
    SessionConfig {
        agent: AgentId::ClaudeCode,
        cwd: cwd.into(),
        model: Some(model.into()),
        effort: Effort::Low,
        hand_holding: HandHolding::Supervised,
        plan: false,
        read_only: false,
        resume,
        resume_at: None,
        fork: false,
        recap: None,
        fast: None,
        mcp_servers: mcp
            .map(|bin| {
                MODES
                    .iter()
                    .map(|mode| McpServer::stdio(*mode, bin, vec![(*mode).into()], vec![]))
                    .collect()
            })
            .unwrap_or_default(),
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

/// What a message cost to answer: the session up (first `Started` since the message went), its
/// first text, and the end of the turn.
#[derive(Debug, Default, Clone, Copy)]
struct Times {
    started: Option<u128>,
    first_text: Option<u128>,
    done: Option<u128>,
}

async fn ask(h: &SessionHandle, text: &str, from: Instant) -> (Times, Option<String>) {
    let mut t = Times::default();
    let mut native = None;
    h.commands
        .send(Command::Prompt {
            text: text.into(),
            images: vec![],
        })
        .await
        .unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(120);
    while let Ok(Ok(ev)) = tokio::time::timeout_at(deadline, h.events.recv()).await {
        match ev {
            AgentEvent::Started { native_id, .. } => {
                t.started.get_or_insert(from.elapsed().as_millis());
                native = Some(native_id);
            }
            AgentEvent::TextDelta(d) if !d.trim().is_empty() => {
                t.first_text.get_or_insert(from.elapsed().as_millis());
            }
            AgentEvent::TurnComplete { error } => {
                t.done = Some(from.elapsed().as_millis());
                if let Some(e) = error {
                    eprintln!("turn failed: {e}");
                }
                break;
            }
            AgentEvent::Exited => break,
            _ => {}
        }
    }
    (t, native)
}

async fn end(h: SessionHandle) {
    let _ = h.commands.send(Command::Shutdown).await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while let Ok(Ok(ev)) = tokio::time::timeout_at(deadline, h.events.recv()).await {
        if matches!(ev, AgentEvent::Exited) {
            break;
        }
    }
}

fn ms(v: Option<u128>) -> String {
    v.map_or("-".into(), |v| v.to_string())
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut rounds, mut mcp, mut model) = (3usize, None::<String>, "claude-haiku-4-5".to_string());
    while let Some(a) = args.next() {
        match a.as_str() {
            "--trek-mcp" => mcp = args.next(),
            "--model" => model = args.next().unwrap_or(model),
            n => rounds = n.parse().unwrap_or(rounds),
        }
    }
    let dir = std::env::temp_dir().join(format!("trek-reopen-latency-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    println!(
        "model {model}, tool servers: {}",
        if mcp.is_some() { MODES.len() } else { 0 }
    );
    println!("round | what                          | up (ms) | first text (ms) | turn end (ms)");
    trek_core::runtime().block_on(async {
        for round in 1..=rounds {
            let say = |what: &str, t: Times| {
                println!(
                    "{round:>5} | {what:<29} | {:>7} | {:>15} | {:>13}",
                    ms(t.started),
                    ms(t.first_text),
                    ms(t.done)
                )
            };
            // A new session: process, login check, tool servers, then the message.
            let began = Instant::now();
            let h = start(config(None, &model, &dir, mcp.as_deref()));
            let (first, native) = ask(&h, "Reply with just the word: one", began).await;
            say("new session (cold)", first);
            let Some(native) = native.filter(|n| !n.is_empty()) else {
                eprintln!("no session id came back; stopping");
                return;
            };
            // The process lives: the next message goes straight to it.
            let sent = Instant::now();
            let (live, _) = ask(&h, "Reply with just the word: two", sent).await;
            say("live session", live);
            end(h).await;

            // Ended for being idle, then a message: the process is started with it.
            let sent = Instant::now();
            let h = start(config(Some(native.clone()), &model, &dir, mcp.as_deref()));
            let (reopened, _) = ask(&h, "Reply with just the word: three", sent).await;
            say("reopened, message at once", reopened);
            end(h).await;

            // Ended again, and the user starts typing: the process is up before the message.
            let h = start(config(Some(native), &model, &dir, mcp.as_deref()));
            // Nothing is asked of the model until a prompt goes: the process and its tool servers
            // are up, or not, by the time the prompt does. Claude Code says nothing before the
            // first prompt, so the warm-up is the time the user takes to type.
            tokio::time::sleep(Duration::from_secs(8)).await;
            let sent = Instant::now();
            let (warm, _) = ask(&h, "Reply with just the word: four", sent).await;
            say("reopened, 8 s after starting", warm);
            end(h).await;
        }
    });
    let _ = std::fs::remove_dir_all(&dir);
}
