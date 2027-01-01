//! How long the first word takes, for any kind of agent, and how much of that a head start saves.
//!
//!     cargo run --release -p trek-agents --example first_word -- <agent> [options]
//!
//! `<agent>`: `claude`, `codex`, `acp:<id>`, `opencode`, `ollama`, `lmstudio`, or the address of an
//! OpenAI-compatible server on this computer (`http://127.0.0.1:9911/v1`, a stand-in for a hosted
//! one: `script/perf/stand_in.py`).
//!
//! Options: `--model <id>`, `--rounds <n>` (3), `--typing <ms>` (3000: how long the person types
//! before Return), `--cwd <folder>`, `--notes <chars>` (about what Trek tells every session: 4000),
//! `--between <command>` (run before each round, such as one that unloads a local model),
//! `--only cold|warm|next`.
//!
//! Each round takes three times, from the message to the first word:
//!   - `cold`: the session starts with the message;
//!   - `warm`: it started when typing did, `--typing` before the message;
//!   - `next`: the message after that, in the same session.
//! `at` is the wall clock at Return, for a stand-in server's log. The data folder is a throwaway
//! one, so no key is read. A real agent answers on the login of whoever runs this: a few one-word
//! turns a round.
use std::time::{Duration, Instant};
use trek_agents::{AgentEvent, Command, SessionConfig, SessionHandle, direct_harness};
use trek_core::{AgentId, Effort, HandHolding};

fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
        * 1000.
}

/// To the first word or thought, and to the first word; `None` if the turn ended without one.
async fn ask(h: &SessionHandle, text: &str) -> (f64, Option<u128>, Option<u128>, Option<String>) {
    let (at, from) = (now_ms(), Instant::now());
    let (mut sign, mut word, mut failed) = (None, None, None);
    let sent = h
        .commands
        .send(Command::Prompt {
            text: text.into(),
            images: vec![],
        })
        .await;
    if sent.is_err() {
        failed = Some("the session had ended".to_string());
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(180);
    while let Ok(Ok(ev)) = tokio::time::timeout_at(deadline, h.events.recv()).await {
        let ms = from.elapsed().as_millis();
        match ev {
            AgentEvent::ReasoningDelta(_) => {
                sign.get_or_insert(ms);
            }
            AgentEvent::TextDelta(d) if !d.trim().is_empty() => {
                sign.get_or_insert(ms);
                word.get_or_insert(ms);
            }
            AgentEvent::Error(e) => failed = Some(e.to_string()),
            AgentEvent::TurnComplete { error } => {
                failed = error.map(|e| e.to_string()).or(failed);
                break;
            }
            AgentEvent::Exited => break,
            _ => {}
        }
    }
    (at, sign, word, failed)
}

/// `trek_agents::start`, but a stand-in on this computer is connected to early, as the hosted
/// provider it stands for is.
fn start(config: SessionConfig, stand_in: bool) -> SessionHandle {
    if !stand_in {
        return trek_agents::start(config);
    }
    let (commands, cmd_rx) = async_channel::unbounded();
    let (ev_tx, events) = async_channel::unbounded();
    let options = direct_harness::DirectOptions {
        connect_early: Some(true),
        ..Default::default()
    };
    trek_core::runtime().spawn(async move {
        if let Err(e) = direct_harness::run_with(config, options, cmd_rx, ev_tx.clone()).await {
            eprintln!("{e:#}");
        }
        let _ = ev_tx.send(AgentEvent::Exited).await;
    });
    SessionHandle {
        commands,
        events,
        log: Default::default(),
        reopens: Default::default(),
    }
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

fn main() {
    let mut args = std::env::args().skip(1);
    let which = args.next().unwrap_or_else(|| "claude".into());
    let (mut rounds, mut typing, mut notes) = (3usize, 3000u64, 4000usize);
    let (mut model, mut between, mut only) = (None::<String>, None::<String>, None::<String>);
    let mut cwd = None::<std::path::PathBuf>;
    while let Some(a) = args.next() {
        let v = args.next().unwrap_or_default();
        match a.as_str() {
            "--model" => model = Some(v),
            "--rounds" => rounds = v.parse().unwrap_or(rounds),
            "--typing" => typing = v.parse().unwrap_or(typing),
            "--notes" => notes = v.parse().unwrap_or(notes),
            "--between" => between = Some(v),
            "--only" => only = Some(v),
            "--cwd" => cwd = Some(v.into()),
            other => {
                eprintln!("unknown option {other}");
                std::process::exit(64);
            }
        }
    }
    let scratch = std::env::temp_dir().join(format!("trek-first-word-{}", std::process::id()));
    let work = cwd.unwrap_or_else(|| scratch.join("work"));
    std::fs::create_dir_all(&work).unwrap();
    std::fs::create_dir_all(scratch.join("data")).unwrap();
    trek_core::paths::isolate(scratch.join("data"));
    let agent = match which.as_str() {
        "claude" => AgentId::ClaudeCode,
        "codex" => AgentId::Codex,
        "opencode" => AgentId::OpenCode,
        "ollama" | "lmstudio" => AgentId::Direct(which.clone()),
        url if url.starts_with("http") => {
            let id = "custom-0f1e2d3c".to_string();
            trek_core::custom_endpoint::sync(&[trek_core::settings::CustomEndpoint {
                id: id.clone(),
                name: "Stand-in".into(),
                base_url: trek_core::custom_endpoint::normalize(url).expect("an address"),
                models: vec!["stand-in".into()],
            }]);
            model.get_or_insert("stand-in".into());
            AgentId::Direct(id)
        }
        other => AgentId::Acp(other.trim_start_matches("acp:").into()),
    };
    let model = model.or(match &agent {
        AgentId::ClaudeCode => Some("claude-haiku-4-5".into()),
        _ => None,
    });
    let config = || SessionConfig {
        agent: agent.clone(),
        cwd: work.clone(),
        model: model.clone(),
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
        instructions: (notes > 0)
            .then(|| "Answers are drawn as Markdown. ".repeat(notes / 31 + 1)[..notes].to_string()),
        read_dirs: vec![],
        claude_extra_tools: false,
        compact_claude_at: None,
        script: false,
        transcript: None,
        bot: None,
        ignore_project_config: false,
    };
    let wants = |what: &str| only.as_deref().is_none_or(|o| o == what);
    let ready = || {
        if let Some(cmd) = &between {
            let _ = trek_core::procs::command("sh").args(["-c", cmd]).status();
        }
    };
    println!("{which} {model:?}, {typing} ms of typing");
    trek_core::runtime().block_on(async {
        for round in 1..=rounds {
            let say = |what: &str,
                       (at, sign, word, failed): (
                f64,
                Option<u128>,
                Option<u128>,
                Option<String>,
            )| {
                let ms = |v: Option<u128>| v.map_or("-".into(), |v| v.to_string());
                println!(
                    "first_word round={round} what={what} sign={} word={} at={at:.1}{}",
                    ms(sign),
                    ms(word),
                    failed.map_or(String::new(), |e| format!(" failed={e:?}"))
                );
            };
            if wants("cold") {
                ready();
                let h = start(config(), which.starts_with("http"));
                say("cold", ask(&h, "Reply with just the word: one").await);
                end(h).await;
            }
            if wants("warm") || wants("next") {
                ready();
                let h = start(config(), which.starts_with("http"));
                tokio::time::sleep(Duration::from_millis(typing)).await;
                let warm = ask(&h, "Reply with just the word: two").await;
                if wants("warm") {
                    say("warm", warm);
                }
                if wants("next") {
                    say("next", ask(&h, "Reply with just the word: three").await);
                }
                end(h).await;
            }
        }
    });
    let _ = std::fs::remove_dir_all(&scratch);
}
