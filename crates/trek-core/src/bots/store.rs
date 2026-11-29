//! The bots Trek knows, in `bots/bots.json` in Trek's data folder, and each one's messages and
//! activity in `bots/<id>.json`. No credential is ever written here: those are in the keychain
//! (`super::save_secret`).

use super::{Config, Message, Platform, Schedule};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The most messages kept for one bot; older ones go first.
const KEEP_MESSAGES: usize = 2000;
/// The most activity entries kept for one bot.
const KEEP_LOG: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bot {
    /// Trek's own id for it.
    pub id: String,
    pub platform: Platform,
    pub name: String,
    /// The platform's id for it (a Telegram bot's numeric id, an API bot's none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_id: Option<String>,
    /// A line about it: a username, a model.
    #[serde(default)]
    pub detail: String,
    /// A custom bot's base URL, a Grok Bot routine's webhook URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// Its one standing conversation where the platform has one (a Manus agent's main task).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<String>,
    /// The configuration as last read or set.
    #[serde(default)]
    pub config: Config,
    /// Paused: Trek doesn't read its messages or run its schedule (said where it shows).
    #[serde(default)]
    pub paused: bool,
    /// Trek's own bots: what they are and when they run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trek: Option<TrekBot>,
    /// Where polling left off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    pub created: i64,
}

impl Bot {
    pub fn new(platform: Platform, name: &str) -> Bot {
        Bot {
            id: uuid::Uuid::new_v4().simple().to_string(),
            platform,
            name: name.trim().to_string(),
            remote_id: None,
            detail: String::new(),
            endpoint: None,
            conversation: None,
            config: Config::default(),
            paused: false,
            trek: (platform == Platform::Trek).then(TrekBot::default),
            cursor: None,
            created: crate::store::now_ms(),
        }
    }
}

/// One of Trek's own bots.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrekBot {
    /// What it is ("Writer", "Release scout").
    #[serde(default)]
    pub role: String,
    /// What it always does, put before each conversation's first message.
    #[serde(default)]
    pub instructions: String,
    /// The agent it runs on (`AgentId` as a string, `claude-code`, `direct:openrouter`…); none:
    /// the default agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The folder it works in (none: a folder of its own, like a chat).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Schedule>,
    /// What a scheduled (or Run now) run is asked.
    #[serde(default)]
    pub routine: String,
    /// When it last ran on its schedule or Run now, in ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run: Option<i64>,
    /// Its conversations: Trek threads, newest last.
    #[serde(default)]
    pub threads: Vec<String>,
}

impl TrekBot {
    /// The first message of one of its conversations: who it is and its standing instructions,
    /// then what's asked. Shown in the thread as sent, so nothing is hidden from the user.
    pub fn first_message(&self, name: &str, ask: &str) -> String {
        let mut out = String::new();
        let role = self.role.trim();
        out.push_str(&match role.is_empty() {
            true => format!("You are {name}, a bot the user set up in Trek."),
            false => format!("You are {name}, a bot the user set up in Trek. Your role: {role}."),
        });
        let standing = self.instructions.trim();
        if !standing.is_empty() {
            out.push_str("\n\nStanding instructions:\n");
            out.push_str(standing);
        }
        out.push_str("\n\nNow: ");
        out.push_str(ask.trim());
        out
    }
}

/// Something that happened to a bot, for its Activity tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    pub at: i64,
    pub text: String,
    /// An error rather than a step.
    #[serde(default)]
    pub failed: bool,
}

/// A bot's messages and activity, as kept on disk.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Log {
    #[serde(default)]
    pub messages: Vec<Message>,
    #[serde(default)]
    pub activity: Vec<LogEntry>,
    /// Conversations whose newest message the user has seen, by id, with that message's time.
    #[serde(default)]
    pub seen: std::collections::BTreeMap<String, i64>,
    /// Where each conversation left off on the platform (an API's last response id).
    #[serde(default)]
    pub cursors: std::collections::BTreeMap<String, String>,
}

impl Log {
    /// Take in `messages`, skipping any already here (same conversation and id).
    pub fn add_messages(&mut self, messages: impl IntoIterator<Item = Message>) -> usize {
        let mut added = 0;
        for m in messages {
            if !m.id.is_empty()
                && self
                    .messages
                    .iter()
                    .any(|o| o.id == m.id && o.conversation == m.conversation)
            {
                continue;
            }
            self.messages.push(m);
            added += 1;
        }
        self.messages.sort_by_key(|m| m.at);
        if self.messages.len() > KEEP_MESSAGES {
            let extra = self.messages.len() - KEEP_MESSAGES;
            self.messages.drain(..extra);
        }
        added
    }

    pub fn note(&mut self, text: impl Into<String>, failed: bool) {
        self.activity.push(LogEntry {
            at: crate::store::now_ms(),
            text: crate::scrub::redact_secrets(&text.into()),
            failed,
        });
        if self.activity.len() > KEEP_LOG {
            let extra = self.activity.len() - KEEP_LOG;
            self.activity.drain(..extra);
        }
    }

    /// The conversations, newest first: (id, title, time of its newest message).
    pub fn conversations(&self) -> Vec<(String, String, i64)> {
        let mut out: Vec<(String, String, i64)> = vec![];
        for m in &self.messages {
            match out.iter_mut().find(|(id, _, _)| *id == m.conversation) {
                Some(c) => {
                    c.2 = c.2.max(m.at);
                    if let super::Author::Person(name) = &m.author
                        && c.1.is_empty()
                    {
                        c.1 = name.clone();
                    }
                }
                None => out.push((
                    m.conversation.clone(),
                    match &m.author {
                        super::Author::Person(name) => name.clone(),
                        _ => String::new(),
                    },
                    m.at,
                )),
            }
        }
        out.sort_by_key(|c| std::cmp::Reverse(c.2));
        out
    }

    /// Whether someone else's message waits for an answer: the newest in a conversation is from
    /// a person, and the user hasn't seen it.
    pub fn waiting(&self) -> Vec<String> {
        self.conversations()
            .into_iter()
            .filter(|(id, _, at)| {
                let newest = self.messages.iter().rev().find(|m| &m.conversation == id);
                newest.is_some_and(|m| matches!(m.author, super::Author::Person(_)))
                    && self.seen.get(id).is_none_or(|seen| seen < at)
            })
            .map(|(id, _, _)| id)
            .collect()
    }

    /// A conversation's messages, oldest first.
    pub fn conversation(&self, id: &str) -> Vec<Message> {
        self.messages
            .iter()
            .filter(|m| m.conversation == id)
            .cloned()
            .collect()
    }

    pub fn mark_seen(&mut self, conversation: &str) {
        if let Some(at) = self
            .messages
            .iter()
            .filter(|m| m.conversation == conversation)
            .map(|m| m.at)
            .max()
        {
            self.seen.insert(conversation.to_string(), at);
        }
    }
}

pub fn dir() -> PathBuf {
    crate::paths::data_dir().join("bots")
}

fn list_path() -> PathBuf {
    dir().join("bots.json")
}

fn log_path(id: &str) -> PathBuf {
    // Ids are Trek's own hex; anything else is refused a path of its own.
    let safe: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    dir().join(format!("{safe}.json"))
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    bots: Vec<Bot>,
}

/// Every bot Trek knows, in the order they were added.
pub fn load() -> Vec<Bot> {
    std::fs::read(list_path())
        .ok()
        .and_then(|b| serde_json::from_slice::<File>(&b).ok())
        .map(|f| f.bots)
        .unwrap_or_default()
}

pub fn save(bots: &[Bot]) -> std::io::Result<()> {
    write(
        &list_path(),
        &serde_json::to_vec_pretty(&File {
            bots: bots.to_vec(),
        })?,
    )
}

pub fn load_log(id: &str) -> Log {
    std::fs::read(log_path(id))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save_log(id: &str, log: &Log) -> std::io::Result<()> {
    write(&log_path(id), &serde_json::to_vec(log)?)
}

/// Forget a bot: its record, its log, and its credential in the keychain.
pub fn remove(bots: &mut Vec<Bot>, id: &str) -> std::io::Result<()> {
    bots.retain(|b| b.id != id);
    let _ = std::fs::remove_file(log_path(id));
    super::delete_secret(id);
    save(bots)
}

fn write(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::super::Author;
    use super::*;

    fn msg(id: &str, conv: &str, author: Author, at: i64) -> Message {
        Message {
            id: id.into(),
            conversation: conv.into(),
            author,
            text: "hi".into(),
            at,
            attachments: vec![],
        }
    }

    #[test]
    fn a_message_already_kept_isnt_kept_twice() {
        let mut log = Log::default();
        assert_eq!(log.add_messages([msg("1", "c", Author::Bot, 1)]), 1);
        assert_eq!(
            log.add_messages([msg("1", "c", Author::Bot, 1), msg("1", "d", Author::Bot, 2)]),
            1
        );
        assert_eq!(log.messages.len(), 2);
    }

    #[test]
    fn a_persons_unseen_message_waits_until_seen_or_answered() {
        let mut log = Log::default();
        log.add_messages([msg("1", "c", Author::Person("Ana".into()), 10)]);
        assert_eq!(log.waiting(), ["c"]);
        assert_eq!(log.conversations()[0].1, "Ana");
        log.mark_seen("c");
        assert!(log.waiting().is_empty());
        log.add_messages([msg("2", "c", Author::Person("Ana".into()), 20)]);
        assert_eq!(log.waiting(), ["c"]);
        log.add_messages([msg("3", "c", Author::You, 30)]);
        assert!(log.waiting().is_empty());
    }

    #[test]
    fn the_first_message_says_who_the_bot_is_then_the_ask() {
        let t = TrekBot {
            role: "Release scout".into(),
            instructions: "Check the changelog.".into(),
            ..Default::default()
        };
        let m = t.first_message("Scout", "  What shipped today?  ");
        assert!(m.starts_with(
            "You are Scout, a bot the user set up in Trek. Your role: Release scout."
        ));
        assert!(m.contains("Standing instructions:\nCheck the changelog."));
        assert!(m.ends_with("\n\nNow: What shipped today?"));
    }

    #[test]
    fn a_log_path_never_leaves_the_bots_folder() {
        assert!(log_path("../../etc/passwd").starts_with(dir()));
        assert_eq!(log_path("../x").file_name().unwrap(), "x.json");
    }

    #[test]
    fn records_hold_no_credential() {
        let bot = Bot::new(Platform::Telegram, " Helper ");
        assert_eq!(bot.name, "Helper");
        let json = serde_json::to_string(&bot).unwrap();
        assert!(!json.contains("secret") && !json.contains("token"));
        assert_eq!(serde_json::from_str::<Bot>(&json).unwrap(), bot);
    }
}
