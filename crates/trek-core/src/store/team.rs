//! The jobs several agents work on (`crate::team`): each by its lead, and since when it goes on,
//! and every thread that was given work on one.

use super::{Store, whole};
use anyhow::Result;
use rusqlite::params;

pub(super) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS team_jobs (
  thread_id TEXT PRIMARY KEY, since INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS team_members (
  thread_id TEXT PRIMARY KEY, lead_id TEXT NOT NULL, at INTEGER NOT NULL, until INTEGER,
  halted INTEGER NOT NULL DEFAULT 0
);";

/// A thread on a job: whose, since when it works on it, and till when, if it has left it (unix
/// ms). From before the job began, it was on an earlier one of that lead's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamMember {
    pub thread: String,
    pub lead: String,
    pub at: i64,
    pub until: Option<i64>,
    /// The user stopped it with everyone on the job before it was done, and it has had nothing to
    /// do since.
    pub halted: bool,
}

impl Store {
    /// A job of `lead`'s begins at `since`: the board of the one before is cleared.
    pub fn open_team_job(&self, lead: &str, since: i64) -> Result<()> {
        self.with(|c| {
            let tx = c.unchecked_transaction()?;
            super::team_posts::clear(&tx, lead)?;
            tx.execute(
                "INSERT INTO team_jobs (thread_id, since) VALUES (?1, ?2)
                 ON CONFLICT(thread_id) DO UPDATE SET since = excluded.since",
                params![lead, since],
            )?;
            tx.commit()
        })
    }

    /// Every lead with a job, and since when.
    pub fn team_jobs(&self) -> Result<Vec<(String, i64)>> {
        self.with(|c| {
            let mut st = c.prepare("SELECT thread_id, since FROM team_jobs")?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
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
        self.with(|c| {
            c.execute(
                "INSERT OR REPLACE INTO team_members (thread_id, lead_id, at, until, halted)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![m.thread, m.lead, m.at, m.until, m.halted],
            )?;
            Ok(())
        })
    }

    /// Every thread that was on a job, in the order they came to it.
    pub fn team_members(&self) -> Result<Vec<TeamMember>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT thread_id, lead_id, at, until, halted FROM team_members ORDER BY at, rowid",
            )?;
            let rows = st.query_map([], |r| {
                Ok(TeamMember {
                    thread: r.get(0)?,
                    lead: r.get(1)?,
                    at: r.get(2)?,
                    until: r.get(3)?,
                    halted: r.get(4)?,
                })
            })?;
            whole(rows, "who works on a job")
        })
    }
}
