//! The computer that runs another one's schedule (`super`): its person says once for each computer
//! whether it may, and from then on a bot here does the runs, by this computer's clock and in the
//! time zone the schedule was made in. Only the device that sent one is answered for it (`from`:
//! the server's word for who's asking, never the message's).

use super::{Schedules, Workspace};
use crate::workspace::ThreadState;
use gpui_kit::Context;
use trek_core::bots::access::Access;
use trek_core::bots::away::{self, Key, MAX_RUNS, Row, Stay, Taken, Times};
use trek_core::bots::{Avatar, Bot, Platform, Schedule, TrekBot, memory};
use trek_core::store::now_ms;
use trek_core::{AgentId, HandHolding};
use trek_remote as tr;

/// The most moves remembered as over.
const OVER: usize = 256;
/// The most schedules of one computer's that run here.
pub(super) const MOST: usize = 32;
/// The most questions kept for the person here.
const QUESTIONS: usize = 16;

#[derive(Default)]
pub(crate) struct Taking {
    /// Moves this computer said it hasn't got, by who asked: one of these that comes late isn't
    /// taken, as the other computer has gone on without. Nothing sent before Trek stopped comes
    /// after it, so they aren't kept.
    over: Vec<(String, String)>,
    /// One for each computer that asks: its others ask again once that's answered.
    questions: Vec<Question>,
}

/// Whether schedules from a computer may run here, for the person at this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub(super) from: String,
    move_id: String,
    /// The bot there, by its id.
    origin: String,
    pub computer: String,
    pub bot: String,
    pub agent: String,
    pub access: HandHolding,
    /// When it runs, in a sentence.
    pub when: String,
    pub project: String,
}

/// `s` for a sentence here: another computer wrote it. No characters that turn the direction of
/// what follows.
pub(super) fn plain(s: &str, most: usize) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let turns = |c: char| matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    one.replace(|c: char| c.is_control() || turns(c), "")
        .chars()
        .take(most)
        .collect()
}

fn unknown() -> tr::HostError {
    tr::HostError::not_found("That schedule isn't here")
}

fn refuse(why: impl Into<String>) -> tr::HostError {
    tr::HostError::conflict(why)
}

/// What a schedule needs here, checked.
struct Fits {
    project: std::path::PathBuf,
    schedule: Schedule,
    agent: AgentId,
    access: HandHolding,
}

fn level(access: tr::Access) -> HandHolding {
    match access {
        tr::Access::Supervised => HandHolding::Supervised,
        tr::Access::AutoAcceptEdits => HandHolding::AutoAcceptEdits,
        // The most a bot has.
        tr::Access::Auto | tr::Access::FullAccess => HandHolding::Auto,
    }
}

impl Schedules {
    fn over(&mut self, from: &str, id: &str) {
        let key = (from.to_string(), id.to_string());
        self.here
            .questions
            .retain(|q| (&q.from, &q.move_id) != (&key.0, &key.1));
        if !self.here.over.contains(&key) {
            self.here.over.push(key);
            if self.here.over.len() > OVER {
                self.here.over.remove(0);
            }
        }
    }

    /// Whether the person said yes to schedules from `from` with as much access as `level`.
    fn may(&self, from: &str, level: HandHolding) -> bool {
        let key = Key::Allowed {
            device: from.to_string(),
        };
        matches!(self.rows.get(&key), Some(Row::Allowed { access, .. }) if !level.more_than(*access))
    }

    fn taken(&self, from: &str, id: &str) -> Option<&Taken> {
        self.rows.values().find_map(|r| match r {
            Row::Taken(t) if t.id == id && t.from == from && t.step != Stay::Ending => Some(t),
            _ => None,
        })
    }
}

impl Workspace {
    /// `schedule`: what another computer asks about a schedule of its.
    pub(crate) fn remote_schedule(
        &mut self,
        req: tr::ScheduleRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<tr::ScheduleReply> {
        self.bots_ensure(cx);
        // Not refusals: nobody can say now what's here.
        if self.schedules.unread {
            self.load_schedules();
        }
        self.bots_are_here()
            .map_err(|e| tr::HostError::other(e.to_string()))?;
        if !self.schedules_ready() {
            return Err(tr::HostError::other("Trek can't read its schedules yet"));
        }
        self.schedules_coming_gone(cx);
        let from = req.from;
        match req.what {
            tr::ScheduleWhat::Ask(ask) => self.schedule_asked(from, ask, cx),
            tr::ScheduleWhat::Take(take) => {
                let id = take.ask.move_id.clone();
                let taken = self.schedule_take_here(&from, *take, cx);
                if taken.is_err() {
                    self.schedules.over(&from, &id);
                }
                taken
            }
            tr::ScheduleWhat::List => Ok(tr::ScheduleReply::List {
                schedules: (self.schedules.rows.values())
                    .filter_map(|r| match r {
                        Row::Taken(t) if t.from == from && t.step != Stay::Ending => {
                            Some(self.schedule_held(t))
                        }
                        _ => None,
                    })
                    .collect(),
            }),
            tr::ScheduleWhat::Pause {
                move_id,
                paused,
                at,
            } => {
                let t = (self.schedules.taken(&from, &move_id).cloned()).ok_or_else(unknown)?;
                // Not one that was heard already, or is older: the person here, or there, may
                // have said something else since.
                if at > t.word {
                    let paused = paused || t.held;
                    if self.bot(&t.bot).is_some_and(|b| b.paused != paused) {
                        self.bot_paused_as(&t.bot, paused, cx);
                    }
                    // Also when it's as asked: saving it may have failed the last time.
                    self.bots_saved_for_certain()
                        .map_err(|e| tr::HostError::other(e.to_string()))?;
                    self.keep_schedule(t.key(), Some(Row::Taken(Taken { word: at, ..t })))
                        .map_err(tr::HostError::other)?;
                }
                self.schedule_says(&from, &move_id)
            }
            tr::ScheduleWhat::Back { move_id } => {
                let Some(t) = self.schedules.taken(&from, &move_id).cloned() else {
                    self.schedules.over(&from, &move_id);
                    return Err(unknown());
                };
                self.schedule_over(t).map_err(tr::HostError::other)?;
                cx.notify();
                self.schedule_leaves(&from, &move_id, "")
            }
            tr::ScheduleWhat::Done { move_id, notes } => {
                self.schedules.over(&from, &move_id);
                let no = Key::No {
                    id: move_id.clone(),
                    device: from.clone(),
                };
                if self.schedules.rows.contains_key(&no) {
                    self.keep_schedule(no, None).map_err(tr::HostError::other)?;
                }
                cx.notify();
                let Some(t) = self.schedules.taken(&from, &move_id).cloned() else {
                    return Ok(tr::ScheduleReply::Done);
                };
                // No new run, from now on.
                self.schedule_over(t).map_err(tr::HostError::other)?;
                let t = (self.schedules.taken(&from, &move_id).cloned()).ok_or_else(unknown)?;
                match notes {
                    Some(had)
                        if self.schedule_running(&t)
                            || self.schedule_taught(&t, &had).is_some() =>
                    {
                        return self.schedule_leaves(&from, &move_id, &had);
                    }
                    Some(_) if self.schedule_nothing_lost(&t) => self.schedule_forget(t, cx),
                    // Its notes can't all be read, or that Trek takes none and doesn't ask again:
                    // what it learned here stays here.
                    _ => self.schedule_ends(t, cx),
                }
                .map_err(tr::HostError::other)?;
                Ok(tr::ScheduleReply::Done)
            }
        }
    }

    fn schedule_says(&self, from: &str, id: &str) -> tr::HostResult<tr::ScheduleReply> {
        let t = self.schedules.taken(from, id).ok_or_else(unknown)?;
        Ok(tr::ScheduleReply::Held(self.schedule_held(t)))
    }

    /// `schedule_says` of one that's on its way back, with the bot's notes unless the other
    /// computer `had` them.
    fn schedule_leaves(
        &self,
        from: &str,
        id: &str,
        had: &str,
    ) -> tr::HostResult<tr::ScheduleReply> {
        let t = self.schedules.taken(from, id).ok_or_else(unknown)?;
        Ok(tr::ScheduleReply::Held(tr::ScheduleHeld {
            memory: self.schedule_taught(t, had),
            ..self.schedule_held(t)
        }))
    }

    /// The notes of `t`'s bot. None: some of them can't be read, or are lost. Saving always leaves
    /// a file, also when the last one is forgotten, so without one nobody can say.
    fn schedule_notes(&self, t: &Taken) -> Option<Vec<String>> {
        let texts = self.bot_memory_whole(&t.bot)?.texts();
        let came_with_none = t.notes == Some(memory::digest(&[]));
        (!texts.is_empty() || came_with_none || memory::is_kept(&t.bot)).then_some(texts)
    }

    /// Whether `t`'s bot can go: it's gone already, or all it remembers is known.
    fn schedule_nothing_lost(&self, t: &Taken) -> bool {
        self.bot(&t.bot).is_none() || self.schedule_notes(t).is_some()
    }

    /// The notes of `t`'s bot, if they aren't those it came with, or those the other computer
    /// `had` from here. None at all is that too: they were forgotten. Not when some couldn't be
    /// read: that computer would take them for forgotten.
    fn schedule_taught(&self, t: &Taken, had: &str) -> Option<Vec<String>> {
        self.bot(&t.bot)?;
        let texts = self.schedule_notes(t)?;
        let now = memory::digest(&texts);
        (t.notes.as_ref() != Some(&now) && now != had).then_some(texts)
    }

    /// Whether a run of `t`'s goes on, or waits for something and goes on then.
    fn schedule_running(&self, t: &Taken) -> bool {
        let goes_on = |id: &String| {
            matches!(
                self.thread_state(id),
                ThreadState::Working | ThreadState::NeedsApproval | ThreadState::Paused
            )
        };
        (self.bot(&t.bot).and_then(|b| b.trek.as_ref()))
            .is_some_and(|t| t.threads.iter().any(goes_on))
    }

    fn schedule_held(&self, t: &Taken) -> tr::ScheduleHeld {
        let bot = self.bot(&t.bot);
        let runs = (bot.and_then(|b| b.trek.as_ref())).map_or(&[][..], |t| &t.threads);
        tr::ScheduleHeld {
            move_id: t.id.clone(),
            bot: t.origin.clone(),
            here: t.step == Stay::Here && bot.is_some(),
            last_run: t.times.last,
            paused: t.held || bot.map_or(t.paused, |b| b.paused),
            held: t.held,
            memory: None,
            problem: self.bots.errors.get(&t.bot).cloned(),
            runs: runs[runs.len().saturating_sub(MAX_RUNS)..].to_vec(),
        }
    }

    /// What device `from` is called here, or, with none by that id, what it says it is.
    fn schedule_computer(&self, from: &str, says: &str) -> String {
        let device = (self.paired_devices().into_iter()).find(|d| d.device_id == from);
        plain(device.as_ref().map_or(says, |d| &d.name), 60)
    }

    /// Whether a schedule could run here, before the person is asked and again as it comes.
    fn schedule_fits(&self, ask: &tr::ScheduleAsk) -> tr::HostResult<Fits> {
        let here = crate::machines::this_name();
        if away::clocks_apart(ask.now, now_ms()) {
            return Err(refuse(format!(
                "The clocks of the two computers are too far apart. Set {here}'s or yours right first."
            )));
        }
        let schedule = Schedule::parse(&ask.schedule).map_err(refuse)?;
        let project = (self.project(&ask.project_id))
            .map(|p| p.path.clone())
            .ok_or_else(|| refuse(format!("That project isn't on {here}")))?;
        let agent = AgentId::from_key(&ask.agent);
        if let Some(why) = Self::bot_refusal(&agent, Some(&project)) {
            return Err(refuse(why));
        }
        if !self.ready_agents().contains(&agent) && !self.agents_still_unknown() {
            return Err(refuse(format!(
                "{} isn't set up on {here}",
                agent.display_name()
            )));
        }
        Ok(Fits {
            project,
            schedule,
            agent,
            access: level(ask.access),
        })
    }

    fn schedule_asked(
        &mut self,
        from: String,
        ask: tr::ScheduleAsk,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<tr::ScheduleReply> {
        let leave = |allowed| Ok(tr::ScheduleReply::Leave { allowed });
        let no = Key::No {
            id: ask.move_id.clone(),
            device: from.clone(),
        };
        let over = (from.clone(), ask.move_id.clone());
        if self.schedules.rows.contains_key(&no) || self.schedules.here.over.contains(&over) {
            return leave(Some(false));
        }
        let fits = self.schedule_fits(&ask)?;
        if self.schedules.may(&from, fits.access) {
            return leave(Some(true));
        }
        let q = Question {
            computer: self.schedule_computer(&from, &ask.computer),
            from,
            bot: plain(&ask.name, 60),
            origin: ask.bot,
            agent: fits.agent.display_name(),
            access: fits.access,
            when: fits.schedule.said(),
            project: self.project_name(&fits.project),
            move_id: ask.move_id,
        };
        let qs = &mut self.schedules.here.questions;
        // One about another bot of that computer's comes first.
        if !qs.iter().any(|o| o.from == q.from && o.origin != q.origin) && !qs.contains(&q) {
            qs.retain(|o| o.from != q.from);
            if qs.len() < QUESTIONS {
                qs.push(q);
            }
            cx.notify();
        }
        leave(None)
    }

    /// What the person here is asked now, if anything.
    pub fn schedule_question(&self) -> Option<Question> {
        self.schedules.here.questions.first().cloned()
    }

    /// Their word: yes holds for that computer's schedules with that access from now on, no for
    /// this one until it's sent again. False: it couldn't be saved, and the question stands.
    pub fn schedule_answer(&mut self, q: &Question, yes: bool, cx: &mut Context<Self>) -> bool {
        // Taken back meanwhile, or changed: what's on screen isn't what's asked any more.
        if !self.schedules.here.questions.contains(q) {
            return true;
        }
        let device = q.from.clone();
        let (key, row) = match yes {
            true => (
                Key::Allowed { device },
                Row::Allowed {
                    name: q.computer.clone(),
                    at: now_ms(),
                    access: q.access,
                },
            ),
            false => {
                let id = q.move_id.clone();
                (Key::No { id, device }, Row::No)
            }
        };
        if let Err(message) = self.keep_schedule(key, Some(row)) {
            cx.emit(crate::workspace::WorkspaceEvent::Failure { message });
            return false;
        }
        self.schedules.here.questions.retain(|o| o != q);
        cx.notify();
        true
    }

    /// The question about `q` was closed: no answer is a no, to that schedule only.
    pub fn schedule_question_closed(&mut self, q: &Question, cx: &mut Context<Self>) {
        self.schedule_answer(q, false, cx);
    }

    /// Take a schedule: its bot is made here, and the row that says this computer runs it is
    /// saved, before the other one hears yes. Any error: it isn't here and won't be.
    fn schedule_take_here(
        &mut self,
        from: &str,
        take: tr::ScheduleTake,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<tr::ScheduleReply> {
        let id = take.ask.move_id.clone();
        if self.schedules.taken(from, &id).is_some() {
            return self.schedule_says(from, &id);
        }
        take.check().map_err(tr::HostError::bad_request)?;
        let key = (from.to_string(), id.clone());
        let access = level(take.ask.access);
        if self.schedules.here.over.contains(&key) || !self.schedules.may(from, access) {
            return Err(refuse("That was given up"));
        }
        let fits = self.schedule_fits(&take.ask)?;
        let here = crate::machines::this_name();
        let theirs =
            |r: &&Row| matches!(r, Row::Taken(t) if t.from == from && t.step != Stay::Ending);
        if self.schedules.rows.values().filter(theirs).count() >= MOST {
            return Err(refuse(format!("{here} runs as many of yours as it can")));
        }
        if Times::zone(&take.zone).is_none() {
            return Err(refuse(format!("{here} doesn't know its time zone")));
        }
        if take.worktree && !crate::workspace::in_repo(Some(&fits.project)) {
            return Err(refuse(format!(
                "That project isn't a git repository on {here}"
            )));
        }
        let Some(rules) = crate::workspace::lineage::from_machines::rules_of(&take.rules) else {
            return Err(refuse(format!(
                "A permission rule that came with it can't be read on {here}: update Trek there"
            )));
        };
        let mut bot = Bot::new(Platform::Trek, &plain(&take.ask.name, 80));
        bot.detail = take.role.clone();
        bot.paused = take.paused;
        bot.avatar = Some(match take.look {
            Some(n) => Avatar::pal(n),
            None => Avatar::for_id(&bot.id),
        });
        // No schedule of its own: an older Trek here would run it as if it were this computer's.
        bot.trek = Some(TrekBot {
            role: take.role,
            instructions: take.instructions,
            agent: Some(fits.agent.key()),
            model: take.model,
            effort: take.effort,
            project: Some(fits.project),
            worktree: take.worktree,
            routine: take.routine,
            access: Some(Access {
                level: fits.access,
                connections: vec![],
                rules,
                before: None,
            }),
            ..Default::default()
        });
        let mut memory = memory::Memory::default();
        let now = now_ms();
        for (n, note) in take.memory.iter().take(memory::MOST_NOTES).enumerate() {
            memory.add(note, None);
            // The newest is said first, so the first is the newest.
            if let Some(added) = memory.notes.get_mut(n) {
                added.at = now - n as i64;
            }
        }
        let row = Taken {
            id: id.clone(),
            bot: bot.id.clone(),
            origin: take.ask.bot,
            from: from.to_string(),
            name: self.schedule_computer(from, &take.ask.computer),
            step: Stay::Coming,
            times: Times {
                schedule: fits.schedule,
                zone: take.zone,
                last: away::last_run(take.last_run, now),
            },
            held: false,
            paused: false,
            word: 0,
            notes: Some(memory::digest(&memory.texts())),
        };
        let failed = |e: String| refuse(e);
        let bot_id = bot.id.clone();
        self.keep_schedule(row.key(), Some(Row::Taken(row.clone())))
            .map_err(failed)?;
        self.bots.bots.push(bot);
        let made = memory::save(&bot_id, &memory)
            .and_then(|()| self.bots_saved_for_certain())
            .map_err(|e| e.to_string())
            .and_then(|()| {
                let key = row.key();
                let row = Taken {
                    step: Stay::Here,
                    ..row.clone()
                };
                self.keep_schedule(key, Some(Row::Taken(row)))
            });
        if let Err(e) = made {
            self.bot_remove_now(&bot_id, cx);
            // Still there, either is cleared up on the next tick.
            if self.bots_saved_for_certain().is_ok() {
                let _ = self.keep_schedule(row.key(), None);
            }
            return Err(failed(e));
        }
        self.bot_note(
            &bot_id,
            format!("Its schedule came from {}", row.name),
            false,
        );
        cx.notify();
        self.schedule_says(from, &id)
    }

    /// This computer runs `t` no more; when it last ran stays until the other one has it.
    fn schedule_over(&mut self, t: Taken) -> Result<(), String> {
        match t.step {
            Stay::Over | Stay::Ending => Ok(()),
            _ => {
                let paused = self.bot(&t.bot).is_some_and(|b| b.paused);
                let over = Taken {
                    step: Stay::Over,
                    paused,
                    ..t
                };
                self.keep_schedule(over.key(), Some(Row::Taken(over)))
            }
        }
    }

    /// No computer is to hear of `t` any more. Its last run ends as it would.
    fn schedule_ends(&mut self, t: Taken, cx: &mut Context<Self>) -> Result<(), String> {
        let ending = Taken {
            step: Stay::Ending,
            ..t
        };
        self.keep_schedule(ending.key(), Some(Row::Taken(ending)))?;
        self.schedules_ended(cx);
        Ok(())
    }

    /// The bots of schedules that ended (`schedule_ends`) go once their runs are over. One that
    /// learned something here stays, with its notes: they're nowhere else.
    fn schedules_ended(&mut self, cx: &mut Context<Self>) {
        let ending: Vec<Taken> = (self.schedules.rows.values())
            .filter_map(|r| match r {
                Row::Taken(t) if t.step == Stay::Ending => Some(t.clone()),
                _ => None,
            })
            .collect();
        for t in ending {
            if self.schedule_running(&t) {
                continue;
            }
            // Forgotten notes are nothing to keep a bot for.
            let taught = |texts: Vec<String>| !texts.is_empty();
            if self.schedule_nothing_lost(&t) && !self.schedule_taught(&t, "").is_some_and(taught) {
                let _ = self.schedule_forget(t, cx);
            } else if self.keep_schedule(t.key(), None).is_ok() {
                let note = format!(
                    "It has no schedule from {} any more. What it learned here is in its memory.",
                    t.name
                );
                self.bot_note(&t.bot, note, false);
            }
            cx.notify();
        }
    }

    /// The person here pauses or resumes bot `id`, which may run another computer's schedule:
    /// that one can't resume what they paused. False: that couldn't be saved.
    pub(in crate::workspace) fn schedule_held_here(
        &mut self,
        id: &str,
        paused: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(t) = self.taken_of(id).filter(|t| t.held != paused).cloned() else {
            return true;
        };
        let held = Taken { held: paused, ..t };
        match self.keep_schedule(held.key(), Some(Row::Taken(held))) {
            Ok(()) => true,
            Err(message) => {
                cx.emit(crate::workspace::WorkspaceEvent::Failure { message });
                false
            }
        }
    }

    /// Forget `t`, its bot with it. The runs' threads stay, as any thread.
    fn schedule_forget(&mut self, t: Taken, cx: &mut Context<Self>) -> Result<(), String> {
        let key = t.key();
        let bot = t.bot.clone();
        self.schedule_over(t)?;
        if self.bot(&bot).is_some() {
            self.bot_remove_now(&bot, cx);
        }
        // With its row gone first, nothing would clear up a bot that came back with a restart.
        self.bots_saved_for_certain().map_err(|e| e.to_string())?;
        if self.schedule_bot_gone(&bot) {
            memory::remove(&bot);
        }
        self.keep_schedule(key, None)
    }

    /// The person removes bot `id` here: the computer it's from hears that it isn't here, and is
    /// asked about the next one it sends.
    pub(super) fn schedule_here_removed(&mut self, id: &str) -> Result<(), String> {
        if let Some(t) = self.taken_of(id).cloned() {
            if t.step == Stay::Ending {
                return self.keep_schedule(t.key(), None);
            }
            let yes = Key::Allowed {
                device: t.from.clone(),
            };
            if self.schedules.rows.contains_key(&yes) {
                self.keep_schedule(yes, None)?;
            }
            return self.schedule_over(t);
        }
        // One that can't be read has nothing to say to that computer: it isn't here.
        let unknown: Vec<Key> = (self.schedules.rows.iter())
            .filter(|(k, r)| {
                **r == Row::Unknown && matches!(k, Key::Taken { bot, .. } if bot == id)
            })
            .map(|(k, _)| k.clone())
            .collect();
        (unknown.into_iter()).try_for_each(|key| self.keep_schedule(key, None))
    }

    /// Trek stopped while one came: the other computer never heard yes, so it isn't here.
    fn schedules_coming_gone(&mut self, cx: &mut Context<Self>) {
        let coming: Vec<Taken> = (self.schedules.rows.values())
            .filter_map(|r| match r {
                Row::Taken(t) if t.step == Stay::Coming => Some(t.clone()),
                _ => None,
            })
            .collect();
        for t in coming {
            let _ = self.schedule_forget(t, cx);
        }
    }

    /// Forget what's here of devices that aren't paired any more, as when they were unpaired
    /// while this couldn't be read or saved. Only while the server says who is.
    fn schedules_unpaired(&mut self, cx: &mut Context<Self>) {
        let Some(remote) = &self.remote else { return };
        let mut paired = remote.handle.devices();
        paired.extend(remote.handle.held_devices());
        let mut gone: Vec<String> = (self.schedules.rows.iter())
            .filter_map(|(k, r)| match (k, r) {
                (_, Row::Taken(t)) if t.step != Stay::Ending => Some(t.from.clone()),
                (Key::Allowed { device } | Key::No { device, .. }, _) => Some(device.clone()),
                _ => None,
            })
            .filter(|id| !paired.iter().any(|d| d.device_id == *id))
            .collect();
        gone.sort();
        gone.dedup();
        for device in gone {
            self.schedules_device_gone(&device, cx);
        }
    }

    /// Device `device` is unpaired: what's here of its schedules ends, and so does the yes.
    pub(crate) fn schedules_device_gone(&mut self, device: &str, cx: &mut Context<Self>) {
        self.schedules.here.questions.retain(|q| q.from != device);
        let taken: Vec<Taken> = (self.schedules.rows.values())
            .filter_map(|r| match r {
                Row::Taken(t) if t.from == device && t.step != Stay::Ending => Some(t.clone()),
                _ => None,
            })
            .collect();
        for t in taken {
            if let Err(message) = self.schedule_ends(t, cx) {
                cx.emit(crate::workspace::WorkspaceEvent::Failure { message });
            }
        }
        let said: Vec<Key> = (self.schedules.rows.keys())
            .filter(|k| {
                matches!(k, Key::Allowed { device: d } | Key::No { device: d, .. } if d == device)
            })
            .cloned()
            .collect();
        for key in said {
            if let Err(message) = self.keep_schedule(key, None) {
                cx.emit(crate::workspace::WorkspaceEvent::Failure { message });
            }
        }
    }

    /// Whether bot `b` runs another computer's schedule that's due.
    pub(in crate::workspace) fn schedule_here_due(&self, b: &Bot, now: i64) -> bool {
        !self.bot_halted(b)
            && (self.taken_of(&b.id)).is_some_and(|t| t.step == Stay::Here && t.times.due(now))
    }

    /// The person here has bot `id` run now, which may run another computer's schedule: what was
    /// due of that is done with it. Not saved, it doesn't run, or it would again when it's due.
    pub(in crate::workspace) fn schedule_ran_now(&mut self, id: &str) -> Result<(), String> {
        let Some(t) = self.taken_of(id).filter(|t| t.step == Stay::Here).cloned() else {
            return Ok(());
        };
        let starts = (self.bot(id).and_then(|b| b.trek.as_ref())).is_some_and(|trek| {
            Self::bot_refusal(&self.bot_agent(trek), trek.project.as_deref()).is_none()
                && self.bot_agent_missing(trek).is_none()
        });
        // It says why it can't, and stays due.
        if !starts {
            return Ok(());
        }
        let last = now_ms().max(t.times.last);
        let times = Times { last, ..t.times };
        let ran = Taken { times, ..t };
        self.keep_schedule(ran.key(), Some(Row::Taken(ran)))
    }

    /// Run what's due of other computers' schedules.
    pub(super) fn schedules_here_tick(&mut self, now: i64, cx: &mut Context<Self>) {
        self.schedules_coming_gone(cx);
        self.schedules_unpaired(cx);
        self.schedules_ended(cx);
        let rows: Vec<Taken> = (self.schedules.rows.values())
            .filter_map(|r| match r {
                Row::Taken(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        for t in rows {
            if t.step != Stay::Here {
                continue;
            }
            // The person here paused it, though the bot's own file may not say so.
            if t.held
                && let Some(b) = self.bot_mut(&t.bot).filter(|b| !b.paused)
            {
                b.paused = true;
                self.bots_save();
                cx.notify();
            }
            let Some(bot) = self.bot(&t.bot).filter(|b| self.schedule_here_due(b, now)) else {
                continue;
            };
            let routine = (bot.trek.as_ref())
                .map(|t| t.routine.clone())
                .unwrap_or_default();
            let id = t.bot.clone();
            let ran = Taken {
                times: Times {
                    // The other computer's clock may be ahead.
                    last: now.max(t.times.last),
                    ..t.times.clone()
                },
                ..t
            };
            let kept = move |ws: &mut Self| ws.keep_schedule(ran.key(), Some(Row::Taken(ran)));
            if self.bot_run_is_had(&id, kept, cx) {
                self.bot_start_thread(&id, &routine, vec![], true, cx);
            }
        }
    }
}
