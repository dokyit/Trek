//! Manus agents (Manus Cue and the agents of a Manus account), by the Manus API v2
//! (https://open.manus.ai/docs): `agent.list` lists them, each with its main task (its one
//! standing conversation); `task.sendMessage` sends to it, `task.listMessages` reads what it
//! said (polled: a send returns no answer), `task.stop` stops its current run. The API can't
//! change an agent's instructions or schedules.

use super::http::{Request, Transport};
use super::{
    Account, Author, Bot, Can, Capabilities, Config, Credential, Error, Fut, Message, Platform,
    Poll, Provider, Remote, Sent, Turn,
};
use serde_json::{Value, json};
use std::sync::Arc;

pub const API: &str = "https://api.manus.ai/v2";

pub const CAPABILITIES: Capabilities = Capabilities {
    list: Can::Yes,
    threads: Can::No("A Manus agent has one conversation, its main task."),
    history: Can::Yes,
    attachments: Can::No("Trek doesn't upload files to Manus yet."),
    incoming: Can::Yes,
    edit_name: Can::No("Manus's API doesn't rename agents: do it in Manus."),
    edit_instructions: Can::No(
        "Manus's API doesn't change an agent's instructions: do it in Manus.",
    ),
    edit_model: Can::No("Manus picks its own models."),
    edit_profile: Can::No("Manus's API doesn't change an agent's profile: do it in Manus."),
    pause: Can::Yes,
    run_now: Can::No("Manus's API has no routines to run: send it a message."),
    schedules: Can::No("Manus's API has no schedules: set them in Manus."),
};

pub struct Manus {
    transport: Arc<dyn Transport>,
}

impl Manus {
    pub fn new(transport: Arc<dyn Transport>) -> Manus {
        Manus { transport }
    }
}

async fn call(t: &Arc<dyn Transport>, key: &str, request: Request) -> super::Result<Value> {
    let r = t
        .send(request.header("x-manus-api-key", key.trim()))
        .await?;
    let v = r.json().unwrap_or(Value::Null);
    if r.ok() && v["ok"].as_bool() != Some(false) {
        return Ok(v);
    }
    let said = v["error"]["message"].as_str().map(str::to_string);
    Err(match v["error"]["code"].as_str() {
        Some("unauthenticated" | "permission_denied") => {
            Error::Credential(said.unwrap_or_else(|| "Manus refused the key.".into()))
        }
        Some("rate_limited") => Error::Limited(r.retry_after.unwrap_or(30)),
        _ => super::status_error(&r, said),
    })
}

/// One `task.listMessages` event as a message, if it's something said.
fn message(e: &Value, task: &str) -> Option<Message> {
    let (author, body) = match e["type"].as_str()? {
        "user_message" => (Author::You, &e["user_message"]),
        "assistant_message" => (Author::Bot, &e["assistant_message"]),
        "error_message" => (Author::Bot, &e["error_message"]),
        _ => return None,
    };
    let text = match &body["content"] {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => body["message"].as_str().unwrap_or_default().to_string(),
    };
    let attachments = body["attachments"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| {
            a["filename"]
                .as_str()
                .or(a["name"].as_str())
                .unwrap_or("file")
                .to_string()
        })
        .collect();
    Some(Message {
        id: e["id"].as_str()?.to_string(),
        conversation: task.to_string(),
        author,
        text,
        at: e["timestamp"].as_i64().unwrap_or_default(),
        attachments,
    })
}

/// Whether the newest status says it's at work.
pub fn working(events: &Value) -> Option<bool> {
    events["messages"]
        .as_array()?
        .iter()
        .find(|e| e["type"] == "status_update")
        .and_then(|e| e["status_update"]["agent_status"].as_str())
        .map(|s| s == "running")
}

impl Provider for Manus {
    fn platform(&self) -> Platform {
        Platform::Manus
    }

    fn validate(&self, credential: Credential) -> Fut<Account> {
        let t = self.transport.clone();
        Box::pin(async move {
            let v = call(
                &t,
                &credential.secret,
                Request::get(format!("{API}/agent.list")),
            )
            .await?;
            let bots: Vec<Remote> = v["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| {
                    Some(Remote {
                        id: a["id"].as_str()?.to_string(),
                        name: a["nickname"].as_str().unwrap_or("Manus agent").to_string(),
                        detail: a["about"].as_str().unwrap_or_default().to_string(),
                        conversation: a["task_id"].as_str().map(str::to_string),
                    })
                })
                .collect();
            Ok(Account {
                name: "Manus account".into(),
                note: bots
                    .is_empty()
                    .then(|| "This account has no agents yet: make one in Manus.".into()),
                bots,
                models: vec![],
            })
        })
    }

    fn send(&self, credential: Credential, bot: Bot, turn: Turn) -> Fut<Sent> {
        let t = self.transport.clone();
        Box::pin(async move {
            if !turn.files.is_empty() {
                return Err(Error::Unsupported(
                    "Trek doesn't upload files to Manus yet.",
                ));
            }
            let task = bot.conversation.clone().ok_or_else(|| {
                Error::Other("Trek doesn't know this agent's main task: import it again.".into())
            })?;
            let v = call(
                &t,
                &credential.secret,
                Request::post_json(
                    format!("{API}/task.sendMessage"),
                    &json!({"task_id": task, "message": {"content": turn.text}}),
                ),
            )
            .await?;
            if v["status"] == "pending_owner_review" {
                return Err(Error::Other(
                    "Manus holds the message for the task's owner to review.".into(),
                ));
            }
            // The message itself comes back with the next read, under Manus's own id.
            Ok(Sent {
                conversation: task,
                messages: vec![],
                cursor: None,
            })
        })
    }

    fn poll(&self, credential: Credential, bot: Bot, cursor: Option<String>) -> Fut<Poll> {
        let t = self.transport.clone();
        Box::pin(async move {
            let Some(task) = bot.conversation.clone() else {
                return Ok(Poll::default());
            };
            // The newest page; messages already kept are skipped by id.
            let v = call(
                &t,
                &credential.secret,
                Request::get(format!(
                    "{API}/task.listMessages?task_id={}&order=desc&limit=50",
                    urlencode(&task)
                )),
            )
            .await?;
            let mut messages: Vec<Message> = v["messages"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| message(e, &task))
                .collect();
            messages.reverse();
            Ok(Poll {
                events: vec![],
                messages,
                cursor: working(&v)
                    .map(|w| if w { "running".into() } else { "idle".into() })
                    .or(cursor),
                ..Default::default()
            })
        })
    }

    fn config(&self, credential: Credential, bot: Bot) -> Fut<Config> {
        let t = self.transport.clone();
        Box::pin(async move {
            let id = bot.remote_id.clone().unwrap_or_default();
            let v = call(
                &t,
                &credential.secret,
                Request::get(format!("{API}/agent.detail?agent_id={}", urlencode(&id))),
            )
            .await?;
            Ok(Config {
                name: v["agent"]["nickname"].as_str().map(str::to_string),
                description: v["agent"]["about"].as_str().map(str::to_string),
                ..Default::default()
            })
        })
    }

    fn configure(&self, _credential: Credential, _bot: Bot, _config: Config) -> Fut<Config> {
        Box::pin(async {
            Err(Error::Unsupported(
                "Manus's API doesn't change an agent: do it in Manus.",
            ))
        })
    }

    fn control(&self, credential: Credential, bot: Bot, control: super::Control) -> Fut<()> {
        let t = self.transport.clone();
        Box::pin(async move {
            match control {
                super::Control::Pause => {
                    let task = bot.conversation.clone().unwrap_or_default();
                    call(
                        &t,
                        &credential.secret,
                        Request::post_json(format!("{API}/task.stop"), &json!({"task_id": task})),
                    )
                    .await?;
                    Ok(())
                }
                // A message resumes a stopped task; Trek reads it again.
                super::Control::Resume | super::Control::TakeOver => Ok(()),
                super::Control::RunNow => Err(Error::Unsupported(
                    "Manus's API has no routines to run: send it a message.",
                )),
            }
        })
    }
}

/// A query value, percent-encoded.
pub(crate) fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::http::{Method, Recorded};
    use super::*;

    fn cred() -> Credential {
        Credential {
            secret: "manus-key-test".into(),
            endpoint: None,
            reply: None,
        }
    }

    fn run<T>(f: Fut<T>) -> super::super::Result<T> {
        futures::executor::block_on(f)
    }

    fn bot() -> Bot {
        let mut b = Bot::new(Platform::Manus, "Cue");
        b.remote_id = Some("agt_1".into());
        b.conversation = Some("task_main_1".into());
        b
    }

    #[test]
    fn a_key_lists_its_agents_with_their_main_tasks() {
        let rec = Recorded::new().on(
            Method::Get,
            "/v2/agent.list",
            200,
            r#"{"ok":true,"request_id":"r1","data":[{"id":"agt_1","task_id":"task_main_1","nickname":"Cue","about":"Personal agent"}]}"#,
        );
        let a = run(Manus::new(rec.arc()).validate(cred())).unwrap();
        assert_eq!(a.bots[0].conversation.as_deref(), Some("task_main_1"));
        assert_eq!(a.bots[0].name, "Cue");
        let asked = rec.last("agent.list").unwrap();
        assert!(
            asked
                .headers
                .contains(&("x-manus-api-key".into(), "manus-key-test".into()))
        );
    }

    #[test]
    fn a_refused_key_is_a_credential_error() {
        let rec = Recorded::new().on(Method::Get, "/v2/agent.list", 401, r#"{"ok":false,"request_id":"r","error":{"code":"unauthenticated","message":"Invalid API key"}}"#);
        assert!(matches!(
            run(Manus::new(rec.arc()).validate(cred())),
            Err(Error::Credential(_))
        ));
        let rec = Recorded::new().on(
            Method::Get,
            "/v2/agent.list",
            429,
            r#"{"ok":false,"error":{"code":"rate_limited","message":"Rate limit exceeded."}}"#,
        );
        assert!(matches!(
            run(Manus::new(rec.arc()).validate(cred())),
            Err(Error::Limited(_))
        ));
    }

    #[test]
    fn a_message_goes_to_the_main_task_and_answers_come_by_reading() {
        let rec = Recorded::new()
            .on(Method::Post, "/v2/task.sendMessage", 200, r#"{"ok":true,"request_id":"r","task_id":"task_main_1","status":"delivered"}"#)
            .on(
                Method::Get,
                "/v2/task.listMessages",
                200,
                r#"{"ok":true,"task_id":"task_main_1","messages":[
                    {"id":"e3","type":"status_update","timestamp":1700000003000,"status_update":{"agent_status":"running"}},
                    {"id":"e2","type":"assistant_message","timestamp":1700000002000,"assistant_message":{"content":"On it.","attachments":[{"filename":"plan.md"}]}},
                    {"id":"e1","type":"user_message","timestamp":1700000001000,"user_message":{"content":"Plan my week","message_type":"text"}}
                ],"has_more":false}"#,
            );
        let m = Manus::new(rec.arc());
        let turn = Turn {
            text: "Plan my week".into(),
            ..Default::default()
        };
        let sent = run(m.send(cred(), bot(), turn)).unwrap();
        assert_eq!(sent.conversation, "task_main_1");
        assert_eq!(
            rec.last("sendMessage").unwrap().json().unwrap(),
            json!({"task_id":"task_main_1","message":{"content":"Plan my week"}})
        );
        let poll = run(m.poll(cred(), bot(), None)).unwrap();
        assert_eq!(poll.messages.len(), 2);
        assert_eq!(
            (
                poll.messages[0].author.clone(),
                poll.messages[0].text.as_str()
            ),
            (Author::You, "Plan my week")
        );
        assert_eq!(poll.messages[1].author, Author::Bot);
        assert_eq!(poll.messages[1].attachments, ["plan.md"]);
        assert_eq!(poll.cursor.as_deref(), Some("running"));
        assert!(
            rec.last("listMessages")
                .unwrap()
                .url
                .contains("task_id=task_main_1")
        );
    }

    #[test]
    fn pause_stops_its_run() {
        let rec = Recorded::new().on(
            Method::Post,
            "/v2/task.stop",
            200,
            r#"{"ok":true,"request_id":"r"}"#,
        );
        run(Manus::new(rec.arc()).control(cred(), bot(), super::super::Control::Pause)).unwrap();
        assert_eq!(
            rec.last("task.stop").unwrap().json().unwrap(),
            json!({"task_id":"task_main_1"})
        );
    }

    #[test]
    fn query_values_are_encoded() {
        assert_eq!(urlencode("a b&c"), "a%20b%26c");
    }
}
