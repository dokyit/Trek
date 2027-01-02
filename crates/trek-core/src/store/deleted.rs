//! Which threads were deleted: what's kept for a thread goes when the thread was deleted, and stays
//! when it only can't be found, as when its row is damaged. A deletion takes everything of the
//! thread's in one transaction and leaves its id in `done_once`, for what's saved late or was kept
//! by its id elsewhere. Threads deleted before Trek noted it left nothing: every launch cleared
//! what had no thread.

use super::unread::OWN;
use super::{Store, family_ids};
use anyhow::Result;
use rusqlite::{Connection, params};
use std::path::Path;

/// What a deleted thread's id has before it in `done_once`.
const NOTE: &str = "deleted:";

/// The ids of deleted threads, as a subquery. (A range, so that the key's index answers it.)
pub(super) const DELETED: &str =
    "(SELECT substr(key, 9) FROM done_once WHERE key >= 'deleted:' AND key < 'deleted;')";

/// Everything kept by a thread's id, its own row aside.
const OF_A_THREAD: &[&str] = &[
    "items",
    "checkpoints",
    "tool_lines",
    "told_notes",
    "thread_context",
    "thread_steps",
    "reviews",
    "review_notes",
    "pr_checks",
    "pr_links",
    "token_usage",
    "turn_stops",
    "waits",
    "sub_logs",
    "sub_log_items",
    "team_members",
    "team_hushed",
    "interrupted_turns",
    "awaited_threads",
    "left_cut_off",
    "carried",
    "team_jobs",
    "team_posts",
];

/// Delete what's kept of thread `id`, its own row aside.
pub(super) fn clear(c: &Connection, id: &str) -> rusqlite::Result<()> {
    for table in OF_A_THREAD {
        c.execute(&format!("DELETE FROM {table} WHERE thread_id = ?1"), [id])?;
    }
    c.execute("DELETE FROM team_members WHERE lead_id = ?1", [id])?;
    c.execute(
        "DELETE FROM wakes WHERE child_id = ?1 OR parent_id = ?1",
        [id],
    )?;
    super::team_posts::clear(c, id)?;
    c.execute(
        "DELETE FROM awaited_replies WHERE thread_id = ?1 OR by_thread = ?1",
        [id],
    )?;
    // And what was put aside of its own, since it couldn't be read (`spare_key`).
    c.execute(
        &format!(
            "DELETE FROM unsent_messages WHERE {} IN ('thread:' || ?1, 'switch:' || ?1, 'queue:' || ?1, 'waits:' || ?1)",
            OWN.replace("{key}", "key")
        ),
        [id],
    )?;
    c.execute(
        &format!(
            "DELETE FROM review_notes WHERE {} = ?1",
            OWN.replace("{key}", "thread_id")
        ),
        [id],
    )?;
    Ok(())
}

/// Delete threads `ids`, with all that's kept of them.
pub(super) fn threads(c: &Connection, ids: &[String]) -> rusqlite::Result<()> {
    for id in ids {
        c.execute(
            "INSERT OR REPLACE INTO retired_sessions (native_id, thread_id)
             SELECT native_id, id FROM threads WHERE id = ?1 AND source = 'trek' AND native_id IS NOT NULL",
            [id],
        )?;
        clear(c, id)?;
        note(c, id)?;
        c.execute("DELETE FROM threads WHERE id = ?1", [id])?;
    }
    Ok(())
}

/// Thread `id` is deleted, or went into another.
pub(super) fn note(c: &Connection, id: &str) -> rusqlite::Result<()> {
    c.execute(
        "INSERT OR IGNORE INTO done_once (key) VALUES (?1)",
        [format!("{NOTE}{id}")],
    )?;
    Ok(())
}

impl Store {
    /// Whether what's kept for thread `id`, which no list has, may go: it was deleted, or it's put
    /// away and whoever asks keeps nothing for those. Not when it's saved and can't be read, nor
    /// when nothing says what became of it.
    pub fn may_forget(&self, id: &str) -> bool {
        matches!(self.thread(id), Ok(Some(_))) || self.was_deleted(id)
    }

    /// Whether the user deleted thread `id`, an imported one included.
    pub fn was_deleted(&self, id: &str) -> bool {
        match self.thread(id) {
            Ok(Some(t)) => t.import_hidden.as_deref() == Some(crate::import::REMOVED),
            Ok(None) => self.done_once(&format!("{NOTE}{id}")).unwrap_or(false),
            Err(_) => false,
        }
    }

    /// Delete imported thread `id`: Trek's copy of it and all that was kept for it. Its row stays,
    /// put away for good and without its title, so that no import brings it back from the agent's
    /// own history. Its search entries go with the next `prune_search`. Its side chats and
    /// sub-agents, which are Trek's own, are deleted.
    pub fn remove_imported(&self, id: &str) -> Result<()> {
        self.may_remove_items()?;
        let mut family = self.with(|c| {
            let tx = c.unchecked_transaction()?;
            let mut family = family_ids(&tx, id)?;
            family.retain(|one| one != id);
            threads(&tx, &family)?;
            clear(&tx, id)?;
            tx.execute(
                "UPDATE threads SET archived_at = ?2, import_hidden = ?3, title = '', imported_title = NULL WHERE id = ?1",
                params![id, super::now_ms(), crate::import::REMOVED],
            )?;
            tx.commit()?;
            Ok(family)
        })?;
        family.push(id.to_string());
        self.forget_threads(&family);
        Ok(())
    }

    /// Threads `ids` were deleted: what's kept of them outside the database goes too.
    pub(super) fn forget_threads(&self, ids: &[String]) {
        self.forget_levels(ids);
        if let Some(logs) = &self.logs {
            let mut logs = super::lock(logs);
            for id in ids {
                logs.forget(id);
            }
        }
    }

    /// Whether a thread that wasn't deleted works in `dir`, or in a folder in it: an archived one
    /// too, and one that can't be read. An error where a thread's folder can't be told.
    pub fn works_in(&self, dir: &Path) -> Result<bool> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT cwd FROM threads WHERE cwd IS NOT NULL AND import_hidden IS NOT ?1",
            )?;
            let mut rows = st.query([crate::import::REMOVED])?;
            while let Some(row) = rows.next()? {
                if Path::new(&row.get::<_, String>(0)?).starts_with(dir) {
                    return Ok(true);
                }
            }
            Ok(false)
        })
    }
}
