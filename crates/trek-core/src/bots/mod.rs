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
pub mod away;
pub mod custom;
pub mod events;
pub mod fake;
pub mod gateway;
pub mod grok_bot;
pub mod group;
pub mod http;
pub mod manus;
pub mod mausbot;
pub mod memory;
pub mod muse;
pub mod muse_control;
pub mod muse_link;
pub mod muse_says;
pub mod muse_tools;
pub mod partner;
pub mod profiles;
pub mod reply;
pub mod responses;
pub mod schedule;
pub mod store;
pub mod telegram;
pub mod upkeep;

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub use group::Group;
pub use schedule::Schedule;
pub use store::{Avatar, Bot, Log, LogEntry, TrekBot};

/// How many characters there are (`Avatar::look`): kitten, bunny, axolotl, yeti, frog, bear, dragon
/// and fox, each dressed or plain (`bots/<character>-<outfit>-<pose>.webp` in Trek's assets).
pub const PALS: u8 = 8;

/// A standing job for a Trek bot: what New bot offers first, each with a name, a character and
/// instructions to start from (all of which the user can change).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Role {
    pub key: &'static str,
    /// The role as it shows under the bot's name.
    pub title: &'static str,
    /// What it does in a few words, beside its title in New bot's list.
    pub short: &'static str,
    /// A line about what it does.
    pub blurb: &'static str,
    /// The name it's offered with.
    pub name: &'static str,
    pub pal: u8,
    pub instructions: &'static str,
    /// When it runs by itself, as New bot starts it (`Schedule::parse`), and what it does then.
    pub schedule: &'static str,
    pub routine: &'static str,
    /// First things to ask it, offered in its empty chat. One that ends in a space is the start
    /// of an ask, for the owner to finish.
    pub asks: &'static [&'static str],
    pub uses: Uses,
}

/// What a role needs to be given before it can do its work: New bot shows the switches for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Uses {
    Nothing,
    /// One of the owner's mailboxes.
    Mail,
    /// The CV, the GitHub profile and the job search (`crate::desk`).
    Career,
    /// A code project to work in, each run in a worktree of its own (`upkeep`).
    Project,
}

/// The roles New bot offers; the last, Your own, starts blank. Each is a place to start from:
/// all of it can be changed, and nothing it needs is given without the owner's switch.
pub const ROLES: &[Role] = &[
    Role {
        key: "brief",
        title: "Morning check",
        short: "Lists what needs you",
        blurb: "Each morning, lists what needs you across your projects.",
        name: "Maple",
        pal: 8,
        instructions: "Each morning, list what needs the user across their projects, most urgent first, with the thread or pull request for each.",
        schedule: "daily 08:30",
        routine: "List what needs me today, most urgent first.",
        asks: &[
            "List what needs me today, most urgent first.",
            "What did I leave half done?",
        ],
        uses: Uses::Nothing,
    },
    Role {
        key: "weekly",
        title: "Weekly summary",
        short: "Says what got done and what's still open",
        blurb: "Every Friday, says what got done and what's still open.",
        name: "Linden",
        pal: 2,
        instructions: "Sum up the user's week from their threads and projects: what got done, what's still open, and what to start with next. Ten lines at most.",
        schedule: "every friday 16:00",
        routine: "Sum up my week: what got done, what's still open, and what to start with on Monday.",
        asks: &[
            "Sum up my week so far.",
            "What's still open from last week?",
        ],
        uses: Uses::Nothing,
    },
    Role {
        key: "inbox",
        title: "Inbox helper",
        short: "Drafts your reply",
        blurb: "Starts when an email you're waiting for comes in, and drafts your reply.",
        name: "Briar",
        pal: 4,
        instructions: "Say what an email is about and what it needs from the user, in a few lines. Then draft a reply in their voice. Never send one, and say what you weren't sure of.",
        schedule: "",
        routine: "",
        asks: &[
            "Draft a reply to this email: ",
            "Write a short, kind no to ",
        ],
        uses: Uses::Mail,
    },
    Role {
        key: "researcher",
        title: "Sources and facts",
        short: "Looks things up, with its sources",
        blurb: "Looks things up and answers with its sources.",
        name: "Wren",
        pal: 5,
        instructions: "Find out what's asked from good sources. Answer in a few bullets, each with its source, and say what you couldn't confirm.",
        schedule: "",
        routine: "",
        asks: &[
            "Find three good sources on ",
            "Check whether this is true: ",
        ],
        uses: Uses::Nothing,
    },
    Role {
        key: "docs",
        title: "Docs and notes",
        short: "Keeps the README and changelog current",
        blurb: "Keeps the README, changelog and release notes up to date.",
        name: "Quill",
        pal: 6,
        instructions: "Write plainly and briefly, in the user's voice. Ask before publishing anything outside the project.",
        schedule: "",
        routine: "",
        asks: &[
            "Turn these notes into release notes: ",
            "Make this shorter and plainer: ",
        ],
        uses: Uses::Nothing,
    },
    Role {
        key: "reviewer",
        title: "Code review",
        short: "Reads diffs and pull requests for real bugs",
        blurb: "Reads diffs and pull requests for real bugs.",
        name: "Flint",
        pal: 7,
        instructions: "Review what you're given for real bugs first, then clarity. Quote the line, say why it's wrong and what to do. Don't change code unless asked.",
        schedule: "",
        routine: "",
        asks: &["Review this pull request: ", "Look for bugs in this code: "],
        uses: Uses::Nothing,
    },
    Role {
        key: "issues",
        title: "Issue triage",
        short: "Reproduces new issues and drafts replies",
        blurb: "Reads new issues, reproduces them and drafts replies.",
        name: "Juniper",
        pal: 4,
        instructions: "Label new issues, try to reproduce each one, and draft a reply. Ask before posting anything.",
        schedule: "",
        routine: "",
        asks: &[
            "Try to reproduce this issue: ",
            "Draft a reply to this issue: ",
        ],
        uses: Uses::Nothing,
    },
    Role {
        key: "release",
        title: "Release scout",
        short: "Checks merged work and failing runs",
        blurb: "Checks merged work and failing runs, on a schedule.",
        name: "Cairn",
        pal: 2,
        instructions: "Check what changed since the last run: merged work, open pull requests, failing checks. Say it in five bullets or fewer.",
        schedule: "weekdays 09:00",
        routine: "What was merged since the last run, what's open, and what's failing?",
        asks: &[
            "What was merged since the last run, what's open, and what's failing?",
            "Write the release notes for ",
        ],
        uses: Uses::Nothing,
    },
    Role {
        key: "flaky",
        title: "Fix flaky tests",
        short: "Fixes a test that fails now and then",
        blurb: "Each week, finds a test that fails now and then, and fixes the cause.",
        name: "Cedar",
        pal: 6,
        instructions: upkeep::FLAKY_TESTS,
        schedule: "mondays 09:00",
        routine: "Find one flaky test and fix its cause.",
        asks: &[
            "Find one flaky test and fix its cause.",
            "Find out why this test is flaky: ",
        ],
        uses: Uses::Project,
    },
    Role {
        key: "dead-code",
        title: "Remove dead code",
        short: "Removes a little code that nothing uses",
        blurb: "Each week, removes a little code that nothing uses.",
        name: "Bracken",
        pal: 3,
        instructions: upkeep::DEAD_CODE,
        schedule: "mondays 09:00",
        routine: "Find code nothing uses and remove it.",
        asks: &[
            "Find code nothing uses and remove it.",
            "Is this still used anywhere: ",
        ],
        uses: Uses::Project,
    },
    Role {
        key: "stale-docs",
        title: "Update docs",
        short: "Corrects docs the code no longer matches",
        blurb: "Each week, corrects docs the code no longer matches.",
        name: "Sedge",
        pal: 8,
        instructions: upkeep::DOCS,
        schedule: "mondays 09:00",
        routine: "Find docs the code no longer matches and correct them.",
        asks: &[
            "Find docs the code no longer matches and correct them.",
            "Check this page against the code: ",
        ],
        uses: Uses::Project,
    },
    Role {
        key: partner::KEY,
        title: "Study partner",
        short: "Tutors you, from your phone too",
        blurb: "Tutors you as Study does, from your phone too.",
        name: "Sage",
        pal: 1,
        // Written when it's picked: they name where the guide and the study folder are
        // (`partner::instructions`).
        instructions: "",
        schedule: "",
        routine: "",
        asks: &["Quiz me on ", "Explain this to me: "],
        uses: Uses::Nothing,
    },
    Role {
        key: "career",
        title: "Career",
        short: "Drafts from your CV and looks for jobs",
        blurb: "Drafts from your CV, keeps your profiles current and looks for jobs. You send and apply.",
        name: "Rowan",
        pal: 5,
        instructions: "Help the user with their work and career: their CV, their profiles, letters, and finding jobs that fit. Draft everything for them to check.",
        schedule: "",
        routine: "",
        asks: &["What's weak in my CV?", "Draft a cover letter for "],
        uses: Uses::Career,
    },
    Role {
        key: "own",
        title: "Your own",
        short: "A role and instructions you write",
        blurb: "A role and instructions you write.",
        name: "Pebble",
        pal: 3,
        instructions: "",
        schedule: "",
        routine: "",
        asks: &[],
        uses: Uses::Nothing,
    },
];

/// When a role's bot works, as New bot groups them, in the order they're listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Schedule,
    Email,
    Ask,
    /// The owner's to say (Your own).
    Own,
}

impl When {
    pub const ALL: [When; 4] = [When::Schedule, When::Email, When::Ask, When::Own];

    /// What the group is called. Your own needs no name over it.
    pub fn label(self) -> Option<&'static str> {
        match self {
            When::Schedule => Some("On a schedule"),
            When::Email => Some("When an email comes in"),
            When::Ask => Some("When you ask"),
            When::Own => None,
        }
    }
}

impl Role {
    /// The role that starts blank.
    pub fn is_own(&self) -> bool {
        self.key == "own"
    }

    /// When a bot of this role works, from what it's given to start with.
    pub fn when(&self) -> When {
        match self.uses {
            _ if self.is_own() => When::Own,
            Uses::Mail => When::Email,
            _ if !self.schedule.is_empty() => When::Schedule,
            _ => When::Ask,
        }
    }

    /// The same in a line about this one: "Mondays at 09:00".
    pub fn runs(&self) -> String {
        if self.key == partner::KEY {
            return format!("When you ask, and {} to review", partner::NUDGE.said());
        }
        match self.when() {
            When::Schedule => {
                let said = Schedule::parse(self.schedule)
                    .map_or_else(|_| self.schedule.to_string(), Schedule::said);
                let mut letters = said.chars();
                (letters.next())
                    .map(|first| first.to_uppercase().chain(letters).collect())
                    .unwrap_or_default()
            }
            When::Email => "When an email you're waiting for comes in".into(),
            When::Ask => "When you ask".into(),
            When::Own => "When you ask, or on a schedule you set".into(),
        }
    }
}

/// The roles of a group, in `ROLES`' order.
pub fn roles_when(when: When) -> impl Iterator<Item = &'static Role> {
    ROLES.iter().filter(move |r| r.when() == when)
}

/// The roles that need nothing given to them: what's offered where there's nowhere to give it
/// (the phone, Muse).
pub fn plain_roles() -> impl Iterator<Item = &'static Role> {
    ROLES.iter().filter(|r| r.uses == Uses::Nothing)
}

/// What a bot in the role titled `title` may be asked first. None for one the owner wrote.
pub fn first_asks(title: &str) -> &'static [&'static str] {
    ROLES
        .iter()
        .find(|r| r.title.eq_ignore_ascii_case(title.trim()))
        .map_or(&[], |r| r.asks)
}

/// The role `key` names (`Role::key`).
pub fn role(key: &str) -> Option<&'static Role> {
    ROLES.iter().find(|r| r.key == key)
}

/// Names for a second bot of a kind, and the next.
const SPARE_NAMES: [&str; 16] = [
    "Hazel", "Clover", "Birch", "Fern", "Robin", "Aspen", "Moss", "Heather", "Alder", "Lark",
    "Thistle", "Reed", "Olive", "Finch", "Basil", "Tansy",
];

/// The name a new bot of `role`'s is offered with: the role's own, or one that isn't `taken`. Once
/// every name is, the role's own again.
pub fn free_name(role: &Role, taken: &[&str]) -> &'static str {
    std::iter::once(role.name)
        .chain(SPARE_NAMES)
        .find(|n| !(taken.iter()).any(|t| t.trim().eq_ignore_ascii_case(n)))
        .unwrap_or(role.name)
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
    /// Muse, Meta's assistant: its own page at muse.ai, where the person signs in.
    Muse,
    /// Any bot behind an OpenAI-compatible endpoint (OpenClaw's gateway, a local server…).
    Custom,
}

impl Platform {
    pub const ALL: [Platform; 9] = [
        Platform::Trek,
        Platform::Telegram,
        Platform::Muse,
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
            Platform::Muse => "Muse",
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
            Platform::Muse => {
                "Your Muse, with its connectors, approvals and files. You sign in once, on its own page."
            }
            Platform::Custom => {
                "Any bot behind an OpenAI-compatible endpoint: OpenClaw's gateway, Meta's Model API, a local server."
            }
        }
    }

    /// What the credential is called where it's asked for; `None` for Trek's own, and for Muse,
    /// which the person signs in to on its page.
    pub fn credential(self) -> Option<&'static str> {
        match self {
            Platform::Trek | Platform::Muse => None,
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
            Platform::Trek | Platform::Muse => None,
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
            Platform::Muse => muse::CAPABILITIES,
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
    /// Set for a task from the staff's lead (`crate::staff::bus`), not the user's own words.
    pub staff: Option<StaffTask>,
}

/// A task the staff's lead hands a bot outside Trek.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StaffTask {
    /// The event its run is started with: the answer names it.
    pub event: String,
    /// The lead's name.
    pub from: String,
    /// The owner's request and the task, as the trail names them.
    pub request: String,
    pub task: String,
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

/// The adapter for `platform` (`None` for Trek's own, which the app runs as threads, and for
/// Muse, which is its own page).
pub fn provider(
    platform: Platform,
    transport: Arc<dyn http::Transport>,
) -> Option<Arc<dyn Provider>> {
    match platform {
        Platform::Trek | Platform::Muse => None,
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

/// What a bot has in the keychain: its credential, where it answers, and Muse's keys. Trek keeps
/// them in memory (`keychain::copy`), as the window asks for them all the time and the keychain
/// can take seconds: [`fetch_keys`] reads them once, then the `read_` ones answer from memory, a
/// `set_` one counts at once, and [`store_keys`] saves what was set.
fn key_accounts(bot_id: &str) -> [String; 3] {
    [
        secret_account(bot_id),
        reply_account(bot_id),
        muse_control::account(bot_id),
    ]
}

/// Whether bot `bot_id`'s keys are in memory, so that reading them doesn't ask the keychain.
pub fn keys_at_hand(bot_id: &str) -> bool {
    (key_accounts(bot_id).iter()).all(|a| crate::keychain::copy::at_hand(a).is_some())
}

/// Whether they're in memory and none was locked: one that was may have been unlocked since, so
/// [`fetch_keys`] is worth another go.
pub fn keys_ready(bot_id: &str) -> bool {
    (key_accounts(bot_id).iter())
        .all(|a| crate::keychain::copy::at_hand(a).is_some_and(|k| !k.is_locked()))
}

/// Bring bot `bot_id`'s keys into memory, and have them cut from anything that leaves Trek: off
/// the window's thread.
pub fn fetch_keys(bot_id: &str) {
    for account in key_accounts(bot_id) {
        crate::keychain::copy::fetch(&account);
    }
    read_secret(bot_id);
    read_reply_route(bot_id);
    muse_control::read_keys(bot_id);
}

/// Bot `bot_id` was just made: it has no keys until some are set.
pub fn no_keys_yet(bot_id: &str) {
    for account in key_accounts(bot_id) {
        crate::keychain::copy::none_yet(&account);
    }
}

/// Save what was set (or forgotten) of bot `bot_id`'s keys: off the window's thread.
pub fn store_keys(bot_id: &str) -> anyhow::Result<()> {
    (key_accounts(bot_id).iter())
        .map(|a| crate::keychain::copy::save(a))
        .fold(Ok(()), |all, one| all.and(one))
}

/// Forget bot `bot_id`'s keys, from now; [`store_keys`] takes them out of the keychain.
pub fn forget_keys(bot_id: &str) {
    for account in key_accounts(bot_id) {
        crate::keychain::copy::set(&account, None);
    }
}

/// Bot `bot_id`'s credential is `secret` from now ([`store_keys`] saves it), and the scrubbers
/// take it out of anything that leaves Trek.
pub fn set_secret(bot_id: &str, secret: &str) {
    crate::session_secrets::remember(&format!("BOT_{}", short(bot_id)), secret);
    crate::keychain::copy::set(&secret_account(bot_id), Some(secret));
}

/// A bot's credential, read quietly (a locked item is as good as none here: Settings unlocks).
pub fn read_secret(bot_id: &str) -> Option<String> {
    let secret = crate::keychain::copy::read(&secret_account(bot_id)).found()?;
    crate::session_secrets::remember(&format!("BOT_{}", short(bot_id)), &secret);
    Some(secret)
}

/// The keychain account a bot's reply route (its relay topic and reply token) is saved under.
pub fn reply_account(bot_id: &str) -> String {
    format!("bot-reply:{bot_id}")
}

/// Bot `bot_id` answers at `route` from now ([`store_keys`] saves it), and the scrubbers take its
/// topic and token out of anything that leaves Trek.
pub fn set_reply_route(bot_id: &str, route: &reply::Route) -> anyhow::Result<()> {
    remember_route(bot_id, route);
    crate::keychain::copy::set(&reply_account(bot_id), Some(&serde_json::to_string(route)?));
    Ok(())
}

/// Where bot `bot_id` answers, read quietly: `None` when replies are off (or the item is locked).
pub fn read_reply_route(bot_id: &str) -> Option<reply::Route> {
    let text = crate::keychain::copy::read(&reply_account(bot_id)).found()?;
    let route: reply::Route = serde_json::from_str(&text).ok()?;
    remember_route(bot_id, &route);
    Some(route)
}

/// Bot `bot_id` answers nowhere from now ([`store_keys`] takes its route out of the keychain).
pub fn forget_reply_route(bot_id: &str) {
    crate::keychain::copy::set(&reply_account(bot_id), None);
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
            assert!(matches!(p, Platform::Trek | Platform::Muse) || p.credential().is_some());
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
            assert_eq!(r.schedule.is_empty(), r.routine.is_empty(), "{}", r.key);
            assert!(r.schedule.is_empty() || Schedule::parse(r.schedule).is_ok());
        }
        let docs = role("docs").expect("a role");
        assert_eq!(docs.name, "Quill");
        // A second one goes by another name, which no kind starts with.
        assert_eq!(free_name(docs, &["Wren"]), "Quill");
        assert_eq!(free_name(docs, &["quill "]), "Hazel");
        assert_eq!(free_name(docs, &["Quill", "Hazel"]), "Clover");
        assert!(!ROLES.iter().any(|r| SPARE_NAMES.contains(&r.name)));
        assert!(role("nope").is_none());
        assert_eq!(ROLES.last().map(|r| r.key), Some("own"));
        assert!(plain_roles().all(|r| !matches!(r.key, "inbox" | "career")));
    }

    #[test]
    fn roles_are_grouped_by_when_they_work_and_say_so() {
        let keys = |w| roles_when(w).map(|r| r.key).collect::<Vec<_>>();
        assert_eq!(
            keys(When::Schedule),
            [
                "brief",
                "weekly",
                "release",
                "flaky",
                "dead-code",
                "stale-docs"
            ]
        );
        assert_eq!(keys(When::Email), ["inbox"]);
        assert_eq!(keys(When::Own), ["own"]);
        let all: usize = When::ALL.map(|w| roles_when(w).count()).iter().sum();
        assert_eq!(all, ROLES.len(), "each is in one group");
        let runs = |key| role(key).expect("a role").runs();
        assert_eq!(runs("brief"), "Every day at 08:30");
        assert_eq!(runs("weekly"), "Fridays at 16:00");
        assert_eq!(runs("docs"), "When you ask");
        assert_eq!(
            runs(partner::KEY),
            "When you ask, and every day at 18:00 to review"
        );
        for r in ROLES {
            assert!(!r.short.is_empty() && !r.short.ends_with('.'), "{}", r.key);
        }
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
