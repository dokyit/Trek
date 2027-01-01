//! A bot's schedule run by another of the user's computers (`docs/MULTI-MACHINE.md`, "A bot's
//! schedule on another computer"; the records and their order are `trek_core::bots::away`, the
//! wire `trek_remote`'s `protocol/schedules.rs`). This file is the computer the bot is on;
//! `there` is the one that runs its schedule meanwhile.
//!
//! One computer decides a run at any moment, and the store's `schedules` say which, whatever
//! `bots.json` has. A row is saved before anything is asked or run on the strength of it. Only the
//! person moves a schedule, and only from the bot's settings here.

pub mod there;

use super::Workspace;
use gpui_kit::Context;
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use trek_core::bots::away::{
    self, Answer, Ask, Home, Key, MAX_RUNS, Row, Sent, Stay, Step, Taken, Then, Times, Was,
};
use trek_core::bots::{Bot, TrekBot, memory};
use trek_core::store::now_ms;
use trek_i18n::{Said, said};
use trek_remote as tr;
use trek_remote::client::ClientError;

/// How often the other computer is asked whether its person has said yes, while the two are
/// connected.
const ASK_AGAIN: Duration = Duration::from_secs(3);
/// How long a schedule may be on its way before the person is offered to run it here, in ms.
const LONG: i64 = 60 * 1000;
/// The longest problem another computer names that's shown here, in characters.
const PROBLEM: usize = 300;

#[derive(Default)]
pub(crate) struct Schedules {
    rows: HashMap<Key, Row>,
    /// They couldn't be read: no schedule runs here until they can be.
    unread: bool,
    /// Moves with a question to the other computer under way.
    asked: HashSet<String>,
    /// Machines asked what they have from here since they were last reached.
    compared: HashSet<String>,
    /// Since when moves are on their way, there or back, as far as this run of Trek knows.
    since: HashMap<String, i64>,
    here: there::Taking,
}

/// Where a bot's schedule runs, for its settings.
#[derive(Debug, Clone, PartialEq)]
pub enum RunsOn {
    Here,
    /// It runs here until the person at the other computer says yes.
    Asking {
        name: String,
    },
    /// On its way there.
    /// `stuck`: that computer can't be asked, or hasn't answered for a while.
    Going {
        name: String,
        stuck: bool,
    },
    There(There),
    /// On its way back.
    Returning {
        name: String,
        stuck: bool,
        problem: Option<String>,
    },
    /// It isn't there any more, and runs nowhere. `may_run`: that computer can't be asked any
    /// more, so it may still run it.
    Lost {
        name: String,
        may_run: bool,
    },
    /// It's another computer's, run by a bot here. `going`: it's on its way back. `ending`: that
    /// computer has it, or can't be asked, and the bot goes once its last run is over.
    From {
        name: String,
        going: bool,
        ending: bool,
        next: Option<i64>,
        /// When it runs, in a sentence.
        when: Said,
    },
    /// Trek can't read where it is, so it runs nowhere. `mine`: it's a bot of this computer's,
    /// and only its own record can't be read, so the person can say it runs here.
    Unknown {
        mine: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct There {
    pub name: String,
    pub next: Option<i64>,
    /// When it runs, in a sentence.
    pub when: Said,
    pub reachable: bool,
    /// When that computer was last heard from, while it's out of reach.
    pub since: Option<i64>,
    pub paused: bool,
    /// By the person there, who alone resumes it there.
    pub held: bool,
    /// It's still to hear that it's paused (or not).
    pub telling: bool,
    pub problem: Option<String>,
    /// Its newest runs that are listed here: threads there.
    pub runs: Vec<String>,
}

impl RunsOn {
    /// The computer's name in the row.
    pub fn name(&self) -> Option<&str> {
        match self {
            RunsOn::Here | RunsOn::Unknown { .. } => None,
            RunsOn::There(t) => Some(&t.name),
            RunsOn::Asking { name }
            | RunsOn::Going { name, .. }
            | RunsOn::Returning { name, .. }
            | RunsOn::Lost { name, .. }
            | RunsOn::From { name, .. } => Some(name),
        }
    }
}

/// A last run's time for `bot`: when it was set up, if it never ran.
fn last_of(bot: &Bot, t: &TrekBot) -> i64 {
    t.last_run.unwrap_or(bot.created)
}

/// This computer's time zone by name, if it has one other computers know.
fn this_zone() -> Option<String> {
    trek_agents::limits::local_zone_name().filter(|z| Times::zone(z).is_some())
}

impl Workspace {
    // ---- records ----

    /// Read them, before any schedule runs. Again on each tick while they can't be.
    pub(super) fn load_schedules(&mut self) {
        match self.store.schedules() {
            Ok(rows) => {
                self.schedules.unread = false;
                self.schedules.rows = (rows.into_iter())
                    .filter_map(|(key, data)| Some((Key::read(&key)?, Row::read(&data))))
                    .collect();
                let now = now_ms();
                for row in self.schedules.rows.values() {
                    if let Row::Sent(s) = row
                        && s.step.on_its_way()
                    {
                        self.schedules.since.entry(s.id.clone()).or_insert(now);
                    }
                }
            }
            Err(e) => {
                self.schedules.unread = true;
                tracing::warn!("read where schedules are: {e:#}");
            }
        }
    }

    /// Keep `row` under `key` (`None`: forget it). An error says it isn't saved, and nothing may
    /// be done on the strength of it.
    fn keep_schedule(&mut self, key: Key, row: Option<Row>) -> Result<(), Said> {
        let data = (row.as_ref())
            .map(serde_json::to_string)
            .transpose()
            .map_err(|e| e.to_string())?;
        if self.second_here() {
            return Err(super::bot_staff::elsewhere());
        }
        (self.store.set_schedule(&key.text(), data.as_deref())).map_err(|e| {
            tracing::warn!("keep where a schedule is: {e:#}");
            said!("bot-schedule-not-saved", error = format!("{e:#}"))
        })?;
        let was = match row {
            Some(r) => self.schedules.rows.insert(key.clone(), r),
            None => self.schedules.rows.remove(&key),
        };
        if let Key::Sent { id, .. } = &key {
            let step = |r: Option<&Row>| match r {
                Some(Row::Sent(s)) if s.step.on_its_way() => Some(s.step),
                _ => None,
            };
            match step(self.schedules.rows.get(&key)) {
                Some(now) if step(was.as_ref()) == Some(now) => {}
                Some(_) => {
                    self.schedules.since.insert(id.clone(), now_ms());
                }
                None => {
                    self.schedules.since.remove(id);
                }
            }
        }
        Ok(())
    }

    fn keep_sent(&mut self, s: Sent) -> Result<(), Said> {
        self.keep_schedule(s.key(), Some(Row::Sent(s)))
    }

    /// What says where bot `bot`'s schedule is, when that isn't simply here.
    fn sent_of(&self, bot: &str) -> Option<&Sent> {
        self.schedules.rows.values().find_map(|r| match r {
            Row::Sent(s) if s.bot == bot && s.step != Step::Owed => Some(s),
            _ => None,
        })
    }

    /// The computer that has bot `bot`'s schedule, or is on its way to.
    pub fn schedule_host(&self, bot: &str) -> Option<String> {
        self.sent_of(bot).map(|s| s.host.clone())
    }

    /// The move of another computer's schedule that bot `bot` here runs.
    fn taken_of(&self, bot: &str) -> Option<&Taken> {
        self.schedules.rows.values().find_map(|r| match r {
            Row::Taken(t) if t.bot == bot => Some(t),
            _ => None,
        })
    }

    /// Whether what's here of bots and their schedules can be gone by, and changed: it's all
    /// read, held to what Trek wrote, and this Trek's.
    fn schedules_ready(&self) -> bool {
        !self.schedules.unread
            && self.bots.loaded
            && !self.seal_pending()
            && self.bots_are_here().is_ok()
    }

    /// Whether bot `bot` was removed. Not one that only couldn't be read, or that waits for the
    /// owner's word.
    fn schedule_bot_gone(&self, bot: &str) -> bool {
        self.schedules_ready()
            && !self.bots.not_all_read
            && self.bot(bot).is_none()
            && !self.seal_holds_bot(bot)
    }

    /// Whether a row of bot `bot`'s can't be read.
    fn schedule_unknown(&self, bot: &str) -> bool {
        self.schedules.rows.iter().any(|(k, r)| {
            *r == Row::Unknown
                && matches!(k, Key::Sent { bot: b, .. } | Key::Taken { bot: b, .. } if b == bot)
        })
    }

    /// Whether bot `bot`'s own schedule isn't this computer's to run, or nothing says whose it is.
    pub(super) fn schedule_closed(&self, bot: &str) -> bool {
        self.schedules.unread
            || self.schedule_unknown(bot)
            || self.taken_of(bot).is_some()
            || self.sent_of(bot).is_some_and(|s| !s.step.runs_here())
    }

    /// Why bot `bot`'s setup can't be changed here now.
    pub fn schedule_fixed(&self, bot: &str) -> Option<Said> {
        if let Some(t) = self.taken_of(bot) {
            return Some(said!("bot-schedule-from", computer = &t.name));
        }
        let s = self.sent_of(bot)?;
        Some(match s.step {
            Step::Asking => said!("bot-schedule-asking", computer = &s.name),
            Step::Lost => said!("bot-schedule-say-where"),
            _ => said!("bot-schedule-away", computer = &s.name),
        })
    }

    /// Whether a change to what bot `bot` may do, or to what starts it, waits until its schedule
    /// is back: what went along is what it has there. The person hears why.
    pub(super) fn schedule_holds(&self, bot: &str, cx: &mut Context<Self>) -> bool {
        let message = match self.sent_of(bot) {
            Some(_) => self.schedule_fixed(bot),
            None => None,
        };
        let Some(message) = message else { return false };
        schedule_toast(&message, cx);
        true
    }

    /// When bot `b` runs, in a sentence, and next, wherever that is.
    pub fn schedule_times(&self, b: &Bot) -> (Option<Said>, Option<i64>) {
        match self.runs_on(&b.id) {
            RunsOn::There(t) => (Some(t.when), t.next),
            RunsOn::From { when, next, .. } => (Some(when), next),
            _ => match b.trek.as_ref().and_then(|t| Some((t, t.schedule?))) {
                Some((t, s)) => (Some(s.said()), s.next_ms(last_of(b, t))),
                None => (None, None),
            },
        }
    }

    /// When bot `b` runs, for its row in the list, and where if that's another computer.
    pub fn schedule_line(&self, b: &Bot) -> Option<Said> {
        let when = self.schedule_times(b).0?;
        Some(match self.runs_on(&b.id) {
            RunsOn::There(t) => said!("bot-runs-there", when = when, computer = t.name),
            _ => said!("bot-runs", when = when),
        })
    }

    pub fn runs_on(&self, bot: &str) -> RunsOn {
        if self.schedules.unread || self.schedule_unknown(bot) {
            let mine = !self.schedules.unread
                && !(self.schedules.rows.keys())
                    .any(|k| matches!(k, Key::Taken { bot: b, .. } if b == bot));
            return RunsOn::Unknown { mine };
        }
        if let Some(t) = self.taken_of(bot) {
            return RunsOn::From {
                name: t.name.clone(),
                going: t.step != Stay::Here,
                ending: t.step == Stay::Ending,
                next: Some(t.times.next())
                    .filter(|_| t.step == Stay::Here)
                    .flatten(),
                when: t.times.schedule.said(),
            };
        }
        let Some(s) = self.sent_of(bot) else {
            return RunsOn::Here;
        };
        let machine = self.machines.get(&s.host);
        let name = machine.map_or(&s.name, |m| &m.entry.name).clone();
        let reachable = machine.is_some_and(|m| m.reachable());
        let stuck = !reachable
            || s.problem.is_some()
            || (self.schedules.since.get(&s.id)).is_some_and(|t| now_ms() - *t > LONG);
        match s.step {
            Step::Asking => RunsOn::Asking { name },
            Step::Going => RunsOn::Going { name, stuck },
            Step::Returning => RunsOn::Returning {
                name,
                stuck,
                problem: s.problem.clone(),
            },
            Step::Lost => RunsOn::Lost {
                name,
                may_run: self.schedule_shut_out(&s.host),
            },
            Step::Owed => RunsOn::Here,
            Step::There => RunsOn::There(There {
                name,
                next: s.times.next(),
                when: s.times.schedule.said(),
                reachable,
                since: machine
                    .filter(|m| !m.reachable())
                    .and_then(|m| m.entry.last_seen),
                paused: s.pause.unwrap_or(s.paused),
                held: s.held,
                telling: s.pause.is_some(),
                problem: s.problem.clone(),
                runs: self.schedule_runs(bot),
            }),
        }
    }

    /// Bot `bot`'s newest runs on the computer that has its schedule, or had it last, that are
    /// listed here: threads there.
    pub fn schedule_runs(&self, bot: &str) -> Vec<String> {
        let Some(s) = self.sent_of(bot) else {
            return vec![];
        };
        (s.runs.iter())
            .map(|t| crate::machines::local_id(&s.host, t))
            .filter(|t| self.thread(t).is_some())
            .collect()
    }

    // ---- whether it can go ----

    /// Why bot `bot`'s schedule can only run on this computer, whichever other one is asked.
    pub fn schedule_stays(&self, bot: &Bot) -> Option<Said> {
        let t = bot.trek.as_ref()?;
        let linked = (self.bots.bots.iter())
            .any(|b| (b.link.as_ref()).is_some_and(|l| l.answers.as_deref() == Some(&bot.id)));
        let grouped = (self.bots.groups.iter()).any(|g| g.members.contains(&bot.id));
        // Said as what it uses that's only on this computer.
        Some(if t.schedule.is_none() || t.routine.trim().is_empty() {
            said!("bot-stays-no-schedule")
        } else if t.project.is_none() {
            said!("bot-stays-no-project")
        } else if self.staff().has(&bot.id) {
            said!("bot-stays-staff")
        } else if grouped {
            said!("bot-stays-group")
        } else if linked {
            said!("bot-stays-chat")
        } else if (t.access.as_ref()).is_some_and(|a| !a.connections.is_empty()) {
            said!("bot-stays-connections")
        } else if t
            .events
            .as_ref()
            .is_some_and(|e| e.watches.values().any(|w| w.on))
        {
            said!("bot-stays-events")
        } else if t.weekly.is_some() || t.has_career() || t.school.is_some() {
            said!("bot-stays-own")
        } else {
            return None;
        })
    }

    /// Whether bot `id`'s schedule can go to machine `host` now: its project there, or why not.
    pub fn schedule_ready(&self, id: &str, host: &str) -> Result<String, Said> {
        let (Some(bot), Some(m)) = (self.bot(id), self.machines.get(host)) else {
            return Err(said!("carry-not-paired"));
        };
        let t = (bot.trek.as_ref()).ok_or_else(|| said!("bot-staff-not-trek"))?;
        if let Some(why) = self.schedule_stays(bot) {
            return Err(why);
        }
        let name = &m.entry.name;
        // What it has comes with the snapshot, a moment after the connection.
        if !m.reachable() || !m.listed || m.client.is_none() {
            return Err(said!("bot-schedule-no-reach"));
        }
        if let Some(why) = m.pair_again() {
            return Err(why);
        }
        if !m.entry.paired.serves(tr::feature::SCHEDULES) {
            return Err(said!("bot-schedule-needs-newer"));
        }
        let agent = self.bot_agent(t);
        if !m.agents.iter().any(|a| a.key == agent.key()) {
            return Err(said!("bot-schedule-no-agent", agent = agent.display_name()));
        }
        self.schedule_project(id, host)
            .ok_or_else(|| match t.project.as_deref() {
                Some(p) => said!(
                    "bot-schedule-not-on",
                    project = self.project_name(p),
                    computer = name
                ),
                None => said!("bot-schedule-no-project"),
            })
    }

    /// Bot `id`'s project, by its id on machine `host`.
    fn schedule_project(&self, id: &str, host: &str) -> Option<String> {
        let project = self.bot(id)?.trek.as_ref()?.project.as_deref()?;
        (self.machines.get(host)?).project_for(project, &self.project_name(project))
    }

    /// The paired computers, by id and name, each with why it can't take bot `id`'s schedule.
    pub fn schedule_hosts(&self, id: &str) -> Vec<(String, String, Option<Said>)> {
        (self.machines.list.iter())
            .map(|m| {
                let why = self.schedule_ready(id, m.id()).err();
                (m.id().to_string(), m.entry.name.clone(), why)
            })
            .collect()
    }

    // ---- going ----

    /// Have machine `host` run bot `id`'s schedule. It runs here until that computer has it.
    pub fn schedule_send(
        &mut self,
        id: &str,
        host: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), Said> {
        self.bots_are_here().map_err(|e| Said::of(e.as_ref()))?;
        if !self.schedules_ready() {
            return Err(said!("bot-schedules-unread"));
        }
        if self.schedule_closed(id) || self.sent_of(id).is_some() {
            return Err(said!("bot-schedule-on-its-way"));
        }
        self.schedule_ready(id, host)?;
        let zone = this_zone().ok_or_else(|| said!("bot-schedule-no-zone"))?;
        let name = (self.machines.get(host))
            .map(|m| m.entry.name.clone())
            .unwrap_or_default();
        let bot = self.bot(id).ok_or_else(|| said!("bot-gone"))?;
        let t = (bot.trek.as_ref()).ok_or_else(|| said!("bot-staff-not-trek"))?;
        let sent = Sent {
            id: uuid::Uuid::new_v4().to_string(),
            bot: id.to_string(),
            host: host.to_string(),
            name,
            step: Step::Asking,
            times: Times {
                schedule: t.schedule.ok_or_else(|| said!("bot-schedule-missing"))?,
                zone,
                last: last_of(bot, t),
            },
            paused: bot.paused,
            held: false,
            pause: None,
            word: 0,
            runs: vec![],
            notes: None,
            had: None,
            problem: None,
        };
        let key = sent.key();
        self.keep_sent(sent)?;
        self.schedule_step(&key, cx);
        cx.notify();
        Ok(())
    }

    /// What `s`'s computer is asked to run, as the bot is now.
    fn schedule_take(&self, s: &Sent, project_id: String) -> Option<tr::ScheduleTake> {
        let bot = self.bot(&s.bot)?;
        let t = bot.trek.as_ref()?;
        let access = t.access.clone().unwrap_or_default();
        Some(tr::ScheduleTake {
            ask: self.schedule_ask(s, project_id)?,
            zone: s.times.zone.clone(),
            last_run: s.times.last,
            routine: t.routine.clone(),
            role: t.role.clone(),
            instructions: t.instructions.clone(),
            memory: self.bot_memory(&bot.id).texts(),
            look: match bot.avatar() {
                trek_core::bots::Avatar::Pal(n) => Some(n),
                trek_core::bots::Avatar::Image(_) => None,
            },
            model: t.model.clone(),
            effort: Some(match &t.effort {
                Some(e) => e.clone(),
                None => self.draft_prefs.effort.as_str().to_string(),
            }),
            worktree: t.worktree,
            paused: bot.paused,
            rules: self.bot_rules_to_carry(&access.rules),
        })
    }

    fn schedule_ask(&self, s: &Sent, project_id: String) -> Option<tr::ScheduleAsk> {
        let bot = self.bot(&s.bot)?;
        let t = bot.trek.as_ref()?;
        Some(tr::ScheduleAsk {
            move_id: s.id.clone(),
            computer: crate::machines::this_name(),
            name: bot.name.clone(),
            bot: bot.id.clone(),
            schedule: s.times.schedule.text(),
            project_id,
            agent: self.bot_agent(t).key(),
            access: crate::machines::access_of(t.access.clone().unwrap_or_default().level()),
            now: now_ms(),
        })
    }

    /// Ask move `key`'s computer what's next for it, if it can be asked: again and again until
    /// there's nothing new.
    fn schedule_step(&mut self, key: &Key, cx: &mut Context<Self>) {
        let Some(Row::Sent(s)) = self.schedules.rows.get(key).cloned() else {
            return;
        };
        // Its answer couldn't be done anything with yet.
        if !self.schedules_ready() || self.schedules.asked.contains(&s.id) {
            return;
        }
        let mut s = s;
        if s.step != Step::Owed && self.bot(&s.bot).is_none() {
            if !self.schedule_bot_gone(&s.bot) {
                return;
            }
            // Removed by a Trek that didn't know of this.
            s.step = Step::Owed;
            if self.keep_sent(s.clone()).is_err() {
                return;
            }
        }
        let Some(client) = (self.machines.get(&s.host))
            .filter(|m| m.reachable() && m.listed)
            .and_then(|m| m.client.clone())
        else {
            return;
        };
        // What it's of there is found again each time: the bot may have changed while its person
        // hadn't said yes.
        let project = |ws: &Self| ws.schedule_ready(&s.bot, &s.host);
        let ask = s.ask();
        let id = || s.id.clone();
        let what = match ask {
            Ask::Leave => match project(self) {
                Ok(p) => self.schedule_ask(&s, p).map(tr::ScheduleWhat::Ask),
                Err(why) => {
                    let why = Then::Stayed(Some(why));
                    return self.schedule_then(key, why, cx);
                }
            },
            Ask::Take => {
                // Its project alone: the bot has let go of its schedule by now, so it isn't ready
                // to go. Without one that computer says no, unless it has taken it already.
                let p = self.schedule_project(&s.bot, &s.host).unwrap_or_default();
                (self.schedule_take(&s, p)).map(|t| tr::ScheduleWhat::Take(Box::new(t)))
            }
            Ask::State => Some(tr::ScheduleWhat::List),
            Ask::Pause(paused, at) => Some(tr::ScheduleWhat::Pause {
                move_id: id(),
                paused,
                at,
            }),
            Ask::Back => Some(tr::ScheduleWhat::Back { move_id: id() }),
            Ask::Done => Some(tr::ScheduleWhat::Done {
                move_id: id(),
                notes: Some(s.had.clone().unwrap_or_default()),
            }),
        };
        let Some(what) = what else { return };
        self.schedules.asked.insert(s.id.clone());
        let key = key.clone();
        cx.spawn(async move |this, cx| {
            let said = client.schedule(what).await;
            let answer = answer(said, &s.id);
            // Its person hasn't said: asked again in a moment, and not by anything else meanwhile.
            if answer == Some(Answer::Leave(None)) {
                cx.background_executor().timer(ASK_AGAIN).await;
                let _ = this.update(cx, |ws, cx| {
                    ws.schedules.asked.remove(&s.id);
                    ws.schedule_step(&key, cx);
                });
                return;
            }
            let _ = this.update(cx, |ws, cx| {
                ws.schedules.asked.remove(&s.id);
                let (Some(answer), Some(Row::Sent(now))) =
                    (answer, ws.schedules.rows.get(&key).cloned())
                else {
                    return;
                };
                ws.schedule_then(&key, now.heard(ask, answer, now_ms()), cx);
                // On to the next question. The same one again with nothing new (it couldn't be
                // saved, say) waits for the tick.
                if ws.schedules.rows.get(&key) != Some(&Row::Sent(now))
                    && (ws.schedule_ask_of(&key)).is_some_and(|next| next != Ask::State)
                {
                    ws.schedule_step(&key, cx);
                }
            });
        })
        .detach();
    }

    fn schedule_ask_of(&self, key: &Key) -> Option<Ask> {
        match self.schedules.rows.get(key)? {
            Row::Sent(s) => Some(s.ask()),
            _ => None,
        }
    }

    /// Do what an answer (or the person) makes of move `key`. What can't be saved is left as it
    /// was, and asked again.
    fn schedule_then(&mut self, key: &Key, then: Then, cx: &mut Context<Self>) {
        let Some(Row::Sent(was)) = self.schedules.rows.get(key).cloned() else {
            return;
        };
        if !self.schedules_ready() {
            return;
        }
        let mut owed = Sent {
            step: Step::Owed,
            pause: None,
            ..was.clone()
        };
        let bot = was.bot.clone();
        let done = match then {
            Then::Same => return,
            Then::Forget => self.keep_schedule(key.clone(), None),
            Then::Keep(mut s) => {
                if s.step == Step::Going
                    && was.step == Step::Asking
                    && let Some((b, t)) = (self.bot(&bot)).and_then(|b| Some((b, b.trek.as_ref()?)))
                {
                    // It ran here until now.
                    s.times.last = last_of(b, t);
                    s.times.schedule = t.schedule.unwrap_or(s.times.schedule);
                    s.paused = b.paused;
                    // More than that computer keeps don't all go.
                    s.notes = Some(self.bot_memory(&bot).texts())
                        .filter(|n| n.len() <= memory::MOST_NOTES)
                        .map(|n| memory::digest(&n));
                }
                let (step, name) = (s.step, s.name.clone());
                // Said as that computer's, wherever it's read: here, in the log, on a phone.
                let theirs = |why: String| Said::from(format!("{name}: {why}"));
                let problem = (s.problem.clone()).filter(|p| Some(p) != was.problem.as_ref());
                let problem = problem.map(theirs);
                let mended = s.problem.is_none().then_some(was.problem.clone()).flatten();
                let mended = mended.map(theirs);
                self.keep_sent(s).map(|()| {
                    self.schedule_put_out(&bot);
                    self.schedule_shows_paused(&bot);
                    if let Some(why) = mended
                        && self.bots.errors.get(&bot) == Some(&why)
                    {
                        self.bots.errors.remove(&bot);
                    }
                    if step == Step::Lost && was.step != Step::Lost {
                        let why = match self.schedule_shut_out(&was.host) {
                            true => said!("bot-schedule-shut-out", computer = &name),
                            false => said!("bot-schedule-dropped", computer = &name),
                        };
                        self.bot_failed(&bot, why, cx);
                        return;
                    }
                    if step == Step::There && was.step == Step::Going {
                        let there = said!("bot-log-schedule-there", computer = &name);
                        self.bot_note(&bot, there, false);
                    }
                    if let Some(why) = problem {
                        // The same as the last time isn't news.
                        let said = (self.bots.logs.get(&bot))
                            .and_then(|l| l.activity.iter().rev().find(|e| e.failed))
                            .is_some_and(|e| e.text == why);
                        match said {
                            true => drop(self.bots.errors.insert(bot.clone(), why)),
                            false => self.bot_failed(&bot, why, cx),
                        }
                    }
                })
            }
            Then::Stayed(why) => self.keep_sent(owed).map(|()| {
                if let Some(why) = why {
                    let why = said!("bot-schedule-still-here", computer = &was.name, why = why);
                    self.bot_failed(&bot, why, cx);
                }
            }),
            Then::Since { runs, notes } => (self.schedule_ran_there(&bot, &was.host, &runs))
                .and_then(|()| self.schedule_learned(&mut owed, notes))
                .and_then(|()| self.keep_sent(Sent { runs, ..owed })),
            Then::Home(Home {
                last,
                paused,
                runs,
                notes,
                why,
            }) => (self.schedule_learned(&mut owed, notes))
                .and_then(|()| self.schedule_put_back(&was, last, paused, &runs))
                .and_then(|()| self.keep_sent(Sent { runs, ..owed }))
                .map(|()| match why {
                    Some(why) => {
                        let why = said!("bot-schedule-stays-here", computer = &was.name, why = why);
                        self.bot_failed(&bot, why, cx);
                    }
                    None => {
                        self.bots.errors.remove(&bot);
                        self.bot_note(&bot, said!("bot-log-schedule-here"), false);
                    }
                }),
        };
        if let Err(why) = done
            && self.bots.errors.get(&bot) != Some(&why)
            && self.bot(&bot).is_some()
        {
            self.bot_failed(&bot, why, cx);
        }
        cx.notify();
    }

    /// Bot `bot`'s schedule is away: it's out of the bot's own file, which an older Trek reads
    /// without knowing that.
    fn schedule_put_out(&mut self, bot: &str) {
        if self.sent_of(bot).is_none_or(|s| s.step.runs_here()) {
            return;
        }
        let Some(times) = self.sent_of(bot).map(|s| s.times.clone()) else {
            return;
        };
        let was = Some(Was {
            schedule: times.schedule,
            zone: times.zone,
        });
        if let Some(t) = (self.bot_mut(bot).and_then(|b| b.trek.as_mut()))
            .filter(|t| t.schedule.is_some() || t.away != was)
        {
            (t.schedule, t.away) = (None, was);
            self.bots_save();
        }
    }

    /// Bot `bot` is paused here as it is (or is to be) on the computer that runs its schedule.
    fn schedule_shows_paused(&mut self, bot: &str) {
        let Some(s) = self.sent_of(bot).filter(|s| !s.step.runs_here()) else {
            return;
        };
        let paused = s.pause.unwrap_or(s.paused);
        if let Some(b) = self.bot_mut(bot).filter(|b| b.paused != paused) {
            b.paused = paused;
            self.bots_save();
        }
    }

    /// Whether bot `bot` is here to be changed. Not: it was removed. An error: it can't be read.
    fn schedule_bot_here(&self, bot: &str) -> Result<bool, Said> {
        match self.bot(bot).is_some() {
            true => Ok(true),
            false if self.schedule_bot_gone(bot) => Ok(false),
            false => Err(said!("bot-schedule-bot-unread")),
        }
    }

    /// Take in the notes `s`'s bot has on the computer that ran its schedule. Doing it twice does
    /// nothing more.
    fn schedule_learned(&mut self, s: &mut Sent, notes: Option<Vec<String>>) -> Result<(), Said> {
        let Some(notes) = notes else { return Ok(()) };
        if self.schedule_bot_here(&s.bot)? {
            let now = memory::digest(&self.bot_memory(&s.bot).texts());
            let same = s.notes.as_ref() == Some(&now);
            // What that computer could mean, and no more.
            let most = notes.len().min(memory::MOST_NOTES);
            (self.bot_memory_come_home(&s.bot, &notes[..most], same)).map_err(|e| {
                said!(
                    "bot-schedule-learned-not-saved",
                    computer = &s.name,
                    error = e.to_string()
                )
            })?;
            // Both computers' together aren't what that one has.
            s.notes = same.then(|| memory::digest(&self.bot_memory(&s.bot).texts()));
        }
        s.had = Some(memory::digest(&notes));
        Ok(())
    }

    /// Keep `runs` of bot `bot`'s on machine `host` for its chat.
    fn schedule_ran_there(&mut self, bot: &str, host: &str, runs: &[String]) -> Result<(), Said> {
        if !self.schedule_bot_here(bot)? {
            return Ok(());
        }
        let Some(t) = self.bot_mut(bot).and_then(|b| b.trek.as_mut()) else {
            return Ok(());
        };
        let before = t.ran_there.clone();
        for run in runs {
            let run = crate::machines::local_id(host, run);
            if !t.ran_there.contains(&run) {
                t.ran_there.push(run);
            }
        }
        if t.ran_there.len() == before.len() {
            return Ok(());
        }
        let over = t.ran_there.len().saturating_sub(MAX_RUNS);
        t.ran_there.drain(..over);
        // That computer drops what it's told is here.
        self.bots_saved_for_certain().map_err(|e| {
            // Asked again, it's still to be saved.
            if let Some(t) = self.bot_mut(bot).and_then(|b| b.trek.as_mut()) {
                t.ran_there = before;
            }
            e.to_string().into()
        })
    }

    /// Put `s` back in its bot's own file, `last` being its last run. While its row still says
    /// it's away, nothing runs it.
    fn schedule_put_back(
        &mut self,
        s: &Sent,
        last: i64,
        paused: bool,
        runs: &[String],
    ) -> Result<(), Said> {
        self.bots_are_here().map_err(|e| Said::of(e.as_ref()))?;
        self.schedule_ran_there(&s.bot, &s.host, runs)?;
        if !self.schedule_bot_here(&s.bot)? {
            return Ok(());
        }
        let Some(b) = self.bot_mut(&s.bot) else {
            return Ok(());
        };
        b.paused = paused;
        let created = b.created;
        if let Some(t) = b.trek.as_mut() {
            t.schedule = Some(s.times.schedule);
            t.away = None;
            t.last_run = t.last_run.max(Some(last).filter(|l| *l > created));
        }
        (self.bots_saved_for_certain()).map_err(|e| e.to_string().into())
    }

    // ---- once the other computer answers, and while it runs there ----

    /// Machine `host` can be asked again: every move with it goes on from where it was, and the
    /// two compare what it has from here.
    pub(crate) fn schedules_settle(&mut self, host: &str, cx: &mut Context<Self>) {
        self.schedules.compared.remove(host);
        for key in self.schedules_with(host) {
            self.schedule_step(&key, cx);
        }
        self.schedules_compare(host, cx);
    }

    fn schedules_with(&self, host: &str) -> Vec<Key> {
        (self.schedules.rows.iter())
            .filter(|(_, r)| matches!(r, Row::Sent(s) if s.host == host))
            .map(|(k, _)| k.clone())
            .collect()
    }

    /// One it has that nothing here says went, or whose record can't be read. A bot that has its
    /// schedule here (this computer's data is from before that went) runs it here, and that one
    /// is told so. One that hasn't is taken to run there, as it does.
    fn schedules_compare(&mut self, host: &str, cx: &mut Context<Self>) {
        let Some(m) = self.machines.get(host).filter(|m| m.reachable()) else {
            return;
        };
        if !m.entry.paired.serves(tr::feature::SCHEDULES) || !self.schedules_ready() {
            return;
        }
        let Some(client) = m.client.clone() else {
            return;
        };
        let (host, name) = (host.to_string(), m.entry.name.clone());
        if !self.schedules.compared.insert(host.clone()) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let Ok(tr::ScheduleReply::List { schedules }) =
                client.schedule(tr::ScheduleWhat::List).await
            else {
                return;
            };
            let _ = this.update(cx, |ws, cx| {
                if !ws.schedules_ready() {
                    return;
                }
                for held in schedules.into_iter().take(there::MOST) {
                    if let Some(key) = ws.schedule_found(held, &host, &name) {
                        ws.schedule_step(&key, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Machine `host` has `held` from here: make a record of it, if none says so.
    fn schedule_found(&mut self, held: tr::ScheduleHeld, host: &str, name: &str) -> Option<Key> {
        let key = Key::Sent {
            bot: held.bot.clone(),
            id: held.move_id.clone(),
        };
        let row = self.schedules.rows.get(&key);
        if row.is_some_and(|r| *r != Row::Unknown) {
            return None;
        }
        let removed = row.is_some() && self.schedule_bot_gone(&held.bot);
        let elsewhere = self.sent_of(&held.bot).is_some();
        let last = away::last_run(held.last_run, now_ms());
        let mut found = Sent {
            id: held.move_id,
            bot: held.bot.clone(),
            host: host.to_string(),
            name: name.to_string(),
            step: Step::Owed,
            // Of no use in one that's owed.
            times: Times {
                schedule: trek_core::bots::Schedule::Hours { hours: 24 },
                zone: String::new(),
                last,
            },
            paused: held.paused,
            held: held.held,
            pause: None,
            word: 0,
            runs: vec![],
            notes: None,
            had: None,
            problem: None,
        };
        if !removed {
            let b = self.bot_mut(&held.bot)?;
            // Paused here, and nothing says whether that computer has heard.
            if b.paused && !held.paused {
                found = found.told(true, now_ms());
            }
            let created = b.created;
            let t = b.trek.as_mut()?;
            if t.schedule.is_some() || elsewhere {
                t.last_run = t.last_run.max(Some(last).filter(|l| *l > created));
                self.bots_saved_for_certain().ok()?;
            } else {
                // With neither, that computer has all there is of it.
                let was = t.away.clone()?;
                found.step = Step::There;
                (found.times.schedule, found.times.zone) = (was.schedule, was.zone);
            }
        }
        self.keep_sent(found).ok()?;
        self.schedule_shows_paused(&held.bot);
        Some(key)
    }

    /// The bots' tick: what's due of other computers' schedules runs here, and what's away is
    /// asked after.
    pub(super) fn schedules_tick(&mut self, now: i64, cx: &mut Context<Self>) {
        if self.schedules.unread {
            self.load_schedules();
        }
        if !self.schedules_ready() {
            return;
        }
        let sent: Vec<Sent> = (self.schedules.rows.values())
            .filter_map(|r| match r {
                Row::Sent(s) => Some(s.clone()),
                _ => None,
            })
            .collect();
        for s in sent {
            // Trek stopped between the two writes.
            self.schedule_put_out(&s.bot);
            // Or that computer went for good before this one's bots were read.
            if !matches!(s.step, Step::Owed | Step::Lost) && self.schedule_shut_out(&s.host) {
                self.schedules_shut_out(&s.host, cx);
            }
            self.schedule_step(&s.key(), cx);
            if s.step == Step::There && !s.pause.unwrap_or(s.paused) && s.times.just_due(now) {
                self.look_for_machine(&s.host);
            }
        }
        // Those whose snapshot came before this computer's own bots were read.
        let hosts: Vec<String> = (self.machines.list.iter())
            .filter(|m| m.listed && !self.schedules.compared.contains(m.id()))
            .map(|m| m.id().to_string())
            .collect();
        for host in hosts {
            self.schedules_compare(&host, cx);
        }
        self.schedules_here_tick(now, cx);
    }

    // ---- the person's word ----

    /// Bring bot `id`'s schedule back here (or stop asking for a yes).
    pub fn schedule_home(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(s) = self.sent_of(id).cloned() else {
            return;
        };
        let Some(then) = s.home(now_ms()) else { return };
        let key = s.key();
        self.schedule_then(&key, then, cx);
        self.schedule_step(&key, cx);
    }

    /// Run bot `id`'s schedule here from now on, without the computer that has it: that one may
    /// run it once more before it hears.
    pub fn schedule_home_now(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.schedules_ready() {
            return;
        }
        // One that can't be read says no more than whose it was. It goes once what the bot kept
        // of its schedule is back.
        let unknown: Vec<Key> = (self.schedules.rows.iter())
            .filter(|(k, r)| **r == Row::Unknown && matches!(k, Key::Sent { bot, .. } if bot == id))
            .map(|(k, _)| k.clone())
            .collect();
        if !unknown.is_empty()
            && let Some(t) = self.bot_mut(id).and_then(|b| b.trek.as_mut())
            && let Some(was) = t.away.take()
        {
            t.schedule = t.schedule.or(Some(was.schedule));
            if let Err(e) = self.bots_saved_for_certain() {
                return self.bot_failed(id, e.to_string(), cx);
            }
        }
        for key in unknown {
            if let Err(why) = self.keep_schedule(key, None) {
                return self.bot_failed(id, why, cx);
            }
        }
        if let Some(s) = self.sent_of(id).cloned() {
            let key = s.key();
            self.schedule_then(&key, Then::Home(s.as_known(now_ms())), cx);
            self.schedule_step(&key, cx);
        }
        cx.notify();
    }

    /// Pause or resume bot `id`'s schedule on the computer that has it, if one has. False: the
    /// person there paused it, so it can't be resumed from here, or it couldn't be saved.
    pub(super) fn schedule_pause(
        &mut self,
        id: &str,
        paused: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(s) = self.sent_of(id).filter(|s| !s.step.runs_here()).cloned() else {
            return true;
        };
        if s.held && !paused && s.step != Step::Lost {
            schedule_toast(&said!("bot-schedule-held", computer = &s.name), cx);
            return false;
        }
        let key = s.key();
        // Shown as paused here, with that computer never told, it would run on there.
        if let Err(message) = self.keep_sent(s.told(paused, now_ms())) {
            schedule_toast(&message, cx);
            return false;
        }
        self.schedule_step(&key, cx);
        true
    }

    /// Bot `id` is to be removed: computers that have its schedule are to stop, and one it's from
    /// hears that it isn't here any more. An error: that couldn't be saved, so it stays.
    pub(super) fn schedule_drop_bot(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), Said> {
        if let Some(s) = self.sent_of(id).cloned() {
            let key = s.key();
            self.keep_sent(Sent {
                step: Step::Owed,
                pause: None,
                ..s
            })?;
            self.schedule_step(&key, cx);
        }
        self.schedule_here_removed(id)
    }

    /// What removing bot `id` means for the computer that has its schedule, when it isn't
    /// connected.
    pub fn schedule_remove_note(&self, id: &str) -> Option<Said> {
        let s = self.sent_of(id).filter(|s| !s.step.runs_here())?;
        let away = (self.machines.get(&s.host)).is_none_or(|m| !m.reachable());
        away.then(|| said!("bot-schedule-stops-there", computer = &s.name))
    }

    /// The bots whose schedules machine `host` runs, by name.
    pub fn schedules_on(&self, host: &str) -> Vec<String> {
        (self.schedules.rows.values())
            .filter_map(|r| match r {
                Row::Sent(s) if s.host == host && !s.step.runs_here() => {
                    self.bot(&s.bot).map(|b| b.name.clone())
                }
                _ => None,
            })
            .collect()
    }

    /// Whether machine `host` can't be asked any more: it was forgotten here, or it won't let
    /// this computer in (unpaired there, say).
    fn schedule_shut_out(&self, host: &str) -> bool {
        (self.machines.get(host))
            .is_none_or(|m| matches!(m.reach, crate::machines::Reach::Stopped(_)))
    }

    /// Machine `host` can't be asked any more. What it had of here runs nowhere from now on, as
    /// far as this one can say, until the person says where, or the two connect again.
    pub(crate) fn schedules_shut_out(&mut self, host: &str, cx: &mut Context<Self>) {
        for key in self.schedules_with(host) {
            let Some(Row::Sent(s)) = self.schedules.rows.get(&key).cloned() else {
                continue;
            };
            let then = match s.step {
                Step::Asking => Then::Stayed(None),
                Step::Owed | Step::Lost => continue,
                _ => Then::Keep(Sent {
                    step: Step::Lost,
                    ..s
                }),
            };
            self.schedule_then(&key, then, cx);
        }
    }

    /// The verify driver's (`bots away <what>`), with a computer paired:
    /// - `make [when]`: "Dead code", a bot that works in the first project on Mondays, or when it
    ///   says ("daily 17:05"), open in Bots.
    /// - `due`: its run on the other computer was due a while ago, as if that one had been off.
    pub fn schedules_demo(&mut self, what: &str, cx: &mut Context<Self>) -> anyhow::Result<()> {
        const WEEK: i64 = 7 * 24 * 3_600_000;
        let said = |e: Said| anyhow::anyhow!("bots away {what}: {e}");
        let (what, when) = what.split_once(' ').unwrap_or((what, "mondays 09:00"));
        match what {
            "make" => {
                let project = (self.projects.first())
                    .map(|p| p.path.clone())
                    .ok_or_else(|| said("add a project first".into()))?;
                let new = super::bots::NewTrekBot {
                    name: "Dead code".into(),
                    role: "Upkeep".into(),
                    agent: self.ready_agents().into_iter().next(),
                    schedule: Some(trek_core::bots::Schedule::parse(when).map_err(said)?),
                    routine: "Find code nothing uses any more, and take it out.".into(),
                    instructions: "One small change at a time.".into(),
                    project: Some(project),
                    worktree: true,
                    ..Default::default()
                };
                self.bot_add_trek(new, cx)
                    .map_err(|e| said(Said::of(e.as_ref())))?;
                self.open_bots(cx);
            }
            "due" => {
                let Some(s) = self.schedules.rows.values().find_map(|r| match r {
                    Row::Sent(s) if s.step == Step::There => Some(s.clone()),
                    _ => None,
                }) else {
                    anyhow::bail!("bots away due: none is on another computer");
                };
                let times = Times {
                    last: now_ms() - WEEK,
                    ..s.times.clone()
                };
                self.keep_sent(Sent { times, ..s }).map_err(said)?;
                cx.notify();
            }
            other => anyhow::bail!("bots away {other}: make|due"),
        }
        Ok(())
    }
}

/// `message` in a toast.
fn schedule_toast(message: &Said, cx: &mut Context<Workspace>) {
    let message = message.shown().into_owned();
    cx.emit(super::WorkspaceEvent::Failure { message });
}

/// What a machine's reply says of move `id`. `None`: nobody can tell, so it's asked again.
fn answer(said: Result<tr::ScheduleReply, ClientError>, id: &str) -> Option<Answer> {
    let held = |h: tr::ScheduleHeld| {
        Answer::Said(away::Said {
            here: h.here,
            last: h.last_run,
            paused: h.paused,
            held: h.held,
            notes: (h.memory)
                .filter(|m| m.iter().map(String::len).sum::<usize>() <= tr::MAX_SCHEDULE_NOTES),
            problem: (h.problem).map(|p| there::plain(&p, PROBLEM)),
            runs: (h.runs.into_iter().filter(|r| r.len() <= 100))
                .take(MAX_RUNS)
                .collect(),
        })
    };
    match said {
        Ok(tr::ScheduleReply::Leave { allowed }) => Some(Answer::Leave(allowed)),
        Ok(tr::ScheduleReply::Held(h)) => (h.move_id == id).then(|| held(h)),
        Ok(tr::ScheduleReply::List { schedules }) => {
            Some((schedules.into_iter().find(|h| h.move_id == id)).map_or(Answer::Missing, held))
        }
        Ok(tr::ScheduleReply::Done) => Some(Answer::Forgotten),
        Err(ClientError::Server { code, message }) => match code {
            tr::ErrorCode::NotFound => Some(Answer::Missing),
            tr::ErrorCode::BadRequest | tr::ErrorCode::Conflict => {
                Some(Answer::Refused(there::plain(&message, PROBLEM)))
            }
            // It couldn't say, whatever it did.
            _ => None,
        },
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn why_a_computer_wont_is_cut_and_cleaned_before_its_shown() {
        let message = format!("No\u{202E} room.\n{}", "x".repeat(5000));
        let code = tr::ErrorCode::Conflict;
        let said = answer(Err(ClientError::Server { code, message }), "m");
        let Some(Answer::Refused(why)) = said else {
            panic!("{said:?}");
        };
        assert!(why.starts_with("No room. x"), "{why}");
        assert_eq!(why.chars().count(), PROBLEM);
    }
}
