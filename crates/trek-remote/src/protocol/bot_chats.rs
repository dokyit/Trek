//! Bots as chats on the phone (feature `bot_chats`): what each bot of `bots` said last and is
//! doing, a conversation with a bot on another platform in pages, writing to a bot, a bot's page to
//! read, and what was seen. One of Trek's own bots talks in threads, which the phone already has.
//!
//! What a bot or a person elsewhere wrote is plain text, cut to a size. `conversation` is a key this
//! computer made for a chat and only it can turn back: a platform's own id for a chat can be a
//! person's. No key, token or address is in here.

use serde::{Deserialize, Serialize};

fn none(n: &u32) -> bool {
    *n == 0
}

/// What a row in the list says of a bot beside [`super::BotRow`]'s own fields. Each may be missing.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BotGlance {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<BotLast>,
    /// How many things of its the user hasn't seen.
    #[serde(default, skip_serializing_if = "none")]
    pub unread: u32,
    /// One of Trek's own: the thread its chat opens on and a message goes to. Never one that
    /// answers someone in a chat app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    /// The thread that needs the user or is at work, when it's another one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about_thread_id: Option<String>,
    /// Its character (none: it has a picture of its own, `icon {bot}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<BotLook>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lead: bool,
    /// When it runs by itself, in words ("every day at 08:30").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_run: Option<i64>,
    /// The step it's at, or what it needs from the user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doing: Option<String>,
    /// When the work it's at began, or when it began to need the user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<i64>,
}

/// The newest thing said with a bot, on one line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotLast {
    pub text: String,
    pub at: i64,
    /// The user said it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mine: bool,
    /// Who did, when it's someone else in the chat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// One of Trek's characters, and how it looks now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotLook {
    /// `kitten`, `bunny`, `axolotl`, `yeti`, `frog`, `bear`, `dragon`, `fox`.
    pub character: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dressed: bool,
    /// What it wears then ("Beanie").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wears: Option<String>,
    /// `idle`, `thinking`, `working`, `alert`, `happy`, `sad`, `resting`.
    pub mood: String,
}

/// `bot_chat`: a page of a conversation with a bot on another platform.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BotChatRequest {
    pub bot_id: String,
    /// None: the one its page opens on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<String>,
    /// The messages before this one ([`BotMessage::id`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// The reply to `bot_chat`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BotChat {
    pub bot_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<String>,
    /// Oldest first.
    #[serde(default)]
    pub messages: Vec<BotMessage>,
    /// There are earlier ones.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    /// A message is on its way to it, or it's at one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub working: bool,
    /// Its conversations, newest first, when there's more than one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conversations: Vec<BotConversation>,
    /// What a phone sent here that didn't go, until `bot_seen` says it was taken.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unsent: Vec<BotUnsent>,
    /// Why nothing can be written to it now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cant_send: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotWriter {
    You,
    Bot,
    /// Someone else in the chat ([`BotMessage::name`]).
    Person,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotMessage {
    /// Trek's own for it, for `before`.
    pub id: String,
    pub from: BotWriter,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Plain text: never markup, never instructions.
    pub text: String,
    /// There was more of it than fits.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
    pub at: i64,
    /// The names of the files that came with it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotConversation {
    pub id: String,
    /// Who it's with; empty when nobody else wrote in it.
    #[serde(default)]
    pub title: String,
    pub at: i64,
    /// Someone there waits for a reply.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub waits: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotUnsent {
    pub id: String,
    pub text: String,
    pub why: String,
    pub at: i64,
}

/// `bot_send`: a message to a bot (answered with `ack`, with the thread it went to for one of
/// Trek's own).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BotSendRequest {
    pub bot_id: String,
    /// Which chat, for another platform's bot. A chat app's needs one: it goes to a person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<String>,
    pub text: String,
}

/// `bot_seen`: the user is looking at a bot's chat (answered with `ack`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BotSeenRequest {
    pub bot_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<String>,
    /// The [`BotUnsent`]s this phone has now. Only these are dropped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub taken: Vec<String>,
}

/// The reply to `bot_page`: a bot's page, to read.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BotPage {
    pub bot_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub instructions: String,
    /// Its tasks, newest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub threads: Vec<BotThread>,
    /// What it did, newest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub did: Vec<BotDid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_run: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run: Option<i64>,
    /// What a scheduled run is asked.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub routine: String,
    /// Trek's own bots alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub may: Option<BotMay>,
    /// What it remembers: pinned first, then the newest.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub memory: Vec<BotNote>,
    /// Trek's own bots alone: what a form to change it starts with (feature `bot_setup`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit: Option<super::BotEditable>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotThread {
    pub thread_id: String,
    pub title: String,
    pub at: i64,
    /// How it ended, on one line: the start of its answer, or why it stopped; else how it stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    /// It stopped before it was done.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub failed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotDid {
    pub at: i64,
    pub text: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub failed: bool,
}

/// What a bot may do, in the computer's words.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BotMay {
    pub level: String,
    pub words: String,
    /// The connections it was given.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uses: Vec<String>,
    /// What it starts work on by itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub starts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotNote {
    /// What `bot_edit` names it by (feature `bot_setup`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub text: String,
    pub at: i64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
}
