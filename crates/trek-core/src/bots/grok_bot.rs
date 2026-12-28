//! Grok Bot (xAI's always-on bots on grok.com and X). What it documents for other programs
//! (https://docs.x.ai/grok-bot/skills-routines-and-automations) is a webhook trigger on a
//! routine: the routine shows a "POST to" URL and a key, and a POST with
//! `Authorization: Bearer <key>` and a JSON body, which the bot gets with the routine's
//! instruction, starts a run. A 200 means a run started; the answer shows in Grok Bot. And a
//! deep link opens a bot's chat there (https://docs.x.ai/grok-bot/deep-links).
//!
//! So a Grok Bot here is one routine: Run now starts it, and what the user types starts it with
//! that as a note. Nothing is sent to the bot by Trek itself except a run the user asked for.
//!
//! Grok Bot has no API to read a run's answer, so the way back is the bot's own: each run's body
//! is an event ([`super::reply::event`]) with an id and, once the user turned replies on, a
//! `reply_url` on a relay of theirs and the bot's reply token. The bot posts its signed answer
//! there and [`GrokBot::poll`] reads it back ([`super::reply`]).

use super::http::{Request, Transport};
use super::{
    Account, Bot, Can, Capabilities, Config, Credential, Error, Fut, Platform, Poll, Provider,
    Sent, Turn,
};
use std::sync::Arc;
use trek_i18n::said;

pub const CAPABILITIES: Capabilities = Capabilities {
    list: Can::No("A routine is added by its webhook."),
    threads: Can::No("A routine has one run at a time."),
    history: Can::No("A run's answer shows in Grok Bot, or here once replies are on."),
    attachments: Can::No("A run takes a note, as text."),
    incoming: Can::No("A run's answer comes back only once replies are on, while one is awaited."),
    edit_name: Can::Yes,
    edit_instructions: Can::No(
        "A routine's instruction is changed by asking the bot, in Grok Bot.",
    ),
    edit_model: Can::No("Grok Bot picks its own model."),
    edit_profile: Can::No("Grok Bot has no API for a bot's profile."),
    pause: Can::No("Pausing a routine is in Grok Bot's app only."),
    run_now: Can::Yes,
    schedules: Can::No("A routine's schedule is set in Grok Bot's app only."),
};

/// The most of a deep link's prefilled text.
const DEEP_LINK_TEXT: usize = 1000;

pub struct GrokBot {
    transport: Arc<dyn Transport>,
}

impl GrokBot {
    pub fn new(transport: Arc<dyn Transport>) -> GrokBot {
        GrokBot { transport }
    }
}

/// The link that opens bot `id`'s chat in Grok Bot with `text` typed in (not sent).
pub fn deep_link(id: Option<&str>, text: &str) -> String {
    let text: String = text.chars().take(DEEP_LINK_TEXT).collect();
    let mut link = "grokbot://app/v1/prompt?".to_string();
    if let Some(id) = id.filter(|i| !i.trim().is_empty()) {
        link.push_str(&format!("id={}&", super::manus::urlencode(id.trim())));
    }
    link.push_str(&format!("text={}", super::manus::urlencode(&text)));
    link
}

/// A webhook URL Trek will post to: https only.
pub fn check_url(url: &str) -> super::Result<String> {
    let url = url.trim();
    if !url.starts_with("https://") || url.len() < 12 || url.contains(char::is_whitespace) {
        return Err(Error::Other(said!("bot-grok-url")));
    }
    Ok(url.to_string())
}

impl Provider for GrokBot {
    fn platform(&self) -> Platform {
        Platform::GrokBot
    }

    fn validate(&self, credential: Credential) -> Fut<Account> {
        Box::pin(async move {
            // Checking the key would start a run: it's checked by the first Run now.
            check_url(credential.endpoint.as_deref().unwrap_or_default())?;
            if credential.secret.trim().is_empty() {
                return Err(Error::Credential(said!("bot-grok-key")));
            }
            Ok(Account {
                name: said!("bot-account-grok"),
                bots: vec![],
                note: Some(said!("bot-grok-note")),
                models: vec![],
            })
        })
    }

    /// What the user typed starts a run with it as the run's note.
    fn send(&self, credential: Credential, bot: Bot, turn: Turn) -> Fut<Sent> {
        let t = self.transport.clone();
        Box::pin(async move {
            let note = turn.text.trim().to_string();
            if note.is_empty() {
                return Err(Error::Other(said!("bot-grok-no-note")));
            }
            let kind = match &turn.staff {
                Some(_) => "task",
                None if note == RUN_NOW => "run-now",
                None => "note",
            };
            let event = match &turn.staff {
                Some(s) => s.event.clone(),
                None => super::reply::event_id(),
            };
            start(
                &t,
                &credential,
                &bot,
                &event,
                kind,
                &note,
                turn.staff.as_ref(),
            )
            .await?;
            let at = crate::store::now_ms();
            Ok(Sent {
                conversation: RUNS.into(),
                messages: vec![super::Message {
                    // The event's id: a reply names it, and is taken only for a run Trek started.
                    id: event,
                    conversation: RUNS.into(),
                    author: super::Author::You,
                    text: note,
                    at,
                    attachments: vec![],
                }],
                cursor: None,
            })
        })
    }

    fn config(&self, _credential: Credential, bot: Bot) -> Fut<Config> {
        Box::pin(async move {
            Ok(Config {
                name: Some(bot.name),
                ..Default::default()
            })
        })
    }

    fn configure(&self, _credential: Credential, bot: Bot, config: Config) -> Fut<Config> {
        Box::pin(async move {
            Ok(Config {
                name: config.name.or(Some(bot.name)),
                ..Default::default()
            })
        })
    }

    fn control(&self, credential: Credential, bot: Bot, control: super::Control) -> Fut<()> {
        let t = self.transport.clone();
        Box::pin(async move {
            if control != super::Control::RunNow {
                return Err(Error::Unsupported(
                    "Pausing a routine is in Grok Bot's app only.".into(),
                ));
            }
            let event = super::reply::event_id();
            start(&t, &credential, &bot, &event, "run-now", RUN_NOW, None).await
        })
    }

    /// The bot's answers on its reply relay, when replies are on (nothing is asked otherwise).
    fn poll(&self, credential: Credential, _bot: Bot, cursor: Option<String>) -> Fut<Poll> {
        let t = self.transport.clone();
        Box::pin(async move {
            let Some(route) = credential.reply else {
                return Ok(Poll::default());
            };
            let read = super::reply::read(&t, &route, cursor.as_deref(), RUNS).await?;
            Ok(Poll {
                messages: read.messages,
                cursor: read.cursor.or(cursor),
                dropped: read.dropped,
                ..Default::default()
            })
        })
    }
}

/// The one conversation a routine has here: its runs.
pub const RUNS: &str = "runs";

/// The note Run now starts a run with.
pub const RUN_NOW: &str = "Run now, from Trek";

/// Start the routine's run as event `event`, with `note` for the bot to read beside its
/// instruction, and where to answer when replies are on. `staff`: whose task it is.
async fn start(
    t: &Arc<dyn Transport>,
    credential: &Credential,
    bot: &Bot,
    event: &str,
    kind: &str,
    note: &str,
    staff: Option<&super::StaffTask>,
) -> super::Result<()> {
    let url = check_url(bot.endpoint.as_deref().unwrap_or_default())?;
    let mut body = super::reply::event(event, kind, note, credential.reply.as_ref());
    if let Some(s) = staff {
        body["from"] = serde_json::json!(s.from);
        body["request"] = serde_json::json!(s.request);
    }
    let r = t
        .send(Request::post_json(url, &body).bearer(credential.secret.trim()))
        .await?;
    if r.status == 200 {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&r.body).to_string();
    Err(match r.status {
        401 | 403 => Error::Credential(said!("bot-grok-refused")),
        429 => Error::Limited(r.retry_after.unwrap_or(60)),
        _ => {
            let failed = said!("bot-grok-not-started", status = r.status);
            Error::Other(match said.trim().is_empty() {
                true => failed,
                false => failed.and(": ", super::clip(&said)),
            })
        }
    })
}

#[cfg(test)]
mod tests {
    use super::super::http::{Method, Recorded};
    use super::*;

    const HOOK: &str = "https://api.x.ai/hooks/routine/abc";

    fn run<T>(f: Fut<T>) -> super::super::Result<T> {
        futures::executor::block_on(f)
    }

    fn bot() -> Bot {
        let mut b = Bot::new(Platform::GrokBot, "Scout: morning brief");
        b.endpoint = Some(HOOK.into());
        b
    }

    fn cred() -> Credential {
        Credential {
            secret: "routine-key".into(),
            endpoint: Some(HOOK.into()),
            reply: None,
        }
    }

    #[test]
    fn adding_a_routine_starts_no_run() {
        let rec = Recorded::new();
        let a = run(GrokBot::new(rec.arc()).validate(cred())).unwrap();
        assert!(a.note.unwrap().contains("without a test"));
        assert!(rec.requests().is_empty());
        let bad = Credential {
            secret: "k".into(),
            endpoint: Some("http://x.example/hook".into()),
            reply: None,
        };
        assert!(run(GrokBot::new(rec.arc()).validate(bad)).is_err());
    }

    #[test]
    fn a_task_from_the_staff_says_whose_it_is_and_keeps_its_event() {
        let rec = Recorded::new().on(Method::Post, "/hooks/routine/abc", 200, "");
        let event = super::super::reply::event_id();
        let turn = Turn {
            text: "Find three companies".into(),
            staff: Some(super::super::StaffTask {
                event: event.clone(),
                from: "Maple".into(),
                request: "r-1".into(),
                task: "t-1".into(),
            }),
            ..Default::default()
        };
        let sent = run(GrokBot::new(rec.arc()).send(cred(), bot(), turn)).unwrap();
        assert_eq!(sent.messages[0].id, event);
        let asked = rec.last("/hooks/").unwrap();
        let body: serde_json::Value =
            serde_json::from_slice(&asked.body.as_ref().unwrap().1).unwrap();
        assert_eq!(body["kind"], "task");
        assert_eq!(body["from"], "Maple");
        assert_eq!(body["request"], "r-1");
        assert_eq!(body["event_id"], event.as_str());
        assert_eq!(body["note"], "Find three companies");
    }

    #[test]
    fn run_now_posts_to_the_webhook_with_its_key() {
        let rec = Recorded::new().on(Method::Post, "/hooks/routine/abc", 200, "");
        run(GrokBot::new(rec.arc()).control(cred(), bot(), super::super::Control::RunNow)).unwrap();
        let asked = rec.last("/hooks/").unwrap();
        assert_eq!(asked.url, HOOK);
        assert!(
            asked
                .headers
                .contains(&("Authorization".into(), "Bearer routine-key".into()))
        );
        let rec = Recorded::new().on(Method::Post, "/hooks/", 401, "");
        assert!(matches!(
            run(GrokBot::new(rec.arc()).control(cred(), bot(), super::super::Control::RunNow)),
            Err(Error::Credential(_))
        ));
        let rec = Recorded::new().on(
            Method::Post,
            "/hooks/",
            500,
            "Automation run rate limit exceeded",
        );
        let e = run(GrokBot::new(rec.arc()).control(cred(), bot(), super::super::Control::RunNow))
            .unwrap_err();
        assert!(e.to_string().contains("rate limit exceeded"));
    }

    #[test]
    fn what_is_typed_starts_a_run_with_it_as_the_note() {
        let rec = Recorded::new().on(Method::Post, "/hooks/routine/abc", 200, "");
        let turn = Turn {
            text: " Only the launch thread today ".into(),
            ..Default::default()
        };
        let sent = run(GrokBot::new(rec.arc()).send(cred(), bot(), turn)).unwrap();
        let asked = rec.last("/hooks/").unwrap();
        assert_eq!(
            asked.json().unwrap()["note"],
            "Only the launch thread today"
        );
        assert_eq!(sent.messages.len(), 1);
        assert_eq!(sent.messages[0].author, super::super::Author::You);
        assert_eq!(sent.messages[0].text, "Only the launch thread today");
        assert_eq!(sent.conversation, sent.messages[0].conversation);
        // Nothing typed starts nothing.
        let rec = Recorded::new();
        assert!(run(GrokBot::new(rec.arc()).send(cred(), bot(), Turn::default())).is_err());
        assert!(rec.requests().is_empty());
    }

    #[test]
    fn each_run_is_an_event_with_its_own_id_and_no_reply_fields_until_replies_are_on() {
        let rec = Recorded::new().on(Method::Post, "/hooks/routine/abc", 200, "");
        let turn = |text: &str| Turn {
            text: text.into(),
            ..Default::default()
        };
        let a = run(GrokBot::new(rec.arc()).send(cred(), bot(), turn("test"))).unwrap();
        let body = rec.last("/hooks/").unwrap().json().unwrap();
        assert_eq!(body["schema"], super::super::reply::EVENT_SCHEMA);
        assert_eq!(body["source"], "Trek");
        assert_eq!(body["kind"], "note");
        assert_eq!(body["event_id"], a.messages[0].id.as_str());
        assert!(body.get("reply_url").is_none() && body.get("reply_token").is_none());
        // Nothing about the bot, the user or this computer goes with it.
        assert!(!body.to_string().contains("Scout") && !body.to_string().contains("routine-key"));
        let b = run(GrokBot::new(rec.arc()).send(cred(), bot(), turn("again"))).unwrap();
        assert_ne!(a.messages[0].id, b.messages[0].id);
        // Replies on: where to answer and the token to sign with.
        let route =
            super::super::reply::Route::new("https://trek-replies.ada.workers.dev").unwrap();
        let mut c = cred();
        c.reply = Some(route.clone());
        run(GrokBot::new(rec.arc()).control(c, bot(), super::super::Control::RunNow)).unwrap();
        let body = rec.last("/hooks/").unwrap().json().unwrap();
        assert_eq!(body["kind"], "run-now");
        assert_eq!(body["note"], RUN_NOW);
        assert_eq!(body["reply_url"], route.url.as_str());
        assert_eq!(body["reply_token"], route.token.as_str());
        assert_eq!(body["reply_schema"], super::super::reply::REPLY_SCHEMA);
    }

    #[test]
    fn its_answers_are_read_from_the_relay_only_once_replies_are_on() {
        use super::super::reply;
        let rec = Recorded::new();
        let p = run(GrokBot::new(rec.arc()).poll(cred(), bot(), None)).unwrap();
        assert!(p.messages.is_empty());
        assert!(rec.requests().is_empty());
        let route = reply::Route::new("https://trek-replies.ada.workers.dev").unwrap();
        let event = reply::event_id();
        let body = serde_json::json!({
            "schema": reply::REPLY_SCHEMA,
            "event_id": event,
            "text": "The brief is in your inbox.",
            "signature": reply::sign(&route.token, &event, "The brief is in your inbox."),
        });
        let listing = serde_json::json!({
            "schema": reply::RELAY_SCHEMA,
            "messages": [{"id": "m1", "time": 1, "body": body.to_string()}],
        });
        let rec = Recorded::new().on(Method::Get, "?after=m0", 200, &listing.to_string());
        let mut c = cred();
        c.reply = Some(route);
        let p = run(GrokBot::new(rec.arc()).poll(c, bot(), Some("m0".into()))).unwrap();
        assert_eq!(p.messages.len(), 1);
        assert_eq!(p.messages[0].conversation, RUNS);
        assert_eq!(reply::event_of(&p.messages[0].id), Some(event.as_str()));
        assert_eq!(p.cursor.as_deref(), Some("m1"));
    }

    #[test]
    fn the_deep_link_opens_the_bots_chat() {
        assert_eq!(
            deep_link(Some("bot 1"), "Hi & bye"),
            "grokbot://app/v1/prompt?id=bot%201&text=Hi%20%26%20bye"
        );
        assert_eq!(
            deep_link(None, &"x".repeat(1200)).len(),
            "grokbot://app/v1/prompt?text=".len() + 1000
        );
    }
}
