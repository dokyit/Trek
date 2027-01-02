//! Each thread's list of steps as its agent last said it (`crate::steps`), for after a restart.

use super::Store;
use crate::steps::Steps;
use anyhow::Result;
use rusqlite::{OptionalExtension as _, params};

pub(super) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS thread_steps (
  thread_id TEXT PRIMARY KEY, data TEXT NOT NULL
);";

impl Store {
    /// `thread`'s list, with nothing on it under way: what its agent was on ended with the turn.
    /// (One that can't be read is as good as none: the agent sends it again.)
    pub fn steps(&self, thread: &str) -> Result<Option<Steps>> {
        let data: Option<String> = self.with(|c| {
            c.query_row(
                "SELECT data FROM thread_steps WHERE thread_id = ?1",
                [thread],
                |r| r.get(0),
            )
            .optional()
        })?;
        let mut steps: Option<Steps> = data.and_then(|d| serde_json::from_str(&d).ok());
        if let Some(s) = &mut steps {
            s.rest();
        }
        Ok(steps)
    }

    pub fn set_steps(&self, thread: &str, steps: &Steps) -> Result<()> {
        let data = serde_json::to_string(steps)?;
        self.with(|c| {
            c.execute(
                "INSERT OR REPLACE INTO thread_steps (thread_id, data) VALUES (?1, ?2)",
                params![thread, data],
            )?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steps::{Change, Said, Stands, State};

    #[test]
    fn a_list_comes_back_with_nothing_under_way() {
        let store = Store::in_memory().unwrap();
        assert_eq!(store.steps("t").unwrap(), None);
        let mut steps = Steps::default();
        let said = |text: &str, state| Said {
            id: None,
            text: text.into(),
            state,
        };
        let list = vec![said("A", State::Done), said("B", State::Active)];
        steps.apply("codex", Change::All(list), 5);
        store.set_steps("t", &steps).unwrap();
        let back = store.steps("t").unwrap().unwrap();
        assert_eq!(back.stands(false), Stands::Done(1));
        assert_eq!(back.steps[1].began, None);
        assert_eq!(back.steps.len(), 2);
        store
            .with(|c| c.execute("UPDATE thread_steps SET data = '{'", []))
            .unwrap();
        assert_eq!(store.steps("t").unwrap(), None);
    }
}
