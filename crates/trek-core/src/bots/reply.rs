//! Answers coming back from a bot whose platform has no API to read them: a Grok Bot routine is
//! started by its webhook, and its answer used to stay in Grok Bot. This is the way back, with
//! no server of Trek's (docs/bot-replies.md).
//!
//! - **Each event** Trek posts to the bot carries an event id (random, one per run), the
//!   schema's version, and, once the user turned replies on, a `reply_url` and the bot's
//!   `reply_token`. Nothing else: what the user typed, and whether it's a note or Run now.
//! - **The reply** is JSON the bot POSTs to `reply_url`: the event id, its answer as text, and
//!   an HMAC-SHA256 of both under the reply token ([`sign`]).
//! - **`reply_url`** is a topic on a relay the user picks: an ntfy server (ntfy.sh or their
//!   own), or the small Cloudflare Worker in the docs, run in their own account. Trek reads it
//!   the way ntfy's own app does (`GET <topic>/json?poll=1&since=<id>`). The topic is a long
//!   random name, as anyone who knows it can read and write it.
//! - **What Trek takes**: only replies signed with this bot's token, to an event Trek sent (the
//!   app checks that, [`event_of`]), as plain text. The relay can read an answer but can't forge
//!   or change one, as it never sees the token: that goes only to the bot, inside the event.
//! - **Secrets**: the topic and token are kept in the keychain (`super::save_reply_route`) and
//!   scrubbed from anything that leaves Trek; never in `bots.json`, a log or a transcript.

use super::http::{Request, Transport};
use super::{Author, Error, Message};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;

/// What each event Trek posts says it is.
pub const EVENT_SCHEMA: &str = "trek.bot-event/1";
/// What a reply says it is.
pub const REPLY_SCHEMA: &str = "trek.bot-reply/1";
/// The relay offered first: ntfy's free public server. The user can name their own.
pub const DEFAULT_RELAY: &str = "https://ntfy.sh";
/// The most of a reply's text kept.
pub const MAX_TEXT: usize = 32_000;
/// The largest attachment read from the relay (ntfy turns a body over 4 KB into one).
const MAX_ATTACHMENT: u64 = 256 * 1024;
/// A reply to an event older than this is set aside.
pub const EVENT_TTL_MS: i64 = 7 * 24 * 3600 * 1000;

/// One line of how to answer, in every event, so a bot that wasn't told can still answer.
pub const HOW: &str = "To answer in Trek, POST JSON {\"schema\":\"trek.bot-reply/1\",\"event_id\":<this event_id>,\"text\":<your answer, plain text>,\"signature\":<lowercase hex HMAC-SHA256 of event_id + \"\\n\" + text, keyed with reply_token>} to reply_url. Never put reply_token anywhere else.";

/// Where a bot's replies go and what they're signed with: kept in the keychain only.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Route {
    /// The relay's topic: `<relay>/trek-<32 random hex>`.
    pub url: String,
    /// The key replies are signed with: 64 random hex.
    pub token: String,
}

impl std::fmt::Debug for Route {
    // Neither the topic nor the token, wherever a route is printed.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Route")
            .field("relay", &host(&self.url))
            .field("token", &"[hidden]")
            .finish()
    }
}

impl Route {
    /// A new topic on `relay` and a new token, both random.
    pub fn new(relay: &str) -> super::Result<Route> {
        let relay = check_relay(relay)?;
        Ok(Route {
            url: format!("{relay}/trek-{}", random_hex()),
            token: format!("{}{}", random_hex(), random_hex()),
        })
    }

    /// The relay it's on, as a host ("ntfy.sh"), for the page.
    pub fn host(&self) -> String {
        host(&self.url)
    }
}

/// 32 hex characters from the system's random source (a v4 UUID's bytes).
fn random_hex() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// A URL's host, without its scheme, port, path or anything secret in them.
pub fn host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    host.rsplit_once('@').map_or(host, |(_, h)| h).to_string()
}

/// A relay Trek will hand to a bot and read: https, or http only to this computer; no query,
/// fragment or login in it. Without a trailing slash.
pub fn check_relay(url: &str) -> super::Result<String> {
    let url = url.trim().trim_end_matches('/');
    let bad = || {
        Error::Other(
            "The relay is an https address, like https://ntfy.sh or your own Worker's.".into(),
        )
    };
    let rest = if let Some(r) = url.strip_prefix("https://") {
        r
    } else if let Some(r) = url.strip_prefix("http://") {
        let h = r.split('/').next().unwrap_or_default();
        let local = h == "[::1]" || h.starts_with("[::1]:") || {
            let name = h.split(':').next().unwrap_or_default();
            matches!(name, "localhost" | "127.0.0.1")
        };
        if !local {
            return Err(Error::Other(
                "A relay on another computer needs https, so the answers aren't sent in the clear."
                    .into(),
            ));
        }
        r
    } else {
        return Err(bad());
    };
    let host = rest.split('/').next().unwrap_or_default();
    if host.is_empty()
        || url.contains(char::is_whitespace)
        || url.contains(['?', '#', '@'])
        || url.len() > 200
    {
        return Err(bad());
    }
    Ok(url.to_string())
}

/// A new event's id: `evt_` and 32 random hex, so one can't be guessed.
pub fn event_id() -> String {
    format!("evt_{}", random_hex())
}

/// Whether `id` is one [`event_id`] made.
pub fn is_event_id(id: &str) -> bool {
    id.strip_prefix("evt_")
        .is_some_and(|h| h.len() == 32 && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// What Trek posts to the bot: the schema, a random event id, what kind of run (`note`,
/// `run-now`) and the note the user wrote; with `route`, where and how to answer. Never a name,
/// a path, or anything of another thread's.
pub fn event(event_id: &str, kind: &str, note: &str, route: Option<&Route>) -> Value {
    let mut v = json!({
        "schema": EVENT_SCHEMA,
        "source": "Trek",
        "kind": kind,
        "event_id": event_id,
        "note": note,
    });
    if let Some(r) = route {
        v["reply_url"] = json!(r.url);
        v["reply_token"] = json!(r.token);
        v["reply_schema"] = json!(REPLY_SCHEMA);
        v["reply_how"] = json!(HOW);
    }
    v
}

/// The signature over a reply: lowercase hex HMAC-SHA256 of `event_id`, a newline and `text`,
/// keyed with the reply token.
pub fn sign(token: &str, event_id: &str, text: &str) -> String {
    let message = format!("{event_id}\n{text}");
    hex::encode(crate::plugins::grant::hmac(
        token.as_bytes(),
        message.as_bytes(),
    ))
}

/// Whether `signature` is [`sign`]'s, compared without stopping at the first difference.
pub fn verify(token: &str, event_id: &str, text: &str, signature: &str) -> bool {
    let want = sign(token, event_id, text);
    let given = signature.trim().to_ascii_lowercase();
    let (a, b) = (want.as_bytes(), given.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// A reply as the bot writes it.
#[derive(Debug, Deserialize)]
struct Wire {
    #[serde(default)]
    schema: String,
    #[serde(default)]
    event_id: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    signature: String,
}

/// The reply in `body` when it's a signed answer under `token`: its event and text.
pub fn open(token: &str, body: &str) -> Option<(String, String)> {
    let w: Wire = serde_json::from_str(body.trim()).ok()?;
    if w.schema.split('/').next() != REPLY_SCHEMA.split('/').next()
        || !is_event_id(&w.event_id)
        || w.text.trim().is_empty()
        || !verify(token, &w.event_id, &w.text, &w.signature)
    {
        return None;
    }
    Some((w.event_id, plain(&w.text)))
}

/// An answer as text to show: no control characters but line breaks and tabs, none of the marks
/// that turn text around (which could make it read as something else), at most [`MAX_TEXT`].
fn plain(text: &str) -> String {
    text.trim()
        .chars()
        .filter(|c| {
            !(c.is_control() && !matches!(c, '\n' | '\t'))
                && !matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
        })
        .take(MAX_TEXT)
        .collect()
}

/// The event a reply's message answers (its id is `<event id>/<relay's id>`).
pub fn event_of(message_id: &str) -> Option<&str> {
    message_id
        .split_once('/')
        .map(|(e, _)| e)
        .filter(|e| is_event_id(e))
}

/// What reading the relay found.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Read {
    /// Signed replies, as the bot's messages in `conversation`.
    pub messages: Vec<Message>,
    /// The relay's id of the newest message read, to read after next time.
    pub cursor: Option<String>,
    /// Messages on the topic that weren't a reply signed with this bot's token.
    pub dropped: usize,
}

/// A relay message id kept to what ntfy makes: letters and digits, at most 64.
fn safe_id(id: &str) -> Option<String> {
    (!id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then(|| id.to_string())
}

/// The scheme and host of a URL (`https://ntfy.sh`).
fn origin(url: &str) -> String {
    match url.split_once("://") {
        Some((scheme, rest)) => format!("{scheme}://{}", rest.split('/').next().unwrap_or("")),
        None => String::new(),
    }
}

/// Read what came to `route`'s topic after `since` (none: everything the relay still keeps),
/// keeping the replies signed with its token as messages in `conversation`.
pub async fn read(
    t: &Arc<dyn Transport>,
    route: &Route,
    since: Option<&str>,
    conversation: &str,
) -> super::Result<Read> {
    let since = since.and_then(safe_id).unwrap_or_else(|| "all".into());
    let r = t
        .send(Request::get(format!(
            "{}/json?poll=1&since={since}",
            route.url
        )))
        .await?;
    if r.status == 429 {
        return Err(Error::Limited(r.retry_after.unwrap_or(60)));
    }
    if !r.ok() {
        return Err(Error::Other(format!(
            "The reply relay ({}) answered HTTP {}.",
            route.host(),
            r.status
        )));
    }
    let mut out = Read::default();
    let home = origin(&route.url);
    for line in String::from_utf8_lossy(&r.body).lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if v["event"].as_str() != Some("message") {
            continue;
        }
        let Some(id) = v["id"].as_str().and_then(safe_id) else {
            continue;
        };
        out.cursor = Some(id.clone());
        let mut body = v["message"].as_str().unwrap_or_default().to_string();
        // ntfy keeps a body over 4 KB as a file: read it from the same server, when small.
        if let Some(url) = v["attachment"]["url"].as_str() {
            let size = v["attachment"]["size"].as_u64().unwrap_or(u64::MAX);
            if origin(url) != home || size > MAX_ATTACHMENT {
                out.dropped += 1;
                continue;
            }
            match t.send(Request::get(url.to_string())).await {
                Ok(a) if a.ok() && a.body.len() as u64 <= MAX_ATTACHMENT => {
                    body = String::from_utf8_lossy(&a.body).to_string();
                }
                _ => {
                    out.dropped += 1;
                    continue;
                }
            }
        }
        let Some((event, text)) = open(&route.token, &body) else {
            out.dropped += 1;
            continue;
        };
        // The relay's time is in seconds: within one, its order is kept.
        let at = v["time"].as_i64().unwrap_or(0) * 1000 + (out.messages.len() as i64).min(999);
        out.messages.push(Message {
            id: format!("{event}/{id}"),
            conversation: conversation.to_string(),
            author: Author::Bot,
            text,
            at: if at >= 1000 {
                at
            } else {
                crate::store::now_ms()
            },
            attachments: vec![],
        });
    }
    Ok(out)
}

/// What to paste into the bot's instructions (its routine, in Grok Bot), so it answers in Trek.
/// No secret is in it: the reply URL and token come with each event.
pub fn instructions() -> String {
    format!(
        r#"Answering in Trek (two-way runs)

Trek starts this routine with a JSON body like:
{{"schema":"{EVENT_SCHEMA}","source":"Trek","kind":"note","event_id":"evt_…","note":"what the user wrote","reply_url":"https://…","reply_token":"…","reply_schema":"{REPLY_SCHEMA}"}}

Do what the note asks. Then, when the body has a reply_url, finish the run by sending your answer back to Trek: one HTTP POST to reply_url with this JSON body:
{{"schema":"{REPLY_SCHEMA}","event_id":"<event_id from the body>","text":"<your answer, plain text>","signature":"<signature>"}}

signature is the lowercase hex HMAC-SHA256 of event_id, a newline, then text, keyed with reply_token. In Python:

import hmac, hashlib, json, urllib.request
sig = hmac.new(reply_token.encode(), (event_id + "\n" + text).encode(), hashlib.sha256).hexdigest()
body = json.dumps({{"schema": "{REPLY_SCHEMA}", "event_id": event_id, "text": text, "signature": sig}}).encode()
urllib.request.urlopen(urllib.request.Request(reply_url, data=body, method="POST"))

Rules: never put reply_token in your answer, a file, a message or anywhere but that signature. Post only to the reply_url of the event you're answering. Trek shows your answer as plain text; it runs nothing from it."#
    )
}

#[cfg(test)]
mod tests {
    use super::super::http::{Method, Recorded};
    use super::*;

    fn run<T>(f: impl std::future::Future<Output = T>) -> T {
        futures::executor::block_on(f)
    }

    fn route() -> Route {
        Route {
            url: "https://ntfy.sh/trek-0123456789abcdef0123456789abcdef".into(),
            token: "t".repeat(64),
        }
    }

    const EVENT: &str = "evt_0123456789abcdef0123456789abcdef";

    #[test]
    fn the_docs_carry_the_instructions_word_for_word() {
        let doc = include_str!("../../../../docs/bot-replies.md");
        assert!(
            doc.contains(&instructions()),
            "docs/bot-replies.md is behind instructions()"
        );
        assert!(doc.contains(EVENT_SCHEMA) && doc.contains(REPLY_SCHEMA));
    }

    fn reply(event: &str, text: &str, token: &str) -> String {
        json!({
            "schema": REPLY_SCHEMA,
            "event_id": event,
            "text": text,
            "signature": sign(token, event, text),
        })
        .to_string()
    }

    fn line(id: &str, time: i64, message: &str) -> String {
        json!({"id": id, "time": time, "event": "message", "topic": "x", "message": message})
            .to_string()
    }

    #[test]
    fn a_signature_holds_only_for_its_token_event_and_text() {
        let s = sign("key", EVENT, "Done.");
        assert_eq!(s.len(), 64);
        assert!(verify("key", EVENT, "Done.", &s));
        assert!(verify("key", EVENT, "Done.", &s.to_uppercase()));
        assert!(!verify("other", EVENT, "Done.", &s));
        assert!(!verify("key", EVENT, "Done!", &s));
        assert!(!verify("key", "evt_1", "Done.", &s));
        assert!(!verify("key", EVENT, "Done.", ""));
        // Python's hmac.new(b"key", b"evt\nhi", hashlib.sha256).hexdigest()
        assert_eq!(
            sign("key", "evt", "hi"),
            "8aaafb623ed449061d274b5cdecfbf297148aea59e964c49a94d32a788e7a34b"
        );
    }

    #[test]
    fn an_event_carries_the_note_and_how_to_answer_and_nothing_else() {
        let v = event(EVENT, "note", "Only the launch thread", Some(&route()));
        let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(|k| k.as_str()).collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "event_id",
                "kind",
                "note",
                "reply_how",
                "reply_schema",
                "reply_token",
                "reply_url",
                "schema",
                "source"
            ]
        );
        assert_eq!(v["schema"], EVENT_SCHEMA);
        assert_eq!(v["reply_url"], route().url);
        // Without replies on, no reply fields at all.
        let v = event(EVENT, "run-now", "", None);
        assert!(v.get("reply_url").is_none() && v.get("reply_token").is_none());
        assert_eq!(v["event_id"], EVENT);
    }

    #[test]
    fn routes_are_random_and_never_print_their_secrets() {
        let (a, b) = (
            Route::new("https://ntfy.sh/").unwrap(),
            Route::new("https://ntfy.sh").unwrap(),
        );
        assert_ne!(a.url, b.url);
        assert_ne!(a.token, b.token);
        assert!(
            a.url.starts_with("https://ntfy.sh/trek-")
                && a.url.len() == "https://ntfy.sh/trek-".len() + 32
        );
        assert_eq!(a.token.len(), 64);
        assert_eq!(a.host(), "ntfy.sh");
        let shown = format!("{a:?}");
        assert!(
            !shown.contains(&a.token) && !shown.contains(&a.url),
            "{shown}"
        );
        assert!(is_event_id(&event_id()));
        assert_ne!(event_id(), event_id());
    }

    #[test]
    fn a_relay_is_https_or_this_computer() {
        assert_eq!(
            check_relay(" https://ntfy.sh/ ").unwrap(),
            "https://ntfy.sh"
        );
        assert!(check_relay("https://relay.example.workers.dev").is_ok());
        assert!(check_relay("http://localhost:8080").is_ok());
        assert!(check_relay("http://127.0.0.1:2586").is_ok());
        assert!(check_relay("http://ntfy.example.com").is_err());
        assert!(check_relay("http://[::1]:2586").is_ok());
        assert!(
            check_relay("http://[2001:db8::1]:2586").is_err(),
            "not this computer"
        );
        assert!(check_relay("ntfy.sh").is_err());
        assert!(check_relay("https://ntfy.sh/?x=1").is_err());
        assert!(check_relay("https://user:pw@ntfy.sh").is_err());
        assert!(check_relay("https://").is_err());
    }

    #[test]
    fn only_signed_replies_to_trek_events_are_taken() {
        let r = route();
        let body = [
            line("a1", 100, &reply(EVENT, "Brief sent.", &r.token)),
            // Signed with another key: the relay, or anyone who found the topic.
            line("a2", 101, &reply(EVENT, "Click this link", "forged")),
            // Not an event id Trek makes.
            line("a3", 102, &reply("evt_1", "x", &r.token)),
            line("a4", 103, "plain words"),
            json!({"id": "k1", "time": 104, "event": "keepalive"}).to_string(),
            "not json".into(),
        ]
        .join("\n");
        let rec = Recorded::new().on(Method::Get, "/json?poll=1", 200, &body);
        let got = run(read(&rec.arc(), &r, Some("a0"), "runs")).unwrap();
        assert_eq!(got.messages.len(), 1);
        let m = &got.messages[0];
        assert_eq!(m.text, "Brief sent.");
        assert_eq!(m.author, Author::Bot);
        assert_eq!(m.conversation, "runs");
        assert_eq!(m.at, 100_000);
        assert_eq!(event_of(&m.id), Some(EVENT));
        assert_eq!(got.dropped, 3);
        assert_eq!(got.cursor.as_deref(), Some("a4"));
        let asked = rec.last("/json").unwrap();
        assert_eq!(asked.url, format!("{}/json?poll=1&since=a0", r.url));
        // A cursor that isn't one the relay makes reads everything again.
        run(read(&rec.arc(), &r, Some("a&b"), "runs")).unwrap();
        assert!(rec.last("/json").unwrap().url.ends_with("since=all"));
    }

    #[test]
    fn a_reply_is_plain_text() {
        let r = route();
        let text = "Done.\u{202E}gpj.exe\u{0007}\n\tnext";
        let rec = Recorded::new().on(
            Method::Get,
            "/json",
            200,
            &line("b1", 1, &reply(EVENT, text, &r.token)),
        );
        let got = run(read(&rec.arc(), &r, None, "runs")).unwrap();
        assert_eq!(got.messages[0].text, "Done.gpj.exe\n\tnext");
    }

    #[test]
    fn a_long_reply_is_read_from_the_relay_and_nowhere_else() {
        let r = route();
        let long = "word ".repeat(2000);
        let file = |url: &str, size: u64| {
            json!({"id": "c1", "time": 5, "event": "message", "message": "You received a file: attachment.txt",
                   "attachment": {"name": "attachment.txt", "size": size, "url": url}})
            .to_string()
        };
        let rec = Recorded::new()
            .on(
                Method::Get,
                "/json",
                200,
                &file("https://ntfy.sh/file/c1.txt", 10_000),
            )
            .on(
                Method::Get,
                "/file/c1.txt",
                200,
                &reply(EVENT, &long, &r.token),
            );
        let got = run(read(&rec.arc(), &r, None, "runs")).unwrap();
        assert_eq!(got.messages.len(), 1);
        assert_eq!(got.messages[0].text, long.trim());
        // Somewhere else, or too big: not fetched.
        for (url, size) in [
            ("https://evil.example/file/c1.txt", 10),
            ("https://ntfy.sh/file/c1.txt", 1 << 30),
        ] {
            let rec = Recorded::new().on(Method::Get, "/json", 200, &file(url, size));
            let got = run(read(&rec.arc(), &r, None, "runs")).unwrap();
            assert!(got.messages.is_empty());
            assert_eq!(got.dropped, 1);
            assert_eq!(rec.requests().len(), 1);
        }
    }

    #[test]
    fn a_relay_error_says_its_host_never_the_topic() {
        let r = route();
        let rec = Recorded::new().on(Method::Get, "/json", 500, "");
        let e = run(read(&rec.arc(), &r, None, "runs")).unwrap_err();
        assert!(e.to_string().contains("ntfy.sh"));
        assert!(!e.to_string().contains("trek-"));
        let rec = Recorded::new().on(Method::Get, "/json", 429, "");
        assert!(matches!(
            run(read(&rec.arc(), &r, None, "runs")),
            Err(Error::Limited(_))
        ));
    }

    #[test]
    fn the_instructions_hold_no_secret_and_match_the_schema() {
        let i = instructions();
        assert!(i.contains(REPLY_SCHEMA) && i.contains(EVENT_SCHEMA));
        assert!(i.contains("event_id + \"\\n\" + text"));
        assert!(!i.contains(&route().token));
    }
}
