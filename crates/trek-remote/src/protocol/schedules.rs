//! A bot's schedule run by another of the user's computers (feature `schedules`;
//! `docs/MULTI-MACHINE.md`, "A bot's schedule on another computer").
//!
//! A, where the bot is, asks whether its schedule may come (`ask`: the person at B says yes once
//! for each computer), then asks B to take it (`take`). B decides its runs from then on, until A
//! asks for it back (`back`) and says once it's in place (`done`). Every move has an id A makes
//! up: asking twice with the same one does nothing twice, so an answer that's lost is asked for
//! again. Only the device that sent a schedule is answered for it.

use serde::{Deserialize, Serialize};

use super::{Access, AgentRule, valid_move_id};

/// The longest text that comes with a schedule (its instructions, its memory…), in bytes.
pub const MAX_SCHEDULE_TEXT: usize = 256 * 1024;
/// The most a bot's notes come home as, in bytes: all it can have.
pub const MAX_SCHEDULE_NOTES: usize = 512 * 1024;

/// `schedule`, answered with `schedule` (`ScheduleReply`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleRequest {
    #[serde(flatten)]
    pub what: ScheduleWhat,
    /// The device that asks: the server's word, never the message's.
    #[serde(skip)]
    pub from: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum ScheduleWhat {
    /// Whether a schedule may come here. Answered with `leave`.
    Ask(ScheduleAsk),
    /// Take it: from the answer on, this computer runs it. Answered with `held`; anything else a
    /// server says means it wasn't taken, and won't be.
    Take(Box<ScheduleTake>),
    /// Those of the device that asks. Answered with `list`.
    List,
    Pause {
        move_id: String,
        paused: bool,
        /// When the person said so, in ms: one that comes after a newer one counts no more.
        #[serde(default)]
        at: i64,
    },
    /// Stop it: no new run, and one under way ends as it would. `not_found`: it isn't here, and
    /// won't be.
    Back { move_id: String },
    /// Forget it: the other computer runs it, or nobody does. Answered with `held` while its last
    /// run goes on, and when the bot learned something the other computer hasn't got.
    Done {
        move_id: String,
        /// The bot's notes from here that are in place there, as `held` gave them. None: that Trek
        /// doesn't take any, so what the bot learned stays here.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
    },
}

/// What the person at the other computer is asked about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleAsk {
    /// A UUID, in lower case, that A makes up for the move.
    pub move_id: String,
    /// The computer it's on, and the bot, by name.
    pub computer: String,
    pub name: String,
    /// The bot, by its id there.
    pub bot: String,
    /// When it runs, as it's typed: "mondays 09:00".
    pub schedule: String,
    pub project_id: String,
    pub agent: String,
    /// The access level its runs would have.
    pub access: Access,
    /// The asking computer's clock, in ms: two that are far apart can't tell what's due.
    pub now: i64,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleTake {
    #[serde(flatten)]
    pub ask: ScheduleAsk,
    /// The time zone `ask.schedule` is in ("Europe/Berlin").
    pub zone: String,
    /// When it last ran, or was set up, in ms.
    pub last_run: i64,
    /// What each run is asked.
    pub routine: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub instructions: String,
    /// What the bot remembers, a note each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub memory: Vec<String>,
    /// Which of Trek's characters it looks like.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// Each run works in a git worktree of its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub worktree: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub paused: bool,
    /// The bot's own rules, and the other computer's that ask or refuse.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<AgentRule>,
}

impl std::fmt::Debug for ScheduleTake {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Not what the bot is told or remembers.
        f.debug_struct("ScheduleTake")
            .field("ask", &self.ask)
            .field("zone", &self.zone)
            .field("last_run", &self.last_run)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum ScheduleReply {
    /// The person's word: yes, no, or none yet (ask again).
    Leave {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        allowed: Option<bool>,
    },
    Held(ScheduleHeld),
    List {
        schedules: Vec<ScheduleHeld>,
    },
    /// It's forgotten here.
    Done,
}

/// How a schedule goes on the computer that has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleHeld {
    pub move_id: String,
    /// The bot it's of, on the computer it's from.
    pub bot: String,
    /// It runs here. Not: it was stopped to go back, or removed here.
    pub here: bool,
    pub last_run: i64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub paused: bool,
    /// By the person here: the other computer can't resume it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub held: bool,
    /// Why it isn't running as it should.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// Its newest runs, by thread.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<String>,
    /// All the bot's notes, newest first, once it's on its way back and learned something here:
    /// text of the bot's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<Vec<String>>,
}

impl ScheduleAsk {
    fn check(&self) -> Result<(), String> {
        if !valid_move_id(&self.move_id) {
            return Err("A move's id is a UUID in lower case".into());
        }
        let short = [
            &self.computer,
            &self.name,
            &self.bot,
            &self.schedule,
            &self.agent,
        ];
        if self.name.trim().is_empty() || short.iter().any(|s| s.len() > 400) {
            return Err("That name is empty or too long".into());
        }
        Ok(())
    }
}

impl ScheduleTake {
    /// Whether it can be taken. Only for one that wasn't yet: asked for again, a schedule that's
    /// here already is here, whatever the message says now.
    pub fn check(&self) -> Result<(), String> {
        self.ask.check()?;
        let long = [&self.routine, &self.role, &self.instructions];
        let memory: usize = self.memory.iter().map(String::len).sum();
        if long.iter().any(|s| s.len() > MAX_SCHEDULE_TEXT) || memory > MAX_SCHEDULE_NOTES {
            return Err("Its instructions are too long to go along".into());
        }
        if self.routine.trim().is_empty() || self.ask.bot.is_empty() {
            return Err("A schedule needs something to do".into());
        }
        Ok(())
    }
}

impl ScheduleRequest {
    /// Whether it can be answered at all; a `take` has more to check (`ScheduleTake::check`).
    pub fn check(&self) -> Result<(), String> {
        let id = match &self.what {
            ScheduleWhat::Ask(ask) => return ask.check(),
            ScheduleWhat::List => return Ok(()),
            ScheduleWhat::Take(take) => &take.ask.move_id,
            ScheduleWhat::Pause { move_id, .. }
            | ScheduleWhat::Back { move_id }
            | ScheduleWhat::Done { move_id, .. } => move_id,
        };
        match valid_move_id(id) {
            true => Ok(()),
            false => Err("A move's id is a UUID in lower case".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0b9d4c1e-5a51-4a0e-9d86-0c7f1a2b3c4d";

    fn take() -> ScheduleTake {
        ScheduleTake {
            ask: ScheduleAsk {
                move_id: ID.into(),
                computer: "Laptop".into(),
                name: "Dead code".into(),
                bot: "quill".into(),
                schedule: "mondays 09:00".into(),
                project_id: "p".into(),
                agent: "claude-code".into(),
                access: Access::Supervised,
                now: 5,
            },
            zone: "Europe/Berlin".into(),
            last_run: 1,
            routine: "Look for dead code".into(),
            role: String::new(),
            instructions: "the private way of doing it".into(),
            memory: vec![],
            look: None,
            model: None,
            effort: None,
            worktree: true,
            paused: false,
            rules: vec![],
        }
    }

    fn check(what: ScheduleWhat) -> Result<(), String> {
        let from = String::new();
        ScheduleRequest { what, from }.check()
    }

    #[test]
    fn a_schedule_is_checked_before_anything_is_done() {
        assert_eq!(take().check(), Ok(()));
        let wrong = |f: &dyn Fn(&mut ScheduleTake)| {
            let mut t = take();
            f(&mut t);
            t.check().is_err()
        };
        assert!(wrong(&|t| t.ask.move_id = "../x".into()));
        assert!(wrong(&|t| t.ask.name = " ".into()));
        assert!(wrong(&|t| t.ask.computer = "x".repeat(401)));
        assert!(wrong(&|t| t.routine = " ".into()));
        assert!(wrong(
            &|t| t.instructions = "x".repeat(MAX_SCHEDULE_TEXT + 1)
        ));
        // All the notes a bot can have go along.
        assert!(!wrong(
            &|t| t.memory = vec!["x".repeat(MAX_SCHEDULE_NOTES / 2); 2]
        ));
        assert!(wrong(
            &|t| t.memory = vec!["x".repeat(MAX_SCHEDULE_NOTES / 2 + 1); 2]
        ));
        let id = || "nope".to_string();
        assert!(check(ScheduleWhat::Back { move_id: id() }).is_err());
        // Whoever took it before says so, whatever is wrong with it now.
        let mut again = take();
        again.routine = "x".repeat(MAX_SCHEDULE_TEXT + 1);
        assert!(check(ScheduleWhat::Take(Box::new(again.clone()))).is_ok());
        again.ask.move_id = id();
        assert!(check(ScheduleWhat::Take(Box::new(again))).is_err());
        assert!(check(ScheduleWhat::List).is_ok());
    }

    #[test]
    fn what_a_bot_is_told_stays_out_of_logs() {
        assert!(!format!("{:?}", take()).contains("private"));
    }
}
