//! Checking that an MCP server works, the way an agent would start talking to it: `initialize`,
//! `notifications/initialized`, then `tools/list`. A stdio server is started for the check and
//! ended after it; a remote one is sent the same over streamable HTTP.

use crate::{McpServer, McpTransport, ProtocolLines, StderrTail};
use serde_json::{Value, json};
use std::time::Duration;
use trek_i18n::{Said, said};

/// How long a command gets: `npx`/`uvx` may be fetching the package on a first run.
pub const STDIO_TIMEOUT: Duration = Duration::from_secs(20);
/// How long a remote server gets for the whole exchange.
pub const HTTP_TIMEOUT: Duration = Duration::from_secs(10);

const PROTOCOL_VERSION: &str = "2025-06-18";
/// The most pages of tools read (a server that keeps handing out cursors isn't followed forever).
pub(crate) const MAX_PAGES: usize = 20;

/// The names of the tools `server` offers, or why it couldn't be asked, in words for Settings.
pub async fn list_tools(server: &McpServer) -> Result<Vec<String>, Said> {
    list_tools_within(server, STDIO_TIMEOUT).await
}

/// The same, with `limit` for a command whose first start fetches more than most.
pub async fn list_tools_within(server: &McpServer, limit: Duration) -> Result<Vec<String>, Said> {
    match &server.transport {
        McpTransport::Stdio { command, args, env } => stdio(command, args, env, limit).await,
        McpTransport::Http { url, headers } => http(url, headers).await,
    }
}

pub(crate) fn initialize() -> Value {
    json!({ "protocolVersion": PROTOCOL_VERSION, "capabilities": {}, "clientInfo": { "name": "Trek", "version": env!("CARGO_PKG_VERSION") } })
}

/// The most of an error's message that's passed on.
const SAID_MAX: usize = 1_000;
/// The most of a refusal's body that's read for one.
const BODY_MAX: usize = 64 * 1024;

/// A JSON-RPC error's message, as the server put it.
fn said(error: &Value, headers: &[(String, String)]) -> Said {
    let message = error["message"].as_str().unwrap_or("an error");
    said!("agent-update-it-said", words = tidy(message, headers))
}

/// A server's own words on one line, for a person and an agent to read: without what `headers`
/// sent it (a server may say the token back that it turned down), or anything else that looks
/// like a secret.
fn tidy(words: &str, headers: &[(String, String)]) -> String {
    let mut out = words.split_whitespace().collect::<Vec<_>>().join(" ");
    for (_, value) in headers {
        // The whole value, and a token without its scheme ("Bearer …").
        for secret in [value.as_str(), value.rsplit(' ').next().unwrap_or_default()] {
            if secret.len() >= 6 {
                out = out.replace(secret, "[hidden]");
            }
        }
    }
    let out =
        trek_core::session_secrets::scrub(&out, &trek_core::session_secrets::known()).into_owned();
    let out = trek_core::scrub::redact_secrets(&out);
    crate::clip(&trek_core::approval_text::shown(&out), SAID_MAX)
}

/// What a refusal's body says: its message, and the protocol's own code and details when it's
/// a JSON-RPC error. Bodies come as JSON, as an event with JSON in it, or as a line of text.
fn refusal(
    body: &str,
    html: bool,
    headers: &[(String, String)],
) -> (Option<String>, Option<i64>, Value) {
    let json = serde_json::from_str::<Value>(body).ok().or_else(|| {
        let data: String = (body.lines())
            .filter_map(|l| l.strip_prefix("data:"))
            .collect();
        serde_json::from_str(&data).ok()
    });
    let Some(json) = json else {
        let line = body.trim();
        let plain =
            !html && !line.is_empty() && !line.starts_with(['<', '{', '[']) && line.len() <= 300;
        return (plain.then(|| tidy(line, headers)), None, Value::Null);
    };
    let json = match json {
        Value::Array(mut all) if !all.is_empty() => all.swap_remove(0),
        other => other,
    };
    let error = &json["error"];
    let words = [
        &error["message"],
        &json["error_description"],
        &json["message"],
        &json["detail"],
        error,
    ];
    let words = (words.iter())
        .filter_map(|w| w.as_str())
        .find(|w| !w.trim().is_empty());
    (
        words.map(|w| tidy(w, headers)),
        error["code"].as_i64(),
        error["data"].clone(),
    )
}

/// Tool names out of one `tools/list` result, and the cursor of the next page.
fn page(result: &Value) -> (Vec<String>, Option<String>) {
    let names = result["tools"]
        .as_array()
        .map(|t| {
            t.iter()
                .filter_map(|t| t["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    (
        names,
        result["nextCursor"]
            .as_str()
            .filter(|c| !c.is_empty())
            .map(str::to_string),
    )
}

async fn stdio(
    command: &str,
    args: &[String],
    env: &[(String, String)],
    limit: Duration,
) -> Result<Vec<String>, Said> {
    use std::process::Stdio;
    // A name is looked up the way the PATH the server gets would (on Windows `npx` is `npx.cmd`),
    // a path used as written. A `.cmd` can't be given every argument, which they hear.
    let program = program_for(command, env);
    if let Some(problem) = trek_core::detect::batch_args_problem(&program, args) {
        return Err(problem.into());
    }
    let mut cmd = trek_core::procs::async_command(&program);
    // The login shell's PATH (where npx and uvx are), unless the server sets its own.
    cmd.args(args)
        .env("PATH", trek_core::detect::login_path())
        .envs(env.iter().map(|(k, v)| (k, v)));
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = crate::spawn_group(&mut cmd).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => {
            said!("mcp-why-not-on-path", command = command)
        }
        std::io::ErrorKind::PermissionDenied => {
            said!("mcp-why-denied", command = command)
        }
        _ => said!(
            "mcp-why-not-started",
            command = command,
            error = e.to_string()
        ),
    })?;
    let tail = StderrTail::capture(child.stderr.take().expect("piped"), "mcp-check");
    let (stdin, stdout) = (
        child.stdin.take().expect("piped"),
        child.stdout.take().expect("piped"),
    );
    let talk = tokio::time::timeout(limit, stdio_talk(stdin, stdout)).await;
    // Whatever the outcome, the server and anything it started are ended.
    let exit = child.try_wait().ok().flatten();
    child.terminate().await;
    // Its last words may still be on their way through the pipe.
    tokio::time::sleep(Duration::from_millis(50)).await;
    let hint = useful_line(&tail.lines());
    match talk {
        Ok(Ok(tools)) => Ok(tools),
        Ok(Err(Talk::Said(message))) => Err(message),
        Ok(Err(Talk::Ended)) => Err(match (hint, exit.and_then(|s| s.code())) {
            (Some(line), _) => said!("mcp-why-stopped-saying", line = line),
            (None, Some(code)) => said!("mcp-why-stopped-code", code = code),
            (None, None) => said!("mcp-why-stopped"),
        }),
        Err(_) => Err(match hint {
            Some(line) => said!(
                "mcp-why-silent-after",
                seconds = limit.as_secs(),
                line = line
            ),
            None => silent(limit),
        }),
    }
}

/// A server that didn't answer in `limit`.
pub(crate) fn silent(limit: Duration) -> Said {
    said!("mcp-why-silent", seconds = limit.as_secs())
}

/// A server that answered something else than `method`.
pub(crate) fn unanswered(method: &str) -> Said {
    said!("mcp-why-unanswered", method = method)
}

/// What to start for `command`: a bare name found on the PATH the server is started with (the
/// login PATH, or its own `PATH` from `env`), else the name itself, which then fails to start
/// with the usual "isn't installed"; a path is used as written.
pub(crate) fn program_for(command: &str, env: &[(String, String)]) -> std::path::PathBuf {
    if trek_core::detect::is_bare_name(command) {
        let own = env
            .iter()
            .find(|(k, _)| k == "PATH" || (cfg!(windows) && k.eq_ignore_ascii_case("PATH")))
            .map(|(_, v)| v.as_str());
        if let Some(found) = trek_core::detect::which_in(
            own.unwrap_or_else(|| trek_core::detect::login_path()),
            command,
        ) {
            return found;
        }
    }
    command.into()
}

enum Talk {
    /// Its output ended (it exited).
    Ended,
    /// It answered with an error.
    Said(Said),
}

async fn stdio_talk(
    mut stdin: tokio::process::ChildStdin,
    stdout: tokio::process::ChildStdout,
) -> Result<Vec<String>, Talk> {
    use tokio::io::AsyncWriteExt as _;
    let mut lines = ProtocolLines::new(tokio::io::BufReader::new(stdout));
    let send = async |stdin: &mut tokio::process::ChildStdin, msg: Value| {
        let mut line = msg.to_string();
        line.push('\n');
        stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|_| Talk::Ended)?;
        stdin.flush().await.map_err(|_| Talk::Ended)
    };
    // The reply to request `id`. What else it says on the way is passed over (logs, progress),
    // and a request of its own is answered so it doesn't wait on Trek.
    async fn reply(
        lines: &mut ProtocolLines<tokio::io::BufReader<tokio::process::ChildStdout>>,
        stdin: &mut tokio::process::ChildStdin,
        id: u64,
    ) -> Result<Value, Talk> {
        use tokio::io::AsyncWriteExt as _;
        loop {
            let line = lines
                .next_line()
                .await
                .map_err(|_| Talk::Ended)?
                .ok_or(Talk::Ended)?;
            let Ok(msg) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if msg["id"] == json!(id) && msg.get("method").is_none() {
                if let Some(error) = msg.get("error") {
                    return Err(Talk::Said(said(error, &[])));
                }
                return Ok(msg["result"].clone());
            }
            if let (Some(method), Some(their)) = (msg["method"].as_str(), msg.get("id")) {
                let answer = match method {
                    "ping" => json!({ "jsonrpc": "2.0", "id": their, "result": {} }),
                    "roots/list" => {
                        json!({ "jsonrpc": "2.0", "id": their, "result": { "roots": [] } })
                    }
                    _ => {
                        json!({ "jsonrpc": "2.0", "id": their, "error": { "code": -32601, "message": "Not supported while checking" } })
                    }
                };
                let _ = stdin.write_all(format!("{answer}\n").as_bytes()).await;
            }
        }
    }
    send(
        &mut stdin,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": initialize() }),
    )
    .await?;
    reply(&mut lines, &mut stdin, 1).await?;
    send(
        &mut stdin,
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    )
    .await?;
    let mut tools = vec![];
    let mut cursor: Option<String> = None;
    for id in 2..2 + MAX_PAGES as u64 {
        let params = match &cursor {
            Some(c) => json!({ "cursor": c }),
            None => json!({}),
        };
        send(
            &mut stdin,
            json!({ "jsonrpc": "2.0", "id": id, "method": "tools/list", "params": params }),
        )
        .await?;
        let (names, next) = page(&reply(&mut lines, &mut stdin, id).await?);
        tools.extend(names);
        cursor = next;
        if cursor.is_none() {
            break;
        }
    }
    Ok(tools)
}

/// The stderr line that best says what went wrong: one that says "error", or else one that
/// reads like a problem, or else the last thing it said. npm's chatter is passed over.
fn useful_line(lines: &[String]) -> Option<String> {
    let lines: Vec<&str> = lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with("npm warn") && !l.starts_with("npm notice"))
        .collect();
    let has = |l: &str, words: &[&str]| words.iter().any(|w| l.to_ascii_lowercase().contains(w));
    let line = lines
        .iter()
        .find(|l| has(l, &["error"]))
        .or_else(|| {
            lines.iter().find(|l| {
                has(
                    l,
                    &[
                        "not found",
                        "required",
                        "missing",
                        "invalid",
                        "denied",
                        "cannot",
                        "can't",
                        "unable",
                        "failed",
                        "enoent",
                        "e404",
                    ],
                )
            })
        })
        .or(lines.last())?;
    Some(crate::clip(line, 200))
}

/// The HTTP client Trek talks to connections' servers with, which says it's Trek: a server may
/// refuse one that says nothing (Mermaid's answers 403). A `User-Agent` the user gave the
/// server as a header is sent instead.
pub(crate) fn client() -> reqwest::ClientBuilder {
    reqwest::Client::builder().user_agent(format!("Trek/{}", trek_core::VERSION))
}

async fn http(url: &str, headers: &[(String, String)]) -> Result<Vec<String>, Said> {
    let client = client()
        .timeout(HTTP_TIMEOUT)
        .build()
        .map_err(|e| e.to_string())?;
    let talk = async {
        let (init, session) = post(
            &client,
            url,
            headers,
            None,
            false,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": initialize() }),
        )
        .await?;
        init.ok_or_else(|| unanswered("initialize"))?;
        post(
            &client,
            url,
            headers,
            session.as_deref(),
            true,
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        )
        .await?;
        let mut tools = vec![];
        let mut cursor: Option<String> = None;
        for id in 2..2 + MAX_PAGES as u64 {
            let params = match &cursor {
                Some(c) => json!({ "cursor": c }),
                None => json!({}),
            };
            let (result, _) = post(
                &client,
                url,
                headers,
                session.as_deref(),
                true,
                json!({ "jsonrpc": "2.0", "id": id, "method": "tools/list", "params": params }),
            )
            .await?;
            let (names, next) = page(&result.ok_or_else(|| unanswered("tools/list"))?);
            tools.extend(names);
            cursor = next;
            if cursor.is_none() {
                break;
            }
        }
        // Done with the session: let the server drop it.
        if let Some(sid) = &session {
            let mut req = client.delete(url).header("Mcp-Session-Id", sid);
            for (k, v) in headers {
                req = req.header(k, v);
            }
            let _ = req.send().await;
        }
        Ok::<_, Said>(tools)
    };
    tokio::time::timeout(HTTP_TIMEOUT, talk)
        .await
        .unwrap_or_else(|_| Err(silent(HTTP_TIMEOUT)))
}

/// A session with a remote server, for callers that ask it more than its tool names: Trek's own
/// questions to an app's server (Paper's open file, a frame's picture).
pub struct HttpSession {
    client: reqwest::Client,
    url: String,
    headers: Vec<(String, String)>,
    session: Option<String>,
    next: u64,
    /// The server's answer to `initialize` (`serverInfo`, `capabilities`).
    pub hello: Value,
}

impl HttpSession {
    /// `initialize`, then `notifications/initialized`.
    pub async fn open(url: &str, headers: &[(String, String)]) -> Result<Self, Said> {
        let client = client()
            .timeout(HTTP_TIMEOUT)
            .build()
            .map_err(|e| e.to_string())?;
        let (hello, session) = post(
            &client,
            url,
            headers,
            None,
            false,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": initialize() }),
        )
        .await?;
        let hello = hello.ok_or_else(|| unanswered("initialize"))?;
        post(
            &client,
            url,
            headers,
            session.as_deref(),
            true,
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        )
        .await?;
        Ok(Self {
            client,
            url: url.to_string(),
            headers: headers.to_vec(),
            session,
            next: 2,
            hello,
        })
    }

    /// The name the server gives itself (`serverInfo.name`).
    pub fn server_name(&self) -> Option<&str> {
        self.hello["serverInfo"]["name"].as_str()
    }

    pub fn server_version(&self) -> Option<&str> {
        self.hello["serverInfo"]["version"].as_str()
    }

    /// One request's result.
    pub async fn request(&mut self, method: &str, params: Value) -> Result<Value, Said> {
        let id = self.next;
        self.next += 1;
        let (result, _) = post(
            &self.client,
            &self.url,
            &self.headers,
            self.session.as_deref(),
            true,
            json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }),
        )
        .await?;
        result.ok_or_else(|| unanswered(method))
    }

    /// Call a tool: its result's `content` parts, or what it said went wrong.
    pub async fn call(&mut self, tool: &str, arguments: Value) -> Result<Vec<Value>, Said> {
        let result = self
            .request(
                "tools/call",
                json!({ "name": tool, "arguments": arguments }),
            )
            .await?;
        let content = result["content"].as_array().cloned().unwrap_or_default();
        if result["isError"].as_bool() == Some(true) {
            let said = content
                .iter()
                .filter_map(|c| c["text"].as_str())
                .collect::<Vec<_>>()
                .join(" ");
            return Err(crate::clip(said.trim(), 200).into());
        }
        Ok(content)
    }

    /// Done: let the server drop the session.
    pub async fn close(self) {
        if let Some(sid) = &self.session {
            let mut req = self.client.delete(&self.url).header("Mcp-Session-Id", sid);
            for (k, v) in &self.headers {
                req = req.header(k, v);
            }
            let _ = req.send().await;
        }
    }
}

/// POST one JSON-RPC message; its reply (`None` for a notification) and the session id the
/// server gave. The reply comes as JSON or as an event stream with it in a `data:` line.
pub(crate) async fn post(
    client: &reqwest::Client,
    url: &str,
    headers: &[(String, String)],
    session: Option<&str>,
    initialized: bool,
    msg: Value,
) -> Result<(Option<Value>, Option<String>), Said> {
    post_within(
        client,
        url,
        headers,
        session,
        match initialized {
            true => Speaks::Session,
            false => Speaks::Hello,
        },
        msg,
        HTTP_TIMEOUT,
    )
    .await
    .map_err(|f| f.words)
}

/// What a 401 is called: a server that wants a sign-in or a token (`mcp_remote` renews a
/// sign-in on it; Settings offers one).
pub fn needs_sign_in() -> Said {
    said!("mcp-why-needs-sign-in")
}

/// Why a request came to nothing.
#[derive(Debug, Clone, Default)]
pub(crate) struct Failure {
    /// In words, for a person and an agent.
    pub words: Said,
    pub status: Option<u16>,
    /// The JSON-RPC error's code and details, when the server answered with one.
    pub code: Option<i64>,
    pub data: Value,
    /// The request may have been carried out all the same: it was on its way, and no answer
    /// came back that says otherwise.
    pub unsure: bool,
}

impl From<Said> for Failure {
    fn from(words: Said) -> Self {
        Failure {
            words,
            ..Default::default()
        }
    }
}

/// The protocol a request is made in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Speaks {
    /// `initialize` itself: which one isn't agreed yet.
    Hello,
    /// The one `initialize` agreed on.
    Session,
    /// [`MODERN`]: no session; each request says for itself what Trek can do.
    Modern,
}

/// The protocol that does without `initialize`.
pub(crate) const MODERN: &str = "2026-07-28";

/// `post`, through a client whose requests may take `limit` (the words for running out say so).
pub(crate) async fn post_within(
    client: &reqwest::Client,
    url: &str,
    headers: &[(String, String)],
    session: Option<&str>,
    speaks: Speaks,
    msg: Value,
    limit: Duration,
) -> Result<(Option<Value>, Option<String>), Failure> {
    let mut req = client
        .post(&*crate::stand_in::at(url))
        .header("Accept", "application/json, text/event-stream")
        .header("Content-Type", "application/json");
    match speaks {
        Speaks::Hello => {}
        Speaks::Session => req = req.header("MCP-Protocol-Version", PROTOCOL_VERSION),
        Speaks::Modern => {
            req = req.header("MCP-Protocol-Version", MODERN);
            if let Some(method) = msg["method"].as_str() {
                req = req.header("Mcp-Method", method);
            }
            if let Some(name) = msg["params"]["name"].as_str() {
                req = req.header("Mcp-Name", header_text(name));
            }
        }
    }
    if let Some(sid) = session {
        req = req.header("Mcp-Session-Id", sid);
    }
    for (k, v) in headers {
        req = req.header(k, v);
    }
    let mut resp = req
        .body(msg.to_string())
        .send()
        .await
        .map_err(|e| Failure {
            words: if e.is_timeout() && !e.is_connect() {
                silent(limit)
            } else if e.is_connect() {
                said!("mcp-why-unreached-running")
            } else {
                said!("bot-error-unreachable", why = e.to_string())
            },
            unsure: !e.is_connect() && !e.is_builder(),
            ..Default::default()
        })?;
    let status = resp.status();
    let kind = (resp.headers().get("content-type"))
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if status == reqwest::StatusCode::UNAUTHORIZED {
        // Its body has nothing to add, and may never end.
        return Err(Failure {
            words: needs_sign_in(),
            status: Some(401),
            ..Default::default()
        });
    }
    if !status.is_success() {
        let mut body = vec![];
        while body.len() < BODY_MAX
            && let Ok(Some(chunk)) = resp.chunk().await
        {
            body.extend_from_slice(&chunk);
            // An event stream may stay open: its first event is the answer.
            if kind.starts_with("text/event-stream") && body.windows(2).any(|w| w == b"\n\n") {
                break;
            }
        }
        let (message, code, data) = refusal(
            &String::from_utf8_lossy(&body),
            kind.starts_with("text/html"),
            headers,
        );
        let status = status.as_u16();
        let words = match status {
            403 if message.is_some() => said!("mcp-why-turned-away"),
            403 => said!("mcp-why-turned-away-token"),
            // To a request that names a session: the server has dropped it.
            404 => said!("mcp-why-not-found"),
            405 => said!("mcp-why-not-mcp"),
            code => {
                let reason = resp.status().canonical_reason().unwrap_or_default();
                said!(
                    "mcp-why-status",
                    status = format!("{code} {reason}").trim_end().to_string()
                )
            }
        };
        return Err(Failure {
            words: match message {
                Some(message) => words.and(" ", said!("agent-update-it-said", words = message)),
                None => words,
            },
            status: Some(status),
            // A server, or something before it, that broke down may have got to it first.
            unsure: status >= 500 && code.is_none(),
            code,
            data,
        });
    }
    let sid = resp
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let Some(id) = msg.get("id").cloned() else {
        return Ok((None, sid));
    };
    let sse = kind.starts_with("text/event-stream");
    let answer = |v: Value| -> Option<Result<Value, Failure>> {
        (v["id"] == id && v.get("method").is_none()).then(|| match v.get("error") {
            Some(e) => Err(Failure {
                words: said(e, headers),
                code: e["code"].as_i64(),
                data: e["data"].clone(),
                ..Default::default()
            }),
            None => Ok(v["result"].clone()),
        })
    };
    let lost = |words: Said| Failure {
        words,
        unsure: true,
        ..Default::default()
    };
    if !sse {
        let body = (resp.bytes().await).map_err(|e| lost(cut_off(e)))?;
        let v: Value =
            serde_json::from_slice(&body).map_err(|_| lost(said!("mcp-why-not-json")))?;
        return answer(v)
            .unwrap_or_else(|| Err(lost(said!("mcp-why-answered-else"))))
            .map(|r| (Some(r), sid));
    }
    // An event stream: read it until our reply's event comes, then stop (it may stay open).
    let mut buf = String::new();
    let mut data = String::new();
    loop {
        let Some(chunk) = resp.chunk().await.map_err(|e| lost(cut_off(e)))? else {
            return Err(lost(said!("mcp-why-stream-closed")));
        };
        buf.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(end) = buf.find('\n') {
            let line: String = buf.drain(..=end).collect();
            let line = line.trim_end_matches(['\n', '\r']);
            if let Some(d) = line.strip_prefix("data:") {
                data.push_str(d.strip_prefix(' ').unwrap_or(d));
            } else if line.is_empty()
                && !data.is_empty()
                && let Some(found) = serde_json::from_str::<Value>(&std::mem::take(&mut data))
                    .ok()
                    .and_then(answer)
            {
                return found.map(|r| (Some(r), sid));
            }
        }
    }
}

fn cut_off(e: reqwest::Error) -> Said {
    said!("mcp-why-cut-off", error = e.to_string())
}

/// `text` as a header's value: as it is when it's plain, or the way the protocol packs the rest.
fn header_text(text: &str) -> String {
    use base64::Engine as _;
    let plain = text.bytes().all(|b| (0x20..0x7f).contains(&b)) && text.trim() == text;
    match plain && !text.starts_with("=?base64?") {
        true => text.to_string(),
        false => format!(
            "=?base64?{}?=",
            base64::engine::general_purpose::STANDARD.encode(text)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    fn fake(mode: &str, env: Vec<(String, String)>) -> McpServer {
        McpServer::stdio(
            "fake",
            trek_test_fixtures::bin("fake-mcp").display().to_string(),
            vec![mode.into()],
            env,
        )
    }

    /// A server may leave the body of its 401 open; there's nothing in it to wait for.
    #[tokio::test]
    async fn a_401_is_heard_before_its_body_ends() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/mcp", listener.local_addr().unwrap());
        let _server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let _ = sock.read(&mut [0u8; 4096]).await;
            let head = "HTTP/1.1 401 Unauthorized\r\nContent-Type: text/plain\r\n\r\nNot";
            sock.write_all(head.as_bytes()).await.unwrap();
            std::future::pending::<()>().await;
        });
        let msg = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        let (client, limit) = (client().build().unwrap(), Duration::from_secs(30));
        let asked = post_within(&client, &url, &[], None, Speaks::Session, msg, limit);
        let failed = (tokio::time::timeout(Duration::from_secs(10), asked).await)
            .expect("it didn't wait for the rest")
            .unwrap_err();
        assert_eq!((failed.status, failed.words), (Some(401), needs_sign_in()));
    }

    #[tokio::test]
    async fn a_stdio_server_lists_its_tools_with_its_environment() {
        // Past a log line on stdout, a ping of its own and a notification, over two pages.
        let tools = list_tools(&fake("ok", vec![("FAKE_TOKEN".into(), "abc".into())]))
            .await
            .unwrap();
        assert_eq!(tools, ["echo", "add", "get_time", "env_ok"]);
        let tools = list_tools(&fake("ok", vec![])).await.unwrap();
        assert!(
            !tools.contains(&"env_ok".to_string()),
            "the tool needs the env var"
        );
    }

    #[tokio::test]
    async fn a_stdio_server_that_fails_says_why() {
        let err = list_tools(&fake("crash", vec![])).await.unwrap_err();
        assert_eq!(
            err,
            "It stopped: Error: GITHUB_PERSONAL_ACCESS_TOKEN environment variable is required"
        );
        assert_eq!(
            list_tools(&fake("refuse", vec![])).await.unwrap_err(),
            "It said: Unsupported protocol version"
        );
        let err = list_tools(&McpServer::stdio(
            "x",
            "trek-no-such-mcp-server",
            vec![],
            vec![],
        ))
        .await
        .unwrap_err();
        assert_eq!(
            err,
            "trek-no-such-mcp-server isn't installed, or isn't on your PATH."
        );
    }

    /// A name is looked up on the `PATH` the server gets, as a shell script there (on Windows this
    /// is `tests_cmd_args`, with a `.cmd`: `npx` is `npx.cmd`).
    #[cfg(unix)]
    #[tokio::test]
    async fn a_command_name_is_found_on_the_path_the_server_gets() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("trek mcp check bare {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("tool-launcher");
        std::fs::write(
            &file,
            format!(
                "#!/bin/sh\nexec \"{}\" \"$@\"\n",
                trek_test_fixtures::bin("fake-mcp").display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = dir.display().to_string();
        let server = McpServer::stdio(
            "x",
            "tool-launcher",
            vec!["ok".into()],
            vec![("PATH".into(), path)],
        );
        assert_eq!(
            list_tools(&server).await.unwrap(),
            ["echo", "add", "get_time"]
        );
        // Written as a path, it's used as written.
        let server = McpServer::stdio("x", file.display().to_string(), vec!["ok".into()], vec![]);
        assert_eq!(
            list_tools(&server).await.unwrap(),
            ["echo", "add", "get_time"]
        );
        // A name that isn't there still says what was written.
        let server = McpServer::stdio(
            "x",
            "tool-launcher",
            vec![],
            vec![("PATH".into(), String::new())],
        );
        assert_eq!(
            list_tools(&server).await.unwrap_err(),
            "tool-launcher isn't installed, or isn't on your PATH."
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_silent_server_is_given_up_on_and_ended() {
        let McpTransport::Stdio { command, args, env } = fake("silent", vec![]).transport else {
            unreachable!()
        };
        let started = std::time::Instant::now();
        let err = stdio(&command, &args, &env, Duration::from_secs(1))
            .await
            .unwrap_err();
        assert_eq!(err, "No answer within 1 seconds.");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "and it's ended without waiting on it"
        );
    }

    /// A real server from npm, fetched by npx: `cargo test -p trek-agents real_server -- --ignored`.
    #[tokio::test]
    #[ignore = "needs npx and the network"]
    async fn a_real_server_from_npm_lists_its_tools() {
        let tools = list_tools(&McpServer::stdio(
            "everything",
            "npx",
            vec![
                "-y".into(),
                "@modelcontextprotocol/server-everything".into(),
            ],
            vec![],
        ))
        .await
        .unwrap();
        println!("{} tools: {}", tools.len(), tools.join(", "));
        assert!(tools.iter().any(|t| t == "echo"), "{tools:?}");
        // And remote ones: an open one, and one that wants a sign-in.
        let tools = list_tools(&McpServer::http(
            "deepwiki",
            "https://mcp.deepwiki.com/mcp",
            vec![],
        ))
        .await
        .unwrap();
        println!("deepwiki: {} tools: {}", tools.len(), tools.join(", "));
        assert!(!tools.is_empty());
        println!(
            "notion: {:?}",
            list_tools(&McpServer::http(
                "notion",
                "https://mcp.notion.com/mcp",
                vec![]
            ))
            .await
        );
    }

    /// A one-request-per-connection HTTP server: `answer` gets the request's head and body and
    /// gives back the whole response.
    async fn serve(
        answer: impl Fn(&str, &Value) -> String + Send + Sync + 'static,
    ) -> (String, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/mcp", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    return;
                };
                let mut raw = vec![];
                let mut buf = [0u8; 4096];
                let (head, body) = loop {
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        break (String::new(), Value::Null);
                    }
                    raw.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&raw).to_string();
                    if let Some(split) = text.find("\r\n\r\n") {
                        let head = text[..split].to_string();
                        let len = head
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if raw.len() >= split + 4 + len {
                            break (
                                head,
                                serde_json::from_slice(&raw[split + 4..split + 4 + len])
                                    .unwrap_or(Value::Null),
                            );
                        }
                    }
                };
                let _ = sock.write_all(answer(&head, &body).as_bytes()).await;
                let _ = sock.shutdown().await;
            }
        });
        (url, task)
    }

    fn response(status: &str, headers: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    #[tokio::test]
    async fn a_remote_server_answers_over_json_or_an_event_stream() {
        let (url, _server) = serve(|head, body| {
            let head = head.to_ascii_lowercase();
            if head.starts_with("delete") {
                return response("200 OK", "", "");
            }
            assert!(head.contains("authorization: bearer t"), "the token goes along: {head}");
            assert!(head.contains("accept: application/json, text/event-stream"), "{head}");
            match body["method"].as_str() {
                // The reply as an event, with a session to carry on in.
                Some("initialize") => {
                    let event = format!("event: message\ndata: {}\n\n", json!({ "jsonrpc": "2.0", "id": body["id"], "result": { "protocolVersion": PROTOCOL_VERSION, "capabilities": {} } }));
                    response("200 OK", "Content-Type: text/event-stream\r\nMcp-Session-Id: s-1\r\n", &event)
                }
                Some("notifications/initialized") => response("202 Accepted", "", ""),
                Some("tools/list") => {
                    assert!(head.contains("mcp-session-id: s-1"), "the session is carried: {head}");
                    response("200 OK", "Content-Type: application/json\r\n", &json!({ "jsonrpc": "2.0", "id": body["id"], "result": { "tools": [{ "name": "search" }, { "name": "fetch" }] } }).to_string())
                }
                _ => response("400 Bad Request", "", ""),
            }
        })
        .await;
        let tools = list_tools(&McpServer::http(
            "r",
            url,
            vec![("Authorization".into(), "Bearer t".into())],
        ))
        .await
        .unwrap();
        assert_eq!(tools, ["search", "fetch"]);
    }

    /// A refusal's own words come along, whatever they're wrapped in, without the token it was
    /// sent or any other secret; a page of HTML says nothing.
    #[tokio::test]
    async fn a_refusal_says_what_the_server_said() {
        let token = format!("tok-{}", "9z".repeat(12));
        let refusal = |message: &str| {
            json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": -32000, "message": message } })
                .to_string()
        };
        for (status, kind, body, want) in [
            (
                "400 Bad Request",
                "application/json",
                refusal("Needs a\nyes"),
                "The server answered 400 Bad Request. It said: Needs a yes".to_string(),
            ),
            (
                "400 Bad Request",
                "text/event-stream",
                format!("event: message\ndata: {}\n\n", refusal("Needs a yes")),
                "The server answered 400 Bad Request. It said: Needs a yes".into(),
            ),
            (
                "403 Forbidden",
                "application/json",
                json!([{ "error": { "code": 403, "message": "The API is off" } }]).to_string(),
                "Turned away (403). It said: The API is off".into(),
            ),
            (
                "404 Not Found",
                "application/json",
                json!({ "error": "gone", "error_description": "No such place" }).to_string(),
                "Nothing at that address (404). It said: No such place".into(),
            ),
            (
                "429 Too Many Requests",
                "text/plain",
                "Slow down".into(),
                "The server answered 429 Too Many Requests. It said: Slow down".into(),
            ),
            (
                "502 Bad Gateway",
                "text/html",
                "<html>Bad gateway</html>".into(),
                "The server answered 502 Bad Gateway.".into(),
            ),
            (
                "400 Bad Request",
                "application/json",
                refusal(&format!("Bad token {token}")),
                "The server answered 400 Bad Request. It said: Bad token [hidden]".into(),
            ),
            (
                "400 Bad Request",
                "application/json",
                refusal(&format!("key {}{}", "ghp_", "a1B2".repeat(9))),
                "The server answered 400 Bad Request. It said: key [redacted]".into(),
            ),
            (
                "400 Bad Request",
                "application/json",
                String::new(),
                "The server answered 400 Bad Request.".into(),
            ),
            // Word for word as it was: a sign-in is renewed on it.
            (
                "401 Unauthorized",
                "application/json",
                refusal("Who are you?"),
                needs_sign_in().into(),
            ),
        ] {
            let (url, _server) =
                serve(move |_, _| response(status, &format!("Content-Type: {kind}\r\n"), &body))
                    .await;
            let headers = vec![("Authorization".to_string(), format!("Bearer {token}"))];
            assert_eq!(
                list_tools(&McpServer::http("r", url, headers))
                    .await
                    .unwrap_err(),
                want
            );
        }
    }

    #[test]
    fn a_tools_name_fits_a_header() {
        assert_eq!(header_text("delete_event"), "delete_event");
        assert_eq!(header_text("löschen"), "=?base64?bMO2c2NoZW4=?=");
        assert_eq!(header_text(" a"), "=?base64?IGE=?=");
    }

    #[tokio::test]
    async fn a_remote_server_that_turns_trek_away_says_why() {
        let (url, _server) =
            serve(|_, _| response("401 Unauthorized", "WWW-Authenticate: Bearer\r\n", "")).await;
        assert_eq!(
            list_tools(&McpServer::http("r", url, vec![]))
                .await
                .unwrap_err(),
            "Needs sign-in or a token (401)."
        );
        // Nothing listening there.
        let free = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .unwrap()
            .local_addr()
            .unwrap();
        let err = list_tools(&McpServer::http("r", format!("http://{free}/mcp"), vec![]))
            .await
            .unwrap_err();
        assert!(err.starts_with("Couldn't reach it"), "{err}");
    }
}
