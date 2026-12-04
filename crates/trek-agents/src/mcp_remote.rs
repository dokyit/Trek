//! A remote MCP server called by Trek itself, on an agent's behalf: the agent is handed
//! `trek-mcp remote <name>`, which passes its `tools/list` and `tools/call` to Trek, and Trek
//! asks the server here. So a server signed in from Trek (`mcp_oauth`) works in every agent
//! without any of them holding its token, the token is renewed while a session runs, and a tool
//! switched off in Settings is one no agent is offered.
//!
//! One MCP session with each server is kept and shared by every thread's calls (they're
//! independent requests); it's opened again when the server drops it or turns the token down.

use crate::mcp_check::{
    HTTP_TIMEOUT, MAX_PAGES, NEEDS_SIGN_IN, NOT_FOUND, initialize, post_within,
};
use crate::mcp_oauth::{self, Refused};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long one tool call may take: a remote tool can run a query or a search for a while.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(300);
/// How long listing its tools may take.
pub const LIST_TIMEOUT: Duration = Duration::from_secs(30);

/// The server to ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Its name in Settings: what its sign-in is kept under.
    pub name: String,
    pub url: String,
    /// Sent with every request (the user's own headers, read back from the Keychain).
    pub headers: Vec<(String, String)>,
    /// Signed in from Trek: its token goes along, kept fresh.
    pub signed_in: bool,
}

struct Conn {
    client: reqwest::Client,
    /// The `Mcp-Session-Id` the server gave, if it keeps sessions.
    session: Option<String>,
}

/// The session kept with each server, by its name and address.
fn conns() -> std::sync::MutexGuard<'static, HashMap<(String, String), Arc<Conn>>> {
    static CONNS: std::sync::LazyLock<Mutex<HashMap<(String, String), Arc<Conn>>>> =
        std::sync::LazyLock::new(Default::default);
    CONNS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Drop what's kept of server `name` (it was edited, removed, signed out of): the next call
/// starts afresh.
pub fn forget(name: &str) {
    conns().retain(|(n, _), _| n != name);
}

/// The words for a sign-in that's over.
pub fn sign_in_again(name: &str) -> String {
    format!("{name} needs you to sign in again: Settings › Connections in Trek.")
}

/// What `target` is sent with each request: its own headers, and its token when it's signed in
/// (renewed first when `renew`, or when it's at its end).
async fn headers(target: &Target, renew: bool) -> Result<Vec<(String, String)>, String> {
    let mut out = target.headers.clone();
    if target.signed_in {
        let token = mcp_oauth::token(&target.name, renew)
            .await
            .map_err(|e| match e {
                Refused::SignInAgain(_) => sign_in_again(&target.name),
                Refused::Later(why) => format!(
                    "{}'s sign-in couldn't be renewed just now ({why}). Try again in a moment.",
                    target.name
                ),
            })?;
        out.retain(|(k, _)| !k.eq_ignore_ascii_case("authorization"));
        out.push(("Authorization".into(), format!("Bearer {token}")));
    }
    Ok(out)
}

async fn open(target: &Target, headers: &[(String, String)]) -> Result<Arc<Conn>, String> {
    let client = reqwest::Client::builder()
        .connect_timeout(HTTP_TIMEOUT)
        .timeout(CALL_TIMEOUT)
        .build()
        .map_err(|e| e.to_string())?;
    let (hello, session) = post_within(
        &client,
        &target.url,
        headers,
        None,
        false,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": initialize() }),
        LIST_TIMEOUT,
    )
    .await?;
    hello.ok_or("It didn't answer initialize.")?;
    post_within(
        &client,
        &target.url,
        headers,
        session.as_deref(),
        true,
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        LIST_TIMEOUT,
    )
    .await?;
    let conn = Arc::new(Conn { client, session });
    conns().insert((target.name.clone(), target.url.clone()), conn.clone());
    Ok(conn)
}

/// One request to `target`, its result. A token turned down is renewed and a dropped session
/// opened again, once each, before the answer is an error.
async fn ask(
    target: &Target,
    method: &str,
    params: Value,
    limit: Duration,
) -> Result<Value, String> {
    static NEXT: AtomicU64 = AtomicU64::new(2);
    let key = (target.name.clone(), target.url.clone());
    let (mut renew, mut tries) = (false, 0);
    loop {
        tries += 1;
        let headers = headers(target, renew).await?;
        let kept = conns().get(&key).cloned();
        let attempt = async {
            let conn = match kept {
                Some(conn) => conn,
                None => open(target, &headers).await?,
            };
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let asked = tokio::time::timeout(
                limit,
                post_within(
                    &conn.client,
                    &target.url,
                    &headers,
                    conn.session.as_deref(),
                    true,
                    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }),
                    limit,
                ),
            )
            .await
            .unwrap_or_else(|_| Err(format!("No answer within {} seconds.", limit.as_secs())))?;
            asked.0.ok_or_else(|| format!("It didn't answer {method}."))
        };
        match attempt.await {
            Ok(result) => return Ok(result),
            // The token was turned down: renew it and ask once more.
            Err(e) if e == NEEDS_SIGN_IN && target.signed_in && !renew => {
                conns().remove(&key);
                renew = true;
            }
            Err(e) if e == NEEDS_SIGN_IN && target.signed_in => {
                return Err(sign_in_again(&target.name));
            }
            // The server dropped the session: start another.
            Err(e) if e == NOT_FOUND && tries < 3 && conns().remove(&key).is_some() => {}
            Err(e) => return Err(e),
        }
    }
}

/// Every tool `target` offers, as the server describes each (`name`, `description`,
/// `inputSchema`, …).
pub async fn tools(target: &Target) -> Result<Vec<Value>, String> {
    let mut all = vec![];
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let params = match &cursor {
            Some(c) => json!({ "cursor": c }),
            None => json!({}),
        };
        let page = ask(target, "tools/list", params, LIST_TIMEOUT).await?;
        all.extend(page["tools"].as_array().cloned().unwrap_or_default());
        cursor = page["nextCursor"].as_str().map(str::to_string);
        if cursor.is_none() {
            break;
        }
    }
    Ok(all)
}

/// The names of `tools`.
pub fn names(tools: &[Value]) -> Vec<String> {
    tools
        .iter()
        .filter_map(|t| t["name"].as_str().map(str::to_string))
        .collect()
}

/// Call `tool`: the whole result, as the server gave it (`content`, `isError`, …).
pub async fn call(target: &Target, tool: &str, arguments: Value) -> Result<Value, String> {
    ask(
        target,
        "tools/call",
        json!({ "name": tool, "arguments": arguments }),
        CALL_TIMEOUT,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp_oauth::Saved;
    use std::sync::atomic::AtomicUsize;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    fn reply(status: &str, headers: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    /// A server on this computer: `answer` gets each request's first line, head and body.
    async fn serve(
        answer: impl Fn(&str, &str, &str) -> String + Send + Sync + 'static,
    ) -> (String, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    return;
                };
                let mut raw = vec![];
                let mut buf = [0u8; 4096];
                let (line, head, body) = loop {
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        break Default::default();
                    }
                    raw.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&raw).to_string();
                    let Some(split) = text.find("\r\n\r\n") else {
                        continue;
                    };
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
                        let body = String::from_utf8_lossy(&raw[split + 4..split + 4 + len]);
                        break (
                            head.lines().next().unwrap_or_default().to_string(),
                            head.clone(),
                            body.to_string(),
                        );
                    }
                };
                let _ = sock.write_all(answer(&line, &head, &body).as_bytes()).await;
                let _ = sock.shutdown().await;
            }
        });
        (base, task)
    }

    fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
        head.lines().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case(name).then(|| v.trim())
        })
    }

    fn result(body: &str, result: Value) -> String {
        let id = serde_json::from_str::<Value>(body).unwrap()["id"].clone();
        reply(
            "200 OK",
            "Content-Type: application/json\r\nMcp-Session-Id: s-1\r\n",
            &json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string(),
        )
    }

    /// A signed-in server gets the saved token; when the server turns it down the token is
    /// renewed (once) and the call asked again, and what's kept is the new one.
    #[tokio::test]
    async fn a_signed_in_servers_calls_carry_a_token_kept_fresh() {
        static RENEWED: AtomicUsize = AtomicUsize::new(0);
        let (base, _server) = serve(|line, head, body| {
            let bearer = header(head, "authorization").unwrap_or_default().to_string();
            match line.split_whitespace().collect::<Vec<_>>()[..] {
                ["POST", "/token", _] => {
                    RENEWED.fetch_add(1, Ordering::SeqCst);
                    assert!(body.contains("grant_type=refresh_token") && body.contains("refresh_token=again"));
                    reply("200 OK", "Content-Type: application/json\r\n", &json!({ "access_token": "second", "expires_in": 3600 }).to_string())
                }
                // Only the renewed token is let in.
                ["POST", "/mcp", _] if bearer != "Bearer second" => reply("401 Unauthorized", "WWW-Authenticate: Bearer error=\"invalid_token\"\r\n", ""),
                ["POST", "/mcp", _] => {
                    let msg: Value = serde_json::from_str(body).unwrap();
                    match msg["method"].as_str().unwrap() {
                        "initialize" => result(body, json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "serverInfo": { "name": "fake" } })),
                        "notifications/initialized" => reply("202 Accepted", "", ""),
                        "tools/list" if msg["params"]["cursor"].is_null() => result(body, json!({ "tools": [{ "name": "search", "description": "Find things", "inputSchema": { "type": "object" } }], "nextCursor": "2" })),
                        "tools/list" => result(body, json!({ "tools": [{ "name": "delete", "inputSchema": { "type": "object" } }] })),
                        "tools/call" => {
                            assert_eq!(header(head, "mcp-session-id"), Some("s-1"));
                            result(body, json!({ "content": [{ "type": "text", "text": format!("called {}", msg["params"]["name"]) }], "isError": false }))
                        }
                        other => panic!("{other}"),
                    }
                }
                _ => reply("404 Not Found", "", ""),
            }
        })
        .await;
        let target = Target {
            name: "fresh-token".into(),
            url: format!("{base}/mcp"),
            headers: vec![("X-Team".into(), "a".into())],
            signed_in: true,
        };
        // Not signed in yet: the words say where to go.
        let said = tools(&target).await.unwrap_err();
        assert!(
            said.contains("sign in again") && said.contains("Settings"),
            "{said}"
        );
        let saved = Saved {
            issuer: base.clone(),
            token_endpoint: format!("{base}/token"),
            client_id: "trek".into(),
            client_secret: None,
            auth_method: "none".into(),
            port: 0,
            resource: target.url.clone(),
            access: "first".into(),
            refresh: Some("again".into()),
            expires_at: None,
            scope: None,
            who: None,
        };
        trek_core::settings::secrets::set_mcp_sign_in(&target.name, &saved.text()).unwrap();
        let all = tools(&target).await.unwrap();
        assert_eq!(names(&all), ["search", "delete"]);
        assert_eq!(all[0]["description"], "Find things");
        assert_eq!(RENEWED.load(Ordering::SeqCst), 1);
        let kept = trek_core::settings::secrets::mcp_sign_in(&target.name)
            .and_then(|t| Saved::parse(&t))
            .unwrap();
        assert_eq!(
            (kept.access.as_str(), kept.refresh.as_deref()),
            ("second", Some("again"))
        );
        let out = call(&target, "search", json!({ "q": "x" })).await.unwrap();
        assert_eq!(out["content"][0]["text"], "called \"search\"");
        assert_eq!(
            RENEWED.load(Ordering::SeqCst),
            1,
            "the kept token is used from then on"
        );
        forget(&target.name);
        trek_core::settings::secrets::delete_mcp_sign_in(&target.name);
    }

    /// A server that isn't signed in is asked with its own headers alone; one that dropped the
    /// session gets a new one; its errors come back as it worded them.
    #[tokio::test]
    async fn a_dropped_session_is_opened_again() {
        static OPENED: AtomicUsize = AtomicUsize::new(0);
        let (base, _server) = serve(|line, head, body| {
            if !line.starts_with("POST /mcp") {
                return reply("404 Not Found", "", "");
            }
            assert_eq!(header(head, "x-key"), Some("k"));
            assert_eq!(header(head, "authorization"), None);
            let msg: Value = serde_json::from_str(body).unwrap();
            let n = OPENED.load(Ordering::SeqCst);
            match msg["method"].as_str().unwrap() {
                "initialize" => {
                    OPENED.fetch_add(1, Ordering::SeqCst);
                    result(body, json!({ "capabilities": {} })).replace("s-1", &format!("s-{}", n + 1))
                }
                "notifications/initialized" => reply("202 Accepted", "", ""),
                // The first session is gone by the time it's used.
                _ if header(head, "mcp-session-id") == Some("s-1") => reply("404 Not Found", "", ""),
                "tools/call" if msg["params"]["name"] == "broken" => reply(
                    "200 OK",
                    "Content-Type: application/json\r\n",
                    &json!({ "jsonrpc": "2.0", "id": msg["id"], "error": { "code": -32602, "message": "No such tool" } }).to_string(),
                ),
                _ => result(body, json!({ "content": [{ "type": "text", "text": "ok" }] })),
            }
        })
        .await;
        let target = Target {
            name: "dropped".into(),
            url: format!("{base}/mcp"),
            headers: vec![("X-Key".into(), "k".into())],
            signed_in: false,
        };
        let out = call(&target, "anything", json!({})).await.unwrap();
        assert_eq!(out["content"][0]["text"], "ok");
        assert_eq!(OPENED.load(Ordering::SeqCst), 2);
        let said = call(&target, "broken", json!({})).await.unwrap_err();
        assert!(said.contains("No such tool"), "{said}");
        assert_eq!(
            OPENED.load(Ordering::SeqCst),
            2,
            "the session that works is kept"
        );
        forget(&target.name);
    }
}
