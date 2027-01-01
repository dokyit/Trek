//! What a restart leaves for the next launch: the turns it cut off (`crate::interrupted`), and
//! messages not sent yet, which otherwise live only in the composer and go with the process.

use super::unread::json;
use super::{Item, Lost, Store, spare_key, whole};
use crate::interrupted::Interrupted;
use anyhow::Result;
use rusqlite::params;
use std::path::PathBuf;

pub(super) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS interrupted_turns (
  thread_id TEXT PRIMARY KEY, waiting INTEGER NOT NULL, asked TEXT, at INTEGER NOT NULL, tries INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS unsent_messages (
  key TEXT PRIMARY KEY, text TEXT NOT NULL, images TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS done_once (key TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS awaited_threads (thread_id TEXT PRIMARY KEY, told TEXT);
CREATE TABLE IF NOT EXISTS awaited_replies (
  thread_id TEXT NOT NULL, by_thread TEXT NOT NULL, awaited INTEGER NOT NULL, report TEXT, at INTEGER,
  PRIMARY KEY (thread_id, by_thread)
);
CREATE TABLE IF NOT EXISTS left_cut_off (thread_id TEXT PRIMARY KEY);";

/// A message in progress, kept across a restart. `key` says whose: a thread's, or a new thread's
/// in a project (the composer's own key for it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsent {
    pub key: String,
    pub text: String,
    pub images: Vec<PathBuf>,
}

impl Unsent {
    /// From `key, text, images`: all of it, or an error.
    fn from_row(r: &rusqlite::Row) -> rusqlite::Result<Self> {
        Ok(Unsent {
            key: r.get(0)?,
            text: r.get(1)?,
            images: json(r, 2)?,
        })
    }
}

impl Store {
    /// Note a turn cut off now. A thread cut off again keeps its count of tries: that's what stops
    /// one that takes Trek down with it from being resumed at every launch.
    pub fn note_interrupted(
        &self,
        thread: &str,
        waiting: bool,
        asked: Option<&str>,
        at: i64,
    ) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO interrupted_turns (thread_id, waiting, asked, at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(thread_id) DO UPDATE SET waiting = excluded.waiting, asked = excluded.asked, at = excluded.at",
                params![thread, waiting, asked, at],
            )?;
            Ok(())
        })
    }

    /// The turns cut off and not dealt with yet, oldest first.
    pub fn interrupted_turns(&self) -> Result<Vec<Interrupted>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT thread_id, waiting, asked, at, tries FROM interrupted_turns ORDER BY at, thread_id",
            )?;
            let rows = st.query_map([], |r| {
                Ok(Interrupted {
                    thread: r.get(0)?,
                    waiting: r.get(1)?,
                    asked: r.get(2)?,
                    at: r.get(3)?,
                    tries: r.get(4)?,
                })
            })?;
            whole(rows, "a turn cut off")
        })
    }

    /// A resume of `thread` went out.
    pub fn interrupted_tried(&self, thread: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE interrupted_turns SET tries = tries + 1 WHERE thread_id = ?1",
                params![thread],
            )?;
            Ok(())
        })
    }

    /// `thread`'s cut-off turn is dealt with: resumed and done, or put aside by the user.
    pub fn drop_interrupted(&self, thread: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "DELETE FROM interrupted_turns WHERE thread_id = ?1",
                params![thread],
            )?;
            Ok(())
        })
    }

    /// The user leaves `thread`'s cut-off turn as it is: nothing offers it any more, and it still
    /// didn't finish.
    pub fn leave_cut_off(&self, thread: &str) -> Result<()> {
        self.with(|c| {
            let tx = c.unchecked_transaction()?;
            tx.execute(
                "DELETE FROM interrupted_turns WHERE thread_id = ?1",
                [thread],
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO left_cut_off (thread_id) VALUES (?1)",
                [thread],
            )?;
            tx.commit()
        })
    }

    /// `thread` has gone on since, or the turn cut off is gone.
    pub fn cut_off_over(&self, thread: &str) -> Result<()> {
        self.with(|c| {
            c.execute("DELETE FROM left_cut_off WHERE thread_id = ?1", [thread])?;
            Ok(())
        })
    }

    /// The threads whose last turn was cut off and left so.
    pub fn left_cut_off(&self) -> Result<Vec<String>> {
        self.with(|c| {
            let mut st = c.prepare("SELECT thread_id FROM left_cut_off ORDER BY rowid")?;
            let rows = st.query_map([], |r| r.get(0))?;
            rows.collect()
        })
    }

    /// The agent that started `thread` waits to hear how its work goes. What it has been told of
    /// it so far stays.
    pub fn await_thread(&self, thread: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT OR IGNORE INTO awaited_threads (thread_id) VALUES (?1)",
                [thread],
            )?;
            Ok(())
        })
    }

    /// What the agent that awaits `thread` was last told of it, short of its end ("paused").
    pub fn told_of_awaited(&self, thread: &str, told: Option<&str>) -> Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE awaited_threads SET told = ?2 WHERE thread_id = ?1",
                params![thread, told],
            )?;
            Ok(())
        })
    }

    pub fn stop_awaiting(&self, thread: &str) -> Result<()> {
        self.with(|c| {
            c.execute("DELETE FROM awaited_threads WHERE thread_id = ?1", [thread])?;
            Ok(())
        })
    }

    /// The threads whose starters wait to hear of them, with what each was last told.
    pub fn awaited_threads(&self) -> Result<Vec<(String, Option<String>)>> {
        self.with(|c| {
            let mut st = c.prepare("SELECT thread_id, told FROM awaited_threads ORDER BY rowid")?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            whole(rows, "a thread waited for")
        })
    }

    /// The agent in thread `by` sent `thread`, which it didn't start, a message: it hears how the
    /// turn that went to ends. Any number of agents may wait for one thread.
    pub fn await_reply(&self, thread: &str, by: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO awaited_replies (thread_id, by_thread, awaited) VALUES (?1, ?2, 1)
                 ON CONFLICT(thread_id, by_thread) DO UPDATE SET awaited = 1",
                [thread, by],
            )?;
            Ok(())
        })
    }

    /// The agent in `by` waits for `thread` no more. A report of an earlier turn it hasn't heard
    /// stays.
    pub fn stop_awaiting_reply(&self, thread: &str, by: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE awaited_replies SET awaited = 0 WHERE thread_id = ?1 AND by_thread = ?2",
                [thread, by],
            )?;
            drop_settled_replies(c)
        })
    }

    /// `(thread, by)`: the threads others' agents wait for, and whose each is.
    pub fn awaited_replies(&self) -> Result<Vec<(String, String)>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT thread_id, by_thread FROM awaited_replies WHERE awaited = 1 ORDER BY rowid",
            )?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            whole(rows, "a reply waited for")
        })
    }

    /// The messages in progress when Trek last saved them.
    pub fn unsent_messages(&self) -> Result<Vec<Unsent>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT key, text, images, rowid AS row FROM unsent_messages ORDER BY key",
            )?;
            let rows = st.query([])?;
            self.readable(rows, "unsent_messages", Lost::Message, Unsent::from_row)
        })
    }

    /// Whether `key` was noted as done (`note_once`): something to do once for this history.
    pub fn done_once(&self, key: &str) -> Result<bool> {
        self.with(|c| {
            c.query_row(
                "SELECT EXISTS (SELECT 1 FROM done_once WHERE key = ?1)",
                [key],
                |r| r.get(0),
            )
        })
    }

    pub fn note_once(&self, key: &str) -> Result<()> {
        self.with(|c| c.execute("INSERT OR IGNORE INTO done_once (key) VALUES (?1)", [key]))?;
        Ok(())
    }

    /// The details of `thread`'s rows for Trek's `tool` (not another server's of that name) that
    /// name `word`, read without holding up a save.
    pub fn tool_details(&self, thread: &str, tool: &str, word: &str) -> Result<Vec<String>> {
        let rows: Vec<String> = self.reading(|c| {
            let mut st = c.prepare(
                "SELECT data FROM items WHERE thread_id = ?1 AND instr(data, ?2) AND instr(data, ?3) ORDER BY seq",
            )?;
            let rows = st.query_map(params![thread, tool, word], |r| r.get(0))?;
            whole(rows, "a message")
        })?;
        Ok(rows
            .iter()
            .filter_map(|d| serde_json::from_str::<Item>(d).ok())
            .filter_map(|i| match i {
                Item::Tool { title, detail, .. } if crate::orchestrate::is_ours(&title, tool) => {
                    Some(detail)
                }
                _ => None,
            })
            .collect())
    }

    /// Keep exactly these messages in progress, and any here that can't be read: one of those makes
    /// room for a new message of its thread's by taking a key of its own (`spare_key`).
    pub fn save_unsent_messages<'a>(
        &self,
        messages: impl IntoIterator<Item = &'a Unsent>,
    ) -> Result<()> {
        let rows: Vec<(&str, &str, String)> = messages
            .into_iter()
            .map(|m| {
                (
                    m.key.as_str(),
                    m.text.as_str(),
                    serde_json::to_string(&m.images).unwrap_or_else(|_| "[]".into()),
                )
            })
            .collect();
        self.with(|c| {
            let tx = c.unchecked_transaction()?;
            let read: Vec<i64> = {
                let mut st = tx.prepare("SELECT key, text, images, rowid FROM unsent_messages")?;
                let rows = st.query_map([], |r| Unsent::from_row(r).and_then(|_| r.get(3)))?;
                whole(rows, "an unsent message")?
            };
            for row in read {
                tx.execute("DELETE FROM unsent_messages WHERE rowid = ?1", [row])?;
            }
            for (key, ..) in &rows {
                tx.execute(
                    "UPDATE unsent_messages SET key = ?2 WHERE key = ?1",
                    [*key, &spare_key(key)],
                )?;
            }
            for (key, text, images) in &rows {
                tx.execute(
                    "INSERT OR REPLACE INTO unsent_messages (key, text, images) VALUES (?1, ?2, ?3)",
                    params![key, text, images],
                )?;
            }
            tx.commit()
        })
    }
}

/// Replies nobody waits for, with no report still to be heard, go.
pub(super) fn drop_settled_replies(c: &rusqlite::Connection) -> rusqlite::Result<()> {
    c.execute(
        "DELETE FROM awaited_replies WHERE awaited = 0 AND report IS NULL",
        [],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Codex's rows have another server's tools by their bare names, so one of those isn't
    /// Trek's either.
    #[test]
    fn only_treks_own_calls_count() {
        let s = Store::in_memory().unwrap();
        let t = s
            .create_thread(
                None,
                crate::AgentId::Codex,
                None,
                crate::Effort::Medium,
                crate::HandHolding::Auto,
            )
            .unwrap();
        s.save_thread(&t).unwrap();
        let items: Vec<Item> = [
            "mcp__trek-orchestrate__send_to_thread",
            "mcp__other__send_to_thread",
            "send_to_thread",
        ]
        .iter()
        .map(|title| Item::Tool {
            id: title.to_string(),
            title: title.to_string(),
            detail: format!("t1 by {title}"),
            output: String::new(),
            status: crate::store::ToolStatus::Done,
        })
        .collect();
        s.save_transcript(&t.id, &mut crate::transcript::Transcript::unsaved(items))
            .unwrap();
        assert_eq!(
            s.tool_details(&t.id, "send_to_thread", "t1").unwrap(),
            ["t1 by mcp__trek-orchestrate__send_to_thread"]
        );
    }

    #[test]
    fn a_turn_cut_off_again_keeps_its_count_of_tries() {
        let s = Store::in_memory().unwrap();
        s.note_interrupted("a", false, None, 10).unwrap();
        s.note_interrupted("b", true, Some("Bash rm"), 20).unwrap();
        s.interrupted_tried("a").unwrap();
        s.note_interrupted("a", false, None, 30).unwrap();
        let turns = s.interrupted_turns().unwrap();
        assert_eq!(turns.len(), 2);
        let (b, a) = (&turns[0], &turns[1]);
        assert_eq!(
            (b.thread.as_str(), b.waiting, b.asked.as_deref(), b.tries),
            ("b", true, Some("Bash rm"), 0)
        );
        assert_eq!((a.thread.as_str(), a.at, a.tries), ("a", 30, 1));
        s.drop_interrupted("a").unwrap();
        assert_eq!(s.interrupted_turns().unwrap().len(), 1);
    }

    #[test]
    fn a_turn_left_cut_off_is_offered_no_more_and_known_until_its_over() {
        let s = Store::in_memory().unwrap();
        s.note_interrupted("a", false, None, 10).unwrap();
        s.leave_cut_off("a").unwrap();
        s.leave_cut_off("a").unwrap();
        assert!(s.interrupted_turns().unwrap().is_empty());
        assert_eq!(s.left_cut_off().unwrap(), ["a"]);
        s.cut_off_over("a").unwrap();
        assert!(s.left_cut_off().unwrap().is_empty());
    }

    #[test]
    fn whats_done_once_stays_done() {
        let s = Store::in_memory().unwrap();
        assert!(!s.done_once("sweep").unwrap());
        s.note_once("sweep").unwrap();
        s.note_once("sweep").unwrap();
        assert!(s.done_once("sweep").unwrap() && !s.done_once("other").unwrap());
    }

    #[test]
    fn unsent_messages_are_replaced_as_a_set() {
        let s = Store::in_memory().unwrap();
        let one = Unsent {
            key: "thread:a".into(),
            text: "half a thought".into(),
            images: vec![PathBuf::from("/tmp/a.png")],
        };
        s.save_unsent_messages([&one]).unwrap();
        assert_eq!(s.unsent_messages().unwrap(), vec![one]);
        let two = Unsent {
            key: "draft:".into(),
            text: "other".into(),
            images: vec![],
        };
        s.save_unsent_messages([&two]).unwrap();
        assert_eq!(s.unsent_messages().unwrap(), vec![two]);
        s.save_unsent_messages([]).unwrap();
        assert!(s.unsent_messages().unwrap().is_empty());
    }

    #[test]
    fn awaited_threads_keep_what_was_told_of_them_until_theyre_done() {
        let s = Store::in_memory().unwrap();
        s.await_thread("a").unwrap();
        s.await_thread("b").unwrap();
        s.told_of_awaited("a", Some("paused")).unwrap();
        // Sent another message: still the same stretch of work.
        s.await_thread("a").unwrap();
        assert_eq!(
            s.awaited_threads().unwrap(),
            [("a".into(), Some("paused".into())), ("b".into(), None)]
        );
        s.told_of_awaited("a", None).unwrap();
        s.stop_awaiting("b").unwrap();
        assert_eq!(s.awaited_threads().unwrap(), [("a".into(), None)]);
    }

    /// Two agents wait for one thread, beside the one that started it: each hears for itself, and
    /// one that writes again before it has heard keeps both the report and the wait.
    #[test]
    fn several_agents_wait_for_one_thread_each_on_its_own() {
        use crate::orchestrate::{Outcome, Report};
        let s = Store::in_memory().unwrap();
        let report = |text: &str| Report {
            id: "t".into(),
            title: "T".into(),
            model: "Sol".into(),
            outcome: Outcome::Done(text.into()),
            thread: Some("finished".into()),
        };
        let pair = |by: &str| ("t".to_string(), by.to_string());
        let held = |by: &str, text: &str| (by.to_string(), "t".to_string(), Some(report(text)));
        s.hold_report("starter", &report("one")).unwrap();
        s.await_reply("t", "a").unwrap();
        s.await_reply("t", "b").unwrap();
        s.await_reply("t", "a").unwrap();
        assert_eq!(s.awaited_replies().unwrap(), [pair("a"), pair("b")]);

        s.hold_reply("a", &report("one")).unwrap();
        s.stop_awaiting_reply("t", "b").unwrap();
        assert!(s.awaited_replies().unwrap().is_empty());
        let both = [held("starter", "one"), held("a", "one")];
        assert_eq!(s.held_reports().unwrap(), both);
        // It writes again before it has heard.
        s.await_reply("t", "a").unwrap();
        s.drop_report("a", "t").unwrap();
        assert_eq!(s.awaited_replies().unwrap(), [pair("a")]);
        assert_eq!(s.held_reports().unwrap(), [held("starter", "one")]);
        s.hold_reply("a", &report("two")).unwrap();
        s.drop_report("starter", "t").unwrap();
        assert_eq!(s.held_reports().unwrap(), [held("a", "two")]);
        s.drop_report("a", "t").unwrap();
        let rows = s.with(|c| {
            c.query_row("SELECT COUNT(*) FROM awaited_replies", [], |r| {
                r.get::<_, i64>(0)
            })
        });
        assert_eq!(rows.unwrap(), 0);
    }
}
