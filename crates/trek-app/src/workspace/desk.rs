//! What the Career template gives a bot of its owner's (`trek_core::desk`, docs/career.md):
//! the CV and drafts, their GitHub profile, and looking for work. This is the workspace's part:
//!
//! - a call over Trek's channel ([`Workspace::desk_call`]), answered for a bot that was given that
//!   server and nobody else;
//! - reading and drafting stay in Trek's data folder, so they go ahead; a pull request on the
//!   profile, and a page that isn't plainly a job's, wait on the owner's card and are done as the
//!   card had them;
//! - a bot that has any of these, or a mailbox, is held: asked about every edit and command,
//!   whatever its level and rules say ([`holds`]);
//! - the weekly check, started by the same tick as routines and stopped by the same halts;
//! - what's new in a mailbox a bot was given, for what starts on an event
//!   ([`Workspace::bot_new_mail`]);
//! - what the owner does with the CV, the drafts and the jobs in the bot's page.

use super::Workspace;
use super::bot_access::{Asked, BotOfThread};
use crate::ipc::{Call, Reply};
use gpui_kit::{Context, Task};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use trek_core::bots::access::{self, Access, Grant};
use trek_core::bots::store::{TrekBot, Weekly};
use trek_core::desk::{self, Desk, Draft, Kind, Wanted, facts, github, mail, page, store};
use trek_core::settings::McpServerConfig;
use trek_core::staff::{self, Outward};
use trek_core::store::{Item, now_ms};
use trek_core::types::HandHolding;

/// What the workspace keeps of all this while it runs.
#[derive(Default)]
pub struct DeskState {
    /// Each bot's desk as last read, for its page.
    seen: HashMap<String, Arc<Seen>>,
    /// Whether `gh` is here and signed in. `None`: not looked yet.
    github: Option<bool>,
    looking: bool,
}

/// What's on a bot's desk, read off the main thread.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seen {
    pub cv: Option<String>,
    pub desk: Desk,
    /// The drafts' texts, by id.
    pub texts: HashMap<String, String>,
    /// Why it couldn't be read.
    pub problem: Option<String>,
}

// ---------- in place of GitHub and the internet, in test and capture builds ----------

#[cfg(any(test, feature = "test-support", feature = "shots"))]
static GITHUB: std::sync::Mutex<Option<github::stand_in::GitHub>> = std::sync::Mutex::new(None);
#[cfg(any(test, feature = "test-support", feature = "shots"))]
static PAGES: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(vec![]);

/// What answers in place of a mailbox: the connection's name, then what its search was asked.
#[cfg(any(test, feature = "test-support", feature = "shots"))]
pub type StandInMail = Arc<dyn Fn(&str, &Value) -> Result<Value, String> + Send + Sync>;
#[cfg(any(test, feature = "test-support", feature = "shots"))]
static MAIL: std::sync::Mutex<Option<StandInMail>> = std::sync::Mutex::new(None);

/// Put a made-up mailbox in place, or take it away.
#[cfg(any(test, feature = "test-support", feature = "shots"))]
pub fn stand_in_mail(mail: Option<StandInMail>) {
    *MAIL.lock().unwrap() = mail;
}

/// What came to the mailbox `config` after `since`. It reads the Keychain, so never on the main
/// thread.
#[cfg(any(test, feature = "test-support", feature = "shots"))]
async fn new_mail(config: McpServerConfig, since: i64) -> Result<mail::New, String> {
    let stand_in = MAIL.lock().unwrap().clone();
    let stand_in = stand_in.ok_or("There's no mailbox here.")?;
    mail::new_since(since, now_ms(), |question| {
        std::future::ready(stand_in(&config.name, &question))
    })
    .await
}

#[cfg(not(any(test, feature = "test-support", feature = "shots")))]
async fn new_mail(config: McpServerConfig, since: i64) -> Result<mail::New, String> {
    let target = tokio::task::spawn_blocking(move || super::mcp::target_of(&config))
        .await
        .ok()
        .flatten()
        .ok_or("The connection has no address.")?;
    mail::new_since(since, now_ms(), |question| {
        let asked = trek_agents::mcp_remote::call(&target, mail::TOOL, question);
        async { asked.await.map_err(String::from) }
    })
    .await
}

/// Put a made-up GitHub in place, or take it away; the one that was there.
#[cfg(any(test, feature = "test-support", feature = "shots"))]
pub fn stand_in_github(hub: Option<github::stand_in::GitHub>) -> Option<github::stand_in::GitHub> {
    std::mem::replace(&mut *GITHUB.lock().unwrap(), hub)
}

/// The pages there are, by address.
#[cfg(any(test, feature = "test-support", feature = "shots"))]
pub fn stand_in_pages(pages: Vec<(String, String)>) {
    *PAGES.lock().unwrap() = pages;
}

#[cfg(any(test, feature = "test-support", feature = "shots"))]
fn with_github<T>(act: impl FnOnce(github::Ask) -> Result<T, String>) -> Result<T, String> {
    act(&|method, path, body| match &mut *GITHUB.lock().unwrap() {
        Some(hub) => hub.answer(method, path, body),
        None => Err(github::Failed::Other("there's no GitHub here".into())),
    })
}

#[cfg(not(any(test, feature = "test-support", feature = "shots")))]
fn with_github<T>(act: impl FnOnce(github::Ask) -> Result<T, String>) -> Result<T, String> {
    let gh = github::ready()
        .ok_or("GitHub's own command, gh, isn't signed in on this computer. Ask the owner to run gh auth login.")?;
    act(&|method, path, body| github::through_gh(&gh, method, path, body))
}

fn github_ready() -> bool {
    #[cfg(any(test, feature = "test-support", feature = "shots"))]
    return GITHUB.lock().unwrap().is_some();
    #[cfg(not(any(test, feature = "test-support", feature = "shots")))]
    return github::ready().is_some();
}

#[cfg(any(test, feature = "test-support", feature = "shots"))]
async fn fetch(address: &str) -> Result<(String, bool), String> {
    let pages = PAGES.lock().unwrap();
    let found = pages.iter().find(|(a, _)| a == address);
    found.map_or(Err("Trek couldn't reach it.".into()), |(_, text)| {
        Ok((text.clone(), text.trim_start().starts_with('<')))
    })
}

#[cfg(not(any(test, feature = "test-support", feature = "shots")))]
async fn fetch(address: &str) -> Result<(String, bool), String> {
    page::fetch(address).await
}

/// The page at `address`, as a bot reads it.
async fn read_page(address: String) -> Result<String, String> {
    let (text, html) = fetch(&address).await?;
    Ok(page::found(
        &address,
        &match html {
            true => trek_agents::html_to_text(&text),
            false => text,
        },
    ))
}

// ---------- whom it's for ----------

/// Whether a bot with `access` is held: it reads what others wrote beside what's the owner's, so
/// no level and no Allow rule answers for the owner. `kind_of`: the kind of the owner's connection
/// of that name (a Gmail account can be called anything).
fn holds(access: &Access, kind_of: impl Fn(&str) -> Option<&'static str>) -> bool {
    let mailbox = |name: &str| staff::reaches_mail(name, kind_of(name));
    access.connections.iter().any(|g| match g {
        Grant::Connection(name) => desk::is_server(name) || mailbox(name),
        Grant::Kind { kind } => staff::reaches_mail("", Some(kind)),
        Grant::Accounts { connection, .. } => mailbox(connection),
    })
}

/// Answer an agent with `said`.
fn tell(reply: &async_channel::Sender<Reply>, said: Result<String, String>) {
    let answer = said.map(|text| trek_core::ground::result(&text));
    let reply = reply.clone();
    trek_core::runtime().spawn_blocking(move || {
        let answer = answer.and_then(|a| trek_ipc::remote::pack(a, &super::mcp::answers_dir()));
        let _ = reply.try_send(Reply::Done(answer));
    });
}

/// What a bot's draft is checked against, all but what's in its folder.
struct Sources {
    /// It was given the CV.
    cv: bool,
    /// What the owner said in this conversation.
    said: Vec<String>,
}

impl Sources {
    fn unsaid(&self, bot: &str, text: &str, more: &[String]) -> Vec<String> {
        let cv = (self.cv.then(|| store::cv(bot)).flatten()).unwrap_or_default();
        let mut all: Vec<&str> = vec![&cv];
        all.extend(self.said.iter().chain(more).map(String::as_str));
        facts::unsaid(text, &all)
    }
}

/// Do what `wanted` asks in Trek's own folder, or with a read of the profile. Blocking.
fn here(bot: &str, wanted: Wanted, sources: &Sources) -> Result<String, String> {
    Ok(match wanted {
        Wanted::ReadCv => desk::cv_found(store::cv(bot).as_deref()),
        Wanted::ListDrafts => desk::drafts_found(&store::load(bot)?),
        Wanted::ReadDraft(id) => {
            let all = store::load(bot)?;
            let draft = all
                .draft(&id)
                .ok_or("There's no draft with that id. List them again.")?;
            let text = store::draft_text(bot, draft).ok_or("That draft's file is gone.")?;
            format!(
                "{} “{}”:\n{}",
                draft.kind.label(),
                draft.title,
                trek_core::staff::bus::quote_outside("draft", &text)
            )
        }
        Wanted::Criteria => desk::criteria_found(&store::load(bot)?),
        Wanted::ListJobs => desk::jobs_found(&store::load(bot)?),
        Wanted::ReadProfile => github::found(&with_github(github::profile)?),
        Wanted::SaveDraft {
            kind,
            title,
            text,
            unsure,
        } => {
            let draft = Draft {
                id: String::new(),
                kind,
                title,
                at: 0,
                used: None,
                job: None,
                unsure,
                unsaid: sources.unsaid(bot, &text, &[]),
            };
            desk::saved(&store::add_draft(bot, draft, &text)?)
        }
        Wanted::SaveJob(job) => {
            let job = store::add_job(bot, job)?;
            format!(
                "Saved as {}. The owner finds it in your page, under CV and drafts.",
                job.id
            )
        }
        Wanted::Prepare {
            job,
            letter,
            answers,
            unsure,
        } => {
            let all = store::load(bot)?;
            let job = all
                .job(&job)
                .ok_or("There's no saved job with that id. List them again.")?;
            let text = match answers.is_empty() {
                true => letter,
                false => format!("{letter}\n\n## Answers\n\n{answers}"),
            };
            let about = [job.title.clone(), job.employer.clone(), job.place.clone()];
            let draft = Draft {
                id: String::new(),
                kind: Kind::Application,
                title: format!("{} at {}", job.title, job.employer),
                at: 0,
                used: None,
                job: Some(job.id.clone()),
                unsure,
                unsaid: sources.unsaid(bot, &text, &about),
            };
            desk::saved(&store::add_draft(bot, draft, &text)?)
        }
        // The rest are asked about.
        Wanted::ReadPage(_) | Wanted::ProposeProfile { .. } => {
            return Err("Trek can't do that.".into());
        }
    })
}

/// The name of a pull request's branch: when it was opened.
fn branch() -> String {
    format!(
        "trek-profile-{}",
        chrono::Utc::now().format("%Y%m%d-%H%M%S")
    )
}

impl Workspace {
    /// Whether a bot with `access` is held, whatever its own level says ([`holds`]).
    pub fn bot_held(&self, access: &Access) -> bool {
        holds(access, |name| self.connection_kind(name))
    }

    /// What a bot with `access` is told before what it's asked, about whose words it reads and
    /// where its facts come from.
    pub(super) fn bot_told(&self, access: &Access) -> &'static str {
        match (desk::any(access), self.bot_held(access)) {
            (true, _) => desk::HOW,
            (false, true) => desk::MAIL_HOW,
            _ => "",
        }
    }

    /// Bots from before there was a Career template keep what they had of it: also those with
    /// everything turned off now, whose CV or drafts are still here.
    pub(super) fn bots_know_career(&mut self) {
        let mut changed = false;
        for b in self.bots.bots.iter_mut() {
            let Some(t) = b.trek.as_mut().filter(|t| !t.career) else {
                continue;
            };
            if t.has_career() || store::folder(&b.id).is_dir() {
                (t.career, changed) = (true, true);
            }
        }
        if changed {
            self.bots_save();
        }
    }

    /// The level a bot with `access` runs at.
    pub fn bot_level(&self, access: &Access) -> HandHolding {
        match self.bot_held(access) {
            true => HandHolding::Supervised,
            false => access.level(),
        }
    }

    /// Hold `bot` to all that in `thread`, if it has any of this.
    pub(super) fn desk_access(&self, thread: &str, bot: &mut BotOfThread) {
        if !self.bot_held(&bot.access) {
            return;
        }
        bot.access.level = HandHolding::Supervised;
        bot.asks_all = true;
        // Not where the asking may be someone else's.
        bot.searches = bot.access.has(access::Conn::named(desk::JOBS))
            && !bot.offline
            && !self.bot_hears_others(thread)
            && !self.staff_of_care(thread);
    }

    /// An agent's request to one of `trek_core::desk`'s servers (`trek_ipc::remote`).
    pub(super) fn desk_call(&mut self, call: Call, cx: &mut Context<Self>) {
        let reply = call.reply.clone();
        let fail = |e: String| {
            let _ = call.reply.try_send(Reply::Done(Err(e)));
        };
        let server = call.params["server"].as_str().unwrap_or_default();
        let Some(server) = desk::SERVERS.into_iter().find(|s| *s == server) else {
            return fail("There's no such server.".into());
        };
        let Some(bot) = self.thread_bot(&call.thread) else {
            return fail(format!(
                "{} is for a bot that was given it, not for a thread. The owner sets that up in Bots.",
                access::shown_name(server)
            ));
        };
        if let Some(why) = self.bot_tool_refusal(&call.thread, server) {
            return fail(why);
        }
        if call.method == trek_ipc::remote::TOOLS {
            let tools = json!({ "tools": desk::tools(server) });
            let _ = reply.try_send(Reply::Done(Ok(tools)));
            return;
        }
        let tool = call.params["name"].as_str().unwrap_or_default().to_string();
        let arguments = call.params.get("arguments").unwrap_or(&Value::Null);
        let wanted = match desk::read(server, &tool, arguments) {
            Ok(w) => w,
            Err(why) => return fail(why),
        };
        if bot.reads_only && !wanted.reads() {
            let why = format!(
                "{} only reads while it leads the staff. Hand this to the bot whose work it is.",
                bot.name
            );
            self.bot_refused(&bot, server, &tool, &why, cx);
            return fail(why);
        }
        let thread = call.thread;
        match wanted {
            Wanted::ReadPage(address) => {
                self.desk_page(thread, bot, server, tool, address, reply, cx)
            }
            // What's said in a chat app goes to whoever writes there, and Trek can't tell who that
            // is: the owner says so each time, in Trek.
            wanted if server == desk::CV && wanted.reads() && self.bot_hears_others(&thread) => {
                let away = cx.background_executor().clone();
                let why = match self.event_thread(&thread) {
                    true => {
                        "It started by itself, on someone else's words, and what it reads here can end up in what it writes. Allow it only if this work needs your CV."
                    }
                    false => {
                        "It's answering someone in a chat app, and what it reads here can end up there. Allow it only if that's you, or someone you'd show your CV to."
                    }
                };
                let asked = Asked {
                    title: format!("{} wants to read your CV and drafts", bot.name),
                    detail: why.into(),
                    thread,
                    server: server.to_string(),
                    tool,
                    kind: Outward::Send,
                    bot: bot.clone(),
                };
                self.bot_card(asked, cx, move |ok| match ok {
                    Err(why) => tell(&reply, Err(why)),
                    Ok(()) => {
                        let sources = Sources {
                            cv: true,
                            said: vec![],
                        };
                        away.spawn(async move { tell(&reply, here(&bot.id, wanted, &sources)) })
                            .detach();
                    }
                });
            }
            Wanted::ProposeProfile { readme, title, why } => {
                self.desk_propose(thread, bot, server, tool, [readme, title, why], reply, cx)
            }
            wanted => {
                let sources = self.desk_sources(&thread, &bot);
                let changes = !wanted.reads();
                let id = bot.id;
                let done = cx.background_executor().spawn({
                    let id = id.clone();
                    async move { here(&id, wanted, &sources) }
                });
                cx.spawn(async move |this, cx| {
                    let said = done.await;
                    if changes {
                        let _ = this.update(cx, |ws, cx| {
                            match &said {
                                Ok(_) => ws.bot_note(&id, format!("Did {tool}"), false),
                                Err(why) => {
                                    ws.bot_note(&id, format!("{tool} didn't work: {why}"), true)
                                }
                            }
                            ws.desk_look(&id, cx);
                        });
                    }
                    tell(&reply, said);
                })
                .detach();
            }
        }
    }

    /// What a draft made in `thread` may say: the CV, if the bot has it, and the owner's own words
    /// there. In a conversation others write in, or on a task of the staff's, nobody's are theirs.
    fn desk_sources(&self, thread: &str, bot: &BotOfThread) -> Sources {
        let others = self.bot_hears_others(thread) || self.staff().whose(thread).is_some();
        let said = match self.live.get(thread).filter(|l| l.loaded && !others) {
            Some(l) => (l.items.iter())
                .filter_map(|i| match i {
                    Item::User { text, .. } => Some(text.to_string()),
                    _ => None,
                })
                .collect(),
            None => vec![],
        };
        Sources {
            cv: bot.access.has(access::Conn::named(desk::CV)),
            said,
        }
    }

    /// Read `address` for `bot`: at once when it can only be a job's page, else after the owner
    /// has seen the whole address.
    #[allow(clippy::too_many_arguments)]
    fn desk_page(
        &mut self,
        thread: String,
        bot: BotOfThread,
        server: &'static str,
        tool: String,
        address: String,
        reply: async_channel::Sender<Reply>,
        cx: &mut Context<Self>,
    ) {
        let read = move |address: String, reply: async_channel::Sender<Reply>| {
            trek_core::runtime().spawn(async move { tell(&reply, read_page(address).await) });
        };
        if page::is_job(&address) {
            self.bot_note(
                &bot.id,
                format!("Read a page at {}", page::site(&address)),
                false,
            );
            return read(address, reply);
        }
        let asked = Asked {
            title: format!("{} wants to open a page", bot.name),
            thread,
            server: server.to_string(),
            tool,
            // An address can carry something out, so it's answered where sending is.
            kind: Outward::Send,
            detail: format!(
                "Trek reads this page for it, without signing in. The address is sent to {}, so check that nothing of yours is in it.\n\n{}",
                page::site(&address),
                trek_core::approval_text::shown(&address)
            ),
            bot,
        };
        self.bot_card(asked, cx, move |ok| match ok {
            Ok(()) => read(address, reply),
            Err(why) => tell(&reply, Err(why)),
        });
    }

    /// Read the profile, show the owner the whole change `[readme, title, why]` makes, and open
    /// the pull request of exactly that.
    #[allow(clippy::too_many_arguments)]
    fn desk_propose(
        &mut self,
        thread: String,
        bot: BotOfThread,
        server: &'static str,
        tool: String,
        [readme, title, why]: [String; 3],
        reply: async_channel::Sender<Reply>,
        cx: &mut Context<Self>,
    ) {
        let ready = cx.background_executor().spawn(async move {
            github::change(with_github(github::profile)?, &readme, &title, &why)
        });
        cx.spawn(async move |this, cx| {
            let change = match ready.await {
                Ok(c) => c,
                Err(why) => return tell(&reply, Err(why)),
            };
            let (say, answered) = async_channel::bounded(1);
            let id = bot.id.clone();
            let asked = Asked {
                title: format!(
                    "{} wants to open a pull request on your GitHub profile",
                    bot.name
                ),
                thread,
                bot,
                server: server.to_string(),
                tool: tool.clone(),
                kind: Outward::Send,
                detail: change.card.clone(),
            };
            let up = this.update(cx, |ws, cx| {
                ws.bot_card(asked, cx, move |ok| {
                    let _ = say.try_send(ok);
                })
            });
            if up.is_err() {
                return;
            }
            match answered.recv().await {
                Ok(Ok(())) => {}
                Ok(Err(why)) => return tell(&reply, Err(why)),
                Err(_) => return tell(&reply, Err("Nobody answered, so nothing was done.".into())),
            }
            // The change the card showed, whatever was said since, and only if what it was worked
            // out from is still so (`github::open`).
            let said = cx
                .background_executor()
                .spawn(async move { with_github(|ask| github::open(ask, &change, &branch())) })
                .await;
            let _ = this.update(cx, |ws, cx| {
                match &said {
                    Ok(url) => ws.bot_note(&id, format!("Opened {url}"), false),
                    Err(why) => ws.bot_note(&id, format!("{tool} didn't work: {why}"), true),
                }
                cx.notify();
            });
            tell(
                &reply,
                said.map(|url| format!("It's open: {url}. The owner merges it, or closes it.")),
            );
        })
        .detach();
    }

    // ---------- the owner's side ----------

    /// Bot `id`'s desk as last read. `None`: not read yet ([`Workspace::desk_look`]).
    pub fn desk_seen(&self, id: &str) -> Option<Arc<Seen>> {
        self.desk.seen.get(id).cloned()
    }

    /// Read bot `id`'s desk again, for its page.
    pub fn desk_look(&mut self, id: &str, cx: &mut Context<Self>) {
        let bot = id.to_string();
        let read = cx.background_executor().spawn(async move {
            let (desk, problem) = match store::load(&bot) {
                Ok(d) => (d, None),
                Err(why) => (Desk::default(), Some(why)),
            };
            let text = |d: &Draft| Some((d.id.clone(), store::draft_text(&bot, d)?));
            Seen {
                cv: store::cv(&bot),
                texts: desk.drafts.iter().filter_map(text).collect(),
                desk,
                problem,
            }
        });
        let id = id.to_string();
        cx.spawn(async move |this, cx| {
            let seen = read.await;
            let _ = this.update(cx, |ws, cx| {
                // Removed meanwhile: nothing is kept of it.
                if ws.bot(&id).is_some() && ws.desk.seen.get(&id).map(|s| &**s) != Some(&seen) {
                    ws.desk.seen.insert(id, Arc::new(seen));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Do `act` to bot `id`'s desk off the main thread, then read it again. `told` gets what went
    /// wrong, if anything.
    pub fn desk_change(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
        act: impl FnOnce(&str) -> Result<(), String> + Send + 'static,
        told: impl FnOnce(&mut Self, Result<(), String>, &mut Context<Self>) + 'static,
    ) {
        let bot = id.to_string();
        let done = cx.background_executor().spawn(async move { act(&bot) });
        let id = id.to_string();
        cx.spawn(async move |this, cx| {
            let said = done.await;
            let _ = this.update(cx, |ws, cx| {
                ws.desk_look(&id, cx);
                told(ws, said, cx);
            });
        })
        .detach();
    }

    /// Where bot `id`'s CV is kept.
    pub fn desk_cv_path(&self, id: &str) -> PathBuf {
        store::cv_path(id)
    }

    /// Whether a bot can be given the owner's GitHub profile here: `gh` is signed in. Looked at
    /// once, off the main thread.
    pub fn github_ready(&self) -> bool {
        self.desk.github == Some(true)
    }

    /// Look whether `gh` is signed in, unless that's being done.
    pub fn github_check(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.desk.looking, true) {
            return;
        }
        let looked = cx.background_executor().spawn(async { github_ready() });
        cx.spawn(async move |this, cx| {
            let ready = looked.await;
            let _ = this.update(cx, |ws, cx| {
                ws.desk.looking = false;
                if ws.desk.github != Some(ready) {
                    ws.desk.github = Some(ready);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Forget bot `id`'s desk (its folder goes with the bot, `trek_core::bots::store::remove`).
    pub(super) fn desk_drop_bot(&mut self, id: &str) {
        self.desk.seen.remove(id);
    }

    // ---------- what's new in the mail, for what starts on an event ----------

    /// The mailboxes of bot `id`'s that [`Workspace::bot_new_mail`] reads: each Gmail account it
    /// was given and that's on and signed in, by its connection's name. None for the staff's lead,
    /// and none where the owner switched searching off.
    pub fn bot_mailboxes(&self, id: &str) -> Vec<String> {
        let given = (self.bot(id)).and_then(|b| b.trek.as_ref()?.access.as_ref());
        match given.filter(|_| self.staff().lead.as_deref() != Some(id)) {
            Some(access) => self.mailboxes_in(access),
            None => vec![],
        }
    }

    /// The mailboxes among what `access` gives that Trek can look in: on, and with their search.
    pub fn mailboxes_in(&self, access: &trek_core::bots::access::Access) -> Vec<String> {
        (self.settings.tools.mcp_servers.iter())
            .filter(|s| s.is_http() && self.for_agents(s))
            .filter(|s| self.connection_kind(&s.name) == Some(mail::KIND))
            .filter(|s| s.tool_on(mail::TOOL) && access.has(self.conn(&s.name)))
            .map(|s| s.name.clone())
            .collect()
    }

    /// What came to `mailbox`, one of [`Workspace::bot_mailboxes`], after `since` (ms): who wrote,
    /// the subject and when. Trek asks by itself, off the main thread; no agent runs and nothing
    /// in the mailbox changes. Whether the bot still has the mailbox is checked again once the
    /// answer is here. When to ask, what counts and what was told already are the caller's.
    pub fn bot_new_mail(
        &self,
        id: &str,
        mailbox: &str,
        since: i64,
        cx: &mut Context<Self>,
    ) -> Task<Result<mail::New, String>> {
        const NOT_GIVEN: &str = "The bot doesn't have that mailbox.";
        let (id, mailbox) = (id.to_string(), mailbox.to_string());
        let config = (self.settings.tools.mcp_servers.iter())
            .find(|s| s.name == mailbox)
            .filter(|_| self.bot_mailboxes(&id).contains(&mailbox));
        let Some(config) = config.cloned() else {
            return Task::ready(Err(NOT_GIVEN.into()));
        };
        let asked = trek_core::runtime().spawn(new_mail(config.clone(), since));
        cx.spawn(async move |this, cx| {
            let found = asked.await.map_err(|e| e.to_string())?;
            let still = this.update(cx, |ws, _| {
                ws.bot_mailboxes(&id).contains(&mailbox)
                    && (ws.settings.tools.mcp_servers.iter())
                        .any(|s| config.reaches_the_same(s) && config.headers == s.headers)
            });
            match still {
                Ok(true) => found,
                _ => Err(NOT_GIVEN.into()),
            }
        })
    }

    // ---------- the weekly check ----------

    /// Whether bot `id`'s weekly check is on.
    pub fn bot_weekly(&self, id: &str) -> Option<Weekly> {
        self.bot(id)?.trek.as_ref()?.weekly
    }

    /// Turn bot `id`'s weekly check on or off.
    pub fn bot_set_weekly(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        if on && self.schedule_holds(id, cx) {
            return;
        }
        let Some(t) = self.bot_mut(id).and_then(|b| b.trek.as_mut()) else {
            return;
        };
        if t.weekly.is_some() == on {
            return;
        }
        t.weekly = on.then(|| Weekly::from(now_ms()));
        t.career = true;
        self.bots_save();
        let said = match on {
            true => "Turned its weekly check on",
            false => "Turned its weekly check off",
        };
        self.bot_note(id, said, false);
        cx.notify();
    }

    /// Whether `b` was given `what` of the desk.
    fn reads(b: &trek_core::bots::Bot, what: &str) -> bool {
        (b.trek.as_ref())
            .and_then(|t| t.access.as_ref())
            .is_some_and(|a| a.has(access::Conn::named(what)))
    }

    /// Whether `b`'s weekly check is due: of a bot that still has the CV, isn't paused and isn't
    /// held with the staff (its place on it, its limits).
    pub(super) fn weekly_due(&self, b: &trek_core::bots::Bot, now: i64) -> bool {
        !self.bot_halted(b)
            && Self::reads(b, desk::CV)
            && (b.trek.as_ref().and_then(|t| t.weekly)).is_some_and(|w| w.schedule.due(now, w.last))
    }

    /// Run the weekly checks that are due.
    pub(super) fn weekly_tick(&mut self, now: i64, cx: &mut Context<Self>) {
        let due: Vec<(String, bool)> = self
            .bots
            .bots
            .iter()
            .filter(|b| self.weekly_due(b, now))
            .map(|b| (b.id.clone(), Self::reads(b, desk::PROFILE)))
            .collect();
        for (id, profile) in due {
            let ran = |t: &mut TrekBot, at: Option<i64>| {
                let w = t.weekly.as_mut()?;
                Some(std::mem::replace(&mut w.last, at?))
            };
            if !self.bot_own_run_is_had(&id, now, ran, cx) {
                continue;
            }
            self.bot_note(&id, "Its weekly check", false);
            self.bot_start_thread(&id, &desk::weekly_ask(profile), vec![], false, cx);
        }
    }
}

#[cfg(feature = "shots")]
impl Workspace {
    /// `bots desk <what>`: the demo's Juniper with its owner's career, all of it
    /// made up, on a made-up GitHub.
    /// - `demo`: given the CV, the profile and looking for jobs, with a CV, drafts and two jobs.
    ///   `bare`: given the CV alone, with none added, and no `gh` here.
    /// - `propose` / `page`: Juniper, its thread on screen, asks to open a pull request on the
    ///   profile, or to open a page (`approve` and `deny` answer the card).
    /// - `opened <n>`: fails unless `n` pull requests were opened (nowhere).
    /// - `weekly <on|off>`: fails unless the weekly check is so.
    /// - `clear`: nothing of it left.
    pub fn desk_demo(&mut self, what: &str, cx: &mut Context<Self>) -> anyhow::Result<()> {
        use trek_core::desk::Job;
        let said = |e: String| anyhow::anyhow!("bots desk: {e}");
        let bot = (self.bots.bots.iter())
            .find(|b| b.name == "Juniper")
            .map(|b| b.id.clone())
            .ok_or_else(|| anyhow::anyhow!("bots desk: run `bots demo` first"))?;
        let mut access = (self.bot(&bot).and_then(|b| b.trek.as_ref()))
            .and_then(|t| t.access.clone())
            .unwrap_or_default();
        let (verb, rest) = what.split_once(' ').unwrap_or((what, ""));
        match verb {
            "demo" | "bare" => {
                store::clear(&bot);
                for s in desk::SERVERS {
                    access.set(s, verb == "demo" || s == desk::CV);
                }
                let all = verb == "demo";
                stand_in_github(all.then(|| {
                    github::stand_in::GitHub::of(
                        "robinvale",
                        Some("# Robin Vale\n\nBridge engineer in Larchford.\n\n- Load models for footbridges\n- Open tools for survey data\n"),
                    )
                }));
                if all {
                    let cv = "# Robin Vale\n\nStructural engineer, Larchford\n\n## Work\n\nSenior engineer, Alder & Finch, 2022 to now. Lead on 3 footbridges.\nEngineer, Harrow Bridgeworks, 2018 to 2022.\n\n## Skills\n\nSteel design, load modelling, Python\n";
                    store::set_cv(&bot, cv).map_err(said)?;
                    store::change(&bot, |d| {
                        d.criteria = "Senior structural work on bridges, in Larchford or remote, from 70,000 a year. No defence.".into();
                    })
                    .map_err(said)?;
                    let job = |title: &str,
                               employer: &str,
                               link: &str,
                               place: &str,
                               pay: &str,
                               why: &str| Job {
                        title: title.into(),
                        employer: employer.into(),
                        link: link.into(),
                        place: place.into(),
                        pay: pay.into(),
                        why: why.into(),
                        ..Job::default()
                    };
                    store::add_job(&bot, job("Bridge engineer", "Northway Rail", "https://careers.northway.example/jobs/118", "Remote", "", "Steel footbridges, as in your last three. The ad doesn't say what it pays.")).map_err(said)?;
                    let lead = store::add_job(
                        &bot,
                        job(
                            "Lead structural engineer",
                            "Tern Coast Trust",
                            "https://boards.greenhouse.io/terncoast/jobs/4401",
                            "Larchford",
                            "74,000 to 82,000",
                            "Bridges, in Larchford, and within what you asked for.",
                        ),
                    )
                    .map_err(said)?;
                    self.desk_drafts_demo(&bot, &lead)?;
                }
                self.bot_set_access(&bot, access, cx);
                if let Some(b) = self.bot_mut(&bot) {
                    b.detail = "Profile and jobs".into();
                    if let Some(t) = b.trek.as_mut() {
                        t.role = "Profile and jobs".into();
                        t.weekly = None;
                    }
                }
                self.open_bots(cx);
                self.select_bot(Some(bot.clone()), cx);
                self.github_check(cx);
                self.desk_look(&bot, cx);
            }
            "propose" | "page" => {
                let thread = (self.bot(&bot).and_then(|b| b.trek.as_ref()))
                    .and_then(|t| t.threads.last().cloned())
                    .ok_or_else(|| anyhow::anyhow!("bots desk: Juniper has no thread"))?;
                let params = match verb {
                    "propose" => {
                        json!({ "server": desk::PROFILE, "name": "propose_profile", "arguments": {
                            "readme": "# Robin Vale\n\nSenior structural engineer in Larchford, at Alder & Finch.\n\n- Load models for footbridges\n- Open tools for survey data\n",
                            "title": "Bring the profile up to date", "why": "Your CV says senior engineer at Alder & Finch since 2022." } })
                    }
                    _ => json!({ "server": desk::JOBS, "name": "read_page", "arguments": {
                        "url": "https://careers.northway.example/jobs/118" } }),
                };
                self.navigate(super::Route::Thread(thread.clone()), cx);
                // Nobody waits for the answer.
                let (reply, _) = async_channel::bounded(1);
                let method = trek_ipc::remote::CALL.into();
                self.desk_call(
                    Call {
                        thread,
                        method,
                        params,
                        reply,
                    },
                    cx,
                );
            }
            "opened" => {
                let n = (GITHUB.lock().unwrap().iter())
                    .flat_map(|h| &h.did)
                    .filter(|(m, path, _)| m == "POST" && path.ends_with("/pulls"))
                    .count();
                anyhow::ensure!(rest.trim() == n.to_string(), "bots desk: {n} were opened");
            }
            "weekly" => {
                let on = self.bot_weekly(&bot).is_some();
                anyhow::ensure!(on == (rest.trim() == "on"), "bots desk weekly: it's {on}");
            }
            "clear" => {
                for s in desk::SERVERS {
                    access.set(s, false);
                }
                self.bot_set_weekly(&bot, false, cx);
                self.bot_set_access(&bot, access, cx);
                store::clear(&bot);
                stand_in_github(None);
                self.desk = DeskState::default();
                cx.notify();
            }
            other => anyhow::bail!("bots desk {other}: demo|bare|propose|page|opened|weekly|clear"),
        }
        Ok(())
    }

    fn desk_drafts_demo(&self, bot: &str, job: &trek_core::desk::Job) -> anyhow::Result<()> {
        let draft = |kind, title: &str, unsure: &[&str]| Draft {
            id: String::new(),
            kind,
            title: title.into(),
            at: 0,
            used: None,
            job: None,
            unsure: unsure.iter().map(|s| s.to_string()).collect(),
            unsaid: vec![],
        };
        let sources = Sources {
            cv: true,
            said: vec![],
        };
        let drafts = [
            (
                Draft {
                    used: Some(now_ms() - 3 * 86_400_000),
                    ..draft(Kind::LinkedInHeadline, "Headline", &[])
                },
                "Senior structural engineer at Alder & Finch · footbridges, steel, load modelling",
            ),
            (
                Draft {
                    job: Some(job.id.clone()),
                    ..draft(
                        Kind::Application,
                        "Lead structural engineer at Tern Coast Trust",
                        &["The ad asks for your notice period. Only you can answer that."],
                    )
                },
                "Dear hiring team,\n\nI'm a structural engineer in Larchford. At Alder & Finch I lead on 3 footbridges, from the load model to the site, and I'd like to bring that to Tern Coast Trust.\n\nRobin Vale",
            ),
            (
                draft(Kind::LinkedInAbout, "About, shorter", &[]),
                "I design bridges people walk on. Since 2022 I've been senior engineer at Alder & Finch, where I lead on 3 footbridges. Before that I spent four years at Harrow Bridgeworks, and I'm a member of the Larchford Institute.",
            ),
        ];
        for (mut d, text) in drafts {
            d.unsaid = sources.unsaid(bot, text, &[job.title.clone(), job.employer.clone()]);
            store::add_draft(bot, d, text).map_err(|e| anyhow::anyhow!(e))?;
        }
        // The used one is from last week.
        store::change(bot, |d| d.drafts[0].at -= 5 * 86_400_000).map_err(|e| anyhow::anyhow!(e))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bot_with_mail_or_any_of_this_is_held() {
        let with = |f: &dyn Fn(&mut Access)| {
            let mut a = Access::safe();
            f(&mut a);
            holds(&a, |name| (name == "work").then_some("gmail"))
        };
        assert!(!with(&|_| {}));
        // An account by the name the owner gave it.
        assert!(with(&|a| a.set("work", true)));
        assert!(!with(&|a| a.set("trek-browser", true)));
        for s in desk::SERVERS.into_iter().chain(["gmail", "outlook"]) {
            assert!(with(&|a| a.set(s, true)), "{s}");
        }
    }
}
