//! Secrets by reference, the workspace's part (`trek_core::secrets`): `list_secrets`,
//! `run_with_secrets` and `use_secret` from an agent's session come here over Trek's channel, and
//! `browser_fill_secret` from Trek's Browser (`secret_fill`), which fills the page itself.
//!
//! Each use puts a card on the thread (and the phone) naming the reference, what happens to it
//! (the whole command, or "a file for this turn") and the agent's reason, unless a grant the user
//! made for this project covers it. The card is asked at every access level, Full access
//! included: it's about where a secret goes, not how the agent works. Its answers:
//!
//! - **Deny**, **Allow once**.
//! - **Allow in this project…**: for an hour, until Trek quits, or always (one exact reference
//!   only). On the phone and in the editor's card that is "Allow for session", which makes a grant
//!   until Trek quits (the phone asks for Face ID first, and only when the Mac lets phones do it).
//! - **Allow for this bot…**, in a bot's thread: the same lengths, for that bot alone and in no
//!   project's name. It answers in the owner's own chats with the bot and on its schedule's runs.
//!   Where someone else's words begin the work (a chat app, a group, the staff, Muse, a plugin),
//!   each use asks ([`Workspace::secret_each_time`]).
//!
//! Only after a yes does Trek fetch the value (a Keychain read, or the provider's own CLI), off the
//! main thread; it is registered for scrubbing, used, and dropped. A command Trek
//! runs is still subject to the user's deny rules, and one that a rule asks about, or that the
//! thread's level would ask about (below Auto), or that Codex's sandbox would have held (below
//! Full access), gets its card even under a grant. A bot is never at Full access and asks first
//! unless its owner says otherwise, so there its grant is for the one command the card showed, to
//! the letter: that's been asked about, and any other still is. Every request, answer and outcome
//! goes to the audit log (`secrets::audit`).

use super::{Item, Workspace};
use crate::ipc::{Call, Reply};
use gpui_kit::{AppContext as _, Context};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use trek_agents::Decision;
use trek_core::secrets::grants::{self, Exact, Grant, Length, Whose};
use trek_core::secrets::{Mode, Provider, Reference, audit, hosts, providers, run};
use trek_core::{AgentId, HandHolding};
use trek_i18n::{Said, said};
use zeroize::Zeroizing;

/// A secret's card: asked at every access level (the Browser's each-time prefix), and allowed for
/// longer only as a grant.
pub(super) const PREFIX: &str = "trek-browser-ask-each-time-secret-use-";

/// How long a card waits for the user.
const ASK_WAIT: Duration = Duration::from_secs(15 * 60);
/// The most secrets one command may take.
const MAX_SECRETS: usize = 8;
/// The longest command line Trek takes.
const MAX_COMMAND: usize = 8000;
/// The most of an agent's reason a card shows.
const MAX_WHY: usize = 400;

/// Whether approval `request_id` is a secret's card.
pub fn is_card(request_id: &str) -> bool {
    request_id.starts_with(PREFIX)
}

/// The length the user picked on a card's "Allow in this project…" or "Allow for this bot…" menu,
/// by its request id: the card then answers "allow for session", and the grant lasts this long.
static CHOSEN: LazyLock<Mutex<HashMap<String, Length>>> = LazyLock::new(Default::default);

/// An agent's reason as a card shows it: one line, with nothing in it that draws nothing or turns
/// the card's text around.
fn reason(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control() && !trek_core::secrets::reference::invisible(*c))
        .take(MAX_WHY)
        .collect()
}

/// What the card's menu offers for `request_id`'s references.
pub fn lengths(references: &[String]) -> Vec<Length> {
    [Length::Hour, Length::UntilQuit, Length::Always]
        .into_iter()
        .filter(|l| {
            references
                .iter()
                .all(|r| grants::lengths_for(r).contains(l))
        })
        .collect()
}

/// What a secret's card is about, for the card's own menu.
#[derive(Debug, Clone, Default)]
pub struct CardInfo {
    pub references: Vec<String>,
    /// Whether it may be allowed for longer than once.
    pub grants: bool,
    /// Why it's asked every time in this thread, as `EveryTime::Trek` names it
    /// ([`Workspace::secret_each_time`]).
    pub each_time: Option<&'static str>,
    /// The bot it would be allowed for, by name; `None`: the thread's project.
    pub bot: Option<String>,
    /// What allowing it for that bot gives it, said beside the choice.
    pub longer: Option<String>,
}

/// What a card for a secret says Trek always asks about, when Muse's words are behind it.
const MUSE_REASON: &str = "a secret in work Muse asked for";
/// When a bot that was removed asks.
const BOT_REASON: &str = "a secret a bot uses";
/// When a bot asks in a group: the others' words are in what it's told.
const GROUP_REASON: &str = "a secret a bot uses in a group";
/// When it's the staff's work: its lead, not the owner, says what to do.
const STAFF_REASON: &str = "a secret a bot uses in the staff's work";
/// When a chat app's people, or a plugin, write in the bot's thread.
const OTHERS_REASON: &str = "a secret in a bot's chat that someone else writes in";
/// When something that happened started the work.
const EVENT_REASON: &str = "a secret in work a bot started by itself";
/// On Linux, where the user says yes to each sign-in an agent has filled.
const FILL_REASON: &str = "a sign-in an agent has Trek fill";
/// When there's no saying what a yes for longer would cover.
const UNREAD_REASON: &str = "a bot's command when it can't tell where a secret goes";

/// The references on each open card, by request id.
static CARDS: LazyLock<Mutex<HashMap<String, CardInfo>>> = LazyLock::new(Default::default);

pub fn card_info(request_id: &str) -> Option<CardInfo> {
    CARDS.lock().unwrap().get(request_id).cloned()
}

/// Why the secret's card `request_id` is asked every time, if it is.
pub(super) fn each_time(request_id: &str) -> Option<&'static str> {
    CARDS.lock().unwrap().get(request_id)?.each_time
}

/// The bot that asks, in a thread of its own.
#[derive(Debug, Clone)]
struct ForBot {
    id: String,
    name: String,
}

/// A use being asked about.
struct Ask {
    thread: String,
    title: String,
    project: Option<String>,
    /// The bot whose thread it is: its grants count here, and the project's don't.
    bot: Option<ForBot>,
    agent: String,
    mode: Mode,
    /// `(variable, reference)`.
    secrets: Vec<(String, Reference)>,
    command: String,
    cwd: std::path::PathBuf,
    timeout: Duration,
    hosts: Result<BTreeSet<String>, String>,
    /// A bot's command: allowed for longer, it's this one alone.
    only_exact: bool,
    why: String,
    /// What it fills (`Mode::Fill`).
    fill: Option<FillInto>,
    /// Why the user's grants don't count for it ([`Workspace::secret_each_time`]).
    each_time: Option<&'static str>,
}

/// The field of the page a fill goes into.
#[derive(Debug, Clone)]
struct FillInto {
    /// The origin it goes to, as WebKit gave it: the page's, or that of the frame from another
    /// site the field is in.
    origin: String,
    /// The origin of the page that frame is in, when the field is in one.
    inside: Option<String>,
    /// `password`, `username` or `otp`.
    field: String,
    /// The login of the Browser's vault it is (`vault://`).
    saved: Option<SavedLogin>,
    /// The other origins the field's form can be sent to, with spaces between.
    sends: String,
    /// An agent ran a script at this site since Trek opened.
    scripted: bool,
}

/// Where a fill goes, as the Browser found it.
#[derive(Debug, Clone, Default)]
pub struct FillPage {
    /// The origin it goes to, as WebKit gave it: the page's, or that of the frame from another
    /// site the field is in.
    pub origin: String,
    /// The origin of the page that frame is in, when the field is in one.
    pub inside: Option<String>,
    /// `password`, `username` or `otp`.
    pub field: String,
    /// The other origins the field's form can be sent to, with spaces between.
    pub sends: String,
    /// An agent ran a script at this site since Trek opened.
    pub scripted: bool,
}

#[derive(Debug, Clone)]
// Windows fills no sign-ins yet.
#[cfg_attr(not(any(target_os = "macos", target_os = "linux")), allow(dead_code))]
struct SavedLogin {
    id: String,
    /// The origin it was saved for: the page's, or another of its site.
    origin: String,
    username: String,
}

/// How the user confirms an agent's fill of a saved login: each time, unlike one of their own.
fn confirms() -> &'static str {
    #[cfg(target_os = "linux")]
    if crate::panels::browser::password_asks_an_administrator() {
        return "Your desktop then asks for an administrator's password, each time.";
    }
    if cfg!(target_os = "linux") {
        "Your desktop then asks for your password, each time."
    } else {
        "Touch ID or your password confirms it."
    }
}

impl FillInto {
    /// The kind of field, in words.
    fn kind(&self) -> &'static str {
        match self.field.as_str() {
            "otp" => "one-time code",
            "username" => "user name",
            _ => "password",
        }
    }
}

/// A value the user allowed, on its way into the page (`panels::browser`): given back with how
/// that went (`Workspace::secret_filled`).
pub struct FillReady {
    ask: Ask,
    how: Said,
    pub value: Zeroizing<String>,
}

impl FillReady {
    pub fn reference(&self) -> &str {
        self.ask
            .secrets
            .first()
            .map(|(_, r)| r.text.as_str())
            .unwrap_or_default()
    }
}

/// Where a use's outcome goes.
#[derive(Clone)]
#[cfg_attr(not(any(target_os = "macos", target_os = "linux")), allow(dead_code))]
enum To {
    /// The agent's own call.
    Agent(async_channel::Sender<Reply>),
    /// The Browser, which fills the value in and answers the agent itself.
    Browser(async_channel::Sender<Result<FillReady, String>>),
}

impl To {
    fn fail(&self, why: impl Into<String>) {
        match self {
            To::Agent(tx) => fail(tx, why),
            To::Browser(tx) => {
                let _ = tx.try_send(Err(why.into()));
            }
        }
    }

    /// Nobody waits for it any more (the user took over the Browser): its card goes.
    fn gone(&self) -> bool {
        matches!(self, To::Browser(tx) if tx.is_closed())
    }
}

impl Ask {
    /// Whether it may be allowed for longer than once, or is already: never where each use is asked
    /// about, and a fill only on a public https site, when its form goes nowhere else and no
    /// agent's script was there.
    fn grantable(&self) -> bool {
        // A field in a frame is asked about each time: which page frames the sign-in box is
        // part of what the user allows.
        self.each_time.is_none()
            && self.fill.as_ref().is_none_or(|f| {
                grants::fill_grantable(&f.origin)
                    && f.sends.is_empty()
                    && !f.scripted
                    && f.inside.is_none()
            })
    }

    /// Whose grants answer for it.
    fn whose(&self) -> Option<Whose<'_>> {
        match &self.bot {
            Some(bot) => Some(Whose::Bot(&bot.id)),
            None => self.project.as_deref().map(Whose::Project),
        }
    }

    fn references(&self) -> Vec<String> {
        self.secrets.iter().map(|(_, r)| r.text.clone()).collect()
    }

    fn event(&self, kind: audit::Kind, by: &str, detail: impl Into<String>) -> audit::Event {
        audit::Event {
            kind: Some(kind),
            thread: self.thread.clone(),
            thread_title: self.title.clone(),
            project: self.project.clone().unwrap_or_default(),
            agent: self.agent.clone(),
            machine: crate::remote::computer_name(),
            references: self.references(),
            mode: self.mode.key().into(),
            command: self.command.clone(),
            by: by.into(),
            detail: detail.into(),
            ..Default::default()
        }
    }
}

fn fail(reply: &async_channel::Sender<Reply>, why: impl Into<String>) {
    let _ = reply.try_send(Reply::Done(Err(why.into())));
}

/// The card's words: what happens, to which secrets, and why.
fn card_text(ask: &Ask, new_here: bool) -> (String, String) {
    let title = match ask.secrets.as_slice() {
        [(_, r)] => format!("Use a secret: {}", r.text),
        many => format!("Use {} secrets", many.len()),
    };
    let mut detail = String::new();
    match ask.mode {
        Mode::Run => {
            // Its later lines stand in from the card's own, which say where the secret goes.
            detail.push_str(&format!("$ {}\n", ask.command.replace('\n', "\n    ")));
            for (name, r) in &ask.secrets {
                detail.push_str(&format!("{name} ← {} ({})\n", r.text, r.provider.name()));
            }
            match &ask.hosts {
                Ok(h) if h.is_empty() => detail.push_str("Sends to: no host it names\n"),
                Ok(h) => detail.push_str(&format!(
                    "Sends to: {}\n",
                    h.iter().cloned().collect::<Vec<_>>().join(", ")
                )),
                Err(why) => detail.push_str(&format!("Sends to: can't tell ({why})\n")),
            }
            detail.push_str("Trek runs it; the agent sees its output with the value taken out.\n");
        }
        Mode::File => {
            for (_, r) in &ask.secrets {
                detail.push_str(&format!("{} ({})\n", r.text, r.provider.name()));
            }
            detail.push_str("As a private file the agent reads until this turn ends. A command of the agent's that prints it puts it in what the model sees.\n");
        }
        Mode::Fill => {
            for (_, r) in &ask.secrets {
                detail.push_str(&format!("{} ({})\n", r.text, r.provider.name()));
            }
            if let Some(f) = &ask.fill {
                detail.push_str(&match &f.inside {
                    Some(inside) => format!(
                        "Into the {} field of {}, in a frame on the page at {}\n",
                        f.kind(),
                        f.origin,
                        inside
                    ),
                    None => format!("Into the {} field of {}\n", f.kind(), f.origin),
                });
                if let Some(s) = f.saved.as_ref().filter(|s| s.origin != f.origin) {
                    detail.push_str(&format!("Saved for {}\n", s.origin));
                }
                if f.saved.is_none()
                    && let Some((_, r)) = ask.secrets.first()
                {
                    detail.push_str(&if providers::keeps_websites(r.provider) {
                        format!("If {} lists other websites for this item and not this one, Trek won't fill it.\n", r.provider.name())
                    } else {
                        format!("{} doesn't say which site this is for, so check the address.\n", r.provider.name())
                    });
                }
                if !f.sends.is_empty() {
                    detail.push_str(&format!(
                        "Its form can send it to another site: {}\n",
                        f.sends.replace(' ', ", ")
                    ));
                }
                if f.scripted {
                    detail.push_str("An agent ran a script at this site since Trek opened. What that script left in the site's storage could read what's filled in.\n");
                }
                if !grants::fill_grantable(&f.origin) {
                    detail.push_str("This isn't a public https site. If the agent runs the page, it can read what's filled in.\n");
                }
            }
            let shows = ask.fill.as_ref().is_some_and(|f| f.field != "password");
            let framed = ask.fill.as_ref().is_some_and(|f| f.inside.is_some());
            detail.push_str(match (framed, shows) {
                (false, true) => {
                    "Trek fills this page itself, never a frame inside it. The page shows it as it's typed, so the agent can read it there.\n"
                }
                (false, false) => {
                    "Trek fills this page itself, never a frame inside it; the agent isn't told the value.\n"
                }
                (true, true) => {
                    "Trek fills that frame alone, and only while it's at the address above. The frame shows it as it's typed, so the agent can read it there.\n"
                }
                (true, false) => {
                    "Trek fills that frame alone, and only while it's at the address above; the agent isn't told the value.\n"
                }
            });
            if ask
                .fill
                .as_ref()
                .is_some_and(|f| f.saved.is_some() && f.field == "password")
            {
                detail.push_str(confirms());
                detail.push('\n');
            }
        }
    }
    detail.push_str(&format!("Why: {}", ask.why));
    if new_here {
        let whose = if ask.bot.is_some() { "bot" } else { "project" };
        detail.push_str(&format!("\nNew for this {whose}"));
        detail.push_str(if ask.mode == Mode::Fill {
            " on this page."
        } else {
            "."
        });
    }
    (title, detail)
}

/// What "Allow for this bot…" gives the bot that asks, in words on the card that offers it.
fn longer_for_bot(ask: &Ask) -> Option<String> {
    let bot = &ask.bot.as_ref().filter(|_| ask.grantable())?.name;
    let may = match (ask.mode, &ask.hosts) {
        (Mode::Run, Ok(h)) if !ask.only_exact => format!(
            "run any command that sends it only to {}",
            h.iter().cloned().collect::<Vec<_>>().join(", ")
        ),
        (Mode::Run, _) => "run this exact command again, and no other,".to_string(),
        (Mode::File, _) => {
            "have it in a file again, where Trek can't see what it does with it,".to_string()
        }
        (Mode::Fill, _) => "fill it into this field of this site again".to_string(),
    };
    Some(format!(
        "Allowed for this bot, {bot} may {may} without asking, in your chats with it and on its schedule. That holds even if something it read, such as a web page, put it up to it."
    ))
}

/// The most secrets of one manager `list_secrets` names: an agent's context isn't a directory.
const MAX_NAMES: usize = 100;

/// `list_secrets`' answer with the names the managers give: names and references, never a value.
/// A manager that couldn't say so is named with its reason.
fn with_names(
    mut out: String,
    bitwarden: Option<Result<Vec<trek_core::secrets::bws::Name>, String>>,
    doppler: Option<Result<Vec<String>, String>>,
) -> String {
    let mut list = |provider: Provider, names: Result<Vec<String>, String>| {
        out.push_str(&format!("\n\n{}:", provider.name()));
        match names {
            Err(why) => out.push_str(&format!(" Trek couldn't list its secrets: {why}")),
            Ok(names) if names.is_empty() => out.push_str(" no secrets Trek can reach."),
            Ok(names) => {
                for n in names.iter().take(MAX_NAMES) {
                    out.push_str(&format!("\n- {n}"));
                }
                if names.len() > MAX_NAMES {
                    out.push_str(&format!("\n- and {} more", names.len() - MAX_NAMES));
                }
            }
        }
    };
    if let Some(names) = bitwarden {
        list(
            Provider::BitwardenSecrets,
            names.map(|all| {
                all.iter()
                    .map(|n| {
                        // A name is whatever someone typed: one line of it, and not a long one.
                        let key: String = n.key.split_whitespace().collect::<Vec<_>>().join(" ");
                        let key: String = key
                            .chars()
                            .filter(|c| !trek_core::secrets::reference::invisible(*c))
                            .take(80)
                            .collect();
                        format!("bws://{} ({key})", n.id)
                    })
                    .collect()
            }),
        );
    }
    if let Some(names) = doppler {
        list(Provider::Doppler, names);
    }
    out
}

impl Workspace {
    /// `list_secrets`, `run_with_secrets` or `use_secret` from `call.thread`'s agent.
    pub(super) fn secret_reference_call(&mut self, call: Call, cx: &mut Context<Self>) {
        match call.method.as_str() {
            trek_ipc::LIST_SECRETS => {
                let on = self.settings.secrets.clone();
                let Call { thread, reply, .. } = call;
                // What was used before and the key its grants are sealed with are asked of the
                // Keychain, and the names come from the managers' own CLIs: all off the window's
                // thread.
                let granted = !on.grants.is_empty();
                let used = cx.background_spawn(async move {
                    if granted {
                        grants::key();
                    }
                    audit::read(500).0
                });
                cx.spawn(async move |this, cx| {
                    let used = used.await;
                    let Ok(text) = this.update(cx, |ws, _| ws.list_secrets(&thread, &used)) else {
                        return;
                    };
                    cx.background_spawn(async move {
                        let text = with_names(
                            text,
                            on.bitwarden_secrets.then(trek_core::secrets::bws::names),
                            on.doppler.then(trek_core::secrets::doppler::names),
                        );
                        let _ = reply.try_send(Reply::Done(Ok(json!({ "text": text }))));
                    })
                    .await;
                })
                .detach();
            }
            trek_ipc::RUN_WITH_SECRETS | trek_ipc::USE_SECRET => match self.secret_ask(&call) {
                Ok(ask) => self.secret_use(ask, To::Agent(call.reply), cx),
                Err(why) => fail(&call.reply, why),
            },
            _ => fail(&call.reply, "Trek doesn't know that tool."),
        }
    }

    /// What this thread's project (or its bot) may use, as `list_secrets` tells the agent: never a
    /// value. `log`: the newest lines of the audit log.
    fn list_secrets(&self, thread: &str, log: &[audit::Event]) -> String {
        let s = &self.settings.secrets;
        let project = self.thread(thread).and_then(|t| t.project_id.clone());
        let mut out = String::new();
        let on: Vec<Provider> = Provider::ALL.into_iter().filter(|p| s.on(*p)).collect();
        out.push_str("Password managers connected in Trek:\n");
        for p in &on {
            if *p == Provider::Trek && s.keychain.is_empty() {
                continue;
            }
            out.push_str(&format!("- {}: {}\n", p.name(), p.shape()));
        }
        if !s.keychain.is_empty() {
            out.push_str(&format!("\n{}:\n", Provider::Trek.name()));
            for name in &s.keychain {
                out.push_str(&format!("- keychain://{name}\n"));
            }
        }
        let mut known: BTreeSet<String> = BTreeSet::new();
        let bot = self.thread_bot(thread);
        let whose = match &bot {
            Some(bot) => Some(Whose::Bot(&bot.id)),
            None => project.as_deref().map(Whose::Project),
        };
        if let Some(whose) = whose {
            let saved = grants::verified(&s.grants, grants::key_at_hand().as_ref());
            for g in grants::in_memory().iter().chain(saved.iter()) {
                if g.is(whose) {
                    let one = match &g.exact {
                        Some(one) => format!(
                            ", in {} for this command alone: {}",
                            one.variable, one.command
                        ),
                        None => String::new(),
                    };
                    known.insert(format!("{} (granted{one})", g.pattern));
                }
            }
            for e in log.iter().filter(|e| {
                e.kind == Some(audit::Kind::Used)
                    && match whose {
                        Whose::Project(project) => e.project == project,
                        Whose::Bot(id) => self.bot_of_thread(&e.thread).as_deref() == Some(id),
                    }
            }) {
                known.extend(e.references.iter().cloned());
            }
        }
        if !known.is_empty() {
            out.push_str(match &bot {
                Some(_) => "\nUsed by or granted to this bot before:\n",
                None => "\nUsed or granted in this project before:\n",
            });
            for r in known {
                out.push_str(&format!("- {r}\n"));
            }
        }
        if on.iter().all(|p| *p == Provider::Trek) && s.keychain.is_empty() {
            out = "No password manager is connected in Trek yet, and no key is saved in it. The user connects 1Password or Bitwarden, or saves a key in Trek, in Settings › Passwords & Keys. Until then, request_secret asks them for one.".into();
        } else {
            out.push_str("\nUse one with run_with_secrets (Trek runs your command with it) or use_secret (a file for this turn)");
            if trek_ipc::browser::FILLS {
                out.push_str(", or browser_fill_secret to sign in on a page in the Browser");
                if cfg!(target_os = "linux") {
                    out.push_str(" (which asks the user each time)");
                }
            }
            out.push_str(match (self.secret_each_time(thread), &bot) {
                (Some(_), _) => ". Each use asks the user in this thread, whatever they granted.",
                (None, None) => ". Each use asks the user unless they granted it for this project.",
                (None, Some(_)) => ". Each use asks the user unless they granted it for this bot. One granted for a command alone asks for any other, so write that command the same way each time, to the letter, and run it in the same folder.",
            });
        }
        out
    }

    /// The call's arguments, checked, as a use to ask about.
    fn secret_ask(&self, call: &Call) -> Result<Ask, String> {
        let p = &call.params;
        let text = |k: &str| {
            p.get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or_default()
        };
        let thread = self
            .thread(&call.thread)
            .ok_or("This thread isn't in Trek any more.")?;
        let why = reason(text("why"));
        if why.is_empty() {
            return Err("why is required: say what it's for, so the user can decide.".into());
        }
        let (mode, secrets, command) = if call.method == trek_ipc::RUN_WITH_SECRETS {
            let command = text("command").to_string();
            if command.is_empty() {
                return Err("command is required.".into());
            }
            if command.len() > MAX_COMMAND {
                return Err(format!("A command is at most {MAX_COMMAND} characters."));
            }
            if command
                .chars()
                .any(trek_core::secrets::reference::invisible)
            {
                return Err("The command has invisible characters in it, so the user couldn't read it as it runs. Write them another way (an escape, or a file).".into());
            }
            let env = p
                .get("env")
                .and_then(Value::as_object)
                .filter(|e| !e.is_empty())
                .ok_or("env is required: {\"NAME\": \"op://vault/item/field\"}.")?;
            if env.len() > MAX_SECRETS {
                return Err(format!("At most {MAX_SECRETS} secrets a command."));
            }
            let mut secrets = vec![];
            for (name, r) in env {
                if !trek_core::session_secrets::valid_name(name) {
                    return Err(format!("{name} can't be a variable's name."));
                }
                let r = r
                    .as_str()
                    .ok_or(format!("{name}'s reference isn't text."))?;
                secrets.push((name.clone(), Reference::parse(r)?));
            }
            (Mode::Run, secrets, command)
        } else {
            if p.get("as")
                .and_then(Value::as_str)
                .is_some_and(|a| a != "file")
            {
                return Err("use_secret gives a file (as: \"file\"). To run a command with it, use run_with_secrets.".into());
            }
            let r = Reference::parse(text("reference"))?;
            (Mode::File, vec![(file_name(&r), r)], String::new())
        };
        for (_, r) in &secrets {
            if !self.settings.secrets.on(r.provider) {
                return Err(format!(
                    "{} is off in Trek. The user turns it on in Settings › Passwords & Keys.",
                    r.provider.name()
                ));
            }
        }
        let cwd = match text("cwd") {
            "" => thread.cwd.clone().unwrap_or_else(trek_core::paths::home),
            dir => {
                let dir = std::path::PathBuf::from(dir);
                let dir = if dir.is_absolute() {
                    dir
                } else {
                    thread.cwd.clone().unwrap_or_default().join(dir)
                };
                if !dir.is_dir() {
                    return Err(format!("{} isn't a folder.", dir.display()));
                }
                dir
            }
        };
        let timeout = p
            .get("timeout_seconds")
            .and_then(Value::as_u64)
            .map_or(run::DEFAULT_TIMEOUT, Duration::from_secs)
            .min(run::MAX_TIMEOUT);
        let names: Vec<String> = secrets.iter().map(|(n, _)| n.clone()).collect();
        let hosts = if mode == Mode::Run {
            hosts::of(&command, &names)
        } else {
            Ok(BTreeSet::new())
        };
        let mut ask = Ask {
            thread: call.thread.clone(),
            title: thread.title.clone(),
            project: thread.project_id.clone(),
            bot: self.secret_for_bot(&call.thread),
            agent: thread.agent.display_name(),
            mode,
            secrets,
            command,
            cwd,
            timeout,
            hosts,
            only_exact: false,
            why,
            fill: None,
            each_time: self.secret_each_time(&call.thread),
        };
        if ask.mode == Mode::Run && ask.bot.is_some() && ask.each_time.is_none() {
            match self.secret_bots_command(&ask) {
                Ok(only) => ask.only_exact = only,
                Err(why) => ask.each_time = Some(why),
            }
        }
        Ok(ask)
    }

    /// `browser_fill_secret` from `thread`'s agent: ask the user, then fetch what `reference`
    /// names for the field of the page `into` says. The Browser fills it and says how it went
    /// (`secret_filled`). Dropping the receiver takes the question back.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub fn secret_fill(
        &mut self,
        thread: &str,
        reference: &str,
        into: FillPage,
        why: &str,
        cx: &mut Context<Self>,
    ) -> async_channel::Receiver<Result<FillReady, String>> {
        let (tx, rx) = async_channel::bounded(1);
        let to = To::Browser(tx);
        let page = into.origin.clone();
        let ask = match self.secret_fill_ask(thread, reference, into, why) {
            Ok(ask) => ask,
            Err(why) => {
                to.fail(why);
                return rx;
            }
        };
        let named =
            (ask.secrets[0].1.vault_parts()).map(|(s, u)| (s.to_string(), u.map(str::to_string)));
        // A manager's reference needs nothing looked up, but on Linux its token, and the log's
        // seal, are in a keyring that may be locked.
        if named.is_none() && !cfg!(target_os = "linux") {
            self.secret_use(ask, to, cx);
            return rx;
        }
        // Which of the saved logins it is: the card names it.
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_spawn(async move {
                    let Some((site, username)) = named else {
                        return keyring_open().map(|()| None);
                    };
                    saved_login(&site, username.as_deref(), &page).map(Some)
                })
                .await;
            let _ = this.update(cx, |ws, cx| match found {
                Ok(login) => {
                    let mut ask = ask;
                    if let Some((reference, saved)) = login {
                        ask.secrets[0].1 = reference;
                        if let Some(f) = ask.fill.as_mut() {
                            f.saved = Some(saved);
                        }
                    }
                    ws.secret_use(ask, to, cx);
                }
                Err(why) => to.fail(why),
            });
        })
        .detach();
        rx
    }

    /// A fill's arguments, checked, as a use to ask about.
    #[cfg_attr(not(any(target_os = "macos", target_os = "linux")), allow(dead_code))]
    fn secret_fill_ask(
        &self,
        thread: &str,
        reference: &str,
        into: FillPage,
        why: &str,
    ) -> Result<Ask, String> {
        let (origin, field) = (into.origin.as_str(), into.field.as_str());
        let t = self
            .thread(thread)
            .ok_or("This thread isn't in Trek any more.")?;
        let why = reason(why);
        if why.is_empty() {
            return Err("why is required: say what it's for, so the user can decide.".into());
        }
        let r = Reference::parse_fill(reference)?;
        r.fits_field(field)?;
        if r.provider == Provider::Vault {
            if self.settings.browser.passwords_off {
                return Err("Saved passwords are off in Trek's Browser. The user turns them on in Settings › Passwords & Keys.".into());
            }
            if field == "otp" {
                return Err("A saved login has no one-time code. Name a password manager's reference, or let the user type it.".into());
            }
        } else if !self.settings.secrets.on(r.provider) {
            return Err(format!(
                "{} is off in Trek. The user turns it on in Settings › Passwords & Keys.",
                r.provider.name()
            ));
        }
        // Over plain http anyone on the way could read it, except on this computer.
        let here = ["http://localhost", "http://127.0.0.1", "http://[::1]"]
            .iter()
            .any(|h| origin == *h || origin.strip_prefix(h).is_some_and(|p| p.starts_with(':')));
        if !origin.starts_with("https://") && !here {
            return Err(format!(
                "{origin} isn't https, so Trek won't fill a sign-in there: it would cross the network for anyone to read."
            ));
        }
        Ok(Ask {
            thread: thread.to_string(),
            title: t.title.clone(),
            project: t.project_id.clone(),
            bot: self.secret_for_bot(thread),
            agent: t.agent.display_name(),
            mode: Mode::Fill,
            secrets: vec![(format!("FILLED_{}", field.to_uppercase()), r)],
            command: match &into.inside {
                Some(inside) => {
                    format!("fill the {field} field at {origin} (a frame on {inside})")
                }
                None => format!("fill the {field} field at {origin}"),
            },
            cwd: std::path::PathBuf::new(),
            timeout: Duration::ZERO,
            hosts: Ok(BTreeSet::from([grants::fill_target(origin, field)])),
            only_exact: false,
            why,
            fill: Some(FillInto {
                origin: origin.to_string(),
                inside: into.inside.clone(),
                field: field.to_string(),
                saved: None,
                sends: into.sends.clone(),
                scripted: into.scripted,
            }),
            each_time: (self.secret_each_time(thread))
                .or(cfg!(target_os = "linux").then_some(FILL_REASON)),
        })
    }

    /// The Browser filled `ready` in, or couldn't: for the audit log and the thread's note.
    pub fn secret_filled(
        &mut self,
        ready: FillReady,
        outcome: Result<(), String>,
        cx: &mut Context<Self>,
    ) {
        let FillReady { ask, how, value } = ready;
        drop(value);
        let secrets = ask.references().join(", ");
        match outcome {
            Ok(()) => {
                audit::note(ask.event(audit::Kind::Used, &how, ""));
                let origin = ask
                    .fill
                    .as_ref()
                    .map(|f| f.origin.clone())
                    .unwrap_or_default();
                let note = said!(
                    "notice-secret-filled",
                    secrets = secrets,
                    site = origin,
                    how = how
                );
                self.secret_note(&ask.thread, note, cx);
            }
            Err(why) => {
                audit::note(ask.event(audit::Kind::Failed, &how, why));
                let note = said!("notice-secret-not-filled", secrets = secrets);
                self.secret_note(&ask.thread, note, cx);
            }
        }
    }

    /// Why each use of a secret is asked about in `thread`, whatever the user granted its project
    /// or its bot, if it is. A grant is their word for their own work: it doesn't answer what
    /// Muse's words set going, nor a bot where someone else says what to do
    /// ([`Self::secret_asks_bot`]).
    fn secret_each_time(&self, thread: &str) -> Option<&'static str> {
        (self.secret_muse_behind(thread).then_some(MUSE_REASON))
            .or_else(|| self.secret_asks_bot(thread))
    }

    /// Why a bot is asked each time in `thread`, if it is one of a bot's. Its grants answer only
    /// in its own conversations, where the owner's message or its schedule began the turn: not in
    /// a group (the other bots' words are in what it's told), in the staff's work (its lead gives
    /// the task), or in a chat that people reach from a chat app, or a plugin writes in. Trek
    /// knows those people by a code they were given, not as the owner, so the owner's own phone
    /// there asks too.
    fn secret_asks_bot(&self, thread: &str) -> Option<&'static str> {
        let id = self.bot_of_thread(thread)?;
        if self.staff().whose(thread).is_some() {
            return Some(STAFF_REASON);
        }
        if self.bot_group_threads(&id).iter().any(|t| t == thread) {
            return Some(GROUP_REASON);
        }
        let own = (self.bot(&id).and_then(|b| b.trek.as_ref()))
            .is_some_and(|t| t.threads.iter().any(|t| t == thread));
        if !own {
            return Some(BOT_REASON);
        }
        if self.event_thread(thread) {
            return Some(EVENT_REASON);
        }
        self.bot_hears_others(thread).then_some(OTHERS_REASON)
    }

    /// The bot whose grants count in `thread`, when it's a bot's.
    fn secret_for_bot(&self, thread: &str) -> Option<ForBot> {
        self.thread_bot(thread).map(|b| ForBot {
            id: b.id,
            name: b.name,
        })
    }

    /// Whether the level of `thread` would ask about a command before it ran, or Codex's sandbox
    /// would have held it: Trek runs a secret's command outside the agent's sandbox.
    fn secret_level_asks(&self, thread: &str) -> bool {
        self.thread(thread).is_none_or(|t| match t.hand_holding {
            HandHolding::FullAccess => false,
            HandHolding::Auto => t.agent == AgentId::Codex,
            _ => true,
        })
    }

    /// What a bot's grant for `ask`'s command would be for: any that sends the secret to the same
    /// hosts (`false`), or this one alone, where the bot's level asks about commands, or this one
    /// names no host. `Err`: neither says where the secret goes, so it's asked each time. That's
    /// a command Trek can't read, or one that names no host while the bot's level asks about
    /// commands and not edits: it may run a script the bot has changed since.
    fn secret_bots_command(&self, ask: &Ask) -> Result<bool, &'static str> {
        let hosts = ask.hosts.as_ref().map_err(|_| UNREAD_REASON)?;
        let Some(thread) = self.thread(&ask.thread) else {
            return Err(BOT_REASON);
        };
        let levels = [
            Some(thread.hand_holding),
            self.thread_bot(&ask.thread).map(|b| b.access.level()),
        ];
        let is = |level| levels.contains(&Some(level));
        let asks = self.secret_level_asks(&ask.thread)
            || is(HandHolding::Supervised)
            || is(HandHolding::AutoAcceptEdits);
        if hosts.is_empty() && asks && !levels.iter().all(|l| *l == Some(HandHolding::Supervised)) {
            return Err(UNREAD_REASON);
        }
        Ok(asks || hosts.is_empty())
    }

    /// The command of `ask`, as a grant for it and the secret in `variable` alone names it. A
    /// thread in no project has a new folder of its own, so that one is left out: the bot's next
    /// run is in another.
    fn secret_command(&self, ask: &Ask, variable: &str) -> Exact {
        let own = ask.project.is_none()
            && trek_core::paths::is_chat_dir(&ask.cwd)
            && (self.thread(&ask.thread)).is_some_and(|t| t.cwd.as_deref() == Some(&*ask.cwd));
        Exact {
            command: ask.command.clone(),
            variable: variable.to_string(),
            folder: match own {
                true => String::new(),
                false => ask.cwd.to_string_lossy().into_owned(),
            },
        }
    }

    /// Whether Muse's words set going what `thread` does: a turn they began or answered a
    /// question in, and any thread started or carried on from one Muse has written in (its agent's
    /// words are all that one has, and it can be sent more of them).
    pub(crate) fn secret_muse_behind(&self, thread: &str) -> bool {
        if self.is_muse_thread(thread) && self.thread_bot(thread).is_some() {
            return true;
        }
        let mut seen: Vec<String> = vec![];
        let mut next = vec![thread.to_string()];
        while let Some(id) = next.pop() {
            if seen.contains(&id) {
                continue;
            }
            if self.muse_had_a_say(&id) || self.carry_muse(&id) {
                return true;
            }
            if let Some(t) = self.thread(&id) {
                for from in [&t.started_by, &t.continued_from].into_iter().flatten() {
                    if self.muse_wrote_in(from) {
                        return true;
                    }
                    next.push(from.clone());
                }
                next.extend(t.parent_id.clone());
            }
            seen.push(id);
        }
        false
    }

    /// The rules a command of `thread`'s is held to: its bot's own, the user's, and Trek's.
    fn secret_rules(&self, thread: &str) -> Vec<trek_core::permission_rules::PermissionRule> {
        trek_core::permission_rules::with_built_in(&super::permission_requests::thread_rules(
            self, thread,
        ))
    }

    /// Whether the user's grants cover all of `ask` without a card, and which grant if so.
    fn secret_granted(&self, ask: &Ask) -> Option<Said> {
        // A grant doesn't know that the form goes elsewhere, or that a script was there.
        if !ask.grantable() {
            return None;
        }
        let thread = self.thread(&ask.thread)?;
        // Below Auto, typing a password asks, and so does having Trek type one. A bot's grant is
        // the answer to that very question: this field, of this site, for this bot.
        if ask.mode == Mode::Fill
            && ask.bot.is_none()
            && !matches!(
                thread.hand_holding,
                HandHolding::Auto | HandHolding::FullAccess
            )
        {
            return None;
        }
        if ask.mode == Mode::Run {
            // A grant never runs what the thread's level would ask about, or what Codex's
            // sandbox would have held. A bot's may, for the one command it was made for (`exact`).
            if ask.bot.is_none() && self.secret_level_asks(&ask.thread) {
                return None;
            }
            let call = run::rules_call(&ask.command);
            let rules = self.secret_rules(&ask.thread);
            if trek_core::permission_rules::decide(&rules, &call, Some(&ask.cwd))
                .is_some_and(|v| v.action != trek_core::permission_rules::RuleAction::Allow)
            {
                return None;
            }
        }
        let saved = &self.settings.secrets.grants;
        let key = grants::key_at_hand();
        let mut all = grants::in_memory();
        all.extend(grants::verified(saved, key.as_ref()));
        let mut used: Option<Said> = None;
        for (variable, r) in &ask.secrets {
            let command = self.secret_command(ask, variable);
            let g = grants::covering(
                &all,
                &grants::Use {
                    whose: ask.whose(),
                    reference: r,
                    mode: ask.mode,
                    hosts: Some(&ask.hosts),
                    command: Some(&command),
                    only_exact: ask.only_exact,
                },
            )?;
            let grant = said!(
                "secret-grant",
                pattern = &g.pattern,
                length = g.length().words()
            );
            used = Some(match used {
                Some(before) => before.and(", ", grant),
                None => grant,
            });
        }
        Some(used.unwrap_or_default())
    }

    /// Whether `ask` is new for its project, or its bot: no grant names any of its references.
    /// Saved grants count only with their seal, as for `secret_granted`: one an agent wrote into
    /// the settings file doesn't take "New for this project" off the card.
    fn secret_new_here(&self, ask: &Ask) -> bool {
        let saved = &self.settings.secrets.grants;
        let key = grants::key_at_hand();
        let references: Vec<&Reference> = ask.secrets.iter().map(|(_, r)| r).collect();
        let to = ask
            .fill
            .as_ref()
            .map(|f| grants::fill_target(&f.origin, &f.field));
        !grants::names_any(ask.whose(), &references, to.as_deref(), saved, key.as_ref())
    }

    fn secret_use(&mut self, ask: Ask, to: To, cx: &mut Context<Self>) {
        // The key the saved grants are sealed with isn't here: Trek has just opened, or it was
        // locked then and may not be now.
        if !self.settings.secrets.grants.is_empty() && grants::key_at_hand().is_none() {
            let key = cx.background_spawn(async { grants::key() });
            cx.spawn(async move |this, cx| {
                key.await;
                let _ = this.update(cx, |ws, cx| ws.secret_use_now(ask, to, cx));
            })
            .detach();
            return;
        }
        self.secret_use_now(ask, to, cx);
    }

    fn secret_use_now(&mut self, ask: Ask, to: To, cx: &mut Context<Self>) {
        // The user's deny rules hold for what Trek runs, as for the agent's own commands.
        if ask.mode == Mode::Run {
            let call = run::rules_call(&ask.command);
            let rules = self.secret_rules(&ask.thread);
            if let Some(v) = trek_core::permission_rules::decide(&rules, &call, Some(&ask.cwd))
                && v.action == trek_core::permission_rules::RuleAction::Deny
            {
                let shown = String::from(rules[v.rule].named());
                audit::note(ask.event(audit::Kind::Refused, "a deny rule", shown.clone()));
                return to.fail(format!(
                    "A rule of the user's denies this command ({shown}). Don't try another way round."
                ));
            }
        }
        audit::note(ask.event(audit::Kind::Requested, "", ask.why.clone()));
        if let Some(grant) = self.secret_granted(&ask) {
            audit::note(ask.event(audit::Kind::Allowed, &grant, ""));
            return self.secret_go(ask, grant, to, cx);
        }
        let (title, detail) = card_text(&ask, self.secret_new_here(&ask));
        let thread = ask.thread.clone();
        let (request, rx) = self.browser_ask_as(PREFIX, &thread, title.clone(), detail, cx);
        CARDS.lock().unwrap().insert(
            request.clone(),
            CardInfo {
                references: ask.references(),
                grants: ask.grantable(),
                each_time: ask.each_time,
                bot: ask.bot.as_ref().map(|b| b.name.clone()),
                longer: longer_for_bot(&ask),
            },
        );
        cx.spawn(async move |this, cx| {
            let started = Instant::now();
            let decision = loop {
                match rx.try_recv() {
                    Ok(d) => break Some(d),
                    Err(async_channel::TryRecvError::Closed) => break Some(Decision::Deny),
                    Err(async_channel::TryRecvError::Empty) => {}
                }
                let pending = this
                    .update(cx, |ws, _| ws.browser_ask_pending(&thread, &request))
                    .unwrap_or(false);
                if !pending || started.elapsed() > ASK_WAIT || to.gone() {
                    let _ = this.update(cx, |ws, cx| ws.browser_withdraw(&thread, &request, cx));
                    break None;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
            };
            CARDS.lock().unwrap().remove(&request);
            let chosen = CHOSEN.lock().unwrap().remove(&request);
            if decision == Some(Decision::AllowForSession) && chosen == Some(Length::Always) {
                // The key it's sealed with, made if it's the first: at hand for what follows.
                cx.background_spawn(async { grants::key() }).await;
            }
            let _ = this.update(cx, |ws, cx| {
                let by = if ws
                    .remote
                    .as_ref()
                    .is_some_and(|r| r.answered.contains_key(&(thread.clone(), request.clone())))
                {
                    "a paired device".to_string()
                } else {
                    format!("{} (this computer)", crate::remote::computer_name())
                };
                match decision {
                    Some(Decision::Allow) => {
                        audit::note(ask.event(audit::Kind::Allowed, &by, "once"));
                        ws.secret_go(ask, said!("secret-once"), to, cx);
                    }
                    Some(Decision::AllowForSession) => {
                        let length = chosen.unwrap_or(Length::UntilQuit);
                        let made = ws.secret_make_grants(&ask, length, &by, cx);
                        audit::note(ask.event(audit::Kind::Allowed, &by, made.clone()));
                        ws.secret_go(ask, made, to, cx);
                    }
                    Some(Decision::Deny) => {
                        audit::note(ask.event(audit::Kind::Denied, &by, ""));
                        to.fail(format!("The user didn't allow it ({title}). Don't try another way round, and don't ask for the value in chat; carry on without it or ask them what to do."));
                    }
                    None => {
                        audit::note(ask.event(audit::Kind::Unanswered, "", ""));
                        to.fail(format!("Nobody answered the card ({title}), so nothing was fetched. Ask the user, then try again."));
                    }
                }
            });
        })
        .detach();
    }

    /// Grants for `ask`'s references in its project, or for its bot, lasting `length` (what each
    /// length allows: "always" only for exact references). What the thread's note says.
    fn secret_make_grants(
        &mut self,
        ask: &Ask,
        length: Length,
        by: &str,
        cx: &mut Context<Self>,
    ) -> Said {
        match &ask.bot {
            // Removed while its card was up.
            Some(bot) if self.bot(&bot.id).is_none() => {
                return said!("secret-once-bot-removed");
            }
            None if ask.project.is_none() => return said!("secret-once-no-project"),
            _ => {}
        }
        if ask.each_time.is_some() {
            return said!("secret-once-each-time");
        }
        if !ask.grantable() {
            return said!("secret-once-not-public");
        }
        let hosts = match (&ask.mode, &ask.hosts) {
            (Mode::Run, Ok(h)) => Some(h.iter().cloned().collect::<Vec<_>>()),
            // A command whose hosts can't be read: a grant for one that names none.
            (Mode::Run | Mode::Fill, Err(_)) => Some(vec![]),
            (Mode::Fill, Ok(to)) => Some(to.iter().cloned().collect()),
            (Mode::File, _) => None,
        };
        let mut saved = false;
        for (variable, r) in &ask.secrets {
            let grant = Grant {
                project: match &ask.bot {
                    Some(_) => String::new(),
                    None => ask.project.clone().unwrap_or_default(),
                },
                bot: ask.bot.as_ref().map(|b| b.id.clone()),
                pattern: r.text.clone(),
                modes: vec![ask.mode],
                hosts: hosts.clone(),
                until: None,
                made: 0,
                seal: String::new(),
                exact: (ask.only_exact).then(|| self.secret_command(ask, variable)),
            };
            match grants::make(grant, length) {
                Ok(Some(sealed)) => {
                    let list = &mut self.settings.secrets.grants;
                    list.retain(|g| !g.same_scope(&sealed));
                    list.push(sealed);
                    saved = true;
                }
                Ok(None) => {}
                Err(e) => {
                    tracing::warn!("couldn't make a grant: {e}");
                    return said!("secret-once-not-granted");
                }
            }
        }
        if saved {
            self.save_settings(cx);
        }
        let mut note = match &ask.bot {
            Some(bot) => said!(
                "secret-allowed-bot",
                bot = &bot.name,
                length = length.words()
            ),
            None => said!("secret-allowed-project", length = length.words()),
        };
        if ask.only_exact {
            note = note.and(", ", said!("secret-this-command"));
        }
        if let Some(hosts) = &hosts {
            let to = match hosts.is_empty() {
                true => said!("secret-to-no-host"),
                false => said!("secret-to-hosts", hosts = hosts.join(", ")),
            };
            note = note.and(", ", to);
        }
        audit::note(ask.event(audit::Kind::Granted, by, note.clone()));
        note
    }

    /// Fetch `ask`'s values and use them, off the main thread; then tell the agent, and the
    /// thread, what happened.
    fn secret_go(&mut self, ask: Ask, how: Said, to: To, cx: &mut Context<Self>) {
        let reply = match to {
            To::Agent(reply) => reply,
            To::Browser(tx) => return self.secret_fetch_fill(ask, how, tx, cx),
        };
        let account = self.settings.secrets.one_password_account.clone();
        // What was run and its notes; for a file, the value, written on the main thread (where
        // the thread's data folder is known, as everything else of the thread's is written).
        type Done = (String, Vec<String>, Option<Zeroizing<String>>);
        let (tx, rx) = async_channel::bounded::<Result<Done, String>>(1);
        let secrets = ask.secrets.clone();
        let (mode, command, cwd, timeout, thread) = (
            ask.mode,
            ask.command.clone(),
            ask.cwd.clone(),
            ask.timeout,
            ask.thread.clone(),
        );
        trek_core::runtime().spawn_blocking(move || {
            let mut values: Vec<(String, Zeroizing<String>)> = vec![];
            let mut notes = vec![];
            for (name, r) in &secrets {
                match providers::fetch(r, account.as_deref()) {
                    Ok(v) => {
                        trek_core::secrets::remember_value(name, &v);
                        if trek_core::secrets::too_short_to_scrub(&v) {
                            notes.push(format!("{} is too short for Trek to take out of what it shows by its value.", r.text));
                        }
                        values.push((name.clone(), v));
                    }
                    Err(e) => {
                        let _ = tx.send_blocking(Err(e));
                        return;
                    }
                }
            }
            let done = match mode {
                Mode::Run => run::run(&command, &values, &cwd, timeout).map(|out| {
                    let code = match (out.timed_out, out.code) {
                        (true, _) => "stopped at the time limit".to_string(),
                        (false, Some(c)) => format!("exit code {c}"),
                        (false, None) => "ended by a signal".to_string(),
                    };
                    (out.report(), vec![code], None)
                }),
                // A fill never comes here (`secret_fetch_fill`).
                Mode::File | Mode::Fill => {
                    Ok((String::new(), vec![], values.pop().map(|(_, v)| v)))
                }
            };
            let _ = tx.send_blocking(done.map(|(text, mut more, value)| {
                more.extend(notes);
                (text, more, value)
            }));
        });
        cx.spawn(async move |this, cx| {
            let result = rx
                .recv()
                .await
                .unwrap_or_else(|_| Err("Trek stopped before it was done.".into()));
            let _ = this.update(cx, |ws, cx| {
                let secrets = ask.references().join(", ");
                let result = result.and_then(|(text, notes, value)| match value {
                    None => Ok((text, notes)),
                    Some(value) => {
                        let (name, r) = &ask.secrets[0];
                        trek_core::session_secrets::save_for_turn(&thread, name, &value)
                            .map(|path| {
                                let path = path.display();
                                (format!("{} is in the file {path} until this turn ends. Read it inside a command, such as `curl -H \"Authorization: Bearer $(cat '{path}')\" …`. Never print or echo it, and never copy it into a file that's kept or shared.", r.text), notes)
                            })
                            .map_err(|e| format!("Trek couldn't write the file ({}).", e.kind()))
                    }
                });
                match result {
                    Ok((text, notes)) => {
                        audit::note(ask.event(audit::Kind::Used, &how, notes.join("; ")));
                        let mut text = text;
                        for n in notes.iter().skip(usize::from(ask.mode == Mode::Run)) {
                            text.push_str(&format!("\n{n}"));
                        }
                        let _ = reply.try_send(Reply::Done(Ok(json!({ "text": text }))));
                        let note = said!("notice-secret-used", secrets = secrets, how = how);
                        ws.secret_note(&ask.thread, note, cx);
                    }
                    Err(why) => {
                        audit::note(ask.event(audit::Kind::Failed, &how, why.clone()));
                        fail(&reply, why);
                        let note = said!("notice-secret-not-used", secrets = secrets);
                        ws.secret_note(&ask.thread, note, cx);
                    }
                }
            });
        })
        .detach();
    }

    /// Fetch what `ask` fills, off the main thread, and hand it to the Browser.
    fn secret_fetch_fill(
        &mut self,
        ask: Ask,
        how: Said,
        to: async_channel::Sender<Result<FillReady, String>>,
        cx: &mut Context<Self>,
    ) {
        let account = self.settings.secrets.one_password_account.clone();
        let (tx, rx) = async_channel::bounded::<Result<Zeroizing<String>, String>>(1);
        let (r, fill) = (ask.secrets[0].1.clone(), ask.fill.clone());
        // Touch ID and a provider's own prompt are waited for: never on the main thread.
        trek_core::runtime().spawn_blocking(move || {
            let _ = tx.send_blocking(fetch_for_fill(&r, fill.as_ref(), account.as_deref()));
        });
        cx.spawn(async move |this, cx| {
            let got = rx
                .recv()
                .await
                .unwrap_or_else(|_| Err("Trek stopped before it was done.".into()));
            let _ = this.update(cx, |ws, cx| {
                let why = match got {
                    Ok(value) if !to.is_closed() => {
                        let _ = to.try_send(Ok(FillReady { ask, how, value }));
                        return;
                    }
                    Ok(_) => "the Browser call ended before it could be filled".to_string(),
                    Err(why) => why,
                };
                audit::note(ask.event(audit::Kind::Failed, &how, why.clone()));
                let secrets = ask.references().join(", ");
                let note = said!("notice-secret-not-filled", secrets = secrets);
                ws.secret_note(&ask.thread, note, cx);
                let _ = to.try_send(Err(why));
            });
        })
        .detach();
    }

    /// A quiet line in the thread about a secret's use.
    fn secret_note(&mut self, thread: &str, text: Said, cx: &mut Context<Self>) {
        if let Some(live) = self.live.get_mut(thread) {
            live.items.push(Item::Notice { text });
            live.revision += 1;
            cx.notify();
        }
    }

    /// The card's menu: allow `request_id` for `length`, in this project or for this bot.
    pub fn secret_allow_for(
        &mut self,
        thread: &str,
        request_id: &str,
        length: Length,
        cx: &mut Context<Self>,
    ) {
        CHOSEN
            .lock()
            .unwrap()
            .insert(request_id.to_string(), length);
        self.respond(thread, request_id, Decision::AllowForSession, cx);
    }

    /// Revoke a grant (Settings › Passwords & Keys › Activity).
    pub fn secret_revoke(&mut self, grant: &Grant, cx: &mut Context<Self>) {
        if grant.seal.is_empty() {
            grants::revoke_in_memory(grant);
        } else {
            self.settings.secrets.grants.retain(|g| !g.same(grant));
            self.save_settings(cx);
        }
        self.secret_log_revoked(
            grant,
            format!("{} (this computer)", crate::remote::computer_name()),
        );
        cx.notify();
    }

    fn secret_log_revoked(&self, grant: &Grant, by: String) {
        audit::note(audit::Event {
            kind: Some(audit::Kind::Revoked),
            project: grant.project.clone(),
            references: vec![grant.pattern.clone()],
            by,
            detail: (grant.bot.as_ref())
                .map(|_| format!("for {}", self.secret_grant_for(grant)))
                .unwrap_or_default(),
            ..Default::default()
        });
    }

    /// Bot `id` is being removed: what it was allowed goes with it.
    pub(super) fn secret_forget_bot(&mut self, id: &str, cx: &mut Context<Self>) {
        let its = self.secret_grants(Some(id));
        for grant in &its {
            self.secret_log_revoked(grant, "the bot was removed".into());
            grants::revoke_in_memory(grant);
        }
        let saved = &mut self.settings.secrets.grants;
        let before = saved.len();
        saved.retain(|g| !g.is(Whose::Bot(id)));
        if saved.len() != before {
            self.save_settings(cx);
        }
    }

    /// The grants there are now, in memory then saved: all of them, or bot `bot`'s.
    pub fn secret_grants(&self, bot: Option<&str>) -> Vec<Grant> {
        let mut all = grants::in_memory();
        all.extend(self.settings.secrets.grants.iter().cloned());
        all.retain(|g| bot.is_none_or(|b| g.is(Whose::Bot(b))));
        all
    }

    /// `grant` in a line, as it's listed beside its Revoke: what, for whom (left out where the
    /// page is that bot's own), how long, and what it's held to.
    pub fn secret_grant_line(&self, grant: &Grant, whose: bool) -> String {
        let mut line = grant.pattern.clone();
        if whose {
            let to = if grant.bot.is_some() { "for" } else { "in" };
            line.push_str(&format!(" {to} {}", self.secret_grant_for(grant)));
        }
        line.push_str(&format!(" · {}", grant.length().words()));
        match &grant.hosts {
            Some(h) if h.is_empty() && grant.exact.is_some() => {}
            Some(h) if h.is_empty() => line.push_str(" · to no host a command names"),
            Some(h) => line.push_str(&format!(" · to {}", h.join(", "))),
            None => {}
        }
        if grant.modes.contains(&Mode::File) {
            line.push_str(" · in a file");
        }
        if let Some(one) = &grant.exact {
            let command = trek_core::approval_text::shown(&one.command);
            line.push_str(&format!(" · only to run: {command}"));
        }
        line
    }

    /// Whom `grant` is for, by name.
    pub fn secret_grant_for(&self, grant: &Grant) -> String {
        match &grant.bot {
            Some(id) => (self.bot(id)).map_or("a bot that was removed".into(), |b| b.name.clone()),
            None => (self.projects.iter().find(|p| p.id == grant.project))
                .map_or("a project".into(), |p| p.name.clone()),
        }
    }
}

/// The longest value Trek fills into a field.
const MAX_FILLED: usize = 4096;

/// What a fill puts in the page: a saved login's, after Touch ID, or the provider's. Blocking.
fn fetch_for_fill(
    r: &Reference,
    fill: Option<&FillInto>,
    account: Option<&str>,
) -> Result<Zeroizing<String>, String> {
    let fill = fill.ok_or("There's no field to fill.")?;
    let value = match &fill.saved {
        Some(saved) => fetch_saved(saved, fill)?,
        None => {
            // It may have locked while the card was up.
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            keyring_open()?;
            let sites = providers::websites(r, account)?;
            if !lists_site(&sites, &fill.origin) {
                return Err(format!(
                    "In {} that item is for {}, not {}, so Trek didn't fill it. If the user does sign in here with it, they add this website to the item.",
                    r.provider.name(),
                    sites_said(&sites),
                    fill.origin
                ));
            }
            providers::fetch(r, account)?
        }
    };
    if value.is_empty() || value.len() > MAX_FILLED || value.chars().any(char::is_control) {
        return Err(format!(
            "{} isn't something a sign-in's field takes (it's empty, too long, or more than one line).",
            r.text
        ));
    }
    // Too short to find again in a page's text without taking out half of it: an agent would be
    // able to read it.
    if fill.field != "username" && trek_core::secrets::too_short_to_scrub(&value) {
        return Err(format!(
            "{} is too short for Trek to keep from the agent once it's in the page, so it wasn't filled. The user can type it.",
            r.text
        ));
    }
    // A password comes out of everything Trek shows or keeps from now on. A user name is an
    // ordinary word and a code is gone in half a minute: those come out of what the Browser
    // tells the agent (`passwords::password_redact`).
    if fill.field == "password" {
        trek_core::secrets::remember_value("FILLED_PASSWORD", &value);
    }
    Ok(value)
}

/// Whether an item saved for `sites` (addresses or bare hosts) may be filled at `origin`: one of
/// them is of its site, or none is named. `http` in one is how it was typed long ago, not a wish.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn lists_site(sites: &[String], origin: &str) -> bool {
    let host = |url: &str| {
        let origin = trek_passkeys::text::web_origin(url)?;
        let at = origin.split_once("://")?.1;
        Some(match at.rsplit_once(':') {
            Some((h, port)) if port.bytes().all(|b| b.is_ascii_digit()) => h.to_string(),
            _ => at.to_string(),
        })
    };
    let named: Vec<String> = sites.iter().filter_map(|s| host(s)).collect();
    let Some(page) = host(origin) else {
        return false;
    };
    let site = trek_passkeys::rp::site(&page);
    // An app's address (`androidapp://…`) names no website. One that can't be read may.
    let app = |s: &String| {
        s.split_once("://").is_some_and(|(scheme, _)| {
            !["", "https", "http"].contains(&scheme.to_ascii_lowercase().as_str())
        })
    };
    sites.iter().all(app)
        || named
            .iter()
            .any(|h| *h == page || site.is_some() && trek_passkeys::rp::site(h) == site)
}

/// Trek fills nothing elsewhere.
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn lists_site(_: &[String], _: &str) -> bool {
    false
}

/// `sites` as a refusal names them: the manager's words, short and with nothing invisible.
fn sites_said(sites: &[String]) -> String {
    let mut out: Vec<String> = sites.iter().take(3).map(|s| reason(s)).collect();
    out.iter_mut().for_each(|s| {
        if s.chars().count() > 60 {
            *s = format!("{}…", s.chars().take(60).collect::<String>());
        }
    });
    if sites.len() > 3 {
        out.push(format!("{} more", sites.len() - 3));
    }
    out.join(", ")
}

/// A login of the Browser's vault: the user confirms it's them each time, as for a fill of theirs.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn fetch_saved(saved: &SavedLogin, fill: &FillInto) -> Result<Zeroizing<String>, String> {
    use trek_passkeys::vault::{Vault, fills};
    if fills(&saved.origin, &fill.origin).is_none() {
        return Err(format!("That login isn't saved for {}.", fill.origin));
    }
    if fill.field == "username" {
        return Ok(Zeroizing::new(saved.username.clone()));
    }
    let auth = trek_passkeys::platform().ok_or("Trek can't confirm it's you on this computer.")?;
    auth.verify(&format!(
        "let an agent fill your password for {} on {}",
        trek_passkeys::store::named(&saved.username, "").unwrap_or_else(|| "your account".into()),
        fill.origin.strip_prefix("https://").unwrap_or(&fill.origin)
    ))
    .map_err(|e| match e {
        // A Mac's prompt says itself what's wrong.
        trek_passkeys::KeyError::Failed(why) if cfg!(target_os = "linux") => {
            format!("Trek can't confirm it's the user, so nothing was filled: {why}")
        }
        _ if cfg!(target_os = "linux") => {
            "The user didn't confirm it with their password, so nothing was filled.".into()
        }
        _ => "Touch ID or the password didn't confirm it, so nothing was filled.".to_string(),
    })?;
    can_read_logins()?;
    let vault = Vault::default();
    // Read with the site and the account it's for now: the user may have changed the login while
    // the card was up.
    let value = vault
        .password_if(&saved.id, |origin, username| {
            username == saved.username && fills(origin, &fill.origin).is_some()
        })
        .map_err(|e| e.to_string())?
        .ok_or("That login isn't in Trek any more, or it was changed while you were asked.")?;
    let _ = vault.used(&saved.id, trek_passkeys::now());
    Ok(value)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn fetch_saved(_: &SavedLogin, _: &FillInto) -> Result<Zeroizing<String>, String> {
    Err("Trek fills no saved logins on this computer's system yet.".into())
}

/// Whether the saved logins can be read now with nothing asked on the screen: an agent never has the
/// desktop ask for the keyring's password. Blocking.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn can_read_logins() -> Result<(), String> {
    if let Some(why) = crate::panels::browser::passwords_off_here() {
        return Err(format!("Trek has no saved logins on this computer. {why}"));
    }
    keyring_open()
}

/// Refuses while the keyring is locked, before anything reads it: the desktop would ask for its
/// password. Blocking.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn keyring_open() -> Result<(), String> {
    if crate::panels::browser::passwords_shut_here() {
        return Err("The computer's keyring is locked, and an agent doesn't open it. Ask the user to press the key in the Browser's toolbar, then try again.".into());
    }
    if trek_core::keychain::is_shut() {
        return Err("The computer's keyring is locked, and an agent doesn't open it. Ask the user to unlock it, then try again.".into());
    }
    Ok(())
}

/// The saved login `vault://<site>[/<username>]` names that a page at `page` may take, and the
/// whole reference to it. Blocking (reads the vault).
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn saved_login(
    site: &str,
    username: Option<&str>,
    page: &str,
) -> Result<(Reference, SavedLogin), String> {
    can_read_logins()?;
    let offers = trek_passkeys::vault::Vault::default()
        .for_page(page)
        .map_err(|e| e.to_string())?;
    pick_login(
        site,
        username,
        page,
        offers.into_iter().map(|(e, _)| SavedLogin {
            id: e.id,
            origin: e.origin,
            username: e.username,
        }),
    )
}

#[cfg(any(target_os = "macos", target_os = "linux", test))]
fn pick_login(
    site: &str,
    username: Option<&str>,
    page: &str,
    offers: impl Iterator<Item = SavedLogin>,
) -> Result<(Reference, SavedLogin), String> {
    fn host(origin: &str) -> &str {
        origin.split_once("://").map_or(origin, |(_, h)| h)
    }
    let mut found: Vec<SavedLogin> = offers
        // The page's own site named: any login it may take. Another's: that one's.
        .filter(|l| {
            host(&l.origin).eq_ignore_ascii_case(site) || host(page).eq_ignore_ascii_case(site)
        })
        .filter(|l| username.is_none_or(|u| u == l.username))
        .collect();
    // One saved for this very page before another of its site.
    if found.iter().any(|l| l.origin == page) {
        found.retain(|l| l.origin == page);
    }
    match found.len() {
        0 => Err(format!(
            "Trek has no login saved as vault://{site}{} that the page at {page} may take. Ask the user, or let them sign in themselves.",
            username.map(|u| format!("/{u}")).unwrap_or_default()
        )),
        1 => {
            let l = found.remove(0);
            let name = if l.username.trim().is_empty() {
                String::new()
            } else {
                format!("/{}", l.username)
            };
            let r = Reference::parse_fill(&format!("vault://{}{name}", host(&l.origin)))?;
            Ok((r, l))
        }
        n => Err(format!(
            "Trek has {n} logins saved for {site}. Ask the user which account to use, then name it: vault://{site}/<user name>."
        )),
    }
}

/// The variable a file's secret is named by: what its reference ends with, as a name.
fn file_name(r: &Reference) -> String {
    let last = r
        .rest()
        .split('?')
        .next()
        .unwrap_or_default()
        .rsplit('/')
        .next()
        .unwrap_or("SECRET");
    let mut name: String = last
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
        name.insert_str(0, "SECRET_");
    }
    name.truncate(64);
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secrets_card_is_asked_at_every_level_and_may_be_granted() {
        let id = format!("{PREFIX}1");
        assert!(is_card(&id));
        assert!(
            super::super::browser_use::asks_each_time(&id),
            "Full access doesn't answer it"
        );
        assert!(
            !super::super::browser_use::never_for_session(&id),
            "a grant is its 'for session'"
        );
        assert!(super::super::browser_use::is_ask(&id), "answered in Trek");
    }

    #[test]
    fn a_files_name_comes_from_its_reference() {
        let r = |t: &str| Reference::parse(t).unwrap();
        assert_eq!(file_name(&r("op://Dev/Stripe/test-key")), "TEST_KEY");
        assert_eq!(file_name(&r("keychain://GITHUB_TOKEN")), "GITHUB_TOKEN");
        assert_eq!(
            file_name(&r("op://Dev/GitHub/one-time password?attribute=otp")),
            "ONE_TIME_PASSWORD"
        );
        assert_eq!(
            file_name(&r("bws://be8e0ad8-d545-4017-a55a-b02f014d4158")),
            "BE8E0AD8_D545_4017_A55A_B02F014D4158"
        );
        // A name can't start with a digit.
        assert_eq!(
            file_name(&r("bws://1e8e0ad8-d545-4017-a55a-b02f014d4158")),
            "SECRET_1E8E0AD8_D545_4017_A55A_B02F014D4158"
        );
        assert!(trek_core::session_secrets::valid_name(&file_name(&r(
            "bw://x/9field"
        ))));
    }

    #[test]
    fn always_is_offered_only_when_every_reference_is_exact() {
        assert_eq!(
            lengths(&["op://Dev/Stripe/key".into()]),
            [Length::Hour, Length::UntilQuit, Length::Always]
        );
        assert_eq!(
            lengths(&["op://Dev/Stripe/key".into(), "op://Dev/*".into()]),
            [Length::Hour, Length::UntilQuit]
        );
    }

    #[test]
    fn the_card_names_the_command_its_secrets_and_where_they_go() {
        let ask = Ask {
            thread: "t".into(),
            title: "T".into(),
            project: Some("p".into()),
            bot: None,
            agent: "Claude Code".into(),
            mode: Mode::Run,
            secrets: vec![(
                "STRIPE_KEY".into(),
                Reference::parse("op://Dev/Stripe/test-key").unwrap(),
            )],
            command: "curl -u $STRIPE_KEY: https://api.stripe.com/v1/balance".into(),
            cwd: "/".into(),
            timeout: run::DEFAULT_TIMEOUT,
            hosts: hosts::of(
                "curl -u $STRIPE_KEY: https://api.stripe.com/v1/balance",
                &["STRIPE_KEY".into()],
            ),
            only_exact: false,
            why: "Check the test balance".into(),
            fill: None,
            each_time: None,
        };
        let (title, detail) = card_text(&ask, true);
        assert_eq!(title, "Use a secret: op://Dev/Stripe/test-key");
        assert!(
            detail.contains("$ curl -u $STRIPE_KEY: https://api.stripe.com/v1/balance"),
            "{detail}"
        );
        assert!(
            detail.contains("STRIPE_KEY ← op://Dev/Stripe/test-key (1Password)"),
            "{detail}"
        );
        assert!(detail.contains("Sends to: api.stripe.com"), "{detail}");
        assert!(
            detail.contains("Why: Check the test balance")
                && detail.ends_with("New for this project.")
        );
    }

    fn login(origin: &str, username: &str) -> SavedLogin {
        SavedLogin {
            id: format!("{origin}/{username}"),
            origin: origin.into(),
            username: username.into(),
        }
    }

    #[test]
    fn a_saved_login_is_picked_by_its_site_and_account() {
        let page = "https://github.com";
        let pick = |site: &str, user: Option<&str>, saved: Vec<SavedLogin>| {
            pick_login(site, user, page, saved.into_iter()).map(|(r, l)| (r.text, l.id))
        };
        // One for the page: its whole reference is what the card shows.
        assert_eq!(
            pick("github.com", None, vec![login(page, "alice")]).unwrap(),
            (
                "vault://github.com/alice".to_string(),
                "https://github.com/alice".to_string()
            )
        );
        // Several: the agent has to say which, and isn't told the names.
        let two = || vec![login(page, "alice"), login(page, "bob")];
        let why = pick("github.com", None, two()).unwrap_err();
        assert!(why.contains("2 logins") && !why.contains("alice"), "{why}");
        assert!(
            pick("github.com", Some("bob"), two())
                .unwrap()
                .0
                .ends_with("/bob")
        );
        assert!(pick("github.com", Some("eve"), two()).is_err());
        // The page's own before another of its site.
        let site = vec![
            login("https://gist.github.com", "alice"),
            login(page, "bob"),
        ];
        assert!(pick("github.com", None, site).unwrap().0.ends_with("/bob"));
        // A login of another site isn't offered under that site's name.
        assert!(pick("gitlab.com", None, vec![login(page, "alice")]).is_err());
        assert!(pick("github.com", None, vec![]).is_err());
    }

    #[test]
    fn a_fills_card_names_the_page_and_the_field() {
        let mut ask = Ask {
            thread: "t".into(),
            title: "T".into(),
            project: Some("p".into()),
            bot: None,
            agent: "Claude Code".into(),
            mode: Mode::Fill,
            secrets: vec![(
                "password".into(),
                Reference::parse_fill("vault://example.com/alice").unwrap(),
            )],
            command: String::new(),
            cwd: "/".into(),
            timeout: run::DEFAULT_TIMEOUT,
            hosts: Ok(BTreeSet::new()),
            only_exact: false,
            why: "Sign in to read the invoice".into(),
            fill: Some(FillInto {
                origin: "https://login.example.com".into(),
                inside: None,
                field: "password".into(),
                saved: Some(login("https://example.com", "alice")),
                sends: String::new(),
                scripted: false,
            }),
            each_time: None,
        };
        let (title, detail) = card_text(&ask, false);
        assert_eq!(title, "Use a secret: vault://example.com/alice");
        for line in [
            "Into the password field of https://login.example.com",
            "Saved for https://example.com",
            "never a frame inside it",
            confirms(),
        ] {
            assert!(detail.contains(line), "{line}\n{detail}");
        }
        assert!(ask.grantable());
        assert!(
            detail.contains("the agent isn't told the value"),
            "{detail}"
        );
        // A code's field shows what's in it, and the card says so.
        ask.fill.as_mut().unwrap().field = "otp".into();
        let (_, detail) = card_text(&ask, false);
        ask.fill.as_mut().unwrap().field = "password".into();
        assert!(detail.contains("the agent can read it there"), "{detail}");
        assert!(!detail.contains("isn't told"), "{detail}");
        // On this computer's own server the agent may run the page: the card says so, and it's
        // asked every time.
        ask.fill.as_mut().unwrap().origin = "http://localhost:3000".into();
        let (_, detail) = card_text(&ask, false);
        assert!(detail.contains("isn't a public https site"), "{detail}");
        assert!(!ask.grantable());
        // A form that goes elsewhere, and a site an agent's script was at, are on the card, and
        // asked about every time.
        ask.fill.as_mut().unwrap().origin = "https://login.example.com".into();
        ask.fill.as_mut().unwrap().sends = "https://a.example.net https://b.example.org".into();
        let (_, detail) = card_text(&ask, false);
        assert!(
            detail.contains("to another site: https://a.example.net, https://b.example.org"),
            "{detail}"
        );
        assert!(!ask.grantable());
        ask.fill.as_mut().unwrap().sends = String::new();
        ask.fill.as_mut().unwrap().scripted = true;
        assert!(card_text(&ask, false).1.contains("An agent ran a script"));
        assert!(!ask.grantable());
        ask.fill.as_mut().unwrap().scripted = false;
        // A field in a frame from another site: the card names the frame's own origin and the
        // page it's in, and it's asked about every time.
        ask.fill.as_mut().unwrap().inside = Some("https://shop.example".into());
        let (_, detail) = card_text(&ask, false);
        assert!(
            detail.contains(
                "field of https://login.example.com, in a frame on the page at https://shop.example"
            ),
            "{detail}"
        );
        assert!(detail.contains("fills that frame alone"), "{detail}");
        assert!(!detail.contains("never a frame inside it"), "{detail}");
        assert!(!ask.grantable());
        ask.fill.as_mut().unwrap().inside = None;
        // What the manager knows of the site, and that this page is new for it.
        ask.fill.as_mut().unwrap().saved = None;
        ask.secrets[0].1 = Reference::parse("op://Dev/GitHub/password").unwrap();
        let (_, detail) = card_text(&ask, true);
        assert!(
            detail.contains("If 1Password lists other websites"),
            "{detail}"
        );
        assert!(
            detail.contains("New for this project on this page."),
            "{detail}"
        );
        ask.secrets[0].1 = Reference::parse("keychain://LOGIN").unwrap();
        assert!(card_text(&ask, true).1.contains("check the address"));
        assert!(ask.grantable());
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_managers_login_goes_only_to_a_site_its_item_lists() {
        let sites = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let github = sites(&["http://github.com/login", "https://example.org"]);
        for yes in [
            "https://github.com",
            "https://gist.github.com",
            "https://www.example.org",
        ] {
            assert!(lists_site(&github, yes), "{yes}");
        }
        for no in [
            "https://githuh.com",
            "https://github.com.example.net",
            "https://xn--gthub-cta.com",
            "http://localhost:3000",
            "https://github.io",
        ] {
            assert!(!lists_site(&github, no), "{no}");
        }
        // A bare host, hosts that share a public suffix, this computer's own, and none at all.
        assert!(lists_site(&sites(&["github.com"]), "https://github.com"));
        assert!(!lists_site(
            &sites(&["https://ada.github.io"]),
            "https://eve.github.io"
        ));
        assert!(lists_site(
            &sites(&["http://localhost:8080"]),
            "http://localhost:3000"
        ));
        assert!(lists_site(&[], "https://github.com"));
        assert!(lists_site(
            &sites(&["androidapp://com.github"]),
            "https://github.com"
        ));
        // A website Trek can't read isn't none.
        for odd in ["https://exa mple.org/login", "*.example.org", "://"] {
            let listed = sites(&["androidapp://com.github", odd]);
            assert!(!lists_site(&listed, "https://github.com"), "{odd}");
        }
        assert_eq!(
            sites_said(&sites(&["a.example", "b", "c", "d", "e"])),
            "a.example, b, c, 2 more"
        );
    }

    #[test]
    fn the_managers_names_are_listed_without_values() {
        use trek_core::secrets::bws::Name;
        let names = vec![Name {
            id: "be8e0ad8-d545-4017-a55a-b02f014d4158".into(),
            key: "STRIPE\n KEY\u{202e}".into(),
        }];
        let many: Vec<String> = (0..MAX_NAMES + 3)
            .map(|i| format!("doppler://app/dev/N{i}"))
            .collect();
        let text = with_names("Start".into(), Some(Ok(names)), Some(Ok(many)));
        assert!(
            text.contains("\n- bws://be8e0ad8-d545-4017-a55a-b02f014d4158 (STRIPE KEY)\n"),
            "{text}"
        );
        assert!(text.contains("doppler://app/dev/N0") && text.ends_with("\n- and 3 more"));
        let down = with_names(
            String::new(),
            Some(Err("Bitwarden refused it.".into())),
            None,
        );
        assert!(down.contains("couldn't list its secrets: Bitwarden refused it."));
        assert_eq!(with_names("x".into(), None, None), "x");
    }

    #[test]
    fn nothing_an_agent_writes_passes_for_the_cards_own_words() {
        assert_eq!(
            reason("read\nSends to: api.stripe.com \u{202e}it\u{200b}"),
            "read Sends to: api.stripe.com it"
        );
        assert_eq!(reason("  \u{200b} "), "");
        let ask = Ask {
            thread: "t".into(),
            title: "T".into(),
            project: None,
            bot: None,
            agent: "Codex".into(),
            mode: Mode::Run,
            secrets: vec![("K".into(), Reference::parse("keychain://K").unwrap())],
            command: "true\nSends to: no host it names".into(),
            cwd: "/".into(),
            timeout: run::DEFAULT_TIMEOUT,
            hosts: Err("it's built as it runs".into()),
            only_exact: false,
            why: "x".into(),
            fill: None,
            each_time: None,
        };
        let (_, detail) = card_text(&ask, false);
        assert!(detail.contains("\n    Sends to: no host"), "{detail}");
        assert!(detail.contains("\nSends to: can't tell"), "{detail}");
    }
}
