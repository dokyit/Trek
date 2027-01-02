//! What the phones caught up with in Trek 0.4.84: the plan and limits of each account of an agent,
//! a sign-in offered where a turn failed for want of one, and Basecamp's "Waited on you". The rest
//! of it is fields beside what was there: an approval's `about`, `fast`, and the settings
//! `stay_reachable` and `last_selected`. Each has its name in [`super::feature`]; a phone hides
//! what its computer doesn't list.
//!
//! `ios/TrekTests/Fixtures/catch-up-wire.jsonl` has an example of all of it, written by the test
//! below for the tests of both phone apps.

use super::{AgentRef, ProjectRef, UsageLimit};
use serde::{Deserialize, Serialize};

/// One of an agent's accounts beside its normal login, in [`super::ProviderUsage::accounts`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AccountUsage {
    /// What the user calls it ("Work"). Who it's signed in as isn't said.
    pub label: String,
    /// The rest as in [`super::ProviderUsage`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    #[serde(default)]
    pub limits: Vec<UsageLimit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// "Not signed in", or why asking it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_limits: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_of: Option<i64>,
}

/// The thread's last word is an error its agent's sign-in would put right
/// ([`super::ThreadSummary::sign_in`]): the button the computer has under that error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnSignIn {
    /// What `agent_sign_in` takes.
    pub agent: String,
    /// The button's words: "Sign in to Claude Code".
    pub label: String,
    /// The line the error's text ends with, saying where to sign in: the button stands in for it.
    pub hint: String,
}

/// How long agents waited on the user over the range, from asking (an approval, a question, a
/// plan, a secret) to the answer. The times are in words, as the computer says them: "12s", "4m",
/// "1h 5m".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BasecampWaits {
    /// How many times they asked.
    pub asks: u32,
    pub median: String,
    pub average: String,
    pub longest: String,
    /// The threads that waited, longest in all first ([`MAX_WAITED_THREADS`] at most).
    #[serde(default)]
    pub threads: Vec<WaitedThread>,
    /// How many more there are.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub more: u32,
}

/// The most threads [`BasecampWaits::threads`] lists.
pub const MAX_WAITED_THREADS: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WaitedThread {
    pub thread_id: String,
    pub title: String,
    pub agent: AgentRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectRef>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sub_agent: bool,
    /// In all, and its longest wait.
    pub waited: String,
    pub longest: String,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::*;

    fn limit(label: &str, percent: f32, window: &str) -> UsageLimit {
        UsageLimit {
            label: label.into(),
            percent,
            resets_at: Some(1_798_400_000_000),
            window: window.into(),
            as_of: None,
        }
    }

    fn claude() -> AgentRef {
        AgentRef::new("claude-code", "Claude Code", Some("claude-code"))
    }

    fn project() -> ProjectRef {
        ProjectRef {
            id: "p1".into(),
            name: "trek-api".into(),
            hue: 212,
            monogram: "TA".into(),
            icon: None,
        }
    }

    fn model(id: &str, label: &str, fast: bool) -> ModelOption {
        ModelOption {
            id: id.into(),
            label: label.into(),
            efforts: vec!["low".into(), "high".into()],
            fast,
        }
    }

    fn snapshot() -> ServerMessage {
        let row = |id: &str, title: &str| ThreadSummary {
            id: id.into(),
            title: title.into(),
            project: project(),
            agent: claude(),
            model: Some("claude-opus-5-5".into()),
            updated_at: 1_798_380_000_000,
            ..Default::default()
        };
        ServerMessage::Snapshot(Snapshot {
            threads: vec![
                ThreadSummary {
                    fast: true,
                    ..row("t1", "Fix the flaky auth test")
                },
                ThreadSummary {
                    run_state: RunState::Failed,
                    sign_in: Some(TurnSignIn {
                        agent: "claude-code".into(),
                        label: "Sign in to Claude Code".into(),
                        hint: "Sign in to Claude Code again in Settings › Agents & Subscriptions."
                            .into(),
                    }),
                    ..row("t2", "Write the changelog")
                },
            ],
            agents: vec![AgentOption {
                key: "claude-code".into(),
                name: "Claude Code".into(),
                logo: Some("claude-code".into()),
                default_model: Some("claude-opus-5-5".into()),
                models: vec![
                    model("claude-opus-5-5", "Opus 5.5", true),
                    model("claude-sonnet-5-5", "Sonnet 5.5", false),
                ],
                icon: None,
            }],
            ..Default::default()
        })
    }

    fn approval() -> ServerMessage {
        ServerMessage::Item {
            thread_id: "t1".into(),
            item: Item {
                id: "r1".into(),
                seq: 7,
                at: None,
                body: ItemBody::Approval {
                    request_id: "r1".into(),
                    title: "Run command".into(),
                    detail: "cargo test -p auth".into(),
                    state: ApprovalState::Pending,
                    asked_by: None,
                    asked_by_trek: false,
                    session_label: None,
                    always_allow: None,
                    about: Some("Claude Code says: Run the auth tests".into()),
                },
            },
        }
    }

    fn usage() -> ServerMessage {
        ServerMessage::Usage(Usage {
            providers: vec![ProviderUsage {
                agent: claude(),
                plan: Some("Claude Max".into()),
                limits: vec![
                    limit("5-hour limit", 42., "5h"),
                    UsageLimit {
                        as_of: Some(1_798_360_000_000),
                        ..limit("Weekly · Fable", 12., "7d")
                    },
                ],
                as_of: Some(1_798_360_000_000),
                account: Some("Default".into()),
                accounts: vec![
                    AccountUsage {
                        label: "Work".into(),
                        plan: Some("Claude Team".into()),
                        limits: vec![
                            limit("5-hour limit", 91., "5h"),
                            limit("Weekly limit", 33., "7d"),
                        ],
                        as_of: Some(1_798_370_000_000),
                        ..Default::default()
                    },
                    AccountUsage {
                        label: "Side projects".into(),
                        error: Some("Not signed in".into()),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        })
    }

    fn basecamp() -> ServerMessage {
        let waited =
            |id: &str, title: &str, sub_agent: bool, waited: &str, longest: &str| WaitedThread {
                thread_id: id.into(),
                title: title.into(),
                agent: claude(),
                project: (!sub_agent).then(project),
                sub_agent,
                waited: waited.into(),
                longest: longest.into(),
            };
        ServerMessage::Basecamp(Basecamp {
            range: BasecampRange::Week,
            greeting: "Good evening, Sunday 27 December".into(),
            title: "This week's trek".into(),
            updated_at: 1_798_380_000_000,
            waits: Some(BasecampWaits {
                asks: 14,
                median: "40s".into(),
                average: "4m".into(),
                longest: "1h 5m".into(),
                threads: vec![
                    waited("t1", "Fix the flaky auth test", false, "1h 12m", "1h 5m"),
                    waited("t3", "Look for other callers", true, "<1s", "<1s"),
                ],
                more: 2,
            }),
            ..Default::default()
        })
    }

    fn settings() -> ServerMessage {
        ServerMessage::Settings(MacSettings {
            default_agent: "claude-code".into(),
            default_model: None,
            default_effort: "high".into(),
            default_access: Access::Supervised,
            follow_up: SendMode::Steer,
            notifications: NotifyMode::Banner,
            push: PushSettings {
                enabled: false,
                when: PushWhen::Away,
                server: "https://ntfy.sh".into(),
                topic: String::new(),
                topic_url: None,
                subscribe_url: None,
            },
            auto_settle_days: 3,
            theme: Theme::System,
            full_access: false,
            session_approvals: false,
            resume_interrupted: None,
            continue_on_other_account: None,
            phone_rules: None,
            send_failed_checks: None,
            stay_reachable: Some(true),
            stay_refused: true,
            last_selected: Some(true),
        })
    }

    /// What the computer sends, as `ios/TrekTests/Fixtures/catch-up-wire.jsonl` has it: both phone
    /// apps' tests read that same file, so they can't drift apart. After a change here, run with
    /// `TREK_WRITE_FIXTURES=1` to write it again.
    #[test]
    fn what_the_phones_caught_up_with_matches_their_fixture() {
        let messages = [snapshot(), approval(), usage(), basecamp(), settings()];
        let mut text = String::new();
        for m in messages {
            let line = ServerEnvelope::reply(Some("1".into()), m.clone()).to_json();
            let back: ServerEnvelope = serde_json::from_str(&line).unwrap();
            assert_eq!(back.msg, m, "{line}");
            text += &(line + "\n");
        }
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../ios/TrekTests/Fixtures/catch-up-wire.jsonl");
        if std::env::var_os("TREK_WRITE_FIXTURES").is_some() {
            std::fs::write(&path, &text).unwrap();
        }
        // A Windows checkout may have turned its line ends into CRLF.
        let kept = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        assert_eq!(
            kept, text,
            "the phones' fixture is out of date: run with TREK_WRITE_FIXTURES=1"
        );
    }

    /// From a computer before all this, and to a phone before it: nothing new is on the wire until
    /// there's something to say.
    #[test]
    fn nothing_new_is_sent_until_theres_something_to_say() {
        let usage = serde_json::to_value(ProviderUsage::default()).unwrap();
        assert!(usage.get("accounts").is_none() && usage.get("account").is_none());
        let row = serde_json::to_value(ThreadSummary::default()).unwrap();
        assert!(row.get("fast").is_none() && row.get("sign_in").is_none());
        let model = serde_json::to_value(model("m", "M", false)).unwrap();
        assert!(model.get("fast").is_none());
        let prefs = serde_json::to_value(PrefsRequest::default()).unwrap();
        assert!(prefs.get("fast").is_none());
        let old: ProviderUsage =
            serde_json::from_str(r#"{"agent":{"key":"codex","name":"Codex"}}"#).unwrap();
        assert!(old.accounts.is_empty());
    }
}
