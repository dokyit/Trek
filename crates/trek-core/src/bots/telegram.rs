//! Telegram's Bot API (https://core.telegram.org/bots/api), by a bot's BotFather token.
//!
//! The token *is* the bot: with it Trek reads what people send the bot (`getUpdates`) and answers
//! as the bot (`sendMessage`, `sendDocument`), and reads and sets its name, descriptions and
//! commands. Telegram has no API to list someone's bots (BotFather has none) or to fetch a chat's
//! history, so a token imports exactly its one bot and Trek keeps the messages it has seen.
//!
//! Reading takes the bot's updates. Trek starts reading once the bot is added; a bot whose updates
//! go to a webhook, or that another program is reading, can't be read too (Telegram answers with
//! a 409, `Error::Conflict`), and then Trek stops until the user takes over (`Control::TakeOver`
//! drops the webhook; another program reading it has to be stopped where it runs).

use super::http::{Method, Request, Transport};
use super::{
    Account, Author, Bot, Can, Capabilities, Config, Credential, Error, Fut, Message, Platform,
    Poll, Provider, Remote, Sent, Turn,
};
use serde_json::{Value, json};
use std::sync::Arc;

pub const API: &str = "https://api.telegram.org";

pub const CAPABILITIES: Capabilities = Capabilities {
    list: Can::No("Telegram has no API to list your bots: a token is one bot."),
    threads: Can::Yes,
    history: Can::No("Telegram doesn't give bots a chat's history: Trek keeps what it has read."),
    attachments: Can::Yes,
    incoming: Can::Yes,
    edit_name: Can::Yes,
    edit_instructions: Can::No(
        "A Telegram bot's behaviour is its own code; Telegram stores no instructions.",
    ),
    edit_model: Can::No("Telegram bots have no model setting."),
    edit_profile: Can::Yes,
    pause: Can::Yes,
    run_now: Can::No("Telegram bots have no routines to run."),
    schedules: Can::No("Telegram has no schedules for bots."),
};

pub struct Telegram {
    transport: Arc<dyn Transport>,
    base: String,
}

impl Telegram {
    pub fn new(transport: Arc<dyn Transport>) -> Telegram {
        Telegram {
            transport,
            base: API.to_string(),
        }
    }
}

/// A Bot API call: its result, or what Telegram said went wrong.
async fn call(
    transport: Arc<dyn Transport>,
    base: String,
    token: String,
    method: &'static str,
    body: Option<Value>,
) -> super::Result<Value> {
    let url = format!("{base}/bot{token}/{method}");
    let request = match body {
        Some(b) => Request::post_json(url, &b),
        None => Request::get(url),
    };
    let r = transport.send(request).await?;
    answer(&r)
}

fn answer(r: &super::http::Response) -> super::Result<Value> {
    let v = r.json().unwrap_or(Value::Null);
    if v["ok"].as_bool() == Some(true) {
        return Ok(v["result"].clone());
    }
    let said = v["description"].as_str().map(str::to_string);
    if let Some(wait) = v["parameters"]["retry_after"].as_u64() {
        return Err(Error::Limited(wait));
    }
    Err(
        match v["error_code"]
            .as_u64()
            .map(|c| c as u16)
            .unwrap_or(r.status)
        {
            401 | 404 => Error::Credential(
                "Telegram doesn't know this token. Copy it again from @BotFather.".into(),
            ),
            409 => Error::Conflict {
                webhook: said.as_deref().is_some_and(|d| d.contains("webhook")),
            },
            _ => super::status_error(r, said),
        },
    )
}

/// A Telegram message (`Message` in the Bot API) as one of Trek's, from the bot's side: the
/// bot's own messages are the bot's; anyone else's is a person's.
fn message(m: &Value, bot_id: Option<&str>) -> Option<Message> {
    let chat = m["chat"]["id"].as_i64()?;
    let from = &m["from"];
    let mine = from["is_bot"].as_bool() == Some(true)
        && bot_id
            .is_some_and(|id| from["id"].as_i64().map(|i| i.to_string()).as_deref() == Some(id));
    let name = [from["first_name"].as_str(), from["last_name"].as_str()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    let name = match (name.trim(), from["username"].as_str()) {
        ("", Some(u)) => format!("@{u}"),
        ("", None) => m["chat"]["title"].as_str().unwrap_or("Someone").to_string(),
        (n, _) => n.to_string(),
    };
    let text = m["text"]
        .as_str()
        .or(m["caption"].as_str())
        .unwrap_or_default()
        .to_string();
    let mut attachments = vec![];
    if let Some(d) = m["document"].as_object() {
        attachments.push(
            d.get("file_name")
                .and_then(Value::as_str)
                .unwrap_or("file")
                .to_string(),
        );
    }
    if m["photo"].is_array() {
        attachments.push("photo".into());
    }
    for kind in ["voice", "audio", "video", "sticker"] {
        if m[kind].is_object() {
            attachments.push(kind.into());
        }
    }
    Some(Message {
        id: m["message_id"].as_i64()?.to_string(),
        conversation: chat.to_string(),
        author: if mine {
            Author::Bot
        } else {
            Author::Person(name)
        },
        text,
        at: m["date"].as_i64().unwrap_or_default() * 1000,
        attachments,
    })
}

/// `command - what it does` lines as Telegram's `BotCommand`s (commands are 1–32 lower-case
/// letters, digits and underscores; a leading slash is dropped).
pub fn parse_commands(text: &str) -> super::Result<Vec<Value>> {
    let mut out = vec![];
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (cmd, what) = line
            .split_once(" - ")
            .or_else(|| line.split_once('-'))
            .ok_or_else(|| {
                Error::Other(format!(
                    "“{line}” needs a description: write it as `command - what it does`."
                ))
            })?;
        let cmd = cmd.trim().trim_start_matches('/').to_lowercase();
        let what = what.trim();
        if cmd.is_empty()
            || cmd.len() > 32
            || !cmd
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            return Err(Error::Other(format!(
                "“/{cmd}” isn't a command Telegram takes: 1–32 letters, digits or _."
            )));
        }
        if what.is_empty() || what.chars().count() > 256 {
            return Err(Error::Other(format!(
                "/{cmd} needs a description of up to 256 characters."
            )));
        }
        out.push(json!({"command": cmd, "description": what}));
    }
    Ok(out)
}

fn commands_text(v: &Value) -> String {
    v.as_array()
        .map(|cmds| {
            cmds.iter()
                .filter_map(|c| {
                    Some(format!(
                        "{} - {}",
                        c["command"].as_str()?,
                        c["description"].as_str()?
                    ))
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

/// A multipart body with `chat_id` and one file as `document`.
fn document_body(chat: &str, path: &std::path::Path, bytes: &[u8]) -> (String, Vec<u8>) {
    let boundary = format!("trek{}", uuid::Uuid::new_v4().simple());
    let name: String = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into())
        .chars()
        .filter(|c| *c != '"' && *c != '\r' && *c != '\n')
        .collect();
    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"chat_id\"\r\n\r\n{chat}\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"document\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

/// Telegram's largest upload through the Bot API.
const MAX_UPLOAD: u64 = 50 << 20;

impl Provider for Telegram {
    fn platform(&self) -> Platform {
        Platform::Telegram
    }

    fn validate(&self, credential: Credential) -> Fut<Account> {
        let (t, base) = (self.transport.clone(), self.base.clone());
        Box::pin(async move {
            let token = credential.secret.trim().to_string();
            if !token.contains(':') {
                return Err(Error::Credential(
                    "A bot token looks like 123456789:AA… — copy it whole from @BotFather.".into(),
                ));
            }
            let me = call(t.clone(), base.clone(), token.clone(), "getMe", None).await?;
            let hook = call(t, base, token, "getWebhookInfo", None).await.ok();
            let username = me["username"].as_str().unwrap_or_default();
            let name = me["first_name"].as_str().unwrap_or(username).to_string();
            let webhook = hook
                .as_ref()
                .and_then(|h| h["url"].as_str())
                .is_some_and(|u| !u.is_empty());
            Ok(Account {
                name: format!("@{username}"),
                bots: vec![Remote {
                    id: me["id"].as_i64().map(|i| i.to_string()).unwrap_or_default(),
                    name,
                    detail: format!("@{username}"),
                    conversation: None,
                }],
                note: Some(if webhook {
                    "Its updates go to a webhook, so Trek can send as it and set it up, but can't read what people send it.".into()
                } else {
                    "Trek starts reading what people send it once it's added. If another program reads it, Trek says so and stops.".into()
                }),
                models: vec![],
            })
        })
    }

    fn send(&self, credential: Credential, bot: Bot, turn: Turn) -> Fut<Sent> {
        let (t, base) = (self.transport.clone(), self.base.clone());
        Box::pin(async move {
            let Turn {
                conversation,
                text,
                files,
                ..
            } = turn;
            let chat = conversation.ok_or(Error::Unsupported(
                "A Telegram bot can only answer someone who wrote to it first: pick a chat.",
            ))?;
            let token = credential.secret.trim().to_string();
            let mut sent = Sent {
                conversation: chat.clone(),
                ..Default::default()
            };
            let bot_id = bot.remote_id.clone();
            if !text.trim().is_empty() {
                // Plain text: no parse_mode, so nothing typed is read as markup.
                let r = call(
                    t.clone(),
                    base.clone(),
                    token.clone(),
                    "sendMessage",
                    Some(json!({"chat_id": chat, "text": text})),
                )
                .await?;
                sent.messages
                    .extend(message(&r, bot_id.as_deref()).map(|mut m| {
                        m.author = Author::You;
                        m
                    }));
            }
            for path in files {
                let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                if size > MAX_UPLOAD {
                    return Err(Error::Other(
                        "Telegram takes files of up to 50 MB from a bot.".into(),
                    ));
                }
                let bytes = std::fs::read(&path)
                    .map_err(|e| Error::Other(format!("Couldn't read the file: {e}")))?;
                let r = t
                    .send(Request {
                        method: Method::Post,
                        url: format!("{base}/bot{token}/sendDocument"),
                        headers: vec![],
                        body: Some(document_body(&chat, &path, &bytes)),
                    })
                    .await?;
                let v = answer(&r)?;
                sent.messages
                    .extend(message(&v, bot_id.as_deref()).map(|mut m| {
                        m.author = Author::You;
                        m
                    }));
            }
            Ok(sent)
        })
    }

    fn poll(&self, credential: Credential, bot: Bot, cursor: Option<String>) -> Fut<Poll> {
        let (t, base) = (self.transport.clone(), self.base.clone());
        Box::pin(async move {
            let offset = cursor.as_deref().and_then(|c| c.parse::<i64>().ok());
            let mut body = json!({"timeout": 0, "allowed_updates": ["message", "edited_message"]});
            if let Some(o) = offset {
                body["offset"] = json!(o);
            }
            let updates = call(
                t,
                base,
                credential.secret.trim().to_string(),
                "getUpdates",
                Some(body),
            )
            .await?;
            let mut poll = Poll {
                cursor,
                ..Default::default()
            };
            for u in updates.as_array().into_iter().flatten() {
                if let Some(id) = u["update_id"].as_i64() {
                    // Telegram forgets updates below the next offset asked for.
                    let next = id + 1;
                    if poll
                        .cursor
                        .as_deref()
                        .and_then(|c| c.parse::<i64>().ok())
                        .is_none_or(|c| c < next)
                    {
                        poll.cursor = Some(next.to_string());
                    }
                }
                let m = if u["message"].is_object() {
                    &u["message"]
                } else {
                    &u["edited_message"]
                };
                poll.messages.extend(message(m, bot.remote_id.as_deref()));
            }
            Ok(poll)
        })
    }

    fn config(&self, credential: Credential, _bot: Bot) -> Fut<Config> {
        let (t, base) = (self.transport.clone(), self.base.clone());
        Box::pin(async move {
            let token = credential.secret.trim().to_string();
            let name = call(t.clone(), base.clone(), token.clone(), "getMyName", None).await?;
            let description = call(
                t.clone(),
                base.clone(),
                token.clone(),
                "getMyDescription",
                None,
            )
            .await?;
            let short = call(
                t.clone(),
                base.clone(),
                token.clone(),
                "getMyShortDescription",
                None,
            )
            .await?;
            let commands = call(t, base, token, "getMyCommands", None).await?;
            Ok(Config {
                name: name["name"].as_str().map(str::to_string),
                description: description["description"].as_str().map(str::to_string),
                short_description: short["short_description"].as_str().map(str::to_string),
                commands: Some(commands_text(&commands)),
                ..Default::default()
            })
        })
    }

    fn configure(&self, credential: Credential, bot: Bot, config: Config) -> Fut<Config> {
        let (t, base) = (self.transport.clone(), self.base.clone());
        let this = Telegram {
            transport: t.clone(),
            base: base.clone(),
        };
        Box::pin(async move {
            let token = credential.secret.trim().to_string();
            // Checked before anything is changed, so a bad line changes nothing.
            let commands = config.commands.as_deref().map(parse_commands).transpose()?;
            if let Some(name) = &config.name {
                if name.chars().count() > 64 {
                    return Err(Error::Other(
                        "Telegram takes a name of up to 64 characters.".into(),
                    ));
                }
                call(
                    t.clone(),
                    base.clone(),
                    token.clone(),
                    "setMyName",
                    Some(json!({"name": name})),
                )
                .await?;
            }
            if let Some(d) = &config.description {
                call(
                    t.clone(),
                    base.clone(),
                    token.clone(),
                    "setMyDescription",
                    Some(json!({"description": d})),
                )
                .await?;
            }
            if let Some(d) = &config.short_description {
                call(
                    t.clone(),
                    base.clone(),
                    token.clone(),
                    "setMyShortDescription",
                    Some(json!({"short_description": d})),
                )
                .await?;
            }
            if let Some(c) = commands {
                call(
                    t,
                    base,
                    token,
                    "setMyCommands",
                    Some(json!({"commands": c})),
                )
                .await?;
            }
            this.config(credential, bot).await
        })
    }

    fn control(&self, credential: Credential, _bot: Bot, control: super::Control) -> Fut<()> {
        // Pausing is Trek's: it stops reading the bot's updates. The bot itself keeps running
        // wherever else it runs (the page says so).
        let (t, base) = (self.transport.clone(), self.base.clone());
        Box::pin(async move {
            match control {
                super::Control::Pause | super::Control::Resume => Ok(()),
                // Its updates come to Trek from now on: the webhook goes (updates waiting on it
                // stay, for Trek to read). Another program reading it can't be stopped from here.
                super::Control::TakeOver => call(
                    t,
                    base,
                    credential.secret.trim().to_string(),
                    "deleteWebhook",
                    Some(json!({"drop_pending_updates": false})),
                )
                .await
                .map(|_| ()),
                super::Control::RunNow => {
                    Err(Error::Unsupported("Telegram bots have no routines to run."))
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::http::Recorded;
    use super::*;

    use super::super::fake;

    fn cred() -> Credential {
        Credential {
            secret: fake::telegram_token(),
            endpoint: None,
        }
    }

    fn run<T>(f: Fut<T>) -> super::super::Result<T> {
        futures::executor::block_on(f)
    }

    fn turn(conversation: Option<&str>, text: &str, files: Vec<std::path::PathBuf>) -> Turn {
        Turn {
            conversation: conversation.map(str::to_string),
            text: text.into(),
            files,
            ..Default::default()
        }
    }

    fn bot() -> Bot {
        let mut b = Bot::new(Platform::Telegram, "Helper");
        b.remote_id = Some("123456789".into());
        b
    }

    #[test]
    fn a_token_imports_its_one_bot() {
        let rec = Recorded::new()
            .on(Method::Get, "/getMe", 200, r#"{"ok":true,"result":{"id":123456789,"is_bot":true,"first_name":"Trek Helper","username":"trek_helper_bot"}}"#)
            .on(Method::Get, "/getWebhookInfo", 200, r#"{"ok":true,"result":{"url":"","pending_update_count":0}}"#);
        let account = run(Telegram::new(rec.arc()).validate(cred())).unwrap();
        assert_eq!(account.name, "@trek_helper_bot");
        assert_eq!(
            account.bots,
            [Remote {
                id: "123456789".into(),
                name: "Trek Helper".into(),
                detail: "@trek_helper_bot".into(),
                conversation: None
            }]
        );
        assert!(
            rec.last("getMe")
                .unwrap()
                .url
                .ends_with(&format!("/bot{}/getMe", fake::telegram_token()))
        );
    }

    #[test]
    fn a_refused_token_says_so_without_the_token() {
        let rec = Recorded::new().on(
            Method::Get,
            "/getMe",
            401,
            r#"{"ok":false,"error_code":401,"description":"Unauthorized"}"#,
        );
        let e = run(Telegram::new(rec.arc()).validate(cred())).unwrap_err();
        assert!(matches!(e, Error::Credential(_)));
        assert!(!e.to_string().contains(&fake::secret_run()));
        let e = run(Telegram::new(rec.arc()).validate(Credential {
            secret: "nope".into(),
            endpoint: None,
        }))
        .unwrap_err();
        assert!(matches!(e, Error::Credential(_)));
    }

    #[test]
    fn a_webhook_bot_is_said_to_be_unreadable() {
        let rec = Recorded::new()
            .on(Method::Get, "/getMe", 200, r#"{"ok":true,"result":{"id":1,"is_bot":true,"first_name":"B","username":"b_bot"}}"#)
            .on(Method::Get, "/getWebhookInfo", 200, r#"{"ok":true,"result":{"url":"https://example.com/hook"}}"#)
            .on(Method::Post, "/getUpdates", 409, r#"{"ok":false,"error_code":409,"description":"Conflict: can't use getUpdates method while webhook is active"}"#);
        let account = run(Telegram::new(rec.arc()).validate(cred())).unwrap();
        assert!(account.note.unwrap().contains("webhook"));
        let e = run(Telegram::new(rec.arc()).poll(cred(), bot(), None)).unwrap_err();
        assert_eq!(e, Error::Conflict { webhook: true });
        assert!(e.to_string().contains("webhook"));
    }

    #[test]
    fn another_reader_is_a_conflict_and_taking_over_drops_the_webhook() {
        let rec = Recorded::new()
            .on(Method::Post, "/getUpdates", 409, r#"{"ok":false,"error_code":409,"description":"Conflict: terminated by other getUpdates request; make sure that only one bot instance is running"}"#)
            .on(Method::Post, "/deleteWebhook", 200, r#"{"ok":true,"result":true}"#);
        let e = run(Telegram::new(rec.arc()).poll(cred(), bot(), None)).unwrap_err();
        assert_eq!(e, Error::Conflict { webhook: false });
        assert!(e.to_string().starts_with("Another program"));
        run(Telegram::new(rec.arc()).control(cred(), bot(), super::super::Control::TakeOver))
            .unwrap();
        assert_eq!(
            rec.last("deleteWebhook").unwrap().json().unwrap(),
            json!({"drop_pending_updates": false})
        );
    }

    #[test]
    fn updates_become_messages_and_move_the_offset_on() {
        let rec = Recorded::new().on(
            Method::Post,
            "/getUpdates",
            200,
            r#"{"ok":true,"result":[
                {"update_id":41,"message":{"message_id":5,"from":{"id":77,"is_bot":false,"first_name":"Ana","last_name":"Lima"},"chat":{"id":77,"type":"private"},"date":1700000000,"text":"hello"}},
                {"update_id":42,"message":{"message_id":6,"from":{"id":78,"is_bot":false,"username":"bo"},"chat":{"id":-100,"type":"group","title":"Team"},"date":1700000100,"caption":"see this","document":{"file_name":"plan.pdf"}}}
            ]}"#,
        );
        let poll = run(Telegram::new(rec.arc()).poll(cred(), bot(), Some("40".into()))).unwrap();
        assert_eq!(poll.cursor.as_deref(), Some("43"));
        assert_eq!(poll.messages.len(), 2);
        assert_eq!(poll.messages[0].author, Author::Person("Ana Lima".into()));
        assert_eq!(poll.messages[0].conversation, "77");
        assert_eq!(poll.messages[0].at, 1_700_000_000_000);
        assert_eq!(poll.messages[1].author, Author::Person("@bo".into()));
        assert_eq!(poll.messages[1].text, "see this");
        assert_eq!(poll.messages[1].attachments, ["plan.pdf"]);
        assert_eq!(
            rec.last("getUpdates").unwrap().json().unwrap()["offset"],
            40
        );
    }

    #[test]
    fn a_reply_goes_as_plain_text_to_the_chat() {
        let rec = Recorded::new().on(
            Method::Post,
            "/sendMessage",
            200,
            r#"{"ok":true,"result":{"message_id":9,"from":{"id":123456789,"is_bot":true,"first_name":"Trek Helper"},"chat":{"id":77,"type":"private"},"date":1700000200,"text":"*hi*"}}"#,
        );
        let sent =
            run(Telegram::new(rec.arc()).send(cred(), bot(), turn(Some("77"), "*hi*", vec![])))
                .unwrap();
        let asked = rec.last("sendMessage").unwrap().json().unwrap();
        assert_eq!(asked, json!({"chat_id": "77", "text": "*hi*"}));
        assert_eq!(sent.messages[0].author, Author::You);
        assert_eq!(sent.messages[0].id, "9");
        // Nobody to answer: a bot can't start a chat.
        assert!(matches!(
            run(Telegram::new(rec.arc()).send(cred(), bot(), turn(None, "x", vec![]))),
            Err(Error::Unsupported(_))
        ));
    }

    #[test]
    fn a_file_goes_as_a_document() {
        let dir = std::env::temp_dir().join(format!("trek-tg-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("notes.txt");
        std::fs::write(&file, b"contents").unwrap();
        let rec = Recorded::new().on(
            Method::Post,
            "/sendDocument",
            200,
            r#"{"ok":true,"result":{"message_id":10,"from":{"id":123456789,"is_bot":true},"chat":{"id":77},"date":1,"document":{"file_name":"notes.txt"}}}"#,
        );
        let sent =
            run(Telegram::new(rec.arc()).send(cred(), bot(), turn(Some("77"), "", vec![file])))
                .unwrap();
        assert_eq!(sent.messages[0].attachments, ["notes.txt"]);
        let (kind, body) = rec.last("sendDocument").unwrap().body.unwrap();
        assert!(kind.starts_with("multipart/form-data; boundary="));
        let body = String::from_utf8_lossy(&body);
        assert!(
            body.contains("name=\"chat_id\"\r\n\r\n77")
                && body.contains("filename=\"notes.txt\"")
                && body.contains("contents")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn its_profile_is_read_and_set() {
        let rec = Recorded::new()
            .on(
                Method::Get,
                "/getMyName",
                200,
                r#"{"ok":true,"result":{"name":"Helper"}}"#,
            )
            .on(
                Method::Get,
                "/getMyDescription",
                200,
                r#"{"ok":true,"result":{"description":"I help."}}"#,
            )
            .on(
                Method::Get,
                "/getMyShortDescription",
                200,
                r#"{"ok":true,"result":{"short_description":"Helps"}}"#,
            )
            .on(
                Method::Get,
                "/getMyCommands",
                200,
                r#"{"ok":true,"result":[{"command":"start","description":"Begin"}]}"#,
            )
            .on(
                Method::Post,
                "/setMyName",
                200,
                r#"{"ok":true,"result":true}"#,
            )
            .on(
                Method::Post,
                "/setMyCommands",
                200,
                r#"{"ok":true,"result":true}"#,
            );
        let tg = Telegram::new(rec.arc());
        let c = run(tg.config(cred(), bot())).unwrap();
        assert_eq!(c.name.as_deref(), Some("Helper"));
        assert_eq!(c.commands.as_deref(), Some("start - Begin"));
        let change = Config {
            name: Some("Helper 2".into()),
            commands: Some("/start - Begin\nhelp - What I do".into()),
            ..Default::default()
        };
        run(tg.configure(cred(), bot(), change)).unwrap();
        assert_eq!(
            rec.last("setMyName").unwrap().json().unwrap(),
            json!({"name": "Helper 2"})
        );
        assert_eq!(
            rec.last("setMyCommands").unwrap().json().unwrap()["commands"],
            json!([{"command":"start","description":"Begin"},{"command":"help","description":"What I do"}])
        );
        assert!(rec.last("setMyDescription").is_none());
    }

    #[test]
    fn a_bad_command_line_changes_nothing() {
        let rec = Recorded::new().on(
            Method::Post,
            "/setMyName",
            200,
            r#"{"ok":true,"result":true}"#,
        );
        let change = Config {
            name: Some("X".into()),
            commands: Some("Bad Command - x".into()),
            ..Default::default()
        };
        assert!(run(Telegram::new(rec.arc()).configure(cred(), bot(), change)).is_err());
        assert!(rec.requests().is_empty());
    }

    #[test]
    fn a_rate_limit_says_how_long_to_wait() {
        let rec = Recorded::new().on(Method::Post, "/getUpdates", 429, r#"{"ok":false,"error_code":429,"description":"Too Many Requests: retry after 12","parameters":{"retry_after":12}}"#);
        assert_eq!(
            run(Telegram::new(rec.arc()).poll(cred(), bot(), None)).unwrap_err(),
            Error::Limited(12)
        );
    }
}
