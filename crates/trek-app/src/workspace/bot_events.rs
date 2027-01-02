//! Bots that start work by themselves when something happens (`trek_core::bots::events`,
//! docs/product-digest-and-events.md): the reading, every quarter of an hour, and the start.
//!
//! Everything read here is read by Trek itself through what the bot was already given: Sentry
//! with the digest's own calls, a mailbox's envelopes ([`Workspace::bot_new_mail`]), Apple's
//! Calendar and Reminders, and school feeds. No agent has a part in it until something matched.
//! Whether the bot has it, whether its switch is on and whether it may start are asked before a
//! reading and again once it's back.

use super::Workspace;
use super::bot_access::BotOfThread;
use super::bot_staff::midnight;
use super::bots::By;
use super::ground::{self, Day};
use super::staff_digest::{self, Options, Through};
use gpui_kit::{AsyncApp, Context, Task, WeakEntity};
use std::collections::{HashMap, HashSet};
use trek_core::RunState;
use trek_core::bots::Bot;
use trek_core::bots::access::Conn;
use trek_core::bots::events::{self, Events, On, Piece, Read, Rule, Watch};
use trek_core::ground::feeds::{Feed, Item};
use trek_core::permission_rules::RuleAction;
use trek_core::staff::digest::{Pick, Source};
use trek_core::staff::redact::short;
use trek_core::store::now_ms;
use trek_core::types::HandHolding;
use trek_i18n::{Said, said, t};

/// What the workspace keeps of it while it runs.
#[derive(Default)]
pub struct EventsState {
    /// Bots whose events are being read.
    busy: HashSet<String>,
    /// When each bot's were last read, in ms.
    looked: HashMap<String, i64>,
    /// The Sentry projects each bot can be pointed at, as last listed.
    projects: HashMap<String, Options>,
    /// Which listing of them counts, of all there were: a later one, or a change of what the bot
    /// was given, ends the one before.
    listing: HashMap<String, u64>,
    listed: u64,
    /// The day each bot's work was last stopped at a limit: the owner
    /// may go on with it after that.
    stopped: HashMap<String, String>,
    /// When each bot's work last couldn't start, in ms, and why, as its page says it.
    failed: HashMap<String, (i64, Said)>,
}

/// One kind to read, and how it was set when the reading began.
struct Ask {
    on: On,
    watch: Watch,
}

type Got = (On, Watch, Result<Read, Said>);

impl Workspace {
    /// What bot `id` watches for.
    pub fn bot_events(&self, id: &str) -> Events {
        (self.bot(id))
            .and_then(|b| b.trek.as_ref()?.events.clone())
            .unwrap_or_default()
    }

    /// The owner's Sentry connections bot `id` was given.
    fn events_sentry(&self, id: &str) -> Vec<String> {
        let given = (self.bot(id)).and_then(|b| b.trek.as_ref()?.access.clone());
        let Some(access) = given else { return vec![] };
        (self.digest_connections(Source::Sentry).into_iter())
            .filter(|c| access.has(self.conn(c)))
            .collect()
    }

    /// Which of Apple's calendars and reminders bot `id` was given, where this computer has them.
    fn events_apple(&self, id: &str) -> (bool, bool) {
        let unsigned = matches!(
            self.ground.permissions,
            Some(Err(trek_apple::Failure::NotTrek))
        );
        if !crate::apple::available() || unsigned {
            return (false, false);
        }
        let given = (self.bot(id)).and_then(|b| b.trek.as_ref()?.access.as_ref());
        let has = |s| given.is_some_and(|a| a.has(Conn::named(s)));
        (
            has(trek_core::ground::CALENDAR),
            has(trek_core::ground::REMINDERS),
        )
    }

    /// The school feeds bot `id` reads.
    fn events_feeds(&self, id: &str) -> Vec<Feed> {
        let given = (self.bot(id)).and_then(|b| b.trek.as_ref()?.access.as_ref());
        match given.is_some_and(|a| a.has(Conn::named(trek_core::ground::SCHOOL))) {
            true => self.bot_school(id).unwrap_or_default().feeds,
            false => vec![],
        }
    }

    /// What bot `id` can be started by: what it was given what's read for. Nothing for the
    /// staff's lead, which hands work out rather than doing it.
    pub fn bot_events_offered(&self, id: &str) -> Vec<On> {
        if self.bot(id).is_none_or(|b| b.trek.is_none()) || self.staff().lead.as_deref() == Some(id)
        {
            return vec![];
        }
        let (calendar, reminders) = self.events_apple(id);
        let school = !self.events_feeds(id).is_empty();
        On::ALL
            .into_iter()
            .filter(|on| match on {
                On::Error => !self.events_sentry(id).is_empty(),
                On::Email => !self.bot_mailboxes(id).is_empty(),
                On::Deadline => calendar || reminders || school,
                On::Clash => calendar || school,
            })
            .collect()
    }

    /// Whether bot `id` still has what `watch` reads: the project's connection, the mailbox.
    fn event_has(&self, id: &str, on: On, watch: &Watch) -> bool {
        self.bot_events_offered(id).contains(&on)
            && match (on, &watch.pick, &watch.mailbox) {
                (On::Error, Some(p), _) => self.events_sentry(id).contains(&p.connection),
                (On::Email, _, Some(m)) => {
                    self.bot_mailboxes(id).contains(m)
                        && (self.mailbox_account(m)).eq_ignore_ascii_case(&watch.account)
                }
                _ => true,
            }
    }

    /// Whether bot `id` still watches for `on` as it did when `was` was asked for, has what that
    /// reads, and isn't paused or at a limit. Other reading came first, which may have taken a while.
    fn event_still(&self, id: &str, on: On, was: &Watch) -> bool {
        let now = self.bot_events(id).watch(on);
        now.same(was)
            && self.event_has(id, on, &now)
            && self.bot(id).is_some_and(|b| !self.bot_halted(b))
            && self.events_held(id).is_none()
    }

    /// Who connection `mailbox` is signed in as; empty where its sign-in doesn't say.
    fn mailbox_account(&self, mailbox: &str) -> String {
        (self.settings.tools.mcp_servers.iter())
            .find(|s| s.name == mailbox)
            .map(|s| s.signed_in_as.trim().to_string())
            .unwrap_or_default()
    }

    /// Turn off every watch on a mailbox that `lost` (its connection's name, whose it was) says
    /// isn't the one the owner picked.
    fn events_lose_mailbox(&mut self, lost: impl Fn(&str, &str) -> bool) {
        let (mut off, mut changed) = (vec![], false);
        for b in self.bots.bots.iter_mut() {
            let events = b.trek.as_mut().and_then(|t| t.events.as_mut());
            let watch = events.and_then(|e| e.watches.get_mut(&On::Email));
            let Some(w) = watch else { continue };
            if (w.mailbox.as_deref()).is_some_and(|m| lost(m, &w.account)) {
                // One that was off just has none picked any more.
                let on = w.on;
                w.lose_mailbox();
                changed = true;
                match on {
                    true => off.push(b.id.clone()),
                    false => w.failed = None,
                }
            }
        }
        if !changed {
            return;
        }
        self.bots_save();
        for id in off {
            self.bot_note(&id, said!("bot-log-inbox-gone"), false);
        }
    }

    /// Someone signed in to connection `mailbox`, `who` where the sign-in says. Another account,
    /// or one Trek can't tell is the same, is another mailbox.
    pub(super) fn events_signed_in(&mut self, mailbox: &str, who: &str) {
        let who = who.trim();
        self.events_lose_mailbox(|m, was| {
            m == mailbox && (who.is_empty() || !who.eq_ignore_ascii_case(was))
        });
    }

    /// Connection `mailbox` was removed or renamed: the next one given its name is another.
    pub(super) fn events_forget_mailbox(&mut self, mailbox: &str) {
        self.events_lose_mailbox(|m, _| m == mailbox);
    }

    /// Which of the owner's calendars bot `id`'s `on` is read from now, as a watch keeps it.
    fn event_sources(&self, id: &str, on: On) -> Vec<String> {
        if !matches!(on, On::Deadline | On::Clash) {
            return vec![];
        }
        let (calendar, reminders) = self.events_apple(id);
        let apple = [
            (calendar, "calendar"),
            (reminders && on == On::Deadline, "reminders"),
        ];
        (apple.into_iter().filter(|(has, _)| *has))
            .map(|(_, name)| name.to_string())
            .chain((self.events_feeds(id).into_iter()).map(|f| format!("feed {}", f.id)))
            .collect()
    }

    /// Whether bot `b` is on the watch for anything.
    pub(super) fn bot_watches(&self, b: &Bot) -> bool {
        (b.trek.as_ref().and_then(|t| t.events.as_ref()))
            .is_some_and(|e| e.watches.values().any(|w| w.on))
    }

    /// Whether what bot `b` spends counts here: it's on the watch, or used something today in a
    /// thread an event started, whatever was turned off since.
    pub(super) fn events_spend(&self, b: &Bot) -> bool {
        if self.bot_watches(b) {
            return true;
        }
        let events = b.trek.as_ref().and_then(|t| t.events.as_ref());
        let Some(threads) = events.map(|e| &e.threads).filter(|t| !t.is_empty()) else {
            return false;
        };
        let working = |t: &String| {
            self.thread(t)
                .is_some_and(|t| t.run_state == RunState::Working)
        };
        let today = midnight();
        threads.iter().any(working)
            || (self.store.usage_of(threads).unwrap_or_default().iter()).any(|r| r.at >= today)
    }

    /// Bot `id` used something: what an event started for it is stopped when a day's limit is
    /// reached. The owner may go on with it.
    pub(super) fn events_hold_to_limits(&mut self, id: &str, cx: &mut Context<Self>) {
        let counts = |b| self.staff().has(id) || self.events_spend(b);
        if !self.bot(id).is_some_and(counts) {
            return;
        }
        self.staff_count_spend();
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        // At everyone's limit the others stop too. The staff stops its own at its limits.
        let over: Vec<(String, Said)> = (self.bots.bots.iter())
            .filter(|b| {
                let events = b.trek.as_ref().and_then(|t| t.events.as_ref());
                events.is_some_and(|e| !e.threads.is_empty())
            })
            .filter(|b| self.bots.events.stopped.get(&b.id) != Some(&today))
            .filter(|b| self.staff_halted(&b.id).is_none())
            .filter_map(|b| Some((b.id.clone(), self.events_halted(&b.id)?)))
            .collect();
        for (id, why) in over {
            self.bots.events.stopped.insert(id.clone(), today.clone());
            if self.events_stop(&id, cx) {
                self.bot_note(&id, said!("bot-log-events-stopped", why = why), false);
            }
        }
    }

    /// Stop the turns under way in the threads events started for bot `id`. Whether any was.
    fn events_stop(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let going: Vec<String> = (self.bot_events(id).threads.into_iter())
            .filter(|t| {
                self.thread(t).is_some_and(|t| {
                    matches!(t.run_state, RunState::Working | RunState::NeedsYou)
                        || t.paused.is_some()
                })
            })
            .collect();
        for t in &going {
            self.staff_interrupt(t, cx);
        }
        !going.is_empty()
    }

    /// The staff is paused: what events started for bots that aren't on it stops too.
    pub(super) fn events_stop_apart(&mut self, cx: &mut Context<Self>) {
        let apart: Vec<String> = (self.bots.bots.iter())
            .filter(|b| b.trek.is_some() && !self.staff().has(&b.id))
            .map(|b| b.id.clone())
            .collect();
        for id in apart {
            self.events_stop(&id, cx);
        }
    }

    /// `fork` was forked from `thread`: with an event's words in it, it's the same bot's, and held
    /// as the thread is.
    /// Where that can't be written down, it isn't.
    pub(super) fn events_forked(&mut self, thread: &str, fork: &str) -> std::io::Result<()> {
        let of = (self.bots.bots.iter()).position(|b| {
            (b.trek.as_ref().and_then(|t| t.events.as_ref()))
                .is_some_and(|e| e.threads.iter().any(|t| t == thread))
        });
        let Some(at) = of else {
            return Ok(());
        };
        let before = self.bots.bots[at].clone();
        if let Some(t) = self.bots.bots[at].trek.as_mut() {
            t.threads.push(fork.into());
            t.events.get_or_insert_default().threads.push(fork.into());
        }
        let saved = self.bots_saved();
        if saved.is_err() {
            self.bots.bots[at] = before;
        }
        saved
    }

    /// Where bot `id`'s events are read from for `on`, as its page says it.
    pub fn event_places(&self, id: &str, on: On) -> Vec<String> {
        let (calendar, reminders) = self.events_apple(id);
        let mut out = vec![];
        if !self.events_feeds(id).is_empty() {
            out.push(t!("bot-event-school-calendars"));
        }
        if calendar {
            out.push(t!("bot-event-apple-calendar"));
        }
        if reminders && on == On::Deadline {
            out.push(t!("bot-tool-reminders"));
        }
        out
    }

    /// `thread` was started by an event: what others wrote is in it.
    pub(super) fn event_thread(&self, thread: &str) -> bool {
        (self.bots.bots.iter())
            .filter_map(|b| b.trek.as_ref()?.events.as_ref())
            .any(|e| e.threads.iter().any(|t| t == thread))
    }

    /// Hold `bot` in a thread an event started: asked about every edit and command, with no rule
    /// of its own that lets something through. It has no more connections than it was given.
    pub(super) fn events_access(&self, thread: &str, bot: &mut BotOfThread) {
        if !self.event_thread(thread) {
            return;
        }
        bot.access.level = HandHolding::Supervised;
        bot.access.rules.retain(|r| r.action != RuleAction::Allow);
        bot.asks_all = true;
    }

    /// Something an event started for bot `id` is still going, or waits for the owner: any of
    /// it, as the last of its threads may be a fork.
    pub fn events_at_work(&self, id: &str) -> bool {
        (self.bot_events(id).threads.iter())
            .filter_map(|t| self.thread(t))
            .any(|t| {
                t.archived_at.is_none()
                    && matches!(t.run_state, RunState::Working | RunState::NeedsYou)
            })
    }

    /// Whether an event may start bot `id` at `now`. One that couldn't start uses up none of the
    /// day's, and is tried again in an hour.
    fn events_may(&self, id: &str, events: &Events, now: i64) -> bool {
        let failed = self.bots.events.failed.get(id);
        events.may_start(now)
            && !self.events_at_work(id)
            && failed.is_none_or(|(at, _)| now.abs_diff(*at) >= events::APART_MS as u64)
    }

    /// Bot `id` was given something, or had something taken away: what it hasn't got any more
    /// rests at once, also where it's given again before the next look.
    pub(super) fn events_access_changed(&mut self, id: &str) {
        self.events_rest(id);
        // There may be other projects to choose from now.
        self.bots.events.projects.remove(id);
        self.bots.events.listing.remove(id);
    }

    /// The settings changed, a connection's switch maybe: what a bot can't read for now rests at
    /// once, also where it's back before the next look.
    pub(super) fn events_settings_changed(&mut self) {
        let watching: Vec<String> = (self.bots.bots.iter())
            .filter(|b| self.bot_watches(b))
            .map(|b| b.id.clone())
            .collect();
        let mut changed = false;
        for id in watching {
            changed |= self.events_rest(&id);
        }
        if changed {
            self.bots_save();
        }
    }

    /// What bot `id` watches and hasn't got now rests. Whether anything changed.
    fn events_rest(&mut self, id: &str) -> bool {
        let gone: Vec<On> = (self.bot_events(id).watches.iter())
            .filter(|(on, w)| {
                !self.event_has(id, **on, w) || w.sources != self.event_sources(id, **on)
            })
            .map(|(on, _)| *on)
            .collect();
        let mut changed = false;
        for on in gone {
            let events = self
                .bot_mut(id)
                .and_then(|b| b.trek.as_mut()?.events.as_mut());
            if let Some(w) = events.and_then(|e| e.watches.get_mut(&on)) {
                changed |= w.rest();
            }
        }
        changed
    }

    // ---------- the owner's settings ----------

    fn events_mut(&mut self, id: &str) -> Option<&mut Events> {
        let t = self.bot_mut(id)?.trek.as_mut()?;
        Some(t.events.get_or_insert_default())
    }

    /// Change what bot `id` watches for with `f`. Anything that changes what's read starts it
    /// afresh, and it's read at once, so what's there already is known to be old. Other names for
    /// the same inbox don't ([`Watch::renamed`]).
    fn event_set(&mut self, id: &str, on: On, cx: &mut Context<Self>, f: impl FnOnce(&mut Watch)) {
        let Some(events) = self.events_mut(id) else {
            return;
        };
        let w = events.watches.entry(on).or_default();
        let before = w.clone();
        f(w);
        if *w == before {
            return;
        }
        let anew = !w.same(&before);
        if anew {
            if w.renamed(&before, on) {
                // What came since the last look, not in the day before it, which an old name was
                // looked for in already and a new one mustn't be.
                w.from = w.looked.unwrap_or(w.from).max(w.from);
            } else {
                w.afresh(now_ms());
            }
        }
        self.bots_save();
        if anew {
            self.bots.events.looked.remove(id);
            self.events_look(id, now_ms(), cx);
        }
        cx.notify();
    }

    /// Turn `on` on or off for bot `id`.
    pub fn bot_event_switch(&mut self, id: &str, on: On, to: bool, cx: &mut Context<Self>) {
        if self.bot_events(id).watch(on).on == to
            || (to && !self.bot_events_offered(id).contains(&on))
            || (to && self.schedule_holds(id, cx))
        {
            return;
        }
        // The only one there is; its name is on the page.
        let only = match (on, &self.bot_mailboxes(id)[..]) {
            (On::Email, [one]) => Some(one.clone()),
            _ => None,
        };
        let picked = self.bot_events(id).watch(on).mailbox.or(only);
        // Turned on, it's for whoever it's signed in as now.
        let account = picked.as_deref().map(|m| self.mailbox_account(m));
        self.event_set(id, on, cx, |w| {
            w.on = to;
            if to && let Some(account) = account {
                (w.mailbox, w.account) = (picked, account);
            }
        });
        let what = match (on, to) {
            (On::Error, true) => said!("bot-log-event-error-on"),
            (On::Error, false) => said!("bot-log-event-error-off"),
            (On::Email, true) => said!("bot-log-event-email-on"),
            (On::Email, false) => said!("bot-log-event-email-off"),
            (On::Deadline, true) => said!("bot-log-event-deadline-on"),
            (On::Deadline, false) => said!("bot-log-event-deadline-off"),
            (On::Clash, true) => said!("bot-log-event-clash-on"),
            (On::Clash, false) => said!("bot-log-event-clash-off"),
        };
        self.bot_note(id, what, false);
        if to && on == On::Error && self.bot_events(id).watch(on).pick.is_none() {
            self.bot_events_list(id, cx);
        }
    }

    /// What the owner wants done when `on` happens, in their words.
    pub fn bot_event_ask(&mut self, id: &str, on: On, ask: &str, cx: &mut Context<Self>) {
        let ask: String = ask.trim().chars().take(events::LONGEST_ASK).collect();
        // What it does unasked is no one's own words.
        self.event_set(id, on, cx, |w| {
            w.ask = match ask == w.usual(on) {
                true => String::new(),
                false => ask,
            }
        });
    }

    /// The rules for which emails count that bot `id` is offered. A recruiter's is there with the
    /// Career template, and where it's in use already.
    pub fn bot_event_rules(&self, id: &str) -> Vec<Rule> {
        let career = (self.bot(id))
            .and_then(|b| b.trek.as_ref())
            .is_some_and(|t| t.has_career());
        let now = self.bot_events(id).watch(On::Email).rule;
        (Rule::ALL.into_iter())
            .filter(|r| *r != Rule::Recruiter || career || now == Rule::Recruiter)
            .collect()
    }

    pub fn bot_event_rule(&mut self, id: &str, rule: Rule, cx: &mut Context<Self>) {
        if self.bot_event_rules(id).contains(&rule) {
            self.event_set(id, On::Email, cx, |w| w.rule = rule);
        }
    }

    /// Whose emails count, and what they're about, as the owner typed them.
    pub fn bot_event_names(&mut self, id: &str, people: &str, about: &str, cx: &mut Context<Self>) {
        let (people, about) = (events::names(people), events::names(about));
        self.event_set(id, On::Email, cx, |w| (w.people, w.about) = (people, about));
    }

    /// A new bot starts on emails from `people` or about `about`, once either is named.
    pub fn bot_starts_on_mail(
        &mut self,
        id: &str,
        people: &str,
        about: &str,
        cx: &mut Context<Self>,
    ) {
        self.bot_event_names(id, people, about, cx);
        if !self.bot_events(id).watch(On::Email).unnamed() {
            self.bot_event_switch(id, On::Email, true, cx);
        }
    }

    /// How often is too often, for an error.
    pub fn bot_event_over(&mut self, id: &str, over: u32, cx: &mut Context<Self>) {
        self.event_set(id, On::Error, cx, |w| w.over = Some(over.max(1)));
    }

    pub fn bot_event_pick(&mut self, id: &str, pick: Pick, cx: &mut Context<Self>) {
        if self.events_sentry(id).contains(&pick.connection) {
            self.event_set(id, On::Error, cx, |w| w.pick = Some(pick));
        }
    }

    pub fn bot_event_mailbox(&mut self, id: &str, mailbox: &str, cx: &mut Context<Self>) {
        if self.bot_mailboxes(id).iter().any(|m| m == mailbox) {
            let account = self.mailbox_account(mailbox);
            self.event_set(id, On::Email, cx, |w| {
                (w.mailbox, w.account) = (Some(mailbox.into()), account);
            });
        }
    }

    /// How many times a day, at most, events start bot `id`.
    pub fn bot_events_most(&mut self, id: &str, most: u8, cx: &mut Context<Self>) {
        let Some(e) = self.events_mut(id) else {
            return;
        };
        e.most = most.max(1);
        self.bots_save();
        cx.notify();
    }

    /// The Sentry projects bot `id` can be pointed at, as last listed.
    pub fn bot_events_projects(&self, id: &str) -> Option<&Options> {
        self.bots.events.projects.get(id)
    }

    /// List them, and pick the one when there's only one.
    pub fn bot_events_list(&mut self, id: &str, cx: &mut Context<Self>) {
        let through: Vec<(String, Result<Through, Said>)> = (self.events_sentry(id).into_iter())
            .map(|c| (c.clone(), self.digest_through(Source::Sentry, &c)))
            .collect();
        let id = id.to_string();
        (self.bots.events.projects).insert(id.clone(), Options::Listing);
        self.bots.events.listed += 1;
        let this_one = self.bots.events.listed;
        self.bots.events.listing.insert(id.clone(), this_one);
        let listing = trek_core::runtime().spawn(staff_digest::list(Source::Sentry, through));
        cx.spawn(async move |this, cx| {
            let listed = listing.await.unwrap_or_else(|e| Err(e.to_string().into()));
            let _ = this.update(cx, |ws, cx| {
                if ws.bots.events.listing.get(&id) != Some(&this_one) {
                    return;
                }
                let options = match listed {
                    Ok(picks) => {
                        let none = ws.bot_events(&id).watch(On::Error).pick.is_none();
                        if let ([one], true) = (&picks[..], none) {
                            ws.bot_event_pick(&id, one.clone(), cx);
                        }
                        Options::Listed(picks)
                    }
                    Err(why) => Options::Failed(why),
                };
                ws.bots.events.projects.insert(id, options);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Whether something is being read or listed for events, for tests.
    #[doc(hidden)]
    pub fn events_reading(&self) -> bool {
        let e = &self.bots.events;
        !e.busy.is_empty() || (e.projects.values()).any(|p| matches!(p, Options::Listing))
    }

    /// Nothing is kept of bot `id`, which is being removed.
    pub(super) fn events_drop_bot(&mut self, id: &str) {
        self.bots.events.looked.remove(id);
        self.bots.events.projects.remove(id);
        self.bots.events.listing.remove(id);
        self.bots.events.stopped.remove(id);
        self.bots.events.failed.remove(id);
    }

    // ---------- the watch ----------

    /// Look for what bots are to start on (the watch does this every tick).
    #[doc(hidden)]
    pub fn events_tick(&mut self, now: i64, cx: &mut Context<Self>) {
        if self.events_not_here() {
            return;
        }
        // Signed in as someone else since, however that came about. One that's signed out says
        // nobody: it rests, and goes on when the same account is back.
        let accounts: HashMap<String, String> = (self.settings.tools.mcp_servers.iter())
            .map(|s| (s.name.clone(), s.signed_in_as.trim().to_string()))
            .collect();
        self.events_lose_mailbox(|m, was| {
            (accounts.get(m)).is_some_and(|a| !a.is_empty() && !a.eq_ignore_ascii_case(was))
        });
        let watching: Vec<String> = (self.bots.bots.iter())
            .filter(|b| self.bot_watches(b))
            .map(|b| b.id.clone())
            .collect();
        for id in watching {
            self.events_look(&id, now, cx);
        }
    }

    /// Nothing is looked for in a second Trek on the same folder, nor before what the bots may do
    /// has been held to Trek's own list.
    fn events_not_here(&self) -> bool {
        self.second_here() || self.seal_pending()
    }

    /// Read what bot `id` watches, if it's time and it may start something.
    fn events_look(&mut self, id: &str, now: i64, cx: &mut Context<Self>) {
        // A switch changed here looks at once, without the watch.
        if self.events_not_here() || self.bots.events.busy.contains(id) {
            return;
        }
        let events = self.bot_events(id);
        // What the bot hasn't got any more rests; with it again, what's there by then is old.
        // So is what's in a calendar or a list it was given since.
        let has: HashMap<On, Vec<String>> = (events.watches.iter())
            .filter(|(on, w)| w.on && self.event_has(id, **on, w))
            .map(|(on, _)| (*on, self.event_sources(id, *on)))
            .collect();
        let mut changed = false;
        for (on, w) in self.events_mut(id).into_iter().flat_map(|e| &mut e.watches) {
            match has.get(on) {
                None => changed |= w.rest(),
                Some(sources) if w.from == 0 || w.sources != *sources => {
                    w.sources = sources.clone();
                    w.afresh(now);
                    changed = true;
                }
                Some(_) => {}
            }
        }
        if changed {
            self.bots_save();
        }
        let Some(bot) = self.bot(id).filter(|b| !self.bot_halted(b)) else {
            return;
        };
        let id = bot.id.clone();
        // A clock set back doesn't put it off.
        let last = self.bots.events.looked.get(&id);
        if last.is_some_and(|at| now.abs_diff(*at) < events::EVERY_MS as u64) {
            return;
        }
        let events = self.bot_events(&id);
        // While it may not start anything, only what's new to it is looked at, to know what's old.
        let may = self.events_may(&id, &events, now);
        let asks: Vec<Ask> = (On::ALL.into_iter())
            .filter(|on| has.contains_key(on))
            .map(|on| Ask {
                on,
                watch: events.watch(on),
            })
            .filter(|a| a.watch.ready(a.on))
            .filter(|a| may || (a.watch.looked.is_none() && a.on != On::Email))
            .collect();
        if asks.is_empty() {
            return;
        }
        self.staff_count_spend();
        if self.events_held(&id).is_some() {
            return;
        }
        self.bots.events.looked.insert(id.clone(), now);
        self.bots.events.busy.insert(id.clone());
        let began = std::time::Instant::now();
        cx.spawn(async move |this, cx| {
            let got = read(&this, &id, asks, now, cx).await;
            let _ = this.update(cx, |ws, cx| {
                ws.bots.events.busy.remove(&id);
                let at = now + began.elapsed().as_millis() as i64;
                ws.events_read(&id, got, now, at, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// What bot `id` watches was read from `now` on, which took until `at`: what's new starts one
    /// piece of work.
    fn events_read(&mut self, id: &str, got: Vec<Got>, now: i64, at: i64, cx: &mut Context<Self>) {
        // Paused, or at its limit, meanwhile: nothing counts as seen.
        self.staff_count_spend();
        if self.bot(id).is_none_or(|b| self.bot_halted(b)) || self.events_held(id).is_some() {
            self.bots.events.looked.remove(id);
            return;
        }
        let events = self.bot_events(id);
        let before = events.clone();
        let mut missed = false;
        let may = self.events_may(id, &events, at);
        // Nothing Trek holds in secret is in it, whoever wrote it.
        let known = trek_core::session_secrets::known();
        let mut pieces = vec![];
        for (on, was, read) in got {
            let w = events.watch(on);
            let learning = w.looked.is_none() && on != On::Email;
            // Turned off, set anew or taken from the bot while it was read.
            if !w.same(&was)
                || matches!(&read, Err(why) if why == CHANGED)
                || !w.ready(on)
                || !self.event_has(id, on, &w)
                || w.sources != self.event_sources(id, on)
            {
                self.bots.events.looked.remove(id);
                continue;
            }
            if !may && !learning {
                continue;
            }
            let Some(w) = self.events_mut(id).and_then(|e| e.watches.get_mut(&on)) else {
                continue;
            };
            let read = match read {
                Ok(r) => r,
                Err(why) => {
                    w.failed = Some(why.rewritten(|w| short(w, 200)));
                    continue;
                }
            };
            // The newest of a mailbox's were read; how many more there were, nobody knows.
            missed |= read.full && on == On::Email;
            let more = read.full && on != On::Email;
            let mut new = w.take(on, read, now);
            for f in &mut new {
                f.line = trek_core::session_secrets::scrub(&f.line, &known).into_owned();
            }
            if !new.is_empty() {
                let watch = w.clone();
                pieces.push(Piece {
                    on,
                    watch,
                    new,
                    more,
                });
            }
        }
        if missed {
            self.bot_note(id, said!("bot-log-mail-missed"), false);
        }
        if pieces.is_empty() {
            return self.bots_save();
        }
        let gist = events::gist(&pieces);
        if let Some(e) = self.events_mut(id) {
            e.began(gist.clone(), at);
        }
        // What isn't on disk would start again after a restart.
        let started = match self.bots_saved() {
            Ok(()) => {
                let ask = events::ask(&pieces);
                // It says itself why it couldn't.
                self.bot_start_thread_briefed(id, &ask, vec![], By::Event, "", cx)
            }
            Err(e) => {
                let why = said!(
                    "bot-event-not-saved",
                    what = gist.clone(),
                    why = e.to_string()
                );
                self.bot_failed(id, why, cx);
                None
            }
        };
        if started.is_none() {
            // What happened isn't used up, nor one of the day's.
            if let Some(e) = self.events_mut(id) {
                for p in pieces {
                    e.watches.insert(p.on, before.watch(p.on));
                }
                (e.started, e.last) = (before.started, before.last);
            }
            let why = self.bots.errors.get(id).cloned().unwrap_or_default();
            self.bots.events.failed.insert(id.into(), (at, why));
            return self.bots_save();
        }
        // A limit stops this one too.
        self.bots.events.stopped.remove(id);
        if let Some((_, why)) = self.bots.events.failed.remove(id)
            && self.bots.errors.get(id) == Some(&why)
        {
            self.bots.errors.remove(id);
        }
        self.bot_note(id, said!("bot-log-started-itself", what = gist), false);
    }
}

/// Something wasn't read after all: it was changed, or the bot stopped, since it was asked for.
const CHANGED: &str = "It was changed meanwhile.";

/// Read each of `asks` for bot `id`, off the main thread.
async fn read(
    this: &WeakEntity<Workspace>,
    id: &str,
    asks: Vec<Ask>,
    now: i64,
    cx: &mut AsyncApp,
) -> Vec<Got> {
    let gone = || Said::from("Trek is closing.");
    // The calendar is read once for both.
    let due = asks.iter().any(|a| a.on == On::Deadline);
    let day = match due || asks.iter().any(|a| a.on == On::Clash) {
        true => read_day(this, id, due, now / 1000, cx).await,
        false => Err(gone()),
    };
    let mut out = vec![];
    for Ask { on, watch } in asks {
        let got = match on {
            On::Error => {
                let started = this.update(cx, |ws, _| {
                    let pick = watch.pick.clone().unwrap_or_default();
                    let through = match ws.event_still(id, on, &watch) {
                        true => ws.digest_through(Source::Sentry, &pick.connection),
                        false => Err(CHANGED.into()),
                    };
                    let people = ws.device_names();
                    let over = watch.over();
                    trek_core::runtime()
                        .spawn(staff_digest::errors_over(through, pick, over, people))
                });
                match started {
                    Ok(reading) => reading.await.unwrap_or_else(|e| Err(e.to_string().into())),
                    Err(_) => Err(gone()),
                }
            }
            On::Email => {
                let mailbox = watch.mailbox.clone().unwrap_or_default();
                let since = watch.since(now);
                let asked = this.update(cx, |ws, cx| match ws.event_still(id, on, &watch) {
                    true => ws.bot_new_mail(id, &mailbox, since, cx),
                    false => Task::ready(Err(CHANGED.into())),
                });
                match asked {
                    Ok(task) => task.await.map(|new| Read {
                        full: new.more,
                        ..events::letters(&new.letters, &watch)
                    }),
                    Err(_) => Err(gone()),
                }
            }
            On::Deadline => (day.as_ref().map_err(Said::clone)).and_then(|(school, d)| {
                let reminders = d.reminders.as_ref().map_err(Said::clone)?;
                let all = [&d.going[..], &d.followed[..]].concat();
                let to = d.going_to.min(d.followed_to).min(d.reminders_to);
                let mut read = events::deadlines(school, reminders, &all, now / 1000);
                read.full |= to <= now / 1000 + events::NEAR;
                Ok(read)
            }),
            On::Clash => (day.as_ref().map_err(Said::clone)).map(|(school, d)| {
                let mut read = events::clashes(school, &d.going, now / 1000);
                read.full |= d.going_to <= now / 1000 + events::AHEAD;
                read
            }),
        };
        out.push((on, watch, got));
    }
    out
}

/// The owner's next days, as far as bot `id` was given them, with what only counts for what's
/// `due` where that's asked. A part that can't be read fails all that needs it: what's in it
/// would look new once it can.
async fn read_day(
    this: &WeakEntity<Workspace>,
    id: &str,
    due: bool,
    now: i64,
    cx: &mut AsyncApp,
) -> Result<(Vec<Item>, Day), Said> {
    let gone = |_| Said::from("Trek is closing.");
    let (tx, rx) = async_channel::bounded(1);
    let (calendar, reminders) = this
        .update(cx, |ws, cx| {
            let feeds = ws.events_feeds(id);
            let all = feeds.clone();
            ws.feeds_fresh(&feeds, cx, move |ws, _| {
                let _ = tx.try_send(ws.school_items(&all, now, now + events::AHEAD));
            });
            ws.events_apple(id)
        })
        .map_err(gone)?;
    let school = rx.recv().await.map_err(|e| Said::from(e.to_string()))?;
    let read = trek_core::runtime().spawn_blocking(move || {
        let (items, problems) = school();
        if let Some(why) = problems.into_iter().next() {
            return Err(why);
        }
        let day = ground::day(calendar, due, due && reminders, now, now + events::AHEAD)?;
        Ok((items, day))
    });
    read.await.unwrap_or_else(|e| Err(e.to_string().into()))
}

/// `bots events <what>`, for captures and live checks: the demo's Wren with things to watch for,
/// all of them made up.
#[cfg(feature = "shots")]
impl Workspace {
    /// - `demo`: Wren given Sentry, a mailbox and the owner's day, none of it real, starting on
    ///   errors and on emails from one person or about one thing.
    /// - `happen`: an error passes the number and that person writes; Trek looks.
    /// - `started <n>`: fails unless `n` threads were started by events.
    /// - `clear`: nothing of it left.
    pub fn events_demo(&mut self, what: &str, cx: &mut Context<Self>) -> anyhow::Result<()> {
        use std::sync::Arc;
        use trek_core::bots::access;
        let wren = (self.bots.bots.iter())
            .find(|b| b.name == "Wren")
            .map(|b| b.id.clone())
            .ok_or_else(|| anyhow::anyhow!("bots events: run `bots demo` first"))?;
        let mut given = (self.bot(&wren).and_then(|b| b.trek.as_ref()))
            .and_then(|t| t.access.clone())
            .unwrap_or_default();
        let (verb, rest) = what.split_once(' ').unwrap_or((what, ""));
        match verb {
            "demo" => {
                self.day_demo("demo", cx)?;
                demo_happens(false);
                self.digest_stand_in(Arc::new(|_, tool, _| demo_sentry(tool)), cx);
                super::desk::stand_in_mail(Some(Arc::new(|_, _| Ok(demo_mail()))));
                if !self
                    .settings
                    .tools
                    .mcp_servers
                    .iter()
                    .any(|s| s.name == DEMO_MAIL)
                {
                    let mut server = trek_core::settings::McpServerConfig::http(
                        DEMO_MAIL,
                        "https://gmailmcp.googleapis.com/mcp/v1",
                        vec![],
                    );
                    server.signed_in = true;
                    server.signed_in_as = "robin.vale@example.com".into();
                    self.settings.tools.mcp_servers.push(server);
                    self.save_settings(cx);
                }
                for s in [Source::Sentry.name(), DEMO_MAIL]
                    .into_iter()
                    .chain(trek_core::ground::SERVERS)
                {
                    given.set(s, true);
                }
                given.level = access::Access::safe().level;
                self.bot_set_access(&wren, given, cx);
                if let Some(t) = self.bot_mut(&wren).and_then(|b| b.trek.as_mut()) {
                    t.events = None;
                }
                self.bot_event_switch(&wren, On::Error, true, cx);
                self.bot_event_switch(&wren, On::Email, true, cx);
                self.bot_event_names(&wren, "Maya Orr", "meetup", cx);
                self.open_bots(cx);
                self.select_bot(Some(wren), cx);
            }
            "happen" => {
                demo_happens(true);
                // A look that's under way may have read from before it happened, and another isn't
                // begun beside it: this one waits for its end.
                cx.spawn(async move |this, cx| {
                    let look = |ws: &mut Self, cx: &mut Context<Self>| {
                        let free = !ws.bots.events.busy.contains(&wren);
                        if free {
                            ws.bots.events.looked.remove(&wren);
                            ws.events_look(&wren, now_ms(), cx);
                        }
                        free
                    };
                    while !this.update(cx, look).unwrap_or(true) {
                        (cx.background_executor())
                            .timer(std::time::Duration::from_millis(100))
                            .await;
                    }
                })
                .detach();
            }
            "started" => {
                let n = self.bot_events(&wren).threads.len();
                anyhow::ensure!(rest.trim() == n.to_string(), "bots events: {n} started");
            }
            "clear" => {
                self.day_demo("clear", cx)?;
                for s in [Source::Sentry.name(), DEMO_MAIL] {
                    given.set(s, false);
                }
                for s in trek_core::ground::SERVERS {
                    given.set(s, false);
                }
                self.bot_set_access(&wren, given, cx);
                if let Some(t) = self.bot_mut(&wren).and_then(|b| b.trek.as_mut()) {
                    // What an event started stays held.
                    let threads = t.events.take().map(|e| e.threads).unwrap_or_default();
                    t.events = Some(Events {
                        threads,
                        ..Default::default()
                    });
                }
                self.bots_save();
                (self.settings.tools.mcp_servers).retain(|s| s.name != DEMO_MAIL);
                self.save_settings(cx);
                super::desk::stand_in_mail(None);
                self.digest_stand_in_gone();
                self.bots.events = EventsState::default();
                cx.notify();
            }
            other => anyhow::bail!("bots events {other}: demo|happen|started|clear"),
        }
        Ok(())
    }
}

#[cfg(feature = "shots")]
const DEMO_MAIL: &str = "gmail-demo";
#[cfg(feature = "shots")]
static DEMO_HAPPENED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(feature = "shots")]
fn demo_happens(now: bool) {
    DEMO_HAPPENED.store(now, std::sync::atomic::Ordering::SeqCst);
}

/// An invented app's Sentry.
#[cfg(feature = "shots")]
fn demo_sentry(tool: &str) -> Result<serde_json::Value, String> {
    use serde_json::json;
    let happened = DEMO_HAPPENED.load(std::sync::atomic::Ordering::SeqCst);
    let body = match tool {
        "find_organizations" => json!({ "organizations": [{ "slug": "marlow" }] }),
        "find_projects" => json!({ "projects": [{ "slug": "kite" }] }),
        _ => json!({ "issues": match happened {
            false => vec![],
            true => vec![json!({
                "shortId": "KITE-7", "title": "Index out of range in /Users/robin/kite/list.swift",
                "occurrences": 73, "usersImpacted": 12, "substatus": "ongoing",
            })],
        } }),
    };
    Ok(json!({ "structuredContent": body }))
}

/// An invented mailbox, with one letter once it has happened.
#[cfg(feature = "shots")]
fn demo_mail() -> serde_json::Value {
    use serde_json::json;
    let threads = match DEMO_HAPPENED.load(std::sync::atomic::Ordering::SeqCst) {
        false => vec![],
        true => vec![json!({ "id": "t1", "messages": [{
            "id": "18c2f0", "sender": "maya.orr@larchhall.example",
            "subject": "The room for Thursday's meetup",
            "addressDisplayNames": [{ "emailAddress": "maya.orr@larchhall.example", "displayName": "Maya Orr" }],
            "date": chrono::Utc::now().to_rfc3339(), "labelIds": ["INBOX"],
        }] })],
    };
    json!({ "structuredContent": { "threads": threads } })
}
