//! Each thread's context as its agent last reported it: only a running session reports, and a
//! thread not run since launch would read as empty until it does.

use super::Store;
use anyhow::Result;
use rusqlite::{OptionalExtension as _, params};

pub(super) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS thread_context (
  thread_id TEXT PRIMARY KEY, used INTEGER NOT NULL, window INTEGER NOT NULL
);";

impl Store {
    /// The tokens `thread`'s context held and its window, as last reported.
    pub fn context(&self, thread: &str) -> Result<Option<(u64, u64)>> {
        self.with(|c| {
            c.query_row(
                "SELECT used, window FROM thread_context WHERE thread_id = ?1",
                [thread],
                |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64)),
            )
            .optional()
        })
    }

    /// Keep `thread`'s latest report: `used` tokens of a `window`.
    pub fn set_context(&self, thread: &str, used: u64, window: u64) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT OR REPLACE INTO thread_context (thread_id, used, window) VALUES (?1, ?2, ?3)",
                params![thread, used as i64, window as i64],
            )?;
            Ok(())
        })
    }
}
