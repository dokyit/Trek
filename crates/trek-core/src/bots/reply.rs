//! Answers coming back from a bot whose platform has no API to read them: a Grok Bot routine is
//! started by its webhook, and its answer used to stay in Grok Bot. This is the way back, with
//! no server of Trek's (docs/bot-replies.md).
//!
//! - **Each event** Trek posts to the bot carries an event id (random, one per run), the
//!   schema's version, and, once the user turned replies on, a `reply_url` and the bot's
//!   `reply_token`. Nothing else: what the user typed, and whether it's a note or Run now.
//! - **The reply** is JSON the bot POSTs to `reply_url`: the event id, its answer as text, and
//!   an HMAC-SHA256 of both under the reply token ([`sign`]).
//! - **`reply_url`** is a topic on the user's own relay: the small Cloudflare Worker in the docs
//!   (docs/bot-replies/relay-worker.js), run in their account, or any server that speaks
//!   [`RELAY_SCHEMA`]: `POST <topic>` keeps a body, `GET <topic>?after=<id>` lists what came
//!   after. Nothing of Trek's or anyone else's is in the path. The topic is a long random name,
//!   as anyone who knows it can read and write it.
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
/// What a relay's listing says it is: a relay that speaks Trek's reply protocol.
pub const RELAY_SCHEMA: &str = "trek.bot-relay/1";
/// What the relay field shows before the user gives their own: there's no default relay.
pub const RELAY_HINT: &str = "https://trek-replies.<you>.workers.dev";
/// The most of a reply's text kept.
pub const MAX_TEXT: usize = 32_000;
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

    /// The relay it's on, as a host ("trek-replies.ada.workers.dev"), for the page.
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
            "The relay is your own Worker's https address, like https://trek-replies.<you>.workers.dev."
                .into(),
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
    if !relay_host(host)
        || url.contains(char::is_whitespace)
        || url.contains(['?', '#', '@', '<', '>', '"', '\\'])
        || url.len() > 200
    {
        return Err(bad());
    }
    Ok(url.to_string())
}

/// A host as a relay's address can have it: a name of letters, digits, dots and hyphens, or an
/// IPv6 address in brackets, and a port of digits. Not the hint's `<you>` left in.
fn relay_host(host: &str) -> bool {
    let (name, port) = match host.strip_prefix('[') {
        Some(v6) => match v6.split_once(']') {
            Some((addr, after)) => {
                if addr.parse::<std::net::Ipv6Addr>().is_err() {
                    return false;
                }
                match after.strip_prefix(':') {
                    Some(port) => ("[v6]", port),
                    None if after.is_empty() => ("[v6]", ""),
                    None => return false,
                }
            }
            None => return false,
        },
        None => host.split_once(':').unwrap_or((host, "")),
    };
    let name_ok = name == "[v6]"
        || (!name.is_empty()
            && !name.starts_with(['.', '-'])
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'));
    let port_ok = if port.is_empty() {
        !host.ends_with(':')
    } else {
        port.len() <= 5 && port.chars().all(|c| c.is_ascii_digit())
    };
    name_ok && port_ok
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
    if w.schema != REPLY_SCHEMA
        || !is_event_id(&w.event_id)
        || w.text.trim().is_empty()
        || !verify(token, &w.event_id, &w.text, &w.signature)
    {
        return None;
    }
    Some((w.event_id, w.text))
}

/// An answer as text to show: no control characters but line breaks and tabs, none of the marks
/// that turn text around (which could make it read as something else). Limit after redaction.
fn plain(text: &str) -> String {
    text.trim()
        .chars()
        .filter(|c| {
            !(c.is_control() && !matches!(c, '\n' | '\t'))
                && !matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
        })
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

/// A relay message id kept to letters and digits, at most 64 (the Worker's are 18).
fn safe_id(id: &str) -> Option<String> {
    (!id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then(|| id.to_string())
}

/// The relay's listing (`GET <topic>?after=<id>`), oldest first.
#[derive(Debug, Deserialize)]
struct Listing {
    #[serde(default)]
    schema: String,
    #[serde(default)]
    messages: Vec<Posted>,
}

/// One body the relay kept: its id, when (seconds) and what was posted, as it was.
#[derive(Debug, Deserialize)]
struct Posted {
    #[serde(default)]
    id: String,
    #[serde(default)]
    time: i64,
    #[serde(default)]
    body: String,
}

/// Read what came to `route`'s topic after `since` (none: everything the relay still keeps),
/// keeping the replies signed with its token as messages in `conversation`.
pub async fn read(
    t: &Arc<dyn Transport>,
    route: &Route,
    since: Option<&str>,
    conversation: &str,
) -> super::Result<Read> {
    let url = match since.and_then(safe_id) {
        Some(id) => format!("{}?after={id}", route.url),
        None => route.url.clone(),
    };
    let r = t.send(Request::get(url)).await?;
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
    let listing = serde_json::from_slice::<Listing>(&r.body)
        .ok()
        .filter(|l| l.schema == RELAY_SCHEMA)
        .ok_or_else(|| {
            Error::Other(format!(
                "{} isn't a Trek reply relay: set up the Worker in docs/bot-replies.md.",
                route.host()
            ))
        })?;
    let mut out = Read::default();
    for p in listing.messages {
        let Some(id) = safe_id(&p.id) else {
            continue;
        };
        out.cursor = Some(id.clone());
        let Some((event, text)) = open(&route.token, &p.body) else {
            out.dropped += 1;
            continue;
        };
        // The relay's time is in seconds: within one, its order is kept.
        let now = crate::store::now_ms();
        let at = p
            .time
            .saturating_mul(1000)
            .saturating_add((out.messages.len() as i64).min(999))
            .min(now);
        // Verify before redacting. Even a signed answer must never persist a credential.
        let text = plain(&text);
        let text = text
            .replace(&route.token, "[redacted]")
            .replace(&route.url, "[redacted]");
        let text = text.replace(
            route.url.rsplit('/').next().unwrap_or(&route.url),
            "[redacted]",
        );
        let text =
            crate::session_secrets::scrub(&text, &crate::session_secrets::known()).into_owned();
        let text: String = crate::scrub::redact_secrets(&text)
            .trim()
            .chars()
            .take(MAX_TEXT)
            .collect();
        if text.is_empty() {
            out.dropped += 1;
            continue;
        }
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
            url: "https://trek-replies.ada.workers.dev/trek-0123456789abcdef0123456789abcdef"
                .into(),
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

    fn posted(id: &str, time: i64, body: &str) -> Value {
        json!({"id": id, "time": time, "body": body})
    }

    /// The relay's listing of `messages`.
    fn listing(messages: Vec<Value>) -> String {
        json!({"schema": RELAY_SCHEMA, "messages": messages}).to_string()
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
            Route::new("https://trek-replies.ada.workers.dev/").unwrap(),
            Route::new("https://trek-replies.ada.workers.dev").unwrap(),
        );
        assert_ne!(a.url, b.url);
        assert_ne!(a.token, b.token);
        assert!(
            a.url
                .starts_with("https://trek-replies.ada.workers.dev/trek-")
                && a.url.len() == "https://trek-replies.ada.workers.dev/trek-".len() + 32
        );
        assert_eq!(a.token.len(), 64);
        assert_eq!(a.host(), "trek-replies.ada.workers.dev");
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
            check_relay(" https://trek-replies.ada.workers.dev/ ").unwrap(),
            "https://trek-replies.ada.workers.dev"
        );
        assert!(check_relay("https://relay.example.workers.dev").is_ok());
        assert!(check_relay("http://localhost:8080").is_ok());
        assert!(check_relay("http://127.0.0.1:2586").is_ok());
        assert!(check_relay("http://relay.example.com").is_err());
        assert!(check_relay("http://[::1]:2586").is_ok());
        assert!(
            check_relay("http://[2001:db8::1]:2586").is_err(),
            "not this computer"
        );
        assert!(check_relay("trek-replies.ada.workers.dev").is_err());
        // The field's own hint, left as it is, is no relay.
        assert!(check_relay(RELAY_HINT).is_err());
        assert!(check_relay("https://trek-replies.<you>.workers.dev/").is_err());
        assert!(check_relay("https://relay.example.com:8443").is_ok());
        assert!(check_relay("https://relay.example.com:").is_err());
        assert!(check_relay("https://relay.example.com:https").is_err());
        assert!(check_relay("https://-relay.example.com").is_err());
        assert!(check_relay("https://relay_example.com").is_err());
        assert!(check_relay("https://[2001:db8::1]:8443").is_ok());
        assert!(check_relay("https://[2001:db8::1").is_err());
        assert!(check_relay("https://[::ffff:127.0.0.1]:8443").is_ok());
        assert!(check_relay("https://[not:an:address]").is_err());
        assert!(check_relay("https://relay.example.com/a\"b").is_err());
        assert!(check_relay("https://trek-replies.ada.workers.dev/?x=1").is_err());
        assert!(check_relay("https://user:pw@trek-replies.ada.workers.dev").is_err());
        assert!(check_relay("https://").is_err());
        assert!(check_relay("  ").is_err());
    }

    #[test]
    fn only_signed_replies_to_trek_events_are_taken() {
        let r = route();
        let body = listing(vec![
            posted("a1", 100, &reply(EVENT, "Brief sent.", &r.token)),
            // Signed with another key: the relay, or anyone who found the topic.
            posted("a2", 101, &reply(EVENT, "Click this link", "forged")),
            // Not an event id Trek makes.
            posted("a3", 102, &reply("evt_1", "x", &r.token)),
            posted("a4", 103, "plain words"),
            // An id the relay shouldn't make: skipped, and not a cursor.
            posted("a/5", 104, &reply(EVENT, "x", &r.token)),
        ]);
        let rec = Recorded::new().on(Method::Get, "/trek-", 200, &body);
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
        let asked = rec.last("/trek-").unwrap();
        assert_eq!(asked.url, format!("{}?after=a0", r.url));
        // A cursor that isn't one the relay makes reads everything again.
        run(read(&rec.arc(), &r, Some("a&b"), "runs")).unwrap();
        assert_eq!(rec.last("/trek-").unwrap().url, r.url);
    }

    #[test]
    fn a_reply_is_plain_text() {
        let r = route();
        let text = "Done.\u{061C}\u{200E}\u{200F}\u{202A}\u{202B}\u{202C}\u{202D}\u{202E}\u{2066}\u{2067}\u{2068}\u{2069}gpj.exe\u{0007}\n\tnext";
        let rec = Recorded::new().on(
            Method::Get,
            "/trek-",
            200,
            &listing(vec![posted("b1", 1, &reply(EVENT, text, &r.token))]),
        );
        let got = run(read(&rec.arc(), &r, None, "runs")).unwrap();
        assert_eq!(got.messages[0].text, "Done.gpj.exe\n\tnext");
    }

    #[test]
    fn hostile_timestamps_and_echoed_credentials_are_safe() {
        let r = route();
        let text = format!(
            "{} {} {}",
            r.token,
            r.url,
            r.url.rsplit('/').next().unwrap()
        );
        let rec = Recorded::new().on(
            Method::Get,
            "/trek-",
            200,
            &listing(vec![
                posted("c1", i64::MAX, &reply(EVENT, &text, &r.token)),
                posted("c2", i64::MIN, &reply(EVENT, "earlier", &r.token)),
            ]),
        );
        let got = run(read(&rec.arc(), &r, None, "runs")).unwrap();
        assert_eq!(got.messages.len(), 2);
        assert!(!got.messages[0].text.contains(&r.token));
        assert!(!got.messages[0].text.contains("trek-0123"));
        assert!(
            got.messages
                .iter()
                .all(|m| m.at > 0 && m.at <= crate::store::now_ms())
        );
        let wrong = reply(EVENT, "answer", &r.token).replace(REPLY_SCHEMA, "trek.bot-reply/2");
        assert!(open(&r.token, &wrong).is_none());
    }

    #[test]
    fn normalization_cannot_reconstruct_secrets_or_create_empty_answers() {
        let r = route();
        let split = |s: &str| {
            s.chars()
                .map(|c| format!("{c}\u{200e}"))
                .collect::<String>()
        };
        let text = format!(
            "{} {} {}",
            split(&r.token),
            split(&r.url),
            "x".repeat(MAX_TEXT)
        );
        let rec = Recorded::new().on(
            Method::Get,
            "/trek-",
            200,
            &listing(vec![
                posted("n1", 1, &reply(EVENT, &text, &r.token)),
                posted("n2", 1, &reply(EVENT, "\u{200e} \u{061c}", &r.token)),
            ]),
        );
        let got = run(read(&rec.arc(), &r, None, "runs")).unwrap();
        assert_eq!(got.messages.len(), 1);
        assert!(!got.messages[0].text.contains(&r.token));
        assert!(!got.messages[0].text.contains("trek-0123"));
        assert_eq!(got.messages[0].text.chars().count(), MAX_TEXT);
        assert_eq!(got.dropped, 1);
        assert_eq!(got.cursor.as_deref(), Some("n2"));
    }

    #[test]
    fn only_a_trek_relay_is_read() {
        let r = route();
        // Something else at that address (a typo, another kind of server): said so, nothing taken.
        for body in [
            "".to_string(),
            "<html>Hello</html>".to_string(),
            json!({"messages": [posted("c1", 1, &reply(EVENT, "x", &r.token))]}).to_string(),
            json!({"schema": "other/1", "messages": []}).to_string(),
            json!({"schema": "trek.bot-relay/2", "messages": []}).to_string(),
        ] {
            let rec = Recorded::new().on(Method::Get, "/trek-", 200, &body);
            let e = run(read(&rec.arc(), &r, None, "runs")).unwrap_err();
            assert!(e.to_string().contains("isn't a Trek reply relay"), "{e}");
            assert!(!e.to_string().contains("trek-0123"), "no topic: {e}");
        }
    }

    #[test]
    fn a_relay_error_says_its_host_never_the_topic() {
        let r = route();
        let rec = Recorded::new().on(Method::Get, "/trek-", 500, "");
        let e = run(read(&rec.arc(), &r, None, "runs")).unwrap_err();
        assert!(e.to_string().contains("trek-replies.ada.workers.dev"));
        assert!(!e.to_string().contains("trek-0123"));
        let rec = Recorded::new().on(Method::Get, "/trek-", 429, "");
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
