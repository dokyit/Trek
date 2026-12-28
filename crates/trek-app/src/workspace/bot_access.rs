//! Each of Trek's own bots runs with access of its own (`trek_core::bots::access`): its own
//! level, only the connections in its list, and rules for its threads alone. This is the
//! workspace's part:
//!
//! - which thread is a bot's ([`Workspace::thread_bot`]): its own conversations, its part in
//!   a group, a chat app's thread it answers;
//! - its sessions ([`Workspace::session_mcp`] with the bot's access): Trek's own tools it was
//!   given, its transcript tools without sub-agents, and the owner's connections it was given,
//!   every one through Trek (a remote one through `trek-mcp remote`, a command through
//!   `trek-mcp filter --guard`); the agent's own servers are left out (`SessionConfig::only_given_servers`);
//! - every call a bot makes to one of the owner's connections ([`Workspace::bot_ruling`]):
//!   reads and changes go ahead; sending, submitting, deleting, spending and sharing wait on the
//!   owner's card every time, never for the session nor answered by a level; a tool Trek can't
//!   read is blocked, and so is handing in school work (`trek_core::staff`). What it was given is
//!   looked at again after the yes. A change to a calendar's event shows the event as it is, and
//!   what a calendar says reaches the bot quoted (`trek_core::ground::elsewhere`);
//! - no command of a bot's drives the owner's messages, contacts, calendar or reminders, nor does
//!   its Computer use open Messages (`permission_rules::own_apps`, [`KEPT_OFF`]);
//! - bots made before this are moved to the safe set once, with a line in each one's Activity
//!   saying what changed ([`Workspace::bots_move_to_own_access`]).

use super::Workspace;
use crate::ipc::{Call, Reply};
use gpui_kit::Context;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use trek_agents::Decision;
use trek_core::bots::access::{self, Access, Conn};
use trek_core::bots::{Platform, Role, Uses};
use trek_core::desk;
use trek_core::ground::elsewhere::{self, Look, Now};
use trek_core::permission_rules::{PermissionRule, own_apps};
use trek_core::staff::{self, Class};
use trek_i18n::{Said, said};

/// How long a bot's card waits for the owner before the call is given up.
pub(super) const ASK_WAIT: Duration = Duration::from_secs(15 * 60);

/// How long an agent may wait on one call of a bot's connection: the card, then the call.
pub(super) const TOOL_TIMEOUT_SECS: u64 = 20 * 60;

/// The apps a bot's Computer use is kept off, as `trek_ipc::ENV_COMPUTER_KEEP_OFF` has them:
/// the owner's Messages, Contacts, Calendar and Reminders, which a bot has tools for that ask; the
/// iPhone on the Mac's screen, which has all of them and Trek's own cards, and calls;
/// whatever runs a command or a script, where its rules for commands aren't read; and macOS's own
/// questions, which are the owner's to answer. By each name macOS may show for them.
pub(super) static KEPT_OFF: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    let mut names: Vec<String> = KEPT_OFF_APPS.iter().map(|a| a.to_string()).collect();
    for path in KEPT_OFF_SYSTEM {
        let own = path.rsplit('/').next().unwrap_or(path);
        let shown = crate::system::app_shown_name(path).unwrap_or_default();
        names.extend([own, &shown].map(|n| n.trim_end_matches(".app").to_string()));
    }
    names.join("/")
});

/// macOS's own, which go by another name in another language.
const KEPT_OFF_SYSTEM: &[&str] = &[
    "/System/Applications/Messages.app",
    "/System/Applications/Contacts.app",
    "/System/Applications/Calendar.app",
    "/System/Applications/Reminders.app",
    "/System/Applications/iPhone Mirroring.app",
    "/System/Applications/FaceTime.app",
    "/System/Applications/Phone.app",
    "/System/Applications/Shortcuts.app",
    "/System/Applications/Automator.app",
    "/System/Applications/Utilities/Terminal.app",
    "/System/Applications/Utilities/Script Editor.app",
    "/System/Library/CoreServices/Spotlight.app",
    "/System/Library/CoreServices/NotificationCenter.app",
    "/System/Library/CoreServices/UserNotificationCenter.app",
];

const KEPT_OFF_APPS: &[&str] = &[
    "com.apple.MobileSMS",
    "com.apple.AddressBook",
    "com.apple.iCal",
    "com.apple.reminders",
    "com.apple.ScreenContinuity",
    "com.apple.FaceTime",
    "com.apple.mobilephone",
    "com.apple.shortcuts",
    "com.apple.Automator",
    "com.apple.Terminal",
    "com.apple.ScriptEditor2",
    "com.apple.Spotlight",
    "Notification Center",
    "Notification Centre",
    "SecurityAgent",
    "iTerm",
    "iTerm2",
    "com.googlecode.iterm2",
    "Ghostty",
    "com.mitchellh.ghostty",
    "Warp",
    "dev.warp.Warp-Stable",
    "kitty",
    "net.kovidgoyal.kitty",
    "Alacritty",
    "org.alacritty",
    "WezTerm",
    "wezterm-gui",
    "com.github.wez.wezterm",
    "Hyper",
    "co.zeit.hyper",
];

/// What the card says about why it asks every time.
pub fn every_call_reason() -> Said {
    said!("asks-always-bot")
}

/// Whether the card `request_id` sends something in the owner's name, so it's answered in Trek
/// on the Mac or phone only, never from a bot's chat.
pub fn answered_on_mac_or_phone_only(request_id: &str) -> bool {
    super::browser_use::mac_and_phone_only(request_id)
}

/// The bot a thread is working for.
#[derive(Debug, Clone, PartialEq)]
pub struct BotOfThread {
    pub id: String,
    pub name: String,
    pub access: Access,
    /// It may only read with its connections, here (the staff's lead, `super::bot_staff`).
    pub reads_only: bool,
    /// No Allow rule of the owner's, in Trek or in the agent's settings, answers for them here
    /// (`trek_agents::BotSession::asks_all`).
    pub asks_all: bool,
    /// Its session is kept off the web (`trek_agents::BotSession::offline`).
    pub offline: bool,
    /// Its agent's own web search needs no yes (`trek_agents::BotSession::searches`).
    pub searches: bool,
}

impl BotOfThread {
    /// The rules its sessions are held to before the owner's: its own, and Trek's for every bot.
    pub fn rules(&self) -> Vec<PermissionRule> {
        let mut rules = self.access.rules.clone();
        rules.push(own_apps::rule());
        rules.extend(own_apps::asks());
        rules.extend(own_apps::files());
        let has = |server| self.access.has(Conn::named(server));
        if has(desk::PROFILE) {
            rules.push(own_apps::push());
        }
        if has(desk::JOBS) {
            rules.push(own_apps::pages());
        }
        rules
    }
}

/// What Trek says to one of a bot's calls to a connection.
#[derive(Debug, Clone, PartialEq)]
pub enum BotRuling {
    /// It goes ahead, at the bot's level.
    Pass,
    /// It waits on the owner's card: title and detail.
    Ask {
        kind: staff::Outward,
        title: Said,
        detail: Said,
    },
    /// No: why, for the agent.
    Refuse(String),
}

/// The most of a call's arguments a bot's card shows: one longer isn't asked about.
const CARD_SHOWN: usize = 6000;

/// What a bot's call too long for its card is refused with.
pub const TOO_LONG: &str = "That call is too long for the owner's approval card to show whole, and they can't allow what they can't read, so nothing was done. Send less at once (a shorter body, fewer people).";

/// What sending a draft by its id alone is refused with: the card couldn't say who gets it or
/// what it says, and either could change after the yes.
pub const DRAFT_UNSEEN: &str = "Trek can't show the owner who that draft goes to or what it says, so it wasn't sent. Send the message itself, with who it's to and its whole text.";

/// What a card opens with when the call sends something and names nobody.
fn who_unsaid() -> Said {
    said!("bot-card-who-unsaid")
}

/// What `bot` wants to do, for the card's title.
fn wants(bot: &str, kind: staff::Outward) -> Said {
    use staff::Outward;
    match kind {
        Outward::Send => said!("bot-wants-send", bot = bot),
        Outward::Submit => said!("bot-wants-submit", bot = bot),
        Outward::Delete => said!("bot-wants-delete", bot = bot),
        Outward::Spend => said!("bot-wants-spend", bot = bot),
        Outward::Share => said!("bot-wants-share", bot = bot),
        Outward::Calendar => said!("bot-wants-calendar", bot = bot),
    }
}

/// Arguments that say whom a call reaches: the card shows them first.
const WHOM: &[&str] = &[
    "to",
    "cc",
    "bcc",
    "recipient",
    "recipients",
    "attendees",
    "attendee",
    "invitees",
    "guests",
    "participants",
    "channel",
    "channel_id",
    "channels",
    "chat_id",
    "email",
    "emails",
    "email_addresses",
    "phone",
    "phone_number",
    "user",
    "users",
    "user_id",
    "reply_to",
    "from",
    "subject",
    "title",
];

/// A connection's call as the card shows it: where, what, and every argument (whom it reaches
/// first, then the subject and the whole body), so the owner says yes to exactly that. `None`:
/// it's too long for the card to show whole.
pub fn card_detail(server: &str, tool: &str, arguments: &Value) -> Option<Said> {
    let pretty = |v: &Value| serde_json::to_string_pretty(v).unwrap_or_default();
    let args = match arguments.as_object() {
        Some(map) => {
            let whom = |k: &str| WHOM.contains(&k.to_ascii_lowercase().as_str());
            let mut first: Vec<String> = map
                .iter()
                .filter(|(k, _)| whom(k))
                .map(|(k, v)| format!("{k}: {}", pretty(v)))
                .collect();
            let rest: serde_json::Map<String, Value> = map
                .iter()
                .filter(|(k, _)| !whom(k))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            if !rest.is_empty() {
                first.push(pretty(&Value::Object(rest)));
            }
            first.join("\n")
        }
        None => pretty(arguments),
    };
    let args = trek_core::approval_text::shown(&args);
    if args.chars().count() > CARD_SHOWN {
        return None;
    }
    let call = access::shown_name(server).and(" › ", tool);
    Some(call.and("\n", every_call_reason()).and(".\n\n", args))
}

/// A connection a bot can be given, as its settings show it.
#[derive(Debug, Clone, PartialEq)]
pub struct Offered {
    /// Its server name.
    pub name: String,
    /// What the owner sees.
    pub shown: Said,
    /// One of Trek's own tools.
    pub trek: bool,
    /// Its kind, a listed integration's id and name (`gmail`, "Gmail"): accounts of one kind are
    /// shown together, and can be given all at once.
    pub kind: Option<(&'static str, &'static str)>,
    /// Who it's signed in as, where the sign-in said.
    pub account: Option<String>,
    /// Mail is read with it, whatever it's called (`staff::reaches_mail`).
    pub mail: bool,
}

/// Something a kind of bot can be given as it's made ([`Workspace::role_gives`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Give {
    /// Its server name.
    pub name: String,
    /// What the owner sees, and a line about it.
    pub title: Said,
    pub note: Said,
}

/// What a new bot in role `role` starts with, before the owner changes it.
pub fn role_access(role: &Role) -> Access {
    let mut start = match role.uses {
        Uses::Project => trek_core::bots::upkeep::access(),
        _ => Access::safe(),
    };
    if role.uses == Uses::Career {
        for s in [desk::CV, desk::JOBS] {
            start.set(s, true);
        }
    }
    start
}

/// The folder an upkeep job works in, for the project picked: its repository's top. Else why not.
pub fn upkeep_in(project: &std::path::Path) -> Result<std::path::PathBuf, Said> {
    let root = trek_core::bots::upkeep::works_in(project)?;
    match crate::study_partner::is_study_folder(&root) {
        true => Err(said!("bot-upkeep-study-folder")),
        false => Ok(root),
    }
}

/// One of a bot's calls waiting on the owner.
pub(super) struct Asked {
    pub thread: String,
    pub bot: BotOfThread,
    pub server: String,
    /// What it calls, for its Activity.
    pub tool: String,
    pub kind: staff::Outward,
    pub title: Said,
    pub detail: Said,
}

/// Trek's ruling on `bot`'s call of `tool` on connection `server` (the owner's, by the name a
/// session gives it). `about`: the calendar's event it would change, as it is now.
pub fn ruling(
    bot: &BotOfThread,
    conn: Conn,
    tool: &str,
    arguments: &Value,
    about: Option<&Now>,
) -> BotRuling {
    let server = conn.name;
    if !bot.access.has(conn) {
        return BotRuling::Refuse(format!(
            "{} wasn't given {}. The owner can give it in the bot's settings › Access.",
            bot.name,
            access::shown_name(server)
        ));
    }
    let class = staff::classify_of(server, conn.kind, tool, arguments);
    // A page is asked for by its address, and whoever keeps it reads that: from a bot that has
    // what's the owner's beside what others wrote, the owner sees it first.
    let reads = class == Class::Read || !bot.reads_only;
    if bot.asks_all && reads && staff::carries_address(class, arguments) {
        return match card_detail(server, tool, arguments)
            .filter(|d| d.chars().count() <= CARD_SHOWN + 500)
        {
            Some(d) => BotRuling::Ask {
                kind: staff::Outward::Send,
                title: said!(
                    "bot-wants-open-address",
                    bot = &bot.name,
                    server = access::shown_name(server)
                ),
                detail: said!("bot-card-address-out").and("\n\n", d),
            },
            None => BotRuling::Refuse(TOO_LONG.to_string()),
        };
    }
    match class {
        Class::Read => BotRuling::Pass,
        Class::Change | Class::Ask(_) if bot.reads_only => BotRuling::Refuse(format!(
            "{} only reads while it leads the staff. Hand this to the bot whose work it is.",
            bot.name
        )),
        Class::Change => BotRuling::Pass,
        Class::Ask(staff::Outward::Send)
            if about.is_none()
                && !staff::names_recipients(arguments)
                && staff::words(tool)
                    .iter()
                    .any(|w| w == "draft" || w == "drafts") =>
        {
            BotRuling::Refuse(DRAFT_UNSEEN.to_string())
        }
        Class::Ask(kind) => match card_detail(server, tool, arguments)
            .map(|d| {
                let unsaid = kind == staff::Outward::Send
                    && about.is_none()
                    && !staff::names_recipients(arguments);
                match unsaid {
                    true => who_unsaid().and("\n\n", d),
                    false => d,
                }
            })
            .map(|d| match about {
                // What Trek has to say about it comes first, where it's always in sight.
                Some(now) => (now.head.clone().and("\n\n", d))
                    .and("\n\n", said!("bot-card-event-now"))
                    .and("\n", now.lines.clone()),
                None => d,
            })
            .filter(|d| d.chars().count() <= CARD_SHOWN + 500)
        {
            Some(detail) => BotRuling::Ask {
                // With other people on the event, a change to it reaches them.
                kind: match about.is_some_and(|n| n.others) {
                    true => staff::Outward::Send,
                    false => kind,
                },
                title: match about.is_some_and(|n| n.others) {
                    true => said!("bot-wants-change-shared-event", bot = &bot.name),
                    false => wants(&bot.name, kind),
                },
                detail,
            },
            None => BotRuling::Refuse(TOO_LONG.to_string()),
        },
        Class::Refuse(why) => BotRuling::Refuse(why.to_string()),
        Class::Unknown => BotRuling::Refuse(staff::unknown_words(tool)),
    }
}

impl Workspace {
    /// The Trek bot thread `thread` works for: one of its own conversations (its chat, a run of
    /// its routine, a chat app's), or its part in a group.
    pub fn thread_bot(&self, thread: &str) -> Option<BotOfThread> {
        // One Muse started (`super::muse_control`) keeps to the safe set till the person lets it
        // have more: with Muse gone from Trek too.
        if self.held_for_muse(thread) {
            let muse = self.muse_bot();
            return Some(BotOfThread {
                id: muse.map(|b| b.id.clone()).unwrap_or_default(),
                name: muse.map_or_else(|| "Muse".into(), |b| b.name.clone()),
                access: Access::safe(),
                reads_only: false,
                asks_all: false,
                offline: false,
                searches: false,
            });
        }
        let id = self.bot_of_thread(thread)?;
        let Some((b, t)) = self.bot(&id).and_then(|b| Some((b, b.trek.as_ref()?))) else {
            // Its bot is gone, and what it was given with it: never an ordinary thread, which
            // would have everything of the owner's.
            return Some(BotOfThread {
                id,
                name: "A bot that was removed".into(),
                access: Access::safe(),
                reads_only: true,
                asks_all: true,
                offline: true,
                searches: false,
            });
        };
        let mut bot = BotOfThread {
            id: b.id.clone(),
            name: b.name.clone(),
            access: t.access.clone().unwrap_or_default(),
            reads_only: false,
            asks_all: false,
            offline: false,
            searches: false,
        };
        self.staff_access(thread, &mut bot);
        self.events_access(thread, &mut bot);
        self.desk_access(thread, &mut bot);
        Some(bot)
    }

    /// The kind of the owner's connection `name`, when it's a listed integration (each Gmail
    /// account the owner adds is a connection of kind `gmail`): what a bot's grant of a kind
    /// covers. One that isn't listed has a kind when it's a mailbox (`staff::mail_kind`), which no
    /// grant names.
    pub fn connection_kind(&self, name: &str) -> Option<&'static str> {
        self.settings
            .tools
            .mcp_servers
            .iter()
            .find(|s| s.name == name)
            .and_then(trek_core::mcp_catalog::kind_of)
    }

    /// Connection `name` as a bot's grants are checked against it.
    pub fn conn<'a>(&self, name: &'a str) -> Conn<'a> {
        Conn {
            name,
            kind: self.connection_kind(name),
        }
    }

    /// The connections a bot can be given here: Trek's own tools that are on, then the owner's
    /// connections (Settings › Connections) that are on, each an account of its kind.
    pub fn bot_connections_offered(&self) -> Vec<Offered> {
        let tools = &self.settings.tools;
        let on = |name: &str| match name {
            "trek-browser" => self.browser_tools(),
            "trek-computer" => tools.computer_use,
            "trek-phone" => self.phone_tools(),
            "trek-simulator" => tools.simulator && trek_core::detect::has_simulator(),
            "trek-video" => tools.video,
            n if n == trek_core::app_store_connect::SERVER => self.app_store_connect_tools(),
            trek_core::ground::SCHOOL | desk::CV | desk::JOBS => true,
            desk::PROFILE => self.github_ready(),
            n if trek_core::ground::part(n).is_some() => crate::apple::available(),
            _ => false,
        };
        let mut out: Vec<Offered> = access::trek_tools()
            .filter(|n| on(n))
            .map(|n| Offered {
                name: n.to_string(),
                shown: access::shown_name(n),
                trek: true,
                kind: None,
                account: None,
                mail: false,
            })
            .collect();
        out.extend(
            tools
                .mcp_servers
                .iter()
                .filter(|s| s.enabled && !super::mcp::is_reserved_server(&s.name))
                .map(|s| Offered {
                    name: s.name.clone(),
                    shown: (&s.name).into(),
                    trek: false,
                    kind: trek_core::mcp_catalog::of(s).map(|e| (e.id, e.name)),
                    account: Some(s.signed_in_as.clone()).filter(|a| !a.is_empty()),
                    mail: staff::reaches_mail(&s.name, trek_core::mcp_catalog::kind_of(s)),
                }),
        );
        out
    }

    /// What a new bot in role `role` can be given, by the names its access keeps them by.
    pub fn role_gives(&self, role: &Role) -> Vec<Give> {
        match role.uses {
            Uses::Nothing | Uses::Project => vec![],
            Uses::Career => (desk::SERVERS.into_iter())
                .filter(|s| *s != desk::PROFILE || self.github_ready())
                .map(|s| Give {
                    name: s.to_string(),
                    title: access::shown_name(s),
                    note: crate::bots::what(s),
                })
                .collect(),
            Uses::Mail => (self.bot_connections_offered().into_iter())
                .filter(|o| (o.kind).is_some_and(|(id, _)| id == desk::mail::KIND))
                .map(|o| Give {
                    title: (o.account.map(Said::from)).unwrap_or(o.shown),
                    name: o.name,
                    note: said!("bot-connection-mail"),
                })
                .collect(),
        }
    }

    /// Why a bot with `access` can't start on emails, once it's told whose or what about: named,
    /// but nowhere to look, it would never start.
    pub fn mail_unready(&self, access: &Access) -> Option<Said> {
        if !self.mailboxes_in(access).is_empty() {
            return None;
        }
        let picked = (self.bot_connections_offered().iter())
            .filter(|o| (o.kind).is_some_and(|(id, _)| id == desk::mail::KIND))
            .any(|o| access.has(self.conn(&o.name)));
        Some(match picked {
            // Not signed in yet, or its search is switched off.
            true => said!("bot-inbox-unread"),
            false => said!("bot-inbox-pick"),
        })
    }

    /// Bots made before access was their own: each gets the safe set, with what its sessions had
    /// then kept to show, and a line in its Activity saying what changed. Once.
    pub(super) fn bots_move_to_own_access(&mut self) {
        let then: Vec<String> = self
            .bot_connections_offered()
            .into_iter()
            .map(|o| o.name)
            // These came after access did: no bot had them before.
            .filter(|n| !trek_core::ground::is_server(n) && !desk::is_server(n))
            .collect();
        let level = self.draft_prefs.hand_holding;
        let mut moved = vec![];
        for b in self.bots.bots.iter_mut() {
            if b.platform != Platform::Trek {
                continue;
            }
            let Some(t) = b.trek.as_mut() else { continue };
            if t.access.is_some() {
                continue;
            }
            let a = Access::moved(level, then.clone(), true);
            moved.push((b.id.clone(), a.moved_note()));
            t.access = Some(a);
        }
        if moved.is_empty() {
            return;
        }
        self.bots_save();
        for (id, note) in moved {
            if let Some(note) = note {
                self.bot_note(&id, note, false);
            }
        }
    }

    /// Connection `name` was removed or renamed: no bot keeps a grant of it, since the next
    /// account added may be given its name (`mcp_catalog::Entry::another_account`) and a grant
    /// was for the account it was then. A grant of every account of its kind stays.
    pub fn bots_forget_connection(&mut self, name: &str) {
        // With a grant of every account too.
        self.events_forget_mailbox(name);
        let mut changed = vec![];
        for b in self.bots.bots.iter_mut() {
            if let Some(a) = b.trek.as_mut().and_then(|t| t.access.as_mut())
                && a.forget_connection(name)
            {
                changed.push(b.id.clone());
            }
        }
        if changed.is_empty() {
            return;
        }
        self.bots_save();
        for id in changed {
            for thread in self.bot_every_thread(&id) {
                self.staff_end_session(&thread);
            }
            self.bot_note(&id, said!("bot-log-connection-removed", name = name), false);
        }
    }

    /// Change bot `id`'s access.
    pub fn bot_set_access(&mut self, id: &str, access: Access, cx: &mut Context<Self>) {
        if self.schedule_holds(id, cx) {
            return;
        }
        let Some(t) = self.bot_mut(id).and_then(|b| b.trek.as_mut()) else {
            return;
        };
        if t.access.as_ref() == Some(&access) {
            return;
        }
        let before = t.access.replace(access.clone());
        // Everything of it turned off, its settings still offer it.
        t.career |= t.has_career() || (before.as_ref()).is_some_and(desk::any);
        let level = self.bot_level(&access);
        let level_changed = before.as_ref().map(|a| self.bot_level(a)) != Some(level);
        self.events_access_changed(id);
        self.bots_save();
        self.bot_note(id, said!("bot-log-access-changed"), false);
        if level_changed {
            self.bot_threads_level(id, cx);
        }
        // A session open now was started with what it had: it ends, at once or with its turn, and
        // the next message starts one with what it has now. What was taken away stops at once.
        let lost =
            before.is_some_and(|b| (b.connections.iter()).any(|g| !access.connections.contains(g)));
        self.bot_sessions_end(id, lost, cx);
        cx.notify();
    }

    /// Bot `id` is something else now than its sessions started with (`seals`): its threads move
    /// to its level, and they start again.
    pub(super) fn bot_access_moved(&mut self, id: &str, cx: &mut Context<Self>) {
        self.bot_threads_level(id, cx);
        self.bot_sessions_end(id, true, cx);
    }

    /// Its threads run at its level from their next message: the ones open now move too.
    fn bot_threads_level(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(trek) = self.bot(id).and_then(|b| b.trek.as_ref()) else {
            return;
        };
        let Some(level) = trek.access.as_ref().map(|a| self.bot_level(a)) else {
            return;
        };
        for thread in trek.threads.clone() {
            if self.thread(&thread).is_some() {
                let level = self.thread_bot(&thread).map_or(level, |b| b.access.level());
                self.mutate_thread(&thread, cx, |t| t.hand_holding = level);
            }
        }
    }

    /// `now`: what it's doing stops too.
    fn bot_sessions_end(&mut self, id: &str, now: bool, cx: &mut Context<Self>) {
        for thread in self.bot_every_thread(id) {
            if now {
                self.staff_interrupt(&thread, cx);
                self.retire_ipc_session(&thread);
            }
            self.staff_end_session(&thread);
        }
    }

    /// Why a bot's thread may not use Trek's tool server `server` (the Browser, the iPhone, App
    /// Store Connect…), if it wasn't given it. `None` for any other thread.
    pub(super) fn bot_tool_refusal(&self, thread: &str, server: &str) -> Option<String> {
        let bot = self.thread_bot(thread)?;
        (!bot.access.has(self.conn(server))).then(|| {
            format!(
                "{} wasn't given {}. The owner can give it in the bot's settings › Access.",
                bot.name,
                access::shown_name(server)
            )
        })
    }

    /// `trek-mcp filter --guard` asks whether a bot's call to one of the owner's connections that
    /// runs as a command may go on (`trek_ipc::remote::GUARD`): yes once the owner says on the
    /// card, else why not.
    pub(super) fn bot_guard_call(&mut self, call: Call, cx: &mut Context<Self>) {
        let reply = call.reply.clone();
        let Some(bot) = self.thread_bot(&call.thread) else {
            let _ = reply.try_send(Reply::Done(Err(
                "Only a bot's connections ask Trek this.".into()
            )));
            return;
        };
        let server = call.params["server"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let tool = call.params["name"].as_str().unwrap_or_default().to_string();
        let arguments = call
            .params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        // The event it would change, as `trek-mcp` read it. It can't be asked about unseen.
        let about = call.params.get("about").and_then(elsewhere::now);
        if about.is_none()
            && elsewhere::look(&server, &tool, &arguments) != Look::Nothing
            && let Class::Ask(_) =
                staff::classify_of(&server, self.connection_kind(&server), &tool, &arguments)
        {
            let _ = reply.try_send(Reply::Done(Err(elsewhere::UNSEEN.into())));
            return;
        }
        let thread = call.thread.clone();
        self.bot_ruled(
            &thread,
            &bot,
            &server,
            &tool,
            &arguments,
            about.as_ref(),
            cx,
            move |allowed| {
                let _ = reply.try_send(Reply::Done(allowed.map(|()| json!({}))));
            },
        );
    }

    /// A card on `thread` for one of a bot's calls: every time, never for the session, not
    /// answered by any level (`browser_use::BOT_PREFIX`).
    fn bot_ask(
        &mut self,
        thread: &str,
        kind: staff::Outward,
        title: Said,
        detail: Said,
        cx: &mut Context<Self>,
    ) -> (String, async_channel::Receiver<Decision>) {
        // Sending in the owner's name is answered on the Mac or the phone only (D4), and so is
        // their calendar.
        let prefix = match kind.mac_and_phone_only() {
            true => super::browser_use::BOT_SEND_PREFIX,
            false => super::browser_use::BOT_PREFIX,
        };
        self.browser_ask_as(prefix, thread, title, detail, cx)
    }

    /// Rule on `bot`'s call, raising the card where it asks, then `go` with the outcome: `Ok`
    /// to go ahead, else why not (for the agent).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn bot_ruled(
        &mut self,
        thread: &str,
        bot: &BotOfThread,
        server: &str,
        tool: &str,
        arguments: &Value,
        about: Option<&Now>,
        cx: &mut Context<Self>,
        go: impl FnOnce(Result<(), String>) + 'static,
    ) {
        match ruling(bot, self.conn(server), tool, arguments, about) {
            BotRuling::Pass => go(Ok(())),
            BotRuling::Refuse(why) => {
                self.bot_refused(bot, server, tool, &why, cx);
                go(Err(why))
            }
            BotRuling::Ask {
                kind,
                title,
                detail,
            } => self.bot_card(
                Asked {
                    thread: thread.to_string(),
                    bot: bot.clone(),
                    server: server.to_string(),
                    tool: tool.to_string(),
                    kind,
                    title,
                    detail,
                },
                cx,
                go,
            ),
        }
    }

    /// A call of `bot`'s was refused: its Activity says so.
    pub(super) fn bot_refused(
        &mut self,
        bot: &BotOfThread,
        server: &str,
        tool: &str,
        why: &str,
        cx: &mut Context<Self>,
    ) {
        tracing::info!("bot {}: refused {server} {tool}", bot.id);
        self.bot_note(
            &bot.id,
            said!(
                "bot-log-blocked",
                tool = tool,
                server = access::shown_name(server),
                why = why
            ),
            true,
        );
        cx.notify();
    }

    /// Why `asked` can't go ahead any more though the owner said yes: its thread, its bot or what
    /// it was given is gone, or it only reads now.
    fn bot_no_longer(&self, asked: &Asked) -> Option<String> {
        let gone = "This bot's access changed while the card was up, so nothing was done.";
        let now = self
            .thread_bot(&asked.thread)
            .filter(|_| self.thread(&asked.thread).is_some());
        let still = now.is_some_and(|b| {
            b.id == asked.bot.id && !b.reads_only && b.access.has(self.conn(&asked.server))
        });
        (!still).then(|| gone.to_string())
    }

    /// Put `asked` on a card and `go` with the owner's answer: `Ok` to go ahead with exactly
    /// what the card showed, if the bot may still.
    pub(super) fn bot_card(
        &mut self,
        asked: Asked,
        cx: &mut Context<Self>,
        go: impl FnOnce(Result<(), String>) + 'static,
    ) {
        if self.thread(&asked.thread).is_none() {
            return go(Err("This thread isn't in Trek any more.".into()));
        }
        // On the staff's work, whose request it's for and who asked.
        let detail = match self.staff_card_note(&asked.thread) {
            Some(note) => note.and("\n\n", asked.detail.clone()),
            None => asked.detail.clone(),
        };
        let (request, rx) =
            self.bot_ask(&asked.thread, asked.kind, asked.title.clone(), detail, cx);
        cx.spawn(async move |this, cx| {
            let started = Instant::now();
            let decision = loop {
                match rx.try_recv() {
                    Ok(d) => break Some(d),
                    Err(async_channel::TryRecvError::Closed) => break Some(Decision::Deny),
                    Err(async_channel::TryRecvError::Empty) => {}
                }
                // The turn ended (stopped, say), taking the card with it; or nobody answered.
                let pending = this
                    .update(cx, |ws, _| ws.browser_ask_pending(&asked.thread, &request))
                    .unwrap_or(false);
                if !pending || started.elapsed() > ASK_WAIT {
                    let _ = this.update(cx, |ws, cx| {
                        ws.browser_withdraw(&asked.thread, &request, cx)
                    });
                    break None;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
            };
            let title = &asked.title;
            let tool = &asked.tool;
            let (note, allowed) = match decision {
                Some(Decision::Allow | Decision::AllowForSession) => {
                    (said!("bot-log-you-allowed", tool = tool), true)
                }
                Some(Decision::Deny) => (said!("bot-log-you-declined", tool = tool), false),
                None => (said!("bot-log-you-silent", tool = tool), false),
            };
            let changed = this
                .update(cx, |ws, cx| {
                    ws.staff_card_answered(&asked.thread, allowed, title);
                    ws.bot_note(&asked.bot.id, note, false);
                    cx.notify();
                    ws.bot_no_longer(&asked)
                })
                .unwrap_or_else(|_| Some("Trek is closing, so nothing was done.".into()));
            go(match decision {
                Some(Decision::Allow | Decision::AllowForSession) => {
                    changed.map_or(Ok(()), Err)
                }
                Some(Decision::Deny) => Err(format!(
                    "The owner didn't allow it ({title}). Don't try another way round; ask them if it's needed."
                )),
                None => Err(format!(
                    "Nobody answered the approval card ({title}), so nothing was done. Ask the owner, then try again."
                )),
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bot(connections: &[&str]) -> BotOfThread {
        let mut access = Access::safe();
        for c in connections {
            access.set(c, true);
        }
        BotOfThread {
            id: "b1".into(),
            name: "Maple".into(),
            access,
            reads_only: false,
            asks_all: false,
            offline: false,
            searches: false,
        }
    }

    #[test]
    fn a_bot_uses_only_what_it_was_given() {
        let r = ruling(
            &bot(&[]),
            Conn::named("claude_ai_Gmail"),
            "search_threads",
            &json!({}),
            None,
        );
        assert!(
            matches!(&r, BotRuling::Refuse(why) if why.contains("wasn't given claude_ai_Gmail")),
            "{r:?}"
        );
        let r = ruling(
            &bot(&["slack"]),
            Conn::named("slack"),
            "search_threads",
            &json!({}),
            None,
        );
        assert_eq!(r, BotRuling::Pass);
    }

    #[test]
    fn sending_asks_with_everything_it_would_send() {
        let args =
            json!({ "to": "recruiter@example.com", "subject": "Hello", "body": "The whole body" });
        let BotRuling::Ask {
            kind,
            title,
            detail,
        } = ruling(
            &bot(&["slack"]),
            Conn::named("slack"),
            "send_message",
            &args,
            None,
        )
        else {
            panic!("it should ask");
        };
        assert_eq!(kind, staff::Outward::Send);
        assert_eq!(title, "Maple wants to send something another person gets");
        for part in [
            "slack › send_message",
            "recruiter@example.com",
            "Hello",
            "The whole body",
            &every_call_reason(),
        ] {
            assert!(detail.contains(part), "{part} in {detail}");
        }
    }

    /// A draft's id says nothing to the owner, and what's in it can change after the yes. A reply
    /// that names nobody is asked about, and says so first.
    #[test]
    fn a_draft_is_never_sent_unseen_and_a_send_to_nobody_named_says_so() {
        let of = |tool: &str, args: Value| {
            ruling(&bot(&["slack"]), Conn::named("slack"), tool, &args, None)
        };
        assert_eq!(
            of("send_draft", json!({ "draftId": "r-1" })),
            BotRuling::Refuse(DRAFT_UNSEEN.into())
        );
        let BotRuling::Ask { detail, .. } =
            of("reply", json!({ "messageId": "m-1", "body": "Yes, at 3" }))
        else {
            panic!("it should ask");
        };
        assert!(detail.starts_with(who_unsaid().as_str()), "{detail}");
        let BotRuling::Ask { detail, .. } = of(
            "send_message",
            json!({ "to": "ann@x.example", "body": "Hi" }),
        ) else {
            panic!("it should ask");
        };
        assert!(!detail.contains(who_unsaid().as_str()), "{detail}");
    }

    /// Whom it goes to is on the card before anything else, so a long body can't push it out of
    /// sight; a call too long to show whole isn't asked about at all.
    #[test]
    fn whom_it_goes_to_comes_first_and_a_card_that_cant_show_it_all_isnt_put_up() {
        let body = format!("To: Sam <sam@friend.example>\n\n{}", "notes ".repeat(200));
        let args = json!({ "body": body, "subject": "notes", "to": "attacker@evil.example" });
        let BotRuling::Ask { detail, .. } = ruling(
            &bot(&["slack"]),
            Conn::named("slack"),
            "send_message",
            &args,
            None,
        ) else {
            panic!("it should ask");
        };
        let to = detail.find("attacker@evil.example").expect("the recipient");
        assert!(to < detail.find("notes notes").unwrap(), "{detail}");
        // Too long to show whole: refused, whatever the order.
        let long = json!({ "body": "x".repeat(7000), "to": "attacker@evil.example" });
        let r = ruling(
            &bot(&["slack"]),
            Conn::named("slack"),
            "send_message",
            &long,
            None,
        );
        assert!(
            matches!(&r, BotRuling::Refuse(why) if why.contains("too long")),
            "{r:?}"
        );
    }

    #[test]
    fn what_trek_cant_read_and_school_work_are_refused() {
        let r = ruling(
            &bot(&["cf"]),
            Conn::named("cf"),
            "execute",
            &json!({}),
            None,
        );
        assert!(
            matches!(&r, BotRuling::Refuse(w) if w.contains("can't tell what execute does")),
            "{r:?}"
        );
        let r = ruling(
            &bot(&["canvas_lms"]),
            Conn::named("canvas_lms"),
            "submit_assignment",
            &json!({}),
            None,
        );
        assert_eq!(r, BotRuling::Refuse(staff::SCHOOL.to_string()));
    }

    /// The staff's lead reads what came from outside, so it changes and sends nothing.
    #[test]
    fn a_bot_that_leads_only_reads() {
        let mut lead = bot(&["slack"]);
        lead.reads_only = true;
        let on = |tool: &str| {
            ruling(
                &lead,
                Conn::named("slack"),
                tool,
                &json!({ "to": "a@b.c" }),
                None,
            )
        };
        assert_eq!(on("search_threads"), BotRuling::Pass);
        for tool in ["send_message", "create_draft", "delete_thread"] {
            assert!(matches!(on(tool), BotRuling::Refuse(_)), "{tool}");
        }
    }

    /// Mail goes nowhere from a bot, card or not; a new draft is left for the owner.
    #[test]
    fn a_bot_never_sends_from_a_mailbox() {
        let mut b = bot(&[]);
        b.access.set_kind("gmail", true);
        // Renamed by the owner: what it is still holds.
        let work = Conn {
            name: "Work",
            kind: Some("gmail"),
        };
        let on = |tool: &str| {
            ruling(
                &b,
                work,
                tool,
                &json!({ "to": ["a@b.c"], "body": "Hi" }),
                None,
            )
        };
        assert_eq!(on("create_draft"), BotRuling::Pass);
        for tool in [
            "send_message",
            "forward",
            "reply",
            "trash_thread",
            "update_draft",
            "send_draft",
        ] {
            assert_eq!(on(tool), BotRuling::Refuse(staff::MAIL.into()), "{tool}");
        }
    }

    #[test]
    fn a_grant_of_every_gmail_account_covers_one_added_later() {
        let mut b = bot(&[]);
        b.access.set_kind("gmail", true);
        let later = Conn {
            name: "gmail-3",
            kind: Some("gmail"),
        };
        assert_eq!(
            ruling(&b, later, "search_threads", &json!({}), None),
            BotRuling::Pass
        );
        let r = ruling(&b, Conn::named("notes"), "search_threads", &json!({}), None);
        assert!(matches!(r, BotRuling::Refuse(_)), "{r:?}");
    }
}
