//! JSON-RPC 2.0 / MCP dispatch, independent of the tool family.

use serde_json::{Value, json};

pub const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];
pub const LATEST_PROTOCOL_VERSION: &str = "2025-06-18";

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;

/// Result of a tool call: MCP content blocks, or an error message that is
/// reported to the model as `isError: true`.
pub type ToolResult = Result<Vec<Value>, String>;

/// One MCP tool definition.
pub struct ToolDef {
    pub name: &'static str,
    pub description: &'static str,
    pub input_schema: Value,
}

impl ToolDef {
    pub fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "description": self.description,
            "inputSchema": self.input_schema,
        })
    }
}

/// A family of tools served by one `trek-mcp <family>` process.
pub trait ToolSet {
    fn family(&self) -> &'static str;
    fn instructions(&self) -> &'static str;
    fn tools(&self) -> Vec<ToolDef>;
    /// Run a tool. Only called with names returned by [`ToolSet::tools`].
    fn call(&mut self, name: &str, args: &Value) -> ToolResult;
    /// Whether [`ToolSet::tools`] can change while the server runs (MCP `listChanged`).
    fn tools_can_change(&self) -> bool {
        false
    }
    /// Whether the tools changed since this was last asked: the server then tells the client
    /// (`notifications/tools/list_changed`), which lists them again.
    fn take_tools_changed(&mut self) -> bool {
        false
    }
    /// Called once a call's answer has been written: what the family still has to do that the
    /// agent needn't wait for. `waiting` says whether the next request has arrived, which is
    /// when to leave the rest for after that one's answer.
    fn after_reply(&mut self, _waiting: &mut dyn FnMut() -> bool) {}
}

/// The notification that the tool list changed, as a line to write.
pub fn tools_changed_line() -> String {
    json!({ "jsonrpc": "2.0", "method": "notifications/tools/list_changed" }).to_string()
}

pub fn text(s: impl Into<String>) -> Value {
    json!({ "type": "text", "text": s.into() })
}

#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
pub fn image_png(base64: String) -> Value {
    json!({ "type": "image", "data": base64, "mimeType": "image/png" })
}

#[derive(Default)]
pub struct Server {
    pub initialized: bool,
    pub protocol_version: Option<String>,
}

impl Server {
    pub fn new() -> Self {
        Self::default()
    }

    /// Handle one line of input. Returns the serialized response line, if any
    /// (notifications produce no response).
    pub fn handle_line(&mut self, line: &str, tools: &mut dyn ToolSet) -> Option<String> {
        let msg: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                return Some(
                    error_response(Value::Null, PARSE_ERROR, &format!("Parse error: {e}"))
                        .to_string(),
                );
            }
        };
        match msg {
            // JSON-RPC batch (allowed by protocol 2025-03-26).
            Value::Array(items) => {
                if items.is_empty() {
                    return Some(
                        error_response(Value::Null, INVALID_REQUEST, "Empty batch").to_string(),
                    );
                }
                let responses: Vec<Value> = items
                    .into_iter()
                    .filter_map(|m| self.handle_message(m, tools))
                    .collect();
                if responses.is_empty() {
                    None
                } else {
                    Some(Value::Array(responses).to_string())
                }
            }
            other => self.handle_message(other, tools).map(|v| v.to_string()),
        }
    }

    pub fn handle_message(&mut self, msg: Value, tools: &mut dyn ToolSet) -> Option<Value> {
        let Some(obj) = msg.as_object() else {
            return Some(error_response(
                Value::Null,
                INVALID_REQUEST,
                "Request must be an object",
            ));
        };
        let id = obj.get("id").cloned();
        let Some(method) = obj.get("method").and_then(Value::as_str) else {
            // A response from the client (we never send requests) or garbage.
            if obj.contains_key("result") || obj.contains_key("error") {
                return None;
            }
            return Some(error_response(
                id.unwrap_or(Value::Null),
                INVALID_REQUEST,
                "Missing method",
            ));
        };
        let params = obj.get("params").cloned().unwrap_or(Value::Null);

        // Notifications: no id, never answered.
        let Some(id) = id else {
            match method {
                "notifications/initialized" => self.initialized = true,
                "notifications/cancelled" => {}
                other => eprintln!("trek-mcp: ignoring notification {other}"),
            }
            return None;
        };

        let outcome: Result<Value, (i64, String)> = match method {
            "initialize" => Ok(self.initialize(&params, tools)),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({
                "tools": tools.tools().iter().map(ToolDef::to_json).collect::<Vec<_>>()
            })),
            "tools/call" => self.call_tool(&params, tools),
            // Answer the optional list methods with empty sets so clients that
            // probe them regardless of capabilities don't log errors.
            "resources/list" => Ok(json!({ "resources": [] })),
            "resources/templates/list" => Ok(json!({ "resourceTemplates": [] })),
            "prompts/list" => Ok(json!({ "prompts": [] })),
            other => Err((METHOD_NOT_FOUND, format!("Method not found: {other}"))),
        };
        Some(match outcome {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err((code, message)) => error_response(id, code, &message),
        })
    }

    fn initialize(&mut self, params: &Value, tools: &dyn ToolSet) -> Value {
        let requested = params.get("protocolVersion").and_then(Value::as_str);
        let version = negotiate_version(requested);
        self.protocol_version = Some(version.to_string());
        json!({
            "protocolVersion": version,
            "capabilities": { "tools": if tools.tools_can_change() {
                json!({ "listChanged": true })
            } else {
                json!({})
            } },
            "serverInfo": {
                "name": "trek",
                "title": format!("Trek {}", tools.family()),
                "version": env!("CARGO_PKG_VERSION"),
            },
            "instructions": tools.instructions(),
        })
    }

    fn call_tool(
        &mut self,
        params: &Value,
        tools: &mut dyn ToolSet,
    ) -> Result<Value, (i64, String)> {
        let name = params.get("name").and_then(Value::as_str).ok_or((
            INVALID_PARAMS,
            "tools/call requires params.name".to_string(),
        ))?;
        if !tools.tools().iter().any(|t| t.name == name) {
            return Err((INVALID_PARAMS, format!("Unknown tool: {name}")));
        }
        let mut args = match params.get("arguments") {
            None | Some(Value::Null) => json!({}),
            Some(v @ Value::Object(_)) => v.clone(),
            Some(_) => {
                return Err((
                    INVALID_PARAMS,
                    "params.arguments must be an object".to_string(),
                ));
            }
        };
        // Names and shapes agents guess (`script` for `js`, numbers as strings…), as the tool
        // reads them.
        trek_ipc::args::normalize(name, &mut args);
        eprintln!("trek-mcp: tools/call {name}");
        let started = std::time::Instant::now();
        let outcome = tools.call(name, &args);
        timing::note(tools.family(), name, started.elapsed(), &outcome);
        Ok(match outcome {
            Ok(content) => json!({ "content": content }),
            Err(message) => {
                eprintln!("trek-mcp: {name} failed: {message}");
                json!({ "content": [text(message)], "isError": true })
            }
        })
    }
}

/// How long each tool call took, for measuring (`bench/computer-use`): with `TREK_MCP_TIMING`
/// naming a file, every call adds a line of JSON to it (when it ended, the family and tool, the
/// milliseconds it took, whether it failed, how much text and image it answered with, and how
/// long the parts of it that a family times took: `part`).
/// Nothing of what was asked or answered is written, and without the variable nothing is.
pub mod timing {
    use super::ToolResult;
    use serde_json::{Value, json};
    use std::cell::RefCell;
    use std::io::Write as _;
    use std::time::{Duration, Instant};

    pub const ENV: &str = "TREK_MCP_TIMING";

    thread_local! {
        /// The parts timed since the last call's line: what, how long in all, how many times.
        static PARTS: RefCell<Vec<(&'static str, Duration, u32)>> = const { RefCell::new(vec![]) };
    }

    /// Does `work`, a part of the call called `what` ("read", "picture"), and adds its time to
    /// the call's line. Parts don't hold one another, so what they add up to is time the call
    /// spent, and the rest of it is everything else.
    pub fn part<T>(what: &'static str, work: impl FnOnce() -> T) -> T {
        let started = Instant::now();
        let done = work();
        let took = started.elapsed();
        PARTS.with_borrow_mut(|parts| match parts.iter_mut().find(|p| p.0 == what) {
            Some(p) => {
                p.1 += took;
                p.2 += 1;
            }
            None => parts.push((what, took, 1)),
        });
        done
    }

    /// The line for one call.
    pub fn line(family: &str, tool: &str, took: Duration, outcome: &ToolResult) -> Value {
        let (mut text, mut image) = (0, 0);
        match outcome {
            Ok(content) => {
                for block in content {
                    text += block
                        .get("text")
                        .and_then(Value::as_str)
                        .map_or(0, str::len);
                    image += block
                        .get("data")
                        .and_then(Value::as_str)
                        .map_or(0, str::len);
                }
            }
            Err(message) => text = message.len(),
        }
        json!({
            "family": family,
            "tool": tool,
            "ms": (took.as_secs_f64() * 1000.0).round(),
            "error": outcome.is_err(),
            "text_bytes": text,
            "image_base64_bytes": image,
        })
    }

    pub fn note(family: &str, tool: &str, took: Duration, outcome: &ToolResult) {
        let parts = PARTS.take();
        let Some(path) = std::env::var_os(ENV).filter(|p| !p.is_empty()) else {
            return;
        };
        let mut line = line(family, tool, took, outcome);
        if !parts.is_empty() {
            line["parts"] = parts
                .iter()
                .map(|(what, took, times)| {
                    let ms = (took.as_secs_f64() * 1000.0).round();
                    (what.to_string(), json!([ms, times]))
                })
                .collect();
        }
        line["ended_unix_ms"] = json!(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64)
        );
        line["pid"] = json!(std::process::id());
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            // One write a line: several servers can share the file.
            let _ = file.write_all(format!("{line}\n").as_bytes());
        }
    }
}

pub fn negotiate_version(requested: Option<&str>) -> &'static str {
    requested
        .and_then(|r| {
            SUPPORTED_PROTOCOL_VERSIONS
                .iter()
                .find(|v| **v == r)
                .copied()
        })
        .unwrap_or(LATEST_PROTOCOL_VERSION)
}

pub fn error_response(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

// ---- argument helpers shared by tool families ----
// Computer use (macOS and Windows) and the Simulator (macOS) take points and images; `orchestrate`
// doesn't.

#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
pub fn arg_f64(args: &Value, key: &str) -> Result<f64, String> {
    args.get(key)
        .and_then(Value::as_f64)
        .ok_or_else(|| format!("Missing or non-numeric argument `{key}`"))
}

#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
pub fn opt_f64(args: &Value, key: &str) -> Result<Option<f64>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .map(Some)
            .ok_or_else(|| format!("Argument `{key}` must be a number")),
    }
}

#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
pub fn arg_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Missing or non-string argument `{key}`"))
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn opt_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
}

/// Read `{x, y}` from `args[key]`.
#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
pub fn arg_point(args: &Value, key: &str) -> Result<(f64, f64), String> {
    let p = args
        .get(key)
        .ok_or_else(|| format!("Missing argument `{key}` ({{x, y}})"))?;
    Ok((
        arg_f64(p, "x").map_err(|e| format!("{key}: {e}"))?,
        arg_f64(p, "y").map_err(|e| format!("{key}: {e}"))?,
    ))
}

#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
pub fn point_schema(desc: &str) -> Value {
    json!({
        "type": "object",
        "description": desc,
        "properties": { "x": { "type": "number" }, "y": { "type": "number" } },
        "required": ["x", "y"],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Echo;
    impl ToolSet for Echo {
        fn family(&self) -> &'static str {
            "test"
        }
        fn instructions(&self) -> &'static str {
            "test tools"
        }
        fn tools(&self) -> Vec<ToolDef> {
            vec![
                ToolDef {
                    name: "echo",
                    description: "Echo `text` back",
                    input_schema: json!({"type":"object","properties":{"text":{"type":"string"}},"required":["text"]}),
                },
                ToolDef {
                    name: "fail",
                    description: "Always fails",
                    input_schema: json!({"type":"object","properties":{}}),
                },
            ]
        }
        fn call(&mut self, name: &str, args: &Value) -> ToolResult {
            match name {
                "echo" => Ok(vec![text(arg_str(args, "text")?)]),
                _ => Err("boom".into()),
            }
        }
    }

    /// A tool that answers with the arguments it was given, under a name agents guess for.
    struct Seen;
    impl ToolSet for Seen {
        fn family(&self) -> &'static str {
            "test"
        }
        fn instructions(&self) -> &'static str {
            "test tools"
        }
        fn tools(&self) -> Vec<ToolDef> {
            vec![ToolDef {
                name: "watch_video",
                description: "Says its arguments",
                input_schema: json!({"type":"object","properties":{"source":{"type":"string"}},"required":["source"]}),
            }]
        }
        fn call(&mut self, _name: &str, args: &Value) -> ToolResult {
            Ok(vec![text(args.to_string())])
        }
    }

    #[test]
    fn a_tool_gets_its_arguments_under_the_names_it_reads() {
        let mut s = Server::new();
        let line = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"watch_video","arguments":{"url":"https://x.com/a/status/1","fps":"2"}}});
        let r: Value =
            serde_json::from_str(&s.handle_line(&line.to_string(), &mut Seen).unwrap()).unwrap();
        let args: Value =
            serde_json::from_str(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(
            args,
            json!({"source": "https://x.com/a/status/1", "fps": 2})
        );
        assert!(r["result"].get("isError").is_none());
    }

    fn roundtrip(server: &mut Server, line: &str) -> Option<Value> {
        server
            .handle_line(line, &mut Echo)
            .map(|s| serde_json::from_str(&s).expect("server emits valid JSON"))
    }

    #[test]
    fn initialize_echoes_supported_version() {
        let mut s = Server::new();
        for v in SUPPORTED_PROTOCOL_VERSIONS {
            let line = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":v,"capabilities":{},"clientInfo":{"name":"t","version":"0"}}});
            let r = roundtrip(&mut s, &line.to_string()).unwrap();
            assert_eq!(r["id"], 1);
            assert_eq!(r["result"]["protocolVersion"], *v);
            assert_eq!(r["result"]["serverInfo"]["name"], "trek");
            assert!(r["result"]["capabilities"]["tools"].is_object());
        }
    }

    #[test]
    fn initialize_falls_back_to_latest() {
        let mut s = Server::new();
        let r = roundtrip(
            &mut s,
            r#"{"jsonrpc":"2.0","id":"a","method":"initialize","params":{"protocolVersion":"1999-01-01"}}"#,
        )
        .unwrap();
        assert_eq!(r["id"], "a");
        assert_eq!(r["result"]["protocolVersion"], LATEST_PROTOCOL_VERSION);
    }

    #[test]
    fn notifications_get_no_response() {
        let mut s = Server::new();
        assert!(
            roundtrip(
                &mut s,
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
            )
            .is_none()
        );
        assert!(s.initialized);
        assert!(
            roundtrip(
                &mut s,
                r#"{"jsonrpc":"2.0","method":"notifications/whatever"}"#
            )
            .is_none()
        );
    }

    #[test]
    fn ping_and_unknown_method() {
        let mut s = Server::new();
        let r = roundtrip(&mut s, r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#).unwrap();
        assert_eq!(r["result"], json!({}));
        let r = roundtrip(
            &mut s,
            r#"{"jsonrpc":"2.0","id":8,"method":"sampling/createMessage"}"#,
        )
        .unwrap();
        assert_eq!(r["error"]["code"], METHOD_NOT_FOUND);
        assert_eq!(r["id"], 8);
    }

    #[test]
    fn a_timing_line_says_how_long_and_how_much_but_not_what() {
        let took = std::time::Duration::from_micros(12_400);
        let answered: ToolResult = Ok(vec![
            image_png("QUJDRA==".into()),
            text("Screenshot of a window"),
        ]);
        assert_eq!(
            timing::line("computer", "screenshot", took, &answered),
            json!({
                "family": "computer",
                "tool": "screenshot",
                "ms": 12.0,
                "error": false,
                "text_bytes": 22,
                "image_base64_bytes": 8,
            })
        );
        let refused: ToolResult = Err("Nothing was done.".into());
        let line = timing::line("computer", "press", took, &refused);
        assert_eq!(line["error"], true);
        assert_eq!(line["text_bytes"], 17);
        // Nothing asked or answered is in it, only sizes.
        assert!(!line.to_string().contains("Nothing was done"));
    }

    #[test]
    fn parse_error() {
        let mut s = Server::new();
        let r = roundtrip(&mut s, "{not json").unwrap();
        assert_eq!(r["error"]["code"], PARSE_ERROR);
        assert_eq!(r["id"], Value::Null);
    }

    #[test]
    fn tools_list_has_schemas() {
        let mut s = Server::new();
        let r = roundtrip(&mut s, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#).unwrap();
        let tools = r["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0]["name"], "echo");
        assert_eq!(tools[0]["inputSchema"]["type"], "object");
    }

    #[test]
    fn tools_call_success_error_and_unknown() {
        let mut s = Server::new();
        let r = roundtrip(
            &mut s,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"echo","arguments":{"text":"hi"}}}"#,
        )
        .unwrap();
        assert_eq!(
            r["result"]["content"][0],
            json!({"type":"text","text":"hi"})
        );
        assert!(r["result"].get("isError").is_none());

        let r = roundtrip(
            &mut s,
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"echo","arguments":{}}}"#,
        )
        .unwrap();
        assert_eq!(r["result"]["isError"], true);

        let r = roundtrip(
            &mut s,
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"fail"}}"#,
        )
        .unwrap();
        assert_eq!(r["result"]["isError"], true);
        assert_eq!(r["result"]["content"][0]["text"], "boom");

        let r = roundtrip(
            &mut s,
            r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"nope"}}"#,
        )
        .unwrap();
        assert_eq!(r["error"]["code"], INVALID_PARAMS);
    }

    #[test]
    fn batch_requests() {
        let mut s = Server::new();
        let r = roundtrip(
            &mut s,
            r#"[{"jsonrpc":"2.0","id":1,"method":"ping"},{"jsonrpc":"2.0","method":"notifications/initialized"},{"jsonrpc":"2.0","id":2,"method":"nope"}]"#,
        )
        .unwrap();
        let arr = r.as_array().unwrap();
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[0]["id"], 1);
        assert_eq!(arr[1]["error"]["code"], METHOD_NOT_FOUND);
    }

    #[test]
    fn client_responses_are_ignored() {
        let mut s = Server::new();
        assert!(roundtrip(&mut s, r#"{"jsonrpc":"2.0","id":9,"result":{}}"#).is_none());
    }
}
