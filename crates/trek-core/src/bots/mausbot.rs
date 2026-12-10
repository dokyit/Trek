//! MausBot (OpenMausBot, https://github.com/milind-soni/OpenMausBot): a team of AI bots in a
//! chat app on this computer, each an agent on the user's own `claude` or `codex` login. Trek
//! reaches it the way MausBot's own `openmausbot` command does: through its server on
//! `127.0.0.1` (port 8799, else 18799 or 28799), with a chat-only session that the person allows
//! in MausBot ([`sign_in`], [`signed_in`]).
//!
//! - `GET /api/bots` lists the bots, each with the conversation it has open.
//! - `POST /api/bots/<id>/messages` sends to one; the answer is written to the conversation.
//! - `GET /api/threads/<id>/messages` reads it, and `GET /api/threads/<id>/job` says whether the
//!   bot is at work (read again soon while it is: the server is on this computer).
//! - `POST /api/bots/<id>/interrupt` stops its run.
//!
//! A chat-only session can't change a bot, so its name, instructions and model are MausBot's to
//! change. The evidence, with the source lines, is in `docs/bots-research.md`.

use super::http::{Request, Response, Transport};
use super::{
    Account, Author, Bot, Can, Capabilities, Config, Credential, Error, Fut, Message, Platform,
    Poll, Provider, Remote, Sent, Turn,
};
use serde_json::{Value, json};
use std::sync::Arc;

/// Where MausBot's server listens on this computer, in the order its own command looks.
pub const PORTS: [u16; 3] = [8799, 18799, 28799];

/// How soon a bot at work is read again: its server is on this computer, so this is cheap.
pub const AGAIN_MS: u64 = 1500;

/// A message the user sent with no answer yet counts as work under way for this long (the turn
/// may not have started when it's read).
const ANSWER_DUE_MS: i64 = 30_000;

pub const CAPABILITIES: Capabilities = Capabilities {
    list: Can::Yes,
    threads: Can::No("Trek writes in the conversation the bot has open in MausBot."),
    history: Can::Yes,
    attachments: Can::No("Trek sends MausBot text only."),
    incoming: Can::Yes,
    edit_name: Can::No("Change a MausBot bot in MausBot."),
    edit_instructions: Can::No("Change a MausBot bot in MausBot."),
    edit_model: Can::No("Change a MausBot bot in MausBot."),
    edit_profile: Can::No("Change a MausBot bot in MausBot."),
    pause: Can::Yes,
    run_now: Can::No("MausBot's routines run in MausBot."),
    schedules: Can::No("MausBot's routines run in MausBot."),
};

/// Said when MausBot doesn't answer on this computer.
pub fn not_running_words(installed: bool) -> &'static str {
    if installed {
        "MausBot isn't running. Open it, then try again."
    } else {
        "MausBot isn't on this computer. Install it from mausbot.com, open it, then try again."
    }
}

/// Whether MausBot has been installed or run here: its app, or its data folder in the home
/// folder, which it makes the first time it runs on any platform.
pub fn installed() -> bool {
    let home = crate::paths::home();
    let mut places = vec![home.join(".openmausbot")];
    if cfg!(target_os = "macos") {
        places.push("/Applications/OpenMausBot.app".into());
        places.push(home.join("Applications/OpenMausBot.app"));
    }
    places.iter().any(|p| p.exists())
}

/// The address of the MausBot server answering on this computer.
pub fn find(transport: Arc<dyn Transport>) -> Fut<String> {
    Box::pin(async move {
        for port in PORTS {
            let base = format!("http://127.0.0.1:{port}");
            let Ok(r) = transport
                .send(Request::get(format!("{base}/api/health")))
                .await
            else {
                continue;
            };
            if r.ok() && r.json().is_some_and(|v| v["app"] == "openmausbot") {
                return Ok(base);
            }
        }
        Err(Error::Other(not_running_words(installed()).into()))
    })
}

/// A sign-in waiting for the person to press Allow in MausBot, where the same code shows.
#[derive(Clone, PartialEq, Eq)]
pub struct SignIn {
    pub base: String,
    pub id: String,
    /// The code MausBot shows beside Allow (`ABCD-EFGH`), for the person to match.
    pub code: String,
    /// Proves to MausBot that the session goes to whoever asked: only its hash was sent.
    verifier: String,
    /// When MausBot forgets it, in ms since the epoch.
    pub expires: i64,
}

impl std::fmt::Debug for SignIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignIn")
            .field("base", &self.base)
            .field("code", &self.code)
            .field("expires", &self.expires)
            .finish_non_exhaustive()
    }
}

/// Ask MausBot at `base` to let Trek in, chat only. MausBot shows a card with the code; nothing
/// is granted until the person presses Allow there.
pub fn sign_in(transport: Arc<dyn Transport>, base: String, label: String) -> Fut<SignIn> {
    Box::pin(async move {
        use base64::Engine as _;
        use sha2::Digest as _;
        let verifier = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        let hash = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(sha2::Sha256::digest(verifier.as_bytes()));
        let r = transport
            .send(Request::post_json(
                format!("{base}/api/auth/cli-login"),
                &json!({"label": label, "scope": "client", "verifierHash": hash}),
            ))
            .await
            .map_err(|_| Error::Other(not_running_words(true).into()))?;
        let v = r.json().unwrap_or(Value::Null);
        if r.status == 404 {
            return Err(Error::Other(
                "This MausBot is too old to let Trek sign in: update it, then try again.".into(),
            ));
        }
        if r.status != 201 {
            return Err(refusal(&r, &v));
        }
        Ok(SignIn {
            base,
            id: v["id"].as_str().unwrap_or_default().to_string(),
            code: v["code"].as_str().unwrap_or_default().to_string(),
            verifier,
            expires: v["expiresAt"].as_i64().unwrap_or_default(),
        })
    })
}

/// Whether the person allowed `sign_in` yet: the session's token once they have, `None` while
/// it waits.
pub fn signed_in(transport: Arc<dyn Transport>, sign_in: SignIn) -> Fut<Option<String>> {
    Box::pin(async move {
        let r = transport
            .send(Request::post_json(
                format!("{}/api/auth/cli-login/{}", sign_in.base, sign_in.id),
                &json!({"verifier": sign_in.verifier}),
            ))
            .await
            .map_err(|_| Error::Other(not_running_words(true).into()))?;
        let v = r.json().unwrap_or(Value::Null);
        match (r.status, v["token"].as_str()) {
            (202, _) => Ok(None),
            (200, Some(token)) if !token.trim().is_empty() => Ok(Some(token.trim().to_string())),
            (404, _) => Err(Error::Other(
                "MausBot ended the sign-in before it was allowed. Try again.".into(),
            )),
            _ if v["state"] == "denied" => {
                Err(Error::Credential("It was denied in MausBot.".into()))
            }
            _ => Err(refusal(&r, &v)),
        }
    })
}

/// What MausBot said when it refused, in words.
fn refusal(r: &Response, v: &Value) -> Error {
    let said = v["error"].as_str().map(str::to_string);
    match r.status {
        401 => Error::Credential(
            "MausBot ended Trek's sign-in. Connect MausBot again (New bot › Connect).".into(),
        ),
        _ => super::status_error(r, said),
    }
}

pub struct MausBot {
    transport: Arc<dyn Transport>,
}

impl MausBot {
    pub fn new(transport: Arc<dyn Transport>) -> MausBot {
        MausBot { transport }
    }
}

/// The server a bot was connected at (none: look again).
fn base(credential: &Credential) -> super::Result<String> {
    credential
        .endpoint
        .as_deref()
        .map(|e| e.trim().trim_end_matches('/').to_string())
        .filter(|e| e.starts_with("http://127.0.0.1:"))
        .ok_or_else(|| Error::Other("Trek doesn't know where MausBot is: connect it again.".into()))
}

async fn call(
    t: &Arc<dyn Transport>,
    credential: &Credential,
    request: Request,
) -> super::Result<Value> {
    let r = t
        .send(request.bearer(credential.secret.trim()))
        .await
        .map_err(|_| Error::Other(not_running_words(installed()).into()))?;
    let v = r.json().unwrap_or(Value::Null);
    if r.ok() {
        return Ok(v);
    }
    Err(refusal(&r, &v))
}

/// The bot `id` in `GET /api/bots`.
async fn record(t: &Arc<dyn Transport>, credential: &Credential, id: &str) -> super::Result<Value> {
    let b = base(credential)?;
    let v = call(
        t,
        credential,
        Request::get(format!("{b}/api/bots?messages=0")),
    )
    .await?;
    v["bots"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["id"] == id)
        .cloned()
        .ok_or_else(|| Error::Other("MausBot no longer has this bot.".into()))
}

/// The line under a bot's name: its title, else its model.
fn detail(r: &Value) -> String {
    r["title"]
        .as_str()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| model(r).unwrap_or_default())
}

fn model(r: &Value) -> Option<String> {
    r["modelSelection"]["model"]
        .as_str()
        .filter(|m| !m.is_empty())
        .map(str::to_string)
}

/// One message of a conversation, if it's something said: what the user or the bot wrote, a
/// question or approval it asks (its words), or a turn that failed. Its own bookkeeping (steps,
/// digests) is left out.
fn message(m: &Value, thread: &str) -> Option<Message> {
    let id = m["id"].as_str()?.to_string();
    let at = m["at"].as_i64().unwrap_or_default();
    let card = &m["card"];
    let (author, text) = if card.is_object() {
        let title = card["title"].as_str().unwrap_or_default().trim();
        let sub = card["subtitle"].as_str().unwrap_or_default().trim();
        let text = [title, sub]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        (Author::Bot, text)
    } else {
        match (m["role"].as_str()?, m["kind"].as_str()?) {
            ("user", "text") => (Author::You, m["text"].as_str()?.to_string()),
            ("bot", "text") => (Author::Bot, m["text"].as_str()?.to_string()),
            ("bot", "activity")
                if m["tool"]["ok"] == false
                    && m["tool"]["name"]
                        .as_str()
                        .is_some_and(|n| n.trim().to_lowercase().starts_with("error")) =>
            {
                (Author::Bot, m["tool"]["name"].as_str()?.trim().to_string())
            }
            _ => return None,
        }
    };
    (!text.trim().is_empty()).then(|| Message {
        id,
        conversation: thread.to_string(),
        author,
        text,
        at,
        attachments: vec![],
    })
}

/// Whether the conversation's job says the bot is at work, or a message of the user's waits for
/// its first answer.
fn working(job: &Value, raw: &[Value]) -> bool {
    let c = &job["conversation"];
    if c["busy"] == true || c["queued"].as_u64().unwrap_or(0) > 0 {
        return true;
    }
    if matches!(job["state"].as_str(), Some("running" | "waiting")) {
        return true;
    }
    if job["state"] == "needs-input" || job["counts"]["needsInput"].as_u64().unwrap_or(0) > 0 {
        return false;
    }
    let said = raw
        .iter()
        .rev()
        .find(|m| matches!(m["kind"].as_str(), Some("text")) || m["card"].is_object());
    let now = job["now"].as_i64().unwrap_or_else(crate::store::now_ms);
    said.is_some_and(|m| {
        m["role"] == "user" && now - m["at"].as_i64().unwrap_or_default() < ANSWER_DUE_MS
    })
}

impl Provider for MausBot {
    fn platform(&self) -> Platform {
        Platform::MausBot
    }

    fn validate(&self, credential: Credential) -> Fut<Account> {
        let t = self.transport.clone();
        Box::pin(async move {
            let b = base(&credential)?;
            let v = call(
                &t,
                &credential,
                Request::get(format!("{b}/api/bots?messages=0")),
            )
            .await?;
            let bots: Vec<Remote> = v["bots"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|r| r["hidden"] != true)
                .filter_map(|r| {
                    Some(Remote {
                        id: r["id"].as_str()?.to_string(),
                        name: r["name"].as_str().unwrap_or("MausBot bot").to_string(),
                        detail: detail(r),
                        conversation: r["threadId"].as_str().map(str::to_string),
                    })
                })
                .collect();
            Ok(Account {
                name: "MausBot on this computer".into(),
                note: bots
                    .is_empty()
                    .then(|| "MausBot has no bots yet: make one in MausBot.".into()),
                bots,
                models: vec![],
            })
        })
    }

    fn send(&self, credential: Credential, bot: Bot, turn: Turn) -> Fut<Sent> {
        let t = self.transport.clone();
        Box::pin(async move {
            if !turn.files.is_empty() {
                return Err(Error::Unsupported("Trek sends MausBot text only."));
            }
            let b = base(&credential)?;
            let id = bot.remote_id.clone().unwrap_or_default();
            let thread = match turn.conversation.or(bot.conversation.clone()) {
                Some(c) => c,
                None => record(&t, &credential, &id).await?["threadId"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
            };
            let v = call(
                &t,
                &credential,
                Request::post_json(
                    format!("{b}/api/bots/{}/messages", super::manus::urlencode(&id)),
                    &json!({
                        "text": turn.text,
                        "threadId": thread,
                        // The same id never sends twice, should this be asked again.
                        "sendId": format!("trek-{}", uuid::Uuid::new_v4().simple()),
                    }),
                ),
            )
            .await?;
            // Sent at once, or queued behind its current turn (then it shows when it's read).
            let messages = message(&v["message"], &thread).into_iter().collect();
            Ok(Sent {
                conversation: v["threadId"].as_str().unwrap_or(&thread).to_string(),
                messages,
                cursor: None,
            })
        })
    }

    fn poll(&self, credential: Credential, bot: Bot, cursor: Option<String>) -> Fut<Poll> {
        let t = self.transport.clone();
        Box::pin(async move {
            let Some(thread) = bot.conversation.clone() else {
                return Ok(Poll::default());
            };
            let b = base(&credential)?;
            let page = call(
                &t,
                &credential,
                Request::get(format!(
                    "{b}/api/threads/{}/messages?limit=50",
                    super::manus::urlencode(&thread)
                )),
            )
            .await?;
            let job = call(
                &t,
                &credential,
                Request::get(format!(
                    "{b}/api/threads/{}/job",
                    super::manus::urlencode(&thread)
                )),
            )
            .await?;
            let raw: Vec<Value> = page["messages"].as_array().cloned().unwrap_or_default();
            let working = working(&job, &raw);
            Ok(Poll {
                messages: raw.iter().filter_map(|m| message(m, &thread)).collect(),
                cursor,
                working: Some(working),
                again_in: working.then_some(AGAIN_MS),
                ..Default::default()
            })
        })
    }

    fn config(&self, credential: Credential, bot: Bot) -> Fut<Config> {
        let t = self.transport.clone();
        Box::pin(async move {
            let r = record(
                &t,
                &credential,
                bot.remote_id.as_deref().unwrap_or_default(),
            )
            .await?;
            Ok(Config {
                name: r["name"].as_str().map(str::to_string),
                model: model(&r),
                description: r["title"]
                    .as_str()
                    .filter(|t| !t.trim().is_empty())
                    .map(str::to_string),
                ..Default::default()
            })
        })
    }

    fn configure(&self, _credential: Credential, _bot: Bot, _config: Config) -> Fut<Config> {
        Box::pin(async { Err(Error::Unsupported("Change a MausBot bot in MausBot.")) })
    }

    fn control(&self, credential: Credential, bot: Bot, control: super::Control) -> Fut<()> {
        let t = self.transport.clone();
        Box::pin(async move {
            match control {
                // Stop: what it's doing now ends; a message starts it again.
                super::Control::Pause => {
                    let b = base(&credential)?;
                    let id = bot.remote_id.clone().unwrap_or_default();
                    call(
                        &t,
                        &credential,
                        Request::post_json(
                            format!("{b}/api/bots/{}/interrupt", super::manus::urlencode(&id)),
                            &json!({"threadId": bot.conversation.clone().unwrap_or_default()}),
                        ),
                    )
                    .await?;
                    Ok(())
                }
                super::Control::Resume | super::Control::TakeOver => Ok(()),
                super::Control::RunNow => {
                    Err(Error::Unsupported("MausBot's routines run in MausBot."))
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::http::{Method, Recorded};
    use super::*;

    const BASE: &str = "http://127.0.0.1:8799";

    fn token() -> String {
        super::super::fake::mausbot_session()
    }

    fn cred() -> Credential {
        Credential {
            secret: token(),
            endpoint: Some(BASE.into()),
            reply: None,
        }
    }

    fn run<T>(f: Fut<T>) -> super::super::Result<T> {
        futures::executor::block_on(f)
    }

    fn bot() -> Bot {
        let mut b = Bot::new(Platform::MausBot, "Pinger");
        b.remote_id = Some("b4fa".into());
        b.conversation = Some("th-1".into());
        b
    }

    const BOTS: &str = r#"{"bots":[
        {"id":"b4fa","threadId":"th-1","name":"Pinger","title":"Answers pings","modelSelection":{"instanceId":"claude","model":"claude-haiku-5-5"},"tasks":[{"threadId":"th-1","busy":false,"activity":"idle"}]},
        {"id":"228f","threadId":"th-2","name":"MausBot","title":"","modelSelection":{"instanceId":"claude","model":"claude-sonnet-5-5"},"tasks":[]},
        {"id":"9c1d","threadId":"th-3","name":"Hidden","hidden":true,"tasks":[]}
    ],"groups":[]}"#;

    #[test]
    fn it_is_found_on_the_first_port_that_says_it_is_mausbot() {
        let rec = Recorded::new()
            .on(
                Method::Get,
                ":8799/api/health",
                200,
                r#"{"app":"something-else"}"#,
            )
            .on(
                Method::Get,
                ":18799/api/health",
                200,
                r#"{"app":"openmausbot","version":"0.1.193"}"#,
            );
        assert_eq!(run(find(rec.arc())).unwrap(), "http://127.0.0.1:18799");
        // Nothing answers: it says so, in words, and names no port.
        let e = run(find(Recorded::new().arc())).unwrap_err();
        assert!(e.to_string().starts_with("MausBot isn"), "{e}");
    }

    #[test]
    fn signing_in_shows_mausbots_code_and_collects_the_session_once_allowed() {
        // Routes match by what a URL contains: the ask is answered once, then the reads.
        let rec = Recorded::new()
            .once(
                Method::Post,
                "/api/auth/cli-login",
                201,
                r#"{"id":"req_0123456789abcdef","code":"XZLH-QNPZ","expiresAt":1796356476617,"intervalMs":1000}"#,
            )
            .once(Method::Post, "/api/auth/cli-login/req_0123456789abcdef", 202, r#"{"state":"waiting"}"#)
            .once(
                Method::Post,
                "/api/auth/cli-login/req_0123456789abcdef",
                200,
                &json!({"state":"allowed","token": token(),"session":{"scopes":["client"]}}).to_string(),
            );
        let s = run(sign_in(rec.arc(), BASE.into(), "Trek".into())).unwrap();
        assert_eq!(s.code, "XZLH-QNPZ");
        // Chat only, and only the verifier's hash goes with the ask.
        let asked = rec.last("/api/auth/cli-login").unwrap().json().unwrap();
        assert_eq!(asked["scope"], "client");
        assert_eq!(asked["verifierHash"].as_str().unwrap().len(), 43);
        assert!(!format!("{s:?}").contains(&s.verifier));
        assert_eq!(run(signed_in(rec.arc(), s.clone())).unwrap(), None);
        assert_eq!(run(signed_in(rec.arc(), s.clone())).unwrap(), Some(token()));
        let polled = rec.last("req_0123456789abcdef").unwrap().json().unwrap();
        assert_eq!(polled["verifier"], s.verifier.as_str());
    }

    #[test]
    fn a_denied_or_ended_sign_in_says_so() {
        let s = SignIn {
            base: BASE.into(),
            id: "req_x".into(),
            code: "AAAA-BBBB".into(),
            verifier: "v".repeat(64),
            expires: 0,
        };
        let rec = Recorded::new().on(
            Method::Post,
            "/api/auth/cli-login/req_x",
            403,
            r#"{"state":"denied","error":"the sign-in was denied in MausBot"}"#,
        );
        assert!(matches!(
            run(signed_in(rec.arc(), s.clone())),
            Err(Error::Credential(_))
        ));
        let rec = Recorded::new().on(
            Method::Post,
            "/api/auth/cli-login/req_x",
            404,
            r#"{"state":"gone"}"#,
        );
        assert!(matches!(run(signed_in(rec.arc(), s)), Err(Error::Other(_))));
    }

    #[test]
    fn the_session_lists_its_bots_with_their_open_conversations() {
        let rec = Recorded::new().on(Method::Get, "/api/bots", 200, BOTS);
        let a = run(MausBot::new(rec.arc()).validate(cred())).unwrap();
        let names: Vec<_> = a
            .bots
            .iter()
            .map(|b| (b.name.as_str(), b.detail.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("Pinger", "Answers pings"),
                ("MausBot", "claude-sonnet-5-5")
            ]
        );
        assert_eq!(a.bots[0].conversation.as_deref(), Some("th-1"));
        let asked = rec.last("/api/bots").unwrap();
        assert!(asked.url.starts_with(BASE));
        assert!(
            asked
                .headers
                .contains(&("Authorization".into(), format!("Bearer {}", token())))
        );
    }

    #[test]
    fn a_session_mausbot_ended_is_a_credential_error() {
        let rec = Recorded::new().on(Method::Get, "/api/bots", 401, r#"{"error":"unauthorized: this session has expired or was revoked; pair this device again"}"#);
        let e = run(MausBot::new(rec.arc()).validate(cred())).unwrap_err();
        assert!(matches!(e, Error::Credential(_)));
        assert!(!e.to_string().contains(&super::super::fake::secret_run()));
    }

    #[test]
    fn mausbot_not_running_is_said_plainly() {
        let e = run(MausBot::new(Recorded::new().arc()).poll(cred(), bot(), None)).unwrap_err();
        assert!(e.to_string().starts_with("MausBot isn"), "{e}");
        // An address that isn't this computer's is never asked.
        let mut far = cred();
        far.endpoint = Some("https://example.com".into());
        let rec = Recorded::new();
        assert!(run(MausBot::new(rec.arc()).validate(far)).is_err());
        assert!(rec.requests().is_empty());
    }

    #[test]
    fn a_message_goes_to_its_open_conversation_and_shows_at_once() {
        let rec = Recorded::new().on(
            Method::Post,
            "/api/bots/b4fa/messages",
            202,
            r#"{"ok":true,"threadId":"th-1","message":{"id":"m1","at":1796355886996,"role":"user","kind":"text","text":"Reply with the word pong"}}"#,
        );
        let turn = Turn {
            text: "Reply with the word pong".into(),
            ..Default::default()
        };
        let sent = run(MausBot::new(rec.arc()).send(cred(), bot(), turn)).unwrap();
        assert_eq!(sent.conversation, "th-1");
        assert_eq!(sent.messages[0].author, Author::You);
        let body = rec.last("/messages").unwrap().json().unwrap();
        assert_eq!(body["text"], "Reply with the word pong");
        assert_eq!(body["threadId"], "th-1");
        assert!(body["sendId"].as_str().unwrap().starts_with("trek-"));
    }

    #[test]
    fn reading_keeps_what_was_said_and_says_while_it_works() {
        let page = r#"{"messages":[
            {"id":"g","at":1796355807802,"role":"bot","kind":"text","text":"Hi, I'm Pinger."},
            {"id":"m1","at":1796355886996,"role":"user","kind":"text","text":"Reply with the word pong"},
            {"id":"m2","at":1796355888359,"role":"bot","kind":"text","text":"pong"},
            {"id":"d","at":1796355888371,"role":"bot","kind":"digest","text":"[digest] reply: pong"},
            {"id":"s","at":1796355888400,"role":"bot","kind":"activity","tool":{"name":"stopped: You stopped this.","ok":true}},
            {"id":"e","at":1796355888500,"role":"bot","kind":"activity","tool":{"name":"error: claude exited","ok":false}},
            {"id":"c","at":1796355888600,"role":"bot","kind":"text","text":"","card":{"title":"Run ls?","subtitle":"In the project folder","options":["Allow","Deny"],"requestId":"r1"}}
        ],"hasMore":false}"#;
        let rec = Recorded::new()
            .on(Method::Get, "/api/threads/th-1/messages", 200, page)
            .once(Method::Get, "/api/threads/th-1/job", 200, r#"{"state":"running","now":1796355889000,"conversation":{"busy":true,"activity":"working","queued":0}}"#)
            .once(Method::Get, "/api/threads/th-1/job", 200, r#"{"state":"idle","now":1796355999000,"conversation":{"busy":false,"activity":"idle","queued":0}}"#);
        let m = MausBot::new(rec.arc());
        let p = run(m.poll(cred(), bot(), None)).unwrap();
        let said: Vec<_> = p
            .messages
            .iter()
            .map(|m| (m.author.clone(), m.text.as_str()))
            .collect();
        assert_eq!(
            said,
            [
                (Author::Bot, "Hi, I'm Pinger."),
                (Author::You, "Reply with the word pong"),
                (Author::Bot, "pong"),
                (Author::Bot, "error: claude exited"),
                (Author::Bot, "Run ls?\nIn the project folder"),
            ]
        );
        assert_eq!((p.working, p.again_in), (Some(true), Some(AGAIN_MS)));
        let p = run(m.poll(cred(), bot(), None)).unwrap();
        assert_eq!((p.working, p.again_in), (Some(false), None));
    }

    #[test]
    fn a_message_not_yet_answered_counts_as_work_under_way() {
        let job =
            |now: i64| json!({"state":"idle","now":now,"conversation":{"busy":false,"queued":0}});
        let raw = vec![json!({"id":"m1","at":1_000_000,"role":"user","kind":"text","text":"hi"})];
        assert!(working(&job(1_005_000), &raw));
        assert!(!working(&job(1_000_000 + ANSWER_DUE_MS + 1), &raw));
        let waiting = json!({"state":"needs-input","now":1_000_001,"conversation":{"busy":false}});
        assert!(!working(&waiting, &raw));
    }

    #[test]
    fn pause_stops_its_run() {
        let rec = Recorded::new().on(
            Method::Post,
            "/api/bots/b4fa/interrupt",
            200,
            r#"{"ok":true}"#,
        );
        run(MausBot::new(rec.arc()).control(cred(), bot(), super::super::Control::Pause)).unwrap();
        assert_eq!(
            rec.last("/interrupt").unwrap().json().unwrap(),
            json!({"threadId":"th-1"})
        );
    }
}
