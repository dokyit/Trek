//! Custom bots: anything behind an OpenAI-compatible endpoint, the shape most self-hosted and
//! third-party bots speak (OpenClaw's gateway, where each agent is a model `openclaw/<agent>`;
//! Meta's Model API; Ollama, LM Studio; dots-bridge). The documented shape Trek uses:
//!
//! - `GET {base}/models` with `Authorization: Bearer <token>` (the token optional): the bots or
//!   models it has, `{"data": [{"id": "…"}]}`, listed to import.
//! - `POST {base}/chat/completions` with `{"model", "messages": [{"role", "content"}]}`, answered
//!   with `{"choices": [{"message": {"content": "…"}}]}`.
//!
//! The endpoint keeps no conversation, so Trek sends the conversation so far with each turn.

use super::http::{Request, Transport};
use super::{
    Account, Author, Bot, Can, Capabilities, Config, Credential, Error, Fut, Message, Platform,
    Provider, Remote, Sent, Turn,
};
use serde_json::{Value, json};
use std::sync::Arc;

pub const CAPABILITIES: Capabilities = Capabilities {
    list: Can::Yes,
    threads: Can::Yes,
    history: Can::No("The endpoint keeps no conversation: Trek keeps what was said."),
    attachments: Can::Yes,
    incoming: Can::No("A custom bot answers only what it's sent."),
    edit_name: Can::Yes,
    edit_instructions: Can::Yes,
    edit_model: Can::Yes,
    edit_profile: Can::No("A custom endpoint has no profile to set."),
    pause: Can::Yes,
    run_now: Can::No("A custom endpoint has no routines: make a Trek bot for a schedule."),
    schedules: Can::No("A custom endpoint has no schedules: make a Trek bot for a schedule."),
};

/// The most earlier messages sent along with a turn.
const HISTORY: usize = 40;

pub struct Custom {
    transport: Arc<dyn Transport>,
}

impl Custom {
    pub fn new(transport: Arc<dyn Transport>) -> Custom {
        Custom { transport }
    }
}

/// The base URL as given, checked: https, or http to this computer only (a local server).
pub fn base_url(url: Option<&str>) -> super::Result<String> {
    let url = url.unwrap_or_default().trim().trim_end_matches('/');
    let local = ["http://localhost", "http://127.0.0.1", "http://[::1]"]
        .iter()
        .any(|p| url.starts_with(p));
    if !(url.starts_with("https://") || local)
        || url.contains(char::is_whitespace)
        || url.len() < 10
    {
        return Err(Error::Other(
            "The base URL starts with https:// (or http://localhost for a server on this computer).".into(),
        ));
    }
    Ok(url.to_string())
}

fn with_auth(r: Request, credential: &Credential) -> Request {
    match credential.secret.trim() {
        "" => r,
        token => r.bearer(token),
    }
}

fn error_text(v: &Value) -> Option<String> {
    v["error"]["message"]
        .as_str()
        .or(v["error"].as_str())
        .map(str::to_string)
}

impl Provider for Custom {
    fn platform(&self) -> Platform {
        Platform::Custom
    }

    fn validate(&self, credential: Credential) -> Fut<Account> {
        let t = self.transport.clone();
        Box::pin(async move {
            let base = base_url(credential.endpoint.as_deref())?;
            let r = t
                .send(with_auth(
                    Request::get(format!("{base}/models")),
                    &credential,
                ))
                .await?;
            let v = r.json().unwrap_or(Value::Null);
            if !r.ok() {
                return Err(super::status_error(&r, error_text(&v)));
            }
            let Some(list) = v["data"].as_array() else {
                return Err(Error::Other(
                    "That address answered, but not with a list of models ({\"data\": […]}): is it the API's base URL?".into(),
                ));
            };
            let bots: Vec<Remote> = list
                .iter()
                .filter_map(|m| {
                    let id = m["id"].as_str()?.to_string();
                    Some(Remote {
                        name: id.rsplit('/').next().unwrap_or(&id).to_string(),
                        detail: id.clone(),
                        id,
                        conversation: None,
                    })
                })
                .collect();
            Ok(Account {
                name: base.clone(),
                note: bots
                    .is_empty()
                    .then(|| "It lists no models: name the model yourself after adding it.".into()),
                models: bots.iter().map(|b| b.id.clone()).collect(),
                bots,
            })
        })
    }

    fn send(&self, credential: Credential, bot: Bot, turn: Turn) -> Fut<Sent> {
        let t = self.transport.clone();
        Box::pin(async move {
            let base = base_url(bot.endpoint.as_deref())?;
            let model = bot
                .config
                .model
                .clone()
                .or(bot.remote_id.clone())
                .filter(|m| !m.trim().is_empty())
                .ok_or_else(|| Error::Other("Set this bot's model first (Configure).".into()))?;
            let mut messages = vec![];
            if let Some(i) = bot
                .config
                .instructions
                .as_deref()
                .filter(|i| !i.trim().is_empty())
            {
                messages.push(json!({"role": "system", "content": i}));
            }
            let earlier = turn.history.len().saturating_sub(HISTORY);
            for m in &turn.history[earlier..] {
                let role = match m.author {
                    Author::You => "user",
                    Author::Bot => "assistant",
                    Author::Person(_) => continue,
                };
                messages.push(json!({"role": role, "content": m.text}));
            }
            let mut names = vec![];
            if turn.files.is_empty() {
                messages.push(json!({"role": "user", "content": turn.text}));
            } else {
                let mut parts = vec![json!({"type": "text", "text": turn.text})];
                for f in &turn.files {
                    parts.push(json!({"type": "image_url", "image_url": {"url": super::responses::picture(f)?}}));
                    names.push(
                        f.file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default(),
                    );
                }
                messages.push(json!({"role": "user", "content": parts}));
            }
            let conversation = turn
                .conversation
                .clone()
                .unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string());
            let mut request = with_auth(
                Request::post_json(
                    format!("{base}/chat/completions"),
                    &json!({"model": model, "messages": messages}),
                ),
                &credential,
            );
            // OpenClaw keeps one session per conversation by this header; others ignore it.
            request = request.header("x-openclaw-session-key", format!("trek-{conversation}"));
            let r = t.send(request).await?;
            let v = r.json().unwrap_or(Value::Null);
            if !r.ok() {
                return Err(super::status_error(&r, error_text(&v)));
            }
            let content = &v["choices"][0]["message"]["content"];
            let text = match content {
                Value::String(s) => s.clone(),
                Value::Array(parts) => parts
                    .iter()
                    .filter_map(|p| p["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n"),
                _ => {
                    return Err(Error::Other(
                        "The bot answered without a message (no choices[0].message.content)."
                            .into(),
                    ));
                }
            };
            let now = crate::store::now_ms();
            let id = v["id"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string());
            Ok(Sent {
                conversation: conversation.clone(),
                messages: vec![
                    Message {
                        id: format!("{id}:in"),
                        conversation: conversation.clone(),
                        author: Author::You,
                        text: turn.text,
                        at: now,
                        attachments: names,
                    },
                    Message {
                        id,
                        conversation,
                        author: Author::Bot,
                        text,
                        at: now + 1,
                        attachments: vec![],
                    },
                ],
                cursor: None,
            })
        })
    }

    fn config(&self, _credential: Credential, bot: Bot) -> Fut<Config> {
        Box::pin(async move {
            let mut c = bot.config;
            c.name = Some(bot.name);
            if c.model.is_none() {
                c.model = bot.remote_id;
            }
            c.instructions.get_or_insert_default();
            Ok(c)
        })
    }

    fn configure(&self, _credential: Credential, bot: Bot, config: Config) -> Fut<Config> {
        Box::pin(async move {
            let mut c = bot.config;
            if config.name.is_some() {
                c.name = config.name;
            }
            if config.instructions.is_some() {
                c.instructions = config.instructions;
            }
            if config.model.is_some() {
                c.model = config.model.map(|m| m.trim().to_string());
            }
            Ok(c)
        })
    }

    fn control(&self, _credential: Credential, _bot: Bot, control: super::Control) -> Fut<()> {
        Box::pin(async move {
            match control {
                super::Control::Pause | super::Control::Resume | super::Control::TakeOver => Ok(()),
                super::Control::RunNow => Err(Error::Unsupported(
                    "A custom endpoint has no routines: make a Trek bot for a schedule.",
                )),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::http::{Method, Recorded};
    use super::*;

    fn run<T>(f: Fut<T>) -> super::super::Result<T> {
        futures::executor::block_on(f)
    }

    fn cred(token: &str) -> Credential {
        Credential {
            secret: token.into(),
            endpoint: Some("http://127.0.0.1:18789/v1/".into()),
            reply: None,
        }
    }

    #[test]
    fn its_models_are_the_bots_to_import() {
        let rec = Recorded::new().on(
            Method::Get,
            "/v1/models",
            200,
            r#"{"object":"list","data":[{"id":"openclaw/main"},{"id":"openclaw/scout"}]}"#,
        );
        let a = run(Custom::new(rec.arc()).validate(cred("gw-token"))).unwrap();
        assert_eq!(
            a.bots.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(),
            ["main", "scout"]
        );
        assert_eq!(a.bots[1].id, "openclaw/scout");
        let asked = rec.last("/models").unwrap();
        assert_eq!(asked.url, "http://127.0.0.1:18789/v1/models");
        assert!(
            asked
                .headers
                .contains(&("Authorization".into(), "Bearer gw-token".into()))
        );
        // No token, no header.
        run(Custom::new(rec.arc()).validate(cred(""))).unwrap();
        assert!(
            rec.last("/models")
                .unwrap()
                .headers
                .iter()
                .all(|(k, _)| k != "Authorization")
        );
    }

    #[test]
    fn only_https_or_this_computer() {
        assert!(base_url(Some("http://example.com/v1")).is_err());
        assert!(
            base_url(Some("https://api.meta.ai/v1/")).is_ok_and(|u| u == "https://api.meta.ai/v1")
        );
        assert!(base_url(Some("http://localhost:11434/v1")).is_ok());
        let rec = Recorded::new().on(Method::Get, "/", 200, r#"<html></html>"#);
        let c = Credential {
            secret: String::new(),
            endpoint: Some("https://example.com".into()),
            reply: None,
        };
        assert!(
            run(Custom::new(rec.arc()).validate(c))
                .unwrap_err()
                .to_string()
                .contains("base URL")
        );
    }

    #[test]
    fn a_turn_sends_the_instructions_and_conversation_so_far() {
        let rec = Recorded::new().on(
            Method::Post,
            "/chat/completions",
            200,
            r#"{"id":"cmpl_1","choices":[{"message":{"role":"assistant","content":"Hi Ana."}}]}"#,
        );
        let mut bot = Bot::new(Platform::Custom, "Main");
        bot.endpoint = Some("http://127.0.0.1:18789/v1".into());
        bot.remote_id = Some("openclaw/main".into());
        bot.config.instructions = Some("Be brief.".into());
        let earlier = |author, text: &str| Message {
            id: text.into(),
            conversation: "c".into(),
            author,
            text: text.into(),
            at: 1,
            attachments: vec![],
        };
        let turn = Turn {
            conversation: Some("c".into()),
            history: vec![
                earlier(Author::You, "I'm Ana"),
                earlier(Author::Bot, "Hello"),
            ],
            text: "Who am I?".into(),
            ..Default::default()
        };
        let sent = run(Custom::new(rec.arc()).send(cred("t"), bot, turn)).unwrap();
        let asked = rec.last("/chat/completions").unwrap();
        assert_eq!(
            asked.json().unwrap(),
            json!({"model":"openclaw/main","messages":[
                {"role":"system","content":"Be brief."},
                {"role":"user","content":"I'm Ana"},
                {"role":"assistant","content":"Hello"},
                {"role":"user","content":"Who am I?"}
            ]})
        );
        assert!(
            asked
                .headers
                .contains(&("x-openclaw-session-key".into(), "trek-c".into()))
        );
        assert_eq!(sent.messages[1].text, "Hi Ana.");
        assert_eq!(sent.messages[1].author, Author::Bot);
    }
}
