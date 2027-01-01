//! The jobs several agents work on (`crate::team`): each by its lead, and since when it goes on.

use super::{Store, whole};
use anyhow::Result;
use rusqlite::params;

pub(super) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS team_jobs (
  thread_id TEXT PRIMARY KEY, since INTEGER NOT NULL
);";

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
}
