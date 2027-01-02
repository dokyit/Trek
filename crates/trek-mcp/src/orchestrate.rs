//! `trek-mcp orchestrate`: lets an agent in Trek start and follow sub-agents (other agents and
//! models, run by Trek as child threads). Every call is passed to the Trek that started the
//! session over its local socket (`trek_ipc`); Trek does the work and the checking.
//!
//! Calls run side by side, each on a thread of its own: an agent that consults two models at
//! once waits on both together, and `ping` is answered while they run. A call the client
//! cancels (`notifications/cancelled`) gives up its connection and gets no answer.

use crate::rpc::{self, ToolDef, ToolSet};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};

pub struct Orchestrate {
    client: Option<trek_ipc::Client>,
    offer: Offer,
}

/// Which tools a session is offered (`trek_ipc::ENV_TOOLS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Offer {
    All,
    /// Only the transcript's and the secret ones: Trek's sub-agent tools are off.
    Transcript,
    /// A lead bot's: the staff's and the transcript's.
    Staff,
    /// All, and the board the agents of a job share.
    Team,
}

impl Orchestrate {
    pub fn from_env() -> Self {
        Self {
            client: trek_ipc::Client::from_env(),
            offer: match std::env::var(trek_ipc::ENV_TOOLS).as_deref() {
                Ok(trek_ipc::TRANSCRIPT_ONLY) => Offer::Transcript,
                Ok(trek_ipc::staff::TOOLS) => Offer::Staff,
                Ok(trek_ipc::team::TOOLS) => Offer::Team,
                _ => Offer::All,
            },
        }
    }

    #[cfg(test)]
    pub fn with_team() -> Self {
        Self {
            client: None,
            offer: Offer::Team,
        }
    }
}

impl ToolSet for Orchestrate {
    fn family(&self) -> &'static str {
        "orchestrate"
    }

    fn instructions(&self) -> &'static str {
        match self.offer {
            Offer::Transcript => return TRANSCRIPT_INSTRUCTIONS,
            Offer::Staff => return trek_ipc::staff::INSTRUCTIONS,
            Offer::All | Offer::Team => {}
        }
        "Trek runs other agents and models for this thread (list_models). delegate_task starts a sub-agent for a scoped task whose answer comes back to you (advise: read-only; implement: may change files); follow it with task_status, task_result or cancel_task. start_thread starts a thread of the user's own in their sidebar, for work they'll follow by itself (optionally in another project or new git worktree); follow it with list_threads, thread_status or read_thread, and steer or stop it with send_to_thread. handoff moves this work to a fresh thread when your context runs low: write a brief, then end your turn. Sub-agents and threads see only the prompt or brief you give. transcript_search and transcript_read find this thread's exact earlier content. request_secret asks the user for a token by a private card; run_with_secrets runs a command with one from their password manager by reference (list_secrets), unseen."
    }

    fn tools(&self) -> Vec<ToolDef> {
        let own = match self.offer {
            Offer::Staff => trek_ipc::staff::tools(),
            Offer::Team => trek_ipc::team::tools(),
            Offer::All | Offer::Transcript => vec![],
        };
        own.into_iter()
            .chain(
                trek_ipc::tools()
                    .into_iter()
                    .filter(|(name, ..)| match self.offer {
                        Offer::All | Offer::Team => true,
                        Offer::Transcript => trek_ipc::always_offered(name),
                        Offer::Staff => trek_ipc::TRANSCRIPT_TOOLS.contains(name),
                    }),
            )
            .map(|(name, description, input_schema)| ToolDef {
                name,
                description,
                input_schema,
            })
            .collect()
    }

    fn call(&mut self, name: &str, args: &Value) -> rpc::ToolResult {
        call(self.client.as_ref(), name, args, None)
    }
}

/// What the server says when it has only the transcript tools.
const TRANSCRIPT_INSTRUCTIONS: &str = "transcript_search and transcript_read search and read this thread's whole transcript, word for word: after a compaction, a recap or a handoff, use them for exact earlier content rather than guessing. request_secret asks the user for a token through a private card instead of the chat. run_with_secrets runs a command with secrets from the user's password managers by reference (list_secrets), without you seeing them.";

/// Run one tool call against Trek. `keep` receives a handle on the connection as soon as it's
/// open, so a cancel can shut it down.
fn call(
    client: Option<&trek_ipc::Client>,
    name: &str,
    args: &Value,
    keep: Option<&dyn Fn(trek_ipc::Handle)>,
) -> rpc::ToolResult {
    let client = client.ok_or("These tools work only in agents that Trek started (Trek's connection details are missing).")?;
    let mut conn = client.connect()?;
    if let (Some(keep), Ok(handle)) = (keep, conn.handle()) {
        keep(handle);
    }
    let result = conn.call(name, args)?;
    // Trek answers with JSON, passed on in one line: indenting a list costs its reader a fifth more.
    let text = match &result {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    Ok(vec![rpc::text(text)])
}

/// Serve stdin/stdout like `main`, with tool calls on threads of their own.
pub fn serve(tools: Orchestrate) {
    let out = Arc::new(Mutex::new(std::io::stdout()));
    // Calls in flight, by request id (as JSON): whether the client cancelled it, and its connection.
    let inflight: Arc<Mutex<HashMap<String, (bool, Option<trek_ipc::Handle>)>>> =
        Default::default();
    let client = Arc::new(tools.client.clone());
    let mut tools = tools;
    let mut server = rpc::Server::new();
    let write = |out: &Arc<Mutex<std::io::Stdout>>, v: &Value| {
        let mut o = out.lock().unwrap_or_else(|e| e.into_inner());
        let _ = writeln!(o, "{v}").and_then(|_| o.flush());
    };
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let msg: Option<Value> = serde_json::from_str(&line).ok();
        // A cancelled call: drop its connection; Trek stops waiting on its behalf.
        if let Some(m) = msg
            .as_ref()
            .filter(|m| m["method"] == "notifications/cancelled")
        {
            let key = m["params"]["requestId"].to_string();
            if let Some((cancelled, handle)) = inflight.lock().unwrap().get_mut(&key) {
                *cancelled = true;
                if let Some(handle) = handle.take() {
                    let _ = handle.shutdown();
                }
            }
            continue;
        }
        let call_of = msg
            .as_ref()
            .filter(|m| m["method"] == "tools/call" && m.get("id").is_some())
            .map(|m| (m["id"].clone(), m["params"].clone()));
        let Some((id, params)) = call_of else {
            if let Some(response) = server.handle_line(&line, &mut tools) {
                let mut o = out.lock().unwrap_or_else(|e| e.into_inner());
                if writeln!(o, "{response}").and_then(|_| o.flush()).is_err() {
                    break;
                }
            }
            continue;
        };
        let name = params["name"].as_str().unwrap_or_default().to_string();
        if !tools.tools().iter().any(|t| t.name == name) {
            write(
                &out,
                &rpc::error_response(id, rpc::INVALID_PARAMS, &format!("Unknown tool: {name}")),
            );
            continue;
        }
        let args = match params.get("arguments") {
            None | Some(Value::Null) => json!({}),
            Some(v @ Value::Object(_)) => v.clone(),
            Some(_) => {
                write(
                    &out,
                    &rpc::error_response(
                        id,
                        rpc::INVALID_PARAMS,
                        "params.arguments must be an object",
                    ),
                );
                continue;
            }
        };
        let key = id.to_string();
        inflight.lock().unwrap().insert(key.clone(), (false, None));
        let (out, inflight, client) = (out.clone(), inflight.clone(), client.clone());
        std::thread::spawn(move || {
            eprintln!("trek-mcp: tools/call {name}");
            let keep = |handle: trek_ipc::Handle| {
                match inflight.lock().unwrap().get_mut(&key) {
                    // Cancelled before it connected.
                    Some((true, _)) => _ = handle.shutdown(),
                    Some((false, slot)) => *slot = Some(handle),
                    None => {}
                }
            };
            let result = call(client.as_ref().as_ref(), &name, &args, Some(&keep));
            // A cancelled request gets no answer (MCP).
            if inflight
                .lock()
                .unwrap()
                .remove(&key)
                .is_some_and(|(cancelled, _)| cancelled)
            {
                return;
            }
            let response = match result {
                Ok(content) => {
                    json!({ "jsonrpc": "2.0", "id": id, "result": { "content": content } })
                }
                Err(message) => {
                    eprintln!("trek-mcp: {name} failed");
                    json!({ "jsonrpc": "2.0", "id": id, "result": { "content": [rpc::text(message)], "isError": true } })
                }
            };
            write(&out, &response);
        });
    }
    eprintln!("trek-mcp: stdin closed, exiting");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_the_shared_tools() {
        let tools = Orchestrate {
            client: None,
            offer: Offer::All,
        };
        let names: Vec<&str> = tools.tools().iter().map(|t| t.name).collect();
        assert_eq!(names, trek_ipc::TOOL_NAMES);
        for word in [
            "delegate_task",
            "start_thread",
            "handoff",
            "read_thread",
            "send_to_thread",
            "transcript_search",
        ] {
            assert!(
                tools.instructions().contains(word),
                "the instructions say when to use {word}"
            );
        }
        // With the sub-agent tools off, only the transcript's, and the secret tools.
        let only = Orchestrate {
            client: None,
            offer: Offer::Transcript,
        };
        let names: Vec<&str> = only.tools().iter().map(|t| t.name).collect();
        let mut expected = vec![trek_ipc::SECRET_TOOL];
        expected.extend(trek_ipc::REFERENCE_TOOLS);
        expected.extend(trek_ipc::TRANSCRIPT_TOOLS);
        assert_eq!(names, expected);
        assert!(!only.instructions().contains("delegate_task"));
        // A lead bot's: the staff's and the transcript's, and no other.
        let lead = Orchestrate {
            client: None,
            offer: Offer::Staff,
        };
        let names: Vec<&str> = lead.tools().iter().map(|t| t.name).collect();
        let expected: Vec<&str> = trek_ipc::staff::TOOL_NAMES
            .into_iter()
            .chain(trek_ipc::TRANSCRIPT_TOOLS)
            .collect();
        assert_eq!(names, expected);
        // With the board on, its two tools and all the usual ones.
        let team = Orchestrate::with_team();
        let names: Vec<&str> = team.tools().iter().map(|t| t.name).collect();
        let expected: Vec<&str> = trek_ipc::team::TOOL_NAMES
            .into_iter()
            .chain(trek_ipc::TOOL_NAMES)
            .collect();
        assert_eq!(names, expected);
        assert!(
            tools
                .tools()
                .iter()
                .all(|t| t.to_json()["inputSchema"]["type"] == "object")
        );
    }

    #[test]
    fn without_trek_calls_say_why() {
        let mut tools = Orchestrate {
            client: None,
            offer: Offer::All,
        };
        let err = tools.call("list_models", &json!({})).unwrap_err();
        assert!(err.contains("only in agents that Trek started"), "{err}");
    }

    #[test]
    fn calls_reach_trek_and_come_back_as_text() {
        use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _};
        // A socket on Unix, a pipe on Windows (named as Trek's are: clients refuse others),
        // listened on as Trek does.
        #[cfg(unix)]
        let path = std::env::temp_dir().join(format!("trek-mcp-orch-{}.sock", std::process::id()));
        #[cfg(windows)]
        let path = trek_ipc::pipe_name(0).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let mut listener = {
            let _enter = rt.enter();
            trek_ipc::server::Listener::bind(&path).unwrap()
        };
        let server = std::thread::spawn(move || {
            rt.block_on(async {
                let (rd, mut w) = tokio::io::split(listener.accept().await.unwrap());
                let mut r = tokio::io::BufReader::new(rd);
                let mut line = String::new();
                r.read_line(&mut line).await.unwrap();
                w.write_all(trek_ipc::encode(&json!({"ok": true})).as_bytes())
                    .await
                    .unwrap();
                line.clear();
                r.read_line(&mut line).await.unwrap();
                let req: Value = serde_json::from_str(&line).unwrap();
                assert_eq!(req["method"], "task_status");
                assert_eq!(req["params"]["id"], "abc");
                w.write_all(
                    trek_ipc::encode(&trek_ipc::reply(
                        &req["id"],
                        Ok(json!({"id": "abc", "status": "done"})),
                    ))
                    .as_bytes(),
                )
                .await
                .unwrap();
            })
        });
        let mut tools = Orchestrate {
            client: Some(trek_ipc::Client {
                socket: path.clone(),
                token: "t".into(),
                session: "s".into(),
            }),
            offer: Offer::All,
        };
        let out = tools.call("task_status", &json!({"id": "abc"})).unwrap();
        let text = out[0]["text"].as_str().unwrap();
        assert!(text.contains(r#""status":"done""#), "{text}");
        server.join().unwrap();
        #[cfg(unix)]
        let _ = std::fs::remove_file(path);
    }
}
