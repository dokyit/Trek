//! Bots on a Responses API: OpenAI's (https://platform.openai.com/docs/api-reference/responses)
//! and xAI's, which takes the same shape at https://api.x.ai/v1
//! (https://docs.x.ai/developers/rest-api-reference/inference/responses).
//!
//! Neither platform has bots to list: OpenAI's Assistants API shut down on 2026-08-26, and xAI's
//! Grok Bots have no API. A bot here is a model and instructions the user sets in Trek, on their
//! own API key; the platform keeps each conversation (`store: true`) and Trek carries it on with
//! `previous_response_id`. Validating the key lists the models it can use.

use super::http::{Request, Transport};
use super::{
    Account, Author, Bot, Can, Capabilities, Config, Credential, Error, Fut, Message, Platform,
    Provider, Sent, Turn,
};
use serde_json::{Value, json};
use std::sync::Arc;

pub const OPENAI: &str = "https://api.openai.com/v1";
pub const XAI: &str = "https://api.x.ai/v1";

pub const CAPABILITIES: Capabilities = Capabilities {
    list: Can::No("This API has no bots to import: make one here with a model and instructions."),
    threads: Can::Yes,
    history: Can::No(
        "The API keeps a conversation to carry on, not to read back: Trek keeps what was said.",
    ),
    attachments: Can::Yes,
    incoming: Can::No("An API bot answers only what it's sent."),
    edit_name: Can::Yes,
    edit_instructions: Can::Yes,
    edit_model: Can::Yes,
    edit_profile: Can::No("API bots have no public profile."),
    pause: Can::Yes,
    run_now: Can::No("API bots have no routines: make a Trek bot on this model for a schedule."),
    schedules: Can::No("API bots have no schedules: make a Trek bot on this model for a schedule."),
};

/// Pictures go in as data URLs; nothing larger is sent.
const MAX_PICTURE: u64 = 20 << 20;

pub struct Responses {
    transport: Arc<dyn Transport>,
    base: &'static str,
    platform: Platform,
    /// The model a new bot starts on.
    pub default_model: &'static str,
}

impl Responses {
    pub fn openai(transport: Arc<dyn Transport>) -> Responses {
        Responses {
            transport,
            base: OPENAI,
            platform: Platform::Openai,
            default_model: "gpt-5.5",
        }
    }

    pub fn xai(transport: Arc<dyn Transport>) -> Responses {
        Responses {
            transport,
            base: XAI,
            platform: Platform::Xai,
            default_model: "grok-4.7",
        }
    }
}

/// The text of a response's output messages.
fn output_text(v: &Value) -> String {
    let mut out = vec![];
    for item in v["output"].as_array().into_iter().flatten() {
        if item["type"] != "message" {
            continue;
        }
        for part in item["content"].as_array().into_iter().flatten() {
            if part["type"] == "output_text"
                && let Some(t) = part["text"].as_str()
            {
                out.push(t.to_string());
            }
        }
    }
    out.join("\n\n")
}

fn error_text(v: &Value) -> Option<String> {
    v["error"]["message"]
        .as_str()
        .or(v["error"].as_str())
        .map(str::to_string)
}

/// A picture as a data URL, or why it can't go.
pub(crate) fn picture(path: &std::path::Path) -> super::Result<String> {
    let kind = match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        _ => {
            return Err(Error::Unsupported(
                "This bot takes pictures (PNG, JPEG, GIF, WebP); other files aren't sent.",
            ));
        }
    };
    if std::fs::metadata(path).map(|m| m.len()).unwrap_or(0) > MAX_PICTURE {
        return Err(Error::Other("That picture is over 20 MB.".into()));
    }
    let bytes =
        std::fs::read(path).map_err(|e| Error::Other(format!("Couldn't read the picture: {e}")))?;
    use base64::Engine as _;
    Ok(format!(
        "data:{kind};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

impl Provider for Responses {
    fn platform(&self) -> Platform {
        self.platform
    }

    fn validate(&self, credential: Credential) -> Fut<Account> {
        let (t, base, platform) = (self.transport.clone(), self.base, self.platform);
        Box::pin(async move {
            let r = t
                .send(Request::get(format!("{base}/models")).bearer(credential.secret.trim()))
                .await?;
            let v = r.json().unwrap_or(Value::Null);
            if !r.ok() {
                return Err(super::status_error(&r, error_text(&v)));
            }
            let mut models: Vec<String> = v["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|m| m["id"].as_str().map(str::to_string))
                .collect();
            models.sort();
            Ok(Account {
                name: format!("{} API key", platform.label()),
                bots: vec![],
                note: Some(format!(
                    "The key works ({} models). {} has no bots to import: make one with a model and instructions.",
                    models.len(),
                    platform.label()
                )),
                models,
            })
        })
    }

    fn send(&self, credential: Credential, bot: Bot, turn: Turn) -> Fut<Sent> {
        let (t, base, default) = (self.transport.clone(), self.base, self.default_model);
        Box::pin(async move {
            let model = bot
                .config
                .model
                .clone()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(default.into());
            let mut content = vec![json!({"type": "input_text", "text": turn.text})];
            let mut names = vec![];
            for f in &turn.files {
                content.push(json!({"type": "input_image", "image_url": picture(f)?}));
                names.push(
                    f.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default(),
                );
            }
            let mut body = json!({
                "model": model,
                "input": [{"role": "user", "content": content}],
                "store": true,
            });
            // Instructions go with every turn: `previous_response_id` doesn't carry them on.
            if let Some(i) = bot
                .config
                .instructions
                .as_deref()
                .filter(|i| !i.trim().is_empty())
            {
                body["instructions"] = json!(i);
            }
            if let Some(prev) = &turn.cursor {
                body["previous_response_id"] = json!(prev);
            }
            let r = t
                .send(
                    Request::post_json(format!("{base}/responses"), &body)
                        .bearer(credential.secret.trim()),
                )
                .await?;
            let v = r.json().unwrap_or(Value::Null);
            if !r.ok() {
                return Err(super::status_error(&r, error_text(&v)));
            }
            let conversation = turn
                .conversation
                .unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string());
            let now = crate::store::now_ms();
            let id = v["id"].as_str().unwrap_or_default().to_string();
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
                        id: id.clone(),
                        conversation,
                        author: Author::Bot,
                        text: output_text(&v),
                        at: v["created_at"]
                            .as_i64()
                            .map(|s| s * 1000)
                            .unwrap_or(now)
                            .max(now),
                        attachments: vec![],
                    },
                ],
                cursor: (!id.is_empty()).then_some(id),
            })
        })
    }

    fn config(&self, _credential: Credential, bot: Bot) -> Fut<Config> {
        // The bot is Trek's record; the platform holds nothing to read back.
        let default = self.default_model;
        Box::pin(async move {
            let mut c = bot.config;
            c.name = Some(bot.name);
            c.model.get_or_insert(default.into());
            c.instructions.get_or_insert_default();
            Ok(c)
        })
    }

    fn configure(&self, credential: Credential, bot: Bot, config: Config) -> Fut<Config> {
        let (t, base) = (self.transport.clone(), self.base);
        Box::pin(async move {
            // A model the key can't use is said now rather than at the next message.
            if let Some(model) = config.model.as_deref().filter(|m| !m.trim().is_empty()) {
                let r = t
                    .send(
                        Request::get(format!("{base}/models/{}", model.trim()))
                            .bearer(credential.secret.trim()),
                    )
                    .await?;
                if !r.ok() {
                    let v = r.json().unwrap_or(Value::Null);
                    return Err(match r.status {
                        404 => Error::Other(format!(
                            "This key has no model called “{}”.",
                            model.trim()
                        )),
                        _ => super::status_error(&r, error_text(&v)),
                    });
                }
            }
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
                // Trek's: a paused API bot isn't sent to.
                super::Control::Pause | super::Control::Resume | super::Control::TakeOver => {
                    Ok(())
                }
                super::Control::RunNow => Err(Error::Unsupported(
                    "API bots have no routines: make a Trek bot on this model for a schedule.",
                )),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::http::{Method, Recorded};
    use super::*;

    fn cred() -> Credential {
        Credential {
            secret: super::super::fake::openai_key(),
            endpoint: None,
        }
    }

    fn run<T>(f: Fut<T>) -> super::super::Result<T> {
        futures::executor::block_on(f)
    }

    fn bot(platform: Platform) -> Bot {
        let mut b = Bot::new(platform, "Writer");
        b.config.instructions = Some("Write short.".into());
        b
    }

    #[test]
    fn a_working_key_lists_its_models_and_nothing_to_import() {
        let rec = Recorded::new().on(
            Method::Get,
            "/v1/models",
            200,
            r#"{"object":"list","data":[{"id":"gpt-5.5"},{"id":"gpt-5-mini"}]}"#,
        );
        let a = run(Responses::openai(rec.arc()).validate(cred())).unwrap();
        assert!(a.bots.is_empty());
        assert!(a.note.unwrap().contains("2 models"));
        let asked = rec.last("/models").unwrap();
        assert_eq!(asked.url, "https://api.openai.com/v1/models");
        assert!(asked.headers.contains(&(
            "Authorization".into(),
            format!("Bearer {}", super::super::fake::openai_key())
        )));
    }

    #[test]
    fn a_refused_key_says_what_the_platform_said() {
        let rec = Recorded::new().on(Method::Get, "/v1/models", 401, r#"{"error":{"message":"Incorrect API key provided: sk-proj-****test.","type":"invalid_request_error"}}"#);
        let e = run(Responses::xai(rec.arc()).validate(cred())).unwrap_err();
        assert!(matches!(e, Error::Credential(ref s) if s.contains("Incorrect API key")));
        assert_eq!(
            rec.last("/models").unwrap().url,
            "https://api.x.ai/v1/models"
        );
    }

    #[test]
    fn a_turn_carries_on_the_conversation_with_the_instructions() {
        let rec = Recorded::new().on(
            Method::Post,
            "/v1/responses",
            200,
            r#"{"id":"resp_2","created_at":1700000000,"output":[{"type":"reasoning"},{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Done."}]}]}"#,
        );
        let turn = Turn {
            conversation: Some("c1".into()),
            cursor: Some("resp_1".into()),
            text: "Again".into(),
            ..Default::default()
        };
        let sent = run(Responses::xai(rec.arc()).send(cred(), bot(Platform::Xai), turn)).unwrap();
        let body = rec.last("/responses").unwrap().json().unwrap();
        assert_eq!(body["model"], "grok-4.7");
        assert_eq!(body["instructions"], "Write short.");
        assert_eq!(body["previous_response_id"], "resp_1");
        assert_eq!(body["store"], true);
        assert_eq!(
            body["input"][0]["content"][0],
            json!({"type":"input_text","text":"Again"})
        );
        assert_eq!(sent.cursor.as_deref(), Some("resp_2"));
        assert_eq!(sent.conversation, "c1");
        assert_eq!(sent.messages[1].author, Author::Bot);
        assert_eq!(sent.messages[1].text, "Done.");
    }

    #[test]
    fn a_file_that_isnt_a_picture_isnt_sent() {
        let rec = Recorded::new();
        let turn = Turn {
            text: "see".into(),
            files: vec!["/tmp/report.pdf".into()],
            ..Default::default()
        };
        assert!(matches!(
            run(Responses::openai(rec.arc()).send(cred(), bot(Platform::Openai), turn)),
            Err(Error::Unsupported(_))
        ));
        assert!(rec.requests().is_empty());
    }

    #[test]
    fn a_model_the_key_lacks_is_said_before_its_saved() {
        let rec = Recorded::new().on(
            Method::Get,
            "/v1/models/gpt-9",
            404,
            r#"{"error":{"message":"The model does not exist"}}"#,
        );
        let change = Config {
            model: Some("gpt-9".into()),
            ..Default::default()
        };
        let e = run(Responses::openai(rec.arc()).configure(cred(), bot(Platform::Openai), change))
            .unwrap_err();
        assert!(e.to_string().contains("no model called “gpt-9”"));
        let rec = Recorded::new().on(
            Method::Get,
            "/v1/models/gpt-5-mini",
            200,
            r#"{"id":"gpt-5-mini"}"#,
        );
        let change = Config {
            model: Some(" gpt-5-mini ".into()),
            instructions: Some("Be kind.".into()),
            ..Default::default()
        };
        let c = run(Responses::openai(rec.arc()).configure(cred(), bot(Platform::Openai), change))
            .unwrap();
        assert_eq!(
            (c.model.as_deref(), c.instructions.as_deref()),
            (Some("gpt-5-mini"), Some("Be kind."))
        );
    }
}
