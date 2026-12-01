//! Bots (sidebar › Bots): bots from other platforms, and Trek's own, in one place to configure,
//! control and message.
//!
//! Every platform is one adapter behind [`Provider`]: validate a credential and list what that
//! account has to import, send a message, poll for replies, read and change a bot's
//! configuration, and pause, resume or run it, each only where the platform has an API for it.
//! What a platform can't do is said in its [`Capabilities`]: the page shows a control only where
//! the platform has it. A new platform is a new module here and a line in [`provider`].
//!
//! A chat app's bot (Telegram) is also a way in to one of Trek's own: people paired with it
//! write to it from their phone, and the Trek bot answers there ([`gateway`]).
//!
//! Trek's own bots ([`Platform::Trek`]) run as ordinary Trek threads on any agent or model Trek
//! supports (a role, standing instructions, an optional schedule): the app drives them through
//! its workspace, so they're in the Inbox, alert the phone and ask before acting like any thread.
//!
//! Credentials live in the system keychain only ([`secret_account`]), never in `bots.json` or
//! a log. What a bot says back is untrusted text: it's shown, never handed to an agent as
//! instructions, and nothing is ever sent to a bot that the user didn't type.

pub mod access;
pub mod custom;
pub mod fake;
pub mod gateway;
pub mod grok_bot;
pub mod group;
pub mod http;
pub mod manus;
pub mod mausbot;
pub mod memory;
pub mod partner;
pub mod reply;
pub mod responses;
pub mod schedule;
pub mod store;
pub mod telegram;

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub use group::Group;
pub use schedule::Schedule;
pub use store::{Avatar, Bot, Log, LogEntry, TrekBot};

/// How many of Trek's own bot characters there are to pick from (`Avatar::Pal`), drawn from
/// `bots/pal-<n>-<size>.png` in Trek's assets.
pub const PALS: u8 = 8;

/// A standing job for a Trek bot: what New bot offers first, each with a name, a character and
/// instructions to start from (all of which the user can change).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Role {
    pub key: &'static str,
    /// The role as it shows under the bot's name.
    pub title: &'static str,
    /// A line about what it does, on its card.
    pub blurb: &'static str,
    /// The name it's offered with.
    pub name: &'static str,
    pub pal: u8,
    pub instructions: &'static str,
}

/// The roles New bot offers; the last, Your own, starts blank.
pub const ROLES: &[Role] = &[
    Role {
        key: "docs",
        title: "Docs and notes",
        blurb: "Keeps the README, changelog and release notes up to date.",
        name: "Quill",
        pal: 6,
        instructions: "Write plainly and briefly, in the user's voice. Ask before publishing anything outside the project.",
    },
    Role {
        key: "researcher",
        title: "Sources and facts",
        blurb: "Looks things up and answers with its sources.",
        name: "Wren",
        pal: 5,
        instructions: "Find out what's asked from good sources. Answer in a few bullets, each with its source, and say what you couldn't confirm.",
    },
    Role {
        key: "reviewer",
        title: "Code review",
        blurb: "Reads diffs and pull requests for real bugs.",
        name: "Flint",
        pal: 7,
        instructions: "Review what you're given for real bugs first, then clarity. Quote the line, say why it's wrong and what to do. Don't change code unless asked.",
    },
    Role {
        key: "issues",
        title: "Issue triage",
        blurb: "Reads new issues, reproduces them and drafts replies.",
        name: "Juniper",
        pal: 4,
        instructions: "Label new issues, try to reproduce each one, and draft a reply. Ask before posting anything.",
    },
    Role {
        key: "release",
        title: "Release scout",
        blurb: "Checks merged work and failing runs, on a schedule.",
        name: "Cairn",
        pal: 2,
        instructions: "Check what changed since the last run: merged work, open pull requests, failing checks. Say it in five bullets or fewer.",
    },
    Role {
        key: "brief",
        title: "Morning check",
        blurb: "Each morning, lists what needs you across your projects.",
        name: "Maple",
        pal: 8,
        instructions: "Each morning, list what needs the user across their projects, most urgent first, with the thread or pull request for each.",
    },
    Role {
        key: partner::KEY,
        title: "Study partner",
        blurb: "Tutors you as Study does, from your phone too.",
        name: "Sage",
        pal: 1,
        // Written when it's picked: they name where the guide and the study folder are
        // (`partner::instructions`).
        instructions: "",
    },
    Role {
        key: "own",
        title: "Your own",
        blurb: "A role and instructions you write.",
        name: "Pebble",
        pal: 3,
        instructions: "",
    },
];

/// The role `key` names (`Role::key`).
pub fn role(key: &str) -> Option<&'static Role> {
    ROLES.iter().find(|r| r.key == key)
}

/// Where a bot lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum Platform {
    /// One of Trek's own: a role and standing instructions on any agent Trek runs.
    Trek,
    /// A Telegram bot, by its BotFather token (the Bot API).
    Telegram,
    /// A bot on OpenAI's API: a model with instructions, its conversation kept by OpenAI.
    Openai,
    /// A bot on xAI's API (Grok models): instructions and a model, its conversation kept by xAI.
    Xai,
    /// A Manus agent (Manus Cue and the like), by a Manus API key.
    Manus,
    /// A Grok Bot routine on grok.com, run through the webhook the routine gives.
    GrokBot,
    /// A MausBot (OpenMausBot) bot on this computer, through MausBot's own server and a session
    /// the person allows there.
    #[serde(rename = "mausbot")]
    MausBot,
    /// Any bot behind an OpenAI-compatible endpoint (OpenClaw's gateway, a local server…).
    Custom,
}

impl Platform {
    pub const ALL: [Platform; 8] = [
        Platform::Trek,
        Platform::Telegram,
        Platform::MausBot,
        Platform::Manus,
        Platform::Openai,
        Platform::Xai,
        Platform::GrokBot,
        Platform::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Platform::Trek => "Trek",
            Platform::Telegram => "Telegram",
            Platform::Openai => "OpenAI",
            Platform::Xai => "xAI (Grok API)",
            Platform::Manus => "Manus",
            Platform::GrokBot => "Grok Bot",
            Platform::MausBot => "MausBot",
            Platform::Custom => "Custom",
        }
    }

    /// A line under the platform's name where one is picked.
    pub fn blurb(self) -> &'static str {
        match self {
            Platform::Trek => {
                "A role and standing instructions, on any agent or model Trek runs, on a schedule if you like."
            }
            Platform::Telegram => {
                "Reach one of your Trek bots from Telegram: write to it on your phone, and it works on this computer and answers there."
            }
            Platform::Openai => {
                "A model with instructions on your OpenAI API key; OpenAI keeps the conversation."
            }
            Platform::Xai => {
                "A Grok model with instructions on your xAI API key; xAI keeps the conversation."
            }
            Platform::Manus => {
                "Your Manus agents: message them and read what they say, by a Manus API key."
            }
            Platform::GrokBot => {
                "Start a Grok Bot routine from Trek, by its webhook. With replies on, its answer comes back here."
            }
            Platform::MausBot => {
                "Your MausBot bots on this computer: message them and read what they say, once you allow Trek in MausBot."
            }
            Platform::Custom => {
                "Any bot behind an OpenAI-compatible endpoint: OpenClaw's gateway, Meta's Model API, a local server."
            }
        }
    }

    /// What the credential is called where it's asked for; `None` for Trek's own.
    pub fn credential(self) -> Option<&'static str> {
        match self {
            Platform::Trek => None,
            Platform::Telegram => Some("Bot token from @BotFather"),
            Platform::Openai => Some("OpenAI API key"),
            Platform::Xai => Some("xAI API key"),
            Platform::Manus => Some("Manus API key"),
            Platform::GrokBot => Some("The routine's webhook key"),
            Platform::MausBot => Some("A sign-in you allow in MausBot"),
            Platform::Custom => Some("Bearer token (optional)"),
        }
    }

    /// Where to get that credential.
    pub fn credential_page(self) -> Option<&'static str> {
        match self {
            Platform::Trek => None,
            Platform::Telegram => {
                Some("https://core.telegram.org/bots/tutorial#obtain-your-bot-token")
            }
            Platform::Openai => Some("https://platform.openai.com/api-keys"),
            Platform::Xai => Some("https://console.x.ai"),
            Platform::Manus => Some("https://open.manus.ai/docs/v2/authentication"),
            Platform::GrokBot => Some("https://docs.x.ai/grok-bot/skills-routines-and-automations"),
            Platform::MausBot => Some("https://mausbot.com/download"),
            Platform::Custom => {
                Some("https://github.com/dokyit/Trek/blob/main/docs/bots-research.md#custom")
            }
        }
    }

    pub fn capabilities(self) -> Capabilities {
        match self {
            Platform::Trek => Capabilities::TREK,
            Platform::Telegram => telegram::CAPABILITIES,
            Platform::Openai | Platform::Xai => responses::CAPABILITIES,
            Platform::Manus => manus::CAPABILITIES,
            Platform::GrokBot => grok_bot::CAPABILITIES,
            Platform::MausBot => mausbot::CAPABILITIES,
            Platform::Custom => custom::CAPABILITIES,
        }
    }

    /// The address it's reached at, asked for with the credential (custom bots, Grok Bot routines).
    pub fn endpoint(self) -> Option<&'static str> {
        match self {
            Platform::Custom => Some("Base URL (https://…/v1)"),
            Platform::GrokBot => Some("The routine's “POST to” URL"),
            _ => None,
        }
    }

    /// What Pause does here, in words.
    pub fn pause_means(self) -> &'static str {
        match self {
            Platform::Trek => "Pausing stops its schedule; you can still message it.",
            Platform::Manus => {
                "Pausing stops its current run in Manus and Trek stops reading it; a message resumes it."
            }
            Platform::Telegram => {
                "Pausing stops Trek reading it. Messages wait at Telegram until you resume."
            }
            Platform::MausBot => {
                "Pausing stops what it's doing in MausBot, and Trek stops reading it until you resume."
            }
            _ => "Pausing stops Trek sending to it or reading it.",
        }
    }
}

/// Whether a platform can do something, and when it can't, why (shown where the control would be).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Can {
    Yes,
    No(&'static str),
}

impl Can {
    pub fn yes(self) -> bool {
        self == Can::Yes
    }

    pub fn why_not(self) -> Option<&'static str> {
        match self {
            Can::Yes => None,
            Can::No(why) => Some(why),
        }
    }
}

/// What a platform's API lets Trek do with a bot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    /// List the account's bots to import.
    pub list: Can,
    /// Several conversations with one bot.
    pub threads: Can,
    /// Read a conversation's earlier messages from the platform.
    pub history: Can,
    pub attachments: Can,
    /// Replies come in while Trek waits (polling or a stream), not only as the answer to a send.
    pub incoming: Can,
    pub edit_name: Can,
    pub edit_instructions: Can,
    pub edit_model: Can,
    /// Platform-specific settings (Telegram's description and commands).
    pub edit_profile: Can,
    pub pause: Can,
    pub run_now: Can,
    pub schedules: Can,
}

impl Capabilities {
    pub const TREK: Capabilities = Capabilities {
        list: Can::No("Trek's own bots are made here, not imported."),
        threads: Can::Yes,
        history: Can::Yes,
        attachments: Can::Yes,
        incoming: Can::Yes,
        edit_name: Can::Yes,
        edit_instructions: Can::Yes,
        edit_model: Can::Yes,
        edit_profile: Can::No("Trek's bots have no public profile."),
        pause: Can::Yes,
        run_now: Can::Yes,
        schedules: Can::Yes,
    };
}

/// A conversation with a bot: a Telegram chat, an API conversation, a Trek thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conversation {
    /// The platform's id for it (a chat id, a conversation id, a Trek thread id).
    pub id: String,
    pub title: String,
}

/// Who said a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "kind", content = "name")]
pub enum Author {
    /// The user, from Trek.
    You,
    /// The bot.
    Bot,
    /// Someone else in the conversation (a person writing to a Telegram bot), by name.
    Person(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// The platform's id where it has one.
    pub id: String,
    pub conversation: String,
    pub author: Author,
    /// Plain text: shown as text, never as markup or instructions.
    pub text: String,
    /// Milliseconds since the epoch.
    pub at: i64,
    /// File names that came with it (what's in them isn't fetched).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<String>,
}

/// A bot an account has, as listed for import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub id: String,
    pub name: String,
    /// A line about it (its username, its model).
    pub detail: String,
    /// Its one standing conversation, where the platform has one (a Manus agent's main task).
    pub conversation: Option<String>,
}

/// What validating a credential found: whose it is, and the bots it can import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// The account or bot, in words ("@trek_helper_bot", "OpenAI project").
    pub name: String,
    pub bots: Vec<Remote>,
    /// Said under the list (a platform with nothing to import says what to do instead).
    pub note: Option<String>,
    /// The models the credential can use, where the platform lists them.
    pub models: Vec<String>,
}

/// A bot's configuration as the platform has it. `None`: not something this platform has.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub name: Option<String>,
    pub instructions: Option<String>,
    pub model: Option<String>,
    /// Telegram: what people see before they start the bot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Telegram: the line on the bot's profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short_description: Option<String>,
    /// Telegram: the bot's commands, as `command - what it does` lines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commands: Option<String>,
}

/// What a bot is doing, as the page shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    /// Nothing to say: no word is shown.
    Idle,
    Working,
    /// Something waits on the user: a message to answer, an approval, a failed run.
    NeedsYou,
    /// Its last task is finished.
    Done,
    /// Nothing under way, and it runs on a schedule.
    Scheduled,
    /// The user paused it.
    Paused,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Idle => "Idle",
            Status::Working => "Working",
            Status::NeedsYou => "Needs you",
            Status::Done => "Finished",
            Status::Scheduled => "On a timer",
            Status::Paused => "Paused",
        }
    }

    /// Whether the page names it (an idle bot shows its role instead).
    pub fn said(self) -> bool {
        self != Status::Idle
    }

    /// The thread state whose colour it wears (one rule for every surface).
    pub fn run_state(self) -> crate::RunState {
        match self {
            Status::Working => crate::RunState::Working,
            Status::NeedsYou => crate::RunState::NeedsYou,
            Status::Idle | Status::Done | Status::Scheduled | Status::Paused => {
                crate::RunState::Idle
            }
        }
    }
}

/// What a poll found: new messages, and where to read from next time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Poll {
    pub messages: Vec<Message>,
    pub cursor: Option<String>,
    /// What a chat app's people did, for the gateway to act on ([`gateway::route`]).
    pub events: Vec<gateway::Event>,
    /// What came in that wasn't taken: a reply not signed with the bot's reply token
    /// ([`reply::read`]).
    pub dropped: usize,
    /// Whether the platform says the bot is at work (`None`: it doesn't say).
    pub working: Option<bool>,
    /// Read again this soon, in ms: the bot is at work and its platform is cheap to ask (a
    /// server on this computer). `None`: at the next regular read.
    pub again_in: Option<u64>,
}

/// What a platform said went wrong, in words fit for a toast (never with the credential).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The credential was refused.
    Credential(String),
    /// The platform can't do this (`Capabilities`).
    Unsupported(&'static str),
    /// Slow down: try again after this many seconds.
    Limited(u64),
    /// Something else takes the bot's messages (Telegram's 409): a webhook when `webhook`, else
    /// another program reading them. Trek stops reading until the user takes over.
    Conflict { webhook: bool },
    /// Anything else the platform said, or couldn't be reached.
    Other(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Credential(why) => write!(f, "The credential was refused: {why}"),
            Error::Unsupported(why) => f.write_str(why),
            Error::Limited(s) => write!(
                f,
                "The platform asked Trek to wait {s} s before trying again."
            ),
            Error::Conflict { webhook: true } => {
                f.write_str("This bot's messages go to a webhook. Take over brings them to Trek.")
            }
            Error::Conflict { webhook: false } => {
                f.write_str(
                    "Another program is reading this bot's messages, so they go to it, not to Trek. Stop it where it runs, then press Take over.",
                )
            }
            Error::Other(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Error {}

impl From<http::Unreachable> for Error {
    fn from(e: http::Unreachable) -> Error {
        Error::Other(format!("Couldn't reach it: {}", e.0))
    }
}

pub type Result<T> = std::result::Result<T, Error>;
pub type Fut<T> = BoxFuture<'static, Result<T>>;

/// What an adapter is given to reach a bot: its credential, and the endpoint where the platform
/// has none of its own (custom bots).
#[derive(Clone, PartialEq, Eq)]
pub struct Credential {
    pub secret: String,
    pub endpoint: Option<String>,
    /// Where the bot answers, when the user turned replies on ([`reply`]): kept in the keychain
    /// with the credential.
    pub reply: Option<reply::Route>,
}

impl std::fmt::Debug for Credential {
    // Never the secret, wherever a credential is printed.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credential")
            .field("secret", &"[hidden]")
            .field("endpoint", &self.endpoint)
            .field("reply", &self.reply)
            .finish()
    }
}

/// Something to do to a bot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Pause,
    Resume,
    RunNow,
    /// Make Trek the one reading the bot (Telegram: drop its webhook), after a `Conflict`.
    TakeOver,
}

/// One platform's adapter. Every call is owned and `'static`, to run on Trek's I/O runtime.
pub trait Provider: Send + Sync {
    fn platform(&self) -> Platform;

    fn capabilities(&self) -> Capabilities {
        self.platform().capabilities()
    }

    /// Check `credential` and list the account's bots to import.
    fn validate(&self, credential: Credential) -> Fut<Account>;

    /// Send what the user typed. The bot's answers, where the platform answers the send itself.
    fn send(&self, credential: Credential, bot: Bot, turn: Turn) -> Fut<Sent>;

    /// What came in since `cursor` (a platform with no incoming messages has nothing).
    fn poll(&self, credential: Credential, bot: Bot, cursor: Option<String>) -> Fut<Poll> {
        let _ = (credential, bot, cursor);
        Box::pin(async { Ok(Poll::default()) })
    }

    /// The bot's configuration as the platform has it now.
    fn config(&self, credential: Credential, bot: Bot) -> Fut<Config>;

    /// Change what's set in `config` (a `None` field stays as it is).
    fn configure(&self, credential: Credential, bot: Bot, config: Config) -> Fut<Config>;

    fn control(&self, credential: Credential, bot: Bot, control: Control) -> Fut<()> {
        let _ = (credential, bot);
        let why = match control {
            Control::Pause | Control::Resume | Control::TakeOver => self.capabilities().pause,
            Control::RunNow => self.capabilities().run_now,
        };
        Box::pin(async move {
            Err(Error::Unsupported(
                why.why_not().unwrap_or("Not on this platform."),
            ))
        })
    }
}

/// One message the user sends.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Turn {
    /// The conversation (`None`: a new one, where the platform has more than one).
    pub conversation: Option<String>,
    /// Where the conversation left off on the platform (an API's last response id).
    pub cursor: Option<String>,
    /// The conversation so far, for a platform that keeps none (oldest first).
    pub history: Vec<Message>,
    pub text: String,
    pub files: Vec<std::path::PathBuf>,
}

/// What a send came back with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sent {
    /// The conversation it went to (made by the send when there was none).
    pub conversation: String,
    /// The message as sent, and any answers the platform gave right away.
    pub messages: Vec<Message>,
    /// A cursor for the next turn (an API's last response id).
    pub cursor: Option<String>,
}

/// The adapter for `platform` (`None` for Trek's own, which the app runs as threads).
pub fn provider(
    platform: Platform,
    transport: Arc<dyn http::Transport>,
) -> Option<Arc<dyn Provider>> {
    match platform {
        Platform::Trek => None,
        Platform::Telegram => Some(Arc::new(telegram::Telegram::new(transport))),
        Platform::Openai => Some(Arc::new(responses::Responses::openai(transport))),
        Platform::Xai => Some(Arc::new(responses::Responses::xai(transport))),
        Platform::Manus => Some(Arc::new(manus::Manus::new(transport))),
        Platform::GrokBot => Some(Arc::new(grok_bot::GrokBot::new(transport))),
        Platform::MausBot => Some(Arc::new(mausbot::MausBot::new(transport))),
        Platform::Custom => Some(Arc::new(custom::Custom::new(transport))),
    }
}

/// `platform` as a chat app people reach a Trek bot through (`None` where it isn't one).
pub fn chat(
    platform: Platform,
    transport: Arc<dyn http::Transport>,
) -> Option<Arc<dyn gateway::Chat>> {
    match platform {
        Platform::Telegram => Some(Arc::new(telegram::Telegram::new(transport))),
        _ => None,
    }
}

/// The browser profile of Trek bot `bot_id`, as WebKit names a data store: 16 bytes, its id's
/// own when it's Trek's hex (every bot's is), else a hash of it. Its sign-ins and cookies are
/// kept apart from the user's and every other bot's.
pub fn browser_profile(bot_id: &str) -> [u8; 16] {
    if let Ok(u) = uuid::Uuid::parse_str(bot_id) {
        return *u.as_bytes();
    }
    // FNV-1a, twice from different starts: stable across Trek's versions, as the profile must be.
    let fnv = |start: u64| {
        bot_id
            .bytes()
            .fold(start, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
    };
    let mut out = [0u8; 16];
    out[..8].copy_from_slice(&fnv(0xcbf2_9ce4_8422_2325).to_le_bytes());
    out[8..].copy_from_slice(&fnv(0x84222325_cbf29ce4).to_le_bytes());
    out
}

/// The folder a bot's browser profile keeps its data in, where the platform's browser keeps it
/// in a folder (WebView2, WebKitGTK), under `base`: by the bot's id alone.
pub fn browser_profile_dir(base: &std::path::Path, bot_id: &str) -> std::path::PathBuf {
    let safe: String = bot_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    base.join("bot-profiles").join(safe)
}

/// The keychain account a bot's credential is saved under (the bot's own, never shared).
pub fn secret_account(bot_id: &str) -> String {
    format!("bot:{bot_id}")
}

/// Save a bot's credential in the system keychain, and tell the scrubbers to take it out of
/// anything that leaves Trek.
pub fn save_secret(bot_id: &str, secret: &str) -> anyhow::Result<()> {
    crate::session_secrets::remember(&format!("BOT_{}", short(bot_id)), secret);
    crate::keychain::write(&secret_account(bot_id), secret)
}

/// A bot's credential, read quietly (a locked item is as good as none here: Settings unlocks).
pub fn read_secret(bot_id: &str) -> Option<String> {
    let secret = crate::keychain::read(&secret_account(bot_id)).found()?;
    crate::session_secrets::remember(&format!("BOT_{}", short(bot_id)), &secret);
    Some(secret)
}

pub fn delete_secret(bot_id: &str) {
    let _ = crate::keychain::delete(&secret_account(bot_id));
    delete_reply_route(bot_id);
}

/// The keychain account a bot's reply route (its relay topic and reply token) is saved under.
pub fn reply_account(bot_id: &str) -> String {
    format!("bot-reply:{bot_id}")
}

/// Save where bot `bot_id` answers, in the keychain, and tell the scrubbers to take its topic and
/// token out of anything that leaves Trek.
pub fn save_reply_route(bot_id: &str, route: &reply::Route) -> anyhow::Result<()> {
    remember_route(bot_id, route);
    crate::keychain::write(&reply_account(bot_id), &serde_json::to_string(route)?)
}

/// Where bot `bot_id` answers, read quietly: `None` when replies are off (or the item is locked).
pub fn read_reply_route(bot_id: &str) -> Option<reply::Route> {
    let text = crate::keychain::read(&reply_account(bot_id)).found()?;
    let route: reply::Route = serde_json::from_str(&text).ok()?;
    remember_route(bot_id, &route);
    Some(route)
}

pub fn delete_reply_route(bot_id: &str) {
    let _ = crate::keychain::delete(&reply_account(bot_id));
}

fn remember_route(bot_id: &str, route: &reply::Route) {
    let short = short(bot_id);
    crate::session_secrets::remember(&format!("BOT_REPLY_TOKEN_{short}"), &route.token);
    crate::session_secrets::remember(&format!("BOT_REPLY_URL_{short}"), &route.url);
    if let Some(topic) = route.url.rsplit('/').next() {
        crate::session_secrets::remember(&format!("BOT_REPLY_TOPIC_{short}"), topic);
    }
}

fn short(id: &str) -> String {
    id.chars().take(8).collect::<String>().to_uppercase()
}

/// A platform's error text cut to a line, for a toast.
pub(crate) fn clip(s: &str) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let one = crate::scrub::redact_secrets(&one);
    if one.chars().count() > 200 {
        format!("{}…", one.chars().take(200).collect::<String>())
    } else {
        one
    }
}

/// An HTTP answer that isn't a success, as an [`Error`]: 401/403 the credential, 429 a wait.
pub(crate) fn status_error(r: &http::Response, said: Option<String>) -> Error {
    let said = said
        .map(|s| clip(&s))
        .unwrap_or_else(|| format!("HTTP {}", r.status));
    match r.status {
        401 | 403 => Error::Credential(said),
        429 => Error::Limited(r.retry_after.unwrap_or(30)),
        _ => Error::Other(said),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_bot_has_a_browser_profile_of_its_own_that_stays_put() {
        let a = Bot::new(Platform::Trek, "A");
        let b = Bot::new(Platform::Trek, "B");
        assert_eq!(browser_profile(&a.id), browser_profile(&a.id));
        assert_ne!(browser_profile(&a.id), browser_profile(&b.id));
        // An id that isn't Trek's hex still gets one, and a different one.
        assert_ne!(browser_profile("x"), browser_profile("y"));
        let base = std::path::Path::new("/data");
        assert_eq!(
            browser_profile_dir(base, "../ab"),
            base.join("bot-profiles").join("ab")
        );
    }

    #[test]
    fn a_credential_never_prints_its_secret() {
        let c = Credential {
            secret: fake::telegram_token(),
            endpoint: None,
            reply: Some(reply::Route::new("https://trek-replies.ada.workers.dev").unwrap()),
        };
        let route = c.reply.clone().unwrap();
        assert!(!format!("{c:?}").contains(&route.token));
        assert!(!format!("{c:?}").contains(&route.url));
        assert!(!format!("{c:?}").contains(&fake::secret_run()));
    }

    #[test]
    fn every_platform_says_why_for_what_it_cant_do() {
        for p in Platform::ALL {
            let c = p.capabilities();
            for can in [
                c.list,
                c.threads,
                c.history,
                c.attachments,
                c.incoming,
                c.edit_name,
                c.edit_instructions,
                c.edit_model,
                c.edit_profile,
                c.pause,
                c.run_now,
                c.schedules,
            ] {
                if let Can::No(why) = can {
                    assert!(why.ends_with('.'), "{p:?}: {why}");
                }
            }
            assert!(p == Platform::Trek || p.credential().is_some());
            assert!(p.blurb().ends_with('.') && p.pause_means().ends_with('.'));
        }
    }

    #[test]
    fn bot_credentials_are_scrubbed_by_their_shape() {
        for token in [
            fake::telegram_token(),
            fake::xai_key(),
            fake::openai_key(),
            fake::mausbot_session(),
        ] {
            let said = crate::scrub::redact_secrets(&format!("getMe with {token} failed"));
            assert!(!said.contains(&fake::secret_run()), "{said}");
            assert!(said.contains("[redacted]"), "{said}");
        }
    }

    #[test]
    fn every_role_has_a_name_a_character_and_its_own_key() {
        let mut keys = std::collections::HashSet::new();
        for r in ROLES {
            assert!(keys.insert(r.key), "{}", r.key);
            assert!(!r.name.is_empty() && !r.title.is_empty() && r.blurb.ends_with('.'));
            assert!((1..=PALS).contains(&r.pal), "{}", r.key);
            assert!(r.instructions.is_empty() || r.instructions.ends_with('.'));
        }
        assert_eq!(role("docs").map(|r| r.name), Some("Quill"));
        assert!(role("nope").is_none());
    }

    #[test]
    fn only_idle_goes_unsaid_and_only_needs_you_wears_ember() {
        for s in [
            Status::Working,
            Status::NeedsYou,
            Status::Done,
            Status::Scheduled,
            Status::Paused,
        ] {
            assert!(s.said());
            assert_eq!(
                s.run_state() == crate::RunState::NeedsYou,
                s == Status::NeedsYou
            );
        }
        assert!(!Status::Idle.said());
    }

    #[test]
    fn errors_say_what_the_platform_said_without_secrets() {
        let r = http::Response {
            status: 401,
            body: vec![],
            retry_after: None,
        };
        let e = status_error(
            &r,
            Some(format!("Unauthorized: key {}", fake::openai_key())),
        );
        assert!(matches!(e, Error::Credential(_)));
        assert!(!e.to_string().contains(&fake::secret_run()));
        let r = http::Response {
            status: 429,
            body: vec![],
            retry_after: Some(7),
        };
        assert_eq!(status_error(&r, None), Error::Limited(7));
    }
}
