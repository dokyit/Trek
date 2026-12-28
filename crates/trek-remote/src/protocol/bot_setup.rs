//! A bot set up from a phone as on the computer: every kind New bot offers with what it needs to
//! be given (`bot_kinds`, and the fields it adds to `bot_hire`), and a change to one of Trek's own
//! bots (`bot_edit`). Feature `bot_setup`.
//!
//! What a bot may do isn't changed here: its level, its connections and its rules are read on its
//! page and set on the computer. A new bot is given at most what its kind offers.
//!
//! `ios/TrekTests/Fixtures/bot-setup-wire.jsonl` has an example of all of it, written by the test
//! below and read by the tests of both phone apps.

use super::{BotMay, BotRole};
use serde::{Deserialize, Serialize};

/// The reply to `bot_kinds`: what New bot lists, in its order.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BotKinds {
    #[serde(default)]
    pub kinds: Vec<BotKind>,
}

/// A kind of bot: a role to start from, all of which can be changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotKind {
    #[serde(flatten)]
    pub role: BotRole,
    /// The character one made now gets, where another bot has the kind's own already: what its
    /// form shows until another is picked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free: Option<u8>,
    /// The group it's listed in, by when it works: "On a schedule". None for Your own, which
    /// comes last with nothing over it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// The same about this one: "Mondays at 09:00".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub runs: String,
    /// What its form starts with, as `bot_hire` takes them.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub schedule: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub routine: String,
    /// What it has to be given before it can work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs: Option<BotNeeds>,
    /// What it can be given, by a switch each. Of a kind that needs `mail`, one at most.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gives: Vec<BotGive>,
    /// Why there's nothing to give it yet: "It needs a Gmail account you've added to Trek."
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing: Option<String>,
    /// What it may do from the start, in the computer's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub may: Option<BotMay>,
    /// What it does with its work, whatever it may do (the upkeep jobs').
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotNeeds {
    /// One of the user's mailboxes, and whose emails or what about start it (`people`, `about`).
    Mail,
    /// The CV, the job search, the GitHub profile: its `gives`.
    Career,
    /// A project of the snapshot that `is_repo` (`project_id`).
    Project,
}

/// Something a new bot can be given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotGive {
    /// What `bot_hire`'s `gives` names it by.
    pub key: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Its switch starts on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on: bool,
}

/// What a bot's page says beside what it shows, for a form to change it
/// ([`super::BotPage::edit`]). Its instructions, routine and memory are on the page already.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BotEditable {
    pub name: String,
    #[serde(default)]
    pub role: String,
    /// The key of the agent it runs on; none: the default agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// Its character's number, as [`BotRole::pal`]. None: it has a picture of the user's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pal: Option<u8>,
    /// As `bot_edit` takes it ("daily 09:00"); empty: none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub schedule: String,
    /// The page has only the start of these ("instructions", "routine"), so they're changed on
    /// the computer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cut: Vec<String>,
    /// Why only its memory can be changed now: "It runs on Studio. Bring it back to change it."
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed: Option<String>,
}

/// `bot_edit`: change one of Trek's own bots, answered with its `bot_page`. What isn't said stays
/// as it is; when one part can't be done, none of it is.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BotEditRequest {
    pub bot_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
    /// One of `bots`' `agents`; empty: the default agent. Another agent starts on its own default
    /// model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// As `bot_hire` takes it; empty: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routine: Option<String>,
    /// Another character: 1 to 8, or 9 to 16 for the same ones plain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pal: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<BotMemoryEdit>,
}

/// A change to what a bot remembers, by its notes' ids ([`super::BotNote::id`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BotMemoryEdit {
    Add { text: String },
    Change { note_id: String, text: String },
    Pin { note_id: String, pinned: bool },
    Forget { note_id: String },
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::*;

    fn role(key: &str, title: &str, name: &str, pal: u8) -> BotRole {
        BotRole {
            key: key.into(),
            title: title.into(),
            blurb: "What it does, in a line.".into(),
            name: name.into(),
            pal,
            instructions: "What it always does.".into(),
        }
    }

    fn give(key: &str, title: &str, note: &str, on: bool) -> BotGive {
        BotGive {
            key: key.into(),
            title: title.into(),
            note: note.into(),
            on,
        }
    }

    fn kinds() -> BotKinds {
        let plain = |role: BotRole, when: Option<&str>, runs: &str| BotKind {
            role,
            free: None,
            when: when.map(str::to_string),
            runs: runs.into(),
            schedule: String::new(),
            routine: String::new(),
            needs: None,
            gives: vec![],
            missing: None,
            may: Some(BotMay {
                level: "Supervised".into(),
                words: "Asks before edits and commands".into(),
                ..Default::default()
            }),
            ends: None,
        };
        BotKinds {
            kinds: vec![
                BotKind {
                    schedule: "mondays 09:00".into(),
                    routine: "Find one flaky test and fix its cause.".into(),
                    needs: Some(BotNeeds::Project),
                    may: Some(BotMay {
                        level: "Auto".into(),
                        words: "Works on its own".into(),
                        ..Default::default()
                    }),
                    ends: Some("Opens one draft pull request at most.".into()),
                    ..plain(
                        role("flaky", "Fix flaky tests", "Cedar", 6),
                        Some("On a schedule"),
                        "Mondays at 09:00",
                    )
                },
                BotKind {
                    free: Some(7),
                    needs: Some(BotNeeds::Mail),
                    gives: vec![give(
                        "gmail",
                        "ana@example.com",
                        "Reads mail and writes drafts, never sends",
                        false,
                    )],
                    ..plain(
                        role("inbox", "Inbox helper", "Briar", 4),
                        Some("When an email comes in"),
                        "When an email you're waiting for comes in",
                    )
                },
                BotKind {
                    needs: Some(BotNeeds::Career),
                    gives: vec![
                        give("trek-cv", "CV", "Reads the CV you keep here", true),
                        give("trek-jobs", "Job search", "Searches the web for jobs", true),
                    ],
                    ..plain(
                        role("career", "Career", "Rowan", 5),
                        Some("When you ask"),
                        "When you ask",
                    )
                },
                plain(
                    role("own", "Your own", "Pebble", 3),
                    None,
                    "When you ask, or on a schedule you set",
                ),
            ],
        }
    }

    fn requests() -> Vec<ClientMessage> {
        let id = || "b1".to_string();
        let edit = |memory| {
            ClientMessage::BotEdit(BotEditRequest {
                bot_id: id(),
                memory: Some(memory),
                ..Default::default()
            })
        };
        vec![
            ClientMessage::BotKinds,
            ClientMessage::BotHire(BotHireRequest {
                role_key: "flaky".into(),
                name: "Cedar".into(),
                schedule: "mondays 09:00".into(),
                project_id: Some("p1".into()),
                ..Default::default()
            }),
            ClientMessage::BotHire(BotHireRequest {
                role_key: "inbox".into(),
                name: "Briar".into(),
                gives: vec!["gmail".into()],
                pal: Some(4),
                picked: true,
                people: "ben@example.com".into(),
                about: "invoice, contract".into(),
                ..Default::default()
            }),
            ClientMessage::BotEdit(BotEditRequest {
                bot_id: id(),
                name: Some("Quill".into()),
                role: Some("Docs and notes".into()),
                instructions: Some("Keep the README current.".into()),
                agent: Some("codex".into()),
                schedule: Some("daily 09:00".into()),
                routine: Some("Look for what changed.".into()),
                pal: Some(14),
                memory: None,
            }),
            // Empty isn't missing: the default agent, and no schedule.
            ClientMessage::BotEdit(BotEditRequest {
                bot_id: id(),
                agent: Some(String::new()),
                schedule: Some(String::new()),
                ..Default::default()
            }),
            edit(BotMemoryEdit::Add {
                text: "Short lists".into(),
            }),
            edit(BotMemoryEdit::Change {
                note_id: "n1".into(),
                text: "Shorter lists".into(),
            }),
            edit(BotMemoryEdit::Pin {
                note_id: "n1".into(),
                pinned: true,
            }),
            edit(BotMemoryEdit::Forget {
                note_id: "n1".into(),
            }),
        ]
    }

    fn page() -> BotPage {
        BotPage {
            bot_id: "b1".into(),
            instructions: "Keep the README current.".into(),
            schedule: Some("every day at 09:00".into()),
            routine: "Look for what changed.".into(),
            memory: vec![BotNote {
                id: Some("n1".into()),
                text: "Short lists".into(),
                at: 1_766_400_000_000,
                pinned: true,
            }],
            edit: Some(BotEditable {
                name: "Quill".into(),
                role: "Docs and notes".into(),
                agent: Some("codex".into()),
                pal: Some(6),
                schedule: "daily 09:00".into(),
                cut: vec!["routine".into()],
                fixed: Some("It runs on Studio. Bring it back to change it.".into()),
            }),
            ..Default::default()
        }
    }

    /// What the phones send, then what they read, a line each.
    #[test]
    fn setting_up_a_bot_matches_its_fixture() {
        let mut lines: Vec<String> = requests()
            .into_iter()
            .enumerate()
            .map(|(i, msg)| {
                let id = Some((i + 1).to_string());
                let line = serde_json::to_string(&ClientEnvelope { id, msg }).unwrap();
                let back: ClientEnvelope = serde_json::from_str(&line).unwrap();
                assert_eq!(serde_json::to_string(&back).unwrap(), line);
                line
            })
            .collect();
        for msg in [
            ServerMessage::BotKinds(kinds()),
            ServerMessage::BotPage(page()),
        ] {
            let line = ServerEnvelope::reply(Some("1".into()), msg).to_json();
            let back: ServerEnvelope = serde_json::from_str(&line).unwrap();
            assert_eq!(back.to_json(), line);
            lines.push(line);
        }
        let text = lines.join("\n") + "\n";
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../ios/TrekTests/Fixtures/bot-setup-wire.jsonl");
        if std::env::var_os("TREK_WRITE_FIXTURES").is_some() {
            std::fs::write(&path, &text).unwrap();
        }
        let kept = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(
            kept.replace("\r\n", "\n"),
            text,
            "run this test with TREK_WRITE_FIXTURES=1 to write it again"
        );
    }

    /// A phone from before says none of it, and an older computer's page has nothing to change.
    #[test]
    fn what_was_said_before_still_reads() {
        let old = r#"{"type":"bot_hire","id":"1","role_key":"docs","name":"Quill"}"#;
        let env: ClientEnvelope = serde_json::from_str(old).unwrap();
        let ClientMessage::BotHire(req) = env.msg else {
            panic!()
        };
        assert!(req.project_id.is_none() && req.gives.is_empty());
        assert!(req.people.is_empty() && req.about.is_empty() && !req.picked);
        let page: BotPage =
            serde_json::from_str(r#"{"bot_id":"b1","memory":[{"text":"x","at":1}]}"#).unwrap();
        assert!(page.edit.is_none() && page.memory[0].id.is_none());
        assert!(!serde_json::to_string(&page).unwrap().contains("\"id\""));
    }
}
