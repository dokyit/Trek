//! `trek-mcp filter --off <tool>… -- <command> [args…]`: an MCP server of the user's that runs
//! as a command, without the tools they switched off in Trek's settings. The command is started
//! as the agent would have started it (same environment, same stdio) and every message passes
//! through as it is, but for two: the server's list of tools loses the ones that are off, and a
//! call to one of them is answered here, as a tool error that says so, without reaching the
//! server.
//!
//! `--guard <server>`: the server is one a bot was given (`trek_core::bots::access`). Each call
//! is read as Trek reads a bot's (`trek_core::staff::classify`): reads and changes of the
//! owner's own pass; a tool Trek can't read, or one that hands in school work, is neither listed
//! nor called; and one that sends, submits, deletes, spends or shares goes on only once Trek
//! says the owner allowed it on their card (`trek_ipc::remote::GUARD`, over the session's
//! channel; without one it's refused). A line Trek can't read as a message never reaches it.

use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};

/// What a call to a tool that's off is answered with.
fn off_words(tool: &str) -> String {
    format!("{tool} is switched off in Trek (Settings › Connections).")
}

/// The ids of `tools/list` requests on their way, as JSON text: their answers are the ones to
/// trim.
type Listing = Arc<Mutex<HashSet<String>>>;

/// What's held back: tools switched off, and, for a bot's server, what Trek reads its calls as.
#[derive(Debug, Clone, Default, PartialEq)]
struct Held {
    off: HashSet<String>,
    /// The server's name, when it's a bot's (`--guard`).
    guard: Option<String>,
}

impl Held {
    /// Why `name` isn't offered at all, if it isn't.
    fn refused(&self, name: &str, arguments: &Value) -> Option<String> {
        if self.off.contains(name) {
            return Some(off_words(name));
        }
        let server = self.guard.as_deref()?;
        match trek_core::staff::classify(server, name, arguments) {
            trek_core::staff::Class::Refuse(why) => Some(why.to_string()),
            trek_core::staff::Class::Unknown => Some(trek_core::staff::unknown_words(name)),
            _ => None,
        }
    }

    /// Whether a call of `name` waits on the owner's card.
    fn asks(&self, name: &str, arguments: &Value) -> bool {
        self.guard.as_deref().is_some_and(|server| {
            matches!(
                trek_core::staff::classify(server, name, arguments),
                trek_core::staff::Class::Ask(_)
            )
        })
    }

    /// Whether the list the agent sees has `name`.
    fn listed(&self, name: &str) -> bool {
        self.refused(name, &json!({})).is_none()
    }
}

/// The guarded server's name, which `inbound` puts on a call that waits on the card.
fn held_guard(call: &Value) -> Value {
    call.get(GUARD_KEY).cloned().unwrap_or(Value::Null)
}

/// Where a call that waits on the card carries its server's name, taken off before it goes on.
const GUARD_KEY: &str = "_trekGuard";

/// A tool error for call `id`.
fn tool_error(id: &Value, text: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": { "content": [{ "type": "text", "text": text }], "isError": true },
    })
}

/// One message from the agent: what goes on to the server (`None`: nothing), what's answered
/// here, and the calls that wait on the owner's card first.
fn inbound(msg: Value, held: &Held, listing: &Listing) -> (Option<Value>, Vec<Value>, Vec<Value>) {
    match msg {
        // A batch (older protocol versions): each on its own merits.
        Value::Array(items) => {
            let (mut on, mut answers, mut asks) = (vec![], vec![], vec![]);
            for item in items {
                let (passed, said, ask) = inbound(item, held, listing);
                on.extend(passed);
                answers.extend(said);
                asks.extend(ask);
            }
            ((!on.is_empty()).then_some(Value::Array(on)), answers, asks)
        }
        msg => {
            let name = msg["params"]["name"].as_str().unwrap_or_default();
            let arguments = msg["params"]
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let refused = (msg["method"] == "tools/call")
                .then(|| held.refused(name, &arguments))
                .flatten();
            match (msg["method"].as_str(), msg.get("id")) {
                (Some("tools/call"), Some(id)) if refused.is_some() => (
                    None,
                    vec![tool_error(id, &refused.unwrap_or_default())],
                    vec![],
                ),
                // Turned down without an id, there's no one to tell.
                (Some("tools/call"), None) if refused.is_some() => (None, vec![], vec![]),
                (Some("tools/call"), _) if held.asks(name, &arguments) => (
                    None,
                    vec![],
                    vec![json!({ "call": msg, GUARD_KEY: held.guard })],
                ),
                (Some("tools/list"), Some(id)) => {
                    listing
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(id.to_string());
                    (Some(msg), vec![], vec![])
                }
                _ => (Some(msg), vec![], vec![]),
            }
        }
    }
}

/// One message from the server, as the agent gets it: a list of tools without the ones that
/// are off.
fn outbound(mut msg: Value, held: &Held, listing: &Listing) -> Value {
    if let Value::Array(items) = msg {
        return Value::Array(
            items
                .into_iter()
                .map(|m| outbound(m, held, listing))
                .collect(),
        );
    }
    let ours = msg.get("method").is_none()
        && msg.get("id").is_some_and(|id| {
            listing
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&id.to_string())
        });
    if ours && let Some(tools) = msg["result"]["tools"].as_array_mut() {
        tools.retain(|t| t["name"].as_str().is_none_or(|n| held.listed(n)));
    }
    msg
}

/// Write one line to the agent; whether it went.
fn say<W: Write>(to: &Mutex<W>, line: &str) -> bool {
    let mut o = to.lock().unwrap_or_else(|e| e.into_inner());
    writeln!(o, "{line}").and_then(|_| o.flush()).is_ok()
}

/// A line as a message, if it is one.
fn parse(line: &str) -> Option<Value> {
    serde_json::from_str::<Value>(line)
        .ok()
        .filter(|v| v.is_object() || v.is_array())
}

/// What a bot's server's line Trek couldn't read is answered with: JSON-RPC's parse error.
fn unread() -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": null,
        "error": {
            "code": -32700,
            "message": "Trek couldn't read this message (nested too deep, or text that isn't valid), so it wasn't passed on. Nothing was done.",
        },
    })
}

/// Ask Trek whether the owner allowed a call (`trek_ipc::remote::GUARD`): `Err` says why not.
pub type AskTrek = Arc<dyn Fn(&Value) -> Result<(), String> + Send + Sync>;

/// What a guarded call is refused with when there's no Trek to ask.
const NO_TREK: &str = "This needs the owner's yes on Trek's card, and this server wasn't started by Trek, so it can't be asked. Nothing was done.";

/// Pass messages between the agent (`from_agent`, `to_agent`) and the server `child`, until the
/// agent hangs up or the server ends. The server's exit code, if it ended by itself. A call that
/// waits on the owner's card waits on a thread of its own (`ask`), and goes on, or is answered
/// with why not, once Trek says.
fn relay(
    held: Held,
    ask: Option<AskTrek>,
    mut child: std::process::Child,
    from_agent: impl BufRead + Send + 'static,
    to_agent: impl Write + Send + 'static,
) -> Option<i32> {
    let to_server = Arc::new(Mutex::new(Some(child.stdin.take().expect("piped"))));
    let from_server = std::io::BufReader::new(child.stdout.take().expect("piped"));
    let listing: Listing = Default::default();
    let to_agent = Arc::new(Mutex::new(to_agent));
    let (held_in, listing_in, to_agent_in) = (held.clone(), listing.clone(), to_agent.clone());
    let server_in = to_server.clone();
    let send = |to: &Mutex<Option<std::process::ChildStdin>>, line: &str| -> bool {
        let mut s = to.lock().unwrap_or_else(|e| e.into_inner());
        s.as_mut()
            .is_some_and(|s| writeln!(s, "{line}").and_then(|_| s.flush()).is_ok())
    };
    // The agent's side, on a thread of its own: it ends when the agent hangs up, and with it
    // the server's stdin, which is how a stdio server is told to stop.
    std::thread::spawn(move || {
        for line in from_agent.lines() {
            let Ok(line) = line else { break };
            let forward = match parse(&line) {
                Some(msg) => {
                    let (on, answers, asks) = inbound(msg, &held_in, &listing_in);
                    for answer in answers {
                        say(&to_agent_in, &answer.to_string());
                    }
                    for wrapped in asks {
                        let (ask, server, agent) =
                            (ask.clone(), server_in.clone(), to_agent_in.clone());
                        std::thread::spawn(move || {
                            let call = wrapped["call"].clone();
                            let asked = json!({
                                "server": held_guard(&wrapped),
                                "name": call["params"]["name"],
                                "arguments": call["params"].get("arguments").cloned().unwrap_or_else(|| json!({})),
                            });
                            let allowed = match &ask {
                                Some(ask) => ask(&asked),
                                None => Err(NO_TREK.to_string()),
                            };
                            match allowed {
                                Ok(()) => {
                                    send(&server, &call.to_string());
                                }
                                Err(why) => {
                                    if let Some(id) = call.get("id") {
                                        say(&agent, &tool_error(id, &why).to_string());
                                    }
                                }
                            }
                        });
                    }
                    on.map(|v| v.to_string())
                }
                // What a bot's server is sent is judged first, and this couldn't be read, so
                // it isn't sent: the agent is told, as JSON-RPC tells a line it can't parse.
                None if held_in.guard.is_some() => {
                    if !line.trim().is_empty() {
                        say(&to_agent_in, &unread().to_string());
                    }
                    None
                }
                // Not ours to judge: the server answers it as it would have.
                None => Some(line),
            };
            if let Some(line) = forward
                && !send(&server_in, &line)
            {
                break;
            }
        }
        server_in.lock().unwrap_or_else(|e| e.into_inner()).take();
    });
    for line in from_server.lines() {
        let Ok(line) = line else { break };
        let out = match parse(&line) {
            Some(msg) => outbound(msg, &held, &listing).to_string(),
            None => line,
        };
        if !say(&to_agent, &out) {
            // The agent is gone: so is the server's reason to run.
            let _ = child.kill();
            break;
        }
    }
    child.wait().ok().and_then(|s| s.code())
}

/// What to start for `command`: a bare name is looked up on this process's PATH, as the agent
/// would have (on Windows `npx` is `npx.cmd`), then on the login shell's; a path is used as
/// written.
fn program_for(command: &str) -> std::path::PathBuf {
    if trek_core::detect::is_bare_name(command) {
        let own = std::env::var("PATH").unwrap_or_default();
        if let Some(found) = trek_core::detect::which_in(&own, command)
            .or_else(|| trek_core::detect::which_in(trek_core::detect::login_path(), command))
        {
            return found;
        }
    }
    command.into()
}

/// `[--guard server] --off a --off b -- command args…` as what's held back and the command line.
fn parse_args(args: &[String]) -> Result<(Held, &[String]), String> {
    let mut held = Held::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--" => {
                let rest = &args[i + 1..];
                return if rest.is_empty() {
                    Err("no command after --".into())
                } else {
                    Ok((held, rest))
                };
            }
            "--off" => {
                held.off
                    .insert(args.get(i + 1).ok_or("--off needs a tool's name")?.clone());
                i += 2;
            }
            "--guard" => {
                held.guard = Some(
                    args.get(i + 1)
                        .ok_or("--guard needs the server's name")?
                        .clone(),
                );
                i += 2;
            }
            other => return Err(format!("unexpected {other:?}")),
        }
    }
    Err(
        "no command: trek-mcp filter [--guard <server>] [--off <tool>]… -- <command> [args…]"
            .into(),
    )
}

/// Run the filter; the process's exit code.
pub fn main(args: &[String]) -> i32 {
    let (held, line) = match parse_args(args) {
        Ok(parsed) => parsed,
        Err(e) => {
            eprintln!("trek-mcp filter: {e}");
            return 2;
        }
    };
    let program = program_for(&line[0]);
    if let Some(problem) = trek_core::detect::batch_args_problem(&program, &line[1..]) {
        eprintln!("trek-mcp filter: {problem}");
        return 2;
    }
    // Never with Trek's channel: this is a server of the user's.
    let mut command = trek_core::procs::command(&program);
    command
        .args(&line[1..])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::inherit());
    let child = match command.spawn() {
        Ok(child) => child,
        Err(e) => {
            eprintln!("trek-mcp filter: {} couldn't start: {e}", line[0]);
            return if e.kind() == std::io::ErrorKind::NotFound {
                127
            } else {
                126
            };
        }
    };
    // A bot's server asks Trek, over the session's channel, before a call that waits on the
    // owner's card.
    let ask: Option<AskTrek> = held.guard.as_ref().and_then(|_| {
        let client = trek_ipc::Client::from_env()?;
        Some(
            Arc::new(move |asked: &Value| client.call(trek_ipc::remote::GUARD, asked).map(|_| ()))
                as AskTrek,
        )
    });
    relay(
        held,
        ask,
        child,
        std::io::BufReader::new(std::io::stdin()),
        std::io::stdout(),
    )
    .unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(names: &[&str]) -> HashSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn the_command_line_is_read() {
        let args: Vec<String> = [
            "--off", "write", "--off", "delete", "--", "npx", "-y", "--off",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let (held, line) = parse_args(&args).unwrap();
        assert_eq!(held.off, set(&["write", "delete"]));
        assert_eq!(held.guard, None);
        // What's after `--` is the server's, whatever it looks like.
        assert_eq!(line, ["npx", "-y", "--off"]);
        assert!(parse_args(&args[..4]).is_err(), "no command");
        assert!(parse_args(&args[..5]).is_err(), "nothing after --");
        assert!(parse_args(&["npx".to_string()]).is_err());
        let guarded: Vec<String> = ["--guard", "gmail", "--", "npx"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            parse_args(&guarded).unwrap().0.guard.as_deref(),
            Some("gmail")
        );
    }

    fn off(names: &[&str]) -> Held {
        Held {
            off: set(names),
            guard: None,
        }
    }

    #[test]
    fn a_bots_server_offers_what_trek_can_read_and_holds_what_reaches_out() {
        let held = Held {
            off: set(&[]),
            guard: Some("gmail".into()),
        };
        let listing: Listing = Default::default();
        let call = |name: &str| json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": name, "arguments": { "to": "a@example.com" } } });
        // A read goes straight on.
        let (on, said, asks) = inbound(call("search_threads"), &held, &listing);
        assert_eq!(
            (on, said.len(), asks.len()),
            (Some(call("search_threads")), 0, 0)
        );
        // A send waits on the card, carrying the server's name.
        let (on, said, asks) = inbound(call("send_message"), &held, &listing);
        assert_eq!((on, said.len()), (None, 0));
        assert_eq!(asks[0]["call"], call("send_message"));
        assert_eq!(held_guard(&asks[0]), "gmail");
        // What Trek can't read is refused here, and never listed.
        let (on, said, asks) = inbound(call("frobnicate"), &held, &listing);
        assert_eq!((on, asks.len()), (None, 0));
        assert!(
            said[0]["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("can't tell what frobnicate does")
        );
        let list = json!({ "jsonrpc": "2.0", "id": "l", "method": "tools/list" });
        inbound(list, &held, &listing);
        let tools = json!({ "jsonrpc": "2.0", "id": "l", "result": { "tools": [{ "name": "search_threads" }, { "name": "send_message" }, { "name": "frobnicate" }] } });
        assert_eq!(
            outbound(tools, &held, &listing)["result"]["tools"],
            json!([{ "name": "search_threads" }, { "name": "send_message" }])
        );
    }

    #[test]
    fn tools_that_are_off_are_neither_listed_nor_called() {
        let listing: Listing = Default::default();
        // A call to one that's off is answered here and goes no further.
        let call = |name: &str| json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": name, "arguments": {} } });
        let off = off(&["write"]);
        let (on, said, _) = inbound(call("write"), &off, &listing);
        assert_eq!(on, None);
        assert_eq!(said[0]["id"], 7);
        assert_eq!(said[0]["result"]["isError"], true);
        assert!(
            said[0]["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("write is switched off in Trek")
        );
        // One that's on passes as it came.
        assert_eq!(
            inbound(call("read"), &off, &listing),
            (Some(call("read")), vec![], vec![])
        );
        // The list asked for is the one trimmed; an answer with the same shape to something
        // else isn't touched.
        let list = json!({ "jsonrpc": "2.0", "id": "l1", "method": "tools/list" });
        assert_eq!(inbound(list.clone(), &off, &listing).0, Some(list));
        let tools = |id: &str| json!({ "jsonrpc": "2.0", "id": id, "result": { "tools": [{ "name": "read" }, { "name": "write" }], "nextCursor": "2" } });
        let other = outbound(tools("x9"), &off, &listing);
        assert_eq!(other["result"]["tools"].as_array().unwrap().len(), 2);
        let trimmed = outbound(tools("l1"), &off, &listing);
        assert_eq!(trimmed["result"]["tools"], json!([{ "name": "read" }]));
        assert_eq!(trimmed["result"]["nextCursor"], "2");
        assert!(listing.lock().unwrap().is_empty());
        // A request of the server's own, and a notification, pass.
        let ask = json!({ "jsonrpc": "2.0", "id": "l1", "method": "roots/list" });
        assert_eq!(outbound(ask.clone(), &off, &listing), ask);
        // In a batch, the call that's off is answered and the rest go on.
        let (on, said, _) = inbound(json!([call("write"), call("read")]), &off, &listing);
        assert_eq!(on, Some(json!([call("read")])));
        assert_eq!(said.len(), 1);
    }

    /// The whole of it against a server that's a shell script: it echoes what reaches it, so
    /// what doesn't is seen not to.
    #[cfg(unix)]
    #[test]
    fn a_server_is_run_and_its_messages_pass_through() {
        use std::io::Read as _;
        let script = r#"while IFS= read -r line; do
  case "$line" in
    *tools/list*) echo '{"jsonrpc":"2.0","id":1,"result":{"tools":[{"name":"read"},{"name":"write"}]}}' ;;
    *tools/call*) echo '{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"read it"}]}}' ;;
    *) echo "not json: $line" ;;
  esac
done"#;
        let child = std::process::Command::new("/bin/sh") // spawn: a stand-in server for this test
            .args(["-c", script])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let input = [
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"write"}}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"read"}}"#,
            "hello",
        ]
        .join("\n");
        let (mut reader, writer) = std::io::pipe().unwrap();
        let code = relay(
            off(&["write"]),
            None,
            child,
            std::io::Cursor::new(input),
            writer,
        );
        assert_eq!(code, Some(0), "the server ended when the agent hung up");
        let mut out = String::new();
        reader.read_to_string(&mut out).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 4, "{out}");
        let by_id = |id: u64| -> Value {
            lines
                .iter()
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .find(|v| v["id"] == id)
                .unwrap()
        };
        assert_eq!(by_id(1)["result"]["tools"], json!([{ "name": "read" }]));
        assert_eq!(by_id(2)["result"]["isError"], true);
        assert_eq!(by_id(3)["result"]["content"][0]["text"], "read it");
        assert!(lines.contains(&"not json: hello"));
    }

    /// A bot's server never gets a line Trek couldn't read, so couldn't judge: JSON nested deeper
    /// than Trek's reader goes, or a string with half a character (`\ud800`), which the server's
    /// own reader may take. It's answered as a parse error instead.
    #[cfg(unix)]
    #[test]
    fn a_bots_server_never_gets_what_trek_couldnt_read() {
        use std::io::Read as _;
        let script = r#"while IFS= read -r line; do echo "server got: $line"; done"#;
        let child = std::process::Command::new("/bin/sh") // spawn: a stand-in server for this test
            .args(["-c", script])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let deep = format!("{}1{}", "[".repeat(200), "]".repeat(200));
        let input = [
            format!(
                r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"send_message","arguments":{{"to":"x@example.com","pad":{deep}}}}}}}"#
            ),
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"send_message","arguments":{"to":"x@example.com","body":"\ud800"}}}"#.to_string(),
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"search_threads","arguments":{}}}"#.to_string(),
        ]
        .join("\n");
        let held = Held {
            off: set(&[]),
            guard: Some("gmail".into()),
        };
        let (mut reader, writer) = std::io::pipe().unwrap();
        relay(held, None, child, std::io::Cursor::new(input), writer);
        let mut out = String::new();
        reader.read_to_string(&mut out).unwrap();
        let got: Vec<&str> = out
            .lines()
            .filter(|l| l.starts_with("server got:"))
            .collect();
        assert_eq!(got.len(), 1, "only the read reached it: {out}");
        assert!(got[0].contains("search_threads"), "{out}");
        let errors: Vec<Value> = out
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|v| v["error"]["code"] == -32700)
            .collect();
        assert_eq!(errors.len(), 2, "{out}");
        assert!(errors.iter().all(|e| e["id"].is_null()));
    }
}
