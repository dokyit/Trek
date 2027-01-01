//! The jobs several agents work on (`crate::team`): each by its lead, and since when it goes on.

use super::{Store, whole};
use anyhow::Result;
use rusqlite::params;

pub(super) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS team_jobs (
  thread_id TEXT PRIMARY KEY, since INTEGER NOT NULL
);";

impl Store {
    /// A job of `lead`'s begins at `since`.
    pub fn open_team_job(&self, lead: &str, since: i64) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO team_jobs (thread_id, since) VALUES (?1, ?2)
                 ON CONFLICT(thread_id) DO UPDATE SET since = excluded.since",
                params![lead, since],
            )?;
            Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lead_has_one_job_and_takes_it_along() {
        let s = Store::in_memory().unwrap();
        s.open_team_job("lead", 1).unwrap();
        s.open_team_job("other", 1).unwrap();
        s.open_team_job("lead", 9).unwrap();
        let mut jobs = s.team_jobs().unwrap();
        jobs.sort();
        assert_eq!(jobs, [("lead".into(), 9), ("other".into(), 1)]);
        s.with(|c| super::super::deleted::clear(c, "lead")).unwrap();
        assert_eq!(s.team_jobs().unwrap().len(), 1);
    }
}
