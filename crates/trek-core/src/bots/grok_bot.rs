//! Grok Bot (xAI's always-on bots on grok.com and X). What it documents for other programs
//! (https://docs.x.ai/grok-bot/skills-routines-and-automations) is a webhook trigger on a
//! routine: the routine shows a "POST to" URL and a key, and a POST with
//! `Authorization: Bearer <key>` and a JSON body, which the bot gets with the routine's
//! instruction, starts a run. A 200 means a run started; the answer shows in Grok Bot. And a
//! deep link opens a bot's chat there (https://docs.x.ai/grok-bot/deep-links).
//!
//! So a Grok Bot here is one routine: Run now starts it, and what the user types starts it with
//! that as a note. Nothing is sent to the bot by Trek itself except a run the user asked for.

use super::http::{Request, Transport};
use super::{
    Account, Bot, Can, Capabilities, Config, Credential, Error, Fut, Platform, Provider, Sent, Turn,
};
use serde_json::json;
use std::sync::Arc;

pub const CAPABILITIES: Capabilities = Capabilities {
    list: Can::No("A routine is added by its webhook."),
    threads: Can::No("A routine has one run at a time."),
    history: Can::No("A run's answer shows in Grok Bot."),
    attachments: Can::No("A run takes a note, as text."),
    incoming: Can::No("A run's answer shows in Grok Bot."),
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
        return Err(Error::Other(
            "Paste the routine's “POST to” URL: it starts with https://.".into(),
        ));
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
                return Err(Error::Credential("Paste the routine's key as well.".into()));
            }
            Ok(Account {
                name: "Grok Bot routine".into(),
                bots: vec![],
                note: Some("Saved without a test: checking it would start a run. The first Run now checks it.".into()),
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
                return Err(Error::Other("Write the note to run it with.".into()));
            }
            start(&t, &credential, &bot, &note).await?;
            let at = crate::store::now_ms();
            Ok(Sent {
                conversation: RUNS.into(),
                messages: vec![super::Message {
                    id: format!("run-{at}"),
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
                    "Pausing a routine is in Grok Bot's app only.",
                ));
            }
            start(&t, &credential, &bot, "Run now, from Trek").await
        })
    }
}

/// The one conversation a routine has here: its runs.
const RUNS: &str = "runs";

/// Start the routine's run, with `note` for the bot to read beside its instruction.
async fn start(
    t: &Arc<dyn Transport>,
    credential: &Credential,
    bot: &Bot,
    note: &str,
) -> super::Result<()> {
    let url = check_url(bot.endpoint.as_deref().unwrap_or_default())?;
    let body = json!({"source": "Trek", "note": note});
    let r = t
        .send(Request::post_json(url, &body).bearer(credential.secret.trim()))
        .await?;
    if r.status == 200 {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&r.body).to_string();
    Err(match r.status {
        401 | 403 => Error::Credential("Grok Bot refused the routine's key.".into()),
        429 => Error::Limited(r.retry_after.unwrap_or(60)),
        _ => Error::Other(format!(
            "Grok Bot didn't start a run (HTTP {}){}",
            r.status,
            if said.trim().is_empty() {
                String::new()
            } else {
                format!(": {}", super::clip(&said))
            }
        )),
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
        };
        assert!(run(GrokBot::new(rec.arc()).validate(bad)).is_err());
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
