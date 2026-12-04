//! `trek-mcp filter --off <tool>… -- <command> [args…]`: an MCP server of the user's that runs
//! as a command, without the tools they switched off in Trek's settings. The command is started
//! as the agent would have started it (same environment, same stdio) and every message passes
//! through as it is, but for two: the server's list of tools loses the ones that are off, and a
//! call to one of them is answered here, as a tool error that says so, without reaching the
//! server.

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

/// One message from the agent: what goes on to the server (`None`: nothing), and what's
/// answered here.
fn inbound(msg: Value, off: &HashSet<String>, listing: &Listing) -> (Option<Value>, Vec<Value>) {
    match msg {
        // A batch (older protocol versions): each on its own merits.
        Value::Array(items) => {
            let (mut on, mut answers) = (vec![], vec![]);
            for item in items {
                let (passed, said) = inbound(item, off, listing);
                on.extend(passed);
                answers.extend(said);
            }
            ((!on.is_empty()).then_some(Value::Array(on)), answers)
        }
        msg => {
            let name = msg["params"]["name"].as_str().unwrap_or_default();
            match (msg["method"].as_str(), msg.get("id")) {
                (Some("tools/call"), Some(id)) if off.contains(name) => (
                    None,
                    vec![json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": { "content": [{ "type": "text", "text": off_words(name) }], "isError": true },
                    })],
                ),
                // Turned down without an id, there's no one to tell.
                (Some("tools/call"), None) if off.contains(name) => (None, vec![]),
                (Some("tools/list"), Some(id)) => {
                    listing
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(id.to_string());
                    (Some(msg), vec![])
                }
                _ => (Some(msg), vec![]),
            }
        }
    }
}

/// One message from the server, as the agent gets it: a list of tools without the ones that
/// are off.
fn outbound(mut msg: Value, off: &HashSet<String>, listing: &Listing) -> Value {
    if let Value::Array(items) = msg {
        return Value::Array(
            items
                .into_iter()
                .map(|m| outbound(m, off, listing))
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
        tools.retain(|t| !t["name"].as_str().is_some_and(|n| off.contains(n)));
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

/// Pass messages between the agent (`from_agent`, `to_agent`) and the server `child`, until the
/// agent hangs up or the server ends. The server's exit code, if it ended by itself.
fn relay(
    off: HashSet<String>,
    mut child: std::process::Child,
    from_agent: impl BufRead + Send + 'static,
    to_agent: impl Write + Send + 'static,
) -> Option<i32> {
    let mut to_server = child.stdin.take().expect("piped");
    let from_server = std::io::BufReader::new(child.stdout.take().expect("piped"));
    let listing: Listing = Default::default();
    let to_agent = Arc::new(Mutex::new(to_agent));
    let (off_in, listing_in, to_agent_in) = (off.clone(), listing.clone(), to_agent.clone());
    // The agent's side, on a thread of its own: it ends when the agent hangs up, and with it
    // the server's stdin, which is how a stdio server is told to stop.
    std::thread::spawn(move || {
        for line in from_agent.lines() {
            let Ok(line) = line else { break };
            let forward = match parse(&line) {
                Some(msg) => {
                    let (on, answers) = inbound(msg, &off_in, &listing_in);
                    for answer in answers {
                        say(&to_agent_in, &answer.to_string());
                    }
                    on.map(|v| v.to_string())
                }
                // Not ours to judge: the server answers it as it would have.
                None => Some(line),
            };
            if let Some(line) = forward
                && writeln!(to_server, "{line}")
                    .and_then(|_| to_server.flush())
                    .is_err()
            {
                break;
            }
        }
        drop(to_server);
    });
    for line in from_server.lines() {
        let Ok(line) = line else { break };
        let out = match parse(&line) {
            Some(msg) => outbound(msg, &off, &listing).to_string(),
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

/// `--off a --off b -- command args…` as the tools that are off and the command line.
fn parse_args(args: &[String]) -> Result<(HashSet<String>, &[String]), String> {
    let mut off = HashSet::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--" => {
                let rest = &args[i + 1..];
                return if rest.is_empty() {
                    Err("no command after --".into())
                } else {
                    Ok((off, rest))
                };
            }
            "--off" => {
                off.insert(args.get(i + 1).ok_or("--off needs a tool's name")?.clone());
                i += 2;
            }
            other => return Err(format!("unexpected {other:?}")),
        }
    }
    Err("no command: trek-mcp filter [--off <tool>]… -- <command> [args…]".into())
}

/// Run the filter; the process's exit code.
pub fn main(args: &[String]) -> i32 {
    let (off, line) = match parse_args(args) {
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
    relay(
        off,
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
        let (off, line) = parse_args(&args).unwrap();
        assert_eq!(off, set(&["write", "delete"]));
        // What's after `--` is the server's, whatever it looks like.
        assert_eq!(line, ["npx", "-y", "--off"]);
        assert!(parse_args(&args[..4]).is_err(), "no command");
        assert!(parse_args(&args[..5]).is_err(), "nothing after --");
        assert!(parse_args(&["npx".to_string()]).is_err());
    }

    #[test]
    fn tools_that_are_off_are_neither_listed_nor_called() {
        let off = set(&["write"]);
        let listing: Listing = Default::default();
        // A call to one that's off is answered here and goes no further.
        let call = |name: &str| json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": name, "arguments": {} } });
        let (on, said) = inbound(call("write"), &off, &listing);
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
            (Some(call("read")), vec![])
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
        let (on, said) = inbound(json!([call("write"), call("read")]), &off, &listing);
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
        let code = relay(set(&["write"]), child, std::io::Cursor::new(input), writer);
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
}
