//! The jobs several agents work on (`crate::team`): each by its lead, and since when it goes on,
//! and every thread that was given work on one.

use super::unread::json;
use super::{Store, whole};
use anyhow::Result;
use rusqlite::params;

pub(super) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS team_jobs (
  thread_id TEXT PRIMARY KEY, since INTEGER NOT NULL, stopped INTEGER
);
CREATE TABLE IF NOT EXISTS team_members (
  thread_id TEXT PRIMARY KEY, lead_id TEXT NOT NULL, at INTEGER NOT NULL, until INTEGER,
  halted INTEGER NOT NULL DEFAULT 0, turn INTEGER, stopping INTEGER NOT NULL DEFAULT 0,
  earlier TEXT NOT NULL DEFAULT '[]'
);
CREATE TABLE IF NOT EXISTS team_hushed (thread_id TEXT PRIMARY KEY);";

/// A thread on a job: whose, since when it works on it, and till when, if it has left it (unix
/// ms). From before the job began, it was on an earlier one of that lead's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamMember {
    pub thread: String,
    pub lead: String,
    pub at: i64,
    pub until: Option<i64>,
    /// When it was on the same job before, and had left it: from and till.
    pub earlier: Vec<(i64, i64)>,
    /// The user stopped it with everyone on the job before it was done, and it has had nothing to
    /// do since.
    pub halted: bool,
    /// The turn it was on then, for one on another computer: when that began, by its clock.
    pub turn: Option<i64>,
    /// That computer hasn't shown yet that the stop got there.
    pub stopping: bool,
}

/// A job several agents work on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamJob {
    pub lead: String,
    /// Since when it goes on (unix ms).
    pub since: i64,
    /// When the user stopped everyone on it, if nothing was started on it since.
    pub stopped: Option<i64>,
}

impl Store {
    /// A job of `lead`'s begins at `since`: the board of the one before is cleared.
    pub fn open_team_job(&self, lead: &str, since: i64) -> Result<()> {
        self.with(|c| {
            let tx = c.unchecked_transaction()?;
            super::team_posts::clear(&tx, lead)?;
            tx.execute(
                "INSERT INTO team_jobs (thread_id, since) VALUES (?1, ?2)
                 ON CONFLICT(thread_id) DO UPDATE SET since = excluded.since, stopped = NULL",
                params![lead, since],
            )?;
            tx.commit()
        })
    }

    /// Keep when everyone on `lead`'s job was stopped, or that something was started on it since.
    pub fn stop_team_job(&self, lead: &str, stopped: Option<i64>) -> Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE team_jobs SET stopped = ?2 WHERE thread_id = ?1",
                params![lead, stopped],
            )?;
            Ok(())
        })
    }

    /// Every job, each by its lead.
    pub fn team_jobs(&self) -> Result<Vec<TeamJob>> {
        self.with(|c| {
            let mut st = c.prepare("SELECT thread_id, since, stopped FROM team_jobs")?;
            let rows = st.query_map([], |r| {
                Ok(TeamJob {
                    lead: r.get(0)?,
                    since: r.get(1)?,
                    stopped: r.get(2)?,
                })
            })?;
            whole(rows, "a job run by several agents")
        })
    }

    /// `lead` leads no job any more: it works on another's. Its board goes.
    pub fn drop_team_job(&self, lead: &str) -> Result<()> {
        self.with(|c| {
            let tx = c.unchecked_transaction()?;
            super::team_posts::clear(&tx, lead)?;
            tx.execute("DELETE FROM team_jobs WHERE thread_id = ?1", [lead])?;
            tx.commit()
        })
    }

    /// Keep that a thread is on a job, or has left it. It's on one at a time.
    pub fn keep_team_member(&self, m: &TeamMember) -> Result<()> {
        let earlier = serde_json::to_string(&m.earlier)?;
        self.with(|c| {
            c.execute(
                "INSERT OR REPLACE INTO team_members
                 (thread_id, lead_id, at, until, halted, earlier, turn, stopping)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    m.thread, m.lead, m.at, m.until, m.halted, earlier, m.turn, m.stopping
                ],
            )?;
            Ok(())
        })
    }

    /// Keep whether thread `id` was stopped with everyone on its job and hasn't been written to
    /// since: no answer to what it had sent wakes it.
    pub fn hush(&self, id: &str, hushed: bool) -> Result<()> {
        self.with(|c| {
            c.execute(
                match hushed {
                    true => "INSERT OR IGNORE INTO team_hushed (thread_id) VALUES (?1)",
                    false => "DELETE FROM team_hushed WHERE thread_id = ?1",
                },
                [id],
            )?;
            Ok(())
        })
    }

    /// Every thread that was stopped so.
    pub fn hushed(&self) -> Result<Vec<String>> {
        self.with(|c| {
            let mut st = c.prepare("SELECT thread_id FROM team_hushed")?;
            let rows = st.query_map([], |r| r.get(0))?;
            whole(rows, "a thread stopped with its job")
        })
    }

    /// Every thread that was on a job, in the order they came to it.
    pub fn team_members(&self) -> Result<Vec<TeamMember>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT thread_id, lead_id, at, until, halted, earlier, turn, stopping
                 FROM team_members ORDER BY at, rowid",
            )?;
            let rows = st.query_map([], |r| {
                Ok(TeamMember {
                    thread: r.get(0)?,
                    lead: r.get(1)?,
                    at: r.get(2)?,
                    until: r.get(3)?,
                    halted: r.get(4)?,
                    earlier: json(r, 5)?,
                    turn: r.get(6)?,
                    stopping: r.get(7)?,
                })
            })?;
            whole(rows, "who works on a job")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_was_on_a_job_and_when_is_kept() {
        let s = Store::in_memory().unwrap();
        let m = TeamMember {
            thread: "a".into(),
            lead: "lead".into(),
            at: 30,
            until: None,
            earlier: vec![(1, 5), (9, 20)],
            halted: true,
            turn: Some(7),
            stopping: true,
        };
        s.keep_team_member(&m).unwrap();
        assert_eq!(s.team_members().unwrap(), [m]);
        for _ in 0..2 {
            s.hush("a", true).unwrap();
        }
        s.hush("b", true).unwrap();
        s.hush("b", false).unwrap();
        assert_eq!(s.hushed().unwrap(), ["a"]);
        s.with(|c| super::super::deleted::clear(c, "a")).unwrap();
        assert!(s.hushed().unwrap().is_empty() && s.team_members().unwrap().is_empty());
        // When they were all stopped goes with the job's next start, and with the next job.
        let stopped = || s.team_jobs().unwrap()[0].stopped;
        s.open_team_job("lead", 1).unwrap();
        s.stop_team_job("lead", Some(5)).unwrap();
        assert_eq!(stopped(), Some(5));
        s.stop_team_job("lead", None).unwrap();
        assert_eq!(stopped(), None);
        s.stop_team_job("lead", Some(6)).unwrap();
        s.open_team_job("lead", 9).unwrap();
        assert_eq!(stopped(), None);
    }
}
