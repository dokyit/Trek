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
    /// Its picture (none: one of Trek's characters, picked by its id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<Avatar>,
    /// A chat app's bot: who may reach it and which Trek bot answers them (`super::gateway`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<super::gateway::Link>,
    /// The relay its answers come back through, when the user turned replies on
    /// (`super::reply`): the address only. Its topic and token are in the keychain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replies: Option<String>,
    /// Runs sent with the current reply route. IDs only; no topic or token is persisted here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reply_events: Vec<String>,
}

/// A bot's picture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "kind", content = "value")]
pub enum Avatar {
    /// One of Trek's characters, 1 to `super::PALS`.
    Pal(u8),
    /// An image the user picked, copied into the bots folder (`avatar_path`).
    Image(PathBuf),
}

impl Avatar {
    /// The character a bot without a picture gets: the same one every time, from its id.
    pub fn for_id(id: &str) -> Avatar {
        let n = id
            .bytes()
            .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
        Avatar::Pal((n % super::PALS as u32) as u8 + 1)
    }

    /// A character Trek ships, kept in range (a file from a later Trek may name one this doesn't).
    pub fn pal(n: u8) -> Avatar {
        Avatar::Pal(n.clamp(1, super::PALS))
    }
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
            avatar: None,
            link: None,
            replies: None,
            reply_events: vec![],
        }
    }

    /// Its picture: the one set, else its own character.
    pub fn avatar(&self) -> Avatar {
        match &self.avatar {
            Some(Avatar::Pal(n)) => Avatar::pal(*n),
            Some(a) => a.clone(),
            None => Avatar::for_id(&self.id),
        }
    }

    /// The line under its name: a Trek bot's role, else what the platform says it is.
    pub fn role(&self) -> String {
        match &self.trek {
            Some(t) if !t.role.trim().is_empty() => t.role.trim().to_string(),
            _ => self.detail.clone(),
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
    /// How hard it thinks (`Effort::as_str`); none: the agent's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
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
    /// A lead: in a group chat, what the user says without `@` goes to it, and it splits bigger
    /// requests into parts for the others (`super::group`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lead: bool,
    /// Its own access level, connections and rules (`super::access`). `None`: made before bots
    /// had access of their own; the app moves it to the safe set when it loads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access: Option<super::access::Access>,
}

impl TrekBot {
    /// The first message of one of its conversations: who it is and its standing instructions,
    /// then what's asked. Shown in the thread as sent, so nothing is hidden from the user.
    pub fn first_message(&self, name: &str, ask: &str) -> String {
        self.first_message_remembering(name, "", ask)
    }

    /// `first_message`, with what the bot remembers (`super::memory::Memory::brief`) after its
    /// standing instructions, and how it keeps more.
    pub fn first_message_remembering(&self, name: &str, memory: &str, ask: &str) -> String {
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
        if !memory.trim().is_empty() {
            out.push_str("\n\n");
            out.push_str(memory.trim_end());
        }
        out.push_str("\n\n");
        out.push_str(super::memory::HOW);
        out.push_str(NOW);
        out.push_str(ask.trim());
        out
    }

    /// What the user asked in a message `first_message` wrote: the ask without who the bot is
    /// (any other message as it is).
    pub fn asked(text: &str) -> &str {
        match text.starts_with("You are ") {
            true => text.split_once(NOW).map_or(text, |(_, ask)| ask),
            false => text,
        }
    }
}

/// Where `TrekBot::first_message` turns from who the bot is to what's asked.
const NOW: &str = "\n\nNow: ";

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

    /// How many messages the user hasn't seen: the bot's and other people's, newer than what they
    /// last saw of each conversation.
    pub fn unread(&self) -> usize {
        self.messages
            .iter()
            .filter(|m| m.author != super::Author::You)
            .filter(|m| self.seen.get(&m.conversation).is_none_or(|s| m.at > *s))
            .count()
    }

    /// The newest message, any conversation.
    pub fn newest(&self) -> Option<&Message> {
        self.messages.iter().max_by_key(|m| m.at)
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

/// Where a picture the user picked for bot `id` is kept: in the bots folder, by its id alone.
pub fn avatar_path(id: &str, ext: &str) -> PathBuf {
    let safe: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let ext: String = ext
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(5)
        .collect::<String>()
        .to_ascii_lowercase();
    dir().join("avatars").join(format!("{safe}.{ext}"))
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
    super::memory::remove(id);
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
    fn the_first_message_carries_what_the_bot_remembers() {
        let t = TrekBot::default();
        let m = t.first_message_remembering("Quill", "What you remember:\n- short notes\n", "Go");
        assert!(m.contains("What you remember:\n- short notes\n\nTo remember something"));
        assert_eq!(TrekBot::asked(&m), "Go");
        assert!(t.first_message("Quill", "Go").contains("Remember:"));
    }

    #[test]
    fn the_ask_is_shown_without_who_the_bot_is() {
        let t = TrekBot {
            role: "Writer".into(),
            instructions: "Short.".into(),
            ..Default::default()
        };
        let first = t.first_message("Quill", "Draft the launch post");
        assert_eq!(TrekBot::asked(&first), "Draft the launch post");
        assert_eq!(TrekBot::asked("And shorter"), "And shorter");
        // Someone typing the words is shown as typed.
        assert_eq!(TrekBot::asked("Now: hi"), "Now: hi");
    }

    #[test]
    fn a_bot_keeps_its_character_and_one_from_a_later_trek_is_kept_in_range() {
        let bot = Bot::new(Platform::Trek, "Pip");
        assert_eq!(bot.avatar(), bot.avatar());
        assert!(matches!(bot.avatar(), Avatar::Pal(n) if (1..=super::super::PALS).contains(&n)));
        let mut later = bot.clone();
        later.avatar = Some(Avatar::Pal(40));
        assert_eq!(later.avatar(), Avatar::Pal(super::super::PALS));
        let json = serde_json::to_string(&later).unwrap();
        assert_eq!(serde_json::from_str::<Bot>(&json).unwrap(), later);
    }

    #[test]
    fn unread_counts_what_came_in_since_it_was_seen() {
        let mut log = Log::default();
        log.add_messages([
            msg("1", "c", Author::You, 1),
            msg("2", "c", Author::Bot, 2),
            msg("3", "d", Author::Person("Bo".into()), 3),
        ]);
        assert_eq!(log.unread(), 2);
        log.mark_seen("c");
        assert_eq!(log.unread(), 1);
        assert_eq!(log.newest().map(|m| m.id.as_str()), Some("3"));
    }

    #[test]
    fn a_picked_picture_stays_in_the_bots_folder() {
        let p = avatar_path("../ab", "../PNG");
        assert!(p.starts_with(dir()));
        assert_eq!(p.file_name().unwrap(), "ab.png");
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
