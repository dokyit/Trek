//! The bots Trek knows, in `bots/bots.json` in Trek's data folder, and each one's messages and
//! activity in `bots/<id>.json`. No credential is ever written here: those are in the keychain
//! (`super::set_secret`).

use super::{Config, Message, Platform, Schedule};
use crate::unread_file::{self, keep, readable};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use trek_i18n::Said;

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
    /// Muse: what it may do in Trek (`super::muse_control`). Its keys are in the keychain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<super::muse_control::Control>,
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
    /// A look no bot has yet, `preferred` first: the eight characters dressed, then plain. Once
    /// all sixteen are taken, `preferred` again.
    pub fn available(bots: &[Bot], preferred: u8) -> Self {
        let (first, _) = Self::look(preferred);
        [true, false]
            .into_iter()
            .flat_map(|dressed| {
                (0..super::PALS)
                    .map(move |i| Self::dress((first - 1 + i) % super::PALS + 1, dressed))
            })
            .find(|look| {
                !bots
                    .iter()
                    .any(|b| b.avatar.is_some() && b.avatar() == *look)
            })
            .unwrap_or(Self::dress(first, true))
    }

    /// Resolve old missing avatars once, reserving all existing choices first.
    pub fn assign_missing(bots: &mut [Bot]) -> bool {
        let mut changed = false;
        for i in 0..bots.len() {
            if bots[i].avatar.is_none() {
                let Self::Pal(seed) = Self::for_id(&bots[i].id) else {
                    unreachable!()
                };
                bots[i].avatar = Some(Self::available(bots, seed));
                changed = true;
            }
        }
        changed
    }

    /// The character a bot without a picture gets: the same one every time, from its id.
    pub fn for_id(id: &str) -> Avatar {
        let n = id
            .bytes()
            .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
        Avatar::Pal((n % super::PALS as u32) as u8 + 1)
    }

    /// A character Trek ships, kept in range (a file from a later Trek may name one this doesn't).
    /// A drawn bot's old shape and colour (128..192) becomes the character nearest to it.
    pub fn pal(n: u8) -> Avatar {
        Avatar::Pal(match n {
            128..192 => Self::nearest((n - 128) % 8, (n - 128) / 8),
            n if (1..=2 * super::PALS).contains(&n) => n,
            n => n.clamp(1, super::PALS),
        })
    }

    /// Character `character` (1 to `PALS`) in its own thing (a scarf, a bow, glasses) or plain.
    /// Dressed is the character's old number, so saved bots and phones mean the same one.
    pub fn dress(character: u8, dressed: bool) -> Avatar {
        let n = character.clamp(1, super::PALS);
        Avatar::Pal(if dressed { n } else { n + super::PALS })
    }

    /// Which character `n` is (1 to `PALS`), and whether it's dressed.
    pub fn look(n: u8) -> (u8, bool) {
        let Avatar::Pal(n) = Self::pal(n) else {
            unreachable!()
        };
        ((n - 1) % super::PALS + 1, n <= super::PALS)
    }

    /// The character nearest to a drawn bot's shape and colour. The colour decides, as it's what a
    /// bot is known by in the list; its shape does where that's closer.
    fn nearest(shape: u8, colour: u8) -> u8 {
        const POINTED_EARS: u8 = 4;
        const SPINY: u8 = 7;
        match (colour, shape) {
            // Lavender.
            (0, _) => 1,
            // Mint.
            (1, _) => 2,
            // Rose.
            (2, _) => 3,
            // Sky.
            (3, _) => 4,
            // Pear.
            (4, _) => 5,
            // Butter: the fox's warm coat where the ears are a fox's, else the bear's.
            (5, POINTED_EARS) => 8,
            (5, _) => 6,
            // Lagoon.
            (6, _) => 7,
            // Lilac: the spiny one was number 8 and stays it, else the kitten's lavender.
            (_, SPINY) => 8,
            _ => 1,
        }
    }
}

impl Bot {
    /// Everything kept for it in the credential store, by name: not every store can list what
    /// it holds, and "Delete all Trek data" leaves none of it.
    pub fn secret_accounts(&self) -> Vec<String> {
        let mut all = vec![
            super::secret_account(&self.id),
            super::reply_account(&self.id),
            super::muse_control::account(&self.id),
        ];
        let school = self.trek.iter().filter_map(|t| t.school.as_ref());
        let feeds = school.flat_map(|s| &s.feeds);
        all.extend(feeds.map(|f| crate::ground::feeds::account(&f.id)));
        all
    }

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
            control: None,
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
    /// Each of its conversations gets a git worktree of its own off `project`, so it never works
    /// among the owner's changes (`super::upkeep`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub worktree: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Schedule>,
    /// Its schedule while another computer runs it (`schedule` is none then).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub away: Option<super::away::Was>,
    /// Its newest runs on other computers, for its chat: threads there, by their ids here. Those
    /// where its schedule is now aren't in it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ran_there: Vec<String>,
    /// What a scheduled (or Run now) run is asked.
    #[serde(default)]
    pub routine: String,
    /// When it last ran on its schedule or Run now, in ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run: Option<i64>,
    /// Its conversations: Trek threads, newest last.
    #[serde(default)]
    pub threads: Vec<String>,
    /// Those of them that someone other than the owner has written in, from a chat app or through
    /// a plugin: no secret is the bot's to use there unasked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<String>,
    /// A lead: in a group chat, what the user says without `@` goes to it, and it splits bigger
    /// requests into parts for the others (`super::group`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lead: bool,
    /// Its own access level, connections and rules (`super::access`). `None`: made before bots
    /// had access of their own; the app moves it to the safe set when it loads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access: Option<super::access::Access>,
    /// The school calendars it was given (`crate::ground::feeds`): their names, never their
    /// addresses, which are in the Keychain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub school: Option<crate::ground::feeds::School>,
    /// It was made from the Career template, or had something of it once: its settings offer the
    /// CV, the GitHub profile and the job search. What it may use of them is in `access`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub career: bool,
    /// The weekly check of the owner's profiles against their CV (docs/career.md), while it's on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weekly: Option<Weekly>,
    /// What it starts work on by itself when it happens (`super::events`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub events: Option<super::events::Events>,
}

impl TrekBot {
    /// Whether it has anything to do with its owner's career (docs/career.md): what it was given
    /// before there was a template for it counts as well.
    pub fn has_career(&self) -> bool {
        self.career || self.weekly.is_some() || self.access.as_ref().is_some_and(crate::desk::any)
    }
}

/// When the weekly check runs. It's a routine beside the bot's own, started by the same tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Weekly {
    pub schedule: Schedule,
    /// When it last ran, or was turned on.
    pub last: i64,
}

impl Weekly {
    /// Mondays at nine, from `now` on.
    pub fn from(now: i64) -> Weekly {
        Weekly {
            schedule: Schedule::Week {
                day: 0,
                hour: 9,
                minute: 0,
            },
            last: now,
        }
    }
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
    #[serde(flatten)]
    pub text: Said,
    /// An error rather than a step.
    #[serde(default)]
    pub failed: bool,
    /// One of many like it (what Muse only looked at): it makes room before the rest do.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub minor: bool,
    /// What puts back the change this is of, where one can.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<super::muse_control::Undo>,
    /// And it has been put back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub undone: bool,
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

    pub fn note(&mut self, text: impl Into<Said>, failed: bool) {
        self.add_note(text.into(), failed, false, None);
    }

    /// [`Self::note`] of a change that `undo` puts back.
    pub fn note_change(&mut self, text: impl Into<Said>, undo: Option<super::muse_control::Undo>) {
        self.add_note(text.into(), false, false, undo);
    }

    /// [`Self::note`] of something minor ([`LogEntry::minor`]).
    pub fn note_minor(&mut self, text: impl Into<Said>, failed: bool) {
        self.add_note(text.into(), failed, true, None);
    }

    fn add_note(
        &mut self,
        text: Said,
        failed: bool,
        minor: bool,
        undo: Option<super::muse_control::Undo>,
    ) {
        self.activity.push(LogEntry {
            at: crate::store::now_ms(),
            text: text.rewritten(crate::scrub::redact_secrets),
            failed,
            minor,
            undo,
            undone: false,
        });
        while self.activity.len() > KEEP_LOG {
            let oldest = self.activity.iter().position(|e| e.minor).unwrap_or(0);
            self.activity.remove(oldest);
        }
    }

    /// The newest `most` of its activity, newest first: no more than half of them minor while
    /// there's anything else to show.
    pub fn recent_activity(&self, most: usize) -> Vec<LogEntry> {
        let others = self.activity.iter().filter(|e| !e.minor).count();
        let mut room = most - others.min(most / 2);
        (self.activity.iter().rev())
            .filter(|e| {
                let shown = !e.minor || room > 0;
                room -= (e.minor && shown) as usize;
                shown
            })
            .take(most)
            .cloned()
            .collect()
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

/// Every bot Trek knows, in the order they were added. Where one can't be read (a newer Trek wrote
/// it, or the file is damaged), the others are here all the same, and the file as it was is kept
/// beside this one, as the next save writes over it.
pub fn load() -> Vec<Bot> {
    load_whole().0
}

/// [`load`], and whether that's all of them.
pub fn load_whole() -> (Vec<Bot>, bool) {
    let path = list_path();
    let Some(bytes) = unread_file::open(&path, YOURS) else {
        return (vec![], may_save().is_ok());
    };
    let (bots, whole) = read(&bytes);
    if !whole {
        keep(&path, &bytes, YOURS);
    }
    (bots, whole)
}

/// The bots in the file, for someone who won't save them: whether it may be written over stays as it
/// is (`unread_file`).
pub fn peek() -> Vec<Bot> {
    std::fs::read(list_path()).map_or(vec![], |bytes| read(&bytes).0)
}

/// Whether the list may be saved: an error where what's in its file would be lost.
pub fn may_save() -> std::io::Result<()> {
    unread_file::may_save(&list_path())
}

/// Whose files these are, for the user.
pub(super) const YOURS: &str = "your bots";

/// The bots in `bytes`, and whether that's all of them.
fn read(bytes: &[u8]) -> (Vec<Bot>, bool) {
    match serde_json::from_slice::<File>(bytes) {
        Ok(file) => (file.bots, true),
        Err(_) => (readable(bytes, Some("bots")), false),
    }
}

pub fn save(bots: &[Bot]) -> std::io::Result<()> {
    save_as(bots, false)
}

/// [`save`], on the disk when this returns: another computer acts on it.
pub fn save_for_certain(bots: &[Bot]) -> std::io::Result<()> {
    save_as(bots, true)
}

fn save_as(bots: &[Bot], certain: bool) -> std::io::Result<()> {
    write(
        &list_path(),
        &serde_json::to_vec_pretty(&File {
            bots: bots.to_vec(),
        })?,
        certain,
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

/// What bot `id` said and did. Where some of it can't be read, the rest is here, and the file as it
/// was is kept beside this one, as the next save writes over it.
pub fn load_log(id: &str) -> Log {
    load_log_from(&log_path(id))
}

fn load_log_from(path: &std::path::Path) -> Log {
    let Some(bytes) = unread_file::open(path, YOURS) else {
        return Log::default();
    };
    let (log, whole) = read_log(&bytes);
    if !whole {
        keep(path, &bytes, YOURS);
    }
    log
}

/// The log in `bytes`, and whether that's all of it.
fn read_log(bytes: &[u8]) -> (Log, bool) {
    if let Ok(log) = serde_json::from_slice(bytes) {
        return (log, true);
    }
    let file: Value = serde_json::from_slice(bytes).unwrap_or_default();
    let map = |key: &str| file[key].as_object().cloned().unwrap_or_default();
    let log = Log {
        messages: readable(bytes, Some("messages")),
        activity: readable(bytes, Some("activity")),
        seen: (map("seen").into_iter())
            .filter_map(|(id, at)| Some((id, at.as_i64()?)))
            .collect(),
        cursors: (map("cursors").into_iter())
            .filter_map(|(id, at)| Some((id, at.as_str()?.to_string())))
            .collect(),
    };
    (log, false)
}

pub fn save_log(id: &str, log: &Log) -> std::io::Result<()> {
    write(&log_path(id), &serde_json::to_vec(log)?, false)
}

/// Forget a bot: its record, its log, and its credential, which is out of the keychain once
/// `super::store_keys` has run. The caller saves the list, and then forgets what it learned
/// (`super::memory::remove`).
pub fn remove(bots: &mut Vec<Bot>, id: &str) {
    bots.retain(|b| b.id != id);
    let _ = std::fs::remove_file(log_path(id));
    unread_file::forget(&log_path(id));
    super::forget_keys(id);
    crate::desk::store::remove(id);
}

/// `certain`: on the disk before it takes the old one's place, and by its name when this returns
/// (`crate::durable`).
pub(super) fn write(path: &std::path::Path, bytes: &[u8], certain: bool) -> std::io::Result<()> {
    unread_file::may_save(path)?;
    if let Some(parent) = path.parent() {
        match certain {
            true => crate::durable::make_folder(parent)?,
            false => std::fs::create_dir_all(parent)?,
        }
    }
    let tmp = path.with_extension("json.tmp");
    let mut file = std::fs::File::create(&tmp)?;
    std::io::Write::write_all(&mut file, bytes)?;
    if certain {
        file.sync_all()?;
    }
    drop(file);
    match certain {
        true => crate::durable::rename(&tmp, path),
        false => std::fs::rename(&tmp, path),
    }
}

#[cfg(test)]
mod tests {
    use super::super::Author;
    use super::*;

    /// The new file's name is on the disk too before a save is said to be certain: in a folder that
    /// can't be read, nobody can see to that.
    #[cfg(unix)]
    #[test]
    fn a_save_is_certain_only_once_its_name_is() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("trek-certain-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let mode = |m| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(m)).unwrap();
        let path = dir.join("b.json");
        write(&path, b"1", true).unwrap();
        mode(0o300);
        // Root may do anything.
        if std::fs::File::open(&dir).is_err() {
            assert!(write(&path, b"2", true).is_err());
            write(&path, b"3", false).unwrap();
            // Nor by that of a folder made for it.
            assert!(write(&dir.join("new/b.json"), b"4", true).is_err());
        }
        mode(0o700);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bots_secrets_are_all_named() {
        use crate::ground::feeds::{Feed, School};
        let mut b = Bot::new(Platform::Trek, "Wren");
        b.id = "w".into();
        b.trek = Some(TrekBot {
            school: Some(School {
                feeds: vec![Feed {
                    id: "f".into(),
                    name: "Assignments".into(),
                    deadlines: true,
                }],
                ..Default::default()
            }),
            ..Default::default()
        });
        let all = ["bot:w", "bot-reply:w", "bot-muse:w", "bot-school:f"];
        assert_eq!(b.secret_accounts(), all);
    }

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

    /// One that can't be read isn't the end of the others.
    #[test]
    fn a_bot_that_cant_be_read_leaves_the_others() {
        let bot = |id: &str, platform: &str| serde_json::json!({ "id": id, "platform": platform, "name": id, "created": 1 });
        let file = |bots: &[serde_json::Value]| {
            serde_json::to_vec(&serde_json::json!({ "bots": bots })).unwrap()
        };
        let ids = |(bots, whole): (Vec<Bot>, bool)| {
            let ids: Vec<String> = bots.into_iter().map(|b| b.id).collect();
            (ids.join(" "), whole)
        };
        let (a, b) = (bot("a", "muse"), bot("b", "trek"));
        assert_eq!(
            ids(read(&file(&[a.clone(), b.clone()]))),
            ("a b".into(), true)
        );
        let new = bot("c", "made-up-later");
        assert_eq!(ids(read(&file(&[a, new, b]))), ("a b".into(), false));
        assert_eq!(ids(read(b"{\"bots\": [")), (String::new(), false));
    }

    /// However a bots' file or a log is damaged, reading it ends, and what stands before the
    /// damage is there: a disk cuts a file off or fills in a piece of it, and a newer Trek or
    /// another program writes values nobody expects.
    #[test]
    fn a_damaged_file_gives_what_stands_before_the_damage() {
        use trek_test_fixtures::odd::{ANSWER, Odd};
        let bots: Vec<Bot> = ["a", "b", "c"]
            .map(|id| {
                let mut b = Bot::new(Platform::Trek, "Wren");
                b.id = id.into();
                b.trek = Some(TrekBot::default());
                b
            })
            .to_vec();
        let mut log = Log::default();
        log.add_messages((1..6).map(|n| msg(&format!("m{n}"), "x", Author::You, n)));
        log.note("started", false);
        log.note("stopped", true);
        log.seen.insert("x".into(), 3);
        log.cursors.insert("x".into(), "r1".into());
        let files = [
            serde_json::to_vec_pretty(&File { bots: bots.clone() }).unwrap(),
            serde_json::to_vec(&log).unwrap(),
        ];
        let dir = std::env::temp_dir().join(format!("trek-bots-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let (mut some, mut kept) = (0, 0);
        for seed in 1..=4000 {
            let mut o = Odd::new(seed);
            let is_log = o.below(2) == 1;
            let whole = &files[is_log as usize];
            let mut bytes = whole.clone();
            let at = o.below(bytes.len());
            let upto = (at + 1 + o.below(40)).min(bytes.len());
            // Where the damage is, for the entries before it.
            let mut from = Some(at);
            match o.below(6) {
                0 => bytes.truncate(at),
                1 => bytes[at..upto].fill(0),
                2 => bytes[at] ^= 1 << o.below(8),
                3 => drop(bytes.splice(at..upto, [0xff_u8, 0xfe])),
                4 => drop(bytes.splice(at..at, o.text(&[ANSWER], &["{", "}", "\""]).into_bytes())),
                _ => {
                    let file: Value = serde_json::from_slice(whole).unwrap();
                    bytes = serde_json::to_vec(&o.json(&file)).unwrap();
                    from = None;
                }
            }
            // How many entries end before it, by the text of each.
            let before = |all: Vec<Vec<u8>>, whole: &[u8]| {
                let mut end = 0;
                let ends = all.iter().map(|one| {
                    let len = one.len();
                    end += (whole[end..].windows(len).position(|w| w == one.as_slice())).unwrap()
                        + len;
                    end
                });
                ends.filter(|end| from.is_some_and(|at| *end <= at)).count()
            };
            let (got, all, least) = if is_log {
                let (got, all) = read_log(&bytes);
                let texts = log.messages.iter();
                let texts = texts.map(|m| serde_json::to_vec(m).unwrap()).collect();
                let least = before(texts, whole);
                assert!(
                    got.messages.starts_with(&log.messages[..least]),
                    "seed {seed}"
                );
                (got.messages.len(), all, least)
            } else {
                let (got, all) = read(&bytes);
                // Written with room around it: each ends where the next one's id begins.
                let ids = bots
                    .iter()
                    .map(|b| format!("\"id\": \"{}\"", b.id).into_bytes());
                let least = before(ids.collect(), whole).saturating_sub(1);
                assert!(got.starts_with(&bots[..least]), "seed {seed}");
                (got.len(), all, least)
            };
            some += (!all && least > 0) as usize;
            assert!(got >= least, "seed {seed}");
            // As the app reads it: the file is kept as it was if not all of it could be.
            if is_log {
                let path = dir.join(format!("{seed}.json"));
                std::fs::write(&path, &bytes).unwrap();
                load_log_from(&path);
                let copy = std::fs::read(unread_file::kept_path(&path, 0)).ok();
                // One with nothing in it has nothing to keep.
                let keeps = !all && !bytes.is_empty();
                assert_eq!(copy, keeps.then_some(bytes), "seed {seed}");
                kept += !all as usize;
            }
        }
        assert!(some > 500 && kept > 500, "{some} {kept}");
        let _ = std::fs::remove_dir_all(&dir);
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
    fn a_flood_of_minor_notes_never_pushes_out_what_was_done() {
        let mut log = Log::default();
        for n in 0..30 {
            log.note(format!("did {n}"), false);
        }
        for n in 0..2 * KEEP_LOG {
            log.note_minor(format!("looked {n}"), false);
        }
        assert_eq!(log.activity.len(), KEEP_LOG);
        let done = |entries: &[LogEntry]| entries.iter().filter(|e| !e.minor).count();
        assert_eq!(done(&log.activity), 30);
        let recent = log.recent_activity(40);
        assert_eq!((recent.len(), done(&recent)), (40, 20));
        assert_eq!(recent[0].text, format!("looked {}", 2 * KEEP_LOG - 1));
        // With little else to show, they fill the rest; with none of them, the rest does.
        let mut log = Log::default();
        log.note("did", false);
        for n in 0..60 {
            log.note_minor(format!("looked {n}"), false);
        }
        let recent = log.recent_activity(40);
        assert_eq!((recent.len(), done(&recent)), (40, 1));
        let mut log = Log::default();
        for n in 0..60 {
            log.note(format!("did {n}"), false);
        }
        let recent = log.recent_activity(40);
        assert_eq!(
            (recent.len(), recent[0].text.as_str(), done(&recent)),
            (40, "did 59", 40)
        );
        assert!(!serde_json::to_string(&recent[0]).unwrap().contains("minor"));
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
    fn new_bots_take_each_look_once_and_keep_it() {
        let mut bots: Vec<_> = (0..16).map(|_| Bot::new(Platform::Trek, "Test")).collect();
        bots[15].avatar = Some(Avatar::dress(6, false));
        let mut photo = Bot::new(Platform::Trek, "Photo");
        photo.avatar = Some(Avatar::Image("photo.png".into()));
        bots.push(photo.clone());
        assert!(Avatar::assign_missing(&mut bots));
        assert_eq!(bots[15].avatar, Some(Avatar::dress(6, false)));
        assert_eq!(bots[16], photo);
        for (i, b) in bots.iter().enumerate() {
            assert!(!bots[..i].iter().any(|a| a.avatar == b.avatar));
        }
        let mut loaded: Vec<Bot> =
            serde_json::from_slice(&serde_json::to_vec(&bots).unwrap()).unwrap();
        assert!(!Avatar::assign_missing(&mut loaded));
        assert_eq!(loaded, bots);
        assert_eq!(Avatar::available(&loaded, 4), Avatar::Pal(4));
        // Dressed first, and the one asked for before its neighbours.
        assert_eq!(Avatar::available(&[], 8), Avatar::dress(8, true));
        assert_eq!(Avatar::available(&loaded[16..], 8), Avatar::dress(8, true));
    }

    #[test]
    fn looks_round_trip() {
        for n in 1..=super::super::PALS {
            for dressed in [true, false] {
                let Avatar::Pal(saved) = Avatar::dress(n, dressed) else {
                    unreachable!()
                };
                assert_eq!(Avatar::look(saved), (n, dressed));
                assert_eq!(Avatar::pal(saved), Avatar::Pal(saved));
            }
        }
    }

    /// Every bot saved before the characters were pictures, and who it is now.
    #[test]
    fn old_shapes_and_colours_become_the_nearest_character() {
        const KITTEN: u8 = 1;
        const BUNNY: u8 = 2;
        const AXOLOTL: u8 = 3;
        const YETI: u8 = 4;
        const FROG: u8 = 5;
        const BEAR: u8 = 6;
        const DRAGON: u8 = 7;
        const FOX: u8 = 8;
        // Numbers 1 to 8, in every Trek so far: the same number, whose colour it was.
        for n in [KITTEN, BUNNY, AXOLOTL, YETI, FROG, BEAR, DRAGON, FOX] {
            assert_eq!(Avatar::look(n), (n, true));
        }
        // 128 to 191, a shape (down) in a colour (across), from the drawn bots.
        #[rustfmt::skip]
        let table = [
            // iris   mint   rose     sky   pear  butter lagoon  lilac
            [KITTEN, BUNNY, AXOLOTL, YETI, FROG, BEAR, DRAGON, KITTEN], // bear
            [KITTEN, BUNNY, AXOLOTL, YETI, FROG, BEAR, DRAGON, KITTEN], // hare
            [KITTEN, BUNNY, AXOLOTL, YETI, FROG, BEAR, DRAGON, KITTEN], // spaniel
            [KITTEN, BUNNY, AXOLOTL, YETI, FROG, BEAR, DRAGON, KITTEN], // sprout
            [KITTEN, BUNNY, AXOLOTL, YETI, FROG, FOX,  DRAGON, KITTEN], // fox
            [KITTEN, BUNNY, AXOLOTL, YETI, FROG, BEAR, DRAGON, KITTEN], // puddle
            [KITTEN, BUNNY, AXOLOTL, YETI, FROG, BEAR, DRAGON, KITTEN], // moth
            [KITTEN, BUNNY, AXOLOTL, YETI, FROG, BEAR, DRAGON, FOX],    // hedgehog
        ];
        for (shape, row) in table.iter().enumerate() {
            for (colour, now) in row.iter().enumerate() {
                let old = 128 + (colour * 8 + shape) as u8;
                assert_eq!(Avatar::look(old), (*now, true), "{shape} {colour}");
            }
        }
        // A file that still has a drawn bot's eyes, mouth and accessory reads as usual.
        let mut bot = Bot::new(Platform::Trek, "Pip");
        bot.avatar = Some(Avatar::Pal(128 + 5 * 8 + 4));
        let mut json = serde_json::to_value(&bot).unwrap();
        json["features"] = serde_json::json!({"eyes": 2, "mouth": 1, "accessory": 3});
        let read: Bot = serde_json::from_value(json).unwrap();
        assert_eq!(read.avatar(), Avatar::dress(FOX, true));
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
