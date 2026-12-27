//! A remote MCP server called by Trek itself, on an agent's behalf: the agent is handed
//! `trek-mcp remote <name>`, which passes its `tools/list` and `tools/call` to Trek, and Trek
//! asks the server here. So a server signed in from Trek (`mcp_oauth`) works in every agent
//! without any of them holding its token, the token is renewed while a session runs, and a tool
//! switched off in Settings is one no agent is offered.
//!
//! One MCP session with each server is kept and shared by every thread's calls (they're
//! independent requests); it's opened again when the server drops it or turns the token down.
//!
//! A server may want a yes from the person themselves before it does something (the protocol of
//! 2026-07-28: "form elicitation"). One that does refuses a call that doesn't say it can ask
//! ([`NEEDS_TO_ASK`]). That refusal is how Trek learns it: the call is made again the newer way,
//! saying it can, and [`begin`] gives back the question, which [`resume`] answers. Every other
//! server is spoken to as it always was.

use crate::mcp_check::{
    Failure, HTTP_TIMEOUT, MAX_PAGES, MODERN, Speaks, initialize, post_within, silent, unanswered,
};
use crate::mcp_oauth::{self, Refused};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use trek_i18n::{Said, said};

/// How long one tool call may take: a remote tool can run a query or a search for a while.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(300);
/// How long listing its tools may take.
pub const LIST_TIMEOUT: Duration = Duration::from_secs(30);

/// The server to ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Its name in Settings.
    pub name: String,
    /// What its sign-in is kept under (`McpServerConfig::sign_in_key`).
    pub sign_in: String,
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
    /// It knows nothing but the newer protocol: everything goes that way.
    only_modern: bool,
    /// It has asked for a person's yes: calls somebody can answer for go the newer way.
    asks: AtomicBool,
}

/// `MissingRequiredClientCapability`: it won't do this for an app that can't ask the person.
const NEEDS_TO_ASK: i64 = -32021;
/// `HeaderMismatch` and `UnsupportedProtocolVersion`: it can't be spoken to the newer way.
const NOT_THIS_WAY: [i64; 2] = [-32020, -32022];
/// The most questions one answer may hold, and how often a server may say only "again".
const QUESTIONS_MAX: usize = 5;
const AGAIN_MAX: u64 = 5;

/// How a request may be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// Nobody is there to be asked: Trek's own reading, a list of tools.
    Plain,
    /// A person can be asked: the server is told so, if it wants to know.
    MayAsk,
    /// What a person said goes back.
    Answering,
}

/// What a call came to.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// Its whole result, as the server gave it (`content`, `isError`, …).
    Done(Value),
    /// Nothing is done yet: the server asks the person first.
    Asks(Asks),
}

/// What a server asks before it goes on.
#[derive(Debug, Clone, PartialEq)]
pub struct Asks {
    /// Its name for each question, and the question (`elicitation/create`'s `params`).
    pub questions: Vec<(String, Value)>,
    /// The server's own note of where it was: sent back as it came, never looked into.
    state: Option<Value>,
}

/// Why a call came to nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed {
    pub words: Said,
    /// It may have been done all the same: no answer came back that says otherwise.
    pub unsure: bool,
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
pub fn sign_in_again(name: &str) -> Said {
    said!("mcp-why-sign-in-again", server = name)
}

/// What `target` is sent with each request: its own headers, and its token when it's signed in
/// (renewed first when `renew`, or when it's at its end).
async fn headers(target: &Target, renew: bool) -> Result<Vec<(String, String)>, Said> {
    let mut out = target.headers.clone();
    if target.signed_in {
        let token = mcp_oauth::token(&target.sign_in, renew)
            .await
            .map_err(|e| match e {
                Refused::SignInAgain(_) => sign_in_again(&target.name),
                Refused::Later(why) => {
                    said!("mcp-why-not-renewed", server = &target.name, why = why)
                }
            })?;
        out.retain(|(k, _)| !k.eq_ignore_ascii_case("authorization"));
        out.push(("Authorization".into(), format!("Bearer {token}")));
    }
    Ok(out)
}

async fn open(target: &Target, headers: &[(String, String)]) -> Result<Arc<Conn>, Failure> {
    let client = crate::mcp_check::client()
        .connect_timeout(HTTP_TIMEOUT)
        .timeout(CALL_TIMEOUT)
        .build()
        .map_err(|e| Said::from(e.to_string()))?;
    let hello = post_within(
        &client,
        &target.url,
        headers,
        None,
        Speaks::Hello,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": initialize() }),
        LIST_TIMEOUT,
    )
    .await;
    let (session, only_modern) = match hello {
        Ok((hello, session)) => {
            hello.ok_or_else(|| unanswered("initialize"))?;
            post_within(
                &client,
                &target.url,
                headers,
                session.as_deref(),
                Speaks::Session,
                json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
                LIST_TIMEOUT,
            )
            .await?;
            (session, false)
        }
        // It has no use for a greeting: it says which protocol it knows instead.
        Err(f) if f.code == Some(NOT_THIS_WAY[1]) && knows_modern(&f.data) => (None, true),
        Err(f) => return Err(f),
    };
    let conn = Arc::new(Conn {
        client,
        session,
        only_modern,
        asks: AtomicBool::new(false),
    });
    conns().insert((target.name.clone(), target.url.clone()), conn.clone());
    Ok(conn)
}

fn knows_modern(data: &Value) -> bool {
    (data["supported"].as_array()).is_some_and(|all| all.iter().any(|v| v == MODERN))
}

/// Whether all a refusal ([`NEEDS_TO_ASK`]) wants is a form put to the person.
fn wants_a_form(data: &Value) -> bool {
    let only = |v: &Value, key: &str| {
        (v.as_object()).is_some_and(|all| !all.is_empty() && all.keys().all(|k| k == key))
    };
    let wants = &data["requiredCapabilities"];
    let empty = |v: &Value| v.as_object().is_some_and(|o| o.is_empty());
    only(wants, "elicitation")
        && (only(&wants["elicitation"], "form") || empty(&wants["elicitation"]))
}

/// `params` as the newer protocol wants them: each request says who asks and what they can do.
fn modern(mut params: Value, way: Way) -> Value {
    let can = match way {
        Way::Plain => json!({}),
        Way::MayAsk | Way::Answering => json!({ "elicitation": { "form": {} } }),
    };
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": MODERN,
        "io.modelcontextprotocol/clientInfo": initialize()["clientInfo"],
        "io.modelcontextprotocol/clientCapabilities": can,
    });
    params
}

/// One request to `target`, its result. A token turned down is renewed and a dropped session
/// opened again, once each, before the answer is an error. So is a call the server refused only
/// because it wasn't told the person can be asked. Each of those is a refusal: nothing was done
/// yet, and nothing is done twice.
async fn ask(
    target: &Target,
    method: &str,
    params: Value,
    limit: Duration,
    way: Way,
) -> Result<Value, Failure> {
    static NEXT: AtomicU64 = AtomicU64::new(2);
    let key = (target.name.clone(), target.url.clone());
    let (mut renew, mut tries, mut the_old_way) = (false, 0, false);
    loop {
        tries += 1;
        let headers = headers(target, renew).await?;
        let kept = conns().get(&key).cloned();
        let conn = match kept {
            Some(conn) => Ok(conn),
            None => open(target, &headers).await,
        };
        let mut newer = false;
        let attempt = async {
            let conn = conn.as_ref().map_err(Clone::clone)?;
            newer = conn.only_modern
                || way == Way::Answering
                || (way == Way::MayAsk && !the_old_way && conn.asks.load(Ordering::Relaxed));
            let (speaks, session, params) = match newer {
                true => (Speaks::Modern, None, modern(params.clone(), way)),
                false => (Speaks::Session, conn.session.as_deref(), params.clone()),
            };
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let asked = tokio::time::timeout(
                limit,
                post_within(
                    &conn.client,
                    &target.url,
                    &headers,
                    session,
                    speaks,
                    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }),
                    limit,
                ),
            )
            .await
            .unwrap_or_else(|_| {
                Err(Failure {
                    words: silent(limit),
                    unsure: true,
                    ..Default::default()
                })
            })?;
            Ok(asked.0.ok_or_else(|| unanswered(method))?)
        };
        let failure: Failure = match attempt.await {
            Ok(result) => return Ok(result),
            Err(failure) => failure,
        };
        match (failure.status, failure.code) {
            // The token was turned down: renew it and ask once more.
            (Some(401), _) if target.signed_in && !renew => {
                conns().remove(&key);
                renew = true;
            }
            (Some(401), _) if target.signed_in => return Err(sign_in_again(&target.name).into()),
            // The server dropped the session: start another.
            (Some(404), _) if !newer && tries < 3 && conns().remove(&key).is_some() => {}
            (_, Some(NEEDS_TO_ASK))
                if way == Way::MayAsk && !newer && !the_old_way && wants_a_form(&failure.data) =>
            {
                if let Ok(conn) = &conn {
                    conn.asks.store(true, Ordering::Relaxed);
                }
            }
            // It asked for the newer way and can't be spoken to in it: as before, then.
            (_, Some(code)) if NOT_THIS_WAY.contains(&code) && newer && way == Way::MayAsk => {
                match &conn {
                    Ok(conn) if !conn.only_modern => {
                        conn.asks.store(false, Ordering::Relaxed);
                        the_old_way = true;
                    }
                    _ => return Err(failure),
                }
            }
            _ => return Err(failure),
        }
    }
}

/// What a result is: an answer, a question, or (`None`) only a word to come again.
fn read(result: Value) -> Result<Option<Answer>, Said> {
    match result["resultType"].as_str() {
        None | Some("complete") => return Ok(Some(Answer::Done(result))),
        Some("input_required") => {}
        Some(_) => return Err(said!("mcp-why-unknown-way")),
    }
    let state = result.get("requestState").filter(|s| !s.is_null()).cloned();
    let asked = match result["inputRequests"].as_object() {
        Some(asked) if !asked.is_empty() => asked,
        _ if state.is_some() => return Ok(None),
        _ => return Err(said!("mcp-why-asks-nothing")),
    };
    if asked.len() > QUESTIONS_MAX {
        return Err(said!("mcp-why-asks-too-much"));
    }
    let mut questions = vec![];
    for (name, request) in asked {
        match request["method"].as_str() {
            Some("elicitation/create") => {
                questions.push((name.clone(), request["params"].clone()));
            }
            other => {
                return Err(said!(
                    "mcp-why-asks-else",
                    method = crate::clip(other.unwrap_or("no name"), 60)
                ));
            }
        }
    }
    Ok(Some(Answer::Asks(Asks { questions, state })))
}

/// One `tools/call`, followed for as long as the server says only "again".
async fn called(target: &Target, mut params: Value, way: Way) -> Result<Answer, Failed> {
    // With the person's yes at the server, only its own refusal says that nothing was done.
    let answering = way == Way::Answering;
    for again in 1..=AGAIN_MAX {
        let result = ask(target, "tools/call", params.clone(), CALL_TIMEOUT, way).await;
        let result = result.map_err(|f| Failed {
            unsure: f.unsure || (answering && again > 1 && f.code.is_none()),
            words: f.words,
        })?;
        let state = result["requestState"].clone();
        let read = read(result).map_err(|words| Failed {
            words,
            unsure: answering,
        })?;
        if let Some(answer) = read {
            return Ok(answer);
        }
        // What was said is in its note by now; only that goes back.
        params["requestState"] = state;
        if let Some(params) = params.as_object_mut() {
            params.remove("inputResponses");
        }
        tokio::time::sleep(Duration::from_millis(300 * again)).await;
    }
    Err(Failed {
        words: said!("mcp-why-again-forever"),
        unsure: true,
    })
}

/// Call `tool` for somebody who can be asked: its result, or what the server wants to know
/// first, which [`resume`] answers. Until then nothing is done.
pub async fn begin(target: &Target, tool: &str, arguments: Value) -> Result<Answer, Failed> {
    let params = json!({ "name": tool, "arguments": arguments });
    called(target, params, Way::MayAsk).await
}

/// The same call again, with what the person said to each of its questions (by the server's name
/// for it): `tool` and `arguments` as [`begin`] had them, to the letter. The server may ask more.
pub async fn resume(
    target: &Target,
    tool: &str,
    arguments: Value,
    asks: &Asks,
    said: Vec<(String, serde_json::Map<String, Value>)>,
) -> Result<Answer, Failed> {
    let said: serde_json::Map<String, Value> = (said.into_iter())
        .map(|(name, content)| (name, json!({ "action": "accept", "content": content })))
        .collect();
    let mut params = json!({ "name": tool, "arguments": arguments, "inputResponses": said });
    if let Some(state) = &asks.state {
        params["requestState"] = state.clone();
    }
    called(target, params, Way::Answering).await
}

/// What each server calls its tools for people, by the connection's name and the tool's: kept from
/// the last list an agent asked for.
static TITLES: Mutex<Option<HashMap<String, HashMap<String, String>>>> = Mutex::new(None);

/// What connection `server` calls `tool` for people, when its list said.
pub fn title(server: &str, tool: &str) -> Option<String> {
    let titles = TITLES.lock().unwrap_or_else(|e| e.into_inner());
    titles.as_ref()?.get(server)?.get(tool).cloned()
}

fn keep_titles(server: &str, tools: &[Value]) {
    let titles = (tools.iter())
        .filter_map(|t| {
            let title = [&t["title"], &t["annotations"]["title"]]
                .into_iter()
                .find_map(|t| t.as_str().filter(|t| !t.trim().is_empty()))?;
            Some((t["name"].as_str()?.to_string(), title.to_string()))
        })
        .collect();
    let mut all = TITLES.lock().unwrap_or_else(|e| e.into_inner());
    all.get_or_insert_default()
        .insert(server.to_string(), titles);
}

/// Every tool `target` offers, as the server describes each (`name`, `description`,
/// `inputSchema`, …).
pub async fn tools(target: &Target) -> Result<Vec<Value>, Said> {
    let mut all = vec![];
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let params = match &cursor {
            Some(c) => json!({ "cursor": c }),
            None => json!({}),
        };
        let page = ask(target, "tools/list", params, LIST_TIMEOUT, Way::Plain)
            .await
            .map_err(|f| f.words)?;
        all.extend(page["tools"].as_array().cloned().unwrap_or_default());
        cursor = page["nextCursor"].as_str().map(str::to_string);
        if cursor.is_none() {
            break;
        }
    }
    keep_titles(&target.name, &all);
    Ok(all)
}

/// The names of `tools`.
pub fn names(tools: &[Value]) -> Vec<String> {
    tools
        .iter()
        .filter_map(|t| t["name"].as_str().map(str::to_string))
        .collect()
}

/// Call `tool` with nobody there to be asked (Trek's own reading): the whole result, as the
/// server gave it. One that wants a person's yes is an error.
pub async fn call(target: &Target, tool: &str, arguments: Value) -> Result<Value, Said> {
    let params = json!({ "name": tool, "arguments": arguments });
    match called(target, params, Way::Plain).await {
        Ok(Answer::Done(result)) => Ok(result),
        Ok(Answer::Asks(_)) => Err(said!("mcp-why-wants-yes")),
        Err(failed) => Err(failed.words),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp_oauth::Saved;
    use std::sync::atomic::AtomicUsize;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use trek_test_fixtures::asking::{Asking, Speaks};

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
    #[test]
    fn a_tools_title_is_kept_from_the_list() {
        let list = [
            json!({ "name": "a", "title": "Send a message", "annotations": { "title": "Other" } }),
            json!({ "name": "b", "annotations": { "title": "Bin it" } }),
            json!({ "name": "c", "title": "" }),
        ];
        keep_titles("titled", &list);
        assert_eq!(title("titled", "a").as_deref(), Some("Send a message"));
        assert_eq!(title("titled", "b").as_deref(), Some("Bin it"));
        assert_eq!(title("titled", "c"), None);
        assert_eq!(title("another", "a"), None);
        // The next list is the whole truth.
        keep_titles("titled", &list[1..]);
        assert_eq!(title("titled", "a"), None);
    }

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
            sign_in: "fresh-token".into(),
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
            sign_in: "dropped".into(),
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

    fn at(name: &str, server: &Asking) -> Target {
        Target {
            name: name.into(),
            sign_in: name.into(),
            url: server.url(),
            headers: vec![],
            signed_in: false,
        }
    }

    fn pick(name: &str, choice: &str) -> Vec<(String, serde_json::Map<String, Value>)> {
        let said = json!({ "approval_choice": choice });
        vec![(name.into(), said.as_object().cloned().unwrap())]
    }

    fn asks(answer: Answer) -> Asks {
        match answer {
            Answer::Asks(asks) => asks,
            done => panic!("it didn't ask: {done:?}"),
        }
    }

    fn text(answer: Answer) -> String {
        match answer {
            Answer::Done(v) => v["content"][0]["text"].as_str().unwrap().to_string(),
            asks => panic!("it still asks: {asks:?}"),
        }
    }

    /// With the yes at the server, an answer that can't be read says nothing of what was done.
    #[tokio::test]
    async fn an_answer_nobody_can_read_leaves_it_open_what_was_done() {
        let server = Asking::open(Speaks::Both);
        let t = at("odd", &server);
        let asked = asks(begin(&t, "odd_answer", json!({})).await.unwrap());
        let said = pick("approval_choice", "ALLOW_ONCE");
        let failed = (resume(&t, "odd_answer", json!({}), &asked, said).await).unwrap_err();
        assert!(failed.unsure && failed.words.contains("doesn't know"));
        assert_eq!(server.done(), ["odd_answer -"]);
        // Its own refusal says so.
        let failed = resume(&t, "odd_answer", json!({}), &asked, vec![]).await;
        assert!(matches!(failed, Ok(Answer::Asks(_))), "{failed:?}");
        server.books().trips_over_modern = true;
        let failed = (resume(&t, "odd_answer", json!({}), &asked, vec![]).await).unwrap_err();
        assert!(!failed.unsure, "{failed:?}");
    }

    /// A server that wants a person's yes: its refusal is learnt from, its question comes back,
    /// and the same call goes again with the answer and the server's own note, untouched.
    #[tokio::test]
    async fn a_servers_question_is_brought_back_and_answered() {
        let server = Asking::open(Speaks::Both);
        let t = at("asks", &server);
        let args = json!({ "id": "e1", "title": "Dentist" });
        // What needs no yes goes as it always did, greeting and all.
        begin(&t, "search", json!({})).await.unwrap();
        assert_eq!(server.books().heard.len(), 3);
        assert!(
            server
                .books()
                .heard
                .iter()
                .all(|(head, m)| { !head.contains(MODERN) && m["params"].get("_meta").is_none() })
        );

        let asked = asks(begin(&t, "delete_event", args.clone()).await.unwrap());
        assert_eq!(server.done(), ["search -"], "nothing is done yet");
        assert_eq!(asked.questions.len(), 1);
        assert_eq!(asked.questions[0].0, "approval_choice");
        assert!(
            asked.questions[0].1["message"]
                .as_str()
                .unwrap()
                .contains("Dentist")
        );
        let said = pick("approval_choice", "ALLOW_ONCE");
        let done = resume(&t, "delete_event", args.clone(), &asked, said)
            .await
            .unwrap();
        assert_eq!(text(done), "Done: delete_event e1");
        assert_eq!(server.done(), ["search -", "delete_event e1"], "once");
        let calls = server.books().of("tools/call");
        let (first, again) = (
            &calls[calls.len() - 2]["params"],
            &calls[calls.len() - 1]["params"],
        );
        assert_eq!(first["arguments"], again["arguments"]);
        assert_eq!(first["name"], again["name"]);
        assert_eq!(Some(&again["requestState"]), asked.state.as_ref());
        assert!(again["_meta"].get("requestState").is_none());
        // It's known by now: the next one isn't refused first.
        let before = server.books().heard.len();
        asks(begin(&t, "delete_event", args.clone()).await.unwrap());
        assert_eq!(server.books().heard.len(), before + 1);

        // Its own "Don't allow" goes back as the choice it is.
        let asked = asks(begin(&t, "delete_event", args.clone()).await.unwrap());
        let said = pick("approval_choice", "DENY_ONCE");
        let no = resume(&t, "delete_event", args, &asked, said)
            .await
            .unwrap();
        assert!(text(no).contains("declined"));
        assert_eq!(server.done().len(), 2);
        forget(&t.name);
    }

    /// An answer to another call, or one that came too late, does nothing: the server asks again.
    #[tokio::test]
    async fn a_changed_call_or_a_late_answer_is_asked_again() {
        let server = Asking::open(Speaks::Both);
        let t = at("changed", &server);
        let asked = asks(
            begin(&t, "delete_event", json!({ "id": "e1" }))
                .await
                .unwrap(),
        );
        let said = pick("approval_choice", "ALLOW_ONCE");
        let other = resume(
            &t,
            "delete_event",
            json!({ "id": "e2" }),
            &asked,
            said.clone(),
        )
        .await;
        asks(other.unwrap());
        let asked = asks(
            begin(&t, "delete_event", json!({ "id": "e1" }))
                .await
                .unwrap(),
        );
        server.books().expire();
        let late = resume(
            &t,
            "delete_event",
            json!({ "id": "e1" }),
            &asked,
            said.clone(),
        )
        .await;
        let asked = asks(late.unwrap());
        assert!(server.done().is_empty());
        // That new question can be answered.
        let done = resume(&t, "delete_event", json!({ "id": "e1" }), &asked, said)
            .await
            .unwrap();
        assert_eq!(text(done), "Done: delete_event e1");
        forget(&t.name);
    }

    #[tokio::test]
    async fn several_questions_and_a_word_to_come_again() {
        let server = Asking::open(Speaks::Both);
        let t = at("several", &server);
        let args = json!({ "id": "e1" });
        let asked = asks(begin(&t, "two_things", args.clone()).await.unwrap());
        assert_eq!(asked.questions.len(), 2);
        let mut said = pick("approval_choice", "ALLOW_ONCE");
        said.extend(pick("other", "DENY_ONCE"));
        resume(&t, "two_things", args.clone(), &asked, said)
            .await
            .unwrap();
        let asked = asks(begin(&t, "one_then_another", args.clone()).await.unwrap());
        let said = pick("approval_choice", "ALLOW_ONCE");
        let then = resume(&t, "one_then_another", args.clone(), &asked, said).await;
        let then = asks(then.unwrap());
        assert_eq!(then.questions[0].0, "second");
        let said = pick("second", "ALLOW_ONCE");
        resume(&t, "one_then_another", args.clone(), &then, said)
            .await
            .unwrap();
        let done = begin(&t, "come_again", args).await.unwrap();
        assert_eq!(text(done), "Done: come_again e1");
        assert_eq!(
            server.done(),
            ["two_things e1", "one_then_another e1", "come_again e1"]
        );
        forget(&t.name);
    }

    /// With nobody there to ask, a server isn't told that there is.
    #[tokio::test]
    async fn treks_own_reading_never_says_somebody_is_there() {
        let server = Asking::open(Speaks::Both);
        let t = at("nobody", &server);
        let said = call(&t, "delete_event", json!({ "id": "e1" }))
            .await
            .unwrap_err();
        assert!(said.contains("requires user confirmation"), "{said}");
        // Nor once another call has shown that it asks.
        asks(
            begin(&t, "delete_event", json!({ "id": "e1" }))
                .await
                .unwrap(),
        );
        call(&t, "delete_event", json!({ "id": "e1" }))
            .await
            .unwrap_err();
        assert!(server.done().is_empty());
        forget(&t.name);
    }

    /// A server that has never heard of any of this is asked as it always was, to the byte.
    #[tokio::test]
    async fn a_server_that_never_asks_sees_no_difference() {
        let server = Asking::open(Speaks::Old);
        let t = at("old", &server);
        tools(&t).await.unwrap();
        let done = begin(&t, "delete_event", json!({ "id": "e1" }))
            .await
            .unwrap();
        assert_eq!(text(done), "Done: delete_event e1");
        let books = server.books();
        let methods: Vec<_> = books
            .heard
            .iter()
            .map(|(_, m)| m["method"].as_str().unwrap())
            .collect();
        assert_eq!(
            methods,
            [
                "initialize",
                "notifications/initialized",
                "tools/list",
                "tools/call"
            ]
        );
        assert_eq!(books.heard[0].1["params"]["capabilities"], json!({}));
        assert_eq!(
            books.heard[3].1["params"],
            json!({ "name": "delete_event", "arguments": { "id": "e1" } })
        );
        for (head, _) in &books.heard[1..] {
            assert!(head.contains("mcp-protocol-version: 2025-06-18"), "{head}");
            assert!(!head.contains("mcp-method"), "{head}");
        }
        forget("old");
    }

    /// One that knows only the newer protocol works too; one that asks for it and then can't be
    /// spoken to in it says what it said first.
    #[tokio::test]
    async fn a_newer_server_and_a_muddled_one() {
        let server = Asking::open(Speaks::Modern);
        let t = at("newer", &server);
        assert!(names(&tools(&t).await.unwrap()).contains(&"delete_event".to_string()));
        let args = json!({ "id": "e1" });
        let asked = asks(begin(&t, "delete_event", args.clone()).await.unwrap());
        let said = pick("approval_choice", "ALLOW_ONCE");
        resume(&t, "delete_event", args.clone(), &asked, said)
            .await
            .unwrap();
        assert_eq!(server.done(), ["delete_event e1"]);
        forget(&t.name);

        let server = Asking::open(Speaks::Both);
        server.books().trips_over_modern = true;
        let t = at("muddled", &server);
        let said = begin(&t, "delete_event", args).await.unwrap_err();
        assert!(
            said.words.contains("requires user confirmation") && !said.unsure,
            "{said:?}"
        );
        begin(&t, "search", json!({})).await.unwrap();
        forget(&t.name);
    }

    /// When the line goes dead after the yes, nobody can say whether it was done.
    #[tokio::test]
    async fn a_line_that_goes_dead_after_the_yes_is_said_to_be_unsure() {
        let server = Asking::open(Speaks::Both);
        let t = at("dead", &server);
        let args = json!({ "id": "e1" });
        let asked = asks(begin(&t, "drop_line", args.clone()).await.unwrap());
        let said = pick("approval_choice", "ALLOW_ONCE");
        let failed = resume(&t, "drop_line", args, &asked, said)
            .await
            .unwrap_err();
        assert!(failed.unsure, "{failed:?}");
        assert_eq!(server.done(), ["drop_line e1"], "and it isn't tried again");
        forget(&t.name);
    }
}
