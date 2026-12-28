//! What a bot is given of the owner's day (`trek_core::ground`, docs/ground-worker.md): Apple's
//! Contacts, Calendar and Reminders, sending a text, and school. This is the workspace's part:
//!
//! - a call over Trek's channel ([`Workspace::ground_call`]), answered for a bot that was given
//!   that server and nobody else;
//! - reading goes straight to the helper (`crate::apple`); a change or a text is looked at first,
//!   put on the owner's card, and sent as it was captured before the card went up;
//! - what macOS allows, for the bot's settings, and the owner's button that has it ask;
//! - school feeds: fetched and kept a while, and the reminders of what's due.

use super::bot_access::{Asked, BotOfThread};
use super::bots::ALERT_PREFIX;
use super::{Workspace, WorkspaceEvent};
use crate::apple;
use crate::ipc::{Call, Reply};
use gpui_kit::Context;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use trek_apple::{
    AccountKind, Answer, Calendar, Event, Failure, Outcome, Part, Permissions, Reminder, Request,
};
use trek_core::bots::access::{self, Conn};
use trek_core::ground::feeds::{self, Feed, Item, School};
use trek_core::ground::{self, Connected, Known, Wanted};
use trek_core::staff::Outward;
use trek_core::store::now_ms;

/// How long a feed is taken as read.
const FRESH_MS: i64 = 30 * 60 * 1000;

/// What the workspace keeps of all this while it runs.
#[derive(Default)]
pub struct GroundState {
    /// What macOS allows Trek Bots, as last asked. `None`: not asked yet.
    pub permissions: Option<Result<Permissions, Failure>>,
    /// macOS is asking the owner, or Trek is asking macOS.
    pub asking: HashSet<Part>,
    checking: bool,
    /// Each feed's calendar as last fetched, by the feed's id.
    read: HashMap<String, Read>,
    /// When each bot's deadlines were last looked at for a reminder.
    pub looked: HashMap<String, i64>,
}

/// A feed as it was last fetched.
#[derive(Clone)]
struct Read {
    at: i64,
    /// What it had, the last time it had something.
    text: Option<Arc<str>>,
    /// Why the last fetch didn't work.
    problem: Option<String>,
}

/// In place of the internet, in test and capture builds: the calendars by their addresses.
#[cfg(any(test, feature = "test-support", feature = "shots"))]
static STAND_IN_FEEDS: std::sync::Mutex<Vec<(String, Result<String, String>)>> =
    std::sync::Mutex::new(vec![]);

#[cfg(any(test, feature = "test-support", feature = "shots"))]
pub fn stand_in_feeds(feeds: Vec<(String, Result<String, String>)>) {
    *STAND_IN_FEEDS.lock().unwrap() = feeds;
}

#[cfg(any(test, feature = "test-support", feature = "shots"))]
async fn fetch(address: &str) -> Result<String, String> {
    feeds::address(address)?;
    let feeds = STAND_IN_FEEDS.lock().unwrap();
    let found = feeds.iter().find(|(a, _)| a == address);
    found.map_or(Err("Trek couldn't reach it.".into()), |(_, r)| r.clone())
}

#[cfg(not(any(test, feature = "test-support", feature = "shots")))]
async fn fetch(address: &str) -> Result<String, String> {
    feeds::fetch(address).await
}

/// Read `feed` from where its address, in the Keychain, says. Off the main thread.
async fn fetch_feed(id: String) -> Result<String, String> {
    let address = tokio::task::spawn_blocking(move || feeds::read_address(&id)).await;
    match address.ok().flatten() {
        Some(a) => fetch(&a).await,
        None => Err("Its address isn't on this computer. Add it again.".into()),
    }
}

/// A change or a text, looked at and ready for the card: what's shown, and exactly what's asked
/// of the helper after a yes.
struct Ready {
    kind: Outward,
    /// "send a text", for "Maple wants to …".
    doing: &'static str,
    card: String,
    request: Request,
    /// What the agent is told once it's done.
    done: &'static str,
}

/// `outcome` as `pick` wants it, or why not for the agent.
fn got<T>(outcome: Outcome, pick: impl FnOnce(Answer) -> Option<T>) -> Result<T, String> {
    outcome
        .map_err(|f| ground::failed(&f))
        .and_then(|a| pick(a).ok_or_else(|| "Trek Bots answered something else.".to_string()))
}

fn calendars(request: Request) -> Result<Vec<Calendar>, String> {
    got(apple::ask(request), |a| match a {
        Answer::Calendars(c) => Some(c),
        _ => None,
    })
}

fn events(request: Request) -> Result<Vec<Event>, String> {
    got(apple::ask(request), |a| match a {
        Answer::Events(e) => Some(e),
        _ => None,
    })
}

/// What a bot may be started on of the owner's next days (`super::bot_events`).
#[derive(Debug)]
pub(super) struct Day {
    /// What's in the calendars the owner would be at, the soonest first.
    pub going: Vec<Event>,
    /// Up to when (seconds) that's all there is: one answer holds so many.
    pub going_to: i64,
    /// What's in a calendar they only follow.
    pub followed: Vec<Event>,
    pub followed_to: i64,
    /// Or why they couldn't be read: the calendars still count.
    pub reminders: Result<Vec<Reminder>, String>,
    pub reminders_to: i64,
}

/// Up to when an answer of `read` things, the last of them at `last`, has all there is.
fn all_to(read: usize, last: Option<i64>) -> i64 {
    match last {
        Some(at) if read >= trek_apple::MOST => at,
        _ => i64::MAX,
    }
}

/// The calendars, the reminders, or both, between `from` and `to` (seconds), and the calendars
/// that are only `followed` where that's asked. Blocking, and it never has macOS ask the owner.
/// Calendars the bot reaches through a connection too are read here: it has them either way, and
/// nothing is listed twice.
pub(super) fn day(
    calendar: bool,
    followed: bool,
    reminders: bool,
    from: i64,
    to: i64,
) -> Result<Day, String> {
    let allowed = |part: Part, outcome: Outcome| match outcome {
        Err(Failure::Permission(..)) => Err(format!(
            "macOS doesn't let Trek Bots use {} yet. Allow it in Your day.",
            match part {
                Part::Calendar => "Calendar",
                _ => "Reminders",
            }
        )),
        Err(f) => Err(ground::failed(&f)),
        Ok(a) => Ok(a),
    };
    let other = || "Trek Bots answered something else.".to_string();
    let mut out = Day {
        going: vec![],
        going_to: i64::MAX,
        followed: vec![],
        followed_to: i64::MAX,
        reminders: Ok(vec![]),
        reminders_to: i64::MAX,
    };
    if calendar {
        let all = match allowed(Part::Calendar, apple::ask(Request::Calendars))? {
            Answer::Calendars(c) => c,
            _ => return Err(other()),
        };
        let (follows, own): (Vec<Calendar>, Vec<Calendar>) = (all.into_iter())
            .partition(|c| matches!(c.kind, AccountKind::Subscribed | AccountKind::Birthdays));
        let within = |calendars: Vec<Calendar>| {
            // None to look in isn't all of them.
            if calendars.is_empty() {
                return Ok(vec![]);
            }
            let asked = Request::Events {
                calendars: calendars.into_iter().map(|c| c.id).collect(),
                from,
                to,
            };
            match allowed(Part::Calendar, apple::ask(asked))? {
                Answer::Events(e) => Ok(e),
                _ => Err(other()),
            }
        };
        out.going = within(own)?;
        out.going_to = all_to(out.going.len(), out.going.last().map(|e| e.start));
        if followed {
            out.followed = within(follows)?;
            out.followed_to = all_to(out.followed.len(), out.followed.last().map(|e| e.start));
        }
    }
    if reminders {
        let asked = Request::Reminders {
            lists: vec![],
            done: false,
        };
        out.reminders = allowed(Part::Reminders, apple::ask(asked)).and_then(|a| match a {
            Answer::Reminders(r) => Ok(r),
            _ => Err(other()),
        });
        // Those with no date come last.
        if let Ok(r) = &out.reminders {
            out.reminders_to = all_to(r.len(), r.last().and_then(|r| r.due));
        }
    }
    Ok(out)
}

/// Why calendar `c` can't be used here: the bot has another way to it.
fn elsewhere_words(connection: &str) -> String {
    format!(
        "That calendar isn't reached here: use your connection {connection} for it, so nothing is there twice."
    )
}

/// Look up what `wanted` asks for: words for the agent. Blocking.
fn look_up(wanted: Wanted, connected: &[Connected]) -> Result<String, String> {
    Ok(match wanted {
        Wanted::FindPeople(query) => {
            let people = got(apple::ask(Request::FindPeople { query }), |a| match a {
                Answer::People(p) => Some(p),
                _ => None,
            })?;
            ground::people_found(&people)
        }
        Wanted::Calendars => {
            let all = calendars(Request::Calendars)?;
            ground::calendars_found(&all, &ground::other_routes(&all, connected))
        }
        Wanted::Events {
            from,
            to,
            calendar,
            query,
        } => {
            let all = calendars(Request::Calendars)?;
            let routes = ground::other_routes(&all, connected);
            if let Some(id) = &calendar {
                let c = all.iter().find(|c| &c.id == id).ok_or_else(|| {
                    "There's no calendar with that id. List them again.".to_string()
                })?;
                if let Some(connection) = routes.get(&c.account_id) {
                    return Err(elsewhere_words(connection));
                }
            }
            let here: Vec<String> = all
                .iter()
                .filter(|c| !routes.contains_key(&c.account_id))
                .filter(|c| calendar.as_ref().is_none_or(|id| &c.id == id))
                .map(|c| c.id.clone())
                .collect();
            // None to look in isn't all of them.
            let mut found = match here.is_empty() {
                true => vec![],
                false => events(Request::Events {
                    calendars: here,
                    from,
                    to,
                })?,
            };
            if let Some(q) = query.map(|q| q.to_lowercase()) {
                found.retain(|e| {
                    [&e.title, &e.location, &e.notes]
                        .iter()
                        .any(|t| t.to_lowercase().contains(q.trim()))
                });
            }
            ground::events_found(&found)
        }
        Wanted::ReminderLists => ground::lists_found(&calendars(Request::ReminderLists)?),
        Wanted::Reminders { list, done } => {
            let found = got(
                apple::ask(Request::Reminders {
                    lists: list.into_iter().collect(),
                    done,
                }),
                |a| match a {
                    Answer::Reminders(r) => Some(r),
                    _ => None,
                },
            )?;
            ground::reminders_found(&found)
        }
        // School is the workspace's own, and the rest are asked about.
        _ => return Err("Trek can't do that.".into()),
    })
}

/// Event `id` at `start` as it is now, if it may be changed from here.
fn event_now(id: String, start: i64, connected: &[Connected]) -> Result<Event, String> {
    let all = calendars(Request::Calendars)?;
    let was = events(Request::Event { id, start })?
        .pop()
        .ok_or_else(|| ground::failed(&Failure::NotFound))?;
    let routes = ground::other_routes(&all, connected);
    // One whose calendar isn't listed can't be told apart from one left out.
    let calendar = all
        .iter()
        .find(|c| c.id == was.calendar_id)
        .ok_or_else(|| ground::failed(&Failure::NotFound))?;
    if let Some(connection) = routes.get(&calendar.account_id) {
        return Err(elsewhere_words(connection));
    }
    match was.writable {
        true => Ok(was),
        false => Err("That calendar can only be read.".into()),
    }
}

/// Look at what `wanted` would change, and put its card together. Blocking.
fn prepare(wanted: Wanted, connected: &[Connected]) -> Result<Ready, String> {
    let changes = |others: bool| match others {
        true => Outward::Send,
        false => Outward::Calendar,
    };
    Ok(match wanted {
        Wanted::SendText(text) => {
            let known = match apple::ask(Request::WhoHas {
                address: text.to.clone(),
            }) {
                Ok(Answer::People(p)) => Known::People(p),
                _ => Known::CantSay,
            };
            Ready {
                kind: Outward::Send,
                doing: "send a text",
                card: ground::text_card(&text, &known),
                request: Request::SendText(text),
                done: "Messages took it. Trek can't see whether it arrived, or any answer.",
            }
        }
        Wanted::AddEvent { calendar, set } => {
            let all = calendars(Request::Calendars)?;
            let c = all
                .iter()
                .find(|c| c.id == calendar)
                .ok_or("There's no calendar with that id. List them again.")?;
            if let Some(connection) = ground::other_routes(&all, connected).get(&c.account_id) {
                return Err(elsewhere_words(connection));
            }
            if !c.writable {
                return Err("That calendar can only be read.".into());
            }
            Ready {
                kind: Outward::Calendar,
                doing: "add to your calendar",
                card: ground::add_event_card(c, &set),
                request: Request::AddEvent { calendar, set },
                done: "It's in the calendar.",
            }
        }
        Wanted::ChangeEvent { id, start, set } => {
            let was = event_now(id, start, connected)?;
            let set = ground::moved(&was, &set)?;
            Ready {
                kind: changes(ground::reaches_others(&was)),
                doing: "change an event",
                card: ground::change_event_card(&was, &set),
                request: Request::ChangeEvent {
                    was: Box::new(was),
                    set,
                },
                done: "It's changed.",
            }
        }
        Wanted::DeleteEvent { id, start } => {
            let was = event_now(id, start, connected)?;
            Ready {
                kind: changes(ground::reaches_others(&was)),
                doing: "delete an event",
                card: ground::delete_event_card(&was),
                request: Request::DeleteEvent { was: Box::new(was) },
                done: "It's deleted.",
            }
        }
        Wanted::AddReminder { list, set } => {
            let lists = calendars(Request::ReminderLists)?;
            // The helper puts the owner's usual list first.
            let l = match &list {
                Some(id) => lists.iter().find(|l| &l.id == id),
                None => lists.first(),
            }
            .ok_or("There's no such list. List them again.")?;
            if !l.writable {
                return Err("That list can only be read.".into());
            }
            Ready {
                kind: Outward::Calendar,
                doing: "add a reminder",
                card: ground::add_reminder_card(&l.title, &set),
                request: Request::AddReminder {
                    list: l.id.clone(),
                    set,
                },
                done: "It's in Reminders.",
            }
        }
        Wanted::ChangeReminder { id, set } => {
            let was = got(apple::ask(Request::Reminder { id }), |a| match a {
                Answer::Reminders(mut r) => Some(r.pop()),
                _ => None,
            })?
            .ok_or_else(|| ground::failed(&Failure::NotFound))?;
            Ready {
                kind: Outward::Calendar,
                doing: "change a reminder",
                card: ground::change_reminder_card(&was, &set),
                request: Request::ChangeReminder {
                    was: Box::new(was),
                    set,
                },
                done: "It's changed.",
            }
        }
        _ => return Err("Trek can't do that.".into()),
    })
}

/// Answer an agent with `said`.
fn tell(reply: &async_channel::Sender<Reply>, said: Result<String, String>) {
    let answer = said.map(|text| ground::result(&text));
    let reply = reply.clone();
    trek_core::runtime().spawn_blocking(move || {
        let answer = answer.and_then(|a| trek_ipc::remote::pack(a, &super::mcp::answers_dir()));
        let _ = reply.try_send(Reply::Done(answer));
    });
}

impl Workspace {
    /// An agent's request to one of `trek_core::ground`'s servers (`trek_ipc::remote`).
    pub(super) fn ground_call(&mut self, call: Call, cx: &mut Context<Self>) {
        let reply = call.reply.clone();
        let fail = |e: String| {
            let _ = call.reply.try_send(Reply::Done(Err(e)));
        };
        let server = call.params["server"].as_str().unwrap_or_default();
        let server = match ground::SERVERS.iter().find(|s| **s == server) {
            Some(s) => *s,
            None => return fail("There's no such server.".into()),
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
        if ground::part(server).is_some() && !apple::available() {
            return fail(format!("{} needs a Mac.", access::shown_name(server)));
        }
        if call.method == trek_ipc::remote::TOOLS {
            let tools = json!({ "tools": ground::tools(server) });
            let _ = reply.try_send(Reply::Done(Ok(tools)));
            return;
        }
        let tool = call.params["name"].as_str().unwrap_or_default().to_string();
        let arguments = call.params.get("arguments").unwrap_or(&Value::Null);
        let wanted = match ground::read(server, &tool, arguments) {
            Ok(w) => w,
            Err(why) => return fail(why),
        };
        match wanted {
            Wanted::Deadlines { days } => {
                let now = now_ms() / 1000;
                return self.school_look(&bot, true, now, now + days * 86_400, reply, cx);
            }
            Wanted::SchoolEvents { from, to } => {
                return self.school_look(&bot, false, from, to, reply, cx);
            }
            _ => {}
        }
        let connected = self.calendar_connections(&bot);
        if !wanted.asks() {
            trek_core::runtime().spawn(async move {
                let said = tokio::task::spawn_blocking(move || look_up(wanted, &connected)).await;
                tell(&reply, said.unwrap_or_else(|e| Err(e.to_string())));
            });
            return;
        }
        if bot.reads_only {
            let why = format!(
                "{} only reads while it leads the staff. Hand this to the bot whose work it is.",
                bot.name
            );
            self.bot_refused(&bot, server, &tool, &why, cx);
            return fail(why);
        }
        self.ground_change(call.thread, bot, server, tool, wanted, connected, reply, cx);
    }

    /// Look at what `wanted` changes, ask the owner, and do exactly that.
    #[allow(clippy::too_many_arguments)]
    fn ground_change(
        &mut self,
        thread: String,
        bot: BotOfThread,
        server: &'static str,
        tool: String,
        wanted: Wanted,
        connected: Vec<Connected>,
        reply: async_channel::Sender<Reply>,
        cx: &mut Context<Self>,
    ) {
        let ready = cx
            .background_executor()
            .spawn(async move { prepare(wanted, &connected) });
        cx.spawn(async move |this, cx| {
            let ready = match ready.await {
                Ok(r) => r,
                Err(why) => return tell(&reply, Err(why)),
            };
            let Ready {
                kind,
                doing,
                card,
                request,
                done,
            } = ready;
            let (say, answered) = async_channel::bounded(1);
            let id = bot.id.clone();
            let asked = Asked {
                title: format!("{} wants to {doing}", bot.name),
                thread,
                bot,
                server: server.to_string(),
                tool: tool.clone(),
                kind,
                detail: card,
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
            // The request captured above, whatever was said or changed since.
            let did = cx
                .background_executor()
                .spawn(async move { apple::ask(request) })
                .await;
            let said = match did {
                Ok(_) => Ok(done.to_string()),
                Err(f) => Err(ground::failed(&f)),
            };
            let _ = this.update(cx, |ws, cx| {
                match &said {
                    Ok(_) => ws.bot_note(&id, format!("Did {tool}"), false),
                    Err(why) => ws.bot_note(&id, format!("{tool} didn't work: {why}"), true),
                }
                cx.notify();
            });
            tell(&reply, said);
        })
        .detach();
    }

    /// The Google and Outlook calendar connections `bot` has.
    fn calendar_connections(&self, bot: &BotOfThread) -> Vec<Connected> {
        self.settings
            .tools
            .mcp_servers
            .iter()
            .filter(|s| self.for_agents(s))
            .filter_map(|s| {
                let kind = trek_core::mcp_catalog::of(s)?.id;
                let calendar = kind == ground::GOOGLE || kind == ground::OUTLOOK;
                let conn = Conn {
                    name: &s.name,
                    kind: Some(kind),
                };
                (calendar && bot.access.has(conn)).then(|| Connected {
                    name: s.name.clone(),
                    kind: kind.to_string(),
                    account: Some(s.signed_in_as.clone()).filter(|a| !a.is_empty()),
                })
            })
            .collect()
    }

    /// The same, by bot, for its settings: the accounts its Apple Calendar leaves to them.
    pub fn bot_calendar_connections(&self, id: &str) -> Vec<String> {
        let Some(b) = self.bot(id) else {
            return vec![];
        };
        let bot = BotOfThread {
            id: b.id.clone(),
            name: b.name.clone(),
            access: (b.trek.as_ref())
                .and_then(|t| t.access.clone())
                .unwrap_or_default(),
            reads_only: false,
            asks_all: false,
            offline: false,
            searches: false,
        };
        (self.calendar_connections(&bot).into_iter())
            .map(|c| c.name)
            .collect()
    }

    // ---------- macOS's permission ----------

    /// Ask the helper what macOS allows, unless it's known or being asked. `again`: whatever was
    /// known (the owner may have been to System Settings).
    pub fn apple_check(&mut self, again: bool, cx: &mut Context<Self>) {
        if !apple::available()
            || self.ground.checking
            || (self.ground.permissions.is_some() && !again)
        {
            return;
        }
        self.ground.checking = true;
        let asked = cx
            .background_executor()
            .spawn(async { apple::ask(Request::Permissions) });
        cx.spawn(async move |this, cx| {
            let outcome = asked.await;
            let _ = this.update(cx, |ws, cx| {
                ws.ground.checking = false;
                ws.apple_allows(outcome, cx);
            });
        })
        .detach();
    }

    fn apple_allows(&mut self, outcome: Outcome, cx: &mut Context<Self>) {
        let now = match outcome {
            Ok(Answer::Permissions(p)) => Ok(p),
            Ok(_) => Err(Failure::Other("Trek Bots answered something else.".into())),
            Err(f) => Err(f),
        };
        if self.ground.permissions.as_ref() != Some(&now) {
            self.ground.permissions = Some(now);
            cx.notify();
        }
    }

    /// The owner's Allow button on `part`: macOS asks them. Nothing a bot does gets here.
    pub fn apple_allow(&mut self, part: Part, cx: &mut Context<Self>) {
        if !self.ground.asking.insert(part) {
            return;
        }
        cx.notify();
        let asked = cx
            .background_executor()
            .spawn(async move { apple::ask(Request::Ask { part }) });
        cx.spawn(async move |this, cx| {
            let outcome = asked.await;
            let _ = this.update(cx, |ws, cx| {
                ws.ground.asking.remove(&part);
                ws.apple_allows(outcome, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Open System Settings where the owner turns `part` on, and look for a few minutes whether
    /// they have.
    pub fn apple_open_settings(&mut self, part: Part, cx: &mut Context<Self>) {
        // A capture build leaves the computer it runs on alone.
        #[cfg(not(feature = "shots"))]
        cx.open_url(&apple::settings_page(part));
        cx.spawn(async move |this, cx| {
            for _ in 0..90 {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(2))
                    .await;
                let allowed = this.update(cx, |ws, cx| {
                    ws.apple_check(true, cx);
                    matches!(&ws.ground.permissions, Some(Ok(p)) if p.of(part) == trek_apple::Permission::Allowed)
                });
                if allowed.unwrap_or(true) {
                    break;
                }
            }
        })
        .detach();
    }

    // ---------- school ----------

    /// Bot `id`'s school, if it's one of Trek's.
    pub fn bot_school(&self, id: &str) -> Option<School> {
        let t = self.bot(id)?.trek.as_ref()?;
        Some(t.school.clone().unwrap_or_default())
    }

    /// Change bot `id`'s school with `f`.
    pub fn bot_set_school(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut School),
    ) {
        let Some(t) = self.bot_mut(id).and_then(|b| b.trek.as_mut()) else {
            return;
        };
        let mut school = t.school.clone().unwrap_or_default();
        f(&mut school);
        t.school = Some(school).filter(|s| *s != School::default());
        self.bots_save();
        cx.notify();
    }

    /// Give bot `id` the school calendar at `address`, as `name`. It's fetched first; `told` gets
    /// what went wrong, if anything.
    pub fn bot_add_feed(
        &mut self,
        id: &str,
        name: &str,
        address: &str,
        deadlines: bool,
        cx: &mut Context<Self>,
        told: impl FnOnce(&mut Self, Result<(), String>, &mut Context<Self>) + 'static,
    ) {
        let have = self.bot_school(id).map_or(0, |s| s.feeds.len());
        let checked = match (have >= feeds::MOST_FEEDS, feeds::address(address)) {
            (true, _) => Err(format!(
                "A bot has {} calendars at most.",
                feeds::MOST_FEEDS
            )),
            (_, Err(why)) => Err(why.to_string()),
            (_, Ok(a)) => Ok(a),
        };
        let address = match checked {
            Ok(a) => a,
            Err(why) => return told(self, Err(why), cx),
        };
        let feed = Feed {
            id: uuid::Uuid::new_v4().to_string(),
            name: match name.trim() {
                "" => "Calendar".into(),
                n => n.chars().take(80).collect(),
            },
            deadlines,
        };
        let (bot, feed_id) = (id.to_string(), feed.id.clone());
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn(async move {
            let got = match fetch(&address).await {
                Ok(text) => tokio::task::spawn_blocking(move || {
                    feeds::save_address(&feed_id, &address)
                        .map(|()| text)
                        .map_err(|_| {
                            format!(
                                "Trek couldn't keep the address in {}.",
                                crate::words::words().your_credential_store
                            )
                        })
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string())),
                Err(why) => Err(why),
            };
            let _ = tx.send(got).await;
        });
        cx.spawn(async move |this, cx| {
            let Ok(got) = rx.recv().await else { return };
            let _ = this.update(cx, |ws, cx| {
                let kept = got.map(|text| {
                    // The bot went while its feed was fetched: nothing is kept of it.
                    if ws.bot(&bot).is_none() {
                        return ws.feed_gone(&feed.id);
                    }
                    ws.feed_read(&feed.id, Ok(text));
                    ws.bot_note(&bot, format!("Given the calendar {}", feed.name), false);
                    ws.bot_set_school(&bot, cx, |s| s.feeds.push(feed));
                });
                told(ws, kept, cx);
            });
        })
        .detach();
    }

    /// Take feed `feed` from bot `id`, its address with it.
    pub fn bot_remove_feed(&mut self, id: &str, feed: &str, cx: &mut Context<Self>) {
        self.bot_set_school(id, cx, |s| s.feeds.retain(|f| f.id != feed));
        self.feed_gone(feed);
    }

    /// Nothing is kept of feed `id`.
    fn feed_gone(&mut self, id: &str) {
        self.ground.read.remove(id);
        let id = id.to_string();
        trek_core::runtime().spawn_blocking(move || feeds::delete_address(&id));
    }

    /// Bot `id` is being removed: its feeds' addresses go with it.
    pub(super) fn ground_drop_bot(&mut self, id: &str) {
        for f in self.bot_school(id).map(|s| s.feeds).unwrap_or_default() {
            self.feed_gone(&f.id);
        }
        self.ground.looked.remove(id);
    }

    /// Why feed `id` couldn't be read last time, for its row.
    pub fn feed_problem(&self, id: &str) -> Option<&str> {
        self.ground.read.get(id)?.problem.as_deref()
    }

    fn feed_read(&mut self, id: &str, got: Result<String, String>) {
        let had = self.ground.read.remove(id).and_then(|r| r.text);
        let (text, problem) = match got {
            Ok(t) => (Some(Arc::from(t)), None),
            Err(why) => (had, Some(why)),
        };
        let at = now_ms();
        (self.ground.read).insert(id.to_string(), Read { at, text, problem });
    }

    /// Have `feeds` read (again, where it's been a while), then `then`.
    pub(super) fn feeds_fresh(
        &mut self,
        feeds: &[Feed],
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let stale: Vec<String> = feeds
            .iter()
            .filter(|f| {
                let read = self.ground.read.get(&f.id);
                read.is_none_or(|r| now_ms() - r.at > FRESH_MS)
            })
            .map(|f| f.id.clone())
            .collect();
        if stale.is_empty() {
            return then(self, cx);
        }
        let (tx, rx) = async_channel::bounded(stale.len());
        for id in stale.clone() {
            let tx = tx.clone();
            trek_core::runtime().spawn(async move {
                let got = fetch_feed(id.clone()).await;
                let _ = tx.send((id, got)).await;
            });
        }
        drop(tx);
        cx.spawn(async move |this, cx| {
            while let Ok((id, got)) = rx.recv().await {
                let _ = this.update(cx, |ws, _| ws.feed_read(&id, got));
            }
            let _ = this.update(cx, |ws, cx| then(ws, cx));
        })
        .detach();
    }

    /// What `feeds` have between `from` and `to`, the soonest first, and what couldn't be read.
    pub(super) fn school_items(
        &self,
        feeds: &[Feed],
        from: i64,
        to: i64,
    ) -> impl Fn() -> (Vec<Item>, Vec<String>) + Send + 'static + use<> {
        let read: Vec<(Feed, Option<Read>)> = feeds
            .iter()
            .map(|f| (f.clone(), self.ground.read.get(&f.id).cloned()))
            .collect();
        move || {
            let (mut items, mut problems) = (vec![], vec![]);
            for (feed, read) in &read {
                let (text, problem) = match read {
                    Some(r) => (r.text.clone(), r.problem.clone()),
                    None => (None, Some("It hasn't been read yet.".to_string())),
                };
                if let Some(why) = problem {
                    let earlier = if text.is_some() {
                        " What's here from it is from earlier."
                    } else {
                        ""
                    };
                    problems.push(format!("“{}” couldn't be read: {why}{earlier}", feed.name));
                }
                if let Some(t) = text {
                    items.extend(feeds::items(feed, &t, from, to));
                }
            }
            items.sort_by(|a, b| (a.start, &a.title).cmp(&(b.start, &b.title)));
            (items, problems)
        }
    }

    /// Answer a bot's look at its school feeds.
    fn school_look(
        &mut self,
        bot: &BotOfThread,
        deadlines: bool,
        from: i64,
        to: i64,
        reply: async_channel::Sender<Reply>,
        cx: &mut Context<Self>,
    ) {
        let feeds = self.bot_school(&bot.id).unwrap_or_default().feeds;
        if feeds.is_empty() {
            let none = "No calendar is set up. The owner adds one in this bot's settings › Access › Calendar feeds.";
            return tell(&reply, Err(none.into()));
        }
        let all = feeds.clone();
        self.feeds_fresh(&feeds, cx, move |ws, _| {
            let read = ws.school_items(&all, from, to);
            trek_core::runtime().spawn_blocking(move || {
                let (mut items, problems) = read();
                items.retain(|i| i.due == deadlines);
                items.truncate(trek_apple::MOST);
                tell(
                    &reply,
                    Ok(ground::school_found(&items, deadlines, &problems)),
                );
            });
        });
    }

    /// Remind the owner of what's due at school, for each bot that was given it (the watch does
    /// this every tick; a bot's are looked at every half an hour).
    pub(super) fn school_tick(&mut self, cx: &mut Context<Self>) {
        let due: Vec<(String, Vec<Feed>)> = self
            .bots
            .bots
            .iter()
            .filter(|b| !self.bot_halted(b))
            .filter_map(|b| {
                let t = b.trek.as_ref()?;
                let s = t.school.as_ref()?;
                let given = (t.access.as_ref()).is_some_and(|a| a.has(Conn::named(ground::SCHOOL)));
                let last = self.ground.looked.get(&b.id);
                let time = last.is_none_or(|at| now_ms() - at > FRESH_MS);
                (given && s.remind && time && !s.feeds.is_empty())
                    .then(|| (b.id.clone(), s.feeds.clone()))
            })
            .collect();
        for (id, feeds) in due {
            self.ground.looked.insert(id.clone(), now_ms());
            let all = feeds.clone();
            self.feeds_fresh(&feeds, cx, move |ws, cx| {
                let now = now_ms() / 1000;
                // A week ahead is the first reminder.
                let read = ws.school_items(&all, now, now + 8 * 86_400);
                let items = cx.background_executor().spawn(async move { read().0 });
                cx.spawn(async move |this, cx| {
                    let items = items.await;
                    let _ = this.update(cx, |ws, cx| ws.school_remind(&id, &items, now, cx));
                })
                .detach();
            });
        }
    }

    fn school_remind(&mut self, id: &str, items: &[Item], now: i64, cx: &mut Context<Self>) {
        let Some(mut said) = self.bot_school(id).map(|s| s.said) else {
            return;
        };
        let before = said.clone();
        let due = feeds::to_remind(items, &mut said, now);
        if said != before {
            self.bot_set_school(id, cx, |s| s.said = said);
        }
        let Some(words) = feeds::reminder_words(&due, now) else {
            return;
        };
        self.bot_note(id, format!("Reminded you: {words}"), false);
        cx.emit(WorkspaceEvent::Attention {
            message: words.into(),
            thread: format!("{ALERT_PREFIX}{id}"),
            button: Some("Open bot".into()),
        });
        cx.notify();
    }
}

/// `bots day <what>`, for captures and live checks: the demo's Wren with the owner's day, all of
/// it made up ([`apple::stand_in`]).
#[cfg(feature = "shots")]
impl Workspace {
    /// - `demo`: Wren given all five, allowed by macOS, with a school calendar. `school`: given
    ///   school alone, with nothing of Apple's (as on Windows and Linux).
    /// - `ask` / `no` / `yes` / `unsigned`: what macOS says of them.
    /// - `text` / `event`: Wren, its thread on screen, asks to send a text, or to change an event
    ///   with someone on it (`approve` and `deny` answer the card).
    /// - `sent <n>`: fails unless `n` texts have gone (nowhere).
    /// - `clear`: nothing of it left.
    pub fn day_demo(&mut self, what: &str, cx: &mut Context<Self>) -> anyhow::Result<()> {
        use trek_apple::stand_in::calendar;
        use trek_apple::{AccountKind, Guest, Permission, Person, Reminder};
        const FEED: &str = "https://school.example.com/calendar.ics";
        let wren = (self.bots.bots.iter())
            .find(|b| b.name == "Wren")
            .map(|b| b.id.clone())
            .ok_or_else(|| anyhow::anyhow!("bots day: run `bots demo` first"))?;
        let mut access = (self.bot(&wren).and_then(|b| b.trek.as_ref()))
            .and_then(|t| t.access.clone())
            .unwrap_or_default();
        let permission = |p| apple::stand_in::with(|s| s.permissions = Permissions::all(p));
        let now = now_ms() / 1000;
        let (verb, rest) = what.split_once(' ').unwrap_or((what, ""));
        match verb {
            "demo" | "school" => {
                let lunch = Event {
                    id: "lunch".into(),
                    calendar_id: "home".into(),
                    calendar: "Home".into(),
                    title: "Lunch".into(),
                    start: now / 3600 * 3600 + 86_400,
                    end: now / 3600 * 3600 + 90_000,
                    location: "Birch Cafe".into(),
                    guests: vec![Guest {
                        name: "Sam Birch".into(),
                        email: "sam@example.com".into(),
                        answer: "accepted".into(),
                        me: false,
                    }],
                    writable: true,
                    ..Event::default()
                };
                let store = apple::stand_in::Store {
                    people: vec![Person {
                        name: "Sam Birch".into(),
                        phones: vec![("mobile".into(), "+1 (555) 010-1234".into())],
                        ..Person::default()
                    }],
                    calendars: vec![calendar("home", "Home", "iCloud", AccountKind::CalDav)],
                    events: vec![lunch],
                    lists: vec![calendar("todo", "To do", "iCloud", AccountKind::CalDav)],
                    reminders: vec![Reminder {
                        id: "milk".into(),
                        list_id: "todo".into(),
                        list: "To do".into(),
                        title: "Milk".into(),
                        ..Reminder::default()
                    }],
                    ..Default::default()
                };
                apple::stand_in::set((verb == "demo").then_some(store));
                let due = chrono::DateTime::from_timestamp(now + 5 * 86_400, 0)
                    .unwrap_or_default()
                    .format("%Y%m%d");
                stand_in_feeds(vec![(
                    FEED.into(),
                    Ok(format!(
                        "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:lab\r\nDTSTART;VALUE=DATE:{due}\r\nSUMMARY:Lab report\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
                    )),
                )]);
                for s in ground::SERVERS {
                    access.set(s, verb == "demo" || s == ground::SCHOOL);
                }
                self.bot_set_access(&wren, access, cx);
                if self.bot_school(&wren).is_some_and(|s| s.feeds.is_empty()) {
                    self.bot_add_feed(&wren, "Chemistry", FEED, true, cx, |_, _, _| {});
                }
                self.open_bots(cx);
                self.select_bot(Some(wren), cx);
                self.apple_check(true, cx);
            }
            "ask" | "no" | "yes" | "unsigned" => {
                apple::stand_in::with(|s| s.unsigned = verb == "unsigned");
                permission(match verb {
                    "ask" => Permission::NotAsked,
                    "no" => Permission::Denied,
                    _ => Permission::Allowed,
                });
                self.apple_check(true, cx);
            }
            "text" | "event" => {
                let thread = (self.bot(&wren).and_then(|b| b.trek.as_ref()))
                    .and_then(|t| t.threads.last().cloned())
                    .ok_or_else(|| anyhow::anyhow!("bots day: Wren has no thread"))?;
                let params = match verb {
                    "text" => {
                        json!({ "server": ground::MESSAGES, "name": "send_text", "arguments": {
                        "to": "+1 555 010 1234", "text": "Running ten minutes late. Order without me?" } })
                    }
                    _ => {
                        let at = apple::stand_in::with(|s| s.events.first().map(|e| e.start));
                        json!({ "server": ground::CALENDAR, "name": "change_event", "arguments": {
                            "event": format!("{}@lunch", at.unwrap_or_default()), "location": "The park" } })
                    }
                };
                self.navigate(super::Route::Thread(thread.clone()), cx);
                // Nobody waits for the answer.
                let (reply, _) = async_channel::bounded(1);
                self.ground_call(
                    Call {
                        thread,
                        method: trek_ipc::remote::CALL.into(),
                        params,
                        reply,
                    },
                    cx,
                );
            }
            "sent" => {
                let n = apple::stand_in::with(|s| s.sent.len());
                anyhow::ensure!(rest.trim() == n.to_string(), "bots day: {n} texts went");
            }
            "clear" => {
                for s in ground::SERVERS {
                    access.set(s, false);
                }
                self.bot_set_access(&wren, access, cx);
                for f in self.bot_school(&wren).unwrap_or_default().feeds {
                    self.bot_remove_feed(&wren, &f.id, cx);
                }
                apple::stand_in::set(None);
                stand_in_feeds(vec![]);
                self.ground = GroundState::default();
                cx.notify();
            }
            other => {
                anyhow::bail!(
                    "bots day {other}: demo|school|ask|no|yes|unsigned|text|event|sent|clear"
                )
            }
        }
        Ok(())
    }
}
