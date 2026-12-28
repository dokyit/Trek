//! Telegram as a chat app people reach a Trek bot through (`gateway::Chat`): a long poll for
//! what they send and the buttons they press, answers in Telegram's own formatting cut to fit,
//! the bot shown as writing, and files both ways.

use super::{Telegram, answer, call};
use crate::bots::gateway::{self, Chat, Event, FileKind, FileRef, Pressed, Said, Say};
use crate::bots::http::{Method, Request, Transport};
use crate::bots::{Bot, Credential, Error, Fut, Poll};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;

/// The most Telegram takes in one message, in UTF-16 units.
const MAX_TEXT: usize = 4096;
/// The most it takes under a file.
const MAX_CAPTION: usize = 1024;
/// The largest picture sent as a photo; above it, it goes as a file.
const MAX_PHOTO: u64 = 10 << 20;
/// The largest file a bot may send.
const MAX_UPLOAD: u64 = 50 << 20;

/// The link that opens the bot in Telegram and, on Start, sends it `code`.
pub fn pair_link(username: &str, code: &str) -> String {
    format!(
        "https://t.me/{}?start={code}",
        username.trim_start_matches('@')
    )
}

/// Who wrote, by name: their names, else their handle.
fn who(from: &Value) -> String {
    let name = [from["first_name"].as_str(), from["last_name"].as_str()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    match (name.trim(), from["username"].as_str()) {
        ("", Some(u)) => format!("@{u}"),
        ("", None) => "Someone".into(),
        (n, _) => n.to_string(),
    }
}

/// The files that came with a message.
fn files(m: &Value) -> Vec<FileRef> {
    let mut out = vec![];
    let id = m["message_id"].as_i64().unwrap_or_default();
    // A photo comes in several sizes: the largest a bot can fetch.
    if let Some(sizes) = m["photo"].as_array()
        && let Some(best) = sizes
            .iter()
            .rev()
            .find(|s| s["file_size"].as_u64().unwrap_or(0) <= gateway::MAX_FETCH)
            .or(sizes.last())
        && let Some(file) = best["file_id"].as_str()
    {
        out.push(FileRef {
            id: file.to_string(),
            name: format!("photo-{id}.jpg"),
            size: best["file_size"].as_u64().unwrap_or(0),
            kind: FileKind::Image,
        });
    }
    for (key, fallback, kind) in [
        ("document", "file", FileKind::File),
        ("audio", "audio.mp3", FileKind::File),
        ("video", "video.mp4", FileKind::File),
        ("voice", "voice.ogg", FileKind::Voice),
        ("video_note", "video.mp4", FileKind::Voice),
    ] {
        let f = &m[key];
        let Some(file) = f["file_id"].as_str() else {
            continue;
        };
        let image = f["mime_type"]
            .as_str()
            .is_some_and(|t| t.starts_with("image/"));
        out.push(FileRef {
            id: file.to_string(),
            name: f["file_name"].as_str().unwrap_or(fallback).to_string(),
            size: f["file_size"].as_u64().unwrap_or(0),
            kind: if image { FileKind::Image } else { kind },
        });
    }
    out
}

/// One update as something the gateway acts on: a person's new message, or a button's press.
/// The bot's own messages, other bots', and edits are none.
pub(super) fn event(u: &Value, bot: &Bot) -> Option<Event> {
    let q = &u["callback_query"];
    if q.is_object() {
        return Some(Event::Pressed(Pressed {
            chat: q["message"]["chat"]["id"].as_i64()?.to_string(),
            user: q["from"]["id"].as_i64()?.to_string(),
            press: q["id"].as_str()?.to_string(),
            data: q["data"].as_str().unwrap_or_default().to_string(),
            message: q["message"]["message_id"].as_i64()?.to_string(),
        }));
    }
    let m = &u["message"];
    let from = &m["from"];
    if !m.is_object() || from["is_bot"].as_bool() == Some(true) {
        return None;
    }
    let user = from["id"].as_i64()?.to_string();
    let chat = m["chat"]["id"].as_i64()?.to_string();
    let private = m["chat"]["type"].as_str() == Some("private");
    let raw = m["text"]
        .as_str()
        .or(m["caption"].as_str())
        .or(m["sticker"]["emoji"].as_str())
        .unwrap_or_default();
    // The bot's @name, as its record keeps it ("@trek_helper_bot").
    let me = bot.detail.trim().to_ascii_lowercase();
    let lower = raw.to_ascii_lowercase();
    let mentioned = me.len() > 1 && lower.contains(&me);
    let replied = bot.remote_id.as_deref().is_some_and(|id| {
        m["reply_to_message"]["from"]["id"]
            .as_i64()
            .map(|i| i.to_string())
            .as_deref()
            == Some(id)
    });
    // A command in a group is the bot's unless it names another bot.
    let command = raw.starts_with('/')
        && raw
            .split_whitespace()
            .next()
            .and_then(|word| word.split_once('@'))
            .is_none_or(|(_, name)| me.trim_start_matches('@') == name.to_ascii_lowercase());
    let text = match lower
        .find(&me)
        .filter(|_| mentioned && !raw.starts_with('/'))
    {
        // Lower-casing ASCII keeps every byte where it was.
        Some(at) => format!("{}{}", &raw[..at], &raw[at + me.len()..]),
        None => raw.to_string(),
    };
    Some(Event::Said(Said {
        chat,
        message: m["message_id"].as_i64()?.to_string(),
        user,
        name: who(from),
        handle: from["username"].as_str().map(str::to_string),
        text: text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .trim()
            .to_string(),
        private,
        addressed: private || mentioned || replied || command,
        files: files(m),
        at: crate::types::ms_of_secs(m["date"].as_i64().unwrap_or_default()),
    }))
}

/// A multipart body: `chat_id`, a `caption` when there is one, and one file as `field`.
fn file_body(
    field: &str,
    chat: &str,
    name: &str,
    bytes: &[u8],
    caption: &str,
) -> (String, Vec<u8>) {
    let boundary = format!("trek{}", uuid::Uuid::new_v4().simple());
    let name: String = name
        .chars()
        .filter(|c| !matches!(c, '"' | '\r' | '\n'))
        .collect();
    let mut body = Vec::new();
    let mut text = |key: &str, value: &str| {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{key}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    };
    text("chat_id", chat);
    if !caption.is_empty() {
        text("caption", caption);
    }
    body.extend_from_slice(
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

/// `rows` of buttons as Telegram's inline keyboard.
fn keyboard(rows: &[Vec<(String, String)>]) -> Value {
    json!({"inline_keyboard": rows.iter().map(|row| {
        row.iter()
            .map(|(label, data)| json!({"text": label, "callback_data": data}))
            .collect::<Vec<_>>()
    }).collect::<Vec<_>>()})
}

/// `s` cut to `most` UTF-16 units, with an ellipsis when something went.
fn clip_units(s: &str, most: usize) -> String {
    if gateway::units(s) <= most {
        return s.to_string();
    }
    let mut out = String::new();
    for c in s.chars() {
        if gateway::units(&out) + c.len_utf16() + 1 > most {
            break;
        }
        out.push(c);
    }
    out.push('…');
    out
}

/// What came in since `cursor`, waiting up to `wait` seconds: the messages to keep, the events
/// to act on, and where to read from next.
pub(super) async fn updates(
    transport: Arc<dyn Transport>,
    base: String,
    credential: Credential,
    bot: Bot,
    cursor: Option<String>,
    wait: u64,
) -> crate::bots::Result<Poll> {
    let offset = cursor.as_deref().and_then(|c| c.parse::<i64>().ok());
    let mut body = json!({
        "timeout": wait,
        "allowed_updates": ["message", "edited_message", "callback_query"],
    });
    if let Some(o) = offset {
        body["offset"] = json!(o);
    }
    let updates = call(
        transport,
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
        poll.messages
            .extend(super::message(m, bot.remote_id.as_deref()));
        poll.events.extend(event(u, &bot));
    }
    Ok(poll)
}

/// One message's body: `text` as HTML when it's an agent's Markdown, else as it is.
fn text_body(chat: &str, text: &str, markdown: bool) -> Value {
    let mut body = json!({
        "chat_id": chat,
        "text": if markdown { gateway::html(text) } else { text.to_string() },
        "link_preview_options": {"is_disabled": true},
    });
    if markdown {
        body["parse_mode"] = json!("HTML");
    }
    body
}

/// Whether Telegram refused a message for how it's written (its formatting, or its length once
/// formatted), not for where it goes: the same words go again as plain text.
fn refused_as_written(e: &Error) -> bool {
    matches!(e, Error::Other(why) if why.contains("parse entities") || why.contains("too long"))
}

impl Chat for Telegram {
    fn read(
        &self,
        credential: Credential,
        bot: Bot,
        cursor: Option<String>,
        wait: u64,
    ) -> Fut<Poll> {
        Box::pin(updates(
            self.transport.clone(),
            self.base.clone(),
            credential,
            bot,
            cursor,
            wait,
        ))
    }

    fn say(&self, credential: Credential, chat: String, say: Say) -> Fut<Vec<String>> {
        let (t, base) = (self.transport.clone(), self.base.clone());
        Box::pin(async move {
            let token = credential.secret.trim().to_string();
            let pieces =
                gateway::chunks(&say.text, if say.markdown { gateway::CHUNK } else { 4000 });
            let n = pieces.len();
            let mut ids = vec![];
            for (i, piece) in pieces.into_iter().enumerate() {
                let dress = |mut body: Value| {
                    if say.quiet {
                        body["disable_notification"] = json!(true);
                    }
                    if i == 0
                        && let Some(m) = say.reply_to.as_deref().and_then(|m| m.parse::<i64>().ok())
                    {
                        body["reply_parameters"] =
                            json!({"message_id": m, "allow_sending_without_reply": true});
                    }
                    if i + 1 == n && !say.buttons.is_empty() {
                        body["reply_markup"] = keyboard(&say.buttons);
                    }
                    body
                };
                let first = call(
                    t.clone(),
                    base.clone(),
                    token.clone(),
                    "sendMessage",
                    Some(dress(text_body(&chat, &piece, say.markdown))),
                )
                .await;
                let sent = match first {
                    Err(e) if say.markdown && refused_as_written(&e) => {
                        call(
                            t.clone(),
                            base.clone(),
                            token.clone(),
                            "sendMessage",
                            Some(dress(text_body(
                                &chat,
                                &clip_units(&piece, MAX_TEXT),
                                false,
                            ))),
                        )
                        .await?
                    }
                    other => other?,
                };
                ids.extend(sent["message_id"].as_i64().map(|m| m.to_string()));
            }
            Ok(ids)
        })
    }

    fn edit(&self, credential: Credential, chat: String, message: String, say: Say) -> Fut<()> {
        let (t, base) = (self.transport.clone(), self.base.clone());
        Box::pin(async move {
            let token = credential.secret.trim().to_string();
            let text = clip_units(
                &say.text,
                if say.markdown {
                    gateway::CHUNK
                } else {
                    MAX_TEXT
                },
            );
            let dress = |mut body: Value| {
                body["message_id"] = json!(message.parse::<i64>().unwrap_or_default());
                // No buttons given: the ones it had go.
                body["reply_markup"] = keyboard(&say.buttons);
                body
            };
            let first = call(
                t.clone(),
                base.clone(),
                token.clone(),
                "editMessageText",
                Some(dress(text_body(&chat, &text, say.markdown))),
            )
            .await;
            let done = match first {
                Err(e) if say.markdown && refused_as_written(&e) => {
                    call(
                        t,
                        base,
                        token,
                        "editMessageText",
                        Some(dress(text_body(&chat, &text, false))),
                    )
                    .await
                }
                other => other,
            };
            match done {
                // Saying the same thing again changes nothing, which is what was wanted.
                Err(Error::Other(why)) if why.contains("not modified") => Ok(()),
                other => other.map(|_| ()),
            }
        })
    }

    fn unsay(&self, credential: Credential, chat: String, message: String) -> Fut<()> {
        let (t, base) = (self.transport.clone(), self.base.clone());
        Box::pin(async move {
            call(
                t,
                base,
                credential.secret.trim().to_string(),
                "deleteMessage",
                Some(json!({
                    "chat_id": chat,
                    "message_id": message.parse::<i64>().unwrap_or_default(),
                })),
            )
            .await
            .map(|_| ())
        })
    }

    fn typing(&self, credential: Credential, chat: String) -> Fut<()> {
        let (t, base) = (self.transport.clone(), self.base.clone());
        Box::pin(async move {
            call(
                t,
                base,
                credential.secret.trim().to_string(),
                "sendChatAction",
                Some(json!({"chat_id": chat, "action": "typing"})),
            )
            .await
            .map(|_| ())
        })
    }

    fn pressed(&self, credential: Credential, press: String, text: Option<String>) -> Fut<()> {
        let (t, base) = (self.transport.clone(), self.base.clone());
        Box::pin(async move {
            let mut body = json!({"callback_query_id": press});
            if let Some(text) = text {
                body["text"] = json!(clip_units(&text, 200));
            }
            call(
                t,
                base,
                credential.secret.trim().to_string(),
                "answerCallbackQuery",
                Some(body),
            )
            .await
            .map(|_| ())
        })
    }

    fn fetch(&self, credential: Credential, file: FileRef) -> Fut<Vec<u8>> {
        let (t, base) = (self.transport.clone(), self.base.clone());
        Box::pin(async move {
            if file.size > gateway::MAX_FETCH {
                return Err(Error::Other(gateway::words::too_large(&file.name).into()));
            }
            let token = credential.secret.trim().to_string();
            let info = call(
                t.clone(),
                base.clone(),
                token.clone(),
                "getFile",
                Some(json!({"file_id": file.id})),
            )
            .await
            .map_err(|e| match e {
                Error::Other(why) if why.contains("too big") => {
                    Error::Other(gateway::words::too_large(&file.name).into())
                }
                e => e,
            })?;
            let path = info["file_path"]
                .as_str()
                .filter(|p| !p.contains(".."))
                .ok_or_else(|| Error::Other(gateway::words::fetch_failed(&file.name).into()))?;
            let r = t
                .send(Request::get(format!("{base}/file/bot{token}/{path}")))
                .await?;
            if !r.ok() {
                return Err(Error::Other(
                    gateway::words::fetch_failed(&file.name).into(),
                ));
            }
            Ok(r.body)
        })
    }

    fn send_file(
        &self,
        credential: Credential,
        chat: String,
        path: PathBuf,
        caption: String,
    ) -> Fut<String> {
        let (t, base) = (self.transport.clone(), self.base.clone());
        Box::pin(async move {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "file".into());
            let size = std::fs::metadata(&path)
                .map_err(|_| Error::Other(format!("{name} isn't there to send.").into()))?
                .len();
            if size > MAX_UPLOAD {
                return Err(Error::Other(
                    format!("{name} is over 50 MB, the most Telegram takes from a bot.").into(),
                ));
            }
            let bytes = std::fs::read(&path)
                .map_err(|e| Error::Other(format!("Couldn't read {name}: {e}").into()))?;
            let ext = path
                .extension()
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let photo = matches!(ext.as_str(), "png" | "jpg" | "jpeg") && size <= MAX_PHOTO;
            let (method, field) = match photo {
                true => ("sendPhoto", "photo"),
                false => ("sendDocument", "document"),
            };
            let token = credential.secret.trim().to_string();
            let r = t
                .send(Request {
                    method: Method::Post,
                    url: format!("{base}/bot{token}/{method}"),
                    headers: vec![],
                    body: Some(file_body(
                        field,
                        &chat,
                        &name,
                        &bytes,
                        &clip_units(&caption, MAX_CAPTION),
                    )),
                })
                .await?;
            let v = answer(&r)?;
            Ok(v["message_id"]
                .as_i64()
                .map(|m| m.to_string())
                .unwrap_or_default())
        })
    }

    fn commands(&self, credential: Credential, commands: Vec<(String, String)>) -> Fut<()> {
        let (t, base) = (self.transport.clone(), self.base.clone());
        Box::pin(async move {
            let commands: Vec<Value> = commands
                .into_iter()
                .map(|(c, d)| json!({"command": c, "description": d}))
                .collect();
            call(
                t,
                base,
                credential.secret.trim().to_string(),
                "setMyCommands",
                Some(json!({"commands": commands})),
            )
            .await
            .map(|_| ())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bots::fake;
    use crate::bots::{Author, Platform};

    const ANA: i64 = 77;

    fn cred() -> Credential {
        Credential {
            secret: fake::telegram_token(),
            endpoint: None,
            reply: None,
        }
    }

    fn bot() -> Bot {
        let mut b = Bot::new(Platform::Telegram, "Trek Helper");
        b.remote_id = Some(fake::BOT_ID.to_string());
        b.detail = "@trek_helper_bot".into();
        b
    }

    fn run<T>(f: Fut<T>) -> crate::bots::Result<T> {
        futures::executor::block_on(f)
    }

    fn tg() -> (fake::Telegram, Telegram) {
        let fake = fake::Telegram::default();
        let tg = Telegram::new(fake.arc());
        (fake, tg)
    }

    #[test]
    fn a_persons_message_is_kept_and_acted_on_once() {
        let (fake, tg) = tg();
        fake.says(ANA, "Ana Lima", "fix the login bug");
        let poll = run(tg.read(cred(), bot(), None, 30)).unwrap();
        assert_eq!(poll.messages.len(), 1);
        assert_eq!(poll.messages[0].author, Author::Person("Ana Lima".into()));
        let [Event::Said(said)] = &poll.events[..] else {
            panic!("{:?}", poll.events);
        };
        assert_eq!((said.user.as_str(), said.chat.as_str()), ("77", "77"));
        assert_eq!(said.text, "fix the login bug");
        assert_eq!(said.handle.as_deref(), Some("ana"));
        assert!(said.private && said.addressed && said.files.is_empty());
        // Read from where it left off, nothing comes twice.
        fake.says(ANA, "Ana Lima", "and the tests");
        let next = run(tg.read(cred(), bot(), poll.cursor.clone(), 30)).unwrap();
        assert_eq!(next.events.len(), 1);
        assert_eq!(fake.pending(), 1, "the first was dropped by the new offset");
        assert!(next.cursor > poll.cursor);
    }

    #[test]
    fn in_a_group_a_mention_or_command_is_for_the_bot_and_chatter_is_not() {
        let (fake, tg) = tg();
        fake.says_in_group(-100, ANA, "Ana Lima", "lunch at one?");
        fake.says_in_group(
            -100,
            ANA,
            "Ana Lima",
            "@Trek_Helper_Bot what failed last night?",
        );
        fake.says_in_group(-100, ANA, "Ana Lima", "/status");
        fake.says_in_group(-100, ANA, "Ana Lima", "/status@another_bot");
        let poll = run(tg.read(cred(), bot(), None, 0)).unwrap();
        let said: Vec<&Said> = poll
            .events
            .iter()
            .map(|e| match e {
                Event::Said(s) => s,
                e => panic!("{e:?}"),
            })
            .collect();
        assert_eq!(said.len(), 4);
        assert!(!said[0].addressed && !said[0].private);
        assert!(said[1].addressed);
        assert_eq!(
            said[1].text, "what failed last night?",
            "the mention is taken out"
        );
        assert_eq!(said[1].chat, "-100");
        assert!(said[2].addressed);
        assert!(!said[3].addressed, "a command for another bot");
    }

    #[test]
    fn photos_files_and_voice_notes_come_as_files_to_fetch() {
        let (fake, tg) = tg();
        fake.sends(
            ANA,
            "Ana Lima",
            "shot.jpg",
            b"JPEGDATA",
            "what's wrong here?",
            true,
        );
        fake.sends(ANA, "Ana Lima", "plan.pdf", b"%PDF", "", false);
        fake.speaks(ANA, "Ana Lima");
        fake.sends_huge(ANA, "Ana Lima", "build.zip");
        let poll = run(tg.read(cred(), bot(), None, 0)).unwrap();
        let said: Vec<&Said> = poll
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Said(s) => Some(s),
                _ => None,
            })
            .collect();
        assert_eq!(said[0].text, "what's wrong here?");
        assert_eq!(said[0].files.len(), 1, "one photo, its largest size");
        assert_eq!(said[0].files[0].kind, FileKind::Image);
        assert_eq!(
            run(tg.fetch(cred(), said[0].files[0].clone())).unwrap(),
            b"JPEGDATA"
        );
        assert_eq!(said[1].files[0].name, "plan.pdf");
        assert_eq!(
            run(tg.fetch(cred(), said[1].files[0].clone())).unwrap(),
            b"%PDF"
        );
        assert_eq!(said[2].files[0].kind, FileKind::Voice);
        let e = run(tg.fetch(cred(), said[3].files[0].clone())).unwrap_err();
        assert!(e.to_string().contains("over 20 MB"), "{e}");
    }

    #[test]
    fn an_answer_goes_formatted_and_a_long_one_in_pieces() {
        let (fake, tg) = tg();
        let ids = run(tg.say(
            cred(),
            "77".into(),
            Say::markdown("**Done.** `main` builds, and 3 < 5."),
        ))
        .unwrap();
        assert_eq!(ids.len(), 1);
        let out = fake.last().unwrap();
        assert!(out.html);
        assert_eq!(
            out.text,
            "<b>Done.</b> <code>main</code> builds, and 3 &lt; 5."
        );
        let long = (0..40)
            .map(|i| format!("Paragraph {i}: {}", "word ".repeat(60)))
            .collect::<Vec<_>>()
            .join("\n\n");
        let ids = run(tg.say(cred(), "77".into(), Say::markdown(long))).unwrap();
        assert!(ids.len() > 2, "{}", ids.len());
        let sent = fake.sent();
        assert!(sent.iter().all(|o| gateway::units(&o.text) <= MAX_TEXT));
        assert!(sent[1].text.starts_with("Paragraph 0:"));
        assert!(sent.last().unwrap().text.contains("Paragraph 39:"));
    }

    #[test]
    fn plain_words_go_as_they_are_with_their_buttons_under_the_last() {
        let (fake, tg) = tg();
        let rows = vec![vec![
            ("Allow".to_string(), gateway::button("a1", 1)),
            ("Deny".to_string(), gateway::button("a1", 0)),
        ]];
        run(tg.say(
            cred(),
            "77".into(),
            Say::plain("Quill asks: <run> *tests*?")
                .buttons(rows.clone())
                .quiet()
                .reply_to(Some("5".into())),
        ))
        .unwrap();
        let out = fake.last().unwrap();
        assert!(!out.html, "no parse mode: nothing typed is read as markup");
        assert_eq!(out.text, "Quill asks: <run> *tests*?");
        assert_eq!(out.buttons, rows);
        assert!(out.quiet);
        assert_eq!(out.reply_to.as_deref(), Some("5"));
    }

    #[test]
    fn a_message_is_changed_taken_back_and_a_press_answered() {
        let (fake, tg) = tg();
        let rows = vec![vec![("Allow".to_string(), gateway::button("a1", 1))]];
        let id = run(tg.say(
            cred(),
            "77".into(),
            Say::plain("Run the tests?").buttons(rows),
        ))
        .unwrap()
        .remove(0);
        let press = fake.presses(ANA, "Ana Lima", "Allow").unwrap();
        let poll = run(tg.read(cred(), bot(), None, 0)).unwrap();
        let [Event::Pressed(p)] = &poll.events[..] else {
            panic!("{:?}", poll.events);
        };
        assert_eq!((p.user.as_str(), p.message.as_str()), ("77", id.as_str()));
        assert_eq!(gateway::pressed(&p.data), Some(("a1", 1)));
        run(tg.pressed(cred(), press.clone(), Some("Allowed".into()))).unwrap();
        assert_eq!(fake.popups(), [(press, Some("Allowed".into()))]);
        run(tg.edit(
            cred(),
            "77".into(),
            id.clone(),
            Say::plain("Allowed: Run the tests"),
        ))
        .unwrap();
        let out = fake.last().unwrap();
        assert_eq!(out.text, "Allowed: Run the tests");
        assert!(out.buttons.is_empty(), "its buttons went");
        // The same words again is no error.
        run(tg.edit(
            cred(),
            "77".into(),
            id.clone(),
            Say::plain("Allowed: Run the tests"),
        ))
        .unwrap();
        run(tg.typing(cred(), "77".into())).unwrap();
        assert_eq!(fake.typing(), 1);
        run(tg.unsay(cred(), "77".into(), id)).unwrap();
        assert!(fake.last().is_none());
    }

    #[test]
    fn a_picture_goes_as_a_photo_and_anything_else_as_a_file() {
        let dir = std::env::temp_dir().join(format!("trek-tg-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let (png, md) = (dir.join("chart.png"), dir.join("notes.md"));
        std::fs::write(&png, b"PNG").unwrap();
        std::fs::write(&md, b"# Notes").unwrap();
        let (fake, tg) = tg();
        run(tg.send_file(cred(), "77".into(), png, "The chart".into())).unwrap();
        run(tg.send_file(cred(), "77".into(), md, String::new())).unwrap();
        let sent = fake.sent();
        assert!(sent[0].photo && sent[0].file.as_deref() == Some("chart.png"));
        assert_eq!(sent[0].text, "The chart");
        assert!(!sent[1].photo && sent[1].file.as_deref() == Some("notes.md"));
        let e = run(tg.send_file(cred(), "77".into(), dir.join("gone.txt"), String::new()))
            .unwrap_err();
        assert!(e.to_string().contains("isn't there"), "{e}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_network_going_another_reader_and_a_limit_are_each_said() {
        let (fake, tg) = tg();
        fake.set_down(true);
        let e = run(tg.read(cred(), bot(), None, 30)).unwrap_err();
        assert!(
            matches!(&e, Error::Unreachable(_)) && e.to_string().starts_with("Couldn't reach it"),
            "{e}"
        );
        fake.set_down(false);
        fake.set_other_reader(true);
        assert_eq!(
            run(tg.read(cred(), bot(), None, 30)).unwrap_err(),
            Error::Conflict { webhook: false }
        );
        fake.set_other_reader(false);
        fake.limit_next(7);
        assert_eq!(
            run(tg.read(cred(), bot(), None, 30)).unwrap_err(),
            Error::Limited(7)
        );
        assert!(
            run(tg.read(cred(), bot(), None, 0))
                .unwrap()
                .events
                .is_empty()
        );
    }

    #[test]
    fn the_commands_are_set_and_the_pairing_link_starts_the_bot_with_the_code() {
        let (fake, tg) = tg();
        run(tg.commands(cred(), gateway::commands())).unwrap();
        assert_eq!(
            fake.commands()[0],
            ("new".into(), "Start a new thread".into())
        );
        assert_eq!(
            pair_link("@trek_helper_bot", "K7QM2XPD"),
            "https://t.me/trek_helper_bot?start=K7QM2XPD"
        );
    }

    #[test]
    fn no_call_says_the_token() {
        let (fake, tg) = tg();
        fake.set_down(true);
        for e in [
            run(tg.say(cred(), "77".into(), Say::plain("x"))).unwrap_err(),
            run(tg.typing(cred(), "77".into())).unwrap_err(),
            run(tg.fetch(
                cred(),
                FileRef {
                    id: "f".into(),
                    name: "a".into(),
                    size: 1,
                    kind: FileKind::File,
                },
            ))
            .unwrap_err(),
        ] {
            assert!(!e.to_string().contains(&fake::secret_run()), "{e}");
        }
    }
}
