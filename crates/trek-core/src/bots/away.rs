//! A bot's schedule on another of the user's computers: which of the two runs it, and what each
//! does next (`docs/MULTI-MACHINE.md`, "A bot's schedule on another computer").
//!
//! One computer decides a run at any moment: never a vote, and never "whoever is awake". The
//! computer the bot is on writes down that its schedule is going before it asks the other one to
//! take it ([`Sent`]); the other one writes down that it has it before it says so ([`Taken`]).
//! An answer that's lost is asked for again with the same id, which does nothing twice. What
//! neither can say leaves the schedule running nowhere rather than twice.
//!
//! These records say where a schedule is, whatever a bot's own file says: that one is copied and
//! put back in ways these aren't (`super::store`).

use super::Schedule;
use crate::HandHolding;
use chrono::{DateTime, TimeZone as _};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use trek_i18n::said;

/// How far two computers' clocks may be apart, in ms, for one to run the other's schedule.
pub const CLOCKS_APART: i64 = 10 * 60 * 1000;

/// A last run as another computer's clock had it, at `now` here: that clock may be ahead by
/// [`CLOCKS_APART`], and cutting it to now would make the same run due again. Later than that
/// isn't true, and would hold up the next one.
pub fn last_run(last: i64, now: i64) -> i64 {
    last.min(now.saturating_add(CLOCKS_APART))
}

/// The most of a schedule's runs a computer names to the one it's from, the newest.
pub const MAX_RUNS: usize = 20;

/// A row of the store's `schedules`, under [`Key`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Row {
    Sent(Sent),
    Taken(Taken),
    /// The person here said yes to schedules from a computer, with this access or less.
    Allowed {
        name: String,
        at: i64,
        #[serde(default = "least")]
        access: HandHolding,
    },
    /// The person here said no to one.
    No,
    /// Written by a later Trek, or damaged.
    #[serde(other)]
    Unknown,
}

fn least() -> HandHolding {
    HandHolding::Supervised
}

impl Row {
    pub fn read(data: &str) -> Row {
        serde_json::from_str(data).unwrap_or(Row::Unknown)
    }
}

/// What a row is of. It says which bot even when the row can't be read, so that one's schedule
/// waits and no other's does.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Key {
    /// Bot `bot`'s schedule went to another computer, as move `id`.
    Sent { bot: String, id: String },
    /// Bot `bot` here runs the schedule of move `id`.
    Taken { bot: String, id: String },
    /// The paired device `device` may have its schedules run here.
    Allowed { device: String },
    /// Move `id` of the paired device `device` may not come.
    No { id: String, device: String },
}

impl Key {
    pub fn text(&self) -> String {
        match self {
            Key::Sent { bot, id } => format!("sent:{bot}:{id}"),
            Key::Taken { bot, id } => format!("taken:{bot}:{id}"),
            Key::Allowed { device } => format!("allowed:{device}"),
            Key::No { id, device } => format!("no:{id}:{device}"),
        }
    }

    pub fn read(text: &str) -> Option<Key> {
        let (kind, rest) = text.split_once(':')?;
        let two = || {
            let (bot, id) = rest.split_once(':')?;
            Some((bot.to_string(), id.to_string()))
        };
        match kind {
            "sent" => two().map(|(bot, id)| Key::Sent { bot, id }),
            "taken" => two().map(|(bot, id)| Key::Taken { bot, id }),
            "allowed" => Some(Key::Allowed {
                device: rest.to_string(),
            }),
            "no" => two().map(|(id, device)| Key::No { id, device }),
            _ => None,
        }
    }
}

/// When a schedule runs, wherever it does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Times {
    pub schedule: Schedule,
    /// The time zone it was made in ("Europe/Berlin"): 09:00 stays 09:00 there.
    pub zone: String,
    /// When it last ran, or was set up, in ms.
    pub last: i64,
}

impl Times {
    /// The zone's name read, if this Trek knows it.
    pub fn zone(name: &str) -> Option<Tz> {
        name.parse().ok()
    }

    fn at(&self, ms: i64) -> Option<DateTime<Tz>> {
        Self::zone(&self.zone)?.timestamp_millis_opt(ms).single()
    }

    /// When it runs next, in ms. However many were missed, that's one.
    pub fn next(&self) -> Option<i64> {
        let next = self.schedule.next_after(self.at(self.last)?);
        Some(next.timestamp_millis())
    }

    pub fn due(&self, now: i64) -> bool {
        self.next().is_some_and(|n| n <= now)
    }

    /// Whether its time came round in the last few minutes, however often it did before without a
    /// run. That's less than the time between two looks for a computer that sleeps (`look_again`
    /// in trek-remote's client): each time has it looked for once at most.
    pub fn just_due(&self, now: i64) -> bool {
        const LATELY_MS: i64 = 290_000;
        if let Schedule::Hours { .. } = self.schedule {
            // Counted from its last run.
            let every = self.next().map_or(0, |next| next - self.last);
            let since = now - self.last;
            return every > 0 && since >= every && since % every < LATELY_MS;
        }
        let last = self.last.max(now - LATELY_MS);
        Self {
            last,
            ..self.clone()
        }
        .due(now)
    }
}

/// What a bot's own file keeps of its schedule while another computer runs it, to put back when
/// its row can't be read. A Trek that doesn't know of rows doesn't run it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Was {
    pub schedule: Schedule,
    pub zone: String,
}

/// A bot's schedule that went from here to another computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    /// The move's id, which this computer makes up.
    pub id: String,
    /// The bot here.
    pub bot: String,
    /// The computer, and its name as it went.
    pub host: String,
    pub name: String,
    pub step: Step,
    #[serde(flatten)]
    pub times: Times,
    /// It's paused there.
    #[serde(default)]
    pub paused: bool,
    /// By the person there, who alone resumes it there.
    #[serde(default)]
    pub held: bool,
    /// The last the person said here about pausing it, while that computer is still to hear.
    #[serde(default)]
    pub pause: Option<bool>,
    /// When they said it, in ms: that computer goes by the newest.
    #[serde(default)]
    pub word: i64,
    /// Its newest runs: threads there.
    #[serde(default)]
    pub runs: Vec<String>,
    /// The bot's notes here as they were when that computer's were last the same
    /// (`memory::digest`). `None`: nobody can say, so theirs never take the place of these.
    #[serde(default)]
    pub notes: Option<String>,
    /// That computer's notes that have been taken in here.
    #[serde(default)]
    pub had: Option<String>,
    /// Why it isn't running there as it should, in that computer's words.
    #[serde(default)]
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// The person there is asked whether it may come. It runs here meanwhile.
    Asking,
    /// That computer is asked to take it, and may have.
    Going,
    There,
    /// It's asked back, and that computer may still run it.
    Returning,
    /// That computer hasn't got it any more. It runs nowhere until the person says where.
    Lost,
    /// It's home (or its bot is gone), and that computer is still to hear so.
    Owed,
}

impl Step {
    /// Whether this computer decides its runs.
    pub fn runs_here(self) -> bool {
        matches!(self, Step::Asking | Step::Owed)
    }

    /// Whether it's between the two: nothing runs it until the other computer answers.
    pub fn on_its_way(self) -> bool {
        matches!(self, Step::Going | Step::Returning)
    }
}

/// What a computer is asked about a schedule sent to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// Whether it may come.
    Leave,
    /// Take it.
    Take,
    /// How it goes there.
    State,
    /// Pause it (or not), as the person said at this time.
    Pause(bool, i64),
    /// Stop it, and say when it last ran.
    Back,
    /// Forget it, once its last run is over and what the bot learned is here.
    Done,
}

/// What a computer that has a schedule from another one says of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    /// It runs there. Not: it was stopped to go back, or removed there.
    pub here: bool,
    /// When it last ran (or was set up), by that computer's clock.
    pub last: i64,
    pub paused: bool,
    /// By the person there.
    pub held: bool,
    pub problem: Option<String>,
    pub runs: Vec<String>,
    /// The bot's notes there, if it learned something and it's on its way back.
    pub notes: Option<Vec<String>>,
}

/// An answer to what [`Sent::ask`] asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// The person there said yes or no, or hasn't yet.
    Leave(Option<bool>),
    Said(Said),
    /// That computer knows nothing of it.
    Missing,
    /// It won't, and nothing changed there.
    Refused(String),
    /// It has forgotten it.
    Forgotten,
}

/// What an answer makes of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Then {
    /// Nothing new.
    Same,
    /// Keep this.
    Keep(Sent),
    /// It runs here from now on.
    Home(Home),
    /// It does already. That computer still finishes a run, or the bot learned something there
    /// since.
    Since {
        runs: Vec<String>,
        notes: Option<Vec<String>>,
    },
    /// It never left, for this reason.
    Stayed(Option<trek_i18n::Said>),
    /// Nothing is left to do.
    Forget,
}

/// What comes back with a schedule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Home {
    /// Its last run.
    pub last: i64,
    pub paused: bool,
    pub runs: Vec<String>,
    pub notes: Option<Vec<String>>,
    /// It never went, for this reason.
    pub why: Option<trek_i18n::Said>,
}

impl Sent {
    pub fn key(&self) -> Key {
        Key::Sent {
            bot: self.bot.clone(),
            id: self.id.clone(),
        }
    }

    pub fn ask(&self) -> Ask {
        match (self.step, self.pause) {
            (Step::Asking, _) => Ask::Leave,
            (Step::Going, _) => Ask::Take,
            (Step::There, Some(on)) => Ask::Pause(on, self.word),
            (Step::There | Step::Lost, _) => Ask::State,
            (Step::Returning, _) => Ask::Back,
            (Step::Owed, _) => Ask::Done,
        }
    }

    /// What that computer's `answer` to `asked` means at `now`. One to a question that isn't
    /// asked any more says nothing.
    pub fn heard(&self, asked: Ask, answer: Answer, now: i64) -> Then {
        if asked != self.ask() {
            return Then::Same;
        }
        let last = |s: &Said| last_run(s.last, now).max(last_run(self.times.last, now));
        // With its bot gone there, that computer can't name them any more.
        let runs = |s: &Said| match s.runs.is_empty() {
            true => self.runs.clone(),
            false => s.runs.clone(),
        };
        let there = |s: Said| {
            let last = last(&s);
            let mut new = self.clone();
            new.step = Step::There;
            new.times.last = last;
            // Heard. Whatever it is there now, the person there may have said since.
            if matches!(asked, Ask::Pause(..)) {
                new.pause = None;
            }
            (new.paused, new.held) = (s.paused, s.held);
            new.problem = s.problem;
            new.runs = s.runs;
            match new == *self {
                true => Then::Same,
                false => Then::Keep(new),
            }
        };
        let at = |step| {
            Then::Keep(Sent {
                step,
                ..self.clone()
            })
        };
        let stays = |why: trek_i18n::Said| {
            Then::Home(Home {
                why: Some(why),
                ..self.as_known(now)
            })
        };
        match (self.step, answer) {
            (Step::Asking, Answer::Leave(Some(true))) => at(Step::Going),
            (Step::Asking, Answer::Leave(Some(false))) => {
                Then::Stayed(Some(said!("bot-schedule-refused", computer = &self.name)))
            }
            (Step::Asking, Answer::Refused(why)) => Then::Stayed(Some(why.into())),
            (Step::Asking, _) => Then::Same,
            (Step::Going | Step::There | Step::Lost, Answer::Said(s)) if s.here => there(s),
            (Step::Going, Answer::Refused(why)) => stays(why.into()),
            (Step::Going, Answer::Missing) => stays(said!("bot-schedule-not-gone")),
            (Step::Going | Step::There, Answer::Said(s)) => {
                let last = last(&s);
                let mut new = self.clone();
                new.step = Step::Lost;
                new.times.last = last;
                (new.paused, new.held) = (s.paused, s.held);
                Then::Keep(new)
            }
            (Step::There, Answer::Missing) => at(Step::Lost),
            // Asked back, it's stopped there or was never there: here it goes on.
            (Step::Returning, Answer::Said(s)) if !s.here => Then::Home(Home {
                last: last(&s),
                paused: self.pause.unwrap_or(s.paused),
                runs: runs(&s),
                notes: s.notes,
                why: None,
            }),
            (Step::Returning, Answer::Missing) => Then::Home(self.as_known(now)),
            (Step::Owed, Answer::Forgotten | Answer::Missing) => Then::Forget,
            (Step::Owed, Answer::Said(s)) if s.notes.is_some() || runs(&s) != self.runs => {
                Then::Since {
                    runs: runs(&s),
                    notes: s.notes,
                }
            }
            (_, Answer::Refused(why)) if self.problem.as_ref() != Some(&why) => Then::Keep(Sent {
                problem: Some(why),
                ..self.clone()
            }),
            _ => Then::Same,
        }
    }

    /// Home without a word from that computer: as it was last known.
    pub fn as_known(&self, now: i64) -> Home {
        Home {
            last: last_run(self.times.last, now),
            paused: self.pause.unwrap_or(self.paused),
            runs: self.runs.clone(),
            notes: None,
            why: None,
        }
    }

    /// The person said here, at `now`, whether it's paused. Kept until that computer has heard,
    /// also when it's as they want it: an older word may still be on its way there.
    pub fn told(&self, paused: bool, now: i64) -> Sent {
        Sent {
            pause: Some(paused),
            word: now.max(self.word + 1),
            ..self.clone()
        }
    }

    /// The person wants it here again. What it's to be then; `None`: it's on its way already.
    pub fn home(&self, now: i64) -> Option<Then> {
        Some(match self.step {
            // It never left; that computer is to stop asking.
            Step::Asking => Then::Stayed(None),
            Step::Going | Step::There => Then::Keep(Sent {
                step: Step::Returning,
                problem: None,
                ..self.clone()
            }),
            Step::Lost => Then::Home(self.as_known(now)),
            Step::Returning | Step::Owed => return None,
        })
    }
}

/// Another computer's schedule, run by a bot here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Taken {
    /// The move's id, which the other computer made up.
    pub id: String,
    /// The bot here, and the one there it's of.
    pub bot: String,
    pub origin: String,
    /// The device it came from (as this computer knows it), and its name.
    pub from: String,
    pub name: String,
    pub step: Stay,
    #[serde(flatten)]
    pub times: Times,
    /// The person here paused it: the other computer can't resume it.
    #[serde(default)]
    pub held: bool,
    /// Whether it was paused as it stopped here: its bot may be gone before that's heard there.
    #[serde(default)]
    pub paused: bool,
    /// When the person there last said whether it's paused, of what was heard here, in ms.
    #[serde(default)]
    pub word: i64,
    /// The bot's notes as they came (`memory::digest`).
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stay {
    /// Its bot is being made: Trek stopping now, it was never taken.
    Coming,
    /// This computer decides its runs.
    Here,
    /// Stopped, on its way back or removed here: the other computer is still to hear when it
    /// last ran.
    Over,
    /// Stopped, and no computer is to hear any more: its bot goes once its last run is over.
    Ending,
}

impl Taken {
    pub fn key(&self) -> Key {
        Key::Taken {
            bot: self.bot.clone(),
            id: self.id.clone(),
        }
    }
}

/// Why schedules can't be told apart in time from a computer whose clock says `theirs`.
pub fn clocks_apart(theirs: i64, ours: i64) -> bool {
    theirs.abs_diff(ours) > CLOCKS_APART as u64
}

#[cfg(test)]
mod tests;
