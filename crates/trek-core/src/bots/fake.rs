//! Stand-ins for tests and the isolated app: credentials of each platform's shape, built at run
//! time (no provider-token literal is ever written in the source: secret scanning would flag it,
//! and Trek's rule forbids them), and a Telegram that lives in memory.
//!
//! [`Telegram`] is a [`Transport`] that answers the Bot API calls Trek makes the way Telegram
//! does: updates wait in a queue until read (a long poll really waits), messages over 4096
//! units or with broken HTML are refused, a second reader gets a 409, and the network can go
//! away and come back. A test (or the isolated app's driver) plays the person on the phone:
//! [`Telegram::says`], [`Telegram::sends`], [`Telegram::presses`], and reads what the bot sent
//! with [`Telegram::sent`].

use super::http::{Method, Request, Response, Transport, Unreachable};
use futures::channel::oneshot;
use futures::future::BoxFuture;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// The secret part of each credential, distinct from the shapes' fixed prefixes.
pub const BODY: &str = "x";

/// The fake bot's id on Telegram, which its token starts with.
pub const BOT_ID: i64 = 123_456_789;

/// A Telegram bot token: `<bot id>:AA` and 33 more characters.
pub fn telegram_token() -> String {
    format!("{BOT_ID}:{}", "AA".to_owned() + &BODY.repeat(33))
}

/// An OpenAI project key: `sk-proj-` and 32 characters.
pub fn openai_key() -> String {
    ["sk", "proj", &BODY.repeat(32)].join("-")
}

/// An xAI key: `xai-` and 24 characters.
pub fn xai_key() -> String {
    ["xai", &BODY.repeat(24)].join("-")
}

/// A MausBot session token: `omb_sess_` and 43 characters.
pub fn mausbot_session() -> String {
    ["omb", "sess", &BODY.repeat(43)].join("_")
}

/// The run of secret characters every one of them carries, to look for in what was said.
pub fn secret_run() -> String {
    BODY.repeat(20)
}

/// Something the fake bot sent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Out {
    pub chat: String,
    /// The message's id.
    pub id: String,
    /// Its text (a file's caption), as sent: HTML when `html`.
    pub text: String,
    pub html: bool,
    /// Rows of buttons: label and what each carries.
    pub buttons: Vec<Vec<(String, String)>>,
    /// The file's name, when it's a document or a photo.
    pub file: Option<String>,
    pub photo: bool,
    /// Sent without a sound.
    pub quiet: bool,
    /// The message it answers.
    pub reply_to: Option<String>,
    /// Taken back since (`deleteMessage`).
    pub deleted: bool,
    /// How many times it was changed (`editMessageText`).
    pub edits: usize,
}

struct State {
    username: String,
    name: String,
    updates: Vec<Value>,
    next_update: i64,
    next_message: i64,
    waiting: Vec<oneshot::Sender<()>>,
    sent: Vec<Out>,
    files: HashMap<String, (String, Vec<u8>)>,
    commands: Value,
    description: String,
    short_description: String,
    webhook: String,
    /// The network is away: every call fails before Telegram answers.
    down: bool,
    /// Another program reads the bot: `getUpdates` answers 409.
    other_reader: bool,
    /// The next call is told to wait this many seconds (a 429), once.
    limited: Option<u64>,
    typing: usize,
    /// Presses answered: the press's id and the line shown to who pressed.
    popups: Vec<(String, Option<String>)>,
    /// How many times updates were asked for.
    reads: usize,
}

/// A Telegram in memory, with one bot. Clones share it.
#[derive(Clone)]
pub struct Telegram {
    state: Arc<Mutex<State>>,
}

impl Default for Telegram {
    fn default() -> Telegram {
        Telegram::new("trek_helper_bot", "Trek Helper")
    }
}

fn ok(result: Value) -> Result<Response, Unreachable> {
    Ok(Response {
        status: 200,
        body: json!({"ok": true, "result": result})
            .to_string()
            .into_bytes(),
        retry_after: None,
    })
}

fn refused(code: u16, description: &str) -> Result<Response, Unreachable> {
    Ok(Response {
        status: code,
        body: json!({"ok": false, "error_code": code, "description": description})
            .to_string()
            .into_bytes(),
        retry_after: None,
    })
}

/// A multipart field's value, as text.
fn part(body: &[u8], name: &str) -> Option<String> {
    let text = String::from_utf8_lossy(body);
    let mark = format!("name=\"{name}\"");
    let at = text.find(&mark)?;
    let rest = &text[at + mark.len()..];
    let start = rest.find("\r\n\r\n")? + 4;
    let end = rest[start..].find("\r\n--")?;
    Some(rest[start..start + end].to_string())
}

/// The file in a multipart body: the field it's in, its name and its bytes.
fn file_part(body: &[u8]) -> Option<(String, String, Vec<u8>)> {
    let mark = b"; filename=\"";
    let at = body.windows(mark.len()).position(|w| w == mark)?;
    let head = String::from_utf8_lossy(&body[..at]);
    let field = head
        .rsplit("name=\"")
        .next()?
        .trim_end_matches('"')
        .to_string();
    let rest = &body[at + mark.len()..];
    let name_end = rest.iter().position(|b| *b == b'"')?;
    let name = String::from_utf8_lossy(&rest[..name_end]).to_string();
    let start = rest.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
    let end = rest[start..]
        .windows(4)
        .rposition(|w| w == b"\r\n--")
        .map(|e| start + e)?;
    Some((field, name, rest[start..end].to_vec()))
}

/// Whether Telegram would read `html`: only its own tags, each closed in order, and no stray `<`.
fn html_reads(html: &str) -> bool {
    const TAGS: [&str; 13] = [
        "b",
        "strong",
        "i",
        "em",
        "u",
        "ins",
        "s",
        "strike",
        "del",
        "code",
        "pre",
        "a",
        "blockquote",
    ];
    let mut stack: Vec<String> = vec![];
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        let Some(end) = rest[i..].find('>') else {
            return false;
        };
        let tag = &rest[i + 1..i + end];
        rest = &rest[i + end + 1..];
        match tag.strip_prefix('/') {
            Some(name) => {
                if stack.pop().as_deref() != Some(name) {
                    return false;
                }
            }
            None => {
                let name = tag.split_whitespace().next().unwrap_or_default();
                if !TAGS.contains(&name) {
                    return false;
                }
                stack.push(name.to_string());
            }
        }
    }
    stack.is_empty()
}

impl Telegram {
    pub fn new(username: &str, name: &str) -> Telegram {
        Telegram {
            state: Arc::new(Mutex::new(State {
                username: username.into(),
                name: name.into(),
                updates: vec![],
                next_update: 1000,
                next_message: 1,
                waiting: vec![],
                sent: vec![],
                files: HashMap::new(),
                commands: json!([]),
                description: String::new(),
                short_description: String::new(),
                webhook: String::new(),
                down: false,
                other_reader: false,
                limited: None,
                typing: 0,
                popups: vec![],
                reads: 0,
            })),
        }
    }

    pub fn arc(&self) -> Arc<dyn Transport> {
        Arc::new(self.clone())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn push(&self, update: impl FnOnce(i64, i64) -> Value) -> String {
        let mut s = self.lock();
        let (u, m) = (s.next_update, s.next_message);
        s.next_update += 1;
        s.next_message += 1;
        s.updates.push(update(u, m));
        for w in s.waiting.drain(..) {
            let _ = w.send(());
        }
        m.to_string()
    }

    fn from(user: i64, name: &str) -> Value {
        let (first, last) = name.split_once(' ').unwrap_or((name, ""));
        let mut from = json!({"id": user, "is_bot": false, "first_name": first});
        if !last.is_empty() {
            from["last_name"] = json!(last);
        }
        from["username"] = json!(first.to_lowercase());
        from
    }

    /// `name` (Telegram user `user`) writes `text` to the bot, in their chat with it. The
    /// message's id.
    pub fn says(&self, user: i64, name: &str, text: &str) -> String {
        let from = Self::from(user, name);
        let text = text.to_string();
        self.push(move |u, m| {
            json!({"update_id": u, "message": {
                "message_id": m, "from": from, "chat": {"id": user, "type": "private"},
                "date": crate::store::now_ms() / 1000, "text": text,
            }})
        })
    }

    /// `name` writes `text` in group `chat` (a negative id, as Telegram's are).
    pub fn says_in_group(&self, chat: i64, user: i64, name: &str, text: &str) -> String {
        let from = Self::from(user, name);
        let text = text.to_string();
        let me = self.lock().username.clone();
        self.push(move |u, m| {
            let mut message = json!({
                "message_id": m, "from": from,
                "chat": {"id": chat, "type": "supergroup", "title": "Team"},
                "date": crate::store::now_ms() / 1000, "text": text,
            });
            let mention = format!("@{me}");
            if let Some(at) = text.find(&mention) {
                message["entities"] = json!([{
                    "type": "mention",
                    "offset": text[..at].encode_utf16().count(),
                    "length": mention.encode_utf16().count(),
                }]);
            }
            json!({"update_id": u, "message": message})
        })
    }

    /// `name` sends a file with `caption`: a photo when `photo`, else a document. Telegram
    /// keeps the bytes for the bot to fetch.
    pub fn sends(
        &self,
        user: i64,
        name: &str,
        file: &str,
        bytes: &[u8],
        caption: &str,
        photo: bool,
    ) -> String {
        let from = Self::from(user, name);
        let id = format!("file-{}", uuid::Uuid::new_v4().simple());
        self.lock()
            .files
            .insert(id.clone(), (file.to_string(), bytes.to_vec()));
        let (file, caption, size) = (file.to_string(), caption.to_string(), bytes.len());
        self.push(move |u, m| {
            let mut message = json!({
                "message_id": m, "from": from, "chat": {"id": user, "type": "private"},
                "date": crate::store::now_ms() / 1000,
            });
            if !caption.is_empty() {
                message["caption"] = json!(caption);
            }
            if photo {
                message["photo"] = json!([
                    {"file_id": format!("{id}-small"), "file_size": 100, "width": 90, "height": 90},
                    {"file_id": id, "file_size": size, "width": 1280, "height": 960},
                ]);
            } else {
                message["document"] = json!({"file_id": id, "file_name": file, "file_size": size});
            }
            json!({"update_id": u, "message": message})
        })
    }

    /// `name` sends a voice note.
    pub fn speaks(&self, user: i64, name: &str) -> String {
        let from = Self::from(user, name);
        self.push(move |u, m| {
            json!({"update_id": u, "message": {
                "message_id": m, "from": from, "chat": {"id": user, "type": "private"},
                "date": crate::store::now_ms() / 1000,
                "voice": {"file_id": "voice-1", "duration": 3, "file_size": 4000},
            }})
        })
    }

    /// A file Telegram has that's larger than it hands a bot.
    pub fn sends_huge(&self, user: i64, name: &str, file: &str) -> String {
        let from = Self::from(user, name);
        let file = file.to_string();
        self.push(move |u, m| {
            json!({"update_id": u, "message": {
                "message_id": m, "from": from, "chat": {"id": user, "type": "private"},
                "date": crate::store::now_ms() / 1000,
                "document": {"file_id": "huge", "file_name": file, "file_size": 64u64 << 20},
            }})
        })
    }

    /// `name` presses the button labelled `label` under the newest message that has one. The
    /// press's id, or `None` when no message offers that button.
    pub fn presses(&self, user: i64, name: &str, label: &str) -> Option<String> {
        let (out, data) = {
            let s = self.lock();
            s.sent.iter().rev().filter(|o| !o.deleted).find_map(|o| {
                o.buttons
                    .iter()
                    .flatten()
                    .find(|(l, _)| l == label)
                    .map(|(_, d)| (o.clone(), d.clone()))
            })?
        };
        Some(self.press(user, name, &out.chat, &out.id, &data))
    }

    /// A press carrying `data` under `message`, whatever buttons it has now.
    pub fn press(&self, user: i64, name: &str, chat: &str, message: &str, data: &str) -> String {
        let from = Self::from(user, name);
        let press = format!("press-{}", uuid::Uuid::new_v4().simple());
        let (chat, message, data, id) = (
            chat.parse::<i64>().unwrap_or_default(),
            message.parse::<i64>().unwrap_or_default(),
            data.to_string(),
            press.clone(),
        );
        let mut s = self.lock();
        let u = s.next_update;
        s.next_update += 1;
        s.updates.push(json!({"update_id": u, "callback_query": {
            "id": id, "from": from, "data": data,
            "message": {"message_id": message, "chat": {"id": chat, "type": "private"}},
        }}));
        for w in s.waiting.drain(..) {
            let _ = w.send(());
        }
        press
    }

    /// Everything the bot sent, oldest first (messages taken back are marked, not removed).
    pub fn sent(&self) -> Vec<Out> {
        self.lock().sent.clone()
    }

    /// What's in `chat` now, oldest first: the bot's messages that weren't taken back.
    pub fn showing(&self, chat: &str) -> Vec<Out> {
        self.lock()
            .sent
            .iter()
            .filter(|o| o.chat == chat && !o.deleted)
            .cloned()
            .collect()
    }

    /// The newest message that wasn't taken back.
    pub fn last(&self) -> Option<Out> {
        self.lock().sent.iter().rev().find(|o| !o.deleted).cloned()
    }

    /// How many times the bot showed itself as writing.
    pub fn typing(&self) -> usize {
        self.lock().typing
    }

    /// The presses answered so far: each press's id and the line shown to who pressed.
    pub fn popups(&self) -> Vec<(String, Option<String>)> {
        self.lock().popups.clone()
    }

    /// The commands set for the bot, as `(command, description)`.
    pub fn commands(&self) -> Vec<(String, String)> {
        self.lock()
            .commands
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| {
                Some((
                    c["command"].as_str()?.to_string(),
                    c["description"].as_str()?.to_string(),
                ))
            })
            .collect()
    }

    /// How many times updates were asked for.
    pub fn reads(&self) -> usize {
        self.lock().reads
    }

    /// Updates not read yet.
    pub fn pending(&self) -> usize {
        self.lock().updates.len()
    }

    /// The network goes away (`true`) or comes back. A long poll under way fails, as it does
    /// when a laptop sleeps.
    pub fn set_down(&self, down: bool) {
        let mut s = self.lock();
        s.down = down;
        for w in s.waiting.drain(..) {
            let _ = w.send(());
        }
    }

    /// Another program starts (or stops) reading the bot.
    pub fn set_other_reader(&self, on: bool) {
        let mut s = self.lock();
        s.other_reader = on;
        for w in s.waiting.drain(..) {
            let _ = w.send(());
        }
    }

    /// The bot's updates go to a webhook at `url` (empty: none).
    pub fn set_webhook(&self, url: &str) {
        self.lock().webhook = url.to_string();
    }

    /// The next call is told to wait `seconds` (a 429).
    pub fn limit_next(&self, seconds: u64) {
        self.lock().limited = Some(seconds);
    }

    fn updates_now(s: &mut State, offset: Option<i64>) -> Value {
        if let Some(o) = offset {
            s.updates
                .retain(|u| u["update_id"].as_i64().is_some_and(|id| id >= o));
        }
        Value::Array(s.updates.clone())
    }

    fn message_out(s: &mut State, mut out: Out) -> Value {
        out.id = s.next_message.to_string();
        s.next_message += 1;
        let v = json!({
            "message_id": out.id.parse::<i64>().unwrap_or_default(),
            "from": {"id": BOT_ID, "is_bot": true, "first_name": s.name, "username": s.username},
            "chat": {"id": out.chat.parse::<i64>().unwrap_or_default(), "type": "private"},
            "date": crate::store::now_ms() / 1000,
            "text": out.text,
        });
        let mut v = v;
        if let Some(f) = &out.file {
            v["document"] = json!({"file_name": f});
        }
        s.sent.push(out);
        v
    }

    fn buttons(markup: &Value) -> Vec<Vec<(String, String)>> {
        markup["inline_keyboard"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|row| {
                row.as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|b| {
                        Some((
                            b["text"].as_str()?.to_string(),
                            b["callback_data"].as_str()?.to_string(),
                        ))
                    })
                    .collect()
            })
            .collect()
    }

    /// Whether Telegram would take this text: not empty, short enough, and HTML it can read.
    fn text_refused(text: &str, html: bool) -> Option<Result<Response, Unreachable>> {
        if text.trim().is_empty() {
            return Some(refused(400, "Bad Request: message text is empty"));
        }
        if text.encode_utf16().count() > 4096 {
            return Some(refused(400, "Bad Request: message is too long"));
        }
        if html && !html_reads(text) {
            return Some(refused(
                400,
                "Bad Request: can't parse entities: Unsupported start tag",
            ));
        }
        None
    }

    fn answer(&self, request: &Request) -> Result<Response, Unreachable> {
        let mut s = self.lock();
        if s.down {
            return Err(Unreachable("couldn't connect (check the network)".into()));
        }
        // A file's bytes: `/file/bot<token>/<path>`.
        if let Some((_, path)) = request.url.split_once("/file/bot") {
            let id = path
                .split_once('/')
                .map(|(_, p)| p.trim_start_matches("files/"))
                .unwrap_or_default();
            return match s.files.get(id) {
                Some((_, bytes)) => Ok(Response {
                    status: 200,
                    body: bytes.clone(),
                    retry_after: None,
                }),
                None => refused(404, "Not Found"),
            };
        }
        let method = request.url.rsplit('/').next().unwrap_or_default();
        let token_ok = request
            .url
            .split("/bot")
            .nth(1)
            .is_some_and(|t| t.starts_with(&format!("{BOT_ID}:")));
        if !token_ok {
            return refused(401, "Unauthorized");
        }
        if let Some(wait) = s.limited.take() {
            return Ok(Response {
                status: 429,
                body: json!({"ok": false, "error_code": 429,
                    "description": format!("Too Many Requests: retry after {wait}"),
                    "parameters": {"retry_after": wait}})
                .to_string()
                .into_bytes(),
                retry_after: Some(wait),
            });
        }
        let body = request.json().unwrap_or(Value::Null);
        let raw = request.body.as_ref().map(|(_, b)| b.as_slice());
        match method {
            "getMe" => ok(json!({"id": BOT_ID, "is_bot": true, "first_name": s.name,
                "username": s.username})),
            "getWebhookInfo" => ok(json!({"url": s.webhook,
                "pending_update_count": s.updates.len()})),
            "deleteWebhook" => {
                s.webhook.clear();
                ok(json!(true))
            }
            "getMyName" => ok(json!({"name": s.name})),
            "setMyName" => {
                s.name = body["name"].as_str().unwrap_or_default().to_string();
                ok(json!(true))
            }
            "getMyDescription" => ok(json!({"description": s.description})),
            "setMyDescription" => {
                s.description = body["description"].as_str().unwrap_or_default().into();
                ok(json!(true))
            }
            "getMyShortDescription" => ok(json!({"short_description": s.short_description})),
            "setMyShortDescription" => {
                s.short_description = body["short_description"]
                    .as_str()
                    .unwrap_or_default()
                    .into();
                ok(json!(true))
            }
            "getMyCommands" => ok(s.commands.clone()),
            "setMyCommands" => {
                s.commands = body["commands"].clone();
                ok(json!(true))
            }
            "sendChatAction" => {
                s.typing += 1;
                ok(json!(true))
            }
            "sendMessage" => {
                let text = body["text"].as_str().unwrap_or_default();
                let html = body["parse_mode"].as_str() == Some("HTML");
                if let Some(no) = Self::text_refused(text, html) {
                    return no;
                }
                let chat = match &body["chat_id"] {
                    Value::String(c) => c.clone(),
                    c => c.to_string(),
                };
                let out = Out {
                    chat,
                    text: text.to_string(),
                    html,
                    buttons: Self::buttons(&body["reply_markup"]),
                    quiet: body["disable_notification"].as_bool() == Some(true),
                    reply_to: body["reply_parameters"]["message_id"]
                        .as_i64()
                        .map(|m| m.to_string()),
                    ..Default::default()
                };
                ok(Self::message_out(&mut s, out))
            }
            "editMessageText" => {
                let text = body["text"].as_str().unwrap_or_default();
                let html = body["parse_mode"].as_str() == Some("HTML");
                if let Some(no) = Self::text_refused(text, html) {
                    return no;
                }
                let id = body["message_id"].as_i64().unwrap_or_default().to_string();
                let buttons = Self::buttons(&body["reply_markup"]);
                match s.sent.iter_mut().find(|o| o.id == id && !o.deleted) {
                    Some(o) if o.text == text && o.buttons == buttons => {
                        refused(400, "Bad Request: message is not modified")
                    }
                    Some(o) => {
                        o.text = text.to_string();
                        o.html = html;
                        o.buttons = buttons;
                        o.edits += 1;
                        ok(json!(true))
                    }
                    None => refused(400, "Bad Request: message to edit not found"),
                }
            }
            "deleteMessage" => {
                let id = body["message_id"].as_i64().unwrap_or_default().to_string();
                match s.sent.iter_mut().find(|o| o.id == id && !o.deleted) {
                    Some(o) => {
                        o.deleted = true;
                        ok(json!(true))
                    }
                    None => refused(400, "Bad Request: message to delete not found"),
                }
            }
            "answerCallbackQuery" => {
                let id = body["callback_query_id"].as_str().unwrap_or_default();
                let text = body["text"].as_str().map(str::to_string);
                s.popups.push((id.to_string(), text));
                ok(json!(true))
            }
            "getFile" => {
                let id = body["file_id"].as_str().unwrap_or_default();
                match s.files.get(id) {
                    Some((_, bytes)) => ok(json!({"file_id": id, "file_size": bytes.len(),
                        "file_path": format!("files/{id}")})),
                    None => refused(400, "Bad Request: file is too big"),
                }
            }
            "sendDocument" | "sendPhoto" => {
                let Some(raw) = raw else {
                    return refused(400, "Bad Request: no file");
                };
                let Some((field, name, _)) = file_part(raw) else {
                    return refused(400, "Bad Request: no file");
                };
                let photo = method == "sendPhoto";
                if field != if photo { "photo" } else { "document" } {
                    return refused(400, "Bad Request: wrong file field");
                }
                let out = Out {
                    chat: part(raw, "chat_id").unwrap_or_default(),
                    text: part(raw, "caption").unwrap_or_default(),
                    file: Some(name),
                    photo,
                    ..Default::default()
                };
                ok(Self::message_out(&mut s, out))
            }
            _ => refused(404, "Not Found: method not found"),
        }
    }
}

impl Transport for Telegram {
    fn send(&self, request: Request) -> BoxFuture<'static, Result<Response, Unreachable>> {
        let long_poll = request.url.ends_with("/getUpdates");
        if !long_poll {
            let answer = self.answer(&request);
            return Box::pin(async move { answer });
        }
        let body = request.json().unwrap_or(Value::Null);
        let offset = body["offset"].as_i64();
        let wait = body["timeout"].as_u64().unwrap_or(0);
        let this = self.clone();
        debug_assert!(request.method == Method::Post);
        Box::pin(async move {
            let rx = {
                let mut s = this.lock();
                s.reads += 1;
                if s.down {
                    return Err(Unreachable("couldn't connect (check the network)".into()));
                }
                if !s.webhook.is_empty() {
                    return refused(
                        409,
                        "Conflict: can't use getUpdates method while webhook is active; use deleteWebhook to delete the webhook first",
                    );
                }
                if s.other_reader {
                    return refused(
                        409,
                        "Conflict: terminated by other getUpdates request; make sure that only one bot instance is running",
                    );
                }
                if let Some(wait) = s.limited.take() {
                    return Ok(Response {
                        status: 429,
                        body: json!({"ok": false, "error_code": 429,
                            "description": format!("Too Many Requests: retry after {wait}"),
                            "parameters": {"retry_after": wait}})
                        .to_string()
                        .into_bytes(),
                        retry_after: Some(wait),
                    });
                }
                let now = Self::updates_now(&mut s, offset);
                if wait == 0 || now.as_array().is_some_and(|a| !a.is_empty()) {
                    return ok(now);
                }
                let (tx, rx) = oneshot::channel();
                s.waiting.push(tx);
                rx
            };
            // Wait for something to arrive, as a long poll does (there's no clock here: with
            // nothing arriving it waits until the caller gives up on it).
            let _ = rx.await;
            let mut s = this.lock();
            if s.down {
                return Err(Unreachable("it took too long to answer".into()));
            }
            if s.other_reader {
                return refused(
                    409,
                    "Conflict: terminated by other getUpdates request; make sure that only one bot instance is running",
                );
            }
            ok(Self::updates_now(&mut s, offset))
        })
    }
}

/// A Grok Bot routine and the user's reply relay it answers through, in memory: its webhook
/// (any URL but a relay topic's) starts "a run" and keeps the event it was sent; a post to a
/// topic (`…/trek-<hex>`, as `super::reply::Route` makes them) is kept, and listed back as the
/// Worker in docs/bot-replies/relay-worker.js lists it (`GET <topic>?after=<id>`,
/// [`super::reply::RELAY_SCHEMA`]). A test (or the isolated
/// app's driver) plays the bot: [`GrokBot::answer`] signs an answer to the newest run as the
/// docs tell a bot to, and [`GrokBot::forge`] is someone else posting to the topic.
#[derive(Clone, Default)]
pub struct GrokBot {
    state: Arc<Mutex<GrokState>>,
}

#[derive(Default)]
struct GrokState {
    /// The bodies the webhook was sent, oldest first.
    events: Vec<Value>,
    /// The relay's messages: id, time (s), topic URL, body.
    relay: Vec<(String, i64, String, String)>,
    down: bool,
    webhook_hold: Option<oneshot::Receiver<()>>,
    poll_hold: Option<oneshot::Receiver<()>>,
}

impl GrokBot {
    pub fn new() -> GrokBot {
        GrokBot::default()
    }

    pub fn arc(&self) -> Arc<dyn Transport> {
        Arc::new(self.clone())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, GrokState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What the webhook was sent, oldest first.
    pub fn events(&self) -> Vec<Value> {
        self.lock().events.clone()
    }

    /// The relay's messages so far, as (topic URL, body).
    pub fn relayed(&self) -> Vec<(String, String)> {
        self.lock()
            .relay
            .iter()
            .map(|(_, _, t, b)| (t.clone(), b.clone()))
            .collect()
    }

    /// Hold the next webhook response after it has accepted the event.
    pub fn hold_webhook(&self) -> oneshot::Sender<()> {
        let (tx, rx) = oneshot::channel();
        self.lock().webhook_hold = Some(rx);
        tx
    }

    /// Hold the next relay response after it has captured its page.
    pub fn hold_poll(&self) -> oneshot::Sender<()> {
        let (tx, rx) = oneshot::channel();
        self.lock().poll_hold = Some(rx);
        tx
    }

    /// Diagnostic JSON, scrubbing decoded strings before JSON can escape a secret.
    pub fn redacted_dump(&self) -> String {
        fn scrub(value: &mut Value, secrets: &[(String, String)]) {
            match value {
                Value::String(s) => crate::session_secrets::scrub_string(s, secrets),
                Value::Array(a) => a.iter_mut().for_each(|v| scrub(v, secrets)),
                Value::Object(o) => o.values_mut().for_each(|v| scrub(v, secrets)),
                _ => {}
            }
        }
        let secrets = crate::session_secrets::known();
        let mut lines: Vec<String> = self
            .events()
            .into_iter()
            .map(|mut e| {
                scrub(&mut e, &secrets);
                e.to_string()
            })
            .collect();
        lines.push(String::new());
        lines.extend(self.relayed().into_iter().map(|(_, body)| {
            let mut value = serde_json::from_str(&body).unwrap_or(Value::String(body));
            scrub(&mut value, &secrets);
            value.to_string()
        }));
        lines.join("\n") + "\n"
    }

    pub fn set_down(&self, down: bool) {
        self.lock().down = down;
    }

    fn post(&self, topic: &str, body: &str) {
        let mut s = self.lock();
        let id = format!("m{:04}", s.relay.len() + 1);
        let time = crate::store::now_ms() / 1000;
        s.relay
            .push((id, time, topic.to_string(), body.to_string()));
    }

    /// The bot answers its newest run that said where to: `false` when no run did.
    pub fn answer(&self, text: &str) -> bool {
        let Some(e) = self
            .events()
            .into_iter()
            .rev()
            .find(|e| e["reply_url"].is_string())
        else {
            return false;
        };
        let (url, token, event) = (
            e["reply_url"].as_str().unwrap_or_default(),
            e["reply_token"].as_str().unwrap_or_default(),
            e["event_id"].as_str().unwrap_or_default(),
        );
        let body = json!({
            "schema": super::reply::REPLY_SCHEMA,
            "event_id": event,
            "text": text,
            "signature": super::reply::sign(token, event, text),
        });
        self.post(url, &body.to_string());
        true
    }

    /// Someone who found the topic posts `text` as if the bot answered the newest run, without
    /// its token.
    pub fn forge(&self, text: &str) -> bool {
        let Some(e) = self
            .events()
            .into_iter()
            .rev()
            .find(|e| e["reply_url"].is_string())
        else {
            return false;
        };
        let event = e["event_id"].as_str().unwrap_or_default();
        let body = json!({
            "schema": super::reply::REPLY_SCHEMA,
            "event_id": event,
            "text": text,
            "signature": super::reply::sign("not-the-token", event, text),
        });
        self.post(
            e["reply_url"].as_str().unwrap_or_default(),
            &body.to_string(),
        );
        true
    }

    fn respond(&self, request: &Request) -> Result<Response, Unreachable> {
        let mut s = self.lock();
        if s.down {
            return Err(Unreachable("couldn't connect (check the network)".into()));
        }
        let ok = |body: String| {
            Ok(Response {
                status: 200,
                body: body.into_bytes(),
                retry_after: None,
            })
        };
        match request.method {
            Method::Post if !request.url.contains("/trek-") => {
                s.events.push(request.json().unwrap_or(Value::Null));
                ok(String::new())
            }
            Method::Post => {
                drop(s);
                let body = request
                    .body
                    .as_ref()
                    .map(|(_, b)| String::from_utf8_lossy(b).to_string())
                    .unwrap_or_default();
                self.post(&request.url, &body);
                let id = self.lock().relay.last().map(|m| m.0.clone());
                ok(json!({ "id": id }).to_string())
            }
            Method::Get if request.url.contains("/trek-") => {
                let (topic, query) = request
                    .url
                    .split_once('?')
                    .unwrap_or((request.url.as_str(), ""));
                let since = query
                    .split('&')
                    .find_map(|kv| kv.strip_prefix("after="))
                    .unwrap_or("");
                let messages: Vec<Value> = s
                    .relay
                    .iter()
                    .filter(|(id, _, t, _)| t == topic && id.as_str() > since)
                    .map(|(id, time, _, body)| json!({"id": id, "time": time, "body": body}))
                    .collect();
                ok(json!({"schema": super::reply::RELAY_SCHEMA, "messages": messages}).to_string())
            }
            Method::Get => ok(String::new()),
            Method::Delete => ok(String::new()),
        }
    }
}

impl Transport for GrokBot {
    fn send(&self, request: Request) -> BoxFuture<'static, Result<Response, Unreachable>> {
        let hold = {
            let mut s = self.lock();
            match request.method {
                Method::Post if !request.url.contains("/trek-") => s.webhook_hold.take(),
                Method::Get => s.poll_hold.take(),
                _ => None,
            }
        };
        let answer = self.respond(&request);
        Box::pin(async move {
            if let Some(hold) = hold {
                let _ = hold.await;
            }
            answer
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grok_dumps_scrub_decoded_json_strings() {
        let grok = GrokBot::new();
        let secret = "quoted-\"secret\\value";
        crate::session_secrets::remember("DUMP_TEST_SECRET", secret);
        grok.lock().events.push(json!({"text": secret}));
        grok.post("unused", &json!({"text": secret}).to_string());
        for line in grok.redacted_dump().lines().filter(|l| !l.is_empty()) {
            let value: Value = serde_json::from_str(line).unwrap();
            assert_eq!(value["text"], "[DUMP_TEST_SECRET hidden]");
        }
    }

    #[test]
    fn the_fake_refuses_what_telegram_refuses() {
        assert!(html_reads("<b>ok</b> <a href=\"https://x\">x</a> a &lt; b"));
        assert!(!html_reads("<b>open"));
        assert!(!html_reads("<b><i>crossed</b></i>"));
        assert!(!html_reads("a < b"));
        assert!(!html_reads("<div>no</div>"));
    }

    #[test]
    fn a_multipart_body_is_read_back() {
        let body = b"--b\r\nContent-Disposition: form-data; name=\"chat_id\"\r\n\r\n77\r\n--b\r\nContent-Disposition: form-data; name=\"photo\"; filename=\"a.png\"\r\nContent-Type: application/octet-stream\r\n\r\nPNG\r\n--b--\r\n";
        assert_eq!(part(body, "chat_id").as_deref(), Some("77"));
        assert_eq!(
            file_part(body),
            Some(("photo".into(), "a.png".into(), b"PNG".to_vec()))
        );
    }
}
